// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document-level search: find next/previous with wrap-around, count, and
//! replace-all as a single undo step.
//!
//! The text is materialised once per operation. That is the honest trade for
//! keeping the regex engine simple; it is fast for editing-scale files and the
//! place to optimise when huge-file work lands.

use std::time::Instant;

use macpad_core::{Document, Edit, Transaction};

use crate::pattern::{Match, Matcher, ReplaceOptions};

/// How far a rope scan probes before giving up and searching the whole
/// document as one string. A near match costs what it walks; a far one pays the
/// probe (about a millisecond) plus the exact scan.
const ROPE_PROBE_LINES: usize = 2_000;

/// The outcome of a bounded rope scan.
enum Probe {
    /// A match, at a document offset.
    Hit(Match),
    /// The scan reached the end of the document without finding one.
    Exhausted,
    /// The budget ran out; the rest of the document is unsearched.
    TooFar,
}

/// Find the first match at or after `from`, wrapping to the top when asked.
///
/// A line-safe pattern is probed straight off the rope, so a Find Next whose
/// match is nearby costs the text it walks past, not a copy of the whole file.
/// If the probe runs out, the exact whole-document search takes over; anything
/// that can span a newline goes straight there.
pub fn find_next(doc: &Document, m: &Matcher, from: usize, wrap: bool) -> Option<Match> {
    if m.line_safe() {
        match probe_forward(doc, m, from, ROPE_PROBE_LINES) {
            Probe::Hit(hit) => return Some(hit),
            Probe::Exhausted => {
                if !wrap {
                    return None;
                }
                // Everything from `from` to the end was searched; the wrap leg
                // covers the top.
                match probe_forward(doc, m, 0, ROPE_PROBE_LINES) {
                    Probe::Hit(hit) => return Some(hit),
                    Probe::Exhausted => return None,
                    Probe::TooFar => {}
                }
            }
            Probe::TooFar => {}
        }
    }
    let text = doc.text();
    if let Some(hit) = m.find_from(&text, from) {
        return Some(hit);
    }
    if wrap { m.find_from(&text, 0) } else { None }
}

/// Find the last match before `from`, wrapping to the bottom when asked.
pub fn find_prev(doc: &Document, m: &Matcher, from: usize, wrap: bool) -> Option<Match> {
    if m.line_safe() {
        match probe_backward(doc, m, from, ROPE_PROBE_LINES) {
            Probe::Hit(hit) => return Some(hit),
            Probe::Exhausted => {
                if !wrap {
                    return None;
                }
                // Everything above `from` was searched; the wrap leg covers
                // the bottom.
                match probe_backward(doc, m, doc.len(), ROPE_PROBE_LINES) {
                    Probe::Hit(hit) => return Some(hit),
                    Probe::Exhausted => return None,
                    Probe::TooFar => {}
                }
            }
            Probe::TooFar => {}
        }
    }
    let text = doc.text();
    if let Some(hit) = m.find_before(&text, from) {
        return Some(hit);
    }
    if wrap {
        m.find_before(&text, doc.len())
    } else {
        None
    }
}

/// Scan forward from `from` for at most `budget` lines.
fn probe_forward(doc: &Document, m: &Matcher, from: usize, budget: usize) -> Probe {
    let line_count = doc.line_count();
    if line_count == 0 {
        return Probe::Exhausted;
    }
    let lc = doc.rope.offset_to_line_col(from);
    let mut scanned = 0usize;
    for line in lc.line.min(line_count - 1)..line_count {
        let start = doc.rope.line_start(line).unwrap_or(0);
        let text = match doc.rope.line_str(line) {
            Some(t) => t,
            None => return Probe::Exhausted,
        };
        let local = from.saturating_sub(start).min(text.chars().count());
        if let Some(hit) = m.find_from_ascii(&text, local) {
            return Probe::Hit(Match {
                start: start + hit.start,
                end: start + hit.end,
            });
        }
        scanned += 1;
        if scanned >= budget {
            return Probe::TooFar;
        }
    }
    Probe::Exhausted
}

