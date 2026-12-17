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
    measuring: Vec<Measurement>,
    measured: Option<(SizeKey, Option<[f64; 3]>)>,
}

struct Focus {
    shown: bool,
    body: Option<String>,
}

#[derive(PartialEq)]
struct SizeKey {
    session: u64,
    revision: u64,
    name: String,
    geometry: Option<u64>,
}

struct Measurement {
    key: SizeKey,
    reply: std::sync::mpsc::Receiver<Option<[f64; 3]>>,
}

/// A second part can start while the previous measurement finishes. Bound
/// the number of workers, even when the user taps through a large assembly.
fn dimensions(app: &mut SolveApp, ctx: &egui::Context, name: &str) -> Option<[f64; 3]> {
    use std::sync::mpsc::{TryRecvError, channel};
    let world = crate::open_meshing::session_world(&app.session);
    let body = world.body(name)?;
    let key = SizeKey { session: app.session.uid, revision: app.session.revision, name: name.to_string(), geometry: body.geometry_key() };
    let state = &mut app.import_edit;
    let mut finished = None;
    state.measuring.retain(|job| match job.reply.try_recv() {
        Err(TryRecvError::Empty) => true,
        result => {
            if job.key == key {
                finished = Some(result.ok().flatten());
            }
            false
        }
    });
    if let Some(size) = finished {
        state.measured = Some((key, size));
        return size;
    }
    if let Some((previous, value)) = &state.measured
        && *previous == key
    {
        return *value;
    }
    if state.measuring.len() >= 2 || state.measuring.iter().any(|job| job.key == key) || cfg!(target_arch = "wasm32") {
        return None;
    }
    let shape = body.body.clone();
    let (sender, reply) = channel();
    let repaint = ctx.clone();
    let started = std::thread::Builder::new().name("model-dimensions".into()).spawn(move || {
        let size = shape.exact_bounds().ok().and_then(|bounds| {
            let d = bounds.max - bounds.min;
            (d.is_finite() && d.x >= 0.0 && d.y >= 0.0 && d.z >= 0.0).then_some([d.x, d.y, d.z])
        });
        let _ = sender.send(size);
        repaint.request_repaint();
    });
    if started.is_ok() {
        state.measuring.push(Measurement { key, reply });
    } else {
        state.measured = Some((key, None));
    }
    None
}

