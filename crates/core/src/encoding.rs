// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Character encodings and end-of-line styles, with lossless round trips.
//!
//! On load, bytes are decoded to text and every line terminator becomes `\n`.
//! The encoding and EOL style the file used are remembered so saving can put
//! them back exactly as they were.

use std::borrow::Cow;

use encoding_rs::{Encoding, WINDOWS_1252};
use serde::{Deserialize, Serialize};

/// A character encoding the editor can read and write.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// A legacy code page, named by its encoding_rs label (e.g. `windows-1252`).
    Ansi(String),
}

impl TextEncoding {
    /// Stable identifier used in settings files.
    pub fn label(&self) -> String {
        match self {
            Self::Utf8 => "UTF-8".into(),
            Self::Utf8Bom => "UTF-8-BOM".into(),
            Self::Utf16Le => "UTF-16-LE".into(),
            Self::Utf16Be => "UTF-16-BE".into(),
            Self::Ansi(l) => l.clone(),
        }
    }

    /// Name shown in the status bar and the Encoding menu.
    pub fn display_name(&self) -> String {
        match self {
            Self::Utf8 => "UTF-8".into(),
            Self::Utf8Bom => "UTF-8-BOM".into(),
            Self::Utf16Le => "UTF-16 LE".into(),
            Self::Utf16Be => "UTF-16 BE".into(),
            Self::Ansi(l) => {
                let name = Encoding::for_label(l.as_bytes()).map(|e| e.name().to_string());
                name.unwrap_or_else(|| l.clone())
            }
        }
    }

    pub fn from_label(s: &str) -> Option<Self> {
        let t = s.trim().to_ascii_uppercase().replace([' ', '_'], "-");
        Some(match t.as_str() {
            "UTF-8" | "UTF8" => Self::Utf8,
            "UTF-8-BOM" | "UTF-8-WITH-BOM" | "UTF8-BOM" => Self::Utf8Bom,
            "UTF-16-LE" | "UTF-16LE" | "UTF-16-LITTLE-ENDIAN" | "UCS-2-LE" => Self::Utf16Le,
            "UTF-16-BE" | "UTF-16BE" | "UTF-16-BIG-ENDIAN" | "UCS-2-BE" => Self::Utf16Be,
            _ => {
                let label = s.trim().to_ascii_lowercase();
                if Encoding::for_label(label.as_bytes()).is_some() {
                    Self::Ansi(label)
                } else {
                    return None;
                }
            }
        })
    }

    /// The encoding_rs codec for legacy code pages; `None` for the UTF family,
    /// which is handled natively here.
    pub fn codec(&self) -> Option<&'static Encoding> {
        match self {
            Self::Ansi(l) => Some(Encoding::for_label(l.as_bytes()).unwrap_or(WINDOWS_1252)),
            _ => None,
        }
    }

    pub fn bom(&self) -> &'static [u8] {
        match self {
            Self::Utf8Bom => &[0xEF, 0xBB, 0xBF],
            Self::Utf16Le => &[0xFF, 0xFE],
            Self::Utf16Be => &[0xFE, 0xFF],
            _ => &[],
        }
    }

    pub fn is_utf16(&self) -> bool {
        matches!(self, Self::Utf16Le | Self::Utf16Be)
    }
}

/// Line terminator style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Eol {
    Lf,
    #[default]
    CrLf,
    Cr,
}

impl Eol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "Unix (LF)",
            Self::CrLf => "Windows (CR LF)",
            Self::Cr => "Macintosh (CR)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    pub fn from_label(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "LF" | "UNIX" | "\n" => Some(Self::Lf),
            "CRLF" | "WINDOWS" | "DOS" => Some(Self::CrLf),
            "CR" | "MAC" | "MACINTOSH" | "\r" => Some(Self::Cr),
            _ => None,
        }
    }
}

/// Result of decoding a file's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedText {
    /// Text with every line terminator normalised to `\n`.
    pub text: String,
    /// Encoding detected (or assumed) for the file.
    pub encoding: TextEncoding,
    /// True when a byte-order mark was present.
    pub had_bom: bool,
    /// Dominant line terminator found in the file.
    pub eol: Eol,
    /// True when the bytes could not be decoded in the detected encoding
    /// without replacing characters.
    pub lossy: bool,
}

/// Detect the encoding from a BOM, then from UTF-16 statistics, then by
/// validating UTF-8, falling back to the Windows ANSI code page.
fn sniff(bytes: &[u8]) -> (TextEncoding, bool) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (TextEncoding::Utf8Bom, true);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) && !bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        return (TextEncoding::Utf16Le, true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return (TextEncoding::Utf16Be, true);
    }
    if let Some(enc) = detect_utf16_without_bom(bytes) {
        return (enc, false);
    }
    if std::str::from_utf8(bytes).is_ok() {
        return (TextEncoding::Utf8, false);
    }
    (TextEncoding::Ansi("windows-1252".into()), false)
}

