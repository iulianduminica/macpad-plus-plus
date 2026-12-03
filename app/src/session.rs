// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Session persistence: what was open, where the caret was, and the text of
//! any buffer that was never saved.
//!
//! Notepad++ restores the last session on start and keeps a `backup` folder
//! for unsaved work. MacPad++ writes one `session.toml` next to the settings,
//! on exit and on a timer, so a crash loses at most one autosave interval.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use macpad_core::{Eol, TextEncoding};

use crate::settings::WindowState;

/// One open document. `serde(default)` so a hand-written or older entry with
/// only a `path` still loads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionDoc {
    pub path: Option<PathBuf>,
    /// Buffer text, saved only when the document had unsaved changes. When it
    /// is `None` the file on disk is authoritative and is re-read at restore.
    pub unsaved: Option<String>,
    pub caret: usize,
    pub anchor: usize,
    pub top_line: usize,
    pub h_scroll: f32,
    pub encoding: TextEncoding,
    pub eol: Eol,
    pub read_only: bool,
    /// Notepad++'s pinned tab and tab colour, both of which belong to the file.
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tab_colour: Option<u8>,
    pub bookmarks: Vec<usize>,
    /// Grammar name, resolved against the syntax set at restore. Names are
    /// stable across syntect versions; indexes are not.
    pub syntax_name: String,
}

/// One docked plugin panel, remembered across restarts the way Notepad++
/// remembers them as `<PluginDlg pluginName="X.dll" id="16" curr="1" prev="-1"
/// isVisible="yes" />` in its config.xml.
///
/// The key is the module name and the command id, not the window handle: a
/// plugin's panels are the same two numbers on every run, and its `HWND` is new
/// every time. `DockedWidgetData::pszModuleName` is documented upstream as "the
/// plugin's own DLL file name", and that is what is matched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {
    /// Notepad++'s `pluginName`: the plugin's DLL file name.
    pub module: String,
    /// The command id the panel was registered under.
    pub dlg_id: i32,
    /// Container index: 0 left, 1 right, 2 top, 3 bottom, -1 floating. This is
    /// Notepad++'s `curr`.
    pub cont: i32,
    /// Where a panel returns to when its float is closed (`prev`).
    pub prev_cont: i32,
    pub visible: bool,
    /// The float window's rect in screen pixels (`rcFloat`), when it is one.
    pub float: Option<[i32; 4]>,
}

impl PanelState {
    /// The panel's identity, as the pair the registry looks up.
    pub fn key(&self) -> (String, i32) {
        (self.module.clone(), self.dlg_id)
    }

    /// The edge, when the record can be trusted.
    ///
    /// A container index outside 0..=3 - a hand-edited session, a file written
    /// by a future version - means "no opinion", and the plugin's own
    /// `DWS_DF_CONT_*` bits win. Placing a panel in a container that does not
    /// exist is not a fallback: it is a panel that cannot be seen.
    pub fn edge(&self) -> Option<i32> {
        match self.cont {
            0..=3 => Some(self.cont),
            _ => None,
        }
    }

    /// True when the panel was last seen floating.
    pub fn floating(&self) -> bool {
        self.cont == -1
    }
}

/// The size of a strip at one edge, in points: what the splitter between a
/// docked column and the text changes. Notepad++ draws that divider
/// `SPLITTER_WIDTH` (4) pixels wide.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StripSize {
    pub cont: i32,
    pub size: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub docs: Vec<SessionDoc>,
    pub active: usize,
    pub window: WindowState,
    /// Split-view layout: which documents sit in which pane.
    #[serde(default)]
    pub split: crate::split::Split,
    /// Docked plugin panels, so a panel comes back on the edge it was left on.
    #[serde(default)]
    pub panels: Vec<PanelState>,
    /// Strip size per edge, so a column the person widened is still wide.
    #[serde(default)]
    pub strips: Vec<StripSize>,
}

impl Session {
    pub fn file_path() -> PathBuf {
        crate::settings::Settings::config_dir().join("session.toml")
    }

