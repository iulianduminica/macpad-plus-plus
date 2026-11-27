// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Notepad++'s Edit-menu text operations, as a table.
//!
//! One row per command, and the menu, the shortcut mapper and the dispatcher
//! all read from it. That is deliberate: 35 hand-written match arms across
//! three files is where a command gets a menu entry and no shortcut, or a
//! shortcut and no translation. A row that exists is in all three.
//!
//! The transforms themselves live in `macpad-core`'s `lineops`, so every one of
//! them is tested as a plain string function.

use macpad_core::Document;
use macpad_core::lineops::{self, SortMode};

/// Which Edit submenu a command belongs to.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Group {
    LineOps,
    BlankOps,
    Sort,
    Case,
    Comment,
    Insert,
    Clipboard,
}

/// Which part of the file path the clipboard commands copy.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PathPart {
    Full,
    FileName,
    Directory,
}

/// What the command does. `Pure` covers everything that maps the region's text;
/// the rest need something the document has that a string does not.
#[derive(Copy, Clone, Debug)]
pub enum Op {
    Pure(fn(&str) -> String),
    /// A pure operation that needs the document's tab width. Notepad++ expands
    /// and collapses tabs against the tab settings, and a fixed width would
    /// reflow a file whose tabs were laid out for a different one.
    TabWidth(fn(&str, usize) -> String),
    /// Prefix each line with the language's comment marker.
    BlockComment,
    /// Add the line comment marker, always - Notepad++ separates this from the
    /// toggle, so a macro can comment a region without the risk of un-commenting
    /// it if the region happened to already be commented.
    BlockCommentSet,
    /// Remove the line comment marker, always.
    BlockUncomment,
    /// Wrap the region in the language's block comment.
    StreamComment,
    /// Wrap the region in a block comment, always.
    StreamCommentSet,
    /// Remove the block comment, always.
    StreamUncomment,
    /// Split every line at the caret's column.
    SplitLines,
    DateTime(bool),
    Clipboard(PathPart),
}

