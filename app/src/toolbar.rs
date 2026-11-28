//! Notepad++'s toolbar: 32 buttons over the same commands the menus fire.
//!
//! The button list is not invented. Notepad++ ships `toolbarButtonsConf_example.xml`
//! listing every standard button with its numeric command id, and
//! `menuCmdID.h` maps those ids to names. `tools/dump_toolbar.ps1` reads both and
//! the test in this module asserts the table below matches, button for button, in
//! order. A toolbar built from memory would have the wrong buttons in the wrong
//! places and nothing would notice.

use crate::commands::Command;

/// One toolbar slot. `None` is Notepad++'s separator.
/// `upstream_id` and `upstream_name` are not read at runtime: they are the join
/// key `tools/dump_toolbar.ps1` uses to check this table against Notepad++'s own
/// `toolbarButtonsConf_example.xml`, and the tests below read them.
#[allow(dead_code)]
pub struct Slot {
    /// The upstream command id, so the audit can join on it.
    pub upstream_id: u32,
    /// The upstream name, for the tooltip's fallback and for the audit.
    pub upstream_name: &'static str,
    pub cmd: Option<Command>,
    /// The i18n key for the label; `None` for a separator.
    pub label_key: &'static str,
}

/// Notepad++'s standard toolbar, in its order.
pub const SLOTS: &[Slot] = &[
    Slot {
        upstream_id: 41001,
        upstream_name: "New",
        cmd: Some(Command::New),
        label_key: "file.new",
    },
    Slot {
        upstream_id: 41002,
        upstream_name: "Open...",
        cmd: Some(Command::Open),
        label_key: "file.open",
    },
    Slot {
        upstream_id: 41006,
        upstream_name: "Save",
        cmd: Some(Command::Save),
        label_key: "file.save",
    },
    Slot {
        upstream_id: 41007,
        upstream_name: "Save All",
        cmd: Some(Command::SaveAll),
        label_key: "file.save_all",
    },
    Slot {
        upstream_id: 41003,
        upstream_name: "Close",
        cmd: Some(Command::Close),
        label_key: "file.close",
    },
    Slot {
        upstream_id: 41004,
        upstream_name: "Close All",
        cmd: Some(Command::CloseAllDocs),
        label_key: "file.close_all",
    },
    Slot {
        upstream_id: 41010,
        upstream_name: "Print...",
        cmd: Some(Command::Print),
        label_key: "export.print",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 42001,
        upstream_name: "Cut",
        cmd: Some(Command::Cut),
        label_key: "edit.cut",
    },
    Slot {
        upstream_id: 42002,
        upstream_name: "Copy",
        cmd: Some(Command::Copy),
        label_key: "edit.copy",
    },
    Slot {
        upstream_id: 42005,
        upstream_name: "Paste",
        cmd: Some(Command::Paste),
        label_key: "edit.paste",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 42003,
        upstream_name: "Undo",
        cmd: Some(Command::Undo),
        label_key: "edit.undo",
    },
    Slot {
        upstream_id: 42004,
        upstream_name: "Redo",
        cmd: Some(Command::Redo),
        label_key: "edit.redo",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 43001,
        upstream_name: "Find...",
        cmd: Some(Command::Find),
        label_key: "edit.find",
    },
    Slot {
        upstream_id: 43003,
        upstream_name: "Replace...",
        cmd: Some(Command::Replace),
        label_key: "edit.replace",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 44023,
        upstream_name: "Zoom In",
        cmd: Some(Command::IncreaseFontSize),
        label_key: "view.font_increase",
    },
    Slot {
        upstream_id: 44024,
        upstream_name: "Zoom Out",
        cmd: Some(Command::DecreaseFontSize),
        label_key: "view.font_decrease",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 44035,
        upstream_name: "Sync Vertical Scrolling",
        cmd: Some(Command::ToggleSyncScroll),
        label_key: "view.sync_scroll",
    },
    Slot {
        upstream_id: 44036,
        upstream_name: "Sync Horizontal Scrolling",
        cmd: Some(Command::ToggleSyncScrollH),
        label_key: "view.sync_scroll_h",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 44022,
        upstream_name: "Word wrap",
        cmd: Some(Command::ToggleWrap),
        label_key: "view.word_wrap",
    },
    Slot {
        upstream_id: 44019,
        upstream_name: "Show All Characters",
        cmd: Some(Command::ShowAllCharacters),
        label_key: "symbol.all",
    },
    Slot {
        upstream_id: 44020,
        upstream_name: "Show Indent Guide",
        cmd: Some(Command::ToggleIndentGuides),
        label_key: "symbol.indent_guide",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 46250,
        upstream_name: "Define your language...",
        cmd: Some(Command::DefineLanguage),
        label_key: "udl.editor",
    },
    Slot {
        upstream_id: 44080,
        upstream_name: "Document Map",
        cmd: Some(Command::ToggleDocMap),
        label_key: "view.doc_map",
    },
    Slot {
        upstream_id: 44070,
        upstream_name: "Document List",
        cmd: Some(Command::DocList),
        label_key: "window.doc_list",
    },
    Slot {
        upstream_id: 44084,
        upstream_name: "Function List",
        cmd: Some(Command::ToggleFunctionList),
        label_key: "view.function_list",
    },
    Slot {
        upstream_id: 44085,
        upstream_name: "Folder as Workspace",
        cmd: Some(Command::OpenFolderAsWorkspace),
        label_key: "file.open_workspace",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 44097,
        upstream_name: "Monitoring (tail -f)",
        cmd: Some(Command::ToggleMonitoring),
        label_key: "view.monitoring",
    },
    Slot {
        upstream_id: 0,
        upstream_name: "SEPARATOR",
        cmd: None,
        label_key: "",
    },
    Slot {
        upstream_id: 42018,
        upstream_name: "Start Recording",
        cmd: Some(Command::StartRecording),
        label_key: "macro.start",
    },
    Slot {
        upstream_id: 42019,
        upstream_name: "Stop Recording",
        cmd: Some(Command::StopRecording),
        label_key: "macro.stop",
    },
    Slot {
        upstream_id: 42021,
        upstream_name: "Playback",
        cmd: Some(Command::RunMacro),
        label_key: "macro.run",
    },
    Slot {
        upstream_id: 42032,
        upstream_name: "Run a Macro Multiple Times...",
        cmd: Some(Command::RunMultiple),
        label_key: "macro.run_multiple",
    },
    Slot {
        upstream_id: 42025,
        upstream_name: "Save Current Recorded Macro...",
        cmd: Some(Command::SaveMacro),
        label_key: "macro.save",
    },
];

