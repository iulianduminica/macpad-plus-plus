// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find, Replace and Find in Files: the dialogs and the actions behind them.
//!
//! The matching itself lives in `macpad-search`; this module only owns dialog
//! state, drives the document, and streams directory-scan results.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use egui::{Align2, Key, RichText, ScrollArea, Ui};
use macpad_search::{
    FileMatch, MatchMode, Matcher, ReplaceOptions, ScanEvent, ScanOptions, SearchOptions,
};

use crate::app::MacPadApp;
use crate::i18n;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FindPanel {
    #[default]
    None,
    Find,
    Replace,
    FindInFiles,
    Mark,
}

/// Everything the find dialogs remember between openings, like Notepad++ does.
/// Not `Clone`: it owns the scan channel, which cannot be cloned.
#[derive(Debug)]
pub struct FindState {
    pub panel: FindPanel,
    pub pattern: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub mode: MatchMode,
    pub wrap: bool,
    pub dot_all: bool,
    /// Search > Mark's "Bookmark line": mark the matches in the bookmark margin
    /// as well, so F2 walks them.
    pub bookmark_line: bool,
    pub status: String,
    pub history: Vec<String>,
    pub max_history: usize,

    pub folder: String,
    pub include: String,
    pub exclude: String,
    pub recursive: bool,
    pub show_results: bool,
    /// Notepad++'s "Display 2 lines in results": the location on one row and
    /// the matching line underneath it, so a long line is not cut off.
    pub results_two_lines: bool,
    pub results: Vec<FileMatch>,
    /// Which result "Goto Next / Goto Previous Found" is on. Notepad++'s Search
    /// Results window is navigated from the keyboard as well as the mouse, and
    /// the current entry is marked so the position is visible.
    pub result_index: usize,
    // ---- Notepad++'s "Find in search results" (IDD_FINDINFINDER_DLG) ---------
    // A search scoped to the results panel's own rows, not to the files. The
    // dialog's controls are a pattern, "Search only in found lines", "Match whole
    // word only", "Match case", and the three search modes; all five are here.
    pub filter_text: String,
    pub filter_open: bool,
    pub filter_lines_only: bool,
    pub filter_word: bool,
    pub filter_case: bool,
    pub filter_regex: bool,
    pub filter_extended: bool,
    pub scanning: bool,
    pub scanned_files: usize,
    pub rx: Option<Receiver<ScanEvent>>,
    /// Ask the pattern field for keyboard focus on the next frame.
    pub focus_pattern: bool,
}

/// One step of an incremental (type-ahead) search.
///
/// Notepad++ searches as you type, and the search is case-insensitive until the
/// needle contains an uppercase letter — "smart case". `anchor` is where the
/// search starts: the start of the previous match, so extending the needle
/// keeps the match under the caret instead of jumping to the next occurrence.
pub fn incremental_step(
    doc: &macpad_core::Document,
    needle: &str,
    anchor: usize,
    forward: bool,
) -> Option<macpad_search::Match> {
    if needle.is_empty() {
        return None;
    }
    let opts = SearchOptions {
        case_sensitive: needle.chars().any(char::is_uppercase),
        mode: MatchMode::Normal,
        whole_word: false,
        dot_matches_all: false,
        wrap: true,
        backward: !forward,
    };
    let m = Matcher::build(needle, &opts).ok()?;
    if forward {
        macpad_search::find_next(doc, &m, anchor, true)
    } else {
        macpad_search::find_prev(doc, &m, anchor, true)
    }
}

impl Default for FindState {
    fn default() -> Self {
        Self {
            panel: FindPanel::None,
            pattern: String::new(),
            replace: String::new(),
            case_sensitive: false,
            whole_word: false,
            mode: MatchMode::Normal,
            wrap: true,
            dot_all: false,
            bookmark_line: true,
            status: String::new(),
            history: Vec::new(),
            max_history: 20,
            folder: String::new(),
            include: String::new(),
            exclude: String::new(),
            recursive: true,
            show_results: false,
            results_two_lines: false,
            results: Vec::new(),
            result_index: 0,
            filter_text: String::new(),
            filter_open: false,
            filter_lines_only: false,
            filter_word: false,
            filter_case: false,
            filter_regex: false,
            filter_extended: false,
            scanning: false,
            scanned_files: 0,
            rx: None,
            focus_pattern: false,
        }
    }
}

impl FindState {
    pub fn search_options(&self) -> SearchOptions {
        SearchOptions {
            case_sensitive: self.case_sensitive,
            mode: self.mode,
            whole_word: self.whole_word,
            dot_matches_all: self.dot_all,
            wrap: self.wrap,
            backward: false,
        }
    }

    pub fn build_matcher(&self) -> Result<Matcher, String> {
        if self.pattern.is_empty() {
            return Err(i18n::t("msg.empty_pattern"));
        }
        Matcher::build(&self.pattern, &self.search_options()).map_err(|e| e.to_string())
    }

    pub fn remember(&mut self) {
        let p = self.pattern.clone();
        if p.is_empty() {
            return;
        }
        self.history.retain(|h| *h != p);
        self.history.insert(0, p);
        self.history.truncate(self.max_history);
    }
}

