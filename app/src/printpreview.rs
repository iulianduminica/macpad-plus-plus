// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Notepad++'s Print Preview: the document laid out into pages.

/// Today's date as `YYYY-MM-DD`, for a header or footer.
///
/// Civil dates from a Unix epoch count, done by hand, so the app does not gain a
/// date library for one string. This is Howard Hinnant's `civil_from_days`:
/// days-since-0000-03-01, which puts February at the end of the year so the leap
/// day falls out of the arithmetic without a special case.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // 719468 is the number of days from 0000-03-01 to 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// One page of the preview.
///
/// The preview is not a picture of the print dialog. It shows what the printer
/// will get: the same margins, the same header and footer, the same page breaks,
/// the same page numbers. If the preview and the print output disagree, the
/// preview is a lie — so both are built from this pagination.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintPage {
    /// The 1-based page number.
    pub number: usize,
    /// The lines shown on this page, as (line number, text).
    pub lines: Vec<(usize, String)>,
    /// The header text, with the fields already substituted.
    pub header: String,
    /// The footer text, with the fields already substituted.
    pub footer: String,
}

/// Substitute Notepad++'s preview fields into a header/footer string.
///
/// `$(...)` is upstream's syntax, and the names are its names. A name we do not
/// know expands to nothing rather than to a guess: the user sees the gap in the
/// preview, which is their problem to notice, instead of a value we invented.
pub fn fill_fields(template: &str, title: &str, page: usize, pages: usize, date: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find(')') {
            Some(end) => {
                let name = &after[..end];
                let value = match name {
                    "FILE_NAME" | "FULLPATH" => title,
                    "PAGE_NUMBER" | "CURRENT_LINE" => &page.to_string(),
                    "N" | "TOTAL_PAGE_NUMBER" => &pages.to_string(),
                    "DATE" | "DATE_SHORT" | "TIME" => date,
                    _ => "",
                };
                out.push_str(value);
                rest = &after[end + 1..];
            }
            // An unterminated `$(` is literal text, not a field: swallowing the
            // rest of the line would silently eat what the user typed.
            None => {
                out.push_str("$(");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Lay the lines out into pages.
///
/// `lines_per_page` is what fits between the header, the footer and the margins;
/// the caller measures it, because only the caller knows the font size and the
/// window height.
pub fn paginate(
    lines: &[(usize, String)],
    lines_per_page: usize,
    title: &str,
    header: &str,
    footer: &str,
    date: &str,
) -> Vec<PrintPage> {
    if lines_per_page == 0 || lines.is_empty() {
        return Vec::new();
    }
    let pages_needed = lines.len().div_ceil(lines_per_page);
    lines
        .chunks(lines_per_page)
        .enumerate()
        .map(|(i, chunk)| PrintPage {
            number: i + 1,
            lines: chunk.to_vec(),
            header: fill_fields(header, title, i + 1, pages_needed, date),
            footer: fill_fields(footer, title, i + 1, pages_needed, date),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> Vec<(usize, String)> {
        (1..=n).map(|i| (i, format!("line {i}"))).collect()
    }

    #[test]
    fn pagination_splits_at_the_page_boundary_and_numbers_pages() {
        let p = paginate(&lines(10), 4, "f.txt", "", "", "2026-01-01");
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].lines.len(), 4);
        assert_eq!(p[2].lines.len(), 2);
        assert_eq!(p[2].number, 3);
        // Line numbers follow the source, not the page.
        assert_eq!(p[2].lines[0].0, 9);
    }

    #[test]
    fn the_header_sees_the_page_it_is_on() {
        let p = paginate(
            &lines(10),
            4,
            "f.txt",
            "$(FILE_NAME) page $(PAGE_NUMBER) of $(N)",
            "",
            "d",
        );
        assert_eq!(p[0].header, "f.txt page 1 of 3");
        assert_eq!(p[2].header, "f.txt page 3 of 3");
    }

    #[test]
    fn an_unknown_field_is_not_silently_invented() {
        let s = fill_fields("$(NOT_A_FIELD) x", "t", 1, 1, "d");
        assert_eq!(s, " x");
    }

    #[test]
    fn an_unterminated_field_does_not_swallow_the_rest() {
        let s = fill_fields("a $(PAGE_NUMBER b", "t", 7, 9, "d");
        assert!(s.contains("$(PAGE_NUMBER b"), "the tail was eaten: {s}");
    }

    #[test]
    fn a_page_size_of_zero_produces_no_pages_rather_than_dividing_by_zero() {
        assert!(paginate(&lines(10), 0, "f", "", "", "d").is_empty());
        assert!(paginate(&[], 4, "f", "", "", "d").is_empty());
    }

    #[test]
    fn a_document_that_fits_is_exactly_one_page() {
        let p = paginate(&lines(4), 4, "f", "", "", "d");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].number, 1);
    }

    /// The conversion, factored out of `today` so it can be tested on fixed days.
    fn civil(days: i64) -> String {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        format!("{y:04}-{m:02}-{d:02}")
    }

    #[test]
    fn the_epoch_conversion_matches_known_dates() {
        // Day 0 is the Unix epoch; these are the boundaries where a March-based
        // year scheme is easy to get wrong.
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(59), "1970-03-01"); // 1970 is not a leap year
        assert_eq!(civil(365), "1971-01-01");
        assert_eq!(civil(366), "1971-01-02");
        assert_eq!(civil(-1), "1969-12-31"); // the day before the epoch
        assert_eq!(civil(19_905), "2024-07-01");
        assert_eq!(civil(20_089), "2025-01-01");
        assert_eq!(civil(10_956), "1999-12-31");
        // Leap day in 2000, which is divisible by 400 and so is a leap year,
        // and 2100, which is divisible by 100 and so is not.
        assert_eq!(civil(11_016), "2000-02-29");
        assert_eq!(civil(11_017), "2000-03-01");
        assert_eq!(civil(47_540), "2100-02-28");
    }

    #[test]
    fn today_is_a_real_civil_date() {
        // The shape, plus agreement with the system's own date.
        let s = today();
        assert_eq!(s.len(), 10, "{s}");
        let y: i32 = s[0..4].parse().expect("year");
        let m: u32 = s[5..7].parse().expect("month");
        let d: u32 = s[8..10].parse().expect("day");
        assert!(y > 2020 && y < 3000, "year {y}");
        assert!((1..=12).contains(&m), "month {m}");
        assert!((1..=31).contains(&d), "day {d}");
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert_eq!(s, civil(secs.div_euclid(86_400)), "today() vs civil()");
    }
}
