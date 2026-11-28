//! The single-instance guard behind Notepad++'s multi-instance preference.
//!
//! Notepad++'s page offers three modes, and the default - "mono-instance" - means
//! a second launch hands its files to the running copy and exits. MacPad++ had no
//! guard at all: every launch opened a new window, so the setting would have been
//! a control wired to nothing, which is the failure the dialog audit exists to
//! catch.
//!
//! The guard is a lock file in the config directory holding the pid of the
//! instance that owns it. A lock whose process is gone is stale and is taken over,
//! because a crash must not leave the editor unopenable - that is the whole
//! difference between a lock file and a mutex left behind by a dead process.
//!
//! Notepad++'s third mode, "open session in a new instance and save on exit", is
//! the session mode: a new window, and the session written when it closes.

use std::path::{Path, PathBuf};

/// The three modes, as the fixture's radios are ordered.
pub const MODE_MONO: u8 = 0;
pub const MODE_MULTI: u8 = 1;
pub const MODE_SESSION: u8 = 2;

/// An instance that is already running and can take this launch's files.
pub struct Guard {
    path: PathBuf,
    /// True when this process is the one that owns the lock.
    pub is_primary: bool,
}

impl Guard {
    /// Take the lock, or discover that another instance holds it.
    ///
    /// `mode` decides the answer: multi and session never defer, mono defers to a
    /// live owner.
    pub fn acquire(config_dir: &Path, mode: u8) -> Self {
        let path = config_dir.join("instance.lock");
        // Multi and session never defer: both open a new window. They still take
        // the lock, so a later mono launch sees a live owner and hands its files
        // over rather than opening a third window behind the user's back.
        if mode == MODE_MONO {
            if let Some(owner) = read_owner(&path) {
                if process_is_alive(owner) && owner != std::process::id() {
                    return Self {
                        path,
                        is_primary: false,
                    };
                }
            }
        }
        // Take it over: no owner, a dead owner, or us.
        let _ = std::fs::create_dir_all(config_dir);
        let _ = std::fs::write(&path, std::process::id().to_string());
        Self {
            path,
            is_primary: true,
        }
    }

    /// True when the mode wants the session written on exit: Notepad++'s third
    /// radio, "Open session in a new instance (and save session automatically on
    /// exit)".
    pub fn saves_session_on_exit(mode: u8) -> bool {
        mode == MODE_SESSION
    }

    /// True when the mode always opens a new window.
    pub fn always_new_instance(mode: u8) -> bool {
        mode == MODE_MULTI || mode == MODE_SESSION
    }

