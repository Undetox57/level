pub mod icons;
pub mod text;
pub mod theme;

use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::protocol::OsdEvent;
use crate::render::icons::draw_icon;
use crate::render::text::{TextDrawParams, TextRenderer};
use crate::render::theme::Theme;

const KAPPA: f32 = 0.552_284_8;
const PAD_X: f32 = 13.0;
const ICON_SIZE: f32 = 17.0;
const ICON_GAP: f32 = 10.0;
const LABEL_GAP: f32 = 10.0;
const MIN_LABEL_ZONE: f32 = 36.0;

pub struct Renderer {
    theme: Theme,
    text: TextRenderer,
}

impl Renderer {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            text: TextRenderer::load_system(),
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn render(&self, event: &OsdEvent, scale: u32) -> Option<Pixmap> {
        let scale = scale.max(1);
        let width_px = self.theme.width.saturating_mul(scale);
        let height_px = self.theme.height.saturating_mul(scale);
        let mut pixmap = Pixmap::new(width_px, height_px)?;

        let scale_f = scale as f32;
        let logical_w = self.theme.width as f32;
        let logical_h = self.theme.height as f32;
        let transform = Transform::from_scale(scale_f, scale_f);

        // 1. Kart arka planı (#14161a @ %88 opaklık, 14px köşe yuvarlatma)
        if let Some(card) = rounded_rect_path(
            0.5,
            0.5,
            logical_w - 1.0,
            logical_h - 1.0,
            self.theme.corner_radius,
        ) {
            let mut bg_paint = Paint::default();
            bg_paint.set_color(self.theme.background.to_skia());
            bg_paint.anti_alias = true;
            pixmap.fill_path(&card, &bg_paint, FillRule::Winding, transform, None);

            // 2. 1px kenarlık
            let mut border_paint = Paint::default();
            border_paint.set_color(self.theme.border_color(event.accent).to_skia());
            border_paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            pixmap.stroke_path(&card, &border_paint, &stroke, transform, None);
        }

        let center_y = logical_h * 0.5;
        let icon_color = self.theme.icon_color(event.accent);
        let label_color = self.theme.label_color(event.accent);

        if let Some(ratio) = event.progress_ratio() {
            // İlerleme çubuklu yatay yerleşim: [ikon] [çubuk] [sağ etiket]
            let icon_x = PAD_X;
            let icon_y = center_y - ICON_SIZE * 0.5;
            draw_icon(
                &mut pixmap,
                event.icon,
                icon_x,
                icon_y,
                ICON_SIZE,
                scale_f,
                icon_color,
            );

            let measured_label = self.text.measure_width(&event.label, self.theme.font_size);
            let label_zone = measured_label.max(MIN_LABEL_ZONE).min(logical_w * 0.38);
            let label_right = logical_w - PAD_X;
            let label_x = (label_right - measured_label).max(logical_w - PAD_X - label_zone);

            let bar_x = icon_x + ICON_SIZE + ICON_GAP;
            let bar_right = (logical_w - PAD_X - label_zone - LABEL_GAP).max(bar_x + 24.0);
            let bar_w = bar_right - bar_x;
            let bar_h = self.theme.bar_height;
            let bar_y = center_y - bar_h * 0.5;
            let bar_r = bar_h * 0.5;

            if let Some(track) = rounded_rect_path(bar_x, bar_y, bar_w, bar_h, bar_r) {
                let mut track_paint = Paint::default();
                track_paint.set_color(self.theme.track.to_skia());
                track_paint.anti_alias = true;
                pixmap.fill_path(&track, &track_paint, FillRule::Winding, transform, None);
            }

            if ratio > 0.0 {
                let fill_w = (bar_w * ratio).max(bar_h).min(bar_w);
                if let Some(fill) = rounded_rect_path(bar_x, bar_y, fill_w, bar_h, bar_r) {
                    let mut fill_paint = Paint::default();
                    fill_paint.set_color(self.theme.fill_color(event.accent).to_skia());
                    fill_paint.anti_alias = true;
                    pixmap.fill_path(&fill, &fill_paint, FillRule::Winding, transform, None);
                }
            }

            self.text.draw_text_centered_y(
                &mut pixmap,
                &event.label,
                TextDrawParams {
                    x: label_x,
                    center_y,
                    font_size: self.theme.font_size,
                    scale: scale_f,
                    color: label_color,
                },
            );
        } else {
            // Durum-odaklı kart (ör. Mikrofon Açık/Kapalı, CapsLock): ortalanmış [ikon + etiket]
            let measured_label = self.text.measure_width(&event.label, self.theme.font_size);
            let total_w = if measured_label > 0.0 {
                ICON_SIZE + ICON_GAP + measured_label
            } else {
                ICON_SIZE
            };
            let start_x = ((logical_w - total_w) * 0.5).max(PAD_X);
            let icon_y = center_y - ICON_SIZE * 0.5;

            draw_icon(
                &mut pixmap,
                event.icon,
                start_x,
                icon_y,
                ICON_SIZE,
                scale_f,
                icon_color,
            );

            self.text.draw_text_centered_y(
                &mut pixmap,
                &event.label,
                TextDrawParams {
                    x: start_x + ICON_SIZE + ICON_GAP,
                    center_y,
                    font_size: self.theme.font_size,
                    scale: scale_f,
                    color: label_color,
                },
            );
        }

        Some(pixmap)
    }
}

