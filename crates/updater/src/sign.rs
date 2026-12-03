//! The signature envelope: what CI writes and what the program checks.
//!
//! The file format is minisign's, so a signature sits beside a release as a
//! small text file and the key is a 42-byte base64 line:
//!
//! ```text
//! untrusted comment: MacPad++ release manifest
//! trusted comment: file:macpad-manifest.json
//! dW50cnVzdGVk...base64 of 8 salt bytes + 64-byte Ed25519 signature...
//! ```
//!
//! **One deliberate deviation, stated where it cannot be missed:** the signature
//! is a plain Ed25519 signature over `keynum || pubkey || message`. The minisign
//! command-line tool derives an ephemeral key from the seed with Argon2id using
//! the salt, so a signature made by `minisign -S` is *not* accepted here, and a
//! signature made by `macpad-sign` is not verified by `minisign -V`. The reason
//! is that the derivation pulls a password-based key derivation function into an
//! updater that has no password: the verification path in a program that runs on
//! every user's machine gains an Argon2 implementation, with memory-hard
//! parameters, for no additional security - the key here is a 32-byte random
//! secret held in one CI setting, and plain Ed25519 over the key id and the
//! message has exactly the property the updater needs. The tools in this crate
//! (`macpad-keygen`, `macpad-sign`) are the ones that produce the signatures,
//! and their format is reviewed as code.

use ed25519_compact::{KeyPair as Ed25519KeyPair, PublicKey, Signature as Ed25519Signature};

/// A signature blob: the salt kept for the format, and the Ed25519 signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub salt: [u8; 8],
    pub bytes: [u8; 64],
}

/// A signed file, as it is written next to a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub untrusted: String,
    pub trusted: String,
    pub signature: Signature,
}

impl Signed {
    /// The three lines, in minisign's order.
    pub fn to_text(&self) -> String {
        let mut blob = Vec::with_capacity(72);
        blob.extend_from_slice(&self.signature.salt);
        blob.extend_from_slice(&self.signature.bytes);
        format!(
            "untrusted comment: {}\ntrusted comment: {}\n{}\n",
            self.untrusted,
            self.trusted,
            crate::base64::encode(&blob)
        )
    }

    /// Read the three lines back. Anything shaped differently is refused: a
    /// signature that cannot be parsed is never a signature to be "tolerant" of.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut untrusted = None;
        let mut trusted = None;
        let mut blob = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("untrusted comment:") {
                untrusted = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("trusted comment:") {
                trusted = Some(rest.trim().to_string());
            } else if !line.trim().is_empty() && blob.is_none() {
                blob = Some(crate::base64::decode(line).ok_or("signature is not base64")?);
            }
        }
        let untrusted = untrusted.ok_or("no untrusted comment line")?;
        let trusted = trusted.ok_or("no trusted comment line")?;
        let blob = blob.ok_or("no signature line")?;
        if blob.len() != 72 {
            return Err(format!(
                "the signature is {} bytes; a salt and an Ed25519 signature are 72",
                blob.len()
            ));
        }
        let mut salt = [0u8; 8];
        let mut bytes = [0u8; 64];
        salt.copy_from_slice(&blob[..8]);
        bytes.copy_from_slice(&blob[8..]);
        Ok(Signed {
            untrusted,
            trusted,
            signature: Signature { salt, bytes },
        })
    }
}

/// A signing key, kept in one place: a CI secret. The public half is committed.
#[derive(Clone, Debug)]
pub struct KeyPair {
    pub keynum: [u8; 8],
    pub seed: [u8; 32],
}

impl KeyPair {
    /// A fresh key. The key id is random: it is the "which key signed this"
    /// marker in the file, and it is part of the signed bytes, so two keys
    /// signing the same manifest produce signatures that cannot be confused.
    pub fn generate() -> Self {
        // One call to the key pair generator is the operating system's random
        // source; a second call is where the key id and the salt come from, so
        // this crate needs no randomness API of its own.
        let kp = Ed25519KeyPair::generate();
        let mut seed = [0u8; 32];
        seed.copy_from_slice(kp.sk.seed().as_slice());
        let mut keynum = [0u8; 8];
        keynum.copy_from_slice(Ed25519KeyPair::generate().sk.seed().as_slice()[..8].as_ref());
        KeyPair { keynum, seed }
    }

