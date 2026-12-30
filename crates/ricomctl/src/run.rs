// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Carrying out a command.

use proto::{Command, Reply};
use serde_json::{Value, json};

use crate::action::{Action, font_path};
use crate::cli::{Format, Switch};
use crate::client::{Client, status, unexpected};
use crate::error::{Code, Error};
use crate::plan::Plan;
use crate::record::{
    Animated, Applied, BypassState, Compositor, Effect, FontState, HudState, Quit, Shown, Transition, Window, effects,
};
use crate::schema::{Detected, describe, schema};

/// The result of a command.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Compositor(Box<Compositor>),
    Windows(Vec<Window>),
    Window(Box<Window>),
    Transitions(Vec<Transition>),
    Effects(Vec<Effect>),
    /// What a command would do.
    Plan(Plan),
    /// A document that is printed as it is.
    Document(Value),
    /// Something changed: the resulting state, and a sentence for people.
    Done { state: Value, message: String },
}

/// What `schema` and `describe` need to know about the call.
pub struct Call {
    pub format: Option<Format>,
    pub detected: Detected,
}

fn done(state: Value, message: impl Into<String>) -> Result<Answer, Error> {
    Ok(Answer::Done { state, message: message.into() })
}

fn on(state: bool) -> &'static str {
    if state { "on" } else { "off" }
}

pub fn run(action: Action, mut client: Client, call: &Call) -> Result<Answer, Error> {
    match action {
        Action::Schema { noun, verb } => {
            schema(noun.as_deref(), verb.as_deref(), call.format).map(Answer::Document)
        }
        Action::Describe => Ok(Answer::Document(describe(&call.detected))),
        Action::EffectList => Ok(Answer::Effects(effects())),
        Action::CompositorGet { toast } => {
            client.toast |= toast;
            if client.toast {
                client.send(Command::Version, "compositor get --help")?;
            }
            Ok(Answer::Compositor(Box::new(client.status()?.into())))
        }
        Action::CompositorQuit => match client.send(Command::Quit, "compositor quit --help") {
            Ok(_) => done(json!(Quit { was_running: true }), "ricom is shutting down"),
            // Asking twice is no error.
            Err(e) if e.code == Code::CompositorNotRunning => {
                done(json!(Quit { was_running: false }), "ricom was not running")
            }
            Err(e) => Err(e),
        },
        Action::ConfigApply => {
            client.send(Command::Reload, "config apply --help")?;
            done(json!(Applied { applied: true }), "configuration applied")
        }
        Action::WindowList => match client.send(Command::List, "window list --help")? {
            Reply::Windows(windows) => Ok(Answer::Windows(windows.into_iter().map(Window::from).collect())),
            other => Err(unexpected(&other)),
        },
        Action::WindowGet(win) => match client.send(Command::Inspect { win }, "window list")? {
            Reply::Window(window) => Ok(Answer::Window(Box::new(window.into()))),
            other => Err(unexpected(&other)),
        },
        Action::WindowAnimate { id, effect, params } => {
            let command = Command::Animate { win: id, effect: effect.clone(), params };
            client.send(command, "window list").map_err(|e| match e.code {
                Code::NotFound => e,
                _ => Error { hint: "ricomctl effect list".into(), ..e },
            })?;
            let message = format!("playing `{effect}` on window {id:#x}");
            done(json!(Animated { id, effect }), message)
        }
        Action::TransitionList => Ok(Answer::Transitions(transitions(&client)?)),
        Action::TransitionUpdate { event, effect, params } => {
            client.send(Command::SetAnim { category: event.clone(), effect: effect.clone(), params }, "effect list")?;
            let now = transitions(&client)?.into_iter().find(|t| t.event == event).ok_or_else(|| {
                Error::new(Code::InternalError, format!("ricom did not report `{event}`"), client.hint("transition list"))
            })?;
            done(json!(now), format!("`{event}` now plays `{effect}`"))
        }
        Action::HudUpdate { visible, auto_move } => {
            if let Some(state) = visible {
                client.send(Command::Fps { enable: state.enable() }, "hud update --help")?;
            }
            if let Some(state) = auto_move {
                client.send(Command::FpsAutoMove { enable: state.enable() }, "hud update --help")?;
            }
            let now = Compositor::from(client.status()?);
            let message = format!("HUD {}, moving by itself {}", on(now.hud_visible), on(now.hud_auto_move));
            done(json!(HudState { hud_visible: now.hud_visible, hud_auto_move: now.hud_auto_move }), message)
        }
        Action::BypassUpdate(state) => {
            client.send(Command::Unredir { enable: Switch::enable(state) }, "bypass update --help")?;
            let now = Compositor::from(client.status()?);
            let message = format!("fullscreen bypass {}", if now.bypass_allowed { "allowed" } else { "off" });
            done(json!(BypassState { bypass_allowed: now.bypass_allowed, bypassed: now.bypassed }), message)
        }
        Action::FontUpdate { path, size } => {
            client.send(Command::Font { path: font_path(&path), size }, "font update --help").map_err(|e| match e.code {
                Code::NotFound => Error { hint: "fc-list : file".into(), ..e },
                _ => e,
            })?;
            let now = Compositor::from(status(client.send(Command::Status, "font update --help")?)?);
            let message = if now.font_loaded {
                format!("on-screen text uses `{}` at size {}", now.font_path, now.font_size)
            } else {
                "on-screen text is off".into()
            };
            let state = FontState { font_path: now.font_path, font_size: now.font_size, font_loaded: now.font_loaded };
            done(json!(state), message)
        }
        Action::NotificationCreate { text, seconds } => {
            // `seconds` was checked to fit.
            let timeout_ms = seconds.map(|s| (s * 1000.0) as u32);
            client.send(Command::Notify { text: text.clone(), timeout_ms }, "config apply")?;
            done(json!(Shown { text }), "message shown")
        }
    }
}

fn transitions(client: &Client) -> Result<Vec<Transition>, Error> {
    match client.send(Command::GetAnim, "transition list --help")? {
        Reply::Anims(anims) => Ok(anims.into_iter().map(Transition::from).collect()),
        other => Err(unexpected(&other)),
    }
}
