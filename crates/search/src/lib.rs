// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Search: literal, "extended" (`\n`, `\t`, ...) and regular-expression
//! matching, plus replacement and find-in-files.
//!
//! All public positions are **character** offsets, matching `macpad-core`'s
//! rope. Byte offsets from the regex engine are translated through a
//! byte-to-char table.

pub mod doc;
pub mod files;
pub mod pattern;

pub use doc::{count, find_next, find_prev, lines_matching, replace_all, replace_one};
pub use files::{Excludes, FileMatch, ScanEvent, ScanOptions, scan_files};
pub use pattern::{Match, MatchMode, Matcher, ReplaceOptions, SearchError, SearchOptions};
