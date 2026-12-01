// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find in files: walk a tree, decode each file, report matches as they are
//! found so the results panel fills in live.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Instant;

use fancy_regex::Regex as FancyRegex;
use ignore::WalkBuilder;

use crate::pattern::Matcher;

/// What to search and what to skip.
#[derive(Clone, Debug)]
pub struct ScanOptions {
    pub roots: Vec<PathBuf>,
    /// Notepad++ style mask: `*.rs;*.hpp`. Empty means every file.
    pub include_mask: String,
    pub exclude_mask: String,
    pub recursive: bool,
    pub skip_hidden: bool,
    pub skip_binary: bool,
    pub max_results: usize,
    pub follow_symlinks: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            include_mask: String::new(),
            exclude_mask: String::new(),
            recursive: true,
            skip_hidden: true,
            skip_binary: true,
            max_results: 100_000,
            follow_symlinks: false,
        }
    }
}

/// One hit in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatch {
    pub path: PathBuf,
    /// Zero-based line index.
    pub line: usize,
    /// Zero-based column index.
    pub col: usize,
    /// The whole line, terminator-free.
    pub text: String,
}

/// Progress messages streamed out of a scan.
#[derive(Clone, Debug)]
pub enum ScanEvent {
    Match(FileMatch),
    /// A batch of files was scanned.
    Progress {
        files: usize,
        matches: usize,
    },
    Done {
        files: usize,
        matches: usize,
        elapsed_ms: u128,
    },
    Error {
        path: PathBuf,
        message: String,
    },
}

const PROGRESS_EVERY: usize = 200;

/// Turn `*.rs;*.hpp` into a case-insensitive regex over the file name.
fn mask_to_regex(mask: &str) -> Option<FancyRegex> {
    let mask = mask.trim();
    if mask.is_empty() || mask == "*.*" || mask == "*" {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for raw in mask.split([';', ',']) {
        let pat = raw.trim();
        if pat.is_empty() {
            continue;
        }
        let mut out = String::new();
        for ch in pat.chars() {
            match ch {
                '*' => out.push_str(".*"),
                '?' => out.push('.'),
                '.' => out.push_str("\\."),
                other if !other.is_alphanumeric() && !"_-+".contains(other) => {
                    out.push('\\');
                    out.push(other);
                }
                other => out.push(other),
            }
        }
        parts.push(out);
    }
    if parts.is_empty() {
        return None;
    }
    let pattern = format!("(?i)^(?:{})$", parts.join("|"));
    FancyRegex::new(&pattern).ok()
}

/// Exclusions: plain names such as `target` or `node_modules` that skip any
/// path component. Globs in the same field (`*.log`) are handled by the
/// name-mask pass in `run_scan`, so they are not stored here.
#[derive(Clone, Debug, Default)]
pub struct Excludes {
    names: Vec<String>,
}

impl Excludes {
    pub fn parse(mask: &str) -> Self {
        let mut names = Vec::new();
        for raw in mask.split([';', ',']) {
            let token = raw.trim();
            if token.is_empty() || token.contains(['*', '?']) {
                continue;
            }
            names.push(token.trim_end_matches(['/', '\\']).to_string());
        }
        Self { names }
    }

    pub fn excludes(&self, path: &Path) -> bool {
        if self.names.is_empty() {
            return false;
        }
        path.components().any(|c| {
            c.as_os_str()
                .to_str()
                .map(|s| self.names.iter().any(|n| n.eq_ignore_ascii_case(s)))
                .unwrap_or(false)
        })
    }
}

/// True when `path`'s name satisfies the mask. No mask means "every file".
fn mask_allows(re: &Option<FancyRegex>, path: &Path) -> bool {
    let Some(re) = re else { return true };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    re.is_match(&name).unwrap_or(false)
}

/// True when `path`'s name satisfies the mask. No mask matches nothing, so it
/// is safe to use directly for an exclusion list.
fn mask_excludes(re: &Option<FancyRegex>, path: &Path) -> bool {
    let Some(re) = re else { return false };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    re.is_match(&name).unwrap_or(false)
}

fn looks_binary(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    head.contains(&0)
}

/// Scan in a background thread and stream events into `tx`.
pub fn scan_files(
    opts: ScanOptions,
    matcher: Matcher,
    tx: Sender<ScanEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || run_scan(&opts, &matcher, &tx))
}

