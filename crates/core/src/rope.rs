// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! A chunked rope: a sequence of small `String`s with a cached line index.
//!
//! Every public offset in this module is a **character** offset, never a byte
//! offset, so the UI can move the caret by one unit per key press without
//! worrying about UTF-8 boundaries.

use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use crate::MAX_CHUNK_CHARS;

/// A `(line, column)` pair, both zero-based, in characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

/// Byte offset of the `char_idx`-th character of `s`, or `s.len()` when
/// `char_idx` is the length of the string (i.e. the end position).
fn char_byte_offset(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

/// Byte length of the first `n` characters of `s`, plus how many were taken.
fn prefix_chars(s: &str, n: usize) -> (usize, usize) {
    match s.char_indices().nth(n) {
        Some((b, _)) => (b, n),
        None => (s.len(), s.chars().count()),
    }
}

/// Cached map from line number to line start, built lazily after each edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineIndex {
    /// Char offset of every line start; `starts[0] == 0`.
    pub starts: Vec<usize>,
}

impl LineIndex {
    fn build<'a>(chunks: impl Iterator<Item = &'a str>) -> Self {
        let mut starts = vec![0usize];
        let mut acc = 0usize;
        for chunk in chunks {
            let bytes = chunk.as_bytes();
            if chunk.is_ascii() {
                // The common case in source files: one byte is one character,
                // so a byte scan finds the line starts without decoding text.
                let mut pos = 0usize;
                starts.reserve(bytes.iter().filter(|b| **b == b'\n').count());
                for i in memchr::memchr_iter(b'\n', bytes) {
                    acc += i - pos + 1;
                    starts.push(acc);
                    pos = i + 1;
                }
                acc += bytes.len() - pos;
            } else {
                for ch in chunk.chars() {
                    acc += 1;
                    if ch == '\n' {
                        starts.push(acc);
                    }
                }
            }
        }
        Self { starts }
    }

    /// Number of lines. An empty document has one (empty) line, and a document
    /// ending in `\n` has a final empty line, matching editor conventions.
    #[inline]
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Line that contains the character offset `off`.
    #[inline]
    pub fn line_of(&self, off: usize) -> usize {
        self.starts.partition_point(|&s| s <= off).saturating_sub(1)
    }

    /// Column of `off` within its line.
    #[inline]
    pub fn col_of(&self, off: usize) -> usize {
        let line = self.line_of(off);
        off - self.starts[line]
    }

    #[inline]
    pub fn start_of(&self, line: usize) -> Option<usize> {
        self.starts.get(line).copied()
    }

    /// Char offset of `(line, col)`, clamped to the line's extent.
    pub fn offset_of(&self, line: usize, col: usize, line_len: impl Fn(usize) -> usize) -> usize {
        let start = self
            .start_of(line)
            .unwrap_or_else(|| *self.starts.last().unwrap());
        start + col.min(line_len(line))
    }
}

/// A mutable text buffer: `Vec` of small chunks plus a lazily rebuilt line index.
#[derive(Clone, Debug, Default)]
pub struct Rope {
    chunks: Vec<String>,
    len: usize,
    rev: u64,
    index: RefCell<Option<Rc<LineIndex>>>,
    /// `prefix[i]` is the number of characters in `chunks[..i]`, so a chunk
    /// lookup is a binary search instead of a walk that decodes the document.
    prefix: RefCell<Option<Rc<Vec<usize>>>>,
}

impl PartialEq for Rope {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.chunks == other.chunks
    }
}

impl Eq for Rope {}

impl From<&str> for Rope {
    fn from(s: &str) -> Self {
        Self::from_text(s)
    }
}

impl From<String> for Rope {
    fn from(s: String) -> Self {
        Self::from_text(&s)
    }
}

impl std::fmt::Display for Rope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for chunk in &self.chunks {
            f.write_str(chunk)?;
        }
        Ok(())
    }
}

