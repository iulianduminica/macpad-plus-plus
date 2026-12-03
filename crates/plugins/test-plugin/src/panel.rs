// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! A docking panel, made by the fixture and registered with the host.
//!
//! The rest of this crate proves the handshake: names, commands, handles. What
//! it has never proved is the docking half of the ABI, which is the half the
//! panel feature depends on - and the vendored plugin fixtures cannot cover it,
//! because they speak the legacy interface and export no `setInfoCallback`. So
//! the fixture makes a panel of its own: a real window, a `DockedWidgetData`
//! filled the way a plugin fills it, and the `NPPM_DMMREGASDCKDLG` message to
//! the handle the host gave us.
//!
//! Two things this deliberately does not do:
//!
//! * It does not create the window on a thread of its own. Notepad++ plugins
//!   create panel windows on the UI thread, from a command, and this runs inside
//!   the host's process on the host's thread - so it inherits that. A window
//!   created on a thread with no message loop is a panel that paints once and
//!   then freezes, and a fixture that does that hides the bug instead of finding
//!   it.
//! * It does not register twice. The `X` on a docked tab closes a panel, and
//!   opening the command again must produce one window, not two stacked in the
//!   same column - which is what a plugin that ignores its own state does.

use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use macpad_plugins::abi::DockedWidgetData;
use macpad_plugins::messages::{NPPM_DMMREGASDCKDLG, NPPM_DMMSHOW};

use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::{HBRUSH, HWND, RECT};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::winuser::{
    BeginPaint, COLOR_WINDOW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DrawTextW,
    EndPaint, FillRect, GetClientRect, GetSysColorBrush, IDC_ARROW, LoadCursorW, PAINTSTRUCT,
    RegisterClassW, SendMessageW, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_CHILD,
    WS_VISIBLE,
};

/// Named so a person inspecting the panel with a spy tool can see where the
/// window came from.
const CLASS_NAME: &str = "MacPadTestPluginPanel";
const TITLE: &str = "Test Plugin panel";
const BODY: &str = "Test Plugin panel: a docked window made by the fixture.";

static CLASS: Once = Once::new();
static CLASS_FAILED: AtomicBool = AtomicBool::new(false);

/// The panel's window, 0 when there is none.
static PANEL_HWND: AtomicUsize = AtomicUsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // Painted by hand, not with a control: the point is a plugin's own
            // window, drawn by the plugin, that the host reparents.
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
                let dc = BeginPaint(hwnd, &mut ps);
                if !dc.is_null() {
                    let mut rc = std::mem::zeroed::<RECT>();
                    GetClientRect(hwnd, &mut rc);
                    FillRect(dc, &rc, GetSysColorBrush(COLOR_WINDOW) as HBRUSH);
                    let text = wide(BODY);
                    let mut box_rc = rc;
                    box_rc.top += 8;
                    box_rc.left += 8;
                    // Format 0: draw left-aligned, no wrapping flags.
                    DrawTextW(dc, text.as_ptr(), -1, &mut box_rc, 0);
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_DESTROY => {
                PANEL_HWND.store(0, Ordering::SeqCst);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe fn register_class() -> bool {
    CLASS.call_once(|| {
        unsafe {
            let name = wide(CLASS_NAME);
            let cls = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(std::ptr::null()),
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: GetSysColorBrush(COLOR_WINDOW),
                lpszMenuName: std::ptr::null(),
                lpszClassName: name.as_ptr(),
            };
            if RegisterClassW(&cls) == 0 {
                CLASS_FAILED.store(true, Ordering::Relaxed);
            }
            // RegisterClassW copies the string, so `name` may drop here.
        }
    });
    !CLASS_FAILED.load(Ordering::Relaxed)
}

/// Create the panel and register it with the host. Returns the window, or 0 when
/// no window could be made.
///
/// `npp` is the handle the host handed over in `NppData`: the editor window.
/// Registering is a `SendMessageW` to it, exactly as a plugin's `run_dlgCmd`
/// does, and the host reads the struct during that call - which is why the
/// strings can live on this stack.
/// The container index to ask for: 0 left, 1 right (the default), 2 top,
/// 3 bottom, read from `MACPAD_TEST_PANEL_EDGE`.
///
/// Read at registration, not at load, so one DLL serves every edge: run the
/// editor with the variable set to `top` and the panel arrives at the top. The
/// top and bottom paths of the host - the strip, the column it reserves, the
/// drag zones - had only ever been met by a panel asking for a side edge, and a
/// fixture that can ask for only one of four cannot cover them.
fn requested_edge() -> u32 {
    let v = std::env::var("MACPAD_TEST_PANEL_EDGE")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match v.as_str() {
        "left" => 0,
        "top" => 2,
        "bottom" => 3,
        _ => 1,
    }
}

pub fn register(npp: usize) -> usize {
    if npp == 0 {
        return 0;
    }
    // A handle is not a window. The host passes the editor's `HWND`, and a test
    // can pass a number that only looks like one - the handshake test hands the
    // plugin `0x12345678` to prove the handles travel. `IsWindow` is the check a
    // plugin has available, and taking it means a fixture never builds a panel
    // owned by a window that does not exist: that window would be created
    // top-level and orphaned, and the static below would then remember a handle
    // no host ever adopted - which is exactly the cross-test interference this
    // fixture ran into the first time.
    if unsafe { winapi::um::winuser::IsWindow(npp as HWND) } == 0 {
        return 0;
    }
    let live = PANEL_HWND.load(Ordering::SeqCst);
    if live != 0 {
        return live;
    }
    unsafe {
        if !register_class() {
            return 0;
        }
        let cls = wide(CLASS_NAME);
        let title = wide(TITLE);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            260,
            180,
            npp as HWND,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return 0;
        }
        PANEL_HWND.store(hwnd as usize, Ordering::SeqCst);

        // CONT_RIGHT (1) shifted 28: the panel asks for the right edge, so a
        // host that decodes the container bits off by one shows it on the left,
        // and a test can see that.
        let mut data = DockedWidgetData {
            h_client: hwnd as *mut c_void,
            dlg_id: 1,
            u_mask: requested_edge() << 28,
            ..Default::default()
        };
        let name = wide("Test Panel");
        let module = wide("macpad_test_plugin.dll");
        data.psz_name = name.as_ptr();
        data.psz_module_name = module.as_ptr();
        SendMessageW(
            npp as HWND,
            NPPM_DMMREGASDCKDLG,
            0,
            &data as *const DockedWidgetData as LPARAM,
        );

        // Registering adopts the window; showing it is a second message, and a
        // plugin that sends only the first has a panel the host owns and nobody
        // can see. Notepad++ keeps the two apart - NPPM_DMMREGASDCKDLG takes the
        // struct, NPPM_DMMSHOW takes the handle in the lParam, wParam 0 - and the
        // host reads the handle from the same place, so the fixture follows both.
        SendMessageW(npp as HWND, NPPM_DMMSHOW, 0, hwnd as LPARAM);
        hwnd as usize
    }
}

/// The panel's window, for a test to check.
pub fn hwnd() -> usize {
    PANEL_HWND.load(Ordering::SeqCst)
}
