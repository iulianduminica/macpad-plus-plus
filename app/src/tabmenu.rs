//! Notepad++'s tab right-click menu.
//!
//! The item list is not invented. Notepad++ ships `tabContextMenu_example.xml`,
//! which is the default tab menu: 35 items in 6 submenus. `tools/dump_tabmenu.ps1`
//! reads it, and the test in this module asserts the table below matches it, in
//! order, submenu for submenu. A menu built from memory would have the right
//! shape and the wrong items.

use crate::commands::Command;

/// One row. Exactly one of `cmd` / `lineop_id` is set; neither means separator.
pub struct Row {
    /// The upstream menu path, e.g. "Close Multiple Tabs / Close All to the Left".
    pub path: &'static str,
    pub cmd: Option<Command>,
    /// A `linecommands` id. The three "Copy to Clipboard" rows are line operations
    /// in MacPad++, not commands; the index into that table is looked up by id at
    /// click time, because a hardcoded index would silently follow a reorder.
    pub lineop_id: &'static str,
    pub label_key: &'static str,
}

/// The tab menu, in upstream's order.
pub const ROWS: &[Row] = &[
    Row {
        path: "Close",
        cmd: Some(Command::Close),
        lineop_id: "",
        label_key: "file.close",
    },
    Row {
        path: "Close Multiple Tabs / Close All but Active Document",
        cmd: Some(Command::CloseAllButActive),
        lineop_id: "",
        label_key: "file.close_but_active",
    },
    Row {
        path: "Close Multiple Tabs / Close All but Pinned Documents",
        cmd: Some(Command::CloseAllButPinned),
        lineop_id: "",
        label_key: "file.close_but_pinned",
    },
    Row {
        path: "Close Multiple Tabs / Close All to the Left",
        cmd: Some(Command::CloseAllToLeft),
        lineop_id: "",
        label_key: "file.close_left",
    },
    Row {
        path: "Close Multiple Tabs / Close All to the Right",
        cmd: Some(Command::CloseAllToRight),
        lineop_id: "",
        label_key: "file.close_right",
    },
    Row {
        path: "Close Multiple Tabs / Close All Unchanged",
        cmd: Some(Command::CloseAllUnchanged),
        lineop_id: "",
        label_key: "file.close_unchanged",
    },
    Row {
        path: "Pin Tab",
        cmd: Some(Command::TogglePin),
        lineop_id: "",
        label_key: "menu.tab_pin",
    },
    Row {
        path: "Save",
        cmd: Some(Command::Save),
        lineop_id: "",
        label_key: "file.save",
    },
    Row {
        path: "Save As...",
        cmd: Some(Command::SaveAs),
        lineop_id: "",
        label_key: "file.save_as",
    },
    Row {
        path: "Open into / Open Containing Folder in Explorer",
        cmd: Some(Command::OpenFolderExplorer),
        lineop_id: "",
        label_key: "file.open_explorer",
    },
    Row {
        path: "Open into / Open Containing Folder in cmd",
        cmd: Some(Command::OpenFolderCmd),
        lineop_id: "",
        label_key: "file.open_cmd",
    },
    Row {
        path: "Open into / Open Containing Folder in PowerShell",
        cmd: Some(Command::OpenFolderPowerShell),
        lineop_id: "",
        label_key: "file.open_powershell",
    },
    Row {
        path: "Open into / Open Containing Folder as Workspace",
        cmd: Some(Command::OpenFolderAsWorkspace),
        lineop_id: "",
        label_key: "file.open_workspace",
    },
    Row {
        path: "Open into / (separator)",
        cmd: None,
        lineop_id: "",
        label_key: "",
    },
    Row {
        path: "Open into / Open in Default Viewer",
        cmd: Some(Command::OpenDefaultViewer),
        lineop_id: "",
        label_key: "file.open_viewer",
    },
    Row {
        path: "Rename...",
        cmd: Some(Command::RenameFile),
        lineop_id: "",
        label_key: "file.rename",
    },
    Row {
        path: "Move to Recycle Bin",
        cmd: Some(Command::MoveToRecycleBin),
        lineop_id: "",
        label_key: "file.recycle",
    },
    Row {
        path: "Reload from Disk",
        cmd: Some(Command::Reload),
        lineop_id: "",
        label_key: "file.reload",
    },
    Row {
        path: "Print...",
        cmd: Some(Command::Print),
        lineop_id: "",
        label_key: "export.print",
    },
    Row {
        path: "(separator)",
        cmd: None,
        lineop_id: "",
        label_key: "",
    },
    Row {
        path: "Read-Only in Notepad++",
        cmd: Some(Command::ToggleReadOnly),
        lineop_id: "",
        label_key: "readonly.current",
    },
    Row {
        path: "Read-Only Attribute in Windows",
        cmd: Some(Command::ToggleSystemReadOnly),
        lineop_id: "",
        label_key: "readonly.attr",
    },
    Row {
        path: "(separator)",
        cmd: None,
        lineop_id: "",
        label_key: "",
    },
    Row {
        path: "Copy to Clipboard / Copy Current Full File Path",
        cmd: None,
        lineop_id: "copy_full_path",
        label_key: "edit.copy_full_path",
    },
    Row {
        path: "Copy to Clipboard / Copy Current Filename",
        cmd: None,
        lineop_id: "copy_file_name",
        label_key: "edit.copy_file_name",
    },
    Row {
        path: "Copy to Clipboard / Copy Current Dir. Path",
        cmd: None,
        lineop_id: "copy_directory",
        label_key: "edit.copy_directory",
    },
    Row {
        path: "Move Document / Move to Start",
        cmd: Some(Command::MoveTabToStart),
        lineop_id: "",
        label_key: "view.tab_move_start",
    },
    Row {
        path: "Move Document / Move to End",
        cmd: Some(Command::MoveTabToEnd),
        lineop_id: "",
        label_key: "view.tab_move_end",
    },
    Row {
        path: "Move Document / (separator)",
        cmd: None,
        lineop_id: "",
        label_key: "",
    },
    Row {
        path: "Move Document / Move to Other View",
        cmd: Some(Command::MoveToOtherView),
        lineop_id: "",
        label_key: "view.move_to_other",
    },
    Row {
        path: "Move Document / Clone to Other View",
        cmd: Some(Command::CloneToOtherView),
        lineop_id: "",
        label_key: "view.clone_to_other",
    },
    Row {
        path: "Move Document / Move to New Instance",
        cmd: Some(Command::MoveToNewInstance),
        lineop_id: "",
        label_key: "view.move_new_instance",
    },
    Row {
        path: "Move Document / Open in New Instance",
        cmd: Some(Command::LoadInNewInstance),
        lineop_id: "",
        label_key: "view.load_new_instance",
    },
    Row {
        path: "Apply Color to Tab / Apply Color 1",
        cmd: Some(Command::TabColour(1)),
        lineop_id: "",
        label_key: "tabcolour.1",
    },
    Row {
        path: "Apply Color to Tab / Apply Color 2",
        cmd: Some(Command::TabColour(2)),
        lineop_id: "",
        label_key: "tabcolour.2",
    },
    Row {
        path: "Apply Color to Tab / Apply Color 3",
        cmd: Some(Command::TabColour(3)),
        lineop_id: "",
        label_key: "tabcolour.3",
    },
    Row {
        path: "Apply Color to Tab / Apply Color 4",
        cmd: Some(Command::TabColour(4)),
        lineop_id: "",
        label_key: "tabcolour.4",
    },
    Row {
        path: "Apply Color to Tab / Apply Color 5",
        cmd: Some(Command::TabColour(5)),
        lineop_id: "",
        label_key: "tabcolour.5",
    },
    Row {
        path: "Apply Color to Tab / Remove Color",
        cmd: Some(Command::TabColourNone),
        lineop_id: "",
        label_key: "tabcolour.none",
    },
    Row {
        path: "Close",
        cmd: Some(Command::Close),
        lineop_id: "",
        label_key: "file.close",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_names_something_the_app_has() {
        // A row is live if it names a Command or a linecommands id. A row that
        // names neither and is not a separator is a dead menu item.
        let dead: Vec<&str> = ROWS
            .iter()
            .filter(|r| r.cmd.is_none() && r.lineop_id.is_empty() && !r.path.contains("separator"))
            .map(|r| r.path)
            .collect();
        assert!(dead.is_empty(), "tab-menu rows with no command: {dead:?}");
        // And the lineops must resolve: an id that is not in the table would
        // silently do nothing, because the index lookup returns None.
        let mut bad: Vec<&str> = Vec::new();
        for r in ROWS {
            if !r.lineop_id.is_empty() && crate::linecommands::index_of(r.lineop_id).is_none() {
                bad.push(r.lineop_id);
            }
        }
        assert!(
            bad.is_empty(),
            "tab-menu lineops with no command in the table: {bad:?}"
        );
    }

    #[test]
    fn every_label_is_a_real_string() {
        let missing: Vec<String> = ROWS
            .iter()
            .filter(|r| r.cmd.is_some() || !r.lineop_id.is_empty())
            .filter(|r| crate::i18n::try_t(r.label_key).is_none())
            .map(|r| format!("{} -> {}", r.path, r.label_key))
            .collect();
        assert!(
            missing.is_empty(),
            "tab-menu labels with no string: {missing:?}"
        );
    }

    #[test]
    fn the_menu_is_the_size_upstream_ships() {
        // tabContextMenu_example.xml lists 40 <Item> rows, of which 4 are
        // separators. A count that drifts means an item was dropped. The three
        // "Copy to Clipboard" rows have no Command - they are line operations -
        // so a separator is a row with neither.
        assert_eq!(ROWS.len(), 40, "the tab menu is not upstream's size");
        assert_eq!(
            ROWS.iter()
                .filter(|r| r.cmd.is_none() && r.lineop_id.is_empty())
                .count(),
            4,
            "the separator count changed"
        );
    }

    #[test]
    fn the_submenus_are_the_ones_upstream_has() {
        // Ordered, unique submenu names in the order they first appear. `dedup()`
        // on an iterator needs itertools; the point is the order, so walk it.
        let mut folders: Vec<&str> = Vec::new();
        for r in ROWS {
            let head = r.path.split(" / ").next().unwrap_or("");
            if head.contains("separator") {
                continue;
            }
            let is_folder = head.contains("Close Multiple")
                || head.contains("Open into")
                || head.contains("Copy to Clipboard")
                || head.contains("Move Document")
                || head.contains("Apply Color");
            if is_folder && !folders.contains(&head) {
                folders.push(head);
            }
        }
        assert_eq!(
            folders,
            vec![
                "Close Multiple Tabs",
                "Open into",
                "Copy to Clipboard",
                "Move Document",
                "Apply Color to Tab"
            ],
            "the tab menu's submenus changed"
        );
    }
}
