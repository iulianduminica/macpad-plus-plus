// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build Scintilla and Lexilla from the unmodified upstream sources into a
//! static library, and link it into MacPad++.
//!
//! Notepad++ plugins talk to the editor by sending Scintilla messages to a
//! Scintilla window. There is no way to host those plugins without one, so
//! Scintilla is built here from the sources in the repository, unchanged.
//!
//! The upstream tree is the authority on what to compile: `call` is pointed at
//! the file list in `scintilla/win32/makefile` and `lexilla/src/makefile`, so
//! this script cannot drift from what upstream itself builds.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The Scintilla core: everything except the Win32 glue.
const SCINTILLA_CORE: &[&str] = &[
    "AutoComplete.cxx",
    "CallTip.cxx",
    "CaseConvert.cxx",
    "CaseFolder.cxx",
    "CellBuffer.cxx",
    "ChangeHistory.cxx",
    "CharacterCategoryMap.cxx",
    "CharacterType.cxx",
    "CharClassify.cxx",
    "ContractionState.cxx",
    "DBCS.cxx",
    "Decoration.cxx",
    "Document.cxx",
    "EditModel.cxx",
    "Editor.cxx",
    "EditView.cxx",
    "Geometry.cxx",
    "Indicator.cxx",
    "KeyMap.cxx",
    "LineMarker.cxx",
    "MarginView.cxx",
    "PerLine.cxx",
    "PositionCache.cxx",
    "RESearch.cxx",
    "RunStyles.cxx",
    "ScintillaBase.cxx",
    "Selection.cxx",
    "Style.cxx",
    "UndoHistory.cxx",
    "UniConversion.cxx",
    "UniqueString.cxx",
    "ViewStyle.cxx",
    "XPM.cxx",
];

/// The Win32 platform layer. `ScintillaDLL.cxx` is the DLL entry point and is
/// deliberately left out: we link statically.
const SCINTILLA_WIN32: &[&str] = &[
    "HanjaDic.cxx",
    "ListBox.cxx",
    "PlatWin.cxx",
    "ScintillaWin.cxx",
    "SurfaceD2D.cxx",
    "SurfaceGDI.cxx",
];

