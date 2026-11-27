// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Entry point: parse the command line, build the window, run the event loop.
//!
//! Files given on the command line open at startup, the way Notepad++ does:
//! `macpad README.md src\main.rs`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cli;
mod cliphist;
mod commands;
mod docmap;
mod find;
mod i18n;
mod keymap;
mod linecommands;
mod r#macro;
mod printpreview;
mod session;
mod settings;
mod split;
mod textarea;
mod tray;
mod wrap;

use app::MacPadApp;

/// Print text where a caller can see it, from a windows-subsystem app.
///
/// A GUI app starts with no console, and Rust caches the standard handles at
/// startup, so `println!` goes nowhere. Attaching to the parent's console and
/// writing to the handle it hands back is what makes `macpad -help` print in the
/// terminal that asked. When there is no console to attach to, the text goes to
/// the debug log, which is where a developer will find it.
#[cfg(windows)]
fn print_to_caller(text: &str) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn WriteFile(
            h: *mut core::ffi::c_void,
            buf: *const u8,
            n: u32,
            written: *mut u32,
            ov: *mut core::ffi::c_void,
        ) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    // STD_OUTPUT_HANDLE is (DWORD)-11, not a small integer. Getting this wrong
    // is silent: GetStdHandle returns an invalid handle and the text falls back
    // to stderr, which is exactly what it did.
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    const INVALID_HANDLE: *mut core::ffi::c_void = !0_usize as *mut core::ffi::c_void;
    // A redirected stdout is already a usable handle, so try that first: it is
    // what `macpad -help > out.txt` gives us, and it needs no console.
    let mut handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if handle.is_null() || handle == INVALID_HANDLE {
        // Otherwise attach to the console of whoever launched us, which is what
        // makes `macpad -help` print in the terminal it was typed into.
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            eprintln!("{text}");
            return;
        }
        handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if handle.is_null() || handle == INVALID_HANDLE {
            eprintln!("{text}");
            return;
        }
    }
    let bytes = text.as_bytes();
    let mut written = 0u32;
    unsafe {
        WriteFile(
            handle,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            core::ptr::null_mut(),
        );
    }
}

#[cfg(not(windows))]
fn print_to_caller(text: &str) {
    println!("{text}");
}

fn main() -> eframe::Result {
    let settings = settings::Settings::load();
    let cli = cli::parse(std::env::args_os().skip(1));
    if cli.help {
        print_to_caller(cli::USAGE);
        return Ok(());
    }

    let mut builder = egui::ViewportBuilder::default()
        .with_inner_size([settings.window.width, settings.window.height])
        .with_min_inner_size([480.0, 320.0])
        .with_maximized(settings.window.maximized)
        .with_title("MacPad++");
    if let Some((x, y)) = cli.position {
        builder = builder.with_position([x as f32, y as f32]);
    }
    if cli.minimised {
        builder = builder.with_visible(false);
    }

    let options = eframe::NativeOptions {
        viewport: builder,
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "MacPad++",
        options,
        Box::new(move |cc| Ok(Box::new(MacPadApp::new(cc, cli.clone())))),
    )
}
