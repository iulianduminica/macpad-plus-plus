//! Replacing the files, and undoing it when a replacement fails.
//!
//! The order is the one Windows allows. A file that is running cannot be deleted,
//! and its directory entry can be renamed: the current bytes move to `<name>.old`,
//! the staged bytes are copied into the real name, and the program restarts with
//! the new file. Then the `.old` entries are removed - only after every copy has
//! succeeded, because until that moment they are the way back.
//!
//! The rollback is the part that matters, and the part a happy-path test never
//! exercises. Each step can fail on its own: a rename can be refused by an
//! antivirus filter, a copy can run out of disk, a target can be held by a
//! second instance of the program. If any step fails, the `.old` entries already
//! made move back, in reverse order, and the plan is reported as failed at the
//! step that failed. A half-installed update is worse than no update: it is a
//! program whose version number describes files it no longer contains.

use std::path::Path;

use crate::stage::Replace;

/// What went wrong, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyError {
    /// The current file could not be moved to its `.old` entry.
    Rename(usize, String),
    /// The staged file could not be copied into place.
    Copy(usize, String),
    /// A rollback step itself failed: the installation is in a mixed state, and
    /// the person has to be told in as many words.
    Rollback(usize, String),
}

/// The result of an apply: the plan ran, or it stopped at step `index`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// Every file replaced, every `.old` entry removed.
    Applied,
    /// Nothing is installed: every step that had begun was rolled back.
    RolledBack { index: usize, error: ApplyError },
    /// A rollback step failed. The installation has some new files and some old,
    /// and the message names the file that could not be put back.
    Mixed { index: usize, error: ApplyError },
}

/// Replace every file in the plan, in order, and remove the `.old` entries when
/// the whole set is in place.
pub fn apply(plan: &[Replace]) -> ApplyOutcome {
    apply_into(plan, false)
}

/// The same, keeping the `.old` entries afterwards. The app uses the plain form;
/// a test that wants to read the old bytes back asks for this.
pub fn apply_keeping_backups(plan: &[Replace]) -> ApplyOutcome {
    apply_into(plan, true)
}

fn apply_into(plan: &[Replace], keep_backups: bool) -> ApplyOutcome {
    let mut moved: Vec<usize> = Vec::new();
    for (i, r) in plan.iter().enumerate() {
        // A target that does not exist yet needs no rename: an install that
        // gains a new file in a release is normal, and a rename of a missing
        // file is not a failure to recover from.
        if r.target.exists() {
            if let Err(e) = std::fs::rename(&r.target, &r.backup) {
                return rollback(
                    plan,
                    &moved,
                    i,
                    ApplyError::Rename(i, format!("{}: {e}", r.target.display())),
                );
            }
            moved.push(i);
        }
        if let Err(err) = copy(&r.staged, &r.target) {
            return rollback(plan, &moved, i, err);
        }
    }
    if !keep_backups {
        for r in plan {
            // The backup is removed only once every file is in place: it is the
            // undo, and it stays until the undo is no longer possible.
            if r.backup.exists() {
                let _ = std::fs::remove_file(&r.backup);
            }
        }
    }
    ApplyOutcome::Applied
}

/// Move the renamed entries back, in reverse. If one of them cannot move, the
/// answer is `Mixed`, in the plainest words the caller can show.
fn rollback(plan: &[Replace], moved: &[usize], index: usize, error: ApplyError) -> ApplyOutcome {
    for &i in moved.iter().rev() {
        let r = &plan[i];
        if let Err(e) = std::fs::rename(&r.backup, &r.target) {
            return ApplyOutcome::Mixed {
                index,
                error: ApplyError::Rollback(i, format!("{}: {e}", r.target.display())),
            };
        }
    }
    ApplyOutcome::RolledBack { index, error }
}

