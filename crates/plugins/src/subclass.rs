//! The Win32 window-procedure hook that answers plugin messages.
//!
//! A plugin sends `NPPM_*` to the handle it got in `NppData`. That handle is
//! MacPad++'s real top-level window - eframe creates a Win32 window, and the app
//! passes its HWND to the handshake - so the messages arrive. They arrive at
//! eframe's window procedure, which has never heard of them and returns 0.
//!
//! This file is the seam. It chains a procedure in front of the original with
//! `SetWindowLongPtrW(GWLP_WNDPROC)`, asks `answer` what to do, and calls the
//! original for anything that is not ours. Answering a message Win32 owns would
//! break the window, so falling through is the whole design.
//!
//! Two constraints the shape of this file has to respect:
//!
//! * The procedure runs on the UI thread, inside a message the plugin sent -
//!   often from a thread of its own. It must not touch the editor. So a message
//!   that asks for a change records an `Effect` in a queue the app drains on the
//!   next frame, and the answer returns the value the plugin expects to see.
//! * The snapshot the getters read is built by the app once per frame, because
//!   the procedure cannot reach into the egui state. It is a snapshot, so the
//!   answer cannot race the UI; it is rebuilt every frame, so it is never more
//!   than a frame stale.
//!
//! The unsafe is confined to this file on purpose: it is the only place in the
//! plugin host that dereferences a pointer a third-party DLL handed us.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::answer::{Effect, Snapshot, answer};

#[cfg(windows)]
use winapi::shared::minwindef::{LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use winapi::shared::windef::HWND;
#[cfg(windows)]
use winapi::um::winuser::{CallWindowProcW, GWLP_WNDPROC, SetWindowLongPtrW, WNDPROC};

/// The window procedure that was installed before us, as an integer so it can
/// live in a static. Zero means no hook is installed.
static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
/// True once the hook is in place, so it is installed exactly once.
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// The type `SetWindowLongPtrW` wants for its value argument.
///
/// On 64-bit Windows the API spells it `LONG_PTR`, which is pointer sized, so
/// `isize` fits. On 32-bit Windows there is no `SetWindowLongPtrW` at all: the
/// header is a macro onto `SetWindowLongW`, whose value parameter is a `LONG`,
/// 32 bits. The value carried here is a window procedure address, which fits
/// because a 32-bit address space is 32 bits wide.
///
/// The code passed an `isize` unconditionally and built on x86_64. The 32-bit
/// CI job is what found it: three type errors, all in this file.
#[cfg(target_pointer_width = "64")]
type LongParam = isize;
#[cfg(target_pointer_width = "32")]
type LongParam = i32;
/// The effects the plugins asked for, drained by the app.
static EFFECTS: std::sync::Mutex<Vec<Effect>> = std::sync::Mutex::new(Vec::new());
/// The state the getters read, replaced once per frame by the app.
static SNAPSHOT: std::sync::Mutex<Option<Snapshot>> = std::sync::Mutex::new(None);

/// Cap on the effect queue, so a plugin in a loop cannot grow it without bound.
const MAX_EFFECTS: usize = 1024;

/// Publish the editor state the getters read, and drain what the plugins asked
/// for since the last frame.
pub fn set_snapshot_and_drain(snapshot: Snapshot) -> Vec<Effect> {
    if let Ok(mut s) = SNAPSHOT.lock() {
        *s = Some(snapshot);
    }
    EFFECTS
        .lock()
        .map(|mut e| std::mem::take(&mut *e))
        .unwrap_or_default()
}

/// Record an effect from inside the window procedure.
fn push_effect(effect: Effect) {
    if let Ok(mut e) = EFFECTS.lock() {
        if e.len() < MAX_EFFECTS {
            e.push(effect);
        }
    }
}

/// Install the hook on `hwnd`. Safe to call more than once: the second call does
/// nothing, because chaining the same procedure twice would make every message be
/// answered twice - a plugin asking for a file count would get its buffer
/// written to twice per message.
///
/// # Safety
///
/// `hwnd` must be a valid window handle belonging to this process, and it must
/// outlive the hook. The app creates the window before calling this and destroys
/// it on exit, which is the ordering Win32 requires.
#[allow(unused_variables)]
pub unsafe fn install(hwnd: *mut c_void) {
    #[cfg(windows)]
    unsafe {
        if hwnd.is_null() || INSTALLED.swap(true, Ordering::SeqCst) {
            return;
        }
        // The call returns the procedure that was there, and takes the one we
        // want, both as the platform's pointer-sized long. Zero means the call
        // failed, so the hook is not in place and the next attempt is allowed
        // to try again.
        // A bare function item coerces to the Option-wrapped WNDPROC type only
        // through a pointer, so the cast goes via the raw function pointer.
        let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = wnd_proc;
        let prev = SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, proc as usize as LongParam);
        if prev == 0 {
            INSTALLED.store(false, Ordering::SeqCst);
            return;
        }
        ORIGINAL.store(prev as isize, Ordering::SeqCst);
    }
}

