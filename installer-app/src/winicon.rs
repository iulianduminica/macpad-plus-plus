//! The window's icon, once the window exists.
//!
//! The exe carries the brand icon, and Explorer, a pinned shortcut and
//! Add/Remove Programs all read it from the file. The running window did not.
//! winit registers its window class with `IDI_APPLICATION`, the stock tile, and
//! a window with no title bar still shows that tile in the taskbar. So Setup
//! looked branded everywhere except the one place the user was watching while
//! it ran.
//!
//! Two calls are needed, and the second is the one that matters:
//!
//!   - `WM_SETICON` sets the icon on the window. It updates the caption and the
//!     alt-tab tile. It does **not** move the taskbar button — that was the
//!     assumption the first version made, and the user's screenshot disproved
//!     it.
//!   - `SetClassLongPtrW(GCLP_HICON, ...)` replaces the class icon, and that is
//!     what the taskbar button is drawn from.
//!
//! The icons come out of the exe itself with `ExtractIconExW`, so there is no
//! second copy of the artwork to keep in step, and the sizes are the ones the
//! `.ico` already carries.
//!
//! `SWP_FRAMECHANGED` goes afterwards because the shell caches the button when
//! the window is created; without a frame change the new class icon can sit
//! unused until the window is resized.

use std::os::windows::ffi::OsStrExt;

use winapi::shared::windef::{HICON, HWND};
use winapi::um::shellapi::ExtractIconExW;
use winapi::um::winuser::{
    GCLP_HICON, GCLP_HICONSM, ICON_BIG, ICON_SMALL, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetClassLongPtrW, SetWindowPos, WM_SETICON,
};

/// Give this window, and its window class, the icon the exe carries.
pub fn apply(hwnd: HWND) {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let mut wide: Vec<u16> = exe.as_os_str().encode_wide().collect();
    wide.push(0);

    // HICON is an opaque handle, and ExtractIconExW takes a pointer to one.
    // Typing the locals as `*mut HICON` compiles and is wrong: the API writes
    // the handles into the two addresses passed.
    let mut big: HICON = std::ptr::null_mut();
    let mut small: HICON = std::ptr::null_mut();
    unsafe {
        // Index 0 asks for the exe's first icon group, the one the resource
        // script installed. A return of 0 means the exe has no icon, and then
        // there is nothing to set and the class icon stays.
        if ExtractIconExW(wide.as_ptr(), 0, &mut big, &mut small, 1) == 0 {
            return;
        }
        // The window: the caption and the alt-tab tile.
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as isize);
        }
        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big as isize);
        }
        // The class: the taskbar button. This is the call that fixes what the
        // user saw.
        if !big.is_null() {
            SetClassLongPtrW(hwnd, GCLP_HICON, big as isize);
        }
        if !small.is_null() {
            SetClassLongPtrW(hwnd, GCLP_HICONSM, small as isize);
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );
    }
}
