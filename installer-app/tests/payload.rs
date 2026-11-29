//! The payload archive inside Setup, checked without opening a window.
//!
//! The GUI cannot be driven in CI (the runner has no OpenGL adapter) and cannot
//! be screenshotted reliably on a desktop (an occluded GL surface captures as
//! black). What can be checked deterministically is the thing the window is for:
//! that the bytes embedded in this binary are a readable archive containing the
//! files an install needs, and that they decompress to the right sizes.

use std::io::Read;
use std::path::PathBuf;

/// The same bytes the installer reads.
const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

/// The files a MacPad++ install must contain.
const REQUIRED: [&str; 4] = ["macpad.exe", "LICENSE", "README.md", "localization/de.json"];

fn entries() -> Vec<(String, u64)> {
    let cur = std::io::Cursor::new(PAYLOAD);
    let mut zip = zip::ZipArchive::new(cur).expect("the embedded payload is not a readable zip");
    (0..zip.len())
        .map(|i| {
            let f = zip.by_index(i).expect("entry");
            (
                f.enclosed_name()
                    .expect("safe path")
                    .display()
                    .to_string()
                    .replace('\\', "/"),
                f.size(),
            )
        })
        .collect()
}

#[test]
fn the_archive_is_readable_and_complete() {
    if PAYLOAD.len() <= 4 {
        // Built without MACPAD_PAYLOAD_DIR: there is nothing to check, and
        // pretending otherwise would make a plain `cargo test` pass by doing
        // nothing at all. Say so.
        eprintln!("SKIP: this build carries no payload (MACPAD_PAYLOAD_DIR was unset)");
        return;
    }
    let list = entries();
    eprintln!(
        "payload: {} entries, archive {} bytes",
        list.len(),
        PAYLOAD.len()
    );
    for (name, size) in &list {
        eprintln!("  {name}  {size} bytes");
    }
    for want in REQUIRED {
        assert!(
            list.iter().any(|(n, _)| n == want),
            "the payload is missing {want}"
        );
    }
    assert!(
        list.iter()
            .any(|(n, s)| n == "macpad.exe" && *s > 1_000_000),
        "macpad.exe is implausibly small in the payload"
    );
}

#[test]
fn the_editor_decompresses_to_a_windows_image() {
    if PAYLOAD.len() <= 4 {
        eprintln!("SKIP: no payload in this build");
        return;
    }
    let cur = std::io::Cursor::new(PAYLOAD);
    let mut zip = zip::ZipArchive::new(cur).expect("readable zip");
    let mut f = zip
        .by_name("macpad.exe")
        .expect("macpad.exe is in the payload");
    let mut head = [0u8; 2];
    f.read_exact(&mut head).expect("read");
    // "MZ": the DOS header every Windows image starts with. If the archive were
    // corrupt, or the payload were built from the wrong tree, this is where it
    // shows.
    assert_eq!(&head, b"MZ", "the packaged editor is not a Windows image");
}

#[test]
fn no_entry_escapes_the_target_folder() {
    if PAYLOAD.len() <= 4 {
        eprintln!("SKIP: no payload in this build");
        return;
    }
    // enclosed_name() already rejects `..`, so a member that escapes would have
    // made entries() return None and this test would have panicked. Reaching
    // the end means every path is inside the target.
    for (name, _) in entries() {
        let p = PathBuf::from(&name);
        assert!(!p.is_absolute(), "{name} is an absolute path");
        assert!(
            !p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
            "{name} walks out of the target"
        );
    }
}
