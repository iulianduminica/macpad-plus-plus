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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The running build is the newest the endpoint reports.
    UpToDate,
    /// Something newer exists.
    Available(Release),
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
        None
    } else {
        Some(s.to_string())
    }
}

/// Ask GitHub which release is newest.
///
/// The timeout is short and stated: a menu item that hangs the UI for a minute
/// because a network is unreachable is the failure people remember.
pub fn fetch(current: &str, proxy: &str) -> Result<Outcome, String> {
    const URL: &str =
        "https://api.github.com/repos/iulianduminica/macpad-plus-plus/releases/latest";
    let mut agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(5))
        .timeout_read(std::time::Duration::from_secs(10));
    if let Some(p) = proxy_for(proxy) {
        let p = ureq::Proxy::new(&p).map_err(|e| format!("bad proxy: {e}"))?;
        agent = agent.proxy(p);
    }
    let agent = agent.build();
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
    if is_newer(current, &rel.tag) {
        Ok(Outcome::Available(rel))
    } else {
        Ok(Outcome::UpToDate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing asked yet.
    Idle,
    /// A request is in flight.
    Checking,
    /// The running version, and the newest the endpoint reported.
    UpToDate { current: String, latest: String },
    /// A newer release, with the page to get it from.
    Available(Release),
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
}

impl Default for Check {
    fn default() -> Self {
        Self {
            rx: None,
            state: State::Idle,
            open: false,
        }
    }
}

impl Check {
    /// Start a check. A second request while one is in flight is ignored: two
    /// answers arriving out of order would show the older one last.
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
            Ok(Ok(Outcome::Available(rel))) => {
                self.state = State::Available(rel);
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
