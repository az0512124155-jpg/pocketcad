//! The view compass as a component: the six signed world axes drawn as the camera's view axes
//! pose them, Home and optional Turn Around chips, and a drag anywhere on it to orbit. It takes plain inputs
//! ([`Compass`], [`ViewAxes`]) and returns the [`ViewAction`] chosen, and [`orbit`] returns a drag's
//! [`OrbitStep`]; the app turns the camera.
//! Every tip publishes its handle (`axis_view:<axis>`) to the widget registry while it is drawn.
use crate::BackingTooltipExt as _;
use egui::{Pos2, Rect, Sense, Stroke, vec2};
use solidcraft_theme::Tokens;

/// How far a tip is from the centre, before [`ART_SCALE`].
const AXIS_LENGTH: f64 = 38.0;
/// The artwork sits inside the pointer reach so the compass keeps breathing room in its circle.
const ART_SCALE: f64 = 0.84;
/// The compass circle's radius: anywhere inside drags the view.
const RADIUS: f32 = 49.5;
/// Tablet builds ([`crate::ribbon::TOUCH`]): how near a tip a finger still takes it, and the
/// side of the Home and Turn Around chips' hit squares (44 pt; their drawn chips stay small).
const TOUCH_TIP_REACH: f32 = 16.0;
const TOUCH_CHIP_HIT: f32 = 44.0;
const BADGE_RADIUS: f32 = 10.0;
const BADGE_SPACING: f32 = 2.0 * BADGE_RADIUS + 1.0;
const BADGE_MAX_OFFSET: f32 = 34.0;

/// The six signed world axes, by name.
pub const AXES: [(&str, [f64; 3]); 6] = [
    ("x", [1.0, 0.0, 0.0]),
    ("-x", [-1.0, 0.0, 0.0]),
    ("y", [0.0, 1.0, 0.0]),
    ("-y", [0.0, -1.0, 0.0]),
    ("z", [0.0, 0.0, 1.0]),
    ("-z", [0.0, 0.0, -1.0]),
];

/// The camera's view axes in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAxes {
    pub right: [f64; 3],
    pub up: [f64; 3],
    /// Toward the viewer.
    pub back: [f64; 3],
}

impl ViewAxes {
    /// World direction `d` as the camera poses it: its parts along the screen's right and down,
    /// and its depth toward the viewer.
    pub fn pose(&self, d: [f64; 3]) -> ([f64; 2], f64) {
        ([dot(d, self.right), -dot(d, self.up)], dot(d, self.back))
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// One signed axis as drawn: its name (`"x"`, `"-x"`, ... `"-z"`), world direction, tip on screen
/// and depth along the camera's back.
pub type Tip = (&'static str, [f64; 3], Pos2, f64);

/// What the user chose on the compass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewAction {
    /// Look along an axis: a tip was clicked (`direction`: the tip's world direction).
    Snap { axis: &'static str, direction: [f64; 3] },
    /// The Home chip was clicked.
    Home,
    /// Turn the view half a turn about its screen's vertical axis.
    TurnAround,
}

/// One frame's step of a drag on a view navigator: `(dx, dy)` screen points (`snap`: Shift was
/// held).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbitStep {
    pub dx: f64,
    pub dy: f64,
    pub snap: bool,
}

/// One frame of the compass.
#[derive(Clone, Debug)]
pub struct Compass {
    /// The area it may paint in.
    pub clip: Rect,
    pub centre: Pos2,
    pub axes: ViewAxes,
    /// The pointer, when it may act on the compass (the app leaves out a pointer over a floating
    /// window or with the view disabled).
    pub hover: Option<Pos2>,
    /// A drag on it is turning the view (no tip lights while it does).
    pub orbiting: bool,
    /// The tip's hover text mentions holding Shift to snap.
    pub snap_hint: bool,
    pub home_label: String,
    /// Show a Turn Around chip when the host supplies its translated hover text.
    pub turn_around_label: Option<String>,
}

/// Where a tip is drawn from the centre, for a direction posed on screen as `[right, down]`
/// ([`ViewAxes::pose`]); a figure of the compass scales it.
pub fn tip_offset([x, y]: [f64; 2]) -> egui::Vec2 {
    vec2((x * AXIS_LENGTH * ART_SCALE) as f32, (y * AXIS_LENGTH * ART_SCALE) as f32)
}

/// The six signed axes as `axes` poses them around `c`, back to front so overlapping tips have
/// one owner.
pub fn tips(axes: &ViewAxes, c: Pos2) -> Vec<Tip> {
    layout_tips(axes, c, crate::ribbon::TOUCH)
}

fn layout_tips(axes: &ViewAxes, c: Pos2, touch: bool) -> Vec<Tip> {
    let mut tips: Vec<Tip> = AXES
        .into_iter()
        .map(|(name, d)| {
            let (screen, depth) = axes.pose(d);
            (name, d, c + tip_offset(screen), depth)
        })
        .collect();
    tips.sort_by(|a, b| a.3.total_cmp(&b.3));
    if touch {
        // Nearly coincident badges (including the face-on antipodes) need distinct targets.
        // Move them across the projected shaft so they keep their order along it.
        for i in 0..tips.len() {
            for j in i + 1..tips.len() {
                let gap = tips[j].2 - tips[i].2;
                if gap.length_sq() >= BADGE_SPACING * BADGE_SPACING {
                    continue;
                }
                let radial = tips[i].2.lerp(tips[j].2, 0.5) - c;
                let across = if radial.length_sq() < 1.0 {
                    // Use a diagonal of the two in-plane axes even when the camera is rolled.
                    let axis = AXES
                        .iter()
                        .step_by(2)
                        .find_map(|&(_, direction)| {
                            let (screen, depth) = axes.pose(direction);
                            (depth.abs() < 0.5).then(|| tip_offset(screen).normalized())
                        })
                        .unwrap_or(vec2(1.0, 0.0));
                    (axis + vec2(-axis.y, axis.x)).normalized()
                } else {
                    vec2(-radial.y, radial.x).normalized()
                };
                let sideways = gap.dot(across);
                let along_sq = (gap.length_sq() - sideways * sideways).max(0.0);
                let shift = ((BADGE_SPACING * BADGE_SPACING - along_sq).sqrt() - sideways.abs()) / 2.0;
                let offset = across * shift.copysign(sideways);
                tips[i].2 -= offset;
                tips[j].2 += offset;
            }
        }
        for tip in &mut tips {
            let offset = tip.2 - c;
            if offset.length_sq() > BADGE_MAX_OFFSET * BADGE_MAX_OFFSET {
                tip.2 = c + offset.normalized() * BADGE_MAX_OFFSET;
            }
        }
    }
    tips
}

/// The nearest visible tip on tablets, using depth when distances tie.
pub fn hit(tips: &[Tip], p: Pos2) -> Option<usize> {
    if crate::ribbon::TOUCH {
        nearest_tip(tips, p, TOUCH_TIP_REACH)
    } else {
        tips.iter().enumerate().rev().find(|(_, (_, _, at, _))| at.distance(p) <= crate::icons::glyphs::axis_radius()).map(|(i, _)| i)
    }
}

fn nearest_tip(tips: &[Tip], p: Pos2, reach: f32) -> Option<usize> {
    tips.iter()
        .enumerate()
        .rev()
        .map(|(i, tip)| (i, tip.2.distance_sq(p), tip.3))
        .filter(|(_, distance, _)| *distance <= reach * reach)
        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)))
        .map(|(i, _, _)| i)
}

