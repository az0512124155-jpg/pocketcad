//! The on-screen keyboard on a tablet or a phone (#24022). A field that takes the keyboard by
//! itself (a sketch tool's value box, a dialog's first value) asks the platform for text input,
//! and on a touch screen that brings up the system keyboard over half the screen. While the app
//! is used with a finger or a pen, a focused field asks for nothing until you tap it; then a
//! value field gets the number pad under it, and any other text field the system keyboard. The
//! pad's Keyboard key hands that field over to the system keyboard. A mouse keeps today's
//! behaviour, and so does a hardware keyboard (its keys still reach the focused field).
//!
//! The pad's keys reach the field as the keys they stand for, next frame, so every field edits
//! as if they were typed. The sketch dimension box draws its own pad (`dim_view`).
//!
//! A hardware keyboard attached to the tablet takes over from the hand: a pressed physical key
//! (a platform key event, never a synthetic pad or script event) ends hand mode until the next
//! finger or pen press, so its typing reaches the focused field with no pad or tap needed first.
//! On Android and iOS, where asking for the input method is what raises the soft keyboard, the
//! field then asks for none while the hardware keyboard is in use: the soft keyboard stays down
//! and the keys still arrive. Everywhere else the input method stays as it was, so composition
//! (for example Japanese) is untouched there.

use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};

use crate::SolveApp;
use crate::input_sources::Source;
use crate::ui_kit::{Container, PadKey, Surface};
use solidcraft_theme::Tokens;

/// How wide the pad is: four keys a fingertip can hit.
const PAD_WIDTH: f32 = 220.0;

#[derive(Clone, Copy, Default)]
struct State {
    /// The focused field tapped with a finger or a pen: it may have its pad or the keyboard.
    tapped: Option<egui::Id>,
    replace: Option<egui::Id>,
    /// The value field whose pad gave way to the system keyboard.
    keyboard: Option<egui::Id>,
    /// egui's focus rule from before the pad showed: a tap on the pad keeps the field's keyboard.
    surrender_before: Option<egui::SurrenderFocusOn>,
    /// A physical key was pressed after the last finger or pen press: a hardware keyboard is
    /// in use, so hand mode (pad, tap-to-type, no system keyboard) stands down.
    hardware: bool,
}

fn state_id() -> egui::Id {
    egui::Id::unique("sc_touch_keyboard")
}

/// Let the focused field `id` have the system keyboard, as if it had been tapped (the dimension
/// box's own pad handing over).
pub(crate) fn allow(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<State>(state_id()).tapped = Some(id));
}

