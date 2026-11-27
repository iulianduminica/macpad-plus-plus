// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Word completion and call tips: Notepad++'s `Alt+Escape` and `Ctrl+Space`.
//!
//! Both are "look at the file you are in and answer a question about it", which
//! makes them pure string work: the words in a document, and the signature of a
//! function defined in one. No parser, no tags file, no index to keep in sync —
//! Notepad++'s own completion is largely this too, and it is fast enough to run
//! on every keystroke.

/// Is this character part of a word? Underscore counts, because identifiers do.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The character range of the word the caret is in, or the word just before it
/// when the caret sits after one — which is where a caret is while typing.
/// Returns an empty range when there is no word.
pub fn word_range(text: &str, caret: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let at = caret.min(chars.len());
    // A caret right after a word belongs to that word; one in the middle of a
    // word belongs to it too; one on a delimiter with a delimiter before it has
    // no word.
    let anchor = if at > 0 && is_word(chars[at - 1]) {
        at - 1
    } else if at < chars.len() && is_word(chars[at]) {
        at
    } else {
        return (at, at);
    };
    let mut start = anchor;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    (start, end)
}

/// Every word in `text`, in the order they appear.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if is_word(c) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Words in the document that start with `prefix`, most frequent first and then
/// alphabetically, so the list is stable and the useful entry is on top. The
/// prefix itself is left out: completing what is already typed is a no-op.
///
/// `skip` is the character offset of the word being completed, so the occurrence
/// under the caret does not count against itself.
pub fn completions(text: &str, prefix: &str, skip: Option<usize>, limit: usize) -> Vec<String> {
    if prefix.is_empty() {
        return Vec::new();
    }
    let lower = prefix.to_lowercase();
    // The offset of each word, so the one under the caret can be excluded.
    let mut off = 0usize;
    let mut counts: Vec<(String, usize)> = Vec::new();
    for w in words(text) {
        let len = w.chars().count();
        let is_caret_word = skip.is_some_and(|s| s >= off && s < off + len);
        off += len + 1; // the delimiter that ended it, if any
        if is_caret_word {
            continue;
        }
        if !w.to_lowercase().starts_with(&lower) || w == prefix {
            continue;
        }
        match counts.iter_mut().find(|(x, _)| x == &w) {
            Some(slot) => slot.1 += 1,
            None => counts.push((w, 1)),
        }
    }
    counts.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
            .then_with(|| a.0.cmp(&b.0))
    });
    counts.into_iter().take(limit).map(|(w, _)| w).collect()
}

/// Words that mark a line as a definition rather than a call. A call tip that
/// shows `add(1, 2)` — the user's own call — is useless: the point is the
/// parameter names, and only the definition has those. So a candidate on a line
/// introduced by one of these wins over one on a plain call.
///
/// This is a heuristic, and it is honest about being one: it needs no parser and
/// it gets the right answer in the languages people write here.
pub const DEF_KEYWORDS: &[&str] = &[
    "fn",
    "fun",
    "func",
    "function",
    "def",
    "sub",
    "procedure",
    "method",
    "proc",
    "export",
    "public",
    "private",
    "protected",
    "internal",
    "static",
    "inline",
    "virtual",
    "abstract",
    "override",
    "const",
    "let",
    "var",
    "val",
    "void",
    "int",
    "long",
    "short",
    "float",
    "double",
    "char",
    "bool",
    "byte",
    "string",
    "number",
    "struct",
    "class",
    "impl",
    "interface",
    "enum",
    "type",
    "declare",
    "define",
];

fn looks_like_definition(line: &str, name_start: usize) -> bool {
    let head: String = line.chars().take(name_start).collect();
    head.to_lowercase()
        .split(|c: char| !is_word(c))
        .any(|w| DEF_KEYWORDS.contains(&w))
}

/// The signature of `name` as it is defined in this document: the name, the
/// parameters, the closing parenthesis. A definition is a line where the name is
/// followed by `(`, which is what Notepad++'s call tip shows without a parser.
pub fn signature(text: &str, name: &str) -> Option<String> {
    signatures(text, name).into_iter().next()
}