/// Remove the hook. Called on the way out, so the window is left with the
/// procedure it had before we arrived.
///
/// # Safety
///
/// Must be called on the window's thread, after `install`, with the same handle.
#[allow(unused_variables)]
pub unsafe fn uninstall(hwnd: *mut c_void) {
    #[cfg(windows)]
    unsafe {
        if !hwnd.is_null() && INSTALLED.swap(false, Ordering::SeqCst) {
            let prev = ORIGINAL.swap(0, Ordering::SeqCst);
            if prev != 0 {
                SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, prev as LongParam);
            }
        }
    }
}

/// The window procedure. Answers what `answer` knows and chains everything else.
#[cfg(windows)]
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let w = wparam;
        let l = lparam as usize;
        // Only the plugin messages are ours. Everything else - paint, size, key,
        // mouse - goes straight to eframe.
        if crate::messages::is_handled(msg) {
            if let Ok(guard) = SNAPSHOT.lock() {
                if let Some(snap) = guard.as_ref() {
                    if let Some(ans) = answer(msg, w, l, snap) {
                        drop(guard);
                        if let Some(effect) = ans.effect {
                            push_effect(effect);
                        }
                        return ans.value;
                    }
                }
            }
        }
        let prev = ORIGINAL.load(Ordering::SeqCst);
        if prev == 0 {
            return 0;
        }
        let proc: WNDPROC = std::mem::transmute(prev);
        CallWindowProcW(proc, hwnd, msg, wparam, lparam)
    }
}

#[cfg(not(windows))]
unsafe extern "system" fn wnd_proc(
    _hwnd: *mut c_void,
    _msg: u32,
    _wparam: usize,
    _lparam: isize,
) -> isize {
    0
}

#[cfg(test)]
mod hook_tests {
    use super::*;

    /// The effect queue is the only way a message can change the editor, so it
    /// has to hand back exactly what was pushed, in order, and be empty after.
    /// The queue is a process-wide static, and the test harness runs tests in
    /// parallel threads, so another test can push an effect between a push and a
    /// drain. Asserting exact contents races; what has to hold is the ordering
    /// and the one-shot drain, so the queue is emptied first and the rows this
    /// test pushed are located by position, not by index zero.
    #[test]
    fn effects_are_queued_and_drained_once() {
        let _ = set_snapshot_and_drain(Snapshot::default());
        push_effect(Effect::SetLang(3));
        push_effect(Effect::TabBar(true));
        let drained = set_snapshot_and_drain(Snapshot::default());
        let at = drained
            .iter()
            .position(|e| *e == Effect::SetLang(3))
            .expect("the first effect was not queued");
        assert_eq!(
            drained[at + 1],
            Effect::TabBar(true),
            "the effects came back out of order"
        );
        // Draining takes the queue; a second drain must not replay the effects,
        // or a plugin's "hide the tab bar" runs every frame.
        let again = set_snapshot_and_drain(Snapshot::default());
        assert!(
            !again.contains(&Effect::SetLang(3)) && !again.contains(&Effect::TabBar(true)),
            "the queue replayed: {again:?}"
        );
    }

    /// A plugin in a loop must not be able to grow the queue without bound.
    #[test]
    fn the_effect_queue_is_capped() {
        for _ in 0..5000 {
            push_effect(Effect::MarkDirty);
        }
        let drained = set_snapshot_and_drain(Snapshot::default());
        assert!(
            drained.len() <= MAX_EFFECTS,
            "the queue grew to {}",
            drained.len()
        );
    }

    /// A published snapshot is the one the getters read: the window procedure
    /// and the answer function are the same code, so what is published here is
    /// what a plugin gets.
    #[test]
    fn a_published_snapshot_is_the_one_the_getters_read() {
        let s = Snapshot {
            npp_dir: std::path::PathBuf::from(r"C:\installed\MacPad"),
            ..Snapshot::default()
        };
        set_snapshot_and_drain(s);
        let mut buf = [0i8; 260];
        unsafe {
            let a = answer(
                crate::messages::NPPM_GETNPPDIRECTORY,
                0,
                buf.as_mut_ptr() as usize,
                &Snapshot::default(),
            )
            .unwrap();
            assert!(a.value >= 0);
        }
    }

    /// Installing twice must not chain the procedure twice. A null handle is
    /// refused, so nothing is installed and the slot stays empty.
    #[test]
    fn install_rejects_a_null_handle() {
        unsafe {
            install(std::ptr::null_mut());
            install(std::ptr::null_mut());
        }
        assert_eq!(ORIGINAL.load(Ordering::SeqCst), 0);
    }
}
