// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading a plugin DLL's imports, to say what it needs before it is loaded.
//!
//! A Notepad++ plugin is native code that calls back into the editor. MacPad++
//! has no Scintilla window, so a plugin that sends Scintilla messages will load,
//! appear in the menu, and then do nothing, or crash. Discovering that by clicking
//! is a bad experience; the import table says it up front, and saying it up front
//! is the whole point of this module.
//!
//! This is a small PE/COFF reader, not a linker. It reads the two things the
//! verdict needs: which DLLs the plugin imports from, and which named functions.

use std::path::Path;

/// The imports of one DLL, as recorded in its PE import table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imports {
    /// The DLLs named in the import directory, lower-cased.
    pub dlls: Vec<String>,
    /// The imported function names, as `dll!function`. Ordinal imports are skipped:
    /// they carry no name to reason about.
    pub functions: Vec<String>,
}

impl Imports {
    /// True when the plugin imports from `dll` (compared lower-cased).
    pub fn imports_from(&self, dll: &str) -> bool {
        let d = dll.to_lowercase();
        self.dlls.iter().any(|x| x == &d)
    }

    /// The imported functions whose name contains `needle`, lower-cased.
    pub fn matching(&self, needle: &str) -> Vec<String> {
        let n = needle.to_lowercase();
        self.functions
            .iter()
            .filter(|f| f.to_lowercase().contains(&n))
            .cloned()
            .collect()
    }
}

/// Read the import table of a PE file.
///
/// Returns `None` for something that is not a PE file, rather than guessing: a
/// verdict built from a partial parse is worse than no verdict.
pub fn read_imports(path: &Path) -> Option<Imports> {
    let data = std::fs::read(path).ok()?;
    read_imports_bytes(&data)
}

/// The PE magic and the offsets this reader needs.
const MZ: [u8; 2] = [0x4D, 0x5A];
const PE: [u8; 4] = [0x50, 0x45, 0x00, 0x00];
/// The import directory entry is index 1 of the optional header's data directories.
const IMPORT_DIR_INDEX: usize = 1;

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

/// Convert a relative virtual address to a file offset using the section table.
///
/// The import table is addressed by RVA, and the file layout is not the same as
/// the memory layout, so this mapping is not optional.
fn rva_to_offset(b: &[u8], sections_off: usize, n_sections: usize, rva: u32) -> Option<usize> {
    for i in 0..n_sections {
        let s = sections_off + i * 40;
        let virtual_size = u32_at(b, s + 8)?;
        let virtual_address = u32_at(b, s + 12)?;
        let raw_size = u32_at(b, s + 16)?;
        let raw_pointer = u32_at(b, s + 20)?;
        let span = virtual_size.max(raw_size);
        if rva >= virtual_address && rva < virtual_address + span {
            let off = raw_pointer as usize + (rva - virtual_address) as usize;
            if off < b.len() {
                return Some(off);
            }
            return None;
        }
    }
    None
}

fn cstr_at(b: &[u8], off: usize) -> Option<String> {
    let end = b.get(off..)?.iter().position(|c| *c == 0)?;
    let s = std::str::from_utf8(b.get(off..off + end)?).ok()?;
    Some(s.to_string())
}

