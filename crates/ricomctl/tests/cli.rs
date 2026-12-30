// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Runs the real `ricomctl` against stand-ins for ricom.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// A directory of its own for each test, and for each run of it.
fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the test directory");
    dir
}

/// A stand-in for ricom that answers every request with `answer`, or never if `None`.
fn server(name: &str, answer: Option<&str>) -> (PathBuf, Receiver<String>) {
    let path = dir(name).join("ricom.sock");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind the socket");
    let (tx, rx) = channel();
    let answer = answer.map(str::to_string);
    std::thread::spawn(move || {
        let mut silent = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.expect("accept");
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).expect("read the request");
            let _ = tx.send(line);
            match &answer {
                Some(answer) => stream.write_all(answer.as_bytes()).expect("answer"),
                None => silent.push(stream),
            }
        }
    });
    (path, rx)
}

/// `ricomctl` in an environment that says nothing.
fn ricomctl(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ricomctl"));
    command.env_clear().env("DISPLAY", ":77").env("XDG_RUNTIME_DIR", "/nonexistent").args(args).stdin(Stdio::null());
    command
}

fn run(args: &[&str]) -> Output {
    ricomctl(args).output().expect("run ricomctl")
}

/// The one JSON error on stderr, after checking what holds for all of them.
fn error(out: &Output, exit: i32) -> Value {
    let stderr = std::str::from_utf8(&out.stderr).expect("UTF-8");
    assert_eq!(out.status.code(), Some(exit), "{stderr}");
    assert!(out.stdout.is_empty(), "an error must leave stdout empty");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    let error = serde_json::from_str::<Value>(stderr).expect("JSON")["error"].clone();
    assert_eq!(error["exit_code"], exit);
    for field in ["code", "message", "hint", "timestamp", "command"] {
        assert!(error[field].as_str().is_some_and(|s| !s.is_empty()), "{field}: {error}");
    }
    error
}

