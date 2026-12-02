//! Build script for Setup.
//!
//! Three jobs, all about what the user ends up with.
//!
//! The **embedded payload**. A setup exe that needs a folder beside it is not a
//! setup program; it is half a download. The tree is compressed into a zip at
//! build time and `include_bytes!`d into the binary. `MACPAD_PAYLOAD_DIR` names
//! The tree. zstd at level 19 (22 measures the same, and is slower): the payload is one 11.6 MB PE image, and\n//! deflate stops at 47% of raw. LZMA compresses better (36%) but the zip\n//! crate can only read LZMA, not write it, so it is not an option here.\n//!\n//! The tree. Without it an empty archive is written, so the crate stays
//! buildable with a plain `cargo build` and the installer says so at run time
//! rather than installing nothing.
//!
//! The **icon**. A setup exe with no icon resource shows the generic
//! application tile in Explorer, on the taskbar and in Add/Remove Programs,
//! which is what the user reported. `rc.exe` compiles a small script into a
//! `.res` and link.exe embeds it.
//!
//! The **elevation manifest**. Setup writes to Program Files, so it has to ask
//! for elevation at launch rather than discover it halfway through an install,
//! with a third of the files copied and a window saying "Access is denied".
//!
//! rustc embeds its own manifest fragment, which asks for `asInvoker`. Handing
//! link.exe a second fragment that says `requireAdministrator` is not an
//! override: the two merge, disagree on the `level` attribute, and fail with
//! `manifest authoring error c1010001` and `LNK1327`. The switch that changes
//! the value is `/MANIFESTUAC`, which edits the fragment rustc supplied.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=setup.manifest");
    println!("cargo:rerun-if-changed=setup.rc");
    println!("cargo:rerun-if-env-changed=PROFILE");
    // Without these, changing the variable does nothing: cargo reuses the
    // binary it already linked. That is what happened with MACPAD_NO_ELEVATION,
    // where the "invoker" build came out still asking for the administrator.
    println!("cargo:rerun-if-env-changed=MACPAD_NO_ELEVATION");
    println!("cargo:rerun-if-env-changed=MACPAD_PAYLOAD_DIR");

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());

    build_payload(&out_dir);

    let target = std::env::var("TARGET").unwrap_or_default();
    if !(target.contains("windows") && target.contains("msvc")) {
        return;
    }

    if let Some(res) = compile_resources(&manifest_dir, &out_dir) {
        // link.exe rejects `/RES:<path>` with LNK4044 in this toolchain. The
        // resource file is accepted as a bare positional input.
        println!("cargo:rustc-link-arg={}", res.display());
    }

    // Elevation is a property of the artifact that ships, not of every binary
    // this crate can produce. `cargo test` links the crate's own harness into a
    // binary that carries this manifest, and a non-elevated `cargo test` cannot
    // start it: the run dies with "test failed" before one test executes, and
    // the suite reports fewer binaries with no explanation. So the request is
    // applied to release builds, which is what a user runs.
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let level = if release && std::env::var("MACPAD_NO_ELEVATION").is_err() {
        "requireAdministrator"
    } else {
        "asInvoker"
    };
    // The value has to reach link.exe as one argument in the form
    // `level='x' uiAccess='false'`. Passing `/MANIFESTUAC:level="x"` left the
    // exe with no resource section at all, which mt.exe reports as "The
    // specified image file did not contain a resource section".
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTUAC:level='{level}' uiAccess='false'");
    // The DPI awareness, in a fragment that names no attribute the first one
    // does, so the merge has nothing to disagree about.
    println!(
        "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
        manifest_dir.join("setup.manifest").display()
    );
}

/// Compress the payload tree into `OUT_DIR/payload.zip`.
fn build_payload(out_dir: &Path) {
    let out = out_dir.join("payload.zip");
    let dir = std::env::var("MACPAD_PAYLOAD_DIR").unwrap_or_default();
    if dir.is_empty() || !Path::new(&dir).is_dir() {
        // An empty archive, not a missing file: include_bytes! has to resolve,
        // and the installer reports "no payload" at run time.
        let _ = std::fs::File::create(&out);
        println!("cargo:warning=no MACPAD_PAYLOAD_DIR, so Setup carries an empty payload");
        return;
    }
    let root = PathBuf::from(&dir);
    let file = match std::fs::File::create(&out) {
        Ok(f) => f,
        Err(e) => {
            println!("cargo:warning=cannot write payload.zip: {e}");
            return;
        }
    };
    let mut w = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Zstd)
        .compression_level(Some(19));
    let mut stack = vec![root.clone()];
    let mut added = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = match p.strip_prefix(&root) {
                Ok(r) => r.to_string_lossy().replace('\\', "/"),
                Err(_) => continue,
            };
            if w.start_file(rel.as_str(), opts).is_err() {
                println!("cargo:warning=cannot add {rel} to payload.zip");
                continue;
            }
            let Ok(mut src) = std::fs::File::open(&p) else {
                continue;
            };
            let mut buf = [0u8; 1 << 16];
            loop {
                match src.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if w.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            added += 1;
        }
    }
    let _ = w.finish();
    println!(
        "cargo:warning=payload.zip: {added} files, {} bytes",
        std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0)
    );
}

