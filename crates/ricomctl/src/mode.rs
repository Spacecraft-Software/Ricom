// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! How to answer: for a person or a program, in color or not, how much to say.

use crate::cli::{Format, Global, When};

/// Reads an environment variable. A parameter, so that tests need not change the real ones.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Human,
    Machine(Format),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Ok,
    Warn,
    Error,
}

fn set(env: Env, name: &str) -> bool {
    env(name).is_some_and(|v| !v.is_empty())
}

fn truthy(env: Env, name: &str) -> bool {
    env(name).is_some_and(|v| !matches!(v.as_str(), "" | "0" | "false"))
}

/// Agents set these to text of their own, such as their name and version, not to 1.
pub fn is_agent(env: Env) -> bool {
    truthy(env, "AI_AGENT") || truthy(env, "AGENT")
}

/// The first rule that applies decides.
pub fn mode(format: Option<Format>, color: Option<When>, env: Env, tty: bool) -> Mode {
    if let Some(format) = format {
        Mode::Machine(format)
    } else if is_agent(env) || truthy(env, "CI") {
        Mode::Machine(Format::Json)
    } else if tty || color == Some(When::Always) || (color.is_none() && set(env, "FORCE_COLOR")) {
        // Color makes no sense in JSON, so asking for it asks for text, even in a pipe.
        Mode::Human
    } else {
        Mode::Machine(Format::Json)
    }
}

/// Whether text on a stream may be colored; `tty` says whether that stream is a terminal.
pub fn color(when: Option<When>, env: Env, tty: bool) -> bool {
    match when {
        Some(When::Never) => false,
        Some(When::Always) => true,
        _ if set(env, "FORCE_COLOR") => true,
        _ if set(env, "NO_COLOR") => false,
        _ if env("CLICOLOR").as_deref() == Some("0") || env("TERM").as_deref() == Some("dumb") => false,
        _ => tty,
    }
}

/// The least severe message that is still printed.
pub fn floor(global: &Global, env: Env) -> Severity {
    if global.quiet {
        Severity::Error
    } else if global.verbose {
        Severity::Info
    } else if is_agent(env) {
        Severity::Warn
    } else {
        Severity::Ok
    }
}

/// Whether to print for a screen reader, and what decided it. `NO_COLOR` alone does not:
/// many people set it for looks.
pub fn accessible(global: &Global, env: Env) -> (bool, &'static str) {
    if global.no_accessible {
        return (false, "--no-accessible");
    }
    if global.accessible {
        return (true, "--accessible");
    }
    match env("SPACECRAFT_A11Y").as_deref() {
        None | Some("") => {}
        Some(v) => return (!matches!(v, "0" | "false"), "SPACECRAFT_A11Y"),
    }
    if env("TERM").as_deref() == Some("dumb") {
        return (true, "TERM");
    }
    if env("GTK_MODULES").is_some_and(|v| v.contains("gail:atk")) {
        return (true, "GTK_MODULES");
    }
    (false, "default")
}
