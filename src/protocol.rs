use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub const DEFAULT_TIMEOUT_MS: u64 = 1500;
pub const MIN_TIMEOUT_MS: u64 = 200;
pub const MAX_TIMEOUT_MS: u64 = 15_000;
pub const DEFAULT_MAX_VALUE: u16 = 100;
pub const BOOST_MAX_VALUE: u16 = 150;
pub const MAX_LABEL_CHARS: usize = 64;
pub const MAX_EVENT_LINE_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconKind {
    VolumeHigh,
    VolumeMedium,
    VolumeLow,
    VolumeMuted,
    MicOn,
    MicOff,
    Brightness,
    Capslock,
    Numlock,
    MediaPlay,
    MediaPause,
    MediaNext,
    MediaPrev,
    MediaStop,
}

impl FromStr for IconKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "volume_high" | "volume-high" | "volume" => Ok(Self::VolumeHigh),
            "volume_medium" | "volume-medium" => Ok(Self::VolumeMedium),
            "volume_low" | "volume-low" => Ok(Self::VolumeLow),
            "volume_muted" | "volume-muted" | "mute" | "muted" => Ok(Self::VolumeMuted),
            "mic_on" | "mic-on" | "mic" => Ok(Self::MicOn),
            "mic_off" | "mic-off" | "mic_muted" | "mic-muted" => Ok(Self::MicOff),
            "brightness" | "sun" | "backlight" => Ok(Self::Brightness),
            "capslock" | "caps_lock" | "caps-lock" => Ok(Self::Capslock),
            "numlock" | "num_lock" | "num-lock" => Ok(Self::Numlock),
            "media_play" | "media-play" | "play" => Ok(Self::MediaPlay),
            "media_pause" | "media-pause" | "pause" => Ok(Self::MediaPause),
            "media_next" | "media-next" | "next" => Ok(Self::MediaNext),
            "media_prev" | "media-prev" | "prev" | "previous" => Ok(Self::MediaPrev),
            "media_stop" | "media-stop" | "stop" => Ok(Self::MediaStop),
            other => Err(format!(
                "bilinmeyen ikon '{other}' (geçerli: volume_high, volume_medium, volume_low, volume_muted, mic_on, mic_off, brightness, capslock, numlock, media_play, media_pause, media_next, media_prev, media_stop)"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentMode {
    #[default]
    Normal,
    Muted,
    Warning,
}

impl fmt::Display for AccentMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Normal => "normal",
            Self::Muted => "muted",
            Self::Warning => "warning",
        };
        f.write_str(name)
    }
}

impl FromStr for AccentMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "normal" => Ok(Self::Normal),
            "muted" | "mute" => Ok(Self::Muted),
            "warning" | "warn" | "boost" => Ok(Self::Warning),
            other => Err(format!(
                "bilinmeyen vurgu '{other}' (geçerli: normal, muted, warning)"
            )),
        }
    }
}

fn default_max_value() -> u16 {
    DEFAULT_MAX_VALUE
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsdEvent {
    pub icon: IconKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<u16>,
    #[serde(default = "default_max_value")]
    pub max_value: u16,
    pub label: String,
    #[serde(default)]
    pub accent: AccentMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug)]
