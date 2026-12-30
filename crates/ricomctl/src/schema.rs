// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! `schema` and `describe`: the commands as data, built from the command tree, the limits,
//! the record types and `spec`.

use schemars::generate::SchemaSettings;
use schemars::JsonSchema;
use serde_json::{Map, Value, json};

use crate::cli::{Format, command};
use crate::error::Error;
use crate::limits;
use crate::plan::Plan;
use crate::record::{
    Animated, Applied, BypassState, Compositor, Effect, FontState, HudState, Quit, Shown, Transition, Window, fields_of,
};
use crate::spec::{EXITS, SPECS, Spec};

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The schema of `T` in place, without references.
fn of<T: JsonSchema>() -> Value {
    let mut schema = SchemaSettings::draft2020_12().with(|s| s.inline_subschemas = true).into_generator().into_root_schema_for::<T>();
    schema.remove("$schema");
    schema.remove("title");
    schema.into()
}

/// The `data` that a command answers with; `None` for the two that print a bare document.
pub fn data(path: &str) -> Option<Value> {
    Some(match path {
        "compositor get" => of::<Compositor>(),
        "compositor quit" => of::<Quit>(),
        "config apply" => of::<Applied>(),
        "window list" => {
            // Only one window alone tells its transitions.
            let mut list = of::<Vec<Window>>();
            let window = &mut list["items"];
            window["properties"].as_object_mut().expect("a record").shift_remove("transitions");
            window["required"].as_array_mut().expect("a list").retain(|name| name != "transitions");
            list
        }
        "window get" => of::<Window>(),
        "window animate" => of::<Animated>(),
        "transition list" => of::<Vec<Transition>>(),
        "transition update" => of::<Transition>(),
        "hud update" => of::<HudState>(),
        "bypass update" => of::<BypassState>(),
        "font update" => of::<FontState>(),
        "notification create" => of::<Shown>(),
        "effect list" => of::<Vec<Effect>>(),
        _ => return None,
    })
}

/// Schemas that every command shares.
fn definitions() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let time = json!({ "type": "string", "format": "date-time", "description": "UTC" });
    json!({
        "metadata": {
            "type": "object",
            "properties": {
                "tool": { "const": "ricomctl" },
                "version": { "type": "string" },
                "command": text("The command in its current words"),
                "timestamp": time,
                "dry_run": { "type": "boolean", "description": "Present and true for a dry run" },
            },
            "required": ["tool", "version", "command", "timestamp"],
        },
        "plan": {
            "description": "What a command answers with --dry-run",
            "type": "object",
            "properties": { "metadata": { "$ref": "#/$defs/metadata" }, "data": of::<Plan>() },
            "required": ["metadata", "data"],
        },
        "error": {
            "description": "Printed on stderr, on one line, by a command that fails",
            "type": "object",
            "properties": { "error": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "enum": crate::error::Code::ALL.map(crate::error::Code::name) },
                    "exit_code": { "type": "integer" },
                    "message": text("What happened"),
                    "hint": text("What to run next"),
                    "timestamp": time,
                    "command": { "type": "string" },
                },
                "required": ["code", "exit_code", "message", "hint", "timestamp", "command"],
            } },
            "required": ["error"],
        },
        "diagnostic": {
            "description": "Printed on stderr, one to a line, for anything but an error",
            "type": "object",
            "properties": { "diagnostic": {
                "type": "object",
                "properties": {
                    "severity": { "type": "string", "enum": ["info", "ok", "warn"] },
                    "code": { "type": "string", "enum": ["SOCKET", "ACCESSIBLE_MODE", "DONE"] },
                    "message": { "type": "string" },
                    "timestamp": time,
                    "command": { "type": "string" },
                },
                "required": ["severity", "code", "message", "timestamp", "command"],
            } },
            "required": ["diagnostic"],
        },
    })
}

