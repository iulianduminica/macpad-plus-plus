//! `macpad-check` - the updater's own acceptance test, run against a real pair.
//!
//! Verifies a manifest and its signature using the public key compiled into this
//! build, and prints which of the three checks failed. CI runs it on the
//! manifest it has just signed: if a release's signature does not verify against
//! the key in the tree, the release is not published.
//!
//! Usage:
//!   macpad-check --manifest <path> --signature <path> [--sha256 <hex> --file <path>]

use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(manifest_path), Some(sig_path)) =
        (value(&args, "--manifest"), value(&args, "--signature"))
    else {
        eprintln!(
            "usage: macpad-check --manifest <path> --signature <path> [--file <path> --sha256 <hex>]"
        );
        exit(2);
    };
    let manifest = std::fs::read(&manifest_path).unwrap_or_else(|e| {
        eprintln!("cannot read {manifest_path}: {e}");
        exit(1);
    });
    let signature = std::fs::read_to_string(&sig_path).unwrap_or_else(|e| {
        eprintln!("cannot read {sig_path}: {e}");
        exit(1);
    });

    let v = macpad_updater::Verifier::from_trusted(macpad_updater::TRUSTED_PUBKEY);
    match v.verify(&manifest, &signature) {
        macpad_updater::VerifyOutcome::Trusted(m) => {
            println!(
                "TRUSTED: version {} with {} asset(s)",
                m.version,
                m.assets.len()
            );
            for a in &m.assets {
                println!("  {}  {} bytes  {}", a.name, a.size, a.sha256);
            }
            if let (Some(file), Some(want)) = (value(&args, "--file"), value(&args, "--sha256")) {
                let bytes = std::fs::read(&file).unwrap_or_else(|e| {
                    eprintln!("cannot read {file}: {e}");
                    exit(1);
                });
                let got = macpad_updater::asset_sha256(&bytes);
                if got == want && !want.is_empty() {
                    println!("  file {file}: sha256 matches");
                } else {
                    println!("  file {file}: sha256 {got}, manifest says {want}");
                    exit(1);
                }
            }
        }
        macpad_updater::VerifyOutcome::Untrusted(why) => {
            println!("UNTRUSTED: {why}");
            exit(1);
        }
        macpad_updater::VerifyOutcome::KeyUnreadable => {
            println!("KEY UNREADABLE: this build cannot verify any update");
            exit(1);
        }
        macpad_updater::VerifyOutcome::Rejected(e) => {
            println!("REJECTED manifest: {e:?}");
            exit(1);
        }
    }
}

fn value(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}
