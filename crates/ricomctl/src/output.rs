// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Turning an answer into text: JSON and its relatives for programs, tables for people.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::cli::Format;
use crate::record::{Compositor, Effect, Transition, Window};
use crate::run::Answer;
use crate::text::{printable, trunc};

/// Now, in UTC.
pub fn timestamp() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn metadata(command: &str, dry_run: bool) -> Value {
    let mut metadata = json!({
        "tool": "ricomctl",
        "version": env!("CARGO_PKG_VERSION"),
        "command": command,
        "timestamp": timestamp(),
    });
    if dry_run {
        metadata["dry_run"] = true.into();
    }
    metadata
}

/// Compact JSON on one line. A window title can hold C1 control characters, which JSON
/// allows but some terminals act on, so those are escaped too.
pub fn json_text(value: &Value) -> String {
    let mut out = String::new();
    for c in value.to_string().chars() {
        // Only inside a string: JSON has none elsewhere.
        if matches!(c, '\u{7f}'..='\u{9f}') {
            let _ = write!(out, "\\u{:04x}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

impl Answer {
    /// The records, reduced to `fields` if any are named: an array for a list.
    pub fn data(&self, fields: &[String]) -> Value {
        let mut data = match self {
            Answer::Compositor(c) => json!(c),
            Answer::Windows(w) => json!(w),
            Answer::Window(w) => json!(w),
            Answer::Transitions(t) => json!(t),
            Answer::Effects(e) => json!(e),
            Answer::Plan(p) => json!(p),
            Answer::Document(d) => d.clone(),
            Answer::Done { state, .. } => state.clone(),
        };
        if !fields.is_empty() {
            match &mut data {
                Value::Array(records) => records.iter_mut().for_each(|r| *r = pick(r, fields)),
                record => *record = pick(record, fields),
            }
        }
        data
    }
}

fn pick(record: &Value, fields: &[String]) -> Value {
    let found = fields.iter().filter_map(|f| Some((f.clone(), record.get(f)?.clone())));
    Value::Object(found.collect())
}

/// One record is a list of one.
fn records(data: &Value) -> &[Value] {
    match data {
        Value::Array(records) => records,
        record => std::slice::from_ref(record),
    }
}

/// `data` for a program. `columns` heads a CSV table, which may have no rows to tell.
pub fn machine(format: Format, metadata: &Value, data: &Value, columns: &[&str]) -> String {
    let envelope = || json!({ "metadata": metadata, "data": data });
    match format {
        Format::Jsonl => records(data).iter().map(|r| json_text(r) + "\n").collect(),
        Format::Yaml => document(Format::Yaml, &envelope(), false),
        Format::Csv => {
            let row = |cells: Vec<String>| cells.join(",") + "\r\n";
            let mut out = row(columns.iter().map(|c| csv_cell(c)).collect());
            for r in records(data) {
                out += &row(columns.iter().map(|c| csv_cell(&plain(&r[*c]))).collect());
            }
            out
        }
        // The others are only for `schema`, which prints a bare document.
        _ => document(Format::Json, &envelope(), false),
    }
}

/// A whole document without an envelope, in YAML or JSON; `pretty` lays it out for people.
pub fn document(format: Format, value: &Value, pretty: bool) -> String {
    if format == Format::Yaml {
        let mut out = String::new();
        yaml(&mut out, value, 0);
        return out;
    }
    let laid_out = if pretty { serde_json::to_string_pretty(value).ok() } else { None };
    laid_out.unwrap_or_else(|| json_text(value)) + "\n"
}

/// Block style, with every text in double quotes, keys too: a JSON string is a YAML one
/// too, and quoting keeps `no`, `1.0` and a key like `y` from changing type.
fn yaml(out: &mut String, value: &Value, depth: usize) {
    let indent = "  ".repeat(depth);
    let nested = |v: &Value| match v {
        Value::Object(m) => !m.is_empty(),
        Value::Array(a) => !a.is_empty(),
        _ => false,
    };
    let mut entry = |head: String, v: &Value| {
        if nested(v) {
            let _ = writeln!(out, "{indent}{head}");
            yaml(out, v, depth + 1);
        } else {
            let _ = writeln!(out, "{indent}{head} {}", json_text(v));
        }
    };
    match value {
        Value::Object(map) => map.iter().for_each(|(k, v)| entry(json_text(&Value::from(k.as_str())) + ":", v)),
        Value::Array(items) => items.iter().for_each(|v| entry("-".into(), v)),
        scalar => entry(String::new(), scalar),
    }
}

/// A value without quotes around text; nested ones as JSON.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => printable(s),
        other => json_text(other),
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// The `field` of each record, each ended by a NUL.
pub fn print0(data: &Value, field: &str) -> String {
    records(data).iter().map(|r| plain(&r[field]) + "\0").collect()
}

/// One `name: value` line for each field, for a screen reader or for chosen fields.
pub fn lines(data: &Value) -> String {
    let Value::Array(list) = data else { return record_lines(data) };
    if list.is_empty() {
        return "none\n".into();
    }
    let total = list.len();
    let blocks = list.iter().enumerate().map(|(i, r)| format!("{} of {total}\n{}", i + 1, record_lines(r)));
    blocks.collect::<Vec<_>>().join("\n")
}

fn record_lines(record: &Value) -> String {
    let empty = Map::new();
    let map = record.as_object().unwrap_or(&empty);
    map.iter().map(|(k, v)| format!("{}: {}\n", k.replace('_', " "), spoken(v))).collect()
}

/// A value in words, without the brackets and quotes of JSON.
fn spoken(value: &Value) -> String {
    match value {
        Value::Bool(b) => (if *b { "yes" } else { "no" }).into(),
        Value::Array(a) if a.is_empty() => "none".into(),
        Value::Object(m) if m.is_empty() => "none".into(),
        Value::Array(a) => a.iter().map(spoken).collect::<Vec<_>>().join("; "),
        Value::Object(m) => {
            m.iter().map(|(k, v)| format!("{} {}", k.replace('_', " "), spoken(v))).collect::<Vec<_>>().join(", ")
        }
        Value::String(s) if s.is_empty() => "none".into(),
        other => plain(other),
    }
}

/// The usual text for a terminal.
pub fn human(answer: &Answer, color: bool) -> String {
    match answer {
        Answer::Compositor(c) => compositor(c),
        Answer::Windows(w) => windows(w, color),
        Answer::Window(w) => window(w, color),
        Answer::Transitions(t) => transitions(t, color),
        Answer::Effects(e) => effects(e),
        Answer::Plan(p) => printable(&p.summary) + "\n",
        Answer::Document(d) => document(Format::Json, d, true),
        // Said on stderr instead.
        Answer::Done { .. } => String::new(),
    }
}

fn heading(text: &str, color: bool) -> String {
    if color { format!("\x1b[1m{text}\x1b[0m\n") } else { format!("{text}\n") }
}

fn compositor(c: &Compositor) -> String {
    let on = |b| if b { "on" } else { "off" };
    let hud = format!("{}{}", on(c.hud_visible), if c.hud_auto_move { ", moves by itself" } else { "" });
    let bypass = match (c.bypass_allowed, c.bypassed) {
        (_, true) => "active now",
        (true, false) => "allowed",
        (false, false) => "off",
    };
    let font = if c.font_loaded { format!("{} at size {}", printable(&c.font_path), c.font_size) } else { "none".into() };
    let build = if c.build.is_empty() { String::new() } else { format!(" ({})", printable(&c.build)) };
    format!(
        "ricom {}{build}, protocol {}\nHUD:      {hud}\nBypass:   {bypass}\nFont:     {font}\nMessages: {}\n",
        printable(&c.version),
        c.protocol,
        on(c.notifications_enabled),
    )
}

/// Bottom to top, as received.
fn windows(ws: &[Window], color: bool) -> String {
    if ws.is_empty() {
        return "(no windows)\n".into();
    }
    let head = format!("{:<12} {:<20} {:^4} {:>5}  {:<14} TITLE", "ID", "CLASS", "MAP", "OPAC", "GEOMETRY");
    let mut out = heading(&head, color);
    for w in ws {
        let _ = writeln!(
            out,
            "0x{:<10x} {:<20} {:^4} {:>5.2}  {:<14} {}",
            w.id,
            trunc(&printable(&w.class), 20),
            if w.mapped { "yes" } else { "no" },
            w.opacity,
            format!("{}x{}+{}+{}", w.width, w.height, w.x, w.y),
            printable(&w.title), // in full: nothing follows it
        );
    }
    out
}

fn window(w: &Window, color: bool) -> String {
    let mut out = windows(std::slice::from_ref(w), color);
    if let Some(transitions) = &w.transitions {
        out += "\nEffects; (rule) marks one chosen by a rule for this window:\n";
        for t in transitions {
            let _ = writeln!(out, "  {:<6} {}{}", t.event, printable(&t.effect), if t.from_rule { "  (rule)" } else { "" });
        }
    }
    out
}

/// The current effect of each event and the compiled default, or `(default)` if they match.
fn transitions(ts: &[Transition], color: bool) -> String {
    let mut out = heading(&format!("{:<6} {:<36} DEFAULT", "EVENT", "CURRENT"), color);
    for t in ts {
        let default = if t.effect == t.default_effect && t.params == t.default_params {
            "(default)".into()
        } else {
            with_params(&t.default_effect, &t.default_params)
        };
        let _ = writeln!(out, "{:<6} {:<36} {default}", t.event, with_params(&t.effect, &t.params));
    }
    out
}

/// `pop  duration=0.2 from=0.85`
fn with_params(effect: &str, params: &Map<String, Value>) -> String {
    let params: String = params.iter().map(|(k, v)| format!(" {k}={}", plain(v))).collect();
    printable(&if params.is_empty() { effect.to_string() } else { format!("{effect} {params}") })
}

/// Each effect as a filmstrip of its start, middle and end, with its parameters.
fn effects(all: &[Effect]) -> String {
    let mut out = String::from("For `window animate` and `transition update`, drawn at their start, middle and end:\n");
    for e in all {
        let _ = writeln!(out, "\n  {} — {}", e.effect, e.description);
        let art = proto::effect_schematic(e.effect).map_or("", |(_, art)| art);
        art.lines().for_each(|l| out += &format!("      {l}\n"));
        if e.params.is_empty() {
            out += "      (no params)\n";
        }
        for p in &e.params {
            let _ = writeln!(out, "      {:<11} {}", p.name, p.description);
        }
    }
    out
}
