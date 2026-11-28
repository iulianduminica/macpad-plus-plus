//! Whole-line text operations: Notepad++'s Edit ▸ Line Operations, Blank
//! Operations, Sort Lines and Convert Case menus.
//!
//! Every function here is pure: it takes the text of the region the command
//! applies to and returns the replacement. That keeps the undo story in one
//! place — `Document::apply_line_op` wraps a swap in a single transaction, so
//! "Sort Lines" is one undo step, as it is in Notepad++ — and makes each
//! operation testable on a string, with no document, caret or widget involved.
//!
//! Offsets in this crate are character offsets, not bytes.

use std::time::{SystemTime, UNIX_EPOCH};

/// How to order lines. Notepad++ offers all of these under Edit ▸ Sort Lines.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SortMode {
    LexicographicAsc,
    LexicographicDesc,
    CaselessAsc,
    CaselessDesc,
    /// Natural order: digit runs compare as numbers, so `item2` precedes
    /// `item10`. This is what a "locale" sort means to users.
    LocaleAsc,
    LocaleDesc,
    IntegerAsc,
    IntegerDesc,
    DecimalDotAsc,
    DecimalDotDesc,
    DecimalCommaAsc,
    DecimalCommaDesc,
    LengthAsc,
    LengthDesc,
    Reverse,
    Random,
}

/// Split into lines, remembering whether the text ended with a terminator, so
/// the result can keep the same shape.
fn split_keep_tail(text: &str) -> (Vec<String>, bool) {
    let tail = text.ends_with('\n');
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if tail {
        lines.pop(); // the split leaves an empty piece after the last \n
    }
    (lines, tail)
}

fn join(lines: &[String], tail: bool) -> String {
    // Nothing left after the operation (every line removed) means an empty
    // region, not a lone newline.
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    if tail {
        out.push('\n');
    }
    out
}

/// The leading integer of a line, ignoring leading whitespace. `None` when the
/// line does not start with a number.
fn leading_int(line: &str) -> Option<i64> {
    let s = line.trim_start();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || (c == '-' || c == '+')))
        .unwrap_or(s.len());
    s[..end].parse::<i64>().ok()
}

/// The leading decimal, with the decimal separator given.
fn leading_decimal(line: &str, comma: bool) -> Option<f64> {
    let s = line.trim_start();
    let sep = if comma { ',' } else { '.' };
    let end = s
        .find(|c: char| {
            !(c.is_ascii_digit() || c == sep || c == '-' || c == '+' || c == 'e' || c == 'E')
        })
        .unwrap_or(s.len());
    // Rust's parser wants a dot; a comma-separated number is rewritten first.
    let raw = s[..end].replace(sep, ".");
    raw.parse::<f64>().ok()
}

/// Compare digit runs as numbers: `item2` < `item10`.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => {
                if x.is_ascii_digit() && y.is_ascii_digit() {
                    let na: String =
                        std::iter::from_fn(|| ai.next_if(char::is_ascii_digit)).collect();
                    let nb: String =
                        std::iter::from_fn(|| bi.next_if(char::is_ascii_digit)).collect();
                    match na.parse::<u128>().ok().cmp(&nb.parse::<u128>().ok()) {
                        std::cmp::Ordering::Equal => continue,
                        o => return o,
                    }
                }
                ai.next();
                bi.next();
                match x.cmp(&y) {
                    std::cmp::Ordering::Equal => continue,
                    o => return o,
                }
            }
        }
    }
}

/// Sort the lines of `text`. A stable sort keeps equal lines in their original
/// order, which is what users expect from a sort.
pub fn sort_lines(text: &str, mode: SortMode) -> String {
    let (mut lines, tail) = split_keep_tail(text);
    match mode {
        SortMode::Reverse => lines.reverse(),
        SortMode::Random => {
            // No RNG dependency: seed a xorshift with the clock, which is all
            // a "sort randomly" command needs.
            let mut state = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x2545_F491_4F6C_DD1D);
            if state == 0 {
                state = 0x9E37_79B9_7F4A_7C15;
            }
            for i in (1..lines.len()).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let j = (state % (i as u64 + 1)) as usize;
                lines.swap(i, j);
            }
        }
        _ => {
            lines.sort_by(|a, b| match mode {
                SortMode::LexicographicAsc | SortMode::LexicographicDesc => a.cmp(b),
                SortMode::CaselessAsc | SortMode::CaselessDesc => {
                    natural(&a.to_lowercase(), &b.to_lowercase()).then_with(|| a.cmp(b))
                }
                SortMode::LocaleAsc | SortMode::LocaleDesc => natural(a, b),
                SortMode::IntegerAsc | SortMode::IntegerDesc => leading_int(a)
                    .unwrap_or(0)
                    .cmp(&leading_int(b).unwrap_or(0))
                    .then_with(|| a.cmp(b)),
                SortMode::DecimalDotAsc | SortMode::DecimalDotDesc => {
                    decimal_cmp(leading_decimal(a, false), leading_decimal(b, false))
                        .then_with(|| a.cmp(b))
                }
                SortMode::DecimalCommaAsc | SortMode::DecimalCommaDesc => {
                    decimal_cmp(leading_decimal(a, true), leading_decimal(b, true))
                        .then_with(|| a.cmp(b))
                }
                SortMode::LengthAsc | SortMode::LengthDesc => a
                    .chars()
                    .count()
                    .cmp(&b.chars().count())
                    .then_with(|| a.cmp(b)),
                _ => std::cmp::Ordering::Equal,
            });
        }
    }
    if matches!(
        mode,
        SortMode::LexicographicDesc
            | SortMode::CaselessDesc
            | SortMode::LocaleDesc
            | SortMode::IntegerDesc
            | SortMode::DecimalDotDesc
            | SortMode::DecimalCommaDesc
            | SortMode::LengthDesc
    ) {
        lines.reverse();
    }
    join(&lines, tail)
}

