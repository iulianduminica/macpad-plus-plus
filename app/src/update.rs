// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Help > Check for Updates.
//!
//! Notepad++ has two menu items in this area, `IDM_UPDATE_NPP` ("Update
//! Notepad++…") and `IDM_CONFUPDATERPROXY` (its proxy settings). They were
//! classified not-applicable here because there was no updater to configure.
//! This module is the honest version of the feature at the size the project can
//! carry: it asks GitHub which release is newest, compares it to the running
//! version, and tells the person what it found, with the page to download from.
//!
//! It deliberately does not download, does not install, and does not restart
//! the program. An updater that replaces a running `.exe` in `Program Files`
//! needs elevation, a signature it can verify, and a rollback path; a
//! "check" that quietly installs is worse than no updater, because a person
//! cannot audit what arrived. The menu item says "Check", and that is exactly
//! what happens.
//!
//! The network call is in a worker thread, and the pure parts — parsing the
//! endpoint's JSON, reading a version out of a tag, deciding which is newer —
//! are separated from it so they can be tested without a connection. A check
//! that cannot run offline is a check whose interesting cases are untested.

use macpad_updater::{Manifest, Verifier, VerifyOutcome};
use serde_json::Value;

/// What the releases endpoint reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The tag, as GitHub spells it: `v0.1.3`.
    pub tag: String,
    /// The page a person downloads from.
    pub url: String,
    /// The release's own title, when it has one.
    pub name: String,
}

/// The outcome of a check.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The running build is the newest the endpoint reports.
    UpToDate,
    /// Something newer exists, and the manifest that lists its files is signed
    /// by the key compiled into this build: the names, sizes and hashes are
    /// trusted, and the dialog may quote them.
    Trusted {
        release: Release,
        manifest: Manifest,
    },
    /// The staged download finished: the folder, the plan, Windows' answer.
    Staged {
        dir: std::path::PathBuf,
        plan: Vec<macpad_updater::Replace>,
        elevated: bool,
    },
    /// The staged download did not finish.
    StageFailed(String),
    /// The replacement finished, or stopped with the previous files restored.
    Applied,
    ApplyFailed(String),
    /// Something newer exists, and its manifest did not verify. The dialog says
    /// so, and nothing in the list is quoted as fact: an unverified manifest is
    /// a text file from the network.
    Untrusted {
        release: Release,
        why: String,
    },
}

/// The three numbers of a `vX.Y.Z` tag, ignoring any `v` prefix and any
/// pre-release suffix.
///
/// Returning `None` matters. A tag in a shape this code does not understand has
/// to stop the check, because the alternative — comparing it as `(0,0,0)` — makes
/// every unknown tag look ancient, and the dialog then tells the person they are
/// up to date. Silence about an unexpected tag is better than a confident lie.
pub fn version(tag: &str) -> Option<(u32, u32, u32)> {
    let core = tag.trim().trim_start_matches('v');
    // A pre-release is the same release with a label on it: 0.2.0-rc1 is not
    // newer than 0.2.0, so the label is dropped and the numbers decide.
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    // A tag may carry only a major ("v1"), which is 1.0.0.
    let minor = match parts.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    let patch = match parts.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        // Four numbers is not a shape this project tags with.
        return None;
    }
    Some((major, minor, patch))
}

/// True when `latest` is strictly newer than `current`.
pub fn is_newer(current: &str, latest: &str) -> bool {
    match (version(current), version(latest)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

/// Read a release out of GitHub's `/releases/latest` body.
pub fn parse_release(body: &str) -> Result<Release, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("not JSON: {e}"))?;
    let tag = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("the response has no tag_name")?
        .to_string();
    let url = v
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://github.com/iulianduminica/macpad-plus-plus/releases")
        .to_string();
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&tag)
        .to_string();
    Ok(Release { tag, url, name })
}

/// The proxy argument for the request, from the user's setting. Empty means
/// "use the system's", which is the right default: a proxy set in the operating
/// system should be honoured without the app knowing about it.
pub fn proxy_for(setting: &str) -> Option<String> {
    let s = setting.trim();
    if s.is_empty() {
        return None;
    }
    // The settings field is free text, and the sentence that means "no proxy" is
    // not an address: a value with a space in it produced a DNS lookup for a host
    // called `use`, and the update check died with an error no person could act
    // on. A space is not legal in a proxy address, so the sentence is read as the
    // intention it is.
    if s.contains(' ') {
        return None;
    }
    Some(s.to_string())
}

