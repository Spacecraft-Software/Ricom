// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! ricom against a real X server: each test starts a private Xvfb, runs the built
//! binary on it, and reads back what ends up on the screen.
//!
//! Ignored by default because they need `Xvfb` on `PATH`:
//! `cargo test --test x11 -- --ignored`
//!
//! The tests named `gl_…` also need `libEGL` and `libX11` where the loader finds them, and an
//! EGL driver (Mesa's software renderer is enough). Leave them out with `--skip gl_`.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use proto::{ErrorCode, Reply, Response, Status};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ColormapAlloc, ConnectionExt as _, CreateWindowAux, ImageFormat, PropMode, VisualClass, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// How long a condition may take to come true. Generous, for loaded CI hosts: a passing
/// test never waits it out.
const TIMEOUT: Duration = Duration::from_secs(10);
/// How often a condition is checked.
const POLL: Duration = Duration::from_millis(50);
/// How long a wrong state gets to show itself before a test calls the right one stable.
/// Longer than the 0.2 s default fade.
const SETTLE: Duration = Duration::from_millis(600);
const SCREEN: (u16, u16) = (640, 480);
const GREEN: u32 = 0x0000_ff00;
/// ARGB with zero alpha: fully see-through.
const CLEAR: u32 = 0;

/// A child process that does not outlive its test.
struct Proc(Child);

