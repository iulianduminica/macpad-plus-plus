// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Split view: two editor panes side by side or stacked.
//!
//! Notepad++ calls this "View ▸ Move to Other View". The model here is a pair
//! of panes, each holding a list of document indices; a document lives in
//! exactly one pane, so the two panes can be painted independently in one
//! frame. The logic is pure — the shell only draws it — which makes the
//! index bookkeeping testable on its own.

use serde::{Deserialize, Serialize};

/// How the two panes are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SplitDir {
    /// Side by side.
    #[default]
    Vertical,
    /// Stacked.
    Horizontal,
}

/// One pane: the documents it shows and which of them is active.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pane {
    pub docs: Vec<usize>,
    pub active: usize,
}

impl Pane {
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// The active document index, if any.
    pub fn current(&self) -> Option<usize> {
        self.docs
            .get(self.active.min(self.docs.len().saturating_sub(1)))
            .copied()
    }

    pub fn select(&mut self, doc: usize) -> bool {
        match self.docs.iter().position(|d| *d == doc) {
            Some(i) => {
                self.active = i;
                true
            }
            None => false,
        }
    }

    pub fn push(&mut self, doc: usize) {
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
    }

    /// Remove a document, keeping `active` on a neighbour where possible.
    pub fn remove(&mut self, doc: usize) -> bool {
        let Some(i) = self.docs.iter().position(|d| *d == doc) else {
            return false;
        };
        self.docs.remove(i);
        if self.active >= self.docs.len() {
            self.active = self.docs.len().saturating_sub(1);
        } else if i < self.active {
            self.active -= 1;
        }
        true
    }

    // ---- Tab navigation ----
    //
    // Notepad++'s View > Tab menu. These move the active position within this
    // pane's own tab order, which is what makes them correct in a split: "next
    // tab" in the left pane must not jump to the right pane's document.

    /// Activate the next tab, wrapping at the end.
    pub fn activate_next(&mut self) -> bool {
        if self.docs.len() < 2 {
            return false;
        }
        self.active = (self.active + 1) % self.docs.len();
        true
    }

    /// Activate the previous tab, wrapping at the start.
    pub fn activate_prev(&mut self) -> bool {
        if self.docs.len() < 2 {
            return false;
        }
        self.active = (self.active + self.docs.len() - 1) % self.docs.len();
        true
    }

    /// Activate the first tab.
    pub fn activate_first(&mut self) -> bool {
        if self.docs.is_empty() || self.active == 0 {
            return false;
        }
        self.active = 0;
        true
    }

    /// Activate the last tab.
    pub fn activate_last(&mut self) -> bool {
        let last = self.docs.len().saturating_sub(1);
        if self.docs.is_empty() || self.active == last {
            return false;
        }
        self.active = last;
        true
    }

    /// Activate the tab at position `n` (0-based).
    pub fn activate_nth(&mut self, n: usize) -> bool {
        if n >= self.docs.len() || self.active == n {
            return false;
        }
        self.active = n;
        true
    }

    /// Swap the active tab one place toward the start, staying active on the
    /// same document. This is the reorder, not the navigation.
    pub fn move_backward(&mut self) -> bool {
        if self.active == 0 || self.active >= self.docs.len() {
            return false;
        }
        self.docs.swap(self.active, self.active - 1);
        self.active -= 1;
        true
    }

    /// Swap the active tab one place toward the end.
    pub fn move_forward(&mut self) -> bool {
        let last = self.docs.len().saturating_sub(1);
        if self.active >= last {
            return false;
        }
        self.docs.swap(self.active, self.active + 1);
        self.active += 1;
        true
    }

    /// Move the active tab to the start of the strip.
    pub fn move_to_start(&mut self) -> bool {
        if self.active == 0 || self.active >= self.docs.len() {
            return false;
        }
        let doc = self.docs.remove(self.active);
        self.docs.insert(0, doc);
        self.active = 0;
        true
    }

    /// Move the active tab to the end of the strip.
    pub fn move_to_end(&mut self) -> bool {
        let last = self.docs.len().saturating_sub(1);
        if self.active >= last {
            return false;
        }
        let doc = self.docs.remove(self.active);
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
        true
    }
}

/// The split state. `right` is `None` while the view is not split.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Split {
    pub left: Pane,
    pub right: Option<Pane>,
    pub dir: SplitDir,
    /// Fraction of the width (or height) given to the left pane.
    pub fraction: f32,
    /// Pane with the keyboard: 0 = left, 1 = right.
    pub focused: usize,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            left: Pane::default(),
            right: None,
            dir: SplitDir::Vertical,
            fraction: 0.5,
            focused: 0,
        }
    }
}

pub const MIN_FRACTION: f32 = 0.1;
pub const MAX_FRACTION: f32 = 0.9;