/// Keep both touch squares inside the viewport's 116 pt compass reservation, including its
/// 4 pt upward lift. They also fit the 112 pt reservation when the custom navigator falls back.
fn chip_rects(c: Pos2, touch: bool) -> [Rect; 2] {
    let (x, y, size) = if touch { (34.0, -31.0, TOUCH_CHIP_HIT) } else { (37.0, -37.0, 18.0) };
    [-x, x].map(|x| Rect::from_center_size(c + vec2(x, y), vec2(size, size)))
}

fn touch_target(tips: &[Tip], chips: [Rect; 2], show_turn: bool, p: Pos2) -> Option<ViewAction> {
    let tip = nearest_tip(tips, p, TOUCH_TIP_REACH);
    // A visible badge wins over the enlarged chip box. Beyond the badge, give the chips
    // their padding before using the extra reach around the axis tips.
    if tip.is_none_or(|i| tips[i].2.distance_sq(p) > BADGE_RADIUS * BADGE_RADIUS) {
        if chips[0].contains(p) {
            return Some(ViewAction::Home);
        }
        if show_turn && chips[1].contains(p) {
            return Some(ViewAction::TurnAround);
        }
    }
    tip.map(|i| ViewAction::Snap { axis: tips[i].0, direction: tips[i].1 })
}

/// Get the pointer on this view's layer, including a touch that has already
/// left the screen in its release frame. Hosts can then filter covered points.
pub fn view_pointer(ui: &egui::Ui, view: Rect, touch: bool) -> Option<Pos2> {
    if !ui.is_enabled() || ui.ctx().dragged_id().is_some() || ui.ctx().drag_stopped_id().is_some() {
        return None;
    }
    let (at, released) = ui.input(|i| {
        let released = touch && i.pointer.primary_clicked();
        (if released { i.pointer.interact_pos() } else { i.pointer.hover_pos() }, released)
    });
    at.filter(|p| {
        view.contains(*p)
            && ui.clip_rect().contains(*p)
            && (ui.rect_contains_pointer(view) || (released && ui.ctx().layer_id_at(*p) == Some(ui.layer_id())))
    })
}

fn touch_click(ui: &egui::Ui, compass: &Compass, release: Option<Pos2>, target_at: impl Fn(Pos2) -> Option<ViewAction>) -> Option<ViewAction> {
    let id = ui.scope_id().with("axis_view_press");
    let (pressed, origin, down, clicked) = ui.input(|i| {
        let pointer = &i.pointer;
        // A press followed by a release in one frame has already cleared press_origin.
        let origin = pointer.press_origin().or_else(|| {
            if !pointer.primary_pressed() {
                return None;
            }
            i.events.iter().rev().find_map(|e| match e {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => Some(*pos),
                _ => None,
            })
        });
        (pointer.primary_pressed(), origin, pointer.primary_down(), pointer.primary_clicked())
    });
    let mut target = ui.data(|d| d.get_temp::<ViewAction>(id));
    if pressed {
        target = compass.hover.filter(|p| compass.clip.contains(*p)).and_then(|p| target_at(origin.unwrap_or(p)));
    }
    if compass.orbiting || !ui.is_enabled() || ui.ctx().dragged_id().is_some() || ui.ctx().drag_stopped_id().is_some() {
        target = None;
    }
    if down {
        ui.data_mut(|d| {
            d.remove::<ViewAction>(id);
            if let Some(target) = target {
                d.insert_temp(id, target);
            }
        });
        return None;
    }
    ui.data_mut(|d| d.remove::<ViewAction>(id));
    // Never recover a release that the host rejected under a floating panel.
    target.filter(|action| clicked && release.and_then(target_at) == Some(*action))
}

fn axis_color(t: &Tokens, direction: [f64; 3]) -> egui::Color32 {
    let [x, y, z] = t.axes();
    if direction[0] != 0.0 {
        x
    } else if direction[1] != 0.0 {
        y
    } else {
        z
    }
}

fn signed_badge(painter: &egui::Painter, tip: &Tip, hovered: bool, t: &Tokens) {
    let (name, direction, at, depth) = *tip;
    let color = axis_color(t, direction);
    let stroke = Stroke::new(if hovered || depth > 0.9999 { 2.0 } else { 1.2 }, color);
    painter.circle(at, BADGE_RADIUS, if hovered { t.selected_bg } else { t.panel }, stroke);
    let label = if name.starts_with('-') { name.to_uppercase() } else { format!("+{}", name.to_uppercase()) };
    painter.text(at, egui::Align2::CENTER_CENTER, label, crate::type_face::bold(t.font_compass * 0.84), t.text);
}

