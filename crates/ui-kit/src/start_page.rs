//! The start page as a component: a rail of entries beside a titled body (action tiles, the
//! recent files and the samples, or a section of the host's tiles or reviews). The host gives
//! every label, icon, thumbnail and what each entry stands for (`A`); [`show`] draws the page and
//! returns the entry chosen this frame, which the host runs. Nothing here knows the app.
//!
//! Tiles and samples take a host [`Icon`] (a kit icon name, a texture or the host's painter);
//! context menus use the shared Item definition. Thumbnails are textures the host made.

use std::borrow::Cow;

use egui::vec2;

pub use crate::Icon;
use crate::{FileView, RecoveryMessage};
use solidcraft_theme::Tokens;
use solidcraft_ui_text::tr_by_id;

/// Text the host gives: borrowed when it has it, owned when it formatted it this frame.
pub type Label<'a> = Cow<'a, str>;

/// The whole page. `id` names it (`{id}:page`, `{id}:back`, `{id}:recent:N`, `{id}:sample:N`…).
pub struct Page<'a, A> {
    pub id: &'a str,
    /// The narrow layout's menu title, standing for the rail.
    pub name: Label<'a>,
    /// Whether the page takes input (not while a file picker or a load is up).
    pub interactive: bool,
    /// Left out when there is no document to go back to (the page shown at launch).
    pub back: Option<Back<'a, A>>,
    pub rail: Vec<RailItem<'a, A>>,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    /// An error shown under the hint.
    pub error: Option<Label<'a>>,
    pub body: Body<'a, A>,
}

/// The rail's first row, back to the open document.
pub struct Back<'a, A> {
    /// The label, with `{name}` for the document's name.
    pub template: Label<'a>,
    pub document: Label<'a>,
    pub shortcut: Label<'a>,
    pub chosen: A,
    /// Escape chooses the row too, while none of the page's own menus is open. Off for a host
    /// that handles Escape itself, for example to close its own windows over the page first.
    pub escape: bool,
}

pub enum RailItem<'a, A> {
    Entry(RailEntry<'a, A>),
    Separator,
}

pub struct RailEntry<'a, A> {
    pub id: Label<'a>,
    pub label: Label<'a>,
    /// The key hint drawn at the row's end (empty for none).
    pub shortcut: Label<'a>,
    pub selected: bool,
    pub enabled: bool,
    pub chosen: A,
}

pub enum Body<'a, A> {
    /// Boxed: the start section is far larger than the other bodies.
    Start(Box<Start<'a, A>>),
    Tiles(Tiles<'a, A>),
    Reviews(Reviews<'a, A>),
}

/// The start section: an optional recovery banner, the action tiles, the recent files and the
/// samples.
pub struct Start<'a, A> {
    pub banner: Option<Banner<'a, A>>,
    pub actions_title: Label<'a>,
    pub actions: Tiles<'a, A>,
    pub recent_title: Label<'a>,
    /// One-tap access to the host's saved files when the navigation rail is tucked away.
    pub saved_files: Option<(Label<'a>, A)>,
    /// Shown when there are no recent files.
    pub recent_empty: Label<'a>,
    pub recent: Vec<Recent<'a, A>>,
    pub samples_title: Label<'a>,
    pub samples: Vec<Sample<'a, A>>,
}

/// A grid of action tiles; `grid` keeps its widgets' state apart from other grids.
pub struct Tiles<'a, A> {
    pub grid: &'a str,
    pub tiles: Vec<Tile<'a, A>>,
}

pub struct Tile<'a, A> {
    pub id: Label<'a>,
    pub icon: Icon<'a>,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    /// Drawn as the page's main action.
    pub primary: bool,
    pub chosen: A,
}

pub struct Banner<'a, A> {
    pub title: Label<'a>,
    pub before_filename: Label<'a>,
    pub filename: Label<'a>,
    pub after_filename: Label<'a>,
    pub recover: (Label<'a>, A),
    pub discard: Option<(Label<'a>, A)>,
    /// A close (×) after the buttons, with its hover text: hides the banner, keeps the designs.
    pub close: Option<(Label<'a>, A)>,
}

pub struct Recent<'a, A> {
    pub title: Label<'a>,
    pub path: Label<'a>,
    /// A short location can be more useful on the card than a generic kind.
    pub show_path_on_card: bool,
    pub when: Label<'a>,
    pub kind: Label<'a>,
    /// What hovering the row says about the file's signing provenance, when it has any.
    pub security: Option<Label<'a>>,
    pub thumbnail: Option<crate::PreviewArt>,
    /// No picture could be made: a dimmed placeholder rather than a loading one.
    pub thumbnail_failed: bool,
    pub chosen: A,
    /// The row's context menu.
    pub menu: Vec<(crate::Item, A)>,
}

pub struct Sample<'a, A> {
    pub title: Label<'a>,
    pub description: Label<'a>,
    pub icon: Icon<'a>,
    pub thumbnail: Option<crate::PreviewArt>,
    pub chosen: A,
}

/// A list of entries to review (the recoverable designs), each with a keep and a drop action.
pub struct Reviews<'a, A> {
    /// Shown when the list is empty.
    pub empty: Label<'a>,
    pub items: Vec<Review<'a, A>>,
}

