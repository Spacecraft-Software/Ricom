//! Tests of the pure parts: no socket, environment or terminal.

use std::path::PathBuf;

use serde_json::json;

use super::*;
use cli::Switch;
use record::{Compositor, Transition, Window};

fn parse(args: &[&str]) -> Result<Cli, Error> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let all = std::iter::once("ricomctl".to_string()).chain(args.iter().cloned());
    cli::parse(all).map_err(|e| Error::from_clap(&e, &args))
}

fn action(args: &[&str]) -> Action {
    parse(args).and_then(|c| Action::try_from(c.noun)).unwrap_or_else(|e| panic!("{args:?}: {e:?}"))
}

fn refusal(args: &[&str]) -> Error {
    match parse(args).and_then(|c| Action::try_from(c.noun)) {
        Ok(action) => panic!("{args:?} was accepted: {action:?}"),
        Err(e) => e,
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// Every command, in its new words and its old ones.
fn commands() -> Vec<(&'static [&'static str], &'static [&'static str], Action)> {
    let hud = |visible, auto_move| Action::HudUpdate { visible, auto_move };
    vec![
        (&["compositor", "get"], &["ping"], Action::CompositorGet { toast: false }),
        (&["compositor", "quit"], &["quit"], Action::CompositorQuit),
        (&["config", "apply"], &["reload"], Action::ConfigApply),
        (&["window", "list"], &["list"], Action::WindowList),
        (&["window", "get", "0x1a00007"], &["inspect", "27262983"], Action::WindowGet(0x1a00007)),
        (
            &["window", "animate", "0x1", "ripple", "amplitude=0.1", "duration=3"],
            &["animate", "1", "ripple", "amplitude=0.1", "duration=3"],
            Action::WindowAnimate { id: 1, effect: "ripple".into(), params: pairs(&[("amplitude", "0.1"), ("duration", "3")]) },
        ),
        (&["transition", "list"], &["get"], Action::TransitionList),
        (
            &["transition", "update", "close", "drain", "turns=-3"],
            &["set", "close", "drain", "turns=-3"],
            Action::TransitionUpdate { event: "close".into(), effect: "drain".into(), params: pairs(&[("turns", "-3")]) },
        ),
        (&["hud", "update", "--visible", "toggle"], &["fps", "toggle"], hud(Some(Switch::Toggle), None)),
        (&["hud", "update", "--auto-move", "toggle"], &["fps", "auto"], hud(None, Some(Switch::Toggle))),
        (&["hud", "update", "--auto-move", "off"], &["fps", "auto", "off"], hud(None, Some(Switch::Off))),
        (&["bypass", "update", "on"], &["unredir", "on"], Action::BypassUpdate(Switch::On)),
        (&["font", "update", "/x y.ttf"], &["font", "/x y.ttf"], Action::FontUpdate { path: "/x y.ttf".into(), size: None }),
        (
            &["font", "update", "/x.ttf", "--size", "1.5"],
            &["font", "/x.ttf", "1.5"],
            Action::FontUpdate { path: "/x.ttf".into(), size: Some(1.5) },
        ),
        (
            &["notification", "create", "it's a\nb", "--seconds", "3"],
            &["notify", "it's a\nb", "3"],
            Action::NotificationCreate { text: "it's a\nb".into(), seconds: Some(3.0) },
        ),
        (&["effect", "list"], &["effects"], Action::EffectList),
    ]
}

#[test]
fn old_and_new_words_mean_the_same() {
    for (new, old, want) in commands() {
        assert_eq!(action(new), want, "{new:?}");
        assert_eq!(action(old), want, "{old:?}");
    }
    // Its purpose is the message on the screen.
    assert_eq!(action(&["version"]), Action::CompositorGet { toast: true });
    // A file that has the name of the verb is still reachable.
    assert_eq!(action(&["font", "./update"]), Action::FontUpdate { path: "./update".into(), size: None });
}

/// `metadata.command` and hints name the new words, quoted so that they can be run again.
#[test]
fn command_text_parses_back() {
    for (new, _, want) in commands() {
        let text = want.command();
        assert!(text.starts_with(&format!("ricomctl {} {}", new[0], new[1])), "{text}");
        let words = unquote(&text);
        let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
        assert_eq!(action(&words), want, "{text}");
    }
}

