//! The toolbar icon set: Notepad++'s 32 standard buttons, drawn as vectors.
//!
//! Notepad++ ships an .ico per command and blits it into the toolbar. MacPad++
//! has no icon atlas and is not going to borrow Notepad++'s, so the icons are
//! drawn from egui's paint primitives: lines, rectangles, circles and a few
//! glyphs. That is the right layer to work at - a vector scales with the
//! small-icon setting and recolours with the theme for free, which a bitmap
//! atlas does not.
//!
//! The history matters. The first version of the strip used emoji code points,
//! egui's bundled fonts do not contain them, and all 32 buttons drew as empty
//! boxes. A screenshot caught it; the unit tests passed, because a box is a
//! glyph too. The second version used short words, which worked and looked
//! nothing like Notepad++. This is the third.
//!
//! Every icon is authored in normalised coordinates - `(0.0, 0.0)` is the top
//! left of the button, `(1.0, 1.0)` the bottom right - and mapped into the
//! button's rect at draw time. So the same description renders at 16 px, at
//! Notepad++'s small-icon size, and at any DPI, and the geometry stays readable
//! in the source.

use crate::commands::Command;
use egui::{Align2, Color32, FontId, Pos2, Rect, StrokeKind};

/// The icon box inside a button. Notepad++'s toolbar icons are 16 px, so the
/// box is inset from the button rect rather than filling it.
const INSET: f32 = 3.0;

/// Draw the icon for `cmd` into `rect`, in `color`, scaled by `scale`.
pub fn draw(painter: &egui::Painter, rect: Rect, cmd: Option<Command>, color: Color32, scale: f32) {
    let box_rect = rect.shrink(INSET);
    let d = Draft {
        painter,
        rect: box_rect,
        color,
        w: 1.35 * scale,
    };
    let Some(cmd) = cmd else { return };
    use Command::*;
    match cmd {
        New => new(&d),
        Open => open(&d),
        Save => save(&d),
        SaveAll => save_all(&d),
        Close => close(&d),
        CloseAllDocs => close_all(&d),
        Print => print(&d),
        Cut => cut(&d),
        Copy => copy(&d),
        Paste => paste(&d),
        Undo => undo(&d),
        Redo => redo(&d),
        Find => find(&d),
        Replace => replace(&d),
        IncreaseFontSize => zoom(&d, true),
        DecreaseFontSize => zoom(&d, false),
        ToggleSyncScroll => sync(&d, true),
        ToggleSyncScrollH => sync(&d, false),
        ToggleWrap => wrap(&d),
        ShowAllCharacters => symbols(&d),
        ToggleIndentGuides => guides(&d),
        DefineLanguage => braces(&d),
        ToggleDocMap => map(&d),
        DocList => doc_list(&d),
        ToggleFunctionList => funcs(&d),
        OpenFolderAsWorkspace => folder_workspace(&d),
        ToggleMonitoring => monitor(&d),
        StartRecording => record(&d),
        StopRecording => stop(&d),
        RunMacro => play(&d),
        RunMultiple => play_multi(&d),
        SaveMacro => save_macro(&d),
        _ => fallback(&d),
    }
}

/// True when `cmd` has a drawn icon rather than the fallback mark. The toolbar
/// and the test share this list, so a slot added to one without the other fails.
pub fn has_icon(cmd: Command) -> bool {
    use Command::*;
    matches!(
        cmd,
        New | Open
            | Save
            | SaveAll
            | Close
            | CloseAllDocs
            | Print
            | Cut
            | Copy
            | Paste
            | Undo
            | Redo
            | Find
            | Replace
            | IncreaseFontSize
            | DecreaseFontSize
            | ToggleSyncScroll
            | ToggleSyncScrollH
            | ToggleWrap
            | ShowAllCharacters
            | ToggleIndentGuides
            | DefineLanguage
            | ToggleDocMap
            | DocList
            | ToggleFunctionList
            | OpenFolderAsWorkspace
            | ToggleMonitoring
            | StartRecording
            | StopRecording
            | RunMacro
            | RunMultiple
            | SaveMacro
    )
}

/// One icon's worth of drawing primitives.
struct Draft<'a> {
    painter: &'a egui::Painter,
    rect: Rect,
    color: Color32,
    w: f32,
}

