//! Code folding: which lines start a fold, and which lines a fold hides.
//!
//! The result is a *level* per line. A line is foldable when the next line has
//! a deeper level, and its fold runs down to the last following line that is
//! deeper than it. That is the whole contract the editor needs, and it is
//! computable from the text alone — no parser, no syntax tree.
//!
//! The styles mirror what Notepad++ folds: braces for the C family, indentation
//! for Python and friends, tags for HTML/XML, and `#region` blocks, which
//! Notepad++ folds in every language.

use std::ops::Range;

/// How a language nests.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum FoldStyle {
    /// `{` and `}` outside strings and comments, plus `#region` / `#if`.
    Braces,
    /// Indentation, as in Python, YAML and Makefiles.
    Indent,
    /// XML/HTML element nesting.
    Tags,
    /// Nothing folds.
    #[default]
    None,
}

/// The style for a language name, as the syntax list spells it.
pub fn style_for(lang: &str) -> FoldStyle {
    match lang {
        "Python" | "YAML" | "TOML" | "Makefile" | "CoffeeScript" | "Haskell" | "Lua" => {
            FoldStyle::Indent
        }
        "HTML" | "XML" | "PHP" | "ASP" => FoldStyle::Tags,
        "Plain Text" | "" => FoldStyle::None,
        // The C family, and everything that borrows its braces: JavaScript,
        // TypeScript, Go, C#, Swift, Kotlin, Scala, Rust, JSON, CSS, Java, C,
        // C++, and the user-defined languages that use braces.
        _ => FoldStyle::Braces,
    }
}

/// The nesting level of every line, clamped to 255.
pub fn fold_levels(text: &str, style: FoldStyle) -> Vec<u8> {
    match style {
        FoldStyle::None => Vec::new(),
        FoldStyle::Indent => indent_levels(text),
        FoldStyle::Braces => brace_levels(text),
        FoldStyle::Tags => tag_levels(text),
    }
}

/// The lines that start a fold: a line whose successor is deeper.
pub fn foldable(levels: &[u8]) -> Vec<usize> {
    (0..levels.len().saturating_sub(1))
        .filter(|&i| levels[i] < levels[i + 1])
        .collect()
}

/// The lines a fold at `header` hides: the following run of deeper lines.
/// `None` when the line does not start a fold.
pub fn fold_range(levels: &[u8], header: usize) -> Option<Range<usize>> {
    let base = *levels.get(header)?;
    let mut end = header + 1;
    while end < levels.len() && levels[end] > base {
        end += 1;
    }
    if end > header + 1 {
        Some(header + 1..end)
    } else {
        None
    }
}

/// The lines hidden when every fold in `headers` is closed.
pub fn hidden_lines(levels: &[u8], headers: &[usize]) -> Vec<bool> {
    let mut hidden = vec![false; levels.len()];
    for &h in headers {
        if let Some(r) = fold_range(levels, h) {
            for slot in hidden.iter_mut().take(r.end).skip(r.start) {
                *slot = true;
            }
        }
    }
    hidden
}

// ---- indentation ----------------------------------------------------------

fn indent_levels(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    // A stack of the indentation levels that are currently open. A blank line
    // takes the current level, so it does not end a fold.
    let mut stack: Vec<usize> = vec![0];
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            out.push(level_of(stack.len() - 1));
            continue;
        }
        let indent = line.len() - trimmed.len();
        while stack.len() > 1 && *stack.last().unwrap_or(&0) > indent {
            stack.pop();
        }
        if *stack.last().unwrap_or(&0) < indent {
            stack.push(indent);
        }
        out.push(level_of(stack.len() - 1));
    }
    out
}

// ---- braces ---------------------------------------------------------------

