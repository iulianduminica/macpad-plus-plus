// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pattern compilation and matching.

use std::fmt;

use fancy_regex::{Regex, RegexBuilder};

/// One hit, in character offsets, `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: usize,
    pub end: usize,
}

impl Match {
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.end == self.start
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchError {
    /// The regular expression did not compile.
    BadPattern,
    /// The pattern is empty.
    EmptyPattern,
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadPattern => "invalid regular expression",
            Self::EmptyPattern => "empty search pattern",
        })
    }
}

impl std::error::Error for SearchError {}

/// How to interpret and match a pattern. Mirrors Notepad++'s Find dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    /// Notepad++ "In 256 characters of Windows-125x" is out of scope; the
    /// three real modes are plain, extended and regex.
    pub mode: MatchMode,
    /// Match only whole words.
    pub whole_word: bool,
    /// `.` also matches line breaks.
    pub dot_matches_all: bool,
    pub wrap: bool,
    pub backward: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            mode: MatchMode::Normal,
            whole_word: false,
            dot_matches_all: false,
            wrap: true,
            backward: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MatchMode {
    /// Literal text.
    #[default]
    Normal,
    /// Literal text with `\n`, `\r`, `\t`, `\0`, `\\`, `\/` escapes.
    Extended,
    /// Regular expression.
    Regex,
}

/// Turn Notepad++ extended escapes into the characters they stand for.
pub fn expand_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A compiled search pattern.
#[derive(Clone, Debug)]
pub enum Matcher {
    Literal {
        needle: Vec<char>,
        case_sensitive: bool,
        whole_word: bool,
        line_safe: bool,
    },
    Regex {
        re: Regex,
        whole_word: bool,
        line_safe: bool,
    },
}

/// True unless the pattern can plausibly match across a newline.
///
/// This is deliberately conservative: when it says false, the caller falls back
/// to searching the whole document as one string, which is slower but exact.
fn regex_is_line_safe(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    !p.contains('\n')
        && !lower.contains("(?s)")
        && !p.contains("\\s")
        && !p.contains("\\S")
        && !p.contains("\\h")
        && !p.contains("\\v")
        && !p.contains("\\n")
        && !p.contains("\\r")
        && !p.contains("\\p{")
        && !p.contains('[')
}

impl Matcher {
    /// Can this pattern be found by scanning one line at a time?
    pub fn line_safe(&self) -> bool {
        match self {
            Self::Literal { line_safe, .. } | Self::Regex { line_safe, .. } => *line_safe,
        }
    }

    pub fn build(pattern: &str, opts: &SearchOptions) -> Result<Self, SearchError> {
        if pattern.is_empty() {
            return Err(SearchError::EmptyPattern);
        }
        match opts.mode {
            MatchMode::Normal => Ok(Self::Literal {
                needle: pattern.chars().collect(),
                case_sensitive: opts.case_sensitive,
                whole_word: opts.whole_word,
                line_safe: !pattern.contains('\n'),
            }),
            MatchMode::Extended => Ok(Self::Literal {
                needle: expand_escapes(pattern).chars().collect(),
                case_sensitive: opts.case_sensitive,
                whole_word: opts.whole_word,
                // `\n` is a real newline in extended mode, so the needle can
                // span lines.
                line_safe: !expand_escapes(pattern).contains('\n'),
            }),
            MatchMode::Regex => {
                let mut builder = RegexBuilder::new(pattern);
                builder
                    .case_insensitive(!opts.case_sensitive)
                    .multi_line(true)
                    .dot_matches_new_line(opts.dot_matches_all);
                let re = builder.build().map_err(|_| SearchError::BadPattern)?;
                Ok(Self::Regex {
                    re,
                    whole_word: opts.whole_word,
                    line_safe: !opts.dot_matches_all && regex_is_line_safe(pattern),
                })
            }
        }
    }

    /// Find in one line, without building a character view of it.
    ///
    /// For an ASCII line and an ASCII needle, byte offsets are character
    /// offsets, so a byte scan answers the question. That is what makes
    /// scanning a whole large document cheap: no allocation per line.
    pub fn find_from_ascii(&self, text: &str, from: usize) -> Option<Match> {
        match self.ascii_needle() {
            Some(needle) if text.is_ascii() => scan_ascii(
                text.as_bytes(),
                needle,
                self.case_sensitive(),
                self.whole_word(),
                from,
            ),
            _ => self.find_from(text, from),
        }
    }