/// Parse the import table from the bytes of a PE file.
pub fn read_imports_bytes(b: &[u8]) -> Option<Imports> {
    if b.len() < 64 || b[0..2] != MZ {
        return None;
    }
    let pe_off = u32_at(b, 0x3C)? as usize;
    if pe_off + 24 > b.len() || b[pe_off..pe_off + 4] != PE {
        return None;
    }
    let machine = u16_at(b, pe_off + 4)?;
    let n_sections = u16_at(b, pe_off + 6)? as usize;
    let opt_size = u16_at(b, pe_off + 20)? as usize;
    let opt_off = pe_off + 24;
    // 0x10b is PE32 (32-bit image, 32-bit RVAs), 0x20b is PE32+. The data
    // directory entries are 8 bytes each and start after a header whose size
    // differs between the two, which is why the magic has to be read.
    let magic = u16_at(b, opt_off)?;
    let dirs_off = match magic {
        0x10B => opt_off + 96,
        0x20B => opt_off + 112,
        _ => return None,
    };
    let import_rva = u32_at(b, dirs_off + IMPORT_DIR_INDEX * 8)? as usize;
    let import_size = u32_at(b, dirs_off + IMPORT_DIR_INDEX * 8 + 4)?;
    if import_rva == 0 || import_size == 0 {
        // No import directory: a resource-only DLL, which imports nothing.
        return Some(Imports::default());
    }
    let sections_off = opt_off + opt_size;
    let dir_off = rva_to_offset(b, sections_off, n_sections, import_rva as u32)?;

    let mut out = Imports::default();
    // IMAGE_IMPORT_DESCRIPTOR is 20 bytes: OriginalFirstThunk at 0, TimeDateStamp
    // at 4, ForwarderChain at 8, **Name at 12**, FirstThunk at 16. A zero entry
    // ends the array. Reading Name from offset 0 — the mistake this comment
    // exists to prevent — yields the thunk RVA as a DLL name and the parse dies.
    for n in 0..4096usize {
        let e = dir_off + n * 20;
        let orig_thunk = u32_at(b, e)?;
        let name_rva = u32_at(b, e + 12)?;
        let first_thunk = u32_at(b, e + 16)?;
        if name_rva == 0 && first_thunk == 0 && orig_thunk == 0 {
            break;
        }
        let name_off = rva_to_offset(b, sections_off, n_sections, name_rva)?;
        let dll = cstr_at(b, name_off)?;
        let dll_lower = dll.to_lowercase();
        if !out.dlls.contains(&dll_lower) {
            out.dlls.push(dll_lower.clone());
        }
        // The original-thunk array is the reliable one; the lookup table is often
        // patched in place at load time.
        let thunk_rva = u32_at(b, e + 8).filter(|v| *v != 0).unwrap_or(first_thunk);
        let mut thunk_off = rva_to_offset(b, sections_off, n_sections, thunk_rva)?;
        let wide = machine == 0x8664;
        let step = if wide { 8 } else { 4 };
        // The "this is an ordinal" bit: bit 63 in PE32+, bit 31 in PE32. Written
        // out so the parser does not read `<<` as the start of generic arguments.
        let ordinal_flag: u64 = if wide { 1u64 << 63 } else { 1u64 << 31 };
        for _ in 0..65536usize {
            let v = if wide {
                u32_at(b, thunk_off)? as u64 | ((u32_at(b, thunk_off + 4)? as u64) << 32)
            } else {
                u32_at(b, thunk_off)? as u64
            };
            if v == 0 {
                break;
            }
            if v & ordinal_flag != 0 {
                // An ordinal import: no name to reason about, so it is skipped.
                thunk_off += step;
                continue;
            }
            // The low 31 bits are an RVA to an IMAGE_IMPORT_BY_NAME: 2 bytes of
            // hint, then the ASCII name.
            let name_rva2 = (v & !ordinal_flag & 0x7FFF_FFFF) as u32;
            let Ok(off) = rva_to_offset(b, sections_off, n_sections, name_rva2).ok_or(()) else {
                break;
            };
            if let Some(fname) = cstr_at(b, off + 2) {
                out.functions.push(format!("{dll_lower}!{fname}"));
            }
            thunk_off += step;
        }
    }
    Some(out)
}

/// What MacPad++ can and cannot serve to a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capability {
    /// True when MacPad++ implements this.
    pub present: bool,
    /// What the plugin has to do instead, when it is not implemented.
    pub workaround: &'static str,
}

