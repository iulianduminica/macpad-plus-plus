// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands that the editor widget asks the application to run.
//!
//! Typing and caret movement are handled inside the widget because they need
//! pixel geometry. Everything that touches files, dialogs, tabs or settings
//! comes back out as one of these.

use std::fmt;

/// Notepad++'s Window ▸ Sort By orders. Ten of them, because the menu has ten.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DocSort {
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
}

impl DocSort {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::NameAsc => "window.sort_name_az",
            Self::NameDesc => "window.sort_name_za",
            Self::PathAsc => "window.sort_path_az",
            Self::PathDesc => "window.sort_path_za",
            Self::TypeAsc => "window.sort_type_az",
            Self::TypeDesc => "window.sort_type_za",
            Self::SizeAsc => "window.sort_size_asc",
            Self::SizeDesc => "window.sort_size_desc",
            Self::ModifiedAsc => "window.sort_date_asc",
            Self::ModifiedDesc => "window.sort_date_desc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Command {
    New,
    Open,
    OpenRecent(usize),
    Save,
    SaveAs,
    SaveAll,
    /// Re-read the file from disk, discarding the buffer's edits.
    Reload,
    Close,
    Exit,

    /// One of the Edit-menu text operations, indexed into the table in
    /// `linecommands`. One variant for 35 commands, so the menu, the shortcut
    /// mapper and the dispatcher all read the same table.
    LineOp(u16),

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
    GotoLine,

    /// Notepad++'s type-ahead search: the needle grows as you type and the
    /// caret moves to the match on every keystroke.
    IncrementalSearch,

    ToggleBookmark,
    // ---- Notepad++'s File > Export / Print ----
    ExportHtml,
    ExportPdf,
    ExportRtf,
    Print,
    /// Notepad++'s clipboard history.
    ShowClipboardHistory,
    /// Notepad++'s Insert Character panel.
    InsertCharacter,
    /// Open the URL the user Ctrl+clicked. The text lives in the view's
    /// `open_url`, because `Command` is `Copy` and cannot own a String.
    OpenUrl,
    /// Notepad++'s five "open a page" items. Each is a menu entry that
    /// opens a URL in the browser; MacPad++ points them at its own project,
    /// not Notepad++'s, because that is the honest target.
    OpenHomepage,
    OpenDocs,
    OpenForum,
    OpenIssues,
    /// Language > User Defined Languages Collection: the shared UDL repository.
    UdlCollection,
    /// Notepad++'s Synchronize Scrolling for the split view.
    ToggleSyncScroll,
    /// Notepad++'s Edit > Complete Word.
    WordComplete,
    /// Notepad++'s path completion: complete the file path under the caret.
    PathComplete,
    /// Notepad++'s function completion from the tags list.
    FunctionComplete,
    /// Notepad++'s call tip.
    CallTip,
    CallTipNext,
    CallTipPrev,
    /// Notepad++'s Style Configurator.
    StyleConfigurator,
    // ---- bracket matching and indent guides ----
    /// Move the caret to the bracket that matches the one at it.
    GotoMatchingBracket,
    ToggleIndentGuides,
    ToggleMatchBrackets,
    // ---- encodings of the selection (Notepad++'s bundled MIME Tools) ----
    Base64Encode,
    Base64Decode,
    HexEncode,
    HexDecode,
    BinaryEncode,
    BinaryDecode,
    // ---- Notepad++'s Paste as HTML / Paste as RTF ----
    PasteAsHtml,
    PasteAsRtf,
    // ---- Run (Notepad++'s Search > Run, F5) ----
    /// Open the Run dialog.
    Run,
    /// Run the dialog's command with no console window.
    RunSilently,
    /// Name the dialog's command and store it.
    SaveRun,
    // ---- multiple carets ----
    /// Add a caret below every caret, at the same column.
    AddCaretBelow,
    /// Add a caret above every caret, at the same column.
    AddCaretAbove,
    /// Notepad++'s "Select All That Matches": a caret on every occurrence.
    SelectAllThatMatches,
    /// Notepad++'s Function List panel.
    ToggleFunctionList,
    /// Notepad++'s Document Map panel.
    ToggleDocMap,
    // ---- code folding ----
    /// Fold or unfold the block that starts at the caret's line.
    ToggleFold,
    /// Close every fold in the document.
    FoldAll,
    /// Open every fold in the document.
    UnfoldAll,
    // ---- macro recorder (Notepad++'s Macro menu) ----
    /// Begin a fresh recording.
    StartRecording,
    /// End the recording; the steps stay available to run.
    StopRecording,
    /// Begin recording on top of the current macro, keeping its steps.
    AppendToMacro,
    /// Run the recorded macro once.
    RunMacro,
    /// Ask how many times to run it.
    RunMultiple,
    /// Name and store the recorded macro.
    SaveMacro,
    /// Choose a stored macro and make it the current one.
    LoadMacro,
    /// Delete a stored macro.
    DeleteMacro,
    /// Notepad++'s column editor (Alt+C): insert text or a number series at a
    /// fixed column on every line of the selection.
    ColumnEditor,
    NextBookmark,
    PrevBookmark,
    /// The rest of Notepad++'s Search > Bookmark submenu.
    ClearBookmarks,
    CutBookmarkedLines,
    CopyBookmarkedLines,
    PasteToBookmarkedLines,
    RemoveBookmarkedLines,
    RemoveUnbookmarkedLines,
    InverseBookmarks,
    /// Notepad++'s Search > Change History.
    GotoNextChange,
    GotoPrevChange,
    ClearChangeHistory,
    /// Notepad++'s five mark styles. The payload is the slot, 0 to 4; the
    /// command is `Copy`, so a plain integer is fine here.
    StyleAll(usize),
    StyleOne(usize),
    ClearStyle(usize),
    JumpUpStyle(usize),
    JumpDownStyle(usize),
    CopyStyledText(usize),
    ClearAllStyles,
    CopyStyledTextAll,
    /// Notepad++'s "Copy All Filenames" / "Copy All File Paths": every open
    /// document, one per line, in tab order.
    CopyAllNames,
    CopyAllPaths,
    /// Notepad++'s Window menu: the document list, the Windows dialog, the
    /// sort orders, and the most-recently-used list.
    DocList,
    WindowDialog,
    SortDocs(DocSort),
    /// Activate a document by index, from the Window menu's recent list.
    SelectDoc(usize),