impl Rope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_text(s: &str) -> Self {
        let mut rope = Self::new();
        let mut rest = s;
        while !rest.is_empty() {
            let (bytes, _) = prefix_chars(rest, MAX_CHUNK_CHARS);
            rope.chunks.push(rest[..bytes].to_string());
            rest = &rest[bytes..];
        }
        rope.len = s.chars().count();
        rope
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Drop the chunk prefix and bump the revision. The line index is patched
    /// in place by `patch_insert` / `patch_remove` rather than dropped, so
    /// typing into a large document does not rebuild it on every keystroke.
    fn touch(&mut self) {
        *self.prefix.borrow_mut() = None;
        self.rev = self.rev.wrapping_add(1);
    }

    /// Move the line starts after an insertion, and add a line for every
    /// newline the inserted text brought with it.
    fn patch_insert(&mut self, at: usize, s: &str) {
        let n = s.chars().count();
        if n == 0 {
            return;
        }
        let mut guard = self.index.borrow_mut();
        let Some(rc) = guard.as_mut() else { return };
        // Patching needs sole ownership; a caller still holding the index gets
        // a fresh one on the next read instead.
        let Some(ix) = Rc::get_mut(rc) else {
            *guard = None;
            return;
        };
        let line = ix.line_of(at);
        let mut added: Vec<usize> = Vec::new();
        let mut rel = 0usize;
        for ch in s.chars() {
            rel += 1;
            if ch == '\n' {
                added.push(at + rel);
            }
        }
        for k in (line + 1)..ix.starts.len() {
            ix.starts[k] += n;
        }
        if !added.is_empty() {
            ix.starts.splice(line + 1..line + 1, added);
        }
    }

    /// Move the line starts after a removal, and drop the lines the removed
    /// newlines used to begin. `old_len` is the length before the removal: the
    /// index being patched is still the pre-removal one, so clamping `end` to
    /// the new length would shift lines it must not touch.
    fn patch_remove(&mut self, start: usize, end: usize, removed: &str, old_len: usize) {
        let n = removed.chars().count();
        if n == 0 {
            return;
        }
        let merged = removed.matches('\n').count();
        let mut guard = self.index.borrow_mut();
        let Some(rc) = guard.as_mut() else { return };
        let Some(ix) = Rc::get_mut(rc) else {
            *guard = None;
            return;
        };
        let last_line = ix.line_of(start.min(old_len));
        let end_line = ix.line_of(end.min(old_len));
        for m in (end_line + 1)..ix.starts.len() {
            ix.starts[m] -= n;
        }
        if merged > 0 {
            let from = (last_line + 1).min(ix.starts.len());
            let to = (from + merged).min(ix.starts.len());
            ix.starts.drain(from..to);
        }
    }

    /// Bumped on every mutation. Highlighting and layout caches key off this.
    #[inline]
    pub fn revision(&self) -> u64 {
        self.rev
    }

    /// `(chunk index, offset within that chunk)` for a char offset.
    /// `off == self.len()` resolves to the end of the last chunk.
    fn locate(&self, off: usize) -> (usize, usize) {
        debug_assert!(off <= self.len);
        let p = self.chunk_prefix();
        if self.chunks.is_empty() {
            return (0, 0);
        }
        // The last prefix entry is `self.len`, so a partition point at `off`
        // lands on the chunk that contains it.
        let i = p.partition_point(|&s| s <= off).saturating_sub(1);
        let i = i.min(self.chunks.len() - 1);
        (i, off - p[i])
    }

    /// Prefix sums of the chunk character counts, rebuilt after an edit and
    /// shared by every lookup until the next one.
    fn chunk_prefix(&self) -> Rc<Vec<usize>> {
        if let Some(p) = self.prefix.borrow().as_ref() {
            return p.clone();
        }
        let mut v = Vec::with_capacity(self.chunks.len() + 1);
        v.push(0usize);
        for c in &self.chunks {
            let next = *v.last().unwrap() + c.chars().count();
            v.push(next);
        }
        debug_assert_eq!(*v.last().unwrap(), self.len);
        let r = Rc::new(v);
        *self.prefix.borrow_mut() = Some(r.clone());
        r
    }

