// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Soft wrap: the visual rows a document line is drawn as.
//!
//! The widget is monospaced, so a line of `len` characters occupies
//! `ceil(len / cols)` rows of `cols` characters, and an empty line occupies
//! exactly one. Everything the editor needs to know about wrapped text — which
//! row a caret sits on, where a click lands, what Home and End mean, how far a
//! page scroll moves — comes from this module, which has no UI in it.
//!
//! Rows are addressed as `(line, row_in_line)`. The widget keeps its scroll
//! position as a document line plus a row within that line, so scrolling never
//! needs the row count of the whole document.

/// Characters that fit on one visual row.
pub type Cols = usize;

/// How many visual rows a line of `len` characters takes. An empty line is one
/// row, so the caret always has somewhere to sit.
pub fn rows_for(len: usize, cols: Cols) -> usize {
    if cols == 0 {
        return 1;
    }
    // An empty line still occupies one row, so the caret has somewhere to sit.
    len.div_ceil(cols).max(1)
}

/// The first character index of visual row `row` of a line.
pub fn row_start(row: usize, cols: Cols) -> usize {
    row * cols
}

/// The last character index (exclusive) of visual row `row` of a line of
/// length `len`.
pub fn row_end(row: usize, cols: Cols, len: usize) -> usize {
    row_start(row, cols).saturating_add(cols).min(len)
}

/// The visual row containing character column `col`.
pub fn row_of_col(col: usize, cols: Cols) -> usize {
    col.checked_div(cols).unwrap_or(0)
}

/// Clamp a column to the visible span of its row: what `End` means when a
/// line is wrapped, and what `Home` means on a middle row.
pub fn clamp_col_to_row(col: usize, row: usize, cols: Cols, len: usize) -> usize {
    col.max(row_start(row, cols)).min(row_end(row, cols, len))
}

/// A position in the document as the widget sees it. Ordered by visual row, so
/// comparing two of them answers "which one is higher on screen".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VPos {
    pub line: usize,
    pub row: usize,
}

/// One step up through the visual rows. `prev_len` is the length of the line
/// being moved onto.
pub fn row_up(pos: VPos, cols: Cols, prev_len: usize) -> VPos {
    if pos.row > 0 {
        return VPos {
            line: pos.line,
            row: pos.row - 1,
        };
    }
    if pos.line == 0 {
        return VPos { line: 0, row: 0 };
    }
    let line = pos.line - 1;
    VPos {
        line,
        row: rows_for(prev_len, cols).saturating_sub(1),
    }
}

/// One step down through the visual rows. `len` is the length of the line
/// being moved onto, `line_count` bounds the document.
pub fn row_down(pos: VPos, cols: Cols, len: usize, line_count: usize) -> VPos {
    let last_row = rows_for(len, cols).saturating_sub(1);
    if pos.row < last_row {
        return VPos {
            line: pos.line,
            row: pos.row + 1,
        };
    }
    if pos.line + 1 >= line_count {
        return pos;
    }
    VPos {
        line: pos.line + 1,
        row: 0,
    }
}

/// A window of visual rows, walked from a start position. `rows` yields
/// `(line, row_in_line)` pairs in painting order, stopping at `max` entries.
pub fn walk<F>(start: VPos, line_count: usize, cols: Cols, max: usize, len_of: F) -> Vec<VPos>
where
    F: Fn(usize) -> usize,
{
    let mut out = Vec::new();
    let mut cur = start;
    while out.len() < max && cur.line < line_count {
        out.push(cur);
        let next = row_down(cur, cols, len_of(cur.line), line_count);
        if next == cur {
            // The end of the document: `row_down` cannot advance past it.
            break;
        }
        cur = next;
    }
    out
}

/// A window of visual rows that skips the lines `hidden` reports — code
/// folding. A folded range contributes no rows at all, so a fold changes the
/// row count, the scroll range and every hit test.
pub fn walk_visible<F>(
    start: VPos,
    line_count: usize,
    cols: Cols,
    max: usize,
    len_of: F,
    hidden: &impl Fn(usize) -> bool,
) -> Vec<VPos>
where
    F: Fn(usize) -> usize,
{
    let mut out = Vec::new();
    let mut cur = start;
    while out.len() < max && cur.line < line_count {
        if hidden(cur.line) {
            match next_visible(cur.line, line_count, hidden) {
                Some(l) => {
                    cur = VPos { line: l, row: 0 };
                }
                None => break,
            }
            continue;
        }
        out.push(cur);
        let next = row_down(cur, cols, len_of(cur.line), line_count);
        if next == cur {
            // The end of a line whose successors are all hidden.
            match next_visible(cur.line, line_count, hidden) {
                Some(l) if l > cur.line => {
                    cur = VPos { line: l, row: 0 };
                }
                _ => break,
            }
            continue;
        }
        cur = next;
    }
    out
}

