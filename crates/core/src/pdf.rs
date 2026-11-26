// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Export to PDF. Notepad++ has no built-in PDF export; people install a
//! "print to PDF" driver for it. Here the file is written directly, because a
//! PDF of monospaced, coloured text is a small, well-specified document and
//! writing it costs less than explaining the driver dance.
//!
//! The trick that keeps this short is the **base-14 fonts**: `Courier` is one
//! of fourteen fonts every PDF reader must have, so the file references it by
//! name and embeds nothing. That is also why the output is a few tens of
//! kilobytes for a long file, and why the text stays selectable — the glyphs
//! are real text, not a picture of text.
//!
//! What is written is PDF 1.4 with an uncompressed content stream. Compression
//! would shave the size and add a dependency; the structure is the part worth
//! getting right, and the tests read it back.

/// A run of text with a colour, as the editor produces it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    /// `None` means the default foreground.
    pub fg: Option<(u8, u8, u8)>,
    pub bold: bool,
    pub italic: bool,
}

/// A page of A4 in points. PDF measures in 1/72 inch.
pub const A4_W: f32 = 595.0;
pub const A4_H: f32 = 842.0;
pub const LETTER_W: f32 = 612.0;
pub const LETTER_H: f32 = 792.0;

/// Courier's advance width at size 1, in units of the font size. Every Courier
/// glyph is exactly 0.6 em wide, which is what makes a monospaced layout
/// arithmetic rather than measurement.
pub const COURIER_ADVANCE: f32 = 0.6;

/// How many lines fit on a page.
pub fn lines_per_page(page_h: f32, margin: f32, line_height: f32) -> usize {
    let usable = (page_h - 2.0 * margin).max(line_height);
    (usable / line_height).floor() as usize
}

/// Encode text as the bytes a WinAnsiEncoding PDF string expects.
///
/// This is where a naive implementation goes wrong: Rust strings are UTF-8, so
/// writing `é` straight into a stream emits two bytes (0xC3 0xA9) and the
/// reader shows `Ã©`. WinAnsi wants the single byte 0xE9.
pub fn winansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match c {
            // A backslash has to be doubled: in a PDF literal `\d` is the start
            // of an octal escape, so an unescaped one eats the next characters.
            '\\' => out.extend_from_slice(b"\\\\"),
            '(' => out.extend_from_slice(b"\\("),
            ')' => out.extend_from_slice(b"\\)"),
            // Latin-1 and WinAnsiEncoding agree on 0x00-0xFF for the characters
            // that matter here, so the code point is the byte.
            c if (c as u32) <= 0xFF => out.push(c as u8),
            // Anything else has no byte in this encoding. A `?` keeps the column
            // count right, which matters in a monospaced document more than the
            // glyph does.
            _ => out.push(b'?'),
        }
    }
    out
}

/// Escape a string for a PDF literal, as text. Kept for the tests and for
/// ASCII-only callers; the writer uses [`winansi`].
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '(' => out.push_str(r"\("),
            ')' => out.push_str(r"\)"),
            c if (c as u32) <= 0xFF => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// The content stream for one page: the text operators, one line per source