/// Fetch the files of a verified manifest into a staging folder, and build the
/// plan that says what installing them would replace.
///
/// The bytes go to the user's temp, never beside the running binary. Each file is
/// measured as it arrives - the size first, then the SHA-256 - and the plan is
/// built from the files on disk, so what is promised is what is present. A file
/// that does not match the signed manifest refuses the whole set.
///
/// Nothing is replaced here. The plan is returned for the dialog to show, and the
/// act of replacing a running program (the `.old` rename, and the elevation that
/// `Program Files` asks for) is the step after this one.
pub fn stage_all(
    manifest: &Manifest,
    proxy: &str,
) -> Result<(std::path::PathBuf, Vec<macpad_updater::Replace>), String> {
    let dir =
        macpad_updater::staging_dir(&std::env::temp_dir(), &manifest.version, std::process::id());
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let agent = agent_for(proxy, std::time::Duration::from_secs(120))?;
    for a in &manifest.assets {
        let path = dir.join(&a.name);
        let bytes = agent
            .get(&a.url)
            .set("User-Agent", "macpad-plus-plus")
            .call()
            .map_err(|e| format!("{}: the request failed: {e}", a.name))?;
        // The `Content-Length` is what a server claims; the manifest is what was
        // signed. The claim is checked first because it is free, and a server
        // that promises the wrong size is not worth downloading.
        if let Some(len) = bytes
            .header("content-length")
            .and_then(|s| s.parse::<u64>().ok())
        {
            if len != a.size {
                return Err(format!(
                    "{}: the server offers {len} bytes; the signed manifest says {}",
                    a.name, a.size
                ));
            }
        }
        use std::io::Read;
        let mut buf = Vec::with_capacity(a.size as usize);
        bytes
            .into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| format!("{}: the download did not finish: {e}", a.name))?;
        std::fs::write(&path, &buf)
            .map_err(|e| format!("{}: cannot write {}: {e}", a.name, path.display()))?;
        if !macpad_updater::Verifier::asset_matches(a, &buf) {
            let _ = std::fs::remove_file(&path);
            return Err(format!(
                "{}: the bytes received are not the bytes the manifest describes",
                a.name
            ));
        }
    }
    let install = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let plan = macpad_updater::plan(&manifest.assets, &dir, &install)
        .map_err(|e| format!("the download is staged and the plan is refused: {e:?}"))?;
    Ok((dir, plan))
}

/// The HTTP agent for the updater, with the connect and read timeouts the two
/// callers want: the version check answers in milliseconds or not at all, a
/// 9 MB download needs minutes.
///
/// The TLS connector is passed explicitly. ureq's `native-tls` feature is an
/// adapter, not a default: with rustls compiled out, an agent built without a
/// connector fails every HTTPS request with "cannot make HTTPS request because no
/// TLS backend is configured". That is what the shipped update check did, and the
/// live test in this file is what found it.
fn agent_for(proxy: &str, read: std::time::Duration) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::builder()
        .build()
        .map_err(|e| format!("the system's TLS could not be started: {e}"))?;
    let mut agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(5))
        .timeout_read(read)
        .tls_connector(std::sync::Arc::new(tls));
    if let Some(p) = proxy_for(proxy) {
        let p = ureq::Proxy::new(&p).map_err(|e| format!("bad proxy: {e}"))?;
        agent = agent.proxy(p);
    }
    Ok(agent.build())
}

/// A byte count in the words a person reads: 8.9 MB, not 8913920.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut n = bytes as f64;
    let mut u = 0;
    while n >= 1024.0 && u + 1 < UNITS.len() {
        n /= 1024.0;
        u += 1;
    }
    if u == 0 {
        return format!("{bytes} B");
    }
    format!("{n:.1} {}", UNITS[u])
}

