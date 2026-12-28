use std::fs;
use std::path::PathBuf;
use std::process::Command;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use tiny_skia::Pixmap;

use crate::render::theme::Rgba;

const FALLBACK_FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
];

pub struct TextRenderer {
    font: Option<FontVec>,
}

pub struct TextDrawParams {
    pub x: f32,
    pub center_y: f32,
    pub font_size: f32,
    pub scale: f32,
    pub color: Rgba,
}

impl TextRenderer {
    pub fn load_system() -> Self {
        let font = resolve_font_path()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| FontVec::try_from_vec(bytes).ok());
        Self { font }
    }

    pub fn measure_width(&self, text: &str, font_size: f32) -> f32 {
        let Some(font) = &self.font else {
            return 0.0;
        };
        let scaled = font.as_scaled(PxScale::from(font_size));
        let mut width = 0.0_f32;
        let mut prev = None;

        for ch in text.chars() {
            let glyph_id = scaled.glyph_id(ch);
            if let Some(prev_id) = prev {
                width += scaled.kern(prev_id, glyph_id);
            }
            width += scaled.h_advance(glyph_id);
            prev = Some(glyph_id);
        }

        width
    }

    /// Metni verilen mantıksal koordinatlara (dikey olarak `center_y` hizalı) çizer.
    pub fn draw_text_centered_y(&self, pixmap: &mut Pixmap, text: &str, params: TextDrawParams) {
        let Some(font) = &self.font else {
            return;
        };

        let px_scale = PxScale::from(params.font_size * params.scale);
        let scaled = font.as_scaled(px_scale);

        // Görsel dikey ortalama için cap-height benzeri üst/alt metrik dengesi.
        let ascent = scaled.ascent();
        let descent = scaled.descent();
        let baseline_y = params.center_y * params.scale + (ascent + descent) * 0.36;

        let mut cursor_x = params.x * params.scale;
        let mut prev = None;

        let pix_w = pixmap.width() as i32;
        let pix_h = pixmap.height() as i32;
        let data = pixmap.data_mut();

        for ch in text.chars() {
            let glyph_id = scaled.glyph_id(ch);
            if let Some(prev_id) = prev {
                cursor_x += scaled.kern(prev_id, glyph_id);
            }

            let glyph = glyph_id.with_scale_and_position(px_scale, point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let origin_x = bounds.min.x.floor() as i32;
                let origin_y = bounds.min.y.floor() as i32;

                outlined.draw(|gx, gy, coverage| {
                    let coverage = coverage.clamp(0.0, 1.0);
                    if coverage <= 0.001 {
                        return;
                    }
                    let px = origin_x + gx as i32;
                    let py = origin_y + gy as i32;
                    if px < 0 || py < 0 || px >= pix_w || py >= pix_h {
                        return;
                    }
                    let idx = ((py as usize) * (pix_w as usize) + (px as usize)) * 4;
                    blend_premultiplied_rgba(&mut data[idx..idx + 4], params.color, coverage);
                });
            }

            cursor_x += scaled.h_advance(glyph_id);
            prev = Some(glyph_id);
        }
    }
}

fn resolve_font_path() -> Option<PathBuf> {
    if let Ok(output) = Command::new("fc-match")
        .args(["-f", "%{file}\n", "sans"])
        .output()
        && output.status.success()
    {
        let candidate = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !candidate.is_empty() {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }

    FALLBACK_FONT_PATHS
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn blend_premultiplied_rgba(dst: &mut [u8], src: Rgba, coverage: f32) {
    let src_a = (f32::from(src.a) / 255.0) * coverage;
    let inv_a = 1.0 - src_a;

    let src_r = (f32::from(src.r) / 255.0) * src_a;
    let src_g = (f32::from(src.g) / 255.0) * src_a;
    let src_b = (f32::from(src.b) / 255.0) * src_a;

    let dst_r = f32::from(dst[0]) / 255.0;
    let dst_g = f32::from(dst[1]) / 255.0;
    let dst_b = f32::from(dst[2]) / 255.0;
    let dst_a = f32::from(dst[3]) / 255.0;

    let out_a = (src_a + dst_a * inv_a).clamp(0.0, 1.0);
    let out_r = (src_r + dst_r * inv_a).clamp(0.0, out_a);
    let out_g = (src_g + dst_g * inv_a).clamp(0.0, out_a);
    let out_b = (src_b + dst_b * inv_a).clamp(0.0, out_a);

    dst[0] = (out_r * 255.0).round() as u8;
    dst[1] = (out_g * 255.0).round() as u8;
    dst[2] = (out_b * 255.0).round() as u8;
    dst[3] = (out_a * 255.0).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_system_font_and_measures_turkish_text() {
        let text = TextRenderer::load_system();
        if text.font.is_some() {
            assert!(text.measure_width("Sessiz", 13.5) > 20.0);
            assert!(text.measure_width("Açık", 13.5) > 15.0);
            assert!(text.measure_width("Kapalı", 13.5) > 20.0);
        }
    }
}