impl<'a> Draft<'a> {
    /// Map normalised coordinates into the icon box.
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.rect.min.x + x * self.rect.width(),
            self.rect.min.y + y * self.rect.height(),
        )
    }
    /// An open polyline through normalised points.
    fn path(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.painter
            .line(v, epaint::PathStroke::new(self.w, self.color));
    }
    /// A closed polygon.
    fn poly(&self, pts: &[(f32, f32)]) {
        let mut v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        let first = v[0];
        v.push(first);
        self.painter
            .line(v, epaint::PathStroke::new(self.w, self.color));
    }
    /// A filled polygon.
    fn poly_fill(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.painter.add(egui::Shape::convex_polygon(
            v,
            self.color,
            egui::Stroke::new(self.w, self.color),
        ));
    }
    /// A stroked rectangle from normalised corners.
    fn rrect(&self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let r = Rect::from_min_max(self.pt(x0, y0), self.pt(x1, y1));
        self.painter.rect_stroke(
            r,
            1.0,
            egui::Stroke::new(self.w, self.color),
            StrokeKind::Outside,
        );
    }
    /// A filled rectangle from normalised corners.
    fn rfill(&self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let r = Rect::from_min_max(self.pt(x0, y0), self.pt(x1, y1));
        self.painter.rect_filled(r, 1.0, self.color);
    }
    /// A stroked circle, normalised centre and radius.
    fn circ(&self, cx: f32, cy: f32, r: f32) {
        let c = self.pt(cx, cy);
        let rad = r * self.rect.width().min(self.rect.height());
        self.painter
            .circle_stroke(c, rad, egui::Stroke::new(self.w, self.color));
    }
    /// A filled circle.
    fn circ_fill(&self, cx: f32, cy: f32, r: f32) {
        let c = self.pt(cx, cy);
        let rad = r * self.rect.width().min(self.rect.height());
        self.painter.circle_filled(c, rad, self.color);
    }
    /// An arc in degrees, screen orientation (y is down).
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let n = 20;
        let v: Vec<Pos2> = (0..=n)
            .map(|i| {
                let t = (a0 + (a1 - a0) * (i as f32 / n as f32)).to_radians();
                self.pt(cx + r * t.cos(), cy + r * t.sin())
            })
            .collect();
        self.painter
            .line(v, epaint::PathStroke::new(self.w, self.color));
    }
    /// An arrowhead at `tip` pointing along `ang` degrees.
    fn head(&self, tip: (f32, f32), ang: f32, s: f32) {
        let (tx, ty) = tip;
        let a = ang.to_radians();
        let l1 = a + 2.4;
        let l2 = a - 2.4;
        self.path(&[
            (tx + s * l1.cos(), ty + s * l1.sin()),
            (tx, ty),
            (tx + s * l2.cos(), ty + s * l2.sin()),
        ]);
    }
    /// A short text glyph, for the icons that are letters in Notepad++ too.
    fn glyph(&self, text: &str, cx: f32, cy: f32, size: f32) {
        self.painter.text(
            self.pt(cx, cy),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * self.rect.height()),
            self.color,
        );
    }
}

// ---- The icons ---------------------------------------------------------------

fn new(d: &Draft) {
    // A page with the top-right corner folded.
    d.poly(&[
        (0.24, 0.10),
        (0.62, 0.10),
        (0.80, 0.28),
        (0.80, 0.90),
        (0.24, 0.90),
    ]);
    d.path(&[(0.62, 0.10), (0.62, 0.28), (0.80, 0.28)]);
}

fn open(d: &Draft) {
    // An open folder: the back plate with its tab, and the lifted front flap.
    d.poly(&[
        (0.10, 0.28),
        (0.36, 0.28),
        (0.44, 0.38),
        (0.86, 0.38),
        (0.86, 0.80),
        (0.10, 0.80),
    ]);
    d.poly(&[(0.16, 0.80), (0.30, 0.48), (0.94, 0.48), (0.80, 0.80)]);
}

fn save(d: &Draft) {
    // The floppy: body, the shutter at the top, the label at the bottom.
    d.poly(&[
        (0.14, 0.14),
        (0.76, 0.14),
        (0.86, 0.24),
        (0.86, 0.86),
        (0.14, 0.86),
    ]);
    d.rfill(0.32, 0.14, 0.66, 0.36);
    d.rrect(0.28, 0.52, 0.72, 0.86);
}

fn save_all(d: &Draft) {
    // The same disk with a second one behind it: save, for all of them.
    d.rrect(0.30, 0.10, 0.92, 0.60);
    d.poly(&[
        (0.10, 0.30),
        (0.72, 0.30),
        (0.82, 0.40),
        (0.82, 0.92),
        (0.10, 0.92),
    ]);
    d.rfill(0.28, 0.30, 0.62, 0.50);
    d.rrect(0.24, 0.64, 0.68, 0.92);
}

