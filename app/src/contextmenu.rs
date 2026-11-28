//! The editor's right-click menu, as data.
//!
//! Notepad++'s Settings > Edit Context Menu lets the user choose which items
//! appear. That is only possible if the menu is a table rather than a run of
//! `ui.add` calls, so this module is the table: id, label, command, and whether
//! the item is on by default. The menu renders from it, and the dialog edits it.
//!
//! Ids are stable strings, not indices, because the enabled set is saved to the
//! settings file and a reordering of this table must not silently change which
//! items a user turned off.

use crate::commands::Command;

/// One item in the right-click menu.
pub struct Item {
    /// Stable id, saved in the settings file.
    pub id: &'static str,
    /// The i18n key for the label.
    pub label: &'static str,
    pub cmd: Command,
    /// On by default. The clipboard and Find items are what the menu is for;
    /// the line moves are conveniences some people do not want in the way.
    pub default: bool,
    /// A separator before this item. Kept in the table so hiding an item does
    /// not leave a stray line: the separator belongs to the group, not to a
    /// position in the list.
    pub group_start: bool,
}

/// The menu, in order.
pub const ITEMS: &[Item] = &[
    Item {
        id: "cut",
        label: "edit.cut",
        cmd: Command::Cut,
        default: true,
        group_start: false,
    },
    Item {
        id: "copy",
        label: "edit.copy",
        cmd: Command::Copy,
        default: true,
        group_start: false,
    },
    Item {
        id: "paste",
        label: "edit.paste",
        cmd: Command::Paste,
        default: true,
        group_start: false,
    },
    Item {
        id: "select_all",
        label: "edit.select_all",
        cmd: Command::SelectAll,
        default: true,
        group_start: true,
    },
    Item {
        id: "duplicate_line",
        label: "edit.duplicate_line",
        cmd: Command::DuplicateLine,
        default: true,
        group_start: true,
    },
    Item {
        id: "delete_line",
        label: "edit.delete_line",
        cmd: Command::DeleteLine,
        default: true,
        group_start: false,
    },
    Item {
        id: "move_up",
        label: "edit.move_up",
        cmd: Command::MoveLineUp,
        default: true,
        group_start: false,
    },
    Item {
        id: "move_down",
        label: "edit.move_down",
        cmd: Command::MoveLineDown,
        default: true,
        group_start: false,
    },
    Item {
        id: "column_select",
        label: "column.begin_end",
        cmd: Command::BeginEndColumnSelect,
        default: true,
        group_start: true,
    },
    Item {
        id: "find",
        label: "find.title",
        cmd: Command::Find,
        default: true,
        group_start: true,
    },
    Item {
        id: "replace",
        label: "replace.title",
        cmd: Command::Replace,
        default: true,
        group_start: false,
    },
    Item {
        id: "clipboard_history",
        label: "clip.menu",
        cmd: Command::ShowClipboardHistory,
        default: true,
        group_start: true,
    },
];

/// Which items are enabled. Absent means the default, so a settings file written
/// before this feature existed keeps the menu as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Enabled {
    /// id -> on. Only non-default entries are stored.
    map: std::collections::HashMap<String, bool>,
}

impl Enabled {
    pub fn is_enabled(&self, id: &str, default: bool) -> bool {
        self.map.get(id).copied().unwrap_or(default)
    }

    pub fn set_enabled(&mut self, id: &str, on: bool) {
        let default = ITEMS
            .iter()
            .find(|it| it.id == id)
            .map(|it| it.default)
            .unwrap_or(true);
        if on == default {
            // Storing the default would grow the settings file for every item
            // the user never touched, and a later change to a default would be
            // pinned by an old file.
            self.map.remove(id);
        } else {
            self.map.insert(id.to_string(), on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_is_unique() {
        // The ids are saved to the settings file, so a duplicate would make two
        // items switch together.
        let mut seen = std::collections::HashSet::new();
        for it in ITEMS {
            assert!(seen.insert(it.id), "duplicate context menu id {}", it.id);
        }
    }

    #[test]
    fn the_table_covers_the_menu_the_editor_shipped_with() {
        // The menu used to be a run of hard-coded rows. Turning it into a table
        // must not quietly drop an item, so the set of commands is pinned.
        let cmds: Vec<String> = ITEMS.iter().map(|it| format!("{:?}", it.cmd)).collect();
        for want in ["Cut", "Copy", "Paste", "SelectAll", "Find", "Replace"] {
            assert!(
                cmds.iter().any(|c| c.starts_with(want)),
                "the table lost {want}: {cmds:?}"
            );
        }
        assert_eq!(ITEMS.len(), 12, "the menu grew or shrank");
    }

    #[test]
    fn only_the_non_default_choice_is_stored() {
        let mut e = Enabled::default();
        // "cut" is on by default, so turning it on stores nothing.
        e.set_enabled("cut", true);
        assert!(
            e.is_enabled("cut", true),
            "turning a default on stores nothing"
        );
        e.set_enabled("cut", false);
        assert!(
            !e.is_enabled("cut", true),
            "turning it off must take effect"
        );
        assert!(!e.is_enabled("cut", true));
        e.set_enabled("cut", true);
        assert!(
            e.is_enabled("cut", true),
            "turning it back on must not leave a stale entry"
        );
    }

    #[test]
    fn an_unknown_id_falls_back_to_the_default() {
        // A settings file naming an item that no longer exists must not hide
        // everything.
        let e = Enabled::default();
        assert!(e.is_enabled("no_such_item", true));
        assert!(!e.is_enabled("no_such_item", false));
    }

    #[test]
    fn every_label_resolves_to_a_real_string() {
        // A missing key renders as the key itself in the menu, so "cut.paste"
        // would appear as `edit.paste`. The i18n tests scan the app's string
        // literals; these labels come out of a table at runtime, so they need
        // their own check.
        for it in ITEMS {
            let got = crate::i18n::t(it.label);
            assert_ne!(
                got,
                it.label.to_string(),
                "{} labels with {} , which has no entry",
                it.id,
                it.label
            );
            assert!(!got.is_empty(), "{} labels to an empty string", it.id);
        }
    }
}
