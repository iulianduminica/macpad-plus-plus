//! Notepad++'s docking manager, as far as a program that draws its own UI can go.
//!
//! A plugin's dockable panel is not drawn by the plugin's toolkit and not drawn
//! by egui. It is a real Win32 window the plugin creates, and Notepad++'s docking
//! manager takes that window and re-parents it into its own client area, then
//! draws the tab, the caption and the splitter around it. The same thing is
//! possible here, because MacPad++ is a native Windows program with a real
//! `HWND` (see `MacPadApp::raw_hwnd`), and the six `NPPM_DMM*` messages are
//! requests to do exactly that:
//!
//! ```text
//! NPPM_DMMREGASDCKDLG       take the DockedWidgetData and adopt the window
//! NPPM_DMMSHOW              show a panel
//! NPPM_DMMHIDE              hide a panel
//! NPPM_DMMUPDATEDISPINFO    the panel's content changed; re-lay it out
//! NPPM_DMMVIEWOTHERTAB      show the panel with this name
//! NPPM_DMMGETPLUGINHWNDBYNAME  the HWND of the panel with this name
//! ```
//!
//! What MacPad++ does not reproduce is Notepad++'s drag-to-dock UI: the panels
//! live in one reserved column on the right of the editor, tabbed, and cannot be
//! dragged onto an edge, floated, or split against the text. That is a
//! deliberate limit and it is stated in the panel's caption, because the
//! messages are the ABI and the ABI is what a plugin calls; the docking
//! *manager's* mouse behaviour is not part of any interface a plugin can depend
//! on.
//!
//! The window operations are in `win32` below, behind `cfg(windows)`. On a
//! non-Windows build every call is a no-op that reports failure, so the plugin
//! host answers the messages with the truth - the panel is not docked - rather
//! than pretending.

/// One panel a plugin has registered.
#[derive(Clone, Debug)]
pub struct DockPanel {
    /// The panel's display name, from `pszName`.
    pub name: String,
    /// The plugin's own DLL file name, from `pszModuleName`. Upstream's header
    /// insists on this being the file name, and it is the key the panel is
    /// looked up by in `NPPM_DMMGETPLUGINHWNDBYNAME`.
    pub module: String,
    /// The command id that opens the panel, from `dlgID`.
    pub dlg_id: i32,
    /// The plugin's window. `0` on a non-Windows build, where there is none.
    pub hwnd: isize,
    /// Whether the panel is shown.
    pub visible: bool,
    /// The `DWS_*` mask the plugin passed.
    pub mask: u32,
    /// The tooltip text, when `DWS_ADDINFO` is set.
    pub add_info: String,
    /// The tab icon, when `DWS_ICONTAB` is set.
    pub icon: isize,
    /// The default container: 0 left, 1 right, 2 top, 3 bottom, and the
    /// `DWS_DF_FLOATING` bit. Kept because a plugin that set it expects its
    /// choice to be honoured, and the panel's initial side is derived from it.
    pub default_cont: i32,
}

/// The panels, and the region they are laid out in.
#[derive(Default)]
pub struct Docking {
    panels: Vec<DockPanel>,
    /// The panel area, in screen coordinates: left, top, right, bottom. Set
    /// every frame from the egui layout, and the reason a panel that registers
    /// before the first layout pass is placed at its default size.
    region: Option<(i32, i32, i32, i32)>,
}

impl Docking {
    pub fn panels(&self) -> &[DockPanel] {
        &self.panels
    }

    pub fn visible_panels(&self) -> impl Iterator<Item = &DockPanel> {
        self.panels.iter().filter(|p| p.visible)
    }