/// Draw the compass; a tip or Home clicked this frame (a drag on it is [`orbit`]'s).
pub fn show(ui: &mut egui::Ui, compass: &Compass) -> Option<ViewAction> {
    show_with_layout(ui, compass, crate::ribbon::TOUCH)
}

const CUBE_MIN: f32 = 120.0;
const CUBE_MAX: f32 = 132.0;
// A face under 1.6 points wide on the largest cube is effectively edge-on.
// A slight drift from a square-on camera must not hide the four arrows.
const EDGE_ON_DEPTH: f64 = 0.03;

/// The entire navigator footprint, including Home and the arrows. Shrink with the
/// shorter side of the view, independent of camera angle, DPI and model zoom.
pub fn cube_extent(available: egui::Vec2) -> f32 {
    let short = available.x.min(available.y);
    if !short.is_finite() {
        return CUBE_MIN;
    }
    let fraction = ((short - 420.0) / 180.0).clamp(0.0, 1.0);
    egui::lerp(CUBE_MIN..=CUBE_MAX, fraction).round()
}

/// The faces a cube navigator can show: its axis name and outward normal.
const CUBE_FACES: [(&str, [f64; 3]); 6] = [
    ("+Z", [0.0, 0.0, 1.0]),
    ("-Z", [0.0, 0.0, -1.0]),
    ("-Y", [0.0, -1.0, 0.0]),
    ("+Y", [0.0, 1.0, 0.0]),
    ("+X", [1.0, 0.0, 0.0]),
    ("-X", [-1.0, 0.0, 0.0]),
];

/// A face of the cube that faces the viewer, drawn on screen.
struct CubeFace {
    name: &'static str,
    normal: [f64; 3],
    corners: [Pos2; 4],
    centre: Pos2,
    /// Screen vectors of one text pixel along the face's own reading direction (right, down),
    /// so a label is laid on the face plane and turns with the cube instead of floating over it.
    right: egui::Vec2,
    down: egui::Vec2,
    /// The face's edge in pixels when square-on.
    side: f32,
}

/// The four corners of the face with outward normal `n`, in order around it (unit cube).
fn face_corners(n: [f64; 3]) -> [[f64; 3]; 4] {
    let k = (0..3).find(|&i| n[i].abs() > 0.5).unwrap_or(0);
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(sa, sb)| {
        let mut p = [0.0; 3];
        p[k] = n[k];
        p[a] = sa;
        p[b] = sb;
        p
    })
}

/// The faces turned toward the viewer, as the camera poses them. A convex cube shows no face
/// behind another, so they need no ordering.
fn cube_faces(axes: &ViewAxes, c: Pos2, half: f32) -> Vec<CubeFace> {
    let screen = |v: [f64; 3]| {
        let ([x, y], _) = axes.pose(v);
        c + vec2(x as f32, y as f32) * half
    };
    CUBE_FACES
        .iter()
        .filter(|(_, n)| axes.pose(*n).1 > EDGE_ON_DEPTH)
        .map(|&(name, normal)| {
            let corners = face_corners(normal).map(screen);
            // Text reads upright from outside: world up on the sides, +Y on the top and bottom.
            let up = if normal[2].abs() > 0.5 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
            let right = [up[1] * normal[2] - up[2] * normal[1], up[2] * normal[0] - up[0] * normal[2], up[0] * normal[1] - up[1] * normal[0]];
            let on_screen = |v: [f64; 3]| {
                let ([x, y], _) = axes.pose(v);
                vec2(x as f32, y as f32)
            };
            CubeFace { name, normal, corners, centre: screen(normal), right: on_screen(right), down: on_screen(up.map(|k| -k)), side: 2.0 * half }
        })
        .collect()
}

/// Whether `p` lies inside the convex quad `q` (its corners in order).
fn inside_quad(q: &[Pos2; 4], p: Pos2) -> bool {
    let mut sign = 0.0_f32;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if sign != cross.signum() {
            return false;
        }
    }
    true
}

/// Artwork and pointer decisions share the same projected faces and neighbours.
struct Cube {
    bounds: Rect,
    home: Pos2,
    faces: Vec<CubeFace>,
    arrows: Vec<(Pos2, egui::Vec2, ViewAction)>,
}

impl Cube {
    fn new(axes: &ViewAxes, centre: Pos2, extent: f32) -> Self {
        let extent = extent.clamp(CUBE_MIN, CUBE_MAX);
        let bounds = Rect::from_center_size(centre, vec2(extent, extent));
        let half = 22.0 + (extent - CUBE_MIN) / 3.0;
        let c = centre + vec2(1.0, 1.0);
        let home = bounds.min + vec2(14.5, 14.5);
        let faces = cube_faces(axes, c, half);
        let mut arrows = Vec::new();
        // In a square-on view, project the four edge-on faces so a rolled
        // camera still gets the correct direction for every arrow.
        if faces.len() == 1 {
            for (axis, direction) in CUBE_FACES {
                let ([x, y], depth) = axes.pose(direction);
                if depth.abs() <= EDGE_ON_DEPTH {
                    let v = vec2(x as f32, y as f32);
                    arrows.push((c + v * (half + 18.0), v, ViewAction::Snap { axis, direction }));
                }
            }
        }
        Self { bounds, home, faces, arrows }
    }

    fn target(&self, p: Pos2) -> Option<ViewAction> {
        if !self.bounds.contains(p) {
            return None;
        }
        // A drawn face always wins over a neighbouring button's touch halo.
        if let Some(face) = self.faces.iter().find(|f| inside_quad(&f.corners, p)) {
            return Some(ViewAction::Snap { axis: face.name, direction: face.normal });
        }
        self.arrows
            .iter()
            .map(|(at, _, action)| (*at, *action))
            .chain([(self.home, ViewAction::Home)])
            .map(|(at, action)| (p.distance(at), action))
            .filter(|(distance, _)| *distance <= TOUCH_CHIP_HIT * 0.5)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, action)| action)
    }
}

