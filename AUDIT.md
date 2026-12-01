# Parity audit

Two machine-checked audits, each against a vendored copy of Notepad++'s own
resources. Neither is a judgement: every row names a function, an i18n key, or a
reason, and a verifier rejects the file if a row is wrong.

## 1. Menu commands: `tools/parity_map.tsv`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc`, 634 `MENUITEM` lines |
| Extracted by | `tools/dump_upstream.ps1` → 587 items, 486 distinct ids |
| Checked by | `tools/verify_parity.ps1` |
| Result | **486 ids: 376 impl · 106 impl_ui · 4 na · 0 gap** |

The verifier rejects a row that names a command the app does not have, a row that
classifies an id twice, and a row left unclassified. Its reverse check flags ids
whose words match MacPad++'s own inventory: that is how six "gaps" that were
already implemented, and a false gap for the Shortcut Mapper, were found.

The 3 remaining gaps are measured, not assumed: Resource file, Swift and
TypeScript have no Lexilla lexer (`SciLexer.h` defines no `SCLEX_RC`, and the
lexer list has no Swift or TypeScript) and syntect's default set has none of the three. That set is 75 grammars
printed by a probe program, not recalled from memory.

## 2. Dialogs: `tools/dialog_map.tsv`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc` + 22 `.rc` files under `parity/upstream/` |
| Extracted by | `tools/dump_dialogs.ps1` → 57 dialogs, 922 controls, 620 interactive |
| Checked by | `tools/verify_dialogs.ps1` |
| Result | **57 dialogs: 53 impl · 1 partial · 0 gap · 3 na** |

The first count of this surface was "8 dialogs, 32 controls", taken from the
vendored `.rc` alone. Notepad++ keeps Preferences, Style Configurator, Find,
Shortcut Mapper, Column Editor and the panels in per-control `.rc` files that were
never vendored. The real surface is ten times larger. `dump_dialogs.ps1` now
refuses to run on a thin fixture.

Each vendored file's size was checked against the size the GitHub API reports for
that blob, so a truncated download is a failed audit, not a quiet one.

The one `partial` is Plugins Admin. Its 13 controls are built: plugin list,
search, Next, read-only log, list-version and repository lines, and all five
action buttons, and the buttons write into the log the reason they cannot act,
because MacPad++ has no plugin repository. The control that makes Plugins Admin
what it is, browsing a remote catalogue, is the one thing not here. A dialog can
be built; a server cannot.

## 2b. Editing core: `tools/editing_inventory.tsv`

| | |
|---|---|
| Source | `parity/upstream/preference.rc`, Notepad++'s own Preferences resource |
| Extracted by | `tools/dump_editing.ps1` → 231 controls from 23 pages |
| Checked by | `tools/verify_editing.ps1` |
| Result | **231 controls: 231 impl · 0 partial · 0 gap** |

This surface had no oracle at all when the audit began; the 66.7% it carried was
a judgement, and the measured number was 30.7%.

Each control is joined to the app by three routes: a Settings field sharing words
with the control's id, the control's label reaching an i18n value whose key the
app asks for, and a hand-written alias table for the ids no string join can
reach, `IDC_CHECK_LINENUMBERMARGE` is a typo in upstream (MARGE, not MARGIN),
and `IDC_CHECK_ENABLTAGSMATCHHILITE` has an extra `s`. Every alias is checked
twice: the field must exist, **and something outside `settings.rs` must read it**.

The second check was added after finding five checkboxes bound to fields that
stored a preference no behaviour consulted. Existence proves a value is kept;
only a consumer proves the control does anything. One of the five,
`line_number_margin`, was a second checkbox for a feature the View menu already
owned, writing a field nothing read.

**The verifier mutated its own fixture, and that is recorded here because it is
the most dangerous defect in this audit.** `verify_editing.ps1` wrote the map
back with the status column updated, and its reader dropped rows it could not
parse on the way out as well as the way in. Each run deleted a row: 231 → 222 →
219 → 218, while the score stayed at 100%. A verifier that edits its own input
gets quietly easier every time it is run and cannot be run twice. It now writes
nothing; the fixture is regenerated from the `.rc` by `dump_editing.ps1`. The
other five verifiers were checked for the same defect by running each twice and
comparing, they write output files and read their fixtures, so they are
idempotent.

