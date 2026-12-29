//! ricomctl — a thin control client for a running ricom compositor.
//!
//! Connects to ricom's Unix control socket, sends one command, prints the answer: as text
//! at a terminal, as JSON in a pipe or for an agent. It links nothing from the compositor's
//! render graph.

mod action;
mod cli;
mod client;
mod error;
mod mode;
mod output;
mod record;
mod run;
mod text;

use std::io::{ErrorKind, IsTerminal as _, Write as _};
use std::process::ExitCode;

use clap::Parser as _;
use serde_json::json;

use action::Action;
use cli::{Cli, Format, Global, When};
use client::Client;
use error::{Code, Error};
use mode::{Mode, Severity};
use run::Answer;
use text::quote;

/// Where messages go: always stderr, so that stdout holds nothing but data.
struct Log {
    mode: Mode,
    color: bool,
    floor: Severity,
    /// The command they are about.
    command: String,
}

impl Log {
    fn line(&self, tag: &str, ansi: &str, message: &str) {
        // The terminal's own colors, which follow its theme.
        let tag = if self.color { format!("\x1b[{ansi}m[{tag}]\x1b[0m") } else { format!("[{tag}]") };
        warn(&format!("{tag} {message}"));
    }

    fn say(&self, severity: Severity, code: &str, message: &str) {
        if severity < self.floor {
            return;
        }
        let (name, tag, ansi) = match severity {
            Severity::Info => ("info", "INFO", "35"),
            Severity::Ok => ("ok", "OK", "32"),
            Severity::Warn => ("warn", "WARN", "1;33"),
            Severity::Error => ("error", "ERROR", "1;31"),
        };
        if self.mode == Mode::Human {
            self.line(tag, ansi, message);
        } else {
            let diagnostic = json!({
                "severity": name, "code": code, "message": message,
                "timestamp": output::timestamp(), "command": self.command,
            });
            warn(&output::json_text(&json!({ "diagnostic": diagnostic })));
        }
    }

    fn error(&self, e: &Error) {
        if self.mode == Mode::Human {
            self.line("ERROR", "1;31", &e.message);
            warn(&format!("  hint: {}", text::printable(&e.hint)));
        } else {
            let error = json!({
                "code": e.code.name(), "exit_code": e.code.exit(), "message": e.message, "hint": e.hint,
                "timestamp": output::timestamp(), "command": self.command,
            });
            warn(&output::json_text(&json!({ "error": error })));
        }
    }
}

/// Unlike `eprintln!`, no panic if nobody can read it.
fn warn(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// Print data. A reader that has seen enough, such as `head`, is no failure.
fn print(text: &str) -> Result<(), Error> {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            Err(Error::new(Code::InternalError, format!("cannot write the answer: {e}"), "df -h ."))
        }
        _ => Ok(()),
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

fn main() -> ExitCode {
    let raw: Vec<_> = std::env::args_os().skip(1).collect();
    let args: Vec<String> = raw.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let (out_tty, err_tty) = (std::io::stdout().is_terminal(), std::io::stderr().is_terminal());
    let (format, when) = guess(&args);
    let mut log = Log {
        mode: mode::mode(format, when, &env, out_tty),
        color: mode::color(when, &env, err_tty),
        floor: Severity::Ok,
        command: ["ricomctl".to_string()].into_iter().chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" "),
    };
    let result = match Cli::try_parse_from(std::iter::once("ricomctl".into()).chain(raw)) {
        Ok(cli) => execute(cli, &args, &mut log, out_tty, err_tty),
        // Help and version.
        Err(e) if !e.use_stderr() => {
            let text = e.render();
            print(&if mode::color(when, &env, out_tty) { text.ansi().to_string() } else { text.to_string() })
        }
        Err(e) => Err(Error::from_clap(&e, &args)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log.error(&e);
            ExitCode::from(e.code.exit())
        }
    }
}