/// Split as a POSIX shell would, for what `quote` writes.
fn unquote(text: &str) -> Vec<String> {
    let (mut words, mut word, mut inside) = (Vec::new(), String::new(), false);
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => inside = !inside,
            '\\' if !inside => word.extend(chars.next()),
            ' ' if !inside => words.push(std::mem::take(&mut word)),
            c => word.push(c),
        }
    }
    words.push(word);
    words
}

#[test]
fn global_options_go_anywhere() {
    for args in [
        &["--json", "--socket", "/tmp/x.sock", "window", "list"][..],
        &["window", "list", "--socket", "/tmp/x.sock", "--json"],
        &["window", "--json", "list", "--socket=/tmp/x.sock"],
        &["--json", "list", "--socket", "/tmp/x.sock"],
    ] {
        let global = parse(args).expect("a valid command").global;
        assert!(global.json, "{args:?}");
        assert_eq!(global.socket, Some(PathBuf::from("/tmp/x.sock")), "{args:?}");
    }
    let fields = parse(&["window", "list", "--fields", "id,title"]).expect("a valid command").global.fields;
    assert_eq!(fields, ["id", "title"]);
}

#[test]
fn contradicting_options_are_refused_across_the_command() {
    for args in [
        &["--quiet", "window", "list", "--verbose"][..],
        &["--json", "window", "list", "--format", "csv"],
        &["--no-color", "list", "--color", "always"],
        &["--accessible", "list", "--no-accessible"],
        &["-0", "list", "--json"],
    ] {
        let e = check(&parse(args).expect("each option alone is valid").global).expect_err("must be refused");
        assert_eq!(e.code, Code::InvalidArgument, "{args:?}");
    }
    assert_eq!(check(&parse(&["--json", "list", "--format", "json"]).expect("valid").global), Ok(()));
}

#[test]
fn wrong_usage_exits_2_with_a_next_step() {
    for (args, code, hint) in [
        (&[][..], Code::MissingArgument, "ricomctl --help"),
        (&["window"], Code::MissingArgument, "ricomctl window --help"),
        (&["fps"], Code::MissingArgument, "ricomctl fps --help"),
        (&["window", "get"], Code::MissingArgument, "ricomctl window get <WINDOW>"),
        (&["font"], Code::MissingArgument, "ricomctl font update <PATH>"),
        (&["bogus"], Code::InvalidArgument, "ricomctl --help"),
        (&["window", "bogus"], Code::InvalidArgument, "ricomctl window --help"),
        (&["window", "get", "zz"], Code::InvalidArgument, "ricomctl window get --help"),
        (&["window", "list", "extra"], Code::InvalidArgument, "ricomctl window list --help"),
        (&["window", "list", "--format", "explore"], Code::InvalidArgument, "ricomctl window list --help"),
    ] {
        let e = refusal(args);
        assert_eq!((e.code, e.hint.as_str(), e.code.exit()), (code, hint, 2), "{args:?}: {}", e.message);
        assert!(!e.message.is_empty() && !e.message.contains(char::is_control), "{args:?}: {:?}", e.message);
    }
    for args in [&["hud", "update"][..], &["notify"], &["animate", "0x1"], &["set", "close"], &["unredir"]] {
        assert_eq!(refusal(args).code, Code::MissingArgument, "{args:?}");
    }
}

#[test]
fn values_out_of_range_are_refused() {
    for args in [
        &["notify", "x", "NaN"][..],
        &["notify", "x", "-5"],
        &["notify", "x", "1e12"],
        &["font", "/x.ttf", "NaN"],
        &["font", "/x.ttf", "0"],
        &["font", "update", "/x.ttf", "--size", "1e9"],
        &["animate", "0x1", "slide", "dx=1e30"],
        &["animate", "0x1", "spin", "duration=NaN"],
        &["animate", "0x1", "dance"],
        &["animate", "0x1ffffffff", "spin"],
        &["set", "open", "pop", "from=-1"],
        &["set", "lunch", "pop"],
        &["set", "close", "drain", "notakv"],
        &["set", "close", "drain", "turns=1", "depth=1", "turns=2"],
        &["animate", "1", "slide", "dx=10", "dx=100"],
        &["unredir", "nope"],
        &["fps", "auto", "nope"],
    ] {
        assert_eq!(refusal(args).code, Code::InvalidArgument, "{args:?}");
    }
}