/// Premultiplied RGBA (`tiny-skia`) verisini little-endian Wayland `wl_shm::Format::Argb8888`
/// (`[B, G, R, A]` premultiplied) düzenine dönüştürür ve isteğe bağlı genel opaklık uygular.
pub fn copy_pixmap_to_argb8888(pixmap: &Pixmap, dst: &mut [u8], opacity: f32) {
    let src = pixmap.data();
    debug_assert_eq!(src.len(), dst.len());

    let (src_chunks, _) = src.as_chunks::<4>();
    let (dst_chunks, _) = dst.as_chunks_mut::<4>();

    let alpha_u16 = (opacity.clamp(0.0, 1.0) * 255.0).round() as u16;
    if alpha_u16 >= 255 {
        for (src_px, dst_px) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
            dst_px[0] = src_px[2];
            dst_px[1] = src_px[1];
            dst_px[2] = src_px[0];
            dst_px[3] = src_px[3];
        }
        return;
    }

    if alpha_u16 == 0 {
        dst.fill(0);
        return;
    }

    for (src_px, dst_px) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
        dst_px[0] = ((u16::from(src_px[2]) * alpha_u16 + 127) / 255) as u8;
        dst_px[1] = ((u16::from(src_px[1]) * alpha_u16 + 127) / 255) as u8;
        dst_px[2] = ((u16::from(src_px[0]) * alpha_u16 + 127) / 255) as u8;
        dst_px[3] = ((u16::from(src_px[3]) * alpha_u16 + 127) / 255) as u8;
    }
}

pub(crate) fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let c = r * KAPPA;
    let x1 = x + w;
    let y1 = y + h;

    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + c, y, x1, y + r - c, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + c, x1 - r + c, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - c, y1, x, y1 - r + c, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::IconKind;

    #[test]
    fn renders_rounded_card_with_transparent_corners_and_opaque_center() {
        let renderer = Renderer::new(Theme::default());
        let event = OsdEvent::from_volume(65, false);
        let pixmap = renderer.render(&event, 1).unwrap();

        assert_eq!(pixmap.width(), 224);
        assert_eq!(pixmap.height(), 42);

        // Dış köşe (0,0) tamamen şeffaf olmalı (12px yuvarlatma)
        let corner = pixmap.pixel(0, 0).unwrap();
        assert_eq!(corner.alpha(), 0);

        // Kartın içi belirgin alfa taşımalı
        let interior = pixmap.pixel(112, 8).unwrap();
        assert!(interior.alpha() >= 200);
    }

    #[test]
    fn renders_all_icon_variants_and_hidpi_scale() {
        let renderer = Renderer::new(Theme::default());
        let events = [
            OsdEvent::from_volume(0, false),
            OsdEvent::from_volume(25, false),
            OsdEvent::from_volume(55, false),
            OsdEvent::from_volume(90, false),
            OsdEvent::from_volume(125, false),
            OsdEvent::from_volume(60, true),
            OsdEvent::from_mic(true),
            OsdEvent::from_mic(false),
            OsdEvent::from_brightness(75),
            OsdEvent::from_capslock(true),
            OsdEvent::from_numlock(false),
            OsdEvent::from_media(IconKind::MediaPlay, "Oynatılıyor", false),
            OsdEvent::from_media(IconKind::MediaPause, "Duraklatıldı", true),
            OsdEvent::from_media(IconKind::MediaNext, "Sonraki", false),
            OsdEvent::from_media(IconKind::MediaPrev, "Önceki", false),
            OsdEvent::from_media(IconKind::MediaStop, "Durduruldu", true),
        ];

        for event in &events {
            let pixmap = renderer.render(event, 2).unwrap();
            assert_eq!(pixmap.width(), 448);
            assert_eq!(pixmap.height(), 84);
        }
    }

    #[test]
    fn converts_rgba_to_wayland_argb8888() {
        let mut pixmap = Pixmap::new(1, 1).unwrap();
        pixmap.data_mut().copy_from_slice(&[10, 20, 30, 200]);

        let mut dst = [0u8; 4];
        copy_pixmap_to_argb8888(&pixmap, &mut dst, 1.0);
        assert_eq!(dst, [30, 20, 10, 200]);

        copy_pixmap_to_argb8888(&pixmap, &mut dst, 0.5);
        assert_eq!(dst, [15, 10, 5, 100]);

        copy_pixmap_to_argb8888(&pixmap, &mut dst, 0.0);
        assert_eq!(dst, [0, 0, 0, 0]);
    }
}
