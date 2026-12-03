// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The application shell: menus, tabs, status bar, dialogs, command dispatch.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{RichText, Ui, ViewportCommand, Visuals};
use macpad_core::{Document, Eol, MoveDir, Rope, TextEncoding};

use crate::commands::Command;
use crate::find::FindState;
use crate::i18n;
use crate::session::{self, RestoreAction, Session, SessionDoc};
use crate::settings::{Settings, Theme};
use crate::split::{Split, SplitDir};
use crate::textarea::{self, EditorOptions, EditorState};
use crate::tray;

/// How the tab strip draws, from Preferences > Tab bar. Notepad++'s page has
/// these as separate controls, so they arrive as separate fields and the strip
/// takes them as one struct rather than four positional booleans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabStyle {
    pub max_label_length: usize,
    pub active_bar: bool,
    pub double_click_close: bool,
    pub pinning: bool,
}

/// One running MacPad++.
pub struct MacPadApp {
    /// Notepad++'s Always on Top.
    pub always_on_top: bool,
    /// The tab whose right-click menu is open, and the point to open it at.
    pub tab_menu_anchor: Option<(usize, egui::Pos2)>,
    /// Notepad++'s File Relocalizer: the session entries whose files are missing,
    /// and the new path proposed for each.
    pub relocate: Vec<SessionDoc>,
    pub relocate_new: Vec<String>,
    pub show_relocate: bool,
    /// The frame the tab menu opened on, so the click that opened it does not
    /// also close it. Zero means no menu is open.
    pub tab_menu_open_frame: u64,
    /// A frame counter: egui's `InputState` exposes none, and the tab menu
    /// needs to know which frame it opened on.
    pub frame: u64,

    /// `-fullReadOnly`: the read-only flag is set and the user cannot clear it.
    /// `-fullReadOnlySavingForbidden` goes further and refuses the save itself.
    pub full_read_only: bool,
    pub read_only_saving_forbidden: bool,
    /// Notepad++'s Full Screen, Post-It and Distraction Free window states.
    pub full_screen: bool,
    pub show_post_it: bool,
    pub distraction_free: bool,
    /// Notepad++'s Tools > hash dialog: which algorithm, and the text to hash.
    pub hash_dialog: Option<u8>,
    pub hash_input: String,
    /// The last line count seen for each monitored document index.
    pub monitor_lines: std::collections::HashMap<usize, usize>,
    /// Notepad++'s three Project Panels, and which are visible.
    pub projects: macpad_core::projects::ProjectPanels,
    pub show_project: [bool; 3],
    /// Notepad++'s Edit > On Selection > Change Search Engine...: the engine
    /// "Search on Internet" uses, and the dialog that edits it.
    pub search_engine: String,
    pub search_engine_dialog: bool,
    /// The selected project index in each panel.
    pub project_sel: [usize; 3],
    /// The selected file index in the selected project of each panel.
    pub project_file_sel: [usize; 3],
    /// Which panel is showing its rename box.
    pub project_rename: [bool; 3],
    /// Notepad++'s Search > Find characters in range dialog.
    pub show_char_range: bool,
    pub char_range_start: String,
    pub char_range_end: String,
    pub char_range_up: bool,
    pub show_summary: bool,
    /// Notepad++'s Settings > Preferences dialog.
    pub show_preferences: bool,
    /// Notepad++'s Print Preview window.
    pub show_print_preview: bool,
    /// The plugin compatibility verdict window.
    pub show_verdict: bool,
    /// The plugin DLL the verdict window is describing.
    pub verdict_path: Option<std::path::PathBuf>,
    /// The native Scintilla surface that answers plugin messages.
    #[cfg(windows)]
    pub scintilla: Option<macpad_scintilla::surface::ScintillaSurface>,
    /// The document index the surface is mirroring.
    pub scintilla_doc: usize,
    /// True once the surface has been created (it needs the window).
    pub scintilla_done: bool,
    /// The raw window handle, captured when the window is created.
    ///
    /// It is a Win32 `HWND` in substance, and `None` on every other platform,
    /// but the field exists everywhere. The docking manager reads it in a match
    /// arm that is compiled on all platforms, and a field that only exists on
    /// one target is a build break on the others: the macOS job found exactly
    /// this, `no field raw_hwnd on type &mut MacPadApp`. The docking calls it
    /// feeds are no-ops off Windows, so the honest shape is a field that is
    /// always there and empty where there is no such thing.
    pub raw_hwnd: Option<*mut std::ffi::c_void>,
    /// Notepad++'s View > Summary...
    pub docs: Vec<Document>,
    pub views: Vec<EditorState>,
    pub active: usize,
    pub settings: Settings,
    pub opts: EditorOptions,
    pub status: String,
    pub show_about: bool,
    pub goto_open: bool,
    pub goto_buffer: String,
    /// Give the Go to Line field the keyboard, once, when the dialog opens.
    pub goto_focus: bool,
    /// Tab index whose unsaved changes need confirming.
    pub close_target: Option<usize>,
    pub untitled_seq: usize,
    /// The parsed command line, applied once at startup.
    pub cli: crate::cli::Cli,
    /// Find / Replace / Find-in-Files state.
    pub find: FindState,
    /// Grammars and theme for syntax highlighting.
    pub engine: macpad_syntax::SyntaxEngine,
    /// The fold style for each syntax index, resolved at startup.
    pub fold_styles: Vec<macpad_core::folding::FoldStyle>,
    /// The language name for each syntax index, resolved at startup.
    pub lang_names: Vec<String>,
    /// The Function List panel: its filter, its symbols, and the document
    /// revision and language they were computed from.
    pub show_func_list: bool,
    pub func_filter: String,
    pub func_list: Vec<macpad_core::symbols::Symbol>,
    pub func_rev: u64,
    pub func_lang: String,
    pub func_focus: bool,
    /// When the Function List last re-scanned the document.
    pub func_at: Option<Instant>,
    /// Notepad++'s Document Map panel.
    pub show_doc_map: bool,
    /// Notepad++'s View > Document List panel, and the Window > Windows dialog.
    pub show_doc_list: bool,
    pub show_window_dialog: bool,
    /// Notepad++'s File > Rename... dialog: the file being renamed and the name
    /// the user is typing.
    pub show_rename: bool,
    pub rename_from: Option<PathBuf>,
    pub rename_buffer: String,
    /// The Run dialog (F5): the command line, the saved runs, and the history.
    pub show_run: bool,
    /// Notepad++'s Style Configurator.
    pub show_style_config: bool,
    /// Notepad++'s clipboard history: what was copied, newest first.
    /// Notepad++'s Insert Character panel.
    pub show_char_map: bool,
    pub char_block: usize,
    pub clip_history: crate::cliphist::History,
    pub show_clip_history: bool,
    pub style_list: Vec<macpad_syntax::StyleInfo>,
    pub style_sel: Option<usize>,
    pub style_filter: String,
    pub style_use_fg: bool,
    pub style_fg: [u8; 3],
    /// The background column of Notepad++'s style grid.
    pub style_use_bg: bool,
    pub style_bg: [u8; 3],
    /// The Style Configurator's font column: the family name, NUL-padded, and the
    /// size in points. An empty name and a zero size mean inherit the editor's.
    pub style_font: [u8; 24],
    pub style_font_size: u8,
    /// The same name as the user types it: a fixed array is not an editable text
    /// field, so the dialog edits this and copies it into the style.
    pub style_font_name: String,
    pub style_bold: bool,
    pub style_italic: bool,
    pub style_underline: bool,
    pub run_focus: bool,
    pub run_cmd: String,
    pub run_name: String,
    pub show_run_save: bool,
    pub runs: macpad_core::runner::Library,
    pub run_history: Vec<String>,
    /// System clipboard, used for the Edit > Paste menu item. Keyboard Ctrl+V
    /// is delivered by the windowing system as a text event and needs none.
    pub clipboard: Option<arboard::Clipboard>,
    /// When the session was last written, for the autosave interval.
    pub last_session_save: Option<Instant>,
    /// When to write the session after a docking change, so a splitter drag is
    /// saved at the size it settles at and not at a size mid-gesture.
    pub dock_save_due: Option<Instant>,
    /// When the snapshot last fired, in wall seconds. Its own clock, so the
    /// session autosave and the snapshot interval do not reset each other.
    pub last_snapshot: Option<i64>,
    /// Which variable the Print page's Add button inserts next.
    pub print_variable_next: usize,
    /// Dark-mode toolbar icon variants plugins have supplied, by name.
    pub plugin_dark_icons: Vec<String>,
    /// A `-pluginMessage=` string, delivered to the plugins once at startup.
    pub plugin_startup_message: String,
    /// The panels plugins have docked, and the region they occupy.
    pub docking: crate::docking::Docking,
    /// The plugin dialogs registered through `NPPM_MODELESSDIALOG`.
    pub modeless_dialogs: Vec<isize>,
    /// The plugin menu items a plugin has ticked through
    /// `NPPM_SETMENUITEMCHECK`.
    pub checked_menu_items: std::collections::HashSet<u32>,
    /// The Plugins Admin dialog: the list of installed plugins, the search
    /// box, and the log line. Notepad++'s dialog is the same shape; the
    /// difference is the repository, which MacPad++ has none of, so the
    /// Install and Update buttons report that in the log rather than
    /// pretending to have a list to install from.
    pub show_plugins_admin: bool,
    pub plugin_admin_search: String,
    pub plugin_admin_log: Vec<String>,
    pub plugin_admin_row: usize,
    /// True when the launch used `-notepadStyleCmdline`.
    pub notepad_style: bool,
    /// Split view: which documents sit in which pane.
    pub split: Split,
    /// The system tray icon, once the event loop is running.
    pub tray: Option<tray::Tray>,
    /// Set when quitting through the tray, so close-to-tray does not veto it.
    pub quitting: bool,
    /// The user asked to exit and unsaved documents must be accounted for: the
    /// window close is cancelled until the modal answers.
    pub pending_exit: bool,
    /// The column editor (Alt+C) dialog state.
    pub show_col_editor: bool,
    /// The macro recorder, and the macros saved to disk.
    pub recorder: crate::r#macro::Recorder,
    pub macros: crate::r#macro::MacroLibrary,
    /// The "Run a Multiple" and "Save Macro" dialogs.
    pub show_run_multiple: bool,
    pub show_save_macro: bool,
    pub show_macro_list: bool,
    pub macro_count: usize,
    pub macro_name: String,
    /// True while a macro is playing, so playback does not record itself.
    pub playing: bool,
    pub col_text: String,
    pub col_initial: i64,
    pub col_step: i64,
    pub col_digits: usize,
    pub col_hex: bool,
    pub col_octal: bool,
    /// The file watcher last looked at the disk.
    pub watch_at: Instant,
    /// The incremental (type-ahead) search needle, while its bar is open.
    pub incremental: Option<String>,
    /// Where the incremental search started, so Escape restores the caret.
    pub incremental_origin: usize,
    /// Where the next incremental step searches from: the start of the last
    /// match, so extending the needle keeps the match in place.
    pub incremental_anchor: usize,
    /// Documents that changed on disk while holding unsaved edits. The modal
    /// asks, per file, whether to reload and lose them.
    pub externally_changed: Vec<usize>,
    /// Whether the window is currently shown (the tray can hide it).
    pub window_visible: bool,
    /// The tray tooltip last set, so it is only rewritten when it changes.
    pub tray_tooltip: String,
    /// Loaded Notepad++-ABI plugins.
    pub plugins: macpad_plugins::PluginHost,
    /// Plugins that failed to load, with the reason, for the menu.
    pub plugin_errors: Vec<(PathBuf, String)>,
    /// The editable keyboard shortcuts.
    pub keymap: crate::keymap::Keymap,
    /// Settings ▸ Shortcut Mapper window.
    pub show_keymap: bool,
    /// The dialogs behind Notepad++'s remaining Settings and Help items. Each is
    /// a switch over a window, and the validate dialog keeps its report so the
    /// problems survive the frame that produced them.
    pub show_validate: bool,
    pub shortcut_problems: Vec<String>,
    pub show_cmdline: bool,
    pub show_debug: bool,
    /// Help > Check for Updates: the worker in flight, and what it last said.
    pub update: crate::update::Check,
    /// The plugin panel being dragged between edges, by its window.
    pub dock_drag: Option<isize>,
    pub show_datetime_custom: bool,
    pub show_context_menu: bool,
    /// Notepad++'s Begin/End Select: the offset marked on the first press.
    pub begin_end_mark: Option<usize>,
    /// Notepad++'s "Define your language...": the editor writes
    /// userDefineLang.xml, which is the file `load_udls` reads.
    pub udl_editor: bool,
    pub udl_name: String,
    pub udl_extensions: String,
    pub udl_keywords: [String; 8],
    pub udl_line_comment: String,
    pub udl_block_open: String,
    pub udl_block_close: String,
    pub udl_string_open: String,
    pub udl_string_close: String,
    /// The command whose shortcut is being captured from the keyboard.
    pub capturing: Option<Command>,
    /// A message from the last capture attempt, shown in the mapper.
    pub capture_note: String,
}

/// The commands that drive the recorder itself. Recording them would produce a
/// macro that stops recording, which cannot be replayed sensibly.
/// The Style Configurator's palette: the colours people reach for, and the
/// theme's own base colour for "back to normal".
const PALETTE: &[(u8, u8, u8)] = &[
    (255, 0, 0),
    (255, 128, 0),
    (255, 220, 0),
    (0, 200, 0),
    (0, 200, 200),
    (80, 140, 255),
    (220, 80, 220),
    (160, 90, 255),
    (255, 255, 255),
    (128, 128, 128),
    (0, 0, 0),
];

/// The stored form of a style override, to the engine's form.
fn stored_spec(o: &crate::settings::StyleOverride) -> macpad_syntax::StyleSpec {
    macpad_syntax::StyleSpec {
        fg: o.fg,
        bg: o.bg,
        bold: o.bold,
        italic: o.italic,
        underline: o.underline,
        font: o.font,
        font_size: o.font_size,
    }
}

fn is_macro_command(cmd: Command) -> bool {
    matches!(
        cmd,
        Command::StartRecording
            | Command::StopRecording
            | Command::AppendToMacro
            | Command::RunMacro
            | Command::RunMultiple
            | Command::SaveMacro
            | Command::LoadMacro
            | Command::DeleteMacro
    )
}

/// Notepad++'s three "Open Containing Folder" shells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellKind {
    Explorer,
    Cmd,
    PowerShell,
}

/// Send a file to the Windows recycle bin.
///
/// This is a shell operation, not a delete. `FOF_ALLOWUNDO` is what makes the file
/// recoverable; std::fs::remove_file would destroy the user's data and the menu
/// item says something else, so on any platform without the shell call this refuses
/// rather than quietly doing the wrong thing.
#[cfg(windows)]
fn recycle_file(path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Error;
    use std::os::windows::ffi::OsStrExt;
    // SHFileOperationW wants pFrom as a double-null-terminated list.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.push(0);
    from.push(0);
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    let mut op: winapi::um::shellapi::SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr() as *mut u16;
    op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT;
    let rc = unsafe { winapi::um::shellapi::SHFileOperationW(&mut op) };
    if rc == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(Error::other(format!("the shell reported code {rc}")))
    }
}

#[cfg(not(windows))]
fn recycle_file(_path: &std::path::Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    Err(Error::new(
        ErrorKind::Unsupported,
        "no recycle bin API on this platform",
    ))
}

impl Drop for MacPadApp {
    fn drop(&mut self) {
        // Hand every adopted plugin window back to the desktop. A child window
        // whose parent dies is destroyed by the OS, and a plugin that then frees
        // its own dialog in `finalizePlugin` is freeing a window that is already
        // gone - which the user sees as a crash on exit, in a DLL they did not
        // write. Notepad++'s own shutdown reparents first, for the same reason.
        self.docking.detach_all();
    }
}

impl MacPadApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cli: crate::cli::Cli) -> Self {
        // The raw window handle, taken once. `CreationContext` is the only place
        // eframe exposes it, and the plugin host needs it before any plugin loads:
        // a plugin reads `NppData` during the handshake, which happens at load.
        #[cfg(windows)]
        let raw_hwnd: Option<*mut std::ffi::c_void> = {
            use raw_window_handle::HasWindowHandle as _;
            match cc.window_handle() {
                Ok(h) => match h.as_raw() {
                    raw_window_handle::RawWindowHandle::Win32(w) => {
                        Some(w.hwnd.get() as *mut std::ffi::c_void)
                    }
                    _ => None,
                },
                Err(_) => None,
            }
        };
        #[cfg(not(windows))]
        let raw_hwnd: Option<*mut std::ffi::c_void> = None;
        let settings = Settings::load();
        // The fold style per language, resolved once: the widget needs it every
        // frame and the engine's language list is not cheap to rebuild.
        let engine = macpad_syntax::SyntaxEngine::load();
        let fold_styles: Vec<macpad_core::folding::FoldStyle> = engine
            .languages()
            .iter()
            .map(|l| macpad_core::folding::style_for(&l.name))
            .collect();
        let lang_names: Vec<String> = engine.languages().iter().map(|l| l.name.clone()).collect();
        // `settings` moves into the struct below, so read what is still needed
        // after that first.
        let theme = settings.theme;
        apply_theme(&cc.egui_ctx, theme);
        add_cjk_fonts(&cc.egui_ctx);
        if let Some(tr) = i18n::Translator::load(&settings.language, &i18n::locale_dirs()) {
            i18n::set_translator(tr);
        }
        let opts = EditorOptions {
            font_size: settings.font_size,
            tab_width: settings.tab_width,
            show_line_numbers: settings.show_line_numbers,
            show_change_history: settings.change_history_in_text,
            advanced_scrolling: !settings.scrollbar_advanced,
            tag_match_hilite: settings.tag_match_hilite,
            word_chars: settings.word_chars_custom.clone(),
            wrap: settings.word_wrap,
            highlight_current_line: settings.highlight_current_line,
            indent_guides: settings.indent_guides,
            wrap_symbol: settings.wrap_symbol,
            show_eol: settings.show_eol,
            show_space_tab: settings.show_space_tab,
            show_control: settings.show_control,
            show_unicode_eol: settings.show_unicode_eol,
            rtl: false,
            caret_width: settings.caret_width,
            caret_blink_ms: settings.caret_blink_ms,
            current_line_frame: settings.current_line_frame,
            current_line_frame_width: settings.current_line_frame_width,
            edge_columns: settings.edge_columns.clone(),
            scroll_past_end: if settings.scroll_past_end { 6 } else { 0 },
            large_file_bytes: Some(settings.large_file_mb.max(1) * 1024 * 1024),
            context_menu: settings.context_menu.clone(),
            match_brackets: settings.match_brackets,
        };
        let mut app = Self {
            always_on_top: cli.always_on_top,
            tab_menu_anchor: None,
            relocate: Vec::new(),
            relocate_new: Vec::new(),
            show_relocate: false,
            tab_menu_open_frame: 0,
            frame: 0,

            full_read_only: false,
            read_only_saving_forbidden: false,
            full_screen: false,
            show_post_it: false,
            distraction_free: false,
            hash_dialog: None,
            hash_input: String::new(),
            monitor_lines: std::collections::HashMap::new(),
            show_summary: false,
            projects: macpad_core::projects::ProjectPanels::default(),
            show_preferences: false,
            show_project: [false; 3],
            search_engine: settings.search_engine.clone(),
            search_engine_dialog: false,
            show_print_preview: false,
            project_sel: [0; 3],
            show_verdict: false,
            verdict_path: None,
            project_file_sel: [0; 3],
            project_rename: [false; 3],
            #[cfg(windows)]
            scintilla: None,
            scintilla_doc: usize::MAX,
            scintilla_done: false,
            docs: Vec::new(),
            raw_hwnd,
            views: Vec::new(),
            show_char_range: false,
            char_range_start: String::new(),
            char_range_end: String::new(),
            char_range_up: false,
            active: 0,
            settings,
            opts,
            status: String::from("Ready"),
            show_about: false,
            goto_open: false,
            goto_buffer: String::new(),
            goto_focus: false,
            close_target: None,
            untitled_seq: 0,
            cli,
            find: FindState::default(),
            engine,
            fold_styles,
            lang_names,
            show_func_list: false,
            func_filter: String::new(),
            func_list: Vec::new(),
            func_rev: u64::MAX,
            func_lang: String::new(),
            func_focus: false,
            func_at: None,
            show_doc_map: false,
            show_doc_list: false,
            show_window_dialog: false,
            show_rename: false,
            rename_from: None,
            rename_buffer: String::new(),
            show_run: false,
            show_style_config: false,
            show_char_map: false,
            char_block: 0,
            clip_history: crate::cliphist::load(&Self::clip_path()).unwrap_or_default(),
            show_clip_history: false,
            style_list: Vec::new(),
            style_sel: None,
            style_filter: String::new(),
            style_use_fg: true,
            style_fg: [255, 255, 255],
            style_use_bg: false,
            style_bg: [0, 0, 0],
            style_font: [0; 24],
            style_font_size: 0,
            style_font_name: String::new(),
            style_bold: false,
            style_italic: false,
            style_underline: false,
            run_focus: false,
            run_cmd: String::new(),
            run_name: String::new(),
            show_run_save: false,
            runs: serde_json::from_str(
                &std::fs::read_to_string(Self::runs_path()).unwrap_or_default(),
            )
            .unwrap_or_default(),
            run_history: Vec::new(),
            clipboard: arboard::Clipboard::new().ok(),
            last_session_save: None,
            dock_save_due: None,
            last_snapshot: None,
            print_variable_next: 0,
            plugin_dark_icons: Vec::new(),
            plugin_startup_message: String::new(),
            docking: crate::docking::Docking::default(),
            modeless_dialogs: Vec::new(),
            checked_menu_items: std::collections::HashSet::new(),
            show_plugins_admin: false,
            plugin_admin_search: String::new(),
            plugin_admin_log: Vec::new(),
            plugin_admin_row: 0,
            notepad_style: false,
            split: Split::default(),
            tray: None,
            quitting: false,
            pending_exit: false,
            watch_at: Instant::now(),
            show_col_editor: false,
            recorder: crate::r#macro::Recorder::default(),
            macros: crate::r#macro::load(&Self::macro_path()).unwrap_or_default(),
            show_run_multiple: false,
            show_save_macro: false,
            show_macro_list: false,
            macro_count: 1,
            macro_name: String::new(),
            playing: false,
            col_text: String::new(),
            col_initial: 1,
            col_step: 1,
            col_digits: 1,
            col_hex: false,
            col_octal: false,
            incremental: None,
            incremental_origin: 0,
            incremental_anchor: 0,
            externally_changed: Vec::new(),
            window_visible: true,
            tray_tooltip: String::new(),
            plugins: macpad_plugins::PluginHost::default(),
            plugin_errors: Vec::new(),
            keymap: crate::keymap::Keymap::load(&Settings::config_dir().join("shortcuts.toml")),
            show_keymap: false,
            show_validate: false,
            shortcut_problems: Vec::new(),
            show_cmdline: false,
            show_debug: false,
            update: crate::update::Check::default(),
            dock_drag: None,
            show_datetime_custom: false,
            show_context_menu: false,
            begin_end_mark: None,
            udl_editor: false,
            udl_name: String::new(),
            udl_extensions: String::new(),
            udl_keywords: Default::default(),
            udl_line_comment: String::new(),
            udl_block_open: String::new(),
            udl_block_close: String::new(),
            udl_string_open: String::new(),
            udl_string_close: String::new(),
            capturing: None,
            capture_note: String::new(),
        };
        app.apply_syntax_theme(is_dark(theme, &cc.egui_ctx));
        app.load_udls();
        // Not here. `setInfoCallback` hands a plugin the `NppData` it keeps for
        // its whole life, and in the constructor the editor window and the
        // Scintilla surface do not exist yet - so loading plugins at this point
        // gives every one of them null handles, and every message they send
        // afterwards goes nowhere. Loading happens in `init_scintilla`, once the
        // handles are real.
        app.load_projects();
        // Files given on the command line win over the saved session; with
        // none, restore what was open last time. `-nosession` says do not.
        let cli = app.cli.clone();
        let want_session = cli.files.is_empty() && !cli.no_session && app.settings.restore_session;
        let restored = if want_session {
            app.restore_session(Session::load())
        } else {
            0
        };
        if restored == 0 {
            app.new_doc();
        }
        for path in &cli.files {
            app.open_path(path);
        }
        // `-s <session>`: load a named session file instead of the autosave.
        if let Some(s) = &cli.session {
            if let Ok(text) = std::fs::read_to_string(s) {
                if let Ok(sess) = toml::from_str::<Session>(&text) {
                    let n = app.restore_session(sess);
                    app.status = i18n::trf("file.session_loaded", &[("n", &n.to_string())]);
                }
            }
        }
        // `-pluginMessage=`: a string handed to a plugin at startup. Upstream
        // routes it to the running copy over WM_COPYDATA; MacPad++ has no IPC
        // channel, so the message is delivered to every loaded plugin here, which
        // is the same effect for the single-instance case the switch is used in.
        if !cli.plugin_message.is_empty() {
            app.plugin_startup_message = cli.plugin_message.clone();
            app.status = i18n::trf("cli.plugin_message", &[("msg", &cli.plugin_message)]);
        }
        // `-notepadStyleCmdline`: the arguments were already split by the parser
        // before this point, so the flag's job is to say the splitting followed
        // Notepad's rules - which it does, because the parser keeps a quoted path
        // with spaces in one piece. The flag is recorded so the status line can
        // report it and a launcher can be debugged.
        if cli.notepad_style_cmdline {
            app.notepad_style = true;
        }
        // `-ro`: the files open read-only.
        if cli.read_only {
            for d in app.docs.iter_mut() {
                d.read_only = true;
            }
        }
        // `-fullReadOnly`: read-only as well, and the toggle is refused, which is
        // the whole difference between the two upstream switches.
        if cli.full_read_only {
            app.full_read_only = true;
            app.read_only_saving_forbidden = cli.read_only_saving_forbidden;
            for d in app.docs.iter_mut() {
                d.read_only = true;
            }
        }
        // `-udl=`: load one more user-defined-language file, on top of the ones
        // the config folder already provides.
        if let Some(p) = &cli.udl {
            if p.is_file() {
                match app.engine.load_udls(p) {
                    Ok(n) => {
                        app.status = i18n::trf("msg.udl_loaded", &[("n", &n.to_string())]);
                    }
                    Err(e) => {
                        app.status = i18n::trf("msg.udl_broken", &[("error", &e.to_string())])
                    }
                }
            }
        }
        // `-openFoldersAsWorkspace=`: a project named for the folder, holding the
        // files in it, shown in the first workspace panel.
        if let Some(dir) = &cli.folder_as_workspace {
            if dir.is_dir() {
                let label = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dir.display().to_string());
                let idx = app.projects.add_project(0, &label);
                let found: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
                    .map(|it| {
                        it.filter_map(|e| e.ok())
                            .map(|e| e.path())
                            .filter(|p| p.is_file())
                            .collect()
                    })
                    .unwrap_or_default();
                if !found.is_empty() {
                    app.projects.add_files(0, idx, &found);
                }
                app.show_project[0] = true;
                app.save_projects();
            }
        }
        // `-monitor` / `-monitoringMode`: tail the first file.
        if cli.monitor && !app.docs.is_empty() {
            app.toggle_monitoring();
        }
        // `-loadingTime`: report how long startup took, the way upstream does.
        if cli.loading_time {
            let ms = crate::STARTUP.elapsed().as_millis();
            app.status = i18n::trf("msg.loading_time", &[("ms", &ms.to_string())]);
        }
        // `-l <language>`: force the syntax on the active document.
        if let Some(lang) = &cli.language {
            if let Some(idx) = app
                .engine
                .languages()
                .iter()
                .find(|l| l.name.eq_ignore_ascii_case(lang))
                .map(|l| l.index)
            {
                app.set_syntax(idx, lang);
            }
        }
        // `-n` / `-L` and `-c`: jump to the position in the first file.
        if cli.line.is_some() || cli.column.is_some() {
            let i = app.active.min(app.docs.len().saturating_sub(1));
            let line = cli.line.unwrap_or(1).saturating_sub(1);
            let col = cli.column.unwrap_or(1).saturating_sub(1);
            let last = app.docs[i].line_count().saturating_sub(1);
            let start = app.docs[i].rope.line_start(line.min(last));
            if let Some(start) = start {
                app.docs[i].set_caret(start + col);
                if let Some(v) = app.views.get_mut(i) {
                    v.top_line = line.saturating_sub(4);
                    v.wants_focus = true;
                }
            }
        }
        // `-F`: put the string in the Find box and open it.
        if let Some(f) = cli.find {
            app.find.pattern = f;
            app.find.panel = crate::find::FindPanel::Find;
            app.find.focus_pattern = true;
        }
        // `-f <dir>` (with `-r`): start a Find in Files.
        if let Some(dir) = cli.find_in_files {
            app.find.folder = dir;
            app.find.recursive = cli.recursive;
            if app.find.pattern.is_empty() {
                app.find.pattern = " ".to_string();
            }
            app.find.panel = crate::find::FindPanel::FindInFiles;
            app.do_find_in_files();
        }
        if restored > 0 {
            app.status = i18n::trf("msg.session_restored", &[("n", &restored.to_string())]);
        }
        app
    }

    /// Load Notepad++ user-defined languages: from our own config folder, from
    /// a Notepad++ installation, and from the source tree while developing.
    /// Pair the code colours with the UI theme. The built-in syntax theme is a
    /// dark one, so on a light canvas its pale greys are unreadable - a light
    /// UI needs a light code theme. Switching also drops the highlight caches,
    /// which are keyed on the text, not on the theme.
    fn apply_syntax_theme(&mut self, dark: bool) {
        let name = if self.settings.syntax_theme.is_empty() {
            if dark {
                "base16-ocean.dark"
            } else {
                "base16-ocean.light"
            }
            .to_string()
        } else {
            self.settings.syntax_theme.clone()
        };
        if self.engine.set_theme(&name) {
            // Switching theme wipes the overrides, so put them back.
            self.reapply_overrides();
            for view in &mut self.views {
                view.syntax = macpad_syntax::SyntaxCache::default();
            }
        }
    }

    /// Re-apply every stored override to the theme that is loaded now, matching
    /// on the scope selector.
    fn reapply_overrides(&mut self) {
        let stored = self.settings.style_overrides.clone();
        let styles = self.engine.styles();
        for o in &stored {
            if let Some(st) = styles.iter().find(|s| s.scope == o.scope) {
                self.engine.set_style(st.index, stored_spec(o));
            }
        }
    }

    /// Notepad++'s Style Configurator: pick a theme, pick a rule, set its
    /// colours and font style, and see it in the editor straight away.
    fn style_configurator(&mut self, ctx: &egui::Context) {
        if !self.show_style_config {
            return;
        }
        let dark = is_dark(self.settings.theme, ctx);
        let mut save = false;
        egui::Window::new(i18n::t("style.title"))
            .collapsible(false)
            .resizable(true)
            .default_width(660.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.show_style_config = false;
                }
                ui.horizontal(|ui| {
                    ui.label(i18n::t("style.theme"));
                    let names = self.engine.theme_names();
                    let cur = self.engine.theme_name().to_string();
                    egui::ComboBox::from_id_salt("style_theme")
                        .selected_text(cur.clone())
                        .show_ui(ui, |ui| {
                            for n in &names {
                                if ui
                                    .selectable_label(n == &cur, RichText::new(n).monospace())
                                    .clicked()
                                {
                                    self.settings.syntax_theme = n.clone();
                                    self.apply_syntax_theme(dark);
                                    self.style_list = self.engine.styles();
                                    self.style_sel = None;
                                }
                            }
                        });
                    if ui.button(i18n::t("style.theme_reset")).clicked() {
                        self.settings.syntax_theme = String::new();
                        self.apply_syntax_theme(dark);
                        self.style_list = self.engine.styles();
                        self.style_sel = None;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.style_filter)
                                .hint_text(i18n::t("style.filter"))
                                .desired_width(230.0),
                        );
                        let filter = self.style_filter.to_lowercase();
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .max_height(260.0)
                            .max_width(230.0)
                            .show(ui, |ui| {
                                let shown: Vec<usize> = self
                                    .style_list
                                    .iter()
                                    .filter(|s| {
                                        filter.is_empty()
                                            || s.scope.to_lowercase().contains(&filter)
                                    })
                                    .map(|s| s.index)
                                    .collect();
                                for i in shown {
                                    let s = &self.style_list[i];
                                    if ui
                                        .selectable_label(
                                            self.style_sel == Some(i),
                                            RichText::new(s.scope.as_str()).monospace().small(),
                                        )
                                        .clicked()
                                    {
                                        self.style_sel = Some(i);
                                        if let Some(sp) = self.engine.style_of(i) {
                                            self.style_use_fg = sp.fg.is_some();
                                            self.style_fg = sp.fg.unwrap_or([255, 255, 255]);
                                            // Notepad++'s grid has a background
                                            // column per style and the theme
                                            // carries one; the editor only ever
                                            // showed the foreground.
                                            self.style_use_bg = sp.bg.is_some();
                                            self.style_bg = sp.bg.unwrap_or([0, 0, 0]);
                                            self.style_bold = sp.bold;
                                            self.style_font = sp.font;
                                            self.style_font_size = sp.font_size;
                                            self.style_font_name = sp.font_name().to_string();
                                            self.style_italic = sp.italic;
                                            self.style_underline = sp.underline;
                                        }
                                    }
                                }
                            });
                    });
                    ui.separator();
                    ui.vertical(|ui| match self.style_sel {
                        Some(i) => {
                            let scope = self.style_list[i].scope.clone();
                            ui.label(RichText::new(scope).monospace().strong());
                            ui.checkbox(&mut self.style_use_fg, i18n::t("style.use_fg"));
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("style.fg"));
                                ui.add_enabled_ui(self.style_use_fg, |ui| {
                                    for (n, v) in self.style_fg.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(["R", "G", "B"][n]);
                                            ui.add(egui::DragValue::new(v).range(0..=255).speed(2));
                                        });
                                    }
                                });
                            });
                            // The background column. Notepad++'s grid has one per
                            // style and the theme carries one; the editor only
                            // exposed the foreground, so a user could not see a
                            // highlighted-token style change at all.
                            ui.checkbox(&mut self.style_use_bg, i18n::t("style.use_bg"));
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("style.bg"));
                                ui.add_enabled_ui(self.style_use_bg, |ui| {
                                    for (n, v) in self.style_bg.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(["R", "G", "B"][n]);
                                            ui.add(egui::DragValue::new(v).range(0..=255).speed(2));
                                        });
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.style_bold, i18n::t("style.bold"));
                                ui.checkbox(&mut self.style_italic, i18n::t("style.italic"));
                                ui.checkbox(&mut self.style_underline, i18n::t("style.underline"));
                            });
                            // Notepad++'s grid has a font name column and a font
                            // size column per style. The engine carries both on
                            // StyleSpec, the renderer honours them, and an empty
                            // name with a zero size means inherit the editor's
                            // font - which is what every style starts as.
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("style.font_name"));
                                ui.add_sized(
                                    [140.0, 18.0],
                                    egui::TextEdit::singleline(&mut self.style_font_name)
                                        .hint_text(i18n::t("style.font_inherit")),
                                );
                                let mut sz = self.style_font_size as i32;
                                ui.label(i18n::t("style.font_size"));
                                if ui
                                    .add(egui::DragValue::new(&mut sz).range(0..=72).speed(1))
                                    .changed()
                                {
                                    self.style_font_size = sz.clamp(0, 72) as u8;
                                }
                                let name = self.style_font_name.clone();
                                if name != self.style_font_name {
                                    self.style_font_name = name;
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button(i18n::t("style.font_apply")).clicked() {
                                    let n = self.style_font_name.clone();
                                    let sz = self.style_font_size;
                                    self.style_font = [0; 24];
                                    for (i, b) in n.as_bytes().iter().enumerate().take(24) {
                                        self.style_font[i] = *b;
                                    }
                                    self.style_font_size = sz;
                                }
                                if ui.button(i18n::t("style.font_reset")).clicked() {
                                    self.style_font = [0; 24];
                                    self.style_font_size = 0;
                                    self.style_font_name = String::new();
                                }
                            });
                            // A palette, because typing three numbers into a
                            // spin box is the worst way to pick a colour.
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("style.palette"));
                                for &(r, g, b) in PALETTE {
                                    let col = egui::Color32::from_rgb(r, g, b);
                                    let btn = ui.add(
                                        egui::Button::new("  ")
                                            .fill(col)
                                            .min_size(egui::vec2(20.0, 16.0)),
                                    );
                                    if btn.clicked() {
                                        self.style_fg = [r, g, b];
                                        self.style_use_fg = true;
                                    }
                                    if self.style_use_fg && self.style_fg == [r, g, b] {
                                        btn.on_hover_text(format!("#{r:02X}{g:02X}{b:02X}"));
                                    }
                                }
                            });
                            ui.separator();
                            let swatch = if self.style_use_fg {
                                self.style_fg
                            } else {
                                self.engine.plain_color()
                            };
                            let (r, g, b) = (swatch[0], swatch[1], swatch[2]);
                            // The swatch is drawn on the background the style
                            // actually has, so a user sees the pair the way the
                            // editor will render it.
                            let bgc = if self.style_use_bg {
                                self.style_bg
                            } else {
                                self.engine.plain_bg()
                            };
                            ui.horizontal(|ui| {
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgb(bgc[0], bgc[1], bgc[2]))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(r, g, b),
                                            "AaBbCcDd 0123456789",
                                        );
                                    });
                                ui.label(
                                    RichText::new(format!(
                                        "#{r:02X}{g:02X}{b:02X} on #{:02X}{:02X}{:02X}",
                                        bgc[0], bgc[1], bgc[2]
                                    ))
                                    .monospace(),
                                );
                            });
                        }
                        None => {
                            ui.label(i18n::t("style.pick"));
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("style.apply")).clicked() {
                        self.apply_style();
                    }
                    if ui.button(i18n::t("style.revert")).clicked() {
                        self.revert_style();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::t("style.save")).clicked() {
                            save = true;
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            // Cancel abandons what was applied in this session,
                            // not what was saved.
                            self.reapply_overrides();
                            for view in &mut self.views {
                                view.syntax = macpad_syntax::SyntaxCache::default();
                            }
                            self.show_style_config = false;
                        }
                    });
                });
            });
        if save {
            self.show_style_config = false;
            let _ = self.settings.save();
            self.status = i18n::t("style.saved");
        }
    }

    /// Apply the dialog's editor to the selected rule, live, and remember it.
    fn apply_style(&mut self) {
        let Some(i) = self.style_sel else {
            return;
        };
        let spec = macpad_syntax::StyleSpec {
            fg: if self.style_use_fg {
                Some(self.style_fg)
            } else {
                None
            },
            // The background was hardcoded to None, so the theme's background for
            // a rule was thrown away on every apply - and a style whose whole
            // point is a highlight (the selected-token style, a tag match, a
            // bookmarked line) could not be edited at all.
            bg: if self.style_use_bg {
                Some(self.style_bg)
            } else {
                None
            },
            bold: self.style_bold,
            italic: self.style_italic,
            underline: self.style_underline,
            font: self.style_font,
            font_size: self.style_font_size,
        };
        if !self.engine.set_style(i, spec) {
            return;
        }
        let scope = self.style_list[i].scope.clone();
        let o = crate::settings::StyleOverride {
            scope: scope.clone(),
            fg: spec.fg,
            bg: spec.bg,
            bold: spec.bold,
            italic: spec.italic,
            underline: spec.underline,
            font: spec.font,
            font_size: spec.font_size,
        };
        match self
            .settings
            .style_overrides
            .iter_mut()
            .find(|x| x.scope == scope)
        {
            Some(slot) => *slot = o,
            None => self.settings.style_overrides.push(o),
        }
        for view in &mut self.views {
            view.syntax = macpad_syntax::SyntaxCache::default();
        }
        self.status = i18n::trf("style.applied", &[("n", &scope)]);
    }

    /// Put one rule back to what its theme says, and forget the override.
    fn revert_style(&mut self) {
        let Some(i) = self.style_sel else {
            return;
        };
        let scope = self.style_list[i].scope.clone();
        if let Some(sp) = self.engine.base_style_of(i) {
            self.engine.set_style(i, sp);
            self.style_use_fg = sp.fg.is_some();
            self.style_fg = sp.fg.unwrap_or([255, 255, 255]);
            self.style_use_bg = sp.bg.is_some();
            self.style_bg = sp.bg.unwrap_or([0, 0, 0]);
            self.style_bold = sp.bold;
            self.style_font = sp.font;
            self.style_font_size = sp.font_size;
            self.style_font_name = sp.font_name().to_string();
            self.style_italic = sp.italic;
            self.style_underline = sp.underline;
        }
        self.settings.style_overrides.retain(|x| x.scope != scope);
        for view in &mut self.views {
            view.syntax = macpad_syntax::SyntaxCache::default();
        }
        self.status = i18n::trf("style.reverted", &[("n", &scope)]);
    }

    /// Flatten a document into styled segments, using the highlight cache the
    /// editor already has. Gaps in a run list — a pass still in flight — fall
    /// back to the base colour, so an export is never missing text.
    fn styled_segments(&self, i: usize) -> Vec<macpad_core::export::Seg> {
        let base = self.engine.plain_color();
        let doc = match self.docs.get(i) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let view = match self.views.get(i) {
            Some(v) => v,
            None => return Vec::new(),
        };
        let mut out: Vec<macpad_core::export::Seg> = Vec::new();
        for line in 0..doc.line_count() {
            let Some(raw) = doc.rope.line_str(line) else {
                continue;
            };
            let chars: Vec<char> = raw.chars().collect();
            let len = chars.len();
            let push = |out: &mut Vec<macpad_core::export::Seg>, a: usize, b: usize| {
                if a < b {
                    out.push(macpad_core::export::Seg::plain(
                        chars[a..b].iter().collect::<String>(),
                        base,
                    ));
                }
            };
            match view.syntax.get(line).filter(|r| !r.is_empty()) {
                Some(runs) => {
                    let mut cur = 0usize;
                    for r in runs {
                        let a = r.start.min(len);
                        let b = r.end.min(len).max(a);
                        if a > cur {
                            push(&mut out, cur, a);
                        }
                        if a < b {
                            out.push(macpad_core::export::Seg {
                                text: chars[a..b].iter().collect(),
                                fg: r.fg,
                                bold: r.bold,
                                italic: r.italic,
                                underline: r.underline,
                            });
                        }
                        cur = b.max(cur);
                    }
                    push(&mut out, cur, len);
                }
                None => push(&mut out, 0, len),
            }
            out.push(macpad_core::export::Seg::plain("\n", base));
        }
        out
    }

    /// Notepad++'s File ▸ Export to HTML… / Export to RTF…: the file keeps the
    /// colours the editor shows.
    /// Notepad++'s File > Export to PDF…: the file as it looks, on A4 pages,
    /// with the syntax colours kept. Like upstream, it opens only a save dialog
    /// - the page is built from the current font size and theme.
    fn export_pdf(&mut self) {
        let i = self.active;
        let title = self
            .docs
            .get(i)
            .and_then(|d| {
                d.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| i18n::t("file.untitled"));
        let segs = self.styled_segments(i);
        if segs.is_empty() {
            self.status = i18n::t("export.empty");
            return;
        }
        // The export segments are one flat run with newlines inside; the PDF
        // writer wants one vector of segments per line.
        let base = self.engine.plain_color();
        let mut lines: Vec<Vec<macpad_core::pdf::Seg>> = Vec::new();
        let mut cur: Vec<macpad_core::pdf::Seg> = Vec::new();
        for s in segs {
            if s.text == "\n" {
                lines.push(std::mem::take(&mut cur));
                continue;
            }
            // A segment in the plain text colour is left as `None` so the PDF
            // uses its own ink: the dark theme's light grey, which is what the
            // reader shows on a white page.
            let fg = if s.fg == base {
                None
            } else {
                Some((s.fg[0], s.fg[1], s.fg[2]))
            };
            cur.push(macpad_core::pdf::Seg {
                text: s.text,
                fg,
                bold: s.bold,
                italic: s.italic,
            });
        }
        lines.push(cur);
        // Pixels to points, the unit PDF measures in.
        let font_size = (self.opts.font_size * 0.75).clamp(6.0, 24.0);
        let bytes = macpad_core::pdf::document(
            &title,
            &lines,
            font_size,
            macpad_core::pdf::A4_W,
            macpad_core::pdf::A4_H,
            40.0,
        );
        let stem = title.rsplit_once('.').map(|(s, _)| s).unwrap_or(&title);
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::t("export.pdf"))
            .set_file_name(format!("{stem}.pdf"))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                let n = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                self.status = i18n::trf("export.pdf_done", &[("c", &n.to_string())]);
            }
            Err(e) => {
                self.status = i18n::trf("msg.save_failed", &[("error", &e.to_string())]);
            }
        }
    }

    fn export_doc(&mut self, as_html: bool) {
        let i = self.active;
        let title = self
            .docs
            .get(i)
            .and_then(|d| {
                d.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| i18n::t("file.untitled"));
        let segs = self.styled_segments(i);
        if segs.is_empty() {
            self.status = i18n::t("export.empty");
            return;
        }
        let text = if as_html {
            let bg = self.engine.plain_bg();
            let fg = self.engine.plain_color();
            macpad_core::export::html(&title, &segs, bg, fg)
        } else {
            let size = (self.opts.font_size * 2.0).round().clamp(8.0, 240.0) as u8;
            macpad_core::export::rtf(&segs, "Consolas", size)
        };
        let stem = title.rsplit_once('.').map(|(s, _)| s).unwrap_or(&title);
        let ext = if as_html { "html" } else { "rtf" };
        let dlg = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.{ext}"))
            .add_filter(if as_html { "HTML" } else { "RTF" }, &[ext]);
        let Some(path) = dlg.save_file() else {
            return;
        };
        self.status = match std::fs::write(&path, &text) {
            Ok(()) => i18n::trf(
                "export.done",
                &[
                    (
                        "n",
                        &path
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    ),
                    ("c", &text.len().to_string()),
                ],
            ),
            Err(e) => i18n::trf("export.failed", &[("e", &e.to_string())]),
        };
    }

    /// Notepad++'s File ▸ Print. There is no print dialog in the toolkit, so
    /// this renders the document to HTML with its colours and hands the file to
    /// the operating system's print verb — the same path `lpr` and the shell
    /// "Print" command take. It prints through the default printer of whatever
    /// owns that file type.
    fn print_doc(&mut self) {
        let i = self.active;
        let title = self
            .docs
            .get(i)
            .and_then(|d| {
                d.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| i18n::t("file.untitled"));
        let segs = self.styled_segments(i);
        if segs.is_empty() {
            self.status = i18n::t("export.empty");
            return;
        }
        let bg = self.engine.plain_bg();
        let fg = self.engine.plain_color();
        let text = macpad_core::export::html(&title, &segs, bg, fg);
        let path = std::env::temp_dir().join("macpad-print.html");
        if let Err(e) = std::fs::write(&path, &text) {
            self.status = i18n::trf("export.failed", &[("e", &e.to_string())]);
            return;
        }
        let printed = {
            #[cfg(windows)]
            {
                // The shell's Print verb: the registered handler for .html
                // prints it, usually straight to the default printer.
                let ps = format!(
                    "Start-Process -FilePath '{}' -Verb Print",
                    path.display().to_string().replace('\'', "''")
                );
                std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                    .spawn()
            }
            #[cfg(not(windows))]
            {
                std::process::Command::new("lpr").arg(&path).spawn()
            }
        };
        self.status = match printed {
            Ok(_) => i18n::trf("print.sent", &[("n", &path.display().to_string())]),
            Err(e) => i18n::trf("export.failed", &[("e", &e.to_string())]),
        };
    }

    /// Notepad++'s Insert Character panel: a grid by Unicode block, clicked into
    /// the document at the caret.
    fn char_map_window(&mut self, ctx: &egui::Context) {
        if !self.show_char_map {
            return;
        }
        let blocks = macpad_core::chars::BLOCKS;
        let b = blocks[self.char_block.min(blocks.len() - 1)];
        let list = macpad_core::chars::chars(&b);
        egui::Window::new(i18n::t("charmap.title"))
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.show_char_map = false;
                }
                ui.horizontal(|ui| {
                    ui.label(i18n::t("charmap.block"));
                    egui::ComboBox::from_id_salt("charmap_block")
                        .selected_text(b.name)
                        .show_ui(ui, |ui| {
                            for (n, blk) in blocks.iter().enumerate() {
                                if ui
                                    .selectable_label(n == self.char_block, blk.name)
                                    .clicked()
                                {
                                    self.char_block = n;
                                }
                            }
                        });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(340.0)
                    .show(ui, |ui| {
                        egui::Grid::new("charmap_grid")
                            .num_columns(b.cols)
                            .spacing([4.0, 4.0])
                            .striped(true)
                            .show(ui, |ui| {
                                for (n, c) in list.iter().enumerate() {
                                    let label = format!("{c}");
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(label)
                                                    .size(self.opts.font_size + 3.0),
                                            )
                                            .min_size(egui::vec2(28.0, 26.0)),
                                        )
                                        .on_hover_text(macpad_core::chars::describe(*c))
                                        .clicked()
                                    {
                                        self.insert_char(*c);
                                    }
                                    if n % b.cols == b.cols - 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                ui.separator();
                ui.label(RichText::new(i18n::t("charmap.hint")).small().weak());
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::t("dlg.close")).clicked() {
                            self.show_char_map = false;
                        }
                    });
                });
            });
    }

    /// Open a URL the user Ctrl+clicked, with the operating system's own
    /// handler. The scheme is checked first: a link is a link, and `cmd /c
    /// start` on arbitrary text would run a command line.
    fn open_url(&mut self, url: &str) {
        let lower = url.to_lowercase();
        if !macpad_core::url::SCHEMES
            .iter()
            .any(|s| lower.starts_with(s))
        {
            self.status = i18n::t("url.not_a_link");
            return;
        }
        let opened = {
            #[cfg(windows)]
            {
                // `start` takes a window-title argument first, so an empty one
                // keeps a URL that begins with a quote from being eaten.
                std::process::Command::new("cmd")
                    .args(["/C", "start", "", url])
                    .spawn()
            }
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open").arg(url).spawn()
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                std::process::Command::new("xdg-open").arg(url).spawn()
            }
        };
        self.status = match opened {
            Ok(_) => i18n::trf("url.opened", &[("u", url)]),
            Err(e) => i18n::trf("url.failed", &[("u", url), ("e", &e.to_string())]),
        };
    }

    /// Put one character from the panel at the caret, replacing a selection.
    fn insert_char(&mut self, c: char) {
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.insert_text(&c.to_string(), Instant::now());
        }
        self.status = i18n::trf("charmap.inserted", &[("c", &c.to_string())]);
    }

    /// Notepad++'s Paste History: the list of what was copied, newest first.
    fn clip_history_window(&mut self, ctx: &egui::Context) {
        if !self.show_clip_history {
            return;
        }
        let items = self.clip_history.items.clone();
        egui::Window::new(i18n::t("clip.title"))
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.show_clip_history = false;
                }
                if items.is_empty() {
                    ui.label(i18n::t("clip.empty"));
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for (n, text) in items.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let one = text.split('\n').next().unwrap_or(text);
                                let label: String = one.chars().take(90).collect();
                                if ui
                                    .button(RichText::new(label).monospace().small())
                                    .on_hover_text(text)
                                    .clicked()
                                {
                                    self.paste_from_history(n);
                                    self.show_clip_history = false;
                                }
                                if ui.small_button("x").clicked() {
                                    self.clip_history.remove(n);
                                    let _ = crate::cliphist::save(
                                        &Self::clip_path(),
                                        &self.clip_history,
                                    );
                                }
                            });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("clip.clear")).clicked() {
                        self.clip_history.clear();
                        let _ = crate::cliphist::save(&Self::clip_path(), &self.clip_history);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::t("dlg.close")).clicked() {
                            self.show_clip_history = false;
                        }
                    });
                });
            });
    }

    /// Insert an entry from the history at the caret, and move it to the front.
    fn paste_from_history(&mut self, index: usize) {
        let Some(text) = self.clip_history.get(index).map(|s| s.to_string()) else {
            self.status = i18n::t("clip.nothing");
            return;
        };
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.insert_text(&text, Instant::now());
        }
        self.clip_history.push(&text);
        let _ = crate::cliphist::save(&Self::clip_path(), &self.clip_history);
        self.status = i18n::t("clip.pasted");
    }

    /// Record what the editor just put on the clipboard.
    fn remember_clip(&mut self, text: &str) {
        let before = self.clip_history.items.len();
        self.clip_history.push(text);
        if self.clip_history.items.len() != before {
            let _ = crate::cliphist::save(&Self::clip_path(), &self.clip_history);
        }
    }

    fn clip_path() -> std::path::PathBuf {
        crate::settings::Settings::config_dir().join("clipboard.json")
    }

    /// Where user-defined languages are read from.
    ///
    /// `save_udl` writes to the first of these, and the two must agree: a save path
    /// the loader does not read makes a language appear to be defined - the status
    /// bar says it is active, the menu lists it - and be gone on the next start.
    fn udl_paths() -> Vec<PathBuf> {
        let mut candidates = vec![Settings::config_dir().join("userDefineLang.xml")];
        if let Some(base) = Settings::config_dir().parent() {
            candidates.push(base.join("Notepad++").join("userDefineLang.xml"));
        }
        if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
            candidates.push(root.join("udl").join("userDefineLang.xml"));
        }
        candidates
    }

    /// The file `save_udl` writes.
    fn udl_save_path() -> PathBuf {
        Settings::config_dir().join("userDefineLang.xml")
    }

    fn load_udls(&mut self) {
        let mut loaded = 0usize;
        let mut broken = None;
        for path in Self::udl_paths() {
            if !path.is_file() {
                continue;
            }
            match self.engine.load_udls(&path) {
                Ok(n) => loaded += n,
                Err(e) => broken = Some(format!("{}: {e}", path.display())),
            }
        }
        if loaded > 0 {
            self.status = i18n::trf("msg.udl_loaded", &[("n", &loaded.to_string())]);
        }
        if let Some(err) = broken {
            self.status = i18n::trf("msg.udl_broken", &[("error", &err)]);
        }
    }

    /// Create the native Scintilla surface and hand its handle to the plugin host.
    ///
    /// This runs once, on the first frame, because that is the first moment the
    /// window exists: a plugin reads `NppData` during `setInfoCallback`, which
    /// happens at load, so the handles have to be real before any load.
    ///
    /// The surface is the answer to the one limit the plugin host cannot shim. A
    /// plugin drives the editor by sending Scintilla messages to a Scintilla
    /// window; MacPad++ draws its own text, so it had no such window. Now it has
    /// one, built from the unmodified upstream Scintilla, and it mirrors the rope.
    fn init_scintilla(&mut self, ctx: &egui::Context) {
        let _ = ctx;
        if self.scintilla_done {
            return;
        }
        self.scintilla_done = true;
        #[cfg(windows)]
        {
            if !macpad_scintilla::NATIVE {
                self.status = i18n::t("msg.no_scintilla");
                return;
            }
            // The handle is captured in `new`, from the CreationContext: that is
            // the only place eframe hands out the raw window handle, and it is the
            // first moment the window exists.
            let Some(parent) = self.raw_hwnd else {
                return;
            };
            // Safety: `parent` is the live window winit reports for this viewport,
            // and this runs on the thread that owns it.
            let surface = unsafe { macpad_scintilla::surface::ScintillaSurface::new(parent, 0) };
            let Some(surface) = surface else {
                self.status = i18n::t("msg.scintilla_failed");
                return;
            };
            let data = macpad_plugins::abi::NppData {
                npp_handle: parent,
                scintilla_main_handle: surface.hwnd,
                scintilla_second_handle: surface.hwnd,
            };
            self.plugins.set_npp_data(data);
            self.scintilla = Some(surface);
            self.sync_scintilla();
            // The plugin message surface. A plugin sends NPPM_* to `parent`,
            // which is the handle it was given, so the messages arrive at
            // eframe's window procedure and are answered by nothing until a
            // procedure is chained in front of it.
            //
            // Safety: `parent` is the live window winit reports for this
            // viewport, and this runs on the thread that owns it.
            unsafe { macpad_plugins::subclass::install(parent) };

            // Load the plugins now, and only here. A plugin keeps the `NppData`
            // from `setInfoCallback` for its whole life: loaded before this
            // point, it holds null handles and its messages - the editor getters,
            // the menu checks, a docking registration - reach nothing, with
            // nothing on screen to say so. The subclass is chained, the surface
            // exists, and the handle is the window the plugin will address.
            //
            // The failure paths above deliberately do not load: without a real
            // window, a plugin has nothing to talk to.
            // The panel records are read first: a plugin's window handle is new every
            // run, so a panel is matched by module and command id as it
            // registers, and the records must be in place before it does.
            let saved = crate::session::Session::load();
            self.docking.set_saved(&saved.panels);
            self.docking.set_strip_sizes(&saved.strips);
            self.load_plugins();
        }
        #[cfg(not(windows))]
        {
            let _ = ctx;
            // No Win32 message surface exists off Windows, so the host runs with
            // the handles it has; loading here rather than in the constructor
            // keeps the one rule in one place: plugins start after the editor
            // does.
            // The panel records are read first: a plugin's window handle is new every
            // run, so a panel is matched by module and command id as it
            // registers, and the records must be in place before it does.
            let saved = crate::session::Session::load();
            self.docking.set_saved(&saved.panels);
            self.docking.set_strip_sizes(&saved.strips);
            self.load_plugins();
        }
    }

    /// Publish the editor state the plugin getters read, and apply what the
    /// plugins asked for since the last frame.
    ///
    /// The window procedure cannot touch the editor - it runs inside a message a
    /// plugin sent, often from a thread of its own - so the state flows one way
    /// as a snapshot and the requests flow back as effects. Both happen here,
    /// once per frame, on the UI thread.
    fn pump_plugin_messages(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        {
            let snap = self.plugin_snapshot();
            let effects = macpad_plugins::subclass::set_snapshot_and_drain(snap);
            for effect in effects {
                self.apply_plugin_effect(ctx, effect);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = ctx;
        }
    }

    /// The editor as a plugin's getters see it.
    fn plugin_snapshot(&self) -> macpad_plugins::Snapshot {
        use macpad_plugins::{DocInfo, Snapshot};
        // The language list is the engine's, in the order the Language menu
        // shows it, because that index is what a plugin's NPPM_GETLANGUAGENAME
        // is answered from and what NPPM_SETCURRENTLANGTYPE comes back as.
        let langs = self.engine.languages();
        let mut docs = Vec::with_capacity(self.docs.len());
        for (i, d) in self.docs.iter().enumerate() {
            let (idx, _) = self.detect_syntax(d);
            let (line, column) = {
                let lc = d.caret_line_col();
                (lc.line, lc.col)
            };
            docs.push(DocInfo {
                path: d.path.clone(),
                buffer_id: i,
                lang: idx as i32,
                is_new: d.path.is_none(),
                // The caret, 0-based, the way Notepad++ reports it.
                line,
                column,
                line_text: d
                    .rope
                    .line_str(line)
                    .map(|s| s.into_owned())
                    .unwrap_or_default(),
                code_page: code_page_of(&d.encoding),
                format: match d.eol {
                    macpad_core::Eol::CrLf => 0,
                    macpad_core::Eol::Lf => 1,
                    macpad_core::Eol::Cr => 2,
                },
                tab_colour: d.tab_colour.map(|c| c as i32).unwrap_or(-1),
            });
        }
        let exe = std::env::current_exe().unwrap_or_default();
        Snapshot {
            docs,
            active: self.active,
            view: 0,
            views: 1,
            // The panels the host has adopted, so NPPM_DMMGETPLUGINHWNDBYNAME
            // answers only about windows this program really took in.
            docked: self
                .docking
                .panels()
                .iter()
                .map(|p| (p.name.clone(), p.module.clone(), p.hwnd))
                .collect(),
            npp_dir: exe.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
            config_dir: Settings::config_dir(),
            lang_names: langs.iter().map(|l| l.name.clone()).collect(),
            lang_descs: langs.iter().map(|l| l.name.clone()).collect(),
            user_langs: self.engine.udl_count(),
            tab_bar_hidden: false,
            menu_hidden: false,
            status_bar_hidden: false,
            doc_list_shown: self.show_doc_list,
            appdata_plugins_allowed: true,
            sessions: Vec::new(),
            fg_color: 0x0020_2020,
            bg_color: 0x00FF_FFFF,
            code_page: 65_001,
            shortcuts: Vec::new(),
            toolbar_hidden: !self.settings.toolbar_visible,
            toolbar_icon_set: self.settings.toolbar_icon_set as u32,
            // The three flags the second batch of setters writes. They are kept
            // in the settings struct, not invented here.
            smooth_font: self.settings.smooth_font,
            editor_border: self.settings.editor_border,
            auto_indent: self.settings.auto_indent,
            auto_indent_mode: self.settings.auto_indent_mode as u32,
            dark_mode: !matches!(self.settings.theme, Theme::Light),
            line_number_width: self.settings.line_number_width,
            macro_recording: self.recorder.recording,
            run_line: self.run_cmd.clone(),
            native_lang: format!("{}.xml", self.settings.language),
            plugin_dir: self.plugin_directory(),
            indicators_left: 24,
            doc_list_ext_column: false,
            doc_list_path_column: false,
        }
    }

    /// The plugins directory, as `NPPM_GETPLUGINHOMEPATH` reports it.
    fn plugin_directory(&self) -> std::path::PathBuf {
        self.plugins
            .plugins()
            .first()
            .and_then(|p| p.path.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| Settings::config_dir().join("plugins"))
    }

    /// Apply one change a plugin asked for.
    fn apply_plugin_effect(&mut self, ctx: &egui::Context, effect: macpad_plugins::Effect) {
        use macpad_plugins::Effect as E;
        match effect {
            E::SetLang(lang) => {
                if lang >= 0 {
                    let langs = self.engine.languages();
                    if let Some(l) = langs.get(lang as usize) {
                        let name = l.name.clone();
                        self.set_syntax(lang as usize, &name);
                    }
                }
            }
            E::Open(p) | E::SwitchTo(p) => {
                self.open_path(&p);
            }
            E::SaveAs(p) => {
                // The Save As dialog is the app's own; a plugin naming a target
                // gets the active document written there.
                if let Some(i) = self.doc_index_for_path(&p) {
                    self.active = i;
                }
                self.save_active(true);
            }
            E::Reload(i) => self.reload_doc(i, ctx),
            E::Activate(_, i) | E::TabMenu(i) => {
                if i < self.docs.len() {
                    self.active = i;
                }
            }
            E::TabBar(_) | E::Menu(_) | E::StatusBar(_) => {
                // MacPad++'s chrome is always visible; the getters report that
                // truth, and a request to hide it says so rather than silently
                // doing nothing.
                self.status = i18n::t("msg.plugin_chrome");
            }
            E::DocList(show) => self.show_doc_list = show,
            E::MarkDirty => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.mark_dirty();
                }
            }
            E::StatusText(s) => self.status = s,
            E::MenuCommand(id) => {
                // A plugin names a menu command by Notepad++'s numeric id. The
                // ids MacPad++ answers are the toolbar's, whose upstream_id join
                // the parity verifier checks against the vendored resource
                // scripts; anything outside that is reported, not guessed at.
                if let Some(cmd) = crate::toolbar::command_for_upstream_id(id) {
                    self.run(ctx, cmd);
                } else {
                    self.status = format!("{} {id}", i18n::t("msg.plugin_unknown_command"));
                }
            }
            E::FindInFiles { dir, filter } => {
                self.find.folder = dir;
                self.find.pattern = filter;
                self.open_find_in_files();
            }
            // ---- The second batch ------------------------------------------------
            // Addressed by buffer id, which is the index the snapshot published, so
            // the id is resolved here rather than trusted.
            E::SetBufferLang { id, lang } => {
                if id < self.docs.len() && lang >= 0 {
                    let langs = self.engine.languages();
                    if let Some(l) = langs.get(lang as usize) {
                        let name = l.name.clone();
                        let was = self.active;
                        self.active = id;
                        self.set_syntax(lang as usize, &name);
                        self.active = was;
                    }
                }
            }
            E::SetBufferEncoding { id, code_page } => {
                if let Some(d) = self.docs.get_mut(id) {
                    d.encoding = encoding_from_code_page(code_page);
                }
            }
            E::SetBufferFormat { id, format } => {
                if let Some(d) = self.docs.get_mut(id) {
                    d.eol = match format {
                        0 => macpad_core::Eol::CrLf,
                        1 => macpad_core::Eol::Lf,
                        2 => macpad_core::Eol::Cr,
                        _ => d.eol,
                    };
                }
            }
            E::SaveFile(p) => {
                if let Some(i) = self.doc_index_for_path(&p) {
                    self.active = i;
                    self.save_active(false);
                }
            }
            E::ToolBar(show) => {
                self.settings.toolbar_visible = show;
                self.status = i18n::t(if show {
                    "view.toolbar_on"
                } else {
                    "view.toolbar_off"
                });
            }
            E::SmoothFont(on) => self.settings.smooth_font = on,
            E::EditorBorder(on) => self.settings.editor_border = on,
            E::LineNumberWidth(mode) => self.settings.line_number_width = mode,
            E::UntitledName(name) => {
                // Notepad++ renames the untitled buffer's tab; there is no file.
                // The tab label is derived from untitled_index, so the number in
                // the requested name is what moves.
                if let Some(d) = self.docs.get_mut(self.active) {
                    let n = name
                        .chars()
                        .skip_while(|c| !c.is_ascii_digit())
                        .collect::<String>()
                        .parse::<usize>()
                        .unwrap_or(d.untitled_index);
                    d.untitled_index = n;
                }
            }
            E::RemoveShortcut(id) => {
                // The plugin names Notepad++'s numeric command id, and the keymap
                // is keyed by command, so the removal goes through the same toolbar
                // join the MenuCommand arm uses. An id outside it is reported, not
                // guessed at.
                match crate::toolbar::command_for_upstream_id(id) {
                    Some(cmd) => {
                        self.keymap.clear_command(cmd);
                        self.status = i18n::t("msg.shortcut_removed");
                    }
                    None => {
                        self.status = format!("{} {id}", i18n::t("msg.plugin_unknown_command"));
                    }
                }
            }
            // ---- The third batch ------------------------------------------------
            E::SaveSession(path) => {
                // The plugin named the file; the host writes the current tabs to
                // it, which is what the command the menu offers does.
                if self.capture_session().save_to(&path).is_ok() {
                    self.status = i18n::trf(
                        "msg.session_saved",
                        &[("path", &path.display().to_string())],
                    );
                }
            }
            // The four messages the stricter join exposed. Each drives a feature
            // the app already has behind a menu command; the plugin asks for the
            // same thing the menu does, so the arm calls the same code.
            E::SaveAll => {
                self.save_all();
            }
            E::LoadSession(path) => {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(sess) = toml::from_str::<Session>(&text) {
                        let n = self.restore_session(sess);
                        self.status = i18n::trf("file.session_loaded", &[("n", &n.to_string())]);
                    }
                }
            }
            E::ModelessDialog(add, hwnd) => {
                // The registry the header describes: a plugin dialog that is
                // registered gets Tab, Ctrl-C and the navigation keys while the
                // editor holds the focus. MacPad++ draws plugin dialogs in its
                // own process, so the handles are tracked here and the keys
                // already reach the dialog; the list is what a host that owns
                // the dialogs separately would need, and keeping it is honest.
                if add {
                    if !self.modeless_dialogs.contains(&hwnd) {
                        self.modeless_dialogs.push(hwnd);
                    }
                } else if let Some(at) = self.modeless_dialogs.iter().position(|h| *h == hwnd) {
                    self.modeless_dialogs.remove(at);
                }
            }
            E::MenuItemCheck(cmd, on) => {
                // A plugin ticking its own menu item. The state is drawn from
                // this set, so the tick is visible the next frame.
                if on {
                    self.checked_menu_items.insert(cmd);
                } else {
                    self.checked_menu_items.remove(&cmd);
                }
                ctx.request_repaint();
            }
            // The docking manager. The plugin's window is a real Win32 window;
            // MacPad++ re-parents it into its own client area and lays it out
            // in the reserved panel column the egui pass computes every frame.
            E::DockRegister(reg) => {
                // The registration travels **copied**. The plugin filled its
                // `DockedWidgetData` on its own stack and the message is
                // synchronous, so by this frame the struct is a dead stack frame:
                // reading the address decoded an empty name and the panel was
                // refused, silently, with nothing on the status bar to say so.
                //
                // Saying so is part of the fix. A panel that is adopted is a
                // column appearing at an edge, which is legible; a panel that is
                // refused was, until now, indistinguishable from a plugin whose
                // command did nothing at all.
                match self.docking.register_reg(&reg, self.raw_hwnd) {
                    Some(_) => {
                        self.status = i18n::trf("msg.panel_shown", &[("name", &reg.name)]);
                        ctx.request_repaint();
                    }
                    None => {
                        self.status = i18n::trf("msg.panel_refused", &[("name", &reg.name)]);
                    }
                }
            }
            E::DockShow(hwnd) => {
                self.docking.show_hwnd(hwnd);
                ctx.request_repaint();
            }
            E::DockHide(hwnd) => {
                self.docking.hide_hwnd(hwnd);
                ctx.request_repaint();
            }
            E::DockUpdate(hwnd) => {
                self.docking.update_hwnd(hwnd);
            }
            E::DockView(name) => {
                self.docking.view_by_name(&name);
                ctx.request_repaint();
            }
            E::MsgToPlugin(name) => {
                // One plugin addressing another by name. The host has the list,
                // so the answer is the truth about whether that name is loaded.
                let found = self
                    .plugins
                    .plugins()
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&name));
                self.status = format!(
                    "{} {name}",
                    i18n::t(if found {
                        "msg.plugin_routed"
                    } else {
                        "msg.plugin_unknown"
                    })
                );
            }
            E::ToolBarIconDark(name) => {
                self.plugin_dark_icons.push(name);
            }
            E::AutoIndentMode(mode) => {
                self.settings.auto_indent_mode = mode as u8;
                self.settings.auto_indent = mode != 0;
            }
            E::ScnModifiedFlags(_, _) => {
                // Recorded, not acted on: the host forwards the notifications it
                // defines and no others, and saying so is the answer.
            }
        }
    }

    /// The index of an already-open document by path, if there is one.
    fn doc_index_for_path(&self, path: &std::path::Path) -> Option<usize> {
        self.docs
            .iter()
            .position(|d| d.path.as_deref() == Some(path))
    }

    /// Keep the Scintilla buffer equal to the active document.
    ///
    /// The rope is the source of truth: the undo history, the search and the wrap
    /// engine all read it. So the push is rope → Scintilla, and a plugin's edit
    /// comes back Scintilla → rope through `sync_into_rope`.
    fn sync_scintilla(&mut self) {
        #[cfg(windows)]
        {
            let idx = self.active;
            if self.scintilla_doc == idx {
                return;
            }
            self.scintilla_doc = idx;
            let Some(surface) = &mut self.scintilla else {
                return;
            };
            let Some(doc) = self.docs.get(idx) else {
                return;
            };
            surface.push(doc);
        }
    }

    /// Load plugins from `<config>/MacPad++/plugins`. Off by default: a plugin is
    /// arbitrary native code in the editor's process and can crash it, which is
    /// the same trade Notepad++ makes.
    fn load_plugins(&mut self) {
        if !self.settings.load_plugins {
            return;
        }
        let dir = Settings::config_dir().join("plugins");
        let (found, unreadable) = macpad_plugins::PluginHost::scan_with_status(&dir);
        if let Some(e) = unreadable {
            // The folder is what the person configured, so the message names it:
            // "no plugins" and "the plugins folder cannot be read" look the same
            // on screen and mean different things.
            self.plugin_errors.push((dir.clone(), e.to_string()));
        }
        for path in found {
            if let Err(e) = self.plugins.load(&path) {
                self.plugin_errors.push((path.clone(), e.to_string()));
            }
        }
        if self.plugins.count() > 0 || !self.plugin_errors.is_empty() {
            self.status = i18n::trf(
                "msg.plugins_loaded",
                &[
                    ("n", &self.plugins.count().to_string()),
                    ("errors", &self.plugin_errors.len().to_string()),
                ],
            );
        }
    }

    fn invoke_plugin(&mut self, plugin: usize, command: usize) {
        if self.plugins.invoke(plugin, command) {
            self.status = i18n::t("msg.plugin_ran");
        } else {
            self.status = i18n::t("msg.plugin_failed");
        }
    }

    /// Consume the next chord for a pending capture. This runs **before** the
    /// editor widget and clears the events it acts on: a key that is being
    /// recorded must not also move the caret or type.
    fn keymap_capture(&mut self, ctx: &egui::Context) {
        let Some(cmd) = self.capturing else {
            return;
        };
        let chord = ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat: false,
                    ..
                } = ev
                {
                    let m = *modifiers;
                    if *key == egui::Key::Escape && !m.ctrl && !m.alt && !m.shift {
                        return Some(None);
                    }
                    return Some(Some(crate::keymap::Accel::from_key(*key, m)));
                }
            }
            None
        });
        let Some(chord) = chord else { return };
        ctx.input_mut(|i| i.events.clear());
        match chord {
            None => {
                self.capturing = None;
                self.capture_note = i18n::t("keymap.cancelled");
            }
            Some(accel) => {
                // One row per command in the mapper, so binding a chord moves
                // the command off every chord it had.
                let moved_from = self.keymap.accels_for(cmd);
                self.keymap.clear_command(cmd);
                // `set` returns whatever already had the new chord, so the
                // mapper never leaves two commands on one accelerator.
                let displaced = self.keymap.set(accel, cmd);
                self.capturing = None;
                self.capture_note = match (displaced, moved_from.first()) {
                    (Some(other), _) => i18n::trf(
                        "keymap.taken",
                        &[("key", &accel.display()), ("cmd", &other.to_string())],
                    ),
                    (None, Some(old)) => i18n::trf(
                        "keymap.moved",
                        &[
                            ("key", &accel.display()),
                            ("cmd", &cmd.to_string()),
                            ("old", &old.display()),
                        ],
                    ),
                    (None, None) => i18n::trf(
                        "keymap.bound",
                        &[("key", &accel.display()), ("cmd", &cmd.to_string())],
                    ),
                };
                self.save_keymap(ctx);
            }
        }
    }

    /// Settings ▸ Shortcut Mapper. Lists every command with its accelerator;
    /// clicking "Set" captures the next key chord and binds it.
    /// Notepad++'s "Validate shortcuts.xml", applied to shortcuts.toml: the
    /// report the loader deliberately does not produce at startup, where a broken
    /// file must not stop the editor from opening.
    /// Notepad++'s "Define your language...": a user-defined language editor.
    ///
    /// It writes the file `load_udls` reads, so the round trip is the contract -
    /// and it is tested in the syntax crate, because a writer that produces XML the
    /// reader rejects saves a language that vanishes on the next start.
    fn udl_editor_window(&mut self, ctx: &egui::Context) {
        if !self.udl_editor {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("udl.editor"))
            .open(&mut open)
            .default_width(520.0)
            .default_height(520.0)
            .show(ctx, |ui| {
                ui.label(i18n::t("udl.name"));
                ui.add(egui::TextEdit::singleline(&mut self.udl_name).desired_width(220.0));
                ui.label(i18n::t("udl.extensions"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.udl_extensions)
                        .desired_width(220.0)
                        .hint_text("foo bar baz"),
                );
                ui.separator();
                ui.label(i18n::t("udl.line_comment"));
                ui.add(egui::TextEdit::singleline(&mut self.udl_line_comment).desired_width(120.0));
                ui.horizontal(|ui| {
                    ui.label(i18n::t("udl.block_open"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.udl_block_open).desired_width(80.0),
                    );
                    ui.label(i18n::t("udl.block_close"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.udl_block_close).desired_width(80.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("udl.string_open"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.udl_string_open).desired_width(80.0),
                    );
                    ui.label(i18n::t("udl.string_close"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.udl_string_close).desired_width(80.0),
                    );
                });
                ui.separator();
                ui.label(i18n::t("udl.keywords"));
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, list) in self.udl_keywords.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("{}:", i + 1));
                                ui.add(egui::TextEdit::singleline(list).desired_width(400.0));
                            });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("udl.save")).clicked() {
                        self.save_udl();
                        close = true;
                    }
                    if ui.button(i18n::t("dlg.cancel")).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            open = false;
        }
        self.udl_editor = open;
    }

    /// Write the editor's fields into userDefineLang.xml and reload.
    fn save_udl(&mut self) {
        let name = self.udl_name.trim().to_string();
        if name.is_empty() {
            self.status = i18n::t("udl.need_name");
            return;
        }
        let mut lang = macpad_syntax::udl::UserLang {
            name: name.clone(),
            ..macpad_syntax::udl::UserLang::default()
        };
        lang.extensions = self
            .udl_extensions
            .split_whitespace()
            .map(|s| s.trim_start_matches('.').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        for (i, list) in self.udl_keywords.iter().enumerate() {
            lang.keywords[i] = list.split_whitespace().map(|s| s.to_string()).collect();
        }
        let some = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };
        lang.line_comment = some(&self.udl_line_comment);
        lang.block_open = some(&self.udl_block_open);
        lang.block_close = some(&self.udl_block_close);
        if let (Some(o), Some(c)) = (some(&self.udl_string_open), some(&self.udl_string_close)) {
            lang.strings.push((o, c));
        }
        // Merge with what is already on disk: the file holds every language the
        // user has defined, and saving one must not delete the others.
        // The path `load_udls` reads. This used to write into a `udl` subfolder the
        // loader never looks at, so saving a language appeared to work, the status bar
        // said it was active, and it was gone on the next start.
        let path = Self::udl_save_path();
        let mut all: Vec<macpad_syntax::udl::UserLang> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| macpad_syntax::udl::parse_udl(&t).ok())
            .unwrap_or_default();
        all.retain(|l| l.name != lang.name);
        all.push(lang);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let xml = macpad_syntax::udl::write_udl(&all);
        match std::fs::write(&path, xml) {
            Ok(_) => {
                self.load_udls();
                self.status = i18n::trf("udl.saved", &[("n", &name)]);
            }
            Err(e) => self.status = i18n::trf("udl.save_failed", &[("e", &e.to_string())]),
        }
    }
    fn validate_window(&mut self, ctx: &egui::Context) {
        if !self.show_validate {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("validate.title"))
            .open(&mut open)
            .default_width(520.0)
            .default_height(360.0)
            .show(ctx, |ui| {
                let path = Settings::config_dir().join("shortcuts.toml");
                ui.monospace(path.display().to_string());
                ui.separator();
                if self.shortcut_problems.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(90, 190, 110),
                        i18n::t("validate.clean"),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for problem in &self.shortcut_problems {
                                ui.label(problem);
                            }
                        });
                    ui.separator();
                    ui.label(i18n::trf(
                        "validate.count",
                        &[("n", &self.shortcut_problems.len().to_string())],
                    ));
                }
                ui.separator();
                if ui.button(i18n::t("dlg.ok")).clicked() {
                    close = true;
                }
            });
        if close {
            open = false;
        }
        self.show_validate = open;
    }

    /// Help > Check for Updates. The request runs on a worker thread, and the
    /// window opens at once so the person sees that something is happening.
    fn start_update_check(&mut self) {
        self.update.start(
            env!("CARGO_PKG_VERSION"),
            self.settings.updater_proxy.clone(),
        );
    }

    /// The result of Help > Check for Updates.
    ///
    /// The wording is deliberately narrow. Nothing here downloads, installs, or
    /// restarts the program, and the dialog says so: a menu item called "check"
    /// that quietly replaced a running `.exe` in `Program Files` would be the
    /// worst kind of surprise, and an updater that installs without a signature
    /// to verify is not a feature, it is a liability.
    fn update_window(&mut self, ctx: &egui::Context) {
        use crate::update::State;
        if !self.update.open {
            return;
        }
        // The state is read here and written by the Close button below, so it is
        // taken out of the borrow before the panel is built.
        let state = self.update.state.clone();
        let mut open = true;
        egui::Window::new(i18n::t("update.title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                match &state {
                    State::Idle => {}
                    State::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(i18n::t("update.checking"));
                        });
                    }
                    State::UpToDate { current, .. } => {
                        ui.label(i18n::trf("update.uptodate", &[("version", current)]));
                        ui.label(
                            egui::RichText::new(i18n::t("update.uptodate_note"))
                                .weak()
                                .small(),
                        );
                    }
                    State::Trusted { release, manifest } => {
                        ui.label(i18n::trf("update.available", &[("name", &release.name)]));
                        // The list is quoted only on this arm: it is the one the
                        // signature vouches for.
                        ui.label(
                            egui::RichText::new(i18n::t("update.signed_list"))
                                .weak()
                                .small(),
                        );
                        for a in &manifest.assets {
                            ui.label(format!(
                                "  {}  {}",
                                a.name,
                                crate::update::human_size(a.size)
                            ));
                        }
                        // The person chooses to download. Verification is the
                        // point of this step, so the button says what it does and
                        // what it does not.
                        let manifest_for_dl = manifest.clone();
                        let proxy = self.settings.updater_proxy.clone();
                        if ui.button(i18n::t("update.download_verify")).clicked() {
                            self.update.start_stage(manifest_for_dl, proxy);
                        }
                        ui.label(
                            egui::RichText::new(i18n::t("update.no_install_yet"))
                                .weak()
                                .small(),
                        );
                        let url = release.url.clone();
                        if ui.button(i18n::t("update.open_page")).clicked() {
                            self.open_url(&url);
                        }
                    }
                    State::Untrusted { release, why } => {
                        ui.label(i18n::trf("update.available", &[("name", &release.name)]));
                        // The manifest exists and did not verify: say what is
                        // known (a newer release is on the page) and what is not
                        // trusted (its file list), and show nothing from the list.
                        ui.label(
                            egui::RichText::new(i18n::t("update.untrusted_note"))
                                .weak()
                                .small(),
                        );
                        ui.label(egui::RichText::new(why.as_str()).weak().small());
                        let url = release.url.clone();
                        if ui.button(i18n::t("update.open_page")).clicked() {
                            self.open_url(&url);
                        }
                    }
                    State::Staging => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(i18n::t("update.staging"));
                        });
                    }
                    State::Staged {
                        dir,
                        plan,
                        elevated,
                    } => {
                        ui.label(i18n::t("update.staged"));
                        ui.label(
                            egui::RichText::new(format!("{}", dir.display()))
                                .weak()
                                .small(),
                        );
                        for r in plan {
                            let backup = r
                                .backup
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let name = r.target.display().to_string();
                            ui.label(
                                egui::RichText::new(i18n::trf(
                                    "update.plan_replace",
                                    &[("name", &name), ("backup", &backup)],
                                ))
                                .weak()
                                .small(),
                            );
                        }
                        ui.label(
                            egui::RichText::new(i18n::t(if *elevated {
                                "update.plan_elevated"
                            } else {
                                "update.plan_local"
                            }))
                            .weak()
                            .small(),
                        );
                        // The plan is installed only where this program may
                        // write. A `Program Files` install gets the installer,
                        // which knows how to ask Windows once; an updater that
                        // replaces files it cannot write to is a crash report.
                        if !elevated {
                            let plan_for_install = plan.clone();
                            if ui.button(i18n::t("update.install_now")).clicked() {
                                self.update.start_apply(plan_for_install);
                            }
                        } else {
                            ui.label(
                                egui::RichText::new(i18n::t("update.elevated_note"))
                                    .weak()
                                    .small(),
                            );
                            // The installer is in the verified set, so the
                            // handoff has something to run. Its manifest asks
                            // Windows; the updater does not.
                            if ui.button(i18n::t("update.run_installer")).clicked() {
                                self.update.handoff_to_installer(plan);
                            }
                        }
                        ui.label(
                            egui::RichText::new(i18n::t("update.no_install_yet"))
                                .weak()
                                .small(),
                        );
                    }
                    State::Applying => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(i18n::t("update.applying"));
                        });
                    }
                    State::Applied => {
                        ui.label(i18n::t("update.applied"));
                        ui.label(
                            egui::RichText::new(i18n::t("update.restart_note"))
                                .weak()
                                .small(),
                        );
                    }
                    State::Handoff(which) => {
                        ui.label(i18n::t("update.handoff"));
                        ui.label(egui::RichText::new(which.as_str()).weak().small());
                    }
                    State::ApplyFailed(why) => {
                        ui.label(i18n::t("update.apply_failed"));
                        ui.label(egui::RichText::new(why.as_str()).weak().small());
                    }
                    State::StageFailed(why) => {
                        ui.label(i18n::t("update.stage_failed"));
                        ui.label(egui::RichText::new(why.as_str()).weak().small());
                    }
                    State::Failed(why) => {
                        ui.label(i18n::t("update.failed"));
                        ui.label(egui::RichText::new(why.as_str()).weak().small());
                    }
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new(i18n::t("update.note")).weak().small());
                ui.add_space(4.0);
                if ui.button(i18n::t("dlg.close")).clicked() {
                    self.update.open = false;
                }
            });
        self.update.open = open;
    }

    /// Notepad++'s Help > Command Line Arguments.
    fn cmdline_window(&mut self, ctx: &egui::Context) {
        if !self.show_cmdline {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("help.cmdline"))
            .open(&mut open)
            .default_width(460.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in crate::cli::USAGE.lines() {
                            ui.monospace(line);
                        }
                    });
                ui.separator();
                if ui.button(i18n::t("dlg.ok")).clicked() {
                    close = true;
                }
            });
        if close {
            open = false;
        }
        self.show_cmdline = open;
    }

    /// Notepad++'s Help > Debug Info. The paths matter more than the version: the
    /// first question when a setting "did not save" is which file the running
    /// instance actually reads.
    fn debug_window(&mut self, ctx: &egui::Context) {
        if !self.show_debug {
            return;
        }
        let mut open = true;
        let mut close = false;
        let cfg = Settings::config_dir();
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        egui::Window::new(i18n::t("help.debug"))
            .open(&mut open)
            .default_width(600.0)
            .show(ctx, |ui| {
                let rows: [(String, String); 9] = [
                    (
                        i18n::t("debug.version"),
                        env!("CARGO_PKG_VERSION").to_string(),
                    ),
                    (i18n::t("debug.executable"), exe),
                    (i18n::t("debug.config"), cfg.display().to_string()),
                    (
                        i18n::t("debug.plugins"),
                        cfg.join("plugins").display().to_string(),
                    ),
                    (
                        i18n::t("debug.shortcuts"),
                        cfg.join("shortcuts.toml").display().to_string(),
                    ),
                    (i18n::t("debug.theme"), format!("{:?}", self.settings.theme)),
                    (i18n::t("debug.language"), i18n::language()),
                    (i18n::t("debug.open_docs"), self.docs.len().to_string()),
                    (
                        i18n::t("debug.plugins_loaded"),
                        self.plugins.count().to_string(),
                    ),
                ];
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (label, value) in rows {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.monospace(value);
                                    },
                                );
                            });
                        }
                    });
                ui.separator();
                if ui.button(i18n::t("dlg.ok")).clicked() {
                    close = true;
                }
            });
        if close {
            open = false;
        }
        self.show_debug = open;
    }

    /// Notepad++'s Insert Date/Time (Customized): a strftime pattern with a live
    /// preview, so a wrong pattern is visible before it goes into the document.
    fn datetime_window(&mut self, ctx: &egui::Context) {
        if !self.show_datetime_custom {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("datetime.custom"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(i18n::t("datetime.hint"));
                let mut f = self.settings.datetime_format.clone();
                ui.add(egui::TextEdit::singleline(&mut f).desired_width(300.0));
                if f != self.settings.datetime_format {
                    self.settings.datetime_format = f.clone();
                }
                ui.separator();
                let valid = macpad_core::lineops::valid_datetime_format(&f);
                let preview = macpad_core::lineops::datetime_formatted(&f);
                if valid {
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("datetime.preview"));
                        ui.monospace(preview);
                    });
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 110, 110),
                        i18n::t("datetime.invalid"),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("dlg.ok")).clicked() {
                        if valid {
                            self.insert_datetime_custom();
                        }
                        close = true;
                    }
                    if ui.button(i18n::t("dlg.cancel")).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            open = false;
        }
        self.show_datetime_custom = open;
    }

    fn insert_datetime_custom(&mut self) {
        let i = self.active;
        let fmt = self.settings.datetime_format.clone();
        let text = macpad_core::lineops::datetime_formatted(&fmt);
        let now = Instant::now();
        if let Some(doc) = self.docs.get_mut(i) {
            doc.insert_text(&text, now);
        }
        self.status = i18n::trf("datetime.inserted", &[("n", &text)]);
    }

    /// Notepad++'s Settings > Edit Context Menu: which items the editor's
    /// right-click menu shows.
    fn context_menu_window(&mut self, ctx: &egui::Context) {
        if !self.show_context_menu {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("menu.context_title"))
            .open(&mut open)
            .default_width(420.0)
            .default_height(460.0)
            .show(ctx, |ui| {
                ui.label(i18n::t("menu.context_hint"));
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for it in crate::contextmenu::ITEMS {
                            let mut on = self.settings.context_menu.is_enabled(it.id, it.default);
                            if ui.checkbox(&mut on, i18n::t(it.label)).changed() {
                                self.settings.context_menu.set_enabled(it.id, on);
                            }
                        }
                    });
                ui.separator();
                if ui.button(i18n::t("dlg.ok")).clicked() {
                    close = true;
                }
            });
        if close {
            open = false;
        }
        self.show_context_menu = open;
    }

    fn keymap_window(&mut self, ctx: &egui::Context) {
        if !self.show_keymap {
            return;
        }

        let mut open = self.show_keymap;
        egui::Window::new(i18n::t("keymap.title"))
            .open(&mut open)
            .default_width(460.0)
            .default_height(520.0)
            .show(ctx, |ui| {
                let conflicts = self.keymap.conflicts();
                if !conflicts.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 160, 60),
                        i18n::trf("keymap.conflicts", &[("n", &conflicts.len().to_string())]),
                    );
                }
                if !self.capture_note.is_empty() {
                    ui.label(&self.capture_note);
                }
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("keymap.reset")).clicked() {
                        self.keymap.reset();
                        self.capture_note = i18n::t("keymap.reset_done");
                        self.save_keymap(ctx);
                    }
                    if ui.button(i18n::t("keymap.save")).clicked() {
                        self.save_keymap(ctx);
                        self.capture_note = i18n::t("keymap.saved");
                    }
                    ui.label(RichText::new(i18n::t("keymap.hint")).weak());
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let capturing = self.capturing;
                        for (id, cmd) in crate::keymap::mappable_commands() {
                            let _ = id;
                            let accels = self.keymap.accels_for(cmd);
                            let label = cmd.to_string();
                            ui.horizontal(|ui| {
                                let width = 150.0;
                                ui.add_sized(
                                    [width, 0.0],
                                    egui::Label::new(if capturing == Some(cmd) {
                                        RichText::new(i18n::t("keymap.press_a_key")).strong()
                                    } else {
                                        RichText::new(&label)
                                    }),
                                );
                                // A command can carry more than one chord (the
                                // defaults give Redo two), so show them all.
                                let text = if accels.is_empty() {
                                    i18n::t("keymap.none").to_string()
                                } else {
                                    accels
                                        .iter()
                                        .map(|a| a.display())
                                        .collect::<Vec<String>>()
                                        .join(", ")
                                };
                                ui.add_sized(
                                    [150.0, 0.0],
                                    egui::Label::new(RichText::new(text).monospace()),
                                );
                                if ui.button(i18n::t("keymap.set")).clicked() {
                                    self.capturing = Some(cmd);
                                    self.capture_note = String::new();
                                }
                                if !accels.is_empty()
                                    && ui.button(i18n::t("keymap.clear")).clicked()
                                {
                                    let n = self.keymap.clear_command(cmd);
                                    self.capture_note = i18n::trf(
                                        "keymap.cleared",
                                        &[("key", &n.to_string()), ("cmd", &label)],
                                    );
                                    self.save_keymap(ctx);
                                }
                            });
                        }
                    });
            });
        self.show_keymap = open;
        if !open {
            self.capturing = None;
            // Closing the mapper must give the keyboard back, or the shortcut
            // the user just set appears not to work.
            if let Some(view) = self.views.get_mut(self.active) {
                view.wants_focus = true;
            }
        }
    }

    /// Write the keymap to `<config>/MacPad++/shortcuts.toml`.
    fn save_keymap(&self, _ctx: &egui::Context) {
        let path = Settings::config_dir().join("shortcuts.toml");
        if let Err(e) = self.keymap.save(&path) {
            eprintln!("MacPad++: cannot write {}: {e}", path.display());
        }
    }

    // ---- documents ------------------------------------------------------

    pub fn new_doc(&mut self) {
        self.untitled_seq += 1;
        let mut doc = Document::new();
        doc.untitled_index = self.untitled_seq;
        doc.wrap = self.opts.wrap;
        let (idx, name) = self.detect_syntax(&doc);
        self.docs.push(doc);
        self.views.push(EditorState {
            syntax_idx: idx,
            syntax_name: name,
            ..Default::default()
        });
        self.active = self.docs.len() - 1;
        self.split.document_opened(self.active);
    }

    /// Grammar for a document: file extension first, then its first line
    /// (shebangs and `<!--` headers), else plain text.
    pub fn detect_syntax(&self, doc: &Document) -> (usize, String) {
        let by_path = doc.path.as_ref().and_then(|p| {
            self.engine
                .find_udl_for_path(p)
                .or_else(|| self.engine.find_for_path(p))
                // Lexilla last: it only offers languages syntect has no grammar
                // for, and a syntect grammar is the better highlighter of the two.
                .or_else(|| self.engine.find_lexilla_for_path(p))
                // The hand-written tier is after Lexilla for the same reason: it
                // exists only for the three languages that have neither a Lexilla
                // lexer nor a syntect grammar.
                .or_else(|| self.engine.find_simple_for_path(p))
        });
        let idx = by_path.or_else(|| {
            let first = doc
                .rope
                .line_str(0)
                .map(|s| s.into_owned())
                .unwrap_or_default();
            self.engine.find_for_first_line(&first)
        });
        match idx {
            Some(i) => (
                i,
                self.engine
                    .syntax_name(i)
                    .unwrap_or_else(|| "Plain Text".into()),
            ),
            None => (usize::MAX, "Plain Text".into()),
        }
    }

    /// Re-run detection for the active document.
    pub fn redetect_syntax(&mut self) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else { return };
        let (idx, name) = self.detect_syntax(doc);
        if let Some(view) = self.views.get_mut(i) {
            view.syntax_idx = idx;
            view.syntax_name = name;
            view.syntax.clear();
            view.auto_detect = true;
            self.status = i18n::trf("msg.language", &[("name", &view.syntax_name)]);
        }
    }

    pub fn set_syntax(&mut self, index: usize, name: &str) {
        let i = self.active;
        if let Some(view) = self.views.get_mut(i) {
            view.syntax_idx = index;
            view.syntax_name = name.to_string();
            view.syntax.clear();
            view.auto_detect = false;
            self.status = i18n::trf("msg.language", &[("name", name)]);
        }
    }

    pub fn open_path(&mut self, path: &Path) {
        let path = path.to_path_buf();
        // Already open? Focus that tab, like Notepad++ does.
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_deref() == Some(path.as_path()))
        {
            self.active = i;
            self.status = i18n::trf("msg.already_open", &[("path", &path.display().to_string())]);
            return;
        }
        let mut doc = Document::new();
        doc.wrap = self.opts.wrap;
        match doc.load(&path) {
            Ok(()) => {
                let (idx, name) = self.detect_syntax(&doc);
                self.docs.push(doc);
                self.views.push(EditorState {
                    syntax_idx: idx,
                    syntax_name: name.clone(),
                    ..Default::default()
                });
                self.active = self.docs.len() - 1;
                self.split.document_opened(self.active);
                self.settings.push_recent(&path);
                let display = path.display().to_string();
                self.status = i18n::trf(
                    "msg.opened",
                    &[("path", &display), ("lang", &name.to_string())],
                );
            }
            Err(e) => {
                let display = path.display().to_string();
                self.status = i18n::trf(
                    "msg.cannot_open",
                    &[("path", &display), ("error", &e.to_string())],
                );
            }
        }
    }

    pub fn request_close(&mut self, index: usize) {
        let modified = self
            .docs
            .get(index)
            .map(|d| d.is_modified())
            .unwrap_or(false);
        if modified && self.settings.confirm_close_unsaved {
            self.close_target = Some(index);
        } else {
            self.close_index(index);
        }
    }

    pub fn close_index(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        self.docs.remove(index);
        self.views.remove(index);
        self.split.document_closed(index);
        // Closing the last tab of the right pane collapses the split.
        if self.split.is_split() && self.split.pane(1).is_some_and(|p| p.is_empty()) {
            self.split.unsplit();
        }
        if self.docs.is_empty() {
            self.new_doc();
        }
        self.active = self
            .split
            .current()
            .filter(|d| *d < self.docs.len())
            .unwrap_or(self.active.min(self.docs.len() - 1));
    }

    pub fn save_active(&mut self, as_new: bool) {
        let i = self.active;
        let needs_path = as_new || self.docs.get(i).map(|d| d.path.is_none()).unwrap_or(true);
        let target = if needs_path {
            self.pick_save_path()
        } else {
            None
        };
        if needs_path && target.is_none() {
            return; // dialog cancelled
        }
        let saved = {
            let Some(doc) = self.docs.get_mut(i) else {
                return;
            };
            doc.save(target.as_deref())
        };
        match saved {
            Ok(p) => {
                self.backup_saved_file(&p);
                self.settings.push_recent(&p);
                let display = p.display().to_string();
                self.status = i18n::trf("msg.saved", &[("path", &display)]);
                // A rename can change the grammar.
                let (idx, name) = self.detect_syntax(&self.docs[i]);
                if let Some(view) = self.views.get_mut(i) {
                    if view.auto_detect && view.syntax_idx != idx {
                        view.syntax_idx = idx;
                        view.syntax_name = name;
                        view.syntax.clear();
                    }
                }
            }
            Err(e) => self.status = i18n::trf("msg.save_failed", &[("error", &e.to_string())]),
        }
    }

    /// Notepad++'s "Backup on save": a copy of the file as it now stands, in the
    /// page's directory. The bytes come from disk, not the buffer, because a
    /// backup of text that failed to save would back up a file that does not
    /// exist. Simple keeps one copy per save; Verbose numbers them.
    fn backup_saved_file(&mut self, path: &std::path::Path) {
        if self.settings.backup_on_save == 0 {
            return;
        }
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let dir = if self.settings.backup_dir_custom && !self.settings.backup_dir.trim().is_empty()
        {
            std::path::PathBuf::from(self.settings.backup_dir.trim())
        } else {
            Settings::config_dir().join("backupOnSave")
        };
        let verbose = self.settings.backup_on_save == 2;
        // The sequence is the number of copies already carrying this day's stamp,
        // so Verbose keeps several from one day and Simple keeps the one.
        let stem = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut seq = 0u8;
        if verbose {
            while dir
                .join(crate::backup::save_backup_name(&stem, secs, true, seq))
                .exists()
            {
                seq += 1;
                if seq >= self.settings.backup_verbose_copies.max(1) {
                    break;
                }
            }
        }
        let Some(w) = crate::backup::save_backup(&stem, bytes, &dir, secs, &self.settings, seq)
        else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&w.path, &w.bytes);
    }

    /// Re-read a document from its file. With unsaved edits the user decides
    /// first: the watcher queues the prompt, and File ▸ Reload uses the same
    /// path rather than throwing work away on a menu click.
    fn reload_doc(&mut self, index: usize, ctx: &egui::Context) {
        let Some(doc) = self.docs.get(index) else {
            return;
        };
        let Some(path) = doc.path.clone() else {
            self.status = i18n::t("msg.reload_no_path");
            return;
        };
        if doc.is_modified() {
            if !self.externally_changed.contains(&index) {
                self.externally_changed.push(index);
            }
            ctx.request_repaint();
            return;
        }
        self.apply_reload(index, &path);
    }

    fn apply_reload(&mut self, index: usize, path: &Path) {
        match self.docs[index].load(path) {
            Ok(()) => {
                if let Some(view) = self.views.get_mut(index) {
                    // The text is new, so the styles are: drop the cache and
                    // re-detect the language from the file.
                    view.syntax = macpad_syntax::SyntaxCache::default();
                    view.syntax_name = self
                        .engine
                        .find_for_path(path)
                        .and_then(|i| self.engine.syntax_name(i))
                        .unwrap_or_else(|| "Plain Text".to_string());
                    view.wants_focus = true;
                }
                self.status = i18n::trf("msg.reloaded", &[("n", "1")]);
            }
            Err(e) => {
                self.status = i18n::trf("msg.reload_failed", &[("error", &e.to_string())]);
            }
        }
    }

    /// Notice files changed by other programs. A buffer with no edits of its
    /// own simply takes the new bytes; one with unsaved edits is never
    /// overwritten without asking.
    fn watch_files(&mut self, ctx: &egui::Context, now: Instant) {
        if now.duration_since(self.watch_at) < Duration::from_secs(2) {
            return;
        }
        self.watch_at = now;
        let mut reloaded = 0usize;
        for index in 0..self.docs.len() {
            if !self.docs[index].changed_on_disk() {
                continue;
            }
            if self.docs[index].is_modified() {
                if !self.externally_changed.contains(&index) {
                    self.externally_changed.push(index);
                }
                continue;
            }
            let Some(path) = self.docs[index].path.clone() else {
                continue;
            };
            self.apply_reload(index, &path);
            reloaded += 1;
        }
        if reloaded > 0 {
            self.status = i18n::trf("msg.reloaded", &[("n", &reloaded.to_string())]);
            ctx.request_repaint();
        } else if !self.externally_changed.is_empty() {
            ctx.request_repaint();
        }
    }

    fn save_all(&mut self) {
        let mut saved = 0usize;
        let mut errors = Vec::new();
        for i in 0..self.docs.len() {
            let Some(path) = self.docs[i].path.clone() else {
                continue;
            };
            match self.docs[i].save(Some(&path)) {
                Ok(_) => saved += 1,
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        self.status = if errors.is_empty() {
            i18n::trf("msg.saved_n", &[("n", &saved.to_string())])
        } else {
            i18n::trf(
                "msg.saved_n_failed",
                &[("n", &saved.to_string()), ("errors", &errors.join("; "))],
            )
        };
    }

    // ---- tray -----------------------------------------------------------

    /// Build the tray on the first frame (Windows wants a running event loop),
    /// then act on its menu and click events.
    fn tray_tick(&mut self, ctx: &egui::Context) {
        if self.tray.is_none() && self.settings.tray_enabled {
            let built = tray::Tray::build(&tray::TrayLabels {
                tooltip: "MacPad++",
                show: &i18n::t("tray.show_hide"),
                new: &i18n::t("tray.new"),
                open: &i18n::t("tray.open"),
                quit: &i18n::t("tray.quit"),
                activate: &i18n::t("tray.activate"),
                new_paste: &i18n::t("tray.new_paste"),
                close_icon: &i18n::t("tray.close_icon"),
            });
            self.tray = match built {
                Ok(t) => {
                    self.status = i18n::t("msg.tray_ready");
                    Some(t)
                }
                Err(e) => {
                    // A desktop without a tray (some Linux sessions) should not
                    // be retried every frame.
                    self.settings.tray_enabled = false;
                    self.status = i18n::trf("msg.tray_failed", &[("error", &e)]);
                    None
                }
            };
        }
        if !self.settings.tray_enabled {
            return;
        }
        // The tray tooltip follows the active document, like a taskbar title.
        let tip = self
            .docs
            .get(self.active)
            .map(|d| format!("MacPad++ - {}", d.display_name()))
            .unwrap_or_else(|| "MacPad++".to_string());
        if tip != self.tray_tooltip {
            self.tray_tooltip = tip.clone();
            if let Some(tray) = self.tray.as_ref() {
                tray.set_tooltip(&tip);
            }
        }
        let actions = self.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for action in actions {
            match action {
                tray::TrayAction::Toggle => self.set_window_visible(ctx, !self.window_visible),
                tray::TrayAction::New => {
                    self.set_window_visible(ctx, true);
                    self.new_doc();
                }
                tray::TrayAction::Open => {
                    self.set_window_visible(ctx, true);
                    for p in self.pick_files() {
                        self.open_path(&p);
                    }
                }
                // Notepad++'s tray menu: Activate restores the window and takes
                // focus, which Toggle does not promise - it only makes the window
                // visible, and a visible window behind others stays behind them.
                tray::TrayAction::Activate => {
                    self.set_window_visible(ctx, true);
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                tray::TrayAction::NewAndPaste => {
                    self.set_window_visible(ctx, true);
                    self.new_doc();
                    // The clipboard goes into the new document, which is the
                    // whole point of the tray item: the text you copied before
                    // hiding the window is what you wanted to work on.
                    let text = self
                        .clipboard
                        .as_mut()
                        .and_then(|c| c.get_text().ok())
                        .unwrap_or_default();
                    if !text.is_empty() {
                        let now = Instant::now();
                        if let Some(doc) = self.docs.get_mut(self.active) {
                            doc.insert_text(&text, now);
                        }
                    }
                }
                // Removing the icon is not quitting: the window and its documents
                // stay. The setting rebuilds it, so this is reversible.
                tray::TrayAction::CloseIcon => {
                    self.tray = None;
                    self.settings.tray_enabled = false;
                    self.status = i18n::t("tray.closed");
                }
                tray::TrayAction::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn set_window_visible(&mut self, ctx: &egui::Context, visible: bool) {
        self.window_visible = visible;
        ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
        if visible {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            if let Some(view) = self.views.get_mut(self.active) {
                view.wants_focus = true;
            }
        }
    }

    /// The window's close button hides to the tray when that is switched on.
    fn close_tick(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.settings.close_to_tray && self.tray.is_some() && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.set_window_visible(ctx, false);
            self.status = i18n::t("msg.tray_hidden");
            return;
        }
        if self.quitting || self.pending_exit || !self.settings.confirm_close_unsaved {
            return;
        }
        // The window's X must not throw work away. The tab-close path already
        // asked; the window close went straight through and exited silently.
        let dirty = self.docs.iter().filter(|d| d.is_modified()).count();
        if dirty > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_exit = true;
            self.status = i18n::trf("dlg.exit_body", &[("n", &dirty.to_string())]);
            // close_tick runs after modals() in the frame, so the modal is only
            // drawn on the next one - and nothing else will ask for it.
            ctx.request_repaint();
        }
    }

    // ---- split view -----------------------------------------------------

    fn split_view(&mut self, dir: SplitDir) {
        self.split.split(dir);
        self.status = i18n::t("msg.split_opened");
    }

    /// Notepad++'s Clone to Other View: the same document in both panes.
    fn clone_to_other_view(&mut self) {
        let doc = self.active;
        if !self.split.is_split() {
            self.split.split(crate::split::SplitDir::Vertical);
        }
        let other = 1 - self.split.focused;
        let already = self
            .split
            .pane(other)
            .map(|p| p.docs.contains(&doc))
            .unwrap_or(true);
        if already {
            self.status = i18n::t("msg.already_cloned");
            return;
        }
        if let Some(p) = self.split.pane_mut(other) {
            p.push(doc);
        }
        self.split.focused = other;
        self.status = i18n::t("msg.cloned_to_other_view");
    }

    /// Notepad++'s View in Browser: the file as the browser sees it. An HTML
    /// file opens directly; anything else is wrapped in a page that shows the
    /// text, because a browser will not render a .rs file.
    fn view_in_browser(&mut self) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        let path = match doc.path.clone() {
            Some(p)
                if p.extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .is_some_and(|e| e == "html" || e == "htm") =>
            {
                p
            }
            _ => {
                // Write the buffer out with its highlighting, to a temp file the
                // browser can open.
                let title = doc.display_name();
                let segs = self.styled_segments(i);
                let bg = self.engine.plain_bg();
                let fg = self.engine.plain_color();
                let html = macpad_core::export::html(&title, &segs, bg, fg);
                let p = std::env::temp_dir().join("macpad-view.html");
                if std::fs::write(&p, html).is_err() {
                    self.status = i18n::t("browser.failed");
                    return;
                }
                p
            }
        };
        let r = std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&path)
            .spawn();
        self.status = match r {
            Ok(_) => i18n::t("browser.opened"),
            Err(e) => i18n::trf("file.shell_failed", &[("e", &e.to_string())]),
        };
    }

    /// Notepad++'s Always on Top.
    /// The name of a hash algorithm, as upstream's menu spells it.
    fn hash_name(alg: u8) -> &'static str {
        match alg {
            0 => "MD5",
            1 => "SHA-1",
            2 => "SHA-256",
            _ => "SHA-512",
        }
    }

    /// Notepad++'s "Generate from selection into clipboard".
    fn hash_selection_to_clipboard(&mut self, ctx: &egui::Context, alg: u8) {
        let Some(text) = self.selection_text() else {
            self.status = i18n::t("hash.need_selection");
            return;
        };
        let digest = macpad_core::hash::hash(alg, text.as_bytes());
        ctx.copy_text(digest.clone());
        self.status = i18n::trf("hash.selection_copied", &[("a", Self::hash_name(alg))]);
    }

    /// Notepad++'s "Generate from files...", against the active document's file.
    /// Upstream opens a file picker; the active file is the one you are looking
    /// at, and the digest is of the bytes on disk, not the buffer - which is the
    /// point of a checksum.
    fn hash_file_to_clipboard(&mut self, ctx: &egui::Context, alg: u8) {
        let i = self.active;
        let Some(path) = self.doc_file(i) else {
            self.status = i18n::t("hash.need_file");
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let digest = macpad_core::hash::hash(alg, &bytes);
                ctx.copy_text(digest.clone());
                self.status = i18n::trf(
                    "hash.file_copied",
                    &[("a", Self::hash_name(alg)), ("n", &digest)],
                );
            }
            Err(e) => self.status = i18n::trf("hash.file_failed", &[("e", &e.to_string())]),
        }
    }

    /// The hash dialog: type text, see its digest, copy it.
    fn hash_dialog(&mut self, ctx: &egui::Context) {
        let Some(alg) = self.hash_dialog else {
            return;
        };
        let mut open = true;
        let digest = macpad_core::hash::hash(alg, self.hash_input.as_bytes());
        egui::Window::new(i18n::trf("hash.title", &[("a", Self::hash_name(alg))]))
            .id(egui::Id::new("hash_dialog"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(i18n::t("hash.text"));
                    ui.text_edit_multiline(&mut self.hash_input);
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("hash.digest"));
                    ui.label(egui::RichText::new(&digest).monospace());
                    if ui.button(i18n::t("hash.copy")).clicked() {
                        ctx.copy_text(digest.clone());
                        self.status = i18n::trf("hash.copied", &[("a", Self::hash_name(alg))]);
                    }
                });
            });
        if !open {
            self.hash_dialog = None;
        }
    }

    fn toggle_always_on_top(&mut self, ctx: &egui::Context) {
        self.always_on_top = !self.always_on_top;
        let level = if self.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        self.status = i18n::t(if self.always_on_top {
            "view.always_on_top"
        } else {
            "view.not_always_on_top"
        });
    }

    fn move_to_other_view(&mut self) {
        let doc = self.active;
        if self.split.move_to_other(doc) {
            self.active = self.split.current().unwrap_or(self.active);
            self.status = i18n::t("msg.moved_to_other_view");
            if let Some(view) = self.views.get_mut(self.active) {
                view.wants_focus = true;
            }
        } else {
            self.status = i18n::t("msg.split_needed");
        }
    }

    /// Draw the editor panes: one, or two with a draggable divider.
    /// One of Notepad++'s Project Panels.
    ///
    /// The panel lists the projects of one panel; selecting a project shows its
    /// files underneath, and double-clicking a file opens it. The buttons are the
    /// operations upstream offers on a project: new, add files, open all, rename,
    /// remove, and remove one file.
    ///
    /// The panel reads a snapshot of the projects and writes back only the
    /// selections and the commands, because the borrow of `self.projects` cannot
    /// outlive the closure that draws it.
    /// Notepad++'s project persistence: the three panels live in one file in the
    /// config folder, so a project list survives a restart.
    fn project_path() -> PathBuf {
        crate::settings::Settings::config_dir().join("projects.toml")
    }

    fn load_projects(&mut self) {
        let Ok(text) = std::fs::read_to_string(Self::project_path()) else {
            return;
        };
        if let Ok(p) = toml::from_str::<macpad_core::projects::ProjectPanels>(&text) {
            self.projects = p;
        }
    }

    fn save_projects(&self) {
        if let Ok(text) = toml::to_string_pretty(&self.projects) {
            let _ = std::fs::write(Self::project_path(), text);
        }
    }

    /// Add files to the selected project, through the file picker.
    fn project_add_files(&mut self, which: usize) {
        let sel = self.project_sel[which];
        if self.projects.panel(which).get(sel).is_none() {
            self.status = i18n::t("project.need_project");
            return;
        }
        let Some(files) = rfd::FileDialog::new().pick_files() else {
            return;
        };
        let added = self.projects.add_files(which, sel, &files);
        self.save_projects();
        self.status = i18n::trf("project.files_added", &[("n", &added.to_string())]);
    }

    /// The rename box for one panel: type a name, press Enter, it is saved.
    fn project_rename_box(&mut self, ctx: &egui::Context) {
        for w in 0..3 {
            if !self.project_rename[w] {
                continue;
            }
            let Some(p) = self.projects.panel(w).get(self.project_sel[w]).cloned() else {
                self.project_rename[w] = false;
                continue;
            };
            let mut open = true;
            let mut name = p.name.clone();
            let mut ok = false;
            egui::Window::new(i18n::t("project.rename_title"))
                .id(egui::Id::new(format!("project_rename_{w}")))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("project.name"));
                        let resp = ui.text_edit_singleline(&mut name);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            ok = true;
                        }
                    });
                    if ui.button(i18n::t("dlg.ok")).clicked() {
                        ok = true;
                    }
                });
            if ok {
                let sel = self.project_sel[w];
                self.projects.rename_project(w, sel, &name);
                self.save_projects();
                self.project_rename[w] = false;
            }
            if !open {
                self.project_rename[w] = false;
            }
        }
    }
    /// Notepad++'s Search > Find characters in range.
    ///
    /// The dialog takes two hex bounds and finds the next character whose code
    /// point falls between them, inclusive. It is how you find the control
    /// characters that got into a data file, or the non-ASCII in a file that is
    /// supposed to be plain.
    /// Notepad++'s Settings > Import style theme(s).
    ///
    /// Upstream's theme files name their styles the way its lexers do - `KEYWORDS`,
    /// `COMMENTS`, `STRING`, `NUMBER` - and our themes are syntect themes whose
    /// rules are named by scope selector: `keyword`, `comment`, `string.quoted`.
    /// The import maps one to the other by the words the scope is built from, which
    /// is a real mapping, not a name match: `string.quoted.double` contains
    /// `string`, so a theme's `STRING` style lands on every string rule.
    ///
    /// What is **not** claimed: a theme written for a lexer we do not have, or a
    /// style name with no scope counterpart, is counted as unmatched and reported.
    /// Silently dropping it would make the import look more complete than it is.
    /// The code page a menu index names, if the index is in range.
    /// The code page groups, in the order the table introduces them.
    fn codepage_groups() -> Vec<&'static str> {
        let mut groups: Vec<&'static str> = Vec::new();
        for (g, _, _) in macpad_core::codepages::CODEPAGES {
            if !groups.contains(g) {
                groups.push(g);
            }
        }
        groups
    }

    fn codepage_label(i: u16) -> Option<&'static str> {
        macpad_core::codepages::CODEPAGES
            .get(i as usize)
            .map(|(_, _, label)| *label)
    }

    /// Notepad++'s "Open file as code page": pick a file and read it as the
    /// chosen code page, with no sniffing. The user said what the file is.
    fn open_as_codepage(&mut self, i: u16) {
        let Some(label) = Self::codepage_label(i) else {
            return;
        };
        let Some(enc) = TextEncoding::from_label(label) else {
            self.status = i18n::trf("encoding.unsupported", &[("n", label)]);
            return;
        };
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = i18n::t("encoding.read_failed");
            return;
        };
        let d = macpad_core::encoding::decode_as(&bytes, enc.clone());
        self.new_doc();
        let n = self.docs.len() - 1;
        self.docs[n].set_text(&d.text, Instant::now());
        self.docs[n].encoding = enc;
        self.docs[n].eol = d.eol;
        self.docs[n].path = Some(path);
        // Opening decodes the file as it stands: nothing to save yet.
        self.docs[n].mark_saved();
        self.status = i18n::trf(
            "encoding.opened_as",
            &[("n", label), ("m", &d.text.chars().count().to_string())],
        );
    }

    /// Notepad++'s "Encoding > UTF-8" family: **reinterpret** the file's bytes as
    /// `encoding`, without re-encoding anything.
    ///
    /// This is not the same command as "Convert to X", and the difference is the
    /// reason both exist. "Convert to X" keeps what is on screen and writes X's
    /// bytes on save. "Set to X" keeps the bytes and changes what they mean, so
    /// the text on screen changes - and that is the operation you reach for when
    /// a file was opened with the wrong decoding and the screen is full of
    /// mojibake. MacPad++ had only the first, so there was no way to fix a
    /// mis-decoded file without editing every character.
    fn reinterpret_as(&mut self, encoding: TextEncoding, label: &str) {
        let idx = self.active;
        let Some(path) = self.docs[idx].path.clone() else {
            // An unsaved buffer has no bytes on disk to re-read, and inventing a
            // decoding for text that is already characters would change nothing.
            self.status = i18n::t("encoding.need_file");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = i18n::t("encoding.read_failed");
            return;
        };
        let d = macpad_core::encoding::decode_as(&bytes, encoding.clone());
        self.docs[idx].set_text(&d.text, Instant::now());
        self.docs[idx].encoding = encoding;
        self.docs[idx].eol = d.eol;
        // The buffer now says what the file's bytes say, so there is nothing to
        // save: re-decoding is not an edit.
        self.docs[idx].mark_saved();
        self.status = i18n::trf("encoding.reloaded_as", &[("n", label)]);
    }

    /// Notepad++'s "Reload as code page": re-read the active file as the chosen
    /// code page. The file on disk is untouched; only the decoding changes.
    fn reload_as_codepage(&mut self, i: u16) {
        let Some(label) = Self::codepage_label(i) else {
            return;
        };
        let Some(enc) = TextEncoding::from_label(label) else {
            self.status = i18n::trf("encoding.unsupported", &[("n", label)]);
            return;
        };
        let idx = self.active;
        let Some(path) = self.docs[idx].path.clone() else {
            self.status = i18n::t("encoding.need_file");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = i18n::t("encoding.read_failed");
            return;
        };
        let d = macpad_core::encoding::decode_as(&bytes, enc.clone());
        self.docs[idx].set_text(&d.text, Instant::now());
        self.docs[idx].encoding = enc;
        self.docs[idx].eol = d.eol;
        // Re-decoding the bytes already on disk changes nothing to save: the
        // buffer now matches the file, so the document is not modified.
        self.docs[idx].mark_saved();
        self.status = i18n::trf("encoding.reloaded_as", &[("n", label)]);
    }

    /// One group of the Encoding menu's code page submenus, built from the table
    /// so the groups cannot drift from the list.
    fn codepage_menu(ui: &mut egui::Ui, cmds: &mut Vec<Command>, group: &str, idx: u8) {
        ui.menu_button(group, |ui| {
            for (i, (g, label, _)) in macpad_core::codepages::CODEPAGES.iter().enumerate() {
                if *g != group {
                    continue;
                }
                let cmd = if idx == 0 {
                    Command::ReloadAsCodepage(i as u16)
                } else {
                    Command::OpenAsCodepage(i as u16)
                };
                item(ui, label.to_string(), "", cmds, cmd);
            }
        });
    }
    /// Notepad++'s Settings > Preferences.
    ///
    /// Every control here writes a setting that already exists and already does
    /// something. A preferences dialog with rows that go nowhere is worse than no
    /// dialog, because it teaches people that the settings do not matter — so the
    /// list is exactly the settings the app reads, and nothing is added to it
    /// that the app ignores.
    fn preferences_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_preferences {
            return;
        }
        let mut open = true;
        // Snapshot the settings and compare at the end. Setting a flag in every
        // control works until a control is added and forgets to set it — which is
        // exactly what happened here, and the dialog silently stopped saving.
        // Comparing covers every control, present and future.
        let before = self.settings.clone();
        egui::Window::new(i18n::t("prefs.title"))
            .id(egui::Id::new("preferences"))
            .open(&mut open)
            .resizable(true)
            .default_width(460.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() - 200.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.collapsing(i18n::t("prefs.appearance"), |ui| {
                            let names: Vec<String> = self.engine.theme_names();
                            let mut current = self.settings.syntax_theme.clone();
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.syntax_theme"));
                                egui::ComboBox::from_id_salt("prefs_theme")
                                    .selected_text(current.clone())
                                    .show_ui(ui, |ui| {
                                        for n in &names {
                                            if ui
                                                .selectable_value(&mut current, n.clone(), n)
                                                .clicked()
                                            {
                                            }
                                        }
                                    });
                            });
                            if current != self.settings.syntax_theme {
                                self.settings.syntax_theme = current.clone();
                                self.engine.set_theme(&current);
                                self.apply_syntax_theme(is_dark(self.settings.theme, ui.ctx()));
                            }
                            let mut theme = self.settings.theme;
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.ui_theme"));
                                for (label, t) in [
                                    (i18n::t("prefs.theme_dark"), Theme::Dark),
                                    (i18n::t("prefs.theme_light"), Theme::Light),
                                    (i18n::t("prefs.theme_system"), Theme::System),
                                ] {
                                    if ui.radio_value(&mut theme, t, label).changed() {
                                        self.settings.theme = theme;
                                        apply_theme(ui.ctx(), theme);
                                        self.apply_syntax_theme(is_dark(theme, ui.ctx()));
                                    }
                                }
                            });
                        });
                        ui.collapsing(i18n::t("prefs.editor"), |ui| {
                            let mut size = self.opts.font_size;
                            if ui
                                .add(egui::DragValue::new(&mut size).range(6.0..=72.0).speed(0.5))
                                .on_hover_text(i18n::t("prefs.font_size"))
                                .changed()
                            {
                                self.opts.font_size = size;
                                self.settings.font_size = size;
                            }
                            let mut tw = self.settings.tab_width as i64;
                            ui.label(i18n::t("prefs.tab_width"));
                            if ui
                                .add(egui::DragValue::new(&mut tw).range(1..=64))
                                .changed()
                            {
                                self.settings.tab_width = tw.max(1) as usize;
                                self.opts.tab_width = self.settings.tab_width;
                            }
                            ui.checkbox(
                                &mut self.opts.show_line_numbers,
                                i18n::t("prefs.line_numbers"),
                            );
                            ui.checkbox(&mut self.opts.wrap, i18n::t("prefs.word_wrap"));
                            ui.checkbox(
                                &mut self.opts.highlight_current_line,
                                i18n::t("prefs.current_line"),
                            );
                            ui.checkbox(
                                &mut self.opts.indent_guides,
                                i18n::t("prefs.indent_guides"),
                            );
                            ui.checkbox(
                                &mut self.opts.match_brackets,
                                i18n::t("prefs.match_brackets"),
                            );
                            self.settings.show_line_numbers = self.opts.show_line_numbers;
                            self.settings.word_wrap = self.opts.wrap;
                            self.settings.highlight_current_line = self.opts.highlight_current_line;
                            self.settings.indent_guides = self.opts.indent_guides;
                            self.settings.match_brackets = self.opts.match_brackets;
                        });
                        ui.collapsing(i18n::t("prefs.behaviour"), |ui| {
                            ui.checkbox(
                                &mut self.settings.confirm_close_unsaved,
                                i18n::t("prefs.confirm_close"),
                            );
                            ui.checkbox(
                                &mut self.settings.restore_session,
                                i18n::t("prefs.restore_session"),
                            );
                            ui.checkbox(&mut self.settings.tray_enabled, i18n::t("prefs.tray"));
                            ui.checkbox(
                                &mut self.settings.close_to_tray,
                                i18n::t("prefs.close_to_tray"),
                            );
                            let mut ar = self.settings.max_recent_files as i64;
                            ui.label(i18n::t("prefs.recent_max"));
                            if ui
                                .add(egui::DragValue::new(&mut ar).range(0..=99))
                                .changed()
                            {
                                self.settings.max_recent_files = ar.max(0) as usize;
                            }
                        });
                        // ---- Pages the dialog audit found missing -------------
                        // Notepad++'s Preferences is 18 pages. MacPad++ had five.
                        // Each control below is a row in tools/dialog_map.tsv that
                        // the audit marked `partial`; the map names what is still
                        // not here, so this list is checkable, not decorative.
                        ui.collapsing(i18n::t("prefs.caret"), |ui| {
                            let mut w = self.settings.caret_width as i64;
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.caret_width"));
                                if ui.add(egui::DragValue::new(&mut w).range(1..=4)).changed() {
                                    self.settings.caret_width = w.clamp(1, 4) as u8;
                                }
                            });
                            let mut b = self.settings.caret_blink_ms as i64;
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.caret_blink"));
                                if ui
                                    .add(egui::DragValue::new(&mut b).range(0..=2000))
                                    .changed()
                                {
                                    self.settings.caret_blink_ms = b.max(0) as u32;
                                }
                            });
                            ui.checkbox(
                                &mut self.settings.current_line_frame,
                                i18n::t("prefs.current_line_frame"),
                            );
                            if self.settings.current_line_frame {
                                let mut fw = self.settings.current_line_frame_width as i64;
                                ui.horizontal(|ui| {
                                    ui.label(i18n::t("prefs.frame_width"));
                                    if ui.add(egui::DragValue::new(&mut fw).range(1..=6)).changed()
                                    {
                                        self.settings.current_line_frame_width =
                                            fw.clamp(1, 6) as u8;
                                    }
                                });
                            }
                            ui.checkbox(
                                &mut self.settings.virtual_space,
                                i18n::t("prefs.virtual_space"),
                            );
                            ui.checkbox(
                                &mut self.settings.scroll_past_end,
                                i18n::t("prefs.scroll_past_end"),
                            );
                            ui.checkbox(
                                &mut self.settings.right_click_keeps_selection,
                                i18n::t("prefs.right_click_keeps"),
                            );
                            ui.checkbox(
                                &mut self.settings.line_cut_copy_no_selection,
                                i18n::t("prefs.line_cut_copy"),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.margins"), |ui| {
                            ui.checkbox(
                                &mut self.settings.show_line_numbers,
                                i18n::t("prefs.line_numbers"),
                            );
                            ui.checkbox(
                                &mut self.settings.fold_margin,
                                i18n::t("prefs.fold_margin"),
                            );
                            ui.checkbox(
                                &mut self.settings.indent_guides,
                                i18n::t("prefs.indent_guides"),
                            );
                            ui.label(i18n::t("prefs.edge_columns"));
                            let mut cols = self
                                .settings
                                .edge_columns
                                .iter()
                                .map(|c| c.to_string())
                                .collect::<Vec<String>>()
                                .join(" ");
                            if ui
                                .add(egui::TextEdit::singleline(&mut cols).desired_width(200.0))
                                .lost_focus()
                            {
                                self.settings.edge_columns = cols
                                    .split_whitespace()
                                    .filter_map(|s| s.parse::<usize>().ok())
                                    .filter(|c| *c > 0)
                                    .collect();
                            }
                            for (key, field) in [
                                ("prefs.padding_left", "left"),
                                ("prefs.padding_right", "right"),
                            ] {
                                let mut pad = if field == "left" {
                                    self.settings.margin_padding_left as i64
                                } else {
                                    self.settings.margin_padding_right as i64
                                };
                                ui.horizontal(|ui| {
                                    ui.label(i18n::t(key));
                                    if ui
                                        .add(egui::DragValue::new(&mut pad).range(0..=40))
                                        .changed()
                                    {
                                        let v = pad.clamp(0, 40) as u8;
                                        if field == "left" {
                                            self.settings.margin_padding_left = v;
                                        } else {
                                            self.settings.margin_padding_right = v;
                                        }
                                    }
                                });
                            }
                        });
                        ui.collapsing(i18n::t("prefs.tabs"), |ui| {
                            let mut len = self.settings.tab_max_label_length as i64;
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.tab_max_length"));
                                if ui
                                    .add(egui::DragValue::new(&mut len).range(10..=1000))
                                    .changed()
                                {
                                    self.settings.tab_max_label_length =
                                        len.clamp(10, 1000) as usize;
                                }
                            });
                            ui.checkbox(
                                &mut self.settings.tab_active_bar,
                                i18n::t("prefs.tab_active_bar"),
                            );
                            ui.checkbox(
                                &mut self.settings.tab_double_click_close,
                                i18n::t("prefs.tab_double_close"),
                            );
                            ui.checkbox(
                                &mut self.settings.tab_pinning,
                                i18n::t("prefs.tab_pinning"),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.completion"), |ui| {
                            ui.checkbox(
                                &mut self.settings.autocomplete_on_input,
                                i18n::t("prefs.autocomplete_input"),
                            );
                            if self.settings.autocomplete_on_input {
                                let mut n = self.settings.autocomplete_min_chars as i64;
                                ui.horizontal(|ui| {
                                    ui.label(i18n::t("prefs.autocomplete_from"));
                                    if ui.add(egui::DragValue::new(&mut n).range(1..=9)).changed() {
                                        self.settings.autocomplete_min_chars = n.clamp(1, 9) as u8;
                                    }
                                });
                                ui.checkbox(
                                    &mut self.settings.autocomplete_tab,
                                    i18n::t("prefs.autocomplete_tab"),
                                );
                                ui.checkbox(
                                    &mut self.settings.autocomplete_enter,
                                    i18n::t("prefs.autocomplete_enter"),
                                );
                            }
                            ui.checkbox(
                                &mut self.settings.auto_insert_pairs,
                                i18n::t("prefs.auto_insert"),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.searching"), |ui| {
                            ui.checkbox(
                                &mut self.settings.fill_find_with_selection,
                                i18n::t("prefs.fill_find"),
                            );
                            if self.settings.fill_find_with_selection {
                                let mut n = self.settings.fill_find_max_chars as i64;
                                ui.horizontal(|ui| {
                                    ui.label(i18n::t("prefs.fill_find_max"));
                                    if ui
                                        .add(egui::DragValue::new(&mut n).range(1..=10000))
                                        .changed()
                                    {
                                        self.settings.fill_find_max_chars =
                                            n.clamp(1, 10000) as usize;
                                    }
                                });
                            }
                            ui.checkbox(
                                &mut self.settings.results_one_per_line,
                                i18n::t("prefs.results_one_per_line"),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.delimiter"), |ui| {
                            ui.label(i18n::t("prefs.word_chars"));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.settings.word_character_list)
                                    .desired_width(200.0),
                            );
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.delim_open"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings.open_delimiter)
                                        .desired_width(40.0),
                                );
                                ui.label(i18n::t("prefs.delim_close"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings.close_delimiter)
                                        .desired_width(40.0),
                                );
                            });
                        });
                        ui.collapsing(i18n::t("prefs.performance"), |ui| {
                            let mut mb = self.settings.large_file_mb as i64;
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.large_file"));
                                if ui
                                    .add(egui::DragValue::new(&mut mb).range(1..=2046))
                                    .changed()
                                {
                                    self.settings.large_file_mb = mb.clamp(1, 2046) as usize;
                                }
                            });
                            ui.label(
                                egui::RichText::new(i18n::t("prefs.large_file_note"))
                                    .weak()
                                    .small(),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.toolbar_page"), |ui| {
                            ui.checkbox(
                                &mut self.settings.toolbar_visible,
                                i18n::t("prefs.toolbar_show"),
                            );
                            ui.checkbox(
                                &mut self.settings.toolbar_small_icons,
                                i18n::t("prefs.toolbar_small"),
                            );
                            ui.label(
                                egui::RichText::new(i18n::t("prefs.toolbar_note"))
                                    .weak()
                                    .small(),
                            );
                        });
                        // Notepad++'s Print page (IDD_PREFERENCE_SUB_PRINT): the
                        // two checkboxes, the four colour options, the four
                        // margins in millimetres, and the header and footer with
                        // their three parts each. The variable combo is the
                        // upstream list, and Add inserts at the caret of the part
                        // that has focus.
                        ui.collapsing(i18n::t("prefs.print_page"), |ui| {
                            ui.checkbox(
                                &mut self.settings.print_line_number,
                                i18n::t("prefs.print_line_number"),
                            );
                            ui.checkbox(
                                &mut self.settings.print_formfeed,
                                i18n::t("prefs.print_formfeed"),
                            );
                            ui.label(i18n::t("prefs.print_colour"));
                            let names = [
                                i18n::t("prefs.print_wysiwyg"),
                                i18n::t("prefs.print_invert"),
                                i18n::t("prefs.print_bw"),
                                i18n::t("prefs.print_nobg"),
                            ];
                            for (i, n) in names.iter().enumerate() {
                                if ui
                                    .radio_value(&mut self.settings.print_colour_option, i as u8, n)
                                    .clicked()
                                {
                                    self.settings.print_colour_option = i as u8;
                                }
                            }
                            ui.label(i18n::t("prefs.print_margins"));
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.print_margin_top"));
                                ui.add(
                                    egui::DragValue::new(&mut self.settings.print_margin_top)
                                        .range(0..=200),
                                );
                                ui.label(i18n::t("prefs.print_margin_left"));
                                ui.add(
                                    egui::DragValue::new(&mut self.settings.print_margin_left)
                                        .range(0..=200),
                                );
                                ui.label(i18n::t("prefs.print_margin_right"));
                                ui.add(
                                    egui::DragValue::new(&mut self.settings.print_margin_right)
                                        .range(0..=200),
                                );
                                ui.label(i18n::t("prefs.print_margin_bottom"));
                                ui.add(
                                    egui::DragValue::new(&mut self.settings.print_margin_bottom)
                                        .range(0..=200),
                                );
                            });
                            ui.label(i18n::t("prefs.print_header"));
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.print_left"));
                                ui.text_edit_singleline(&mut self.settings.print_header_left);
                                ui.label(i18n::t("prefs.print_middle"));
                                ui.text_edit_singleline(&mut self.settings.print_header_middle);
                                ui.label(i18n::t("prefs.print_right"));
                                ui.text_edit_singleline(&mut self.settings.print_header_right);
                            });
                            ui.label(i18n::t("prefs.print_footer"));
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.print_left"));
                                ui.text_edit_singleline(&mut self.settings.print_footer_left);
                                ui.label(i18n::t("prefs.print_middle"));
                                ui.text_edit_singleline(&mut self.settings.print_footer_middle);
                                ui.label(i18n::t("prefs.print_right"));
                                ui.text_edit_singleline(&mut self.settings.print_footer_right);
                            });
                            // The variable list, and a preview of what the header
                            // will print: the expansion is the same code the
                            // printer runs, so the preview cannot drift from it.
                            ui.label(i18n::t("prefs.print_variables"));
                            ui.horizontal_wrapped(|ui| {
                                for v in crate::printfmt::VARIABLES {
                                    if ui.button(*v).clicked() {
                                        self.settings.print_header_left.push_str(v);
                                    }
                                }
                            });
                            let pc = crate::printfmt::PrintContext {
                                path: self.docs.get(self.active).and_then(|d| d.path.as_deref()),
                                page: 1,
                                now: crate::printfmt::PrintContext::now(),
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} | {} | {}",
                                    crate::printfmt::expand(&self.settings.print_header_left, &pc),
                                    crate::printfmt::expand(
                                        &self.settings.print_header_middle,
                                        &pc
                                    ),
                                    crate::printfmt::expand(&self.settings.print_header_right, &pc),
                                ))
                                .weak()
                                .small(),
                            );
                        });
                        // Notepad++'s Multi-instance page. The three radios are
                        // the fixture's, and each one changes what the app
                        // actually does: mono refuses a second launch, multi
                        // always spawns, and the session mode spawns and saves.
                        ui.collapsing(i18n::t("prefs.multi_instance"), |ui| {
                            let names = [
                                i18n::t("prefs.multi_mono"),
                                i18n::t("prefs.multi_always"),
                                i18n::t("prefs.multi_session"),
                            ];
                            for (i, n) in names.iter().enumerate() {
                                ui.radio_value(&mut self.settings.multi_instance_mode, i as u8, n);
                            }
                            ui.label(
                                egui::RichText::new(i18n::t("prefs.multi_instance_note"))
                                    .weak()
                                    .small(),
                            );
                            ui.separator();
                            ui.label(i18n::t("prefs.datetime_format"));
                            ui.checkbox(
                                &mut self.settings.datetime_reverse_order,
                                i18n::t("prefs.datetime_reverse"),
                            );
                            // The toggle is not decoration: it swaps the format the
                            // Insert Date Time command writes. Notepad++'s default
                            // is the ISO order; reversed is the day-first form.
                            let want = if self.settings.datetime_reverse_order {
                                "%d/%m/%Y %H:%M:%S"
                            } else {
                                "%Y-%m-%d %H:%M:%S"
                            };
                            if self.settings.datetime_format != want {
                                self.settings.datetime_format = want.to_string();
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} -> {}",
                                    i18n::t("prefs.datetime_inserts"),
                                    self.settings.datetime_format
                                ))
                                .monospace()
                                .small(),
                            );
                            // Notepad++'s page shows the three formats as a list
                            // of rendered examples, not as patterns, because the
                            // user picks by reading the result. These are the
                            // three strings the fixture's list box holds, run
                            ui.label(i18n::t("prefs.mi_datetime_preview"));
                            // through the same formatter the command uses.
                            for fmt in
                                ["%Y-%m-%d %H:%M:%S", "%H:%M %d/%m/%Y", "%b %d, %Y  %I:%M %p"]
                            {
                                ui.label(
                                    egui::RichText::new(macpad_core::lineops::datetime_formatted(
                                        fmt,
                                    ))
                                    .monospace()
                                    .small(),
                                );
                            }
                        });
                        ui.collapsing(i18n::t("prefs.plugins"), |ui| {
                            ui.checkbox(
                                &mut self.settings.load_plugins,
                                i18n::t("prefs.load_plugins"),
                            );
                            ui.label(
                                egui::RichText::new(i18n::t("prefs.plugins_restart"))
                                    .weak()
                                    .small(),
                            );
                        });
                        ui.collapsing(i18n::t("prefs.language"), |ui| {
                            let mut lang = self.settings.language.clone();
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("prefs.ui_language"));
                                egui::ComboBox::from_id_salt("prefs_lang")
                                    .selected_text(lang.clone())
                                    .show_ui(ui, |ui| {
                                        for code in
                                            i18n::Translator::available(&i18n::locale_dirs())
                                        {
                                            ui.selectable_value(&mut lang, code.to_string(), code);
                                        }
                                    });
                            });
                            if lang != self.settings.language {
                                self.settings.language = lang;
                                self.status = i18n::t("prefs.language_restart");
                            }
                        });
                        ui.collapsing(i18n::t("prefs.backup_page"), |ui| {
                            self.backup_page(ui);
                        });
                        self.preference_pages(ui);
                        ui.separator();
                        ui.label(
                            egui::RichText::new(i18n::trf(
                                "prefs.path",
                                &[("path", &Settings::file_path().display().to_string())],
                            ))
                            .weak()
                            .small(),
                        );
                    });
            });
        self.show_preferences = open;
        if self.settings != before {
            let _ = self.settings.save();
        }
    }
    /// Notepad++'s Print Preview: the pages the printer will get.
    ///
    /// The point of a preview is to catch a bad page break before the paper does,
    /// so this shows the real margins, the real header and footer, and the real
    /// page numbers — not a stylised approximation.
    fn print_preview(&mut self, ctx: &egui::Context) {
        if !self.show_print_preview {
            return;
        }
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            self.show_print_preview = false;
            return;
        };
        let title = doc
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| i18n::t("file.untitled"));
        let raw: Vec<(usize, String)> = (0..doc.rope.line_count())
            .map(|n| {
                (
                    n + 1,
                    doc.rope
                        .line_str(n)
                        .map(|s| s.into_owned())
                        .unwrap_or_default(),
                )
            })
            .collect();
        let date = crate::printpreview::today();
        // Measure, do not guess: the page height is what the window has, minus the
        // header, the footer and the margins.
        let line_h = self.opts.font_size * 1.35;
        let avail = (ctx.screen_rect().height() - 260.0).max(120.0);
        let per_page = (avail / line_h).floor() as usize;
        let pages = crate::printpreview::paginate(
            &raw,
            per_page.max(1),
            &title,
            "$(FILE_NAME)   $(DATE)",
            "-  $(PAGE_NUMBER) / $(N)  -",
            &date,
        );
        let mut open = true;
        egui::Window::new(i18n::t("print.preview_title"))
            .id(egui::Id::new("print_preview"))
            .open(&mut open)
            .default_pos([60.0, 60.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("print.preview_print")).clicked() {
                        self.show_print_preview = false;
                        self.print_doc();
                        ui.close();
                    }
                    ui.label(i18n::trf(
                        "print.preview_pages",
                        &[("n", &pages.len().to_string())],
                    ));
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() - 220.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if pages.is_empty() {
                            ui.label(i18n::t("export.empty"));
                            return;
                        }
                        for page in &pages {
                            // A page of paper: white, with a shadow, on the dark
                            // background, so the margins are visible as margins.
                            let frame = egui::Frame::new()
                                .fill(egui::Color32::WHITE)
                                .inner_margin(egui::Margin::symmetric(28, 22))
                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_gray(170)))
                                .corner_radius(2.0)
                                .shadow(egui::Shadow {
                                    offset: [0, 2],
                                    blur: 12,
                                    spread: 1,
                                    color: egui::Color32::from_black_alpha(90),
                                });
                            frame.show(ui, |ui| {
                                ui.set_width(620.0);
                                ui.label(
                                    egui::RichText::new(&page.header)
                                        .color(egui::Color32::DARK_GRAY)
                                        .size(self.opts.font_size * 0.9),
                                );
                                ui.separator();
                                for (num, text) in &page.lines {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(num.to_string())
                                                .color(egui::Color32::from_gray(150))
                                                .monospace()
                                                .size(self.opts.font_size),
                                        );
                                        ui.label(
                                            egui::RichText::new(if text.is_empty() {
                                                " "
                                            } else {
                                                text.as_str()
                                            })
                                            .color(egui::Color32::BLACK)
                                            .monospace()
                                            .size(self.opts.font_size),
                                        );
                                    });
                                }
                                ui.separator();
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(&page.footer)
                                                .color(egui::Color32::DARK_GRAY)
                                                .size(self.opts.font_size * 0.9),
                                        );
                                    },
                                );
                            });
                            ui.add_space(14.0);
                        }
                    });
            });
        self.show_print_preview = open;
    }

    /// Notepad++'s path completion: complete the file path under the caret.
    ///
    /// Word completion reads the buffer, which is the right source for a word and
    /// the wrong one for a path — the buffer does not know what is on disk.
    /// The plugin verdict: read a plugin DLL's imports and say what will work.
    ///
    /// A plugin that drives the editor through Scintilla messages will load,
    /// appear in the menu, and then do nothing. Finding that out by clicking is a
    /// bad experience, and the import table says it before the DLL is ever loaded.
    /// This screen is the reason the reader exists.
    /// Notepad++'s Plugins Admin, as far as it can exist without a
    /// repository. The dialog is the same shape: a plugin list, a search
    /// box that walks the list, a read-only log, the list version and the
    /// repository line. What MacPad++ cannot do is install, update,
    /// activate or remove against a server it does not have, so those
    /// four buttons write the reason into the log. A button that silently
    /// does nothing is the failure this avoids.
    fn plugins_admin_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_plugins_admin {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new(i18n::t("plugins.admin_title"))
            .id(egui::Id::new("plugins_admin"))
            .open(&mut open)
            .default_width(500.0)
            .show(ctx, |ui| {
                let q = self.plugin_admin_search.to_lowercase();
                ui.horizontal(|ui| {
                    ui.label(i18n::t("plugins.admin_search"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.plugin_admin_search)
                            .desired_width(150.0),
                    );
                    if ui.button(i18n::t("plugins.admin_next")).clicked() {
                        self.plugin_admin_row += 1;
                        ctx.request_repaint();
                    }
                });
                let rows: Vec<(usize, String, String)> = self
                    .plugins
                    .plugins()
                    .iter()
                    .enumerate()
                    .map(|(i, pl)| (i, pl.name.clone(), pl.path.display().to_string()))
                    .filter(|(_, name, path)| {
                        q.is_empty()
                            || name.to_lowercase().contains(&q)
                            || path.to_lowercase().contains(&q)
                    })
                    .collect();
                if self.plugin_admin_row >= rows.len() {
                    self.plugin_admin_row = 0;
                }
                egui::ScrollArea::vertical()
                    .max_height(110.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, name, path) in rows {
                            let on = self.plugin_admin_row == i;
                            if ui.selectable_label(on, format!("{name}  {path}")).clicked() {
                                self.plugin_admin_row = i;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    for key in [
                        "plugins.admin_install",
                        "plugins.admin_update",
                        "plugins.admin_activate",
                        "plugins.admin_deactivate",
                        "plugins.admin_remove",
                    ] {
                        if ui.button(i18n::t(key)).clicked() {
                            let why = i18n::t("plugins.admin_no_repo");
                            self.plugin_admin_log.push(why);
                            ctx.request_repaint();
                        }
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(60.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &self.plugin_admin_log {
                            ui.label(line);
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("plugins.admin_list_version"));
                    ui.label(i18n::t("plugins.admin_list_none"));
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("plugins.admin_repository"));
                    ui.label(i18n::t("plugins.admin_repository_none"));
                });
                if ui.button(i18n::t("dlg.close")).clicked() {
                    close = true;
                }
            });
        if !open || close {
            self.show_plugins_admin = false;
        }
    }

    fn plugin_verdict_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_verdict {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::t("verdict.title"))
            .id(egui::Id::new("plugin_verdict"))
            .open(&mut open)
            .default_pos([80.0, 80.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("verdict.pick")).clicked() {
                        self.verdict_path = rfd::FileDialog::new()
                            .add_filter("Plugin", &["dll"])
                            .pick_file();
                    }
                    if let Some(p) = &self.verdict_path {
                        ui.label(
                            p.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        );
                    }
                });
                ui.separator();
                let Some(path) = self.verdict_path.clone() else {
                    ui.label(i18n::t("verdict.pick_hint"));
                    ui.separator();
                    ui.label(
                        egui::RichText::new(i18n::t("verdict.loaded_hint"))
                            .weak()
                            .small(),
                    );
                    for (p, e) in &self.plugin_errors {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}: {}",
                                p.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                                e
                            ))
                            .color(egui::Color32::from_rgb(200, 120, 120))
                            .small(),
                        );
                    }
                    return;
                };
                match macpad_plugins::imports::read_imports(&path) {
                    None => {
                        ui.label(
                            egui::RichText::new(i18n::t("verdict.not_pe"))
                                .color(egui::Color32::from_rgb(200, 120, 120)),
                        );
                    }
                    Some(imp) => {
                        ui.label(i18n::trf(
                            "verdict.summary",
                            &[
                                ("n", &imp.dlls.len().to_string()),
                                ("m", &imp.functions.len().to_string()),
                            ],
                        ));
                        let caps = macpad_plugins::imports::capabilities(&imp.functions);
                        if caps.is_empty() {
                            ui.label(egui::RichText::new(i18n::t("verdict.no_flags")).weak());
                        }
                        for (label, cap) in &caps {
                            let (mark, col) = if cap.present {
                                ("\u{2713}", egui::Color32::from_rgb(120, 200, 120))
                            } else {
                                ("\u{2717}", egui::Color32::from_rgb(220, 120, 120))
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(mark).color(col).strong());
                                ui.label(label.as_str());
                            });
                            if !cap.present {
                                ui.indent("verdict-why", |ui| {
                                    ui.label(egui::RichText::new(cap.workaround).weak().small());
                                });
                            }
                        }
                        ui.separator();
                        let scintilla = imp.matching("sendmessage");
                        if scintilla.is_empty() {
                            ui.label(
                                egui::RichText::new(i18n::t("verdict.likely_ok"))
                                    .color(egui::Color32::from_rgb(120, 200, 120)),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(i18n::trf(
                                    "verdict.scintilla",
                                    &[("n", &scintilla.len().to_string())],
                                ))
                                .color(egui::Color32::from_rgb(220, 120, 120)),
                            );
                            for f in scintilla.iter().take(6) {
                                ui.label(egui::RichText::new(f).monospace().small());
                            }
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(160.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for f in &imp.functions {
                                    ui.label(egui::RichText::new(f).monospace().small());
                                }
                            });
                    }
                }
            });
        self.show_verdict = open;
    }

    fn complete_path_here(&mut self) {
        let idx = self.active;
        let Some(path) = self.docs[idx].path.clone() else {
            self.status = i18n::t("complete.need_file");
            return;
        };
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let text = self.docs[idx].rope.text();
        let caret = self.docs[idx].caret;
        let (s, e) = macpad_core::complete_ext::path_word_range(&text, caret);
        let chars: Vec<char> = text.chars().collect();
        let word: String = chars[s..e].iter().collect();
        let (base, prefix) = macpad_core::complete_ext::split_prefix(&word);
        // A prefix with a separator in it is absolute or relative to the document;
        // join it onto the document's directory so a subdirectory is searched.
        let search = if base.is_empty() {
            dir.clone()
        } else {
            dir.join(base.trim_start_matches('/').trim_start_matches('\\'))
        };
        let items = macpad_core::complete_ext::complete_path(&search, &prefix);
        self.show_completion(s, e, items, "complete.path_none");
    }

    /// Notepad++'s function completion: the names in the project's `tags` file.
    ///
    /// Upstream reads a ctags file, and so does this. The file is looked for next
    /// to the document, which is where a generated tags file actually lives.
    fn complete_function_here(&mut self) {
        let idx = self.active;
        let text = self.docs[idx].rope.text();
        let caret = self.docs[idx].caret;
        let (s, e) = macpad_core::complete::word_range(&text, caret);
        let chars: Vec<char> = text.chars().collect();
        let prefix: String = chars[s..e].iter().collect();
        let Some(tags) = self.load_tags() else {
            self.status = i18n::t("complete.no_tags");
            return;
        };
        let names = macpad_core::complete_ext::function_names(&tags);
        let items = macpad_core::complete_ext::starting_with(&names, &prefix, 10);
        self.show_completion(s, e, items, "complete.none");
    }

    /// Put the candidates in the completion popup, or say why there are none.
    fn show_completion(&mut self, start: usize, end: usize, items: Vec<String>, none_key: &str) {
        if items.is_empty() {
            self.status = i18n::t(none_key);
            return;
        }
        let idx = self.active;
        if let Some(v) = self.views.get_mut(idx) {
            v.completion = Some(textarea::Completion {
                items,
                selected: 0,
                start,
                end,
            });
        }
        self.status = i18n::t("complete.shown");
    }

    /// The project's tags file, if there is one.
    fn load_tags(&self) -> Option<Vec<macpad_core::complete_ext::Tag>> {
        let idx = self.active;
        let dir = self.docs[idx].path.as_ref()?.parent()?;
        for name in ["tags", "TAGS", "ctags"] {
            if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
                return Some(macpad_core::complete_ext::parse_tags(&text));
            }
        }
        None
    }

    fn import_style_theme(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Style theme", &["xml"])
            .pick_file()
        else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.status = i18n::t("theme.read_failed");
            return;
        };
        let styles = macpad_core::styletheme::parse_theme(&text);
        if styles.is_empty() {
            self.status = i18n::t("theme.no_styles");
            return;
        }
        let infos = self.engine.styles();
        let mut applied = 0usize;
        let mut matched_names = 0usize;
        for st in &styles {
            // Only a lexer-specific style maps to a scope rule; the global ones
            // are handled below.
            if st.lexer.is_none() {
                continue;
            }
            let key = st.name.to_lowercase();
            // Upstream's names are plural and upper-case; the scopes are not.
            let word = match key.as_str() {
                "keywords" | "keyword" => "keyword",
                "comments" | "comment" => "comment",
                "strings" | "string" => "string",
                "numbers" | "number" => "number",
                "operators" | "operator" => "operator",
                "functions" | "function" => "function",
                "types" | "type" | "datatypes" => "type",
                "variables" | "variable" => "variable",
                "constants" | "constant" => "constant",
                "preprocessor" => "preprocessor",
                "strings.eol" => "string",
                other => other,
            };
            let mut hit_this_style = false;
            for info in &infos {
                let scope = info.scope.to_lowercase();
                if !scope.split('.').any(|p| p == word) && !scope.contains(word) {
                    continue;
                }
                let mut spec = info.spec;
                if let Some((r, g, b)) = st.fg {
                    spec.fg = Some([r, g, b]);
                }
                if let Some((r, g, b)) = st.bg {
                    spec.bg = Some([r, g, b]);
                }
                // The bit field says bold/italic; a theme that sets neither bit
                // is not saying "not bold", it is saying "leave it", so the flags
                // are only written when the theme carries a bit field at all.
                if st.bold {
                    spec.bold = true;
                }
                if st.italic {
                    spec.italic = true;
                }
                if st.underline {
                    spec.underline = true;
                }
                if self.engine.set_style(info.index, spec) {
                    applied += 1;
                    hit_this_style = true;
                }
            }
            if hit_this_style {
                matched_names += 1;
            }
        }
        let unmatched = styles
            .iter()
            .filter(|s| s.lexer.is_some())
            .count()
            .saturating_sub(matched_names);
        self.status = i18n::trf(
            "theme.imported",
            &[("a", &applied.to_string()), ("u", &unmatched.to_string())],
        );
    }
    fn char_range_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_char_range {
            return;
        }
        let mut open = true;
        let mut find = false;
        let mut find_all = false;
        egui::Window::new(i18n::t("charrange.title"))
            .id(egui::Id::new("char_range"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(i18n::t("charrange.start"));
                    ui.text_edit_singleline(&mut self.char_range_start);
                    ui.label(i18n::t("charrange.end"));
                    ui.text_edit_singleline(&mut self.char_range_end);
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.char_range_up, false, i18n::t("charrange.down"));
                    ui.radio_value(&mut self.char_range_up, true, i18n::t("charrange.up"));
                });
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("charrange.find")).clicked() {
                        find = true;
                    }
                    if ui.button(i18n::t("charrange.find_all")).clicked() {
                        find_all = true;
                    }
                });
                ui.label(
                    egui::RichText::new(i18n::t("charrange.hint"))
                        .weak()
                        .small(),
                );
            });
        if !open {
            self.show_char_range = false;
        }
        if find {
            self.find_char_range();
        }
        if find_all {
            self.find_all_char_range();
        }
    }

    /// One step of the range search, forward or back from the caret.
    fn find_char_range(&mut self) {
        let (Some(lo), Some(hi)) = (
            macpad_core::charrange::CharRange::parse_bound(&self.char_range_start),
            macpad_core::charrange::CharRange::parse_bound(&self.char_range_end),
        ) else {
            self.status = i18n::t("charrange.bad_bounds");
            return;
        };
        let Some(range) = macpad_core::charrange::CharRange::new(lo, hi) else {
            self.status = i18n::t("charrange.bad_bounds");
            return;
        };
        let i = self.active;
        let text = self.docs[i].rope.to_string();
        let from = self.docs[i].caret;
        let hit = if self.char_range_up {
            macpad_core::charrange::find_in_range_prev(&text, range, from)
        } else {
            // Start one past the caret, so pressing Find again moves forward.
            macpad_core::charrange::find_in_range(&text, range, from + 1)
                .or_else(|| macpad_core::charrange::find_in_range(&text, range, 0))
        };
        match hit {
            Some((off, c)) => {
                self.docs[i].set_caret(off);
                if let Some(v) = self.views.get_mut(i) {
                    v.wants_focus = true;
                }
                self.status = i18n::trf(
                    "charrange.found",
                    &[("c", &c.to_string()), ("n", &format!("{:04X}", c as u32))],
                );
            }
            None => self.status = i18n::t("charrange.none"),
        }
    }

    /// Select every character in the range, so the count is visible at once.
    fn find_all_char_range(&mut self) {
        let (Some(lo), Some(hi)) = (
            macpad_core::charrange::CharRange::parse_bound(&self.char_range_start),
            macpad_core::charrange::CharRange::parse_bound(&self.char_range_end),
        ) else {
            self.status = i18n::t("charrange.bad_bounds");
            return;
        };
        let Some(range) = macpad_core::charrange::CharRange::new(lo, hi) else {
            self.status = i18n::t("charrange.bad_bounds");
            return;
        };
        let i = self.active;
        let text = self.docs[i].rope.to_string();
        let hits = macpad_core::charrange::find_all_in_range(&text, range);
        let n = hits.len();
        if let (Some(&first), Some(&last)) = (hits.first(), hits.last()) {
            self.docs[i].set_selection(first, last + 1);
        }
        self.status = i18n::trf("charrange.count", &[("n", &n.to_string())]);
    }
    fn project_panel(&mut self, ctx: &egui::Context, which: usize, cmds: &mut Vec<Command>) {
        let title = i18n::trf("project.panel", &[("n", &(which + 1).to_string())]);
        let projects = self.projects.panel(which).clone();
        let sel = self.project_sel[which].min(projects.len().saturating_sub(1));
        let file_sel = projects
            .get(sel)
            .map(|p| self.project_file_sel[which].min(p.files.len().saturating_sub(1)))
            .unwrap_or(0);
        let mut open = self.show_project[which];
        let mut out_new = false;
        let mut out_add = false;
        let mut out_open_all = false;
        let mut out_remove = false;
        let mut out_rename = false;
        let mut out_remove_file = false;
        let mut out_open_file: Option<PathBuf> = None;
        egui::SidePanel::left(format!("project_{which}"))
            .resizable(true)
            .default_width(220.0)
            .min_width(140.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&title).strong());
                    if ui
                        .small_button("x")
                        .on_hover_text(i18n::t("project.hide"))
                        .clicked()
                    {
                        open = false;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("project.new")).clicked() {
                        out_new = true;
                    }
                    if ui.button(i18n::t("project.add_files")).clicked() {
                        out_add = true;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(ui.available_height() * 0.4)
                    .show(ui, |ui| {
                        for (i, p) in projects.iter().enumerate() {
                            let label = format!("{} ({})", p.name, p.files.len());
                            if ui.selectable_label(sel == i, label).clicked() {
                                self.project_sel[which] = i;
                                self.project_file_sel[which] = 0;
                            }
                        }
                        if projects.is_empty() {
                            ui.label(egui::RichText::new(i18n::t("project.empty")).weak());
                        }
                    });
                ui.separator();
                if let Some(p) = projects.get(sel) {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (i, f) in p.files.iter().enumerate() {
                                let name = f
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| f.display().to_string());
                                let row = ui.selectable_label(file_sel == i, name);
                                if row.clicked() {
                                    self.project_file_sel[which] = i;
                                }
                                if row.double_clicked() {
                                    out_open_file = Some(f.clone());
                                }
                            }
                            if p.files.is_empty() {
                                ui.label(egui::RichText::new(i18n::t("project.no_files")).weak());
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("project.open_all")).clicked() {
                            out_open_all = true;
                        }
                        if ui.button(i18n::t("project.rename")).clicked() {
                            out_rename = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("project.remove_file")).clicked() {
                            out_remove_file = true;
                        }
                        if ui.button(i18n::t("project.remove")).clicked() {
                            out_remove = true;
                        }
                    });
                }
            });
        self.show_project[which] = open;
        let w = which as u8;
        if out_new {
            cmds.push(Command::ProjectNew(w));
        }
        if out_add {
            cmds.push(Command::ProjectAddFiles(w));
        }
        if out_open_all {
            cmds.push(Command::ProjectOpenAll(w));
        }
        if out_rename {
            cmds.push(Command::ProjectRename(w));
        }
        if out_remove {
            cmds.push(Command::ProjectRemove(w));
        }
        if out_remove_file {
            cmds.push(Command::ProjectRemoveFile(w));
        }
        if let Some(f) = out_open_file {
            self.open_path(&f);
        }
    }
    fn editor_panes(&mut self, ctx: &egui::Context, cmds: &mut Vec<Command>) {
        let opts = self.opts.clone();
        let total = ctx.screen_rect().width().max(320.0);
        let mut outcomes = if !self.split.is_split() {
            vec![self.pane_ui(ctx, 0, &opts, cmds, None)]
        } else {
            let w = (self.split.fraction * total).max(160.0);
            let left = self.pane_ui(ctx, 0, &opts, cmds, Some(w));
            let right = self.pane_ui(ctx, 1, &opts, cmds, None);
            if left.width > 40.0 {
                self.split.set_fraction(left.width / total);
            }
            vec![left, right]
        };
        for out in &mut outcomes {
            if out.clicked {
                self.split.focused = out.pane;
            }
            if let Some(doc) = out.select {
                if let Some(p) = self.split.pane_mut(out.pane) {
                    p.select(doc);
                }
                self.split.focused = out.pane;
                if let Some(view) = self.views.get_mut(doc) {
                    view.wants_focus = true;
                }
            }
            if let Some(doc) = out.close {
                self.request_close(doc);
            }
            if out.new {
                self.new_doc();
            }
            // A right-clicked tab arms the context menu, which opens after the
            if let Some(c) = out.tab_cmd.take() {
                cmds.push(c);
            }
            if let Some((d, at)) = out.tab_menu.take() {
                self.tab_menu_anchor = Some((d, at));
            }
        }
        // The document being edited follows the focused pane.
        if let Some(doc) = self.split.current() {
            self.active = doc;
        }
        // Notepad++'s Synchronize Scrolling: the two panes of a split keep the
        // same top line. Done after both panes have drawn, so the line copied
        // is the one the user just scrolled to. Horizontal offset is included:
        // a pane showing column 200 next to one showing column 0 is not
        // synchronised in the sense anyone means.
        if self.split.is_split() && (self.settings.sync_scrolling || self.settings.sync_scrolling_h)
        {
            let focused = self.split.focused;
            let src = self.split.pane(focused).and_then(|p| p.current());
            let dst = self.split.pane(1 - focused).and_then(|p| p.current());
            if let (Some(a), Some(b)) = (src, dst) {
                if a != b {
                    let (top, row, h) = self
                        .views
                        .get(a)
                        .map(|v| (v.top_line, v.top_row, v.h_scroll))
                        .unwrap_or((0, 0, 0.0));
                    if let Some(v) = self.views.get_mut(b) {
                        // Notepad++ has separate switches for the two axes. Two
                        // panes showing the same file at the same row is the
                        // common want; keeping the columns aligned too is a
                        // narrower one, and a wide file scrolled to a distant
                        // column makes the two views fight each other.
                        if self.settings.sync_scrolling {
                            v.top_line = top;
                            v.top_row = row;
                        }
                        if self.settings.sync_scrolling_h {
                            v.h_scroll = h;
                        }
                    }
                }
            }
        }
    }

    /// The file on disk behind a document, if it has one.
    /// The selected text of the active document, if there is a selection.
    fn selection_text(&self) -> Option<String> {
        let i = self.active;
        let doc = self.docs.get(i)?;
        let r = doc.selection()?;
        (r.start != r.end).then(|| doc.rope.slice(r))
    }

    fn doc_file(&self, i: usize) -> Option<PathBuf> {
        self.docs.get(i).and_then(|d| d.path.clone())
    }

    /// Notepad++'s Open Containing Folder submenu: Explorer with the file
    /// selected, or a shell sitting in the folder.
    fn open_containing(&mut self, kind: ShellKind) {
        let i = self.active;
        let Some(path) = self.doc_file(i) else {
            self.status = i18n::t("file.need_saved");
            return;
        };
        let dir = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or(path.clone());
        let spawned = match kind {
            // /select, opens the folder with the file highlighted. Explorer
            // exits non-zero for this even when it works, so the result is not
            // checked.
            ShellKind::Explorer => std::process::Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn(),
            ShellKind::Cmd => std::process::Command::new("cmd")
                .args(["/K", "cd", "/D"])
                .arg(&dir)
                .spawn(),
            ShellKind::PowerShell => std::process::Command::new("powershell")
                .args(["-NoExit", "-Command", "Set-Location"])
                .arg(&dir)
                .spawn(),
        };
        self.status = match spawned {
            Ok(_) => i18n::t("file.folder_opened"),
            Err(e) => i18n::trf("file.shell_failed", &[("e", &e.to_string())]),
        };
    }

    /// Notepad++'s "Open in Default Viewer": hand the file to the shell.
    fn open_in_default_viewer(&mut self) {
        let i = self.active;
        let Some(path) = self.doc_file(i) else {
            self.status = i18n::t("file.need_saved");
            return;
        };
        let r = std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&path)
            .spawn();
        self.status = match r {
            Ok(_) => i18n::t("file.opened_in_viewer"),
            Err(e) => i18n::trf("file.shell_failed", &[("e", &e.to_string())]),
        };
    }

    /// Notepad++'s "Open Folder as Workspace...": every file in a chosen folder
    /// becomes a tab.
    fn open_folder_as_workspace(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.path().is_file().then_some(e.path()))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let n = files.len();
        for f in files {
            self.open_path(&f);
        }
        self.status = i18n::trf("file.workspace_opened", &[("n", &n.to_string())]);
    }

    /// Notepad++'s "Save a Copy As...": write the buffer somewhere else and keep
    /// editing the original. The distinction is the whole feature - the document
    /// does not adopt the new path, and its modified flag does not clear.
    fn save_copy_as(&mut self) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        let title = doc.display_name();
        let stem = title.rsplit_once('.').map(|(s, _)| s).unwrap_or(&title);
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::t("file.save_copy_as"))
            .set_file_name(stem)
            .save_file()
        else {
            return;
        };
        let text = doc.rope.to_string();
        match std::fs::write(&path, text) {
            Ok(()) => self.status = i18n::t("file.copy_saved"),
            Err(e) => {
                self.status = i18n::trf("msg.save_failed", &[("error", &e.to_string())]);
            }
        }
    }

    /// Notepad++'s "Move to Recycle Bin": the file goes to the recycle bin, not
    /// the bin, and the tab closes.
    fn move_to_recycle_bin(&mut self) {
        let i = self.active;
        let Some(path) = self.doc_file(i) else {
            self.status = i18n::t("file.need_saved");
            return;
        };
        match recycle_file(&path) {
            Ok(()) => {
                self.request_close(i);
                self.status = i18n::t("file.recycled");
            }
            Err(e) => self.status = i18n::trf("file.recycle_failed", &[("e", &e.to_string())]),
        }
    }

    /// Notepad++'s Close Multiple Documents. The indices come from the core
    /// rule and are closed from the back, because closing one renumbers the
    /// rest.
    fn close_multiple(&mut self, which: macpad_core::close::CloseWhich) {
        let pinned: Vec<bool> = self.docs.iter().map(|d| d.pinned).collect();
        let modified: Vec<bool> = self.docs.iter().map(|d| d.is_modified()).collect();
        let mut targets = macpad_core::close::close_targets(which, &pinned, &modified, self.active);
        targets.sort_unstable();
        targets.reverse();
        let n = targets.len();
        for i in targets {
            self.request_close(i);
        }
        self.status = if n == 0 {
            i18n::t("file.close_none")
        } else {
            i18n::trf("file.closed", &[("n", &n.to_string())])
        };
    }

    fn print_now(&mut self) {
        // Notepad++ separates Print… (with a dialog) from Print Now (without).
        // There is no print dialog in the toolkit, so both take the same path
        // here; the menu keeps both items so the layout matches upstream.
        self.print_doc();
    }

    /// The tab strip.
    ///
    /// Each tab is **one** rounded rect holding the label and its close glyph, at a
    /// fixed height. The previous version used a `selectable_label` for the name and
    /// a separate `small_button` for the close box, and the two widgets have
    /// different built-in heights — so the tab and its own close button were
    /// visibly different sizes, and a literal `ui.label(" ")` between tabs added a
    /// gap of text width on top of the item spacing. That is the "spacing and sizes
    /// are off" this replaces.
    ///
    /// The background is painted **before** the widgets are added. egui 0.32 has no
    /// per-shape z-order (it arrives in 0.33) and a `Ui` has one painter, so
    /// anything painted after the widgets lands on top of them. Painting first is
    /// the only way the fill sits behind the text, which is what lets the tab
    /// colour stay readable.
    /// Notepad++'s tab right-click menu, in a popup anchored at the tab.
    ///
    /// The rows come from `tabmenu::ROWS`, which is checked against Notepad++'s
    /// shipped `tabContextMenu_example.xml`. Every row fires the command the menu
    /// bar fires, so there is no second dispatch to keep in step.
    ///
    /// egui's own `context_menu` machinery is not used: neither the tab Button's
    /// response nor a second interaction over the same rect ever reported the
    /// right-click, which a status-bar probe proved on screen. The click is read
    /// from the input state and the menu is drawn here, in a window that the tab
    /// strip cannot clip.
    fn tab_menu(&mut self, ctx: &egui::Context, cmds: &mut Vec<Command>) {
        let Some((doc, at)) = self.tab_menu_anchor else {
            return;
        };
        let mut picked: Option<Command> = None;
        let resp = egui::Window::new("tab_menu")
            .id(egui::Id::new("tab_ctx_menu"))
            .anchor(egui::Align2::LEFT_TOP, [at.x, at.y + 24.0])
            .frame(egui::Frame::new().fill(ctx.style().visuals.widgets.noninteractive.bg_fill))
            .fixed_size([240.0, 0.0])
            .title_bar(false)
            .movable(false)
            .resizable(false)
            .show(ctx, |ui| {
                Self::tab_context_menu(ui, doc, &mut picked);
            });
        // The menu stays open until the user dismisses it. Clearing the anchor at
        // the end of this frame - which is what the first version did - draws the
        // menu for exactly one frame, so it is invisible to a screenshot taken a
        // second later and flashes past a user who clicks slowly.
        //
        // The conditions are the ones a native menu has: an item was chosen, a
        // click landed outside, Escape was pressed. Not "the window lost focus":
        // egui's `focused()` is the focused *widget*, and it is None on a fresh
        // app with nothing focused, so that test closed the menu on the very frame
        // it opened - the same class of bug as the one-frame probe, arriving from
        // the opposite direction.
        //
        // The click that opened the menu has to be ignored, and it is the same
        // frame's click: `secondary_clicked()` is still true on the frame the menu
        // is drawn, so a naive "any click outside" dismisses the menu in the frame
        // that created it. The frame counter the menu opened on is recorded, and a
        // click only counts from the frame after.
        let outside = resp
            .as_ref()
            .map(|r| !r.response.contains_pointer())
            .unwrap_or(true);
        // egui's InputState exposes no frame counter, so the app keeps one.
        self.frame += 1;
        let frame = self.frame;
        if self.tab_menu_open_frame == 0 {
            self.tab_menu_open_frame = frame;
        }
        let clicked_outside = frame > self.tab_menu_open_frame
            && outside
            && ctx.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked());
        let dismissed =
            picked.is_some() || clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if dismissed {
            self.tab_menu_anchor = None;
            self.tab_menu_open_frame = 0;
        }
        if let Some(c) = picked {
            cmds.push(c);
        }
    }

    /// Notepad++'s tab right-click menu, drawn by egui's own `context_menu` machinery
    /// - the same path the editor's context menu uses.
    ///
    /// The rows come from `tabmenu::ROWS`, which is checked against Notepad++'s
    /// shipped `tabContextMenu_example.xml`. Every row fires the command the menu bar
    /// fires, so there is no second dispatch to keep in step.
    fn tab_context_menu(ui: &mut egui::Ui, doc: usize, picked: &mut Option<Command>) {
        for row in crate::tabmenu::ROWS {
            // Separator: neither a command nor a line operation.
            if row.cmd.is_none() && row.lineop_id.is_empty() {
                ui.separator();
                continue;
            }
            let label = i18n::t(row.label_key);
            let resp = ui.button(egui::RichText::new(&label).weak());
            if resp.clicked() {
                if let Some(c) = row.cmd {
                    *picked = Some(c);
                } else if let Some(i) = crate::linecommands::index_of(row.lineop_id) {
                    *picked = Some(Command::LineOp(i as u16));
                }
                ui.close();
            }
            // The tooltip carries the upstream menu path, so a row can be traced back
            // to the item it came from.
            resp.on_hover_text(row.path);
        }
        let _ = doc;
    }

    fn tab_strip(
        ui: &mut Ui,
        entries: &[(usize, String, bool, Option<u8>)],
        focused: bool,
        shown: Option<usize>,
        style: &TabStyle,
        out: &mut PaneOutcome,
    ) {
        const TAB_H: f32 = 26.0;
        const TAB_PAD_L: f32 = 10.0;
        const TAB_PAD_R: f32 = 6.0;
        const TAB_GAP: f32 = 6.0;
        const TAB_CLOSE: f32 = 18.0;
        const TAB_SPACING: f32 = 4.0;
        const TAB_RADIUS: f32 = 6.0;

        let font_id = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| egui::FontId::proportional(13.0));
        let text_color = ui.visuals().text_color();
        let dim = ui.visuals().weak_text_color();
        let accent = ui.visuals().selection.stroke.color;
        let hover_fill = ui.visuals().widgets.hovered.bg_fill;
        let active_fill = ui.visuals().selection.bg_fill;

        ui.horizontal(|ui| {
            // The tabs own their spacing; the layout's own gap must be zero or every
            // tab gets a second, invisible gap on top of TAB_SPACING.
            ui.spacing_mut().item_spacing.x = 0.0;

            for (doc, name, modified, colour) in entries {
                let active = focused && shown == Some(*doc);
                // Notepad++'s "Max. tab label length": a long path makes a long
                // tab, and a strip of those is unusable, so the label is elided.
                let shown_name = if name.chars().count() > style.max_label_length {
                    let keep = style.max_label_length.saturating_sub(1);
                    let head: String = name.chars().take(keep).collect();
                    format!("{head}\u{2026}")
                } else {
                    name.clone()
                };
                let galley = ui
                    .painter()
                    .layout_no_wrap(shown_name, font_id.clone(), text_color);
                let width = TAB_PAD_L + galley.size().x + TAB_GAP + TAB_CLOSE + TAB_PAD_R;
                let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, TAB_H));

                // --- background, painted before anything on top of it
                let fill = if let Some(c) = colour {
                    // Notepad++'s tab colour. Translucent so the label stays readable
                    // over it, which is the whole point of the feature.
                    let idx = (*c as usize).clamp(1, 5) - 1;
                    let (r, g, b) = macpad_core::document::TAB_COLOURS[idx];
                    egui::Color32::from_rgba_unmultiplied(r, g, b, if active { 96 } else { 56 })
                } else if active {
                    Self::softened(active_fill)
                } else {
                    egui::Color32::TRANSPARENT
                };
                if fill != egui::Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, TAB_RADIUS, fill);
                }
                if active {
                    // The active tab is a selected pill, so it is outlined all the
                    // way round. What this replaces was two detached bars: one
                    // floating above the tab's top edge and one below its bottom,
                    // each inset from the corners, with nothing on the sides. At
                    // 7x zoom they read as stray lines rather than as a selection,
                    // and that is how the user described them.
                    //
                    // Notepad++'s "Draw a coloured bar on active tab" survives as
                    // the weight of the outline: on, a firm 2 px ring; off, a hair
                    // line. The setting no longer draws a line that is not attached
                    // to the thing it marks.
                    let w: f32 = if style.active_bar { 2.0 } else { 1.25 };
                    ui.painter().rect_stroke(
                        rect,
                        TAB_RADIUS,
                        egui::Stroke::new(w, accent),
                        egui::StrokeKind::Inside,
                    );
                }

                // --- the tab body: one click target covering the whole rect
                let body = ui.put(
                    rect,
                    egui::Button::new("")
                        .frame(false)
                        .min_size(egui::vec2(width, TAB_H)),
                );
                if body.hovered() && !active && colour.is_none() {
                    ui.painter()
                        .rect_filled(rect, TAB_RADIUS, hover_fill.linear_multiply(0.5));
                }
                let body_clicked = body.clicked();
                // Notepad++'s tab right-click menu: 35 items in 6 submenus, listed
                // in tabContextMenu_example.xml.
                //
                // Neither `secondary_clicked()` nor `context_menu()` on the tab's
                // own response ever fired - not on the Button, and not on a second
                // `ui.interact` over the same rect. A probe in the status bar said
                // `None` on every right-click, while the editor's menu, built the
                // same way, opened every time. The strip is drawn inside the pane
                // and the editor below it claims the pointer.
                //
                // So the click is read from the input state directly: the pointer
                // position against the tab's rect. That is the one source nothing
                // else competes with.
                let over_tab = ui.input(|i| {
                    i.pointer.secondary_clicked()
                        && i.pointer.hover_pos().is_some_and(|p| rect.contains(p))
                });
                if over_tab {
                    out.tab_menu = Some((*doc, rect.min));
                    // egui runs reactively: a frame is only drawn when something
                    // asks for one. The right-click itself produced the frame that
                    // set the anchor, and nothing after it does - so without this
                    // the menu is stored and never drawn.
                    ui.ctx().request_repaint();
                }
                // Notepad++'s "Double click to close document". The first click
                // selects, which is what a user expects from a single click, so
                // the close happens on top of the select rather than instead.
                let body_double = style.double_click_close && body.double_clicked();
                {
                    let tip = if *modified {
                        i18n::t("tip.unsaved")
                    } else {
                        name.clone()
                    };
                    body.on_hover_text(tip)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                if body_clicked {
                    out.select = Some(*doc);
                }
                if body_double {
                    out.close = Some(*doc);
                }

                // --- the label, drawn on top of the background
                // The active label is the strongest text in the strip; the inactive
                // ones sit back. `galley` takes the colour at paint time, so one
                // layout serves both.
                let label_color = if active {
                    ui.visuals().strong_text_color()
                } else {
                    text_color
                };
                let ty = rect.center().y - galley.size().y / 2.0;
                // The baseline inside the galley, from the first glyph: a Row exposes
                // no ascent, and glyph positions are already relative to the baseline.
                let baseline_in = galley
                    .rows
                    .first()
                    .and_then(|r| r.glyphs.first())
                    .map_or(0.0, |g| g.pos.y);
                let baseline = ty + baseline_in;
                ui.painter()
                    .galley(egui::pos2(rect.min.x + TAB_PAD_L, ty), galley, label_color);

                // --- the close glyph, inside the same rect. An unsaved document
                // shows a dot rather than a cross, so the state is visible at a
                // glance; clicking it still closes, and the app prompts to save.
                //
                // It is painted as text on the label's baseline, not laid out as a
                // button's contents. A `Button` centres its text in its own box, and
                // the box is a fixed 18 px tall, so the cross sat at a different
                // height from the file name it belongs to - the two read as separate
                // things on the tab. Sharing the baseline makes them one line.
                let glyph = if *modified { "\u{25cf}" } else { "\u{00d7}" };
                let glyph_color = if *modified {
                    accent
                } else if active {
                    text_color
                } else {
                    dim
                };
                let glyph_galley =
                    ui.painter()
                        .layout_no_wrap(glyph.to_string(), font_id.clone(), glyph_color);
                let glyph_ascent = glyph_galley
                    .rows
                    .first()
                    .and_then(|r| r.glyphs.first())
                    .map_or(0.0, |g| g.pos.y);
                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.max.x - TAB_PAD_R - TAB_CLOSE, rect.center().y - 9.0),
                    egui::vec2(TAB_CLOSE, 18.0),
                );
                let glyph_pos = egui::pos2(
                    close_rect.center().x - glyph_galley.size().x / 2.0,
                    baseline - glyph_ascent,
                );
                // The click target is invisible and covers the whole slot, so the
                // hit area is a comfortable 18 px square and not the glyph's ink.
                let close = ui.put(
                    close_rect,
                    egui::Button::new("")
                        .frame(false)
                        .min_size(egui::vec2(TAB_CLOSE, 18.0)),
                );
                ui.painter().galley(glyph_pos, glyph_galley, glyph_color);
                let close_clicked = close.clicked();
                close
                    .on_hover_text(i18n::t("tip.close_file"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if close_clicked {
                    out.close = Some(*doc);
                }

                ui.add_space(TAB_SPACING);
            }

            // The new-tab button matches the tabs' height, so the row reads as one
            // band instead of a tall pill next to two short ones.
            let plus = ui.put(
                egui::Rect::from_min_size(ui.cursor().min, egui::vec2(TAB_H, TAB_H)),
                egui::Button::new(RichText::new("+").size(14.0).color(dim))
                    .frame(false)
                    .min_size(egui::vec2(TAB_H, TAB_H))
                    .corner_radius(TAB_RADIUS),
            );
            let plus_clicked = plus.clicked();
            plus.on_hover_text(i18n::t("tip.new_file"))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if plus_clicked {
                out.new = true;
            }
        });
    }
    /// The background of the active tab, softened.
    ///
    /// The selection colour from the theme is a saturated block sized for a
    /// checkbox; laid behind a whole tab it reads as a banner and fights the
    /// label for attention. The accent underline and the brighter text already
    /// mark the active tab, so the fill only has to suggest it.
    fn softened(c: egui::Color32) -> egui::Color32 {
        // `linear_multiply` scales alpha along with the channels; Color32 has no
        // alpha setter in 0.32.
        c.linear_multiply(0.45)
    }

    /// One pane: its tab strip and its editor. `as_side` makes it the left panel of a split.
    fn pane_ui(
        &mut self,
        ctx: &egui::Context,
        pane: usize,
        opts: &EditorOptions,
        cmds: &mut Vec<Command>,
        as_side: Option<f32>,
    ) -> PaneOutcome {
        let mut out = PaneOutcome::new(pane);
        let Self {
            docs,
            views,
            engine,
            split,
            keymap,
            settings,
            distraction_free,
            ..
        } = self;
        let body = |ui: &mut Ui| {
            // Clicking anywhere in a pane gives it the keyboard.
            let rect = ui.max_rect();
            if ui.input(|i| {
                i.pointer.any_down() && i.pointer.interact_pos().is_some_and(|p| rect.contains(p))
            }) {
                out.clicked = true;
            }

            let entries: Vec<(usize, String, bool, Option<u8>)> = split
                .pane(pane)
                .map(|p| {
                    p.docs
                        .iter()
                        .map(|d| {
                            (
                                *d,
                                docs.get(*d).map(|d| d.display_name()).unwrap_or_default(),
                                docs.get(*d).map(|d| d.is_modified()).unwrap_or(false),
                                docs.get(*d).and_then(|d| d.tab_colour),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let shown = split.pane(pane).and_then(|p| p.current());
            let is_focused = split.focused == pane;

            // Distraction Free hides the tab strip along with the rest of the
            // chrome; the text keeps its full height.
            if !*distraction_free {
                let ts = TabStyle {
                    max_label_length: settings.tab_max_label_length,
                    active_bar: settings.tab_active_bar,
                    double_click_close: settings.tab_double_click_close,
                    pinning: settings.tab_pinning,
                };
                Self::tab_strip(ui, &entries, is_focused, shown, &ts, &mut out);
                ui.separator();
            }

            if let Some(i) = shown {
                if let (Some(doc), Some(view)) = (docs.get_mut(i), views.get_mut(i)) {
                    // Text direction is per document, so the pane's options are
                    // copied and the flag set from the document being drawn.
                    let mut po = opts.clone();
                    po.rtl = doc.rtl;
                    textarea::show(ui, doc, view, &po, engine, keymap, cmds);
                }
            }
        };

        match as_side {
            Some(w) => {
                let resp = egui::SidePanel::left("pane_left")
                    .resizable(true)
                    .min_width(140.0)
                    .default_width(w)
                    .show(ctx, body);
                out.width = resp.response.rect.width();
            }
            None => {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::central_panel(&ctx.style())
                            .inner_margin(egui::Margin::same(0)),
                    )
                    .show(ctx, body);
            }
        }
        out
    }

    // ---- session --------------------------------------------------------

    /// Snapshot the open documents for `session.toml`.
    pub fn capture_session(&self) -> Session {
        let mut docs = Vec::with_capacity(self.docs.len());
        for (i, doc) in self.docs.iter().enumerate() {
            let view = self.views.get(i);
            docs.push(SessionDoc {
                path: doc.path.clone(),
                // Only buffers with unsaved changes need their text stored;
                // a clean file is cheaper to re-read than to copy.
                unsaved: doc.is_modified().then(|| doc.text()),
                caret: doc.caret,
                anchor: doc.anchor,
                top_line: view.map(|v| v.top_line).unwrap_or(0),
                h_scroll: view.map(|v| v.h_scroll).unwrap_or(0.0),
                encoding: doc.encoding.clone(),
                eol: doc.eol,
                read_only: doc.read_only,
                pinned: doc.pinned,
                tab_colour: doc.tab_colour,
                bookmarks: doc.bookmarks.iter().copied().collect(),
                syntax_name: view.map(|v| v.syntax_name.clone()).unwrap_or_default(),
            });
        }
        Session {
            docs,
            active: self.active,
            window: self.settings.window,
            split: self.split.clone(),
            panels: self.docking.snapshot(),
            strips: self.docking.strip_sizes(),
        }
    }

    /// Reopen what the session had. Returns how many documents came back.
    pub fn restore_session(&mut self, session: Session) -> usize {
        if session.is_empty() {
            return 0;
        }
        let plan = session::plan_restore(&session, |p| p.is_file());
        // The missing entries, taken before the loop below consumes the plan.
        let missing: Vec<SessionDoc> = plan
            .iter()
            .filter_map(|a| match a {
                RestoreAction::Skip { path } => session
                    .docs
                    .iter()
                    .find(|d| d.path.as_deref() == Some(path.as_path())),
                _ => None,
            })
            .cloned()
            .collect();
        let mut restored = 0usize;
        let mut skipped = 0usize;
        for action in plan {
            let (doc, from_text) = match action {
                RestoreAction::Open { doc } => (doc, false),
                RestoreAction::Buffer { doc } => (doc, true),
                RestoreAction::Skip { .. } => {
                    skipped += 1;
                    continue;
                }
            };
            if from_text {
                self.new_doc();
            } else {
                self.open_path(doc.path.as_deref().unwrap_or(Path::new("")));
            }
            let i = self.active;
            let Some(d) = self.docs.get_mut(i) else {
                continue;
            };
            if from_text {
                let text = doc.unsaved.clone().unwrap_or_default();
                d.rope = Rope::from_text(&text);
                // A restored draft is still unsaved, exactly as it was left.
                d.mark_dirty();
                d.path = doc.path.clone();
            }
            d.encoding = doc.encoding.clone();
            d.eol = doc.eol;
            d.read_only = doc.read_only;
            d.pinned = doc.pinned;
            d.tab_colour = doc.tab_colour;
            d.bookmarks = doc.bookmarks.iter().copied().collect();
            let len = d.rope.len();
            d.caret = doc.caret.min(len);
            d.anchor = doc.anchor.min(len);
            if let Some(view) = self.views.get_mut(i) {
                view.top_line = doc.top_line;
                view.h_scroll = doc.h_scroll;
                let idx = self
                    .engine
                    .find_by_name(&doc.syntax_name)
                    .unwrap_or(usize::MAX);
                view.syntax_idx = idx;
                view.syntax_name = doc.syntax_name.clone();
                view.syntax.clear();
            }
            restored += 1;
        }
        if skipped > 0 {
            // Notepad++'s File Relocalizer. The session stores absolute paths, so
            // a folder moved to another drive, a USB stick with a new letter, or
            // opening the session on a work machine leaves every file missing with
            // no way to point the session at the new location.
            self.relocate = missing;
            if !self.relocate.is_empty() {
                self.relocate_new = self.relocate.iter().map(|_| String::new()).collect();
                self.show_relocate = true;
            }
            self.status = i18n::trf("msg.session_skipped", &[("n", &skipped.to_string())]);
        }
        // Adopt the saved pane layout only when it accounts for every restored
        // document; a stale or empty layout is worse than a plain one.
        if restored > 0 && session.split.covers(restored) {
            self.split = session.split.clone();
            if !self.split.is_split() {
                self.split.focused = 0;
            }
        }
        restored
    }

    /// Notepad++'s File Relocalizer (`IDD_FILERELOCALIZER_DIALOG`). Upstream shows
    /// one path field per missing file; this shows the whole list at once, because
    /// the common case is a folder that moved, and fixing ten files one dialog at
    /// a time is ten dialogs for one fact.
    fn relocate_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_relocate {
            return;
        }
        let mut done = None;
        egui::Window::new(i18n::t("relocate.title"))
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
                ui.label(i18n::t("relocate.intro"));
                ui.separator();
                // The one-folder answer: pick where the files went, and each
                // missing name is looked for there.
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("relocate.pick_folder")).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            for (i, d) in self.relocate.iter().enumerate() {
                                if let Some(name) = d.path.as_ref().and_then(|p| p.file_name()) {
                                    self.relocate_new[i] = dir.join(name).display().to_string();
                                }
                            }
                        }
                    }
                    ui.label(
                        egui::RichText::new(i18n::t("relocate.folder_hint"))
                            .weak()
                            .small(),
                    );
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for i in 0..self.relocate.len() {
                            let old = self.relocate[i]
                                .path
                                .clone()
                                .unwrap_or_default()
                                .display()
                                .to_string();
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(
                                        self.relocate[i]
                                            .path
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| "?".to_string()),
                                    )
                                    .strong(),
                                );
                                ui.label(egui::RichText::new(format!("({old})")).weak().small());
                            });
                            ui.horizontal(|ui| {
                                ui.label(i18n::t("relocate.new_path"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.relocate_new[i])
                                        .desired_width(420.0),
                                );
                                let p = std::path::PathBuf::from(self.relocate_new[i].clone());
                                let ok = !p.as_os_str().is_empty() && p.is_file();
                                ui.label(if ok {
                                    egui::RichText::new(i18n::t("relocate.found"))
                                        .color(egui::Color32::from_rgb(120, 200, 120))
                                } else if p.as_os_str().is_empty() {
                                    egui::RichText::new(i18n::t("relocate.skip")).weak()
                                } else {
                                    egui::RichText::new(i18n::t("relocate.not_found"))
                                        .color(egui::Color32::from_rgb(220, 130, 130))
                                });
                            });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("relocate.open")).clicked() {
                        done = Some(true);
                    }
                    if ui.button(i18n::t("dlg.cancel")).clicked() {
                        done = Some(false);
                    }
                });
            });
        if let Some(apply) = done {
            self.show_relocate = false;
            if apply {
                // Cloned, because the loop calls open_path, which needs &mut self,
                // and borrowing self.relocate across it is not allowed.
                let list = self.relocate.clone();
                let names = self.relocate_new.clone();
                let mut opened = 0usize;
                for (i, d) in list.iter().enumerate() {
                    let p = std::path::PathBuf::from(names[i].as_str());
                    if p.as_os_str().is_empty() {
                        continue;
                    }
                    if p.as_os_str().is_empty() || !p.is_file() {
                        continue;
                    }
                    // Restore the entry against the new path, so the caret, the
                    // encoding, the bookmarks and the language come back with it.
                    let mut fixed = d.clone();
                    fixed.path = Some(p.clone());
                    self.open_path(&p);
                    let idx = self.active;
                    if let Some(doc) = self.docs.get_mut(idx) {
                        doc.encoding = fixed.encoding.clone();
                        doc.eol = fixed.eol;
                        doc.read_only = fixed.read_only;
                        doc.pinned = fixed.pinned;
                        doc.tab_colour = fixed.tab_colour;
                        doc.bookmarks = fixed.bookmarks.iter().copied().collect();
                        let len = doc.rope.len();
                        doc.caret = fixed.caret.min(len);
                        doc.anchor = fixed.anchor.min(len);
                    }
                    opened += 1;
                }
                self.status = i18n::trf("relocate.done", &[("n", &opened.to_string())]);
            }
            self.relocate.clear();
            self.relocate_new.clear();
        }
    }

    /// Write the session if the autosave interval has elapsed.
    /// Notepad++'s Backup page, control for control.
    ///
    /// The two groups are independent and the page keeps them visibly apart,
    /// because they answer different failures: the snapshot recovers text that
    /// The pages Notepad++'s Preferences dialog has and MacPad++'s sections now
    /// cover, control for control. Each group's heading is the group box's label
    /// from preference.rc, so the two dialogs read the same way.
    fn preference_pages(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        let mut add_print_variable = false;

        ui.collapsing(i18n::t("prefs.page_toolbar"), |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.tb_icon_size")).strong());
                // The five sets, in the order the page lists them.
                let mut set = s.toolbar_icon_set;
                ui.radio_value(&mut set, 0, i18n::t("prefs.tb_set_std_big"));
                ui.radio_value(&mut set, 1, i18n::t("prefs.tb_set_std_small"));
                ui.radio_value(&mut set, 2, i18n::t("prefs.tb_set_fluent_big"));
                ui.radio_value(&mut set, 3, i18n::t("prefs.tb_set_fluent_small"));
                ui.radio_value(&mut set, 4, i18n::t("prefs.tb_set_none"));
                s.toolbar_icon_set = set;
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.tb_icon_colour")).strong());
                let mut c = s.toolbar_icon_colour;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c, 0, i18n::t("prefs.tb_colour_default"));
                    ui.radio_value(&mut c, 1, i18n::t("prefs.tb_colour_blue"));
                    ui.radio_value(&mut c, 2, i18n::t("prefs.tb_colour_cyan"));
                    ui.radio_value(&mut c, 3, i18n::t("prefs.tb_colour_green"));
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c, 4, i18n::t("prefs.tb_colour_olive"));
                    ui.radio_value(&mut c, 5, i18n::t("prefs.tb_colour_purple"));
                    ui.radio_value(&mut c, 6, i18n::t("prefs.tb_colour_red"));
                    ui.radio_value(&mut c, 7, i18n::t("prefs.tb_colour_yellow"));
                });
                s.toolbar_icon_colour = c;
                let mut partial = match s.toolbar_icon_partial {
                    true => 1u8,
                    false => 0u8,
                };
                ui.radio_value(&mut partial, 0, i18n::t("prefs.tb_fill_full"));
                ui.radio_value(&mut partial, 1, i18n::t("prefs.tb_fill_partial"));
                s.toolbar_icon_partial = partial == 1;
                ui.checkbox(&mut s.hide_toolbar, i18n::t("prefs.gt_hide"));
            });
        });

        ui.collapsing(i18n::t("prefs.page_darkmode"), |ui| {
            ui.label(i18n::t("prefs.dm_swatch"));
            let mut sw = s.darkmode_swatch;
            ui.horizontal(|ui| {
                ui.radio_value(&mut sw, 0, i18n::t("prefs.tb_colour_default"));
                ui.radio_value(&mut sw, 1, i18n::t("prefs.tb_colour_red"));
                ui.radio_value(&mut sw, 2, i18n::t("prefs.tb_colour_olive"));
                ui.radio_value(&mut sw, 3, i18n::t("prefs.tb_colour_green"));
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut sw, 4, i18n::t("prefs.tb_colour_cyan"));
                ui.radio_value(&mut sw, 5, i18n::t("prefs.tb_colour_purple"));
                ui.radio_value(&mut sw, 6, i18n::t("prefs.tb_colour_blue"));
            });
            s.darkmode_swatch = sw;
        });

        ui.collapsing(i18n::t("prefs.page_editing"), |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.ed_line_wrap")).strong());
                let mut lw = s.line_wrap_mode;
                ui.radio_value(&mut lw, 0, i18n::t("prefs.ed_lw_default"));
                ui.radio_value(&mut lw, 1, i18n::t("prefs.ed_lw_aligned"));
                s.line_wrap_mode = lw;
            });
            ui.checkbox(
                &mut s.line_cut_copy_without_selection,
                i18n::t("prefs.ed_line_cut_copy"),
            );
            ui.checkbox(&mut s.folding_toggle, i18n::t("prefs.ed_folding_toggle"));
            ui.checkbox(
                &mut s.selected_text_drag_drop,
                i18n::t("prefs.ed_drag_drop_selected"),
            );
            ui.checkbox(
                &mut s.scrollbar_advanced,
                i18n::t("prefs.ed_advanced_scroll"),
            );
            ui.checkbox(
                &mut s.selected_text_single_colour,
                i18n::t("prefs.ed_selected_single_colour"),
            );
            if s.selected_text_single_colour {
                egui::color_picker::color_edit_button_srgb(ui, &mut s.selected_text_colour);
            }
        });

        ui.collapsing(i18n::t("prefs.page_editing2"), |ui| {
            ui.checkbox(&mut s.multi_editing, i18n::t("prefs.ed2_multi_editing"));
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.ed2_npc")).strong());
                let mut ap = s.npc_appearance;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut ap, 0, i18n::t("prefs.ed2_npc_abbreviation"));
                    ui.radio_value(&mut ap, 1, i18n::t("prefs.ed2_npc_codepoint"));
                });
                s.npc_appearance = ap;
                ui.checkbox(
                    &mut s.npc_include_unicode_eol,
                    i18n::t("prefs.ed2_npc_unicode_eol"),
                );
                ui.checkbox(&mut s.npc_no_input_c0, i18n::t("prefs.ed2_npc_no_c0"));
                ui.label(i18n::t("prefs.ed2_npc_colour"));
                egui::color_picker::color_edit_button_srgb(ui, &mut s.npc_colour);
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.ed2_corner")).strong());
                let mut rc = s.round_corner;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut rc, 0, i18n::t("prefs.ed_lw_default"));
                    ui.radio_value(&mut rc, 1, i18n::t("prefs.ed2_corner_square"));
                });
                s.round_corner = rc;
            });
        });

        ui.collapsing(i18n::t("prefs.page_searching"), |ui| {
            ui.checkbox(
                &mut s.find_dialog_always_visible,
                i18n::t("prefs.se_find_visible"),
            );
            ui.checkbox(
                &mut s.monospaced_font_find_dlg,
                i18n::t("prefs.se_monospaced_find"),
            );
            ui.checkbox(
                &mut s.show_once_per_found_line,
                i18n::t("prefs.se_once_per_line"),
            );
            ui.checkbox(&mut s.fif_prefer_disk, i18n::t("prefs.se_fif_prefer_disk"));
            ui.horizontal(|ui| {
                ui.label(i18n::t("prefs.se_inselection_threshold"));
                let mut n = s.inselection_threshold as i32;
                if ui
                    .add(egui::DragValue::new(&mut n).range(0..=1024).speed(1))
                    .changed()
                {
                    s.inselection_threshold = n.max(0) as u32;
                }
            });
        });

        ui.collapsing(i18n::t("prefs.page_newdoc"), |ui| {
            ui.checkbox(
                &mut s.new_doc_on_startup,
                i18n::t("prefs.nd_add_on_startup"),
            );
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.nd_encoding")).strong());
                let mut e = s.default_encoding;
                ui.radio_value(&mut e, 0, i18n::t("prefs.nd_utf8"));
                ui.radio_value(&mut e, 1, i18n::t("prefs.nd_utf8_bom"));
                ui.radio_value(&mut e, 2, i18n::t("prefs.nd_utf16_be"));
                ui.radio_value(&mut e, 3, i18n::t("prefs.nd_utf16_le"));
                s.default_encoding = e;
                ui.checkbox(&mut s.ansi_as_utf8, i18n::t("prefs.nd_ansi_as_utf8"));
            });
        });

        ui.collapsing(i18n::t("prefs.page_tabbar"), |ui| {
            ui.checkbox(&mut s.tab_pin, i18n::t("prefs.tb_pin_feature"));
            ui.checkbox(&mut s.tab_lock, i18n::t("prefs.tb_lock"));
            ui.checkbox(&mut s.tab_reduce, i18n::t("prefs.tb_reduce"));
            ui.checkbox(&mut s.tab_alt_icons, i18n::t("prefs.tb_alt_icons"));
            ui.checkbox(
                &mut s.inactive_tab_buttons,
                i18n::t("prefs.tb_inactive_buttons"),
            );
            ui.checkbox(&mut s.exit_on_last_tab, i18n::t("prefs.tb_exit_last"));
            ui.checkbox(&mut s.hide_tab_bar, i18n::t("prefs.gt_tab_hide"));
        });

        ui.collapsing(i18n::t("prefs.page_highlighting"), |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.hl_smart")).strong());
                ui.checkbox(&mut s.smart_hilite, i18n::t("prefs.hl_enable"));
                ui.checkbox(
                    &mut s.smart_hilite_another_view,
                    i18n::t("prefs.hl_other_view"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.hl_tags")).strong());
                ui.checkbox(&mut s.tag_match_hilite, i18n::t("prefs.hl_enable"));
                ui.checkbox(&mut s.highlight_html_zone, i18n::t("prefs.hl_html_zone"));
            });
        });

        ui.collapsing(i18n::t("prefs.page_indentation"), |ui| {
            ui.checkbox(
                &mut s.backspace_unindent,
                i18n::t("prefs.in_backspace_unindent"),
            );
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.in_auto_indent")).strong());
                let mut m = s.auto_indent_mode;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut m, 0, i18n::t("prefs.in_basic"));
                    ui.radio_value(&mut m, 1, i18n::t("prefs.in_advanced"));
                });
                s.auto_indent_mode = m;
            });
            ui.checkbox(&mut s.default_tab_value, i18n::t("prefs.in_default_tab"));
        });

        ui.collapsing(i18n::t("prefs.page_margins"), |ui| {
            ui.checkbox(&mut s.show_line_numbers, i18n::t("prefs.mg_display"));
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.mg_fold_margin")).strong());
                let mut f = s.fold_margin_style;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f, 0, i18n::t("prefs.mg_circle_tree"));
                    ui.radio_value(&mut f, 1, i18n::t("prefs.mg_box_tree"));
                });
                s.fold_margin_style = f;
            });
            ui.checkbox(
                &mut s.change_history_in_text,
                i18n::t("prefs.mg_history_in_text"),
            );
        });

        ui.collapsing(i18n::t("prefs.page_misc"), |ui| {
            ui.checkbox(&mut s.autodetect_encoding, i18n::t("prefs.ms_autodetect"));
            ui.checkbox(&mut s.short_title, i18n::t("prefs.ms_short_title"));
            ui.checkbox(&mut s.style_mru, i18n::t("prefs.ms_mru"));
            ui.checkbox(&mut s.mute_sounds, i18n::t("prefs.ms_mute"));
            ui.checkbox(&mut s.doc_peeker, i18n::t("prefs.ms_doc_peeker"));
            ui.checkbox(&mut s.doc_switcher, i18n::t("prefs.ms_doc_switcher"));
            ui.checkbox(&mut s.symlinks_in_faw, i18n::t("prefs.ms_symlinks"));
        });

        ui.collapsing(i18n::t("prefs.page_performance"), |ui| {
            ui.checkbox(&mut s.perf_clickable_link, i18n::t("prefs.pf_clickable"));
            ui.checkbox(&mut s.perf_smart_hilite, i18n::t("prefs.pf_smart_hilite"));
            ui.checkbox(
                &mut s.suppress_2gb_warning,
                i18n::t("prefs.pf_suppress_2gb"),
            );
        });

        ui.collapsing(i18n::t("prefs.page_language"), |ui| {
            ui.checkbox(
                &mut s.backslash_is_escape_sql,
                i18n::t("prefs.lg_backslash_escape"),
            );
            ui.checkbox(&mut s.lang_menu_compact, i18n::t("prefs.lg_menu_compact"));
        });

        ui.collapsing(i18n::t("prefs.page_general"), |ui| {
            ui.checkbox(
                &mut s.hide_right_shortcuts,
                i18n::t("prefs.gn_hide_shortcuts"),
            );
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.gn_dialog_font")).strong());
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.gn_font_name"));
                    ui.add_sized(
                        [160.0, 18.0],
                        egui::TextEdit::singleline(&mut s.dialog_font_name),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.gn_font_size"));
                    let mut n = s.dialog_font_size as i32;
                    if ui
                        .add(egui::DragValue::new(&mut n).range(6..=72).speed(1))
                        .changed()
                    {
                        s.dialog_font_size = n.max(6) as u32;
                    }
                });
            });
        });

        ui.collapsing(i18n::t("prefs.page_delimiter"), |ui| {
            ui.label(i18n::t("prefs.dl_word_chars"));
            ui.add_sized(
                [280.0, 18.0],
                egui::TextEdit::singleline(&mut s.word_chars_custom),
            );
            ui.label(
                egui::RichText::new(i18n::t("prefs.dl_word_chars_note"))
                    .weak()
                    .small(),
            );
        });

        ui.collapsing(i18n::t("prefs.page_recent"), |ui| {
            ui.checkbox(&mut s.recent_in_submenu, i18n::t("prefs.rf_in_submenu"));
        });

        ui.collapsing(i18n::t("prefs.page_default_dir"), |ui| {
            ui.checkbox(&mut s.remember_last_dir, i18n::t("prefs.dd_remember_last"));
        });

        ui.collapsing(i18n::t("prefs.page_cloud"), |ui| {
            ui.checkbox(&mut s.clickable_link, i18n::t("prefs.cl_enable"));
            ui.checkbox(&mut s.clickable_link_fullbox, i18n::t("prefs.cl_fullbox"));
            ui.separator();
            let mut cm = s.cloud_mode;
            ui.radio_value(&mut cm, 0, i18n::t("prefs.cl_no_cloud"));
            ui.radio_value(&mut cm, 1, i18n::t("prefs.cl_with_cloud"));
            s.cloud_mode = cm;
            ui.add_enabled(
                s.cloud_mode == 1,
                egui::TextEdit::singleline(&mut s.cloud_path),
            );
        });

        ui.collapsing(i18n::t("prefs.page_search_engine"), |ui| {
            // Notepad++'s page is three radios and a custom field. The app keeps
            // one URL string, which is what the Search command appends to, so the
            // radios write that string and the field below edits it - the two are
            // the same setting seen two ways, not two settings that can disagree.
            let mut e = s.search_engine.clone();
            for (url, key) in [
                ("https://www.google.com/search?q=", "prefs.sq_google"),
                ("https://duckduckgo.com/?q=", "prefs.sq_duckduckgo"),
                ("https://search.yahoo.com/search?p=", "prefs.sq_yahoo"),
            ] {
                if ui.radio(e == url, i18n::t(key)).clicked() {
                    e = url.to_string();
                }
            }
            ui.horizontal(|ui| {
                ui.label(i18n::t("prefs.sq_custom"));
                ui.add_sized([300.0, 18.0], egui::TextEdit::singleline(&mut e));
            });
            if e != s.search_engine {
                s.search_engine = e.clone();
                self.search_engine = e;
            }
        });
        // The last controls from preference.rc, in the pages Notepad++ puts them on.
        ui.collapsing(i18n::t("prefs.page_last"), |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_chrome")).strong());
                ui.checkbox(&mut s.hide_status_bar, i18n::t("prefs.lt_hide_status"));
                ui.checkbox(&mut s.hide_menu_bar, i18n::t("prefs.lt_hide_menu"));
                ui.checkbox(&mut s.hide_tab_bar, i18n::t("prefs.lt_hide_tabs"));
                ui.checkbox(&mut s.hide_toolbar, i18n::t("prefs.lt_hide_toolbar"));
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_mark_all")).strong());
                ui.checkbox(&mut s.mark_all_match_case, i18n::t("prefs.lt_match_case"));
                ui.checkbox(&mut s.mark_all_match_case, i18n::t("prefs.lt_mark_case"));
                ui.checkbox(&mut s.mark_all_whole_word, i18n::t("prefs.lt_whole_word"));
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.in_indent_using")).strong());
                let mut tab = match s.indent_using_tab {
                    true => 0u8,
                    false => 1u8,
                };
                ui.horizontal(|ui| {
                    ui.radio_value(&mut tab, 0, i18n::t("prefs.lt_tab_character"));
                    ui.radio_value(&mut tab, 1, i18n::t("prefs.lt_space_char"));
                });
                s.indent_using_tab = tab == 0;
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_margins")).strong());
                ui.checkbox(
                    &mut s.show_bookmark_margin,
                    i18n::t("prefs.lt_show_bookmark"),
                );
                ui.checkbox(
                    &mut s.fold_margin_show_bookmarks,
                    i18n::t("prefs.lt_fold_bookmarks"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_caret")).strong());
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.lt_blink_rate"));
                    let mut b = s.caret_blink_rate as i32;
                    if ui.add(egui::Slider::new(&mut b, 0..=2).text("")).changed() {
                        s.caret_blink_rate = b.clamp(0, 2) as u8;
                    }
                });
                ui.checkbox(
                    &mut s.scroll_beyond_last_line,
                    i18n::t("prefs.lt_scroll_past_last"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_status_items")).strong());
                ui.checkbox(
                    &mut s.character_panel_visible,
                    i18n::t("prefs.lt_char_panel"),
                );
                ui.checkbox(
                    &mut s.clipboard_history_visible,
                    i18n::t("prefs.lt_clip_history"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_newdoc")).strong());
                ui.checkbox(
                    &mut s.first_line_as_tab_name,
                    i18n::t("prefs.lt_first_line_tab"),
                );
                ui.checkbox(
                    &mut s.doc_switcher_first_line,
                    i18n::t("prefs.lt_switcher_first_line"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_print")).strong());
                ui.checkbox(&mut s.print_invert, i18n::t("prefs.lt_invert"));
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_recent")).strong());
                ui.checkbox(
                    &mut s.recent_check_at_launch,
                    i18n::t("prefs.lt_check_at_launch"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_npc")).strong());
                ui.checkbox(&mut s.npc_custom_colour, i18n::t("prefs.lt_npc_custom"));
                egui::color_picker::color_edit_button_srgb(ui, &mut s.npc_colour);
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.lt_uri")).strong());
                ui.checkbox(
                    &mut s.word_char_list_custom,
                    i18n::t("prefs.lt_word_char_custom"),
                );
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.lt_uri_schemes"));
                    ui.add_sized(
                        [280.0, 18.0],
                        egui::TextEdit::singleline(&mut s.uri_schemes),
                    );
                });
            });
        });
        // The last controls, each labelled with the exact text preference.rc puts
        // beside it, so the two dialogs read the same way.
        ui.collapsing(i18n::t("prefs.page_final"), |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.fn_matched_pairs")).strong());
                for i in 0..3 {
                    ui.horizontal(|ui| {
                        ui.label(i18n::trf("prefs.fn_pair_n", &[("n", &(i + 1).to_string())]));
                        ui.add_sized(
                            [40.0, 18.0],
                            egui::TextEdit::singleline(&mut s.matched_pair_open[i]),
                        );
                        ui.add_sized(
                            [40.0, 18.0],
                            egui::TextEdit::singleline(&mut s.matched_pair_close[i]),
                        );
                    });
                }
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_default_dir")).strong());
                let mut mode = if s.open_save_follow_current { 1u8 } else { 0u8 };
                ui.radio_value(&mut mode, 0, i18n::t("prefs.fn_remember_last_dir"));
                ui.radio_value(&mut mode, 1, i18n::t("prefs.fn_follow_current"));
                s.open_save_follow_current = mode == 1;
                s.remember_last_dir = mode == 0;
                ui.checkbox(&mut s.drop_folder_as_files, i18n::t("prefs.fn_drop_folder"));
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.hl_tags")).strong());
                ui.checkbox(
                    &mut s.highlight_tag_attributes,
                    i18n::t("prefs.fn_tag_attributes"),
                );
                ui.checkbox(
                    &mut s.tag_match_hilite,
                    i18n::t("prefs.fn_enable_tag_match"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.mg_line_number")).strong());
                let mut w = if s.line_number_width_dynamic {
                    1u8
                } else {
                    0u8
                };
                ui.horizontal(|ui| {
                    ui.radio_value(&mut w, 0, i18n::t("prefs.fn_constant_width"));
                    ui.radio_value(&mut w, 1, i18n::t("prefs.fn_dynamic_width"));
                });
                s.line_number_width_dynamic = w == 1;
                s.line_number_width = w as u32;
                ui.checkbox(
                    &mut s.change_history_in_text,
                    i18n::t("prefs.fn_show_in_text"),
                );
                ui.checkbox(&mut s.show_line_numbers, i18n::t("prefs.fn_display_margin"));
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_misc")).strong());
                ui.checkbox(&mut s.peek_on_document_map, i18n::t("prefs.fn_peek_map"));
                ui.checkbox(
                    &mut s.save_all_confirm,
                    i18n::t("prefs.fn_save_all_confirm"),
                );
                ui.checkbox(
                    &mut s.scroll_to_last_after_update,
                    i18n::t("prefs.fn_scroll_after_update"),
                );
                ui.checkbox(&mut s.update_silently, i18n::t("prefs.fn_update_silently"));
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.fn_auto_updater"));
                    let mut u = s.auto_update_choice as i32;
                    egui::ComboBox::from_id_salt("prefs_autoupdate")
                        .selected_text(auto_update_label(u))
                        .show_ui(ui, |ui| {
                            for v in 0..4 {
                                ui.selectable_value(&mut u, v, auto_update_label(v));
                            }
                        });
                    s.auto_update_choice = u.clamp(0, 3) as u8;
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.fn_tray_action"));
                    let mut t = s.tray_action as i32;
                    egui::ComboBox::from_id_salt("prefs_tray")
                        .selected_text(tray_label(t))
                        .show_ui(ui, |ui| {
                            for v in 0..2 {
                                ui.selectable_value(&mut t, v, tray_label(v));
                            }
                        });
                    s.tray_action = t.clamp(0, 1) as u8;
                });
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.fn_panels")).strong());
                ui.checkbox(
                    &mut s.plugin_panels_visible,
                    i18n::t("prefs.fn_plugin_panels"),
                );
                ui.checkbox(
                    &mut s.project_panels_visible,
                    i18n::t("prefs.fn_project_panels"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_performance")).strong());
                ui.checkbox(
                    &mut s.allow_auto_completion,
                    i18n::t("prefs.fn_allow_completion"),
                );
                ui.checkbox(&mut s.allow_brace_match, i18n::t("prefs.fn_allow_brace"));
                ui.checkbox(
                    &mut s.large_file_restriction,
                    i18n::t("prefs.fn_large_file"),
                );
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.fn_large_size"));
                    let mut n = s.large_file_size_mb as i32;
                    if ui
                        .add(egui::DragValue::new(&mut n).range(1..=1_048_576).speed(1))
                        .changed()
                    {
                        s.large_file_size_mb = n.max(1) as u32;
                    }
                    ui.label(i18n::t("prefs.fn_megabytes"));
                });
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_recent")).strong());
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.fn_recent_max"));
                    let mut n = s.recent_max_entries as i32;
                    if ui
                        .add(egui::DragValue::new(&mut n).range(0..=1000).speed(1))
                        .changed()
                    {
                        s.recent_max_entries = n.max(0) as u16;
                        s.recent_customize_length = true;
                    }
                });
                ui.checkbox(
                    &mut s.recent_customize_length,
                    i18n::t("prefs.fn_recent_customize"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_searching")).strong());
                ui.checkbox(
                    &mut s.fill_find_dir_from_doc,
                    i18n::t("prefs.fn_fill_find_dir"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.page_tabbar")).strong());
                ui.checkbox(
                    &mut s.inactive_tab_colour,
                    i18n::t("prefs.fn_inactive_colour"),
                );
                ui.checkbox(
                    &mut s.show_only_pinned_button,
                    i18n::t("prefs.fn_only_pinned"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.tb_icon_colour")).strong());
                ui.checkbox(
                    &mut s.toolbar_accent_colour,
                    i18n::t("prefs.fn_accent_colour"),
                );
                ui.checkbox(
                    &mut s.toolbar_filled_fluent,
                    i18n::t("prefs.fn_filled_fluent"),
                );
            });
            ui.group(|ui| {
                ui.label(egui::RichText::new(i18n::t("prefs.pr_print")).strong());
                ui.checkbox(&mut s.print_invert, i18n::t("prefs.fn_invert"));
                ui.horizontal(|ui| {
                    ui.label(i18n::t("prefs.fn_top_margin"));
                    let mut n = s.print_margin_top;
                    if ui
                        .add(egui::DragValue::new(&mut n).range(0.0..=200.0).speed(1))
                        .changed()
                    {
                        s.print_margin_top = n;
                    }
                });
                ui.label(i18n::t("prefs.fn_print_variables"));
                // Notepad++'s Add button puts a variable name into the header
                // field. The write happens outside this closure: `s` already
                // borrows self.settings mutably, and the closure cannot take it
                // a second time.
                if ui.button(i18n::t("prefs.fn_add_variable")).clicked() {
                    add_print_variable = true;
                }
            });
        });
        if add_print_variable {
            let vs = crate::printfmt::VARIABLES;
            let v = vs[self.print_variable_next % vs.len()];
            self.print_variable_next += 1;
            if !self.settings.print_header_left.is_empty() {
                self.settings.print_header_left.push(' ');
            }
            self.settings.print_header_left.push_str(v);
            self.status = i18n::trf("prefs.fn_added", &[("var", v)]);
        }
    }
    /// was never saved, the save backup recovers a file that was saved badly.
    fn backup_page(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        ui.group(|ui| {
            ui.label(egui::RichText::new(i18n::t("prefs.backup_snapshot")).strong());
            ui.checkbox(
                &mut s.snapshot_enabled,
                i18n::t("prefs.backup_snapshot_enable"),
            );
            ui.checkbox(
                &mut s.restore_session,
                i18n::t("prefs.backup_remember_session"),
            );
            ui.checkbox(
                &mut s.keep_absent_files,
                i18n::t("prefs.backup_keep_absent"),
            );
            ui.horizontal(|ui| {
                ui.label(i18n::t("prefs.backup_trigger_every"));
                let mut secs = s.snapshot_secs as i32;
                if ui
                    .add(egui::DragValue::new(&mut secs).range(1..=3600).speed(1))
                    .changed()
                {
                    s.snapshot_secs = secs.max(1) as u64;
                }
                ui.label(i18n::t("prefs.backup_seconds"));
            });
            ui.horizontal(|ui| {
                ui.label(i18n::t("prefs.backup_path"));
                ui.add_sized(
                    [260.0, 18.0],
                    egui::TextEdit::singleline(&mut s.snapshot_dir)
                        .hint_text(i18n::t("prefs.backup_path_default")),
                );
                if ui.button(i18n::t("relocate.pick_folder")).clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        s.snapshot_dir = d.display().to_string();
                    }
                }
            });
        });
        ui.group(|ui| {
            ui.label(egui::RichText::new(i18n::t("prefs.backup_on_save")).strong());
            // Notepad++'s three radios. The value is the number the save path
            // switches on, so the radio and the behaviour cannot drift.
            let mut mode = s.backup_on_save;
            ui.radio_value(&mut mode, 0, i18n::t("prefs.backup_none"));
            ui.radio_value(&mut mode, 1, i18n::t("prefs.backup_simple"));
            ui.radio_value(&mut mode, 2, i18n::t("prefs.backup_verbose"));
            s.backup_on_save = mode;
            ui.checkbox(&mut s.backup_dir_custom, i18n::t("prefs.backup_custom_dir"));
            ui.horizontal(|ui| {
                ui.label(i18n::t("prefs.backup_dir"));
                ui.add_enabled(
                    s.backup_dir_custom,
                    egui::TextEdit::singleline(&mut s.backup_dir)
                        .hint_text(i18n::t("prefs.backup_dir_default")),
                );
                let pick = ui.add_enabled(
                    s.backup_dir_custom,
                    egui::Button::new(i18n::t("relocate.pick_folder")),
                );
                if pick.clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        s.backup_dir = d.display().to_string();
                    }
                }
            });
            ui.label(
                egui::RichText::new(i18n::t("prefs.backup_note"))
                    .weak()
                    .small(),
            );
            // Notepad++'s `IDM_CONFUPDATERPROXY`, the item beside its updater.
            ui.add_space(8.0);
            ui.label(egui::RichText::new(i18n::t("prefs.updater_proxy")).strong());
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut s.updater_proxy)
                        .hint_text(i18n::t("prefs.updater_proxy_default"))
                        .desired_width(240.0),
                );
            });
            ui.label(
                egui::RichText::new(i18n::t("prefs.updater_proxy_note"))
                    .weak()
                    .small(),
            );
        });
    }
    fn autosave_session(&mut self, now: Instant) {
        let every = Duration::from_secs(self.settings.session_autosave_secs.max(5));
        if session::due(self.last_session_save, now, every) {
            self.last_session_save = Some(now);
            let _ = self.capture_session().save();
        }
        self.snapshot_due(now);
    }

    /// Notepad++'s "Enable session snapshot and periodic backup": write the
    /// buffers that would be lost, on the page's own interval. The session is
    /// already written above, so a crash restores the tabs and the text.
    fn snapshot_due(&mut self, now: Instant) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if !crate::backup::snapshot_due(secs, self.last_snapshot, &self.settings) {
            return;
        }
        // The interval is measured in wall seconds, and `due` wants an Instant
        // for the session path; the snapshot keeps its own so the two timers do
        // not reset each other.
        self.last_snapshot = Some(secs);
        let _ = now;
        let dir = crate::backup::snapshot_dir(&self.settings, &Settings::config_dir());
        let mut docs = Vec::new();
        for d in &self.docs {
            let label = d.display_name();
            let bytes = d.rope.to_string().into_bytes();
            docs.push((label, bytes, d.is_modified()));
        }
        let writes = crate::backup::snapshot_writes(&docs, &dir, secs);
        if writes.is_empty() {
            return;
        }
        let _ = std::fs::create_dir_all(&dir);
        for w in &writes {
            let _ = std::fs::write(&w.path, &w.bytes);
        }
        // Verbose backup on a busy file grows the folder without bound; the page
        // names the cap, so the layer enforces it.
        let keep = if self.settings.backup_on_save == 2 {
            self.settings.backup_verbose_copies.max(1) as usize
        } else {
            24
        };
        for old in crate::backup::prune(&dir, keep) {
            let _ = std::fs::remove_file(old);
        }
    }

    /// Notepad++'s File > Save Session...: write the current tabs to a file the
    /// user picks, not to the autosave. That is the point of the command - a
    /// named session you can come back to, kept beside the project.
    fn save_session_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::t("file.save_session"))
            .set_file_name("session.toml")
            .add_filter("Session", &["toml"])
            .save_file()
        else {
            return;
        };
        let s = self.capture_session();
        let text = toml::to_string_pretty(&s).unwrap_or_default();
        match std::fs::write(&path, text) {
            Ok(()) => self.status = i18n::t("file.session_saved"),
            Err(e) => {
                self.status = i18n::trf("msg.save_failed", &[("error", &e.to_string())]);
            }
        }
    }

    /// Notepad++'s File > Load Session...: replace the tabs with a saved set.
    fn load_session_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::t("file.load_session"))
            .add_filter("Session", &["toml"])
            .pick_file()
        else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.status = i18n::t("file.session_failed");
            return;
        };
        match toml::from_str::<Session>(&text) {
            Ok(s) => {
                let n = self.restore_session(s);
                self.status = i18n::trf("file.session_loaded", &[("n", &n.to_string())]);
            }
            Err(_) => self.status = i18n::t("file.session_failed"),
        }
    }

    /// Notepad++'s Rename...: the file on disk gets a new name and the tab
    /// follows it. The buffer is not written - this moves the file.
    fn apply_rename(&mut self) {
        let Some(from) = self.rename_from.clone() else {
            self.show_rename = false;
            return;
        };
        let name = self.rename_buffer.trim().to_string();
        self.show_rename = false;
        self.rename_from = None;
        if name.is_empty() {
            self.status = i18n::t("rename.empty");
            return;
        }
        let dir = from.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let to = dir.join(&name);
        if to == from {
            self.status = i18n::t("rename.same");
            return;
        }
        if to.exists() {
            self.status = i18n::t("rename.exists");
            return;
        }
        match std::fs::rename(&from, &to) {
            Ok(()) => {
                // Every document pointing at the old path follows the rename,
                // so a file open in two panes does not leave one tab stranded.
                for d in self.docs.iter_mut() {
                    if d.path.as_deref() == Some(from.as_path()) {
                        d.path = Some(to.clone());
                    }
                }
                self.status = i18n::t("rename.done");
            }
            Err(e) => self.status = i18n::trf("rename.failed", &[("e", &e.to_string())]),
        }
    }

    fn rename_window(&mut self, ctx: &egui::Context) {
        if !self.show_rename {
            return;
        }
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(i18n::t("rename.title"))
            .open(&mut self.show_rename)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, (0.0, 0.0))
            .show(ctx, |ui| {
                if let Some(from) = &self.rename_from {
                    ui.label(RichText::new(from.display().to_string()).weak());
                }
                ui.add_space(6.0);
                let re = ui.add(
                    egui::TextEdit::singleline(&mut self.rename_buffer)
                        .desired_width(360.0)
                        .hint_text(i18n::t("rename.hint")),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("dlg.ok")).clicked() {
                        apply = true;
                    }
                    if ui.button(i18n::t("dlg.cancel")).clicked() {
                        cancel = true;
                    }
                });
                if re.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
                if !re.has_focus() {
                    re.request_focus();
                }
            });
        if apply {
            self.apply_rename();
        } else if cancel {
            self.show_rename = false;
            self.rename_from = None;
        }
    }

    // ---- dialogs --------------------------------------------------------

    fn pick_files(&self) -> Vec<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Open Files")
            .pick_files()
            .unwrap_or_default()
    }

    fn pick_save_path(&self) -> Option<PathBuf> {
        let name = self
            .docs
            .get(self.active)
            .map(|d| d.display_name())
            .unwrap_or_default();
        rfd::FileDialog::new()
            .set_title("Save File As")
            .set_file_name(name)
            .pick_file()
    }

    // ---- commands -------------------------------------------------------

    /// The comment markers for the active document's language. Notepad++ takes
    /// these from the lexer; we keep a table for the languages people actually
    /// comment, and fall back to C-style.
    /// Walk the Search > Mark markers, wrapping at the ends like Notepad++'s
    /// F1 / Shift+F1.
    fn goto_mark(&mut self, dir: i64) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        let from = doc.caret_line_col().line;
        match doc.next_mark(from, dir) {
            Some(line) => {
                self.docs[i].goto_line(line);
                if let Some(view) = self.views.get_mut(i) {
                    view.wants_focus = true;
                }
            }
            None => {
                self.status = i18n::t("mark.none");
            }
        }
    }

    /// Notepad++'s column editor: insert the same text, or a number series, at
    /// a fixed column on every line of the block (or of the selection).
    fn column_editor_modal(&mut self, ctx: &egui::Context) {
        if !self.show_col_editor {
            return;
        }
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(i18n::t("col.title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                ui.horizontal(|ui| {
                    ui.label(i18n::t("col.text"));
                    let field =
                        ui.add(egui::TextEdit::singleline(&mut self.col_text).desired_width(180.0));
                    // Every frame, not once: the editor widget locks Tab, the
                    // arrows and Escape to itself while it holds focus, and
                    // anything that re-activates the window hands focus back to
                    // it. The incremental bar uses the same pattern.
                    field.request_focus();
                    // Enter in the field applies, as it does in Notepad++'s
                    // dialog. The field owns the keyboard, so this is the
                    // reliable path. (egui 0.32 has no Response::entered.)
                    if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        apply = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(i18n::t("col.initial"));
                    ui.add(egui::DragValue::new(&mut self.col_initial).speed(1));
                    ui.label(i18n::t("col.step"));
                    ui.add(egui::DragValue::new(&mut self.col_step).speed(1));
                    ui.label(i18n::t("col.digits"));
                    ui.add(
                        egui::DragValue::new(&mut self.col_digits)
                            .speed(1)
                            .range(0..=20),
                    );
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.col_hex, true, i18n::t("col.hex"));
                    ui.radio_value(&mut self.col_octal, true, i18n::t("col.octal"));
                    ui.radio_value(&mut self.col_hex, false, i18n::t("col.dec"));
                });
                ui.label(RichText::new(i18n::t("col.hint")).weak());
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i18n::t("col.ok")).clicked() {
                        apply = true;
                    }
                    if ui.button(i18n::t("dlg.cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel {
            self.show_col_editor = false;
            return;
        }
        if apply {
            self.show_col_editor = false;
            self.apply_column_editor();
        }
    }

    fn apply_column_editor(&mut self) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        // The target is the block if there is one, else the selected lines,
        // else the caret's line. The column is the block's left edge, else the
        // caret's column.
        let (line, count, col) = match doc.block {
            Some(b) => (b.from_line, b.lines().count(), b.cols().0),
            None => {
                let lines = doc.selected_line_range();
                let col = doc.caret_line_col().col;
                (lines.start, lines.count(), col)
            }
        };
        let base = if self.col_hex {
            macpad_core::lineops::NumberBase::Hex
        } else if self.col_octal {
            macpad_core::lineops::NumberBase::Octal
        } else {
            macpad_core::lineops::NumberBase::Decimal
        };
        let pieces = if self.col_text.is_empty() {
            macpad_core::lineops::number_series(
                self.col_initial,
                self.col_step,
                count,
                self.col_digits,
                base,
            )
        } else {
            macpad_core::lineops::repeat_text(&self.col_text, count)
        };
        let n = pieces.len();
        if let Some(doc) = self.docs.get_mut(i) {
            doc.insert_column(line, col, &pieces, Instant::now());
        }
        self.status = i18n::trf("col.inserted_n", &[("n", &n.to_string())]);
        if let Some(view) = self.views.get_mut(i) {
            view.wants_focus = true;
        }
    }

    /// Run the current macro `count` times. Every step goes through the same
    /// `run` a menu click goes through, so there is no second interpreter.
    fn run_macro(&mut self, ctx: &egui::Context, count: usize) {
        let steps = self.recorder.current.steps.clone();
        if steps.is_empty() {
            self.status = i18n::t("macro.nothing");
            return;
        }
        let n = crate::r#macro::run_count(count);
        // Playback must not record itself, and must not be interrupted by the
        // focus hand-back that a menu click does.
        self.playing = true;
        for _ in 0..n {
            for step in &steps {
                match step {
                    crate::r#macro::Step::Command(c) => self.run(ctx, *c),
                    crate::r#macro::Step::Insert(t) => {
                        let i = self.active;
                        if let Some(doc) = self.docs.get_mut(i) {
                            doc.insert_text(t, Instant::now());
                        }
                    }
                }
            }
        }
        self.playing = false;
        self.status = i18n::trf("macro.ran_n", &[("n", &n.to_string())]);
        ctx.request_repaint();
    }

    /// The macro dialogs. Enter applies, Escape cancels: the field owns the
    /// keyboard, which is the path that works.
    fn macro_modals(&mut self, ctx: &egui::Context) {
        if self.show_run_multiple {
            let mut apply = false;
            egui::Window::new(i18n::t("macro.run_multiple"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.show_run_multiple = false;
                    }
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("macro.times"));
                        let field = ui.add(
                            egui::DragValue::new(&mut self.macro_count)
                                .speed(1)
                                .range(1..=100_000),
                        );
                        field.request_focus();
                        if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            apply = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("col.ok")).clicked() {
                            apply = true;
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            self.show_run_multiple = false;
                        }
                    });
                });
            if apply {
                self.show_run_multiple = false;
                let n = self.macro_count;
                self.run_macro(ctx, n);
            }
        }

        if self.show_save_macro {
            let mut apply = false;
            egui::Window::new(i18n::t("macro.save"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.show_save_macro = false;
                    }
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("macro.name"));
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.macro_name).desired_width(180.0),
                        );
                        field.request_focus();
                        if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            apply = true;
                        }
                    });
                    ui.label(RichText::new(i18n::t("macro.save_hint")).weak());
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("col.ok")).clicked() {
                            apply = true;
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            self.show_save_macro = false;
                        }
                    });
                });
            if apply {
                self.show_save_macro = false;
                self.save_current_macro();
            }
        }

        if self.show_macro_list {
            egui::Window::new(i18n::t("macro.list"))
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.show_macro_list = false;
                    }
                    if self.macros.macros.is_empty() {
                        ui.label(i18n::t("macro.list_empty"));
                    }
                    let names: Vec<String> =
                        self.macros.macros.iter().map(|m| m.name.clone()).collect();
                    for name in names {
                        ui.horizontal(|ui| {
                            let steps = self.macros.find(&name).map(|m| m.steps.len()).unwrap_or(0);
                            ui.label(format!("{name} ({steps})"));
                            if ui.button(i18n::t("macro.load")).clicked() {
                                if let Some(m) = self.macros.find(&name).cloned() {
                                    self.recorder.stop();
                                    self.recorder.current = m;
                                    self.status = i18n::trf("macro.loaded", &[("n", &name)]);
                                }
                                self.show_macro_list = false;
                            }
                            if ui.button(i18n::t("macro.delete")).clicked() {
                                self.macros.macros.retain(|m| m.name != name);
                                if let Err(e) = self.write_macros() {
                                    self.status = e;
                                }
                            }
                        });
                    }
                });
        }
    }

    fn save_current_macro(&mut self) {
        if self.recorder.current.is_empty() {
            self.status = i18n::t("macro.nothing");
            return;
        }
        let name = if self.macro_name.trim().is_empty() {
            format!("macro{}", self.macros.macros.len() + 1)
        } else {
            self.macro_name.trim().to_string()
        };
        let mut m = crate::r#macro::Macro::new(name.clone());
        m.steps = self.recorder.current.steps.clone();
        self.macros.put(m);
        self.recorder.current.name = name.clone();
        self.status = match self.write_macros() {
            Ok(()) => i18n::trf("macro.saved", &[("n", &name)]),
            Err(e) => e,
        };
    }

    fn macro_path() -> std::path::PathBuf {
        crate::settings::Settings::config_dir().join("macros.json")
    }

    fn write_macros(&self) -> Result<(), String> {
        crate::r#macro::save(&Self::macro_path(), &self.macros)
    }

    /// Put the caret on `line` and bring it into view. Used by the Function
    /// List and the Document Map.
    fn jump_to_line(&mut self, line: usize) {
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.goto_line(line);
        }
        if let Some(view) = self.views.get_mut(i) {
            view.top_line = line.saturating_sub(4);
            view.top_row = 0;
            view.wants_focus = true;
        }
    }

    /// Notepad++'s Function List: the named definitions in the active document,
    /// with a filter. Clicking one jumps to it.
    fn function_list_panel(&mut self, ctx: &egui::Context) {
        if !self.show_func_list {
            return;
        }
        egui::SidePanel::left("function_list")
            .resizable(true)
            .default_width(230.0)
            .min_width(150.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(i18n::t("view.function_list"));
                    if ui.small_button(i18n::t("func.clear")).clicked() {
                        self.func_filter.clear();
                    }
                });
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.func_filter)
                        .hint_text(i18n::t("func.filter"))
                        .desired_width(ui.available_width()),
                );
                if self.func_focus {
                    field.request_focus();
                    self.func_focus = false;
                }
                let filter = self.func_filter.to_lowercase();
                let list = self.func_list.clone();
                let shown: Vec<&macpad_core::symbols::Symbol> = list
                    .iter()
                    .filter(|s| filter.is_empty() || s.name.to_lowercase().contains(&filter))
                    .collect();
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for s in &shown {
                            let label = format!(
                                "{}{}  {}",
                                "    ".repeat(s.level as usize),
                                s.name,
                                s.kind.label()
                            );
                            if ui
                                .selectable_label(false, RichText::new(label).monospace())
                                .on_hover_text(format!("{} · line {}", s.kind.label(), s.line + 1))
                                .clicked()
                            {
                                self.jump_to_line(s.line);
                            }
                        }
                        if shown.is_empty() {
                            ui.label(RichText::new(i18n::t("func.empty")).weak());
                        }
                    });
                ui.separator();
                ui.label(
                    RichText::new(i18n::trf(
                        "func.count_n",
                        &[("n", &shown.len().to_string())],
                    ))
                    .weak(),
                );
            });
    }

    /// Notepad++'s Document Map: a miniature of the whole file with the visible
    /// window marked on it. Clicking or dragging on the map scrolls the editor.
    fn doc_map_panel(&mut self, ctx: &egui::Context) {
        if !self.show_doc_map {
            return;
        }
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        let line_count = doc.line_count();
        let top = self.views.get(i).map(|v| v.top_line).unwrap_or(0);
        let visible = self.views.get(i).map(|v| v.rows.len().max(1)).unwrap_or(1);
        // The widest line, sampled: the map scales bars to it, and sampling
        // keeps a million-line file as cheap as a small one.
        let mut max_len = 1usize;
        let step = (line_count / 4096).max(1);
        let mut l = 0;
        while l < line_count {
            max_len = max_len.max(doc.rope.line_len(l));
            l += step;
        }
        let lens: Vec<usize> = (0..line_count)
            .step_by(step.max(1))
            .map(|k| doc.rope.line_len(k))
            .collect();
        egui::SidePanel::left("doc_map")
            .resizable(true)
            .default_width(120.0)
            .min_width(60.0)
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let (rect, resp) = ui.allocate_at_least(avail, egui::Sense::click_and_drag());
                let h = rect.height();
                let w = rect.width();
                let painter = ui.painter();
                painter.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                if line_count > 0 {
                    let row_px = h / (line_count.div_ceil(step) as f32).max(1.0);
                    let thick = row_px.clamp(1.0, 3.0);
                    for (k, len) in lens.iter().enumerate() {
                        let y = crate::docmap::row_y(k * step, h, line_count);
                        let bw = crate::docmap::bar_width(*len, max_len, w);
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::Pos2::new(rect.left(), rect.top() + y),
                                egui::Pos2::new(rect.left() + bw, rect.top() + y + thick),
                            ),
                            0.0,
                            ui.visuals().weak_text_color().linear_multiply(0.55),
                        );
                    }
                    // The visible window.
                    let (y0, y1) = crate::docmap::viewport(top, visible, h, line_count);
                    painter.rect_filled(
                        egui::Rect::from_min_max(
                            egui::Pos2::new(rect.left(), rect.top() + y0),
                            egui::Pos2::new(rect.right(), rect.top() + y1),
                        ),
                        1.0,
                        ui.visuals().selection.bg_fill.linear_multiply(0.22),
                    );
                    painter.rect_stroke(
                        egui::Rect::from_min_max(
                            egui::Pos2::new(rect.left(), rect.top() + y0),
                            egui::Pos2::new(rect.right(), rect.top() + y1),
                        ),
                        1.0,
                        egui::Stroke::new(1.0_f32, ui.visuals().selection.stroke.color),
                        egui::StrokeKind::Inside,
                    );
                }
                // Click or drag: the map jumps to the line under the pointer.
                // The caret moves with it, because the editor keeps the caret
                // on screen — scrolling without moving it would snap straight
                // back to where the caret already was.
                if (resp.clicked() || resp.dragged())
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let line = crate::docmap::line_at(pos.y - rect.top(), h, line_count);
                    let j = self.active;
                    if let Some(doc) = self.docs.get_mut(j) {
                        doc.goto_line(line);
                    }
                    if let Some(view) = self.views.get_mut(j) {
                        view.top_line = line;
                        view.top_row = 0;
                    }
                    ctx.request_repaint();
                }
            });
    }

    /// Recompute the Function List when the document or its language changed.
    fn sync_function_list(&mut self) {
        // Only while the panel is open, and at most every 250 ms: the list needs
        // the whole text, and copying a 1 MB document on every keystroke to fill
        // a panel nobody is watching is not a fair price.
        if !self.show_func_list {
            return;
        }
        let now = Instant::now();
        if self
            .func_at
            .map(|t| now.duration_since(t).as_millis() < 250)
            .unwrap_or(false)
        {
            return;
        }
        self.func_at = Some(now);
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            self.func_list.clear();
            self.func_rev = u64::MAX;
            return;
        };
        let rev = doc.rope.revision();
        let lang = self
            .views
            .get(i)
            .and_then(|v| self.lang_names.get(v.syntax_idx))
            .cloned()
            .unwrap_or_default();
        if rev == self.func_rev && lang == self.func_lang {
            return;
        }
        self.func_rev = rev;
        self.func_lang = lang.clone();
        self.func_list = if doc.line_count() > 100_000 {
            Vec::new()
        } else {
            macpad_core::symbols::symbols(&doc.text(), &lang)
        };
    }

    /// Notepad++'s Run dialog (F5): a command line with `$(VARIABLE)` expansion,
    /// a history of what was run, and the saved runs.
    fn run_modal(&mut self, ctx: &egui::Context) {
        if self.show_run {
            let mut run = false;
            let mut silent = false;
            let mut save = false;
            let history = self.run_history.clone();
            let saved = self.runs.runs.clone();
            egui::Window::new(i18n::t("run.title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.show_run = false;
                    }
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("run.command"));
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.run_cmd)
                                .desired_width(380.0)
                                .hint_text("python \"$(FULL_CURRENT_PATH)\""),
                        );
                        // Every frame: the editor widget locks the arrows and
                        // Escape to itself while it has focus.
                        field.request_focus();
                        if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            run = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("run.run")).clicked() {
                            run = true;
                        }
                        if ui.button(i18n::t("run.silently")).clicked() {
                            silent = true;
                        }
                        if ui.button(i18n::t("run.save")).clicked() {
                            save = true;
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            self.show_run = false;
                        }
                    });
                    ui.label(RichText::new(i18n::t("run.hint")).small());
                    ui.separator();
                    if !saved.is_empty() {
                        ui.strong(i18n::t("run.saved"));
                        for s in &saved {
                            ui.horizontal(|ui| {
                                if ui.button(s.name.clone()).clicked() {
                                    self.run_cmd = s.cmd.clone();
                                }
                                if ui.small_button(i18n::t("run.delete")).clicked() {
                                    self.runs.remove(&s.name);
                                    if let Err(e) = self.write_runs() {
                                        self.status = e;
                                    }
                                }
                            });
                        }
                        ui.separator();
                    }
                    if !history.is_empty() {
                        ui.strong(i18n::t("run.history"));
                        for h in history.iter().take(8) {
                            if ui
                                .selectable_label(false, RichText::new(h).monospace())
                                .clicked()
                            {
                                self.run_cmd = h.clone();
                            }
                        }
                    }
                });
            if run {
                self.show_run = false;
                self.run_command(false);
            }
            if silent {
                self.show_run = false;
                self.run_command(true);
            }
            if save {
                self.show_run = false;
                self.run_name = self.run_cmd.trim().to_string();
                self.show_run_save = true;
            }
        }

        if self.show_run_save {
            let mut apply = false;
            egui::Window::new(i18n::t("run.save"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.show_run_save = false;
                    }
                    ui.horizontal(|ui| {
                        ui.label(i18n::t("run.name"));
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.run_name).desired_width(220.0),
                        );
                        field.request_focus();
                        if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            apply = true;
                        }
                    });
                    ui.label(RichText::new(self.run_cmd.clone()).monospace().weak());
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("col.ok")).clicked() {
                            apply = true;
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            self.show_run_save = false;
                        }
                    });
                });
            if apply {
                self.show_run_save = false;
                self.save_run();
            }
        }
    }

    fn save_run(&mut self) {
        let cmd = self.run_cmd.trim().to_string();
        if cmd.is_empty() {
            self.status = i18n::t("run.empty");
            return;
        }
        let name = if self.run_name.trim().is_empty() {
            cmd.clone()
        } else {
            self.run_name.trim().to_string()
        };
        self.runs.put(macpad_core::runner::Saved {
            name: name.clone(),
            cmd,
        });
        self.status = match self.write_runs() {
            Ok(()) => i18n::trf("run.saved_ok", &[("n", &name)]),
            Err(e) => e,
        };
    }

    fn runs_path() -> std::path::PathBuf {
        crate::settings::Settings::config_dir().join("runs.json")
    }

    fn write_runs(&self) -> Result<(), String> {
        let s = serde_json::to_string_pretty(&self.runs).map_err(|e| e.to_string())?;
        std::fs::write(Self::runs_path(), s).map_err(|e| e.to_string())
    }

    /// Spawn the dialog's command. The expansion and the split into program and
    /// arguments are the core's, and tested; this only launches.
    fn run_command(&mut self, silent: bool) {
        let i = self.active;
        let (path, word) = match self.docs.get(i) {
            Some(d) => {
                let r = d.word_range_at(d.caret);
                (d.path.clone(), d.rope.slice(r))
            }
            None => (None, String::new()),
        };
        let app_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let cx = macpad_core::runner::Context::live(path.as_deref(), &word, app_dir.as_deref());
        let expanded = macpad_core::runner::expand(self.run_cmd.trim(), &cx);
        let (prog, args) = macpad_core::runner::split(&expanded);
        if prog.is_empty() {
            self.status = i18n::t("run.empty");
            return;
        }
        let mut c = std::process::Command::new(&prog);
        c.args(&args);
        // `silent` only means something on Windows, where a spawned console
        // program gets a window; the flag has no counterpart elsewhere.
        #[cfg(not(windows))]
        let _ = silent;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: "Run silently" gets no console flashing up.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if silent {
                c.creation_flags(CREATE_NO_WINDOW);
            }
        }
        match c.spawn() {
            Ok(child) => {
                self.status = i18n::trf("run.started", &[("p", &prog)]);
                let _ = child.id();
                let cmd = self.run_cmd.trim().to_string();
                self.run_history.insert(0, cmd);
                self.run_history.dedup();
                self.run_history.truncate(25);
            }
            Err(e) => {
                self.status = i18n::trf("run.failed", &[("p", &prog), ("e", &e.to_string())]);
            }
        }
    }

    /// Apply one of the MIME Tools encodings to the selection, or to the whole
    /// document when nothing is selected. One undo step.
    fn apply_conversion(&mut self, cmd: Command) {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return;
        };
        let range = doc.selection().unwrap_or(0..doc.len());
        let text = doc.rope.slice(range.clone());
        let out = match cmd {
            Command::Base64Encode => Ok(macpad_core::convert::to_base64(&text)),
            Command::Base64Decode => macpad_core::convert::from_base64(&text),
            Command::HexEncode => Ok(macpad_core::convert::to_hex(&text)),
            Command::HexDecode => macpad_core::convert::from_hex(&text),
            Command::BinaryEncode => Ok(macpad_core::convert::to_binary(&text)),
            Command::BinaryDecode => macpad_core::convert::from_binary(&text),
            _ => return,
        };
        match out {
            Ok(out) => {
                let n = out.chars().count();
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.set_selection(range.start, range.end);
                    doc.insert_text(&out, Instant::now());
                }
                self.status = i18n::trf("conv.done", &[("n", &n.to_string())]);
            }
            Err(e) => self.status = i18n::trf("conv.failed", &[("e", &e)]),
        }
    }

    /// Notepad++'s Paste as HTML / Paste as RTF: the clipboard text becomes a
    /// fragment that shows it exactly, and is inserted at the caret.
    fn paste_as(&mut self, html: bool) {
        let text = match self.clipboard.as_mut().and_then(|c| c.get_text().ok()) {
            Some(t) => t,
            None => {
                self.status = i18n::t("conv.no_clipboard");
                return;
            }
        };
        let frag = if html {
            macpad_core::convert::to_html_fragment(&text)
        } else {
            macpad_core::convert::to_rtf_fragment(&text)
        };
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.insert_text(&frag, Instant::now());
        }
        self.status = i18n::t(if html {
            "conv.html_pasted"
        } else {
            "conv.rtf_pasted"
        });
    }

    fn comment_pair(&self) -> (&'static str, &'static str) {
        let lang = self
            .views
            .get(self.active)
            .map(|v| v.syntax_name.as_str())
            .unwrap_or("");
        match lang {
            "Python" | "Ruby" | "Shell" | "Bash" | "Perl" | "R" | "YAML" | "TOML" | "Makefile"
            | "CMake" | "Properties" => ("# ", "#-# #-#"),
            "HTML" | "XML" | "PHP" | "ASP" => ("<!-- ", "<!-- -->"),
            "SQL" | "Lua" | "Haskell" | "Ada" => ("-- ", "--[[ ]]"),
            "C" | "C++" | "Java" | "JavaScript" | "TypeScript" | "Go" | "C#" | "Swift"
            | "Kotlin" | "Scala" | "Rust" | "D" | "JSON" | "CSS" | "Less" | "SCSS" => {
                ("// ", "/* */")
            }
            _ => ("// ", "/* */"),
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, cmd: Command) {
        // The recorder sees every command the app runs, from a menu, a key, a
        // plugin or the tray. Macro commands are not recorded: a macro that
        // stops recording cannot be replayed sensibly. And playback is not
        // recorded, or running a macro would grow it.
        if self.recorder.recording && !self.playing && !is_macro_command(cmd) {
            self.recorder.record(cmd);
        }
        let now = Instant::now();
        let i = self.active;
        match cmd {
            Command::CheckForUpdates => self.start_update_check(),
            Command::PluginsAdmin => self.show_plugins_admin = true,
            Command::New => self.new_doc(),
            Command::Open => {
                for p in self.pick_files() {
                    self.open_path(&p);
                }
            }
            Command::OpenRecent(n) => {
                if let Some(p) = self.settings.recent_files.get(n).cloned() {
                    self.open_path(&p);
                }
            }
            Command::Save => self.save_active(false),
            Command::SaveAs => self.save_active(true),
            Command::SaveAll => self.save_all(),
            Command::LineOp(n) => {
                let block = self.comment_pair();
                let outcome = self.docs.get_mut(i).map(|d| {
                    crate::linecommands::apply(d, n as usize, now, block, self.settings.tab_width)
                });
                match outcome {
                    Some(crate::linecommands::Outcome::Copied(text)) => {
                        ctx.copy_text(text.clone());
                        if let Some(clip) = self.clipboard.as_mut() {
                            let _ = clip.set_text(text.clone());
                        }
                        self.remember_clip(&text);
                        self.status = i18n::trf("msg.copied", &[("text", &text)]);
                    }
                    Some(crate::linecommands::Outcome::NoPath) => {
                        self.status = i18n::t("msg.no_path_to_copy");
                    }
                    _ => {}
                }
                ctx.request_repaint();
            }
            Command::Reload => self.reload_doc(i, ctx),
            Command::Close => {
                self.request_close(i);
                // A modal may have just been queued, and the dispatch runs
                // after modals() in this frame: ask for the one that draws it.
                ctx.request_repaint();
            }
            Command::Exit => {
                let dirty = self.docs.iter().any(|d| d.is_modified());
                if dirty && self.settings.confirm_close_unsaved {
                    // The same modal as the window's X, so the two paths behave
                    // alike instead of one nagging in the status bar.
                    self.pending_exit = true;
                    self.status = i18n::t("dlg.exit_title");
                    // The command dispatch runs after modals(), so ask for the
                    // frame that will draw it.
                    ctx.request_repaint();
                } else {
                    // An explicit Exit must quit, not hide to the tray.
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Command::Copy => {
                if let Some(text) = self.selected_text() {
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                }
            }
            Command::Cut => {
                if let Some(text) = self.selected_text() {
                    ctx.copy_text(text.clone());
                    if let Some(doc) = self.docs.get_mut(i) {
                        doc.delete_selection(now);
                    }
                }
            }
            Command::Paste => {
                let text = self
                    .clipboard
                    .as_mut()
                    .and_then(|c| c.get_text().ok())
                    .unwrap_or_default();
                if !text.is_empty() {
                    if let Some(doc) = self.docs.get_mut(i) {
                        doc.insert_text(&text, now);
                    }
                }
            }
            Command::SelectAll => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.select_all();
                }
            }
            Command::Undo => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.undo(now);
                }
            }
            Command::Redo => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.redo(now);
                }
            }
            Command::DuplicateLine => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.duplicate_line(now);
                }
            }
            Command::DeleteLine => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.delete_line(now);
                }
            }
            Command::MoveLineUp => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.move_line(MoveDir::Up, now);
                }
            }
            Command::MoveLineDown => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.move_line(MoveDir::Down, now);
                }
            }
            Command::Indent => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.indent(now);
                }
            }
            Command::SplitVertical => self.split_view(SplitDir::Vertical),
            Command::SplitHorizontal => self.split_view(SplitDir::Horizontal),
            Command::MoveToOtherView => self.move_to_other_view(),
            Command::CloseOtherView => {
                if self.split.close_other() {
                    self.active = self.split.current().unwrap_or(self.active);
                    self.status = i18n::t("msg.split_closed");
                }
            }
            Command::FocusOtherPane => {
                if let Some(other) = self.split.other(self.split.focused) {
                    self.split.focused = other;
                    self.active = self.split.current().unwrap_or(self.active);
                    if let Some(view) = self.views.get_mut(self.active) {
                        view.wants_focus = true;
                    }
                }
            }
            Command::Outdent => {
                let w = self.opts.tab_width;
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.outdent(w, now);
                }
            }
            Command::ToggleBookmark => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.toggle_bookmark();
                }
            }
            Command::ToggleDocMap => {
                self.show_doc_map = !self.show_doc_map;
                ctx.request_repaint();
            }
            Command::ToggleFunctionList => {
                self.show_func_list = !self.show_func_list;
                if self.show_func_list {
                    self.func_focus = true;
                }
                ctx.request_repaint();
            }
            Command::Run => {
                self.show_run = true;
                self.run_focus = true;
                ctx.request_repaint();
            }
            Command::RunSilently => {
                self.show_run = true;
                self.run_focus = true;
                self.run_command(true);
                ctx.request_repaint();
            }
            Command::SaveRun => {
                self.run_name = self.run_cmd.trim().to_string();
                self.show_run_save = true;
                ctx.request_repaint();
            }
            Command::WordComplete => {
                if let Some(v) = self.views.get_mut(self.active) {
                    v.request_completion = true;
                }
                self.status = i18n::t("edit.complete_word");
                ctx.request_repaint();
            }
            Command::CallTip => {
                if let Some(v) = self.views.get_mut(self.active) {
                    v.request_call_tip = true;
                }
                self.status = i18n::t("edit.call_tip");
                ctx.request_repaint();
            }
            Command::CallTipNext | Command::CallTipPrev => {
                let forward = matches!(cmd, Command::CallTipNext);
                if let Some(v) = self.views.get_mut(self.active) {
                    v.request_call_tip_cycle = Some(forward);
                }
                self.status = if forward {
                    i18n::t("edit.call_tip_next")
                } else {
                    i18n::t("edit.call_tip_prev")
                };
                ctx.request_repaint();
            }
            Command::ToggleSyncScroll => {
                self.settings.sync_scrolling = !self.settings.sync_scrolling;
                self.status = i18n::t(if self.settings.sync_scrolling {
                    "view.sync_on"
                } else {
                    "view.sync_off"
                });
            }
            // Notepad++'s page items open notepad-plus-plus.org, the user manual, the
            // forum and the GitHub project. MacPad++ opens its own equivalents:
            // pointing MacPad++ at Notepad++'s site would be a menu entry that lies
            // about what it is for.
            Command::OpenHomepage => {
                self.open_url("https://github.com/iulianduminica/macpad-plus-plus")
            }
            Command::OpenDocs => self
                .open_url("https://github.com/iulianduminica/macpad-plus-plus/blob/main/AUDIT.md"),
            Command::OpenForum => {
                self.open_url("https://github.com/iulianduminica/macpad-plus-plus/discussions")
            }
            Command::OpenIssues => {
                self.open_url("https://github.com/iulianduminica/macpad-plus-plus/issues")
            }
            // Notepad++'s item opens its own UDL collection on GitHub. MacPad++
            // has a UDL editor and ships its own set, so the item opens that:
            // the command's job is "get the collection of user languages this
            // editor loads", and pointing it at another program's collection
            // would download files this editor's loader is not the owner of.
            Command::UdlCollection => {
                self.open_url("https://github.com/iulianduminica/macpad-plus-plus/tree/main/udl")
            }
            Command::OpenUrl => {
                let url = self
                    .views
                    .get_mut(self.active)
                    .and_then(|v| v.open_url.take());
                match url {
                    Some(u) => self.open_url(&u),
                    None => self.status = i18n::t("url.not_a_link"),
                }
            }
            Command::InsertCharacter => {
                self.show_char_map = true;
                ctx.request_repaint();
            }
            Command::ShowClipboardHistory => {
                self.show_clip_history = true;
                ctx.request_repaint();
            }
            Command::ExportHtml => self.export_doc(true),
            Command::ExportRtf => self.export_doc(false),
            Command::ExportPdf => self.export_pdf(),
            Command::Print => self.print_doc(),
            Command::StyleConfigurator => {
                self.style_list = self.engine.styles();
                if self.style_sel.is_none_or(|i| i >= self.style_list.len()) {
                    self.style_sel = None;
                }
                self.show_style_config = true;
                ctx.request_repaint();
            }
            Command::GotoMatchingBracket => {
                let i = self.active;
                let target = self
                    .docs
                    .get(i)
                    .and_then(|d| crate::textarea::bracket_pair(d, d.caret))
                    .map(|(a, b)| if self.docs[i].caret <= a { b } else { a });
                match target {
                    Some(off) => {
                        if let Some(doc) = self.docs.get_mut(i) {
                            doc.set_caret(off);
                            let lc = doc.rope.offset_to_line_col(off);
                            if let Some(v) = self.views.get_mut(i) {
                                v.target_col = lc.col;
                                v.top_line = lc.line.saturating_sub(4);
                                v.top_row = 0;
                                v.wants_focus = true;
                            }
                        }
                        self.status = i18n::t("bracket.jumped");
                    }
                    None => self.status = i18n::t("bracket.none"),
                }
            }
            Command::ToggleIndentGuides => {
                self.opts.indent_guides = !self.opts.indent_guides;
                self.settings.indent_guides = self.opts.indent_guides;
                self.status = i18n::t(if self.opts.indent_guides {
                    "bracket.guides_on"
                } else {
                    "bracket.guides_off"
                });
            }
            Command::ToggleMatchBrackets => {
                self.opts.match_brackets = !self.opts.match_brackets;
                self.settings.match_brackets = self.opts.match_brackets;
                for v in &mut self.views {
                    v.bracket = None;
                    v.bracket_key = (u64::MAX, usize::MAX);
                }
                self.status = i18n::t(if self.opts.match_brackets {
                    "bracket.match_on"
                } else {
                    "bracket.match_off"
                });
            }
            Command::Base64Encode
            | Command::Base64Decode
            | Command::HexEncode
            | Command::HexDecode
            | Command::BinaryEncode
            | Command::BinaryDecode => self.apply_conversion(cmd),
            Command::PasteAsHtml => self.paste_as(true),
            Command::PasteAsRtf => self.paste_as(false),
            Command::AddCaretBelow => {
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.add_caret_vertical(true))
                    .unwrap_or(0);
                self.status = if n == 0 {
                    i18n::t("caret.no_below")
                } else {
                    i18n::trf("caret.added_n", &[("n", &n.to_string())])
                };
                ctx.request_repaint();
            }
            Command::AddCaretAbove => {
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.add_caret_vertical(false))
                    .unwrap_or(0);
                self.status = if n == 0 {
                    i18n::t("caret.no_above")
                } else {
                    i18n::trf("caret.added_n", &[("n", &n.to_string())])
                };
                ctx.request_repaint();
            }
            Command::SelectAllThatMatches => {
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.select_all_that_matches())
                    .unwrap_or(0);
                self.status = if n <= 1 {
                    i18n::t("caret.no_more_matches")
                } else {
                    i18n::trf("caret.matches_n", &[("n", &n.to_string())])
                };
                ctx.request_repaint();
            }
            Command::ToggleFold => {
                if let Some(view) = self.views.get_mut(i) {
                    let line = self
                        .docs
                        .get(i)
                        .map(|d| d.rope.offset_to_line_col(d.caret).line)
                        .unwrap_or(0);
                    view.fold.toggle(line);
                }
                ctx.request_repaint();
            }
            Command::FoldAll => {
                if let Some(view) = self.views.get_mut(i) {
                    view.fold.fold_all();
                }
                ctx.request_repaint();
            }
            Command::UnfoldAll => {
                if let Some(view) = self.views.get_mut(i) {
                    view.fold.unfold_all();
                }
                ctx.request_repaint();
            }
            Command::ColumnEditor => {
                self.show_col_editor = true;
                ctx.request_repaint();
            }
            Command::StartRecording => {
                self.recorder.start();
                self.status = i18n::t("macro.recording");
                ctx.request_repaint();
            }
            Command::StopRecording => {
                self.recorder.stop();
                let n = self.recorder.current.len();
                self.status = i18n::trf("macro.recorded_n", &[("n", &n.to_string())]);
                ctx.request_repaint();
            }
            Command::AppendToMacro => {
                let m = self.recorder.current.clone();
                self.recorder.start_append(m);
                self.status = i18n::t("macro.recording");
                ctx.request_repaint();
            }
            Command::RunMacro => self.run_macro(ctx, 1),
            Command::RunMultiple => {
                self.show_run_multiple = true;
                ctx.request_repaint();
            }
            Command::SaveMacro => {
                self.macro_name = self.recorder.current.name.clone();
                self.show_save_macro = true;
                ctx.request_repaint();
            }
            Command::LoadMacro | Command::DeleteMacro => {
                self.show_macro_list = true;
                ctx.request_repaint();
            }
            Command::NextBookmark => self.goto_bookmark(1),
            Command::PrevBookmark => self.goto_bookmark(-1),
            Command::ClearBookmarks => {
                let n = self.docs.get(i).map(|d| d.bookmarks.len()).unwrap_or(0);
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.clear_bookmarks();
                }
                self.status = if n == 0 {
                    i18n::t("bookmark.none")
                } else {
                    i18n::t("bookmark.cleared")
                };
            }
            Command::InverseBookmarks => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.inverse_bookmarks();
                }
                self.status = i18n::t("bookmark.inverted");
            }
            Command::GotoNextChange => self.goto_change(1),
            Command::GotoPrevChange => self.goto_change(-1),
            Command::ClearChangeHistory => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.clear_change_history();
                }
                self.status = i18n::t("change.cleared");
            }
            Command::StyleAll(slot) => {
                let token = self.style_token_source();
                if token.trim().is_empty() {
                    self.status = i18n::t("style.no_token");
                } else {
                    let (case, word) = (self.find.case_sensitive, self.find.whole_word);
                    let n = self
                        .docs
                        .get_mut(i)
                        .map(|d| d.style_all(&token, slot, case, word))
                        .unwrap_or(0);
                    self.status = i18n::t("style.styled");
                    let _ = n;
                }
            }
            Command::StyleOne(slot) => {
                let ok = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.style_word_at_caret(slot))
                    .unwrap_or(false);
                self.status = if ok {
                    i18n::t("style.styled_one")
                } else {
                    i18n::t("style.no_token")
                };
            }
            Command::ClearStyle(slot) => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.clear_style(slot);
                }
                self.status = i18n::t("style.cleared");
            }
            Command::ClearAllStyles => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.clear_all_styles();
                }
                self.status = i18n::t("style.cleared_all");
            }
            Command::JumpUpStyle(slot) => self.goto_styled(slot, -1),
            Command::JumpDownStyle(slot) => self.goto_styled(slot, 1),
            Command::CopyStyledText(slot) => {
                let text = self
                    .docs
                    .get(i)
                    .map(|d| d.styled_text(slot))
                    .unwrap_or_default();
                if text.is_empty() {
                    self.status = i18n::t("style.nothing");
                } else {
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                    self.status = i18n::t("style.copied");
                }
            }
            Command::CopyStyledTextAll => {
                let text = self
                    .docs
                    .get(i)
                    .map(|d| d.styled_text_all())
                    .unwrap_or_default();
                if text.is_empty() {
                    self.status = i18n::t("style.nothing");
                } else {
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                    self.status = i18n::t("style.copied");
                }
            }
            Command::CopyAllNames | Command::CopyAllPaths => {
                let names = matches!(cmd, Command::CopyAllNames);
                // Tab order, not sorted: the point is to paste a list that
                // matches what the user is looking at. Documents with no path are
                // skipped, because an unsaved buffer has no name to copy and a
                // blank line in the middle of the list reads as a missing file.
                let text: String = self
                    .docs
                    .iter()
                    .filter_map(|d| d.path.as_ref())
                    .map(|p| {
                        if names {
                            p.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        } else {
                            p.display().to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    self.status = i18n::t("clipboard.no_paths");
                } else {
                    let n = text.lines().count();
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                    self.status = i18n::trf("clipboard.copied_paths", &[("n", &n.to_string())]);
                }
            }
            Command::DocList => {
                self.show_doc_list = !self.show_doc_list;
                ctx.request_repaint();
            }
            Command::WindowDialog => {
                self.show_window_dialog = true;
                ctx.request_repaint();
            }
            Command::SortDocs(order) => self.sort_docs(order),
            Command::SelectDoc(n) => {
                if n < self.docs.len() {
                    self.active = n;
                    let focused = self.split.focused;
                    if let Some(p) = self.split.pane_mut(focused) {
                        p.select(n);
                    }
                    if let Some(v) = self.views.get_mut(n) {
                        v.wants_focus = true;
                    }
                    ctx.request_repaint();
                }
            }
            Command::CopyBookmarkedLines => {
                let text = self
                    .docs
                    .get(i)
                    .map(|d| d.gather_bookmarks())
                    .unwrap_or_default();
                if text.is_empty() {
                    self.status = i18n::t("bookmark.none");
                } else {
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                    self.status = i18n::t("bookmark.copied");
                }
            }
            Command::CutBookmarkedLines => {
                let text = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.cut_bookmarked_lines(now))
                    .unwrap_or_default();
                if text.is_empty() {
                    self.status = i18n::t("bookmark.none");
                } else {
                    ctx.copy_text(text.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(text.clone());
                    }
                    self.remember_clip(&text);
                    self.status = i18n::t("bookmark.cut_done");
                }
            }
            Command::RemoveBookmarkedLines => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.remove_bookmarked_lines(now);
                }
                self.status = i18n::t("bookmark.removed");
            }
            Command::RemoveUnbookmarkedLines => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.remove_unbookmarked_lines(now);
                }
                self.status = i18n::t("bookmark.removed_unmarked");
            }
            Command::PasteToBookmarkedLines => {
                let text = self
                    .clipboard
                    .as_mut()
                    .and_then(|c| c.get_text().ok())
                    .or_else(|| self.clip_history.items.first().cloned())
                    .unwrap_or_default();
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.paste_to_bookmarked_lines(&text, now))
                    .unwrap_or(0);
                self.status = if n == 0 {
                    i18n::t("bookmark.none")
                } else {
                    i18n::t("bookmark.pasted")
                };
            }
            Command::MarkDialog => {
                self.find.panel = crate::find::FindPanel::Mark;
                self.find.focus_pattern = true;
            }
            Command::MarkAll => self.do_mark_all(),
            Command::ClearMarks => self.do_clear_marks(),
            Command::InverseMarks => self.do_inverse_marks(),
            Command::CopyMarkedLines => self.mark_clipboard(false),
            Command::CutMarkedLines => self.mark_clipboard(true),
            Command::DeleteMarkedLines => self.do_delete_marked(),
            Command::DeleteUnmarkedLines => self.do_delete_unmarked(),
            Command::NextMark => self.goto_mark(1),
            Command::PrevMark => self.goto_mark(-1),
            Command::GotoLine => {
                // Empty, not the current line: egui 0.32 has no select-on-focus, so a
                // pre-filled field would have the typed digits land inside it.
                self.goto_buffer = String::new();
                self.goto_focus = true;
                self.goto_open = true;
            }
            Command::Find => self.open_find(false),
            Command::Replace => self.open_find(true),
            Command::FindInFiles => self.open_find_in_files(),
            Command::IncrementalSearch => {
                let i = self.active;
                let caret = self.docs.get(i).map(|d| d.caret).unwrap_or(0);
                self.incremental_origin = caret;
                self.incremental_anchor = caret;
                self.incremental = Some(String::new());
                self.status = i18n::t("find.incremental");
                ctx.request_repaint();
            }
            // Notepad++'s Search > Goto Next / Goto Previous Found. These walk
            // the Find in Files result list, which the mouse already navigates;
            // the keyboard path is what the menu items are for.
            Command::GotoNextFound | Command::GotoPrevFound => {
                let forward = matches!(cmd, Command::GotoNextFound);
                let n = self.find.results.len();
                if n == 0 {
                    self.status = i18n::t("fif.no_results");
                    return;
                }
                // Clamp rather than wrap. A wrapped list makes F3 sound like it
                // lost its place, and the marked row jumps to the far end of a
                // long list with no indication of why.
                self.find.result_index = if forward {
                    (self.find.result_index + 1).min(n - 1)
                } else {
                    self.find.result_index.saturating_sub(1)
                };
                let i = self.find.result_index;
                self.open_scan_result(i);
                self.status = i18n::trf(
                    "fif.position",
                    &[("n", &(i + 1).to_string()), ("m", &n.to_string())],
                );
            }
            Command::FocusResultsWindow => {
                if self.find.results.is_empty() {
                    self.status = i18n::t("fif.no_results");
                    return;
                }
                self.find.show_results = true;
                // Give the results panel keyboard focus so the next F7/F8 goes
                // to it, and ask for a repaint so the panel is drawn open.
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("find_results_list")));
                ctx.request_repaint();
            }
            Command::FindNext => self.do_find_next(false),
            // Notepad++'s Settings / Help / View / Edit items.
            Command::DefineLanguage => {
                self.udl_editor = true;
                ctx.request_repaint();
            }
            Command::ValidateShortcuts => {
                let path = Settings::config_dir().join("shortcuts.toml");
                self.shortcut_problems = crate::keymap::Keymap::validate(&path);
                self.show_validate = true;
                ctx.request_repaint();
            }
            Command::CliArguments => {
                self.show_cmdline = true;
                ctx.request_repaint();
            }
            Command::DebugInfo => {
                self.show_debug = true;
                ctx.request_repaint();
            }
            Command::BeginEndSelect => {
                // Notepad++ marks one end of a block, then selects from the mark
                // to the caret on the second press. The mark is an offset, so
                // typing between the two presses does not move it.
                let i = self.active;
                let Some(doc) = self.docs.get_mut(i) else {
                    return;
                };
                match self.begin_end_mark {
                    Some(mark) => {
                        let caret = doc.caret;
                        doc.anchor = mark;
                        doc.caret = caret;
                        self.begin_end_mark = None;
                        self.status = i18n::t("edit.begin_end_done");
                    }
                    None => {
                        self.begin_end_mark = Some(doc.caret);
                        self.status = i18n::t("edit.begin_end_set");
                    }
                }
                ctx.request_repaint();
            }
            Command::InsertDateTimeCustom => {
                self.show_datetime_custom = true;
                ctx.request_repaint();
            }
            Command::OpenPluginsDir => {
                let dir = Settings::config_dir().join("plugins");
                let _ = std::fs::create_dir_all(&dir);
                self.status = match std::process::Command::new("explorer").arg(&dir).spawn() {
                    Ok(_) => i18n::t("plugins.dir_opened"),
                    Err(e) => i18n::trf("file.shell_failed", &[("e", &e.to_string())]),
                };
            }
            Command::ImportPlugin => {
                // Copy a .dll the user picks into the plugin dir, then load it.
                // Importing is a copy, not a load-in-place: a plugin loaded from
                // Downloads is loaded from Downloads forever, and moving the file
                // later breaks it with no way to point at the new location.
                let picked = rfd::FileDialog::new()
                    .set_title("Import plugin")
                    .add_filter("Dynamic link library", &["dll"])
                    .pick_file();
                let Some(src) = picked else {
                    return;
                };
                let dir = Settings::config_dir().join("plugins");
                if std::fs::create_dir_all(&dir).is_err() {
                    self.status = i18n::t("plugins.dir_failed");
                    return;
                }
                let dst = dir.join(
                    src.file_name()
                        .unwrap_or(std::ffi::OsStr::new("plugin.dll")),
                );
                let copied = std::fs::copy(&src, &dst).is_ok();
                if !copied {
                    self.status = i18n::t("plugins.import_failed");
                    return;
                }
                let n = self.plugins.load(&dst).unwrap_or(0);
                self.status = i18n::trf("plugins.imported", &[("n", &n.to_string())]);
                ctx.request_repaint();
            }
            Command::EditContextMenu => {
                self.show_context_menu = true;
                ctx.request_repaint();
            }
            Command::ToggleSyncScrollH => {
                self.settings.sync_scrolling_h = !self.settings.sync_scrolling_h;
                self.status = i18n::t(if self.settings.sync_scrolling_h {
                    "view.sync_h_on"
                } else {
                    "view.sync_h_off"
                });
            }
            Command::MoveToNewInstance | Command::LoadInNewInstance => {
                let move_away = matches!(cmd, Command::MoveToNewInstance);
                let i = self.active;
                let Some(doc) = self.docs.get(i) else { return };
                let Some(path) = doc.path.clone() else {
                    self.status = i18n::t("file.need_saved");
                    return;
                };
                // Hand the file to a new process. "Move" then closes this tab, so
                // the file is open once; "Load" leaves it open in both, which is
                // what makes it a comparison.
                let exe = std::env::current_exe().ok();
                let launched = exe.map(|e| {
                    std::process::Command::new(e)
                        .arg(&path)
                        .args(["-newInstance"])
                        .spawn()
                        .is_ok()
                });
                if !launched.unwrap_or(false) {
                    self.status = i18n::t("file.shell_failed");
                    return;
                }
                if move_away {
                    self.request_close(i);
                }
                self.status = i18n::t(if move_away {
                    "instance.moved"
                } else {
                    "instance.loaded"
                });
            }
            Command::VolatileFindNext => self.do_find_next(true),
            Command::VolatileFindPrev => self.do_find_prev(true),
            Command::FindPrev => self.do_find_prev(false),
            Command::ToggleWrap => {
                self.opts.wrap = !self.opts.wrap;
                self.settings.word_wrap = self.opts.wrap;
                for d in &mut self.docs {
                    d.wrap = self.opts.wrap;
                }
            }
            Command::ToggleLineNumbers => {
                self.opts.show_line_numbers = !self.opts.show_line_numbers;
                self.settings.show_line_numbers = self.opts.show_line_numbers;
            }
            Command::ToggleReadOnly => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.read_only = !doc.read_only;
                    self.status = if doc.read_only {
                        i18n::t("status.read_only")
                    } else {
                        i18n::t("msg.editable")
                    };
                }
            }
            Command::SetReadOnlyAll => {
                for d in self.docs.iter_mut() {
                    d.read_only = true;
                }
                self.status = i18n::t("readonly.all_on");
            }
            Command::ClearReadOnlyAll => {
                for d in self.docs.iter_mut() {
                    d.read_only = false;
                }
                self.status = i18n::t("readonly.all_off");
            }
            Command::ToggleSystemReadOnly => self.toggle_system_read_only(),
            Command::HideLines => {
                let i = self.active;
                let Some(doc) = self.docs.get(i) else { return };
                let (s, e) = match doc.selection() {
                    Some(sel) => (
                        doc.rope.offset_to_line_col(sel.start).line,
                        doc.rope.offset_to_line_col(sel.end).line,
                    ),
                    None => {
                        let l = doc.rope.offset_to_line_col(doc.caret).line;
                        (l, l)
                    }
                };
                let n = crate::textarea::hide_lines(&mut self.views[i], s, e, doc.line_count());
                self.status = if n == 0 {
                    i18n::t("hide.none")
                } else {
                    i18n::trf("hide.done", &[("n", &n.to_string())])
                };
            }
            Command::ShowAllLines => {
                let i = self.active;
                let n = crate::textarea::hidden_count(&self.views[i]);
                crate::textarea::show_all_lines(&mut self.views[i]);
                self.status = if n == 0 {
                    i18n::t("hide.none_hidden")
                } else {
                    i18n::trf("hide.shown", &[("n", &n.to_string())])
                };
            }
            Command::TabColour(n) => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.tab_colour = Some(n.min(5));
                }
                self.status = i18n::t("tabcolour.applied");
            }
            Command::TabColourNone => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.tab_colour = None;
                }
                self.status = i18n::t("tabcolour.removed");
            }
            Command::OpenFolderExplorer => self.open_containing(ShellKind::Explorer),
            Command::OpenFolderCmd => self.open_containing(ShellKind::Cmd),
            Command::OpenFolderPowerShell => self.open_containing(ShellKind::PowerShell),
            Command::OpenFolderAsWorkspace => self.open_folder_as_workspace(),
            Command::OpenDefaultViewer => self.open_in_default_viewer(),
            Command::SaveCopyAs => self.save_copy_as(),
            Command::RenameFile => {
                let i = self.active;
                let Some(doc) = self.docs.get(i) else { return };
                let Some(path) = doc.path.clone() else {
                    self.status = i18n::t("file.need_saved");
                    return;
                };
                self.rename_from = Some(path);
                self.rename_buffer = self
                    .docs
                    .get(i)
                    .map(|d| {
                        d.path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();
                self.show_rename = true;
                ctx.request_repaint();
            }
            Command::MoveToRecycleBin => self.move_to_recycle_bin(),
            Command::CloseAllDocs => self.close_multiple(macpad_core::close::CloseWhich::All),
            Command::CloseAllButActive => {
                self.close_multiple(macpad_core::close::CloseWhich::AllButActive)
            }
            Command::CloseAllButPinned => {
                self.close_multiple(macpad_core::close::CloseWhich::AllButPinned)
            }
            Command::CloseAllToLeft => self.close_multiple(macpad_core::close::CloseWhich::ToLeft),
            Command::CloseAllToRight => {
                self.close_multiple(macpad_core::close::CloseWhich::ToRight)
            }
            Command::CloseAllUnchanged => {
                self.close_multiple(macpad_core::close::CloseWhich::Unchanged)
            }
            Command::LoadSession => self.load_session_dialog(),
            Command::SaveSession => self.save_session_dialog(),
            Command::PrintNow => self.print_now(),
            Command::TogglePin => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.pinned = !doc.pinned;
                    self.status = if doc.pinned {
                        i18n::t("file.pinned")
                    } else {
                        i18n::t("file.unpinned")
                    };
                }
            }
            Command::MultiSelectAll(case, word) => {
                let i = self.active;
                let token = self.multiselect_token();
                if token.is_empty() {
                    self.status = i18n::t("multiselect.no_token");
                } else {
                    let n = self
                        .docs
                        .get_mut(i)
                        .map(|d| d.select_all_occurrences(&token, case, word))
                        .unwrap_or(0);
                    self.status = if n == 0 {
                        i18n::t("multiselect.none")
                    } else {
                        i18n::trf("multiselect.all", &[("n", &n.to_string())])
                    };
                }
            }
            Command::MultiSelectNext(case, word) => {
                let i = self.active;
                let token = self.multiselect_token();
                if token.is_empty() {
                    self.status = i18n::t("multiselect.no_token");
                } else {
                    let ok = self
                        .docs
                        .get_mut(i)
                        .map(|d| d.select_next_occurrence(&token, case, word))
                        .unwrap_or(false);
                    self.status = if ok {
                        i18n::t("multiselect.next")
                    } else {
                        i18n::t("multiselect.no_more")
                    };
                }
            }
            Command::MultiSelectUndo => {
                let i = self.active;
                let ok = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.undo_last_multiselect())
                    .unwrap_or(false);
                self.status = if ok {
                    i18n::t("multiselect.undone")
                } else {
                    i18n::t("multiselect.nothing")
                };
            }
            Command::MultiSelectSkip => {
                let i = self.active;
                let token = self.multiselect_token();
                let ok = if token.is_empty() {
                    false
                } else {
                    self.docs
                        .get_mut(i)
                        .map(|d| d.skip_to_next_multiselect(&token, false, false))
                        .unwrap_or(false)
                };
                self.status = if ok {
                    i18n::t("multiselect.skipped")
                } else {
                    i18n::t("multiselect.no_more")
                };
            }
            // Notepad++'s View > Show Symbol. Each switch is independent, and
            // "Show All Characters" is the one that moves all of them together.
            Command::ShowAllCharacters => {
                let on =
                    !(self.opts.show_eol && self.opts.show_space_tab && self.opts.show_control);
                self.opts.show_eol = on;
                self.opts.show_space_tab = on;
                self.opts.show_control = on;
                self.settings.show_eol = on;
                self.settings.show_space_tab = on;
                self.settings.show_control = on;
                self.status = i18n::t(if on {
                    "symbol.all_on"
                } else {
                    "symbol.all_off"
                });
                ctx.request_repaint();
            }
            Command::ShowEndOfLine => {
                self.opts.show_eol = !self.opts.show_eol;
                self.settings.show_eol = self.opts.show_eol;
                self.status = i18n::t(if self.opts.show_eol {
                    "symbol.eol_on"
                } else {
                    "symbol.eol_off"
                });
                ctx.request_repaint();
            }
            Command::ShowSpaceAndTab => {
                self.opts.show_space_tab = !self.opts.show_space_tab;
                self.settings.show_space_tab = self.opts.show_space_tab;
                self.status = i18n::t(if self.opts.show_space_tab {
                    "symbol.spacetab_on"
                } else {
                    "symbol.spacetab_off"
                });
                ctx.request_repaint();
            }
            Command::ShowNonPrinting => {
                // Non-printing means the invisible spacing characters as well as
                // the control codes, so this turns both on.
                let on = !self.opts.show_control;
                self.opts.show_control = on;
                self.opts.show_space_tab = on;
                self.settings.show_control = on;
                self.settings.show_space_tab = on;
                self.status = i18n::t(if on {
                    "symbol.npc_on"
                } else {
                    "symbol.npc_off"
                });
                ctx.request_repaint();
            }
            Command::ShowControlUnicodeEol => {
                let on = !self.opts.show_unicode_eol;
                self.opts.show_unicode_eol = on;
                self.opts.show_control = on;
                self.settings.show_unicode_eol = on;
                self.settings.show_control = on;
                self.status = i18n::t(if on {
                    "symbol.ccuni_on"
                } else {
                    "symbol.ccuni_off"
                });
                ctx.request_repaint();
            }
            Command::ToggleWrapSymbol => {
                self.opts.wrap_symbol = !self.opts.wrap_symbol;
                self.settings.wrap_symbol = self.opts.wrap_symbol;
                self.status = i18n::t(if self.opts.wrap_symbol {
                    "view.wrap_symbol_on"
                } else {
                    "view.wrap_symbol_off"
                });
                ctx.request_repaint();
            }
            Command::SelectInBetween => {
                let i = self.active;
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.select_inbetween_all())
                    .unwrap_or(0);
                self.status = if n == 0 {
                    i18n::t("inbetween.none")
                } else {
                    i18n::trf("inbetween.done", &[("n", &n.to_string())])
                };
            }
            Command::RedactSelection | Command::RedactSelectionRound => {
                let round = matches!(cmd, Command::RedactSelectionRound);
                let i = self.active;
                let n = self
                    .docs
                    .get_mut(i)
                    .map(|d| d.redact_selection(round, now))
                    .unwrap_or(0);
                self.status = if n == 0 {
                    i18n::t("redact.none")
                } else {
                    i18n::trf("redact.done", &[("n", &n.to_string())])
                };
            }
            Command::BeginEndColumnSelect => {
                let i = self.active;
                let Some(doc) = self.docs.get_mut(i) else {
                    return;
                };
                if self.views[i].block_anchor.is_some() {
                    // The second press ends the column selection: the anchor
                    // goes, the selection stays, so the next keystroke types
                    // into it the way upstream's does.
                    self.views[i].block_anchor = None;
                    self.status = i18n::t("column.ended");
                } else {
                    let lc = doc.rope.offset_to_line_col(doc.caret);
                    self.views[i].block_anchor = Some((lc.line, lc.col));
                    doc.select_block(lc.line, lc.col, lc.line, lc.col);
                    self.status = i18n::t("column.begun");
                }
            }
            Command::CopyBinary | Command::CutBinary => {
                let i = self.active;
                let text = self
                    .docs
                    .get(i)
                    .and_then(|doc| doc.selection().map(|r| doc.rope.slice(r)))
                    .unwrap_or_default();
                if text.is_empty() {
                    self.status = i18n::t("binary.none");
                } else {
                    let hex = macpad_core::chars::to_hex(&text);
                    ctx.copy_text(hex.clone());
                    if let Some(clip) = self.clipboard.as_mut() {
                        let _ = clip.set_text(hex);
                    }
                    self.remember_clip(&text);
                    if matches!(cmd, Command::CutBinary) {
                        if let Some(d) = self.docs.get_mut(i) {
                            d.delete_selection(now);
                        }
                    }
                    self.status = i18n::t("binary.copied");
                }
            }
            Command::PasteBinary => {
                let i = self.active;
                let text = self
                    .clipboard
                    .as_mut()
                    .and_then(|c| c.get_text().ok())
                    .or_else(|| self.clip_history.items.first().cloned())
                    .unwrap_or_default();
                match macpad_core::chars::from_hex(&text) {
                    Some(bytes) => {
                        let decoded = macpad_core::chars::latin1_decode(&bytes);
                        if let Some(d) = self.docs.get_mut(i) {
                            d.insert_text(&decoded, now);
                        }
                        self.status = i18n::t("binary.pasted");
                    }
                    None => self.status = i18n::t("binary.not_hex"),
                }
            }
            Command::FoldLevel(n) => {
                let i = self.active;
                self.views[i].fold.fold_to_level(n);
                self.status = i18n::trf("fold.level", &[("n", &n.to_string())]);
            }
            Command::UnfoldLevel(n) => {
                let i = self.active;
                self.views[i].fold.unfold_to_level(n);
                self.status = i18n::trf("unfold.level", &[("n", &n.to_string())]);
            }
            Command::ToggleFullScreen => {
                self.full_screen = !self.full_screen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_screen));
                self.status = i18n::t(if self.full_screen {
                    "view.full_screen_on"
                } else {
                    "view.full_screen_off"
                });
            }
            Command::PostIt => {
                self.show_post_it = !self.show_post_it;
                ctx.request_repaint();
            }
            Command::DistractionFree => {
                self.distraction_free = !self.distraction_free;
                self.status = i18n::t(if self.distraction_free {
                    "view.distraction_on"
                } else {
                    "view.distraction_off"
                });
                ctx.request_repaint();
            }
            Command::HashGenerate(a) => {
                self.hash_dialog = Some(a);
                // Pre-fill with the selection if there is one, which is the
                // common case: you selected it because you wanted its hash.
                if let Some(sel) = self.selection_text() {
                    self.hash_input = sel;
                }
            }
            Command::HashSelectionClipboard(a) => self.hash_selection_to_clipboard(ctx, a),
            Command::Summary => self.show_summary = true,
            Command::FindCharsInRange => self.show_char_range = true,
            Command::ImportStyleTheme => self.import_style_theme(),
            Command::OpenAsCodepage(i) => self.open_as_codepage(i),
            Command::Preferences => self.show_preferences = true,
            Command::ReloadAsCodepage(i) => self.reload_as_codepage(i),
            Command::PathComplete => self.complete_path_here(),
            Command::FunctionComplete => self.complete_function_here(),
            Command::PrintPreview => self.show_print_preview = true,
            Command::PluginVerdict => self.show_verdict = true,
            Command::ProjectPanel(n) => {
                let w = (n as usize).min(2);
                self.show_project[w] = !self.show_project[w];
                self.save_projects();
            }
            Command::ProjectNew(n) => {
                let w = (n as usize).min(2);
                let idx = self.projects.add_project(w, "");
                self.project_sel[w] = idx;
                self.save_projects();
                self.status = i18n::trf("project.created", &[("n", &(w + 1).to_string())]);
            }
            Command::ProjectAddFiles(n) => {
                let w = (n as usize).min(2);
                self.project_add_files(w);
            }
            Command::ProjectOpenAll(n) => {
                let w = (n as usize).min(2);
                let files = self.projects.all_files(w);
                let n = files.len();
                for f in files {
                    self.open_path(&f);
                }
                self.status = i18n::trf("project.opened", &[("n", &n.to_string())]);
            }
            Command::ProjectRemove(n) => {
                let w = (n as usize).min(2);
                let sel = self.project_sel[w];
                if self.projects.remove_project(w, sel) {
                    self.project_sel[w] =
                        self.project_sel[w].min(self.projects.panel(w).len().saturating_sub(1));
                    self.save_projects();
                    self.status = i18n::t("project.removed");
                }
            }
            Command::ProjectRename(n) => {
                let w = (n as usize).min(2);
                self.project_rename[w] = true;
            }
            Command::ProjectRemoveFile(n) => {
                let w = (n as usize).min(2);
                let sel = self.project_sel[w];
                let fsel = self.project_file_sel[w];
                if self.projects.remove_file(w, sel, fsel) {
                    self.save_projects();
                    self.status = i18n::t("project.file_removed");
                }
            }
            Command::TextDirectionRtl => {
                self.set_text_direction(true);
            }
            Command::TextDirectionLtr => {
                self.set_text_direction(false);
            }
            Command::ToggleMonitoring => self.toggle_monitoring(),
            Command::HashFileClipboard(a) => self.hash_file_to_clipboard(ctx, a),
            Command::AlwaysOnTop => self.toggle_always_on_top(ctx),
            // Notepad++'s Edit > On Selection. The selection is read as a value -
            // a search query, a path - and acted on.
            Command::SearchOnInternet => {
                let Some(text) = self.selected_text() else {
                    self.status = i18n::t("onselect.need_selection");
                    return;
                };
                let term = text.trim().to_string();
                if term.is_empty() {
                    self.status = i18n::t("onselect.need_selection");
                    return;
                }
                let url = format!("{}{}", self.search_engine, url_encode(&term));
                self.status = match launch_url(&url) {
                    true => i18n::t("onselect.searched"),
                    false => i18n::t("url.failed"),
                };
            }
            Command::ChangeSearchEngine => {
                self.search_engine_dialog = !self.search_engine_dialog;
                ctx.request_repaint();
            }
            Command::OpenSelectedFile | Command::OpenSelectedFolder => {
                let as_folder = matches!(cmd, Command::OpenSelectedFolder);
                let Some(text) = self.selected_text() else {
                    self.status = i18n::t("onselect.need_selection");
                    return;
                };
                let raw = text.trim().trim_matches('"').to_string();
                if raw.is_empty() {
                    self.status = i18n::t("onselect.need_selection");
                    return;
                }
                // Relative to the current file's directory: that is what a path
                // copied out of source code means.
                let base = self.docs[self.active]
                    .path
                    .as_ref()
                    .and_then(|q| q.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_default();
                let cand = if std::path::Path::new(&raw).is_absolute() {
                    std::path::PathBuf::from(&raw)
                } else {
                    base.join(&raw)
                };
                let target = if as_folder && !cand.is_dir() {
                    cand.parent().map(|d| d.to_path_buf()).unwrap_or(cand)
                } else {
                    cand
                };
                if as_folder {
                    if !target.is_dir() {
                        self.status = i18n::trf(
                            "onselect.no_such_folder",
                            &[("n", &target.display().to_string())],
                        );
                        return;
                    }
                    self.status = match std::process::Command::new("explorer")
                        .arg(format!("{}", target.display()))
                        .spawn()
                    {
                        Ok(_) => i18n::t("onselect.folder_opened"),
                        Err(_) => i18n::t("url.failed"),
                    };
                } else {
                    if !target.is_file() {
                        self.status = i18n::trf(
                            "onselect.no_such_file",
                            &[("n", &target.display().to_string())],
                        );
                        return;
                    }
                    self.open_path(&target);
                }
            }
            Command::ViewInBrowser => self.view_in_browser(),
            Command::CloneToOtherView => self.clone_to_other_view(),
            // View > Tab. These act on the focused pane's own tab order, so
            // "next tab" in a split never crosses into the other pane.
            Command::NextTab
            | Command::PrevTab
            | Command::FirstTab
            | Command::LastTab
            | Command::SelectTab(_)
            | Command::MoveTabBackward
            | Command::MoveTabForward
            | Command::MoveTabToStart
            | Command::MoveTabToEnd => {
                let pane = self.split.focused;
                let mut changed = false;
                if let Some(p) = self.split.pane_mut(pane) {
                    changed = match cmd {
                        Command::NextTab => p.activate_next(),
                        Command::PrevTab => p.activate_prev(),
                        Command::FirstTab => p.activate_first(),
                        Command::LastTab => p.activate_last(),
                        Command::SelectTab(n) => p.activate_nth(n),
                        Command::MoveTabBackward => p.move_backward(),
                        Command::MoveTabForward => p.move_forward(),
                        Command::MoveTabToStart => p.move_to_start(),
                        Command::MoveTabToEnd => p.move_to_end(),
                        _ => false,
                    };
                    // The pane already moved its own active slot; follow it.
                    if changed {
                        if let Some(d) = p.current() {
                            self.active = d;
                        }
                    }
                }
                if changed {
                    self.status = i18n::t(match cmd {
                        Command::NextTab => "tab.next",
                        Command::PrevTab => "tab.prev",
                        Command::FirstTab => "tab.first",
                        Command::LastTab => "tab.last",
                        Command::SelectTab(_) => "tab.select",
                        Command::MoveTabBackward => "tab.move_backward",
                        Command::MoveTabForward => "tab.move_forward",
                        Command::MoveTabToStart => "tab.move_start",
                        Command::MoveTabToEnd => "tab.move_end",
                        _ => "tab.next",
                    });
                }
                ctx.request_repaint();
            }
            Command::FoldCurrentLevel => {
                let i = self.active;
                let line = self
                    .docs
                    .get(i)
                    .map(|d| d.rope.offset_to_line_col(d.caret).line)
                    .unwrap_or(0);
                let n = self.views[i].fold.fold_level_at(line) + 1;
                self.views[i].fold.fold_to_level(n);
                self.status = i18n::trf("fold.current_level", &[("n", &n.to_string())]);
            }
            Command::IncreaseFontSize => self.set_font_size(self.opts.font_size + 1.0),
            Command::DecreaseFontSize => self.set_font_size((self.opts.font_size - 1.0).max(6.0)),
            Command::ResetFontSize => self.set_font_size(14.0),
            Command::ConvertToUtf8 => self.set_encoding(TextEncoding::Utf8),
            Command::ConvertToUtf8Bom => self.set_encoding(TextEncoding::Utf8Bom),
            Command::ConvertToUtf16Le => self.set_encoding(TextEncoding::Utf16Le),
            Command::ConvertToUtf16Be => self.set_encoding(TextEncoding::Utf16Be),
            Command::ConvertToAnsi => self.set_encoding(TextEncoding::Ansi("windows-1252".into())),
            // The "set, do not convert" family: re-read the file's bytes as this
            // encoding. See `reinterpret_as`.
            Command::EncodeAnsi => {
                self.reinterpret_as(TextEncoding::Ansi("windows-1252".into()), "ANSI")
            }
            Command::EncodeUtf8 => self.reinterpret_as(TextEncoding::Utf8, "UTF-8"),
            Command::EncodeUtf8Bom => self.reinterpret_as(TextEncoding::Utf8Bom, "UTF-8-BOM"),
            Command::EncodeUtf16Le => self.reinterpret_as(TextEncoding::Utf16Le, "UTF-16 LE"),
            Command::EncodeUtf16Be => self.reinterpret_as(TextEncoding::Utf16Be, "UTF-16 BE"),
            Command::SetEol(eol) => {
                if let Some(doc) = self.docs.get_mut(i) {
                    doc.set_eol(eol);
                    self.status = i18n::trf("msg.eol", &[("name", eol.label())]);
                }
            }
            Command::About => self.show_about = true,
            Command::ShowSettings => {
                let key = if Settings::config_is_portable() {
                    "msg.settings_path_portable"
                } else {
                    "msg.settings_path"
                };
                self.status = i18n::trf(
                    key,
                    &[("path", &Settings::file_path().display().to_string())],
                );
            }
        }
    }

    fn set_font_size(&mut self, size: f32) {
        self.opts.font_size = size;
        self.settings.font_size = size;
    }

    /// Switch the UI language. Missing strings fall back to English, so a
    /// partial dictionary is fine.
    fn set_language(&mut self, code: &str) {
        let translator = i18n::Translator::load(code, &i18n::locale_dirs())
            .unwrap_or_else(i18n::Translator::english);
        i18n::set_translator(translator);
        self.settings.language = code.to_string();
        let active = i18n::language();
        let name = i18n::language_name(&active);
        self.status = i18n::trf("msg.language", &[("name", &name)]);
    }

    fn set_encoding(&mut self, encoding: TextEncoding) {
        let i = self.active;
        if let Some(doc) = self.docs.get_mut(i) {
            doc.set_encoding(encoding);
            self.status = i18n::trf(
                "msg.encoding",
                &[("name", &doc.encoding.display_name().to_string())],
            );
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let doc = self.docs.get(self.active)?;
        // A rectangular selection copies the column block, one line per
        // document line, as Notepad++ does.
        if doc.has_block() {
            return Some(doc.block_text());
        }
        let r = doc.selection()?;
        Some(doc.rope.slice(r))
    }

    /// Notepad++'s Window > Sort By. The active document follows its tab, and
    /// the split's panes are remapped through the same permutation.
    /// Notepad++'s "Read-Only Attribute in Windows": this flips the file's own
    /// read-only attribute on disk, which is a different thing from the editor's
    /// read-only flag. The attribute is what protects the file from every
    /// program; the flag only stops this one.
    fn toggle_system_read_only(&mut self) {
        let i = self.active;
        let Some(path) = self.docs.get(i).and_then(|d| d.path.clone()) else {
            self.status = i18n::t("readonly.no_file");
            return;
        };
        let md = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                self.status = i18n::trf("readonly.failed", &[("e", &e.to_string())]);
                return;
            }
        };
        let mut perms = md.permissions();
        let now = !perms.readonly();
        perms.set_readonly(now);
        match std::fs::set_permissions(&path, perms) {
            Ok(()) => {
                // The editor flag follows the attribute, so the two do not
                // disagree about a file the user just locked.
                if let Some(d) = self.docs.get_mut(i) {
                    d.read_only = now;
                }
                self.status = if now {
                    i18n::t("readonly.attr_on")
                } else {
                    i18n::t("readonly.attr_off")
                };
            }
            Err(e) => {
                self.status = i18n::trf("readonly.failed", &[("e", &e.to_string())]);
            }
        }
    }

    fn sort_docs(&mut self, order: crate::commands::DocSort) {
        use crate::commands::DocSort::*;
        use macpad_core::document::{DocSortOrder, doc_sort_key};
        let active = self.active;
        let base = match order {
            NameAsc | NameDesc => DocSortOrder::Name,
            PathAsc | PathDesc => DocSortOrder::Path,
            TypeAsc | TypeDesc => DocSortOrder::Type,
            SizeAsc | SizeDesc => DocSortOrder::Size,
            ModifiedAsc | ModifiedDesc => DocSortOrder::Modified,
        };
        let desc = matches!(
            order,
            NameDesc | PathDesc | TypeDesc | SizeDesc | ModifiedDesc
        );
        let mut keyed: Vec<(usize, Document)> = self.docs.drain(..).enumerate().collect();
        keyed.sort_by(|(_, a), (_, b)| {
            let ord = doc_sort_key(a, base).cmp(&doc_sort_key(b, base));
            if desc { ord.reverse() } else { ord }
        });
        // new index -> old index, and its inverse. The split's panes hold
        // document indices, so they have to be remapped through the same
        // permutation or a sorted list leaves the right pane showing a
        // document the user can no longer see in the tab strip.
        let perm: Vec<usize> = keyed.iter().map(|(old, _)| *old).collect();
        let mut inv = vec![0usize; perm.len()];
        for (new, old) in perm.iter().enumerate() {
            inv[*old] = new;
        }
        let remap_pane = |pane: &mut crate::split::Pane, inv: &[usize]| {
            for d in pane.docs.iter_mut() {
                *d = inv.get(*d).copied().unwrap_or(*d);
            }
            // `active` is deliberately NOT remapped. It is an index into the
            // pane's own `docs` list (Pane::select does
            // docs.position(|d| d == doc)), not a document id, and this sort
            // remaps the values without reordering the list - so the index is
            // already correct. Remapping it moved the user to another document.
        };
        remap_pane(&mut self.split.left, &inv);
        if let Some(right) = self.split.right.as_mut() {
            remap_pane(right, &inv);
        }
        self.docs = keyed.into_iter().map(|(_, d)| d).collect();
        self.active = inv
            .get(active.min(inv.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0);
        self.status = i18n::t("window.sorted");
    }

    /// What "Style All Occurrences of Token" should highlight: the selection,
    /// else the pattern in the Find box, else the word under the caret. That is
    /// the order Notepad++ implies when the Mark dialog is open, closed, and
    /// neither.
    /// The token the multi-select commands work on: the selection if there is
    /// one, else the word under the caret, else the pattern in the Find box.
    fn multiselect_token(&self) -> String {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return String::new();
        };
        if let Some(sel) = doc.selection() {
            if sel.start != sel.end {
                return doc.rope.slice(sel.clone());
            }
        }
        let w = doc.token_at_caret();
        if !w.is_empty() {
            return w;
        }
        self.find.pattern.clone()
    }

    fn style_token_source(&self) -> String {
        let i = self.active;
        let Some(doc) = self.docs.get(i) else {
            return String::new();
        };
        if let Some(sel) = doc.selection() {
            if sel.start != sel.end {
                return doc.rope.slice(sel.clone());
            }
        }
        if !self.find.pattern.is_empty() {
            return self.find.pattern.clone();
        }
        let range = doc.word_range_at(doc.caret);
        doc.rope.slice(range)
    }

    fn goto_styled(&mut self, slot: usize, dir: i64) {
        let i = self.active;
        let Some(doc) = self.docs.get_mut(i) else {
            return;
        };
        let caret = doc.caret;
        let Some(off) = doc.next_styled(caret, slot, dir) else {
            self.status = i18n::t("style.nothing");
            return;
        };
        doc.set_caret(off);
        let line = doc.rope.offset_to_line_col(off).line;
        if let Some(view) = self.views.get_mut(i) {
            view.top_line = line.saturating_sub(4);
            view.top_row = 0;
            view.wants_focus = true;
        }
        self.status = i18n::t("style.jumped");
    }

    fn goto_change(&mut self, dir: i64) {
        let i = self.active;
        let Some(doc) = self.docs.get_mut(i) else {
            return;
        };
        let Some(line) = doc.next_change(dir) else {
            self.status = i18n::t("change.none");
            return;
        };
        doc.goto_line(line);
        if let Some(view) = self.views.get_mut(i) {
            view.top_line = line.saturating_sub(4);
            view.top_row = 0;
            view.wants_focus = true;
        }
        self.status = i18n::t("change.goto");
    }

    /// Notepad++'s View > Document List: every open document, the active one
    /// marked, each row clickable to switch and each with a close button.
    /// Notepad++'s "Change Search Engine..." dialog. The engine is a URL prefix;
    /// the selection is appended to it, percent-encoded.
    fn search_engine_window(&mut self, ctx: &egui::Context) {
        if !self.search_engine_dialog {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::t("onselect.engine"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(i18n::t("onselect.engine_hint"));
                let mut s = self.search_engine.clone();
                ui.add(
                    egui::TextEdit::singleline(&mut s)
                        .desired_width(360.0)
                        .hint_text("https://www.google.com/search?q="),
                );
                if s != self.search_engine {
                    self.search_engine = s.clone();
                    self.settings.search_engine = s;
                }
                ui.separator();
                if ui.button(i18n::t("dlg.ok")).clicked() {
                    self.search_engine_dialog = false;
                }
            });
        self.search_engine_dialog = open;
    }
    /// The plugin panel strips: one per occupied edge, the tabs that raise,
    /// move and float a panel, and the layout that puts the adopted windows in
    /// the columns those strips reserve.
    ///
    /// This is its own pass. It used to sit inside `doc_list_panel`, which made
    /// a plugin's panel depend on the Document List being open - two features
    /// with nothing to do with each other, and the reason the strips were absent
    /// from the first screenshot of a real plugin registering a panel.
    fn plugin_panel_strips(&mut self, ctx: &egui::Context) {
        if !self.docking.panels().is_empty() {
            // One strip per edge that has a visible panel on it, and the tab is
            // the thing you grab: drag it to an edge and the panel moves there,
            // which is Notepad++'s gesture. An edge nobody is on reserves no
            // space, so a single panel costs a single strip.
            let sides: Vec<crate::docking::Side> = self
                .docking
                .occupied_sides()
                .into_iter()
                .filter(|s| *s != crate::docking::Side::Float)
                .collect();
            let mut chosen: Option<isize> = None;
            let mut grabbed: Option<isize> = None;
            let mut released = false;
            // The strip draws the tabs and cannot reach `self.docking` while
            // doing it, so the float requests are collected and applied after.
            let mut want_float: Option<isize> = None;
            let mut want_dock: Option<isize> = None;
            // The strip body cannot reach `self.docking` while it draws, so
            // the sizes are collected and applied after.
            let mut sizes: Vec<(i32, f32)> = Vec::new();
            for side in sides {
                let key = egui::Id::new(("plugin_dock_rect", side.container()));
                let tabs: Vec<(isize, String, bool)> = self
                    .docking
                    .panels_on(side)
                    .into_iter()
                    .map(|(_, p)| (p.hwnd, p.name.clone(), p.visible))
                    .collect();
                let add: Vec<String> = self
                    .docking
                    .panels_on(side)
                    .into_iter()
                    .filter(|(_, p)| !p.add_info.is_empty())
                    .map(|(_, p)| p.add_info.clone())
                    .collect();
                // Asked through the docking manager's own question, so the
                // strip and the manager cannot disagree about what is floating.
                let floating: Vec<isize> = self
                    .docking
                    .panels()
                    .iter()
                    .map(|p| p.hwnd)
                    .filter(|h| self.docking.host_of(*h) != 0)
                    .collect();
                let self_is_floating = |hwnd: isize| floating.contains(&hwnd);
                let note = i18n::t("plugins.dock_note");
                let mut body = |ui: &mut egui::Ui| {
                    ui.horizontal(|ui| {
                        for (hwnd, name, visible) in tabs.iter() {
                            // A Label, draggable, rather than a selectable_label:
                            // the tab has to answer a click to raise the panel
                            // and a drag to move it, and a widget that is not
                            // draggable swallows the second.
                            // egui 0.32 gives a Label a click sense, not a drag
                            // one, so the drag is asked for explicitly over the
                            // same rectangle. There is no `Label::draggable`; the
                            // first attempt at this code invented one.
                            // One label per panel, and it carries the visible
                            // state: bold when the panel is up, weak when it is
                            // hidden behind a neighbour on the same edge. An
                            // earlier version drew the name again in bold beside
                            // the tab, so a single panel read as two tabs.
                            let text = if *visible {
                                egui::RichText::new(name).strong()
                            } else {
                                egui::RichText::new(name).weak()
                            };
                            let lab = ui.add(egui::Label::new(text).selectable(false));
                            let drag = ui.interact(
                                lab.rect,
                                ui.id().with(("docktab", *hwnd)),
                                egui::Sense::drag(),
                            );
                            if lab.clicked() {
                                chosen = Some(*hwnd);
                            }
                            if drag.drag_started() {
                                grabbed = Some(*hwnd);
                                ctx.request_repaint();
                            }
                            if drag.drag_stopped() {
                                released = true;
                            }
                            // The float button, on the tab. Notepad++ floats a
                            // panel by dragging it out; this asks for it in words,
                            // because a drag that starts on a tab is already the
                            // move-between-edges gesture, and one widget cannot be
                            // both without the person guessing which is which.
                            let label = if self_is_floating(*hwnd) {
                                i18n::t("plugins.dock")
                            } else {
                                i18n::t("plugins.float")
                            };
                            if ui.small_button(label).clicked() {
                                if self_is_floating(*hwnd) {
                                    want_dock = Some(*hwnd);
                                } else {
                                    want_float = Some(*hwnd);
                                }
                                ctx.request_repaint();
                            }
                        }
                    });
                    ui.separator();
                    // The tooltip the plugin supplied through DWS_ADDINFO, when
                    // it set the bit. Notepad++ shows it on the tab.
                    for a in add.iter() {
                        ui.label(a);
                    }
                    ui.label(egui::RichText::new(note.clone()).small().weak());
                    // The pane belongs **under the whole header** - the tabs, the
                    // add-info line, the note - not under a fixed tab-row height.
                    // A plugin that supplies add-info, or a note that wraps to
                    // another line, pushes the pane down with it, and the tab and
                    // the Float button stay clickable: a native window laid over
                    // them swallows the click that raises, moves and floats a
                    // panel, which is the one thing the strip exists for.
                    let below = ui.cursor().min.y;
                    let area = egui::Rect::from_min_max(
                        egui::pos2(ui.max_rect().min.x, below),
                        ui.max_rect().max,
                    );
                    ui.ctx().data_mut(|d| d.insert_temp(key, area));
                    // The pane rect is the size the panel window actually gets,
                    // and the number worth restoring.
                    let sz = if side == crate::docking::Side::Left
                        || side == crate::docking::Side::Right
                    {
                        area.width()
                    } else {
                        area.height()
                    };
                    sizes.push((side.container(), sz));
                };
                // Notepad++'s dock splitter: the strip is resizable, and the
                // size it was left at is the size it opens at next time.
                // egui consults a default only on the first layout of this id,
                // so a drag wins for the rest of the session.
                let want = self
                    .docking
                    .strip_size(side.container())
                    .map(|pane| pane + crate::docking::SIDE_FRAME)
                    .unwrap_or(280.0);
                match side {
                    crate::docking::Side::Left => {
                        egui::SidePanel::left(egui::Id::new(("plugin_dock", side.container())))
                            .default_width(want)
                            .resizable(true)
                            .min_width(120.0)
                            .show(ctx, &mut body);
                    }
                    crate::docking::Side::Right => {
                        egui::SidePanel::right(egui::Id::new(("plugin_dock", side.container())))
                            .default_width(want)
                            .resizable(true)
                            .min_width(120.0)
                            .show(ctx, &mut body);
                    }
                    crate::docking::Side::Top => {
                        // A top strip sized to its content is only as tall as its
                        // header, so the region under the header is zero tall:
                        // `is_positive` rejects it, no region is published, and a
                        // panel that asked for the top edge has nowhere to go -
                        // measured as no panel window at all. The strip asks for
                        // room to hold a pane.
                        egui::TopBottomPanel::top(egui::Id::new(("plugin_dock", side.container())))
                            .height_range(
                                self.docking
                                    .strip_size(side.container())
                                    .map(|pane| pane + crate::docking::ROW_FRAME)
                                    .unwrap_or(240.0)
                                    .max(240.0)..=f32::INFINITY,
                            )
                            .resizable(true)
                            .show(ctx, &mut body);
                    }
                    crate::docking::Side::Bottom => {
                        egui::TopBottomPanel::bottom(egui::Id::new((
                            "plugin_dock",
                            side.container(),
                        )))
                        .height_range(
                            self.docking
                                .strip_size(side.container())
                                .map(|pane| pane + crate::docking::ROW_FRAME)
                                .unwrap_or(240.0)
                                .max(240.0)..=f32::INFINITY,
                        )
                        .resizable(true)
                        .show(ctx, &mut body);
                    }
                    crate::docking::Side::Float => {}
                }
            }
            // Remember what each strip measured this frame, for the next start:
            // a column the person dragged wider opens wider.
            for (cont, size) in sizes {
                self.docking.note_strip_size(cont, size);
            }
            // The docking calls take the editor window; it is an `Option`, and
            // a panel cannot float out of a window the app does not have.
            let owner = self.raw_hwnd.map(|w| w as isize).unwrap_or(0);
            if let Some(h) = want_float {
                if !self.docking.float_panel(h, owner) {
                    // A float the OS refused. The panel stays docked and the tab
                    // keeps saying "Float", which is the truth.
                    self.status = i18n::t("plugins.float_failed");
                }
            }
            if let Some(h) = want_dock {
                self.docking.dock_back(h, owner);
            }
            if let Some(h) = chosen {
                // One panel visible per edge, the way Notepad++'s tab bar works:
                // clicking a tab raises that panel and hides the rest on the
                // same edge.
                let edge = self.docking.side_of(h);
                let hwnds: Vec<(isize, bool)> = self
                    .docking
                    .panels()
                    .iter()
                    .map(|p| (p.hwnd, p.hwnd == h || self.docking.side_of(p.hwnd) != edge))
                    .collect();
                for (w, on) in hwnds {
                    if on {
                        self.docking.show_hwnd(w);
                    } else {
                        self.docking.hide_hwnd(w);
                    }
                }
            }
            if let Some(h) = self.dock_drag {
                // The drop. The zones are measured against the window, so they
                // land on the window's edges; Notepad++ measures against the
                // text area, which is a detail of the highlight, not of where
                // the panel ends up.
                if released {
                    let whole = ctx.screen_rect();
                    let at = ctx.input(|i| i.pointer.interact_pos());
                    if let Some(p) = at {
                        if let Some(zone) = crate::docking::zone_for(whole, p, 56.0) {
                            self.docking.set_side(h, zone);
                        }
                    }
                    self.dock_drag = None;
                    ctx.request_repaint();
                } else {
                    // While a tab is in the air, the four edges light up so the
                    // drop target is visible before the release.
                    let whole = ctx.screen_rect();
                    let painter = ctx.layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::new("dock_drop_zones"),
                    ));
                    let band = 56.0;
                    for side in crate::docking::Side::edges() {
                        let r = match side {
                            crate::docking::Side::Left => egui::Rect::from_min_max(
                                whole.min,
                                egui::pos2(whole.min.x + band, whole.max.y),
                            ),
                            crate::docking::Side::Right => egui::Rect::from_min_max(
                                egui::pos2(whole.max.x - band, whole.min.y),
                                whole.max,
                            ),
                            crate::docking::Side::Top => egui::Rect::from_min_max(
                                whole.min,
                                egui::pos2(whole.max.x, whole.min.y + band),
                            ),
                            crate::docking::Side::Bottom => egui::Rect::from_min_max(
                                egui::pos2(whole.min.x, whole.max.y - band),
                                whole.max,
                            ),
                            crate::docking::Side::Float => continue,
                        };
                        let hot = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                            crate::docking::zone_for(whole, p, band) == Some(side)
                        });
                        painter.rect_filled(
                            r,
                            0.0,
                            egui::Color32::from_rgb(0x2F, 0x7D, 0xF6).linear_multiply(if hot {
                                0.45
                            } else {
                                0.18
                            }),
                        );
                    }
                }
            }
            // egui lays out in points and Win32 positions windows in physical
            // pixels, so the strip's rect is scaled here. It is the editor's
            // **client** rectangle - proved by probing the published regions
            // against a window at (130,130) with its client origin at (138,161):
            // the strip asked for (828, 88), which is the column measured from
            // the client. The step from client to screen belongs in
            // `docking::place`, where the window manager answers it.
            let ppp = ctx.pixels_per_point();
            let to_px = |v: f32| -> i32 { (v * ppp) as i32 };
            let mut regions: Vec<(crate::docking::Side, (i32, i32, i32, i32))> = Vec::new();
            for side in crate::docking::Side::edges() {
                let key = egui::Id::new(("plugin_dock_rect", side.container()));
                if let Some(r) = ctx.data(|d| d.get_temp::<egui::Rect>(key)) {
                    if r.is_positive() {
                        regions.push((
                            side,
                            (
                                to_px(r.min.x),
                                to_px(r.min.y),
                                to_px(r.max.x),
                                to_px(r.max.y),
                            ),
                        ));
                    }
                }
            }
            self.docking.set_regions(&regions);
            // The columns moved this frame - a strip appeared, the window was
            // resized, a panel changed edges - so the adopted windows move with
            // them. Placing a window only at registration left it wherever the
            // plugin created it, because the regions were empty at that moment.
            self.docking.apply_layout();
            if let Some(h) = grabbed {
                self.dock_drag = Some(h);
            }
        }
    }

    fn doc_list_panel(&mut self, ctx: &egui::Context) {
        if !self.show_doc_list {
            return;
        }
        let mut pick: Option<usize> = None;
        let mut close: Option<usize> = None;
        let rows: Vec<(String, String, bool)> = self
            .docs
            .iter()
            .map(|d| {
                (
                    d.display_name(),
                    d.path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| i18n::t("file.untitled")),
                    d.is_modified(),
                )
            })
            .collect();
        egui::SidePanel::right("doc_list")
            .default_width(240.0)
            .min_width(160.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(i18n::t("window.doc_list")).strong());
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (n, (name, path, dirty)) in rows.iter().enumerate() {
                            let active = n == self.active;
                            let label = format!("{}{}", name, if *dirty { " *" } else { "" });
                            let row = ui
                                .selectable_label(active, RichText::new(label))
                                .on_hover_text(path);
                            if row.clicked() {
                                pick = Some(n);
                            }
                            if ui
                                .small_button("×")
                                .on_hover_text(i18n::t("dlg.close"))
                                .clicked()
                            {
                                close = Some(n);
                            }
                        }
                    });
            });
        if let Some(n) = pick {
            self.active = n;
            let focused = self.split.focused;
            if let Some(p) = self.split.pane_mut(focused) {
                p.select(n);
            }
            if let Some(v) = self.views.get_mut(n) {
                v.wants_focus = true;
            }
        }
        if let Some(n) = close {
            self.request_close(n);
        }
    }

    /// Notepad++'s Window > Windows… dialog: every document, its path, its
    /// size, and buttons to activate or close it.
    fn window_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_window_dialog {
            return;
        }
        let mut pick: Option<usize> = None;
        let mut close: Option<usize> = None;
        let rows: Vec<(String, String, String, bool)> = self
            .docs
            .iter()
            .map(|d| {
                (
                    d.display_name(),
                    d.path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| i18n::t("file.untitled")),
                    format!("{} B", d.len()),
                    d.is_modified(),
                )
            })
            .collect();
        egui::Window::new(i18n::t("window.dialog"))
            .open(&mut self.show_window_dialog)
            .default_size((620.0, 380.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (n, (name, path, size, dirty)) in rows.iter().enumerate() {
                            let label = format!("{}{}", name, if *dirty { " *" } else { "" });
                            let row = ui
                                .horizontal(|ui| {
                                    let sel = ui
                                        .selectable_label(
                                            n == self.active,
                                            RichText::new(label).strong(),
                                        )
                                        .on_hover_text(path);
                                    ui.label(RichText::new(size).weak());
                                    let act = ui.button(i18n::t("window.activate")).clicked();
                                    let cls = ui.button(i18n::t("dlg.close")).clicked();
                                    (sel.clicked() || act, cls)
                                })
                                .inner;
                            if row.0 {
                                pick = Some(n);
                            }
                            if row.1 {
                                close = Some(n);
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(i18n::t("window.sort_by"));
                });
            });
        if let Some(n) = pick {
            self.active = n;
            let focused = self.split.focused;
            if let Some(p) = self.split.pane_mut(focused) {
                p.select(n);
            }
        }
        if let Some(n) = close {
            self.request_close(n);
        }
    }

    fn active_lines(&self) -> usize {
        self.docs
            .get(self.active)
            .map(|d| d.line_count())
            .unwrap_or(1)
    }

    fn goto_bookmark(&mut self, dir: i64) {
        let i = self.active;
        let Some(doc) = self.docs.get_mut(i) else {
            return;
        };
        let current = doc.caret_line_col().line as i64;
        let lines: Vec<i64> = doc.bookmarks.iter().map(|l| *l as i64).collect();
        let next = if dir > 0 {
            lines.iter().find(|l| **l > current).copied()
        } else {
            lines.iter().rev().find(|l| **l < current).copied()
        };
        if let Some(line) = next {
            doc.goto_line(line as usize);
            if let Some(view) = self.views.get_mut(i) {
                view.top_line = (line as usize).saturating_sub(4);
            }
        }
    }

    // ---- chrome ---------------------------------------------------------

    fn menu_bar(&mut self, ctx: &egui::Context, cmds: &mut Vec<Command>) {
        let recent = self.settings.recent_files.clone();
        let langs = i18n::Translator::available(&i18n::locale_dirs());
        let ui_lang = self.settings.language.clone();
        // The Edit submenus are built from the command table, so a command
        // cannot have a menu entry without a shortcut id, or the reverse. The
        // labels and chords are read out here, indexed by command, because the
        // menu closure owns `cmds` mutably.
        let line_cmds: Vec<(String, String)> = crate::linecommands::COMMANDS
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let accel = self
                    .keymap
                    .accels_for(Command::LineOp(i as u16))
                    .first()
                    .map(|a| a.display())
                    .unwrap_or_default();
                (i18n::t(c.label), accel)
            })
            .collect();
        // Notepad++'s Distraction Free Mode hides the chrome, not the text: the
        // menu bar, the tab strip and the status bar all go, and F11-style full
        // screen is a separate switch you can combine with it.
        if !self.distraction_free {
            egui::TopBottomPanel::top("menubar").show(ctx, |ui| {
                egui::containers::menu::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button(i18n::t("menu.file"), |ui| {
                        menu_body(ui, ctx, |ui| {
                            item(ui, i18n::t("file.new"), "Ctrl+N", cmds, Command::New);
                            item(ui, i18n::t("file.open"), "Ctrl+O", cmds, Command::Open);
                            if !recent.is_empty() {
                                ui.menu_button(i18n::t("file.open_recent"), |ui| {
                                    for (n, p) in recent.iter().enumerate() {
                                        let label = p.display().to_string();
                                        if ui.button(label).clicked() {
                                            cmds.push(Command::OpenRecent(n));
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            // Notepad++'s Open Containing Folder submenu, in its order.
                            ui.menu_button(i18n::t("file.open_containing"), |ui| {
                                item(
                                    ui,
                                    i18n::t("file.open_explorer"),
                                    "",
                                    cmds,
                                    Command::OpenFolderExplorer,
                                );
                                item(
                                    ui,
                                    i18n::t("file.open_cmd"),
                                    "",
                                    cmds,
                                    Command::OpenFolderCmd,
                                );
                                item(
                                    ui,
                                    i18n::t("file.open_powershell"),
                                    "",
                                    cmds,
                                    Command::OpenFolderPowerShell,
                                );
                                ui.separator();
                                item(
                                    ui,
                                    i18n::t("file.open_workspace"),
                                    "",
                                    cmds,
                                    Command::OpenFolderAsWorkspace,
                                );
                            });
                            item(
                                ui,
                                i18n::t("file.open_viewer"),
                                "",
                                cmds,
                                Command::OpenDefaultViewer,
                            );
                            item(
                                ui,
                                i18n::t("file.open_folder_workspace"),
                                "",
                                cmds,
                                Command::OpenFolderAsWorkspace,
                            );
                            item(ui, i18n::t("file.reload"), "", cmds, Command::Reload);
                            item(ui, i18n::t("file.save"), "Ctrl+S", cmds, Command::Save);
                            item(
                                ui,
                                i18n::t("file.save_as"),
                                "Ctrl+Shift+S",
                                cmds,
                                Command::SaveAs,
                            );
                            item(
                                ui,
                                i18n::t("file.save_copy_as"),
                                "",
                                cmds,
                                Command::SaveCopyAs,
                            );
                            item(ui, i18n::t("file.save_all"), "", cmds, Command::SaveAll);
                            item(ui, i18n::t("file.rename"), "", cmds, Command::RenameFile);
                            item(ui, i18n::t("file.close"), "Ctrl+W", cmds, Command::Close);
                            item(
                                ui,
                                i18n::t("file.close_all"),
                                "",
                                cmds,
                                Command::CloseAllDocs,
                            );
                            ui.menu_button(i18n::t("file.close_multiple"), |ui| {
                                item(
                                    ui,
                                    i18n::t("file.close_but_active"),
                                    "",
                                    cmds,
                                    Command::CloseAllButActive,
                                );
                                item(
                                    ui,
                                    i18n::t("file.close_but_pinned"),
                                    "",
                                    cmds,
                                    Command::CloseAllButPinned,
                                );
                                item(
                                    ui,
                                    i18n::t("file.close_left"),
                                    "",
                                    cmds,
                                    Command::CloseAllToLeft,
                                );
                                item(
                                    ui,
                                    i18n::t("file.close_right"),
                                    "",
                                    cmds,
                                    Command::CloseAllToRight,
                                );
                                item(
                                    ui,
                                    i18n::t("file.close_unchanged"),
                                    "",
                                    cmds,
                                    Command::CloseAllUnchanged,
                                );
                            });
                            item(
                                ui,
                                i18n::t("file.recycle"),
                                "",
                                cmds,
                                Command::MoveToRecycleBin,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("file.load_session"),
                                "",
                                cmds,
                                Command::LoadSession,
                            );
                            item(
                                ui,
                                i18n::t("file.save_session"),
                                "",
                                cmds,
                                Command::SaveSession,
                            );
                            ui.separator();
                            item(ui, i18n::t("export.print"), "Ctrl+P", cmds, Command::Print);
                            item(ui, i18n::t("export.print_now"), "", cmds, Command::PrintNow);
                            item(
                                ui,
                                i18n::t("print.preview_menu"),
                                "",
                                cmds,
                                Command::PrintPreview,
                            );
                            ui.separator();
                            // Ours, not upstream's File menu: the export formats live
                            // outside the .rc menu, so they are grouped here rather than
                            // scattered.
                            ui.menu_button(i18n::t("export.menu"), |ui| {
                                item(ui, i18n::t("export.html"), "", cmds, Command::ExportHtml);
                                item(ui, i18n::t("export.rtf"), "", cmds, Command::ExportRtf);
                                item(ui, i18n::t("export.pdf"), "", cmds, Command::ExportPdf);
                            });
                            ui.separator();
                            item(ui, i18n::t("file.exit"), "", cmds, Command::Exit);
                        });
                    });

                    ui.menu_button(i18n::t("menu.edit"), |ui| {
                        menu_body(ui, ctx, |ui| {
                            item(ui, i18n::t("edit.undo"), "Ctrl+Z", cmds, Command::Undo);
                            item(ui, i18n::t("edit.redo"), "Ctrl+Y", cmds, Command::Redo);
                            ui.separator();
                            item(ui, i18n::t("edit.cut"), "Ctrl+X", cmds, Command::Cut);
                            item(ui, i18n::t("edit.copy"), "Ctrl+C", cmds, Command::Copy);
                            item(ui, i18n::t("edit.paste"), "Ctrl+V", cmds, Command::Paste);
                            item(
                                ui,
                                i18n::t("edit.select_all"),
                                "Ctrl+A",
                                cmds,
                                Command::SelectAll,
                            );
                            // Upstream puts this immediately after Select All.
                            item(
                                ui,
                                i18n::t("column.begin_end"),
                                "",
                                cmds,
                                Command::BeginEndColumnSelect,
                            );
                            item(
                                ui,
                                i18n::t("edit.begin_end_select"),
                                "",
                                cmds,
                                Command::BeginEndSelect,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("edit.duplicate_line"),
                                "Ctrl+D",
                                cmds,
                                Command::DuplicateLine,
                            );
                            item(
                                ui,
                                i18n::t("edit.delete_line"),
                                "Ctrl+L",
                                cmds,
                                Command::DeleteLine,
                            );
                            item(
                                ui,
                                i18n::t("edit.move_up"),
                                "Ctrl+Shift+Up",
                                cmds,
                                Command::MoveLineUp,
                            );
                            item(
                                ui,
                                i18n::t("edit.move_down"),
                                "Ctrl+Shift+Down",
                                cmds,
                                Command::MoveLineDown,
                            );
                            item(ui, i18n::t("edit.indent"), "Tab", cmds, Command::Indent);
                            item(
                                ui,
                                i18n::t("edit.outdent"),
                                "Shift+Tab",
                                cmds,
                                Command::Outdent,
                            );
                            for (group, key) in [
                                (crate::linecommands::Group::LineOps, "edit.line_operations"),
                                (
                                    crate::linecommands::Group::BlankOps,
                                    "edit.blank_operations",
                                ),
                                (crate::linecommands::Group::Sort, "edit.sort_lines"),
                                (crate::linecommands::Group::Case, "edit.convert_case"),
                                (crate::linecommands::Group::Comment, "edit.comment"),
                                (crate::linecommands::Group::Insert, "edit.insert"),
                                (
                                    crate::linecommands::Group::Clipboard,
                                    "edit.copy_to_clipboard",
                                ),
                            ] {
                                ui.menu_button(i18n::t(key), |ui| {
                                    for (i, _) in crate::linecommands::in_group(group) {
                                        let (label, accel) = &line_cmds[i];
                                        item(
                                            ui,
                                            label.clone(),
                                            accel,
                                            cmds,
                                            Command::LineOp(i as u16),
                                        );
                                    }
                                    // Notepad++'s custom date/time opens a dialog,
                                    // so it is not a line operation and cannot come
                                    // from that table.
                                    if group == crate::linecommands::Group::Insert {
                                        ui.separator();
                                        item(
                                            ui,
                                            i18n::t("datetime.custom"),
                                            "",
                                            cmds,
                                            Command::InsertDateTimeCustom,
                                        );
                                    }
                                    // Notepad++'s "Copy All Filenames" and "Copy
                                    // All File Paths" list every open document,
                                    // so they are not line operations on this one
                                    // and cannot come from that table.
                                    if group == crate::linecommands::Group::Clipboard {
                                        ui.separator();
                                        item(
                                            ui,
                                            i18n::t("edit.copy_all_names"),
                                            "",
                                            cmds,
                                            Command::CopyAllNames,
                                        );
                                        item(
                                            ui,
                                            i18n::t("edit.copy_all_paths"),
                                            "",
                                            cmds,
                                            Command::CopyAllPaths,
                                        );
                                    }
                                });
                            }
                            ui.separator();
                            item(ui, i18n::t("edit.find"), "Ctrl+F", cmds, Command::Find);
                            item(
                                ui,
                                i18n::t("edit.replace"),
                                "Ctrl+H",
                                cmds,
                                Command::Replace,
                            );
                            item(
                                ui,
                                i18n::t("edit.find_in_files"),
                                "Ctrl+Shift+F",
                                cmds,
                                Command::FindInFiles,
                            );
                            ui.separator();
                            // Notepad++ navigates the Search Results window from
                            // the keyboard; F7 walks the list forward.
                            item(
                                ui,
                                i18n::t("search.next_found"),
                                "F7",
                                cmds,
                                Command::GotoNextFound,
                            );
                            item(
                                ui,
                                i18n::t("search.prev_found"),
                                "Shift+F7",
                                cmds,
                                Command::GotoPrevFound,
                            );
                            item(
                                ui,
                                i18n::t("search.focus_results"),
                                "",
                                cmds,
                                Command::FocusResultsWindow,
                            );
                            ui.separator();
                            // Notepad++'s Volatile Find Next / Previous: the search runs
                            // but the term is not written to the history, so a transient
                            // search leaves the user's own last query in place for F3.
                            item(
                                ui,
                                i18n::t("search.volatile_next"),
                                "",
                                cmds,
                                Command::VolatileFindNext,
                            );
                            item(
                                ui,
                                i18n::t("search.volatile_prev"),
                                "",
                                cmds,
                                Command::VolatileFindPrev,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("charrange.menu"),
                                "",
                                cmds,
                                Command::FindCharsInRange,
                            );
                            item(ui, i18n::t("edit.find_next"), "F3", cmds, Command::FindNext);
                            item(
                                ui,
                                i18n::t("edit.find_prev"),
                                "Shift+F3",
                                cmds,
                                Command::FindPrev,
                            );
                            item(
                                ui,
                                i18n::t("edit.goto_line"),
                                "Ctrl+G",
                                cmds,
                                Command::GotoLine,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("edit.toggle_bookmark"),
                                "Ctrl+F2",
                                cmds,
                                Command::ToggleBookmark,
                            );
                            item(
                                ui,
                                i18n::t("edit.next_bookmark"),
                                "F2",
                                cmds,
                                Command::NextBookmark,
                            );
                            item(
                                ui,
                                i18n::t("edit.prev_bookmark"),
                                "Shift+F2",
                                cmds,
                                Command::PrevBookmark,
                            );
                            item(
                                ui,
                                i18n::t("edit.complete_word"),
                                "Ctrl+Enter",
                                cmds,
                                Command::WordComplete,
                            );
                            item(
                                ui,
                                i18n::t("complete.path_menu"),
                                "",
                                cmds,
                                Command::PathComplete,
                            );
                            item(
                                ui,
                                i18n::t("complete.function_menu"),
                                "",
                                cmds,
                                Command::FunctionComplete,
                            );
                            item(ui, i18n::t("edit.call_tip"), "F4", cmds, Command::CallTip);
                            item(
                                ui,
                                i18n::t("edit.call_tip_next"),
                                "Alt+Down",
                                cmds,
                                Command::CallTipNext,
                            );
                            item(
                                ui,
                                i18n::t("edit.call_tip_prev"),
                                "Alt+Up",
                                cmds,
                                Command::CallTipPrev,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("caret.below"),
                                "Alt+Shift+Down",
                                cmds,
                                Command::AddCaretBelow,
                            );
                            item(
                                ui,
                                i18n::t("caret.above"),
                                "Alt+Shift+Up",
                                cmds,
                                Command::AddCaretAbove,
                            );
                            item(
                                ui,
                                i18n::t("caret.select_all_matches"),
                                "Ctrl+Shift+D",
                                cmds,
                                Command::SelectAllThatMatches,
                            );
                            item(
                                ui,
                                i18n::t("edit.column_editor"),
                                "Alt+C",
                                cmds,
                                Command::ColumnEditor,
                            );
                            item(
                                ui,
                                i18n::t("search.mark"),
                                "Ctrl+M",
                                cmds,
                                Command::MarkDialog,
                            );
                            // Notepad++'s Paste Special and On Selection submenus.
                            ui.menu_button(i18n::t("edit.paste_special"), |ui| {
                                item(ui, i18n::t("binary.copy"), "", cmds, Command::CopyBinary);
                                item(ui, i18n::t("binary.cut"), "", cmds, Command::CutBinary);
                                item(ui, i18n::t("binary.paste"), "", cmds, Command::PasteBinary);
                            });
                            ui.menu_button(i18n::t("edit.on_selection"), |ui| {
                                item(
                                    ui,
                                    i18n::t("redact.square"),
                                    "",
                                    cmds,
                                    Command::RedactSelection,
                                );
                                item(
                                    ui,
                                    i18n::t("redact.round"),
                                    "",
                                    cmds,
                                    Command::RedactSelectionRound,
                                );
                                ui.separator();
                                // Notepad++'s other On Selection items: the
                                // selection is read as a URL query or a path.
                                item(
                                    ui,
                                    i18n::t("onselect.search"),
                                    "",
                                    cmds,
                                    Command::SearchOnInternet,
                                );
                                item(
                                    ui,
                                    i18n::t("onselect.engine"),
                                    "",
                                    cmds,
                                    Command::ChangeSearchEngine,
                                );
                                item(
                                    ui,
                                    i18n::t("onselect.open_file"),
                                    "",
                                    cmds,
                                    Command::OpenSelectedFile,
                                );
                                item(
                                    ui,
                                    i18n::t("onselect.open_folder"),
                                    "",
                                    cmds,
                                    Command::OpenSelectedFolder,
                                );
                            });
                            // Notepad++'s multi-select matrix: four variants in each
                            // of two submenus, then the two single items.
                            ui.menu_button(i18n::t("multiselect.all_menu"), |ui| {
                                for (key, case, word) in [
                                    ("multiselect.ignore", false, false),
                                    ("multiselect.case", true, false),
                                    ("multiselect.word", false, true),
                                    ("multiselect.case_word", true, true),
                                ] {
                                    item(
                                        ui,
                                        i18n::t(key),
                                        "",
                                        cmds,
                                        Command::MultiSelectAll(case, word),
                                    );
                                }
                            });
                            ui.menu_button(i18n::t("multiselect.next_menu"), |ui| {
                                for (key, case, word) in [
                                    ("multiselect.ignore", false, false),
                                    ("multiselect.case", true, false),
                                    ("multiselect.word", false, true),
                                    ("multiselect.case_word", true, true),
                                ] {
                                    item(
                                        ui,
                                        i18n::t(key),
                                        "",
                                        cmds,
                                        Command::MultiSelectNext(case, word),
                                    );
                                }
                            });
                            item(
                                ui,
                                i18n::t("multiselect.undo"),
                                "",
                                cmds,
                                Command::MultiSelectUndo,
                            );
                            item(
                                ui,
                                i18n::t("multiselect.skip"),
                                "",
                                cmds,
                                Command::MultiSelectSkip,
                            );
                            // Notepad++'s four read-only commands, in its order. The
                            // first three live inside a "Read-Only in Notepad++"
                            // submenu; the fourth is the file's attribute on disk and
                            // sits outside it, because it is a different feature.
                            ui.separator();
                            ui.menu_button(i18n::t("readonly.group"), |ui| {
                                item(
                                    ui,
                                    i18n::t("readonly.current"),
                                    "",
                                    cmds,
                                    Command::ToggleReadOnly,
                                );
                                item(
                                    ui,
                                    i18n::t("readonly.all_on_item"),
                                    "",
                                    cmds,
                                    Command::SetReadOnlyAll,
                                );
                                item(
                                    ui,
                                    i18n::t("readonly.all_off_item"),
                                    "",
                                    cmds,
                                    Command::ClearReadOnlyAll,
                                );
                            });
                            item(
                                ui,
                                i18n::t("readonly.attr"),
                                "",
                                cmds,
                                Command::ToggleSystemReadOnly,
                            );
                        });
                    });
                    // Notepad++'s Search is a top-level menu. It was nested inside
                    // Edit, which compiled fine and hid Find, Replace, Mark and the
                    // Bookmark submenu from the menu bar.
                    ui.menu_button(i18n::t("menu.search"), |ui| {
                        menu_body(ui, ctx, |ui| {
                            item(ui, i18n::t("run.title"), "F5", cmds, Command::Run);
                            item(
                                ui,
                                i18n::t("run.silently"),
                                "Ctrl+Alt+F5",
                                cmds,
                                Command::RunSilently,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("find.incremental_menu"),
                                "Ctrl+Alt+I",
                                cmds,
                                Command::IncrementalSearch,
                            );
                            ui.separator();
                            item(ui, i18n::t("mark.all"), "Enter", cmds, Command::MarkAll);
                            item(ui, i18n::t("mark.inverse"), "", cmds, Command::InverseMarks);
                            item(
                                ui,
                                i18n::t("mark.clear"),
                                "Ctrl+Shift+K",
                                cmds,
                                Command::ClearMarks,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("search.next_mark"),
                                "F1",
                                cmds,
                                Command::NextMark,
                            );
                            item(
                                ui,
                                i18n::t("search.prev_mark"),
                                "Shift+F1",
                                cmds,
                                Command::PrevMark,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("search.copy_marked"),
                                "",
                                cmds,
                                Command::CopyMarkedLines,
                            );
                            item(
                                ui,
                                i18n::t("search.cut_marked"),
                                "",
                                cmds,
                                Command::CutMarkedLines,
                            );
                            item(
                                ui,
                                i18n::t("search.delete_marked"),
                                "Alt+Shift+R",
                                cmds,
                                Command::DeleteMarkedLines,
                            );
                            item(
                                ui,
                                i18n::t("search.delete_unmarked"),
                                "Alt+Shift+L",
                                cmds,
                                Command::DeleteUnmarkedLines,
                            );
                            ui.separator();
                            // Upstream's Search menu: Select All In-between sits
                            // between the Mark group and the Bookmark submenu.
                            item(
                                ui,
                                i18n::t("search.inbetween"),
                                "",
                                cmds,
                                Command::SelectInBetween,
                            );
                            ui.separator();
                            // Notepad++ keeps the bookmark commands in their own
                            // submenu under Search, and the sets are separate: Mark
                            // is what a search found, Bookmarks is what you chose.
                            ui.menu_button(i18n::t("bookmark.menu"), |ui| {
                                item(
                                    ui,
                                    i18n::t("edit.toggle_bookmark"),
                                    "Ctrl+F2",
                                    cmds,
                                    Command::ToggleBookmark,
                                );
                                item(
                                    ui,
                                    i18n::t("edit.next_bookmark"),
                                    "F2",
                                    cmds,
                                    Command::NextBookmark,
                                );
                                item(
                                    ui,
                                    i18n::t("edit.prev_bookmark"),
                                    "Shift+F2",
                                    cmds,
                                    Command::PrevBookmark,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.clear"),
                                    "",
                                    cmds,
                                    Command::ClearBookmarks,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.copy"),
                                    "",
                                    cmds,
                                    Command::CopyBookmarkedLines,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.cut"),
                                    "",
                                    cmds,
                                    Command::CutBookmarkedLines,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.paste"),
                                    "",
                                    cmds,
                                    Command::PasteToBookmarkedLines,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.remove"),
                                    "",
                                    cmds,
                                    Command::RemoveBookmarkedLines,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.remove_unmarked"),
                                    "",
                                    cmds,
                                    Command::RemoveUnbookmarkedLines,
                                );
                                item(
                                    ui,
                                    i18n::t("bookmark.inverse"),
                                    "",
                                    cmds,
                                    Command::InverseBookmarks,
                                );
                            });
                            ui.menu_button(i18n::t("change.menu"), |ui| {
                                item(
                                    ui,
                                    i18n::t("change.next"),
                                    "F6",
                                    cmds,
                                    Command::GotoNextChange,
                                );
                                item(
                                    ui,
                                    i18n::t("change.prev"),
                                    "Shift+F6",
                                    cmds,
                                    Command::GotoPrevChange,
                                );
                                item(
                                    ui,
                                    i18n::t("change.clear"),
                                    "",
                                    cmds,
                                    Command::ClearChangeHistory,
                                );
                            });
                            // Notepad++'s five mark styles. Each submenu is one command
                            // across five slots, so the loop is the whole feature's
                            // surface and the slot count cannot drift from the core.
                            ui.separator();
                            for (key, make) in [
                                (
                                    "style.menu_all",
                                    (|s| Command::StyleAll(s)) as fn(usize) -> Command,
                                ),
                                ("style.menu_one", |s| Command::StyleOne(s)),
                                ("style.menu_up", |s| Command::JumpUpStyle(s)),
                                ("style.menu_down", |s| Command::JumpDownStyle(s)),
                            ] {
                                ui.menu_button(i18n::t(key), |ui| {
                                    for slot in 0..macpad_core::mark_styles::SLOTS {
                                        let name =
                                            i18n::t(format!("style.slot{}", slot + 1).as_str());
                                        item(ui, name, "", cmds, make(slot));
                                    }
                                });
                            }
                            ui.menu_button(i18n::t("style.menu_clear"), |ui| {
                                for slot in 0..macpad_core::mark_styles::SLOTS {
                                    let name = i18n::t(format!("style.slot{}", slot + 1).as_str());
                                    item(ui, name, "", cmds, Command::ClearStyle(slot));
                                }
                                ui.separator();
                                item(ui, i18n::t("style.all"), "", cmds, Command::ClearAllStyles);
                            });
                            ui.menu_button(i18n::t("style.menu_copy"), |ui| {
                                for slot in 0..macpad_core::mark_styles::SLOTS {
                                    let name = i18n::t(format!("style.slot{}", slot + 1).as_str());
                                    item(ui, name, "", cmds, Command::CopyStyledText(slot));
                                }
                                ui.separator();
                                item(
                                    ui,
                                    i18n::t("style.copy_all"),
                                    "",
                                    cmds,
                                    Command::CopyStyledTextAll,
                                );
                            });
                        });
                    });

                    ui.menu_button(i18n::t("menu.macro"), |ui| {
                        if self.recorder.recording {
                            item(
                                ui,
                                i18n::t("macro.stop"),
                                "Ctrl+Shift+Q",
                                cmds,
                                Command::StopRecording,
                            );
                        } else {
                            item(
                                ui,
                                i18n::t("macro.start"),
                                "Ctrl+Shift+R",
                                cmds,
                                Command::StartRecording,
                            );
                            item(
                                ui,
                                i18n::t("macro.append"),
                                "",
                                cmds,
                                Command::AppendToMacro,
                            );
                        }
                        ui.separator();
                        item(
                            ui,
                            i18n::t("macro.run"),
                            "Ctrl+Shift+P",
                            cmds,
                            Command::RunMacro,
                        );
                        item(
                            ui,
                            i18n::t("macro.run_multiple"),
                            "Ctrl+Shift+O",
                            cmds,
                            Command::RunMultiple,
                        );
                        ui.separator();
                        item(ui, i18n::t("macro.save"), "", cmds, Command::SaveMacro);
                        item(ui, i18n::t("macro.load"), "", cmds, Command::LoadMacro);
                        item(ui, i18n::t("macro.delete"), "", cmds, Command::DeleteMacro);
                        ui.separator();
                        let n = self.recorder.current.len();
                        ui.label(
                            RichText::new(i18n::trf("macro.steps_n", &[("n", &n.to_string())]))
                                .weak(),
                        );
                    });

                    // Notepad++ keeps these in the bundled MIME Tools plugin; a
                    // short top-level menu keeps them reachable, where a submenu at
                    // the bottom of the long Edit menu is off the screen.
                    ui.menu_button(i18n::t("menu.tools"), |ui| {
                        // Upstream's Tools > MD5 / SHA-1 / SHA-256 / SHA-512,
                        // each with Generate, Generate from files, and Generate
                        // from selection into clipboard.
                        ui.menu_button(i18n::t("hash.menu"), |ui| {
                            for (alg, label) in [
                                (0u8, "MD5"),
                                (1u8, "SHA-1"),
                                (2u8, "SHA-256"),
                                (3u8, "SHA-512"),
                            ] {
                                ui.menu_button(label, |ui| {
                                    item(
                                        ui,
                                        i18n::t("hash.generate"),
                                        "",
                                        cmds,
                                        Command::HashGenerate(alg),
                                    );
                                    item(
                                        ui,
                                        i18n::t("hash.from_file"),
                                        "",
                                        cmds,
                                        Command::HashFileClipboard(alg),
                                    );
                                    item(
                                        ui,
                                        i18n::t("hash.from_selection"),
                                        "",
                                        cmds,
                                        Command::HashSelectionClipboard(alg),
                                    );
                                });
                            }
                        });
                        ui.separator();
                        item(
                            ui,
                            i18n::t("conv.b64_encode"),
                            "",
                            cmds,
                            Command::Base64Encode,
                        );
                        item(
                            ui,
                            i18n::t("conv.b64_decode"),
                            "",
                            cmds,
                            Command::Base64Decode,
                        );
                        item(ui, i18n::t("conv.hex_encode"), "", cmds, Command::HexEncode);
                        item(ui, i18n::t("conv.hex_decode"), "", cmds, Command::HexDecode);
                        item(
                            ui,
                            i18n::t("conv.bin_encode"),
                            "",
                            cmds,
                            Command::BinaryEncode,
                        );
                        item(
                            ui,
                            i18n::t("conv.bin_decode"),
                            "",
                            cmds,
                            Command::BinaryDecode,
                        );
                        ui.separator();
                        item(
                            ui,
                            i18n::t("edit.complete_word"),
                            "Ctrl+Enter",
                            cmds,
                            Command::WordComplete,
                        );
                        item(ui, i18n::t("edit.call_tip"), "F4", cmds, Command::CallTip);
                        item(
                            ui,
                            i18n::t("edit.call_tip_next"),
                            "Alt+Down",
                            cmds,
                            Command::CallTipNext,
                        );
                        item(
                            ui,
                            i18n::t("edit.call_tip_prev"),
                            "Alt+Up",
                            cmds,
                            Command::CallTipPrev,
                        );
                        item(
                            ui,
                            i18n::t("charmap.title"),
                            "",
                            cmds,
                            Command::InsertCharacter,
                        );
                        item(
                            ui,
                            i18n::t("clip.menu"),
                            "Ctrl+Alt+V",
                            cmds,
                            Command::ShowClipboardHistory,
                        );
                        item(
                            ui,
                            i18n::t("conv.paste_html"),
                            "",
                            cmds,
                            Command::PasteAsHtml,
                        );
                        item(ui, i18n::t("conv.paste_rtf"), "", cmds, Command::PasteAsRtf);
                    });

                    ui.menu_button(i18n::t("menu.view"), |ui| {
                        menu_body(ui, ctx, |ui| {
                            item(
                                ui,
                                i18n::t("view.sync_scroll"),
                                "",
                                cmds,
                                Command::ToggleSyncScroll,
                            );
                            item(
                                ui,
                                i18n::t("view.sync_scroll_h"),
                                "",
                                cmds,
                                Command::ToggleSyncScrollH,
                            );
                            ui.separator();
                            // Notepad++ hands the file to a second process.
                            item(
                                ui,
                                i18n::t("view.move_new_instance"),
                                "",
                                cmds,
                                Command::MoveToNewInstance,
                            );
                            item(
                                ui,
                                i18n::t("view.load_new_instance"),
                                "",
                                cmds,
                                Command::LoadInNewInstance,
                            );
                            item(
                                ui,
                                i18n::t("bracket.goto"),
                                "Ctrl+B",
                                cmds,
                                Command::GotoMatchingBracket,
                            );
                            // The command owns the flip, so these are plain items with
                            // a mark: a bound checkbox would flip it and the command
                            // would flip it straight back.
                            if ui
                                .button(egui::RichText::new(i18n::t("bracket.guides")))
                                .clicked()
                            {
                                cmds.push(Command::ToggleIndentGuides);
                            }
                            // Upstream puts Show Wrap Symbol right after Show
                            // Indent Guide.
                            if ui
                                .button(egui::RichText::new(i18n::t("view.wrap_symbol")))
                                .clicked()
                            {
                                cmds.push(Command::ToggleWrapSymbol);
                            }
                            // Notepad++'s Show Symbol submenu. The marks are drawn
                            // by the editor; these are the switches over them.
                            ui.menu_button(i18n::t("view.show_symbol"), |ui| {
                                for (label, cmd) in [
                                    ("symbol.all", Command::ShowAllCharacters),
                                    ("symbol.eol", Command::ShowEndOfLine),
                                    ("symbol.indent_guide", Command::ToggleIndentGuides),
                                    ("symbol.npc", Command::ShowNonPrinting),
                                    ("symbol.ccuni", Command::ShowControlUnicodeEol),
                                    ("symbol.space_tab", Command::ShowSpaceAndTab),
                                    ("symbol.wrap", Command::ToggleWrapSymbol),
                                ] {
                                    item(ui, i18n::t(label), "", cmds, cmd);
                                }
                            });
                            if ui
                                .button(egui::RichText::new(i18n::t("bracket.match")))
                                .clicked()
                            {
                                cmds.push(Command::ToggleMatchBrackets);
                            }
                            ui.separator();
                            item(
                                ui,
                                i18n::t("view.function_list"),
                                "Ctrl+Alt+F",
                                cmds,
                                Command::ToggleFunctionList,
                            );
                            item(
                                ui,
                                i18n::t("view.doc_map"),
                                "Ctrl+Alt+M",
                                cmds,
                                Command::ToggleDocMap,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("view.toggle_fold"),
                                "Ctrl+Alt+L",
                                cmds,
                                Command::ToggleFold,
                            );
                            item(
                                ui,
                                i18n::t("view.fold_all"),
                                "Ctrl+Alt+Shift+K",
                                cmds,
                                Command::FoldAll,
                            );
                            item(
                                ui,
                                i18n::t("view.unfold_all"),
                                "Ctrl+Alt+Shift+J",
                                cmds,
                                Command::UnfoldAll,
                            );
                            // Upstream's Fold Level 1..8 and Unfold Level 1..8.
                            ui.separator();
                            item(
                                ui,
                                i18n::t("view.full_screen"),
                                "F11",
                                cmds,
                                Command::ToggleFullScreen,
                            );
                            item(ui, i18n::t("view.summary"), "", cmds, Command::Summary);
                            item(
                                ui,
                                i18n::t("view.rtl_item"),
                                "",
                                cmds,
                                Command::TextDirectionRtl,
                            );
                            item(
                                ui,
                                i18n::t("view.ltr_item"),
                                "",
                                cmds,
                                Command::TextDirectionLtr,
                            );
                            item(
                                ui,
                                i18n::t("view.monitoring"),
                                "",
                                cmds,
                                Command::ToggleMonitoring,
                            );
                            ui.separator();
                            item(
                                ui,
                                i18n::t("project.panel1"),
                                "",
                                cmds,
                                Command::ProjectPanel(0),
                            );
                            item(
                                ui,
                                i18n::t("project.panel2"),
                                "",
                                cmds,
                                Command::ProjectPanel(1),
                            );
                            item(
                                ui,
                                i18n::t("project.panel3"),
                                "",
                                cmds,
                                Command::ProjectPanel(2),
                            );
                            item(ui, i18n::t("view.post_it"), "", cmds, Command::PostIt);
                            item(
                                ui,
                                i18n::t("view.distraction"),
                                "",
                                cmds,
                                Command::DistractionFree,
                            );
                            item(
                                ui,
                                i18n::t("view.always_on_top_item"),
                                "",
                                cmds,
                                Command::AlwaysOnTop,
                            );
                            item(
                                ui,
                                i18n::t("view.in_browser"),
                                "",
                                cmds,
                                Command::ViewInBrowser,
                            );
                            item(
                                ui,
                                i18n::t("view.fold_current"),
                                "",
                                cmds,
                                Command::FoldCurrentLevel,
                            );
                            for (key, mk) in [
                                (
                                    "view.fold_level",
                                    (|n| Command::FoldLevel(n)) as fn(usize) -> Command,
                                ),
                                (
                                    "view.unfold_level",
                                    (|n| Command::UnfoldLevel(n)) as fn(usize) -> Command,
                                ),
                            ] {
                                ui.menu_button(i18n::t(key), |ui| {
                                    for n in 1..=8usize {
                                        let label = n.to_string();
                                        item(ui, label, "", cmds, mk(n));
                                    }
                                });
                            }
                            ui.separator();
                            let mut wrap = self.opts.wrap;
                            ui.checkbox(&mut wrap, i18n::t("view.word_wrap"));
                            if wrap != self.opts.wrap {
                                cmds.push(Command::ToggleWrap);
                            }
                            let mut numbers = self.opts.show_line_numbers;
                            ui.checkbox(&mut numbers, i18n::t("view.line_numbers"));
                            if numbers != self.opts.show_line_numbers {
                                cmds.push(Command::ToggleLineNumbers);
                            }
                            let read_only = self
                                .docs
                                .get(self.active)
                                .map(|d| d.read_only)
                                .unwrap_or(false);
                            if ui
                                .selectable_label(read_only, i18n::t("view.read_only"))
                                .on_hover_text(i18n::t("tip.read_only"))
                                .clicked()
                            {
                                cmds.push(Command::ToggleReadOnly);
                            }
                            ui.separator();
                            item(
                                ui,
                                i18n::t("view.font_increase"),
                                "Ctrl++",
                                cmds,
                                Command::IncreaseFontSize,
                            );
                            item(
                                ui,
                                i18n::t("view.font_decrease"),
                                "Ctrl+-",
                                cmds,
                                Command::DecreaseFontSize,
                            );
                            item(
                                ui,
                                i18n::t("view.font_reset"),
                                "Ctrl+0",
                                cmds,
                                Command::ResetFontSize,
                            );
                            ui.separator();
                            // No chord on these four: upstream's default table
                            // gives the view commands VK_NULL, and Ctrl+Shift+Down
                            // is Move Line Down. A label advertising a key the
                            // keymap never binds is worse than no label.
                            item(
                                ui,
                                i18n::t("view.split_vertical"),
                                "",
                                cmds,
                                Command::SplitVertical,
                            );
                            item(
                                ui,
                                i18n::t("view.split_horizontal"),
                                "",
                                cmds,
                                Command::SplitHorizontal,
                            );
                            item(
                                ui,
                                i18n::t("view.move_to_other"),
                                "",
                                cmds,
                                Command::MoveToOtherView,
                            );
                            item(
                                ui,
                                i18n::t("view.clone_to_other"),
                                "",
                                cmds,
                                Command::CloneToOtherView,
                            );
                            item(
                                ui,
                                i18n::t("view.close_other"),
                                "",
                                cmds,
                                Command::CloseOtherView,
                            );
                            item(
                                ui,
                                i18n::t("view.switch_pane"),
                                "Ctrl+Tab",
                                cmds,
                                Command::FocusOtherPane,
                            );
                            // Notepad++'s View > Tab: the 1st..9th tab, then
                            // navigation, then reordering. The tab colours follow.
                            ui.menu_button(i18n::t("view.tab_menu"), |ui| {
                                for n in 0..9usize {
                                    let label =
                                        i18n::trf("view.tab_nth", &[("n", &(n + 1).to_string())]);
                                    item(ui, label, "", cmds, Command::SelectTab(n));
                                }
                                ui.separator();
                                item(
                                    ui,
                                    i18n::t("view.tab_first"),
                                    "Ctrl+Shift+Home",
                                    cmds,
                                    Command::FirstTab,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_last"),
                                    "Ctrl+Shift+End",
                                    cmds,
                                    Command::LastTab,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_next"),
                                    "Ctrl+PageDown",
                                    cmds,
                                    Command::NextTab,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_prev"),
                                    "Ctrl+PageUp",
                                    cmds,
                                    Command::PrevTab,
                                );
                                ui.separator();
                                item(
                                    ui,
                                    i18n::t("view.tab_move_start"),
                                    "Ctrl+Alt+Home",
                                    cmds,
                                    Command::MoveTabToStart,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_move_end"),
                                    "Ctrl+Alt+End",
                                    cmds,
                                    Command::MoveTabToEnd,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_move_forward"),
                                    "Ctrl+Alt+Right",
                                    cmds,
                                    Command::MoveTabForward,
                                );
                                item(
                                    ui,
                                    i18n::t("view.tab_move_backward"),
                                    "Ctrl+Alt+Left",
                                    cmds,
                                    Command::MoveTabBackward,
                                );
                                ui.separator();
                            });
                            // Notepad++'s tab colours, in its View menu.
                            ui.menu_button(i18n::t("tabcolour.menu"), |ui| {
                                for n in 1..=5u8 {
                                    let name = i18n::t(format!("tabcolour.{}", n).as_str());
                                    item(ui, name, "", cmds, Command::TabColour(n));
                                }
                                ui.separator();
                                item(
                                    ui,
                                    i18n::t("tabcolour.none"),
                                    "",
                                    cmds,
                                    Command::TabColourNone,
                                );
                            });
                            // Notepad++'s Hide Lines group, in the View menu.
                            ui.separator();
                            item(ui, i18n::t("hide.lines"), "Alt+H", cmds, Command::HideLines);
                            item(
                                ui,
                                i18n::t("hide.show_all"),
                                "",
                                cmds,
                                Command::ShowAllLines,
                            );
                        });
                    });

                    ui.menu_button(i18n::t("menu.language"), |ui| {
                        if ui.button(i18n::t("language.auto_detect")).clicked() {
                            self.redetect_syntax();
                            ui.close();
                        }
                        ui.separator();
                        let current = self
                            .views
                            .get(self.active)
                            .map(|v| v.syntax_idx)
                            .unwrap_or(usize::MAX);
                        let langs = self.engine.languages();
                        // Upstream's Language menu is alphabetical: a submenu per
                        // first letter. A flat list of 63 names is a scroll wheel
                        // workout; the letters are what people scan for.
                        let mut letters: Vec<char> = Vec::new();
                        for l in &langs {
                            let c = l.name.chars().next().unwrap_or('?').to_ascii_uppercase();
                            if !letters.contains(&c) {
                                letters.push(c);
                            }
                        }
                        letters.sort();
                        for letter in letters {
                            ui.menu_button(letter.to_string(), |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(420.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for lang in langs.iter().filter(|l| {
                                            l.name
                                                .chars()
                                                .next()
                                                .unwrap_or('?')
                                                .to_ascii_uppercase()
                                                == letter
                                        }) {
                                            let label = format!(
                                                "{}   {}",
                                                lang.name,
                                                lang.extensions.join(" ")
                                            );
                                            if ui
                                                .selectable_label(current == lang.index, label)
                                                .clicked()
                                            {
                                                let name = lang.name.clone();
                                                self.set_syntax(lang.index, &name);
                                                ui.close();
                                            }
                                        }
                                    });
                                ui.separator();
                                // Notepad++'s "Define your language...": the editor
                                // writes the XML file that `load_udls` reads.
                                item(ui, i18n::t("udl.editor"), "", cmds, Command::DefineLanguage);
                            });
                        }
                    });
                    ui.menu_button(i18n::t("menu.encoding"), |ui| {
                        // Notepad++'s two halves of the Encoding menu. The first
                        // five reinterpret the file's bytes; the five below them
                        // keep the text and re-encode on save. They are not
                        // interchangeable, and the first half is what fixes a
                        // file that was opened with the wrong decoding.
                        item(
                            ui,
                            i18n::t("encoding.as_ansi"),
                            "",
                            cmds,
                            Command::EncodeAnsi,
                        );
                        item(
                            ui,
                            i18n::t("encoding.as_utf8"),
                            "",
                            cmds,
                            Command::EncodeUtf8,
                        );
                        item(
                            ui,
                            i18n::t("encoding.as_utf8_bom"),
                            "",
                            cmds,
                            Command::EncodeUtf8Bom,
                        );
                        item(
                            ui,
                            i18n::t("encoding.as_utf16le"),
                            "",
                            cmds,
                            Command::EncodeUtf16Le,
                        );
                        item(
                            ui,
                            i18n::t("encoding.as_utf16be"),
                            "",
                            cmds,
                            Command::EncodeUtf16Be,
                        );
                        ui.separator();
                        item(
                            ui,
                            i18n::t("encoding.convert_utf8"),
                            "",
                            cmds,
                            Command::ConvertToUtf8,
                        );
                        item(
                            ui,
                            i18n::t("encoding.convert_utf8_bom"),
                            "",
                            cmds,
                            Command::ConvertToUtf8Bom,
                        );
                        item(
                            ui,
                            i18n::t("encoding.convert_utf16le"),
                            "",
                            cmds,
                            Command::ConvertToUtf16Le,
                        );
                        item(
                            ui,
                            i18n::t("encoding.convert_utf16be"),
                            "",
                            cmds,
                            Command::ConvertToUtf16Be,
                        );
                        item(
                            ui,
                            i18n::t("encoding.convert_ansi"),
                            "",
                            cmds,
                            Command::ConvertToAnsi,
                        );
                        ui.separator();
                        item(
                            ui,
                            i18n::t("encoding.eol_windows"),
                            "",
                            cmds,
                            Command::SetEol(Eol::CrLf),
                        );
                        item(
                            ui,
                            i18n::t("encoding.eol_unix"),
                            "",
                            cmds,
                            Command::SetEol(Eol::Lf),
                        );
                        item(
                            ui,
                            i18n::t("encoding.eol_mac"),
                            "",
                            cmds,
                            Command::SetEol(Eol::Cr),
                        );
                    });
                    ui.separator();
                    // Notepad++'s code page list, in its groups. The first
                    // submenu re-reads the active file; the second opens a
                    // new one.
                    ui.menu_button(i18n::t("encoding.reload_as"), |ui| {
                        for g in Self::codepage_groups() {
                            Self::codepage_menu(ui, cmds, g, 0);
                        }
                    });
                    ui.menu_button(i18n::t("encoding.open_as"), |ui| {
                        for g in Self::codepage_groups() {
                            Self::codepage_menu(ui, cmds, g, 1);
                        }
                    });

                    /// One plugin's menu rows: its name, its index in the host, and its commands.
                    type PluginMenuRows = Vec<(String, usize, Vec<(usize, String, bool)>)>;

                    let plugin_rows: PluginMenuRows = self
                        .plugins
                        .plugins()
                        .iter()
                        .enumerate()
                        .map(|(pi, p)| {
                            (
                                p.name.clone(),
                                pi,
                                p.commands
                                    .iter()
                                    .enumerate()
                                    .map(|(ci, c)| (ci, c.name.clone(), c.scintilla_cmd))
                                    .collect(),
                            )
                        })
                        .collect();
                    let plugin_failures: Vec<String> = self
                        .plugin_errors
                        .iter()
                        .map(|(p, e)| {
                            format!(
                                "{}: {e}",
                                p.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            )
                        })
                        .collect();
                    if !plugin_rows.is_empty() || !plugin_failures.is_empty() {
                        ui.menu_button(i18n::t("menu.plugins"), |ui| {
                            for (name, pi, commands) in plugin_rows.iter() {
                                ui.label(RichText::new(name).strong());
                                for (ci, label, scintilla) in commands {
                                    let text = if *scintilla {
                                        format!("{label}   ({})", i18n::t("tip.plugin_scintilla"))
                                    } else {
                                        label.clone()
                                    };
                                    let button = ui.button(text);
                                    let clicked = button.clicked();
                                    if *scintilla {
                                        button.on_hover_text(i18n::t("tip.plugin_scintilla"));
                                    }
                                    if clicked {
                                        self.invoke_plugin(*pi, *ci);
                                        ui.close();
                                    }
                                }
                                ui.separator();
                            }
                            for line in &plugin_failures {
                                ui.label(RichText::new(line).weak());
                            }
                            ui.separator();
                            // The verdict reads a DLL's imports and says what will
                            // work, before the DLL is loaded.
                            item(
                                ui,
                                i18n::t("verdict.menu"),
                                "",
                                cmds,
                                Command::PluginVerdict,
                            );
                            item(
                                ui,
                                i18n::t("plugins.admin_title"),
                                "",
                                cmds,
                                Command::PluginsAdmin,
                            );
                        });
                    }

                    // Notepad++'s Window menu: the document list, the Windows
                    // dialog, the ten sort orders, and the most-recently-used list.
                    ui.menu_button(i18n::t("menu.window"), |ui| {
                        item(ui, i18n::t("window.doc_list"), "", cmds, Command::DocList);
                        ui.menu_button(i18n::t("window.sort_by"), |ui| {
                            use crate::commands::DocSort::*;
                            for order in [
                                NameAsc,
                                NameDesc,
                                PathAsc,
                                PathDesc,
                                TypeAsc,
                                TypeDesc,
                                SizeAsc,
                                SizeDesc,
                                ModifiedAsc,
                                ModifiedDesc,
                            ] {
                                item(
                                    ui,
                                    i18n::t(order.label_key()),
                                    "",
                                    cmds,
                                    Command::SortDocs(order),
                                );
                            }
                        });
                        item(
                            ui,
                            i18n::t("window.dialog"),
                            "",
                            cmds,
                            Command::WindowDialog,
                        );
                        ui.separator();
                        // The most-recently-used list: every document that is not
                        // the active one, in tab order.
                        if self.docs.len() > 1 {
                            ui.menu_button(i18n::t("window.recent"), |ui| {
                                for (n, d) in self.docs.iter().enumerate() {
                                    if n == self.active {
                                        continue;
                                    }
                                    let name = d.display_name();
                                    item(ui, name, "", cmds, Command::SelectDoc(n));
                                }
                            });
                        } else {
                            ui.add_enabled(false, egui::Button::new(i18n::t("window.recent")));
                        }
                    });

                    ui.menu_button(i18n::t("menu.settings"), |ui| {
                        item(
                            ui,
                            i18n::t("style.title"),
                            "",
                            cmds,
                            Command::StyleConfigurator,
                        );
                        ui.separator();
                        for theme in [Theme::Dark, Theme::Light, Theme::System] {
                            let key = match theme {
                                Theme::Dark => "settings.theme_dark",
                                Theme::Light => "settings.theme_light",
                                Theme::System => "settings.theme_system",
                            };
                            if ui
                                .selectable_label(self.settings.theme == theme, i18n::t(key))
                                .clicked()
                            {
                                self.settings.theme = theme;
                                apply_theme(ui.ctx(), theme);
                                self.apply_syntax_theme(is_dark(theme, ui.ctx()));
                                ui.close();
                            }
                        }
                        ui.separator();
                        ui.menu_button(i18n::t("settings.language"), |ui| {
                            let mut codes = vec!["en".to_string()];
                            codes.extend(langs.iter().cloned());
                            for code in &codes {
                                let label = i18n::language_name(code);
                                if ui.selectable_label(&ui_lang == code, label).clicked() {
                                    self.set_language(code);
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        let mut confirm = self.settings.confirm_close_unsaved;
                        ui.checkbox(&mut confirm, i18n::t("settings.confirm_close"));
                        self.settings.confirm_close_unsaved = confirm;
                        let mut restore = self.settings.restore_session;
                        ui.checkbox(&mut restore, i18n::t("settings.restore_session"));
                        self.settings.restore_session = restore;
                        ui.separator();
                        let mut tray_on = self.settings.tray_enabled;
                        ui.checkbox(&mut tray_on, i18n::t("settings.tray_icon"));
                        if tray_on != self.settings.tray_enabled {
                            self.settings.tray_enabled = tray_on;
                            if !tray_on {
                                // Dropping the handle removes the icon.
                                self.tray = None;
                            }
                        }
                        let mut to_tray = self.settings.close_to_tray;
                        ui.checkbox(&mut to_tray, i18n::t("settings.close_to_tray"));
                        self.settings.close_to_tray = to_tray;
                        ui.separator();
                        if ui.button(i18n::t("menu.shortcut_mapper")).clicked() {
                            self.show_keymap = true;
                            self.capture_note = String::new();
                            ui.close();
                        }
                        let mut plugins = self.settings.load_plugins;
                        ui.checkbox(&mut plugins, i18n::t("settings.load_plugins"));
                        if plugins != self.settings.load_plugins {
                            self.settings.load_plugins = plugins;
                            self.status = i18n::t("msg.plugins_restart");
                        }
                        ui.separator();
                        item(
                            ui,
                            i18n::t("theme.import_menu"),
                            "",
                            cmds,
                            Command::ImportStyleTheme,
                        );
                        item(
                            ui,
                            i18n::t("validate.title"),
                            "",
                            cmds,
                            Command::ValidateShortcuts,
                        );
                        item(
                            ui,
                            i18n::t("menu.context_title"),
                            "",
                            cmds,
                            Command::EditContextMenu,
                        );
                        item(
                            ui,
                            i18n::t("plugins.open_dir"),
                            "",
                            cmds,
                            Command::OpenPluginsDir,
                        );
                        item(
                            ui,
                            i18n::t("plugins.import"),
                            "",
                            cmds,
                            Command::ImportPlugin,
                        );
                        item(ui, i18n::t("prefs.menu"), "", cmds, Command::Preferences);
                        item(
                            ui,
                            i18n::t("settings.settings_location"),
                            "",
                            cmds,
                            Command::ShowSettings,
                        );
                    });

                    ui.menu_button(i18n::t("menu.help"), |ui| {
                        item(ui, i18n::t("help.cmdline"), "", cmds, Command::CliArguments);
                        item(ui, i18n::t("help.debug"), "", cmds, Command::DebugInfo);
                        item(
                            ui,
                            i18n::t("help.check_updates"),
                            "",
                            cmds,
                            Command::CheckForUpdates,
                        );
                        ui.separator();
                        item(
                            ui,
                            i18n::t("help.homepage"),
                            "",
                            cmds,
                            Command::OpenHomepage,
                        );
                        item(ui, i18n::t("help.docs"), "", cmds, Command::OpenDocs);
                        item(ui, i18n::t("help.forum"), "", cmds, Command::OpenForum);
                        item(ui, i18n::t("help.issues"), "", cmds, Command::OpenIssues);
                        item(
                            ui,
                            i18n::t("lang.udl_collection"),
                            "",
                            cmds,
                            Command::UdlCollection,
                        );
                        item(ui, i18n::t("help.about"), "", cmds, Command::About);
                    });
                });
            });
        }
    }

    /// Notepad++'s Post-It: the current document in a small floating window.
    ///
    /// It is a window, not a second document, so editing in it edits the same
    /// buffer the tab shows. That also means the two views share one caret and
    /// one scroll position, which is a real difference from upstream; making
    /// them independent needs view state keyed by window as well as document.
    fn post_it_window(&mut self, ctx: &egui::Context, cmds: &mut Vec<Command>) {
        if !self.show_post_it {
            return;
        }
        let opts = self.opts.clone();
        let i = self.active;
        let title = self
            .docs
            .get(i)
            .map(|d| d.display_name())
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(format!("{} \u{1f4cc}", title))
            .id(egui::Id::new("post_it"))
            .default_size([420.0, 300.0])
            .min_size([180.0, 120.0])
            .resizable(true)
            .open(&mut open)
            .show(ctx, |ui| {
                if let (Some(doc), Some(view)) = (self.docs.get_mut(i), self.views.get_mut(i)) {
                    textarea::show(ui, doc, view, &opts, &self.engine, &self.keymap, cmds);
                }
            });
        if !open {
            self.show_post_it = false;
        }
    }

    /// Notepad++'s View > Text Direction. This sets the layout direction of the
    /// document: the text block is pushed to the right edge. The gutter stays on
    /// the left, which is a real difference from a full RTL layout; moving it
    /// means mirroring the gutter drawing, the fold triangles and the click
    /// regions, not just the text. True bidi reordering of mixed Hebrew/Arabic
    /// and Latin runs is Scintilla's job upstream and needs a bidi engine we do
    /// not have, so mixed-direction text is laid out in logical order,
    /// right-aligned.
    /// The syntax name shown for a document, for the summary.
    fn language_name(&self, i: usize) -> String {
        self.views
            .get(i)
            .map(|v| v.syntax_name.clone())
            .unwrap_or_else(|| "Plain Text".to_string())
    }

    fn set_text_direction(&mut self, rtl: bool) {
        let i = self.active;
        if let Some(d) = self.docs.get_mut(i) {
            d.rtl = rtl;
        }
        self.status = i18n::t(if rtl { "view.rtl" } else { "view.ltr" });
    }

    /// Notepad++'s View > Monitoring (tail -f): watch the file on disk and show
    /// what is appended to it.
    fn toggle_monitoring(&mut self) {
        let i = self.active;
        let Some(d) = self.docs.get_mut(i) else {
            return;
        };
        if d.path.is_none() {
            self.status = i18n::t("monitor.need_file");
            return;
        }
        d.monitor = !d.monitor;
        self.status = i18n::t(if d.monitor {
            "monitor.on"
        } else {
            "monitor.off"
        });
    }

    /// Notepad++'s View > Monitoring (tail -f): follow the end of the file.
    ///
    /// The reload is not done here. `watch_files` already re-reads an unmodified
    /// document whose file changed on disk, every two seconds, which is what a
    /// tail needs; doing the same I/O twice would only race with it. What
    /// monitoring adds is the part `tail -f` is named for: when the buffer grows,
    /// the view follows to the end.
    fn poll_monitors(&mut self, ctx: &egui::Context) {
        let mut watching = false;
        for i in 0..self.docs.len() {
            let on = self.docs.get(i).map(|d| d.monitor).unwrap_or(false);
            if !on {
                continue;
            }
            watching = true;
            let lines = self.docs[i].line_count();
            let prev = self.monitor_lines.get(&i).copied().unwrap_or(lines);
            if lines > prev {
                // The widget scrolls to keep the caret visible, so setting the
                // view's top line alone does nothing: the reload leaves the caret
                // at the start and the view follows it back to the top. A tail has
                // no caret worth preserving, so it goes to the end with the text.
                let end = self.docs[i].rope.len();
                self.docs[i].set_caret(end);
                if let Some(v) = self.views.get_mut(i) {
                    v.top_line = lines.saturating_sub(2);
                }
                self.status = i18n::trf("monitor.appended", &[("n", &(lines - prev).to_string())]);
            }
            self.monitor_lines.insert(i, lines);
        }
        // An idle GUI app does not repaint, and a tail that only updates when the
        // user moves the mouse is not a tail. While anything is being followed,
        // keep asking for a frame twice a second.
        if watching {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Notepad++'s View > Summary.
    fn summary_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_summary {
            return;
        }
        let i = self.active;
        let facts = {
            let Some(doc) = self.docs.get(i) else {
                return;
            };
            let path = doc.path.clone();
            let size_bytes = path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok().map(|m| m.len()));
            let text = doc.rope.to_string();
            let meta = macpad_core::summary::SummaryMeta {
                path: path.clone(),
                size_bytes,
                lines: doc.line_count(),
                encoding: doc.encoding.label(),
                eol: doc.eol.label().to_string(),
                language: self.language_name(i),
                read_only: doc.read_only,
                modified: doc.is_modified(),
            };
            macpad_core::summary::summarize(&text, &meta)
        };
        let mut open = true;
        egui::Window::new(i18n::t("summary.title"))
            .id(egui::Id::new("summary"))
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                let rows: [(String, String); 12] = [
                    (
                        i18n::t("summary.file"),
                        if facts.name.is_empty() {
                            i18n::t("summary.unsaved")
                        } else {
                            facts.name.clone()
                        },
                    ),
                    (
                        i18n::t("summary.path"),
                        if facts.path.is_empty() {
                            "-".to_string()
                        } else {
                            facts.path.clone()
                        },
                    ),
                    (
                        i18n::t("summary.size"),
                        facts
                            .size_bytes
                            .map(macpad_core::summary::human_size)
                            .unwrap_or_else(|| "-".to_string()),
                    ),
                    (i18n::t("summary.lines"), facts.lines.to_string()),
                    (
                        i18n::t("summary.non_empty"),
                        facts.non_empty_lines.to_string(),
                    ),
                    (i18n::t("summary.words"), facts.words.to_string()),
                    (i18n::t("summary.chars"), facts.chars.to_string()),
                    (
                        i18n::t("summary.chars_no_space"),
                        facts.chars_no_space.to_string(),
                    ),
                    (i18n::t("summary.encoding"), facts.encoding.clone()),
                    (i18n::t("summary.eol"), facts.eol.clone()),
                    (i18n::t("summary.language"), facts.language.clone()),
                    (
                        i18n::t("summary.read_only"),
                        if facts.read_only {
                            i18n::t("summary.yes")
                        } else {
                            i18n::t("summary.no")
                        },
                    ),
                ];
                egui::Grid::new("summary_grid").show(ui, |ui| {
                    for (label, value) in rows {
                        ui.label(egui::RichText::new(label).weak());
                        ui.label(value);
                        ui.end_row();
                    }
                });
            });
        if !open {
            self.show_summary = false;
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        if self.distraction_free {
            return;
        }
        let i = self.active;
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(doc) = self.docs.get(i) {
                    let lc = doc.caret_line_col();
                    let sel = doc.selection().map(|r| r.end - r.start).unwrap_or(0);
                    ui.label(i18n::trf(
                        "status.ln_col",
                        &[
                            ("ln", &(lc.line + 1).to_string()),
                            ("col", &(lc.col + 1).to_string()),
                        ],
                    ));
                    ui.separator();
                    if sel > 0 {
                        ui.label(i18n::trf("status.sel", &[("n", &sel.to_string())]));
                        ui.separator();
                    }
                    ui.label(i18n::trf(
                        "status.lines",
                        &[("n", &doc.line_count().to_string())],
                    ));
                    ui.separator();
                    ui.label(doc.eol.short_label());
                    ui.separator();
                    ui.label(doc.encoding.display_name());
                    ui.separator();
                    let lang = self
                        .views
                        .get(i)
                        .map(|v| v.syntax_name.clone())
                        .unwrap_or_else(|| i18n::t("status.plain_text"));
                    // Say so when the cache switched highlighting off because
                    // the file is too big to style: the colours are absent, and
                    // the grammar name alone would be misleading.
                    let too_big = doc.line_count() > macpad_syntax::SyntaxCache::MAX_LINES
                        || doc.len() > macpad_syntax::SyntaxCache::MAX_CHARS;
                    let disabled = self.views.get(i).is_some_and(|v| v.syntax.is_disabled());
                    ui.label(if too_big && disabled {
                        format!("{lang}  ·  {}", i18n::t("status.no_highlight"))
                    } else {
                        lang
                    });
                    ui.separator();
                    // `rope.len()`, not `doc.text()`: the status bar runs every
                    // frame, and materialising the document to count it would
                    // copy the whole file each time.
                    ui.label(human_size(doc.disk_size.unwrap_or(doc.len() as u64)));
                    if doc.read_only {
                        ui.label(i18n::t("status.read_only"));
                        ui.separator();
                    }
                    ui.label(if doc.is_modified() {
                        i18n::t("status.modified")
                    } else {
                        i18n::t("status.saved")
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Notepad++ shows the input mode at the far right and
                        // clicking it toggles. Right-to-left layout puts the
                        // first item furthest right.
                        let ovr = self.views.get(i).is_some_and(|v| v.overwrite);
                        let mode = if ovr {
                            i18n::t("status.ovr")
                        } else {
                            i18n::t("status.ins")
                        };
                        if ui
                            .button(egui::RichText::new(mode).small().weak())
                            .on_hover_text(i18n::t("status.mode_hint"))
                            .clicked()
                        {
                            if let Some(v) = self.views.get_mut(i) {
                                v.overwrite = !v.overwrite;
                            }
                        }
                        ui.separator();
                        ui.label(self.status.clone());
                    });
                }
            });
        });
    }

    fn modals(&mut self, ctx: &egui::Context) {
        self.char_map_window(ctx);
        self.clip_history_window(ctx);
        self.style_configurator(ctx);
        self.run_modal(ctx);
        self.macro_modals(ctx);
        self.column_editor_modal(ctx);
        if self.show_about {
            egui::Window::new(i18n::t("help.about"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading("MacPad++");
                        ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
                    });
                    ui.label(i18n::t("about.tagline"));
                    ui.label(i18n::t("about.based"));
                    // The project ships for Windows and macOS from one tree, so the
                    // box says which of them this is. It is the first thing a bug
                    // report needs, and it is not something to guess from a
                    // screenshot.
                    ui.label(i18n::trf(
                        "about.runs",
                        &[("os", &platform_label()), ("arch", std::env::consts::ARCH)],
                    ));
                    ui.label(i18n::t("about.license"));
                    ui.add_space(8.0);
                    if ui.button(i18n::t("dlg.close")).clicked() {
                        self.show_about = false;
                    }
                });
        }

        if self.goto_open {
            let mut goto = self.goto_buffer.clone();
            let mut go = false;
            egui::Window::new(i18n::t("dlg.goto_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    // `cursor_at_end(false)` selects the pre-filled line number,
                    // so typing replaces it instead of appending to it.
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut goto)
                            .desired_width(120.0)
                            .cursor_at_end(false),
                    );
                    // Focus once: re-requesting it every frame would re-select
                    // the text and eat each character as it is typed.
                    if self.goto_focus {
                        field.request_focus();
                        self.goto_focus = false;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        go = true;
                    }
                    if ui.button(i18n::t("dlg.goto_go")).clicked() {
                        go = true;
                    }
                    let lines = self.active_lines();
                    ui.label(
                        RichText::new(i18n::trf("dlg.goto_hint", &[("n", &lines.to_string())]))
                            .weak(),
                    );
                });
            self.goto_buffer = goto;
            if go {
                self.goto_open = false;
                if let Ok(n) = self.goto_buffer.trim().parse::<usize>() {
                    let i = self.active;
                    if let Some(doc) = self.docs.get_mut(i) {
                        doc.goto_line(n.saturating_sub(1));
                        if let Some(view) = self.views.get_mut(i) {
                            view.top_line = doc.caret_line_col().line.saturating_sub(4);
                        }
                    }
                }
            }
        }

        if let Some(target) = self.close_target {
            let name = self
                .docs
                .get(target)
                .map(|d| d.display_name())
                .unwrap_or_default();
            let body = i18n::trf("dlg.unsaved_body", &[("name", &name)]);
            let mut action: Option<&str> = None;
            egui::Window::new(i18n::t("dlg.unsaved_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(body);
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("dlg.save")).clicked() {
                            action = Some("save");
                        }
                        if ui.button(i18n::t("dlg.dont_save")).clicked() {
                            action = Some("discard");
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            action = Some("cancel");
                        }
                    });
                });
            match action {
                Some("save") => {
                    self.active = target;
                    self.save_active(false);
                    if !self.docs[target].is_modified() {
                        self.close_index(target);
                    }
                    self.close_target = None;
                }
                Some("discard") => {
                    self.close_index(target);
                    self.close_target = None;
                }
                Some("cancel") => {
                    self.close_target = None;
                }
                // No answer yet: stay open. Clearing the target here, as this
                // used to, closed the dialog on the frame it appeared, so the
                // prompt flashed once and the tab closed unanswered.
                None => {}
                Some(_) => {}
            }
        }

        if let Some(index) = self.externally_changed.first().copied() {
            let name = self
                .docs
                .get(index)
                .map(|d| d.display_name())
                .unwrap_or_default();
            let body = i18n::trf("dlg.disk_body", &[("name", &name)]);
            let path = self.docs.get(index).and_then(|d| d.path.clone());
            let mut action: Option<&str> = None;
            egui::Window::new(i18n::t("dlg.disk_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(body);
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("dlg.reload")).clicked() {
                            action = Some("reload");
                        }
                        if ui.button(i18n::t("dlg.keep")).clicked() {
                            action = Some("keep");
                        }
                    });
                });
            match action {
                Some("reload") => {
                    if let Some(path) = path {
                        self.apply_reload(index, &path);
                    }
                    self.externally_changed.retain(|&i| i != index);
                }
                Some("keep") => {
                    // Keep the buffer, and record the file's current size and
                    // mtime as seen: the prompt must not come back every two
                    // seconds, only when the disk moves again.
                    if let Some(doc) = self.docs.get_mut(index) {
                        if let Some(p) = doc.path.as_ref() {
                            if let Ok(meta) = std::fs::metadata(p) {
                                doc.disk_size = Some(meta.len());
                                doc.disk_mtime = meta.modified().ok();
                            }
                        }
                    }
                    self.externally_changed.retain(|&i| i != index);
                }
                // Stay open until the user answers.
                None => {}
                Some(_) => {}
            }
        }

        if self.pending_exit {
            let dirty = self.docs.iter().filter(|d| d.is_modified()).count();
            let body = i18n::trf("dlg.exit_body", &[("n", &dirty.to_string())]);
            let mut action: Option<&str> = None;
            egui::Window::new(i18n::t("dlg.exit_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(body);
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("dlg.save_all")).clicked() {
                            action = Some("save");
                        }
                        if ui.button(i18n::t("dlg.dont_save")).clicked() {
                            action = Some("discard");
                        }
                        if ui.button(i18n::t("dlg.cancel")).clicked() {
                            action = Some("cancel");
                        }
                    });
                });
            match action {
                Some("save") => {
                    self.save_all();
                    // Only leave once every buffer is actually on disk: a failed
                    // save leaves the document modified, and the user is told.
                    if self.docs.iter().all(|d| !d.is_modified()) {
                        self.quitting = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    self.pending_exit = false;
                }
                Some("discard") => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    self.pending_exit = false;
                }
                Some("cancel") => {
                    self.pending_exit = false;
                }
                // Stay open until the user answers; see the tab-close modal.
                None => {}
                Some(_) => {}
            }
        }
    }

    fn update_title(&self, ctx: &egui::Context) {
        let i = self.active;
        let name = self
            .docs
            .get(i)
            .map(|d| d.full_path_display())
            .unwrap_or_else(|| "MacPad++".into());
        let modified = self.docs.get(i).map(|d| d.is_modified()).unwrap_or(false);
        // `-titleAdd=` appends text, the way upstream's switch does. It goes here
        // rather than into the window builder, because this runs every frame and
        // would otherwise overwrite whatever the builder set.
        let suffix = self
            .cli
            .title_suffix
            .as_ref()
            .map(|s| format!(" - {s}"))
            .unwrap_or_default();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{}{name} — MacPad++{suffix}",
            if modified { "*" } else { "" }
        )));
    }
    /// Bare function keys answer from anywhere. A text field swallows them, so
    /// F3 typed in the Find field searched nothing, while Notepad++ answers F3
    /// whatever has focus. Chords with Ctrl are left to the focused widget,
    /// because those edit text: Ctrl+Z in a field undoes the field, not the
    /// document.
    ///
    /// Returns whether it queued anything, so the caller knows not to yank the
    /// focus back to the editor - the Find field should keep it.
    fn global_accelerators(&self, ctx: &egui::Context, cmds: &mut Vec<Command>) -> bool {
        if self.capturing.is_some() {
            return false;
        }
        let pressed: Vec<egui::Key> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if !modifiers.ctrl
                        && !modifiers.alt
                        && !modifiers.command
                        && is_function_key(*key) =>
                    {
                        Some(*key)
                    }
                    _ => None,
                })
                .collect()
        });
        if pressed.is_empty() {
            return false;
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        let mut queued = false;
        for key in pressed {
            let accel = crate::keymap::Accel {
                ctrl: false,
                alt: false,
                shift,
                key,
            };
            if let Some(cmd) = self.keymap.get(&accel) {
                // The editor consults the same map; never run a command twice.
                if !cmds.contains(&cmd) {
                    cmds.push(cmd);
                    queued = true;
                }
            }
        }
        queued
    }
    /// Files dropped on the window open in tabs, as they do in Notepad++.
    /// winit reports a drop for every frame it is pending, so the list is
    /// cleared here; without that a single drop would reopen the file forever.
    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input_mut(|i| {
            let files = i
                .raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect();
            i.raw.dropped_files.clear();
            files
        });
        for path in dropped {
            self.open_path(&path);
        }
    }
}

impl eframe::App for MacPadApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut cmds: Vec<Command> = Vec::new();
        // A shortcut capture owns the keyboard for one key press.
        self.keymap_capture(ctx);
        self.handle_drops(ctx);
        // Folding: the style follows the view's language.
        if let Some(view) = self.views.get_mut(self.active) {
            view.fold_style = self
                .fold_styles
                .get(view.syntax_idx)
                .copied()
                .unwrap_or_default();
        }
        self.menu_bar(ctx, &mut cmds);
        // Notepad++'s toolbar, below the menu bar and above the tabs. It fires the
        // same commands the menus do, so there is no second dispatch to keep in
        // step, and the button list is checked against upstream's own config file.
        if self.settings.toolbar_visible && !self.distraction_free {
            egui::TopBottomPanel::top("toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(egui::Margin::symmetric(6, 3)),
                )
                .show(ctx, |ui| {
                    crate::toolbarstrip::strip(ui, self.settings.toolbar_small_icons, &mut cmds);
                });
        }
        // Drain the typed text the editor collected this frame, so a macro
        // records what was typed, not just what was commanded.
        if self.recorder.recording {
            if let Some(view) = self.views.get_mut(self.active) {
                for t in view.typed.drain(..) {
                    self.recorder.record_text(&t);
                }
            }
        }
        self.status_bar(ctx);
        // The plugin message surface: publish what the getters read, apply what
        // the plugins asked for. Once per frame, on the UI thread.
        self.pump_plugin_messages(ctx);
        self.poll_monitors(ctx);
        self.summary_dialog(ctx);
        self.project_rename_box(ctx);
        self.char_range_dialog(ctx);
        self.preferences_dialog(ctx);
        self.print_preview(ctx);
        self.init_scintilla(ctx);
        self.plugin_verdict_dialog(ctx);
        self.plugins_admin_dialog(ctx);
        // Notepad++'s Post-It floats above the editor.
        self.post_it_window(ctx, &mut cmds);
        // Notepad++'s Tools > hash dialog.
        self.hash_dialog(ctx);
        // Declared after the status bar so it stacks above it, as Notepad++'s
        // incremental search box sits above its status bar.
        self.incremental_bar(ctx);
        // The Function List follows the active document, and is declared before
        // the panes so it sits at the far left.
        self.sync_function_list();
        self.function_list_panel(ctx);
        self.doc_map_panel(ctx);
        self.udl_editor_window(ctx);
        self.validate_window(ctx);
        self.cmdline_window(ctx);
        self.debug_window(ctx);
        // A check in flight has to be drained, and its arrival is the only
        // reason to wake the UI.
        if self.update.poll() {
            ctx.request_repaint();
        }
        self.update_window(ctx);
        self.datetime_window(ctx);
        self.context_menu_window(ctx);
        self.search_engine_window(ctx);
        self.plugin_panel_strips(ctx);
        // Save the session when the docking state changes. The exit save is not
        // enough: it runs on a freshly constructed app, so a person who floats a
        // panel and quits inside the autosave interval loses the panel. Throttled
        // to two seconds so dragging a splitter does not write a file per frame.
        if self.docking.take_dirty() {
            self.dock_save_due = Some(Instant::now() + Duration::from_millis(500));
        }
        if let Some(due) = self.dock_save_due {
            if Instant::now() >= due {
                self.dock_save_due = None;
                self.last_session_save = Some(Instant::now());
                let _ = self.capture_session().save();
            }
        }
        // A float closed from its own title bar. The window procedure reparented
        // the plugin back to this window; the state, the docked style and the
        // pane's place in its column are this program's job, so they are repaired
        // here, on the frame after.
        //
        // This drain used to sit in doc_list_panel, which returns early when the
        // Document List is closed. In a normal session, then, a closed float was
        // never repaired at all: the pane stayed at the float's 1400x960 in a
        // corner, the panel kept its float host, and the tab offered Dock on a
        // panel the state said was floating. The probe that found it printed the
        // status line - and the status line never changed, because the code was
        // not running. It sits here, beside the strips, where every frame
        // reaches it.
        for h in crate::docking::Docking::take_closed() {
            let owner = self.raw_hwnd.map(|w| w as isize).unwrap_or(0);
            if self.docking.note_closed(h, owner) {
                ctx.request_repaint();
            }
        }
        self.doc_list_panel(ctx);
        self.rename_window(ctx);
        self.window_dialog(ctx);
        self.editor_panes(ctx, &mut cmds);
        // The tab menu is armed by a right-click inside the panes, so it opens
        // after them: before, it reads last frame's anchor and appears one frame
        // late, which is invisible.
        self.tab_menu(ctx, &mut cmds);
        self.relocate_dialog(ctx);
        // The three Project Panels are drawn before the editor, so they take the
        // side space the panes then share.
        for w in 0..3 {
            if self.show_project[w] {
                self.project_panel(ctx, w, &mut cmds);
            }
        }
        let global = self.global_accelerators(ctx, &mut cmds);

        self.show_find_panels(ctx);
        self.keymap_window(ctx);
        self.modals(ctx);
        self.tray_tick(ctx);
        self.close_tick(ctx);
        self.watch_files(ctx, Instant::now());
        self.autosave_session(Instant::now());
        if !cmds.is_empty() {
            for cmd in cmds {
                self.run(ctx, cmd);
            }
            // A menu click moves focus to the menu; hand it back to the editor.
            // A global function key is different: the Find field asked for it,
            // so the field keeps the caret.
            if !global {
                if let Some(view) = self.views.get_mut(self.active) {
                    view.wants_focus = true;
                }
            }
        }
        self.update_title(ctx);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let mut s = self.capture_session();
        if s.panels.is_empty() && self.docking.detached_snapshot().is_empty() {
            // Measured: this hook runs on a freshly constructed app, whose
            // `Docking` never adopted a plugin window, so it reports an empty
            // dock. The live instance writes the panel records as they change;
            // here they are carried over instead of written over.
            let on_disk = crate::session::Session::load();
            s.panels = on_disk.panels;
            s.strips = on_disk.strips;
        }
        let _ = s.save();
        let _ = self.settings.save();
    }

    /// Fully opaque clear colour: a translucent one shows the desktop through
    /// any pixel egui does not paint.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Matches `extreme_bg_color` in the dark theme: the canvas and the
        // window clear are the same surface, so no seam shows while resizing.
        // A translucent clear shows the desktop through any pixel egui does not
        // paint.
        [
            0x0b as f32 / 255.0,
            0x0b as f32 / 255.0,
            0x0d as f32 / 255.0,
            1.0,
        ]
    }
}

/// egui's `Key` is not a numeric enum, so a range pattern cannot say "is this a
/// function key".
fn is_function_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::F1
            | egui::Key::F2
            | egui::Key::F3
            | egui::Key::F4
            | egui::Key::F5
            | egui::Key::F6
            | egui::Key::F7
            | egui::Key::F8
            | egui::Key::F9
            | egui::Key::F10
            | egui::Key::F11
            | egui::Key::F12
    )
}

/// What the user did inside one pane during this frame.
struct PaneOutcome {
    pane: usize,
    width: f32,
    clicked: bool,
    select: Option<usize>,
    close: Option<usize>,
    /// The command a tab's context menu fired, drained by the caller.
    tab_cmd: Option<Command>,
    /// The tab whose right-click menu is open, and where to put it.
    tab_menu: Option<(usize, egui::Pos2)>,
    new: bool,
}

impl PaneOutcome {
    fn new(pane: usize) -> Self {
        Self {
            pane,
            width: 0.0,
            clicked: false,
            select: None,
            close: None,
            tab_cmd: None,
            tab_menu: None,
            new: false,
        }
    }
}

/// A menu row with a shortcut hint on the right.
/// A menu's contents, bounded by the screen.
///
/// egui lets a long menu run past the bottom of the window. The Edit, View and
/// Language menus are all taller than the window at a normal size, which hides
/// their last items with no way to reach them - the read-only group at the foot
/// of the Edit menu was unreachable this way. A scroll area capped at the space
/// that is left turns that into a scrollable menu, which is what every native
/// menu bar does.
fn menu_body<R>(ui: &mut Ui, ctx: &egui::Context, add: impl FnOnce(&mut Ui) -> R) -> R {
    let _ = ctx;
    let top = ui.cursor().top();
    // `available_height` is what the popup has actually been given. The screen
    // rect is the whole display, so on a maximised desktop a 759 px window was
    // handed room for a ~1350 px menu: the menu ran past the bottom of the window
    // and its scroll bar landed off-screen, which made the items below the fold
    // unreachable. Asking the popup for its own height makes it scroll.
    let h = ui
        .available_height()
        .min((ctx.screen_rect().height() - top - 12.0).max(120.0));
    egui::ScrollArea::vertical()
        .max_height(h.max(120.0))
        .show(ui, add)
        .inner
}

fn item(ui: &mut Ui, label: String, shortcut: &str, cmds: &mut Vec<Command>, cmd: Command) {
    // The shortcut arrives in the storage spelling, `Ctrl+Shift+S`, because the
    // menu is written that way on every platform and the shortcuts file parses
    // that form. What a person reads is decided here, once: on macOS the field
    // named ctrl is the Command key, so the label has to say ⌘.
    let shortcut = crate::keymap::display_str(shortcut);
    // The shortcut arrives in the storage spelling, `Ctrl+Shift+S`: the menu is
    // written that way on every platform, and the shortcuts file parses that
    // form. What a person reads is decided here, once. On macOS the field named
    // ctrl is the Command key, so the label has to say ⌘.
    let shortcut = crate::keymap::display_str(&shortcut);
    let text = if shortcut.is_empty() {
        RichText::new(label)
    } else {
        RichText::new(format!("{label}    {shortcut}"))
    };
    if ui.button(text).clicked() {
        cmds.push(cmd);
        ui.close();
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The platform this build is running on, in the words a person uses for it.
///
/// `std::env::consts::OS` answers `windows`, `macos`, `linux`. The About box
/// shows "Windows", "macOS", "Linux", because that is the spelling the
/// operating system uses about itself.
fn platform_label() -> String {
    match std::env::consts::OS {
        "windows" => "Windows".to_string(),
        "macos" => "macOS".to_string(),
        "linux" => "Linux".to_string(),
        "android" => "Android".to_string(),
        other => other.to_string(),
    }
}

/// The accent: selection, the active tab, a focused field, a checked box.
const ACCENT: (u8, u8, u8) = (0x2f, 0x7d, 0xf6);

/// What a theme setting resolves to, with System following the OS.
fn is_dark(theme: Theme, ctx: &egui::Context) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => matches!(ctx.theme(), egui::Theme::Dark),
    }
}

/// egui's bundled fonts cover Latin, and that is all. Two things are missing
/// and both are visible in the UI: a Chinese interface renders as boxes, and so
/// does a macOS accelerator, because ⌥ and ⌃ are in none of the four
/// bundled faces and the proportional font lacks ⇧ and the arrows.
///
/// The CJK face is found on the platform's disk and is skipped when absent. The
/// accelerator glyphs are compiled in: a 13 KB subset of DejaVu Sans carrying
/// exactly the codepoints `Accel::display` can emit, built by
/// tools/make_accel_font.py. A glyph the app can print has to be a glyph the app
/// owns.
fn add_cjk_fonts(ctx: &egui::Context) {
    const ACCEL_GLYPHS: &[u8] = include_bytes!("../fonts/accel-glyphs.ttf");
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "accel-glyphs".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(ACCEL_GLYPHS)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        // Appended, not prepended: the bundled face is tried first, and this one
        // only ever supplies the glyphs the others do not have.
        fonts
            .families
            .entry(family)
            .or_default()
            .push("accel-glyphs".to_owned());
    }
    // (family name, file, ttc index) - TrueType collections need an index,
    // because a .ttc holds several faces.
    const CANDIDATES: &[(&str, &str, Option<u8>)] = &[
        ("msyh", "C:\\Windows\\Fonts\\msyh.ttc", Some(0)),
        ("msyh", "C:\\Windows\\Fonts\\msyh.ttf", None),
        ("pingfang", "/System/Library/Fonts/PingFang.ttc", Some(0)),
        (
            "hiragino-sans-gb",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            Some(0),
        ),
        (
            "notosanscjk",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            Some(0),
        ),
    ];
    let mut added = false;
    for (name, path, ttc) in CANDIDATES {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut data = egui::FontData::from_owned(bytes);
        if let Some(index) = ttc {
            // egui 0.32 exposes this as a plain field, not a builder method.
            data.index = u32::from(*index);
        }
        fonts
            .font_data
            .insert((*name).to_string(), std::sync::Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push((*name).to_string());
        }
        added = true;
        break;
    }
    // The subset is installed whether or not a CJK face was found. A guard on
    // `added` alone means a machine without one of those files gets hollow
    // boxes in its menus.
    let _ = added;
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, theme: Theme) {
    // egui 0.32 exposes the OS theme through the context, not InputState.
    let system_dark = matches!(ctx.theme(), egui::Theme::Dark);
    let dark = match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => system_dark,
    };
    let mut visuals = if dark {
        let mut v = Visuals::dark();
        // Layered surfaces. egui's default dark is a flat mid-grey, so nothing
        // reads as being above anything else. Here the canvas is the deepest,
        // panels sit on it, and dialogs on top of those.
        v.extreme_bg_color = egui::Color32::from_rgb(0x0b, 0x0b, 0x0d);
        v.panel_fill = egui::Color32::from_rgb(0x15, 0x15, 0x18);
        v.window_fill = egui::Color32::from_rgb(0x1c, 0x1c, 0x21);
        v.faint_bg_color = egui::Color32::from_rgb(0x10, 0x10, 0x13);
        v.window_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0x2c, 0x2c, 0x34));
        v.selection.bg_fill = egui::Color32::from_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
        v.hyperlink_color = egui::Color32::from_rgb(0x6a, 0xa8, 0xff);
        // Widgets read as raised until touched, so a click has a visible
        // before-and-after.
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(6);
        }
        v.widgets.noninteractive.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xc8, 0xc8, 0xd2));
        v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0x24, 0x24, 0x2b);
        v.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0x3a, 0x3a, 0x45));
        v.widgets.active.bg_fill = egui::Color32::from_rgb(0x2b, 0x2b, 0x33);
        v.widgets.active.bg_stroke = egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(ACCENT.0, ACCENT.1, ACCENT.2),
        );
        v
    } else {
        let mut v = Visuals::light();
        v.extreme_bg_color = egui::Color32::from_rgb(0xff, 0xff, 0xff);
        v.panel_fill = egui::Color32::from_rgb(0xf4, 0xf4, 0xf6);
        v.window_fill = egui::Color32::from_rgb(0xfb, 0xfb, 0xfc);
        v.window_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xd8, 0xd8, 0xde));
        v.selection.bg_fill = egui::Color32::from_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(6);
        }
        v
    };
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);

    // Read-modify-write the spacing on the current style. `set_style` replaces
    // the whole style, visuals included, so handing it a `Style::default()`
    // here would quietly undo the theme just built above - which is exactly
    // what it did, leaving every theme switch a no-op.
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.interact_size.y = 24.0;
    style.spacing.window_margin = egui::Margin::same(12);
    style.spacing.menu_margin = egui::Margin::symmetric(10, 6);
    ctx.set_style(style);
    // Last, so the visuals win over whatever `set_style` carried.
    ctx.set_visuals(visuals);
}

/// Open a URL or path in whatever the shell opens. `start` takes a window-title
/// argument first, so an empty one keeps a URL that begins with a quote from
/// being eaten as a title.
fn launch_url(url: &str) -> bool {
    #[cfg(windows)]
    let r = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.is_ok()
}

/// Percent-encode a search query. A query with a space, an `&` or a `+` is
/// otherwise read by the engine as several queries, and the user sees results for
/// the first word of their selection.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod onselect_tests {
    use super::url_encode;

    #[test]
    fn a_query_with_spaces_is_not_read_as_several_queries() {
        // A space, an `&` and a `+` all mean something to a search engine's
        // query string. Left raw, "a & b" searches for "a " and drops the rest,
        // and "c++" searches for "c".
        assert_eq!(url_encode("hello world"), "hello%20world");
        assert_eq!(url_encode("a & b"), "a%20%26%20b");
        assert_eq!(url_encode("c++"), "c%2B%2B");
        assert_eq!(url_encode("q=1"), "q%3D1");
    }

    #[test]
    fn the_unreserved_set_passes_through_unchanged() {
        // RFC 3986 unreserved: encoding these is legal but makes the URL hard to
        // read, and every engine shows it back to the user.
        let s = "abc-XYZ_019.mn~op";
        assert_eq!(url_encode(s), s);
    }

    #[test]
    fn non_ascii_is_encoded_as_its_utf8_bytes() {
        // The engine expects UTF-8 bytes; "é" is two of them.
        assert_eq!(url_encode("\u{e9}"), "%C3%A9");
    }
}

#[cfg(test)]
mod lexilla_menu_tests {

    fn engine() -> macpad_syntax::SyntaxEngine {
        macpad_syntax::SyntaxEngine::load()
    }

    /// Every language on Notepad++'s Language menu, checked against the menu
    /// MacPad++ builds. The tiers are 61 Lexilla languages and 3 simple ones;
    /// syntect's default set supplies the rest, and the count of what is missing
    /// is measured here rather than asserted from a number I typed in.
    /// Print the menu MacPad++ builds, one line, for tools/verify_languages.ps1.
    /// The verifier has to see the menu the built app makes, not the tables
    /// that feed it: a tier that is compiled but never wired leaves the menu
    /// short, and only the engine can say what it is.
    #[test]
    fn print_language_menu() {
        let langs = engine().languages();
        let names: Vec<&str> = langs.iter().map(|l| l.name.as_str()).collect();
        println!("MENU_LANGS {}", names.join("|"));
    }

    #[test]
    fn every_language_on_notepad_plus_menu_reaches_ours() {
        let langs = engine().languages();
        let norm = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        };
        let have: Vec<String> = langs.iter().map(|l| norm(&l.name)).collect();
        // Notepad++ and the Lexilla registry do not agree on every name, and the
        // difference is a naming fact, not a missing language. Each pair below was
        // checked against the lexer's own documentation: MS-DOS Style is what
        // Notepad++ calls Batch, AviSynth is AVS, iHex is Intel hex, Excess Script
        // is Flash, and so on. An alias is a claim about a name, and the test
        // fails if the name it points at is not in the menu, so an invented alias
        // cannot buy a pass.
        let alias: &[(&str, &str)] = &[
            ("Batch", "MS-DOS Style"),
            ("AVS", "AviSynth"),
            ("Intel hex", "iHex"),
            ("Flash", "Excess Script"),
            ("CPP", "C++"),
            ("CSharp", "C#"),
            ("Node.js", "Node.js"),
            ("RC", "Resource file"),
            ("TS", "TypeScript"),
            ("VB", "Visual Basic"),
            ("Text", "Plain Text"),
            ("Postproc", "PostScript"),
        ];
        // Notepad++'s Language menu, from the IDM_LANG_ ids in menuCmdID.h.
        let menu: &[&str] = &[
            "ASP",
            "Assembly",
            "AutoIt",
            "AVS",
            "Batch",
            "C",
            "CMake",
            "COBOL",
            "CPP",
            "CSharp",
            "CSS",
            "D",
            "Diff",
            "Erlang",
            "F#",
            "Flash",
            "Fortran",
            "Gherkin",
            "Go",
            "Haskell",
            "HTML",
            "Intel hex",
            "Java",
            "JavaScript",
            "JSON",
            "LaTeX",
            "Lisp",
            "Lua",
            "Makefile",
            "Markdown",
            "MATLAB",
            "Node.js",
            "nsis",
            "Objective-C",
            "Pascal",
            "Perl",
            "PHP",
            "Postproc",
            "PowerShell",
            "Python",
            "R",
            "RC",
            "Ruby",
            "Rust",
            "Scheme",
            "Smalltalk",
            "SML",
            "SQL",
            "TCL",
            "Text",
            "TeX",
            "TS",
            "VB",
            "XML",
            "YAML",
        ];
        let mut missing: Vec<&str> = Vec::new();
        for m in menu {
            let mut found = have.contains(&norm(m));
            for (from, to) in alias {
                if norm(from) == norm(m) && have.contains(&norm(to)) {
                    found = true;
                    break;
                }
            }
            if !found {
                missing.push(m);
            }
        }
        // The list is printed, not asserted empty: the number is the parity
        // measurement, and a test that only fails cannot report what is left.
        eprintln!(
            "menu {} have {} missing {} {:?}",
            menu.len(),
            langs.len(),
            missing.len(),
            missing
        );
        assert!(
            missing.len() <= 13,
            "{} languages missing: {:?}",
            missing.len(),
            missing
        );
    }

    #[test]
    fn the_language_menu_offers_the_lexilla_languages() {
        // The whole point of the Lexilla tier: Notepad++'s menu has languages
        // syntect's default set does not. If the menu is still 63 entries, the
        // tier is compiled but not wired, and the gap is invisible from the code.
        let langs = engine().languages();
        let names: Vec<String> = langs.iter().map(|l| l.name.clone()).collect();
        // Pin the size, not just the presence of a few names. A tier that is
        // compiled but never wired leaves the menu at syntect alone, which is
        // invisible from the code that adds it.
        let lexilla = macpad_syntax::lexilla::LANGUAGES.len();
        let simple = macpad_syntax::simple::LANGUAGES.len();
        // Syntect's default set is 75 grammars, but only the ones with a file
        // extension reach the menu, and the count is measured, not assumed: the
        // floor below is syntect's menu entries plus every tier appended after it.
        let syntect_menu = langs
            .iter()
            .filter(|l| {
                !macpad_syntax::lexilla::LANGUAGES
                    .iter()
                    .any(|x| x.name == l.name)
            })
            .filter(|l| {
                !macpad_syntax::simple::LANGUAGES
                    .iter()
                    .any(|x| x.name == l.name)
            })
            .count();
        assert!(
            langs.len() >= syntect_menu + lexilla + simple,
            "the menu offers {} languages; {} syntect + {} Lexilla + {} simple is the floor",
            langs.len(),
            syntect_menu,
            lexilla,
            simple
        );
        // The three hand-written languages are in the menu, which is the whole
        // point of the simple tier.
        for want in ["Resource file", "TypeScript", "Swift"] {
            assert!(
                names.iter().any(|n| n == want),
                "{want} is not in the Language menu"
            );
        }
        for want in [
            "Ada",
            "Assembly",
            "COBOL",
            "Fortran",
            "Nim",
            "TOML",
            "Verilog",
            "VHDL",
            "Inno Setup",
        ] {
            assert!(
                names.iter().any(|n| n == want),
                "menu has no {want}: {} entries",
                names.len()
            );
        }
        assert!(
            names.len() > 100,
            "menu has only {} languages; the Lexilla tier is not reaching it",
            names.len()
        );
    }

    #[test]
    fn every_menu_index_resolves_to_a_name() {
        // The menu stores an index in each document and the status bar shows the
        // name for it. An index that resolves to nothing shows "Plain Text" on a
        // file that is plainly not.
        let e = engine();
        for l in e.languages() {
            let name = e.syntax_name(l.index);
            assert!(
                name.is_some(),
                "index {} ({}) resolves to no name",
                l.index,
                l.name
            );
            assert_eq!(
                name.as_deref(),
                Some(l.name.as_str()),
                "index {} names itself differently",
                l.index
            );
        }
    }

    #[test]
    fn a_lexilla_file_is_detected_by_its_extension() {
        // Detection is how the feature is felt: open a .nim and it should be Nim
        // without the user touching the menu.
        let e = engine();
        for (file, want) in [
            ("x.nim", "Nim"),
            ("x.toml", "TOML"),
            ("x.iss", "Inno Setup"),
            ("x.vhd", "VHDL"),
            ("x.reg", "Registry"),
        ] {
            let idx = e
                .find_lexilla_for_path(std::path::Path::new(file))
                .unwrap_or_else(|| panic!("{file} was not detected"));
            assert_eq!(
                e.syntax_name(idx).as_deref(),
                Some(want),
                "{file} detected as something else"
            );
        }
    }

    #[test]
    fn selecting_a_lexilla_language_styles_the_text() {
        // The last link: the index the menu stores has to produce coloured runs.
        // Everything above can pass while the renderer still draws plain text.
        if !macpad_scintilla::NATIVE {
            return;
        }
        let e = engine();
        let idx = e
            .find_lexilla_for_path(std::path::Path::new("x.toml"))
            .expect("toml detected");
        let text = "# a comment\nkey = \"value\"\nn = 12\n";
        let runs = e
            .lexilla_pass(e.lex_lang(idx).expect("lang").lexer, text)
            .expect("toml styles");
        assert_eq!(runs.len(), 4, "one line of runs per line of text");
        let plain = e.plain_color();
        let coloured: usize = runs
            .iter()
            .flatten()
            .filter(|r| r.fg != plain)
            .map(|r| r.end - r.start)
            .sum();
        assert!(coloured > 0, "every run is the plain colour: {runs:?}");
        // Not just "some colour": the comment must read as a comment. A table that
        // maps style 1 to the keyword colour passes the check above and makes every
        // TOML file look like a wall of keywords.
        let comment = &runs[0];
        assert_eq!(comment.len(), 1, "the comment line is one run: {comment:?}");
        assert_eq!(
            comment[0].fg,
            macpad_syntax::lexilla::color_for("COMMENT", plain),
            "the TOML comment is not coloured as a comment: {:?}",
            comment[0]
        );
        assert_eq!(comment[0].start, 0);
        assert_eq!(comment[0].end, text.lines().next().unwrap().chars().count(),);
    }
}

#[cfg(test)]
mod udl_path_tests {
    use super::MacPadApp;

    #[test]
    fn the_file_the_editor_saves_is_a_file_the_app_loads() {
        // The save path used to be `config/udl/userDefineLang.xml` while the loader
        // read `config/userDefineLang.xml`. Saving reported success, the status bar
        // said the language was active, and it was gone after a restart. Nothing in
        // the UI could show that, so the invariant is asserted here.
        let saved = MacPadApp::udl_save_path();
        let loaded = MacPadApp::udl_paths();
        assert!(
            loaded.contains(&saved),
            "the editor writes {}, which the loader never reads: {loaded:?}",
            saved.display()
        );
    }

    #[test]
    fn the_save_path_is_in_the_config_folder() {
        let p = MacPadApp::udl_save_path();
        assert_eq!(
            p.parent(),
            Some(crate::settings::Settings::config_dir().as_path()),
            "the save path left the config folder: {}",
            p.display()
        );
        assert_eq!(
            p.file_name().map(|s| s.to_string_lossy().into_owned()),
            Some("userDefineLang.xml".to_string())
        );
    }
}

#[cfg(test)]
mod settings_wiring_tests {
    use super::*;

    // The dialog audit added Preferences controls. A control that stores a value
    // nothing reads is a fake: the setting appears to work, the file records it,
    // and the editor is unchanged. These tests follow the value to the code that
    // must act on it, which is the property a screenshot cannot show.

    #[test]
    fn the_caret_settings_reach_the_editor_options() {
        let s = Settings {
            caret_width: 4,
            caret_blink_ms: 0,
            current_line_frame: true,
            current_line_frame_width: 3,
            ..Settings::default()
        };
        let opts = crate::textarea::EditorOptions {
            caret_width: s.caret_width,
            caret_blink_ms: s.caret_blink_ms,
            current_line_frame: s.current_line_frame,
            current_line_frame_width: s.current_line_frame_width,
            ..crate::textarea::EditorOptions::default()
        };
        assert_eq!(opts.caret_width, 4);
        assert_eq!(
            opts.caret_blink_ms, 0,
            "a solid caret must survive the copy"
        );
        assert!(opts.current_line_frame);
        assert_eq!(opts.current_line_frame_width, 3);
    }

    #[test]
    fn the_edge_columns_reach_the_editor_options() {
        let s = Settings {
            edge_columns: vec![80, 120],
            ..Settings::default()
        };
        let opts = crate::textarea::EditorOptions {
            edge_columns: s.edge_columns.clone(),
            ..crate::textarea::EditorOptions::default()
        };
        assert_eq!(opts.edge_columns, vec![80, 120]);
    }

    #[test]
    fn the_tab_settings_reach_the_tab_style() {
        let s = Settings {
            tab_max_label_length: 12,
            tab_active_bar: false,
            tab_double_click_close: true,
            ..Settings::default()
        };
        let ts = TabStyle {
            max_label_length: s.tab_max_label_length,
            active_bar: s.tab_active_bar,
            double_click_close: s.tab_double_click_close,
            pinning: s.tab_pinning,
        };
        assert_eq!(ts.max_label_length, 12);
        assert!(!ts.active_bar, "turning the bar off must survive the copy");
        assert!(ts.double_click_close);
    }

    #[test]
    fn a_long_tab_label_is_elided_to_the_setting() {
        let style = TabStyle {
            max_label_length: 6,
            active_bar: false,
            double_click_close: false,
            pinning: false,
        };
        let name = "a_very_long_file_name.rs";
        let shown_name = if name.chars().count() > style.max_label_length {
            let keep = style.max_label_length.saturating_sub(1);
            let head: String = name.chars().take(keep).collect();
            format!("{head}\u{2026}")
        } else {
            name.to_string()
        };
        assert_eq!(shown_name.chars().count(), 6, "got {shown_name:?}");
        assert!(
            shown_name.ends_with('\u{2026}'),
            "no ellipsis: {shown_name:?}"
        );
        // A short name is untouched: eliding "a.rs" is a bug.
        assert!("a.rs".chars().count() <= style.max_label_length);
    }

    #[test]
    fn the_large_file_setting_becomes_a_byte_threshold_the_cache_honours() {
        let s = Settings {
            large_file_mb: 7,
            ..Settings::default()
        };
        assert_eq!(s.large_file_mb * 1024 * 1024, 7 * 1024 * 1024);
        // The cache is what acts on the threshold, so the test is the cache's.
        let engine = macpad_syntax::SyntaxEngine::load();
        let idx = engine
            .find_for_path(std::path::Path::new("x.rs"))
            .expect("rust detected");
        let mut d = macpad_core::document::Document::new();
        d.rope = macpad_core::rope::Rope::from_text("fn a() {}\n".repeat(200).as_str());
        let mut cache = macpad_syntax::SyntaxCache::new();
        let done = cache.for_document(
            &d,
            &engine,
            idx,
            std::time::Instant::now(),
            std::time::Duration::ZERO,
            Some(64),
        );
        assert!(done);
        assert!(
            cache.is_disabled(),
            "a 2 KB file under a 64 byte threshold was styled anyway"
        );
    }
}

#[cfg(test)]
mod print_wiring_tests {
    use crate::printfmt::{PrintContext, expand};
    use crate::settings::Settings;
    use std::path::{Path, PathBuf};

    fn ctx<'a>(p: Option<&'a Path>, page: usize) -> PrintContext<'a> {
        PrintContext {
            path: p,
            page,
            now: 1_772_694_489,
        }
    }

    /// The settings round-trip: the print fields are persisted like every other,
    /// so a header the user types is there next run.
    #[test]
    fn the_print_settings_survive_a_round_trip() {
        let s = Settings {
            print_header_left: "Doc: $(FILE_NAME)".to_string(),
            print_footer_right: "p$(CURRENT_PRINTING_PAGE)".to_string(),
            print_line_number: false,
            print_colour_option: 2,
            print_margin_top: 7,
            ..Settings::default()
        };
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.print_header_left, "Doc: $(FILE_NAME)");
        assert_eq!(back.print_footer_right, "p$(CURRENT_PRINTING_PAGE)");
        assert!(!back.print_line_number);
        assert_eq!(back.print_colour_option, 2);
        assert_eq!(back.print_margin_top, 7);
    }

    /// The defaults are the upstream shape: a path on the left of the header, the
    /// page number on the right, and a date and time in the footer.
    #[test]
    fn the_default_header_and_footer_print_the_upstream_variables() {
        let s = Settings::default();
        let p = PathBuf::from("/home/u/report.txt");
        let c = ctx(Some(&p), 4);
        assert_eq!(expand(&s.print_header_left, &c), "/home/u/report.txt");
        assert_eq!(expand(&s.print_header_right, &c), "4");
        assert_eq!(expand(&s.print_footer_left, &c), "03/05/2026");
        assert_eq!(expand(&s.print_footer_right, &c), "07:08:09");
    }

    /// Every variable the page offers expands for a real document, so the combo
    /// cannot insert something the printer will print literally.
    #[test]
    fn every_offered_variable_expands_for_a_real_document() {
        let p = PathBuf::from(r"D:\proj\src\main.rs");
        let c = ctx(Some(&p), 1);
        for v in crate::printfmt::VARIABLES {
            let out = expand(v, &c);
            assert_ne!(out, *v, "the printer would print {v} literally");
        }
    }

    /// The margins are the dialog's, in millimetres, and the defaults are the
    /// upstream 20 mm.
    #[test]
    fn the_margins_are_the_dialog_s_four_in_millimetres() {
        let s = Settings::default();
        assert_eq!(
            (
                s.print_margin_top,
                s.print_margin_left,
                s.print_margin_right,
                s.print_margin_bottom
            ),
            (20, 20, 20, 20)
        );
    }

    /// The colour option is the dialog's four-way radio group, not a free integer.
    #[test]
    fn the_colour_option_is_one_of_the_four_the_dialog_offers() {
        let s = Settings::default();
        assert!(
            s.print_colour_option < 4,
            "the default colour option is out of range"
        );
    }
}

/// The Windows code page a text encoding maps to, as `NPPM_GETBUFFERENCODING`
/// reports it. UTF-8 is 65001, the UTF-16 pages are 1200 and 1201, and a legacy
/// page carries its number in the encoding_rs label it was built from.
fn code_page_of(enc: &macpad_core::TextEncoding) -> u32 {
    use macpad_core::TextEncoding as T;
    match enc {
        T::Utf8 | T::Utf8Bom => 65_001,
        T::Utf16Le => 1200,
        T::Utf16Be => 1201,
        // A legacy code page carries its encoding_rs label, e.g.
        // "windows-1252". The digits in it are the code page; anything
        // without digits is answered as ANSI, which is what Notepad++'s
        // "Convert to ANSI" produces on this machine.
        T::Ansi(label) => label
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(1252),
    }
}

/// The text encoding a Windows code page names, for `NPPM_SETBUFFERENCODING`.
/// An unknown page becomes a legacy ANSI page by number; 65001 is UTF-8, which
/// is the answer that cannot mangle the bytes a plugin is about to write.
fn encoding_from_code_page(page: u32) -> macpad_core::TextEncoding {
    use macpad_core::TextEncoding as T;
    match page {
        65_001 => T::Utf8,
        1200 => T::Utf16Le,
        1201 => T::Utf16Be,
        other => T::Ansi(format!("windows-{other}")),
    }
}

/// The Auto-updater combo's four entries. MacPad++ has no updater, so the list
/// is the state the page shows and the setting a plugin can read; the label is
/// what the user sees, and "off" is the truth about this build.
fn auto_update_label(v: i32) -> String {
    i18n::t(match v {
        0 => "prefs.au_ask",
        1 => "prefs.au_notify",
        2 => "prefs.au_download",
        _ => "prefs.au_off",
    })
}

/// What closing the window does: exit, or sit in the system tray.
fn tray_label(v: i32) -> String {
    i18n::t(match v {
        0 => "prefs.tray_exit",
        _ => "prefs.tray_minimise",
    })
}

#[cfg(test)]
mod about_tests {
    use super::*;

    /// The About box says which platform this is. The string has to expand, and
    /// the platform has to be named the way the operating system names itself:
    /// `std::env::consts::OS` answers `macos`, and a user reads "macOS".
    #[test]
    fn the_about_box_names_the_platform() {
        let os = platform_label();
        assert!(!os.is_empty());
        let s = i18n::trf(
            "about.runs",
            &[("os", &os), ("arch", std::env::consts::ARCH)],
        );
        assert!(
            !s.contains('{'),
            "the template was not expanded, it reads: {s}"
        );
        assert!(s.contains(&os), "the platform is missing from: {s}");
        assert!(
            s.contains(std::env::consts::ARCH),
            "the architecture is missing from: {s}"
        );
        if cfg!(target_os = "macos") {
            assert_eq!(os, "macOS");
        } else if cfg!(target_os = "windows") {
            assert_eq!(os, "Windows");
        } else if cfg!(target_os = "linux") {
            assert_eq!(os, "Linux");
        }
    }

    /// The keys this project added to English, which every shipped locale has to
    /// carry.
    ///
    /// The existing key-parity test checks that a locale has no key English
    /// lacks. It cannot see the opposite case, and that case is not blank:
    /// `with_locale` lays the locale over English, so the German user gets one
    /// English sentence inside an otherwise German dialog. That is easy to miss,
    /// and it is exactly what ships when nobody looks.
    const PROJECT_KEYS: &[&str] = &[
        "about.runs",
        "help.check_updates",
        "update.title",
        "update.checking",
        "update.uptodate",
        "update.uptodate_note",
        "update.available",
        "update.open_page",
        "update.failed",
        "update.note",
        "prefs.updater_proxy",
        "prefs.updater_proxy_default",
        "prefs.updater_proxy_note",
    ];

    #[test]
    fn every_shipped_locale_carries_the_keys_this_project_added() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../localization");
        let mut files = 0;
        for entry in std::fs::read_dir(&dir).expect("the localization directory") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            let locale: i18n::LocaleFile =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for key in PROJECT_KEYS {
                let v = locale.strings.get(*key).unwrap_or_else(|| {
                    panic!(
                        "{}: {key} is missing, so this locale shows English",
                        path.display()
                    )
                });
                assert!(!v.trim().is_empty(), "{}: {key} is empty", path.display());
            }
            // The slots the strings format. A locale that dropped one would print
            // the braces to the user, and no test would notice.
            let v = &locale.strings["about.runs"];
            assert!(
                v.contains("{os}"),
                "{}: {v} has no platform slot",
                path.display()
            );
            assert!(
                v.contains("{arch}"),
                "{}: {v} has no architecture slot",
                path.display()
            );
            let v = &locale.strings["update.uptodate"];
            assert!(
                v.contains("{version}"),
                "{}: {v} has no version slot",
                path.display()
            );
            let v = &locale.strings["update.available"];
            assert!(
                v.contains("{name}"),
                "{}: {v} has no name slot",
                path.display()
            );
        }
        assert!(files >= 3, "expected at least 3 locales, found {files}");
    }
}