/// After the frame: the number pad under a tapped value field, and no system keyboard for a
/// field that hasn't been tapped, while the app is used with a finger or a pen.
pub(crate) fn hold(app: &mut SolveApp, ctx: &egui::Context) {
    let mut s = ctx.data(|data| data.get_temp::<State>(state_id())).unwrap_or_default();
    // A hardware keyboard's press carries a physical key; the pad's own synthetic keys and
    // scripted input do not, so they never end hand mode. The hand takes it back on its next
    // press. Raw events, as the cells' own commits read them: widgets may have consumed the
    // press from `events` by the time this runs after layout.
    if ctx.input(|i| i.raw.events.iter().any(|event| matches!(event, Event::Key { pressed: true, physical_key: Some(_), .. }))) {
        s.hardware = true;
    }
    let hand = matches!(app.pointers.latest(), Some((Source::Touch | Source::Pen, _)));
    if hand && ctx.input(|i| i.pointer.any_pressed()) {
        s.hardware = false;
    }
    let by_hand = hand && !s.hardware;
    let focused = ctx.memory(|memory| memory.focused());
    s.tapped = s.tapped.filter(|id| Some(*id) == focused);
    s.keyboard = s.keyboard.filter(|id| Some(*id) == focused);
    s.replace = s.replace.filter(|id| Some(*id) == focused && by_hand);
    let mut pad = None;
    if let Some(id) = focused.filter(|_| by_hand) {
        // Not `read_response`: working out a response gives up the field's keyboard on a press
        // elsewhere, a press on the pad included.
        let field = ctx.viewport(|v| v.this_pass.widgets.get(id).or_else(|| v.prev_pass.widgets.get(id)).map(|w| w.rect));
        let tap = ctx.input(|i| (i.pointer.any_pressed() || i.pointer.any_released()).then(|| i.pointer.interact_pos()).flatten());
        if tap.zip(field).is_some_and(|(p, r)| r.contains(p)) {
            if s.tapped != Some(id) {
                s.replace = Some(id);
            } else if ctx.input(|i| i.pointer.any_pressed()) {
                s.replace = None;
            }
            s.tapped = Some(id);
        }
        let wants_pad = s.tapped == Some(id) && s.keyboard != Some(id) && crate::ui_kit::focused_value_field(ctx) == Some(id);
        if let Some(field) = field.filter(|_| wants_pad) {
            let (key, rect) = show_pad(ctx, field);
            pad = Some((rect, field));
            if key == Some(PadKey::Keyboard) {
                s.keyboard = Some(id);
            }
            if let Some(key) = key {
                // Reassert the selection after the keypad tap. A focus transition may
                // have collapsed it since the editor was opened.
                if s.replace.take() == Some(id)
                    && ctx.data(|data| data.get_temp::<bool>(id.with("pad_literal"))).unwrap_or(true)
                    && matches!(key, PadKey::Insert(text) if text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '(')))
                {
                    app.synthetic.extend(select_all_events());
                }
                app.synthetic.extend(pad_events(key));
            }
        }
        if s.tapped != Some(id) || pad.is_some() {
            ctx.output_mut(|o| o.ime = None);
        }
    }
    // While the pad shows, a press on it doesn't take the keyboard from the field; a press
    // anywhere else does, as egui's own rule would.
    match (pad.is_some(), s.surrender_before) {
        (true, None) => {
            s.surrender_before = Some(ctx.options(|o| o.input_options.surrender_focus_on));
            ctx.options_mut(|o| o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never);
        }
        (false, Some(before)) => {
            s.surrender_before = None;
            ctx.options_mut(|o| o.input_options.surrender_focus_on = before);
        }
        _ => {}
    }
    if let (Some((rect, field)), Some(id)) = (pad, focused)
        && let Some(p) = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten())
        && !rect.contains(p)
        && !field.contains(p)
    {
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
    // On Android/iOS the IME output is what raises the soft keyboard: while a hardware keyboard
    // is in use it stays down, though its keys still reach the focused field, and a finger or
    // pen press above hands back to hand mode. Other platforms keep their input method, which
    // composition needs there.
    if s.hardware && matches!(ctx.os(), egui::os::OperatingSystem::Android | egui::os::OperatingSystem::IOS) {
        ctx.output_mut(|o| o.ime = None);
    }
    ctx.data_mut(|data| data.insert_temp(state_id(), s));
}

/// Prefer the open side of the inspector so the edited field and adjacent rows remain visible.
fn pad_position(screen: Rect, field: Rect, size: egui::Vec2, gap: f32) -> Pos2 {
    let left = field.left() - gap - size.x;
    let right = field.right() + gap;
    let below = field.bottom() + gap;
    let above = field.top() - gap - size.y;
    let side_y = (field.center().y - size.y * 0.5).min(screen.bottom() - size.y).max(screen.top());
    if left >= screen.left() && (field.center().x >= screen.center().x || right + size.x > screen.right()) {
        return Pos2::new(left, side_y);
    }
    if right + size.x <= screen.right() {
        return Pos2::new(right, side_y);
    }
    let x = field.left().min(screen.right() - size.x).max(screen.left());
    let y = if below + size.y <= screen.bottom() || (above < screen.top() && field.center().y < screen.center().y) {
        below.min(screen.bottom() - size.y)
    } else {
        above
    };
    Pos2::new(x, y.max(screen.top()))
}

#[test]
fn pad_stays_visible_and_clear_of_the_field_when_space_permits() {
    for (w, h, pw, ph) in [(1280.0, 800.0, 322.0, 246.0), (720.0, 360.0, 322.0, 246.0), (390.0, 844.0, 230.0, 342.0)] {
        let screen = Rect::from_min_size(Pos2::new(8.0, 22.0), vec2(w, h));
        let size = vec2(pw, ph);
        for i in 0..=10 {
            for j in 0..=10 {
                let field = Rect::from_min_size(screen.min + vec2((w - 120.0) * i as f32 / 10.0, (h - 44.0) * j as f32 / 10.0), vec2(120.0, 44.0));
                let pad = Rect::from_min_size(pad_position(screen, field, size, 4.0), size);
                assert!(screen.expand(0.01).contains_rect(pad));
                let space = field.left() - screen.left() >= pw + 4.0
                    || screen.right() - field.right() >= pw + 4.0
                    || field.top() - screen.top() >= ph + 4.0
                    || screen.bottom() - field.bottom() >= ph + 4.0;
                assert!(!space || !pad.intersects(field));
            }
        }
    }
}