    /// Characters in chunk `i`.
    fn chunk_chars(&self, i: usize) -> usize {
        let p = self.chunk_prefix();
        p.get(i + 1).copied().unwrap_or(self.len) - p[i]
    }

    /// Drop empty chunks and split anything that grew past the chunk budget.
    fn normalize(&mut self) {
        self.chunks.retain(|c| !c.is_empty());
        let mut i = 0usize;
        while i < self.chunks.len() {
            let chars = self.chunks[i].chars().count();
            if chars > MAX_CHUNK_CHARS {
                let cut = char_byte_offset(&self.chunks[i], MAX_CHUNK_CHARS);
                let tail = self.chunks[i].split_off(cut);
                self.chunks.insert(i + 1, tail);
            }
            i += 1;
        }
    }

    pub fn push_str(&mut self, s: &str) {
        let at = self.len;
        self.insert(at, s);
    }

    /// Insert `s` so that its first character lands at char offset `at`.
    pub fn insert(&mut self, at: usize, s: &str) {
        if s.is_empty() {
            return;
        }
        assert!(at <= self.len, "insert offset {at} past end {}", self.len);
        *self.prefix.borrow_mut() = None;
        if self.chunks.is_empty() {
            self.chunks.push(String::new());
        }

        let (ci, local) = self.locate(at);
        let mut target = ci;
        let mut target_local = local;
        let mut rest = s;

        while !rest.is_empty() {
            let chunk_chars = self.chunks[target].chars().count();
            let avail = MAX_CHUNK_CHARS.saturating_sub(chunk_chars);
            if avail == 0 {
                if target_local == 0 {
                    // Insertion point is at the start of a full chunk: make
                    // room by putting a fresh chunk in front of it.
                    self.chunks.insert(target, String::new());
                } else {
                    // Middle of a full chunk: split so the text lands at `at`.
                    let bo = char_byte_offset(&self.chunks[target], target_local);
                    let tail = self.chunks[target].split_off(bo);
                    self.chunks.insert(target + 1, tail);
                }
                continue;
            }
            let (bytes, taken) = prefix_chars(rest, avail);
            let bo = char_byte_offset(&self.chunks[target], target_local);
            self.chunks[target].insert_str(bo, &rest[..bytes]);
            rest = &rest[bytes..];
            if !rest.is_empty() {
                target += 1;
                target_local = 0;
                self.chunks.insert(target, String::new());
            }
            let _ = taken;
        }

        self.len += s.chars().count();
        self.normalize();
        self.patch_insert(at, s);
        // The chunks moved under the prefix, so drop it; the line index was
        // patched above and stays valid.
        self.touch();
    }

    /// Remove `[range.start, range.end)` and return the removed text.
    pub fn remove(&mut self, range: Range<usize>) -> String {
        let (start, end) = (range.start, range.end);
        assert!(
            start <= end && end <= self.len,
            "bad remove range {start}..{end}"
        );
        if start == end {
            return String::new();
        }
        *self.prefix.borrow_mut() = None;
        let old_len = self.len;
        let removed = self.slice(start..end);

        let (sci, slocal) = self.locate(start);
        let (eci, elocal) = self.locate(end);
        if sci == eci {
            let a = char_byte_offset(&self.chunks[sci], slocal);
            let b = char_byte_offset(&self.chunks[sci], elocal);
            self.chunks[sci].replace_range(a..b, "");
        } else {
            let a = char_byte_offset(&self.chunks[sci], slocal);
            self.chunks[sci].truncate(a);
            let b = char_byte_offset(&self.chunks[eci], elocal);
            self.chunks[eci].replace_range(0..b, "");
            if eci > sci + 1 {
                self.chunks.drain(sci + 1..eci);
            }
        }

        self.len -= removed.chars().count();
        self.normalize();
        self.patch_remove(start, end, &removed, old_len);
        self.touch();
        removed
    }