/// Every signature for `name`, definitions first.
///
/// Notepad++'s "Function Parameters Next/Previous Hint" cycles a list, so the
/// list has to exist: `signature` returns the first and stops, which is right
/// for one hint and useless for three overloads of the same function.
/// Definitions sort ahead of call sites because a call site repeats the
/// arguments the caller typed, not the parameters the function declares.
pub fn signatures(text: &str, name: &str) -> Vec<String> {
    if name.is_empty() {
        return Vec::new();
    }
    let mut defs: Vec<String> = Vec::new();
    let mut uses: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut from = 0usize;
        while let Some(i) = line[from..].find(name) {
            let start = from + i;
            let before_ok = start == 0 || !is_word(line.chars().nth(start - 1).unwrap());
            let after = start + name.len();
            let chars: Vec<char> = line.chars().collect();
            let after_ok = after >= chars.len() || !is_word(chars[after]);
            if !(before_ok && after_ok) {
                from = after;
                continue;
            }
            // The parameters follow, possibly after spaces.
            let mut j = after;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if j < chars.len() && chars[j] == '(' {
                let mut depth = 0usize;
                let mut k = j;
                while k < chars.len() {
                    match chars[k] {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                if depth == 0 && k > j {
                    let sig: String = chars[start..=k].iter().collect();
                    let sig = sig.trim().to_string();
                    if looks_like_definition(line, start) {
                        if !defs.contains(&sig) {
                            defs.push(sig);
                        }
                    } else if !uses.contains(&sig) {
                        uses.push(sig);
                    }
                }
            }
            from = after;
        }
    }
    if !defs.is_empty() {
        return defs;
    }
    uses
}

/// The function name whose argument list the caret is inside: scan backwards for
/// the nearest unclosed `(`, then take the word before it. This is what makes
/// `Ctrl+Space` show the right tip in the middle of a call.
pub fn call_context(text: &str, caret: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let end = caret.min(chars.len());
    let mut depth = 0usize;
    let mut i = end;
    while i > 0 {
        i -= 1;
        match chars[i] {
            ')' => depth += 1,
            '(' => {
                if depth == 0 {
                    // The name is the word immediately before this bracket.
                    let mut j = i;
                    while j > 0 && chars[j - 1] == ' ' {
                        j -= 1;
                    }
                    let mut k = j;
                    while k > 0 && is_word(chars[k - 1]) {
                        k -= 1;
                    }
                    if k < j {
                        return Some(chars[k..j].iter().collect());
                    }
                    return None;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_under_the_caret_is_found() {
        let t = "let alpha = beta";
        //   caret 0123456789...
        assert_eq!(word_range(t, 5), (4, 9), "inside 'alpha'");
        assert_eq!(word_range(t, 9), (4, 9), "just after 'alpha'");
        assert_eq!(word_range(t, 14), (12, 16), "the word before the caret");
        assert_eq!(word_range(t, 3), (0, 3), "on 'let'");
    }

    #[test]
    fn a_caret_after_a_word_belongs_to_it_and_a_caret_after_a_delimiter_has_none() {
        // The caret at 1 in "a b" sits right after 'a', which is where a caret
        // is while typing a word, so it takes that word.
        assert_eq!(word_range("a b", 1), (0, 1));
        // Two delimiters in a row: nothing to take.
        assert_eq!(word_range("a  b", 2), (2, 2), "on the second space");
        assert_eq!(word_range("", 0), (0, 0));
        assert_eq!(word_range("abc", 3), (0, 3), "at the end of a word");
    }

    #[test]
    fn words_split_on_everything_that_is_not_a_word_character() {
        assert_eq!(words("foo_bar baz-qux"), vec!["foo_bar", "baz", "qux"]);
        assert_eq!(words("a1 b2"), vec!["a1", "b2"]);
        assert_eq!(words("..."), Vec::<String>::new());
        assert_eq!(words(""), Vec::<String>::new());
    }

    #[test]
    fn completions_are_prefix_matches_most_frequent_first() {
        let t = "alpha beta alpha alpha gamma alph";
        let c = completions(t, "al", None, 10);
        assert_eq!(c, vec!["alpha", "alph"], "alpha appears three times");
    }

    #[test]
    fn completion_ignores_case_and_keeps_the_written_spelling() {
        let t = "Alpha ALPHA alpha";
        let c = completions(t, "al", None, 10);
        assert_eq!(c.len(), 3, "three spellings, all matching");
        // All occur once, so the tie breaks on the spelling as written, in byte
        // order: the all-caps form sorts first.
        assert_eq!(c, vec!["ALPHA", "Alpha", "alpha"]);
    }

    #[test]
    fn the_word_being_typed_is_not_offered_back() {
        let t = "alpha alph";
        // The caret word starts at 6.
        let c = completions(t, "alph", Some(6), 10);
        assert_eq!(c, vec!["alpha"]);
        // The other way round: 'alph' is not a prefix of 'alpha', so there is
        // nothing to offer once the caret word is excluded.
        let c2 = completions(t, "alpha", Some(0), 10);
        assert_eq!(c2, Vec::<String>::new());
    }

    #[test]
    fn completion_is_limited_and_an_empty_prefix_offers_nothing() {
        let t = "aa1 aa2 aa3 aa4 aa5 aa6 aa7 aa8 aa9 aa10 aa11";
        let c = completions(t, "aa", None, 3);
        assert_eq!(c.len(), 3);
        assert!(completions(t, "", None, 10).is_empty());
        assert!(completions(t, "zz", None, 10).is_empty());
    }

    #[test]
    fn a_signature_is_the_name_and_its_parameters() {
        let t = "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        assert_eq!(signature(t, "add").as_deref(), Some("add(a: i32, b: i32)"));
    }

    #[test]
    fn a_signature_needs_the_whole_name() {
        let t = "fn add(a, b) {}";
        assert_eq!(
            signature(t, "ad"),
            None,
            "a prefix of the name is not the name"
        );
        assert_eq!(signature(t, "dd"), None, "so is a suffix");
        assert_eq!(signature(t, "add").as_deref(), Some("add(a, b)"));
    }

    #[test]
    fn a_signature_skips_a_call_and_finds_the_definition() {
        let t = "add(1, 2);\nfn add(a: i32, b: i32) -> i32 { a + b }\n";
        // Both lines have `add(`; the first is a call with no parameters to
        // show, so the tip comes from the definition.
        assert_eq!(signature(t, "add").as_deref(), Some("add(a: i32, b: i32)"));
    }

    #[test]
    fn nested_parentheses_stay_inside_the_signature() {
        let t = "void f(int a, callback g(int x)) { }\n";
        assert_eq!(
            signature(t, "f").as_deref(),
            Some("f(int a, callback g(int x))")
        );
    }

    #[test]
    fn a_name_with_no_parameters_still_has_a_signature() {
        assert_eq!(signature("fn run() {}", "run").as_deref(), Some("run()"));
        assert_eq!(signature("nothing here", "run"), None);
        assert_eq!(signature("x", ""), None);
    }

    #[test]
    fn the_call_context_finds_the_function_being_called() {
        let t = "add(1, 2)";
        assert_eq!(call_context(t, 5).as_deref(), Some("add"));
        assert_eq!(call_context(t, 0), None, "before the bracket");
        let t2 = "outer(inner(a, b), c)";
        assert_eq!(
            call_context(t2, 12).as_deref(),
            Some("inner"),
            "the innermost call"
        );
        assert_eq!(
            call_context(t2, 18).as_deref(),
            Some("outer"),
            "past the inner one"
        );
        assert_eq!(call_context("no call here", 5), None);
    }

    #[test]
    fn the_call_context_tolerates_a_space_before_the_bracket() {
        assert_eq!(call_context("f (x)", 3).as_deref(), Some("f"));
    }

    #[test]
    fn signatures_returns_every_overload_with_definitions_first() {
        // The cycling command needs the list; returning the first match was
        // enough for one hint and made "next overload" impossible.
        //
        // These definitions use a leading keyword because that is what
        // `looks_like_definition` recognises. A C definition (`int add(int a)`)
        // is not recognised as one - its return type is not a keyword - so in a
        // C file the list falls back to call sites. That is a limit of the
        // keyword heuristic, and the same one the single-signature `signature`
        // has always had.
        let src = "def add(a):\n    return a\n\n\
                   def add(a, b):\n    return a + b\n\n\
                   print(add(1))\nprint(add(2, 3))\n";
        let all = signatures(src, "add");
        assert_eq!(
            all.len(),
            2,
            "both definitions, not the call sites: {all:?}"
        );
        assert_eq!(all[0], "add(a)");
        assert_eq!(all[1], "add(a, b)");
        // `signature` keeps its old contract: the first of the same list.
        assert_eq!(signature(src, "add").as_deref(), Some("add(a)"));
    }

    #[test]
    fn signatures_falls_back_to_call_sites_when_there_is_no_definition() {
        let src = "add(1, 2);\nadd(3, 4);\n";
        let all = signatures(src, "add");
        assert!(!all.is_empty(), "a call site is still a shape to show");
        assert_eq!(signature(src, "add"), all.first().cloned());
    }

    #[test]
    fn signatures_is_empty_for_a_name_that_appears_nowhere() {
        assert!(signatures("nothing to see", "add").is_empty());
        assert!(signatures("x", "").is_empty());
    }
}
