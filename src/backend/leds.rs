use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::backend::BackendError;

const LEDS_SYSFS_DIR: &str = "/sys/class/leds";
const INPUT_SYSFS_DIR: &str = "/sys/class/input";
const DEV_INPUT_DIR: &str = "/dev/input";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedKind {
    Capslock,
    Numlock,
}

impl LedKind {
    fn sysfs_suffix(self) -> &'static str {
        match self {
            Self::Capslock => "::capslock",
            Self::Numlock => "::numlock",
        }
    }
}

pub fn read_led_state(kind: LedKind) -> Result<bool, BackendError> {
    read_led_state_in(Path::new(LEDS_SYSFS_DIR), kind)
}

fn read_led_state_in(leds_dir: &Path, kind: LedKind) -> Result<bool, BackendError> {
    let entries = fs::read_dir(leds_dir).map_err(|err| BackendError::CommandFailed {
        program: "sysfs-leds",
        detail: err.to_string(),
    })?;

    let suffix = kind.sysfs_suffix();
    let mut found_any = false;
    let mut active = false;

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.ends_with(suffix) {
            continue;
        }
        let brightness_path = entry.path().join("brightness");
        if let Ok(raw) = fs::read_to_string(&brightness_path)
            && let Some(is_on) = parse_led_brightness(&raw)
        {
            found_any = true;
            if is_on {
                active = true;
            }
        }
    }

    if !found_any {
        return Err(BackendError::CommandFailed {
            program: "sysfs-leds",
            detail: format!("'{suffix}' LED aygıtı bulunamadı"),
        });
    }

    Ok(active)
}

pub fn parse_led_brightness(raw: &str) -> Option<bool> {
    let value: u32 = raw.trim().parse().ok()?;
    Some(value > 0)
}

/// `/sys/class/leds/inputN::capslock|numlock` girdilerinden karşılık gelen `/dev/input/event*`
/// yollarını hiçbir `ioctl` veya `unsafe` gerekmeden keşfeder.
pub fn discover_led_event_devices() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(LEDS_SYSFS_DIR) else {
        return Vec::new();
    };

    let mut input_names = BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if let Some(prefix) = name_str
            .strip_suffix("::capslock")
            .or_else(|| name_str.strip_suffix("::numlock"))
            && prefix.starts_with("input")
        {
            input_names.insert(prefix.to_string());
        }
    }

    let mut devices = BTreeSet::new();
    for input_name in input_names {
        let input_dir = Path::new(INPUT_SYSFS_DIR).join(&input_name);
        let Ok(children) = fs::read_dir(input_dir) else {
            continue;
        };
        for child in children.flatten() {
            let child_name = child.file_name();
            let Some(child_str) = child_name.to_str() else {
                continue;
            };
            if child_str.starts_with("event") {
                let dev_path = Path::new(DEV_INPUT_DIR).join(child_str);
                if dev_path.exists() {
                    devices.insert(dev_path);
                }
            }
        }
    }

    devices.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_led_brightness_values() {
        assert_eq!(parse_led_brightness("0\n"), Some(false));
        assert_eq!(parse_led_brightness("1\n"), Some(true));
        assert_eq!(parse_led_brightness("255"), Some(true));
        assert_eq!(parse_led_brightness("invalid"), None);
    }

    #[test]
    fn reads_led_state_across_multiple_keyboards() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("level-leds-test-{nanos}"));
        let caps0 = dir.join("input0::capslock");
        let caps9 = dir.join("input9::capslock");
        let num0 = dir.join("input0::numlock");
        fs::create_dir_all(&caps0).unwrap();
        fs::create_dir_all(&caps9).unwrap();
        fs::create_dir_all(&num0).unwrap();

        fs::write(caps0.join("brightness"), "0\n").unwrap();
        fs::write(caps9.join("brightness"), "1\n").unwrap();
        fs::write(num0.join("brightness"), "0\n").unwrap();

        assert!(read_led_state_in(&dir, LedKind::Capslock).unwrap());
        assert!(!read_led_state_in(&dir, LedKind::Numlock).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }
}
