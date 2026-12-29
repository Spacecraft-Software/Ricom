<!--
SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
SPDX-License-Identifier: MPL-2.0
-->

# Contributing

This is a personal hobby project. Contributions are welcome, but what is merged is at the
maintainer's sole discretion, and a reply may take days or weeks.

**Is it about this fork?** An effect, feature or bug that upstream has too is usually better
raised with [upstream](https://github.com/tralireza/ricom), whose work this is.

## Making a change

1. Issues are turned off here. For anything beyond a small fix, email the maintainer first.
2. Keep the change small and close to upstream's style. Do not reformat existing code: the
   fork has to keep merging from upstream, which does not use `rustfmt`.
3. Run the checks listed in [`AGENTS.md`](AGENTS.md). A bug fix comes with a test that fails
   without it.
4. Open a pull request against `main` **of this repository**. GitHub may offer upstream's.

Commits use a Conventional Commits prefix (`fix:`, `feat:`, `docs:`, …), a subject of at most
72 characters in the imperative mood, and must be signed so that GitHub shows "Verified".

Report security problems as described in [`SECURITY.md`](SECURITY.md), not in public.

## License

You keep the copyright in your contribution and license it under **MPL-2.0**. Files that also
carry the MIT License (see [`REUSE.toml`](REUSE.toml)) stay under both.

**Maintainer:** Mohamed Hammad &lt;Mohamed.Hammad@SpacecraftSoftware.org&gt;
