// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The native Scintilla surface.
//!
//! Notepad++ plugins do their work by sending Scintilla messages to the editor's
//! Scintilla window. MacPad++ draws its own text, so hosting those plugins needs a
//! real Scintilla instance to receive the messages. This crate builds Scintilla
//! and Lexilla from the unmodified upstream sources and owns that window.
//!
//! Two things live here, and the difference between them is the design:
//!
//! **The surface** is a Scintilla control. A plugin's `SendMessage` lands on it,
//! and the answer is real, because the text is really in Scintilla.
//!
//! **The bridge** keeps the Scintilla buffer and MacPad++'s rope equal. The rope
//! is the editor's source of truth — it is what the undo history, the search and
//! the wrap engine all read — so every edit on either side has to be copied to the
//! other, and the copy has to not echo back.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
pub mod surface;

pub mod lex;

/// True when this build linked the native Scintilla library.
///
/// A machine with no MSVC gets a build script that warns and stops, and this is
/// false. The app then refuses to load plugins and says why, which is better than
/// loading them into a host that cannot answer a single message.
pub const NATIVE: bool = cfg!(scintilla_native);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_flag_is_a_plain_constant() {
        // The flag is read by the app to decide whether to load plugins at all, so
        // it has to be a constant the compiler can fold, not a runtime probe.
        // `cfg!` expands to a literal, which is what makes that true.
        let native: bool = NATIVE;
        assert_eq!(native, cfg!(scintilla_native));
    }
}