/// Every text has a longest form: that one is accepted, and one more is not.
#[test]
fn lengths_are_bounded() {
    let long = |n| "x".repeat(n);
    let accepted = |args: &[&str]| parse(args).map(|_| ()).map_err(|e| e.code);
    let cases: [(&[&str], usize); 4] = [
        (&["notify"], limits::TEXT),
        (&["font", "update"], limits::PATH),
        (&["transition", "update", "open"], limits::WORD),
        (&["list", "--socket"], limits::SOCKET_PATH),
    ];
    for (args, max) in cases {
        assert_eq!(accepted(&[args, &[&long(max)]].concat()), Ok(()), "{args:?}");
        assert_eq!(accepted(&[args, &[&long(max + 1)]].concat()), Err(Code::InvalidArgument), "{args:?}");
    }
    let edge = |n| format!("edge={}", long(n - 5));
    assert_eq!(accepted(&["animate", "1", "slide", &edge(limits::WORD)]), Ok(()));
    assert_eq!(accepted(&["animate", "1", "slide", &edge(limits::WORD + 1)]), Err(Code::InvalidArgument));
    let many = |n| [vec!["animate", "1", "slide"], vec!["dx=1"; n]].concat();
    assert_eq!(accepted(&many(limits::PARAMS)), Ok(()));
    assert_eq!(accepted(&many(limits::PARAMS + 1)), Err(Code::InvalidArgument));
}

#[test]
fn plans_cover_every_change() {
    for (new, _, action) in commands() {
        let Some(plan) = plan::plan(&action) else {
            assert!(matches!(new[1], "get" | "list"), "{new:?} needs a plan");
            continue;
        };
        assert!(!matches!(new[1], "get" | "list"), "{new:?} changes nothing");
        assert!(!plan.actions.is_empty() && plan.summary.starts_with("would "), "{plan:?}");
        let keys: Vec<_> = json!(plan).as_object().expect("a record").keys().cloned().collect();
        assert_eq!(keys, plan::FIELDS);
        let repeats = !new.contains(&"toggle") && !matches!(new[1], "animate" | "create");
        assert_eq!(plan.idempotent, repeats, "{new:?}");
    }
    let both = plan::plan(&action(&["hud", "update", "--visible", "on", "--auto-move", "off"])).expect("a plan");
    assert_eq!(both.summary, "would turn on the HUD and turn off its moving by itself");
    assert_eq!(both.actions.len(), 2);
}

#[test]
fn messages_stay_on_one_safe_line() {
    let toml = "parsing config /x: TOML parse error at line 3, column 5\n  |\n3 | foo = \x1b[31m\n  |     ^\nstring values must be quoted\n";
    let e = Error::usage(toml, "ricomctl --help");
    assert_eq!(e.message, "parsing config /x: TOML parse error at line 3, column 5 string values must be quoted");
    assert_eq!(Error::usage("a\x1b[31mb", "").message, "a\u{fffd}[31mb");
}

#[test]
fn mode_follows_flag_then_agent_then_terminal() {
    let none: &[(&str, &str)] = &[];
    let json = Mode::Machine(Format::Json);
    for (format, color, env, tty, want) in [
        (None, None, none, true, Mode::Human),
        (None, None, none, false, json),
        (Some(Format::Csv), None, &[("AI_AGENT", "1")][..], true, Mode::Machine(Format::Csv)),
        // Agents describe themselves; the value is not 1.
        (None, None, &[("AI_AGENT", "claude-code_2-1-218_agent")], true, json),
        (None, None, &[("AGENT", "x")], true, json),
        (None, None, &[("CI", "true")], true, json),
        (None, None, &[("CI", "false")], true, Mode::Human),
        (None, None, &[("AI_AGENT", "")], true, Mode::Human),
        (None, None, &[("CLAUDECODE", "1")], true, Mode::Human),
        (None, Some(When::Always), none, false, Mode::Human),
        (None, Some(When::Never), &[("FORCE_COLOR", "1")], false, json),
        (None, None, &[("FORCE_COLOR", "1")], false, Mode::Human),
        (None, Some(When::Always), &[("AI_AGENT", "x")], false, json),
    ] {
        assert_eq!(mode::mode(format, color, &lookup(env), tty), want, "{format:?} {color:?} {env:?} {tty}");
    }
}

