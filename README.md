# MacPad++

A text editor for Windows and macOS, written in Rust, that behaves like
Notepad++. It opens big files fast, highlights syntax for 94 languages, searches
with regular expressions, and keeps the key bindings people already have in
their fingers. It is a native binary — `.exe` on Windows, a universal `.app` in
a `.dmg` on macOS — not an app that drags a runtime in behind it. It
shares no source file with Notepad++: it was written from Notepad++'s
behaviour, menus and file formats. MacPad++ is free software under the GNU GPL
v3, the same licence Notepad++ uses.

![The editor with a Rust file open](docs/screenshots/editor.png)

## Download

[**MacPad++ 0.2.1 for Windows, macOS and Linux**](https://github.com/iulianduminica/macpad-plus-plus/releases/tag/v0.2.1)

| File | What it is |
| --- | --- |
| [`MacPad-Setup.exe`](https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/MacPad-Setup.exe) 8.6 MB | **Recommended.** The installer. One file. Installs into `C:\Program Files\MacPad++`, lists itself in Add/Remove Programs, and leaves `uninstall.exe` beside the program. |
| [`MacPad-0.2.1-win64-Setup.exe`](https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/MacPad-0.2.1-win64-Setup.exe) 4.4 MB | The same install through a conventional wizard. The smallest Windows download. |
| [`MacPad-0.2.1-x86_64-win64.zip`](https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/MacPad-0.2.1-x86_64-win64.zip) 5.7 MB | Portable Windows. Unpack and run `macpad.exe`. Nothing is written to the registry. |
| [`MacPad-0.2.1-universal.dmg`](https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/MacPad-0.2.1-universal.dmg) 12.7 MB | macOS, Apple Silicon and Intel in one binary. Drag the app onto Applications. |
| [`MacPad-0.2.1-linux-x86_64.tar.gz`](https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/MacPad-0.2.1-linux-x86_64.tar.gz) 6.8 MB | Linux. Unpack and run `macpad`. Built and linked on Ubuntu; no `.deb`, no `.rpm`, no Flatpak. |

Settings live in `%APPDATA%\MacPad++`: tabs, sessions, shortcuts, plugins. The
wizard's uninstaller asks before it removes that folder, and the default is to
leave it, so a reinstall brings them back. Setup's uninstaller leaves it: that
folder is yours to delete. Both are one click from Add/Remove Programs.

The macOS build is signed ad-hoc, not with a Developer ID, and it is not
notarized. Gatekeeper will warn on first launch; right-click the app and choose
Open to get past it.

CI checks the bundle for structure, both architectures, the localisation, the
icon and the signature, and mounts the dmg to inspect it.

## What you get

- Line numbers, code folding, indent guides, and bracket matching.
- Syntax highlighting for 94 languages, from the Language menu.
- Find and replace with regular expressions, whole word, wrap around, and a
  count of the matches.
- Multiple documents in tabs, with a tab bar you can reorder.
- Two documents side by side: View > Move to Other View puts the current document
  in a second pane, Clone to Other View shows the same file in both, and Close
  Other View / Focus Other Pane finish the set.
- Column (block) selection, and a clipboard history.
- Macros you record and replay, bound to keys.
- A document map, a function list, and a project panel.
- Settings that live in one readable TOML file you can keep in a dotfiles repo.
- Dark, light, and follow-the-system themes, plus a style configurator that
  edits the colours of every syntax token.
- The interface in English, German, French and Chinese.
- Portable mode: put a `doLocalConf.xml` next to the `.exe` and all settings
  and plugins stay in that folder, so it runs off a USB stick.
- Notepad++ plugins load, on Windows. See the note below.

![Find and replace](docs/screenshots/find.png)

The menus carry the same accelerators Notepad++ uses, so the shortcuts you
already know keep working.

![The Search menu, with its key bindings](docs/screenshots/search-menu.png)

## How it compares to Notepad++

This is the question people ask first, so it is answered plainly.

| Area | Notepad++ | MacPad++ |
| --- | --- | --- |
| Written in | C++, Win32 and GDI | Rust, egui on winit |
| Runs on | Windows | Windows and macOS, both shipped. A Linux build is produced by CI |
| Interface | Native Win32 controls | Drawn by egui, dark theme by default |
| Key bindings | The set people know | The same set, measured against upstream's own tables |
| Menus | The full menu tree | 486 command ids, all classified, 4 marked not applicable |
| Syntax languages | The Language menu | All 94 items on that menu |
| Settings | `config.xml` | `settings.toml`, plus `shortcuts.toml` and `session.toml` |
| Plugins | Loads `.dll` plugins | Loads the same `.dll` plugins on Windows, see below |
| Dockable plugin panels | Float, drag, dock, split | Dock to any of the four edges, tab several panels on one edge, drag a tab between edges, float a panel in its own window, drag the divider to resize the column. The edge, the float, the visibility and the column width come back on the next start. What it does not do is split a panel against the text |
| Built in updater | Yes | `Help > Check for Updates` reads the release manifest and checks its signature against a key compiled into the program, then says what it found, in as many words. Files are fetched only when the person presses the button that says so, into a temp folder, accepted by size and SHA-256. Replacing files is a second, separate press, in a folder the program may write to, keeping `.old` backups and needing a restart the person performs; where the install belongs to Windows it hands off to the installer, and on macOS and Linux the replace path says plainly that the platform's package does the installing, rather than pretending to have done it. See [docs/UPDATES.md](docs/UPDATES.md) |
| Macros, search, column mode, session restore | Yes | Yes |
| Installer size | 7,048,536 bytes | 4,603,405 conventional, 9,062,400 recommended |
| Licence | GPL v3 with its own clarifications | GPL v3 with its own clarifications |

MacPad++ is not a port, and it is not a skin over Notepad++. It is a
reimplementation, and on size the honest answer depends on which installer you
count. The conventional one is 4,603,405 bytes, 65% of Notepad++'s 7,048,536.
The recommended one — `MacPad-Setup.exe`, the custom installer, with its own
wizard, the default-editor question, and an uninstaller that appears in
Add/Remove Programs - is 9,062,400 bytes, 129% of Notepad++'s.

The bigger file is the headline because of what it does on your machine, not
because of its size, and the smaller one sits beside it on the same page. Say
which of the two you would prefer to be the default and it will move. It has no
installer that talks to a server. The update check is the only outbound request in the program: it
reads one GitHub endpoint and writes nothing at that point. A download happens only
when the person presses the button that says so, into a temp folder, and the bytes
are accepted by size and SHA-256 against the signed manifest; replacing files
happens on a second press, in a folder the program is allowed to write to, with
`.old` backups and a restart the person performs. That is a deliberate limit, stated
in the dialog as well as here.

## Plugins

Notepad++ plugins are native `.dll` files that call a documented message
interface. MacPad++ implements that interface: of the 118 messages a plugin can
send, 115 are answered. The three that are not are all marked `_DEPRECATED`
upstream, and MacPad++ refuses them because answering would mean inventing
behaviour nobody specified.

What that means in practice:

- A plugin whose source is open, and which uses the public interface, is the
  case that was tested. The test plugin in this repository exercises
  registration, the menu, docking, and the file and buffer messages.
- A plugin that reaches for Scintilla internals, or for the messages marked
  deprecated, will not behave.
- Compatibility is not guaranteed plugin by plugin. There is no catalogue of
  tested plugins, and 100 percent compatibility is not claimed.
- On macOS the picture is worse, and it is worth being blunt about it. Notepad++
  plugins are Windows `.dll` files. A macOS build of MacPad++ has no Windows
  loader, so a plugin has to be recompiled for macOS by its author, and the
  docking panels rely on Win32 windows. Expect plugin support on Windows.

## Installing it

These steps assume you have never opened a terminal.

### On Windows, the normal way

1. Open a browser and go to this repository's Releases page.
2. Download `MacPad-0.2.1-win64-Setup.exe`. It is 4,603,405 bytes, so about
   4.4 MB.
3. Double click the file. Windows may show a "protected your PC" screen because
   the build is not signed. Choose More info, then Run anyway.
4. Accept the defaults in the installer and finish.
5. Start MacPad++ from the Start menu.

Proof it worked: the window opens with a menu bar, a toolbar, and a tab called
`New 1`. The status bar at the bottom left reads `Ln 1, Col 1`.

If nothing opens: the file is 64 bit only, so a 32 bit Windows will refuse it.
If Windows deleted the download, allow it in your antivirus and download again.

### On Windows, without installing

Download `MacPad-0.2.1-x86_64-win64.zip`, right click it, choose Extract All,
and run `macpad.exe` from the folder. Nothing is written to Windows. Settings
go in the same folder as the `.exe` once you turn on portable mode.

### Where your data is written

Settings, the session, the clipboard history, macros, projects, user defined
languages and plugins are written to:

    %APPDATA%\MacPad++

That is `C:\Users\you\AppData\Roaming\MacPad++`. In portable mode it is the
folder holding the `.exe` instead. To back everything up, copy that folder. To
start clean, close the program and delete it.

### On macOS

CI builds a universal `.dmg` for Apple Silicon and Intel: the bundle is
checked for structure, both architectures, the localisation, the icon and the
signature, and the dmg is mounted and inspected. It is signed ad-hoc and not
notarized, so right-click and choose Open on first launch. If something breaks,
tell me.

### On Linux

CI builds a Linux binary and proves it links: the Scintilla and Oniguruma C
sources compile, and every shared object resolves. It is packaged as a portable
tarball on the release page.

What is Linux-specific is honest about itself. `crates/core`, `crates/search`
and `crates/syntax` run their full suites there; the app's own tests drive a
live GUI, and a CI runner has no display, so they are not run there. The plugin
host needs an `HWND`, so `.dll` plugins are a Windows feature — a Linux build
answers the plugin docking messages with the truth, that the panel is not
docked, rather than pretending. There is no `.deb`, no `.rpm` and no Flatpak.

![Preferences, with the Editor page open](docs/screenshots/preferences.png)

## How it works, briefly

The document is a rope, a tree of text chunks, so opening a million line file
and typing in it are both fast and the memory stays flat. A line index maps
line numbers to offsets and is repaired after each edit rather than rebuilt.
Edits go through a single change function, which is what makes undo, redo and
the change history reliable. Syntax colouring calls Lexilla, the same lexer
library the C++ Scintilla editor uses, vendored into this repository and
compiled in. The interface is drawn by egui, which is why the window looks the
same on every machine and why the menus are drawn rather than native. Plugins
talk to the editor over a message interface, and their windows are real Win32
windows that MacPad++ **adopts**: it takes the child window the plugin made, turns it into a top-level window owned by the editor, and places it over the strip column at the edge the plugin asked for. Being a top-level is the whole trick - a child window is painted over by the editor GPU surface, and a top-level composites above it. Drag a tab to an edge and the panel moves there; the plugin's own window follows, not just the tab.

**Float** a panel and it opens in a real window of its own — a Win32 window, because the content is a window this program does not draw — and you can drag it to a second monitor. Closing that window docks the panel back to the edge it came from: a panel's close button is on its tab, not on the window's title bar, and a tool window that destroys a plugin's dialog when you click `X` is a crash the plugin author cannot debug. **Resize** the docked column by dragging the divider between it and the text, and
what you leave is what you get next time: the width of the column, the edge a panel
sits on, whether it was floating and where, and whether it was hidden - all of it
read back from `session.toml` when the plugin registers the panel again, with a
float whose monitor is gone moved back onto a screen that exists. Notepad++ also
splits a panel against the text, so a panel and the editor share the window side by
side; MacPad++ does not do that, and says so. The document split is there: View >
Move to Other View, Clone to Other View, Close Other View, Focus Other Pane.

## For developers

You need a Rust toolchain, version 1.85 or newer. Get it from
<https://www.rust-lang.org/tools/install>. Check it with:

    rustc --version

On Windows the build also needs a Visual C++ compiler, because Scintilla and
Lexilla are C++. Install Build Tools for Visual Studio and pick the C++
workload.

    git clone https://github.com/iulianduminica/macpad-plus-plus.git
    cd macpad
    cargo run --release          # start the editor
    cargo test --workspace       # 864 tests
    cargo clippy --workspace --all-targets -- -D warnings
    cargo fmt --all --check
    powershell -File tools/package.ps1   # builds dist\*.exe and *.zip

The layout is `crates/core` for the document model, `crates/syntax` for
lexers, `crates/search` for matching, `crates/plugins` for the plugin
interface, `crates/scintilla` for the native surface that hosts plugins, and
`app` for the interface. `vendor/` holds unmodified upstream Scintilla and
Lexilla. `parity/` holds Notepad++ files kept only to measure against, and
`tools/` holds the scripts that do the measuring.

`AUDIT.md` explains how each claim in this file is checked, and which checks
found bugs. Read it before you trust a number here.

![Style Configurator](docs/screenshots/style-configurator.png)

## A note on safety

MacPad++ opens no network port. The one request it makes is the update check: an
HTTPS read of one GitHub endpoint, started by the person, which never acts by
itself. There is no telemetry and no licence check. Files go to disk and nowhere
else.

The one thing that can act on your behalf is a plugin. A plugin is native code
loaded into your editor. It runs with your permissions and can read, write and
send anything you can. MacPad++ does not sandbox it, sign it, or check it.
Plugins are loaded from `%APPDATA%\MacPad++\plugins` and from the folder you
set in Preferences. Install a plugin the way you would install a program from a
stranger: read its source first, because that is the only review it gets.

Two more things worth knowing. The editor is not signed, so Windows SmartScreen
will warn on every download; that is expected, not a sign of tampering. And
opening a file does not execute it, but the Run command (F5) does run a
command you typed, so treat saved sessions the way you treat saved macros.

## License

MacPad++ is licensed under the GNU General Public License version 3 (or, at
your option, any later version). The full text, including what you may do with
the source, is in [LICENSE](LICENSE), verbatim.

The project notice, and the clarifications about plugins in plain words, are in
[COPYING.md](COPYING.md). They used to sit at the top of LICENSE, and that is
why a machine reading the repository reported the licence as custom rather than
as GPL-3.0: the notice is not part of the standard text, so the text stopped
matching. Moving it changes no term. The notice says so itself, and the GPL
below it is untouched. The same sentence about the licence is in the program,
under the `?` menu.

![The About dialog, naming the licence](docs/screenshots/about.png)

Third party code keeps its own terms. See
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which is generated from the
dependencies this project actually builds against.

Notepad++ is a trademark of its authors. MacPad++ is not affiliated with it and
is not endorsed by it.