    /// The last match strictly before `from` in one line, allocation-free for
    /// ASCII.
    pub fn find_before_ascii(&self, text: &str, from: usize) -> Option<Match> {
        match self.ascii_needle() {
            Some(needle) if text.is_ascii() => {
                let mut best = None;
                let mut at = 0usize;
                while let Some(m) = scan_ascii(
                    text.as_bytes(),
                    needle,
                    self.case_sensitive(),
                    self.whole_word(),
                    at,
                ) {
                    // The match must lie entirely before `from`, as the
                    // whole-text path requires.
                    if m.end > from {
                        break;
                    }
                    best = Some(m);
                    at = m.end.max(m.start + 1);
                }
                best
            }
            _ => self.find_before(text, from),
        }
    }

    /// The needle, when this is a literal with an ASCII needle.
    fn ascii_needle(&self) -> Option<&[char]> {
        match self {
            Self::Literal { needle, .. } if needle.iter().all(char::is_ascii) => Some(needle),
            _ => None,
        }
    }

    fn case_sensitive(&self) -> bool {
        match self {
            Self::Literal { case_sensitive, .. } => *case_sensitive,
            // A regex carries its own case setting.
            Self::Regex { .. } => true,
        }
    }

    fn whole_word(&self) -> bool {
        match self {
            Self::Literal { whole_word, .. } | Self::Regex { whole_word, .. } => *whole_word,
        }
    }

    /// Find the first match at or after `from` (character offset).
    pub fn find_from(&self, text: &str, from: usize) -> Option<Match> {
        let chars: Vec<char> = text.chars().collect();
        let from = from.min(chars.len());
        match self {
            Self::Literal {
                needle,
                case_sensitive,
                whole_word,
                ..
            } => find_literal(&chars, needle, *case_sensitive, *whole_word, from),
            Self::Regex { re, whole_word, .. } => {
                let map = byte_to_char_map(text);
                let byte_from = char_to_byte(text, from);
                for caps in re.find_iter(&text[byte_from..]) {
                    let m = caps.ok()?;
                    if m.start() == m.end() {
                        // Skip zero-width matches so "Find Next" makes progress.
                        continue;
                    }
                    let start = map[byte_from + m.start()];
                    let end = map[byte_from + m.end()];
                    if *whole_word && !word_boundary(&chars, start, end) {
                        continue;
                    }
                    return Some(Match { start, end });
                }
                None
            }
        }
    }

    /// Find the last match strictly before `from` (character offset).
    pub fn find_before(&self, text: &str, from: usize) -> Option<Match> {
        let chars: Vec<char> = text.chars().collect();
        let from = from.min(chars.len());
        match self {
            Self::Literal {
                needle,
                case_sensitive,
                whole_word,
                ..
            } => {
                let mut best = None;
                let mut i = 0usize;
                while i + needle.len() <= from {
                    match literal_at(&chars, i, needle, *case_sensitive, *whole_word) {
                        Some(m) if m.end <= from => {
                            best = Some(m);
                            i = m.end;
                        }
                        Some(_) => break,
                        None => i += 1,
                    }
                }
                best
            }
            Self::Regex { re, whole_word, .. } => {
                let map = byte_to_char_map(text);
                let byte_from = char_to_byte(text, from);
                let mut best = None;
                for caps in re.find_iter(&text[..byte_from]) {
                    let m = caps.ok()?;
                    if m.start() == m.end() {
                        continue;
                    }
                    let start = map[m.start()];
                    let end = map[m.end()];
                    if end > from {
                        continue;
                    }
                    if *whole_word && !word_boundary(&chars, start, end) {
                        continue;
                    }
                    best = Some(Match { start, end });
                }
                best
            }
        }
    }

    /// Every non-overlapping match, in one pass over the text.
    ///
    /// This does not call `find_from` in a loop: that would rebuild the
    /// character view of the whole document once per match, which on a
    /// 200 000-line file with tens of thousands of hits costs minutes.
    pub fn find_all(&self, text: &str) -> Vec<Match> {
        const CAP: usize = 1_000_000;
        match self {
            Self::Literal {
                needle,
                case_sensitive,
                whole_word,
                ..
            } => {
                let chars: Vec<char> = text.chars().collect();
                let mut out = Vec::new();
                let mut from = 0usize;
                while let Some(m) = find_literal(&chars, needle, *case_sensitive, *whole_word, from)
                {
                    out.push(m);
                    from = m.end.max(m.start + 1);
                    if out.len() >= CAP {
                        break;
                    }
                }
                out
            }
            Self::Regex { re, whole_word, .. } => {
                let map = byte_to_char_map(text);
                let chars: Vec<char> = text.chars().collect();
                let mut out = Vec::new();
                for caps in re.find_iter(text) {
                    let Some(m) = caps.ok() else { break };
                    if m.start() == m.end() {
                        continue; // zero-width: counting these is never useful
                    }
                    let hit = Match {
                        start: map[m.start()],
                        end: map[m.end()],
                    };
                    if *whole_word && !word_boundary(&chars, hit.start, hit.end) {
                        continue;
                    }
                    out.push(hit);
                    if out.len() >= CAP {
                        break;
                    }
                }
                out
            }
        }
    }

