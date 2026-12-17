//! Native Android touch handling: cancelled contacts, the soft keyboard gate, and the
//! pointer-source stream (`PointerReader`) the pen/finger logic reads.
//!
//! The vendored winit forwards each MotionEvent's tool type on its `Touch`
//! (`vendor/winit/src/event.rs`, `ToolType`; the Android backend fills it from
//! `Pointer::tool_type()`), so `PointerReader` labels a contact a pen, a finger, an eraser,
//! a mouse or a palm instead of guessing. From that stream pen taps, pen double-taps, finger
//! navigation, palm rejection and pen-only sketch drags follow (docs/input-sources.md,
//! "Adding a platform", steps 1-6; the logic is `pencil.rs` and `navigation.rs`).
//! Barrel/eraser button bits and pen hover are not in a winit `Touch`, so a pen event here
//! carries only the tip bit.

#[cfg(target_os = "android")]
use eframe::egui;
use egui::{Context, Event, Id, PointerButton, PointerState, RawInput, TouchPhase};
use solidcraft_ui_egui::input_sources::{MAX_CONTACTS, Phase, PointerEvent, PointerFrame, Source};
use std::time::Instant;
use winit::event::{ToolType, TouchPhase as WinitTouchPhase, WindowEvent};

/// Convert Android's physical content bounds to egui points. During rotation or
/// surface creation Android can still report the preceding frame's rectangle.
pub(crate) fn safe_area(size: egui::Vec2, scale: f32, bounds: [i32; 4]) -> egui::SafeAreaInsets {
    if !size.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return egui::SafeAreaInsets::default();
    }
    let [left, top, right, bottom] = bounds.map(|n| n as f32 / scale);
    if left < 0.0 || top < 0.0 || right <= left || bottom <= top || right > size.x + 0.5 || bottom > size.y + 0.5 {
        return egui::SafeAreaInsets::default();
    }
    egui::SafeAreaInsets(egui::epaint::MarginF32 { left, top, right: (size.x - right).max(0.0), bottom: (size.y - bottom).max(0.0) })
}

/// egui's root UI spans the whole surface, even when input has safe-area insets.
/// Constrain the editor and its clip together without translating pointer events.
pub(crate) fn content_ui(ui: &mut egui::Ui) -> egui::Ui {
    let rect = ui.ctx().content_rect().intersect(ui.max_rect());
    let mut content = ui.new_child(egui::UiBuilder::new().id_salt("android_content").max_rect(rect));
    content.shrink_clip_rect(rect);
    content
}

/// Android Back arrives as BrowserBack. Give Home, a foreground menu, search or modal
/// the same cancellation path as Escape. Outside those surfaces preserve Back
/// for editing in place. Holding the key must not dismiss the next surface.
pub(crate) fn overlay_back(raw: &mut egui::RawInput, dismissing: &mut bool, overlay: impl Fn() -> bool) {
    raw.events.retain_mut(|event| {
        let egui::Event::Key { key: key @ egui::Key::BrowserBack, pressed, repeat, modifiers, .. } = event else {
            return true;
        };
        if *pressed && !*repeat {
            *dismissing = modifiers.is_none() && overlay();
        }
        if *dismissing {
            if *pressed && *repeat {
                return false;
            }
            *key = egui::Key::Escape;
            if !*pressed {
                *dismissing = false;
            }
        }
        true
    });
}

/// A slow frame between down and up can be longer than egui's long-press
/// timeout. Only the release of a still-clickable contact gets this frame's
/// allowance. Movement, a long press already acted on, or cancellation wins.
pub(crate) fn allow_delayed_tap(ctx: &egui::Context, raw: &egui::RawInput, release: Option<(egui::TouchId, std::time::Duration)>) -> Option<f64> {
    let (contact, held) = release?;
    let now = raw.time?;
    let limit = ctx.options(|o| o.input_options.max_click_duration);
    if held.as_secs_f64() > limit {
        return None;
    }
    let started =
        ctx.input(|i| if i.pointer.primary_down() && i.pointer.could_any_button_be_click() { i.pointer.press_start_time() } else { None })?;
    let elapsed = now - started;
    if !elapsed.is_finite() || elapsed <= limit {
        return None;
    }
    let mut matched = false;
    for event in &raw.events {
        match event {
            egui::Event::Touch { id, phase: egui::TouchPhase::End, .. } if *id == contact && !matched => matched = true,
            egui::Event::Touch { id, phase: egui::TouchPhase::Move, .. } if *id == contact => {}
            egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. } if matched => {
                ctx.options_mut(|o| o.input_options.max_click_duration = elapsed + 0.001);
                return Some(limit);
            }
            egui::Event::Touch { .. } | egui::Event::PointerGone | egui::Event::PointerButton { .. } | egui::Event::WindowFocused(false) => {
                return None;
            }
            _ => {}
        }
    }
    None
}

