use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::protocol::{DEFAULT_TIMEOUT_MS, MAX_TIMEOUT_MS, MIN_TIMEOUT_MS};
use crate::render::theme::{Position, Rgba, Theme};

const DEFAULT_CONFIG_REL: &str = "level/config.toml";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorsConfig {
    pub background: Option<String>,
    pub border_normal: Option<String>,
    pub border_alert: Option<String>,
    pub track: Option<String>,
    pub fill_normal: Option<String>,
    pub fill_muted: Option<String>,
    pub fill_warning: Option<String>,
    pub text_primary: Option<String>,
    pub text_secondary: Option<String>,
    pub icon_normal: Option<String>,
    pub icon_alert: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub position: Position,
    pub margin: i32,
    pub width: u32,
    pub height: u32,
    pub corner_radius: f32,
    pub bar_height: f32,
    pub font_size: f32,
    pub timeout_ms: u64,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    pub background_opacity: f32,
    pub colors: ColorsConfig,
}

impl Default for Config {
    fn default() -> Self {
        let theme = Theme::default();
        Self {
            position: theme.position,
            margin: theme.margin,
            width: theme.width,
            height: theme.height,
            corner_radius: theme.corner_radius,
            bar_height: theme.bar_height,
            font_size: theme.font_size,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            fade_in_ms: theme.fade_in_ms,
            fade_out_ms: theme.fade_out_ms,
            background_opacity: 0.88,
            colors: ColorsConfig::default(),
        }
    }
}

impl Config {
    pub fn default_path() -> Option<PathBuf> {
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join(DEFAULT_CONFIG_REL));
        }
        let home = env::var_os("HOME")?;
        if home.is_empty() {
            return None;
        }
        Some(PathBuf::from(home).join(".config").join(DEFAULT_CONFIG_REL))
    }

    /// Yapılandırma dosyasını okur. Dosya yoksa sessizce varsayılanları döndürür;
    /// dosya hatalıysa stderr'e uyarı yazıp varsayılanlarla güvenli biçimde devam eder.
    pub fn load(explicit_path: Option<&Path>) -> Self {
        let Some(path) = explicit_path.map(PathBuf::from).or_else(Self::default_path) else {
            return Self::default();
        };

        let raw = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if explicit_path.is_some() {
                    eprintln!(
                        "level uyarı: yapılandırma dosyası bulunamadı ({}): varsayılanlar kullanılıyor.",
                        path.display()
                    );
                }
                return Self::default();
            }
            Err(err) => {
                eprintln!(
                    "level uyarı: yapılandırma okunamadı ({}): {err}; varsayılanlar kullanılıyor.",
                    path.display()
                );
                return Self::default();
            }
        };

        match Self::parse_toml(&raw) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!(
                    "level uyarı: TOML yapılandırması geçersiz ({}): {err}; varsayılanlar kullanılıyor.",
                    path.display()
                );
                Self::default()
            }
        }
    }

    pub fn parse_toml(raw: &str) -> Result<Self, toml::de::Error> {
        let cfg: Self = toml::from_str(raw)?;
        Ok(cfg.sanitized())
    }

    pub fn sanitized(mut self) -> Self {
        self.margin = self.margin.clamp(0, 300);
        self.width = self.width.clamp(160, 480);
        self.height = self.height.clamp(32, 96);
        self.corner_radius = self.corner_radius.clamp(0.0, (self.height as f32) * 0.5);
        self.bar_height = self.bar_height.clamp(2.0, 16.0);
        self.font_size = self.font_size.clamp(8.0, 28.0);
        self.timeout_ms = self.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
        self.fade_in_ms = self.fade_in_ms.clamp(0, 1000);
        self.fade_out_ms = self.fade_out_ms.clamp(0, 1000);
        self.background_opacity = self.background_opacity.clamp(0.1, 1.0);
        self
    }

    pub fn to_theme(&self) -> Theme {
        let mut theme = Theme {
            position: self.position,
            margin: self.margin,
            width: self.width,
            height: self.height,
            corner_radius: self.corner_radius,
            bar_height: self.bar_height,
            font_size: self.font_size,
            default_timeout_ms: self.timeout_ms,
            fade_in_ms: self.fade_in_ms,
            fade_out_ms: self.fade_out_ms,
            ..Theme::default()
        };

        let bg_alpha = (self.background_opacity.clamp(0.1, 1.0) * 255.0).round() as u8;
        theme.background.a = bg_alpha;

        apply_hex(&mut theme.background, &self.colors.background);
        apply_hex(&mut theme.border_normal, &self.colors.border_normal);
        apply_hex(&mut theme.border_alert, &self.colors.border_alert);
        apply_hex(&mut theme.track, &self.colors.track);
        apply_hex(&mut theme.fill_normal, &self.colors.fill_normal);
        apply_hex(&mut theme.fill_muted, &self.colors.fill_muted);
        apply_hex(&mut theme.fill_warning, &self.colors.fill_warning);
        apply_hex(&mut theme.text_primary, &self.colors.text_primary);
        apply_hex(&mut theme.text_secondary, &self.colors.text_secondary);
        apply_hex(&mut theme.icon_normal, &self.colors.icon_normal);
        apply_hex(&mut theme.icon_alert, &self.colors.icon_alert);

        theme
    }
}

