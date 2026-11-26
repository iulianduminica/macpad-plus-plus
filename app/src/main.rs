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
mod cliphist;
mod commands;
mod docmap;
mod find;
mod i18n;
mod keymap;
mod linecommands;
mod r#macro;
mod session;
mod settings;
mod split;
mod textarea;
mod tray;
mod wrap;

use std::path::PathBuf;

use app::MacPadApp;

fn main() -> eframe::Result {
    let settings = settings::Settings::load();
    let files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([settings.window.width, settings.window.height])
            .with_min_inner_size([480.0, 320.0])
            .with_maximized(settings.window.maximized)
            .with_title("MacPad++"),
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "MacPad++",
        options,
        Box::new(move |cc| Ok(Box::new(MacPadApp::new(cc, files.clone())))),
    )
}
