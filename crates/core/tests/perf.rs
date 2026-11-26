// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Large-document timings.
//!
//! Run with `cargo test -p macpad-core --release -- --nocapture --ignored perf`
//! to see the numbers. The bounds are deliberately generous: they catch a
//! regression that turns typing into a stall, they are not a precise
//! millisecond claim for every machine.

use std::hint::black_box;
use std::time::Instant;

use macpad_core::document::Document;
use macpad_core::edit::Edit;
use macpad_core::rope::Rope;
use macpad_search::{Matcher, SearchOptions};

/// A Rust-shaped document of at least `lines` lines.
fn synthetic(lines: usize) -> String {
    let unit = "pub fn run(a: u32) -> Result<(), String> {\n    let mut m = HashMap::new(); // map\n    for i in 0..a {\n        m.insert(i, i * i);\n    }\n    Ok(())\n}\n";
    let mut s = String::with_capacity(lines * 60);
    while s.lines().count() < lines {
        s.push_str(unit);
    }
    s
}

fn doc_of(text: &str) -> Document {
    let mut d = Document::new();
    d.set_text(text, Instant::now());
    d
}

fn report(name: &str, started: Instant, bytes: usize) {
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let rate = bytes as f64 / (ms.max(0.5) / 1000.0) / (1024.0 * 1024.0);
    println!("  {name:<30} {ms:9.1} ms   ({rate:7.1} MB/s)");
}

#[test]
#[ignore]
fn perf_open_and_scan() {
    let text = synthetic(200_000);
    let bytes = text.len();
    println!(
        "document: {} lines, {:.1} MB",
        text.lines().count(),
        bytes as f64 / (1024.0 * 1024.0)
    );

    let t = Instant::now();
    let rope = Rope::from_text(&text);
    report("rope from text", t, bytes);
    assert_eq!(rope.line_count(), text.lines().count() + 1);

    let t = Instant::now();
    let d = doc_of(&text);
    report("document set_text", t, bytes);

    // Scrolling: the visible window is ~40 lines, so a scroll across the whole
    // file touches every line once.
    let t = Instant::now();
    let mut total = 0usize;
    for n in 0..d.rope.line_count() {
        total += d.rope.line_str(n).map(|l| l.len()).unwrap_or(0);
    }
    report("every line_str once", t, total);

    // Random access, the pattern a jump-to-line makes.
    let t = Instant::now();
    let mut acc = 0usize;
    for n in (0..d.rope.line_count()).step_by(997) {
        acc += d
            .rope
            .line_start(n)
            .map(|_| d.rope.line_len(n))
            .unwrap_or(0);
    }
    report("line_start random access", t, acc);

    // The full text, which the app builds to save and to highlight.
    let t = Instant::now();
    let full = d.rope.text();
    report("rope.text (full copy)", t, full.len());

    // Typing in the middle, then undoing it all.
    let mid = d.rope.len() / 2;
    let before = d.rope.len();
    let mut d = d;
    let t = Instant::now();
    for i in 0..2000 {
        let off = mid + (i % 40);
        d.apply_edit(Edit::insertion(off, "x"), off + 1, Instant::now());
    }
    report("2000 inserts + undo records", t, 2000);
    assert_eq!(d.rope.len(), before + 2000);

    // Undo only as far as the inserts: `set_text` is itself an undo step, so
    // undoing a fixed large count walks past them into the initial load.
    let t = Instant::now();
    let mut steps = 0usize;
    while d.rope.len() != before && steps < 5000 {
        if !d.undo(Instant::now()) {
            break;
        }
        steps += 1;
    }
    report(&format!("undo to the start ({steps} steps)"), t, 2000);
    assert_eq!(d.rope.len(), before, "undo restores the document");

    // The caret conversions the status bar does every frame.
    let t = Instant::now();
    let lc = d.rope.offset_to_line_col(d.rope.len() - 1);
    report("offset_to_line_col at EOF", t, 1);
    assert!(lc.line > 1000, "the last line is deep in the file: {lc:?}");
}

