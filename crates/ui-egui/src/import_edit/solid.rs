//! Immediate editing of an imported solid body (STEP/IGES, or a mesh already converted): the
//! existing Move, Scale, Press Pull, Shell, Fillet and Chamfer tools, started on that body only.

use crate::SolveApp;
use solidcraft_engine::Sel;

/// Whole-body tools: the body is selected before the tool starts.
const BODY_TOOLS: [&str; 2] = ["solid.move", "solid.scale"];
/// Face tools: a selected face of the body is kept, else the tool waits for one.
const FACE_TOOLS: [&str; 2] = ["solid.press_pull", "solid.shell"];
/// Edge tools: a selected edge of the body is kept, else the tool waits for one.
const EDGE_TOOLS: [&str; 2] = ["solid.fillet", "solid.chamfer"];

/// The solid (not mesh-only) bodies of the active model, by name, in model order, once each.
pub(super) fn targets(app: &SolveApp) -> Vec<String> {
    let world = crate::open_meshing::session_world(&app.session);
    let mut seen = std::collections::HashSet::new();
    let mut names = Vec::new();
    for b in world.bodies.iter().filter(|b| !b.body.is_mesh()) {
        if super::visible(app, &b.name) && seen.insert(&b.name) {
            names.push(b.name.clone());
        }
    }
    names
}

/// The tools this body can be edited with now: none for a missing, mesh-only, hidden or locked
/// body, and only commands this build has.
pub(super) fn tools(app: &SolveApp, body: &str) -> Vec<&'static str> {
    if !super::editable(app, body, false) {
        return Vec::new();
    }
    BODY_TOOLS.into_iter().chain(FACE_TOOLS).chain(EDGE_TOOLS).filter(|id| super::enabled(app, id)).collect()
}

/// Start `tool` on `body` in its usual dialog with its preview. Nothing is committed here: the
/// dialog's OK does that. False when the body or the tool cannot be used.
pub(super) fn start(app: &mut SolveApp, body: &str, tool: &str) -> bool {
    let Some(tool) = tools(app, body).into_iter().find(|t| *t == tool) else { return false };
    if BODY_TOOLS.contains(&tool) {
        return super::start_body(app, body, tool);
    }
    let faces = FACE_TOOLS.contains(&tool);
    let wanted = |s: &Sel| match s {
        Sel::Face { body: b, .. } => faces && b == body,
        Sel::Edge { body: b, .. } => !faces && b == body,
        _ => false,
    };
    let previous = app.session.selection.clone();
    let previous_all = app.session.selection_all_bodies;
    // Keep an exact matching pick. A whole-body selection or another
    // body's face could make the command act on the wrong part.
    if (previous_all || !previous.iter().all(wanted)) && app.run("select.clear", serde_json::json!({})).is_err() {
        return false;
    }
    app.start(tool);
    // Press Pull dispatches to Extrude, Offset Face or the existing blend.
    if app.dialog.is_some() || app.pending_feature_edit.is_some() || app.start_after_roll.is_some() {
        return true;
    }
    app.restore_command_tab();
    app.session.selection = previous;
    app.session.selection_all_bodies = previous_all;
    false
}
