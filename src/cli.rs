use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::protocol::{AccentMode, DEFAULT_MAX_VALUE, IconKind};

#[derive(Debug, Parser)]
#[command(
    name = "level",
    version,
    about = "Saf Rust, sıfır gecikmeli ve tıklama geçirgen Wayland Donanım OSD aracı"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Arka plan OSD servisini başlatır ($XDG_RUNTIME_DIR/level.sock)
    Daemon {
        /// Özel TOML yapılandırma dosyası yolu (varsayılan: ~/.config/level/config.toml)
        #[arg(long)]
        config: Option<PathBuf>,
        /// Harici ses/mikrofon değişikliklerini (pactl subscribe) pasif izlemeyi kapatır
        #[arg(long)]
        no_watch_audio: bool,
        /// CapsLock / NumLock LED değişikliklerini pasif izlemeyi kapatır
        #[arg(long)]
        no_watch_leds: bool,
    },
    /// PipeWire/WirePlumber ses çıkışını kontrol eder (wpctl)
    Volume {
        /// Üst sınırı %100 yerine %150'ye çıkarır
        #[arg(long, global = true)]
        allow_boost: bool,
        #[command(subcommand)]
        action: VolumeAction,
    },
    /// Varsayılan mikrofon durumunu kontrol eder (wpctl)
    Mic {
        #[command(subcommand)]
        action: MicAction,
    },
    /// Ekran parlaklığını kontrol eder (brightnessctl)
    Brightness {
        #[command(subcommand)]
        action: BrightnessAction,
    },
    /// Medya oynatıcıyı kontrol eder (playerctl)
    Media {
        #[command(subcommand)]
        action: MediaAction,
    },
    /// Güncel CapsLock durumunu OSD üzerinde gösterir
    Capslock,
    /// Güncel NumLock durumunu OSD üzerinde gösterir
    Numlock,
    /// Özel bir OSD olayı gönderir (test ve betikler için)
    Custom {
        /// Gösterilecek vektör ikon adı
        #[arg(long)]
        icon: IconKind,
        /// İsteğe bağlı ilerleme çubuğu değeri (0..=150)
        #[arg(long)]
        value: Option<u16>,
        /// İlerleme çubuğu tepe değeri (varsayılan: 100)
        #[arg(long, default_value_t = DEFAULT_MAX_VALUE)]
        max_value: u16,
        /// Sağ tarafta gösterilecek etiket metni
        #[arg(long)]
        label: String,
        /// Vurgu modu (normal, muted, warning)
        #[arg(long, default_value_t = AccentMode::Normal)]
        accent: AccentMode,
        /// Ekranda kalma süresi (milisaniye, varsayılan: 1500)
        #[arg(long)]
        timeout_ms: Option<u64>,
    },
}

#[derive(Debug, Subcommand)]
pub enum VolumeAction {
    /// Sesi belirtilen yüzde kadar artırır (varsayılan: 5)
    Up {
        #[arg(default_value_t = 5)]
        step: u8,
    },
    /// Sesi belirtilen yüzde kadar azaltır (varsayılan: 5)
    Down {
        #[arg(default_value_t = 5)]
        step: u8,
    },
    /// Ses çıkışını susturur veya açar
    Mute,
}

#[derive(Debug, Subcommand)]
pub enum MicAction {
    /// Varsayılan mikrofonu susturur veya açar
    Mute,
}

#[derive(Debug, Subcommand)]
pub enum BrightnessAction {
    /// Parlaklığı belirtilen yüzde kadar artırır (varsayılan: 5)
    Up {
        #[arg(default_value_t = 5)]
        step: u8,
    },
    /// Parlaklığı belirtilen yüzde kadar azaltır (varsayılan: 5)
    Down {
        #[arg(default_value_t = 5)]
        step: u8,
    },
}

#[derive(Debug, Subcommand)]
pub enum MediaAction {
    /// Oynat / Duraklat geçişi yapar
    PlayPause,
    /// Oynatmayı başlatır
    Play,
    /// Oynatmayı duraklatır
    Pause,
    /// Sonraki parçaya geçer
    Next,
    /// Önceki parçaya döner
    Prev,
    /// Oynatmayı durdurur
    Stop,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_volume_up_with_default_step_and_boost() {
        let cli = Cli::try_parse_from(["level", "volume", "up", "--allow-boost"]).unwrap();
        match cli.command {
            Command::Volume {
                allow_boost,
                action: VolumeAction::Up { step },
            } => {
                assert!(allow_boost);
                assert_eq!(step, 5);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_volume_down_with_custom_step() {
        let cli = Cli::try_parse_from(["level", "volume", "down", "10"]).unwrap();
        match cli.command {
            Command::Volume {
                allow_boost,
                action: VolumeAction::Down { step },
            } => {
                assert!(!allow_boost);
                assert_eq!(step, 10);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_daemon_watcher_flags_and_phase2_commands() {
        let daemon = Cli::try_parse_from(["level", "daemon", "--no-watch-leds"]).unwrap();
        match daemon.command {
            Command::Daemon {
                config,
                no_watch_audio,
                no_watch_leds,
            } => {
                assert!(config.is_none());
                assert!(!no_watch_audio);
                assert!(no_watch_leds);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let media = Cli::try_parse_from(["level", "media", "play-pause"]).unwrap();
        assert!(matches!(
            media.command,
            Command::Media {
                action: MediaAction::PlayPause
            }
        ));

        let caps = Cli::try_parse_from(["level", "capslock"]).unwrap();
        assert!(matches!(caps.command, Command::Capslock));
    }

    #[test]
    fn parses_custom_command() {
        let cli = Cli::try_parse_from([
            "level",
            "custom",
            "--icon",
            "brightness",
            "--value",
            "72",
            "--label",
            "72%",
        ])
        .unwrap();
        match cli.command {
            Command::Custom {
                icon,
                value,
                max_value,
                label,
                accent,
                timeout_ms,
            } => {
                assert_eq!(icon, IconKind::Brightness);
                assert_eq!(value, Some(72));
                assert_eq!(max_value, 100);
                assert_eq!(label, "72%");
                assert_eq!(accent, AccentMode::Normal);
                assert_eq!(timeout_ms, None);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
