// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text editor widget, written from scratch on top of egui's painter.
//!
//! This is the piece Notepad++ gets from Scintilla: a virtualised view over a
//! rope with a caret, selection, mouse and keyboard handling, a line-number
//! gutter and horizontal scrolling. Only the visible lines are laid out, so a
//! million-line file costs the same per frame as a hundred-line one.

use std::time::Instant;

use egui::text::LayoutJob;
use egui::{
    Color32, CursorIcon, Event, FontId, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect,
    Sense, Stroke, TextFormat, Ui,
};
use macpad_core::Document;
use macpad_syntax::{SyntaxCache, SyntaxEngine};

use crate::commands::Command;

/// Appearance and behaviour knobs for the editor view.
/// The picture for a C0 control character: `NUL`, `ESC`, `SOH` and so on.
///
/// These are the ASCII abbreviations, which is what Notepad++ shows. The Unicode
/// control-pictures block (U+2400..) is the typographic alternative, but it is
/// not in the fonts shipped with Windows, so it renders as a box - the problem
/// the feature exists to solve, solved by a different invisible glyph.
fn control_picture(ch: char) -> &'static str {
    match ch as u32 {
        0x00 => "NUL",
        0x01 => "SOH",
        0x02 => "STX",
        0x03 => "ETX",
        0x04 => "EOT",
        0x05 => "ENQ",
        0x06 => "ACK",
        0x07 => "BEL",
        0x08 => "BS",
        0x09 => "TAB",
        0x0a => "LF",
        0x0b => "VT",
        0x0c => "FF",
        0x0d => "CR",
        0x0e => "SO",
        0x0f => "SI",
        0x10 => "DLE",
        0x11 => "DC1",
        0x12 => "DC2",
        0x13 => "DC3",
        0x14 => "DC4",
        0x15 => "NAK",
        0x16 => "SYN",
        0x17 => "ETB",
        0x18 => "CAN",
        0x19 => "EM",
        0x1a => "SUB",
        0x1b => "ESC",
        0x1c => "FS",
        0x1d => "GS",
        0x1e => "RS",
        0x1f => "US",
        _ => "",
    }
}

#[derive(Clone, Debug)]
pub struct EditorOptions {
    pub font_size: f32,
    pub tab_width: usize,
    pub show_line_numbers: bool,
    /// Notepad++'s "Show in the text" on the Change History page: the coloured
    /// bar down the margin. Off means the history is tracked and reported, and
    /// not drawn.
    pub show_change_history: bool,
    /// Notepad++'s "Disable advanced scrolling feature due to touchpad issue":
    /// on means the editor takes the plain scroll path.
    pub advanced_scrolling: bool,
    /// Notepad++'s "Enable" on the Tag Match Highlighting page: the caret's
    /// matching tag is highlighted.
    pub tag_match_hilite: bool,
    /// Extra characters that count as part of a word, from the Delimiter page.
    /// Empty means the default word set.
    pub word_chars: String,
    pub wrap: bool,
    pub highlight_current_line: bool,
    /// Vertical lines at each indentation stop.
    pub indent_guides: bool,
    /// Notepad++'s Show Wrap Symbol: a marker at the end of every row that
    /// continues onto the next, so a wrapped line is visibly one line.
    pub wrap_symbol: bool,
    /// Notepad++'s View > Show Symbol > Show End of Line: a mark at the end of
    /// every line, so the difference between "one line with no trailing newline"
    /// and "two lines, the last empty" is visible.
    pub show_eol: bool,
    /// Show Space and Tab: a middle dot for every space and an arrow for every
    /// tab, so trailing whitespace and mixed indentation can be seen.
    pub show_space_tab: bool,
    /// Show Non-Printing Characters: a bracketed picture for each C0 control
    /// character, so a stray NUL or ESC in a file is visible rather than invisible.
    pub show_control: bool,
    /// The Unicode line separators U+2028 and U+2029 get pictures too. They are
    /// invisible in every font and end a paragraph in formats that treat them as
    /// line breaks, which is how they cause a file to look fine and parse wrong.
    pub show_unicode_eol: bool,
    /// Notepad++'s View > Text Direction: right-to-left layout.
    pub rtl: bool,
    /// Notepad++'s caret width in pixels, from Preferences > Editing.
    pub caret_width: u8,
    /// The blink period in milliseconds; 0 keeps the caret solid.
    pub caret_blink_ms: u32,
    /// Draw the current line as an outlined frame instead of a tint.
    pub current_line_frame: bool,
    pub current_line_frame_width: u8,
    /// Vertical rules at these columns, from Preferences > Margins.
    pub edge_columns: Vec<usize>,
    /// Leave this many rows of blank space below the last line when scrolling.
    pub scroll_past_end: usize,
    /// Notepad++'s large-file threshold, in bytes: above it a document opens
    /// without syntax highlighting. `None` leaves the engine's own limits.
    pub large_file_bytes: Option<usize>,
    /// Which items the right-click menu shows, from the Edit Context Menu settings.
    pub context_menu: crate::contextmenu::Enabled,
    pub match_brackets: bool,
}

impl Default for EditorOptions {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            tab_width: 4,
            show_line_numbers: true,
            show_change_history: true,
            advanced_scrolling: true,
            tag_match_hilite: true,
            word_chars: String::new(),
            wrap: false,
            highlight_current_line: true,
            indent_guides: true,
            wrap_symbol: false,
            show_eol: false,
            show_space_tab: false,
            show_control: false,
            show_unicode_eol: false,
            rtl: false,
            caret_width: 1,
            caret_blink_ms: 500,
            current_line_frame: false,
            current_line_frame_width: 1,
            edge_columns: Vec::new(),
            scroll_past_end: 0,
            large_file_bytes: None,
            context_menu: crate::contextmenu::Enabled::default(),
            match_brackets: false,
        }
    }
}

/// The fold structure for one document: the levels, which lines are hidden,
/// and which headers the user has closed. Recomputed when the rope's revision
/// changes, which is every edit.
#[derive(Debug, Default)]
pub struct FoldState {
    pub levels: Vec<u8>,
    pub hidden: Vec<bool>,
    /// Header lines the user has closed.
    pub folded: std::collections::BTreeSet<usize>,
    rev: u64,
    style: macpad_core::folding::FoldStyle,
    /// Folding is skipped on documents too big to re-scan on every keystroke.
    disabled: bool,
}

impl FoldState {
    pub const MAX_LINES: usize = 50_000;

    /// Refresh the levels for `doc`. Cheap when nothing changed: the rope's
    /// revision is the same and the style has not moved.
    pub fn sync(&mut self, doc: &macpad_core::Document, style: macpad_core::folding::FoldStyle) {
        if self.rev == doc.rope.revision() && self.style == style {
            return;
        }
        self.rev = doc.rope.revision();
        self.style = style;
        if style == macpad_core::folding::FoldStyle::None || doc.line_count() > Self::MAX_LINES {
            self.levels.clear();
            self.hidden.clear();
            self.folded.clear();
            self.disabled = true;
            return;
        }
        self.disabled = false;
        self.levels = macpad_core::folding::fold_levels(&doc.text(), style);
        // A fold whose header no longer starts a fold is dropped, so typing
        // cannot leave a range hidden with no way to open it again.
        let open = macpad_core::folding::foldable(&self.levels);
        self.folded.retain(|h| open.contains(h));
        self.rebuild();
    }

    fn headers(&self) -> Vec<usize> {
        self.folded.iter().copied().collect()
    }

    fn rebuild(&mut self) {
        self.hidden = macpad_core::folding::hidden_lines(&self.levels, &self.headers());
    }

    pub fn is_hidden(&self, line: usize) -> bool {
        self.hidden.get(line).copied().unwrap_or(false)
    }

    /// True when a fold starts at `line`.
    pub fn foldable_at(&self, line: usize) -> bool {
        match (self.levels.get(line), self.levels.get(line + 1)) {
            (Some(&a), Some(&b)) => b > a,
            _ => false,
        }
    }

    pub fn is_folded(&self, line: usize) -> bool {
        self.folded.contains(&line)
    }

    pub fn toggle(&mut self, line: usize) {
        if !self.foldable_at(line) {
            return;
        }
        if !self.folded.remove(&line) {
            self.folded.insert(line);
        }
        self.rebuild();
    }

    pub fn fold_all(&mut self) {
        self.folded = macpad_core::folding::foldable(&self.levels)
            .into_iter()
            .collect();
        self.rebuild();
    }

    pub fn unfold_all(&mut self) {
        self.folded.clear();
        self.hidden.clear();
    }

    /// Notepad++'s Fold Level N. Folds every block whose header sits at level
    /// `n - 1` or deeper, so level 1 folds everything and level 8 leaves the
    /// shallow structure open. `levels` is 0-based, the menu is 1-based.
    pub fn fold_to_level(&mut self, n: usize) {
        let at_least = n.saturating_sub(1);
        for h in macpad_core::folding::foldable(&self.levels) {
            if self.level_at(h) >= at_least {
                self.folded.insert(h);
            }
        }
        self.rebuild();
    }

    /// Notepad++'s Unfold Level N: the inverse, opening every block at that
    /// depth or deeper.
    pub fn unfold_to_level(&mut self, n: usize) {
        let at_least = n.saturating_sub(1);
        // A local copy so the retain does not borrow self while mutating it.
        let levels = self.levels.clone();
        self.folded
            .retain(|h| (levels.get(*h).copied().unwrap_or(0) as usize) < at_least);
        self.rebuild();
    }

    /// The fold level of one line, as a plain number. `levels` is stored as u8.
    fn level_at(&self, line: usize) -> usize {
        self.levels.get(line).copied().unwrap_or(0) as usize
    }

    /// The deepest header at or above the caret, for Fold Current Level.
    pub fn fold_level_at(&self, line: usize) -> usize {
        self.level_at(line)
    }
}

