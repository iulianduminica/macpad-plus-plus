// A GUI with no console. Rust builds a console-subsystem image by default, so
// starting Setup from Explorer put a black command window behind it: a second
// window the user did not ask for and cannot account for.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! MacPad++ setup.
//!
//! A custom installer, drawn by egui, in the same stack as the editor it
//! installs. The reference has no title bar, no Next and Cancel row, and no
//! wizard chrome: one navy field, a mark, a heading, two lines of grey, and a
//! single purple pill. NSIS cannot produce that, because the caption and the
//! button row belong to the dialog template and are not the script's to
//! remove. So the window is ours.
//!
//! The install itself is in `install.rs`. This file is the window.

mod install;
mod palette;
#[cfg(windows)]
mod winicon;

use eframe::CreationContext;
use egui::{Color32, FontId, Pos2, Rect, Stroke, Vec2};

use crate::palette::*;

/// The vertical rhythm. Every gap in the window is one of these, so the
/// spacing is one decision written down, not a number typed at each call.
const GAP_XL: f32 = 34.0;
const GAP_L: f32 = 24.0;
const GAP_M: f32 = 14.0;
const GAP_S: f32 = 8.0;

/// The logo, as raw RGBA. Decoding a PNG needs a decoder, and shipping one to
/// read 160x160 pixels is a dependency for 100 KB of data. The generator writes
/// this file next to the PNG.
const LOGO: &[u8] = include_bytes!("../tools/artwork/logo.rgba");
const LOGO_SIZE: [usize; 2] = [256, 256];

#[derive(PartialEq, Clone, Copy)]
pub enum Mode {
    Install,
    Uninstall,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Stage {
    Welcome,
    Installing,
    Done,
    Failed,
}

pub struct Setup {
    mode: Mode,
    remove_settings: bool,
    stage: Stage,
    logo: Option<egui::TextureHandle>,
    /// The one question Setup asks: make MacPad++ the default text editor.
    default_editor: bool,
    progress: f32,
    status: String,
    detail: String,
    /// True when the install registered MacPad++ as a text editor, so the
    /// finish screen can offer the page where the user picks it.
    offered_editor: bool,
    /// Set once, so a double click cannot start the install twice.
    started: bool,
    running: bool,
}

impl Setup {
    pub fn new(cc: &CreationContext<'_>, mode: Mode) -> Self {
        let img = egui::ColorImage::from_rgba_unmultiplied(LOGO_SIZE, LOGO);
        let logo = Some(cc.egui_ctx.load_texture("logo", img, Default::default()));

        // The taskbar shows the window class icon, and winit registers its
        // class with the generic application tile. The exe carries the brand
        // icon, so the live window has to be told. The handle is available
        // here, on the creation context, and the window already exists.
        #[cfg(windows)]
        {
            use raw_window_handle::HasWindowHandle as _;
            if let Ok(h) = cc.window_handle() {
                if let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw() {
                    winicon::apply(w.hwnd.get() as *mut _);
                }
            }
        }

        Self {
            mode,
            remove_settings: false,
            stage: Stage::Welcome,
            logo,
            default_editor: true,
            progress: 0.0,
            status: String::new(),
            detail: String::new(),
            offered_editor: false,
            started: false,
            running: false,
        }
    }

