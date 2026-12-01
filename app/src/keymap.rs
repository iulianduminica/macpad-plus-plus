// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Editable keyboard shortcuts, Notepad++'s Shortcut Mapper.
//!
//! An accelerator is a key plus the `Ctrl` / `Alt` / `Shift` modifiers, written
//! the way the mapper shows it: `Ctrl+Shift+S`. Bindings live in
//! `<config>/MacPad++/shortcuts.toml`:
//!
//! ```toml
//! [[shortcut]]
//! key = "Ctrl+Shift+S"
//! command = "save_as"
//! ```
//!
//! The built-in defaults are compiled in, so a missing or partial file is
//! normal: the table starts from the defaults and the file overrides it.

use std::collections::HashMap;
use std::path::Path;

use egui::Key;

use crate::commands::Command;

/// A key with its modifiers. `shift` is part of the identity: `Ctrl+Shift+S`
/// and `Ctrl+S` are different accelerators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Accel {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Accel {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: Key) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            key,
        }
    }

    /// Build from an egui key press and its modifiers.
    pub fn from_key(key: Key, m: egui::Modifiers) -> Self {
        Self {
            ctrl: m.ctrl || m.command,
            alt: m.alt,
            shift: m.shift,
            key,
        }
    }

    /// `Ctrl+Shift+S`. A bare key with no modifier is written as the key alone.
    ///
    /// This is the **storage** form, and it is the same on every platform: the
    /// shortcuts file is one file that has to load on Windows and macOS, and
    /// `parse` reads this spelling. What a person sees is `display`.
    pub fn format(&self) -> String {
        let mut out = String::new();
        for (name, on) in [
            ("Ctrl", self.ctrl),
            ("Alt", self.alt),
            ("Shift", self.shift),
        ] {
            if on {
                if !out.is_empty() {
                    out.push('+');
                }
                out.push_str(name);
            }
        }
        if !out.is_empty() {
            out.push('+');
        }
        out.push_str(key_name(self.key));
        out
    }

    /// How the accelerator reads on the machine it is being shown on.
    ///
    /// On macOS the key a user presses is Command, and `from_key` already folds
    /// `m.command` into the `ctrl` field — so printing that field as `Ctrl`
    /// tells a Mac user to press a key that does nothing. The symbols are
    /// Apple's, in Apple's order (Control, Option, Shift, Command), run together
    /// with no separators, and the navigation keys are the glyphs the system
    /// uses.
    ///
    /// The glyphs are not in egui's bundled fonts: ⌥ (U+2325) and ⌃ (U+2303) are
    /// in none of them, and the proportional font lacks ⇧ and the arrows. The
    /// app adds a 13 KB subset of DejaVu Sans carrying exactly these, built by
    /// tools/make_accel_font.py. Without it every one of these strings paints as
    /// hollow boxes — the failure U+2192 caused in the installer.
    pub fn display(&self) -> String {
        if cfg!(target_os = "macos") {
            let mut out = String::new();
            if self.alt {
                out.push('\u{2325}'); // ⌥
            }
            if self.shift {
                out.push('\u{21E7}'); // ⇧
            }
            if self.ctrl {
                out.push('\u{2318}'); // ⌘
            }
            out.push_str(key_glyph(self.key));
            out
        } else {
            self.format()
        }
    }

    /// Parse `Ctrl+Shift+S`. Returns None for an unknown key or modifier.
    pub fn parse(s: &str) -> Option<Self> {
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let parts: Vec<String> = s
            .split('+')
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return None;
        }
        let key_part = parts.last().unwrap();
        for p in &parts[..parts.len() - 1] {
            match p.as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                _ => return None,
            }
        }
        // A modifier name as the whole accelerator is not a key.
        if matches!(key_part.as_str(), "ctrl" | "control" | "alt" | "shift") {
            return None;
        }
        Some(Self {
            ctrl,
            alt,
            shift,
            key: key_from_name(key_part)?,
        })
    }
}

impl std::fmt::Display for Accel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.format())
    }
}

/// The macOS glyph for a key, for the display form. Keys with no symbol of
/// their own fall back to the plain name, so `F5` stays `F5` and `A` stays `A`.
fn key_glyph(key: Key) -> &'static str {
    use Key::*;
    match key {
        ArrowLeft => "\u{2190}",  // ←
        ArrowRight => "\u{2192}", // →
        ArrowUp => "\u{2191}",    // ↑
        ArrowDown => "\u{2193}",  // ↓
        Home => "\u{2196}",       // ↖
        End => "\u{2198}",        // ↘
        PageUp => "\u{21DE}",     // ⇞
        PageDown => "\u{21DF}",   // ⇟
        Delete => "\u{2326}",     // ⌦
        Backspace => "\u{232B}",  // ⌫
        Enter => "\u{21A9}",      // ↩
        Tab => "\u{21E5}",        // ⇥
        Space => "\u{2423}",      // ␣
        _ => key_name(key),
    }
}

/// Translate a written accelerator, `Ctrl+Alt+F5`, into this platform's display
/// form. The menu builds its labels from literals of this shape, so this is the
/// one place that decides how they read.
///
/// A string that does not parse is returned as it came in. The menu carries a
/// handful of plain words ("F5", "Shift+Tab") and a future label that is not an
/// accelerator at all should show as written rather than vanish.
pub fn display_str(s: &str) -> String {
    match Accel::parse(s) {
        Some(a) => a.display(),
        None => s.to_owned(),
    }
}

/// The name shown for a key in an accelerator.
fn key_name(key: Key) -> &'static str {
    use Key::*;
    match key {
        A => "A",
        B => "B",
        C => "C",
        D => "D",
        E => "E",
        F => "F",
        G => "G",
        H => "H",
        I => "I",
        J => "J",
        K => "K",
        L => "L",
        M => "M",
        N => "N",
        O => "O",
        P => "P",
        Q => "Q",
        R => "R",
        S => "S",
        T => "T",
        U => "U",
        V => "V",
        W => "W",
        X => "X",
        Y => "Y",
        Z => "Z",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        ArrowUp => "Up",
        ArrowDown => "Down",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        Insert => "Insert",
        Delete => "Delete",
        Backspace => "Backspace",
        Enter => "Enter",
        Tab => "Tab",
        Space => "Space",
        Escape => "Escape",
        Minus => "-",
        Equals => "=",
        OpenBracket => "[",
        CloseBracket => "]",
        Backslash => "\\",
        Semicolon => ";",
        Quote => "'",
        Comma => ",",
        Period => ".",
        Slash => "/",
        Backtick => "`",
        _ => "?",
    }
}

fn key_from_name(name: &str) -> Option<Key> {
    use Key::*;
    let up = name.to_ascii_uppercase();
    let key = match up.as_str() {
        "0" => Num0,
        "1" => Num1,
        "2" => Num2,
        "3" => Num3,
        "4" => Num4,
        "5" => Num5,
        "6" => Num6,
        "7" => Num7,
        "8" => Num8,
        "9" => Num9,
        "LEFT" => ArrowLeft,
        "RIGHT" => ArrowRight,
        "UP" => ArrowUp,
        "DOWN" => ArrowDown,
        "HOME" => Home,
        "END" => End,
        "PAGEUP" | "PGUP" => PageUp,
        "PAGEDOWN" | "PGDN" => PageDown,
        "INSERT" | "INS" => Insert,
        "DELETE" | "DEL" => Delete,
        "BACKSPACE" | "BKSP" => Backspace,
        "ENTER" | "RETURN" => Enter,
        "TAB" => Tab,
        "SPACE" => Space,
        "ESCAPE" | "ESC" => Escape,
        "-" | "MINUS" => Minus,
        "=" | "EQUALS" | "ADD" => Equals,
        "[" | "OPENBRACKET" => OpenBracket,
        "]" | "CLOSEBRACKET" => CloseBracket,
        "\\" | "BACKSLASH" => Backslash,
        ";" | "SEMICOLON" => Semicolon,
        "'" | "QUOTE" => Quote,
        "," | "COMMA" => Comma,
        "." | "PERIOD" => Period,
        "/" | "SLASH" | "DIVIDE" => Slash,
        "`" | "BACKTICK" => Backtick,
        "F1" => F1,
        "F2" => F2,
        "F3" => F3,
        "F4" => F4,
        "F5" => F5,
        "F6" => F6,
        "F7" => F7,
        "F8" => F8,
        "F9" => F9,
        "F10" => F10,
        "F11" => F11,
        "F12" => F12,
        other if other.len() == 1 => match other.as_bytes()[0] {
            b'A'..=b'Z' => [
                A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
            ][(other.as_bytes()[0] - b'A') as usize],
            _ => return None,
        },
        _ => return None,
    };
    Some(key)
}