/// Scan backward from `from` for at most `budget` lines.
fn probe_backward(doc: &Document, m: &Matcher, from: usize, budget: usize) -> Probe {
    let line_count = doc.line_count();
    if line_count == 0 {
        return Probe::Exhausted;
    }
    let lc = doc.rope.offset_to_line_col(from);
    let mut scanned = 0usize;
    for line in (0..=lc.line.min(line_count - 1)).rev() {
        let start = doc.rope.line_start(line).unwrap_or(0);
        let text = match doc.rope.line_str(line) {
            Some(t) => t,
            None => return Probe::Exhausted,
        };
        let len = text.chars().count();
        // On the starting line, stop at `from`; on earlier lines, the whole
        // line is in play.
        let local = if line == lc.line {
            from.saturating_sub(start)
        } else {
            len
        };
        if local > 0 {
            if let Some(hit) = m.find_before_ascii(&text, local) {
                return Probe::Hit(Match {
                    start: start + hit.start,
                    end: start + hit.end,
                });
            }
        }
        scanned += 1;
        if scanned >= budget {
            return Probe::TooFar;
        }
    }
    Probe::Exhausted
}

/// Number of matches in the document.
/// The lines holding at least one match, for Search ▸ Mark.
///
/// A line-safe pattern is tested line by line, which is cheap and needs no
/// copy of the text. Anything that can cross a line end (`\s`, `(?s)`, a
/// bracket class) is scanned over the whole text and the match offsets are
/// mapped back to lines — scanning per line would silently miss those.
pub fn lines_matching(doc: &Document, m: &Matcher) -> Vec<usize> {
    if m.line_safe() {
        (0..doc.line_count())
            .filter(|l| {
                doc.rope
                    .line_str(*l)
                    .is_some_and(|s| m.find_from(&s, 0).is_some())
            })
            .collect()
    } else {
        let text = doc.text();
        let ix = doc.rope.line_index();
        let mut lines: Vec<usize> = m
            .find_all(&text)
            .iter()
            .map(|mt| ix.line_of(mt.start))
            .collect();
        lines.dedup();
        lines
    }
}

pub fn count(doc: &Document, m: &Matcher) -> usize {
    m.find_all(&doc.text()).len()
}

