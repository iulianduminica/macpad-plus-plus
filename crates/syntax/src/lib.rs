// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Syntax highlighting: grammar detection, per-line style runs, and an
//! incremental cache that re-colours only what an edit invalidated.
//!
//! Notepad++ gets this from Lexilla's C++ lexers. Here the grammars are
//! syntect's compiled Sublime syntaxes, driven by a pure-Rust regex engine,
//! with a `ScopeStack` flowing line to line so multi-line comments and string
//! continuations colour correctly.

pub mod cache;
pub mod engine;
pub mod lexilla;
pub mod simple;
pub mod udl;

pub use cache::SyntaxCache;
pub use engine::{HighlightSession, LanguageInfo, StyleInfo, StyleRun, StyleSpec, SyntaxEngine};
pub use simple::{LANGUAGES as SIMPLE_LANGUAGES, LexState, SimpleLang};
pub use udl::{UdlError, UdlHighlighter, UdlStyles, UserLang, parse_udl};