    /// Search > Mark: mark every line with a match, and the operations over
    /// the marked lines.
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

    MoveLineUp,
    MoveLineDown,
    DuplicateLine,
    DeleteLine,
    Indent,
    Outdent,

    /// Split view: two panes, side by side or stacked.
    SplitVertical,
    SplitHorizontal,
    MoveToOtherView,
    CloseOtherView,
    FocusOtherPane,

    ToggleWrap,
    ToggleLineNumbers,
    ToggleReadOnly,
    /// The other three of Notepad++'s four read-only commands: all documents at
    /// once, and the file's own attribute on disk.
    SetReadOnlyAll,
    ClearReadOnlyAll,
    ToggleSystemReadOnly,
    /// Notepad++'s View > Hide Lines and the Show All that undoes it.
    HideLines,
    ShowAllLines,
    /// Notepad++'s View > Apply Color 1..5 and Remove Color. The payload is the
    /// colour id, 1 to 5.
    TabColour(u8),
    TabColourNone,
    /// Notepad++'s File menu: the Open Containing Folder submenu, the file
    /// operations, Close Multiple, the session commands and Print Now.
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
    /// Notepad++'s Multi-select matrix. The payload is (match case, whole word),
    /// and the four menu variants in each submenu are the four combinations -
    /// one command each, so the menu is the only place the matrix is spelled out.
    MultiSelectAll(bool, bool),
    MultiSelectNext(bool, bool),
    MultiSelectUndo,
    MultiSelectSkip,
    /// Notepad++'s View > Show Wrap Symbol.
    ToggleWrapSymbol,
    /// Notepad++'s View > Show Symbol. Each is a switch over the marks the
    /// editor draws; "Show All Characters" is the one that turns them all on.
    ShowAllCharacters,
    ShowEndOfLine,
    ShowSpaceAndTab,
    ShowNonPrinting,
    ShowControlUnicodeEol,
    /// Notepad++'s Search > Select All In-between {} [] or ().
    SelectInBetween,
    /// Notepad++'s Edit > On Selection > Redact Selection (Shift: a round block).
    RedactSelection,
    /// Notepad++'s Edit > On Selection. Each acts on the selected text as a
    /// value: a URL to search, a path to open, a path whose folder to reveal.
    SearchOnInternet,
    /// Notepad++'s Search > Goto Next / Goto Previous Found: walk the Find in
    /// Files result list from the keyboard, and focus the results window itself.
    /// Notepad++'s Volatile Find Next / Previous: search without writing the term
    /// to the history, so a transient search does not replace the user's query.
    // Notepad++'s remaining Settings, Help, View and Edit items.
    /// Settings > Shortcut Mapper > Validate: report what is wrong with the
    /// shortcuts file, which the loader deliberately does not do at startup.
    DefineLanguage,
    ValidateShortcuts,
    /// Help > Command Line Arguments: the switches the editor accepts.
    CliArguments,
    /// Help > Debug Info: what the build is and where its state lives.
    /// Help > Check for Updates: asks which release is newest and reports what
    /// it found. It does not download, install, or restart anything - see
    /// `update.rs` for why the honest scope is the check.
    CheckForUpdates,
    DebugInfo,
    /// Edit > Begin/End Select: mark one end of a block, then the other.
    BeginEndSelect,
    /// Search > Mark... > Insert Date/Time with a format the user chose.
    InsertDateTimeCustom,
    /// Settings > Open Plugin Dir.
    OpenPluginsDir,
    /// Plugin > Import plugin(s): copy a .dll into the plugin dir and load it.
    ImportPlugin,
    /// Edit > Context Menu: edit the right-click menu's commands.
    EditContextMenu,
    /// View > Synchronize Scrolling > Horizontal.
    ToggleSyncScrollH,
    /// View > Move to New Instance / Load in New Instance.
    MoveToNewInstance,
    LoadInNewInstance,
    VolatileFindNext,
    VolatileFindPrev,
    GotoNextFound,
    GotoPrevFound,
    FocusResultsWindow,
    ChangeSearchEngine,
    OpenSelectedFile,
    OpenSelectedFolder,
    RedactSelectionRound,
    /// Notepad++'s Edit > Begin/End Select in Column Mode.
    BeginEndColumnSelect,
    /// Notepad++'s Paste Special > Copy / Cut / Paste Binary Content.
    CopyBinary,
    CutBinary,
    PasteBinary,
    /// Notepad++'s View > Fold Level 1..8 and Unfold Level 1..8.
    FoldLevel(usize),
    UnfoldLevel(usize),
    /// Notepad++'s View > Fold Current Level.
    FoldCurrentLevel,
    /// Notepad++'s View > Always on Top, View in Browser, and Clone to Other View.
    AlwaysOnTop,
    ViewInBrowser,
    CloneToOtherView,
    NextTab,
    PrevTab,
    FirstTab,
    LastTab,
    /// Activate the tab at this position in the pane, 0-based.
    SelectTab(usize),
    MoveTabBackward,
    MoveTabForward,
    MoveTabToStart,
    MoveTabToEnd,
    /// Notepad++'s View > Toggle Full Screen Mode / Post-It / Distraction Free.
    ToggleFullScreen,
    PostIt,
    DistractionFree,
    /// Notepad++'s Tools > MD5 / SHA-1 / SHA-256 / SHA-512. The payload picks
    /// the algorithm: 0 = MD5, 1 = SHA-1, 2 = SHA-256, 3 = SHA-512.
    HashGenerate(u8),
    HashSelectionClipboard(u8),
    HashFileClipboard(u8),
    /// Notepad++'s View > Summary...
    Summary,
    /// Notepad++'s View > Text Direction RTL / LTR.
    TextDirectionRtl,
    TextDirectionLtr,
    /// Notepad++'s View > Monitoring (tail -f).
    ToggleMonitoring,
    /// Notepad++'s View > Project Panel 1/2/3. The payload is the panel, 0..=2.
    ProjectPanel(u8),
    /// Add a project to a panel.
    ProjectNew(u8),
    /// Add files to the selected project of a panel.
    ProjectAddFiles(u8),
    /// Open every file of the selected project.
    ProjectOpenAll(u8),
    /// Remove the selected project.
    ProjectRemove(u8),
    /// Rename the selected project.
    ProjectRename(u8),
    /// Remove the selected file from the selected project.
    ProjectRemoveFile(u8),
    /// Notepad++'s Search > Find characters in range...
    FindCharsInRange,
    /// Notepad++'s Settings > Import style theme(s)...
    ImportStyleTheme,
    /// Notepad++'s Encoding > code page list. The payload indexes `CODEPAGES`.
    OpenAsCodepage(u16),
    /// Re-read the active document as a code page, without changing the file.
    ReloadAsCodepage(u16),
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,

