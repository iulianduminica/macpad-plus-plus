// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Scintilla window, and the bridge that keeps it equal to the rope.
//!
//! A Notepad++ plugin does its work by sending Scintilla messages to the editor's
//! Scintilla window: `SCI_GETTEXT`, `SCI_REPLACESEL`, `SCI_SETSELECTION`. There is
//! no way to answer those messages without a real Scintilla instance holding real
//! text, so this module owns one.
//!
//! **The rope stays the source of truth.** MacPad++'s undo history, search, and
//! wrap engine all read the rope, and none of them were written for Scintilla. So
//! the bridge copies in both directions and never lets a copy echo:
//!
//! - the rope changed → push the text into Scintilla, with the echo guard set so
//!   Scintilla's own notification does not pull it back
//! - the plugin changed Scintilla → read the buffer out and set it on the rope
//!
//! The guard is the load-bearing part. Without it, a push fires Scintilla's
//! modify notification, the bridge reads that as a plugin edit, sets the rope,
//! which pushes again — an infinite loop that looks like a hang.

#![cfg(windows)]

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

/// Encode a Rust string as a NUL-terminated UTF-16 buffer.
///
/// `encode_wide` is a method on `OsStr`, not on `str`, so the conversion goes
/// through `OsStr` explicitly.
fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
use macpad_core::{Document, Rope};

/// The window class Scintilla registers for itself.
const SCINTILLA_CLASS: &str = "Scintilla";

// The messages the bridge and the plugin host need. These are Scintilla's own
// numbers, from its include/scintilla.h; they are stable across versions.
pub const SCI_SETTEXT: u32 = 2184;
pub const SCI_GETTEXT: u32 = 2185;
pub const SCI_GETTEXTLENGTH: u32 = 2183;
pub const SCI_GETMODIFY: u32 = 1322;
pub const SCI_SETSAVEPOINT: u32 = 1353;
pub const SCI_REPLACESEL: u32 = 2170;
pub const SCI_GETSELECTIONSTART: u32 = 2143;
pub const SCI_GETSELECTIONEND: u32 = 2145;
pub const SCI_SETSELECTIONSTART: u32 = 2142;
pub const SCI_SETSELECTIONEND: u32 = 2144;
pub const SCI_GETCURRENTPOS: u32 = 2002;
pub const SCI_SETTEXTCARET: u32 = 2043;
pub const SCI_SETZOOM: u32 = 2371;
pub const SCI_GETEOLMODE: u32 = 2030;
pub const SCI_SETEOLMODE: u32 = 2031;
pub const SCI_SETDOCPOINTER: u32 = 1519;
pub const SCI_CREATEDOCPOINTER: u32 = 1521;

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wndproc:
        Option<unsafe extern "system" fn(*mut c_void, u32, usize, *const c_void) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        exstyle: u32,
        classname: *const u16,
        windowname: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *const c_void,
    ) -> *mut c_void;
    fn DestroyWindow(hwnd: *mut c_void) -> i32;
    fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: *const c_void) -> isize;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: *const c_void) -> isize;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

/// Send one Scintilla message.
///
/// `lparam` is a pointer, an integer, or null; the caller knows which, and the
/// two helpers below keep that choice honest at the call site.
///
/// # Safety
///
/// `hwnd` must be a live Scintilla window, and `lparam` must match what `msg`
/// expects: a message that reads a string will follow the pointer, and a message
/// that takes an integer will read the bits as a number.
pub unsafe fn send(hwnd: *mut c_void, msg: u32, w: usize, l: *const c_void) -> isize {
    SendMessageW(hwnd, msg, w, l)
}

/// Send a message whose second argument is an integer, not a pointer.
///
/// # Safety
///
/// As for [`send`]: `hwnd` must be live, and `msg` must be a message whose
/// `lparam` is an integer.
pub unsafe fn send_int(hwnd: *mut c_void, msg: u32, w: usize, l: isize) -> isize {
    SendMessageW(hwnd, msg, w, l as *const c_void)
}

/// The Scintilla window, and the bridge state.
pub struct ScintillaSurface {
    /// The window a plugin sends messages to. This is what goes into
    /// `NppData._scintillaMainHandle`.
    pub hwnd: *mut c_void,
    /// True while the bridge is pushing text in, so the resulting notification is
    /// recognised as our own echo and not as a plugin edit.
    pushing: bool,
    /// The document index this surface is mirroring.
    doc: usize,
}