    /// Read a key from the secret file: base64 of `keynum || seed`, 40 bytes.
    pub fn from_secret_text(text: &str) -> Result<Self, String> {
        let bytes = crate::base64::decode(text).ok_or("the secret key is not base64")?;
        if bytes.len() != 40 {
            return Err(format!(
                "the secret key is {} bytes; a key id and a seed are 40",
                bytes.len()
            ));
        }
        let mut keynum = [0u8; 8];
        let mut seed = [0u8; 32];
        keynum.copy_from_slice(&bytes[..8]);
        seed.copy_from_slice(&bytes[8..]);
        Ok(KeyPair { keynum, seed })
    }

    /// The secret, as the file format: base64 of `keynum || seed`.
    pub fn secret_text(&self) -> String {
        let mut v = Vec::with_capacity(40);
        v.extend_from_slice(&self.keynum);
        v.extend_from_slice(&self.seed);
        crate::base64::encode(&v)
    }

    /// The public key file: minisign's 42 bytes, base64 on one line.
    pub fn public_text(&self) -> String {
        let kp = self.ed25519();
        let mut v = Vec::with_capacity(42);
        v.extend_from_slice(&[0x64, 0x45]);
        v.extend_from_slice(&self.keynum);
        v.extend_from_slice(kp.pk.as_slice());
        crate::base64::encode(&v)
    }

    fn ed25519(&self) -> Ed25519KeyPair {
        // The seed is stored, so the key pair is derived from it; ed25519-compact
        // expands it into the signing key and the matching public key.
        // The seed is all that is stored; the pair is expanded from it, so the
        // public key in the repository and the secret in CI are the same key.
        let seed = ed25519_compact::Seed::from_slice(&self.seed)
            .expect("a 32-byte seed is always a valid Ed25519 seed");
        Ed25519KeyPair::from_seed(seed)
    }

    /// The public key bytes (32), straight from the seed.
    pub fn public_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(self.ed25519().pk.as_slice());
        out
    }
}

/// A manifest and the signature over it, produced together so the bytes signed
/// are exactly the bytes written.
#[derive(Clone, Debug)]
pub struct SignedManifest {
    pub manifest: Vec<u8>,
    pub signature: Signed,
}

/// Sign `message` with `key`, in the envelope above.
pub fn sign(key: &KeyPair, message: &[u8], comment: &str) -> Signed {
    let kp = key.ed25519();
    let mut signed_bytes = Vec::with_capacity(40 + message.len());
    signed_bytes.extend_from_slice(&key.keynum);
    signed_bytes.extend_from_slice(kp.pk.as_slice());
    signed_bytes.extend_from_slice(message);
    let sig = kp.sk.sign(&signed_bytes, None);
    let mut bytes = [0u8; 64];
    bytes.copy_from_slice(sig.as_slice());
    let mut salt = [0u8; 8];
    salt.copy_from_slice(Ed25519KeyPair::generate().sk.seed().as_slice()[..8].as_ref());
    Signed {
        untrusted: comment.to_string(),
        trusted: format!(
            "file:macpad-manifest.json salt:{}",
            crate::base64::encode(&salt)
        ),
        signature: Signature { salt, bytes },
    }
}

/// Verify a signature against a trusted public-key file. Returns true only when
/// the key in that file is the key the signature was made for.
pub fn verify_signature(trusted_pubkey_text: &str, signed: &Signed, message: &[u8]) -> bool {
    let key = match parse_pubkey(trusted_pubkey_text) {
        Some(k) => k,
        None => return false,
    };
    let pk = match PublicKey::from_slice(&key.pk) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let sig = match Ed25519Signature::from_slice(&signed.signature.bytes) {
        Ok(s) => s,
        Err(_) => return false,
    };
    // A 64-byte slice is exactly an Ed25519 signature; from_slice checks it.
    let mut signed_bytes = Vec::with_capacity(40 + message.len());
    signed_bytes.extend_from_slice(&key.keynum);
    signed_bytes.extend_from_slice(&key.pk);
    signed_bytes.extend_from_slice(message);
    pk.verify(&signed_bytes, &sig).is_ok()
}

/// The trusted key's parts: the key id, and the 32-byte public key.
pub struct TrustedKey {
    pub keynum: [u8; 8],
    pub pk: [u8; 32],
}