    /// Copy `[range.start, range.end)` into a new `String`.
    pub fn slice(&self, range: Range<usize>) -> String {
        let (start, end) = (range.start, range.end);
        assert!(
            start <= end && end <= self.len,
            "bad slice range {start}..{end}"
        );
        let mut out = String::with_capacity(((end - start) * 2).min(1 << 16));
        let mut remaining = end - start;
        let (mut ci, mut local) = self.locate(start);
        while remaining > 0 && ci < self.chunks.len() {
            let chunk_chars = self.chunks[ci].chars().count();
            let take = (chunk_chars - local).min(remaining);
            let a = char_byte_offset(&self.chunks[ci], local);
            let b = char_byte_offset(&self.chunks[ci], local + take);
            out.push_str(&self.chunks[ci][a..b]);
            remaining -= take;
            ci += 1;
            local = 0;
        }
        out
    }

    pub fn char_at(&self, i: usize) -> Option<char> {
        if i >= self.len {
            return None;
        }
        let (ci, local) = self.locate(i);
        self.chunks[ci].chars().nth(local)
    }

    /// The whole buffer as one `String`.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.chunks.iter().map(|c| c.len()).sum());
        for chunk in &self.chunks {
            out.push_str(chunk);
        }
        out
    }

    /// Rebuild the line index if the buffer changed since the last call.
    pub fn line_index(&self) -> Rc<LineIndex> {
        {
            let cache = self.index.borrow();
            if let Some(ix) = &*cache {
                return Rc::clone(ix);
            }
        }
        let ix = Rc::new(LineIndex::build(self.chunks.iter().map(String::as_str)));
        *self.index.borrow_mut() = Some(Rc::clone(&ix));
        ix
    }

    #[inline]
    pub fn line_count(&self) -> usize {
        self.line_index().line_count()
    }

    /// Char offset of the first character of line `n`.
    #[inline]
    pub fn line_start(&self, n: usize) -> Option<usize> {
        self.line_index().start_of(n)
    }

    /// Char offset of the line terminator of line `n` (== end of line text).
    pub fn line_end(&self, n: usize) -> Option<usize> {
        let ix = self.line_index();
        if n >= ix.line_count() {
            return None;
        }
        Some(match ix.starts.get(n + 1) {
            Some(&next) => next - 1,
            None => self.len,
        })
    }

    /// Number of characters in line `n`, excluding its terminator.
    pub fn line_len(&self, n: usize) -> usize {
        match (self.line_start(n), self.line_end(n)) {
            (Some(s), Some(e)) => e - s,
            _ => 0,
        }
    }

    /// Text of line `n` without its terminator. Zero-copy when the line lives
    /// inside a single chunk, which is the common case.
    pub fn line_str(&self, n: usize) -> Option<Cow<'_, str>> {
        let start = self.line_start(n)?;
        let end = self.line_end(n)?;
        let width = end - start;
        if width == 0 {
            return Some(Cow::Borrowed(""));
        }
        let (mut ci, mut local) = self.locate(start);
        let mut chunk_chars = self.chunk_chars(ci);
        if local + width <= chunk_chars {
            let a = char_byte_offset(&self.chunks[ci], local);
            let b = char_byte_offset(&self.chunks[ci], local + width);
            return Some(Cow::Borrowed(&self.chunks[ci][a..b]));
        }
        let mut out = String::with_capacity(width * 2);
        let mut remaining = width;
        while remaining > 0 && ci < self.chunks.len() {
            let take = (chunk_chars - local).min(remaining);
            let a = char_byte_offset(&self.chunks[ci], local);
            let b = char_byte_offset(&self.chunks[ci], local + take);
            out.push_str(&self.chunks[ci][a..b]);
            remaining -= take;
            ci += 1;
            local = 0;
            if ci < self.chunks.len() {
                chunk_chars = self.chunk_chars(ci);
            }
        }
        Some(Cow::Owned(out))
    }

    /// `(line, col)` for a char offset.
    pub fn offset_to_line_col(&self, off: usize) -> LineCol {
        let ix = self.line_index();
        let off = off.min(self.len);
        let line = ix.line_of(off);
        LineCol {
            line,
            col: off - ix.starts[line],
        }
    }

    /// Char offset for `(line, col)`, clamped to the document.
    pub fn line_col_to_offset(&self, line: usize, col: usize) -> usize {
        let ix = self.line_index();
        let line = line.min(ix.line_count() - 1);
        let start = ix.starts[line];
        let len = self.line_len(line);
        start + col.min(len)
    }

    /// Char offset of the start of the line containing `off`.
    pub fn line_start_of(&self, off: usize) -> usize {
        let ix = self.line_index();
        ix.starts[ix.line_of(off.min(self.len))]
    }

    /// Iterate `(line_number, text)` pairs over every line, terminator-free.
    pub fn for_each_line(&self, mut f: impl FnMut(usize, &str)) {
        let count = self.line_count();
        for n in 0..count {
            if let Some(line) = self.line_str(n) {
                f(n, &line);
            }
        }
    }

    /// Iterate over every character with its offset. Used by the search engine.
    pub fn char_indices(&self) -> impl Iterator<Item = (usize, char)> + '_ {
        let mut off = 0usize;
        self.chunks.iter().flat_map(move |chunk| {
            let base = off;
            off += chunk.chars().count();
            chunk
                .char_indices()
                .map(move |(b, ch)| (base + chunk[..b].chars().count(), ch))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(s: &str) -> Rope {
        Rope::from_text(s)
    }

    #[test]
    fn empty_document_has_one_line() {
        let r = rope("");
        assert_eq!(r.len(), 0);
        assert_eq!(r.line_count(), 1);
        assert_eq!(r.line_str(0).unwrap(), "");
    }

    #[test]
    fn insert_and_read_back() {
        let mut r = rope("hello world");
        r.insert(5, " there");
        assert_eq!(r.text(), "hello there world");
        r.insert(0, ">> ");
        assert_eq!(r.text(), ">> hello there world");
        r.insert(r.len(), "!");
        assert_eq!(r.text(), ">> hello there world!");
    }

    #[test]
    fn remove_ranges() {
        let mut r = rope("abcdef");
        assert_eq!(r.remove(2..4), "cd");
        assert_eq!(r.text(), "abef");
        assert_eq!(r.remove(0..2), "ab");
        assert_eq!(r.text(), "ef");
        assert_eq!(r.remove(0..2), "ef");
        assert_eq!(r.text(), "");
        assert_eq!(r.line_count(), 1);
    }

    #[test]
    fn multi_chunk_round_trip() {
        let big: String = (0..20_000)
            .map(|i| char::from_u32(65 + i % 26).unwrap())
            .collect();
        let mut r = rope(&big);
        assert!(r.chunk_count() > 4);
        assert_eq!(r.len(), 20_000);
        assert_eq!(r.text(), big);
        // Edit in the middle of a chunk, then across a chunk boundary.
        r.insert(5_000, "XYZ");
        assert_eq!(r.slice(5_000..5_003), "XYZ");
        assert_eq!(r.len(), 20_003);
        r.remove(4_999..5_004);
        assert_eq!(r.len(), 19_998);
        let mut rebuilt = String::new();
        r.for_each_line(|_, l| rebuilt.push_str(l));
        assert_eq!(rebuilt.chars().count(), 19_998);
    }

    #[test]
    fn insert_at_full_chunk_boundary_lands_exactly() {
        // Chunks are 4096 chars; offset 4096 is the boundary between chunk 0
        // and chunk 1, and 4095 is the last char of chunk 0.
        let big: String = "z".repeat(MAX_CHUNK_CHARS * 3);
        for at in [4095usize, 4096, 4097, 8191, 8192, 8193] {
            let mut r = Rope::from_text(&big);
            r.insert(at, "AB");
            assert_eq!(r.slice(at..at + 2), "AB", "insert at {at}");
            assert_eq!(r.len(), big.len() + 2);
            assert_eq!(&r.text()[..at], &big[..at]);
        }
    }

    #[test]
    fn insert_long_text_splits_into_chunks() {
        let mut r = Rope::from_text("start");
        let big: String = "q".repeat(MAX_CHUNK_CHARS * 2 + 17);
        r.insert(5, &big);
        assert_eq!(r.len(), 5 + big.chars().count());
        assert_eq!(r.slice(5..5 + big.chars().count()), big);
        assert!(r.chunk_count() >= 3);
        r.remove(5..5 + big.chars().count());
        assert_eq!(r.text(), "start");
    }

    #[test]
    fn patched_line_index_matches_a_full_rebuild() {
        // A deterministic pseudo-random edit script. After every step the
        // incrementally patched index is compared with a from-scratch rebuild,
        // so a drift in the patching shows up immediately.
        let mut seed = 0x2545_F491_4F6C_DD1Dusize;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut r = Rope::from_text("alpha\nbeta\ngamma\ndelta");
        for step in 0..3000 {
            let len = r.len();
            let at = if len == 0 { 0 } else { (next)() % len };
            if step % 3 == 0 {
                let s = match step % 12 {
                    0 => "x",
                    3 => "\n",
                    6 => "new line\n",
                    _ => "\ntwo\n",
                };
                r.insert(at, s);
            } else {
                let span = if len == 0 {
                    0
                } else {
                    (next)() % (len.min(8) + 1)
                };
                r.remove(at..(at + span).min(len));
            }
            let cached = r.line_index();
            let fresh = LineIndex::build(r.chunks.iter().map(|c| c.as_str()));
            assert_eq!(
                cached.starts, fresh.starts,
                "step {step} at offset {at}: the patched index drifted"
            );
            assert_eq!(cached.line_count(), r.line_count());
        }
    }

    #[test]
    fn line_index_tracks_edits() {
        let mut r = rope("one\ntwo\nthree");
        assert_eq!(r.line_count(), 3);
        assert_eq!(r.line_str(1).unwrap(), "two");
        assert_eq!(r.line_len(2), 5);
        assert_eq!(r.offset_to_line_col(5), LineCol { line: 1, col: 1 });
        r.insert(3, "\n");
        assert_eq!(r.line_count(), 4);
        assert_eq!(r.line_str(1).unwrap(), "");
        assert_eq!(r.line_str(2).unwrap(), "two");
        r.remove(3..4);
        assert_eq!(r.line_count(), 3);
        assert_eq!(r.text(), "one\ntwo\nthree");
    }

    #[test]
    fn trailing_newline_adds_final_empty_line() {
        let r = rope("a\n");
        assert_eq!(r.line_count(), 2);
        assert_eq!(r.line_str(1).unwrap(), "");
        assert_eq!(r.line_len(0), 1);
    }

    #[test]
    fn crlf_is_not_special_in_the_buffer() {
        // The rope never sees CRLF: decoding normalises it. A literal \r is
        // just an ordinary character, so "a\r\nb" is two lines: "a\r" and "b".
        let r = rope("a\r\nb");
        assert_eq!(r.line_count(), 2);
        assert_eq!(r.line_len(0), 2);
        assert_eq!(r.line_str(0).unwrap(), "a\r");
        assert_eq!(r.line_str(1).unwrap(), "b");
    }

    #[test]
    fn line_col_clamping() {
        let r = rope("abc\nx");
        assert_eq!(r.line_col_to_offset(0, 99), 3);
        assert_eq!(r.line_col_to_offset(1, 99), 5);
        assert_eq!(r.line_col_to_offset(99, 0), 4);
        assert_eq!(
            r.offset_to_line_col(usize::MAX - 1),
            LineCol { line: 1, col: 1 }
        );
    }

    #[test]
    fn unicode_offsets_are_characters() {
        let mut r = rope("héllo wörld");
        assert_eq!(r.len(), 11);
        r.insert(5, "✨");
        assert_eq!(r.text(), "héllo✨ wörld");
        assert_eq!(r.char_at(5), Some('✨'));
        assert_eq!(r.slice(0..6), "héllo✨");
    }

    #[test]
    fn char_indices_walks_chunks() {
        let mut r = rope("");
        for _ in 0..10 {
            r.push_str("0123456789");
        }
        let s: String = r.char_indices().map(|(_, c)| c).collect();
        assert_eq!(s, r.text());
        let offs: Vec<usize> = r.char_indices().map(|(o, _)| o).collect();
        assert_eq!(offs.last().copied(), Some(99));
    }
}