What 100% does not mean: that each control was watched working on screen. The
evidence is three joins against real files. The Preferences tree and its Editor
page have been photographed (`docs/screenshots/preferences.png`), which shows
the controls exist and are laid out; it does not show all 231 of them behaving.
A control that stores a setting nothing consults would have passed the first
version of the verifier; five did, and they are fixed.

## 3. Toolbar

| | |
|---|---|
| Source | `parity/upstream/toolbarButtonsConf_example.xml` + `menuCmdID.h` |
| Extracted by | `tools/dump_toolbar.ps1` → 45 slots, 32 buttons, 9 separators |
| Table | `app/src/toolbar.rs`, 4 tests |
| Result | **built and verified on screen** |

The ids in the config are numbers; `menuCmdID.h` defines them as nested
expressions (`IDM_FILE_NEW` = `(IDM_FILE + 1)`, `IDM_FILE` = `(IDM + 1000)`,
`IDM` = `40000`), so the tool evaluates them. All 45 buttons joined to a resolved
name, that is what proves the arithmetic, because a base off by 40 000 matches
nothing.

## 4. Tab context menu

| | |
|---|---|
| Source | `parity/upstream/tabContextMenu_example.xml` |
| Table | `app/src/tabmenu.rs`, 4 tests: 40 rows, 4 separators, 5 submenus in order |
| Result | **built, unit-tested, not visually verified** |

## 5. Command line

| | |
|---|---|
| Source | `parity/upstream/winmain.cpp`, every switch string the file compares against |
| Table | `app/src/cli.rs::SWITCHES`, 25 audit tests |
| Result | **26 of 26 recognised, 0 missing** |

The table first read "all 27 recognised", counted from the `FLAG_*` constants.
Measuring against every switch string `winmain.cpp` actually compares against
found two the constant list never named, and neither was recognised:
`-notepadStyleCmdline` and `-pluginMessage=`. Both were parsed as unrecognised
tokens, which means they became **file names**, `macpad -pluginMessage=run`
opened a file called "run". That is the failure mode `-newInstance` had, and it
is why an unrecognised switch is a bug class, not a cosmetic gap. Two tests pin
both; the second asserts the message is not mistaken for a file.

The switches MacPad++ did not accept: `-alwaysOnTop`, `-udl=`,
`-openFoldersAsWorkspace=`, `-monitor`, `-monitoringMode`, `-fullReadOnly`,
`-fullReadOnlySavingForbidden`, `-titleAdd=`, `-loadingTime`, `-quickPrint`,
`-export=functionList`, `-openSession`, `-z`. All are parsed and wired now.

Two of them are dropped deliberately. The easter-egg switches (`-qn=`, `-qt=`,
`-qf=`, `-qSpeed`) drive Notepad++'s own quote display, which MacPad++ has no
equivalent of; they are recognised and ignored, not treated as file names.
`-z` swallows the argument after it, which is its purpose.

`-titleAdd=` is verified live: the window reads
`…tab1.txt — MacPad++ - AUDIT`. It has to be applied in `update_title`, not in the
window builder, because the title is rewritten every frame, the first attempt set
it on the builder and the app overwrote it, which a live run caught.

## 6. Keyboard shortcuts

| | |
|---|---|
| Source | `parity/upstream/Parameters.cpp`, 379 rows of `{ VK_N, IDM_FILE_NEW, ctrl, alt, shift, … }` |
| Extracted by | `tools/dump_shortcuts.ps1` |
| Tests | `app/src/keymap.rs::shortcut_audit_tests`, 4 tests |
| Result | **379 default rows; 364 mapped, 3 not applicable, 0 gaps** |

The 3 `na` rows are inapplicable on the facts, not by convenience:
`IDM_VIEW_IN_IE` opens the file in Internet Explorer, which is not on a modern
Windows install (Chrome, Edge and Firefox are implemented and map to
`ViewInBrowser`); `IDM_UPDATE_NPP` and `IDM_CONFUPDATERPROXY` drive an updater
MacPad++ does not have.

Notepad++'s default table is the set of chords a new install has, so it is what a
user who switches presses without looking. 67 of them were unbound in MacPad++.

