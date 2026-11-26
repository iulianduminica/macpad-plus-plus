// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The five mark styles: Notepad++'s `Search > Style All Occurrences of Token`.
//!
//! This is a different layer from the line marks in `Document::marks`. A line
//! mark says "a match was on this line" and drives the margin. A mark style
//! says "this text is highlighted" and paints a tint over a range, in one of
//! five colours, with each slot independent: you can put every function name in
//! slot 1 and every string literal in slot 3, jump between them separately, and
//! clear one without touching the other.
//!
//! Ranges are **character offsets**, the unit the rope, the widget's columns and
//! the caret all use. Slicing a `&str` with them panics inside a multi-byte
//! character, so the helpers that need text take the text and do the character
//! indexing themselves.
//!
//! Ranges move when the text is edited. A range that the edit overlaps is
//! dropped rather than stretched: a highlight that survives having its text
//! deleted is worse than no highlight, and this is the rule Scintilla's
//! indicators follow for the styles Notepad++ uses here.

use std::ops::Range;

/// Notepad++ has five. The number is in the API so the UI cannot drift from it.
pub const SLOTS: usize = 5;

/// The five slot colours, as the editor draws them. Pale, because they sit
/// behind text in both a light and a dark theme.
pub const COLOURS: [(u8, u8, u8); SLOTS] = [
    (0xFF, 0xF0, 0xA8), // 1st: pale yellow
    (0xC8, 0xFF, 0xC8), // 2nd: pale green
    (0xA8, 0xE0, 0xFF), // 3rd: pale blue
    (0xFF, 0xC8, 0xC8), // 4th: pale red
    (0xE0, 0xC8, 0xFF), // 5th: pale purple
];

/// The five independent style slots.
#[derive(Clone, Debug, Default)]
pub struct MarkStyles {
    slots: Vec<Vec<Range<usize>>>,
}

impl MarkStyles {
    pub fn new() -> Self {
        Self {
            slots: (0..SLOTS).map(|_| Vec::new()).collect(),
        }
    }

    /// The ranges in one slot, in document order. An out-of-range slot is empty.
    pub fn ranges(&self, slot: usize) -> &[Range<usize>] {
        self.slots.get(slot).map(|s| s.as_slice()).unwrap_or(&[])
    }

    pub fn count(&self, slot: usize) -> usize {
        self.ranges(slot).len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_empty())
    }

    pub fn clear_slot(&mut self, slot: usize) {
        if let Some(s) = self.slots.get_mut(slot) {
            s.clear();
        }
    }

    pub fn clear_all(&mut self) {
        for s in self.slots.iter_mut() {
            s.clear();
        }
    }

    /// Highlight every occurrence of `token` in `slot`, replacing what was in
    /// that slot. Returns how many were found.
    ///
    /// Matching is on characters, so a token with accents works and a match
    /// never lands mid-character.
    pub fn style_all(
        &mut self,
        text: &str,
        token: &str,
        slot: usize,
        match_case: bool,
        whole_word: bool,
    ) -> usize {
        let found = find_all(text, token, match_case, whole_word);
        if slot < SLOTS {
            self.slots[slot] = found.clone();
        }
        found.len()
    }

    /// Highlight one range in `slot`, added to what is already there. This is
    /// Notepad++'s "Style One Token": mark the word under the caret and move on.
    pub fn style_one(&mut self, range: Range<usize>, slot: usize) {
        let Some(s) = self.slots.get_mut(slot) else {
            return;
        };
        if !s
            .iter()
            .any(|r| r.start == range.start && r.end == range.end)
        {
            s.push(range);
            s.sort_by_key(|r| r.start);
        }
    }

    /// The start of the next range in `slot` after (or before) `from`, wrapping
    /// at the ends — Notepad++'s Jump Up / Jump Down.
    pub fn next(&self, from: usize, slot: usize, dir: i64) -> Option<usize> {
        let ranges = self.ranges(slot);
        if ranges.is_empty() {
            return None;
        }
        if dir > 0 {
            ranges
                .iter()
                .find(|r| r.start > from)
                .map(|r| r.start)
                .or_else(|| ranges.first().map(|r| r.start))
        } else {
            ranges
                .iter()
                .rev()
                .find(|r| r.start < from)
                .map(|r| r.start)
                .or_else(|| ranges.last().map(|r| r.start))
        }
    }

    /// The highlighted text of one slot, in document order — "Copy Styled Text".
    pub fn gather(&self, text: &str, slot: usize) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        for r in self.ranges(slot) {
            if r.start < chars.len() && r.end <= chars.len() && r.start < r.end {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.extend(&chars[r.start..r.end]);
            }
        }
        out
    }

    /// Move the ranges through an edit at character offset `at` that removed
    /// `removed` characters and put in `inserted`.
    ///
    /// A range is dropped only when the edit **deleted text inside it** — an
    /// insertion that lands on its boundary just pushes it along, which is what
    /// typing at the start of a highlighted word should do.
    pub fn shift(&mut self, at: usize, removed: usize, inserted: usize) {
        let delta = inserted as isize - removed as isize;
        let del_end = at + removed;
        for slot in self.slots.iter_mut() {
            let kept: Vec<Range<usize>> = slot
                .iter()
                .filter_map(|r| {
                    if r.end <= at {
                        Some(r.clone())
                    } else if r.start >= del_end {
                        let start = (r.start as isize + delta).max(0) as usize;
                        let end = (r.end as isize + delta).max(0) as usize;
                        (end > start).then_some(start..end)
                    } else {
                        None
                    }
                })
                .collect();
            *slot = kept;
        }
    }
}