fn show_pad(ctx: &egui::Context, field: Rect) -> (Option<PadKey>, Rect) {
    let t = Tokens::get();
    let screen = ctx.content_rect();
    let gap = t.space_4;
    let estimate_for = |width: f32, rows: f32| vec2(width + 2.0 * gap + 2.0, rows * 44.0 + (rows + 1.0) * gap + 2.0);
    let broad = estimate_for(312.0, 5.0);
    let narrow = estimate_for(PAD_WIDTH, 7.0);
    let fits = |size| {
        let pad = Rect::from_min_size(pad_position(screen, field, size, gap), size);
        screen.contains_rect(pad) && !pad.intersects(field)
    };
    let prefer_wide = screen.width() >= 640.0 || screen.height() < 420.0;
    let wide = screen.width() >= broad.x && (prefer_wide && fits(broad) || !fits(narrow));
    let (width, estimate) = if wide { (312.0, broad) } else { (PAD_WIDTH, narrow) };
    let area = egui::Id::unique("sc_number_pad_area").with(wide);
    let size = ctx.memory(|m| m.area_rect(area)).map_or(estimate, |r| r.size());
    let pos = pad_position(screen, field, size, gap);
    let shown = Container::new(ctx, Surface::Popup).area(area).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
        let frame = Container::popup_frame(ui.style()).fill(t.dialog_body).inner_margin(t.space_4);
        Container::show_backing(ui, frame, |ui| {
            ui.set_width(width);
            crate::ui_kit::number_pad(ui).0
        })
        .inner
    });
    (shown.inner, shown.response.rect)
}

fn select_all_events() -> [Event; 2] {
    [true, false].map(|pressed| Event::Key { key: Key::A, physical_key: None, pressed, repeat: false, modifiers: Modifiers::COMMAND })
}

