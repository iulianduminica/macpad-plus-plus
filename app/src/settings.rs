// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Persistent settings, stored as TOML under the user's config directory.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1100.0,
            height: 720.0,
            maximized: false,
        }
    }
}

/// One Style Configurator override, keyed by the scope selector the theme rule
/// targets. A rule's index moves between themes; its selector does not, so the
/// selector is the key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleOverride {
    pub scope: String,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The font family's name, NUL-padded; empty means inherit the editor's.
    #[serde(default)]
    pub font: [u8; 24],
    /// The font size in points; 0 means inherit.
    #[serde(default)]
    pub font_size: u8,
}

/// The marker Notepad++ has used for years to mean "keep everything next to the
/// program". A MacPad++ that finds it beside its own exe is portable.
pub const PORTABLE_MARKER: &str = "doLocalConf.xml";

/// The portable config folder for a program living in `exe_dir`, if it is
/// portable: a `doLocalConf.xml` beside the exe, or `--portable` on the command
/// line. `force` is the flag, passed in so this is testable without relaunching.
pub fn portable_dir_for(exe_dir: &std::path::Path, force: bool) -> Option<PathBuf> {
    if force || exe_dir.join(PORTABLE_MARKER).is_file() {
        return Some(exe_dir.join("config"));
    }
    None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub font_size: f32,
    pub tab_width: usize,
    pub show_line_numbers: bool,
    pub word_wrap: bool,
    pub highlight_current_line: bool,
    /// Notepad++'s indent guides and matching-bracket highlight, both on by
    /// default because both are what people expect to see.
    pub indent_guides: bool,
    /// Notepad++'s Show Wrap Symbol: a marker at the end of every row that
    /// continues, so a wrapped paragraph reads as one line.
    pub wrap_symbol: bool,
    /// Notepad++'s "Change Search Engine...": the site "Search on Internet"
    /// sends the selection to. The query is appended, so the value ends with the
    /// `?q=` part and nothing else.
    pub search_engine: String,
    /// Notepad++'s View > Show Symbol. Each is its own switch because the menu
    /// offers them separately, and "Show All Characters" turns all of them on.
    pub show_eol: bool,
    pub show_space_tab: bool,
    pub show_control: bool,
    pub show_unicode_eol: bool,
    pub match_brackets: bool,
    /// Notepad++'s Synchronize Scrolling: in a split, the other pane follows the
    /// focused one. Off by default, because two files side by side usually show
    /// two different places.
    pub sync_scrolling: bool,
    /// Notepad++'s Synchronize Scrolling has separate switches for the vertical
    /// and horizontal axes; ours did not.
    pub sync_scrolling_h: bool,
    /// Notepad++'s Settings > Edit Context Menu: which items the editor's
    /// right-click menu shows.
    #[serde(default)]
    pub context_menu: crate::contextmenu::Enabled,
    pub theme: Theme,
    /// The syntax theme by name; empty means follow the UI's dark/light.
    pub syntax_theme: String,
    pub style_overrides: Vec<StyleOverride>,
    pub window: WindowState,
    pub recent_files: Vec<PathBuf>,
    pub max_recent_files: usize,
    pub confirm_close_unsaved: bool,
    /// UI language: "auto" (English) or a locale code such as "de" / "zh-CN".
    pub language: String,
    /// Reopen the previous session's documents at startup.
    pub restore_session: bool,
    /// How often the session is written while running, in seconds.
    pub session_autosave_secs: u64,
    // ---- The Backup page, control for control from preference.rc ------------
    /// "Enable session snapshot and periodic backup": the timer that writes the
    /// snapshot, so a crash loses nothing the user had not saved.
    pub snapshot_enabled: bool,
    /// "Trigger backup on modification in every N seconds."
    pub snapshot_secs: u64,
    /// "Backup path:" - where the snapshot goes. Empty is the config directory's
    /// own `backup` folder, which is what Notepad++ uses by default.
    pub snapshot_dir: String,
    /// "Remember inaccessible files from past session": keep a session entry whose
    /// file is gone, so the relocalizer can point at it. Off means the entry is
    /// dropped, which is what a user who moves folders between machines expects.
    pub keep_absent_files: bool,
    /// Notepad++'s "Backup on save" group: 0 none, 1 simple, 2 verbose.
    pub backup_on_save: u8,
    /// "Custom Backup Directory": the tick that lets the path below be edited.
    pub backup_dir_custom: bool,
    /// The custom "Backup on save" directory.
    pub backup_dir: String,
    /// The number of copies Verbose backup keeps per day.
    pub backup_verbose_copies: u8,
    /// Notepad++'s "Configure Update..." proxy, the `IDM_CONFUPDATERPROXY` item.
    /// Empty means the system's own proxy: an operating system configured for a
    /// corporate network should be honoured without this app knowing about it.
    pub updater_proxy: String,
    // ---- The Preferences pages, control for control from preference.rc ---
    /// Notepad++'s five icon sets: 0 standard, 1 small, 2 big, 3 Fluent small, 4 Fluent big.
    pub toolbar_icon_set: u8,
    /// The toolbar icon colour: 0 default, then blue, cyan, green, olive, purple, red, yellow.
    pub toolbar_icon_colour: u8,
    /// Partial colouring, the radio beside the colour list.
    pub toolbar_icon_partial: bool,
    /// The dark-mode swatch: 0 default, 1 red, 2 olive, 3 green, 4 cyan, 5 purple, 6 blue.
    pub darkmode_swatch: u8,
    /// The advanced scrolling feature, off for touchpads that jump.
    pub scrollbar_advanced: bool,
    /// Dragging selected text to move it.
    pub selected_text_drag_drop: bool,
    /// Make the current level folding commands toggleable.
    pub folding_toggle: bool,
    /// Copy or cut the whole line when nothing is selected.
    pub line_cut_copy_without_selection: bool,
    /// One custom colour for selected text foreground, not the theme's.
    pub selected_text_single_colour: bool,
    /// The colour the tick above applies.
    pub selected_text_colour: [u8; 3],
    /// Line wrap: 0 default, 1 aligned so a wrapped line starts under the text.
    pub line_wrap_mode: u8,
    /// Multi-Editing: Ctrl+click to put a second caret down.
    pub multi_editing: bool,
    /// Apply the non-printing appearance to C0, C1 and Unicode EOL.
    pub npc_include_unicode_eol: bool,
    /// Refuse to type a C0 control character into the document.
    pub npc_no_input_c0: bool,
    /// How a control character is drawn: 0 abbreviation, 1 codepoint.
    pub npc_appearance: u8,
    /// The colour C0 and C1 characters are drawn in.
    pub npc_colour: [u8; 3],
    /// The editor's corner style: 0 default, 1 square.
    pub round_corner: u8,
    /// Find in Files reads the file on disk, not the open buffer.
    pub fif_prefer_disk: bool,
    /// The Find dialog stays open after a search that writes to the results window.
    pub find_dialog_always_visible: bool,
    /// A monospaced font in the Find dialog.
    pub monospaced_font_find_dlg: bool,
    /// One entry per found line in the results window, not one per match.
    pub show_once_per_found_line: bool,
    /// The selection size past which the Find dialog pre-fills its field.
    pub inselection_threshold: u32,
    /// Always open a new document in addition to the restored session.
    pub new_doc_on_startup: bool,
    /// Treat a file with no BOM as UTF-8 rather than the local ANSI page.
    pub ansi_as_utf8: bool,
    /// The encoding a new document starts in: 0 UTF-8, 1 UTF-8 with BOM, 2 UTF-16 BE, 3 UTF-16 LE.
    pub default_encoding: u8,
    /// The pin-tab feature: a pinned tab survives File > Close All.
    pub tab_pin: bool,
    /// Draw the close and pin buttons on tabs that are not active.
    pub inactive_tab_buttons: bool,
    /// No drag and drop on the tab bar.
    pub tab_lock: bool,
    /// Reduce the tab bar to the vertical file switcher.
    pub tab_reduce: bool,
    /// Alternate icons on the tabs.
    pub tab_alt_icons: bool,
    /// Closing the last tab closes the window.
    pub exit_on_last_tab: bool,
    /// Hide the shortcut column on the right of the menu bar.
    pub hide_right_shortcuts: bool,
    /// The font the dialogs are drawn in.
    pub dialog_font_name: String,
    /// Its size.
    pub dialog_font_size: u32,
    /// Highlight matching pairs of braces and tags as the caret moves.
    pub smart_hilite: bool,
    /// Highlight the matching HTML/XML tag.
    pub tag_match_hilite: bool,
    /// Highlight the comment, PHP and ASP zones inside HTML.
    pub highlight_html_zone: bool,
    /// Highlight the pair in the other split view too.
    pub smart_hilite_another_view: bool,
    /// Backspace removes one indent level, not one space.
    pub backspace_unindent: bool,
    /// Use the default tab settings for every language.
    pub default_tab_value: bool,
    /// Auto indent: 0 basic, 1 advanced (keeps the brace structure).
    pub auto_indent_mode: u8,
    /// Treat a backslash as an escape character in SQL strings.
    pub backslash_is_escape_sql: bool,
    /// Group the language menu by first letter.
    pub lang_menu_compact: bool,
    /// Draw the change-history markers in the text, not only the margin.
    pub change_history_in_text: bool,
    pub fold_margin_style: u8,
    /// Ctrl+click follows a URL. Off on a slow machine.
    /// Autodetect the character encoding when a file has no marker.
    pub autodetect_encoding: bool,
    /// Show only the filename in the title bar, not the full path.
    pub short_title: bool,
    /// Most-recently-used order in the document list.
    pub style_mru: bool,
    /// Mute every sound the editor makes.
    pub mute_sounds: bool,
    /// Peek at a document by hovering its tab.
    pub doc_peeker: bool,
    /// The Document Switcher dialog (Ctrl+Tab).
    pub doc_switcher: bool,
    /// Follow a symbolic link when loading a folder into Folder as Workspace.
    pub symlinks_in_faw: bool,
    pub perf_clickable_link: bool,
    /// Smart highlighting. Off on a slow machine.
    pub perf_smart_hilite: bool,
    /// Open a file of 2 GB or more without asking.
    pub suppress_2gb_warning: bool,
    /// Make a URL in the text clickable.
    pub clickable_link: bool,
    /// Recognise a URL in the whole box around the caret, not only the word.
    pub clickable_link_fullbox: bool,
    /// 0 no cloud, 1 a path the user set.
    pub cloud_mode: u8,
    /// The cloud settings folder.
    pub cloud_path: String,
    pub print_header_bold: bool,
    /// Put the recent files in one submenu, not the File menu.
    pub recent_in_submenu: bool,
    /// Extra characters a word may contain.
    pub word_chars_custom: String,
    /// Open and save in the last directory used.
    pub remember_last_dir: bool,
    // ---- The last controls from preference.rc ---------------------------
    /// Notepad++'s General page hides the status bar; the plugin messages read the state back.
    pub hide_status_bar: bool,
    /// Hide the menu bar, with Alt or F10 to bring it back.
    pub hide_menu_bar: bool,
    /// Hide the tab bar, the Tab Bar page's own tick.
    pub hide_tab_bar: bool,
    /// Hide the toolbar, the Toolbar page's own tick.
    pub hide_toolbar: bool,
    /// Mark All matches case sensitively.
    pub mark_all_match_case: bool,
    /// Mark All matches whole words only.
    pub mark_all_whole_word: bool,
    /// Indent with a tab character, not spaces.
    pub indent_using_tab: bool,
    /// Display the bookmark margin.
    pub show_bookmark_margin: bool,
    /// Use the document's first line as an untitled tab's name.
    pub first_line_as_tab_name: bool,
    /// Invert the colours when printing.
    pub print_invert: bool,
    /// Check the recent files exist when the editor starts.
    pub recent_check_at_launch: bool,
    /// The Character Panel status-bar item.
    pub character_panel_visible: bool,
    /// The Clipboard History status-bar item.
    pub clipboard_history_visible: bool,
    /// The Document Switcher shows the first line of each document.
    pub doc_switcher_first_line: bool,
    /// Show bookmarks in the fold margin.
    pub fold_margin_show_bookmarks: bool,
    /// The caret blink rate, the page's slider: 0 off, 1 slow, 2 fast.
    pub caret_blink_rate: u8,
    /// Scroll past the last line, so the last line can sit at the top.
    pub scroll_beyond_last_line: bool,
    /// A custom colour for the non-printing characters.
    pub npc_custom_colour: bool,
    /// Use a custom word-character list instead of the default.
    pub word_char_list_custom: bool,
    /// The schemes a clickable link recognises.
    pub uri_schemes: String,
    // ---- The last controls from preference.rc ---------------------------
    /// The opening side of the three matched pairs Auto-Completion completes.
    pub matched_pair_open: [String; 3],
    /// The closing side of the same three pairs.
    pub matched_pair_close: [String; 3],
    /// Open and save in the current document's directory.
    pub open_save_follow_current: bool,
    /// Dropping a folder opens its files as tabs, not Folder as Workspace.
    pub drop_folder_as_files: bool,
    /// Highlight the attributes inside a tag.
    pub highlight_tag_attributes: bool,
    /// The line-number margin grows with the document, the page's Dynamic width radio.
    pub line_number_width_dynamic: bool,
    /// Peek at a document from the Document Map.
    pub peek_on_document_map: bool,
    /// Ask before Save All writes every dirty buffer.
    pub save_all_confirm: bool,
    /// Jump to the last line when a file grows underneath the editor.
    pub scroll_to_last_after_update: bool,
    /// Reload a file that changed on disk without asking.
    pub update_silently: bool,
    /// The Auto-updater combo: 0 ask, 1 notify, 2 download, 3 off.
    pub auto_update_choice: u8,
    /// What closing the window does: 0 exit, 1 go to the system tray.
    pub tray_action: u8,
    /// The Performance page's switch for Auto-Completion.
    pub allow_auto_completion: bool,
    /// The Performance page's switch for brace matching.
    pub allow_brace_match: bool,
    /// Treat a file over the size below as large: no syntax highlighting.
    pub large_file_restriction: bool,
    /// The size at which a file counts as large.
    pub large_file_size_mb: u32,
    /// How many files the File menu lists.
    pub recent_max_entries: u16,
    /// Use that number instead of Notepad++'s default.
    pub recent_customize_length: bool,
    /// Fill Find in Files' directory from the active document.
    pub fill_find_dir_from_doc: bool,
    /// Draw an inactive tab in a different colour.
    pub inactive_tab_colour: bool,
    /// Show only the pin button on a tab, not the close box.
    pub show_only_pinned_button: bool,
    /// Tint the toolbar icons with the system accent colour.
    pub toolbar_accent_colour: bool,
    /// The filled Fluent UI icon set, large or small.
    pub toolbar_filled_fluent: bool,
    /// The Plugin Panels status-bar item: the docked panels a plugin opens.
    pub plugin_panels_visible: bool,
    /// The Project Panels status-bar item.
    pub project_panels_visible: bool,
    /// Show a system tray icon with a menu.
    pub tray_enabled: bool,
    /// The window's close button hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Load Notepad++-ABI plugins from `<config>/MacPad++/plugins`.
    // ---- Settings pages the dialog audit found partial -----------------------
    // Each of these is a control Notepad++'s Preferences exposes and MacPad++
    // did not. They are listed here in the order the audit found them, with the
    // page each belongs to, so the next audit can check the map against code.

    /// Editing: caret width in pixels. Notepad++ offers 1..=4.
    pub caret_width: u8,
    /// Editing: caret blink period in milliseconds; 0 stops the blink.
    pub caret_blink_ms: u32,
    /// Editing: draw the current line as a frame instead of a highlight, and how
    /// thick the frame is.
    pub current_line_frame: bool,
    pub current_line_frame_width: u8,
    /// Editing: virtual space — the caret moves past the end of a line.
    pub virtual_space: bool,
    /// Editing: allow scrolling past the last line.
    pub scroll_past_end: bool,
    /// Editing: keep the selection when right-clicking outside it.
    pub right_click_keeps_selection: bool,
    /// Editing: Ctrl+C / Ctrl+X with no selection act on the whole line.
    pub line_cut_copy_no_selection: bool,
    /// Margins: a vertical line at these columns.
    pub edge_columns: Vec<usize>,
    /// Margins: draw the fold margin.
    pub fold_margin: bool,
    /// Margins: the gutter's left and right padding in pixels.
    pub margin_padding_left: u8,
    pub margin_padding_right: u8,
    /// Tab bar: the longest a tab's label gets before it is elided.
    pub tab_max_label_length: usize,
    /// Tab bar: a coloured bar marks the active tab.
    pub tab_active_bar: bool,
    /// Tab bar: double-clicking a tab closes the document.
    pub tab_double_click_close: bool,
    /// Tab bar: tabs can be pinned.
    pub tab_pinning: bool,
    /// Performance: above this size a file opens without syntax highlighting.
    pub large_file_mb: usize,
    /// Searching: fill the Find field from the selection, up to this many
    /// characters; past it, filling would paste a paragraph into a search box.
    pub fill_find_with_selection: bool,
    pub fill_find_max_chars: usize,
    /// Searching: the results panel lists one entry per matched line.
    pub results_one_per_line: bool,
    /// Auto-completion: complete while typing, from this many characters.
    pub autocomplete_on_input: bool,
    pub autocomplete_min_chars: u8,
    /// Auto-completion: accept with TAB, with ENTER, or with neither.
    pub autocomplete_tab: bool,
    pub autocomplete_enter: bool,
    /// Auto-completion: insert the closing half of these pairs.
    pub auto_insert_pairs: bool,
    /// Delimiter: characters treated as part of a word beyond letters and digits.
    pub word_character_list: String,
    /// Toolbar: show the strip at all, and use the smaller button size.
    pub toolbar_visible: bool,
    pub toolbar_small_icons: bool,
    // ---- Notepad++'s Multi-instance page (IDD_PREFERENCE_SUB_MULTIINSTANCE) ---
    // The fixture's three radios, in its order: 0 "Default (mono-instance)",
    // 1 "Always in multi-instance mode", 2 "Open session in a new instance (and
    // save session automatically on exit)".
    pub multi_instance_mode: u8,
    /// "Reverse default date time order (short && long formats)", the second
    /// group of the same page.
    pub datetime_reverse_order: bool,
    /// The pattern Insert Date Time writes. Notepad++ keeps this on the
    /// Multi-instance page and persists it, so the format a user picks survives
    /// a restart; the reverse-order tick above swaps between the two families of
    /// pattern this one is drawn from.
    pub datetime_format: String,
    // ---- Flags the plugin message surface exposes ---------------------------
    // Notepad++'s Editing page has "Enable smooth font display" and the margins
    // page has the editor border; the plugin messages NPPM_SETSMOOTHFONT and
    // NPPM_SETEDITORBORDEREDGE write them, and the getters read them back.
    pub smooth_font: bool,
    pub editor_border: bool,
    /// Notepad++'s "Auto indent" - `NPPM_ISAUTOINDENTON`.
    pub auto_indent: bool,
    /// The line-number margin's width mode: 0 = min width, 1 = don't grow.
    pub line_number_width: u32,
    // ---- Notepad++'s Print page (IDD_PREFERENCE_SUB_PRINT) -------------------
    // The dialog's controls, in its own groups: the two checkboxes, the four
    // colour options, the four margins in millimetres, and the header and footer
    // with their three parts each. The header and footer strings carry the seven
    // variables Notepad++'s combo box offers, expanded at print time.
    /// "Print line number".
    pub print_line_number: bool,
    /// "Print formfeed as page break".
    pub print_formfeed: bool,
    /// The colour option: 0 WYSIWYG, 1 invert, 2 black on white, 3 no background.
    pub print_colour_option: u8,
    /// The margins, in millimetres: top, left, right, bottom.
    pub print_margin_top: u32,
    pub print_margin_left: u32,
    pub print_margin_right: u32,
    pub print_margin_bottom: u32,
    pub print_header_left: String,
    pub print_header_middle: String,
    pub print_header_right: String,
    pub print_footer_left: String,
    pub print_footer_middle: String,
    pub print_footer_right: String,
    /// Delimiter: the pair Ctrl+double-click selects between.
    pub open_delimiter: String,
    pub close_delimiter: String,
    pub load_plugins: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            tab_width: 4,
            show_line_numbers: true,
            word_wrap: false,
            highlight_current_line: true,
            indent_guides: true,
            wrap_symbol: false,
            search_engine: "https://www.google.com/search?q=".to_string(),
            sync_scrolling_h: false,
            context_menu: crate::contextmenu::Enabled::default(),
            show_eol: false,
            show_space_tab: false,
            show_control: false,
            show_unicode_eol: false,
            match_brackets: true,
            sync_scrolling: false,
            theme: Theme::System,
            syntax_theme: String::new(),
            style_overrides: Vec::new(),
            window: WindowState::default(),
            recent_files: Vec::new(),
            max_recent_files: 20,
            confirm_close_unsaved: true,
            language: "auto".into(),
            restore_session: true,
            session_autosave_secs: 30,
            snapshot_enabled: false,
            snapshot_secs: 7,
            snapshot_dir: String::new(),
            keep_absent_files: true,
            backup_on_save: 0,
            backup_dir_custom: false,
            backup_dir: String::new(),
            backup_verbose_copies: 5,
            updater_proxy: String::new(),
            toolbar_icon_set: 0,
            toolbar_icon_colour: 0,
            toolbar_icon_partial: false,
            darkmode_swatch: 0,
            scrollbar_advanced: true,
            selected_text_drag_drop: true,
            folding_toggle: false,
            line_cut_copy_without_selection: true,
            selected_text_single_colour: false,
            selected_text_colour: [255, 255, 255],
            line_wrap_mode: 0,
            multi_editing: true,
            npc_include_unicode_eol: false,
            npc_no_input_c0: false,
            npc_appearance: 0,
            npc_colour: [128, 128, 128],
            round_corner: 0,
            fif_prefer_disk: false,
            find_dialog_always_visible: false,
            monospaced_font_find_dlg: false,
            show_once_per_found_line: false,
            inselection_threshold: 0,
            new_doc_on_startup: false,
            ansi_as_utf8: false,
            default_encoding: 0,
            tab_pin: true,
            inactive_tab_buttons: false,
            tab_lock: false,
            tab_reduce: false,
            tab_alt_icons: false,
            exit_on_last_tab: false,
            hide_right_shortcuts: false,
            dialog_font_name: "MS Shell Dlg".to_string(),
            dialog_font_size: 9,
            smart_hilite: true,
            tag_match_hilite: true,
            highlight_html_zone: false,
            smart_hilite_another_view: false,
            backspace_unindent: false,
            default_tab_value: true,
            auto_indent_mode: 0,
            backslash_is_escape_sql: false,
            lang_menu_compact: false,
            change_history_in_text: false,
            fold_margin_style: 0,
            perf_clickable_link: true,
            autodetect_encoding: true,
            short_title: false,
            style_mru: false,
            mute_sounds: false,
            doc_peeker: false,
            doc_switcher: true,
            symlinks_in_faw: true,
            perf_smart_hilite: true,
            suppress_2gb_warning: false,
            clickable_link: true,
            clickable_link_fullbox: false,
            cloud_mode: 0,
            cloud_path: String::new(),
            print_header_bold: false,
            recent_in_submenu: false,
            word_chars_custom: String::new(),
            remember_last_dir: true,
            hide_status_bar: false,
            hide_menu_bar: false,
            hide_tab_bar: false,
            hide_toolbar: false,
            mark_all_match_case: false,
            mark_all_whole_word: false,
            indent_using_tab: true,
            show_bookmark_margin: true,
            first_line_as_tab_name: false,
            print_invert: false,
            recent_check_at_launch: true,
            character_panel_visible: false,
            clipboard_history_visible: false,
            doc_switcher_first_line: false,
            fold_margin_show_bookmarks: true,
            caret_blink_rate: 1,
            scroll_beyond_last_line: false,
            npc_custom_colour: false,
            word_char_list_custom: false,
            uri_schemes: "http;https;file;ftp;sftp;mailto".to_string(),
            matched_pair_open: ["(".to_string(), "[".to_string(), "{".to_string()],
            matched_pair_close: [")".to_string(), "]".to_string(), "}".to_string()],
            open_save_follow_current: false,
            drop_folder_as_files: false,
            highlight_tag_attributes: false,
            line_number_width_dynamic: false,
            peek_on_document_map: false,
            save_all_confirm: true,
            scroll_to_last_after_update: false,
            update_silently: false,
            auto_update_choice: 0,
            tray_action: 0,
            allow_auto_completion: true,
            allow_brace_match: true,
            large_file_restriction: false,
            large_file_size_mb: 2048,
            recent_max_entries: 20,
            recent_customize_length: false,
            fill_find_dir_from_doc: false,
            inactive_tab_colour: false,
            show_only_pinned_button: false,
            toolbar_accent_colour: false,
            toolbar_filled_fluent: false,
            project_panels_visible: true,
            plugin_panels_visible: true,
            tray_enabled: true,
            close_to_tray: false,
            load_plugins: false,
            // The defaults below are Notepad++'s, not inventions: a settings page
            // that opens with different boxes ticked than Notepad++'s is a parity
            // gap the map would not show.
            caret_width: 1,
            caret_blink_ms: 500,
            current_line_frame: false,
            current_line_frame_width: 1,
            virtual_space: false,
            scroll_past_end: false,
            right_click_keeps_selection: false,
            line_cut_copy_no_selection: true,
            edge_columns: vec![80],
            fold_margin: true,
            margin_padding_left: 0,
            margin_padding_right: 0,
            tab_max_label_length: 100,
            tab_active_bar: true,
            tab_double_click_close: false,
            tab_pinning: false,
            large_file_mb: 20,
            fill_find_with_selection: true,
            fill_find_max_chars: 300,
            results_one_per_line: false,
            autocomplete_on_input: false,
            autocomplete_min_chars: 1,
            autocomplete_tab: true,
            autocomplete_enter: true,
            auto_insert_pairs: false,
            word_character_list: String::new(),
            toolbar_visible: true,
            toolbar_small_icons: false,
            multi_instance_mode: 0,
            datetime_reverse_order: false,
            datetime_format: "%Y-%m-%d %H:%M:%S".to_string(),
            smooth_font: true,
            editor_border: true,
            auto_indent: true,
            line_number_width: 0,
            print_line_number: true,
            print_formfeed: false,
            print_colour_option: 0,
            print_margin_top: 20,
            print_margin_left: 20,
            print_margin_right: 20,
            print_margin_bottom: 20,
            print_header_left: "$(FULL_CURRENT_PATH)".to_string(),
            print_header_middle: String::new(),
            print_header_right: "$(CURRENT_PRINTING_PAGE)".to_string(),
            print_footer_left: "$(SHORT_DATE)".to_string(),
            print_footer_middle: String::new(),
            print_footer_right: "$(TIME)".to_string(),
            open_delimiter: String::new(),
            close_delimiter: String::new(),
        }
    }
}

