//! Contextual model editing inside the existing touch ribbon. No extra
//! floating window or viewport inset. The second row always has a fallback
//! menu for commands that cannot fit alongside the primary tools.

use crate::text::ellipsize_middle;
use crate::{Button, Item, Menu, button_at};
use egui::{FontId, Rect, Ui, pos2, vec2};
use solidcraft_theme::Tokens;

pub struct Model<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub dimensions: Option<&'a str>,
    pub hint: &'a str,
    pub more: &'a str,
    pub export: &'a str,
    pub tools: &'a [(&'static str, String)],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Edit {
    Body(String),
    Tool(String),
    Export,
}

/// Translate the kind once and reorder the imported name only for painting.
/// The menu id and the selection command keep the original body name.
pub fn body_label(kind: &str, name: &str) -> String {
    format!("{kind} · {}", crate::file_view::file_title(name))
}

fn control(ui: &mut Ui, rect: Rect, id: &str, label: &str, tone: Button) -> egui::Response {
    let font = FontId::proportional(Tokens::get().font_label);
    let inset = if id == "body" { 44.0 } else { 24.0 };
    let caption = ellipsize_middle(ui, label, font, (rect.width() - inset).max(4.0));
    let response = button_at(ui, id, rect, caption, tone);
    solidcraft_ui_registry::publish_target(&format!("import_edit:{id}"), response.rect);
    response
}

/// Resolve potentially large assemblies only when the selector is open.
pub fn show(ui: &mut Ui, area: Rect, model: &Model<'_>, choices: impl FnOnce() -> Vec<Item>) -> Option<Edit> {
    let t = Tokens::get();
    let gap = 4.0;
    let width = area.width() - 2.0 * gap;
    let h = ((area.height() - gap) * 0.5).min(50.0);
    if width < 94.0 || h < 32.0 {
        return None;
    }
    let left = area.left() + gap;
    let top = area.center().y - h - 0.5 * gap;
    let first = |x, w| Rect::from_min_size(pos2(x, top), vec2(w, h));
    let action = |x, w| Rect::from_min_size(pos2(x, top + h + gap), vec2(w, h));
    let measure = |ui: &Ui, label: &str| {
        let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(t.font_label), t.text);
        (galley.size().x + 36.0).ceil().max(64.0)
    };
    let export = measure(ui, model.export).min(width * 0.42).max(44.0);
    let selector = (width - export - gap).min(320.0);
    let text = body_label(model.kind, model.name);
    let select = control(ui, first(left, selector), "body", &text, Button::Normal);
    crate::ribbon::dropdown_arrow(ui.painter(), pos2(select.rect.right() - 13.0, select.rect.center().y), t.text_dim);
    let mut picked = None;
    if (select.clicked() || Menu::response_is_open(&select))
        && let Some(item) = Menu::button_items(&select, &choices())
    {
        picked = Some(Edit::Body(item.id));
    }
    let right = left + width - export;
    let mut info = first(left + selector + 12.0, right - left - selector - 24.0);
    for (label, ink) in [(model.dimensions, t.text), (Some(model.hint), t.text_dim)] {
        if let Some(label) = label {
            let w = measure(ui, label);
            if info.width() >= w {
                ui.painter().text(info.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(t.font_label), ink);
                info.min.x += w;
            }
        }
    }
    if control(ui, first(right, export), "export", model.export, Button::Normal).clicked() {
        picked = Some(Edit::Export);
    }
    let mut x = left;
    let more = measure(ui, model.more).min(width * 0.4).max(44.0);
    for (i, (id, label)) in model.tools.iter().enumerate() {
        let remaining = left + width - x;
        let last = i + 1 == model.tools.len();
        let w = measure(ui, label).max(94.0);
        let room = if last { remaining } else { remaining - more - gap };
        if w > room && (i > 0 || room < 74.0) {
            let overflow = control(ui, action(x, more.min(remaining)), "more", model.more, Button::Normal);
            let items: Vec<_> = model.tools[i..].iter().map(|(id, label)| Item::action(id, label, "")).collect();
            if let Some(item) = Menu::button_items(&overflow, &items) {
                picked = Some(Edit::Tool(item.id));
            }
            break;
        }
        let w = w.min(room);
        let tone = if i == 0 { Button::Primary } else { Button::Normal };
        if control(ui, action(x, w), id, label, tone).clicked() {
            picked = Some(Edit::Tool((*id).to_owned()));
        }
        x += w + gap;
    }
    picked
}
