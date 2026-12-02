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

/// The layout a plugin passes to `NPPM_DMMREGASDCKDLG`, vendored from upstream's
/// Docking.h, now in `parity/upstream/Docking.h`. The field order and types are
/// the ABI: a plugin writes this struct in C++ and MacPad++ reads it, so the
/// layout is copied, not designed. Upstream's header gives each member a default;
/// a plugin that leaves one out delivers that value, and the Rust mirror uses the
/// same zero and null.
///
/// The header carries a note that matters to any implementation, and upstream
/// issue #18224 records plugin authors getting it wrong most often:
/// `pszModuleName` is REQUIRED and must be the plugin's own DLL file name, with
/// the `.dll` extension - not the panel's display title, not an arbitrary id.
/// The docking manager uses it to reload the plugin and re-dock the panel on the
/// next startup, and a wrong value silently loses the panel's position.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DockedWidgetData {
    /// The plugin's own dialog window. MacPad++ draws plugin panels with egui
    /// and has no child HWND to host, so the handle is recorded and reported,
    /// never reparented.
    pub h_client: *mut std::ffi::c_void,
    /// The panel's display name, shown in the tab.
    pub psz_name: *const u16,
    /// The command id that opens the dialog, matched against the plugin's own
    /// command list.
    pub dlg_id: std::ffi::c_int,
    /// The DWS_* mask: which optional fields are in use, and the default
    /// container the panel docks to.
    pub u_mask: std::ffi::c_uint,
    /// The tab icon, when DWS_ICONTAB is set.
    pub h_icon_tab: *mut std::ffi::c_void,
    /// Extra text for the tooltip, when DWS_ADDINFO is set.
    pub psz_add_info: *const u16,
    /// Internal: the floating position. Upstream tells plugins not to use it.
    pub rc_float: [std::ffi::c_int; 4],
    /// Internal: the previous container, for toggling float and dock.
    pub i_prev_cont: std::ffi::c_int,
    /// REQUIRED: the plugin's own DLL file name, as the header insists.
    pub psz_module_name: *const u16,
}