fn apply_hex(target: &mut Rgba, raw: &Option<String>) {
    if let Some(hex) = raw
        && let Some(parsed) = parse_hex_color(hex, target.a)
    {
        *target = parsed;
    }
}

/// `#RRGGBB` veya `#RRGGBBAA` hex renk kodunu ayrıştırır.
pub fn parse_hex_color(raw: &str, default_alpha: u8) -> Option<Rgba> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Rgba::new(r, g, b, default_alpha))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Rgba::new(r, g, b, a))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_rgb_and_rgba() {
        assert_eq!(
            parse_hex_color("#d6b88d", 255),
            Some(Rgba::new(0xd6, 0xb8, 0x8d, 255))
        );
        assert_eq!(
            parse_hex_color("#14161ae0", 255),
            Some(Rgba::new(0x14, 0x16, 0x1a, 0xe0))
        );
        assert_eq!(parse_hex_color("#zzz", 255), None);
    }

    #[test]
    fn parses_partial_toml_and_clamps_out_of_range_values() {
        let raw = r##"
            position = "top"
            margin = 30
            width = 240
            height = 44
            timeout_ms = 2000
            fade_in_ms = 120
            fade_out_ms = 180
            background_opacity = 0.92

            [colors]
            fill_normal = "#88c0d0"
            background = "#101218cc"
        "##;

        let cfg = Config::parse_toml(raw).unwrap();
        let theme = cfg.to_theme();

        assert_eq!(theme.position, Position::Top);
        assert_eq!(theme.margin, 30);
        assert_eq!(theme.width, 240);
        assert_eq!(theme.height, 44);
        assert_eq!(theme.default_timeout_ms, 2000);
        assert_eq!(theme.fade_in_ms, 120);
        assert_eq!(theme.fade_out_ms, 180);
        assert_eq!(theme.fill_normal, Rgba::new(0x88, 0xc0, 0xd0, 255));
        assert_eq!(theme.background, Rgba::new(0x10, 0x12, 0x18, 0xcc));
    }

    #[test]
    fn clamps_extreme_config_values_safely() {
        let raw = r#"
            width = 9999
            height = 5
            fade_in_ms = 50000
            timeout_ms = 1
        "#;
        let cfg = Config::parse_toml(raw).unwrap();
        assert_eq!(cfg.width, 480);
        assert_eq!(cfg.height, 32);
        assert_eq!(cfg.fade_in_ms, 1000);
        assert_eq!(cfg.timeout_ms, MIN_TIMEOUT_MS);
    }
}
