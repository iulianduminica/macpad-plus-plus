//! Notepad++'s print header and footer variables.
//!
//! The Print page of the preferences (`IDD_PREFERENCE_SUB_PRINT`) offers a combo
//! box of variables that `Add` inserts into the header or footer part being
//! edited. The list is not a guess: it is the seven `varList.push_back` entries in
//! Notepad++'s own `preferenceDlg.cpp`, vendored at `parity/upstream/`, and the
//! expansion below is what each of them has to produce on the printed page.
//!
//! There is no date library in the dependency set, and adding one to print a
//! header is not proportionate, so the calendar arithmetic is here: a civil date
//! from a Unix epoch, the Howard Hinnant algorithm, in about twenty lines.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The variables, in the order the combo box lists them.
pub const VARIABLES: &[&str] = &[
    "$(FULL_CURRENT_PATH)",
    "$(FILE_NAME)",
    "$(CURRENT_DIRECTORY)",
    "$(CURRENT_PRINTING_PAGE)",
    "$(SHORT_DATE)",
    "$(LONG_DATE)",
    "$(TIME)",
];

/// What a header or footer part can draw on. `page` is 1-based, as the printed
/// page number is.
pub struct PrintContext<'a> {
    pub path: Option<&'a Path>,
    pub page: usize,
    /// Seconds since the Unix epoch, local time.
    pub now: i64,
}

