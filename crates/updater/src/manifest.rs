//! The signed manifest: the list of files an update consists of.
//!
//! Everything the program is willing to write into its own folder comes from
//! this document, which is why its fields are checked as strictly as a network
//! input can be checked. The signature is verified over the raw bytes before
//! any of this is parsed; what follows is the second line of defence - a
//! correctly signed manifest that names an `http://` URL or an empty file is
//! still not something to download.

use serde::Deserialize;

/// The document, as CI writes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Manifest {
    /// The format version. An updater that does not understand a schema says so
    /// rather than guessing at fields it has never seen.
    pub schema: u32,
    /// The release this manifest describes, `0.2.1` - not a tag, not a prefix.
    pub version: String,
    /// The day it was built, `2026-12-03`, for the dialog's own words.
    #[serde(default)]
    pub date: String,
    /// Where the release notes live, opened in a browser and never parsed.
    #[serde(default)]
    pub notes_url: String,
    /// The files. An update is the set, and a set of zero files is not an update.
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// One downloadable file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Asset {
    /// The name as it appears on the release page, and the name it is saved as.
    pub name: String,
    /// Where to fetch it. HTTPS only.
    pub url: String,
    /// The exact byte count, checked before a single byte is written to disk.
    pub size: u64,
    /// The SHA-256 of the file, lowercase hex. The size is checked first; this
    /// is what says the bytes are the bytes that were published.
    pub sha256: String,
}

/// Why a manifest was rejected, in words for the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    UnsupportedSchema(u32),
    EmptyVersion,
    NoAssets,
    AssetName(String),
    AssetUrl(String),
    AssetSize(String),
    AssetHash(String),
    Malformed(String),
}

/// The result of reading manifest bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum ParseOutcome {
    Ok(Manifest),
    Rejected(ManifestError),
}

impl Manifest {
    /// Parse and validate. Unknown fields are ignored (a later CI release can
    /// add a field without breaking an installed program); missing required
    /// fields, an unknown schema, a non-HTTPS URL, a zero size, or a hash that
    /// is not 64 hex digits are all refusals, never warnings.
    pub fn parse(bytes: &[u8]) -> ParseOutcome {
        let m: Manifest = match serde_json::from_slice(bytes) {
            Ok(m) => m,
            // A truncated download, a redirect to a sign-in page, an HTML error
            // page: all land here, and none of them is a manifest.
            Err(e) => return ParseOutcome::Rejected(ManifestError::Malformed(e.to_string())),
        };
        if m.schema != 1 {
            return ParseOutcome::Rejected(ManifestError::UnsupportedSchema(m.schema));
        }
        if m.version.trim().is_empty()
            || !m.version.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            return ParseOutcome::Rejected(ManifestError::EmptyVersion);
        }
        if m.assets.is_empty() {
            return ParseOutcome::Rejected(ManifestError::NoAssets);
        }
        for a in &m.assets {
            if a.name.is_empty() || a.name.contains('/') || a.name.contains('\\') || a.name == "." {
                return ParseOutcome::Rejected(ManifestError::AssetName(a.name.clone()));
            }
            if !a.url.starts_with("https://") {
                return ParseOutcome::Rejected(ManifestError::AssetUrl(a.url.clone()));
            }
            if a.size == 0 {
                return ParseOutcome::Rejected(ManifestError::AssetSize(a.name.clone()));
            }
            if a.sha256.len() != 64
                || !a.sha256.chars().all(|c| c.is_ascii_hexdigit())
                || !a.sha256.chars().all(|c| !c.is_ascii_uppercase())
            {
                return ParseOutcome::Rejected(ManifestError::AssetHash(a.name.clone()));
            }
        }
        ParseOutcome::Ok(m)
    }

    /// The asset the app should install on this machine, by a name pattern.
    pub fn asset_for(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// The lowercase hex SHA-256 of a byte string, as the manifest names it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let out = sha2::Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in out {
        s.push(char::from_digit((b >> 4) as u32, 16).unwrap());
        s.push(char::from_digit((b & 0x0f) as u32, 16).unwrap());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
        "schema": 1,
        "version": "0.2.1",
        "date": "2026-12-03",
        "notes_url": "https://github.com/iulianduminica/macpad-plus-plus/releases/latest",
        "assets": [
          {"name": "MacPad-Setup.exe", "url": "https://github.com/x/MacPad-Setup.exe",
           "size": 8913920, "sha256": "a3b5c7d9e1f2031425364758697a8b9c0d1e2f3a4b5c6d7e8f90a1b2c3d4e5f6"},
          {"name": "macpad-win64.zip", "url": "https://github.com/x/macpad-win64.zip",
           "size": 5834008, "sha256": "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"}
        ],
        "a_field_this_version_has_never_seen": true
    }"#;

    #[test]
    fn a_manifest_with_a_field_from_the_future_is_still_understood() {
        let m = Manifest::parse(GOOD.as_bytes());
        let ParseOutcome::Ok(m) = m else {
            panic!("the unknown field must be ignored, not fatal: {m:?}");
        };
        assert_eq!(m.version, "0.2.1");
        assert_eq!(m.assets.len(), 2);
        assert_eq!(
            m.asset_for("MacPad-Setup.exe").map(|a| a.size),
            Some(8913920)
        );
    }

    #[test]
    fn a_manifest_from_another_schema_is_refused_by_number() {
        let json = GOOD.replace("\"schema\": 1", "\"schema\": 2");
        assert_eq!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::UnsupportedSchema(2)),
            "guessing at a format the program has never seen is how an updater writes files it does not understand"
        );
    }

    #[test]
    fn a_download_over_http_is_refused() {
        let json = GOOD.replace(
            "https://github.com/x/macpad-win64.zip",
            "http://github.com/x/macpad-win64.zip",
        );
        assert_eq!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::AssetUrl(
                "http://github.com/x/macpad-win64.zip".into()
            ))
        );
    }

    #[test]
    fn an_asset_name_cannot_carry_a_path() {
        let json = GOOD.replace("\"MacPad-Setup.exe\"", "\"../Windows/System32/evil.dll\"");
        assert!(matches!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::AssetName(_))
        ));
    }

    #[test]
    fn a_zero_length_file_and_a_short_hash_are_both_refused() {
        let json = GOOD.replace("\"size\": 8913920", "\"size\": 0");
        assert!(matches!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::AssetSize(_))
        ));
        let json = GOOD.replace(
            "a3b5c7d9e1f2031425364758697a8b9c0d1e2f3a4b5c6d7e8f90a1b2c3d4e5f6",
            "deadbeef",
        );
        assert!(matches!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::AssetHash(_))
        ));
    }

    #[test]
    fn an_empty_asset_list_is_not_an_update() {
        let json = r#"{"schema":1,"version":"0.2.1","assets":[]}"#;
        assert_eq!(
            Manifest::parse(json.as_bytes()),
            ParseOutcome::Rejected(ManifestError::NoAssets),
            "an update with no files in it is not an update"
        );
    }

    #[test]
    fn html_is_not_a_manifest() {
        // The shape a captive portal or a sign-in redirect produces.
        assert!(matches!(
            Manifest::parse(b"<!DOCTYPE html><html><body>Sign in</body></html>"),
            ParseOutcome::Rejected(ManifestError::Malformed(_))
        ));
    }

    #[test]
    fn the_hash_matches_the_way_the_manifest_prints_it() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "the empty string, the most-checked vector there is"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abc").len(),
            64,
            "hex, lowercase, 64 characters"
        );
    }
}
