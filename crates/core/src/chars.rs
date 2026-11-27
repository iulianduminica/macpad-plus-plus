//! The character panel: Notepad++'s bundled "Insert Character" plugin.
//!
//! A grid of characters by Unicode block, clicked into the document. The panel
//! is a window; what belongs in the core is the part with rules in it — which
//! ranges to show, which code points inside a range are real characters, and
//! what to tell the user about the one they are looking at.

/// A range the panel can list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub name: &'static str,
    /// The first code point.
    pub start: u32,
    /// How many code points the range spans, not how many are characters.
    pub count: usize,
    /// How many columns to show. Wide scripts read better in fewer.
    pub cols: usize,
}

/// The blocks people reach for, in the order Notepad++'s plugin lists them.
pub const BLOCKS: &[Block] = &[
    Block {
        name: "ASCII",
        start: 0x20,
        count: 95,
        cols: 16,
    },
    Block {
        name: "Latin-1 Supplement",
        start: 0xA0,
        count: 96,
        cols: 16,
    },
    Block {
        name: "Latin Extended-A",
        start: 0x100,
        count: 128,
        cols: 16,
    },
    Block {
        name: "Greek and Coptic",
        start: 0x370,
        count: 110,
        cols: 16,
    },
    Block {
        name: "Cyrillic",
        start: 0x400,
        count: 256,
        cols: 16,
    },
    Block {
        name: "General Punctuation",
        start: 0x2000,
        count: 64,
        cols: 16,
    },
    Block {
        name: "Supplemental Punctuation",
        start: 0x2E00,
        count: 64,
        cols: 16,
    },
    Block {
        name: "Box Drawing",
        start: 0x2500,
        count: 128,
        cols: 16,
    },
    Block {
        name: "Block Elements",
        start: 0x2580,
        count: 128,
        cols: 16,
    },
    Block {
        name: "Geometric Shapes",
        start: 0x25A0,
        count: 96,
        cols: 16,
    },
    Block {
        name: "Arrows",
        start: 0x2190,
        count: 112,
        cols: 16,
    },
    Block {
        name: "Mathematical Operators",
        start: 0x2200,
        count: 128,
        cols: 16,
    },
    Block {
        name: "Miscellaneous Symbols",
        start: 0x2600,
        count: 256,
        cols: 16,
    },
    Block {
        name: "Enclosed Alphanumerics",
        start: 0x2460,
        count: 160,
        cols: 16,
    },
    Block {
        name: "CJK Symbols and Punctuation",
        start: 0x3000,
        count: 64,
        cols: 12,
    },
    Block {
        name: "Hiragana",
        start: 0x3040,
        count: 96,
        cols: 12,
    },
    Block {
        name: "Katakana",
        start: 0x30A0,
        count: 96,
        cols: 12,
    },
    Block {
        name: "Hangul Compatibility Jamo",
        start: 0x3130,
        count: 94,
        cols: 12,
    },
];

/// The characters in a block. A code point that is not a character — the
/// surrogate range, the non-characters, an unassigned hole — is skipped, so the
/// panel never shows a box the user cannot type.
pub fn chars(b: &Block) -> Vec<char> {
    (b.start..b.start + b.count as u32)
        .filter_map(char::from_u32)
        .filter(|c| !c.is_control())
        .collect()
}

/// The code point of a character, as Unicode writes it: `U+00E9`.
pub fn codepoint(c: char) -> String {
    format!("U+{:04X}", c as u32)
}