/// The bracket pair for the caret, as document offsets.
///
/// The scan goes line by line, not over the whole text: a 10 MB file is read
/// only as far as the pair, and a pair is nearly always close by. The core's
/// `brackets::pair_at` is the same rule over a char slice, and is what the
/// tests exercise.
pub fn bracket_pair(doc: &Document, off: usize) -> Option<(usize, usize)> {
    use macpad_core::brackets::{close_of, is_bracket, is_open, open_of};
    let lc = doc.rope.offset_to_line_col(off);
    let raw = doc.rope.line_str(lc.line)?;
    let chars: Vec<char> = raw.chars().collect();
    let idx = if chars.get(lc.col).copied().is_some_and(is_bracket) {
        lc.col
    } else if lc.col > 0 && is_bracket(chars[lc.col - 1]) {
        lc.col - 1
    } else {
        return None;
    };
    let c = chars[idx];
    let abs = |line: usize, col: usize| doc.rope.line_col_to_offset(line, col);
    if is_open(c) {
        let close = close_of(c)?;
        let mut depth = 1usize;
        for (k, ch) in chars[idx + 1..].iter().enumerate() {
            if *ch == c {
                depth += 1;
            } else if *ch == close {
                depth -= 1;
                if depth == 0 {
                    return Some((abs(lc.line, idx), abs(lc.line, idx + 1 + k)));
                }
            }
        }
        for l in lc.line + 1..doc.rope.line_count() {
            let Some(s) = doc.rope.line_str(l) else {
                continue;
            };
            let ls = doc.rope.line_start(l).unwrap_or(0);
            for (k, ch) in s.char_indices() {
                if ch == c {
                    depth += 1;
                } else if ch == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((abs(lc.line, idx), ls + k));
                    }
                }
            }
        }
        None
    } else {
        let open = open_of(c)?;
        let mut depth = 1usize;
        for k in (0..idx).rev() {
            let ch = chars[k];
            if ch == c {
                depth += 1;
            } else if ch == open {
                depth -= 1;
                if depth == 0 {
                    return Some((abs(lc.line, k), abs(lc.line, idx)));
                }
            }
        }
        for l in (0..lc.line).rev() {
            let Some(s) = doc.rope.line_str(l) else {
                continue;
            };
            let ls = doc.rope.line_start(l).unwrap_or(0);
            let owned: Vec<char> = s.chars().collect();
            for k in (0..owned.len()).rev() {
                let ch = owned[k];
                if ch == c {
                    depth += 1;
                } else if ch == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((ls + k, abs(lc.line, idx)));
                    }
                }
            }
        }
        None
    }
}

/// The width, in visual columns, of a line's leading whitespace.
/// Notepad++'s Hide Lines: hide the lines the selection spans, with upstream's
/// edge rules applied by `hide_range` (the first and last line stay visible, so
/// there is always something to click to get the rest back). Returns how many
/// lines became hidden, so the status bar can say what happened and stay quiet
/// when nothing did.
pub fn hide_lines(state: &mut EditorState, start: usize, end: usize, line_count: usize) -> usize {
    let Some(range) = macpad_core::folding::hide_range(start, end, line_count) else {
        return 0;
    };
    if state.hidden_lines.len() < line_count {
        state.hidden_lines.resize(line_count, false);
    }
    let mut n = 0;
    for l in range {
        if !state.hidden_lines[l] {
            state.hidden_lines[l] = true;
            n += 1;
        }
    }
    n
}

/// Show All: clear the user's hidden lines. Folding is untouched, because the
/// two are independent and "Show All" in the Hide Lines group has never meant
/// "open every fold in the file".
pub fn show_all_lines(state: &mut EditorState) {
    state.hidden_lines.clear();
}

pub fn hidden_count(state: &EditorState) -> usize {
    state.hidden_lines.iter().filter(|h| **h).count()
}

pub fn indent_of(doc: &Document, line: usize, tab_width: usize) -> usize {
    match doc.rope.line_str(line) {
        Some(s) => macpad_core::brackets::indent_width(&s, tab_width),
        None => 0,
    }
}

/// The word-completion popup: the candidates, which one is highlighted, and the
/// word they are replacing.
#[derive(Clone, Debug)]
pub struct Completion {
    pub items: Vec<String>,
    pub selected: usize,
    /// The character range of the word being completed.
    pub start: usize,
    pub end: usize,
}

/// Notepad++'s word completion: offer the words in this document that start with
/// the one under the caret.
pub fn open_completion(doc: &Document, state: &mut EditorState) {
    let text = doc.rope.text();
    let (s, e) = macpad_core::complete::word_range(&text, doc.caret);
    // Character offsets, not bytes: slicing the string with them would panic
    // inside a multi-byte character.
    let chars: Vec<char> = text.chars().collect();
    let prefix: String = chars[s..e].iter().collect();
    let items = macpad_core::complete::completions(&text, &prefix, Some(s), 10);
    state.completion = if items.is_empty() {
        None
    } else {
        Some(Completion {
            items,
            selected: 0,
            start: s,
            end: e,
        })
    };
}

/// Notepad++'s call tip: the signature of the call the caret is inside.
pub fn open_call_tip(doc: &Document, state: &mut EditorState) {
    let text = doc.rope.text();
    let name = macpad_core::complete::call_context(&text, doc.caret);
    state.call_tips = name
        .as_deref()
        .map(|n| macpad_core::complete::signatures(&text, n))
        .unwrap_or_default();
    state.call_tip_index = 0;
    state.call_tip = state.call_tips.first().cloned();
}

/// Notepad++'s "Function Parameters Next/Previous Hint": walk the overloads of
/// the call the caret is inside.
///
/// The list is rebuilt from the document each time rather than kept from the
/// last open, because the caret may have moved to a different call between two
/// presses and a stale list would cycle the wrong function's overloads.
pub fn cycle_call_tip(doc: &Document, state: &mut EditorState, forward: bool) {
    open_call_tip(doc, state);
    if state.call_tips.len() < 2 {
        return;
    }
    let n = state.call_tips.len();
    state.call_tip_index = if forward {
        (state.call_tip_index + 1) % n
    } else {
        (state.call_tip_index + n - 1) % n
    };
    state.call_tip = Some(state.call_tips[state.call_tip_index].clone());
}

/// Per-view scroll and caret state. Two split views of one document each have
/// their own `EditorState`. Not `Clone`: it owns the highlighting cache, which
/// owns a worker channel.
#[derive(Debug)]
pub struct EditorState {
    pub top_line: usize,
    pub h_scroll: f32,
    /// Column the caret wants when moving up/down through shorter lines.
    pub target_col: usize,
    pub blink_on: bool,
    pub last_blink: f64,
    pub dragging: bool,
    pub last_click: Option<(f64, usize)>,
    /// Consecutive clicks at the same offset, within the double-click window:
    /// 1 places the caret, 2 selects the word, 3 selects the line.
    pub click_count: usize,
    /// The (line, column) where an Alt+drag started, while one is in progress.
    pub block_anchor: Option<(usize, usize)>,
    /// Text inserted by typing this frame, for the macro recorder. The app
    /// drains it; the widget only appends.
    pub typed: Vec<String>,
    /// The fold structure, and the style it was computed for.
    pub fold: FoldState,
    /// Notepad++'s Hide Lines: lines the user hid by selection, independent of
    /// folding. A line is hidden if either source hides it, and "Show All"
    /// clears only this table so it never undoes a fold the user closed.
    pub hidden_lines: Vec<bool>,
    pub fold_style: macpad_core::folding::FoldStyle,
    /// The bracket pair to tint, and the `(revision, caret)` it was computed
    /// for. Recomputing every frame would scan the file on every repaint.
    pub bracket: Option<(usize, usize)>,
    pub bracket_key: (u64, usize),
    /// Overwrite mode: typing replaces the character after the caret. Notepad++
    /// shows this as OVR in the status bar and toggles it with Insert.
    pub overwrite: bool,
    /// A URL the user Ctrl+clicked, for the app to open. The command is `Copy`,
    /// so the text has to live here.
    pub open_url: Option<String>,
    /// The word-completion popup, and the call tip above the caret.
    pub completion: Option<Completion>,
    pub call_tip: Option<String>,
    /// Every overload of the call the caret is inside, for Next/Previous Hint.
    pub call_tips: Vec<String>,
    /// Which of them is showing.
    pub call_tip_index: usize,
    /// Set by the menu items; the widget acts on these next frame.
    pub request_completion: bool,
    pub request_call_tip: bool,
    /// Some(true) cycles to the next overload, Some(false) to the previous.
    pub request_call_tip_cycle: Option<bool>,
    /// Ask for keyboard focus on the next frame. True for a fresh view, and
    /// set again whenever the app switches tabs or runs a command, so typing
    /// always lands in the editor.
    pub wants_focus: bool,
    /// Highlighting for the document this view shows.
    pub syntax: SyntaxCache,
    /// Index of the grammar in the engine's syntax list.
    pub syntax_idx: usize,
    /// Grammar name for the status bar and the Language menu.
    pub syntax_name: String,
    /// Re-detect the grammar from the file name when a file is opened.
    pub auto_detect: bool,
    /// With soft wrap, the row within `top_line` that the window starts on.
    pub top_row: usize,
    /// The visual rows the last frame showed, in painting order. Clicks map
    /// through this, so a click lands on the row under the pointer.
    pub rows: Vec<crate::wrap::VPos>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            top_line: 0,
            h_scroll: 0.0,
            target_col: 0,
            blink_on: true,
            last_blink: 0.0,
            dragging: false,
            last_click: None,
            click_count: 0,
            block_anchor: None,
            typed: Vec::new(),
            fold: FoldState::default(),
            hidden_lines: Vec::new(),
            fold_style: macpad_core::folding::FoldStyle::Braces,
            bracket: None,
            bracket_key: (u64::MAX, usize::MAX),
            overwrite: false,
            open_url: None,
            completion: None,
            call_tip: None,
            call_tips: Vec::new(),
            call_tip_index: 0,
            request_completion: false,
            request_call_tip: false,
            request_call_tip_cycle: None,
            wants_focus: true,
            syntax: SyntaxCache::new(),
            syntax_idx: usize::MAX,
            syntax_name: String::from("Plain Text"),
            auto_detect: true,
            top_row: 0,
            rows: Vec::new(),
        }
    }
}

/// Caret motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    CharLeft,
    CharRight,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
    PageUp,
    PageDown,
    LineUp,
    LineDown,
}

/// Metrics derived from the font, shared by painting and hit-testing.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub line_height: f32,
    pub char_width: f32,
    pub gutter_w: f32,
    pub view_rows: usize,
    /// Tab expansion, needed to measure a line's visual width.
    pub tab_width: usize,
    /// Characters per visual row when soft wrap is on, `usize::MAX` when it is
    /// off. Every wrap helper degenerates to the unwrapped behaviour at
    /// `usize::MAX`, so the code paths do not need to branch on the setting.
    pub wrap_cols: usize,
    /// Notepad++'s Delimiter page: extra characters that count as part of a word.
    /// Word motions read it, so the list travels with the metrics. `Metrics` is
    /// `Copy`, so the list is a fixed array of code points, not a String; the
    /// page's own box is short, and 32 characters is far past what anyone types.
    pub word_chars: [char; 32],
    /// How many of `word_chars` are in use.
    pub word_chars_len: usize,
}

