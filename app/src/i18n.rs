// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Localization: a key → string table with English built in and locale files
//! loaded from disk.
//!
//! Notepad++ ships a `localization\` folder of XML dictionaries. MacPad++ uses
//! the same idea with JSON files: `{ "lang": "de", "strings": { ... } }`,
//! loaded from `%APPDATA%\MacPad++\localization` (macOS:
//! `~/Library/Application Support/MacPad++/localization`) and from a
//! `localization` folder next to the executable. Any key a locale is missing
//! falls back to English, so a partial translation is always usable.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use serde::Deserialize;

/// Shape of a locale file.
#[derive(Clone, Debug, Deserialize)]
pub struct LocaleFile {
    pub lang: String,
    #[serde(default)]
    pub strings: HashMap<String, String>,
}

/// The English text for a key, straight from the built-in table. `Display` for
/// a command uses this so a command's name is stable in English no matter what
/// language the UI is in — the shortcuts file and the mapper's `{cmd}` text.
pub fn english_text(key: &str) -> Option<&'static str> {
    ENGLISH.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// One language's strings, with English underneath as a fallback.
#[derive(Clone, Debug, Default)]
pub struct Translator {
    lang: String,
    strings: HashMap<String, String>,
}

impl Translator {
    pub fn english() -> Self {
        Self {
            lang: "en".into(),
            strings: ENGLISH
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// English plus one locale file; keys the locale lacks keep English.
    pub fn with_locale(locale: &LocaleFile) -> Self {
        let mut strings: HashMap<String, String> = ENGLISH
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        for (k, v) in &locale.strings {
            // A locale that carries a key with an empty value is a translator who
            // has not reached that string yet, not a request to show nothing.
            // Without this guard the label renders as a hole: the shipped fr and
            // zh files each have 201 empty values, which is 201 blank menu items
            // for a French user and 201 for a Chinese one. Falling back to English
            // is a visible gap in a translation; an empty string is a broken
            // program, and it is the one nobody notices until a screenshot.
            if v.trim().is_empty() {
                continue;
            }
            strings.insert(k.clone(), v.clone());
        }
        Self {
            lang: locale.lang.clone(),
            strings,
        }
    }

    /// Look a key up. Returns the key itself when nothing matches, which makes
    /// a missing translation visible instead of blank.
    pub fn tr(&self, key: &str) -> String {
        match self.strings.get(key) {
            Some(s) => s.clone(),
            None => key.to_string(),
        }
    }

    /// True when `n` takes the plural form in this language.
    ///
    /// The rule is per language, not universal: English and German pluralise on
    /// anything but 1, French counts 0 as singular ("0 fichiers" is "0 fichier"),
    /// and Chinese has no plural form at all — a translator there writes no marker
    /// and this never runs.
    pub fn is_plural(&self, n: i64) -> bool {
        let n = n.abs();
        match self.lang.as_str() {
            "fr" => n > 1,
            "zh" | "zh-CN" | "zh-TW" | "ja" | "ko" => false,
            _ => n != 1,
        }
    }

    /// Expand `{name?s}` plural markers against the arguments.
    ///
    /// The suffix is written by the translator, not derived, because it cannot be
    /// derived: English "line"/"lines" is a suffix `s`, "match"/"matches" is `es`,
    /// German "Zeile"/"Zeilen" is `n` and "Datei"/"Dateien" is `en`, and Chinese
    /// has no ending at all. Only the string's author knows which word needs what.
    ///
    /// A marker is plural-aware only when its argument parses as a number; a
    /// non-numeric argument leaves the marker untouched, so a typo shows up as the
    /// literal text rather than silently vanishing.
    fn expand_plurals(&self, mut out: String, args: &[(&str, &str)]) -> String {
        for (name, value) in args {
            let Ok(n) = value.parse::<i64>() else {
                continue;
            };
            let plural = self.is_plural(n);
            let marker = format!("{{{name}?");
            let mut result = String::new();
            // Split on `{name?` and keep the suffix only when the count is plural.
            while let Some(open) = out.find(&marker) {
                result.push_str(&out[..open]);
                match out[open + marker.len()..].find('}') {
                    Some(j) => {
                        let close = open + marker.len() + j;
                        if plural {
                            result.push_str(&out[open + marker.len()..close]);
                        }
                        out = out[close + 1..].to_string();
                    }
                    // An unterminated marker is left exactly as written, so a
                    // broken string shows up on screen instead of vanishing.
                    None => {
                        result.push_str(&out[open..]);
                        out = String::new();
                    }
                }
            }
            result.push_str(&out);
            out = result;
        }
        out
    }

    /// Look up and substitute `{name}` placeholders.
    pub fn trf(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut out = self.tr(key);
        out = self.expand_plurals(out, args);
        for (name, value) in args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    /// Languages offered by the locale files in `dirs`, in file-name order.
    pub fn available(dirs: &[PathBuf]) -> Vec<String> {
        let mut langs = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !langs.iter().any(|l| l == stem) {
                        langs.push(stem.to_string());
                    }
                }
            }
        }
        langs.sort();
        langs
    }

    /// Load `lang` from the first directory that has it.
    pub fn load(lang: &str, dirs: &[PathBuf]) -> Option<Self> {
        if lang == "en" {
            return Some(Self::english());
        }
        for dir in dirs {
            let path = dir.join(format!("{lang}.json"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            match serde_json::from_str::<LocaleFile>(&text) {
                Ok(locale) => return Some(Self::with_locale(&locale)),
                Err(e) => {
                    eprintln!("MacPad++: ignoring {}: {e}", path.display());
                    return None;
                }
            }
        }
        None
    }
}

static CURRENT: OnceLock<RwLock<Translator>> = OnceLock::new();

fn slot() -> &'static RwLock<Translator> {
    CURRENT.get_or_init(|| RwLock::new(Translator::english()))
}

pub fn set_translator(translator: Translator) {
    *slot().write().expect("i18n lock poisoned") = translator;
}

pub fn language() -> String {
    slot()
        .read()
        .expect("i18n lock poisoned")
        .lang()
        .to_string()
}

/// Translate a key in the current language.
pub fn t(key: &str) -> String {
    slot().read().expect("i18n lock poisoned").tr(key)
}

/// Translate a key, returning `None` when it is not in the table. `t` falls back
/// to the key itself, which is right for the UI and useless for a test: a table
/// lookup that "succeeds" by echoing the key cannot tell a missing string from a
/// present one.
#[cfg(test)]
pub fn try_t(key: &str) -> Option<String> {
    let out = t(key);
    if out == key { None } else { Some(out) }
}

/// Translate and substitute `{name}` placeholders.
pub fn trf(key: &str, args: &[(&str, &str)]) -> String {
    slot().read().expect("i18n lock poisoned").trf(key, args)
}

/// Native names for the language picker.
pub fn language_name(code: &str) -> String {
    let name = match code {
        "en" => "English",
        "de" => "Deutsch",
        "fr" => "Français",
        "es" => "Español",
        "it" => "Italiano",
        "pt" => "Português",
        "nl" => "Nederlands",
        "pl" => "Polski",
        "ru" => "Русский",
        "uk" => "Українська",
        "tr" => "Türkçe",
        "zh-CN" => "简体中文",
        "zh-TW" => "繁體中文",
        "ja" => "日本語",
        "ko" => "한국어",
        "cs" => "Čeština",
        "hu" => "Magyar",
        "sv" => "Svenska",
        other => return other.to_string(),
    };
    name.to_string()
}

/// The dictionaries shipped in the source tree: `macpad/localization`.
pub fn shipped_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("localization"))
        .unwrap_or_else(|| PathBuf::from("localization"))
}

/// Directories searched for locale files: the user's config folder, next to
/// the executable, and the source tree during development.
pub fn locale_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    dirs.push(crate::settings::Settings::config_dir().join("localization"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("localization"));
            // macOS bundle: Contents/MacOS/macpad -> Contents/Resources/localization
            if let Some(resources) = dir
                .parent()
                .map(|p| p.join("Resources").join("localization"))
            {
                dirs.push(resources);
            }
        }
    }
    dirs.push(shipped_dir());
    dirs
}