/// The command tree's entry for `path`.
fn tree(path: &str) -> clap::Command {
    let mut root = command();
    root.build();
    path.split(' ').fold(root, |c, word| c.find_subcommand(word).expect("every spec names a command").clone())
}

/// What the command tree does not say about a value: its type and bounds.
fn value_schema(arg: &clap::Arg) -> Value {
    let choices: Vec<String> = arg.get_possible_values().iter().map(|v| v.get_name().to_string()).collect();
    match arg.get_id().as_str() {
        "id" => json!({ "type": "integer", "minimum": 0, "maximum": proto::WinId::MAX }),
        "size" => {
            let exact = crate::record::exact;
            json!({ "type": "number", "minimum": exact(*proto::FONT_SIZES.start()), "maximum": exact(*proto::FONT_SIZES.end()) })
        }
        "seconds" => json!({ "type": "number", "minimum": limits::SECONDS.start(), "maximum": limits::SECONDS.end() }),
        "text" => json!({ "type": "string", "maxLength": limits::TEXT }),
        "path" => json!({ "type": "string", "maxLength": limits::PATH }),
        "params" => json!({
            "type": "array",
            "items": { "type": "string", "pattern": "^[^=]+=", "maxLength": limits::WORD },
            "maxItems": limits::PARAMS,
        }),
        _ if !choices.is_empty() => json!({ "type": "string", "enum": choices }),
        _ => json!({ "type": "string", "maxLength": limits::WORD }),
    }
}

/// The values a command takes, as the parameters of a function.
pub fn parameters(spec: &Spec) -> Value {
    let command = tree(spec.path);
    let (mut properties, mut required) = (Map::new(), Vec::new());
    for arg in command.get_arguments().filter(|a| !a.is_global_set() && !a.is_hide_set() && a.get_id() != "help") {
        let mut value = value_schema(arg);
        value["description"] = arg.get_help().map(ToString::to_string).unwrap_or_default().into();
        if arg.is_required_set() {
            required.push(arg.get_id().to_string());
        }
        properties.insert(arg.get_id().to_string(), value);
    }
    let flag = |description| json!({ "type": "boolean", "description": description });
    if let Some(known) = fields_of(spec.path).filter(|_| !spec.changes) {
        let items = json!({ "type": "string", "enum": known });
        properties.insert("fields".into(), json!({ "type": "array", "items": items, "description": "Print only these fields" }));
    }
    if spec.changes {
        properties.insert("dry_run".into(), flag("Say what the command would do, and do nothing"));
    }
    if spec.destructive {
        properties.insert("yes".into(), flag("Do not ask for confirmation; needed outside a terminal"));
    }
    json!({ "type": "object", "properties": properties, "required": required })
}

/// `parameters`, with the options of which at least one is needed. Tool definitions go
/// without: providers refuse `anyOf` at the top, so there only the descriptions say it.
fn checked_parameters(spec: &Spec) -> Value {
    let mut parameters = parameters(spec);
    let command = tree(spec.path);
    for group in command.get_groups().filter(|g| g.is_required_set()) {
        parameters["anyOf"] = group.get_args().map(|id| json!({ "required": [id.as_str()] })).collect();
    }
    parameters
}

fn description(spec: &Spec) -> String {
    tree(spec.path).get_about().map(ToString::to_string).unwrap_or_default()
}

fn exit_codes(spec: &Spec) -> Value {
    let has = |code: &u8| matches!(code, 0 | 2) || spec.exits.contains(code);
    EXITS.iter().filter(|(code, _)| has(code)).map(|(code, text)| (code.to_string(), Value::from(*text))).collect()
}

/// What a command prints with `--fields`: some of the fields in `output_schema`.
fn selected(known: &[&str], list: bool) -> Value {
    let record = json!({ "type": "object", "propertyNames": { "enum": known }, "minProperties": 1 });
    json!({
        "description": "With --fields: only the named fields, each as in output_schema",
        "type": "object",
        "properties": {
            "metadata": { "$ref": "#/$defs/metadata" },
            "data": if list { json!({ "type": "array", "items": record }) } else { record },
        },
        "required": ["metadata", "data"],
    })
}