/// Draw the editor and drive the document from keyboard and mouse input.
///
/// Notepad++'s right-click menu over the editor.
///
/// The point of a context menu is to be reachable with one hand while the other
/// is on the text, so it carries the operations people reach for mid-edit — the
/// clipboard, the line operations, Find — and not the whole menu bar. Items that
/// cannot apply right now are shown **disabled rather than hidden**, so the menu
/// Notepad++'s right-click menu over the editor.
///
/// The point of a context menu is to be reachable with one hand while the other
/// is on the text, so it carries the operations people reach for mid-edit - the
/// clipboard, the line operations, Find - and not the whole menu bar. Items that
/// cannot apply right now are shown **disabled rather than hidden**, so the menu
/// does not change shape under the cursor. Items the user turned off in Settings
/// Menu, Edit Context Menu, are hidden, which is a different case: those are not
/// something the user expects to find.
fn editor_context_menu(
    ui: &mut egui::Ui,
    doc: &macpad_core::document::Document,
    cmds: &mut Vec<crate::commands::Command>,
    enabled: &crate::contextmenu::Enabled,
) {
    use crate::commands::Command;
    use crate::i18n;
    let has_selection = doc.selection().is_some_and(|r| r.start != r.end);
    let editable = !doc.read_only;
    let mut row = |ui: &mut egui::Ui, label: String, on: bool, cmd: Command| {
        let b = ui.add_enabled(on, egui::Button::new(egui::RichText::new(label)));
        if b.clicked() {
            cmds.push(cmd);
            ui.close();
        }
    };
    // The items come from a table so the user can turn them off. A separator
    // belongs to a group, not to a position: it is emitted before the first
    // *visible* item of that group, so hiding an item leaves no stray line and
    // hiding a whole group leaves no line at the bottom of the menu.
    let mut first = true;
    for it in crate::contextmenu::ITEMS {
        if !enabled.is_enabled(it.id, it.default) {
            continue;
        }
        if it.group_start && !first {
            ui.separator();
        }
        first = false;
        let usable = match it.cmd {
            Command::Cut => has_selection && editable,
            Command::Copy => has_selection,
            Command::Paste
            | Command::DuplicateLine
            | Command::DeleteLine
            | Command::MoveLineUp
            | Command::MoveLineDown => editable,
            _ => true,
        };
        row(ui, i18n::t(it.label), usable, it.cmd);
    }
}