#[test]
#[ignore]
fn perf_typing_latency_on_a_large_document() {
    // What a keystroke costs once the document is large: the edit, the line
    // index, and the conversions the caret and status bar do every frame.
    let text = synthetic(200_000);
    let mut d = doc_of(&text);
    let end = d.rope.len() - 1;

    let t = Instant::now();
    for i in 0..500 {
        let _ = black_box(d.rope.offset_to_line_col(end - i));
        let _ = black_box(d.rope.line_col_to_offset(1000, 10));
        d.apply_edit(Edit::insertion(end, "abc"), end + 3, Instant::now());
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "  500 keystrokes (edit + line/col) {ms:.1} ms  =>  {:.3} ms per keystroke",
        ms / 500.0
    );
    assert!(
        ms / 500.0 < 5.0,
        "a keystroke on a 200k-line file must stay under 5 ms, was {:.1} ms",
        ms / 500.0
    );
}

#[test]
#[ignore]
fn perf_search_on_a_large_document() {
    let text = synthetic(200_000);
    let d = doc_of(&text);

    let t = Instant::now();
    let m = Matcher::build("insert", &SearchOptions::default()).expect("literal");
    let n = macpad_search::count(&d, &m);
    report("count literal over document", t, text.len());
    assert!(n > 1000, "the word appears on many lines: {n}");

    let t = Instant::now();
    let opts = SearchOptions {
        mode: macpad_search::MatchMode::Regex,
        ..Default::default()
    };
    let m = Matcher::build(r"^\s*for\b.*\{$", &opts).expect("compiles");
    let n = macpad_search::count(&d, &m);
    report("count regex over document", t, text.len());
    assert!(n > 1000, "the pattern matches many lines: {n}");

    let t = Instant::now();
    let all = m.find_all(&text);
    report("find_all over the whole text", t, text.len());
    assert_eq!(all.len(), n as usize);
}

#[test]
#[ignore]
fn perf_find_next_on_a_large_document() {
    use macpad_search::{Matcher, SearchOptions, find_next, find_prev};

    let text = synthetic(200_000);
    let d = doc_of(&text);
    let m = Matcher::build("insert", &SearchOptions::default()).expect("literal");
    assert!(m.line_safe(), "a plain literal takes the rope path");

    // The interactive case: the user presses Find Next repeatedly from partway
    // through the file.
    let mid = d.len() / 2;
    let t = Instant::now();
    let mut at = mid;
    for _ in 0..200 {
        match find_next(&d, &m, at, true) {
            Some(hit) => at = hit.end,
            None => break,
        }
    }
    report("200 Find Next presses", t, 200);

    // Worst case: a term that does not exist, so every press walks to the end.
    let miss = Matcher::build("zznotpresent", &SearchOptions::default()).expect("literal");
    let t = Instant::now();
    for _ in 0..20 {
        assert!(find_next(&d, &miss, mid, false).is_none());
    }
    report("20 misses (full scan each)", t, 20);

    let t = Instant::now();
    for _ in 0..200 {
        let _ = find_prev(&d, &m, at, true);
    }
    report("200 Find Previous presses", t, 200);

    let ms = t.elapsed().as_secs_f64() * 1000.0;
    assert!(
        ms / 200.0 < 20.0,
        "a Find Previous on a 200k-line file must stay under 20 ms, was {:.1} ms",
        ms / 200.0
    );
}

#[test]
#[ignore]
fn perf_save_and_open_round_trip() {
    let text = synthetic(200_000);
    let mut d = doc_of(&text);
    let path = std::env::temp_dir().join(format!("macpad-perf-save-{}.txt", std::process::id()));

    let t = Instant::now();
    d.save(Some(&path)).expect("save");
    report("save (encode + write)", t, text.len());

    let t = Instant::now();
    let mut d2 = Document::new();
    d2.load(&path).expect("load");
    report("load (read + decode)", t, text.len());
    assert_eq!(d2.rope.len(), d.rope.len());

    std::fs::remove_file(&path).ok();
}

#[test]
#[ignore]
fn perf_one_huge_line() {
    // The classic editor killer: a minified file is one line of megabytes.
    let huge = "let x = 1; ".repeat(400_000);
    let bytes = huge.len();
    println!(
        "document: 1 line, {:.1} MB",
        bytes as f64 / (1024.0 * 1024.0)
    );

    let t = Instant::now();
    let d = doc_of(&huge);
    report("set_text of one huge line", t, bytes);
    assert_eq!(d.rope.line_count(), 1);

    let t = Instant::now();
    let lc = d.rope.offset_to_line_col(bytes / 2);
    report("offset_to_line_col mid-line", t, 1);
    assert_eq!(lc.line, 0);

    let ms = t.elapsed().as_secs_f64() * 1000.0;
    assert!(
        ms < 50.0,
        "caret math on a 5 MB line must stay under 50 ms, was {ms:.1} ms"
    );
}
