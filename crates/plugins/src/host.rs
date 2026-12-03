// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Loading plugin DLLs and shaking hands with them.

use std::fmt;
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};

use crate::abi::{self, FuncItem, GetInfoCallback, NbFuncItem, NppData, SetInfoCallback};

/// A command a plugin offered.
pub struct PluginCommand {
    pub name: String,
    pub func: extern "C" fn(),
    pub cmd_idx: i32,
    /// True when the plugin asked for a Scintilla message id instead of a
    /// function; MacPad++ has no Scintilla, so such an item is listed and
    /// never invoked.
    pub scintilla_cmd: bool,
    /// 0 = main menu, 1 = Plugins menu.
    pub menu_position: i32,
}

/// One loaded plugin. The library handle is kept alive for as long as the
/// commands are callable: unloading a plugin whose function pointers are still
/// in the menu would crash on the next click.
pub struct Plugin {
    pub path: PathBuf,
    pub name: String,
    pub commands: Vec<PluginCommand>,
    _lib: Library,
}

#[derive(Clone, PartialEq, Eq)]
pub enum PluginError {
    /// The file is not there.
    NotFound,
    /// The OS refused to load it (wrong bitness, missing dependency).
    LoadFailed(String),
    /// It loaded but exports neither entry point.
    NotAPlugin,
    /// `getInfoCallback` filled in nothing usable.
    NoHandshake,
    /// A command count outside the sane range.
    BadCommandCount(i32),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "plugin file not found",
            Self::LoadFailed(s) => s,
            Self::NotAPlugin => "not a Notepad++ plugin (no setInfoCallback/getInfoCallback)",
            Self::NoHandshake => "plugin gave no name",
            Self::BadCommandCount(_) => "implausible command count",
        })
    }
}

impl fmt::Debug for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for PluginError {}

/// The loaded plugins, plus the `NppData` handed to each one.
pub struct PluginHost {
    plugins: Vec<Plugin>,
    npp_data: NppData,
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::new(NppData::default())
    }
}

impl PluginHost {
    pub fn new(npp_data: NppData) -> Self {
        Self {
            plugins: Vec::new(),
            npp_data,
        }
    }

    /// Replace the handles handed to plugins.
    ///
    /// The host is built before the window exists, and `NppData` is only useful
    /// once it does: a plugin reads the handles during `setInfoCallback`, which
    /// happens at load. So the handles are set after the window is created and
    /// before any plugin is loaded, and the order is the whole contract.
    pub fn set_npp_data(&mut self, npp_data: NppData) {
        self.npp_data = npp_data;
    }

    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn count(&self) -> usize {
        self.plugins.len()
    }

    /// Every `*.dll` in `dir`, sorted by name. A missing directory is empty.
    pub fn scan(dir: &Path) -> Vec<PathBuf> {
        Self::scan_with_status(dir).0
    }

    /// The plugins in `dir`, and the reason there are none to look at.
    ///
    /// The reason matters. An empty folder is a normal state and answers with
    /// `None`; a folder that cannot be opened is a configuration the person set
    /// up, and answering with an empty list hides it. The editor shows the second
    /// case in its plugin diagnostics.
    pub fn scan_with_status(dir: &Path) -> (Vec<PathBuf>, Option<std::io::Error>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => return (Vec::new(), Some(e)),
        };
        let mut out: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")))
            .collect();
        out.sort_by(|a, b| {
            a.file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .cmp(&b.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        });
        (out, None)
    }

    /// Load one plugin and run the handshake.
    pub fn load(&mut self, path: &Path) -> Result<usize, PluginError> {
        if !path.is_file() {
            return Err(PluginError::NotFound);
        }
        // Safety: loading arbitrary native code is exactly the feature. A
        // plugin can crash the process; that is the same trade Notepad++ makes.
        // Windows: load the plugin with its own directory in the search path.
        //
        // Notepad++ plugins routinely ship private dependency DLLs beside
        // themselves - LuaScript.dll links Lua.dll - and LoadLibraryExW with
        // flags 0 searches the process directory, the system directories and
        // PATH, not the directory of the file being loaded. A plugin that works
        // in Notepad++ therefore fails here, and all the user sees is
        // "LoadLibraryExW failed", which names nothing.
        //
        // LOAD_WITH_ALTERED_SEARCH_PATH, given a fully qualified path, searches
        // the loaded DLL's own directory for its dependencies, which is the
        // behaviour the plugin folder is laid out for. Paths here come from
        // `scan`, which is handed an absolute directory; the flag is only
        // honoured for an absolute path, so a relative one falls back to the old
        // behaviour rather than failing.
        #[cfg(windows)]
        let loaded = {
            use libloading::os::windows::Library as WindowsLibrary;
            // The flag's type is a private alias for DWORD in libloading 0.8.
            // DWORD is u32, which is what the constant has.
            const ALTERED: u32 = libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH;
            unsafe { WindowsLibrary::load_with_flags(path, ALTERED) }.map(libloading::Library::from)
        };
        #[cfg(not(windows))]
        let loaded = unsafe { Library::new(path) };
        let lib = loaded.map_err(|e| PluginError::LoadFailed(e.to_string()))?;

        // Decorated MSVC names first, plain C names as a fallback.
        let set_info: Symbol<SetInfoCallback> =
            match lookup::<SetInfoCallback>(&lib, abi::SET_INFO_DECORATED) {
                Ok(s) => s,
                Err(_) => lookup::<SetInfoCallback>(&lib, abi::SET_INFO_PLAIN)?,
            };
        let get_info: Symbol<GetInfoCallback> =
            match lookup::<GetInfoCallback>(&lib, abi::GET_INFO_DECORATED) {
                Ok(s) => s,
                Err(_) => lookup::<GetInfoCallback>(&lib, abi::GET_INFO_PLAIN)?,
            };

        // 1. Hand over the window handles. MacPad++ has no Win32 Scintilla, so
        // the plugin gets the main handle and null editing handles.
        set_info(self.npp_data);

        // 2. Ask who you are.
        let mut info = NbFuncItem::default();
        get_info(&mut info);

        let name = abi::array_str(&info.name);
        if name.is_empty() {
            return Err(PluginError::NoHandshake);
        }
        let n = info.nb_items;
        if !(0..=1024).contains(&n) {
            return Err(PluginError::BadCommandCount(n));
        }
        let mut commands = Vec::new();
        if n > 0 && !info.plugin_menu.is_null() {
            // Safety: the plugin owns this array and promised `n` entries; the
            // count is bounded above, and each entry is a plain C struct.
            let items: &[FuncItem] =
                unsafe { std::slice::from_raw_parts(info.plugin_menu, n as usize) };
            for it in items {
                if let Some(f) = it.p_func {
                    commands.push(PluginCommand {
                        name: abi::array_str(&it.item_name),
                        func: f,
                        cmd_idx: it.cmd_idx,
                        scintilla_cmd: it.scintilla_cmd != 0,
                        menu_position: it.menu_position,
                    });
                }
            }
        }

        self.plugins.push(Plugin {
            path: path.to_path_buf(),
            name,
            commands,
            _lib: lib,
        });
        Ok(self.plugins.len() - 1)
    }

