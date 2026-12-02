// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! A plugin built to the Notepad++ C ABI, used to test the host.
//!
//! It exports the MSVC-decorated entry points a real plugin exports, answers
//! the handshake with a name and two commands, and exposes plain C functions
//! the test can call to check what happened: whether `setInfoCallback` ran,
//! which window handle it received, and how many times a command was invoked.
//!
//! Build it and run the host against it:
//!
//! ```sh
//! powershell -ExecutionPolicy Bypass -File tools\test-plugins.ps1
//! ```

use std::ffi::c_int;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

use macpad_plugins::abi::{FuncItem, NbFuncItem, NppData, set_array_str};

/// The fixture's docking panel, Windows only: a real window, registered with
/// the host the way a plugin's `run_dlgCmd` does it.
#[cfg(windows)]
mod panel;

/// Bit 0: `setInfoCallback` ran. Bit 1: `getInfoCallback` ran.
static STATE: AtomicI32 = AtomicI32::new(0);
static NPP_HANDLE: AtomicUsize = AtomicUsize::new(0);
static SCI_MAIN: AtomicUsize = AtomicUsize::new(0);
static INVOCATIONS: AtomicI32 = AtomicI32::new(0);

extern "C" fn hello() {
    INVOCATIONS.fetch_add(1, Ordering::SeqCst);
    // The command that opens the panel. A plugin does this from its own command
    // function, on the host's thread, so the fixture does too: that is the path
    // the docking code is reached by, and a panel created anywhere else proves
    // something the feature does not do.
    #[cfg(windows)]
    panel::register(NPP_HANDLE.load(Ordering::SeqCst));
}

extern "C" fn also_hello() {
    INVOCATIONS.fetch_add(1, Ordering::SeqCst);
}

fn build_menu() -> Box<[FuncItem]> {
    let mut a = FuncItem::default();
    set_array_str(&mut a.item_name, "Test Plugin: Hello");
    a.p_func = Some(hello);
    a.cmd_idx = 1;
    a.menu_position = 1;

    let mut b = FuncItem::default();
    set_array_str(&mut b.item_name, "Test Plugin: Also");
    b.p_func = Some(also_hello);
    b.cmd_idx = 2;
    b.menu_position = 1;

    vec![a, b].into_boxed_slice()
}

/// The command table. It must outlive the handshake, so it lives in a static
/// `OnceLock` — the host keeps a raw pointer into it.
fn menu() -> &'static [FuncItem] {
    static MENU: OnceLock<Box<[FuncItem]>> = OnceLock::new();
    MENU.get_or_init(build_menu)
}

fn set_info(data: NppData) {
    NPP_HANDLE.store(data.npp_handle as usize, Ordering::SeqCst);
    SCI_MAIN.store(data.scintilla_main_handle as usize, Ordering::SeqCst);
    STATE.fetch_or(1, Ordering::SeqCst);
}

fn get_info(out: *mut NbFuncItem) {
    if out.is_null() {
        return;
    }
    // Safety: the host passes a valid, writable NbFuncItem.
    unsafe {
        set_array_str(&mut (*out).name, "Test Plugin");
        (*out).plugin_menu = menu().as_ptr() as *mut FuncItem;
        (*out).nb_items = menu().len() as c_int;
        (*out).internal_data = 0;
    }
    STATE.fetch_or(2, Ordering::SeqCst);
}

// The decorated names are what Notepad++ resolves; a plugin built with MSVC
// exports exactly these.
#[unsafe(export_name = "?setInfoCallback@@YAXU_NppPlugin_@@Z")]
pub extern "C" fn set_info_callback_decorated(data: NppData) {
    set_info(data);
}

#[unsafe(export_name = "?getInfoCallback@@YAXPAUNbFuncItem_@@Z")]
pub extern "C" fn get_info_callback_decorated(out: *mut NbFuncItem) {
    get_info(out);
}

// Plain C names, for hosts that look those up instead.
#[unsafe(no_mangle)]
pub extern "C" fn setInfoCallback(data: NppData) {
    set_info(data);
}

#[unsafe(no_mangle)]
pub extern "C" fn getInfoCallback(out: *mut NbFuncItem) {
    get_info(out);
}

// ---- observation points for the test -----------------------------------

/// Bit 0 set once `setInfoCallback` ran, bit 1 once `getInfoCallback` ran.
#[unsafe(no_mangle)]
pub extern "C" fn macpad_test_plugin_state() -> c_int {
    STATE.load(Ordering::SeqCst)
}

/// The `_nppHandle` the plugin was given.
#[unsafe(no_mangle)]
pub extern "C" fn macpad_test_plugin_npp_handle() -> usize {
    NPP_HANDLE.load(Ordering::SeqCst)
}

/// The `_scintillaMainHandle` the plugin was given.
#[unsafe(no_mangle)]
pub extern "C" fn macpad_test_plugin_sci_handle() -> usize {
    SCI_MAIN.load(Ordering::SeqCst)
}

/// How many times a command function has been called.
#[unsafe(no_mangle)]
pub extern "C" fn macpad_test_plugin_invocations() -> c_int {
    INVOCATIONS.load(Ordering::SeqCst)
}

/// The panel's window: 0 before the command runs, the `HWND` after. The test
/// checks the registration by reading the message the plugin sent, and this is
/// the handle it expects to find inside the struct.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "C" fn macpad_test_plugin_panel_hwnd() -> usize {
    panel::hwnd()
}
