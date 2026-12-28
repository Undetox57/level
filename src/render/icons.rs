use std::f32::consts::TAU;

use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::protocol::IconKind;
use crate::render::rounded_rect_path;
use crate::render::theme::Rgba;

/// 24x24 mantıksal koordinat uzayında saf Rust vektör ikonları çizer.
pub fn draw_icon(
    pixmap: &mut Pixmap,
    icon: IconKind,
    x: f32,
    y: f32,
    size: f32,
    scale: f32,
    color: Rgba,
) {
    let unit = size / 24.0;
    let transform = Transform::from_scale(unit, unit)
        .post_translate(x, y)
        .post_scale(scale, scale);

    let mut fill_paint = Paint::default();
    fill_paint.set_color(color.to_skia());
    fill_paint.anti_alias = true;

    let mut stroke_paint = Paint::default();
    stroke_paint.set_color(color.to_skia());
    stroke_paint.anti_alias = true;

    match icon {
        IconKind::VolumeLow => {
            draw_speaker_body(pixmap, &fill_paint, transform);
            draw_sound_waves(pixmap, &stroke_paint, transform, 1);
        }
        IconKind::VolumeMedium => {
            draw_speaker_body(pixmap, &fill_paint, transform);
            draw_sound_waves(pixmap, &stroke_paint, transform, 2);
        }
        IconKind::VolumeHigh => {
            draw_speaker_body(pixmap, &fill_paint, transform);
            draw_sound_waves(pixmap, &stroke_paint, transform, 3);
        }
        IconKind::VolumeMuted => {
            draw_speaker_body(pixmap, &fill_paint, transform);
            draw_mute_cross(pixmap, &stroke_paint, transform);
        }
        IconKind::MicOn => {
            draw_microphone(pixmap, &fill_paint, &stroke_paint, transform, false);
        }
        IconKind::MicOff => {
            draw_microphone(pixmap, &fill_paint, &stroke_paint, transform, true);
        }
        IconKind::Brightness => {
            draw_sun(pixmap, &fill_paint, &stroke_paint, transform);
        }
        IconKind::Capslock => {
            draw_capslock(pixmap, &stroke_paint, transform);
        }
        IconKind::Numlock => {
            draw_numlock(pixmap, &stroke_paint, transform);
        }
        IconKind::MediaPlay => {
            draw_media_play(pixmap, &fill_paint, transform);
        }
        IconKind::MediaPause => {
            draw_media_pause(pixmap, &fill_paint, transform);
        }
        IconKind::MediaNext => {
            draw_media_next(pixmap, &fill_paint, transform);
        }
        IconKind::MediaPrev => {
            draw_media_prev(pixmap, &fill_paint, transform);
        }
        IconKind::MediaStop => {
            draw_media_stop(pixmap, &fill_paint, transform);
        }
    }
}

fn round_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

fn draw_speaker_body(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(2.8, 9.2);
    pb.line_to(6.8, 9.2);
    pb.line_to(11.8, 4.8);
    pb.line_to(11.8, 19.2);
    pb.line_to(6.8, 14.8);
    pb.line_to(2.8, 14.8);
    pb.close();

    if let Some(path) = pb.finish() {
        pixmap.fill_path(&path, paint, FillRule::Winding, transform, None);
    }
}

fn draw_sound_waves(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform, level: u8) {
    let stroke = round_stroke(1.85);

    if level >= 1 {
        let mut pb = PathBuilder::new();
        pb.move_to(14.8, 9.3);
        pb.cubic_to(16.7, 10.8, 16.7, 13.2, 14.8, 14.7);
        stroke_path(pixmap, pb.finish(), paint, &stroke, transform);
    }
    if level >= 2 {
        let mut pb = PathBuilder::new();
        pb.move_to(17.3, 6.9);
        pb.cubic_to(20.1, 9.5, 20.1, 14.5, 17.3, 17.1);
        stroke_path(pixmap, pb.finish(), paint, &stroke, transform);
    }
    if level >= 3 {
        let mut pb = PathBuilder::new();
        pb.move_to(19.7, 4.6);
        pb.cubic_to(23.2, 8.3, 23.2, 15.7, 19.7, 19.4);
        stroke_path(pixmap, pb.finish(), paint, &stroke, transform);
    }
}

fn draw_mute_cross(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let stroke = round_stroke(2.0);
    let mut pb = PathBuilder::new();
    pb.move_to(15.2, 9.0);
    pb.line_to(21.2, 15.0);
    pb.move_to(21.2, 9.0);
    pb.line_to(15.2, 15.0);
    stroke_path(pixmap, pb.finish(), paint, &stroke, transform);
}

fn draw_microphone(
    pixmap: &mut Pixmap,
    fill_paint: &Paint<'_>,
    stroke_paint: &Paint<'_>,
    transform: Transform,
    muted: bool,
) {
    if let Some(capsule) = rounded_rect_path(9.0, 3.0, 6.0, 10.0, 3.0) {
        pixmap.fill_path(&capsule, fill_paint, FillRule::Winding, transform, None);
    }

    let stroke = round_stroke(1.8);
    let mut pb = PathBuilder::new();
    pb.move_to(6.0, 10.8);
    pb.cubic_to(6.0, 15.6, 8.7, 17.2, 12.0, 17.2);
    pb.cubic_to(15.3, 17.2, 18.0, 15.6, 18.0, 10.8);
    pb.move_to(12.0, 17.2);
    pb.line_to(12.0, 20.8);
    pb.move_to(8.5, 20.8);
    pb.line_to(15.5, 20.8);
    stroke_path(pixmap, pb.finish(), stroke_paint, &stroke, transform);

    if muted {
        let slash_stroke = round_stroke(2.1);
        let mut slash = PathBuilder::new();
        slash.move_to(4.2, 4.2);
        slash.line_to(19.8, 19.8);
        stroke_path(
            pixmap,
            slash.finish(),
            stroke_paint,
            &slash_stroke,
            transform,
        );
    }
}