/// The bytes a character takes in UTF-8, upper case: `C3 A9`. This is what
/// makes the panel useful for debugging an encoding, which is why Notepad++
/// shows it.
pub fn utf8_bytes(c: char) -> String {
    let mut buf = [0u8; 4];
    let s = c.encode_utf8(&mut buf);
    s.bytes()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A few names, for the characters people paste without knowing what they are
/// called. A full Unicode name database is 2 MB of data for a tooltip, so this
/// is a deliberate short list of the ones that come up.
pub fn name_of(c: char) -> Option<&'static str> {
    Some(match c {
        ' ' => "space",
        '!' => "exclamation mark",
        '"' => "quotation mark",
        '#' => "number sign",
        '$' => "dollar sign",
        '%' => "percent sign",
        '&' => "ampersand",
        '\'' => "apostrophe",
        '(' => "left parenthesis",
        ')' => "right parenthesis",
        '*' => "asterisk",
        '+' => "plus sign",
        ',' => "comma",
        '-' => "hyphen-minus",
        '.' => "full stop",
        '/' => "solidus",
        ':' => "colon",
        ';' => "semicolon",
        '<' => "less-than sign",
        '=' => "equals sign",
        '>' => "greater-than sign",
        '?' => "question mark",
        '@' => "commercial at",
        '\\' => "reverse solidus",
        '^' => "circumflex accent",
        '_' => "low line",
        '`' => "grave accent",
        '|' => "vertical line",
        '~' => "tilde",
        '\u{a0}' => "no-break space",
        '¡' => "inverted exclamation mark",
        '¢' => "cent sign",
        '£' => "pound sign",
        '¤' => "currency sign",
        '¥' => "yen sign",
        '¦' => "broken bar",
        '§' => "section sign",
        '¨' => "diaeresis",
        '©' => "copyright sign",
        'ª' => "feminine ordinal",
        '«' => "left-pointing double angle quotation mark",
        '¬' => "not sign",
        '®' => "registered sign",
        '¯' => "macron",
        '°' => "degree sign",
        '±' => "plus-minus sign",
        '¶' => "pilcrow sign",
        '·' => "middle dot",
        '¸' => "cedilla",
        '¹' => "superscript one",
        'º' => "masculine ordinal",
        '»' => "right-pointing double angle quotation mark",
        '¼' => "one quarter",
        '½' => "one half",
        '¾' => "three quarters",
        '×' => "multiplication sign",
        '÷' => "division sign",
        '“' => "left double quotation mark",
        '”' => "right double quotation mark",
        '‘' => "left single quotation mark",
        '’' => "right single quotation mark",
        '•' => "bullet",
        '…' => "horizontal ellipsis",
        '–' => "en dash",
        '—' => "em dash",
        '←' => "leftwards arrow",
        '↑' => "upwards arrow",
        '→' => "rightwards arrow",
        '↓' => "downwards arrow",
        '↔' => "left right arrow",
        '−' => "minus sign",
        '≤' => "less-than or equal to",
        '≥' => "greater-than or equal to",
        '≠' => "not equal to",
        '≈' => "almost equal to",
        '∞' => "infinity",
        '√' => "square root",
        '∑' => "n-ary summation",
        'α' => "small alpha",
        'β' => "small beta",
        'γ' => "small gamma",
        'δ' => "small delta",
        'π' => "small pi",
        'σ' => "small sigma",
        'ω' => "small omega",
        'Ω' => "omega",
        '─' => "box drawings light horizontal",
        '│' => "box drawings light vertical",
        '┌' => "box drawings light down and right",
        '┐' => "box drawings light down and left",
        '└' => "box drawings light up and right",
        '┘' => "box drawings light up and left",
        '█' => "full block",
        '░' => "light shade",
        '■' => "black square",
        '□' => "white square",
        '●' => "black circle",
        '○' => "white circle",
        '✓' => "check mark",
        '✗' => "ballot x",
        '★' => "black star",
        '☆' => "white star",
        '‰' => "per mille sign",
        '€' => "euro sign",
        '™' => "trade mark sign",
        _ => return None,
    })
}

/// Everything the panel shows about one character.
pub fn describe(c: char) -> String {
    let cp = codepoint(c);
    let bytes = utf8_bytes(c);
    match name_of(c) {
        Some(n) => format!("{c}  {cp}  UTF-8 {bytes}  {n}"),
        None => format!("{c}  {cp}  UTF-8 {bytes}"),
    }
}

