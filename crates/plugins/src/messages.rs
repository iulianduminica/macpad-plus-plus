//! The `NPPM_*` message surface, as a plugin sees it.
//!
//! A plugin does not call the editor through a library: it sends window messages
//! to the Notepad++ main window, whose handle it received in the handshake. That
//! set of messages is the ABI, and it is the half the handshake does not cover: a
//! plugin that loads, appears in the menu and runs its command still cannot read
//! the document, open a file, or learn which language is active until the host
//! answers the messages that ask.
//!
//! Every constant below is copied from the vendored `Notepad_plus_msgs.h`, and a
//! test re-reads that header and checks each one. That is not ceremony: the first
//! draft of this file invented 30 message ids from the shape of the names, and 17
//! of them do not exist upstream at all - `NPPM_GETVIEW`, `NPPM_OPENFILE`,
//! `NPPM_GETPLUGINSDIRECTORY` and the rest were plausible strings with plausible
//! numbers. A plugin sending a real message would have been answered by the
//! handler for a made-up one that happened to share its value.
//!
//! Upstream builds the ids from three bases, and the arithmetic is part of the
//! contract:
//!   `NPPMSG` = `WM_USER + 1000`, for the messages in the middle of the range
//!   `RUNCOMMAND_USER` = `WM_USER + 3000`, for the path-and-selection getters,
//!     which are `RUNCOMMAND_USER + <field>` with the field numbered above
//!   `NOTEPADPLUS_USER_INTERNAL`, for Notepad++'s private messages, which are
//!     deliberately not implemented here: a plugin may not rely on them, and the
//!     audit lists them separately for exactly that reason.

use std::ffi::c_uint;

/// `WM_USER`, the base every message id is built from.
pub const WM_USER: c_uint = 0x0400;
/// `NPPMSG` in the header: `WM_USER + 1000`.
pub const NPPMSG: c_uint = WM_USER + 1000;
/// `RUNCOMMAND_USER` in the header: `WM_USER + 3000`.
pub const RUNCOMMAND_USER: c_uint = WM_USER + 3000;

// The field numbers the RUNCOMMAND getters add to their base.
pub const FULL_CURRENT_PATH: c_uint = 1;
pub const CURRENT_DIRECTORY: c_uint = 2;
pub const FILE_NAME: c_uint = 3;
pub const NAME_PART: c_uint = 4;
pub const EXT_PART: c_uint = 5;
pub const CURRENT_WORD: c_uint = 6;
pub const NPP_DIRECTORY: c_uint = 7;
pub const CURRENT_LINE: c_uint = 8;
pub const CURRENT_COLUMN: c_uint = 9;
pub const NPP_FULL_FILE_PATH: c_uint = 10;
pub const GETFILENAMEATCURSOR: c_uint = 11;
pub const CURRENT_LINESTR: c_uint = 12;