The added chords go through `ins_keep`, which binds only a key nothing else
claims. That is not decoration: the first pass used the plain inserter and
**silently moved six chords**, F1 off "next mark" onto About, Ctrl+Q off Exit
onto the block comment, Ctrl+0 off reset-font-size, Ctrl+Shift+K off clear-marks,
Ctrl+Alt+L off toggle-fold, Ctrl+Shift+Q off stop-recording. The existing test
`every_shortcut_the_menus_print_is_a_real_binding` caught all six, because the
menu prints a chord and the table no longer backed it.

Eight chords are left on MacPad++'s binding deliberately, and a test
(`the_two_deliberate_deviations_stay_put`) asserts each so the audit reports them
as chosen, not as missed: Ctrl+Q (Exit, not the block comment), Ctrl+Alt+L,
Ctrl+Alt+F, Ctrl+Shift+K, Ctrl+Shift+Q, Alt+Shift+B, Ctrl+0, and F7.

F7 is the interesting one. Notepad++ registers it **twice**, for "go to next
found" and for "focus on found results"; the second registration loses. MacPad++
already had the first, which is the one users reach for, and the chord upstream
really leaves free in that family is Shift+F4, going to the previous hit, so
that is the one added.

The numbered families (marker jumps, fold levels, tab select) are bound by loops,
so a text scan of `keymap.rs` cannot see them and the extractor reports them as
missing. The tests run the compiled table, which is the only check that answers;
the extractor's limit is recorded in its own comment.

## 7. Plugin message surface

| | |
|---|---|
| Source | `parity/upstream/Notepad_plus_msgs.h`, 118 `#define NPPM_` ids |
| Extracted by | `tools/dump_plugin_messages.ps1` |
| Table | `crates/plugins/src/messages.rs`, 5 tests |
| Result | **118 ids: 115 answered · 3 open** |

The join is against the `HANDLED` list in `messages.rs`, which is the list the
crate's sweep test walks, asserting every entry returns an `Answer`. It used to
be a name search across every Rust file, and that counted a bare
`pub const NPPM_X` declaration as handling `NPPM_X`. Four docking-module
messages were declared, named in `name_of`, and never answered; the audit
reported 112 handled where the host answered 102. Declaring a message is not
closing it, a plugin that sends one gets nothing back, which is the precise
failure this surface exists to catch. Fixing the join exposed six more
declared-only messages, all features MacPad++ already has behind a menu command;
all six are answered now, including `NPPM_MODELESSDIALOG`, which the header says
must not be ignored or a plugin's own dialog cannot use Tab or Ctrl-C.

The 3 that stay open are open on purpose. All three are `_DEPRECATED` and refused
because answering them would mean inventing a shape:
`NPPM_DESTROYSCINTILLAHANDLE_DEPRECATED` invites a plugin to free memory
MacPad++ owns; `NPPM_ADDTOOLBARICON_DEPRECATED` takes an `HBITMAP` and a Windows
toolbar struct; `NPPM_GETENABLETHEMETEXTUREFUNC_DEPRECATED` returns a function
pointer into UxTheme.

A fourth, `NPPM_ALLOCATESUPPORTED_DEPRECATED`, was listed with those three and
does not belong there. The word `DEPRECATED` and the header's "this message is no
more needed" put it in the refuse column; the question it asks was never read:

> Get NPPM_ALLOCATECMDID supported status. Use to identify if subclassing is
> necessary.

That is a yes/no question about this host, and this host answers
`NPPM_ALLOCATECMDID`: the arm is two below in the same match. So `TRUE` is a
fact, not an invention. "Deprecated" describes how often callers use a message,
not whether an answer exists. The test does not accept a bare `TRUE`: it calls
`NPPM_ALLOCATECMDID` for real, passes a pointer, and requires the host to have
allocated command ids. A claim about the host is checked against the host.
Refusing was not the safe option: the probe decides whether a plugin installs
the subclassing workaround, so an unanswered question is a plugin guessing.

