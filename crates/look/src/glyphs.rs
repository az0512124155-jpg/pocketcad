//! Collected glyph artwork. Caption geometry adapted from VectorCraft (MIT OR Apache-2.0).
use egui::{Color32, Pos2, Rect, Stroke, Ui, pos2, vec2};
use solidcraft_ui_kit::icons::glyphs::Glyphs;
use solidcraft_ui_kit::window_chrome::Caption;

/// [`Glyphs::transport`]: a history transport mark centred on `c`.
pub fn transport_glyph(p: &egui::Painter, c: egui::Pos2, what: &str, col: Color32) {
    let tri = |dir: f32, dx: f32| {
        let pts = vec![pos2(c.x + dx - 4.0 * dir, c.y - 5.0), pos2(c.x + dx + 4.0 * dir, c.y), pos2(c.x + dx - 4.0 * dir, c.y + 5.0)];
        p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
    };
    let bar = |dx: f32| p.line_segment([pos2(c.x + dx, c.y - 5.0), pos2(c.x + dx, c.y + 5.0)], Stroke::new(1.6, col));
    match what {
        "first" => {
            bar(-5.0);
            tri(-1.0, 1.0);
        }
        "back" => tri(-1.0, 0.0),
        "forward" => tri(1.0, 0.0),
        // Play History: larger than the step arrows so it doesn't read as Forward, and two bars
        // while it plays.
        "play" => {
            let pts = vec![pos2(c.x - 4.5, c.y - 7.0), pos2(c.x + 6.5, c.y), pos2(c.x - 4.5, c.y + 7.0)];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        "pause" => {
            for dx in [-3.0, 3.0] {
                p.rect_filled(Rect::from_center_size(pos2(c.x + dx, c.y), vec2(3.0, 12.0)), 0.5, col);
            }
        }
        _ => {
            tri(1.0, -1.0);
            bar(5.0);
        }
    }
}

/// [`Glyphs::caption`]: a window caption button's mark centred on `at`.
pub fn paint_glyph(ui: &Ui, c: Caption, maximized: bool, at: egui::Pos2, s: Stroke) {
    let p = ui.painter();
    let g = Rect::from_center_size(at, vec2(10.0, 10.0));
    match c {
        Caption::Minimize => {
            p.line_segment([g.left_center(), g.right_center()], s);
        }
        // Restore: a front square with the corner of the one behind it.
        Caption::Maximize if maximized => {
            let front = Rect::from_min_max(g.min + vec2(0.0, 2.0), g.max - vec2(2.0, 0.0));
            p.rect_stroke(front, 0.0, s, egui::StrokeKind::Middle);
            p.line(vec![g.min + vec2(2.0, 2.0), g.min + vec2(2.0, 0.0), g.right_top(), g.max - vec2(0.0, 2.0), g.max - vec2(2.0, 2.0)], s);
        }
        Caption::Maximize => {
            p.rect_stroke(g, 0.0, s, egui::StrokeKind::Middle);
        }
        Caption::Close => {
            p.line_segment([g.left_top(), g.right_bottom()], s);
            p.line_segment([g.right_top(), g.left_bottom()], s);
        }
    }
}

/// [`Glyphs::badge`]: the `lock` or `pin` status badge in `r`.
pub fn badge(p: &egui::Painter, r: Rect, name: &str, c: Color32) {
    let s = Stroke::new(1.3, c);
    match name {
        "lock" => {
            let body = Rect::from_min_max(pos2(r.left() + 1.5, r.center().y - 0.5), pos2(r.right() - 1.5, r.bottom() - 0.5));
            p.rect_filled(body, 1.5, c);
            let top = pos2(r.center().x, r.top() + 4.0);
            p.add(egui::Shape::line(
                (0..=8)
                    .map(|k| {
                        let a = std::f32::consts::PI * (k as f32 / 8.0);
                        pos2(top.x - 3.2 * a.cos(), top.y - 3.2 * a.sin() + 1.0)
                    })
                    .chain([pos2(top.x + 3.2, body.top())])
                    .collect(),
                s,
            ));
            p.line_segment([pos2(top.x - 3.2, top.y + 1.0), pos2(top.x - 3.2, body.top())], s);
        }
        "pin" => {
            let head = pos2(r.center().x + 2.0, r.top() + 4.0);
            p.circle_filled(head, 3.2, c);
            p.line_segment([head, pos2(r.left() + 1.5, r.bottom() - 1.0)], Stroke::new(1.6, c));
        }
        _ => {}
    }
}

/// [`Glyphs::pin`]: a pin in `r`, upright when `on`.
pub fn pin_icon(p: &egui::Painter, r: Rect, on: bool, col: Color32) {
    let c = r.center();
    let (sin, cos) = if on { (0.0, 1.0) } else { std::f32::consts::FRAC_PI_4.sin_cos() };
    // Local coordinates: the pin points down, its head on top.
    let at = |x: f32, y: f32| c + vec2(x * cos - y * sin, x * sin + y * cos);
    let head = vec![at(-2.5, -7.0), at(2.5, -7.0), at(3.0, -2.0), at(-3.0, -2.0)];
    let stroke = Stroke::new(1.4, col);
    if on {
        p.add(egui::Shape::convex_polygon(head, col, stroke));
    } else {
        p.add(egui::Shape::closed_line(head, stroke));
    }
    p.line_segment([at(-5.5, -2.0), at(5.5, -2.0)], stroke);
    p.line_segment([at(0.0, -2.0), at(0.0, 7.0)], stroke);
}

/// A breadcrumb separator ("Sketch › Create"): a thin chevron about 3 by 6 px, centred on `c`.
/// Drawn rather than typed, because a font's "›" sits on the baseline in some languages
/// (Japanese), where it reads as a comma.
pub fn breadcrumb(p: &egui::Painter, c: egui::Pos2, col: Color32) {
    let s = Stroke::new(1.0, col);
    p.line_segment([pos2(c.x - 1.5, c.y - 3.0), pos2(c.x + 1.5, c.y)], s);
    p.line_segment([pos2(c.x + 1.5, c.y), pos2(c.x - 1.5, c.y + 3.0)], s);
}

/// The approved PocketCAD logo, the exact file from `assets/branding/pocketcad/` (SHA-256
/// CFFA6692…). Not redrawn: only the mark's box is shown, a crop of the image, not an edit.
const LOGO_PNG: &[u8] = include_bytes!("../../../assets/branding/pocketcad/pocketcad-logo-full.png");
/// The mark's box in the 2048 × 683 logo, in pixels (x 101–466, y 161–552).
const MARK_UV: (f32, f32, f32, f32) = (101.0 / 2048.0, 161.0 / 683.0, 467.0 / 2048.0, 553.0 / 683.0);

/// The logo texture, decoded once per context. `None` if the bytes fail to decode (shown as nothing).
#[derive(Clone)]
struct LogoTexture(Option<egui::TextureHandle>);

fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new("pocketcad-logo-texture");
    if let Some(cached) = ctx.data(|d| d.get_temp::<LogoTexture>(id)) {
        return cached.0;
    }
    let decoded = image::load_from_memory_with_format(LOGO_PNG, image::ImageFormat::Png).ok().map(|img| {
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        ctx.load_texture("pocketcad-logo", egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), egui::TextureOptions::LINEAR)
    });
    if decoded.is_none() {
        log::error!("the PocketCAD logo did not decode");
    }
    ctx.data_mut(|d| d.insert_temp(id, LogoTexture(decoded.clone())));
    decoded
}