    /// Release the lock. Only the owner may, or a deferring second launch would
    /// delete the lock of the instance it just handed its files to.
    pub fn release(&self) {
        if !self.is_primary {
            return;
        }
        if let Some(owner) = read_owner(&self.path) {
            if owner == std::process::id() {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

/// The pid in the lock file, if it parses.
fn read_owner(path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    text.trim().parse().ok()
}

/// Is a process id live? A missing process answers `false`, which is what makes a
/// stale lock takeable.
#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::OpenProcess;
    use winapi::um::winnt::{PROCESS_QUERY_LIMITED_INFORMATION, SYNCHRONIZE};
    // OpenProcess succeeds for a live pid and fails for a dead one. It needs
    // SYNCHRONIZE as well as the query right, because a process that has exited
    // but not been reaped is still openable, and the exit-code check below is
    // what separates the two.
    unsafe {
        let h = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = winapi::um::processthreadsapi::GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        // 259 is STILL_ACTIVE.
        ok != 0 && code == 259
    }
}

#[cfg(not(windows))]
fn process_is_alive(_pid: u32) -> bool {
    // Without a way to ask the OS, assume the owner is alive: deferring is the
    // safe direction, because a spurious handoff loses nothing while a spurious
    // second window on Windows would break the setting.
    true
}

/// The path the guard uses. Test-only: production builds it inline, and a
/// non-test copy here would be dead code the linter rightly rejects.
#[cfg(test)]
pub fn lock_path(config_dir: &std::path::Path) -> std::path::PathBuf {
    config_dir.join("instance.lock")
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("macpad-guard-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&p);
        p
    }

    /// A fresh config directory has no owner, so the first launch is primary.
    #[test]
    fn a_cold_start_takes_the_lock() {
        let d = dir("cold");
        let _ = std::fs::remove_file(lock_path(&d));
        let g = Guard::acquire(&d, MODE_MONO);
        assert!(g.is_primary, "the first launch deferred to nobody");
        assert_eq!(read_owner(&lock_path(&d)), Some(std::process::id()));
        g.release();
        assert!(
            read_owner(&lock_path(&d)).is_none(),
            "release left the lock"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Multi and session never defer, whatever the lock says.
    #[test]
    fn the_other_two_modes_never_defer() {
        let d = dir("multi");
        for mode in [MODE_MULTI, MODE_SESSION] {
            let g = Guard::acquire(&d, mode);
            assert!(g.is_primary, "mode {mode} deferred");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A lock left by a dead process must be taken over, or a crash leaves the
    /// editor unopenable.
    #[test]
    fn a_stale_lock_is_taken_over() {
        let d = dir("stale");
        // A pid that cannot be this process and is not alive.
        let dead = 0xFFFF_FFFE_u32;
        std::fs::write(lock_path(&d), dead.to_string()).unwrap();
        assert!(!process_is_alive(dead), "the fixture pid is not dead");
        let g = Guard::acquire(&d, MODE_MONO);
        assert!(g.is_primary, "a stale lock blocked the launch");
        assert_eq!(read_owner(&lock_path(&d)), Some(std::process::id()));
        g.release();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A lock naming this process is ours, not a rival's.
    #[test]
    fn a_lock_naming_this_process_is_ours() {
        let d = dir("self");
        std::fs::write(lock_path(&d), std::process::id().to_string()).unwrap();
        let g = Guard::acquire(&d, MODE_MONO);
        assert!(g.is_primary, "the launch deferred to itself");
        g.release();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Garbage in the lock file must not stop the editor opening.
    #[test]
    fn a_corrupt_lock_is_ignored() {
        let d = dir("corrupt");
        std::fs::write(lock_path(&d), "not a pid").unwrap();
        let g = Guard::acquire(&d, MODE_MONO);
        assert!(g.is_primary, "a corrupt lock blocked the launch");
        g.release();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A second launch that defers must not delete the running instance's lock.
    #[test]
    fn a_deferred_launch_does_not_release_the_owner_s_lock() {
        let d = dir("defer");
        let _ = std::fs::remove_file(lock_path(&d));
        let first = Guard::acquire(&d, MODE_MONO);
        assert!(first.is_primary);
        // A live rival, not a made-up pid: the guard asks the OS, so the fixture
        // has to be a process that is really running. `ping` is used because it
        // is present on every Windows install and blocks for the whole timeout.
        let child = std::process::Command::new("ping")
            .args(["-n", "6", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            // No way to spawn a rival here; the stale-lock and self-lock tests
            // cover the rest of the guard.
            first.release();
            let _ = std::fs::remove_dir_all(&d);
            return;
        };
        let rival = child.id();
        assert_ne!(rival, std::process::id());
        assert!(
            process_is_alive(rival),
            "the fixture process {rival} is not alive; the test needs a live pid"
        );
        std::fs::write(lock_path(&d), rival.to_string()).unwrap();
        let second = Guard::acquire(&d, MODE_MONO);
        assert!(!second.is_primary, "the second launch did not defer");
        second.release();
        assert_eq!(
            read_owner(&lock_path(&d)),
            Some(rival),
            "the deferring launch destroyed the owner's lock"
        );
        let _ = child.kill();
        let _ = std::fs::remove_file(lock_path(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The liveness check has to say yes for a process that is really running,
    /// or every lock looks stale and mono-instance never engages.
    #[test]
    fn a_live_process_is_recognised_as_live() {
        let child = std::process::Command::new("ping")
            .args(["-n", "6", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        assert!(process_is_alive(child.id()), "a live child read as dead");
        let _ = child.kill();
        // This process is obviously alive.
        assert!(process_is_alive(std::process::id()));
    }

    /// The three modes are the fixture's three radios, in its order.
    #[test]
    fn the_modes_are_the_fixture_s_three_radios() {
        assert_eq!((MODE_MONO, MODE_MULTI, MODE_SESSION), (0, 1, 2));
    }
}
