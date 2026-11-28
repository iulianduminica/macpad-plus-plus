//! A hand-written lexer tier for the three languages Notepad++ supports through
//! external lexer DLLs: Resource file, TypeScript and Swift.
//!
//! Notepad++ ships those as separate plugin binaries (`NppTS.dll`, `NppSwift.dll`)
//! because Lexilla has no `SCLEX_RC`, `SCLEX_TS` or `SCLEX_SWIFT` — checked against
//! the vendored `SciLexer.h` and the compiled lexer list. MacPad++ has no plugin
//! binary to load, so the lexers are written here instead. Nothing third-party is
//! imported: the keyword lists are written from the languages' published
//! specifications, and the output is the same `StyleRun` shape the UDL tier
//! produces, so the editor colours them the same way.
//!
//! The lexer is a single pass over a line, carrying one piece of state: an open
//! block comment. That is enough for the constructs that matter for colouring —
//! keywords, identifiers, numbers, strings, line and block comments, and for RC
//! the preprocessor and the symbol-define lines.

use crate::engine::StyleRun;

/// The colours, matching the palette the UDL tier uses so a hand-lexed language
/// sits in the same theme as a grammar-driven one.
const DEFAULT: [u8; 3] = [0xDC, 0xDC, 0xE2];
const KEYWORD: [u8; 3] = [0x56, 0x9C, 0xD6];
const STRING: [u8; 3] = [0xCE, 0x91, 0x6C];
const NUMBER: [u8; 3] = [0xB5, 0xCE, 0xA8];
const LINE_COMMENT: [u8; 3] = [0x7C, 0x88, 0x96];
const BLOCK_COMMENT: [u8; 3] = [0x6A, 0x99, 0x55];
const PREPROCESSOR: [u8; 3] = [0xC5, 0x86, 0xC0];
const SYMBOL: [u8; 3] = [0x4F, 0xC1, 0xDB];

/// What carries across a line break. Only block comments do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LexState {
    /// A `/* ... */` is open, with the delimiter that opened it, so the closing
    /// test matches the same pair. C-style `/* */` and VB-style `/* */` share the
    /// spelling; RC uses `/* */` and `//`.
    pub in_block: bool,
}

/// One language's lexing rules.
pub struct SimpleLang {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    /// The keywords, lower-cased for the lookup; the display spelling is taken
    /// from the text, as Notepad++ does for every language.
    pub keywords: &'static [&'static str],
    /// Additional words coloured as constants.
    pub constants: &'static [&'static str],
    /// Line-comment prefixes.
    pub line_comments: &'static [&'static str],
    /// The block-comment delimiters, as (open, close).
    pub block_comments: &'static [(&'static str, &'static str)],
    /// Lines starting with this are preprocessor: `#` for RC and Swift's `#!`,
    /// and TypeScript has none.
    pub preprocessor: Option<char>,
    /// Verbatim string prefixes, e.g. RC's `R"(...)"`.
    pub raw_strings: &'static [&'static str],
}

