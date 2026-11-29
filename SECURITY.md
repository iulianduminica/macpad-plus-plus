# Security

## What MacPad++ can reach

MacPad++ listens on no port, opens no network connection, and runs no service.
It has no updater, no telemetry, no crash reporter, and no licence check, so
nothing in the program sends data anywhere. Files go to your disk.

The scope of what it can touch is therefore the scope of your own account: it
reads and writes the files you open, and the settings folder at
`%APPDATA%\MacPad++` (or beside the `.exe` in portable mode).

## The plugin interface is the real risk

A Notepad++ plugin is a native `.dll`. MacPad++ loads it into its own process.
The plugin then runs with your permissions and can read, write, and send
anything you can, including everything in every document you have open.

MacPad++ does not sandbox plugins, does not check a signature, and does not
prompt before loading one. It has no permission system to grant them. This is
the same model Notepad++ uses, and it is not a safe model; it is the model that
makes plugins possible at all.

Treat installing a plugin as installing a program. Read its source first. That
is the only review it gets.

Plugins are loaded from `%APPDATA%\MacPad++\plugins` and from any folder you add
in Preferences. Removing a plugin means closing the editor and deleting the
file.

## Other things worth knowing

**Your copied text is written to disk.** The clipboard history is saved to
`clipboard.json` in the settings folder so it survives a restart. If you copy a
key, a password, or a token, it is on disk in a plain file. Clear the history,
or turn it off, before sharing a machine.

**The session file records which files were open.** `session.toml` lists paths.
On a shared machine that tells the next person what you were working on.

**The Run command executes a command.** F5 runs what you type, as you. A saved
session, a saved macro, and a project file can all carry commands, so treat
files of those kinds the way you treat a script from a stranger.

**Opening a file does not run it.** Syntax parsing reads text. The editor does
not execute the file you open.

**Parts of the process are C++.** Scintilla and Lexilla are compiled in. The
Rust code is memory safe; the C++ is not, and it parses the files you open. A
parsing bug in that code is a crash, and could be worse.

**Builds are not signed and are not reproducible.** Windows SmartScreen will
warn on every download. Check the SHA-256 of the file you downloaded against
the digest published with the release, and expect a warning, not a signature.

## Reporting a problem

Do not open a public issue for anything that is a security problem.

Use the Security tab of this repository and choose "Report a vulnerability".
That reaches the maintainer privately and keeps the details out of the open
until a fix exists.

You should get a reply within a week. If you have not, raise it again by any
route you can find for the maintainer's name in [LICENSE](LICENSE).

Please say what you found, the version, the platform, and how to reproduce it.
A short proof of concept is worth more than a description.

## What is out of scope

Physical access to a machine, tampering with the settings folder, and a plugin
you installed deliberately are not vulnerabilities in MacPad++. If a plugin
abuses the permissions it was handed by loading, that is the model described
above, working as designed.
