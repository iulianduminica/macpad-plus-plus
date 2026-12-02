// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Best-effort host for Notepad++ C-ABI plugin DLLs.
//!
//! Notepad++ loads a plugin by resolving two MSVC-decorated entry points,
//! calling `setInfoCallback(NppData)` to share its window handles, then
//! `getInfoCallback(NbFuncItem*)` to read the plugin's name and command table.
//! MacPad++ performs the same handshake and puts the commands in a Plugins
//! menu.
//!
//! What works: plugins whose commands do their work in the DLL — file
//! conversion, text transforms, dialogs of their own.
//! What cannot work: a plugin that drives the editor through Scintilla
//! messages, because MacPad++ draws its own text and has no Scintilla window
//! to message. Such commands are listed and marked, never invoked.
//!
//! Only the 64-bit ABI is implemented.

pub mod abi;
pub mod answer;
pub mod host;
pub mod imports;
pub mod messages;
pub mod subclass;

pub use abi::{
    DockRegistration, DockedWidgetData, FuncItem, GetInfoCallback, NbFuncItem, NppData,
    SetInfoCallback, array_str, set_array_str, wide_str,
};
pub use answer::{Answer, DocInfo, Effect, Snapshot};
pub use host::{Plugin, PluginCommand, PluginError, PluginHost};
pub use messages::{NPP_VERSION, is_handled, name_of};
pub use subclass::{install, set_snapshot_and_drain, uninstall};