fn brace_levels(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    // The lexer state carried across lines: inside a /* */ comment, and which
    // quote is open. A brace inside a string or a comment is not structure.
    let mut block_comment = false;
    let mut quote: Option<char> = None;
    let mut depth: i32 = 0;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        // A preprocessor region folds on its own, in every brace language.
        let region_open = trimmed.starts_with("#region") || trimmed.starts_with("#if");
        let region_close = trimmed.starts_with("#endregion") || trimmed.starts_with("#endif");
        if region_close && depth > 0 {
            depth -= 1;
        }
        let opens_line = region_open;
        let mut line_open = 0i32;
        let mut line_close = 0i32;
        let mut prev = ' ';
        for ch in line.chars() {
            if let Some(q) = quote {
                if ch == q && prev != '\\' {
                    quote = None;
                }
                prev = ch;
                continue;
            }
            if block_comment {
                if ch == '/' && prev == '*' {
                    block_comment = false;
                }
                prev = ch;
                continue;
            }
            match ch {
                '/' if prev == '/' => {
                    // A line comment: the rest of the line is not structure.
                    break;
                }
                '*' if prev == '/' => {
                    block_comment = true;
                    prev = ch;
                    continue;
                }
                '"' | '\'' | '`' => {
                    quote = Some(ch);
                }
                '{' => line_open += 1,
                '}' => line_close += 1,
                _ => {}
            }
            prev = ch;
        }
        // A closing brace at the start of a line belongs to its parent's level,
        // so the `}` line lines up with the line that opened the block.
        depth -= depth.min(line_close);
        let here = level_of(depth.max(0) as usize);
        depth += line_open - line_close;
        if depth < 0 {
            depth = 0;
        }
        if opens_line {
            depth += 1;
        }
        out.push(here);
    }
    out
}

// ---- tags -----------------------------------------------------------------

fn tag_levels(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    for line in text.split('\n') {
        let t = line.trim();
        // A closing tag belongs to its parent's level, so it lines up with the
        // opening tag.
        if t.starts_with("</") && depth > 0 {
            depth -= 1;
        }
        let here = level_of(depth.max(0) as usize);
        // An opening tag that is not self-closing and not closed on the same
        // line opens a fold.
        for tag in tags_on(line).into_iter() {
            match tag {
                Tag::Open => depth += 1,
                Tag::Close => depth -= 1,
                Tag::SelfClosed => {}
            }
        }
        if depth < 0 {
            depth = 0;
        }
        out.push(here);
    }
    out
}

enum Tag {
    Open,
    Close,
    SelfClosed,
}

/// The tags on a line, in order. Void elements (`<br>`, `<img>`) never open a
/// fold, and a line that opens and closes the same element does not fold.
fn tags_on(line: &str) -> Vec<Tag> {
    let mut out = Vec::new();
    let bytes: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != '<' {
            i += 1;
            continue;
        }
        let Some(end) = bytes[i..].iter().position(|&c| c == '>') else {
            break;
        };
        let end = i + end;
        let inner: String = bytes[i + 1..end].iter().collect();
        let inner = inner.trim();
        if inner.starts_with('!') || inner.starts_with('?') {
            // A comment, a doctype, a processing instruction: not structure.
        } else if let Some(name) = inner.strip_prefix('/') {
            let name = name.split_whitespace().next().unwrap_or("");
            if !name.is_empty() {
                out.push(Tag::Close);
            }
        } else {
            let name = inner.split_whitespace().next().unwrap_or("");
            let self_closed =
                inner.ends_with('/') || VOID.contains(&name.to_ascii_lowercase().as_str());
            if !name.is_empty() {
                out.push(if self_closed {
                    Tag::SelfClosed
                } else {
                    Tag::Open
                });
            }
        }
        i = end + 1;
    }
    out
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

fn level_of(depth: usize) -> u8 {
    // The level a line is *shown* at, given the depth it sits in.
    depth.min(255) as u8
}

/// The line range Notepad++'s Hide Lines would hide for a selection spanning
/// `start..=end` in a document of `line_count` lines.
///
/// Upstream refuses to hide the very first or the very last line: a document
/// with nothing visible gives no anchor to click to get the rest back, so the
/// range is pulled one line off each edge. If that leaves nothing, there is
/// nothing to hide and this returns `None`.
pub fn hide_range(start: usize, end: usize, line_count: usize) -> Option<Range<usize>> {
    if line_count < 3 {
        // Cannot possibly hide anything, in upstream's words.
        return None;
    }
    let mut s = start;
    let mut e = end;
    if s == 0 {
        s = 1;
    }
    if e == line_count - 1 {
        if e == 0 {
            return None;
        }
        e -= 1;
    }
    (s <= e).then_some(s..e + 1)
}

