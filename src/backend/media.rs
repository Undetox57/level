use crate::backend::{BackendError, run_command};
use crate::cli::MediaAction;
use crate::protocol::{IconKind, OsdEvent};

const PLAYERCTL: &str = "playerctl";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaStatus {
    Playing,
    Paused,
    Stopped,
}

pub fn execute_media_action(action: MediaAction) -> Result<OsdEvent, BackendError> {
    match action {
        MediaAction::PlayPause => {
            run_command(PLAYERCTL, &["play-pause"])?;
            let status = query_status().unwrap_or(MediaStatus::Playing);
            Ok(event_for_status(status))
        }
        MediaAction::Play => {
            run_command(PLAYERCTL, &["play"])?;
            Ok(event_for_status(MediaStatus::Playing))
        }
        MediaAction::Pause => {
            run_command(PLAYERCTL, &["pause"])?;
            Ok(event_for_status(MediaStatus::Paused))
        }
        MediaAction::Next => {
            run_command(PLAYERCTL, &["next"])?;
            Ok(OsdEvent::from_media(IconKind::MediaNext, "Sonraki", false))
        }
        MediaAction::Prev => {
            run_command(PLAYERCTL, &["previous"])?;
            Ok(OsdEvent::from_media(IconKind::MediaPrev, "Önceki", false))
        }
        MediaAction::Stop => {
            run_command(PLAYERCTL, &["stop"])?;
            Ok(event_for_status(MediaStatus::Stopped))
        }
    }
}

fn query_status() -> Result<MediaStatus, BackendError> {
    let output = run_command(PLAYERCTL, &["status"])?;
    parse_playerctl_status(&output)
}

pub fn parse_playerctl_status(output: &str) -> Result<MediaStatus, BackendError> {
    let line = output
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| BackendError::ParseError {
            program: PLAYERCTL,
            detail: String::from("boş durum çıktısı"),
        })?;

    match line.trim().to_ascii_lowercase().as_str() {
        "playing" => Ok(MediaStatus::Playing),
        "paused" => Ok(MediaStatus::Paused),
        "stopped" => Ok(MediaStatus::Stopped),
        other => Err(BackendError::ParseError {
            program: PLAYERCTL,
            detail: format!("bilinmeyen medya durumu: '{other}'"),
        }),
    }
}

fn event_for_status(status: MediaStatus) -> OsdEvent {
    match status {
        MediaStatus::Playing => OsdEvent::from_media(IconKind::MediaPlay, "Oynatılıyor", false),
        MediaStatus::Paused => OsdEvent::from_media(IconKind::MediaPause, "Duraklatıldı", true),
        MediaStatus::Stopped => OsdEvent::from_media(IconKind::MediaStop, "Durduruldu", true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playerctl_statuses() {
        assert_eq!(
            parse_playerctl_status("Playing\n").unwrap(),
            MediaStatus::Playing
        );
        assert_eq!(
            parse_playerctl_status("Paused\n").unwrap(),
            MediaStatus::Paused
        );
        assert_eq!(
            parse_playerctl_status("Stopped\n").unwrap(),
            MediaStatus::Stopped
        );
        assert!(parse_playerctl_status("").is_err());
        assert!(parse_playerctl_status("No players found").is_err());
    }
}