#[test]
fn answers_become_an_envelope_and_requests_ask_for_quiet() {
    let (path, requests) = server("windows", Some("{\"windows\":[]}\n"));
    let out = run(&["list", "--socket", path.to_str().expect("UTF-8")]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let answer: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(answer["data"], json!([]));
    assert_eq!(answer["metadata"]["command"], "ricomctl window list", "the old word must not show");
    assert_eq!(requests.recv().expect("a request"), "{\"v\":10,\"toast\":false,\"command\":\"list\"}\n");

    let out = run(&["list", "--toast", "--socket", path.to_str().expect("UTF-8")]);
    assert!(out.status.success());
    assert!(requests.recv().expect("a request").contains("\"toast\":true"));
}

#[test]
fn an_older_ricom_exits_7() {
    // What a ricom that speaks only version 9 says to a version 10 request.
    let (path, _requests) = server("old", Some("{\"error\":\"bad request: unknown variant `v`\"}\n"));
    let e = error(&run(&["window", "list", "--socket", path.to_str().expect("UTF-8")]), 7);
    assert_eq!(e["code"], "PROTOCOL_MISMATCH");
    // And one that speaks a later version.
    let (path, _requests) =
        server("new", Some("{\"error\":{\"code\":\"unsupported_version\",\"message\":\"protocol 10\"}}\n"));
    error(&run(&["window", "list", "--socket", path.to_str().expect("UTF-8")]), 7);
    let (path, _requests) = server("other", Some("HTTP/1.1 400\n"));
    error(&run(&["window", "list", "--socket", path.to_str().expect("UTF-8")]), 7);
}

#[test]
fn each_refusal_has_its_exit_code() {
    for (code, name, exit) in [
        ("invalid_argument", "INVALID_ARGUMENT", 2),
        ("not_found", "NOT_FOUND", 3),
        ("permission_denied", "PERMISSION_DENIED", 4),
        ("unavailable", "UNAVAILABLE", 9),
        ("invalid_config", "INVALID_CONFIG", 1),
        ("something_new", "INTERNAL_ERROR", 1),
    ] {
        let answer = format!("{{\"error\":{{\"code\":\"{code}\",\"message\":\"no\"}}}}\n");
        let (path, _requests) = server(code, Some(&answer));
        let path = path.to_str().expect("UTF-8");
        let e = error(&run(&["window", "get", "1", "--socket", path]), exit);
        assert_eq!(e["code"], name);
        if exit == 3 {
            assert_eq!(e["hint"], format!("ricomctl window list --socket {path}"));
        }
    }
}

#[test]
fn no_ricom_exits_6_except_for_quit() {
    let e = error(&run(&["window", "list"]), 6);
    assert_eq!(e["message"], "ricom is not running on display `:77`");
    let out = run(&["compositor", "quit", "--yes"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(serde_json::from_slice::<Value>(&out.stdout).expect("JSON")["data"], json!({ "was_running": false }));
}

#[test]
fn silence_exits_8() {
    let (path, _requests) = server("silent", None);
    let e = error(&run(&["window", "list", "--socket", path.to_str().expect("UTF-8")]), 8);
    assert_eq!(e["code"], "TIMEOUT");
}

#[test]
fn usage_errors_keep_the_format_asked_for() {
    let e = error(&run(&["bogus"]), 2);
    assert_eq!(e["code"], "INVALID_ARGUMENT");
    // A wrong field is refused before ricom is asked for anything.
    let e = error(&run(&["config", "apply", "--fields", "nope"]), 2);
    assert_eq!(e["hint"], "ricomctl config apply --fields applied");
    error(&run(&["notify", "a\x1b[31mb"]), 2);

    let out = run(&["bogus", "--color=always"]);
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("\x1b[1;31m[ERROR]\x1b[0m "));
    let out = run(&["bogus", "--json", "--color=always"]);
    assert!(out.stderr.starts_with(b"{\"error\":"));
}

#[test]
fn verbosity() {
    let (path, _requests) = server("done", Some("\"ok\"\n"));
    let stderr = |args: &[&str], agent: bool| {
        let mut command = ricomctl(args);
        command.args(["--socket", path.to_str().expect("UTF-8")]);
        if agent {
            command.env("AI_AGENT", "claude-code_2-1-218_agent");
        }
        String::from_utf8(command.output().expect("run ricomctl").stderr).expect("UTF-8")
    };
    let text = ["config", "apply", "--color=always"];
    assert!(stderr(&text, false).ends_with(" configuration applied\n"));
    assert_eq!(stderr(&[&text[..], &["--quiet"]].concat(), false), "");
    assert!(stderr(&[&text[..], &["--verbose"]].concat(), false).contains("[INFO]"));
    assert_eq!(stderr(&["config", "apply"], true), "");
    let verbose = stderr(&["config", "apply", "--verbose"], true);
    for line in verbose.lines() {
        assert_eq!(serde_json::from_str::<Value>(line).expect("JSON")["diagnostic"]["severity"], "info");
    }
    assert!(!verbose.is_empty());
}

#[test]
fn effects_need_no_ricom() {
    let out = run(&["effect", "list", "--print0"]);
    assert!(out.stdout.starts_with(b"spin\0pop\0") && out.stdout.ends_with(b"reset\0"));
    let out = run(&["effect", "list", "--format", "csv", "--fields", "effect"]);
    assert!(out.stdout.starts_with(b"effect\r\nspin\r\n"));
    assert!(out.stderr.starts_with(b"{\"metadata\":"), "CSV has no room for it");
}

#[test]
fn a_reader_that_stops_is_no_failure() {
    let mut child = ricomctl(&["effect", "list"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("run");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("wait");
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
}

#[test]
fn help_and_version_go_to_stdout() {
    let maintainer = "Maintained by Mohamed Hammad";
    for (args, want) in [
        (&["--help"][..], "Usage:"),
        (&["window", "--help"], "animate"),
        (&["window", "list", "--help"], "Examples:\n  ricomctl window list "),
        (&["--version"], "ricomctl 0."),
    ] {
        let out = run(args);
        let text = String::from_utf8(out.stdout).expect("UTF-8");
        assert!(out.status.success() && out.stderr.is_empty() && text.contains(want), "{args:?}: {text}");
        assert!(text.contains(maintainer), "{args:?}: {text}");
        assert!(!text.contains('\x1b'), "no color in a pipe");
        assert!(!text.contains("unredir"), "old words stay out of the help");
    }
    let version: Value = serde_json::from_slice(&run(&["--version", "--json"]).stdout).expect("JSON");
    assert!(version["metadata"]["maintainer"].is_string() && version["metadata"]["website"].is_string());
}

#[test]
fn a_dry_run_asks_ricom_for_nothing() {
    let (path, requests) = server("dry-run", Some("\"ok\"\n"));
    let path = path.to_str().expect("UTF-8");
    let changes: [&[&str]; 8] = [
        &["compositor", "quit"],
        &["config", "apply"],
        &["window", "animate", "1", "spin", "degrees=90"],
        &["transition", "update", "open", "pop"],
        &["hud", "update", "--visible", "on"],
        &["bypass", "update", "toggle"],
        &["font", "update", "/x.ttf", "--size", "1.2"],
        &["notify", "hi", "3"],
    ];
    for args in changes {
        let args = [args, &["--dry-run", "--toast", "--socket", path]].concat();
        let (first, second) = (run(&args), run(&args));
        assert_eq!(first.status.code(), Some(0), "{args:?}");
        let [first, second] = [first, second].map(|o| serde_json::from_slice::<Value>(&o.stdout).expect("JSON"));
        assert_eq!(first["metadata"]["dry_run"], true);
        assert!(first["metadata"]["command"].as_str().is_some_and(|c| c.ends_with(" --dry-run")), "{first}");
        assert!(first["data"]["actions"][0]["action"].is_string(), "{first}");
        assert_eq!(first["data"], second["data"], "the same plan each time");
    }
    assert!(requests.try_recv().is_err(), "ricom must not hear of it");
    let font = run(&["font", "x.ttf", "1.2", "--dry-run", "--format", "jsonl", "--fields", "actions"]);
    let font: Value = serde_json::from_slice(&font.stdout).expect("JSON");
    assert_eq!(font["actions"][0]["size"], 1.2);
    assert!(font["actions"][0]["path"].as_str().is_some_and(|p| p.starts_with('/')), "{font}");

    // Reading is harmless, but the message on the screen is not wanted.
    run(&["window", "list", "--dry-run", "--toast", "--socket", path]);
    assert!(requests.recv().expect("a request").contains("\"toast\":false"));
    run(&["version", "--dry-run", "--socket", path]);
    assert!(requests.recv().expect("a request").contains("\"status\""));
}

#[test]
fn quit_needs_a_yes() {
    let (path, requests) = server("quit", Some("{\"text\":\"bye\"}\n"));
    let path = path.to_str().expect("UTF-8");
    let quit = ["compositor", "quit", "--socket", path];
    let e = error(&run(&quit), 2);
    assert_eq!(e["code"], "MISSING_ARGUMENT");
    assert_eq!(e["hint"], format!("ricomctl compositor quit --yes --socket {path}"));
    // An agent is not asked, even at a terminal, and a "y" on its input is no answer.
    let agent = with_input(&quit, &[("AI_AGENT", "claude-code_2-1-218_agent")], "y\n");
    assert!(agent.contains("MISSING_ARGUMENT"), "{agent}");
    for no in ["\n", "n\n", "yikes\n", "\u{4}"] {
        let shown = with_input(&quit, &[("NO_COLOR", "1")], no);
        assert!(shown.contains("[y/N]") && shown.contains("[ERROR] canceled"), "{no:?}: {shown}");
    }
    assert!(requests.try_recv().is_err(), "ricom must not hear of it");

    for yes in ["y\n", "YES\n"] {
        let shown = with_input(&quit, &[("NO_COLOR", "1")], yes);
        assert!(shown.contains("[OK] ricom is shutting down"), "{shown}");
        assert!(requests.recv().expect("a request").contains("\"quit\""));
    }
    for flag in ["--yes", "-y", "--force"] {
        assert!(run(&[&quit[..], &[flag]].concat()).status.success(), "{flag}");
        assert!(requests.recv().expect("a request").contains("\"quit\""));
    }
}

#[test]
fn describe_and_schema_need_no_ricom() {
    let describe = |env: &[(&str, &str)]| {
        let out = ricomctl(&["describe"]).envs(env.iter().copied()).output().expect("run ricomctl");
        assert!(out.status.success() && out.stderr.is_empty());
        serde_json::from_slice::<Value>(&out.stdout).expect("JSON")
    };
    let brief = describe(&[]);
    assert_eq!(brief["detected"], json!({ "agent": false, "format": "json", "color": false, "interactive": false }));
    assert_eq!(describe(&[("AI_AGENT", "claude-code_2-1-218_agent")])["detected"]["agent"], true);
    let yaml = run(&["describe", "--format", "yaml"]).stdout;
    assert!(String::from_utf8(yaml).expect("UTF-8").contains("  \"format\": \"yaml\"\n"));
    let commands = brief["commands"].as_array().expect("a list");
    assert!(commands.iter().any(|c| c["name"] == "ricomctl compositor quit" && c["destructive"] == true));
    assert!(!brief.to_string().contains("unredir"), "old words must not show");

    // The whole document, with no envelope around it.
    let out = run(&["schema", "window", "list"]);
    let schema: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(schema["command"], "ricomctl window list");
    assert!(run(&["schema", "--format", "yaml"]).stdout.starts_with(b"\"$schema\": \"https://"));
    for args in [&["schema", "--format", "csv"][..], &["describe", "--fields", "x"], &["effects", "--format", "mcp"]] {
        assert_eq!(error(&run(args), 2)["code"], "INVALID_ARGUMENT");
    }
    // What a failure prints is described there as well.
    let failure: Value = serde_json::from_slice(&run(&["window", "list"]).stderr).expect("JSON");
    let mut definition = schema["$defs"]["error"].clone();
    definition["$defs"] = schema["$defs"].clone();
    jsonschema::validate(&definition, &failure).expect("the error follows its schema");
}

/// Run at a terminal and return what it shows.
fn at_terminal(args: &[&str], env: &[(&str, &str)]) -> String {
    with_input(args, env, "")
}

/// As `at_terminal`, with `input` typed.
fn with_input(args: &[&str], env: &[(&str, &str)], input: &str) -> String {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("open a pseudo-terminal");
    grantpt(&master).expect("grant it");
    unlockpt(&master).expect("unlock it");
    let name = ptsname(&master, Vec::new()).expect("its name").into_string().expect("UTF-8");
    let slave = File::options().read(true).write(true).open(name).expect("open the terminal");
    let master = File::from(master);
    (&master).write_all(input.as_bytes()).expect("type");
    let mut child = ricomctl(args)
        .envs(env.iter().copied())
        .stdin(slave.try_clone().expect("clone"))
        .stdout(slave.try_clone().expect("clone"))
        .stderr(slave)
        .spawn()
        .expect("run ricomctl");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut shown = Vec::new();
        // Ends with an error once nobody has the terminal open.
        let _ = (&master).read_to_end(&mut shown);
        let _ = tx.send(shown);
    });
    child.wait().expect("wait");
    let shown = rx.recv_timeout(Duration::from_secs(5)).expect("the terminal closes");
    String::from_utf8(shown).expect("UTF-8").replace("\r\n", "\n")
}

#[test]
fn a_terminal_gets_text() {
    let effects = ["effect", "list"];
    assert!(at_terminal(&effects, &[]).contains("┌────┐"));
    assert!(at_terminal(&effects, &[("AI_AGENT", "claude-code_2-1-218_agent")]).starts_with("{\"metadata\":"));
    assert!(at_terminal(&["effect", "list", "--json"], &[]).starts_with("{\"metadata\":"));
    let plain = at_terminal(&effects, &[("SPACECRAFT_A11Y", "1")]);
    assert!(plain.starts_with("1 of 10\neffect: spin\n") && !plain.contains('┌'), "{plain}");

    assert!(at_terminal(&["bogus"], &[]).starts_with("\x1b[1;31m[ERROR]\x1b[0m unrecognized subcommand 'bogus'\n  hint: ricomctl --help\n"));
    assert!(at_terminal(&["bogus"], &[("NO_COLOR", "1")]).starts_with("[ERROR] "));
    assert!(at_terminal(&["bogus"], &[("TERM", "dumb")]).starts_with("[ERROR] "));
}
