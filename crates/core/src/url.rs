// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Finding the URL under a point, for Notepad++'s `Ctrl+Click to open URL`.
//!
//! A URL is found by walking out from the character the user clicked until a
//! delimiter is hit, then checking that what was found starts with a scheme.
//! That is the whole trick, and it is worth doing properly: the alternative —
//! a regex over the whole file on every click — is slower and matches things
//! like `a.b` as a host.

use std::ops::Range;

/// The schemes that count. Notepad++ requires one, so a bare `www.example.com`
/// is not a link; that is the conservative choice and it avoids turning file
/// names like `notes.txt` into links.
pub const SCHEMES: &[&str] = &["http://", "https://", "ftp://", "ftps://", "mailto:"];

/// Characters that cannot be part of a URL in prose: whitespace, the bracket
/// pair the URL sits inside, and the punctuation that ends a sentence.
fn is_delim(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';'
        )
}

/// Trim the punctuation that prose hangs off the end of a link.
fn is_trailing(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '\'' | '"'
    )
}

/// The range, in **characters** (not bytes), of the URL containing `col`.
/// `None` when there is no URL there, or when the text found is not one.
///
/// Character offsets are the unit the editor works in — the rope, the widget's
/// columns and the caret are all characters — so a caller must not slice a
/// `&str` with this range directly. Use [`url_str`] for the text.
pub fn url_at(text: &str, col: usize) -> Option<Range<usize>> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || col > chars.len() {
        return None;
    }
    // A click on the character just past a URL still counts as on it, which is
    // where a caret sits after a click at the end.
    let anchor = if col < chars.len() && !is_delim(chars[col]) {
        col
    } else if col > 0 && !is_delim(chars[col - 1]) {
        col - 1
    } else {
        return None;
    };
    let mut start = anchor;
    while start > 0 && !is_delim(chars[start - 1]) {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < chars.len() && !is_delim(chars[end]) {
        end += 1;
    }
    // Trim prose punctuation off the end, then require a scheme at the front.
    while end > start && is_trailing(chars[end - 1]) {
        end -= 1;
    }
    if end <= start {
        return None;
    }
    let word: String = chars[start..end].iter().collect();
    let lower = word.to_lowercase();
    if SCHEMES.iter().any(|s| lower.starts_with(s)) {
        Some(start..end)
    } else {
        None
    }
}

/// The URL text at `col`, for a caller that wants the link rather than its
/// position. This is the safe way to read [`url_at`]'s result.
pub fn url_str(text: &str, col: usize) -> Option<String> {
    let r = url_at(text, col)?;
    Some(text.chars().skip(r.start).take(r.end - r.start).collect())
}