/// Notepad++'s Copy Binary Content, as hex.
///
/// Upstream puts the selection's raw bytes on the clipboard as `CF_TEXT`, one
/// byte per character, which preserves NULs and control characters that a normal
/// text copy would lose. Our buffer is text, so those bytes cannot live in it
/// and cannot travel as text without being mangled. Hex is the honest
/// equivalent: it is lossless, it is what people open this command to *look at*,
/// and `from_hex` puts it back.
pub fn to_hex(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

/// Read back what `to_hex` wrote. Whitespace between pairs is allowed, so a hex
/// dump copied out of another tool can be pasted back. An odd length or a
/// non-hex digit returns `None` rather than a partial decode.
pub fn from_hex(hex: &str) -> Option<Vec<u8>> {
    let cleaned: Vec<char> = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    let digits: String = cleaned.into_iter().collect();
    let mut it = digits.as_bytes().chunks(2);
    for pair in it.by_ref() {
        let s = std::str::from_utf8(pair).ok()?;
        out.push(u8::from_str_radix(s, 16).ok()?);
    }
    Some(out)
}

/// Decode bytes as Latin-1, the one encoding where every byte is a character.
/// A pasted binary payload has to become characters to enter a text buffer, and
/// this is the mapping that loses nothing.
pub fn latin1_decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_holds_real_characters() {
        for b in BLOCKS {
            let v = chars(b);
            assert!(v.len() > 10, "{} has only {} characters", b.name, v.len());
            assert!(
                v.iter().all(|c| !c.is_control()),
                "{} contains a control character",
                b.name
            );
        }
    }

    #[test]
    fn the_ascii_block_is_the_printable_range() {
        let b = BLOCKS.iter().find(|b| b.name == "ASCII").expect("ascii");
        let v = chars(b);
        assert_eq!(v.first(), Some(&' '), "it starts at the space");
        assert_eq!(v.last(), Some(&'~'), "it ends at the tilde");
        assert_eq!(v.len(), 95);
    }

    #[test]
    fn a_range_over_the_surrogates_yields_nothing() {
        // The surrogates are code points that are not characters. A panel that
        // listed them would show boxes nobody can type.
        let b = Block {
            name: "surrogates",
            start: 0xD800,
            count: 0x800,
            cols: 16,
        };
        assert!(chars(&b).is_empty(), "{:?}", chars(&b));
    }

    #[test]
    fn the_code_point_is_written_the_way_unicode_writes_it() {
        assert_eq!(codepoint('é'), "U+00E9");
        assert_eq!(codepoint('A'), "U+0041");
        assert_eq!(codepoint('€'), "U+20AC");
    }

    #[test]
    fn the_utf8_bytes_are_shown_for_each_width() {
        assert_eq!(utf8_bytes('A'), "41");
        assert_eq!(utf8_bytes('é'), "C3 A9");
        assert_eq!(utf8_bytes('€'), "E2 82 AC");
        assert_eq!(utf8_bytes('😀'), "F0 9F 98 80");
    }

    #[test]
    fn the_common_punctuation_has_names() {
        assert_eq!(name_of('—'), Some("em dash"));
        assert_eq!(name_of('•'), Some("bullet"));
        assert_eq!(name_of('€'), Some("euro sign"));
        assert_eq!(name_of('©'), Some("copyright sign"));
        assert_eq!(name_of('…'), Some("horizontal ellipsis"));
        assert_eq!(name_of('─'), Some("box drawings light horizontal"));
        assert_eq!(name_of('q'), None, "a letter needs no name");
    }

    #[test]
    fn a_description_carries_the_character_its_code_point_and_its_bytes() {
        let d = describe('€');
        assert!(d.contains('€'), "{d}");
        assert!(d.contains("U+20AC"), "{d}");
        assert!(d.contains("E2 82 AC"), "{d}");
        assert!(d.contains("euro sign"), "{d}");
        // An unnamed character is described without a name, not with a gap.
        let d2 = describe('Q');
        assert!(d2.contains("U+0051"), "{d2}");
        assert!(!d2.ends_with("  "), "no trailing gap: {d2}");
    }

    #[test]
    fn the_block_names_are_unique_and_the_ranges_are_sane() {
        let mut seen: Vec<&str> = BLOCKS.iter().map(|b| b.name).collect();
        let n = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), n, "two blocks share a name");
        for b in BLOCKS {
            assert!(b.count > 0 && b.cols > 0, "{}", b.name);
            assert!(char::from_u32(b.start).is_some(), "{} starts badly", b.name);
        }
    }

    #[test]
    fn hex_round_trips_every_byte() {
        let s = "a\0b\u{7}\u{e9}";
        let h = to_hex(s);
        assert_eq!(h, "61006207C3A9", "the UTF-8 bytes, upper case, no spaces");
        assert_eq!(from_hex(&h), Some(s.as_bytes().to_vec()));
    }

    #[test]
    fn hex_tolerates_whitespace_and_rejects_nonsense() {
        assert_eq!(from_hex("41 42\n43"), Some(vec![0x41, 0x42, 0x43]));
        assert_eq!(from_hex("414"), None, "an odd number of digits");
        assert_eq!(from_hex("41ZZ"), None, "not a hex digit");
        assert_eq!(from_hex(""), Some(vec![]), "empty is empty, not an error");
    }

    #[test]
    fn latin1_maps_every_byte_to_a_character() {
        let s = latin1_decode(&[0x00, 0x41, 0xFF]);
        let chars: Vec<char> = s.chars().collect();
        assert_eq!(chars, vec!['\0', 'A', '\u{FF}']);
    }
}