/// The capabilities a plugin's imports imply, and whether we have them.
///
/// The names are the ones a user sees in a plugin's own documentation, so the
/// verdict can be read against the plugin, not against our internals.
pub fn capabilities(found: &[String]) -> Vec<(String, Capability)> {
    let mut out: Vec<(String, Capability)> = Vec::new();
    let mut has = |needle: &str, label: &str, present: bool, workaround: &'static str| {
        if found.iter().any(|f| f.to_lowercase().contains(needle)) {
            out.push((
                label.to_string(),
                Capability {
                    present,
                    workaround,
                },
            ));
        }
    };
    has(
        "sendmessage",
        "Scintilla messages (SendMessage)",
        false,
        "needs a Scintilla window; MacPad++ draws its own editor",
    );
    has(
        "createwindow",
        "Own Win32 windows",
        true,
        "works: the plugin creates its own window",
    );
    has(
        "getwindowtext",
        "Reading window text",
        true,
        "works for the plugin's own windows",
    );
    has(
        "loadlibrary",
        "Loading more DLLs",
        true,
        "works: the plugin may load its own dependencies",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal PE32+ image with one imported DLL and two named imports.
    ///
    /// Writing the fixture by hand, rather than borrowing a real DLL, is what makes
    /// the test run everywhere, including where there is no MSVC.
    fn sample_pe() -> Vec<u8> {
        let mut b = vec![0u8; 0x1000];
        b[0..2].copy_from_slice(&MZ);
        let pe = 0x80usize;
        b[0x3C..0x40].copy_from_slice(&(pe as u32).to_le_bytes());
        // The COFF signature. Without it the reader refuses the file, and the
        // refusal is the correct behaviour, not a bug to work around.
        b[pe..pe + 4].copy_from_slice(&PE);
        // Header: machine AMD64, 1 section. The optional header is 112 bytes of
        // fields plus 16 data-directory entries of 8 bytes each, and the section
        // table starts right after it — so its size has to cover both.
        b[pe + 4..pe + 6].copy_from_slice(&0x8664u16.to_le_bytes());
        b[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        b[pe + 20..pe + 22].copy_from_slice(&240u16.to_le_bytes());
        let opt = pe + 24;
        b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
        // Section table right after the optional header.
        let sec = opt + 240;
        b[sec + 8..sec + 12].copy_from_slice(&0x800u32.to_le_bytes()); // virtual size
        b[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // RVA
        b[sec + 16..sec + 20].copy_from_slice(&0x800u32.to_le_bytes()); // raw size
        b[sec + 20..sec + 24].copy_from_slice(&0x400u32.to_le_bytes()); // raw pointer
        // Data directories start at opt + 112; the import entry is index 1.
        let dirs = opt + 112;
        let import_rva = 0x1000u32; // the first byte of the section
        b[dirs + 8..dirs + 12].copy_from_slice(&import_rva.to_le_bytes());
        b[dirs + 12..dirs + 16].copy_from_slice(&20u32.to_le_bytes());

        // Section contents, at file offset 0x400, mapped from RVA 0x1000.
        let s = 0x400usize;
        // One import descriptor, in the real layout: OriginalFirstThunk at 0,
        // TimeDateStamp at 4, ForwarderChain at 8, Name at 12, FirstThunk at 16.
        b[s..s + 4].copy_from_slice(&0x1040u32.to_le_bytes()); // OriginalFirstThunk
        b[s + 12..s + 16].copy_from_slice(&0x1060u32.to_le_bytes()); // Name
        b[s + 16..s + 20].copy_from_slice(&0x1040u32.to_le_bytes()); // FirstThunk
        // Terminator (the vector is already zero, this says so out loud).
        b[s + 20..s + 40].fill(0);
        // Thunk array at 0x1040: two named imports, then null. Each is 8 bytes in PE32+.
        b[s + 0x40..s + 0x48].copy_from_slice(&0x1080u64.to_le_bytes());
        b[s + 0x48..s + 0x50].copy_from_slice(&0x1090u64.to_le_bytes());
        b[s + 0x50..s + 0x58].fill(0);
        // "kernel32.dll" at 0x1060.
        b[s + 0x60..s + 0x60 + 13].copy_from_slice(b"kernel32.dll\0");
        // IMAGE_IMPORT_BY_NAME: 2-byte hint, then the name.
        b[s + 0x80..s + 0x82].copy_from_slice(&0u16.to_le_bytes());
        b[s + 0x82..s + 0x82 + 12].copy_from_slice(b"SendMessage\0");
        b[s + 0x90..s + 0x92].copy_from_slice(&0u16.to_le_bytes());
        b[s + 0x92..s + 0x92 + 13].copy_from_slice(b"CreateWindow\0");
        b
    }

    #[test]
    fn the_import_table_names_the_dll_and_the_functions() {
        let imp = read_imports_bytes(&sample_pe()).expect("the fixture must parse");
        assert_eq!(imp.dlls, vec!["kernel32.dll"]);
        assert!(
            imp.imports_from("KERNEL32.DLL"),
            "the comparison is case-insensitive"
        );
        assert!(!imp.imports_from("user32.dll"));
        assert!(
            imp.functions
                .contains(&"kernel32.dll!SendMessage".to_string()),
            "{:?}",
            imp.functions
        );
        assert!(
            imp.functions
                .contains(&"kernel32.dll!CreateWindow".to_string())
        );
    }

    #[test]
    fn a_scintilla_user_is_flagged_and_a_window_owner_is_not() {
        let imp = read_imports_bytes(&sample_pe()).expect("the fixture must parse");
        let caps = capabilities(&imp.matching("SendMessage"));
        assert_eq!(caps.len(), 1);
        assert!(!caps[0].1.present, "MacPad++ has no Scintilla window");
        assert!(
            !caps[0].1.workaround.is_empty(),
            "the verdict must say what to do"
        );
        assert!(capabilities(&imp.matching("CreateWindow"))[0].1.present);
    }

    #[test]
    fn a_file_that_is_not_a_pe_is_refused_not_guessed_at() {
        assert!(read_imports_bytes(b"not a pe file at all").is_none());
        assert!(read_imports_bytes(&[]).is_none());
        let mut junk = vec![0u8; 128];
        junk[0..2].copy_from_slice(&MZ);
        assert!(
            read_imports_bytes(&junk).is_none(),
            "a bad e_lfanew must not panic"
        );
    }

    #[test]
    fn a_truncated_file_never_panics() {
        let full = sample_pe();
        // Cut the file at every 64-byte boundary: a reader that indexes without
        // checking will panic on one of these.
        for n in (0..full.len()).step_by(64) {
            let _ = read_imports_bytes(&full[..n]);
        }
    }

    #[test]
    fn the_reader_parses_a_real_windows_dll() {
        // The fixture is a fiction I wrote to match my reading of the spec, and my
        // reading was wrong: Name sits at offset 12, not 0. A fixture can agree
        // with a broken reader, so this parses a real DLL from this repository.
        let mut dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .map(|root| {
                root.join("PowerEditor")
                    .join("Test")
                    .join("UrlDetection")
                    .join("plugins")
                    .join("LuaScript")
            })
            .unwrap_or_default();
        let dll = dir.join("LuaScript.dll");
        if !dll.is_file() {
            // The upstream tree is a checkout, not a dependency of the build.
            return;
        }
        let imp = read_imports(&dll).expect("a real plugin DLL must parse");
        assert!(!imp.dlls.is_empty(), "a real DLL imports something");
        assert!(
            imp.dlls.iter().any(|d| d.ends_with(".dll")),
            "the DLL names must look like DLL names: {:?}",
            imp.dlls
        );
        assert!(
            !imp.functions.is_empty(),
            "the imported function names must be read"
        );
    }

    #[test]
    fn a_dll_with_no_imports_reports_none_rather_than_failing() {
        let mut b = sample_pe();
        let pe = 0x80usize;
        let opt = pe + 24;
        let dirs = opt + 112;
        b[dirs + 8..dirs + 12].copy_from_slice(&0u32.to_le_bytes());
        b[dirs + 12..dirs + 16].copy_from_slice(&0u32.to_le_bytes());
        let imp = read_imports_bytes(&b).expect("no imports is a valid answer");
        assert!(imp.dlls.is_empty());
        assert!(imp.functions.is_empty());
    }
}