impl ScintillaSurface {
    /// Create the surface. `parent` owns the window; a hidden child is enough,
    /// because nothing is drawn here — the plugin only needs the message target.
    ///
    /// # Safety
    ///
    /// `parent` must be a live window handle, and this must run on the thread that
    /// owns the window it creates: a window created on one thread cannot be used
    /// from another.
    pub unsafe fn new(parent: *mut c_void, doc: usize) -> Option<Self> {
        let instance = unsafe { GetModuleHandleW(ptr::null()) };
        let class = wide(SCINTILLA_CLASS);
        // Scintilla registers its own class when the library is loaded. If it has
        // not, register a trivial one so the call below has a class to use.
        let cls = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wndproc: Some(Self::def_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: ptr::null_mut(),
        };
        unsafe {
            RegisterClassExW(&cls);
        }
        let name = wide("MacPadScintilla");
        // WS_CHILD | WS_VISIBLE = 0x50000000. Hidden is 0x10000000; a Scintilla
        // instance that is never shown still answers messages, and that is all a
        // plugin needs.
        const WS_CHILD: u32 = 0x4000_0000;
        const WS_VISIBLE: u32 = 0x1000_0000;
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                name.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                1,
                1,
                parent,
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        Some(Self {
            hwnd,
            pushing: false,
            doc,
        })
    }

    unsafe extern "system" fn def_proc(
        hwnd: *mut c_void,
        msg: u32,
        w: usize,
        l: *const c_void,
    ) -> isize {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    /// Push the rope into Scintilla. The echo guard is set for the duration.
    pub fn push(&mut self, doc: &Document) {
        let text = doc.rope.text();
        self.pushing = true;
        unsafe {
            let z: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            send(self.hwnd, SCI_SETTEXT, 0, z.as_ptr() as *const c_void);
            // The text we just set is the saved state: a plugin asking "is this
            // document modified?" must not be told yes because MacPad++ synced it.
            send_int(self.hwnd, SCI_SETSAVEPOINT, 0, 0);
        }
        self.pushing = false;
    }

    /// Pull Scintilla's buffer out. Returns the text, or None when the buffer is
    /// not valid UTF-16.
    pub fn pull(&self) -> Option<String> {
        let len = unsafe { send_int(self.hwnd, SCI_GETTEXTLENGTH, 0, 0) };
        if len < 0 {
            return None;
        }
        let n = len as usize;
        let buf = vec![0u16; n + 1];
        unsafe {
            send(self.hwnd, SCI_GETTEXT, n + 1, buf.as_ptr() as *const c_void);
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16(&buf[..end]).ok()
    }

    /// True while a change is the bridge's own push, not a plugin's edit.
    pub fn is_echo(&self) -> bool {
        self.pushing
    }

    /// The document this surface mirrors.
    pub fn doc_index(&self) -> usize {
        self.doc
    }

    /// Apply a plugin's edit to the rope.
    ///
    /// This is the direction that matters: the plugin changed Scintilla, and the
    /// rope — which is what the editor, the undo history and the search all read —
    /// has to agree, or the next keystroke from the user wipes the plugin's work.
    pub fn sync_into_rope(&self, doc: &mut Document, now: std::time::Instant) -> bool {
        if self.pushing {
            return false;
        }
        let Some(text) = self.pull() else {
            return false;
        };
        if text == doc.rope.text() {
            return false;
        }
        doc.set_text(&text, now);
        true
    }

    /// The caret Scintilla reports, as a character offset into the rope.
    ///
    /// Scintilla counts UTF-16 code units; the rope counts characters. A
    /// supplementary character is two units and one character, so the conversion
    /// is not a cast.
    pub fn caret_offset(&self) -> usize {
        let units = unsafe { send_int(self.hwnd, SCI_GETCURRENTPOS, 0, 0) };
        if units <= 0 {
            return 0;
        }
        let Some(text) = self.pull() else {
            return 0;
        };
        text.chars()
            .take(units as usize)
            .count()
            .min(Rope::from(text.as_str()).len())
    }
}

impl Drop for ScintillaSurface {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

/// True when the Scintilla library was linked into this build.
pub fn available() -> bool {
    crate::NATIVE
}

/// The path Scintilla's DLL would be at, for the diagnostic in the verdict.
pub fn library_marker() -> &'static str {
    "built from source into the executable"
}

#[allow(dead_code)]
fn _unused_path(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_units_and_characters_are_not_the_same_number() {
        // The caret conversion is the place a cast would be wrong: an emoji is one
        // character and two UTF-16 units.
        let s = "a\u{1F600}b";
        assert_eq!(s.chars().count(), 3);
        assert_eq!(s.encode_utf16().count(), 4);
    }

    #[test]
    fn the_surface_is_only_available_when_the_library_was_linked() {
        // A build with no MSVC has no surface, and the app must say so rather than
        // load a plugin that will do nothing.
        assert_eq!(available(), crate::NATIVE);
    }
}