fn draw_sun(
    pixmap: &mut Pixmap,
    fill_paint: &Paint<'_>,
    stroke_paint: &Paint<'_>,
    transform: Transform,
) {
    if let Some(core) = PathBuilder::from_circle(12.0, 12.0, 4.3) {
        pixmap.fill_path(&core, fill_paint, FillRule::Winding, transform, None);
    }

    let stroke = round_stroke(1.9);
    let mut pb = PathBuilder::new();
    for i in 0..8 {
        let angle = (i as f32) * (TAU / 8.0);
        let (sin, cos) = angle.sin_cos();
        pb.move_to(12.0 + cos * 7.2, 12.0 + sin * 7.2);
        pb.line_to(12.0 + cos * 9.8, 12.0 + sin * 9.8);
    }
    stroke_path(pixmap, pb.finish(), stroke_paint, &stroke, transform);
}

fn draw_capslock(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let stroke = round_stroke(1.9);
    let mut pb = PathBuilder::new();
    pb.move_to(12.0, 3.8);
    pb.line_to(19.4, 11.4);
    pb.line_to(15.2, 11.4);
    pb.line_to(15.2, 15.8);
    pb.line_to(8.8, 15.8);
    pb.line_to(8.8, 11.4);
    pb.line_to(4.6, 11.4);
    pb.close();
    stroke_path(pixmap, pb.finish(), paint, &stroke, transform);

    let base_stroke = round_stroke(2.2);
    let mut base = PathBuilder::new();
    base.move_to(8.4, 19.6);
    base.line_to(15.6, 19.6);
    stroke_path(pixmap, base.finish(), paint, &base_stroke, transform);
}

fn draw_numlock(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let frame_stroke = round_stroke(1.8);
    if let Some(frame) = rounded_rect_path(4.0, 4.0, 16.0, 16.0, 3.2) {
        pixmap.stroke_path(&frame, paint, &frame_stroke, transform, None);
    }

    // Tuş kapağı içinde keskin "1" sembolü
    let digit_stroke = round_stroke(2.0);
    let mut pb = PathBuilder::new();
    pb.move_to(10.0, 10.2);
    pb.line_to(12.2, 8.0);
    pb.line_to(12.2, 16.0);
    pb.move_to(9.8, 16.0);
    pb.line_to(14.6, 16.0);
    stroke_path(pixmap, pb.finish(), paint, &digit_stroke, transform);
}

fn draw_media_play(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(7.0, 4.8);
    pb.line_to(19.2, 12.0);
    pb.line_to(7.0, 19.2);
    pb.close();
    if let Some(path) = pb.finish() {
        pixmap.fill_path(&path, paint, FillRule::Winding, transform, None);
    }
}

fn draw_media_pause(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    if let Some(left) = rounded_rect_path(6.2, 5.0, 4.0, 14.0, 1.4) {
        pixmap.fill_path(&left, paint, FillRule::Winding, transform, None);
    }
    if let Some(right) = rounded_rect_path(13.8, 5.0, 4.0, 14.0, 1.4) {
        pixmap.fill_path(&right, paint, FillRule::Winding, transform, None);
    }
}

fn draw_media_next(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(5.0, 5.4);
    pb.line_to(15.2, 12.0);
    pb.line_to(5.0, 18.6);
    pb.close();
    if let Some(tri) = pb.finish() {
        pixmap.fill_path(&tri, paint, FillRule::Winding, transform, None);
    }
    if let Some(bar) = rounded_rect_path(16.6, 5.4, 2.6, 13.2, 1.1) {
        pixmap.fill_path(&bar, paint, FillRule::Winding, transform, None);
    }
}

fn draw_media_prev(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    if let Some(bar) = rounded_rect_path(4.8, 5.4, 2.6, 13.2, 1.1) {
        pixmap.fill_path(&bar, paint, FillRule::Winding, transform, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(19.0, 5.4);
    pb.line_to(8.8, 12.0);
    pb.line_to(19.0, 18.6);
    pb.close();
    if let Some(tri) = pb.finish() {
        pixmap.fill_path(&tri, paint, FillRule::Winding, transform, None);
    }
}

fn draw_media_stop(pixmap: &mut Pixmap, paint: &Paint<'_>, transform: Transform) {
    if let Some(square) = rounded_rect_path(6.0, 6.0, 12.0, 12.0, 2.2) {
        pixmap.fill_path(&square, paint, FillRule::Winding, transform, None);
    }
}

fn stroke_path(
    pixmap: &mut Pixmap,
    path: Option<Path>,
    paint: &Paint<'_>,
    stroke: &Stroke,
    transform: Transform,
) {
    if let Some(path) = path {
        pixmap.stroke_path(&path, paint, stroke, transform, None);
    }
}