/// Lay `text` on the face plane: every glyph vertex goes through the face's own screen basis, so the
/// letters foreshorten and turn with the face like paint on a real cube. False when it is too wide.
fn glue_label(painter: &egui::Painter, face: &CubeFace, text: &str, points: f32, t: &Tokens) -> bool {
    let galley = painter.layout_no_wrap(text.to_owned(), crate::type_face::semibold(points), t.text);
    let size = galley.size();
    if size.x > face.side * 0.84 {
        return false;
    }
    // The block (text plus its axis-coloured underline) is centred on the face.
    let origin = vec2(-size.x / 2.0, -size.y / 2.0 - 2.0);
    let place = |p: egui::Vec2| face.centre + face.right * p.x + face.down * p.y;
    for row in &galley.rows {
        let mut mesh = row.row.visuals.mesh.clone();
        for v in &mut mesh.vertices {
            v.pos = place(v.pos.to_vec2() + row.pos.to_vec2() + origin).to_pos2();
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    let (w, y) = (6.0, size.y / 2.0 - 0.5);
    let mark = [vec2(-w, y), vec2(w, y), vec2(w, y + 2.0), vec2(-w, y + 2.0)].map(|p| place(p).to_pos2());
    painter.add(egui::Shape::convex_polygon(mark.to_vec(), axis_color(t, face.normal), Stroke::NONE));
    true
}

fn cube_label(painter: &egui::Painter, face: &CubeFace, label: &str, t: &Tokens) {
    if !glue_label(painter, face, label, 13.0, t) {
        glue_label(painter, face, face.name, 11.0, t);
    }
}

/// A compact tablet navigator. Its square is also used for fitting, selection
/// exclusion, orbit gestures and placing adjacent panels.
pub fn show_cube(ui: &mut egui::Ui, compass: &Compass, extent: f32) -> Option<ViewAction> {
    let t = Tokens::get();
    let cube = Cube::new(&compass.axes, compass.centre, extent);
    let painter = ui.painter_at(compass.clip.intersect(cube.bounds));
    let target = compass.hover.filter(|_| !compass.orbiting).and_then(|p| cube.target(p));
    let base = t.panel.to_opaque();
    let tint = |k| base.lerp_to_gamma(t.text.to_opaque(), k);
    for face in &cube.faces {
        let hot = target == Some(ViewAction::Snap { axis: face.name, direction: face.normal });
        let (id, shade) = match face.name {
            "+Z" => ("ui.top", 0.0),
            "-Z" => ("ui.bottom", 0.08),
            "-Y" => ("ui.front", 0.07),
            "+Y" => ("pocketcad.cube_back", 0.10),
            "+X" => ("ui.right", 0.15),
            _ => ("pocketcad.cube_left", 0.15),
        };
        let fill = if hot { base.lerp_to_gamma(t.accent, 0.24) } else { tint(shade) };
        painter.add(egui::Shape::convex_polygon(face.corners.to_vec(), fill, Stroke::new(1.0, tint(0.43))));
        if compass.axes.pose(face.normal).1 > 0.12 {
            cube_label(&painter, face, solidcraft_ui_text::tr_by_id(id), &t);
        }
        solidcraft_ui_registry::publish_handle(&format!("axis_view:{}", face.name), face.centre);
    }
    for &(at, v, action) in &cube.arrows {
        let hot = target == Some(action);
        painter.circle(at, 10.5, if hot { t.accent_soft } else { base }, Stroke::new(1.0, t.border));
        let side = vec2(-v.y, v.x);
        let tip = at + v * 2.2;
        for sign in [-1.0, 1.0] {
            painter.line_segment([tip, at - v * 2.2 + side * (sign * 4.3)], Stroke::new(1.8, t.text));
        }
        if let ViewAction::Snap { axis, .. } = action {
            solidcraft_ui_registry::publish_handle(&format!("axis_view:arrow:{axis}"), at);
        }
    }
    let home_hot = target == Some(ViewAction::Home);
    painter.circle(cube.home, 12.5, if home_hot { t.accent_soft } else { base }, Stroke::new(1.0, t.border));
    crate::icons::paint_icon(&painter, Rect::from_center_size(cube.home, vec2(16.0, 16.0)), "home", f32::from(t.icon.a()) / 255.0);
    solidcraft_ui_registry::publish_handle("axis_view:home", cube.home);
    if target.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    touch_click(ui, compass, compass.hover, |p| cube.target(p))
}

#[cfg(test)]
mod cube_tests {
    use super::*;

    const FRONT: ViewAxes = ViewAxes { right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], back: [0.0, -1.0, 0.0] };

    #[test]
    fn the_navigator_reclaims_canvas_on_small_and_large_views() {
        for (size, expected) in [(vec2(360.0, 740.0), 120.0), (vec2(810.0, 510.0), 126.0), (vec2(1280.0, 800.0), 132.0)] {
            assert_eq!(cube_extent(size), expected);
            assert_eq!(cube_extent(vec2(size.y, size.x)), expected);
            let cube = Cube::new(&FRONT, Pos2::ZERO, expected);
            assert_eq!(cube.target(cube.home), Some(ViewAction::Home));
            assert!(cube.target(Pos2::new(-72.0, 0.0)).is_none());
            let edge = cube.faces[0].corners[0].distance(cube.faces[0].corners[1]);
            assert!((44.0..=52.0).contains(&edge));
        }
    }

    #[test]
    fn arrows_follow_roll_without_covering_home_or_the_face() {
        for extent in [CUBE_MIN, CUBE_MAX] {
            for degree in 0..360 {
                let (s, c) = f64::from(degree).to_radians().sin_cos();
                let axes = ViewAxes { right: [c, 0.0, s], up: [-s, 0.0, c], ..FRONT };
                let cube = Cube::new(&axes, Pos2::ZERO, extent);
                assert_eq!(cube.arrows.len(), 4);
                assert_eq!(cube.target(cube.home), Some(ViewAction::Home));
                for &(at, _, action) in &cube.arrows {
                    assert!(cube.bounds.shrink(10.5).contains(at));
                    assert!(at.distance(cube.home) >= 25.0);
                    assert_eq!(cube.target(at), Some(action));
                }
                assert_eq!(cube.target(cube.faces[0].centre), Some(ViewAction::Snap { axis: "-Y", direction: FRONT.back }));
            }
        }
    }

    #[test]
    fn isometric_faces_and_the_home_button_have_separate_touch_targets() {
        let axes = ViewAxes { right: [0.707, 0.707, 0.0], up: [-0.408, 0.408, 0.816], back: [0.577, -0.577, 0.577] };
        for extent in [CUBE_MIN, CUBE_MAX] {
            let cube = Cube::new(&axes, Pos2::new(240.0, 80.0), extent);
            assert_eq!(cube.faces.len(), 3);
            assert!(cube.arrows.is_empty());
            assert_eq!(cube.target(cube.home), Some(ViewAction::Home));
            for face in &cube.faces {
                assert!(face.corners.iter().all(|p| cube.bounds.contains(*p)));
                assert_eq!(cube.target(face.centre), Some(ViewAction::Snap { axis: face.name, direction: face.normal }));
            }
        }
    }

    #[test]
    fn a_slightly_off_axis_camera_keeps_the_neighbouring_views_reachable() {
        for degrees in [-3.0_f64, -1.0, -0.03, 0.03, 1.0, 3.0] {
            let (s, c) = degrees.to_radians().sin_cos();
            let axes = ViewAxes { right: [c, s, 0.0], back: [s, -c, 0.0], ..FRONT };
            let cube = Cube::new(&axes, Pos2::ZERO, CUBE_MAX);
            if degrees.abs() < 2.0 {
                assert_eq!(cube.faces.len(), 1);
                assert_eq!(cube.arrows.len(), 4);
                for &(at, _, action) in &cube.arrows {
                    assert_eq!(cube.target(at), Some(action));
                }
            } else {
                assert_eq!(cube.faces.len(), 2);
                assert!(cube.arrows.is_empty());
            }
        }
    }

    #[test]
    fn a_cube_tap_survives_pointer_gone_but_drag_and_outside_presses_do_not_snap() {
        let ctx = crate::test_support::context();
        let centre = Pos2::new(180.0, 100.0);
        let frame = |events, covered: bool, orbiting| {
            let mut picked = None;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))),
                events,
                focused: true,
                ..Default::default()
            };
            crate::test_support::raw_frame(&ctx, raw, |ui| {
                let compass = Compass {
                    clip: ui.max_rect(),
                    centre,
                    axes: FRONT,
                    hover: view_pointer(ui, ui.max_rect(), true).filter(|_| !covered),
                    orbiting,
                    snap_hint: false,
                    home_label: "Home".into(),
                    turn_around_label: None,
                };
                picked = show_cube(ui, &compass, CUBE_MIN);
            });
            picked
        };
        let cube = Cube::new(&FRONT, centre, CUBE_MIN);
        for at in [centre, cube.home, cube.arrows[0].0] {
            frame(vec![egui::Event::PointerMoved(at)], false, false);
            assert_eq!(frame(crate::test_support::pointer(at, true), false, false), None);
            let mut release = crate::test_support::pointer(at, false);
            release.push(egui::Event::PointerGone);
            assert_eq!(frame(release.clone(), false, false), cube.target(at));
            let mut quick = crate::test_support::pointer(at, true);
            quick.extend(release.clone());
            assert_eq!(frame(quick.clone(), false, false), cube.target(at));
            assert_eq!(frame(quick, true, false), None);
            frame(crate::test_support::pointer(at, true), false, false);
            assert_eq!(frame(release.clone(), true, false), None);
            frame(crate::test_support::pointer(at, true), false, false);
            frame(vec![egui::Event::PointerMoved(at + vec2(20.0, 0.0))], false, true);
            assert_eq!(frame(release.clone(), false, false), None);
            frame(crate::test_support::pointer(Pos2::ZERO, true), false, false);
            assert_eq!(frame(release, false, false), None);
        }
        let edge = cube.faces[0].centre + vec2(22.0, 0.0);
        let mut cross = crate::test_support::pointer(edge - vec2(1.0, 0.0), true);
        cross.extend(crate::test_support::pointer(edge + vec2(1.0, 0.0), false));
        cross.push(egui::Event::PointerGone);
        assert_eq!(frame(cross, false, false), None);
    }

    /// Looking at the front (from -Y): one face is turned toward the viewer, and its centre is
    /// inside it.
    #[test]
    fn front_view_shows_one_face_and_its_centre_hits_it() {
        let faces = cube_faces(&FRONT, Pos2::new(100.0, 100.0), 26.0);
        assert_eq!(faces.len(), 1);
        assert_eq!(faces[0].name, "-Y");
        assert!(inside_quad(&faces[0].corners, faces[0].centre));
        assert!(!inside_quad(&faces[0].corners, Pos2::new(0.0, 0.0)));
    }

    /// Text is laid on the face plane: square-on it reads left to right and top to bottom, and
    /// on a turned cube its basis turns with the face instead of staying screen-aligned.
    #[test]
    fn labels_share_the_faces_own_basis() {
        let front = &cube_faces(&FRONT, Pos2::ZERO, 26.0)[0];
        assert!((front.right - vec2(1.0, 0.0)).length() < 1e-6 && (front.down - vec2(0.0, 1.0)).length() < 1e-6);
        assert_eq!(front.side, 52.0);
        let (s, c) = 30.0_f64.to_radians().sin_cos();
        let turned = ViewAxes { right: [c, s, 0.0], up: [0.0, 0.0, 1.0], back: [s, -c, 0.0] };
        let faces = cube_faces(&turned, Pos2::ZERO, 26.0);
        let face = faces.iter().find(|f| f.name == "-Y").expect("front stays visible");
        assert!(face.right.x < 1.0 && face.right.x > 0.0 && face.down.y > 0.99);
    }
}

