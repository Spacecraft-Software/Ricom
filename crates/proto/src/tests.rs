//! Wire-format round-trips + socket-path derivation for `proto` — pure, no env / fs.

use super::*;

fn roundtrip_cmd(c: Command) {
    let bytes = encode(&c);
    assert_eq!(*bytes.last().unwrap(), b'\n');
    let back: Command = decode(&bytes).unwrap();
    assert_eq!(c, back);
}

#[test]
fn command_roundtrip() {
    roundtrip_cmd(Command::Ping);
    roundtrip_cmd(Command::Reload);
    roundtrip_cmd(Command::FpsToggle);
    roundtrip_cmd(Command::List);
    roundtrip_cmd(Command::Inspect { win: 0x1a00007 });
    roundtrip_cmd(Command::Notify { text: "hello".into(), timeout_ms: Some(3000) });
    roundtrip_cmd(Command::Notify { text: "no timeout".into(), timeout_ms: None });
    roundtrip_cmd(Command::Version);
    roundtrip_cmd(Command::Animate { win: 0x1a00007, effect: "spin".into(), params: vec![] });
    roundtrip_cmd(Command::Animate {
        win: 0x1a00007,
        effect: "ripple".into(),
        params: vec![("amplitude".into(), "0.12".into()), ("duration".into(), "4".into())],
    });
    roundtrip_cmd(Command::SetAnim { category: "close".into(), effect: "drain".into(), params: vec![] });
    roundtrip_cmd(Command::SetAnim {
        category: "close".into(),
        effect: "drain".into(),
        params: vec![("turns".into(), "3".into())],
    });
    roundtrip_cmd(Command::Unredir { enable: Some(true) });
    roundtrip_cmd(Command::Unredir { enable: Some(false) });
    roundtrip_cmd(Command::Unredir { enable: None });
    roundtrip_cmd(Command::Font { path: "/usr/share/fonts/DejaVuSans.ttf".into(), size: Some(1.25) });
    roundtrip_cmd(Command::Font { path: String::new(), size: None });
    roundtrip_cmd(Command::Quit);
    roundtrip_cmd(Command::FpsAutoMove { enable: Some(true) });
    roundtrip_cmd(Command::FpsAutoMove { enable: Some(false) });
    roundtrip_cmd(Command::FpsAutoMove { enable: None });
    roundtrip_cmd(Command::Status);
    roundtrip_cmd(Command::Fps { enable: Some(true) });
}

#[test]
fn effect_params_schema() {
    assert!(effect_params("ripple").unwrap().iter().any(|(k, _)| *k == "amplitude"));
    assert!(effect_params("reset").unwrap().is_empty());
    assert!(effect_params("bogus").is_none());
    assert!(EFFECTS.contains(&"drain"));
}

#[test]
fn effect_schematic_covers_effects() {
    // Every animate/set effect has a 3-row schematic + gloss, except `reset`
    // (a snap-to-rest with nothing to draw). Guards future EFFECTS additions.
    for &fx in EFFECTS {
        match effect_schematic(fx) {
            Some((gloss, art)) => {
                assert_ne!(fx, "reset", "reset has no motion to draw");
                assert!(!gloss.is_empty(), "{fx} gloss");
                assert_eq!(art.lines().count(), 3, "{fx} art should be 3 rows");
            }
            None => assert_eq!(fx, "reset", "{fx} is missing a schematic"),
        }
    }
    assert!(effect_schematic("bogus").is_none());
}

#[test]
fn reply_roundtrip() {
    let info = WinInfo {
        id: 42,
        class: "mpv".into(),
        instance: "mpv".into(),
        window_type: "normal".into(),
        title: "video".into(),
        mapped: true,
        x: 10,
        y: 20,
        width: 640,
        height: 480,
        opacity: 0.8,
        closing: false,
        anim: None,
    };
    let anim = AnimInfo {
        event: "close".into(),
        effect: "drain".into(),
        params: vec![("turns".into(), "3".into())],
        default_effect: "fade".into(),
        default_params: vec![("duration".into(), "0.2".into())],
    };
    for r in [
        Reply::Ok,
        Reply::Text("ricom 0.1.0".into()),
        Reply::Error("no such window".into()),
        Reply::Window(info.clone()),
        Reply::Windows(vec![info]),
        Reply::Anims(vec![anim]),
    ] {
        let back: Reply = decode(&encode(&r)).unwrap();
        assert_eq!(r, back);
    }
}

