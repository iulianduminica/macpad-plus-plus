# MacPad++

A text editor for developers, rewritten in Rust from Notepad++ — the same
ideas, key bindings and file formats, no shared code. Notepad++ is GPL v3, so
MacPad++ is **GPL-3.0-or-later** as well.

The goal is a native Windows `.exe` and a macOS `.dmg`. Linux is not a target.

## Why a rewrite instead of a port

The upstream C++ is about 250k lines: 162k of application, 30k of Scintilla,
19k of Lexilla, 37k of Boost.Regex, and it is Win32/GDI through and through.
A line-by-line translation is a multi-year job. MacPad++ instead re-implements
the parts that matter in idiomatic Rust — the document model, the editor
widget, search, settings — and keeps the ideas, key bindings and file formats
that make Notepad++ feel like Notepad++.

No C++ is compiled here, and no Notepad++ source file is in this tree: it is
Rust only. Upstream is kept as a separate reference checkout, untouched.

## Layout

| Path | Crate | What it does |
| --- | --- | --- |
| `crates/core` | `macpad-core` | Rope, line index, edits, undo/redo, encodings, EOL, `Document` |
| `crates/search` | `macpad-search` | Literal / extended / regex matching, replace, find in files, document-level find |
| `crates/syntax` | `macpad-syntax` | Syntax highlighting: syntect grammars, style runs, incremental cache, worker-thread passes |
| `app` | `macpad-app` → `macpad.exe` | egui shell: menus, tabs, status bar, dialogs, the editor widget |
| `localization/` | shipped beside the app | UI dictionaries: de, fr, zh-CN (English is built in) |
| `app/src/session.rs` | `macpad-app` → `macpad.exe` | Session file: open tabs, positions, unsaved buffers, restore plan |
| `app/src/split.rs` | `macpad-app` → `macpad.exe` | Split view: panes, tab lists, move/close/divider bookkeeping |
| `crates/syntax/src/udl.rs` | `macpad-syntax` | Notepad++ `userDefineLang.xml`: parse, detect, tokenize |
| `crates/plugins` | `macpad-plugins` | Notepad++ C-ABI plugin host: entry points, handshake, menu |
| `crates/plugins/test-plugin` | `macpad_test_plugin.dll` | A plugin built to the ABI, used to test the host |
| `app/src/wrap.rs` | `macpad-app` → `macpad.exe` | Soft wrap: visual rows, caret and click mapping |
| `app/src/keymap.rs` | `macpad-app` → `macpad.exe` | Shortcut Mapper: accelerators, defaults, conflicts, `shortcuts.toml` |
| `app/src/tray.rs` | `macpad-app` → `macpad.exe` | System tray: code-drawn icon, menu, show/hide, close-to-tray |
| `udl/` | read at startup | Sample user-defined language (`userDefineLang.xml`, `demo.wg`) |
| `tools/shot.ps1` | — | Launches the built exe, types into it, saves a PNG of the window |
| `tools/test-plugins.ps1` | — | Builds the test plugin and runs the host against the real DLL |

The editor widget (`app/src/textarea.rs`) is the piece Scintilla normally
provides: a virtualised view over the rope with caret, selection, mouse and
keyboard handling, a line-number gutter and horizontal scrolling. Only visible
lines are laid out, so a 10k-line file costs the same per frame as a 100-line
one.

The document model keeps `\n` as the only in-memory line terminator; CRLF and
CR are detected on load and restored on save, and the encoding (UTF-8, UTF-8
BOM, UTF-16 LE/BE, ANSI code pages) round-trips.

## Build and run

```sh
rustup default stable-msvc        # needs the VS 2022 C++ tools for the linker
cargo run -p macpad-app           # debug build
cargo build --release -p macpad-app
.\target\release\macpad.exe README.md
```

Tests:

```sh
cargo test --workspace
```

Visual check (Windows): launches the app, types into it, writes a screenshot.
`@x,y` in `-Keys` clicks inside the window, so dialogs can be driven too.

```sh
powershell -ExecutionPolicy Bypass -File tools\shot.ps1 -Keys 'hello|{ENTER}|world' -Out shot.png
powershell -ExecutionPolicy Bypass -File tools\shot.ps1 -File README.md -Keys '^+f|rope|@747,252'
```

Packaging:

```sh
# Windows: portable zip + NSIS installer (needs makensis on PATH)
powershell -ExecutionPolicy Bypass -File tools\package.ps1 -Version 0.1.0

# a per-user installer that needs no elevation
makensis /DMACPAD_VERSION=0.1.0 /DMACPAD_EXE=...\macpad.exe ^
         /DMACPAD_ROOT=.. /DMACPAD_OUT=..\dist /DMACPAD_PERUSER installer\macpad.nsi

# macOS: universal .app bundle and .dmg (needs both Apple targets built)
./tools/package-macos.sh 0.1.0
```

The installer writes the usual `Uninstall` registry entry, Start Menu and
desktop shortcuts, and the `localization` folder next to the exe; the
uninstaller removes all of it and leaves `%APPDATA%\MacPad++` alone, as
Notepad++ does. `RequestExecutionLevel admin` is the default; `/DMACPAD_PERUSER`
installs under `%LOCALAPPDATA%` with HKCU, which is what the CI smoke test uses
because it needs no elevation.

`.github/workflows/macpad.yml` runs the same steps: a `test` job
(`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`), a `windows`
job producing the zip and the NSIS setup — including a silent install, a run of
the installed exe and a silent uninstall as a smoke test — and a `macos-14` job
producing `MacPad-<version>-universal.dmg`. A `.dmg` can only be made on macOS —
`hdiutil` and `codesign` are Apple tools — which is why that job exists.
`MACPAD_STUB=1 ./tools/package-macos.sh` exercises everything up to those Apple
tools on any machine, which is how the bundle layout and `Info.plist` are
checked without a runner.

The tree is under git with a single initial commit; push it to GitHub (a fork of
notepad-plus-plus) to run the workflow.

## Edit-menu operations

Notepad++'s Edit menu, in full: **Line Operations**, **Blank Operations**,
**Sort Lines**, **Convert Case**, **Comment**, **Insert**, **Copy to Clipboard**
— 35 commands. They live in one table (`app/src/linecommands.rs`), and the menu,
the shortcut mapper and the dispatcher all read from it, so a command cannot
have a menu entry without a shortcut id, or the reverse. The transforms are
plain string functions in `macpad-core`'s `lineops`, which is where they are
tested.

The region a command applies to follows Notepad++:

- **Sort and duplicate removal** take the **whole document** when nothing is
  selected. Sorting the caret's single line is meaningless, and this is what
  `Alt+Shift+K` on a file is for.
- **Everything else** takes the **caret's line** with no selection, which is
  what makes "Trim Trailing Space" useful with the caret sitting in a line, and
  the **selected lines** with a selection.
- **Split Lines** splits at the caret's column.

Each command is **one undo step**: sorting 200k lines is undone by a single
Ctrl+Z. A test asserts this for every command in the table, and another asserts
that every command actually changes a buffer that gives it work to do — that
test caught `split_lines` wired to the wrong function.

Sort covers lexicographic, case-insensitive, **locale as natural order**
(`item2` before `item10`), integer, decimal with dot or comma, length, reverse
and random. Case covers upper, lower, invert, proper (force and blend),
sentence (force and blend) and random, using Unicode mappings — `straße`
uppercases to `STRASSE`, as it should. Comments use the language's own markers
(`//`, `#`, `--`, `<!-- -->`) chosen from the detected language.

**Insert Current Time** (`Ctrl+F5`) and **Insert Current Date/Time**
(`Ctrl+Shift+F5`) insert **local** time. Building the format from
`SystemTime` gives UTC, which is not what a user expects from that key, so the
timezone comes from chrono's clock — the only thing that dependency is used
for, with default features off.

Accelerators follow Notepad++ where its defaults are well known (`Ctrl+D`
duplicate, `Alt+Up/Down` move line, `Ctrl+J` join, `Alt+Shift+D` remove
duplicates, `Alt+Shift+K/J` sort, `Ctrl+Shift+U/M` case). Where upstream's
default is not settled, the table binds nothing and the Shortcut Mapper is
there. The upstream checkout this project was built against has no accelerator
table, so the bindings are ours, listed in the mapper — not guessed at.

## Search ▸ Mark

`Ctrl+M` opens Notepad++'s Mark panel: the pattern row with the same mode,
case, whole-word and wrap options as Find, a **Bookmark line** option, **Mark
All**, **Inverse Marks**, **Clear All Marks**, and the operations over the
marked lines — **Copy**, **Cut**, **Delete Marked**, **Delete Unmarked**.

Notepad++ marks **lines**, not ranges, so the mark set is a set of line numbers
on the document, kept **separate from bookmarks**: "Mark All" does not destroy
the bookmarks you set by hand, and with "Bookmark line" on (the default, as in
Notepad++) the matches land in the bookmark margin too, so F2 walks them.
`F1` / `Shift+F1` walk the markers, wrapping at both ends.

A marked line gets a tint across its full width, painted **under** the
selection so it stays visible while text on it is selected, and a small square
in the gutter — a square for a mark, a circle for a bookmark, because a line
can carry both.

Marking uses the search engine's line scan: a line-safe pattern is tested line
by line with no copy of the text; a pattern that can cross a line end (`\s`,
`(?s)`, a bracket class) is scanned over the whole text and the match offsets
are mapped back to lines, because scanning it per line would silently miss
those. Deleting marked lines is **one undo step**, and the marks and bookmarks
on the surviving lines are renumbered — both asserted by tests.

Verified live: `ERROR` over a 7-line file marked 4 lines (tinted, gutter
squares, `4 line(s) marked`), and Delete Marked Lines left the 3 unmarked lines
with `4 line(s) deleted`.

## Incremental search

`Ctrl+Alt+I` opens Notepad++'s type-ahead bar at the bottom of the view, above
the status bar. It searches **as you type**: every keystroke moves the selection
to the match, and extending the needle keeps the match under the caret instead
of jumping ahead — the search restarts from the previous match's *start*, not
its end. `Enter` / `Down` go to the next match, `Up` to the previous, `Escape`
restores the caret to where the search began and closes the bar.

The needle is **smart case**: case-insensitive until it contains an uppercase
letter, so `hero` finds `Hero` and `HERO` does not. The bar owns the keyboard
while it is open — it re-requests focus every frame, so typing cannot drift into
the editor.

Verified live: typing `hero` selected the first one (`Sel 4`, bar showing
`Line 1`), `Enter` moved to the second (`Line 3`), and `Escape` put the caret
back at `Ln 4, Col 1` with the bar gone.

## Rectangular selection and the column editor

**Alt+drag** selects a rectangle, as in Notepad++ and Scintilla's column mode:
the columns are caret positions, so a block from column 1 to column 5 covers the
four characters between them, on every line the drag crosses. The block is
rendered as one highlight per visual row, clipped to the text that exists on
that row — a line shorter than the block simply highlights to its end.

With a block active, the ordinary editing keys do the column thing:

- **typing** inserts at the block's left edge on **every** line it covers;
- **Backspace / Delete** remove those columns from every line, as **one undo
  step**;
- **Ctrl+C / Ctrl+X** copy the block, one line per document line;
- **Ctrl+V** pastes into the block. A multi-line paste distributes its lines
  down the block.

A block is a selection: `has_selection()` is true while one is active, and
clicking, `set_selection` or `select_all` ends column mode, so the linear and
rectangular selections can never disagree about what is selected.

**Alt+C** opens the **column editor**: insert the same text, or a number series
(initial, step, digits padded with leading zeros, decimal/hexadecimal/octal), at
a fixed column on every line of the block — or of the selection, or at the
caret's column when there is neither. The series is built in
`lineops::number_series` and applied by `Document::insert_column`, one undo step
for the whole insert.

Verified live: Alt+drag over lines 1–5 at columns 2–5 drew a true vertical
column; typing `X` produced `aXlpha, bXeta, gXamma, dXelta, eXpsilon`; Alt+C
with `ab` and Enter inserted at the caret's column and the status bar reported
`Inserted on 1 line(s)`.

**One caveat, recorded honestly.** The column editor's **buttons do not respond
to the automated harness's clicks** — the dialog holds keyboard focus (its field
shows a caret, and Enter and Escape work), but pointer events aimed at its
widgets do not land. The insert path itself is unit-tested
(`number_series`, `insert_column`) and verified by keyboard. The same
limitation is noted above for the tab-close modal.

**A trap worth writing down**, because it cost a whole debugging session: the
editor widget reads raw pointer events, so it also sees clicks aimed at a dialog
drawn on top of it. The guard is "another widget owns keyboard focus", and the
first version read it as
`ctx.memory(|m| m.focused().is_some() && !resp.has_focus())`.
`Response::has_focus()` takes the context's memory lock **itself**, so calling
it inside `ctx.memory` re-locks a non-reentrant mutex: the UI thread deadlocked
on the first frame, having painted it. The app looked alive (it rendered the
document), reported `Responding: False`, and every harness call that touches the
window — `SetWindowPos(TOPMOST)` — blocked for minutes. Read `has_focus()`
before the closure. `tools/probe.ps1` captures a window without raising it,
which is how the "it paints but never pumps" state is told apart from a harness
bug.

## Macros

The **Macro** menu records, replays and stores macros.

`Ctrl+Shift+R` starts recording, `Ctrl+Shift+Q` stops, `Ctrl+Shift+P` runs the
macro once, `Ctrl+Shift+O` asks how many times. Save, Load and Remove are in the
menu; the saved macros live in `macros.json` next to the settings.

A macro is a list of two kinds of step: a **command**, and **typed text**.
Notepad++ records keystrokes; recording the *command* the keystroke resolved to
is strictly better here, because the macro survives a keymap change and because
playback goes through the same `run` a menu click goes through — there is no
second interpreter to keep in sync. Consecutive typing merges into one insert, so
a macro never inserts "h", "e", "l", "l", "o" one character at a time.

Three rules keep the recorder honest:

- the **macro commands themselves are not recorded** — a macro that stops
  recording cannot be replayed sensibly;
- **playback is not recorded**, or running a macro would grow it;
- **appending** (`Begin Recording on Current Macro`) keeps the existing steps and
  adds after them, as Notepad++'s does.

Verified live: record `Enter` + `done` (the status bar reported
`Macro recorded: 1 step(s)`, the two inserts merged into one step), then run it
twice — the document grew `done`, `done`, `done` on consecutive lines and the
status bar reported `Ran the macro 1 time(s)`.

**What is not recorded, and why.** Caret movement (arrows, `End`, `Home`,
`Ctrl+Right`) is handled inside the editor widget, not as a command, so a macro
does not capture it. A macro therefore replays *edits and commands at the current
caret*, not a cursor path. Notepad++ records the keystrokes and so can move the
caret; closing that gap means promoting caret moves to recorded steps, which is
the natural next piece of work here.

## Code folding

The gutter shows a **triangle** on every line that starts a fold: pointing down
when the block is open, right when it is closed. **Click it** to fold or unfold.
**View ▸ Toggle Current Fold** (`Ctrl+Alt+L`), **Fold All**
(`Ctrl+Alt+Shift+K`) and **Unfold All** (`Ctrl+Alt+Shift+J`) do the same from the
keyboard, and Notepad++'s fold-by-level chords (`Ctrl+Alt+1`…`8`) are mappable.

What folds is computed from the text alone — no parser, no syntax tree — by
`macpad_core::folding`, which assigns a **level** to every line:

- **braces** for the C family, with a small lexer so a `{` inside a string, a
  line comment or a block comment is not structure. `#region` / `#endregion` and
  `#if` / `#endif` fold in every brace language, as they do in Notepad++;
- **indentation** for Python, YAML, TOML, Makefile and friends, where a blank
  line keeps its parent's level so it folds away with the block;
