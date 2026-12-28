use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;

use calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};

use crate::backend::leds::{self, LedKind};
use crate::daemon::{DaemonState, EventOrigin};
use crate::protocol::OsdEvent;

// Linux ABI sabitleri (x86_64 / aarch64 / riscv64 / x86)
const O_NONBLOCK: i32 = 0o4000;
const EV_LED: u16 = 0x11;
const LED_NUML: u16 = 0x00;
const LED_CAPSL: u16 = 0x01;

// `struct input_event` = { timeval (2 * isize), type: u16, code: u16, value: i32 }
const TIMEVAL_BYTES: usize = std::mem::size_of::<isize>() * 2;
const INPUT_EVENT_BYTES: usize = TIMEVAL_BYTES + 8;

/// Çoklu klavyelerde (dahili + USB) aynı anda tetiklenen LED olaylarını tekilleştirir.
#[derive(Debug, Default)]
pub struct LedTracker {
    capslock: Option<bool>,
    numlock: Option<bool>,
}

impl LedTracker {
    pub fn from_sysfs() -> Self {
        Self {
            capslock: leds::read_led_state(LedKind::Capslock).ok(),
            numlock: leds::read_led_state(LedKind::Numlock).ok(),
        }
    }

    /// Yalnızca LED durumu gerçekten değiştiğinde `Some(OsdEvent)` döndürür.
    pub fn update(&mut self, kind: LedKind, active: bool) -> Option<OsdEvent> {
        match kind {
            LedKind::Capslock => {
                if self.capslock == Some(active) {
                    return None;
                }
                self.capslock = Some(active);
                Some(OsdEvent::from_capslock(active))
            }
            LedKind::Numlock => {
                if self.numlock == Some(active) {
                    return None;
                }
                self.numlock = Some(active);
                Some(OsdEvent::from_numlock(active))
            }
        }
    }
}

/// Güvenli (`unsafe` olmadan) `input_event` ayrıştırıcısı.
/// Yalnızca `EV_LED` (`LED_CAPSL` / `LED_NUML`) olaylarını işler; normal tuş kodlarını tamamen yok sayar.
pub fn parse_led_event(bytes: &[u8]) -> Option<(LedKind, bool)> {
    if bytes.len() < INPUT_EVENT_BYTES {
        return None;
    }

    let ev_type = u16::from_ne_bytes([bytes[TIMEVAL_BYTES], bytes[TIMEVAL_BYTES + 1]]);
    if ev_type != EV_LED {
        return None;
    }

    let code = u16::from_ne_bytes([bytes[TIMEVAL_BYTES + 2], bytes[TIMEVAL_BYTES + 3]]);
    let value = i32::from_ne_bytes([
        bytes[TIMEVAL_BYTES + 4],
        bytes[TIMEVAL_BYTES + 5],
        bytes[TIMEVAL_BYTES + 6],
        bytes[TIMEVAL_BYTES + 7],
    ]);

    match code {
        LED_CAPSL => Some((LedKind::Capslock, value != 0)),
        LED_NUML => Some((LedKind::Numlock, value != 0)),
        _ => None,
    }
}

/// Okunabilir klavye `evdev` aygıtlarını `calloop` içine kaydeder (ek iş parçacığı ve polling yok).
/// Kullanıcı `input` grubunda değilse hata vermeden sessizce atlar.
pub fn register_led_watchers(loop_handle: &LoopHandle<'static, DaemonState>) {
    for dev_path in leds::discover_led_event_devices() {
        let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(&dev_path)
        else {
            continue;
        };

        let source = Generic::new(file, Interest::READ, Mode::Level);
        let _ = loop_handle.insert_source(source, |_, file, state: &mut DaemonState| {
            // `&File` doğrudan `Read` uygular; `unsafe` gerekmeden olayları boşaltır.
            match drain_led_events(file, state) {
                Ok(()) => Ok(PostAction::Continue),
                Err(_) => Ok(PostAction::Remove),
            }
        });
    }
}

fn drain_led_events(mut file: &File, state: &mut DaemonState) -> io::Result<()> {
    let mut buf = [0u8; INPUT_EVENT_BYTES * 16];

    loop {
        match file.read(&mut buf) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(n) => {
                let complete = n - (n % INPUT_EVENT_BYTES);
                let (chunks, _) = buf[..complete].as_chunks::<INPUT_EVENT_BYTES>();
                for chunk in chunks {
                    if let Some((kind, active)) = parse_led_event(chunk)
                        && let Some(event) = state.led_tracker.update(kind, active)
                    {
                        state.present_event(event, EventOrigin::Watcher);
                    }
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_raw_input_event(ev_type: u16, code: u16, value: i32) -> [u8; INPUT_EVENT_BYTES] {
        let mut raw = [0u8; INPUT_EVENT_BYTES];
        raw[TIMEVAL_BYTES..TIMEVAL_BYTES + 2].copy_from_slice(&ev_type.to_ne_bytes());
        raw[TIMEVAL_BYTES + 2..TIMEVAL_BYTES + 4].copy_from_slice(&code.to_ne_bytes());
        raw[TIMEVAL_BYTES + 4..TIMEVAL_BYTES + 8].copy_from_slice(&value.to_ne_bytes());
        raw
    }

    #[test]
    fn parses_capslock_and_numlock_and_ignores_key_events() {
        let caps_on = make_raw_input_event(EV_LED, LED_CAPSL, 1);
        assert_eq!(parse_led_event(&caps_on), Some((LedKind::Capslock, true)));

        let num_off = make_raw_input_event(EV_LED, LED_NUML, 0);
        assert_eq!(parse_led_event(&num_off), Some((LedKind::Numlock, false)));

        // Normal tuş olayı (EV_KEY = 0x01) tamamen yok sayılmalı
        let key_ev = make_raw_input_event(0x01, 30, 1);
        assert_eq!(parse_led_event(&key_ev), None);
    }

    #[test]
    fn deduplicates_identical_led_updates_across_keyboards() {
        let mut tracker = LedTracker {
            capslock: Some(false),
            numlock: Some(true),
        };

        assert!(tracker.update(LedKind::Capslock, false).is_none());
        let first = tracker.update(LedKind::Capslock, true);
        assert!(first.is_some());
        // İkinci klavyeden gelen aynı durum tekrar OSD tetiklememeli
        assert!(tracker.update(LedKind::Capslock, true).is_none());
    }
}