/// Editing happens here; anything that needs the application (files, dialogs,
/// settings) is pushed onto `cmds`.
pub fn show(
    ui: &mut Ui,
    doc: &mut Document,
    state: &mut EditorState,
    opts: &EditorOptions,
    engine: &SyntaxEngine,
    keymap: &crate::keymap::Keymap,
    cmds: &mut Vec<Command>,
) {
    let ctx = ui.ctx().clone();
    let font_id = FontId::monospace(opts.font_size);
    let line_height = (opts.font_size * 1.45).max(10.0);
    let char_width = ui.fonts(|f| f.glyph_width(&font_id, 'M')).max(1.0);
    let digits = doc.line_count().to_string().len().max(2);
    // The gutter carries, left to right: the bookmark dot, the mark square, the
    // fold triangle, then the right-aligned line number. The last two columns
    // are the fold margin.
    let gutter_w = if opts.show_line_numbers {
        (digits as f32 + 3.4) * char_width
    } else {
        12.0
    };

    let avail = ui.available_size();
    let view_rows = (avail.y / line_height).floor() as usize + 1;
    let mut wc = ['\0'; 32];
    let mut wc_len = 0;
    for c in opts.word_chars.chars().take(32) {
        wc[wc_len] = c;
        wc_len += 1;
    }
    let mut metrics = Metrics {
        line_height,
        char_width,
        gutter_w,
        view_rows,
        tab_width: opts.tab_width,
        wrap_cols: usize::MAX,
        word_chars: wc,
        word_chars_len: wc_len,
    };

    let (rect, resp) = ui.allocate_at_least(avail, Sense::click_and_drag());
    // Notepad++'s right-click menu over the text.
    resp.context_menu(|ui| editor_context_menu(ui, doc, cmds, &opts.context_menu));
    if !rect.is_positive() {
        return;
    }

    // Soft wrap: how many characters fit on a row, and the visual rows the
    // window shows. With wrap off this is one row per document line.
    let cols = if opts.wrap {
        (((rect.width() - gutter_w) / char_width).floor() as usize).max(1)
    } else {
        usize::MAX
    };
    metrics.wrap_cols = cols;
    // A menu item asked for completion or a call tip: do it here, where the
    // document and the view are both at hand, then clear the request.
    if std::mem::take(&mut state.request_completion) {
        open_completion(doc, state);
    }
    if std::mem::take(&mut state.request_call_tip) {
        open_call_tip(doc, state);
    }
    if let Some(forward) = std::mem::take(&mut state.request_call_tip_cycle) {
        cycle_call_tip(doc, state, forward);
    }
    // Folding: refresh the levels for this text, then build the window of rows
    // that skips the hidden lines. The flags are taken out first because the
    // walk borrows them while the result is assigned back into `state`.
    state.fold.sync(doc, state.fold_style);
    let hidden = macpad_core::folding::union_hidden(&state.fold.hidden, &state.hidden_lines);
    state.rows = crate::wrap::walk_visible(
        crate::wrap::VPos {
            line: state.top_line,
            row: state.top_row,
        },
        doc.line_count(),
        cols,
        view_rows,
        |l| visual_len(doc, l, opts.tab_width),
        &|l| hidden.get(l).copied().unwrap_or(false),
    );
    if state.wants_focus {
        resp.request_focus();
        state.wants_focus = false;
    }
    // egui decides where Tab and the arrow keys go at the start of the frame,
    // before our handlers run. Locking the filter keeps them in the editor
    // instead of walking the focus ring to the tab strip.
    ctx.memory_mut(|mem| {
        mem.set_focus_lock_filter(
            resp.id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        );
    });
    let painter = ui.painter().with_clip_rect(rect);
    let theme = ui.visuals().clone();
    let bg = theme.faint_bg_color;
    let text_color = theme.text_color();
    let sel_fill = theme.selection.bg_fill;
    let sel_text = theme.selection.stroke.color;
    let gutter_bg = theme.faint_bg_color;
    let gutter_fg = theme.weak_text_color();
    let current_line = theme.faint_bg_color;
    let bar_color = theme.widgets.inactive.bg_fill;

    let focused = resp.has_focus();
    let events: Vec<Event> = ctx.input(|i| i.events.clone());

    // Is a menu, popup or window open above the editor?
    //
    // A menu is drawn on top of the editor, inside the editor's own rectangle,
    // so the press that picks a menu item also lands here and moves the caret
    // first. Invisible for almost every command - the caret was already where
    // the user put it - and fatal for one that reads the caret as it runs: a
    // call tip, a completion, "Style All" on a selection.
    //
    // The rule is deliberately coarse: while any layer is open, the editor
    // takes no pointer input at all. The precise version - ignore only presses
    // inside the open area's rectangle - needs each area's rect, and egui 0.32
    // exposes area state only through AreaState::load(ctx, id), which does not
    // return the menus' rectangles for the ids layer_ids() reports. Coarse and
    // correct beats precise and broken: you cannot drag a caret through a menu
    // you are looking at.
    let overlay_open = ctx.memory(|m| m.layer_ids().any(|l| l.order != egui::Order::Background));

    // ---- mouse ----------------------------------------------------------

    for ev in &events {
        // The widget reads raw pointer events to place the caret, which means
        // it also sees clicks aimed at a dialog drawn on top of it. When
        // another widget owns keyboard focus — a dialog's field — the pointer
        // belongs to that dialog, so the caret must not move.
        //
        // `resp.has_focus()` takes the context's memory lock itself, so it must
        // be read BEFORE the closure: calling it inside `ctx.memory` re-locks a
        // non-reentrant mutex and deadlocks the UI thread on the first frame.
        let i_have_focus = resp.has_focus();
        let focus_elsewhere = ctx.memory(|m| m.focused().is_some()) && !i_have_focus;
        match ev {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            } => {
                if rect.contains(*pos) && !focus_elsewhere && !overlay_open {
                    // A click on the gutter's fold triangle folds that line, and
                    // does not move the caret.
                    if *pressed && opts.show_line_numbers && pos.x < rect.left() + char_width * 3.6
                    {
                        let off = pos_to_offset(doc, rect, state, &metrics, *pos);
                        let line = doc.rope.offset_to_line_col(off).line;
                        if state.fold.foldable_at(line) {
                            state.fold.toggle(line);
                            ctx.request_repaint();
                            continue;
                        }
                    }
                    resp.request_focus();
                    let off = pos_to_offset(doc, rect, state, &metrics, *pos);
                    if *pressed {
                        // Alt+drag is column mode: a rectangular selection from
                        // the anchor to the pointer, as in Notepad++ and
                        // Scintilla. It takes precedence over the click
                        // generations, so a double Alt+click does not select a
                        // word.
                        if modifiers.alt && !modifiers.command {
                            let lc = doc.rope.offset_to_line_col(off);
                            state.block_anchor = Some((lc.line, lc.col));
                            doc.select_block(lc.line, lc.col, lc.line, lc.col);
                            state.dragging = true;
                            auto_scroll(doc, state, rect, &metrics);
                            continue;
                        }
                        // Ctrl+click adds a caret at the point, keeping the
                        // ones already there: multi-caret editing.
                        if modifiers.command && !modifiers.alt {
                            // Notepad++'s Ctrl+Click opens a URL. Anywhere that
                            // is not a URL, the same gesture is the multi-caret
                            // one - the two features share the chord, and the
                            // text under the click decides which.
                            let lc = doc.rope.offset_to_line_col(off);
                            let line: String =
                                doc.rope.line_str(lc.line).unwrap_or_default().into();
                            if let Some(url) = macpad_core::url::url_str(&line, lc.col) {
                                state.open_url = Some(url);
                                cmds.push(Command::OpenUrl);
                                state.dragging = false;
                                ctx.request_repaint();
                                continue;
                            }
                            doc.add_caret(off, off);
                            state.dragging = false;
                            ctx.request_repaint();
                            continue;
                        }
                        state.block_anchor = None;
                        let now = ctx.input(|i| i.time);
                        state.click_count =
                            click_generation(state.last_click, now, off, state.click_count);
                        state.last_click = Some((now, off));
                        if modifiers.shift {
                            doc.caret = off;
                            state.target_col = doc.rope.offset_to_line_col(off).col;
                        } else if state.click_count >= 3 {
                            doc.select_line_at(off);
                        } else if state.click_count == 2 {
                            // The core has had select_word_at all along; the
                            // widget simply never called it, so a double click
                            // did what a single one did.
                            doc.select_word_at(off);
                        } else if doc.rope.char_at(off) == Some('\n') && off > doc.caret {
                            doc.set_caret(off + 1);
                        } else {
                            doc.set_caret(off);
                            state.target_col = doc.rope.offset_to_line_col(off).col;
                        }
                        state.dragging = true;
                        auto_scroll(doc, state, rect, &metrics);
                    } else {
                        state.dragging = false;
                    }
                } else if *pressed {
                    resp.surrender_focus();
                }
            }
            Event::PointerMoved(pos) => {
                if state.dragging && focused && rect.contains(*pos) {
                    let off = pos_to_offset(doc, rect, state, &metrics, *pos);
                    if let Some((line, col)) = state.block_anchor {
                        let lc = doc.rope.offset_to_line_col(off);
                        doc.select_block(line, col, lc.line, lc.col);
                    } else {
                        doc.caret = off;
                        state.target_col = doc.rope.offset_to_line_col(off).col;
                    }
                    auto_scroll(doc, state, rect, &metrics);
                }
            }
            Event::MouseWheel { unit, delta, .. } => {
                let rows = match unit {
                    MouseWheelUnit::Line => delta.y,
                    MouseWheelUnit::Point => delta.y / line_height,
                    MouseWheelUnit::Page => delta.y * view_rows as f32,
                };
                // With folds, the last line may be hidden: scrolling to it would
                // show nothing but blank space.
                let mut max_top = doc.line_count().saturating_sub(1);
                while max_top > 0 && state.fold.is_hidden(max_top) {
                    max_top -= 1;
                }
                // Notepad++'s "scrolling beyond last line": the text can be
                // centred in the view instead of always pinned to the top, which
                // is what people who read a long file at a fixed eye height want.
                max_top = max_top.saturating_add(opts.scroll_past_end);
                // Notepad++'s "Disable advanced scrolling feature due to touchpad
                // issue". Advanced scrolling moves by fractions of a line, which
                // is what a high-resolution wheel and a touchpad want; a wheel
                // that reports coarse deltas lands on a partial line and looks
                // broken. Off, the scroll is rounded to whole lines.
                let moved = if opts.advanced_scrolling {
                    state.top_line as f32 - rows
                } else {
                    state.top_line as f32 - rows.round()
                };
                state.top_line = moved.round().clamp(0.0, max_top as f32) as usize;
                if ctx.input(|i| i.modifiers.shift) && !opts.wrap {
                    state.h_scroll = (state.h_scroll - delta.x).max(0.0);
                }
            }
            _ => {}
        }
    }

    // ---- keyboard -------------------------------------------------------

    if focused {
        let now = Instant::now();
        // A chord the keymap owns must not also type its own character. egui
        // delivers Event::Key and Event::Text for the same physical press, so
        // Alt+H fired Hide Lines AND inserted an "h" into the document.
        let mut swallow_text = false;
        for ev in &events {
            match ev {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    // egui uses Tab/Shift+Tab and the arrows for its own focus
                    // navigation. While the editor is focused, those keys are
                    // ours, so take them away from egui before handling them.
                    for m in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::COMMAND] {
                        ui.input_mut(|i| {
                            i.consume_key(m, *key);
                        });
                    }
                    let before = cmds.len();
                    handle_key(
                        doc,
                        state,
                        opts,
                        cmds,
                        &KeyEvent {
                            key: *key,
                            mods: *modifiers,
                            now,
                            metrics: &metrics,
                            rect,
                        },
                        keymap,
                    );
                    // Only for a real chord: plain typing has no modifier and
                    // must reach the text path untouched.
                    swallow_text = cmds.len() > before
                        && (modifiers.ctrl || modifiers.alt || modifiers.command);
                }
                Event::Text(text) => {
                    if swallow_text {
                        swallow_text = false;
                        continue;
                    }
                    // Printable keys arrive here. Ctrl+C/X/V do not: egui-winit
                    // turns those combinations into Event::Copy/Cut/Paste and
                    // stops, so a key table that only matches Event::Key never
                    // sees them - which is why copy, cut and paste worked from
                    // the Edit menu and not from the keyboard.
                    if text.is_empty() {
                        continue;
                    }
                    if doc.read_only {
                        continue;
                    }
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    if !clean.is_empty() {
                        // In overwrite mode typing replaces the character after
                        // the caret; the core decides when that is not what OVR
                        // means (a selection, a paste, the end of a line).
                        if state.overwrite {
                            doc.insert_overwrite(&clean, now);
                        } else {
                            doc.insert_text(&clean, now);
                        }
                        state.typed.push(clean.clone());
                        state.target_col = doc.rope.offset_to_line_col(doc.caret).col;
                        auto_scroll(doc, state, rect, &metrics);
                    }
                }
                Event::Paste(text) => {
                    // The OS clipboard text, already read by egui-winit and
                    // normalised to \n. Unlike typed characters, pasted
                    // newlines are content: they insert lines.
                    if doc.read_only || text.is_empty() {
                        continue;
                    }
                    let clean: String = text
                        .chars()
                        .filter(|c| *c == '\n' || !c.is_control())
                        .collect();
                    if !clean.is_empty() {
                        if state.overwrite {
                            doc.insert_overwrite(&clean, now);
                        } else {
                            doc.insert_text(&clean, now);
                        }
                        // A paste is content the user put in the document; the
                        // recorder treats it like typing.
                        state.typed.push(clean.clone());
                        state.target_col = doc.rope.offset_to_line_col(doc.caret).col;
                        auto_scroll(doc, state, rect, &metrics);
                    }
                }
                Event::Copy => cmds.push(Command::Copy),
                Event::Cut => cmds.push(Command::Cut),
                _ => {}
            }
        }
        // The text cursor belongs to the editor, not to the window. This used to
        // be unconditional inside `if focused`, so a focused editor painted the
        // I-beam over the tab strip, the menus and the status bar - which is why
        // the tab close box and the "+" did not feel like buttons: the cursor
        // never changed over them, because the editor had already claimed it for
        // the whole frame.
        let over_editor = ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| rect.contains(p));
        if over_editor {
            ui.output_mut(|o| o.cursor_icon = CursorIcon::Text);
        }
    }

    // ---- caret blink ----------------------------------------------------

    let t = ctx.input(|i| i.time);
    // The blink period is a setting, and 0 means "stop blinking" - a caret that
    // never disappears, which is what people with a focus problem ask for.
    let blink = opts.caret_blink_ms.max(50) as f64 / 1000.0;
    let solid = opts.caret_blink_ms == 0;
    if t - state.last_blink > blink {
        state.blink_on = !state.blink_on;
        state.last_blink = t;
    }
    if focused && !solid {
        ctx.request_repaint_after(std::time::Duration::from_millis(
            (blink * 1000.0) as u64 / 2,
        ));
    }

    // ---- highlighting ---------------------------------------------------

    // A full pass runs at most once per debounce window, never inside the
    // typing path; the previous styles stay on screen while it is pending.
    if state.syntax.for_document(
        doc,
        engine,
        state.syntax_idx,
        Instant::now(),
        SyntaxCache::DEBOUNCE,
        opts.large_file_bytes,
    ) {
        ctx.request_repaint();
    }
    if state.syntax.is_pending() {
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
    }

    // ---- paint ----------------------------------------------------------

    painter.rect_filled(rect, 0.0, bg);

    let caret_lc = doc.rope.offset_to_line_col(doc.caret);
    let cols = metrics.wrap_cols;
    let rows = &state.rows;
    // Notepad++'s Text Direction RTL. The text block is pushed to the right edge
    // of the viewport. The pad is one constant added to the single text_x
    // closure, so the caret, the selection and the click hit-testing all move
    // with the drawing - a per-line right-align would need the row length at
    // every call site and is not what upstream does either. The gutter stays on
    // the left.
    let longest_row = rows
        .iter()
        .map(|p| {
            let len = doc.rope.line_len(p.line);
            crate::wrap::row_end(p.row, cols, len) - crate::wrap::row_start(p.row, cols)
        })
        .max()
        .unwrap_or(0);
    let rtl_pad = if opts.rtl {
        ((rect.width() - gutter_w) - longest_row as f32 * char_width).max(0.0)
    } else {
        0.0
    };
    let text_x = |col: usize| -> f32 {
        rect.left() + gutter_w + col as f32 * char_width - state.h_scroll + rtl_pad
    };
    let row_y = |i: usize| -> f32 { rect.top() + i as f32 * line_height };
    let caret_row = crate::wrap::row_of_col(caret_lc.col, cols);
    let caret_i = rows
        .iter()
        .position(|p| p.line == caret_lc.line && p.row == caret_row);

    if opts.highlight_current_line {
        if let Some(i) = caret_i {
            let band = Rect::from_min_max(
                Pos2::new(rect.left(), row_y(i)),
                Pos2::new(rect.right(), row_y(i) + line_height),
            );
            if opts.current_line_frame {
                // Notepad++'s "Frame": an outline around the line, one pixel of
                // it by default and up to six.
                let w = opts.current_line_frame_width.max(1) as f32;
                painter.rect_stroke(
                    band,
                    0.0,
                    Stroke::new(w, current_line),
                    egui::StrokeKind::Middle,
                );
            } else {
                painter.rect_filled(band, 0.0, current_line);
            }
        }
    }

    // Notepad++'s vertical edge: a rule at each column the user typed, so a
    // project with an 80-column limit can see the limit.
    if !opts.edge_columns.is_empty() {
        let edge = Stroke::new(1.0_f32, current_line);
        for c in &opts.edge_columns {
            let x = text_x(*c);
            if x > rect.left() + gutter_w && x < rect.right() {
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    edge,
                );
            }
        }
    }

    // Search > Mark: a tint across the whole marked line, painted under the
    // selection so a marked line stays visible while text on it is selected.
    if !doc.marks.is_empty() {
        let tint = Color32::from_rgba_unmultiplied(0x2f, 0x7d, 0xf6, 46);
        for (i, vp) in rows.iter().enumerate() {
            if !doc.marks.contains(&vp.line) {
                continue;
            }
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left(), row_y(i)),
                    Pos2::new(rect.right(), row_y(i) + line_height),
                ),
                0.0,
                tint,
            );
        }
    }

    // The rectangular (column) selection, drawn over the text background and
    // under the caret: one rectangle per visual row it touches, clipped to the
    // text that exists on that row.
    if let Some(b) = doc.block {
        let (lo, hi) = b.cols();
        let fill = Color32::from_rgba_unmultiplied(0x6f, 0x9f, 0xf6, 120);
        for (i, vp) in rows.iter().enumerate() {
            if !b.lines().contains(&vp.line) {
                continue;
            }
            let len = doc.rope.line_len(vp.line);
            let s = crate::wrap::row_start(vp.row, cols).min(len);
            let e = crate::wrap::row_end(vp.row, cols, len).min(len);
            let a = lo.max(s);
            let c = hi.min(e);
            if a >= c {
                continue;
            }
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(
                        rect.left() + gutter_w + (a - s) as f32 * char_width,
                        row_y(i),
                    ),
                    Pos2::new(
                        rect.left() + gutter_w + (c - s) as f32 * char_width,
                        row_y(i) + line_height,
                    ),
                ),
                0.0,
                fill,
            );
        }
    }

    // Indent guides: a faint vertical line at each indentation stop the line
    // reaches. Consecutive rows in the same block draw at the same x, so the
    // segments join into one continuous guide.
    if opts.indent_guides && opts.tab_width > 0 {
        let guide = text_color.gamma_multiply(0.22);
        for (i, vp) in rows.iter().enumerate() {
            let width = indent_of(doc, vp.line, opts.tab_width);
            let mut level = 1;
            while level * opts.tab_width <= width {
                let x = text_x(level * opts.tab_width);
                if x > rect.left() + gutter_w && x < rect.right() {
                    painter.line_segment(
                        [Pos2::new(x, row_y(i)), Pos2::new(x, row_y(i) + line_height)],
                        Stroke::new(1.0_f32, guide),
                    );
                }
                level += 1;
            }
        }
    }

    // The matching bracket, tinted at both ends.
    if opts.match_brackets {
        let key = (doc.rope.revision(), doc.caret);
        if state.bracket_key != key {
            state.bracket_key = key;
            state.bracket = bracket_pair(doc, doc.caret);
        }
        if let Some((a, b)) = state.bracket {
            let tint = text_color.gamma_multiply(0.28);
            for off in [a, b] {
                let lc = doc.rope.offset_to_line_col(off);
                let vrow = if cols == usize::MAX {
                    0
                } else {
                    crate::wrap::row_of_col(lc.col, cols)
                };
                let Some(i) = rows.iter().position(|p| p.line == lc.line && p.row == vrow) else {
                    continue;
                };
                let col_in_row = if cols == usize::MAX {
                    lc.col
                } else {
                    lc.col - crate::wrap::row_start(vrow, cols)
                };
                let x = text_x(col_in_row);
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x, row_y(i)),
                        Pos2::new(x + char_width, row_y(i) + line_height),
                    ),
                    0.0,
                    tint,
                );
            }
        }
    }

    // Selections: the primary and every extra caret, one rectangle per visual
    // row each of them touches.
    // Mark styles: the five token-highlight slots, painted behind the text and
    // behind the selection, so a highlighted word stays visible under a
    // selection and the slots never fight each other for attention.
    for slot in 0..macpad_core::mark_styles::SLOTS {
        let (sr, sg, sb) = macpad_core::mark_styles::COLOURS[slot];
        let tint = Color32::from_rgba_unmultiplied(sr, sg, sb, 78);
        for sel in doc.mark_styles.ranges(slot) {
            if sel.is_empty() {
                continue;
            }
            for (i, vp) in rows.iter().enumerate() {
                let ls = doc.rope.line_start(vp.line).unwrap_or(0);
                let le = doc.rope.line_end(vp.line).unwrap_or(ls);
                let len = doc.rope.line_len(vp.line);
                let s = crate::wrap::row_start(vp.row, cols).min(len);
                let e = crate::wrap::row_end(vp.row, cols, len).min(len);
                let a = sel.start.max(ls);
                let b = sel.end.min(le + 1);
                if a >= b {
                    continue;
                }
                let ca = a.saturating_sub(ls).max(s);
                let cb = (b - ls).min(e);
                if ca >= cb {
                    continue;
                }
                let x0 = text_x(ca).clamp(rect.left() + gutter_w, rect.right());
                let x1 = text_x(cb).clamp(rect.left() + gutter_w, rect.right());
                if x1 > x0 {
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(x0, row_y(i)),
                            Pos2::new(x1, row_y(i) + line_height),
                        ),
                        0.0,
                        tint,
                    );
                }
            }
        }
    }

    // Notepad++'s tag match highlighting: with the caret inside a tag, the tag
    // and its partner are tinted. Painted after the mark styles and before the
    // selection, so the pair reads as a pair and the selection stays visible.
    if opts.tag_match_hilite {
        if let Some((a, b)) = matching_tag(doc, doc.caret) {
            let tint = Color32::from_rgba_unmultiplied(0x3d, 0x8a, 0xff, 92);
            for (lo, hi) in [(a, a + 1), (b, b + 1)] {
                for (i, vp) in rows.iter().enumerate() {
                    let ls = doc.rope.line_start(vp.line).unwrap_or(0);
                    let le = doc.rope.line_end(vp.line).unwrap_or(ls);
                    if hi <= ls || lo > le {
                        continue;
                    }
                    let x0 = text_x(lo.max(ls)).clamp(rect.left() + gutter_w, rect.right());
                    let x1 = text_x(hi.min(le + 1)).clamp(rect.left() + gutter_w, rect.right());
                    if x1 > x0 {
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(x0, row_y(i)),
                                Pos2::new(x1, row_y(i) + line_height),
                            ),
                            0.0,
                            tint,
                        );
                    }
                }
            }
        }
    }

    for sel in doc.all_ranges() {
        if sel.is_empty() {
            continue;
        }
        for (i, vp) in rows.iter().enumerate() {
            let ls = doc.rope.line_start(vp.line).unwrap_or(0);
            let le = doc.rope.line_end(vp.line).unwrap_or(ls);
            let len = doc.rope.line_len(vp.line);
            let s = crate::wrap::row_start(vp.row, cols).min(len);
            let e = crate::wrap::row_end(vp.row, cols, len).min(len);
            let a = sel.start.max(ls);
            let b = sel.end.min(le + 1);
            if a >= b {
                continue;
            }
            let ca = a.saturating_sub(ls).max(s);
            let cb = (b - ls).min(e);
            if ca >= cb {
                continue;
            }
            let x0 = text_x(ca).clamp(rect.left() + gutter_w, rect.right());
            let x1 = text_x(cb).clamp(rect.left() + gutter_w, rect.right());
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x0, row_y(i)),
                        Pos2::new(x1, row_y(i) + line_height),
                    ),
                    0.0,
                    sel_fill,
                );
            }
        }
    }

    // Text: one style run at a time, over the visual rows the window shows.
    // The ranges are recomputed here so selected text can take the selection
    // colour at the primary caret and at every extra one.
    let sels = doc.all_ranges();
    let view_cols = ((rect.width() - gutter_w) / char_width).ceil() as usize + 2;
    for (i, vp) in rows.iter().enumerate() {
        let Some(raw) = doc.rope.line_str(vp.line) else {
            continue;
        };
        let expanded = expand_tabs(&raw, opts.tab_width);
        let chars: Vec<char> = expanded.chars().collect();
        let len = chars.len();
        let s = crate::wrap::row_start(vp.row, cols).min(len);
        let e = crate::wrap::row_end(vp.row, cols, len).min(len);
        let (sc, ec) = if cols == usize::MAX {
            let st = ((state.h_scroll / char_width).floor() as usize).min(len);
            (st, (st + view_cols).min(len))
        } else {
            (s, e)
        };
        if sc >= ec {
            continue;
        }
        let line_start = doc.rope.line_start(vp.line).unwrap_or(0);
        let in_selection = |a: usize, b: usize| -> bool {
            sels.iter()
                .any(|r| !r.is_empty() && (line_start + a) < r.end && (line_start + b) > r.start)
        };
        let mut job = LayoutJob::default();
        let runs = state.syntax.get(vp.line).filter(|r| !r.is_empty());
        if let Some(runs) = runs {
            for r in runs {
                let a = r.start.max(sc);
                let b = r.end.min(ec);
                if a >= b {
                    continue;
                }
                let text: String = chars[a..b].iter().collect();
                let color = if in_selection(a, b) {
                    sel_text
                } else {
                    Color32::from_rgb(r.fg[0], r.fg[1], r.fg[2])
                };
                // A style can name its own font, the Style Configurator's font
                // and size columns. Inheriting the editor's monospace is the
                // common case, so the name is only consulted when it is set.
                let run_font = if r.font_size > 0 || !r.font_name().is_empty() {
                    let fam = r.font_name();
                    if fam.is_empty() {
                        FontId::monospace(f32::from(r.font_size))
                    } else {
                        FontId::new(f32::from(r.font_size), egui::FontFamily::Name(fam.into()))
                    }
                } else {
                    font_id.clone()
                };
                job.append(&text, 0.0, TextFormat::simple(run_font, color));
            }
        } else {
            let text: String = chars[sc..ec].iter().collect();
            let color = if in_selection(sc, ec) {
                sel_text
            } else {
                text_color
            };
            job.append(&text, 0.0, TextFormat::simple(font_id.clone(), color));
        }
        if job.is_empty() {
            continue;
        }
        let galley = ui.fonts(|f| f.layout_job(job));
        let x = if cols == usize::MAX {
            text_x(sc)
        } else {
            text_x(0)
        };
        painter.galley(Pos2::new(x, row_y(i)), galley, text_color);
    }

    // Notepad++'s Show Wrap Symbol: a marker at the right edge of every row that
    // continues onto the next, so a wrapped paragraph reads as one line rather
    // than several short ones. Only meaningful when wrapping is on.
    if opts.wrap_symbol && opts.wrap && cols != usize::MAX {
        let sym = Color32::from_rgb(120, 120, 132);
        for (i, vp) in rows.iter().enumerate() {
            let len = doc.rope.line_len(vp.line);
            let ends_here = crate::wrap::row_end(vp.row, cols, len) >= len;
            if ends_here {
                continue;
            }
            let x = (rect.right() - char_width * 0.6).max(rect.left() + gutter_w);
            painter.text(
                Pos2::new(x, row_y(i) + line_height * 0.5),
                egui::Align2::RIGHT_CENTER,
                "\u{21b5}",
                egui::FontId::proportional(opts.font_size),
                sym,
            );
            let _ = i;
        }
    }

    // Notepad++'s View > Show Symbol.
    //
    // The marks are drawn from the text, not from the galley's glyphs: a `Glyph`
    // in egui 0.32 carries a position and a glyph id, and the glyph id cannot be
    // mapped back to a character. The buffer font is monospace, so a character's
    // x is `text_x(column)` and that is exact.
    if opts.show_space_tab || opts.show_eol || opts.show_control || opts.show_unicode_eol {
        let mark = Color32::from_rgb(120, 120, 132);
        let mfont = egui::FontId::proportional(opts.font_size);
        for (i, vp) in rows.iter().enumerate() {
            let Some(line) = doc.rope.line_str(vp.line) else {
                continue;
            };
            let y = row_y(i) + line_height * 0.5;
            let start = crate::wrap::row_start(vp.row, cols);
            let stop = crate::wrap::row_end(vp.row, cols, doc.rope.line_len(vp.line));
            for (col, ch) in (start..).zip(line.chars().skip(start)) {
                if col >= stop {
                    break;
                }
                let x = text_x(col);
                if opts.show_space_tab && ch == ' ' {
                    painter.text(
                        Pos2::new(x + char_width * 0.5, y),
                        egui::Align2::CENTER_CENTER,
                        "\u{00b7}",
                        mfont.clone(),
                        mark,
                    );
                }
                if opts.show_space_tab && ch == '\t' {
                    // A tab runs to the next stop, so the arrow is centred over
                    // the space it occupies, not over one column.
                    let w = opts.tab_width.max(1) - (col % opts.tab_width.max(1));
                    painter.text(
                        Pos2::new(x + w as f32 * char_width * 0.5, y),
                        egui::Align2::CENTER_CENTER,
                        "\u{2192}",
                        mfont.clone(),
                        mark,
                    );
                }
                // A C0 control character is invisible in every font, so a file
                // with a stray NUL in the middle looks untouched.
                if opts.show_control && (ch as u32) < 0x20 && ch != '\t' {
                    painter.text(
                        Pos2::new(x, y),
                        egui::Align2::LEFT_CENTER,
                        control_picture(ch),
                        mfont.clone(),
                        mark,
                    );
                }
                if opts.show_unicode_eol {
                    let pic = match ch {
                        '\u{2028}' => Some("LSEP"),
                        '\u{2029}' => Some("PSEP"),
                        '\u{00a0}' => Some("NBSP"),
                        _ => None,
                    };
                    if let Some(pic) = pic {
                        painter.text(
                            Pos2::new(x, y),
                            egui::Align2::LEFT_CENTER,
                            pic,
                            mfont.clone(),
                            mark,
                        );
                    }
                }
            }
            if opts.show_eol {
                // Only on the row where the line actually ends: a wrapped line
                // has no end to mark in the middle of it.
                if stop >= doc.rope.line_len(vp.line) {
                    painter.text(
                        Pos2::new(text_x(stop), y),
                        egui::Align2::LEFT_CENTER,
                        "\u{00ac}",
                        mfont.clone(),
                        mark,
                    );
                }
            }
        }
    }

    // Gutter.
    if opts.show_line_numbers {
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left(), rect.top()),
                Pos2::new(rect.left() + gutter_w, rect.bottom()),
            ),
            0.0,
            gutter_bg,
        );
        for (i, vp) in rows.iter().enumerate() {
            // A wrapped line shows its number once, on its first row.
            if vp.row != 0 {
                continue;
            }
            let label = (vp.line + 1).to_string();
            let galley = ui.fonts(|f| f.layout(label, font_id.clone(), gutter_fg, f32::INFINITY));
            let x = rect.left() + gutter_w - galley.size().x - char_width * 0.6;
            painter.galley(Pos2::new(x, row_y(i)), galley, gutter_fg);
            if doc.bookmarks.contains(&vp.line) {
                painter.circle_filled(
                    Pos2::new(rect.left() + char_width * 0.6, row_y(i) + line_height * 0.5),
                    char_width * 0.28,
                    sel_fill,
                );
            }
            // Change history: a bar down the far edge of the margin, green for
            // a line added, yellow for a line modified, red at a deletion. It
            // sits at the very edge so it never collides with the bookmark dot,
            // the mark square or the fold triangle. Notepad++'s "Show in the
            // text" turns the bar off; the history is still tracked, so the
            // navigation commands keep working with the marks hidden.
            if opts.show_change_history {
                if let Some(kind) = doc.change_history.kind_at(vp.line) {
                    let col = match kind {
                        macpad_core::change_history::ChangeKind::Added => {
                            Color32::from_rgb(0x4e, 0xc9, 0x7a)
                        }
                        macpad_core::change_history::ChangeKind::Modified => {
                            Color32::from_rgb(0xe5, 0xc0, 0x5a)
                        }
                        macpad_core::change_history::ChangeKind::Deleted => {
                            Color32::from_rgb(0xe0, 0x6a, 0x60)
                        }
                    };
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(rect.left() + 1.0, row_y(i)),
                            egui::vec2(3.0, line_height),
                        ),
                        0.0,
                        col,
                    );
                }
            }
            // A fold marker: a triangle pointing down when the block is open,
            // right when it is closed. Clicking it folds and unfolds.
            if state.fold.foldable_at(vp.line) {
                let cy = row_y(i) + line_height * 0.5;
                let cx = rect.left() + char_width * 2.7;
                let s = char_width * 0.42;
                let pts = if state.fold.is_folded(vp.line) {
                    vec![
                        Pos2::new(cx - s * 0.5, cy - s),
                        Pos2::new(cx - s * 0.5, cy + s),
                        Pos2::new(cx + s * 0.9, cy),
                    ]
                } else {
                    vec![
                        Pos2::new(cx - s, cy - s * 0.5),
                        Pos2::new(cx + s, cy - s * 0.5),
                        Pos2::new(cx, cy + s * 0.9),
                    ]
                };
                painter.add(egui::epaint::Shape::convex_polygon(
                    pts,
                    gutter_fg,
                    egui::Stroke::NONE,
                ));
            }
            // A mark is a square, a bookmark a circle: the two sets are
            // independent, and a line can carry both.
            if doc.marks.contains(&vp.line) {
                let side = char_width * 0.34;
                painter.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(rect.left() + char_width * 1.6, row_y(i) + line_height * 0.5),
                        egui::Vec2::new(side, side),
                    ),
                    1.0,
                    Color32::from_rgb(0x2f, 0x7d, 0xf6),
                );
            }
        }
        painter.line_segment(
            [
                Pos2::new(rect.left() + gutter_w, rect.top()),
                Pos2::new(rect.left() + gutter_w, rect.bottom()),
            ],
            Stroke::new(1.0_f32, theme.window_fill),
        );
    }

    // Caret.
    if focused && state.blink_on {
        if let Some(i) = caret_i {
            let col_in_row = if cols == usize::MAX {
                caret_lc.col
            } else {
                caret_lc.col - crate::wrap::row_start(caret_row, cols)
            };
            let x = text_x(col_in_row).clamp(rect.left() + gutter_w, rect.right());
            let y = row_y(i);
            let w = opts.caret_width.max(1) as f32;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + w, y + line_height)),
                0.0,
                text_color,
            );
        }
        // The extra carets, drawn exactly like the primary one. Their
        // selections, if any, were painted by the selection loop above.
        for &(a, _b) in &doc.extra {
            let lc = doc.rope.offset_to_line_col(a);
            let vrow = if cols == usize::MAX {
                0
            } else {
                crate::wrap::row_of_col(lc.col, cols)
            };
            let Some(i) = rows.iter().position(|p| p.line == lc.line && p.row == vrow) else {
                continue;
            };
            let col_in_row = if cols == usize::MAX {
                lc.col
            } else {
                lc.col - crate::wrap::row_start(vrow, cols)
            };
            let x = text_x(col_in_row).clamp(rect.left() + gutter_w, rect.right());
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x, row_y(i)),
                    Pos2::new(x + 2.0, row_y(i) + line_height),
                ),
                0.0,
                text_color,
            );
        }
    }

    // The call tip, above the caret: the signature of the call the caret is
    // inside. An Area with real widgets, so it takes clicks.
    let (cx, cy) = match caret_i {
        Some(i) => {
            let col_in_row = if cols == usize::MAX {
                caret_lc.col
            } else {
                caret_lc.col - crate::wrap::row_start(caret_row, cols)
            };
            (
                text_x(col_in_row).clamp(rect.left() + gutter_w, rect.right()),
                row_y(i),
            )
        }
        None => (rect.left() + gutter_w, rect.top()),
    };
    if let Some(tip) = state.call_tip.clone() {
        egui::Area::new(egui::Id::new("macpad_call_tip"))
            .fixed_pos(egui::pos2(cx, (cy - line_height * 1.6).max(rect.top())))
            .order(egui::Order::Foreground)
            .show(&ctx.clone(), |ui| {
                let resp = ui.button(egui::RichText::new(tip.clone()).monospace().small());
                if resp.clicked() {
                    state.call_tip = None;
                }
            });
    }

    // The completion popup, below the caret.
    if let Some(c) = state.completion.clone() {
        let pos = egui::pos2(cx, cy + line_height);
        let mut pick: Option<usize> = None;
        egui::Area::new(egui::Id::new("macpad_completion"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(&ctx.clone(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(320.0);
                    for (n, item) in c.items.iter().enumerate() {
                        let sel = n == c.selected;
                        let btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new(item.clone())
                                    .monospace()
                                    .small()
                                    .strong(),
                            )
                            .min_size(egui::vec2(200.0, 0.0))
                            .fill(if sel {
                                ui.style().visuals.selection.bg_fill
                            } else {
                                egui::Color32::TRANSPARENT
                            }),
                        );
                        if btn.clicked() {
                            pick = Some(n);
                        }
                    }
                });
            });
        if let Some(n) = pick {
            if let Some(live) = state.completion.as_mut() {
                live.selected = n;
            }
        }
    }

    draw_vscroll(
        &painter,
        rect,
        state,
        doc.line_count(),
        view_rows,
        bar_color,
    );
    if !opts.wrap {
        draw_hscroll(&painter, rect, state, doc, char_width, bar_color);
    }

    auto_scroll(doc, state, rect, &metrics);
}