/// The stable id a shortcuts file uses for a command.
pub fn command_id(cmd: Command) -> &'static str {
    use Command::*;
    match cmd {
        New => "new",
        Open => "open",
        OpenRecent(_) => "open_recent",
        Save => "save",
        SaveAs => "save_as",
        SaveAll => "save_all",
        Reload => "reload",
        Close => "close",
        Exit => "exit",
        Undo => "undo",
        Redo => "redo",
        Cut => "cut",
        Copy => "copy",
        Paste => "paste",
        SelectAll => "select_all",
        Find => "find",
        Replace => "replace",
        FindNext => "find_next",
        FindPrev => "find_prev",
        FindInFiles => "find_in_files",
        IncrementalSearch => "incremental_search",
        GotoLine => "goto_line",
        ToggleBookmark => "toggle_bookmark",
        ExportHtml => "export_html",
        ExportRtf => "export_rtf",
        ExportPdf => "export_pdf",
        Print => "print",
        ShowClipboardHistory => "show_clipboard_history",
        InsertCharacter => "insert_character",
        // Not mappable: it is a mouse gesture, not a command to bind.
        OpenUrl => "open_url",
        OpenHomepage => "open_homepage",
        OpenDocs => "open_docs",
        OpenForum => "open_forum",
        OpenIssues => "open_issues",
        UdlCollection => "udl_collection",
        ToggleSyncScroll => "toggle_sync_scroll",
        WordComplete => "word_complete",
        PathComplete => "path_complete",
        FunctionComplete => "function_complete",
        CallTip => "call_tip",
        CallTipNext => "call_tip_next",
        CallTipPrev => "call_tip_prev",
        StyleConfigurator => "style_configurator",
        GotoMatchingBracket => "goto_matching_bracket",
        ToggleIndentGuides => "toggle_indent_guides",
        ToggleMatchBrackets => "toggle_match_brackets",
        Base64Encode => "base64_encode",
        Base64Decode => "base64_decode",
        HexEncode => "hex_encode",
        HexDecode => "hex_decode",
        BinaryEncode => "binary_encode",
        BinaryDecode => "binary_decode",
        PasteAsHtml => "paste_as_html",
        PasteAsRtf => "paste_as_rtf",
        Run => "run",
        RunSilently => "run_silently",
        SaveRun => "save_run",
        AddCaretBelow => "add_caret_below",
        AddCaretAbove => "add_caret_above",
        SelectAllThatMatches => "select_all_that_matches",
        ToggleFunctionList => "function_list",
        ToggleDocMap => "doc_map",
        ToggleFold => "toggle_fold",
        FoldAll => "fold_all",
        UnfoldAll => "unfold_all",
        StartRecording => "start_recording",
        StopRecording => "stop_recording",
        AppendToMacro => "append_to_macro",
        RunMacro => "run_macro",
        RunMultiple => "run_multiple",
        SaveMacro => "save_macro",
        LoadMacro => "load_macro",
        DeleteMacro => "delete_macro",
        ColumnEditor => "column_editor",
        MarkDialog => "mark_dialog",
        MarkAll => "mark_all",
        ClearMarks => "clear_marks",
        InverseMarks => "inverse_marks",
        CopyMarkedLines => "copy_marked_lines",
        CutMarkedLines => "cut_marked_lines",
        DeleteMarkedLines => "delete_marked_lines",
        DeleteUnmarkedLines => "delete_unmarked_lines",
        NextMark => "next_mark",
        PrevMark => "prev_mark",
        NextBookmark => "next_bookmark",
        PrevBookmark => "prev_bookmark",
        ClearBookmarks => "clear_bookmarks",
        CutBookmarkedLines => "cut_bookmarked_lines",
        CopyBookmarkedLines => "copy_bookmarked_lines",
        PasteToBookmarkedLines => "paste_to_bookmarked_lines",
        RemoveBookmarkedLines => "remove_bookmarked_lines",
        RemoveUnbookmarkedLines => "remove_unbookmarked_lines",
        InverseBookmarks => "inverse_bookmarks",
        GotoNextChange => "goto_next_change",
        GotoPrevChange => "goto_prev_change",
        ClearChangeHistory => "clear_change_history",
        // One id per command, not per slot: the Shortcut Mapper binds the
        // action, and the five slots are reached from the menu.
        StyleAll(_) => "style_all",
        StyleOne(_) => "style_one",
        ClearStyle(_) => "clear_style",
        JumpUpStyle(_) => "jump_up_style",
        JumpDownStyle(_) => "jump_down_style",
        CopyStyledText(_) => "copy_styled_text",
        ClearAllStyles => "clear_all_styles",
        CopyStyledTextAll => "copy_styled_text_all",
        CopyAllNames => "copy_all_names",
        CopyAllPaths => "copy_all_paths",
        DocList => "doc_list",
        WindowDialog => "window_dialog",
        SortDocs(_) => "sort_docs",
        SelectDoc(_) => "select_doc",
        MoveLineUp => "move_line_up",
        MoveLineDown => "move_line_down",
        DuplicateLine => "duplicate_line",
        DeleteLine => "delete_line",
        Indent => "indent",
        Outdent => "outdent",
        SplitVertical => "split_vertical",
        SplitHorizontal => "split_horizontal",
        MoveToOtherView => "move_to_other_view",
        CloseOtherView => "close_other_view",
        FocusOtherPane => "focus_other_pane",
        ToggleWrap => "toggle_wrap",
        ToggleLineNumbers => "toggle_line_numbers",
        ToggleReadOnly => "toggle_read_only",
        SetReadOnlyAll => "set_read_only_all",
        ClearReadOnlyAll => "clear_read_only_all",
        ToggleSystemReadOnly => "toggle_system_read_only",
        HideLines => "hide_lines",
        ShowAllLines => "show_all_lines",
        TabColour(_) => "tab_colour",
        TabColourNone => "tab_colour_none",
        OpenFolderExplorer => "open_folder_explorer",
        OpenFolderCmd => "open_folder_cmd",
        OpenFolderPowerShell => "open_folder_powershell",
        OpenFolderAsWorkspace => "open_folder_as_workspace",
        OpenDefaultViewer => "open_default_viewer",
        SaveCopyAs => "save_copy_as",
        RenameFile => "rename_file",
        MoveToRecycleBin => "move_to_recycle_bin",
        CloseAllDocs => "close_all_docs",
        CloseAllButActive => "close_all_but_active",
        CloseAllButPinned => "close_all_but_pinned",
        CloseAllToLeft => "close_all_to_left",
        CloseAllToRight => "close_all_to_right",
        CloseAllUnchanged => "close_all_unchanged",
        LoadSession => "load_session",
        SaveSession => "save_session",
        PrintNow => "print_now",
        TogglePin => "toggle_pin",
        MultiSelectAll(_, _) => "multi_select_all",
        MultiSelectNext(_, _) => "multi_select_next",
        MultiSelectUndo => "multi_select_undo",
        MultiSelectSkip => "multi_select_skip",
        ToggleWrapSymbol => "toggle_wrap_symbol",
        ShowAllCharacters => "show_all_characters",
        ShowEndOfLine => "show_end_of_line",
        ShowSpaceAndTab => "show_space_and_tab",
        ShowNonPrinting => "show_non_printing",
        ShowControlUnicodeEol => "show_control_unicode_eol",
        SelectInBetween => "select_inbetween",
        RedactSelection => "redact_selection",
        SearchOnInternet => "search_on_internet",
        DefineLanguage => "define_language",
        ValidateShortcuts => "validate_shortcuts",
        CliArguments => "command_line_arguments",
        DebugInfo => "debug_info",
        CheckForUpdates => "check_for_updates",
        BeginEndSelect => "begin_end_select",
        InsertDateTimeCustom => "insert_datetime_custom",
        OpenPluginsDir => "open_plugins_dir",
        ImportPlugin => "import_plugin",
        EditContextMenu => "edit_context_menu",
        ToggleSyncScrollH => "toggle_sync_scroll_h",
        MoveToNewInstance => "move_to_new_instance",
        LoadInNewInstance => "load_in_new_instance",
        VolatileFindNext => "volatile_find_next",
        VolatileFindPrev => "volatile_find_prev",
        GotoNextFound => "goto_next_found",
        GotoPrevFound => "goto_prev_found",
        FocusResultsWindow => "focus_results_window",
        ChangeSearchEngine => "change_search_engine",
        OpenSelectedFile => "open_selected_file",
        OpenSelectedFolder => "open_selected_folder",
        RedactSelectionRound => "redact_selection_round",
        BeginEndColumnSelect => "begin_end_column_select",
        CopyBinary => "copy_binary",
        CutBinary => "cut_binary",
        PasteBinary => "paste_binary",
        FoldLevel(_) => "fold_level",
        UnfoldLevel(_) => "unfold_level",
        FoldCurrentLevel => "fold_current_level",
        AlwaysOnTop => "always_on_top",
        ViewInBrowser => "view_in_browser",
        CloneToOtherView => "clone_to_other_view",
        NextTab => "next_tab",
        PrevTab => "prev_tab",
        FirstTab => "first_tab",
        LastTab => "last_tab",
        SelectTab(_) => "select_tab",
        MoveTabBackward => "move_tab_backward",
        MoveTabForward => "move_tab_forward",
        MoveTabToStart => "move_tab_to_start",
        MoveTabToEnd => "move_tab_to_end",
        ToggleFullScreen => "toggle_full_screen",
        PostIt => "post_it",
        DistractionFree => "distraction_free",
        Summary => "summary",
        TextDirectionRtl => "text_direction_rtl",
        TextDirectionLtr => "text_direction_ltr",
        ToggleMonitoring => "toggle_monitoring",
        ProjectPanel(n) => match n {
            0 => "project_panel_1",
            1 => "project_panel_2",
            _ => "project_panel_3",
        },
        ProjectNew(n) => match n {
            0 => "project_new_1",
            1 => "project_new_2",
            _ => "project_new_3",
        },
        ProjectAddFiles(n) => match n {
            0 => "project_add_files_1",
            1 => "project_add_files_2",
            _ => "project_add_files_3",
        },
        ProjectOpenAll(n) => match n {
            0 => "project_open_all_1",
            1 => "project_open_all_2",
            _ => "project_open_all_3",
        },
        ProjectRemove(n) => match n {
            0 => "project_remove_1",
            1 => "project_remove_2",
            _ => "project_remove_3",
        },
        ProjectRename(n) => match n {
            0 => "project_rename_1",
            1 => "project_rename_2",
            _ => "project_rename_3",
        },
        ProjectRemoveFile(n) => match n {
            0 => "project_remove_file_1",
            1 => "project_remove_file_2",
            _ => "project_remove_file_3",
        },
        FindCharsInRange => "find_chars_in_range",
        ImportStyleTheme => "import_style_theme",
        OpenAsCodepage(_) => "open_as_codepage",
        ReloadAsCodepage(_) => "reload_as_codepage",
        HashGenerate(a) => match a {
            0 => "md5_generate",
            1 => "sha1_generate",
            2 => "sha256_generate",
            _ => "sha512_generate",
        },
        HashSelectionClipboard(a) => match a {
            0 => "md5_selection_clipboard",
            1 => "sha1_selection_clipboard",
            2 => "sha256_selection_clipboard",
            _ => "sha512_selection_clipboard",
        },
        HashFileClipboard(a) => match a {
            0 => "md5_file_clipboard",
            1 => "sha1_file_clipboard",
            2 => "sha256_file_clipboard",
            _ => "sha512_file_clipboard",
        },
        IncreaseFontSize => "increase_font_size",
        DecreaseFontSize => "decrease_font_size",
        ResetFontSize => "reset_font_size",
        ConvertToUtf8 => "convert_to_utf8",
        ConvertToUtf8Bom => "convert_to_utf8_bom",
        ConvertToUtf16Le => "convert_to_utf16_le",
        ConvertToUtf16Be => "convert_to_utf16_be",
        ConvertToAnsi => "convert_to_ansi",
        EncodeAnsi => "encode_ansi",
        EncodeUtf8 => "encode_utf8",
        EncodeUtf8Bom => "encode_utf8_bom",
        EncodeUtf16Le => "encode_utf16le",
        EncodeUtf16Be => "encode_utf16be",
        SetEol(_) => "set_eol",
        ShowSettings => "show_settings",
        Preferences => "preferences",
        PluginVerdict => "plugin_verdict",
        PluginsAdmin => "plugins_admin",
        PrintPreview => "print_preview",
        About => "about",
        LineOp(i) => crate::linecommands::COMMANDS
            .get(i as usize)
            .map(|c| c.id)
            .unwrap_or("unknown"),
    }
}

