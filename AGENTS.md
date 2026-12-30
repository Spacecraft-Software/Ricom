<!--
SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
SPDX-License-Identifier: MPL-2.0
-->

# AGENTS.md — ricom

Context for coding agents, and the only such file here (Steelbore Standard §5.7).

## What this is

`ricom`, an X11 compositor in Rust, and `ricomctl`, its control client. This is a fork of
[tralireza/ricom](https://github.com/tralireza/ricom). Bravais packages it for LeftWM and runs
the **XRender** backend; the GL backend gets far less testing here.

**Assurance category: C** (Standard §19): a failure is visible, and restarting recovers.

## Commands

```sh
./stamp                              # writes build.info, which main.rs embeds
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --test x11 -- --ignored   # against a real X server; needs Xvfb on PATH
sh tests/shells.sh                  # reads ricomctl's JSON with jq, Nushell and PowerShell
cargo audit
reuse lint
```

- `./stamp` must run once before the first build. Run it again whenever `--version` has to name
  the tree you are building: it records the commit and dirty state of the moment it runs.
- Always pass `--workspace`: the root manifest is a package too, so a bare command skips
  `ricomctl` and the member crates' tests and still ends green.
- `cargo test` and `cargo clippy` do not rebuild `target/debug/ricomctl`. Run
  `cargo build --workspace` before trying it by hand and before `tests/x11.rs`, which runs it.
- The `gl_…` tests in `tests/x11.rs` also need `libEGL`, `libX11` and an EGL driver. On NixOS put
  the libraries on `LD_LIBRARY_PATH`, or pass `--skip gl_`. A software renderer is enough, but it
  cannot draw windows, so that part of the GL backend is tested only on real hardware.
- `font_…`, `gl_backends_…`, `ricomctl_…` and `repeating_…` in `tests/x11.rs` need a font: point `RICOM_TEST_FONT` at a `.ttf` file, or have
  Debian's `fonts-dejavu-core`.
- CI uses the newest stable and nightly toolchains, so its clippy can be stricter than yours.

## Working in a fork

- **Never push, open a pull request or file an issue upstream** without the maintainer's word
  for that one contribution (Standard §6.4). `gh` may default to upstream: pass
  `--repo Spacecraft-Software/Ricom`.
- Keep the diff to upstream small. Do **not** run `cargo fmt`: upstream does not use it.
- Do not add license headers to upstream's files; `REUSE.toml` covers them. New files of ours
  carry both SPDX tags. Never remove a notice listed in `REUSE.toml` or `CREDITS.md`.
- The license is MPL-2.0, not the GPL, because the code is upstream's (§4.2).
- Branch, pull request, squash-merge; signed commits only. After a merge, Bravais needs a new
  `rev` and both hashes in its `pkgs/ricom/package.nix`.

## Layout

| Path | Role |
|---|---|
| `src/main.rs` | Command line, logging, start-up |
| `crates/session` | `App`: the event loop, painting, control commands |
| `crates/xconn` | X11 requests and helpers |
| `crates/wm` | Window stack and animation state; knows nothing of X |
| `crates/region` | Rectangle and region arithmetic |
| `crates/config` | TOML configuration |
| `crates/backend` | The `Backend` trait and draw list |
| `crates/backend-gl`, `crates/backend-xrender`, `crates/backend-factory` | The renderers and the choice between them |
| `crates/proto` | Control protocol and the checks both ends share |
| `crates/ricomctl` | Control client; `tests/cli.rs` runs it against stand-ins for ricom |
| `tests/x11.rs` | End-to-end tests on a private Xvfb |

## Invariants

- A broken X connection ends the event loop. Its socket stays readable, so carrying on spins.
- `fail` records why the loop must end; `teardown` still runs, once.
- A window with an alpha channel (`Win::has_alpha`) never hides what is below it and never
  triggers the fullscreen bypass.
- Whole-window opacity counts differently for each: *current* opacity below 1 means the window
  hides nothing; *target* opacity below 1 prevents the bypass. A window fading in to 1 may
  therefore be bypassed already.
- The control socket serves protocol 10 (`proto::Request`, typed errors) and bare version 9
  commands. Only add `Command` and `Reply` variants at the end, and never change what a version 9
  request gets back: after an update, the running compositor is the old one until the next login.
- `ricomctl` prints only data on stdout. Its field names (`record.rs`), exit codes and error codes
  (`error.rs`) are an interface that scripts use: add to them, never rename one.
- Every command has an entry in `spec.rs`, which feeds help, `schema` and `describe`. A new value
  needs its type and bounds in `schema::value_schema`. The tests run every example in `spec.rs`.
- A command that changes something needs a plan in `plan.rs`, which says whether it can be repeated
  safely. Put the bound of a new value in `limits.rs`, or in `proto` if ricom checks it too.
- `SKILL.md` teaches an agent to use `ricomctl`. It names commands, exit codes and lifetimes, so
  change it with them.
- The old command words are hidden shortcuts. Output, hints and errors name the new ones.
- Text from another program, such as a window title, reaches a terminal only escaped or through
  `text::printable`.
- A version 10 request puts nothing on the screen unless it sets `toast`.
- Claim the compositor selection only with the server grabbed, and refuse if it has an owner.
- The daemon trusts no client: check input in `proto` and apply the check on both ends.
- Every public `GlBackend` method that uses GL calls `ensure_current` first.
- Every `unsafe` block says why it is sound in a `// SAFETY:` comment; clippy fails without one.
- Turn computed coordinates into integers with `px`, which bounds them. A config file can hold
  any number.

## Known gaps

Against The Steelbore Standard and the CLI Standard; ricom makes no conformance claim yet.

- `ricomctl` has no MCP server, by decision: `schema --format mcp` gives the tool definitions.
- `schema` prints the CLI Standard's shape by default. The agentic layer asks for Anthropic's; that
  is `--format anthropic`.
- `ricomctl` has no `--format explore`, by decision: a handful of windows needs no browser.
- `ricomctl` colors its tags with the terminal's own colors, which follow the terminal's theme,
  not with a registered palette (§11).
- ricom reports a preset set with parameters under the name of its building block: `slide` comes
  back as `translate`.
- The GL backend ignores per-pixel transparency.
- No numbered requirements (§20), Texinfo manual (§8) or `packaging/` (§5.5, due before a first
  release).
