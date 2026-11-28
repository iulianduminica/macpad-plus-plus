# Parity audit

Two machine-checked audits, each against a vendored copy of Notepad++'s own
resources. Neither is a judgement: every row names a function, an i18n key, or a
reason, and a verifier rejects the file if a row is wrong.

## 1. Menu commands — `tools/parity_map.tsv`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc`, 634 `MENUITEM` lines |
| Extracted by | `tools/dump_upstream.ps1` → 587 items, 486 distinct ids |
| Checked by | `tools/verify_parity.ps1` |
| Result | **486 ids: 375 impl · 97 impl_ui · 11 na · 3 gap** |

The verifier rejects a row that names a command the app does not have, a row that
classifies an id twice, and a row left unclassified. Its reverse check flags ids
whose words match MacPad++'s own inventory — that is how six "gaps" that were
already implemented, and a false gap for the Shortcut Mapper, were found.

The 3 remaining gaps are measured, not assumed: Resource file, Swift and
TypeScript have no Lexilla lexer (`SciLexer.h` defines no `SCLEX_RC`, and the
lexer list has no Swift or TypeScript) and syntect's default set — 75 grammars,
printed by a probe program, not recalled from memory — has none of the three.

## 2. Dialogs — `tools/dialog_map.tsv`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc` + 22 `.rc` files under `parity/upstream/` |
| Extracted by | `tools/dump_dialogs.ps1` → 57 dialogs, 922 controls, 620 interactive |
| Checked by | `tools/verify_dialogs.ps1` |
| Result | **57 dialogs: 32 impl · 18 partial · 5 gap · 3 na** |

The first count of this surface was "8 dialogs, 32 controls", taken from the
vendored `.rc` alone. Notepad++ keeps Preferences, Style Configurator, Find,
Shortcut Mapper, Column Editor and the panels in per-control `.rc` files that were
never vendored. The real surface is ten times larger. `dump_dialogs.ps1` now
refuses to run on a thin fixture.

Each vendored file's size was checked against the size the GitHub API reports for
that blob, so a truncated download is a failed audit, not a quiet one.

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
name — that is what proves the arithmetic, because a base off by 40 000 matches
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
| Source | `parity/upstream/winmain.cpp` — 27 switches, read from the `FLAG_*` constants and the `getParamValFromString` calls |
| Table | `app/src/cli.rs::SWITCHES`, 10 audit tests |
| Result | **all 27 recognised; 19 implemented, 8 dropped as Notepad++-only** |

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
window builder, because the title is rewritten every frame — the first attempt set
it on the builder and the app overwrote it, which a live run caught.

## 6. Keyboard shortcuts

| | |
|---|---|
| Source | `parity/upstream/Parameters.cpp` — 379 rows of `{ VK_N, IDM_FILE_NEW, ctrl, alt, shift, … }` |
| Extracted by | `tools/dump_shortcuts.ps1` |
| Tests | `app/src/keymap.rs::shortcut_audit_tests`, 4 tests |
| Result | **116 upstream chords; 115 mapped to a MacPad++ command; 48 added, 8 kept as ours** |

Notepad++'s default table is the set of chords a new install has, so it is what a
user who switches presses without looking. 67 of them were unbound in MacPad++.

The added chords go through `ins_keep`, which binds only a key nothing else
claims. That is not decoration: the first pass used the plain inserter and
**silently moved six chords** — F1 off "next mark" onto About, Ctrl+Q off Exit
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
really leaves free in that family is Shift+F4 — going to the previous hit — so
that is the one added.

The numbered families (marker jumps, fold levels, tab select) are bound by loops,
so a text scan of `keymap.rs` cannot see them and the extractor reports them as
missing. The tests run the compiled table, which is the only check that answers;
the extractor's limit is recorded in its own comment.

## 7. Plugin message surface

| | |
|---|---|
| Source | `parity/upstream/Notepad_plus_msgs.h` — 118 `#define NPPM_` ids |
| Extracted by | `tools/dump_plugin_messages.ps1` |
| Table | `crates/plugins/src/messages.rs`, 5 tests |
| Result | **118 ids: 39 handled · 7 deprecated · 72 live gaps** |

A plugin drives the editor by sending window messages to the main window. The
handshake (`setInfoCallback` / `getInfoCallback`) is only the front door: a plugin
that loads, appears in the menu and runs its command still cannot read the
document, switch files, dock a panel or set a status-bar field until the host
answers the messages that ask. Each one it does not answer is a plugin feature
that silently does nothing, and the plugin has no way to report it.

