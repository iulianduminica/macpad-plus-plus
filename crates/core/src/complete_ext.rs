// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Notepad++'s two completions that reach outside the document.
//!
//! Word completion reads the buffer. These read the file system and a `tags`
//! file, so they are kept apart from it: the caller decides when to touch the
//! disk, and these functions do not.

/// The range of the path-like token the caret is inside, as character offsets.
///
/// A word range stops at `/` and `:`, which is right for a word and wrong for a
/// path: `src/main.r|s` has to be read as one token, not as `main.r` with the
/// directory forgotten. So this widens the word characters to include the
/// separators a path is made of.
pub fn path_word_range(text: &str, caret: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let is_path_char = |c: char| {
        c.is_alphanumeric()
            || c == '_'
            || c == '-'
            || c == '.'
            || c == '/'
            || c == '\\'
            || c == ':'
            || c == '~'
            || c == '@'
    };
    let mut s = caret;
    while s > 0 && is_path_char(chars[s - 1]) {
        s -= 1;
    }
    let mut e = caret;
    while e < chars.len() && is_path_char(chars[e]) {
        e += 1;
    }
    (s, e)
}

///
/// `#include <str/` completes inside `str/`; `use std::io::re` completes inside
/// the last `::`-separated segment. Both are "the longest prefix that ends at a
/// separator", which is what a user means by "complete this path".
pub fn split_prefix(word: &str) -> (String, String) {
    let mut best = 0usize;
    for (i, _) in word.char_indices() {
        let tail = &word[i..];
        if tail.starts_with('/')
            || tail.starts_with('\\')
            || tail.starts_with("::")
            || tail.starts_with(':')
        {
            best = i + tail.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
            if tail.starts_with("::") {
                best = i + 2;
            }
        }
    }
    (word[..best].to_string(), word[best..].to_string())
}

/// Complete a file-system path prefix against a directory.
///
/// Returns the completions with the separator already appended for directories,
/// so the next Tab walks one level deeper rather than stalling.
pub fn complete_path(dir: &std::path::Path, prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return out,
    };
    let lower = prefix.to_lowercase();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if prefix.is_empty() || name.to_lowercase().starts_with(&lower) {
            if entry.path().is_dir() {
                out.push(format!("{name}/"));
            } else {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// One entry of a ctags `tags` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// The name being defined: a function, a class, a variable.
    pub name: String,
    /// The kind ctags recorded, single letter where possible (`f` for function).
    pub kind: String,
    /// The file the definition lives in.
    pub file: String,
}

/// Parse a ctags `tags` file.
///
/// The format is tab-separated: name, file, search pattern, then `; "` fields.
/// Lines starting with `!` are the file's own metadata. A short file is a
/// definition with fewer fields, and is not an error.
pub fn parse_tags(text: &str) -> Vec<Tag> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('!') {
            continue;
        }
        let mut fields = line.split('\t');
        let name = match fields.next() {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => continue,
        };
        let file = fields.next().unwrap_or("").to_string();
        let mut kind = String::new();
        for f in fields {
            if let Some(v) = f.strip_prefix("kind:") {
                kind = v.trim().to_string();
                break;
            }
            // Exuberant ctags' short form puts the kind letter as its own field
            // right after the search pattern, which ends in `;"`. So: a bare
            // field, no `:` in it, and the field before it closed the pattern.
            if f.contains(':') || f.len() > 2 {
                continue;
            }
            if let Some(v) = f.strip_prefix(";\"") {
                // The terminator rode along with the letter: `;"f`.
                let v = v.trim();
                if !v.is_empty() {
                    kind = v.to_string();
                    break;
                }
                continue;
            }
            kind = f.trim().to_string();
            break;
        }
        out.push(Tag { name, kind, file });
    }
    out
}

/// The function names from a tags list, in file order, de-duplicated.
///
/// Upstream's function completion offers the names in the tags file. A tags file
/// for a large project has tens of thousands of entries and repeats names across
/// files, so this narrows to functions and removes the repeats.
pub fn function_names(tags: &[Tag]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let is_function = t.kind.is_empty()
            || t.kind.starts_with('f')
            || t.kind == "function"
            || t.kind == "func";
        if !is_function {
            continue;
        }
        if !out.iter().any(|n| n == &t.name) {
            out.push(t.name.clone());
        }
    }
    out
}

