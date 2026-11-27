// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The paste history: Notepad++'s Clipboard History plugin, built in.
//!
//! Every copy, cut and paste the editor puts on the clipboard is remembered, so
//! the second-most-recent thing you copied is one click away instead of
//! re-finding it. The list is capped and de-duplicated, because a history that
//! holds forty copies of the same variable name is not a history.

/// The most recent entries first.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct History {
    pub items: Vec<String>,
}

/// How many entries are kept. Notepad++'s plugin keeps 20 by default; 25 leaves
/// a little room without letting the file grow.
pub const CAP: usize = 25;

/// The shortest text worth remembering. A single character copied twice is
/// noise, and a one-character entry is never what someone means to paste.
pub const MIN_LEN: usize = 2;

impl History {
    /// Remember `text`. Blanks, one-character fragments and text already at the
    /// front are ignored; a repeat moves to the front rather than duplicating.
    pub fn push(&mut self, text: &str) {
        if text.chars().count() < MIN_LEN || text.trim().is_empty() {
            return;
        }
        if self.items.first().map(|s| s.as_str()) == Some(text) {
            return;
        }
        self.items.retain(|s| s != text);
        self.items.insert(0, text.to_string());
        self.items.truncate(CAP);
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn get(&self, index: usize) -> Option<&str> {
        self.items.get(index).map(|s| s.as_str())
    }
}

pub fn save(path: &std::path::Path, h: &History) -> Result<(), String> {
    let s = serde_json::to_string_pretty(h).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())
}

pub fn load(path: &std::path::Path) -> Result<History, String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_entry_is_first() {
        let mut h = History::default();
        h.push("one");
        h.push("two");
        assert_eq!(h.items, vec!["two", "one"]);
        assert_eq!(h.get(0), Some("two"));
        assert_eq!(h.get(2), None);
    }

    #[test]
    fn a_repeat_moves_to_the_front_instead_of_duplicating() {
        let mut h = History::default();
        h.push("alpha");
        h.push("beta");
        h.push("gamma");
        h.push("alpha");
        assert_eq!(h.items, vec!["alpha", "gamma", "beta"]);
    }

    #[test]
    fn copying_the_same_thing_twice_in_a_row_records_it_once() {
        let mut h = History::default();
        h.push("same");
        h.push("same");
        assert_eq!(h.items.len(), 1);
    }

    #[test]
    fn tiny_and_blank_entries_are_not_recorded() {
        let mut h = History::default();
        h.push("");
        h.push("x");
        h.push("  ");
        assert!(h.items.is_empty(), "{:?}", h.items);
        h.push("xy");
        assert_eq!(h.items.len(), 1, "two characters is the floor");
    }

    #[test]
    fn the_list_is_capped() {
        let mut h = History::default();
        for i in 0..(CAP + 20) {
            h.push(&format!("entry {i}"));
        }
        assert_eq!(h.items.len(), CAP);
        assert_eq!(h.items[0], "entry 44", "the newest is kept");
        assert!(
            !h.items.iter().any(|s| s == "entry 0"),
            "the oldest is gone"
        );
    }

    #[test]
    fn an_entry_can_be_removed_and_the_list_cleared() {
        let mut h = History::default();
        h.push("a1");
        h.push("b2");
        h.push("c3");
        h.remove(1);
        assert_eq!(h.items, vec!["c3", "a1"]);
        h.remove(99);
        assert_eq!(h.items.len(), 2, "an index past the end does nothing");
        h.clear();
        assert!(h.items.is_empty());
    }

    #[test]
    fn multiline_entries_survive() {
        let mut h = History::default();
        h.push("line one\nline two\n");
        assert_eq!(h.get(0), Some("line one\nline two\n"));
    }

    #[test]
    fn the_history_round_trips_through_the_file() {
        let mut h = History::default();
        h.push("first");
        h.push("second");
        let dir = std::env::temp_dir().join(format!("macpad-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clipboard.json");
        save(&path, &h).expect("save");
        let back = load(&path).expect("load");
        assert_eq!(back, h);
        std::fs::remove_dir_all(&dir).ok();
    }
}
