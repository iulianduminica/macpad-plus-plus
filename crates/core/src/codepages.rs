// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s code page list, in its menu's groups.
/// Notepad++'s code page list, in its menu's groups.
///
/// The `Command` enum is `Copy`, so a menu item cannot carry a `String`; it
/// carries the index of this table and the table is looked up when the command
/// runs. Keeping the list in one place is also what lets the tests check that
/// every entry names an encoding we can actually decode.
///
/// `(group, label, encoding label)`. The encoding label is an encoding_rs label
/// (`windows-1251`) or a DOS page (`cp850`), which core routes to its own tables.
pub const CODEPAGES: &[(&str, &str, &str)] = &[
    ("Cyrillic", "ISO 8859-5", "iso-8859-5"),
    ("Cyrillic", "KOI8-R", "koi8-r"),
    ("Cyrillic", "KOI8-U", "koi8-u"),
    ("Cyrillic", "Macintosh", "x-mac-cyrillic"),
    ("Cyrillic", "OEM 855", "cp855"),
    ("Cyrillic", "OEM 866", "ibm866"),
    ("Cyrillic", "Windows-1251", "windows-1251"),
    ("Central European", "OEM 852", "cp852"),
    ("Central European", "Windows-1250", "windows-1250"),
    ("Chinese", "Big5 (Traditional)", "big5"),
    ("Chinese", "GB2312 (Simplified)", "gbk"),
    ("Eastern European", "ISO 8859-2", "iso-8859-2"),
    ("Greek", "ISO 8859-7", "iso-8859-7"),
    ("Greek", "OEM 737", "cp737"),
    ("Greek", "OEM 869", "cp869"),
    ("Greek", "Windows-1253", "windows-1253"),
    ("Hebrew", "ISO 8859-8", "iso-8859-8"),
    ("Hebrew", "OEM 862", "cp862"),
    ("Hebrew", "Windows-1255", "windows-1255"),
    ("Japanese", "Shift-JIS", "shift_jis"),
    ("Korean", "Windows 949", "euc-kr"),
    ("Korean", "EUC-KR", "euc-kr"),
    ("North European", "OEM 861 : Icelandic", "cp861"),
    ("North European", "OEM 865 : Nordic", "cp865"),
    ("Thai", "TIS-620", "windows-874"),
    ("Turkish", "ISO 8859-3", "iso-8859-3"),
    ("Turkish", "ISO 8859-9", "windows-1254"),
    ("Turkish", "OEM 857", "cp857"),
    ("Turkish", "Windows-1254", "windows-1254"),
    ("Western European", "ISO 8859-1", "windows-1252"),
    ("Western European", "ISO 8859-15", "iso-8859-15"),
    ("Western European", "OEM 850", "cp850"),
    ("Western European", "OEM 858", "cp858"),
    ("Western European", "OEM 860 : Portuguese", "cp860"),
    ("Western European", "OEM 863 : French", "cp863"),
    ("Western European", "OEM-US : CP437", "cp437"),
    ("Western European", "Windows-1252", "windows-1252"),
    ("Baltic", "ISO 8859-13", "iso-8859-13"),
    ("Baltic", "ISO 8859-4", "iso-8859-4"),
    ("Baltic", "OEM 775", "cp775"),
    ("Baltic", "Windows-1257", "windows-1257"),
    ("Arabic", "ISO 8859-6", "iso-8859-6"),
    ("Arabic", "OEM 720", "cp720"),
    ("Arabic", "Windows-1256", "windows-1256"),
    ("Vietnamese", "Windows-1258", "windows-1258"),
    ("Central European", "ISO 8859-16", "iso-8859-16"),
    ("Hebrew", "ISO 8859-8-I", "iso-8859-8-i"),
    ("Celtic", "ISO 8859-14", "iso-8859-14"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_names_a_code_page_we_can_decode() {
        // The menu is built from this table, so a typo in a label is a menu item
        // that silently does nothing. This test is what stops that.
        for (group, label, enc_label) in CODEPAGES {
            // Only a `cpNNN` label names a DOS page. `iso-8859-5` contains
            // digits too, and is an encoding_rs label.
            match enc_label
                .strip_prefix("cp")
                .and_then(|d| d.parse::<u32>().ok())
            {
                Some(cp) => assert!(
                    crate::oem::table(cp).is_some(),
                    "'{enc_label}' (group {group}, {label}) has no table"
                ),
                None => assert!(
                    encoding_rs::Encoding::for_label(enc_label.as_bytes()).is_some(),
                    "'{enc_label}' (group {group}, {label}) is not an encoding_rs label"
                ),
            }
        }
    }

    #[test]
    fn the_groups_are_the_ones_upstream_uses() {
        let mut groups: Vec<&str> = Vec::new();
        for (g, _, _) in CODEPAGES {
            if !groups.contains(g) {
                groups.push(g);
            }
        }
        for want in [
            "Cyrillic",
            "Central European",
            "Chinese",
            "Greek",
            "Hebrew",
            "Japanese",
            "Korean",
            "Turkish",
            "Western European",
            "Vietnamese",
        ] {
            assert!(groups.contains(&want), "missing group {want}");
        }
    }

    #[test]
    fn every_label_is_unique_within_its_group() {
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for (g, l, _) in CODEPAGES {
            assert!(!seen.contains(&(*g, *l)), "duplicate {g} / {l}");
            seen.push((*g, *l));
        }
    }
}