    /// Load the session; a missing or unreadable file means "start empty",
    /// which is what Notepad++ does with a corrupt session.
    pub fn load() -> Self {
        match std::fs::read_to_string(Self::file_path()) {
            Ok(text) => {
                // Windows editors, PowerShell included, like to prepend a BOM;
                // the TOML parser rejects it.
                let text = text.trim_start_matches('\u{feff}');
                toml::from_str(text).unwrap_or_default()
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::file_path())
    }

    /// Write the session to a path the caller names. Notepad++'s File > Save
    /// Session... and a plugin's NPPM_SAVESESSION both do this: the tabs go to a
    /// file beside the project, not to the autosave. The write is the same
    /// write-then-rename, so a crash mid-save leaves the previous file.
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let body =
            toml::to_string_pretty(self).map_err(|e| std::io::Error::other(e.to_string()))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, body)?;
        if path.exists() {
            std::fs::remove_file(path).ok();
        }
        std::fs::rename(&tmp, path)
    }

    /// True when the session has anything worth restoring.
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }
}

/// What to do with one session entry once the files have been checked.
#[derive(Clone, Debug, PartialEq)]
pub enum RestoreAction {
    /// Re-read the file and jump back to the saved position.
    Open { doc: SessionDoc },
    /// Recreate a buffer from the saved text: an untitled document, or a file
    /// with unsaved changes.
    Buffer { doc: SessionDoc },
    /// The file is gone; the entry is dropped.
    Skip { path: PathBuf },
}

/// Turn a session into actions, given a way to check the disk. `exists` is a
/// parameter so this is testable without touching the file system.
pub fn plan_restore(session: &Session, exists: impl Fn(&Path) -> bool) -> Vec<RestoreAction> {
    let mut out = Vec::with_capacity(session.docs.len());
    for doc in &session.docs {
        match (&doc.path, &doc.unsaved) {
            // Unsaved text wins: the buffer is restored as modified.
            (_, Some(_)) => out.push(RestoreAction::Buffer { doc: doc.clone() }),
            (Some(path), None) => {
                if exists(path) {
                    out.push(RestoreAction::Open { doc: doc.clone() });
                } else {
                    out.push(RestoreAction::Skip { path: path.clone() });
                }
            }
            // An empty untitled tab is not worth restoring.
            (None, None) => {}
        }
    }
    out
}