fn size_label(size: [f64; 3], units: &str) -> String {
    use solidcraft_engine::doc::display_units::{length_number, unit_scale};
    let (factor, unit) = unit_scale(units);
    let [x, y, z] = size.map(|mm| {
        if mm > 0.0 && mm * factor < 1e-8 {
            return format!("{:.3e}", mm * factor);
        }
        let places = if mm > 0.0 && mm * factor < 0.001 { 8 } else { 3 };
        let text = length_number(mm, unit, places);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    });
    format!("X {x}   Y {y}   Z {z} {unit}")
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

/// The selection can change after a ribbon tool has opened. Validate the
/// current source picks when building a preview or accepting it as well.
pub(crate) fn validate_sources(app: &SolveApp, command: Option<&str>, picks: &[Sel]) -> Result<(), String> {
    if !app.import_edit.documents.contains_key(&app.session.uid) {
        return Ok(());
    }
    let mesh = matches!(command, Some("mesh.convert" | "mesh.reduce"));
    if !mesh
        && !matches!(
            command,
            Some(
                "solid.move"
                    | "solid.scale"
                    | "solid.shell"
                    | "solid.fillet"
                    | "solid.chamfer"
                    | "solid.press_pull"
                    | "solid.extrude"
                    | "solid.offset_face"
            )
        )
    {
        return Ok(());
    }
    if !mesh && app.session.visibility.locked_bodies.is_empty() {
        return Ok(());
    }
    for pick in picks {
        let name = match pick {
            Sel::Body { name } | Sel::Face { body: name, .. } | Sel::Edge { body: name, .. } | Sel::Vertex { body: name, .. } => name,
            _ => continue,
        };
        if (mesh && !app.body_drawn(name)) || app.session.visibility.locked_bodies.iter().any(|locked| locked == name) {
            return Err(app.tr_by_id("pocketcad.choose_body").to_string());
        }
        if mesh && !mesh::in_scope(app, name) {
            return Err(app.tr_by_id("pocketcad.choose_mesh").to_string());
        }
    }
    Ok(())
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

fn picked_body(app: &SolveApp) -> Option<&str> {
    app.session.selection.iter().rev().find_map(|pick| match pick {
        Sel::Body { name } | Sel::Face { body: name, .. } | Sel::Edge { body: name, .. } | Sel::Vertex { body: name, .. } => Some(name.as_str()),
        _ => None,
    })
}

fn target(app: &SolveApp) -> Option<(String, bool)> {
    let focus = app.import_edit.documents.get(&app.session.uid)?;
    if !ready(app) {
        return None;
    }
    let world = crate::open_meshing::session_world(&app.session);
    // The latest viewport pick wins. Use live topology on every read, never
    // guess from a file extension or keep a mesh flag across conversion.
    // A deliberate pick on a locked part must not act on the previous part.
    if let Some(body) = picked_body(app).and_then(|name| world.body(name)) {
        return visible(app, &body.name).then(|| (body.name.clone(), body.body.is_mesh()));
    }
    let selected = focus.body.as_deref().and_then(|name| world.body(name)).filter(|b| visible(app, &b.name));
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

fn bodies(app: &SolveApp, size: Option<&str>) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(label) = size {
        items.push(Item::heading(label));
    }
    for (kind, names) in [(app.tr_by_id("ui.solid"), solid::targets(app)), (app.tr_by_id("pocketcad.mesh"), mesh::targets(app))] {
        for name in names {
            items.push(Item::action(&format!("body:{name}"), &panel::body_label(kind, &name), ""));
        }
    }
    items
}

pub(crate) fn show(app: &mut SolveApp, ui: &mut egui::Ui, area: egui::Rect) -> bool {
    if !app.import_edit.documents.get(&app.session.uid).is_some_and(|focus| focus.shown) {
        return false;
    }
    let Some((body, is_mesh)) = target(app) else { return false };
    let size = dimensions(app, ui.ctx(), &body).map(|value| size_label(value, &app.session.doc.units));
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
        dimensions: size.as_deref(),
        kind: app.tr_by_id(if is_mesh { "pocketcad.mesh" } else { "ui.solid" }),
        hint: app.tr_by_id(if is_mesh { "pocketcad.mesh_hint" } else { "pocketcad.solid_hint" }),
        more: app.tr_by_id("pocketcad.more_tools"),
        export: app.tr_by_id("home.export"),
        tools: &tools,
    };
    let action = panel::show(ui, area, &model, || bodies(app, size.as_deref()));
    // Only an explicit choice changes the preferred part. A temporary
    // fallback while it is hidden must not steal focus after it reappears.
    if picked_body(app) == Some(body.as_str())
        && let Some(focus) = app.import_edit.documents.get_mut(&app.session.uid)
    {
        focus.body = Some(body.clone());
    }
    match action {
        Some(Edit::Body(name)) => {
            if let Some(name) = name.strip_prefix("body:")
                && visible(app, name)
                && crate::open_meshing::session_world(&app.session).body(name).is_some()
                && select_body(app, name)
                && let Some(focus) = app.import_edit.documents.get_mut(&app.session.uid)
            {
                focus.body = Some(name.into());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pocketcad_model_ribbon_does_not_wait_for_an_unrelated_tab() {
        let mut h = crate::scenario::Harness::new();
        h.app.run("solid.box", json!({"length": 5, "width": 6, "height": 7})).unwrap();
        let (sender, reply) = std::sync::mpsc::channel();
        let key = SizeKey { session: h.app.session.uid.wrapping_add(1), revision: 0, name: "Body1".to_owned(), geometry: None };
        h.app.import_edit.measuring.push(Measurement { key, reply });
        let current = (0..500).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            dimensions(&mut h.app, &h.ctx, "Body1")
        });
        assert_eq!(size_label(current.unwrap(), "mm"), "X 5   Y 6   Z 7 mm");
        sender.send(Some([100., 100., 100.])).unwrap();
        assert_eq!(dimensions(&mut h.app, &h.ctx, "Body1"), current);
        assert!(h.app.import_edit.measuring.is_empty());
    }

    #[test]
    fn pocketcad_model_ribbon_measures_the_current_revision_and_units() {
        let mut h = crate::scenario::Harness::new();
        h.app.run("solid.box", json!({"length": 10, "width": 20, "height": 30})).unwrap();
        let read = |h: &mut crate::scenario::Harness| {
            for _ in 0..500 {
                if let Some(value) = dimensions(&mut h.app, &h.ctx, "Body1") {
                    return value;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("missing size of Body1")
        };
        // Start the first measurement, then change the geometry before polling it.
        assert_eq!(dimensions(&mut h.app, &h.ctx, "Body1"), None);
        h.app.run("solid.scale", json!({"bodies":["Body1"],"factor":2})).unwrap();
        assert_eq!(size_label(read(&mut h), "mm"), "X 20   Y 40   Z 60 mm");
        h.app.run("edit.undo", json!({})).unwrap();
        assert_eq!(size_label(read(&mut h), "mm"), "X 10   Y 20   Z 30 mm");
        assert_eq!(size_label([25.4, 50.8, 12.7], "in"), "X 1   Y 2   Z 0.5 in");
        assert_eq!(dimensions(&mut h.app, &h.ctx, "missing"), None);
    }
}