// ---- geometry ---------------------------------------------------------

/// The width of a line in characters, with tabs expanded: what wrap and the
/// caret math work in.
pub fn visual_len(doc: &Document, line: usize, tab_width: usize) -> usize {
    match doc.rope.line_str(line) {
        Some(raw) => expand_tabs(&raw, tab_width).chars().count(),
        None => 0,
    }
}

pub fn pos_to_offset(
    doc: &Document,
    rect: Rect,
    state: &EditorState,
    m: &Metrics,
    pos: Pos2,
) -> usize {
    let i = ((pos.y - rect.top()) / m.line_height).floor() as isize;
    let cols = m.wrap_cols;
    // Land on the visual row under the pointer, then on the column within it.
    let vp = if state.rows.is_empty() {
        crate::wrap::VPos {
            line: (state.top_line as isize + i).clamp(0, doc.line_count() as isize - 1) as usize,
            row: 0,
        }
    } else {
        let i = i.clamp(0, state.rows.len() as isize - 1) as usize;
        state.rows[i]
    };
    let raw = doc.rope.line_str(vp.line).unwrap_or_default();
    let len = expand_tabs(&raw, m.tab_width).chars().count();
    let row_start = crate::wrap::row_start(vp.row, cols).min(len);
    let mut col = ((pos.x - rect.left() - m.gutter_w + state.h_scroll) / m.char_width)
        .round()
        .max(0.0) as usize;
    if cols != usize::MAX {
        col = row_start + col.min(crate::wrap::row_end(vp.row, cols, len) - row_start);
    }
    doc.rope.line_col_to_offset(vp.line, col)
}

