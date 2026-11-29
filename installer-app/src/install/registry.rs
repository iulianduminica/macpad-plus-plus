//! The registry writes, kept in one place.
//!
//! Two keys matter. `Uninstall\MacPad` is what Add/Remove Programs reads, and
//! `Software\Clients\TextEditors\MacPad++` plus `RegisteredApplications` is
//! what makes MacPad++ appear in the Windows list of text editors a user can
//! pick.
//!
//! Every write is under `HKEY_LOCAL_MACHINE` with `KEY_WOW64_64KEY`, so a
//! 32-bit build of Setup cannot land the entry in the 32-bit compatibility
//! view where the 64-bit Control Panel does not look for it.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use winapi::shared::minwindef::HKEY;
use winapi::um::winnt::{KEY_WOW64_64KEY, KEY_WRITE, REG_DWORD, REG_SZ};
use winapi::um::winreg::{HKEY_LOCAL_MACHINE, RegCloseKey, RegCreateKeyExW, RegSetValueExW};

const UNINST_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MacPad";
const CLIENT_KEY: &str = r"Software\Clients\TextEditors\MacPad++";
const REG_APPS: &str = r"Software\RegisteredApplications";

fn w(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Open (creating if needed) a key under HKLM, in the 64-bit view.
unsafe fn open(sub: &str) -> Result<HKEY, i32> {
    let mut h: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            w(sub).as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_WRITE | KEY_WOW64_64KEY,
            std::ptr::null_mut(),
            &mut h,
            std::ptr::null_mut(),
        )
    };
    if rc == 0 { Ok(h) } else { Err(rc) }
}

unsafe fn set_sz(h: HKEY, name: Option<&str>, value: &str) {
    let v = w(value);
    let namew = name.map(w);
    unsafe {
        RegSetValueExW(
            h,
            namew
                .as_ref()
                .map(|n| n.as_ptr())
                .unwrap_or(std::ptr::null()),
            0,
            REG_SZ,
            v.as_ptr() as *const u8,
            // Bytes of the string, minus the terminating NUL: the panel prints the
            // value, and a trailing NUL in the length shows up as a stray space.
            (v.len() * 2 - 2) as u32,
        )
    };
}

unsafe fn set_dword(h: HKEY, name: &str, value: u32) {
    unsafe {
        RegSetValueExW(
            h,
            w(name).as_ptr(),
            0,
            REG_DWORD,
            value.to_le_bytes().as_ptr(),
            4,
        );
    }
}

/// Add the Add/Remove Programs entry, and the uninstall.exe that goes with it.
pub fn add_remove_entry(dir: &Path, size_kb: u64) -> Result<(), String> {
    let exe = dir.join("macpad.exe");
    let un = dir.join("uninstall.exe");
    unsafe {
        let h = open(UNINST_KEY).map_err(|_| {
            "Setup cannot write to the registry. Installing into Program Files needs administrator rights; \
             right-click Setup and choose Run as administrator."
                .to_owned()
        })?;
        let pairs: [(&str, String); 9] = [
            ("DisplayName", "MacPad++".to_owned()),
            ("DisplayVersion", env!("CARGO_PKG_VERSION").to_owned()),
            ("Publisher", "Iulian Duminica".to_owned()),
            (
                "URLInfoAbout",
                "https://github.com/iulianduminica/macpad-plus-plus".to_owned(),
            ),
            (
                "URLUpdateInfo",
                "https://github.com/iulianduminica/macpad-plus-plus/releases".to_owned(),
            ),
            ("InstallLocation", dir.display().to_string()),
            // The argument is the whole point. Control Panel runs this string
            // verbatim, and the uninstaller is the same binary as the
            // installer: without `--uninstall` it opens in install mode, which
            // is exactly what the user saw when they clicked Uninstall.
            (
                "UninstallString",
                format!("\"{}\" --uninstall", un.display()),
            ),
            // `/S` is NSIS's silent flag and this program does not read it.
            // The string promised a silent uninstall it could not perform, so
            // the flag is the one the code implements.
            (
                "QuietUninstallString",
                format!("\"{}\" --uninstall --silent", un.display()),
            ),
            ("Readme", dir.join("README.md").display().to_string()),
        ];
        for (name, value) in &pairs {
            set_sz(h, Some(name), value);
        }
        // The icon the panel shows, taken out of the installed exe's own
        // resources, so it is the brand gear and not a blank tile.
        set_sz(h, Some("DisplayIcon"), &format!("{},0", exe.display()));
        set_dword(h, "EstimatedSize", size_kb.min(u32::MAX as u64) as u32);
        set_dword(h, "NoModify", 1);
        set_dword(h, "NoRepair", 1);
        RegCloseKey(h);
    }
    Ok(())
}

/// Register MacPad++ as an available text editor.
///
/// This is the whole of what an installer is permitted to do about file
/// defaults on Windows 10 and 11. The per-extension `UserChoice` key is
/// protected by a hash the system computes, and a write to it from another
/// program is ignored. Writing `HKCR\.txt` was the old way, and modern Windows
/// stops honouring it. So the app is registered as a choice, and the user
/// chooses it in Settings. Anyone who claims an installer "made it the default"
/// on a current Windows is describing a tool that spoofs that hash.
pub fn register_text_editor(dir: &Path) -> Result<(), String> {
    let exe = dir.join("macpad.exe");
    let cmd = format!("\"{}\" \"%1\"", exe.display());
    unsafe {
        let h = open(CLIENT_KEY).map_err(|_| "cannot write the text-editor key".to_owned())?;
        set_sz(h, None, "MacPad++");
        RegCloseKey(h);

        let h = open(&format!(r"{CLIENT_KEY}\InstallInfo"))
            .map_err(|_| "cannot write the text-editor install info".to_owned())?;
        set_sz(h, Some("ShowName"), "MacPad++");
        set_sz(h, Some("ReinstallPath"), &exe.display().to_string());
        RegCloseKey(h);

        let h = open(&format!(r"{CLIENT_KEY}\shell\open\command"))
            .map_err(|_| "cannot write the text-editor command".to_owned())?;
        set_sz(h, None, &cmd);
        RegCloseKey(h);

        let h = open(REG_APPS).map_err(|_| "cannot write RegisteredApplications".to_owned())?;
        set_sz(
            h,
            Some("MacPad++"),
            &format!(r"{CLIENT_KEY}\shell\open\command"),
        );
        RegCloseKey(h);
    }
    Ok(())
}

/// Remove everything Setup wrote. The uninstaller calls this.
pub fn unregister() {
    use winapi::um::winreg::{RegDeleteTreeW, RegDeleteValueW};
    unsafe {
        for k in [CLIENT_KEY, UNINST_KEY] {
            let h = open(k);
            if let Ok(h) = h {
                RegCloseKey(h);
            }
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, w(k).as_ptr());
        }
        if let Ok(h) = open(REG_APPS) {
            RegDeleteValueW(h, w("MacPad++").as_ptr());
            RegCloseKey(h);
        }
    }
}
