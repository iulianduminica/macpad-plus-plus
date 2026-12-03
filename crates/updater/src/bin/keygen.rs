//! `macpad-keygen` - make the signing pair, once, by hand.
//!
//! The public half goes in the repository (`keys/macpad-minisign.pub`) and is
//! compiled into every build. The secret half goes into one GitHub Actions
//! secret. Losing the secret means no signed updates can be published; a leaked
//! secret means every installed copy must be told to distrust the old key, which
//! is why the key lives in one setting and one person's browser.
//!
//! Usage:
//!   macpad-keygen --pub <path> --secret <path>
//!
//! The secret is written to a file, never printed: a key that lands in a CI log
//! is a key on the release page.

use std::io::Write;
use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pub_path = value(&args, "--pub");
    let secret_path = value(&args, "--secret");
    let (Some(pub_path), Some(secret_path)) = (pub_path, secret_path) else {
        eprintln!("usage: macpad-keygen --pub <path> --secret <path>");
        exit(2);
    };

    let key = macpad_updater::KeyPair::generate();
    write(&pub_path, key.public_text().as_bytes(), "public key");
    write(&secret_path, key.secret_text().as_bytes(), "secret key");

    // The public key file is 57 base64 characters plus a newline: 42 bytes, the
    // key id and the Ed25519 key. Printed so the operator can confirm the file
    // they are about to commit is the one this run produced.
    println!(
        "public key file: {pub_path} ({} bytes)",
        key.public_text().len() + 1
    );
    println!("secret key file: {secret_path} - keep it out of the repository");
    println!("fingerprint (key id): {}", hex(&key.keynum));
}

fn value(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn write(path: &str, bytes: &[u8], what: &str) {
    let mut f = std::fs::File::create(path).unwrap_or_else(|e| {
        eprintln!("cannot write the {what} file {path}: {e}");
        exit(1);
    });
    f.write_all(bytes).unwrap();
    f.write_all(b"\n").unwrap();
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join("")
}
