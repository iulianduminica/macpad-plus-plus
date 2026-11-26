// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end plugin host test against a real DLL.
//!
//! Needs the test plugin built first:
//!
//! ```sh
//! powershell -ExecutionPolicy Bypass -File tools\test-plugins.ps1
//! ```
//!
//! which builds the cdylib and points `MACPAD_TEST_PLUGIN_DLL` at it. Without
//! that variable the test reports what it is waiting for and passes, so a plain
//! `cargo test` on a machine with no plugin built stays green.

use std::ffi::{CString, c_void};
use std::path::PathBuf;

use libloading::{Library, Symbol};
use macpad_plugins::PluginHost;
use macpad_plugins::abi::NppData;

fn dll() -> Option<PathBuf> {
    let var = std::env::var_os("MACPAD_TEST_PLUGIN_DLL")?;
    let path = PathBuf::from(var);
    path.is_file().then_some(path)
}

fn sym<'a, S>(lib: &'a Library, name: &str) -> Symbol<'a, S> {
    unsafe { lib.get(CString::new(name).unwrap().as_bytes()) }.expect("symbol present")
}

#[test]
fn handshake_with_a_real_plugin_dll() {
    let Some(path) = dll() else {
        eprintln!(
            "skipping: MACPAD_TEST_PLUGIN_DLL is unset. Build the test plugin with \
             tools\\test-plugins.ps1"
        );
        return;
    };

    // A recognisable fake handle, so the test can prove the plugin received it.
    const NPP: usize = 0x1234_5678;
    const SCI: usize = 0x0000_00ab;
    let data = NppData {
        npp_handle: NPP as *mut c_void,
        scintilla_main_handle: SCI as *mut c_void,
        scintilla_second_handle: std::ptr::null_mut(),
    };

    let mut host = PluginHost::new(data);
    let idx = host.load(&path).expect("load and handshake");

    assert_eq!(host.plugins()[idx].name, "Test Plugin");
    assert_eq!(host.plugins()[idx].commands.len(), 2);
    assert_eq!(
        host.plugins()[idx].commands[0].name,
        "Test Plugin: Hello",
        "the command table is read from the plugin"
    );
    assert_eq!(host.plugins()[idx].commands[0].cmd_idx, 1);
    assert!(!host.plugins()[idx].commands[0].scintilla_cmd);

    // The plugin's own account of the handshake.
    let lib = unsafe { Library::new(&path) }.expect("open the same module");
    let state: Symbol<extern "C" fn() -> i32> = sym(&lib, "macpad_test_plugin_state");
    assert_eq!(state(), 3, "both entry points ran");
    let got_npp: Symbol<extern "C" fn() -> usize> = sym(&lib, "macpad_test_plugin_npp_handle");
    assert_eq!(got_npp(), NPP, "the plugin received the NppData handles");
    let got_sci: Symbol<extern "C" fn() -> usize> = sym(&lib, "macpad_test_plugin_sci_handle");
    assert_eq!(got_sci(), SCI);

    // Invoking a command runs the plugin's function.
    let inv: Symbol<extern "C" fn() -> i32> = sym(&lib, "macpad_test_plugin_invocations");
    assert_eq!(inv(), 0, "nothing invoked yet");
    assert!(host.invoke(idx, 0));
    assert!(host.invoke(idx, 1));
    assert_eq!(inv(), 2, "both commands ran in the plugin");
    assert!(!host.invoke(idx, 99), "an out-of-range command is refused");

    // The Plugins menu is built from what the handshake returned.
    let items = host.menu_items();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].2, "Test Plugin: Hello");

    drop(host);
    drop(lib);
}