fn show_with_layout(ui: &mut egui::Ui, compass: &Compass, touch: bool) -> Option<ViewAction> {
    let t = Tokens::get();
    let c = compass.centre;
    let tips = layout_tips(&compass.axes, c, touch);
    let [home, turn] = chip_rects(c, touch);
    let target_at = |p| touch_target(&tips, [home, turn], compass.turn_around_label.is_some(), p);
    let hover = compass.hover.filter(|_| !compass.orbiting);
    let touch_hover = touch.then(|| hover.and_then(target_at)).flatten();
    let hovered = if touch {
        match touch_hover {
            Some(ViewAction::Snap { axis, .. }) => tips.iter().position(|tip| tip.0 == axis),
            _ => None,
        }
    } else {
        hover.and_then(|p| hit(&tips, p))
    };
    let painter = ui.painter_at(compass.clip);
    let mut action = None;
    // The circle turns fully opaque under the pointer.
    let in_circle = hover.is_some_and(|p| p.distance(c) <= RADIUS);
    let fill = if in_circle || compass.orbiting { 1.0 } else { 0.35 };
    painter.circle(c, RADIUS, t.overlay.gamma_multiply(fill), Stroke::new(1.0, t.border.gamma_multiply(0.75)));
    if touch {
        for &(_, direction, at, depth) in &tips {
            let opacity = if depth < -0.01 { 0.45 } else { 1.0 };
            painter.line_segment([c, at], Stroke::new(2.4, axis_color(&t, direction).gamma_multiply(opacity)));
        }
        painter.circle(c, 3.0, t.text, Stroke::new(1.0, t.panel));
    }
    for (i, (name, d, at, depth)) in tips.iter().enumerate() {
        if !touch {
            if i == 3 {
                // The origin dot sits behind the three front axes and over the three back ones.
                painter.circle(c, 3.6, t.text.gamma_multiply(0.9), Stroke::new(1.4, t.panel));
            }
            crate::icons::glyphs::axis_tip(&painter, c, name, *d, *at, *depth, hovered == Some(i), t);
        }
        solidcraft_ui_registry::publish_handle(&format!("axis_view:{name}"), *at);
    }
    solidcraft_ui_registry::publish_count("axis_view_highlights", f64::from(u8::from(hovered.is_some())));
    if let Some(i) = hovered
        && let Some((name, d, _, _)) = tips.get(i)
    {
        solidcraft_ui_registry::publish_handle(&format!("axis_view_hover:{name}"), hover.unwrap_or(c));
        ui.interact(Rect::from_center_size(hover.unwrap_or(c), vec2(2.0, 2.0)), ui.scope_id().with("axis_view_tip"), Sense::hover())
            .backing_on_hover_text(solidcraft_ui_text::format(
                if compass.snap_hint { "ui.view_compass_tip_snap" } else { "ui.view_compass_tip" },
                &[("axis", &name.to_uppercase())],
            ));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if !touch && ui.input(|i| i.pointer.primary_clicked()) {
            action = Some(ViewAction::Snap { axis: name, direction: *d });
        }
    }
    // A tip under the pointer wins over a chip whose (touch-sized) square reaches it.
    let may_hover = hover.is_some() && !compass.orbiting && hovered.is_none();
    solidcraft_ui_registry::publish_target("axis_view:home", home);
    let chip_sense = if touch { Sense::hover() } else { Sense::click() };
    let hr = ui.interact(home, ui.scope_id().with("axis_view_home"), chip_sense);
    let home_hovered = if touch { touch_hover == Some(ViewAction::Home) } else { may_hover && hr.hovered() };
    // The home button sits in its own small round chip.
    painter.circle(home.center(), 12.0, t.overlay.gamma_multiply(if home_hovered { 0.9 } else { 0.5 }), Stroke::new(1.0, t.border));
    crate::icons::paint_icon(&painter, Rect::from_center_size(home.center(), vec2(18.0, 18.0)), "home", f32::from(t.icon.a()) / 255.0);
    // Cursors: a grabbing hand while orbiting, an open hand over the circle, a pointer on the home
    // chip (the axis ends keep their pointing hand).
    if home_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    } else if compass.orbiting {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if in_circle && hovered.is_none() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let home_tooltip = if touch { home_hovered } else { may_hover };
    let hr = if home_tooltip { hr.backing_on_hover_text(&compass.home_label) } else { hr };
    if !touch && hovered.is_none() && hr.clicked() {
        action = Some(ViewAction::Home);
    }
    if let Some(label) = &compass.turn_around_label {
        solidcraft_ui_registry::publish_target("axis_view:turn_around", turn);
        let may_act = if touch { touch_hover == Some(ViewAction::TurnAround) } else { may_hover };
        // Register the click target before movement and press can arrive together next frame.
        let response = ui.interact(turn, ui.scope_id().with("axis_view_turn_around"), chip_sense);
        let hovered = may_act && response.hovered();
        painter.circle(turn.center(), 12.0, t.overlay.gamma_multiply(if hovered { 0.9 } else { 0.5 }), Stroke::new(1.0, t.border));
        crate::icons::paint_icon(&painter, Rect::from_center_size(turn.center(), vec2(18.0, 18.0)), "turn_around", f32::from(t.icon.a()) / 255.0);
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if may_act && response.backing_on_hover_text(label).clicked() && !touch {
            action = Some(ViewAction::TurnAround);
        }
    }
    if touch {
        for (i, tip) in tips.iter().enumerate() {
            signed_badge(&painter, tip, hovered == Some(i), &t);
        }
        // Standalone axes also support clients that supply only mouse hover.
        let release = compass.hover.or_else(|| {
            if ui.input(|i| i.pointer.hover_pos().is_some()) {
                return None;
            }
            view_pointer(ui, compass.clip, true)
        });
        touch_click(ui, compass, release, target_at)
    } else {
        action
    }
}

