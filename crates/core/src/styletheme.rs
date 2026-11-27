// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s Settings > Import style theme(s).
//!
//! A style theme is an XML file in the same shape as `stylers.xml`:
//!
//! ```text
//! <NotepadPlus>
//!   <GlobalStyles leftMarginWidth="0">
//!     <Style name="Global Default" fgColor="C0C0C0" bgColor="1E1E1E" fontName="Consolas" style="1"/>
//!   </GlobalStyles>
//!   <LexerStyles>
//!     <LexerType name="C++" desc="C++" ext="">
//!       <WordsStyle name="KEYWORDS" styleID="5" fgColor="569CD6" bgColor="1E1E1E" fontName="" fontStyle="1"/>
//!     </LexerType>
//!   </LexerStyles>
//! </NotepadPlus>
//! ```
//!
//! The colours are six hex digits, RRGGBB, with no `#`. Upstream omits an
//! attribute when it is the default, so every field here is optional and an
//! absent colour means "leave what we have".
//!
//! The parser is a small scanner over tags and attributes rather than a general
//! XML library: the format is flat, the files are small, and the cases that
//! matter - a missing attribute, a bad hex triplet, a self-closing tag, an
//! unknown element - are all things a test can name. A general parser would make
//! those cases harder to see, not easier.

/// One style from a theme file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeStyle {
    /// The style name, as the theme spells it.
    pub name: String,
    /// The lexer this style belongs to, or `None` for a global style.
    pub lexer: Option<String>,
    /// The foreground colour as `(r, g, b)`.
    pub fg: Option<(u8, u8, u8)>,
    /// The background colour as `(r, g, b)`.
    pub bg: Option<(u8, u8, u8)>,
    /// The font name, when the theme sets one.
    pub font: Option<String>,
    /// Bold, from the `style`/`fontStyle` bit field (bit 0).
    pub bold: bool,
    /// Italic, from the same field (bit 1).
    pub italic: bool,
    /// The underline bit (bit 2), kept so a theme round-trips faithfully.
    pub underline: bool,
}

/// Parse `RRGGBB`, with or without a leading `#`.
fn hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&t[0..2], 16).ok()?;
    let g = u8::from_str_radix(&t[2..4], 16).ok()?;
    let b = u8::from_str_radix(&t[4..6], 16).ok()?;
    Some((r, g, b))
}

/// One tag: its name, its attributes, and whether it closed itself.
struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, &'a str)>,
}

impl<'a> Tag<'a> {
    fn attr(&self, key: &str) -> Option<&'a str> {
        self.attrs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
}

/// Scan the tags out of an XML document, in order.
///
/// Comments, processing instructions, CDATA and the declaration are skipped.
/// Attribute values are taken between quotes, so a `>` inside a value does not
/// end the tag - which is the one thing a naive scanner reliably gets wrong.
fn tags(xml: &str) -> Vec<Tag<'_>> {
    let bytes = xml.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        // A comment: skip to the closing "-->".
        if xml[i..].starts_with("<!--") {
            if let Some(end) = xml[i..].find("-->") {
                i += end + 3;
            } else {
                return out;
            }
            continue;
        }
        // A processing instruction or a doctype: skip to ">".
        if xml[i..].starts_with("<?")
            || xml[i..].starts_with("<!DOCTYPE")
            || xml[i..].starts_with("<!doctype")
        {
            if let Some(end) = xml[i..].find('>') {
                i += end + 1;
            } else {
                return out;
            }
            continue;
        }
        // Find the tag's end, honouring quotes.
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            let c = bytes[j];
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => {}
                None if c == b'"' || c == b'\'' => quote = Some(c),
                None if c == b'>' => break,
                None => {}
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let body = &xml[i + 1..j];
        i = j + 1;
        // A closing tag has no name to record.
        if body.starts_with('/') {
            continue;
        }
        let body = body.trim_end_matches('/');
        // The name runs to the first whitespace.
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = &body[..name_end];
        if name.is_empty() {
            continue;
        }
        // The attributes: key="value" pairs, in order.
        let mut attrs = Vec::new();
        let rest = &body[name_end..];
        let mut k = 0;
        let rb = rest.as_bytes();
        while k < rb.len() {
            while k < rb.len() && (rb[k] as char).is_whitespace() {
                k += 1;
            }
            let key_start = k;
            while k < rb.len() && rb[k] != b'=' && !(rb[k] as char).is_whitespace() {
                k += 1;
            }
            let key = &rest[key_start..k];
            while k < rb.len() && (rb[k] as char).is_whitespace() {
                k += 1;
            }
            if k < rb.len() && rb[k] == b'=' {
                k += 1;
                while k < rb.len() && (rb[k] as char).is_whitespace() {
                    k += 1;
                }
                if k < rb.len() && (rb[k] == b'"' || rb[k] == b'\'') {
                    let q = rest[k..].chars().next().unwrap();
                    let v_start = k + q.len_utf8();
                    match rest[v_start..].find(q) {
                        Some(off) => {
                            let value = &rest[v_start..v_start + off];
                            if !key.is_empty() {
                                attrs.push((key, value));
                            }
                            k = v_start + off + q.len_utf8();
                        }
                        None => break,
                    }
                }
            } else if !key.is_empty() {
                // A bare attribute with no value: record it empty.
                attrs.push((key, ""));
            }
            if key.is_empty() {
                k += 1;
            }
        }
        out.push(Tag { name, attrs });
    }
    out
}