    /// The pill the reference is built around: a filled rounded rectangle,
    /// white type centred in it, an arrow, and a colour that answers the
    /// pointer.
    ///
    /// Painted by hand rather than built out of `egui::Button`, because a
    /// Button takes its fill once, at construction, so a hover colour needs
    /// the hover state before the widget exists. Allocating the rect first and
    /// painting it after is what lets the fill depend on the pointer.
    fn pill(ui: &mut egui::Ui, label: &str, width: f32, mode: Mode) -> bool {
        let size = Vec2::new(width, 44.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let (base, up) = Self::accent(mode);
        let fill = if resp.hovered() { up } else { base };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(22), fill);

        // The reference's label ends in an arrow. egui's bundled font has no
        // glyph at U+2192, so the character drew as a hollow box. A path is
        // font-independent and lands exactly where it is told to.
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(15.0), INK);
        let gap = 13.0_f32;
        let arrow = 15.0_f32;
        let total = galley.size().x + gap + arrow;
        let left = rect.center().x - total / 2.0;
        let cy = rect.center().y;
        ui.painter().galley(
            Pos2::new(left, cy - galley.size().y / 2.0),
            galley.clone(),
            INK,
        );
        let ax = left + galley.size().x + gap;
        let s = Stroke::new(1.6_f32, INK);
        ui.painter()
            .line_segment([Pos2::new(ax, cy), Pos2::new(ax + arrow, cy)], s);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(ax + arrow - 5.0, cy - 4.5),
                Pos2::new(ax + arrow, cy),
                Pos2::new(ax + arrow - 5.0, cy + 4.5),
            ],
            Color32::TRANSPARENT,
            Stroke::new(1.6_f32, INK),
        ));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    /// The wordmark: "MacPad" in ink and "++" in the brand orange, the way the
    /// app's own icon sets it. Two galleys placed as a group on the page's
    /// centre line, because a colour change inside one label cannot be centred
    /// as a unit.
    /// The accent, by mode. Installing is the reference's purple. Removing is
    /// the logo's own orange, so the two are told apart at a glance and the
    /// uninstaller carries the brand rather than a borrowed colour.
    fn accent(mode: Mode) -> (Color32, Color32) {
        if mode == Mode::Uninstall {
            (BRAND_ORANGE, BRAND_ORANGE_UP)
        } else {
            (ACCENT, ACCENT_UP)
        }
    }

    /// The track behind the progress bar: the accent, darkened.
    fn track(mode: Mode) -> Color32 {
        if mode == Mode::Uninstall {
            BRAND_ORANGE_DOWN
        } else {
            ACCENT_DOWN
        }
    }

    fn wordmark(ui: &mut egui::Ui, size: f32) {
        let avail = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, size * 1.35), egui::Sense::hover());
        let p = ui.painter();
        let a = p.layout_no_wrap("MacPad".to_owned(), FontId::proportional(size), INK);
        let b = p.layout_no_wrap("++".to_owned(), FontId::proportional(size), BRAND_ORANGE);
        // The width is read before the galley is moved into the painter.
        let aw = a.size().x;
        let total = aw + b.size().x;
        let left = rect.center().x - total / 2.0;
        let top = rect.center().y - a.size().y / 2.0;
        p.galley(Pos2::new(left, top), a, INK);
        p.galley(Pos2::new(left + aw, top), b, BRAND_ORANGE);
    }

    fn text(ui: &mut egui::Ui, s: &str, size: f32, color: Color32) {
        ui.label(
            egui::RichText::new(s)
                .font(FontId::proportional(size))
                .color(color),
        );
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        if self.mode == Mode::Uninstall {
            self.uninstall_prompt(ui);
            return;
        }
        let verb = if install::installed_here() {
            "Reinstall MacPad++"
        } else {
            "Begin Installation"
        };
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_XL + 10.0);
            if let Some(tex) = &self.logo {
                ui.add(egui::Image::from_texture(tex).fit_to_exact_size(Vec2::new(136.0, 136.0)));
            }
            ui.add_space(GAP_L);
            Self::wordmark(ui, 42.0);
            ui.add_space(GAP_M);
            Self::text(ui, "Install MacPad++", 21.0, INK);
            ui.add_space(GAP_M);
            ui.label(
                egui::RichText::new("Installs MacPad++ in Program Files.")
                    .font(FontId::proportional(14.5))
                    .color(DIM),
            );
            // Setup is also the repair path, and a person who has just
            // uninstalled and is about to reinstall should be told what the
            // folder already holds. The uninstaller's hand-off runs with no
            // window, so an install that only half finished is easy to miss.
            if install::installed_here() {
                ui.add_space(GAP_M);
                ui.label(
                    egui::RichText::new(format!(
                        "Already installed in\n{}",
                        install::default_dir().display()
                    ))
                    .font(FontId::proportional(14.0))
                    .color(BRAND_ORANGE),
                );
            }
            ui.add_space(GAP_XL + 4.0);
            ui.checkbox(
                &mut self.default_editor,
                "Use MacPad++ as my default text editor",
            )
            .on_hover_text(
                "Windows decides which editor opens a file.\n\
                     Setup registers MacPad++ as an available one\n\
                     and opens the settings page for you.",
            );
            ui.add_space(GAP_L + 6.0);
            if Self::pill(ui, verb, 244.0, self.mode) {
                self.begin();
            }
        });
    }

    /// The uninstaller's prompt. Same window, same type, one different verb:
    /// a user who opens `uninstall.exe` from Program Files, or from
    /// Add/Remove Programs, should not have to learn a second interface.
    fn uninstall_prompt(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_XL + 22.0);
            if let Some(tex) = &self.logo {
                ui.add(egui::Image::from_texture(tex).fit_to_exact_size(Vec2::new(116.0, 116.0)));
            }
            ui.add_space(GAP_L);
            Self::text(ui, "Uninstall MacPad++", 26.0, INK);
            ui.add_space(GAP_M);
            ui.label(
                egui::RichText::new("Removes MacPad++ from this PC.")
                    .font(FontId::proportional(14.5))
                    .color(DIM),
            );
            ui.add_space(GAP_M - 4.0);
            // The settings are the person's own: tabs, sessions, shortcuts,
            // plugins. A Windows uninstall leaves them by convention, so the
            // box is off, the path is shown in full, and the answer travels
            // through the elevation hand-off to the copy in %TEMP% that can
            // actually delete the folder. Control Panel's quiet uninstall
            // ignores it - there is nobody at that screen.
            ui.checkbox(
                &mut self.remove_settings,
                egui::RichText::new(format!(
                    "Also delete the settings folder, with your tabs and sessions\n({})",
                    install::settings_dir()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "%APPDATA%\\MacPad++".to_owned())
                ))
                .font(FontId::proportional(13.0))
                .color(DIM),
            );
            ui.add_space(GAP_XL + 8.0);
            if Self::pill(ui, "Uninstall", 212.0, self.mode) {
                self.begin();
            }
        });
    }

    fn installing(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_XL + 44.0);
            Self::text(
                ui,
                if self.mode == Mode::Uninstall {
                    "Uninstalling MacPad++"
                } else {
                    "Installing MacPad++"
                },
                24.0,
                INK,
            );
            ui.add_space(GAP_XL + 4.0);

            let w = 360.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), egui::Sense::hover());
            let r = Rect::from_center_size(rect.center(), Vec2::new(w, 8.0));
            ui.painter()
                .rect_filled(r, egui::CornerRadius::same(4), Self::track(self.mode));
            let frac = self.progress.clamp(0.0, 1.0);
            if frac > 0.0 {
                let fill = Rect::from_min_size(r.min, Vec2::new((r.width() * frac).max(8.0), 8.0));
                ui.painter().rect_filled(
                    fill,
                    egui::CornerRadius::same(4),
                    Self::accent(self.mode).0,
                );
            }

            ui.add_space(GAP_L - 4.0);
            Self::text(
                ui,
                &format!("{}%", (frac * 100.0).round() as i32),
                19.0,
                INK,
            );
            ui.add_space(GAP_S);
            Self::text(
                ui,
                if self.status.is_empty() {
                    "Starting"
                } else {
                    &self.status
                },
                14.0,
                DIM,
            );
        });
    }

    fn done(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_XL + 44.0);
            Self::text(
                ui,
                if self.mode == Mode::Uninstall {
                    "MacPad++ is removed"
                } else {
                    "MacPad++ is installed"
                },
                24.0,
                INK,
            );
            ui.add_space(GAP_M);
            ui.label(
                egui::RichText::new(&self.detail)
                    .font(FontId::proportional(14.0))
                    .color(DIM),
            );
            ui.add_space(GAP_XL - 2.0);
            // The welcome screen tells the user Setup opens the settings page
            // when they tick the box. It did not, so the promise is kept here:
            // the registration is written, and this is the one step Windows
            // reserves for the user.
            if self.mode == Mode::Install && self.offered_editor {
                if Self::pill(ui, "Choose it in Windows Settings", 288.0, self.mode) {
                    install::open_default_apps_page();
                }
                ui.add_space(GAP_M);
            }
            let label = if self.mode == Mode::Uninstall {
                "Close"
            } else {
                "Run MacPad++"
            };
            if Self::pill(ui, label, 200.0, self.mode) {
                if self.mode == Mode::Install {
                    install::launch_app();
                }
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn failed(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(84.0);
            Self::text(
                ui,
                if self.mode == Mode::Uninstall {
                    "Uninstall stopped"
                } else {
                    "Setup stopped"
                },
                24.0,
                INK,
            );
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(&self.detail)
                    .font(FontId::proportional(14.0))
                    .color(DIM),
            );
            ui.add_space(26.0);
            if Self::pill(ui, "Try again", 200.0, self.mode) {
                self.stage = Stage::Welcome;
                self.started = false;
                self.progress = 0.0;
            }
        });
    }

    fn begin(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        self.running = true;
        self.stage = Stage::Installing;
        self.progress = 0.0;
        self.status = "Preparing".to_owned();
        if self.mode == Mode::Uninstall {
            install::start_uninstall(self.remove_settings);
        } else {
            install::start(self.default_editor);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if !self.running {
            return;
        }
        if let Some(p) = install::take_progress() {
            self.progress = p.fraction;
            self.status = p.status;
        }
        if let Some(res) = install::take_result() {
            self.running = false;
            match res {
                Ok(()) => {
                    self.detail = install::summary_text();
                    self.offered_editor = self.default_editor;
                    self.stage = Stage::Done;
                }
                Err(e) => {
                    if install::is_handoff(&e) {
                        // A copy of this program is doing the work. Say
                        // nothing about the result and get out of the way.
                        ui_close(ctx);
                        return;
                    }
                    self.detail = e;
                    self.stage = Stage::Failed;
                }
            }
        }
    }

    /// The caption strip: a close box, and a drag handle for a window that has
    /// no caption to grab.
    fn chrome(&self, ctx: &egui::Context) {
        let screen = ctx.input(|i| i.screen_rect());
        let box_rect = Rect::from_min_size(
            Pos2::new(screen.right() - 46.0, 14.0),
            Vec2::new(30.0, 30.0),
        );

        egui::Area::new(egui::Id::new("caption"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let close = ui.put(box_rect, egui::Button::new("").fill(Color32::TRANSPARENT));
                let p = ui.painter();
                if close.hovered() {
                    p.rect_filled(box_rect, egui::CornerRadius::same(6), ACCENT_DOWN);
                }
                let pad = 9.0_f32;
                let stroke = Stroke::new(1.4_f32, if close.hovered() { INK } else { MUTED });
                p.line_segment(
                    [
                        Pos2::new(box_rect.left() + pad, box_rect.top() + pad),
                        Pos2::new(box_rect.right() - pad, box_rect.bottom() - pad),
                    ],
                    stroke,
                );
                p.line_segment(
                    [
                        Pos2::new(box_rect.right() - pad, box_rect.top() + pad),
                        Pos2::new(box_rect.left() + pad, box_rect.bottom() - pad),
                    ],
                    stroke,
                );
                if close.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

        // Drag from the strip, the way a caption would be dragged. The close
        // box is excluded, or clicking it would start a drag.
        let over_strip = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .hover_pos()
                    .is_some_and(|p| p.y < screen.min.y + 52.0 && !box_rect.contains(p))
        });
        if over_strip {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }
}

fn ui_close(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        if self.running {
            // The install runs on its own thread, so the window has to repaint
            // to see it. 60 ms is smooth for a bar and costs nothing.
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| match self.stage {
                Stage::Welcome => self.welcome(ui),
                Stage::Installing => self.installing(ui),
                Stage::Done => self.done(ui),
                Stage::Failed => self.failed(ui),
            });

        self.chrome(ctx);
    }
}

