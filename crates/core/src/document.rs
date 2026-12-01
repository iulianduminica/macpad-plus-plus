// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! A file being edited: rope + caret/selection + undo + encoding + EOL.
//!
//! All offsets exposed here are character offsets into the rope. View state
//! (scroll position, visible lines) deliberately lives in the text widget, not
//! here, so the same document can be shown in a split view.

use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::edit::{Edit, EditKind, Transaction, UndoStack};
use crate::encoding::{Eol, TextEncoding, decode_text, encode_text};
use crate::rope::{LineCol, Rope};

/// Refuse to load files bigger than this by default (512 MiB).
pub const DEFAULT_SIZE_LIMIT: u64 = 512 * 1024 * 1024;

/// Everything that can go wrong while loading or saving a document.
#[derive(Debug)]
pub enum DocError {
    Io {
        path: PathBuf,
        source: io::Error,
    },
    TooLarge {
        path: PathBuf,
        size: u64,
        limit: u64,
    },
    IsADirectory {
        path: PathBuf,
    },
    NoPath,
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::TooLarge { path, size, limit } => write!(
                f,
                "{} is {size} bytes, over the {limit} byte limit",
                path.display()
            ),
            Self::IsADirectory { path } => write!(f, "{} is a directory", path.display()),
            Self::NoPath => write!(f, "document has no file name yet"),
        }
    }
}

impl std::error::Error for DocError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Which way to move a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDir {
    Up,
    Down,
}

/// What a delete does where a caret is bare (a selection is always removed).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DeleteMode {
    /// Remove selections only.
    Selection,
    /// Backspace: the character before the caret.
    Back,
    /// Delete: the character after the caret.
    Forward,
}

/// A rectangular (column) selection, in line and character-**caret**-position
/// coordinates, as Scintilla's column mode and Notepad++'s Alt+drag define it:
/// a block from column 1 to column 5 covers the four characters between those
/// caret positions, exactly as a linear selection from offset 1 to 5 covers four
/// characters. Normalized so `from_line <= to_line`; the columns are normalized
/// by [`BlockSel::cols`], because dragging leftwards keeps the same block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSel {
    pub from_line: usize,
    pub from_col: usize,
    pub to_line: usize,
    pub to_col: usize,
}

impl BlockSel {
    pub fn new(a_line: usize, a_col: usize, b_line: usize, b_col: usize) -> Self {
        if a_line <= b_line {
            Self {
                from_line: a_line,
                from_col: a_col,
                to_line: b_line,
                to_col: b_col,
            }
        } else {
            Self {
                from_line: b_line,
                from_col: b_col,
                to_line: a_line,
                to_col: a_col,
            }
        }
    }

    /// The columns the block spans, left to right.
    pub fn cols(&self) -> (usize, usize) {
        (
            self.from_col.min(self.to_col),
            self.from_col.max(self.to_col),
        )
    }

    /// The lines the block covers, inclusive of the last.
    pub fn lines(&self) -> std::ops::Range<usize> {
        self.from_line..self.to_line + 1
    }
}