fn next_visible(from: usize, line_count: usize, hidden: &impl Fn(usize) -> bool) -> Option<usize> {
    (from + 1..line_count).find(|&l| !hidden(l))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fold_skips_every_row_of_the_hidden_lines() {
        // Five lines, none wrapped: hiding 1..4 leaves lines 0 and 4.
        let hidden = |l: usize| (1..4).contains(&l);
        let rows = walk_visible(VPos { line: 0, row: 0 }, 5, 80, 10, |_| 3, &hidden);
        assert_eq!(
            rows,
            vec![VPos { line: 0, row: 0 }, VPos { line: 4, row: 0 }]
        );
    }

    #[test]
    fn a_fold_skips_the_rows_of_a_wrapped_hidden_line_too() {
        // Line 1 is 200 characters wide at 80 columns: three rows, all hidden.
        let rows = walk_visible(
            VPos { line: 0, row: 0 },
            3,
            80,
            10,
            |l| if l == 1 { 200 } else { 3 },
            &|l| l == 1,
        );
        assert_eq!(
            rows,
            vec![VPos { line: 0, row: 0 }, VPos { line: 2, row: 0 }]
        );
    }

    #[test]
    fn walking_from_inside_a_fold_jumps_to_the_next_visible_line() {
        let rows = walk_visible(VPos { line: 2, row: 0 }, 5, 80, 10, |_| 3, &|l| l < 4);
        assert_eq!(rows, vec![VPos { line: 4, row: 0 }]);
    }

    #[test]
    fn a_fold_at_the_end_of_the_document_stops_the_walk() {
        let rows = walk_visible(VPos { line: 0, row: 0 }, 4, 80, 10, |_| 3, &|l| l > 0);
        assert_eq!(rows, vec![VPos { line: 0, row: 0 }]);
    }

    #[test]
    fn an_empty_fold_behaves_exactly_like_walk() {
        let plain = walk(VPos { line: 0, row: 0 }, 4, 80, 10, |_| 3);
        let folded = walk_visible(VPos { line: 0, row: 0 }, 4, 80, 10, |_| 3, &|_| false);
        assert_eq!(plain, folded);
    }

    #[test]
    fn row_count_is_ceil_of_len_over_cols() {
        assert_eq!(rows_for(0, 80), 1, "an empty line is one row");
        assert_eq!(rows_for(1, 80), 1);
        assert_eq!(rows_for(80, 80), 1, "exactly one row wide");
        assert_eq!(rows_for(81, 80), 2, "one over wraps to a second row");
        assert_eq!(rows_for(160, 80), 2);
        assert_eq!(rows_for(161, 80), 3);
        assert_eq!(rows_for(1000, 1), 1000);
        assert_eq!(
            rows_for(5, 0),
            1,
            "a zero-width viewport still shows one row"
        );
    }

    #[test]
    fn row_spans_tile_the_line_without_gaps() {
        let cols = 10;
        let len = 35;
        let mut covered = 0;
        for row in 0..rows_for(len, cols) {
            let (s, e) = (row_start(row, cols), row_end(row, cols, len));
            assert_eq!(s, covered, "row {row} starts where the last ended");
            assert!(e > s || s >= len, "row {row} is not empty");
            covered = e;
        }
        assert_eq!(covered, len, "the rows cover the whole line");
    }

    #[test]
    fn row_end_clamps_to_the_line() {
        assert_eq!(row_end(0, 10, 35), 10);
        assert_eq!(row_end(3, 10, 35), 35, "the last row stops at the line end");
        assert_eq!(
            row_end(9, 10, 35),
            35,
            "a row past the end is empty, not out of range"
        );
    }

    #[test]
    fn column_to_row_and_back() {
        assert_eq!(row_of_col(0, 80), 0);
        assert_eq!(row_of_col(79, 80), 0);
        assert_eq!(row_of_col(80, 80), 1);
        assert_eq!(row_of_col(161, 80), 2);
        assert_eq!(row_of_col(5, 0), 0, "zero cols keeps everything on row 0");
    }

    #[test]
    fn home_and_end_stay_inside_the_row() {
        // A 35-character line in 10 columns: row 1 spans 10..20.
        assert_eq!(
            clamp_col_to_row(0, 1, 10, 35),
            10,
            "Home on row 1 goes to its start"
        );
        assert_eq!(
            clamp_col_to_row(34, 1, 10, 35),
            20,
            "End on row 1 goes to its end"
        );
        assert_eq!(
            clamp_col_to_row(35, 3, 10, 35),
            35,
            "End aimed at the line end stays there on the last row"
        );
        assert_eq!(
            clamp_col_to_row(5, 0, 10, 35),
            5,
            "an unwrapped line is unchanged"
        );
    }

    #[test]
    fn moving_up_crosses_to_the_previous_line_last_row() {
        // "aaaa" (1 row) then a 25-char line in 10 cols (3 rows).
        let pos = VPos { line: 1, row: 0 };
        let up = row_up(pos, 10, 4);
        assert_eq!(up, VPos { line: 0, row: 0 });

        let pos = VPos { line: 2, row: 0 };
        let up = row_up(pos, 10, 25);
        assert_eq!(
            up,
            VPos { line: 1, row: 2 },
            "lands on the last row of the long line"
        );

        assert_eq!(
            row_up(VPos { line: 0, row: 0 }, 10, 4),
            VPos { line: 0, row: 0 },
            "top of the document"
        );
        assert_eq!(
            row_up(VPos { line: 0, row: 3 }, 10, 4),
            VPos { line: 0, row: 2 },
            "clamped within the line"
        );
    }

    #[test]
    fn moving_down_walks_the_rows_then_the_next_line() {
        let len = 25; // 3 rows at 10 cols
        let count = 3;
        let mut p = VPos { line: 0, row: 0 };
        p = row_down(p, 10, len, count);
        assert_eq!(p, VPos { line: 0, row: 1 });
        p = row_down(p, 10, len, count);
        assert_eq!(p, VPos { line: 0, row: 2 });
        p = row_down(p, 10, len, count);
        assert_eq!(p, VPos { line: 1, row: 0 }, "rolls onto the next line");

        let bottom = VPos { line: 2, row: 0 };
        assert_eq!(
            row_down(bottom, 10, 4, 3),
            bottom,
            "the last line does not move"
        );
    }

    #[test]
    fn up_then_down_is_a_no_op() {
        let cols = 10;
        let len = 25; // three rows
        for line in 0..5 {
            for row in 0..rows_for(len, cols) {
                let p = VPos { line, row };
                let up = row_up(p, cols, len);
                if up == p {
                    continue; // the top of the document: up cannot move
                }
                assert_eq!(row_down(up, cols, len, 10), p, "round trip from {p:?}");
            }
        }
    }

    #[test]
    fn walking_a_window_yields_rows_in_painting_order() {
        // Lines of 25, 4, 30 chars at 10 cols: 3, 1, 3 rows.
        let lens = [25usize, 4, 30, 0];
        let rows = walk(VPos { line: 0, row: 0 }, lens.len(), 10, 6, |i| lens[i]);
        let got: Vec<(usize, usize)> = rows.iter().map(|p| (p.line, p.row)).collect();
        assert_eq!(
            got,
            vec![(0, 0), (0, 1), (0, 2), (1, 0), (2, 0), (2, 1)],
            "six visible rows across three lines"
        );
    }

    #[test]
    fn walking_from_a_scrolled_position_continues_the_document() {
        let lens = [25usize, 4, 30];
        let rows = walk(VPos { line: 2, row: 1 }, lens.len(), 10, 4, |i| lens[i]);
        let got: Vec<(usize, usize)> = rows.iter().map(|p| (p.line, p.row)).collect();
        assert_eq!(
            got,
            vec![(2, 1), (2, 2)],
            "stops at the end of the document"
        );
    }

    #[test]
    fn walking_an_empty_document_yields_one_row() {
        let rows = walk(VPos { line: 0, row: 0 }, 1, 10, 40, |_| 0);
        assert_eq!(rows, vec![VPos { line: 0, row: 0 }]);
        let none = walk(VPos { line: 0, row: 0 }, 0, 10, 40, |_| 0);
        assert!(none.is_empty(), "no lines, no rows");
    }

    #[test]
    fn a_single_column_viewport_still_terminates() {
        // cols == 1 with a long line: the walk must not loop forever.
        let rows = walk(VPos { line: 0, row: 0 }, 1, 1, 50, |_| 5);
        assert_eq!(
            rows.len(),
            5,
            "five rows of one character, capped at the window"
        );
    }
}
