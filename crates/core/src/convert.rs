//! Text conversions: the encodings Notepad++ ships as the bundled MIME Tools
//! plugin, and the HTML/RTF fragments its "Paste as" commands build.
//!
//! Everything here is a string in, a string out, over the **UTF-8 bytes** of the
//! text — the same basis MIME Tools uses, so `A` is `41` in hex and
//! `01000001` in binary. No dependencies: a base64 table and an RTF escaper are
//! not worth a crate each, and being able to test them directly is worth a lot.

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64, standard alphabet, `=` padded.
pub fn to_base64(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Decode Base64. Whitespace and line breaks are ignored, as they are in a
/// MIME header; a character outside the alphabet, a bad length, or bytes that
/// are not valid UTF-8 are reported rather than guessed at.
pub fn from_base64(text: &str) -> Result<String, String> {
    let mut vals: Vec<u8> = Vec::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_whitespace() || ch == '=' {
            continue;
        }
        let pos = B64
            .iter()
            .position(|&c| c as char == ch)
            .ok_or_else(|| format!("not a base64 character: {ch}"))?;
        vals.push(pos as u8);
    }
    if vals.len() % 4 == 1 {
        return Err("not a whole base64 group".to_string());
    }
    let mut bytes: Vec<u8> = Vec::with_capacity(vals.len() / 4 * 3);
    for group in vals.chunks(4) {
        let g = |i: usize| group.get(i).copied().unwrap_or(0) as u32;
        let n = (g(0) << 18) | (g(1) << 12) | (g(2) << 6) | g(3);
        bytes.push((n >> 16) as u8);
        if group.len() > 2 {
            bytes.push((n >> 8) as u8);
        }
        if group.len() > 3 {
            bytes.push(n as u8);
        }
    }
    String::from_utf8(bytes).map_err(|_| "the decoded bytes are not text".to_string())
}

/// Uppercase hex of every byte, as MIME Tools' "Hex Encode".
pub fn to_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.as_bytes() {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

/// Decode hex bytes. Spaces, newlines and `0x` prefixes are skipped, so a dump
/// pasted from a hex editor still works.
pub fn from_hex(text: &str) -> Result<String, String> {
    let hex = |c: char| -> Option<u8> {
        match c {
            '0'..='9' => Some(c as u8 - b'0'),
            'a'..='f' => Some(c as u8 - b'a' + 10),
            'A'..='F' => Some(c as u8 - b'A' + 10),
            _ => None,
        }
    };
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    // Drop a leading `0x` on each pair.
    let mut digits: Vec<u8> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '0' && chars.get(i + 1) == Some(&'x') {
            i += 2;
            continue;
        }
        let hi = hex(chars[i]).ok_or_else(|| format!("not a hex digit: {}", chars[i]))?;
        if i + 1 >= chars.len() {
            return Err("an odd number of hex digits".to_string());
        }
        let lo = hex(chars[i + 1]).ok_or_else(|| format!("not a hex digit: {}", chars[i + 1]))?;
        digits.push((hi << 4) | lo);
        i += 2;
    }
    String::from_utf8(digits).map_err(|_| "the decoded bytes are not text".to_string())
}

/// Eight-bit binary of every byte, groups separated by a space.
pub fn to_binary(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 9);
    for (i, b) in text.as_bytes().iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        for bit in (0..8).rev() {
            out.push(if (b >> bit) & 1 == 1 { '1' } else { '0' });
        }
    }
    out
}

/// Decode eight-bit binary groups. Any run of `0`/`1` whose length is a
/// multiple of 8 decodes; spaces are separators.
pub fn from_binary(text: &str) -> Result<String, String> {
    let bits: Vec<char> = text.chars().filter(|c| *c == '0' || *c == '1').collect();
    if bits.is_empty() {
        return Ok(String::new());
    }
    if bits.len() % 8 != 0 {
        return Err("the bit count is not a multiple of 8".to_string());
    }
    // A byte that cannot be UTF-8 on its own is a decode error, so report it
    // rather than producing replacement characters.
    let mut bytes: Vec<u8> = Vec::with_capacity(bits.len() / 8);
    for group in bits.chunks(8) {
        let mut b = 0u8;
        for c in group {
            b = (b << 1) | if *c == '1' { 1 } else { 0 };
        }
        bytes.push(b);
    }
    String::from_utf8(bytes).map_err(|_| "the decoded bytes are not text".to_string())
}

/// Escape text for an HTML element.
pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// An HTML fragment that shows `text` exactly as it is, as Notepad++'s
/// "Paste as HTML" produces: a `<pre>` block, so the line breaks and the
/// indentation survive a paste into a browser or an editor.
pub fn to_html_fragment(text: &str) -> String {
    format!("<pre>{}</pre>\n", html_escape(text))
}

/// Escape text for RTF: braces, backslash, and every non-ASCII character as a
/// signed `\uN?` numeric reference.
pub fn rtf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\par\n"),
            '\t' => out.push_str("\\tab "),
            c if (c as u32) < 128 => out.push(c),
            // RTF's \u takes a signed 16-bit value with a fallback character.
            // A character above U+FFFF has no 16-bit value, so it is written as
            // its UTF-16 surrogate pair, as real RTF generators do.
            c => {
                for unit in c.encode_utf16(&mut [0u16; 2]) {
                    out.push_str(&format!("\\u{unit}?"));
                }
            }
        }
    }
    out
}