/// Every character range where `token` occurs.
pub fn find_all(text: &str, token: &str, match_case: bool, whole_word: bool) -> Vec<Range<usize>> {
    if token.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = token.chars().collect();
    let n = needle.len();
    if n > chars.len() {
        return Vec::new();
    }
    let fold = |c: char| -> char {
        if match_case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i + n <= chars.len() {
        let hits = (0..n).all(|k| fold(chars[i + k]) == fold(needle[k]));
        if hits {
            let boundary_ok = !whole_word
                || (i == 0 || !is_word(chars[i - 1]))
                    && (i + n >= chars.len() || !is_word(chars[i + n]));
            if boundary_ok {
                out.push(i..i + n);
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_all_returns_every_occurrence_as_character_offsets() {
        assert_eq!(find_all("cat cat", "cat", true, false), vec![0..3, 4..7]);
        assert_eq!(find_all("aaa", "aa", true, false), vec![0..2, 1..3]);
    }

    #[test]
    fn find_all_is_case_insensitive_unless_asked_otherwise() {
        assert_eq!(find_all("Cat cat CAT", "cat", false, false).len(), 3);
        assert_eq!(find_all("Cat cat CAT", "cat", true, false).len(), 1);
    }

    #[test]
    fn whole_word_matching_skips_inner_occurrences() {
        assert_eq!(
            find_all("cat cats cat", "cat", true, true),
            vec![0..3, 9..12]
        );
        assert_eq!(find_all("cat", "cat", true, true), vec![0..3]);
        assert_eq!(
            find_all("cats", "cat", true, true),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    fn find_all_counts_characters_not_bytes() {
        // The offsets are character indices; slicing a &str with them is the
        // trap this pins down.
        let t = "héllo cat cat";
        let r = find_all(t, "cat", true, false);
        // h, é, l, l, o, space, then cat at 6 and cat at 10 - é is one
        // character, not the two bytes it is in UTF-8.
        assert_eq!(r, vec![6..9, 10..13]);
        let chars: Vec<char> = t.chars().collect();
        assert_eq!(chars[r[0].clone()].iter().collect::<String>(), "cat");
    }

    #[test]
    fn an_empty_token_matches_nothing() {
        assert!(find_all("abc", "", true, false).is_empty());
        assert!(find_all("", "a", true, false).is_empty());
    }

    #[test]
    fn style_all_fills_a_slot_and_returns_the_count() {
        let mut m = MarkStyles::new();
        assert_eq!(
            m.style_all("one two one three one", "one", 0, true, true),
            3
        );
        assert_eq!(m.count(0), 3);
        assert_eq!(m.count(1), 0, "the other slots are untouched");
    }

    #[test]
    fn style_all_replaces_what_was_in_that_slot_only() {
        let mut m = MarkStyles::new();
        m.style_all("a b a", "a", 0, true, true);
        m.style_all("a b a", "b", 0, true, true);
        assert_eq!(m.count(0), 1, "the slot was replaced, not appended to");
        assert_eq!(m.ranges(0), vec![2..3]);
    }

    #[test]
    fn the_five_slots_are_independent() {
        let mut m = MarkStyles::new();
        m.style_all("x y x", "x", 0, true, true);
        m.style_all("x y x", "y", 2, true, true);
        assert_eq!(m.count(0), 2);
        assert_eq!(m.count(2), 1);
        m.clear_slot(0);
        assert_eq!(m.count(0), 0);
        assert_eq!(m.count(2), 1, "clearing one slot leaves the other");
    }

    #[test]
    fn style_one_adds_without_replacing() {
        let mut m = MarkStyles::new();
        m.style_one(0..3, 1);
        m.style_one(9..12, 1);
        assert_eq!(m.ranges(1), vec![0..3, 9..12]);
        m.style_one(0..3, 1);
        assert_eq!(m.count(1), 2, "the same range twice is one mark");
    }

    #[test]
    fn style_one_keeps_the_slots_sorted() {
        let mut m = MarkStyles::new();
        m.style_one(20..24, 0);
        m.style_one(3..6, 0);
        m.style_one(11..13, 0);
        let starts: Vec<usize> = m.ranges(0).iter().map(|r| r.start).collect();
        assert_eq!(starts, vec![3, 11, 20]);
    }

    #[test]
    fn next_walks_the_ranges_and_wraps() {
        let mut m = MarkStyles::new();
        m.style_one(4..7, 0);
        m.style_one(20..23, 0);
        assert_eq!(m.next(0, 0, 1), Some(4));
        assert_eq!(m.next(4, 0, 1), Some(20));
        assert_eq!(m.next(20, 0, 1), Some(4), "wraps to the first");
        assert_eq!(m.next(20, 0, -1), Some(4));
        assert_eq!(m.next(4, 0, -1), Some(20), "wraps to the last");
        assert_eq!(
            m.next(0, 1, 1),
            None,
            "an empty slot has nothing to jump to"
        );
    }

    #[test]
    fn next_on_an_out_of_range_slot_is_none() {
        let m = MarkStyles::new();
        assert_eq!(m.next(0, 99, 1), None);
        assert_eq!(m.count(99), 0);
        m.clone().clear_slot(99); // must not panic
    }

    #[test]
    fn gather_returns_the_highlighted_text_in_order() {
        let mut m = MarkStyles::new();
        m.style_all("alpha beta alpha", "alpha", 0, true, true);
        assert_eq!(m.gather("alpha beta alpha", 0), "alpha\nalpha");
        assert_eq!(m.gather("alpha beta alpha", 1), "");
    }

    #[test]
    fn gather_slices_by_character_not_byte() {
        let t = "éxa éxa";
        let mut m = MarkStyles::new();
        m.style_all(t, "éxa", 0, true, true);
        assert_eq!(m.gather(t, 0), "éxa\néxa");
    }

    #[test]
    fn an_edit_before_a_range_shifts_it() {
        let mut m = MarkStyles::new();
        m.style_one(10..14, 0);
        m.shift(2, 0, 5); // five characters inserted at 2
        assert_eq!(m.ranges(0), vec![15..19]);
    }

    #[test]
    fn an_edit_after_a_range_leaves_it_alone() {
        let mut m = MarkStyles::new();
        m.style_one(2..6, 0);
        m.shift(20, 3, 0);
        assert_eq!(m.ranges(0), vec![2..6]);
    }

    #[test]
    fn an_edit_inside_a_range_drops_it() {
        let mut m = MarkStyles::new();
        m.style_one(4..10, 0);
        m.shift(6, 2, 0); // the highlighted text was edited
        assert!(
            m.ranges(0).is_empty(),
            "a highlight over deleted text is gone"
        );
    }

    #[test]
    fn typing_at_the_start_of_a_range_pushes_it_rather_than_dropping_it() {
        // The boundary rule: an insertion deletes nothing, so no highlight is
        // "overlapped" and every range at or to its right simply moves.
        let mut m = MarkStyles::new();
        m.style_one(0..3, 0);
        m.shift(0, 0, 2);
        assert_eq!(m.ranges(0), vec![2..5]);
    }

    #[test]
    fn typing_at_the_end_of_a_range_leaves_it_alone() {
        let mut m = MarkStyles::new();
        m.style_one(0..3, 0);
        m.shift(3, 0, 2);
        assert_eq!(m.ranges(0), vec![0..3]);
    }

    #[test]
    fn a_deletion_pulls_the_ranges_after_it_back() {
        let mut m = MarkStyles::new();
        m.style_one(20..24, 0);
        m.shift(10, 6, 0);
        assert_eq!(m.ranges(0), vec![14..18]);
    }

    #[test]
    fn clear_all_empties_every_slot() {
        let mut m = MarkStyles::new();
        m.style_all("a b a", "a", 0, true, true);
        m.style_all("a b a", "b", 3, true, true);
        assert!(!m.is_empty());
        m.clear_all();
        assert!(m.is_empty());
    }

    #[test]
    fn there_are_five_slots_with_five_colours() {
        assert_eq!(SLOTS, 5);
        assert_eq!(COLOURS.len(), 5);
        // Distinct, so the UI can name them "1st" through "5th" honestly.
        for (i, a) in COLOURS.iter().enumerate() {
            for b in COLOURS.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }
}