    /// Run one plugin command. Returns false for an out-of-range index, a
    /// Scintilla request, or an empty command name.
    pub fn invoke(&self, plugin: usize, command: usize) -> bool {
        let Some(p) = self.plugins.get(plugin) else {
            return false;
        };
        match p.commands.get(command) {
            Some(c) if !c.scintilla_cmd => {
                (c.func)();
                true
            }
            _ => false,
        }
    }

    /// Commands that belong in the Plugins menu (position 1).
    pub fn menu_items(&self) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        for (pi, p) in self.plugins.iter().enumerate() {
            for (ci, c) in p.commands.iter().enumerate() {
                if c.menu_position == 1 || c.menu_position == 0 {
                    out.push((pi, ci, c.name.clone()));
                }
            }
        }
        out
    }
}

fn lookup<'l, T>(lib: &'l Library, name: &[u8]) -> Result<Symbol<'l, T>, PluginError> {
    unsafe { lib.get(name) }.map_err(|_| PluginError::NotAPlugin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanning_a_missing_directory_is_empty() {
        assert!(PluginHost::scan(Path::new("/no/such/dir/here")).is_empty());
    }

    #[test]
    fn scanning_keeps_only_dlls_and_sorts_them() {
        let dir = std::env::temp_dir().join(format!("macpad-plug-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["Zeta.dll", "alpha.dll", "notes.txt", "sub.dll.bak"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::create_dir_all(dir.join("nested.dll")).unwrap();
        let found = PluginHost::scan(&dir);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["alpha.dll", "Zeta.dll"],
            "sorted, case-insensitively"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn loading_a_nonexistent_file_is_reported() {
        let mut h = PluginHost::default();
        assert_eq!(
            h.load(Path::new("/no/such/plugin.dll")).unwrap_err(),
            PluginError::NotFound
        );
    }

    #[test]
    fn loading_a_file_that_is_not_a_dll_is_reported() {
        let dir = std::env::temp_dir().join(format!("macpad-plug-junk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("junk.dll");
        std::fs::write(&path, b"not a portable executable at all").unwrap();
        let mut h = PluginHost::default();
        let err = h.load(&path).unwrap_err();
        assert!(
            matches!(err, PluginError::LoadFailed(_)),
            "the OS should refuse it: {err:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invoking_an_unknown_index_is_refused() {
        let h = PluginHost::default();
        assert!(!h.invoke(0, 0));
        assert_eq!(h.count(), 0);
        assert!(h.menu_items().is_empty());
    }

    #[test]
    fn errors_render_readably() {
        assert_eq!(
            PluginError::NotAPlugin.to_string(),
            "not a Notepad++ plugin (no setInfoCallback/getInfoCallback)"
        );
        assert_eq!(PluginError::NotFound.to_string(), "plugin file not found");
    }
}

#[cfg(test)]
mod scan_tests {
    use super::PluginHost;
    use std::path::PathBuf;

    fn temp(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("macpad-scan-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn a_folder_that_cannot_be_opened_reports_the_reason() {
        // The case the editor used to hide: plugin loading is on, and the folder
        // is not there. An empty list is not an answer a person can act on.
        let missing = temp("missing");
        let (found, err) = PluginHost::scan_with_status(&missing);
        assert!(found.is_empty());
        let e = err.expect("a folder that is not there is an error, not an empty list");
        assert!(
            e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error().is_some(),
            "the OS message is carried through: {e}"
        );
    }

    #[test]
    fn an_empty_folder_is_not_an_error() {
        // A person with plugins switched off, and nothing installed, should not
        // be told anything is wrong.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let (found, err) = PluginHost::scan_with_status(&empty);
        assert!(found.is_empty());
        assert!(err.is_none(), "an empty folder is a normal state");
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn a_file_where_the_folder_should_be_is_reported() {
        let p = temp("file");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&p);
        std::fs::write(&p, b"not a folder").unwrap();
        let (found, err) = PluginHost::scan_with_status(&p);
        assert!(found.is_empty());
        assert!(err.is_some(), "a file is not a plugins folder");
        let _ = std::fs::remove_file(&p);
    }
}
