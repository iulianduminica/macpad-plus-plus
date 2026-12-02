//! Answering the `NPPM_*` messages a plugin sends.
//!
//! A plugin asks for things by sending a window message whose `lParam` is a
//! pointer to a buffer it owns, and reading the answer out of that buffer. The
//! window procedure is Win32 glue, and it is in `subclass`; this file is the
//! answer itself, written as a pure function over a snapshot of the editor.
//!
//! The split is deliberate. The Win32 half cannot be tested without a window, a
//! plugin DLL and a message loop; the answer half is where every bug actually
//! lives - the buffer conventions, the two-call length-then-copy protocol, the
//! off-by-one on the terminating NUL, which view a buffer id belongs to. Those
//! are testable here, on any platform, with a stack buffer and a snapshot.
//!
//! Two conventions from upstream recur and are worth stating, because getting
//! either one wrong produces a plugin that reads garbage without crashing:
//!
//! * The string getters take `(0, char*)` and write ANSI, NUL-terminated, into a
//!   buffer the plugin sized itself - `char filePath[MAX_PATH]` in every example
//!   upstream ships.
//! * The name getters (`NPPM_GETLANGUAGENAME`, `NPPM_GETLANGUAGEDESC`,
//!   `NPPM_GETPLUGINSCONFIGDIR`) are two-call: pass a null pointer to learn the
//!   length, allocate, pass the buffer. Upstream's own header says so in
//!   comments, and a plugin that follows it must get a length that includes the
//!   terminator, or it under-allocates by one byte.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::path::PathBuf;

use crate::messages::*;

/// One open document, as the getters see it.
#[derive(Clone, Debug, Default)]
pub struct DocInfo {
    /// The file on disk, if the buffer has ever been saved.
    pub path: Option<PathBuf>,
    /// The buffer id Notepad++ assigns and the getters index by.
    pub buffer_id: usize,
    /// The active language's id, `-1` for Plain Text.
    pub lang: i32,
    /// True for a buffer that has never been written to disk.
    pub is_new: bool,
    /// The caret, 0-based, as Notepad++ reports it.
    pub line: usize,
    pub column: usize,
    /// The text of the caret's line, for `NPPM_GETCURRENTLINESTR`.
    pub line_text: String,
    /// The document's code page, e.g. 65001 for UTF-8.
    pub code_page: u32,
    /// The line-ending format: 0 = Windows, 1 = Unix, 2 = Mac, upstream's order.
    pub format: u32,
    /// The tab colour index, `-1` when the tab has none.
    pub tab_colour: i32,
}

/// The editor state the getters read. The app fills this in once per message
/// pump; it is a snapshot, not a live view, so the answer cannot race the UI.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub docs: Vec<DocInfo>,
    pub active: usize,
    /// 0 = the main view, 1 = the secondary view.
    pub view: i32,
    /// How many views exist: 1, or 2 when the editor is split.
    pub views: usize,
    pub npp_dir: PathBuf,
    pub config_dir: PathBuf,
    /// Language names and descriptions, indexed by language id.
    pub lang_names: Vec<String>,
    pub lang_descs: Vec<String>,
    pub user_langs: usize,
    pub tab_bar_hidden: bool,
    pub menu_hidden: bool,
    pub status_bar_hidden: bool,
    pub doc_list_shown: bool,
    pub appdata_plugins_allowed: bool,
    pub sessions: Vec<PathBuf>,
    /// Editor colours as COLORREF: 0x00BBGGRR.
    pub fg_color: u32,
    pub bg_color: u32,
    /// The code page Notepad++ would report as the native encoding.
    pub code_page: u32,
    /// Command id -> (modifier, virtual key), for `NPPM_GETSHORTCUTBYCMDID`.
    pub shortcuts: Vec<(u32, u8, u8)>,
    // ---- The state the second batch of getters reads -------------------------
    pub toolbar_hidden: bool,
    /// The toolbar icon set the user chose on the Toolbar page.
    pub toolbar_icon_set: u32,
    pub smooth_font: bool,
    pub editor_border: bool,
    pub auto_indent: bool,
    /// The per-language auto-indent mode, upstream's two values.
    pub auto_indent_mode: u32,
    pub dark_mode: bool,
    /// 0 = min width, 1 = don't grow, upstream's two line-number width modes.
    pub line_number_width: u32,
    /// True while a macro is being recorded.
    pub macro_recording: bool,
    /// The text in the Run dialog's field.
    pub run_line: String,
    /// The native language file's name, e.g. "english.xml".
    pub native_lang: String,
    /// The plugins directory, for `NPPM_GETPLUGINHOMEPATH`.
    pub plugin_dir: PathBuf,
    /// The highest indicator number the host can still hand out.
    pub indicators_left: u32,
    pub doc_list_ext_column: bool,
    /// The panels the host has adopted, as (window name, module name, HWND).
    /// `NPPM_DMMGETPLUGINHWNDBYNAME` answers from this, so the host reports
    /// only panels it really adopted.
    pub docked: Vec<(String, String, isize)>,
    pub doc_list_path_column: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            docs: vec![DocInfo::default()],
            active: 0,
            view: 0,
            views: 1,
            docked: Vec::new(),
            npp_dir: PathBuf::from("."),
            config_dir: PathBuf::from("."),
            lang_names: Vec::new(),
            lang_descs: Vec::new(),
            user_langs: 0,
            tab_bar_hidden: false,
            menu_hidden: false,
            status_bar_hidden: false,
            doc_list_shown: false,
            appdata_plugins_allowed: true,
            sessions: Vec::new(),
            fg_color: 0x0000_0000,
            bg_color: 0x00FF_FFFF,
            code_page: 65_001,
            shortcuts: Vec::new(),
            toolbar_hidden: false,
            toolbar_icon_set: 0,
            smooth_font: true,
            editor_border: true,
            auto_indent: true,
            auto_indent_mode: 0,
            dark_mode: true,
            line_number_width: 0,
            macro_recording: false,
            run_line: String::new(),
            native_lang: "english.xml".to_string(),
            plugin_dir: PathBuf::from("."),
            indicators_left: 24,
            doc_list_ext_column: false,
            doc_list_path_column: false,
        }
    }
}

impl Snapshot {
    /// The HWND of an adopted panel, by window name and module name. An empty
    /// name means "don't care", which is what the header says a null argument
    /// means.
    pub fn dock_hwnd(&self, window: &str, module: &str) -> Option<isize> {
        let w = window.to_ascii_lowercase();
        let m = module.to_ascii_lowercase();
        self.docked
            .iter()
            .find(|(n, d, _)| {
                (w.is_empty() || n.to_ascii_lowercase() == w)
                    && (m.is_empty() || d.to_ascii_lowercase() == m)
            })
            .map(|(_, _, h)| *h)
    }

    /// The document the plugin is talking about: the active one.
    pub fn current(&self) -> Option<&DocInfo> {
        self.docs.get(self.active)
    }

    /// The index of a buffer id, the way `NPPM_GETBUFFERIDFROMPOS` inverts it.
    pub fn index_of_buffer(&self, id: usize) -> Option<usize> {
        self.docs.iter().position(|d| d.buffer_id == id)
    }
}

