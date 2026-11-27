// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! System tray: an icon with a menu, and the window show/hide it drives.
//!
//! Notepad++ has no tray of its own; plugins add one. MacPad++ builds the icon
//! in code — no `.ico` asset to ship — and polls the tray's event channels from
//! the update loop, which is the pattern the crate documents for an app that
//! already owns an event loop (here, winit's).

use std::collections::HashMap;

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// What the user asked for through the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// Left-click on the icon, or the menu's show/hide item.
    Toggle,
    New,
    Open,
    Quit,
    /// Notepad++'s tray menu: bring the window back and give it focus, and a new
    /// document seeded with the clipboard.
    Activate,
    NewAndPaste,
    /// Remove the icon without quitting. The setting brings it back.
    CloseIcon,
}

pub const ICON_SIZE: usize = 32;

/// The 32×32 icon's pixels, drawn here so the app needs no image file: a blue
/// rounded square with a white `M`.
pub fn icon_pixels() -> Vec<u8> {
    const S: usize = ICON_SIZE;
    let mut rgba = vec![0u8; S * S * 4];
    let blue = [0x4f, 0x8f, 0xcc, 255];
    let white = [0xff, 0xff, 0xff, 255];

    let mut put = |x: isize, y: isize, c: [u8; 4]| {
        if x < 0 || y < 0 || x >= S as isize || y >= S as isize {
            return;
        }
        let i = ((y as usize) * S + x as usize) * 4;
        rgba[i..i + 4].copy_from_slice(&c);
    };

    // Rounded square: skip the corners.
    for y in 0..S as isize {
        for x in 0..S as isize {
            let corner = (x < 4 && y < 4)
                || (x >= (S as isize - 4) && y < 4)
                || (x < 4 && y >= (S as isize - 4))
                || (x >= (S as isize - 4) && y >= (S as isize - 4));
            if !corner {
                put(x, y, blue);
            }
        }
    }

    // The letter M: two stems and two diagonals.
    for y in 8..24 {
        put(9, y, white);
        put(10, y, white);
        put(21, y, white);
        put(22, y, white);
    }
    for k in 0..12 {
        put(11 + k, 8 + k, white);
        put(20 - k, 8 + k, white);
        put(11 + k, 9 + k, white);
        put(20 - k, 9 + k, white);
    }
    rgba
}

pub fn make_icon() -> Result<Icon, String> {
    Icon::from_rgba(icon_pixels(), ICON_SIZE as u32, ICON_SIZE as u32).map_err(|e| e.to_string())
}

/// The tray, with the menu ids mapped to actions.
pub struct Tray {
    _icon: TrayIcon,
    ids: HashMap<MenuId, TrayAction>,
}

/// The tray menu's labels, in the user's language. Passed as one value: the
/// menu has eight strings and a positional argument list that long is a function
/// whose call sites can transpose two labels with nothing to catch it.
pub struct TrayLabels<'a> {
    pub tooltip: &'a str,
    pub show: &'a str,
    pub new: &'a str,
    pub open: &'a str,
    pub quit: &'a str,
    pub activate: &'a str,
    pub new_paste: &'a str,
    pub close_icon: &'a str,
}

impl Tray {
    /// Create the tray icon. Call this from inside the event loop: on Windows
    /// the icon needs a running loop to attach to.
    pub fn build(labels: &TrayLabels) -> Result<Self, String> {
        let menu = Menu::new();
        let mut ids = HashMap::new();

        let toggle = MenuItem::new(labels.show, true, None);
        ids.insert(toggle.id().clone(), TrayAction::Toggle);
        menu.append(&toggle).map_err(|e| e.to_string())?;

        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;

        for (label, action) in [
            (labels.new, TrayAction::New),
            (labels.open, TrayAction::Open),
        ] {
            let item = MenuItem::new(label, true, None);
            ids.insert(item.id().clone(), action);
            menu.append(&item).map_err(|e| e.to_string())?;
        }

        // Notepad++'s tray menu has Activate at the top, New and Paste alongside
        // New, and a way to drop the icon without quitting.
        for (label, action) in [
            (labels.activate, TrayAction::Activate),
            (labels.new_paste, TrayAction::NewAndPaste),
            (labels.close_icon, TrayAction::CloseIcon),
        ] {
            let item = MenuItem::new(label, true, None);
            ids.insert(item.id().clone(), action);
            menu.append(&item).map_err(|e| e.to_string())?;
        }

        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        let quit = MenuItem::new(labels.quit, true, None);
        ids.insert(quit.id().clone(), TrayAction::Quit);
        menu.append(&quit).map_err(|e| e.to_string())?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(labels.tooltip)
            .with_icon(make_icon()?)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self { _icon: icon, ids })
    }

    /// Set the hover text, so the tray can show the active file.
    pub fn set_tooltip(&self, text: &str) {
        let _ = self._icon.set_tooltip(Some(text));
    }

    /// Drain the tray and menu event channels.
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if let Some(action) = self.ids.get(&ev.id) {
                out.push(*action);
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            // A click on the icon shows, hides, or restores the window.
            if matches!(
                ev,
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                }
            ) {
                out.push(TrayAction::Toggle);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_full_32x32_rgba_buffer() {
        let rgba = icon_pixels();
        assert_eq!(rgba.len(), ICON_SIZE * ICON_SIZE * 4);
        // The buffer must satisfy the platform icon's own size contract.
        assert!(make_icon().is_ok());
    }

    #[test]
    fn the_icon_has_paint_in_the_middle_and_transparency_at_the_corners() {
        let rgba = icon_pixels();
        let alpha = |x: usize, y: usize| rgba[(y * ICON_SIZE + x) * 4 + 3];
        assert!(alpha(16, 16) > 0, "the centre is painted");
        assert_eq!(alpha(0, 0), 0, "the corners are transparent");
        assert_eq!(alpha(31, 31), 0);
        // The white of the M is present.
        let white = |x: usize, y: usize| {
            let i = (y * ICON_SIZE + x) * 4;
            rgba[i] == 0xff && rgba[i + 1] == 0xff && rgba[i + 2] == 0xff
        };
        assert!(white(9, 12), "the left stem of the M is drawn");
        assert!(white(22, 12), "the right stem of the M is drawn");
    }

    #[test]
    fn actions_are_distinct_and_copyable() {
        let a = [
            TrayAction::Toggle,
            TrayAction::New,
            TrayAction::Open,
            TrayAction::Quit,
        ];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in a.iter().enumerate() {
                assert_eq!(x == y, i == j);
            }
        }
    }
}
