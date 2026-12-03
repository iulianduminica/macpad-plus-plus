//! Base64, standard alphabet, with and without padding.
//!
//! A dependency for this is not worth it: the alphabet is 64 characters, the
//! rules fit on a page, and the two places it is used - a public key checked in
//! to the repository and a signature fetched from a release - are exacting
//! enough that a bug here shows up as "the update is not trusted", which is the
//! worst failure mode this crate can have. The tests below are the ones from
//! RFC 4648's own table.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Decode base64 text. Whitespace is skipped, because minisign writes the
/// signature as a line and tools wrap long ones.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bits: u32 = 0;
    let mut have = 0u8;
    let mut out = Vec::new();
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        bits = (bits << 6) | v as u32;
        have += 1;
        if have == 4 {
            out.push((bits >> 16) as u8);
            out.push((bits >> 8) as u8);
            out.push(bits as u8);
            bits = 0;
            have = 0;
        }
    }
    // The tail: 2 characters carry one byte, 3 carry two. A single trailing
    // character is not base64, and neither is leftover bits - a key or a
    // signature has to be exact.
    // Two characters carry one byte (12 bits, the low 4 must be zero), three
    // carry two bytes (18 bits, the low 2 must be zero). A single trailing
    // character, or bits left over that are not zero, is not base64 - a key or
    // a signature has to be exact, and a decoder that accepts a near-miss
    // accepts a key that is not the key.
    match have {
        0 => Some(out),
        2 => {
            if bits & 0x0f != 0 {
                return None;
            }
            out.push((bits >> 4) as u8);
            Some(out)
        }
        3 => {
            if bits & 0x03 != 0 {
                return None;
            }
            out.push((bits >> 10) as u8);
            out.push(((bits >> 2) & 0xff) as u8);
            Some(out)
        }
        _ => None,
    }
}

/// Encode bytes as base64, padded, in one line.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 0x3f] as char);
        out.push(ALPHABET[(n >> 12) as usize & 0x3f] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 0x3f] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_4648_vectors_round_trip() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (raw, enc) in cases {
            assert_eq!(encode(raw.as_bytes()), enc, "encode {raw:?}");
            assert_eq!(
                decode(enc).map(|b| String::from_utf8(b).unwrap()),
                Some(raw.to_string()),
                "decode {enc:?}"
            );
        }
    }

    #[test]
    fn a_key_and_a_signature_decode_to_their_exact_lengths() {
        // minisign's public key file is 42 bytes; a signature is 8 of salt plus
        // 64 of Ed25519, so 72.
        let key = vec![0x64, 0x45]
            .into_iter()
            .chain((0..8u8).into_iter().map(|i| i + 1))
            .chain((0..32u8).into_iter().map(|i| i + 9))
            .collect::<Vec<u8>>();
        let enc = encode(&key);
        assert_eq!(
            decode(&enc).unwrap(),
            key,
            "a public key survives the round trip"
        );
        assert_eq!(decode(&enc).unwrap().len(), 42);
        let sig = vec![7u8; 72];
        assert_eq!(decode(&encode(&sig)).unwrap().len(), 72);
    }

    #[test]
    fn text_that_is_not_base64_is_refused() {
        assert!(decode("!!!!").is_none(), "characters outside the alphabet");
        assert!(decode("A").is_none(), "one character cannot be a byte");
        assert!(decode("Zm9vYmFyA").is_none(), "one trailing character");
        assert_eq!(
            decode("Zm9vYmFyAA").map(|b| String::from_utf8(b).unwrap()),
            Some("foobar\0".to_string()),
            "ten characters are a full string plus one byte, and that is base64"
        );
        assert!(
            decode("Zm9=").is_none(),
            "non-zero padding bits are rejected"
        );
    }
}