impl Proc {
    /// Wait for the process to exit by itself; `None` if it is still running at `TIMEOUT`.
    fn exit_status(&mut self) -> Option<ExitStatus> {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if let Some(status) = self.0.try_wait().expect("wait for child") {
                return Some(status);
            }
            std::thread::sleep(POLL);
        }
        None
    }

    fn is_running(&mut self) -> bool {
        self.0.try_wait().expect("wait for child").is_none()
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A private X server and a client connection to it.
struct Server {
    // Before `xvfb`: the client disconnects before its server is killed.
    conn: RustConnection,
    root: Window,
    xvfb: Proc,
    display: String,
    dir: PathBuf,
}

impl Server {
    /// Start an Xvfb on a free display. `name` keeps this test's files apart.
    fn start(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&dir).expect("create test directory");
        let mut child = Command::new("Xvfb")
            // The server picks a free display and reports it on stdout.
            .args(["-displayfd", "1", "-nolisten", "tcp", "-screen", "0"])
            .arg(format!("{}x{}x24", SCREEN.0, SCREEN.1))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start Xvfb (is it on PATH?)");
        let stdout = child.stdout.take().expect("Xvfb stdout is piped");
        let xvfb = Proc(child);
        let mut number = String::new();
        BufReader::new(stdout).read_line(&mut number).expect("read the display number");
        let display = format!(":{}", number.trim());
        let (conn, screen) = x11rb::connect(Some(&display)).expect("connect to Xvfb");
        let root = conn.setup().roots[screen].root;
        Server { conn, root, xvfb, display, dir }
    }

    /// Start ricom on this server; `log` names the file its output goes to.
    fn spawn_ricom(&self, log: &str) -> Proc {
        self.spawn_ricom_with("xrender", log)
    }

    /// As `spawn_ricom`, with the render backend named.
    fn spawn_ricom_with(&self, backend: &str, log: &str) -> Proc {
        self.spawn_ricom_configured(&format!("backend = \"{backend}\""), log)
    }

    /// As `spawn_ricom`, with these lines of configuration. What it prints on stdout goes to
    /// `log` with the extension `out`.
    fn spawn_ricom_configured(&self, extra: &str, log: &str) -> Proc {
        // One file per process: rewriting a shared one can hand the first an empty config.
        let config = self.dir.join(log).with_extension("toml");
        std::fs::write(&config, format!("background = [0.0, 0.0, 0.5]\n{extra}\n")).expect("write config");
        let out = File::create(self.dir.join(log).with_extension("out")).expect("create output file");
        let err = File::create(self.dir.join(log)).expect("create log");
        let child = Command::new(env!("CARGO_BIN_EXE_ricom"))
            .arg("--config")
            .arg(&config)
            .env("DISPLAY", &self.display)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("RUST_LOG", "info")
            .stderr(err)
            .stdout(out)
            .spawn()
            .expect("start ricom");
        Proc(child)
    }

    /// Start ricom and wait until it is compositing.
    fn ricom(&self) -> Proc {
        let ricom = self.spawn_ricom("ricom.log");
        self.wait_for_log("ricom compositing");
        ricom
    }

    fn log(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).expect("read log")
    }

    fn wait_for_log(&self, text: &str) {
        let deadline = Instant::now() + TIMEOUT;
        while !self.log("ricom.log").contains(text) {
            assert!(Instant::now() < deadline, "no {text:?} in the log:\n{}", self.log("ricom.log"));
            std::thread::sleep(POLL);
        }
    }

    /// Map a window filled with `pixel`: 32-bit ARGB if `argb`, else the root's format.
    fn show(&self, (x, y): (i16, i16), (w, h): (u16, u16), pixel: u32, argb: bool) -> Window {
        let c = &self.conn;
        let win = c.generate_id().expect("window id");
        let mut aux = CreateWindowAux::new().background_pixel(pixel).border_pixel(0);
        let (mut depth, mut visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
        if argb {
            depth = 32;
            visual = c.setup().roots[0]
                .allowed_depths
                .iter()
                .filter(|d| d.depth == depth)
                .flat_map(|d| &d.visuals)
                .find(|v| v.class == VisualClass::TRUE_COLOR)
                .expect("an ARGB visual")
                .visual_id;
            let colormap = c.generate_id().expect("colormap id");
            c.create_colormap(ColormapAlloc::NONE, colormap, self.root, visual).expect("create colormap");
            aux = aux.colormap(colormap);
        }
        c.create_window(depth, win, self.root, x, y, w, h, 0, WindowClass::INPUT_OUTPUT, visual, &aux)
            .expect("send CreateWindow")
            .check()
            .expect("create window");
        c.map_window(win).expect("map window");
        c.sync().expect("sync");
        win
    }

    /// Set a window's whole-window opacity, 0 to `u32::MAX`.
    fn set_opacity(&self, win: Window, opacity: u32) {
        let c = &self.conn;
        let atom = c.intern_atom(false, b"_NET_WM_WINDOW_OPACITY").expect("send InternAtom").reply().expect("atom").atom;
        c.change_property32(PropMode::REPLACE, win, atom, AtomEnum::CARDINAL, &[opacity]).expect("set opacity");
        c.sync().expect("sync");
    }

    /// Send one raw request line to ricom's control socket and return the reply line.
    fn request(&self, line: &str) -> String {
        let name = format!("ricom-{}.sock", self.display.trim_start_matches(':'));
        let mut socket = UnixStream::connect(self.dir.join(name)).expect("connect to ricom");
        writeln!(socket, "{line}").expect("send request");
        let mut reply = String::new();
        BufReader::new(socket).read_line(&mut reply).expect("read reply");
        reply
    }

    /// Run `command` (JSON) as a version 10 request, without an on-screen message.
    fn control(&self, command: &str) -> Response {
        let reply = self.request(&format!(r#"{{"v":10,"command":{command}}}"#));
        proto::decode(reply.as_bytes()).unwrap_or_else(|e| panic!("{command}: {e}: {reply}"))
    }

    /// The code `command` is refused with.
    fn refusal(&self, command: &str) -> ErrorCode {
        match self.control(command) {
            Response::Failed { error } => error.code,
            done @ Response::Done(_) => panic!("{command} must fail: {done:?}"),
        }
    }

    /// The state that `command` answers with.
    fn status(&self, command: &str) -> Status {
        match self.control(command) {
            Response::Done(Reply::Status(status)) => status,
            other => panic!("{command}: {other:?}"),
        }
    }

    /// Run `ricomctl` against this server: its exit code, and the JSON it printed on stdout,
    /// or on stderr if it failed.
    fn ricomctl(&self, args: &[&str]) -> (i32, serde_json::Value) {
        // Cargo names only this package's own binaries.
        let path = PathBuf::from(env!("CARGO_BIN_EXE_ricom")).with_file_name("ricomctl");
        assert!(path.is_file(), "no {}: run `cargo build --workspace` first", path.display());
        let out = Command::new(path)
            .args(args)
            // A pipe gets JSON anyway, so a call that names a format can stay as it is.
            .args((!args.contains(&"--format")).then_some("--json"))
            .env("DISPLAY", &self.display)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .output()
            .expect("run ricomctl");
        let text = if out.status.success() { &out.stdout } else { &out.stderr };
        let json = serde_json::from_slice(text).unwrap_or_else(|e| panic!("{args:?}: {e}: {out:?}"));
        (out.status.code().expect("an exit code"), json)
    }

    /// The color on the screen at `(x, y)`, as `0xRRGGBB`.
    fn pixel(&self, x: i16, y: i16) -> u32 {
        let image = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, self.root, x, y, 1, 1, u32::MAX)
            .expect("send GetImage")
            .reply()
            .expect("read the screen");
        let bytes: [u8; 4] = image.data[..4].try_into().expect("a 32-bit pixel");
        u32::from_le_bytes(bytes) & 0x00ff_ffff
    }

    fn wait_for_pixel(&self, (x, y): (i16, i16), want: u32) {
        let deadline = Instant::now() + TIMEOUT;
        while self.pixel(x, y) != want {
            assert!(Instant::now() < deadline, "want {want:06x} at {x},{y}, got {:06x}", self.pixel(x, y));
            std::thread::sleep(POLL);
        }
    }
}

#[test]
#[ignore = "needs Xvfb"]
fn transparent_window_shows_what_is_below() {
    let s = Server::start("transparent");
    let _ricom = s.ricom();
    s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    s.show((200, 200), (100, 100), CLEAR, true);
    std::thread::sleep(SETTLE);
    assert_eq!(s.pixel(250, 250), GREEN, "the window below must show through");
}

#[test]
#[ignore = "needs Xvfb"]
fn fullscreen_transparent_window_stays_composited() {
    let s = Server::start("fullscreen-transparent");
    let _ricom = s.ricom();
    s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    s.show((0, 0), SCREEN, CLEAR, true);
    std::thread::sleep(SETTLE);
    assert_eq!(s.pixel(250, 250), GREEN, "the window below must show through");
    assert!(!s.log("ricom.log").contains("fullscreen bypass"));
}

#[test]
#[ignore = "needs Xvfb"]
fn fullscreen_opaque_window_is_bypassed() {
    let s = Server::start("fullscreen-opaque");
    let _ricom = s.ricom();
    s.show((0, 0), SCREEN, GREEN, false);
    s.wait_for_log("fullscreen bypass");
}

#[test]
#[ignore = "needs Xvfb"]
fn fullscreen_window_turned_translucent_is_composited() {
    let s = Server::start("fullscreen-translucent");
    let _ricom = s.ricom();
    s.show((100, 100), (300, 300), GREEN, false);
    let top = s.show((0, 0), SCREEN, 0, false);
    s.wait_for_log("fullscreen bypass");
    s.set_opacity(top, 0); // black, now fully see-through
    s.wait_for_pixel((250, 250), GREEN);
}

#[test]
#[ignore = "needs Xvfb"]
fn out_of_range_requests_are_refused() {
    let s = Server::start("requests");
    let mut ricom = s.ricom();
    let win = s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    // Straight to the socket, past `ricomctl`'s own checks.
    let animate = format!(r#"{{"animate":{{"win":{win},"effect":"slide","params":[["dx","1e30"]]}}}}"#);
    for request in [animate.as_str(), r#"{"font":{"path":"","size":1e9}}"#] {
        let reply = s.request(request);
        assert!(reply.contains("wants a number"), "{request}: {reply}");
    }
    assert!(ricom.is_running());
}

#[test]
#[ignore = "needs Xvfb"]
fn refusals_carry_a_code() {
    let s = Server::start("refusals");
    let _ricom = s.spawn_ricom_configured("backend = \"xrender\"\n[osd]\nenabled = false", "ricom.log");
    s.wait_for_log("ricom compositing");
    let win = s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    let animate = |effect: &str, params: &str| format!(r#"{{"animate":{{"win":{win},"effect":"{effect}","params":[{params}]}}}}"#);
    for (command, code) in [
        (r#"{"inspect":{"win":1}}"#, ErrorCode::NotFound),
        (r#"{"animate":{"win":1,"effect":"slide"}}"#, ErrorCode::NotFound),
        (&animate("slide", r#"["dx","1e30"]"#), ErrorCode::InvalidArgument),
        (&animate("dance", ""), ErrorCode::InvalidArgument),
        // XRender has no shaders.
        (&animate("spin", ""), ErrorCode::Unavailable),
        (r#"{"set_anim":{"category":"focus","effect":"spin"}}"#, ErrorCode::Unavailable),
        (r#"{"set_anim":{"category":"lunch","effect":"pop"}}"#, ErrorCode::InvalidArgument),
        (r#"{"notify":{"text":"hi"}}"#, ErrorCode::Unavailable),
        (r#""dance""#, ErrorCode::BadRequest),
    ] {
        assert_eq!(s.refusal(command), code, "{command}");
    }
    // Past the size limit it is not read to its end, but still answered in its own form.
    let long = format!(r#"{{"notify":{{"text":"{}"}}}}"#, "x".repeat(66_000));
    assert_eq!(s.refusal(&long), ErrorCode::BadRequest);
    assert!(s.request(&long).starts_with("{\"error\":\"read: "));
    // An older `ricomctl` still gets text.
    assert_eq!(s.request(r#"{"inspect":{"win":1}}"#), "{\"error\":\"no such window 0x1\"}\n");
}

#[test]
#[ignore = "needs Xvfb"]
fn reading_shows_nothing_on_screen_unless_asked() {
    let s = Server::start("quiet-reads");
    let _ricom = s.ricom();
    let win = s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    let inspect = format!(r#"{{"inspect":{{"win":{win}}}}}"#);
    for command in [r#""ping""#, r#""version""#, r#""list""#, &inspect, r#"{"fps":{"enable":true}}"#] {
        assert!(matches!(s.control(command), Response::Done(_)), "{command}");
        assert!(!s.status(r#""status""#).osd_visible, "{command} must not show a message");
    }
    // The same command shows one when asked to, and as a version 9 request.
    s.request(r#"{"v":10,"toast":true,"command":"list"}"#);
    assert!(s.status(r#""status""#).osd_visible, "a requested message must show");
}

#[test]
#[ignore = "needs Xvfb"]
fn version_9_requests_and_notifications_show_on_screen() {
    let s = Server::start("loud");
    let _ricom = s.ricom();
    s.request(r#"{"notify":{"text":"hi","timeout_ms":60000}}"#);
    assert!(s.status(r#""status""#).osd_visible);
    drop(_ricom);
    let _ricom = s.ricom();
    assert!(s.request(r#""ping""#).contains("control v10"));
    assert!(s.status(r#""status""#).osd_visible);
}

#[test]
#[ignore = "needs Xvfb"]
fn fps_hud_can_be_set_repeatedly() {
    let s = Server::start("fps");
    let _ricom = s.ricom();
    for on in [true, true, false, false] {
        assert_eq!(s.status(&format!(r#"{{"fps":{{"enable":{on}}}}}"#)).fps_visible, on);
    }
    assert!(s.status(r#"{"fps":{}}"#).fps_visible, "without a state it flips");
    assert_eq!(s.request(r#""fps_toggle""#), "\"ok\"\n");
    assert!(!s.status(r#""status""#).fps_visible);
}

#[test]
#[ignore = "needs Xvfb and a font"]
fn ricomctl_reads_and_changes_a_running_ricom() {
    let s = Server::start("ricomctl");
    let mut ricom = s.ricom();
    let id = s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    let data = |args: &[&str]| {
        let (exit, json) = s.ricomctl(args);
        assert_eq!(exit, 0, "{args:?}: {json}");
        json["data"].clone()
    };
    let id_text = format!("{id:#x}");
    let ours = |w: &serde_json::Value| w["id"] == id && w["width"] == 300 && w["mapped"] == true;
    assert!(data(&["window", "list"]).as_array().expect("a list").iter().any(ours));
    assert_eq!(data(&["window", "get", &id_text])["transitions"].as_array().expect("a list").len(), 6);
    assert_eq!(data(&["compositor", "get"])["protocol"], proto::PROTOCOL_VERSION);
    assert!(!s.status(r#""status""#).osd_visible, "reading must not show a message");

    // Twice each: a repeated change is no error and changes nothing more.
    for _ in 0..2 {
        assert_eq!(data(&["hud", "update", "--visible", "on", "--auto-move", "on"])["hud_visible"], true);
        assert!(s.status(r#""status""#).fps_auto_move);
        assert_eq!(data(&["bypass", "update", "off"])["bypass_allowed"], false);
        let slide = data(&["transition", "update", "open", "slide", "duration=0.5"]);
        // ricom names a preset with parameters after the block it is made of.
        assert_eq!((&slide["event"], &slide["effect"]), (&"open".into(), &"translate".into()), "{slide}");
        assert_eq!(slide["params"]["duration"], 0.5);
        let font = data(&["font", "update", test_font().to_str().expect("UTF-8"), "--size", "1.2"]);
        assert_eq!((&font["font_loaded"], &font["font_size"]), (&true.into(), &1.2.into()));
        assert_eq!(data(&["config", "apply"])["applied"], true);
        assert!(s.status(r#""status""#).unredir, "applying the configuration undoes the change");
    }
    data(&["window", "animate", &id_text, "slide"]);
    data(&["notification", "create", "hi", "--seconds", "60"]);
    assert!(s.status(r#""status""#).osd_visible);

    for (args, exit) in [
        (&["window", "get", "1"][..], 3),
        (&["font", "update", "/nonexistent.ttf"], 3),
        (&["window", "animate", &id_text, "spin"], 9), // XRender has no shaders
        (&["window", "animate", &id_text, "slide", "amplitude=1"], 2),
    ] {
        let (got, json) = s.ricomctl(args);
        assert_eq!(got, exit, "{args:?}: {json}");
    }

    // A broken configuration is reported, and the running one stays.
    let before = s.status(r#""status""#);
    std::fs::write(s.dir.join("ricom.toml"), "unredir = false\nbackground = 3\n").expect("write config");
    let (exit, json) = s.ricomctl(&["config", "apply"]);
    assert_eq!((exit, &json["error"]["code"]), (1, &"INVALID_CONFIG".into()), "{json}");
    assert_eq!(s.request(r#""reload""#), "\"ok\"\n", "version 9 keeps its reply");
    assert_eq!(s.status(r#""status""#).unredir, before.unredir);

    assert_eq!(data(&["compositor", "quit", "--yes"])["was_running"], true);
    let deadline = Instant::now() + TIMEOUT;
    while ricom.is_running() {
        assert!(Instant::now() < deadline, "ricom must exit");
        std::thread::sleep(POLL);
    }
    assert_eq!(data(&["compositor", "quit", "--yes"])["was_running"], false);
    assert_eq!(s.ricomctl(&["window", "list"]).0, 6);
}

/// Whoever retries a command must not make things worse, and a dry run must do nothing.
#[test]
#[ignore = "needs Xvfb and a font"]
fn repeating_an_idempotent_command_changes_nothing_more() {
    let s = Server::start("repeat");
    let _ricom = s.ricom();
    let data = |args: &[&str]| {
        let (exit, json) = s.ricomctl(args);
        assert_eq!(exit, 0, "{args:?}: {json}");
        json["data"].clone()
    };
    let state = || (s.status(r#""status""#), s.request(r#"{"v":10,"command":"get_anim"}"#));
    let font = test_font();
    // Each one changes something the first time; the last undoes them all.
    let commands: [&[&str]; 9] = [
        &["hud", "update", "--visible", "on"],
        &["hud", "update", "--auto-move", "off"],
        &["bypass", "update", "off"],
        &["transition", "update", "close", "slide", "duration=0.5"],
        &["transition", "update", "open", "none"],
        &["font", "update", font.to_str().expect("UTF-8"), "--size", "1.7"],
        &["bypass", "update", "on"],
        &["hud", "update", "--visible", "off"],
        &["config", "apply"],
    ];
    for args in commands {
        let before = state();
        assert_eq!(data(&[args, &["--dry-run"]].concat())["idempotent"], true, "{args:?}");
        assert_eq!(state(), before, "a dry run of {args:?} must change nothing");
        let first = data(args);
        let after = state();
        assert_ne!(after, before, "{args:?} must do something");
        assert_eq!(data(args), first, "{args:?}");
        assert_eq!(state(), after, "{args:?} again must change nothing more");
    }
    // The others say so.
    for args in [&["hud", "update", "--visible", "toggle"][..], &["notification", "create", "hi"]] {
        assert_eq!(data(&[args, &["--dry-run"]].concat())["idempotent"], false, "{args:?}");
    }
}

/// What the notes in `ricomctl`'s `spec.rs` say about how long a change lasts.
#[test]
#[ignore = "needs Xvfb"]
fn ricomctl_changes_last_as_long_as_the_help_says() {
    let s = Server::start("lasting");
    let _ricom = s.ricom();
    let state = || s.ricomctl(&["compositor", "get"]).1["data"].clone();
    let before = state();
    for args in [&["hud", "update", "--visible", "toggle", "--auto-move", "toggle"][..], &["bypass", "update", "toggle"]] {
        assert_eq!(s.ricomctl(args).0, 0, "{args:?}");
    }
    let changed = state();
    for field in ["hud_visible", "hud_auto_move", "bypass_allowed"] {
        assert_ne!(changed[field], before[field], "{field}");
    }
    assert_eq!(s.ricomctl(&["config", "apply"]).0, 0);
    let after = state();
    assert_eq!(after["hud_visible"], changed["hud_visible"], "applying the configuration leaves the HUD alone");
    assert_eq!(after["hud_auto_move"], before["hud_auto_move"]);
    assert_eq!(after["bypass_allowed"], before["bypass_allowed"]);
}

/// The examples in the help must work, and what they print must follow the schema.
#[test]
#[ignore = "needs Xvfb and a font"]
fn ricomctl_examples_run_and_follow_their_schema() {
    let s = Server::start("examples");
    let _ricom = s.ricom();
    let id = s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
    let (_, schema) = s.ricomctl(&["schema"]);
    let mut commands = schema["commands"].as_array().expect("a list").clone();
    // The one that ends ricom goes last.
    commands.sort_by_key(|c| c["destructive"].as_bool());
    let font = test_font();
    for command in &commands {
        for example in command["examples"].as_array().expect("a list") {
            let text = example["command"].as_str().expect("a command");
            // Only the examples with a message quote anything: one argument each.
            let mut args: Vec<String> = Vec::new();
            for (i, part) in text.split('"').enumerate() {
                if i % 2 == 1 { args.push(part.into()) } else { args.extend(part.split_whitespace().map(String::from)) }
            }
            for arg in &mut args {
                match arg.as_str() {
                    "0x1a00007" => *arg = format!("{id:#x}"),
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf" => *arg = font.to_str().expect("UTF-8").into(),
                    _ => {}
                }
            }
            // `s.ricomctl` adds it.
            args.retain(|a| a != "--json");
            let args: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
            let (exit, answer) = s.ricomctl(&args);
            assert_eq!(exit, example["expected_exit_code"], "{text}: {answer}");
            if args.contains(&"--format") {
                let tools = answer.as_array().unwrap_or_else(|| panic!("{text}: {answer}"));
                assert!(!tools.is_empty() && tools.iter().all(|t| t["name"].is_string() && t["input_schema"].is_object()));
                continue;
            }
            let fields = args.iter().position(|a| *a == "--fields").map(|at| args[at + 1]);
            let kind = match fields {
                Some(_) => "fields_output_schema",
                None if args.contains(&"--dry-run") => "dry_run_output_schema",
                None => "output_schema",
            };
            let mut want = command[kind].clone();
            assert!(want.is_object(), "{text}: no {kind}");
            if let Some(fields) = fields {
                let data = &answer["data"];
                let records = data.as_array().map_or_else(|| vec![data], |list| list.iter().collect());
                for record in records {
                    let mut keys: Vec<_> = record.as_object().expect("a record").keys().map(String::as_str).collect();
                    let mut named: Vec<_> = fields.split(',').collect();
                    named.sort_unstable();
                    keys.sort_unstable();
                    assert_eq!(keys, named, "{text}");
                }
            }
            want["$defs"] = schema["$defs"].clone();
            if let Err(e) = jsonschema::validate(&want, &answer) {
                panic!("{text}: {e}: {answer}");
            }
        }
    }
}

/// A usable font: `RICOM_TEST_FONT`, else where Debian's `fonts-dejavu-core` puts one.
fn test_font() -> PathBuf {
    let path = std::env::var_os("RICOM_TEST_FONT")
        .map_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(), PathBuf::from);
    assert!(path.is_file(), "no font at {}: set RICOM_TEST_FONT to a .ttf file", path.display());
    path
}

#[test]
#[ignore = "needs Xvfb and a font"]
fn font_that_cannot_be_used_keeps_the_current_one() {
    let s = Server::start("font");
    let mut ricom = s.ricom();
    let font = |path: &std::path::Path, size: &str| format!(r#"{{"font":{{"path":{path:?},"size":{size}}}}}"#);
    // Deleted once loaded, so keeping it cannot mean reading it again.
    let good = s.dir.join("good.ttf");
    std::fs::copy(test_font(), &good).expect("copy the font");
    assert!(matches!(s.control(&font(&good, "1.5")), Response::Done(Reply::Text(_))));

    std::fs::remove_file(&good).expect("delete the font");
    let garbage = s.dir.join("garbage.ttf");
    std::fs::write(&garbage, "not a font").expect("write garbage");
    // Reading it to its end would never finish.
    let device = PathBuf::from("/dev/zero");
    for (path, code) in [
        (s.dir.join("missing.ttf"), ErrorCode::NotFound),
        (garbage, ErrorCode::InvalidArgument),
        (s.dir.clone(), ErrorCode::InvalidArgument),
        (device, ErrorCode::InvalidArgument),
    ] {
        assert_eq!(s.refusal(&font(&path, "3.0")), code, "{}", path.display());
        let now = s.status(r#""status""#);
        assert!(now.font_loaded, "text must still work after {}", path.display());
        assert_eq!((now.font_path.as_str(), now.font_size), (good.to_str().expect("UTF-8 path"), 1.5));
    }
    assert!(ricom.is_running());

    s.control(&font("".as_ref(), "null"));
    assert!(!s.status(r#""status""#).font_loaded, "an empty path turns text off");
}

#[test]
#[ignore = "needs Xvfb and a font"]
fn font_change_redraws_text_already_on_screen() {
    let s = Server::start("font-redraw");
    let _ricom = s.ricom();
    let screen = || {
        let (w, h) = SCREEN;
        s.conn.get_image(ImageFormat::Z_PIXMAP, s.root, 0, 0, w, h, u32::MAX).expect("send").reply().expect("image").data
    };
    let font = |size: &str| format!(r#"{{"font":{{"path":{:?},"size":{size}}}}}"#, test_font());
    let blank = screen();
    s.control(&font("1.0"));
    s.control(r#"{"fps":{"enable":true}}"#);
    std::thread::sleep(SETTLE);
    let small = screen();
    assert!(small != blank, "the HUD must show");
    std::thread::sleep(SETTLE);
    assert!(screen() == small, "nothing else may redraw the idle screen");

    // No message is shown and nothing else changes, so the command itself must redraw.
    s.control(&font("2.0"));
    let deadline = Instant::now() + TIMEOUT;
    while screen() == small {
        assert!(Instant::now() < deadline, "the HUD still shows the old font");
        std::thread::sleep(POLL);
    }
}

#[test]
#[ignore = "needs Xvfb"]
fn logs_go_to_stderr_without_color() {
    let s = Server::start("logs");
    let _ricom = s.ricom();
    assert_eq!(s.log("ricom.out"), "");
    assert!(!s.log("ricom.log").contains('\u{1b}'), "{}", s.log("ricom.log"));
}

#[test]
#[ignore = "needs Xvfb"]
fn second_instance_refuses_to_start() {
    let s = Server::start("second");
    let mut first = s.ricom();
    let mut second = s.spawn_ricom("second.log");
    let status = second.exit_status().expect("the second instance must exit");
    assert!(!status.success());
    assert!(s.log("second.log").contains("already running"), "{}", s.log("second.log"));
    assert!(first.is_running(), "the first instance must be left alone");
}

#[test]
#[ignore = "needs Xvfb"]
fn of_two_starting_together_one_refuses() {
    let s = Server::start("together");
    let mut pair = [("a.log", s.spawn_ricom("a.log")), ("b.log", s.spawn_ricom("b.log"))];
    let deadline = Instant::now() + TIMEOUT;
    while pair.iter_mut().all(|(_, p)| p.is_running()) {
        assert!(Instant::now() < deadline, "both are still running");
        std::thread::sleep(POLL);
    }
    std::thread::sleep(SETTLE);
    let mut losers = Vec::new();
    for (log, p) in &mut pair {
        if !p.is_running() {
            losers.push(*log);
        }
    }
    assert_eq!(losers.len(), 1, "exactly one must refuse");
    // Refused at the door, rather than started and then displaced.
    assert!(s.log(losers[0]).contains("already running"), "{}", s.log(losers[0]));
}

#[test]
#[ignore = "needs Xvfb"]
fn exits_when_another_compositor_takes_over() {
    let s = Server::start("takeover");
    let mut ricom = s.ricom();
    let atom = s.conn.intern_atom(false, b"_NET_WM_CM_S0").expect("send InternAtom").reply().expect("atom").atom;
    let owner = s.conn.generate_id().expect("window id");
    s.conn
        .create_window(0, owner, s.root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())
        .expect("create owner");
    s.conn.set_selection_owner(owner, atom, x11rb::CURRENT_TIME).expect("take the selection");
    s.conn.sync().expect("sync");
    assert!(!ricom.exit_status().expect("ricom must exit").success());
    // A property round trip proves the server outlived it.
    s.conn.get_property(false, s.root, atom, AtomEnum::ANY, 0, 0).expect("send").reply().expect("server is up");
}

#[test]
#[ignore = "needs Xvfb"]
fn exits_when_the_x_server_goes_away() {
    let mut s = Server::start("server-gone");
    let mut ricom = s.ricom();
    s.xvfb.0.kill().expect("kill Xvfb");
    assert!(!ricom.exit_status().expect("ricom must exit").success());
    let log = s.log("ricom.log");
    assert!(log.contains("lost the X connection"), "{log}");
    assert!(log.lines().count() < 100, "must not flood the log: {} lines", log.lines().count());
}

#[test]
#[ignore = "needs Xvfb and EGL"]
fn gl_backend_draws_windows_or_refuses() {
    let s = Server::start("gl-draws");
    let mut ricom = s.spawn_ricom_with("gl", "ricom.log");
    let deadline = Instant::now() + TIMEOUT;
    while ricom.is_running() && !s.log("ricom.log").contains("ricom compositing") {
        assert!(Instant::now() < deadline, "neither started nor refused:\n{}", s.log("ricom.log"));
        std::thread::sleep(POLL);
    }
    if !ricom.is_running() {
        // Mesa's software renderer cannot make images of pixmaps. Starting anyway would leave
        // the screen without any windows.
        let log = s.log("ricom.log");
        return assert!(log.contains("lacks EGL_KHR_image_pixmap"), "{log}");
    }
    s.show((100, 100), (300, 300), GREEN, false);
    s.wait_for_pixel((250, 250), GREEN);
}

#[test]
#[ignore = "needs Xvfb and EGL"]
fn gl_display_is_x11_whatever_egl_platform_says() {
    let s = Server::start("gl-platform");
    let out = Command::new(env!("CARGO_BIN_EXE_ricom"))
        .arg("--gl-check")
        .env("DISPLAY", &s.display)
        // Makes `eglGetDisplay` read an Xlib display as a Wayland one.
        .env("EGL_PLATFORM", "wayland")
        .output()
        .expect("run ricom");
    assert!(out.status.success(), "{}: {}", out.status, String::from_utf8_lossy(&out.stderr));
}

/// Set in the child process of `gl_backends_can_share_a_thread`.
const CHILD: &str = "RICOM_TEST_CHILD";

#[test]
#[ignore = "needs Xvfb, EGL and a font"]
fn gl_backends_can_share_a_thread() {
    // The backend finds its server through `$DISPLAY`, which cannot be set safely in a process
    // that runs tests on several threads. So run this same test again in a process of its own.
    if std::env::var_os(CHILD).is_some() {
        return two_gl_backends();
    }
    let s = Server::start("gl-two");
    let out = Command::new(std::env::current_exe().expect("own path"))
        .args(["gl_backends_can_share_a_thread", "--exact", "--ignored", "--nocapture"])
        .env("DISPLAY", &s.display)
        .env(CHILD, "1")
        .output()
        .expect("run the child");
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 passed"), "the child must have run the test: {text}");
}

/// Every backend must draw to its own window, whatever else used GL on the thread before.
fn two_gl_backends() {
    const RED: u32 = 0x00ff_0000;
    const BLUE: u32 = 0x0000_00ff;
    let (conn, screen) = x11rb::connect(None).expect("connect");
    let root = &conn.setup().roots[screen];
    let windows = [0, 100].map(|x| {
        let win = conn.generate_id().expect("window id");
        let aux = CreateWindowAux::new();
        conn.create_window(0, win, root.root, x, 0, 100, 100, 0, WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT, &aux)
            .expect("create window");
        conn.map_window(win).expect("map window");
        win
    });
    conn.sync().expect("sync");
    let open = |win| {
        let params = backend_gl::RenderParams { background: [0.0, 0.0, 1.0], ..Default::default() };
        backend_gl::GlBackend::new(win, root.root_visual, params).expect("open a GL backend")
    };
    let shows = |win: Window, want: u32| {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let image = conn.get_image(ImageFormat::Z_PIXMAP, win, 50, 50, 1, 1, u32::MAX).expect("send").reply().expect("image");
            let got = u32::from_le_bytes(image.data[..4].try_into().expect("a 32-bit pixel")) & 0x00ff_ffff;
            if got == want {
                return;
            }
            assert!(Instant::now() < deadline, "want {want:06x}, got {got:06x}");
            std::thread::sleep(POLL);
        }
    };

    let mut first = open(windows[0]);
    let second = open(windows[1]);
    first.clear_present(1.0, 0.0, 0.0, 1.0).expect("draw with the first");
    second.clear_present(0.0, 1.0, 0.0, 1.0).expect("draw with the second");
    shows(windows[0], RED);
    shows(windows[1], GREEN);

    let font = test_font();
    first.set_font(font.to_str().expect("UTF-8 path"), 1.0).expect("load a font");
    first.set_font("/dev/null", 1.0).expect_err("an empty file is no font");
    assert!(first.has_text(), "the current font must stay");
    first.set_font("", 1.0).expect("turn text off");
    assert!(!first.has_text());

    drop(second);
    first.clear_present(0.0, 1.0, 0.0, 1.0).expect("draw after another backend is gone");
    shows(windows[0], GREEN);

    backend_gl::first_light().expect("GL check");
    let screen = backend_gl::Rect::from_xywh(0, 0, 100, 100);
    first.present_windows(&[], 100, 100, None, None, &[screen]).expect("composite after a GL check");
    shows(windows[0], BLUE);
}