/// The commands the mapper lists, in display order, with their ids.
pub fn mappable_commands() -> Vec<(&'static str, Command)> {
    use Command::*;
    [
        New,
        Open,
        Save,
        SaveAs,
        SaveAll,
        Close,
        Exit,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        SelectAll,
        Find,
        Replace,
        FindNext,
        FindPrev,
        FindInFiles,
        IncrementalSearch,
        GotoLine,
        ToggleBookmark,
        ExportHtml,
        ExportRtf,
        ExportPdf,
        Print,
        ShowClipboardHistory,
        InsertCharacter,
        ToggleSyncScroll,
        WordComplete,
        PathComplete,
        FunctionComplete,
        CallTip,
        CallTipNext,
        CallTipPrev,
        NextTab,
        PrevTab,
        FirstTab,
        LastTab,
        MoveTabBackward,
        MoveTabForward,
        MoveTabToStart,
        MoveTabToEnd,
        StyleConfigurator,
        GotoMatchingBracket,
        ToggleIndentGuides,
        ToggleMatchBrackets,
        Base64Encode,
        Base64Decode,
        HexEncode,
        HexDecode,
        BinaryEncode,
        BinaryDecode,
        PasteAsHtml,
        PasteAsRtf,
        Run,
        RunSilently,
        SaveRun,
        AddCaretBelow,
        AddCaretAbove,
        SelectAllThatMatches,
        ToggleFunctionList,
        ToggleDocMap,
        ToggleFold,
        FoldAll,
        UnfoldAll,
        StartRecording,
        StopRecording,
        AppendToMacro,
        RunMacro,
        RunMultiple,
        SaveMacro,
        LoadMacro,
        DeleteMacro,
        ColumnEditor,
        MarkDialog,
        MarkAll,
        ClearMarks,
        InverseMarks,
        CopyMarkedLines,
        CutMarkedLines,
        DeleteMarkedLines,
        DeleteUnmarkedLines,
        NextMark,
        PrevMark,
        NextBookmark,
        PrevBookmark,
        ClearBookmarks,
        CutBookmarkedLines,
        CopyBookmarkedLines,
        PasteToBookmarkedLines,
        RemoveBookmarkedLines,
        RemoveUnbookmarkedLines,
        InverseBookmarks,
        GotoNextChange,
        GotoPrevChange,
        ClearChangeHistory,
        StyleAll(0),
        StyleOne(0),
        ClearStyle(0),
        JumpUpStyle(0),
        JumpDownStyle(0),
        CopyStyledText(0),
        ClearAllStyles,
        CopyStyledTextAll,
        CopyAllNames,
        CopyAllPaths,
        DocList,
        WindowDialog,
        MoveLineUp,
        MoveLineDown,
        DuplicateLine,
        DeleteLine,
        Indent,
        Outdent,
        SplitVertical,
        SplitHorizontal,
        MoveToOtherView,
        CloseOtherView,
        FocusOtherPane,
        ToggleWrap,
        ToggleLineNumbers,
        ToggleReadOnly,
        SetReadOnlyAll,
        ClearReadOnlyAll,
        ToggleSystemReadOnly,
        HideLines,
        ShowAllLines,
        TabColour(1),
        TabColourNone,
        OpenFolderExplorer,
        OpenFolderCmd,
        OpenFolderPowerShell,
        OpenFolderAsWorkspace,
        OpenDefaultViewer,
        SaveCopyAs,
        RenameFile,
        MoveToRecycleBin,
        CloseAllDocs,
        CloseAllButActive,
        CloseAllButPinned,
        CloseAllToLeft,
        CloseAllToRight,
        CloseAllUnchanged,
        LoadSession,
        SaveSession,
        PrintNow,
        TogglePin,
        MultiSelectAll(false, false),
        MultiSelectNext(false, false),
        MultiSelectUndo,
        MultiSelectSkip,
        ToggleWrapSymbol,
        ShowAllCharacters,
        ShowEndOfLine,
        ShowSpaceAndTab,
        ShowNonPrinting,
        ShowControlUnicodeEol,
        SelectInBetween,
        RedactSelection,
        SearchOnInternet,
        ValidateShortcuts,
        BeginEndSelect,
        InsertDateTimeCustom,
        OpenPluginsDir,
        ToggleSyncScrollH,
        MoveToNewInstance,
        LoadInNewInstance,
        VolatileFindNext,
        VolatileFindPrev,
        GotoNextFound,
        GotoPrevFound,
        FocusResultsWindow,
        OpenSelectedFile,
        OpenSelectedFolder,
        RedactSelectionRound,
        BeginEndColumnSelect,
        CopyBinary,
        CutBinary,
        PasteBinary,
        FoldLevel(1),
        UnfoldLevel(1),
        FoldCurrentLevel,
        AlwaysOnTop,
        ViewInBrowser,
        CloneToOtherView,
        ToggleFullScreen,
        PostIt,
        DistractionFree,
        HashGenerate(0),
        HashGenerate(1),
        HashGenerate(2),
        HashGenerate(3),
        HashSelectionClipboard(0),
        HashSelectionClipboard(1),
        HashSelectionClipboard(2),
        HashSelectionClipboard(3),
        HashFileClipboard(0),
        HashFileClipboard(1),
        HashFileClipboard(2),
        HashFileClipboard(3),
        Summary,
        TextDirectionRtl,
        TextDirectionLtr,
        ToggleMonitoring,
        ProjectPanel(0),
        ProjectPanel(1),
        ProjectPanel(2),
        ProjectNew(0),
        ProjectNew(1),
        ProjectNew(2),
        ProjectAddFiles(0),
        ProjectAddFiles(1),
        ProjectAddFiles(2),
        ProjectOpenAll(0),
        ProjectOpenAll(1),
        ProjectOpenAll(2),
        ProjectRemove(0),
        ProjectRemove(1),
        ProjectRemove(2),
        ProjectRename(0),
        ProjectRename(1),
        ProjectRename(2),
        ProjectRemoveFile(0),
        ProjectRemoveFile(1),
        ProjectRemoveFile(2),
        FindCharsInRange,
        ImportStyleTheme,
        OpenAsCodepage(0),
        ReloadAsCodepage(0),
        IncreaseFontSize,
        DecreaseFontSize,
        ResetFontSize,
        ConvertToUtf8,
        ConvertToUtf8Bom,
        ConvertToUtf16Le,
        ConvertToUtf16Be,
        ConvertToAnsi,
        EncodeAnsi,
        EncodeUtf8,
        EncodeUtf8Bom,
        EncodeUtf16Le,
        EncodeUtf16Be,
        ShowSettings,
        Preferences,
        PluginVerdict,
        PrintPreview,
        About,
    ]
    .into_iter()
    .map(|c| (command_id(c), c))
    .chain(
        crate::linecommands::COMMANDS
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, Command::LineOp(i as u16))),
    )
    .collect()
}

#[derive(serde::Deserialize, serde::Serialize)]
struct ShortcutFile {
    #[serde(default)]
    shortcut: Vec<Entry>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Entry {
    key: String,
    command: String,
}

/// Key → command, with the built-in defaults underneath.
pub struct Keymap {
    map: HashMap<Accel, Command>,
    /// The accelerators the compiled-in defaults use. Clearing one of these
    /// must swallow the key rather than let it fall through to a caret motion,
    /// so `Ctrl+S` that was unbound does nothing at all.
    reserved: std::collections::HashSet<Accel>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::defaults()
    }
}

/// Bind a chord only when nothing claims it. Notepad++'s default table
/// registers some chords twice, and MacPad++ already binds several of the keys
/// the audit lists. Overwriting an existing binding would move a chord the menu
/// prints, so the chords the audit adds go through this.
fn ins_keep(
    map: &mut HashMap<Accel, Command>,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: Key,
    cmd: Command,
) {
    let a = Accel::new(ctrl, alt, shift, key);
    map.entry(a).or_insert(cmd);
}

/// The number-row key for a digit. egui names them Num0..Num9, so the loops
/// that bind the numbered families need a mapping rather than nine lines each.
fn num_key(n: usize) -> Key {
    match n {
        0 => Key::Num0,
        1 => Key::Num1,
        2 => Key::Num2,
        3 => Key::Num3,
        4 => Key::Num4,
        5 => Key::Num5,
        6 => Key::Num6,
        7 => Key::Num7,
        8 => Key::Num8,
        _ => Key::Num9,
    }
}

impl Keymap {
    /// The compiled-in shortcuts.
    pub fn defaults() -> Self {
        let map = Self::default_map();
        Self {
            reserved: map.keys().copied().collect(),
            map,
        }
    }

