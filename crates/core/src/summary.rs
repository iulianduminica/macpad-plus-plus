// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s View > Summary.
//!
//! The summary is a list of facts about one document: where it is, how big it
//! is, how many lines, words and characters it holds, what encoding and
//! end-of-line style it uses, and whether it is read-only. Building it as a pure
//! function over the document means the numbers are testable, and the dialog is
//! only a table.
//!
//! Two counts are worth naming because people argue about them. "Characters"
//! counts every character including spaces and line breaks; "characters without
//! spaces" excludes whitespace. A word is a run of non-whitespace, which is the
//! definition a word count uses, so a line of `a,b,c` counts as one word.

/// What to count, and the facts that travel with it. Nine loose arguments would
/// be a calling hazard - they are mostly strings and bools, so a swapped pair
/// compiles - so the metadata is one value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SummaryMeta {
    /// The file it came from, if any.
    pub path: Option<std::path::PathBuf>,
    /// The size on disk, if the file exists.
    pub size_bytes: Option<u64>,
    /// Lines, as the editor numbers them.
    pub lines: usize,
    /// The encoding name.
    pub encoding: String,
    /// The end-of-line style.
    pub eol: String,
    /// The syntax language.
    pub language: String,
    /// Whether the document is read-only.
    pub read_only: bool,
    /// Whether the buffer has unsaved changes.
    pub modified: bool,
}

/// The facts about a document that the summary shows. Plain data, so the dialog
/// can translate the labels and the counts can be tested without a UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SummaryFacts {
    /// The file name, or empty for an unsaved buffer.
    pub name: String,
    /// The full path, or empty.
    pub path: String,
    /// The size on disk in bytes, when the file exists.
    pub size_bytes: Option<u64>,
    /// The size of the buffer in characters.
    pub chars: usize,
    /// Lines, counting the phantom line after a trailing newline, as the editor
    /// does when it numbers them.
    pub lines: usize,
    /// Runs of non-whitespace.
    pub words: usize,
    /// Characters excluding whitespace.
    pub chars_no_space: usize,
    /// Non-empty lines.
    pub non_empty_lines: usize,
    /// The encoding name.
    pub encoding: String,
    /// The end-of-line style: "Windows (CR LF)", "Unix (LF)", "Mac (CR)".
    pub eol: String,
    /// The syntax language.
    pub language: String,
    /// Whether the document is read-only.
    pub read_only: bool,
    /// Whether the buffer has unsaved changes.
    pub modified: bool,
}

/// Count what a document holds.
pub fn summarize(text: &str, meta: &SummaryMeta) -> SummaryFacts {
    let words = text.split_whitespace().count();
    let chars_no_space = text.chars().filter(|c| !c.is_whitespace()).count();
    let non_empty_lines = text.split('\n').filter(|l| !l.trim().is_empty()).count();
    SummaryFacts {
        name: meta
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: meta
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        size_bytes: meta.size_bytes,
        chars: text.chars().count(),
        lines: meta.lines,
        words,
        chars_no_space,
        non_empty_lines,
        encoding: meta.encoding.clone(),
        eol: meta.eol.clone(),
        language: meta.language.clone(),
        read_only: meta.read_only,
        modified: meta.modified,
    }
}

/// Format a byte count the way a status bar does: 1.5 KB, 20 MB.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    // One decimal place, and no ".0" on a whole number: 2 KB reads better than
    // 2.0 KB, and 1.5 KB is the case that needs the fraction.
    let s = format!("{value:.1}");
    let s = s.trim_end_matches(".0");
    format!("{s} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> SummaryMeta {
        SummaryMeta {
            lines: 2,
            encoding: "UTF-8".into(),
            eol: "Unix (LF)".into(),
            language: "Plain Text".into(),
            ..Default::default()
        }
    }

    #[test]
    fn words_are_runs_of_non_whitespace() {
        let f = summarize("a,b,c\n  d e", &meta());
        // "a,b,c" is one word by this definition, then "d" and "e".
        assert_eq!(f.words, 3);
    }

    #[test]
    fn characters_count_with_and_without_whitespace() {
        let f = summarize("ab cd\n", &meta());
        assert_eq!(f.chars, 6);
        assert_eq!(f.chars_no_space, 4);
    }

    #[test]
    fn empty_lines_are_not_counted_as_non_empty() {
        let f = summarize("one\n\n\n  \ntwo\n", &meta());
        assert_eq!(f.non_empty_lines, 2);
    }

    #[test]
    fn an_unsaved_buffer_has_no_name_or_path() {
        let m = SummaryMeta {
            lines: 1,
            modified: true,
            ..Default::default()
        };
        let f = summarize("x", &m);
        assert_eq!(f.name, "");
        assert_eq!(f.path, "");
        assert_eq!(f.size_bytes, None);
        assert!(f.modified);
    }

    #[test]
    fn a_saved_buffer_reports_its_name_and_size() {
        let m = SummaryMeta {
            // A platform-native path, so the assertion tests "the last component
            // of the path" instead of "the last backslash wins". See
            // `document::tests::display_names`, which failed on Linux for the
            // same reason.
            path: Some(std::env::temp_dir().join("example.txt")),
            size_bytes: Some(2048),
            lines: 1,
            read_only: true,
            eol: "Windows (CR LF)".into(),
            ..Default::default()
        };
        let f = summarize("x", &m);
        assert_eq!(f.name, "example.txt");
        assert_eq!(f.size_bytes, Some(2048));
        assert!(f.read_only);
        assert_eq!(f.eol, "Windows (CR LF)");
    }

    #[test]
    fn a_byte_count_is_formatted_with_one_decimal_at_most() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1 KB");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(20 * 1024 * 1024), "20 MB");
        assert_eq!(human_size(1_073_741_824), "1 GB");
    }

    #[test]
    fn the_line_count_is_the_editors_not_the_newline_count() {
        // A document ending in a newline has a phantom last line, and the editor
        // numbers it, so the summary must agree with what is on screen.
        let m = SummaryMeta {
            lines: 3,
            ..Default::default()
        };
        let f = summarize("one\ntwo\n", &m);
        assert_eq!(f.lines, 3);
    }
}
