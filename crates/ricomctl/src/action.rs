// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! What a command line asks for, whichever words it used.

use crate::cli::{
    BypassVerb, CompositorVerb, ConfigVerb, EffectVerb, FontVerb, FpsVerb, HudVerb, Noun, NotificationVerb, Switch,
    TransitionVerb, WindowVerb,
};
use crate::error::Error;
use crate::text::quote;

/// The path to send: ricom may run in another directory. An empty one turns text off.
pub fn font_path(path: &str) -> String {
    std::path::absolute(path).map_or_else(|_| path.to_string(), |p| p.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// `toast` is for the old `version`, whose purpose is to show it on the screen.
    CompositorGet { toast: bool },
    CompositorQuit,
    ConfigApply,
    WindowList,
    WindowGet(proto::WinId),
    WindowAnimate { id: proto::WinId, effect: String, params: Vec<(String, String)> },
    TransitionList,
    TransitionUpdate { event: String, effect: String, params: Vec<(String, String)> },
    HudUpdate { visible: Option<Switch>, auto_move: Option<Switch> },
    BypassUpdate(Switch),
    FontUpdate { path: String, size: Option<f32> },
    NotificationCreate { text: String, seconds: Option<f64> },
    EffectList,
    Schema { noun: Option<String>, verb: Option<String> },
    Describe,
}

/// Refuse a parameter given twice: ricom takes the first for one command, the last for another.
fn once(params: Vec<(String, String)>) -> Result<Vec<(String, String)>, Error> {
    match params.iter().enumerate().find(|(i, (key, _))| params[..*i].iter().any(|(k, _)| k == key)) {
        Some((_, (key, _))) => Err(Error::usage(format!("parameter `{key}` is given twice"), "ricomctl effect list")),
        None => Ok(params),
    }
}

impl TryFrom<Noun> for Action {
    type Error = Error;

    fn try_from(noun: Noun) -> Result<Self, Error> {
        Ok(match noun {
            Noun::Compositor(CompositorVerb::Get) | Noun::Ping => Action::CompositorGet { toast: false },
            Noun::Version => Action::CompositorGet { toast: true },
            Noun::Compositor(CompositorVerb::Quit) | Noun::Quit => Action::CompositorQuit,
            Noun::Config(ConfigVerb::Apply) | Noun::Reload => Action::ConfigApply,
            Noun::Window(WindowVerb::List) | Noun::List => Action::WindowList,
            Noun::Window(WindowVerb::Get(w)) | Noun::Inspect(w) => Action::WindowGet(w.id),
            Noun::Window(WindowVerb::Animate(a)) | Noun::Animate(a) => {
                Action::WindowAnimate { id: a.id, effect: a.effect, params: once(a.params)? }
            }
            Noun::Transition(TransitionVerb::List) | Noun::Get => Action::TransitionList,
            Noun::Transition(TransitionVerb::Update(t)) | Noun::Set(t) => {
                Action::TransitionUpdate { event: t.event, effect: t.effect, params: once(t.params)? }
            }
            Noun::Hud(HudVerb::Update(h)) => Action::HudUpdate { visible: h.visible, auto_move: h.auto_move },
            Noun::Fps(FpsVerb::Toggle) => Action::HudUpdate { visible: Some(Switch::Toggle), auto_move: None },
            Noun::Fps(FpsVerb::Auto { state }) => {
                Action::HudUpdate { visible: None, auto_move: Some(state.unwrap_or(Switch::Toggle)) }
            }
            Noun::Bypass(BypassVerb::Update { state }) | Noun::Unredir { state } => Action::BypassUpdate(state),
            Noun::Font { verb: Some(FontVerb::Update { path, size }), .. } => Action::FontUpdate { path, size },
            Noun::Font { verb: None, old } => match old.path {
                Some(path) => Action::FontUpdate { path, size: old.size },
                None => return Err(Error::missing("a font file is required", "ricomctl font update <PATH>")),
            },
            Noun::Notification(NotificationVerb::Create { text, seconds }) | Noun::Notify { text, seconds } => {
                Action::NotificationCreate { text, seconds }
            }
            Noun::Effect(EffectVerb::List) | Noun::Effects => Action::EffectList,
            Noun::Schema { noun, verb } => Action::Schema { noun, verb },
            Noun::Describe => Action::Describe,
        })
    }
}

impl Action {
    /// The words that name the command, as in `spec`.
    pub fn path(&self) -> &'static str {
        match self {
            Action::CompositorGet { .. } => "compositor get",
            Action::CompositorQuit => "compositor quit",
            Action::ConfigApply => "config apply",
            Action::WindowList => "window list",
            Action::WindowGet(_) => "window get",
            Action::WindowAnimate { .. } => "window animate",
            Action::TransitionList => "transition list",
            Action::TransitionUpdate { .. } => "transition update",
            Action::HudUpdate { .. } => "hud update",
            Action::BypassUpdate(_) => "bypass update",
            Action::FontUpdate { .. } => "font update",
            Action::NotificationCreate { .. } => "notification create",
            Action::EffectList => "effect list",
            Action::Schema { .. } => "schema",
            Action::Describe => "describe",
        }
    }

    /// The command in its current words, ready to run again.
    pub fn command(&self) -> String {
        let mut words = vec!["ricomctl".to_string(), self.path().to_string()];
        let mut push = |s: &str| words.push(quote(s));
        match self {
            Action::WindowGet(id) => push(&format!("{id:#x}")),
            Action::WindowAnimate { id, effect, params } => {
                push(&format!("{id:#x}"));
                push(effect);
                params.iter().for_each(|(k, v)| push(&format!("{k}={v}")));
            }
            Action::TransitionUpdate { event, effect, params } => {
                push(event);
                push(effect);
                params.iter().for_each(|(k, v)| push(&format!("{k}={v}")));
            }
            Action::HudUpdate { visible, auto_move } => {
                for (flag, state) in [("--visible", visible), ("--auto-move", auto_move)] {
                    if let Some(state) = state {
                        push(flag);
                        push(state.word());
                    }
                }
            }
            Action::Schema { noun, verb } => [noun, verb].into_iter().flatten().for_each(|w| push(w)),
            Action::BypassUpdate(state) => push(state.word()),
            Action::FontUpdate { path, size } => {
                push(path);
                if let Some(size) = size {
                    push("--size");
                    push(&size.to_string());
                }
            }
            Action::NotificationCreate { text, seconds } => {
                push(text);
                if let Some(seconds) = seconds {
                    push("--seconds");
                    push(&seconds.to_string());
                }
            }
            _ => {}
        }
        words.join(" ")
    }
}