// ---- The messages a plugin sends to read and drive the editor ---------------
pub const NPPM_GETCURRENTSCINTILLA: c_uint = NPPMSG + 4;
pub const NPPM_GETCURRENTLANGTYPE: c_uint = NPPMSG + 5;
pub const NPPM_SETCURRENTLANGTYPE: c_uint = NPPMSG + 6;
pub const NPPM_GETNBOPENFILES: c_uint = NPPMSG + 7;
/// `NPPM_GETOPENFILENAMES_DEPRECATED (NPPMSG + 8)` - both views' paths.
pub const NPPM_GETOPENFILENAMES_DEPRECATED: c_uint = NPPMSG + 8;
/// `NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED (NPPMSG + 17)`.
pub const NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED: c_uint = NPPMSG + 17;
/// `NPPM_GETOPENFILENAMESSECOND_DEPRECATED (NPPMSG + 18)`.
pub const NPPM_GETOPENFILENAMESSECOND_DEPRECATED: c_uint = NPPMSG + 18;
pub const NPPM_MODELESSDIALOG: c_uint = NPPMSG + 12;
pub const NPPM_GETNBSESSIONFILES: c_uint = NPPMSG + 13;
pub const NPPM_GETSESSIONFILES: c_uint = NPPMSG + 14;
pub const NPPM_SAVECURRENTSESSION: c_uint = NPPMSG + 16;
pub const NPPM_GETNBUSERLANG: c_uint = NPPMSG + 22;
pub const NPPM_GETCURRENTDOCINDEX: c_uint = NPPMSG + 23;
pub const NPPM_SETSTATUSBAR: c_uint = NPPMSG + 24;
pub const NPPM_GETMENUHANDLE: c_uint = NPPMSG + 25;
pub const NPPM_ACTIVATEDOC: c_uint = NPPMSG + 28;
pub const NPPM_LAUNCHFINDINFILESDLG: c_uint = NPPMSG + 29;
pub const NPPM_DMMSHOW: c_uint = NPPMSG + 30;
pub const NPPM_DMMHIDE: c_uint = NPPMSG + 31;
pub const NPPM_DMMUPDATEDISPINFO: c_uint = NPPMSG + 32;
pub const NPPM_DMMREGASDCKDLG: c_uint = NPPMSG + 33;
/// `NPPM_DMMVIEWOTHERTAB (NPPMSG + 35)` - show the panel with this name.
pub const NPPM_DMMVIEWOTHERTAB: c_uint = NPPMSG + 35;
pub const NPPM_LOADSESSION: c_uint = NPPMSG + 34;
pub const NPPM_RELOADFILE: c_uint = NPPMSG + 36;
pub const NPPM_SWITCHTOFILE: c_uint = NPPMSG + 37;
/// `NPPM_DMMGETPLUGINHWNDBYNAME (NPPMSG + 43)` - the HWND of an adopted panel.
pub const NPPM_DMMGETPLUGINHWNDBYNAME: c_uint = NPPMSG + 43;
pub const NPPM_SAVECURRENTFILE: c_uint = NPPMSG + 38;
pub const NPPM_SAVEALLFILES: c_uint = NPPMSG + 39;
pub const NPPM_SETMENUITEMCHECK: c_uint = NPPMSG + 40;
pub const NPPM_MAKECURRENTBUFFERDIRTY: c_uint = NPPMSG + 44;
pub const NPPM_GETPLUGINSCONFIGDIR: c_uint = NPPMSG + 46;
pub const NPPM_MENUCOMMAND: c_uint = NPPMSG + 48;
pub const NPPM_TRIGGERTABBARCONTEXTMENU: c_uint = NPPMSG + 49;
pub const NPPM_GETNPPVERSION: c_uint = NPPMSG + 50;
pub const NPPM_HIDETABBAR: c_uint = NPPMSG + 51;
pub const NPPM_ISTABBARHIDDEN: c_uint = NPPMSG + 52;
pub const NPPM_GETFULLPATHFROMBUFFERID: c_uint = NPPMSG + 58;
pub const NPPM_GETBUFFERIDFROMPOS: c_uint = NPPMSG + 59;
pub const NPPM_GETCURRENTBUFFERID: c_uint = NPPMSG + 60;
pub const NPPM_GETWINDOWSVERSION: c_uint = NPPMSG + 42;
pub const NPPM_GETSHORTCUTBYCMDID: c_uint = NPPMSG + 76;
pub const NPPM_DOOPEN: c_uint = NPPMSG + 77;
pub const NPPM_SAVECURRENTFILEAS: c_uint = NPPMSG + 78;
pub const NPPM_GETCURRENTNATIVELANGENCODING: c_uint = NPPMSG + 79;
/// `NPPM_ALLOCATESUPPORTED_DEPRECATED (NPPMSG + 80)` - asks whether
/// `NPPM_ALLOCATECMDID` is supported. It is, so the answer is TRUE.
pub const NPPM_ALLOCATESUPPORTED_DEPRECATED: c_uint = NPPMSG + 80;
pub const NPPM_ALLOCATECMDID: c_uint = NPPMSG + 81;
pub const NPPM_ALLOCATEMARKER: c_uint = NPPMSG + 82;
pub const NPPM_GETLANGUAGENAME: c_uint = NPPMSG + 83;
pub const NPPM_GETLANGUAGEDESC: c_uint = NPPMSG + 84;
pub const NPPM_SHOWDOCLIST: c_uint = NPPMSG + 85;
pub const NPPM_ISDOCLISTSHOWN: c_uint = NPPMSG + 86;
pub const NPPM_GETAPPDATAPLUGINSALLOWED: c_uint = NPPMSG + 87;
pub const NPPM_GETCURRENTVIEW: c_uint = NPPMSG + 88;
pub const NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR: c_uint = NPPMSG + 90;
pub const NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR: c_uint = NPPMSG + 91;
pub const NPPM_HIDEMENU: c_uint = NPPMSG + 72;
pub const NPPM_ISMENUHIDDEN: c_uint = NPPMSG + 73;
pub const NPPM_HIDESTATUSBAR: c_uint = NPPMSG + 74;
pub const NPPM_ISSTATUSBARHIDDEN: c_uint = NPPMSG + 75;