impl Split {
    pub fn is_split(&self) -> bool {
        self.right.is_some()
    }

    pub fn split(&mut self, dir: SplitDir) {
        self.dir = dir;
        if self.right.is_none() {
            self.right = Some(Pane::default());
        }
    }

    pub fn unsplit(&mut self) {
        if let Some(right) = self.right.take() {
            self.left.docs.extend(right.docs);
            self.left.active = self.left.docs.len().saturating_sub(1);
        }
        self.focused = 0;
    }

    pub fn pane(&self, i: usize) -> Option<&Pane> {
        match i {
            0 => Some(&self.left),
            1 => self.right.as_ref(),
            _ => None,
        }
    }

    pub fn pane_mut(&mut self, i: usize) -> Option<&mut Pane> {
        match i {
            0 => Some(&mut self.left),
            1 => self.right.as_mut(),
            _ => None,
        }
    }

    /// The other pane index, or None when not split.
    pub fn other(&self, i: usize) -> Option<usize> {
        if self.is_split() { Some(1 - i) } else { None }
    }

    /// The document in the focused pane.
    pub fn current(&self) -> Option<usize> {
        self.pane(self.focused).and_then(|p| p.current())
    }

    /// Which pane holds a document.
    pub fn pane_of(&self, doc: usize) -> Option<usize> {
        if self.left.docs.contains(&doc) {
            return Some(0);
        }
        if self.right.as_ref().is_some_and(|p| p.docs.contains(&doc)) {
            return Some(1);
        }
        None
    }

    /// Move a document to the other pane, focusing it there. Returns false
    /// when there is no other pane, or the document is not in this split.
    pub fn move_to_other(&mut self, doc: usize) -> bool {
        let Some(from) = self.pane_of(doc) else {
            return false;
        };
        let Some(to) = self.other(from) else {
            return false;
        };
        if !self.pane_mut(from).is_some_and(|p| p.remove(doc)) {
            return false;
        }
        if let Some(p) = self.pane_mut(to) {
            p.push(doc);
        }
        self.focused = to;
        true
    }

    /// Close the pane that is not focused, moving its documents to the
    /// focused one. A single pane always ends up as `left`.
    pub fn close_other(&mut self) -> bool {
        let Some(other) = self.other(self.focused) else {
            return false;
        };
        let mut kept = self.pane(self.focused).cloned().unwrap_or_default();
        let gone = self.pane(other).cloned().unwrap_or_default();
        // The document being looked at stays selected after the merge.
        let focus_doc = kept.current();
        kept.docs.extend(gone.docs);
        kept.active = focus_doc
            .and_then(|d| kept.docs.iter().position(|x| *x == d))
            .unwrap_or(kept.docs.len().saturating_sub(1));
        self.left = kept;
        self.right = None;
        self.focused = 0;
        true
    }

    /// True when the layout accounts for every document: each index in
    /// `0..n` appears in exactly one pane. A default-constructed split covers
    /// nothing, so a session written before splits existed is rejected rather
    /// than adopted empty.
    pub fn covers(&self, n: usize) -> bool {
        let mut seen = vec![false; n];
        let panes = std::iter::once(&self.left).chain(self.right.iter());
        for p in panes {
            for d in &p.docs {
                if *d >= n || seen[*d] {
                    return false;
                }
                seen[*d] = true;
            }
        }
        seen.iter().all(|s| *s)
    }

    pub fn set_fraction(&mut self, f: f32) {
        self.fraction = f.clamp(MIN_FRACTION, MAX_FRACTION);
    }

    /// Drop a closed document from both panes. Returns true when the focused
    /// pane still has something to show.
    pub fn document_closed(&mut self, doc: usize) -> bool {
        let mut shifted = Vec::new();
        for i in 0..2 {
            if let Some(p) = self.pane_mut(i) {
                let was = p.active;
                if p.remove(doc) && p.active < was {
                    shifted.push(i);
                }
            }
        }
        // Renumber: indices above the closed one move down by one.
        for i in 0..2 {
            if let Some(p) = self.pane_mut(i) {
                for d in &mut p.docs {
                    if *d > doc {
                        *d -= 1;
                    }
                }
            }
        }
        self.pane(self.focused).is_some_and(|p| !p.is_empty())
    }

