// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Talking to ricom.

use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use proto::{Command, ErrorCode, Reply, Request, Response, Status};

use crate::error::{Code, Error};
use crate::text::quote;

/// ricom answers between two frames, so this is long.
const TIMEOUT: Duration = Duration::from_secs(2);
/// Far above any real reply.
const REPLY_MAX: u64 = 16 * 1024 * 1024;

pub struct Client {
    pub socket: PathBuf,
    /// Whether ricom may show the answer on the screen as well.
    pub toast: bool,
    /// ` --socket PATH` if one was given, for the commands in hints.
    pub suffix: String,
}

impl Client {
    pub fn new(socket: Option<PathBuf>, toast: bool) -> Self {
        let suffix = socket.as_ref().map(|p| format!(" --socket {}", quote(&p.to_string_lossy()))).unwrap_or_default();
        Client { socket: socket.unwrap_or_else(proto::socket_path), toast, suffix }
    }

    /// `ricomctl …` aimed at the same socket.
    pub fn hint(&self, command: &str) -> String {
        format!("ricomctl {command}{}", self.suffix)
    }

    /// Run one command. `help` is the command to suggest if ricom refuses its values.
    pub fn send(&self, command: Command, help: &str) -> Result<Reply, Error> {
        let request = Request { v: proto::PROTOCOL_VERSION, toast: self.toast, command };
        let line = self.exchange(&proto::encode(&request)).map_err(|e| self.lost(&e))?;
        if line.is_empty() {
            return Err(Error::new(Code::InternalError, "ricom closed the connection without an answer", self.hint("compositor get")));
        }
        match proto::decode(&line) {
            // Version 9 knows no other way to refuse, and refuses the envelope itself.
            Ok(Response::Done(Reply::Error(_))) => Err(mismatch("it speaks an older protocol")),
            Ok(Response::Done(reply)) => Ok(reply),
            Ok(Response::Failed { error }) => Err(match error.code {
                ErrorCode::BadRequest | ErrorCode::UnsupportedVersion => mismatch(&error.message),
                ErrorCode::InvalidArgument => Error::usage(error.message, self.hint(help)),
                ErrorCode::NotFound => Error::new(Code::NotFound, error.message, self.hint(help)),
                ErrorCode::PermissionDenied => Error::new(Code::PermissionDenied, error.message, self.hint(help)),
                ErrorCode::Unavailable => Error::new(Code::Unavailable, error.message, self.hint(help)),
                ErrorCode::InvalidConfig => Error::new(Code::InvalidConfig, error.message, "ricom --print-config"),
                ErrorCode::Internal => Error::new(Code::InternalError, error.message, self.hint("compositor get")),
            }),
            Err(e) => Err(mismatch(&format!("its answer makes no sense: {e}"))),
        }
    }

    pub fn status(&self) -> Result<Status, Error> {
        status(self.send(Command::Status, "compositor get --help")?)
    }

    fn exchange(&self, request: &[u8]) -> std::io::Result<Vec<u8>> {
        let mut stream = UnixStream::connect(&self.socket)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(request)?;
        let mut line = Vec::new();
        BufReader::new(stream).take(REPLY_MAX).read_until(b'\n', &mut line)?;
        Ok(line)
    }

    fn lost(&self, e: &std::io::Error) -> Error {
        let socket = self.socket.display();
        match e.kind() {
            ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
                let place = match std::env::var("DISPLAY") {
                    _ if !self.suffix.is_empty() => format!("at `{socket}`"),
                    Ok(display) if !display.is_empty() => format!("on display `{display}`"),
                    _ => "here: `DISPLAY` is not set".into(),
                };
                Error::new(Code::CompositorNotRunning, format!("ricom is not running {place}"), "pgrep -a -x ricom")
            }
            ErrorKind::PermissionDenied => {
                let hint = format!("ls -l {}", quote(&self.socket.to_string_lossy()));
                Error::new(Code::PermissionDenied, format!("not allowed to use `{socket}`"), hint)
            }
            ErrorKind::WouldBlock | ErrorKind::TimedOut => {
                let message = format!("ricom did not answer within {} seconds", TIMEOUT.as_secs());
                Error::new(Code::Timeout, message, self.hint("compositor get"))
            }
            _ => Error::new(Code::InternalError, format!("cannot talk to ricom at `{socket}`: {e}"), self.hint("compositor get")),
        }
    }
}

pub fn status(reply: Reply) -> Result<Status, Error> {
    match reply {
        Reply::Status(status) => Ok(status),
        other => Err(unexpected(&other)),
    }
}

/// An answer of the wrong kind.
pub fn unexpected(reply: &Reply) -> Error {
    mismatch(&format!("unexpected answer {reply:?}"))
}

/// After an update, the ricom in memory is the old one until the next login.
fn mismatch(detail: &str) -> Error {
    Error::new(
        Code::ProtocolMismatch,
        format!("the running ricom is a different version from this ricomctl ({detail})"),
        "ask the user to log out and back in, which starts the installed ricom",
    )
}