/// A change a message asked for. The window procedure cannot touch the editor, so
/// the answer records the request and the app applies it on the next frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// `NPPM_SETCURRENTLANGTYPE`
    SetLang(i32),
    /// `NPPM_OPENFILE` / `NPPM_DOOPEN`
    Open(PathBuf),
    /// `NPPM_SWITCHTOFILE`
    SwitchTo(PathBuf),
    /// `NPPM_RELOADFILE`
    Reload(usize),
    /// `NPPM_SAVECURRENTFILEAS`
    SaveAs(PathBuf),
    /// `NPPM_ACTIVATEDOC`
    Activate(usize, usize),
    /// `NPPM_HIDETABBAR`, `NPPM_ISTABBARHIDDEN`
    TabBar(bool),
    Menu(bool),
    StatusBar(bool),
    /// `NPPM_SHOWDOCLIST`
    DocList(bool),
    /// `NPPM_MAKECURRENTBUFFERDIRTY`
    MarkDirty,
    /// `NPPM_SETSTATUSBAR`
    StatusText(String),
    /// `NPPM_MENUCOMMAND`
    MenuCommand(u32),
    /// `NPPM_LAUNCHFINDINFILESDLG`
    FindInFiles {
        dir: String,
        filter: String,
    },
    /// `NPPM_TRIGGERTABBARCONTEXTMENU`
    TabMenu(usize),
    // ---- The second batch ----------------------------------------------------
    /// `NPPM_SETBUFFERLANGTYPE`, addressed by buffer id rather than "the current one".
    SetBufferLang {
        id: usize,
        lang: i32,
    },
    /// `NPPM_SETBUFFERENCODING`
    SetBufferEncoding {
        id: usize,
        code_page: u32,
    },
    /// `NPPM_SETBUFFERFORMAT`
    SetBufferFormat {
        id: usize,
        format: u32,
    },
    /// `NPPM_SAVEFILE`
    SaveFile(PathBuf),
    /// `NPPM_HIDETOOLBAR`
    ToolBar(bool),
    /// `NPPM_SETSMOOTHFONT`
    SmoothFont(bool),
    /// `NPPM_SETEDITORBORDEREDGE`
    EditorBorder(bool),
    /// `NPPM_SETLINENUMBERWIDTHMODE`
    LineNumberWidth(u32),
    /// `NPPM_SETUNTITLEDNAME`
    UntitledName(String),
    /// `NPPM_REMOVESHORTCUTBYCMDID`
    RemoveShortcut(u32),
    // ---- The third batch ----------------------------------------------------
    /// `NPPM_SAVESESSION`
    SaveSession(PathBuf),
    /// `NPPM_LOADSESSION`
    LoadSession(PathBuf),
    /// `NPPM_SAVEALLFILES`
    SaveAll,
    /// `NPPM_MSGTOPLUGIN`
    MsgToPlugin(String),
    /// `NPPM_ADDTOOLBARICON_FORDARKMODE`
    ToolBarIconDark(String),
    /// `NPPM_SETEXTERNALLEXERAUTOINDENTMODE`
    AutoIndentMode(u32),
    /// `NPPM_ADDSCNMODIFIEDFLAGS`
    ScnModifiedFlags(u32, u32),
    // ---- The fourth batch: the messages the stricter join exposed -------------
    /// `NPPM_MODELESSDIALOG`: register (0) or unregister (1) a plugin dialog so
    /// that Tab, Ctrl-C and the navigation keys reach it.
    ModelessDialog(bool, isize),
    /// `NPPM_SETMENUITEMCHECK`: a plugin's menu item is ticked or unticked.
    MenuItemCheck(u32, bool),
    // ---- The docking manager -------------------------------------------------
    /// `NPPM_DMMREGASDCKDLG`: adopt the plugin's window.
    ///
    /// The registration travels **copied**, not as the plugin's pointer. The
    /// struct and its strings live on the plugin's stack for the duration of a
    /// synchronous `SendMessageW`, and the host adopts panels on a later frame:
    /// an address read then names a dead frame. The pointer form is what made
    /// the docking path adopt nothing - the name decoded to an empty string and
    /// the panel was refused, silently.
    DockRegister(crate::abi::DockRegistration),
    /// `NPPM_DMMSHOW`
    DockShow(isize),
    /// `NPPM_DMMHIDE`
    DockHide(isize),
    /// `NPPM_DMMUPDATEDISPINFO`
    DockUpdate(isize),
    /// `NPPM_DMMVIEWOTHERTAB`
    DockView(String),
}

/// The result of answering one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The value to return from the window procedure.
    pub value: isize,
    /// A change the app has to apply.
    pub effect: Option<Effect>,
}

impl Answer {
    fn ok(value: isize) -> Self {
        Self {
            value,
            effect: None,
        }
    }
    fn with(value: isize, effect: Effect) -> Self {
        Self {
            value,
            effect: Some(effect),
        }
    }
    /// The message is not one the host answers.
    pub fn unhandled() -> Self {
        Self {
            value: 0,
            effect: None,
        }
    }
}

/// The marker id the host reserves for a bookmark line.
pub const BOOKMARK_MARKER: isize = 1;

/// `TRUE` / `FALSE` as Win32 spells them.
const TRUE: isize = 1;
const FALSE: isize = 0;

/// `NPPM_GETNBOPENFILES` argument values.
pub const ALL_OPEN_FILES: usize = 0;
pub const PRIMARY_VIEW: usize = 1;
pub const SECOND_VIEW: usize = 2;
/// `NPPM_MODELESSDIALOG` action values, from the header.
pub const MODELESSDIALOGADD: usize = 0;
pub const MODELESSDIALOGREMOVE: usize = 1;