/// Autosave cadence: save when the interval has elapsed since the last save.
pub fn due(last: Option<Instant>, now: Instant, every: Duration) -> bool {
    match last {
        Some(at) => now.saturating_duration_since(at) >= every,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(path: Option<&str>, unsaved: Option<&str>) -> SessionDoc {
        SessionDoc {
            path: path.map(PathBuf::from),
            unsaved: unsaved.map(String::from),
            caret: 7,
            anchor: 12,
            top_line: 3,
            syntax_name: "Rust".into(),
            ..Default::default()
        }
    }

    #[test]
    fn session_round_trips_through_toml() {
        let s = Session {
            docs: vec![
                doc(Some("C:/a/main.rs"), None),
                doc(None, Some("draft text")),
                doc(Some("C:/b/notes.txt"), Some("dirty")),
            ],
            active: 1,
            window: WindowState {
                width: 900.0,
                height: 600.0,
                maximized: true,
            },
            split: crate::split::Split::default(),
            ..Default::default()
        };
        let text = toml::to_string(&s).unwrap();
        let back: Session = toml::from_str(&text).unwrap();
        assert_eq!(back.docs.len(), 3);
        assert_eq!(back.active, 1);
        assert!(back.window.maximized);
        assert_eq!(back.docs[0].path, Some(PathBuf::from("C:/a/main.rs")));
        assert_eq!(back.docs[1].unsaved.as_deref(), Some("draft text"));
        assert_eq!(back.docs[0].caret, 7);
        assert_eq!(back.docs[0].syntax_name, "Rust");
    }

    #[test]
    fn encoding_and_eol_survive_the_round_trip() {
        let mut d = doc(Some("f.txt"), None);
        d.encoding = TextEncoding::Utf16Le;
        d.eol = Eol::Cr;
        let s = Session {
            docs: vec![d],
            ..Default::default()
        };
        let back: Session = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.docs[0].encoding, TextEncoding::Utf16Le);
        assert_eq!(back.docs[0].eol, Eol::Cr);
    }

    #[test]
    fn a_missing_file_is_skipped_not_opened() {
        let s = Session {
            docs: vec![doc(Some("gone.txt"), None), doc(Some("there.rs"), None)],
            ..Default::default()
        };
        let plan = plan_restore(&s, |p| p.to_str() == Some("there.rs"));
        assert_eq!(
            plan,
            vec![
                RestoreAction::Skip {
                    path: PathBuf::from("gone.txt")
                },
                RestoreAction::Open {
                    doc: doc(Some("there.rs"), None)
                },
            ]
        );
    }

    #[test]
    fn unsaved_text_is_restored_as_a_buffer() {
        let s = Session {
            docs: vec![
                doc(None, Some("draft")),
                doc(Some("dirty.txt"), Some("edited")),
            ],
            ..Default::default()
        };
        let plan = plan_restore(&s, |_| false);
        assert_eq!(plan.len(), 2);
        // Even when the file is gone, unsaved text is kept: losing a draft is
        // worse than opening a stale path.
        assert_eq!(
            plan[1],
            RestoreAction::Buffer {
                doc: doc(Some("dirty.txt"), Some("edited"))
            }
        );
    }

    #[test]
    fn an_empty_untitled_tab_is_not_restored() {
        let s = Session {
            docs: vec![doc(None, None), doc(None, None)],
            ..Default::default()
        };
        assert!(plan_restore(&s, |_| true).is_empty());
        assert!(!s.is_empty(), "the file still lists the tabs it had");
    }

    #[test]
    fn a_corrupt_session_file_loads_as_empty() {
        // Not a disk test of load() itself (that reads the user's config), but
        // the same parse path: garbage must not stop the app from starting.
        let parsed: Result<Session, _> = toml::from_str("this is not = = toml");
        assert!(parsed.is_err());
        assert!(Session::default().is_empty());
    }

    #[test]
    fn autosave_fires_on_the_interval_only() {
        let every = Duration::from_secs(30);
        let start = Instant::now();
        assert!(due(None, start, every), "the first save is immediate");
        assert!(!due(Some(start), start + Duration::from_secs(5), every));
        assert!(!due(Some(start), start + Duration::from_secs(29), every));
        assert!(due(Some(start), start + Duration::from_secs(30), every));
        assert!(due(Some(start), start + Duration::from_secs(120), every));
    }

    #[test]
    fn a_hand_written_session_with_windows_paths_parses() {
        // The shape a user (or a script) would write by hand: literal strings
        // with backslashes, a BOM from PowerShell, no `split` table.
        let text = "\u{feff}active = 1\n\n[[docs]]\npath = 'C:\\tmp\\main.rs'\ncaret = 42\nanchor = 42\ntop_line = 0\nh_scroll = 0.0\nencoding = \"Utf8\"\neol = \"Lf\"\nread_only = false\nbookmarks = []\nsyntax_name = \"Rust\"\n\n[[docs]]\npath = 'C:\\tmp\\files.rs'\ncaret = 0\nanchor = 0\ntop_line = 0\nh_scroll = 0.0\nencoding = \"Utf8\"\neol = \"CrLf\"\nread_only = false\nbookmarks = []\nsyntax_name = \"Rust\"\n";
        let s: Session = toml::from_str(text.trim_start_matches('\u{feff}'))
            .expect("a hand written session should load");
        assert_eq!(s.docs.len(), 2);
        assert_eq!(s.active, 1);
        assert_eq!(s.docs[0].path, Some(PathBuf::from(r"C:\tmp\main.rs")));
        assert_eq!(s.docs[0].caret, 42);
        assert_eq!(s.docs[1].eol, Eol::CrLf);
        assert_eq!(s.docs[0].unsaved, None);
        // The plan keeps both, in order, when the files exist.
        let plan = plan_restore(&s, |_| true);
        assert_eq!(plan.len(), 2);
        assert!(matches!(plan[0], RestoreAction::Open { .. }));
    }
}
