<!--
SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
SPDX-License-Identifier: MPL-2.0
-->

# Security policy

## Reporting

Email **Mohamed.Hammad@SpacecraftSoftware.org**. Do not open a public pull request for it.
This is a hobby project: expect an acknowledgment within **14 days**.

If the problem is in upstream ricom as well, say so. It will be passed on to upstream only
with your agreement.

## Scope

Everything in this repository. Of particular interest:

- another local user reaching the control socket, above all in the `/tmp` fallback that is
  used when `XDG_RUNTIME_DIR` is not set;
- an X client that crashes, hangs or corrupts the compositor;
- text chosen by another program (a window title, say) that reaches the terminal unescaped;
- unsound `unsafe` code in `crates/backend-gl`.

Out of scope: what any X11 client can do to another by the protocol's design, such as reading
the screen, and flaws in the X server or graphics drivers.

## Supported versions

The current `main` only. There are no releases yet, and no backports.

## Disclosure

Findings are kept private until fixed, for at most **90 days** from the acknowledgment unless
both sides agree otherwise. A fix is then published as a GitHub Security Advisory, which
credits you unless you ask not to be named.
