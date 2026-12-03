//! `macpad-sign` - sign the release manifest CI just built.
//!
//! Reads the secret key from a file or from `MACPAD_SIGNING_KEY`, signs the
//! manifest bytes, and writes `<manifest>.minisign` next to it. CI runs this
//! after packaging and uploads the signature as an asset; the app verifies
//! against the public key compiled into it.
//!
//! Usage:
//!   macpad-sign --manifest <path> [--key <path> | env MACPAD_SIGNING_KEY]

use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(manifest) = value(&args, "--manifest") else {
        eprintln!("usage: macpad-sign --manifest <path> [--key <path>]");
        exit(2);
    };
    let bytes = std::fs::read(&manifest).unwrap_or_else(|e| {
        eprintln!("cannot read the manifest {manifest}: {e}");
        exit(1);
    });

    let secret = if let Some(path) = value(&args, "--key") {
        std::fs::read_to_string(&path).unwrap_or_else(|e| {
            eprintln!("cannot read the signing key {path}: {e}");
            exit(1);
        })
    } else {
        std::env::var("MACPAD_SIGNING_KEY").unwrap_or_else(|_| {
            eprintln!("no signing key: pass --key or set MACPAD_SIGNING_KEY");
            exit(1);
        })
    };
    let key = match macpad_updater::KeyPair::from_secret_text(secret.trim()) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("the signing key is not usable: {e}");
            exit(1);
        }
    };

    let signed = macpad_updater::sign(&key, &bytes, "MacPad++ release manifest");
    let out = format!("{manifest}.minisign");
    std::fs::write(&out, signed.to_text()).unwrap_or_else(|e| {
        eprintln!("cannot write {out}: {e}");
        exit(1);
    });
    println!("signed {manifest} -> {out}");
}

fn value(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}
