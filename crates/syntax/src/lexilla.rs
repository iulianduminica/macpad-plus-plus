// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Notepad++'s language menu, extended with Lexilla's lexers.
//!
//! MacPad++ highlights with syntect, whose default set has 63 grammars. Notepad++
//! offers around 140 languages because it uses Lexilla - which this workspace
//! already vendors and compiles for the native editor surface. Driving those
//! lexers is what closes the gap without hand-porting grammars.
//!
//! The table below is the set of languages Notepad++'s menu has that syntect does
//! not, each paired with the Lexilla lexer that implements it and the file
//! extensions Notepad++ associates with it. It is a table, not a dump of all 142
//! lexers, on purpose: a lexer with no extension mapping cannot be picked
//! automatically, and a menu of 142 entries where 80 of them colour nothing is
//! worse than a menu of the languages people open.
//!
//! Styles are mapped by the semantic name Lexilla reports - `SCE_C_COMMENT`,
//! `SCE_C_WORD` - whose trailing token is the kind. Style *numbers* are per-lexer
//! and mean nothing across languages; the kind is the contract.

/// One language: what to call it, which lexer implements it, and which extensions
/// choose it automatically.
pub struct LexillaLang {
    /// The menu label, spelled as Notepad++ spells it.
    pub name: &'static str,
    /// The Lexilla lexer name, exactly as `lexilla::lexers()` reports it.
    pub lexer: &'static str,
    /// File extensions, without dots. Empty means manual selection only.
    pub extensions: &'static [&'static str],
}

