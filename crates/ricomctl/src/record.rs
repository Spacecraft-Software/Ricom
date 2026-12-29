// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! What each command answers with. The field names are the interface that scripts use.

use proto::{AnimInfo, Status, WinInfo};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::action::Action;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window {
    pub id: proto::WinId,
    pub title: String,
    pub class: String,
    pub instance: String,
    pub window_type: String,
    pub mapped: bool,
    pub closing: bool,
    pub opacity: f64,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Only for one window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transitions: Option<Vec<WindowTransition>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowTransition {
    pub event: &'static str,
    pub effect: String,
    /// Whether a `[[rule]]` chose it for this window, rather than `[anim]`.
    pub from_rule: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Compositor {
    pub version: String,
    pub build: String,
    pub protocol: u32,
    pub hud_visible: bool,
    pub hud_auto_move: bool,
    /// Whether a lone fullscreen window may bypass the compositor.
    pub bypass_allowed: bool,
    /// Whether one does now.
    pub bypassed: bool,
    pub font_path: String,
    pub font_size: f64,
    pub font_loaded: bool,
    pub notifications_enabled: bool,
    pub notification_visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transition {
    pub event: String,
    pub effect: String,
    pub params: Map<String, Value>,
    pub default_effect: String,
    pub default_params: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Effect {
    pub effect: &'static str,
    pub description: &'static str,
    pub params: Vec<Param>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    pub name: &'static str,
    pub description: &'static str,
}

impl From<WinInfo> for Window {
    fn from(w: WinInfo) -> Self {
        let transitions = w.anim.map(|a| {
            let rows = [
                ("open", a.open),
                ("close", a.close),
                ("show", a.show),
                ("hide", a.hide),
                ("move", a.r#move),
                ("focus", a.focus),
            ];
            let from_rule = |event: &str| a.overridden.iter().any(|o| o == event);
            rows.map(|(event, effect)| WindowTransition { event, effect, from_rule: from_rule(event) }).into()
        });
        Window {
            id: w.id,
            title: w.title,
            class: w.class,
            instance: w.instance,
            window_type: w.window_type,
            mapped: w.mapped,
            closing: w.closing,
            opacity: w.opacity,
            x: w.x,
            y: w.y,
            width: w.width,
            height: w.height,
            transitions,
        }
    }
}

impl From<Status> for Compositor {
    fn from(s: Status) -> Self {
        Compositor {
            version: s.version,
            build: s.build,
            protocol: s.protocol,
            hud_visible: s.fps_visible,
            hud_auto_move: s.fps_auto_move,
            bypass_allowed: s.unredir,
            bypassed: !s.compositing,
            font_path: s.font_path,
            font_size: exact(s.font_size),
            font_loaded: s.font_loaded,
            notifications_enabled: s.osd_enabled,
            notification_visible: s.osd_visible,
        }
    }
}

impl From<AnimInfo> for Transition {
    fn from(a: AnimInfo) -> Self {
        Transition {
            event: a.event,
            effect: a.effect,
            params: params(a.params),
            default_effect: a.default_effect,
            default_params: params(a.default_params),
        }
    }
}

/// `n` by way of its text, so that 1.2 stays 1.2 instead of 1.2000000476837158.
pub fn exact(n: f32) -> f64 {
    n.to_string().parse().unwrap_or_else(|_| n.into())
}

/// ricom sends every value as text; numbers become numbers again.
fn params(pairs: Vec<(String, String)>) -> Map<String, Value> {
    let typed = |v: String| match v.parse::<f64>().ok().and_then(serde_json::Number::from_f64) {
        Some(_) => serde_json::from_str(&v).unwrap_or(Value::String(v)),
        None => Value::String(v),
    };
    pairs.into_iter().map(|(k, v)| (k, typed(v))).collect()
}

pub fn effects() -> Vec<Effect> {
    let describe = |fx| proto::effect_schematic(fx).map_or("snap every transform back to rest", |(gloss, _)| gloss);
    let params = |fx| {
        let known = proto::effect_params(fx).unwrap_or_default();
        known.iter().map(|&(name, description)| Param { name, description }).collect()
    };
    proto::EFFECTS.iter().map(|&fx| Effect { effect: fx, description: describe(fx), params: params(fx) }).collect()
}

/// The fields of `action`'s records, in order. Known in advance, so that a wrong `--fields`
/// is refused before anything changes.
pub fn fields(action: &Action) -> &'static [&'static str] {
    const WINDOW: &[&str] = &[
        "id", "title", "class", "instance", "window_type", "mapped", "closing", "opacity", "x", "y", "width",
        "height", "transitions",
    ];
    match action {
        Action::CompositorGet { .. } => &[
            "version", "build", "protocol", "hud_visible", "hud_auto_move", "bypass_allowed", "bypassed", "font_path",
            "font_size", "font_loaded", "notifications_enabled", "notification_visible",
        ],
        Action::CompositorQuit => &["was_running"],
        Action::ConfigApply => &["applied"],
        Action::WindowList => WINDOW.split_last().expect("not empty").1,
        Action::WindowGet(_) => WINDOW,
        Action::WindowAnimate { .. } => &["id", "effect"],
        Action::TransitionList | Action::TransitionUpdate { .. } => {
            &["event", "effect", "params", "default_effect", "default_params"]
        }
        Action::HudUpdate { .. } => &["hud_visible", "hud_auto_move"],
        Action::BypassUpdate(_) => &["bypass_allowed", "bypassed"],
        Action::FontUpdate { .. } => &["font_path", "font_size", "font_loaded"],
        Action::NotificationCreate { .. } => &["text"],
        Action::EffectList => &["effect", "description", "params"],
    }
}
