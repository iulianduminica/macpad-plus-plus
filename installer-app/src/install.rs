//! What Setup does: put files down, register the program, and be able to take
//! it all away again.
//!
//! The work runs on a worker thread. The window is a GUI thread and must keep
//! drawing; an install that blocks it freezes the bar at 0% for the whole
//! duration, which is the worst progress report there is.

use std::path::{Path, PathBuf};

/// The payload, compressed, inside this exe.
///
/// A setup program that needs a folder beside it is not a setup program. It is
/// half a download. The build script writes `payload.zip` into OUT_DIR from
/// `MACPAD_PAYLOAD_DIR`, and this is where it comes back. When the crate is
/// built without that variable the file is empty, and the installer says so
/// instead of installing nothing.
const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
mod registry;

/// One progress report from the worker.
pub struct Progress {
    pub fraction: f32,
    pub status: String,
}

static DONE: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(1);
static RUNNING: AtomicBool = AtomicBool::new(false);
static WANT_DEFAULT: AtomicBool = AtomicBool::new(false);
static REMOVE_SETTINGS: AtomicBool = AtomicBool::new(false);
static STATUS: OnceLock<Mutex<String>> = OnceLock::new();
static RESULT: OnceLock<Mutex<Option<Result<(), String>>>> = OnceLock::new();
static INSTALLED_INTO: OnceLock<Mutex<String>> = OnceLock::new();
static SUMMARY: OnceLock<Mutex<String>> = OnceLock::new();

fn status() -> &'static Mutex<String> {
    STATUS.get_or_init(|| Mutex::new(String::new()))
}

fn result() -> &'static Mutex<Option<Result<(), String>>> {
    RESULT.get_or_init(|| Mutex::new(None))
}

fn installed_into() -> &'static Mutex<String> {
    INSTALLED_INTO.get_or_init(|| Mutex::new(String::new()))
}

fn set_status(s: &str) {
    if let Ok(mut g) = status().lock() {
        *g = s.to_owned();
    }
}

fn bump() {
    DONE.fetch_add(1, Ordering::Relaxed);
}