/// UTF-16 without a BOM shows up as many NUL bytes on one parity.
fn detect_utf16_without_bom(bytes: &[u8]) -> Option<TextEncoding> {
    if bytes.len() < 4 || bytes.len() % 2 != 0 {
        return None;
    }
    let mut nul_even = 0usize;
    let mut nul_odd = 0usize;
    for (i, b) in bytes.iter().enumerate() {
        if *b == 0 {
            if i % 2 == 0 {
                nul_even += 1;
            } else {
                nul_odd += 1;
            }
        }
    }
    let pairs = bytes.len() / 2;
    // Text that is mostly ASCII in UTF-16 has ~50% NULs on the high-byte parity.
    if nul_odd * 2 >= pairs * 3 / 2 && nul_even == 0 {
        return Some(TextEncoding::Utf16Le);
    }
    if nul_even * 2 >= pairs * 3 / 2 && nul_odd == 0 {
        return Some(TextEncoding::Utf16Be);
    }
    None
}

fn utf16_to_string(bytes: &[u8], little: bool, lossy: &mut bool) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| {
            if little {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    let mut out = String::with_capacity(units.len());
    for unit in char::decode_utf16(units) {
        match unit {
            Ok(ch) => out.push(ch),
            Err(_) => {
                *lossy = true;
                out.push('\u{FFFD}');
            }
        }
    }
    out
}

/// Turn CRLF and lone CR into `\n`. Anything inserted into a document goes
/// through this, so the buffer only ever contains `\n` terminators.
pub fn normalize_newlines(text: &str) -> Cow<'_, str> {
    if memchr::memchr(b'\r', text.as_bytes()).is_none() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

/// Decode file bytes into editor text.
pub fn decode_text(bytes: &[u8]) -> DecodedText {
    let (encoding, had_bom) = sniff(bytes);
    let body = match encoding {
        TextEncoding::Utf8Bom => &bytes[3..],
        TextEncoding::Utf16Le | TextEncoding::Utf16Be if had_bom => &bytes[2..],
        _ => bytes,
    };
    let mut lossy = false;
    let raw = match encoding {
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => match std::str::from_utf8(body) {
            Ok(s) => s.to_string(),
            Err(_) => {
                lossy = true;
                String::from_utf8_lossy(body).into_owned()
            }
        },
        TextEncoding::Utf16Le => utf16_to_string(body, true, &mut lossy),
        TextEncoding::Utf16Be => utf16_to_string(body, false, &mut lossy),
        TextEncoding::Ansi(_) => {
            let codec = encoding.codec().unwrap_or(WINDOWS_1252);
            let (cow, had_replacements) = codec.decode_without_bom_handling(body);
            lossy |= had_replacements;
            cow.into_owned()
        }
    };
    let eol = detect_eol(&raw);
    let text = normalize_newlines(&raw).into_owned();
    DecodedText {
        text,
        encoding,
        had_bom,
        eol,
        lossy,
    }
}

/// Count terminator styles and return the dominant one.
pub fn detect_eol(text: &str) -> Eol {
    let bytes = text.as_bytes();
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut cr = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    crlf += 1;
                    i += 2;
                    continue;
                }
                cr += 1;
            }
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    if cr > lf && cr > crlf {
        Eol::Cr
    } else if lf > crlf {
        Eol::Lf
    } else if crlf > 0 {
        Eol::CrLf
    } else {
        Eol::default()
    }
}

/// Rewrite `\n` terminators as `eol`. Zero-copy when no conversion is needed.
pub fn convert_eol(text: &str, eol: Eol) -> Cow<'_, str> {
    match eol {
        Eol::Lf => Cow::Borrowed(text),
        Eol::CrLf => {
            if memchr::memchr2(b'\r', b'\n', text.as_bytes()).is_none() {
                Cow::Borrowed(text)
            } else {
                Cow::Owned(text.replace("\n", "\r\n"))
            }
        }
        Eol::Cr => {
            if memchr::memchr2(b'\r', b'\n', text.as_bytes()).is_none() {
                Cow::Borrowed(text)
            } else {
                Cow::Owned(text.replace("\n", "\r"))
            }
        }
    }
}

