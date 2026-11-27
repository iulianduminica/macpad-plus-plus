// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document model shared by the UI, the search engine and the plugin host.
//!
//! Text is stored in a [`Rope`] of small chunks. The canonical in-memory form
//! always uses `\n` as the line terminator: CRLF and CR are normalised on load
//! and restored on save, which keeps the line index, the search engine and the
//! renderer free of end-of-line special cases (the same model Scintilla uses).

pub mod bookmarks;
pub mod brackets;
pub mod change_history;
pub mod charrange;
pub mod chars;
pub mod close;
pub mod codepages;
pub mod complete;
pub mod complete_ext;
pub mod convert;
pub mod document;
pub mod edit;
pub mod encoding;
pub mod export;
pub mod folding;
pub mod hash;
pub mod lineops;
pub mod mark_styles;
pub mod oem;
pub mod pdf;
pub mod projects;
pub mod rcfile;
pub mod rope;
pub mod runner;
pub mod styletheme;
pub mod summary;
pub mod symbols;
pub mod url;

pub use document::{BlockSel, DeleteMode, DocError, Document, MoveDir};
pub use edit::{Edit, EditKind, Transaction, UndoStack};
pub use encoding::{
    DecodedText, Eol, TextEncoding, convert_eol, decode_text, detect_eol, encode_text,
    normalize_newlines,
};
pub use lineops::SortMode;
pub use rope::{LineCol, LineIndex, Rope};

/// Largest number of characters kept in a single rope chunk.
pub const MAX_CHUNK_CHARS: usize = 4096;

pub type Result<T> = std::result::Result<T, DocError>;