/// The full approved logo (mark and wordmark), filling `rect`, for the About window.
pub fn logo_lockup(p: &egui::Painter, rect: Rect) {
    if let Some(texture) = logo_texture(p.ctx()) {
        p.image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

/// The PocketCAD mark, `height` points high, centred on `c` (the application bar).
pub fn brand_mark(p: &egui::Painter, c: Pos2) {
    brand_mark_styled(p, c, 20.0);
}

/// The same mark at `height`; the logo keeps its own colours, so `_ink` is not used.
pub fn brand_mark_silhouette(p: &egui::Painter, c: Pos2, height: f32, _ink: Color32) {
    brand_mark_styled(p, c, height);
}

fn brand_mark_styled(p: &egui::Painter, c: Pos2, height: f32) {
    let Some(texture) = logo_texture(p.ctx()) else { return };
    let (u0, v0, u1, v1) = MARK_UV;
    // The mark's box is 366 × 392 px, so its width follows from the height.
    let w = height * (366.0 / 392.0);
    let rect = Rect::from_center_size(c, vec2(w, height));
    p.image(texture.id(), rect, Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)), Color32::WHITE);
}

/// [`Glyphs::cross`]: a cross filling `r`.
pub fn cross(p: &egui::Painter, r: Rect, s: Stroke) {
    p.line_segment([r.left_top(), r.right_bottom()], s);
    p.line_segment([r.right_top(), r.left_bottom()], s);
}

/// SolidCraft's code-drawn glyphs, as the kit draws them ([`solidcraft_ui_kit::icons::glyphs`]).
pub static GLYPHS: Glyphs = Glyphs {
    transport: transport_glyph,
    caption: paint_glyph,
    badge,
    pin: pin_icon,
    cross,
    breadcrumb,
    axis_tip: crate::compass::axis_tip_scaled,
    axis_radius: crate::compass::AXIS_RADIUS,
    pointer: crate::pointer::paint,
    brand_mark: brand_mark_silhouette,
};

/// Make [`GLYPHS`] the glyphs the kit draws, once per process; calling it again does nothing.
pub fn install() {
    solidcraft_ui_kit::icons::glyphs::install(&GLYPHS);
}