/// line, each line a sequence of coloured runs.
///
/// Bytes, not text: the operators are ASCII, but the text inside `(...)` is
/// WinAnsi, and mixing the two in a Rust string is how a PDF ends up showing
/// `Ã©` where the document says `é`.
fn page_stream(
    lines: &[Vec<Seg>],
    font_size: f32,
    line_height: f32,
    margin: f32,
    page_h: f32,
) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // The background is painted as one rectangle, so a dark theme exports as a
    // dark page instead of a white one with dark ink on it.
    out.extend_from_slice(b"0.106 0.118 0.145 rg\n0 0 10000 10000 re f\n0 0 0 rg\n");
    for (i, line) in lines.iter().enumerate() {
        let y = page_h - margin - (i as f32 + 1.0) * line_height;
        let mut x = margin;
        out.extend_from_slice(b"BT\n");
        for seg in line {
            if seg.text.is_empty() {
                continue;
            }
            match seg.fg {
                Some((r, g, b)) => out.extend_from_slice(
                    format!(
                        "{:.3} {:.3} {:.3} rg\n",
                        r as f32 / 255.0,
                        g as f32 / 255.0,
                        b as f32 / 255.0
                    )
                    .as_bytes(),
                ),
                None => out.extend_from_slice(b"0.800 0.824 0.851 rg\n"),
            }
            // Bold and italic are separate base-14 fonts. Courier has no bold
            // variant in the base fourteen, so the style is carried by
            // Courier-Bold / Courier-Oblique, chosen per run.
            let font = if seg.bold {
                "/F2"
            } else if seg.italic {
                "/F3"
            } else {
                "/F1"
            };
            out.extend_from_slice(
                format!("{font} {font_size:.1} Tf 1 0 0 1 {x:.2} {y:.2} Tm (").as_bytes(),
            );
            out.extend_from_slice(&winansi(&seg.text));
            out.extend_from_slice(b") Tj\n");
            x += seg.text.chars().count() as f32 * font_size * COURIER_ADVANCE;
        }
        out.extend_from_slice(b"ET\n");
    }
    out
}