impl Settings {
    pub fn config_dir() -> PathBuf {
        // Portable first: a `doLocalConf.xml` beside the exe, or --portable,
        // keeps the whole editor in one folder that travels on a stick.
        let force = std::env::args().any(|a| a == "--portable");
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .and_then(|d| portable_dir_for(&d, force))
        {
            return dir;
        }
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("MacPad++")
    }

    /// Why the config folder is where it is, for the settings-location dialog.
    pub fn config_is_portable() -> bool {
        let force = std::env::args().any(|a| a == "--portable");
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .is_some_and(|d| portable_dir_for(&d, force).is_some())
    }

    pub fn file_path() -> PathBuf {
        Self::config_dir().join("settings.toml")
    }

    /// Load settings; a missing or broken file falls back to defaults, which
    /// is what Notepad++ does with a corrupt config.
    pub fn load() -> Self {
        match fs::read_to_string(Self::file_path()) {
            Ok(s) => {
                // Windows editors, PowerShell included, like to prepend a BOM;
                // the TOML parser rejects it.
                let s = s.trim_start_matches('\u{feff}');
                toml::from_str(s).unwrap_or_default()
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::file_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let body =
            toml::to_string_pretty(self).map_err(|e| std::io::Error::other(e.to_string()))?;
        fs::write(path, body)
    }

    pub fn push_recent(&mut self, path: &PathBuf) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.clone());
        self.recent_files.truncate(self.max_recent_files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_through_toml() {
        let s = Settings::default();
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.font_size, s.font_size);
        assert_eq!(back.tab_width, s.tab_width);
        assert_eq!(back.theme, s.theme);
    }

    #[test]
    fn partial_file_uses_defaults_for_missing_keys() {
        let back: Settings = toml::from_str("font_size = 18.0\n").unwrap();
        assert_eq!(back.font_size, 18.0);
        assert_eq!(back.tab_width, 4);
    }

    #[test]
    fn a_utf8_bom_is_tolerated() {
        // PowerShell's Set-Content -Encoding UTF8 writes one. The TOML parser
        // accepts it; the loader strips it as well so a stricter parser later
        // cannot break startup.
        let with_bom = "\u{feff}font_size = 18.0\n";
        let direct: Settings = toml::from_str(with_bom).unwrap();
        assert_eq!(direct.font_size, 18.0);
        let trimmed = with_bom.trim_start_matches('\u{feff}');
        let back: Settings = toml::from_str(trimmed).unwrap();
        assert_eq!(back.font_size, 18.0);
        assert_eq!(back.tab_width, 4);
    }

    #[test]
    fn recent_files_are_deduped_and_capped() {
        let mut s = Settings {
            max_recent_files: 3,
            ..Default::default()
        };
        for name in ["a", "b", "c", "d", "b"] {
            s.push_recent(&PathBuf::from(name));
        }
        assert_eq!(s.recent_files.len(), 3);
        assert_eq!(s.recent_files[0], PathBuf::from("b"));
    }
    #[test]
    fn a_marker_file_beside_the_exe_makes_the_installation_portable() {
        let dir = std::env::temp_dir().join(format!("macpad-portable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // No marker: not portable, so settings stay in the user profile.
        assert_eq!(portable_dir_for(&dir, false), None);
        // --portable alone is enough.
        assert_eq!(
            portable_dir_for(&dir, true),
            Some(dir.join("config")),
            "the flag puts config beside the exe"
        );
        // The marker file alone is enough, which is how Notepad++ does it.
        std::fs::write(dir.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(portable_dir_for(&dir, false), Some(dir.join("config")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_directory_that_is_not_a_marker_does_not_count() {
        let dir = std::env::temp_dir().join(format!("macpad-portable2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A folder with the marker's name is not the marker.
        std::fs::create_dir_all(dir.join(PORTABLE_MARKER)).unwrap();
        assert_eq!(portable_dir_for(&dir, false), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