/// Compile `setup.rc` (the icon and the version info) into a `.res`.
///
/// `rc.exe` is not on PATH. It ships with the Windows SDK, so it is located
/// under the kit's versioned bin directories and the newest is used, for the
/// same reason the C++ build script picks the newest MSVC: a hard-coded version
/// breaks on the next SDK update.
fn compile_resources(manifest_dir: &Path, out_dir: &Path) -> Option<PathBuf> {
    let rc = find_rc()?;
    let rc_script = manifest_dir.join("setup.rc");
    if !rc_script.is_file() {
        return None;
    }
    let res = out_dir.join("setup.res");
    // Fill the template in. rc.exe's VERSIONINFO wants integer literals, so
    // doing it with /D macros is unreliable, and the icon path has to be
    // absolute now that the file being compiled lives in the build directory.
    let generated = out_dir.join("setup.generated.rc");
    let template = std::fs::read_to_string(&rc_script).ok()?;
    let icon = manifest_dir
        .join("..")
        .join("app")
        .join("images")
        .join("macpad.ico");
    let icon = icon.canonicalize().unwrap_or(icon).display().to_string();
    // rc reads a string literal, so each backslash has to be escaped.
    let icon = icon.replace('\\', "\\\\");
    let (vernum, verstr) = version_pieces();
    let filled = template
        .replace("@ICON@", &icon)
        .replace("@VERNUM@", &vernum)
        .replace("@VERSTR@", &verstr);
    if std::fs::write(&generated, filled).is_err() {
        return None;
    }
    // rc.exe needs the SDK's include directories. setup.rc includes winver.h
    // for the version block, and without the path rc fails with
    // "fatal error RC1015: cannot open include file 'winver.h'".
    let mut args: Vec<String> = vec![
        "/nologo".to_owned(),
        "/fo".to_owned(),
        res.display().to_string(),
    ];
    for inc in sdk_includes(&rc) {
        args.push("/I".to_owned());
        args.push(inc.display().to_string());
    }
    args.push(generated.display().to_string());
    let status = Command::new(&rc).args(&args).status().ok()?;
    if !status.success() || !res.is_file() {
        println!(
            "cargo:warning=rc.exe failed, so Setup ships with no icon. \
             The generic tile will appear in Explorer and Add/Remove Programs."
        );
        return None;
    }
    Some(res)
}

/// The version this build embeds in its file resources: the four numbers
/// VERSIONINFO wants, and the string Properties shows.
///
/// Derived from the package version on purpose. The numbers used to be typed
/// into `setup.rc`, where a hand-written `0.1.3.0` sat through three releases
/// while the crate said 0.1.6. The drift is invisible in a build log that
/// prints the number and compares it to nothing.
fn version_pieces() -> (String, String) {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_owned());
    let mut parts: Vec<&str> = version.split('.').collect();
    while parts.len() < 3 {
        parts.push("0");
    }
    // VERSIONINFO takes major, minor, build, private; the crate carries three
    // numbers, so the fourth is 0.
    (format!("{},{},{},0", parts[0], parts[1], parts[2]), version)
}

/// The include directories rc.exe needs, derived from where it was found.
///
/// `winver.h` lives in `um`, and it includes `winapifamily.h`, which lives in
/// `shared`. Passing only `um` gets past the first and dies on the second.
fn sdk_includes(rc: &Path) -> Vec<PathBuf> {
    let Some(bin_dir) = rc.parent() else {
        return Vec::new();
    };
    let Some(kits) = bin_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    else {
        return Vec::new();
    };
    let Some(ver) = bin_dir.parent().and_then(|p| p.file_name()) else {
        return Vec::new();
    };
    let ver = ver.to_string_lossy().into_owned();
    ["um", "shared", "winrt"]
        .iter()
        .map(|part| kits.join("Include").join(&ver).join(part))
        .filter(|p| p.is_dir())
        .collect()
}

fn find_rc() -> Option<PathBuf> {
    let roots = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ];
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(root) else {
            continue;
        };
        for e in rd.flatten() {
            let cand = e.path().join("x64").join("rc.exe");
            if cand.is_file() {
                found.push(cand);
            }
        }
    }
    found.sort();
    found.pop().or_else(|| {
        // Fall back to whatever is on PATH.
        let probe = Command::new("rc.exe").arg("/?").output();
        probe.ok().map(|_| PathBuf::from("rc.exe"))
    })
}