// ---- The second batch: getters over state the host already keeps ----
// Copied from the vendored Notepad_plus_msgs.h and checked against it by a
// test, for the reason the first batch taught: writing these from the shape of
// the names produces plausible numbers that route a plugin to the wrong handler.
pub const NPPM_GETPOSFROMBUFFERID: c_uint = NPPMSG + 57;
pub const NPPM_RELOADBUFFERID: c_uint = NPPMSG + 61;
pub const NPPM_GETBUFFERLANGTYPE: c_uint = NPPMSG + 64;
pub const NPPM_SETBUFFERLANGTYPE: c_uint = NPPMSG + 65;
pub const NPPM_GETBUFFERENCODING: c_uint = NPPMSG + 66;
pub const NPPM_SETBUFFERENCODING: c_uint = NPPMSG + 67;
pub const NPPM_GETBUFFERFORMAT: c_uint = NPPMSG + 68;
pub const NPPM_SETBUFFERFORMAT: c_uint = NPPMSG + 69;
pub const NPPM_HIDETOOLBAR: c_uint = NPPMSG + 70;
pub const NPPM_ISTOOLBARHIDDEN: c_uint = NPPMSG + 71;
pub const NPPM_DOCLISTDISABLEEXTCOLUMN: c_uint = NPPMSG + 89;
pub const NPPM_SETSMOOTHFONT: c_uint = NPPMSG + 92;
pub const NPPM_SETEDITORBORDEREDGE: c_uint = NPPMSG + 93;
pub const NPPM_SAVEFILE: c_uint = NPPMSG + 94;
pub const NPPM_DISABLEAUTOUPDATE: c_uint = NPPMSG + 95;
pub const NPPM_REMOVESHORTCUTBYCMDID: c_uint = NPPMSG + 96;
pub const NPPM_GETPLUGINHOMEPATH: c_uint = NPPMSG + 97;
pub const NPPM_GETSETTINGSONCLOUDPATH: c_uint = NPPMSG + 98;
pub const NPPM_SETLINENUMBERWIDTHMODE: c_uint = NPPMSG + 99;
pub const NPPM_GETLINENUMBERWIDTHMODE: c_uint = NPPMSG + 100;
pub const NPPM_DOCLISTDISABLEPATHCOLUMN: c_uint = NPPMSG + 102;
pub const NPPM_ISAUTOINDENTON: c_uint = NPPMSG + 105;
pub const NPPM_GETCURRENTMACROSTATUS: c_uint = NPPMSG + 106;
pub const NPPM_ISDARKMODEENABLED: c_uint = NPPMSG + 107;
pub const NPPM_GETDARKMODECOLORS: c_uint = NPPMSG + 108;
pub const NPPM_GETCURRENTCMDLINE: c_uint = NPPMSG + 109;
pub const NPPM_GETBOOKMARKID: c_uint = NPPMSG + 111;
pub const NPPM_ALLOCATEINDICATOR: c_uint = NPPMSG + 113;
pub const NPPM_GETTABCOLORID: c_uint = NPPMSG + 114;
pub const NPPM_SETUNTITLEDNAME: c_uint = NPPMSG + 115;
pub const NPPM_GETNATIVELANGFILENAME: c_uint = NPPMSG + 116;
pub const NPPM_GETNPPSETTINGSDIRPATH: c_uint = NPPMSG + 119;

// The caret getters, on the same RUNCOMMAND field numbers as the paths.
pub const NPPM_GETCURRENTLINE: c_uint = RUNCOMMAND_USER + CURRENT_LINE;
pub const NPPM_GETCURRENTCOLUMN: c_uint = RUNCOMMAND_USER + CURRENT_COLUMN;
pub const NPPM_GETCURRENTLINESTR: c_uint = RUNCOMMAND_USER + CURRENT_LINESTR;
pub const NPPM_GETFILENAMEATCURSOR: c_uint = RUNCOMMAND_USER + GETFILENAMEATCURSOR;

// ---- The third batch: the messages the host can answer truthfully now ------
// Each of these needs a feature, not a getter. They are declared only because
// the feature is there: a session that can be saved, a Scintilla window with a
// real handle, a lexer factory, a toolbar icon set the user chose, an auto-
// indent mode per language, and a plugin list to route a message into. The rest
// of the 14 stay out of HANDLED, because answering them would be inventing.
pub const NPPM_SAVESESSION: c_uint = NPPMSG + 15;
pub const NPPM_CREATESCINTILLAHANDLE: c_uint = NPPMSG + 20;
pub const NPPM_ENCODESCI: c_uint = NPPMSG + 26;
pub const NPPM_DECODESCI: c_uint = NPPMSG + 27;
pub const NPPM_MSGTOPLUGIN: c_uint = NPPMSG + 47;
pub const NPPM_ADDTOOLBARICON_FORDARKMODE: c_uint = NPPMSG + 101;
pub const NPPM_GETEXTERNALLEXERAUTOINDENTMODE: c_uint = NPPMSG + 103;
pub const NPPM_SETEXTERNALLEXERAUTOINDENTMODE: c_uint = NPPMSG + 104;
pub const NPPM_CREATELEXER: c_uint = NPPMSG + 110;
pub const NPPM_DARKMODESUBCLASSANDTHEME: c_uint = NPPMSG + 112;
pub const NPPM_ADDSCNMODIFIEDFLAGS: c_uint = NPPMSG + 117;
pub const NPPM_GETTOOLBARICONSETCHOICE: c_uint = NPPMSG + 118;

