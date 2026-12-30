// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! What a command would do, for `--dry-run`. Made from the command line alone: ricom is not
//! asked, so whether a window or a file exists is not checked.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::action::{Action, font_path};
use crate::cli::Switch;

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Plan {
    /// Each with an `action`, a `target` and the values to set.
    #[schemars(with = "Vec<serde_json::Map<String, Value>>")]
    pub actions: Vec<Value>,
    /// Whether running it again changes nothing more.
    pub idempotent: bool,
    pub summary: String,
}

/// The names of the fields above.
pub const FIELDS: &[&str] = &["actions", "idempotent", "summary"];

/// `None` for a command that only reads.
pub fn plan(action: &Action) -> Option<Plan> {
    let switch = |what: &str, state: Switch| match state {
        Switch::On => format!("turn on {what}"),
        Switch::Off => format!("turn off {what}"),
        Switch::Toggle => format!("flip {what}"),
    };
    let set = |target: &str, state: Switch| json!({ "action": "update", "target": target, "state": state.word() });
    let with = |params: &[(String, String)]| params.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>();
    let object = |params: &[(String, String)]| params.iter().cloned().map(|(k, v)| (k, Value::String(v))).collect::<Value>();
    let mut idempotent = true;
    let (actions, what) = match action {
        Action::CompositorGet { .. }
        | Action::WindowList
        | Action::WindowGet(_)
        | Action::TransitionList
        | Action::EffectList
        | Action::Schema { .. }
        | Action::Describe => return None,
        Action::CompositorQuit => (vec![json!({ "action": "quit", "target": "compositor" })], "shut ricom down".into()),
        Action::ConfigApply => (
            vec![json!({ "action": "apply", "target": "config" })],
            "read the configuration file again, undoing changes made with ricomctl".into(),
        ),
        Action::WindowAnimate { id, effect, params } => {
            idempotent = false;
            let step = json!({ "action": "animate", "target": "window", "id": id, "effect": effect, "params": object(params) });
            (vec![step], format!("play `{effect}`{} on window {id:#x}", with(params)))
        }
        Action::TransitionUpdate { event, effect, params } => {
            let step = json!({ "action": "update", "target": "transition", "event": event, "effect": effect, "params": object(params) });
            (vec![step], format!("play `{effect}`{} on each `{event}`", with(params)))
        }
        Action::HudUpdate { visible, auto_move } => {
            idempotent = ![visible, auto_move].contains(&&Some(Switch::Toggle));
            let parts = [("hud_visible", "the HUD", visible), ("hud_auto_move", "its moving by itself", auto_move)];
            let parts: Vec<_> = parts.into_iter().filter_map(|(t, name, s)| Some((t, name, (*s)?))).collect();
            let steps = parts.iter().map(|&(target, _, state)| set(target, state)).collect();
            (steps, parts.iter().map(|&(_, name, state)| switch(name, state)).collect::<Vec<_>>().join(" and "))
        }
        Action::BypassUpdate(state) => {
            idempotent = *state != Switch::Toggle;
            (vec![set("bypass_allowed", *state)], switch("the fullscreen bypass", *state))
        }
        Action::FontUpdate { path, size } => {
            let path = font_path(path);
            let mut step = json!({ "action": "update", "target": "font", "path": path });
            let mut what = if path.is_empty() { "turn off on-screen text".into() } else { format!("use the font `{path}`") };
            if let Some(size) = size {
                step["size"] = json!(crate::record::exact(*size));
                what += &format!(" at size {size}");
            }
            (vec![step], what)
        }
        Action::NotificationCreate { text, seconds } => {
            idempotent = false;
            let mut step = json!({ "action": "create", "target": "notification", "text": text });
            if let Some(seconds) = seconds {
                step["seconds"] = json!(seconds);
            }
            (vec![step], format!("show the message `{text}`"))
        }
    };
    Some(Plan { actions, idempotent, summary: format!("would {what}") })
}
