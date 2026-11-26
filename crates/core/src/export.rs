//! Exporting a styled document: Notepad++'s `File ▸ Export to HTML…` and
//! `Export to RTF…`.
//!
//! The input is a flat list of styled segments — the caller has the syntax
//! engine, this module only turns colour and text into two file formats. Both
//! are built as strings, so both are testable without a window, and both carry
//! the colours the user sees, which is the whole point of the feature.

/// One run of text sharing one style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    pub fg: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Seg {
    pub fn plain(text: impl Into<String>, fg: [u8; 3]) -> Self {
        Self {
            text: text.into(),
            fg,
            bold: false,
            italic: false,
            underline: false,
        }
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Escape for an HTML element.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// A standalone HTML document that shows `segs` exactly as the editor does.
///
/// The colours are inline `style` attributes, so the file survives being opened
/// anywhere; a `<pre>` keeps the line breaks and the indentation.
pub fn html(title: &str, segs: &[Seg], bg: [u8; 3], fg: [u8; 3]) -> String {
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("<meta charset=\"utf-8\">\n");
    out.push_str(&format!("<title>{}</title>\n", esc(title)));
    out.push_str(
        "<style>\
         body{background:",
    );
    out.push_str(&hex(bg));
    out.push_str(";margin:1em}\npre{font-family:Consolas,\"Courier New\",monospace;color:");
    out.push_str(&hex(fg));
    out.push_str(";font-size:13px;line-height:1.3}\n</style>\n</head>\n<body>\n<pre>");
    for s in segs {
        let body = esc(&s.text);
        // A plain run in the base colour needs no markup at all, which keeps
        // the file small on a mostly-uncoloured document.
        if s.fg == fg && !s.bold && !s.italic && !s.underline {
            out.push_str(&body);
            continue;
        }
        out.push_str("<span style=\"");
        if s.fg != fg {
            out.push_str(&format!("color:{};", hex(s.fg)));
        }
        if s.bold {
            out.push_str("font-weight:bold;");
        }
        if s.italic {
            out.push_str("font-style:italic;");
        }
        if s.underline {
            out.push_str("text-decoration:underline;");
        }
        out.push_str("\">");
        out.push_str(&body);
        out.push_str("</span>");
    }
    out.push_str("</pre>\n</body>\n</html>\n");
    out
}

/// Escape for RTF text.
fn rtf_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\par\n"),
            '\t' => out.push_str("\\tab "),
            c if (c as u32) < 128 => out.push(c),
            // Above U+FFFF there is no 16-bit value, so the surrogate pair is
            // written as two references.
            c => {
                for unit in c.encode_utf16(&mut [0u16; 2]) {
                    out.push_str(&format!("\\u{unit}?"));
                }
            }
        }
    }
    out
}

/// A standalone RTF document with the same colours as the editor.
///
/// RTF needs a colour table, so the unique foregrounds are collected first and
/// each run refers to its index. Index 0 is left as "automatic", as RTF
/// requires.
pub fn rtf(segs: &[Seg], font: &str, size_half_points: u8) -> String {
    let mut table: Vec<[u8; 3]> = Vec::new();
    for s in segs {
        if !table.contains(&s.fg) {
            table.push(s.fg);
        }
    }
    let mut out = String::new();
    out.push_str("{\\rtf1\\ansi\\deff0");
    out.push_str(&format!("{{\\fonttbl{{\\f0 {font};}}}}"));
    out.push_str("{\\colortbl;");
    for c in &table {
        out.push_str(&format!("\\red{}\\green{}\\blue{};", c[0], c[1], c[2]));
    }
    out.push('}');
    out.push_str(&format!("\\f0\\fs{size_half_points} "));
    for s in segs {
        let idx = table
            .iter()
            .position(|c| *c == s.fg)
            .map(|i| i + 1)
            .unwrap_or(0);
        // RTF toggles, not attributes: each run opens what it needs and closes
        // it, so the next run starts clean.
        let mut open = String::new();
        if s.bold {
            open.push_str("\\b ");
        }
        if s.italic {
            open.push_str("\\i ");
        }
        if s.underline {
            open.push_str("\\ul ");
        }
        // A numeric control word must be terminated, so the space is not
        // optional: `\cf1fn` parses, but every generator writes `\cf1 `.
        out.push_str(&format!("\\cf{idx} "));
        if !open.is_empty() {
            out.push_str(&open);
        }
        out.push_str(&rtf_esc(&s.text));
        if s.bold {
            out.push_str("\\b0 ");
        }
        if s.italic {
            out.push_str("\\i0 ");
        }
        if s.underline {
            out.push_str("\\ulnone ");
        }
    }
    out.push_str("\n}");
    out
}

