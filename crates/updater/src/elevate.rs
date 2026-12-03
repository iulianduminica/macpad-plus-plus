//! The handoff for an install the program may not write to.
//!
//! A `Program Files` installation is owned by the system: the updater process is
//! not elevated, and Windows will not let it replace those files. The way out is
//! the one this project already ships and CI already checks - `MacPad-Setup.exe`
//! carries a manifest with `level="requireAdministrator"`, so launching it makes
//! Windows show the consent prompt, and the installer runs the same layout it has
//! always run.
//!
//! That is why there is no `ShellExecuteW("runas")` in this file. The elevation
//! is in the installer's manifest, reviewed as a resource and verified by the
//! build; an updater that asks for elevation itself would be a second elevation
//! path, with a second prompt, and no installer behind it to do the work. The
//! updater's job ends at handing over to the thing that knows how to install.
//!
//! Nothing here is asynchronous, and nothing restarts the program: the installer
//! writes the files while this process keeps running, which is exactly what the
//! Setup has always handled (it closes the running editor when it needs to).

use std::path::{Path, PathBuf};

use crate::stage::Replace;

/// The name of the recommended installer, as the release publishes it.
pub const INSTALLER: &str = "MacPad-Setup.exe";

/// The installer among the staged files, if the manifest listed one.
///
/// The plan is searched, not the folder: the plan is the set that was measured
/// against the signed manifest, and a file that is in the folder and not in the
/// plan was not verified.
pub fn staged_installer(plan: &[Replace]) -> Option<PathBuf> {
    plan.iter()
        .find(|r| r.name.eq_ignore_ascii_case(INSTALLER))
        .map(|r| r.staged.clone())
}

/// Launch the installer. Its manifest asks Windows for elevation, so this is the
/// whole handoff.
///
/// On a platform with no installer, the answer is a sentence: the update has to
/// come from the package the platform installs from, and an updater that pretends
/// to have handed off is worse than one that says it did not.
pub fn launch_installer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!(
            "the installer is not in the staged files: {}",
            path.display()
        ));
    }
    #[cfg(windows)]
    {
        std::process::Command::new(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("the installer could not be started: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("this platform installs from a package, not from an updater handoff".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(name: &str, staged: &str, target: &str) -> Replace {
        Replace {
            name: name.into(),
            staged: PathBuf::from(staged),
            target: PathBuf::from(target),
            backup: PathBuf::from(format!("{target}.old")),
        }
    }

    #[test]
    fn the_installer_is_found_in_the_plan_that_was_measured() {
        let plan = vec![
            r("macpad.exe", "/s/macpad.exe", "/app/macpad.exe"),
            r(INSTALLER, "/s/MacPad-Setup.exe", "/app/MacPad-Setup.exe"),
        ];
        assert_eq!(
            staged_installer(&plan),
            Some(PathBuf::from("/s/MacPad-Setup.exe")),
            "the staged copy, not the installed one: the staged bytes are the verified ones"
        );
    }

    #[test]
    fn a_plan_without_an_installer_says_so_instead_of_launching_nothing() {
        let plan = vec![r("macpad.exe", "/s/macpad.exe", "/app/macpad.exe")];
        assert_eq!(staged_installer(&plan), None);
        assert_eq!(staged_installer(&[]), None);
    }

    #[test]
    fn the_lookup_does_not_care_about_the_case_windows_shows() {
        let plan = vec![r("macpad-setup.exe", "/s/macpad-setup.exe", "/app/x")];
        assert_eq!(
            staged_installer(&plan),
            Some(PathBuf::from("/s/macpad-setup.exe")),
            "a name typed in another case by a packaging change is still the installer"
        );
    }

    #[test]
    fn launching_a_file_that_is_not_there_fails_with_the_path_in_the_words() {
        let missing = std::env::temp_dir().join("macpad-no-such-installer-9b2c1.exe");
        let err = launch_installer(&missing).unwrap_err();
        assert!(
            err.contains(missing.file_name().unwrap().to_string_lossy().as_ref()),
            "the message names the file: {err}"
        );
    }
}
