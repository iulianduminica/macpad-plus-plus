//! The order the updater is allowed to do things in.
//!
//! Signature first, then the manifest, then - after a download - the hash. The
//! three checks are separate and each one can fail on its own, because the
//! dialog has to be able to say which one failed: a release page serving an
//! unsigned manifest, a manifest signed by somebody else, and a file that
//! arrives with the right name and the wrong bytes are three different problems,
//! and the third one is the reason the hash is measured and not trusted.

use crate::manifest::{Asset, Manifest, ManifestError, ParseOutcome};
use crate::sign::{Signed, parse_pubkey, verify_signature};

/// The public key this program trusts, ready to check signatures with.
pub struct Verifier {
    text: String,
}

/// What a check produced.
#[derive(Clone, Debug, PartialEq)]
pub enum VerifyOutcome {
    /// The manifest is signed by the trusted key and passed every field check.
    Trusted(Manifest),
    /// The signature file does not parse, or does not verify. Nothing in the
    /// manifest is read: the version, the URLs and the hashes stay untrusted text.
    Untrusted(String),
    /// The key compiled into the program is not readable. A build that ships a
    /// broken key must fail closed, which is why this is not the same as
    /// `Untrusted`: it says the installation itself is at fault.
    KeyUnreadable,
    /// The signature is good and the manifest is not: a schema this program does
    /// not implement, a URL it will not fetch, an asset it will not write.
    Rejected(ManifestError),
}

impl Verifier {
    /// The verifier that ships in the program.
    pub fn from_trusted(text: &str) -> Self {
        Verifier {
            text: text.to_string(),
        }
    }

    /// Check a manifest's signature and then its contents, in that order.
    pub fn verify(&self, manifest: &[u8], signature_text: &str) -> VerifyOutcome {
        if parse_pubkey(&self.text).is_none() {
            return VerifyOutcome::KeyUnreadable;
        }
        let signed = match Signed::parse(signature_text) {
            Ok(s) => s,
            Err(e) => return VerifyOutcome::Untrusted(e),
        };
        if !verify_signature(&self.text, &signed, manifest) {
            return VerifyOutcome::Untrusted(
                "the manifest is not signed by the key this build trusts".to_string(),
            );
        }
        match Manifest::parse(manifest) {
            ParseOutcome::Ok(m) => VerifyOutcome::Trusted(m),
            ParseOutcome::Rejected(e) => VerifyOutcome::Rejected(e),
        }
    }

    /// Measure a downloaded file against what the signed manifest promised.
    ///
    /// Both numbers matter: a size that matches with the wrong bytes is a
    /// collision attempt, and a hash that matches a truncated file is a
    /// truncation attempt. The file is accepted by its hash.
    pub fn asset_matches(asset: &Asset, bytes: &[u8]) -> bool {
        bytes.len() as u64 == asset.size && crate::manifest::sha256_hex(bytes) == asset.sha256
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sign::{KeyPair, sign};

    const MANIFEST: &str = r#"{"schema":1,"version":"0.2.1","date":"2026-12-03","notes_url":"https://github.com/iulianduminica/macpad-plus-plus/releases/latest","assets":[{"name":"macpad-win64.zip","url":"https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/macpad-win64.zip","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}"#;

    #[test]
    fn a_signed_manifest_is_trusted_and_its_asset_is_readable() {
        let key = KeyPair::generate();
        let m = MANIFEST.as_bytes();
        let sig = sign(&key, m, "MacPad++ release manifest").to_text();
        let v = Verifier::from_trusted(&key.public_text());
        let out = v.verify(m, &sig);
        let VerifyOutcome::Trusted(m) = out else {
            panic!("a signature from the trusted key must be accepted: {out:?}");
        };
        assert_eq!(m.version, "0.2.1");
        let a = m
            .asset_for("macpad-win64.zip")
            .expect("the asset is listed");
        assert_eq!(a.size, 3);
        assert!(
            Verifier::asset_matches(a, b"abc"),
            "the file named by the manifest, measured by its hash"
        );
    }

    #[test]
    fn a_signature_over_a_different_manifest_opens_nothing() {
        let key = KeyPair::generate();
        let v = Verifier::from_trusted(&key.public_text());
        let other = sign(&key, b"an unrelated document", "MacPad++ release manifest").to_text();
        assert!(matches!(
            v.verify(MANIFEST.as_bytes(), &other),
            VerifyOutcome::Untrusted(_)
        ));
    }

    #[test]
    fn a_key_that_does_not_parse_fails_closed() {
        let key = KeyPair::generate();
        let sig = sign(&key, MANIFEST.as_bytes(), "x").to_text();
        let v = Verifier::from_trusted("this is not a public key");
        assert_eq!(
            v.verify(MANIFEST.as_bytes(), &sig),
            VerifyOutcome::KeyUnreadable,
            "a build shipped with a broken key offers no update, whatever the server says"
        );
    }

    #[test]
    fn a_valid_signature_over_an_unsafe_manifest_is_rejected_not_trusted() {
        let key = KeyPair::generate();
        // Signed perfectly, and it asks for a file over plain HTTP.
        let m = MANIFEST.replace("https://github.com", "http://github.com");
        let sig = sign(&key, m.as_bytes(), "x").to_text();
        let v = Verifier::from_trusted(&key.public_text());
        assert_eq!(
            v.verify(m.as_bytes(), &sig),
            VerifyOutcome::Rejected(ManifestError::AssetUrl(
                "http://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/macpad-win64.zip".into()
            )),
            "the signature proves who wrote it, not that the program should obey it"
        );
    }

    #[test]
    fn a_downloaded_file_that_does_not_match_is_refused_by_size_and_by_hash() {
        let key = KeyPair::generate();
        let m = MANIFEST.as_bytes();
        let sig = sign(&key, m, "x").to_text();
        let VerifyOutcome::Trusted(m) = Verifier::from_trusted(&key.public_text()).verify(m, &sig)
        else {
            panic!("the manifest above is signed by the key above");
        };
        let a = m.asset_for("macpad-win64.zip").unwrap();
        assert!(!Verifier::asset_matches(a, b"ab"), "short file");
        assert!(
            !Verifier::asset_matches(a, b"abd"),
            "right length, wrong bytes"
        );
        assert!(
            Verifier::asset_matches(a, b"abc"),
            "the file the manifest names"
        );
    }
}