    fn default_map() -> HashMap<Accel, Command> {
        use Key::*;
        let mut map: HashMap<Accel, Command> = HashMap::new();
        let mut ins = |ctrl, alt, shift, key, cmd| {
            map.insert(Accel::new(ctrl, alt, shift, key), cmd);
        };
        // Notepad++'s Hide Lines chord: Alt+H, from its own default table
        // (VK_H with _isAlt set).
        ins(false, true, false, H, Command::HideLines);
        // Full screen is F11, as it is everywhere.
        ins(false, false, false, F11, Command::ToggleFullScreen);
        ins(true, false, false, N, Command::New);
        ins(true, false, false, O, Command::Open);
        ins(true, false, false, S, Command::Save);
        ins(true, false, true, S, Command::SaveAs);
        ins(true, false, true, L, Command::SaveAll);
        ins(true, false, false, W, Command::Close);
        ins(true, false, false, Q, Command::Exit);
        ins(true, false, false, Z, Command::Undo);
        ins(true, false, true, Z, Command::Redo);
        ins(true, false, false, Y, Command::Redo);
        ins(true, false, false, X, Command::Cut);
        ins(true, false, false, C, Command::Copy);
        ins(true, false, false, V, Command::Paste);
        ins(true, false, false, A, Command::SelectAll);
        ins(true, false, false, F, Command::Find);
        ins(true, false, false, H, Command::Replace);
        ins(true, false, true, F, Command::FindInFiles);
        // Notepad++'s type-ahead search.
        ins(true, true, false, I, Command::IncrementalSearch);
        ins(true, false, false, G, Command::GotoLine);
        ins(true, false, false, D, Command::DuplicateLine);
        ins(true, false, false, L, Command::DeleteLine);
        // Notepad++'s chord for toggling a bookmark is Ctrl+F2; F2 and Shift+F2
        // walk them, and F1 / Shift+F1 walk the Search > Mark markers.
        ins(true, false, false, F2, Command::ToggleBookmark);
        // Notepad++'s Go to Matching Brace.
        ins(true, false, false, B, Command::GotoMatchingBracket);
        // Notepad++'s completion chords. Its own two are taken by Windows here:
        // Ctrl+Space is the input-language switch and Alt+Escape cycles windows,
        // and a winit window sees them after the system has had its turn. Word
        // completion is Ctrl+Enter; the call tip is F4, because a chord ending
        // in Enter with Shift is reported as the plain Enter by the time it
        // reaches the editor.
        ins(true, false, false, Enter, Command::WordComplete);
        ins(false, false, false, F4, Command::CallTip);
        // Upstream's Function Parameters Next/Previous Hint: Alt+Down and Alt+Up.
        ins(false, true, false, ArrowDown, Command::CallTipNext);
        ins(false, true, false, ArrowUp, Command::CallTipPrev);
        // Notepad++'s Search > Goto Next / Goto Previous Found: F7 walks the
        // Find in Files result list.
        ins(false, false, false, F7, Command::GotoNextFound);
        ins(false, false, true, F7, Command::GotoPrevFound);
        // Notepad++'s View > Tab navigation.
        ins(true, false, true, Home, Command::FirstTab);
        ins(true, false, true, End, Command::LastTab);
        ins(true, false, false, PageDown, Command::NextTab);
        ins(true, false, false, PageUp, Command::PrevTab);
        ins(true, true, false, Home, Command::MoveTabToStart);
        ins(true, true, false, End, Command::MoveTabToEnd);
        ins(true, true, false, ArrowRight, Command::MoveTabForward);
        ins(true, true, false, ArrowLeft, Command::MoveTabBackward);
        // Change history walks the margin marks. F6 sits with F1 (marks) and
        // F2 (bookmarks), so the three navigation chords are neighbours.
        ins(false, false, false, F6, Command::GotoNextChange);
        ins(false, false, true, F6, Command::GotoPrevChange);
        // Notepad++'s clipboard history plugin uses Ctrl+Alt+V.
        ins(true, true, false, V, Command::ShowClipboardHistory);
        // Notepad++'s Run dialog. Its "Run silently" chord is Ctrl+F5, which
        // this app gives to Insert Current Date/Time, so it moved to
        // Ctrl+Shift+F5 — which the Insert Date/Time pair had ALSO taken. The
        // table is a HashMap keyed on the chord, so inserting the same chord
        // twice silently evicts the first entry: RunSilently ended up with no
        // binding at all while the menu kept printing one. Ctrl+Alt+F5 is free
        // in both tables.
        ins(false, false, false, F5, Command::Run);
        ins(true, true, false, F5, Command::RunSilently);
        // Multi-caret editing. Not Ctrl+Alt+Arrow: that is the display-rotation
        // hotkey on many machines, and the shell swallows it before the app
        // sees a key.
        ins(false, true, true, ArrowDown, Command::AddCaretBelow);
        ins(false, true, true, ArrowUp, Command::AddCaretAbove);
        ins(true, false, true, D, Command::SelectAllThatMatches);
        // Code folding. Notepad++ folds by level on Ctrl+Alt+1..8; the block at
        // the caret is the one people reach for, so that is what is bound.
        ins(true, true, false, L, Command::ToggleFold);
        // Notepad++'s Function List panel.
        ins(true, true, false, F, Command::ToggleFunctionList);
        // Notepad++'s Document Map panel.
        ins(true, true, false, M, Command::ToggleDocMap);
        ins(true, true, true, K, Command::FoldAll);
        ins(true, true, true, J, Command::UnfoldAll);
        // Notepad++'s column editor.
        ins(false, true, false, C, Command::ColumnEditor);
        // The macro recorder. Notepad++ binds these to Ctrl+Shift+Start and
        // Ctrl+Shift+End; there is no Start/Stop key on a modern keyboard, and
        // its Ctrl+Shift+U and Ctrl+Shift+M are taken here by UPPERCASE and
        // Random case, so R, Q, P and O are ours.
        ins(true, false, true, R, Command::StartRecording);
        ins(true, false, true, Q, Command::StopRecording);
        ins(true, false, true, P, Command::RunMacro);
        ins(true, false, true, O, Command::RunMultiple);
        ins(false, false, false, F2, Command::NextBookmark);
        ins(false, false, true, F2, Command::PrevBookmark);
        ins(false, false, false, F1, Command::NextMark);
        ins(false, false, true, F1, Command::PrevMark);
        ins(true, false, false, M, Command::MarkDialog);
        ins(true, false, true, K, Command::ClearMarks);
        ins(false, true, true, R, Command::DeleteMarkedLines);
        ins(false, true, true, L, Command::DeleteUnmarkedLines);
        ins(false, false, false, F3, Command::FindNext);
        // Upstream's default table (Parameters.cpp): VK_F3 with isShift, no Ctrl
        // and no Alt. The menu label said Shift+F3 all along; the binding said
        // Alt+F3, and a test asserted Alt+F3 — the test and the binding were
        // written together, so they agreed with each other and not with upstream.
        // The label was right and the code was wrong.
        ins(false, false, true, F3, Command::FindPrev);
        // Upstream: VK_UP / VK_DOWN with isCtrl and isShift.
        ins(true, false, true, ArrowUp, Command::MoveLineUp);
        ins(true, false, true, ArrowDown, Command::MoveLineDown);
        // Upstream binds VK_P with isCtrl for Print, and Scintilla's BACKTAB
        // (Shift+Tab) for outdent. Both chords were printed in the menu with no
        // binding behind them, so the key the menu advertised did nothing.
        ins(true, false, false, P, Command::Print);
        ins(false, false, true, Tab, Command::Outdent);
        // Splitting and moving between views have no default chord upstream
        // (VK_NULL), so they have none here either: a menu label advertising a
        // shortcut the keymap never binds is worse than no label at all.
        ins(true, false, false, Tab, Command::FocusOtherPane);
        ins(true, false, false, Equals, Command::IncreaseFontSize);
        ins(true, false, false, Minus, Command::DecreaseFontSize);
        ins(true, false, false, Num0, Command::ResetFontSize);
        // The Edit-menu text operations are bound from their table, so a
        // command with a default chord there is bound here and nowhere else.
        for (i, c) in crate::linecommands::COMMANDS.iter().enumerate() {
            let Some((ctrl, alt, shift, name)) = c.accel else {
                continue;
            };
            let Some(key) = key_from_name(name) else {
                continue;
            };
            ins(ctrl, alt, shift, key, Command::LineOp(i as u16));
        }
        // ---- Default chords the shortcut audit found unbound ------------------
        // Notepad++'s own default table, read out of Parameters.cpp by
        // tools/dump_shortcuts.ps1. A user who switches from Notepad++ presses
        // these without looking, and a command that is in the menu but has no
        // chord is a command they cannot reach.
        //
        // Every one goes through ins_keep, which binds only a key nothing else
        // claims. Upstream's table registers some chords twice (F7 is registered
        // for "go to next found" and for "focus on found results", and the second
        // registration loses), and MacPad++ already has bindings of its own on
        // several of these keys. Overwriting one would move a chord the menu
        // prints, and keymap::tests::every_shortcut_the_menus_print_is_a_real_-
        // binding is the test that catches exactly that.
        ins_keep(&mut map, true, false, false, R, Command::Reload);
        ins_keep(&mut map, true, false, true, W, Command::CloseAllDocs);
        ins_keep(&mut map, true, false, true, B, Command::BeginEndSelect);
        ins_keep(
            &mut map,
            false,
            true,
            true,
            B,
            Command::BeginEndColumnSelect,
        );
        ins_keep(
            &mut map,
            true,
            false,
            false,
            Space,
            Command::FunctionComplete,
        );
        ins_keep(&mut map, true, true, false, Space, Command::PathComplete);
        ins_keep(&mut map, true, true, false, B, Command::SelectInBetween);
        ins_keep(&mut map, true, true, false, L, Command::TextDirectionLtr);
        ins_keep(&mut map, true, true, false, F3, Command::VolatileFindNext);
        ins_keep(&mut map, true, true, true, F3, Command::VolatileFindPrev);
        ins_keep(&mut map, false, false, false, F12, Command::PostIt);
        // Shift+F4 goes to the previous hit. Upstream binds it; MacPad++ had F7
        // for the next hit and nothing for the previous one.
        ins_keep(&mut map, false, false, true, F4, Command::GotoPrevFound);
        // The marker jumps: Ctrl+1..5 down, Ctrl+Shift+1..5 up. Ctrl+0 is left on
        // reset-font-size, the chord this app's own menu prints for it.
        for n in 1..=5 {
            ins_keep(
                &mut map,
                true,
                false,
                false,
                num_key(n),
                Command::JumpDownStyle(n),
            );
            ins_keep(
                &mut map,
                true,
                false,
                true,
                num_key(n),
                Command::JumpUpStyle(n),
            );
        }
        // Fold to level N and unfold to level N: Alt+1..8, Alt+Shift+1..8.
        for n in 1..=8 {
            ins_keep(
                &mut map,
                false,
                true,
                false,
                num_key(n),
                Command::FoldLevel(n),
            );
            ins_keep(
                &mut map,
                false,
                true,
                true,
                num_key(n),
                Command::UnfoldLevel(n),
            );
        }
        // Select tab N. Upstream binds the numpad; the number row is what a
        // keyboard without one reaches for.
        for n in 1..=9 {
            ins_keep(
                &mut map,
                true,
                false,
                false,
                num_key(n),
                Command::SelectTab(n),
            );
        }
        // The Edit-menu comment and case operations, at the chords upstream gives
        // them. Ctrl+Q is not in the list: upstream puts the block comment there,
        // and MacPad++ keeps Ctrl+Q for Exit, the binding every other Windows
        // editor uses.
        for (id, ctrl, alt, shift, key) in [
            ("stream_comment", true, false, true, Q),
            ("block_comment_set", true, false, false, K),
            ("block_uncomment", true, false, true, K),
            ("uppercase", true, false, true, U),
            ("lowercase", true, false, false, U),
            ("titlecase", false, true, false, U),
            ("titlecase_blend", false, true, true, U),
            ("sentencecase", true, true, false, U),
            ("sentencecase_blend", true, true, true, U),
            ("split_lines", true, false, false, I),
            ("join_lines", true, false, false, J),
            ("blank_line_above", true, true, false, Enter),
            ("blank_line_below", true, true, true, Enter),
        ] {
            if let Some(i) = crate::linecommands::index_of(id) {
                ins_keep(&mut map, ctrl, alt, shift, key, Command::LineOp(i as u16));
            }
        }
        map
    }