/// Every key the UI asks for, with its English text. Locales translate these.
const ENGLISH: &[(&str, &str)] = &[
    // Menus
    ("menu.file", "File"),
    ("menu.edit", "Edit"),
    ("menu.view", "View"),
    ("menu.language", "Language"),
    ("menu.encoding", "Encoding"),
    ("menu.search", "Search"),
    ("menu.settings", "Settings"),
    ("menu.window", "Window"),
    ("window.doc_list", "Document List"),
    ("window.dialog", "Windows…"),
    ("window.sort_by", "Sort By"),
    ("window.recent", "Recent Window"),
    ("window.activate", "Activate"),
    ("window.sorted", "Documents sorted."),
    ("window.sort_name_az", "Name A to Z"),
    ("window.sort_name_za", "Name Z to A"),
    ("window.sort_path_az", "Path A to Z"),
    ("window.sort_path_za", "Path Z to A"),
    ("window.sort_type_az", "Type A to Z"),
    ("window.sort_type_za", "Type Z to A"),
    ("window.sort_size_asc", "Content Length Ascending"),
    ("window.sort_size_desc", "Content Length Descending"),
    ("window.sort_date_asc", "Modified Time Ascending"),
    ("window.sort_date_desc", "Modified Time Descending"),
    ("menu.help", "?"),
    ("file.new", "New"),
    ("file.open", "Open..."),
    ("file.open_recent", "Open Recent"),
    ("file.save", "Save"),
    ("file.save_as", "Save As..."),
    ("file.save_all", "Save All"),
    ("file.reload", "Reload from Disk"),
    ("dlg.disk_title", "File changed on disk"),
    (
        "dlg.disk_body",
        "{name} was changed by another program. Reload it and lose your edits?",
    ),
    ("dlg.reload", "Reload"),
    ("dlg.keep", "Keep my edits"),
    ("msg.reloaded", "Reloaded {n} file{n?s} changed on disk"),
    ("msg.reload_failed", "Could not reload: {error}"),
    ("msg.reload_no_path", "Nothing to reload: no file yet"),
    ("file.close", "Close"),
    ("file.exit", "Exit"),
    ("file.untitled", "Untitled"),
    ("edit.undo", "Undo"),
    ("edit.join_lines", "Join Lines"),
    ("edit.split_lines", "Split Lines"),
    ("edit.transpose_lines", "Transpose Lines"),
    ("edit.blank_above", "Insert Empty Line Above"),
    ("edit.blank_below", "Insert Empty Line Below"),
    ("edit.trim_trailing", "Trim Trailing Space"),
    ("edit.trim_leading", "Trim Leading Space"),
    ("edit.trim_both", "Trim Leading and Trailing Space"),
    ("edit.trim_all", "Trim both and EOL to Space"),
    ("edit.eol_to_space", "EOL to Space"),
    ("edit.tab_to_space", "TAB to Space"),
    ("edit.space_to_tab_all", "Space to TAB (All)"),
    ("edit.space_to_tab_leading", "Space to TAB (Leading)"),
    ("edit.remove_empty", "Remove Empty Lines"),
    (
        "edit.remove_empty_blank",
        "Remove Empty Lines (Containing Blank Characters)",
    ),
    (
        "edit.sort_lex_asc",
        "Sort Lines Lexicographically Ascending",
    ),
    (
        "edit.sort_lex_desc",
        "Sort Lines Lexicographically Descending",
    ),
    (
        "edit.sort_caseless_asc",
        "Sort Lines Lexicographically Ascending (Case Insensitive)",
    ),
    (
        "edit.sort_locale_asc",
        "Sort Lines by Locale (Natural Order)",
    ),
    ("edit.sort_int_asc", "Sort Lines by Integer Ascending"),
    ("edit.sort_int_desc", "Sort Lines by Integer Descending"),
    (
        "edit.sort_dec_dot_asc",
        "Sort Lines by Decimal (Dot) Ascending",
    ),
    (
        "edit.sort_dec_comma_asc",
        "Sort Lines by Decimal (Comma) Ascending",
    ),
    ("edit.sort_length_asc", "Sort Lines by Length Ascending"),
    ("edit.sort_length_desc", "Sort Lines by Length Descending"),
    ("edit.sort_reverse", "Reverse the Order of Lines"),
    ("edit.sort_random", "Sort Lines Randomly"),
    (
        "edit.remove_consec_dupes",
        "Remove Consecutive Duplicate Lines",
    ),
    ("edit.remove_any_dupes", "Remove Duplicate Lines"),
    ("mark.title", "Mark"),
    ("mark.bookmark", "Bookmark line"),
    ("mark.all", "Mark All"),
    ("mark.inverse", "Inverse Marks"),
    ("mark.clear", "Clear All Marks"),
    ("mark.copy", "Copy Marked Lines"),
    ("mark.cut", "Cut Marked Lines"),
    ("mark.delete", "Delete Marked Lines"),
    ("mark.delete_unmarked", "Delete Unmarked Lines"),
    ("mark.marked_n", "{n} line{n?s} marked"),
    ("mark.cleared", "Marks cleared"),
    ("mark.deleted_n", "{n} line{n?s} deleted"),
    ("mark.copied_n", "{n} line{n?s} copied to the clipboard"),
    ("mark.cut_n", "{n} line{n?s} cut to the clipboard"),
    ("mark.none", "Nothing is marked"),
    ("search.mark", "Mark..."),
    ("search.next_mark", "Go to Next Marker"),
    ("search.prev_mark", "Go to Previous Marker"),
    ("search.clear_marks", "Clear All Marks"),
    ("search.copy_marked", "Copy Marked Lines"),
    ("search.cut_marked", "Cut Marked Lines"),
    ("search.delete_marked", "Delete Marked Lines"),
    ("search.delete_unmarked", "Delete Unmarked Lines"),
    ("search.inverse_marks", "Inverse Marks"),
    ("find.incremental", "Incremental search:"),
    ("find.incremental_menu", "Incremental Search"),
    ("find.close", "Close"),
    ("msg.no_match", "No match"),
    ("col.title", "Column Editor"),
    ("col.text", "Insert text:"),
    ("col.initial", "Initial:"),
    ("col.step", "Step:"),
    ("col.digits", "Digits:"),
    ("col.dec", "Decimal"),
    ("col.hex", "Hexadecimal"),
    ("col.octal", "Octal"),
    (
        "col.hint",
        "With no text, inserts a number series at the column of the selection.",
    ),
    ("col.ok", "OK"),
    ("col.inserted_n", "Inserted on {n} line{n?s}"),
    ("edit.column_editor", "Column Editor..."),
    ("menu.macro", "Macro"),
    ("macro.start", "Start Recording"),
    ("macro.stop", "Stop Recording"),
    ("macro.append", "Begin Recording on Current Macro"),
    ("macro.run", "Run a Macro"),
    ("macro.run_multiple", "Run a Multiple..."),
    ("macro.save", "Save Current Recorded Macro..."),
    ("macro.load", "Load a Macro..."),
    ("macro.delete", "Remove a Macro..."),
    ("macro.list", "Saved Macros"),
    ("macro.list_empty", "No macros saved yet."),
    ("macro.times", "Times to run:"),
    ("macro.name", "Name:"),
    (
        "macro.save_hint",
        "Saved to macros.json next to the settings.",
    ),
    ("macro.steps_n", "Current macro: {n} step{n?s}"),
    ("macro.recording", "Recording…"),
    ("macro.recorded_n", "Macro recorded: {n} step{n?s}"),
    ("macro.ran_n", "Ran the macro {n} time{n?s}"),
    ("macro.nothing", "Nothing is recorded yet."),
    ("macro.saved", "Saved macro “{n}”"),
    ("macro.loaded", "Loaded macro “{n}”"),
    ("view.toggle_fold", "Toggle Current Fold"),
    ("view.fold_all", "Fold All"),
    ("view.unfold_all", "Unfold All"),
    ("view.function_list", "Function List"),
    ("view.doc_map", "Document Map"),
    ("caret.below", "Add Caret Below"),
    ("caret.above", "Add Caret Above"),
    ("caret.select_all_matches", "Select All That Matches"),
    ("caret.added_n", "Added {n} caret{n?s}"),
    ("caret.no_below", "Nothing below to add a caret to."),
    ("caret.no_above", "Nothing above to add a caret to."),
    ("caret.matches_n", "{n} match{n?es} selected"),
    ("caret.no_more_matches", "No more matches."),
    ("run.title", "Run..."),
    ("run.command", "Run:"),
    ("run.run", "Run"),
    ("run.silently", "Run Silently"),
    ("run.save", "Save..."),
    ("run.saved", "Saved runs"),
    ("run.delete", "Delete"),
    ("run.history", "Recent"),
    ("run.name", "Name:"),
    (
        "run.hint",
        "Variables: $(FULL_CURRENT_PATH) $(CURRENT_DIRECTORY) $(NAME_PART) $(EXT_PART) $(CURRENT_WORD) $(NPP_DIRECTORY) $(YEAR) $(MONTH) $(DAY) $(HOUR) $(MINUTE) $(SECOND)",
    ),
    ("run.empty", "Nothing to run."),
    ("run.started", "Started {p}"),
    ("run.failed", "Could not run {p}: {e}"),
    ("run.saved_ok", "Saved run “{n}”"),
    ("conv.menu", "Convert Selection"),
    ("menu.tools", "Tools"),
    ("bracket.goto", "Go to Matching Brace"),
    ("bracket.guides", "Show Indent Guides"),
    ("bracket.match", "Highlight Matching Bracket"),
    ("bracket.jumped", "Jumped to the matching brace."),
    ("bracket.none", "No matching brace here."),
    ("bracket.guides_on", "Indent guides on."),
    ("bracket.guides_off", "Indent guides off."),
    ("bracket.match_on", "Bracket highlighting on."),
    ("bracket.match_off", "Bracket highlighting off."),
    ("style.title", "Style Configurator"),
    ("style.theme", "Theme:"),
    ("style.theme_reset", "Follow the UI theme"),
    ("style.filter", "Filter the list…"),
    ("style.apply", "Apply"),
    ("style.revert", "Restore this rule"),
    ("style.save", "Save & Close"),
    ("style.use_fg", "Give this rule its own colour"),
    ("style.fg", "Colour:"),
    ("style.use_bg", "Give this rule its own background"),
    ("style.bg", "Background:"),
    ("style.palette", "Pick:"),
    ("style.bold", "Bold"),
    ("style.italic", "Italic"),
    ("style.underline", "Underline"),
    ("style.font_name", "Font name:"),
    ("style.font_size", "Size:"),
    ("style.font_inherit", "inherit the editor font"),
    ("style.font_apply", "Set font"),
    ("style.font_reset", "Inherit"),
    ("style.pick", "Pick a rule on the left."),
    ("style.applied", "Applied to {n}"),
    ("style.reverted", "Restored {n} to the theme"),
    ("style.saved", "Style settings saved"),
    ("export.html", "Export to HTML..."),
    ("export.rtf", "Export to RTF..."),
    ("export.pdf", "Export to PDF..."),
    ("export.pdf_done", "Wrote {c} byte{c?s} of PDF."),
    ("export.print", "Print..."),
    ("export.empty", "There is nothing to export."),
    ("export.done", "Wrote {n} ({c} byte{c?s})"),
    ("export.failed", "Could not write the file: {e}"),
    ("print.sent", "Sent to the system print handler: {n}"),
    ("status.ins", "INS"),
    ("status.ovr", "OVR"),
    (
        "status.mode_hint",
        "Input mode. Click, or press Insert, to switch.",
    ),
    ("clip.title", "Paste from History"),
    ("clip.empty", "The history is empty."),
    ("clip.pasted", "Pasted from the history"),
    ("clip.nothing", "Nothing to paste."),
    ("clip.clear", "Clear the history"),
    ("clip.menu", "Paste from History..."),
    ("charmap.title", "Insert Character"),
    ("charmap.block", "Block:"),
    (
        "charmap.hint",
        "Hover a character to see its code point, its UTF-8 bytes and its name. Click to insert it at the caret.",
    ),
    ("charmap.inserted", "Inserted {c}"),
    ("msg.settings_path_portable", "Settings (portable): {path}"),
    ("url.opened", "Opened {u}"),
    ("url.failed", "Could not open {u}: {e}"),
    ("url.not_a_link", "That is not a link."),
    ("view.sync_scroll", "Synchronize Scrolling"),
    ("view.sync_on", "Scrolling is synchronized."),
    ("view.sync_off", "Scrolling is independent."),
    ("edit.complete_word", "Complete Word"),
    ("edit.call_tip", "Call Tip"),
    ("edit.call_tip_next", "Function Parameters Next Hint"),
    ("edit.call_tip_prev", "Function Parameters Previous Hint"),
    ("complete.none", "Nothing to complete here."),
    ("conv.b64_encode", "Encode in Base64"),
    ("conv.b64_decode", "Decode in Base64"),
    ("conv.hex_encode", "Encode in Hexadecimal"),
    ("conv.hex_decode", "Decode in Hexadecimal"),
    ("conv.bin_encode", "Encode in Binary"),
    ("conv.bin_decode", "Decode in Binary"),
    ("conv.paste_html", "Paste as HTML"),
    ("conv.paste_rtf", "Paste as RTF"),
    ("conv.done", "Converted: {n} character{n?s}"),
    ("conv.failed", "Decode failed: {e}"),
    ("conv.no_clipboard", "The clipboard holds no text."),
    ("conv.html_pasted", "Pasted as an HTML fragment"),
    ("conv.rtf_pasted", "Pasted as an RTF fragment"),
    ("func.filter", "Filter…"),
    ("func.clear", "Clear"),
    ("func.empty", "No definitions found."),
    ("func.count_n", "{n} definition{n?s}"),
    ("edit.uppercase", "UPPERCASE"),
    ("edit.lowercase", "lowercase"),
    ("edit.invert_case", "Invert Case"),
    ("edit.titlecase", "Proper Case (Force)"),
    ("edit.titlecase_blend", "Proper Case (Blend)"),
    ("edit.sentencecase", "Sentence Case (Force)"),
    ("edit.sentencecase_blend", "Sentence Case (Blend)"),
    ("edit.random_case", "Random Case"),
    ("edit.block_comment", "Add/Remove Block Comment"),
    ("edit.stream_comment", "Add/Remove Stream Comment"),
    ("edit.insert_time", "Insert Current Time"),
    ("edit.insert_datetime", "Insert Current Date/Time"),
    ("edit.copy_full_path", "Full Path to Clipboard"),
    ("edit.copy_file_name", "File Name to Clipboard"),
    ("edit.copy_directory", "Directory to Clipboard"),
    ("edit.line_operations", "Line Operations"),
    ("edit.blank_operations", "Blank Operations"),
    ("edit.sort_lines", "Sort Lines"),
    ("edit.convert_case", "Convert Case"),
    ("edit.insert", "Insert"),
    ("edit.copy_to_clipboard", "Copy to Clipboard"),
    ("edit.comment", "Comment"),
    ("msg.copied", "Copied: {text}"),
    ("msg.no_path_to_copy", "Nothing to copy: no file yet"),
    ("edit.redo", "Redo"),
    ("edit.cut", "Cut"),
    ("edit.copy", "Copy"),
    ("edit.paste", "Paste"),
    ("edit.select_all", "Select All"),
    ("edit.duplicate_line", "Duplicate Line"),
    ("edit.delete_line", "Delete Line"),
    ("edit.move_up", "Move Line Up"),
    ("edit.move_down", "Move Line Down"),
    ("edit.indent", "Indent"),
    ("edit.outdent", "Outdent"),
    ("edit.find", "Find..."),
    ("edit.replace", "Replace..."),
    ("edit.find_in_files", "Find in Files..."),
    ("edit.find_next", "Find next"),
    ("edit.find_prev", "Find previous"),
    ("edit.goto_line", "Go to Line..."),
    ("edit.toggle_bookmark", "Toggle Bookmark"),
    ("edit.next_bookmark", "Next Bookmark"),
    ("edit.prev_bookmark", "Previous Bookmark"),
    ("bookmark.clear", "Clear All Bookmarks"),
    ("bookmark.menu", "Bookmark"),
    ("bookmark.copy", "Copy Bookmarked Lines"),
    ("bookmark.cut", "Cut Bookmarked Lines"),
    ("bookmark.paste", "Paste to (Replace) Bookmarked Lines"),
    ("bookmark.remove", "Remove Bookmarked Lines"),
    ("bookmark.remove_unmarked", "Remove Non-Bookmarked Lines"),
    ("bookmark.inverse", "Inverse Bookmarks"),
    ("bookmark.none", "No bookmarks in this document."),
    ("bookmark.copied", "Copied the bookmarked lines."),
    ("bookmark.cut_done", "Cut the bookmarked lines."),
    ("bookmark.pasted", "Pasted into the bookmarked lines."),
    ("bookmark.removed", "Removed the bookmarked lines."),
    (
        "bookmark.removed_unmarked",
        "Removed the non-bookmarked lines.",
    ),
    ("bookmark.inverted", "Inverted the bookmarks."),
    ("bookmark.cleared", "Cleared all bookmarks."),
    ("change.menu", "Change History"),
    ("change.next", "Go to Next Change"),
    ("change.prev", "Go to Previous Change"),
    ("change.clear", "Clear Change History"),
    ("change.none", "No changes recorded in this document."),
    ("change.goto", "Jumped to the next change."),
    ("change.cleared", "Change history cleared."),
    ("style.menu_all", "Style All Occurrences of Token"),
    ("style.menu_one", "Style One Token"),
    ("style.menu_clear", "Clear Style"),
    ("style.menu_up", "Jump Up"),
    ("style.menu_down", "Jump Down"),
    ("style.menu_copy", "Copy Styled Text"),
    ("style.slot1", "1st"),
    ("style.slot2", "2nd"),
    ("style.slot3", "3rd"),
    ("style.slot4", "4th"),
    ("style.slot5", "5th"),
    ("style.all", "Clear all Styles"),
    ("style.copy_all", "All Styles"),
    ("style.no_token", "Nothing to style here."),
    ("style.nothing", "Nothing is styled in that slot."),
    ("style.styled", "Styled every occurrence."),
    ("style.styled_one", "Styled the token under the caret."),
    ("style.cleared", "Style cleared."),
    ("style.cleared_all", "All styles cleared."),
    ("style.copied", "Copied the styled text."),
    ("style.jumped", "Jumped to the next styled token."),
    ("view.word_wrap", "Word Wrap"),
    ("view.line_numbers", "Show Line Numbers"),
    ("view.read_only", "Read Only"),
    ("view.font_increase", "Increase Font"),
    ("view.font_decrease", "Decrease Font"),
    ("view.font_reset", "Reset Font"),
    ("view.split_vertical", "Split into Two Views"),
    ("view.split_horizontal", "Split Stacked"),
    ("view.move_to_other", "Move to Other View"),
    ("view.close_other", "Close Other View"),
    ("view.switch_pane", "Switch Pane"),
    ("language.auto_detect", "Auto-detect"),
    ("encoding.convert_utf8", "Convert to UTF-8"),
    ("encoding.as_ansi", "ANSI"),
    ("encoding.as_utf8", "UTF-8"),
    ("encoding.as_utf8_bom", "UTF-8-BOM"),
    ("encoding.as_utf16le", "UTF-16 LE BOM"),
    ("encoding.as_utf16be", "UTF-16 BE BOM"),
    ("clipboard.no_paths", "No saved files to copy."),
    ("clipboard.copied_paths", "Copied {n} path{n?s}."),
    ("edit.copy_all_names", "Copy All Filenames"),
    ("edit.copy_all_paths", "Copy All File Paths"),
    ("encoding.convert_utf8_bom", "Convert to UTF-8 BOM"),
    ("encoding.convert_utf16le", "Convert to UTF-16 LE"),
    ("encoding.convert_utf16be", "Convert to UTF-16 BE"),
    ("encoding.convert_ansi", "Convert to ANSI"),
    ("encoding.eol_windows", "Convert to Windows (CR LF)"),
    ("encoding.eol_unix", "Convert to Unix (LF)"),
    ("encoding.eol_mac", "Convert to Macintosh (CR)"),
    ("settings.theme_dark", "Dark"),
    ("settings.theme_light", "Light"),
    ("settings.theme_system", "Follow system"),
    ("settings.confirm_close", "Confirm closing unsaved files"),
    (
        "settings.restore_session",
        "Restore previous session on startup",
    ),
    ("settings.language", "Language"),
    ("settings.settings_location", "Settings file location"),
    ("help.about", "About MacPad++"),
    ("help.homepage", "MacPad++ Home Page"),
    ("help.docs", "Online Documentation"),
    ("help.forum", "User Forum"),
    ("help.issues", "Report a Bug / Issues"),
    ("lang.udl_collection", "User Defined Languages Collection"),
    (
        "plugins.dock_note",
        "Panels opened by plugins. Drag a tab to an edge to dock it there, or click Float to open the panel in its own window. Splitting a panel against the text is not supported.",
    ),
    // Find / Replace / Find in Files
    ("find.title", "Find"),
    ("replace.title", "Replace"),
    ("find.what", "Find what:"),
    ("find.replace_with", "Replace:"),
    ("find.mode_normal", "Normal"),
    ("find.mode_extended", "Extended"),
    ("find.mode_regex", "Regular expression"),
    ("find.case", "Match case"),
    ("find.word", "Whole word"),
    ("find.wrap", "Wrap around"),
    ("find.dotall", ". matches newline"),
    ("find.next", "Find next"),
    ("find.prev", "Find previous"),
    ("find.replace", "Replace"),
    ("find.replace_all", "Replace all"),
    ("find.count", "Count"),
    (
        "find.regex_hint",
        "Regex supports look-ahead and look-behind, $1 groups in the replacement.",
    ),
    ("fif.title", "Find in Files"),
    ("fif.directory", "Directory:"),
    ("fif.browse", "..."),
    ("fif.filters", "Filters:"),
    ("fif.exclude", "Exclude:"),
    ("fif.recursive", "In all sub-folders"),
    ("fif.search", "Search"),
    ("fif.stop", "Stop"),
    ("fif.clear", "Clear results"),
    ("search.volatile_next", "Volatile Find Next"),
    ("search.volatile_prev", "Volatile Find Previous"),
    ("search.next_found", "Goto Next Found"),
    ("search.prev_found", "Goto Previous Found"),
    ("search.focus_results", "Focus Results Window"),
    ("fif.no_results", "There are no search results to navigate."),
    ("fif.position", "Result {n} of {m}."),
    ("fif.results", "Search results: {n}"),
    ("fif.scanning", "scanning {n} file{n?s}..."),
    ("fif.hide", "Hide"),
    ("fif.copy", "Copy"),
    ("fif.save", "Save to file…"),
    ("fif.two_lines", "2-line display"),
    (
        "msg.plugin_unknown_command",
        "A plugin asked for a menu command MacPad++ does not answer: id",
    ),
    (
        "msg.plugin_chrome",
        "MacPad++ keeps its toolbar, menu bar and status bar visible; a plugin asked to hide one.",
    ),
    ("prefs.print_page", "Print"),
    ("prefs.print_line_number", "Print line number"),
    ("prefs.print_formfeed", "Print formfeed as page break"),
    ("prefs.print_colour", "Color Options"),
    ("prefs.print_wysiwyg", "WYSIWYG"),
    ("prefs.print_invert", "Invert"),
    ("prefs.print_bw", "Black on white"),
    ("prefs.print_nobg", "No background color"),
    ("prefs.print_margins", "Margin Setting (Unit:mm)"),
    ("prefs.print_margin_top", "Top"),
    ("prefs.print_margin_left", "Left"),
    ("prefs.print_margin_right", "Right"),
    ("prefs.print_margin_bottom", "Bottom"),
    ("prefs.print_header", "Header"),
    ("prefs.print_footer", "Footer"),
    ("prefs.print_left", "Left part"),
    ("prefs.print_middle", "Middle part"),
    ("prefs.print_right", "Right part"),
    ("prefs.print_variables", "Variable:"),
    ("fif.in_results", "Find in search results"),
    ("fif.in_results_what", "Find what:"),
    ("fif.in_results_lines", "Search only in found lines"),
    ("fif.saved", "Search results saved."),
    // Status and messages
    ("status.ready", "Ready"),
    ("status.ln_col", "Ln {ln}, Col {col}"),
    ("status.sel", "Sel {n}"),
    ("status.lines", "{n} line{n?s}"),
    ("status.modified", "Modified"),
    ("status.saved", "Saved"),
    ("status.read_only", "Read Only"),
    ("readonly.current", "Read-Only on Current Document"),
    ("readonly.group", "Read-Only in Notepad++"),
    ("readonly.all_on_item", "Read-Only for All Documents"),
    ("readonly.all_off_item", "Clear Read-Only for All Documents"),
    ("readonly.attr", "Read-Only Attribute in Windows"),
    ("readonly.all_on", "All documents are read-only."),
    ("readonly.all_off", "No document is read-only."),
    (
        "readonly.no_file",
        "An unsaved buffer has no file attribute to change.",
    ),
    ("readonly.attr_on", "The file is read-only on disk."),
    ("readonly.attr_off", "The file is writable on disk."),
    (
        "readonly.failed",
        "Could not change the file attribute: {e}",
    ),
    ("hide.lines", "Hide Lines"),
    ("hide.show_all", "Show All"),
    ("hide.done", "{n} line{n?s} hidden."),
    (
        "hide.none",
        "Those lines cannot be hidden: the first and last line stay visible.",
    ),
    ("hide.none_hidden", "No lines are hidden."),
    ("hide.shown", "{n} line{n?s} shown again."),
    ("tabcolour.menu", "Tab Colour"),
    ("tabcolour.1", "Apply Color 1"),
    ("tabcolour.2", "Apply Color 2"),
    ("tabcolour.3", "Apply Color 3"),
    ("tabcolour.4", "Apply Color 4"),
    ("tabcolour.5", "Apply Color 5"),
    ("tabcolour.none", "Remove Color"),
    ("tabcolour.applied", "Tab colour applied."),
    ("tabcolour.removed", "Tab colour removed."),
    ("view.tab_menu", "Tab"),
    ("view.tab_nth", "{n}th Tab"),
    ("view.tab_first", "First Tab"),
    ("view.tab_last", "Last Tab"),
    ("view.tab_next", "Next Tab"),
    ("view.tab_prev", "Previous Tab"),
    ("view.tab_move_start", "Move to Start"),
    ("view.tab_move_end", "Move to End"),
    ("view.tab_move_forward", "Move Tab Forward"),
    ("view.tab_move_backward", "Move Tab Backward"),
    ("tab.next", "Next tab."),
    ("tab.prev", "Previous tab."),
    ("tab.first", "First tab."),
    ("tab.last", "Last tab."),
    ("tab.select", "Tab selected."),
    ("tab.move_backward", "Tab moved backward."),
    ("tab.move_forward", "Tab moved forward."),
    ("tab.move_start", "Tab moved to the start."),
    ("tab.move_end", "Tab moved to the end."),
    ("status.plain_text", "Plain Text"),
    ("dlg.exit_title", "Unsaved changes"),
    (
        "dlg.exit_body",
        "{n} document{n?s} have unsaved changes. Save before exiting?",
    ),
    ("dlg.save_all", "Save all"),
    ("status.no_highlight", "no highlighting: file too large"),
    ("msg.not_found", "Not found"),
    ("msg.replaced", "Replaced"),
    ("msg.replaced_n", "Replaced {n}"),
    ("msg.replaced_n_occurrences", "Replaced {n} occurrence{n?s}"),
    ("msg.matches_n", "{n} match{n?es}"),
    ("msg.line_n", "Line {n}"),
    ("msg.searching", "Searching..."),
    ("msg.empty_pattern", "empty search pattern"),
    ("msg.no_directory", "Choose a directory first"),
    ("msg.not_a_directory", "Not a directory: {path}"),
    (
        "msg.scan_summary",
        "{matches} match{matches?es} in {files} file{files?s}, {ms} ms",
    ),
    (
        "msg.scan_progress",
        "{files} file{files?s}, {matches} match{matches?es}",
    ),
    ("msg.already_open", "Already open: {path}"),
    ("msg.cannot_open", "Cannot open {path}: {error}"),
    ("msg.saved", "Saved {path}"),
    ("msg.save_failed", "Save failed: {error}"),
    ("msg.opened", "Opened {path} ({lang})"),
    ("msg.saved_n", "Saved {n} document{n?s}"),
    ("msg.saved_n_failed", "Saved {n}, failed: {errors}"),
    ("msg.encoding", "Encoding: {name}"),
    ("msg.eol", "Line endings: {name}"),
    ("msg.language", "Language: {name}"),
    ("msg.editable", "Editable"),
    (
        "msg.unsaved_exit",
        "Unsaved documents remain — close the tabs first",
    ),
    ("msg.settings_path", "Settings: {path}"),
    ("msg.session_restored", "Restored {n} document{n?s}"),
    ("relocate.title", "Change file full path name"),
    (
        "relocate.intro",
        "These files from the session were not found. Point each one at where it is now, or pick the folder they moved to.",
    ),
    ("relocate.pick_folder", "Pick the folder they moved to"),
    (
        "relocate.folder_hint",
        "Each missing name is looked for in the folder you pick.",
    ),
    ("relocate.new_path", "New path:"),
    ("relocate.found", "found"),
    ("relocate.not_found", "not found"),
    ("relocate.skip", "leave this one"),
    ("relocate.open", "Open the ones that exist"),
    (
        "relocate.done",
        "Relocalized {n} document{n?s} from the session",
    ),
    (
        "msg.shortcut_removed",
        "A plugin removed a keyboard shortcut",
    ),
    ("msg.session_saved", "A plugin saved the session to {path}"),
    ("msg.plugin_routed", "A plugin sent a message to"),
    ("msg.plugin_unknown", "No plugin is loaded with the name"),
    (
        "cli.plugin_message",
        "A plugin message arrived at startup: {msg}",
    ),
    ("prefs.multi_instance", "Multi-instance"),
    ("prefs.multi_mono", "Default (mono-instance)"),
    ("prefs.multi_always", "Always in multi-instance mode"),
    (
        "prefs.multi_session",
        "Open session in a new instance (and save session automatically on exit)",
    ),
    (
        "prefs.multi_instance_note",
        "Mono-instance hands a new launch's files to the running copy.",
    ),
    ("prefs.datetime_format", "Customize insert Date Time"),
    (
        "prefs.datetime_reverse",
        "Reverse default date time order (short && long formats)",
    ),
    ("prefs.datetime_inserts", "Inserts as"),
    ("prefs.backup_page", "Backup"),
    (
        "prefs.backup_snapshot",
        "Session snapshot and periodic backup",
    ),
    (
        "prefs.backup_snapshot_enable",
        "Enable session snapshot and periodic backup",
    ),
    (
        "prefs.backup_remember_session",
        "Remember current session for next launch",
    ),
    (
        "prefs.backup_keep_absent",
        "Remember inaccessible files from past session",
    ),
    (
        "prefs.backup_trigger_every",
        "Trigger backup on modification in every",
    ),
    ("prefs.backup_seconds", "seconds"),
    ("prefs.backup_path", "Backup path:"),
    (
        "prefs.backup_path_default",
        "the backup folder in the settings directory",
    ),
    ("prefs.backup_on_save", "Backup on save"),
    ("prefs.backup_none", "None"),
    ("prefs.backup_simple", "Simple backup"),
    ("prefs.backup_verbose", "Verbose backup"),
    ("prefs.backup_custom_dir", "Custom Backup Directory"),
    ("prefs.backup_dir", "Directory:"),
    (
        "prefs.backup_dir_default",
        "the backupOnSave folder in the settings directory",
    ),
    (
        "prefs.backup_note",
        "The snapshot recovers text that was never saved; the save backup recovers a file that was saved badly.",
    ),
    ("prefs.page_toolbar", "Toolbar"),
    ("prefs.tb_icon_size", "Icon set"),
    ("prefs.tb_set_std_big", "Standard: large"),
    ("prefs.tb_set_std_small", "Standard: small"),
    ("prefs.tb_set_fluent_big", "Fluent UI: large"),
    ("prefs.tb_set_fluent_small", "Fluent UI: small"),
    ("prefs.tb_set_none", "No icons"),
    ("prefs.tb_icon_colour", "Icon colour"),
    ("prefs.tb_colour_default", "Default"),
    ("prefs.tb_colour_blue", "Blue"),
    ("prefs.tb_colour_cyan", "Cyan"),
    ("prefs.tb_colour_green", "Green"),
    ("prefs.tb_colour_olive", "Olive"),
    ("prefs.tb_colour_purple", "Purple"),
    ("prefs.tb_colour_red", "Red"),
    ("prefs.tb_colour_yellow", "Yellow"),
    ("prefs.tb_fill_full", "Filled"),
    ("prefs.tb_fill_partial", "Partial"),
    ("prefs.page_darkmode", "Dark mode"),
    ("prefs.dm_swatch", "Swatch colour"),
    ("prefs.page_editing", "Editing"),
    ("prefs.ed_line_wrap", "Line Wrap"),
    ("prefs.ed_lw_default", "Default"),
    ("prefs.ed_lw_aligned", "Aligned"),
    (
        "prefs.ed_line_cut_copy",
        "Enable Copy/Cut Line without selection",
    ),
    (
        "prefs.ed_folding_toggle",
        "Make current level folding/unfolding commands toggleable",
    ),
    (
        "prefs.ed_drag_drop_selected",
        "Allow dragging selected text",
    ),
    (
        "prefs.ed_advanced_scroll",
        "Enable advanced scrolling feature",
    ),
    (
        "prefs.ed_selected_single_colour",
        "Apply custom color to selected text foreground",
    ),
    ("prefs.page_editing2", "Editing-2"),
    (
        "prefs.ed2_multi_editing",
        "Enable Multi-Editing (Ctrl+Mouse click/selection)",
    ),
    ("prefs.ed2_npc", "Non-printing characters appearance"),
    ("prefs.ed2_npc_abbreviation", "Abbreviation"),
    ("prefs.ed2_npc_codepoint", "Codepoint"),
    (
        "prefs.ed2_npc_unicode_eol",
        "Apply Appearance settings to C0, C1 && Unicode EOL",
    ),
    (
        "prefs.ed2_npc_no_c0",
        "Prevent control character (C0 code) typing into document",
    ),
    ("prefs.ed2_npc_colour", "C0, C1 colour"),
    ("prefs.ed2_corner", "Rounded corner"),
    ("prefs.ed2_corner_square", "Square"),
    ("prefs.page_searching", "Searching"),
    (
        "prefs.se_find_visible",
        "Find dialog remains open after search that outputs to results window",
    ),
    (
        "prefs.se_monospaced_find",
        "Use Monospaced font in Find dialog (restart required)",
    ),
    (
        "prefs.se_once_per_line",
        "Search Result window: show only one entry per found line if possible",
    ),
    (
        "prefs.se_fif_prefer_disk",
        "Find in Files: Prefer on-disk file content over open buffers",
    ),
    (
        "prefs.se_inselection_threshold",
        "Minimum Size for Auto-Checking",
    ),
    ("prefs.page_newdoc", "New Document"),
    (
        "prefs.nd_add_on_startup",
        "Always open a new document in addition at startup",
    ),
    ("prefs.nd_encoding", "Encoding"),
    ("prefs.nd_utf8", "UTF-8"),
    ("prefs.nd_utf8_bom", "UTF-8 with BOM"),
    ("prefs.nd_utf16_be", "UTF-16 Big Endian with BOM"),
    ("prefs.nd_utf16_le", "UTF-16 Little Endian with BOM"),
    ("prefs.nd_ansi_as_utf8", "Apply to opened ANSI files"),
    ("prefs.page_tabbar", "Tab Bar"),
    ("prefs.tb_pin_feature", "Enable pin tab feature"),
    ("prefs.tb_lock", "Lock (no drag and drop)"),
    ("prefs.tb_reduce", "Reduce"),
    ("prefs.tb_alt_icons", "Alternate icons"),
    ("prefs.tb_inactive_buttons", "Show buttons on inactive tabs"),
    ("prefs.tb_exit_last", "Exit on close the last tab"),
    ("prefs.page_highlighting", "Highlighting"),
    ("prefs.hl_smart", "Smart Highlighting"),
    ("prefs.hl_enable", "Enable"),
    ("prefs.hl_other_view", "Highlight another view"),
    ("prefs.hl_tags", "Tag Match"),
    ("prefs.hl_html_zone", "Highlight comment/php/asp zone"),
    ("prefs.page_indentation", "Indentation"),
    (
        "prefs.in_backspace_unindent",
        "Backspace key unindents instead of removing single space",
    ),
    ("prefs.in_auto_indent", "Auto indent"),
    ("prefs.in_basic", "Basic"),
    ("prefs.in_advanced", "Advanced"),
    ("prefs.in_default_tab", "Use default value"),
    ("prefs.page_margins", "Margins/Border edge"),
    ("prefs.mg_display", "Display"),
    ("prefs.mg_fold_margin", "Fold margin"),
    ("prefs.mg_circle_tree", "Circle tree"),
    ("prefs.mg_box_tree", "Box tree"),
    ("prefs.mg_history_in_text", "Show in the text"),
    ("prefs.page_misc", "Miscellaneous"),
    ("prefs.ms_autodetect", "Autodetect character encoding"),
    ("prefs.ms_short_title", "Show only filename in title bar"),
    ("prefs.ms_mru", "Enable MRU behaviour"),
    ("prefs.ms_mute", "Mute all sounds"),
    ("prefs.ms_doc_peeker", "Peek on tab"),
    ("prefs.ms_doc_switcher", "Enable Document Switcher"),
    (
        "prefs.ms_symlinks",
        "Allow loading symlinks in Folder as Workspace panel",
    ),
    ("prefs.page_performance", "Performance"),
    ("prefs.pf_clickable_link", "Allow URL Clickable Link"),
    ("prefs.pf_clickable", "Allow URL Clickable Link"),
    ("prefs.pf_smart_hilite", "Allow Smart Highlighting"),
    (
        "prefs.pf_suppress_2gb",
        "Suppress warning when opening large files",
    ),
    ("prefs.page_language", "Language Menu"),
    (
        "prefs.lg_backslash_escape",
        "Treat backslash as escape character for SQL",
    ),
    ("prefs.lg_menu_compact", "Make language menu compact"),
    ("prefs.page_general", "General"),
    ("prefs.gn_hide_shortcuts", "Hide right shortcuts"),
    ("prefs.gn_dialog_font", "Dialog Font"),
    ("prefs.gn_font_name", "Name:"),
    ("prefs.gn_font_size", "Size:"),
    ("prefs.page_delimiter", "Delimiter"),
    ("prefs.dl_word_chars", "Add your character as part of word"),
    (
        "prefs.dl_word_chars_note",
        "Do not choose it unless you know what you are doing",
    ),
    ("prefs.page_recent", "Recent Files History"),
    ("prefs.rf_in_submenu", "In Submenu"),
    ("prefs.page_default_dir", "Default Directory"),
    ("prefs.dd_remember_last", "Remember last used directory"),
    ("prefs.page_cloud", "Cloud Link"),
    ("prefs.cl_enable", "Enable clickable link"),
    ("prefs.cl_fullbox", "Enable fullbox mode"),
    ("prefs.cl_no_cloud", "No Cloud"),
    ("prefs.cl_with_cloud", "Set your cloud location path here:"),
    ("prefs.page_search_engine", "Search Engine"),
    ("prefs.sq_google", "Google"),
    ("prefs.sq_duckduckgo", "DuckDuckGo"),
    ("prefs.sq_yahoo", "Yahoo!"),
    ("prefs.sq_custom", "Custom engine URL:"),
    ("prefs.page_last", "More Preferences"),
    ("prefs.lt_chrome", "Hide Interface Elements"),
    ("prefs.lt_hide_status", "Hide the status bar"),
    ("prefs.lt_hide_menu", "Hide (use Alt or F10 key to toggle)"),
    ("prefs.lt_hide_tabs", "Hide the tab bar"),
    ("prefs.lt_hide_toolbar", "Hide the toolbar"),
    ("prefs.lt_mark_all", "Mark All"),
    ("prefs.lt_match_case", "Match case"),
    ("prefs.lt_whole_word", "Match whole word only"),
    ("prefs.in_indent_using", "Indent using"),
    ("prefs.lt_tab_char", "Tab character"),
    ("prefs.lt_space_char", "Space character(s)"),
    ("prefs.lt_margins", "Margins"),
    ("prefs.lt_show_bookmark", "Display bookmark"),
    (
        "prefs.lt_fold_bookmarks",
        "Show bookmarks in the fold margin",
    ),
    ("prefs.lt_caret", "Caret"),
    ("prefs.lt_blink_rate", "Blink rate:"),
    (
        "prefs.lt_scroll_past_last",
        "Enable scrolling beyond last line",
    ),
    ("prefs.lt_status_items", "Status bar items"),
    ("prefs.lt_char_panel", "Character Panel"),
    ("prefs.lt_clip_history", "Clipboard History"),
    ("prefs.lt_newdoc", "New document naming"),
    (
        "prefs.lt_first_line_tab",
        "Use the first line of document as untitled tab name",
    ),
    (
        "prefs.lt_switcher_first_line",
        "Show the first line in the Document Switcher",
    ),
    ("prefs.lt_print", "Printing"),
    ("prefs.lt_invert", "Invert"),
    ("prefs.lt_recent", "Recent Files History"),
    ("prefs.lt_check_at_launch", "Check at launch time"),
    ("prefs.lt_npc", "Non-printing characters colour"),
    ("prefs.lt_npc_custom", "Custom Color"),
    ("prefs.lt_uri", "Clickable link"),
    (
        "prefs.lt_word_char_custom",
        "Use my own word character list",
    ),
    ("prefs.lt_uri_schemes", "URI customized schemes:"),
    ("prefs.gt_hide", "Hide"),
    ("prefs.gt_tab_hide", "Hide"),
    ("prefs.lt_mark_case", "Match case"),
    ("prefs.lt_tab_character", "Tab character"),
    ("prefs.lt_display_bookmark", "Display bookmark"),
    ("prefs.mi_datetime_preview", "Inserts as"),
    ("prefs.page_final", "Remaining Preferences"),
    ("prefs.fn_matched_pairs", "Matched pair close"),
    ("prefs.fn_pair_n", "Matched pair {n}:"),
    ("prefs.fn_remember_last_dir", "Remember last used directory"),
    ("prefs.fn_follow_current", "Follow current document"),
    (
        "prefs.fn_drop_folder",
        "Open all files of folder instead of launching Folder as Workspace on folder dropping",
    ),
    ("prefs.fn_tag_attributes", "Highlight tag attributes"),
    ("prefs.fn_enable_tag_match", "Enable tag match highlighting"),
    ("prefs.mg_line_number", "Line number margin"),
    ("prefs.fn_constant_width", "Constant width"),
    ("prefs.fn_dynamic_width", "Dynamic width"),
    ("prefs.fn_show_in_text", "Show in the text"),
    ("prefs.fn_display_margin", "Display the line number margin"),
    ("prefs.fn_peek_map", "Peek on document map"),
    (
        "prefs.fn_save_all_confirm",
        "Enable Save All confirm dialog",
    ),
    (
        "prefs.fn_scroll_after_update",
        "Scroll to the last line after update",
    ),
    ("prefs.fn_update_silently", "Update silently"),
    ("prefs.fn_auto_updater", "Auto-updater:"),
    ("prefs.au_ask", "Ask before downloading"),
    ("prefs.au_notify", "Notify only"),
    ("prefs.au_download", "Download automatically"),
    ("prefs.au_off", "Do nothing (this build has no updater)"),
    ("prefs.fn_tray_action", "system tray"),
    ("prefs.tray_exit", "Exit"),
    ("prefs.tray_minimise", "Minimise to the system tray"),
    ("prefs.fn_panels", "Panels"),
    ("prefs.fn_plugin_panels", "Plugin Panels"),
    ("prefs.fn_project_panels", "Project Panels"),
    ("prefs.fn_allow_completion", "Allow Auto-Completion"),
    ("prefs.fn_allow_brace", "Allow Brace Match"),
    (
        "prefs.fn_large_file",
        "Enable Large File Restriction (no syntax highlighting)",
    ),
    ("prefs.fn_large_size", "Define Large File Size:"),
    ("prefs.fn_megabytes", "MB"),
    ("prefs.fn_recent_max", "Max. number of entries:"),
    ("prefs.fn_recent_customize", "Customize Maximum Length:"),
    (
        "prefs.fn_fill_find_dir",
        "Fill Find in Files Directory Field Based On Active Document",
    ),
    ("prefs.fn_inactive_colour", "Change inactive tab color"),
    ("prefs.fn_only_pinned", "Show only pinned button"),
    ("prefs.fn_accent_colour", "System Accent"),
    ("prefs.fn_filled_fluent", "Filled Fluent UI"),
    ("prefs.pr_print", "Print"),
    ("prefs.fn_invert", "Invert"),
    ("prefs.fn_top_margin", "Top"),
    (
        "prefs.fn_print_variables",
        "Here display your variable settings",
    ),
    ("prefs.fn_add_variable", "Add"),
    ("prefs.fn_added", "Added {var} to the print header"),
    (
        "msg.session_skipped",
        "{n} document{n?s} from the last session are missing",
    ),
    ("msg.split_opened", "Split view: two panes"),
    ("msg.split_closed", "Single view"),
    ("msg.moved_to_other_view", "Moved to the other view"),
    (
        "msg.split_needed",
        "Open a second view first (View ▸ Split into Two Views)",
    ),
    ("msg.loading_time", "Loaded in {ms} ms."),
    ("msg.udl_loaded", "{n} user-defined language{n?s} loaded"),
    ("msg.udl_broken", "userDefineLang.xml: {error}"),
    ("tray.show_hide", "Show / hide MacPad++"),
    ("tray.new", "New file"),
    ("tray.open", "Open..."),
    ("tray.quit", "Quit"),
    ("tray.activate", "Activate"),
    ("tray.new_paste", "New and Paste"),
    ("tray.close_icon", "Close Tray Icon"),
    (
        "tray.closed",
        "Tray icon removed. Turn Show tray icon back on to restore it.",
    ),
    ("settings.tray_icon", "Show tray icon"),
    ("settings.close_to_tray", "Close button hides to tray"),
    (
        "msg.tray_hidden",
        "Hidden to the tray — use the tray icon to restore",
    ),
    ("msg.tray_failed", "Tray icon unavailable: {error}"),
    ("msg.tray_ready", "Tray icon ready"),
    ("menu.plugins", "Plugins"),
    (
        "settings.load_plugins",
        "Load plugins from the plugins folder",
    ),
    (
        "msg.plugins_restart",
        "Restart MacPad++ to apply the plugin setting",
    ),
    (
        "msg.plugins_loaded",
        "{n} plugin{n?s} loaded, {errors} failed",
    ),
    ("msg.plugin_ran", "Plugin command ran"),
    ("msg.panel_shown", "Panel {name} docked"),
    (
        "msg.panel_refused",
        "Panel {name} was not adopted: its window is gone",
    ),
    ("msg.plugin_failed", "That plugin command cannot run here"),
    ("tip.plugin_scintilla", "needs Scintilla"),
    ("menu.shortcut_mapper", "Shortcut Mapper…"),
    ("keymap.title", "Shortcut Mapper"),
    ("keymap.hint", "Click Set, then press the keys you want"),
    ("keymap.set", "Set"),
    ("keymap.clear", "Clear"),
    ("keymap.none", "none"),
    ("keymap.reset", "Reset all to defaults"),
    (
        "keymap.reset_done",
        "Shortcuts reset to the built-in defaults",
    ),
    ("keymap.save", "Save"),
    ("keymap.saved", "Shortcuts saved"),
    ("keymap.press_a_key", "Press a key… (Escape cancels)"),
    ("keymap.cancelled", "Capture cancelled"),
    ("keymap.bound", "{key} is now {cmd}"),
    ("keymap.moved", "{key} is now {cmd} (was {old})"),
    ("keymap.taken", "{key} was {cmd}; it has no shortcut now"),
    ("keymap.cleared", "{key} cleared from {cmd}"),
    (
        "keymap.conflicts",
        "{n} accelerator{n?s} are bound to more than one command",
    ),
    // Dialogs
    ("dlg.goto_title", "Go to Line"),
    ("dlg.goto_go", "Go"),
    ("dlg.goto_hint", "Line 1–{n}"),
    ("dlg.unsaved_title", "Unsaved changes"),
    ("dlg.unsaved_body", "Save changes to {name} before closing?"),
    ("dlg.save", "Save"),
    ("dlg.dont_save", "Don't save"),
    ("dlg.cancel", "Cancel"),
    ("dlg.ok", "OK"),
    ("file.open_containing", "Open Containing Folder"),
    ("file.open_explorer", "Explorer"),
    ("file.open_cmd", "cmd"),
    ("file.open_powershell", "PowerShell"),
    ("file.open_workspace", "Folder as Workspace"),
    ("file.open_viewer", "Open in Default Viewer"),
    ("file.open_folder_workspace", "Open Folder as Workspace..."),
    ("file.save_copy_as", "Save a Copy As..."),
    ("file.rename", "Rename..."),
    ("file.close_all", "Close All"),
    ("file.close_multiple", "Close Multiple Documents"),
    ("file.close_but_active", "Close All but Active Document"),
    ("file.close_but_pinned", "Close All but Pinned Documents"),
    ("file.close_left", "Close All to the Left"),
    ("file.close_right", "Close All to the Right"),
    ("file.close_unchanged", "Close All Unchanged"),
    ("menu.tab_pin", "Pin Tab / Unpin Tab"),
    ("file.recycle", "Move to Recycle Bin"),
    ("file.load_session", "Load Session..."),
    ("file.save_session", "Save Session..."),
    ("export.menu", "Export"),
    ("export.print_now", "Print Now"),
    (
        "file.need_saved",
        "Save the file first: this works on a file on disk.",
    ),
    ("file.folder_opened", "Opened the containing folder."),
    ("file.shell_failed", "The shell could not open it: {e}"),
    (
        "file.opened_in_viewer",
        "Handed the file to the default viewer.",
    ),
    (
        "file.workspace_opened",
        "Opened {n} file{n?s} as a workspace.",
    ),
    (
        "file.copy_saved",
        "Copy saved. You are still editing the original.",
    ),
    ("file.recycled", "The file went to the recycle bin."),
    ("file.recycle_failed", "Could not recycle the file: {e}"),
    ("file.close_none", "No documents matched."),
    ("file.closed", "{n} document{n?s} closed."),
    ("file.session_saved", "Session saved."),
    ("file.session_loaded", "Session loaded: {n} document{n?s}."),
    (
        "file.session_failed",
        "That is not a session file this build can read.",
    ),
    ("file.pinned", "Document pinned."),
    ("file.unpinned", "Document unpinned."),
    ("rename.title", "Rename"),
    ("rename.hint", "New name"),
    ("rename.empty", "A name is needed."),
    ("rename.same", "That is already the name."),
    ("rename.exists", "A file with that name is already here."),
    ("rename.done", "File renamed."),
    ("rename.failed", "Could not rename the file: {e}"),
    ("multiselect.all_menu", "Multi-select All"),
    ("multiselect.next_menu", "Multi-select Next"),
    ("multiselect.ignore", "Ignore Case && Whole Word"),
    ("multiselect.case", "Match Case Only"),
    ("multiselect.word", "Match Whole Word Only"),
    ("multiselect.case_word", "Match Case && Whole Word"),
    ("multiselect.undo", "Undo the Latest Added Multi-Select"),
    (
        "multiselect.skip",
        "Skip Current && Go to Next Multi-select",
    ),
    (
        "multiselect.no_token",
        "Nothing to select: put the caret on a word.",
    ),
    ("multiselect.none", "No other occurrence to select."),
    ("multiselect.all", "{n} more occurrence{n?s} selected."),
    ("multiselect.next", "Selected the next occurrence."),
    ("multiselect.no_more", "No more occurrences."),
    ("multiselect.undone", "Removed the last added selection."),
    ("multiselect.nothing", "No multi-select to undo."),
    ("multiselect.skipped", "Skipped to the next occurrence."),
    ("view.show_symbol", "Show Symbol"),
    ("symbol.all", "Show All Characters"),
    ("symbol.eol", "Show End of Line"),
    ("symbol.indent_guide", "Show Indent Guide"),
    ("symbol.npc", "Show Non-Printing Characters"),
    ("symbol.ccuni", "Show Control Characters && Unicode EOL"),
    ("symbol.space_tab", "Show Space and Tab"),
    ("symbol.wrap", "Show Wrap Symbol"),
    ("symbol.all_on", "Showing all characters."),
    ("symbol.all_off", "Showing only text."),
    ("symbol.eol_on", "End-of-line marks shown."),
    ("symbol.eol_off", "End-of-line marks hidden."),
    ("symbol.spacetab_on", "Spaces and tabs shown."),
    ("symbol.spacetab_off", "Spaces and tabs hidden."),
    ("symbol.npc_on", "Non-printing characters shown."),
    ("symbol.npc_off", "Non-printing characters hidden."),
    (
        "symbol.ccuni_on",
        "Control characters and Unicode line separators shown.",
    ),
    ("symbol.ccuni_off", "Control characters hidden."),
    ("view.wrap_symbol", "Show Wrap Symbol"),
    ("view.wrap_symbol_on", "Wrap symbol shown."),
    ("view.wrap_symbol_off", "Wrap symbol hidden."),
    ("search.inbetween", "Select All In-between {} [] or ()"),
    (
        "inbetween.none",
        "There are no balanced brackets to select between.",
    ),
    ("inbetween.done", "{n} region{n?s} selected."),
    ("plugins.open_dir", "Open Plugin Dir"),
    ("plugins.import", "Import plugin(s)..."),
    ("view.sync_scroll_h", "Synchronize Scrolling Horizontally"),
    ("view.move_new_instance", "Move to New Instance"),
    ("view.load_new_instance", "Load in New Instance"),
    ("edit.begin_end_select", "Begin/End Select"),
    ("prefs.toolbar_page", "Toolbar"),
    ("prefs.toolbar_show", "Show the toolbar"),
    ("prefs.toolbar_small", "Small icons"),
    (
        "prefs.toolbar_note",
        "The toolbar fires the same commands as the menus.",
    ),
    ("prefs.caret", "Caret and current line"),
    ("prefs.caret_width", "Caret width"),
    ("prefs.caret_blink", "Blink rate (ms, 0 = no blink)"),
    (
        "prefs.current_line_frame",
        "Draw the current line as a frame",
    ),
    ("prefs.frame_width", "Frame width"),
    ("prefs.virtual_space", "Enable virtual space"),
    ("prefs.scroll_past_end", "Scroll beyond the last line"),
    (
        "prefs.right_click_keeps",
        "Keep the selection when right-clicking outside it",
    ),
    (
        "prefs.line_cut_copy",
        "Copy or cut the whole line with nothing selected",
    ),
    ("prefs.margins", "Margins and edges"),
    ("prefs.fold_margin", "Display the fold margin"),
    (
        "prefs.edge_columns",
        "Vertical edge columns, space separated",
    ),
    ("prefs.padding_left", "Left padding"),
    ("prefs.padding_right", "Right padding"),
    ("prefs.tabs", "Tab bar"),
    ("prefs.tab_max_length", "Maximum tab label length"),
    (
        "prefs.tab_active_bar",
        "Draw a coloured bar on the active tab",
    ),
    (
        "prefs.tab_double_close",
        "Double-click a tab to close the document",
    ),
    ("prefs.tab_pinning", "Enable pin tab"),
    ("prefs.completion", "Auto-completion"),
    ("prefs.autocomplete_input", "Complete on each input"),
    ("prefs.autocomplete_from", "From this many characters"),
    ("prefs.autocomplete_tab", "Insert the selection with TAB"),
    (
        "prefs.autocomplete_enter",
        "Insert the selection with ENTER",
    ),
    (
        "prefs.auto_insert",
        "Auto-insert the closing half of a pair",
    ),
    ("prefs.searching", "Searching"),
    ("prefs.fill_find", "Fill the Find field with the selection"),
    ("prefs.fill_find_max", "Maximum characters to fill"),
    (
        "prefs.results_one_per_line",
        "Show one entry per matched line",
    ),
    ("prefs.delimiter", "Word characters and delimiters"),
    (
        "prefs.word_chars",
        "Extra characters that count as part of a word",
    ),
    ("prefs.delim_open", "Open"),
    ("prefs.delim_close", "Close"),
    ("prefs.performance", "Performance"),
    ("prefs.large_file", "Treat a file as large above (MB)"),
    (
        "prefs.large_file_note",
        "A large file opens without syntax highlighting.",
    ),
    ("udl.editor", "Define your language"),
    ("udl.name", "Name"),
    ("udl.extensions", "File extensions, space separated"),
    ("udl.line_comment", "Line comment"),
    ("udl.block_open", "Block comment open"),
    ("udl.block_close", "Block comment close"),
    ("udl.string_open", "String delimiter open"),
    ("udl.string_close", "String delimiter close"),
    ("udl.keywords", "Keyword lists, space separated"),
    ("udl.save", "Save"),
    ("udl.need_name", "The language needs a name."),
    ("udl.saved", "Saved the language {n}. It is active now."),
    ("udl.save_failed", "Could not write the language file: {e}"),
    ("validate.title", "Validate Shortcuts"),
    ("validate.clean", "No problems found."),
    ("validate.count", "{n} problem{n?s} found."),
    ("help.cmdline", "Command Line Arguments"),
    ("help.debug", "Debug Info"),
    ("help.check_updates", "Check for Updates..."),
    ("update.title", "Check for Updates"),
    (
        "update.checking",
        "Asking GitHub which release is newest...",
    ),
    (
        "update.uptodate",
        "MacPad++ {version} is the newest release.",
    ),
    (
        "update.uptodate_note",
        "Nothing was downloaded, and nothing on this machine was changed.",
    ),
    ("update.available", "{name} is available."),
    ("update.open_page", "Open the download page"),
    (
        "update.download_verify",
        "Download the files and verify them (nothing is installed)",
    ),
    ("update.staging", "Downloading the signed files..."),
    (
        "update.staged",
        "The files are downloaded, and their hashes match the signed manifest.",
    ),
    ("update.stage_failed", "The download did not complete:"),
    (
        "update.install_now",
        "Replace the files now (the program must restart)",
    ),
    ("update.applying", "Replacing the files..."),
    ("update.applied", "The files are replaced."),
    (
        "update.restart_note",
        "The version running now is the old one. Close and open MacPad++ to start the new one.",
    ),
    ("update.apply_failed", "The update was not installed:"),
    (
        "update.elevated_note",
        "This install lives in a folder that needs Administrator rights. Run MacPad-Setup.exe from the download page to update it; the updater does not replace files it may not write to.",
    ),
    (
        "update.run_installer",
        "Run the installer (Windows will ask for permission once)",
    ),
    (
        "update.handoff",
        "The installer is running. Finish it there, then restart MacPad++.",
    ),
    (
        "update.plan_replace",
        "{name} would be replaced (the current file is kept as {backup})",
    ),
    (
        "update.plan_elevated",
        "Administrator permission would be asked for once.",
    ),
    (
        "update.plan_local",
        "No elevation is needed: the files are in a folder this program can write to.",
    ),
    (
        "update.signed_list",
        "The files below are listed in a manifest signed by this project's release key, and verified by this build:",
    ),
    (
        "update.no_install_yet",
        "This version does not download or install anything. Open the download page to get the release.",
    ),
    (
        "update.untrusted_note",
        "The newest release publishes a list of files this build could not verify, so nothing from that list is shown:",
    ),
    ("update.failed", "The update check did not finish."),
    (
        "update.note",
        "MacPad++ never installs an update by itself. It says what is available and opens the page to get it.",
    ),
    ("prefs.updater_proxy", "Proxy for the update check:"),
    (
        "prefs.updater_proxy_default",
        "Leave empty to use the system proxy.",
    ),
    (
        "prefs.updater_proxy_note",
        "Used only by Help > Check for Updates. A proxy is written as http://host:port.",
    ),
    ("debug.version", "Version"),
    ("debug.executable", "Executable"),
    ("debug.config", "Settings folder"),
    ("debug.plugins", "Plugins folder"),
    ("debug.shortcuts", "Shortcuts file"),
    ("debug.theme", "Theme"),
    ("debug.language", "Language"),
    ("debug.open_docs", "Open documents"),
    ("debug.plugins_loaded", "Plugins loaded"),
    ("datetime.custom", "Insert Date/Time (Customized)"),
    (
        "datetime.hint",
        "strftime pattern. Write a literal slash as \\/.",
    ),
    ("datetime.preview", "Preview:"),
    ("datetime.invalid", "That pattern is not valid."),
    ("datetime.inserted", "Inserted {n}."),
    ("menu.context_title", "Edit Context Menu"),
    (
        "menu.context_hint",
        "Choose which items the editor's right-click menu shows.",
    ),
    (
        "edit.begin_end_set",
        "Selection start marked. Press again to select to the caret.",
    ),
    (
        "edit.begin_end_done",
        "Selected from the mark to the caret.",
    ),
    ("plugins.dir_opened", "Opened the plugins folder."),
    ("plugins.dir_failed", "Could not create the plugins folder."),
    ("plugins.import_failed", "Could not copy the plugin."),
    ("plugins.imported", "Imported the plugin: {n} command{n?s}."),
    ("view.sync_h_on", "Horizontal scrolling is synchronized."),
    (
        "view.sync_h_off",
        "Horizontal scrolling is not synchronized.",
    ),
    ("instance.moved", "Moved the file to a new instance."),
    ("instance.loaded", "Loaded the file in a new instance."),
    ("onselect.search", "Search on Internet"),
    ("onselect.engine", "Change Search Engine..."),
    (
        "onselect.engine_hint",
        "The selection is appended to this URL, percent-encoded.",
    ),
    ("onselect.open_file", "Open File"),
    ("onselect.open_folder", "Open Containing Folder in Explorer"),
    (
        "onselect.need_selection",
        "Select the text to act on first.",
    ),
    (
        "onselect.searched",
        "Searching the selection on the Internet.",
    ),
    ("onselect.folder_opened", "Opened the folder in Explorer."),
    ("onselect.no_such_file", "No such file: {n}"),
    ("onselect.no_such_folder", "No such folder: {n}"),
    ("redact.square", "Redact Selection \u{2588}"),
    ("redact.round", "Redact Selection \u{25cf}"),
    ("redact.none", "Select the text you want to redact."),
    ("redact.done", "{n} character{n?s} redacted."),
    ("column.begin_end", "Begin/End Select in Column Mode"),
    (
        "column.begun",
        "Column selection begun: arrow keys extend the rectangle.",
    ),
    ("column.ended", "Column selection ended."),
    ("edit.paste_special", "Paste Special"),
    ("edit.on_selection", "On Selection"),
    ("binary.copy", "Copy Binary Content"),
    ("binary.cut", "Cut Binary Content"),
    ("binary.paste", "Paste Binary Content"),
    ("binary.none", "Select the text to copy as hex."),
    ("binary.copied", "Copied the selection as hex."),
    ("binary.pasted", "Pasted the bytes."),
    ("binary.not_hex", "The clipboard is not a hex dump."),
    ("view.fold_level", "Fold Level"),
    ("view.unfold_level", "Unfold Level"),
    ("fold.level", "Folded to level {n}."),
    ("unfold.level", "Unfolded to level {n}."),
    ("view.fold_current", "Fold Current Level"),
    ("fold.current_level", "Folded the level {n} block{n?s}."),
    ("view.summary", "Summary..."),
    ("view.rtl_item", "Text Direction RTL"),
    ("view.ltr_item", "Text Direction LTR"),
    ("view.rtl", "Text direction is right to left."),
    ("view.ltr", "Text direction is left to right."),
    ("view.monitoring", "Monitoring (tail -f)"),
    (
        "monitor.on",
        "Following the file: appended lines will appear.",
    ),
    ("monitor.off", "Stopped following the file."),
    (
        "monitor.need_file",
        "Save the file first: there is nothing to follow.",
    ),
    ("monitor.appended", "The file grew by {n} character{n?s}."),
    ("monitor.gone", "Stopped following: {n} is gone."),
    ("print.preview_menu", "Print Preview..."),
    ("print.preview_title", "Print Preview"),
    ("print.preview_print", "Print"),
    ("print.preview_pages", "{n} page{n?s}"),
    ("complete.path_menu", "Path Completion"),
    ("complete.function_menu", "Function Completion"),
    ("complete.path_none", "Nothing matches that path."),
    (
        "complete.shown",
        "Completion: pick with Tab, dismiss with Escape.",
    ),
    (
        "complete.need_file",
        "Save the file first: path completion needs a folder.",
    ),
    ("complete.no_tags", "No tags file next to this document."),
    (
        "msg.no_scintilla",
        "This build has no native Scintilla, so plugins that message the editor will not work.",
    ),
    (
        "msg.scintilla_failed",
        "Could not create the native editor surface.",
    ),
    ("verdict.menu", "Plugin Compatibility..."),
    ("plugins.admin_title", "Plugins Admin..."),
    ("plugins.admin_search", "Search:"),
    ("plugins.admin_next", "Next"),
    ("plugins.admin_install", "Install"),
    ("plugins.float", "Float"),
    ("plugins.dock", "Dock back"),
    (
        "plugins.float_failed",
        "The floating window could not be created; the panel stays docked.",
    ),
    ("plugins.admin_update", "Update"),
    ("plugins.admin_activate", "Activate"),
    ("plugins.admin_deactivate", "Deactivate"),
    ("plugins.admin_remove", "Remove"),
    (
        "plugins.admin_no_repo",
        "MacPad++ has no plugin repository, so this build cannot install, update, activate or remove a plugin. To load a .dll you already have, use the Import command on the Plugin menu.",
    ),
    ("plugins.admin_list_version", "Plugin list version:"),
    ("plugins.admin_list_none", "none"),
    ("plugins.admin_repository", "Plugin list repository"),
    ("plugins.admin_repository_none", "no repository"),
    ("verdict.title", "Plugin Compatibility"),
    ("verdict.pick", "Choose a plugin DLL..."),
    (
        "verdict.pick_hint",
        "Pick a plugin DLL to read its imports.",
    ),
    ("verdict.loaded_hint", "Loaded plugins and any that failed:"),
    (
        "verdict.not_pe",
        "That file is not a Windows DLL I can read.",
    ),
    (
        "verdict.summary",
        "{n} imported DLLs, {m} imported functions.",
    ),
    (
        "verdict.no_flags",
        "Nothing here needs the editor, so nothing is flagged.",
    ),
    (
        "verdict.likely_ok",
        "This plugin does not send Scintilla messages, so it should work.",
    ),
    (
        "verdict.scintilla",
        "This plugin sends {n} Scintilla messages. Those commands will not work in MacPad++.",
    ),
    ("prefs.menu", "Preferences..."),
    ("prefs.title", "Preferences"),
    ("prefs.appearance", "Appearance"),
    ("prefs.syntax_theme", "Syntax theme"),
    ("prefs.ui_theme", "Interface theme"),
    ("prefs.theme_dark", "Dark"),
    ("prefs.theme_light", "Light"),
    ("prefs.theme_system", "System"),
    ("prefs.editor", "Editor"),
    ("prefs.font_size", "Font size"),
    ("prefs.tab_width", "Tab width"),
    ("prefs.line_numbers", "Show line numbers"),
    ("prefs.word_wrap", "Word wrap"),
    ("prefs.current_line", "Highlight the current line"),
    ("prefs.indent_guides", "Show indent guides"),
    ("prefs.match_brackets", "Match brackets"),
    ("prefs.behaviour", "Behaviour"),
    ("prefs.confirm_close", "Confirm closing an unsaved file"),
    (
        "prefs.restore_session",
        "Restore the last session at startup",
    ),
    ("prefs.tray", "Show the tray icon"),
    (
        "prefs.close_to_tray",
        "Closing the window keeps it in the tray",
    ),
    ("prefs.recent_max", "Recent files to keep"),
    ("prefs.plugins", "Plugins"),
    ("prefs.load_plugins", "Load plugins at startup"),
    (
        "prefs.plugins_restart",
        "Changing this takes effect at the next start.",
    ),
    ("prefs.language", "Language"),
    ("prefs.ui_language", "Interface language"),
    (
        "prefs.language_restart",
        "The interface language changes at the next start.",
    ),
    ("prefs.path", "Settings are saved to {path}"),
    ("encoding.reload_as", "Reload as code page"),
    ("encoding.open_as", "Open file as code page"),
    ("encoding.reloaded_as", "Reloaded as {n}."),
    ("encoding.opened_as", "Opened as {n}: {m} character{m?s}."),
    ("encoding.unsupported", "This build cannot decode {n}."),
    (
        "encoding.need_file",
        "Save the file first: there is nothing to re-read.",
    ),
    ("encoding.read_failed", "Could not read that file."),
    ("theme.import_menu", "Import style theme(s)..."),
    (
        "theme.imported",
        "Imported the theme: {a} style rules applied, {u} names had no match.",
    ),
    ("theme.no_styles", "That file has no styles in it."),
    ("theme.read_failed", "Could not read that file."),
    ("charrange.menu", "Find characters in range..."),
    ("charrange.title", "Find characters in range"),
    ("charrange.start", "Start"),
    ("charrange.end", "End"),
    ("charrange.up", "Up"),
    ("charrange.down", "Down"),
    ("charrange.find", "Find"),
    ("charrange.find_all", "Find All"),
    (
        "charrange.hint",
        "Hex, inclusive. A reversed pair is swapped.",
    ),
    (
        "charrange.bad_bounds",
        "Both bounds must be hex code points.",
    ),
    ("charrange.found", "Found {c} (U+{n})."),
    ("charrange.none", "No character in that range."),
    ("charrange.count", "{n} character{n?s} in that range."),
    ("project.panel1", "Project Panel 1"),
    ("project.panel2", "Project Panel 2"),
    ("project.panel3", "Project Panel 3"),
    ("project.panel", "Project {n}"),
    ("project.hide", "Hide this panel"),
    ("project.new", "New"),
    ("project.add_files", "Add Files"),
    ("project.open_all", "Open Project"),
    ("project.rename", "Rename"),
    ("project.remove", "Remove Project"),
    ("project.remove_file", "Remove File"),
    ("project.empty", "No projects. Press New."),
    ("project.no_files", "No files. Press Add Files."),
    ("project.created", "A project was added to panel {n}."),
    ("project.opened", "Opened {n} file{n?s}."),
    ("project.removed", "The project was removed."),
    (
        "project.file_removed",
        "The file was removed from the project.",
    ),
    ("project.files_added", "Added {n} file{n?s} to the project."),
    ("project.need_project", "Create a project first."),
    ("project.rename_title", "Rename Project"),
    ("project.name", "Name"),
    ("summary.title", "Summary"),
    ("summary.file", "File"),
    ("summary.path", "Path"),
    ("summary.size", "Size on disk"),
    ("summary.lines", "Lines"),
    ("summary.non_empty", "Non-empty lines"),
    ("summary.words", "Words"),
    ("summary.chars", "Characters"),
    ("summary.chars_no_space", "Characters (no spaces)"),
    ("summary.encoding", "Encoding"),
    ("summary.eol", "End of line"),
    ("summary.language", "Syntax"),
    ("summary.read_only", "Read-only"),
    ("summary.yes", "Yes"),
    ("summary.no", "No"),
    ("summary.unsaved", "Unsaved"),
    ("hash.menu", "Checksum"),
    ("hash.generate", "Generate..."),
    ("hash.from_file", "Generate from files..."),
    (
        "hash.from_selection",
        "Generate from selection into clipboard",
    ),
    ("hash.title", "{a}"),
    ("hash.text", "Text"),
    ("hash.digest", "Digest"),
    ("hash.copy", "Copy"),
    (
        "hash.selection_copied",
        "The {a} of the selection is on the clipboard.",
    ),
    ("hash.copied", "The {a} digest is on the clipboard."),
    ("hash.need_selection", "Select the text to hash first."),
    (
        "hash.need_file",
        "Save the file first: the digest is of the bytes on disk.",
    ),
    ("hash.file_copied", "{a} of the file: {n}"),
    ("hash.file_failed", "Could not read the file: {e}"),
    ("view.full_screen", "Toggle Full Screen Mode"),
    ("view.full_screen_on", "Full screen. F11 leaves it."),
    ("view.full_screen_off", "Left full screen."),
    ("view.post_it", "Post-It"),
    ("view.distraction", "Distraction Free Mode"),
    (
        "view.distraction_on",
        "Distraction free: the chrome is hidden.",
    ),
    (
        "view.distraction_off",
        "The menu bar, tabs and status bar are back.",
    ),
    ("view.always_on_top_item", "Always on Top"),
    ("view.always_on_top", "The window stays on top."),
    (
        "view.not_always_on_top",
        "The window no longer stays on top.",
    ),
    ("view.in_browser", "View in Browser"),
    ("browser.opened", "Opened in the browser."),
    ("browser.failed", "Could not write the page to view."),
    ("view.clone_to_other", "Clone to Other View"),
    (
        "msg.cloned_to_other_view",
        "The document is shown in both views.",
    ),
    (
        "msg.already_cloned",
        "That document is already in both views.",
    ),
    ("dlg.close", "Close"),
    (
        "about.tagline",
        "A text editor for developers, rewritten in Rust.",
    ),
    (
        "about.based",
        "Based on the ideas of Notepad++, with no shared code.",
    ),
    ("about.runs", "Runs on {os} ({arch})."),
    (
        "about.license",
        "MacPad++ is free software, released as open source under the GNU GPL v3. Copyright (C) 2026 Iulian Duminica.",
    ),
    ("tip.unsaved", "Unsaved changes"),
    ("tip.close_file", "Close this file"),
    ("tip.new_file", "New file"),
    ("tip.read_only", "Toggle read-only for this file"),
];

