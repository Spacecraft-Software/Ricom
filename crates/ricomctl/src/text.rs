// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! Text that other programs or people chose, made safe to print or to paste.

/// Safe for a terminal: an escape sequence in a window title, which may come from a web
/// page, must not reach it.
pub fn printable(s: &str) -> String {
    s.replace(char::is_control, "\u{fffd}")
}

/// Truncate to `n` chars with an ellipsis if longer.
pub fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).chain(['…']).collect()
    }
}

/// One word for a POSIX shell.
pub fn quote(s: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !s.is_empty() && s.chars().all(plain) { s.to_string() } else { format!("'{}'", s.replace('\'', r"'\''")) }
}