/// Read every style from a theme document, in document order.
///
/// Global styles (under `GlobalStyles`) come back with `lexer: None`; the ones
/// under a `LexerType` carry that lexer's name.
pub fn parse_theme(xml: &str) -> Vec<ThemeStyle> {
    let mut out = Vec::new();
    let mut lexer: Option<String> = None;
    for tag in tags(xml) {
        match tag.name {
            "GlobalStyles" => lexer = None,
            "LexerType" => {
                // Upstream keys a lexer by `name`; `desc` is the display name.
                lexer = tag
                    .attr("name")
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
            }
            "Style" | "WordsStyle" => {
                let Some(name) = tag.attr("name") else {
                    continue;
                };
                // Upstream writes the colour as `fgColor` in newer files and
                // `foreColor` in older ones; accept both.
                let fg = tag
                    .attr("fgColor")
                    .or_else(|| tag.attr("foreColor"))
                    .and_then(hex_color);
                let bg = tag
                    .attr("bgColor")
                    .or_else(|| tag.attr("backColor"))
                    .and_then(hex_color);
                let font = tag
                    .attr("fontName")
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                // The bit field is `style` in GlobalStyles and `fontStyle` in
                // WordsStyle. Bit 0 bold, bit 1 italic, bit 2 underline.
                let bits = tag
                    .attr("style")
                    .or_else(|| tag.attr("fontStyle"))
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                out.push(ThemeStyle {
                    name: name.to_string(),
                    lexer: lexer.clone(),
                    fg,
                    bg,
                    font,
                    bold: bits & 1 != 0,
                    italic: bits & 2 != 0,
                    underline: bits & 4 != 0,
                });
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- a theme -->
<NotepadPlus>
  <GlobalStyles leftMarginWidth="0">
    <Style name="Global Default" fgColor="C0C0C0" bgColor="1E1E1E" fontName="Consolas" style="1"/>
    <Style name="Comment" fgColor="608060" style="2"/>
  </GlobalStyles>
  <LexerStyles>
    <LexerType name="C++" desc="C++" ext="">
      <WordsStyle name="KEYWORDS" styleID="5" fgColor="569CD6" bgColor="1E1E1E" fontStyle="3"/>
      <WordsStyle name="STRING" styleID="6" fgColor="CE9178"/>
    </LexerType>
    <LexerType name="Rust" desc="Rust" ext="rs">
      <WordsStyle name="KEYWORDS" styleID="1" fgColor="FF0000"/>
    </LexerType>
  </LexerStyles>
</NotepadPlus>"#;

    #[test]
    fn a_theme_yields_every_style_in_document_order() {
        let s = parse_theme(SAMPLE);
        let names: Vec<&str> = s.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Global Default",
                "Comment",
                "KEYWORDS",
                "STRING",
                "KEYWORDS"
            ]
        );
    }

    #[test]
    fn global_styles_have_no_lexer_and_lexer_styles_carry_their_own() {
        let s = parse_theme(SAMPLE);
        assert_eq!(s[0].lexer, None);
        assert_eq!(s[2].lexer.as_deref(), Some("C++"));
        assert_eq!(s[4].lexer.as_deref(), Some("Rust"));
    }

    #[test]
    fn colours_are_parsed_as_rrggbb() {
        let s = parse_theme(SAMPLE);
        assert_eq!(s[0].fg, Some((0xC0, 0xC0, 0xC0)));
        assert_eq!(s[0].bg, Some((0x1E, 0x1E, 0x1E)));
        assert_eq!(s[3].fg, Some((0xCE, 0x91, 0x78)));
    }

    #[test]
    fn an_absent_colour_is_none_not_black() {
        // Upstream omits an attribute when it is the default, so "no attribute"
        // has to mean "leave the current colour alone", not "black".
        let s = parse_theme(SAMPLE);
        assert_eq!(s[3].bg, None);
        assert_eq!(s[1].bg, None);
    }

    #[test]
    fn the_bit_field_gives_bold_italic_and_underline() {
        let s = parse_theme(SAMPLE);
        assert!(s[0].bold && !s[0].italic);
        assert!(!s[1].bold && s[1].italic);
        assert!(s[2].bold && s[2].italic);
    }

    #[test]
    fn the_old_attribute_names_are_accepted() {
        let xml = r#"<NotepadPlus><GlobalStyles>
            <Style name="G" foreColor="010203" backColor="040506"/>
        </GlobalStyles></NotepadPlus>"#;
        let s = parse_theme(xml);
        assert_eq!(s[0].fg, Some((1, 2, 3)));
        assert_eq!(s[0].bg, Some((4, 5, 6)));
    }

    #[test]
    fn a_bad_hex_triplet_is_ignored_not_guessed() {
        let xml = r#"<NotepadPlus><GlobalStyles>
            <Style name="G" fgColor="zzz"/>
            <Style name="H" fgColor="ABC"/>
        </GlobalStyles></NotepadPlus>"#;
        let s = parse_theme(xml);
        assert_eq!(s[0].fg, None);
        assert_eq!(s[1].fg, None);
    }

    #[test]
    fn a_greater_than_inside_an_attribute_value_does_not_end_the_tag() {
        // The classic scanner bug. A font name is a plausible place for it.
        let xml = r#"<NotepadPlus><GlobalStyles>
            <Style name="G" fontName="A > B" fgColor="FFFFFF"/>
        </GlobalStyles></NotepadPlus>"#;
        let s = parse_theme(xml);
        assert_eq!(s[0].font.as_deref(), Some("A > B"));
        assert_eq!(s[0].fg, Some((0xFF, 0xFF, 0xFF)));
    }

    #[test]
    fn comments_and_the_declaration_are_skipped() {
        let xml = r#"<?xml version="1.0"?><NotepadPlus><!-- <Style name="fake"/> -->
        <GlobalStyles><Style name="Real" fgColor="FFFFFF"/></GlobalStyles></NotepadPlus>"#;
        let s = parse_theme(xml);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "Real");
    }

    #[test]
    fn a_style_with_no_name_is_skipped() {
        let xml =
            r#"<NotepadPlus><GlobalStyles><Style fgColor="FFFFFF"/></GlobalStyles></NotepadPlus>"#;
        assert!(parse_theme(xml).is_empty());
    }

    #[test]
    fn an_empty_document_yields_nothing() {
        assert!(parse_theme("").is_empty());
        assert!(parse_theme("<NotepadPlus/>").is_empty());
    }

    #[test]
    fn single_quoted_attribute_values_work() {
        let xml = "<NotepadPlus><GlobalStyles><Style name='G' fgColor='FF0000'/></GlobalStyles></NotepadPlus>";
        let s = parse_theme(xml);
        assert_eq!(s[0].name, "G");
        assert_eq!(s[0].fg, Some((0xFF, 0, 0)));
    }
}