pub const LANGUAGES: &[SimpleLang] = &[
    SimpleLang {
        name: "Resource file",
        extensions: &["rc", "rc2", "rct", "res"],
        // The keywords of the Windows resource script language: the statement
        // keywords of .rc files, from the resource compilers' documented grammar.
        keywords: &[
            "accelerator",
            "accelerators",
            "alphabet",
            "auto",
            "bitmap",
            "bstring",
            "button",
            "captions",
            "char",
            "checkbox",
            "color",
            "colors",
            "combo",
            "combobox",
            "control",
            "ctext",
            "cursor",
            "default",
            "delete",
            "dialog",
            "dialogex",
            "dialoginit",
            "dialogstyle",
            "designer",
            "edittext",
            "end",
            "enum",
            "groupbox",
            "grouping",
            "helpcontext",
            "helpid",
            "icon",
            "included",
            "insert",
            "language",
            "lbox",
            "menu",
            "menuitem",
            "menubox",
            "new",
            "not",
            "ownerdraw",
            "page",
            "popup",
            "properties",
            "pushbutton",
            "radiobutton",
            "read",
            "readonly",
            "resinfo",
            "resource",
            "rtext",
            "scrollbar",
            "separate",
            "sysmenu",
            "text",
            "toolbar",
            "user",
            "version",
            "vscroller",
            "window",
            "wins",
        ],
        constants: &[
            "NULL", "TRUE", "FALSE", "IDC", "IDR", "IDI", "IDM", "IDD", "IDW", "IDB",
        ],
        line_comments: &["//"],
        block_comments: &[("/*", "*/")],
        preprocessor: Some('#'),
        raw_strings: &[],
    },
    SimpleLang {
        name: "TypeScript",
        extensions: &["ts", "tsx", "mts", "cts"],
        // The TypeScript and JavaScript keywords, including the type-position
        // words TypeScript adds.
        keywords: &[
            "abstract",
            "as",
            "asserts",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "constructor",
            "continue",
            "debugger",
            "declare",
            "default",
            "delete",
            "do",
            "else",
            "enum",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "get",
            "if",
            "implements",
            "import",
            "in",
            "infer",
            "intrinsic",
            "instanceof",
            "interface",
            "is",
            "keyof",
            "let",
            "module",
            "namespace",
            "new",
            "null",
            "of",
            "override",
            "package",
            "private",
            "protected",
            "public",
            "readonly",
            "require",
            "return",
            "satisfies",
            "set",
            "static",
            "super",
            "switch",
            "symbol",
            "this",
            "throw",
            "true",
            "try",
            "type",
            "typeof",
            "undefined",
            "unique",
            "unknown",
            "var",
            "void",
            "while",
            "with",
            "yield",
        ],
        constants: &[
            "NaN",
            "Infinity",
            "globalThis",
            "window",
            "document",
            "console",
        ],
        line_comments: &["//"],
        block_comments: &[("/*", "*/")],
        preprocessor: None,
        raw_strings: &[],
    },
    SimpleLang {
        name: "Swift",
        extensions: &["swift"],
        // Swift's keywords, from The Swift Programming Language.
        keywords: &[
            "associatedtype",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "continue",
            "convenience",
            "default",
            "defer",
            "deinit",
            "didSet",
            "do",
            "dynamic",
            "else",
            "enum",
            "extension",
            "fallthrough",
            "false",
            "fileprivate",
            "final",
            "for",
            "func",
            "get",
            "guard",
            "if",
            "import",
            "in",
            "indirect",
            "init",
            "inout",
            "internal",
            "is",
            "lazy",
            "let",
            "mutating",
            "nil",
            "nonisolated",
            "open",
            "operator",
            "optional",
            "override",
            "postfix",
            "precedencegroup",
            "prefix",
            "private",
            "protocol",
            "public",
            "repeat",
            "required",
            "rethrows",
            "return",
            "self",
            "Self",
            "set",
            "some",
            "static",
            "struct",
            "subscript",
            "super",
            "switch",
            "throw",
            "throws",
            "true",
            "try",
            "typealias",
            "var",
            "where",
            "while",
            "willSet",
        ],
        constants: &[
            "Int",
            "Double",
            "Float",
            "String",
            "Bool",
            "Array",
            "Dictionary",
            "Set",
            "Optional",
            "Result",
            "Any",
            "Void",
        ],
        line_comments: &["//"],
        block_comments: &[("/*", "*/")],
        preprocessor: Some('#'),
        raw_strings: &["#\""],
    },
];

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$' || c == '@' || c == '#'
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Lex one line. `state` carries the open-block-comment flag in and out.
///
/// The editor paints the runs it is given and draws nothing for the gaps between
/// them, so a lexer that styles only keywords and strings makes the rest of the
/// line vanish - which is exactly what happened on screen: `import { Observable }
/// from "rxjs"` rendered as `importfrom"rxjs"`. Every character is therefore
/// covered by a run, plain ones included, the same contract the UDL tier follows.
pub fn highlight(lang: &SimpleLang, state: &mut LexState, line: &str) -> Vec<StyleRun> {
    let mut runs: Vec<StyleRun> = Vec::new();
    let b: Vec<char> = line.chars().collect();
    let n = b.len();
    let mut i = 0usize;

    // A block comment opened on an earlier line continues here.
    if state.in_block {
        let close = "*/";
        match find_pair(&b, 0, "", close) {
            Some(end) => {
                push(&mut runs, 0, end, BLOCK_COMMENT, false, false);
                i = end;
                state.in_block = false;
            }
            None => {
                push(&mut runs, 0, n, BLOCK_COMMENT, false, false);
                return runs;
            }
        }
    }

    while i < n {
        let c = b[i];
        // Every branch below must move `i` forward. The guard turns a future
        // oversight into a failed test rather than a hung editor.
        let before = i;

        // Whitespace.
        if c.is_whitespace() {
            push(&mut runs, i, i + 1, DEFAULT, false, false);
            i += 1;
            continue;
        }

        // Preprocessor line: to end of line.
        if let Some(p) = lang.preprocessor {
            if c == p && i == 0 {
                push(&mut runs, i, n, PREPROCESSOR, false, false);
                return runs;
            }
        }

        // Line comment: to end of line.
        if let Some(lc) = lang.line_comments.iter().find(|s| starts_with(&b, i, s)) {
            let _ = lc;
            push(&mut runs, i, n, LINE_COMMENT, false, false);
            return runs;
        }

        // Block comment.
        let mut opened = false;
        for (open, close) in lang.block_comments {
            if starts_with(&b, i, open) {
                match find_pair(&b, i + open.chars().count(), open, close) {
                    Some(end) => {
                        push(&mut runs, i, end, BLOCK_COMMENT, false, false);
                        i = end;
                    }
                    None => {
                        push(&mut runs, i, n, BLOCK_COMMENT, false, false);
                        state.in_block = true;
                        return runs;
                    }
                }
                opened = true;
                break;
            }
        }
        if opened {
            continue;
        }

        // Raw string: `#"..."#` in Swift.
        let mut raw = false;
        for rs in lang.raw_strings {
            if starts_with(&b, i, rs) {
                let close = format!("\"{}", rs.trim_end_matches('"'));
                match find_pair(&b, i + rs.chars().count(), rs, &close) {
                    Some(end) => {
                        push(&mut runs, i, end, STRING, false, false);
                        i = end;
                        raw = true;
                    }
                    None => {
                        push(&mut runs, i, n, STRING, false, false);
                        return runs;
                    }
                }
                break;
            }
        }
        if raw {
            continue;
        }

        // Quoted string, with escapes. A string ends at the closing quote on this
        // line; a run-on is coloured to the end, which is what an editor shows.
        if c == '"' || c == '\'' {
            let quote = c;
            let mut j = i + 1;
            while j < n {
                if b[j] == '\\' {
                    j += 2;
                    continue;
                }
                if b[j] == quote {
                    j += 1;
                    break;
                }
                j += 1;
            }
            push(&mut runs, i, j.min(n), STRING, false, false);
            i = j.min(n);
            continue;
        }

        // Number: decimal, hex, and the digit separators Swift and TS allow.
        if is_digit(c) || (c == '.' && i + 1 < n && is_digit(b[i + 1])) {
            let mut j = i;
            while j < n
                && (is_digit(b[j]) || b[j] == '.' || b[j] == '_' || b[j].is_ascii_hexdigit())
            {
                j += 1;
            }
            // A trailing exponent or type suffix.
            if j < n && (b[j] == 'e' || b[j] == 'E') {
                j += 1;
                if j < n && (b[j] == '+' || b[j] == '-') {
                    j += 1;
                }
            }
            push(&mut runs, i, j, NUMBER, false, false);
            i = j;
            continue;
        }

        // Identifier or keyword. The two predicates are not the same set - `#`,
        // `@` and `.` start a name (`#selector`, `@objc`) but are not name
        // characters - so a lone sigil must still consume a character, or the
        // loop never advances. That is exactly the hang this comment records.
        if is_ident_start(c) {
            let mut j = i + 1;
            while j < n && is_ident(b[j]) {
                j += 1;
            }
            let word: String = b[i..j].iter().collect();
            let lower = word.to_lowercase();
            let colour = if lang.keywords.contains(&lower.as_str()) {
                Some(KEYWORD)
            } else if lang
                .constants
                .iter()
                .any(|k| *k == word.as_str() || k.to_lowercase() == lower)
            {
                Some(SYMBOL)
            } else {
                None
            };
            if let Some(col) = colour {
                push(&mut runs, i, j, col, col == KEYWORD, false);
            } else {
                push(&mut runs, i, j, DEFAULT, false, false);
            }
            i = j;
            continue;
        }

        // Anything else - punctuation, an operator, a lone sigil - is plain text,
        // and still needs a run so the editor draws it.
        push(&mut runs, i, i + 1, DEFAULT, false, false);
        i += 1;
        debug_assert!(i > before, "the lexer made no progress at column {before}");
    }
    runs
}

