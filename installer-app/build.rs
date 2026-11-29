//! Build script for Setup.
//!
//! The one job is the Windows manifest: Setup writes to Program Files, so it
//! has to ask for elevation at launch rather than discover it halfway through
//! an install, with a third of the files copied and a window saying "Access is
//! denied".
//!
//! rustc embeds its own manifest fragment, which asks for `asInvoker`. Handing
//! link.exe a second fragment that says `requireAdministrator` is not an
//! override; the two are merged and a disagreement on the `level` attribute is
//! `manifest authoring error c1010001` and `LNK1327`. The switch that changes
//! the value is `/MANIFESTUAC`, which edits the fragment rustc supplied.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=PROFILE");
    // Without this, setting MACPAD_NO_ELEVATION does nothing: cargo reuses the
    // binary it already linked, and the "invoker" build comes out still asking
    // for the administrator. That is what happened the first time.
    println!("cargo:rerun-if-env-changed=MACPAD_NO_ELEVATION");

    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") && target.contains("msvc") {
        // The value has to reach link.exe as one argument, in the form
        // `level='x' uiAccess='false'`. Passing `/MANIFESTUAC:level="x"` left
        // the exe with no resource section at all: link.exe took the flag,
        // found nothing valid in it, and embedded no manifest. mt.exe then
        // reports "The specified image file did not contain a resource
        // section", which is the check that caught it.
        // Elevation is a property of the artifact that ships, not of every
        // binary this crate can produce. `cargo test` links the crate's own
        // test harness into a binary that carries this manifest, and a
        // non-elevated `cargo test` cannot start it: the run dies with
        // "test failed" before a single test executes, and the suite reports
        // fewer binaries with no explanation. So the request is applied to
        // release builds, which is what a user runs, and not to debug ones,
        // which is what a developer and a test harness run.
        let release = std::env::var("PROFILE").as_deref() == Ok("release");
        let level = if release && std::env::var("MACPAD_NO_ELEVATION").is_err() {
            "requireAdministrator"
        } else {
            "asInvoker"
        };
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTUAC:level='{level}' uiAccess='false'");
        // The DPI awareness, in a second fragment that names no attribute the
        // first one does, so the merge has nothing to disagree about.
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("setup.manifest");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        println!("cargo:rerun-if-changed=setup.manifest");
    }
}