pub enum ProtocolError {
    LineTooLarge(usize),
    Json(serde_json::Error),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LineTooLarge(size) => write!(
                f,
                "OSD olayı çok büyük ({size} bayt, sınır {MAX_EVENT_LINE_BYTES})"
            ),
            Self::Json(err) => write!(f, "OSD protokol JSON hatası: {err}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

impl OsdEvent {
    pub fn from_volume(percent: u16, muted: bool) -> Self {
        if muted {
            return Self {
                icon: IconKind::VolumeMuted,
                value: Some(percent.min(BOOST_MAX_VALUE)),
                max_value: DEFAULT_MAX_VALUE,
                label: String::from("Sessiz"),
                accent: AccentMode::Muted,
                timeout_ms: None,
            };
        }

        let icon = match percent {
            0 => IconKind::VolumeMuted,
            1..=33 => IconKind::VolumeLow,
            34..=66 => IconKind::VolumeMedium,
            _ => IconKind::VolumeHigh,
        };

        let accent = if percent > DEFAULT_MAX_VALUE {
            AccentMode::Warning
        } else {
            AccentMode::Normal
        };

        Self {
            icon,
            value: Some(percent.min(BOOST_MAX_VALUE)),
            max_value: DEFAULT_MAX_VALUE,
            label: format!("{percent}%"),
            accent,
            timeout_ms: None,
        }
    }

    pub fn from_mic(muted: bool) -> Self {
        if muted {
            Self {
                icon: IconKind::MicOff,
                value: None,
                max_value: DEFAULT_MAX_VALUE,
                label: String::from("Kapalı"),
                accent: AccentMode::Muted,
                timeout_ms: None,
            }
        } else {
            Self {
                icon: IconKind::MicOn,
                value: None,
                max_value: DEFAULT_MAX_VALUE,
                label: String::from("Açık"),
                accent: AccentMode::Normal,
                timeout_ms: None,
            }
        }
    }

    pub fn from_brightness(percent: u16) -> Self {
        let clamped = percent.min(DEFAULT_MAX_VALUE);
        Self {
            icon: IconKind::Brightness,
            value: Some(clamped),
            max_value: DEFAULT_MAX_VALUE,
            label: format!("{clamped}%"),
            accent: AccentMode::Normal,
            timeout_ms: None,
        }
    }

    pub fn from_capslock(active: bool) -> Self {
        Self {
            icon: IconKind::Capslock,
            value: None,
            max_value: DEFAULT_MAX_VALUE,
            label: String::from(if active {
                "Caps: Açık"
            } else {
                "Caps: Kapalı"
            }),
            accent: if active {
                AccentMode::Normal
            } else {
                AccentMode::Muted
            },
            timeout_ms: None,
        }
    }

    pub fn from_numlock(active: bool) -> Self {
        Self {
            icon: IconKind::Numlock,
            value: None,
            max_value: DEFAULT_MAX_VALUE,
            label: String::from(if active {
                "Num: Açık"
            } else {
                "Num: Kapalı"
            }),
            accent: if active {
                AccentMode::Normal
            } else {
                AccentMode::Muted
            },
            timeout_ms: None,
        }
    }

    pub fn from_media(icon: IconKind, label: &str, muted: bool) -> Self {
        Self {
            icon,
            value: None,
            max_value: DEFAULT_MAX_VALUE,
            label: label.to_string(),
            accent: if muted {
                AccentMode::Muted
            } else {
                AccentMode::Normal
            },
            timeout_ms: None,
        }
    }

    pub fn sanitized(mut self) -> Self {
        if self.max_value == 0 {
            self.max_value = DEFAULT_MAX_VALUE;
        }
        if let Some(value) = self.value {
            self.value = Some(value.min(BOOST_MAX_VALUE));
        }
        self.label = self.label.trim().chars().take(MAX_LABEL_CHARS).collect();
        if let Some(timeout) = self.timeout_ms {
            self.timeout_ms = Some(timeout.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS));
        }
        self
    }

    pub fn effective_timeout_ms(&self, default_ms: u64) -> u64 {
        self.timeout_ms
            .unwrap_or(default_ms)
            .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS)
    }

    pub fn progress_ratio(&self) -> Option<f32> {
        let value = self.value?;
        let denom = self.max_value.max(1) as f32;
        Some((value as f32 / denom).clamp(0.0, 1.0))
    }

    pub fn to_ndjson_line(&self) -> Result<String, ProtocolError> {
        let mut line =
            serde_json::to_string(&self.clone().sanitized()).map_err(ProtocolError::Json)?;
        line.push('\n');
        if line.len() > MAX_EVENT_LINE_BYTES {
            return Err(ProtocolError::LineTooLarge(line.len()));
        }
        Ok(line)
    }