/// How a press at `off` continues the previous one: 1 starts a new sequence,
/// each press at the same spot within the double-click window adds one. A
/// single click places the caret, a double selects the word, a triple the line.
fn click_generation(prev: Option<(f64, usize)>, now: f64, off: usize, count: usize) -> usize {
    match prev {
        Some((t, o)) if now - t < 0.45 && o == off => count.saturating_add(1),
        _ => 1,
    }
}

fn expand_tabs(s: &str, tab_width: usize) -> String {
    if tab_width == 0 || !s.contains('\t') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut col = 0usize;
    for ch in s.chars() {
        if ch == '\t' {
            let pad = tab_width - (col % tab_width);
            for _ in 0..pad {
                out.push(' ');
            }
            col += pad;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

fn auto_scroll(doc: &Document, state: &mut EditorState, rect: Rect, m: &Metrics) {
    let lc = doc.rope.offset_to_line_col(doc.caret);
    let cols = m.wrap_cols;
    let len_of = |l: usize| visual_len(doc, l, m.tab_width);
    let caret = crate::wrap::VPos {
        line: lc.line,
        row: crate::wrap::row_of_col(lc.col, cols),
    };
    let top = crate::wrap::VPos {
        line: state.top_line,
        row: state.top_row,
    };
    if caret < top {
        state.top_line = caret.line;
        state.top_row = caret.row;
    } else {
        let win = crate::wrap::walk(top, doc.line_count(), cols, m.view_rows, len_of);
        if !win.contains(&caret) {
            // Below the window: pull it down so the caret is the last row.
            let mut p = caret;
            for _ in 0..m.view_rows.saturating_sub(1) {
                let up = crate::wrap::row_up(p, cols, len_of(p.line.saturating_sub(1)));
                if up == p {
                    break;
                }
                p = up;
            }
            state.top_line = p.line;
            state.top_row = p.row;
        }
    }
    if cols == usize::MAX {
        let x = lc.col as f32 * m.char_width;
        let visible = rect.width() - m.gutter_w;
        if x < state.h_scroll {
            state.h_scroll = x.max(0.0);
        } else if x > state.h_scroll + visible - m.char_width {
            state.h_scroll = x - visible + m.char_width;
        }
    }
}

// ---- keyboard ---------------------------------------------------------

/// A key press plus the geometry it needs, bundled so the handler takes a
/// readable number of arguments.
#[derive(Clone, Copy)]
struct KeyEvent<'a> {
    key: Key,
    mods: Modifiers,
    now: Instant,
    metrics: &'a Metrics,
    rect: Rect,
}

fn handle_key(
    doc: &mut Document,
    state: &mut EditorState,
    opts: &EditorOptions,
    cmds: &mut Vec<Command>,
    ev: &KeyEvent<'_>,
    keymap: &crate::keymap::Keymap,
) {
    let key = ev.key;
    let m = ev.mods;
    let now = ev.now;
    let metrics = ev.metrics;
    let rect = ev.rect;
    let cmd = m.ctrl || m.command;
    let shift = m.shift;

    // While the completion popup is open it owns these keys, so they are
    // handled before the keymap and before the motion table.
    if state.completion.is_some() {
        let accept = matches!(key, egui::Key::Tab | egui::Key::Enter);
        let dismiss = key == egui::Key::Escape;
        let next = key == egui::Key::ArrowDown;
        let prev = key == egui::Key::ArrowUp;
        if accept || dismiss || next || prev {
            let n = state
                .completion
                .as_ref()
                .map_or(0, |c| c.items.len().max(1));
            if next {
                if let Some(c) = state.completion.as_mut() {
                    c.selected = (c.selected + 1) % n;
                }
            } else if prev {
                if let Some(c) = state.completion.as_mut() {
                    c.selected = (c.selected + n - 1) % n;
                }
            } else if dismiss {
                state.completion = None;
            } else if accept {
                let pick = state
                    .completion
                    .as_ref()
                    .and_then(|c| c.items.get(c.selected).cloned());
                let (start, end) = state
                    .completion
                    .as_ref()
                    .map(|c| (c.start, c.end))
                    .unwrap_or((0, 0));
                state.completion = None;
                if let Some(word) = pick {
                    doc.set_selection(start, end);
                    doc.insert_text(&word, now);
                    state.target_col = doc.rope.offset_to_line_col(doc.caret).col;
                }
            }
            return;
        }
    }
    // Any other key closes the popup and the call tip, and falls through: the
    // user is typing, and the list follows the text.
    if !matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight) {
        state.completion = None;
    }

    // The user's bindings come first, for bare keys as much as for chords:
    // Notepad++ lets you bind F7, and a cleared built-in chord must swallow
    // the key rather than fall through to a caret motion.
    {
        let accel = crate::keymap::Accel::from_key(key, m);
        match keymap.get(&accel) {
            Some(bound) => {
                cmds.push(bound);
                return;
            }
            None => {
                if keymap.is_reserved(&accel) {
                    return;
                }
            }
        }
    }

    if cmd && !m.alt {
        match key {
            Key::A => return cmds.push(Command::SelectAll),
            Key::C => return cmds.push(Command::Copy),
            Key::X => return cmds.push(Command::Cut),
            Key::Z | Key::Y => {
                return cmds.push(if key == Key::Y && !shift {
                    Command::Redo
                } else {
                    Command::Undo
                });
            }
            Key::S => {
                return cmds.push(if shift {
                    Command::SaveAs
                } else {
                    Command::Save
                });
            }
            Key::O => return cmds.push(Command::Open),
            Key::N => return cmds.push(Command::New),
            Key::W => return cmds.push(Command::Close),
            Key::F => {
                return cmds.push(if shift {
                    Command::FindInFiles
                } else {
                    Command::Find
                });
            }
            Key::H => return cmds.push(Command::Replace),
            Key::G => return cmds.push(Command::GotoLine),
            Key::D => return cmds.push(Command::DuplicateLine),
            Key::L => return cmds.push(Command::DeleteLine),
            // Notepad++: Ctrl+M opens Mark, Ctrl+F2 toggles a bookmark.
            Key::M => return cmds.push(Command::MarkDialog),
            Key::F2 => return cmds.push(Command::ToggleBookmark),
            _ => {}
        }
    }

    if m.alt && !cmd {
        match key {
            Key::ArrowUp => return cmds.push(Command::MoveLineUp),
            Key::ArrowDown => return cmds.push(Command::MoveLineDown),
            _ => {}
        }
    }

    match key {
        Key::F3 => {
            return cmds.push(if shift {
                Command::FindPrev
            } else {
                Command::FindNext
            });
        }
        Key::F1 => {
            return cmds.push(if shift {
                Command::PrevMark
            } else {
                Command::NextMark
            });
        }
        Key::F2 => {
            return cmds.push(if shift {
                Command::PrevBookmark
            } else {
                Command::NextBookmark
            });
        }
        Key::PageUp if cmd => {
            state.top_line = state.top_line.saturating_sub(metrics.view_rows);
            return apply_motion(doc, state, Motion::PageUp, shift, metrics);
        }
        Key::PageDown if cmd => {
            state.top_line += metrics.view_rows;
            return apply_motion(doc, state, Motion::PageDown, shift, metrics);
        }
        Key::PageUp => {
            state.top_line = state.top_line.saturating_sub(metrics.view_rows);
            return apply_motion(doc, state, Motion::PageUp, shift, metrics);
        }
        Key::PageDown => {
            state.top_line = (state.top_line + metrics.view_rows).min(doc.line_count());
            return apply_motion(doc, state, Motion::PageDown, shift, metrics);
        }
        // Insert toggles overwrite, as it does everywhere on Windows.
        Key::Insert if !cmd && !m.alt && !shift => {
            state.overwrite = !state.overwrite;
            return;
        }
        // Split-view shortcuts, checked before the motion table so the arrow
        // keys are not also consumed as cursor moves.
        Key::ArrowRight if cmd && m.shift => {
            cmds.push(Command::SplitVertical);
            return;
        }
        Key::ArrowDown if cmd && m.shift => {
            cmds.push(Command::SplitHorizontal);
            return;
        }
        Key::ArrowRight if cmd && m.alt => {
            cmds.push(Command::MoveToOtherView);
            return;
        }
        Key::Tab if cmd && !shift => {
            cmds.push(Command::FocusOtherPane);
            return;
        }
        _ => {}
    }

    let motion = match key {
        Key::ArrowLeft if cmd => Some(Motion::WordLeft),
        Key::ArrowLeft => Some(Motion::CharLeft),
        Key::ArrowRight if cmd => Some(Motion::WordRight),
        Key::ArrowRight => Some(Motion::CharRight),
        Key::Home if cmd => Some(Motion::DocumentStart),
        Key::Home => Some(Motion::LineStart),
        Key::End if cmd => Some(Motion::DocumentEnd),
        Key::End => Some(Motion::LineEnd),
        Key::ArrowUp if cmd => Some(Motion::DocumentStart),
        Key::ArrowUp => Some(Motion::LineUp),
        Key::ArrowDown if cmd => Some(Motion::DocumentEnd),
        Key::ArrowDown => Some(Motion::LineDown),
        _ => None,
    };
    if let Some(motion) = motion {
        apply_motion(doc, state, motion, shift, metrics);
        auto_scroll(doc, state, rect, metrics);
        return;
    }

    if doc.read_only {
        return;
    }
    match key {
        Key::Enter => {
            let indent = leading_whitespace(doc, doc.caret);
            let mut text = String::from("\n");
            text.push_str(&indent);
            doc.insert_text(&text, now);
            state.typed.push(text.clone());
            state.target_col = doc.rope.offset_to_line_col(doc.caret).col;
        }
        Key::Backspace => doc.backspace(now),
        Key::Delete => doc.delete_forward(now),
        Key::Tab => {
            if shift {
                doc.outdent(opts.tab_width, now);
            } else {
                doc.indent(now);
            }
        }
        _ => {}
    }
    auto_scroll(doc, state, rect, metrics);
}

fn apply_motion(
    doc: &mut Document,
    state: &mut EditorState,
    motion: Motion,
    extend: bool,
    metrics: &Metrics,
) {
    let from = if extend { doc.caret } else { caret_edge(doc) };
    let cols = metrics.wrap_cols;
    let lc = doc.rope.offset_to_line_col(from);
    let to = match motion {
        Motion::CharLeft => from.saturating_sub(1),
        Motion::CharRight => (from + 1).min(doc.len()),
        Motion::WordLeft => word_backward(doc, from, &metrics.word_chars[..metrics.word_chars_len]),
        Motion::WordRight => word_forward(doc, from, &metrics.word_chars[..metrics.word_chars_len]),
        // Home and End mean the start and end of the visual row when a line is
        // wrapped, so a row in the middle of a long line is reachable.
        Motion::LineStart => {
            let row = crate::wrap::row_of_col(lc.col, cols);
            let len = doc.rope.line_len(lc.line);
            doc.rope
                .line_col_to_offset(lc.line, crate::wrap::row_start(row, cols).min(len))
        }
        Motion::LineEnd => {
            let row = crate::wrap::row_of_col(lc.col, cols);
            let len = doc.rope.line_len(lc.line);
            doc.rope
                .line_col_to_offset(lc.line, crate::wrap::row_end(row, cols, len))
        }
        Motion::DocumentStart => 0,
        Motion::DocumentEnd => doc.len(),
        Motion::PageUp => visual_move(doc, state, lc, -(metrics.view_rows as isize), metrics),
        Motion::PageDown => visual_move(doc, state, lc, metrics.view_rows as isize, metrics),
        Motion::LineUp => visual_move(doc, state, lc, -1, metrics),
        Motion::LineDown => visual_move(doc, state, lc, 1, metrics),
    };
    if extend {
        doc.caret = to;
    } else {
        doc.set_caret(to);
    }
    // `visual_move` already applied the preferred column, clamped into the row
    // it landed on; the document jumps keep the old behaviour.
    let plain_vertical = matches!(motion, Motion::DocumentStart | Motion::DocumentEnd);
    let lc2 = doc.rope.offset_to_line_col(doc.caret);
    if plain_vertical {
        let off = doc.rope.line_col_to_offset(lc2.line, state.target_col);
        doc.caret = off;
    } else if !matches!(
        motion,
        Motion::LineUp | Motion::LineDown | Motion::PageUp | Motion::PageDown
    ) {
        state.target_col = lc2.col;
    }
}

/// Move by visual rows, then land on the preferred column within the row.
/// With wrap off this is exactly a move by document lines.
fn visual_move(
    doc: &Document,
    state: &mut EditorState,
    lc: macpad_core::LineCol,
    delta: isize,
    metrics: &Metrics,
) -> usize {
    let cols = metrics.wrap_cols;
    let len_of = |l: usize| visual_len(doc, l, metrics.tab_width);
    let mut p = crate::wrap::VPos {
        line: lc.line,
        row: crate::wrap::row_of_col(lc.col, cols),
    };
    for _ in 0..delta.abs() {
        p = if delta < 0 {
            crate::wrap::row_up(p, cols, len_of(p.line.saturating_sub(1)))
        } else {
            crate::wrap::row_down(p, cols, len_of(p.line), doc.line_count())
        };
    }
    let len = len_of(p.line);
    let start = crate::wrap::row_start(p.row, cols).min(len);
    let col = crate::wrap::clamp_col_to_row(start + state.target_col, p.row, cols, len);
    doc.rope.line_col_to_offset(p.line, col)
}

/// Where motion starts: the near end of a selection, so Shift+arrows extend
/// and plain arrows collapse to that end first.
fn caret_edge(doc: &Document) -> usize {
    match doc.selection() {
        Some(r) => {
            if doc.caret >= doc.anchor {
                r.start
            } else {
                r.end
            }
        }
        None => doc.caret,
    }
}

/// Notepad++'s Delimiter page lets the user name extra characters that count as
/// part of a word, so Ctrl+arrow and double-click stop where the user says a word
/// ends, not where ASCII does. The list is stored as the raw characters the user
/// typed, so `.` `+` and `-` are all legal entries.
fn is_word_char(c: char, extra: &[char]) -> bool {
    c.is_alphanumeric() || c == '_' || extra.contains(&c)
}

fn word_forward(doc: &Document, off: usize, extra: &[char]) -> usize {
    let len = doc.len();
    let is_word = |c: char| is_word_char(c, extra);
    let mut i = off;
    while i < len && !is_word(doc.rope.char_at(i).unwrap_or(' ')) {
        i += 1;
    }
    while i < len && is_word(doc.rope.char_at(i).unwrap_or(' ')) {
        i += 1;
    }
    if i == off {
        i = (i + 1).min(len);
    }
    i
}

fn word_backward(doc: &Document, off: usize, extra: &[char]) -> usize {
    if off == 0 {
        return 0;
    }
    let is_word = |c: char| is_word_char(c, extra);
    let mut i = off;
    while i > 0 && !is_word(doc.rope.char_at(i - 1).unwrap_or(' ')) {
        i -= 1;
    }
    while i > 0 && is_word(doc.rope.char_at(i - 1).unwrap_or(' ')) {
        i -= 1;
    }
    if i == off {
        i = i.saturating_sub(1);
    }
    i
}

fn leading_whitespace(doc: &Document, off: usize) -> String {
    let line = doc.rope.offset_to_line_col(off).line;
    let text = doc
        .rope
        .line_str(line)
        .map(|s| s.into_owned())
        .unwrap_or_default();
    text.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

// ---- scrollbars -------------------------------------------------------

fn draw_vscroll(
    painter: &egui::Painter,
    rect: Rect,
    state: &EditorState,
    total: usize,
    visible: usize,
    color: egui::Color32,
) {
    if total <= visible {
        return;
    }
    let track_w = 8.0;
    let track = Rect::from_min_max(
        Pos2::new(rect.right() - track_w, rect.top()),
        Pos2::new(rect.right(), rect.bottom()),
    );
    let frac = visible as f32 / total as f32;
    let thumb_h = (track.height() * frac).max(24.0);
    let max_top = (total - visible) as f32;
    let t = if max_top > 0.0 {
        (state.top_line as f32 / max_top).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let y0 = track.top() + (track.height() - thumb_h) * t;
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(track.left(), y0),
            Pos2::new(track.right(), y0 + thumb_h),
        ),
        2.0,
        color,
    );
}

fn draw_hscroll(
    painter: &egui::Painter,
    rect: Rect,
    state: &EditorState,
    doc: &Document,
    char_width: f32,
    color: egui::Color32,
) {
    let content_w = max_line_cols(doc) as f32 * char_width;
    let view_w = rect.width();
    if content_w <= view_w {
        return;
    }
    let track_h = 8.0;
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - track_h),
        Pos2::new(rect.right(), rect.bottom()),
    );
    let frac = (view_w / content_w).min(1.0);
    let thumb_w = (track.width() * frac).max(24.0);
    let max_scroll = (content_w - view_w).max(0.0);
    let t = if max_scroll > 0.0 {
        (state.h_scroll / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let x0 = track.left() + (track.width() - thumb_w) * t;
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(x0, track.top()),
            Pos2::new(x0 + thumb_w, track.bottom()),
        ),
        2.0,
        color,
    );
}