- **tags** for HTML/XML, where void elements (`<br>`, `<img>`), self-closed tags,
  comments and doctypes never open a fold.

A fold **hides its body and leaves the closing line visible** — the `}` line
stays on screen, at its parent's level, which is what every editor does and what
makes a folded file readable. Line numbers are the document's real numbers, so a
folded view reads `1, 5, 6, 7, 9, 10`.

Folding is a **view** property: two split panes of one document fold
independently. The levels are recomputed when the rope's revision changes (every
edit), and folds whose header no longer starts a fold are dropped, so typing
cannot strand a hidden range with no way to open it. Above 50,000 lines folding
is skipped, as highlighting is on very large files.

Verified live on a C file: the triangles appeared on exactly the two function
lines; clicking line 1's flipped it to ▸ and hid lines 2–4, leaving `1`, `5`,
`6`… on screen; **Fold All** closed both blocks (lines 2–4 and 8 hidden, the
closing `}` lines visible); **Unfold All** brought every line back. The two
`Ctrl+Alt+Shift` chords were exercised **through the menu**: SendKeys turns
Alt+Shift+letter into a character, so the harness cannot type them (it typed a
literal `K` into the file the first time). The bindings are real and shown in
the menu — they are just not reachable from the keystroke injector.

## Function List

**View ▸ Function List** (`Ctrl+Alt+F`) opens Notepad++'s symbol panel on the
left: the named definitions in the active document, with a **filter** field and a
**Clear** button. Clicking an entry puts the caret on its line and scrolls the
view so the definition sits with context above it.

Notepad++ shells out to Exuberant Ctags for this. Here the list is computed from
the text by `macpad_core::symbols`, using the same rule folding uses — a line is
a definition when it introduces a name at a nesting level, and the level comes
from braces, indentation or tags. No parser, no dependency, no external process,
the same on every platform. It is a **navigation list**, and it does not pretend
to be an index.

What it knows:

- **brace languages**: `fn`/`function`/`func`/`def`/`procedure`, the type
  keywords (`class`, `struct`, `enum`, `union`, `interface`, `trait`, `namespace`,
  `impl`, `mod`, `record`, `typedef`), and C-style `type name(args) {`. A
  function keyword nested inside a class, impl or trait is listed as a **method**
  and indented under its parent. `impl Iterator for Foo` names `Foo`.
- **a call is not a definition**: `printf("hi");` inside a function is not
  listed, a forward declaration ending in `;` is not listed, and `if`, `for`,
  `while`, `switch`, `return`, `catch`, `sizeof` never are.
- **Python**: `def`, `class` and `async def`, nested by indentation.
- **JavaScript/TypeScript**: `function`, `class`, `const name = (…) => …`, and
  method shorthand inside a class.
- **HTML/XML**: `<h1>`–`<h6>` by their text, and any element with an `id`.
- **INI/properties**: `[sections]` and top-level `key = value`.
- **Makefile**: targets, not recipes, not `.PHONY`, not `CC:=gcc`.
- **Shell**: `name() {` and `function name`.

The list is recomputed **only while the panel is open, and at most every
250 ms**, because building it needs the whole text — copying a 1 MB document on
every keystroke to fill a panel nobody is watching is not a price worth paying.
Above 100,000 lines it is skipped.

Verified live on a C file: the panel listed `add fn` and `main fn`; clicking
`main` moved the caret to `Ln 7, Col 1` and scrolled the definition into view
with context; typing `add` in the filter narrowed the list to `add fn` alone.

## Document Map

**View ▸ Document Map** (`Ctrl+Alt+M`) opens Notepad++'s minimap on the left: one
bar per line, its width proportional to how much text that line holds, with the
visible window drawn as a translucent, bordered rectangle. **Clicking or
dragging on the map scrolls the editor** to that part of the file, and the
rectangle follows the view.

The map is a view of the whole document, so its geometry is the interesting
part, and it is pure and tested in `app/src/docmap.rs`: which line a point
stands for, where a line is drawn, where the window rectangle goes, and how
wide a bar is. A file taller than the panel is **sampled** — every `step`-th
line is drawn — so a million-line file costs the same few hundred bars as a
small one, and the last row of a sampled map stands for the end of the file, so
clicking the bottom reaches the last line rather than the last sampled one.

One behaviour is deliberate and worth stating: **clicking the map moves the
caret**, not just the view. The editor keeps the caret on screen, so scrolling
without moving it snapped straight back to where the caret already was — the map
looked like it scrolled by a line. Moving the caret with the click is what the
user means by "go there", and it is what makes the scroll stick.

Verified live on a 121-line file: the map drew a bar per line with the wide
lines clearly wider; the window rectangle sat at the top; clicking the bottom of
the map scrolled the editor to lines 117–121, put the caret at `Ln 117, Col 1`,
and moved the rectangle to the bottom of the map.

## Multiple carets

Notepad++'s multi-edit. Every edit — typing, paste, backspace, delete — applies
to **all** the carets at once, as **one undo step**.

- **Ctrl+click** adds a caret at the point. Clicking the same spot twice does not
  stack carets.
- **Alt+Shift+Down / Up** adds a caret below / above every caret there is, at the
  same column, clamped to the end of a shorter line.
- **Ctrl+Shift+D** is Notepad++'s **Select All That Matches**: with a selection it
  puts a caret on every occurrence of it; with a bare caret, on every occurrence
  of the word under it. The edit that follows lands on all of them.
- Moving the caret, `set_selection` and Select All **end** multi-caret mode, as
  they end column mode: the primary, the block and the extra carets can never
  disagree about what is selected.

The model is in the core, not the widget: `Document::extra` is a list of
`(start, end)` ranges alongside the primary `caret`/`anchor`, and
`all_ranges()` returns the primary and the extras sorted and de-duplicated.
Edits apply **right to left** so the offsets computed for the earlier carets stay
valid as the text changes, and after the edit the primary caret is the topmost
insertion with the rest kept as carets. A one-character needle in a big file is
capped at 5,000 carets, so Select All That Matches cannot build a million.

The widget draws every caret like the primary one, paints a selection rectangle
for each range, and gives selected text the selection colour at every caret.

Verified live: Alt+Shift+Down reported `Added 1 caret(s)` and typing `Q` produced
`Qone` / `Qtwo` with the third line untouched; double-clicking `alpha`, pressing
`Ctrl+Shift+D` reported `3 matches selected`, and typing `X` turned all three
`alpha` lines into `X` in one step.

**One chord is not what you would expect.** Notepad++ and VSCode use
`Ctrl+Alt+Down/Up` for this. That is the **display-rotation hotkey** on many
machines, and the shell swallows it before the app sees a key — the first live
test moved the caret to the end of the file and typed there. The binding is
`Alt+Shift+Down/Up` instead, and it is mappable.

## Run

**F5** opens Notepad++'s **Run** dialog: type a command line, press Enter (or
click **Run**), and it is spawned. **Run Silently** spawns it with
`CREATE_NO_WINDOW`, so no console flashes up. **Save…** names the command and
stores it in `runs.json` next to the settings; saved runs and a recent history
are listed in the dialog and click to reuse.

The command line supports Notepad++'s variables, expanded by
`macpad_core::runner`:

```
$(FULL_CURRENT_PATH)  $(CURRENT_DIRECTORY)  $(NAME_PART)  $(EXT_PART)
$(CURRENT_WORD)       $(NPP_DIRECTORY)
$(YEAR) $(MONTH) $(DAY) $(HOUR) $(MINUTE) $(SECOND)
```

Three rules make it behave:

- a **quoted run is one argument**, and a quoted program with spaces in its path
  is one program, so `python "my script.py" -v` names one program, not two;
- the **path variables expand to an empty string** when the document has no path
  (an unsaved buffer), as Notepad++ does, so the command stays runnable rather
  than receiving a literal `$(NAME_PART)`;
- an **unknown variable is left exactly as written**, so `$(NOT_A_THING)`
  survives instead of vanishing, and an unterminated `$(` is text.

The expansion, the splitting and the saved-run list are pure and tested in the
core; the app only spawns what they return. The core owns the chrono dependency,
so the app builds a context with `Context::live(...)` and never names a chrono
type.

Notepad++ binds "Run silently" to `Ctrl+F5`, which this app gives to **Insert
Current Date/Time**; Run silently is `Ctrl+Shift+F5`.

Verified live: F5 opened the dialog with the field focused; typing
`cmd /c echo hello from macpad > …\macpad-ran.txt` and pressing Enter closed the
dialog, reported **`Started cmd`** in the status bar, left the document untouched,
and the spawned process created the file containing **`hello from macpad`**.

## Conversions, and Paste as HTML / RTF

The **Tools** menu carries what Notepad++ ships as the bundled **MIME Tools**
plugin, plus its Paste as HTML / Paste as RTF:

```
Encode in Base64      Decode in Base64
Encode in Hexadecimal Decode in Hexadecimal
Encode in Binary      Decode in Binary
Paste as HTML         Paste as RTF
```

A conversion applies to the **selection**, or to the **whole document** when
nothing is selected, as **one undo step**. Everything runs over the **UTF-8 bytes**
of the text, the same basis MIME Tools uses, so `A` is `41` in hex and
`01000001` in binary.

The encoders and decoders are pure and tested in `macpad_core::convert`, with no
new dependency — a base64 table and an RTF escaper are not worth a crate each:

- **Base64** is the standard alphabet with `=` padding; decoding ignores line
  breaks (so a wrapped MIME header decodes), and reports a character outside the
  alphabet, a leftover half group, and bytes that are not valid UTF-8 — rather
  than guessing.
- **Hex** is uppercase per byte; decoding skips whitespace and `0x` prefixes, so
  a dump pasted from a hex editor works, and reports a non-hex digit, an odd
  digit count, and non-UTF-8 bytes.
- **Binary** is eight bits per byte, space separated; decoding reports a bit
  count that is not a multiple of 8.
- **Paste as HTML** builds a `<pre>` fragment with the five entities escaped, so
  the line breaks and indentation survive a paste into a browser.
- **Paste as RTF** builds a standalone `{\rtf1\ansi…}` fragment in a monospace
  font. A character above U+FFFF has no 16-bit value, so it is written as its
  **UTF-16 surrogate pair** — `😀` becomes `\u55357?\u56832?` — which is what
  real RTF generators do.

**Why a top-level Tools menu.** These started as a submenu at the bottom of the
Edit menu, which is where Notepad++'s Edit menu is long enough to hide them: the
submenu fell below the bottom of the window and could not be reached. Notepad++
itself puts them in a separate (Plugins) menu; a short Tools menu is the same
answer.

Verified live: selecting `Hello, World!` and choosing **Encode in Base64** gave
`SGVsbG8sIFdvcmxkIQ==` with the status bar reporting `Converted: 20 characters`;
**Decode in Base64** restored `Hello, World!` and reported `Converted: 14
characters`.

## Bracket matching and indent guides

The pair at the caret is tinted at **both ends**, and **Ctrl+B** jumps the caret
to the partner — Notepad++'s *Go to Matching Brace*. **View ▸ Show Indent Guides**
and **View ▸ Highlight Matching Bracket** turn each off, and both settings persist.

The rule is the usual one: from a bracket, count the nesting outward until the
depth returns to zero. A caret sitting just after a bracket counts as being on
it, which is where a caret naturally is after typing `(`. An **unmatched bracket
reports nothing** rather than pairing with something wrong.

**Angle brackets are deliberately not paired.** In C, Java and JavaScript,
`a < b` and generics make `<`/`>` too ambiguous to match, and Notepad++ only
pairs them inside HTML.

The scan is **line by line from the caret**, not over the whole text: a 10 MB
file is read only as far as the pair, and a pair is nearly always close by. The
result is cached in the view against `(rope revision, caret)`, so a repaint does
not rescan — only a caret move or an edit does.

**This scan is not a lexer**, and the tests say so out loud: in `f("(")` the `(`
inside the string raises the depth, so the real `)` matches *it* and the outer
`(` is left unmatched. Doing better needs the syntax engine's token spans, which
is the honest next step; pretending it works would be worse.

Indent guides are a faint vertical line at each indentation stop a line reaches,
drawn per visual row so the segments join into one continuous guide, and a tab
advances to the next stop rather than by a fixed amount.

Verified live on a Rust file: with the caret just after the `)` of `fn main()`,
the pair was tinted and the guides ran down the indented block at levels 1 and 2;
**Ctrl+B** moved the caret to the `(` at **Ln 1, Col 8** and reported
`Jumped to the matching brace.`

## Style Configurator

**Settings ▸ Style Configurator** is Notepad++'s: choose a theme, choose a style
rule, set its colour and font style, and see it in the editor immediately.

- **Theme** dropdown over every theme syntect ships, plus **Follow the UI
  theme**, which returns to the dark/light pairing the app picks by itself.
- The **rule list** is every rule the theme defines. A syntect theme has no
  style *names*, so each rule is labelled by the **scope selector it targets** —
  `comment | punctuation.definition.comment`, `variable.parameter.function`,
  and so on — with a filter box, because there are dozens.
- The editor sets the **foreground colour** (a palette of eleven swatches, three
  number fields, and a live `AaBbCcDd 0123456789 #RRGGBB` preview), plus
  **bold**, **italic** and **underline**.
- **Apply** changes the editor at once. **Restore this rule** puts it back to
  what the theme says. **Cancel** abandons what was applied in this session
  without touching what was saved. **Save & Close** writes the settings.

Overrides are stored **keyed by the scope selector**, not by the rule's index:
the index of a rule moves between themes, its selector does not. On startup, and
after every theme switch, the stored overrides are re-applied to the theme that
is loaded.

The engine API is `styles()`, `style_of(i)`, `set_style(i, spec)`,
`base_style_of(i)` and `clear_styles()`; the theme is kept as an `Arc` with a
pristine copy beside it, so an override is a clone-and-replace and "restore" is
free.

**The palette exists because the number fields did not work under the test
harness.** Setting R to 255 by clicking a `DragValue` and typing sent the digits
to the **document** instead — the spin box never took keyboard focus — so Apply
re-applied the unchanged colour and the file gained a stray `255`. That is a
harness limitation, not a user-facing bug, but it pointed at a real one: typing
three numbers is a poor way to pick a colour. Clicking a swatch is better for
people and works under automation.

Verified live on a Rust file: the comment rule showed the theme's real colour
(`R 101 G 115 B 126`, `#65737E`); clicking the red swatch and **Apply** turned
`// a comment to recolour` **red** in the editor while every other token kept its
colour, and the status bar reported `Applied to comment | punctuation.definition.comment`;
**Save & Close** wrote the override to `settings.toml`, and after a **full
restart the comment was still red**.

## Export to HTML and RTF, and Print

**File ▸ Export to HTML…** and **File ▸ Export to RTF…** write the file with the
colours the editor shows, as Notepad++ does. Both open a native save dialog.

The markup is built in `macpad_core::export` from a flat list of styled
segments, which the app assembles from the **highlight cache the editor already
has** — so the export is the same colouring, not a second pass over the text.
Gaps in a run list (a syntax pass still in flight) fall back to the base colour,
so an export is never missing text.

- **HTML** is a standalone document: `<pre>` so the line breaks and indentation
  survive, inline `style` attributes so it renders anywhere, the theme's
  background and base colour in a small `<style>` block. A run in the base
  colour with no font style gets **no markup at all**, which keeps a mostly
  plain file small.
- **RTF** is a standalone document with a colour table, so the unique colours
  are collected first and each run refers to its index. Index 0 is left
  automatic, as RTF requires, and a numeric control word is always terminated
  with a space — `\cf1fn` parses, `\cf1 fn` is what every generator writes.

**File ▸ Print (Ctrl+P)** renders the document to HTML with its colours and hands
the file to the **operating system's print verb** (`Start-Process -Verb Print` on
Windows, `lpr` elsewhere). There is no print dialog in the toolkit, and writing
one is a project of its own; this is the same path the shell's Print command
takes, and it prints through the default printer of whatever owns `.html`. It is
honest about being a hand-off, not a paginated print preview.

