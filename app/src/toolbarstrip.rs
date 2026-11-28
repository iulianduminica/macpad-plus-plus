//! The toolbar strip: Notepad++'s 32 standard buttons, in upstream's order.
//!
//! The buttons fire the same commands the menus do, so the toolbar adds no
//! behaviour and cannot drift from the menu: there is one `Command` enum and the
//! dispatch is shared. What the toolbar does add is reach - a command with no
//! shortcut and a menu item three deep is slow to invoke, and that is the reason
//! Notepad++ has a toolbar.

use crate::commands::Command;
use crate::i18n;
use crate::toolbar::SLOTS;

/// The label for one button.
///
/// Notepad++ uses an .ico per command. MacPad++ ships no icon atlas, and the
/// first version of this strip used emoji code points - which egui's bundled
/// fonts do not contain, so all 32 buttons drew as empty boxes. A screenshot
/// caught it; the unit tests passed, because a box is a glyph too.
///
/// So: short words, from the same font that renders the menus. They are wider
/// than icons and they are unambiguous, which is the trade worth making when
/// there are no icons to draw.
fn label(cmd: Option<Command>) -> &'static str {
    use Command::*;
    match cmd {
        Some(New) => "New",
        Some(Open) => "Open",
        Some(Save) => "Save",
        Some(SaveAll) => "Save All",
        Some(Close) => "Close",
        Some(CloseAllDocs) => "Close All",
        Some(Print) => "Print",
        Some(Cut) => "Cut",
        Some(Copy) => "Copy",
        Some(Paste) => "Paste",
        Some(Undo) => "Undo",
        Some(Redo) => "Redo",
        Some(Find) => "Find",
        Some(Replace) => "Replace",
        Some(IncreaseFontSize) => "Zoom In",
        Some(DecreaseFontSize) => "Zoom Out",
        Some(ToggleSyncScroll) => "Sync V",
        Some(ToggleSyncScrollH) => "Sync H",
        Some(ToggleWrap) => "Wrap",
        Some(ShowAllCharacters) => "Symbols",
        Some(ToggleIndentGuides) => "Guides",
        Some(DefineLanguage) => "UDL",
        Some(ToggleDocMap) => "Map",
        Some(DocList) => "Docs",
        Some(ToggleFunctionList) => "Funcs",
        Some(OpenFolderAsWorkspace) => "Folder",
        Some(ToggleMonitoring) => "Tail",
        Some(StartRecording) => "Record",
        Some(StopRecording) => "Stop",
        Some(RunMacro) => "Play",
        Some(RunMultiple) => "Play xN",
        Some(SaveMacro) => "Save Macro",
        _ => "?",
    }
}

/// Draw the strip. Returns the commands the user invoked, in click order.
/// `small` is Notepad++'s small-icon setting: the same buttons, smaller.
pub fn strip(ui: &mut egui::Ui, small: bool, cmds: &mut Vec<Command>) {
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
            // The button sizes to its text. A fixed width with a large font
            // clipped every label to nothing, which a screenshot caught and no
            // unit test could: the button existed and the text existed.
            let btn = egui::Button::new(
                egui::RichText::new(label(Some(cmd)))
                    .size(if small { 11.0 } else { 13.0 })
                    .color(ui.visuals().text_color()),
            )
            .min_size(egui::vec2(0.0, 20.0))
            .fill(ui.visuals().extreme_bg_color);
            if ui.add(btn).on_hover_text(tip).clicked() {
                cmds.push(cmd);
            }
        }
    });
}