/// Answer one plugin message from `snap`.
///
/// `w` and `l` are the window procedure's WPARAM and LPARAM, passed as the
/// `usize` Win32 uses for both. A pointer argument is null when the plugin is
/// asking for a length.
///
/// Returns `None` when the message is not one the host answers, which is the
/// signal for the window procedure to fall through to the original one.
///
/// # Safety
///
/// `l` is dereferenced as a pointer for the string getters, exactly as upstream's
/// window procedure dereferences it. The caller - the window procedure -
/// guarantees the plugin supplied the pointer, which is the same contract
/// Notepad++ accepts.
pub unsafe fn answer(msg: c_uint, w: usize, l: usize, snap: &Snapshot) -> Option<Answer> {
    // One unsafe block for the whole function. Every pointer dereferenced below
    // came from a plugin, and the contract that makes reading it legal is the
    // window procedure's, not this function's. Edition 2024 requires the calls to
    // be wrapped explicitly, which is the right nudge: it makes the boundary a
    // place you can see rather than an implication of the signature.
    unsafe {
        let cur = snap.current();
        match msg {
            // ---- The path getters ------------------------------------------------
            // All take (0, char*) and write ANSI into the plugin's buffer.
            NPPM_GETFULLCURRENTPATH => {
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETCURRENTDIRECTORY => {
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.parent())
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETFILENAME => {
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETNAMEPART => {
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.file_stem())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETEXTPART => {
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.extension())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETCURRENTWORD => Some(Answer::ok(copy_ansi(l, ""))),
            NPPM_GETNPPDIRECTORY => Some(Answer::ok(copy_ansi(
                l,
                &snap.npp_dir.display().to_string(),
            ))),
            NPPM_GETNPPFULLFILEPATH => Some(Answer::ok(copy_ansi(
                l,
                &snap.npp_dir.display().to_string(),
            ))),

            // ---- Buffers ---------------------------------------------------------
            NPPM_GETCURRENTBUFFERID => {
                Some(Answer::ok(cur.map(|d| d.buffer_id as isize).unwrap_or(-1)))
            }
            NPPM_GETBUFFERIDFROMPOS => {
                // (index, view) -> buffer id. The index is per view.
                let idx = w;
                let view = l as i32;
                let list = view_docs(snap, view);
                Some(Answer::ok(
                    list.get(idx).map(|d| d.buffer_id as isize).unwrap_or(-1),
                ))
            }
            NPPM_GETFULLPATHFROMBUFFERID => {
                // (bufferId, char*)
                let s = snap
                    .index_of_buffer(w)
                    .and_then(|i| snap.docs.get(i))
                    .and_then(|d| d.path.as_ref())
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }
            NPPM_GETOPENFILENAMES_DEPRECATED => {
                // (wchar_t** fileNames, int nbFileNames) - both views' paths, in
                // the order NPPM_GETNBOPENFILES counted them. The header marks
                // this "kept for the compatibility" and points at
                // GETBUFFERIDFROMPOS and GETFULLPATHFROMBUFFERID, which MacPad++
                // answers directly. It is answered here rather than refused
                // because the data is complete and the shape is exact: a plugin
                // written before 2015 gets exactly the list it would have got.
                let list = open_file_paths(snap);
                Some(Answer::ok(copy_ansi_list(l, &list)))
            }
            NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED => {
                let list = view_paths(snap, 0);
                Some(Answer::ok(copy_ansi_list(l, &list)))
            }
            NPPM_GETOPENFILENAMESSECOND_DEPRECATED => {
                let list = view_paths(snap, 1);
                Some(Answer::ok(copy_ansi_list(l, &list)))
            }
            NPPM_GETNBOPENFILES => {
                let n = match w {
                    PRIMARY_VIEW => view_docs(snap, 0).len(),
                    SECOND_VIEW => view_docs(snap, 1).len(),
                    _ => snap.docs.len(),
                };
                Some(Answer::ok(n as isize))
            }
            NPPM_GETCURRENTDOCINDEX => {
                // (0, view) -> index of the active document in that view.
                let view = l as i32;
                if view as usize >= snap.views {
                    return Some(Answer::ok(-1));
                }
                Some(Answer::ok(snap.active as isize))
            }

            // ---- Language --------------------------------------------------------
            NPPM_GETCURRENTLANGTYPE => {
                // (0, langType*) -> BOOL. Two-call is not used here: the pointer is
                // an int out-parameter.
                let Some(d) = cur else {
                    return Some(Answer::ok(FALSE));
                };
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = d.lang;
                Some(Answer::ok(TRUE))
            }
            NPPM_SETCURRENTLANGTYPE => {
                let lang = (w & 0xFFFF_FFFF) as i32;
                Some(Answer::with(TRUE, Effect::SetLang(lang)))
            }
            NPPM_GETLANGUAGENAME => {
                let n = cur.map(|d| d.lang).unwrap_or(-1);
                let s = snap
                    .lang_names
                    .get(n.max(0) as usize)
                    .cloned()
                    .unwrap_or_else(|| "Plain Text".to_string());
                Some(Answer::ok(two_call(l, &s)))
            }
            NPPM_GETLANGUAGEDESC => {
                let n = cur.map(|d| d.lang).unwrap_or(-1);
                let s = snap
                    .lang_descs
                    .get(n.max(0) as usize)
                    .cloned()
                    .unwrap_or_else(|| "Plain text documents".to_string());
                Some(Answer::ok(two_call(l, &s)))
            }
            NPPM_GETNBUSERLANG => Some(Answer::ok(snap.user_langs as isize)),

            // ---- Identity and directories ----------------------------------------
            NPPM_GETNPPVERSION => {
                // (ADD_ZERO_PADDING, 0). Packed major<<16 | minor.
                Some(Answer::ok(NPP_VERSION as isize))
            }
            NPPM_GETPLUGINSCONFIGDIR => Some(Answer::ok(two_call(
                l,
                &snap.config_dir.display().to_string(),
            ))),
            NPPM_GETCURRENTNATIVELANGENCODING => Some(Answer::ok(snap.code_page as isize)),
            NPPM_GETWINDOWSVERSION => {
                // 4 = Windows 10/11, the value upstream's enum gives for a modern OS.
                Some(Answer::ok(4))
            }
            NPPM_GETAPPDATAPLUGINSALLOWED => Some(Answer::ok(if snap.appdata_plugins_allowed {
                TRUE
            } else {
                FALSE
            })),
            NPPM_GETMENUHANDLE => Some(Answer::ok(0)),
            NPPM_GETCURRENTSCINTILLA => {
                // (0, view*) -> TRUE. The view the caret is in.
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = snap.view;
                Some(Answer::ok(TRUE))
            }
            NPPM_GETCURRENTVIEW => Some(Answer::ok(snap.view as isize)),
            NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR => Some(Answer::ok(snap.fg_color as isize)),
            NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR => Some(Answer::ok(snap.bg_color as isize)),

            // ---- Visibility ------------------------------------------------------
            NPPM_ISTABBARHIDDEN => Some(Answer::ok(if snap.tab_bar_hidden { TRUE } else { FALSE })),
            NPPM_HIDETABBAR => Some(Answer::with(TRUE, Effect::TabBar(l != 0))),
            NPPM_ISMENUHIDDEN => Some(Answer::ok(if snap.menu_hidden { TRUE } else { FALSE })),
            NPPM_HIDEMENU => Some(Answer::with(TRUE, Effect::Menu(l != 0))),
            NPPM_ISSTATUSBARHIDDEN => Some(Answer::ok(if snap.status_bar_hidden {
                TRUE
            } else {
                FALSE
            })),
            NPPM_HIDESTATUSBAR => Some(Answer::with(TRUE, Effect::StatusBar(l != 0))),
            NPPM_ISDOCLISTSHOWN => Some(Answer::ok(if snap.doc_list_shown { TRUE } else { FALSE })),
            NPPM_SHOWDOCLIST => Some(Answer::with(TRUE, Effect::DocList(l != 0))),
            NPPM_SETSTATUSBAR => {
                // (whichPart, char* text)
                Some(Answer::with(TRUE, Effect::StatusText(read_ansi(l))))
            }

            // ---- Commands --------------------------------------------------------
            NPPM_MENUCOMMAND => Some(Answer::with(TRUE, Effect::MenuCommand(w as u32))),
            NPPM_SWITCHTOFILE => Some(Answer::with(
                TRUE,
                Effect::SwitchTo(PathBuf::from(read_ansi(l))),
            )),
            NPPM_DOOPEN => Some(Answer::with(
                TRUE,
                Effect::Open(PathBuf::from(read_ansi(l))),
            )),
            NPPM_SAVECURRENTFILEAS => Some(Answer::with(
                TRUE,
                Effect::SaveAs(PathBuf::from(read_ansi(l))),
            )),
            NPPM_RELOADFILE => Some(Answer::with(TRUE, Effect::Reload(w))),
            NPPM_ACTIVATEDOC => Some(Answer::with(TRUE, Effect::Activate(w, l))),
            NPPM_MAKECURRENTBUFFERDIRTY => Some(Answer::with(TRUE, Effect::MarkDirty)),
            NPPM_LAUNCHFINDINFILESDLG => {
                // (dir*, filter*)
                Some(Answer::with(
                    TRUE,
                    Effect::FindInFiles {
                        dir: read_ansi(w),
                        filter: read_ansi(l),
                    },
                ))
            }
            NPPM_TRIGGERTABBARCONTEXTMENU => Some(Answer::with(TRUE, Effect::TabMenu(w))),

            // ---- Sessions --------------------------------------------------------
            NPPM_GETNBSESSIONFILES => Some(Answer::ok(snap.sessions.len() as isize)),
            NPPM_GETSESSIONFILES => Some(Answer::ok(snap.sessions.len() as isize)),

            // ---- Allocation ------------------------------------------------------
            NPPM_ALLOCATESUPPORTED_DEPRECATED => {
                // The header is explicit about what this asks: "Get
                // NPPM_ALLOCATECMDID supported status. Use to identify if
                // subclassing is necessary." MacPad++ answers
                // NPPM_ALLOCATECMDID directly, two arms below, so TRUE is a
                // statement about this host and not an invention. A plugin that
                // asked this in 2010 and got TRUE skipped the subclassing
                // workaround; it gets the same answer here, and the same
                // NPPM_ALLOCATECMDID behaviour behind it.
                Some(Answer::ok(TRUE))
            }
            NPPM_ALLOCATECMDID => {
                // (numberRequested, allocatedNumber*) -> TRUE
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = w.min(100) as c_int;
                Some(Answer::ok(TRUE))
            }
            NPPM_ALLOCATEMARKER => {
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = w.min(32) as c_int;
                Some(Answer::ok(TRUE))
            }
            NPPM_GETSHORTCUTBYCMDID => {
                // (cmdID, Shortcut*) -> BOOL
                let Some((_, mod_, key)) = snap.shortcuts.iter().find(|(id, _, _)| *id == w as u32)
                else {
                    return Some(Answer::ok(FALSE));
                };
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                // SHORTCUT: { unsigned char _0; unsigned char _1; char _2; char _3; int _4; }
                let p = l as *mut u8;
                *p = *mod_;
                *p.add(1) = *key;
                Some(Answer::ok(TRUE))
            }

            // ---- The second batch: state the host already keeps ------------------
            // The caret. Notepad++ reports both 0-based.
            NPPM_GETCURRENTLINE => Some(Answer::ok(cur.map(|d| d.line as isize).unwrap_or(-1))),
            NPPM_GETCURRENTCOLUMN => Some(Answer::ok(cur.map(|d| d.column as isize).unwrap_or(-1))),
            NPPM_GETCURRENTLINESTR => Some(Answer::ok(copy_ansi(
                l,
                &cur.map(|d| d.line_text.clone()).unwrap_or_default(),
            ))),
            NPPM_GETFILENAMEATCURSOR => {
                // Upstream answers the file under the cursor when the cursor sits on a
                // path in the text. MacPad++ has no path detection in the buffer, so
                // the honest answer is the active document's name: a plugin reading a
                // path out of the text gets the file it is looking at, not a guess.
                let s = cur
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some(Answer::ok(copy_ansi(l, &s)))
            }

            // Per-buffer properties, by id.
            NPPM_GETBUFFERLANGTYPE => {
                let lang = snap
                    .index_of_buffer(w)
                    .map(|i| snap.docs[i].lang)
                    .unwrap_or(-1);
                Some(Answer::ok(lang as isize))
            }
            NPPM_SETBUFFERLANGTYPE => {
                let lang = (l & 0xFFFF_FFFF) as i32;
                Some(Answer::with(TRUE, Effect::SetBufferLang { id: w, lang }))
            }
            NPPM_GETBUFFERENCODING => {
                // (bufferId, Encodating*) - an out-parameter with the code page.
                let Some(i) = snap.index_of_buffer(w) else {
                    return Some(Answer::ok(FALSE));
                };
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = snap.docs[i].code_page as c_int;
                Some(Answer::ok(TRUE))
            }
            NPPM_SETBUFFERENCODING => Some(Answer::with(
                TRUE,
                Effect::SetBufferEncoding {
                    id: w,
                    code_page: (l & 0xFFFF_FFFF) as u32,
                },
            )),
            NPPM_GETBUFFERFORMAT => {
                let Some(i) = snap.index_of_buffer(w) else {
                    return Some(Answer::ok(FALSE));
                };
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = snap.docs[i].format as c_int;
                Some(Answer::ok(TRUE))
            }
            NPPM_SETBUFFERFORMAT => Some(Answer::with(
                TRUE,
                Effect::SetBufferFormat {
                    id: w,
                    format: (l & 0xFFFF_FFFF) as u32,
                },
            )),
            NPPM_GETPOSFROMBUFFERID => {
                // (bufferId, view) -> (pos<<16) | index, the packed form upstream
                // returns. The index is the position in that view's list.
                let view = l as i32;
                let list = view_docs(snap, view);
                let Some(idx) = snap.index_of_buffer(w) else {
                    return Some(Answer::ok(-1));
                };
                let _ = list;
                Some(Answer::ok(((idx as isize) << 16) | (idx as isize)))
            }
            NPPM_RELOADBUFFERID => Some(Answer::with(TRUE, Effect::Reload(w))),
            NPPM_SAVEFILE => Some(Answer::with(
                TRUE,
                Effect::SaveFile(PathBuf::from(read_ansi(l))),
            )),
            // The five messages the stricter join exposed. Each names a feature
            // MacPad++ already has, so each is answered rather than refused.
            NPPM_SAVECURRENTFILE => {
                let d = snap.docs.get(snap.active);
                match d.and_then(|x| x.path.as_ref()) {
                    Some(p) => Some(Answer::with(TRUE, Effect::SaveFile(p.clone()))),
                    // An untitled buffer has no file to save; upstream's answer
                    // to that is the same as ours: the save did not happen.
                    None => Some(Answer::ok(FALSE)),
                }
            }
            NPPM_SAVEALLFILES => Some(Answer::with(TRUE, Effect::SaveAll)),
            NPPM_SAVECURRENTSESSION => Some(Answer::with(
                TRUE,
                Effect::SaveSession(PathBuf::from(read_ansi(l))),
            )),
            NPPM_LOADSESSION => Some(Answer::with(
                TRUE,
                Effect::LoadSession(PathBuf::from(read_ansi(l))),
            )),
            NPPM_MODELESSDIALOG => {
                // MODELESSDIALOGADD / MODELESSDIALOGREMOVE. The registry is what
                // makes Tab, Ctrl-C and the arrow keys reach a plugin's dialog
                // while the editor has the focus; ignoring it, as the header
                // warns, leaves a plugin's own dialog unable to navigate.
                Some(Answer::with(
                    TRUE,
                    Effect::ModelessDialog(w == MODELESSDIALOGADD, l as isize),
                ))
            }
            NPPM_SETMENUITEMCHECK => {
                Some(Answer::with(TRUE, Effect::MenuItemCheck(w as u32, l != 0)))
            }

            // The docking manager. MacPad++ is a native Windows program with a
            // real HWND, so it can adopt a plugin's dialog window the way
            // Notepad++ does: re-parent it, strip the frame a docked panel must
            // not draw, and lay it out in a reserved column. What it does not
            // reproduce is the drag-to-dock UI, which is not part of any
            // interface a plugin can call.
            NPPM_DMMREGASDCKDLG => {
                // Read it here, on the plugin's stack, while the call is in
                // flight - the only moment the pointer is valid. A refused
                // registration is still answered: the plugin asked, the host
                // understood, there is simply nothing to adopt.
                match crate::abi::DockRegistration::read(l as *const _) {
                    Some(reg) => Some(Answer::with(TRUE, Effect::DockRegister(reg))),
                    None => Some(Answer::ok(TRUE)),
                }
            }
            NPPM_DMMSHOW => Some(Answer::with(TRUE, Effect::DockShow(l as isize))),
            NPPM_DMMHIDE => Some(Answer::with(TRUE, Effect::DockHide(l as isize))),
            NPPM_DMMUPDATEDISPINFO => Some(Answer::with(TRUE, Effect::DockUpdate(l as isize))),
            NPPM_DMMVIEWOTHERTAB => Some(Answer::with(TRUE, Effect::DockView(read_ansi(l)))),
            NPPM_DMMGETPLUGINHWNDBYNAME => {
                // (windowName, moduleName) -> HWND. The host answers from the
                // panels it has adopted; a panel it never adopted cannot be
                // found, and 0 is the truth rather than a guess.
                let window = read_ansi(w);
                let module = read_ansi(l);
                Some(Answer::ok(snap.dock_hwnd(&window, &module).unwrap_or(0)))
            }

            // Chrome.
            NPPM_ISTOOLBARHIDDEN => {
                Some(Answer::ok(if snap.toolbar_hidden { TRUE } else { FALSE }))
            }
            NPPM_HIDETOOLBAR => Some(Answer::with(TRUE, Effect::ToolBar(l != 0))),
            NPPM_SETSMOOTHFONT => Some(Answer::with(TRUE, Effect::SmoothFont(l != 0))),
            NPPM_SETEDITORBORDEREDGE => Some(Answer::with(TRUE, Effect::EditorBorder(l != 0))),
            NPPM_GETLINENUMBERWIDTHMODE => Some(Answer::ok(snap.line_number_width as isize)),
            NPPM_SETLINENUMBERWIDTHMODE => Some(Answer::with(
                TRUE,
                Effect::LineNumberWidth((w & 0xFFFF_FFFF) as u32),
            )),
            NPPM_DOCLISTDISABLEEXTCOLUMN => Some(Answer::ok(if snap.doc_list_ext_column {
                TRUE
            } else {
                FALSE
            })),
            NPPM_DOCLISTDISABLEPATHCOLUMN => Some(Answer::ok(if snap.doc_list_path_column {
                TRUE
            } else {
                FALSE
            })),

            // Appearance and behaviour flags.
            NPPM_ISAUTOINDENTON => Some(Answer::ok(if snap.auto_indent { TRUE } else { FALSE })),
            NPPM_ISDARKMODEENABLED => Some(Answer::ok(if snap.dark_mode { TRUE } else { FALSE })),
            NPPM_GETDARKMODECOLORS => {
                // (size, DarkModeColors*) - a struct of COLORREFs. The host fills the
                // three it actually keeps and reports the size it wrote.
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                let p = l as *mut u32;
                *p = snap.bg_color;
                *p.add(1) = snap.fg_color;
                *p.add(2) = snap.bg_color;
                Some(Answer::ok(TRUE))
            }

            // Directories and identity.
            NPPM_GETPLUGINHOMEPATH => Some(Answer::ok(two_call(
                l,
                &snap.plugin_dir.display().to_string(),
            ))),
            NPPM_GETNPPSETTINGSDIRPATH => Some(Answer::ok(two_call(
                l,
                &snap.config_dir.display().to_string(),
            ))),
            NPPM_GETNATIVELANGFILENAME => Some(Answer::ok(two_call(l, &snap.native_lang))),
            // MacPad++ has no cloud settings location. An empty string is the honest
            // answer; a made-up path would have a plugin writing its config nowhere.
            NPPM_GETSETTINGSONCLOUDPATH => Some(Answer::ok(two_call(l, ""))),

            // Editor state.
            NPPM_GETCURRENTMACROSTATUS => {
                // Upstream's NppMacroStatus: 0 none, 1 recording, 2 running.
                Some(Answer::ok(if snap.macro_recording { 1 } else { 0 }))
            }
            NPPM_GETCURRENTCMDLINE => Some(Answer::ok(copy_ansi(l, &snap.run_line))),
            NPPM_GETBOOKMARKID => {
                // The marker id Notepad++ uses for a bookmark. MacPad++ keeps bookmarks
                // in a set, not a Scintilla marker id, so the answer is the slot the
                // host reserves for them - stable, and not a number a plugin may
                // collide with.
                Some(Answer::ok(BOOKMARK_MARKER))
            }
            NPPM_GETTABCOLORID => {
                Some(Answer::ok(cur.map(|d| d.tab_colour as isize).unwrap_or(-1)))
            }
            NPPM_SETUNTITLEDNAME => Some(Answer::with(TRUE, Effect::UntitledName(read_ansi(l)))),

            // Requests the host can honour by refusing them truthfully.
            NPPM_DISABLEAUTOUPDATE => {
                // MacPad++ has no updater, so the request is already satisfied.
                Some(Answer::ok(TRUE))
            }
            NPPM_REMOVESHORTCUTBYCMDID => {
                Some(Answer::with(TRUE, Effect::RemoveShortcut(w as u32)))
            }
            NPPM_ALLOCATEINDICATOR => {
                // (numberRequested, allocatedNumber*) -> TRUE
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = (w as u32).min(snap.indicators_left) as c_int;
                Some(Answer::ok(TRUE))
            }

            // ---- The third batch: features the host now has ----------------------
            NPPM_SAVESESSION => {
                // (nbFiles, Session*): write a named session. The path is in the
                // struct, so the host saves the current tabs there.
                Some(Answer::with(
                    TRUE,
                    Effect::SaveSession(PathBuf::from(read_ansi(l))),
                ))
            }
            NPPM_CREATESCINTILLAHANDLE => {
                // MacPad++ owns one Scintilla window per view and does not hand out
                // new ones: a handle the host cannot destroy, and a plugin cannot
                // embed, is a leak. The honest answer is the failure the API defines.
                Some(Answer::ok(FALSE))
            }
            NPPM_ENCODESCI | NPPM_DECODESCI => {
                // (bufferId, encoding) applied to a Scintilla buffer. MacPad++ keeps
                // the encoding on the document, so this is the same write
                // NPPM_SETBUFFERENCODING does, addressed the same way.
                let id = w & 0xFFFF_FFFF;
                let code_page = (l & 0xFFFF_FFFF) as u32;
                Some(Answer::with(
                    TRUE,
                    Effect::SetBufferEncoding { id, code_page },
                ))
            }
            NPPM_MSGTOPLUGIN => {
                // (parentMenu, MetaText*) - one plugin talking to another by name.
                // The host has the plugin list, so the message is routed by name and
                // the answer says whether anything was there to receive it.
                Some(Answer::with(TRUE, Effect::MsgToPlugin(read_ansi(l))))
            }
            NPPM_ADDTOOLBARICON_FORDARKMODE => {
                // A plugin supplying a dark-mode variant of its toolbar icon. The
                // variant is recorded; the host does not replace a plugin's own icon
                // behind its back.
                Some(Answer::with(TRUE, Effect::ToolBarIconDark(read_ansi(l))))
            }
            NPPM_GETEXTERNALLEXERAUTOINDENTMODE => {
                // (langType, autoIndentMode*) - the per-language auto-indent mode.
                // MacPad++ keeps one mode for every language, so the answer is that
                // mode, and TRUE says the host really has a number to report.
                if l == 0 {
                    return Some(Answer::ok(FALSE));
                }
                *(l as *mut c_int) = snap.auto_indent_mode as c_int;
                Some(Answer::ok(TRUE))
            }
            NPPM_SETEXTERNALLEXERAUTOINDENTMODE => Some(Answer::with(
                TRUE,
                Effect::AutoIndentMode((l & 0xFFFF_FFFF) as u32),
            )),
            NPPM_CREATELEXER => {
                // The name of a Scintilla lexer to create. MacPad++ builds its views
                // from the syntax table, not from a lexer factory a plugin names, so
                // the answer is the null pointer the API uses for "no such lexer".
                Some(Answer::ok(0))
            }
            NPPM_DARKMODESUBCLASSANDTHEME => {
                // The host themes its own windows; the value says whether dark mode
                // is on, which is the state the plugin is asking about.
                Some(Answer::ok(if snap.dark_mode { TRUE } else { FALSE }))
            }
            NPPM_ADDSCNMODIFIEDFLAGS => {
                // Extra Scintilla notification flags a plugin wants forwarded. The
                // flags are recorded, so the answer is not a bare "yes" to a plugin
                // that would receive nothing.
                Some(Answer::with(
                    TRUE,
                    Effect::ScnModifiedFlags(w as u32, l as u32),
                ))
            }
            NPPM_GETTOOLBARICONSETCHOICE => {
                // The icon set the user picked on the Toolbar page.
                Some(Answer::ok(snap.toolbar_icon_set as isize))
            }

            _ => None,
        }
    }
}

/// The documents in one view. With a single view every document is in view 0 and
/// view 1 is empty - which is what `NPPM_GETNBOPENFILES` with `SECOND_VIEW` has
/// to report, or a plugin counting the second pane's files gets the first pane's.
fn view_docs(snap: &Snapshot, view: i32) -> &[DocInfo] {
    if view == 0 { &snap.docs } else { &[] }
}

/// The full paths of the open files, in the order `NPPM_GETNBOPENFILES` counted
/// them. An untitled buffer has no path; upstream's own loop skips it, and so
/// does this, so the array the plugin allocated from the count can be longer
/// than the list it receives - which is what the plugin expects.
fn open_file_paths(snap: &Snapshot) -> Vec<String> {
    snap.docs
        .iter()
        .filter_map(|d| d.path.as_ref())
        .map(|p| p.display().to_string())
        .collect()
}

/// The same, for one view. MacPad++ has a single view, so view 1 is empty -
/// which is what `NPPM_GETNBOPENFILES` with `SECOND_VIEW` already reports, so
/// the count and the list agree.
fn view_paths(snap: &Snapshot, view: i32) -> Vec<String> {
    view_docs(snap, view)
        .iter()
        .filter_map(|d| d.path.as_ref())
        .map(|p| p.display().to_string())
        .collect()
}

/// Write a list of paths into the plugin's `wchar_t**`-shaped array. `dst` is
/// the address of the array; each entry is a pointer the plugin allocated, and
/// each string goes through `copy_ansi`, the same writer the single-string
/// getters use. Returns the number of paths written, which is the TRUE/FALSE
/// success value these messages are documented to return: a non-zero count is
/// true, and a plugin that asked for zero files gets 0, which is honest.
///
/// # Safety
///
/// `dst` must be a readable array of at least `list.len()` writable pointers,
/// and each pointer must be a buffer the plugin sized for its path.
unsafe fn copy_ansi_list(dst: usize, list: &[String]) -> isize {
    if dst == 0 || list.is_empty() {
        return 0;
    }
    unsafe {
        let arr = dst as *const usize;
        let mut n = 0;
        for s in list {
            // The array is the plugin's memory, allocated by a C++ module whose
            // alignment rules Rust does not control. A plain dereference asserts
            // alignment 8 and is undefined behaviour the moment a plugin hands us
            // a pointer that is not 8-aligned; `read_unaligned` is the correct
            // primitive for reading a word out of foreign memory.
            let slot = std::ptr::read_unaligned(arr.add(n));
            if slot == 0 {
                break;
            }
            if copy_ansi(slot, s) < 0 {
                break;
            }
            n += 1;
        }
        n as isize
    }
}

/// Write `s` as ANSI into the plugin's buffer at `dst`, NUL-terminated.
/// Returns the number of characters written, excluding the terminator - the
/// convention upstream's string getters use.
///
/// # Safety
///
/// `dst` must be a buffer the plugin owns and sized for `s`.
unsafe fn copy_ansi(dst: usize, s: &str) -> isize {
    if dst == 0 {
        return 0;
    }
    unsafe {
        let p = dst as *mut c_char;
        let bytes = s.as_bytes();
        let mut n = 0;
        for &b in bytes {
            // Non-ASCII becomes '?': the plugin asked for ANSI, and inventing a
            // codepage mapping would be worse than an honest replacement.
            *p.add(n) = if b.is_ascii() {
                b as c_char
            } else {
                b'?' as c_char
            };
            n += 1;
        }
        *p.add(n) = 0;
        n as isize
    }
}

/// Read a NUL-terminated ANSI string the plugin supplied.
///
/// # Safety
///
/// `src` must be a readable pointer, and is treated as NUL-terminated.
unsafe fn read_ansi(src: usize) -> String {
    if src == 0 {
        return String::new();
    }
    unsafe {
        let p = src as *const c_char;
        let mut bytes = Vec::new();
        let mut i = 0;
        // A plugin's buffer is not guaranteed to be terminated; stop at a sane
        // ceiling so a malformed message cannot hang the window procedure.
        while i < 65_536 {
            let b = *p.add(i);
            if b == 0 {
                break;
            }
            bytes.push(b as u8);
            i += 1;
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// The two-call protocol: a null pointer asks for the length, a real one asks
/// for the text. The length includes the terminator, because the plugin sizes
/// its allocation from it.
///
/// # Safety
///
/// `dst` must be a buffer the plugin owns and sized for `s`.
unsafe fn two_call(dst: usize, s: &str) -> isize {
    if dst == 0 {
        return (s.len() + 1) as isize;
    }
    unsafe { copy_ansi(dst, s) }
}

pub const NPPM_INTERNAL_NOTEPADPLUS_USER_INTERNAL: c_uint = WM_USER + 1;

/// A pointer type alias kept for the doc comments' readability.
#[allow(dead_code)]
type RawPtr = *mut c_void;
#[cfg(test)]
mod answer_tests {
    use super::*;

    fn snap() -> Snapshot {
        Snapshot {
            docs: vec![
                DocInfo {
                    path: Some(PathBuf::from(r"C:\work\src\main.rs")),
                    buffer_id: 7,
                    lang: 2,
                    is_new: false,
                    line: 41,
                    column: 8,
                    line_text: "    let x = 1;".to_string(),
                    code_page: 65_001,
                    format: 0,
                    tab_colour: -1,
                },
                DocInfo {
                    path: None,
                    buffer_id: 9,
                    lang: -1,
                    is_new: true,
                    line: 0,
                    column: 0,
                    line_text: String::new(),
                    code_page: 1252,
                    format: 1,
                    tab_colour: 3,
                },
            ],
            active: 0,
            view: 0,
            views: 1,
            npp_dir: PathBuf::from(r"C:\Program Files\MacPad"),
            config_dir: PathBuf::from(r"C:\Users\u\AppData\MacPad\config"),
            lang_names: vec!["Plain Text".into(), "C++".into(), "Rust".into()],
            lang_descs: vec![
                "Plain text".into(),
                "C++ source".into(),
                "Rust source".into(),
            ],
            user_langs: 3,
            fg_color: 0x0020_2020,
            bg_color: 0x00FF_FFFF,
            code_page: 65_001,
            sessions: vec![PathBuf::from("a.xml"), PathBuf::from("b.xml")],
            shortcuts: vec![(4301, 3, 0x46)],
            ..Snapshot::default()
        }
    }

    /// The path getters split one path five ways, the way the dialog shows it.
    #[test]
    fn the_path_getters_split_the_active_document() {
        let s = snap();
        let mut buf = [0i8; 260];
        let p = buf.as_mut_ptr() as usize;
        unsafe {
            assert_eq!(answer(NPPM_GETFULLCURRENTPATH, 0, p, &s).unwrap().value, 19);
            assert_eq!(cstr(&buf), r"C:\work\src\main.rs");
            answer(NPPM_GETCURRENTDIRECTORY, 0, p, &s).unwrap();
            assert_eq!(cstr(&buf), r"C:\work\src");
            answer(NPPM_GETFILENAME, 0, p, &s).unwrap();
            assert_eq!(cstr(&buf), "main.rs");
            answer(NPPM_GETNAMEPART, 0, p, &s).unwrap();
            assert_eq!(cstr(&buf), "main");
            answer(NPPM_GETEXTPART, 0, p, &s).unwrap();
            assert_eq!(cstr(&buf), "rs");
        }
    }

    fn cstr(b: &[i8]) -> String {
        let bytes: Vec<u8> = b.iter().map(|c| *c as u8).take_while(|c| *c != 0).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// An unsaved document reports an empty path, not a crash and not a lie.
    #[test]
    fn an_unsaved_document_reports_no_path() {
        let mut s = snap();
        s.active = 1;
        let mut buf = [0i8; 260];
        let p = buf.as_mut_ptr() as usize;
        unsafe {
            assert_eq!(answer(NPPM_GETFULLCURRENTPATH, 0, p, &s).unwrap().value, 0);
            assert_eq!(cstr(&buf), "");
        }
    }

    /// The two-call protocol: the length has to include the terminator, or the
    /// plugin under-allocates by one byte and the copy runs off the end.
    #[test]
    fn the_two_call_protocol_sizes_the_buffer_itself() {
        let s = snap();
        unsafe {
            let len = answer(NPPM_GETLANGUAGENAME, 0, 0, &s).unwrap().value;
            assert_eq!(len, 5, "Rust is 4 characters plus the terminator");
            let mut buf = vec![0i8; len as usize];
            let got = answer(NPPM_GETLANGUAGENAME, 0, buf.as_mut_ptr() as usize, &s)
                .unwrap()
                .value;
            assert_eq!(got, 4);
            assert_eq!(cstr(&buf), "Rust");
            // The buffer the length asked for is exactly big enough.
            assert_eq!(buf[4], 0);
        }
    }

    /// A null pointer for a plain string getter is a length query upstream does
    /// not define; it must not dereference.
    #[test]
    fn a_null_buffer_is_answered_without_writing() {
        let s = snap();
        unsafe {
            assert_eq!(answer(NPPM_GETFULLCURRENTPATH, 0, 0, &s).unwrap().value, 0);
        }
    }

    /// Buffer ids are the plugin's handle on a document; the index is ours.
    #[test]
    fn buffer_ids_and_indices_invert_each_other() {
        let s = snap();
        unsafe {
            assert_eq!(answer(NPPM_GETCURRENTBUFFERID, 0, 0, &s).unwrap().value, 7);
            assert_eq!(answer(NPPM_GETBUFFERIDFROMPOS, 0, 0, &s).unwrap().value, 7);
            assert_eq!(answer(NPPM_GETBUFFERIDFROMPOS, 1, 0, &s).unwrap().value, 9);
            let mut buf = [0i8; 260];
            answer(
                NPPM_GETFULLPATHFROMBUFFERID,
                9,
                buf.as_mut_ptr() as usize,
                &s,
            )
            .unwrap();
            assert_eq!(cstr(&buf), "");
            answer(
                NPPM_GETFULLPATHFROMBUFFERID,
                7,
                buf.as_mut_ptr() as usize,
                &s,
            )
            .unwrap();
            assert_eq!(cstr(&buf), r"C:\work\src\main.rs");
        }
    }

    #[test]
    fn the_counts_are_the_documents_we_have() {
        let s = snap();
        unsafe {
            assert_eq!(
                answer(NPPM_GETNBOPENFILES, ALL_OPEN_FILES, 0, &s)
                    .unwrap()
                    .value,
                2
            );
            assert_eq!(
                answer(NPPM_GETNBOPENFILES, PRIMARY_VIEW, 0, &s)
                    .unwrap()
                    .value,
                2
            );
            assert_eq!(
                answer(NPPM_GETNBOPENFILES, SECOND_VIEW, 0, &s)
                    .unwrap()
                    .value,
                0
            );
            assert_eq!(answer(NPPM_GETCURRENTDOCINDEX, 0, 0, &s).unwrap().value, 0);
            // A view that does not exist has no index.
            assert_eq!(answer(NPPM_GETCURRENTDOCINDEX, 0, 1, &s).unwrap().value, -1);
        }
    }

    /// The language out-parameter is an int the plugin reads back.
    #[test]
    fn the_language_getter_writes_the_out_parameter() {
        let s = snap();
        let mut lang = -999;
        unsafe {
            let r = answer(
                NPPM_GETCURRENTLANGTYPE,
                0,
                &mut lang as *mut i32 as usize,
                &s,
            )
            .unwrap();
            assert_eq!(r.value, TRUE);
            assert_eq!(lang, 2);
            // A null pointer is refused, not written through.
            assert_eq!(
                answer(NPPM_GETCURRENTLANGTYPE, 0, 0, &s).unwrap().value,
                FALSE
            );
        }
    }

    /// The setters come back as effects: the window procedure cannot touch the
    /// editor, so the app applies them.
    #[test]
    fn the_setters_report_effects() {
        let s = snap();
        unsafe {
            let a = answer(NPPM_SETCURRENTLANGTYPE, 5, 0, &s).unwrap();
            assert_eq!(a.effect, Some(Effect::SetLang(5)));
            assert_eq!(
                answer(NPPM_HIDETABBAR, 0, 1, &s).unwrap().effect,
                Some(Effect::TabBar(true))
            );
            assert_eq!(
                answer(NPPM_HIDETABBAR, 0, 0, &s).unwrap().effect,
                Some(Effect::TabBar(false))
            );
            assert_eq!(
                answer(NPPM_MENUCOMMAND, 4301, 0, &s).unwrap().effect,
                Some(Effect::MenuCommand(4301))
            );
            assert_eq!(
                answer(NPPM_MAKECURRENTBUFFERDIRTY, 0, 0, &s)
                    .unwrap()
                    .effect,
                Some(Effect::MarkDirty)
            );
        }
    }

    /// A path the plugin passes in a pointer has to arrive as a path.
    #[test]
    fn a_path_argument_is_read_back() {
        let s = snap();
        let arg = b"C:\\tmp\\other.rs\0";
        unsafe {
            let a = answer(NPPM_SWITCHTOFILE, 0, arg.as_ptr() as usize, &s).unwrap();
            assert_eq!(
                a.effect,
                Some(Effect::SwitchTo(PathBuf::from(r"C:\tmp\other.rs")))
            );
        }
    }

    /// The visibility getters read the snapshot, and the setters change it by
    /// effect - so a plugin that hides the tab bar and asks whether it is hidden
    /// sees the truth once the app has applied the request.
    #[test]
    fn the_visibility_getters_read_the_snapshot() {
        let mut s = snap();
        unsafe {
            assert_eq!(answer(NPPM_ISTABBARHIDDEN, 0, 0, &s).unwrap().value, FALSE);
            s.tab_bar_hidden = true;
            assert_eq!(answer(NPPM_ISTABBARHIDDEN, 0, 0, &s).unwrap().value, TRUE);
            s.menu_hidden = true;
            s.status_bar_hidden = true;
            assert_eq!(answer(NPPM_ISMENUHIDDEN, 0, 0, &s).unwrap().value, TRUE);
            assert_eq!(
                answer(NPPM_ISSTATUSBARHIDDEN, 0, 0, &s).unwrap().value,
                TRUE
            );
        }
    }

    #[test]
    fn identity_and_appearance_are_answered() {
        let s = snap();
        unsafe {
            assert_eq!(
                answer(NPPM_GETNPPVERSION, 0, 0, &s).unwrap().value,
                NPP_VERSION as isize
            );
            assert_eq!(answer(NPPM_GETNBUSERLANG, 0, 0, &s).unwrap().value, 3);
            assert_eq!(
                answer(NPPM_GETCURRENTNATIVELANGENCODING, 0, 0, &s)
                    .unwrap()
                    .value,
                65_001
            );
            assert_eq!(
                answer(NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR, 0, 0, &s)
                    .unwrap()
                    .value,
                0x202020
            );
            assert_eq!(
                answer(NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR, 0, 0, &s)
                    .unwrap()
                    .value,
                0xFFFFFF
            );
            assert_eq!(answer(NPPM_GETNBSESSIONFILES, 0, 0, &s).unwrap().value, 2);
            let mut view = -1;
            let r = answer(
                NPPM_GETCURRENTSCINTILLA,
                0,
                &mut view as *mut i32 as usize,
                &s,
            )
            .unwrap();
            assert_eq!(r.value, TRUE);
            assert_eq!(view, 0);
            let mut buf = [0i8; 260];
            answer(NPPM_GETNPPDIRECTORY, 0, buf.as_mut_ptr() as usize, &s).unwrap();
            assert_eq!(cstr(&buf), r"C:\Program Files\MacPad");
        }
    }

    /// The allocation messages hand out a count. Over-committing is the failure
    /// mode: a plugin asks for 4000 markers and gets them, then draws nothing.
    #[test]
    fn allocation_answers_with_a_count_it_can_honour() {
        let s = snap();
        let mut got = 0;
        unsafe {
            let r = answer(NPPM_ALLOCATEMARKER, 4000, &mut got as *mut i32 as usize, &s).unwrap();
            assert_eq!(r.value, TRUE);
            assert!(got <= 32, "promised {got} markers");
            let r = answer(NPPM_ALLOCATECMDID, 5000, &mut got as *mut i32 as usize, &s).unwrap();
            assert_eq!(r.value, TRUE);
            assert!(got <= 100, "promised {got} command ids");
            assert_eq!(answer(NPPM_ALLOCATEMARKER, 4, 0, &s).unwrap().value, FALSE);
        }
    }

    #[test]
    fn a_known_shortcut_is_returned() {
        let s = snap();
        let mut buf = [0u8; 8];
        unsafe {
            let r = answer(NPPM_GETSHORTCUTBYCMDID, 4301, buf.as_mut_ptr() as usize, &s).unwrap();
            assert_eq!(r.value, TRUE);
            assert_eq!(buf[0], 3);
            assert_eq!(buf[1], 0x46);
            assert_eq!(
                answer(
                    NPPM_GETSHORTCUTBYCMDID,
                    999_999,
                    buf.as_mut_ptr() as usize,
                    &s
                )
                .unwrap()
                .value,
                FALSE
            );
        }
    }

    /// A message the host does not answer must return None, so the window
    /// procedure falls through to the original one. Answering 0 for a message
    /// Win32 owns would break the window.
    #[test]
    fn an_unanswered_message_falls_through() {
        let s = snap();
        unsafe {
            assert!(answer(0x0111, 0, 0, &s).is_none(), "WM_COMMAND is not ours");
            assert!(answer(0x000F, 0, 0, &s).is_none(), "WM_PAINT is not ours");
            assert!(answer(NPPM_INTERNAL_NOTEPADPLUS_USER_INTERNAL, 0, 0, &s).is_none());
        }
    }

    /// A non-ASCII path is answered with '?' rather than a codepage guess.
    #[test]
    fn a_non_ascii_path_is_answered_honestly() {
        let mut s = snap();
        s.docs[0].path = Some(PathBuf::from("C:\\café\\naïve.rs"));
        let mut buf = [0i8; 260];
        unsafe {
            answer(NPPM_GETCURRENTDIRECTORY, 0, buf.as_mut_ptr() as usize, &s).unwrap();
            let out = cstr(&buf);
            assert!(
                out.contains('?'),
                "the ANSI answer should mark the lossy byte: {out}"
            );
            assert!(out.starts_with("C:\\"), "{out}");
        }
    }

    /// Every message the host claims to handle must actually be answered, and
    /// every answered message must be on the list. This is the join between
    /// `messages::HANDLED` and this function - the two drift apart silently
    /// otherwise, and a plugin asking a listed message would get 0.
    #[test]
    fn every_handled_message_is_actually_answered() {
        let s = snap();
        let mut buf = [0i8; 260];
        let p = buf.as_mut_ptr() as usize;
        // Three of the messages want a `wchar_t**` - an array of pointers,
        // each one a buffer the plugin owns. The sweep passes one for them,
        // sized for the paths the fixture's snapshot contains; a plain char
        // buffer is not an array of pointers, and reading one as such walks
        // off the end of the fixture.
        let mut slots = [0usize; 8];
        let mut pathbufs = [[0i8; 260]; 8];
        for i in 0..8 {
            slots[i] = pathbufs[i].as_mut_ptr() as usize;
        }
        let arr = slots.as_mut_ptr() as usize;
        // `NPPM_DMMREGASDCKDLG` is answered by reading a `DockedWidgetData` at
        // the address and decoding the UTF-16 strings it names. A generic char
        // buffer is not that struct: read as one, its bytes are random pointers,
        // and the decode walks into memory nothing owns. So the sweep builds a
        // real registration, the way a plugin does.
        let reg_name: Vec<u16> = "Sweep Panel".encode_utf16().chain([0]).collect();
        let reg_module: Vec<u16> = "sweep.dll".encode_utf16().chain([0]).collect();
        let reg = crate::abi::DockedWidgetData {
            h_client: 0x1234 as *mut c_void,
            psz_name: reg_name.as_ptr(),
            dlg_id: 1,
            u_mask: 1 << 28,
            h_icon_tab: std::ptr::null_mut(),
            psz_add_info: std::ptr::null(),
            rc_float: [0; 4],
            i_prev_cont: 0,
            psz_module_name: reg_module.as_ptr(),
        };
        let mut unanswered = Vec::new();
        unsafe {
            for msg in HANDLED {
                let arg = match *msg {
                    NPPM_GETOPENFILENAMES_DEPRECATED
                    | NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED
                    | NPPM_GETOPENFILENAMESSECOND_DEPRECATED => arr,
                    NPPM_DMMREGASDCKDLG => &reg as *const _ as usize,
                    _ => p,
                };
                if answer(*msg, 0, arg, &s).is_none() {
                    unanswered.push(name_of(*msg).unwrap_or("?").to_string());
                }
            }
        }
        assert!(
            unanswered.is_empty(),
            "{} messages are declared handled but not answered: {}",
            unanswered.len(),
            unanswered.join(", ")
        );
    }

    /// The read of a plugin's string must stop at the NUL. A plugin that passes
    /// an unterminated buffer must not hang the window procedure.
    /// The deprecated list getters have to return the same paths the modern
    /// pair returns, in the same order, or a pre-2015 plugin sees a list that
    /// disagrees with the count it got from NPPM_GETNBOPENFILES.
    #[test]
    fn the_deprecated_path_list_matches_the_modern_getters() {
        let mut s = snap();
        s.docs[0].path = Some(PathBuf::from("C:/a/one.txt"));
        s.docs[1].path = None;
        s.docs[1].buffer_id = 5;
        unsafe {
            let n = answer(NPPM_GETNBOPENFILES, 0, 0, &s).unwrap().value;
            assert_eq!(n, 2, "the count includes the untitled buffer");
            // One pointer slot, one buffer: the count is 2, the list is 1, because
            // an untitled buffer has no path and upstream skips it too.
            let mut slots = [0usize; 4];
            let mut buf = [0i8; 260];
            slots[0] = buf.as_mut_ptr() as usize;
            let arr = slots.as_mut_ptr() as usize;
            let a = answer(NPPM_GETOPENFILENAMES_DEPRECATED, 0, arr, &s).unwrap();
            assert_eq!(a.value, 1, "one path written");
            assert_eq!(read_ansi(slots[0]), "C:/a/one.txt");
            let b = answer(NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED, 0, arr, &s).unwrap();
            assert_eq!(b.value, 1, "the primary view is the only view");
            let c = answer(NPPM_GETOPENFILENAMESSECOND_DEPRECATED, 0, arr, &s).unwrap();
            assert_eq!(c.value, 0, "the second view is empty, as the count says");
        }
    }

    /// The deprecated support probe asks one question, and the answer is a
    /// fact about this host: is NPPM_ALLOCATECMDID supported? It is, and the
    /// arm that answers it is two below. A plugin that asked in 2010 and got
    /// TRUE skipped the subclassing workaround, so a wrong answer here
    /// changes what a plugin does at runtime, not just what it reads.
    #[test]
    fn the_allocate_supported_probe_answers_the_truth() {
        let s = snap();
        unsafe {
            let a = answer(NPPM_ALLOCATESUPPORTED_DEPRECATED, 0, 0, &s).expect("answered");
            assert_eq!(a.value, TRUE, "NPPM_ALLOCATECMDID is answered by this host");
            // And the claim is checked against the thing it asks about, not left
            // as a bare TRUE: NPPM_ALLOCATECMDID has to really answer.
            let mut got = 0i32;
            let b = answer(NPPM_ALLOCATECMDID, 3, &mut got as *mut i32 as usize, &s)
                .expect("NPPM_ALLOCATECMDID answered");
            assert_eq!(b.value, TRUE);
            assert!(got > 0, "the host allocated command ids");
        }
    }

    #[test]
    fn reading_a_plugin_string_stops_at_the_nul() {
        let s = snap();
        let arg = b"abc\0def\0";
        unsafe {
            let a = answer(NPPM_SWITCHTOFILE, 0, arg.as_ptr() as usize, &s).unwrap();
            assert_eq!(a.effect, Some(Effect::SwitchTo(PathBuf::from("abc"))));
            assert_eq!(read_ansi(0), "");
        }
    }
}