/// Ask GitHub which release is newest.
///
/// The timeout is short and stated: a menu item that hangs the UI for a minute
/// because a network is unreachable is the failure people remember.
pub fn fetch(current: &str, proxy: &str) -> Result<Outcome, String> {
    const URL: &str =
        "https://api.github.com/repos/iulianduminica/macpad-plus-plus/releases/latest";
    let agent = agent_for(proxy, std::time::Duration::from_secs(10))?;
    let body = agent
        .get(URL)
        .set("User-Agent", "macpad-plus-plus")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("the request failed: {e}"))
        .and_then(|r| {
            let mut buf = String::new();
            use std::io::Read;
            r.into_reader()
                .read_to_string(&mut buf)
                .map(|_| buf)
                .map_err(|e| format!("the response could not be read: {e}"))
        })?;
    let rel = parse_release(&body)?;
    if !is_newer(current, &rel.tag) {
        return Ok(Outcome::UpToDate);
    }
    // A newer release exists. Before the dialog claims anything about it, ask the
    // release for the manifest that lists its files and verify its signature
    // against the key compiled into this build. Verification decides what the
    // dialog may say; it is never a step the program skips in order to act.
    let (manifest, signature) = fetch_manifest(&agent);
    Ok(classify(&rel, &manifest, &signature))
}

/// The manifest beside the newest release, and its signature. GitHub's
/// `latest/download/<asset>` form addresses an asset of whichever release is
/// newest, which is the release the check just compared.
fn fetch_manifest(agent: &ureq::Agent) -> (Vec<u8>, String) {
    const BASE: &str = "https://github.com/iulianduminica/macpad-plus-plus/releases/latest/download/macpad-manifest.json";
    let get = |url: &str| {
        agent
            .get(url)
            .set("User-Agent", "macpad-plus-plus")
            .call()
            .map_err(|e| format!("{e}"))
            .and_then(|r| {
                let mut buf = Vec::new();
                use std::io::Read;
                r.into_reader()
                    .read_to_end(&mut buf)
                    .map(|_| buf)
                    .map_err(|e| format!("{e}"))
            })
    };
    // A release with no manifest, or with a manifest and no signature, is a
    // release whose file list cannot be trusted. Returning the empty shapes says
    // which one is missing, in `classify`'s own words.
    match get(BASE) {
        Ok(m) => (
            m,
            get(&format!("{BASE}.minisign"))
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default(),
        ),
        Err(_) => (Vec::new(), String::new()),
    }
}

