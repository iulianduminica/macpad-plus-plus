# Writing a MacPad++ plugin

A MacPad++ plugin is a Notepad++ plugin. If you have one that works in Notepad++,
MacPad++ loads it, lists its commands, and runs them. This page says which parts
work, which do not, and why — so you find out by reading, not by clicking.

## What MacPad++ is

MacPad++ is a text editor written in Rust. It is not a fork of Notepad++ and it
does not contain Notepad++'s C++ code. It draws its own text and owns its own
document model, a rope.

It implements Notepad++'s plugin ABI: the same two exported functions, the same
`NppData` struct, the same `NbFuncItem` handshake, the same menu.

## The handshake

Notepad++ loads a plugin DLL and resolves two exports. MacPad++ resolves the same
two, in the same order:

```cpp
extern "C" void setInfoCallback(NppData nppData);
extern "C" void getInfoCallback(NbFuncItem* nbi);
```

The names it looks for, first:

```
?setInfoCallback@@YAXU_NppPlugin_@@Z
?getInfoCallback@@YAXPAUNbFuncItem_@@Z
```

Those are MSVC-decorated C++ names, which is what Notepad++'s own headers produce.
If neither is found, the plain C names `setInfoCallback` and `getInfoCallback` are
tried, because plugins are split between the two spellings and a host that accepts
only one fails half the ecosystem.

`setInfoCallback` is called first and hands you three window handles:

| Field | In Notepad++ | In MacPad++ |
|---|---|---|
| `_nppHandle` | the main window | the main window |
| `_scintillaMainHandle` | the editor's Scintilla | a real Scintilla window |
| `_scintillaSecondHandle` | the second view | a real Scintilla window |

`getInfoCallback` is called second. You fill in `name`, `nbItems`, and
`pluginMenu` — an array of `FuncItem`, one per command. MacPad++ reads that array
and builds the Plugins menu from it.

`nbItems` is checked: a value outside 0..1024 is refused as a broken plugin rather
than trusted as a length for a slice read.

## What works

**Anything your command does inside your own DLL.** File conversion, text
transforms, dialogs you create yourself, work on a buffer you were handed, your own
worker DLLs. This is the majority of what plugins actually do.

**Your own Win32 windows.** `CreateWindow`, dialogs, controls, message loops: these
are Windows calls, not Notepad++ calls, and they work.

**Scintilla messages, on a real Scintilla.** MacPad++ builds Scintilla and Lexilla
from the unmodified upstream sources and links them in, and gives you a real
Scintilla window in `NppData`. `SCI_GETTEXT`, `SCI_REPLACESEL`,
`SCI_SETSELECTION`, `SCI_GETLINE`, `SCI_SEARCHINTEXT` all answer, because the text
is really in Scintilla.

## What does not work

**Notepad++'s own exported functions.** Notepad++ exports a large set of C++
functions from its main binary — `NppGetTextLen`, `NppSendStatusText`,
`NppAddMember` to the File menu, the `handleMenu` family, the theming and
dark-mode queries. A plugin that imports them will not load in MacPad++, because
MacPad++ is a different program and does not export them.

This is the real boundary, and it is not fixable by emulation: those functions are
Notepad++'s internals, exposed to plugins, and they are not a standard.

**How to find out before you try:** Plugins ▸ **Plugin Compatibility...**, and pick
your DLL. It reads the import table and tells you what the plugin asks for.

## Telling the two apart

A plugin that only uses Scintilla messages and its own code: **works**.

A plugin that imports from `Notepad++.exe`'s exports: **will not load**.

The compatibility screen shows the imported DLLs and functions. If you see
`Notepad++!NppSomething`, that is the second case.

## Building one

The test plugin in this repository is a working example, in Rust, at
`crates/plugins/test-plugin`. It is a `cdylib` that exports the two functions and
returns a name and two commands. Build it:

```
cargo build --release -p macpad-test-plugin
```

Copy `macpad_test_plugin.dll` into `%APPDATA%\MacPad++\plugins\`, set
`load_plugins = true` in `%APPDATA%\MacPad++\settings.toml`, and restart. The
Plugins menu appears.

In C++, the same shape:

```cpp
#include <windows.h>

struct NppData {
    HWND _nppHandle;
    HWND _scintillaMainHandle;
    HWND _scintillaSecondHandle;
};

struct FuncItem {
    char _itemName[64];
    void (*_pFunc)(void);
    int _cmdID;
    int _init2Check;   // Scintilla command id, when the command is a Scintilla message
    int _pAddToMenu;   // the menu position Notepad++ should place this at
};

struct NbFuncItem {
    char _name[64];
    FuncItem* _pluginMenu;
    int _nbItems;
    int _internalData;
};

static NppData g_npp;
static void hello();
static FuncItem g_items[1] = { { "Hello", &hello, 0, 0, 0 } };
static NbFuncItem g_info = { "My Plugin", g_items, 1, 0 };

extern "C" __declspec(dllexport) void setInfoCallback(NppData npp) { g_npp = npp; }
extern "C" __declspec(dllexport) void getInfoCallback(NbFuncItem* out) { *out = g_info; }

static void hello() {
    // g_npp._scintillaMainHandle is a real Scintilla.
    SendMessageA(g_npp._scintillaMainHandle, SCI_REPLACESEL, 0, (LPARAM)"inserted");
}
```

## The rules a plugin has to keep

These are Notepad++'s rules, and MacPad++ enforces the same ones.

**Only 64 characters for a name.** `char[64]`, NUL-terminated. Longer is truncated,
not rejected.

**Your command runs on the UI thread.** It is called from the menu handler. A long
command freezes the editor, so start a thread for anything slow.

**Do not hold the menu array past the handshake.** MacPad++ reads it during
`getInfoCallback` and copies the names and function pointers out.

**A crash is the process's crash.** This is true of Notepad++ too. MacPad++ loads
plugins off by default for exactly that reason.

## 32-bit

Only the 64-bit ABI is implemented. A 32-bit plugin cannot be loaded into a 64-bit
process; that is a Windows rule, not a MacPad++ one.