Upstream builds the ids from three bases — `NPPMSG` = `WM_USER + 1000`,
`RUNCOMMAND_USER` = `WM_USER + 3000`, and `NOTEPADPLUS_USER_INTERNAL` — and the
arithmetic is part of the contract.

**This is the audit's most instructive failure.** The first draft of
`messages.rs` declared 30 message ids written from the shape of the names.
Seventeen of them do not exist upstream at all — `NPPM_GETVIEW`, `NPPM_OPENFILE`,
`NPPM_NEWDOC`, `NPPM_GETPLUGINSDIRECTORY` and the rest were plausible strings with
plausible numbers — and of the thirteen that do exist, most had the wrong offset.
Nothing in the code would have noticed: a plugin sending a real message would have
been routed to the handler for a made-up one that happened to share its value, and
returned an answer that looks plausible. The test that now exists re-reads the
vendored header, evaluates its arithmetic, and checks every constant against it.
It failed on the first run, and that is the only reason the file is correct.

The 72 live gaps are recorded, not closed. They are the dock-manager messages
(`NPPM_DMM*`), the session messages, the toolbar-icon messages and the buffer
messages, and each needs a host feature behind it — a docking surface, a session
format, an icon slot. Declaring a constant for a message with nothing behind it is
worse than not declaring it: the plugin is told "yes" and gets an empty answer.

## 8. Status bar

Notepad++'s status bar has 6 panels, read from `Notepad_plus.cpp`:
`DOC_TYPE`, `EOF_FORMAT`, `UNICODE_TYPE`, `DOC_SIZE`, `CUR_POS`, `TYPING_MODE`.
MacPad++'s shows all six — language, line ending, encoding, size, line/column and
selection, and INS/OVR with click-to-toggle — plus read-only and modified state.
**At parity.**

## 9. Syntax coverage — `tools/verify_languages.ps1`

| | |
|---|---|
| Source | `parity/Notepad_plus.rc` — the `MENUITEM` rows of the `&Language` popup |
| Dump | `tools/dump_languages.ps1` → 98 menu items, 94 languages, 4 non-language items |
| Table | `tools/language_inventory.tsv` |
| Result | **94 of 94 languages, 0 gaps** |

The menu, not a typed number. The parity table carried "128 of 140" for this
surface, and 140 was a figure written into a note with no fixture behind it; the
app's own test compared against a 55-name list hand-typed to look like
Notepad++'s menu. Reading the resource file gives 98 items, of which 4 are not
languages at all — "Define your language...", the UDL folder, the UDL collection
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
points at is in the menu MacPad++ actually builds — read out of the engine by the
`print_language_menu` probe, not from the tables that feed it. Pointing one alias
at a language that does not exist turns the row back into a gap and drops the
score to 98.9%, which is what an invented alias must do.

Two languages the earlier note listed as gaps are not gaps and never were:
Gherkin and Node.js. Notepad++'s menu has no Gherkin entry, and Node.js is
JavaScript, which the menu offers. The 13-language gap was an artefact of the
hand-typed list.

## What is not audited

- **Notepad++'s plugin ABI surface beyond the vendored fixtures.** MacPad++ hosts
  the Notepad++-ABI plugin interface and the tests run against a real plugin DLL,
  but the full set of messages a plugin can send has not been enumerated.
- **Printing.** The print preview is implemented; Notepad++'s full header/footer
  variable editor is marked `partial` and has not been itemised.
- **The 18 `partial` dialogs.** Each names in its note what is missing, written
  from the control list in the fixture. The notes are prose, and the verifier
  checks the named function, not the prose — one row in the first revision of the
  dialog map claimed a toolbar that did not exist, and the verifier accepted it.
  Treat a `partial` note as a claim to re-check, not as a checked fact.

## The prose verifier — `tools/verify_prose.ps1`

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
  design — an `na` row makes no claim, so it has nothing to ground. The test was
  passing on a row it never checked.

The heuristic is allowed to be noisy; a false alarm costs a look. What it must
never be is silent.

## Reproducing

```powershell
tools/dump_upstream.ps1                      # -> $env:TEMP\upstream.tsv
tools/verify_parity.ps1 -MapPath tools/parity_map.tsv -UpstreamTsv $env:TEMP/upstream.tsv -MacpadRoot .
tools/verify_dialogs.ps1                     # extracts, then checks the map
tools/dump_toolbar.ps1                       # 45 slots, all ids resolved
```
