// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Highlighting cache.
//!
//! syntect's parser state is opaque: it cannot be resumed from an arbitrary
//! line, so a pass runs from the top of the document. The cache therefore
//! re-highlights the whole file when the text changes, and is guarded by size
//! limits so typing in a huge file stays responsive — the same trade
//! Notepad++ makes when it turns highlighting off above a threshold.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use macpad_core::Document;

use crate::engine::{StyleRun, SyntaxEngine};

#[derive(Debug, Default)]
pub struct SyntaxCache {
    lines: Vec<Vec<StyleRun>>,
    rev: u64,
    syntax_idx: usize,
    complete: bool,
    disabled: bool,
    /// A change is waiting out the debounce window.
    pending_rev: u64,
    pending_at: Option<Instant>,
    /// Worker thread computing a pass.
    rx: Option<Receiver<Vec<Vec<StyleRun>>>>,
}

impl SyntaxCache {
    /// Above these limits highlighting is skipped for responsiveness.
    pub const MAX_LINES: usize = 20_000;
    pub const MAX_CHARS: usize = 4 << 20;
    /// Wait this long after the last keystroke before re-highlighting.
    pub const DEBOUNCE: Duration = Duration::from_millis(150);
    /// Documents up to this size are highlighted inline, with no flicker.
    pub const SYNC_MAX_LINES: usize = 1_200;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Style runs for one line, when available.
    pub fn get(&self, line: usize) -> Option<&[StyleRun]> {
        self.lines.get(line).map(Vec::as_slice)
    }

    /// True when highlighting is off for this document (too big, no grammar).
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn revision(&self) -> u64 {
        self.rev
    }

    /// True while a change is deferred or a worker is computing.
    pub fn is_pending(&self) -> bool {
        self.rx.is_some() || self.pending_at.is_some()
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.complete = false;
        self.disabled = false;
        self.rev = u64::MAX;
        self.pending_rev = u64::MAX;
        self.pending_at = None;
        self.rx = None;
    }