fn max_line_cols(doc: &Document) -> usize {
    // Sampling keeps the scrollbar cheap on huge files; the exact maximum is
    // only needed for pixel-perfect scrolling at the far right.
    let count = doc.line_count();
    let mut max = 0usize;
    let step = (count / 4096).max(1);
    let mut line = 0usize;
    while line < count {
        max = max.max(doc.rope.line_len(line));
        line += step;
    }
    max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_expand_to_tab_stops() {
        assert_eq!(expand_tabs("\tx", 4), "    x");
        assert_eq!(expand_tabs("ab\tc", 4), "ab  c");
        assert_eq!(expand_tabs("abc\t", 2), "abc ");
        assert_eq!(expand_tabs("no tabs", 4), "no tabs");
    }

    #[test]
    fn word_motion_boundaries() {
        let mut doc = Document::new();
        doc.rope = macpad_core::Rope::from_text("foo_bar baz\nqux");
        assert_eq!(word_forward(&doc, 0, &[]), 7);
        assert_eq!(word_forward(&doc, 8, &[]), 11);
        assert_eq!(word_backward(&doc, 11, &[]), 8);
        assert_eq!(word_backward(&doc, 7, &[]), 0);
    }

    #[test]
    fn caret_edge_picks_the_near_end() {
        let mut doc = Document::new();
        doc.rope = macpad_core::Rope::from_text("0123456789");
        doc.set_selection(2, 6);
        assert_eq!(caret_edge(&doc), 2);
        doc.caret = 2;
        doc.anchor = 6;
        assert_eq!(caret_edge(&doc), 6);
    }

    #[test]
    fn click_presses_count_up_only_within_the_window_and_at_one_spot() {
        assert_eq!(click_generation(None, 1.0, 5, 0), 1);
        assert_eq!(click_generation(Some((1.0, 5)), 1.2, 5, 1), 2);
        assert_eq!(click_generation(Some((1.2, 5)), 1.4, 5, 2), 3);
        // Just inside the window, and just past it.
        assert_eq!(click_generation(Some((1.0, 5)), 1.44, 5, 1), 2);
        assert_eq!(click_generation(Some((1.0, 5)), 1.46, 5, 1), 1);
        // Same instant, different character: a caret move, not a word select.
        assert_eq!(click_generation(Some((1.0, 5)), 1.05, 9, 1), 1);
    }
}