/// An RTF fragment for `text`, as Notepad++'s "Paste as RTF" produces: a
/// monospace block that a word processor accepts on its own.
pub fn to_rtf_fragment(text: &str) -> String {
    format!(
        "{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0 Courier New;}}}}\\f0\\fs20 {}\n}}",
        rtf_escape(text)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_vectors() {
        assert_eq!(to_base64(""), "");
        assert_eq!(to_base64("A"), "QQ==");
        assert_eq!(to_base64("AB"), "QUI=");
        assert_eq!(to_base64("ABC"), "QUJD");
        assert_eq!(to_base64("Hello, World!"), "SGVsbG8sIFdvcmxkIQ==");
        assert_eq!(
            from_base64("SGVsbG8sIFdvcmxkIQ==").unwrap(),
            "Hello, World!"
        );
        assert_eq!(from_base64("QUJD").unwrap(), "ABC");
    }

    #[test]
    fn base64_round_trips_multibyte_text() {
        for s in [
            "héllo wörld",
            "日本語のテキスト",
            "emoji 🎉 mix",
            "\n\ttabs and\nlines\n",
        ] {
            let e = to_base64(s);
            assert_eq!(from_base64(&e).unwrap(), s, "round trip for {s:?}");
        }
    }

    #[test]
    fn base64_decode_ignores_wrapping_and_reports_nonsense() {
        // A header wrapped at 76 characters still decodes.
        assert_eq!(from_base64("QUJD\n\rQUJD").unwrap(), "ABCABC");
        assert!(
            from_base64("QU*D").is_err(),
            "a character outside the alphabet"
        );
        assert!(from_base64("Q").is_err(), "a single leftover character");
        // Valid base64 whose bytes are not UTF-8.
        assert!(from_base64("//8=").is_err(), "bytes that are not text");
    }

    #[test]
    fn hex_is_the_uppercase_hex_of_every_byte() {
        assert_eq!(to_hex("A"), "41");
        assert_eq!(to_hex("ABC"), "414243");
        assert_eq!(to_hex(""), "");
        assert_eq!(from_hex("414243").unwrap(), "ABC");
        assert_eq!(from_hex("41 42 43\n").unwrap(), "ABC");
        assert_eq!(from_hex("0x41 0x42").unwrap(), "AB");
        assert_eq!(from_hex("414243").unwrap(), "ABC");
    }

    #[test]
    fn hex_round_trips_multibyte_text() {
        for s in ["héllo", "日本語", "🎉"] {
            let e = to_hex(s);
            assert_eq!(from_hex(&e).unwrap(), s, "round trip for {s:?}");
        }
    }

    #[test]
    fn hex_decode_reports_bad_input() {
        assert!(from_hex("4Z").is_err(), "not a hex digit");
        assert!(from_hex("414").is_err(), "an odd number of digits");
        assert!(from_hex("C0C0").is_err(), "bytes that are not text");
    }

    #[test]
    fn binary_is_eight_bits_per_byte() {
        assert_eq!(to_binary("A"), "01000001");
        assert_eq!(to_binary("AB"), "01000001 01000010");
        assert_eq!(from_binary("01000001 01000010").unwrap(), "AB");
        assert_eq!(from_binary("0100000101000010").unwrap(), "AB");
    }

    #[test]
    fn binary_round_trips_and_reports_bad_input() {
        for s in ["plain", "héllo", "日本語"] {
            assert_eq!(from_binary(&to_binary(s)).unwrap(), s);
        }
        assert!(from_binary("0100").is_err(), "not a whole byte");
        assert_eq!(from_binary("").unwrap(), "");
        assert!(from_binary("11111111").is_err(), "bytes that are not text");
    }

    #[test]
    fn an_html_fragment_escapes_and_keeps_the_layout() {
        let f = to_html_fragment("a < b && c > d\n  indented\n");
        assert!(f.starts_with("<pre>"), "{f}");
        assert!(f.contains("&lt; b &amp;&amp; c &gt; d"), "{f}");
        assert!(f.contains("\n  indented\n"), "the line breaks survive");
        assert!(f.ends_with("</pre>\n"));
    }

    #[test]
    fn html_escape_covers_the_five_entities() {
        assert_eq!(html_escape("&<>\"'"), "&amp;&lt;&gt;&quot;&#39;");
        assert_eq!(html_escape("plain"), "plain");
    }

    #[test]
    fn an_rtf_fragment_is_a_standalone_document() {
        let f = to_rtf_fragment("hello\nworld");
        assert!(f.starts_with("{\\rtf1\\ansi"), "{f}");
        assert!(f.contains("hello\\par\nworld"), "{f}");
        assert!(f.ends_with('}'));
    }

    #[test]
    fn rtf_escape_protects_the_control_characters() {
        assert_eq!(rtf_escape("a{b}c\\d"), "a\\{b\\}c\\\\d");
        assert_eq!(rtf_escape("a\tb"), "a\\tab b");
        // A non-ASCII character becomes a signed numeric reference.
        assert_eq!(rtf_escape("é"), "\\u233?");
        assert_eq!(rtf_escape("€"), "\\u8364?");
        // Above U+FFFF there is no 16-bit value, so the surrogate pair is
        // written as two references.
        assert_eq!(rtf_escape("😀"), "\\u55357?\\u56832?");
    }

    #[test]
    fn an_rtf_fragment_round_trips_through_a_plain_reader() {
        // The escapes are mechanical, so stripping them returns the text.
        let text = "line one\nline two\n  indented\n";
        let f = to_rtf_fragment(text);
        let body = f
            .split_once("\\fs20 ")
            .expect("the body marker")
            .1
            .replace("\\par\n", "\n");
        assert!(body.starts_with(text), "{body}");
    }
}