/// The format and color asked for, read without the parser, to report the parser's errors.
fn guess(args: &[String]) -> (Option<Format>, Option<When>) {
    use clap::ValueEnum as _;
    let value = |flag: &str| {
        let at = args.iter().rposition(|a| a == flag || a.strip_prefix(flag).is_some_and(|r| r.starts_with('=')))?;
        args[at].split_once('=').map(|(_, v)| v).or_else(|| args.get(at + 1).map(String::as_str))
    };
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let format = if has("--json") { Some(Format::Json) } else { value("--format").and_then(|v| Format::from_str(v, true).ok()) };
    let when = if has("--no-color") { Some(When::Never) } else { value("--color").and_then(|v| When::from_str(v, true).ok()) };
    (format, when)
}

/// Refuse options that contradict each other. clap would miss a pair of which one stands
/// before the command and one after it.
fn check(global: &Global) -> Result<(), Error> {
    let pairs = [
        (global.quiet && global.verbose, "--quiet", "--verbose"),
        (global.json && global.format.is_some_and(|f| f != Format::Json), "--json", "--format"),
        (global.no_color && global.color.is_some_and(|c| c != When::Never), "--no-color", "--color"),
        (global.accessible && global.no_accessible, "--accessible", "--no-accessible"),
        (global.print0 && (global.json || global.format.is_some()), "--print0", "--format"),
    ];
    match pairs.iter().find(|p| p.0) {
        Some((_, a, b)) => Err(Error::usage(format!("`{a}` and `{b}` cannot be used together"), "ricomctl --help")),
        None => Ok(()),
    }
}

fn execute(cli: Cli, args: &[String], log: &mut Log, out_tty: bool, err_tty: bool) -> Result<(), Error> {
    if let Some(bad) = args.iter().find(|a| a.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\t'))) {
        return Err(Error::usage(format!("control character in argument `{bad}`"), "ricomctl --help"));
    }
    let global = cli.global;
    check(&global)?;
    let format = if global.json { Some(Format::Json) } else { global.format };
    let when = if global.no_color { Some(When::Never) } else { global.color };
    let (accessible, source) = mode::accessible(&global, &env);
    log.mode = mode::mode(format, when, &env, out_tty);
    log.color = mode::color(when, &env, err_tty) && !accessible;
    log.floor = mode::floor(&global, &env);

    let action = Action::try_from(cli.noun)?;
    log.command = action.command();
    let known = record::fields(&action);
    if let Some(bad) = global.fields.iter().find(|f| !known.contains(&f.as_str())) {
        let hint = format!("{} --fields {}", log.command, known.join(","));
        return Err(Error::usage(format!("unknown field `{bad}`"), hint));
    }
    if global.print0 && global.fields.len() > 1 {
        let hint = format!("{} --print0 --fields {}", log.command, global.fields[0]);
        return Err(Error::usage("`--print0` prints one field", hint));
    }

    let client = Client::new(global.socket, global.toast);
    log.say(Severity::Info, "SOCKET", &format!("control socket `{}`", client.socket.display()));
    let state = if accessible { "on" } else { "off" };
    log.say(Severity::Info, "ACCESSIBLE_MODE", &format!("accessible mode {state}, decided by {source}"));

    let answer = run::run(action, client)?;
    let data = answer.data(&global.fields);
    if global.print0 {
        return print(&output::print0(&data, global.fields.first().map_or(known[0], String::as_str)));
    }
    match log.mode {
        Mode::Machine(format) => {
            if format == Format::Csv && !global.quiet {
                warn(&output::json_text(&json!({ "metadata": output::metadata(&log.command) })));
            }
            let columns: Vec<&str> = match global.fields.as_slice() {
                [] => known.to_vec(),
                chosen => chosen.iter().map(String::as_str).collect(),
            };
            print(&output::machine(format, &log.command, &data, &columns))
        }
        Mode::Human => {
            if let Answer::Done { message, .. } = &answer {
                log.say(Severity::Ok, "DONE", &text::printable(message));
                if global.fields.is_empty() {
                    return Ok(());
                }
            }
            print(&if accessible || !global.fields.is_empty() {
                output::lines(&data)
            } else {
                output::human(&answer, mode::color(when, &env, out_tty))
            })
        }
    }
}

#[cfg(test)]
mod tests;
