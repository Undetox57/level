use crate::backend::{BackendError, run_command};

const BRIGHTNESSCTL: &str = "brightnessctl";

pub fn brightness_up(step: u8) -> Result<u16, BackendError> {
    let delta = format!("{step}%+");
    let output = run_command(BRIGHTNESSCTL, &["-m", "set", &delta])?;
    parse_or_query_brightness(&output)
}

pub fn brightness_down(step: u8) -> Result<u16, BackendError> {
    let delta = format!("{step}%-");
    let output = run_command(BRIGHTNESSCTL, &["-m", "set", &delta])?;
    parse_or_query_brightness(&output)
}

fn parse_or_query_brightness(output: &str) -> Result<u16, BackendError> {
    if !output.trim().is_empty() {
        return parse_brightnessctl_machine(output);
    }
    let fallback = run_command(BRIGHTNESSCTL, &["-m", "info"])?;
    parse_brightnessctl_machine(&fallback)
}

pub fn parse_brightnessctl_machine(output: &str) -> Result<u16, BackendError> {
    let line = output
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| BackendError::ParseError {
            program: BRIGHTNESSCTL,
            detail: String::from("boş çıktı"),
        })?;

    let fields: Vec<&str> = line.trim().split(',').collect();
    if fields.len() < 5 {
        return Err(BackendError::ParseError {
            program: BRIGHTNESSCTL,
            detail: format!("beklenmeyen makine çıktısı: '{line}'"),
        });
    }

    if let Some(percent_raw) = fields[3].trim().strip_suffix('%')
        && let Ok(percent) = percent_raw.parse::<u16>()
    {
        return Ok(percent.min(100));
    }

    let current: f64 = fields[2]
        .trim()
        .parse()
        .map_err(|_| BackendError::ParseError {
            program: BRIGHTNESSCTL,
            detail: format!("geçersiz mevcut parlaklık: '{}'", fields[2]),
        })?;
    let max: f64 = fields[4]
        .trim()
        .parse()
        .map_err(|_| BackendError::ParseError {
            program: BRIGHTNESSCTL,
            detail: format!("geçersiz azami parlaklık: '{}'", fields[4]),
        })?;

    if !current.is_finite() || !max.is_finite() || max <= 0.0 || current < 0.0 {
        return Err(BackendError::ParseError {
            program: BRIGHTNESSCTL,
            detail: format!("geçersiz parlaklık aralığı: '{line}'"),
        });
    }

    Ok(((current / max) * 100.0).round().clamp(0.0, 100.0) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_machine_readable_brightnessctl_output() {
        assert_eq!(
            parse_brightnessctl_machine("intel_backlight,backlight,3484,100%,3484\n").unwrap(),
            100
        );
        assert_eq!(
            parse_brightnessctl_machine("intel_backlight,backlight,1742,50%,3484\n").unwrap(),
            50
        );
        assert_eq!(
            parse_brightnessctl_machine("intel_backlight,backlight,0,0%,3484\n").unwrap(),
            0
        );
    }

    #[test]
    fn falls_back_to_ratio_when_percent_field_is_missing_suffix() {
        assert_eq!(
            parse_brightnessctl_machine("intel_backlight,backlight,1000,n/a,4000\n").unwrap(),
            25
        );
    }

    #[test]
    fn rejects_invalid_brightnessctl_output() {
        assert!(parse_brightnessctl_machine("").is_err());
        assert!(parse_brightnessctl_machine("Can't find suitable device").is_err());
        assert!(parse_brightnessctl_machine("dev,backlight,10,bad,0").is_err());
    }
}
