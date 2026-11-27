// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s Search > Find characters in range.
//!
//! Upstream's dialog takes a start and an end code point and finds the next
//! character whose value falls between them. It is used for two things: hunting
//! control characters that got into a file, and finding non-ASCII in a file that
//! is supposed to be plain. Both are searches by *code point*, not by
//! appearance, so the range is over `u32` values of `char`.
//!
//! The offsets returned are character offsets into the text, matching the rope's
//! indexing, not byte offsets.

/// A code-point range, inclusive at both ends, as the dialog states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharRange {
    /// The lowest code point that matches, inclusive.
    pub start: u32,
    /// The highest code point that matches, inclusive.
    pub end: u32,
}

impl CharRange {
    /// Build a range from the two numbers in the dialog.
    ///
    /// Returns `None` when the bounds are not valid code points (above
    /// `char::MAX`) or when the range is empty. A reversed pair is **swapped**
    /// rather than rejected: typing `7f 20` to mean "between 0x20 and 0x7f" is an
    /// obvious thing to do, and refusing it would be pedantry.
    pub fn new(start: u32, end: u32) -> Option<Self> {
        let (lo, hi) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        if char::from_u32(lo).is_none() || char::from_u32(hi).is_none() {
            return None;
        }
        Some(Self { start: lo, end: hi })
    }

    /// Parse a bound the way the dialog accepts it: `41`, `0x41`, `0041`.
    pub fn parse_bound(s: &str) -> Option<u32> {
        let t = s.trim().to_lowercase();
        if t.is_empty() {
            return None;
        }
        let digits = t.strip_prefix("0x").unwrap_or(&t);
        u32::from_str_radix(digits, 16).ok()
    }

    /// Does this character fall in the range?
    pub fn contains(self, c: char) -> bool {
        let v = c as u32;
        v >= self.start && v <= self.end
    }
}

/// Find the next character in `range` at or after `from`, searching forward.
///
/// Returns the character offset of the match, and the character itself.
pub fn find_in_range(text: &str, range: CharRange, from: usize) -> Option<(usize, char)> {
    text.char_indices()
        .find(|(i, c)| *i >= from && range.contains(*c))
}

/// Find the previous character in `range` before `from`, searching backward.
pub fn find_in_range_prev(text: &str, range: CharRange, from: usize) -> Option<(usize, char)> {
    text.char_indices()
        .rev()
        .find(|(i, c)| *i < from && range.contains(*c))
}

/// Every character offset in `range`, used by "find all".
pub fn find_all_in_range(text: &str, range: CharRange) -> Vec<usize> {
    text.char_indices()
        .filter(|(_, c)| range.contains(*c))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_inclusive_at_both_ends() {
        let r = CharRange::new(0x41, 0x43).unwrap();
        assert!(r.contains('A'));
        assert!(r.contains('B'));
        assert!(r.contains('C'));
        assert!(!r.contains('a'));
    }

    #[test]
    fn a_reversed_pair_is_swapped_not_rejected() {
        let r = CharRange::new(0x7f, 0x20).unwrap();
        assert_eq!(
            r,
            CharRange {
                start: 0x20,
                end: 0x7f
            }
        );
        assert!(r.contains(' '));
    }

    #[test]
    fn bounds_above_the_last_code_point_are_rejected() {
        assert!(CharRange::new(0, 0x11_0000).is_none());
        assert!(CharRange::new(0x11_0000, 0).is_none());
    }

    #[test]
    fn a_bound_is_parsed_as_hex_with_or_without_a_prefix() {
        assert_eq!(CharRange::parse_bound("41"), Some(0x41));
        assert_eq!(CharRange::parse_bound("0x41"), Some(0x41));
        assert_eq!(CharRange::parse_bound("0041"), Some(0x41));
        assert_eq!(CharRange::parse_bound(" 7f "), Some(0x7f));
        assert_eq!(CharRange::parse_bound(""), None);
        assert_eq!(CharRange::parse_bound("zz"), None);
    }

    #[test]
    fn find_in_range_returns_the_character_offset() {
        // Offsets are characters, not bytes: the two differ once non-ASCII starts.
        let text = "abc\u{e9}def";
        let r = CharRange::new(0x80, 0x2ff).unwrap();
        assert_eq!(find_in_range(text, r, 0), Some((3, '\u{e9}')));
    }

    #[test]
    fn searching_from_a_later_offset_skips_the_earlier_match() {
        let text = "a\u{e9}b\u{e9}c";
        let r = CharRange::new(0x80, 0x2ff).unwrap();
        assert_eq!(find_in_range(text, r, 2), Some((4, '\u{e9}')));
        assert_eq!(find_in_range(text, r, 5), None);
    }

    #[test]
    fn searching_backward_finds_the_one_before() {
        let text = "a\u{e9}b\u{e9}c";
        let r = CharRange::new(0x80, 0x2ff).unwrap();
        assert_eq!(find_in_range_prev(text, r, 5), Some((4, '\u{e9}')));
        assert_eq!(find_in_range_prev(text, r, 3), Some((1, '\u{e9}')));
        assert_eq!(find_in_range_prev(text, r, 1), None);
    }

    #[test]
    fn control_characters_can_be_found_by_range() {
        // The common use: find the tabs and newlines that got into a data file.
        // 0x09 is tab, 0x0a is newline; a printable range excludes them.
        let text = "a\tb\nc";
        let r = CharRange::new(0x09, 0x0d).unwrap();
        assert_eq!(find_all_in_range(text, r), vec![1, 3]);
        let printable = CharRange::new(0x20, 0x7e).unwrap();
        assert_eq!(find_all_in_range(text, printable), vec![0, 2, 4]);
    }

    #[test]
    fn find_all_on_an_empty_text_finds_nothing() {
        let r = CharRange::new(0, 0x10ffff).unwrap();
        assert!(find_all_in_range("", r).is_empty());
    }
}