/// Build a PDF of `segs`, one entry per line, paginated to fit.
///
/// Returns the bytes of a complete, valid PDF 1.4 file.
pub fn document(
    title: &str,
    lines: &[Vec<Seg>],
    font_size: f32,
    page_w: f32,
    page_h: f32,
    margin: f32,
) -> Vec<u8> {
    let line_height = font_size * 1.25;
    let per_page = lines_per_page(page_h, margin, line_height).max(1);

    // Objects are collected as bytes, and the byte offset of each is what the
    // cross-reference table records. Getting one of those numbers wrong is the
    // classic way to write a PDF that no reader will open, so the offsets are
    // computed from the bytes that were actually emitted, never counted.
    let mut objects: Vec<Vec<u8>> = Vec::new();

    let n_pages = lines.len().div_ceil(per_page).max(1);

    // Object numbers are fixed by construction: 1 the catalog, 2 the page tree,
    // 3-5 the three Courier faces, then for each page the page object and its
    // content stream, and last the Info dictionary.
    objects.push(b"<</Type /Catalog /Pages 2 0 R>>".to_vec());
    let kids: Vec<String> = (0..n_pages).map(|i| format!("{} 0 R", 6 + i * 2)).collect();
    objects.push(
        format!(
            "<</Type /Pages /Kids [{}] /Count {}>>",
            kids.join(" "),
            n_pages
        )
        .into_bytes(),
    );
    for name in ["/Courier", "/Courier-Bold", "/Courier-Oblique"] {
        objects.push(
            format!("<</Type /Font /Subtype /Type1 /BaseFont {name} /Encoding /WinAnsiEncoding>>")
                .into_bytes(),
        );
    }

    // Then, per page: the page object and its content stream.
    for p in 0..n_pages {
        let start = p * per_page;
        let end = (start + per_page).min(lines.len());
        let slice = &lines[start..end];
        let content = page_stream(slice, font_size, line_height, margin, page_h);
        let content_num = 7 + p * 2;
        objects.push(
            format!(
                "<</Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.0} {page_h:.0}] \
                 /Resources <</Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >>>> \
                 /Contents {content_num} 0 R>>"
            )
            .into_bytes(),
        );
        objects.push({
            let mut obj = format!("<</Length {}>>\nstream\n", content.len()).into_bytes();
            obj.extend_from_slice(&content);
            obj.extend_from_slice(b"endstream");
            obj
        });
    }

    // The Info dictionary is referenced by the trailer, so it has to exist as
    // the object number the trailer names. A dangling reference is tolerated by
    // readers and is still a lie, so it is emitted for real.
    let mut info = b"<</Producer (MacPad++) /Title (".to_vec();
    info.extend_from_slice(&winansi(title));
    info.extend_from_slice(b")>>");
    objects.push(info);
    let info_num = objects.len();

    // The file: header, objects, xref, trailer.
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    // A comment with a non-ASCII byte tells readers the file is binary, which
    // is what the spec recommends for files that will be sent over mail.
    out.extend_from_slice(b"%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<</Size {} /Root 1 0 R /Info {info_num} 0 R>>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        )
        .into_bytes()
        .as_slice(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Vec<Seg> {
        vec![Seg {
            text: text.into(),
            fg: None,
            bold: false,
            italic: false,
        }]
    }

    fn sample() -> Vec<Vec<Seg>> {
        vec![line("hello"), line("world")]
    }

    /// Find a byte pattern in a byte slice.
    fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
        if needle.len() > hay.len() {
            return None;
        }
        (0..=hay.len() - needle.len()).find(|i| &hay[*i..*i + needle.len()] == needle)
    }

    #[test]
    fn latin_1_is_one_byte_not_two() {
        // The bug this pins: writing a Rust string into the stream puts UTF-8
        // bytes in a WinAnsi document, and the reader shows Ã© for é.
        assert_eq!(winansi("café"), vec![b'c', b'a', b'f', 0xE9]);
        assert_eq!(winansi("😀"), vec![b'?']);
        assert_eq!(
            winansi(r#"a(b)c\d"#),
            vec![
                b'a', b'\\', b'(', b'b', b'\\', b')', b'c', b'\\', b'\\', b'd'
            ]
        );
    }

    #[test]
    fn the_stream_carries_the_accent_as_one_byte() {
        let lines = vec![vec![Seg {
            text: "café".into(),
            fg: None,
            bold: false,
            italic: false,
        }]];
        let p = document("t.pdf", &lines, 10.0, A4_W, A4_H, 40.0);
        assert!(
            find_bytes(&p, b"(caf\xE9) Tj").is_some(),
            "the text is written as caf + 0xE9"
        );
        assert!(
            find_bytes(&p, b"(caf\xC3\xA9)").is_none(),
            "and not as UTF-8"
        );
    }

    #[test]
    fn the_file_starts_with_the_header_and_ends_with_the_marker() {
        let p = document("t.pdf", &sample(), 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&p);
        assert!(s.starts_with("%PDF-1.4"), "header");
        assert!(s.trim_end().ends_with("%%EOF"), "EOF marker");
    }

    #[test]
    fn every_xref_offset_points_at_its_object() {
        // The single most common way to write an unreadable PDF. Each entry in
        // the table must be the byte offset of "N 0 obj", for every N.
        //
        // Byte offsets, so this reads the bytes and not a lossy string: the
        // header carries a deliberate non-UTF-8 byte, and a lossy conversion
        // would expand it and shift every offset it is checking.
        let p = document("t.pdf", &sample(), 10.0, A4_W, A4_H, 40.0);
        let at = find_bytes(&p, b"xref\n").expect("an xref section");
        let body = &p[at + "xref\n".len()..];
        let mut lines = body.split(|b: &u8| *b == b'\n');
        let header: usize = String::from_utf8_lossy(lines.next().unwrap())
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .expect("a count");
        let objects = header - 1; // the free head is not an object
        let free = lines.next().unwrap();
        assert!(
            String::from_utf8_lossy(free).starts_with("0000000000 65535 f"),
            "the free head"
        );
        for (i, entry) in lines.take(objects).enumerate() {
            let off: usize = String::from_utf8_lossy(entry)
                .get(..10)
                .unwrap_or_default()
                .parse()
                .unwrap_or(usize::MAX);
            let want = format!("{} 0 obj", i + 1);
            assert!(
                p[off..].starts_with(want.as_bytes()),
                "object {} offset {} does not point at {:?}",
                i + 1,
                off,
                want
            );
        }
    }

    #[test]
    fn the_startxref_offset_lands_on_the_xref_keyword() {
        let p = document("t.pdf", &sample(), 10.0, A4_W, A4_H, 40.0);
        let at = find_bytes(&p, b"startxref\n").expect("startxref");
        let num: usize = String::from_utf8_lossy(&p[at + "startxref\n".len()..])
            .lines()
            .next()
            .unwrap()
            .trim()
            .parse()
            .expect("a number");
        assert!(p[num..].starts_with(b"xref"), "startxref points at xref");
    }

    #[test]
    fn the_catalog_and_the_page_tree_agree_with_the_pages() {
        let p = document("t.pdf", &sample(), 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&p);
        assert!(s.contains("<</Type /Catalog /Pages 2 0 R>>"));
        assert!(s.contains("/Type /Pages /Kids [6 0 R] /Count 1"));
        assert_eq!(s.matches("/Type /Page ").count(), 1, "one page object");
    }

    #[test]
    fn a_long_document_paginates() {
        let many: Vec<Vec<Seg>> = (0..100).map(|i| line(&format!("line {i}"))).collect();
        let p = document("t.pdf", &many, 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&p);
        let per = lines_per_page(A4_H, 40.0, 12.5);
        let want = 100usize.div_ceil(per);
        assert_eq!(s.matches("/Type /Page ").count(), want, "pages");
        assert!(s.contains(&format!("/Count {want}")));
        assert!(s.contains("line 0"), "the first line is there");
        assert!(s.contains("line 99"), "and the last one");
    }

    #[test]
    fn the_stream_length_matches_the_bytes_it_contains() {
        // A wrong /Length is the second classic way to break a reader.
        let p = document("t.pdf", &sample(), 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&p);
        for chunk in s.split("<</Length ") {
            if chunk.starts_with(|c: char| c.is_ascii_digit()) {
                let n: usize = chunk
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap();
                let body = chunk.split_once("stream\n").expect("a stream").1;
                let body = body.split_once("endstream").expect("endstream").0;
                assert_eq!(n, body.len(), "the declared length is the real length");
            }
        }
    }

    #[test]
    fn parentheses_and_backslashes_are_escaped() {
        assert_eq!(escape("a (b) c\\d"), r"a \(b\) c\\d");
        assert_eq!(escape(""), "");
    }

    #[test]
    fn latin_1_survives_and_astronomy_becomes_a_question_mark() {
        assert_eq!(escape("café"), "café");
        assert_eq!(escape("😀"), "?", "no WinAnsi byte for it");
        assert_eq!(escape("é→x"), "é?x");
    }

    #[test]
    fn colours_are_written_as_rgb_operators() {
        let lines = vec![vec![Seg {
            text: "red".into(),
            fg: Some((255, 0, 0)),
            bold: false,
            italic: false,
        }]];
        let bytes = document("t.pdf", &lines, 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("1.000 0.000 0.000 rg"), "the colour");
        assert!(s.contains("(red) Tj"), "and the text");
    }

    #[test]
    fn bold_and_italic_use_the_other_courier_faces() {
        let lines = vec![
            vec![Seg {
                text: "b".into(),
                fg: None,
                bold: true,
                italic: false,
            }],
            vec![Seg {
                text: "i".into(),
                fg: None,
                bold: false,
                italic: true,
            }],
        ];
        let bytes = document("t.pdf", &lines, 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("/Courier-Bold"));
        assert!(s.contains("/Courier-Oblique"));
        assert!(s.contains("/F2 10.0 Tf"), "the bold run");
        assert!(s.contains("/F3 10.0 Tf"), "the italic run");
    }

    #[test]
    fn an_empty_document_still_makes_a_readable_page() {
        let p = document("t.pdf", &[], 10.0, A4_W, A4_H, 40.0);
        let s = String::from_utf8_lossy(&p);
        assert_eq!(s.matches("/Type /Page ").count(), 1, "one blank page");
        assert!(s.trim_end().ends_with("%%EOF"));
    }

    #[test]
    fn lines_per_page_is_what_the_layout_uses() {
        // A4 is 842 pt; 40 pt margins leave 762; at 12.5 pt a line that is 60.
        assert_eq!(lines_per_page(A4_H, 40.0, 12.5), 60);
        assert_eq!(
            lines_per_page(A4_H, 40.0, 100.0),
            7,
            "762 pt of page, 100 pt lines"
        );
        assert_eq!(
            lines_per_page(10.0, 40.0, 12.5),
            1,
            "a page smaller than the margins"
        );
    }

    #[test]
    fn the_page_size_reaches_the_mediabox() {
        let bytes = document("t.pdf", &sample(), 10.0, LETTER_W, LETTER_H, 40.0);
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("/MediaBox [0 0 612 792]"), "US Letter");
    }
}
