use serde::{Deserialize, Serialize};
use tiny_skia::Color;

use crate::protocol::{AccentMode, DEFAULT_TIMEOUT_MS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    #[default]
    Bottom,
    Top,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_skia(self) -> Color {
        Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// Soft-Edge Koyu Tema ve görünüm sabitleri (`~/.config/level/config.toml` ile özelleştirilebilir).
#[derive(Debug, Clone)]
pub struct Theme {
    pub position: Position,
    pub margin: i32,
    pub width: u32,
    pub height: u32,
    pub corner_radius: f32,
    pub bar_height: f32,
    pub font_size: f32,
    pub default_timeout_ms: u64,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    pub background: Rgba,
    pub border_normal: Rgba,
    pub border_alert: Rgba,
    pub track: Rgba,
    pub fill_normal: Rgba,
    pub fill_muted: Rgba,
    pub fill_warning: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub icon_normal: Rgba,
    pub icon_alert: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            position: Position::Bottom,
            margin: 44,
            width: 224,
            height: 42,
            corner_radius: 12.0,
            bar_height: 5.0,
            font_size: 12.0,
            default_timeout_ms: DEFAULT_TIMEOUT_MS,
            fade_in_ms: 110,
            fade_out_ms: 160,
            // #14161a @ %88 opaklık (224 / 255)
            background: Rgba::new(0x14, 0x16, 0x1a, 224),
            // #2d313b
            border_normal: Rgba::new(0x2d, 0x31, 0x3b, 255),
            // Yumuşak #e06c75 vurgusu (sessiz veya %100 üstü boost)
            border_alert: Rgba::new(0xe0, 0x6c, 0x75, 230),
            // #1f2229
            track: Rgba::new(0x1f, 0x22, 0x29, 255),
            // #d6b88d (normal aktif dolgu)
            fill_normal: Rgba::new(0xd6, 0xb8, 0x8d, 255),
            // #9aa0aa (sessiz/pasif dolgu — boost uyarısı ile net ayrışır)
            fill_muted: Rgba::new(0x9a, 0xa0, 0xaa, 215),
            // #e06c75 (%100 üstü boost uyarısı)
            fill_warning: Rgba::new(0xe0, 0x6c, 0x75, 255),
            // #e6e8ec
            text_primary: Rgba::new(0xe6, 0xe8, 0xec, 255),
            // #9aa0aa
            text_secondary: Rgba::new(0x9a, 0xa0, 0xaa, 255),
            // #e6e8ec
            icon_normal: Rgba::new(0xe6, 0xe8, 0xec, 255),
            // #e06c75
            icon_alert: Rgba::new(0xe0, 0x6c, 0x75, 255),
        }
    }
}

impl Theme {
    pub fn border_color(&self, accent: AccentMode) -> Rgba {
        match accent {
            AccentMode::Normal => self.border_normal,
            AccentMode::Muted | AccentMode::Warning => self.border_alert,
        }
    }

    pub fn fill_color(&self, accent: AccentMode) -> Rgba {
        match accent {
            AccentMode::Normal => self.fill_normal,
            AccentMode::Muted => self.fill_muted,
            AccentMode::Warning => self.fill_warning,
        }
    }

    pub fn icon_color(&self, accent: AccentMode) -> Rgba {
        match accent {
            AccentMode::Normal => self.icon_normal,
            AccentMode::Muted | AccentMode::Warning => self.icon_alert,
        }
    }

    pub fn label_color(&self, accent: AccentMode) -> Rgba {
        match accent {
            AccentMode::Normal => self.text_primary,
            AccentMode::Muted => self.text_secondary,
            AccentMode::Warning => self.icon_alert,
        }
    }
}