/// The languages, in Notepad++'s menu order.
pub const LANGUAGES: &[LexillaLang] = &[
    LexillaLang {
        name: "F#",
        lexer: "fsharp",
        extensions: &["fs", "fsi", "fsx"],
    },
    LexillaLang {
        name: "Ada",
        lexer: "ada",
        extensions: &["adb", "ads"],
    },
    LexillaLang {
        name: "ASN.1",
        lexer: "asn1",
        extensions: &["asn", "asn1"],
    },
    LexillaLang {
        name: "Assembly",
        lexer: "asm",
        extensions: &["asm", "s", "inc"],
    },
    LexillaLang {
        name: "AutoIt",
        lexer: "au3",
        extensions: &["au3", "au3t"],
    },
    LexillaLang {
        name: "AviSynth",
        lexer: "avs",
        extensions: &["avs"],
    },
    LexillaLang {
        name: "BaanC",
        lexer: "baan",
        extensions: &["csp", "tab", "ucd", "ucn"],
    },
    LexillaLang {
        name: "BlitzBasic",
        lexer: "blitzbasic",
        extensions: &["bb", "bmx"],
    },
    LexillaLang {
        name: "MS-DOS Style",
        lexer: "batch",
        extensions: &["bat", "cmd"],
    },
    LexillaLang {
        name: "CMake",
        lexer: "cmake",
        extensions: &["cmake", "ctest"],
    },
    LexillaLang {
        name: "COBOL",
        lexer: "COBOL",
        extensions: &["cob", "cbl", "ccp", "cobol", "cpy"],
    },
    LexillaLang {
        name: "Csound",
        lexer: "csound",
        extensions: &["csd", "orc", "sco", "ins"],
    },
    LexillaLang {
        name: "CoffeeScript",
        lexer: "coffeescript",
        extensions: &["coffee"],
    },
    LexillaLang {
        name: "D",
        lexer: "d",
        extensions: &["d", "di"],
    },
    LexillaLang {
        name: "Dataflex",
        lexer: "dataflex",
        extensions: &["pkg", "dfw", "dfy", "rep", "spr"],
    },
    LexillaLang {
        name: "ECL",
        lexer: "ecl",
        extensions: &["ecl", "eclxml"],
    },
    LexillaLang {
        name: "Eiffel",
        lexer: "eiffel",
        extensions: &["e"],
    },
    LexillaLang {
        name: "Error list",
        lexer: "errorlist",
        extensions: &[],
    },
    LexillaLang {
        name: "ESC-64 (C64) source",
        lexer: "escseq",
        extensions: &[],
    },
    LexillaLang {
        name: "Excess Script",
        lexer: "escript",
        extensions: &["es", "escript"],
    },
    LexillaLang {
        name: "Forth",
        lexer: "forth",
        extensions: &["ft", "fth", "frt", "4th", "lon"],
    },
    LexillaLang {
        name: "Fortran",
        lexer: "fortran",
        extensions: &["f90", "f95", "f03", "f08", "fpp"],
    },
    LexillaLang {
        name: "Fortran (Fixed Form)",
        lexer: "f77",
        extensions: &["f", "for", "f77"],
    },
    LexillaLang {
        name: "FreeBasic",
        lexer: "freebasic",
        extensions: &["fb", "fbl"],
    },
    LexillaLang {
        name: "GDScript",
        lexer: "gdscript",
        extensions: &["gd"],
    },
    LexillaLang {
        name: "GUI4CLI",
        lexer: "gui4cli",
        extensions: &[],
    },
    LexillaLang {
        name: "Hollywood",
        lexer: "hollywood",
        extensions: &["hws"],
    },
    LexillaLang {
        name: "iHex",
        lexer: "ihex",
        extensions: &["hex"],
    },
    LexillaLang {
        name: "Inno Setup",
        lexer: "inno",
        extensions: &["iss", "inn"],
    },
    LexillaLang {
        name: "JSON5",
        lexer: "json",
        extensions: &["json5"],
    },
    LexillaLang {
        name: "KiXtart",
        lexer: "kix",
        extensions: &["kix"],
    },
    LexillaLang {
        name: "MMIXAL",
        lexer: "mmixal",
        extensions: &["mms"],
    },
    LexillaLang {
        name: "Modula-3",
        lexer: "modula",
        extensions: &["m3", "i3", "mg", "ig"],
    },
    LexillaLang {
        name: "MSSQL",
        lexer: "mssql",
        extensions: &[],
    },
    LexillaLang {
        name: "Nim",
        lexer: "nim",
        extensions: &["nim", "nims", "nimble"],
    },
    LexillaLang {
        name: "NNCrontab",
        lexer: "nncrontab",
        extensions: &["crontab"],
    },
    LexillaLang {
        name: "NSIS",
        lexer: "nsis",
        extensions: &["nsi", "nsh"],
    },
    LexillaLang {
        name: "Octave",
        lexer: "octave",
        extensions: &[],
    },
    LexillaLang {
        name: "OScript",
        lexer: "oscript",
        extensions: &["os"],
    },
    LexillaLang {
        name: "PureBasic",
        lexer: "purebasic",
        extensions: &["pb", "pbi"],
    },
    LexillaLang {
        name: "Raku",
        lexer: "raku",
        extensions: &["raku", "rakumod", "rakutest", "pm6", "pl6", "p6"],
    },
    LexillaLang {
        name: "REBOL",
        lexer: "rebol",
        extensions: &["rebol", "r"],
    },
    LexillaLang {
        name: "Registry",
        lexer: "registry",
        extensions: &["reg"],
    },
    LexillaLang {
        name: "SAS",
        lexer: "sas",
        extensions: &["sas"],
    },
    LexillaLang {
        name: "Scheme",
        lexer: "lisp",
        extensions: &["scm", "ss", "el"],
    },
    LexillaLang {
        name: "Smalltalk",
        lexer: "smalltalk",
        extensions: &["st", "cs"],
    },
    LexillaLang {
        name: "SML",
        lexer: "SML",
        extensions: &["sml", "fun", "sig"],
    },
    LexillaLang {
        name: "Spice",
        lexer: "spice",
        extensions: &["cir", "net", "sp", "spi", "spc"],
    },
    LexillaLang {
        name: "ST (ST.atext)",
        lexer: "fcST",
        extensions: &["stt", "def"],
    },
    LexillaLang {
        name: "ST (Structured Text)",
        lexer: "stata",
        extensions: &["do", "ado"],
    },
    LexillaLang {
        name: "SRecord",
        lexer: "srec",
        extensions: &["s19", "s28", "s37", "srec", "mot", "record"],
    },
    LexillaLang {
        name: "TEHex",
        lexer: "tehex",
        extensions: &[],
    },
    LexillaLang {
        name: "TOML",
        lexer: "toml",
        extensions: &["toml"],
    },
    LexillaLang {
        name: "txt2tags",
        lexer: "txt2tags",
        extensions: &["t2t"],
    },
    LexillaLang {
        name: "Verilog",
        lexer: "verilog",
        extensions: &[".v", "vh", "vo", "vi", "sv", "svh"],
    },
    LexillaLang {
        name: "VHDL",
        lexer: "vhdl",
        extensions: &["vhd", "vhdl"],
    },
    LexillaLang {
        name: "Visual Basic",
        lexer: "vb",
        extensions: &["vb"],
    },
    LexillaLang {
        name: "VBScript",
        lexer: "vbscript",
        extensions: &["vbs"],
    },
    LexillaLang {
        name: "Visual Prolog",
        lexer: "visualprolog",
        extensions: &[
            "clg", "cl", "ali", "tra", "pl", "i4x", "pro", "ipf", "i4p", "real", "h",
        ],
    },
    LexillaLang {
        name: "PowerShell",
        lexer: "powershell",
        extensions: &["ps1", "psm1", "psd1"],
    },
    LexillaLang {
        name: "PostScript",
        lexer: "ps",
        extensions: &["eps", "prs"],
    },
    LexillaLang {
        name: "INI",
        lexer: "props",
        extensions: &["ini", "inf", "cfg"],
    },
];

