// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! What can go wrong, and the exit code and next step for each case.

use clap::error::ErrorKind;

use crate::text::printable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InternalError,
    InvalidConfig,
    InvalidArgument,
    MissingArgument,
    NotFound,
    PermissionDenied,
    CompositorNotRunning,
    ProtocolMismatch,
    Timeout,
    Unavailable,
    Canceled,
}

impl Code {
    pub const ALL: [Code; 11] = [
        Code::InternalError,
        Code::InvalidConfig,
        Code::InvalidArgument,
        Code::MissingArgument,
        Code::NotFound,
        Code::PermissionDenied,
        Code::CompositorNotRunning,
        Code::ProtocolMismatch,
        Code::Timeout,
        Code::Unavailable,
        Code::Canceled,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Code::InternalError => "INTERNAL_ERROR",
            Code::InvalidConfig => "INVALID_CONFIG",
            Code::InvalidArgument => "INVALID_ARGUMENT",
            Code::MissingArgument => "MISSING_ARGUMENT",
            Code::NotFound => "NOT_FOUND",
            Code::PermissionDenied => "PERMISSION_DENIED",
            Code::CompositorNotRunning => "COMPOSITOR_NOT_RUNNING",
            Code::ProtocolMismatch => "PROTOCOL_MISMATCH",
            Code::Timeout => "TIMEOUT",
            Code::Unavailable => "UNAVAILABLE",
            Code::Canceled => "CANCELED",
        }
    }

    pub fn exit(self) -> u8 {
        match self {
            Code::InternalError | Code::InvalidConfig | Code::Canceled => 1,
            Code::InvalidArgument | Code::MissingArgument => 2,
            Code::NotFound => 3,
            Code::PermissionDenied => 4,
            Code::CompositorNotRunning => 6,
            Code::ProtocolMismatch => 7,
            Code::Timeout => 8,
            Code::Unavailable => 9,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: Code,
    /// What happened, in one line that is safe to print.
    pub message: String,
    /// The command to run next.
    pub hint: String,
}

impl Error {
    pub fn new(code: Code, message: impl AsRef<str>, hint: impl Into<String>) -> Self {
        Error { code, message: printable(&one_line(message.as_ref())), hint: hint.into() }
    }

    pub fn usage(message: impl AsRef<str>, hint: impl Into<String>) -> Self {
        Error::new(Code::InvalidArgument, message, hint)
    }

    pub fn missing(message: impl AsRef<str>, hint: impl Into<String>) -> Self {
        Error::new(Code::MissingArgument, message, hint)
    }

    /// Turn a refusal of `args` by clap into ours.
    pub fn from_clap(e: &clap::Error, args: &[String]) -> Self {
        let mut command = crate::cli::command();
        command.build();
        let mut deepest = &mut command;
        let mut path = String::from("ricomctl");
        for word in args {
            if deepest.find_subcommand(word).is_some() {
                path = format!("{path} {word}");
                deepest = deepest.find_subcommand_mut(word).expect("found just above");
            }
        }
        match e.kind() {
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand | ErrorKind::MissingSubcommand => {
                Error::missing("a command is required", format!("{path} --help"))
            }
            ErrorKind::MissingRequiredArgument => {
                let usage = deepest.render_usage().to_string();
                let usage = usage.trim_start_matches("Usage: ").replace("[OPTIONS] ", "");
                Error::missing(first_paragraph(e), usage.lines().next().unwrap_or(&path))
            }
            _ => Error::usage(first_paragraph(e), format!("{path} --help")),
        }
    }
}

/// `text` on one line, without the excerpt of the file that a TOML error draws.
fn one_line(text: &str) -> String {
    let excerpt = |l: &str| l.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ').starts_with('|');
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default().to_string();
    lines.filter(|l| !excerpt(l) && !l.trim().is_empty()).fold(first, |all, l| format!("{all} {}", l.trim()))
}

/// clap's own message without its tips and usage, on one line.
fn first_paragraph(e: &clap::Error) -> String {
    let text = e.to_string();
    let lines = text.trim_start_matches("error: ").lines().take_while(|l| !l.trim().is_empty());
    lines.map(str::trim).collect::<Vec<_>>().join(" ")
}