fn decimal_cmp(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    let z = |v: Option<f64>| v.unwrap_or(0.0);
    z(a).partial_cmp(&z(b)).unwrap_or(std::cmp::Ordering::Equal)
}

/// Drop lines that repeat the line directly above them.
pub fn remove_consecutive_duplicate_lines(text: &str) -> String {
    let (lines, tail) = split_keep_tail(text);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for line in lines {
        if out.last().is_some_and(|last: &String| *last == line) {
            continue;
        }
        out.push(line);
    }
    join(&out, tail)
}

/// Keep the first of each repeated line, wherever it appears.
pub fn remove_any_duplicate_lines(text: &str) -> String {
    let (lines, tail) = split_keep_tail(text);
    let mut seen = std::collections::HashSet::with_capacity(lines.len());
    let out: Vec<String> = lines
        .into_iter()
        .filter(|l| seen.insert(l.clone()))
        .collect();
    join(&out, tail)
}

/// Join the lines into one, removing the terminators between them. Notepad++
/// joins without inserting anything; a caret in the middle keeps its position
/// at the first join.
pub fn join_lines(text: &str) -> String {
    let (lines, tail) = split_keep_tail(text);
    let mut out = lines.join("");
    if tail {
        out.push('\n');
    }
    out
}

/// Insert an empty line above the block.
pub fn insert_blank_above(text: &str) -> String {
    let (lines, tail) = split_keep_tail(text);
    let mut out = String::from("\n");
    out.push_str(&lines.join("\n"));
    if tail {
        out.push('\n');
    }
    out
}

/// Insert an empty line below the block.
pub fn insert_blank_below(text: &str) -> String {
    let (lines, tail) = split_keep_tail(text);
    let mut out = lines.join("\n");
    out.push('\n');
    if tail {
        // The block ended with a terminator, so the new blank line needs one
        // of its own to stay a line.
        out.push('\n');
    }
    out
}

/// Remove lines with nothing on them. `blank_too` also removes lines that hold
/// only spaces and tabs.
pub fn remove_empty_lines(text: &str, blank_too: bool) -> String {
    let (lines, tail) = split_keep_tail(text);
    let out: Vec<String> = lines
        .into_iter()
        .filter(|l| {
            if blank_too {
                !l.trim().is_empty()
            } else {
                !l.is_empty()
            }
        })
        .collect();
    join(&out, tail)
}

fn map_lines(text: &str, f: impl Fn(&str) -> String) -> String {
    let (lines, tail) = split_keep_tail(text);
    let out: Vec<String> = lines.iter().map(|l| f(l)).collect();
    join(&out, tail)
}

pub fn trim_trailing(text: &str) -> String {
    map_lines(text, |l| {
        let end = l.trim_end().len();
        l[..end].to_string()
    })
}

pub fn trim_leading(text: &str) -> String {
    map_lines(text, |l| {
        let start = l.len() - l.trim_start().len();
        l[start..].to_string()
    })
}

/// Trim the leading and trailing whitespace of each line.
pub fn trim_both(text: &str) -> String {
    map_lines(text, |l| l.trim().to_string())
}

/// Trim each line, then join the lines with spaces. This is Notepad++'s
/// "Trim both and EOL to Space" (`IDM_EDIT_TRIMALL`).
///
/// The id says TRIMALL and the old MacPad++ label said "Trim All Space", which
/// is what the first implementation did: it deleted every space in the text,
/// turning `let x = 1` into `letx=1`. The label in the resource script is the
/// authority on what the command is, and it names both halves of this.
pub fn trim_both_and_eol_to_space(text: &str) -> String {
    eol_to_space(&trim_both(text))
}