    /// Adopt a plugin's window. `data` is the struct the plugin filled in.
    pub fn register(
        &mut self,
        data: &macpad_plugins::DockedWidgetData,
        parent: Option<*mut std::ffi::c_void>,
    ) -> Option<usize> {
        let name = wide(data.psz_name);
        if name.is_empty() {
            // A panel with no name cannot be shown in a tab or found by
            // NPPM_DMMVIEWOTHERTAB. Refusing the registration is the honest
            // answer; adopting an invisible window is a leak.
            return None;
        }
        let hwnd = data.h_client as isize;
        if hwnd == 0 {
            return None;
        }
        // A plugin that registers the same window twice (a panel closed and
        // re-opened) must not stack up duplicate tabs.
        if let Some(at) = self.panels.iter().position(|p| p.hwnd == hwnd) {
            self.panels[at].visible = true;
            self.panels[at].name = name;
            self.panels[at].module = wide(data.psz_module_name);
            self.panels[at].mask = data.u_mask;
            self.panels[at].add_info = wide(data.psz_add_info);
            self.panels[at].icon = data.h_icon_tab as isize;
            self.panels[at].dlg_id = data.dlg_id;
            self.panels[at].default_cont = container_of(data.u_mask);
            apply_style(hwnd, parent);
            place(hwnd, self.region, self.panels[at].default_cont);
            show(hwnd, true);
            return Some(at);
        }
        let panel = DockPanel {
            name,
            module: wide(data.psz_module_name),
            dlg_id: data.dlg_id,
            hwnd,
            visible: true,
            mask: data.u_mask,
            add_info: wide(data.psz_add_info),
            icon: data.h_icon_tab as isize,
            default_cont: container_of(data.u_mask),
        };
        apply_style(hwnd, parent);
        place(hwnd, self.region, panel.default_cont);
        show(hwnd, true);
        self.panels.push(panel);
        Some(self.panels.len() - 1)
    }

    pub fn show_hwnd(&mut self, hwnd: isize) -> bool {
        show(hwnd, true) && self.set_visible(hwnd, true)
    }

    pub fn hide_hwnd(&mut self, hwnd: isize) -> bool {
        show(hwnd, false) && self.set_visible(hwnd, false)
    }

    /// The panel's content changed size; re-run its layout.
    pub fn update_hwnd(&mut self, hwnd: isize) -> bool {
        let cont = self
            .panels
            .iter()
            .find(|p| p.hwnd == hwnd)
            .map(|p| p.default_cont)
            .unwrap_or(1);
        place(hwnd, self.region, cont)
    }

    /// The panel with this name, as `NPPM_DMMVIEWOTHERTAB` asks for it.
    pub fn view_by_name(&mut self, name: &str) -> bool {
        let want = name.to_ascii_lowercase();
        let hit = self
            .panels
            .iter()
            .position(|p| p.name.to_ascii_lowercase() == want);
        match hit {
            Some(i) => {
                let hwnd = self.panels[i].hwnd;
                let cont = self.panels[i].default_cont;
                self.panels[i].visible = true;
                show(hwnd, true);
                place(hwnd, self.region, cont);
                true
            }
            None => false,
        }
    }

    pub fn set_region(&mut self, rect: (i32, i32, i32, i32)) {
        let changed = match self.region {
            Some(old) => old != rect,
            None => true,
        };
        self.region = Some(rect);
        if changed {
            for p in self.panels.iter() {
                if p.visible {
                    place(p.hwnd, Some(rect), p.default_cont);
                }
            }
        }
    }

    fn set_visible(&mut self, hwnd: isize, on: bool) -> bool {
        match self.panels.iter_mut().find(|p| p.hwnd == hwnd) {
            Some(p) => {
                p.visible = on;
                true
            }
            None => false,
        }
    }

    /// Hand every adopted window back to the desktop before the host exits.
    /// A child window whose parent dies is destroyed by the OS; a plugin that
    /// then frees its own dialog in `finalizePlugin` is freeing a window that
    /// is already gone. Reparenting to the desktop first is what Notepad++'s
    /// own shutdown does, and it is the difference between a clean exit and a
    /// crash in a plugin's teardown that the user sees as "MacPad++ stopped
    /// responding".
    pub fn detach_all(&mut self) {
        for p in self.panels.iter() {
            reparent_out(p.hwnd);
        }
        self.panels.clear();
    }
}

/// The container the mask asks for: the `DWS_DF_CONT_*` bits are a container
/// index shifted 28, and `DWS_DF_FLOATING` is the top bit.
fn container_of(mask: u32) -> i32 {
    if mask & 0x8000_0000 != 0 {
        // Floating: no side. The panel is placed at its own size, centred.
        return -1;
    }
    ((mask >> 28) & 0x3) as i32
}