    pub fn from_ndjson_line(line: &str) -> Result<Self, ProtocolError> {
        if line.len() > MAX_EVENT_LINE_BYTES {
            return Err(ProtocolError::LineTooLarge(line.len()));
        }
        let event: Self = serde_json::from_str(line.trim()).map_err(ProtocolError::Json)?;
        Ok(event.sanitized())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_states_select_expected_icon_and_accent() {
        let zero = OsdEvent::from_volume(0, false);
        assert_eq!(zero.icon, IconKind::VolumeMuted);
        assert_eq!(zero.accent, AccentMode::Normal);
        assert_eq!(zero.label, "0%");

        let low = OsdEvent::from_volume(20, false);
        assert_eq!(low.icon, IconKind::VolumeLow);
        assert_eq!(low.accent, AccentMode::Normal);

        let mid = OsdEvent::from_volume(50, false);
        assert_eq!(mid.icon, IconKind::VolumeMedium);

        let high = OsdEvent::from_volume(85, false);
        assert_eq!(high.icon, IconKind::VolumeHigh);
        assert_eq!(high.accent, AccentMode::Normal);

        let boost = OsdEvent::from_volume(125, false);
        assert_eq!(boost.icon, IconKind::VolumeHigh);
        assert_eq!(boost.accent, AccentMode::Warning);
        assert_eq!(boost.label, "125%");
        assert_eq!(boost.progress_ratio(), Some(1.0));

        let muted = OsdEvent::from_volume(65, true);
        assert_eq!(muted.icon, IconKind::VolumeMuted);
        assert_eq!(muted.accent, AccentMode::Muted);
        assert_eq!(muted.label, "Sessiz");
        assert_eq!(muted.progress_ratio(), Some(0.65));
    }

    #[test]
    fn mic_and_brightness_events_have_expected_fields() {
        let mic_off = OsdEvent::from_mic(true);
        assert_eq!(mic_off.icon, IconKind::MicOff);
        assert_eq!(mic_off.value, None);
        assert_eq!(mic_off.label, "Kapalı");
        assert_eq!(mic_off.accent, AccentMode::Muted);

        let mic_on = OsdEvent::from_mic(false);
        assert_eq!(mic_on.icon, IconKind::MicOn);
        assert_eq!(mic_on.label, "Açık");
        assert_eq!(mic_on.accent, AccentMode::Normal);

        let bright = OsdEvent::from_brightness(110);
        assert_eq!(bright.icon, IconKind::Brightness);
        assert_eq!(bright.value, Some(100));
        assert_eq!(bright.label, "100%");

        let caps_on = OsdEvent::from_capslock(true);
        assert_eq!(caps_on.icon, IconKind::Capslock);
        assert_eq!(caps_on.label, "Caps: Açık");
        assert_eq!(caps_on.accent, AccentMode::Normal);

        let num_off = OsdEvent::from_numlock(false);
        assert_eq!(num_off.icon, IconKind::Numlock);
        assert_eq!(num_off.label, "Num: Kapalı");
        assert_eq!(num_off.accent, AccentMode::Muted);

        let paused = OsdEvent::from_media(IconKind::MediaPause, "Duraklatıldı", true);
        assert_eq!(paused.icon, IconKind::MediaPause);
        assert_eq!(paused.accent, AccentMode::Muted);
    }

    #[test]
    fn ndjson_round_trip_and_sanitization() {
        let raw = OsdEvent {
            icon: IconKind::VolumeHigh,
            value: Some(65),
            max_value: 0,
            label: "  65%  ".to_string(),
            accent: AccentMode::Normal,
            timeout_ms: Some(50),
        };
        let encoded = raw.to_ndjson_line().unwrap();
        assert!(encoded.ends_with('\n'));

        let decoded = OsdEvent::from_ndjson_line(&encoded).unwrap();
        assert_eq!(decoded.max_value, 100);
        assert_eq!(decoded.label, "65%");
        assert_eq!(
            decoded.effective_timeout_ms(DEFAULT_TIMEOUT_MS),
            MIN_TIMEOUT_MS
        );
    }

    #[test]
    fn rejects_oversized_payload() {
        let huge = "a".repeat(MAX_EVENT_LINE_BYTES + 10);
        assert!(matches!(
            OsdEvent::from_ndjson_line(&huge),
            Err(ProtocolError::LineTooLarge(_))
        ));
    }
}