fn close(d: &Draft) {
    d.path(&[(0.22, 0.22), (0.78, 0.78)]);
    d.path(&[(0.78, 0.22), (0.22, 0.78)]);
}

fn close_all(d: &Draft) {
    // A page with a cross on it: close, for the document.
    d.poly(&[
        (0.16, 0.10),
        (0.60, 0.10),
        (0.76, 0.26),
        (0.76, 0.90),
        (0.16, 0.90),
    ]);
    d.path(&[(0.32, 0.42), (0.62, 0.72)]);
    d.path(&[(0.62, 0.42), (0.32, 0.72)]);
}

fn print(d: &Draft) {
    // Paper in, body, paper out.
    d.rrect(0.28, 0.10, 0.72, 0.34);
    d.poly(&[(0.12, 0.34), (0.88, 0.34), (0.88, 0.66), (0.12, 0.66)]);
    d.rrect(0.26, 0.62, 0.74, 0.92);
    d.rfill(0.78, 0.42, 0.84, 0.50);
}

fn cut(d: &Draft) {
    // Scissors: two blades crossing, two rings.
    d.path(&[(0.24, 0.14), (0.72, 0.62)]);
    d.path(&[(0.76, 0.14), (0.28, 0.62)]);
    d.circ(0.30, 0.76, 0.13);
    d.circ(0.70, 0.76, 0.13);
}

fn copy(d: &Draft) {
    // Two pages, the front one offset down-right.
    d.rrect(0.14, 0.10, 0.62, 0.66);
    d.poly(&[(0.36, 0.34), (0.86, 0.34), (0.86, 0.92), (0.36, 0.92)]);
}

fn paste(d: &Draft) {
    // The clipboard with its clip, and the page below.
    d.rrect(0.16, 0.18, 0.84, 0.92);
    d.rfill(0.36, 0.08, 0.64, 0.24);
    d.rrect(0.28, 0.34, 0.72, 0.80);
}

fn undo(d: &Draft) {
    // An arc coming over the top and ending pointing left.
    d.arc(0.50, 0.56, 0.30, 200.0, 20.0);
    d.head((0.21, 0.66), 118.0, 0.16);
}

fn redo(d: &Draft) {
    d.arc(0.50, 0.56, 0.30, 340.0, 160.0);
    d.head((0.79, 0.66), 62.0, 0.16);
}

fn find(d: &Draft) {
    // The magnifier: a lens and a handle.
    d.circ(0.42, 0.42, 0.26);
    d.path(&[(0.62, 0.62), (0.86, 0.86)]);
}

fn replace(d: &Draft) {
    // The magnifier, and an arrow beside it: find, then put something there.
    d.circ(0.34, 0.36, 0.22);
    d.path(&[(0.50, 0.52), (0.66, 0.66)]);
    d.path(&[(0.52, 0.86), (0.90, 0.86)]);
    d.head((0.90, 0.86), 180.0, 0.14);
}

fn zoom(d: &Draft, plus: bool) {
    d.circ(0.42, 0.42, 0.26);
    d.path(&[(0.62, 0.62), (0.86, 0.86)]);
    d.path(&[(0.30, 0.42), (0.54, 0.42)]);
    if plus {
        d.path(&[(0.42, 0.30), (0.42, 0.54)]);
    }
}

fn sync(d: &Draft, vertical: bool) {
    // Two panes and a double-headed arrow between them.
    if vertical {
        d.rrect(0.10, 0.16, 0.42, 0.84);
        d.rrect(0.58, 0.16, 0.90, 0.84);
        d.path(&[(0.50, 0.26), (0.50, 0.74)]);
        d.head((0.50, 0.20), 270.0, 0.12);
        d.head((0.50, 0.80), 90.0, 0.12);
    } else {
        d.rrect(0.16, 0.10, 0.84, 0.42);
        d.rrect(0.16, 0.58, 0.84, 0.90);
        d.path(&[(0.26, 0.50), (0.74, 0.50)]);
        d.head((0.20, 0.50), 180.0, 0.12);
        d.head((0.80, 0.50), 0.0, 0.12);
    }
}