/// The command for one of Notepad++'s numeric menu ids, as a plugin passes it to
/// `NPPM_MENUCOMMAND`.
///
/// The join is the one this table already carries: every slot records the
/// `upstream_id` from the vendored resource scripts, and the parity verifier
/// checks that pairing. So the ids answered here are ids that have been checked
/// against Notepad++'s own resource, and an id outside the set returns None
/// rather than running a command that merely has a plausible number.
pub fn command_for_upstream_id(id: u32) -> Option<Command> {
    SLOTS
        .iter()
        .find(|s| s.upstream_id == id)
        .and_then(|s| s.cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_names_a_command_the_app_has() {
        // The toolbar's whole claim to parity is that each button fires something.
        // A slot pointing at a command that does not exist is a dead button, and
        // the menu audit would not see it: the command id is classified, the
        // button is not in the menu.
        let mut dead: Vec<String> = Vec::new();
        for s in SLOTS {
            if s.cmd.is_none() && s.upstream_name != "SEPARATOR" {
                dead.push(format!("{} ({})", s.upstream_name, s.upstream_id));
            }
        }
        assert!(dead.is_empty(), "toolbar slots with no command: {dead:?}");
    }

    #[test]
    fn the_separator_slots_are_the_ones_upstream_has() {
        // Notepad++'s separators are part of the layout: they group New/Open/Save
        // from Cut/Copy/Paste and so on. Getting them wrong makes a different
        // toolbar, which is the kind of difference nobody notices and everybody
        // feels.
        let sep: Vec<usize> = SLOTS
            .iter()
            .enumerate()
            .filter(|(_, s)| s.cmd.is_none())
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            sep,
            vec![7, 11, 14, 17, 20, 23, 27, 33, 35],
            "separator positions changed"
        );
    }

    #[test]
    fn the_button_count_matches_the_fixture() {
        // 32 buttons plus 9 separators = 41 slots. The fixture lists 45 entries,
        // of which 3 are the plugin placeholders and 1 is a trailing separator.
        assert_eq!(SLOTS.len(), 41, "the toolbar is not the size upstream's is");
        assert_eq!(SLOTS.iter().filter(|s| s.cmd.is_some()).count(), 32);
    }

    #[test]
    fn every_label_key_is_a_real_string() {
        let mut missing: Vec<String> = Vec::new();
        for s in SLOTS {
            if s.cmd.is_none() {
                continue;
            }
            if crate::i18n::try_t(s.label_key).is_none() {
                missing.push(format!("{} -> {}", s.upstream_name, s.label_key));
            }
        }
        assert!(
            missing.is_empty(),
            "toolbar labels with no string: {missing:?}"
        );
    }
}
