// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lexilla's lexers, driven standalone.
//!
//! MacPad++ highlights with syntect, whose default set has 63 grammars. Notepad++
//! offers around 140 languages because it uses Lexilla, which this workspace
//! already vendors and compiles. This module drives those lexers directly: text
//! in, one style number per byte out, plus the semantic name of each style.
//!
//! The styles are mapped by *name* - `keyword`, `comment`, `number`, `string` -
//! and not by number. Style numbers are per-lexer and mean nothing across
//! languages; the names are the documented contract, so one mapping table covers
//! every lexer.
//!
//! Everything here is best-effort by design. A lexer that does not exist, throws,
//! or returns nothing yields `None`, and the caller falls back to plain text. A
//! syntax highlighter that fails must show the file, not an error.

// The shim's C entry points, built from `lexshim.cxx`.
#[cfg(scintilla_native)]
extern "C" {
    fn lex_shim_count() -> i32;
    fn lex_shim_name(index: i32, out: *mut u8, outlen: i32) -> i32;
    fn lex_shim_style(lexer_name: *const u8, text: *const u8, len: i32, styles: *mut u8) -> i32;
    fn lex_shim_style_name(lexer_name: *const u8, style: i32, out: *mut u8, outlen: i32) -> i32;
    fn lex_shim_language(lexer_name: *const u8, out: *mut u8, outlen: i32) -> i32;
}

/// Every lexer Lexilla was built with, by name. Empty without the native build.
pub fn lexers() -> Vec<String> {
    #[cfg(scintilla_native)]
    {
        let n = unsafe { lex_shim_count() };
        let mut out = Vec::new();
        for i in 0..n {
            let mut buf = [0u8; 64];
            let rc = unsafe { lex_shim_name(i, buf.as_mut_ptr(), buf.len() as i32) };
            if rc == 0 {
                let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
                let s = String::from_utf8_lossy(&buf[..end]).into_owned();
                if !s.is_empty() {
                    out.push(s);
                }
            }
        }
        out.sort();
        out
    }
    #[cfg(not(scintilla_native))]
    {
        Vec::new()
    }
}

/// The display name for a lexer, e.g. "CPP" for "cpp". Falls back to the lexer
/// name, because a menu item with no label is worse than one with the id.
pub fn language_name(lexer: &str) -> String {
    #[cfg(scintilla_native)]
    {
        let c = c_string(lexer);
        let mut buf = [0u8; 128];
        let rc = unsafe { lex_shim_language(c.as_ptr(), buf.as_mut_ptr(), buf.len() as i32) };
        if rc == 0 {
            let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
            let s = String::from_utf8_lossy(&buf[..end]).into_owned();
            if !s.is_empty() {
                return s;
            }
        }
    }
    lexer.to_string()
}

/// Style `text` with `lexer`, returning one style number per byte.
///
/// `None` means "no highlighting for this" - unknown lexer, empty input, or a
/// lexer that failed. The caller draws plain text.
pub fn style_text(lexer: &str, text: &[u8]) -> Option<Vec<u8>> {
    #[cfg(scintilla_native)]
    {
        if text.is_empty() || text.len() > i32::MAX as usize {
            return None;
        }
        let c = c_string(lexer);
        let mut styles = vec![0u8; text.len()];
        let rc = unsafe {
            lex_shim_style(
                c.as_ptr(),
                text.as_ptr(),
                text.len() as i32,
                styles.as_mut_ptr(),
            )
        };
        if rc != 0 {
            return None;
        }
        Some(styles)
    }
    #[cfg(not(scintilla_native))]
    {
        let _ = (lexer, text);
        None
    }
}

/// The semantic name of a style number, e.g. "keyword". `None` when the lexer
/// gives that style no name.
pub fn style_name(lexer: &str, style: u8) -> Option<String> {
    #[cfg(scintilla_native)]
    {
        let c = c_string(lexer);
        let mut buf = [0u8; 128];
        let rc = unsafe {
            lex_shim_style_name(c.as_ptr(), style as i32, buf.as_mut_ptr(), buf.len() as i32)
        };
        if rc != 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        let s = String::from_utf8_lossy(&buf[..end]).into_owned();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
    #[cfg(not(scintilla_native))]
    {
        let _ = (lexer, style);
        None
    }
}

fn c_string(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexilla_reports_its_lexer_list() {
        // The count is the whole reason this module exists: MacPad++'s Language
        // menu is 63 grammars and Notepad++ offers far more. If this returns a
        // handful, the shim is not linked and the feature is silently absent.
        let v = lexers();
        if !crate::NATIVE {
            assert!(v.is_empty(), "no native build, yet {} lexers", v.len());
            return;
        }
        assert!(
            v.len() > 100,
            "expected Lexilla's full lexer list, got {}: {:?}",
            v.len(),
            v
        );
        println!("LEXER COUNT: {}", v.len());
        println!("ALL: {}", v.join(","));
        assert!(v.contains(&"python".to_string()), "no python in {v:?}");
    }

    #[test]
    fn a_real_lexer_styles_real_text() {
        if !crate::NATIVE {
            return;
        }
        let src = b"int main() { return 0; } // comment\n";
        let styles = style_text("cpp", src).expect("cpp should style");
        assert_eq!(styles.len(), src.len(), "one style per byte");
        // A lexer that answers with a single flat style for everything is not
        // highlighting, so at least two distinct styles must appear.
        let distinct: std::collections::HashSet<u8> = styles.iter().copied().collect();
        assert!(
            distinct.len() > 1,
            "cpp produced one flat style: {styles:?}"
        );
    }

    #[test]
    fn an_unknown_lexer_yields_nothing_rather_than_panicking() {
        // The caller falls back to plain text; a panic here takes the editor down
        // over a name that came from a settings file.
        assert!(style_text("no_such_lexer_at_all", b"hello").is_none());
        assert!(style_name("no_such_lexer_at_all", 1).is_none());
    }

    #[test]
    fn empty_input_is_not_an_error_to_be_ashamed_of() {
        assert!(style_text("cpp", b"").is_none());
    }

    #[test]
    fn style_names_are_the_semantic_vocabulary() {
        // The colour mapping is keyed on these strings, so they must be the
        // documented words and not numbers. A lexer that names nothing at all
        // would make the whole approach useless.
        if !crate::NATIVE {
            return;
        }
        let mut named = 0;
        for s in 0..32u8 {
            if let Some(n) = style_name("cpp", s) {
                named += 1;
                println!("CPP STYLE {s} = {n:?}");
                assert!(
                    n.chars().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_alphanumeric()
                        || c == '_'
                        || c == ' '),
                    "unexpected style name {n:?} for cpp style {s}"
                );
            }
        }
        assert!(
            named >= 3,
            "cpp named only {named} styles; the name-based mapping cannot work"
        );
    }
}