/// Decode a plugin's UTF-16 string, bounded.
///
/// A plugin's strings are not guaranteed terminated, so the read stops at a
/// ceiling: one malformed registration must not hang the UI thread. The bound is
/// generous because `DockedWidgetData` strings are panel names and module names,
/// not documents.
///
/// # Safety
///
/// `p` must be null, or readable as UTF-16 for at least as long as it takes to
/// reach a terminator or the ceiling.
pub unsafe fn wide_str(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    unsafe {
        while n < 4096 && *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// A docking registration, **copied** out of the plugin's memory while its
/// message is in flight.
///
/// The wire struct is not enough to keep. A plugin fills a `DockedWidgetData` on
/// its own stack, sends `NPPM_DMMREGASDCKDLG` with a pointer to it, and the
/// message is synchronous: when `SendMessageW` returns, the struct and every
/// string in it name a stack frame that no longer exists. A host that stores the
/// address and reads it on a later frame reads freed memory - in practice an
/// empty name, which makes it refuse a panel that was registered correctly. This
/// type owns its text, so the registration survives the call that carried it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DockRegistration {
    /// The plugin's window to adopt.
    pub client: isize,
    /// The panel's display name, for the tab.
    pub name: String,
    /// The plugin's DLL name, which upstream's header marks REQUIRED: the host
    /// needs it to reload the plugin and redock the panel.
    pub module: String,
    /// Extra tooltip text, when `DWS_ADDINFO` is set.
    pub add_info: String,
    /// The tab icon, when `DWS_ICONTAB` is set.
    pub icon: isize,
    /// The command id that opens this dialog.
    pub dlg_id: std::ffi::c_int,
    /// The `DWS_*` mask, including the default container.
    pub mask: std::ffi::c_uint,
    /// The floating position, internal to upstream's manager.
    pub rc_float: [std::ffi::c_int; 4],
    /// The previous container, for toggling float and dock.
    pub prev_cont: std::ffi::c_int,
}

impl DockRegistration {
    /// Read and own a plugin's registration.
    ///
    /// Returns `None` when the pointer is null, the name is empty, or no window
    /// is named: a panel with no name cannot be shown in a tab, and adopting an
    /// unnamed window is a leak.
    ///
    /// # Safety
    ///
    /// `data` must point to a `DockedWidgetData` that stays valid for the
    /// duration of this call, with UTF-16 strings valid for the same window.
    /// That is exactly what a plugin's `SendMessageW` gives, and it is why this
    /// is the only safe place to read the struct.
    pub unsafe fn read(data: *const DockedWidgetData) -> Option<Self> {
        if data.is_null() {
            return None;
        }
        let d = unsafe { std::ptr::read_unaligned(data) };
        let name = unsafe { wide_str(d.psz_name) };
        if name.is_empty() {
            return None;
        }
        if d.h_client.is_null() {
            return None;
        }
        Some(Self {
            client: d.h_client as isize,
            name,
            module: unsafe { wide_str(d.psz_module_name) },
            add_info: unsafe { wide_str(d.psz_add_info) },
            icon: d.h_icon_tab as isize,
            dlg_id: d.dlg_id,
            mask: d.u_mask,
            rc_float: d.rc_float,
            prev_cont: d.i_prev_cont,
        })
    }
}

/// The DWS_* mask bits, from the vendored header.
pub const DWS_ICONTAB: std::ffi::c_uint = 0x0000_0001;
pub const DWS_ICONBAR: std::ffi::c_uint = 0x0000_0002;
pub const DWS_ADDINFO: std::ffi::c_uint = 0x0000_0004;
pub const DWS_USEOWNDARKMODE: std::ffi::c_uint = 0x0000_0008;

#[cfg(test)]
mod docking_layout_tests {
    use super::DockedWidgetData;
    use std::mem::{align_of, offset_of, size_of};

    /// The struct is written by a C++ plugin and read here, so the layout is the
    /// contract. A field added, reordered or retyped in Rust silently reads the
    /// plugin's data from the wrong bytes - the panel opens with a garbage name
    /// and no message says so. The offsets below are what MSVC's C++ ABI gives
    /// this declaration on x64: HWND 8, pointer 8, int 4 + pad, UINT 4, HICON 8,
    /// pointer 8, RECT 16, int 4, pad 4, pointer 8 = 72 bytes, align 8.
    #[test]
    fn the_docked_widget_layout_matches_the_c_abi() {
        assert_eq!(size_of::<DockedWidgetData>(), 72);
        assert_eq!(align_of::<DockedWidgetData>(), 8);
        assert_eq!(offset_of!(DockedWidgetData, h_client), 0);
        assert_eq!(offset_of!(DockedWidgetData, psz_name), 8);
        assert_eq!(offset_of!(DockedWidgetData, dlg_id), 16);
        assert_eq!(offset_of!(DockedWidgetData, u_mask), 20);
        assert_eq!(offset_of!(DockedWidgetData, h_icon_tab), 24);
        assert_eq!(offset_of!(DockedWidgetData, psz_add_info), 32);
        assert_eq!(offset_of!(DockedWidgetData, rc_float), 40);
        assert_eq!(offset_of!(DockedWidgetData, i_prev_cont), 56);
        assert_eq!(offset_of!(DockedWidgetData, psz_module_name), 64);
    }
}

#[cfg(test)]
mod registration_tests {
    use super::{DockRegistration, DockedWidgetData, wide_str};
    use std::ffi::c_void;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The registration has to outlive the plugin's stack frame, because that is
    /// the lifetime the host's docking path works with: the message is answered
    /// during `SendMessageW`, and the panel is adopted on a later frame.
    ///
    /// This is the regression test for a docking path that adopted nothing. The
    /// host kept the `DockedWidgetData*` and read it later; by then the name
    /// decoded to an empty string, and the panel was refused - with no message
    /// saying so. A type that stored the pointer, instead of the text, fails
    /// here: the struct and its strings are out of scope at the assertions.
    #[test]
    fn a_registration_owns_its_text_after_the_plugin_frame_is_gone() {
        let reg = {
            let name = wide("Test Panel");
            let module = wide("macpad_test_plugin.dll");
            let add = wide("extra tooltip");
            let data = DockedWidgetData {
                h_client: 0x1234 as *mut c_void,
                psz_name: name.as_ptr(),
                dlg_id: 1,
                u_mask: 1 << 28,
                h_icon_tab: 0x99 as *mut c_void,
                psz_add_info: add.as_ptr(),
                rc_float: [10, 20, 310, 200],
                i_prev_cont: 0,
                psz_module_name: module.as_ptr(),
            };
            // Read while the struct is alive - the contract's whole point.
            unsafe { DockRegistration::read(&data) }.expect("a valid registration")
        };
        assert_eq!(reg.name, "Test Panel", "the name is owned, not pointed at");
        assert_eq!(reg.module, "macpad_test_plugin.dll");
        assert_eq!(reg.add_info, "extra tooltip");
        assert_eq!(
            reg.client, 0x1234,
            "the window to adopt travels as a number"
        );
        assert_eq!(reg.icon, 0x99);
        assert_eq!(reg.dlg_id, 1);
        assert_eq!(reg.mask, 1 << 28, "CONT_RIGHT shifted 28");
        assert_eq!(reg.rc_float, [10, 20, 310, 200]);
    }

    #[test]
    fn a_registration_with_no_name_or_no_window_is_refused() {
        let name = wide("");
        let module = wide("m.dll");
        let data = DockedWidgetData {
            h_client: 0x1234 as *mut c_void,
            psz_name: name.as_ptr(),
            psz_module_name: module.as_ptr(),
            ..Default::default()
        };
        assert!(
            unsafe { DockRegistration::read(&data) }.is_none(),
            "a nameless panel cannot be shown in a tab"
        );

        let named = wide("Panel");
        let no_window = DockedWidgetData {
            h_client: std::ptr::null_mut(),
            psz_name: named.as_ptr(),
            psz_module_name: module.as_ptr(),
            ..Default::default()
        };
        assert!(
            unsafe { DockRegistration::read(&no_window) }.is_none(),
            "a panel with no window is not a panel"
        );
        assert!(
            unsafe { DockRegistration::read(std::ptr::null()) }.is_none(),
            "a null struct is not a registration"
        );
    }

    #[test]
    fn an_unterminated_plugin_string_is_stopped_by_the_ceiling() {
        // No terminator at all: the decoder must return in bounded time.
        let s = vec![0x41u16; 9000];
        let got = unsafe { wide_str(s.as_ptr()) };
        assert_eq!(got.chars().count(), 4096, "the read stops at the ceiling");
        assert_eq!(unsafe { wide_str(std::ptr::null()) }, "");
    }
}
