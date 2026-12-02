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

/// A real plugin's docking registration, read off the wire.
///
/// The docking contract is one message: the plugin sends `NPPM_DMMREGASDCKDLG`
/// to the handle it was given in `NppData`, with a `DockedWidgetData*` as the
/// lParam, and the host reads the struct during that call. Everything tested so
/// far built the struct on the host's side, which proves the host's decoding and
/// nothing about what a plugin sends.
///
/// So this test is the editor: a window of ours, subclassed to record what
/// arrives, driven by the plugin's own command function. The assertions are
/// about the bytes the plugin produced - the window to dock, its name, its
/// module, the command id that opens it, and the edge it asked for.
///
/// The struct is decoded **inside** the window procedure, not afterwards.
/// `DockedWidgetData` lives on the plugin's stack for the duration of
/// `SendMessageW`, which is synchronous: by the time `invoke` returns, the
/// pointer names a frame that no longer exists. Reading it later would be a
/// use-after-free that usually passes - the worst kind of test to believe.
#[cfg(windows)]
#[test]
fn a_real_plugin_registers_a_docking_panel() {
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use macpad_plugins::abi::DockedWidgetData;
    use macpad_plugins::messages::NPPM_DMMREGASDCKDLG;
    use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
    use winapi::shared::windef::HWND;
    use winapi::um::winuser::{
        CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetParent,
        SetWindowLongPtrW, WS_OVERLAPPED,
    };

    /// The window-procedure pointer `CallWindowProcW` wants, spelled here because
    /// winapi 0.3 keeps it inside the function signatures.
    type WndProc = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

    /// What the plugin asked the host to adopt, copied out while it was valid.
    #[derive(Clone, Debug)]
    struct Seen {
        client: usize,
        name: String,
        module: String,
        dlg_id: i32,
        mask: u32,
    }

    static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
    static OLD_PROC: AtomicIsize = AtomicIsize::new(0);

    fn wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        unsafe {
            let mut n = 0;
            // A plugin's string is not guaranteed terminated; a bounded read
            // keeps a malformed registration from hanging the test.
            while n < 4096 && *p.add(n) != 0 {
                n += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        }
    }

    unsafe extern "system" fn capture(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg == NPPM_DMMREGASDCKDLG && lp != 0 {
                // Read the plugin's struct here, while its frame is alive.
                let data = std::ptr::read_unaligned(lp as *const DockedWidgetData);
                if let Ok(mut q) = SEEN.lock() {
                    q.push(Seen {
                        client: data.h_client as usize,
                        name: wide(data.psz_name),
                        module: wide(data.psz_module_name),
                        dlg_id: data.dlg_id,
                        mask: data.u_mask,
                    });
                }
            }
            let old = OLD_PROC.load(Ordering::SeqCst);
            if old != 0 {
                CallWindowProcW(
                    Some(std::mem::transmute::<isize, WndProc>(old)),
                    hwnd,
                    msg,
                    wp,
                    lp,
                )
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
    }

    let Some(path) = dll() else {
        eprintln!(
            "skipping: MACPAD_TEST_PLUGIN_DLL is unset. Build the test plugin with \
             tools\\test-plugins.ps1"
        );
        return;
    };

    // The editor, as far as the plugin is concerned: a real window, so the
    // registration travels over a real SendMessageW. `STATIC` is a system class,
    // so the test registers nothing of its own.
    fn mk(class: &str, title: &str) -> isize {
        let cls: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
        let nam: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let h = CreateWindowExW(
                0,
                cls.as_ptr(),
                nam.as_ptr(),
                WS_OVERLAPPED,
                -32000,
                -32000,
                600,
                400,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            assert!(!h.is_null(), "the OS refused to make the owner window");
            h as isize
        }
    }

    let owner = mk("STATIC", "TestEditorForDocking");
    // Coerce to a function pointer before casting: a fn *item* cast straight to
    // an integer is what clippy refuses, and the coercion spells out what is
    // happening - an address handed to Win32 as a window procedure.
    let proc: WndProc = capture;
    let addr = proc as usize;
    let old = unsafe { SetWindowLongPtrW(owner as HWND, GWLP_WNDPROC, addr as isize) };
    assert_ne!(old, 0, "subclassing the owner window failed");
    OLD_PROC.store(old, Ordering::SeqCst);

    let data = NppData {
        npp_handle: owner as *mut c_void,
        scintilla_main_handle: std::ptr::null_mut(),
        scintilla_second_handle: std::ptr::null_mut(),
    };

    let mut host = PluginHost::new(data);
    let idx = host.load(&path).expect("load and handshake");
    assert_eq!(
        SEEN.lock().map(|q| q.len()).unwrap_or(0),
        0,
        "no panel may be registered before a command runs"
    );

    // The command is the trigger: this is the path the feature is reached by.
    assert!(host.invoke(idx, 0), "the panel command ran");

    let seen: Vec<Seen> = SEEN.lock().expect("the record lock").clone();
    assert_eq!(
        seen.len(),
        1,
        "the plugin sent NPPM_DMMREGASDCKDLG to the handle it was given"
    );
    let one = &seen[0];
    assert_ne!(one.client, 0, "the plugin named the window to dock");
    assert_eq!(
        one.name, "Test Panel",
        "the tab's text, sent as the plugin's own UTF-16 string"
    );
    assert_eq!(
        one.module, "macpad_test_plugin.dll",
        "the module the header insists on, needed to reload the plugin and redock"
    );
    assert_eq!(one.dlg_id, 1, "the command id that opens this dialog");
    assert_eq!(
        one.mask,
        1 << 28,
        "CONT_RIGHT shifted 28: the panel asks for the right edge"
    );

    // The panel's window is a child of the editor, which is what a host
    // reparents into a panel column.
    let parent = unsafe { GetParent(one.client as HWND) } as isize;
    assert_eq!(
        parent, owner,
        "the plugin's panel window is the editor's child"
    );

    // The same command run again must not stack a second panel in the column:
    // the plugin's own account of its window is unchanged, and no second
    // registration went out.
    assert!(host.invoke(idx, 0), "the panel command ran again");
    let again = SEEN.lock().expect("the record lock").len();
    assert_eq!(again, 1, "a second command did not register a second panel");
    let lib2 = unsafe { Library::new(&path).expect("open the plugin module again") };
    let panel_hwnd: Symbol<extern "C" fn() -> usize> = sym(&lib2, "macpad_test_plugin_panel_hwnd");
    assert_eq!(
        panel_hwnd(),
        one.client,
        "the plugin keeps one panel window, not one per click"
    );

    let old = OLD_PROC.swap(0, Ordering::SeqCst);
    unsafe {
        SetWindowLongPtrW(owner as HWND, GWLP_WNDPROC, old);
        DestroyWindow(one.client as HWND);
        DestroyWindow(owner as HWND);
    }
    let _ = host.plugins().len();
}