/// Replace every match as one undo step. Returns how many were replaced.
pub fn replace_all(
    doc: &mut Document,
    m: &Matcher,
    tpl: &str,
    opts: &ReplaceOptions,
    now: Instant,
) -> usize {
    let text = doc.text();
    let parts = m.replacements(&text, tpl, opts);
    if parts.is_empty() {
        return 0;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut txn = Transaction::new();
    // Descending order: an edit at a low offset must not move the offsets of
    // the edits that follow it in the transaction.
    for (hit, expanded) in parts.iter().rev() {
        let old: String = chars[hit.start..hit.end].iter().collect();
        txn.push(Edit::deletion(hit.start, old));
        txn.push(Edit::insertion(hit.start, expanded.clone()));
    }
    let caret = doc.caret.min(doc.len());
    doc.apply_transaction(txn, caret, now);
    parts.len()
}

/// Replace the match that starts at `at`, then find the next one.
pub fn replace_one(
    doc: &mut Document,
    m: &Matcher,
    tpl: &str,
    opts: &ReplaceOptions,
    now: Instant,
) -> Option<Match> {
    let text = doc.text();
    let at = doc.selection().map(|r| r.start).unwrap_or(doc.caret);
    let chars: Vec<char> = text.chars().collect();
    if let Some(hit) = m.find_from(&text, at) {
        if hit.start == at {
            let old: String = chars[hit.start..hit.end].iter().collect();
            let expanded = m
                .replacements(&text, tpl, opts)
                .into_iter()
                .find(|(h, _)| *h == hit)
                .map(|(_, s)| s)
                .unwrap_or_default();
            let mut txn = Transaction::new();
            txn.push(Edit::deletion(hit.start, old));
            txn.push(Edit::insertion(hit.start, expanded));
            doc.apply_transaction(txn, hit.start, now);
            return Some(hit);
        }
    }
    // Nothing selected at the caret: jump to the next match instead.
    find_next(doc, m, at, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{MatchMode, SearchError, SearchOptions};
    use macpad_core::Rope;

    fn doc(s: &str) -> Document {
        let mut d = Document::new();
        d.rope = Rope::from_text(s);
        d.mark_saved();
        d
    }

    fn matcher(pattern: &str, mode: MatchMode) -> Matcher {
        Matcher::build(
            pattern,
            &SearchOptions {
                mode,
                case_sensitive: true,
                ..Default::default()
            },
        )
        .unwrap()
    }

    /// The exact, whole-document path, kept as the reference for the fast one.
    fn slow_next(d: &Document, m: &Matcher, from: usize, wrap: bool) -> Option<Match> {
        let text = d.text();
        m.find_from(&text, from)
            .or_else(|| wrap.then(|| m.find_from(&text, 0)).flatten())
    }

    fn slow_prev(d: &Document, m: &Matcher, from: usize, wrap: bool) -> Option<Match> {
        let text = d.text();
        m.find_before(&text, from)
            .or_else(|| wrap.then(|| m.find_before(&text, d.len())).flatten())
    }

    #[test]
    fn the_rope_scan_agrees_with_the_whole_text_scan() {
        let docs = [
            "alpha\nbeta\ngamma\n",
            "one two three\nfour two six\n",
            "",
            "\n\n\n",
            "no newline at end",
            "a\nbbbbbbbbbbbbbb\na",
            "two\ntwo\ntwo",
        ];
        let cases = [
            ("two", MatchMode::Normal, false),
            ("b+", MatchMode::Regex, false),
            ("^a", MatchMode::Regex, false),
            ("a$", MatchMode::Regex, false),
            ("two", MatchMode::Normal, true),
            ("o", MatchMode::Normal, false),
        ];
        for text in docs {
            let d = doc(text);
            for (pat, mode, whole) in cases {
                let opts = SearchOptions {
                    mode,
                    case_sensitive: true,
                    whole_word: whole,
                    ..Default::default()
                };
                let m = Matcher::build(pat, &opts).unwrap();
                assert!(m.line_safe(), "{pat:?} should take the fast path");
                for from in 0..=d.len() {
                    for wrap in [false, true] {
                        assert_eq!(
                            find_next(&d, &m, from, wrap),
                            slow_next(&d, &m, from, wrap),
                            "find_next {pat:?} from {from} wrap {wrap} in {text:?}"
                        );
                        assert_eq!(
                            find_prev(&d, &m, from, wrap),
                            slow_prev(&d, &m, from, wrap),
                            "find_prev {pat:?} from {from} wrap {wrap} in {text:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn patterns_that_can_span_a_newline_take_the_exact_path() {
        let spanning = [
            ("a\nb", MatchMode::Normal, false, false),
            ("a\\nb", MatchMode::Extended, false, false),
            ("(?s)a.b", MatchMode::Regex, false, false),
            ("a[\\s\\S]b", MatchMode::Regex, false, false),
            ("a\\sb", MatchMode::Regex, false, false),
            ("a.b", MatchMode::Regex, false, true),
        ];
        for (pat, mode, _, dot_all) in spanning {
            let opts = SearchOptions {
                mode,
                case_sensitive: true,
                dot_matches_all: dot_all,
                ..Default::default()
            };
            let m = Matcher::build(pat, &opts).unwrap();
            assert!(!m.line_safe(), "{pat:?} can cross a newline");
        }
        // And they still find a match that spans the newline.
        let d = doc("xx a\nb yy");
        let m = matcher("a\\nb", MatchMode::Extended);
        assert!(!m.line_safe());
        assert_eq!(
            find_next(&d, &m, 0, false),
            Some(Match { start: 3, end: 6 }),
            "a match spanning a newline is still found"
        );
    }

    #[test]
    fn both_scan_strategies_agree_across_the_threshold() {
        // A document big enough that Find Next switches from the rope walk to
        // the whole-text scan partway through: the two must agree everywhere.
        let text = "alpha bravo charlie\n".repeat(ROPE_PROBE_LINES + 400);
        let d = doc(&text);
        assert!(d.line_count() > ROPE_PROBE_LINES + 300);
        let cases = [
            ("charlie", MatchMode::Normal, false),
            ("^alpha", MatchMode::Regex, false),
            ("bravo", MatchMode::Normal, true),
            ("zznotpresent", MatchMode::Normal, false),
        ];
        for (pat, mode, whole) in cases {
            let opts = SearchOptions {
                mode,
                case_sensitive: true,
                whole_word: whole,
                ..Default::default()
            };
            let m = Matcher::build(pat, &opts).unwrap();
            assert!(m.line_safe(), "{pat:?} is line safe");
            // Offsets on line boundaries, so both strategies are exercised:
            // near the end takes the rope walk, near the top takes the text.
            for line in (0..d.line_count()).step_by(900) {
                let from = d.rope.line_start(line).unwrap();
                for wrap in [false, true] {
                    assert_eq!(
                        find_next(&d, &m, from, wrap),
                        slow_next(&d, &m, from, wrap),
                        "find_next {pat:?} from line {line} wrap {wrap}"
                    );
                    assert_eq!(
                        find_prev(&d, &m, from, wrap),
                        slow_prev(&d, &m, from, wrap),
                        "find_prev {pat:?} from line {line} wrap {wrap}"
                    );
                }
            }
        }
    }

    #[test]
    fn find_next_wraps_around() {
        let d = doc("alpha beta gamma");
        let m = matcher("beta", MatchMode::Normal);
        assert_eq!(
            find_next(&d, &m, 0, true),
            Some(Match { start: 6, end: 10 })
        );
        assert_eq!(
            find_next(&d, &m, 11, true),
            Some(Match { start: 6, end: 10 })
        );
        assert_eq!(find_next(&d, &m, 11, false), None);
    }

    #[test]
    fn find_prev_wraps_around() {
        let d = doc("one two one");
        let m = matcher("one", MatchMode::Normal);
        assert_eq!(find_prev(&d, &m, 4, true), Some(Match { start: 0, end: 3 }));
        assert_eq!(
            find_prev(&d, &m, 0, true),
            Some(Match { start: 8, end: 11 })
        );
    }

    #[test]
    fn replace_all_is_one_undo_step() {
        let mut d = doc("cat dog cat bird cat");
        let m = matcher("cat", MatchMode::Normal);
        let t = Instant::now();
        let n = replace_all(&mut d, &m, "fox", &ReplaceOptions::default(), t);
        assert_eq!(n, 3);
        assert_eq!(d.text(), "fox dog fox bird fox");
        d.undo(t);
        assert_eq!(d.text(), "cat dog cat bird cat");
    }

    #[test]
    fn replace_all_with_regex_groups() {
        let mut d = doc("john, paul, george, ringo");
        let m = matcher(r"(\w+),", MatchMode::Regex);
        let t = Instant::now();
        let n = replace_all(
            &mut d,
            &m,
            "$1;",
            &ReplaceOptions {
                mode: MatchMode::Regex,
            },
            t,
        );
        assert_eq!(n, 3);
        assert_eq!(d.text(), "john; paul; george; ringo");
        d.undo(t);
        assert_eq!(d.text(), "john, paul, george, ringo");
    }

    #[test]
    fn replace_all_keeps_unicode_offsets() {
        let mut d = doc("αβγ βγ αβγ");
        let m = matcher("βγ", MatchMode::Normal);
        let n = replace_all(&mut d, &m, "X", &ReplaceOptions::default(), Instant::now());
        assert_eq!(n, 3);
        assert_eq!(d.text(), "αX X αX");
    }

    #[test]
    fn replace_one_replaces_the_selection_then_advances() {
        let mut d = doc("aa bb aa");
        let m = matcher("aa", MatchMode::Normal);
        let t = Instant::now();
        d.set_selection(0, 2);
        let hit = replace_one(&mut d, &m, "cc", &ReplaceOptions::default(), t).unwrap();
        assert_eq!(hit.start, 0);
        assert_eq!(d.text(), "cc bb aa");
        // Caret is at 2, so the next call jumps to the remaining "aa".
        let next = replace_one(&mut d, &m, "cc", &ReplaceOptions::default(), t).unwrap();
        assert_eq!(next.start, 6);
    }

    #[test]
    fn count_matches() {
        let d = doc("x x x x");
        let m = matcher("x", MatchMode::Normal);
        assert_eq!(count(&d, &m), 4);
    }

    #[test]
    fn empty_pattern_is_an_error() {
        let err = Matcher::build("", &SearchOptions::default()).unwrap_err();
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
        let d = doc("cat catalog cat");
        assert_eq!(count(&d, &m), 2);
    }
}