/// One command in the form the CLI Standard asks for.
fn command_schema(spec: &Spec) -> Value {
    let usage = tree(spec.path).render_usage().to_string().replace("Usage: ", "").replace(" [OPTIONS]", "");
    let output = data(spec.path).map_or_else(
        || json!({ "type": "object" }),
        |data| {
            json!({
                "type": "object",
                "properties": { "metadata": { "$ref": "#/$defs/metadata" }, "data": data },
                "required": ["metadata", "data"],
            })
        },
    );
    let examples: Vec<Value> = spec
        .examples
        .iter()
        .map(|(command, description)| json!({ "command": command, "description": description, "expected_exit_code": 0 }))
        .collect();
    let mut schema = json!({ "command": format!("ricomctl {}", spec.path), "description": description(spec) });
    if !spec.note.is_empty() {
        schema["note"] = spec.note.into();
    }
    schema["usage"] = usage.into();
    schema["parameters"] = checked_parameters(spec);
    schema["output_schema"] = output;
    if let Some(known) = fields_of(spec.path).filter(|_| !spec.changes) {
        schema["fields_output_schema"] = selected(known, data(spec.path).is_some_and(|d| d["type"] == "array"));
    }
    if spec.changes {
        schema["dry_run_output_schema"] = json!({ "$ref": "#/$defs/plan" });
    }
    schema["exit_codes"] = exit_codes(spec);
    schema["examples"] = examples.into();
    flags(&mut schema, spec);
    schema
}

fn flags(entry: &mut Value, spec: &Spec) {
    entry["supports_json"] = true.into();
    entry["supports_dry_run"] = spec.changes.into();
    entry["idempotent"] = spec.idempotent.into();
    entry["destructive"] = spec.destructive.into();
}

/// `schema [noun [verb]]`
///
/// # Errors
/// If there is no such command.
pub fn schema(noun: Option<&str>, verb: Option<&str>, format: Option<Format>) -> Result<Value, Error> {
    let wanted = [noun, verb].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let one = SPECS.iter().find(|s| s.path == wanted);
    let within = |s: &&Spec| wanted.is_empty() || s.path == wanted || s.path.starts_with(&format!("{wanted} "));
    let specs: Vec<&Spec> = SPECS.iter().filter(within).collect();
    if specs.is_empty() {
        return Err(Error::usage(format!("no command `{wanted}`"), "ricomctl describe"));
    }
    if let Some(tool) = format.and_then(provider) {
        let mut tools: Vec<Value> = specs.iter().map(|s| tool(s)).collect();
        return Ok(match format {
            Some(Format::Gemini) => json!({ "function_declarations": tools }),
            Some(Format::Mcp) => json!({ "tools": tools }),
            _ if one.is_some() => tools.remove(0),
            _ => tools.into(),
        });
    }
    let mut document = json!({ "$schema": DRAFT });
    if let Some(spec) = one {
        document.as_object_mut().expect("made as an object").extend(command_schema(spec).as_object().expect("likewise").clone());
    } else {
        document["tool"] = "ricomctl".into();
        document["version"] = env!("CARGO_PKG_VERSION").into();
        document["commands"] = specs.into_iter().map(command_schema).collect();
    }
    document["$defs"] = definitions();
    Ok(document)
}

type Tool = fn(&Spec) -> Value;

/// How to define a command as a tool for a model, if `format` asks for that.
fn provider(format: Format) -> Option<Tool> {
    match format {
        Format::Anthropic => Some(|s| named(s, "input_schema", parameters(s))),
        Format::Mcp => Some(|s| named(s, "inputSchema", parameters(s))),
        Format::Openai => Some(|s| {
            let mut function = named(s, "parameters", strict(parameters(s)));
            function["strict"] = true.into();
            json!({ "type": "function", "function": function })
        }),
        Format::Gemini => Some(|s| named(s, "parameters", uppercase(parameters(s)))),
        Format::Json | Format::Jsonl | Format::Yaml | Format::Csv => None,
    }
}