Verified live on a Rust file: the HTML export carried the theme's real colours —
`fn` at `#B48EAD`, the comment at `#65737E`, `42` at `#D08770` — with the base
text unspanned, the theme background `#2B303B`, and the indentation intact; the
RTF export opened as `{\rtf1\ansi\deff0{\fonttbl…}{\colortbl;…}` with 5 unique
colours, 23 `\cfN` references and `\par` line breaks.

**Print is not exercised live.** Running it sends a real job to this machine's
printer, so it is deliberately left untested here; the HTML it hands over is
produced by the same export code that is verified above.

## Overwrite mode, and the paste history

**Insert** toggles overwrite, and the status bar shows **INS / OVR** at the far
right — clicking it toggles too, as it does in Notepad++.

Overwrite replaces the character after the caret. Three cases are deliberately
*not* overwrite, because that is what OVR means to people, and the core decides
them rather than the widget:

- a **selection** is replaced, as it always was;
- a **multi-line insert** (a paste with newlines) is inserted;
- the caret **never eats a line break** — it stops overwriting at the end of the
  line and simply inserts from there.

The whole edit is **one undo step**: the character eaten and the character typed
come back together.

**Tools ▸ Paste from History… (Ctrl+Alt+V)** is Notepad++'s Clipboard History
plugin, built in. Every copy and cut the editor makes is remembered, newest
first, and clicking an entry inserts it at the caret. The list is **capped at 25**
and **de-duplicated** — a repeat moves to the front instead of filling the list
with the same variable name forty times — and blanks and one-character fragments
are not recorded at all. Each entry has a delete button, and **Clear the history**
empties it. It is saved to `clipboard.json` in the config folder, so it survives
a restart.

**What it does not record**: copies made in *other* applications. Notepad++'s
plugin polls the system clipboard to catch those; that needs a background poller
and raises the question of how long to keep text the user copied from a password
manager. Recording only what this editor puts on the clipboard is the honest
default, and it is a deliberate limitation, not an oversight.

**Ctrl+Alt+V is shown in the menu and is mappable, but the keystroke injector
cannot reach it**: with Ctrl+Alt held, the keyboard layout translates the letter
to another character (on many layouts Ctrl+Alt+V is the European currency sign),
so the app receives text, not the chord. The same is true of the Ctrl+Alt+letter
chords elsewhere in the app. The menu item works.

Verified live: with the caret at the start of `abcd`, pressing Insert and typing
`X` produced **`Xbcd`** — the file stayed 19 bytes, so a character was replaced,
not added — and the status bar read **OVR**. Copying two lines, opening
**Paste from History**, showed `second line` then `abcd` newest-first with a
delete button each, plus an entry from the **previous session**, proving the file
round trip; clicking `abcd` inserted it at the caret, moved the caret to **Ln 3,
Col 5**, and reported `Pasted from the history`.

## Insert Character, and portable mode

**Tools ▸ Insert Character** is Notepad++'s bundled Insert Character plugin: pick
a Unicode block from the dropdown, and click a character to put it at the caret.
Hovering shows the character, its **code point** (`U+2014`), its **UTF-8 bytes**
(`E2 80 94`) and its **name** (`em dash`) — the three things that make a
mystery glyph usable.

The blocks are the ones people reach for: ASCII, Latin-1 and Latin Extended-A,
Greek, Cyrillic, General and Supplemental Punctuation, Box Drawing, Block
Elements, Geometric Shapes, Arrows, Mathematical Operators, Miscellaneous
Symbols, Enclosed Alphanumerics, CJK Symbols and Punctuation, Hiragana,
Katakana, Hangul Compatibility Jamo. A code point that is **not a character** —
the surrogates, the non-characters, an unassigned hole — is skipped, so the panel
never shows a box nobody can type. The names are a deliberate short list of the
characters people paste without knowing what they are called; a full Unicode name
database is 2 MB of data for a tooltip.

**Portable mode is Notepad++'s own**: put a file named **`doLocalConf.xml`**
beside `macpad.exe`, or pass **`--portable`**, and every setting, the session,
the macros, the runs, the keymap and the paste history live in a `config` folder
next to the program instead of in the user profile — so the whole editor fits on
a stick and leaves nothing behind. **Settings ▸ Settings file location** reports
which one is in use, and says `(portable)` when it is.

Verified live: the panel showed the printable ASCII grid, and clicking `@` put it
on the empty second line, moved the caret to **Ln 2, Col 2** and reported
`Inserted @`. For portable mode, `macpad.exe` was copied to a fresh folder with
`doLocalConf.xml` beside it and launched: it created `config\session.toml`
**next to itself** at 17:18:49, while the copy in `%APPDATA%\MacPad++` kept the
17:18:27 timestamp from the previous run — the portable instance never touched
the user profile.

## Ctrl+Click to open a URL, and synchronised scrolling

**Ctrl+click on a URL opens it** in the operating system's handler, as
Notepad++'s `Ctrl+Click to open URL` does. The scan is in
`macpad_core::url`: walk out from the clicked character to the nearest delimiter,
trim the punctuation prose hangs off the end, and require a **scheme** at the
front — `http://`, `https://`, `ftp://`, `ftps://`, `mailto:`, matched
case-insensitively.

Two decisions are worth writing down:

- **A scheme is required**, so `www.example.com` and `notes.txt` are not links.
  That is Notepad++'s rule and it is the conservative one: guessing at bare
  hosts turns file names into clickable things.
- **The range is in characters, not bytes** — the unit the rope, the widget's
  columns and the caret all use. Slicing a `&str` with it panics inside a
  multi-byte character, which is exactly what the first test did to `→`. The API
  therefore offers `url_str(text, col)` for the text, and the test pins the
  distinction.

**The chord is shared, and the text decides.** Ctrl+click on a URL opens it;
Ctrl+click anywhere else is the multi-caret gesture added earlier. Notepad++ uses
the chord for the URL and VS Code uses it for carets; doing both, disambiguated
by what is under the pointer, is the union of the two and needs no setting.

**View ▸ Synchronize Scrolling** makes the two panes of a split keep the same top
line, as Notepad++'s command of the same name does. It is off by default, because
two files side by side usually show two different places, and it is applied after
both panes have drawn, so the line copied is the one the user just scrolled to.

Verified live: Ctrl+clicking inside `https://example.com/a?x=1` opened it — the
browser came up on the IANA example.com page — and the status bar reported
`Opened https://example.com/a?x=1`. Ctrl+clicking plain text on the next line
added a caret and opened nothing.

## Source encoding: a repair

**Every Rust file in the project had mojibake in it, and some of it was
user-visible.** Appending tests through the shell used `Get-Content -Raw`, and
the shell here is **Windows PowerShell 5.1**, which reads a BOM-less UTF-8 file
as CP1252. Writing it back re-encoded the mangled characters, so an em dash
became `â€”` in the source. Doing it twice produced `ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â`.

Nine files were affected. Most of the damage was in comments, and the test suite
never noticed, because the mangled characters were in prose and in test *input*
strings that no assertion reads literally. Three were in **strings the user
sees**:

- the **window title** — every screenshot this session read
  `macpad-url.txt â€” MacPad++` instead of `… — MacPad++`;
- the Function List tooltip, `{} Â· line {}`;
- the status bar's "no highlighting" note, `{lang}  Â·  {}`.

The repair decodes each run of mangled characters back through CP1252 to UTF-8,
run repeatedly for the double-mangled cases, with the two remaining sequences
(`▸`, `✨`) fixed by name. It was done with .NET I/O that states its encoding on
both ends, and verified: zero mojibake markers left in any `.rs` file, all tests
passing, and the window title now rendering the em dash.

**The lesson, recorded so it does not come back**: on this machine, never read a
source file with `Get-Content` and write it back. Use the editor tools, which are
UTF-8 by construction, or .NET with an explicit `[System.Text.Encoding]::UTF8`.
The `add-strings.ps1` helper already does the latter, which is why the
localization files — full of accented and CJK text — came through clean.

## Auto-completion and call tips

**Complete Word** (`Ctrl+Enter`) offers the words already in the document that
start with the one under the caret; **Call Tip** (`F4`) shows the signature of
the call the caret is inside. Both are in the Tools and Edit menus.

The engine is `macpad_core::complete`, and it is pure string work — no parser,
no tags file, no index to keep in sync:

- **Completions are ranked by how often the word appears**, then alphabetically,
  so the word you have typed ten times is on top. The word under the caret is
  excluded, so the list never offers back what you have already written. Case is
  ignored when matching and kept when showing: typing `al` offers `Alpha`.
- **A call tip shows the definition, not the call.** A line like
  `add(1, 2);` has a name followed by `(` just like the definition does, and a
  tip reading `add(1, 2)` tells you nothing — the point is the parameter names.
  So a candidate on a line introduced by a definition keyword (`fn`, `def`,
  `function`, `void`, `public`, `struct`, and about forty others) wins, and a
  bare call is only a fallback. That is a heuristic and the code says so; it
  needs no parser and gets the right answer in the languages people write here.
- **The tip follows the innermost call.** Scanning back from the caret counts
  parentheses, so in `outer(inner(a, b), c)` the tip is `inner` between `a` and
  `b` and `outer` after the inner pair closes.

Verified live: typing `tot` and pressing `Ctrl+Enter` opened a popup offering
`total`, and `Tab` accepted it — the line reads `total` with the caret after it.
With the caret inside `add(1, 2)` on a line that also contains the definition,
`F4` showed **`add(a: i32, b: i32)`** above the caret: the definition's
signature, not the call's arguments.

**Notepad++'s own chords are not available here.** `Ctrl+Space` is Windows'
input-language switch and `Alt+Escape` cycles windows; both are consumed by the
system before a winit window sees them, which is visible in the harness as
unrelated windows shuffling. A chord ending in `Shift+Enter` fares no better —
it reaches the editor as a plain `Enter` and inserts a newline. So the bindings
are ours: `Ctrl+Enter` and `F4`, both rebindable in the Shortcut Mapper.

## Bookmarks

**Search ▸ Bookmark** carries all ten of Notepad++'s bookmark commands: Toggle
(`Ctrl+F2`), Next (`F2`), Previous (`Shift+F2`), Clear All, Copy Bookmarked
Lines, Cut Bookmarked Lines, Paste to (Replace) Bookmarked Lines, Remove
Bookmarked Lines, Remove Non-Bookmarked Lines, Inverse Bookmarks.

A bookmark is a **line number in a set on the document**, drawn as a dot in the
gutter. The interesting part is not the dot, it is that line numbers move:

- **Marks follow edits.** Inserting a line shifts the marks below it; deleting a
  bookmarked line drops its mark. That machinery already existed for the Mark
  feature and bookmarks share it.
- **The bulk operations return the surviving marks**, not just the new text.
  `filter` hands back the set, so cutting forty bookmarked lines leaves you able
  to walk what is left. A line operation that silently loses your marks is the
  annoying kind.
- **Bookmarks and marks are separate sets**, as Notepad++ keeps them: "Mark All"
  does not destroy the bookmarks you set by hand.

The operations are pure functions over text and a set of line numbers
(`macpad_core::bookmarks`), which is what makes them testable: 14 tests there,
8 more at the `Document` level.

**One honest difference from Notepad++**: a bookmark line operation is one undo
step for the *text*, and the marks do not come back with it. Scintilla puts
markers in its undo record; our marks live beside the document, not inside it.
Cut forty lines, press Ctrl+Z, and the lines return without their dots.

Verified live: bookmarked lines in a four-line file, opened Search ▸ Bookmark,
chose Remove Non-Bookmarked Lines, saved — the file on disk went from
`alpha/beta/gamma/delta` (23 bytes) to just the bookmarked lines (6 bytes).

## The Search menu was hidden inside the Edit menu

**The top-level Search menu was not on the menu bar.** Its `menu_button` closure
was nested inside the Edit menu's closure, so Find, Replace, Find in Files, Mark
and the whole bookmark submenu were reachable only as a submenu of Edit. It
compiles, it runs, and the bar simply shows one fewer menu — which is exactly
why it survived many rounds: nothing failed, the menu bar was just short one
entry.

The same shape had hidden the Plugins menu. That one turned out to be correct:
it is inside `if !plugin_rows.is_empty()`, so with no plugins installed it
rightly does not appear.

Two lessons worth keeping:

- **A nested menu closure is a silent UI bug.** The compiler cannot see it and
  no test covers the menu bar's top level. A screenshot of the bar is the only
  check, and it is cheap: one image, read once.
- **SendKeys `^F2` is Ctrl+F then the digit 2**, not Ctrl+F2 — the modifier
  applies to one character. Function keys need a group: `^({F2})`. Every
  bookmark test before that was opening the Find dialog and typing "2" into it.

## Change history

**Search ▸ Change History**: Go to Next Change (`F6`), Go to Previous Change
(`Shift+F6`), Clear Change History. The margin carries a bar down its far edge —
**green** for a line you added, **yellow** for a line you modified, **red** at a
position where a line was deleted.

The model is a map from line number to what happened there
(`macpad_core::change_history`), kept beside the document. It is deliberately
coarse: added, modified, deleted at. That is what the margin shows and what
Go to Next Change walks. Anything finer needs a diff on every keystroke, and the
feature's job is a cheap answer to "where was I?".

Two decisions are worth writing down:

- **The kind is not derived from line counts.** Typing inside one line removes 0
  lines and adds 1, which by counts is indistinguishable from adding a line — so
  a plain insert would have painted every typed line green. `record_edit`
  classifies from the **text**: a newline in it means a line was added, none
  means the line was edited where it stood.
- **Every edit path goes through one function.** The document has eight places
  that record an undo step, and the first version of this hooked only
  `apply_transaction` — which is why the tests came up empty: `insert_text`
  mutates the rope and records undo itself. All eight now end at `commit`, which
  records the mark and the undo step together. Eight call sites that each
  remember to do two things is eight places to forget one.

**The honest gap, stated as a test**: undo restores the text and leaves the
marks where they are. Scintilla keeps markers in its undo buffer; ours live
beside the document. Cut forty lines, press Ctrl+Z, and the lines come back
without their marks. Same limit as bookmarks, same reason.

Verified live: added a line, typed in another, pressed `F6` — the caret jumped to
the added line, the status bar read `Jumped to the next change.`, and the yellow
bar was visible in the margin at that line.

**A label that lies**: the Edit menu shows "Delete Line  Ctrl+L", and `Ctrl+L` is
bound to Save All. The label and the binding disagree. That is a menu-audit item,
not a change-history one, and it is on the list.

## The five mark styles

**Search ▸ Style All Occurrences of Token / Style One Token / Jump Up / Jump
Down / Clear Style / Copy Styled Text**, each across five independent slots
(1st–5th), as Notepad++ lays them out.

This is a **different layer from the line marks**. A line mark says "a match was
on this line" and drives the margin. A mark style says "this text is
highlighted": it paints a tint over a character range, in one of five colours,
and the slots are independent — every function name in slot 1, every string
literal in slot 3, jumped between and cleared separately.

The engine is `macpad_core::mark_styles`:

- **Ranges are character offsets**, the unit the rope and the caret use. The
  tests slice through a `Vec<char>`, because slicing a `&str` with these offsets
  panics inside a multi-byte character — the same trap the URL scanner found.
- **Matching honours case and whole-word**, taken from the Find box, so
  "Style All" on `cat` does not light up `cats` when whole-word is on.
- **Ranges move with edits.** A range the edit *deleted text inside* is dropped;
  one an insertion merely touches is pushed along. That boundary rule was a
  real bug: the first version dropped a highlight when you typed at its start,
  which is the most common thing you do to a highlighted word.
- **The token comes from the selection, else the Find pattern, else the word
  under the caret** — in that order, so the command works with the Mark dialog
  open, closed, and neither.