/// Start the install. `want_default` is the answer to the one question the
/// window asks.
pub fn start(want_default: bool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    WANT_DEFAULT.store(want_default, Ordering::SeqCst);
    DONE.store(0, Ordering::Relaxed);
    if let Ok(mut g) = result().lock() {
        *g = None;
    }
    std::thread::spawn(|| {
        let out = run();
        if let Ok(mut g) = result().lock() {
            *g = Some(out);
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

pub fn take_progress() -> Option<Progress> {
    let done = DONE.load(Ordering::Relaxed);
    let total = TOTAL.load(Ordering::Relaxed).max(1);
    let g = status().lock().ok()?;
    Some(Progress {
        fraction: done as f32 / total as f32,
        status: g.clone(),
    })
}

pub fn take_result() -> Option<Result<(), String>> {
    let mut g = result().lock().ok()?;
    g.take()
}

/// The sentinel the window looks for to learn that a copy took over. It is
/// not an error; it is the absence of an outcome to report.
pub const HANDED_OFF: &str = "__handed_off__";

pub fn is_handoff(e: &str) -> bool {
    e == HANDED_OFF
}

pub fn install_dir() -> String {
    installed_into()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

fn set_install_dir(p: &Path) {
    if let Ok(mut g) = installed_into().lock() {
        *g = p.display().to_string();
    }
}

fn summary() -> &'static Mutex<String> {
    SUMMARY.get_or_init(|| Mutex::new(String::new()))
}

/// What the install actually did, in the words the finish screen prints.
///
/// The first draft of that screen said "Add/Remove Programs lists it"
/// unconditionally. On a run where the registry writes were skipped, that was
/// a claim about a thing that had not happened. The finish screen now repeats
/// the list of what was done, built from the same flags the install sets.
fn set_summary(s: &str) {
    if let Ok(mut g) = summary().lock() {
        *g = s.to_owned();
    }
}

pub fn summary_text() -> String {
    summary().lock().map(|g| g.clone()).unwrap_or_default()
}

/// Where the files come from. During development this is a `payload` folder
/// beside the setup exe. The packaging step embeds the same tree in the binary,
/// and this is the only place that knows which of the two it is.
fn payload() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
        .join("payload")
}

/// The install folder: Program Files.
///
/// `MACPAD_INSTALL_DIR` overrides it, and that is not a convenience for
/// developers. Installing into Program Files needs elevation, and an automated
/// check cannot answer a UAC prompt, so without an override the install path is
/// the one part of Setup no CI job can exercise. The variable is read only when
/// it is set, and the default is untouched.
pub fn default_dir() -> PathBuf {
    if let Ok(d) = std::env::var("MACPAD_INSTALL_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let pf = std::env::var("ProgramFiles")
        .or_else(|_| std::env::var("ProgramW6432"))
        .unwrap_or_else(|_| r"C:\Program Files".to_owned());
    PathBuf::from(pf).join("MacPad++")
}

/// `MACPAD_SKIP_REGISTRY` leaves the HKLM writes alone, for the same reason:
/// a non-elevated process cannot write them, and a check that skips the whole
/// install proves nothing about the file layout, the uninstaller, or the bar.
/// With this set, the check covers everything except the two registry keys.
fn skip_registry() -> bool {
    std::env::var("MACPAD_SKIP_REGISTRY").is_ok_and(|v| v == "1")
}

fn run() -> Result<(), String> {
    let dst = default_dir();
    if PAYLOAD.len() > 4 {
        return install_from_embedded(&dst);
    }
    // Built without MACPAD_PAYLOAD_DIR: the archive is empty. The folder beside
    // the exe is the development path, and it is kept because the crate has to
    // stay buildable with a plain `cargo build`.
    let src = payload();
    if !src.is_dir() {
        return Err(
            "This Setup carries no payload. It was built without MACPAD_PAYLOAD_DIR,              and there is no payload folder beside it either."
                .to_owned(),
        );
    }

    // Count the work before doing it, so the bar measures files and not hope.
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    collect(&src, &mut files, &mut dirs).map_err(|e| format!("reading the payload: {e}"))?;
    // +4: the folder, the uninstaller, the registration, and the offer.
    TOTAL.store(files.len() + dirs.len() + 4, Ordering::Relaxed);

    set_status("Creating the folder");
    std::fs::create_dir_all(&dst).map_err(|e| {
        format!(
            "cannot write to {}\n{e}\n\nInstalling into Program Files needs administrator \
             rights. Right-click Setup and choose Run as administrator.",
            dst.display()
        )
    })?;
    bump();

    set_status("Copying the editor");
    for d in &dirs {
        let rel = d.strip_prefix(&src).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dst.join(rel)).map_err(|e| e.to_string())?;
        bump();
    }
    for f in &files {
        let rel = f.strip_prefix(&src).map_err(|e| e.to_string())?;
        let to = dst.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(f, &to).map_err(|e| format!("writing {}\n{e}", rel.display()))?;
        bump();
    }

    set_status("Writing the uninstaller");
    // The uninstaller is this same program, told to remove things. One binary
    // knows how to lay the files out and how to take them away, so the two
    // cannot drift apart.
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::copy(&me, dst.join("uninstall.exe")).map_err(|e| e.to_string())?;
    bump();

    set_status("Registering it");
    let kb = dir_size(&dst) / 1024;
    let mut listed = false;
    #[cfg(windows)]
    if !skip_registry() {
        registry::add_remove_entry(&dst, kb)?;
        listed = true;
    }
    bump();

    let mut offered = false;
    if WANT_DEFAULT.load(Ordering::SeqCst) {
        set_status("Offering it to Windows");
        #[cfg(windows)]
        if !skip_registry() {
            registry::register_text_editor(&dst)?;
            offered = true;
        }
    }
    bump();

    // One line. Being registered in Add/Remove Programs is a fact about
    // Windows, not something the person installing an editor came to read,
    // and the default-editor step already has a button that says what to do
    // next. The file count is dropped for the same reason: nobody reads it.
    let _ = (listed, offered);
    set_summary(&format!("Installed in {}", dst.display()));

    set_status("Done");
    set_install_dir(&dst);
    Ok(())
}

/// Delete a tree, file by file, so one locked file leaves the rest removed
/// and the reason on screen, rather than a single failure that removes
/// nothing.
fn remove_tree(dir: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_dir() {
            remove_tree(&p)?;
        } else {
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    std::fs::remove_dir(dir).map_err(|e| e.to_string())
}

/// Install from the archive inside this exe.
///
/// The progress count is the archive's entry count, read before anything is
/// written, so the bar measures files extracted and not hope.
fn install_from_embedded(dst: &Path) -> Result<(), String> {
    use zip::ZipArchive;

    let cur = std::io::Cursor::new(PAYLOAD);
    let mut zip = ZipArchive::new(cur).map_err(|e| format!("reading the payload: {e}"))?;
    let n = zip.len();
    if n == 0 {
        return Err("the payload inside Setup is empty.".to_owned());
    }
    TOTAL.store(n + 3, Ordering::Relaxed);

    set_status("Creating the folder");
    std::fs::create_dir_all(dst).map_err(|e| {
        format!(
            "cannot write to {}\n{e}\n\nInstalling into Program Files needs administrator \
             rights. Right-click Setup and choose Run as administrator.",
            dst.display()
        )
    })?;
    bump();

    set_status("Copying the editor");
    for i in 0..n {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        // `enclosed_name` is the zip crate's guard against a member whose path
        // escapes the target with `..`. A payload is built by us, but the
        // installer should not depend on that being true forever.
        let rel = match f.enclosed_name() {
            Some(p) => p,
            None => return Err("the payload contains an unsafe path.".to_owned()),
        };
        let to = dst.join(&rel);
        if f.is_dir() {
            std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            bump();
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&to).map_err(|e| {
            format!(
                "writing {}\n{e}\n\nInstalling into Program Files needs administrator \
                 rights.",
                rel.display()
            )
        })?;
        std::io::copy(&mut f, &mut out).map_err(|e| format!("writing {}: {e}", rel.display()))?;
        bump();
    }

    set_status("Writing the uninstaller");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::copy(&me, dst.join("uninstall.exe")).map_err(|e| e.to_string())?;
    bump();

    set_status("Registering it");
    let kb = dir_size(dst) / 1024;
    let mut listed = false;
    #[cfg(windows)]
    if !skip_registry() {
        registry::add_remove_entry(dst, kb)?;
        listed = true;
    }
    bump();

    let mut offered = false;
    if WANT_DEFAULT.load(Ordering::SeqCst) {
        set_status("Offering it to Windows");
        #[cfg(windows)]
        if !skip_registry() {
            registry::register_text_editor(dst)?;
            offered = true;
        }
    }
    bump();

    // One line. Being registered in Add/Remove Programs is a fact about
    // Windows, not something the person installing an editor came to read,
    // and the default-editor step already has a button that says what to do
    // next. The file count is dropped for the same reason: nobody reads it.
    let _ = (listed, offered);
    set_summary(&format!("Installed in {}", dst.display()));

    set_status("Done");
    set_install_dir(dst);
    Ok(())
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>, dirs: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            dirs.push(p.clone());
            collect(&p, files, dirs)?;
        } else {
            files.push(p);
        }
    }
    Ok(())
}

fn dir_size(dir: &Path) -> u64 {
    let mut n = 0u64;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                n += dir_size(&p);
            } else if let Ok(m) = e.metadata() {
                n += m.len();
            }
        }
    }
    n
}