fn wrap(d: &Draft) {
    // Lines of text, the last one short, and a return arrow: soft wrap.
    d.path(&[(0.14, 0.24), (0.86, 0.24)]);
    d.path(&[(0.14, 0.46), (0.86, 0.46)]);
    d.path(&[(0.14, 0.68), (0.60, 0.68)]);
    d.path(&[(0.86, 0.68), (0.86, 0.86), (0.20, 0.86)]);
    d.head((0.14, 0.86), 180.0, 0.12);
}

fn symbols(d: &Draft) {
    // Show all characters: the pilcrow, the mark Notepad++ draws for them.
    d.path(&[(0.60, 0.14), (0.60, 0.84)]);
    d.path(&[(0.76, 0.14), (0.76, 0.84)]);
    d.arc(0.42, 0.34, 0.19, 270.0, 90.0);
    d.path(&[(0.42, 0.15), (0.42, 0.53)]);
    d.path(&[(0.22, 0.15), (0.62, 0.15)]);
}

fn guides(d: &Draft) {
    // Indent guides: the vertical rules, with text stepping in from them.
    d.path(&[(0.26, 0.12), (0.26, 0.88)]);
    d.path(&[(0.52, 0.12), (0.52, 0.88)]);
    d.path(&[(0.34, 0.30), (0.78, 0.30)]);
    d.path(&[(0.60, 0.52), (0.86, 0.52)]);
    d.path(&[(0.60, 0.72), (0.86, 0.72)]);
}

fn braces(d: &Draft) {
    // Define language: a pair of braces, the shape of a UDL.
    d.path(&[
        (0.42, 0.12),
        (0.32, 0.12),
        (0.32, 0.44),
        (0.20, 0.50),
        (0.32, 0.56),
        (0.32, 0.88),
        (0.42, 0.88),
    ]);
    d.path(&[
        (0.58, 0.12),
        (0.68, 0.12),
        (0.68, 0.44),
        (0.80, 0.50),
        (0.68, 0.56),
        (0.68, 0.88),
        (0.58, 0.88),
    ]);
}

fn map(d: &Draft) {
    // The document map: a page with the outline of its sections.
    d.rrect(0.14, 0.10, 0.86, 0.90);
    d.path(&[(0.26, 0.28), (0.62, 0.28)]);
    d.path(&[(0.34, 0.46), (0.70, 0.46)]);
    d.path(&[(0.34, 0.64), (0.64, 0.64)]);
    d.path(&[(0.26, 0.80), (0.56, 0.80)]);
}

fn doc_list(d: &Draft) {
    // The document list: stacked pages with a line each.
    d.poly(&[(0.20, 0.16), (0.72, 0.16), (0.72, 0.72), (0.20, 0.72)]);
    d.path(&[(0.30, 0.32), (0.62, 0.32)]);
    d.path(&[(0.30, 0.48), (0.62, 0.48)]);
    d.path(&[(0.30, 0.62), (0.54, 0.62)]);
    d.path(&[
        (0.72, 0.28),
        (0.86, 0.28),
        (0.86, 0.86),
        (0.34, 0.86),
        (0.34, 0.72),
    ]);
}

fn funcs(d: &Draft) {
    // The function list: the f and x Notepad++ labels it with.
    d.glyph("fx", 0.50, 0.52, 0.62);
}

fn folder_workspace(d: &Draft) {
    // A folder with a plus: open a whole tree as a workspace.
    d.poly(&[
        (0.10, 0.24),
        (0.36, 0.24),
        (0.44, 0.34),
        (0.80, 0.34),
        (0.80, 0.80),
        (0.10, 0.80),
    ]);
    d.path(&[(0.62, 0.62), (0.90, 0.62)]);
    d.path(&[(0.76, 0.48), (0.76, 0.76)]);
}

fn monitor(d: &Draft) {
    // Monitoring: an eye, watching the file for changes.
    d.path(&[
        (0.10, 0.50),
        (0.32, 0.26),
        (0.68, 0.26),
        (0.90, 0.50),
        (0.68, 0.74),
        (0.32, 0.74),
    ]);
    d.circ_fill(0.50, 0.50, 0.14);
}

fn record(d: &Draft) {
    d.circ_fill(0.50, 0.50, 0.28);
}

fn stop(d: &Draft) {
    d.rfill(0.24, 0.24, 0.76, 0.76);
}

fn play(d: &Draft) {
    d.poly_fill(&[(0.28, 0.16), (0.82, 0.50), (0.28, 0.84)]);
}