**Verification.** 30 tests cover the engine and the document integration: style
all, style one, clear per slot, jump with wrapping, copy, and the shift rules.
Live: with the Find pattern set to `alpha`, Style All painted all four
occurrences across two lines and left `beta` and `gamma` alone — whole-word
matching doing its job — with the status bar reading "Styled every occurrence."

The first live attempt failed, and the reason is worth recording because it was
not the product: the app loads its user bindings from **`shortcuts.toml`**, and
the harness wrote `keymap.toml`. The app read nothing, silently, and the chord
did not fire. A config file whose name you have to remember is a trap for the
user too, which is why the Shortcut Mapper writes it.

## Read-only, all four ways

**Edit ▸ Read-Only on Current Document / Read-Only for All Documents / Clear
Read-Only for All Documents / Read-Only Attribute in Windows** — Notepad++'s
four, in its order.

The last one is the interesting one and it is **not the same feature** as the
first three. The editor's read-only flag stops *this program* from changing the
buffer. The file's read-only attribute is a Windows file attribute that stops
*every* program from writing the file. They can disagree, and a menu that offers
only one of them is offering half a feature. Toggling the attribute also moves
the editor flag to match, so the two do not contradict each other about a file
the user just locked. An unsaved buffer has no attribute to change, and says so.

Verified live: binding the command through the app's own Shortcut Mapper file
and pressing the chord took the file from `IsReadOnly = False` to
`IsReadOnly = True` on disk.

## Long menus now fit the window

The Edit, View and Search menus are all taller than the window at a normal size,
and egui let them run off the bottom — the last items were unreachable, with no
scrollbar and no way to see that anything was missing. The read-only group at
the foot of the Edit menu was hidden this way.

Menu bodies are now wrapped in a scroll area capped at the space left below the
menu bar, which is what a native menu bar does. Verified live: the Edit menu
opens inside the window and scrolls to its last item.

## The Search Results window and the Window menu

**Search Results window** (Find in Files). It was already a docked bottom panel
with clickable results that jump to the match; what was missing were
Notepad++'s controls on it, and they are there now: **Copy** the list, **Save to
file…**, **Clear**, and **2-line display** — the location on one row and the
whole matching line underneath, so a long line is not cut off at the panel edge.
Copy and Save write Notepad++'s own shape, `file:line:col  text`, one hit per
line, so a result list pasted anywhere reads the same as upstream's.

**Window menu**, in Notepad++'s position between Encoding and Settings:

- **Document List** — a docked panel of every open document, the active one
  highlighted, each row clickable to switch and each with a close button.
- **Sort By** — all ten of Notepad++'s orders: Name, Path, Type, Content Length
  and Modified Time, each ascending and descending.
- **Windows…** — the dialog listing every document with its path and size, and
  buttons to activate or close it.
- **Recent Window** — the most-recently-used list, every document that is not
  the active one.

Two things worth knowing about how this behaves:

**Sort By sorts the Document List, not the tab strip.** That is what Notepad++
does, and it is the right call: the tab order is where your hands are, and
reordering it under someone mid-edit is a trap.

**An unsaved buffer has no modified time.** The sort key is the file's
timestamp on disk, so a buffer that has never been saved has none — it sorts
last ascending, first descending. Notepad++ has the same blind spot; here it is
at least a type (`Option<SystemTime>`) rather than a silent zero.

The sort key lives in the core (`doc_sort_key`) with tests, not in the widget
code, because the interesting cases are the empty ones: no path, no extension,
no file on disk, a path with mixed case.

**A bug the live test caught.** The first version remapped the split panes'
`active` field through the sort permutation. `Pane::active` is an **index into
the pane's own `docs` list**, not a document id — `Pane::select` does
`docs.position(|d| d == doc)` — and the sort remaps the list's *values* without
reordering it, so the index was already correct. Remapping it jumped the user
from `Mid.txt` to `alpha.rs` on a sort. The screenshot caught it; the unit tests
would not have, because it is about the relationship between two containers.

## Export to PDF

**File ▸ Export to PDF…**, next to HTML and RTF. Like Notepad++ it opens only a
save dialog — the page is built from the current font size and theme, on A4,
with the syntax colours kept.

The writer is `macpad_core::pdf`, and it is hand-rolled on purpose: a PDF is a
plain-text object graph with a byte-offset table at the end, and the whole file
is under 3 KB for a screen of code. The parts that are easy to get wrong:

- **The cross-reference table is computed from the bytes as they are emitted**,
  not from the string. The header deliberately contains four non-ASCII bytes
  (the PDF spec asks for them so tools can tell a binary file from text), which
  makes the file invalid UTF-8 — so any offset measured on a string view of it
  is wrong. The tests read bytes for exactly this reason.
- **Text is written in WinAnsi, one byte per character.** The first version
  wrote UTF-8, so `é` went out as `C3 A9` and every reader showed `Ã©`.
  Characters outside Latin-1 become `?`, which is what a fixed-pitch code font
  can show anyway.
- **`\` must be doubled** inside a literal string: `\d` is an octal escape in
  PDF, so a lone backslash in source code silently corrupts the text after it.
- **Bold and italic pick `/F2` and `/F3`** (Courier-Bold, Courier-Oblique);
  Courier is one of the 14 fonts every reader must have, which is why the
  export embeds no font file and stays tiny.

Verified live: exporting a Rust file produced a 2,989-byte PDF whose `startxref`
offset points exactly at the `xref` keyword, with 8 objects, one page, the three
Courier fonts, and the source text present — split at token boundaries, because
`fn` and `main` are different colour runs and so are different `Tj` operators.

## Hide Lines

**View ▸ Hide Lines** (Alt+H, Notepad++'s own chord) and **Show All**.

Upstream's rule is the interesting part and it is copied exactly: the **first
and last line can never be hidden**. A document with nothing visible gives you
no anchor to click to get the rest back, so the range is pulled one line off
each edge, and if that leaves nothing, nothing is hidden. Upstream also refuses
documents with fewer than three lines.

Hiding is **independent of folding**. A line is hidden if the fold state hides
it *or* the user hid it, and Show All clears only the user's table — "Show All"
in the Hide Lines group has never meant "open every fold in the file". The
hidden lines keep their numbers: hiding line 3 leaves 1, 2, 4, 5 on screen,
because renumbering would make every "go to line 9" in your head wrong.

**A chord must not also type its own character.** The first live test of
Alt+H hid the line *and* inserted an `h` into the document. egui delivers
`Event::Key` and `Event::Text` for the same physical press, and the widget
handled them in two places: the key path matched the keymap and ran the command,
then the text path cheerfully inserted the character. The key path now marks
that a bound chord fired, and the text path drops the character that follows —
only when a modifier was held, so plain typing is untouched. Verified: the
document stays unmodified and the title bar keeps its clean name.

## Tab colours

**View ▸ Tab Colour ▸ Apply Color 1–5 / Remove Color**, Notepad++'s five.

The colour is stored on the **document**, not the view: it travels with the file
through the session, and a file split across two panes keeps one colour.

Upstream exposes these five as editable entries in the Style Configurator, so
the palette here is its defaults rather than a fixed set — the values are chosen
to read clearly on a dark tab strip and against each other. egui 0.32 gives a
`Ui` one painter, so the fill is laid over the tab at low alpha rather than
under the label's own visuals; the tab text stays fully readable, which is the
point of the feature.

## The File menu, matched to upstream

The File menu is now Notepad++'s, in its order: New, Open…, Open Containing
Folder ▸ (Explorer / cmd / PowerShell / Folder as Workspace), Open in Default
Viewer, Open Folder as Workspace…, Reload from Disk, Save, Save As…, **Save a
Copy As…**, Save All, **Rename…**, Close, Close All, **Close Multiple
Documents ▸** (the five variants), **Move to Recycle Bin**, ─, **Load
Session…**, **Save Session…**, ─, Print…, **Print Now**, ─, Export ▸ (HTML / RTF
/ PDF), ─, Exit.

Four of these are worth explaining rather than listing.

**Move to Recycle Bin is a shell operation, not a delete.** `SHFileOperationW`
with `FOF_ALLOWUNDO` is what puts a file in the recycle bin;
`std::fs::remove_file` would destroy the user's data while the menu said
something else. On a platform without the shell call the command **refuses**
rather than quietly doing the lesser thing. Verified live: the file left the
disk, the tab closed, and the recycle bin was queried through the shell
namespace — `macpad-recycle-me.txt` was **in the bin**, recoverable.

**Save a Copy As does not adopt the path.** The buffer goes to the new file and
you keep editing the original, with its modified flag intact. That is the whole
difference between this and Save As, and it is easy to get wrong in a way that
silently loses the user's place.

**Rename moves the file and every tab that points at it.** The buffer is not
written; the file on disk is renamed, and any document with the old path follows
it, so a file open in two panes does not leave one tab stranded. It refuses a
name that is already taken and a name that is empty.

**Close Multiple is a rule about position, so it lives in the core.** The five
variants — all but active, all but pinned, to the left, to the right, unchanged
— are `close_targets(which, pinned, modified, active)`, a pure function over
plain data with seven tests. The interesting cases are all edges: the active
document at position 0, nothing to the right of the last tab, a document that is
both pinned and unchanged. That last one is why the rules are independent:
"Close All but Pinned" respects the pin, "Close All Unchanged" does not, and a
saved pinned document is kept by one command and closed by the other.

**Print Now and Print… are the same path here, and the menu says so.** There is
no print dialog in the toolkit, so both render the document to HTML with its
colours and hand it to the operating system's print verb. Upstream separates
them; keeping both items keeps the layout, and the comment in the code records
that they are not two implementations.

**Pinned tabs and tab colours travel with the file.** Both are stored on the
document and persisted in the session, because they describe the file, not the
window showing it.

## Multi-select, the whole matrix

**Edit ▸ Multi-select All** and **Multi-select Next**, each with Notepad++'s four
variants — Ignore Case && Whole Word, Match Case Only, Match Whole Word Only,
Match Case && Whole Word — plus **Undo the Latest Added Multi-Select** and
**Skip Current && Go to Next Multi-select**.

The matrix is four commands, not ten. The payload is the pair of booleans
`(match case, whole word)`, and the four menu items in each submenu are its four
combinations — so the menu is the only place the matrix is spelled out, and the
core has one function that is tested in all four corners.

The token comes from the **selection, else the word under the caret, else the
Find pattern**, in that order.

Two rules that are easy to get wrong and are tested:

**Multi-select All does not put two carets on the word you are already on.** The
primary selection is skipped, so selecting the first `alpha` and running the
command gives five carets for five words, not six.

**"Undo the Latest Added Multi-Select" is not the document undo.** It removes a
caret. Pressing Ctrl+Z afterwards must still undo your typing, so the two are
separate operations and the menu says "Multi-Select" for a reason.

Verified live: with the caret on the first `alpha` of a line containing four of
them and one on the next line, the command selected all five at once — five
independent carets, `beta` and `gamma` untouched, status "4 more occurrences
selected."

## Show Wrap Symbol, indent guides, and what "synchronise" has to include

**View ▸ Show Wrap Symbol** (next to Show Indent Guide, as upstream lays them
out) puts a `↵` at the right edge of every row that **continues** onto the next.
The rule that matters is the negative one: the last row of a line gets no
symbol, and an unwrapped line gets none. A marker on every row would say
"everything wraps here", which is the opposite of the information.

**Show Indent Guide** was already drawn — vertical lines at each indentation
stop, in the widget.

**Synchronise Scrolling now copies the horizontal offset too.** It copied the
top line and the wrap row, which is the vertical half. Two panes of one file
side by side, one scrolled to column 0 and the other to column 200, are not
synchronised in any sense anyone means when they ask for that.

**Zoom is already synchronised, and the menu says so.** There is one font size
for the whole application, so the two panes of a split cannot be at different
zooms. Upstream's "Synchronize Across Views" exists because Scintilla keeps a
zoom per view; here the condition it guards cannot occur. Recorded rather than
implemented as a no-op toggle that appears to do something.

## Selection tools: in-between, redact, column mode, binary

Four Edit/Search features that share one thing: they are all about **what is
selected**, so they all live in the core as pure functions and are tested there.

**Search ▸ Select All In-between {} [] or ()** selects the contents of every
balanced pair. A stack, not a scan for the nearest close: `f(g(x), y)` has two
pairs and the outer one must not swallow the inner. The primary caret takes the
**smallest region it is inside**, so the selection you can see is the one you are
standing in, and the rest become extra carets. Unbalanced brackets contribute
nothing — a range with no end has no "in-between".

**Edit ▸ On Selection ▸ Redact Selection** replaces the selected text with block
characters, **one per character**, so the redaction keeps the shape of what it
hides — you can see that a secret was 12 characters without reading it. The Shift
variant uses the round block, as upstream's menu labels it. Every selection is
redacted, so hiding several secrets on one screen is one keystroke.

**Edit ▸ Begin/End Select in Column Mode** (upstream's position, right after
Select All) sets a column anchor at the caret; the arrow keys then extend a
rectangle, and pressing again ends it while keeping the selection.

**Edit ▸ Paste Special ▸ Copy / Cut / Paste Binary Content.** Upstream puts the
selection's raw bytes on the clipboard as `CF_TEXT`, which preserves NULs and
control characters a normal text copy would lose. Our buffer is text, so those
bytes cannot live in it and cannot travel as text without being mangled — the
honest equivalent is **hex**: lossless, and what people open this command to
*look at*. `from_hex` tolerates whitespace between pairs, so a dump copied out of
another tool pastes back.

Verified live, by state rather than by screenshot:

- In-between + redact, then **saved and read from disk**: `data = {one, two,
  three}` became `data = {███████████████}` — 15 characters selected, 15 blocks —
  and `secret 12345` on the next line was untouched, having no brackets.
- Copy Binary: selecting `abcd1234` and running it left **`6162636431323334`** on
  the clipboard, byte for byte.
- Paste Binary: `48 65 6C 6C 6F` on the clipboard inserted **`Hello`**, written to
  disk and read back.
- Column mode: the anchor was set, the arrows extended a rectangle across two
  lines, and the status bar said so.

## Fold levels 1 to 8

**View ▸ Fold Level 1–8, Unfold Level 1–8, Fold Current Level**, next to Fold All
and Unfold All, as upstream lays them out.

A level is the block's depth, so **level 1 folds everything and level 8 leaves
the shallow structure open**. The menu is 1-based and the level table is 0-based;
the conversion is one `saturating_sub(1)` in one place, which is the whole
interface between the two conventions.

Folding is independent of Hide Lines: a line is hidden if either source hides
it, and each command clears only its own table.

Verified live: on a three-deep nested block, Fold Level 1 collapsed the body,
drew the fold triangle on the header, kept the surviving lines numbered 1, 6, 7,
8, and left the file unmodified on disk.

## Always on Top, View in Browser, Clone to Other View

**View ▸ Always on Top** sets the window's real topmost style
(`WS_EX_TOPMOST`), not a look-alike. Verified by reading the extended window
style around the toggle: **0 → 1 → 0**.

**View ▸ View in Browser.** An HTML file opens directly — that is what the
command means for a web page. Anything else is wrapped in a page that shows the
text with its highlighting, because a browser will not render a `.rs` file as
anything but a download prompt.

**View ▸ Clone to Other View** sits beside Move to Other View. Move relocates the
tab; clone shows the same document in both panes, and splits the window if it is
not already split. It refuses to clone a document that is already in both,
because the second press would otherwise look like it did nothing.

One honest limitation: the two panes share one view state, so a cloned document
has one caret and one scroll position, not two. Upstream keeps per-view state
for a clone; that needs the view state to be keyed by pane as well as document,
which is a larger change than the command.

## The command line

`macpad [options] [files...]`, with Notepad++'s switches:

```
-n{line} / -L{line}   go to a line        -c{column}     go to a column
-p{x,y}               window position     -F{what}       find this string
-f{dir} [-r]          find in files       -l{language}   force this syntax
-s{session}           load a session      -ro            open read-only
-nosession            do not restore      -noPlugin      do not load plugins
-notabbar             no tab bar          -systemtray    start hidden
-multiInst            new instance        -help          print the usage
```

Parsing is a pure function over the argument list, in `app/src/cli.rs`, with
eleven tests — because the interesting cases are all parsing:

**`-L42` and `-lRust` are different switches that differ only by case**, as are
`-F` (find string) and `-f` (find in files). The name is matched
case-insensitively and the case of the first letter is kept for exactly these.

**A value may be glued to the switch (`-n42`) or be the next argument (`-n 42`).**
The value keeps its original case: search strings, languages and file names are
not case-insensitive, even though the switches are.

**Switch names are matched by longest known prefix.** Taking "the longest run of
letters" reads `-FMySecret` as a switch called `fmysecret`, `-smy.session.toml`
as `smy`, and `-ro` as `r` with an `o` glued on.

**An unrecognised switch is ignored, not opened as a file.** `-settingsDir` is a
real upstream switch we do not implement; treating it as a file name would open
nothing and say nothing.

**`-help` from a GUI app needs the console handle, and the constant is easy to
get wrong.** MacPad++ is a windows-subsystem app: it starts with no console, and
Rust caches the standard handles at startup, so `println!` goes nowhere. The fix
is to use a redirected stdout handle when there is one, otherwise attach to the
parent's console and write to the handle it hands back. The first version used
`0xFFFF_FFF1` for `STD_OUTPUT_HANDLE`; the real value is `-11` = `0xFFFF_FFF5`.
`GetStdHandle` returned an invalid handle, the code took its fallback branch, and
the usage silently appeared on stderr instead of stdout. Verified: 18 lines on
stdout, 0 on stderr.

Verified live: `macpad -n3 -c5 file.txt` opened with the caret at **Ln 3, Col 5**;
`macpad -ro file.txt` showed **Read Only** in the status bar.

## The right-click menu

Right-clicking the editor opens Notepad++'s context menu: Cut, Copy, Paste,
Select All, Duplicate Line, Delete Line, Move Line Up/Down, Begin/End Select in
Column Mode, Find, Replace, Paste from History.

Two decisions worth stating:

**Items that cannot apply are shown disabled, not hidden.** With no selection,
Cut and Copy are greyed rather than absent. A menu that changes shape under the
cursor makes the items below it move, and the thing you were aiming at is gone.
The same reasoning is why the menu carries the operations people reach for
mid-edit and not the whole menu bar.

**The menu is the widget's, not the OS's.** egui's `Response::context_menu` puts
it in the same layer system as the rest of the app, so it follows the theme, the
font and the scroll position, and it closes on Escape like every other popup.

Verified live: right-click opened the menu at the cursor with Cut and Copy
greyed out (no selection), and clicking Select All selected all 47 bytes.
Driving it needed a right button in the harness, which it did not have.

## Full screen, Post-It, Distraction Free

The three window states from upstream's View menu:

**Toggle Full Screen Mode (F11)** sends the real viewport full-screen command.
Verified by the window rectangle: **3440×1440 at 0,0**, the whole screen, with no
title bar.

**Post-It** puts the current document in a small floating window — resizable,
closable, titled with the file name. It is a window, not a second document, so
editing in it edits the same buffer the tab shows. That also means the two views
share one caret and one scroll position, which is a real difference from
upstream: making them independent needs view state keyed by window as well as by
document.

**Distraction Free Mode** hides the chrome and keeps the text: menu bar, tab
strip and status bar all go, and the text takes the full height. It composes with
full screen, which upstream treats the same way.

Verified live: Post-It opened as a floating window showing the document with its
gutter; Distraction Free removed all three chrome strips; F11 filled the screen
and the status bar said so.

## Checksums: MD5, SHA-1, SHA-256, SHA-512

Tools ▸ Checksum, with upstream's four algorithms and its three items each:
**Generate…**, **Generate from files…**, **Generate from selection into clipboard**.

**Generate…** opens a dialog with the text and its digest, updating as you type,
with a Copy button. It pre-fills from the selection, because that is usually why
you opened it. **Generate from files…** digests the bytes on disk, not the buffer —
that is the point of a checksum — and says so in the status bar.

The four algorithms are implemented in `crates/core/src/hash.rs`, not pulled from
a crate: the crates are not in the offline registry this project builds against,
and a hash is short, fully specified, and testable against published vectors.

Getting the constants right was the work, and the bugs were quiet:

**MD5's init vector had a typo.** `0x98ba_dcf` is `0x098badcf`, not `0x98badcfe`.
A Rust `_` separator turned a transcription error into a wrong constant that
looks plausible at a glance.

**SHA-512's H(0)3 ends in `f1`, not `f0`.** The RFC says `a54ff53a5f1d36f1`. One
nibble, and every SHA-512 digest was wrong at every input length.

**A self-check derived from the definition caught one bug and was itself
unreliable.** K[i] is the first 32 (64) bits of the fractional part of the cube
root of the i-th prime, so the tables can be recomputed. With `f64` that is
accurate for 32 bits and **not** for 64 — the derived value drifts by ~2^14. The
check is kept with a 48-bit comparison for SHA-512, which is the strongest claim
that derivation supports.

**The published vectors are the authority, and an independent implementation is
better than memory.** A cross-check test compares all four algorithms against
`System.Security.Cryptography` at 0, 1, 111, 112, 128 and 129 bytes — the sizes
that straddle a block boundary, where padding bugs live. The first expectations
for those were written from memory and several were wrong; they are now read from
the library.

Verified live: SHA-256 of the selection went to the clipboard as
`1cc0bc3f…`, which is exactly .NET's SHA-256 of `"hash me please\n"` (the
selection is 15 bytes: 14 characters and the newline). The MD5 dialog showed
`e355088e…` for the same text, again matching .NET.

## Summary, Text Direction, Monitoring (tail -f)

**View ▸ Summary...** lists what upstream lists: file, path, size on disk, lines,
non-empty lines, words, characters, characters without spaces, encoding,
end-of-line style, syntax, read-only. The counting is a pure function in
`crates/core/src/summary.rs` with seven tests, because the definitions are the
part worth pinning down: a word is a run of non-whitespace (so `a,b,c` is one
word), characters include spaces and line breaks, and the line count is the one
the editor shows — a document ending in a newline has a phantom last line, and a
summary that disagreed with the status bar would look like a bug.

**View ▸ Text Direction RTL / LTR** pushes the text block to the right edge. The
pad is one constant added to the widget's single `text_x` closure, so the caret,
the selection and click hit-testing all move with the drawing. Two honest limits:
the gutter stays on the left, and there is no bidi engine, so mixed Hebrew/Arabic
and Latin runs are laid out in logical order, right-aligned.

**View ▸ Monitoring (tail -f)** follows a growing file.

The reload is not implemented here, and that is the interesting part. The app
already had `watch_files`: every two seconds it re-reads an unmodified document
whose file changed on disk. That is what a tail needs, so monitoring does not
touch the disk at all — doing the same I/O twice would only race with the
existing watcher. What the flag adds is the part `tail -f` is named for: when the
buffer grows, the view follows to the end.

That needed a fix worth recording. Setting the view's top line did nothing,
because the widget scrolls to keep the **caret** visible, and a reload leaves the
caret at the start — so the view snapped back to the top. A tail has no caret
worth preserving, so the caret goes to the end with the text.

Verified live on a 60-line file: enabling monitoring, appending two lines from
outside, and the view showed line 62 `APPENDED TWO` at the top of the viewport
with the caret at **Ln 63** and the status bar reading 63 lines.

## Project Panels

**View ▸ Project Panel 1 / 2 / 3** opens the three panels upstream has, each
holding named projects, each project holding a list of files. Selecting a project
shows its files; double-clicking a file opens it. The buttons are New, Add Files,
Open Project, Rename, Remove File, Remove Project.

A project is a **selection, not a directory listing** — that is the whole point of
the feature, and it shapes the two rules the data model enforces: files keep the
order they were added in, and adding a file that is already listed does nothing,
because a duplicate would open a second tab for the same path.

The model is `crates/core/src/projects.rs`, with eleven tests covering the
ordering, the de-duplication, moving a file between projects and between panels,
name collisions (`Work` twice becomes `Work` and `Work 2`), and a `toml`
round-trip. The panels persist to `projects.toml` in the config folder.

One implementation note worth keeping: the panel draws from a **snapshot** of the
projects and writes back only the selections and the commands. The borrow of
`self.projects` cannot outlive the closure that draws the panel, and trying to
mutate the projects while iterating them is the shape that borrow checker refuses.

Verified live: the panel opened as a side panel, the editor pane shrank to make
room, a new project appeared selected with "No files. Press Add Files.", the
status bar confirmed, and `projects.toml` on disk contained the panel structure.

## Find characters in range

**Search ▸ Find characters in range...** takes two hex bounds and finds the next
character whose code point falls between them, inclusive — upstream's way of
hunting the control characters that got into a data file, or the non-ASCII in a
file that is supposed to be plain.

The search is by **code point**, not by appearance, and the offsets are character
offsets into the rope, not byte offsets. That distinction is the whole test suite:
`"abc\u{e9}def"` puts the match at character 3, and a byte-indexed search would
say 4.

Two decisions in the parser:

**A reversed pair is swapped, not rejected.** Typing `7f 20` to mean "between 0x20
and 0x7f" is an obvious thing to do, and refusing it would be pedantry.

**A bound parses as hex with or without the `0x` prefix** (`41`, `0x41`, `0041`),
and bounds above the last valid code point are rejected rather than clamped.

Find All selects the span from the first match to the last and reports the count,
which is the quickest way to see how much of a file is affected.

Verified live: bounds `80`–`FF` on a file containing `é` moved the caret to
Ln 1, Col 11 — the é's position — and the status bar read "Found é (U+00E9)."

## Import a style theme

**Settings ▸ Import style theme(s)...** reads one of Notepad++'s theme files:

```xml
<NotepadPlus>
  <GlobalStyles><Style name="Global Default" fgColor="C0C0C0" .../></GlobalStyles>
  <LexerStyles>
    <LexerType name="C++"><WordsStyle name="KEYWORDS" fgColor="569CD6" fontStyle="1"/></LexerType>
  </LexerStyles>