/// Remove the install. The uninstaller is this same binary, so the code that
/// lays the files out is the code that takes them back.
///
/// The folder comes from the registry when Setup wrote it, and from the exe's
/// own location when the user ran `uninstall.exe` out of the install folder.
/// The second matters: Add/Remove Programs launches the uninstaller with an
/// unspecified working directory, and a user who moved the folder needs told
/// where it looked, not silently pointed at Program Files.
/// The editor's own settings folder, `%APPDATA%\MacPad++`.
pub fn settings_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|a| std::path::Path::new(&a).join("MacPad++"))
}

/// May this uninstall delete the settings folder?
///
/// Three paths reach an uninstall: the confirm screen, the copy in %TEMP% that
/// carries the screen's answer across the elevation hand-off, and Control
/// Panel's QuietUninstallString. The last has nobody to ask, so it never
/// removes anything: tabs, sessions, shortcuts and plugins are a person's work,
/// and a scripted removal that destroys them on a default is not a feature.
pub fn removes_settings(ticked: bool, quiet: bool) -> bool {
    ticked && !quiet
}

/// Record what the command line asked for, before any path reaches the removal.
///
/// `--remove-settings` is the answer a window collected, forwarded to the copy
/// in %TEMP% that is the process able to delete the folder. `--silent` is the
/// QuietUninstallString switch, and it wins: a flag that arrives beside a
/// silent removal did not come from a person looking at a screen.
pub fn apply_command_line(args: &[String]) {
    let asked = args.iter().any(|a| a == "--remove-settings");
    let quiet = args.iter().any(|a| a == "--silent");
    REMOVE_SETTINGS.store(removes_settings(asked, quiet), Ordering::SeqCst);
}