/// The union of two per-line hidden tables: a line is hidden if either source
/// hides it. Folding and the user's Hide Lines command are independent, and
/// showing all of one must not undo the other.
pub fn union_hidden(a: &[bool], b: &[bool]) -> Vec<bool> {
    let n = a.len().max(b.len());
    (0..n)
        .map(|i| a.get(i).copied().unwrap_or(false) || b.get(i).copied().unwrap_or(false))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(text: &str, style: FoldStyle) -> Vec<u8> {
        fold_levels(text, style)
    }

    #[test]
    fn a_braced_block_folds_and_the_closing_line_lines_up_with_the_opening_one() {
        let src = "int main() {\n    return 0;\n}\n";
        let l = levels(src, FoldStyle::Braces);
        // Four entries: a document ending in a newline has an empty last line.
        assert_eq!(
            l,
            vec![0, 1, 0, 0],
            "the body is deeper, the close is back at 0"
        );
        assert_eq!(foldable(&l), vec![0]);
        // The fold hides the body and leaves the closing line visible, as every
        // editor does.
        assert_eq!(fold_range(&l, 0), Some(1..2));
    }

    #[test]
    fn nested_blocks_fold_at_every_level() {
        let src = "a {\n  b {\n    c\n  }\n}\n";
        let l = levels(src, FoldStyle::Braces);
        assert_eq!(l, vec![0, 1, 2, 1, 0, 0]);
        assert_eq!(foldable(&l), vec![0, 1]);
        assert_eq!(fold_range(&l, 0), Some(1..4));
        assert_eq!(fold_range(&l, 1), Some(2..3));
    }

    #[test]
    fn a_brace_in_a_string_or_a_comment_is_not_structure() {
        let src = "s = \"{\";\nreturn 0;\n";
        let l = levels(src, FoldStyle::Braces);
        assert_eq!(l, vec![0, 0, 0], "the string brace does not open a fold");
        assert!(foldable(&l).is_empty());

        let src = "// {\nreturn 0;\n";
        assert_eq!(levels(src, FoldStyle::Braces), vec![0, 0, 0]);

        let src = "/* {\n */\nreturn 0;\n";
        assert_eq!(levels(src, FoldStyle::Braces), vec![0, 0, 0, 0]);
    }

    #[test]
    fn a_block_comment_spanning_lines_keeps_its_braces_invisible() {
        let src = "x {\n  /* a {\n  b */\n  y\n}\n";
        let l = levels(src, FoldStyle::Braces);
        // The closing line is at the parent's level, so it stays visible.
        assert_eq!(fold_range(&l, 0), Some(1..4));
    }

    #[test]
    fn region_blocks_fold_in_a_brace_language() {
        let src = "#region setup\nint a;\nint b;\n#endregion\n";
        let l = levels(src, FoldStyle::Braces);
        assert_eq!(l, vec![0, 1, 1, 0, 0]);
        assert_eq!(fold_range(&l, 0), Some(1..3));
    }

    #[test]
    fn an_unclosed_brace_folds_to_the_end_of_the_file() {
        let src = "a {\n  b\n  c\n";
        let l = levels(src, FoldStyle::Braces);
        assert_eq!(l, vec![0, 1, 1, 1]);
        assert_eq!(fold_range(&l, 0), Some(1..4));
    }

    #[test]
    fn a_extra_closing_brace_does_not_go_negative() {
        let src = "}\n}\na\n";
        let l = levels(src, FoldStyle::Braces);
        assert!(l.iter().all(|&v| v == 0), "levels never underflow: {l:?}");
    }

    #[test]
    fn python_folds_on_indentation() {
        let src = "def f():\n    a = 1\n    b = 2\n\ndef g():\n    c = 3\n";
        let l = levels(src, FoldStyle::Indent);
        assert_eq!(l, vec![0, 1, 1, 1, 0, 1, 1]);
        assert_eq!(foldable(&l), vec![0, 4]);
        assert_eq!(fold_range(&l, 0), Some(1..4));
    }

    #[test]
    fn a_blank_line_does_not_end_an_indent_fold() {
        let src = "def f():\n    a\n\n    b\n";
        let l = levels(src, FoldStyle::Indent);
        assert_eq!(l, vec![0, 1, 1, 1, 1]);
        assert_eq!(
            fold_range(&l, 0),
            Some(1..5),
            "the blank line folds away too"
        );
    }

    #[test]
    fn html_folds_on_elements_and_void_tags_do_not_open_a_fold() {
        let src = "<div>\n  <br>\n  <p>x</p>\n</div>\n";
        let l = levels(src, FoldStyle::Tags);
        assert_eq!(l, vec![0, 1, 1, 0, 0]);
        assert_eq!(fold_range(&l, 0), Some(1..3));
    }

    #[test]
    fn an_html_comment_and_a_doctype_are_not_structure() {
        let src = "<!DOCTYPE html>\n<!-- <div> -->\n<p>x</p>\n";
        let l = levels(src, FoldStyle::Tags);
        assert_eq!(l, vec![0, 0, 0, 0]);
        assert!(foldable(&l).is_empty());
    }

    #[test]
    fn a_self_closed_tag_does_not_open_a_fold() {
        let src = "<img src=\"a\" />\n<p>x</p>\n";
        assert_eq!(levels(src, FoldStyle::Tags), vec![0, 0, 0]);
    }

    #[test]
    fn plain_text_folds_nothing() {
        assert!(levels("a\nb\n", FoldStyle::None).is_empty());
        assert_eq!(style_for("Plain Text"), FoldStyle::None);
        assert_eq!(style_for("Python"), FoldStyle::Indent);
        assert_eq!(style_for("HTML"), FoldStyle::Tags);
        assert_eq!(style_for("C++"), FoldStyle::Braces);
    }

    #[test]
    fn hidden_lines_marks_exactly_the_folded_ranges() {
        let src = "a {\n  b {\n    c\n  }\n}\n";
        let l = levels(src, FoldStyle::Braces);
        let h = hidden_lines(&l, &[0]);
        assert_eq!(h, vec![false, true, true, true, false, false]);
        let h = hidden_lines(&l, &[1]);
        assert_eq!(h, vec![false, false, true, false, false, false]);
        // Both headers: the outer fold already hides the inner one.
        let h = hidden_lines(&l, &[0, 1]);
        assert_eq!(h, vec![false, true, true, true, false, false]);
    }

    #[test]
    fn a_line_that_does_not_start_a_fold_has_no_range() {
        let src = "a {\n  b\n}\n";
        let l = levels(src, FoldStyle::Braces);
        assert_eq!(fold_range(&l, 1), None);
        assert_eq!(fold_range(&l, 2), None);
        assert_eq!(fold_range(&l, 99), None);
    }

    #[test]
    fn hide_range_keeps_an_anchor_at_each_end() {
        // A document with nothing visible gives no way to click back, so the
        // range is pulled one line off each edge.
        assert_eq!(hide_range(0, 9, 10), Some(1..9));
        assert_eq!(hide_range(2, 5, 10), Some(2..6));
        assert_eq!(
            hide_range(0, 1, 10),
            Some(1..2),
            "only the first edge moves"
        );
    }

    #[test]
    fn hide_range_refuses_when_nothing_would_be_hidden() {
        assert_eq!(hide_range(0, 0, 10), None, "the first line alone");
        assert_eq!(hide_range(9, 9, 10), None, "the last line alone");
        assert_eq!(hide_range(0, 0, 2), None, "too few lines to hide anything");
        assert_eq!(hide_range(1, 1, 3), Some(1..2), "the middle of three");
    }

    #[test]
    fn a_line_is_hidden_if_either_source_hides_it() {
        let folded = [true, false, false, true];
        let user = [false, false, true, false];
        assert_eq!(
            union_hidden(&folded, &user),
            vec![true, false, true, true],
            "the union, not the override"
        );
        assert_eq!(
            union_hidden(&[true], &[]),
            vec![true],
            "one source may be shorter"
        );
    }
}