fn lookup<'a>(env: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    |name| env.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
}

#[test]
fn color_precedence() {
    for (when, env, tty, want) in [
        (None, &[][..], true, true),
        (None, &[], false, false),
        (None, &[("NO_COLOR", "1")], true, false),
        (None, &[("NO_COLOR", "")], true, true),
        (None, &[("NO_COLOR", "1"), ("FORCE_COLOR", "1")], false, true),
        (Some(When::Always), &[("NO_COLOR", "1")], false, true),
        (Some(When::Never), &[("FORCE_COLOR", "1")], true, false),
        (None, &[("TERM", "dumb")], true, false),
        (None, &[("CLICOLOR", "0")], true, false),
    ] {
        assert_eq!(mode::color(when, &lookup(env), tty), want, "{when:?} {env:?} {tty}");
    }
}

#[test]
fn accessible_mode_precedence() {
    let on = |args: &[&str], env: &[(&str, &str)]| {
        mode::accessible(&parse(args).expect("a valid command").global, &lookup(env)).0
    };
    assert!(!on(&["list"], &[]));
    assert!(on(&["list", "--accessible"], &[("SPACECRAFT_A11Y", "0")]));
    assert!(!on(&["list", "--no-accessible"], &[("SPACECRAFT_A11Y", "1")]));
    assert!(on(&["list"], &[("SPACECRAFT_A11Y", "1")]));
    assert!(!on(&["list"], &[("SPACECRAFT_A11Y", "0"), ("TERM", "dumb")]));
    assert!(on(&["list"], &[("TERM", "dumb")]));
    assert!(on(&["list"], &[("GTK_MODULES", "gail:atk-bridge")]));
    assert!(!on(&["list"], &[("NO_COLOR", "1")]));
}

fn window(title: &str) -> Window {
    Window::from(proto::WinInfo {
        id: 0x1a00007,
        class: "kitty".into(),
        instance: "kitty".into(),
        window_type: "normal".into(),
        title: title.into(),
        mapped: true,
        x: 1,
        y: -2,
        width: 640,
        height: 480,
        opacity: 0.9,
        closing: false,
        anim: Some(Box::default()),
    })
}

fn status() -> Compositor {
    Compositor::from(proto::Status {
        version: "0.1.0".into(),
        build: String::new(),
        protocol: 10,
        fps_visible: true,
        fps_auto_move: false,
        unredir: true,
        compositing: true,
        font_path: "/x.ttf".into(),
        font_size: 1.2,
        font_loaded: true,
        osd_enabled: true,
        osd_visible: false,
    })
}

fn transition() -> Transition {
    Transition::from(proto::AnimInfo {
        event: "open".into(),
        effect: "slide".into(),
        params: pairs(&[("duration", "0.2"), ("edge", "left"), ("odd", "inf")]),
        default_effect: "fade".into(),
        default_params: vec![],
    })
}

#[test]
fn field_names_match_the_records() {
    let keys = |data: &serde_json::Value| {
        let record = data.get(0).unwrap_or(data).as_object().expect("a record").clone();
        record.keys().cloned().collect::<Vec<_>>()
    };
    let mut listed = window("a");
    listed.transitions = None;
    for (action, answer) in [
        (Action::CompositorGet { toast: false }, Answer::Compositor(Box::new(status()))),
        (Action::WindowList, Answer::Windows(vec![listed])),
        (Action::WindowGet(1), Answer::Window(Box::new(window("a")))),
        (Action::TransitionList, Answer::Transitions(vec![transition()])),
        (Action::EffectList, Answer::Effects(record::effects())),
    ] {
        assert_eq!(Some(keys(&answer.data(&[]))), record::fields_of(action.path()).map(|f| f.iter().map(ToString::to_string).collect()), "{action:?}");
    }
}