</NotepadPlus>
```

The parser is a small scanner in `crates/core/src/styletheme.rs`, not a general
XML library: the format is flat and the files are small, and the cases that matter
are all things a test can name. Twelve of them are, including the one a naive
scanner reliably gets wrong — **a `>` inside an attribute value must not end the
tag** (`fontName="A > B"`).

Two format details that are easy to get wrong:

**An absent colour means "leave what we have", not black.** Upstream omits an
attribute when it is the default, so `bgColor` missing has to parse as `None`. A
parser that defaulted it to black would turn every style without a background
black, which is the kind of bug that looks like the theme is broken rather than
like the parser is.

**The bit field is only written when the theme carries one.** A theme that sets
neither the bold nor the italic bit is not saying "not bold", it is saying
"leave it". So the flags are applied when set, never cleared.

The colours are `RRGGBB` with no `#`, and both attribute spellings are accepted:
`fgColor`/`bgColor` in newer files, `foreColor`/`backColor` in older ones.

**What the import does with the names.** Upstream names its styles the way its
lexers do — `KEYWORDS`, `COMMENTS`, `STRING` — and our themes are syntect themes
whose rules are named by scope selector: `keyword`, `comment`, `string.quoted`.
The import maps one to the other by the words the scope is built from, so a
theme's `STRING` lands on every string rule, including `string.quoted.double`.

**What is not claimed:** a style name with no scope counterpart is counted as
unmatched and reported in the status bar, not dropped silently. Silently dropping
it would make the import look more complete than it is.

Verified live: importing a theme with `KEYWORDS`, `COMMENTS`, `STRING` and a
deliberate `NO_SUCH_STYLE` reported **"9 style rules applied, 1 names had no
match."**

## Code pages, including the DOS ones

Encoding ▸ **Reload as code page** and **Open file as code page**, with
Notepad++'s 44 code pages in its 14 groups (Cyrillic, Central European, Chinese,
Greek, Hebrew, Japanese, Korean, Turkish, Western European, Baltic, Vietnamese,
and the rest).

encoding_rs implements the Windows and ISO pages and **none of the DOS ones** —
CP437, 850, 852, 855, 857, 858, 860, 861, 862, 863, 865, 737, 869 are all missing
from it. Upstream's menu lists them, so the tables live in
`crates/core/src/oem.rs`.

**The tables were generated, not transcribed.** They were dumped from .NET's
`System.Text.Encoding::GetEncoding(cp)` into Rust source. Transcribing 13 tables
of 128 characters by hand is the kind of task where errors are invisible, and the
round-trip test — every character in every table, encoded and decoded back — is
what proves the dump is faithful.

Two functions, and the difference between them is the point:

**`decode_text` sniffs.** Right for opening a file, where nothing is known.

**`decode_as` does not sniff.** Right for the menu, where the user has just said
what the file is. A menu choice that gets overridden by a guess is worse than no
menu.

Three bugs the live run caught that the tests had missed:

**The menu offered OEM 850 and the app said "this build cannot decode cp850".**
The OEM routing was in `decode_as`, but `TextEncoding::from_label` asked
encoding_rs, which does not know the label `cp850`, so the label never became an
encoding at all. Decoding support and label recognition have to agree, and only a
test on the label path catches the gap — the decode path was fine.

**A reload marked the document Modified.** Re-decoding the bytes that are already
on disk changes nothing to save: the buffer now matches the file. Both code page
paths call `mark_saved`.

**A test asserted `cp125` resolves.** It does not: encoding_rs spells that page
`windows-1252`. The test was wrong, not the code.

Verified live on a file whose bytes are `8E 6E 64 72 61 86 0A`: opened as
windows-1252 it reads `Žndra†`; reloaded as OEM 850 it reads **`Ändraå`**, the
status bar says "Reloaded as cp850", the encoding field reads **cp850**, and the
document stays **Saved**.

## Languages

The Language menu is **alphabetical, one submenu per letter**, as upstream's is:
A, B, C, D, E, G, H, J, L, M, N, O, P, R, S, T, W, X, Y. Each entry shows its
extensions, so `C++   cpp cc cp cxx c++ C h hpp hxx h++ inl ipp`.

There are **63** languages, from syntect's grammar set plus any user-defined
languages loaded from `userDefineLang.xml`. That is well past the dozen the
parity list asked for, and it includes the ones people reach for: C, C++, C#,
Java, JavaScript, Python, Ruby, PHP, Go, Rust, HTML, CSS, XML, YAML, JSON,
Markdown, LaTeX, SQL, Bash, Perl, Lua, OCaml, Haskell, Erlang, Scala, Tcl,
Diff, and Plain Text.

The grouping is the change, and it is a usability change rather than a count
change: a flat list of 63 names is a scroll-wheel workout, and the letter is what
people scan for. Upstream arrived at the same shape.

Verified live: the Language menu shows the letter submenus, and C opens to
C, C#, C++, Clojure, CSS with their extension lists.

## Preferences

Settings ▸ **Preferences...** opens a real dialog: Appearance (syntax theme,
interface theme), Editor (font size, tab width, line numbers, word wrap, current
line, indent guides, bracket matching), Behaviour (confirm close, restore session,
tray, close-to-tray, recent files), Plugins, and Language.

**Every control writes a setting the app already reads.** A preferences dialog
with rows that go nowhere is worse than no dialog, because it teaches people that
the settings do not matter — so nothing was added to it that the app ignores.

**The save is a snapshot comparison, not a flag.** The first version set a
`changed` flag in each control. The checkboxes did not set it, so toggling Word
wrap changed the editor, updated the screen, and **silently failed to save** —
settings.toml was never written. The live run caught it; no test did.

