//! Immediate-edit tools for imported mesh bodies (STL, OBJ, 3MF).

use std::collections::HashSet;

use crate::SolveApp;

const TOOLS: [&str; 4] = ["solid.move", "solid.scale", "mesh.convert", "mesh.reduce"];

/// Live, shown, unlocked mesh bodies in model order, each name once.
pub(super) fn targets(app: &SolveApp) -> Vec<String> {
    let world = crate::open_meshing::session_world(&app.session);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for body in &world.bodies {
        if body.body.is_mesh() && super::visible(app, &body.name) && seen.insert(body.name.clone()) {
            out.push(body.name.clone());
        }
    }
    out
}

/// The component owning the model body, resolving a placed copy to its own body.
fn body_owner(app: &SolveApp, body: &str) -> Option<u64> {
    let world = crate::open_meshing::session_world(&app.session);
    let placed = world.body(body)?;
    if !placed.body.is_mesh() {
        return None;
    }
    let model = app.session.model.state();
    let source = placed.source_name.as_deref().and_then(|name| model.body(name)).unwrap_or(placed);
    Some(app.session.doc.model_body_component(source))
}

pub(super) fn in_scope(app: &SolveApp, body: &str) -> bool {
    body_owner(app, body).is_some_and(|owner| app.session.doc.component_within(owner, app.session.active_component))
}

/// Existing tools that can act on this live mesh body now.
pub(super) fn tools(app: &SolveApp, body: &str) -> Vec<&'static str> {
    if !super::editable(app, body, true) {
        return Vec::new();
    }
    let in_component = in_scope(app, body);
    let mut out = Vec::new();
    for id in TOOLS {
        if matches!(id, "mesh.convert" | "mesh.reduce") && !in_component {
            continue;
        }
        if super::enabled(app, id) {
            out.push(id);
        }
    }
    out
}

/// Seed the body selection and open its existing dialog; never apply it.
pub(super) fn start(app: &mut SolveApp, body: &str, tool: &str) -> bool {
    if !tools(app, body).into_iter().any(|id| id == tool) {
        return false;
    }
    super::start_body(app, body, tool)
}