// The generated table: `(lexer, style number) -> kind`, read from Lexilla's own
// `SciLexer.h` by this crate's build script.
include!(concat!(env!("OUT_DIR"), "/scintilla_styles.rs"));

/// The kind for a lexer's style number, by the two sources Lexilla offers.
///
/// A lexer may name its styles at runtime (`NameOfStyle`), and many do not; the
/// header defines constants for some lexers and none for others. So: the runtime
/// name if the lexer gives one, then the header's number, then Scintilla's
/// conventional numbering, which most lexers follow because it is what the
/// tutorials tell them to.
pub fn style_kind(lexer: &str, style: u8) -> Option<String> {
    if let Some(n) = macpad_scintilla::lex::style_name(lexer, style) {
        // The runtime name is the constant's own spelling, `SCE_TOML_COMMENT`.
        let tail = n.rsplit('_').next().unwrap_or("").to_string();
        if !tail.is_empty() {
            return Some(tail);
        }
    }
    if let Some((_, _, kind)) = STYLE_TABLE
        .iter()
        .find(|(l, n, _)| l.eq_ignore_ascii_case(lexer) && *n == style as u32)
    {
        return Some(kind.to_string());
    }
    CONVENTIONAL
        .iter()
        .find(|(n, _)| *n == style)
        .map(|(_, k)| k.to_string())
}