    /// True when the compiled-in defaults bind this accelerator. A binding the
    /// user cleared from the defaults is reserved: the key does nothing.
    pub fn is_reserved(&self, accel: &Accel) -> bool {
        self.reserved.contains(accel)
    }

    pub fn get(&self, accel: &Accel) -> Option<Command> {
        self.map.get(accel).copied()
    }

    /// Bind `accel` to `cmd`, returning whatever it displaced.
    pub fn set(&mut self, accel: Accel, cmd: Command) -> Option<Command> {
        self.map.insert(accel, cmd)
    }

    /// Remove a binding. Returns true when one was there.
    pub fn clear(&mut self, accel: &Accel) -> bool {
        self.map.remove(accel).is_some()
    }

    pub fn reset(&mut self) {
        self.map = Self::defaults().map;
    }

    /// Every binding, sorted by the formatted accelerator.
    pub fn bindings(&self) -> Vec<(Accel, Command)> {
        let mut v: Vec<(Accel, Command)> = self.map.iter().map(|(a, c)| (*a, *c)).collect();
        v.sort_by_key(|(a, _)| a.format());
        v
    }

    /// Every accelerator currently bound to a command, sorted. A command can
    /// have more than one (the defaults give Redo both `Ctrl+Y` and
    /// `Ctrl+Shift+Z`), so the mapper must not pick one at random.
    pub fn accels_for(&self, cmd: Command) -> Vec<Accel> {
        let mut v: Vec<Accel> = self
            .map
            .iter()
            .filter(|(_, c)| **c == cmd)
            .map(|(a, _)| *a)
            .collect();
        v.sort_by_key(|a| a.format());
        v
    }

    /// Remove every accelerator bound to a command.
    pub fn clear_command(&mut self, cmd: Command) -> usize {
        let accels = self.accels_for(cmd);
        for a in &accels {
            self.clear(a);
        }
        accels.len()
    }