    ConvertToUtf8,
    ConvertToUtf8Bom,
    ConvertToUtf16Le,
    ConvertToUtf16Be,
    ConvertToAnsi,
    /// Reinterpret the file's bytes as ANSI, without re-encoding. Notepad++'s
    /// "Encoding > ANSI", which is a different operation from "Convert to ANSI".
    EncodeAnsi,
    EncodeUtf8,
    EncodeUtf8Bom,
    EncodeUtf16Le,
    EncodeUtf16Be,
    SetEol(macpad_core::Eol),

    ShowSettings,
    /// Notepad++'s File > Print Preview: the pages, before the paper.
    PrintPreview,
    /// The plugin verdict: what a plugin DLL imports, and what MacPad++ can serve.
    PluginVerdict,
    /// Plugins > Plugins Admin: the installed-plugin list.
    PluginsAdmin,
    /// Notepad++'s Settings > Preferences...: a real dialog, not a path.
    Preferences,
    About,
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::New => "New",
            Self::Open => "Open",
            Self::OpenRecent(_) => "Open Recent",
            Self::Save => "Save",
            Self::SaveAs => "Save As",
            Self::SaveAll => "Save All",
            Self::LineOp(i) => {
                let key = crate::linecommands::COMMANDS
                    .get(*i as usize)
                    .map(|c| c.label)
                    .unwrap_or("unknown");
                crate::i18n::english_text(key).unwrap_or(key)
            }
            Self::Reload => "Reload",
            Self::Close => "Close",
            Self::Exit => "Exit",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select All",
            Self::Find => "Find",
            Self::Replace => "Replace",
            Self::FindNext => "Find Next",
            Self::FindPrev => "Find Previous",
            Self::FindInFiles => "Find in Files",
            Self::IncrementalSearch => "Incremental Search",
            Self::GotoLine => "Go to Line",
            Self::ToggleBookmark => "Toggle Bookmark",
            Self::ExportHtml => "Export to HTML...",
            Self::ExportRtf => "Export to RTF...",
            Self::ExportPdf => "Export to PDF...",
            Self::Print => "Print...",
            Self::ShowClipboardHistory => "Paste from History...",
            Self::InsertCharacter => "Insert Character...",
            Self::OpenUrl => "Open URL",
            Self::OpenHomepage => "MacPad++ Home Page",
            Self::OpenDocs => "Online Documentation",
            Self::OpenForum => "User Forum",
            Self::OpenIssues => "Report a Bug / Issues",
            Self::UdlCollection => "User Defined Languages Collection",
            Self::ToggleSyncScroll => "Synchronize Scrolling",
            Self::WordComplete => "Complete Word",
            Self::PathComplete => "Path Completion",
            Self::FunctionComplete => "Function Completion",
            Self::CallTip => "Call Tip",
            Self::CallTipNext => "Function Parameters Next Hint",
            Self::CallTipPrev => "Function Parameters Previous Hint",
            Self::StyleConfigurator => "Style Configurator...",
            Self::GotoMatchingBracket => "Go to Matching Brace",
            Self::ToggleIndentGuides => "Show Indent Guides",
            Self::ToggleMatchBrackets => "Highlight Matching Bracket",
            Self::Base64Encode => "Encode in Base64",
            Self::Base64Decode => "Decode in Base64",
            Self::HexEncode => "Encode in Hexadecimal",
            Self::HexDecode => "Decode in Hexadecimal",
            Self::BinaryEncode => "Encode in Binary",
            Self::BinaryDecode => "Decode in Binary",
            Self::PasteAsHtml => "Paste as HTML",
            Self::PasteAsRtf => "Paste as RTF",
            Self::Run => "Run...",
            Self::RunSilently => "Run Silently",
            Self::SaveRun => "Save Run...",
            Self::AddCaretBelow => "Add Caret Below",
            Self::AddCaretAbove => "Add Caret Above",
            Self::SelectAllThatMatches => "Select All That Matches",
            Self::ToggleFunctionList => "Function List",
            Self::ToggleDocMap => "Document Map",
            Self::ToggleFold => "Toggle Current Fold",
            Self::FoldAll => "Fold All",
            Self::UnfoldAll => "Unfold All",
            Self::StartRecording => "Start Recording",
            Self::StopRecording => "Stop Recording",
            Self::AppendToMacro => "Begin Recording on Current Macro",
            Self::RunMacro => "Run a Macro",
            Self::RunMultiple => "Run a Multiple...",
            Self::SaveMacro => "Save Current Recorded Macro...",
            Self::LoadMacro => "Load a Macro...",
            Self::DeleteMacro => "Remove a Macro...",
            Self::ColumnEditor => "Column Editor...",
            Self::NextBookmark => "Next Bookmark",
            Self::PrevBookmark => "Previous Bookmark",
            Self::ClearBookmarks => "Clear All Bookmarks",
            Self::CutBookmarkedLines => "Cut Bookmarked Lines",
            Self::CopyBookmarkedLines => "Copy Bookmarked Lines",
            Self::PasteToBookmarkedLines => "Paste to (Replace) Bookmarked Lines",
            Self::RemoveBookmarkedLines => "Remove Bookmarked Lines",
            Self::RemoveUnbookmarkedLines => "Remove Non-Bookmarked Lines",
            Self::InverseBookmarks => "Inverse Bookmarks",
            Self::GotoNextChange => "Go to Next Change",
            Self::GotoPrevChange => "Go to Previous Change",
            Self::ClearChangeHistory => "Clear Change History",
            Self::StyleAll(_) => "Style All Occurrences of Token",
            Self::StyleOne(_) => "Style One Token",
            Self::ClearStyle(_) => "Clear Style",
            Self::JumpUpStyle(_) => "Jump Up",
            Self::JumpDownStyle(_) => "Jump Down",
            Self::CopyStyledText(_) => "Copy Styled Text",
            Self::ClearAllStyles => "Clear all Styles",
            Self::CopyStyledTextAll => "Copy Styled Text, All Styles",
            Self::CopyAllNames => "Copy All Filenames",
            Self::CopyAllPaths => "Copy All File Paths",
            Self::DocList => "Document List",
            Self::WindowDialog => "Windows...",
            Self::SortDocs(_) => "Sort By",
            Self::SelectDoc(_) => "Recent Window",
            Self::MarkDialog => "Mark",
            Self::MarkAll => "Mark All",
            Self::ClearMarks => "Clear All Marks",
            Self::InverseMarks => "Inverse Marks",
            Self::CopyMarkedLines => "Copy Marked Lines",
            Self::CutMarkedLines => "Cut Marked Lines",
            Self::DeleteMarkedLines => "Delete Marked Lines",
            Self::DeleteUnmarkedLines => "Delete Unmarked Lines",
            Self::NextMark => "Go to Next Marker",
            Self::PrevMark => "Go to Previous Marker",
            Self::MoveLineUp => "Move Line Up",
            Self::MoveLineDown => "Move Line Down",
            Self::DuplicateLine => "Duplicate Line",
            Self::DeleteLine => "Delete Line",
            Self::Indent => "Indent",
            Self::Outdent => "Outdent",
            Self::SplitVertical => "Split into Two Views",
            Self::SplitHorizontal => "Split Stacked",
            Self::MoveToOtherView => "Move to Other View",
            Self::CloseOtherView => "Close Other View",
            Self::FocusOtherPane => "Switch Pane",
            Self::ToggleWrap => "Toggle Word Wrap",
            Self::ToggleLineNumbers => "Toggle Line Numbers",
            Self::ToggleReadOnly => "Read-Only on Current Document",
            Self::SetReadOnlyAll => "Read-Only for All Documents",
            Self::ClearReadOnlyAll => "Clear Read-Only for All Documents",
            Self::ToggleSystemReadOnly => "Read-Only Attribute in Windows",
            Self::HideLines => "Hide Lines",
            Self::ShowAllLines => "Show All",
            Self::TabColour(_) => "Apply Color",
            Self::TabColourNone => "Remove Color",
            Self::OpenFolderExplorer => "Open Containing Folder in Explorer",
            Self::OpenFolderCmd => "Open Containing Folder in cmd",
            Self::OpenFolderPowerShell => "Open Containing Folder in PowerShell",
            Self::OpenFolderAsWorkspace => "Open Folder as Workspace...",
            Self::OpenDefaultViewer => "Open in Default Viewer",
            Self::SaveCopyAs => "Save a Copy As...",
            Self::RenameFile => "Rename...",
            Self::MoveToRecycleBin => "Move to Recycle Bin",
            Self::CloseAllDocs => "Close All",
            Self::CloseAllButActive => "Close All but Active Document",
            Self::CloseAllButPinned => "Close All but Pinned Documents",
            Self::CloseAllToLeft => "Close All to the Left",
            Self::CloseAllToRight => "Close All to the Right",
            Self::CloseAllUnchanged => "Close All Unchanged",
            Self::LoadSession => "Load Session...",
            Self::SaveSession => "Save Session...",
            Self::PrintNow => "Print Now",
            Self::TogglePin => "Pin Document",
            Self::MultiSelectAll(_, _) => "Multi-select All",
            Self::MultiSelectNext(_, _) => "Multi-select Next",
            Self::MultiSelectUndo => "Undo the Latest Added Multi-Select",
            Self::MultiSelectSkip => "Skip Current && Go to Next Multi-select",
            Self::ToggleWrapSymbol => "Show Wrap Symbol",
            Self::ShowAllCharacters => "Show All Characters",
            Self::ShowEndOfLine => "Show End of Line",
            Self::ShowSpaceAndTab => "Show Space and Tab",
            Self::ShowNonPrinting => "Show Non-Printing Characters",
            Self::ShowControlUnicodeEol => "Show Control Characters && Unicode EOL",
            Self::SelectInBetween => "Select All In-between {} [] or ()",
            Self::RedactSelection => "Redact Selection",
            Self::SearchOnInternet => "Search on Internet",
            Self::DefineLanguage => "Define your language...",
            Self::ValidateShortcuts => "Validate Shortcuts...",
            Self::CliArguments => "Command Line Arguments...",
            Self::CheckForUpdates => "Check for Updates...",
            Self::DebugInfo => "Debug Info...",
            Self::BeginEndSelect => "Begin/End Select",
            Self::InsertDateTimeCustom => "Insert Date/Time (Customized)...",
            Self::OpenPluginsDir => "Open Plugin Dir",
            Self::ImportPlugin => "Import plugin(s)...",
            Self::EditContextMenu => "Edit Context Menu...",
            Self::ToggleSyncScrollH => "Synchronize Scrolling Horizontally",
            Self::MoveToNewInstance => "Move to New Instance",
            Self::LoadInNewInstance => "Load in New Instance",
            Self::VolatileFindNext => "Volatile Find Next",
            Self::VolatileFindPrev => "Volatile Find Previous",
            Self::GotoNextFound => "Goto Next Found",
            Self::GotoPrevFound => "Goto Previous Found",
            Self::FocusResultsWindow => "Focus Results Window",
            Self::ChangeSearchEngine => "Change Search Engine...",
            Self::OpenSelectedFile => "Open File",
            Self::OpenSelectedFolder => "Open Containing Folder in Explorer",
            Self::RedactSelectionRound => "Redact Selection (round)",
            Self::BeginEndColumnSelect => "Begin/End Select in Column Mode",
            Self::CopyBinary => "Copy Binary Content",
            Self::CutBinary => "Cut Binary Content",
            Self::PasteBinary => "Paste Binary Content",
            Self::FoldLevel(_) => "Fold Level",
            Self::UnfoldLevel(_) => "Unfold Level",
            Self::FoldCurrentLevel => "Fold Current Level",
            Self::AlwaysOnTop => "Always on Top",
            Self::ViewInBrowser => "View in Browser",
            Self::CloneToOtherView => "Clone to Other View",
            Self::NextTab => "Next Tab",
            Self::PrevTab => "Previous Tab",
            Self::FirstTab => "First Tab",
            Self::LastTab => "Last Tab",
            Self::SelectTab(_) => "Select Tab",
            Self::MoveTabBackward => "Move Tab Backward",
            Self::MoveTabForward => "Move Tab Forward",
            Self::MoveTabToStart => "Move to Start",
            Self::MoveTabToEnd => "Move to End",
            Self::ToggleFullScreen => "Toggle Full Screen Mode",
            Self::PostIt => "Post-It",
            Self::DistractionFree => "Distraction Free Mode",
            Self::Summary => "Summary...",
            Self::TextDirectionRtl => "Text Direction RTL",
            Self::TextDirectionLtr => "Text Direction LTR",
            Self::ToggleMonitoring => "Monitoring (tail -f)",
            Self::ProjectPanel(n) => match n {
                0 => "Project Panel 1",
                1 => "Project Panel 2",
                _ => "Project Panel 3",
            },
            Self::ProjectNew(_) => "New Project",
            Self::ProjectAddFiles(_) => "Add Files to Project",
            Self::ProjectOpenAll(_) => "Open Project",
            Self::ProjectRemove(_) => "Remove Project",
            Self::ProjectRename(_) => "Rename Project",
            Self::ProjectRemoveFile(_) => "Remove File from Project",
            Self::FindCharsInRange => "Find characters in range...",
            Self::ImportStyleTheme => "Import style theme(s)...",
            Self::OpenAsCodepage(_) => "Open file as code page",
            Self::ReloadAsCodepage(_) => "Reload as code page",
            Self::HashGenerate(a) => match a {
                0 => "MD5 Generate...",
                1 => "SHA-1 Generate...",
                2 => "SHA-256 Generate...",
                _ => "SHA-512 Generate...",
            },
            Self::HashSelectionClipboard(a) => match a {
                0 => "MD5 Generate from selection into clipboard",
                1 => "SHA-1 Generate from selection into clipboard",
                2 => "SHA-256 Generate from selection into clipboard",
                _ => "SHA-512 Generate from selection into clipboard",
            },
            Self::HashFileClipboard(a) => match a {
                0 => "MD5 Generate from files...",
                1 => "SHA-1 Generate from files...",
                2 => "SHA-256 Generate from files...",
                _ => "SHA-512 Generate from files...",
            },
            Self::IncreaseFontSize => "Increase Font Size",
            Self::DecreaseFontSize => "Decrease Font Size",
            Self::ResetFontSize => "Reset Font Size",
            Self::ConvertToUtf8 => "Convert to UTF-8",
            Self::ConvertToUtf8Bom => "Convert to UTF-8 BOM",
            Self::ConvertToUtf16Le => "Convert to UTF-16 LE",
            Self::ConvertToUtf16Be => "Convert to UTF-16 BE",
            Self::ConvertToAnsi => "Convert to ANSI",
            Self::EncodeAnsi => "ANSI",
            Self::EncodeUtf8 => "UTF-8",
            Self::EncodeUtf8Bom => "UTF-8-BOM",
            Self::EncodeUtf16Le => "UTF-16 LE BOM",
            Self::EncodeUtf16Be => "UTF-16 BE BOM",
            Self::SetEol(_) => "Convert EOL",
            Self::ShowSettings => "Settings",
            Self::Preferences => "Preferences...",
            Self::PluginVerdict => "Plugin Compatibility...",
            Self::PluginsAdmin => "Plugins Admin...",
            Self::PrintPreview => "Print Preview...",
            Self::About => "About",
        };
        f.write_str(name)
    }
}
