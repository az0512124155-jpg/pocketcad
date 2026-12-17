//! Android's contextual ribbon for a loaded model. The source file is never
//! rewritten. All geometry changes go through existing preview/OK and history.

mod mesh;
mod solid;

use crate::SolveApp;
use crate::ui_kit::{
    Item,
    import_edit::{self as panel, Edit},
};
use serde_json::json;
use solidcraft_engine::Sel;

pub(crate) const TAB: &str = "POCKETCAD_EDIT";

#[derive(Default)]
pub(crate) struct State {
    documents: std::collections::HashMap<u64, Focus>,
}

struct Focus {
    shown: bool,
    body: Option<String>,
}

/// This runs only after successful adoption. Keep the ribbon on reopened
/// designs with imported geometry, including undo and mesh conversion.
pub(crate) fn loaded(app: &mut SolveApp) {
    use solidcraft_engine::doc::FeatureKind;
    let uid = app.session.uid;
    let open: Vec<_> = crate::documents::open_sessions(app).iter().map(|s| s.uid).collect();
    app.import_edit.documents.retain(|id, _| open.contains(id));
    let Some(source) = app.session.doc.features.iter().rev().find(|f| matches!(f.kind, FeatureKind::Import { .. } | FeatureKind::MeshImport { .. }))
    else {
        app.import_edit.documents.remove(&uid);
        return;
    };
    // Prefer the just-inserted part, even if other bodies precede it.
    let world = crate::open_meshing::session_world(&app.session);
    let body = world.bodies.iter().find(|b| b.feature == source.id && visible(app, &b.name)).map(|b| b.name.clone());
    app.import_edit.documents.insert(uid, Focus { shown: true, body });
}

fn ready(app: &SolveApp) -> bool {
    app.session.active_sketch.is_none()
        && app.session.active_sheet_sketch.is_none()
        && !app.session.needs_sketch_finish_evaluation()
        && app.dialog.is_none()
        && app.tool.is_none()
        && app.applying.is_none()
        && app.editing_state.is_none()
        && app.pending_feature_edit.is_none()
        && app.start_after_roll.is_none()
        && !app.file_load.busy()
        && !app.file_picker_busy()
        && !crate::drawing_workspace::active(app)
        && !crate::workspace::sheet_scope(app)
        && !crate::render_workspace::active(app)
        && app.tree.capture_prompt.is_none()
}

fn visible(app: &SolveApp, body: &str) -> bool {
    !body.is_empty() && app.body_drawn(body) && !app.session.visibility.locked_bodies.iter().any(|name| name == body)
}

fn editable(app: &SolveApp, body: &str, mesh: bool) -> bool {
    ready(app) && visible(app, body) && crate::open_meshing::session_world(&app.session).body(body).is_some_and(|b| b.body.is_mesh() == mesh)
}

fn enabled(app: &SolveApp, id: &str) -> bool {
    solidcraft_engine::find_command(id).is_some_and(|spec| {
        let info = spec.info(&app.session);
        info.enabled && info.planned.is_none()
    })
}

fn select_body(app: &mut SolveApp, body: &str) -> bool {
    app.run("select.set", json!({"items": [{"type": "body", "name": body}]})).is_ok()
}

fn start_body(app: &mut SolveApp, body: &str, tool: &str) -> bool {
    let previous = app.session.selection.clone();
    let previous_all = app.session.selection_all_bodies;
    if !select_body(app, body) {
        return false;
    }
    app.start(tool);
    // A stale target or an unexpected dialog must not apply to every body.
    let opened = app.dialog.as_ref().is_some_and(|dialog| {
        dialog.command() == Some(tool)
            && dialog.inputs.first().is_some_and(|input| matches!(input.items.as_slice(), [Sel::Body { name }] if name == body))
    });
    if !opened && app.start_after_roll.is_none() {
        if app.dialog.is_some() {
            crate::dialogs::cancel(app);
        }
        app.restore_command_tab();
        app.session.selection = previous;
        app.session.selection_all_bodies = previous_all;
        return false;
    }
    true
}

fn target(app: &SolveApp) -> Option<(String, bool)> {
    let focus = app.import_edit.documents.get(&app.session.uid)?;
    if !ready(app) {
        return None;
    }
    let world = crate::open_meshing::session_world(&app.session);
    // The latest viewport pick wins. Use live topology on every read, never
    // guess from a file extension or keep a mesh flag across conversion.
    let picked = app.session.selection.iter().rev().find_map(|pick| match pick {
        Sel::Body { name } | Sel::Face { body: name, .. } | Sel::Edge { body: name, .. } => Some(name.as_str()),
        _ => None,
    });
    let selected = picked.into_iter().chain(focus.body.as_deref()).filter_map(|name| world.body(name)).find(|b| visible(app, &b.name));
    let body = selected.or_else(|| world.bodies.iter().find(|b| visible(app, &b.name)))?;
    Some((body.name.clone(), body.body.is_mesh()))
}

pub(crate) fn tab(app: &SolveApp) -> Option<bool> {
    let focus = app.import_edit.documents.get(&app.session.uid)?;
    target(app).map(|_| focus.shown)
}

pub(crate) fn activate(app: &mut SolveApp, shown: bool) {
    if let Some(focus) = app.import_edit.documents.get_mut(&app.session.uid) {
        focus.shown = shown;
    }
}

fn bodies(app: &SolveApp) -> Vec<Item> {
    let mut items = Vec::new();
    for (kind, names) in [(app.tr_by_id("ui.solid"), solid::targets(app)), (app.tr_by_id("pocketcad.mesh"), mesh::targets(app))] {
        for name in names {
            items.push(Item::action(&name, &panel::body_label(kind, &name), ""));
        }
    }
    items
}

pub(crate) fn show(app: &mut SolveApp, ui: &mut egui::Ui, area: egui::Rect) -> bool {
    if !app.import_edit.documents.get(&app.session.uid).is_some_and(|focus| focus.shown) {
        return false;
    }
    let Some((body, is_mesh)) = target(app) else { return false };
    let ids = if is_mesh { mesh::tools(app, &body) } else { solid::tools(app, &body) };
    let tools: Vec<_> = ids
        .into_iter()
        .filter_map(|id| {
            let spec = solidcraft_engine::find_command(id)?;
            Some((id, app.tr_command(id, spec.label).to_string()))
        })
        .collect();
    let model = panel::Model {
        name: &body,
        kind: app.tr_by_id(if is_mesh { "pocketcad.mesh" } else { "ui.solid" }),
        hint: app.tr_by_id(if is_mesh { "pocketcad.mesh_hint" } else { "pocketcad.solid_hint" }),
        more: app.tr_by_id("pocketcad.more_tools"),
        export: app.tr_by_id("home.export"),
        tools: &tools,
    };
    let action = panel::show(ui, area, &model, || bodies(app));
    if let Some(focus) = app.import_edit.documents.get_mut(&app.session.uid) {
        focus.body = Some(body.clone());
    }
    match action {
        Some(Edit::Body(name)) => {
            if visible(app, &name) && crate::open_meshing::session_world(&app.session).body(&name).is_some() {
                select_body(app, &name);
            }
        }
        Some(Edit::Tool(tool)) => {
            let started = if is_mesh { mesh::start(app, &body, &tool) } else { solid::start(app, &body, &tool) };
            if !started {
                app.set_status(app.tr_by_id("pocketcad.choose_body").to_owned(), true);
            }
        }
        Some(Edit::Export) => crate::home::show_exports(app),
        None => return true,
    }
    app.ui.ribbon_open = false;
    ui.ctx().request_repaint();
    true
}
