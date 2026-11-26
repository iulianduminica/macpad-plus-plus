// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Inverse-tracked edits, transactions and the undo stack.
//!
//! Every edit stores the text it touches, so an inverse is always available
//! without re-reading the buffer. Transactions group several edits into one
//! undo step (paste, find-and-replace-all, indent block, ...).

use std::time::{Duration, Instant};

use crate::rope::Rope;

/// What an [`Edit`] did to the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Insert,
    Delete,
}

/// A single insertion or deletion, in character offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub kind: EditKind,
    pub at: usize,
    pub text: String,
}

impl Edit {
    pub fn insertion(at: usize, text: impl Into<String>) -> Self {
        Self {
            kind: EditKind::Insert,
            at,
            text: text.into(),
        }
    }

    pub fn deletion(at: usize, text: impl Into<String>) -> Self {
        Self {
            kind: EditKind::Delete,
            at,
            text: text.into(),
        }
    }

    /// Number of characters this edit touches.
    #[inline]
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// End offset (exclusive) of the region the edit covers.
    #[inline]
    pub fn end(&self) -> usize {
        self.at + self.len()
    }

    /// Apply this edit to `rope`.
    pub fn apply(&self, rope: &mut Rope) {
        match self.kind {
            EditKind::Insert => rope.insert(self.at, &self.text),
            EditKind::Delete => {
                rope.remove(self.at..self.end());
            }
        }
    }

    /// The edit that undoes this one.
    pub fn inverted(&self) -> Edit {
        match self.kind {
            EditKind::Insert => Edit::deletion(self.at, self.text.clone()),
            EditKind::Delete => Edit::insertion(self.at, self.text.clone()),
        }
    }
}

/// A group of edits undone as one step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transaction {
    pub edits: Vec<Edit>,
}

impl Transaction {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_edits(edits: impl IntoIterator<Item = Edit>) -> Self {
        Self {
            edits: edits.into_iter().collect(),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    #[inline]
    pub fn push(&mut self, edit: Edit) {
        if !edit.is_empty() {
            self.edits.push(edit);
        }
    }

    /// Apply every edit in order.
    pub fn apply(&self, rope: &mut Rope) {
        for edit in &self.edits {
            edit.apply(rope);
        }
    }

    /// The transaction that undoes this one (edits inverted and reversed).
    pub fn inverted(&self) -> Transaction {
        Transaction {
            edits: self.edits.iter().rev().map(Edit::inverted).collect(),
        }
    }

    /// True when the transaction is a single insert/delete of `text` at `at`.
    pub fn as_single(&self) -> Option<&Edit> {
        if self.edits.len() == 1 {
            Some(&self.edits[0])
        } else {
            None
        }
    }
}

/// Undo/redo history with Notepad++-style typing-burst coalescing.
///
/// `seq` is Scintilla's model: +1 per applied step, -1 per undo, +1 per redo.
/// The document is clean exactly when `seq` equals the value recorded at the
/// last save, so undoing back to the save point clears the modified flag.
#[derive(Clone, Debug)]
pub struct UndoStack {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    limit: usize,
    merge_window: Duration,
    last_commit: Option<Instant>,
    seq: i64,
    save_point: i64,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: 4096,
            merge_window: Duration::from_millis(500),
            last_commit: None,
            seq: 0,
            save_point: 0,
        }
    }
}