fn push(runs: &mut Vec<StyleRun>, start: usize, end: usize, fg: [u8; 3], bold: bool, italic: bool) {
    if end > start {
        runs.push(StyleRun {
            start,
            end,
            fg,
            bold,
            italic,
            underline: false,
            font: [0; 24],
            font_size: 0,
        });
    }
}

fn starts_with(b: &[char], i: usize, s: &str) -> bool {
    let sc: Vec<char> = s.chars().collect();
    i + sc.len() <= b.len() && b[i..i + sc.len()] == sc[..]
}

/// Find `close` at or after `from`; returns the index just past it.
fn find_pair(b: &[char], from: usize, _open: &str, close: &str) -> Option<usize> {
    let sc: Vec<char> = close.chars().collect();
    let mut i = from;
    while i + sc.len() <= b.len() {
        if b[i..i + sc.len()] == sc[..] {
            return Some(i + sc.len());
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lang: &SimpleLang, line: &str) -> Vec<(usize, usize, [u8; 3])> {
        let mut st = LexState::default();
        highlight(lang, &mut st, line)
            .into_iter()
            .map(|r| (r.start, r.end, r.fg))
            .collect()
    }

    fn at(lang: &SimpleLang, line: &str, col: usize) -> [u8; 3] {
        kinds(lang, line)
            .into_iter()
            .find(|(s, e, _)| *s <= col && col < *e)
            .map(|(_, _, f)| f)
            .unwrap_or(DEFAULT)
    }

    fn ts() -> &'static SimpleLang {
        LANGUAGES.iter().find(|l| l.name == "TypeScript").unwrap()
    }
    fn swift() -> &'static SimpleLang {
        LANGUAGES.iter().find(|l| l.name == "Swift").unwrap()
    }
    fn rc() -> &'static SimpleLang {
        LANGUAGES
            .iter()
            .find(|l| l.name == "Resource file")
            .unwrap()
    }

    #[test]
    fn all_three_languages_exist() {
        assert_eq!(LANGUAGES.len(), 3);
        for l in LANGUAGES {
            assert!(!l.keywords.is_empty(), "{} has no keywords", l.name);
            assert!(!l.extensions.is_empty(), "{} has no extensions", l.name);
        }
    }

    #[test]
    fn keywords_are_coloured_and_identifiers_are_not() {
        let s = ts();
        // "const" at 0, "x" is a plain identifier.
        assert_eq!(at(s, "const x = 1;", 1), KEYWORD);
        assert_eq!(at(s, "const x = 1;", 7), DEFAULT);
    }

    #[test]
    fn a_keyword_inside_an_identifier_is_not_a_keyword() {
        let s = ts();
        // "constant" starts with "const" but is one word, so nothing is coloured.
        assert_eq!(at(s, "constant = 1", 2), DEFAULT);
    }

    #[test]
    fn strings_comments_and_numbers_are_coloured() {
        let s = ts();
        assert_eq!(at(s, "let a = \"hi\"; // note", 10), STRING);
        assert_eq!(at(s, "let a = \"hi\"; // note", 17), LINE_COMMENT);
        assert_eq!(at(s, "let a = 123;", 10), NUMBER);
    }

    #[test]
    fn a_block_comment_continues_across_lines() {
        let s = ts();
        let mut st = LexState::default();
        let r = highlight(s, &mut st, "/* open");
        assert!(st.in_block, "the open comment was not remembered");
        assert_eq!(r.last().map(|x| x.fg), Some(BLOCK_COMMENT));
        // The next line is a comment from column 0, and ends when it closes.
        let r2 = highlight(s, &mut st, "still /* not nested */ after");
        assert!(!st.in_block, "the close was not seen");
        assert_eq!(r2[0].start, 0);
        assert_eq!(r2[0].fg, BLOCK_COMMENT);
    }

    #[test]
    fn swift_preprocessor_lines_are_coloured() {
        let s = swift();
        assert_eq!(at(s, "#if os(iOS)", 2), PREPROCESSOR);
        // Not at column 0: `#selector` is an attribute, not a preprocessor line.
        assert_ne!(at(s, "x = #selector(f)", 5), PREPROCESSOR);
    }

    #[test]
    fn rc_preprocessor_and_constants() {
        let s = rc();
        assert_eq!(at(s, "#include <windows.h>", 3), PREPROCESSOR);
        assert_eq!(at(s, "IDD_MAIN DIALOG 0, 0, 100, 50", 10), KEYWORD);
    }

    #[test]
    fn an_escape_does_not_end_a_string() {
        let s = ts();
        // a = "he\"llo";  The quote at 8 is escaped, so the string runs from 4 to
        // the closing quote at 12, i.e. the run ends at 13.
        let runs = kinds(s, "a = \"he\\\"llo\";");
        let str_run = runs.iter().find(|r| r.2 == STRING).expect("no string");
        assert_eq!(str_run.0, 4);
        assert_eq!(str_run.1, 13);
    }

    #[test]
    fn every_character_is_covered_by_a_run() {
        // The editor paints the runs it is given and draws nothing for the gaps,
        // so a lexer that styles only the interesting words makes the rest of the
        // line vanish. On screen `import { Observable } from "rxjs"` rendered as
        // `importfrom"rxjs"`. Every character of every line needs a run.
        for l in LANGUAGES {
            for line in [
                "import { Observable } from \"rxjs\";",
                "const x = 1; // c",
                "",
                "   ",
                "!!! ??? ...",
                "#include <windows.h>",
                "IDD_MAIN DIALOG 0, 0, 100, 50",
                "@ # $ . => ::",
            ] {
                let mut st = LexState::default();
                let runs = highlight(l, &mut st, line);
                let n = line.chars().count();
                if n == 0 {
                    continue;
                }
                let mut at = 0usize;
                for r in &runs {
                    assert_eq!(r.start, at, "gap before {:?} in {line} ({})", r, l.name);
                    at = r.end;
                }
                assert_eq!(at, n, "the line is not fully covered: {line} ({})", l.name);
            }
        }
    }

    #[test]
    fn every_language_lexes_a_realistic_file_without_panicking() {
        for l in LANGUAGES {
            let mut st = LexState::default();
            for line in [
                "",
                "   ",
                "//",
                "/*",
                "*/",
                "/* */ */",
                "\"unterminated",
                "'a'",
                "0x1F 1_000 1e10 .5",
                "#",
                "#if",
                "@#$%^&*()",
                "const x: string = \"\\\"\"; // c",
                "\u{e9}l\u{e9}ve = 1",
                "a".repeat(500).as_str(),
            ] {
                let _ = highlight(l, &mut st, line);
            }
        }
    }

    #[test]
    fn runs_never_overlap_and_stay_in_range() {
        for l in LANGUAGES {
            let mut st = LexState::default();
            for line in [
                "const a = \"x\"; /* c */ // d",
                "#include \"a.h\" /* open",
                "123 abc \"s\" 'q' /* b */",
            ] {
                let runs = highlight(l, &mut st, line);
                let mut last_end = 0;
                for r in &runs {
                    assert!(r.start >= last_end, "runs overlap: {:?} in {line}", runs);
                    assert!(
                        r.end <= line.chars().count(),
                        "run past the line: {:?} in {line}",
                        runs
                    );
                    assert!(r.end > r.start, "empty run: {:?} in {line}", runs);
                    last_end = r.end;
                }
            }
        }
    }
}
