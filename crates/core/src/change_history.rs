// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Change history: Notepad++'s Search ▸ Change History, and the coloured marks
//! in the margin that show what you edited.
//!
//! Scintilla keeps this in its undo buffer, which is why its undo restores the
//! marks as well as the text. We keep a map from line number to what happened
//! there, beside the document. That has one honest consequence, stated in
//! `Document`'s tests: undo brings the text back and leaves the marks where they
//! are.
//!
//! The model is deliberately small. A line is **added**, **modified**, or
//! **deleted at**. That is what the margin shows and what Go to Next Change
//! walks. Anything finer needs a diff on every keystroke, and the point of the
//! feature is a cheap answer to "where was I?".

use std::collections::BTreeMap;

/// What happened to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// The line did not exist before. Green in Notepad++.
    Added,
    /// The line existed and its content changed. Yellow in Notepad++.
    Modified,
    /// A line was removed here. Red in Notepad++ — a bar in the margin at the
    /// position where the deletion happened, not on a line that exists.
    Deleted,
}

/// The lines the user has touched since the history was last cleared.
#[derive(Clone, Debug, Default)]
pub struct ChangeHistory {
    marks: BTreeMap<usize, ChangeKind>,
}

impl ChangeHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn marks(&self) -> &BTreeMap<usize, ChangeKind> {
        &self.marks
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    pub fn clear(&mut self) {
        self.marks.clear();
    }

    pub fn kind_at(&self, line: usize) -> Option<ChangeKind> {
        self.marks.get(&line).copied()
    }

    /// Record an edit at line `at` that removed `removed` lines and put in
    /// `inserted`, with the kind decided by the caller.
    ///
    /// The kind is not derived from the counts, and that is deliberate: typing
    /// inside one line removes 0 lines and adds 1, which by counts looks exactly
    /// like adding a line. Only the text says which it was, so [`record_edit`]
    /// classifies from the text and this takes the answer.
    ///
    /// Two jobs, in this order. First every mark at or below the edit moves by
    /// the line delta, because the lines under an insertion are not where they
    /// were. Then the touched lines get their own mark.
    pub fn record(&mut self, at: usize, removed: usize, inserted: usize, kind: ChangeKind) {
        let delta = inserted as isize - removed as isize;
        self.shift(at, delta);
        match kind {
            // A deletion leaves no line behind: the mark sits at the position
            // where the line was, so the margin can draw a bar there.
            ChangeKind::Deleted => self.put(at, kind),
            // An insertion or a replacement marks every line it produced.
            _ => {
                for line in at..at + inserted.max(1) {
                    self.put(line, kind);
                }
            }
        }
    }

    /// Record an edit from the text it moved, which is the only way to tell an
    /// in-line change from a new line.
    pub fn record_edit(&mut self, at: usize, removed: usize, inserted: usize, inserted_text: &str) {
        let kind = if inserted_text.contains('\n') {
            if removed == 0 {
                ChangeKind::Added
            } else {
                ChangeKind::Modified
            }
        } else if inserted == 0 && removed > 0 {
            ChangeKind::Deleted
        } else {
            // Text in with no newline, or lines out with none in: the line was
            // edited where it stood.
            ChangeKind::Modified
        };
        self.record(at, removed, inserted, kind);
    }

    /// Insert a mark, keeping the stronger kind when a line already has one.
    /// Added beats Modified beats Deleted: a line you added and then edited is
    /// still a line that was added, which is what Notepad++ shows.
    fn put(&mut self, line: usize, kind: ChangeKind) {
        let kept = match self.marks.get(&line) {
            None => kind,
            Some(ChangeKind::Added) => ChangeKind::Added,
            Some(ChangeKind::Modified) => {
                if kind == ChangeKind::Added {
                    ChangeKind::Added
                } else {
                    ChangeKind::Modified
                }
            }
            Some(_) => kind,
        };
        self.marks.insert(line, kept);
    }