    /// Adopt a freshly created document into the focused pane.
    pub fn document_opened(&mut self, doc: usize) {
        if let Some(p) = self.pane_mut(self.focused) {
            p.push(doc);
        } else {
            self.left.push(doc);
            self.focused = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split_with(left: &[usize], right: Option<&[usize]>) -> Split {
        Split {
            left: Pane {
                docs: left.to_vec(),
                active: left.len().saturating_sub(1),
            },
            right: right.map(|r| Pane {
                docs: r.to_vec(),
                active: r.len().saturating_sub(1),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn an_unsplit_view_has_one_pane() {
        let s = Split::default();
        assert!(!s.is_split());
        assert_eq!(s.other(0), None);
        assert_eq!(s.pane(1), None);
        assert_eq!(s.pane(0).map(|p| p.is_empty()), Some(true));
    }

    #[test]
    fn splitting_adds_an_empty_second_pane() {
        let mut s = split_with(&[0, 1], None);
        s.split(SplitDir::Horizontal);
        assert!(s.is_split());
        assert_eq!(s.dir, SplitDir::Horizontal);
        assert_eq!(s.pane(1).map(|p| p.docs.as_slice()), Some([].as_slice()));
        assert_eq!(s.current(), Some(1), "the left pane keeps the focus");
    }

    #[test]
    fn moving_a_document_focuses_the_other_pane() {
        let mut s = split_with(&[0, 1], Some(&[2]));
        assert!(s.move_to_other(1));
        assert_eq!(s.pane(0).map(|p| p.docs.as_slice()), Some([0].as_slice()));
        assert_eq!(
            s.pane(1).map(|p| p.docs.as_slice()),
            Some([2, 1].as_slice())
        );
        assert_eq!(s.focused, 1);
        assert_eq!(s.current(), Some(1));
    }

    #[test]
    fn moving_without_a_second_pane_does_nothing() {
        let mut s = split_with(&[0, 1], None);
        assert!(!s.move_to_other(0));
        assert_eq!(
            s.pane(0).map(|p| p.docs.as_slice()),
            Some([0, 1].as_slice())
        );
        assert_eq!(s.focused, 0);
    }

    #[test]
    fn moving_a_foreign_document_fails() {
        let mut s = split_with(&[0], Some(&[1]));
        assert!(!s.move_to_other(9));
    }

    #[test]
    fn unsplit_merges_the_panes() {
        let mut s = split_with(&[0], Some(&[1, 2]));
        s.unsplit();
        assert!(!s.is_split());
        assert_eq!(s.left.docs, vec![0, 1, 2]);
        assert_eq!(s.left.active, 2);
        assert_eq!(s.focused, 0);
    }

    #[test]
    fn closing_the_other_pane_merges_into_the_focused_one() {
        let mut s = split_with(&[0, 1], Some(&[2]));
        s.focused = 1;
        assert!(s.close_other());
        assert!(!s.is_split());
        assert_eq!(s.focused, 0, "a single pane is always the left one");
        assert_eq!(s.left.docs, vec![2, 0, 1]);
    }

    #[test]
    fn closing_the_left_pane_moves_the_right_one_into_place() {
        let mut s = split_with(&[0], Some(&[1, 2]));
        s.focused = 1;
        assert!(s.close_other());
        assert!(!s.is_split());
        // Closing a view moves its tabs into the surviving one; no document
        // is closed as a side effect.
        assert_eq!(s.left.docs, vec![1, 2, 0]);
        assert_eq!(s.current(), Some(2), "the document being looked at stays");
    }

    #[test]
    fn closing_a_document_renumbers_the_panes() {
        let mut s = split_with(&[0, 1, 3], Some(&[2, 4]));
        s.focused = 1;
        assert!(s.document_closed(2));
        assert_eq!(
            s.pane(0).map(|p| p.docs.as_slice()),
            Some([0, 1, 2].as_slice())
        );
        assert_eq!(s.pane(1).map(|p| p.docs.as_slice()), Some([3].as_slice()));
    }

    #[test]
    fn closing_the_last_document_empties_the_pane() {
        let mut s = split_with(&[0], Some(&[1]));
        s.focused = 1;
        assert!(!s.document_closed(1), "the focused pane is now empty");
        assert_eq!(s.pane(1).map(|p| p.docs.as_slice()), Some([].as_slice()));
        assert_eq!(s.pane(0).map(|p| p.docs.as_slice()), Some([0].as_slice()));
    }

    #[test]
    fn removing_a_document_keeps_the_active_neighbour() {
        let mut p = Pane {
            docs: vec![5, 6, 7],
            active: 1,
        };
        assert!(p.remove(5));
        assert_eq!(p.active, 0, "the index shifted down");
        assert!(p.remove(7));
        assert_eq!(p.docs, vec![6]);
        assert_eq!(p.current(), Some(6));
        assert!(!p.remove(7), "already gone");
    }

    #[test]
    fn removing_the_active_document_selects_a_neighbour() {
        let mut p = Pane {
            docs: vec![1, 2, 3],
            active: 2,
        };
        p.remove(3);
        assert_eq!(p.active, 1);
        assert_eq!(p.current(), Some(2));
    }

    #[test]
    fn selecting_a_document_focuses_its_tab() {
        let mut p = Pane {
            docs: vec![4, 5],
            active: 0,
        };
        assert!(p.select(5));
        assert_eq!(p.active, 1);
        assert!(!p.select(9));
        assert_eq!(p.active, 1, "a failed select changes nothing");
    }

    #[test]
    fn opening_a_document_lands_in_the_focused_pane() {
        let mut s = split_with(&[0], Some(&[1]));
        s.focused = 1;
        s.document_opened(2);
        assert_eq!(
            s.pane(1).map(|p| p.docs.as_slice()),
            Some([1, 2].as_slice())
        );
        assert_eq!(s.current(), Some(2));
    }

    #[test]
    fn the_divider_stays_inside_the_window() {
        let mut s = Split::default();
        s.set_fraction(0.02);
        assert_eq!(s.fraction, MIN_FRACTION);
        s.set_fraction(0.98);
        assert_eq!(s.fraction, MAX_FRACTION);
        s.set_fraction(0.4);
        assert_eq!(s.fraction, 0.4);
    }

    #[test]
    fn pane_lookup_is_bounded() {
        let s = split_with(&[0], Some(&[1]));
        assert!(s.pane(0).is_some());
        assert!(s.pane(1).is_some());
        assert!(s.pane(2).is_none());
        assert_eq!(s.pane_of(1), Some(1));
        assert_eq!(s.pane_of(9), None);
    }

    #[test]
    fn a_layout_covers_the_documents_it_lists() {
        let s = split_with(&[0, 1], Some(&[2]));
        assert!(s.covers(3));
        assert!(!s.covers(0), "a layout with tabs cannot cover no documents");
        // A document the panes do not list.
        assert!(!s.covers(4));
        // An index out of range.
        let extra = split_with(&[0, 1, 7], Some(&[2]));
        assert!(!extra.covers(3));
        // The same document in both panes is not a valid layout.
        let dup = split_with(&[0, 1], Some(&[1]));
        assert!(!dup.covers(2));
    }

    #[test]
    fn an_empty_layout_covers_nothing() {
        // This is what a session written before splits existed looks like:
        // adopting it would orphan every restored document.
        assert!(!Split::default().covers(2));
        assert!(Split::default().covers(0));
    }

    #[test]
    fn tab_navigation_walks_the_pane_and_wraps() {
        let mut p = Pane {
            docs: vec![10, 11, 12],
            active: 0,
        };
        assert!(p.activate_next());
        assert_eq!(p.current(), Some(11));
        assert!(p.activate_next());
        assert!(p.activate_next(), "the last step wraps to the start");
        assert_eq!(p.active, 0);
        assert!(p.activate_prev(), "and back wraps to the end");
        assert_eq!(p.current(), Some(12));
        assert!(p.activate_first());
        assert_eq!(p.current(), Some(10));
        assert!(p.activate_last());
        assert_eq!(p.current(), Some(12));
        assert!(p.activate_nth(1));
        assert_eq!(p.current(), Some(11));
    }

    #[test]
    fn tab_navigation_reports_no_change_when_there_is_nothing_to_do() {
        // The status line is only written when these return true, so a false
        // here is "nothing happened", not "it broke".
        let mut one = Pane {
            docs: vec![7],
            active: 0,
        };
        assert!(!one.activate_next(), "one tab has no next");
        assert!(!one.activate_prev());
        assert!(!one.activate_first(), "already first");
        assert!(!one.activate_last(), "one tab is also the last");
        assert!(!one.activate_nth(0), "already that tab");
        assert!(!one.activate_nth(5), "no such tab");
        let mut empty: Pane = Pane::default();
        assert!(!empty.activate_next());
        assert!(!empty.activate_first());
        assert!(!empty.move_forward());
    }

    #[test]
    fn moving_a_tab_reorders_it_and_stays_on_the_same_document() {
        // The distinction that matters: navigation changes which tab is active,
        // moving changes the order. Neither may lose the document you are on.
        let mut p = Pane {
            docs: vec![10, 11, 12],
            active: 1,
        };
        assert!(p.move_backward());
        assert_eq!(p.docs, vec![11, 10, 12], "the order changed");
        assert_eq!(p.current(), Some(11), "and the same document is active");
        assert!(p.move_forward());
        assert_eq!(p.docs, vec![10, 11, 12]);
        assert_eq!(p.current(), Some(11));
        assert!(p.move_to_end());
        assert_eq!(p.docs, vec![10, 12, 11]);
        assert_eq!(p.current(), Some(11));
        assert!(p.move_to_start());
        assert_eq!(p.docs, vec![11, 10, 12]);
        assert_eq!(p.current(), Some(11));
        assert!(!p.move_to_start(), "already at the start");
    }

    #[test]
    fn the_layout_survives_a_toml_round_trip() {
        let s = split_with(&[0, 1], Some(&[2]));
        let text = toml::to_string(&s).unwrap();
        let back: Split = toml::from_str(&text).unwrap();
        assert_eq!(back, s);
    }
}