#[test]
fn numbers_stay_numbers() {
    let data = Answer::Transitions(vec![transition()]).data(&[]);
    assert_eq!(data[0]["params"], json!({ "duration": 0.2, "edge": "left", "odd": "inf" }));
    assert_eq!(json!(status())["font_size"].to_string(), "1.2");
}

#[test]
fn machine_formats() {
    let answer = Answer::Windows(vec![window("say \"hi\", no: 1"), window("b")]);
    let fields = ["id".to_string(), "title".to_string()];
    let data = answer.data(&fields);
    let text = |format| output::machine(format, &output::metadata("ricomctl window list", false), &data, &["id", "title"]);

    let json: serde_json::Value = serde_json::from_str(&text(Format::Json)).expect("one JSON document");
    assert_eq!(json["data"][1], json!({ "id": 0x1a00007, "title": "b" }));
    assert_eq!(json["metadata"]["command"], "ricomctl window list");
    let stamp = json["metadata"]["timestamp"].as_str().expect("a timestamp");
    assert!(stamp.len() == 20 && stamp.ends_with('Z') && stamp.as_bytes()[10] == b'T', "{stamp}");

    assert_eq!(text(Format::Jsonl), "{\"id\":27262983,\"title\":\"say \\\"hi\\\", no: 1\"}\n{\"id\":27262983,\"title\":\"b\"}\n");
    assert_eq!(text(Format::Csv), "id,title\r\n27262983,\"say \"\"hi\"\", no: 1\"\r\n27262983,b\r\n");
    let yaml = text(Format::Yaml);
    assert!(yaml.starts_with("\"metadata\":\n  \"tool\": \"ricomctl\"\n"), "{yaml}");
    assert!(yaml.ends_with("\"data\":\n  -\n    \"id\": 27262983\n    \"title\": \"say \\\"hi\\\", no: 1\"\n  -\n    \"id\": 27262983\n    \"title\": \"b\"\n"), "{yaml}");

    assert_eq!(output::print0(&data, "title"), "say \"hi\", no: 1\0b\0");
    let none = Answer::Windows(vec![]).data(&fields);
    assert_eq!(output::machine(Format::Csv, &json!({}), &none, &["id"]), "id\r\n");
    assert!(output::machine(Format::Yaml, &json!({}), &none, &[]).ends_with("\"data\": []\n"));
}

/// A title comes from another program, even a web page. Nothing it holds may reach the
/// terminal as a command, whatever the format.
#[test]
fn titles_cannot_control_the_terminal() {
    let hostile = "a\x1b]0;x\x07\u{9b}31m\r\nb";
    let answer = Answer::Windows(vec![window(hostile)]);
    let data = answer.data(&[]);
    let raw = |text: &str, allowed: &[char]| text.contains(|c: char| c.is_control() && !allowed.contains(&c));
    for format in [Format::Json, Format::Jsonl, Format::Yaml, Format::Csv] {
        let text = output::machine(format, &json!({}), &data, &["title"]);
        assert!(!raw(&text, if format == Format::Csv { &['\r', '\n'] } else { &['\n'] }), "{format:?}: {text:?}");
    }
    for text in [output::human(&answer, false), output::lines(&data)] {
        assert!(!raw(&text, &['\n']), "{text:?}");
    }
    assert!(!raw(&output::print0(&data, "title"), &['\0']));
    // JSON keeps it all, only escaped.
    let line = output::machine(Format::Jsonl, &json!({}), &data, &[]);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&line).expect("JSON")["title"], hostile);
}

#[test]
fn text_for_people() {
    let windows = Answer::Windows(vec![window("shell")]);
    let table = output::human(&windows, false);
    assert!(table.starts_with("ID ") && table.contains("0x1a00007") && table.contains("640x480+1+-2"), "{table}");
    assert!(output::human(&windows, true).starts_with("\x1b[1mID"));
    assert_eq!(output::human(&Answer::Windows(vec![]), false), "(no windows)\n");
    assert!(output::human(&Answer::Compositor(Box::new(status())), false).contains("Font:     /x.ttf at size 1.2\n"));
    let transitions = output::human(&Answer::Transitions(vec![transition()]), false);
    assert!(transitions.contains("slide  duration=0.2 edge=left odd=inf"), "{transitions}");
}