#[test]
fn path_xdg_preferred() {
    assert_eq!(
        path_for(Some("/run/user/1000"), 1000, ":0"),
        PathBuf::from("/run/user/1000/ricom-0.sock")
    );
}

#[test]
fn path_tmp_fallback() {
    assert_eq!(path_for(None, 1000, ":0"), PathBuf::from("/tmp/ricom-1000-0.sock"));
    assert_eq!(path_for(Some(""), 1000, ":1"), PathBuf::from("/tmp/ricom-1000-1.sock"));
}

#[test]
fn display_sanitised() {
    assert_eq!(sanitize_display(":0"), "0");
    assert_eq!(sanitize_display(":0.0"), "0_0");
    assert_eq!(sanitize_display(""), "");
    assert_eq!(sanitize_display(":10.2"), "10_2");
}

#[test]
fn check_param_wants_finite_numbers_in_range() {
    for (key, value) in [("dx", "-1920"), ("duration", "0"), ("duration", "-1"), ("from", "0"), ("depth", "1"), ("edge", "left")] {
        assert!(check_param(key, value).is_ok(), "{key}={value}");
    }
    for (key, value) in [
        ("dx", "NaN"), ("dx", "inf"), ("dy", "-inf"), ("dx", "1e30"), ("dx", "abc"), ("dx", ""),
        ("from", "-0.5"), ("from", "1000"), ("depth", "1.1"), ("spring", "nan"),
    ] {
        let err = check_param(key, value).unwrap_err();
        assert!(err.contains(key), "{err}");
    }
}

#[test]
fn bare_command_is_served_as_version_9() {
    let (form, request) = decode_request(b"{\"inspect\":{\"win\":7}}\n");
    assert_eq!(form, Form::V9);
    assert_eq!(request, Ok(Request { v: 9, toast: true, command: Command::Inspect { win: 7 } }));
    // Errors stay plain text, which is all an older client can decode.
    let failed = form.encode(Err(Failure::new(ErrorCode::NotFound, "gone")));
    assert_eq!(decode::<Reply>(&failed).unwrap(), Reply::Error("gone".into()));
    assert_eq!(form.encode(Ok(Reply::Ok)), encode(&Reply::Ok));
}

#[test]
fn version_10_request_is_quiet_and_gets_typed_errors() {
    let (form, request) = decode_request(b"{\"v\":10,\"command\":\"status\"}");
    assert_eq!(form, Form::V10);
    assert_eq!(request, Ok(Request { v: 10, toast: false, command: Command::Status }));
    let failure = Failure::new(ErrorCode::NotFound, "gone");
    let line = form.encode(Err(failure.clone()));
    assert_eq!(line, b"{\"error\":{\"code\":\"not_found\",\"message\":\"gone\"}}\n");
    assert_eq!(decode::<Response>(&line).unwrap(), Response::Failed { error: failure });
}

#[test]
fn unusable_requests_are_refused_in_the_form_they_came_in() {
    for (line, form, code) in [
        (r#"{"v":11,"command":"ping"}"#, Form::V10, ErrorCode::UnsupportedVersion),
        (r#"{"v":9,"command":"ping"}"#, Form::V10, ErrorCode::UnsupportedVersion),
        (r#"{"v":10,"command":"dance"}"#, Form::V10, ErrorCode::BadRequest),
        (r#"{"v":10}"#, Form::V10, ErrorCode::BadRequest),
        (r#""dance""#, Form::V9, ErrorCode::BadRequest),
        ("", Form::V9, ErrorCode::BadRequest),
    ] {
        let (got, request) = decode_request(line.as_bytes());
        assert_eq!((got, request.unwrap_err().code), (form, code), "{line}");
    }
}

#[test]
fn response_tells_an_older_compositor_and_a_newer_code_apart() {
    // What a version 9 compositor answers to a version 10 request.
    let old = decode::<Response>(br#"{"error":"bad request: unknown variant `v`"}"#).unwrap();
    assert!(matches!(old, Response::Done(Reply::Error(_))));
    let newer = decode::<Response>(br#"{"error":{"code":"on_fire","message":"hot"}}"#).unwrap();
    assert_eq!(newer, Response::Failed { error: Failure::new(ErrorCode::Internal, "hot") });
}
