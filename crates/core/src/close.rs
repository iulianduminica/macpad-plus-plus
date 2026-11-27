// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Which documents a "Close Multiple Documents" command would close.
//!
//! Notepad++'s File menu has five of them, and each is a rule about a position
//! in the tab strip. Keeping the rules here, as a function over plain data, is
//! what makes them testable: the interesting cases are all edges - the active
//! document sitting at position 0, nothing to the right of the caret tab, a
//! document that is both pinned and unchanged.

/// The five variants, plus Close All.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseWhich {
    All,
    AllButActive,
    AllButPinned,
    ToLeft,
    ToRight,
    Unchanged,
}

/// The indices, in tab order, that a command would close.
///
/// `pinned` and `modified` are per-document flags in tab order; `active` is the
/// index the user is looking at. The caller closes the returned indices from the
/// back, because closing one renumbers the rest.
pub fn close_targets(
    which: CloseWhich,
    pinned: &[bool],
    modified: &[bool],
    active: usize,
) -> Vec<usize> {
    let n = pinned.len().min(modified.len());
    (0..n)
        .filter(|&i| match which {
            CloseWhich::All => true,
            CloseWhich::AllButActive => i != active,
            CloseWhich::AllButPinned => !pinned[i],
            CloseWhich::ToLeft => i < active,
            CloseWhich::ToRight => i > active,
            CloseWhich::Unchanged => !modified[i],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_closes_everything() {
        assert_eq!(
            close_targets(
                CloseWhich::All,
                &[false, false, false],
                &[true, true, true],
                1
            ),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn all_but_active_keeps_the_one_you_are_looking_at() {
        assert_eq!(
            close_targets(
                CloseWhich::AllButActive,
                &[false, false, false],
                &[true, true, true],
                1
            ),
            vec![0, 2]
        );
    }

    #[test]
    fn pinned_documents_survive() {
        assert_eq!(
            close_targets(
                CloseWhich::AllButPinned,
                &[true, false, true],
                &[true, true, true],
                0
            ),
            vec![1],
            "both pinned tabs stay, including the active one"
        );
    }

    #[test]
    fn left_and_right_are_strictly_about_position() {
        assert_eq!(
            close_targets(
                CloseWhich::ToLeft,
                &[false, false, false],
                &[true, true, true],
                1
            ),
            vec![0]
        );
        assert_eq!(
            close_targets(
                CloseWhich::ToRight,
                &[false, false, false],
                &[true, true, true],
                1
            ),
            vec![2]
        );
        assert!(
            close_targets(CloseWhich::ToLeft, &[false, false], &[true, true], 0).is_empty(),
            "nothing is left of the first tab"
        );
        assert!(
            close_targets(CloseWhich::ToRight, &[false, false], &[true, true], 1).is_empty(),
            "nothing is right of the last tab"
        );
    }

    #[test]
    fn unchanged_closes_saved_documents_and_keeps_dirty_ones() {
        assert_eq!(
            close_targets(
                CloseWhich::Unchanged,
                &[false, false, false],
                &[false, true, false],
                1
            ),
            vec![0, 2],
            "the dirty tab stays"
        );
    }

    #[test]
    fn a_pinned_unchanged_document_is_kept_by_the_pinned_rule_and_closed_by_the_other() {
        // The two rules are independent, and that is the point: "Close All but
        // Pinned" respects the pin, "Close All Unchanged" does not.
        let pinned = [true, false];
        let modified = [false, false];
        assert_eq!(
            close_targets(CloseWhich::AllButPinned, &pinned, &modified, 0),
            vec![1]
        );
        assert_eq!(
            close_targets(CloseWhich::Unchanged, &pinned, &modified, 0),
            vec![0, 1]
        );
    }

    #[test]
    fn mismatched_flag_lengths_use_the_shorter_list() {
        assert_eq!(
            close_targets(CloseWhich::All, &[false, false, false], &[true], 0),
            vec![0],
            "never index past the shorter table"
        );
    }
}