**The six docking-manager messages are implemented.** The note on them read
"needs the docking-module manager MacPad++ does not have", which described a
feature not built and concluded from that that the messages could not be
answered. What the messages ask for is narrower: a plugin's dockable panel is a
real Win32 window the plugin creates, and Notepad++'s manager re-parents it,
strips the frame a docked panel must not draw, and lays it out. MacPad++ is a
native Windows program with a real `HWND`, the same one the plugin host already
publishes in `NppData`, so the operation is available. `app/src/docking.rs`
adopts the window, decodes the `DWS_DF_CONT_*` mask, shows and hides on
`DMMSHOW`/`DMMHIDE`, re-lays out on `DMMUPDATEDISPINFO`, raises by name on
`DMMVIEWOTHERTAB`, and answers `DMMGETPLUGINHWNDBYNAME` from the panels this host
really adopted. The panels live in one tabbed column; clicking a tab raises that
panel and hides the rest.

Not reproduced, and said in the panel's caption in the user's language:
drag-to-dock, floating, and splitters against the text. That is the docking
manager's mouse UI, not part of any message a plugin can call.

`DockedWidgetData` is vendored from upstream's `Docking.h` and its layout is
pinned by a test: size, alignment and every field offset. The test caught my
arithmetic: I wrote 80 bytes, reasoning that the trailing `int` needs padding
before the final pointer, and it does not, because the `dlg_id`/`u_mask` pair
already fills a natural slot. The struct is 72.

Two defects the compiler caught while this was being written, both worth
recording because they are the shape that ships silently:

- The new match arms named `NPPM_DMMVIEWOTHERTAB` and
  `NPPM_DMMGETPLUGINHWNDBYNAME`, which were never declared in `messages.rs`.
  Rust read an unknown identifier in a match position as a **binding pattern**,
  so each arm was a catch-all that swallowed every handler written after it:
  74 arms, including the toolbar, status-bar and session handlers. Only
  `unreachable pattern` and the vendored-header test said so.
- `GetWindowLongW` returns `i32` and the `WS_*` constants are `u32`. Doing the
  `& !` mask in `i32` flips the sign bit and clears every style the window has,
  `WS_VISIBLE` among them: a panel that adopts cleanly and never appears. The
  arithmetic is done in `u32` and cast at both ends.

A registration with no name or no window is refused rather than adopted as an
invisible leak, and registering the same window twice reuses the panel, one
window, one tab. On shutdown every adopted window is re-parented back to the
desktop, because a child whose parent dies is destroyed by the OS, and a plugin
that then frees its dialog in `finalizePlugin` is freeing a window that is
already gone.

A plugin drives the editor by sending window messages to the main window. The
handshake (`setInfoCallback` / `getInfoCallback`) is only the front door: a plugin
that loads, appears in the menu and runs its command still cannot read the
document, switch files, dock a panel or set a status-bar field until the host
answers the messages that ask. Each one it does not answer is a plugin feature
that silently does nothing, and the plugin has no way to report it.

Upstream builds the ids from three bases, `NPPMSG` = `WM_USER + 1000`,
`RUNCOMMAND_USER` = `WM_USER + 3000`, and `NOTEPADPLUS_USER_INTERNAL`, and the
arithmetic is part of the contract.

**This is the audit's most instructive failure.** The first draft of
`messages.rs` declared 30 message ids written from the shape of the names.
Seventeen of them do not exist upstream at all, `NPPM_GETVIEW`, `NPPM_OPENFILE`,
`NPPM_NEWDOC`, `NPPM_GETPLUGINSDIRECTORY` and the rest were plausible strings with
plausible numbers, and of the thirteen that do exist, most had the wrong offset.
Nothing in the code would have noticed: a plugin sending a real message would have
been routed to the handler for a made-up one that happened to share its value, and
returned an answer that looks plausible. The test that now exists re-reads the
vendored header, evaluates its arithmetic, and checks every constant against it.
It failed on the first run, and that is the only reason the file is correct.

The 3 open messages are recorded, not closed, and all three are `_DEPRECATED`
and refused on purpose. An earlier revision of this file listed 72 live gaps,
including the dock-manager messages (`NPPM_DMM*`), the session messages, the
toolbar-icon messages and the buffer messages. The docking surface was built
and the rest were answered, and the count is now 115 of 118. The lesson in the
72 is the one that made the number wrong: the gaps were real at the time, and
the note describing them was never re-measured after the features landed.
Declaring a constant for a message with nothing behind it is worse than not
declaring it: the plugin is told "yes" and gets an empty answer.

