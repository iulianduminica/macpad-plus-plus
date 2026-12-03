//! The updater's act, on the command line: verify, plan, apply.
//!
//! This is the same chain the editor runs, in the same order, refusing for the
//! same reasons. It exists as a binary for two purposes: an operator can update a
//! portable install from a script, and the end-to-end path - a manifest signed by
//! the release key, files measured on disk, files replaced, `.old` entries
//! removed - can be demonstrated on real bytes rather than only asserted in a
//! unit test.
//!
//! What it deliberately does not do:
//!
//!   - It does not download. Downloading is the app's job, next to the person
//!     watching a progress bar; a CLI that fetches and installs in one breath
//!     hides the half-second where a refusal is most useful.
//!   - It does not elevate. If the install folder is not writable, the plan says
//!     so and the program stops there: the handoff belongs to `MacPad-Setup.exe`,
//!     whose manifest asks Windows once, not to a tool that escalates itself.
//!   - It does not apply anything without `--apply`. Without it the plan is
//!     printed and the exit code is 0, which is what makes a rehearsal safe.
//!
//! The order is not decoration. The signature is checked over the manifest bytes
//! before the manifest is parsed at all, the staged files are measured against the
//! manifest before any target is touched, and elevation is decided last, because
//! the answer is a refusal and a refusal should come after the person has seen the
//! plan it applies to.

use std::path::{Path, PathBuf};

use macpad_updater::{
    ApplyOutcome, PlanError, VerifyOutcome, apply, describe, needs_elevation, plan,
    staged_installer,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "usage: macpad-apply --manifest <file> --signature <file> --staged <dir> \
             --install <dir> [--apply]"
        );
        return;
    }
    let manifest = need(&args, "--manifest");
    let signature = need(&args, "--signature");
    let staged = need(&args, "--staged");
    let install = need(&args, "--install");
    let do_apply = args.iter().any(|a| a == "--apply");

    let mbytes = read(&manifest);
    let sig = read_to_string(&signature);

    // 1. The signature, over the manifest's bytes, against the key compiled into
    //    this build. Nothing below runs on an untrusted manifest.
    let verifier = macpad_updater::Verifier::from_trusted(macpad_updater::TRUSTED_PUBKEY);
    let m = match verifier.verify(&mbytes, &sig) {
        VerifyOutcome::Trusted(m) => m,
        VerifyOutcome::Untrusted(why) => die(&format!("UNTRUSTED: {why}")),
        VerifyOutcome::KeyUnreadable => {
            die("REFUSED: the trusted key compiled into this build cannot be read")
        }
        VerifyOutcome::Rejected(why) => {
            die(&format!("REFUSED: the manifest is not acceptable: {why:?}"))
        }
    };
    println!(
        "manifest: version {} with {} asset(s)",
        m.version,
        m.assets.len()
    );

    // 2. The staged bytes are measured against the manifest, one by one, and the
    //    set is refused as a whole if any one of them is not what it claims.
    let staged_dir = PathBuf::from(&staged);
    for a in &m.assets {
        let p = staged_dir.join(&a.name);
        match std::fs::read(&p) {
            Ok(bytes) if macpad_updater::Verifier::asset_matches(a, &bytes) => {
                println!("  staged    {:<42} verified ({} B)", a.name, bytes.len());
            }
            Ok(bytes) => die(&format!(
                "REFUSED: {}: the staged bytes ({} B) are not the bytes the manifest describes",
                a.name,
                bytes.len()
            )),
            Err(e) => die(&format!(
                "REFUSED: {}: the staged file is not readable ({e})",
                a.name
            )),
        }
    }

    let install_dir = PathBuf::from(&install);
    let plan = match plan(&m.assets, &staged_dir, &install_dir) {
        Ok(p) => p,
        Err(PlanError::MissingStaged(n)) => die(&format!("the staged file {n} is missing")),
        Err(PlanError::HashMismatch(n)) => {
            die(&format!("the staged file {n} does not match the manifest"))
        }
        Err(PlanError::UnsafeName(n)) => die(&format!("the manifest names an unsafe file: {n}")),
        Err(PlanError::EmptyInstallDir) => die("the install folder is empty"),
    };

    // 3. The plan, in the words the app shows, before anything is decided about
    //    acting on it.
    let elevated = needs_elevation(&install_dir);
    for line in describe(&plan, elevated) {
        println!("  plan      {line}");
    }
    println!(
        "install folder {} - writable by this process: {}",
        install_dir.display(),
        if elevated {
            "no (elevation needed)"
        } else {
            "yes"
        }
    );
    if let Some(i) = staged_installer(&plan) {
        println!("  installer staged at {}", i.display());
    }

    if !do_apply {
        println!("rehearsal only: pass --apply to replace the files");
        return;
    }
    if elevated {
        die(
            "REFUSED: this install folder cannot be written by this process; run MacPad-Setup.exe from the release",
        );
    }
    match apply(&plan) {
        ApplyOutcome::Applied => {
            println!("APPLIED: {} file(s) replaced", plan.len());
            std::process::exit(0);
        }
        ApplyOutcome::RolledBack { index, error } => {
            println!(
                "ROLLED BACK at entry {index}: {error:?} - the previous files are back in place"
            );
            std::process::exit(1);
        }
        ApplyOutcome::Mixed { index, error } => {
            println!(
                "MIXED at entry {index}: {error:?} - some files are new and some are old; reinstall from the download page before opening documents"
            );
            std::process::exit(1);
        }
    }
}

fn read(path: &str) -> Vec<u8> {
    match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => die(&format!("cannot read {path}: {e}")),
    }
}

fn read_to_string(path: &str) -> String {
    match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => die(&format!("cannot read {path}: {e}")),
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).cloned()
}

fn need(args: &[String], name: &str) -> String {
    match arg(args, name) {
        Some(v) => v,
        None => die(&format!("{name} is required (see --help)")),
    }
}

fn die(msg: &str) -> ! {
    let _ = msg;
    eprintln!("{}", Path::new(msg).display());
    std::process::exit(1)
}