/// Expand every tab to the next tab stop. Notepad++'s "TAB to Space".
///
/// A tab is not `width` spaces: it advances to the next multiple of `width`, so
/// a tab after three characters at width 4 is one space. Expanding to a fixed
/// count reflows the text, which is the opposite of what the command is for.
pub fn tab_to_space(text: &str, width: usize) -> String {
    let width = width.max(1);
    map_lines(text, |l| {
        let mut out = String::new();
        let mut col = 0usize;
        for c in l.chars() {
            if c == '\t' {
                let stop = (col / width + 1) * width;
                for _ in col..stop {
                    out.push(' ');
                }
                col = stop;
            } else {
                out.push(c);
                col += 1;
            }
        }
        out
    })
}

/// Convert leading spaces to tabs, Notepad++'s "Space to TAB (Leading)".
///
/// Only the indentation is touched: a run of spaces in the middle of a line is
/// alignment the author put there on purpose.
pub fn space_to_tab_leading(text: &str, width: usize) -> String {
    let width = width.max(1);
    map_lines(text, |l| {
        let indent = l.len() - l.trim_start().len();
        let (head, rest) = l.split_at(indent);
        let mut out = String::new();
        let mut seen = 0usize;
        for c in head.chars() {
            if c == ' ' {
                seen += 1;
                if seen == width {
                    out.push('\t');
                    seen = 0;
                }
            } else {
                out.push(c);
            }
        }
        // A partial run at the end stays spaces: it is not a whole tab stop.
        for _ in 0..seen {
            out.push(' ');
        }
        out.push_str(rest);
        out
    })
}

/// Convert every space to tabs, Notepad++'s "Space to TAB (All)".
pub fn space_to_tab_all(text: &str, width: usize) -> String {
    let width = width.max(1);
    map_lines(text, |l| {
        let mut out = String::new();
        let mut seen = 0usize;
        for c in l.chars() {
            if c == ' ' {
                seen += 1;
                if seen == width {
                    out.push('\t');
                    seen = 0;
                }
            } else {
                for _ in 0..seen {
                    out.push(' ');
                }
                seen = 0;
                out.push(c);
            }
        }
        for _ in 0..seen {
            out.push(' ');
        }
        out
    })
}

/// Replace every line ending with a single space. Notepad++'s "EOL to Space".
///
/// The trailing line ending is dropped, not turned into a trailing space: a
/// file ending in a newline joins to text ending in the last line, which is
/// what a reader expects from "join these lines with spaces".
pub fn eol_to_space(text: &str) -> String {
    let mut out = String::new();
    let mut first = true;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if first {
            out.push_str(line);
            first = false;
        } else {
            out.push(' ');
            out.push_str(line);
        }
    }
    // A trailing newline produced a final empty piece; the join above already
    // left a trailing space for it, which is not wanted.
    if text.ends_with('\n') {
        while out.ends_with(' ') {
            out.pop();
        }
    }
    out
}

pub fn uppercase(text: &str) -> String {
    text.chars().flat_map(char::to_uppercase).collect()
}

pub fn lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

pub fn invert_case(text: &str) -> String {
    text.chars()
        .map(|c| {
            let up: String = c.to_uppercase().collect();
            let low: String = c.to_lowercase().collect();
            // A char whose uppercase form is itself is already upper (or has no
            // case at all), so in that case the lowercase form is the flip.
            if up == c.to_string() && low != c.to_string() {
                low
            } else {
                up
            }
        })
        .collect()
}

fn is_word_start(text: &str, i: usize) -> bool {
    !text[..i]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphabetic())
}

/// "Proper case": the first letter of every word upper, the rest lower.
pub fn titlecase(text: &str, blend: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        if c.is_alphabetic() && is_word_start(text, i) {
            out.extend(c.to_uppercase());
        } else if blend {
            out.push(c);
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// "Sentence case": the first letter of each sentence upper.
pub fn sentencecase(text: &str, blend: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at_start = true;
    for c in text.chars() {
        if at_start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            at_start = false;
        } else {
            if blend {
                out.push(c);
            } else if c.is_alphabetic() {
                out.extend(c.to_lowercase());
            } else {
                out.push(c);
            }
            if matches!(c, '.' | '!' | '?' | '\n') {
                at_start = true;
            }
        }
    }
    out
}

pub fn random_case(text: &str) -> String {
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    text.chars()
        .map(|c| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if state & 1 == 1 {
                c.to_uppercase().collect::<String>()
            } else {
                c.to_lowercase().collect::<String>()
            }
        })
        .collect()
}