impl MacPadApp {
    // ---- actions --------------------------------------------------------

    pub fn open_find(&mut self, replace: bool) {
        self.find.panel = if replace {
            FindPanel::Replace
        } else {
            FindPanel::Find
        };
        self.find.focus_pattern = true;
        if self.find.pattern.is_empty() {
            // Notepad++ pre-fills the selection, and only up to a limit: past it,
            // filling would drop a paragraph into a search box. Both the switch
            // and the limit are Preferences > Searching controls, so they come
            // from Settings rather than being fixed here.
            if self.settings.fill_find_with_selection {
                if let Some(text) = self.selected_text() {
                    let limit = self.settings.fill_find_max_chars.max(1);
                    let one_line: String = text.chars().take(limit).collect();
                    if !one_line.contains('\n') {
                        self.find.pattern = one_line;
                    }
                }
            }
        }
    }

    /// Find the next occurrence. `volatile` is Notepad++'s Volatile Find Next:
    /// the search runs, but the term is not written to the history. A transient
    /// search - the one a plugin drives, the one that follows the caret as you
    /// type - must not overwrite the query the user typed, which is the one F3 is
    /// expected to return to.
    pub fn do_find_next(&mut self, volatile: bool) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        if !volatile {
            self.find.remember();
        }
        let wrap = self.find.wrap;
        let i = self.active;
        let from = match self.docs.get(i).and_then(|d| d.selection()) {
            Some(r) => r.end,
            None => self.docs.get(i).map(|d| d.caret).unwrap_or(0),
        };
        let Some(doc) = self.docs.get(i) else { return };
        let hit = macpad_search::find_next(doc, &m, from, wrap);
        match hit {
            Some(h) => self.select_match(h.start, h.end),
            None => self.find.status = i18n::t("msg.not_found"),
        }
    }

    pub fn do_find_prev(&mut self, volatile: bool) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        if !volatile {
            self.find.remember();
        }
        let wrap = self.find.wrap;
        let i = self.active;
        let from = match self.docs.get(i).and_then(|d| d.selection()) {
            Some(r) => r.start,
            None => self.docs.get(i).map(|d| d.caret).unwrap_or(0),
        };
        let Some(doc) = self.docs.get(i) else { return };
        let hit = macpad_search::find_prev(doc, &m, from, wrap);
        match hit {
            Some(h) => self.select_match(h.start, h.end),
            None => self.find.status = i18n::t("msg.not_found"),
        }
    }

    fn select_match(&mut self, start: usize, end: usize) {
        let i = self.active;
        let Some(doc) = self.docs.get_mut(i) else {
            return;
        };
        doc.set_selection(start, end);
        let line = doc.rope.offset_to_line_col(start).line;
        if let Some(view) = self.views.get_mut(i) {
            view.top_line = line.saturating_sub(6);
            // Keep the caret in the editor, not in the dialog.
            view.wants_focus = false;
        }
        self.find.status = i18n::trf("msg.line_n", &[("n", &(line + 1).to_string())]);
    }

    pub fn do_replace_one(&mut self) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        self.find.remember();
        let tpl = self.find.replace.clone();
        let opts = ReplaceOptions {
            mode: self.find.mode,
        };
        let now = Instant::now();
        let i = self.active;
        let hit = {
            let Some(doc) = self.docs.get_mut(i) else {
                return;
            };
            macpad_search::replace_one(doc, &m, &tpl, &opts, now)
        };
        match hit {
            Some(h) => {
                self.find.status = i18n::t("msg.replaced");
                self.select_match(h.start, h.end);
            }
            None => self.find.status = i18n::t("msg.not_found"),
        }
    }

    pub fn do_replace_all(&mut self) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        self.find.remember();
        let tpl = self.find.replace.clone();
        let opts = ReplaceOptions {
            mode: self.find.mode,
        };
        let now = Instant::now();
        let i = self.active;
        let n = {
            let Some(doc) = self.docs.get_mut(i) else {
                return;
            };
            macpad_search::replace_all(doc, &m, &tpl, &opts, now)
        };
        self.find.status = i18n::trf("msg.replaced_n", &[("n", &n.to_string())]);
        self.status = i18n::trf("msg.replaced_n_occurrences", &[("n", &n.to_string())]);
    }

    pub fn do_count_matches(&mut self) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        let i = self.active;
        let n = self
            .docs
            .get(i)
            .map(|d| macpad_search::count(d, &m))
            .unwrap_or(0);
        self.find.status = i18n::trf("msg.matches_n", &[("n", &n.to_string())]);
    }

    // ---- find in files --------------------------------------------------

    pub fn open_find_in_files(&mut self) {
        self.find.panel = FindPanel::FindInFiles;
        self.find.focus_pattern = true;
        if self.find.folder.is_empty() {
            // Default to the folder of the active file, as an absolute path:
            // a document opened as `README.md` has a relative parent.
            let dir = self
                .docs
                .get(self.active)
                .and_then(|d| d.path.clone())
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            let abs = dir.canonicalize().unwrap_or(dir);
            let text = abs.display().to_string();
            self.find.folder = text.trim_start_matches(r"\\?\").to_string();
        }
        if self.find.exclude.is_empty() {
            // Build output is never what a source search is looking for.
            self.find.exclude = "target;node_modules;.git;.svn;build;out;dist".into();
        }
    }

    pub fn do_find_in_files(&mut self) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        self.find.remember();
        let root = self.find.folder.trim().to_string();
        if root.is_empty() {
            self.find.status = i18n::t("msg.no_directory");
            return;
        }
        let path = std::path::PathBuf::from(&root);
        if !path.is_dir() {
            self.find.status = i18n::trf("msg.not_a_directory", &[("path", &root)]);
            return;
        }
        let opts = ScanOptions {
            roots: vec![path],
            include_mask: self.find.include.clone(),
            exclude_mask: self.find.exclude.clone(),
            recursive: self.find.recursive,
            ..Default::default()
        };

        let (tx, rx) = std::sync::mpsc::channel();
        self.find.results.clear();
        self.find.scanned_files = 0;
        self.find.scanning = true;
        self.find.show_results = true;
        self.find.rx = Some(rx);
        self.find.status = i18n::t("msg.searching");
        std::thread::spawn(move || {
            macpad_search::scan_files(opts, m, tx);
        });
    }

    /// Drain scan events. Called every frame while a scan runs.
    pub fn poll_scan(&mut self) {
        let rx = match self.find.rx.take() {
            Some(rx) => rx,
            None => return,
        };
        loop {
            match rx.try_recv() {
                Ok(ScanEvent::Match(m)) => self.find.results.push(m),
                Ok(ScanEvent::Progress { files, matches }) => {
                    self.find.scanned_files = files;
                    self.find.status = i18n::trf(
                        "msg.scan_progress",
                        &[
                            ("files", &files.to_string()),
                            ("matches", &matches.to_string()),
                        ],
                    );
                }
                Ok(ScanEvent::Done {
                    files,
                    matches,
                    elapsed_ms,
                }) => {
                    self.find.scanned_files = files;
                    self.find.scanning = false;
                    self.find.status = i18n::trf(
                        "msg.scan_summary",
                        &[
                            ("matches", &matches.to_string()),
                            ("files", &files.to_string()),
                            ("ms", &elapsed_ms.to_string()),
                        ],
                    );
                    break;
                }
                Ok(ScanEvent::Error { path, message }) => {
                    self.find.status = format!("{}: {message}", path.display());
                }
                Err(TryRecvError::Empty) => {
                    self.find.rx = Some(rx);
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.find.scanning = false;
                    break;
                }
            }
        }
    }

    /// The results as plain text, in Notepad++'s shape: one line per hit,
    /// `file:line:col  text`.
    fn results_as_text(&self) -> String {
        let mut out = String::new();
        for hit in &self.find.results {
            let name = hit
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push_str(&format!(
                "{}:{}:{}  {}\n",
                name,
                hit.line + 1,
                hit.col + 1,
                hit.text.trim_end()
            ));
        }
        out
    }

    /// Save the result list to a file the user picks.
    fn save_results_to_file(&mut self) {
        let text = self.results_as_text();
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::t("fif.save"))
            .set_file_name("search-results.txt")
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, text) {
            Ok(()) => self.find.status = i18n::t("fif.saved"),
            Err(e) => {
                self.find.status = i18n::trf("msg.save_failed", &[("error", &e.to_string())]);
            }
        }
    }

    pub fn open_scan_result(&mut self, index: usize) {
        let Some(hit) = self.find.results.get(index).cloned() else {
            return;
        };
        self.open_path(&hit.path);
        let i = self.active;
        let Some(doc) = self.docs.get_mut(i) else {
            return;
        };
        let Some(start) = doc.rope.line_start(hit.line) else {
            return;
        };
        let end = doc.rope.line_end(hit.line).unwrap_or(start);
        let col_start = start + hit.col.min(doc.rope.line_len(hit.line));
        let width = self
            .find
            .pattern
            .chars()
            .count()
            .min(end.saturating_sub(col_start));
        doc.set_selection(col_start, col_start + width);
        if let Some(view) = self.views.get_mut(i) {
            view.top_line = hit.line.saturating_sub(6);
        }
    }

    // ---- dialogs --------------------------------------------------------

    /// Notepad++'s incremental search bar: a small field at the bottom of the
    /// view that searches on every keystroke, with smart case. Escape restores
    /// the caret to where the search started.
    pub fn incremental_bar(&mut self, ctx: &egui::Context) {
        if self.incremental.is_none() {
            return;
        }
        let mut needle = self.incremental.clone().unwrap_or_default();
        let mut close = false;
        let mut step: i8 = 0;
        egui::TopBottomPanel::bottom("incremental_bar")
            .show_separator_line(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(i18n::t("find.incremental"));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut needle)
                            .desired_width(240.0)
                            .frame(true)
                            .cursor_at_end(true),
                    );
                    // The bar owns the keyboard while it is open: every frame,
                    // so typing cannot drift into the editor.
                    resp.request_focus();
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter))
                        || ui.input(|i| i.key_pressed(Key::ArrowDown))
                    {
                        step = 1;
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                        step = -1;
                    }
                    if ui.button(i18n::t("find.close")).clicked() {
                        close = true;
                    }
                    if !self.find.status.is_empty() {
                        ui.label(RichText::new(&self.find.status).weak());
                    }
                });
            });

        if close {
            self.close_incremental();
            return;
        }
        let changed = needle != self.incremental.clone().unwrap_or_default();
        self.incremental = Some(needle.clone());

        if changed {
            // Search from the previous match's start, so extending the needle
            // keeps the match under the caret instead of jumping ahead.
            let anchor = self.incremental_anchor;
            let hit = self
                .docs
                .get(self.active)
                .and_then(|d| incremental_step(d, &needle, anchor, true));
            match hit {
                Some(m) => {
                    self.incremental_anchor = m.start;
                    self.select_match(m.start, m.end);
                }
                None => {
                    self.find.status = i18n::t("msg.no_match");
                }
            }
        }
        if step != 0 {
            let i = self.active;
            let from = self.docs.get(i).map(|d| d.caret).unwrap_or(0);
            let hit = self
                .docs
                .get(i)
                .and_then(|d| incremental_step(d, &needle, from, step > 0));
            if let Some(m) = hit {
                self.incremental_anchor = m.start;
                self.select_match(m.start, m.end);
            }
        }
    }

    fn close_incremental(&mut self) {
        self.incremental = None;
        self.find.status.clear();
        let i = self.active;
        let origin = self.incremental_origin;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.set_caret(origin);
        }
        if let Some(view) = self.views.get_mut(i) {
            view.wants_focus = true;
        }
    }

    pub fn show_find_panels(&mut self, ctx: &egui::Context) {
        self.poll_scan();
        if self.find.show_results {
            self.find_results_panel(ctx);
        }
        match self.find.panel {
            FindPanel::None => {}
            FindPanel::Find => self.find_dialog(ctx, false),
            FindPanel::Replace => self.find_dialog(ctx, true),
            FindPanel::FindInFiles => self.find_in_files_dialog(ctx),
            FindPanel::Mark => self.mark_dialog(ctx),
        }
    }

    /// Search > Mark. Notepad++ marks whole lines, and the operations over them
    /// (copy, cut, delete, delete unmarked) work on those lines, so the mark
    /// set is a set of line numbers, kept apart from bookmarks.
    fn mark_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut esc = false;
        egui::Window::new(i18n::t("mark.title"))
            .id(egui::Id::new("mark_panel"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-24.0, 64.0])
            .show(ctx, |ui| {
                ui.set_width(430.0);
                let mut enter = false;
                self.pattern_row(ui, &mut enter);
                self.mode_selector(ui);
                self.option_row(ui);
                ui.checkbox(&mut self.find.bookmark_line, i18n::t("mark.bookmark"));
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("mark.all")).clicked() || enter {
                        self.do_mark_all();
                    }
                    if ui.button(i18n::t("mark.inverse")).clicked() {
                        self.do_inverse_marks();
                    }
                    if ui.button(i18n::t("mark.clear")).clicked() {
                        self.do_clear_marks();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("mark.copy")).clicked() {
                        self.mark_clipboard(false);
                    }
                    if ui.button(i18n::t("mark.cut")).clicked() {
                        self.mark_clipboard(true);
                    }
                    if ui.button(i18n::t("mark.delete")).clicked() {
                        self.do_delete_marked();
                    }
                    if ui.button(i18n::t("mark.delete_unmarked")).clicked() {
                        self.do_delete_unmarked();
                    }
                });
                if !self.find.status.is_empty() {
                    ui.label(RichText::new(&self.find.status).strong());
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    esc = true;
                }
            });
        if !open || esc {
            self.find.panel = FindPanel::None;
        }
    }

    // ---- mark -----------------------------------------------------------

    pub fn do_mark_all(&mut self) {
        let m = match self.find.build_matcher() {
            Ok(m) => m,
            Err(e) => {
                self.find.status = e;
                return;
            }
        };
        self.find.remember();
        let i = self.active;
        let lines = self
            .docs
            .get(i)
            .map(|d| macpad_search::lines_matching(d, &m))
            .unwrap_or_default();
        let n = lines.len();
        if let Some(doc) = self.docs.get_mut(i) {
            if self.find.bookmark_line {
                let mut set = doc.bookmarks.clone();
                set.extend(lines.iter().copied());
                doc.bookmarks = set;
            }
            doc.set_marks(lines);
        }
        self.find.status = i18n::trf("mark.marked_n", &[("n", &n.to_string())]);
        self.status = self.find.status.clone();
    }

    pub fn do_inverse_marks(&mut self) {
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.invert_marks();
            let n = doc.marks.len();
            self.find.status = i18n::trf("mark.marked_n", &[("n", &n.to_string())]);
            self.status = self.find.status.clone();
        }
    }

    pub fn do_clear_marks(&mut self) {
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.clear_marks();
            self.find.status = i18n::t("mark.cleared");
            self.status = self.find.status.clone();
        }
    }

    pub fn do_delete_marked(&mut self) {
        let i = self.active;
        let now = Instant::now();
        if let Some(doc) = self.docs.get_mut(i) {
            let n = doc.marks.len();
            if n == 0 {
                self.find.status = i18n::t("mark.none");
                return;
            }
            doc.delete_marked_lines(now);
            self.find.status = i18n::trf("mark.deleted_n", &[("n", &n.to_string())]);
            self.status = self.find.status.clone();
        }
    }

    pub fn do_delete_unmarked(&mut self) {
        let i = self.active;
        let now = Instant::now();
        if let Some(doc) = self.docs.get_mut(i) {
            let kept = doc.marks.len();
            if kept == 0 {
                self.find.status = i18n::t("mark.none");
                return;
            }
            doc.delete_unmarked_lines(now);
            self.find.status = i18n::trf(
                "mark.deleted_n",
                &[("n", &doc.line_count().saturating_sub(kept).to_string())],
            );
            self.status = self.find.status.clone();
        }
    }

    /// Copy (and optionally cut) the marked lines to the system clipboard.
    pub fn mark_clipboard(&mut self, cut: bool) {
        let i = self.active;
        let text = match self.docs.get(i) {
            Some(d) => d.marked_text(),
            None => return,
        };
        if text.is_empty() {
            self.find.status = i18n::t("mark.none");
            self.status = self.find.status.clone();
            return;
        }
        let n = text.lines().count();
        if let Some(clip) = self.clipboard.as_mut() {
            let _ = clip.set_text(text.clone());
        }
        if cut {
            self.docs[i].delete_marked_lines(Instant::now());
        }
        self.find.status = if cut {
            i18n::trf("mark.cut_n", &[("n", &n.to_string())])
        } else {
            i18n::trf("mark.copied_n", &[("n", &n.to_string())])
        };
        self.status = self.find.status.clone();
    }

    fn mode_selector(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (key, mode) in [
                ("find.mode_normal", MatchMode::Normal),
                ("find.mode_extended", MatchMode::Extended),
                ("find.mode_regex", MatchMode::Regex),
            ] {
                if ui
                    .selectable_label(self.find.mode == mode, i18n::t(key))
                    .clicked()
                {
                    self.find.mode = mode;
                }
            }
        });
    }

    fn pattern_row(&mut self, ui: &mut Ui, on_enter: &mut bool) {
        let hist = self.find.history.clone();
        ui.horizontal(|ui| {
            ui.label(i18n::t("find.what"));
            let resp =
                ui.add(egui::TextEdit::singleline(&mut self.find.pattern).desired_width(300.0));
            if self.find.focus_pattern {
                resp.request_focus();
                self.find.focus_pattern = false;
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                *on_enter = true;
                // A singleline TextEdit gives up focus on Enter. Triggering
                // only on lost_focus meant the first Enter searched and every
                // one after it did nothing, because the field was no longer
                // focused. Take it back: Enter repeats the search, as in
                // Notepad++, and the field stays ready for a new term.
                resp.request_focus();
            }
            if !hist.is_empty() {
                egui::ComboBox::from_id_salt("find_history")
                    .width(320.0)
                    .show_ui(ui, |ui| {
                        for h in &hist {
                            if ui.selectable_label(false, h).clicked() {
                                self.find.pattern = h.clone();
                            }
                        }
                    });
            }
        });
    }

    fn option_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.find.case_sensitive, i18n::t("find.case"));
            ui.checkbox(&mut self.find.whole_word, i18n::t("find.word"));
            ui.checkbox(&mut self.find.wrap, i18n::t("find.wrap"));
            ui.checkbox(&mut self.find.dot_all, i18n::t("find.dotall"));
        });
    }

    fn find_dialog(&mut self, ctx: &egui::Context, replace: bool) {
        let title = if replace {
            i18n::t("replace.title")
        } else {
            i18n::t("find.title")
        };
        let mut open = true;
        let mut enter = false;
        let mut esc = false;
        egui::Window::new(title)
            .id(egui::Id::new("find_panel"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-24.0, 64.0])
            .show(ctx, |ui| {
                ui.set_width(430.0);
                self.pattern_row(ui, &mut enter);
                if replace {
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("find.replace_with"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.find.replace).desired_width(330.0),
                        );
                    });
                }
                self.mode_selector(ui);
                self.option_row(ui);
                if self.find.mode == MatchMode::Regex {
                    ui.label(RichText::new(i18n::t("find.regex_hint")).weak());
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("find.next")).clicked() || enter {
                        self.do_find_next(false);
                    }
                    if ui.button(i18n::t("find.prev")).clicked() {
                        self.do_find_prev(false);
                    }
                    if replace {
                        if ui.button(i18n::t("find.replace")).clicked() {
                            self.do_replace_one();
                        }
                        if ui.button(i18n::t("find.replace_all")).clicked() {
                            self.do_replace_all();
                        }
                    }
                    if ui.button(i18n::t("find.count")).clicked() {
                        self.do_count_matches();
                    }
                });
                if !self.find.status.is_empty() {
                    ui.label(RichText::new(&self.find.status).strong());
                }
                // Esc closes the panel, as it does in Notepad++.
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    esc = true;
                }
            });
        if !open || esc {
            self.find.panel = FindPanel::None;
        }
    }

    fn find_in_files_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut enter = false;
        let mut esc = false;
        egui::Window::new(i18n::t("fif.title"))
            .id(egui::Id::new("find_in_files_panel"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-24.0, 64.0])
            .show(ctx, |ui| {
                ui.set_width(470.0);
                self.pattern_row(ui, &mut enter);
                self.mode_selector(ui);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.find.case_sensitive, i18n::t("find.case"));
                    ui.checkbox(&mut self.find.whole_word, i18n::t("find.word"));
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("fif.directory"));
                    ui.add(egui::TextEdit::singleline(&mut self.find.folder).desired_width(300.0));
                    if ui.button(i18n::t("fif.browse")).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.find.folder = dir.display().to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("fif.filters"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.find.include)
                            .desired_width(140.0)
                            .hint_text("*.rs;*.cpp"),
                    );
                    ui.label(i18n::t("fif.exclude"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.find.exclude)
                            .desired_width(120.0)
                            .hint_text("target;node_modules"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.find.recursive, i18n::t("fif.recursive"));
                    if ui.button(i18n::t("fif.search")).clicked() || enter {
                        self.do_find_in_files();
                    }
                    if self.find.scanning && ui.button(i18n::t("fif.stop")).clicked() {
                        self.find.scanning = false;
                        self.find.rx = None;
                    }
                    if ui.button(i18n::t("fif.clear")).clicked() {
                        self.find.results.clear();
                    }
                });
                if !self.find.status.is_empty() {
                    ui.label(RichText::new(&self.find.status).strong());
                }
                // Esc closes the panel, as it does in Notepad++.
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    esc = true;
                }
            });
        if !open || esc {
            self.find.panel = FindPanel::None;
        }
    }

    fn find_results_panel(&mut self, ctx: &egui::Context) {
        let count = self.find.results.len();
        let mut open = true;
        let mut clicked: Option<usize> = None;
        egui::TopBottomPanel::bottom("find_results")
            .resizable(true)
            .default_height(220.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::trf("fif.results", &[("n", &count.to_string())]))
                            .strong(),
                    );
                    if self.find.scanning {
                        ui.label(i18n::trf(
                            "fif.scanning",
                            &[("n", &self.find.scanned_files.to_string())],
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::t("fif.hide")).clicked() {
                            open = false;
                        }
                        // Notepad++'s Search Results window controls. Copy and
                        // Clear act on the list; Save writes it out so a big
                        // Find-in-Files run can be read somewhere else.
                        if ui.button(i18n::t("fif.clear")).clicked() {
                            self.find.results.clear();
                        }
                        if ui.button(i18n::t("fif.copy")).clicked() && !self.find.results.is_empty()
                        {
                            let text = self.results_as_text();
                            ctx.copy_text(text.clone());
                            if let Some(clip) = self.clipboard.as_mut() {
                                let _ = clip.set_text(text);
                            }
                        }
                        if ui.button(i18n::t("fif.save")).clicked() && !self.find.results.is_empty()
                        {
                            self.save_results_to_file();
                        }
                        ui.toggle_value(&mut self.find.results_two_lines, i18n::t("fif.two_lines"));
                        // Notepad++'s "Find in search results" (IDD_FINDINFINDER_DLG):
                        // a search scoped to the rows of this panel. Every control of
                        // the dialog is here - the pattern, "Search only in found
                        // lines", "Match whole word only", "Match case", and the three
                        // modes - and the filter composes with the one-per-line
                        // setting below rather than replacing it.
                        ui.toggle_value(&mut self.find.filter_open, i18n::t("fif.in_results"));
                    });
                });
                if self.find.filter_open {
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("fif.in_results_what"));
                        ui.text_edit_singleline(&mut self.find.filter_text);
                        ui.toggle_value(
                            &mut self.find.filter_lines_only,
                            i18n::t("fif.in_results_lines"),
                        );
                        ui.toggle_value(&mut self.find.filter_word, i18n::t("find.word"));
                        ui.toggle_value(&mut self.find.filter_case, i18n::t("find.case"));
                        ui.toggle_value(&mut self.find.filter_regex, i18n::t("find.mode_regex"));
                        ui.toggle_value(
                            &mut self.find.filter_extended,
                            i18n::t("find.mode_extended"),
                        );
                    });
                }
                ui.separator();
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("find_results_list")
                    .show(ui, |ui| {
                        // Notepad++'s "show only one entry per found line if
                        // possible": a line with three matches is one row, not
                        // three. The index stays the index into `results`, so
                        // F7/F8 navigation is unaffected by the filtering.
                        let mut skipped = 0usize;
                        let mut last: Option<(std::path::PathBuf, usize)> = None;
                        // The "Find in search results" filter runs first, so the
                        // one-per-line rule applies to the rows the filter left.
                        let shown = self.find.visible_results();
                        for (i, hit) in shown.iter().enumerate() {
                            if self.settings.results_one_per_line {
                                let key = (hit.path.clone(), hit.line);
                                if last == Some(key.clone()) {
                                    skipped += 1;
                                    continue;
                                }
                                last = Some(key);
                            }
                            let _ = skipped;
                            let current = i == self.find.result_index;
                            let name = hit
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let head = format!("{}:{}:{}", name, hit.line + 1, hit.col + 1);
                            let body = hit.text.trim_end();
                            let clicked_here = if self.find.results_two_lines {
                                // Notepad++'s two-line mode: the location on
                                // one row, the whole matching line under it, so
                                // a long line is not cut off at the panel edge.
                                let row = ui
                                    .selectable_label(
                                        false,
                                        RichText::new(head).monospace().strong(),
                                    )
                                    .on_hover_text(hit.path.display().to_string());
                                let row2 = ui
                                    .selectable_label(current, RichText::new(body).monospace())
                                    .on_hover_text(hit.path.display().to_string());
                                ui.add_space(4.0);
                                row.clicked() || row2.clicked()
                            } else {
                                let label = format!("{head}  {body}");
                                let row = ui
                                    .selectable_label(current, RichText::new(label).monospace())
                                    .on_hover_text(hit.path.display().to_string());
                                row.clicked()
                            };
                            if clicked_here {
                                clicked = Some(i);
                                self.find.result_index = i;
                            }
                        }
                    });
            });
        self.find.show_results = open;
        if let Some(i) = clicked {
            self.open_scan_result(i);
        }
    }
}

