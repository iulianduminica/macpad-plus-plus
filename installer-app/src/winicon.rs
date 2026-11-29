//! The window's icon, once the window exists.
//!
//! The exe carries the brand icon, and Explorer, a pinned shortcut and
//! Add/Remove Programs all read it from the file. The **live window** does not:
//! winit registers its window class with `IDI_APPLICATION`, the generic tile,
//! and a window with no title bar still shows its class icon in the taskbar. So
//! Setup looked branded everywhere except in the one place the user was
//! watching while it ran.
//!
//! `WM_SETICON` overrides the class icon for this window. The icons come out of
//! the exe itself with `ExtractIconExW`, so there is no second copy of the art
//! to keep in step, and the sizes are the ones the `.ico` already contains.

use std::os::windows::ffi::OsStrExt;

use winapi::shared::windef::{HICON, HWND};
use winapi::um::shellapi::ExtractIconExW;
use winapi::um::winuser::{ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON};

/// Set the window's icon from this exe's own icon resource.
pub fn apply(hwnd: HWND) {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let mut wide: Vec<u16> = exe.as_os_str().encode_wide().collect();
    wide.push(0);

    // HICON is an opaque handle, and ExtractIconExW takes the addresses of two
    // of them. Typing them as HWND compiles and is wrong: the API writes icon
    // handles, not window handles.
    let mut big: HICON = std::ptr::null_mut();
    let mut small: HICON = std::ptr::null_mut();
    unsafe {
        // Index 0 asks for the exe's first icon group, the one the resource
        // script installed. A return of 0 means the exe has no icon, and then
        // there is nothing to set and the class icon stays.
        ExtractIconExW(wide.as_ptr(), 0, &mut big, &mut small, 1);
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as isize);
        }
        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big as isize);
        }
    }
}