#[cfg(test)]
mod symbol_tests {
    use super::control_picture;

    #[test]
    fn every_c0_control_has_a_picture_that_is_not_invisible() {
        // The point of the feature is that a control character becomes visible.
        // A picture that is empty, or that is the control character itself, is
        // the bug the feature exists to fix.
        for c in 0u32..0x20 {
            let ch = char::from_u32(c).unwrap();
            let pic = control_picture(ch);
            assert!(!pic.is_empty(), "control 0x{c:02X} has no picture");
            assert!(
                pic.chars()
                    .all(|x| x.is_ascii_uppercase() || x.is_ascii_digit()),
                "picture for 0x{c:02X} is {pic:?}, expected ASCII letters and digits"
            );
            assert!(
                pic.len() <= 4,
                "picture for 0x{c:02X} is {pic:?}, too wide for one column"
            );
        }
        assert_eq!(control_picture('\0'), "NUL");
        assert_eq!(control_picture(0x1bu8 as char), "ESC");
        assert_eq!(control_picture(0x07u8 as char), "BEL");
    }
}

// Notepad++'s tag match highlighting: with the caret inside a tag, the tag's
// partner is found and both are tinted. Returns the two character ranges, or
// None when the caret is not on a tag, when the tag is self-closing, or when no
// partner exists. The scan is a plain text matcher over the buffer: it pairs
// `<name` with `</name>` and ignores attributes, which is what the feature has
// to do to be useful in the languages people actually write - HTML, XML, SVG.
// It is deliberately not a parser, because a parser that rejects malformed
// input would highlight nothing on the files where the feature is wanted most.
pub fn matching_tag(doc: &Document, caret: usize) -> Option<(usize, usize)> {
    let text = doc.rope.to_string();
    if text.len() < 3 || caret > text.len() {
        return None;
    }
    // Find the tag the caret is inside: scan back to the nearest `<` and forward
    // to the matching `>`.
    let start = text[..caret].rfind('<')?;
    let end = text[caret..].find('>').map(|d| caret + d)?;
    let inner = &text[start + 1..end];
    // The tag's name: the letters up to the first space, `/` or `!`.
    let is_open = !inner.starts_with('/');
    let name_start = if is_open { 0 } else { 1 };
    let name: String = inner[name_start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':' || *c == '_')
        .collect();
    if name.is_empty() {
        return None;
    }
    // A self-closing tag has no partner.
    if inner.ends_with('/') {
        return None;
    }
    if is_open {
        let close = format!("</{name}");
        let at = text[end..].find(&close).map(|d| end + d)?;
        Some((start, at))
    } else {
        let open = format!("<{name}");
        let at = text[..start].rfind(&open)?;
        Some((at, start))
    }
}

#[cfg(test)]
mod tag_tests {
    use super::matching_tag;
    use macpad_core::document::Document;

    fn doc(text: &str) -> Document {
        let mut d = Document::new();
        d.rope = macpad_core::Rope::from_text(text);
        d
    }

    #[test]
    fn an_open_tag_finds_its_closing_partner() {
        let d = doc("<div class=\"a\"><p>hi</p></div>");
        // Caret inside the opening <div.
        let (a, b) = matching_tag(&d, 2).expect("a pair");
        assert_eq!(a, 0);
        assert_eq!(&d.rope.to_string()[b..b + 5], "</div");
    }

    #[test]
    fn a_closing_tag_finds_its_opening_partner() {
        let d = doc("<div>hi</div>");
        let (a, b) = matching_tag(&d, 10).expect("a pair");
        // The caret is inside `</div>`; the opening tag's `<` is at 0, and the
        // closing tag's `<` is at 7.
        assert_eq!(a, 0);
        assert_eq!(b, 7);
    }

    #[test]
    fn nested_tags_pair_with_their_own_partner() {
        let d = doc("<a><b>x</b></a>");
        let (a, b) = matching_tag(&d, 2).expect("a pair");
        assert_eq!(a, 0);
        assert_eq!(&d.rope.to_string()[b..b + 4], "</a>");
    }

    #[test]
    fn a_self_closing_tag_has_no_partner() {
        let d = doc("<br/>text");
        assert!(matching_tag(&d, 2).is_none());
    }

    #[test]
    fn text_with_no_tag_returns_nothing() {
        let d = doc("just words, no markup at all");
        assert!(matching_tag(&d, 5).is_none());
    }

    #[test]
    fn an_unpaired_tag_returns_nothing() {
        let d = doc("<div>no closing tag here");
        assert!(matching_tag(&d, 2).is_none());
    }
}
