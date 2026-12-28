mod backend;
mod cli;
mod config;
mod daemon;
mod ipc;
mod protocol;
mod render;
mod watchers;
mod wayland;

use std::process::ExitCode;

use clap::Parser;

use crate::backend::{
    audio, brightness,
    leds::{self, LedKind},
    media,
};
use crate::cli::{BrightnessAction, Cli, Command, MicAction, VolumeAction};
use crate::daemon::{DaemonError, DaemonOptions};
use crate::ipc::IpcError;
use crate::protocol::OsdEvent;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let socket_path = ipc::default_socket_path();

    match cli.command {
        Command::Daemon {
            config,
            no_watch_audio,
            no_watch_leds,
        } => {
            let options = DaemonOptions {
                watch_audio: !no_watch_audio,
                watch_leds: !no_watch_leds,
                config_path: config,
            };
            match daemon::run(&socket_path, options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(DaemonError::AlreadyRunning) => {
                    eprintln!("level: daemon zaten çalışıyor.");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("level daemon hatası: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Volume {
            allow_boost,
            action,
        } => {
            let result = match action {
                VolumeAction::Up { step } => audio::volume_up(step, allow_boost),
                VolumeAction::Down { step } => audio::volume_down(step),
                VolumeAction::Mute => audio::volume_toggle_mute(),
            };
            match result {
                Ok(state) => {
                    let event = OsdEvent::from_volume(state.percent, state.muted);
                    notify_daemon_best_effort(&socket_path, &event);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("level ses hatası: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Mic { action } => {
            let result = match action {
                MicAction::Mute => audio::mic_toggle_mute(),
            };
            match result {
                Ok(state) => {
                    let event = OsdEvent::from_mic(state.muted);
                    notify_daemon_best_effort(&socket_path, &event);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("level mikrofon hatası: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Brightness { action } => {
            let result = match action {
                BrightnessAction::Up { step } => brightness::brightness_up(step),
                BrightnessAction::Down { step } => brightness::brightness_down(step),
            };
            match result {
                Ok(percent) => {
                    let event = OsdEvent::from_brightness(percent);
                    notify_daemon_best_effort(&socket_path, &event);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("level parlaklık hatası: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Media { action } => match media::execute_media_action(action) {
            Ok(event) => {
                notify_daemon_best_effort(&socket_path, &event);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("level medya hatası: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Capslock => match leds::read_led_state(LedKind::Capslock) {
            Ok(active) => {
                let event = OsdEvent::from_capslock(active);
                notify_daemon_best_effort(&socket_path, &event);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("level capslock hatası: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Numlock => match leds::read_led_state(LedKind::Numlock) {
            Ok(active) => {
                let event = OsdEvent::from_numlock(active);
                notify_daemon_best_effort(&socket_path, &event);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("level numlock hatası: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Custom {
            icon,
            value,
            max_value,
            label,
            accent,
            timeout_ms,
        } => {
            let event = OsdEvent {
                icon,
                value,
                max_value,
                label,
                accent,
                timeout_ms,
            }
            .sanitized();

            match ipc::send_event(&socket_path, &event) {
                Ok(()) => ExitCode::SUCCESS,
                Err(IpcError::DaemonUnavailable(_)) => {
                    eprintln!("level: daemon çalışmıyor (önce 'level daemon' başlatın).");
                    ExitCode::FAILURE
                }
                Err(err) => {
                    eprintln!("level gönderim hatası: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

/// Donanım eylemi (ses/parlaklık/medya) gerçekleştikten sonra daemon'a olayı iletir.
/// Daemon çalışmıyorsa donanım eylemi yine geçerlidir ve istemci sessizce başarıyla çıkar.
fn notify_daemon_best_effort(socket_path: &std::path::Path, event: &OsdEvent) {
    if let Err(err) = ipc::send_event(socket_path, event)
        && !matches!(err, IpcError::DaemonUnavailable(_))
    {
        eprintln!("level uyarı: OSD olayı iletilemedi: {err}");
    }
}