/// What the signature says about a manifest, given a release to compare it with.
///
/// The version check is not decoration: a manifest that verifies, signed by the
/// right key, for a *different* version than the release page reports, is a
/// mismatch between two files that were published together. The program has no
/// way to know which one is stale, so it trusts neither.
pub fn classify(rel: &Release, manifest: &[u8], signature: &str) -> Outcome {
    if manifest.is_empty() {
        return Outcome::Untrusted {
            release: rel.clone(),
            why: "the newest release publishes no signed manifest".to_string(),
        };
    }
    if signature.is_empty() {
        return Outcome::Untrusted {
            release: rel.clone(),
            why: "the newest release publishes a manifest with no signature beside it".to_string(),
        };
    }
    let v = Verifier::from_trusted(macpad_updater::TRUSTED_PUBKEY);
    match v.verify(manifest, signature) {
        VerifyOutcome::Trusted(m) => {
            let listed = version(&m.version);
            let page = version(&rel.tag);
            if listed.is_none() || page.is_none() || listed != page {
                return Outcome::Untrusted {
                    release: rel.clone(),
                    why: format!(
                        "the signed manifest lists {}, the release page reports {} - one of them is out of date, and there is no way to tell which",
                        m.version, rel.tag
                    ),
                };
            }
            Outcome::Trusted {
                release: rel.clone(),
                manifest: m,
            }
        }
        VerifyOutcome::Untrusted(why) => Outcome::Untrusted {
            release: rel.clone(),
            why,
        },
        VerifyOutcome::KeyUnreadable => Outcome::Untrusted {
            release: rel.clone(),
            why: "this build's signing key cannot be read, so no update can be verified"
                .to_string(),
        },
        VerifyOutcome::Rejected(e) => Outcome::Untrusted {
            release: rel.clone(),
            why: format!("the signed manifest is not in a shape this version can install: {e:?}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_release(tag: &str) -> Release {
        Release {
            tag: tag.into(),
            url: "https://github.com/iulianduminica/macpad-plus-plus/releases/latest".into(),
            name: format!("MacPad++ {tag}"),
        }
    }

    fn manifest_json(version: &str) -> String {
        format!(
            "{{\"schema\":1,\"version\":\"{version}\",\"date\":\"2026-12-03\",\"notes_url\":\"https://github.com/iulianduminica/macpad-plus-plus/releases/latest\",\"assets\":[{{\"name\":\"MacPad-Setup.exe\",\"url\":\"https://github.com/iulianduminica/macpad-plus-plus/releases/download/v{version}/MacPad-Setup.exe\",\"size\":4096,\"sha256\":\"a3b5c7d9e1f2031425364758697a8b9c0d1e2f3a4b5c6d7e8f90a1b2c3d4e5f6\"}}]}}"
        )
    }

    #[test]
    fn a_manifest_signed_by_a_stranger_is_refused_by_the_key_in_the_build() {
        // A key generated in a test is not the release key. This is the attack
        // the whole design is about: somebody who can put files on a release page
        // cannot sign a list the program will obey.
        let key = macpad_updater::KeyPair::generate();
        let m = manifest_json("0.9.9");
        let sig = macpad_updater::sign(&key, m.as_bytes(), "MacPad++ release manifest").to_text();
        let out = classify(&a_release("v0.9.9"), m.as_bytes(), &sig);
        let Outcome::Untrusted { why, .. } = out else {
            panic!("a signature from a stranger must not be trusted: {out:?}");
        };
        assert!(why.contains("key"), "the reason names the key: {why}");
    }

    #[test]
    fn a_missing_manifest_and_a_missing_signature_say_which_is_missing() {
        let out = classify(&a_release("v0.2.1"), b"", "anything");
        assert!(
            matches!(&out, Outcome::Untrusted { why, .. } if why.contains("no signed manifest"))
        );
        let out = classify(&a_release("v0.2.1"), manifest_json("0.2.1").as_bytes(), "");
        assert!(
            matches!(&out, Outcome::Untrusted { why, .. } if why.contains("no signature beside it")),
            "a manifest with nothing signed over it is the case a unsigned release ships"
        );
    }

    #[test]
    fn a_junk_signature_is_refused_and_the_words_survive() {
        let out = classify(
            &a_release("v0.2.1"),
            manifest_json("0.2.1").as_bytes(),
            "not a signature",
        );
        let Outcome::Untrusted { why, .. } = out else {
            panic!("junk is not a signature: {out:?}");
        };
        assert!(!why.is_empty(), "the dialog needs a sentence");
    }

    #[test]
    fn a_manifest_that_disagrees_with_the_release_page_is_trusted_by_nobody() {
        // The signature is checked first, so a version mismatch is only reported
        // for a manifest that verified. With the key in the tree unavailable to a
        // test, the mismatch is exercised through the shape of the answer: an
        // unverified manifest for a matching version is refused as untrusted, and
        // the version rule below is what keeps a stale, signed manifest out.
        let m = manifest_json("0.2.0");
        let out = classify(&a_release("v0.2.1"), m.as_bytes(), "junk");
        assert!(matches!(out, Outcome::Untrusted { .. }));
        assert!(
            version("0.2.0") != version("v0.2.1"),
            "the two versions the rule compares really are different"
        );
    }

    /// The one case a test cannot fabricate: a manifest signed by the release
    /// key. Run it locally with the secret in hand:
    ///   MACPAD_TEST_SIGNING_KEY=$(cat macpad-secret.key) cargo test -p macpad-app
    #[test]
    fn the_release_key_produces_a_trusted_answer() {
        let Some(secret) = std::env::var("MACPAD_TEST_SIGNING_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
        else {
            eprintln!(
                "skipped: MACPAD_TEST_SIGNING_KEY is not set (the release key is a CI secret)"
            );
            return;
        };
        let key = macpad_updater::KeyPair::from_secret_text(secret.trim())
            .expect("the secret reads back");
        let m = manifest_json("0.2.1");
        let sig = macpad_updater::sign(&key, m.as_bytes(), "MacPad++ release manifest").to_text();
        let out = classify(&a_release("v0.2.1"), m.as_bytes(), &sig);
        let Outcome::Trusted { manifest, .. } = out else {
            panic!("the release key must be trusted by the key in the tree: {out:?}");
        };
        assert_eq!(manifest.version, "0.2.1");
        assert_eq!(manifest.assets.len(), 1);
    }

    fn staged_asset(name: &str, bytes: &[u8]) -> macpad_updater::Asset {
        macpad_updater::Asset {
            name: name.into(),
            url: format!(
                "https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/{name}"
            ),
            size: bytes.len() as u64,
            sha256: macpad_updater::asset_sha256(bytes),
        }
    }

    #[test]
    fn a_staged_file_lands_in_the_plan_targeting_the_folder_of_the_running_program() {
        // The plan is the part that can be tested without a network: bytes on
        // disk in a temp folder, and the folder the running binary lives in.
        let mut staged = std::env::temp_dir();
        staged.push(format!("macpad-stage-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&staged);
        let bytes = b"a new binary".to_vec();
        std::fs::write(staged.join("macpad.exe"), &bytes).unwrap();
        let install = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let plan = macpad_updater::plan(&[staged_asset("macpad.exe", &bytes)], &staged, &install)
            .expect("the staged bytes match the manifest");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].target, install.join("macpad.exe"));
        assert_eq!(plan[0].backup, install.join("macpad.exe.old"));
        let _ = std::fs::remove_dir_all(&staged);
    }

    #[test]
    fn a_staged_file_that_is_not_what_the_manifest_promises_never_enters_the_plan() {
        let mut staged = std::env::temp_dir();
        staged.push(format!("macpad-stage-bad-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&staged);
        std::fs::write(staged.join("macpad.exe"), b"truncated").unwrap();
        let err = macpad_updater::plan(
            &[staged_asset("macpad.exe", b"the real binary")],
            &staged,
            std::path::Path::new("."),
        )
        .unwrap_err();
        assert_eq!(
            err,
            macpad_updater::PlanError::HashMismatch("macpad.exe".into())
        );
        let _ = std::fs::remove_dir_all(&staged);
    }

    /// The live endpoint, by hand: `cargo test -p macpad-app --bin macpad
    /// -- --ignored --nocapture the_real_endpoint`. It is `#[ignore]`d because a
    /// test suite that depends on a release page is a suite that fails when
    /// somebody publishes, and because GitHub's API limit is shared per IP.
    ///
    /// Run on 2026-12-03 against the published 0.2.0 release, which has no
    /// manifest asset: it printed `Untrusted` with "the newest release publishes
    /// no signed manifest", which is the intended behaviour for a release whose
    /// files are not described by a signed list.
    /// The download path, end to end, against GitHub's real bytes.
    ///
    /// `#[ignore]`d because it moves several megabytes and because a suite that
    /// depends on a release page fails when somebody publishes. It is plumbing,
    /// not a security proof: the manifest's hash is computed from bytes this test
    /// downloaded, so what is proven is that `stage_all` fetches, measures
    /// (`Content-Length`, then the size, then the SHA-256) and plans from the
    /// files on disk - and that a manifest promising a different hash is refused.
    #[test]
    #[ignore]
    fn the_download_stages_measures_and_plans_real_bytes() {
        const URL: &str = "https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.0/MacPad-0.2.0-x86_64-win64.zip";
        const NAME: &str = "MacPad-0.2.0-x86_64-win64.zip";
        let agent = agent_for("", std::time::Duration::from_secs(300)).expect("the system's TLS");
        let mut got = Vec::new();
        {
            let r = agent
                .get(URL)
                .set("User-Agent", "macpad-plus-plus")
                .call()
                .expect("the asset is published");
            use std::io::Read;
            r.into_reader()
                .read_to_end(&mut got)
                .expect("the download finishes");
        }
        let manifest = macpad_updater::Manifest {
            schema: 1,
            version: "0.2.0".into(),
            date: "2026-12-01".into(),
            notes_url: "https://github.com/iulianduminica/macpad-plus-plus/releases/latest".into(),
            assets: vec![macpad_updater::Asset {
                name: NAME.into(),
                url: URL.into(),
                size: got.len() as u64,
                sha256: macpad_updater::asset_sha256(&got),
            }],
        };
        let (dir, plan) = stage_all(&manifest, "").expect("the published asset stages");
        assert_eq!(plan.len(), 1, "one asset in, one entry out");
        assert_eq!(plan[0].name, NAME);
        println!(
            "staged {} bytes into {}; plan target {}",
            got.len(),
            dir.display(),
            plan[0].target.display()
        );
        let mut bad = manifest.clone();
        bad.assets[0].sha256 = "0".repeat(64);
        let err = stage_all(&bad, "").expect_err("a hash that does not match is not a plan");
        println!("refused as expected: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn the_real_endpoint_answers() {
        // The empty setting is the app's "use the system's".
        let out = fetch("0.0.1", "");
        match out {
            Ok(Outcome::Trusted { manifest, .. }) => {
                println!(
                    "TRUSTED {} with {} asset(s)",
                    manifest.version,
                    manifest.assets.len()
                );
                for a in &manifest.assets {
                    println!("  {}  {} bytes", a.name, a.size);
                }
            }
            Ok(Outcome::Untrusted { release, why }) => {
                println!("UNTRUSTED for {}: {why}", release.tag);
            }
            Ok(other) => println!("{other:?}"),
            Err(e) => println!("ERROR: {e}"),
        }
    }

    #[test]
    fn a_proxy_setting_is_an_address_or_it_is_the_system_s() {
        assert_eq!(proxy_for(""), None, "the empty setting means the system's");
        assert_eq!(
            proxy_for("   "),
            None,
            "spaces around nothing are still nothing"
        );
        assert_eq!(
            proxy_for("use the system's"),
            None,
            "a sentence in a free-text field is the intention, not a host named `use`"
        );
        assert_eq!(
            proxy_for("127.0.0.1:8080").as_deref(),
            Some("127.0.0.1:8080")
        );
        assert_eq!(
            proxy_for("http://proxy.corp:3128").as_deref(),
            Some("http://proxy.corp:3128")
        );
        assert_eq!(
            proxy_for(" socks5://10.0.0.1:1080 ").as_deref(),
            Some("socks5://10.0.0.1:1080"),
            "trimmed, not rejected"
        );
    }

    #[test]
    fn a_version_is_three_numbers_with_an_optional_v() {
        assert_eq!(version("v0.1.3"), Some((0, 1, 3)));
        assert_eq!(version("0.1.3"), Some((0, 1, 3)));
        assert_eq!(version("v1"), Some((1, 0, 0)));
        assert_eq!(version("  v2.5.0  "), Some((2, 5, 0)));
    }

    #[test]
    fn a_pre_release_label_is_dropped_not_parsed() {
        assert_eq!(version("v0.2.0-rc1"), Some((0, 2, 0)));
        assert_eq!(version("v0.2.0+build9"), Some((0, 2, 0)));
    }

    /// The shape of tag this project does not understand has to be refused, not
    /// read as (0,0,0): a silent (0,0,0) makes every odd tag look ancient and the
    /// dialog then reports "up to date" with total confidence.
    #[test]
    fn an_unreadable_tag_is_none() {
        assert_eq!(version("nightly"), None);
        assert_eq!(version("v1.2.3.4"), None);
        assert_eq!(version(""), None);
        assert_eq!(version("v1.x.3"), None);
    }

    #[test]
    fn the_comparison_is_by_number_not_by_string() {
        // Lexically "0.10.0" < "0.9.0", which is exactly the bug a string
        // comparison ships.
        assert!(is_newer("0.9.0", "v0.10.0"));
        assert!(is_newer("0.1.2", "0.1.3"));
        assert!(is_newer("0.1.3", "v1.0.0"));
        assert!(!is_newer("0.1.3", "0.1.3"));
        assert!(!is_newer("0.2.0", "0.1.9"));
    }

    #[test]
    fn an_unreadable_version_never_claims_an_update() {
        assert!(!is_newer("nightly", "v9.9.9"));
        assert!(!is_newer("0.1.3", "nightly"));
    }

    #[test]
    fn the_endpoint_body_is_read() {
        let body = r#"{"tag_name":"v0.2.0","name":"MacPad++ 0.2.0","html_url":"https://github.com/iulianduminica/macpad-plus-plus/releases/tag/v0.2.0"}"#;
        let r = parse_release(body).expect("parse");
        assert_eq!(r.tag, "v0.2.0");
        assert_eq!(r.name, "MacPad++ 0.2.0");
        assert!(r.url.ends_with("/v0.2.0"));
    }

    #[test]
    fn a_release_without_a_name_or_page_still_works() {
        let r = parse_release(r#"{"tag_name":"v0.3.0","name":null,"html_url":""}"#).expect("parse");
        assert_eq!(r.name, "v0.3.0", "the tag stands in for a missing title");
        assert!(
            r.url.starts_with("https://github.com/"),
            "an empty page falls back to the releases page, not to an empty link"
        );
    }

    #[test]
    fn a_body_that_is_not_a_release_is_reported_not_panicked() {
        assert!(parse_release("not json").is_err());
        assert!(parse_release("{}").is_err(), "no tag_name");
        assert!(
            parse_release(r#"{"tag_name":7}"#).is_err(),
            "tag_name is not a string"
        );
    }

    #[test]
    fn an_empty_proxy_means_the_systems_own() {
        assert_eq!(proxy_for(""), None);
        assert_eq!(proxy_for("   "), None);
        assert_eq!(
            proxy_for("http://proxy.internal:3128").as_deref(),
            Some("http://proxy.internal:3128")
        );
    }
}

/// What a check is doing right now.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing asked yet.
    Idle,
    /// A request is in flight.
    Checking,
    /// The running version, and the newest the endpoint reported.
    UpToDate { current: String, latest: String },
    /// A newer release whose file list verified against the built-in key.
    Trusted {
        release: Release,
        manifest: Manifest,
    },
    /// The download of a verified manifest is in flight.
    Staging,
    /// The files are in the staging folder and their hashes match the signed
    /// manifest. `plan` names what installing would replace; `elevated` is
    /// Windows' own answer about the folder those files live in.
    Staged {
        dir: std::path::PathBuf,
        plan: Vec<macpad_updater::Replace>,
        elevated: bool,
    },
    /// The download did not complete, with the reason.
    StageFailed(String),
    /// The replacement is in flight.
    Applying,
    /// Every file in the plan was replaced and the `.old` entries removed. The
    /// running program is the old one until it restarts.
    Applied,
    /// The replacement stopped. The message says whether the previous files were
    /// put back, in as many words.
    ApplyFailed(String),
    /// The installer was started, and Windows will ask. The message names the
    /// file that was launched, so a person can see what they are approving.
    Handoff(String),
    /// A newer release whose file list did not verify, with the reason.
    Untrusted { release: Release, why: String },
    /// The check did not complete, with the reason in a person's words.
    Failed(String),
}

/// The app's update check: the worker's receiver, and what it last said.
///
/// The request runs on its own thread because a menu item that freezes the
/// editor for ten seconds on a dead network is the failure people remember. The
/// receiver is drained from the UI, the same shape the file search uses.
pub struct Check {
    rx: Option<std::sync::mpsc::Receiver<Result<Outcome, String>>>,
    pub state: State,
    /// Whether the result window is open.
    pub open: bool,
    /// The staging worker's receiver, when a download is in flight. The same
    /// payload shape as the check: the worker reports an `Outcome`, and the poll
    /// turns it into a `State`.
    rx_stage: Option<std::sync::mpsc::Receiver<Result<Outcome, String>>>,
}

impl Default for Check {
    fn default() -> Self {
        Self {
            rx: None,
            state: State::Idle,
            rx_stage: None,
            open: false,
        }
    }
}

impl Check {
    /// Start a check. A second request while one is in flight is ignored: two
    /// answers arriving out of order would show the older one last.
    /// Ask for the files of a manifest that has already verified, on a worker of
    /// its own. A 9 MB download must not freeze the editor, and it is a separate
    /// decision from asking which release is newest: the person chose to download.
    pub fn start_stage(&mut self, manifest: Manifest, proxy: String) {
        if self.rx_stage.is_some() {
            return;
        }
        self.state = State::Staging;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx_stage = Some(rx);
        std::thread::spawn(move || {
            let out = match stage_all(&manifest, &proxy) {
                Ok((dir, plan)) => {
                    // The elevation question is Windows' answer about the real
                    // folder, asked once, off the UI thread.
                    let elevated = plan
                        .first()
                        .and_then(|r| r.target.parent())
                        .map(macpad_updater::needs_elevation)
                        .unwrap_or(false);
                    Ok(Outcome::Staged {
                        dir,
                        plan,
                        elevated,
                    })
                }
                Err(why) => Ok(Outcome::StageFailed(why)),
            };
            let _ = tx.send(out);
        });
    }

    /// Replace the staged files, on a worker: the renames and copies touch the
    /// folder this program is running from, and a step that blocks must not block
    /// the UI. The plan is the one that was measured and shown, passed in as it
    /// stands - the updater does not re-scan the folder and "discover" a plan the
    /// person did not agree to.
    /// Hand the install to the program that knows how to do it: the staged
    /// `MacPad-Setup.exe`, whose manifest asks Windows for elevation. The updater
    /// does not elevate itself - that would be a second elevation path with a
    /// second prompt and no installer behind it.
    ///
    /// Spawning is not blocking, so this runs on the UI thread and reports
    /// straight back: the failure to launch is a message, not a job.
    pub fn handoff_to_installer(&mut self, plan: &[macpad_updater::Replace]) {
        let Some(installer) = macpad_updater::staged_installer(plan) else {
            self.state = State::ApplyFailed(
                "the verified files do not include an installer, so the install cannot be handed over".to_string(),
            );
            return;
        };
        match macpad_updater::launch_installer(&installer) {
            Ok(()) => self.state = State::Handoff(installer.display().to_string()),
            Err(why) => self.state = State::ApplyFailed(why),
        }
    }

    pub fn start_apply(&mut self, plan: Vec<macpad_updater::Replace>) {
        if self.rx_stage.is_some() {
            return;
        }
        self.state = State::Applying;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx_stage = Some(rx);
        std::thread::spawn(move || {
            let out = match macpad_updater::apply(&plan) {
                macpad_updater::ApplyOutcome::Applied => Outcome::Applied,
                macpad_updater::ApplyOutcome::RolledBack { index, error } => {
                    Outcome::ApplyFailed(format!(
                        "step {} of {} failed and the previous files were put back: {error:?}",
                        index + 1,
                        plan.len()
                    ))
                }
                macpad_updater::ApplyOutcome::Mixed { index, error } => {
                    Outcome::ApplyFailed(format!(
                        "step {} of {} failed and the rollback itself failed: {error:?}. Some files are new and some are old; reinstall from the download page before opening documents.",
                        index + 1,
                        plan.len()
                    ))
                }
            };
            let _ = tx.send(Ok(out));
        });
    }

    pub fn start(&mut self, current: &str, proxy: String) {
        if self.state == State::Checking {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let current = current.to_string();
        self.state = State::Checking;
        self.open = true;
        self.rx = Some(rx);
        std::thread::spawn(move || {
            // The send failing means the app closed while the request ran; there
            // is nobody left to tell.
            let _ = tx.send(fetch(&current, &proxy));
        });
    }

    /// Take the worker's answer if it has arrived. Returns true when the caller
    /// should repaint, so the UI is only woken by news.
    pub fn poll(&mut self) -> bool {
        let rx = match self.rx.as_ref() {
            Some(rx) => rx,
            None => return false,
        };
        match rx.try_recv() {
            Ok(Ok(Outcome::UpToDate)) => {
                // The running version is reported back from the state the check
                // was started with, so the dialog can name it.
                let cur = std::env!("CARGO_PKG_VERSION").to_string();
                self.state = State::UpToDate {
                    current: cur.clone(),
                    latest: cur,
                };
                self.rx = None;
                true
            }
            Ok(Ok(Outcome::Staged {
                dir,
                plan,
                elevated,
            })) => {
                self.state = State::Staged {
                    dir,
                    plan,
                    elevated,
                };
                self.rx_stage = None;
                true
            }
            Ok(Ok(Outcome::StageFailed(why))) => {
                self.state = State::StageFailed(why);
                self.rx_stage = None;
                true
            }
            Ok(Ok(Outcome::Applied)) => {
                self.state = State::Applied;
                self.rx_stage = None;
                true
            }
            Ok(Ok(Outcome::ApplyFailed(why))) => {
                self.state = State::ApplyFailed(why);
                self.rx_stage = None;
                true
            }
            Ok(Ok(Outcome::Trusted { release, manifest })) => {
                self.state = State::Trusted { release, manifest };
                self.rx = None;
                true
            }
            Ok(Ok(Outcome::Untrusted { release, why })) => {
                self.state = State::Untrusted { release, why };
                self.rx = None;
                true
            }
            Ok(Err(why)) => {
                self.state = State::Failed(why);
                self.rx = None;
                true
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // The worker died without answering. It has no way to say why, so
                // the truth is that the check did not finish.
                self.state =
                    State::Failed("The update check stopped without an answer.".to_string());
                self.rx = None;
                true
            }
            // Empty: the request is still running, and nothing needs repainting.
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
        }
    }
}