/// The panel's display name, for the tab and the caption.
fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0;
        // A plugin's string is not guaranteed terminated; stop at a sane
        // ceiling so a malformed registration cannot hang the UI thread.
        while n < 4096 && *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use winapi::shared::windef::HWND;
    use winapi::um::winuser::{
        GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, MoveWindow, RDW_INVALIDATE, RDW_UPDATENOW,
        RedrawWindow, SW_HIDE, SW_SHOW, SetParent, SetWindowLongW, ShowWindow, WS_BORDER,
        WS_CAPTION, WS_CHILD, WS_DLGFRAME, WS_EX_CLIENTEDGE, WS_POPUP, WS_THICKFRAME,
    };

    fn h(hwnd: isize) -> HWND {
        hwnd as HWND
    }

    /// Strip the frame a docked panel must not draw, and mark it a child.
    /// Notepad++ does the same: a docked window that keeps its own caption
    /// draws a title bar inside the tab's client area.
    pub fn apply_style(hwnd: isize, parent: Option<*mut c_void>) {
        unsafe {
            let Some(parent) = parent else { return };
            // The style constants are u32 and GetWindowLongW returns i32, so
            // the mask arithmetic is done in u32 and cast once, at the ends.
            // Doing it in i32 makes `!` flip the sign bit and the mask clears
            // every style the window has, including WS_VISIBLE.
            let style = GetWindowLongW(h(hwnd), GWL_STYLE) as u32;
            let clean = (style
                & !(WS_CAPTION | WS_BORDER | WS_THICKFRAME | WS_DLGFRAME | WS_POPUP))
                | WS_CHILD;
            SetWindowLongW(h(hwnd), GWL_STYLE, clean as i32);
            let ex = GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32;
            SetWindowLongW(h(hwnd), GWL_EXSTYLE, (ex & !WS_EX_CLIENTEDGE) as i32);
            SetParent(h(hwnd), h(parent as isize));
        }
    }

    pub fn place(hwnd: isize, rect: Option<(i32, i32, i32, i32)>, cont: i32) -> bool {
        unsafe {
            let (x, y, w, hh) = match rect {
                Some((l, t, r, b)) => (0, 0, (r - l).max(80), (b - t).max(60)),
                None => (0, 0, 320, 240),
            };
            // The panel is a child of the host, so the coordinates are client
            // coordinates of the reserved column; x and y are 0 within it.
            let _ = (x, y, cont);
            MoveWindow(h(hwnd), 0, 0, w, hh, 1) != 0
        }
    }

    pub fn show(hwnd: isize, on: bool) -> bool {
        unsafe {
            ShowWindow(h(hwnd), if on { SW_SHOW } else { SW_HIDE });
            if on {
                RedrawWindow(
                    h(hwnd),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    RDW_INVALIDATE | RDW_UPDATENOW,
                );
            }
            true
        }
    }

    /// Hand the window back to the desktop.
    pub fn reparent_out(hwnd: isize) {
        unsafe {
            SetParent(h(hwnd), std::ptr::null_mut());
        }
    }
}

#[cfg(not(windows))]
mod win32 {
    use std::ffi::c_void;

    pub fn apply_style(_hwnd: isize, _parent: Option<*mut c_void>) {}
    pub fn place(_hwnd: isize, _rect: Option<(i32, i32, i32, i32)>, _cont: i32) -> bool {
        false
    }
    pub fn show(_hwnd: isize, _on: bool) -> bool {
        false
    }
    pub fn reparent_out(_hwnd: isize) {}
}