/// Encode editor text back into file bytes, restoring BOM and EOL style.
pub fn encode_text(text: &str, encoding: TextEncoding, eol: Eol) -> Vec<u8> {
    let converted = convert_eol(text, eol);
    let mut out: Vec<u8> = Vec::with_capacity(converted.len() + 4);
    out.extend_from_slice(encoding.bom());
    match encoding {
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => out.extend_from_slice(converted.as_bytes()),
        TextEncoding::Utf16Le | TextEncoding::Utf16Be => {
            let little = matches!(encoding, TextEncoding::Utf16Le);
            for unit in converted.encode_utf16() {
                if little {
                    out.extend_from_slice(&unit.to_le_bytes());
                } else {
                    out.extend_from_slice(&unit.to_be_bytes());
                }
            }
        }
        TextEncoding::Ansi(_) => {
            let codec = encoding.codec().unwrap_or(WINDOWS_1252);
            let (cow, _, _) = codec.encode(&converted);
            out.extend_from_slice(&cow);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_round_trip_has_no_bom() {
        let bytes = encode_text("héllo\nwörld\n", TextEncoding::Utf8, Eol::Lf);
        let d = decode_text(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf8);
        assert!(!d.had_bom);
        assert_eq!(d.text, "héllo\nwörld\n");
        assert_eq!(d.eol, Eol::Lf);
        assert!(!d.lossy);
    }

    #[test]
    fn utf8_bom_is_detected_and_restored() {
        let d = decode_text(&[0xEF, 0xBB, 0xBF, b'a', b'\n']);
        assert_eq!(d.encoding, TextEncoding::Utf8Bom);
        assert!(d.had_bom);
        assert_eq!(d.text, "a\n");
        let back = encode_text(&d.text, d.encoding, d.eol);
        assert_eq!(&back[..3], &[0xEF, 0xBB, 0xBF]);
    }

    #[test]
    fn crlf_and_cr_are_normalised_and_restored() {
        let d = decode_text(b"one\r\ntwo\r\n");
        assert_eq!(d.text, "one\ntwo\n");
        assert_eq!(d.eol, Eol::CrLf);
        assert_eq!(
            encode_text(&d.text, TextEncoding::Utf8, d.eol),
            b"one\r\ntwo\r\n"
        );

        let d = decode_text(b"one\rtwo\r");
        assert_eq!(d.text, "one\ntwo\n");
        assert_eq!(d.eol, Eol::Cr);
        assert_eq!(
            encode_text(&d.text, TextEncoding::Utf8, d.eol),
            b"one\rtwo\r"
        );

        let d = decode_text(b"one\ntwo\n");
        assert_eq!(d.eol, Eol::Lf);
    }

    #[test]
    fn mixed_eol_picks_the_majority() {
        assert_eq!(detect_eol("a\nb\n\r\nc\r\n"), Eol::CrLf);
        assert_eq!(detect_eol("a\nb\nc\n"), Eol::Lf);
        assert_eq!(detect_eol("no newlines at all"), Eol::default());
    }

    #[test]
    fn utf16le_round_trip() {
        let text = "MacPad++ ✨\nsecond line\n";
        let bytes = encode_text(text, TextEncoding::Utf16Le, Eol::CrLf);
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let d = decode_text(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf16Le);
        assert_eq!(d.eol, Eol::CrLf);
        assert_eq!(d.text, text);
        assert_eq!(encode_text(&d.text, d.encoding, d.eol), bytes);
    }

    #[test]
    fn utf16be_round_trip() {
        let text = "αβγ\n";
        let bytes = encode_text(text, TextEncoding::Utf16Be, Eol::Lf);
        let d = decode_text(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf16Be);
        assert_eq!(d.text, text);
    }

    #[test]
    fn utf16_without_bom_is_detected() {
        let mut bytes = Vec::new();
        for u in "hello world\n".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let d = decode_text(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf16Le);
        assert!(!d.had_bom);
        assert_eq!(d.text, "hello world\n");
    }

    #[test]
    fn invalid_utf8_falls_back_to_ansi_cp1252() {
        // 0xE9 is 'é' in Windows-1252 and is invalid UTF-8 on its own.
        let d = decode_text(&[b'c', 0xE9, b'f', b'\n']);
        assert_eq!(d.encoding, TextEncoding::Ansi("windows-1252".into()));
        assert_eq!(d.text, "céf\n");
        assert!(!d.lossy);
        assert_eq!(
            encode_text(&d.text, d.encoding, Eol::Lf),
            vec![b'c', 0xE9, b'f', b'\n']
        );
    }

    #[test]
    fn encoding_labels_round_trip_through_settings() {
        for enc in [
            TextEncoding::Utf8,
            TextEncoding::Utf8Bom,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
            TextEncoding::Ansi("windows-1251".into()),
        ] {
            let label = enc.label();
            let parsed = TextEncoding::from_label(&label).unwrap_or_else(|| panic!("{label}"));
            assert_eq!(parsed, enc, "label {label}");
        }
    }

    #[test]
    fn eol_labels_round_trip() {
        for eol in [Eol::Lf, Eol::CrLf, Eol::Cr] {
            assert_eq!(Eol::from_label(eol.short_label()), Some(eol));
        }
    }
}