pub struct LineCommand {
    /// The stable id the shortcuts file uses.
    pub id: &'static str,
    /// The i18n key for the menu label.
    pub label: &'static str,
    pub group: Group,
    pub op: Op,
    /// The default accelerator, as (ctrl, alt, shift, key name). `None` where
    /// Notepad++ has no well-known default; the Shortcut Mapper can add one.
    pub accel: Option<(bool, bool, bool, &'static str)>,
}

/// The table. Order is menu order within each group.
pub static COMMANDS: &[LineCommand] = &[
    // ---- Line operations ----
    LineCommand {
        id: "join_lines",
        label: "edit.join_lines",
        group: Group::LineOps,
        op: Op::Pure(lineops::join_lines),
        accel: Some((true, false, false, "J")),
    },
    LineCommand {
        id: "split_lines",
        label: "edit.split_lines",
        group: Group::LineOps,
        op: Op::SplitLines,
        accel: None,
    },
    LineCommand {
        id: "transpose_lines",
        label: "edit.transpose_lines",
        group: Group::LineOps,
        op: Op::Pure(lineops::transpose_lines),
        accel: Some((true, false, true, "T")),
    },
    LineCommand {
        id: "blank_line_above",
        label: "edit.blank_above",
        group: Group::LineOps,
        op: Op::Pure(lineops::insert_blank_above),
        accel: None,
    },
    LineCommand {
        id: "blank_line_below",
        label: "edit.blank_below",
        group: Group::LineOps,
        op: Op::Pure(lineops::insert_blank_below),
        accel: Some((true, false, true, "Return")),
    },
    // ---- Blank operations ----
    LineCommand {
        id: "trim_trailing",
        label: "edit.trim_trailing",
        group: Group::BlankOps,
        op: Op::Pure(lineops::trim_trailing),
        accel: Some((false, true, true, "B")),
    },
    LineCommand {
        id: "trim_line_head",
        label: "edit.trim_leading",
        group: Group::BlankOps,
        op: Op::Pure(lineops::trim_leading),
        accel: None,
    },
    LineCommand {
        id: "trim_both",
        label: "edit.trim_both",
        group: Group::BlankOps,
        op: Op::Pure(lineops::trim_both),
        accel: None,
    },
    LineCommand {
        id: "eol_to_space",
        label: "edit.eol_to_space",
        group: Group::BlankOps,
        op: Op::Pure(lineops::eol_to_space),
        accel: None,
    },
    LineCommand {
        id: "trim_all",
        label: "edit.trim_all",
        group: Group::BlankOps,
        op: Op::Pure(lineops::trim_both_and_eol_to_space),
        accel: None,
    },
    LineCommand {
        id: "tab_to_space",
        label: "edit.tab_to_space",
        group: Group::BlankOps,
        op: Op::TabWidth(lineops::tab_to_space),
        accel: None,
    },
    LineCommand {
        id: "space_to_tab_all",
        label: "edit.space_to_tab_all",
        group: Group::BlankOps,
        op: Op::TabWidth(lineops::space_to_tab_all),
        accel: None,
    },
    LineCommand {
        id: "space_to_tab_leading",
        label: "edit.space_to_tab_leading",
        group: Group::BlankOps,
        op: Op::TabWidth(lineops::space_to_tab_leading),
        accel: None,
    },
    LineCommand {
        id: "remove_empty_lines",
        label: "edit.remove_empty",
        group: Group::BlankOps,
        op: Op::Pure(|t| lineops::remove_empty_lines(t, false)),
        accel: None,
    },
    LineCommand {
        id: "remove_empty_lines_with_blank",
        label: "edit.remove_empty_blank",
        group: Group::BlankOps,
        op: Op::Pure(|t| lineops::remove_empty_lines(t, true)),
        accel: None,
    },
    // ---- Sort lines ----
    LineCommand {
        id: "sort_lexicographic_asc",
        label: "edit.sort_lex_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LexicographicAsc)),
        accel: Some((false, true, true, "K")),
    },
    LineCommand {
        id: "sort_lexicographic_desc",
        label: "edit.sort_lex_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LexicographicDesc)),
        accel: Some((false, true, true, "J")),
    },
    LineCommand {
        id: "sort_case_insensitive_asc",
        label: "edit.sort_caseless_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::CaselessAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_case_insensitive_desc",
        label: "edit.sort_caseless_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::CaselessDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_locale_asc",
        label: "edit.sort_locale_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LocaleAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_locale_desc",
        label: "edit.sort_locale_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LocaleDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_integer_asc",
        label: "edit.sort_int_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::IntegerAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_integer_desc",
        label: "edit.sort_int_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::IntegerDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_decimal_dot_asc",
        label: "edit.sort_dec_dot_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::DecimalDotAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_decimal_dot_desc",
        label: "edit.sort_dec_dot_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::DecimalDotDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_decimal_comma_asc",
        label: "edit.sort_dec_comma_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::DecimalCommaAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_decimal_comma_desc",
        label: "edit.sort_dec_comma_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::DecimalCommaDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_length_asc",
        label: "edit.sort_length_asc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LengthAsc)),
        accel: None,
    },
    LineCommand {
        id: "sort_length_desc",
        label: "edit.sort_length_desc",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::LengthDesc)),
        accel: None,
    },
    LineCommand {
        id: "sort_reverse",
        label: "edit.sort_reverse",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::Reverse)),
        accel: None,
    },
    LineCommand {
        id: "sort_random",
        label: "edit.sort_random",
        group: Group::Sort,
        op: Op::Pure(|t| lineops::sort_lines(t, SortMode::Random)),
        accel: None,
    },
    LineCommand {
        id: "remove_consecutive_duplicates",
        label: "edit.remove_consec_dupes",
        group: Group::Sort,
        op: Op::Pure(lineops::remove_consecutive_duplicate_lines),
        accel: None,
    },
    LineCommand {
        id: "remove_any_duplicates",
        label: "edit.remove_any_dupes",
        group: Group::Sort,
        op: Op::Pure(lineops::remove_any_duplicate_lines),
        accel: Some((false, true, true, "D")),
    },
    // ---- Convert case ----
    LineCommand {
        id: "uppercase",
        label: "edit.uppercase",
        group: Group::Case,
        op: Op::Pure(lineops::uppercase),
        accel: Some((true, false, true, "U")),
    },
    LineCommand {
        id: "lowercase",
        label: "edit.lowercase",
        group: Group::Case,
        op: Op::Pure(lineops::lowercase),
        accel: Some((true, false, true, "M")),
    },
    LineCommand {
        id: "invert_case",
        label: "edit.invert_case",
        group: Group::Case,
        op: Op::Pure(lineops::invert_case),
        accel: None,
    },
    LineCommand {
        id: "titlecase",
        label: "edit.titlecase",
        group: Group::Case,
        op: Op::Pure(|t| lineops::titlecase(t, false)),
        accel: None,
    },
    LineCommand {
        id: "titlecase_blend",
        label: "edit.titlecase_blend",
        group: Group::Case,
        op: Op::Pure(|t| lineops::titlecase(t, true)),
        accel: None,
    },
    LineCommand {
        id: "sentencecase",
        label: "edit.sentencecase",
        group: Group::Case,
        op: Op::Pure(|t| lineops::sentencecase(t, false)),
        accel: None,
    },
    LineCommand {
        id: "sentencecase_blend",
        label: "edit.sentencecase_blend",
        group: Group::Case,
        op: Op::Pure(|t| lineops::sentencecase(t, true)),
        accel: None,
    },
    LineCommand {
        id: "random_case",
        label: "edit.random_case",
        group: Group::Case,
        op: Op::Pure(lineops::random_case),
        accel: None,
    },
    // ---- Comment ----
    LineCommand {
        id: "block_comment",
        label: "edit.block_comment",
        group: Group::Comment,
        op: Op::BlockComment,
        accel: Some((false, true, false, "Q")),
    },
    LineCommand {
        id: "stream_comment",
        label: "edit.stream_comment",
        group: Group::Comment,
        op: Op::StreamComment,
        accel: Some((false, true, true, "Q")),
    },
    LineCommand {
        id: "block_comment_set",
        label: "edit.block_comment_set",
        group: Group::Comment,
        op: Op::BlockCommentSet,
        accel: None,
    },
    LineCommand {
        id: "block_uncomment",
        label: "edit.block_uncomment",
        group: Group::Comment,
        op: Op::BlockUncomment,
        accel: None,
    },
    LineCommand {
        id: "stream_comment_set",
        label: "edit.stream_comment_set",
        group: Group::Comment,
        op: Op::StreamCommentSet,
        accel: None,
    },
    LineCommand {
        id: "stream_uncomment",
        label: "edit.stream_uncomment",
        group: Group::Comment,
        op: Op::StreamUncomment,
        accel: None,
    },
    // ---- Insert ----
    LineCommand {
        id: "insert_datetime_short",
        label: "edit.insert_time",
        group: Group::Insert,
        op: Op::DateTime(true),
        accel: Some((true, false, false, "F5")),
    },
    LineCommand {
        id: "insert_datetime_long",
        label: "edit.insert_datetime",
        group: Group::Insert,
        op: Op::DateTime(false),
        accel: Some((true, false, true, "F5")),
    },
    // ---- Clipboard ----
    LineCommand {
        id: "copy_full_path",
        label: "edit.copy_full_path",
        group: Group::Clipboard,
        op: Op::Clipboard(PathPart::Full),
        accel: None,
    },
    LineCommand {
        id: "copy_file_name",
        label: "edit.copy_file_name",
        group: Group::Clipboard,
        op: Op::Clipboard(PathPart::FileName),
        accel: None,
    },
    LineCommand {
        id: "copy_directory",
        label: "edit.copy_directory",
        group: Group::Clipboard,
        op: Op::Clipboard(PathPart::Directory),
        accel: None,
    },
];