## 7b. The C++ lexer surface crashes intermittently, and the crash is not counted

`macpad-scintilla`'s test binary died with `STATUS_ACCESS_VIOLATION`
(0xc0000005) on the Windows CI runner. Seven of its eight tests printed ok; the
eighth, `an_unknown_lexer_yields_nothing_rather_than_panicking`, never reported,
and cargo named the exit code rather than a failed assertion.

It has now been seen twice: once on CI, and once on the first `cargo test
--workspace` in a clean clone of the published repository. Against that, twelve
further full-suite runs in the same clone, forty of the single test and twenty
of the crate, all clean. So the rate is roughly two in thirty-five full runs.
Rare is not absent.

The second-order effect is the one worth writing down. **A crashing test binary
makes the suite report fewer tests, and a total that looks plausible is not a
total that is complete.** The clean-clone run that crashed summed to 793, not
864. The missing 71 is exactly `macpad-syntax`'s 70 plus the plugin host's 1
live test: cargo stops after a binary crashes, so everything scheduled after it
never ran, and nothing in the output said so. Anyone counting tests as a health
signal has to count the binaries too, which is why the reproduction command
below prints both.

What is known about the cause: the native path is compiled (MSVC found, no
"sources missing" warning), and in the failing run four of the crate's tests
were calling `CreateLexer` at the same time, because the default harness runs
tests on separate threads. Lexilla documents no thread safety for a lexer's
first construction. **The cause is not established and nothing in this
repository claims it is.** The CI step runs that crate with
`--test-threads=1`, which makes the build deterministic and removes the
concurrency; it is a mitigation, not a fix, and the workflow says so in place.

Why it is not cosmetic: a lexer is constructed on the paint path when a file's
language is resolved. The same fault in a user's editor is a crash while opening
a file.

Counting the binaries as well as the tests:

```powershell
cargo test --workspace 2>&1 | Select-String 'test result: ok'   # 15 lines, 864 tests
```

Fifteen summaries and 864 tests, or the run is incomplete and the number means
nothing.

## 8. Status bar

Notepad++'s status bar has 6 panels, read from `Notepad_plus.cpp`:
`DOC_TYPE`, `EOF_FORMAT`, `UNICODE_TYPE`, `DOC_SIZE`, `CUR_POS`, `TYPING_MODE`.
MacPad++'s shows all six: language, line ending, encoding, size, line/column and
selection, and INS/OVR with click-to-toggle, plus read-only and modified state.
**At parity.**

## 9. Syntax coverage: `tools/verify_languages.ps1`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc`, the `MENUITEM` rows of the `&Language` popup |
| Dump | `tools/dump_languages.ps1` → 98 menu items, 94 languages, 4 non-language items |
| Table | `tools/language_inventory.tsv` |
| Result | **94 of 94 languages, 0 gaps** |

The menu, not a typed number. The parity table carried "128 of 140" for this
surface, and 140 was a figure written into a note with no fixture behind it; the
app's own test compared against a 55-name list hand-typed to look like
Notepad++'s menu. Reading the resource file gives 98 items, of which 4 are not
languages at all, "Define your language...", the UDL folder, the UDL collection
site, and the "User-Defined" header. Counting those as languages would inflate
the denominator, which is the mistake the 140 was.

Notepad++'s `.rc` has **two** `&Language` popups: the menu bar's, and the compact
menu's, which lists the same languages grouped under A, B, C… A first version of
the dump took both and reported 196 rows for 98 languages. The terminator is
matched on indentation, because the alphabet groups are nested `POPUP`s with
their own `END`.

80 languages match by name. 14 match through an alias table, because Notepad++
and the Lexilla registry spell the same language differently: Batch is
"MS-DOS Style", AVS is AviSynth, Intel HEX is iHex, ActionScript is "Excess
Script", Caml is OCaml, Microsoft Transact-SQL is MSSQL, Shell is "Bourne Again
Shell (bash)", Tektronix extended HEX is TEHex.