fn named(spec: &Spec, key: &str, parameters: Value) -> Value {
    let text = format!("{}. {}", description(spec), spec.note);
    json!({ "name": format!("ricomctl_{}", spec.path.replace(' ', "_")), "description": text.trim(), key: parameters })
}

/// OpenAI's strict mode: every property required, an optional one nullable instead, nothing
/// else allowed, and no `maxLength`.
fn strict(mut parameters: Value) -> Value {
    let required = parameters["required"].as_array().cloned().unwrap_or_default();
    let mut all = Vec::new();
    for (name, value) in parameters["properties"].as_object_mut().into_iter().flatten() {
        if let Some(Value::Number(max)) = value.as_object_mut().and_then(|v| v.shift_remove("maxLength")) {
            value["description"] = format!("{} (at most {max} characters)", value["description"].as_str().unwrap_or_default()).into();
        }
        if let Some(items) = value.get_mut("items").and_then(Value::as_object_mut) {
            items.shift_remove("maxLength");
        }
        if !required.contains(&Value::from(name.as_str())) {
            value["type"] = json!([value["type"], "null"]);
            if let Some(choices) = value.get_mut("enum").and_then(Value::as_array_mut) {
                choices.push(Value::Null);
            }
        }
        all.push(name.as_str().into());
    }
    parameters["required"] = Value::Array(all);
    parameters["additionalProperties"] = false.into();
    parameters
}

/// Gemini writes the names of types in capitals.
fn uppercase(mut schema: Value) -> Value {
    if let Some(kind) = schema.get_mut("type") {
        *kind = kind.as_str().unwrap_or_default().to_uppercase().into();
    }
    if let Some(items) = schema.get_mut("items") {
        *items = uppercase(items.take());
    }
    for (_, value) in schema.get_mut("properties").and_then(Value::as_object_mut).into_iter().flatten() {
        *value = uppercase(value.take());
    }
    schema
}

/// How this very call was understood, for an agent to check that it was recognized.
pub struct Detected {
    pub agent: bool,
    /// What this answer itself is printed in; it is never a table.
    pub format: &'static str,
    pub color: bool,
    pub interactive: bool,
}

/// `describe`
pub fn describe(detected: &Detected) -> Value {
    let commands: Vec<Value> = SPECS
        .iter()
        .map(|spec| {
            let mut entry = json!({ "name": format!("ricomctl {}", spec.path), "description": description(spec) });
            flags(&mut entry, spec);
            entry
        })
        .collect();
    let mut root = command();
    root.build();
    let mut global: Vec<String> = Vec::new();
    for arg in root.get_arguments() {
        global.extend(arg.get_long().map(|l| format!("--{l}")));
        global.extend(arg.get_visible_aliases().into_iter().flatten().map(|l| format!("--{l}")));
    }
    json!({
        "tool": "ricomctl",
        "version": env!("CARGO_PKG_VERSION"),
        "description": root.get_about().map(ToString::to_string),
        "license": env!("CARGO_PKG_LICENSE"),
        "maintainer": crate::cli::MAINTAINER,
        "homepage": crate::cli::HOMEPAGE,
        "commands": commands,
        "global_flags": global,
        "output_formats": ["json", "jsonl", "yaml", "csv"],
        "schema_formats": ["json", "yaml", "anthropic", "openai", "gemini", "mcp"],
        "exit_codes": EXITS.iter().map(|(code, text)| (code.to_string(), Value::from(*text))).collect::<Value>(),
        "mcp_available": false,
        "schema_command": "ricomctl schema",
        "context_files": ["AGENTS.md", "CONTRIBUTING.md"],
        "detected": {
            "agent": detected.agent,
            "format": detected.format,
            "color": detected.color,
            "interactive": detected.interactive,
        },
    })
}