The dialog now snapshots the settings at the start of the frame and saves if they
differ at the end. That covers every control, including ones added later, and it
cannot be forgotten the way a flag can. `Settings` gained `PartialEq` for it.

Verified live: toggled Word wrap, confirmed `word_wrap = true` in settings.toml,
restarted the app, and the checkbox is still ticked with font size 14.0 and tab
width 4 intact.

## Print Preview

File ▸ **Print Preview...** shows the pages the printer will get: a white page
with real margins, the header `macpad-preview.txt  2026-11-27`, the line numbers,
and the footer `- 3 / 4 -`. A 91-line document reports **4 pages**, and the
preview scrolls through all of them.

Upstream's `$(FILE_NAME)`, `$(PAGE_NUMBER)`, `$(N)` and `$(DATE)` fields are
substituted by `fill_fields`. **A field we do not know expands to nothing rather
than to a guess** — the user sees the gap in the preview, which is their problem
to notice, instead of a value we invented. An unterminated `$(` is left as literal
text, because swallowing the rest of the line would silently eat what the user
typed.

The preview and the print output are built from the **same pagination**, so they
cannot disagree. If they could, the preview would be a lie.

**`today()` is Howard Hinnant's `civil_from_days`**, so the app does not gain a
date library for one string. The first version used the wrong epoch constant and
printed **year 57**. The test that caught it checks fixed days against dates read
from .NET — the epoch, the day before it, 1970-03-01, 2000-02-29 (a leap year,
divisible by 400) and 2100-02-28 (not a leap year, divisible by 100).

**A long menu was unreachable, and this item exposed it.** `menu_body` capped the
menu at the *screen* height, not the window's. On a 3440x1440 display a 759 px
window was given room for a ~1350 px menu: it ran past the bottom of the window
and its scroll bar landed off-screen, so every item below the fold — Print
Preview, Export, Exit — **could not be clicked at all**. The cap now asks the
popup for its own available height, and the menu scrolls.

Verified live by scrolling the File menu to Print Preview and opening it.

## Path and function completion

Word completion reads the buffer. Two of Notepad++'s completions read something
else, and the difference is the point: **the buffer does not know what is on
disk**, so completing a path from the words in the file is useless.

Edit ▸ **Path Completion** reads the directory the document lives in. A directory
comes back with its separator (`alpha_folder/`), so the next Tab walks one level
deeper instead of stalling.

Edit ▸ **Function Completion** reads a ctags `tags` file next to the document and
offers the function names.

**A path is not a word.** `complete::word_range` stops at `/` and `:`, which is
right for a word and wrong for a path: `src/main.r|s` has to be read as one token,
not as `main.r` with the directory forgotten. `path_word_range` widens the word
characters to include the separators a path is made of.

The ctags parser handles both kind forms — the long `kind:c` field and Exuberant
ctags' short form, where the letter is a **bare field** after the search pattern.
The first version only looked for a field starting with `;"` and so parsed every
short-form tag as having no kind.

Verified live: with `open alpha_` and a folder containing `alpha_file.txt`,
`alpha_folder/`, `beta.txt`, `notes.txt`, path completion offers **only the two
`alpha_` entries**, and Tab inserts `alpha_file.txt`. With a tags file defining
`calculate_sum`, `parse_line`, `calculate_total` (functions) and `Widget` (a
class), typing `calc` offers **`calculate_sum` and `calculate_total`** — the class
is excluded, and so is the function that does not match.

## The plugin verdict

Plugins ▸ **Plugin Compatibility...** reads a plugin DLL's PE import table and
says, **before it is loaded**, what MacPad++ can serve it.

A plugin that drives the editor through Scintilla messages will load, appear in
the menu, and then do nothing. Finding that out by clicking is a bad experience.
The import table knows it in advance, so the screen says it in advance.

**The fixture agreed with a broken reader.** The first version read the DLL name
from offset 0 of `IMAGE_IMPORT_DESCRIPTOR`. Name is at offset **12**; offset 0 is
OriginalFirstThunk. Every test passed — because the fixture was built to the same
wrong layout I had in mind when I wrote the reader. The reader failed on the first
real DLL I pointed it at.

So there is now a test that parses **a real plugin DLL from the upstream tree**
(`PowerEditor/Test/UrlDetection/plugins/LuaScript/LuaScript.dll`). A fixture I
write from my own reading of a spec can only ever confirm my reading.

Verified live on that DLL: **7 imported DLLs, 237 imported functions**, the
"Scintilla messages (SendMessage)" row marked as unavailable with the reason,
`user32.dll!SendMessageW` named, and the plain sentence *"This plugin sends 1
Scintilla messages. Those commands will not work in MacPad++."*

The reader is a small PE/COFF parser, not a linker: it handles PE32 and PE32+,
maps RVA to file offset through the section table, and skips ordinal imports
because they carry no name to reason about. A file that is not a PE returns
`None` rather than a partial guess, and a test cuts the fixture at every 64-byte
boundary to prove a truncated file cannot panic it.

## The native Scintilla surface

The plugin host has a limit that cannot be argued around: **a Notepad++ plugin
drives the editor by sending Scintilla messages to a Scintilla window**, and
MacPad++ draws its own text, so it has no such window. There is no shim that fixes
that. The answer is to build Scintilla.

`crates/scintilla` compiles **Scintilla and Lexilla from the unmodified upstream
sources** in this repository into a static library and links it in: 33 Scintilla
core files, 6 Win32 platform files, 12 lexlib files, **128 lexers**, and Lexilla
itself — 180 translation units, 31.86 MB of object code.

The C++ is not modified. It is a dependency, built from source, the same way the
upstream `makefile` builds it.

**The build script has to set up the compiler's environment itself.** `cl.exe`
found through `vswhere` has no `INCLUDE` and no `LIB` — those come from
`vcvars64.bat`, and a build script has no shell. The failure is `fatal error
C1034: cstdlib: no include path set` on all 180 files, which reads like a source
problem and is an environment problem. The script derives both from the compiler's
own path plus the newest installed Windows SDK. Two details cost a round each:
the VC root is **four** levels above `cl.exe` (`bin/Hostx64/x64/`), and the SDK's
**`winrt`** include directory is not optional — Scintilla's Win32 layer includes
`wrl.h`, which lives there.

**One file at a time, and both output streams captured.** A single command line
with 180 files runs past the Windows command-length limit. And MSVC writes its
diagnostics to **stdout**, not stderr: the first version printed an empty string
for every failure and reported "180 files failed" with nothing to act on.

`surface.rs` owns the Scintilla window and the bridge. **The rope stays the source
of truth** — the undo history, the search and the wrap engine all read the rope —
so the bridge copies in both directions and suppresses its own echo. Without that
guard, pushing text fires Scintilla's modify notification, the bridge reads it as a
plugin edit, sets the rope, which pushes again.

The crate is built and tested; it is not yet linked into the app, so the executable
is unchanged at 9.29 MB.

## The plugin host, end to end

The proof is a plugin MacPad++ writes itself. `crates/plugins/test-plugin` is a
`cdylib` that exports the two MSVC-decorated entry points Notepad++ looks for,
built into `macpad_test_plugin.dll` (100 KB). Drop it in
`%APPDATA%\MacPad++\plugins`, turn `load_plugins` on, and:

- the **Plugins** menu appears, with the plugin's name and its commands, read out
  of the `NbFuncItem` the handshake returned
- choosing a command runs the plugin's native code, and the status bar says
  **Plugin command ran**
- **Plugin Compatibility...** reads the same DLL's import table

The entry points are the decorated C++ names (`?setInfoCallback@@YAXU_NppPlugin_@@Z`
and `?getInfoCallback@@YAXPAUNbFuncItem_@@Z`), with the plain C names accepted as a
fallback, because that is what Notepad++ does and plugins are split between the two.

**Loading is off by default.** A plugin is arbitrary native code in the editor's
process; it can crash it. Notepad++ makes the same trade, and so does MacPad++,
behind a setting.

## The plugin compatibility matrix

`macpad --plugin-report DIR` walks a folder, reads every DLL's import table, and
prints a matrix. No plugin is loaded, so nothing can crash: a matrix that takes
down the build is not a matrix.

Run over the plugins in this repository:

```
DLL             verdict                                  dlls  functions  scintilla
Lua.dll         loads: no Scintilla dependency found       1       91       no
LuaScript.dll   partial: drives the editor through Scintilla  7    237      yes
```

CI runs it on every commit (`plugin_matrix` in `.github/workflows/macpad.yml`) and
publishes the TSV as an artifact. The point is that "which plugins work" is a
**measured** answer that changes when a plugin changes, not a claim in a README
that goes stale. The job also asserts that MacPad++'s own test plugin is present
and readable: if the host cannot be measured, the build fails.

**A double-dash switch was silently a file name.** The usage line advertised
`--plugin-report`, and it did not work: the parser stripped exactly one leading
dash, so `--plugin-report` matched no switch and fell through to the file list —
the editor opened a file called `--plugin-report` and said nothing. The fix had to
count the dashes, not assume one, because the glued value is sliced from the
original argument: assuming one made `--plugin-report C:\plugs` yield the value
`"t"`. `-L42` and `-FMySecret` keep working at either dash count.

## Reading the .rc file

`crates/core/src/rcfile.rs` parses a Windows `.rc` resource script.

The reason it exists is that **`Notepad_plus.rc` is the authority on parity**. When
the question is "does Notepad++ have this command, what is it called, and where in
the menu does it live", the answer is in that file, not in a screenshot. Most of
the parity work in this repository cited a line number from it.

It reads the top-level statements — `ICON`, `BITMAP`, `CURSOR`, `DIALOG`/`DIALOGEX`,
`MENU`, `ACCELERATOR`, `VERSIONINFO`, `TOOLBAR`, `RCDATA`, `STRINGTABLE` — with
their symbolic names and quoted values. It is not a resource compiler: it does not
evaluate the preprocessor and does not resolve numeric IDs, because the parity
questions are about names and labels.

Three details are what make it read the real file and not an idea of it:

**Comment stripping tracks quotes.** `IDI_JESUISCHARLIE ICON "..."` is commented
out in the real file and must not be reported as a resource; and a path containing
`//` must not be read as a comment.

**BEGIN/END nesting is tracked.** The lines inside a dialog are control definitions.
Reading them as resources would report a `PUSHBUTTON` as a top-level entry.

**A truncated file must not swallow the rest.** Builds get interrupted.

The test suite parses the **real** `Notepad_plus.rc` and asserts the application
icon `IDI_M30ICON` is found, at least 10 dialogs, and at least one menu — so the
reader is checked against the file it is for, not only against a sample I wrote.

## The surface, wired in

The Scintilla window is created on the **first frame**, and its handle goes into
`NppData` **before any plugin loads**. The order is the whole contract: a plugin
reads the handles during `setInfoCallback`, which the host calls at load, so
handles that arrive after the load are handles the plugin never sees.

The handle comes from `eframe::CreationContext`, which is the only place eframe
exposes the raw window handle — `egui::Context::os()` returns an enum describing
the platform, not the handle. So it is captured in `MacPadApp::new` and stored.

**Loading a plugin is unchanged and still works**: the Plugins menu, the commands,
and a command that runs. What changed is that the plugin is now handed a real
window in `_scintillaMainHandle` instead of a null pointer, so a plugin that sends
Scintilla messages gets an answer rather than undefined behaviour.

Verified live with the plugin installed and `load_plugins = true`: the Plugins menu
shows the plugin and its two commands, running one reports **Plugin command ran**,
and the app is stable at 9,305,088 bytes.

## The 32-bit build

`cargo build --release -p macpad-app --target i686-pc-windows-msvc` produces a
genuine 32-bit executable: **8.61 MB**, PE machine `0x14C` (i386), and it launches
and responds.

A 32-bit build is not a courtesy. Notepad++ ships one, and **a plugin is loaded
into the editor's process** — so a 32-bit plugin can only be hosted by a 32-bit
editor. Dropping the 32-bit build silently drops support for every 32-bit plugin.

CI builds it on every commit (`windows32` in `.github/workflows/macpad.yml`) and
**asserts the machine word**. A toolchain misconfiguration that produces an AMD64
image from an i686 invocation passes `cargo build` and fails that check, which is
the only reason the check exists.

## Languages: German, French, Simplified Chinese

Three complete locale files: `localization/de.json`, `fr.json`, `zh-CN.json` —
**674 strings each, the full English table**.

Set `language = "de"` (or `fr`, `zh-CN`) in settings and the whole interface
changes: menu bar, status bar, dialogs, tray text.

**A locale file that is 90% translated looks finished in a file list and is not.**
The generator, `tools/make_locale.ps1`, treats a missing key as an error and exits
non-zero, and writes the full gap list to a file — because console output gets
truncated, and a partial gap list means another round to learn what is left. It
also reports **orphan** keys: a translation whose key is misspelled is a string
that is never shown, which is invisible unless it is counted.

The German file started at 395 of 674. The generator found 168 orphan keys in it —
translations written against key names that had since been renamed, so they were
being silently dropped.

Verified live in all three: German shows *Datei, Bearbeiten, Suche, Werkzeuge,
Ansicht, Kodierung* and *Ze 1, Sp 1 · 1 Zeilen · Gespeichert*; French shows
*Fichier, Édition, Rechercher, Affichage, Encodage* and *Lg 1, Col 1 · Enregistré*;
Chinese shows *文件 编辑 搜索 工具 视图 编码* and *行 1，列 1 · 已保存*. Accents and
CJK glyphs survive the round trip through the JSON.

## Plural forms

A status line that says **"1 lines hidden"** is not a typo to fix once; it is a
shape that recurs everywhere a count is printed. The fix is in the strings.

`i18n` supports a plural marker: `{n?s}` emits `s` only when `n` is plural in the
current language. The suffix is **written by the translator, not derived**, because
it cannot be derived — English "line"/"lines" is `s` and "match"/"matches" is `es`;
German "Zeile"/"Zeilen" is `n` and "Datei"/"Dateien" is `en`; Chinese has no ending
at all and simply writes no marker.

The rule for *when* is per language: English and German pluralise on anything but 1,
French counts 0 as singular ("0 fichier"), Chinese never.

Each marker reads **its own** argument, so one string can carry two counts that
disagree: `{files} file{files?s}, {matches} match{matches?es}` renders
"1 file, 3 matches" correctly. No single plural flag can say that.

43 strings were converted, replacing the `line(s)` style hack that reads badly at
1 and at 2 alike. A test asserts the only surviving `(s)` is `theme.import_menu`,
which has no count.

**The German file was mojibake.** 149 of its strings were UTF-8 bytes that had been
read once as Windows-1252 and saved again, so `Öffnen…` was stored as `Ã–ffnenâ€¦`.
It parses, its keys are known, and it is unreadable on screen. `Ã` is not a German
letter, so a test now fails on its presence.

**And 69 keys were missing from all three locales.** The completeness check I had
was reading the English table with a regex that only matched single-line entries, so
it saw 674 of 743 keys and reported the locales as complete. They were not. The
check now counts in the direction that matters — every English key must be present
in every locale — and the generator refuses to write a locale when the English
table reads as empty, which is how three good files got overwritten with nothing.

## Menu chords are checked against the keymap

The Edit menu prints a shortcut from a **string literal**, and the key presses come
from a **table**. They are written in two places, so they drift, and four of them
had:

| Menu printed | The keymap bound |
|---|---|
| Find Previous `Shift+F3` | `Alt+F3` |
| Print `Ctrl+P` | nothing |
| Outdent `Shift+Tab` | nothing |
| Run Silently `Ctrl+Shift+F5` | nothing |

The first is the instructive one. The menu label was **right** and the binding was
wrong — and a test asserted `Alt+F3`, because the test and the binding were written
together. A test written from the implementation pins the bug in place and makes the
correct label look like the error. The chord is now `Shift+F3`, matching upstream's
default table (`VK_F3` with `isShift`).