**The alias table is probed, not trusted.** An alias counts only when the name it
points at is in the menu MacPad++ actually builds, read out of the engine by the
`print_language_menu` probe, not from the tables that feed it. Pointing one alias
at a language that does not exist turns the row back into a gap and drops the
score to 98.9%, which is what an invented alias must do.

Two languages the earlier note listed as gaps are not gaps and never were:
Gherkin and Node.js. Notepad++'s menu has no Gherkin entry, and Node.js is
JavaScript, which the menu offers. The 13-language gap was an artefact of the
hand-typed list.

## What is not audited

- **Printing.** The print preview is implemented; Notepad++'s full header/footer
  variable editor is marked `partial` and has not been itemised.
- **The one `partial` dialog.** Plugins Admin names in its note what is missing,
  written from the control list in the fixture. The note is prose, and the
  verifier checks the named key, not the prose, one row in the first revision
  of the dialog map claimed a toolbar that did not exist, and the verifier
  accepted it. Treat a `partial` note as a claim to re-check, not as a checked
  fact.
- **The plugin messages a plugin can send that are not `NPPM_` ids.** The 118
  `NPPM_` messages are enumerated and joined. The `SCN_` notifications a plugin
  receives, and the `NPPMSG`-adjacent ids defined outside the vendored header,
  are not enumerated.
- **What was watched on screen, and what was not.** Verified live: 32 toolbar
  icons, the tab context menu open with Notepad++'s rows, TypeScript/RC/Swift
  syntax, Ctrl+Shift+U, `-titleAdd=` in the window title, the Search menu with
  its accelerators, the Settings menu, the Preferences tree with the Editor page
  expanded, the Style Configurator, the Find dialog, and the About dialog
  naming the licence. Screenshots of the last six are in `docs/screenshots/`.
  Not verified live: the UDL editor's contents, and the 231 Preferences controls
  one at a time.
  **This bullet used to say the harness cannot open an egui menu, and that the
  Preferences tree and Style Configurator had never been photographed. That was
  false, and it was load-bearing: it excused those surfaces from ever being
  looked at. A click at a menu's coordinates opens it. The claim survived many
  rounds because nothing contradicted it, and the thing that would have
  contradicted it was the one experiment nobody ran.**

## The prose verifier: `tools/verify_prose.ps1`

The name verifier checks that a claimed function exists. It cannot check that the
note beside it is true, and that gap is not hypothetical: a row in the first
revision of the dialog map claimed "Toolbar visibility and icon size" for a
dialog, naming a function that existed, and MacPad++ had no toolbar at all. The
name check passed.

So the notes are now read. Each row's note is split into its substantive words,
and every word is joined to two bodies of evidence: the controls that dialog
actually has, taken from the vendored resource scripts through
`tools/dialog_inventory.tsv` (built from `dump_dialogs.ps1`, so the two tools
cannot disagree about what a dialog contains), and MacPad++'s own source. A row
where fewer than half the words are grounded fails the run.

**51 rows carry claims; all 51 pass.** The gate was tested by injection, not by
reading the code: a note reading "Kerberos ticket delegation and the raster
compositor pipeline" was written into a real row, and the verifier reported
`0 of 6 note words are grounded` and exited 1. Restoring the row returns it to
clean.

Two things the test exposed in the verifier itself, both real:

- The word-count variable was named `$hit`, the same name the outer loop used for
  the row index. Every row reported as the injected row, and the gate never
  fired. Renamed to `$grounded`.
- The first injection targeted a row classified `na`, which the tool skips by
  design, an `na` row makes no claim, so it has nothing to ground. The test was
  passing on a row it never checked.

The heuristic is allowed to be noisy; a false alarm costs a look. What it must
never be is silent.

## Reproducing

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

# 1. Menu commands
tools/dump_upstream.ps1 -RcPath parity/Notepad_plus.rc -OutPath $env:TEMP\upstream.tsv
tools/verify_parity.ps1 -MapPath tools/parity_map.tsv -UpstreamTsv $env:TEMP/upstream.tsv -MacpadRoot .

# 2. Dialogs
tools/verify_dialogs.ps1                     # extracts, then checks the map

# 2b. Editing core. The dump regenerates the fixture from the .rc; the verifier
# only reads it. Regenerate before every verifier run - the verifier used to
# write the fixture back and lost a row each time.
tools/dump_editing.ps1 -RcPath parity/upstream/preference.rc -OutPath tools/editing_inventory.tsv
tools/verify_editing.ps1 -MapPath tools/editing_inventory.tsv -MacpadRoot .

