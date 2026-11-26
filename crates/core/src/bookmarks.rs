// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bookmark line operations: Notepad++'s Search ▸ Bookmark submenu.
//!
//! Toggle, Next and Previous live in `Document`, because they are about the
//! caret and the margin. The rest are about **lines as a set**: copy the marked
//! lines, cut them, delete them, delete everything except them, replace them
//! with the clipboard. Those are pure functions over text and a set of line
//! numbers, which is what makes them testable without an editor.
//!
//! Every function returns the surviving bookmark set as well as the new text.
//! A line operation that loses your bookmarks is the annoying kind: you mark
//! forty lines, cut them, and now you cannot walk the result. So the mapping
//! from old line to new line is part of the answer, not an afterthought.
//!
//! Line numbers are **0-based character-model lines**, matching `Rope`: a
//! document ending in a newline has an empty last line, and `split('\n')`
//! produces exactly `line_count()` entries.

use std::collections::BTreeSet;

/// The marked lines, in document order, as one block of text.
///
/// Notepad++'s "Copy Bookmarked Lines" puts them on the clipboard in the order
/// they appear, each on its own line, with no trailing newline.
pub fn gather(text: &str, marks: &BTreeSet<usize>) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let picked: Vec<&str> = marks
        .iter()
        .filter_map(|l| lines.get(*l).copied())
        .collect();
    picked.join("\n")
}

/// Keep the marked lines, or keep everything except them.
///
/// Returns the new text and the bookmarks of the lines that survived. Removing
/// the marked lines leaves no bookmarks; removing the unmarked ones leaves every
/// surviving line bookmarked, which is what the new indices say.
pub fn filter(text: &str, marks: &BTreeSet<usize>, keep_marked: bool) -> (String, BTreeSet<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
    let mut new_marks = BTreeSet::new();
    for (i, line) in lines.iter().enumerate() {
        let marked = marks.contains(&i);
        if marked == keep_marked {
            // Only a survivor that was marked is marked afterwards. Removing
            // the marked lines leaves unmarked survivors, so their marks stay
            // empty; keeping only the marked ones marks every survivor.
            if marked {
                new_marks.insert(kept.len());
            }
            kept.push(line);
        }
    }
    (kept.join("\n"), new_marks)
}

/// Every line that is not bookmarked. Notepad++'s "Inverse Bookmarks", which is
/// how you flip a selection of forty lines inside a file of four hundred.
pub fn inverse(marks: &BTreeSet<usize>, line_count: usize) -> BTreeSet<usize> {
    (0..line_count).filter(|i| !marks.contains(i)).collect()
}