/// Join the segments back into plain text — what an export must contain once
/// its markup is stripped.
pub fn plain_text(segs: &[Seg]) -> String {
    segs.iter().map(|s| s.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(text: &str, fg: [u8; 3]) -> Seg {
        Seg::plain(text, fg)
    }

    const BG: [u8; 3] = [30, 30, 30];
    const FG: [u8; 3] = [220, 220, 220];

    #[test]
    fn an_html_export_is_a_standalone_document() {
        let segs = vec![
            seg("fn ", FG),
            seg("main", [80, 140, 255]),
            seg("() {}\n", FG),
        ];
        let h = html("main.rs", &segs, BG, FG);
        assert!(h.starts_with("<!DOCTYPE html>"), "{h}");
        assert!(h.contains("<title>main.rs</title>"));
        assert!(h.contains("<meta charset=\"utf-8\">"));
        assert!(h.contains("<pre>") && h.contains("</pre>"));
        assert!(h.contains("color:#508CFF"), "the keyword keeps its colour");
        assert!(h.contains("fn ") && h.contains("main") && h.contains("() {}"));
    }

    #[test]
    fn html_escapes_the_markup_characters() {
        let h = html("a<b>&.html", &[seg("x < y && z > w", FG)], BG, FG);
        assert!(h.contains("<title>a&lt;b&gt;&amp;.html</title>"), "{h}");
        assert!(h.contains("x &lt; y &amp;&amp; z &gt; w"), "{h}");
        assert!(!h.contains("x < y"), "the raw text must not appear");
    }

    #[test]
    fn a_plain_run_needs_no_markup() {
        let h = html("t", &[seg("just text", FG)], BG, FG);
        assert!(!h.contains("<span"), "{h}");
        assert!(h.contains("just text"));
    }

    #[test]
    fn html_marks_the_font_styles() {
        let mut s = seg("em", [255, 0, 0]);
        s.bold = true;
        s.italic = true;
        s.underline = true;
        let h = html("t", &[s], BG, FG);
        assert!(h.contains("font-weight:bold"));
        assert!(h.contains("font-style:italic"));
        assert!(h.contains("text-decoration:underline"));
    }

    #[test]
    fn an_rtf_export_is_a_standalone_document() {
        let segs = vec![
            seg("fn ", FG),
            seg("main", [80, 140, 255]),
            seg("() {}\n", FG),
        ];
        let r = rtf(&segs, "Consolas", 24);
        assert!(r.starts_with("{\\rtf1\\ansi\\deff0"), "{r}");
        assert!(r.contains("{\\fonttbl{\\f0 Consolas;}}"), "{r}");
        assert!(r.contains("\\fs24 "), "the size is in half points");
        assert!(
            r.contains("\\red80\\green140\\blue255;"),
            "the colour table lists the keyword colour"
        );
        assert!(r.contains("\\par\n"), "the line break is an RTF paragraph");
        assert!(r.ends_with('}'));
    }

    #[test]
    fn the_rtf_colour_table_has_each_colour_once() {
        let segs = vec![
            seg("a", [1, 2, 3]),
            seg("b", [1, 2, 3]),
            seg("c", [4, 5, 6]),
        ];
        let r = rtf(&segs, "Courier", 20);
        assert_eq!(r.matches("\\red1\\green2\\blue3;").count(), 1);
        assert_eq!(r.matches("\\red4\\green5\\blue6;").count(), 1);
        // Index 0 is reserved, so the first colour is \cf1.
        assert!(r.contains("\\cf1 "), "{r}");
        assert!(r.contains("\\cf2 "), "{r}");
    }

    #[test]
    fn rtf_escapes_its_control_characters() {
        let r = rtf(&[seg("a{b}c\\d\te", FG)], "Courier", 20);
        assert!(r.contains("a\\{b\\}c\\\\d\\tab e"), "{r}");
    }

    #[test]
    fn rtf_writes_a_surrogate_pair_for_a_character_above_u_ffff() {
        let r = rtf(&[seg("😀", FG)], "Courier", 20);
        assert!(r.contains("\\u55357?\\u56832?"), "{r}");
    }

    #[test]
    fn rtf_font_toggles_open_and_close() {
        let mut s = seg("bold", FG);
        s.bold = true;
        let r = rtf(&[s, seg("plain", FG)], "Courier", 20);
        assert!(r.contains("\\b "), "{r}");
        assert!(r.contains("\\b0 "), "{r}");
        assert!(!r.contains("\\i "), "italic was never asked for");
    }

    #[test]
    fn stripping_the_markup_returns_the_text() {
        let text = "fn main() {\n    // comment\n}\n";
        let segs = vec![
            seg("fn ", FG),
            seg("main", [80, 140, 255]),
            seg("() {\n    ", FG),
            seg("// comment", [101, 115, 126]),
            seg("\n}\n", FG),
        ];
        assert_eq!(plain_text(&segs), text);
        // HTML: drop the tags and un-escape.
        let h = html("t", &segs, BG, FG);
        let body = h
            .split_once("<pre>")
            .expect("the body")
            .1
            .split_once("</pre>")
            .expect("the body end")
            .0;
        let stripped: String = body
            .split('<')
            .map(|p| p.split('>').next_back().unwrap_or(p))
            .collect::<String>()
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        assert_eq!(stripped, text);
        // RTF: the colour references and the paragraph marks are the only
        // markup inside the body.
        let r = rtf(&segs, "Courier", 20);
        let body = r.split_once("\\fs20 ").expect("the body");
        // Drop the document's own closing brace first: the text ends with `}`,
        // so removing every `\n}` would eat real content.
        let body = body.1.strip_suffix("\n}").expect("the document ends");
        let cleaned = body
            .replace("\\par\n", "\n")
            .replace("\\cf1 ", "")
            .replace("\\cf2 ", "")
            .replace("\\cf3 ", "")
            .replace("\\{", "{")
            .replace("\\}", "}");
        assert_eq!(cleaned, text);
    }

    #[test]
    fn an_empty_export_is_still_a_valid_file() {
        let h = html("empty", &[], BG, FG);
        assert!(h.contains("<pre></pre>"), "{h}");
        let r = rtf(&[], "Courier", 20);
        assert!(r.starts_with("{\\rtf1") && r.ends_with('}'), "{r}");
        assert!(r.contains("{\\colortbl;}"), "an empty colour table");
    }
}