fn copy(from: &Path, to: &Path) -> Result<(), ApplyError> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| ApplyError::Copy(0, format!("{}: {e}", to.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Asset;
    use crate::manifest::sha256_hex;
    use crate::stage::plan;
    use std::path::PathBuf;

    fn dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("macpad-apply-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn asset(name: &str, bytes: &[u8]) -> Asset {
        Asset {
            name: name.into(),
            url: format!("https://github.com/iulianduminica/macpad-plus-plus/x/{name}"),
            size: bytes.len() as u64,
            sha256: sha256_hex(bytes),
        }
    }

    #[test]
    fn a_replacement_moves_the_old_bytes_to_the_backup_and_installs_the_new_ones() {
        let staged = dir("ok-staged");
        let install = dir("ok-install");
        let old = b"the running binary".to_vec();
        let new = b"the new binary".to_vec();
        std::fs::write(install.join("macpad.exe"), &old).unwrap();
        std::fs::write(staged.join("macpad.exe"), &new).unwrap();
        let p = plan(&[asset("macpad.exe", &new)], &staged, &install).unwrap();
        assert_eq!(apply_keeping_backups(&p), ApplyOutcome::Applied);
        assert_eq!(
            std::fs::read(install.join("macpad.exe")).unwrap(),
            new,
            "the new bytes are in the real name"
        );
        assert_eq!(
            std::fs::read(install.join("macpad.exe.old")).unwrap(),
            old,
            "the old bytes are in the .old entry the plan named"
        );
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_successful_apply_leaves_no_backup_behind() {
        let staged = dir("clean-staged");
        let install = dir("clean-install");
        let new = b"v2".to_vec();
        std::fs::write(install.join("macpad.exe"), b"v1").unwrap();
        std::fs::write(staged.join("macpad.exe"), &new).unwrap();
        let p = plan(&[asset("macpad.exe", &new)], &staged, &install).unwrap();
        assert_eq!(apply(&p), ApplyOutcome::Applied);
        assert!(
            !install.join("macpad.exe.old").exists(),
            "the undo entry is removed once there is nothing to undo"
        );
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_failure_part_way_through_puts_every_earlier_file_back() {
        let staged = dir("fail-staged");
        let install = dir("fail-install");
        for n in ["a.dll", "b.dll", "c.dll"] {
            std::fs::write(install.join(n), format!("old {n}").as_bytes()).unwrap();
            std::fs::write(staged.join(n), format!("new {n}").as_bytes()).unwrap();
        }
        let assets = vec![
            asset("a.dll", b"new a.dll".as_slice()),
            asset("b.dll", b"new b.dll".as_slice()),
            asset("c.dll", b"new c.dll".as_slice()),
        ];
        let p = plan(&assets, &staged, &install).unwrap();
        // The third file is removed after the plan is built, so the copy of it
        // fails: the first two were already renamed, and both have to come back.
        std::fs::remove_file(staged.join("c.dll")).unwrap();
        let out = apply_keeping_backups(&p);
        let ApplyOutcome::RolledBack { index, error } = out else {
            panic!("the copy of a missing staged file must fail: {out:?}");
        };
        assert_eq!(index, 2, "the failure is named at the step that failed");
        assert!(matches!(error, ApplyError::Copy(..)), "{error:?}");
        for n in ["a.dll", "b.dll", "c.dll"] {
            assert_eq!(
                std::fs::read(install.join(n)).unwrap(),
                format!("old {n}").into_bytes(),
                "{n} is the file the program started with"
            );
            assert!(
                !install.join(format!("{n}.old")).exists(),
                "{n}.old is undone, not left behind"
            );
        }
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_backup_left_by_a_running_program_does_not_block_the_next_update() {
        // Seen on a real portable install, applying an update to a program that
        // was running at the time: the rename of `macpad.exe` to `macpad.exe.old`
        // succeeded, the new bytes were installed, and the cleanup's delete of the
        // backup failed - Windows keeps the directory entry of an image that is
        // mapped, and the process has it mapped. The install folder is left with
        // a stray `macpad.exe.old` holding the previous binary until the program
        // exits. The question that decides whether that is a cosmetic wrinkle or a
        // broken updater is whether the next update can proceed with a backup
        // already sitting at the name the rename wants to write into - so this is
        // a test, not a hope. `std::fs::rename` on Windows is `MoveFileExW` with
        // `MOVEFILE_REPLACE_EXISTING`, which is what makes it work.
        let staged = dir("stale-staged");
        let install = dir("stale-install");
        let new = b"zero-two-one".to_vec();
        std::fs::write(install.join("macpad.exe"), b"one-oh-two").unwrap();
        std::fs::write(install.join("macpad.exe.old"), b"a-previous-version").unwrap();
        std::fs::write(staged.join("macpad.exe"), &new).unwrap();
        let p = plan(&[asset("macpad.exe", &new)], &staged, &install).unwrap();
        assert_eq!(
            apply(&p),
            ApplyOutcome::Applied,
            "the rename replaces the stale backup instead of failing"
        );
        assert_eq!(std::fs::read(install.join("macpad.exe")).unwrap(), new);
        assert!(
            !install.join("macpad.exe.old").exists(),
            "and the stale backup is removed with the rest, once the update succeeded"
        );
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_new_file_with_no_predecessor_needs_no_rename() {
        let staged = dir("new-staged");
        let install = dir("new-install");
        let new = b"brand new plugin".to_vec();
        std::fs::write(staged.join("new.dll"), &new).unwrap();
        let p = plan(&[asset("new.dll", &new)], &staged, &install).unwrap();
        assert_eq!(apply(&p), ApplyOutcome::Applied);
        assert_eq!(std::fs::read(install.join("new.dll")).unwrap(), new);
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }
}