/// Replace each bookmarked line with `block`, as Notepad++'s "Paste to (Replace)
/// Bookmarked Lines" does.
///
/// A clipboard holding three lines turns each bookmarked line into three lines,
/// and the bookmarks move to the first line of each block — the position you
/// need them at to walk the result.
pub fn replace_lines(
    text: &str,
    marks: &BTreeSet<usize>,
    block: &str,
) -> (String, BTreeSet<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let insert: Vec<&str> = block.split('\n').collect();
    let n = insert.len();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + marks.len() * n);
    let mut new_marks = BTreeSet::new();
    for (i, line) in lines.iter().enumerate() {
        if marks.contains(&i) {
            new_marks.insert(out.len());
            out.extend(insert.iter().copied());
        } else {
            out.push(line);
        }
    }
    (out.join("\n"), new_marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[usize]) -> BTreeSet<usize> {
        v.iter().copied().collect()
    }

    #[test]
    fn gather_returns_the_marked_lines_in_order() {
        let t = "one\ntwo\nthree\nfour";
        assert_eq!(gather(t, &set(&[1, 3])), "two\nfour");
        assert_eq!(gather(t, &set(&[0])), "one");
        assert_eq!(gather(t, &set(&[])), "", "nothing marked, nothing gathered");
    }

    #[test]
    fn gather_ignores_a_mark_past_the_end() {
        // A bookmark on a line that was deleted out from under the set.
        let t = "one\ntwo";
        assert_eq!(gather(t, &set(&[1, 9])), "two");
    }

    #[test]
    fn removing_the_marked_lines_leaves_no_bookmarks() {
        let t = "one\ntwo\nthree\nfour";
        let (text, marks) = filter(t, &set(&[1, 3]), false);
        assert_eq!(text, "one\nthree");
        assert!(
            marks.is_empty(),
            "the marked lines are gone, so their marks are"
        );
    }

    #[test]
    fn keeping_only_the_marked_lines_bookmarks_every_survivor() {
        let t = "one\ntwo\nthree\nfour";
        let (text, marks) = filter(t, &set(&[1, 3]), true);
        assert_eq!(text, "two\nfour");
        assert_eq!(
            marks,
            set(&[0, 1]),
            "the survivors moved up, and are all marked"
        );
    }

    #[test]
    fn filter_on_an_empty_set_changes_nothing() {
        let t = "one\ntwo\nthree";
        let (text, marks) = filter(t, &set(&[]), false);
        assert_eq!(text, t, "removing nothing");
        assert!(marks.is_empty());
        let (text2, marks2) = filter(t, &set(&[]), true);
        assert_eq!(text2, "", "keeping nothing of an empty selection");
        assert!(marks2.is_empty());
    }

    #[test]
    fn inverse_flips_the_set_over_the_whole_document() {
        assert_eq!(inverse(&set(&[1, 3]), 4), set(&[0, 2]));
        assert_eq!(
            inverse(&set(&[]), 3),
            set(&[0, 1, 2]),
            "none marked, so all"
        );
        assert_eq!(
            inverse(&set(&[0, 1, 2]), 3),
            set(&[]),
            "all marked, so none"
        );
        assert_eq!(inverse(&set(&[]), 0), set(&[]), "an empty document");
    }

    #[test]
    fn inverse_ignores_marks_past_the_end() {
        // A mark on a line that no longer exists must not create lines.
        assert_eq!(inverse(&set(&[0, 7]), 3), set(&[1, 2]));
    }

    #[test]
    fn replacing_a_bookmarked_line_with_one_line_keeps_the_count() {
        let t = "one\ntwo\nthree";
        let (text, marks) = replace_lines(t, &set(&[1]), "NEW");
        assert_eq!(text, "one\nNEW\nthree");
        assert_eq!(marks, set(&[1]), "the bookmark stays on the replaced line");
    }

    #[test]
    fn replacing_with_a_block_grows_the_document_and_moves_the_marks() {
        let t = "one\ntwo\nthree\nfour";
        let (text, marks) = replace_lines(t, &set(&[1, 3]), "a\nb");
        assert_eq!(text, "one\na\nb\nthree\na\nb");
        // Line 1 became lines 1-2; line 3 became lines 4-5.
        assert_eq!(
            marks,
            set(&[1, 4]),
            "each mark sits on the first line of its block"
        );
    }

    #[test]
    fn replacing_nothing_changes_nothing() {
        let t = "one\ntwo";
        let (text, marks) = replace_lines(t, &set(&[]), "x");
        assert_eq!(text, t);
        assert!(marks.is_empty());
    }

    #[test]
    fn a_document_ending_in_a_newline_keeps_its_empty_last_line() {
        // The rope counts a trailing newline as an empty last line, and these
        // functions have to agree with it or every index is off by one.
        let t = "one\ntwo\n";
        assert_eq!(t.split('\n').count(), 3, "the phantom last line is line 2");
        let (text, marks) = filter(t, &set(&[2]), false);
        assert_eq!(text, "one\ntwo", "removing the empty last line");
        assert!(marks.is_empty());
        assert_eq!(
            gather(t, &set(&[2])),
            "",
            "the last line is empty, and gather says so"
        );
    }

    #[test]
    fn cut_is_gather_plus_filter() {
        let t = "one\ntwo\nthree\nfour";
        let marks = set(&[0, 2]);
        let cut = gather(t, &marks);
        let (rest, _) = filter(t, &marks, false);
        assert_eq!(cut, "one\nthree");
        assert_eq!(rest, "two\nfour");
    }

    #[test]
    fn a_single_line_document_behaves() {
        let t = "only";
        assert_eq!(gather(t, &set(&[0])), "only");
        let (text, marks) = filter(t, &set(&[0]), false);
        assert_eq!(text, "", "the last line gone leaves an empty document");
        assert!(marks.is_empty());
    }
}