/// Where a drag on a view navigator stands between frames: the pointer at the last step, and
/// where the cursor was warped back to (if it hit the screen's edge).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag {
    pub at: Option<Pos2>,
    pub warp: Option<Pos2>,
}

/// One frame of a drag on a view navigator: whether it started or ended, whether it is turning
/// the view, and this frame's step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orbit {
    /// A press landed on the navigator and holds it.
    pub grabbed: bool,
    /// The button was let go of a held navigator.
    pub released: bool,
    /// The drag is turning the view.
    pub orbiting: bool,
    pub step: Option<OrbitStep>,
}

/// Track a drag on a view navigator. A press may start one (`may_start`: the pointer is over the
/// view and free to act) where `starts_at` says the navigator is; once the drag is decided each
/// frame's motion is an [`OrbitStep`]. The custom body uses it.
pub fn orbit(ui: &egui::Ui, drag: &mut Drag, may_start: bool, starts_at: impl Fn(Pos2) -> bool) -> Orbit {
    let mut out = Orbit::default();
    let (pressed, down, decided, origin, pos, shift) = ui.input(|i| {
        let p = &i.pointer;
        (p.primary_pressed(), p.primary_down(), p.is_decidedly_dragging(), p.press_origin(), p.interact_pos(), i.modifiers.shift)
    });
    if pressed && may_start {
        drag.at = origin.filter(|p| starts_at(*p));
        drag.warp = None;
        out.grabbed = drag.at.is_some();
    }
    if !down && drag.at.take().is_some() {
        drag.warp = None;
        out.released = true;
    }
    let Some(last) = drag.at.filter(|_| decided) else { return out };
    out.orbiting = true;
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if let Some(p) = pos {
        // While a warp is pending the pointer may still sit at the edge it hit (the OS has not
        // echoed the warp, or cannot), have landed at the centre (the echo), or have moved past
        // it (the echo plus a fast flick): measure each step from whichever reference the
        // pointer is nearer to, so the view never jumps by the warp distance and a platform
        // that ignores warps keeps orbiting from the real pointer instead of freezing.
        let from = match drag.warp {
            Some(w) if p.distance(w) <= p.distance(last) => {
                drag.warp = None;
                w
            }
            _ => last,
        };
        out.step = Some(OrbitStep { dx: f64::from(p.x - from.x), dy: f64::from(p.y - from.y), snap: shift });
        drag.at = Some(p);
        // The OS stops feeding movement once the cursor is pinned at the screen edge, so an
        // orbit toward that edge would stall: warp the cursor back to the window centre and
        // measure the next steps from there, keeping the orbit tracking while the button is held (#9943).
        let screen = ui.ctx().viewport_rect();
        let edge = 6.0;
        if drag.warp.is_none()
            && (p.x <= screen.min.x + edge || p.x >= screen.max.x - edge || p.y <= screen.min.y + edge || p.y >= screen.max.y - edge)
        {
            let home = screen.center();
            drag.warp = Some(home);
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CursorPosition(home));
        }
        ui.ctx().request_repaint();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput, pos2};

    /// Looking at the front: X to the right, Z up, -Y toward the viewer.
    const FRONT: ViewAxes = ViewAxes { right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], back: [0.0, -1.0, 0.0] };

    fn run(ctx: &egui::Context, events: Vec<Event>, hover: Option<Pos2>, drag: &mut Drag) -> (Option<ViewAction>, Orbit) {
        run_with_button(ctx, events, hover, drag, true)
    }

    fn run_with_button(ctx: &egui::Context, events: Vec<Event>, hover: Option<Pos2>, drag: &mut Drag, shown: bool) -> (Option<ViewAction>, Orbit) {
        let mut out = (None, Orbit::default());
        crate::test_support::raw_frame(
            ctx,
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))), events, focused: true, ..Default::default() },
            |ui| {
                let orbit = super::orbit(ui, drag, true, |p| p.distance(pos2(200.0, 200.0)) <= RADIUS);
                let compass = Compass {
                    clip: ui.max_rect(),
                    centre: pos2(200.0, 200.0),
                    axes: FRONT,
                    hover,
                    orbiting: orbit.orbiting,
                    snap_hint: true,
                    home_label: "Home".into(),
                    turn_around_label: shown.then(|| "Turn around".into()),
                };
                out = (show(ui, &compass), orbit);
            },
        );
        out
    }

    fn click(ctx: &egui::Context, at: Pos2) -> Option<ViewAction> {
        let mut drag = Drag::default();
        run(ctx, vec![Event::PointerMoved(at)], Some(at), &mut drag);
        let pressed = run(ctx, crate::test_support::pointer(at, true), Some(at), &mut drag).0;
        pressed.or(run(ctx, crate::test_support::pointer(at, false), Some(at), &mut drag).0)
    }

    #[test]
    fn a_click_on_a_tip_or_home_returns_its_view_from_plain_axes() {
        let ctx = crate::test_support::context();
        let tips = tips(&FRONT, pos2(200.0, 200.0));
        let x = tips.iter().find(|t| t.0 == "x").map(|t| t.2).unwrap();
        assert_eq!(x, pos2(200.0 + (38.0 * 0.84) as f32, 200.0), "X points right");
        assert_eq!(click(&ctx, x), Some(ViewAction::Snap { axis: "x", direction: [1.0, 0.0, 0.0] }));
        let z = tips.iter().find(|t| t.0 == "z").map(|t| t.2).unwrap();
        assert_eq!(click(&ctx, z), Some(ViewAction::Snap { axis: "z", direction: [0.0, 0.0, 1.0] }));
        assert_eq!(click(&ctx, pos2(163.0, 163.0)), Some(ViewAction::Home));
        assert_eq!(click(&ctx, pos2(237.0, 163.0)), Some(ViewAction::TurnAround));
        assert_eq!(click(&ctx, pos2(20.0, 20.0)), None, "outside the compass");
    }

    #[test]
    fn touch_hit_uses_distance_before_depth() {
        let (sin, cos) = (-25.0_f64).to_radians().sin_cos();
        let axes = ViewAxes { right: [-sin, cos, 0.0], up: [0.0, 0.0, 1.0], back: [cos, sin, 0.0] };
        let projected = layout_tips(&axes, Pos2::ZERO, false);
        let y = projected.iter().position(|tip| tip.0 == "y").unwrap();
        let x = projected.iter().position(|tip| tip.0 == "x").unwrap();
        assert!(projected[x].3 > projected[y].3);
        assert!(projected[x].2.distance(projected[y].2) < TOUCH_TIP_REACH);
        assert_eq!(nearest_tip(&projected, projected[y].2, TOUCH_TIP_REACH), Some(y));
        let tied = [("y", AXES[2].1, pos2(5.0, 0.0), 0.0), ("x", AXES[0].1, pos2(-5.0, 0.0), 1.0)];
        assert_eq!(nearest_tip(&tied, Pos2::ZERO, TOUCH_TIP_REACH), Some(1));
    }

    #[test]
    fn touch_badges_and_chips_have_distinct_targets_within_viewport_exclusion() {
        let c = Pos2::ZERO;
        let chips = chip_rects(c, true);
        for outer in [Rect::from_center_size(c + vec2(0.0, 4.0), vec2(116.0, 116.0)), Rect::from_center_size(c, vec2(112.0, 112.0))] {
            for chip in chips {
                assert_eq!(chip.size(), vec2(44.0, 44.0));
                assert!(outer.contains_rect(chip));
            }
        }
        for face in [
            FRONT,
            ViewAxes { right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], back: [0.0, 0.0, 1.0] },
            ViewAxes { right: [-1.0, 0.0, 0.0], up: [0.0, 0.0, -1.0], back: [0.0, -1.0, 0.0] },
        ] {
            let tips = layout_tips(&face, c, true);
            for &(axis, direction, at, _) in &tips {
                assert_eq!(touch_target(&tips, chips, true, at), Some(ViewAction::Snap { axis, direction }));
            }
            assert_eq!(touch_target(&tips, chips, true, chips[0].center()), Some(ViewAction::Home));
            assert_eq!(touch_target(&tips, chips, true, chips[1].center()), Some(ViewAction::TurnAround));
            assert_eq!(touch_target(&tips, chips, false, chips[1].center()), None);
        }
    }

    #[test]
    fn touch_axis_tap_survives_pointer_gone_but_an_orbit_does_not_snap() {
        let ctx = crate::test_support::context();
        let c = pos2(200.0, 200.0);
        let tip = layout_tips(&FRONT, c, true).into_iter().find(|tip| tip.0 == "x").unwrap().2;
        let frame = |events, hover, orbiting| {
            let mut action = None;
            crate::test_support::raw_frame(
                &ctx,
                RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))), events, focused: true, ..Default::default() },
                |ui| {
                    let compass = Compass {
                        clip: ui.max_rect(),
                        centre: c,
                        axes: FRONT,
                        hover,
                        orbiting,
                        snap_hint: false,
                        home_label: "Home".into(),
                        turn_around_label: None,
                    };
                    action = show_with_layout(ui, &compass, true);
                },
            );
            action
        };
        frame(vec![Event::PointerMoved(tip)], Some(tip), false);
        let mut release = crate::test_support::pointer(tip, false);
        release.push(Event::PointerGone);
        assert_eq!(frame(crate::test_support::pointer(tip, true), Some(tip), false), None);
        assert_eq!(frame(release.clone(), None, false), Some(ViewAction::Snap { axis: "x", direction: AXES[0].1 }));
        assert_eq!(frame(crate::test_support::pointer(tip, true), Some(tip), false), None);
        assert_eq!(frame(vec![Event::PointerMoved(tip + vec2(20.0, 0.0))], None, true), None);
        assert_eq!(frame(release, None, false), None);
    }

    #[test]
    fn turn_around_is_inactive_when_hidden_or_covered() {
        for (shown, hover) in [(false, Some(pos2(237.0, 163.0))), (true, None)] {
            let ctx = crate::test_support::context();
            let mut drag = Drag::default();
            let at = pos2(237.0, 163.0);
            run_with_button(&ctx, vec![Event::PointerMoved(at)], hover, &mut drag, shown);
            for pressed in [true, false] {
                assert_eq!(run_with_button(&ctx, crate::test_support::pointer(at, pressed), hover, &mut drag, shown).0, None);
            }
        }
    }

    #[test]
    fn home_clicks_without_pointer_hover_while_keeping_hover_styling_quiet() {
        let ctx = crate::test_support::context();
        let at = pos2(163.0, 163.0);
        let draw = |events, hover| {
            let mut action = None;
            let output = crate::test_support::raw_frame(
                &ctx,
                RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))), events, focused: true, ..Default::default() },
                |ui| {
                    let compass = Compass {
                        clip: ui.max_rect(),
                        centre: pos2(200.0, 200.0),
                        axes: FRONT,
                        hover,
                        orbiting: false,
                        snap_hint: true,
                        home_label: "Home".into(),
                        turn_around_label: None,
                    };
                    action = show(ui, &compass);
                },
            );
            (action, output)
        };

        let (_, hover_out) = draw(vec![Event::PointerMoved(at)], None);
        assert_ne!(hover_out.platform_output.cursor_icon, egui::CursorIcon::PointingHand);

        let _ = draw(crate::test_support::pointer(at, true), Some(at));
        let mut release = crate::test_support::pointer(at, false);
        release.push(Event::PointerGone);
        let (action, _) = draw(release, None);
        assert_eq!(action, Some(ViewAction::Home));
    }

    #[test]
    fn a_drag_on_the_compass_returns_orbit_steps_and_ends_on_release() {
        let ctx = crate::test_support::context();
        let mut drag = Drag::default();
        let start = pos2(180.0, 215.0);
        run(&ctx, vec![Event::PointerMoved(start)], Some(start), &mut drag);
        let (_, pressed) = run(&ctx, crate::test_support::pointer(start, true), Some(start), &mut drag);
        assert!(pressed.grabbed && pressed.step.is_none());
        let mut steps = Vec::new();
        for x in [190.0, 200.0, 230.0] {
            let at = pos2(x, 205.0);
            let (snap, orbit) = run(&ctx, vec![Event::PointerMoved(at)], Some(at), &mut drag);
            assert_eq!(snap, None, "dragging over a tip does not snap");
            steps.extend(orbit.step);
        }
        let travel = steps.iter().fold((0.0, 0.0, false), |(x, y, held), s| (x + s.dx, y + s.dy, held || s.snap));
        assert!(!steps.is_empty());
        assert_eq!(travel, (50.0, -10.0, false), "the steps add up to the pointer's travel once the drag is decided");
        let end = pos2(230.0, 205.0);
        let (_, released) = run(&ctx, crate::test_support::pointer(end, false), Some(end), &mut drag);
        assert!(released.released && drag.at.is_none());
    }
}