/// Scintilla's conventional style numbering, for the lexers the header defines
/// no constants for. It is a fallback, not a claim: a lexer free to number its
/// styles any way will be coloured by this guess, which is why the header table
/// is tried first.
const CONVENTIONAL: &[(u8, &str)] = &[
    (0, "DEFAULT"),
    (1, "COMMENT"),
    (2, "COMMENTLINE"),
    (3, "DOC_COMMENT"),
    (4, "NUMBER"),
    (5, "WORD"),
    (6, "STRING"),
    (7, "CHARACTER"),
    (8, "PREPROCESSOR"),
    (9, "OPERATOR"),
    (10, "IDENTIFIER"),
];
/// The colour for a Lexilla style, from its semantic name.
///
/// The names are `SCE_<PREFIX>_<KIND>`; the kind is what carries across lexers, so
/// the kind is what is matched. An unrecognised kind is plain text: a language
/// whose styles this table does not know still shows correctly, just uncoloured.
pub fn color_for(kind: &str, plain: [u8; 3]) -> [u8; 3] {
    // The colours are the ones the shipped theme uses for the equivalent syntect
    // scope, so a Lexilla language and a syntect language side by side agree.
    let k = kind.to_ascii_uppercase();
    let c = |r, g, b| [r, g, b];
    if k.contains("COMMENT") {
        c(127, 179, 127)
    } else if k.contains("NUMBER") {
        c(184, 149, 214)
    } else if k.contains("STRINGEOL")
        || k.contains("STRING")
        || k.contains("CHARACTER")
        || k.contains("VERBATIM")
        || k.contains("LITERAL")
        || k.contains("REGEX")
    {
        c(207, 141, 120)
    } else if k.contains("PREPROCESSOR") {
        c(191, 191, 127)
    } else if k.contains("WORD2") || k.contains("TYPE") || k.contains("CLASS") {
        c(106, 185, 231)
    } else if k.contains("WORD") || k.contains("KEYWORD") || k.contains("UNICODE") {
        c(197, 148, 223)
    } else if k.contains("OPERATOR") || k.contains("SYMBOL") {
        c(216, 216, 216)
    } else {
        plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lexer_name_exists_in_lexilla() {
        // The table is hand-written, so a typo in a lexer name is a menu item that
        // silently highlights nothing. This is the check that catches it, and it is
        // the same class of failure as a test fixture that is not there.
        if !macpad_scintilla::NATIVE {
            return;
        }
        let have: std::collections::HashSet<String> = macpad_scintilla::lex::lexers()
            .into_iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let mut missing = Vec::new();
        for l in LANGUAGES {
            if !have.contains(&l.lexer.to_ascii_lowercase()) {
                missing.push(format!("{} -> {}", l.name, l.lexer));
            }
        }
        assert!(
            missing.is_empty(),
            "table names lexers Lexilla does not have: {missing:?}"
        );
    }

    #[test]
    fn no_language_is_repeated_under_two_names() {
        let mut seen = std::collections::HashSet::new();
        for l in LANGUAGES {
            assert!(
                seen.insert(l.name.to_lowercase()),
                "duplicate label {}",
                l.name
            );
        }
    }

    #[test]
    fn an_extension_chooses_exactly_one_lexilla_language() {
        // Two entries claiming `.f` mean the choice depends on table order, which
        // is invisible to the user. Fortran's free and fixed forms are the case
        // that collides, so the fixed-form entry must not list the extensions the
        // free-form entry already owns.
        let mut owner: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
        for l in LANGUAGES {
            for e in l.extensions {
                if let Some(prev) = owner.get(*e) {
                    panic!("extension {e} is claimed by both {prev} and {}", l.name);
                }
                owner.insert(e.to_string(), l.name);
            }
        }
    }

    #[test]
    fn the_colour_map_covers_the_kinds_lexilla_reports() {
        // The names come from the real lexers, so this pins the mapping to the
        // vocabulary actually in use rather than to a guess about it.
        let plain = [220, 220, 220];
        let comment = color_for("SCE_C_COMMENTLINE", plain);
        let keyword = color_for("SCE_C_WORD", plain);
        let string = color_for("SCE_C_STRING", plain);
        let number = color_for("SCE_C_NUMBER", plain);
        assert_ne!(comment, keyword, "comment and keyword share a colour");
        assert_ne!(string, number, "string and number share a colour");
        assert_ne!(comment, plain, "comment is invisible against plain text");
        assert_eq!(
            color_for("SCE_C_IDENTIFIER", plain),
            plain,
            "identifiers should be plain text"
        );
        assert_eq!(
            color_for("SCE_SOMETHING_UNKNOWN", plain),
            plain,
            "an unknown kind must fall back to plain, not to a colour"
        );
    }

    #[test]
    fn a_lexilla_language_actually_styles_a_file() {
        // The end-to-end point of the module: a language syntect does not have,
        // coloured. If every lexer returned one flat style, the menu items would
        // be decoration.
        if !macpad_scintilla::NATIVE {
            return;
        }
        for name in ["ada", "fortran", "nim", "toml", "registry"] {
            let src = match name {
                "ada" => b"-- a comment\nprocedure Foo is\nbegin\n   null;\nend Foo;\n" as &[u8],
                "fortran" => b"! comment\nprogram p\n  integer :: i = 3\nend program\n",
                "nim" => b"# comment\nproc f(x: int): int = x\nlet y = \"s\"\n",
                "toml" => b"# comment\nkey = \"value\"\nn = 12\n",
                "registry" => b"; comment\n[HKEY_LOCAL_MACHINE]\n\"v\"=dword:00000001\n",
                _ => unreachable!(),
            };
            let styles = macpad_scintilla::lex::style_text(name, src);
            let Some(styles) = styles else {
                panic!("{name} produced no styles at all");
            };
            let distinct: std::collections::HashSet<u8> = styles.iter().copied().collect();
            println!(
                "PROBE {name} styles: {:?}",
                styles.iter().copied().take(40).collect::<Vec<u8>>()
            );
            for s in 0..24u8 {
                if let Some(n) = macpad_scintilla::lex::style_name(name, s) {
                    println!(
                        "PROBE {name} style {s} = {n:?} -> {:?}",
                        color_for(&n, [1, 2, 3])
                    );
                }
            }
            assert!(
                distinct.len() > 1,
                "{name} produced one flat style: {styles:?}"
            );
        }
    }
}