/// The names that start with `prefix`, case-insensitively, capped.
pub fn starting_with(names: &[String], prefix: &str, limit: usize) -> Vec<String> {
    if prefix.is_empty() {
        return names.iter().take(limit).cloned().collect();
    }
    let lower = prefix.to_lowercase();
    names
        .iter()
        .filter(|n| n.to_lowercase().starts_with(&lower))
        .take(limit)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prefix_splits_at_the_last_separator() {
        assert_eq!(
            split_prefix("src/main.rs"),
            ("src/".to_string(), "main.rs".to_string())
        );
        assert_eq!(
            split_prefix("C:\\Users\\a.txt"),
            ("C:\\Users\\".to_string(), "a.txt".to_string())
        );
        assert_eq!(
            split_prefix("std::io::read"),
            ("std::io::".to_string(), "read".to_string())
        );
        // No separator: the whole word is the prefix to complete.
        assert_eq!(split_prefix("main"), (String::new(), "main".to_string()));
    }

    #[test]
    fn tags_are_parsed_with_their_kind_and_file() {
        let text = "!_TAG_FILE_FORMAT\t2\t/extended format/\n\
                    main\tapp.c\t/^main(void) {$/;\"	f\n\
                    Widget\twidget.py\t/^class Widget:$/;\"\tkind:c\n";
        let tags = parse_tags(text);
        assert_eq!(tags.len(), 2, "the metadata line must not be a tag");
        assert_eq!(tags[0].name, "main");
        assert_eq!(tags[0].kind, "f");
        assert_eq!(tags[0].file, "app.c");
        assert_eq!(tags[1].name, "Widget");
        assert_eq!(tags[1].kind, "c");
    }

    #[test]
    fn function_completion_offers_functions_only_and_no_duplicates() {
        let tags = parse_tags(
            "open\tio.c\t;/;\"	f\n\
             open\tother.c\t;/;\"	f\n\
             File\ta.c\t;/;\"	c\n\
             read\tb.c\t;/;\"	f\n",
        );
        assert_eq!(function_names(&tags), vec!["open", "read"]);
    }

    #[test]
    fn a_tags_file_with_no_kind_field_still_yields_its_names() {
        // Exuberant ctags writes kind for everything; a hand-made tags file often
        // does not. Treating an unknown kind as a function is the useful reading.
        let tags = parse_tags("alpha\ta.c\t/^alpha$/;\"\nbeta\tb.c\t/^beta$/;\"\n");
        assert_eq!(function_names(&tags), vec!["alpha", "beta"]);
    }

    #[test]
    fn a_malformed_tags_line_is_skipped_not_fatal() {
        let tags = parse_tags("\n\n\tfile.c\t;/\nreal\tf.c\t;/\n");
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "real");
    }

    #[test]
    fn names_are_matched_case_insensitively_and_capped() {
        let names = vec![
            "ReadFile".to_string(),
            "readme".to_string(),
            "WriteFile".to_string(),
        ];
        let got = starting_with(&names, "RE", 10);
        assert_eq!(got, vec!["ReadFile", "readme"]);
        assert_eq!(starting_with(&names, "", 2).len(), 2);
        assert!(starting_with(&names, "zz", 10).is_empty());
    }

    #[test]
    fn path_completion_matches_a_real_directory_and_marks_subdirectories() {
        let dir = std::env::temp_dir().join(format!("macpad-complete-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("subdir"));
        std::fs::write(dir.join("alpha.txt"), "x").unwrap();
        std::fs::write(dir.join("alphabet.txt"), "y").unwrap();
        let mut got = complete_path(&dir, "alpha");
        got.retain(|n| n.starts_with("alpha"));
        assert!(got.contains(&"alpha.txt".to_string()));
        assert!(got.contains(&"alphabet.txt".to_string()));
        // A directory gets its separator, so the next Tab goes deeper.
        let sub = complete_path(&dir, "sub");
        assert_eq!(sub, vec!["subdir/"]);
        // A directory that is not there returns nothing rather than panicking.
        assert!(complete_path(&dir.join("nope"), "x").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