/// One open file.
#[derive(Clone, Debug)]
pub struct Document {
    pub rope: Rope,
    pub path: Option<PathBuf>,
    /// Notepad++'s tab colour: 1 to 5, or `None` for the default tab. Stored on
    /// the document because the colour travels with the file, not the view.
    pub tab_colour: Option<u8>,
    /// Notepad++'s pinned tab: it survives "Close All but Pinned" and stays put
    /// when tabs are dragged.
    pub pinned: bool,
    /// Notepad++'s View > Text Direction: right-to-left layout for this document.
    pub rtl: bool,
    /// Notepad++'s View > Monitoring (tail -f): follow the file as it grows.
    pub monitor: bool,
    /// When this document was opened. Notepad++'s Window menu sorts by modified
    /// time; for a file on disk that is the file's own timestamp, and for an
    /// unsaved buffer this is the fallback.
    pub opened_at: Instant,
    pub encoding: TextEncoding,
    pub eol: Eol,
    pub undo: UndoStack,
    /// Caret position, as a char offset.
    pub caret: usize,
    /// Other end of the selection. The selection is `min(anchor, caret)` ..
    /// `max(anchor, caret)`; an empty selection means the caret is alone.
    pub anchor: usize,
    pub bookmarks: BTreeSet<usize>,
    /// Lines the user has edited, for the margin marks and Go to Next Change.
    pub change_history: crate::change_history::ChangeHistory,
    /// The five token-highlight slots: ranges of characters, tinted in the
    /// editor, independent of each other and of the line marks.
    pub mark_styles: crate::mark_styles::MarkStyles,
    /// Lines marked by Search ▸ Mark. Notepad++ keeps marks separate from
    /// bookmarks, so "Mark All" does not destroy the bookmarks you set by hand.
    pub marks: BTreeSet<usize>,
    /// A rectangular (column) selection, set by Alt+drag. When it is present it
    /// takes precedence over the linear selection for copy, cut, paste and
    /// delete, as in Scintilla's column mode.
    pub block: Option<BlockSel>,
    /// Additional carets, as `(start, end)` char offsets: multi-caret editing.
    /// The primary caret is `caret`/`anchor`; every edit — typing, paste,
    /// backspace, delete — applies to all of them as one undo step.
    pub extra: Vec<(usize, usize)>,
    pub wrap: bool,
    pub read_only: bool,
    pub size_limit: u64,
    /// Byte size of the file on disk as last read or written.
    pub disk_size: Option<u64>,
    /// Modification time of that same read or write, so an edit by another
    /// program can be noticed.
    pub disk_mtime: Option<std::time::SystemTime>,
    /// Set when something that does not go through the undo stack changed the
    /// bytes that will be written (encoding, EOL style).
    dirty_flag: bool,
    /// Serial number for untitled documents ("New 1", "New 2", ...).
    pub untitled_index: usize,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            rope: Rope::new(),
            path: None,
            tab_colour: None,
            pinned: false,
            rtl: false,
            monitor: false,
            opened_at: Instant::now(),
            encoding: TextEncoding::Utf8,
            eol: Eol::default(),
            undo: UndoStack::new(),
            caret: 0,
            anchor: 0,
            bookmarks: BTreeSet::new(),
            change_history: crate::change_history::ChangeHistory::new(),
            mark_styles: crate::mark_styles::MarkStyles::new(),
            marks: BTreeSet::new(),
            block: None,
            extra: Vec::new(),
            wrap: false,
            read_only: false,
            size_limit: DEFAULT_SIZE_LIMIT,
            disk_size: None,
            disk_mtime: None,
            dirty_flag: false,
            untitled_index: 0,
        }
    }

    pub fn with_size_limit(mut self, limit: u64) -> Self {
        self.size_limit = limit;
        self
    }

    // ---- geometry -------------------------------------------------------

    #[inline]
    pub fn len(&self) -> usize {
        self.rope.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rope.is_empty()
    }

    #[inline]
    pub fn line_count(&self) -> usize {
        self.rope.line_count()
    }

    #[inline]
    pub fn caret_line_col(&self) -> LineCol {
        self.rope.offset_to_line_col(self.caret)
    }

    pub fn text(&self) -> String {
        self.rope.text()
    }

    /// The non-empty selection, or `None` when the caret is alone.
    pub fn selection(&self) -> Option<Range<usize>> {
        let (a, b) = (self.anchor.min(self.caret), self.anchor.max(self.caret));
        (a < b).then_some(a..b)
    }

    #[inline]
    pub fn has_selection(&self) -> bool {
        self.block.is_some() || self.selection().is_some()
    }

    /// Move the caret and drop the selection. A rectangular selection ends too,
    /// and so do the extra carets: moving the caret is leaving both modes.
    pub fn set_caret(&mut self, off: usize) {
        let off = off.min(self.rope.len());
        self.caret = off;
        self.anchor = off;
        self.block = None;
        self.extra.clear();
    }

    /// Set a selection; `end` becomes the caret.
    pub fn set_selection(&mut self, start: usize, end: usize) {
        self.anchor = start.min(self.rope.len());
        self.caret = end.min(self.rope.len());
        self.block = None;
        self.extra.clear();
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.rope.len();
        self.block = None;
        self.extra.clear();
    }

    /// Char range of the word containing (or nearest to) `off`.
    pub fn word_range_at(&self, off: usize) -> Range<usize> {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let len = self.rope.len();
        if len == 0 {
            return 0..0;
        }
        let at = off.min(len - 1);
        if !is_word(self.rope.char_at(at).unwrap_or(' ')) {
            // Not on a word: return the single character under the caret.
            return at..at + 1;
        }
        let mut start = at;
        while start > 0 && is_word(self.rope.char_at(start - 1).unwrap_or(' ')) {
            start -= 1;
        }
        let mut end = at + 1;
        while end < len && is_word(self.rope.char_at(end).unwrap_or(' ')) {
            end += 1;
        }
        start..end
    }

    pub fn select_word_at(&mut self, off: usize) {
        let r = self.word_range_at(off);
        self.set_selection(r.start, r.end);
    }

    /// Char range of the whole line containing `off`, terminator included.
    pub fn line_range_including_eol(&self, off: usize) -> Range<usize> {
        let ix = self.rope.line_index();
        let line = ix.line_of(off.min(self.rope.len()));
        let start = ix.starts[line];
        let end = match ix.starts.get(line + 1) {
            Some(&next) => next,
            None => self.rope.len(),
        };
        start..end
    }

    pub fn select_line_at(&mut self, off: usize) {
        let r = self.line_range_including_eol(off);
        self.set_selection(r.start, r.end);
    }

    /// Lines covered by the selection, else the caret line.
    pub fn selected_line_range(&self) -> Range<usize> {
        let ix = self.rope.line_index();
        match self.selection() {
            Some(r) => {
                let first = ix.line_of(r.start);
                // A selection ending exactly at a line start does not include
                // that line, matching editor conventions.
                let last = ix.line_of(r.end - 1);
                first..last + 1
            }
            None => {
                let line = ix.line_of(self.caret);
                line..line + 1
            }
        }
    }

    /// The range a whole-line operation applies to: the lines the selection
    /// covers, or the caret's line when there is no selection. That is
    /// Notepad++'s rule, and it is why "Sort Lines" with the caret sitting in
    /// one line sorts just that line.
    pub fn line_op_region(&self) -> Range<usize> {
        let lines = self.selected_line_range();
        let ix = self.rope.line_index();
        let start = ix.starts.get(lines.start).copied().unwrap_or(0);
        let end = ix
            .starts
            .get(lines.end)
            .copied()
            .unwrap_or(self.rope.len())
            .min(self.rope.len());
        start..end
    }

    /// Replace the text in `range` with `op(text)` as one undo step.
    pub fn apply_op_to_range(
        &mut self,
        range: Range<usize>,
        op: impl Fn(&str) -> String,
        now: Instant,
    ) {
        if range.is_empty() {
            return;
        }
        let src = self.rope.slice(range.clone());
        let out = op(&src);
        if out == src {
            return;
        }
        let mut txn = Transaction::new();
        txn.push(Edit::deletion(range.start, src));
        txn.push(Edit::insertion(range.start, out.clone()));
        let caret = range.start + out.chars().count();
        self.apply_transaction(txn, caret, now);
    }

    /// Run a whole-line operation over [`line_op_region`] as one undo step,
    /// leaving the caret at the end of the result.
    pub fn apply_line_op(&mut self, op: impl Fn(&str) -> String, now: Instant) {
        let range = self.line_op_region();
        self.apply_op_to_range(range, op, now);
    }

    /// Insert the current date or time at the caret, as Notepad++ does.
    pub fn insert_datetime(&mut self, short: bool, now: Instant) {
        self.insert_text(&crate::lineops::datetime(short), now);
    }

    // ---- rectangular (column) selection ---------------------------------

    /// Set a block selection from two (line, column) corners.
    pub fn select_block(&mut self, a_line: usize, a_col: usize, b_line: usize, b_col: usize) {
        self.block = Some(BlockSel::new(a_line, a_col, b_line, b_col));
        // The linear selection is not meaningful alongside a block; drop it so
        // the two cannot disagree about what is selected.
        let end = self.block_end_offset();
        self.caret = end;
        self.anchor = end;
    }

    pub fn clear_block(&mut self) {
        self.block = None;
    }

    pub fn has_block(&self) -> bool {
        self.block.is_some()
    }

    /// The caret offset at the block's bottom-right corner.
    fn block_end_offset(&self) -> usize {
        let Some(b) = self.block else {
            return self.caret;
        };
        let (_lo, hi) = b.cols();
        let line = b.to_line.min(self.line_count().saturating_sub(1));
        let start = self.rope.line_start(line).unwrap_or(0);
        let len = self.rope.line_len(line);
        start + hi.min(len)
    }

    /// The byte range of the block on each line it covers. A line shorter than
    /// the block's right edge contributes an empty range at its end, which is
    /// what makes typing in column mode append to short lines.
    pub fn block_ranges(&self) -> Vec<std::ops::Range<usize>> {
        let Some(b) = self.block else {
            return Vec::new();
        };
        let (lo, hi) = b.cols();
        let mut out = Vec::new();
        for line in b.lines() {
            let Some(start) = self.rope.line_start(line) else {
                continue;
            };
            let len = self.rope.line_len(line);
            let a = lo.min(len);
            let e = hi.min(len);
            if a < e {
                out.push(start + a..start + e);
            } else {
                out.push(start + a..start + a);
            }
        }
        out
    }

    /// The text inside the block, one line per document line.
    pub fn block_text(&self) -> String {
        let mut out = Vec::new();
        for r in self.block_ranges() {
            out.push(self.rope.slice(r));
        }
        out.join("\n")
    }

    /// Delete the block on every line it covers, as one undo step.
    pub fn delete_block(&mut self, now: Instant) {
        let ranges = self.block_ranges();
        if ranges.iter().all(|r| r.is_empty()) {
            return;
        }
        // Apply right-to-left so earlier offsets stay valid.
        let mut txn = Transaction::new();
        for r in ranges.iter().rev() {
            if r.is_empty() {
                continue;
            }
            let removed = self.rope.slice(r.clone());
            self.rope.remove(r.clone());
            txn.push(Edit::deletion(r.start, removed));
        }
        if txn.is_empty() {
            return;
        }
        let caret = self.block_end_offset();
        self.commit(txn, now);
        self.caret = caret.min(self.rope.len());
        self.anchor = self.caret;
        self.block = None;
    }

    /// Insert `text` at the left edge of the block on every line. A multi-line
    /// `text` distributes its lines down the block, as Notepad++'s column editor
    /// does; a single line is inserted on each line.
    pub fn insert_in_block(&mut self, text: &str, now: Instant) {
        let Some(b) = self.block else {
            self.insert_text(text, now);
            return;
        };
        let (lo, _hi) = b.cols();
        let lines: Vec<&str> = text.split('\n').collect();
        let targets: Vec<usize> = b
            .lines()
            .filter_map(|l| self.rope.line_start(l).map(|start| (start, l)))
            .map(|(start, l)| start + lo.min(self.rope.line_len(l)))
            .collect();
        // Insert bottom-up so the offsets computed above stay valid.
        let mut txn = Transaction::new();
        for (i, at) in targets.iter().enumerate().rev() {
            let piece = if lines.len() == 1 {
                lines[0]
            } else {
                lines.get(i).copied().unwrap_or("")
            };
            if piece.is_empty() {
                continue;
            }
            self.rope.insert(*at, piece);
            txn.push(Edit::insertion(*at, piece));
        }
        if txn.is_empty() {
            return;
        }
        self.commit(txn, now);
        self.block = None;
        self.caret = self.caret.min(self.rope.len());
        self.anchor = self.caret;
    }

    /// Insert one string per line, starting at `line` and column `col`, as one
    /// undo step. This is Notepad++'s column editor: the same text on every
    /// line, or a number series, inserted at a fixed column.
    pub fn insert_column(&mut self, line: usize, col: usize, pieces: &[String], now: Instant) {
        if pieces.is_empty() {
            return;
        }
        // Bottom-up, so the offsets computed for each line stay valid.
        let mut txn = Transaction::new();
        for (i, piece) in pieces.iter().enumerate().rev() {
            let l = line + i;
            let Some(start) = self.rope.line_start(l) else {
                continue;
            };
            if piece.is_empty() {
                continue;
            }
            let at = start + col.min(self.rope.line_len(l));
            self.rope.insert(at, piece);
            txn.push(Edit::insertion(at, piece.clone()));
        }
        if txn.is_empty() {
            return;
        }
        self.commit(txn, now);
        self.block = None;
        self.caret = self.caret.min(self.rope.len());
        self.anchor = self.caret;
    }

    // ---- multiple carets --------------------------------------------------

    /// Every selection: the primary plus the extra carets, sorted top to bottom
    /// and de-duplicated. An empty range is a bare caret.
    pub fn all_ranges(&self) -> Vec<Range<usize>> {
        let mut v: Vec<Range<usize>> = self
            .extra
            .iter()
            .map(|&(a, b)| (a.min(b))..(a.max(b)))
            .collect();
        match self.selection() {
            Some(p) => v.push(p),
            None => v.push(self.caret..self.caret),
        }
        v.sort_by_key(|r| (r.start, r.end));
        v.dedup();
        v
    }

    pub fn has_extra(&self) -> bool {
        !self.extra.is_empty()
    }

    /// Add a caret, or a selection, at `start..end`. Adding the same one twice
    /// is a no-op, so Ctrl+clicking the same spot does not stack carets.
    pub fn add_caret(&mut self, start: usize, end: usize) {
        let len = self.rope.len();
        let a = start.min(end).min(len);
        let b = start.max(end).min(len);
        if self.extra.iter().any(|&(x, y)| x == a && y == b) {
            return;
        }
        self.extra.push((a, b));
        self.extra.sort_by_key(|&(x, _)| x);
    }

    pub fn clear_extra(&mut self) {
        self.extra.clear();
    }

    /// Insert `text` at every caret, replacing every selection, as one undo
    /// step. The primary caret ends up at the topmost insertion.
    pub fn insert_multi(&mut self, text: &str, now: Instant) {
        let n = text.chars().count();
        let ranges = self.all_ranges();
        let mut txn = Transaction::new();
        let mut after: Vec<usize> = Vec::new();
        // Right to left, so the offsets computed for the earlier carets stay
        // valid as the text changes.
        for r in ranges.iter().rev() {
            if !r.is_empty() {
                let removed = self.rope.slice(r.clone());
                self.rope.remove(r.clone());
                txn.push(Edit::deletion(r.start, removed));
            }
            if n > 0 {
                self.rope.insert(r.start, text);
                txn.push(Edit::insertion(r.start, text.to_string()));
            }
            after.push(r.start + n);
        }
        after.reverse();
        if !txn.is_empty() {
            self.commit(txn, now);
        }
        self.extra = after.iter().skip(1).map(|&p| (p, p)).collect();
        let top = after.first().copied().unwrap_or(self.caret);
        self.caret = top.min(self.rope.len());
        self.anchor = self.caret;
        self.block = None;
    }

    /// Apply a delete to every caret as one undo step: each selection is
    /// removed, and where a caret is bare the mode decides what goes.
    pub fn delete_multi(&mut self, mode: DeleteMode, now: Instant) {
        let ranges = self.all_ranges();
        let len = self.rope.len();
        let mut txn = Transaction::new();
        let mut after: Vec<usize> = Vec::new();
        for r in ranges.iter().rev() {
            let target = if !r.is_empty() {
                Some(r.clone())
            } else {
                match mode {
                    DeleteMode::Selection => None,
                    DeleteMode::Back => {
                        if r.start > 0 {
                            Some(r.start - 1..r.start)
                        } else {
                            None
                        }
                    }
                    DeleteMode::Forward => {
                        if r.start < len {
                            Some(r.start..r.start + 1)
                        } else {
                            None
                        }
                    }
                }
            };
            let Some(t) = target else {
                after.push(r.start);
                continue;
            };
            let removed = self.rope.slice(t.clone());
            self.rope.remove(t.clone());
            txn.push(Edit::deletion(t.start, removed));
            after.push(t.start);
        }
        if txn.is_empty() {
            return;
        }
        after.reverse();
        self.commit(txn, now);
        self.extra = after.iter().skip(1).map(|&p| (p, p)).collect();
        let top = after.first().copied().unwrap_or(self.caret);
        self.caret = top.min(self.rope.len());
        self.anchor = self.caret;
        self.block = None;
    }

    /// Add a caret above (`down` false) or below every caret there is, at the
    /// same column, as Notepad++'s and VSCode's "add caret" keys do. Returns how
    /// many were added, so the caller can report a no-op at the edge of the file.
    pub fn add_caret_vertical(&mut self, down: bool) -> usize {
        let ranges = self.all_ranges();
        let lines = self.line_count();
        let mut added = 0;
        for r in &ranges {
            let lc = self.rope.offset_to_line_col(r.end);
            let line = if down {
                match lc.line.checked_add(1) {
                    Some(l) if l < lines => l,
                    _ => continue,
                }
            } else {
                if lc.line == 0 {
                    continue;
                }
                lc.line - 1
            };
            let Some(start) = self.rope.line_start(line) else {
                continue;
            };
            let len = self.rope.line_len(line);
            let off = start + lc.col.min(len);
            if self.extra.iter().any(|&(a, b)| a == off && b == off) {
                continue;
            }
            self.add_caret(off, off);
            added += 1;
        }
        added
    }

    /// Put a caret on every occurrence of the current selection — or of the word
    /// under the caret when nothing is selected — and return how many. This is
    /// Notepad++'s "Select All That Matches": the edit that follows lands on
    /// every one of them.
    pub fn select_all_that_matches(&mut self) -> usize {
        let needle = match self.selection() {
            Some(r) => self.rope.slice(r.clone()),
            None => {
                self.select_word_at(self.caret);
                match self.selection() {
                    Some(r) => self.rope.slice(r.clone()),
                    None => return 0,
                }
            }
        };
        let ne: Vec<char> = needle.chars().collect();
        if ne.is_empty() {
            return 0;
        }
        let hay: Vec<char> = self.text().chars().collect();
        // A cap keeps a one-character needle in a big file from building a
        // million carets.
        const CAP: usize = 5_000;
        let mut i = 0;
        let mut found = 0;
        while i + ne.len() <= hay.len() {
            if hay[i..i + ne.len()] == ne[..] {
                self.add_caret(i, i + ne.len());
                found += 1;
                i += ne.len();
                if found >= CAP {
                    break;
                }
            } else {
                i += 1;
            }
        }
        found
    }

    pub fn goto_line(&mut self, line: usize) {
        let line = line.min(self.line_count().saturating_sub(1));
        self.set_caret(self.rope.line_start(line).unwrap_or(0));
    }

    pub fn toggle_bookmark(&mut self) {
        let line = self.caret_line_col().line;
        if !self.bookmarks.remove(&line) {
            self.bookmarks.insert(line);
        }
    }

    // ---- bookmark line operations (Search > Bookmark) ---------------------
    //
    // Each of these replaces the whole document, which is one undo step: you
    // cut forty bookmarked lines, and Ctrl+Z brings all forty back. The
    // surviving bookmark set comes back from the pure functions in
    // `crate::bookmarks`, and is assigned after the text, because the shift
    // machinery tracks lines as they move and these operations know exactly
    // where every mark ends up.

    /// The bookmarked lines as one block of text — "Copy Bookmarked Lines".
    pub fn gather_bookmarks(&self) -> String {
        crate::bookmarks::gather(&self.rope.text(), &self.bookmarks)
    }

    /// "Cut Bookmarked Lines": the lines come back as the text to put on the
    /// clipboard, and the document keeps the rest.
    pub fn cut_bookmarked_lines(&mut self, now: Instant) -> String {
        let text = self.rope.text();
        let cut = crate::bookmarks::gather(&text, &self.bookmarks);
        let (kept, marks) = crate::bookmarks::filter(&text, &self.bookmarks, false);
        self.set_text(&kept, now);
        self.bookmarks = marks;
        cut
    }

    /// "Remove Bookmarked Lines".
    pub fn remove_bookmarked_lines(&mut self, now: Instant) {
        let text = self.rope.text();
        let (kept, marks) = crate::bookmarks::filter(&text, &self.bookmarks, false);
        self.set_text(&kept, now);
        self.bookmarks = marks;
    }

    /// "Remove Non-Bookmarked Lines": every survivor was bookmarked, so every
    /// survivor is bookmarked.
    pub fn remove_unbookmarked_lines(&mut self, now: Instant) {
        let text = self.rope.text();
        let (kept, marks) = crate::bookmarks::filter(&text, &self.bookmarks, true);
        self.set_text(&kept, now);
        self.bookmarks = marks;
    }

    /// "Paste to (Replace) Bookmarked Lines": each bookmarked line becomes
    /// `text`, which may be several lines. Returns how many lines were replaced.
    pub fn paste_to_bookmarked_lines(&mut self, text: &str, now: Instant) -> usize {
        let current = self.rope.text();
        let n = self.bookmarks.len();
        let (kept, marks) = crate::bookmarks::replace_lines(&current, &self.bookmarks, text);
        self.set_text(&kept, now);
        self.bookmarks = marks;
        n
    }

    /// "Inverse Bookmarks".
    pub fn inverse_bookmarks(&mut self) {
        let all = self.line_count();
        self.bookmarks = crate::bookmarks::inverse(&self.bookmarks, all);
    }

    /// "Clear All Bookmarks".
    pub fn clear_bookmarks(&mut self) {
        self.bookmarks.clear();
    }

    // ---- change history (Search > Change History) -------------------------

    /// The next changed line after (or before) the caret's line, wrapping.
    pub fn next_change(&self, dir: i64) -> Option<usize> {
        let from = self.caret_line_col().line;
        self.change_history.next(from, dir)
    }

    /// "Clear Change History".
    pub fn clear_change_history(&mut self) {
        self.change_history.clear();
    }

    // ---- multi-select (Edit > Multi-select All / Next) --------------------

    /// Notepad++'s Multi-select All: every occurrence of `token` becomes its own
    /// selection, the primary caret staying where it is. Returns how many
    /// carets were added.
    ///
    /// The four menu variants are the two booleans in their four combinations,
    /// so one function covers all of them and the menu is the only place the
    /// matrix is spelled out.
    pub fn select_all_occurrences(
        &mut self,
        token: &str,
        match_case: bool,
        whole_word: bool,
    ) -> usize {
        if token.is_empty() {
            return 0;
        }
        let text = self.rope.to_string();
        let hits = crate::mark_styles::find_all(&text, token, match_case, whole_word);
        let primary = self.selection();
        let mut added = 0;
        for h in hits {
            // The primary selection is already on one of them; adding it as an
            // extra caret would put two carets on the same word.
            if primary.as_ref() == Some(&h) {
                continue;
            }
            self.add_caret(h.start, h.end);
            added += 1;
        }
        added
    }

    /// Notepad++'s Multi-select Next: add the first occurrence after the
    /// right-most selection. Returns false when there is none left.
    pub fn select_next_occurrence(
        &mut self,
        token: &str,
        match_case: bool,
        whole_word: bool,
    ) -> bool {
        if token.is_empty() {
            return false;
        }
        let text = self.rope.to_string();
        let hits = crate::mark_styles::find_all(&text, token, match_case, whole_word);
        let last = self
            .all_ranges()
            .iter()
            .map(|r| r.end)
            .max()
            .unwrap_or(self.caret);
        for h in hits {
            if h.start >= last {
                self.add_caret(h.start, h.end);
                return true;
            }
        }
        false
    }

    /// Notepad++'s "Undo the Latest Added Multi-Select": drop the last extra
    /// caret. This is not the document undo - it removes a caret, not an edit.
    pub fn undo_last_multiselect(&mut self) -> bool {
        if self.extra.is_empty() {
            return false;
        }
        self.extra.pop();
        true
    }

    /// Notepad++'s "Skip Current && Go to Next Multi-select": leave the
    /// right-most selection out and move it to the next occurrence.
    pub fn skip_to_next_multiselect(
        &mut self,
        token: &str,
        match_case: bool,
        whole_word: bool,
    ) -> bool {
        if token.is_empty() || self.extra.is_empty() {
            return false;
        }
        let text = self.rope.to_string();
        let hits = crate::mark_styles::find_all(&text, token, match_case, whole_word);
        let last = self
            .all_ranges()
            .iter()
            .map(|r| r.end)
            .max()
            .unwrap_or(self.caret);
        for h in hits {
            if h.start >= last {
                // Move the last extra caret forward rather than adding one: the
                // skipped occurrence is left behind, not selected.
                self.extra.pop();
                self.add_caret(h.start, h.end);
                return true;
            }
        }
        false
    }

    /// The word under the caret, as the token for the multi-select commands.
    /// Empty when the caret is on whitespace, which is not a token.
    pub fn token_at_caret(&self) -> String {
        let r = self.word_range_at(self.caret);
        if r.start == r.end {
            return String::new();
        }
        let t = self.rope.slice(r.clone());
        if t.trim().is_empty() {
            String::new()
        } else {
            t
        }
    }

    // ---- selection tools (Search / Edit > On Selection) -------------------

    /// Notepad++'s "Select All In-between {} [] or ()": every balanced pair's
    /// contents becomes a selection. The primary caret takes the smallest region
    /// it is inside, so the selection you can see is the one you are standing in,
    /// and the rest become extra carets. Returns how many regions are selected.
    pub fn select_inbetween_all(&mut self) -> usize {
        let chars: Vec<char> = self.rope.to_string().chars().collect();
        let ranges = crate::brackets::inbetween_ranges(&chars);
        if ranges.is_empty() {
            return 0;
        }
        let mut best: Option<std::ops::Range<usize>> = None;
        for r in &ranges {
            if r.start <= self.caret && self.caret <= r.end {
                let take = match &best {
                    Some(b) => r.len() < b.len(),
                    None => true,
                };
                if take {
                    best = Some(r.clone());
                }
            }
        }
        let primary = best.unwrap_or_else(|| ranges[0].clone());
        self.set_selection(primary.start, primary.end);
        let mut n = 1;
        for r in &ranges {
            if *r != primary {
                self.add_caret(r.start, r.end);
                n += 1;
            }
        }
        n
    }

    /// Notepad++'s Redact Selection: the selected text is replaced by block
    /// characters, one per character, so the redaction keeps the shape of what it
    /// hides. `round` is the Shift variant, which uses the round block.
    ///
    /// Every selection is redacted, so hiding several secrets on one screen works
    /// in one keystroke. Returns how many characters were covered.
    pub fn redact_selection(&mut self, round: bool, now: Instant) -> usize {
        let block = if round { '\u{25cf}' } else { '\u{2588}' };
        let mut ranges = self.all_ranges();
        ranges.retain(|r| r.start != r.end);
        if ranges.is_empty() {
            return 0;
        }
        // Replace from the back so the earlier offsets stay valid.
        ranges.sort_by_key(|r| std::cmp::Reverse(r.start));
        let mut covered = 0;
        for r in ranges {
            let n = self.rope.slice(r.clone()).chars().count();
            covered += n;
            self.set_selection(r.start, r.end);
            self.delete_selection(now);
            let filler: String = std::iter::repeat_n(block, n).collect();
            self.insert_text(&filler, now);
        }
        covered
    }

    // ---- mark styles (Search > Style All Occurrences of Token) ------------

    /// Highlight every occurrence of `token` in `slot`. Returns how many.
    pub fn style_all(
        &mut self,
        token: &str,
        slot: usize,
        match_case: bool,
        whole_word: bool,
    ) -> usize {
        let text = self.rope.text();
        self.mark_styles
            .style_all(&text, token, slot, match_case, whole_word)
    }

    /// Highlight one range in `slot` — Notepad++'s "Style One Token", usually
    /// the word under the caret.
    pub fn style_one(&mut self, range: std::ops::Range<usize>, slot: usize) {
        self.mark_styles.style_one(range, slot);
    }

    /// The word under the caret, highlighted in `slot`. Returns false when the
    /// caret is not on a word — including when it is on whitespace, which
    /// `word_range_at` happily reports as a token.
    pub fn style_word_at_caret(&mut self, slot: usize) -> bool {
        let range = self.word_range_at(self.caret);
        if range.start == range.end {
            return false;
        }
        if self.rope.slice(range.clone()).trim().is_empty() {
            return false;
        }
        self.mark_styles.style_one(range, slot);
        true
    }

    pub fn clear_style(&mut self, slot: usize) {
        self.mark_styles.clear_slot(slot);
    }

    pub fn clear_all_styles(&mut self) {
        self.mark_styles.clear_all();
    }

    /// The start of the next highlight in `slot`, for Jump Up / Jump Down.
    pub fn next_styled(&self, from: usize, slot: usize, dir: i64) -> Option<usize> {
        self.mark_styles.next(from, slot, dir)
    }

    /// The highlighted text of one slot — "Copy Styled Text".
    pub fn styled_text(&self, slot: usize) -> String {
        self.mark_styles.gather(&self.rope.text(), slot)
    }

    /// The highlighted text of every slot in order, for "All Styles".
    pub fn styled_text_all(&self) -> String {
        let text = self.rope.text();
        let mut out = Vec::new();
        for slot in 0..crate::mark_styles::SLOTS {
            let g = self.mark_styles.gather(&text, slot);
            if !g.is_empty() {
                out.push(g);
            }
        }
        out.join("\n")
    }

    // ---- marks (Search > Mark) -------------------------------------------

    /// Replace the mark set.
    pub fn set_marks(&mut self, lines: impl IntoIterator<Item = usize>) {
        self.marks = lines.into_iter().collect();
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
    }

    /// Mark every unmarked line and unmark every marked one, as Notepad++'s
    /// "Inverse Marks" does.
    pub fn invert_marks(&mut self) {
        let all = (0..self.line_count()).collect::<BTreeSet<usize>>();
        self.marks = all.difference(&self.marks).copied().collect();
    }

    /// The marked lines, in document order, newline separated.
    pub fn marked_text(&self) -> String {
        let mut out = String::new();
        for line in &self.marks {
            if let Some(text) = self.rope.line_str(*line) {
                out.push_str(&text);
                out.push('\n');
            }
        }
        out
    }

    pub fn delete_marked_lines(&mut self, now: Instant) {
        let marks = self.marks.clone();
        self.keep_lines(|l| !marks.contains(&l), now);
    }

    pub fn delete_unmarked_lines(&mut self, now: Instant) {
        let marks = self.marks.clone();
        if marks.is_empty() {
            // "Delete Unmarked Lines" with nothing marked would empty the file;
            // Notepad++ requires marks for it to mean anything.
            return;
        }
        self.keep_lines(|l| marks.contains(&l), now);
    }

    /// Keep the lines `keep` accepts, in one undo step, and renumber the marks
    /// and bookmarks that survive.
    fn keep_lines(&mut self, keep: impl Fn(usize) -> bool, now: Instant) {
        let count = self.line_count();
        // The rope's convention: a document ending in a newline has an empty
        // last line. Reconstruct the terminator from that, not from a copy of
        // the whole text - and do not emit that phantom line as content, which
        // is what adds a stray newline at the end.
        let trailing = count > 1 && self.rope.line_str(count - 1).is_some_and(|s| s.is_empty());
        let last = if trailing { count - 1 } else { count };
        let mut kept_lines: Vec<String> = Vec::with_capacity(last);
        let mut new_marks = BTreeSet::new();
        let mut new_bookmarks = BTreeSet::new();
        for line in 0..last {
            if !keep(line) {
                continue;
            }
            if let Some(text) = self.rope.line_str(line) {
                kept_lines.push(text.into_owned());
            }
            let idx = kept_lines.len() - 1;
            if self.marks.contains(&line) {
                new_marks.insert(idx);
            }
            if self.bookmarks.contains(&line) {
                new_bookmarks.insert(idx);
            }
        }
        if kept_lines.len() == last {
            return;
        }
        let mut out = kept_lines.join("\n");
        if trailing && !kept_lines.is_empty() {
            out.push('\n');
        }
        self.set_text(&out, now);
        self.marks = new_marks;
        self.bookmarks = new_bookmarks;
    }

    /// The next marked line after (or before) `from`, wrapping at the ends.
    pub fn next_mark(&self, from: usize, dir: i64) -> Option<usize> {
        if self.marks.is_empty() {
            return None;
        }
        if dir > 0 {
            self.marks
                .range(from + 1..)
                .next()
                .copied()
                .or_else(|| self.marks.iter().next().copied())
        } else {
            self.marks
                .range(..from)
                .next_back()
                .copied()
                .or_else(|| self.marks.iter().next_back().copied())
        }
    }

    // ---- editing --------------------------------------------------------

    /// Apply one edit, record its inverse, and put the caret at `caret`.
    pub fn apply_edit(&mut self, edit: Edit, caret: usize, now: Instant) {
        if edit.is_empty() {
            return;
        }
        self.apply_transaction(Transaction::from_edits([edit]), caret, now);
    }

    /// Record an applied transaction: the change-history mark, then the undo
    /// step. Every edit path in this file ends here, which is the point — the
    /// history has to see every change, and eight call sites that each remember
    /// to do two things is eight places to forget one.
    ///
    /// The line numbers are read from the rope **after** the edit, deliberately:
    /// for an insertion the offset is where the new text now starts, and for a
    /// deletion it is the line that moved into the gap. Both are the position
    /// the margin wants. The line counts come from the newlines in the
    /// transaction's own text, so no pre-edit state is needed.
    fn commit(&mut self, txn: Transaction, now: Instant) {
        if !txn.is_empty() {
            let first_at = txn.edits.iter().map(|e| e.at).min().unwrap_or(0);
            let first_line = txn
                .edits
                .iter()
                .map(|e| self.rope.offset_to_line_col(e.at).line)
                .min()
                .unwrap_or(0);
            let mut inserted_text = String::new();
            let mut removed_text = String::new();
            for e in &txn.edits {
                match e.kind {
                    EditKind::Insert => inserted_text.push_str(&e.text),
                    EditKind::Delete => removed_text.push_str(&e.text),
                }
            }
            self.change_history.record_edit(
                first_line,
                removed_text.matches('\n').count(),
                inserted_text.matches('\n').count(),
                &inserted_text,
            );
            // The token highlights are character ranges, so they move by
            // characters. One shift per transaction, from the first edit's
            // offset: a multi-caret paste moves every highlight as if the whole
            // change happened in one place, which is coarse in exactly the way
            // the change-history mark is, and the two agree.
            self.mark_styles.shift(
                first_at,
                removed_text.chars().count(),
                inserted_text.chars().count(),
            );
        }
        self.undo.record(txn, now);
    }

    /// Apply several edits as one undo step.
    pub fn apply_transaction(&mut self, txn: Transaction, caret: usize, now: Instant) {
        if txn.is_empty() {
            return;
        }
        txn.apply(&mut self.rope);
        self.commit(txn, now);
        let caret = caret.min(self.rope.len());
        self.caret = caret;
        self.anchor = caret;
    }

    /// Insert `text` at the caret, replacing the selection if there is one.
    /// CRLF and CR in the inserted text are normalised to `\n`. With a
    /// rectangular selection active, the text goes into the block's column on
    /// every line it covers, as Notepad++'s column mode does.
    pub fn insert_text(&mut self, text: &str, now: Instant) {
        let text = crate::encoding::normalize_newlines(text);
        if self.block.is_some() {
            self.insert_in_block(&text, now);
            return;
        }
        // With extra carets, the text goes in at every one of them.
        if self.has_extra() {
            self.insert_multi(&text, now);
            return;
        }
        let text = text.as_ref();
        let mut txn = Transaction::new();
        let mut caret = self.caret;
        if let Some(sel) = self.selection() {
            let removed = self.rope.remove(sel.clone());
            txn.push(Edit::deletion(sel.start, removed));
            caret = sel.start;
        }
        if !text.is_empty() {
            self.rope.insert(caret, text);
            txn.push(Edit::insertion(caret, text));
            caret += text.chars().count();
        }
        self.commit(txn, now);
        let caret = caret.min(self.rope.len());
        self.caret = caret;
        self.anchor = caret;
    }

    /// Insert in **overwrite** mode: typing replaces the character after the
    /// caret instead of pushing it along. Three things are deliberately left
    /// alone, because that is what OVR means to people: a selection is replaced
    /// as usual, a multi-line insert (a paste) is inserted as usual, and the
    /// caret never eats a line break — it stops overwriting at the end of the
    /// line and simply inserts from there.
    pub fn insert_overwrite(&mut self, text: &str, now: Instant) {
        let text = crate::encoding::normalize_newlines(text);
        if text.contains('\n')
            || self.block.is_some()
            || self.has_extra()
            || self.selection().is_some()
        {
            self.insert_text(&text, now);
            return;
        }
        let n = text.chars().count();
        if n == 0 {
            return;
        }
        let line = self.rope.offset_to_line_col(self.caret).line;
        let line_end = self.rope.line_end(line).unwrap_or(self.caret);
        let over = line_end.saturating_sub(self.caret).min(n);
        let mut txn = Transaction::new();
        if over > 0 {
            let removed = self.rope.remove(self.caret..self.caret + over);
            txn.push(Edit::deletion(self.caret, removed));
        }
        self.rope.insert(self.caret, &text);
        txn.push(Edit::insertion(self.caret, text));
        self.commit(txn, now);
        let caret = (self.caret + n).min(self.rope.len());
        self.caret = caret;
        self.anchor = caret;
    }

    /// Insert `text` at `at` without moving the caret (used by plugins).
    pub fn insert_at(&mut self, at: usize, text: &str, now: Instant) {
        let text = crate::encoding::normalize_newlines(text);
        let at = at.min(self.rope.len());
        let chars = text.chars().count();
        self.apply_edit(Edit::insertion(at, text.into_owned()), at + chars, now);
    }

    pub fn delete_selection(&mut self, now: Instant) {
        if self.block.is_some() {
            self.delete_block(now);
            return;
        }
        if self.has_extra() {
            self.delete_multi(DeleteMode::Selection, now);
            return;
        }
        let Some(sel) = self.selection() else { return };
        self.apply_edit(
            Edit::deletion(sel.start, self.rope.slice(sel.clone())),
            sel.start,
            now,
        );
    }

    /// Backspace: delete the selection, else the character before the caret.
    pub fn backspace(&mut self, now: Instant) {
        if self.has_extra() {
            self.delete_multi(DeleteMode::Back, now);
            return;
        }
        if self.has_selection() {
            self.delete_selection(now);
            return;
        }
        if self.caret == 0 {
            return;
        }
        let at = self.caret - 1;
        let removed = self.rope.slice(at..self.caret);
        self.apply_edit(Edit::deletion(at, removed), at, now);
    }

    /// Delete key: delete the selection, else the character after the caret.
    pub fn delete_forward(&mut self, now: Instant) {
        if self.has_extra() {
            self.delete_multi(DeleteMode::Forward, now);
            return;
        }
        if self.has_selection() {
            self.delete_selection(now);
            return;
        }
        if self.caret >= self.rope.len() {
            return;
        }
        let at = self.caret;
        let removed = self.rope.slice(at..at + 1);
        self.apply_edit(Edit::deletion(at, removed), at, now);
    }

    /// Delete the whole caret line, terminator included.
    pub fn delete_line(&mut self, now: Instant) {
        let r = self.line_range_including_eol(self.caret);
        if r.is_empty() {
            return;
        }
        let removed = self.rope.slice(r.clone());
        self.apply_edit(Edit::deletion(r.start, removed), r.start, now);
    }

    /// Copy the caret line (or the selection's lines) directly below.
    pub fn duplicate_line(&mut self, now: Instant) {
        let lines = self.selected_line_range();
        let start = self.rope.line_start(lines.start).unwrap_or(0);
        let end = self.rope.line_start(lines.end).unwrap_or(self.rope.len());
        if start >= end {
            return;
        }
        let block = self.rope.slice(start..end);
        let block_len = block.chars().count();
        self.apply_edit(Edit::insertion(end, block), self.caret + block_len, now);
    }

    /// Swap the caret line (or the selected block) with its neighbour.
    pub fn move_line(&mut self, dir: MoveDir, now: Instant) {
        let lines = self.selected_line_range();
        let ix = self.rope.line_index();
        let count = ix.line_count();

        let (region, new_text, caret) = match dir {
            MoveDir::Up if lines.start > 0 => {
                let above_start = ix.starts[lines.start - 1];
                let block_start = ix.starts[lines.start];
                let block_end = ix.starts[lines.end].min(self.rope.len());
                let block = self.rope.slice(block_start..block_end);
                let above = self.rope.slice(above_start..block_start);
                let merged = format!("{block}{above}");
                (
                    above_start..block_end,
                    merged.clone(),
                    above_start + (self.caret - block_start),
                )
            }
            MoveDir::Down if lines.end < count => {
                let block_start = ix.starts[lines.start];
                let block_end = ix.starts[lines.end].min(self.rope.len());
                let below_end = ix
                    .starts
                    .get(lines.end + 1)
                    .copied()
                    .unwrap_or(self.rope.len());
                let block = self.rope.slice(block_start..block_end);
                let below = self.rope.slice(block_end..below_end);
                let merged = format!("{below}{block}");
                let caret = block_start + below.chars().count() + (self.caret - block_start);
                (block_start..below_end, merged, caret)
            }
            _ => return,
        };

        let old = self.rope.slice(region.clone());
        let mut txn = Transaction::new();
        txn.push(Edit::deletion(region.start, old));
        txn.push(Edit::insertion(region.start, new_text));
        self.apply_transaction(txn, caret, now);
    }

    /// Tab: indent every selected line, or insert a tab at the caret.
    pub fn indent(&mut self, now: Instant) {
        if !self.has_selection() {
            self.insert_text("\t", now);
            return;
        }
        let lines = self.selected_line_range();
        let mut txn = Transaction::new();
        let mut caret_shift = 0usize;
        // Descending order: an insertion at a line start shifts every later
        // offset, so edits must be applied from the bottom of the block up.
        for line in lines.clone().rev() {
            let at = self.rope.line_start(line).unwrap_or(0);
            txn.push(Edit::insertion(at, "\t"));
            if at < self.caret {
                caret_shift += 1;
            }
        }
        let caret = (self.caret + caret_shift).min(self.rope.len());
        self.apply_transaction(txn, caret, now);
    }

    /// Shift+Tab: remove one leading tab, or up to `tab_width` spaces, from
    /// every selected line.
    pub fn outdent(&mut self, tab_width: usize, now: Instant) {
        let lines = self.selected_line_range();
        let mut txn = Transaction::new();
        let mut removed_total = 0usize;
        for line in lines.rev() {
            let start = self.rope.line_start(line).unwrap_or(0);
            let text = self
                .rope
                .line_str(line)
                .map(|s| s.into_owned())
                .unwrap_or_default();
            let cut = if text.starts_with('\t') {
                1
            } else {
                text.chars()
                    .take_while(|c| *c == ' ')
                    .count()
                    .min(tab_width)
            };
            if cut > 0 {
                let range = start..start + cut;
                txn.push(Edit::deletion(range.start, self.rope.slice(range)));
                if start < self.caret {
                    removed_total += cut;
                }
            }
        }
        if txn.is_empty() {
            return;
        }
        let caret = self.caret.saturating_sub(removed_total);
        self.apply_transaction(txn, caret, now);
    }

    /// Replace the whole buffer (used by plugins and by "convert encoding").
    pub fn set_text(&mut self, text: &str, now: Instant) {
        let old = self.rope.text();
        let new = text.to_string();
        if old == new {
            return;
        }
        let mut txn = Transaction::new();
        txn.push(Edit::deletion(0, old));
        txn.push(Edit::insertion(0, new.clone()));
        self.apply_transaction(txn, new.chars().count().min(self.caret), now);
    }

    // ---- undo -----------------------------------------------------------

    pub fn undo(&mut self, now: Instant) -> bool {
        let _ = now;
        let Some(inverse) = self.undo.undo(&mut self.rope) else {
            return false;
        };
        let caret = inverse
            .edits
            .last()
            .map(|e| match e.kind {
                crate::edit::EditKind::Insert => e.end(),
                crate::edit::EditKind::Delete => e.at,
            })
            .unwrap_or(0);
        self.set_caret(caret);
        true
    }

    pub fn redo(&mut self, now: Instant) -> bool {
        let _ = now;
        let Some(txn) = self.undo.redo(&mut self.rope) else {
            return false;
        };
        let caret = txn
            .edits
            .last()
            .map(|e| match e.kind {
                crate::edit::EditKind::Insert => e.end(),
                crate::edit::EditKind::Delete => e.at,
            })
            .unwrap_or(0);
        self.set_caret(caret);
        true
    }

    // ---- files ----------------------------------------------------------

    /// Read `path` into this document, discarding undo history.
    pub fn load(&mut self, path: &Path) -> Result<(), DocError> {
        let meta = std::fs::metadata(path).map_err(|source| DocError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if meta.is_dir() {
            return Err(DocError::IsADirectory {
                path: path.to_path_buf(),
            });
        }
        if meta.len() > self.size_limit {
            return Err(DocError::TooLarge {
                path: path.to_path_buf(),
                size: meta.len(),
                limit: self.size_limit,
            });
        }
        let bytes = std::fs::read(path).map_err(|source| DocError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let decoded = decode_text(&bytes);
        self.rope = Rope::from_text(&decoded.text);
        self.encoding = decoded.encoding;
        self.eol = decoded.eol;
        self.path = Some(path.to_path_buf());
        self.disk_size = Some(bytes.len() as u64);
        self.disk_mtime = meta.modified().ok();
        self.read_only = meta.permissions().readonly();
        self.undo.clear();
        self.bookmarks.clear();
        self.caret = 0;
        self.anchor = 0;
        self.dirty_flag = false;
        self.undo.mark_saved();
        Ok(())
    }

    /// Write the document, to `path` when given, else to its current file.
    pub fn save(&mut self, path: Option<&Path>) -> Result<PathBuf, DocError> {
        let target = path
            .map(PathBuf::from)
            .or_else(|| self.path.clone())
            .ok_or(DocError::NoPath)?;
        let text = self.rope.text();
        let bytes = encode_text(&text, self.encoding.clone(), self.eol);
        std::fs::write(&target, &bytes).map_err(|source| DocError::Io {
            path: target.clone(),
            source,
        })?;
        self.path = Some(target.clone());
        self.disk_size = Some(bytes.len() as u64);
        self.disk_mtime = std::fs::metadata(&target).and_then(|m| m.modified()).ok();
        self.mark_saved();
        Ok(target)
    }

    /// True when the file on disk no longer matches what this buffer was read
    /// from or written to - a different size, or a newer modification time.
    /// A file that has gone missing counts as changed, so the user learns that
    /// rather than discovering it on save.
    pub fn changed_on_disk(&self) -> bool {
        let Some(path) = self.path.as_ref() else {
            return false;
        };
        match std::fs::metadata(path) {
            Ok(meta) => {
                if self.disk_size != Some(meta.len()) {
                    return true;
                }
                match (self.disk_mtime, meta.modified()) {
                    (Some(known), Ok(now)) => now != known,
                    // No mtime available from this filesystem: the size
                    // comparison above is all there is.
                    _ => false,
                }
            }
            Err(_) => true,
        }
    }

    // ---- state ----------------------------------------------------------

    /// True when the buffer differs from the last saved state. Comparing the
    /// undo sequence number against the save point means undoing back to the
    /// save point clears the flag, as in Notepad++.
    pub fn is_modified(&self) -> bool {
        self.undo.is_dirty() || self.dirty_flag
    }

    pub fn mark_saved(&mut self) {
        self.undo.mark_saved();
        self.dirty_flag = false;
    }

    /// Mark the buffer as having unsaved changes that did not go through the
    /// undo stack — a restored draft, for instance.
    pub fn mark_dirty(&mut self) {
        self.dirty_flag = true;
    }

    pub fn set_encoding(&mut self, encoding: TextEncoding) {
        if encoding != self.encoding {
            self.encoding = encoding;
            self.dirty_flag = true;
        }
    }

    pub fn set_eol(&mut self, eol: Eol) {
        if eol != self.eol {
            self.eol = eol;
            self.dirty_flag = true;
        }
    }

    /// Name for the tab and the title bar.
    pub fn display_name(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string()),
            None if self.untitled_index > 0 => format!("New {}", self.untitled_index),
            None => "New".into(),
        }
    }

    pub fn full_path_display(&self) -> String {
        self.path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| self.display_name())
    }
}