    /// Replace every match. Returns the new text and the number of replacements.
    ///
    /// For regex patterns, `$1`..`$99` and `\1`..`\99` expand to capture
    /// groups; for literal patterns only the escapes are honoured.
    pub fn replace_all(
        &self,
        text: &str,
        replacement: &str,
        opts: &ReplaceOptions,
    ) -> (String, usize) {
        let parts = self.replacements(text, replacement, opts);
        if parts.is_empty() {
            return (text.to_string(), 0);
        }
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut from = 0usize;
        for (hit, expanded) in &parts {
            out.extend(chars[from..hit.start].iter());
            out.push_str(expanded);
            from = hit.end;
        }
        out.extend(chars[from..].iter());
        (out, parts.len())
    }

    /// Every match paired with its expanded replacement, ascending, non
    /// overlapping. A document applies these as one undo step.
    pub fn replacements(
        &self,
        text: &str,
        tpl: &str,
        opts: &ReplaceOptions,
    ) -> Vec<(Match, String)> {
        match self {
            Self::Regex { re, whole_word, .. } => {
                let map = byte_to_char_map(text);
                let chars: Vec<char> = text.chars().collect();
                let mut out = Vec::new();
                for caps in re.captures_iter(text) {
                    let Ok(caps) = caps else { break };
                    let Some(m0) = caps.get(0) else { break };
                    if m0.start() == m0.end() {
                        continue; // zero-width: nothing to replace
                    }
                    let hit = Match {
                        start: map[m0.start()],
                        end: map[m0.end()],
                    };
                    if *whole_word && !word_boundary(&chars, hit.start, hit.end) {
                        continue;
                    }
                    out.push((hit, expand_tpl(tpl, &caps, opts)));
                    if out.len() >= 1_000_000 {
                        break;
                    }
                }
                out
            }
            _ => {
                let mut out = Vec::new();
                let mut from = 0usize;
                while let Some(hit) = self.find_from(text, from) {
                    out.push((hit, expand_replacement(tpl, opts)));
                    from = hit.end.max(hit.start + 1);
                    if out.len() >= 1_000_000 {
                        break;
                    }
                }
                out
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ReplaceOptions {
    /// Interpret `\n`, `\t`, `\1`..`\9` in the replacement.
    pub mode: MatchMode,
}

/// Expand `$0`/`$1`.. and `\0`/`\1`.. group references plus escapes.
fn expand_tpl(tpl: &str, caps: &fancy_regex::Captures<'_, str>, opts: &ReplaceOptions) -> String {
    let mut out = String::with_capacity(tpl.len());
    let mut chars = tpl.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('\\') => out.push('\\'),
                Some(d) if d.is_ascii_digit() => {
                    let n = group_number(d, &mut chars);
                    push_group(&mut out, caps, n);
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
            continue;
        }
        if c == '$' {
            // `$1`, `${1}`, `$0` for the whole match.
            let braced = chars.peek() == Some(&'{');
            if braced {
                chars.next();
            }
            if let Some(&d) = chars.peek() {
                if d.is_ascii_digit() {
                    chars.next();
                    let n = group_number(d, &mut chars);
                    if braced && chars.peek() == Some(&'}') {
                        chars.next();
                    }
                    push_group(&mut out, caps, n);
                    continue;
                }
            }
            out.push('$');
            if braced {
                out.push('{');
            }
            continue;
        }
        out.push(c);
    }
    let _ = opts;
    out
}

fn group_number(first: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> usize {
    let mut n = first as usize - '0' as usize;
    while let Some(&d) = chars.peek() {
        if !d.is_ascii_digit() {
            break;
        }
        let candidate = n * 10 + (d as usize - '0' as usize);
        if candidate > 99 {
            break;
        }
        chars.next();
        n = candidate;
    }
    n
}

fn push_group(out: &mut String, caps: &fancy_regex::Captures<'_, str>, n: usize) {
    if let Some(m) = caps.get(n) {
        out.push_str(m.as_str());
    }
}

/// Expand escapes in a replacement for a literal search (no groups exist).
pub fn expand_replacement(tpl: &str, opts: &ReplaceOptions) -> String {
    let mut out = String::with_capacity(tpl.len());
    let mut chars = tpl.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
            continue;
        }
        out.push(c);
    }
    let _ = opts;
    out
}

/// A byte scan for an ASCII needle inside ASCII text: no allocation per line,
/// and byte offsets are character offsets.
fn scan_ascii(
    text: &[u8],
    needle: &[char],
    case_sensitive: bool,
    whole_word: bool,
    from: usize,
) -> Option<Match> {
    let n = needle.len();
    if n == 0 || from.saturating_add(n) > text.len() {
        return None;
    }
    let first = needle[0] as u8;
    let mut i = from;
    while i + n <= text.len() {
        let head = if case_sensitive {
            text[i] == first
        } else {
            text[i].eq_ignore_ascii_case(&first)
        };
        if head
            && text[i..i + n].iter().zip(needle.iter()).all(|(b, c)| {
                let cb = *c as u8;
                if case_sensitive {
                    *b == cb
                } else {
                    b.eq_ignore_ascii_case(&cb)
                }
            })
        {
            let end = i + n;
            if !whole_word || ascii_word_boundary(text, i, end) {
                return Some(Match { start: i, end });
            }
        }
        i += 1;
    }
    None
}

fn ascii_word_boundary(text: &[u8], start: usize, end: usize) -> bool {
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    (start == 0 || !is_word(text[start - 1])) && (end >= text.len() || !is_word(text[end]))
}

fn literal_at(
    text: &[char],
    at: usize,
    needle: &[char],
    case_sensitive: bool,
    whole_word: bool,
) -> Option<Match> {
    if needle.is_empty() || at + needle.len() > text.len() {
        return None;
    }
    let ok = if case_sensitive {
        text[at..at + needle.len()] == *needle
    } else {
        // Char by char, no allocation. Building lowercase Strings here costs
        // millions of allocations when scanning a multi-megabyte document.
        text[at..at + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| char_eq_fold(*a, *b))
    };
    if !ok {
        return None;
    }
    let end = at + needle.len();
    if whole_word && !word_boundary(text, at, end) {
        return None;
    }
    Some(Match { start: at, end })
}

/// Case-insensitive `char` equality without allocating. ASCII takes the fast
/// path; anything else falls back to the Unicode lowercase mapping, which can
/// expand to more than one character.
fn char_eq_fold(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    a.to_lowercase().eq(b.to_lowercase())
}

fn find_literal(
    text: &[char],
    needle: &[char],
    case_sensitive: bool,
    whole_word: bool,
    from: usize,
) -> Option<Match> {
    if needle.is_empty() {
        return None;
    }
    // Prefilter on the first character: the full comparison only runs where
    // that already matches, which is the difference between scanning a
    // document and scanning it six times over.
    let first = needle[0];
    let first_folded = !case_sensitive;
    let mut i = from;
    while i + needle.len() <= text.len() {
        let c = text[i];
        let head = if c == first {
            true
        } else if first_folded {
            char_eq_fold(c, first)
        } else {
            false
        };
        if head {
            if let Some(m) = literal_at(text, i, needle, case_sensitive, whole_word) {
                return Some(m);
            }
        }
        i += 1;
    }
    None
}

fn word_boundary(text: &[char], start: usize, end: usize) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let before_ok = start == 0 || !is_word(text[start - 1]);
    let after_ok = end >= text.len() || !is_word(text[end]);
    before_ok && after_ok
}

/// `map[byte_index] == char_index` for every byte offset in `s`, plus a final
/// entry for `s.len()`.
fn byte_to_char_map(s: &str) -> Vec<usize> {
    let mut map = vec![0usize; s.len() + 1];
    let mut ci = 0usize;
    for (bi, _) in s.char_indices() {
        map[bi] = ci;
        ci += 1;
    }
    map[s.len()] = ci;
    // Fill the interior bytes of multi-byte characters with the index of the
    // character they belong to.
    let mut last = 0usize;
    for b in map.iter_mut() {
        if *b == 0 && last != 0 {
            *b = last;
        }
        last = *b;
    }
    map[s.len()] = ci;
    map
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(mode: MatchMode, case: bool) -> SearchOptions {
        SearchOptions {
            case_sensitive: case,
            mode,
            ..Default::default()
        }
    }

    #[test]
    fn literal_case_insensitive_by_default() {
        let m = Matcher::build("Hello", &opts(MatchMode::Normal, false)).unwrap();
        let hits = m.find_all("say hello, HELLO!");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0], Match { start: 4, end: 9 });
    }

    #[test]
    fn literal_case_sensitive() {
        let m = Matcher::build("Hello", &opts(MatchMode::Normal, true)).unwrap();
        assert_eq!(m.find_all("say hello, HELLO!").len(), 0);
        assert_eq!(m.find_all("say Hello").len(), 1);
    }

    #[test]
    fn extended_escapes_match_newlines() {
        let m = Matcher::build("a\\nb", &opts(MatchMode::Extended, true)).unwrap();
        let hits = m.find_all("x\na\nb\n");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0], Match { start: 2, end: 5 });
    }

    #[test]
    fn regex_groups_and_unicode_offsets() {
        let m = Matcher::build(r"\d+", &opts(MatchMode::Regex, true)).unwrap();
        let hits = m.find_all("αβ12 γ3");
        assert_eq!(
            hits,
            vec![Match { start: 2, end: 4 }, Match { start: 6, end: 7 }]
        );
    }

    #[test]
    fn regex_lookaround_works() {
        // Boost regex supports lookbehind; the plain `regex` crate does not.
        let m = Matcher::build(r"(?<=\$)\d+", &opts(MatchMode::Regex, true)).unwrap();
        let hits = m.find_all("price $42 and 7");
        assert_eq!(hits, vec![Match { start: 7, end: 9 }]);
    }

    #[test]
    fn zero_width_matches_do_not_stall_find_next() {
        let m = Matcher::build(r"x*", &opts(MatchMode::Regex, true)).unwrap();
        let first = m.find_from("yyxy", 0).unwrap();
        assert_eq!(first, Match { start: 2, end: 3 });
    }

    #[test]
    fn find_before_walks_backwards() {
        let m = Matcher::build("ab", &opts(MatchMode::Normal, true)).unwrap();
        assert_eq!(
            m.find_before("ab ab ab", 6),
            Some(Match { start: 3, end: 5 })
        );
        assert_eq!(
            m.find_before("ab ab ab", 2),
            Some(Match { start: 0, end: 2 })
        );
        assert_eq!(m.find_before("ab ab ab", 1), None);
    }

    #[test]
    fn replace_all_with_groups() {
        let m = Matcher::build(r"(\w+)\s(\w+)", &opts(MatchMode::Regex, true)).unwrap();
        let (out, n) = m.replace_all("a b\nc d", "$2 $1", &ReplaceOptions::default());
        assert_eq!(n, 2);
        assert_eq!(out, "b a\nd c");
    }

    #[test]
    fn replace_braced_group() {
        let m = Matcher::build(r"\w+", &opts(MatchMode::Regex, true)).unwrap();
        let (out, n) = m.replace_all("ab cd", "[${0}]", &ReplaceOptions::default());
        assert_eq!(n, 2);
        assert_eq!(out, "[ab] [cd]");
    }

    #[test]
    fn replace_extended_newline() {
        let m = Matcher::build("X", &opts(MatchMode::Normal, true)).unwrap();
        let (out, n) = m.replace_all(
            "aXb",
            "\\n",
            &ReplaceOptions {
                mode: MatchMode::Extended,
            },
        );
        assert_eq!(n, 1);
        assert_eq!(out, "a\nb");
    }

    #[test]
    fn bad_regex_is_reported() {
        let err = Matcher::build("(", &opts(MatchMode::Regex, true)).unwrap_err();
        assert_eq!(err, SearchError::BadPattern);
        let err = Matcher::build("", &opts(MatchMode::Normal, true)).unwrap_err();
        assert_eq!(err, SearchError::EmptyPattern);
    }

    #[test]
    fn whole_word_option_is_respected() {
        let m = Matcher::build(
            "cat",
            &SearchOptions {
                case_sensitive: true,
                whole_word: true,
                ..Default::default()
            },
        )
        .unwrap();
        let hits = m.find_all("cat catalog cat, the cat.");
        assert_eq!(hits.len(), 3, "catalog must not match");
    }

    #[test]
    fn whole_word_option_works_for_regex() {
        let m = Matcher::build(
            r"\d+",
            &SearchOptions {
                case_sensitive: true,
                mode: MatchMode::Regex,
                whole_word: true,
                ..Default::default()
            },
        )
        .unwrap();
        let hits = m.find_all("v1 and 42 and x99");
        assert_eq!(hits.len(), 1, "only the standalone number matches");
    }

    #[test]
    fn expand_escapes_passes_unknown_sequences_through() {
        assert_eq!(expand_escapes(r"a\nb\tc\\d\e"), "a\nb\tc\\d\\e");
    }
}