#[cfg(test)]
mod tests {

    #[test]
    fn an_empty_translation_falls_back_to_english() {
        let mut f = LocaleFile {
            lang: "fr".to_string(),
            strings: std::collections::HashMap::new(),
        };
        f.strings.insert("menu.file".to_string(), "".to_string());
        f.strings.insert("menu.view".to_string(), "   ".to_string());
        f.strings
            .insert("menu.search".to_string(), "Rechercher".to_string());
        let l = Translator::with_locale(&f);
        // The two holes show English rather than nothing.
        assert_eq!(l.tr("menu.file"), "File");
        assert_eq!(l.tr("menu.view"), "View");
        // A real translation still wins.
        assert_eq!(l.tr("menu.search"), "Rechercher");
        // And a formatted lookup goes through the same path, because every
        // caller of a string with slots asks for it through tr.
        assert!(!l.trf("menu.file", &[]).trim().is_empty());
    }

    /// The shipped files are the thing that ships, so they are read directly.
    /// Every key a locale carries, empty or not, must resolve to something with
    /// characters in it.
    #[test]
    fn no_shipped_locale_resolves_to_a_blank_label() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../localization");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).expect("the localization directory") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let locale: LocaleFile =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let l = Translator::with_locale(&locale);
            for k in locale.strings.keys() {
                checked += 1;
                assert!(
                    !l.tr(k).trim().is_empty(),
                    "{}: key {k} resolves to a blank label",
                    path.display()
                );
            }
        }
        assert!(
            checked > 1000,
            "expected the full tables, counted {checked}"
        );
    }
    use super::*;
    use std::collections::HashSet;

    fn english_keys() -> HashSet<&'static str> {
        ENGLISH.iter().map(|(k, _)| *k).collect()
    }

    #[test]
    fn english_table_has_no_duplicate_keys() {
        let mut seen = HashSet::new();
        for (k, _) in ENGLISH {
            assert!(seen.insert(*k), "duplicate key {k}");
        }
    }

    #[test]
    fn english_table_is_fully_populated() {
        for (k, v) in ENGLISH {
            assert!(!v.is_empty(), "empty value for {k}");
            assert_ne!(*k, *v, "{k} maps to itself");
        }
        assert!(ENGLISH.len() > 60, "expected a full menu table");
    }

    #[test]
    fn missing_key_falls_back_to_the_key() {
        let tr = Translator::english();
        assert_eq!(tr.tr("no.such.key"), "no.such.key");
        assert_eq!(tr.tr("menu.file"), "File");
    }

    #[test]
    fn placeholders_are_substituted() {
        let tr = Translator::english();
        assert_eq!(
            tr.trf("status.ln_col", &[("ln", "12"), ("col", "3")]),
            "Ln 12, Col 3"
        );
        assert_eq!(tr.trf("msg.replaced_n", &[("n", "7")]), "Replaced 7");
        // Unknown placeholders are left alone.
        assert_eq!(tr.trf("msg.replaced_n", &[]), "Replaced {n}");
    }

    #[test]
    fn one_takes_the_singular_form() {
        // The bug this guards: a status line that said "1 lines hidden".
        let tr = Translator::english();
        assert_eq!(tr.trf("hide.done", &[("n", "1")]), "1 line hidden.");
        assert_eq!(tr.trf("hide.done", &[("n", "2")]), "2 lines hidden.");
        assert_eq!(tr.trf("hide.done", &[("n", "0")]), "0 lines hidden.");
        assert_eq!(
            tr.trf("status.lines", &[("n", "1")]),
            "1 line",
            "the status bar, the most visible instance"
        );
        assert_eq!(tr.trf("status.lines", &[("n", "40")]), "40 lines");
    }

    #[test]
    fn an_irregular_plural_is_written_not_derived() {
        // "match" -> "matches" needs `es`, and the code cannot know that; the
        // string says so.
        let tr = Translator::english();
        assert_eq!(tr.trf("msg.matches_n", &[("n", "1")]), "1 match");
        assert_eq!(tr.trf("msg.matches_n", &[("n", "9")]), "9 matches");
    }

    #[test]
    fn each_count_in_one_string_pluralises_on_its_own() {
        // "1 file, 3 matches" is right and no single plural flag can say it, so
        // every marker reads its own argument.
        let tr = Translator::english();
        assert_eq!(
            tr.trf("msg.scan_progress", &[("files", "1"), ("matches", "3")]),
            "1 file, 3 matches"
        );
        assert_eq!(
            tr.trf("msg.scan_progress", &[("files", "4"), ("matches", "1")]),
            "4 files, 1 match"
        );
        assert_eq!(
            tr.trf("msg.scan_progress", &[("files", "1"), ("matches", "1")]),
            "1 file, 1 match"
        );
    }

    #[test]
    fn the_plural_rule_is_per_language() {
        let fr = Translator::with_locale(&LocaleFile {
            lang: "fr".into(),
            strings: HashMap::new(),
        });
        // French counts 0 as singular: "0 fichier", not "0 fichiers".
        assert!(!fr.is_plural(0), "French 0 is singular");
        assert!(!fr.is_plural(1));
        assert!(fr.is_plural(2));
        assert!(fr.is_plural(-2), "the sign does not change the form");

        let zh = Translator::with_locale(&LocaleFile {
            lang: "zh-CN".into(),
            strings: HashMap::new(),
        });
        // Chinese has no plural form; a translator there writes no marker at all.
        assert!(!zh.is_plural(0));
        assert!(!zh.is_plural(5));

        let en = Translator::english();
        assert!(!en.is_plural(1));
        assert!(en.is_plural(0));
        assert!(en.is_plural(2));
    }

    #[test]
    fn a_marker_on_a_non_numeric_argument_is_left_visible() {
        // The value is still substituted; what stays is the marker, because a
        // marker naming something that is not a number is a mistake in the string
        // and showing it beats silently dropping the plural suffix.
        let tr = Translator::english();
        assert_eq!(
            tr.trf("hide.done", &[("n", "abc")]),
            "abc line{n?s} hidden."
        );
        // With no argument at all, both the placeholder and the marker show.
        assert_eq!(tr.trf("hide.done", &[]), "{n} line{n?s} hidden.");
    }

    #[test]
    fn no_count_string_still_uses_the_parenthesised_plural() {
        // "line(s)" reads badly at 1 and at 2; the marker replaced it everywhere
        // a count governs a noun. The survivors are menu labels with no count,
        // where the parentheses are Notepad++'s own wording and there is no
        // number to agree with - "Import plugin(s)..." is the item that imports
        // one plugin or several, and the code cannot know which the user will
        // pick. "Space character(s)" is the Indentation page's radio: it names
        // what the indent is made of, and one indent may be one space or several.
        let offenders: Vec<&str> = ENGLISH
            .iter()
            .filter(|(_, v)| v.contains("(s)") || v.contains("(n)"))
            .map(|(k, _)| *k)
            .collect();
        assert_eq!(
            offenders,
            vec!["prefs.lt_space_char", "plugins.import", "theme.import_menu"],
            "only menu labels with no count may keep the form"
        );
    }

    #[test]
    fn every_marker_names_a_placeholder_the_string_also_uses() {
        // `{files?s}` in a string with no `{files}` is dead text that will show up
        // as a literal once the count is plural.
        let re = regex::Regex::new(r"\{([a-z_]+)\?").unwrap();
        for (key, text) in ENGLISH {
            for cap in re.captures_iter(text) {
                let name = &cap[1];
                assert!(
                    text.contains(&format!("{{{name}}}")),
                    "{key}: marker for {name} but the string has no {{{name}}}"
                );
            }
        }
    }

    #[test]
    fn a_locale_overrides_english_and_inherits_the_rest() {
        let mut strings = HashMap::new();
        strings.insert("menu.file".to_string(), "Datei".to_string());
        let tr = Translator::with_locale(&LocaleFile {
            lang: "de".into(),
            strings,
        });
        assert_eq!(tr.tr("menu.file"), "Datei");
        assert_eq!(tr.tr("menu.edit"), "Edit", "untranslated key falls back");
        assert_eq!(tr.lang(), "de");
        assert!(
            tr.strings.len() >= ENGLISH.len(),
            "the fallback is included"
        );
    }

    #[test]
    fn every_shipped_locale_parses_and_uses_known_keys() {
        let dir = shipped_dir();
        let entries =
            std::fs::read_dir(&dir).unwrap_or_else(|_| panic!("missing {}", dir.display()));
        let keys = english_keys();
        let mut count = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            count += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            let locale: LocaleFile =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!locale.lang.is_empty(), "{} has no lang", path.display());
            for k in locale.strings.keys() {
                assert!(
                    keys.contains(k.as_str()),
                    "{}: unknown key {k}",
                    path.display()
                );
            }
        }
        assert!(
            count >= 3,
            "expected at least 3 shipped locales, found {count}"
        );
    }

    #[test]
    fn every_shipped_locale_covers_the_whole_english_table() {
        // The direction the test above does not check. A locale that translates
        // 674 of 743 keys parses, passes that test, and shows 69 strings in
        // English — which looks like a finished file in a file list. Only
        // counting in this direction finds it, and it found exactly that.
        let dir = shipped_dir();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let locale: LocaleFile =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let have: HashSet<&str> = locale.strings.keys().map(|s| s.as_str()).collect();
            let missing: Vec<&str> = ENGLISH
                .iter()
                .map(|(k, _)| *k)
                .filter(|k| !have.contains(k))
                .collect();
            assert!(
                missing.is_empty(),
                "{}: {} English keys are untranslated, starting with {:?}",
                path.display(),
                missing.len(),
                &missing[..missing.len().min(8)]
            );
        }
    }

    /// The locale files are written by a script, and the script builds non-ASCII
    /// words from code points, because a PowerShell 5.1 script read as ANSI turns
    /// a literal umlaut into two characters. Code points are safe to transmit and
    /// easy to mistype: `0x65` for `0x75` turns "panneaux" into "paneaux", and the
    /// file still parses, the key is still known, and the mojibake test below sees
    /// nothing wrong - the string is valid Unicode. It is simply not a word.
    ///
    /// So the accented words the script writes by number are pinned here as the
    /// words they have to be. The only thing that catches a mistyped code point is
    /// a reader who knows the language, and this test is that reader.
    #[test]
    fn the_accented_words_the_script_builds_by_number_are_real_words() {
        let fr = shipped("fr");
        let note = fr.strings.get("plugins.dock_note").expect("fr dock_note");
        assert!(note.contains("Panneaux"), "French panels: {note}");
        assert!(note.contains("fenêtres"), "French windows: {note}");
        assert!(note.contains("cliquez"), "French click: {note}");
        assert!(note.contains("panneau."), "French panel: {note}");
        // The two typos a code-point array actually made here, named so they
        // cannot come back: a dropped `u` twice, and a doubled verb ending.
        assert!(!note.contains("Paneaux"), "the dropped u: {note}");
        assert!(!note.contains("fenétres"), "the dropped u again: {note}");
        assert!(!note.contains("cliquezez"), "the doubled ending: {note}");

        let de = shipped("de");
        let dnote = de.strings.get("plugins.dock_note").expect("de dock_note");
        assert!(dnote.contains("geöffnete"), "German opened: {dnote}");
        assert!(dnote.contains("unterstützt"), "German supported: {dnote}");

        let zh = shipped("zh-CN");
        let znote = zh.strings.get("plugins.dock_note").expect("zh dock_note");
        assert!(znote.contains("拖拽"), "Chinese drag: {znote}");
        assert!(
            znote.contains("浮动窗口"),
            "Chinese floating window: {znote}"
        );

        // The strings from earlier locale rounds, pinned for the same reason.
        let d = &de.strings["plugins.admin_no_repo"];
        assert!(d.contains("Repository"), "German repository: {d}");
        let f = &fr.strings["plugins.admin_update"];
        assert!(
            f.contains("jour") && f.contains("Mettre"),
            "French update: {f}"
        );
        let f2 = &fr.strings["plugins.admin_deactivate"];
        assert!(f2.contains("sactiver"), "French deactivate: {f2}");
        let f3 = &fr.strings["lang.udl_collection"];
        assert!(f3.contains("langages"), "French languages: {f3}");

        // The About dialog's licence sentence, added when the LICENSE file was
        // re-pointed at the project's own holder. The German verb carries an
        // umlaut and the French words carry accents, and the script that writes
        // them had already double-encoded one of them: a UTF-8 byte pair pasted
        // into a string that is then encoded as UTF-8 again arrives as
        // "verÃ¶ffentlicht". The mojibake test sees that one; these catch the
        // plain mistypes.
        let dlic = &de.strings["about.license"];
        assert!(dlic.contains("veröffentlicht"), "German published: {dlic}");
        assert!(
            dlic.contains("Freie Software"),
            "German free software: {dlic}"
        );
        let flic = &fr.strings["about.license"];
        assert!(flic.contains("publié"), "French published: {flic}");
        assert!(
            flic.contains("logiciel libre"),
            "French free software: {flic}"
        );
        let fb = &fr.strings["about.based"];
        assert!(fb.contains("Inspiré"), "French inspired: {fb}");
        assert!(fb.contains("idées"), "French ideas: {fb}");
    }

    /// One locale file, read from the shipped directory.
    fn shipped(lang: &str) -> LocaleFile {
        let path = shipped_dir().join(format!("{lang}.json"));
        let text = std::fs::read_to_string(&path).unwrap();
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }
    #[test]
    fn no_locale_string_is_mojibake() {
        // German text stored as UTF-8 bytes, read once as Windows-1252 and saved
        // again, arrives as "Ã–ffnen" for "Öffnen". It parses, its key is known,
        // and it is unreadable on screen. `Ã` is not a German letter, so its
        // presence is the signature.
        let dir = shipped_dir();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let locale: LocaleFile =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for (k, v) in &locale.strings {
                assert!(
                    !v.contains('Ã') && !v.contains('Â') && !v.contains("â€"),
                    "{}: {k} looks like mojibake: {v}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn every_key_the_ui_asks_for_exists_in_english() {
        // The UI calls i18n::t("...") and i18n::trf("...", ...). Scan the
        // sources so a typo in a key is a test failure, not a blank menu.
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let re = regex_lite();
        let keys = english_keys();
        let mut used = 0usize;
        for entry in std::fs::read_dir(&src).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            // This module's own doc examples mention keys; they are not UI use.
            if path.file_name().and_then(|n| n.to_str()) == Some("i18n.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for cap in re.captures_iter(&text) {
                let key = &cap[1];
                assert!(
                    keys.contains(key),
                    "{}: {key} is not in the English table",
                    path.display()
                );
                used += 1;
            }
        }
        assert!(used > 40, "expected the UI to use many keys, found {used}");
    }

    /// Minimal scanner: `i18n::t("key")` / `i18n::trf("key"`.
    fn regex_lite() -> regex::Regex {
        regex::Regex::new(r#"i18n::t[rf]*\(\s*"([a-z][a-z0-9_.]*)""#).unwrap()
    }

    #[test]
    fn locale_discovery_finds_the_shipped_files() {
        let dirs = vec![shipped_dir()];
        let langs = Translator::available(&dirs);
        assert!(langs.iter().any(|l| l == "de"), "langs: {langs:?}");
        let tr = Translator::load("de", &dirs).expect("de.json should load");
        assert_eq!(tr.tr("menu.file"), "Datei");
        assert!(Translator::load("xx", &dirs).is_none());
        assert_eq!(
            Translator::load("en", &dirs).unwrap().tr("menu.file"),
            "File"
        );
    }

    #[test]
    fn language_names_are_native() {
        assert_eq!(language_name("de"), "Deutsch");
        assert_eq!(language_name("zh-CN"), "简体中文");
        assert_eq!(language_name("xx"), "xx");
    }

    #[test]
    fn the_global_translator_can_be_switched() {
        set_translator(Translator::english());
        assert_eq!(t("menu.file"), "File");
        set_translator(Translator::with_locale(&LocaleFile {
            lang: "fr".into(),
            strings: [("menu.file".to_string(), "Fichier".to_string())]
                .into_iter()
                .collect(),
        }));
        assert_eq!(t("menu.file"), "Fichier");
        assert_eq!(language(), "fr");
        set_translator(Translator::english());
        assert_eq!(t("menu.file"), "File");
    }
}
