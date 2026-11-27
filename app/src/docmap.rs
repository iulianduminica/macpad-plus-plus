// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Document Map: a miniature of the whole file, with the visible window
//! marked on it, that you click to scroll.
//!
//! The drawing is a few pixels per line, so the interesting part is the
//! geometry, and the geometry is pure: which document line a point on the map
//! stands for, where a line is drawn, and where the viewport rectangle goes.
//! Those are tested here without an egui context.

/// The height, in points, given to each document line. A map is drawn at one
/// row per line when it fits, and samples every `step`-th line when it does
/// not, so a million-line file costs the same few hundred bars as a small one.
pub fn row_step(line_count: usize, height: f32) -> usize {
    let rows = height.floor() as usize;
    if rows == 0 || line_count <= rows {
        1
    } else {
        // Round up, so the last line still lands inside the map.
        line_count.div_ceil(rows)
    }
}

/// The y, in points from the top of the map, of the row for `line`.
pub fn row_y(line: usize, height: f32, line_count: usize) -> f32 {
    let step = row_step(line_count, height);
    let row = line / step;
    let rows = line_count.div_ceil(step);
    if rows <= 1 {
        return 0.0;
    }
    (row as f32) * (height / (rows - 1) as f32)
}

/// The document line a point on the map stands for.
pub fn line_at(y: f32, height: f32, line_count: usize) -> usize {
    if line_count == 0 {
        return 0;
    }
    let step = row_step(line_count, height);
    let rows = line_count.div_ceil(step).max(1);
    let frac = if height > 0.0 {
        (y / height).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let row = (frac * (rows - 1) as f32).round() as usize;
    // The last row of a sampled map stands for the end of the file, so clicking
    // the bottom reaches the last line rather than the last sampled one.
    if row >= rows - 1 {
        return line_count - 1;
    }
    row * step
}

/// The vertical span of the visible window on the map.
pub fn viewport(top: usize, visible: usize, height: f32, line_count: usize) -> (f32, f32) {
    if line_count == 0 {
        return (0.0, height);
    }
    let top = top.min(line_count - 1);
    let bottom = top
        .saturating_add(visible.saturating_sub(1))
        .min(line_count - 1);
    let y0 = row_y(top, height, line_count);
    // The bottom edge sits just past the last visible line, so a window that
    // shows the whole file fills the map.
    let y1 = row_y(bottom + 1, height, line_count).max(y0 + 1.0);
    (y0, y1.min(height))
}

/// The width of a line's bar: proportional to how much text the line holds,
/// with a sliver for an empty line so it is still visible.
pub fn bar_width(line_len: usize, max_len: usize, width: f32) -> f32 {
    if max_len == 0 {
        return 1.0f32.min(width);
    }
    let frac = (line_len as f32) / (max_len as f32);
    (frac * width).max(1.0f32.min(width)).min(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_that_fits_gives_every_line_its_own_row() {
        assert_eq!(row_step(40, 600.0), 1);
        assert_eq!(row_step(1, 600.0), 1);
    }

    #[test]
    fn a_map_too_small_for_the_file_samples_lines() {
        assert_eq!(row_step(1000, 100.0), 10);
        assert_eq!(row_step(1_000_000, 600.0), 1667);
    }

    #[test]
    fn the_first_line_is_at_the_top_and_the_last_at_the_bottom() {
        let h = 500.0;
        let n = 100;
        assert_eq!(row_y(0, h, n), 0.0);
        assert!((row_y(n - 1, h, n) - h).abs() < 0.001);
    }

    #[test]
    fn rows_increase_monotonically() {
        let h = 300.0;
        let n = 500;
        let mut prev = -1.0;
        for line in 0..n {
            let y = row_y(line, h, n);
            assert!(y >= prev, "line {line} drew above its predecessor");
            prev = y;
        }
        assert!(prev <= h);
    }

    #[test]
    fn a_point_maps_back_to_the_line_it_drew() {
        let h = 500.0;
        let n = 100;
        for line in [0usize, 1, 25, 50, 99] {
            let y = row_y(line, h, n);
            assert_eq!(line_at(y, h, n), line, "round trip for line {line}");
        }
    }

    #[test]
    fn the_round_trip_survives_sampling() {
        let h = 100.0;
        let n = 1000;
        // Sampled maps land on the sampled grid; every hit is a real line.
        for y in [0.0, 25.0, 50.0, 75.0, 100.0] {
            let line = line_at(y, h, n);
            assert!(line < n, "line {line} is inside the file");
        }
        assert_eq!(line_at(0.0, h, n), 0);
        assert_eq!(line_at(h, h, n), n - 1);
    }

    #[test]
    fn a_point_outside_the_map_clamps() {
        assert_eq!(line_at(-40.0, 500.0, 100), 0);
        assert_eq!(line_at(900.0, 500.0, 100), 99);
    }

    #[test]
    fn a_window_showing_the_whole_file_fills_the_map() {
        let h = 400.0;
        let (y0, y1) = viewport(0, 100, h, 100);
        assert_eq!(y0, 0.0);
        assert!((y1 - h).abs() < 0.001);
    }

    #[test]
    fn a_window_at_the_top_starts_at_the_top() {
        let (y0, y1) = viewport(0, 20, 400.0, 100);
        assert_eq!(y0, 0.0);
        assert!(y1 > y0);
        assert!(y1 < 400.0);
    }

    #[test]
    fn a_window_at_the_bottom_ends_at_the_bottom() {
        let h = 400.0;
        let (y0, y1) = viewport(80, 20, h, 100);
        assert!(y0 > 0.0);
        assert!((y1 - h).abs() < 0.001);
    }

    #[test]
    fn a_window_in_the_middle_is_in_the_middle() {
        let (y0, y1) = viewport(50, 20, 400.0, 100);
        assert!(y0 > 100.0 && y0 < 300.0, "y0 = {y0}");
        assert!(y1 > y0);
    }

    #[test]
    fn a_viewport_past_the_end_is_clamped_not_panicked() {
        let (y0, y1) = viewport(500, 20, 400.0, 100);
        assert!(y0 <= y1 && y1 <= 400.0);
    }

    #[test]
    fn an_empty_document_gives_the_whole_map() {
        assert_eq!(viewport(0, 10, 400.0, 0), (0.0, 400.0));
        assert_eq!(line_at(120.0, 400.0, 0), 0);
    }

    #[test]
    fn bar_width_is_proportional_and_never_invisible() {
        assert_eq!(bar_width(100, 100, 80.0), 80.0);
        assert_eq!(bar_width(50, 100, 80.0), 40.0);
        assert_eq!(bar_width(0, 100, 80.0), 1.0, "an empty line is a sliver");
        assert_eq!(bar_width(0, 0, 80.0), 1.0);
        assert!(bar_width(7, 100, 80.0) >= 1.0);
    }

    #[test]
    fn a_zero_height_map_does_not_divide_by_zero() {
        assert_eq!(row_y(5, 0.0, 100), 0.0);
        assert_eq!(line_at(0.0, 0.0, 100), 0);
        let (y0, y1) = viewport(0, 10, 0.0, 100);
        assert!(y0 <= y1);
    }
}