impl UndoStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.max(1);
        self.trim();
    }

    pub fn set_merge_window(&mut self, window: Duration) {
        self.merge_window = window;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    fn trim(&mut self) {
        if self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            self.undo.drain(0..excess);
        }
    }

    /// Should `txn` be merged into the transaction that is currently on top of
    /// the undo stack? Consecutive single-character inserts (typing) and
    /// consecutive single-character deletions (backspace) coalesce, as long as
    /// they touch each other and happen inside the merge window.
    fn can_merge(top: &Transaction, txn: &Transaction, gap: Duration, window: Duration) -> bool {
        if gap > window {
            return false;
        }
        // Compare against the last edit in the open group, so a long typing
        // burst keeps coalescing instead of stopping after the second key.
        let (Some(prev), Some(next)) = (top.edits.last(), txn.as_single()) else {
            return false;
        };
        if prev.kind != next.kind {
            return false;
        }
        if prev.len() > 64 || next.len() > 64 {
            return false;
        }
        match prev.kind {
            EditKind::Insert => next.at == prev.end() || next.end() == prev.at,
            EditKind::Delete => {
                next.at == prev.at || next.end() == prev.at || next.at == prev.end()
            }
        }
    }

    /// Record an already-applied transaction.
    ///
    /// `applied` is what was done to the buffer; the stack stores its inverse.
    pub fn record(&mut self, applied: Transaction, now: Instant) {
        if applied.is_empty() {
            return;
        }
        let gap = self
            .last_commit
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or(Duration::ZERO);
        self.last_commit = Some(now);
        self.redo.clear();
        self.seq += 1;

        if let Some(top) = self.undo.last_mut() {
            if Self::can_merge(top, &applied, gap, self.merge_window) {
                top.edits.extend(applied.edits);
                return;
            }
        }
        self.undo.push(applied);
        self.trim();
    }

    /// Record a single applied edit.
    pub fn record_edit(&mut self, applied: Edit, now: Instant) {
        self.record(
            Transaction {
                edits: vec![applied],
            },
            now,
        );
    }

    /// Undo the most recent step, mutating `rope`. Returns the inverse
    /// transaction (already applied) so the caller can place the caret.
    pub fn undo(&mut self, rope: &mut Rope) -> Option<Transaction> {
        let txn = self.undo.pop()?;
        let inverse = txn.inverted();
        inverse.apply(rope);
        self.redo.push(txn);
        self.last_commit = None;
        self.seq -= 1;
        Some(inverse)
    }

    /// Redo the most recently undone step.
    pub fn redo(&mut self, rope: &mut Rope) -> Option<Transaction> {
        let txn = self.redo.pop()?;
        txn.apply(rope);
        self.undo.push(txn.clone());
        self.last_commit = None;
        self.seq += 1;
        Some(txn)
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_commit = None;
        self.seq = 0;
        self.save_point = 0;
    }

    /// Record the current position as "saved".
    pub fn mark_saved(&mut self) {
        self.save_point = self.seq;
    }

    /// True when the buffer differs from the last saved state. Undoing back to
    /// the save point clears it, as in Notepad++ and Scintilla.
    pub fn is_dirty(&self) -> bool {
        self.seq != self.save_point
    }

    pub fn seq(&self) -> i64 {
        self.seq
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_then_undo_restores_text() {
        let mut rope = Rope::from_text("hello");
        let e = Edit::insertion(5, " world");
        e.apply(&mut rope);
        assert_eq!(rope.text(), "hello world");

        let mut stack = UndoStack::new();
        stack.record_edit(e, Instant::now());
        let inverse = stack.undo(&mut rope).unwrap();
        assert_eq!(rope.text(), "hello");
        assert_eq!(inverse.as_single().unwrap().at, 5);

        stack.redo(&mut rope);
        assert_eq!(rope.text(), "hello world");
    }

    #[test]
    fn transaction_with_multiple_edits_round_trips() {
        let mut rope = Rope::from_text("aaa\nbbb\n");
        let txn = Transaction::from_edits([
            Edit::insertion(0, "1"),
            Edit::deletion(5, "b"),
            Edit::insertion(8, "Z"),
        ]);
        txn.apply(&mut rope);
        assert_eq!(rope.text(), "1aaa\nbb\nZ");

        let mut stack = UndoStack::new();
        stack.record(txn, Instant::now());
        stack.undo(&mut rope);
        assert_eq!(rope.text(), "aaa\nbbb\n");
        stack.redo(&mut rope);
        assert_eq!(rope.text(), "1aaa\nbb\nZ");
    }

    #[test]
    fn typing_bursts_merge_into_one_step() {
        let mut rope = Rope::new();
        let mut stack = UndoStack::new();
        let t0 = Instant::now();
        for (i, ch) in "hello".chars().enumerate() {
            let e = Edit::insertion(i, ch.to_string());
            e.apply(&mut rope);
            stack.record_edit(e, t0 + Duration::from_millis(10 * i as u64));
        }
        assert_eq!(rope.text(), "hello");
        assert_eq!(stack.undo_depth(), 1, "typing should coalesce");
        stack.undo(&mut rope);
        assert_eq!(rope.text(), "");
    }

    #[test]
    fn slow_typing_does_not_merge() {
        let mut rope = Rope::new();
        let mut stack = UndoStack::new();
        let t0 = Instant::now();
        for i in 0..2 {
            let e = Edit::insertion(i, "x");
            e.apply(&mut rope);
            stack.record_edit(e, t0 + Duration::from_millis(900 * i as u64));
        }
        assert_eq!(stack.undo_depth(), 2);
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut rope = Rope::from_text("ab");
        let mut stack = UndoStack::new();
        let e = Edit::insertion(2, "c");
        e.apply(&mut rope);
        stack.record_edit(e, Instant::now());
        stack.undo(&mut rope);
        assert!(stack.can_redo());
        let e2 = Edit::insertion(2, "z");
        e2.apply(&mut rope);
        stack.record_edit(e2, Instant::now());
        assert!(!stack.can_redo());
    }

    #[test]
    fn history_limit_drops_oldest() {
        let mut rope = Rope::new();
        let mut stack = UndoStack::new();
        stack.set_limit(3);
        let t0 = Instant::now();
        for i in 0..10 {
            // Far apart, so nothing merges.
            rope.push_str("x");
            stack.record_edit(
                Edit::insertion(0, "y"),
                t0 + Duration::from_millis(1000 * i),
            );
        }
        assert_eq!(stack.undo_depth(), 3);
    }
}
