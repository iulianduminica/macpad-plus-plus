//! Bracket matching: the partner of the bracket at the caret.
//!
//! Notepad++ highlights a matching pair and jumps between them with `Ctrl+B`.
//! This is the same scan: from a bracket, count the nesting outward until the
//! depth returns to zero. It is deliberately not a lexer — a bracket inside a
//! string or a comment is counted like any other, which is what most editors
//! did before they had a parser, and it is honest about it.

/// The pairs that match. Angle brackets are left out on purpose: in C, Java and
/// JavaScript `a < b` and generics make `<`/`>` too ambiguous to pair, and
/// Notepad++ only pairs them inside HTML.
pub const OPEN: &[char] = &['(', '[', '{'];
pub const CLOSE: &[char] = &[')', ']', '}'];

pub fn is_open(c: char) -> bool {
    OPEN.contains(&c)
}

pub fn is_close(c: char) -> bool {
    CLOSE.contains(&c)
}

pub fn is_bracket(c: char) -> bool {
    is_open(c) || is_close(c)
}

/// The closing partner of an opening bracket.
pub fn close_of(c: char) -> Option<char> {
    OPEN.iter().position(|&o| o == c).map(|i| CLOSE[i])
}

/// The opening partner of a closing bracket.
pub fn open_of(c: char) -> Option<char> {
    CLOSE.iter().position(|&x| x == c).map(|i| OPEN[i])
}

/// The pair at `off`: the bracket sitting on `off`, or on `off - 1` when the
/// caret is just after one. `None` when there is no bracket, and when the
/// partner is missing — an unmatched bracket reports nothing, as Notepad++ does.
pub fn pair_at(chars: &[char], off: usize) -> Option<(usize, usize)> {
    let i = if chars.get(off).copied().is_some_and(is_bracket) {
        off
    } else if off > 0 && is_bracket(chars[off - 1]) {
        off - 1
    } else {
        return None;
    };
    let c = chars[i];
    if is_open(c) {
        let close = close_of(c)?;
        let mut depth = 1usize;
        for (j, ch) in chars.iter().enumerate().skip(i + 1) {
            if *ch == c {
                depth += 1;
            } else if *ch == close {
                depth -= 1;
                if depth == 0 {
                    return Some((i, j));
                }
            }
        }
        None
    } else {
        let open = open_of(c)?;
        let mut depth = 1usize;
        let mut j = i;
        while j > 0 {
            j -= 1;
            if chars[j] == c {
                depth += 1;
            } else if chars[j] == open {
                depth -= 1;
                if depth == 0 {
                    return Some((j, i));
                }
            }
        }
        None
    }
}

/// Notepad++'s "Select All In-between {} [] or ()": the text between every
/// balanced pair, in character offsets, excluding the brackets themselves.
///
/// A stack, not a scan for the nearest close: `f(g(x), y)` has two pairs and the
/// outer one must not swallow the inner. Unbalanced brackets contribute nothing,
/// because a range with no end has no "in-between".
pub fn inbetween_ranges(chars: &[char]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, char)> = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        if is_open(*c) {
            stack.push((i, *c));
        } else if is_close(*c) {
            // Match the innermost open bracket, and only if it is the partner.
            if let Some(&(open, oc)) = stack.last() {
                if close_of(oc) == Some(*c) {
                    stack.pop();
                    if open < i {
                        out.push((open + 1)..i);
                    }
                }
            }
        }
    }
    out.sort_by_key(|r| (r.start, r.end));
    out
}