/// Read aloud, a table is noise, and so is a drawing.
#[test]
fn accessible_text_has_no_tables_or_drawings() {
    let data = Answer::Windows(vec![window("shell"), window("")]).data(&["title".into(), "mapped".into()]);
    assert_eq!(output::lines(&data), "1 of 2\ntitle: shell\nmapped: yes\n\n2 of 2\ntitle: none\nmapped: yes\n");
    let effects = output::lines(&Answer::Effects(record::effects()).data(&[]));
    assert!(!effects.contains(['┌', '│', '╲', '{', '[']), "{effects}");
    assert!(effects.contains("name degrees, description rotation in degrees"), "{effects}");
}

/// Every command that is shown, as its path.
fn shown_commands() -> Vec<String> {
    let mut paths = Vec::new();
    for noun in cli::command().get_subcommands().filter(|c| !c.is_hide_set()) {
        let verbs: Vec<_> = noun.get_subcommands().map(|v| format!("{} {}", noun.get_name(), v.get_name())).collect();
        if verbs.is_empty() { paths.push(noun.get_name().to_string()) } else { paths.extend(verbs) }
    }
    paths
}

#[test]
fn every_command_is_specified() {
    let mut shown = shown_commands();
    let mut specified: Vec<_> = spec::SPECS.iter().map(|s| s.path.to_string()).collect();
    shown.sort();
    specified.sort();
    assert_eq!(shown, specified);
    for s in spec::SPECS {
        assert!(s.examples.len() >= 2, "{}", s.path);
        assert!(s.examples.iter().any(|(command, _)| command.contains(" --json")), "{}", s.path);
        assert!(s.exits.iter().all(|e| spec::EXITS.iter().any(|(code, _)| code == e)), "{}", s.path);
        for (command, _) in s.examples {
            // Typed by hand, so quoted as a person would.
            let words = unquote(&command.replace('"', "'"));
            let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            let action = action(&words);
            assert_eq!(action.path(), s.path, "{command}");
            let plan = plan::plan(&action);
            assert_eq!(plan.is_some(), s.changes, "{command}");
            // A command that can always be repeated must say so in its plan too.
            assert!(!s.idempotent || plan.is_none_or(|p| p.idempotent), "{command}");
        }
    }
    for code in Code::ALL {
        let text = spec::EXITS.iter().find(|(exit, _)| *exit == code.exit()).expect("a meaning").1;
        assert!(text.contains(code.name()), "{} is missing from exit {}", code.name(), code.exit());
    }
}

#[test]
fn schemas_are_valid_and_complete() {
    let whole = schema::schema(None, None, None).expect("a schema");
    assert!(jsonschema::meta::is_valid(&whole));
    assert_eq!(whole["commands"].as_array().expect("a list").len(), spec::SPECS.len());
    for s in spec::SPECS {
        let (noun, verb) = s.path.split_once(' ').map_or((s.path, None), |(n, v)| (n, Some(v)));
        let one = schema::schema(Some(noun), verb, None).expect("a schema");
        for part in [&one, &one["parameters"], &one["output_schema"]] {
            assert!(jsonschema::meta::is_valid(part), "{}: {part}", s.path);
        }
        for (name, value) in one["parameters"]["properties"].as_object().expect("properties") {
            assert!(value["type"].is_string(), "{} {name}", s.path);
            assert!(value["description"].as_str().is_some_and(|d| !d.is_empty()), "{} {name}", s.path);
        }
        let Some(data) = schema::data(s.path) else { continue };
        let record = if data["type"] == "array" { &data["items"] } else { &data };
        let names: Vec<_> = record["properties"].as_object().expect("fields").keys().map(String::as_str).collect();
        assert_eq!(Some(&names[..]), record::fields_of(s.path), "{}", s.path);
        assert_eq!(record["required"].as_array().expect("required").len(), names.len(), "{}", s.path);
    }
    let title = &schema::data("window list").expect("a schema")["items"]["properties"]["title"];
    assert_eq!(title["x-untrusted"], true);
    assert_eq!(schema::schema(Some("lunch"), None, None).expect_err("no such noun").code, Code::InvalidArgument);
}

