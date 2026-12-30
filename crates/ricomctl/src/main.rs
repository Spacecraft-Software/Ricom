//! ricomctl — a thin control client for a running ricom compositor.
//!
//! Connects to ricom's Unix control socket, sends one command, prints the answer: as text
//! at a terminal, as JSON in a pipe or for an agent. It links nothing from the compositor's
//! render graph.

mod action;
mod cli;
mod client;
mod error;
mod limits;
mod mode;
mod output;
mod plan;
mod record;
mod run;
mod schema;
mod spec;
mod text;

use std::io::{BufRead as _, ErrorKind, IsTerminal as _, Read as _, Write as _};
use std::process::ExitCode;

use clap::error::ErrorKind as ClapKind;
use serde_json::json;

use action::Action;
use cli::{Cli, Format, Global, HOMEPAGE, MAINTAINER, When};
use client::Client;
use error::{Code, Error};
use mode::{Mode, Severity};
use run::{Answer, Call};
use schema::Detected;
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
    let result = match cli::parse(std::iter::once("ricomctl".into()).chain(raw)) {
        Ok(cli) => execute(cli, &args, &mut log, out_tty, err_tty),
        // A pipe alone does not count here: `ricomctl --version` is what packaging tools read.
        Err(e) if e.kind() == ClapKind::DisplayVersion && format.is_some() => {
            let mut metadata = output::metadata("ricomctl --version", false);
            metadata["maintainer"] = MAINTAINER.into();
            metadata["website"] = HOMEPAGE.into();
            let data = json!({ "version": env!("CARGO_PKG_VERSION"), "build": cli::BUILD });
            print(&output::machine(format.unwrap_or(Format::Json), &metadata, &data, &["version", "build"]))
        }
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
    // Reading changes nothing, so a dry run of it just reads; only the message on the screen goes.
    let plan = if global.dry_run { plan::plan(&action) } else { None };
    log.command = action.command() + if global.dry_run { " --dry-run" } else { "" };
    let bare = matches!(action, Action::Schema { .. } | Action::Describe);
    if bare && (global.print0 || !global.fields.is_empty() || matches!(format, Some(Format::Jsonl | Format::Csv))) {
        let message = format!("`{}` prints one whole document, in JSON or YAML", action.path());
        return Err(Error::usage(message, log.command.clone()));
    }
    if format.is_some_and(Format::is_provider) && !matches!(action, Action::Schema { .. }) {
        return Err(Error::usage("that format is only for `schema`", format!("{} --json", log.command)));
    }
    let known = if plan.is_some() { plan::FIELDS } else { record::fields_of(action.path()).unwrap_or_default() };
    if let Some(bad) = global.fields.iter().find(|f| !known.contains(&f.as_str())) {
        let hint = format!("{} --fields {}", log.command, known.join(","));
        return Err(Error::usage(format!("unknown field `{bad}`"), hint));
    }
    if global.print0 && global.fields.len() > 1 {
        let hint = format!("{} --print0 --fields {}", log.command, global.fields[0]);
        return Err(Error::usage("`--print0` prints one field", hint));
    }

    let client = Client::new(global.socket, global.toast && !global.dry_run);
    log.say(Severity::Info, "SOCKET", &format!("control socket `{}`", client.socket.display()));
    let state = if accessible { "on" } else { "off" };
    log.say(Severity::Info, "ACCESSIBLE_MODE", &format!("accessible mode {state}, decided by {source}"));

    let planned = plan.is_some();
    let answer = if let Some(plan) = plan {
        Answer::Plan(plan)
    } else {
        let action = match action {
            Action::CompositorGet { toast } => Action::CompositorGet { toast: toast && !global.dry_run },
            other => other,
        };
        if action == Action::CompositorQuit && !global.yes {
            confirm(&client, log.mode == Mode::Human && out_tty && err_tty)?;
        }
        let detected = Detected {
            agent: mode::is_agent(&env),
            format: if format == Some(Format::Yaml) { "yaml" } else { "json" },
            color: mode::color(when, &env, out_tty) && log.mode == Mode::Human,
            interactive: log.mode == Mode::Human && out_tty && err_tty && std::io::stdin().is_terminal(),
        };
        run::run(action, client, &Call { format, detected })?
    };
    let data = answer.data(&global.fields);
    if global.print0 {
        return print(&output::print0(&data, global.fields.first().map_or(known[0], String::as_str)));
    }
    if let (Mode::Machine(format), true) = (log.mode, bare) {
        return print(&output::document(format, &data, false));
    }
    match log.mode {
        Mode::Machine(format) => {
            let metadata = output::metadata(&log.command, planned);
            if format == Format::Csv && !global.quiet {
                warn(&output::json_text(&json!({ "metadata": metadata })));
            }
            let columns: Vec<&str> = match global.fields.as_slice() {
                [] => known.to_vec(),
                chosen => chosen.iter().map(String::as_str).collect(),
            };
            print(&output::machine(format, &metadata, &data, &columns))
        }
        Mode::Human => {
            if let Answer::Done { message, .. } = &answer {
                log.say(Severity::Ok, "DONE", &text::printable(message));
                if global.fields.is_empty() {
                    return Ok(());
                }
            }
            print(&if (accessible && !bare) || !global.fields.is_empty() {
                output::lines(&data)
            } else {
                output::human(&answer, mode::color(when, &env, out_tty))
            })
        }
    }
}

/// Ask before shutting ricom down. Without somebody to ask, only `--yes` will do.
fn confirm(client: &Client, terminal: bool) -> Result<(), Error> {
    let hint = client.hint("compositor quit --yes");
    let stdin = std::io::stdin();
    if !terminal || !stdin.is_terminal() {
        return Err(Error::missing("`compositor quit` needs `--yes` when it cannot ask", hint));
    }
    let _ = write!(std::io::stderr(), "Shut ricom down? Windows lose their effects. [y/N] ");
    let mut answer = String::new();
    // Anything but a clear yes is a no, and so is an answer that cannot be read.
    let read = stdin.lock().take(64).read_line(&mut answer);
    match answer.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" if read.is_ok() => Ok(()),
        _ => Err(Error::new(Code::Canceled, "canceled; ricom keeps running", hint)),
    }
}

#[cfg(test)]
mod tests;
