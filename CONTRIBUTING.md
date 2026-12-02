# Contributing

MacPad++ is GPL-3.0-or-later; see [LICENSE](LICENSE) and the notice in [COPYING.md](COPYING.md). By sending a pull request
you agree your contribution is under that licence.

## Win32 code has to build for 32-bit too

MacPad++ ships an `i686-pc-windows-msvc` binary, and the docking manager, the
floating panels and the tray talk to Win32 directly. `winapi` spells the
pointer-sized calls differently per ABI: `SetWindowLongPtrW` and
`GetWindowLongPtrW` exist only in the 64-bit interface, where the value is a
`LONG_PTR`; on x86 the calls are `SetWindowLongW` and `GetWindowLongW`, taking
an `i32`, and the slot is `GWL_USERDATA` rather than `GWLP_USERDATA`. A call that
compiles on `x86_64` can be a type error on `i686`, and no amount of 64-bit
testing reveals it. Where the code touches a pointer-sized window slot, put the
access behind two thin `#[cfg(target_pointer_width = "...")]` functions - see
`user_data` and `set_user_data` in `app/src/docking.rs` - so the rest of the
module reads one way. The lint job runs `cargo check --target
i686-pc-windows-msvc`, so this is caught in the first minutes of a run.

## Setting up

Install Rust 1.85 or newer from <https://www.rust-lang.org/tools/install>. On
Windows also install the C++ workload of Build Tools for Visual Studio, because
`vendor/scintilla` and `vendor/lexilla` are C++ and are compiled into the
binary.

    git clone https://github.com/iulianduminica/macpad-plus-plus.git
    cd macpad
    cargo build --release
    cargo run --release

The first build compiles about 230 C++ files and takes a few minutes.

## The checks

All three must pass before you open a pull request.

    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings
    cargo fmt --all --check

Then the parity verifiers, which are the part of this repository that keeps the
claims honest:

    powershell -File tools/verify_parity.ps1 -MapPath tools/parity_map.tsv -UpstreamTsv <path> -MacpadRoot .
    powershell -File tools/verify_dialogs.ps1 -MacpadRoot .
    powershell -File tools/verify_editing.ps1 -MapPath tools/editing_inventory.tsv -MacpadRoot .
    powershell -File tools/verify_languages.ps1 -MacpadRoot .
    powershell -File tools/verify_prose.ps1 -MacpadRoot .

`AUDIT.md` says what each one measures, and lists the bugs they found.

## Layout

`crates/core` is the document model: rope, line index, edits, undo, encodings.
`crates/syntax` maps languages to Lexilla lexers. `crates/search` does matching.
`crates/plugins` is the plugin interface: message constants, the ABI structs,
and the answer function. `crates/scintilla` builds the native surface that
hosts plugins. `app` is the interface, and `app/src/app.rs` is very large on
purpose, because the editor's state is one object.

`vendor/` is unmodified upstream Scintilla and Lexilla. `parity/` is unmodified
upstream Notepad++ files, kept only to measure against.

## Things that are easy to get wrong here

These each cost real time in this project. They are the reason they are
written down.

**Do not edit `vendor/` or `parity/`.** They are upstream. The moment one is
edited, every measurement taken against it becomes a measurement of your edit.

**A constant used in a `match` arm must be declared first.** Rust reads an
undeclared identifier in a pattern position as a *binding*, so the arm becomes a
catch-all that silently swallows every arm written after it. Two missing
constants once swallowed 74 plugin message handlers. The compiler says
`unreachable pattern` and a test says the constant has no name, so read both
warnings rather than cleaning them up.

**`GetWindowLongW` returns `i32` and the `WS_*` style constants are `u32`.**
Do the mask arithmetic in `u32` and cast at both ends. Doing it in `i32` flips
the sign bit, and `!` then clears every style on the window, `WS_VISIBLE`
included. The symptom is a window that adopts cleanly and never appears.

**A verifier must never write its own input.** One verifier wrote its fixture
back to disk and dropped a row each run, so the inventory shrank from 231 to
218 while the score stayed at 100 percent. Fixtures are read only.

**Check the mtime of a dump before trusting its output.** Several of the
`tools/dump_*.ps1` scripts write their file only when passed `-Quiet`. A stale
file reports a plausible number from before your change, and the output says
nothing about it.

**A self-authored fixture agrees with a broken implementation.** Every parity
number in this repository is joined against a file vendored from upstream, not
against a list someone typed. Four numbers that were typed by hand turned out
to be wrong when measured.

**The locale files are written by a script from code points, and a mistyped
code point is invisible.** `0x65` for `0x75` turns "panneaux" into "paneaux".
The file parses, the key is known, the string is valid Unicode, and the
encoding test passes. The wordlist test in `app/src/i18n.rs` is what catches
it, so a new accented string belongs in that list.

**Regenerating a locale needs the key list regenerated in the same run.**
`tools/en_keys.tsv` is derived from `i18n.rs`. A stale key list silently drops
the strings you just added.

**`name_of` in `crates/plugins/src/messages.rs` is rebuilt from the `HANDLED`
list by script.** Do not patch it with a string replacement. It has corrupted
match arms twice that way.

**Rust edition 2024 rejects assigning a field after `Default::default()`.**
Use a struct literal with `..Default::default()`.

**PowerShell 5.1 is the shell here, and it has traps.** A script with no BOM is
read as ANSI, so a literal umlaut becomes two characters; build non-ASCII from
code points. Multi-line strings in `-Command` fail, so put the script in a file
and run it with `-File`. `[System.IO.File]::ReadAllLines` returns a fixed-size
array, so inserting into it does nothing at all, silently. .NET APIs ignore the
shell's current directory, so pass absolute paths.

**The plugin ABI is a C struct shared with foreign code.** Its size and every
field offset are pinned by a test. Change the struct and the test fails, which
is the point. A plugin's memory is not yours: read it with
`read_unaligned`, because a plain dereference asserts an alignment the plugin
did not promise.

## Screenshots

The harness drives the real window, so a screenshot is evidence.

    powershell -File tools/shot.ps1  -Release -File <file> -Out <name.png>
    powershell -File tools/drive.ps1 -ClickAt "x,y|x,y" -Keys "^s" -Out <name.png>

`ClickAt` coordinates are relative to the window's top left, title bar
included, which is the same frame as the saved image.