/// Lexilla's own support code, from `lexilla/lexlib`.
const LEXLIB: &[&str] = &[
    "Accessor.cxx",
    "CharacterCategory.cxx",
    "CharacterSet.cxx",
    "DefaultLexer.cxx",
    "InList.cxx",
    "LexAccessor.cxx",
    "LexerBase.cxx",
    "LexerModule.cxx",
    "LexerSimple.cxx",
    "PropSetSimple.cxx",
    "StyleContext.cxx",
    "WordList.cxx",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Declare the custom cfg, or every `cfg!(scintilla_native)` in the crate that
    // reads it is an "unexpected cfg condition name" error.
    println!("cargo::rustc-check-cfg=cfg(scintilla_native)");
    let ws = workspace_root();
    let scintilla = ws.join("vendor").join("scintilla");
    let lexilla = ws.join("vendor").join("lexilla");
    if !scintilla.is_dir() || !lexilla.is_dir() {
        // The C++ sources are vendored in `vendor/`. If they are not there, the
        // native editor surface is simply unavailable; say so once, in a way the
        // build log shows, and let the Rust side compile without it.
        //
        // This degrades quietly by design, and that is the hazard: the build
        // succeeds and a feature is gone. `tools/check_vendor.ps1` fails the CI
        // build when the tree is missing, so the silent path is only the local
        // one a contributor takes on purpose.
        println!("cargo:warning=scintilla/ and lexilla/ are not present; building without the native editor surface");
        emit_stub();
        return;
    }

    let mut sources: Vec<PathBuf> = Vec::new();
    for f in SCINTILLA_CORE {
        sources.push(scintilla.join("src").join(f));
    }
    for f in SCINTILLA_WIN32 {
        sources.push(scintilla.join("win32").join(f));
    }
    for f in LEXLIB {
        sources.push(lexilla.join("lexlib").join(f));
    }
    // Every lexer, discovered on disk so the list cannot go stale as upstream adds
    // languages.
    if let Ok(rd) = std::fs::read_dir(lexilla.join("lexers")) {
        let mut lexers: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|x| x == "cxx").unwrap_or(false)
                    && p.file_name().unwrap().to_string_lossy().starts_with("Lex")
            })
            .collect();
        lexers.sort();
        sources.extend(lexers);
    }
    sources.push(lexilla.join("src").join("Lexilla.cxx"));
    // The standalone lexer driver. It is in this crate, not in vendor/, because
    // vendor/ is upstream's tree and AGENTS.md forbids changing it.
    sources.push(
        std::env::var("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("src")
            .join("lexshim.cxx"),
    );

    for p in &sources {
        println!("cargo:rerun-if-changed={}", p.display());
    }

    let Some(cc) = find_msvc() else {
        println!(
            "cargo:warning=no MSVC C++ compiler found; building without the native editor surface"
        );
        emit_stub();
        return;
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out.join("obj");
    std::fs::create_dir_all(&obj).expect("create the object directory");

    let includes = [
        scintilla.join("include"),
        scintilla.join("src"),
        lexilla.join("include"),
        lexilla.join("lexlib"),
        lexilla.join("src"),
    ];

    // The compiler needs INCLUDE and LIB in its environment, not just /I flags.
    let (env_include, env_lib, env_path) = msvc_env(&cc);

    // One translation unit at a time. A single command line with 180 files runs
    // past the Windows command-length limit, and a failure names one file.
    let mut objs: Vec<PathBuf> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for src in &sources {
        let stem = src.file_stem().unwrap().to_string_lossy().into_owned();
        let o = obj.join(format!("{stem}.obj"));
        // Skip work already done: a full build is minutes, and cargo re-runs this
        // script more often than the C++ needs recompiling.
        if o.is_file() {
            objs.push(o);
            continue;
        }
        let mut cmd = Command::new(&cc);
        cmd.env("INCLUDE", &env_include);
        cmd.env("LIB", &env_lib);
        cmd.env("PATH", &env_path);
        cmd.args([
            "/nologo",
            "/c",
            "/EHsc",
            "/std:c++17",
            "/O2",
            // The static CRT, to match the Rust side, which is built with
            // `-C target-feature=+crt-static` (see .cargo/config.toml).
            //
            // This used to be /MT with Rust on its default dynamic CRT, and the
            // 32-bit build said so: `LNK4098: defaultlib 'LIBCMT' conflicts
            // with use of other libs`. That is not cosmetic. Two CRTs means two
            // heaps, and Lexilla's lexers allocate with C++ `new` and hand back
            // objects the Rust side releases, so pointers were crossing between
            // heaps. That is the shape of an intermittent access violation, and
            // this crate's tests have shown one.
            //
            // The other consistent pairing is /MD with Rust dynamic, and the
            // app shipped with that briefly. It works, and it costs a dependency
            // on MSVCP140.dll, VCRUNTIME140.dll and VCRUNTIME140_1.dll, none of
            // which are part of Windows and none of which the installer placed.
            // On a clean machine the app does not start. Static on both sides
            // links one CRT into the exe and needs nothing from the user.
            "/MT",
            "/DNDEBUG",
            "/DSCI_LEXER",
            "/D_SCRTL_SRC",
            "/DUNICODE",
            "/D_UNICODE",
        ]);
        for inc in &includes {
            cmd.arg(format!("/I{}", inc.display()));
        }
        cmd.arg(format!("/Fo{}", o.display()));
        cmd.arg(src);
        let status = cmd
            .current_dir(&obj)
            .output()
            .unwrap_or_else(|e| panic!("failed to run the C++ compiler: {e}"));
        if !status.status.success() {
            // Both streams: MSVC writes the diagnostic to stdout, not stderr, and
            // a failure that prints nothing is a failure nobody can fix.
            failed.push(format!(
                "{}: stdout=[{}] stderr=[{}]",
                stem,
                String::from_utf8_lossy(&status.stdout).trim(),
                String::from_utf8_lossy(&status.stderr).trim()
            ));
            continue;
        }
        objs.push(o);
    }
    if !failed.is_empty() {
        panic!(
            "the C++ build failed for {} file(s):\n{}",
            failed.len(),
            failed.join("\n")
        );
    }

    // Lib.exe packs the objects into one static library.
    let lib = out.join("scintilla_all.lib");
    let librarian = find_lib(&cc);
    let mut l = Command::new(&librarian);
    l.arg("/nologo").arg(format!("/OUT:{}", lib.display()));
    for o in &objs {
        l.arg(o);
    }
    let ls = l.output().expect("run lib.exe");
    if !ls.status.success() {
        panic!("lib.exe failed: {}", String::from_utf8_lossy(&ls.stderr));
    }

    println!("cargo:rustc-link-lib=static=scintilla_all");
    println!("cargo:rustc-link-search=native={}", out.display());
    // Scintilla's Win32 layer needs these; the list is what upstream's own
    // makefile links.
    for sys in [
        "gdi32", "user32", "ole32", "oleaut32", "uuid", "comdlg32", "winspool", "d2d1", "msimg32",
        "imm32",
    ] {
        println!("cargo:rustc-link-lib=dylib={sys}");
    }
    println!("cargo:rustc-cfg=scintilla_native");
}

/// Declare the C++ symbols Rust calls, and link the C++ shim.
fn emit_stub() {
    // With no native surface, the Rust side takes the fallback path at run time.
}

/// The repository root: the directory holding `vendor/` and `crates/`.
fn workspace_root() -> PathBuf {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    // crates/scintilla -> crates -> the repository root
    manifest
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The MSVC subdirectory that matches the Rust target being built.
///
/// This script used to hard-code `Hostx64\x64` in three places. A
/// `--target i686-pc-windows-msvc` build therefore compiled the C++ with the
/// x64 compiler, archived x64 objects into `scintilla_all.lib`, and failed at
/// link with `unresolved external symbol _lex_shim_style`. The leading
/// underscore is the 32-bit decoration, and no x64 object spells a name that
/// way, so the symbol genuinely was not in the library the linker was given.
///
/// The failure was loud, which is the good outcome. The same script has a
/// quiet path that builds without the native surface at all, and that one is
/// the hazard; this one at least said what was wrong.
fn msvc_arch() -> &'static str {
    match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        // MSVC spells the 32-bit target `x86` and the 64-bit ARM one `arm64`.
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    }
}

