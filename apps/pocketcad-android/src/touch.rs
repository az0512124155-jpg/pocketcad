#[cfg(target_os = "android")]
use eframe::egui;
use egui::{Context, Event, Id, PointerButton, PointerState, RawInput, TouchPhase};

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