    /// Move every mark at or below `from` by `delta`.
    fn shift(&mut self, from: usize, delta: isize) {
        if delta == 0 {
            return;
        }
        let moved: BTreeMap<usize, ChangeKind> = self
            .marks
            .iter()
            .map(|(line, kind)| {
                let new = if *line >= from {
                    (*line as isize + delta).max(0) as usize
                } else {
                    *line
                };
                (new, *kind)
            })
            .collect();
        self.marks = moved;
    }

    /// The next changed line after (or before) `from`, wrapping at the ends, as
    /// Notepad++'s Go to Next/Previous Change does.
    pub fn next(&self, from: usize, dir: i64) -> Option<usize> {
        if self.marks.is_empty() {
            return None;
        }
        let lines: Vec<usize> = self.marks.keys().copied().collect();
        if dir > 0 {
            match lines.iter().find(|l| **l > from) {
                Some(l) => Some(*l),
                None => lines.first().copied(),
            }
        } else {
            match lines.iter().rev().find(|l| **l < from) {
                Some(l) => Some(*l),
                None => lines.last().copied(),
            }
        }
    }

    /// How many lines of each kind, for the status message.
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut added = 0;
        let mut modified = 0;
        let mut deleted = 0;
        for kind in self.marks.values() {
            match kind {
                ChangeKind::Added => added += 1,
                ChangeKind::Modified => modified += 1,
                ChangeKind::Deleted => deleted += 1,
            }
        }
        (added, modified, deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_insertion_marks_the_new_lines_as_added() {
        let mut h = ChangeHistory::new();
        h.record(1, 0, 3, ChangeKind::Added);
        assert_eq!(h.kind_at(1), Some(ChangeKind::Added));
        assert_eq!(h.kind_at(2), Some(ChangeKind::Added));
        assert_eq!(h.kind_at(3), Some(ChangeKind::Added));
        assert_eq!(h.kind_at(0), None, "the line above is untouched");
        assert_eq!(h.kind_at(4), None);
    }

    #[test]
    fn a_deletion_marks_the_position_it_happened_at() {
        let mut h = ChangeHistory::new();
        h.record(2, 1, 0, ChangeKind::Deleted);
        assert_eq!(h.kind_at(2), Some(ChangeKind::Deleted));
        assert_eq!(h.counts(), (0, 0, 1));
    }

    #[test]
    fn a_replacement_is_modified_not_added() {
        let mut h = ChangeHistory::new();
        h.record(1, 1, 1, ChangeKind::Modified);
        assert_eq!(h.kind_at(1), Some(ChangeKind::Modified));
        assert_eq!(h.counts(), (0, 1, 0));
    }

    #[test]
    fn typing_inside_a_line_is_modified_not_added() {
        // The classification flaw this API exists to avoid: an in-line insert
        // removes 0 lines and adds 1, which by counts is an added line.
        let mut h = ChangeHistory::new();
        h.record_edit(3, 0, 1, "abc");
        assert_eq!(h.kind_at(3), Some(ChangeKind::Modified));
    }

    #[test]
    fn pressing_enter_adds_a_line() {
        let mut h = ChangeHistory::new();
        h.record_edit(3, 0, 1, "\n");
        assert_eq!(h.kind_at(3), Some(ChangeKind::Added));
    }

    #[test]
    fn deleting_a_whole_line_is_a_deletion() {
        let mut h = ChangeHistory::new();
        h.record_edit(3, 1, 0, "");
        assert_eq!(h.kind_at(3), Some(ChangeKind::Deleted));
    }

    #[test]
    fn marks_below_an_insertion_move_down() {
        let mut h = ChangeHistory::new();
        h.record(5, 1, 0, ChangeKind::Deleted);
        h.record(2, 0, 3, ChangeKind::Added);
        assert_eq!(
            h.kind_at(8),
            Some(ChangeKind::Deleted),
            "the deletion mark walked down with its line"
        );
        assert_eq!(h.kind_at(5), None, "and not at the old position");
    }

    #[test]
    fn marks_above_an_edit_do_not_move() {
        let mut h = ChangeHistory::new();
        h.record(1, 0, 1, ChangeKind::Added);
        h.record(9, 0, 2, ChangeKind::Added);
        assert_eq!(
            h.kind_at(1),
            Some(ChangeKind::Added),
            "the earlier mark stays"
        );
        assert_eq!(h.kind_at(9), Some(ChangeKind::Added));
    }

    #[test]
    fn a_mark_never_walks_off_the_top() {
        let mut h = ChangeHistory::new();
        h.record(1, 1, 0, ChangeKind::Deleted);
        h.record(0, 4, 0, ChangeKind::Deleted);
        assert_eq!(h.kind_at(0), Some(ChangeKind::Deleted), "clamped at zero");
    }

    #[test]
    fn editing_an_added_line_keeps_it_added() {
        let mut h = ChangeHistory::new();
        h.record(2, 0, 1, ChangeKind::Added);
        h.record(2, 1, 1, ChangeKind::Modified);
        assert_eq!(h.kind_at(2), Some(ChangeKind::Added), "added wins");
    }

    #[test]
    fn editing_a_modified_line_keeps_it_modified() {
        let mut h = ChangeHistory::new();
        h.record(2, 1, 1, ChangeKind::Modified);
        h.record(2, 0, 1, ChangeKind::Modified);
        assert_eq!(h.kind_at(2), Some(ChangeKind::Modified));
    }

    #[test]
    fn a_deletion_then_an_insertion_at_the_same_line_is_added() {
        let mut h = ChangeHistory::new();
        h.record(4, 1, 0, ChangeKind::Deleted);
        h.record(4, 0, 1, ChangeKind::Added);
        assert_eq!(
            h.kind_at(4),
            Some(ChangeKind::Added),
            "the newer, stronger kind wins"
        );
    }

    #[test]
    fn next_walks_the_marks_and_wraps() {
        let mut h = ChangeHistory::new();
        h.record(2, 0, 1, ChangeKind::Added);
        h.record(7, 0, 1, ChangeKind::Added);
        assert_eq!(h.next(0, 1), Some(2));
        assert_eq!(h.next(2, 1), Some(7));
        assert_eq!(h.next(7, 1), Some(2), "wraps to the first");
        assert_eq!(h.next(7, -1), Some(2));
        assert_eq!(h.next(2, -1), Some(7), "wraps to the last");
        assert_eq!(
            h.next(0, -1),
            Some(7),
            "from the top, backwards goes to the end"
        );
    }

    #[test]
    fn next_on_an_empty_history_is_none() {
        let h = ChangeHistory::new();
        assert_eq!(h.next(0, 1), None);
        assert_eq!(h.next(5, -1), None);
        assert!(h.is_empty());
    }

    #[test]
    fn clear_forgets_everything() {
        let mut h = ChangeHistory::new();
        h.record(1, 0, 2, ChangeKind::Added);
        h.record(4, 2, 0, ChangeKind::Deleted);
        assert_eq!(h.counts(), (2, 0, 1));
        h.clear();
        assert!(h.is_empty());
        assert_eq!(h.next(0, 1), None);
    }

    #[test]
    fn counts_add_up_after_a_mixed_session() {
        let mut h = ChangeHistory::new();
        h.record(0, 0, 3, ChangeKind::Added);
        h.record(10, 1, 1, ChangeKind::Modified);
        h.record(20, 2, 0, ChangeKind::Deleted);
        assert_eq!(h.counts(), (3, 1, 1));
    }

    #[test]
    fn a_zero_line_edit_still_marks_the_line() {
        // Replacing a selection inside one line reports 0 lines in and 0 out.
        // The line was touched, so it must not be invisible.
        let mut h = ChangeHistory::new();
        h.record(4, 0, 0, ChangeKind::Modified);
        assert_eq!(h.kind_at(4), Some(ChangeKind::Modified));
    }

    #[test]
    fn marks_stay_sorted_after_a_shift() {
        let mut h = ChangeHistory::new();
        h.record(1, 0, 1, ChangeKind::Added);
        h.record(3, 0, 1, ChangeKind::Added);
        h.record(0, 0, 5, ChangeKind::Added);
        let keys: Vec<usize> = h.marks().keys().copied().collect();
        // The two marks moved down by five, and the five new lines are marked.
        assert_eq!(keys, vec![0, 1, 2, 3, 4, 6, 8]);
    }
}