# 3-4. Toolbar and tab context menu
tools/dump_toolbar.ps1                       # 45 slots, all ids resolved

# 5. Command line: measured against every switch literal in winmain.cpp, not the
# FLAG_ constants. See section 5.

# 6. Keyboard shortcuts. Writes $env:TEMP\shortcuts.tsv only under -Quiet;
# without it the file is stale from the last run and the numbers are yesterday's.
tools/dump_shortcuts.ps1 -Quiet

# 7. Plugin messages. Writes $env:TEMP\plugin_messages.tsv only under -Quiet.
tools/dump_plugin_messages.ps1 -Quiet

# 8. Status bar: 6 panels, read from Notepad_plus.cpp.

# 9. Syntax. The dump takes the FIRST &Language popup: the .rc has two, and the
# compact menu repeats every language under an alphabet group, so taking both
# yields 196 rows for 98 languages.
tools/dump_languages.ps1 -Quiet
tools/verify_languages.ps1 -MacpadRoot .

# Prose: every claim in every map note, grounded in code.
tools/verify_prose.ps1 -MacpadRoot .

# Gates and the installer.
cargo test --workspace; cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
tools/package.ps1
```

**Check the mtime of every dump's output before trusting it.** Three of the dumps
write only under `-Quiet`, and a stale file reports a plausible number from
before the change with nothing in the output saying so. That has cost me a
measurement three times in this project.

## 10. Size against Notepad++

The brief says the shipped program must be no larger than Notepad++'s. That was
being reported against a reference number, "about 4.3 MB", that had never been
measured, and it was wrong by 2.4 MB. The numbers below are the current release's,
read from the GitHub release API for v8.9.9.1 (2026-11-12), and MacPad++'s from
the build in `dist/`.

| Artifact | MacPad++ | Notepad++ 8.9.9.1 | |
|---|---|---|---|
| x64 installer `.exe` | 4,413,096 B (4.21 MB) | 7,048,536 B (6.72 MB) | 63% of theirs |
| x64 portable `.zip` | 5,574,985 B (5.32 MB) | 8,369,720 B (7.98 MB) | 67% of theirs |
| x64 portable `.7z` | not offered | 6,167,878 B (5.88 MB) | MacPad++ ships a zip, not a 7z |
| minimalist portable `.7z` | not offered | 4,089,162 B (3.90 MB) | the smallest they ship |

The installer and the portable zip are both smaller than Notepad++'s equivalents.

The C runtime is statically linked, on the Rust side (`.cargo/config.toml`,
`-C target-feature=+crt-static`) and on the C++ side (`/MT` in the scintilla
build script). That costs about 85 KB on the installer, which is the whole
price, and buys two things. The exe imports no `MSVCP140.dll`,
`VCRUNTIME140.dll` or `VCRUNTIME140_1.dll`, none of which are part of Windows
and none of which the installer places, so the app starts on a machine that has
never had a C++ tool chain. And the C++ and the Rust share one CRT, so there is
one heap: with the two sides on different CRTs, Lexilla's `new`-allocated
objects were being released by a Rust side that did not own that heap.
`dumpbin /DEPENDENTS` on the packaged exe is the check, and it returns nothing:

```powershell
& $dumpbin /DEPENDENTS dist\MacPad-0.1.3-x86_64-win64\macpad.exe | Select-String 'MSVCP|VCRUNTIME'
```

The pairing matters more than the direction. `/MD` with Rust static and `/MT`
with Rust dynamic both fail to link, and the mixed state is the one that
produces `LNK4098` and two heaps.
The one artifact where MacPad++ is beaten is the minimalist build: Notepad++ ships
a 3.90 MB minimalist portable that strips plugins and the updater, and MacPad++
has no minimalist configuration, so there is nothing to compare at that size.

The `.icns` is not in the Windows installer, `installer/macpad.nsi` references
only `installer/images/macpad.ico`. The `.icns` belongs to the macOS bundle that
`tools/package-macos.sh` assembles, so its size costs the `.dmg`, not the `.exe`.
