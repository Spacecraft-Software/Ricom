// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! The command line: nouns and verbs, plus the older words as hidden shortcuts.

use std::path::PathBuf;

use clap::{Args, CommandFactory as _, FromArgMatches as _, Parser, Subcommand, ValueEnum};

use crate::limits;
use crate::spec::SPECS;

pub const MAINTAINER: &str = "Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>";
/// Written by `./stamp`.
pub const BUILD: &str = include_str!("../../../build.info").trim_ascii();
pub const HOMEPAGE: &str = "https://github.com/Spacecraft-Software/Ricom";

const EXAMPLES: &str = "\
Examples:
  ricomctl window list
  ricomctl window list --json --fields id,title
  ricomctl window animate 0x1a00007 ripple amplitude=0.12 duration=4
  ricomctl transition update close drain turns=3
  ricomctl hud update --visible on
  ricomctl notification create \"hello ricom\" --seconds 3
  ricomctl config apply

Piped, or run by an agent or CI, the output is JSON. For text in a pipe, add --color always.
`ricomctl schema` tells programs about every command.";

/// The command tree, with the examples and the maintainer in every help text.
pub fn command() -> clap::Command {
    let footer = format!("Maintained by {MAINTAINER}\n{HOMEPAGE}");
    let version = format!("{} ({BUILD})\n{footer}", env!("CARGO_PKG_VERSION"));
    let mut root = Cli::command().version(version).after_help(format!("{EXAMPLES}\n\n{footer}"));
    for spec in SPECS {
        let width = spec.examples.iter().map(|(command, _)| command.len()).max().unwrap_or(0);
        let examples = spec.examples.iter().map(|(command, what)| format!("  {command:<width$}  # {what}\n"));
        let note = if spec.note.is_empty() { String::new() } else { format!("{}\n\n", spec.note) };
        let help = format!("{note}Examples:\n{}\n{footer}", examples.collect::<String>());
        root = match spec.path.split_once(' ') {
            Some((noun, verb)) => {
                root.mut_subcommand(noun, |n| n.after_help(footer.clone()).mut_subcommand(verb, |v| v.after_help(help)))
            }
            None => root.mut_subcommand(spec.path, |c| c.after_help(help)),
        };
    }
    root
}

/// Parse a whole command line, program name included.
pub fn parse<T: Into<std::ffi::OsString> + Clone>(args: impl IntoIterator<Item = T>) -> Result<Cli, clap::Error> {
    Cli::from_arg_matches(&command().try_get_matches_from(args)?)
}

/// Control a running ricom compositor
#[derive(Debug, Parser)]
#[command(name = "ricomctl", version)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub noun: Noun,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Global options")]
pub struct Global {
    /// Control socket (default: the one for $DISPLAY)
    #[arg(long, global = true, value_name = "PATH", value_parser = socket_path)]
    pub socket: Option<PathBuf>,
    /// Same as --format json
    #[arg(long, global = true)]
    pub json: bool,
    /// Print data in this format
    #[arg(long, global = true, value_name = "FORMAT")]
    pub format: Option<Format>,
    /// Print only these fields
    #[arg(long, global = true, value_name = "FIELDS", value_delimiter = ',')]
    pub fields: Vec<String>,
    /// For lists: print one value per record, each ended by a NUL byte
    #[arg(short = '0', long, global = true)]
    pub print0: bool,
    /// Say what the command would do, and do nothing. ricom is not asked, so a missing
    /// window or file goes unnoticed
    #[arg(long, global = true)]
    pub dry_run: bool,
    /// Do not ask for confirmation; needed for `compositor quit` outside a terminal
    #[arg(short, long, global = true, visible_alias = "force")]
    pub yes: bool,
    /// Show the answer or a confirmation on the screen too
    #[arg(long, global = true)]
    pub toast: bool,
    /// Say more on stderr
    #[arg(short, long, global = true)]
    pub verbose: bool,
    /// Say nothing on stderr but errors
    #[arg(short, long, global = true)]
    pub quiet: bool,
    /// When to use color
    #[arg(long, global = true, value_name = "WHEN")]
    pub color: Option<When>,
    /// Same as --color never
    #[arg(long, global = true)]
    pub no_color: bool,
    /// Plain labeled lines, without tables or drawings
    #[arg(long, global = true)]
    pub accessible: bool,
    /// Turn that off, whatever the environment says
    #[arg(long, global = true)]
    pub no_accessible: bool,
    /// Accepted for consistency: ricomctl shows no relative times
    #[arg(long, global = true, hide = true)]
    pub absolute_time: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Json,
    Jsonl,
    Yaml,
    Csv,
    // Tool definitions for a model; for `schema` alone.
    #[value(hide = true)]
    Anthropic,
    #[value(hide = true)]
    Openai,
    #[value(hide = true)]
    Gemini,
    #[value(hide = true)]
    Mcp,
}