/// Read a minisign public-key file: base64 of `[0x64,0x45] keynum pk`.
pub fn parse_pubkey(text: &str) -> Option<TrustedKey> {
    let bytes = crate::base64::decode(text.trim())?;
    if bytes.len() != 42 {
        return None;
    }
    if bytes[0] != 0x64 || bytes[1] != 0x45 {
        return None;
    }
    let mut keynum = [0u8; 8];
    let mut pk = [0u8; 32];
    keynum.copy_from_slice(&bytes[2..10]);
    pk.copy_from_slice(&bytes[10..42]);
    Some(TrustedKey { keynum, pk })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_signed_by_the_key_verifies_against_its_public_file() {
        let key = KeyPair::generate();
        let manifest = b"{\"schema\":1,\"version\":\"0.2.1\"}".to_vec();
        let signed = sign(&key, &manifest, "MacPad++ release manifest");
        assert!(
            verify_signature(&key.public_text(), &signed, &manifest),
            "the pair the toolchain produces has to work"
        );
    }

    #[test]
    fn one_changed_byte_in_the_manifest_breaks_the_signature() {
        let key = KeyPair::generate();
        let manifest = b"{\"schema\":1,\"version\":\"0.2.1\"}".to_vec();
        let signed = sign(&key, &manifest, "MacPad++ release manifest");
        let mut tampered = manifest.clone();
        tampered[14] = b'9';
        assert!(
            !verify_signature(&key.public_text(), &signed, &tampered),
            "a release page that changes the version of a signed manifest is not trusted"
        );
    }

    #[test]
    fn a_signature_from_a_different_key_is_not_trusted() {
        let signer = KeyPair::generate();
        let installed = KeyPair::generate();
        let manifest = b"{\"schema\":1}".to_vec();
        let signed = sign(&signer, &manifest, "MacPad++ release manifest");
        assert!(
            !verify_signature(&installed.public_text(), &signed, &manifest),
            "the key compiled into the program is the only one that counts"
        );
    }

    #[test]
    fn the_envelope_round_trips_through_the_file_format() {
        let key = KeyPair::generate();
        let manifest = b"{\"schema\":1}".to_vec();
        let signed = sign(&key, &manifest, "MacPad++ release manifest");
        let text = signed.to_text();
        let back = Signed::parse(&text).expect("the written file reads back");
        assert_eq!(back.signature.bytes, signed.signature.bytes);
        assert!(
            verify_signature(&key.public_text(), &back, &manifest),
            "and the signature read from disk still verifies"
        );
    }

    #[test]
    fn a_key_file_that_is_not_the_expected_shape_is_refused() {
        assert!(parse_pubkey("not base64 at all !!").is_none(), "junk");
        assert!(parse_pubkey("").is_none(), "empty");
        let key = KeyPair::generate();
        let mut raw = vec![0x64, 0x45];
        raw.extend_from_slice(&key.keynum);
        raw.extend_from_slice(&[7u8; 20]);
        assert!(
            parse_pubkey(&crate::base64::encode(&raw)).is_none(),
            "a 30-byte key file is not a key"
        );
        let mut bad_type = vec![0x45, 0x64];
        bad_type.extend_from_slice(&key.keynum);
        bad_type.extend_from_slice(&key.public_bytes());
        assert!(
            parse_pubkey(&crate::base64::encode(&bad_type)).is_none(),
            "the magic says Ed; anything else is not this format"
        );
    }

    #[test]
    fn a_signature_file_of_the_wrong_length_is_refused() {
        let text = format!(
            "untrusted comment: x\ntrusted comment: y\n{}\n",
            crate::base64::encode(&[0u8; 40])
        );
        assert!(
            Signed::parse(&text).unwrap_err().contains("72"),
            "the error names the expected size"
        );
    }

    #[test]
    fn a_secret_key_file_round_trips() {
        let key = KeyPair::generate();
        let back =
            KeyPair::from_secret_text(&key.secret_text()).expect("the file we write reads back");
        assert_eq!(back.keynum, key.keynum);
        assert_eq!(back.seed, key.seed);
        assert_eq!(
            back.public_text(),
            key.public_text(),
            "same seed, same public key"
        );
    }
}
