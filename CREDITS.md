<!--
SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
SPDX-License-Identifier: MPL-2.0
-->

# Credits

ricom builds on the work of others. The machine-readable record, per file, is
[`REUSE.toml`](REUSE.toml); the license texts are in [`LICENSES/`](LICENSES).

## ricom

- **Author:** Alireza ([@tralireza](https://github.com/tralireza))
- **Source:** <https://github.com/tralireza/ricom>
- **License:** MPL-2.0
- **Scope:** this repository is a fork of it. The compositor, its effects and `ricomctl` are
  upstream's work; the fork adds fixes, tests and project files.

## picom

- **Author:** Yuxuan Shui and the picom contributors
- **Source:** <https://github.com/yshui/picom>
- **License:** MPL-2.0 AND MIT, by file
- **Scope:** ricom is a port of picom's core, with data structures and GLSL derived from it.
  `crates/session` mirrors `src/picom.c` and `crates/wm` mirrors `src/wm/win.c`. picom
  licenses both files under MIT, with these notices:

  > Based on `compton` - Copyright (c) 2011-2013, Christopher Jeffrey\
  > Based on `xcompmgr` - Copyright (c) 2003, Keith Packard\
  > Copyright (c) 2019-2023, Yuxuan Shui

  > Copyright (c) 2011-2013, Christopher Jeffrey\
  > Copyright (c) 2013 Richard Grenville <pyxlcy@gmail.com>\
  > Copyright (c) 2018 Yuxuan Shui <yshuiv7@gmail.com>

picom's own history goes back through compton to xcompmgr; its
[`COPYING`](https://github.com/yshui/picom/blob/next/COPYING) names the contributors.