/// Prefix every line with a comment marker, or remove it where every line has
/// one. Notepad++ uses the language's own comment characters.
pub fn toggle_block_comment(text: &str, prefix: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let non_empty: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
    let all_commented = !non_empty.is_empty()
        && non_empty
            .iter()
            .all(|l| l.trim_start().starts_with(prefix.trim_end()));
    if all_commented {
        remove_block_comment(text, prefix)
    } else {
        add_block_comment(text, prefix)
    }
}

/// Prefix every non-empty line. Notepad++'s "Single Line Comment", which unlike
/// the toggle always adds the marker.
pub fn add_block_comment(text: &str, prefix: &str) -> String {
    map_lines(text, |l| {
        if l.trim().is_empty() {
            l.to_string()
        } else {
            format!("{prefix}{l}")
        }
    })
}

/// Strip the marker from every line that has it. Notepad++'s "Single Line
/// Uncomment", which unlike the toggle always removes it.
pub fn remove_block_comment(text: &str, prefix: &str) -> String {
    let marker = prefix.trim_end();
    map_lines(text, |l| {
        let t = l.trim_start();
        if let Some(rest) = t.strip_prefix(marker) {
            let pad = l.len() - t.len();
            let rest = rest.strip_prefix(' ').unwrap_or(rest);
            format!("{}{}", &l[..pad], rest)
        } else {
            l.to_string()
        }
    })
}

/// Wrap the block in a stream comment, or unwrap it if it already is one.
pub fn toggle_stream_comment(text: &str, open: &str, close: &str) -> String {
    let body = text.strip_suffix('\n');
    let tail = if body.is_some() { "\n" } else { "" };
    let core = body.unwrap_or(text);
    let trimmed = core.trim();
    if trimmed.starts_with(open) && trimmed.ends_with(close) {
        let inner = &trimmed[open.len()..trimmed.len() - close.len()];
        format!("{}{}", inner.trim(), tail)
    } else {
        format!("{open}{}{close}{}", core.trim(), tail)
    }
}

/// Add a stream comment around the block, always. Notepad++'s "Block Comment".
pub fn add_stream_comment(text: &str, open: &str, close: &str) -> String {
    let body = text.strip_suffix('\n');
    let tail = if body.is_some() { "\n" } else { "" };
    format!("{open}{}{close}{}", body.unwrap_or(text).trim(), tail)
}

/// Remove the stream comment from the block, if it has one. Notepad++'s "Block
/// Uncomment".
pub fn remove_stream_comment(text: &str, open: &str, close: &str) -> String {
    let body = text.strip_suffix('\n');
    let tail = if body.is_some() { "\n" } else { "" };
    let trimmed = body.unwrap_or(text).trim();
    if trimmed.starts_with(open) && trimmed.ends_with(close) {
        let inner = &trimmed[open.len()..trimmed.len() - close.len()];
        format!("{}{}", inner.trim(), tail)
    } else {
        text.to_string()
    }
}

/// Split every line at column `col`, as Notepad++'s Split Lines does at the
/// caret. A line shorter than `col` is left alone.
pub fn split_lines_at(text: &str, col: usize) -> String {
    map_lines(text, |l| {
        let chars: Vec<char> = l.chars().collect();
        if col == 0 || col >= chars.len() {
            return l.to_string();
        }
        let head: String = chars[..col].iter().collect();
        let tail: String = chars[col..].iter().collect();
        format!("{head}\n{tail}")
    })
}

/// Swap the block's lines with the line below (Notepad++'s Transpose).
pub fn transpose_lines(text: &str) -> String {
    let (mut lines, tail) = split_keep_tail(text);
    if lines.len() >= 2 {
        lines.swap(0, 1);
    }
    join(&lines, tail)
}

/// Notepad++'s two date/time formats, in the user's local time. Building this
/// from `SystemTime` by hand gives UTC, which is not what a user typing
/// Ctrl+F5 expects, so the system's timezone comes from chrono's clock.
pub fn datetime(short: bool) -> String {
    let now = chrono::Local::now();
    if short {
        now.format("%Y-%m-%d %H:%M").to_string()
    } else {
        now.format("%a %b %d %H:%M:%S %Y").to_string()
    }
}

/// Notepad++'s "Insert Date/Time (Customized)": the user's own format string.
///
/// The format is strftime, which is what Notepad++ documents, with one
/// difference: Notepad++ writes a literal `/` as `\/`, because a bare `/` is
/// common in dates. The backslash is stripped before strftime sees it, so
/// `%d\/%m\/%Y` gives `28/11/2026`.
pub fn datetime_formatted(format: &str) -> String {
    let now = chrono::Local::now();
    let fmt = format.replace("\\/", "/");
    // chrono's `format` panics on a conversion spec it does not know, and the
    // input here is a half-typed dialog field - the normal case is `%Y-%` with
    // the caret after the dash. So the spec is checked first and a bad one falls
    // back to the short form, rather than taking the process down with it.
    if !valid_datetime_format(&fmt) {
        return now.format("%Y-%m-%d %H:%M").to_string();
    }
    now.format(&fmt).to_string()
}

