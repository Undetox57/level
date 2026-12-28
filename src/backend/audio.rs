use crate::backend::{BackendError, run_command};

const WPCTL: &str = "wpctl";
const DEFAULT_SINK: &str = "@DEFAULT_AUDIO_SINK@";
const DEFAULT_SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
const NORMAL_LIMIT: &str = "1.0";
const BOOST_LIMIT: &str = "1.5";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioState {
    pub percent: u16,
    pub muted: bool,
}

pub fn volume_up(step: u8, allow_boost: bool) -> Result<AudioState, BackendError> {
    let limit = if allow_boost {
        BOOST_LIMIT
    } else {
        NORMAL_LIMIT
    };
    let delta = format!("{step}%+");
    run_command(WPCTL, &["set-volume", "-l", limit, DEFAULT_SINK, &delta])?;
    get_state(DEFAULT_SINK)
}

pub fn volume_down(step: u8) -> Result<AudioState, BackendError> {
    let delta = format!("{step}%-");
    run_command(WPCTL, &["set-volume", DEFAULT_SINK, &delta])?;
    get_state(DEFAULT_SINK)
}

pub fn volume_toggle_mute() -> Result<AudioState, BackendError> {
    run_command(WPCTL, &["set-mute", DEFAULT_SINK, "toggle"])?;
    get_state(DEFAULT_SINK)
}

pub fn mic_toggle_mute() -> Result<AudioState, BackendError> {
    run_command(WPCTL, &["set-mute", DEFAULT_SOURCE, "toggle"])?;
    get_state(DEFAULT_SOURCE)
}

pub fn get_volume_state() -> Result<AudioState, BackendError> {
    get_state(DEFAULT_SINK)
}

pub fn get_mic_state() -> Result<AudioState, BackendError> {
    get_state(DEFAULT_SOURCE)
}

fn get_state(target: &str) -> Result<AudioState, BackendError> {
    let output = run_command(WPCTL, &["get-volume", target])?;
    parse_wpctl_volume(&output)
}

pub fn parse_wpctl_volume(output: &str) -> Result<AudioState, BackendError> {
    let line = output
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| BackendError::ParseError {
            program: WPCTL,
            detail: String::from("boş çıktı"),
        })?;

    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("Volume:")
        .ok_or_else(|| BackendError::ParseError {
            program: WPCTL,
            detail: format!("beklenmeyen biçim: '{trimmed}'"),
        })?
        .trim();

    let mut parts = rest.split_whitespace();
    let raw_number = parts.next().ok_or_else(|| BackendError::ParseError {
        program: WPCTL,
        detail: format!("ses seviyesi sayısı bulunamadı: '{trimmed}'"),
    })?;

    let normalized = raw_number.replace(',', ".");
    let value: f64 = normalized.parse().map_err(|_| BackendError::ParseError {
        program: WPCTL,
        detail: format!("geçersiz sayı: '{raw_number}'"),
    })?;

    if !value.is_finite() || value < 0.0 {
        return Err(BackendError::ParseError {
            program: WPCTL,
            detail: format!("aralık dışı ses seviyesi: '{raw_number}'"),
        });
    }

    let percent = (value * 100.0).round().clamp(0.0, 200.0) as u16;
    let muted = parts.any(|token| token.eq_ignore_ascii_case("[MUTED]"));

    Ok(AudioState { percent, muted })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_muted_wpctl_output() {
        assert_eq!(
            parse_wpctl_volume("Volume: 0.65\n").unwrap(),
            AudioState {
                percent: 65,
                muted: false,
            }
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 0.42 [MUTED]\n").unwrap(),
            AudioState {
                percent: 42,
                muted: true,
            }
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 1.35\n").unwrap(),
            AudioState {
                percent: 135,
                muted: false,
            }
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 0,75 [MUTED]\n").unwrap(),
            AudioState {
                percent: 75,
                muted: true,
            }
        );
    }

    #[test]
    fn rejects_invalid_wpctl_output() {
        assert!(parse_wpctl_volume("").is_err());
        assert!(parse_wpctl_volume("Could not connect to PipeWire").is_err());
        assert!(parse_wpctl_volume("Volume: -0.10").is_err());
        assert!(parse_wpctl_volume("Volume: abc").is_err());
    }
}