pub struct Review<'a, A> {
    pub title: Label<'a>,
    pub detail: Label<'a>,
    pub recover: (Label<'a>, A),
    pub discard: (Label<'a>, A),
}

/// Draw the page; the entry chosen this frame, if any.
pub fn show<A>(ui: &mut egui::Ui, page: Page<'_, A>) -> Option<A> {
    let t = Tokens::get();
    let Page { id, name, interactive, back, rail, title, hint, error, body } = page;
    let mut chosen = None;
    let escape = interactive
        && back.as_ref().is_some_and(|back| back.escape)
        && !egui::Popup::is_any_open(ui.ctx())
        && !crate::Menu::any_open(ui.ctx())
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut rail = Some((back, rail));
    let mut body = Some(body);
    FileView::page(ui, |ui| {
        ui.add_enabled_ui(interactive, |ui| {
            let full = ui.available_rect_before_wrap();
            solidcraft_ui_registry::publish_rect(&format!("{id}:page"), full);
            let required = if crate::ribbon::TOUCH { FileView::tile_min_width() * 2.0 + t.file_grid_gap } else { FileView::tile_min_width() };
            let narrow = full.width() < t.file_nav_width + required + t.file_content_inset_x * 2.0;
            let navigation_id = format!("{id}_navigation");
            if narrow {
                FileView::navigation(ui, |ui| {
                    // Keep the current design one tap away on phones. Only move
                    // Back out of the menu when the strip can fit both controls.
                    let menu_text = ui.painter().layout_no_wrap(name.to_string(), egui::FontId::proportional(t.font_label), t.form_ink);
                    let menu_width = menu_text.size().x + t.space_24 + t.space_8;
                    let direct = crate::ribbon::TOUCH
                        && ui.available_width() >= menu_width + ui.spacing().item_spacing.x + t.space_8 + crate::ribbon::TOUCH_TARGET
                        && rail.as_ref().is_some_and(|(back, _)| back.is_some());
                    let back = if direct { rail.as_mut().and_then(|(back, _)| back.take()) } else { None };
                    let mut menu = |ui: &mut egui::Ui| {
                        ui.set_min_width(t.file_nav_width.min((full.width() - 2.0 * t.space_16).max(0.0)));
                        FileView::navigation(ui, |ui| {
                            if let Some((back, rail)) = rail.take() {
                                navigation(ui, id, back, rail, escape, &mut chosen);
                            }
                            if chosen.is_some() {
                                ui.close();
                            }
                        });
                    };
                    if let Some(back) = back {
                        let mut returned = None;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = crate::ribbon::TOUCH_TARGET;
                            let dropdown = crate::compact_dropdown_menu(ui, navigation_id.as_str(), &name, &mut menu);
                            publish(&navigation_id, &dropdown);
                            let room = ui.available_size_before_wrap().x.max(0.0);
                            ui.allocate_ui_with_layout(vec2(room, crate::ribbon::TOUCH_TARGET), egui::Layout::top_down(egui::Align::Min), |ui| {
                                navigation(ui, id, Some(back), Vec::new(), escape, &mut returned);
                            });
                        });
                        if returned.is_some() {
                            chosen = returned;
                        }
                    } else {
                        let dropdown = crate::dropdown_menu(ui, navigation_id.as_str(), &name, menu);
                        publish(&navigation_id, &dropdown);
                    }
                });
                if let Some(body) = body.take() {
                    content(ui, id, (title.as_ref(), hint.as_ref(), error.as_deref()), body, true, &mut chosen);
                }
            } else {
                let rail_rect = egui::Rect::from_min_size(full.min, vec2(t.file_nav_width, full.height()));
                FileView::rail(ui, rail_rect, |ui| {
                    egui::ScrollArea::vertical().id_salt(navigation_id.as_str()).auto_shrink([false, false]).show(ui, |ui| {
                        if let Some((back, rail)) = rail.take() {
                            navigation(ui, id, back, rail, escape, &mut chosen);
                        }
                    });
                });
                let body_rect = egui::Rect::from_min_max(egui::pos2(rail_rect.right(), full.top()), full.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                    if let Some(body) = body.take() {
                        content(ui, id, (title.as_ref(), hint.as_ref(), error.as_deref()), body, false, &mut chosen);
                    }
                });
            }
        });
    });
    // The narrow layout draws the rail only while its menu is open.
    if escape
        && chosen.is_none()
        && let Some((Some(back), _)) = rail.take()
    {
        chosen = Some(back.chosen);
    }
    chosen
}

fn navigation<A>(ui: &mut egui::Ui, id: &str, back: Option<Back<'_, A>>, rail: Vec<RailItem<'_, A>>, escape: bool, chosen: &mut Option<A>) {
    if let Some(back) = back {
        let back_id = format!("{id}:back");
        let response = FileView::back_to(ui, &back_id, &back.template, &back.document, &back.shortcut);
        publish(&back_id, &response);
        if response.clicked() || escape {
            *chosen = Some(back.chosen);
        }
    }
    for item in rail {
        match item {
            RailItem::Separator => FileView::separator(ui),
            RailItem::Entry(entry) => {
                let response = FileView::nav_row(ui, &entry.id, &entry.label, &entry.shortcut, entry.selected, entry.enabled);
                publish(&entry.id, &response);
                if response.clicked() {
                    *chosen = Some(entry.chosen);
                }
            }
        }
    }
}