// The path-and-selection getters.
pub const NPPM_GETFULLCURRENTPATH: c_uint = RUNCOMMAND_USER + FULL_CURRENT_PATH;
pub const NPPM_GETCURRENTDIRECTORY: c_uint = RUNCOMMAND_USER + CURRENT_DIRECTORY;
pub const NPPM_GETFILENAME: c_uint = RUNCOMMAND_USER + FILE_NAME;
pub const NPPM_GETNAMEPART: c_uint = RUNCOMMAND_USER + NAME_PART;
pub const NPPM_GETEXTPART: c_uint = RUNCOMMAND_USER + EXT_PART;
pub const NPPM_GETCURRENTWORD: c_uint = RUNCOMMAND_USER + CURRENT_WORD;
pub const NPPM_GETNPPDIRECTORY: c_uint = RUNCOMMAND_USER + NPP_DIRECTORY;
pub const NPPM_GETNPPFULLFILEPATH: c_uint = RUNCOMMAND_USER + NPP_FULL_FILE_PATH;

/// Notepad++'s private message base, named so the answer tests can assert that a
/// private message is never answered from the plugin surface.
pub const NPPM_INTERNAL_NOTEPADPLUS_USER_INTERNAL: c_uint = WM_USER + 1;
/// The version a plugin is told it is talking to, in Notepad++'s packed form:
/// major in the high 16 bits, minor in the low 16. A plugin that checks this
/// refuses to run against a host too old for the messages it needs, so the number
/// has to be one that is true of MacPad++.
pub const NPP_VERSION: u64 = (8 << 16) | 9;

/// The ids the host answers.
pub const HANDLED: &[c_uint] = &[
    NPPM_GETCURRENTSCINTILLA,
    NPPM_GETCURRENTLANGTYPE,
    NPPM_SETCURRENTLANGTYPE,
    NPPM_GETSESSIONFILES,
    NPPM_GETCURRENTDOCINDEX,
    NPPM_GETMENUHANDLE,
    NPPM_SWITCHTOFILE,
    NPPM_MENUCOMMAND,
    NPPM_GETNPPVERSION,
    NPPM_GETFULLPATHFROMBUFFERID,
    NPPM_GETBUFFERIDFROMPOS,
    NPPM_GETCURRENTBUFFERID,
    NPPM_GETFULLCURRENTPATH,
    NPPM_GETCURRENTDIRECTORY,
    NPPM_GETFILENAME,
    NPPM_GETNAMEPART,
    NPPM_GETEXTPART,
    NPPM_GETCURRENTWORD,
    NPPM_GETNPPDIRECTORY,
    NPPM_GETNPPFULLFILEPATH,
    NPPM_GETNBOPENFILES,
    NPPM_DMMREGASDCKDLG,
    NPPM_DMMSHOW,
    NPPM_DMMHIDE,
    NPPM_DMMUPDATEDISPINFO,
    NPPM_DMMVIEWOTHERTAB,
    NPPM_DMMGETPLUGINHWNDBYNAME,
    NPPM_MODELESSDIALOG,
    NPPM_SAVECURRENTSESSION,
    NPPM_LOADSESSION,
    NPPM_SAVECURRENTFILE,
    NPPM_SAVEALLFILES,
    NPPM_SETMENUITEMCHECK,
    NPPM_GETOPENFILENAMES_DEPRECATED,
    NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED,
    NPPM_GETOPENFILENAMESSECOND_DEPRECATED,
    NPPM_GETNBSESSIONFILES,
    NPPM_GETNBUSERLANG,
    NPPM_SETSTATUSBAR,
    NPPM_ACTIVATEDOC,
    NPPM_LAUNCHFINDINFILESDLG,
    NPPM_RELOADFILE,
    NPPM_MAKECURRENTBUFFERDIRTY,
    NPPM_GETCURRENTVIEW,
    NPPM_GETLANGUAGENAME,
    NPPM_GETLANGUAGEDESC,
    NPPM_GETPLUGINSCONFIGDIR,
    NPPM_GETWINDOWSVERSION,
    NPPM_GETCURRENTNATIVELANGENCODING,
    NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR,
    NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR,
    NPPM_GETAPPDATAPLUGINSALLOWED,
    NPPM_GETSHORTCUTBYCMDID,
    NPPM_ALLOCATESUPPORTED_DEPRECATED,
    NPPM_ALLOCATECMDID,
    NPPM_ALLOCATEMARKER,
    NPPM_DOOPEN,
    NPPM_SAVECURRENTFILEAS,
    NPPM_SHOWDOCLIST,
    NPPM_ISDOCLISTSHOWN,
    NPPM_TRIGGERTABBARCONTEXTMENU,
    NPPM_HIDETABBAR,
    NPPM_ISTABBARHIDDEN,
    NPPM_HIDEMENU,
    NPPM_ISMENUHIDDEN,
    NPPM_HIDESTATUSBAR,
    NPPM_ISSTATUSBARHIDDEN,
    NPPM_GETPOSFROMBUFFERID,
    NPPM_RELOADBUFFERID,
    NPPM_GETBUFFERLANGTYPE,
    NPPM_SETBUFFERLANGTYPE,
    NPPM_GETBUFFERENCODING,
    NPPM_SETBUFFERENCODING,
    NPPM_GETBUFFERFORMAT,
    NPPM_SETBUFFERFORMAT,
    NPPM_HIDETOOLBAR,
    NPPM_ISTOOLBARHIDDEN,
    NPPM_DOCLISTDISABLEEXTCOLUMN,
    NPPM_SETSMOOTHFONT,
    NPPM_SETEDITORBORDEREDGE,
    NPPM_SAVEFILE,
    NPPM_DISABLEAUTOUPDATE,
    NPPM_REMOVESHORTCUTBYCMDID,
    NPPM_GETPLUGINHOMEPATH,
    NPPM_GETSETTINGSONCLOUDPATH,
    NPPM_SETLINENUMBERWIDTHMODE,
    NPPM_GETLINENUMBERWIDTHMODE,
    NPPM_DOCLISTDISABLEPATHCOLUMN,
    NPPM_ISAUTOINDENTON,
    NPPM_GETCURRENTMACROSTATUS,
    NPPM_ISDARKMODEENABLED,
    NPPM_GETDARKMODECOLORS,
    NPPM_GETCURRENTCMDLINE,
    NPPM_GETBOOKMARKID,
    NPPM_ALLOCATEINDICATOR,
    NPPM_GETTABCOLORID,
    NPPM_SETUNTITLEDNAME,
    NPPM_GETNATIVELANGFILENAME,
    NPPM_GETNPPSETTINGSDIRPATH,
    NPPM_GETCURRENTLINE,
    NPPM_GETCURRENTCOLUMN,
    NPPM_GETCURRENTLINESTR,
    NPPM_GETFILENAMEATCURSOR,
    NPPM_SAVESESSION,
    NPPM_CREATESCINTILLAHANDLE,
    NPPM_ENCODESCI,
    NPPM_DECODESCI,
    NPPM_MSGTOPLUGIN,
    NPPM_ADDTOOLBARICON_FORDARKMODE,
    NPPM_GETEXTERNALLEXERAUTOINDENTMODE,
    NPPM_SETEXTERNALLEXERAUTOINDENTMODE,
    NPPM_CREATELEXER,
    NPPM_DARKMODESUBCLASSANDTHEME,
    NPPM_ADDSCNMODIFIEDFLAGS,
    NPPM_GETTOOLBARICONSETCHOICE,
];