/// What a `--silent` flag is asking for, given whether this process is the
/// uninstaller. Pure, so the rule that keeps Setup.exe from uninstalling can be
/// tested without running an installer.
#[derive(PartialEq, Debug)]
enum SilentMode {
    /// Control Panel's QuietUninstallString: remove, no window, no questions.
    HeadlessUninstall,
    /// Setup.exe was told to be silent. There is no unattended install, and the
    /// only headless path is removal, so the answer is a refusal.
    RefuseUnattendedInstall,
    /// Nothing silent was asked for.
    NotSilent,
}

fn silent_mode(uninstall: bool, silent: bool) -> SilentMode {
    if !silent {
        return SilentMode::NotSilent;
    }
    if uninstall {
        SilentMode::HeadlessUninstall
    } else {
        SilentMode::RefuseUnattendedInstall
    }
}

fn main() -> eframe::Result {
    // `--uninstall` runs the same binary as the uninstaller. The install folder
    // gets a copy of this exe under that name, and Add/Remove Programs points at
    // it, so there is one program that knows how to put files down and take
    // them away.
    // Previous uninstalls cannot clean up after themselves, so this one does.
    install::sweep_temp_copies();

    let args: Vec<String> = std::env::args().collect();
    // Control Panel runs the UninstallString from the registry, and Setup and
    // the uninstaller are one binary, so the mode has to come from somewhere.
    // The argument is the contract; standing in the install folder is the
    // fallback, so a bare double-click on uninstall.exe is still the
    // uninstaller.
    let uninstall = args.iter().any(|a| a == "--uninstall") || install::standing_in_install();
    let mode = if uninstall {
        Mode::Uninstall
    } else {
        Mode::Install
    };
    let silent = args.iter().any(|a| a == "--silent");
    // A window asks; the command line answers. Read it before any path can
    // reach the removal, so the %TEMP% copy and the quiet uninstall start from
    // the same rule.
    install::apply_command_line(&args);

    // The copy %TEMP% launched is the second half of an uninstall the user
    // already confirmed. It asks nothing and shows nothing: it removes the
    // folder, deletes the original uninstall.exe, deletes itself, and exits.
    if args.iter().any(|a| a == "--from-temp") {
        install::run_headless();
        return Ok(());
    }

    // The silent path, for the QuietUninstallString Control Panel offers. It
    // shows no window and asks nothing, which is the whole idea: a scripted
    // removal cannot answer a prompt that appears on a screen nobody is at.
    if silent {
        // `--silent` is Control Panel's QuietUninstallString switch, and
        // run_headless removes an installation. Reaching it from the Setup
        // binary is the danger: a person typing --silent at a Setup command
        // means "do it without asking", and the program would uninstall the
        // product while appearing to install it - and on a machine where the
        // removal needs elevation, it fails and raises a modal message box out
        // of a path that is supposed to have no window. Verified: Setup.exe
        // --silent on a machine with MacPad++ installed attempts the removal.
        match silent_mode(uninstall, silent) {
            SilentMode::HeadlessUninstall => {
                install::run_headless();
                return Ok(());
            }
            SilentMode::RefuseUnattendedInstall => {
                eprintln!(
                    "--silent is the uninstall switch. This build has no unattended install: \
                     run Setup without it, or use the NSIS installer's /S."
                );
                std::process::exit(2);
            }
            SilentMode::NotSilent => {}
        }
    }

    // eframe's default window icon is, in egui's own words, "a white `e` on a
    // black background (for egui or eframe)". That is the tile the user saw in
    // the taskbar: not a stale icon cache, not the OS placeholder, but eframe's
    // own logo, handed to the window at creation. Setting an icon afterwards
    // with WM_SETICON cannot win, because the taskbar button is built from what
    // the window was created with. So the brand mark goes in at that moment.
    let icon = egui::IconData {
        rgba: LOGO.to_vec(),
        width: LOGO_SIZE[0] as u32,
        height: LOGO_SIZE[1] as u32,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size(WINDOW)
            .with_title(if uninstall {
                "MacPad++ uninstall"
            } else {
                "MacPad++ setup"
            })
            .with_decorations(false)
            .with_resizable(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        if uninstall {
            "MacPad++ uninstall"
        } else {
            "MacPad++ setup"
        },
        options,
        Box::new(move |cc| Ok(Box::new(Setup::new(cc, mode)))),
    )
}

#[cfg(test)]
mod silent_tests {
    use super::*;

    #[test]
    fn the_quiet_uninstall_string_stays_headless() {
        assert_eq!(
            silent_mode(true, true),
            SilentMode::HeadlessUninstall,
            "Control Panel's QuietUninstallString must keep working"
        );
    }

    #[test]
    fn a_silent_setup_does_not_uninstall() {
        assert_eq!(
            silent_mode(false, true),
            SilentMode::RefuseUnattendedInstall,
            "Setup.exe --silent means install without asking, not remove everything"
        );
    }

    #[test]
    fn a_plain_run_is_untouched() {
        assert_eq!(silent_mode(false, false), SilentMode::NotSilent);
        assert_eq!(silent_mode(true, false), SilentMode::NotSilent);
    }
}