/// The keys a pad key stands for.
fn pad_events(key: PadKey) -> Vec<Event> {
    let press =
        |key: Key, modifiers: Modifiers| [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    match key {
        PadKey::Insert(text) => vec![Event::Text(text.to_owned())],
        PadKey::Backspace => press(Key::Backspace, Modifiers::NONE).to_vec(),
        PadKey::Clear => [press(Key::A, Modifiers::COMMAND), press(Key::Backspace, Modifiers::NONE)].concat(),
        PadKey::Enter => press(Key::Enter, Modifiers::NONE).to_vec(),
        PadKey::Cancel => press(Key::Escape, Modifiers::NONE).to_vec(),
        PadKey::Keyboard => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use crate::dialogs::Kind;
    use crate::input_sources::{Phase, PointerEvent, PointerFrame, Source};
    use crate::scenario::Harness;
    use serde_json::json;

    /// A finger lands on the screen (only the platform's pointer stream says so).
    fn finger(h: &mut Harness) {
        let mut frame = PointerFrame::default();
        for phase in [Phase::Down, Phase::Up] {
            frame.push(PointerEvent::new(Source::Touch, 7, phase, egui::pos2(4.0, 4.0), 0.0));
        }
        h.frame_with_input(vec![], frame);
    }

    fn pad_key(label: &str) -> Option<[f32; 2]> {
        let suffix = format!(":{label}");
        solidcraft_ui_registry::handles("dialog:button:").into_iter().find(|(k, _)| k.ends_with(&suffix)).map(|(_, at)| [at.x, at.y])
    }

    fn distance(h: &Harness) -> Option<String> {
        match &h.app.dialog.as_ref()?.kind {
            Kind::Extrude { distance, .. } => Some(distance.clone()),
            _ => None,
        }
    }

    /// With a finger, a dialog's value field asks for no system keyboard until it is tapped;
    /// tapped, it gets the number pad, whose keys type into it as typing would, and Keyboard hands
    /// it to the system keyboard. With a mouse the field asks for the keyboard as before.
    #[test]
    fn a_tapped_value_field_types_on_the_number_pad_and_asks_for_no_keyboard_before() {
        crate::dim_view::cancel();
        let mut h = Harness::new();
        h.app.home.open = false;
        h.app.run("sketch.create", json!({"plane":"XY"})).unwrap();
        h.app.run("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[50,30]})).unwrap();
        h.app.run("sketch.finish", json!({})).unwrap();
        h.call("ui.prefs", json!({"value_boxes_in_view": false}));
        h.call("ui.view", json!({"view":"top"}));
        h.call("ui.view", json!({"view":"fit"}));
        h.step(&json!({"start":"solid.extrude"})).unwrap();
        h.frames(8);
        if h.app.dialog.as_ref().is_some_and(|d| d.items().is_empty()) {
            h.step(&json!({"click": {"world": [15, 10, 0]}})).unwrap();
        }
        crate::test_support::click(&mut h, "dialog:Distance");
        h.frames(2);
        assert!(h.output.ime.is_some() && pad_key("8").is_none(), "a mouse: the keyboard, no pad");
        finger(&mut h);
        h.frames(2);
        assert!(h.output.ime.is_none() && pad_key("8").is_none(), "a finger: nothing until the field is tapped");
        crate::test_support::click(&mut h, "dialog:Distance");
        h.frames(2);
        assert!(h.output.ime.is_none() && pad_key("8").is_some(), "tapped: the pad, still no system keyboard");
        for label in ["1", "2"] {
            let at = pad_key(label).unwrap_or_else(|| panic!("the pad's {label} key"));
            h.step(&json!({"click": at})).unwrap();
            h.frames(1);
        }
        assert_eq!(distance(&h).as_deref(), Some("12"));
        let at = pad_key("Keyboard").expect("the pad's Keyboard key");
        h.step(&json!({"click": at})).unwrap();
        h.frames(2);
        assert!(h.output.ime.is_some() && pad_key("8").is_none(), "Keyboard: the system keyboard instead of the pad");
        assert_eq!(distance(&h).as_deref(), Some("12"), "the field kept its value and the keyboard");
    }

    /// After a finger, a hardware keyboard's physical key press ends hand mode: no pad, and
    /// its keys reach the focused field with no tap first. Off Android/iOS the field asks for
    /// the input method as before (composition keeps it there); on Android it asks for none
    /// while the hardware keyboard is in use, so no soft keyboard rises over the field. The
    /// pad's own synthetic keys carry no physical key, so they never end hand mode. A later
    /// finger press on the field brings the pad back.
    #[test]
    fn a_hardware_key_press_ends_hand_mode_until_the_next_finger_press() {
        crate::dim_view::cancel();
        let mut h = Harness::new();
        h.app.home.open = false;
        h.app.run("sketch.create", json!({"plane":"XY"})).unwrap();
        h.app.run("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[50,30]})).unwrap();
        h.app.run("sketch.finish", json!({})).unwrap();
        h.call("ui.prefs", json!({"value_boxes_in_view": false}));
        h.call("ui.view", json!({"view":"top"}));
        h.call("ui.view", json!({"view":"fit"}));
        h.step(&json!({"start":"solid.extrude"})).unwrap();
        h.frames(8);
        if h.app.dialog.as_ref().is_some_and(|d| d.items().is_empty()) {
            h.step(&json!({"click": {"world": [15, 10, 0]}})).unwrap();
        }
        finger(&mut h);
        h.frames(2);
        crate::test_support::click(&mut h, "dialog:Distance");
        h.frames(2);
        assert!(h.output.ime.is_none() && pad_key("8").is_some(), "a finger: the pad, still no system keyboard");
        // A hardware keyboard press: a key event with a physical key, as the platform sends.
        let key = |pressed: bool| egui::Event::Key {
            key: egui::Key::Num9,
            physical_key: Some(egui::Key::Num9),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        h.ctx.set_os(egui::os::OperatingSystem::Nix);
        h.frame_with_input(vec![key(true), key(false), egui::Event::Text("9".to_owned())], PointerFrame::default());
        h.frames(2);
        assert!(h.output.ime.is_some() && pad_key("8").is_none(), "a hardware key off Android/iOS: the input method as before, no pad");
        assert!(distance(&h).is_some_and(|d| d != "12"), "the hardware key still typed into the field: {:?}", distance(&h));
        // On Android the same hardware use asks for no input method: no soft keyboard rises.
        h.ctx.set_os(egui::os::OperatingSystem::Android);
        h.frames(2);
        assert!(h.output.ime.is_none() && pad_key("8").is_none(), "a hardware keyboard on Android: no soft keyboard, no pad");
        // The hand takes over again on its next press in the field.
        crate::test_support::click(&mut h, "dialog:Distance");
        h.frames(2);
        assert!(h.output.ime.is_none() && pad_key("8").is_some(), "a finger again: the pad back, no system keyboard");
    }
}
