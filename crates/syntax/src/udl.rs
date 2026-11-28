// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! User-defined languages: Notepad++'s `userDefineLang.xml`.
//!
//! A UDL says which extensions a language owns, up to eight keyword lists,
//! comment and string delimiters, and the colour for each class. That is a
//! small language definition, so it is implemented directly here rather than
//! compiled into a syntect grammar: detection by extension, then a
//! line-at-a-time tokenizer that carries one piece of state — whether a block
//! comment is open.
//!
//! The supported subset is the part of the format that carries most weight:
//! `name`, `ext`, keyword lists `0`..`7`, the comment slots `00` (line),
//! `01`/`02` (block open/close) and `03`..`06` (two string pairs),
//! `caseIgnored`, and the style colours for default, comments, numbers,
//! instructions, operators and the keyword lists.

use std::sync::Arc;

use crate::engine::StyleRun;

/// A colour per styled class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UdlStyles {
    pub default: [u8; 3],
    pub line_comment: [u8; 3],
    pub block_comment: [u8; 3],
    pub number: [u8; 3],
    pub instruction: [u8; 3],
    pub operator: [u8; 3],
    pub string: [u8; 3],
    /// Colours for keyword lists 1..=8.
    pub keywords: [[u8; 3]; 8],
}

impl Default for UdlStyles {
    fn default() -> Self {
        // The base16-ocean palette syntect's default theme uses, so a UDL with
        // no style mapping still reads like the rest of the editor.
        Self {
            default: [0xc0, 0xc5, 0xcd],
            line_comment: [0x65, 0x73, 0x85],
            block_comment: [0x65, 0x73, 0x85],
            number: [0xef, 0x53, 0x50],
            instruction: [0xb2, 0x94, 0xde],
            operator: [0x8f, 0xbc, 0xff],
            string: [0xa3, 0xbe, 0x8c],
            keywords: [[0xeb, 0xcb, 0x8b]; 8],
        }
    }
}

/// One `<UserLang>` element.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserLang {
    pub name: String,
    /// File extensions this language owns, without dots.
    pub extensions: Vec<String>,
    /// Keyword lists 0..=7. List 0 is the "instruction" list.
    pub keywords: [Vec<String>; 8],
    pub line_comment: Option<String>,
    pub block_open: Option<String>,
    pub block_close: Option<String>,
    /// String delimiter pairs.
    pub strings: Vec<(String, String)>,
    pub case_insensitive: bool,
    pub styles: UdlStyles,
}

impl UserLang {
    pub fn owns_extension(&self, ext: &str) -> bool {
        self.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
    }

    fn keyword_list(&self, i: usize) -> &[String] {
        self.keywords.get(i).map(|k| k.as_slice()).unwrap_or(&[])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdlError {
    /// The XML did not parse.
    Malformed,
    /// A `<UserLang>` had no `name`.
    MissingName,
}

impl std::fmt::Display for UdlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "malformed userDefineLang.xml",
            Self::MissingName => "a UserLang element has no name",
        })
    }
}

impl std::error::Error for UdlError {}

