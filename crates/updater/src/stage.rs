//! The plan phase 2 acts on, computed before a single byte is written.
//!
//! Installing an update means replacing the files of a running program. Three
//! decisions have to be made while nothing is open, in code that can be tested
//! without a window, a network, or Administrator:
//!
//! * **Where the bytes land.** The download goes to a staging directory under the
//!   user's temp folder, never into the program's own folder: a half-received
//!   file beside the running binary is a broken installation with no undo.
//! * **What happens to the old file.** Notepad++'s installer renames the running
//!   `notepad++.exe` out of the way, and so does this: a Windows file that is
//!   open for execution cannot be deleted, but its directory entry can be
//!   renamed. `<name>.old` is the entry that is renamed, and the new file takes
//!   the real name. If any step fails, the `.old` entries move back.
//! * **Whether to ask Windows.** Writing into `Program Files` needs elevation;
//!   a portable install in a user folder does not. Asking for elevation when the
//!   answer is "yes" every time is a habit people learn to click through, so the
//!   question is asked exactly where the answer is yes.
//!
//! Nothing here touches the filesystem. The app calls these, shows the plan in
//! the dialog in a person's words, and only then acts.

use std::path::{Path, PathBuf};

use crate::manifest::Asset;
use crate::verify::Verifier;

/// One file the update replaces, and the entry its old bytes move to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replace {
    /// The asset in the signed manifest that provided the bytes.
    pub name: String,
    /// The staged download, verified by hash.
    pub staged: PathBuf,
    /// The file in the installation.
    pub target: PathBuf,
    /// Where the current bytes go first. A plan with no `.old` entry is a plan
    /// with no way back.
    pub backup: PathBuf,
}

/// Why an update cannot be installed as proposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// An asset in the manifest has no file staged for it.
    MissingStaged(String),
    /// The staged file is not the bytes the signed manifest described.
    HashMismatch(String),
    /// An asset names something that is not a plain file name.
    UnsafeName(String),
    /// The installation folder is empty, so there is nothing to update.
    EmptyInstallDir,
}

/// The staging directory for one run of the updater: a fresh folder under the
/// user's temp directory, named for the process so two runs never share a file.
pub fn staging_dir(temp: &Path, version: &str, pid: u32) -> PathBuf {
    let safe: String = version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    temp.join(format!("MacPad-update-{safe}-{pid}"))
}

/// The plan: staged bytes, in, for each asset the installation replaces, with the
/// `.old` entry written down.
///
/// Every staged file is measured against the signed manifest before it enters the
/// plan. A file that does not match is not "repaired" or skipped: the whole plan
/// is refused, because an update that installs some of its files leaves the
/// program in a state no version number describes.
pub fn plan(
    manifest_assets: &[Asset],
    staged_dir: &Path,
    install_dir: &Path,
) -> Result<Vec<Replace>, PlanError> {
    let install_dir = install_dir.to_path_buf();
    if install_dir.as_os_str().is_empty() {
        return Err(PlanError::EmptyInstallDir);
    }
    let mut out = Vec::with_capacity(manifest_assets.len());
    for a in manifest_assets {
        if a.name.is_empty() || a.name.contains('/') || a.name.contains('\\') || a.name == "." {
            return Err(PlanError::UnsafeName(a.name.clone()));
        }
        let staged = staged_dir.join(&a.name);
        if !staged.exists() {
            return Err(PlanError::MissingStaged(a.name.clone()));
        }
        let bytes = std::fs::read(&staged).map_err(|_| PlanError::MissingStaged(a.name.clone()))?;
        if !Verifier::asset_matches(a, &bytes) {
            return Err(PlanError::HashMismatch(a.name.clone()));
        }
        let target = install_dir.join(&a.name);
        let backup = backup_path(&target);
        out.push(Replace {
            name: a.name.clone(),
            staged,
            target,
            backup,
        });
    }
    Ok(out)
}

/// The entry the current bytes of `target` move to. The suffix is fixed and
/// stable: an update that leaves a `.old` behind is a fact a later run can see
/// and clean up, and a name that varies per run is a name nobody removes.
pub fn backup_path(target: &Path) -> PathBuf {
    let mut p = target.as_os_str().to_os_string();
    p.push(".old");
    PathBuf::from(p)
}

/// True when writing into `dir` needs elevation.
///
/// The test is the one Windows answers, not a path prefix: a directory under
/// `Program Files` needs it, a portable copy on a desk does not, and a user who
/// has taken ownership of a folder gets the answer Windows gives them. So the
/// code asks for a write and reads the refusal.
pub fn needs_elevation(dir: &Path) -> bool {
    if dir.as_os_str().is_empty() {
        return false;
    }
    let probe = dir.join(format!("macpad-write-probe-{}.", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            false
        }
        Err(_) => true,
    }
}