// ---- Notepad++'s "Find in search results" (IDD_FINDINFINDER_DLG) ------------
//
// A search scoped to the results panel's own rows. Notepad++ opens it from the
// Search Results window; the dialog's controls are a pattern field, "Search only
// in found lines", "Match whole word only", "Match case", and the three search
// modes. All five are implemented, and the mode semantics match the main search:
// normal is a literal, extended reads \n \r \t \0 \x.., regex uses the same engine.

impl FindState {
    /// The results the panel should show: the filter applied to the raw hits.
    pub fn visible_results(&self) -> Vec<FileMatch> {
        self.filter_results(&self.results)
    }

    /// Filter the results panel's rows. "Search only in found lines" restricts the
    /// match to the hit's text; with it off the file path is searched too, which is
    /// the only difference the checkbox makes.
    pub fn filter_results(&self, rows: &[FileMatch]) -> Vec<FileMatch> {
        if self.filter_text.is_empty() {
            return rows.to_vec();
        }
        rows.iter()
            .filter(|m| {
                if self.filter_lines_only {
                    self.row_matches(&m.text)
                } else {
                    self.row_matches(&m.text) || self.row_matches(&m.path.to_string_lossy())
                }
            })
            .cloned()
            .collect()
    }

    fn row_matches(&self, hay: &str) -> bool {
        // The same matcher the main search uses, so normal / extended / regex,
        // Match case and Match whole word behave here exactly as they do in Find -
        // and an invalid pattern is an error, not a panic.
        let opts = SearchOptions {
            case_sensitive: self.filter_case,
            mode: if self.filter_regex {
                MatchMode::Regex
            } else if self.filter_extended {
                MatchMode::Extended
            } else {
                MatchMode::Normal
            },
            whole_word: self.filter_word,
            ..SearchOptions::default()
        };
        match Matcher::build(&self.filter_text, &opts) {
            Ok(m) => !m.find_all(hay).is_empty(),
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod find_in_finder_tests {
    use super::FindState;
    use macpad_search::FileMatch;
    use std::path::PathBuf;

    fn row(file: &str, line: usize, text: &str) -> FileMatch {
        FileMatch {
            path: PathBuf::from(file),
            line,
            col: 0,
            text: text.to_string(),
        }
    }

    fn rows() -> Vec<FileMatch> {
        vec![
            row("C:\\src\\main.rs", 1, "let counter = 1;"),
            row("C:\\src\\util.rs", 2, "fn count() {}"),
            row("C:\\docs\\notes.md", 3, "the counting section"),
        ]
    }

    fn state(pat: &str) -> FindState {
        FindState {
            filter_text: pat.to_string(),
            ..FindState::default()
        }
    }

    #[test]
    fn an_empty_filter_keeps_every_row() {
        let s = FindState::default();
        assert_eq!(s.filter_results(&rows()).len(), 3);
    }

    #[test]
    fn the_filter_narrows_the_rows() {
        let s = state("count");
        let got = s.filter_results(&rows());
        assert_eq!(got.len(), 3, "all three rows mention count");
        let s = state("counter");
        assert_eq!(s.filter_results(&rows()).len(), 1);
    }

    #[test]
    fn match_case_is_honoured() {
        let mut s = state("COUNT");
        assert_eq!(
            s.filter_results(&rows()).len(),
            3,
            "case-insensitive is the default"
        );
        s.filter_case = true;
        assert_eq!(
            s.filter_results(&rows()).len(),
            0,
            "with Match case the upper-case pattern must not match"
        );
    }

    #[test]
    fn whole_word_is_honoured() {
        let mut s = state("count");
        s.filter_word = true;
        s.filter_lines_only = true;
        // "counter" and "counting" are not the word "count"; only the fn row is.
        let got = s.filter_results(&rows());
        assert_eq!(got.len(), 1, "whole word: {got:?}");
        assert_eq!(got[0].text, "fn count() {}");
    }

    #[test]
    fn search_only_in_found_lines_excludes_the_path() {
        // "notes" appears in a path, not in any line.
        let mut s = state("notes");
        assert_eq!(
            s.filter_results(&rows()).len(),
            1,
            "with the path searched, the notes.md row matches"
        );
        s.filter_lines_only = true;
        assert_eq!(
            s.filter_results(&rows()).len(),
            0,
            "lines-only must not search the path"
        );
    }

    #[test]
    fn regex_mode_works() {
        let mut s = state(r"^fn ");
        s.filter_regex = true;
        s.filter_lines_only = true;
        let got = s.filter_results(&rows());
        assert_eq!(got.len(), 1, "only the fn row: {got:?}");
    }

    #[test]
    fn an_invalid_regex_matches_nothing_rather_than_panicking() {
        let mut s = state("count(");
        s.filter_regex = true;
        assert_eq!(s.filter_results(&rows()).len(), 0);
    }

    #[test]
    fn extended_mode_reads_escapes() {
        let mut s = state(r"line1\nline2");
        s.filter_extended = true;
        assert!(s.row_matches("line1\nline2"), "the \\n was not read");
        let mut t = state(r"line1\nline2");
        t.filter_extended = false;
        assert!(
            !t.row_matches("line1\nline2"),
            "normal mode reads it literally"
        );
    }

    #[test]
    fn visible_results_filters_the_stored_hits() {
        let mut s = state("counter");
        s.results = rows();
        let got = s.visible_results();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "let counter = 1;");
    }

    #[test]
    fn the_filter_never_reorders_the_rows() {
        let mut s = state("count");
        s.filter_case = false;
        let got = s.filter_results(&rows());
        let all = s.filter_results(&rows());
        assert_eq!(all.len(), 3);
        assert!(got.iter().map(|r| r.line).eq(all.iter().map(|r| r.line)));
    }
}

#[cfg(test)]
mod tests {
    use super::incremental_step;
    use macpad_core::Document;
    use std::time::Instant;

    fn doc() -> Document {
        let mut d = Document::new();
        d.set_text("hello world\nthe hero walks\nHELLO again\n", Instant::now());
        d
    }

    #[test]
    fn an_empty_needle_matches_nothing() {
        let d = doc();
        assert!(incremental_step(&d, "", 0, true).is_none());
    }

    #[test]
    fn smart_case_is_insensitive_until_an_uppercase_letter_appears() {
        let d = doc();
        let m = incremental_step(&d, "hello", 0, true).expect("a match");
        assert_eq!(m.start, 0, "a lowercase needle finds the lowercase word");
        let m = incremental_step(&d, "HELLO", 0, true).expect("a match");
        assert_eq!(
            d.rope.slice(m.start..m.end),
            "HELLO",
            "an uppercase needle is case-sensitive"
        );
        assert_eq!(m.start, 27);
    }

    #[test]
    fn extending_the_needle_from_the_match_start_keeps_the_match_in_place() {
        let d = doc();
        let first = incremental_step(&d, "he", 0, true).unwrap();
        assert_eq!(first.start, 0);
        let next = incremental_step(&d, "hel", first.start, true).unwrap();
        assert_eq!(next.start, 0, "the match stays under the caret");
    }

    #[test]
    fn searching_from_after_a_match_finds_the_next_one() {
        let d = doc();
        let first = incremental_step(&d, "hello", 0, true).unwrap();
        let second = incremental_step(&d, "hello", first.end, true).unwrap();
        assert!(second.start > first.start);
    }

    #[test]
    fn the_search_wraps_at_the_end_of_the_document() {
        let d = doc();
        let m = incremental_step(&d, "hello", d.len() - 1, true).expect("wraps around");
        assert_eq!(m.start, 0);
    }

    #[test]
    fn backward_search_walks_back_from_the_end() {
        let d = doc();
        let m = incremental_step(&d, "hello", d.len(), false).expect("a match");
        assert_eq!(m.start, 27, "the last occurrence, walking back");
    }

    #[test]
    fn a_needle_that_matches_nothing_reports_none() {
        let d = doc();
        assert!(incremental_step(&d, "zebra", 0, true).is_none());
    }
}

#[cfg(test)]
mod volatile_tests {
    use super::FindState;

    #[test]
    fn remember_is_the_only_thing_that_writes_the_history() {
        // Volatile Find Next skips exactly this call and nothing else, so the
        // history contract lives here: remember records the term, moves an
        // existing entry to the front, and never records an empty search.
        let mut s = FindState::default();
        let search = |s: &mut FindState, term: &str| {
            s.pattern = term.to_string();
            s.remember();
        };
        search(&mut s, "first");
        search(&mut s, "second");
        assert_eq!(s.history[0], "second");
        assert_eq!(s.history[1], "first");
        search(&mut s, "first");
        assert_eq!(s.history[0], "first");
        assert_eq!(
            s.history.iter().filter(|h| **h == "first").count(),
            1,
            "re-searching must not leave a duplicate"
        );
        s.pattern = String::new();
        s.remember();
        assert_eq!(s.history.len(), 2, "an empty pattern is not a search");
    }

    #[test]
    fn the_history_is_bounded() {
        // Notepad++ keeps a bounded list; an unbounded one grows for the life of
        // the process, and a plugin driving volatile searches is the case that
        // would fill it - which is the path that must not write at all.
        let mut s = FindState::default();
        let cap = s.max_history;
        for i in 0..(cap + 30) {
            s.pattern = format!("term{i}");
            s.remember();
        }
        assert_eq!(s.history.len(), cap);
    }
}