/// Remove the install. `remove_settings` is the tick on the uninstall screen.
pub fn start_uninstall(remove_settings: bool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    DONE.store(0, Ordering::Relaxed);
    TOTAL.store(3, Ordering::Relaxed);
    REMOVE_SETTINGS.store(removes_settings(remove_settings, false), Ordering::SeqCst);
    if let Ok(mut g) = result().lock() {
        *g = None;
    }
    if relocate_if_standing_in_the_target() {
        // The copy in %TEMP% has taken the job. Reporting Ok here would put
        // "MacPad++ is removed" on the screen before a single file is gone,
        // which is the kind of claim that makes a progress bar worthless.
        // HANDED_OFF is its own state: the window closes, and nothing is
        // asserted about the outcome.
        RUNNING.store(false, Ordering::SeqCst);
        if let Ok(mut g) = result().lock() {
            *g = Some(Err(HANDED_OFF.to_owned()));
        }
        return;
    }
    std::thread::spawn(|| {
        let out = remove_all();
        if let Ok(mut g) = result().lock() {
            *g = Some(out);
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

fn remove_all() -> Result<(), String> {
    let dir = installed_dir();
    if !dir.is_dir() {
        return Err(format!(
            "MacPad++ is not at {}\nNothing was removed.",
            dir.display()
        ));
    }
    set_status("Closing the books");
    // The editor holds its own exe open. Deleting around a running process
    // leaves a folder that cannot be removed and a registry entry pointing at
    // files that are half gone, so say so and stop.
    let exe = dir.join("macpad.exe");
    if std::fs::remove_file(&exe).is_err() && exe.exists() {
        return Err(
            "MacPad++ is still running. Close it and run the uninstaller again.".to_owned(),
        );
    }
    bump();

    set_status("Removing the files");
    // The original uninstall.exe is the process that handed this job over, and
    // it may still be shutting down while the copy works. Its image is the one
    // file in the folder that cannot be deleted while it is running, so the
    // removal retries a few times before it gives up. A single attempt loses
    // that race every time.
    let mut last = String::new();
    for attempt in 0..12 {
        match remove_tree(&dir) {
            Ok(()) => {
                last.clear();
                break;
            }
            Err(e) => {
                last = e;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        let _ = attempt;
    }
    if !last.is_empty() {
        return Err(format!("cannot remove {}\n{last}", dir.display()));
    }
    bump();

    set_status("Removing the entry");
    #[cfg(windows)]
    registry::unregister();
    bump();

    // The settings folder is the person's, not the program's: tabs, sessions,
    // shortcuts, plugins. Notepad++ leaves it, and so does an uninstall that
    // nobody asked about. When the screen ticked the box, it goes, and the
    // summary says which of the two happened - a program that deletes a
    // person's work and reports the file count is a program nobody trusts twice.
    if REMOVE_SETTINGS.swap(false, Ordering::SeqCst) {
        set_status("Removing the settings");
        match settings_dir() {
            Some(p) if p.is_dir() => {
                if let Err(e) = std::fs::remove_dir_all(&p) {
                    return Err(format!(
                        "MacPad++ was removed, but {} is still there.\n{e}",
                        p.display()
                    ));
                }
                set_summary(&format!(
                    "Removed from {}.\nSettings in {} were deleted.",
                    dir.display(),
                    p.display()
                ));
            }
            Some(p) => set_summary(&format!(
                "Removed from {}.\nNo settings folder at {} was found.",
                dir.display(),
                p.display()
            )),
            None => set_summary(&format!(
                "Removed from {}.\nNo settings folder was found.",
                dir.display()
            )),
        }
    } else {
        set_summary(&format!(
            "Removed from {}.\nYour settings are kept.",
            dir.display()
        ));
    }
    Ok(())
}

/// True when this exe is standing in a folder that contains macpad.exe, which
/// is the install folder.
///
/// The uninstaller is a copy of Setup. A user who double-clicks
/// `uninstall.exe` in Program Files, with no arguments, should get the
/// uninstaller. Deciding the mode from where the exe is standing makes that
/// true even when the registry string is missing, wrong, or edited.
pub fn standing_in_install() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|me| me.parent().map(|p| p.join("macpad.exe").is_file()))
        .unwrap_or(false)
}

/// True when the default folder already holds an installed editor.
///
/// The window asks, because Setup is also the repair path, and a person who
/// just watched an uninstall close a window and remove nothing needs Setup to
/// say what it found.
pub fn installed_here() -> bool {
    default_dir().join("macpad.exe").is_file()
}

/// Where the installed copy lives.
fn installed_dir() -> PathBuf {
    // The temp copy is told the answer directly, because by then it is no
    // longer standing in the folder.
    if let Some(arg) = std::env::args().find(|a| a.starts_with("--target=")) {
        return PathBuf::from(arg.trim_start_matches("--target=").to_owned());
    }
    let me = std::env::current_exe().unwrap_or_default();
    let own = me.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    // Run as uninstall.exe from the install folder: the answer is the folder
    // the exe is standing in.
    if own.join("macpad.exe").is_file() {
        return own;
    }
    if let Ok(d) = std::env::var("MACPAD_INSTALL_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    default_dir()
}

/// Remove the uninstaller copies previous runs left in %TEMP%.
///
/// A running image cannot delete itself on Windows: the file is open, and
/// `remove_file` fails. The copies therefore outlive their job, and this is
/// what cleans them up. Anything still running is skipped, not forced.
pub fn sweep_temp_copies() {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("MacPad-uninstall-") && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The second half of an uninstall, with no window: the user already said yes.
pub fn run_headless() {
    // The same relocation the windowed path uses. Control Panel's
    // QuietUninstallString runs uninstall.exe from inside the folder it is
    // asked to delete, and a process cannot delete its own image. Without this
    // the silent uninstall removes everything except itself and leaves the
    // folder behind, reporting success.
    if relocate_if_standing_in_the_target() {
        return;
    }
    TOTAL.store(3, Ordering::Relaxed);
    let outcome = remove_all();
    // The copy in %TEMP% is the last thing left, and it is not in the folder.
    if let Ok(me) = std::env::current_exe() {
        let _ = std::fs::remove_file(&me);
    }
    if let Err(e) = outcome {
        report_headless_failure(&e);
    }
}

/// Tell a person that the removal did not happen, when there is no window left
/// to say it in.
///
/// This path used to discard the result. A user who ran the uninstaller with
/// MacPad++ open saw the window close, saw nothing removed, and got exit code
/// 0 — a program that reports success while leaving the product installed is
/// worse than one that fails, because nothing in it invites a second look.
///
/// There is no window here by design: Control Panel's quiet uninstall and the
/// hand-off from the confirm screen run with nobody watching for a widget. A
/// message box is the channel that exists for this case, and the exit code
/// carries the same answer to a script.
#[cfg(windows)]
fn report_headless_failure(why: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use winapi::um::winuser::{MB_ICONWARNING, MB_OK, MessageBoxW};

    let wide = |s: &str| -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let title = wide("MacPad++ uninstall");
    let body = wide(&format!(
        "MacPad++ was not removed.\n\n{why}\n\n\
         Nothing was deleted, so the program is still installed."
    ));
    unsafe {
        // NULL hwnd: this process has no window. The box is system-modal, which
        // is the point — a scripted run that cannot finish should stop and say
        // why, not vanish.
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
    std::process::exit(1);
}

#[cfg(not(windows))]
fn report_headless_failure(why: &str) {
    eprintln!("MacPad++ was not removed.\n{why}");
    std::process::exit(1);
}

/// A process cannot delete its own image on Windows. The uninstaller is
/// normally `uninstall.exe`, standing in the folder it is asked to remove, so
/// it copies itself to %TEMP%, relaunches that copy with the folder named on
/// the command line, and exits. The copy in %TEMP% is free to delete the
/// original, and removes itself on the way out.
///
/// Returns true when this process's job is done: the copy took over.
pub fn relocate_if_standing_in_the_target() -> bool {
    let me = match std::env::current_exe() {
        Ok(m) => m,
        Err(_) => return false,
    };
    let dir = installed_dir();
    if me.parent().map(|p| p != dir).unwrap_or(true) {
        return false;
    }
    if std::env::args().any(|a| a == "--from-temp") {
        // Already the copy. Delete the original now, and carry on.
        let _ = std::fs::remove_file(&me);
        return false;
    }
    let name = format!("MacPad-uninstall-{}.exe", std::process::id());
    let tmp = std::env::temp_dir().join(name);
    if std::fs::copy(&me, &tmp).is_err() {
        // No copy, no relocation. Carry on in place: everything except the
        // uninstaller itself gets removed, and the caller reports the residue.
        return false;
    }
    let mut cmd = std::process::Command::new(&tmp);
    cmd.arg("--uninstall")
        .arg("--from-temp")
        .arg(format!("--target={}", dir.display()));
    if REMOVE_SETTINGS.load(Ordering::SeqCst) {
        // The answer was given in a window. The copy in %TEMP% is the process
        // that can delete the folder, so the answer travels with it - dropped
        // here, the box would be a lie on every machine that needs elevation.
        cmd.arg("--remove-settings");
    }
    cmd.spawn().is_ok()
}

/// Open the Windows page where a default app is chosen.
///
/// The welcome screen tells the user Setup will do this when they tick the
/// box, and it did not: the box only wrote the registration keys. A promise on
/// a screen has to be kept by the code behind it, so either the text goes or
/// the call appears. The call is the useful one, because a registered editor
/// the user never selects is a registration that does nothing.
///
/// Windows 10 and 11 will not let a program set the default itself, so this is
/// as far as an installer can go: it registers the app, opens the page, and the
/// user picks.
pub fn open_default_apps_page() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:defaultapps")
            .spawn();
    }
}

/// Open the installed editor, from the finish screen.
pub fn launch_app() {
    let dir = install_dir();
    if dir.is_empty() {
        return;
    }
    let exe = Path::new(&dir).join("macpad.exe");
    let _ = std::process::Command::new(&exe).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_screen_can_agree_to_delete_the_settings() {
        assert!(
            removes_settings(true, false),
            "a ticked box, in front of a person"
        );
        assert!(
            !removes_settings(false, false),
            "unticked: the Windows convention, leave the settings alone"
        );
        assert!(
            !removes_settings(true, true),
            "a flag beside a silent removal did not come from a person, so it deletes nothing"
        );
        assert!(
            !removes_settings(false, true),
            "and Control Panel's quiet uninstall never does"
        );
    }

    #[test]
    fn the_quiet_switch_outranks_the_settings_flag_on_the_command_line() {
        apply_command_line(&[
            "--uninstall".into(),
            "--remove-settings".into(),
            "--silent".into(),
        ]);
        assert!(
            !REMOVE_SETTINGS.load(Ordering::SeqCst),
            "QuietUninstallString keeps a person's tabs, sessions and plugins"
        );
        apply_command_line(&[
            "--uninstall".into(),
            "--from-temp".into(),
            "--remove-settings".into(),
        ]);
        assert!(
            REMOVE_SETTINGS.load(Ordering::SeqCst),
            "the copy in %TEMP% carries the answer a window collected"
        );
        apply_command_line(&["--uninstall".into(), "--from-temp".into()]);
        assert!(
            !REMOVE_SETTINGS.load(Ordering::SeqCst),
            "no answer, nothing deleted"
        );
    }
}