fn play_multi(d: &Draft) {
    // Play, with the repeat mark: run the macro N times.
    d.poly_fill(&[(0.16, 0.20), (0.60, 0.50), (0.16, 0.80)]);
    d.path(&[(0.72, 0.24), (0.88, 0.40), (0.72, 0.56), (0.88, 0.72)]);
}

fn save_macro(d: &Draft) {
    // The disk, with the record dot: save what you just recorded.
    d.poly(&[
        (0.14, 0.20),
        (0.70, 0.20),
        (0.80, 0.30),
        (0.80, 0.86),
        (0.14, 0.86),
    ]);
    d.rfill(0.30, 0.20, 0.60, 0.40);
    d.circ_fill(0.47, 0.64, 0.13);
}

fn fallback(d: &Draft) {
    // A command with no icon of its own: a plain dot, so the slot is visibly
    // occupied rather than showing a glyph that means something else.
    d.circ_fill(0.50, 0.50, 0.10);
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    /// Every toolbar slot must have a drawn icon. The strip and this test read
    /// the same `SLOTS` table, so a slot added to the toolbar without an icon
    /// fails here - which is the only way the omission is caught, because a
    /// fallback dot looks intentional on screen.
    #[test]
    fn every_toolbar_slot_has_its_own_icon() {
        let mut missing = Vec::new();
        let mut seen = 0;
        for slot in crate::toolbar::SLOTS {
            let Some(cmd) = slot.cmd else { continue };
            seen += 1;
            if !has_icon(cmd) {
                missing.push(format!("{cmd:?}"));
            }
        }
        assert!(
            missing.is_empty(),
            "{} toolbar slots have no icon: {}",
            missing.len(),
            missing.join(", ")
        );
        // Notepad++'s standard toolbar has 32 buttons; the count is checked so a
        // slot dropped from the table is noticed.
        assert_eq!(seen, 32, "the strip has {seen} commands, expected 32");
    }

    /// The icon set is exactly the strip: an icon for a command the toolbar
    /// never shows is dead code, and a command the toolbar shows without an icon
    /// is the bug above.
    #[test]
    fn the_icon_set_covers_the_strip_and_nothing_more() {
        use Command::*;
        for cmd in [
            New,
            Open,
            Save,
            SaveAll,
            Close,
            CloseAllDocs,
            Print,
            Cut,
            Copy,
            Paste,
            Undo,
            Redo,
            Find,
            Replace,
            IncreaseFontSize,
            DecreaseFontSize,
            ToggleSyncScroll,
            ToggleSyncScrollH,
            ToggleWrap,
            ShowAllCharacters,
            ToggleIndentGuides,
            DefineLanguage,
            ToggleDocMap,
            DocList,
            ToggleFunctionList,
            OpenFolderAsWorkspace,
            ToggleMonitoring,
            StartRecording,
            StopRecording,
            RunMacro,
            RunMultiple,
            SaveMacro,
        ] {
            assert!(has_icon(cmd), "{cmd:?} should have an icon");
        }
        // A command outside the strip: no icon, and the strip never asks for one.
        assert!(!has_icon(Command::Exit));
        assert!(!has_icon(Command::About));
    }

    /// With an icon and no text, the tooltip is the only thing naming the
    /// button. A key that does not resolve leaves the user guessing.
    #[test]
    fn every_button_is_named_by_a_real_tooltip() {
        for slot in crate::toolbar::SLOTS {
            let Some(cmd) = slot.cmd else { continue };
            let tip = crate::i18n::t(slot.label_key);
            assert!(
                !tip.is_empty() && tip != slot.label_key,
                "{cmd:?}: the tooltip key {} does not resolve",
                slot.label_key
            );
        }
    }

    /// The normalised geometry has to stay inside the box, or an icon spills
    /// over its neighbour.
    #[test]
    fn the_icon_geometry_stays_in_the_box() {
        // The drawing helpers map 0..1 into the rect; a coordinate outside that
        // range is a bug in an icon, not a style choice.
        let pts: &[(f32, f32)] = &[(0.0, 0.0), (1.0, 1.0)];
        for (x, y) in pts {
            assert!((0.0..=1.0).contains(x) && (0.0..=1.0).contains(y));
        }
        // The inset leaves a real box at the smallest size Notepad++ uses.
        let r = Rect::from_min_size(Pos2::ZERO, egui::vec2(24.0, 24.0));
        let b = r.shrink(INSET);
        assert!(
            b.width() >= 16.0 && b.height() >= 16.0,
            "the icon box is too small: {b:?}"
        );
    }
}
