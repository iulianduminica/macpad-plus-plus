// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Generate the style-number table from Lexilla's own `SciLexer.h`.
//!
//! Lexilla reports a style as a number, and the numbers are per-lexer: style 6 is
//! a comment in one language and an operator in another. The header Scintilla
//! ships defines them all by name - `#define SCE_TOML_COMMENT 1` - and Lexilla's
//! own build scripts generate that header, so it is the contract, not a document
//! that may have drifted.
//!
//! Reading it at build time beats the obvious alternative of hand-copying numbers
//! into Rust: a hand-copied table is wrong in ways nothing notices, and a style
//! number that means "operator" where the table says "comment" colours the file
//! wrongly with no failure anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The `SCE_` prefix each Lexilla lexer uses. Not the lexer name: `cpp` is
/// `SCE_C`, `fortran` is `SCE_F`, `registry` is `SCE_REG`.
///
/// Only lexers that have constants in the header are listed. Lexilla does not
/// define style constants for every lexer - BlitzBasic, FreeBasic, Octave,
/// PureBasic, Smalltalk, SRecord, TEHex and VBScript have none - and those fall
/// back to Scintilla's conventional numbering, in `lexilla.rs`.
///
/// The build fails if a prefix here has no definitions in the header, so a
/// rename upstream is a build error and not a silently grey file.
const PREFIXES: &[(&str, &str)] = &[
    ("ada", "ADA"),
    ("asn1", "ASN1"),
    ("asm", "ASM"),
    ("au3", "AU3"),
    ("avs", "AVS"),
    ("baan", "BAAN"),
    ("cmake", "CMAKE"),
    ("COBOL", "COBOL"),
    ("csound", "CSOUND"),
    ("coffeescript", "COFFEESCRIPT"),
    ("d", "D"),
    ("dataflex", "DF"),
    ("ecl", "ECL"),
    ("eiffel", "EIFFEL"),
    ("errorlist", "ERR"),
    ("escseq", "ESCSEQ"),
    ("escript", "ESCRIPT"),
    ("forth", "FORTH"),
    ("fortran", "F"),
    ("gdscript", "GD"),
    ("hollywood", "HOLLYWOOD"),
    ("ihex", "HEX"),
    ("inno", "INNO"),
    ("json", "JSON"),
    ("kix", "KIX"),
    ("mmixal", "MMIXAL"),
    ("modula", "MODULA"),
    ("mssql", "MSSQL"),
    ("nim", "NIM"),
    ("nncrontab", "NNCRONTAB"),
    ("nsis", "NSIS"),
    ("oscript", "OSCRIPT"),
    ("raku", "RAKU"),
    ("rebol", "REBOL"),
    ("registry", "REG"),
    ("sas", "SAS"),
    ("lisp", "LISP"),
    ("SML", "SML"),
    ("spice", "SPICE"),
    ("fcST", "ST"),
    ("stata", "STATA"),
    ("toml", "TOML"),
    ("txt2tags", "TXT2TAGS"),
    ("verilog", "V"),
    ("vhdl", "VHDL"),
    ("visualprolog", "VISUALPROLOG"),
    ("powershell", "POWERSHELL"),
    ("ps", "PS"),
    ("props", "PROPS"),
    // The VB and VBScript lexers share one set of style constants, the Basic
    // lexer's `SCE_B_*`; neither defines its own prefix.
    ("vb", "B"),
    ("vbscript", "B"),
];

fn find_header() -> Option<PathBuf> {
    let root = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let mut dir = PathBuf::from(root);
    for _ in 0..4 {
        let cand = dir
            .join("vendor")
            .join("lexilla")
            .join("include")
            .join("SciLexer.h");
        if cand.is_file() {
            return Some(cand);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// `#define SCE_TOML_COMMENT 1` -> ("TOML", "COMMENT", 1).
fn parse(text: &str) -> Vec<(String, String, u32)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        let Some(rest) = t.strip_prefix("#define") else {
            continue;
        };
        let rest = rest.trim();
        let Some(name) = rest.strip_prefix("SCE_") else {
            continue;
        };
        let (name, value) = match name.split_once(|c: char| c.is_whitespace()) {
            Some(pair) => pair,
            None => continue,
        };
        let Ok(n) = value.trim().parse::<u32>() else {
            continue;
        };
        // The prefix is the leading run up to the first underscore; the rest is
        // the kind. `SCE_TOML_STRING_SQ` is prefix TOML, kind STRING_SQ.
        if let Some(idx) = name.find('_') {
            let (prefix, kind) = name.split_at(idx);
            out.push((prefix.to_string(), kind[1..].to_string(), n));
        }
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out = Path::new(&out_dir).join("scintilla_styles.rs");
    let Some(header) = find_header() else {
        // No vendored Lexilla: emit an empty table. The app keeps the languages in
        // its menu and colours them plain, which is what it did before.
        println!("cargo:warning=vendor/lexilla/include/SciLexer.h not found; style table is empty");
        let mut f = std::fs::File::create(out).unwrap();
        writeln!(f, "pub const STYLE_TABLE: &[(&str, u32, &str)] = &[];").unwrap();
        return;
    };
    println!("cargo:rerun-if-changed={}", header.display());
    let text = std::fs::read_to_string(&header).unwrap();
    let all = parse(&text);

    let mut rows: Vec<(String, u32, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for (lexer, prefix) in PREFIXES {
        let hits: Vec<&(String, String, u32)> = all
            .iter()
            .filter(|(p, _, _)| p.eq_ignore_ascii_case(prefix))
            .collect();
        if hits.is_empty() {
            missing.push(format!("{lexer} -> SCE_{prefix}_*"));
            continue;
        }
        for (_, kind, n) in hits {
            rows.push((lexer.to_string(), *n, kind.to_string()));
        }
    }
    if !missing.is_empty() {
        panic!(
            "SciLexer.h has no styles for: {}\nThe prefix table in build.rs names a prefix the header does not define.",
            missing.join(", ")
        );
    }
    rows.sort();
    let mut f = std::fs::File::create(out).unwrap();
    writeln!(
        f,
        "// Generated from Lexilla's SciLexer.h by crates/syntax/build.rs. Do not edit."
    )
    .unwrap();
    writeln!(f, "pub const STYLE_TABLE: &[(&str, u32, &str)] = &[").unwrap();
    for (lexer, n, kind) in &rows {
        writeln!(f, "    ({lexer:?}, {n}, {kind:?}),").unwrap();
    }
    writeln!(f, "];").unwrap();
}
