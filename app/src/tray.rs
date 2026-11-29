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

/// The 32×32 icon's pixels, drawn here so the app needs no image file: the
/// logo's gear, in the logo's orange, on the logo's navy.
///
/// Not the whole logo. At 32 px the wordmark is unreadable and the chameleon is
/// a pile of green pixels, so a faithful copy of the logo is a smudge; the gear
/// is the one element that keeps its shape, and it is the Rust identity the
/// brand is built on. The colours are sampled from the logo file, not chosen.
///
/// Supersampled 4×16. The gear has eight teeth and a centre hole, and at this
/// size each is two or three pixels across, so a hard per-pixel test leaves the
/// teeth jagged and the hole lopsided. Averaging coverage over 16 sub-samples is
/// what makes it read as a gear rather than a blob.
pub fn icon_pixels() -> Vec<u8> {
    const S: usize = ICON_SIZE;
    const NAVY: [f32; 3] = [0x23 as f32, 0x2B as f32, 0x38 as f32];
    const ORANGE: [f32; 3] = [0xCF as f32, 0x57 as f32, 0x1B as f32];
    const SS: usize = 4;
    const SAMPLES: f32 = (SS * SS) as f32;

    let c = (S as f32 - 1.0) / 2.0;
    let r_tip = 12.5f32; // the tooth tip
    let r_root = 9.0f32; // where the teeth meet the body
    let r_hole = 4.2f32; // the navy centre
    let corner = 4.0f32; // the square's corner radius
    let teeth = 8.0f32;
    let half = 0.34f32; // tooth half-width, as a fraction of the 45° period

    let mut rgba = vec![0u8; S * S * 4];
    for py in 0..S {
        for px in 0..S {
            let mut in_square = 0u32;
            let mut in_gear = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32 - c;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32 - c;

                    // The rounded square, by the distance from its corner disc.
                    let dx = (x.abs() - (c - corner)).max(0.0);
                    let dy = (y.abs() - (c - corner)).max(0.0);
                    if (dx * dx + dy * dy).sqrt() <= corner {
                        in_square += 1;
                    }

                    let r = (x * x + y * y).sqrt();
                    if r > r_hole && r < r_root {
                        in_gear += 1;
                    } else if r >= r_root && r <= r_tip {
                        // A tooth is a wedge: eight of them, each 34% of a
                        // 45° period, centred on the period's middle.
                        let a = y.atan2(x) * teeth / (2.0 * std::f32::consts::PI);
                        let t = a.rem_euclid(1.0);
                        if (t - 0.5).abs() < half {
                            in_gear += 1;
                        }
                    }
                }
            }
            let g = in_gear as f32 / SAMPLES;
            let a = in_square as f32 / SAMPLES;
            let i = (py * S + px) * 4;
            rgba[i] = (NAVY[0] * (1.0 - g) + ORANGE[0] * g) as u8;
            rgba[i + 1] = (NAVY[1] * (1.0 - g) + ORANGE[1] * g) as u8;
            rgba[i + 2] = (NAVY[2] * (1.0 - g) + ORANGE[2] * g) as u8;
            rgba[i + 3] = (a * 255.0) as u8;
        }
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
    fn the_icon_is_the_brands_gear_on_the_brands_navy() {
        let rgba = icon_pixels();
        let alpha = |x: usize, y: usize| rgba[(y * ICON_SIZE + x) * 4 + 3];
        let rgb = |x: usize, y: usize| {
            let i = (y * ICON_SIZE + x) * 4;
            (rgba[i], rgba[i + 1], rgba[i + 2])
        };
        let is_navy = |x: usize, y: usize| rgb(x, y) == (0x23, 0x2B, 0x38);
        let is_orange = |x: usize, y: usize| rgb(x, y) == (0xCF, 0x57, 0x1B);

        // The square's shape: painted in the middle, cut away at the corners.
        assert!(alpha(16, 16) > 0, "the centre is painted");
        assert_eq!(alpha(0, 0), 0, "the corners are transparent");
        assert_eq!(alpha(31, 31), 0);

        // The gear, by its geometry. The centre is a hole, so the navy shows
        // through; the body is orange; a tooth is orange where the teeth are and
        // navy in the gap between them. That last pair is the whole point: a disc
        // with no teeth and no hole passes every other check and is not a gear.
        // The pixels are picked at full sub-sample coverage - the ones on a tooth
        // edge are blended by the supersampling and cannot be compared exactly.
        assert!(is_navy(15, 15), "the centre is a hole, not a disc");
        assert!(is_orange(15, 8), "the body above the hole is orange");
        assert!(is_orange(5, 20), "a tooth is drawn at 202.5 degrees");
        assert!(is_navy(26, 15), "the gap between teeth on the axis is open");

        // The colours are the logo's, sampled from the file - not a blue square
        // with a letter in it, which is what this function used to draw.
        assert!(is_navy(1, 15), "the square is the logo's navy");
        assert!(
            !rgba
                .chunks(4)
                .any(|p| p[3] > 0 && p[0] == 0x4f && p[1] == 0x8f),
            "the placeholder blue is gone"
        );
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
