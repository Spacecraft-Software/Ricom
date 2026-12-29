// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Protocol 10: today's commands in an envelope, with typed errors.
//!
//! A version 9 request is a bare [`Command`]. A version 10 request wraps one in a
//! [`Request`], which says whether the compositor may answer on the screen as well, and a
//! failure comes back as a [`Failure`] with a code instead of only text. The compositor
//! serves both, so an older `ricomctl` keeps working.

use serde::{Deserialize, Serialize};

use crate::{Command, PROTOCOL_VERSION, Reply};

/// A version 10 request line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// The protocol version the client speaks: [`PROTOCOL_VERSION`].
    pub v: u32,
    /// Whether to confirm or show the answer on the screen too. Off unless asked for, so
    /// that a program reading the state does not disturb the desktop.
    #[serde(default)]
    pub toast: bool,
    pub command: Command,
}

/// What kind of failure it was, for a client to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The line is not a request this compositor knows.
    BadRequest,
    /// The client speaks another protocol version.
    UnsupportedVersion,
    /// A value is of the wrong kind or out of range.
    InvalidArgument,
    /// The window or file does not exist.
    NotFound,
    /// The compositor may not read the file.
    PermissionDenied,
    /// The configuration or the active backend rules it out.
    Unavailable,
    /// The configuration file cannot be read or parsed; the running one stays.
    InvalidConfig,
    /// Anything else, including codes newer than this build.
    #[serde(other)]
    Internal,
}

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: ErrorCode,
    /// For people; its wording may change.
    pub message: String,
}

impl Failure {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Failure { code, message: message.into() }
    }
}

/// A reply line. It decodes a version 9 reply as well, so a client can tell that it reached
/// an older compositor: that one's errors arrive as [`Reply::Error`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Response {
    Failed { error: Failure },
    Done(Reply),
}

/// How the compositor must answer: in the form the client asked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Bare replies, errors as text.
    V9,
    /// Errors as a [`Failure`].
    V10,
}

impl Form {
    /// The form of a request that could not be read to its end. `ricomctl` writes `v` first,
    /// and no version 9 command starts that way.
    pub fn of_partial(line: &[u8]) -> Self {
        if line.trim_ascii_start().starts_with(b"{\"v\":") { Form::V10 } else { Form::V9 }
    }

    /// The reply line for `outcome`.
    pub fn encode(self, outcome: Result<Reply, Failure>) -> Vec<u8> {
        crate::encode(&match (self, outcome) {
            (_, Ok(reply)) => Response::Done(reply),
            // Version 9 only logged this one, and its clients still expect `ok`.
            (Form::V9, Err(Failure { code: ErrorCode::InvalidConfig, .. })) => Response::Done(Reply::Ok),
            (Form::V9, Err(error)) => Response::Done(Reply::Error(error.message)),
            (Form::V10, Err(error)) => Response::Failed { error },
        })
    }
}

/// Read a request line of either form. A version 9 command may always answer on the screen,
/// as it did before.
///
/// # Errors
/// [`ErrorCode::UnsupportedVersion`] for any other version, [`ErrorCode::BadRequest`] for a
/// line that is no request.
pub fn decode_request(line: &[u8]) -> (Form, Result<Request, Failure>) {
    #[derive(Deserialize)]
    struct Version {
        v: u32,
    }
    let bad = |e| Failure::new(ErrorCode::BadRequest, format!("bad request: {e}"));
    match crate::decode::<Version>(line) {
        Ok(Version { v: PROTOCOL_VERSION }) => (Form::V10, crate::decode(line).map_err(bad)),
        Ok(Version { v }) => {
            let message = format!("protocol {v} is not supported (this ricom speaks {PROTOCOL_VERSION})");
            (Form::V10, Err(Failure::new(ErrorCode::UnsupportedVersion, message)))
        }
        Err(_) => {
            let bare = crate::decode(line).map(|command| Request { v: 9, toast: true, command });
            (Form::V9, bare.map_err(bad))
        }
    }
}