/// True when `msg` is one of the ids the host answers.
pub fn is_handled(msg: c_uint) -> bool {
    HANDLED.contains(&msg)
}

/// The name of a message id, for the audit and for a status line.
pub fn name_of(msg: c_uint) -> Option<&'static str> {
    match msg {
        NPPM_GETCURRENTSCINTILLA => Some("NPPM_GETCURRENTSCINTILLA"),
        NPPM_GETCURRENTLANGTYPE => Some("NPPM_GETCURRENTLANGTYPE"),
        NPPM_SETCURRENTLANGTYPE => Some("NPPM_SETCURRENTLANGTYPE"),
        NPPM_GETSESSIONFILES => Some("NPPM_GETSESSIONFILES"),
        NPPM_GETCURRENTDOCINDEX => Some("NPPM_GETCURRENTDOCINDEX"),
        NPPM_GETMENUHANDLE => Some("NPPM_GETMENUHANDLE"),
        NPPM_SWITCHTOFILE => Some("NPPM_SWITCHTOFILE"),
        NPPM_MENUCOMMAND => Some("NPPM_MENUCOMMAND"),
        NPPM_GETNPPVERSION => Some("NPPM_GETNPPVERSION"),
        NPPM_GETFULLPATHFROMBUFFERID => Some("NPPM_GETFULLPATHFROMBUFFERID"),
        NPPM_GETBUFFERIDFROMPOS => Some("NPPM_GETBUFFERIDFROMPOS"),
        NPPM_GETCURRENTBUFFERID => Some("NPPM_GETCURRENTBUFFERID"),
        NPPM_GETFULLCURRENTPATH => Some("NPPM_GETFULLCURRENTPATH"),
        NPPM_GETCURRENTDIRECTORY => Some("NPPM_GETCURRENTDIRECTORY"),
        NPPM_GETFILENAME => Some("NPPM_GETFILENAME"),
        NPPM_GETNAMEPART => Some("NPPM_GETNAMEPART"),
        NPPM_GETEXTPART => Some("NPPM_GETEXTPART"),
        NPPM_GETCURRENTWORD => Some("NPPM_GETCURRENTWORD"),
        NPPM_GETNPPDIRECTORY => Some("NPPM_GETNPPDIRECTORY"),
        NPPM_GETNPPFULLFILEPATH => Some("NPPM_GETNPPFULLFILEPATH"),
        NPPM_GETNBOPENFILES => Some("NPPM_GETNBOPENFILES"),
        NPPM_DMMREGASDCKDLG => Some("NPPM_DMMREGASDCKDLG"),
        NPPM_DMMSHOW => Some("NPPM_DMMSHOW"),
        NPPM_DMMHIDE => Some("NPPM_DMMHIDE"),
        NPPM_DMMUPDATEDISPINFO => Some("NPPM_DMMUPDATEDISPINFO"),
        NPPM_DMMVIEWOTHERTAB => Some("NPPM_DMMVIEWOTHERTAB"),
        NPPM_DMMGETPLUGINHWNDBYNAME => Some("NPPM_DMMGETPLUGINHWNDBYNAME"),
        NPPM_MODELESSDIALOG => Some("NPPM_MODELESSDIALOG"),
        NPPM_SAVECURRENTSESSION => Some("NPPM_SAVECURRENTSESSION"),
        NPPM_LOADSESSION => Some("NPPM_LOADSESSION"),
        NPPM_SAVECURRENTFILE => Some("NPPM_SAVECURRENTFILE"),
        NPPM_SAVEALLFILES => Some("NPPM_SAVEALLFILES"),
        NPPM_SETMENUITEMCHECK => Some("NPPM_SETMENUITEMCHECK"),
        NPPM_GETOPENFILENAMES_DEPRECATED => Some("NPPM_GETOPENFILENAMES_DEPRECATED"),
        NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED => Some("NPPM_GETOPENFILENAMESPRIMARY_DEPRECATED"),
        NPPM_GETOPENFILENAMESSECOND_DEPRECATED => Some("NPPM_GETOPENFILENAMESSECOND_DEPRECATED"),
        NPPM_GETNBSESSIONFILES => Some("NPPM_GETNBSESSIONFILES"),
        NPPM_GETNBUSERLANG => Some("NPPM_GETNBUSERLANG"),
        NPPM_SETSTATUSBAR => Some("NPPM_SETSTATUSBAR"),
        NPPM_ACTIVATEDOC => Some("NPPM_ACTIVATEDOC"),
        NPPM_LAUNCHFINDINFILESDLG => Some("NPPM_LAUNCHFINDINFILESDLG"),
        NPPM_RELOADFILE => Some("NPPM_RELOADFILE"),
        NPPM_MAKECURRENTBUFFERDIRTY => Some("NPPM_MAKECURRENTBUFFERDIRTY"),
        NPPM_GETCURRENTVIEW => Some("NPPM_GETCURRENTVIEW"),
        NPPM_GETLANGUAGENAME => Some("NPPM_GETLANGUAGENAME"),
        NPPM_GETLANGUAGEDESC => Some("NPPM_GETLANGUAGEDESC"),
        NPPM_GETPLUGINSCONFIGDIR => Some("NPPM_GETPLUGINSCONFIGDIR"),
        NPPM_GETWINDOWSVERSION => Some("NPPM_GETWINDOWSVERSION"),
        NPPM_GETCURRENTNATIVELANGENCODING => Some("NPPM_GETCURRENTNATIVELANGENCODING"),
        NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR => Some("NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR"),
        NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR => Some("NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR"),
        NPPM_GETAPPDATAPLUGINSALLOWED => Some("NPPM_GETAPPDATAPLUGINSALLOWED"),
        NPPM_GETSHORTCUTBYCMDID => Some("NPPM_GETSHORTCUTBYCMDID"),
        NPPM_ALLOCATESUPPORTED_DEPRECATED => Some("NPPM_ALLOCATESUPPORTED_DEPRECATED"),
        NPPM_ALLOCATECMDID => Some("NPPM_ALLOCATECMDID"),
        NPPM_ALLOCATEMARKER => Some("NPPM_ALLOCATEMARKER"),
        NPPM_DOOPEN => Some("NPPM_DOOPEN"),
        NPPM_SAVECURRENTFILEAS => Some("NPPM_SAVECURRENTFILEAS"),
        NPPM_SHOWDOCLIST => Some("NPPM_SHOWDOCLIST"),
        NPPM_ISDOCLISTSHOWN => Some("NPPM_ISDOCLISTSHOWN"),
        NPPM_TRIGGERTABBARCONTEXTMENU => Some("NPPM_TRIGGERTABBARCONTEXTMENU"),
        NPPM_HIDETABBAR => Some("NPPM_HIDETABBAR"),
        NPPM_ISTABBARHIDDEN => Some("NPPM_ISTABBARHIDDEN"),
        NPPM_HIDEMENU => Some("NPPM_HIDEMENU"),
        NPPM_ISMENUHIDDEN => Some("NPPM_ISMENUHIDDEN"),
        NPPM_HIDESTATUSBAR => Some("NPPM_HIDESTATUSBAR"),
        NPPM_ISSTATUSBARHIDDEN => Some("NPPM_ISSTATUSBARHIDDEN"),
        NPPM_GETPOSFROMBUFFERID => Some("NPPM_GETPOSFROMBUFFERID"),
        NPPM_RELOADBUFFERID => Some("NPPM_RELOADBUFFERID"),
        NPPM_GETBUFFERLANGTYPE => Some("NPPM_GETBUFFERLANGTYPE"),
        NPPM_SETBUFFERLANGTYPE => Some("NPPM_SETBUFFERLANGTYPE"),
        NPPM_GETBUFFERENCODING => Some("NPPM_GETBUFFERENCODING"),
        NPPM_SETBUFFERENCODING => Some("NPPM_SETBUFFERENCODING"),
        NPPM_GETBUFFERFORMAT => Some("NPPM_GETBUFFERFORMAT"),
        NPPM_SETBUFFERFORMAT => Some("NPPM_SETBUFFERFORMAT"),
        NPPM_HIDETOOLBAR => Some("NPPM_HIDETOOLBAR"),
        NPPM_ISTOOLBARHIDDEN => Some("NPPM_ISTOOLBARHIDDEN"),
        NPPM_DOCLISTDISABLEEXTCOLUMN => Some("NPPM_DOCLISTDISABLEEXTCOLUMN"),
        NPPM_SETSMOOTHFONT => Some("NPPM_SETSMOOTHFONT"),
        NPPM_SETEDITORBORDEREDGE => Some("NPPM_SETEDITORBORDEREDGE"),
        NPPM_SAVEFILE => Some("NPPM_SAVEFILE"),
        NPPM_DISABLEAUTOUPDATE => Some("NPPM_DISABLEAUTOUPDATE"),
        NPPM_REMOVESHORTCUTBYCMDID => Some("NPPM_REMOVESHORTCUTBYCMDID"),
        NPPM_GETPLUGINHOMEPATH => Some("NPPM_GETPLUGINHOMEPATH"),
        NPPM_GETSETTINGSONCLOUDPATH => Some("NPPM_GETSETTINGSONCLOUDPATH"),
        NPPM_SETLINENUMBERWIDTHMODE => Some("NPPM_SETLINENUMBERWIDTHMODE"),
        NPPM_GETLINENUMBERWIDTHMODE => Some("NPPM_GETLINENUMBERWIDTHMODE"),
        NPPM_DOCLISTDISABLEPATHCOLUMN => Some("NPPM_DOCLISTDISABLEPATHCOLUMN"),
        NPPM_ISAUTOINDENTON => Some("NPPM_ISAUTOINDENTON"),
        NPPM_GETCURRENTMACROSTATUS => Some("NPPM_GETCURRENTMACROSTATUS"),
        NPPM_ISDARKMODEENABLED => Some("NPPM_ISDARKMODEENABLED"),
        NPPM_GETDARKMODECOLORS => Some("NPPM_GETDARKMODECOLORS"),
        NPPM_GETCURRENTCMDLINE => Some("NPPM_GETCURRENTCMDLINE"),
        NPPM_GETBOOKMARKID => Some("NPPM_GETBOOKMARKID"),
        NPPM_ALLOCATEINDICATOR => Some("NPPM_ALLOCATEINDICATOR"),
        NPPM_GETTABCOLORID => Some("NPPM_GETTABCOLORID"),
        NPPM_SETUNTITLEDNAME => Some("NPPM_SETUNTITLEDNAME"),
        NPPM_GETNATIVELANGFILENAME => Some("NPPM_GETNATIVELANGFILENAME"),
        NPPM_GETNPPSETTINGSDIRPATH => Some("NPPM_GETNPPSETTINGSDIRPATH"),
        NPPM_GETCURRENTLINE => Some("NPPM_GETCURRENTLINE"),
        NPPM_GETCURRENTCOLUMN => Some("NPPM_GETCURRENTCOLUMN"),
        NPPM_GETCURRENTLINESTR => Some("NPPM_GETCURRENTLINESTR"),
        NPPM_GETFILENAMEATCURSOR => Some("NPPM_GETFILENAMEATCURSOR"),
        NPPM_SAVESESSION => Some("NPPM_SAVESESSION"),
        NPPM_CREATESCINTILLAHANDLE => Some("NPPM_CREATESCINTILLAHANDLE"),
        NPPM_ENCODESCI => Some("NPPM_ENCODESCI"),
        NPPM_DECODESCI => Some("NPPM_DECODESCI"),
        NPPM_MSGTOPLUGIN => Some("NPPM_MSGTOPLUGIN"),
        NPPM_ADDTOOLBARICON_FORDARKMODE => Some("NPPM_ADDTOOLBARICON_FORDARKMODE"),
        NPPM_GETEXTERNALLEXERAUTOINDENTMODE => Some("NPPM_GETEXTERNALLEXERAUTOINDENTMODE"),
        NPPM_SETEXTERNALLEXERAUTOINDENTMODE => Some("NPPM_SETEXTERNALLEXERAUTOINDENTMODE"),
        NPPM_CREATELEXER => Some("NPPM_CREATELEXER"),
        NPPM_DARKMODESUBCLASSANDTHEME => Some("NPPM_DARKMODESUBCLASSANDTHEME"),
        NPPM_ADDSCNMODIFIEDFLAGS => Some("NPPM_ADDSCNMODIFIEDFLAGS"),
        NPPM_GETTOOLBARICONSETCHOICE => Some("NPPM_GETTOOLBARICONSETCHOICE"),
        _ => None,
    }
}

