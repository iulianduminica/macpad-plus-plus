# Parity reference

Files kept from outside this project, and the reason each one is here. Most are
from the upstream Notepad++ source tree. The plugin binaries under `plugins/`
are not: they are third-party plugins with their own authors and licences,
described below. This is **not** a checkout of Notepad++. The whole tree is
32 MB of C++ we do not compile, and none of it is needed to build MacPad++.
These files are.

## `Notepad_plus.rc` (86 KB)

The menu resource. It is the authority on what Notepad++'s menus contain, which
makes it the only honest way to answer "have we translated everything?".
`tools/audit_parity.ps1` walks it: 581 `MENUITEM` lines, 481 distinct command ids,
matched against MacPad++'s commands by **id, not label**, labels are translated
and reworded, so matching on them reports a gap at every place we worded something
better.

The audit found five commands we were missing and one we had **wrong**:
`IDM_EDIT_TRIMALL` is labelled "Trim both and EOL to Space", and MacPad++
implemented "Trim All Space", deleting every space in the text, so `let x = 1`
became `letx=1`.

`crates/core/src/rcfile.rs` parses this file as a test.

## `plugins/LuaScript/LuaScript.dll`, `plugins/LuaScript/Lua.dll` (869 KB)

Real Windows plugins, with real import tables. Not from Notepad++'s tree.
LuaScript is by dail8859 and is GPL-2.0 (<https://github.com/dail8859/LuaScript>);
`Lua.dll` is the Lua runtime, MIT. They are redistributed here under those
licences, which permit it, and they are listed in `THIRD-PARTY-NOTICES.md`.

`crates/plugins/src/imports.rs` reads a PE import directory. The test that
matters is this one, and the reason it exists is a bug I cannot fix any other
way: I wrote a fixture to match my reading of the PE spec, my reading was wrong
(`Name` sits at offset 12, not 0), and **my fixture agreed with my broken
reader**. The test passed. A self-authored fixture can only ever confirm the
assumptions it was written from, so this parses a DLL built by someone who never
saw my code.

`tools/audit_parity.ps1` and the CI plugin-matrix job also run over this
directory, so a plugin that starts importing Notepad++ internals shows up as a
changed row rather than as a user discovering it in a menu.

## Why these are vendored, and why their absence is a test failure

Both tests used to resolve a path **outside** the repository, find nothing, and
`return`. They passed by skipping. The "independent oracle" the comments describe
was not running, and the first time the `.rc` test executed for real it failed on
a wrong assertion.

A test that skips when its fixture is missing is a test that passes when the
fixture is deleted. So the fixtures live here, in the repository, and
`the_parity_reference_is_present` fails loudly if they are ever removed, naming
the cause instead of reporting a suite of green tests that verify nothing.