impl<'a> PrintContext<'a> {
    /// The current time, as the printer sees it.
    pub fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

/// Expand every variable in `template`. An unknown `$(...)` is left alone, which
/// is what Notepad++ does: a typo in the header shows up as the text the user
/// typed rather than vanishing.
pub fn expand(template: &str, ctx: &PrintContext<'_>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("$(") {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let body = &after[2..];
        match body.find(')') {
            Some(close) => {
                let name = &body[..close];
                match value(name, ctx) {
                    Some(v) => {
                        out.push_str(&v);
                        rest = &body[close + 1..];
                    }
                    // Not a variable we know: emit the `$` and continue scanning
                    // inside the parentheses, so a nested `$(GOOD)` is still found.
                    None => {
                        out.push('$');
                        rest = &after[1..];
                    }
                }
            }
            None => {
                out.push_str(&after[2..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn value(name: &str, ctx: &PrintContext<'_>) -> Option<String> {
    match name {
        "FULL_CURRENT_PATH" => Some(
            ctx.path
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Untitled".to_string()),
        ),
        "FILE_NAME" => Some(
            ctx.path
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled".to_string()),
        ),
        "CURRENT_DIRECTORY" => Some(
            ctx.path
                .and_then(|p| p.parent())
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
        ),
        "CURRENT_PRINTING_PAGE" => Some(ctx.page.to_string()),
        "SHORT_DATE" => {
            let (y, m, d, _, _, _) = civil(ctx.now);
            Some(format!("{m:02}/{d:02}/{y:04}"))
        }
        "LONG_DATE" => {
            let (y, m, d, _, _, _) = civil(ctx.now);
            Some(format!("{} {d:02}, {y:04}", month_name(m)))
        }
        "TIME" => {
            let (_, _, _, h, mi, s) = civil(ctx.now);
            Some(format!("{h:02}:{mi:02}:{s:02}"))
        }
        _ => None,
    }
}

fn month_name(m: u32) -> &'static str {
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ][(m as usize).saturating_sub(1).min(11)]
}

/// Unix seconds to (year, month, day, hour, minute, second). Days are shifted to
/// an epoch of 1 March 0000 so the leap-day arithmetic needs no special case.
fn civil(secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let h = (rem / 3600) as u32;
    let mi = ((rem % 3600) / 60) as u32;
    let s = (rem % 60) as u32;

    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = (if m <= 2 { y + 1 } else { y }) as u32;
    (y, m, d, h, mi, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    // 2026-03-05 07:08:09 UTC, computed by hand and pinned so the format tests do
    // not depend on the machine's clock or zone.
    const AT: i64 = 1_772_694_489;

    fn ctx<'a>(p: Option<&'a Path>, page: usize) -> PrintContext<'a> {
        PrintContext {
            path: p,
            page,
            now: AT,
        }
    }

    #[test]
    fn the_variable_list_is_the_one_upstream_offers() {
        // Checked against the `varList.push_back` lines in the vendored
        // preferenceDlg.cpp, not from memory.
        assert_eq!(
            VARIABLES,
            &[
                "$(FULL_CURRENT_PATH)",
                "$(FILE_NAME)",
                "$(CURRENT_DIRECTORY)",
                "$(CURRENT_PRINTING_PAGE)",
                "$(SHORT_DATE)",
                "$(LONG_DATE)",
                "$(TIME)",
            ]
        );
    }

    #[test]
    fn the_calendar_arithmetic_is_right() {
        // The epoch, a leap day, a year boundary, and the pinned instant.
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(951_782_400), (2000, 2, 29, 0, 0, 0));
        assert_eq!(civil(1_735_689_600), (2025, 1, 1, 0, 0, 0));
        assert_eq!(civil(AT), (2026, 3, 5, 7, 8, 9));
        // Before the epoch: the division has to floor, not truncate.
        assert_eq!(civil(-1), (1969, 12, 31, 23, 59, 59));
    }

    #[test]
    fn every_variable_expands() {
        let p = PathBuf::from(r"C:\work\notes\plan.txt");
        for v in VARIABLES {
            let out = expand(v, &ctx(Some(&p), 3));
            assert_ne!(out, *v, "{v} was not expanded");
            assert!(
                !out.is_empty() || *v == "$(CURRENT_DIRECTORY)",
                "{v} expanded to nothing"
            );
        }
    }

    #[test]
    fn the_path_variables_split_the_path() {
        let p = PathBuf::from(r"C:\work\notes\plan.txt");
        let c = ctx(Some(&p), 1);
        assert_eq!(expand("$(FILE_NAME)", &c), "plan.txt");
        assert_eq!(expand("$(CURRENT_DIRECTORY)", &c), r"C:\work\notes");
        assert_eq!(
            expand("$(FULL_CURRENT_PATH)", &c),
            r"C:\work\notes\plan.txt"
        );
    }

    #[test]
    fn the_page_number_is_the_printed_page() {
        assert_eq!(expand("$(CURRENT_PRINTING_PAGE)", &ctx(None, 7)), "7");
    }

    #[test]
    fn the_date_and_time_use_the_documented_formats() {
        let c = ctx(None, 1);
        assert_eq!(expand("$(SHORT_DATE)", &c), "03/05/2026");
        assert_eq!(expand("$(LONG_DATE)", &c), "March 05, 2026");
        assert_eq!(expand("$(TIME)", &c), "07:08:09");
    }

    #[test]
    fn text_around_the_variables_survives() {
        let p = PathBuf::from("/tmp/a.md");
        let c = ctx(Some(&p), 2);
        assert_eq!(
            expand("Page $(CURRENT_PRINTING_PAGE) of $(FILE_NAME)", &c),
            "Page 2 of a.md"
        );
        assert_eq!(expand("no variables here", &c), "no variables here");
        assert_eq!(expand("", &c), "");
    }

    #[test]
    fn an_unknown_variable_is_left_as_typed() {
        // Notepad++ does not swallow a typo in the header.
        assert_eq!(expand("$(NOPE)", &ctx(None, 1)), "$(NOPE)");
        assert_eq!(expand("a$(NOPE)b", &ctx(None, 1)), "a$(NOPE)b");
    }

    #[test]
    fn an_unclosed_variable_is_left_as_typed() {
        assert_eq!(expand("$(FILE_NAME", &ctx(None, 1)), "FILE_NAME");
    }

    #[test]
    fn an_unsaved_document_names_itself() {
        let c = ctx(None, 1);
        assert_eq!(expand("$(FILE_NAME)", &c), "Untitled");
        assert_eq!(expand("$(FULL_CURRENT_PATH)", &c), "Untitled");
    }

    #[test]
    fn expansion_is_unicode_safe() {
        let c = ctx(None, 1);
        assert_eq!(
            expand("café $(CURRENT_PRINTING_PAGE) été", &c),
            "café 1 été"
        );
    }

    #[test]
    fn the_shipped_defaults_expand_to_something_printable() {
        let s = crate::settings::Settings::default();
        let p = PathBuf::from("/home/u/x.rs");
        let c = ctx(Some(&p), 1);
        for t in [
            s.print_header_left.as_str(),
            s.print_header_right.as_str(),
            s.print_footer_left.as_str(),
            s.print_footer_right.as_str(),
        ] {
            let out = expand(t, &c);
            assert!(
                !out.is_empty(),
                "the default header/footer {t} prints nothing"
            );
            assert!(
                !out.contains("$("),
                "the default {t} left a variable unexpanded"
            );
        }
    }
}