impl Format {
    /// Whether this is a form for tool definitions rather than for data.
    pub fn is_provider(self) -> bool {
        matches!(self, Format::Anthropic | Format::Openai | Format::Gemini | Format::Mcp)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum When {
    Never,
    Always,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
    Toggle,
}

impl Switch {
    /// The state to set; `None` flips the current one.
    pub fn enable(self) -> Option<bool> {
        match self {
            Switch::On => Some(true),
            Switch::Off => Some(false),
            Switch::Toggle => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Switch::On => "on",
            Switch::Off => "off",
            Switch::Toggle => "toggle",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Noun {
    /// The compositor itself
    #[command(subcommand)]
    Compositor(CompositorVerb),
    /// The configuration file
    #[command(subcommand)]
    Config(ConfigVerb),
    /// Windows
    #[command(subcommand)]
    Window(WindowVerb),
    /// The effects played when windows open, close, show, hide, move or get the focus
    #[command(subcommand)]
    Transition(TransitionVerb),
    /// The frame-rate display
    #[command(subcommand)]
    Hud(HudVerb),
    /// Whether a lone fullscreen window may bypass the compositor
    #[command(subcommand)]
    Bypass(BypassVerb),
    /// The font of on-screen text
    #[command(args_conflicts_with_subcommands = true, override_usage = "ricomctl font update [OPTIONS] <PATH>")]
    Font {
        #[command(subcommand)]
        verb: Option<FontVerb>,
        #[command(flatten)]
        old: OldFont,
    },
    /// On-screen messages
    #[command(subcommand)]
    Notification(NotificationVerb),
    /// The effects ricom knows
    #[command(subcommand)]
    Effect(EffectVerb),
    /// Print the JSON Schema of every command, or of some
    ///
    /// Also as tool definitions for a model: --format anthropic, openai, gemini or mcp.
    Schema {
        /// Only the commands of this noun
        noun: Option<String>,
        /// Only this one of them
        verb: Option<String>,
    },
    /// Print what ricomctl can do, in brief, for programs
    Describe,

    // The words from before the nouns. Upstream's documentation still uses them.
    #[command(hide = true)]
    Ping,
    #[command(hide = true)]
    Version,
    #[command(hide = true)]
    Quit,
    #[command(hide = true)]
    Reload,
    #[command(hide = true)]
    List,
    #[command(hide = true)]
    Inspect(WindowId),
    #[command(hide = true)]
    Animate(Animate),
    #[command(hide = true)]
    Get,
    #[command(hide = true)]
    Set(TransitionUpdate),
    #[command(hide = true, subcommand)]
    Fps(FpsVerb),
    #[command(hide = true)]
    Unredir { state: Switch },
    #[command(hide = true)]
    Notify {
        #[arg(value_parser = text)]
        text: String,
        #[arg(value_parser = seconds, allow_negative_numbers = true)]
        seconds: Option<f64>,
    },
    #[command(hide = true)]
    Effects,
}

#[derive(Debug, Subcommand)]
pub enum CompositorVerb {
    /// Show its version and state
    Get,
    /// Shut it down cleanly, after asking
    Quit,
}

#[derive(Debug, Subcommand)]
pub enum ConfigVerb {
    /// Read the file again and apply it, undoing changes made with ricomctl
    Apply,
}

#[derive(Debug, Subcommand)]
pub enum WindowVerb {
    /// List the windows, bottom to top
    List,
    /// Show one window and the effects that apply to it
    Get(WindowId),
    /// Play an effect on one window
    Animate(Animate),
}

#[derive(Debug, Subcommand)]
pub enum TransitionVerb {
    /// List the effect of each transition, and the built-in default
    List,
    /// Choose the effect of one transition, until the configuration is applied again
    Update(TransitionUpdate),
}

#[derive(Debug, Subcommand)]
pub enum HudVerb {
    /// Show, hide or move it
    Update(HudUpdate),
}

#[derive(Debug, Subcommand)]
pub enum BypassVerb {
    /// Allow it (on), or always composite so that effects show (off)
    Update {
        /// Whether to allow it
        state: Switch,
    },
}

#[derive(Debug, Subcommand)]
pub enum FontVerb {
    /// Change it, until the configuration is applied again
    Update {
        /// A .ttf or .otf file; the path has at most 4096 bytes
        #[arg(value_parser = path)]
        path: String,
        /// Size multiplier (default: the current one)
        #[arg(long, value_name = "N", value_parser = font_size, allow_negative_numbers = true)]
        size: Option<f32>,
    },
}

#[derive(Debug, Subcommand)]
pub enum NotificationVerb {
    /// Show a message
    Create {
        /// What to say
        #[arg(value_parser = text)]
        text: String,
        /// How long to show it (default: as configured)
        #[arg(long, value_name = "N", value_parser = seconds, allow_negative_numbers = true)]
        seconds: Option<f64>,
    },
}

#[derive(Debug, Subcommand)]
pub enum EffectVerb {
    /// List them with their parameters
    List,
}

#[derive(Debug, Subcommand)]
pub enum FpsVerb {
    Toggle,
    Auto { state: Option<Switch> },
}

#[derive(Debug, Args)]
pub struct OldFont {
    #[arg(hide = true, value_parser = path)]
    pub path: Option<String>,
    #[arg(hide = true, value_parser = font_size, allow_negative_numbers = true)]
    pub size: Option<f32>,
}

#[derive(Debug, Args)]
pub struct WindowId {
    /// Window id, in decimal or 0x hex
    #[arg(value_name = "WINDOW", value_parser = window_id)]
    pub id: proto::WinId,
}

#[derive(Debug, Args)]
pub struct Animate {
    /// Window id, in decimal or 0x hex
    #[arg(value_name = "WINDOW", value_parser = window_id)]
    pub id: proto::WinId,
    /// What to play
    #[arg(value_parser = clap::builder::PossibleValuesParser::new(proto::EFFECTS))]
    pub effect: String,
    /// Effect parameters; see `ricomctl effect list`
    #[arg(value_name = "KEY=VALUE", value_parser = param, num_args = 0..=limits::PARAMS)]
    pub params: Vec<(String, String)>,
}

#[derive(Debug, Args)]
pub struct TransitionUpdate {
    /// When to play it
    #[arg(value_parser = clap::builder::PossibleValuesParser::new(["open", "close", "show", "hide", "move", "focus"]))]
    pub event: String,
    /// An effect from `ricomctl effect list`, or another preset such as fade or none
    #[arg(value_parser = word)]
    pub effect: String,
    /// Effect parameters; see `ricomctl effect list`
    #[arg(value_name = "KEY=VALUE", value_parser = param, num_args = 0..=limits::PARAMS)]
    pub params: Vec<(String, String)>,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = true)]
pub struct HudUpdate {
    /// Show it; at least one of the two options is needed
    #[arg(long, value_name = "STATE")]
    pub visible: Option<Switch>,
    /// Move it to another corner every few minutes; at least one of the two options is needed
    #[arg(long, value_name = "STATE")]
    pub auto_move: Option<Switch>,
}

/// Parse an X window id as decimal or `0x…` hex.
fn window_id(s: &str) -> Result<proto::WinId, String> {
    let parsed = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => s.parse(),
    };
    parsed.map_err(|_| "want a decimal number or 0x hex".into())
}

fn at_most(s: &str, max: usize) -> Result<String, String> {
    if s.chars().count() <= max { Ok(s.into()) } else { Err(format!("want at most {max} characters")) }
}

fn word(s: &str) -> Result<String, String> {
    at_most(s, limits::WORD)
}

fn text(s: &str) -> Result<String, String> {
    at_most(s, limits::TEXT)
}

fn bytes_at_most(s: &str, max: usize) -> Result<String, String> {
    if s.len() <= max { Ok(s.into()) } else { Err(format!("want at most {max} bytes")) }
}

fn path(s: &str) -> Result<String, String> {
    bytes_at_most(s, limits::PATH)
}

fn socket_path(s: &str) -> Result<PathBuf, String> {
    bytes_at_most(s, limits::SOCKET_PATH).map(PathBuf::from)
}

fn param(s: &str) -> Result<(String, String), String> {
    word(s)?;
    let (key, value) = s.split_once('=').ok_or("want key=value")?;
    proto::check_param(key, value)?;
    Ok((key.into(), value.into()))
}

fn seconds(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(n) if limits::SECONDS.contains(&n) => Ok(n),
        _ => Err(format!("want seconds, {} to {}", limits::SECONDS.start(), limits::SECONDS.end())),
    }
}

/// Parse a font size multiplier the compositor will accept.
fn font_size(s: &str) -> Result<f32, String> {
    match s.parse::<f32>() {
        Ok(n) if proto::FONT_SIZES.contains(&n) => Ok(n),
        _ => Err(format!("want a number from {} to {}", proto::FONT_SIZES.start(), proto::FONT_SIZES.end())),
    }
}