#[cfg(test)]
mod message_tests {
    use super::*;

    /// Every constant is checked against the vendored header, re-read and
    /// re-evaluated here. A value that drifted by one would send a plugin to the
    /// handler for a different message, and the plugin would get an answer that
    /// looks plausible - the worst kind of failure to debug.
    #[test]
    fn every_constant_matches_the_vendored_header() {
        let hdr = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../parity/upstream/Notepad_plus_msgs.h"
        );
        let text = std::fs::read_to_string(hdr).expect("the vendored Notepad_plus_msgs.h");

        // Evaluate the header's own arithmetic: NPPMSG, RUNCOMMAND_USER, the
        // field numbers, and each NPPM_ define.
        let mut defs: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("#define ") {
                // The header aligns names and values with tabs, so split on
                // whitespace rather than on a single space.
                let mut it = rest.split_whitespace();
                let n = it.next();
                // The value is `(NPPMSG + 4)`, which split_whitespace breaks into
                // three tokens; rejoin it.
                let v = it.collect::<Vec<_>>().join(" ");
                if let Some(n) = n {
                    if !v.is_empty() {
                        defs.push((n.to_string(), v));
                    }
                }
            }
        }
        let base_nppmsg = WM_USER + 1000;
        let base_run = WM_USER + 3000;
        let eval = |v: &str| -> Option<u32> {
            // Two defines carry a trailing comment - `(NPPMSG + 95) // 2119 in
            // decimal` - so the value is cut at the comment before the
            // arithmetic is read.
            let v = match v.find("//") {
                Some(at) => &v[..at],
                None => v,
            };
            let v = v.trim().trim_matches(|c| c == '(' || c == ')');
            if let Some(n) = v.strip_prefix("NPPMSG + ") {
                let off: u32 = n.trim().parse().ok()?;
                return Some(base_nppmsg + off);
            }
            if let Some(n) = v.strip_prefix("RUNCOMMAND_USER + ") {
                let field = n.trim();
                let off: u32 = defs
                    .iter()
                    .find(|(k, _)| *k == field)?
                    .1
                    .trim()
                    .parse()
                    .ok()?;
                return Some(base_run + off);
            }
            None
        };

        let mut checked = 0;
        for msg in HANDLED {
            let nm = name_of(*msg).unwrap_or("<unnamed>");
            let line = defs.iter().find(|(k, _)| k == nm);
            assert!(line.is_some(), "{nm} is not defined in the vendored header");
            let want = eval(&line.unwrap().1)
                .unwrap_or_else(|| panic!("{nm}: the test cannot evaluate `{}`", line.unwrap().1));
            assert_eq!(
                want, *msg,
                "{nm}: the host says {msg:#06x}, the header says {want:#06x}"
            );
            checked += 1;
        }
        assert_eq!(checked, HANDLED.len(), "every handled message was checked");
    }

    #[test]
    fn every_handled_message_has_a_name() {
        for msg in HANDLED {
            assert!(is_handled(*msg), "{msg:#06x} should be handled");
            assert!(name_of(*msg).is_some(), "{msg:#06x} has no name");
        }
        assert!(
            !is_handled(WM_USER),
            "WM_USER itself is not a plugin message"
        );
        assert!(!is_handled(0x1234));
        assert!(name_of(0x1234).is_none());
    }

    #[test]
    fn the_handled_ids_are_distinct() {
        let mut sorted = HANDLED.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            n,
            "two messages share an id, so one handler answers for both"
        );
    }

    /// The bases are part of the contract; a plugin computes ids from them too.
    #[test]
    fn the_bases_are_the_upstream_ones() {
        assert_eq!(NPPMSG, WM_USER + 1000);
        assert_eq!(RUNCOMMAND_USER, WM_USER + 3000);
        assert_eq!(FULL_CURRENT_PATH, 1);
        assert_eq!(NPP_DIRECTORY, 7);
        assert_eq!(CURRENT_LINESTR, 12);
    }

    /// The version a plugin reads has to be one that is true of this host.
    #[test]
    fn the_reported_version_is_packed_the_way_upstream_packs_it() {
        assert_eq!(NPP_VERSION >> 16, 8);
        assert_eq!(NPP_VERSION & 0xFFFF, 9);
    }
}