/// Is this character inside a URL on this line? A convenience for the caller
/// that wants to highlight links.
pub fn in_url(text: &str, col: usize) -> bool {
    url_at(text, col).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, col: usize) -> Option<String> {
        url_at(text, col).map(|r| text[r].to_string())
    }

    #[test]
    fn a_url_in_the_middle_of_a_line_is_found_from_any_column_in_it() {
        let line = "see https://example.com/a?b=1 for details";
        assert_eq!(at(line, 4), Some("https://example.com/a?b=1".into()));
        assert_eq!(at(line, 10), Some("https://example.com/a?b=1".into()));
        assert_eq!(at(line, 25), Some("https://example.com/a?b=1".into()));
        assert_eq!(at(line, 28), Some("https://example.com/a?b=1".into()));
    }

    #[test]
    fn a_click_outside_the_url_finds_nothing() {
        let line = "see https://example.com for details";
        assert_eq!(at(line, 0), None, "on the word 'see'");
        assert_eq!(at(line, 3), None, "in the middle of 'see'");
        assert_eq!(at(line, 30), None, "on 'details'");
    }

    #[test]
    fn a_click_just_past_the_end_still_counts_as_on_it() {
        let line = "x https://a.b";
        assert_eq!(at(line, 13), Some("https://a.b".into()), "one past the end");
    }

    #[test]
    fn every_scheme_counts_and_the_check_ignores_case() {
        assert_eq!(at("http://a.b", 0), Some("http://a.b".into()));
        assert_eq!(at("HTTPS://A.B", 3), Some("HTTPS://A.B".into()));
        assert_eq!(
            at("ftp://files.example/pub", 2),
            Some("ftp://files.example/pub".into())
        );
        assert_eq!(
            at("ftps://secure.example", 2),
            Some("ftps://secure.example".into())
        );
        assert_eq!(
            at("mail someone@example.com", 5),
            None,
            "an address with no scheme is not a link"
        );
        assert_eq!(
            at("mailto:someone@example.com", 5),
            Some("mailto:someone@example.com".into())
        );
    }

    #[test]
    fn a_bare_domain_is_not_a_link() {
        assert_eq!(at("www.example.com", 0), None, "no scheme, no link");
        assert_eq!(at("notes.txt", 3), None, "a file name is not a link");
        assert_eq!(at("a.b", 1), None, "nor is a dot");
    }

    #[test]
    fn punctuation_that_prose_hangs_off_the_end_is_not_part_of_it() {
        assert_eq!(at("read https://a.b.", 6), Some("https://a.b".into()));
        assert_eq!(at("read https://a.b,", 6), Some("https://a.b".into()));
        assert_eq!(at("(https://a.b)", 1), Some("https://a.b".into()));
        assert_eq!(at("go https://a.b!", 4), Some("https://a.b".into()));
        // A query string keeps its own punctuation.
        assert_eq!(
            at("https://a.b/p?x=1&y=2#frag", 0),
            Some("https://a.b/p?x=1&y=2#frag".into())
        );
    }

    #[test]
    fn a_url_inside_quotes_or_brackets_is_bounded_by_them() {
        assert_eq!(
            at("<a href=\"https://a.b/c\">x</a>", 10),
            Some("https://a.b/c".into())
        );
        assert_eq!(at("[https://a.b]", 2), Some("https://a.b".into()));
    }

    #[test]
    fn two_urls_on_one_line_are_found_separately() {
        let line = "https://a.b and https://c.d";
        assert_eq!(at(line, 0), Some("https://a.b".into()));
        assert_eq!(at(line, 20), Some("https://c.d".into()));
        assert_eq!(at(line, 13), None, "the word 'and' is not a link");
    }

    #[test]
    fn awkward_input_is_answered_not_panicked() {
        assert_eq!(at("", 0), None);
        assert_eq!(at("", 5), None);
        assert_eq!(at("https://a.b", 99), None, "a column past the line");
        assert_eq!(at(" ", 0), None);
        assert_eq!(
            at("https://", 2),
            Some("https://".into()),
            "a bare scheme is what is there"
        );
    }

    #[test]
    fn multibyte_text_is_counted_in_characters_not_bytes() {
        // The arrow and the u-umlaut are multi-byte in UTF-8, so a byte index
        // here would land the scan in the wrong place — and slicing the string
        // with the returned range would panic inside the arrow. `url_str` is
        // the way to read the answer.
        let line = "héllo → https://a.b/ü";
        assert_eq!(url_str(line, 9).as_deref(), Some("https://a.b/ü"));
        let r = url_at(line, 9).expect("the url");
        assert_eq!(r, 8..21, "character offsets, not byte offsets");
        assert!(in_url(line, 9));
        assert!(!in_url(line, 0));
    }

    #[test]
    fn the_range_is_in_characters_so_a_byte_slice_would_be_wrong() {
        // The same line in ASCII, for the contrast: the ranges differ because
        // the multibyte characters shift the byte offsets and not the columns.
        let ascii = "hello - https://a.b/u";
        assert_eq!(url_at(ascii, 9).expect("ascii url"), 8..21);
        let multi = "héllo → https://a.b/ü";
        assert_eq!(url_at(multi, 9).expect("multi url"), 8..21);
        assert_eq!(
            url_str(ascii, 9).as_deref(),
            Some("https://a.b/u"),
            "the same column finds the same shape of link"
        );
    }
}