/// The width, in visual columns, of a line's leading whitespace, with a tab
/// advancing to the next multiple of `tab_width`. This is what an indent guide
/// is drawn against.
pub fn indent_width(line: &str, tab_width: usize) -> usize {
    let mut col = 0;
    for c in line.chars() {
        match c {
            ' ' => col += 1,
            '\t' => col += tab_width.max(1) - (col % tab_width.max(1)),
            _ => break,
        }
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    fn pair(text: &str, off: usize) -> Option<(usize, usize)> {
        pair_at(&chars(text), off)
    }

    #[test]
    fn a_simple_pair_matches_from_either_side() {
        let s = "f(a)";
        //      0123   the ( is at 1, the ) at 3
        assert_eq!(pair(s, 1), Some((1, 3)), "from the ( to the )");
        assert_eq!(pair(s, 3), Some((1, 3)), "from the ) back to the (");
    }

    #[test]
    fn a_caret_just_after_a_bracket_counts_as_on_it() {
        // `(` at 1; a caret sitting after it is offset 2.
        assert_eq!(pair("f(a)", 2), Some((1, 3)));
    }

    #[test]
    fn nesting_pairs_the_outer_with_the_outer() {
        let s = "((a))";
        //      01234
        assert_eq!(pair(s, 0), Some((0, 4)));
        assert_eq!(pair(s, 1), Some((1, 3)));
        assert_eq!(pair(s, 4), Some((0, 4)));
        assert_eq!(pair(s, 3), Some((1, 3)));
    }

    #[test]
    fn three_kinds_pair_with_their_own_kind() {
        assert_eq!(pair("{[()]}", 0), Some((0, 5)));
        assert_eq!(pair("{[()]}", 1), Some((1, 4)));
        assert_eq!(pair("{[()]}", 2), Some((2, 3)));
        assert_eq!(pair("{[()]}", 5), Some((0, 5)));
    }

    #[test]
    fn a_mismatched_bracket_does_not_match() {
        assert_eq!(pair("(]", 0), None, "a ( never finds a )");
        assert_eq!(pair("[)", 1), None, "a ) does not open a [");
    }

    #[test]
    fn an_unmatched_bracket_reports_nothing() {
        assert_eq!(pair("f(a", 2), None);
        assert_eq!(pair("f(a)", 0), None, "no bracket at the caret");
        assert_eq!(pair("abc", 1), None);
        assert_eq!(pair("", 0), None);
    }

    #[test]
    fn a_bracket_inside_a_string_is_counted_like_any_other() {
        // `f("(")`: the quote does not stop the scan, so the ( inside the string
        // raises the depth and the real closing ) matches it, leaving the outer
        // ( unmatched. Documented behaviour: this scan is not a lexer.
        let s = "f(\"(\")";
        //      012345   f ( " ( " )
        assert_eq!(pair(s, 3), Some((3, 5)), "the inner pair matches");
        assert_eq!(pair(s, 1), None, "the outer ( is left unmatched");
    }

    #[test]
    fn the_helpers_agree_about_the_pairs() {
        assert_eq!(close_of('('), Some(')'));
        assert_eq!(close_of('{'), Some('}'));
        assert_eq!(close_of(')'), None);
        assert_eq!(open_of(']'), Some('['));
        assert_eq!(open_of('['), None);
        assert!(!is_bracket('<'));
        assert!(!is_bracket('"'));
    }

    #[test]
    fn inbetween_ranges_covers_every_balanced_pair() {
        let s = "f(g(x), y)";
        let r = inbetween_ranges(&s.chars().collect::<Vec<char>>());
        // f0 (1 g2 (3 x4 )5 ,6 ' '7 y8 )9
        assert_eq!(
            r,
            vec![2..9, 4..5],
            "in document order: the outer pair opens first, so it comes first"
        );
    }

    #[test]
    fn inbetween_ranges_ignores_unbalanced_brackets() {
        let r = inbetween_ranges(&"a ( b ] c".chars().collect::<Vec<char>>());
        assert!(r.is_empty(), "nothing closes, so nothing is in-between");
        let r = inbetween_ranges(&"[a] [b".chars().collect::<Vec<char>>());
        assert_eq!(r, vec![1..2], "only the balanced pair counts");
    }

    #[test]
    fn inbetween_ranges_of_empty_pairs_is_the_empty_range() {
        let r = inbetween_ranges(&"{}".chars().collect::<Vec<char>>());
        assert_eq!(r, vec![1..1]);
    }

    #[test]
    fn indent_width_counts_a_tab_to_the_next_stop() {
        assert_eq!(indent_width("    x", 4), 4);
        assert_eq!(indent_width("\tx", 4), 4);
        assert_eq!(
            indent_width("  \tx", 4),
            4,
            "a tab after two spaces reaches 4"
        );
        assert_eq!(indent_width("   \tx", 4), 4);
        assert_eq!(indent_width("     x", 4), 5);
        assert_eq!(indent_width("x", 4), 0);
        assert_eq!(indent_width("", 4), 0);
        assert_eq!(indent_width("\t\tx", 2), 4);
    }

    #[test]
    fn a_tab_width_of_zero_does_not_divide_by_zero() {
        assert_eq!(indent_width("\tx", 0), 1);
    }
}