/// egui-winit emits PointerGone without a release when the primary touch cancels.
pub(crate) fn cancel_pointer(ctx: &Context, raw: &mut RawInput) {
    let mut start = 0;
    let mut cancelled = Vec::new();
    for (index, event) in raw.events.iter().enumerate() {
        match event {
            Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => start = index + 1,
            Event::Touch { phase: TouchPhase::Cancel, .. } if matches!(raw.events.get(index + 1), Some(Event::PointerGone)) => {
                cancelled.push(start..index);
                start = index + 2;
            }
            _ => {}
        }
    }
    if cancelled.is_empty() {
        return;
    }
    // Only a cancellation before the first release can invalidate the previous frame's press.
    if cancelled[0].start == 0 {
        ctx.input_mut(|input| {
            if input.pointer.primary_down() {
                input.pointer = PointerState::default();
            }
        });
    }
    // Keep completed clicks, subsequent presses and the Touch events used by navigation.
    let mut cancelled = cancelled.into_iter().peekable();
    let mut index = 0;
    raw.events.retain(|event| {
        while cancelled.peek().is_some_and(|range| range.end <= index) {
            cancelled.next();
        }
        let discard = cancelled.peek().is_some_and(|range| range.contains(&index))
            && matches!(event, Event::PointerMoved(_) | Event::PointerButton { button: PointerButton::Primary, pressed: true, .. });
        index += 1;
        !discard
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const POS: egui::Pos2 = egui::pos2(25.0, 10.0);

    #[test]
    fn content_bounds_follow_system_bars_and_window_changes() {
        let tablet = egui::vec2(1280.0, 800.0);
        let insets = super::safe_area(tablet, 2.0, [0, 48, 2560, 1536]).0;
        assert_eq!([insets.left, insets.top, insets.right, insets.bottom], [0.0, 24.0, 0.0, 32.0]);
        let phone = egui::vec2(390.0, 844.0);
        let ime = super::safe_area(phone, 3.0, [6, 90, 1164, 1500]).0;
        assert_eq!([ime.left, ime.top, ime.right, ime.bottom], [2.0, 30.0, 2.0, 344.0]);
        for bounds in [[0; 4], [0, 0, 1170, 2532], [0, 48, 2560, 1536], [8, 8, 4, 4]] {
            assert_eq!(super::safe_area(phone, 3.0, bounds).0, egui::epaint::MarginF32::default());
        }
    }

    #[test]
    fn editor_uses_content_bounds_once_and_expands_again_after_the_keyboard_closes() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        for (bounds, expected) in [
            ([0, 48, 2560, 1536], egui::Rect::from_min_max(egui::pos2(0.0, 24.0), egui::pos2(1280.0, 768.0))),
            ([42, 48, 2560, 880], egui::Rect::from_min_max(egui::pos2(21.0, 24.0), egui::pos2(1280.0, 440.0))),
            ([0, 0, 2560, 1600], screen),
        ] {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                safe_area_insets: Some(super::safe_area(screen.size(), 2.0, bounds)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut content = super::content_ui(ui);
                assert_eq!(content.available_rect_before_wrap(), expected);
                assert_eq!(content.clip_rect(), expected);
                assert_eq!(content.ctx().viewport_rect(), screen);
                assert_eq!(super::content_ui(&mut content).max_rect(), expected);
            });
            output.textures_delta.clear();
        }
    }

    #[test]
    fn back_cancels_one_overlay_and_preserves_non_overlay_keys() {
        let key = |key, pressed, repeat| egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers: egui::Modifiers::NONE };
        let back = egui::Key::BrowserBack;
        let mut routed = false;
        let mut raw = egui::RawInput { events: vec![key(back, true, false)], ..Default::default() };
        super::overlay_back(&mut raw, &mut routed, || true);
        assert_eq!(raw.events, [key(egui::Key::Escape, true, false)]);
        raw.events = vec![key(back, true, true), key(back, false, false), key(back, true, false), key(back, false, false)];
        super::overlay_back(&mut raw, &mut routed, || false);
        assert_eq!(raw.events, [key(egui::Key::Escape, false, false), key(back, true, false), key(back, false, false)]);
        raw.events = vec![key(egui::Key::Enter, true, false), key(back, true, false), key(back, false, false)];
        super::overlay_back(&mut raw, &mut routed, || true);
        assert_eq!(raw.events, [key(egui::Key::Enter, true, false), key(egui::Key::Escape, true, false), key(egui::Key::Escape, false, false)]);
        assert!(!routed);
    }

    #[test]
    fn android_tap_duration_survives_a_slow_frame_without_replaying_drags_or_holds() {
        use egui::{Event, Modifiers, PointerButton, RawInput, TouchDeviceId, TouchId, TouchPhase, pos2};
        use std::time::Duration;
        let point = pos2(60.0, 40.0);
        let button = |pressed| Event::PointerButton { pos: point, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let touch = |phase| Event::Touch { device_id: TouchDeviceId(1), id: TouchId(8), phase, pos: point, force: None };
        let frame = |time, events| RawInput { time: Some(time), events, ..Default::default() };
        let tap = |held: u64, id, drag, already_held, cancelled, correct: bool| {
            let ctx = egui::Context::default();
            let normal = ctx.options(|o| o.input_options.max_click_duration);
            let press = frame(1.0, vec![touch(TouchPhase::Start), Event::PointerMoved(point), button(true)]);
            ctx.run_ui(press, |_| {}).textures_delta.clear();
            if already_held {
                ctx.run_ui(frame(2.0, vec![]), |_| {}).textures_delta.clear();
            }
            let mut events = Vec::new();
            if drag {
                events.push(Event::PointerMoved(pos2(108.0, 40.0)));
            }
            if cancelled {
                events.extend([touch(TouchPhase::Cancel), Event::PointerGone]);
            } else {
                events.extend([touch(TouchPhase::End), button(false), Event::PointerGone]);
            }
            let release = frame(2.5, events);
            let timing = correct.then_some((TouchId(id), Duration::from_millis(held)));
            let restore = allow_delayed_tap(&ctx, &release, timing);
            let mut clicked = false;
            let mut output = ctx.run_ui(release, |ui| {
                if let Some(limit) = restore {
                    ui.ctx().options_mut(|o| o.input_options.max_click_duration = limit);
                }
                clicked |= ui.input(|i| i.pointer.primary_clicked());
            });
            output.textures_delta.clear();
            assert_eq!(normal, ctx.options(|o| o.input_options.max_click_duration));
            clicked
        };
        assert!(!tap(105, 8, false, false, false, false), "the raw delayed frame drops this tap");
        assert!(tap(105, 8, false, false, false, true));
        assert!(!tap(105, 7, false, false, false, true), "other finger");
        assert!(!tap(995, 8, false, false, false, true), "held");
        assert!(!tap(105, 8, true, false, false, true), "moved");
        assert!(!tap(105, 8, false, true, false, true), "long press already handled");
        assert!(!tap(105, 8, false, false, true, true), "cancel");
    }

    fn button(pressed: bool) -> Event {
        Event::PointerButton { pos: POS, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    fn cancel() -> [Event; 2] {
        [
            Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: TouchPhase::Cancel, pos: POS, force: None },
            Event::PointerGone,
        ]
    }

    #[test]
    fn cancellation_keeps_a_completed_tap_and_a_fresh_press() {
        let ctx = Context::default();
        let mut raw = RawInput {
            events: [
                vec![button(true), button(false), Event::PointerGone, Event::PointerMoved(POS), button(true)],
                cancel().to_vec(),
                vec![button(true)],
            ]
            .concat(),
            ..Default::default()
        };
        cancel_pointer(&ctx, &mut raw);
        assert_eq!(raw.events, [vec![button(true), button(false), Event::PointerGone], cancel().to_vec(), vec![button(true)]].concat());
    }

    #[test]
    fn keyboard_requires_a_completed_click_in_the_focused_field() {
        let ctx = Context::default();
        let mut text = String::from("12");
        let id = Id::unique("dimension");
        let mut keyboard = None;
        let mut frame = |events| {
            let mut raw = RawInput { events, ..Default::default() };
            cancel_pointer(&ctx, &mut raw);
            let mut output = ctx.run_ui(raw, |ui| {
                ui.ctx().memory_mut(|memory| memory.request_focus(id));
                ui.add(egui::TextEdit::singleline(&mut text).id(id));
                gate_keyboard(ui.ctx(), &mut keyboard);
            });
            output.textures_delta.clear();
            output.platform_output.ime.is_some()
        };

        assert!(!frame(vec![]));
        assert!(!frame([vec![Event::PointerMoved(POS), button(true)], cancel().to_vec()].concat()));
        assert!(!frame(vec![Event::PointerMoved(POS), button(true)]));
        assert!(ctx.input(|input| input.pointer.primary_down()));
        assert!(!frame(cancel().to_vec()));
        assert!(!ctx.input(|input| input.pointer.primary_down()));
        assert!(!frame(vec![Event::PointerMoved(POS), button(true)]));
        assert!(frame([vec![button(false), Event::PointerGone, Event::PointerMoved(POS), button(true)], cancel().to_vec()].concat()));
        assert!(frame(vec![]));
    }

    fn winit_touch(id: u64, phase: WinitTouchPhase, x: f64, force: Option<winit::event::Force>, tool_type: ToolType) -> WindowEvent {
        WindowEvent::Touch(winit::event::Touch {
            device_id: winit::event::DeviceId::dummy(),
            phase,
            location: winit::dpi::PhysicalPosition::new(x, 40.0),
            force,
            tool_type,
            #[cfg(target_os = "android")]
            gesture_duration: None,
            id,
        })
    }

    #[test]
    fn tool_types_name_their_source() {
        for (tool_type, source) in [
            (ToolType::Finger, Some(Source::Touch)),
            (ToolType::Stylus, Some(Source::Pen)),
            (ToolType::Eraser, Some(Source::Eraser)),
            (ToolType::Mouse, Some(Source::Mouse)),
            (ToolType::Palm, None),
            (ToolType::Unknown, Some(Source::Unknown)),
        ] {
            assert_eq!(source_for_tool_type(tool_type), source, "{tool_type:?}");
        }
    }

    /// A stylus contact is a pen event (primary, tip bit, its pressure), its egui touch is
    /// named a pen's, and a finger landing beside it is the second contact, not the primary.
    #[test]
    fn a_stylus_contact_is_a_pen_event_and_names_its_touch() {
        let mut reader = PointerReader::default();
        let pen = winit_touch(7, WinitTouchPhase::Started, 20.0, Some(winit::event::Force::Normalized(0.5)), ToolType::Stylus);
        reader.note(&pen, 2.0);
        let frame = reader.take();
        assert_eq!(frame.events.len(), 1);
        let e = &frame.events[0];
        assert_eq!(
            (e.source, e.id, e.is_primary, e.phase, e.buttons, e.button, e.sample.pos, e.sample.pressure),
            (Source::Pen, 7, true, Phase::Down, 1, Some(0), egui::pos2(10.0, 20.0), Some(0.5))
        );
        assert_eq!(frame.touch_sources, vec![(egui::TouchId(7), Source::Pen)]);

        let finger = winit_touch(8, WinitTouchPhase::Started, 60.0, None, ToolType::Finger);
        reader.note(&finger, 2.0);
        let frame = reader.take();
        assert_eq!(frame.events.len(), 1);
        assert_eq!((frame.events[0].source, frame.events[0].is_primary), (Source::Touch, false));

        let moved = winit_touch(7, WinitTouchPhase::Moved, 24.0, Some(winit::event::Force::Normalized(0.75)), ToolType::Stylus);
        reader.note(&moved, 2.0);
        let frame = reader.take();
        assert_eq!((frame.events[0].phase, frame.events[0].buttons), (Phase::Move, 1));

        let lifted = winit_touch(7, WinitTouchPhase::Ended, 24.0, None, ToolType::Stylus);
        reader.note(&lifted, 2.0);
        let frame = reader.take();
        assert_eq!((frame.events[0].phase, frame.events[0].buttons, frame.events[0].button), (Phase::Up, 0, Some(0)));
    }

    /// A palm makes no pointer event and names no touch source, and takes no contact's place;
    /// a touch the platform did not name a tool for is `Unknown`, not a finger guessed from
    /// its pressure.
    #[test]
    fn a_palm_emits_nothing_and_an_unnamed_tool_type_is_unknown() {
        let mut reader = PointerReader::default();
        for phase in [WinitTouchPhase::Started, WinitTouchPhase::Moved, WinitTouchPhase::Ended] {
            let palm = winit_touch(9, phase, 20.0, Some(winit::event::Force::Normalized(1.0)), ToolType::Palm);
            reader.note(&palm, 1.0);
        }
        assert!(reader.take().is_empty(), "a palm contact is platform-rejected before the app");

        // The palm took no primary slot: the next contact down is the primary one.
        let finger = winit_touch(8, WinitTouchPhase::Started, 60.0, None, ToolType::Finger);
        reader.note(&finger, 1.0);
        let frame = reader.take();
        assert_eq!((frame.events.len(), frame.events[0].is_primary), (1, true));

        for phase in [WinitTouchPhase::Started, WinitTouchPhase::Moved, WinitTouchPhase::Ended] {
            let unnamed = winit_touch(9, phase, 20.0, Some(winit::event::Force::Normalized(1.0)), ToolType::Unknown);
            reader.note(&unnamed, 1.0);
        }
        let frame = reader.take();
        assert_eq!(frame.events.len(), 3);
        assert!(frame.events.iter().all(|e| e.source == Source::Unknown));
    }

    /// Unusable scales and positions are dropped; losing the focus loses every contact.
    #[test]
    fn hostile_values_are_dropped_and_lost_focus_loses_contacts() {
        let mut reader = PointerReader::default();
        let nan = winit_touch(7, WinitTouchPhase::Started, f64::NAN, None, ToolType::Stylus);
        reader.note(&nan, 1.0);
        let valid = winit_touch(7, WinitTouchPhase::Started, 20.0, None, ToolType::Stylus);
        reader.note(&valid, 0.0);
        assert!(reader.take().is_empty());

        reader.note(&valid, 1.0);
        reader.note(&WindowEvent::Focused(false), 1.0);
        let frame = reader.take();
        assert_eq!(frame.events.len(), 1);
        assert!(frame.lost);
    }
}

/// The source a touch's tool type names, or `None` for a palm: no pointer event, as the
/// platform already rejected it. The egui touch a palm still makes while a pen is down is
/// `pencil::filter`'s palm rule's business. A tool type the platform does not give (or a
/// future one) is `Unknown`, never a finger guessed from pressure or timing.
pub(crate) fn source_for_tool_type(tool_type: ToolType) -> Option<Source> {
    match tool_type {
        ToolType::Finger => Some(Source::Touch),
        ToolType::Stylus => Some(Source::Pen),
        ToolType::Eraser => Some(Source::Eraser),
        ToolType::Mouse => Some(Source::Mouse),
        ToolType::Palm => None,
        _ => Some(Source::Unknown),
    }
}

/// Physical pixels to points; `None` for a scale or position that is not a usable number.
fn points(x: f64, y: f64, pixels_per_point: f32) -> Option<egui::Pos2> {
    let pos = egui::pos2(x as f32, y as f32) / pixels_per_point;
    (pixels_per_point.is_finite() && pixels_per_point > 0.0 && pos.is_finite()).then_some(pos)
}

/// The window's touch events since the last frame, source and all, for
/// `SolveApp::raw_input_hook_with_input` — the Android reader docs/input-sources.md asks
/// for, beside the web (`pointer_stream.rs`) and desktop (`winit_pointers.rs`) ones.
/// egui-winit still makes egui's own events from the same touches; this keeps the tool
/// type they drop and names each egui touch's source with `note_touch_source`, so a pen's
/// touch leaves the frame in Pencil mode's filter (its press stays, for tools) and out of
/// touchscreen navigation (a pen drawing a sketch line does not drag the model), while a
/// finger's touch stays for both. Barrel/eraser button bits and hover are not in a winit
/// `Touch`, so a pen event here carries only the tip bit.
pub(crate) struct PointerReader {
    frame: PointerFrame,
    start: Instant,
    /// The touches down now, first first: the first is the primary one.
    touches: Vec<u64>,
    /// None on secondary, cancelled, ambiguous or lost contacts.
    #[cfg(target_os = "android")]
    pub(crate) release: Option<(egui::TouchId, std::time::Duration)>,
}

impl PointerReader {
    /// Note one window event; a touch's source is the tool type winit put on it.
    pub(crate) fn note(&mut self, event: &WindowEvent, pixels_per_point: f32) {
        let time = self.start.elapsed().as_secs_f64();
        match event {
            WindowEvent::Touch(touch) => {
                let Some(pos) = points(touch.location.x, touch.location.y, pixels_per_point) else { return };
                let Some(source) = source_for_tool_type(touch.tool_type) else { return };
                let phase = match touch.phase {
                    WinitTouchPhase::Started => Phase::Down,
                    WinitTouchPhase::Moved => Phase::Move,
                    WinitTouchPhase::Ended => Phase::Up,
                    WinitTouchPhase::Cancelled => Phase::Cancel,
                };
                if phase == Phase::Down && !self.touches.contains(&touch.id) && self.touches.len() < MAX_CONTACTS {
                    self.touches.push(touch.id);
                }
                let is_primary = self.touches.first() == Some(&touch.id);
                #[cfg(target_os = "android")]
                {
                    self.release = if phase == Phase::Up && is_primary && self.touches.len() == 1 && source == Source::Touch {
                        touch.gesture_duration.map(|held| (egui::TouchId(touch.id), held))
                    } else {
                        None
                    };
                }
                if matches!(phase, Phase::Up | Phase::Cancel) {
                    self.touches.retain(|t| *t != touch.id);
                }
                self.frame.note_touch_source(egui::TouchId(touch.id), source);
                // The same bits, so every winit id stays its own (ids past i64::MAX turn negative).
                let id = i64::from_ne_bytes(touch.id.to_ne_bytes());
                let mut e = PointerEvent::new(source, id, phase, pos, time);
                e.is_primary = is_primary;
                e.buttons = u16::from(matches!(phase, Phase::Down | Phase::Move));
                e.button = matches!(phase, Phase::Down | Phase::Up).then_some(0);
                e.sample.pressure = touch.force.map(|f| f.normalized() as f32);
                self.frame.push(e);
            }
            WindowEvent::Focused(false) => {
                self.touches.clear();
                #[cfg(target_os = "android")]
                {
                    self.release = None;
                }
                self.frame.lost = true;
            }
            _ => {}
        }
    }

    /// The events since the last frame, once.
    pub(crate) fn take(&mut self) -> PointerFrame {
        std::mem::take(&mut self.frame)
    }
}

impl Default for PointerReader {
    fn default() -> Self {
        Self {
            frame: PointerFrame::default(),
            start: Instant::now(),
            touches: Vec::new(),
            #[cfg(target_os = "android")]
            release: None,
        }
    }
}

pub(crate) fn gate_keyboard(ctx: &Context, keyboard_field: &mut Option<Id>) {
    let focused = ctx.memory(|memory| memory.focused());
    let clicked = focused.and_then(|id| ctx.read_response(id)).is_some_and(|response| response.clicked_by(PointerButton::Primary));
    ctx.output_mut(|output| {
        if output.ime.is_none() || *keyboard_field != focused {
            *keyboard_field = None;
        }
        if output.ime.is_some() && clicked {
            *keyboard_field = focused;
        }
        if keyboard_field.is_none() {
            output.ime = None;
        }
    });
}