`Run Silently` shows how the silent kind works. The table is a `HashMap` keyed on
the chord, so inserting a chord twice **evicts the first entry**. `Ctrl+F5` was
taken by Insert Date/Time, so Run Silently moved to `Ctrl+Shift+F5` — which the
same table had *also* taken. The second insert destroyed the first, leaving Run
Silently with no binding while the menu kept advertising one. It is on `Ctrl+Alt+F5`,
free in both tables.

Move Line Up/Down are on `Ctrl+Shift+Up`/`Ctrl+Shift+Down`, upstream's chords; the
split-view commands print no chord, because upstream gives them none (`VK_NULL`) and
a label promising a key nothing answers is worse than no label.

`every_shortcut_the_menus_print_is_a_real_binding` reads `app.rs` as text and
compares every chord the menus print against the table, so this cannot drift again.
Two exemptions are written down: `Indent` prints `Tab`, which is the editor's own
key and not a rebindable chord, and the font-size chords are the same keys under
two spellings (`Ctrl+=` on the table, `Ctrl++` on a keycap).

Verified live: the Edit menu prints `Ctrl+Shift+Up` for Move Line Up, and pressing
it moves the line.

## The app icon

MacPad++ shipped **no icon at all** — not on Windows, not on macOS. The macOS
packaging script looked for `installer/MacPad.icns` behind an `if [ -f ]` guard,
the file had never existed, and the build carried on and produced a bundle that
built, signed and mounted perfectly while showing a blank generic tile in the
volume, the Dock and Finder.

The mark is a rounded slate-to-indigo tile, a white page with a folded corner and
text lines, and a bright `++`.

**It is drawn at each size, not scaled down from one master.** A 16 px icon is a
different drawing: at that size a folded corner and four thin text lines turn to
mud, so the fold disappears below 64 px and the lines drop to two below 48.

Three files, for three consumers:

| File | For | Built by |
|---|---|---|
| `assets/macpad.icns` | the `.app` bundle: Finder, Dock, the volume | `tools/make_icon_files.ps1` |
| `assets/macpad.ico` | the installer, Add/Remove Programs, shortcuts | `tools/make_icon_files.ps1` |
| `app/images/macpad_window.bin` | the title bar and taskbar | `tools/make_window_icon.ps1` |

The window icon is a separate raw RGBA8 image because the window manager takes
pixels, not a resource: `eframe`'s `with_icon` wants RGBA bytes. GDI hands back
BGRA with **premultiplied** alpha, so feeding its buffer straight in gives an icon
with red and blue swapped and dark fringes at the faded corners; the swap and the
un-premultiply are both required.

The `.ico` is embedded in `macpad.exe` by `app/build.rs`, which compiles a
one-line `.rc` with the Windows SDK's `rc.exe`. It skips with a warning when
`rc.exe` is absent: a missing icon is cosmetic, and should not break a
contributor's build.

**Both formats are checked by an independent reader**, `tools/verify_icons.ps1`,
written to the published layout and not to the writer. That is the point: a writer
and a reader written together agree with each other even when both are wrong — the
same trap that let a PE import reader pass every test against a fixture built to
its own wrong offsets. The reader immediately caught a real defect: ICO directory
entries are 16 bytes, and the writer had used 20, which put every image offset
inside the directory. The file was a valid length, and no icon viewer on this
machine was available to say so.

CI asserts the icon is present in the bundle (`CFBundleIconFile` in the plist, the
`.icns` in Resources) and **asks the shell to extract the icon from the installed
exe** — a binary with no icon resource returns the generic application image, so
that check fails on a real regression rather than on a missing file.

## Is the translation complete? The audit that answers it

"Have we translated everything from Notepad++?" is not answerable from memory, so
it is answered from the file that is the authority. `tools/audit_parity.ps1` walks
the menu resource in `Notepad_plus.rc` — 581 `MENUITEM` lines, 481 distinct command
ids — keeps the `POPUP` nesting so each item is reported with the menu it lives in,
and matches each against the commands MacPad++ implements.

Matching is on the **command id, not the label**. Labels are translated, reworded
and abbreviated; matching on them would report a gap at every place we worded
something better.

The first run reported 519 gaps. Almost all were the audit's own name-mapping
misses — `IDM_EDIT_DUP_LINE` is our `DuplicateLine`, and the line operations live
in a separate table (`linecommands::COMMANDS`) that the audit was not reading.
Five were real, and all five are now implemented:

| Command | Upstream id |
|---|---|
| EOL to Space | `IDM_EDIT_EOL2WS` |
| TAB to Space | `IDM_EDIT_TAB2SW` |
| Space to TAB (All) | `IDM_EDIT_SW2TAB_ALL` |
| Space to TAB (Leading) | `IDM_EDIT_SW2TAB_LEADING` |
| Function Parameters Next / Previous Hint | `IDM_EDIT_FUNCCALLTIP_NEXT` / `_PREVIOUS` |

**The audit also found a command that was wrong, not missing.** `IDM_EDIT_TRIMALL`
is labelled "Trim both and EOL to Space" in the resource script. MacPad++ labelled
it "Trim All Space" and implemented that: it deleted every space in the text, so
`let x = 1` became `letx=1`. The label in the resource script is the authority on
what a command is, and it names both halves — trim each line, then join with
spaces. It is now `trim_both_and_eol_to_space`.

Two design notes from the new commands:

**A tab is not `width` spaces.** It advances to the next multiple of `width`, so a
tab after three characters at width 4 is one space. Expanding to a fixed count
reflows the text, which is the opposite of what "TAB to Space" is for. The tab
operations take the document's tab width, which is why `Op` grew a `TabWidth`
variant.

**A call tip has to be a list to be cycled.** `signature` returned the first match
and stopped — right for one hint, useless for three overloads. `signatures`
returns them all, definitions ahead of call sites, because a call site repeats the
arguments the caller typed, not the parameters the function declares. The cycling
command rebuilds the list from the document on every press: the caret may have
moved to a different call between two presses, and a cached list would cycle the
wrong function.

The audit is a **candidate generator, not a verdict** — it over-reports, because
upstream's ids and our names are different words for the same thing. Every item it
flags has to be checked by hand, which is what found the five real gaps among 519.

Not translated on purpose: Notepad++'s updater, its proxy settings, its forum,
home page, project page, online manual and debug-info dialog. Those are about
Notepad++ the product, not about being a text editor.

## Size

Space was one reason for the rewrite, so the numbers are measured, not estimated.

| | before | after |
|---|---|---|
| `macpad.exe` | 8,193,024 | **7,828,480** |
| installed footprint (exe + dictionaries + docs) | 8,281,046 | **7,926,407 (7.6 MB)** |
| portable zip | 4,073,512 | **3,963,186** |
| NSIS installer | 3,230,718 | **3,187,779 (3.0 MB)** |
| keystroke on a 200k-line file | 0.236 ms | 0.247 ms |
| Find Next | 0.026 ms | 0.028 ms |

Notepad++ installs about 20 MB and ships a ~4.7 MB installer, so MacPad++ is
**38% of the installed size and 68% of the installer**. The "after" column
already includes the 35 Edit-menu operations and chrono (+148 KB), which came
after the profile work.

What got there: `lto = "fat"` (from `thin`) and `debug = 0` in the release
profile, and listing eframe's features explicitly instead of taking its
defaults. `debug = 0` also stops cargo emitting a 3.5 MB `.pdb` on every
release build.

What was measured and **rejected**, because a smaller binary that types slower
is not the trade an editor should make:

- `opt-level = "s"`: 1,345,024 bytes smaller, but 0.377 ms per keystroke
  against 0.247 ms — 53% slower typing.
- dropping `accesskit`: 132,096 bytes, and that is the screen-reader bridge.
  Kept.
- The `image`/`png`/`zune-jpeg` crates in `Cargo.lock` are **not** in the
  binary: they are a dev-dependency of `tray-icon`. Checking that is worth
  recording, because "trim the image decoders" looks like an obvious win and is
  not one.

`target/` is build scratch, not a deliverable, and is gitignored: after 30
rounds of rebuilds it had reached 6,678 MB (4,947 MB debug, 1,495 MB release,
236 MB for the Apple target check), largely `.pdb` files. `cargo clean`
reclaims all of it.

## macOS: what is proven where

The `.dmg` is the one artifact this machine cannot produce, so it is worth being
precise about what has been checked and what only a runner can answer.

Proven locally: `cargo check --target aarch64-apple-darwin --workspace` passes,
which type-checks the `#[cfg]` paths the macOS build takes, not just the shared
code. `MACPAD_STUB=1 ./tools/package-macos.sh` assembles the real bundle layout
and `Info.plist` and stages the disk image, skipping only `lipo`, `codesign` and
`hdiutil`; the file assertions from the CI bundle-verification step were run
against that output and pass.

Proven by inspection: the Apple dependency graph is 187 packages with **no C
toolchain dependency anywhere** — no `cc`, `cmake`, `pkg-config`, `bindgen`,
`ring`, `openssl-sys` or compression sys-crates — and **no third-party build
script pulling in dependencies**. What links against system frameworks is the
usual egui set: `objc2`, `objc-sys`, `core-foundation-sys`, `core-graphics`,
`cgl`, `glutin`, `winit`, and `muda` under `tray-icon`. That is the dependency
shape a `macos-14` runner builds routinely.

Only the runner can answer: that the two targets link, that `lipo` produces a
universal binary, that the ad-hoc signature verifies, and that the image mounts.
The job now checks each of those and fails if one is missing, rather than
uploading an artifact that is merely present.

Keyboard: `Cmd` is treated as `Ctrl` throughout, in the built-in chords and in
user bindings saved as `Ctrl+…`, so the shortcuts work on a Mac keyboard. The
native application menu is the minimal one `winit` installs (Quit ⌘Q and the
standard app items); eframe 0.32 exposes no API to extend it, and the app's own
commands live in the in-window menu bar.

## Localization

The UI strings live in one key table (`app/src/i18n.rs`) with English built in.
A locale file translates any subset of it and missing keys fall back to
English, so a partial dictionary is always usable:

```json
{ "lang": "de", "strings": { "menu.file": "Datei", "file.save": "Speichern" } }
```

Dictionaries are looked up in `<config>/MacPad++/localization`, in a
`localization` folder next to the executable (the Windows zip and NSIS
installer and the macOS bundle all ship one; on macOS that is
`Contents/Resources/localization`), and in `macpad/localization` during
development. Pick the language under **Settings ▸ Language**; it is stored in
`settings.toml` as `language = "de"`.

`localization/` ships German, French and Simplified Chinese, each covering every
key in the table (255 today), so no part of the UI falls back to English
mid-sentence. A test scans the sources for every key the UI asks for and fails
if the English table lacks it, which is what keeps the three dictionaries and
the app from drifting apart.

**CJK needs a font.** egui's bundled face covers Latin only, so the language
menu's own entry for Simplified Chinese rendered as `□□□□`, and choosing it
would have boxed the whole UI. At startup the app loads the platform's CJK face
as a fallback — Microsoft YaHei on Windows, PingFang or Hiragino Sans GB on
macOS, Noto Sans CJK on Linux — and skips quietly where none exists. A `.ttc`
is a collection, so it is loaded with a face index; egui 0.32 exposes that as
the plain `FontData::index` field. Verified: the Chinese UI renders 文件 编辑
视图 语言 编码 设置 帮助 and `行 10, 列 1 … 已保存`, and German renders the
whole Encoding menu and `Symbol im Infobereich bereit`.

`tools/add-strings.ps1` appends `key<TAB>value` lines to a dictionary and
validates that the result parses; `tools/{de,fr,zh}-new.tsv` are the strings it
added. Values use typographic quotes, so no JSON escaping is needed. A test scans the
UI sources for every `i18n::t("...")` key and fails if the English table lacks
it, and validates every shipped dictionary, so a typo in a key is a build
failure rather than a blank menu.

## User-defined languages

MacPad++ reads Notepad++'s `userDefineLang.xml` and highlights those languages
with its own tokenizer, so a language defined for Notepad++ works unchanged.
Files are looked for in, in order:

- `<config>/MacPad++/userDefineLang.xml`
- `<config>/Notepad++/userDefineLang.xml` — a real Notepad++ installation
- `macpad/udl/userDefineLang.xml` — the source tree, for development

The supported subset is what carries most of the weight: `name`, `ext`,
keyword lists `0`..`7` (list 0 is the instruction list), the comment slots
`00` line, `01`/`02` block open/close and `03`..`06` two string pairs,
`caseIgnored`, and the style colours for default, comments, numbers,
instructions, operators, strings and the keyword lists. Block-comment state
carries across lines, and a user language that claims an extension wins over a
built-in grammar. `udl/userDefineLang.xml` ships a "Widget" example, with
`udl/demo.wg` to open.

## Keyboard shortcuts

**Settings ▸ Shortcut Mapper** lists every command with its accelerator. Click
`Set`, press the keys you want, and the binding is live immediately and written
to `<config>/MacPad++/shortcuts.toml`. `Clear` unbinds a command, `Reset all to
defaults` starts over.

The file records only what differs from the built-in defaults, including
unbinds, which are written as an empty command so a cleared default stays
cleared:

Bare function keys answer whatever has focus, so F3 in the Find field searches
again — a text field swallows them, and before this they did nothing there.
Chords with Ctrl stay with the focused widget, because those edit text: Ctrl+Z
in a field undoes the field, not the document. The editor and this global path
consult the same map, and a command the editor already took is not queued
twice, so one F3 is one match. Esc closes the Find and Replace panels.

```toml
[[shortcut]]
key = "F8"
command = "select_all"

[[shortcut]]
key = "Ctrl+A"
command = ""
```

A command can carry more than one accelerator (the defaults give Redo both
`Ctrl+Y` and `Ctrl+Shift+Z`) and the mapper shows them all. Binding a chord
moves the command off its old one, and if the chord already belonged to another
command that command is left unbound and the mapper says so. A cleared built-in
chord swallows the key: `Ctrl+S` that does nothing beats `Ctrl+S` that moves
the caret.

## Plugins (best effort)

MacPad++ loads Notepad++'s C-ABI plugin DLLs. The host resolves the
MSVC-decorated entry points a real plugin exports
(`?setInfoCallback@@YAXU_NppPlugin_@@Z`, `?getInfoCallback@@YAXPAUNbFuncItem_@@Z`,
falling back to the plain C names), calls `setInfoCallback(NppData)` with the
window handles, then `getInfoCallback(NbFuncItem*)` to read the plugin's name
and command table, and puts the commands in a **Plugins** menu.

What works: a plugin whose commands do their work inside the DLL — text
conversion, dialogs of its own, file tools. What cannot work: a plugin that
drives the editor through Scintilla messages, because MacPad++ draws its own
text and has no Scintilla window to message. Those commands are listed and
marked "needs Scintilla", never invoked. Only the 64-bit ABI is implemented.

Plugin loading is off by default — switch it on under **Settings**, and put the
DLLs in `<config>/MacPad++/plugins`.

`crates/plugins/test-plugin` is a plugin built to the same ABI, and
`tools/test-plugins.ps1` builds it and runs the host against it:

```sh
powershell -ExecutionPolicy Bypass -File tools\test-plugins.ps1
```

## Large documents

`crates/core/tests/perf.rs` measures the paths a big file exercises. Run it with:

```sh
cargo test -p macpad-core --release --test perf -- --ignored --nocapture
```

On a 200 000-line / 4.1 MB document, release build, one machine:

| Operation | Time |
| --- | --- |
| Open and build the rope | 3 ms |
| One keystroke (edit, line index, caret math) | 0.24 ms |
| Count a literal over the whole document | 17 ms |
| Count a regex over the whole document | 24 ms |
| Read every line once (a full scroll) | 316 ms |
| Save / load round trip | 12 / 13 ms |