/// Notepad++'s Window ▸ Sort By orders, as a key the app can sort on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocSortOrder {
    Name,
    Path,
    Type,
    Size,
    Modified,
}

/// Notepad++'s five tab colours, as RGB. Upstream exposes these as editable
/// style entries in the Style Configurator; the values here are its defaults,
/// chosen so all five read clearly on a dark tab strip and against each other.
pub const TAB_COLOURS: [(u8, u8, u8); 5] = [
    (224, 106, 96),  // 1 red
    (229, 192, 90),  // 2 yellow
    (78, 201, 122),  // 3 green
    (90, 165, 224),  // 4 blue
    (184, 122, 224), // 5 purple
];

/// The comparable key for one document under one order. Ascending is the
/// natural direction; the caller reverses for descending.
///
/// The time is the file's own modification time, and `None` for a document with
/// no file — an unsaved buffer has no timestamp on disk, which is a real blind
/// spot in Notepad++'s list too, and is easier to see stated as a type.
pub fn doc_sort_key(
    d: &Document,
    order: DocSortOrder,
) -> (String, usize, Option<std::time::SystemTime>) {
    let text = |s: String| (s.to_lowercase(), 0usize, None);
    match order {
        DocSortOrder::Name => text(d.display_name()),
        DocSortOrder::Path => text(
            d.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ),
        DocSortOrder::Type => text(
            d.path
                .as_ref()
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        DocSortOrder::Size => (String::new(), d.len(), None),
        DocSortOrder::Modified => (
            String::new(),
            0,
            d.path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change_history::ChangeKind;

    fn doc(s: &str) -> Document {
        let mut d = Document::new();
        d.rope = Rope::from_text(s);
        d.mark_saved();
        d
    }

    fn tmp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("macpad-test-{}-{name}", std::process::id()));
        p
    }

    #[test]
    fn typing_then_undo_restores_and_clears_modified() {
        let mut d = doc("");
        let t = Instant::now();
        d.insert_text("hello", t);
        assert_eq!(d.text(), "hello");
        assert_eq!(d.caret, 5);
        assert!(d.is_modified());
        d.undo(t);
        assert_eq!(d.text(), "");
        assert!(
            !d.is_modified(),
            "undo back to the save point clears the flag"
        );
        d.redo(t);
        assert_eq!(d.text(), "hello");
        assert!(d.is_modified());
    }

    #[test]
    fn typing_over_a_selection_is_one_undo_step() {
        let mut d = doc("0123456789");
        let t = Instant::now();
        d.set_selection(2, 5);
        d.insert_text("X", t);
        assert_eq!(d.text(), "01X56789");
        d.undo(t);
        assert_eq!(d.text(), "0123456789");
    }

    #[test]
    fn backspace_and_delete() {
        let mut d = doc("abc");
        let t = Instant::now();
        d.set_caret(0);
        d.backspace(t);
        assert_eq!(d.text(), "abc");
        d.set_caret(1);
        d.backspace(t);
        assert_eq!(d.text(), "bc");
        assert_eq!(d.caret, 0);
        d.set_caret(1);
        d.delete_forward(t);
        assert_eq!(d.text(), "b");
        d.delete_forward(t);
        assert_eq!(d.text(), "b");
    }

    #[test]
    fn inserted_text_is_normalised_to_lf() {
        let mut d = Document::new();
        let t = Instant::now();
        d.insert_text("one\r\ntwo\rthree\n", t);
        assert_eq!(d.text(), "one\ntwo\nthree\n");
        assert_eq!(d.line_count(), 4);
    }

    #[test]
    fn word_ranges() {
        let d = doc("let foo_bar = 42;");
        assert_eq!(d.word_range_at(4), 4..11);
        assert_eq!(d.word_range_at(10), 4..11);
        assert_eq!(d.word_range_at(15), 14..16);
        assert_eq!(d.word_range_at(3), 3..4);
        assert_eq!(doc("").word_range_at(0), 0..0);
    }

    #[test]
    fn duplicate_and_delete_line() {
        let mut d = doc("one\ntwo\nthree\n");
        let t = Instant::now();
        d.set_caret(5); // inside "two"
        d.duplicate_line(t);
        assert_eq!(d.text(), "one\ntwo\ntwo\nthree\n");
        d.undo(t);
        assert_eq!(d.text(), "one\ntwo\nthree\n");
        d.set_caret(5);
        d.delete_line(t);
        assert_eq!(d.text(), "one\nthree\n");
    }

    #[test]
    fn move_line_up_and_down() {
        let mut d = doc("a\nb\nc\n");
        let t = Instant::now();
        d.set_caret(2); // line 1 ("b")
        d.move_line(MoveDir::Up, t);
        assert_eq!(d.text(), "b\na\nc\n");
        d.undo(t);
        assert_eq!(d.text(), "a\nb\nc\n");
        d.set_caret(2);
        d.move_line(MoveDir::Down, t);
        assert_eq!(d.text(), "a\nc\nb\n");
    }

    #[test]
    fn indent_and_outdent_block() {
        let mut d = doc("aa\nbb\ncc");
        let t = Instant::now();
        d.set_selection(0, 7);
        d.indent(t);
        assert_eq!(d.text(), "\taa\n\tbb\n\tcc");
        d.set_selection(0, 10);
        d.outdent(4, t);
        assert_eq!(d.text(), "aa\nbb\ncc");
        d.undo(t);
        assert_eq!(d.text(), "\taa\n\tbb\n\tcc");
    }

    #[test]
    fn outdent_strips_up_to_tab_width_spaces() {
        let mut d = doc("    indented\n");
        let t = Instant::now();
        d.set_caret(6);
        d.outdent(2, t);
        assert_eq!(d.text(), "  indented\n");
    }

    #[test]
    fn save_and_load_round_trip_keeps_encoding_and_eol() {
        let path = tmp("roundtrip.txt");
        let mut d = Document::new();
        let t = Instant::now();
        d.insert_text("one\r\ntwo\r\n", t); // typed text is normalised
        assert_eq!(d.text(), "one\ntwo\n");
        d.eol = Eol::CrLf;
        d.encoding = TextEncoding::Utf8Bom;
        let saved = d.save(Some(&path)).unwrap();
        assert!(!d.is_modified());
        let bytes = std::fs::read(&saved).unwrap();
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        assert!(bytes.windows(2).any(|w| w == b"\r\n"));

        let mut d2 = Document::new();
        d2.load(&path).unwrap();
        assert_eq!(d2.encoding, TextEncoding::Utf8Bom);
        assert_eq!(d2.eol, Eol::CrLf);
        assert_eq!(d2.text(), "one\ntwo\n");
        assert!(!d2.is_modified());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_rejects_directories_and_oversized_files() {
        let mut d = Document::new();
        let dir_err = d.load(Path::new(".")).unwrap_err();
        assert!(matches!(dir_err, DocError::IsADirectory { .. }));

        let path = tmp("tiny-limit.txt");
        std::fs::write(&path, b"0123456789").unwrap();
        let mut d = Document::new().with_size_limit(4);
        let err = d.load(&path).unwrap_err();
        assert!(matches!(
            err,
            DocError::TooLarge {
                size: 10,
                limit: 4,
                ..
            }
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn set_text_is_undoable() {
        let mut d = doc("old");
        let t = Instant::now();
        d.set_text("new", t);
        assert_eq!(d.text(), "new");
        d.undo(t);
        assert_eq!(d.text(), "old");
    }

    #[test]
    fn bookmarks_and_line_ranges() {
        let mut d = doc("a\nb\nc");
        d.set_caret(2);
        d.toggle_bookmark();
        assert!(d.bookmarks.contains(&1));
        d.toggle_bookmark();
        assert!(d.bookmarks.is_empty());
        assert_eq!(d.line_range_including_eol(2), 2..4);
        assert_eq!(d.line_range_including_eol(4), 4..5);
    }

    #[test]
    fn cutting_bookmarked_lines_removes_them_and_returns_them() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.goto_line(0);
        d.toggle_bookmark();
        d.goto_line(2);
        d.toggle_bookmark();
        let cut = d.cut_bookmarked_lines(Instant::now());
        assert_eq!(cut, "one\nthree", "in document order");
        assert_eq!(d.text(), "two\nfour");
        assert!(d.bookmarks.is_empty(), "the marked lines are gone");
    }

    #[test]
    fn removing_unbookmarked_lines_keeps_every_survivor_bookmarked() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.goto_line(1);
        d.toggle_bookmark();
        d.goto_line(3);
        d.toggle_bookmark();
        d.remove_unbookmarked_lines(Instant::now());
        assert_eq!(d.text(), "two\nfour");
        let marks: Vec<usize> = d.bookmarks.iter().copied().collect();
        assert_eq!(marks, vec![0, 1], "the survivors moved up and stay marked");
    }

    #[test]
    fn removing_bookmarked_lines_leaves_the_rest_unmarked() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.goto_line(1);
        d.toggle_bookmark();
        d.remove_bookmarked_lines(Instant::now());
        assert_eq!(d.text(), "one\nthree\nfour");
        assert!(d.bookmarks.is_empty());
    }

    #[test]
    fn pasting_into_bookmarked_lines_grows_the_document() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.goto_line(1);
        d.toggle_bookmark();
        let n = d.paste_to_bookmarked_lines("x\ny", Instant::now());
        assert_eq!(n, 1, "one line was replaced");
        assert_eq!(d.text(), "one\nx\ny\nthree\nfour");
        let marks: Vec<usize> = d.bookmarks.iter().copied().collect();
        assert_eq!(
            marks,
            vec![1],
            "the mark sits on the first line of the block"
        );
    }

    #[test]
    fn inverse_bookmarks_flips_over_the_line_count() {
        let mut d = doc("a\nb\nc\nd");
        d.goto_line(1);
        d.toggle_bookmark();
        d.inverse_bookmarks();
        let marks: Vec<usize> = d.bookmarks.iter().copied().collect();
        assert_eq!(marks, vec![0, 2, 3]);
        d.inverse_bookmarks();
        let back: Vec<usize> = d.bookmarks.iter().copied().collect();
        assert_eq!(back, vec![1], "and flipping again is the original");
    }

    #[test]
    fn clearing_bookmarks_leaves_the_text_alone() {
        let mut d = doc("a\nb\nc");
        d.goto_line(1);
        d.toggle_bookmark();
        d.clear_bookmarks();
        assert!(d.bookmarks.is_empty());
        assert_eq!(d.text(), "a\nb\nc", "clearing marks is not an edit");
    }

    #[test]
    fn a_bookmark_line_operation_is_one_undo_step() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.goto_line(0);
        d.toggle_bookmark();
        d.goto_line(2);
        d.toggle_bookmark();
        d.remove_bookmarked_lines(Instant::now());
        assert_eq!(d.text(), "two\nfour");
        d.undo(Instant::now());
        assert_eq!(
            d.text(),
            "one\ntwo\nthree\nfour",
            "one press brings it all back"
        );
        // The bookmark set is not part of the undo record, so the marks do not
        // come back with the lines. Notepad++ restores them; this is the one
        // place the two differ, and it is worth knowing out loud.
    }

    #[test]
    fn gathering_bookmarks_on_an_empty_set_is_empty() {
        let d = doc("a\nb");
        assert_eq!(d.gather_bookmarks(), "");
    }

    #[test]
    fn typing_marks_the_line_you_typed_on() {
        let mut d = doc("one\ntwo\nthree");
        d.goto_line(1);
        d.insert_text("X", Instant::now());
        assert_eq!(
            d.change_history.kind_at(1),
            Some(ChangeKind::Modified),
            "an in-line edit is a modification, not an added line"
        );
        assert_eq!(
            d.change_history.kind_at(0),
            None,
            "the lines around it are clean"
        );
        assert_eq!(d.change_history.kind_at(2), None);
    }

    #[test]
    fn pressing_enter_adds_a_line_and_marks_it_added() {
        let mut d = doc("one\ntwo\nthree");
        d.goto_line(1);
        d.insert_text("\n", Instant::now());
        assert_eq!(d.line_count(), 4, "the document grew a line");
        assert_eq!(d.change_history.kind_at(1), Some(ChangeKind::Added));
    }

    #[test]
    fn deleting_a_line_marks_the_position_it_happened_at() {
        let mut d = doc("one\ntwo\nthree");
        let range = d.line_range_including_eol(4);
        d.set_selection(range.start, range.end);
        d.delete_selection(Instant::now());
        assert_eq!(d.text(), "one\nthree");
        assert_eq!(d.change_history.kind_at(1), Some(ChangeKind::Deleted));
    }

    #[test]
    fn change_marks_move_when_lines_are_inserted_above_them() {
        let mut d = doc("one\ntwo\nthree");
        d.goto_line(2);
        d.insert_text("X", Instant::now());
        assert_eq!(d.change_history.kind_at(2), Some(ChangeKind::Modified));
        d.goto_line(0);
        d.insert_text("zero\n", Instant::now());
        assert_eq!(
            d.change_history.kind_at(3),
            Some(ChangeKind::Modified),
            "the mark walked down with its line"
        );
        assert_eq!(
            d.change_history.kind_at(2),
            None,
            "and not at the old position"
        );
    }

    #[test]
    fn next_change_walks_the_marks_from_the_caret() {
        let mut d = doc("a\nb\nc\nd\ne");
        d.goto_line(1);
        d.insert_text("X", Instant::now());
        d.goto_line(3);
        d.insert_text("Y", Instant::now());
        d.goto_line(0);
        assert_eq!(d.next_change(1), Some(1));
        d.goto_line(2);
        assert_eq!(d.next_change(1), Some(3));
        d.goto_line(4);
        assert_eq!(d.next_change(1), Some(1), "wraps");
        assert_eq!(d.next_change(-1), Some(3), "and wraps backwards");
    }

    #[test]
    fn clearing_change_history_empties_the_marks() {
        let mut d = doc("a\nb");
        d.goto_line(0);
        d.insert_text("X", Instant::now());
        assert!(!d.change_history.is_empty());
        d.clear_change_history();
        assert!(d.change_history.is_empty());
        assert_eq!(d.next_change(1), None);
    }

    #[test]
    fn undo_restores_the_text_and_leaves_the_marks() {
        // The honest gap: Scintilla keeps markers in its undo buffer, ours live
        // beside the document. Stated as a test so it is a known limit, not a
        // surprise.
        let mut d = doc("a\nb\nc");
        d.goto_line(1);
        d.insert_text("X", Instant::now());
        d.undo(Instant::now());
        assert_eq!(d.text(), "a\nb\nc", "the text came back");
        assert_eq!(
            d.change_history.kind_at(1),
            Some(ChangeKind::Modified),
            "the mark did not"
        );
    }

    #[test]
    fn styling_all_occurrences_marks_every_match() {
        let mut d = doc("cat dog cat");
        assert_eq!(d.style_all("cat", 0, true, true), 2);
        assert_eq!(d.mark_styles.count(0), 2);
        assert_eq!(d.mark_styles.count(1), 0, "the other slots stay empty");
    }

    #[test]
    fn a_highlight_moves_when_text_is_inserted_before_it() {
        let mut d = doc("cat dog cat");
        d.style_all("cat", 0, true, true);
        let before: Vec<std::ops::Range<usize>> = d.mark_styles.ranges(0).to_vec();
        d.set_caret(0);
        d.insert_text("xx ", Instant::now());
        let after: Vec<std::ops::Range<usize>> = d.mark_styles.ranges(0).to_vec();
        assert_eq!(after.len(), 2, "both highlights survived");
        assert_eq!(
            after[0].start,
            before[0].start + 3,
            "and moved right by the insert"
        );
        assert_eq!(after[1].start, before[1].start + 3);
    }

    #[test]
    fn editing_inside_a_highlight_drops_that_highlight() {
        let mut d = doc("cat dog cat");
        d.style_all("cat", 0, true, true);
        d.set_caret(1);
        d.insert_text("X", Instant::now());
        let after: Vec<std::ops::Range<usize>> = d.mark_styles.ranges(0).to_vec();
        assert_eq!(after.len(), 1, "the edited one is gone, the other survives");
        assert!(after[0].start > 5, "and it is the second 'cat'");
    }

    #[test]
    fn style_one_adds_the_word_under_the_caret() {
        let mut d = doc("alpha beta alpha");
        d.set_caret(7); // inside "beta"
        assert!(d.style_word_at_caret(2));
        assert_eq!(d.mark_styles.count(2), 1);
        assert_eq!(d.styled_text(2), "beta");
    }

    #[test]
    fn style_one_on_whitespace_does_nothing() {
        // word_range_at happily reports a run of spaces as a token, so the
        // command filters it: "Style One Token" with the caret on a space
        // should not paint the gap between words.
        let mut d = doc("a b");
        d.set_caret(1); // the space
        assert!(!d.style_word_at_caret(0));
        assert_eq!(d.mark_styles.count(0), 0);
        d.set_caret(2); // on "b"
        assert!(d.style_word_at_caret(0));
        assert_eq!(d.styled_text(0), "b");
    }

    #[test]
    fn style_one_with_no_word_near_the_caret_does_nothing() {
        let mut d = doc(" a b");
        d.set_caret(0); // before the leading space: no word beside it
        assert!(!d.style_word_at_caret(0));
        assert_eq!(d.mark_styles.count(0), 0);
    }

    #[test]
    fn clearing_one_style_leaves_the_others() {
        let mut d = doc("cat dog cat");
        d.style_all("cat", 0, true, true);
        d.style_all("dog", 3, true, true);
        d.clear_style(0);
        assert_eq!(d.mark_styles.count(0), 0);
        assert_eq!(d.mark_styles.count(3), 1);
        d.clear_all_styles();
        assert!(d.mark_styles.is_empty());
    }

    #[test]
    fn next_styled_walks_the_slot_from_a_position() {
        let mut d = doc("cat dog cat bird cat");
        d.style_all("cat", 0, true, true);
        // c0a1t2 ' '3 d4o5g6 ' '7 c8a9t10 ' '11 b12i13r14d15 ' '16 c17a18t19
        assert_eq!(d.next_styled(0, 0, 1), Some(8), "the next one after 0");
        assert_eq!(d.next_styled(8, 0, 1), Some(17), "and after that");
        assert_eq!(d.next_styled(17, 0, 1), Some(0), "wraps to the first");
        assert_eq!(
            d.next_styled(0, 0, -1),
            Some(17),
            "backwards wraps to the last"
        );
        assert_eq!(d.next_styled(0, 1, 1), None, "an empty slot has nothing");
    }

    #[test]
    fn styled_text_collects_the_highlighted_words() {
        let mut d = doc("cat dog cat");
        d.style_all("cat", 0, true, true);
        assert_eq!(d.styled_text(0), "cat\ncat");
        assert_eq!(d.styled_text_all(), "cat\ncat", "all slots, in slot order");
    }

    #[test]
    fn sort_keys_name_path_type_and_size() {
        let mut d = Document::new();
        assert_eq!(
            doc_sort_key(&d, DocSortOrder::Name).0,
            d.display_name().to_lowercase(),
            "an untitled buffer sorts under its tab name"
        );
        assert_eq!(
            doc_sort_key(&d, DocSortOrder::Path).0,
            "",
            "no path, no key"
        );
        assert_eq!(doc_sort_key(&d, DocSortOrder::Type).0, "", "no extension");
        d.set_text("hello", Instant::now());
        assert_eq!(doc_sort_key(&d, DocSortOrder::Size).1, 5);
        d.path = Some(std::path::PathBuf::from(r"C:\tmp\MAIN.RS"));
        assert_eq!(doc_sort_key(&d, DocSortOrder::Type).0, "rs", "lowercased");
        assert_eq!(
            doc_sort_key(&d, DocSortOrder::Path).0,
            r"c:\tmp\main.rs",
            "lowercased"
        );
    }

    #[test]
    fn the_modified_key_is_none_without_a_file_and_some_with_one() {
        let mut d = Document::new();
        assert_eq!(
            doc_sort_key(&d, DocSortOrder::Modified).2,
            None,
            "an unsaved buffer has no timestamp on disk"
        );
        let dir = std::env::temp_dir().join("macpad-sort-key-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("known.txt");
        std::fs::write(&file, "x").expect("write the probe file");
        d.path = Some(file.clone());
        assert!(
            doc_sort_key(&d, DocSortOrder::Modified).2.is_some(),
            "a file on disk has one"
        );
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn display_names() {
        let mut d = Document::new();
        d.untitled_index = 3;
        assert_eq!(d.display_name(), "New 3");
        // The name of a path is its last component, in whatever syntax this
        // platform calls a path. The fixture used to be hard-coded as
        // `C:\tmp\file.rs`, which is a Windows path: on Linux those backslashes
        // are ordinary characters inside one long file name, and `file_name()`
        // correctly hands the whole string back. The assertion asked every OS for
        // a Windows answer and failed on the one it was not written for. Built
        // from the temp dir, the last component is "file.rs" on all of them.
        d.path = Some(std::env::temp_dir().join("file.rs"));
        assert_eq!(d.display_name(), "file.rs");
    }

    #[test]
    fn mark_dirty_flags_changes_outside_the_undo_stack() {
        let mut d = Document::new();
        assert!(!d.is_modified());
        d.mark_dirty();
        assert!(d.is_modified(), "a restored draft counts as unsaved");
        d.mark_saved();
        assert!(!d.is_modified());
    }

    /// Give a file a modification time later than the one it has, so a test
    /// that depends on the mtime does not depend on the clock.
    fn bump_mtime(path: &std::path::Path, secs: u64) {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open to set the mtime");
        let later = f
            .metadata()
            .and_then(|m| m.modified())
            .expect("mtime to move")
            + std::time::Duration::from_secs(secs);
        f.set_modified(later).expect("set the mtime");
    }

    #[test]
    fn an_edit_by_another_program_is_detected() {
        let dir = std::env::temp_dir().join(format!("macpad-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("watched.txt");

        std::fs::write(&path, "first version\n").expect("write v1");
        let mut d = Document::new();
        d.load(&path).expect("load v1");
        assert!(!d.changed_on_disk(), "a file we just read has not changed");

        // Someone else writes it. The length differs, so the size check alone
        // settles this one.
        std::fs::write(&path, "second version, longer\n").expect("write v2");
        assert!(d.changed_on_disk(), "a write by another program is noticed");

        // Reloading records the new state.
        d.load(&path).expect("load v2");
        assert!(!d.changed_on_disk(), "after a reload nothing is pending");

        // An equal-length write: the size alone would miss it, so this is the
        // case that rests on the mtime. The stamp is set by hand rather than
        // left to the clock. On Windows the last-write time is taken from the
        // system clock, whose granularity is around 15 ms, so two writes inside
        // one tick get the same stamp and the comparison has nothing to see.
        // That is not a defect in changed_on_disk: a file genuinely written
        // twice in one tick is indistinguishable. It is a defect in a test that
        // was measuring the clock's resolution, and it showed up as a failure
        // on a CI runner while passing on a machine with a finer clock.
        let same = "x".repeat("second version, longer\n".len());
        std::fs::write(&path, &same).expect("write v3");
        if d.disk_mtime.is_some() {
            bump_mtime(&path, 2);
            assert!(
                d.changed_on_disk(),
                "an equal-length write is still noticed"
            );
        }

        // Our own save is not an external change.
        d.load(&path).expect("load v3");
        d.caret = d.rope.len();
        d.insert_text(" edited", Instant::now());
        d.save(None).expect("save");
        assert!(
            !d.changed_on_disk(),
            "saving is not a change by someone else"
        );

        // A file that has gone missing is worth reporting.
        std::fs::remove_file(&path).expect("remove");
        assert!(d.changed_on_disk(), "a missing file is noticed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_block_selection_reads_the_rectangle() {
        let mut d = Document::new();
        d.set_text("abcdef\nghijkl\nmnopqr\n", Instant::now());
        // Caret positions: columns 1..5 is the four characters between them, on
        // each of the three lines the block covers.
        d.select_block(0, 1, 2, 5);
        assert_eq!(d.block_text(), "bcde\nhijk\nnopq");
        assert!(d.has_block());
    }

    #[test]
    fn dragging_leftwards_and_upwards_gives_the_same_block() {
        let mut d = Document::new();
        d.set_text("abcdef\nghijkl\nmnopqr\n", Instant::now());
        d.select_block(2, 5, 0, 1);
        let a = d.block_text();
        assert_eq!(a, "bcde\nhijk\nnopq");
        d.select_block(0, 1, 2, 5);
        assert_eq!(
            d.block_text(),
            a,
            "the drag direction does not change the block"
        );
    }

    #[test]
    fn deleting_a_block_removes_the_columns_on_every_line_in_one_undo() {
        let mut d = Document::new();
        d.set_text("abcdef\nghijkl\nmnopqr\n", Instant::now());
        d.select_block(0, 1, 2, 5);
        d.delete_block(Instant::now());
        assert_eq!(d.text(), "af\ngl\nmr\n");
        assert!(!d.has_block(), "the block is consumed by the delete");
        assert!(d.undo(Instant::now()));
        assert_eq!(d.text(), "abcdef\nghijkl\nmnopqr\n");
    }

    #[test]
    fn inserting_in_a_block_puts_the_text_at_the_left_edge_of_each_line() {
        let mut d = Document::new();
        d.set_text("abcdef\nghijkl\nmnopqr\n", Instant::now());
        d.select_block(0, 2, 2, 2);
        d.insert_in_block("XY", Instant::now());
        assert_eq!(d.text(), "abXYcdef\nghXYijkl\nmnXYopqr\n");
    }

    #[test]
    fn a_block_wider_than_a_short_line_covers_what_exists() {
        let mut d = Document::new();
        d.set_text("abcdef\nab\nabcdef\n", Instant::now());
        d.select_block(0, 1, 2, 5);
        let ranges = d.block_ranges();
        // The short line has only one character inside the block's columns.
        assert_eq!(d.rope.slice(ranges[1].clone()), "b");
        // Insertion happens at the left edge, so it lands at the same column on
        // every line, including the short one.
        d.insert_in_block("Z", Instant::now());
        assert_eq!(d.text(), "aZbcdef\naZb\naZbcdef\n");
    }

    #[test]
    fn a_multi_line_insert_distributes_its_lines_down_the_block() {
        let mut d = Document::new();
        d.set_text("one\nthree\n", Instant::now());
        d.select_block(0, 0, 1, 0);
        d.insert_in_block("A\nB\n", Instant::now());
        assert_eq!(d.text(), "Aone\nBthree\n");
    }

    #[test]
    fn a_block_selection_clears_the_linear_selection() {
        let mut d = Document::new();
        d.set_text("abcdef\nghijkl\n", Instant::now());
        d.set_selection(0, 3);
        d.select_block(0, 1, 1, 3);
        assert!(d.has_block());
        assert!(
            d.selection().is_none(),
            "the two cannot disagree about what is selected"
        );
        assert!(d.has_selection(), "a block is a selection");
    }

    #[test]
    fn extra_carets_are_reported_sorted_and_deduplicated() {
        let mut d = Document::new();
        d.set_text("one\ntwo\nthree\n", Instant::now());
        d.set_caret(0);
        d.add_caret(8, 8);
        d.add_caret(4, 4);
        d.add_caret(4, 4);
        let r = d.all_ranges();
        assert_eq!(r.len(), 3, "the same caret twice is one caret");
        assert_eq!(r[0].start, 0);
        assert_eq!(r[1].start, 4);
        assert_eq!(r[2].start, 8);
        assert!(d.has_extra());
    }

    #[test]
    fn typing_inserts_at_every_caret() {
        let mut d = Document::new();
        d.set_text("one\ntwo\nthree\n", Instant::now());
        d.set_caret(0);
        d.add_caret(4, 4);
        d.add_caret(8, 8);
        d.insert_text("X", Instant::now());
        assert_eq!(d.text(), "Xone\nXtwo\nXthree\n");
        // The primary caret is the topmost insertion, the others stay as carets.
        assert_eq!(d.caret, 1);
        assert_eq!(d.extra.len(), 2);
    }

    #[test]
    fn a_selection_at_each_caret_is_replaced_by_the_text() {
        let mut d = Document::new();
        d.set_text("alpha\nbeta\ngamma\n", Instant::now());
        // 0..5 is "alpha", 6..10 "beta", 11..16 "gamma".
        d.set_selection(0, 5);
        d.add_caret(6, 10);
        d.add_caret(11, 16);
        d.insert_text("-", Instant::now());
        assert_eq!(d.text(), "-\n-\n-\n");
    }

    #[test]
    fn backspace_deletes_before_every_caret_in_one_undo() {
        let mut d = Document::new();
        d.set_text("one\ntwo\nthree\n", Instant::now());
        // One caret after the last letter of each word.
        d.set_caret(3);
        d.add_caret(7, 7);
        d.add_caret(13, 13);
        d.backspace(Instant::now());
        assert_eq!(d.text(), "on\ntw\nthre\n");
        assert!(d.undo(Instant::now()), "one undo step for all three carets");
        assert_eq!(d.text(), "one\ntwo\nthree\n");
    }

    #[test]
    fn delete_removes_after_every_caret() {
        let mut d = Document::new();
        d.set_text("one\ntwo\nthree\n", Instant::now());
        // The start of line 1 and the start of line 2.
        d.set_caret(0);
        d.add_caret(4, 4);
        d.delete_forward(Instant::now());
        assert_eq!(
            d.text(),
            "ne\nwo\nthree\n",
            "the character after each caret goes"
        );
    }

    #[test]
    fn a_caret_at_the_start_ignores_backspace_and_the_others_still_work() {
        let mut d = Document::new();
        d.set_text("ab\ncd\n", Instant::now());
        d.set_caret(0);
        d.add_caret(4, 4);
        d.backspace(Instant::now());
        assert_eq!(
            d.text(),
            "ab\nd\n",
            "nothing before the first caret, the other deletes the c"
        );
    }

    #[test]
    fn moving_the_caret_ends_multi_caret_mode() {
        let mut d = Document::new();
        d.set_text("one\ntwo\n", Instant::now());
        d.set_caret(0);
        d.add_caret(4, 4);
        assert!(d.has_extra());
        d.set_caret(2);
        assert!(!d.has_extra(), "clicking somewhere is leaving multi-caret");
        d.add_caret(4, 4);
        d.select_all();
        assert!(!d.has_extra());
    }

    #[test]
    fn a_pasted_multiline_text_lands_at_every_caret() {
        let mut d = Document::new();
        d.set_text("one\ntwo\n", Instant::now());
        d.set_caret(0);
        d.add_caret(4, 4);
        d.insert_text("A\nB\n", Instant::now());
        assert_eq!(d.text(), "A\nB\none\nA\nB\ntwo\n");
    }

    #[test]
    fn add_caret_below_lands_on_the_same_column_of_the_next_line() {
        let mut d = Document::new();
        d.set_text("one\nfour\nseventeen\n", Instant::now());
        d.set_caret(2); // column 2 of line 1
        let added = d.add_caret_vertical(true);
        assert_eq!(added, 1);
        // Line 2 starts at 4, so column 2 of `four` is offset 6.
        assert_eq!(d.extra, vec![(6, 6)]);
        // Adding below again: the caret on line 1 lands on the one that is
        // already there, and the caret on line 2 opens a new one.
        assert_eq!(d.add_caret_vertical(true), 1);
        assert!(d.extra.contains(&(11, 11)), "column 2 of `seventeen`");
    }

    #[test]
    fn adding_a_caret_past_the_end_of_the_file_adds_none() {
        let mut d = Document::new();
        d.set_text("one\n", Instant::now());
        d.set_caret(0);
        assert_eq!(
            d.add_caret_vertical(true),
            1,
            "the phantom last line is a line"
        );
        assert_eq!(
            d.add_caret_vertical(true),
            0,
            "and there is nothing below it"
        );
        d.set_caret(0);
        assert_eq!(
            d.add_caret_vertical(false),
            0,
            "nothing above the first line"
        );
    }

    #[test]
    fn a_shorter_line_clamps_the_new_caret_to_its_end() {
        let mut d = Document::new();
        d.set_text("seventeen\nab\n", Instant::now());
        d.set_caret(7); // column 7 of the first line
        d.add_caret_vertical(true);
        assert_eq!(
            d.extra,
            vec![(12, 12)],
            "column 7 clamps to the end of `ab`, which starts at 10"
        );
    }

    #[test]
    fn select_all_that_matches_puts_a_caret_on_every_occurrence() {
        let mut d = Document::new();
        d.set_text("cat dog cat bird cat\n", Instant::now());
        d.set_selection(0, 3);
        let n = d.select_all_that_matches();
        assert_eq!(n, 3);
        assert_eq!(d.extra.len(), 3, "the primary is one of them");
        // Editing now changes every occurrence at once.
        d.insert_text("CAT", Instant::now());
        assert_eq!(d.text(), "CAT dog CAT bird CAT\n");
    }

    #[test]
    fn select_all_that_matches_falls_back_to_the_word_under_the_caret() {
        let mut d = Document::new();
        d.set_text("alpha beta alpha\n", Instant::now());
        d.set_caret(1); // inside the first `alpha`
        assert_eq!(d.select_all_that_matches(), 2);
        d.insert_text("A", Instant::now());
        assert_eq!(d.text(), "A beta A\n");
    }

    #[test]
    fn select_all_that_matches_with_nothing_to_match_does_nothing() {
        let mut d = Document::new();
        d.set_text("", Instant::now());
        d.set_caret(0);
        assert_eq!(d.select_all_that_matches(), 0);
        assert!(!d.has_extra());
    }

    #[test]
    fn marks_are_separate_from_bookmarks() {
        let mut d = Document::new();
        d.set_text("a\nb\nc\n", Instant::now());
        d.goto_line(1);
        d.toggle_bookmark();
        d.set_marks([0, 2]);
        assert_eq!(d.bookmarks.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(d.marks.iter().copied().collect::<Vec<_>>(), vec![0, 2]);
        d.clear_marks();
        assert!(d.marks.is_empty());
        assert_eq!(d.bookmarks.len(), 1, "clearing marks keeps bookmarks");
    }

    #[test]
    fn invert_marks_flips_over_the_whole_document() {
        let mut d = Document::new();
        d.set_text("a\nb\nc\n", Instant::now());
        d.set_marks([1]);
        d.invert_marks();
        // Four lines by the editor's convention: the caret can sit on the empty
        // line after the last newline, so it is markable.
        assert_eq!(d.marks.iter().copied().collect::<Vec<_>>(), vec![0, 2, 3]);
        d.invert_marks();
        assert_eq!(d.marks.iter().copied().collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn marked_text_collects_the_marked_lines_in_order() {
        let mut d = Document::new();
        d.set_text("one\ntwo\nthree\n", Instant::now());
        d.set_marks([2, 0]);
        assert_eq!(d.marked_text(), "one\nthree\n");
    }

    #[test]
    fn deleting_marked_lines_is_one_undo_step_and_renumbers_the_survivors() {
        let mut d = Document::new();
        d.set_text("keep\nzap\nkeep2\nzap2\n", Instant::now());
        d.set_marks([1, 3]);
        d.goto_line(1);
        d.toggle_bookmark(); // a bookmark on a line that is about to be deleted
        d.delete_marked_lines(Instant::now());
        assert_eq!(d.text(), "keep\nkeep2\n");
        assert!(d.marks.is_empty(), "the deleted lines' marks are gone");
        assert!(
            d.bookmarks.is_empty(),
            "the deleted line's bookmark is gone"
        );
        assert!(d.undo(Instant::now()));
        assert_eq!(
            d.text(),
            "keep\nzap\nkeep2\nzap2\n",
            "one undo restores all"
        );
    }

    #[test]
    fn deleting_lines_renumbers_the_marks_that_survive() {
        let mut d = Document::new();
        d.set_text("a\nzap\nb\nc\n", Instant::now());
        d.set_marks([2, 3]); // b and c
        d.delete_marked_lines(Instant::now());
        assert_eq!(d.text(), "a\nzap\n");
        assert!(d.marks.is_empty());
        // Now mark the survivors and delete the first: the second mark must
        // follow its line down to index 0.
        d.set_marks([1]);
        d.delete_marked_lines(Instant::now());
        assert_eq!(d.text(), "a\n");
        assert!(d.marks.is_empty());
    }

    #[test]
    fn deleting_unmarked_lines_keeps_bookmarks_on_the_surviving_lines() {
        let mut d = Document::new();
        d.set_text("a\nb\nc\n", Instant::now());
        d.set_marks([1]);
        d.goto_line(2);
        d.toggle_bookmark();
        d.delete_unmarked_lines(Instant::now());
        assert_eq!(d.text(), "b\n");
        assert!(d.bookmarks.is_empty(), "the bookmark's line was deleted");
    }

    #[test]
    fn delete_unmarked_with_nothing_marked_does_not_empty_the_file() {
        let mut d = Document::new();
        d.set_text("a\nb\n", Instant::now());
        d.delete_unmarked_lines(Instant::now());
        assert_eq!(d.text(), "a\nb\n");
    }

    #[test]
    fn line_deletion_preserves_a_missing_trailing_newline() {
        let mut d = Document::new();
        d.set_text("a\nb\nc", Instant::now()); // no trailing newline
        d.set_marks([1]);
        d.delete_marked_lines(Instant::now());
        assert_eq!(d.text(), "a\nc");
    }

    #[test]
    fn mark_navigation_wraps_at_both_ends() {
        let mut d = Document::new();
        d.set_text("a\nb\nc\nd\n", Instant::now());
        d.set_marks([1, 3]);
        assert_eq!(d.next_mark(0, 1), Some(1));
        assert_eq!(d.next_mark(1, 1), Some(3));
        assert_eq!(d.next_mark(3, 1), Some(1), "wraps forward");
        assert_eq!(d.next_mark(3, -1), Some(1));
        assert_eq!(d.next_mark(1, -1), Some(3), "wraps backward");
        assert_eq!(d.next_mark(0, 1), Some(1));
        d.clear_marks();
        assert_eq!(d.next_mark(0, 1), None);
    }
    #[test]
    fn overwrite_replaces_the_character_after_the_caret() {
        let mut d = doc("abcd");
        d.set_caret(0);
        d.insert_overwrite("X", Instant::now());
        assert_eq!(d.rope.text(), "Xbcd");
        assert_eq!(d.caret, 1, "the caret lands after the typed character");
    }

    #[test]
    fn overwrite_never_eats_a_line_break() {
        let mut d = doc("ab\ncd");
        // The caret at the end of line 1: there is nothing left on the line to
        // replace, so this is a plain insert.
        d.set_caret(2);
        d.insert_overwrite("X", Instant::now());
        assert_eq!(d.rope.text(), "abX\ncd");
    }

    #[test]
    fn overwrite_stops_at_the_end_of_the_line() {
        let mut d = doc("ab\ncd");
        d.set_caret(1);
        d.insert_overwrite("XY", Instant::now());
        // One character is available to replace, the second is inserted.
        assert_eq!(d.rope.text(), "aXY\ncd");
    }

    #[test]
    fn overwrite_replaces_a_selection_as_usual() {
        let mut d = doc("abcd");
        d.set_selection(0, 2);
        d.insert_overwrite("Z", Instant::now());
        assert_eq!(d.rope.text(), "Zcd");
    }

    #[test]
    fn a_multiline_paste_is_inserted_not_overwritten() {
        let mut d = doc("abcd");
        d.set_caret(1);
        d.insert_overwrite("X\nY", Instant::now());
        assert_eq!(d.rope.text(), "aX\nYbcd");
    }

    #[test]
    fn overwrite_is_one_undo_step_that_restores_both_halves() {
        let mut d = doc("abcd");
        d.set_caret(1);
        d.insert_overwrite("XY", Instant::now());
        assert_eq!(d.rope.text(), "aXYd");
        d.undo(Instant::now());
        assert_eq!(
            d.rope.text(),
            "abcd",
            "the eaten text and the new text undo together"
        );
    }

    #[test]
    fn overwriting_nothing_does_nothing() {
        let mut d = doc("abc");
        d.set_caret(1);
        d.insert_overwrite("", Instant::now());
        assert_eq!(d.rope.text(), "abc");
        assert_eq!(d.caret, 1);
    }

    #[test]
    fn multi_select_all_picks_every_occurrence_but_the_one_you_are_on() {
        let mut d = doc("cat dog cat bird cat");
        d.set_selection(0, 3); // the first cat is the primary selection
        let added = d.select_all_occurrences("cat", true, true);
        assert_eq!(added, 2, "the other two cats become carets");
        assert_eq!(d.extra.len(), 2);
        assert_eq!(d.all_ranges().len(), 3, "primary plus two extras");
    }

    #[test]
    fn the_four_variants_are_the_two_flags_in_four_combinations() {
        // "Cat cat CAT" - case and whole-word each change the count.
        let mut d = doc("Cat cat CAT cat");
        d.set_caret(0);
        assert_eq!(
            d.select_all_occurrences("cat", false, false),
            4,
            "ignore both"
        );
        let mut d = doc("Cat cat CAT cat");
        d.set_caret(0);
        assert_eq!(d.select_all_occurrences("cat", true, false), 2, "case only");
        let mut d = doc("cat cats cat");
        d.set_caret(0);
        assert_eq!(
            d.select_all_occurrences("cat", false, true),
            2,
            "whole word skips the plural, leaving the two real words"
        );
        let mut d = doc("Cat cat Cat");
        d.set_caret(0);
        assert_eq!(
            d.select_all_occurrences("cat", true, true),
            1,
            "both: only the exact lowercase word"
        );
    }

    #[test]
    fn multi_select_next_adds_one_occurrence_at_a_time() {
        let mut d = doc("cat dog cat bird cat");
        d.set_selection(0, 3);
        assert!(
            d.select_next_occurrence("cat", true, true),
            "the second cat"
        );
        assert!(d.select_next_occurrence("cat", true, true), "and the third");
        assert!(
            !d.select_next_occurrence("cat", true, true),
            "there is no fourth"
        );
        assert_eq!(d.extra.len(), 2);
    }

    #[test]
    fn undo_multiselect_drops_a_caret_not_an_edit() {
        let mut d = doc("cat cat cat");
        d.set_selection(0, 3);
        d.select_all_occurrences("cat", true, true);
        assert_eq!(d.extra.len(), 2);
        assert!(d.undo_last_multiselect());
        assert_eq!(d.extra.len(), 1);
        assert_eq!(d.rope.text(), "cat cat cat", "the text is untouched");
        d.extra.clear();
        assert!(!d.undo_last_multiselect(), "nothing left to drop");
    }

    #[test]
    fn skip_moves_the_last_caret_forward_and_leaves_the_skipped_one_behind() {
        let mut d = doc("cat cat cat cat");
        d.set_selection(0, 3);
        d.select_all_occurrences("cat", true, true);
        assert_eq!(d.extra.len(), 3);
        // The right-most selection is the last cat; skipping it has nowhere to
        // go, so the count stays.
        assert!(!d.skip_to_next_multiselect("cat", true, true));
        assert_eq!(d.extra.len(), 3);
    }

    #[test]
    fn token_at_caret_is_empty_on_whitespace() {
        let mut d = doc("hello world");
        d.set_caret(5); // the space
        assert_eq!(d.token_at_caret(), "");
        d.set_caret(7); // inside "world"
        assert_eq!(d.token_at_caret(), "world");
    }

    #[test]
    fn select_inbetween_picks_the_smallest_region_you_are_inside() {
        let mut d = doc("f(g(x), y)");
        d.set_caret(4); // on the x, inside both pairs
        let n = d.select_inbetween_all();
        assert_eq!(n, 2, "the inner pair and the outer one");
        assert_eq!(
            d.selection(),
            Some(4..5),
            "the primary is the innermost region, not the outer"
        );
        assert_eq!(d.extra.len(), 1);
    }

    #[test]
    fn select_inbetween_with_no_brackets_selects_nothing() {
        let mut d = doc("no brackets here");
        assert_eq!(d.select_inbetween_all(), 0);
        assert!(d.selection().is_none_or(|r| r.start == r.end));
    }

    #[test]
    fn redact_replaces_one_character_per_character() {
        let mut d = doc("password=hunter2 done");
        d.set_selection(9, 16); // hunter2
        let n = d.redact_selection(false, Instant::now());
        assert_eq!(n, 7);
        assert_eq!(d.rope.text(), "password=███████ done");
    }

    #[test]
    fn the_shift_variant_uses_the_round_block() {
        let mut d = doc("secret 12345");
        d.set_selection(7, 12);
        d.redact_selection(true, Instant::now());
        assert_eq!(d.rope.text(), "secret ●●●●●");
    }

    #[test]
    fn redact_with_nothing_selected_does_nothing() {
        let mut d = doc("plain text");
        d.set_caret(3);
        assert_eq!(d.redact_selection(false, Instant::now()), 0);
        assert_eq!(d.rope.text(), "plain text");
    }

    #[test]
    fn redact_covers_every_caret_of_a_multi_selection() {
        let mut d = doc("a=1 b=2 c=3");
        d.set_selection(2, 3);
        d.add_caret(6, 7);
        d.add_caret(10, 11);
        let n = d.redact_selection(false, Instant::now());
        assert_eq!(n, 3, "one character per caret");
        assert_eq!(d.rope.text(), "a=█ b=█ c=█");
    }
}