fn publish(id: &str, response: &egui::Response) {
    solidcraft_ui_registry::publish_handle(id, response.rect.center());
    solidcraft_ui_registry::publish_rect(id, response.rect);
}

fn content<A>(ui: &mut egui::Ui, id: &str, heading: (&str, &str, Option<&str>), body: Body<'_, A>, narrow: bool, chosen: &mut Option<A>) {
    let t = Tokens::get();
    let (title, hint, error) = heading;
    let mut body = Some(body);
    FileView::content(ui, narrow, |ui| {
        egui::ScrollArea::vertical().id_salt(format!("{id}_content")).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !crate::ribbon::TOUCH || !matches!(body.as_ref(), Some(Body::Start(_))) {
                FileView::title(ui, title);
                ui.add_space(t.space_6);
                FileView::subtitle(ui, hint);
                ui.add_space(t.file_section_gap);
            }
            if let Some(message) = error {
                crate::text(ui, message, crate::Text::Error(&format!("{id}_status")));
            }
            match body.take() {
                Some(Body::Start(start)) => start_content(ui, id, *start, narrow, chosen),
                Some(Body::Tiles(tiles)) => tile_grid(ui, tiles, chosen),
                Some(Body::Reviews(reviews)) => review_list(ui, id, reviews, chosen),
                None => {}
            }
        });
    });
}

fn tile_grid<A>(ui: &mut egui::Ui, tiles: Tiles<'_, A>, chosen: &mut Option<A>) {
    let Tiles { grid, tiles } = tiles;
    let mut tiles: Vec<Option<Tile<'_, A>>> = tiles.into_iter().map(Some).collect();
    // Fit New, Open and Import in one row on portrait tablets. On a phone
    // keep them stacked so the hints can still use their two full lines.
    let min_width = if crate::ribbon::TOUCH && tiles.len() == 3 && ui.available_width() >= 700.0 {
        FileView::tile_min_width().min(224.0)
    } else {
        FileView::tile_min_width()
    };
    FileView::grid(ui, grid, min_width, tiles.len(), |ui, index, width| {
        let Some(tile) = tiles.get_mut(index).and_then(Option::take) else { return };
        let response = FileView::action_tile(ui, &tile.id, width, tile.icon, &tile.title, &tile.hint, tile.primary);
        publish(&tile.id, &response);
        if response.clicked() {
            *chosen = Some(tile.chosen);
        }
    });
}

/// Returns the toggle state and a separate press on the saved-files shortcut.
fn home_heading(ui: &mut egui::Ui, title: &str, id: &str, toggle: Option<(&str, &str)>, saved: Option<&str>) -> (bool, bool) {
    let key = ui.make_persistent_id(id);
    let mut active = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let side = crate::ribbon::TOUCH_TARGET;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), egui::Sense::hover());
    let t = Tokens::get();
    let font = crate::type_face::semibold(t.font_button);
    let measure = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), t.form_ink).size().x;
    let saved_width = saved.map_or(0.0, |label| measure(label) + side);
    let title_min = measure(title).max(76.0);
    let mut heading = rect;
    if let Some((off, on)) = toggle {
        let label = tr_by_id(if active { on } else { off });
        let width = measure(tr_by_id(on)).max(measure(tr_by_id(off))) + side;
        let compact = width > rect.width() * 0.48 || (saved.is_some() && width + saved_width + 112.0 > rect.width());
        let width = if compact { side.min(rect.width()) } else { width };
        let button = egui::Rect::from_min_size(egui::pos2(rect.right() - width, rect.top()), vec2(width, side));
        let glyph = if id == "home:more" {
            "chevron"
        } else if active {
            "grid"
        } else {
            "list"
        };
        if heading_action(ui, button, id, glyph, label, compact, id == "home:more" && active) {
            active = !active;
            ui.data_mut(|d| d.insert_temp(key, active));
        }
        heading.max.x = (button.left() - t.space_8).max(rect.left());
    }
    let mut picked = false;
    if let Some(label) = saved {
        // Keep the folder's name readable even on split screens. Move it to a new row
        // before reducing the title or taking space away from the list/grid switch.
        let button = if saved_width + t.space_8 + title_min <= heading.width() {
            let row = egui::Rect::from_min_size(egui::pos2(heading.right() - saved_width, rect.top()), vec2(saved_width, side));
            heading.max.x = row.left() - t.space_8;
            row
        } else {
            ui.add_space(t.space_6);
            ui.allocate_exact_size(vec2(rect.width(), side), egui::Sense::hover()).0
        };
        picked = heading_action(ui, button, "home:files", "folder", label, false, false);
    }
    let large = crate::type_face::semibold(t.font_start_title);
    let heading_font = if id == "home:more" && ui.painter().layout_no_wrap(title.to_owned(), large.clone(), t.form_ink).size().x <= heading.width() {
        large
    } else if heading.width() < 132.0 {
        crate::type_face::semibold(t.font_heading)
    } else {
        crate::type_face::semibold(t.font_intro)
    };
    crate::paint_text(ui, heading, title, heading_font, t.form_ink, false);
    (active, picked)
}