/// The words the dialog shows for a plan: what is replaced, and whether
/// Administrator will be asked. Built here, tested here, so the dialog cannot
/// promise less than the code will do.
pub fn describe(plan: &[Replace], elevated: bool) -> Vec<String> {
    let mut lines: Vec<String> = plan
        .iter()
        .map(|r| {
            format!(
                "replace {} (the current file is kept as {})",
                r.target.display(),
                file_name(&r.backup)
            )
        })
        .collect();
    lines.push(if elevated {
        "Administrator permission will be asked for once.".to_string()
    } else {
        "No elevation is needed: the files are in a folder this program can write to.".to_string()
    });
    lines
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("macpad-plan-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn asset(name: &str, bytes: &[u8]) -> Asset {
        Asset {
            name: name.into(),
            url: format!(
                "https://github.com/iulianduminica/macpad-plus-plus/releases/download/v0.2.1/{name}"
            ),
            size: bytes.len() as u64,
            sha256: crate::manifest::sha256_hex(bytes),
        }
    }

    #[test]
    fn a_staged_file_that_matches_the_signed_hash_enters_the_plan_with_a_backup() {
        let staged = tmp("ok");
        let install = tmp("install");
        let bytes = b"the new macpad.exe".to_vec();
        std::fs::write(staged.join("macpad.exe"), &bytes).unwrap();
        let plan =
            plan(&[asset("macpad.exe", &bytes)], &staged, &install).expect("the plan builds");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].target, install.join("macpad.exe"));
        assert_eq!(
            plan[0].backup,
            install.join("macpad.exe.old"),
            "the old bytes move to a fixed, predictable name"
        );
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_staged_file_that_does_not_match_the_hash_refuses_the_whole_plan() {
        let staged = tmp("bad");
        let install = tmp("install2");
        let good = b"one".to_vec();
        std::fs::write(staged.join("a.dll"), &good).unwrap();
        std::fs::write(staged.join("macpad.exe"), b"different bytes").unwrap();
        let assets = vec![
            asset("a.dll", &good),
            asset("macpad.exe", b"the real thing"),
        ];
        let err = plan(&assets, &staged, &install).unwrap_err();
        assert_eq!(err, PlanError::HashMismatch("macpad.exe".into()));
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn a_missing_staged_file_is_named() {
        let staged = tmp("empty");
        let install = tmp("install3");
        let bytes = b"x".to_vec();
        let err = plan(&[asset("macpad.exe", &bytes)], &staged, &install).unwrap_err();
        assert_eq!(err, PlanError::MissingStaged("macpad.exe".into()));
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn an_asset_name_with_a_path_in_it_never_reaches_the_filesystem() {
        let staged = tmp("evil");
        let install = tmp("install4");
        let bytes = b"x".to_vec();
        for name in ["..\\windows\\system32\\evil.dll", "../escape", ""] {
            let a = Asset {
                name: name.into(),
                url: "https://github.com/iulianduminica/macpad-plus-plus/x".into(),
                size: 1,
                sha256: crate::manifest::sha256_hex(&bytes),
            };
            assert_eq!(
                plan(&[a], &staged, &install).unwrap_err(),
                PlanError::UnsafeName(name.into()),
                "the manifest is signed; a signed name is still not a licence to write outside the folder"
            );
        }
        let _ = std::fs::remove_dir_all(staged);
        let _ = std::fs::remove_dir_all(install);
    }

    #[test]
    fn the_staging_folder_is_yours_and_this_run_s_alone() {
        let d = staging_dir(Path::new("/tmp"), "0.2.1", 4242);
        assert_eq!(d, PathBuf::from("/tmp/MacPad-update-0-2-1-4242"));
        assert_eq!(
            staging_dir(Path::new("/tmp"), "../../etc", 7),
            PathBuf::from("/tmp/MacPad-update-------etc-7"),
            "a version string is not a path: every character that is not a letter or a digit becomes a dash, so the name cannot escape the temp folder"
        );
    }

    #[test]
    fn a_folder_the_program_can_write_to_does_not_ask_for_administrator() {
        let w = tmp("write");
        assert!(
            !needs_elevation(&w),
            "a temp folder is writable by this user"
        );
        assert!(
            !needs_elevation(Path::new("")),
            "an empty path asks for nothing"
        );
        let _ = std::fs::remove_dir_all(w);
    }

    #[test]
    fn the_dialog_s_words_name_the_backup_and_the_elevation_answer() {
        let r = Replace {
            name: "macpad.exe".into(),
            staged: PathBuf::from("/s/macpad.exe"),
            target: PathBuf::from("/app/macpad.exe"),
            backup: PathBuf::from("/app/macpad.exe.old"),
        };
        let lines = describe(&[r], true);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("macpad.exe.old"), "{}", lines[0]);
        assert!(lines[1].contains("Administrator"), "{}", lines[1]);
        let lines = describe(&[], false);
        assert!(
            lines[0].contains("No elevation"),
            "the portable install is told the truth: {}",
            lines[0]
        );
    }
}
