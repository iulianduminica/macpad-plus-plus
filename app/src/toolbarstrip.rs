//! The toolbar strip: Notepad++'s 32 standard buttons, in upstream's order.
//!
//! The buttons fire the same commands the menus do, so the toolbar adds no
//! behaviour and cannot drift from the menu: there is one `Command` enum and the
//! dispatch is shared. What the toolbar does add is reach - a command with no
//! shortcut and a menu item three deep is slow to invoke, and that is the reason
//! Notepad++ has a toolbar.
//!
//! The buttons are icons, drawn by `crate::toolbaricons`. They used to be words,
//! because the first attempt at icons used emoji code points that egui's bundled
//! fonts do not contain and all 32 drew as empty boxes.

use crate::commands::Command;
use crate::i18n;
use crate::toolbar::SLOTS;

/// Draw the strip. Returns the commands the user invoked, in click order.
/// `small` is Notepad++'s small-icon setting: the same buttons, smaller.
pub fn strip(ui: &mut egui::Ui, small: bool, cmds: &mut Vec<Command>) {
    let side = if small { 22.0 } else { 26.0 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for slot in SLOTS {
            let Some(cmd) = slot.cmd else {
                // Notepad++'s separators group the buttons; drawing them keeps
                // the strip scannable at a glance.
                ui.add(egui::Label::new(egui::RichText::new("\u{2502}").weak()).selectable(false));
                continue;
            };
            let tip = i18n::t(slot.label_key);
            // A slot whose command has no icon is a defect, not a design choice:
            // the fallback dot would look intentional on screen. Ask for the icon
            // explicitly so the omission is visible in the strip, and the test
            // that pairs the two lists is what fails.
            debug_assert!(
                crate::toolbaricons::has_icon(cmd),
                "toolbar slot for {cmd:?} has no icon"
            );
            // The button is a fixed square, like Notepad++'s, and the icon is
            // painted into it afterwards. The order matters: the button owns the
            // frame, the hover highlight and the click, and the icon goes on top
            // of the layer it created, so the button stays the thing under the
            // cursor.
            let btn = egui::Button::new(egui::RichText::new(""))
                .min_size(egui::vec2(side, side))
                .fill(ui.visuals().extreme_bg_color);
            let resp = ui.add(btn).on_hover_text(tip);
            crate::toolbaricons::draw(
                ui.painter(),
                resp.rect,
                Some(cmd),
                ui.visuals().text_color(),
                if small { 0.85 } else { 1.0 },
            );
            if resp.clicked() {
                cmds.push(cmd);
            }
        }
    });
}