/// Parse a `userDefineLang.xml` document.
/// Write languages back out in Notepad++'s `userDefineLang.xml` shape.
///
/// The reader accepts what Notepad++ writes; a writer that emits a shape the
/// reader does not accept would save a language that vanishes on the next start,
/// which is the worst possible failure for an editor - the user's work is gone and
/// the file looks fine. So the round trip is a test, not an assumption.
pub fn write_udl(langs: &[UserLang]) -> String {
    let mut out = String::from("<NotepadPlus>\n  <UserLangs>\n");
    for l in langs {
        out.push_str(&format!(
            "    <UserLang name=\"{}\" ext=\"{}\" udlVersion=\"2.1\">\n",
            esc(&l.name),
            esc(&l.extensions.join(" "))
        ));
        out.push_str("      <Global caseIgnored=\"no\" allowFoldOfComments=\"no\" foldCompact=\"no\" forcePureLC=\"0\" decimalSeparator=\"0\" />\n");
        out.push_str("      <Scoping>\n");
        // The comment slots are positional in Notepad++'s format: 00 line, 01
        // block open, 02 block close, then the string delimiter pairs.
        let mut slots: Vec<String> = vec![
            l.line_comment.clone().unwrap_or_default(),
            l.block_open.clone().unwrap_or_default(),
            l.block_close.clone().unwrap_or_default(),
        ];
        for (open, close) in &l.strings {
            slots.push(open.clone());
            slots.push(close.clone());
        }
        while slots.len() < 4 {
            slots.push(String::new());
        }
        // Notepad++ prefixes each slot with its two-digit index: `00; 01/* 02*/`.
        // The reader splits on that prefix, so bare values land in no slot at all -
        // the round-trip test caught the writer dropping every comment marker.
        let body = slots
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .map(|(i, s)| format!("{i:02}{}", esc(s)))
            .collect::<Vec<String>>()
            .join(" ");
        out.push_str(&format!(
            "        <Keywords name=\"Comments\">{body}</Keywords>\n"
        ));
        for (i, kw) in l.keywords.iter().enumerate() {
            if !kw.is_empty() {
                out.push_str(&format!(
                    "        <Keywords name=\"{i}\">{}</Keywords>\n",
                    esc(&kw.join(" "))
                ));
            }
        }
        out.push_str("      </Scoping>\n");
        out.push_str("    </UserLang>\n");
    }
    out.push_str("  </UserLangs>\n</NotepadPlus>\n");
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn parse_udl(xml: &str) -> Result<Vec<UserLang>, UdlError> {
    let doc = roxmltree::Document::parse(xml).map_err(|_| UdlError::Malformed)?;
    let mut out = Vec::new();
    for el in doc.descendants().filter(|n| n.has_tag_name("UserLang")) {
        let name = el
            .attribute("name")
            .filter(|s| !s.is_empty())
            .ok_or(UdlError::MissingName)?
            .to_string();
        let extensions = el
            .attribute("ext")
            .unwrap_or("")
            .split_whitespace()
            .map(|s| s.trim_start_matches('.').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let case_insensitive = el
            .descendants()
            .find(|n| n.has_tag_name("Global"))
            .and_then(|n| n.attribute("caseIgnored"))
            .is_some_and(|v| v == "yes" || v == "true" || v == "1");

        let mut keywords: [Vec<String>; 8] = std::array::from_fn(|_| Vec::new());
        let mut line_comment = None;
        let mut block_open = None;
        let mut block_close = None;
        let mut strings: Vec<(String, String)> = Vec::new();
        let mut styles = UdlStyles::default();

        for kw in el
            .descendants()
            .filter(|n| n.has_tag_name("Keywords") && n.text().is_some())
        {
            let list = kw.attribute("name").unwrap_or("");
            let body = kw.text().unwrap_or("");
            match list {
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" => {
                    let i = list.parse::<usize>().unwrap_or(0);
                    keywords[i] = body.split_whitespace().map(|s| s.to_string()).collect();
                }
                "Comments" => {
                    // Slots: 00 line, 01 block open, 02 block close, then
                    // 03/04 and 05/06 as string delimiter pairs.
                    let slots = parse_comment_slots(body);
                    line_comment = slots.first().cloned().flatten();
                    block_open = slots.get(1).cloned().flatten();
                    block_close = slots.get(2).cloned().flatten();
                    for (open, close) in [
                        (
                            slots.get(3).cloned().flatten(),
                            slots.get(4).cloned().flatten(),
                        ),
                        (
                            slots.get(5).cloned().flatten(),
                            slots.get(6).cloned().flatten(),
                        ),
                    ] {
                        if let (Some(o), Some(c)) = (open, close) {
                            strings.push((o, c));
                        }
                    }
                }
                _ => {}
            }
        }

        for sm in el.descendants().filter(|n| n.has_tag_name("StyleMapping")) {
            let Ok(num) = sm.attribute("num").unwrap_or("").parse::<usize>() else {
                continue;
            };
            let apply = sm
                .children()
                .find(|n| n.has_tag_name("ApplyStyle"))
                .or_else(|| {
                    if sm.has_attribute("textColor") {
                        Some(sm)
                    } else {
                        None
                    }
                });
            let Some(apply) = apply else { continue };
            let Some(color) = apply
                .attribute("textColor")
                .or_else(|| apply.attribute("fgColor"))
                .and_then(parse_hex_color)
            else {
                continue;
            };
            match num {
                0 => styles.default = color,
                1 => styles.line_comment = color,
                2 => styles.block_comment = color,
                3 => styles.number = color,
                4 => styles.instruction = color,
                5 => styles.operator = color,
                7..=14 => styles.keywords[num - 7] = color,
                16..=22 => styles.string = color,
                _ => {}
            }
        }

        out.push(UserLang {
            name,
            extensions,
            keywords,
            line_comment,
            block_open,
            block_close,
            strings,
            case_insensitive,
            styles,
        });
    }
    Ok(out)
}

/// `00# 01/* 02*/ 03&quot; 04&quot;` → a vector indexed by slot number.
fn parse_comment_slots(body: &str) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = Vec::new();
    for token in body.split_whitespace() {
        let (digits, rest) = split_leading_digits(token);
        let Ok(slot) = digits.parse::<usize>() else {
            continue;
        };
        let value = if rest.is_empty() {
            None
        } else {
            Some(rest.to_string())
        };
        while out.len() <= slot {
            out.push(None);
        }
        out[slot] = value;
    }
    out
}