The same app, opening a 10.5 MiB / 516 482-line file: window painted in
**407 ms**, jump to the last line and typing at it work, with the modified flag
and highlighting intact.

Three things were found and fixed to get there. `Matcher::find_all` rebuilt the
character view of the whole document once per match, so counting a common word
cost 183 seconds; it is now a single pass at 17 ms. Case-insensitive literal
matching allocated two lowercase `String`s per position; it compares
character by character with an ASCII fast path. `Rope::locate` walked every
chunk and decoded it to count characters, making each line read O(document) —
a full scroll cost 11.3 seconds; chunk lengths are now prefix-summed and
binary-searched, and the line index is patched in place on edit instead of
rebuilt, which took a keystroke from 2.6 ms to 0.24 ms.

`rope.rs` has a property test that applies 3 000 pseudo-random inserts and
deletions and compares the incrementally patched line index against a
from-scratch rebuild after every step.

## Replace

`Ctrl+H`. In Regular expression mode the replacement template supports `$1`
groups, and the panel says so. Replace All is **one undo step**: three
replacements from `(\w+) (\w+)` to `$2 $1` turned `alpha one / beta two / gamma
three` into `one alpha / two beta / three gamma`, the status read "Replaced 3
occurrence(s)", and a single Ctrl+Z put all three lines back.

## Find in Files

`Ctrl+Shift+F` opens the panel with the active file's folder already filled in.
A scan runs on a worker thread and reports progress as it goes — `4 match(es)
in 4 file(s), 5 ms` — and the results panel lists `file:line:col` with the
matching line. Clicking a row opens that file, in a new tab if it is not open,
and selects the match: `Ln 4, Col 27 | Sel 23` for a hit reported at `4:4`.

## Find

Find Next walks the rope from the caret, a line at a time, so a nearby match
costs the text between the caret and that match — 0.026 ms per press on a
200 000-line document, against ~10 ms when the search copied the whole file
first. The walk is bounded to 2 000 lines: when it runs out, the exact
whole-document search takes over, so a term that is far away or absent costs
about 14 ms rather than the 150 ms a full rope walk would. Patterns that can
span a newline — a literal `\n`, `(?s)`, `\s`, a character class, ". matches
newline" — skip the walk and go straight to the exact search. The two paths are
compared offset by offset in the tests, on documents on both sides of the
2 000-line boundary.

Enter in the Find field repeats the search and keeps the field focused, so
pressing Enter again steps to the next match.

## Theme

Not egui's stock look. The dark theme is layered — canvas `#0b0b0d`, panels
`#151518`, dialogs `#1c1c21` with a visible stroke — so surfaces read as being
above one another, and one accent (`#2f7df6`) carries selection, the active tab,
the focused field, the checked box and the active mode chip. Widgets get a 6 px
corner radius, windows 10, menus 8, and the spacing is a little more generous
than egui's default. The light theme is the same layering in reverse.

The **code colours follow the UI theme**: a dark UI gets `base16-ocean.dark`, a
light UI gets `base16-ocean.light`. Pairing a dark code theme with a light
canvas leaves the text a washed-out grey, which is what the first cut did.
Switching themes drops the highlight caches, since they are keyed on the text
and not on the theme.

Settings ▸ Theme switches live, and the choice persists.

## Clipboard

Ctrl+C, Ctrl+X and Ctrl+V cross to the **system** clipboard in both directions,
verified against it: selecting all and copying leaves the document text on the
OS clipboard, text placed there by another program pastes in, Ctrl+X empties
the document and fills the clipboard, and one Ctrl+Z puts it all back.

The reason this is worth writing down: egui-winit intercepts those three
combinations and pushes `Event::Copy`, `Event::Cut` and `Event::Paste(text)`
instead of a key event, then returns. A widget that only matches `Event::Key`
never sees them, so copy, cut and paste worked from the Edit menu and were dead
from the keyboard — while Ctrl+Z, Ctrl+A and the rest, which egui does not
intercept, worked fine. The asymmetry is the tell.

## Clicking and dropping

A single click places the caret, a **double click selects the word** under it,
a triple click selects the line. The word rule is the core's `select_word_at`,
which has existed for a while — the widget simply never called it on the second
click, so a double click did exactly what a single one did. The classification
is a small pure function (`click_generation`) with its own tests, because a
real triple click cannot be synthesised reliably: Windows folds rapid clicks
into double-click messages, so the harness can prove the double and the unit
test proves the rest.

**Files dropped on the window open in tabs**, as they do in Notepad++. winit
reports a pending drop on every frame, so the list is cleared after handling —
without that a single drop would reopen the file each frame.

## Closing with unsaved work

The window's X no longer throws work away. Closing with modified documents
cancels the close and asks — **Save all / Don't save / Cancel** — naming how
many buffers are dirty. Save all writes them and exits only if every one
reached disk; a failed save leaves the document modified and the app open.
Cancel returns to editing. File ▸ Exit goes through the same prompt, so the two
paths behave alike instead of one nagging in the status bar.

Both this and the tab-close prompt shared a bug worth naming: the modal's
fall-through arm cleared the "ask me" flag on the frame the dialog appeared, so
the prompt flashed once and the action went ahead unanswered. The flag is now
cleared only when the user answers. A modal queued by a command also needs a
repaint, because the command dispatch runs after the modal pass in the same
frame.

## Files changed by someone else

The app notices when a file it has open is written by another program. Each
document records the size and modification time of the bytes it read or wrote;
every two seconds the watcher stats the file and compares.

- **Buffer with no edits of its own** — it takes the new bytes, re-detects the
  language, drops the style cache, and the status bar says
  `Reloaded 1 file(s) changed on disk`. Nothing is asked, because nothing is
  lost.
- **Buffer with unsaved edits** — a modal asks per file: *Reload* takes the disk
  content, *Keep my edits* keeps the buffer and records the file's current
  state as seen, so the prompt does not return every two seconds — only when
  the disk moves again.

A file that has gone missing counts as changed, so you hear about it then
rather than on save. An equal-length write is caught by the modification time,
not the size. **File ▸ Reload from Disk** does it by hand; on a dirty buffer it
goes through the same prompt rather than discarding edits on a menu click.

## Status

Working, with tests and a running window to prove it:

- Rope with chunked storage, character offsets, cached line index.
- Undo/redo with typing-burst coalescing and a Scintilla-style save point, so
  undoing back to the saved state clears the modified flag.
- Open, save, save as, save all, close with an unsaved-changes prompt, recent
  files, multiple tabs, files on the command line.
- Encodings: UTF-8, UTF-8 BOM, UTF-16 LE/BE (with and without BOM), ANSI
  code pages via `encoding_rs`; EOL styles LF/CRLF/CR. Converting to an ANSI
  code page follows the WHATWG Encoding Standard, which `encoding_rs`
  implements: a character the code page cannot represent is written as an XML
  numeric character reference, so `☃` becomes `&#9731;` rather than the `?`
  Notepad++ writes. The bytes are the standard's, and the file reads back with
  the character visible.
- Editor widget: caret, selection, click / drag / double-click / triple-click,
  word and line motion, page up/down, Home/End, Tab and Shift+Tab block
  indent/outdent, Enter with auto-indent, Ctrl+D duplicate line, Ctrl+L delete
  line, Alt+Up/Down move line, bookmarks, line-number gutter, scrollbars.
- Menus (File, Edit, View, Language, Encoding, Settings, ?), status bar with
  Ln/Col/selection/line count/EOL/encoding/language/size/modified, dark and
  light themes (see Theme above), settings persisted as TOML.
- Syntax highlighting: syntect's Sublime grammars on a pure-Rust regex engine
  (no onig, no C), detected from the file extension and then the first line,
  with a Language menu listing every grammar and Auto-detect. The scope stack
  flows line to line, so multi-line comments colour correctly. Documents up to
  1,200 lines are highlighted inline; bigger ones are highlighted on a worker
  thread while the previous styles stay on screen; above 20,000 lines or 4 MiB
  highlighting turns off, as Notepad++ does.
- Search engine: literal, extended (`\n`, `\t`, ...) and regex with
  look-around, case sensitivity, whole word, replace with `$1` groups,
  find in files with masks, recursion, gitignore-aware walking, streamed results.
- Find / Replace / Find in Files dialogs: `Ctrl+F`, `Ctrl+H`, `Ctrl+Shift+F`,
  `F3` / `Shift+F3`, Count, Wrap around, `. matches newline`, search history,
  pattern pre-filled from the selection, and a results panel where clicking a
  row opens that file, scrolls to the line and selects the match.
- Find in files excludes build output by default (`target;node_modules;.git;
  build;out;dist`), and the exclude field accepts both plain directory names
  and `*.log` style globs.
- User-defined languages: Notepad++'s `userDefineLang.xml` is parsed and
  highlighted by a tokenizer of its own — keywords per list, operators by
  longest match, line and block comments, string pairs, per-class colours.
- Localization: English built in, JSON dictionaries with per-key fallback,
  Settings ▸ Language picker, persisted in `settings.toml`. German, French and
  Simplified Chinese ship in `localization/` and travel with the packaged app.
- Split view: **View ▸ Split into Two Views** (`Ctrl+Shift+Right`) or **Split
  Stacked** (`Ctrl+Shift+Down`) puts a second pane beside the first, with a
  draggable divider. Each pane has its own tab strip; **Move to Other View**
  (`Ctrl+Alt+Right`) sends the current file across, **Switch Pane**
  (`Ctrl+Tab`) moves the keyboard, and **Close Other View** merges the panes
  back. The layout is saved with the session and comes back on restart.
- Session restore: the open tabs, caret, scroll position, encoding, EOL,
  read-only flag, bookmarks, grammar and pane layout are written to
  `session.toml` on exit and on a timer, and reopened at startup. Buffers with
  unsaved changes are stored as text and come back marked modified, so a crash
  loses at most one autosave interval; files that no longer exist are skipped.

- Word wrap: a long line is drawn as several visual rows, and the caret,
  clicks, `Home`/`End` and the arrow keys all work a row at a time. The model is
  `app/src/wrap.rs`, which has no UI in it and degenerates to one row per line
  when wrap is off, so the unwrapped path is unchanged. Verified in the app on a
  584-character line: it renders as five rows with the gutter numbered once, a
  click on the fourth row reports `Ln 3, Col 420`, `End` moves to the end of
  that row (`Col 517`) rather than the end of the line, and with wrap off the
  same line is one clipped row with a horizontal scrollbar.
- Large files: the status bar reports the grammar, encoding, EOL, size and
  modified state, and says when highlighting was switched off for size. It
  reads the rope's character count rather than materialising the document, so
  it costs nothing per frame.
- Shortcut mapper: Settings ▸ Shortcut Mapper, with the bindings in
  `app/src/keymap.rs` and `<config>/MacPad++/shortcuts.toml`. Verified in the
  running app: binding Select All to `F8` (and unbinding `Ctrl+A`) selected the
  whole 303-line document on the next press, and the file recorded both the new
  chord and the unbind.
- Plugin host: loads a Notepad++ C-ABI DLL, completes the `setInfoCallback` /
  `getInfoCallback` handshake, and puts the plugin's commands in a Plugins menu.
  Verified against a plugin built to the same ABI, in the running app.
- System tray: an icon drawn in code (no asset file) with a menu — show/hide,  New, Open, Quit — and a tooltip that follows the active file. Left-click
  toggles the window; **Settings ▸ Close button hides to tray** makes the title
  bar's X hide the window instead of quitting, using egui's `CancelClose`.
  Windows keeps new tray icons in the hidden-icons flyout (the `^` on the task
  bar) until you pin them.

Not built yet:

- macOS `.dmg` — needs the `macos-14` runner (see Status).

Packaging, as far as it has been proven:

- Portable Windows zip: built here, and the `macpad.exe` inside it was launched
  and driven, so the artifact is real.
- NSIS installer: built here with NSIS 3.13 and **installed and uninstalled
  silently**. The install produced `macpad.exe`, `README.md`, `LICENSE` and
  `localization\{de,fr,zh-CN}.json` in the right layout, wrote the
  `Uninstall` registry keys, created Start Menu and desktop shortcuts pointing
  at the installed exe, and the installed app was launched and rendered German
  from its sidecar dictionaries. The uninstaller removed the directory, the
  registry key and all shortcuts, and kept the user's settings.
- macOS: `cargo check --target aarch64-apple-darwin --workspace` passes, so the
  code compiles for Apple Silicon. The `.app`/`.dmg` script and the `macos-14`
  CI job exist, but no `.dmg` has been produced — that needs a macOS machine,
  which is what the runner provides.

## Known gaps in the current build

- Find Next and Find Previous walk the rope (0.026 ms per press on a 200k-line
  file). **Count** and **Replace All** still build the whole text once per
  operation — about 15 ms on 4 MB. That is deliberate: measured both ways, a
  full-document scan line by line costs ~149 ms, because the per-line
  allocations outweigh the one copy. A bulk operation should copy once.
- syntect's parser state is opaque, so a highlight pass always starts at line
  0. A 11k-line file takes ~450 ms in release, which is why passes are
  debounced 150 ms after the last keystroke and run off the UI thread. Above
  20 000 lines or 4 MiB the cache switches highlighting off, as Notepad++ does,
  and the status bar says so: `Rust · no highlighting: file too large`.
- `Tab` is captured from egui's focus ring with a focus-lock filter; a custom
  widget has to do that explicitly in egui 0.32.
- **A click on a menu item no longer lands in the editor.** It used to: the
  widget places the caret from raw pointer events, and a menu is drawn on top of
  the editor, inside the editor's own rectangle, so the press that picked the
  item moved the caret first. Invisible for nearly every command; fatal for one
  that reads the caret as it runs. The widget now takes no pointer input at all
  while any egui layer is open. The rule is deliberately coarse — the precise
  version needs each open area's rectangle, and egui 0.32 exposes area state
  only through `AreaState::load(ctx, id)`, which does not return the menus'
  rectangles for the ids `layer_ids()` reports. Coarse and correct beat precise
  and broken: you cannot drag a caret through a menu you are looking at.
  Verified live: double-click a word, walk Search ▸ Style All ▸ 1st, and the
  selection is still there (`Sel 5` in the status bar) with the caret where the
  double-click left it.
- **Notepad++ features not implemented yet.** The Edit menu, Search ▸ Mark,
  incremental search, rectangular selection, the column editor, the macro
  recorder, code folding, the Function List, the Document Map, multi-caret
  editing, Run, the Base64/hex/binary conversions, Paste as HTML/RTF, bracket
  matching, indent guides, the Style Configurator, Export to HTML/RTF, overwrite
  mode, the paste history, the character panel, portable mode, Ctrl+click to
  open a URL, synchronised scrolling, word completion and call tips, the full
  Bookmark menu, change history, the five mark styles, the Search Results
  window controls and the Window menu (Document List, Sort By, Windows…, Recent
  Window) are done;
  the rest of the app is not.
  Still missing, roughly in the order users miss them:
  a **paginated print preview** (Print is a hand-off to the OS, see **Export to
  HTML and RTF, and Print**); **export to PDF**;
  **indent guides that follow a block**
  (the current ones are per line), and the **Speech** utility. Macros do
  not record caret movement (see **Macros**), and the paste history does not
  record copies from other applications (see **Overwrite mode, and the paste
  history**). The plugin ABI is a documented best-effort shim, not full plugin
  support.
- The tray's **restore** click has not been exercised by automation: a tray icon
  may sit in Explorer's overflow, so synthesising that click is unreliable. The
  icon is built, close-to-tray hides the window (verified with `IsWindowVisible`
  from a separate process), and the menu's Show/Hide, New, Open and Quit are
  wired.
- The `.dmg` has never been produced: it needs the `macos-14` runner, which
  needs the repo pushed to GitHub. See *macOS: what is proven where*.