/// True when every `%` in a strftime pattern introduces a spec chrono accepts.
pub fn valid_datetime_format(format: &str) -> bool {
    let b: Vec<char> = format.chars().collect();
    // The specs chrono implements, as the letter after `%` and any padding.
    // The specs chrono implements. This list was not read out of the docs: it is
    // the letters chrono accepted when each was fed to ormat in a probe. i,
    // J and Q are chrono extensions that it rejects at runtime, and a rejected
    // spec is a panic, which is the whole reason this validator exists.
    const SPECS: &[char] = &[
        'Y', 'y', 'm', 'a', 'A', 'b', 'B', 'h', 'd', 'e', 'D', 'F', 'C', 'W', 'V', 'g', 'u', 'w',
        'U', 'j', 'k', 'p', 'l', 'P', 'H', 'M', 'S', 'f', 'R', 'T', 'r', 'v', 'z', 'Z', 't', 'n',
        'q', '%',
    ];
    let mut i = 0;
    while i < b.len() {
        if b[i] != '%' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= b.len() {
            return false; // a trailing `%`
        }
        // `-`, `_` and `0` pad the following spec, so they are not specs.
        while i < b.len() && matches!(b[i], '-' | '_' | '0') {
            i += 1;
        }
        if i >= b.len() {
            return false;
        }
        // `%:z` is a timezone offset with a separator; consume the colon and the
        // spec that follows it.
        if b[i] == ':' {
            i += 1;
            if i >= b.len() {
                return false;
            }
        }
        if !SPECS.contains(&b[i]) {
            return false;
        }
        i += 1;
    }
    true
}
/// Notepad++'s column-editor number series: `count` values starting at
/// `initial`, increasing by `step`, written in `base` (10, 16, 8) and padded to
/// `digits` with leading zeros.
pub fn number_series(
    initial: i64,
    step: i64,
    count: usize,
    digits: usize,
    base: NumberBase,
) -> Vec<String> {
    (0..count)
        .map(|i| {
            let v = initial + step * i as i64;
            let s = match base {
                NumberBase::Hex => format!("{v:x}"),
                NumberBase::Octal => format!("{v:o}"),
                NumberBase::Decimal => format!("{v}"),
            };
            if s.len() >= digits {
                s
            } else {
                format!("{}{s}", "0".repeat(digits - s.len()))
            }
        })
        .collect()
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NumberBase {
    Decimal,
    Hex,
    Octal,
}

/// The same text on every line of a column insert.
pub fn repeat_text(text: &str, count: usize) -> Vec<String> {
    vec![text.to_string(); count]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_lexicographically_and_keeps_the_trailing_newline() {
        assert_eq!(
            sort_lines("b\na\nc\n", SortMode::LexicographicAsc),
            "a\nb\nc\n"
        );
        assert_eq!(sort_lines("b\na\nc", SortMode::LexicographicAsc), "a\nb\nc");
        assert_eq!(sort_lines("b\na\n", SortMode::LexicographicDesc), "b\na\n");
    }

    #[test]
    fn caseless_sort_ignores_case_and_is_stable_on_ties() {
        assert_eq!(sort_lines("B\na\nA\n", SortMode::CaselessAsc), "A\na\nB\n");
    }

    #[test]
    fn natural_sort_orders_digit_runs_as_numbers() {
        assert_eq!(
            sort_lines("item10\nitem2\nitem1\n", SortMode::LocaleAsc),
            "item1\nitem2\nitem10\n"
        );
    }

    #[test]
    fn integer_sort_reads_the_leading_number() {
        assert_eq!(
            sort_lines("10 b\n9 a\n2 z\n", SortMode::IntegerAsc),
            "2 z\n9 a\n10 b\n"
        );
        // A line with no number sorts as zero.
        assert_eq!(sort_lines("5\nx\n", SortMode::IntegerAsc), "x\n5\n");
    }

    #[test]
    fn decimal_sort_accepts_a_comma_separator() {
        assert_eq!(
            sort_lines("2,5\n1,25\n10,0\n", SortMode::DecimalCommaAsc),
            "1,25\n2,5\n10,0\n"
        );
        assert_eq!(
            sort_lines("2.5\n1.25\n", SortMode::DecimalDotAsc),
            "1.25\n2.5\n"
        );
    }

    #[test]
    fn length_sort_is_by_character_count() {
        assert_eq!(
            sort_lines("three\na\nbb\n", SortMode::LengthAsc),
            "a\nbb\nthree\n"
        );
    }

    #[test]
    fn reverse_reorders_and_random_is_a_permutation() {
        assert_eq!(sort_lines("a\nb\nc\n", SortMode::Reverse), "c\nb\na\n");
        let shuffled = sort_lines("a\nb\nc\nd\n", SortMode::Random);
        let mut lines: Vec<&str> = shuffled.split('\n').filter(|l| !l.is_empty()).collect();
        lines.sort_unstable();
        assert_eq!(lines, vec!["a", "b", "c", "d"]);
    }

    #[test]
    fn duplicate_removal_covers_both_kinds() {
        assert_eq!(
            remove_consecutive_duplicate_lines("a\na\nb\na\n"),
            "a\nb\na\n"
        );
        assert_eq!(remove_any_duplicate_lines("a\nb\na\nb\n"), "a\nb\n");
    }

    #[test]
    fn join_and_blank_line_insertion() {
        assert_eq!(join_lines("ab\ncd\n"), "abcd\n");
        assert_eq!(insert_blank_above("a\n"), "\na\n");
        assert_eq!(insert_blank_below("a\n"), "a\n\n");
        assert_eq!(insert_blank_below("a"), "a\n");
    }

    #[test]
    fn empty_line_removal_respects_the_blank_option() {
        assert_eq!(remove_empty_lines("a\n\nb\n", false), "a\nb\n");
        assert_eq!(remove_empty_lines("a\n  \nb\n", false), "a\n  \nb\n");
        assert_eq!(remove_empty_lines("a\n  \nb\n", true), "a\nb\n");
    }

    #[test]
    fn trimming_covers_every_notepad_variant() {
        assert_eq!(trim_trailing("a  \nb\t\n"), "a\nb\n");
        assert_eq!(trim_leading("  a\n"), "a\n");
        assert_eq!(trim_both("  a  \n"), "a\n");
        assert_eq!(trim_both_and_eol_to_space("  a b  \n  c  \n"), "a b c");
    }

    #[test]
    fn case_operations_follow_unicode_not_ascii() {
        assert_eq!(uppercase("straße\n"), "STRASSE\n");
        assert_eq!(lowercase("STRASSE\n"), "strasse\n");
        assert_eq!(invert_case("aBc\n"), "AbC\n");
        assert_eq!(titlecase("hello wide WORLD", false), "Hello Wide World");
        // Blend leaves the rest of the word as it was.
        assert_eq!(titlecase("hELLO wORLD", true), "HELLO WORLD");
        assert_eq!(
            sentencecase("hello. WORLD. how are YOU?", false),
            "Hello. World. How are you?"
        );
        // random_case is seeded from the clock, so the only honest assertions
        // are invariants. "It contains both cases" is not one: every character
        // landing upper case is a 1-in-64 outcome, and the test would fail at
        // random.
        let mixed = random_case("abcdef");
        assert_eq!(mixed.chars().count(), 6, "the length is untouched");
        assert_eq!(
            mixed.to_lowercase(),
            "abcdef",
            "only the case changes, never the letters"
        );
        assert!(
            mixed.chars().all(|c| c.is_ascii_alphabetic()),
            "every character is still a letter: {mixed}"
        );
        // Over many calls the mix is neither always upper nor always lower,
        // which is the property the command is for.
        let mut saw_upper = false;
        let mut saw_lower = false;
        for _ in 0..64 {
            let s = random_case("abcdef");
            saw_upper |= s.chars().any(|c| c.is_uppercase());
            saw_lower |= s.chars().any(|c| c.is_lowercase());
        }
        assert!(saw_upper && saw_lower, "the case is genuinely mixed");
    }

    #[test]
    fn comments_toggle_both_ways_and_skip_blank_lines() {
        assert_eq!(toggle_block_comment("a\nb\n", "// "), "// a\n// b\n");
        assert_eq!(toggle_block_comment("// a\n// b\n", "// "), "a\nb\n");
        assert_eq!(toggle_block_comment("a\n\nb\n", "// "), "// a\n\n// b\n");
        // Mixed: not every line is commented, so the whole block gets the prefix.
        assert_eq!(toggle_block_comment("// a\nb\n", "// "), "// // a\n// b\n");
        assert_eq!(toggle_stream_comment("a", "/*", "*/"), "/*a*/");
        assert_eq!(toggle_stream_comment("/*a*/", "/*", "*/"), "a");
    }

    #[test]
    fn the_column_editor_series_matches_notepad_s_shape() {
        assert_eq!(
            number_series(1, 1, 4, 2, NumberBase::Decimal),
            vec!["01", "02", "03", "04"]
        );
        assert_eq!(
            number_series(10, 5, 3, 0, NumberBase::Decimal),
            vec!["10", "15", "20"]
        );
        assert_eq!(
            number_series(255, -1, 3, 4, NumberBase::Hex),
            vec!["00ff", "00fe", "00fd"]
        );
        assert_eq!(
            number_series(8, 1, 2, 0, NumberBase::Octal),
            vec!["10", "11"]
        );
        assert_eq!(repeat_text("ab", 3), vec!["ab", "ab", "ab"]);
        assert!(number_series(0, 1, 0, 2, NumberBase::Decimal).is_empty());
    }

    #[test]
    fn split_lines_inserts_a_break_at_the_given_column() {
        assert_eq!(
            split_lines_at("abcdef\nabcdefgh\n", 3),
            "abc\ndef\nabc\ndefgh\n"
        );
        // Short lines are untouched, and column 0 splits nothing.
        assert_eq!(split_lines_at("ab\n", 5), "ab\n");
        assert_eq!(split_lines_at("ab\n", 0), "ab\n");
        // Counts characters, not bytes.
        assert_eq!(split_lines_at("aébc\n", 2), "aé\nbc\n");
    }

    #[test]
    fn transpose_swaps_the_first_two_lines() {
        assert_eq!(transpose_lines("a\nb\nc\n"), "b\na\nc\n");
        assert_eq!(transpose_lines("only\n"), "only\n");
    }

    #[test]
    fn date_time_formats_are_shaped_like_notepad_s() {
        let short = datetime(true);
        // 2026-11-26 11:17
        assert_eq!(short.len(), 16, "short form: {short}");
        assert_eq!(&short[4..5], "-");
        assert_eq!(&short[10..11], " ");
        let long = datetime(false);
        // Thu Jan 01 00:00:00 1970 style: weekday, month, day, time, year.
        assert!(long.contains(' '), "long form: {long}");
        assert!(long.len() > 20);
    }

    #[test]
    fn operations_are_idempotent_where_they_should_be() {
        let once = trim_trailing("a  \nb  \n");
        assert_eq!(trim_trailing(&once), once);
        let sorted = sort_lines("c\na\nb\n", SortMode::LexicographicAsc);
        assert_eq!(sort_lines(&sorted, SortMode::LexicographicAsc), sorted);
        let deduped = remove_any_duplicate_lines("a\nb\na\n");
        assert_eq!(remove_any_duplicate_lines(&deduped), deduped);
    }

    #[test]
    fn operations_on_a_single_line_region_do_nothing_harmful() {
        assert_eq!(
            sort_lines("one line\n", SortMode::LexicographicAsc),
            "one line\n"
        );
        assert_eq!(join_lines("one line\n"), "one line\n");
        assert_eq!(remove_empty_lines("\n", false), "");
    }

    #[test]
    fn tab_to_space_advances_to_the_next_tab_stop() {
        // The naive version replaces each tab with `width` spaces. That reflows
        // the text: a tab after three characters at width 4 is ONE space, not
        // four, because its job is to reach the next stop.
        assert_eq!(tab_to_space("abc\td", 4), "abc d");
        assert_eq!(tab_to_space("\td", 4), "    d");
        assert_eq!(tab_to_space("abcd\td", 4), "abcd    d");
        assert_eq!(tab_to_space("a\tb\tc", 2), "a b c");
        // Width 1 is the floor: a zero-width tab stop would loop forever.
        assert_eq!(tab_to_space("a\tb", 0), "a b");
    }

    #[test]
    fn space_to_tab_leading_touches_only_the_indentation() {
        // Spaces in the middle of a line are alignment the author placed; the
        // Leading form must leave them alone.
        assert_eq!(space_to_tab_leading("    x = 1", 4), "\tx = 1");
        assert_eq!(space_to_tab_leading("x = 1", 4), "x = 1");
        assert_eq!(space_to_tab_leading("  x   y", 4), "  x   y");
        // Each whole tab stop becomes a tab and the remainder stays spaces:
        // six spaces at width 4 is a tab plus two spaces, not six spaces.
        assert_eq!(space_to_tab_leading("      x", 4), "\t  x");
        assert_eq!(space_to_tab_leading("        x", 4), "\t\tx");
    }

    #[test]
    fn space_to_tab_all_converts_every_run() {
        assert_eq!(space_to_tab_all("    x    y", 4), "\tx\ty");
        assert_eq!(space_to_tab_all("  x", 4), "  x");
        // A run broken by a character restarts, so the tail stays spaces.
        assert_eq!(space_to_tab_all("x   y", 4), "x   y");
    }

    #[test]
    fn space_to_tab_round_trips_through_tab_to_space() {
        let src = "\tone\n\t\ttwo\n";
        let expanded = tab_to_space(src, 4);
        assert_eq!(space_to_tab_all(&expanded, 4), src);
    }

    #[test]
    fn the_explicit_comment_operations_do_not_toggle() {
        // Notepad++ separates "Comment" from "Add/Remove Comment" for a reason a
        // toggle cannot serve: a macro that comments a region must comment it, and
        // a toggle on a region that happens to already be commented uncomments it.
        let src = "one\ntwo\n";
        assert_eq!(add_block_comment(src, "// "), "// one\n// two\n");
        // Applying it twice is idempotent in the way a toggle is not: the second
        // call adds a second marker, which is what "always add" means.
        assert_eq!(
            add_block_comment("// one\n", "// "),
            "// // one\n",
            "the explicit form always adds, so it never removes"
        );
        assert_eq!(
            remove_block_comment("// one\n// two\n", "// "),
            "one\ntwo\n"
        );
        // A line without the marker is left alone rather than mangled.
        assert_eq!(remove_block_comment("one\n// two\n", "// "), "one\ntwo\n");
        // Blank lines are not commented.
        assert_eq!(add_block_comment("one\n\n", "// "), "// one\n\n");
    }

    #[test]
    fn the_explicit_stream_comment_wraps_and_unwraps_the_region() {
        let src = "one\ntwo\n";
        let wrapped = add_stream_comment(src, "/* ", " */");
        assert_eq!(wrapped, "/* one\ntwo */\n");
        assert_eq!(remove_stream_comment(&wrapped, "/* ", " */"), "one\ntwo\n");
        // Removing from a region that is not wrapped changes nothing: that is the
        // correct result, and the reason the menu has a separate item for it.
        assert_eq!(remove_stream_comment(src, "/* ", " */"), src);
        // The toggle agrees with the explicit pair.
        assert_eq!(toggle_stream_comment(src, "/* ", " */"), wrapped);
        assert_eq!(toggle_stream_comment(&wrapped, "/* ", " */"), src);
    }

    #[test]
    fn eol_to_space_joins_lines_with_one_space() {
        assert_eq!(eol_to_space("a\nb\nc"), "a b c");
        assert_eq!(eol_to_space("a\r\nb\r\nc"), "a b c");
        // A trailing newline joins to the last line, not to a trailing space.
        assert_eq!(eol_to_space("a\nb\n"), "a b");
        // An empty line is a real line: it contributes nothing between the
        // spaces, so two endings become two spaces.
        assert_eq!(eol_to_space("a\n\nb"), "a  b");
        assert_eq!(eol_to_space(""), "");
        assert_eq!(eol_to_space("only"), "only");
    }
}

#[cfg(test)]
mod datetime_tests {
    use super::{datetime_formatted, valid_datetime_format};

    #[test]
    fn the_validator_accepts_the_specs_the_dialog_will_be_typed_with() {
        for f in [
            "%Y-%m-%d",
            "%d/%m/%Y %H:%M:%S",
            "%a %b %e %H:%M:%S %Y",
            "%Y-%m-%dT%H:%M:%S%:z",
            "%%Y is a literal percent",
            "%-d/%-m",
            "%0e",
        ] {
            assert!(valid_datetime_format(f), "rejected a valid format: {f}");
        }
    }

    #[test]
    fn the_validator_rejects_what_would_panic_chrono() {
        // Every one of these is a half-typed dialog field. Passing them to
        // chrono's format is a panic, which is why the check exists.
        for f in ["%Y-%", "%Q", "%", "%-", "%:z%Y%:", "%9"] {
            assert!(!valid_datetime_format(f), "accepted an invalid format: {f}");
        }
    }

    #[test]
    fn a_bad_format_inserts_something_rather_than_crashing() {
        // The fallback is the short form, so the user sees a date and knows the
        // pattern was wrong; an empty insertion reads as the feature being broken.
        let s = datetime_formatted("%Y-%");
        assert!(
            s.chars().next().is_some_and(|c| c.is_ascii_digit()),
            "fallback produced {s:?}"
        );
        assert_eq!(
            s.chars().filter(|c| *c == '-').count(),
            2,
            "expected the short form"
        );
    }

    #[test]
    fn the_notepad_escape_for_a_slash_is_stripped() {
        // Notepad++ writes a literal `/` as `\/`.
        let s = datetime_formatted("%Y\\/1\\/1");
        assert!(s.starts_with("20"), "got {s:?}");
        assert!(
            s.contains("/1/1"),
            "the escaped slashes did not survive: {s:?}"
        );
        assert!(
            !s.contains('\\'),
            "a backslash leaked into the output: {s:?}"
        );
    }

    #[test]
    fn a_real_format_produces_a_real_date() {
        let s = datetime_formatted("%Y");
        let y: i32 = s.parse().unwrap_or(0);
        assert!(y > 2020 && y < 2100, "year field was {s:?}");
    }
}