fn run_scan(opts: &ScanOptions, matcher: &Matcher, tx: &Sender<ScanEvent>) {
    let include = mask_to_regex(&opts.include_mask);
    let exclude = mask_to_regex(&opts.exclude_mask);
    let excludes = Excludes::parse(&opts.exclude_mask);
    let started = Instant::now();
    let mut files = 0usize;
    let mut hits = 0usize;

    for root in &opts.roots {
        let mut builder = WalkBuilder::new(root);
        builder
            .hidden(opts.skip_hidden)
            .git_ignore(true)
            .ignore(true)
            .follow_links(opts.follow_symlinks)
            .max_depth(if opts.recursive { None } else { Some(1) });

        for entry in builder.build() {
            if hits >= opts.max_results {
                break;
            }
            let Ok(entry) = entry else { continue };
            let path = entry.path();
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            if !mask_allows(&include, path)
                || mask_excludes(&exclude, path)
                || excludes.excludes(path)
            {
                continue;
            }
            let Ok(bytes) = std::fs::read(path) else {
                let _ = tx.send(ScanEvent::Error {
                    path: path.to_path_buf(),
                    message: "cannot read".into(),
                });
                continue;
            };
            files += 1;
            if files % PROGRESS_EVERY == 0 {
                let _ = tx.send(ScanEvent::Progress {
                    files,
                    matches: hits,
                });
            }
            if opts.skip_binary && looks_binary(&bytes) {
                continue;
            }
            let decoded = macpad_core::decode_text(&bytes);
            for (line_no, line) in decoded.text.split('\n').enumerate() {
                if let Some(m) = matcher.find_from(line, 0) {
                    hits += 1;
                    let _ = tx.send(ScanEvent::Match(FileMatch {
                        path: path.to_path_buf(),
                        line: line_no,
                        col: m.start,
                        text: line.to_string(),
                    }));
                }
            }
        }
    }

    let _ = tx.send(ScanEvent::Done {
        files,
        matches: hits,
        elapsed_ms: started.elapsed().as_millis(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{MatchMode, SearchOptions};
    use std::sync::mpsc;

    fn tree(name: &str) -> PathBuf {
        // A distinct directory per test: they run in parallel.
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut dir = std::env::temp_dir();
        dir.push(format!("macpad-scan-{}-{name}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "needle one\nnothing\nNEEDLE two\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle three\n").unwrap();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("c.rs"), "sub needle\n").unwrap();
        dir
    }

    fn collect(opts: ScanOptions, pattern: &str) -> Vec<FileMatch> {
        let m = Matcher::build(
            pattern,
            &SearchOptions {
                mode: MatchMode::Normal,
                case_sensitive: true,
                ..Default::default()
            },
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let handle = scan_files(opts, m, tx);
        let mut out = Vec::new();
        for ev in rx {
            match ev {
                ScanEvent::Match(m) => out.push(m),
                ScanEvent::Done { .. } => break,
                _ => {}
            }
        }
        handle.join().unwrap();
        out
    }

    #[test]
    fn mask_translation() {
        let re = mask_to_regex("*.rs;*.hpp").unwrap();
        assert!(re.is_match("main.rs").unwrap());
        assert!(re.is_match("a.hpp").unwrap());
        assert!(!re.is_match("a.txt").unwrap());
        assert!(mask_to_regex("").is_none());
    }

    #[test]
    fn finds_matches_recursively() {
        let dir = tree("recursive");
        let opts = ScanOptions {
            roots: vec![dir.clone()],
            ..Default::default()
        };
        let hits = collect(opts, "needle");
        assert_eq!(hits.len(), 3, "a.rs, b.txt and sub/c.rs each have one");
        // The scan pushes hits into a channel as the walker reaches them, so the
        // order they arrive in is not part of the contract and is not stable
        // across platforms. These assertions used to read `hits[0]`: on Windows
        // that was a.rs, where "needle" is at column 0, and the test passed. On
        // Linux it was sub/c.rs, where the text is "sub needle" and the match is
        // at column 4, and the same assertion failed. Pin every expectation to a
        // file, which is the thing the scan promises.
        let at = |name: &str| {
            hits.iter()
                .find(|h| h.path.ends_with(name))
                .unwrap_or_else(|| panic!("no hit for {name}: {hits:?}"))
        };
        assert_eq!(at("a.rs").line, 0, "the match is on the first line");
        assert_eq!(at("a.rs").col, 0, "and at the start of it");
        assert_eq!(at("c.rs").col, 4, r#""sub needle" starts after five chars"#);
        assert!(
            !hits.iter().any(|h| h.text.contains("NEEDLE")),
            "case-sensitive by default"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn include_mask_limits_the_search() {
        let dir = tree("mask");
        let opts = ScanOptions {
            roots: vec![dir.clone()],
            include_mask: "*.txt".into(),
            ..Default::default()
        };
        let hits = collect(opts, "needle");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("b.txt"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exclude_names_skip_directories_and_glob_files() {
        let ex = Excludes::parse("target;node_modules;*.log");
        assert!(ex.excludes(Path::new("/a/target/x.rs")));
        assert!(ex.excludes(Path::new("/a/node_modules/y.js")));
        // `Path::join` uses this platform's separator. The fixture used to be
        // written as `target\debug\macpad.exe`, which on Linux is a single file
        // name whose backslashes are ordinary characters: there is no `target`
        // directory in it, so the exclusion correctly does not apply and the
        // assertion failed. The thing under test is a path nested under a
        // directory named target, in whatever syntax the platform writes one.
        let nested = Path::new("target").join("debug").join("macpad.exe");
        assert!(ex.excludes(&nested));
        assert!(!ex.excludes(Path::new("/a/src/x.rs")));
        // The glob part is handled by the name mask.
        let globs = mask_to_regex("*.log");
        assert!(mask_excludes(&globs, Path::new("/a/debug.log")));
        assert!(!mask_excludes(&globs, Path::new("/a/debug.rs")));
    }

    #[test]
    fn exclude_mask_skips_a_directory() {
        let dir = tree("excludedir");
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::fs::write(dir.join("node_modules").join("z.rs"), "needle in vendor\n").unwrap();
        let opts = ScanOptions {
            roots: vec![dir.clone()],
            exclude_mask: "node_modules".into(),
            ..Default::default()
        };
        let hits = collect(opts, "needle");
        assert!(
            !hits.iter().any(|h| h.path.ends_with("z.rs")),
            "vendor dir skipped"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn non_recursive_skips_subdirectories() {
        let dir = tree("nonrecursive");
        let opts = ScanOptions {
            roots: vec![dir.clone()],
            recursive: false,
            ..Default::default()
        };
        let hits = collect(opts, "needle");
        assert!(!hits.iter().any(|h| h.path.ends_with("c.rs")));
        std::fs::remove_dir_all(&dir).ok();
    }
}
