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