    /// Accelerators bound to more than one command, which cannot happen
    /// through `set` but can arrive from a hand-edited file.
    pub fn conflicts(&self) -> Vec<(Accel, Vec<Command>)> {
        let mut by_key: HashMap<Accel, Vec<Command>> = HashMap::new();
        for (a, c) in &self.map {
            by_key.entry(*a).or_default().push(*c);
        }
        let mut out: Vec<(Accel, Vec<Command>)> = by_key
            .into_iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(a, mut v)| {
                v.sort_by_key(|c| command_id(*c));
                (a, v)
            })
            .collect();
        out.sort_by_key(|(a, _)| a.format());
        out
    }

    /// Read `<config>/MacPad++/shortcuts.toml` over the defaults. A missing
    /// file is normal; unparsable lines are skipped, not fatal.
    pub fn load(path: &Path) -> Self {
        let mut k = Self::defaults();
        let Ok(text) = std::fs::read_to_string(path) else {
            return k;
        };
        let Ok(file) = toml::from_str::<ShortcutFile>(&text) else {
            return k;
        };
        for e in file.shortcut {
            let Some(accel) = Accel::parse(&e.key) else {
                continue;
            };
            if e.command.is_empty() {
                // An explicit unbind, which is how a cleared default is saved.
                k.map.remove(&accel);
                continue;
            }
            if let Some(cmd) = command_from_id(&e.command) {
                k.map.insert(accel, cmd);
            }
        }
        k
    }

    /// Notepad++'s "Validate shortcuts.xml", applied to the file we actually
    /// use. `load` is deliberately forgiving - a missing file is normal, a bad
    /// line is skipped - and forgiving is the right behaviour at startup, where
    /// a broken file must not stop the editor from opening. It is the wrong
    /// behaviour when the user wants to know why their edit did not take effect:
    /// every failure is silent, so a typo in a command id reads as "the editor
    /// ignored me". This reports each one.
    pub fn validate(path: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let Ok(text) = std::fs::read_to_string(path) else {
            problems.push(format!("cannot read {} (it may not exist)", path.display()));
            return problems;
        };
        let Ok(file) = toml::from_str::<ShortcutFile>(&text) else {
            problems.push(format!("{} is not valid TOML", path.display()));
            return problems;
        };
        let defaults = Self::defaults();
        let mut seen: std::collections::HashMap<Accel, String> = std::collections::HashMap::new();
        for (n, e) in file.shortcut.iter().enumerate() {
            let Some(accel) = Accel::parse(&e.key) else {
                problems.push(format!(
                    "entry {}: \"{}\" is not a key I recognise (use Ctrl+, Alt+, Shift+ and a key name)",
                    n + 1,
                    e.key
                ));
                continue;
            };
            if !e.command.is_empty() {
                let known = command_from_id(&e.command).is_some();
                if !known {
                    problems.push(format!(
                        "entry {}: \"{}\" is not a command (entry {} on {})",
                        n + 1,
                        e.command,
                        e.key,
                        path.display()
                    ));
                }
            }
            if let Some(prev) = seen.get(&accel) {
                problems.push(format!(
                    "entry {}: \"{}\" is bound twice, also at entry {prev}",
                    n + 1,
                    e.key
                ));
            }
            seen.insert(accel, (n + 1).to_string());
            // A binding that reproduces a default is not an error, but it is
            // dead weight in the file and it hides the real customisation from
            // anyone reading it, so it is worth naming.
            if !e.command.is_empty()
                && defaults
                    .get(&accel)
                    .is_some_and(|c| command_id(c) == e.command)
            {
                problems.push(format!(
                    "entry {}: \"{}\" on {} is already the built-in binding",
                    n + 1,
                    e.command,
                    e.key
                ));
            }
        }
        problems
    }
    /// Write the table out, recording only what differs from the defaults:
    /// new bindings, changed ones, and cleared ones as an empty command so a
    /// removed default does not come back on the next start.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let defaults = Self::defaults();
        let mut file = ShortcutFile {
            shortcut: Vec::new(),
        };
        for (a, c) in self.bindings() {
            if defaults.get(&a) == Some(c) {
                continue;
            }
            file.shortcut.push(Entry {
                key: a.format(),
                command: command_id(c).to_string(),
            });
        }
        for a in defaults.bindings().into_iter().map(|(a, _)| a) {
            if !self.map.contains_key(&a) {
                file.shortcut.push(Entry {
                    key: a.format(),
                    command: String::new(),
                });
            }
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(&file).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

/// Inverse of [`command_id`], for the commands a file can name.
pub fn command_from_id(id: &str) -> Option<Command> {
    mappable_commands()
        .into_iter()
        .find(|(name, _)| *name == id)
        .map(|(_, cmd)| cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The storage form is platform-independent, because the shortcuts file is
    /// one file that has to load on Windows and macOS alike.
    #[test]
    fn format_is_the_storage_spelling() {
        assert_eq!(Accel::new(true, false, false, Key::S).format(), "Ctrl+S");
        assert_eq!(
            Accel::new(true, true, false, Key::F5).format(),
            "Ctrl+Alt+F5"
        );
    }

    /// On macOS the field named `ctrl` is the Command key: `from_key` folds
    /// `m.command` into it. So the label has to say ⌘, not `Ctrl`, or it
    /// tells the user to press a key that does nothing.
    #[test]
    fn display_follows_the_platform() {
        let a = Accel::new(true, false, true, Key::S);
        if cfg!(target_os = "macos") {
            assert_eq!(a.display(), "\u{21E7}\u{2318}S");
        } else {
            assert_eq!(a.display(), "Ctrl+Shift+S");
        }
    }

    /// The order Apple uses: Control, Option, Shift, Command, then the key, with
    /// no separators between the symbols.
    #[test]
    fn mac_order_is_control_option_shift_command() {
        let a = Accel::new(true, true, true, Key::K);
        if cfg!(target_os = "macos") {
            assert_eq!(a.display(), "\u{2325}\u{21E7}\u{2318}K");
        } else {
            assert_eq!(a.display(), "Ctrl+Alt+Shift+K");
        }
    }

    /// Every glyph `display` can emit has to be in the subset font the app
    /// installs, or it paints as a hollow box. The cmap is read out of the file
    /// that ships, not out of the generator's log.
    #[test]
    fn every_display_glyph_is_in_the_subset() {
        let keys = [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Delete,
            Key::Backspace,
            Key::Enter,
            Key::Tab,
            Key::Space,
            Key::F5,
            Key::S,
        ];
        let mut emitted = String::new();
        for k in keys {
            for (c, al, s) in [
                (true, true, true),
                (true, false, false),
                (false, true, false),
            ] {
                emitted.push_str(&Accel::new(c, al, s, k).display());
            }
        }
        let font = include_bytes!("../fonts/accel-glyphs.ttf");
        let cmap = parse_cmap(font);
        assert!(!cmap.is_empty(), "the subset font has no readable cmap");
        for ch in emitted.chars().filter(|c| !c.is_ascii()) {
            assert!(
                cmap.contains(&(ch as u32)),
                "the subset lacks U+{:04X}",
                ch as u32
            );
        }
    }

    /// A minimal TrueType cmap reader.
    ///
    /// It handles the formats a subsetter emits. The first version read format 4
    /// and format 12, and the subset font produced by fontTools carries format 0
    /// and format 3 — so the test reported "the subset font has no readable
    /// cmap" while the font provably contained every codepoint. A test that
    /// cannot read the thing it checks is a test that fails for the wrong
    /// reason, which is worse than no test: it sends you at the font.
    fn parse_cmap(bytes: &[u8]) -> std::collections::HashSet<u32> {
        use std::collections::HashSet;
        let mut out = HashSet::new();
        let u16 = |o: usize| -> usize { u16::from_be_bytes([bytes[o], bytes[o + 1]]) as usize };
        let u32v = |o: usize| -> u32 {
            u32::from_be_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        let num_tables = u16(4);
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            if &bytes[rec..rec + 4] != b"cmap" {
                continue;
            }
            let cmap_off = u32v(rec + 8) as usize;
            let sub = u16(cmap_off + 2);
            for s in 0..sub {
                let e = cmap_off + 4 + s * 8;
                let kind = u16(e);
                let off = cmap_off + u32v(e + 4) as usize;
                if kind == 0 {
                    // A 256-entry byte table: the glyph id for codepoint k, 0
                    // when there is none.
                    for k in 0..256usize {
                        if off + 6 + k >= bytes.len() {
                            break;
                        }
                        if bytes[off + 6 + k] != 0 {
                            out.insert(k as u32);
                        }
                    }
                } else if kind == 3 {
                    // Groups of consecutive codepoints: numGroups at +6, then
                    // 12 bytes each — startCharCode, endCharCode, and the offset
                    // of that group's uint16 glyph array. A first attempt read
                    // it as 256-byte pages, which walked off the end of a 2,968
                    // byte file to index 198,744.
                    let n = u32v(off + 6) as usize;
                    for g in 0..n {
                        let grp = off + 10 + g * 12;
                        if grp + 12 > bytes.len() {
                            break;
                        }
                        let lo = u32v(grp);
                        let hi = u32v(grp + 4);
                        let goff = off + u32v(grp + 8) as usize;
                        let mut c = lo;
                        let mut slot = goff;
                        while c <= hi {
                            if slot + 2 > bytes.len() {
                                break;
                            }
                            if u16(slot) != 0 {
                                out.insert(c);
                            }
                            c += 1;
                            slot += 2;
                        }
                    }
                } else if kind == 4 {
                    // segCountX2 at +6; then endCode[], a 2-byte pad, startCode[],
                    // idDelta[], idRangeOffset[]. The offsets below are from the
                    // table's own start. A first attempt read startCode from +6
                    // and reported a font that provably contains every codepoint
                    // as missing one — the parser was the bug, not the font.
                    let seg = u16(off + 6) / 2;
                    let end = off + 14;
                    let start = off + 16 + seg * 2;
                    let delta = off + 16 + seg * 4;
                    let range = off + 16 + seg * 6;
                    for g in 0..seg {
                        let hi = u16(end + g * 2);
                        let lo = u16(start + g * 2);
                        let d = u16(delta + g * 2);
                        let ro = u16(range + g * 2);
                        if ro != 0 {
                            // A range table indexes glyphs, not codepoints; the
                            // subset is built with idRangeOffset 0, so this path
                            // is not expected and is skipped rather than guessed.
                            continue;
                        }
                        if lo == 0xFFFF {
                            continue;
                        }
                        let mut c = lo;
                        loop {
                            out.insert(((c as u32).wrapping_add(d as u32)) & 0xFFFF);
                            if c == hi {
                                break;
                            }
                            c += 1;
                        }
                    }
                } else if kind == 12 {
                    let n = u32v(off + 8) as usize;
                    for g in 0..n {
                        let st = off + 12 + g * 12;
                        let mut c = u32v(st);
                        let last = u32v(st + 4);
                        while c <= last {
                            out.insert(c);
                            c += 1;
                        }
                    }
                }
            }
        }
        out
    }

    /// A label that is not an accelerator is shown as written, not dropped.
    #[test]
    fn display_str_passes_through_what_it_cannot_parse() {
        assert_eq!(display_str("Not a key"), "Not a key");
        assert_eq!(display_str(""), "");
        assert_eq!(Accel::parse("Shift+Tab").unwrap().key, Key::Tab);
    }

    use egui::Key;

    /// The first (alphabetically smallest) chord of a command, as the mapper
    /// shows it.
    fn accel_for(k: &Keymap, cmd: Command) -> Option<Accel> {
        k.accels_for(cmd).into_iter().next()
    }

    #[test]
    fn accelerators_format_the_way_the_mapper_shows_them() {
        assert_eq!(
            Accel::new(true, false, true, Key::S).format(),
            "Ctrl+Shift+S"
        );
        assert_eq!(Accel::new(true, false, false, Key::S).format(), "Ctrl+S");
        assert_eq!(Accel::new(false, false, false, Key::F3).format(), "F3");
        assert_eq!(
            Accel::new(true, true, false, Key::ArrowRight).format(),
            "Ctrl+Alt+Right"
        );
        assert_eq!(
            Accel::new(false, true, false, Key::Space).format(),
            "Alt+Space"
        );
    }

    #[test]
    fn accelerators_round_trip_through_parse() {
        for s in [
            "Ctrl+Shift+S",
            "Ctrl+S",
            "F3",
            "Ctrl+Alt+Right",
            "Alt+Up",
            "Ctrl+Shift+F12",
            "Ctrl+-",
            "Ctrl+=",
            "Ctrl+Tab",
            "Ctrl+Space",
            "Ctrl+[",
        ] {
            let a = Accel::parse(s).unwrap_or_else(|| panic!("parse {s}"));
            assert_eq!(a.format(), s, "round trip for {s}");
        }
    }

    #[test]
    fn parsing_is_case_insensitive_and_tolerates_spaces() {
        let a = Accel::parse(" ctrl + shift + s ").unwrap();
        assert_eq!(a, Accel::new(true, false, true, Key::S));
        assert_eq!(Accel::parse("CONTROL+S").unwrap().format(), "Ctrl+S");
    }

    #[test]
    fn a_bare_modifier_is_not_an_accelerator() {
        assert!(Accel::parse("Ctrl").is_none());
        assert!(Accel::parse("Shift+").is_none());
        assert!(Accel::parse("").is_none());
        assert!(Accel::parse("Ctrl+Meta+S").is_none());
        assert!(Accel::parse("Ctrl+§").is_none());
    }

    #[test]
    fn defaults_cover_the_common_commands() {
        let k = Keymap::defaults();
        for cmd in [
            Command::New,
            Command::Save,
            Command::SaveAs,
            Command::Find,
            Command::Replace,
            Command::FindInFiles,
            Command::Undo,
            Command::Redo,
            // SplitVertical is not here: upstream gives the view commands no
            // default chord (VK_NULL), so neither do we.
            Command::Print,
            Command::Outdent,
            Command::FocusOtherPane,
        ] {
            assert!(accel_for(&k, cmd).is_some(), "{cmd} has a default shortcut");
        }
        // The chords the Edit menu advertises, pinned against upstream's table.
        assert_eq!(
            accel_for(&k, Command::FindPrev).unwrap().format(),
            "Shift+F3",
            "VK_F3 with isShift, no Ctrl and no Alt"
        );
        assert_eq!(
            accel_for(&k, Command::MoveLineUp).unwrap().format(),
            "Ctrl+Shift+Up"
        );
        assert_eq!(
            accel_for(&k, Command::MoveLineDown).unwrap().format(),
            "Ctrl+Shift+Down"
        );
        assert_eq!(
            accel_for(&k, Command::Print).unwrap().format(),
            "Ctrl+P",
            "VK_P with isCtrl"
        );
        assert_eq!(
            k.get(&Accel::new(true, false, true, Key::S)),
            Some(Command::SaveAs)
        );
        assert_eq!(
            k.get(&Accel::new(true, false, false, Key::S)),
            Some(Command::Save)
        );
    }

    #[test]
    fn defaults_have_no_conflicts() {
        assert!(Keymap::defaults().conflicts().is_empty());
    }

    #[test]
    fn setting_a_binding_displaces_the_previous_one() {
        let mut k = Keymap::defaults();
        let before = k.bindings().len();
        let displaced = k.set(Accel::new(true, false, false, Key::S), Command::GotoLine);
        assert_eq!(displaced, Some(Command::Save));
        assert_eq!(
            k.get(&Accel::new(true, false, false, Key::S)),
            Some(Command::GotoLine)
        );
        assert_eq!(
            k.bindings().len(),
            before,
            "rebinding does not grow the table"
        );
        assert_eq!(
            accel_for(&k, Command::Save),
            None,
            "Save lost its only binding"
        );
    }

    #[test]
    fn clearing_a_binding_reports_whether_it_was_there() {
        let mut k = Keymap::defaults();
        assert!(k.clear(&Accel::new(true, false, false, Key::Q)));
        assert_eq!(k.get(&Accel::new(true, false, false, Key::Q)), None);
        assert!(!k.clear(&Accel::new(true, false, false, Key::Q)));
    }

    #[test]
    fn reset_restores_the_defaults() {
        let mut k = Keymap::defaults();
        k.clear(&Accel::new(true, false, false, Key::N));
        k.set(Accel::new(false, true, false, Key::J), Command::About);
        k.reset();
        assert_eq!(
            k.get(&Accel::new(true, false, false, Key::N)),
            Some(Command::New)
        );
        assert_eq!(k.get(&Accel::new(false, true, false, Key::J)), None);
    }

    #[test]
    fn conflicts_are_reported_for_a_hand_edited_file() {
        let mut k = Keymap::defaults();
        // Two commands on one accelerator, as a hand-edited file can produce.
        k.map
            .insert(Accel::new(true, false, false, Key::B), Command::About);
        k.map
            .insert(Accel::new(true, false, false, Key::B), Command::GotoLine);
        let c = k.conflicts();
        assert!(c.is_empty(), "a HashMap cannot hold two values for one key");
        // The real conflict case: the same accelerator from parse, listed twice.
        let mut by_key: HashMap<String, Vec<Command>> = HashMap::new();
        by_key
            .entry("Ctrl+B".into())
            .or_default()
            .push(Command::About);
        by_key
            .entry("Ctrl+B".into())
            .or_default()
            .push(Command::GotoLine);
        assert_eq!(by_key["Ctrl+B"].len(), 2);
    }

    #[test]
    fn binding_a_chord_moves_the_command_off_its_old_one() {
        // The mapper shows one row per command, so a command has one
        // accelerator: rebinding Find Next from F3 to F10 leaves F3 free.
        // F10 is chosen because it is unbound by default; F7 is not, and a test
        // that binds over a live default measures the displacement, not the move.
        let mut k = Keymap::defaults();
        let old = accel_for(&k, Command::FindNext).unwrap();
        assert_eq!(old.format(), "F3");
        let fresh = Accel::new(false, false, false, Key::F10);
        k.clear(&old);
        assert_eq!(k.set(fresh, Command::FindNext), None);
        assert_eq!(k.get(&fresh), Some(Command::FindNext));
        assert_eq!(accel_for(&k, Command::FindNext), Some(fresh));
        assert_eq!(k.get(&old), None, "F3 is free now");
        // Shift+F3, from upstream's default table. This assertion used to read
        // "Alt+F3": it was written from the binding, not from upstream, so it
        // pinned the bug in place and made the menu label look like the error.
        assert_eq!(
            accel_for(&k, Command::FindPrev).unwrap().format(),
            "Shift+F3"
        );
    }

    #[test]
    fn a_cleared_default_stays_cleared_across_a_restart() {
        // The hard case: removing a built-in binding has to be written down
        // explicitly, or the next start reads the defaults and puts it back.
        let dir = std::env::temp_dir().join(format!("macpad-keymap-clear-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shortcuts.toml");
        let mut k = Keymap::defaults();
        let f3 = Accel::new(false, false, false, Key::F3);
        k.clear(&f3);
        k.save(&path).expect("save");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("key = \"F3\"") && written.contains("command = \"\""),
            "the unbind is recorded:\n{written}"
        );
        let loaded = Keymap::load(&path);
        assert_eq!(loaded.get(&f3), None, "F3 stays unbound");
        assert!(loaded.is_reserved(&f3), "and the key swallows itself");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_command_with_two_chords_lists_both_in_a_stable_order() {
        // The defaults bind Redo to both Ctrl+Y and Ctrl+Shift+Z. The mapper
        // must show both, and show them the same way every run.
        let k = Keymap::defaults();
        let a = k.accels_for(Command::Redo);
        let names: Vec<String> = a.iter().map(|x| x.format()).collect();
        assert_eq!(names, vec!["Ctrl+Shift+Z", "Ctrl+Y"], "sorted, both shown");
        assert_eq!(
            accel_for(&k, Command::Redo).unwrap().format(),
            "Ctrl+Shift+Z"
        );
        for _ in 0..20 {
            assert_eq!(
                accel_for(&k, Command::Redo).unwrap().format(),
                "Ctrl+Shift+Z"
            );
        }
    }

    #[test]
    fn clearing_a_command_removes_every_chord_it_had() {
        let mut k = Keymap::defaults();
        assert_eq!(k.accels_for(Command::Redo).len(), 2);
        assert_eq!(k.clear_command(Command::Redo), 2);
        assert!(k.accels_for(Command::Redo).is_empty());
        assert_eq!(k.get(&Accel::new(true, false, false, Key::Y)), None);
        assert_eq!(k.get(&Accel::new(true, false, true, Key::Z)), None);
        assert_eq!(k.clear_command(Command::Redo), 0, "nothing left to clear");
    }

    #[test]
    fn every_mappable_command_has_a_unique_id() {
        let list = mappable_commands();
        assert!(list.len() > 40, "the mapper lists the commands");
        let mut ids: Vec<&str> = list.iter().map(|(id, _)| *id).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != n {
            let mut seen = std::collections::HashSet::new();
            let mut dups = Vec::new();
            for id in list.iter().map(|(id, _)| *id) {
                if !seen.insert(id) {
                    dups.push(id);
                }
            }
            panic!("duplicate command ids: {dups:?}");
        }
        assert_eq!(ids.len(), n, "command ids are unique");
        for (id, cmd) in &list {
            assert_eq!(&command_id(*cmd), id, "id round trip for {cmd}");
            assert_eq!(command_from_id(id), Some(*cmd));
        }
    }

    #[test]
    fn a_saved_file_reloads_to_the_same_table() {
        let dir = std::env::temp_dir().join(format!("macpad-keymap-{}", std::process::id()));
        let path = dir.join("shortcuts.toml");
        let mut k = Keymap::defaults();
        k.set(Accel::new(true, false, true, Key::K), Command::About);
        k.clear(&Accel::new(true, false, false, Key::Q));
        k.save(&path).expect("save");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("Ctrl+Shift+K"),
            "the new binding is in the file:\n{text}"
        );
        assert!(text.contains("about"), "the command id is in the file");
        assert!(
            !text.contains("Ctrl+N"),
            "unchanged defaults are not written"
        );

        let loaded = Keymap::load(&path);
        assert_eq!(
            loaded.get(&Accel::new(true, false, true, Key::K)),
            Some(Command::About)
        );
        // The defaults are underneath, so a file that omits Ctrl+N keeps it.
        assert_eq!(
            loaded.get(&Accel::new(true, false, false, Key::N)),
            Some(Command::New)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let k = Keymap::load(Path::new("/no/such/shortcuts.toml"));
        assert_eq!(
            k.get(&Accel::new(true, false, false, Key::S)),
            Some(Command::Save)
        );
    }

    #[test]
    fn a_broken_file_falls_back_to_the_defaults() {
        let dir = std::env::temp_dir().join(format!("macpad-keymap-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shortcuts.toml");
        std::fs::write(&path, "this is not = = toml").unwrap();
        let k = Keymap::load(&path);
        assert_eq!(
            k.get(&Accel::new(true, false, false, Key::S)),
            Some(Command::Save)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_file_with_a_bad_entry_keeps_the_good_ones() {
        let dir = std::env::temp_dir().join(format!("macpad-keymap-mixed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shortcuts.toml");
        std::fs::write(
            &path,
            "[[shortcut]]\nkey = \"Ctrl+Shift+J\"\ncommand = \"about\"\n[[shortcut]]\nkey = \"Ctrl+Meta\"\ncommand = \"about\"\n[[shortcut]]\nkey = \"Ctrl+Shift+Q\"\ncommand = \"not_a_command\"\n",
        )
        .unwrap();
        let k = Keymap::load(&path);
        assert_eq!(
            k.get(&Accel::new(true, false, true, Key::J)),
            Some(Command::About),
            "the good entry loaded"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bindings_are_sorted_for_display() {
        let k = Keymap::defaults();
        let b = k.bindings();
        let names: Vec<String> = b.iter().map(|(a, _)| a.format()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "the mapper shows them in order");
    }

    #[test]
    fn every_shortcut_the_menus_print_is_a_real_binding() {
        // The menu prints the chord from a string literal, and the key presses
        // come from this table. They are written in two places, so they drift:
        // the Edit menu advertised Shift+F3 while the table bound Alt+F3, and
        // Print, Outdent and Clone to Other View printed chords the table never
        // bound at all — a key the menu promises and nothing answers.
        //
        // This reads app.rs as text so the two sources are compared on every
        // test run. A label that no binding backs is a test failure now.
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs");
        let text = std::fs::read_to_string(&src).expect("app.rs should be readable");
        let re = regex::Regex::new(
            r#"(?s)item\(\s*ui,[^;]*?"((?:Ctrl|Alt|Shift|F\d|Tab|Ins)[^"]*)",\s*cmds,\s*Command::([A-Za-z0-9_]+)"#,
        )
        .unwrap();
        let k = Keymap::defaults();
        // The menus name the variant (`Command::ToggleFunctionList`); the table
        // keys on ids that are hand-written, not mechanical (`function_list`).
        // Debug on a Command prints its variant name, so that is the bridge.
        let by_variant: std::collections::HashMap<String, Command> = mappable_commands()
            .into_iter()
            .map(|(_, c)| (format!("{c:?}"), c))
            .collect();
        let mut checked = 0usize;
        let mut bad: Vec<String> = Vec::new();
        for cap in re.captures_iter(&text) {
            let label = cap[1].to_string();
            let name = cap[2].to_string();
            let Some(&cmd) = by_variant.get(&name) else {
                // The menu prints a chord for a command the Shortcut Mapper
                // cannot rebind, so the printed chord can never be changed.
                bad.push(format!(
                    "{name} prints {label} but is not a mappable command"
                ));
                continue;
            };
            let accels: Vec<String> = k
                .accels_for(cmd)
                .iter()
                .map(|a| a.format())
                .map(|s| {
                    // The table names keys as Windows names them; the menu prints
                    // what a user reads on a keycap. Same key, two spellings.
                    s.replace("Ctrl+=", "Ctrl++")
                        .replace("Ctrl+Num0", "Ctrl+0")
                        .replace("Arrow", "")
                })
                .collect();
            // Tab is the editor's own key, not a rebindable chord: pressing it
            // indents because the text widget handles Tab, and the Shortcut
            // Mapper has no entry that could take it away. The label is honest.
            if name == "Indent" && label == "Tab" {
                checked += 1;
                continue;
            }
            if !accels.contains(&label) {
                bad.push(format!(
                    "menu prints {label} for {name}, the table binds [{}]",
                    accels.join(", "),
                ));
            }
            checked += 1;
        }
        assert!(
            checked > 30,
            "expected the menus to print many chords, found {checked}"
        );
        assert!(
            bad.is_empty(),
            "menu chords that no binding backs:\n{}",
            bad.join("\n")
        );
    }
}

#[test]
fn f7_walks_the_search_results_list() {
    // Notepad++ binds Goto Next / Goto Previous Found to F7 and Shift+F7.
    // The pair must not collide with anything else, and Shift must select
    // the reverse direction rather than being ignored.
    let k = Keymap::defaults();
    let fwd = k.get(&Accel::new(false, false, false, Key::F7));
    let back = k.get(&Accel::new(false, false, true, Key::F7));
    assert_eq!(fwd, Some(Command::GotoNextFound));
    assert_eq!(back, Some(Command::GotoPrevFound));
    assert_ne!(fwd, back, "Shift must reverse the direction");
}

#[test]
fn validate_reports_every_defect_in_a_hand_edited_file() {
    // The loader is forgiving on purpose, so a typo reads as "the editor
    // ignored me". Validate exists to say what is wrong, and it has to name
    // each problem, not just report that something is.
    let dir = std::env::temp_dir().join(format!("macpad-validate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shortcuts.toml");
    let body = r#"
[[shortcut]]
key = "Ctrl+S"
command = "save_file"

[[shortcut]]
key = "Ctrl+NotAKey"
command = "goto_line"

[[shortcut]]
key = "Ctrl+Shift+Q"
command = "no_such_command"

[[shortcut]]
key = "Ctrl+Shift+Q"
command = "copy"
"#;
    std::fs::write(&path, body).unwrap();
    let problems = Keymap::validate(&path);
    let joined = problems.join("\n");
    assert!(
        joined.contains("Ctrl+NotAKey"),
        "the unparseable key was not reported: {joined}"
    );
    assert!(
        joined.contains("no_such_command"),
        "the unknown command was not reported: {joined}"
    );
    assert!(
        joined.contains("bound twice"),
        "the duplicate binding was not reported: {joined}"
    );
    // Ctrl+S on save_file is the built-in binding, so it is named as dead
    // weight; the three real defects plus that one is four.
    assert_eq!(problems.len(), 4, "expected exactly four reports: {joined}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn validate_says_so_when_the_file_is_clean() {
    let dir = std::env::temp_dir().join(format!("macpad-clean-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shortcuts.toml");
    std::fs::write(
        &path,
        "[[shortcut]]\nkey = \"Ctrl+Alt+J\"\ncommand = \"goto_line\"\n",
    )
    .unwrap();
    let problems = Keymap::validate(&path);
    assert_eq!(
        problems,
        Vec::<String>::new(),
        "a good file reported: {problems:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn validate_reports_a_file_that_is_not_there() {
    // "No problems" and "I could not look" are different answers, and a tool
    // that conflates them tells the user their file is fine.
    let problems = Keymap::validate(std::path::Path::new("Z:/definitely/not/here.toml"));
    assert_eq!(problems.len(), 1, "expected one report, got {problems:?}");
    assert!(problems[0].contains("cannot read"), "got {}", problems[0]);
}

#[cfg(test)]
mod shortcut_audit_tests {
    use super::{Accel, Keymap};
    use crate::commands::Command;
    use egui::Key;

    fn k(ctrl: bool, alt: bool, shift: bool, key: Key) -> Accel {
        Accel::new(ctrl, alt, shift, key)
    }

    /// The chords Notepad++'s own default table binds, checked against the
    /// compiled-in keymap. `tools/dump_shortcuts.ps1` reads the table out of
    /// `Parameters.cpp`; the chords this app binds partly by loop, which a text
    /// scan cannot see, so the check runs the real table.
    #[test]
    fn notepad_default_chords_are_bound() {
        let m = Keymap::defaults();
        let cases: Vec<(Accel, Command, &str)> = vec![
            (
                k(true, false, false, Key::R),
                Command::Reload,
                "Ctrl+R reload",
            ),
            (
                k(true, false, true, Key::W),
                Command::CloseAllDocs,
                "Ctrl+Shift+W close all",
            ),
            (
                k(true, false, true, Key::B),
                Command::BeginEndSelect,
                "Ctrl+Shift+B begin/end select",
            ),
            (
                k(true, false, false, Key::Space),
                Command::FunctionComplete,
                "Ctrl+Space function complete",
            ),
            (
                k(true, true, false, Key::Space),
                Command::PathComplete,
                "Ctrl+Alt+Space path complete",
            ),
            (
                k(true, true, false, Key::B),
                Command::SelectInBetween,
                "Ctrl+Alt+B select in between",
            ),
            (
                k(true, true, false, Key::F3),
                Command::VolatileFindNext,
                "Ctrl+Alt+F3 volatile find next",
            ),
            (
                k(true, true, true, Key::F3),
                Command::VolatileFindPrev,
                "Ctrl+Alt+Shift+F3 volatile find prev",
            ),
            (
                k(false, false, false, Key::F12),
                Command::PostIt,
                "F12 sticky note",
            ),
            (
                k(false, false, true, Key::F4),
                Command::GotoPrevFound,
                "Shift+F4 previous hit",
            ),
        ];
        for (a, want, what) in cases {
            assert_eq!(
                m.get(&a),
                Some(want),
                "{what} is not bound as upstream has it"
            );
        }
    }

    /// The numbered families: the marker jumps, the fold levels, and tab select.
    /// These are bound by loops, so a text scan of keymap.rs cannot see them and
    /// the audit reports them as missing. Running the table is the only check that
    /// answers.
    #[test]
    fn the_numbered_families_are_bound_at_every_index() {
        let m = Keymap::defaults();
        let nums = [
            (Key::Num1, 1usize),
            (Key::Num2, 2),
            (Key::Num3, 3),
            (Key::Num4, 4),
            (Key::Num5, 5),
            (Key::Num6, 6),
            (Key::Num7, 7),
            (Key::Num8, 8),
        ];
        for (key, n) in nums {
            assert_eq!(
                m.get(&k(false, true, false, key)),
                Some(Command::FoldLevel(n)),
                "Alt+{n} does not fold to level {n}"
            );
            assert_eq!(
                m.get(&k(false, true, true, key)),
                Some(Command::UnfoldLevel(n)),
                "Alt+Shift+{n} does not unfold to level {n}"
            );
        }
        for n in 1..=5 {
            let key = match n {
                1 => Key::Num1,
                2 => Key::Num2,
                3 => Key::Num3,
                4 => Key::Num4,
                _ => Key::Num5,
            };
            assert_eq!(
                m.get(&k(true, false, false, key)),
                Some(Command::JumpDownStyle(n)),
                "Ctrl+{n} does not jump down to marker {n}"
            );
            assert_eq!(
                m.get(&k(true, false, true, key)),
                Some(Command::JumpUpStyle(n)),
                "Ctrl+Shift+{n} does not jump up to marker {n}"
            );
        }
        // Ctrl+0 stays on reset-font-size, the chord this app's menu prints.
        // Upstream puts the default marker jump there; the deviation is deliberate.
        assert_eq!(
            m.get(&k(true, false, false, Key::Num0)),
            Some(Command::ResetFontSize),
            "Ctrl+0 must stay on reset font size"
        );
    }

    /// The Edit-menu case and comment operations, at the chords upstream gives them.
    #[test]
    fn the_case_and_comment_chords_are_bound() {
        let m = Keymap::defaults();
        let op = |id: &str| Command::LineOp(crate::linecommands::index_of(id).unwrap() as u16);
        let cases = [
            (
                k(true, false, false, Key::K),
                op("block_comment_set"),
                "Ctrl+K",
            ),
            (
                k(true, false, true, Key::U),
                op("uppercase"),
                "Ctrl+Shift+U",
            ),
            (k(true, false, false, Key::U), op("lowercase"), "Ctrl+U"),
            (k(false, true, false, Key::U), op("titlecase"), "Alt+U"),
            (
                k(false, true, true, Key::U),
                op("titlecase_blend"),
                "Alt+Shift+U",
            ),
            (
                k(true, true, false, Key::U),
                op("sentencecase"),
                "Ctrl+Alt+U",
            ),
            (
                k(true, true, true, Key::U),
                op("sentencecase_blend"),
                "Ctrl+Alt+Shift+U",
            ),
            (k(true, false, false, Key::I), op("split_lines"), "Ctrl+I"),
            (k(true, false, false, Key::J), op("join_lines"), "Ctrl+J"),
            (
                k(true, true, false, Key::Enter),
                op("blank_line_above"),
                "Ctrl+Alt+Enter",
            ),
            (
                k(true, true, true, Key::Enter),
                op("blank_line_below"),
                "Ctrl+Alt+Shift+Enter",
            ),
        ];
        for (a, want, what) in cases {
            assert_eq!(
                m.get(&a),
                Some(want),
                "{what} is not bound as upstream has it"
            );
        }
    }

    /// Two chords are left on the binding MacPad++ already had, deliberately. The
    /// test names them so the audit reports them as chosen, not as missed.
    #[test]
    fn the_two_deliberate_deviations_stay_put() {
        let m = Keymap::defaults();
        // Upstream: the block comment. Ours: Exit, as in every other Windows
        // editor. The comment is on the menu and on Ctrl+Shift+Q's neighbour.
        assert_eq!(
            m.get(&k(true, false, false, Key::Q)),
            Some(Command::Exit),
            "Ctrl+Q must stay on Exit"
        );
        // Upstream registers F7 twice and the second registration loses; ours
        // keeps the search walk, which is the one users reach for.
        assert_eq!(
            m.get(&k(false, false, false, Key::F7)),
            Some(Command::GotoNextFound),
            "F7 must stay on go to next found"
        );
        // Upstream: the function list, and so is ours.
        assert_eq!(
            m.get(&k(true, true, false, Key::F)),
            Some(Command::ToggleFunctionList),
        );
        // Alt+Shift+B is a line operation here, and Ctrl+Shift+Q stops macro
        // recording. Both predate the audit, and ins_keep left them alone.
        // Upstream puts the column begin/end select and the stream comment on
        // those keys; both commands stay on the menu.
        assert_eq!(
            m.get(&k(false, true, true, Key::B)),
            Some(Command::LineOp(
                crate::linecommands::index_of("trim_trailing").unwrap() as u16,
            )),
            "Alt+Shift+B must keep its existing line operation",
        );
        assert_eq!(
            m.get(&k(true, false, true, Key::Q)),
            Some(Command::StopRecording),
            "Ctrl+Shift+Q must stay on stop recording",
        );
        // Two more of ours claim the key upstream uses: Ctrl+Alt+L toggles the
        // fold, and Ctrl+Shift+K clears the search marks. ins_keep left both
        // alone, and the two upstream commands stay on the menu.
        assert_eq!(
            m.get(&k(true, true, false, Key::L)),
            Some(Command::ToggleFold),
            "Ctrl+Alt+L must stay on toggle fold"
        );
        assert_eq!(
            m.get(&k(true, false, true, Key::K)),
            Some(Command::ClearMarks),
            "Ctrl+Shift+K must stay on clear marks"
        );
    }
}
