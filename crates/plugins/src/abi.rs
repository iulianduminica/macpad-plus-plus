// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Notepad++ plugin C ABI, as a 64-bit plugin DLL sees it.
//!
//! Notepad++ loads a plugin by resolving two MSVC-decorated entry points and
//! shaking hands: it calls `setInfoCallback(NppData)` to hand the plugin its
//! window handles, then `getInfoCallback(NbFuncItem*)` to learn the plugin's
//! name and menu commands. The structs here are byte-for-byte the upstream
//! definitions; the entry-point names are the decorated ones, because that is
//! what a plugin built with MSVC exports.
//!
//! Only the 64-bit ABI is implemented. On Windows x64 a struct larger than
//! 16 bytes — `NppData` is 24 — is passed by hidden pointer, which is what
//! Rust's `extern "C"` does for a `#[repr(C)]` struct of that size, so the
//! signatures below match MSVC's without any `#[repr(transparent)]` trickery.

use std::ffi::{c_char, c_int, c_void};

/// The three window handles Notepad++ shares with a plugin.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NppData {
    pub npp_handle: *mut c_void,
    pub scintilla_main_handle: *mut c_void,
    pub scintilla_second_handle: *mut c_void,
}

/// One command a plugin adds to a menu.
#[repr(C)]
pub struct FuncItem {
    /// NUL-terminated, at most 63 characters.
    pub item_name: [c_char; 64],
    /// The command body. Called with no arguments.
    pub p_func: Option<extern "C" fn()>,
    /// A plugin-assigned id, echoed back for `executeDlgDisplay`-style calls.
    pub cmd_idx: c_int,
    /// Non-zero when the command is a Scintilla message id rather than a
    /// plugin function.
    pub scintilla_cmd: c_int,
    /// 0 = the main menu, 1 = the Plugins menu.
    pub menu_position: c_int,
}

impl Default for FuncItem {
    fn default() -> Self {
        Self {
            item_name: [0; 64],
            p_func: None,
            cmd_idx: 0,
            scintilla_cmd: 0,
            menu_position: 0,
        }
    }
}

/// What `getInfoCallback` fills in for one plugin.
#[repr(C)]
pub struct NbFuncItem {
    /// NUL-terminated plugin name.
    pub name: [c_char; 64],
    /// The command table; owned by the plugin, valid for the process lifetime.
    pub plugin_menu: *mut FuncItem,
    pub nb_items: c_int,
    /// Reserved; Notepad++ passes it through untouched.
    pub internal_data: c_int,
}

impl Default for NbFuncItem {
    fn default() -> Self {
        Self {
            name: [0; 64],
            plugin_menu: std::ptr::null_mut(),
            nb_items: 0,
            internal_data: 0,
        }
    }
}

/// The MSVC-decorated names Notepad++ looks for.
pub const SET_INFO_DECORATED: &[u8] = b"?setInfoCallback@@YAXU_NppPlugin_@@Z";
pub const GET_INFO_DECORATED: &[u8] = b"?getInfoCallback@@YAXPAUNbFuncItem_@@Z";

/// Plain C names, for plugins built `extern "C"` (the Dlang and Rust ones).
pub const SET_INFO_PLAIN: &[u8] = b"setInfoCallback";
pub const GET_INFO_PLAIN: &[u8] = b"getInfoCallback";

/// `void setInfoCallback(NppData)`
pub type SetInfoCallback = extern "C" fn(NppData);
/// `void getInfoCallback(NbFuncItem*)`
pub type GetInfoCallback = extern "C" fn(*mut NbFuncItem);

/// Read a NUL-terminated ASCII name out of one of the fixed char arrays.
pub fn array_str(a: &[c_char; 64]) -> String {
    let bytes: Vec<u8> = a
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Write a NUL-terminated ASCII name into one of the fixed char arrays.
/// Returns false when the text does not fit, leaving the array empty.
pub fn set_array_str(a: &mut [c_char; 64], s: &str) -> bool {
    for c in a.iter_mut() {
        *c = 0;
    }
    let bytes = s.as_bytes();
    if bytes.len() > 63 {
        return false;
    }
    for (i, b) in bytes.iter().enumerate() {
        a[i] = *b as c_char;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn structs_match_the_c_layout() {
        // These sizes are the ABI: a plugin compiled by MSVC and this host
        // must agree on them exactly.
        assert_eq!(size_of::<NppData>(), 24);
        // 64 name + 8 function pointer + three ints, padded up to the 8-byte
        // alignment the pointer forces.
        assert_eq!(size_of::<FuncItem>(), 88);
        assert_eq!(size_of::<NbFuncItem>(), 64 + 8 + 4 + 4);
        assert_eq!(align_of::<NppData>(), 8);
        assert_eq!(align_of::<NbFuncItem>(), 8);
    }

    fn align_of<T>() -> usize {
        std::mem::align_of::<T>()
    }

    #[test]
    fn names_round_trip_through_the_fixed_arrays() {
        let mut item = NbFuncItem::default();
        assert!(set_array_str(&mut item.name, "Converter"));
        assert_eq!(array_str(&item.name), "Converter");
        // 63 characters fit; 64 would leave no room for the NUL.
        assert!(set_array_str(&mut item.name, &"x".repeat(63)));
        assert_eq!(array_str(&item.name).len(), 63);
        assert!(!set_array_str(&mut item.name, &"y".repeat(64)));
        assert_eq!(
            array_str(&item.name),
            "",
            "a rejected write clears the array"
        );
    }

    #[test]
    fn an_empty_array_reads_as_an_empty_string() {
        let item = NbFuncItem::default();
        assert_eq!(array_str(&item.name), "");
    }

    #[test]
    fn non_utf8_bytes_survive_as_lossy_text() {
        let mut a = [0 as c_char; 64];
        a[0] = -1; // 0xff: not valid UTF-8
        a[1] = b'x' as c_char;
        let s = array_str(&a);
        assert!(s.contains('x'), "the readable part survives: {s:?}");
    }

    #[test]
    fn entry_point_names_are_the_decorated_ones() {
        assert_eq!(
            std::str::from_utf8(SET_INFO_DECORATED).unwrap(),
            "?setInfoCallback@@YAXU_NppPlugin_@@Z"
        );
        assert_eq!(
            std::str::from_utf8(GET_INFO_DECORATED).unwrap(),
            "?getInfoCallback@@YAXPAUNbFuncItem_@@Z"
        );
    }
}