fn heading_action(ui: &mut egui::Ui, button: egui::Rect, id: &str, glyph: &str, label: &str, icon_only: bool, flipped: bool) -> bool {
    let t = Tokens::get();
    let response = ui.interact(button, ui.make_persistent_id(id), egui::Sense::click());
    let fill = if response.hovered() { t.hover } else { t.file_surface };
    ui.painter().rect(button, t.radius_md, fill, t.tertiary_border(t.file_border), egui::StrokeKind::Inside);
    let icon_at = if icon_only { button.center() } else { button.left_center() + vec2(18.0, 0.0) };
    let icon = egui::Rect::from_center_size(icon_at, vec2(16.0, 16.0));
    if flipped {
        crate::icons::paint_ink_flipped(ui.painter(), icon, glyph, t.form_ink);
    } else {
        crate::icons::paint_ink(ui.painter(), icon, glyph, t.form_ink);
    }
    if !icon_only {
        let mut caption = button.shrink2(vec2(t.space_8, 0.0));
        caption.min.x = icon.right() + t.space_6;
        crate::paint_text(ui, caption, label, crate::type_face::semibold(t.font_button), t.form_ink, false);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(button, t.radius_md, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    publish(id, &response);
    response.clicked()
}

fn recent_matches(title: &str, path: &str, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let text = format!("{title} {path}").to_lowercase();
    query.split_whitespace().all(|word| text.contains(&word.to_lowercase()))
}

#[test]
fn recent_filter_preserves_original_file_indices() {
    let rows = [("Watch.sc", "/designs"), ("Ring.sc", "/archive"), ("WATCH.step", "/archive"), ("שעון.sc", "/designs")];
    let matches = |q: &str| rows.iter().enumerate().filter_map(|(i, (title, path))| recent_matches(title, path, q).then_some(i)).collect::<Vec<_>>();
    assert_eq!(matches("  "), vec![0, 1, 2, 3]);
    assert_eq!(matches("watch"), vec![0, 2]);
    assert_eq!(matches("archive   Watch"), vec![2]);
    assert_eq!(matches("שעון"), vec![3]);
    assert!(matches("plate").is_empty());
}

fn recent_item<A>(ui: &mut egui::Ui, id: &str, index: usize, row: Recent<'_, A>, width: Option<f32>, chosen: &mut Option<A>) {
    let row_id = format!("{id}:recent:{index}");
    let data = crate::RecentRow {
        title: &row.title,
        path: &row.path,
        when: &row.when,
        workspace: if width.is_some() && row.show_path_on_card { &row.path } else { &row.kind },
        thumbnail: row.thumbnail,
        thumbnail_failed: row.thumbnail_failed,
        security: row.security.as_deref(),
    };
    let more = crate::ribbon::TOUCH && !row.menu.is_empty();
    let response = match width {
        Some(width) => FileView::recent_card(ui, &row_id, width, data, more),
        None => FileView::recent_row_with_actions(ui, &row_id, data, more),
    };
    publish(&row_id, &response);
    let button = more.then(|| {
        let rect = FileView::recent_actions_rect(response.rect, width.is_some());
        let name = format!("{row_id}:more");
        let label = format!("{} · {}", tr_by_id("ui.app_bar_more"), row.title);
        // The row already owns its height. A scope here would move the
        // list cursor back up to the button and overlap the following row.
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(&name).max_rect(rect));
        let button = crate::icon_button_at(&mut child, rect, "dots", &label);
        publish(&name, &button);
        button
    });
    let open = button.as_ref().filter(|button| button.clicked() || crate::Menu::response_is_open(button));
    if open.is_some() || crate::Menu::context_active(&response) {
        let entries = row.menu.iter().map(|(item, _)| item.clone()).collect::<Vec<_>>();
        let picked = match open {
            Some(button) => crate::Menu::button_items(button, &entries),
            None => crate::Menu::context_items(&response, &entries),
        };
        if let Some(picked) = picked
            && let Some((_, action)) = row.menu.into_iter().find(|(item, _)| item.id == picked.id)
        {
            *chosen = Some(action);
        }
    } else if response.clicked() {
        *chosen = Some(row.chosen);
    }
}

fn start_content<A>(ui: &mut egui::Ui, id: &str, start: Start<'_, A>, narrow: bool, chosen: &mut Option<A>) {
    let t = Tokens::get();
    let Start { banner, actions_title, actions, recent_title, saved_files, recent_empty, recent, samples_title, samples } = start;
    if let Some(banner) = banner {
        let banner_id = format!("{id}:recovery");
        let message = RecoveryMessage {
            title: &banner.title,
            before_filename: &banner.before_filename,
            filename: &banner.filename,
            after_filename: &banner.after_filename,
        };
        let (recover_label, recover_chosen) = banner.recover;
        let (discard_label, discard_chosen) = banner.discard.map_or((None, None), |(label, chosen)| (Some(label), Some(chosen)));
        let (close_label, close_chosen) = banner.close.map_or((None, None), |(label, chosen)| (Some(label), Some(chosen)));
        let (recover, discard, close) = match close_label.as_deref() {
            Some(close) => FileView::recovery_banner_closable(ui, &banner_id, message, &recover_label, discard_label.as_deref(), close),
            None => {
                let (recover, discard) = FileView::recovery_banner(ui, &banner_id, message, &recover_label, discard_label.as_deref());
                (recover, discard, None)
            }
        };
        publish(&format!("{banner_id}:recover"), &recover);
        if recover.clicked() {
            *chosen = Some(recover_chosen);
        }
        if let (Some(discard), Some(discard_chosen)) = (discard, discard_chosen) {
            publish(&format!("{banner_id}:discard"), &discard);
            if discard.clicked() {
                *chosen = Some(discard_chosen);
            }
        }
        if let (Some(close), Some(close_chosen)) = (close, close_chosen) {
            publish(&format!("{banner_id}:close"), &close);
            if close.clicked() {
                *chosen = Some(close_chosen);
            }
        }
        ui.add_space(t.file_section_gap);
    }
    if crate::ribbon::TOUCH {
        let mut actions = actions;
        let expanded = actions.tiles.len() > 3 && home_heading(ui, &actions_title, "home:more", Some(("ui.app_bar_more", "ui.collapse")), None).0;
        if actions.tiles.len() <= 3 {
            FileView::title(ui, &actions_title);
        }
        ui.add_space(t.space_10);
        if !expanded {
            actions.tiles.truncate(3);
        }
        tile_grid(ui, actions, chosen);
    } else {
        FileView::section(ui, &actions_title, t.space_12, |ui| tile_grid(ui, actions, chosen));
    }
    ui.add_space(t.file_section_gap);
    let saved_files = saved_files.filter(|_| narrow && crate::ribbon::TOUCH);
    if crate::ribbon::TOUCH && (!recent.is_empty() || saved_files.is_some()) {
        let toggle = (!recent.is_empty()).then_some(("render.library_list", "render.library_grid"));
        let (list, picked) = home_heading(ui, &recent_title, "home:layout", toggle, saved_files.as_ref().map(|(label, _)| label.as_ref()));
        if picked && let Some((_, action)) = saved_files {
            *chosen = Some(action);
        }
        ui.add_space(t.space_10);
        let empty = recent.is_empty();
        let query_id = ui.make_persistent_id("home_filter");
        let mut query = ui.data(|d| d.get_temp::<String>(query_id)).unwrap_or_default();
        if !empty && (recent.len() >= 4 || !query.is_empty()) {
            ui.horizontal(|ui| {
                let clear = !query.is_empty();
                let side = crate::ribbon::TOUCH_TARGET;
                let width = (ui.available_width() - if clear { side + ui.spacing().item_spacing.x } else { 0.0 }).max(0.0);
                ui.allocate_ui(vec2(width, side), |ui| {
                    let field = crate::search_field_with_height(ui, query_id.with("field"), &mut query, tr_by_id("parts_library.search"), side);
                    publish("home:filter", &field);
                });
                if clear {
                    let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
                    let button = crate::icon_button_at(ui, rect, "close", tr_by_id("ui.clear"));
                    publish("home:clear", &button);
                    if button.clicked() {
                        query.clear();
                        ui.ctx().request_repaint();
                    }
                }
            });
            ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
            ui.add_space(t.space_10);
        }
        let visible: Vec<_> = recent.into_iter().enumerate().filter(|(_, row)| recent_matches(&row.title, &row.path, &query)).collect();
        if empty {
            FileView::detail(ui, &recent_empty);
        } else if visible.is_empty() {
            FileView::detail(ui, tr_by_id("ui.browser_search_none"));
        } else if list {
            FileView::recent_list(ui, |ui| {
                for (index, row) in visible {
                    recent_item(ui, id, index, row, None, chosen);
                }
            });
        } else {
            let mut items: Vec<_> = visible.into_iter().map(Some).collect();
            FileView::grid(ui, "recent_gallery", FileView::tile_min_width(), items.len(), |ui, i, width| {
                if let Some((index, row)) = items.get_mut(i).and_then(Option::take) {
                    recent_item(ui, id, index, row, Some(width), chosen);
                }
            });
        }
    } else {
        FileView::section(ui, &recent_title, t.space_10, |ui| {
            if recent.is_empty() {
                FileView::detail(ui, &recent_empty);
                return;
            }
            FileView::recent_list(ui, |ui| {
                for (index, row) in recent.into_iter().enumerate() {
                    recent_item(ui, id, index, row, None, chosen);
                }
            });
        });
    }
    ui.add_space(t.file_section_gap);
    FileView::section(ui, &samples_title, t.space_10, |ui| {
        let (shown, picks): (Vec<_>, Vec<_>) =
            samples.into_iter().map(|sample| ((sample.title, sample.description, sample.icon, sample.thumbnail), sample.chosen)).unzip();
        let cards: Vec<_> = shown
            .iter()
            .map(|(title, description, icon, thumbnail)| crate::SampleCard { title, description, icon: *icon, thumbnail: *thumbnail })
            .collect();
        let sample_id = format!("{id}:sample");
        let responses = FileView::sample_grid(ui, &sample_id, &cards);
        for ((index, response), pick) in responses.into_iter().enumerate().zip(picks) {
            publish(&format!("{sample_id}:{index}"), &response);
            if response.clicked() {
                *chosen = Some(pick);
            }
        }
    });
}

fn review_list<A>(ui: &mut egui::Ui, id: &str, reviews: Reviews<'_, A>, chosen: &mut Option<A>) {
    if reviews.items.is_empty() {
        crate::text(ui, &reviews.empty, crate::Text::Inline);
    }
    for (index, review) in reviews.items.into_iter().enumerate() {
        let review_id = format!("{id}:recovery:{index}");
        let (recover_label, recover_chosen) = review.recover;
        let (discard_label, discard_chosen) = review.discard;
        let (recover, discard) = FileView::recovery_review(ui, &review_id, &review.title, &review.detail, &recover_label, &discard_label);
        publish(&format!("{review_id}:recover"), &recover);
        if recover.clicked() {
            *chosen = Some(recover_chosen);
        }
        if let Some(discard) = discard {
            publish(&format!("{review_id}:discard"), &discard);
            if discard.clicked() {
                *chosen = Some(discard_chosen);
            }
        }
        ui.add_space(Tokens::get().space_12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Picked {
        Back,
        Rail(&'static str),
        Tile(&'static str),
        Recent(usize),
        Forget(usize),
        ShowInFolder(usize),
        Sample(usize),
    }

    /// The texture the second tile's icon is drawn from.
    const HOST_ICON: egui::TextureId = egui::TextureId::User(7);

    /// A start page of plain data: no app, no design, no engine.
    fn page(recent: usize, back: bool) -> Page<'static, Picked> {
        let tile = |id: &'static str, icon, primary| Tile {
            id: id.into(),
            icon,
            title: id.into(),
            hint: "a hint".into(),
            primary,
            chosen: Picked::Tile(id),
        };
        let entry = |id: &'static str, selected, enabled| RailEntry {
            id: id.into(),
            label: id.into(),
            shortcut: "".into(),
            selected,
            enabled,
            chosen: Picked::Rail(id),
        };
        Page {
            id: "start",
            name: "Start page".into(),
            interactive: true,
            back: back.then(|| Back {
                template: "Back to {name}".into(),
                document: "Plate".into(),
                shortcut: "Esc".into(),
                chosen: Picked::Back,
                escape: true,
            }),
            rail: vec![
                RailItem::Entry(entry("start:home", true, true)),
                RailItem::Entry(entry("start:save", false, false)),
                RailItem::Separator,
                RailItem::Entry(entry("start:about", false, true)),
            ],
            title: "Start".into(),
            hint: "Pick something".into(),
            error: None,
            body: Body::Start(Box::new(Start {
                banner: None,
                actions_title: "New".into(),
                actions: Tiles {
                    grid: "start_new",
                    tiles: vec![tile("start:first", Icon::Kit("new"), true), tile("start:second", Icon::Texture(HOST_ICON), false)],
                },
                recent_title: "Recent".into(),
                saved_files: Some(("Saved files".into(), Picked::Rail("saved"))),
                recent_empty: "Nothing yet".into(),
                recent: (0..recent)
                    .map(|i| Recent {
                        title: format!("part {i}").into(),
                        path: "~/part".into(),
                        show_path_on_card: false,
                        when: "Just now".into(),
                        kind: "Surface".into(),
                        security: None,
                        thumbnail: None,
                        thumbnail_failed: false,
                        chosen: Picked::Recent(i),
                        menu: vec![
                            (crate::Item::action("forget", "Remove from list", "delete"), Picked::Forget(i)),
                            (crate::Item::action("folder", "Show in folder", "folder"), Picked::ShowInFolder(i)),
                        ],
                    })
                    .collect(),
                samples_title: "Samples".into(),
                samples: (0..3)
                    .map(|i| Sample {
                        title: format!("sample {i}").into(),
                        description: "a sample".into(),
                        icon: Icon::Kit("box"),
                        thumbnail: None,
                        chosen: Picked::Sample(i),
                    })
                    .collect(),
            })),
        }
    }

    /// The page drawn frame by frame, with what it chose so far.
    struct Drive {
        ctx: egui::Context,
        screen: egui::Rect,
        recent: usize,
        back: bool,
        chosen: Vec<Picked>,
    }

    impl Drive {
        fn new(size: egui::Vec2, recent: usize) -> Drive {
            let mut drive = Drive {
                ctx: crate::test_support::context(),
                screen: egui::Rect::from_min_size(egui::Pos2::ZERO, size),
                recent,
                back: true,
                chosen: Vec::new(),
            };
            drive.frame(Vec::new());
            drive
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            solidcraft_ui_registry::clear_handles();
            let input = egui::RawInput { screen_rect: Some(self.screen), focused: true, events, ..Default::default() };
            let (recent, back) = (self.recent, self.back);
            let chosen = &mut self.chosen;
            crate::test_support::raw_frame(&self.ctx, input, |ui| chosen.extend(show(ui, page(recent, back))))
        }

        fn at(name: &str) -> egui::Pos2 {
            solidcraft_ui_registry::handle_at(name).unwrap_or_else(|| panic!("{name} was not drawn"))
        }

        /// Press and release at what `name` published last frame.
        fn click_with(&mut self, name: &str, button: egui::PointerButton) {
            let pos = Self::at(name);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }]);
            }
        }

        fn click(&mut self, name: &str) {
            self.click_with(name, egui::PointerButton::Primary);
        }

        fn escape(&mut self) {
            let key =
                |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            self.frame(vec![key(true), key(false)]);
        }
    }

    fn click(size: egui::Vec2, name: &str, recent: usize) -> Vec<Picked> {
        let mut drive = Drive::new(size, recent);
        drive.click(name);
        drive.chosen
    }

    #[test]
    fn start_page_from_plain_data_returns_the_tile_clicked() {
        let wide = egui::vec2(1400.0, 900.0);
        assert_eq!(click(wide, "start:second", 0), [Picked::Tile("start:second")]);
        assert_eq!(click(wide, "start:first", 0), [Picked::Tile("start:first")]);
    }

    #[test]
    fn start_page_returns_the_rail_entry_recent_and_sample_clicked() {
        let wide = egui::vec2(1400.0, 900.0);
        assert_eq!(click(wide, "start:back", 2), [Picked::Back]);
        assert_eq!(click(wide, "start:about", 2), [Picked::Rail("start:about")]);
        assert_eq!(click(wide, "start:recent:1", 2), [Picked::Recent(1)]);
        assert_eq!(click(wide, "start:sample:2", 2), [Picked::Sample(2)]);
    }

    #[test]
    fn start_page_disabled_rail_entry_returns_nothing() {
        assert_eq!(click(egui::vec2(1400.0, 900.0), "start:save", 0), []);
    }

    #[test]
    fn saved_files_stays_visible_when_the_rail_folds_even_without_recents() {
        if !crate::ribbon::TOUCH {
            return;
        }
        for width in [200.0, 320.0, 390.0, 600.0] {
            for recent in [0, 1, 6] {
                let mut drive = Drive::new(vec2(width, 1024.0), recent);
                let files = solidcraft_ui_registry::rect_of("home:files").unwrap();
                assert!(files.left() >= 0.0 && files.right() <= width && files.height() >= 44.0);
                if let Some(toggle) = solidcraft_ui_registry::rect_of("home:layout") {
                    assert!(!toggle.intersects(files));
                }
                drive.click("home:files");
                assert_eq!(drive.chosen, [Picked::Rail("saved")]);
            }
        }
        let _drive = Drive::new(vec2(1280.0, 800.0), 3);
        assert!(solidcraft_ui_registry::rect_of("home:files").is_none());
    }

    #[test]
    fn touch_search_opens_the_original_index_and_clears_without_opening() {
        if !crate::ribbon::TOUCH {
            return;
        }
        let mut drive = Drive::new(vec2(390.0, 844.0), 5);
        drive.click("home:filter");
        drive.frame(vec![egui::Event::Text("part 3".into())]);
        drive.frame(Vec::new());
        assert!(solidcraft_ui_registry::rect_of("start:recent:0").is_none());
        drive.click("start:recent:3");
        assert_eq!(drive.chosen, [Picked::Recent(3)]);
        drive.chosen.clear();
        drive.click("home:clear");
        drive.frame(Vec::new());
        assert!(solidcraft_ui_registry::rect_of("start:recent:0").is_some());
        drive.click("home:filter");
        drive.frame(vec![egui::Event::Text("שעון".into())]);
        drive.frame(Vec::new());
        assert!(solidcraft_ui_registry::rect_of("start:recent:0").is_none());
        drive.click("home:clear");
        drive.frame(Vec::new());
        assert!(drive.chosen.is_empty());
        assert!(solidcraft_ui_registry::rect_of("start:recent:0").is_some());
    }

    #[test]
    fn touch_recent_actions_and_back_are_separate_from_opening_a_design() {
        if !crate::ribbon::TOUCH {
            return;
        }
        for size in [vec2(390.0, 844.0), vec2(1280.0, 800.0)] {
            let mut drive = Drive::new(size, 4);
            drive.click("start:back");
            assert_eq!(drive.chosen, [Picked::Back]);
            drive.chosen.clear();
            for list in [false, true] {
                if list {
                    drive.click("home:layout");
                    drive.frame(Vec::new());
                    let first = solidcraft_ui_registry::rect_of("start:recent:0").unwrap();
                    let second = solidcraft_ui_registry::rect_of("start:recent:1").unwrap();
                    assert!(first.bottom() <= second.top());
                }
                drive.click("start:recent:0:more");
                drive.frame(Vec::new());
                assert!(drive.chosen.is_empty(), "size {size:?}, list {list}, result {:?}", drive.chosen);
                drive.click("menu:Remove from list");
                assert_eq!(drive.chosen, [Picked::Forget(0)]);
                drive.chosen.clear();
                drive.frame(Vec::new());
                drive.click("start:recent:0");
                assert_eq!(drive.chosen, [Picked::Recent(0)]);
                drive.chosen.clear();
            }
        }
    }

    #[test]
    fn start_page_recent_context_menu_returns_the_entry_picked() {
        for (entry, picked) in [("menu:Remove from list", Picked::Forget(1)), ("menu:Show in folder", Picked::ShowInFolder(1))] {
            let mut drive = Drive::new(egui::vec2(1400.0, 900.0), 2);
            drive.click_with("start:recent:1", egui::PointerButton::Secondary);
            drive.frame(Vec::new());
            drive.click(entry);
            assert_eq!(drive.chosen, [picked], "{entry}");
        }
    }

    #[test]
    fn start_page_tile_draws_the_hosts_texture_icon() {
        let mut drive = Drive::new(egui::vec2(1400.0, 900.0), 0);
        let output = drive.frame(Vec::new());
        let tile = solidcraft_ui_registry::rect_of("start:second").unwrap();
        let mut drawn = false;
        for clipped in &output.shapes {
            crate::test_support::each_shape(&clipped.shape, &mut |shape| {
                if let egui::Shape::Mesh(mesh) = shape {
                    drawn |= mesh.texture_id == HOST_ICON && tile.contains_rect(mesh.calc_bounds());
                }
            });
        }
        assert!(drawn, "the second tile draws its icon from the host's texture");
    }

    #[test]
    fn start_page_lays_out_inside_a_narrow_window_and_keeps_its_tiles() {
        assert_eq!(click(egui::vec2(420.0, 800.0), "start:first", 0), [Picked::Tile("start:first")]);
        let page = solidcraft_ui_registry::rect_of("start:page").unwrap();
        assert!(page.contains_rect(solidcraft_ui_registry::rect_of("start:second").unwrap()));
        assert!(solidcraft_ui_registry::handle_at("start:home").is_none(), "the rail folds into the page's menu");
        assert_eq!(solidcraft_ui_registry::handle_at("start:back").is_some(), crate::ribbon::TOUCH, "touch keeps Back visible");
    }

    #[test]
    fn split_screen_keeps_navigation_and_back_separate() {
        if !crate::ribbon::TOUCH {
            return;
        }
        for width in [200.0, 224.0, 260.0, 320.0, 390.0] {
            let mut drive = Drive::new(egui::vec2(width, 800.0), 1);
            let page = solidcraft_ui_registry::rect_of("start:page").unwrap();
            let back = solidcraft_ui_registry::rect_of("start:back").unwrap();
            let menu = solidcraft_ui_registry::rect_of("start_navigation").unwrap();
            assert!(page.contains_rect(menu) && page.contains_rect(back));
            assert!(back.width() >= crate::ribbon::TOUCH_TARGET && back.left() >= menu.right());
            drive.click("start:back");
            assert_eq!(drive.chosen, [Picked::Back]);
        }
    }

    #[test]
    fn start_page_without_back_draws_no_back_row() {
        let mut drive = Drive::new(egui::vec2(1400.0, 900.0), 0);
        drive.back = false;
        drive.frame(Vec::new());
        assert!(solidcraft_ui_registry::handle_at("start:back").is_none(), "no Back row without a document");
        assert!(solidcraft_ui_registry::handle_at("start:home").is_some(), "the rest of the rail is still drawn");
        drive.escape();
        assert_eq!(drive.chosen, [], "Escape chooses nothing without a Back row");
    }

    #[test]
    fn start_page_escape_chooses_back_only_when_no_page_menu_is_open() {
        for size in [egui::vec2(1400.0, 900.0), egui::vec2(420.0, 800.0)] {
            let mut drive = Drive::new(size, 0);
            drive.escape();
            assert_eq!(drive.chosen, [Picked::Back], "{size:?}");
        }
        let mut drive = Drive::new(egui::vec2(1400.0, 900.0), 2);
        drive.click_with("start:recent:1", egui::PointerButton::Secondary);
        drive.frame(Vec::new());
        assert!(crate::Menu::any_open(&drive.ctx), "the recent row's menu is open");
        drive.escape();
        assert_eq!(drive.chosen, [], "Escape closes the menu, not the page");
    }

    #[test]
    fn start_page_escape_is_left_to_a_host_that_handles_it_itself() {
        let ctx = crate::test_support::context();
        let key = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        let mut chosen = Vec::new();
        for events in [Vec::new(), vec![key(true), key(false)]] {
            solidcraft_ui_registry::clear_handles();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
            let input = egui::RawInput { screen_rect: Some(screen), focused: true, events, ..Default::default() };
            crate::test_support::raw_frame(&ctx, input, |ui| {
                let mut page = page(0, true);
                if let Some(back) = page.back.as_mut() {
                    back.escape = false;
                }
                chosen.extend(show(ui, page));
            });
        }
        assert!(solidcraft_ui_registry::handle_at("start:back").is_some(), "the Back row is still drawn");
        assert_eq!(chosen, [], "Escape is the host's when Back's escape is off");
    }
}