    /// Re-highlight when the text or the grammar changed. Returns true when
    /// the cache content changed, so the caller repaints.
    ///
    /// Small documents are highlighted inline. Large ones are highlighted on a
    /// worker thread, keeping the previous styles on screen until the new pass
    /// arrives, so typing and scrolling never stall.
    pub fn for_document(
        &mut self,
        doc: &Document,
        engine: &SyntaxEngine,
        syntax_idx: usize,
        now: Instant,
        debounce: Duration,
        large_file_bytes: Option<usize>,
    ) -> bool {
        // 1. Collect a finished worker pass.
        if let Some(rx) = self.rx.take() {
            match rx.try_recv() {
                Ok(runs) => {
                    self.lines = runs;
                    self.rev = doc.rope.revision();
                    self.syntax_idx = syntax_idx;
                    self.complete = true;
                    self.disabled = false;
                    self.pending_at = None;
                    return true;
                }
                Err(TryRecvError::Empty) => {
                    self.rx = Some(rx);
                    return false;
                }
                Err(TryRecvError::Disconnected) => {
                    self.disabled = true;
                    self.complete = true;
                    return true;
                }
            }
        }

        let rev = doc.rope.revision();
        let grammar_changed = self.syntax_idx != syntax_idx;
        if self.complete && self.rev == rev && !grammar_changed {
            self.pending_at = None;
            return false;
        }
        self.syntax_idx = syntax_idx;

        // 2. A text change starts the debounce clock; keep the old styles.
        if rev != self.rev {
            if debounce.is_zero() {
                self.pending_at = None;
            } else if self.pending_rev != rev {
                self.pending_rev = rev;
                self.pending_at = Some(now);
                self.complete = self.rev != u64::MAX;
                return false;
            } else {
                let at = self.pending_at.unwrap_or(now);
                if now.duration_since(at) < debounce && !grammar_changed {
                    return false;
                }
                self.pending_at = None;
            }
        }

        // 3. Run the pass: inline for small documents, on a worker for big ones.
        let count = doc.line_count();
        // Notepad++'s "Large File Restriction": above a size the user sets, a file
        // opens without syntax highlighting. The built-in limits below are the
        // floor that protects the editor; this one is the preference, and it can
        // be lower, so a 5 MB file can be left unstyled on a machine that needs it.
        let user_limit = large_file_bytes.filter(|b| *b > 0).unwrap_or(usize::MAX);
        if count > Self::MAX_LINES || doc.len() > Self::MAX_CHARS || doc.len() > user_limit {
            self.rev = rev;
            self.lines.clear();
            self.disabled = true;
            self.complete = true;
            return true;
        }
        if engine.session(syntax_idx).is_none()
            && !engine.is_lexilla(syntax_idx)
            && !engine.is_simple(syntax_idx)
        {
            self.rev = rev;
            self.lines.clear();
            self.disabled = true;
            self.complete = true;
            return true;
        }
        self.disabled = false;

        // The simple tier is stateful across lines like Lexilla - an open block
        // comment must stay a comment - so it takes the whole-document pass too.
        if let Some(lang) = engine.simple_lang(syntax_idx) {
            self.rev = rev;
            self.lines = engine.simple_pass(lang, &doc.text());
            self.complete = true;
            return true;
        }

        // A Lexilla lexer is stateful across lines and has no incremental session:
        // `Lex()` reads the whole buffer and writes styles back into it, so the
        // only correct call is the whole-document pass. The synchronous per-line
        // path below would style each line on its own, which makes a block comment
        // that opens on line 10 stop being a comment on line 11.
        if !engine.is_lexilla(syntax_idx) && count <= Self::SYNC_MAX_LINES {
            self.rev = rev;
            self.lines.clear();
            self.lines.reserve(count);
            let Some(mut session) = engine.session(syntax_idx) else {
                self.disabled = true;
                self.complete = true;
                return true;
            };
            for i in 0..count {
                let text = doc
                    .rope
                    .line_str(i)
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                self.lines.push(session.highlight(&text));
            }
            self.complete = true;
            return true;
        }

        match engine.spawn_pass(syntax_idx, doc.text()) {
            Some(rx) => {
                self.rx = Some(rx);
                self.complete = false;
                false
            }
            None => {
                self.rev = rev;
                self.lines.clear();
                self.disabled = true;
                self.complete = true;
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macpad_core::Rope;
    use std::path::PathBuf;
    use std::time::Instant;

    fn doc(text: &str) -> Document {
        let mut d = Document::new();
        d.rope = Rope::from_text(text);
        d
    }

    fn run(cache: &mut SyntaxCache, d: &Document, e: &SyntaxEngine, idx: usize) -> bool {
        cache.for_document(d, e, idx, Instant::now(), Duration::ZERO, None)
    }

    fn rust_idx(engine: &SyntaxEngine) -> usize {
        engine.find_for_path(&PathBuf::from("x.rs")).unwrap()
    }

    #[test]
    fn highlights_a_known_snippet() {
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let d = doc("fn main() {\n    let x = 1; // comment\n}\n");
        let mut cache = SyntaxCache::new();
        assert!(run(&mut cache, &d, &engine, idx));
        assert_eq!(cache.len(), d.line_count());
        assert!(!cache.is_disabled());
        let runs = cache.get(0).unwrap();
        assert_eq!(runs[0].start, 0);
        assert_eq!(runs[0].end, 2, "`fn` is the first run");
        assert_ne!(runs[0].fg, engine.plain_color());
    }

    #[test]
    fn second_call_is_a_no_op() {
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let d = doc("fn a() {}\n");
        let mut cache = SyntaxCache::new();
        assert!(run(&mut cache, &d, &engine, idx));
        assert!(!run(&mut cache, &d, &engine, idx), "unchanged text");
        let at = d.rope.len();
        let mut d2 = doc("fn a() {}\n");
        d2.rope.insert(at, "let b = 2;\n");
        assert!(
            run(&mut cache, &d2, &engine, idx),
            "an edit forces a re-pass"
        );
    }

    #[test]
    fn switching_grammar_rehighlights() {
        let engine = SyntaxEngine::load();
        let d = doc("fn a() {}\n");
        let mut cache = SyntaxCache::new();
        assert!(run(&mut cache, &d, &engine, rust_idx(&engine)));
        let rust_first = cache.get(0).unwrap()[0];
        let py = engine.find_for_path(&PathBuf::from("x.py")).unwrap();
        assert!(run(&mut cache, &d, &engine, py));
        let py_first = cache.get(0).unwrap()[0];
        assert_eq!(py_first.start, rust_first.start);
        assert_ne!(
            py_first.fg, rust_first.fg,
            "the same text must be coloured differently under another grammar"
        );
    }

    #[test]
    fn huge_documents_skip_highlighting() {
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let big = "x\n".repeat(SyntaxCache::MAX_LINES + 10);
        let d = doc(&big);
        let mut cache = SyntaxCache::new();
        assert!(run(&mut cache, &d, &engine, idx));
        assert!(cache.is_disabled());
        assert!(cache.get(0).is_none());
    }

    #[test]
    fn no_grammar_disables_highlighting() {
        let engine = SyntaxEngine::load();
        let d = doc("plain text\n");
        let mut cache = SyntaxCache::new();
        // Past every tier. `syntax_count()` is syntect's alone, and the index
        // space now continues through the user-defined languages and the Lexilla
        // languages - so an offset from syntect's count lands on a real grammar
        // and the test would be checking that a valid language is valid.
        let bogus = engine.lex_base() + crate::lexilla::LANGUAGES.len() + 7;
        assert!(run(&mut cache, &d, &engine, bogus));
        assert!(cache.is_disabled());
    }

    #[test]
    fn runs_tile_every_line() {
        let engine = SyntaxEngine::load();
        let idx = engine.find_for_path(&PathBuf::from("x.json")).unwrap();
        let src = "{\n  \"a\": [1, 2, 3],\n  \"b\": \"text with é and ✨\"\n}\n";
        let d = doc(src);
        let mut cache = SyntaxCache::new();
        run(&mut cache, &d, &engine, idx);
        for i in 0..d.line_count() {
            let width = d.rope.line_len(i);
            let runs = cache.get(i).unwrap();
            if width == 0 {
                continue;
            }
            assert_eq!(runs.first().unwrap().start, 0, "line {i}");
            assert_eq!(runs.last().unwrap().end, width, "line {i}");
            for pair in runs.windows(2) {
                assert_eq!(pair[0].end, pair[1].start, "line {i} gap");
            }
        }
    }

    #[test]
    fn typing_keeps_the_old_colours_until_the_debounce_expires() {
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let mut d = doc("fn a() {}\n");
        let mut cache = SyntaxCache::new();
        assert!(run(&mut cache, &d, &engine, idx));
        let before = cache.get(0).unwrap().len();

        // An edit starts the debounce window: the pass is deferred and the
        // previous styles stay on screen, so typing stays smooth.
        d.rope.insert(0, "// x\n");
        let at = Instant::now();
        assert!(
            !cache.for_document(&d, &engine, idx, at, Duration::from_millis(500), None),
            "deferred"
        );
        assert!(cache.is_pending());
        assert_eq!(
            cache.get(0).unwrap().len(),
            before,
            "old styles still shown"
        );

        // A second keystroke restarts the window.
        d.rope.insert(0, "#");
        assert!(!cache.for_document(
            &d,
            &engine,
            idx,
            at + Duration::from_millis(100),
            Duration::from_millis(500),
            None
        ));

        // Past the window, the pass runs.
        assert!(cache.for_document(
            &d,
            &engine,
            idx,
            at + Duration::from_millis(600),
            Duration::from_millis(500),
            None
        ));
        assert!(!cache.is_pending());
        assert_eq!(cache.len(), d.line_count());
    }

    #[test]
    fn big_documents_highlight_on_a_worker_thread() {
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let src = "fn a() { let x = 1; // c\n}\n".repeat(SyntaxCache::SYNC_MAX_LINES + 50);
        let d = doc(&src);
        let mut cache = SyntaxCache::new();
        assert!(
            !cache.for_document(&d, &engine, idx, Instant::now(), Duration::ZERO, None),
            "the first call only starts the worker"
        );
        assert!(cache.is_pending());
        let mut done = false;
        for _ in 0..1000 {
            if cache.for_document(&d, &engine, idx, Instant::now(), Duration::ZERO, None) {
                done = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(done, "the worker pass should arrive");
        assert_eq!(cache.len(), d.line_count());
        assert!(!cache.is_disabled());
        assert!(!cache.is_pending());
        let runs = cache.get(0).unwrap();
        assert_eq!(runs[0].end, 2, "`fn` is coloured on the first line");
    }

    /// Times the synchronous pass directly: this is the work the worker thread
    /// does, and the reason large documents are highlighted off the UI thread.
    #[test]
    fn a_full_pass_is_fast_enough_to_type_with() {
        let engine = SyntaxEngine::load();
        let idx = engine.find_for_path(&PathBuf::from("x.rs")).unwrap();
        let src = "#![allow(dead_code)]\nuse std::collections::HashMap;\n\n/// doc\npub fn run(a: u32) -> Result<(), String> {\n    let mut m = HashMap::new(); // map\n    for i in 0..a {\n        m.insert(i, i * i);\n    }\n    Ok(())\n}\n";
        let mut text = String::new();
        for _ in 0..1000 {
            text.push_str(src);
        }
        let d = doc(&text);
        let lines = d.line_count();
        let mut session = engine.session(idx).unwrap();
        let t = Instant::now();
        let mut n = 0usize;
        d.rope.for_each_line(|_, line| {
            let _ = session.highlight(line);
            n += 1;
        });
        let ms = t.elapsed().as_millis();
        println!("highlighted {n} lines / {} chars in {ms} ms", d.len());
        assert_eq!(n, lines);
        assert!(ms < 1500, "a full pass over {lines} lines took {ms} ms");
    }

    #[test]
    fn the_large_file_threshold_switches_highlighting_off() {
        // Notepad++'s "Large File Restriction" is a size the user sets, and it
        // can be lower than the built-in floor - that is the whole point of it
        // being a preference. A threshold above the file must leave it styled,
        // and a threshold below it must not.
        let engine = SyntaxEngine::load();
        let idx = rust_idx(&engine);
        let src = "fn a() {}\n".repeat(40);
        let d = doc(&src);
        let big = d.len();

        let mut above = SyntaxCache::new();
        assert!(
            above.for_document(
                &d,
                &engine,
                idx,
                Instant::now(),
                Duration::ZERO,
                Some(big * 4)
            ),
            "a threshold above the file should finish"
        );
        assert!(
            !above.is_disabled(),
            "a generous threshold disabled a file that fits"
        );

        let mut below = SyntaxCache::new();
        assert!(
            below.for_document(&d, &engine, idx, Instant::now(), Duration::ZERO, Some(16)),
            "a threshold below the file should finish"
        );
        assert!(
            below.is_disabled(),
            "the threshold was ignored: the file was styled anyway"
        );
    }

    #[test]
    fn a_lexilla_language_highlights_in_the_cache() {
        // The cache used to ask for a per-line session, get None for a Lexilla
        // index, and mark itself disabled - so every Lexilla language opened as
        // plain text while the engine tests that styled it directly all passed.
        if !macpad_scintilla::NATIVE {
            return;
        }
        let engine = SyntaxEngine::load();
        let idx = engine
            .find_lexilla_for_path(std::path::Path::new("x.toml"))
            .expect("toml detected");
        let src = "# a comment\nkey = \"value\"\nn = 12\n";
        let d = doc(src);
        let mut cache = SyntaxCache::new();
        // A Lexilla pass is the whole-document one, which runs on the worker, so
        // the first call only starts it.
        let mut done = cache.for_document(&d, &engine, idx, Instant::now(), Duration::ZERO, None);
        for _ in 0..1000 {
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
            done = cache.for_document(&d, &engine, idx, Instant::now(), Duration::ZERO, None);
        }
        assert!(done, "the Lexilla worker pass should arrive");
        assert!(
            !cache.is_disabled(),
            "the cache disabled a Lexilla language"
        );
        assert_eq!(cache.len(), d.line_count());
        let plain = engine.plain_color();
        let coloured: usize = (0..cache.len())
            .flat_map(|i| cache.get(i).unwrap_or(&[]).iter())
            .filter(|r| r.fg != plain)
            .map(|r| r.end - r.start)
            .sum();
        assert!(coloured > 0, "every run is the plain colour");
        assert_eq!(
            cache.get(0).expect("line 0")[0].fg,
            crate::lexilla::color_for("COMMENT", plain),
            "the TOML comment is not coloured as a comment"
        );
    }
}
