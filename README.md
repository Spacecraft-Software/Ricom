[![CI](https://github.com/Spacecraft-Software/Ricom/actions/workflows/ci.yml/badge.svg)](https://github.com/Spacecraft-Software/Ricom/actions/workflows/ci.yml)

# ricom 🦀

> **This is Spacecraft Software's fork of [tralireza/ricom](https://github.com/tralireza/ricom).** It adds
> fixes, tests and project files; the compositor is upstream's work. See [Project posture](#project-posture).

A robust **X11 compositor written from scratch in Rust** — a clean reimplementation of
[picom](https://github.com/yshui/picom)'s core, built straight on `x11rb` + EGL. It redirects the
screen and composites every window onto the X overlay with **OpenGL/EGL** and zero-copy
texture-from-pixmap, tear-free at vsync — then goes well past the basics: a full **composable
animation engine** (windows spin, wobble, stretch, dissolve, slide, and dim), region-level
occlusion culling, and `use-damage` partial repaint so an idle screen costs next to nothing.

![ricom in motion — a ricomctl-driven showreel: boing-open, dissolve, and live spin / stretch / wobble on video windows, each captioned by an OSD toast](screenshots/ricom-demo.gif)

*Scripted through the `ricomctl` control socket: a fullscreen window boings in, the xclock dissolves
into embers, then ricom spins, stretches, pops, and wobbles two live video windows **in place** —
every step captioned by a self-drawn OSD toast. (15 s GIF loop above; the full-quality 1080p clip plays below.)*

https://github.com/user-attachments/assets/051b89cc-22a2-4cf1-8b9a-7aa63c9bef39

## Highlights

- **A real animation engine — not a fixed effect list.** Every window transition (open · close ·
  show · hide · move) is a recipe over composable primitives — opacity, scale, translate, spring-wobble, GPU
  spin, radial ripple, noise-dissolve — chosen by a preset or hand-composed, applied globally or per-app, and
  live-reloaded from TOML on `SIGHUP`. Windows *boing* in, *spin* out, *stretch* open from a centre
  line, *dissolve* into embers, or slide off-screen — your call.
- **Wobbly windows.** The Compiz spring-mesh jelly: windows lag and jiggle as they settle after a
  move or resize, on a dedicated GL mesh path.
- **Nearly free when idle.** Damage-driven, with region-level occlusion culling and EGL
  buffer-age partial repaint — a static screen with one updating window repaints *just that window*.
  A lone fullscreen window trips *unredir*: ricom steps aside so it page-flips straight to the
  display (compositor cost → ~0), then jumps back the instant a corner overlay appears.
- **The staples, done properly.** Per-window opacity, fade in/out, soft drop shadows, rounded
  corners, dual-Kawase background blur, and inactive-window dimming.
- **A HUD it draws itself.** On-demand FPS / frame-time / loadavg overlay, rendered by a
  hand-rolled text engine (per-size native glyph cache, crisp from a configurable TrueType font), hotkey-toggled
  and movable between corners live.
- **All hand-rolled.** Eleven small Rust crates, pure-Rust deps only (`x11rb`, `calloop`, `glow`,
  `khronos-egl`, `fontdue`) — the Composite / Damage / Render / Present / RandR plumbing is written from
  scratch, no compositing toolkit.

## Effects & animations

A text gallery of what ricom draws — no assets required. Each **animation** is a filmstrip of
keyframes (`t=0 → t=½ → t=1`); each static **effect** is the look it produces:

```
OPEN ──────────────────────────────────────────────────────────────

  pop       ┌┐        ┌──┐       ┌────┐     scale up about the
            ││   →    │  │   →   │    │     centre, fading in
            └┘        └──┘       └────┘

  boing     ┌┐        ┌─────┐    ┌────┐     spring-mesh spawn —
            ││   →    │     │ →  │    │     overshoots, then
            └┘        └─────┘    └────┘     springs back to size

  slide    »»»┌────┐        ┌────┐          slides in from a
            »»│    │   →    │    │          screen edge
           »»»└────┘        └────┘          (translate + fade)

  stretch    │         ┌──┐       ┌────┐    a centre line grows
            ─│─   →   ─┤  ├─  →   │    │    out to full WIDTH
             │         └──┘       └────┘    (content squashed)

  unroll     ──        ┌────┐      ┌────┐   a centre line grows
                  →    └────┘  →   │    │   out to full HEIGHT
                                   └────┘

CLOSE ─────────────────────────────────────────────────────────────

  fade      ┌────┐     ┌┈┈┈┈┐      ∙   ∙    opacity fades to 0
            │    │  →  ┊    ┊  →             in place
            └────┘     └┈┈┈┈┘

  drop      ┌────┐          ┌┈┈┈┈┐          translates downward
            │    │  ↓↓↓     ┊    ┊          while fading out
            └────┘          └┈┈┈┈┘

  spin      ┌────┐      ╱╲        ◇         rotate about the
            │    │  →   ╲╱   →  (gone)      centre (GPU) + fade
            └────┘

  burn      ┌────┐     ┌▓▒░·┐     ·˙  ˙     noise dissolve, eaten
            │    │  →  ▒·▓ ░  →   ˙ ·· ˙    by a glowing ember
            └────┘     └░▒▓·┘     ·  ˙·     front

  minimize  ┌────┐     ┌──┐         ∙       shrinks to a point,
            │    │  →  │  │   →      ╲      slides off the bottom
            └────┘     └──┘           ˎ

  drain     ┌────┐     ┌╮  ╭┐        ·      content whirlpools + shrinks
            │    │  →  │ ╲╱ │  →      ◌     into a vanishing point (no
            └────┘     └╯  ╰┘               self-fade; close / hide)

MOVE ──────────────────────────────────────────────────────────────

  wobble    ┌────┐     ┌────┐~     ~┌────┐  springy jelly — lags,
            │    │ →→  │    │ ~~ →  │    │  jiggles, then settles
            └────┘     └────┘~     ~└────┘

  wave      ┌────┐     ┌╮───┐     ┌──╮─┐    a sine crest sweeps across
            │    │  →  │╰╮  │  →  │  ╰╮│    the surface (per-pixel), ringing
            └────┘     └─╯──┘     └───╯┘    down flat  (open · close · focus)

  ripple    ┌────┐     ┌────┐     ┌────┐    a "drop in a lake" — rings
            │ ·  │  →  │(())│  →  │(  )│    spread from the centre out,
            └────┘     └────┘     └────┘    dying at the rim (open · close · focus)

EFFECTS ───────────────────────────────────────────────────────────

  opacity    ┌──────┐     per-window alpha — the desktop
             │░░░░░░│     behind shows through
             └──────┘     (_NET_WM_WINDOW_OPACITY)

  shadow    ▒┌──────┐     soft drop shadow on the
            ▒│      │     left + bottom edges
            ▒└──────┘
             ▒▒▒▒▒▒▒▒

  corners    ╭──────╮     rounded corners — the
             │      │     shadow follows the curve
             ╰──────╯

  blur       ▓▒░▒▓░▒▓     dual-Kawase frost: the backdrop
             ▒┌────┐▓     behind a translucent window
             ░│░░░░│▒     is blurred
             ▓└────┘░

  dim        ┌────┐ ┌┈┈┈┈┐   focused window stays bright;
             │    │ ┊░░░░┊   unfocused ones dim back
             └────┘ └┈┈┈┈┘
             active  inactive
```

> Every preset above is configurable — set it per-window or globally under `[anim]`, or compose the
> underlying primitives by hand. See [`ricom.toml.example`](ricom.toml.example) for the full schema.

## Screenshots

![ricom compositing — dual-Kawase background blur behind a translucent window](screenshots/ricom-blur.png)

*Dual-Kawase background blur — the backdrop behind a translucent terminal is frosted, over fullscreen
video with a picture-in-picture corner overlay. Composited tear-free.*

![ricom compositing — per-window opacity, fades, and drop shadows](screenshots/ricom.png)

*Per-window opacity, fade in/out, and left+bottom drop shadows — composited tear-free.*

![ricom's on-demand FPS HUD — FPS and frame-time, the display mode line, a frame-time graph and the 1m/5m/15m load block, over running video](screenshots/ricom-fps.png)

*The on-demand FPS HUD (toggled with `Super+Shift+F`) — FPS and frame-time, the display's mode and
output name, a rolling frame-time graph, and a `loadavg`-style 1m/5m/15m block (fps + GPU render
time), over running video. Shown on a 2160p screen, where the HUD scales to 2× — every glyph is
rendered at its on-screen size, so the text stays crisp. The 1m/5m/15m figures are also logged on
`SIGUSR1`.*

## Features

Working today:

- **X11 bring-up** — connect, negotiate Composite / Damage / Render / Present / RandR / Shape /
  Sync / XFixes, and become the compositing manager (`_NET_WM_CM_S0`).
- **Window tracking** — an incremental bottom-to-top stack maintained from X structure events
  (create / map / unmap / configure / restack / destroy).
- **GL backend** — an EGL context on the composite overlay, **texture-from-pixmap**
  (`EGLImage` → `glEGLImageTargetTexture2DOES`), a GLSL blit, and `eglSwapBuffers` with
  `swap_interval(1)` for vsync.
- **A second render backend** — besides the default GL renderer, a pure-**x11rb XRender**
  backend (RENDER + XFIXES, tear-free via the **Present** extension, buffer-age partial
  repaint; no EGL/GL) ships behind the same `Backend` trait, chosen with `backend = "xrender"`
  or `--backend xrender`. It advertises reduced **capabilities**, and the compositor
  **caps-gates** each effect it can't render — shaders, mesh, scaling, blur, shadow, rounded
  corners — down to a fade, so animations still play and close animations still reap their window.
- **Renderer** — composite the visible window stack (mapped + fading-out) back-to-front with
  per-window opacity and drop shadows; **damage-driven**, plus a frame clock while anything animates.
  **Region-level occlusion culling** paints each window only where it isn't hidden behind an opaque
  one, and **`use-damage` partial repaint** (EGL buffer-age) redraws only the region that changed —
  so a static screen with one updating window repaints just that window, not the whole surface.
- **Wallpaper** — draws the root pixmap a wallpaper setter publishes (`_XROOTPMAP_ID` /
  `ESETROOT_PMAP_ID` — xwallpaper, feh, hsetroot, …) as the bottom layer, under every window, and
  follows it live when the setter replaces it.
- **Resolution changes** — follows RandR screen-size changes (`xrandr`) and re-composites at the new size.
- **unredir-if-possible** — when one window covers the whole screen (e.g. fullscreen video), ricom
  unredirects and steps aside so it page-flips straight to the display (compositor cost → ~0); it drops
  back to compositing the instant a smaller window sits on top (e.g. a corner overlay), so that case
  stays tear-free. A window that can show what is below it — one with an alpha channel, or an opacity
  under 1 — is always composited.
- **Effects** — **per-window opacity** (`_NET_WM_WINDOW_OPACITY`), **fades** in on map and out on
  unmap/destroy (200 ms ease-out on a `calloop` frame clock; a closing window's last frame is kept and
  faded), soft **left+bottom drop shadows**, **rounded corners** (shadow follows the corner), and
  **background blur** — dual-Kawase frost behind translucent windows.
- **Transition animations** — a composable **animation-block** system: each transition (open / close
  / show / hide / move) plays a set of layered primitives — **opacity, scale, translate, wobble, wave, ripple, burn, drain** — chosen by a
  named preset (`fade`, `pop`, `slide`, `drop`, `boing`, `burn`, `drain`, `wobble`, `stretch`, `unroll`, `minimize`, `spin`, `wave`, `ripple`) or an
  explicit block spec, set globally (`[anim]`) or per-window (`[[rule]]`). Includes the scale-about-centre
  **open/close "pop"**, **wobbly-windows** (a spring-mesh move/resize jelly on a dedicated GL mesh path),
  **slide/drop** (an eased translate), **directional stretch/unroll** (a centre line growing to full
  width/height), **spin** (a GPU rotate-about-centre), a **traveling wave** (per-pixel sinusoidal crest), a
  **radial ripple** (per-pixel water-refraction — a "drop in a lake"), and a **whirlpool drain** — content
  spirals + shrinks into a point (no self-fade), as a destructive close *or* a non-destructive `animate`
  that drains a live window to a tiny point and holds. All ride `use-damage`, so an animating window
  repaints only its moving path, not the whole screen.
- **On-demand FPS HUD** — a global hotkey (`Super+Shift+F` by default) toggles an overlay showing
  FPS, frame-time, and a rolling frame-time graph, drawn with a general **text engine**
  (arbitrary UTF-8 strings, crisp at any size, rasterised at runtime from a configurable TrueType
  font via `fontdue`) — ricom's first on-screen text.
  The hotkey's modifiers + arrow keys move it between corners live, and it auto-scales with resolution
  (2× at 4K). By default it also **auto-hops** to a random other corner every 5 minutes (fading out,
  then back in), tuned by the `[fps] auto_move*` keys and toggled for the session with `ricomctl hud update --auto-move`.
- **Load average** — a `loadavg`-style 1m/5m/15m rolling average of compositor FPS and GPU
  render time (from a per-second ring), shown as a block in the FPS HUD and logged on demand
  with `kill -USR1 $(pidof ricom)`. Damage-driven, so it reads ~idle during fullscreen bypass
  (ricom stepped aside) rather than showing false load.
- **Window rules** — per-window overrides matched on `WM_CLASS` (class/instance),
  `_NET_WM_WINDOW_TYPE`, title (substring), and fullscreen state, each setting `opacity` /
  `blur` / `shadow` / `corner_radius` / `unredir` / `above` / `dim`, plus the per-transition animations
  `open` / `close` / `show` / `hide` / `move` (a preset or explicit block spec; an empty `match = {}` is a global
  default). Precedence: an explicit `_NET_WM_WINDOW_OPACITY` beats a rule, which beats a built-in
  "fullscreen → opaque + unblurred" rule, which beats the global `default_opacity`. Live-reloads
  with the rest of the config.
- **Any window manager** — works under any X11 WM that doesn't composite (tiling or stacking,
  reparenting or not) and with none, through plain ICCCM/EWMH — no WM-specific code. Rules, opacity
  and focus dimming see the app's own window (the `WM_STATE` client) through any frame the WM wraps
  around it; a window the WM only hides (a workspace switch, minimise) plays `hide` and later `show`
  instead of `close` / `open`; and a window fading out on a hide — or on a close, when no WM frame
  wraps it — stays on top of whatever the WM raises or re-tiles into its place, within the limits
  under *Known behaviour* below.

Runs tear-free as the compositor on an Intel HD Graphics 630 (Mesa): fullscreen + windowed video at
1920×1080@60 (on par with picom), and 3840×2160@30 with fullscreen bypass.

**Not yet implemented:** a `glx` backend, and live per-window opacity / dim overrides over
`ricomctl` — see [Roadmap](#roadmap).

**Known behaviour:** an arrow-key HUD move pressed *during* an auto-hop (`auto_move_duration`,
0.6 s by default) is ignored — the hop still lands in the corner it picked. Press again once it
has settled.

**Known behaviour:** under a reparenting WM (one that wraps each window in a frame, e.g. i3), a
*closing* window isn't kept on top of the neighbours the WM grows or raises into its place: by the
time the WM takes the frame down, the app's window has already left it, so only an empty frame is
left to fade. Hides — a workspace switch, minimise — are kept on top under any WM, unless the WM
puts windows over the hiding one *before* unmapping it (i3 maps and re-tiles first) and ricom
draws a frame in between; then the hide can play under them.

## How it works

ricom redirects every top-level window into an off-screen pixmap, binds each pixmap as a
GL texture, and draws them back-to-front onto the X composite overlay — which the X server
then scans out as a single tear-free frame:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="screenshots/how-pipeline-dark.svg">
    <img src="screenshots/how-pipeline.svg" width="600"
         alt="ricom's compositing pipeline: X clients each draw into their own top-level window; the X server redirects every window into an off-screen pixmap and fires DamageNotify on change; ricom binds each pixmap as a zero-copy GL texture and draws the mapped stack bottom-to-top onto the composite overlay; eglSwapBuffers with swap_interval(1) scans out one tear-free frame at vsync.">
  </picture>
</p>

<details>
<summary><b>Same pipeline as plain text</b></summary>

```
┌──────────────────────────────────────────────────────────────┐
│ X CLIENTS   mpv · browser · xterm …                          │
│ each app draws into its own top-level window                 │
└──────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌──────────────────────────────────────────────────────────────┐
│ X SERVER   Composite + Damage                       [ xconn ]│
│ redirect_subwindows(Manual): every window → off-screen pixmap│
│    ┌──────────┐  ┌──────────┐  ┌──────────┐                  │
│    │ pixmap A │  │ pixmap B │  │ pixmap C │   one per window │
│    └──────────┘  └──────────┘  └──────────┘                  │
│ Damage → DamageNotify when a window's pixels change          │
└──────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌──────────────────────────────────────────────────────────────┐
│ ricom   bind each pixmap as a GL texture — zero-copy         │
│     eglCreateImage(EGL_NATIVE_PIXMAP_KHR)                    │
│        → glEGLImageTargetTexture2DOES                        │
│ draw mapped windows bottom-to-top as textured quads          │
│            [ wm · region · backend-gl · session ]            │
└──────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌──────────────────────────────────────────────────────────────┐
│ COMPOSITE OVERLAY WINDOW   (owned by ricom)                  │
└──────────────────────────────────────────────────────────────┘
                                │  eglSwapBuffers + swap_interval(1) ⇒ vsync
                                ▼
┌──────────────────────────────────────────────────────────────┐
│ MONITOR   one tear-free, fully-composited frame              │
└──────────────────────────────────────────────────────────────┘
```

</details>

The loop is **damage-driven**: ricom waits on the X connection with `calloop`, and every
event source — an X structure/damage event, an animation tick, or a `ricomctl` command — does
nothing but set a single dirty flag. Each pass through the loop then repaints *at most once*,
paced by `eglSwapBuffers` at vsync, so a burst of simultaneous events coalesces into one frame:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="screenshots/how-frame-loop-dark.svg">
    <img src="screenshots/how-frame-loop.svg" width="820"
         alt="ricom's damage-driven frame loop: every event source (X fd, frame timer, control socket, signals) just sets one dirty flag; composite() walks the visible stack, folds opacity = fade × dim, picks one effect per window, and intersects occlusion with damage to build a draw list; present_windows draws it and eglSwapBuffers presents at vsync, which paces the loop. An idle screen drops the frame timer for zero wakeups; a lone fullscreen window is unredirected and bypasses the compositor.">
  </picture>
</p>

<details>
<summary><b>Same loop as plain text</b></summary>

```
┌─────────────────────────────────────────────────────────────┐
│ EVENT SOURCES  → each just sets one dirty flag              │
│   X fd:  DamageNotify · Map/Unmap · Configure · Destroy     │
│   frame-timer anim tick · ricomctl command · SIGHUP/USR1    │
└─────────────────────────────────────────────────────────────┘
                               │  dirty?
                               ▼
┌─────────────────────────────────────────────────────────────┐
│ composite()   walk visible stack · opacity = fade × dim     │
│               pick one effect · occlusion ∩ damage → draws  │
└─────────────────────────────────────────────────────────────┘
                               │
                               ▼
┌─────────────────────────────────────────────────────────────┐
│ present_windows → eglSwapBuffers + swap_interval(1)  (vsync)│
└─────────────────────────────────────────────────────────────┘
                                 │  vsync paces the loop
                                 └────────────▶  (next frame)

  idle    frame timer drops itself on settle → zero wakeups
  unredir lone fullscreen window bypasses compositing (cost → 0)
```

</details>

The stages map onto the crates: **xconn** speaks the X protocol (extension setup, become-CM,
overlay + redirect, `NameWindowPixmap`, damage); **wm** keeps the bottom-to-top window stack
in sync with structure events and holds each window's animation state; **backend-gl** owns the EGL
context and does texture-from-pixmap, the blit, and the vsync present; **config** parses the TOML
(settings, rules, and the composable animation/effect specs) and resolves it live on `SIGHUP`;
**region** is the pixman-style damage maths; and **session** ties them together in the event loop. (`region` drives both occlusion culling — each window is
painted only where it isn't covered by an opaque window above — and `use-damage` partial repaint:
only the region that changed since the back buffer was last drawn, tracked via EGL buffer age.)

When one window covers the whole screen with nothing on top (e.g. fullscreen video), ricom
**unredirects** — it unmaps the overlay and steps out of the way so that window page-flips directly to
the display, dropping the compositor's GPU and memory-bandwidth cost to ~0 (`unredir-if-possible`). The
moment a smaller window appears on top (a corner overlay), it re-redirects and resumes compositing, so
the overlay-over-video case stays tear-free.

## Architecture

A Cargo workspace whose root package is the `ricom` binary; the crates live under `crates/`
(ten libraries + the `ricomctl` client binary):

```
ricom                 workspace root + binary (event-loop wiring, CLI)
└─ crates/
   ├─ region          pure-Rust pixman-style rectangle regions (damage maths)
   ├─ xconn           x11rb wrapper: connection, extensions, atoms, overlay/redirect, pixmap/damage/focus
   ├─ wm              window model + bottom-to-top stacking + per-window animation state (fade/scale/translate/spin/wobble)
   ├─ backend         neutral render seam: the `Backend` trait + descriptor types (WindowDraw/Quad/Hud/Osd/RenderParams/BackendCaps), no EGL/GL/X
   ├─ backend-gl      the GL renderer: EGL context on the overlay, texture-from-pixmap, blit/shadow/blur/mesh/spin/text shaders — impls `Backend`
   ├─ backend-xrender a pure-x11rb XRender renderer (RENDER + XFIXES + Present, no GL) — also impls `Backend`
   ├─ backend-factory builds the `Box<dyn Backend>` from `config.backend`; the only crate that names both concrete backends
   ├─ config          TOML: settings, window rules, and composable animation/effect specs (parse/resolve/diff for live reload)
   ├─ session         the compositor: owns X + wm + config + a `Box<dyn Backend>`, runs the calloop event loop
   ├─ proto           control-channel wire types (NDJSON Command/Reply), shared by session + ricomctl
   └─ ricomctl        thin control client: connects to the per-DISPLAY socket, sends one command, prints the reply
```

Dependencies are pure-Rust: [`x11rb`](https://github.com/psychon/x11rb) (XCB protocol),
[`calloop`](https://github.com/Smithay/calloop) (event loop),
[`khronos-egl`](https://crates.io/crates/khronos-egl) + [`glow`](https://github.com/grovesNL/glow)
(EGL / GL), [`x11-dl`](https://crates.io/crates/x11-dl) (Xlib handle for EGL only), `tracing`,
`anyhow`.

> EGL needs a native display handle that the pure-Rust `x11rb` connection doesn't expose, so —
> exactly as picom does — `ricom` opens an Xlib `Display` purely as EGL's display / window-surface
> handle while doing all protocol and events over `x11rb`. X window ids are server-global, so the
> overlay id is shared between the two.

## Build & run

Requires a Rust toolchain and a Linux system with X11 + EGL (Mesa).

```sh
cargo build --release
DISPLAY=:0 ./target/release/ricom            # run as the compositor (Ctrl-C to quit)
DISPLAY=:0 ./target/release/ricom --fps      # …with the FPS HUD visible (toggle: Super+Shift+F)
```

Diagnostics:

```sh
DISPLAY=:0 ./target/release/ricom --gl-check    # headless EGL/GL smoke test (no screen impact)
DISPLAY=:0 ./target/release/ricom --paint-test  # clear the overlay to a colour
DISPLAY=:0 ./target/release/ricom --blit-test   # composite all windows for 5s
./target/release/ricom --help                   # usage + examples (no X needed)
./target/release/ricom --version                # print version
```

`RUST_LOG=debug` raises log verbosity; the log goes to stderr.

> Running `ricom` acquires `_NET_WM_CM_S0`; stop any other compositor (`pkill -x picom`) first.
> On exit the X server auto-releases the redirect, so the screen returns to normal drawing.

## Configuration

ricom reads an optional TOML file from `$XDG_CONFIG_HOME/ricom/ricom.toml` (falling back to
`~/.config/ricom/ricom.toml`); with no file it uses built-in defaults. Pass `--config <path>` to
use a different file, `--print-config` to dump the effective settings, and **`kill -HUP $(pidof
ricom)`** to reload live — no restart. Every key is optional and falls back to its default:

```toml
unredir = true                  # false = always composite, even a lone fullscreen window
use_damage = true               # repaint only what changed (buffer-age); false = full repaints
backend = "gl"                  # "gl" (EGL + OpenGL) | "xrender" (no GL, fewer effects); read at startup
background = [0.05, 0.05, 0.07]  # composite background colour (RGB, seen where no window or wallpaper covers)
corner_radius = 0.0             # window corner radius in px (0 = square)
default_opacity = 1.0           # opacity for windows with no _NET_WM_WINDOW_OPACITY and no rule

[shadow]
enabled = true
radius = 12.0                   # left/bottom falloff distance (px)
strength = 0.45                 # peak shadow alpha
min_size = 24                   # skip shadows for windows smaller than this (px)

[blur]
enabled = false                 # frost the backdrop behind translucent windows
passes = 3                      # dual-Kawase iterations (wider/softer)
radius = 4.0                    # sample offset per pass (px)

[dim]                           # dim unfocused windows (needs a focus signal — see `focus`)
enabled = false                 # opt in
strength = 0.3                  # 0.0 = none, 1.0 = fully transparent (per-[[rule]] `dim = false` exempts)
focus = "ewmh"                  # focus source: "ewmh" (_NET_ACTIVE_WINDOW) | "x11" (FocusChange, no EWMH WM)

[anim]                          # per-transition animations built from composable blocks
open  = "pop"                   # presets: none|fade|pop|slide|drop|boing|burn|drain|wobble|stretch|
close = "fade"                  #   unroll|minimize|spin|wave|ripple, or compose blocks (ricom.toml.example)
show  = "fade"                  # the WM brings back a window it hid (workspace switch, un-minimise)
hide  = "fade"                  # the WM unmaps a window but keeps it (workspace switch, minimise)
move  = "wobble"
duration = 0.2                  # default seconds (opacity / scale / translate)
scale_from = 0.85               # default `scale` start factor (open) / end factor (close)
wobble_spring = 350.0           # wobble spring stiffness k (higher = snappier)
wobble_friction = 14.0          # wobble velocity damping (higher = less jiggle)

[fps]
enabled = false                 # start with the FPS HUD visible (also toggled by the hotkey)
hotkey = "Super+Shift+F"        # toggle shortcut (XGrabKey); its modifiers + arrows move corners live
corner = "top-right"            # initial corner: top-left | top-right | bottom-left | bottom-right
graph = true                    # rolling frame-time graph under the numbers
display = true                  # resolution@refresh line under the numbers (+ output name if it fits)
scale = 1.0                     # size multiplier on top of auto screen-height scaling (4K = 2×)
auto_move = true                # hop to a random other corner every interval (fade out, then in)
auto_move_interval = 300.0      # seconds between hops (5 min)
auto_move_duration = 0.6        # seconds one hop takes
auto_move_avoid = []            # corners a hop never lands on, e.g. ["top-left"]

# Per-window rules (none by default). Each [[rule]] has a `match` (all conditions must hold —
# class/instance/window_type exact, title substring, fullscreen state) plus the fields it
# overrides; applied in order, last match wins. A built-in rule keeps fullscreen windows opaque,
# unblurred and undimmed.
[[rule]]
match = { class = "mpv" }       # video: never dim or blur
opacity = 1.0
blur = false
dim = false
shadow = false

[[rule]]
match = { class = "com.mitchellh.ghostty" }  # frosted terminals (Ghostty's default X11
opacity = 0.85                               # class; confirm with `xprop WM_CLASS`)
blur = true

[[rule]]
match = { window_type = "dock" }  # no shadow on panels/bars
shadow = false
```

See [`ricom.toml.example`](ricom.toml.example) for the full schema, every preset, and
explicit block composition.

## Control

Beyond signals (`SIGHUP` reload, `SIGUSR1` load-log) and the FPS hotkey, ricom exposes a
**Unix-domain-socket control channel** that the `ricomctl` client talks to — targeted, two-way
commands signals can't express. It's always-on and zero-config: ricom binds a per-`$DISPLAY`
socket at `$XDG_RUNTIME_DIR/ricom-<display>.sock` (falling back to
`/tmp/ricom-<uid>-<display>.sock`), and a bind failure is non-fatal — signals still work.

```
  $ ricomctl window list
        │  build Command → connect → write one JSON line → read one JSON reply
        ▼
  ┌───────────────────────────────────────────┐
  │  $XDG_RUNTIME_DIR/ricom-<display>.sock    │
  └───────────────────────────────────────────┘
        │  (one more calloop source, beside the X fd + signals)
        ▼
  ricom (session):  accept → decode Command → dispatch(&mut App) → encode Reply → close
```

```sh
ricomctl compositor get                 # version, build, and the state of the HUD, bypass and font
ricomctl window list                    # tracked windows (id, class, opacity, geometry, title)
ricomctl window get 0x1a00007           # one window, and the effects that apply to it
ricomctl hud update --visible on        # show the FPS HUD (on|off|toggle)
ricomctl hud update --auto-move off     # stop its corner auto-hop
ricomctl bypass update off              # force compositing at fullscreen, so that effects show
ricomctl config apply                   # re-read the config (same as SIGHUP); reports a broken one
ricomctl font update ~/x.ttf --size 1.2 # change the font of on-screen text
ricomctl notification create "hello" --seconds 3   # on-screen toast (top-center; effect via [osd] open/close)
ricomctl window animate 0x1a00007 spin  # play an effect on one window
ricomctl window animate 0x1a00007 ripple amplitude=0.12 duration=4  # override effect params (keys mirror [anim])
ricomctl window animate 0x1a00007 slide edge=bottom-right  # fly in from just off-screen
ricomctl window animate 0x1a00007 drain depth=1  # drain to a point and hold; the `reset` effect restores
ricomctl transition list                # each transition's effect, and the built-in default
ricomctl transition update close drain turns=3   # choose a transition's effect
ricomctl effect list                    # schematic (start → middle → end) + params for every effect
ricomctl describe                       # what ricomctl can do, for programs (see also `schema`)
ricomctl compositor quit                # shut ricom down cleanly, after asking
```

Changes last until the configuration is applied again, except whether the HUD shows: that lasts
until you change it or ricom ends. The earlier words (`list`, `inspect`, `get`, `set`, `animate`,
`fps`, `unredir`, `font`, `notify`, `effects`, `ping`, `version`, `reload`, `quit`) still work as
shortcuts.

**In scripts:** in a pipe, or with `AI_AGENT`, `AGENT` or `CI` set, the output is JSON:
`{"metadata": …, "data": …}`. Choose another form with `--format json|jsonl|yaml|csv`, and only some
fields with `--fields id,title`; `--print0` prints one field, each value ended by a NUL. For text in
a pipe, add `--color always`. Errors go to stderr, as JSON whenever the output is, with a `hint` that
says what to run next. Window titles come from other programs: do not trust them. Nothing shows on
the screen unless you add `--toast`.

| Exit | Meaning |
|---|---|
| 0 | Done |
| 1 | Unexpected failure, a broken configuration file, or an answer of no to a question |
| 2 | Wrong usage, or a value out of range |
| 3 | No such window or font file |
| 4 | Not allowed to use the socket or to read the font |
| 6 | ricom is not running on this display |
| 7 | The running ricom is another version; log out and back in after an update |
| 8 | ricom did not answer in time |
| 9 | Not available: messages are turned off, or the backend cannot draw the effect |

**Trying first:** `--dry-run` says what a command would do and does nothing. ricom is not asked, so
a window or file that does not exist goes unnoticed. The plan also says whether the command is
`idempotent`, that is, safe to run again. `compositor quit` asks for confirmation; in a script, add
`--yes`.

**For programs and agents:** `ricomctl describe` lists every command in brief, and
`ricomctl schema [noun [verb]]` gives the JSON Schema of its values and output, its exit codes and
examples. `--format anthropic|openai|gemini|mcp` turns that into tool definitions for a model. Both
work without a running ricom. [`SKILL.md`](SKILL.md) teaches an agent to use `ricomctl`.

**Accessible output:** `--accessible` or `SPACECRAFT_A11Y=1` prints plain labeled lines, without
tables or drawings.

`ricomctl` is a thin client (no GL, nothing from the compositor but the shared `proto` crate); the wire format is
newline-delimited JSON: either a bare command, or
`{"v":10,"toast":false,"command":…}`, which gets errors as `{"error":{"code":…,"message":…}}` and
shows nothing on screen unless `toast` is true. `notification create` renders a native OSD banner via the text engine (styled under
`[osd]`). `window animate` / `transition update` drive animation overrides live (one-shot per-window + per-category);
live per-window opacity / dim overrides are still planned.

## Roadmap

Done: per-window opacity, fade in/out, left+bottom drop shadows, rounded corners, background blur
(dual-Kawase), a TOML config file with live (SIGHUP) reload, an on-demand FPS HUD (global hotkey)
built on a general text engine (runtime TrueType via `fontdue` → per-size native glyph cache; renders
any Unicode the configured font covers), per-window rules (match on class/type/title/fullscreen), a
loadavg-style 1m/5m/15m FPS + render-time meter (SIGUSR1 / HUD block), region-level occlusion
culling (skip windows/pixels hidden behind an opaque one), `use-damage` partial repaint
(EGL buffer-age; repaint only the changed region), and a composable transition-animation system —
layered primitives (opacity / scale / translate / wobble / wave / ripple / spin / drain / burn) selected per
transition (open / close / show / hide / move) by a named preset or explicit block spec, globally or per-rule: pop,
slide/drop, boing (spring-mesh spawn), wobbly-windows, burn dissolve, directional stretch/unroll,
minimize (shrink-to-point genie), a GPU spin (rotate-about-centre), a traveling wave, a radial ripple
(per-pixel refraction), and a whirlpool drain (a destructive close, or a non-destructive `animate` drain-to-a-point);
and **inactive-window dimming** (unfocused windows dim; focus from `_NET_ACTIVE_WINDOW` or X
FocusChange, per-rule exemptible); and a **Unix-socket control channel** (`ricomctl`) —
live `list` / `inspect` / `animate` / `set` / `effects` / `fps toggle` / `unredir` / `reload` over a per-`$DISPLAY` socket.
Plus **unredir-if-possible** — a lone fullscreen window bypasses the compositor and page-flips straight to
the display (live-toggled via `ricomctl bypass update`) — and an **`above`** rule that keeps matching windows
composited on top regardless of X stacking. And a second render backend: a pure-x11rb **XRender**
renderer behind the same `Backend` trait (RENDER + XFIXES, tear-free via Present, buffer-age partial
repaint), picked with `backend = "xrender"` / `--backend xrender` — effects it can't draw fall back
to a fade.

Next:

1. A third render backend, `glx` (OpenGL via GLX rather than EGL).
2. Live per-window opacity / dim overrides over `ricomctl` (animation overrides already ship via
   `animate` / `set`).

## Project posture

This fork is a **personal hobby project**, kept for its maintainer's own use.

- **No warranty, no liability:** see [`NOTICE.md`](NOTICE.md).
- **Contributions** are welcome but not guaranteed to be merged: see [`CONTRIBUTING.md`](CONTRIBUTING.md).
- **Security problems** are reported in private: see [`SECURITY.md`](SECURITY.md).
- **Assurance category C** (The Steelbore Standard §19): a failure is visible, and restarting recovers.

Fork maintained by Mohamed Hammad &lt;Mohamed.Hammad@SpacecraftSoftware.org&gt;.

## License

[MPL-2.0](LICENSE). `ricom` is a port of picom (MPL-2.0 AND MIT); data structures and GLSL are derived
from it. The parts that mirror picom's MIT files, `crates/session` and `crates/wm`, are also under the
[MIT License](LICENSES/MIT.txt). [`REUSE.toml`](REUSE.toml) has the license of every file, and
[`CREDITS.md`](CREDITS.md) says whose work this is.
