// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading a Windows `.rc` resource script.
//!
//! Notepad++'s menus, dialogs, accelerators, icons and strings live in
//! `Notepad_plus.rc`. The `.rc` file is the authority on what the menus contain,
//! which makes it the reference for parity work: when the question is "does
//! Notepad++ have this command, and what is it called", the answer is in that file
//! and not in a screenshot.
//!
//! This is a reader for the statements that answer that question. It is not a
//! resource compiler: it does not evaluate preprocessor directives, and it does not
//! resolve numeric IDs, because the parity questions are about names and labels.

/// One statement: `NAME TYPE "value"` or `NAME TYPE value`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    /// The symbolic name, e.g. `IDI_M30ICON`, or a number as text.
    pub name: String,
    /// The type, upper-cased: `ICON`, `BITMAP`, `CURSOR`, `DIALOG`, `MENU`,
    /// `STRINGTABLE`, `ACCELERATOR`, `VERSIONINFO`.
    pub kind: String,
    /// The value: a quoted path, a numeric ID, or a block introducer.
    pub value: String,
}

/// Strip `//` and `/* */` comments, keeping string literals intact.
///
/// A path can contain `//` on some file systems, and a `.rc` line can put a
/// comment after a statement. The quote tracking is what makes both work.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = it.next() {
        if in_string {
            out.push(c);
            if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if it.peek() == Some(&'/') => {
                // A line comment: drop to the newline, and keep the newline.
                for n in it.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            // The block comment has to look ahead for the `*/` pair, which peeks
            // the iterator. `for n in it.by_ref()` borrows it mutably for the whole
            // body, so `it.peek()` inside that body is a second borrow and does not
            // compile. The `while let` is the form that works.
            #[allow(clippy::while_let_on_iterator)]
            '/' if it.peek() == Some(&'*') => {
                it.next();
                while let Some(n) = it.next() {
                    if n == '*' && it.peek() == Some(&'/') {
                        it.next();
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The first quoted span in a line, with the quotes removed.
fn quoted(s: &str) -> Option<String> {
    let start = s.find('"')?;
    let rest = &s[start + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Parse the top-level statements of a `.rc` file.
///
/// A statement is `name kind value?`. Block bodies (the lines inside a
/// `DIALOGEX ... BEGIN ... END` pair) are not descended into: they are control
/// definitions, not resources, and reading them as resources would report a
/// `PUSHBUTTON` as if it were a top-level entry.
pub fn parse_rc(text: &str) -> Vec<Resource> {
    let clean = strip_comments(text);
    let mut out = Vec::new();
    let mut depth = 0usize;
    for line in clean.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // Track BEGIN/END so control lines inside a dialog are skipped.
        if t.starts_with("BEGIN") {
            depth += 1;
            continue;
        }
        if t.starts_with("END") {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth > 0 {
            continue;
        }
        if t.starts_with('#') {
            // A preprocessor line: not a resource, and not evaluated.
            continue;
        }
        let mut words = t.split_whitespace();
        let name = match words.next() {
            Some(n) => n,
            None => continue,
        };
        let kind = match words.next() {
            Some(k) => k.to_uppercase(),
            None => continue,
        };
        // Only the statement types that carry a resource. A line like
        // `#define X 1` is already gone; a stray `LANGUAGE 9, 1` is not a
        // resource and is skipped by the type filter.
        const KINDS: &[&str] = &[
            "ICON",
            "BITMAP",
            "CURSOR",
            "DIALOG",
            "DIALOGEX",
            "MENU",
            "MENUEX",
            "ACCELERATOR",
            "VERSIONINFO",
            "GROUP_ICON",
            "GROUP_CURSOR",
            "TOOLBAR",
            "RCDATA",
            "STRINGTABLE",
        ];
        if !KINDS.contains(&kind.as_str()) {
            continue;
        }
        let rest = t[name.len() + kind.len()..].trim();
        let value = match quoted(rest) {
            Some(q) => q,
            None => rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(',')
                .to_string(),
        };
        out.push(Resource {
            name: name.to_string(),
            kind,
            value,
        });
    }
    out
}

/// The resources of one kind.
pub fn of_kind<'a>(items: &'a [Resource], kind: &str) -> Vec<&'a Resource> {
    let k = kind.to_uppercase();
    items.iter().filter(move |r| r.kind == k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
#include "windows.h"
// Icon with lowest ID value placed first.
IDI_M30ICON                     ICON      "icons/npp.ico"
IDI_CHAMELEON_DM                ICON      "icons/dark/about/chameleon.ico"
//IDI_JESUISCHARLIE             ICON      "icons/Je_suis_Charlie.ico"
1 23 0x0804
VS_VERSION_INFO VERSIONINFO
FILEVERSION 8, 6, 9, 0
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        VALUE "CompanyName", "Notepad++"
    END
END
ABOUT_BOX DIALOGEX 0, 0, 300, 200
BEGIN
    PUSHBUTTON "OK", IDOK, 10, 10
    LTEXT "A label", IDC_STATIC, 10, 40
END
MAINMENU MENU
BEGIN
    POPUP "&File"
    MENUITEM "&Open...", IDM_FILE_OPEN
END
"#;

    #[test]
    fn icons_are_read_with_their_paths() {
        let items = parse_rc(SAMPLE);
        let icons = of_kind(&items, "ICON");
        let names: Vec<&str> = icons.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["IDI_M30ICON", "IDI_CHAMELEON_DM"]);
        assert_eq!(icons[0].value, "icons/npp.ico");
    }

    #[test]
    fn a_commented_out_statement_is_not_a_resource() {
        // The commented `IDI_JESUISCHARLIE` line is a real line in the real file.
        // Reporting it as a resource would list an icon the build does not have.
        let items = parse_rc(SAMPLE);
        assert!(!items.iter().any(|r| r.name.contains("JESUISCHARLIE")));
    }

    #[test]
    fn control_lines_inside_a_dialog_are_not_top_level_resources() {
        let items = parse_rc(SAMPLE);
        assert!(
            !items
                .iter()
                .any(|r| r.kind == "PUSHBUTTON" || r.name == "PUSHBUTTON"),
            "the BEGIN/END nesting has to hide the controls"
        );
        let dialogs = of_kind(&items, "DIALOGEX");
        assert_eq!(dialogs.len(), 1);
        assert_eq!(dialogs[0].name, "ABOUT_BOX");
    }

    #[test]
    fn a_comment_marker_inside_a_string_is_not_a_comment() {
        let items = parse_rc(r#"MYICON ICON "icons//weird/npp.ico" // trailing comment"#);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, "icons//weird/npp.ico");
    }

    #[test]
    fn an_unbalanced_block_does_not_panic_or_swallow_the_rest() {
        // A truncated file is normal while a build is in progress. The reader must
        // not report nothing for the statements that are there.
        let items = parse_rc("A ICON \"a.ico\"\nBEGIN\nB ICON \"b.ico\"\n");
        assert!(items.iter().any(|r| r.name == "A"));
    }

    #[test]
    fn a_version_info_block_is_found_by_name() {
        let items = parse_rc(SAMPLE);
        let vi = of_kind(&items, "VERSIONINFO");
        assert_eq!(vi.len(), 1);
        assert_eq!(vi[0].name, "VS_VERSION_INFO");
    }

    /// The path of the vendored parity reference, resolved the way every test
    /// here resolves it.
    fn parity_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .map(|root| root.join("parity"))
            .unwrap_or_default()
    }

    #[test]
    fn the_parity_reference_is_present() {
        // Both real-world tests in this workspace used to resolve a path outside
        // the repository, find nothing, and `return` - so they passed by
        // skipping, and the "independent oracle" they claim to be was not
        // running. The first time the .rc test actually executed it failed on a
        // wrong assertion. A test that skips when its fixture is missing is a
        // test that passes when the fixture is deleted, which is the same as
        // having no test; so the fixtures are vendored and their absence is an
        // error, asserted here so the failure names the cause.
        let root = parity_root();
        for rel in [
            "Notepad_plus.rc",
            "plugins/LuaScript/LuaScript.dll",
            "plugins/LuaScript/Lua.dll",
        ] {
            let p = root.join(rel);
            assert!(p.is_file(), "parity fixture {rel} is missing at {p:?}");
            assert!(
                std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false),
                "parity fixture {rel} is empty"
            );
        }
    }

    #[test]
    fn the_real_notepad_plus_resource_script_parses() {
        // The point of this module is that file. Parsing it is the test that the
        // reader matches the real thing rather than my sample of it. The copy is
        // vendored under `parity/` with a note on why it is kept; see there.
        let path = parity_root().join("Notepad_plus.rc");
        let text = std::fs::read_to_string(&path).expect("parity/Notepad_plus.rc must be readable");
        let items = parse_rc(&text);
        let icons = of_kind(&items, "ICON");
        assert!(
            icons.len() >= 5,
            "the real file declares many icons, got {}",
            icons.len()
        );
        assert!(
            icons.iter().any(|r| r.name == "IDI_M30ICON"),
            "the application icon must be found"
        );
        assert!(
            of_kind(&items, "DIALOGEX").len() >= 5,
            "the real file declares many dialogs, got {}",
            of_kind(&items, "DIALOGEX").len()
        );
        assert!(
            !of_kind(&items, "MENU").is_empty(),
            "the menu must be found"
        );
    }
}