fn split_leading_digits(token: &str) -> (&str, &str) {
    let i = token
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(token.len());
    (&token[..i], &token[i..])
}

fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Line-at-a-time highlighter for one UDL. It carries a single piece of state:
/// whether a block comment is open.
pub struct UdlHighlighter {
    lang: Arc<UserLang>,
    in_block: bool,
}

impl UdlHighlighter {
    pub fn new(lang: Arc<UserLang>) -> Self {
        Self {
            lang,
            in_block: false,
        }
    }

    pub fn lang(&self) -> &UserLang {
        &self.lang
    }

    pub fn highlight(&mut self, line: &str) -> Vec<StyleRun> {
        highlight_line(&self.lang, &mut self.in_block, line)
    }
}

fn eq(a: &str, b: &str, fold: bool) -> bool {
    if fold {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn highlight_line(lang: &UserLang, in_block: &mut bool, line: &str) -> Vec<StyleRun> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let fold = lang.case_insensitive;
    let st = &lang.styles;
    let mut runs: Vec<StyleRun> = Vec::new();
    let mut i = 0usize;

    // Continuation of a block comment opened on an earlier line.
    if *in_block {
        match find_from(&chars, lang.block_close.as_deref(), i, fold) {
            Some((at, len)) => {
                runs.push(StyleRun::plain(0, at + len, st.block_comment));
                *in_block = false;
                i = at + len;
            }
            None => {
                runs.push(StyleRun::plain(0, n, st.block_comment));
                return merge(runs);
            }
        }
    }

    while i < n {
        // Line comment: the rest of the line.
        if let Some(lc) = lang.line_comment.as_deref() {
            if !lc.is_empty() && starts_with(&chars, i, lc, fold) {
                runs.push(StyleRun::plain(i, n, st.line_comment));
                return merge(runs);
            }
        }
        // Block comment.
        if let (Some(open), Some(close)) = (lang.block_open.as_deref(), lang.block_close.as_deref())
        {
            if !open.is_empty() && starts_with(&chars, i, open, fold) {
                match find_from(&chars, Some(close), i + open.chars().count(), fold) {
                    Some((at, len)) => {
                        runs.push(StyleRun::plain(i, at + len, st.block_comment));
                        i = at + len;
                        continue;
                    }
                    None => {
                        runs.push(StyleRun::plain(i, n, st.block_comment));
                        *in_block = true;
                        return merge(runs);
                    }
                }
            }
        }
        // String delimiters.
        let mut matched_string = false;
        for (open, close) in &lang.strings {
            if open.is_empty() || !starts_with(&chars, i, open, fold) {
                continue;
            }
            let after = i + open.chars().count();
            match find_from(&chars, Some(close), after, fold) {
                Some((at, len)) => {
                    runs.push(StyleRun::plain(i, at + len, st.string));
                    i = at + len;
                }
                None => {
                    // Unterminated: colour to end of line, do not carry state.
                    runs.push(StyleRun::plain(i, n, st.string));
                    return merge(runs);
                }
            }
            matched_string = true;
            break;
        }
        if matched_string {
            continue;
        }

        let c = chars[i];
        if c.is_ascii_digit() {
            let mut j = i;
            if c == '0' && i + 1 < n && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
                j = i + 2;
                while j < n && (chars[j].is_ascii_hexdigit()) {
                    j += 1;
                }
            } else {
                while j < n && (chars[j].is_ascii_digit() || chars[j] == '.') {
                    j += 1;
                }
            }
            runs.push(StyleRun::plain(i, j, st.number));
            i = j;
            continue;
        }
        if is_word_char(c) {
            let mut j = i;
            while j < n && is_word_char(chars[j]) {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            let color = keyword_color(lang, &word, fold);
            runs.push(StyleRun::plain(i, j, color));
            i = j;
            continue;
        }
        // Operators: longest match from list 3.
        let op = longest_operator(lang, &chars, i, fold);
        if op > 0 {
            runs.push(StyleRun::plain(i, i + op, st.operator));
            i += op;
            continue;
        }
        runs.push(StyleRun::plain(i, i + 1, st.default));
        i += 1;
    }

    if runs.is_empty() {
        runs.push(StyleRun::plain(0, 0, st.default));
    }
    merge(runs)
}

fn keyword_color(lang: &UserLang, word: &str, fold: bool) -> [u8; 3] {
    if lang.keyword_list(0).iter().any(|k| eq(k, word, fold)) {
        return lang.styles.instruction;
    }
    for list in 1..8 {
        if lang.keyword_list(list).iter().any(|k| eq(k, word, fold)) {
            return lang.styles.keywords[list - 1];
        }
    }
    lang.styles.default
}

fn longest_operator(lang: &UserLang, chars: &[char], at: usize, fold: bool) -> usize {
    let mut best = 0usize;
    for op in lang.keyword_list(3) {
        let len = op.chars().count();
        if len == 0 || len <= best {
            continue;
        }
        if starts_with(chars, at, op, fold) {
            best = len;
        }
    }
    best
}

fn starts_with(chars: &[char], at: usize, pat: &str, fold: bool) -> bool {
    let p: Vec<char> = pat.chars().collect();
    if at + p.len() > chars.len() {
        return false;
    }
    for (k, pc) in p.iter().enumerate() {
        if !eq_char(chars[at + k], *pc, fold) {
            return false;
        }
    }
    true
}

fn eq_char(a: char, b: char, fold: bool) -> bool {
    if fold {
        a.eq_ignore_ascii_case(&b)
    } else {
        a == b
    }
}

fn find_from(chars: &[char], pat: Option<&str>, from: usize, fold: bool) -> Option<(usize, usize)> {
    let pat = pat?;
    if pat.is_empty() {
        return None;
    }
    let p: Vec<char> = pat.chars().collect();
    let mut i = from;
    while i + p.len() <= chars.len() {
        if starts_with(chars, i, pat, fold) {
            return Some((i, p.len()));
        }
        i += 1;
    }
    None
}

/// Merge adjacent runs that share a colour, and guarantee the line is covered.
fn merge(runs: Vec<StyleRun>) -> Vec<StyleRun> {
    let mut out: Vec<StyleRun> = Vec::with_capacity(runs.len());
    for r in runs {
        if r.start >= r.end {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end == r.start && last.fg == r.fg => last.end = r.end,
            _ => out.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<NotepadPlus>
    <UserLang name="Widget" ext="wg wgt" udlVersion="2.1">
        <Settings>
            <Global caseIgnored="yes" allowFoldOfComments="no" />
        </Settings>
        <KeywordLists>
            <Keywords name="0">widget panel</Keywords>
            <Keywords name="1">open close</Keywords>
            <Keywords name="3">=&gt; + -</Keywords>
            <Keywords name="4">0123456789</Keywords>
            <Keywords name="Comments">00// 01/* 02*/ 03&quot; 04&quot; 05&apos; 06&apos;</Keywords>
        </KeywordLists>
        <StyleMapping>
            <StyleMapping num="0"><ApplyStyle textColor="#C0C5CD" /></StyleMapping>
            <StyleMapping num="1"><ApplyStyle textColor="#657385" /></StyleMapping>
            <StyleMapping num="4"><ApplyStyle textColor="#B294DE" /></StyleMapping>
            <StyleMapping num="5"><ApplyStyle textColor="#8FBCFF" /></StyleMapping>
            <StyleMapping num="7"><ApplyStyle textColor="#EB CB8B" /></StyleMapping>
        </StyleMapping>
    </UserLang>
    <UserLang name="Plain2" ext="p2">
        <KeywordLists><Keywords name="0">alpha</Keywords></KeywordLists>
    </UserLang>
</NotepadPlus>
"##;

    fn langs() -> Vec<UserLang> {
        parse_udl(SAMPLE).expect("sample parses")
    }

    fn widget() -> Arc<UserLang> {
        Arc::new(langs().into_iter().find(|l| l.name == "Widget").unwrap())
    }

    #[test]
    fn parses_two_languages() {
        let ls = langs();
        assert_eq!(ls.len(), 2);
        let w = &ls[0];
        assert_eq!(w.name, "Widget");
        assert_eq!(w.extensions, vec!["wg", "wgt"]);
        assert!(w.case_insensitive);
        assert_eq!(w.keywords[0], vec!["widget", "panel"]);
        assert_eq!(w.keywords[1], vec!["open", "close"]);
        assert_eq!(w.keywords[3], vec!["=>", "+", "-"]);
        assert_eq!(ls[1].name, "Plain2");
        assert_eq!(ls[1].extensions, vec!["p2"]);
    }

    #[test]
    fn comment_slots_are_decoded() {
        let w = widget();
        assert_eq!(w.line_comment.as_deref(), Some("//"));
        assert_eq!(w.block_open.as_deref(), Some("/*"));
        assert_eq!(w.block_close.as_deref(), Some("*/"));
        assert_eq!(
            w.strings,
            vec![
                (String::from("\""), String::from("\"")),
                (String::from("'"), String::from("'"))
            ]
        );
    }

    #[test]
    fn style_colours_are_read() {
        let w = widget();
        assert_eq!(w.styles.instruction, [0xb2, 0x94, 0xde]);
        assert_eq!(w.styles.operator, [0x8f, 0xbc, 0xff]);
        assert_eq!(w.styles.line_comment, [0x65, 0x73, 0x85]);
        // A malformed colour ("#EB CB8B") leaves the default in place.
        assert_eq!(w.styles.keywords[0], UdlStyles::default().keywords[0]);
    }

    #[test]
    fn extension_detection() {
        let ls = langs();
        assert!(ls[0].owns_extension("wg"));
        assert!(
            ls[0].owns_extension("WGT"),
            "extension match is case-insensitive"
        );
        assert!(!ls[0].owns_extension("rs"));
        assert!(ls[1].owns_extension("p2"));
    }

    #[test]
    fn keywords_get_their_list_colour() {
        let mut h = UdlHighlighter::new(widget());
        let line = "widget open 42";
        let runs = h.highlight(line);
        let at = |needle: &str| line[..line.find(needle).unwrap()].chars().count();
        assert_eq!(
            runs.iter().find(|r| r.start == at("widget")).map(|r| r.fg),
            Some([0xb2, 0x94, 0xde]),
            "list 0 is the instruction list"
        );
        assert_eq!(
            runs.iter().find(|r| r.start == at("open")).map(|r| r.fg),
            Some(UdlStyles::default().keywords[0]),
            "list 1 gets the first keyword colour"
        );
        assert_eq!(
            runs.iter().find(|r| r.start == at("42")).map(|r| r.fg),
            Some(UdlStyles::default().number)
        );
    }

    #[test]
    fn case_insensitive_matching_follows_the_setting() {
        let mut h = UdlHighlighter::new(widget());
        let runs = h.highlight("WIDGET");
        assert_eq!(
            runs[0].fg,
            [0xb2, 0x94, 0xde],
            "caseIgnored=yes so WIDGET is an instruction"
        );
    }

    #[test]
    fn line_comment_colours_to_end_of_line() {
        let mut h = UdlHighlighter::new(widget());
        let runs = h.highlight("widget // note");
        let comment = runs.iter().find(|r| r.fg == [0x65, 0x73, 0x85]).unwrap();
        assert_eq!(comment.start, 7);
        assert_eq!(comment.end, "widget // note".chars().count());
    }

    #[test]
    fn block_comments_span_lines() {
        let mut h = UdlHighlighter::new(widget());
        let first = h.highlight("a /* open");
        assert_eq!(first.last().map(|r| r.fg), Some([0x65, 0x73, 0x85]));
        assert!(h.in_block, "the comment is still open");
        let second = h.highlight("still inside");
        assert_eq!(
            second.len(),
            1,
            "the whole continuation line is one comment run"
        );
        assert_eq!(second[0].fg, [0x65, 0x73, 0x85]);
        let third = h.highlight("*/ widget");
        assert!(!h.in_block, "the comment closed");
        assert_eq!(third[0].start, 0);
        assert_eq!(third[0].end, 2, "the closing */ is part of the comment");
        assert_eq!(
            third.iter().find(|r| r.start == 3).map(|r| r.fg),
            Some([0xb2, 0x94, 0xde]),
            "the keyword after the comment is styled"
        );
    }

    #[test]
    fn strings_are_one_run_and_do_not_leak() {
        let mut h = UdlHighlighter::new(widget());
        let line = "x = \"a // not a comment\" + y";
        let runs = h.highlight(line);
        let start = line.find('"').unwrap();
        let end = line.rfind('"').unwrap() + 1;
        let quote = runs.iter().find(|r| r.start == start).copied().unwrap();
        assert_eq!(
            (quote.start, quote.end),
            (start, end),
            "the string covers the // inside it"
        );
        assert_eq!(quote.fg, UdlStyles::default().string);
        assert!(!h.in_block);
    }

    #[test]
    fn operators_use_the_longest_match() {
        let mut h = UdlHighlighter::new(widget());
        let runs = h.highlight("a => b");
        let op = runs.iter().find(|r| r.start == 2).copied().unwrap();
        assert_eq!((op.start, op.end), (2, 4), "`=>` is one operator, not two");
        assert_eq!(op.fg, [0x8f, 0xbc, 0xff]);
    }

    #[test]
    fn runs_cover_the_line_exactly() {
        let mut h = UdlHighlighter::new(widget());
        for line in [
            "widget open 42 => x",
            "// only a comment",
            "/* block */ widget",
            "a \"str\" b",
            "",
            "日本語 widget",
        ] {
            let runs = h.highlight(line);
            let width = line.chars().count();
            if width == 0 {
                continue;
            }
            assert_eq!(runs.first().map(|r| r.start), Some(0), "line {line:?}");
            assert_eq!(runs.last().map(|r| r.end), Some(width), "line {line:?}");
            for pair in runs.windows(2) {
                assert_eq!(pair[0].end, pair[1].start, "line {line:?}: runs must tile");
            }
        }
    }

    #[test]
    fn a_language_with_no_keywords_still_paints() {
        let ls = langs();
        let plain = Arc::new(ls.iter().find(|l| l.name == "Plain2").unwrap().clone());
        let mut h = UdlHighlighter::new(plain);
        let runs = h.highlight("alpha beta");
        assert_eq!(runs.last().map(|r| r.end), Some(10));
    }

    #[test]
    fn malformed_xml_is_reported() {
        assert_eq!(
            parse_udl("<NotepadPlus><UserLang>").unwrap_err(),
            UdlError::Malformed
        );
        assert_eq!(
            parse_udl("<NotepadPlus><UserLang ext=\"x\"></UserLang></NotepadPlus>").unwrap_err(),
            UdlError::MissingName
        );
    }

    #[test]
    fn an_empty_document_yields_no_languages() {
        assert_eq!(parse_udl("<NotepadPlus></NotepadPlus>").unwrap(), vec![]);
    }
}

#[cfg(test)]
mod round_trip_tests {
    use super::{UserLang, parse_udl, write_udl};

    fn sample() -> UserLang {
        let mut lang = UserLang {
            name: "Widget".to_string(),
            extensions: vec!["wg".to_string(), "wg2".to_string()],
            line_comment: Some(";".to_string()),
            block_open: Some("/*".to_string()),
            block_close: Some("*/".to_string()),
            strings: vec![("\"".to_string(), "\"".to_string())],
            ..UserLang::default()
        };
        lang.keywords[0] = vec!["draw".to_string(), "fill".to_string()];
        lang.keywords[1] = vec!["red".to_string(), "green".to_string()];
        lang
    }

    #[test]
    fn a_saved_language_survives_the_round_trip() {
        // The reader accepts what Notepad++ writes. A writer that emits a shape the
        // reader does not accept saves a language that vanishes on the next start:
        // the user's work is gone and the file looks fine. That is the failure this
        // test exists to make impossible.
        let lang = sample();
        let xml = write_udl(std::slice::from_ref(&lang));
        let back = parse_udl(&xml).expect("the writer produced XML the reader rejects");
        assert_eq!(back.len(), 1, "one language in, {} out", back.len());
        let got = &back[0];
        assert_eq!(got.name, lang.name);
        assert_eq!(got.extensions, lang.extensions);
        assert_eq!(got.keywords[0], lang.keywords[0], "keyword list 0");
        assert_eq!(got.keywords[1], lang.keywords[1], "keyword list 1");
        assert_eq!(got.line_comment, lang.line_comment, "line comment");
        assert_eq!(got.block_open, lang.block_open, "block open");
        assert_eq!(got.block_close, lang.block_close, "block close");
        assert_eq!(got.strings, lang.strings, "string delimiters");
    }

    #[test]
    fn several_languages_survive() {
        let a = sample();
        let mut b = sample();
        b.name = "Gizmo".to_string();
        b.extensions = vec!["gz".to_string()];
        let xml = write_udl(&[a.clone(), b.clone()]);
        let back = parse_udl(&xml).expect("round trip");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Widget");
        assert_eq!(back[1].name, "Gizmo");
    }

    #[test]
    fn markup_in_a_name_does_not_break_the_file() {
        // A language called `C++ & <net>` is legal; unescaped, it makes the whole
        // file unparseable and every user-defined language disappears at once.
        let mut l = sample();
        l.name = "C++ & <net>".to_string();
        l.extensions = vec!["c++".to_string()];
        let xml = write_udl(&[l.clone()]);
        let back = parse_udl(&xml).expect("escaped XML parses");
        assert_eq!(back[0].name, l.name);
    }

    #[test]
    fn the_highlighter_agrees_after_the_round_trip() {
        // The point of saving is that the next session colours the file the same
        // way, so the comparison is the styles, not the fields.
        use super::UdlHighlighter;
        let lang = sample();
        let xml = write_udl(std::slice::from_ref(&lang));
        let mut back = parse_udl(&xml).expect("round trip");
        let src = "draw red ; note\nfill /* block */\n";
        let mut before = UdlHighlighter::new(std::sync::Arc::new(lang));
        let mut after = UdlHighlighter::new(std::sync::Arc::new(back.remove(0)));
        assert_eq!(before.highlight(src), after.highlight(src));
    }
}

#[cfg(test)]
mod shipped_shape_tests {
    use super::parse_udl;

    #[test]
    fn the_shape_the_writer_emits_carries_the_keywords() {
        // The live check found a Widget language detected by extension with its
        // block comment coloured and its keywords plain, so the keyword lists were
        // not reaching the language. This pins the exact document.
        let xml = r#"<NotepadPlus>
  <UserLangs>
    <UserLang name="Widget" ext="wg" udlVersion="2.1">
      <Global caseIgnored="no" allowFoldOfComments="no" foldCompact="no" forcePureLC="0" decimalSeparator="0" />
      <Scoping>
        <Keywords name="Comments">00; 01/* 02*/</Keywords>
        <Keywords name="0">draw fill</Keywords>
      </Scoping>
    </UserLang>
  </UserLangs>
</NotepadPlus>"#;
        let langs = parse_udl(xml).expect("parses");
        assert_eq!(langs.len(), 1);
        println!(
            "SHIPPED name={} exts={:?} kw0={:?} kw1={:?} lc={:?} bo={:?}",
            langs[0].name,
            langs[0].extensions,
            langs[0].keywords[0],
            langs[0].keywords[1],
            langs[0].line_comment,
            langs[0].block_open
        );
        assert_eq!(
            langs[0].keywords[0],
            vec!["draw".to_string(), "fill".to_string()]
        );
    }
}