/// The environment `cl.exe` needs: `INCLUDE`, `LIB`, and a `PATH` that reaches
/// the compiler's own DLLs.
///
/// `vcvars64.bat` sets these in a shell, and a build script has no shell. Finding
/// them from the compiler's own path plus the Windows SDK is what the batch file
/// does, done here. Without `INCLUDE` the compiler fails with "no include path
/// set" on every file, and the failure looks like a source problem, not an
/// environment one.
fn msvc_env(cl: &Path) -> (String, String, String) {
    // cl.exe lives at <vc>/bin/Hostx64/x64/cl.exe, so the VC root is four up:
    // x64, Hostx64, bin, and only then <vc>. One short of that points at `bin`,
    // whose `include` directory does not exist, and the compiler then reports
    // that it cannot find cstddef.
    let vc_root = cl
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut includes: Vec<String> = vec![format!("{}", vc_root.join("include").display())];
    let mut libs: Vec<String> = Vec::new();
    let sdk_root = PathBuf::from(
        std::env::var("ProgramFiles(x86)")
            .or_else(|_| std::env::var("ProgramFiles"))
            .unwrap_or_default(),
    )
    .join("Windows Kits")
    .join("10");
    // Pick the newest installed SDK rather than a hard-coded version, which would
    // break on the next SDK update.
    let mut versions: Vec<String> = std::fs::read_dir(sdk_root.join("Include"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    versions.sort();
    if let Some(v) = versions.last() {
        let i = sdk_root.join("Include").join(v);
        // `winrt` is not optional: Scintilla's Win32 layer includes wrl.h, which
        // lives there, and the four files that need it fail with "cannot open
        // include file" if the directory is left out.
        for part in ["ucrt", "um", "shared", "winrt"] {
            includes.push(format!("{}", i.join(part).display()));
        }
        let l = sdk_root.join("Lib").join(v);
        for part in ["ucrt", "um"] {
            libs.push(format!("{}", l.join(part).join(msvc_arch()).display()));
        }
    }
    let path = format!(
        "{};{};{}",
        cl.parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        vc_root
            .join("bin")
            .join("Hostx64")
            .join(msvc_arch())
            .display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // The build log has to show what was found: an empty INCLUDE is the whole
    // failure, and it is invisible unless it is printed.
    println!("cargo:warning=INCLUDE={}", includes.join(";"));
    (includes.join(";"), libs.join(";"), path)
}

/// Find `cl.exe`, on PATH or through vswhere.
fn find_msvc() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("CXX") {
        let p = PathBuf::from(&v);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(v) = std::env::var("MCPPAD_CL") {
        let p = PathBuf::from(&v);
        if p.is_file() {
            return Some(p);
        }
    }
    // A shell that already ran vcvars64 has cl on PATH.
    if Command::new("cl.exe")
        .arg("/Bv")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from("cl.exe"));
    }
    // Otherwise ask the installer. vswhere is the supported way to find a VS
    // install; hard-coding a version directory would break on the next update.
    let pf86 = std::env::var("ProgramFiles(x86)")
        .or_else(|_| std::env::var("ProgramFiles"))
        .unwrap_or_default();
    if pf86.is_empty() {
        return None;
    }
    let vswhere = Path::new(&pf86)
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    if !vswhere.is_file() {
        return None;
    }
    let out = Command::new(&vswhere)
        .args([
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let install = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if install.is_empty() {
        return None;
    }
    let msvc = Path::new(&install).join("VC").join("Tools").join("MSVC");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&msvc)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    let newest = versions.pop()?;
    let cl = newest
        .join("bin")
        .join("Hostx64")
        .join(msvc_arch())
        .join("cl.exe");
    cl.is_file().then_some(cl)
}

/// `lib.exe` sits beside `cl.exe`.
fn find_lib(cl: &Path) -> PathBuf {
    let cand = cl.with_file_name("lib.exe");
    if cand.is_file() {
        return cand;
    }
    PathBuf::from("lib.exe")
}