/// The schema and the parser must agree on what is in range.
#[test]
fn schema_bounds_are_the_ones_enforced() {
    let bound = |noun: &str, verb: &str, name: &str, key: &str| {
        schema::schema(Some(noun), Some(verb), None).expect("a schema")["parameters"]["properties"][name][key].clone()
    };
    let size = |n: &serde_json::Value| parse(&["font", "update", "/x", "--size", &n.to_string()]).is_ok();
    assert!(size(&bound("font", "update", "size", "minimum")) && size(&bound("font", "update", "size", "maximum")));
    assert!(!size(&json!(0.09)) && !size(&json!(20.1)));
    // The limit on a path is in bytes, which `maxLength` cannot say.
    let long = "é".repeat(limits::PATH / 2);
    assert!(parse(&["font", "update", &long]).is_ok() && parse(&["font", "update", &format!("{long}é")]).is_err());
    let about = bound("font", "update", "path", "description");
    assert!(about.as_str().is_some_and(|d| d.contains(&format!("{} bytes", limits::PATH))), "{about}");
    let seconds = |n: f64| parse(&["notify", "x", &n.to_string()]).is_ok();
    let max = bound("notification", "create", "seconds", "maximum").as_f64().expect("a number");
    assert!(seconds(0.0) && seconds(max) && !seconds(max + 1.0));
    assert_eq!(bound("notification", "create", "text", "maxLength"), limits::TEXT);
    assert_eq!(bound("window", "animate", "id", "maximum"), u32::MAX);
    assert_eq!(bound("window", "animate", "effect", "enum"), json!(proto::EFFECTS));
}

#[test]
fn schema_wants_one_of_the_hud_options() {
    let one = schema::schema(Some("hud"), Some("update"), None).expect("a schema");
    let ok = |value| jsonschema::is_valid(&one["parameters"], &value);
    assert!(!ok(json!({})) && !ok(json!({ "dry_run": true })));
    assert!(ok(json!({ "visible": "on" })) && ok(json!({ "auto_move": "off" })));
    assert!(ok(json!({ "visible": "on", "auto_move": "off" })));
    assert_eq!(parse(&["hud", "update"]).expect_err("no option").code, Code::MissingArgument);
    // Providers refuse this at the top of a tool definition.
    for format in [Format::Anthropic, Format::Openai, Format::Gemini, Format::Mcp] {
        let tools = schema::schema(None, None, Some(format)).expect("definitions");
        assert!(!tools.to_string().contains("anyOf"), "{format:?}");
    }
}

#[test]
fn tool_definitions_follow_each_provider() {
    let all = |format| schema::schema(None, None, Some(format)).expect("definitions");
    let name_ok = |name: &serde_json::Value| {
        let name = name.as_str().expect("a name");
        name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let anthropic = all(Format::Anthropic);
    for tool in anthropic.as_array().expect("a list") {
        assert!(name_ok(&tool["name"]) && jsonschema::meta::is_valid(&tool["input_schema"]), "{tool}");
        assert!(tool["description"].as_str().is_some_and(|d| d.len() <= 1024), "{tool}");
    }
    let mcp = all(Format::Mcp);
    assert_eq!(mcp["tools"][0]["inputSchema"], anthropic[0]["input_schema"]);
    for tool in all(Format::Openai).as_array().expect("a list") {
        let parameters = &tool["function"]["parameters"];
        assert!(name_ok(&tool["function"]["name"]) && tool["function"]["strict"] == true, "{tool}");
        assert!(jsonschema::meta::is_valid(parameters), "{tool}");
        let names: Vec<_> = parameters["properties"].as_object().expect("properties").keys().collect();
        assert_eq!(json!(names), parameters["required"], "{tool}");
        assert_eq!(parameters["additionalProperties"], false);
        assert!(!parameters.to_string().contains("maxLength"), "{tool}");
    }
    for tool in all(Format::Gemini)["function_declarations"].as_array().expect("a list") {
        let text = tool.to_string();
        assert!(name_ok(&tool["name"]) && !text.contains("\"type\":\"string\"") && !text.contains("anyOf"), "{tool}");
        assert_eq!(tool["parameters"]["type"], "OBJECT");
    }
    // One command is one definition, ready to paste.
    let one = schema::schema(Some("window"), Some("list"), Some(Format::Anthropic)).expect("a definition");
    assert_eq!(one["name"], "ricomctl_window_list");
}