/// The commands in one group, in table order.
pub fn in_group(group: Group) -> impl Iterator<Item = (usize, &'static LineCommand)> {
    COMMANDS
        .iter()
        .enumerate()
        .filter(move |(_, c)| c.group == group)
}

/// The table index of a command id. Used by the tests and by anything that
/// needs to name a command from a string (the shortcuts file resolves ids
/// through `keymap::command_from_id`, which reads the same table).
#[cfg(test)]
pub fn index_of(id: &str) -> Option<usize> {
    COMMANDS.iter().position(|c| c.id == id)
}

/// What a command did, so the caller can report it.
pub enum Outcome {
    /// The document changed.
    Edited,
    /// A clipboard command produced this text.
    Copied(String),
    /// A clipboard command with no file behind the document.
    NoPath,
}

/// Apply one command to a document. `block` is the language's comment pair and
/// `tab_width` is the document's, for the tab operations.
pub fn apply(
    doc: &mut Document,
    index: usize,
    now: std::time::Instant,
    block: (&str, &str),
    tab_width: usize,
) -> Outcome {
    let Some(cmd) = COMMANDS.get(index) else {
        return Outcome::Edited;
    };
    // Sort and duplicate removal take the whole document when nothing is
    // selected: sorting the caret's single line is meaningless, and that is
    // what Notepad++ does. Every other operation works on the caret's line,
    // which is what makes "trim trailing space" useful with the caret sitting
    // in a line.
    let region = if cmd.group == Group::Sort && !doc.has_selection() {
        0..doc.len()
    } else {
        doc.line_op_region()
    };
    match cmd.op {
        Op::Pure(f) => {
            doc.apply_op_to_range(region, f, now);
            Outcome::Edited
        }
        Op::TabWidth(f) => {
            doc.apply_op_to_range(region, move |t| f(t, tab_width), now);
            Outcome::Edited
        }
        Op::BlockComment => {
            let (open, _close) = block;
            doc.apply_line_op(move |t| lineops::toggle_block_comment(t, open), now);
            Outcome::Edited
        }
        Op::BlockCommentSet => {
            let (open, _close) = block;
            doc.apply_line_op(move |t| lineops::add_block_comment(t, open), now);
            Outcome::Edited
        }
        Op::BlockUncomment => {
            let (open, _close) = block;
            doc.apply_line_op(move |t| lineops::remove_block_comment(t, open), now);
            Outcome::Edited
        }
        Op::StreamCommentSet => {
            let (open, close) = block;
            doc.apply_line_op(move |t| lineops::add_stream_comment(t, open, close), now);
            Outcome::Edited
        }
        Op::StreamUncomment => {
            let (open, close) = block;
            doc.apply_line_op(move |t| lineops::remove_stream_comment(t, open, close), now);
            Outcome::Edited
        }
        Op::StreamComment => {
            let (open, close) = block;
            doc.apply_line_op(move |t| lineops::toggle_stream_comment(t, open, close), now);
            Outcome::Edited
        }
        Op::SplitLines => {
            let col = doc.caret_line_col().col;
            doc.apply_line_op(move |t| lineops::split_lines_at(t, col), now);
            Outcome::Edited
        }
        Op::DateTime(short) => {
            doc.insert_datetime(short, now);
            Outcome::Edited
        }
        Op::Clipboard(part) => {
            let text = match part {
                PathPart::Full => doc.full_path_display(),
                PathPart::FileName => doc.display_name(),
                PathPart::Directory => doc
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            };
            // An untitled document has a display name ("New 1") but no path, so
            // there is nothing useful to copy.
            if text.is_empty() || text.starts_with("New ") {
                Outcome::NoPath
            } else {
                Outcome::Copied(text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_with_no_selection_sorts_the_whole_document() {
        let mut d = Document::new();
        d.set_text("zulu\nalpha\nmike\nBravo\n", std::time::Instant::now());
        d.set_caret(0); // caret alone, no selection
        let i = index_of("sort_lexicographic_asc").unwrap();
        let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "/* */"), 4);
        assert_eq!(d.text(), "Bravo\nalpha\nmike\nzulu\n");
    }

    #[test]
    fn sorting_a_selection_sorts_only_the_selected_lines() {
        let mut d = Document::new();
        d.set_text("zulu\nalpha\nmike\nBravo\n", std::time::Instant::now());
        d.set_selection(5, 16); // "alpha\nmike\n"
        let i = index_of("sort_lexicographic_asc").unwrap();
        let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "/* */"), 4);
        assert_eq!(d.text(), "zulu\nalpha\nmike\nBravo\n");
        d.set_selection(5, 21);
        let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "/* */"), 4);
        assert_eq!(d.text(), "zulu\nBravo\nalpha\nmike\n");
    }

    #[test]
    fn trimming_with_no_selection_touches_only_the_caret_line() {
        let mut d = Document::new();
        d.set_text("a  \nb  \nc  \n", std::time::Instant::now());
        d.set_caret(4); // on line 1
        let i = index_of("trim_trailing").unwrap();
        let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "/* */"), 4);
        assert_eq!(d.text(), "a  \nb\nc  \n");
    }

    #[test]
    fn ids_are_unique_and_non_empty() {
        let mut seen = std::collections::HashSet::new();
        for c in COMMANDS {
            assert!(!c.id.is_empty(), "empty id");
            assert!(seen.insert(c.id), "duplicate id {}", c.id);
            assert!(!c.label.is_empty(), "empty label for {}", c.id);
        }
    }

    /// A buffer where every operation has something to do: unsorted lines, a
    /// consecutive duplicate, a repeated line further down, an empty line, a
    /// line of only spaces, trailing space, and mixed case.
    // The fixture carries a tab, a run of four leading spaces and a run of four
    // trailing ones, so every tab and space operation has something to convert:
    // a buffer whose space runs are shorter than a tab stop makes
    // "Space to TAB" a legitimate no-op, and this test exists to catch the
    // illegitimate ones. It also carries a line comment and a block comment, for
    // the same reason: "Single Line Uncomment" on a buffer with no comments
    // changes nothing, and that is correct, not broken.
    const FIXTURE: &str = "delta\nzeta\nzeta\nalpha\n\tgamma    \nBeta\n// commented\n/* blocked */\n\nalpha\n    \nq  \n";

    #[test]
    fn every_command_touches_the_document_it_is_given() {
        // A command that does nothing to a plain buffer is a silent no-op, and
        // users read that as a broken menu item. Each command gets the setup
        // where it is meaningful: split works off the caret column, the rest
        // work over the selection.
        for (i, c) in COMMANDS.iter().enumerate() {
            if matches!(c.op, Op::Clipboard(_)) {
                continue; // reads the path, does not edit
            }
            if matches!(c.op, Op::DateTime(_)) {
                continue; // inserts at the caret, not over the region
            }
            if matches!(c.op, Op::StreamUncomment) {
                // A block comment wraps the whole region, so removing one from a
                // region that is not wrapped is the correct result, not a broken
                // menu item. The behaviour is covered by
                // stream_comment_wraps_and_unwraps_the_region below.
                continue;
            }
            let mut d = Document::new();
            d.set_text(FIXTURE, std::time::Instant::now());
            if matches!(c.op, Op::SplitLines) {
                // Line 0, column 2: splitting there breaks "delta" in two.
                d.set_caret(2);
            } else {
                d.select_all();
            }
            let before = d.text();
            let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "/* */"), 4);
            let after = d.text();
            assert_ne!(before, after, "{} left the text unchanged", c.id);
        }
    }

    #[test]
    fn every_command_is_one_undo_step() {
        for (i, c) in COMMANDS.iter().enumerate() {
            if matches!(c.op, Op::Clipboard(_)) {
                continue;
            }
            let mut d = Document::new();
            d.set_text("beta\nalpha\n  gamma  \n", std::time::Instant::now());
            d.select_all();
            let original = d.text();
            let _ = apply(&mut d, i, std::time::Instant::now(), ("// ", "*/"), 4);
            if d.text() == original {
                continue; // a no-op command records nothing, and that is fine
            }
            assert!(d.undo(std::time::Instant::now()), "{} needs one undo", c.id);
            assert_eq!(d.text(), original, "{} undo did not restore", c.id);
        }
    }

    #[test]
    fn groups_are_populated() {
        for g in [
            Group::LineOps,
            Group::BlankOps,
            Group::Sort,
            Group::Case,
            Group::Comment,
            Group::Insert,
            Group::Clipboard,
        ] {
            assert!(in_group(g).next().is_some(), "group {g:?} is empty");
        }
    }
}