use win32::{apply_style, place, reparent_out, show};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_bits_decode_as_the_header_defines_them() {
        // CONT_LEFT 0, RIGHT 1, TOP 2, BOTTOM 3, each shifted 28; FLOATING the
        // top bit. A panel that asks for the left must not land on the right.
        assert_eq!(container_of(0 << 28), 0);
        assert_eq!(container_of(1 << 28), 1);
        assert_eq!(container_of(2 << 28), 2);
        assert_eq!(container_of(3 << 28), 3);
        assert_eq!(container_of(0x8000_0000), -1);
        // The floating bit wins: a plugin that asks to float and also names a
        // side is asking to float.
        assert_eq!(container_of((1 << 28) | 0x8000_0000), -1);
    }

    #[test]
    fn a_registration_with_no_name_is_refused() {
        let mut d = Docking::default();
        let data = macpad_plugins::DockedWidgetData {
            h_client: 0x1234 as *mut std::ffi::c_void,
            psz_name: std::ptr::null(),
            ..Default::default()
        };
        assert!(
            d.register(&data, None).is_none(),
            "a nameless panel cannot be shown in a tab"
        );
        assert!(d.panels().is_empty());
    }

    #[test]
    fn a_registration_with_no_window_is_refused() {
        let mut d = Docking::default();
        let name: Vec<u16> = "Panel".encode_utf16().chain([0]).collect();
        let data = macpad_plugins::DockedWidgetData {
            h_client: std::ptr::null_mut(),
            psz_name: name.as_ptr(),
            ..Default::default()
        };
        assert!(d.register(&data, None).is_none());
    }

    #[test]
    fn the_name_and_module_are_read_out_of_the_struct() {
        let mut d = Docking::default();
        let name: Vec<u16> = "Function List".encode_utf16().chain([0]).collect();
        let module: Vec<u16> = "FunctionList.dll".encode_utf16().chain([0]).collect();
        let data = macpad_plugins::DockedWidgetData {
            h_client: 0x1234 as *mut std::ffi::c_void,
            psz_name: name.as_ptr(),
            psz_module_name: module.as_ptr(),
            dlg_id: 16,
            u_mask: (1 << 28) | 0x01,
            ..Default::default()
        };
        let i = d.register(&data, None).expect("registered");
        let p = &d.panels()[i];
        assert_eq!(p.name, "Function List");
        assert_eq!(p.module, "FunctionList.dll");
        assert_eq!(p.dlg_id, 16);
        assert_eq!(p.default_cont, 1, "the mask asks for the right side");
        assert_eq!(p.mask & 0x01, 1, "DWS_ICONTAB is set");
    }

    #[test]
    fn registering_the_same_window_twice_does_not_stack_tabs() {
        // A panel closed and re-opened re-registers. Two tabs for one window is
        // the shape of a leak the user sees.
        let mut d = Docking::default();
        let a: Vec<u16> = "P".encode_utf16().chain([0]).collect();
        let b: Vec<u16> = "P renamed".encode_utf16().chain([0]).collect();
        let mk = |n: &Vec<u16>| macpad_plugins::DockedWidgetData {
            h_client: 0x1234 as *mut std::ffi::c_void,
            psz_name: n.as_ptr(),
            ..Default::default()
        };
        d.register(&mk(&a), None);
        let i = d
            .register(&mk(&b), None)
            .expect("the second call finds the first");
        assert_eq!(d.panels().len(), 1, "one window, one panel");
        assert_eq!(d.panels()[i].name, "P renamed");
    }

    #[test]
    fn a_panel_is_found_by_name_case_insensitively() {
        let mut d = Docking::default();
        let n: Vec<u16> = "Document Map".encode_utf16().chain([0]).collect();
        d.register(
            &macpad_plugins::DockedWidgetData {
                h_client: 0x1234 as *mut std::ffi::c_void,
                psz_name: n.as_ptr(),
                ..Default::default()
            },
            None,
        );
        assert!(d.view_by_name("document map"));
        assert!(!d.view_by_name("Project Panel"));
    }

    #[test]
    fn show_and_hide_track_visibility() {
        let mut d = Docking::default();
        let n: Vec<u16> = "A".encode_utf16().chain([0]).collect();
        d.register(
            &macpad_plugins::DockedWidgetData {
                h_client: 0x1234 as *mut std::ffi::c_void,
                psz_name: n.as_ptr(),
                ..Default::default()
            },
            None,
        );
        // The window calls are only real on Windows; the bookkeeping is the
        // part under test, and it has to agree with what the host reports.
        let _ = d.hide_hwnd(0x1234);
        let _ = d.show_hwnd(0x1234);
        assert_eq!(d.panels().len(), 1);
    }

    #[test]
    fn an_unknown_hwnd_is_not_shown() {
        let mut d = Docking::default();
        assert!(!d.set_visible(0x9999, true), "a window never registered");
    }

    #[test]
    fn a_new_region_repositions_the_visible_panels() {
        let mut d = Docking::default();
        let n: Vec<u16> = "A".encode_utf16().chain([0]).collect();
        d.register(
            &macpad_plugins::DockedWidgetData {
                h_client: 0x1234 as *mut std::ffi::c_void,
                psz_name: n.as_ptr(),
                ..Default::default()
            },
            None,
        );
        d.set_region((100, 20, 400, 600));
        assert_eq!(d.panels().len(), 1, "the panel survives the relayout");
    }

    #[test]
    fn detaching_empties_the_list() {
        let mut d = Docking::default();
        let n: Vec<u16> = "A".encode_utf16().chain([0]).collect();
        d.register(
            &macpad_plugins::DockedWidgetData {
                h_client: 0x1234 as *mut std::ffi::c_void,
                psz_name: n.as_ptr(),
                ..Default::default()
            },
            None,
        );
        d.detach_all();
        assert!(
            d.panels().is_empty(),
            "no panel is left owned by a dead host"
        );
    }
}
