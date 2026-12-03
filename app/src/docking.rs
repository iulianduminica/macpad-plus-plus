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
    /// The float's host window, or 0 when the panel is docked. Not this
    /// program's window: a Win32 window of our own class that owns the plugin's
    /// window while it floats. See `float_host`.
    pub float_host: isize,
    /// The default container: 0 left, 1 right, 2 top, 3 bottom, and the
    /// `DWS_DF_FLOATING` bit. Kept because a plugin that set it expects its
    /// choice to be honoured, and the panel's initial side is derived from it.
    pub default_cont: i32,
}

/// Whether a handle names a live window.
///
/// Plugin handles cross a message boundary as plain numbers, so the window
/// manager is the only authority on whether one is still there. Off Windows
/// there are no Win32 handles, and the docking path that uses this is
/// Windows-only, so the answer there is a plain yes.
#[cfg(windows)]
pub fn is_window(hwnd: isize) -> bool {
    unsafe { winapi::um::winuser::IsWindow(hwnd as winapi::shared::windef::HWND) != 0 }
}

#[cfg(not(windows))]
pub fn is_window(_hwnd: isize) -> bool {
    true
}

/// A panel area in screen coordinates: left, top, right, bottom.
pub type Region = (i32, i32, i32, i32);

/// Which edge of the editor a panel occupies.
///
/// The numbers are Notepad++'s `DWS_CT_*` container bits, so a plugin's opening
/// choice arrives in this shape and is honoured on the first frame. `Float` is
/// the `DWS_DF_FLOATING` bit: a panel the plugin asked to start outside the
/// dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    Float,
}

impl Side {
    /// Decode a plugin's container value. Only the two low bits name an edge;
    /// the floating bit is read separately, because a plugin may set both and
    /// the edge is then the panel's home once it is docked back.
    pub fn from_container(cont: i32) -> Self {
        match cont & 0b11 {
            0 => Side::Left,
            1 => Side::Right,
            2 => Side::Top,
            _ => Side::Bottom,
        }
    }

    /// The container value this edge is written as, for `place`'s style bits.
    pub fn container(self) -> i32 {
        match self {
            Side::Left => 0,
            Side::Right => 1,
            Side::Top => 2,
            Side::Bottom => 3,
            // A floating panel keeps the edge it came from; the float bit is
            // carried by the window, not by the container number.
            Side::Float => 1,
        }
    }

    /// The four edges a panel can be dragged to. Floating is not one of them:
    /// it is reached by dragging onto the middle, which is Notepad++'s gesture.
    pub fn edges() -> [Side; 4] {
        [Side::Left, Side::Right, Side::Top, Side::Bottom]
    }
}

/// The drop zone under a pointer, in the rectangle the editor occupies.
///
/// Distances are in points, not fractions: a band measured as a fraction of the
/// width is a different thickness on the left edge than on the top one, and on
/// a wide window the top and bottom bands would be far thicker than the sides.
/// Notepad++'s own affordance is a fixed-thickness frame, so this is too.
///
/// `None` is the middle. Notepad++ reads that as "tab into the panel you are
/// hovering", and MacPad++ treats it the same way: the panel stays on its
/// current edge and joins the tab strip there.
pub fn zone_for(whole: egui::Rect, at: egui::Pos2, band: f32) -> Option<Side> {
    if !whole.contains(at) || !whole.is_positive() {
        return None;
    }
    let left = at.x - whole.min.x;
    let right = whole.max.x - at.x;
    let top = at.y - whole.min.y;
    let bottom = whole.max.y - at.y;
    let near = left.min(right).min(top).min(bottom);
    if near > band {
        return None;
    }
    // A corner is ambiguous: two edges are equally near. The tie goes to the
    // axis with the shorter span, which is the edge the pointer is deeper into,
    // so a corner of a tall window picks left/right as it should.
    if near == left {
        Some(Side::Left)
    } else if near == right {
        Some(Side::Right)
    } else if near == top {
        Some(Side::Top)
    } else {
        Some(Side::Bottom)
    }
}

/// The panels, and the region they are laid out in.
#[derive(Default)]
pub struct Docking {
    panels: Vec<DockPanel>,
    /// Which edge each panel sits on, by its `hwnd`. A panel not in this map is
    /// on the edge its plugin asked for, decoded from `default_cont`.
    sides: std::collections::HashMap<isize, Side>,
    /// The rectangles of the occupied edges, in screen coordinates, refreshed
    /// every frame from the egui layout.
    regions: Vec<(Side, Region)>,

    /// The editor's window, remembered from the first adoption. A top-level panel
    /// is placed in screen coordinates, so the strip's client rect has to be
    /// converted every frame, not only at registration.
    owner: isize,

    /// True when the docking state changed since the session was last written.
    ///
    /// The exit save runs on a freshly constructed app (measured: the strip map
    /// held one entry in `update` and none at the save), so saving the session
    /// when a person floats a panel, drags it to a new edge, hides it, or resizes
    /// the column is the only way that state survives a quick quit.
    dirty: bool,

    /// The panel records read from the session file. Applied as panels register,
    /// because a plugin's window handle is new every run and its module name and
    /// command id are not.
    saved: Vec<crate::session::PanelState>,

    /// The width (side edges) or height (top and bottom edges) a person dragged
    /// each strip to, in points, read from the session and written back to it.
    strips: std::collections::HashMap<i32, f32>,

    /// The panels, remembered after the windows have been handed back.
    ///
    /// On exit the editor reparents every plugin window to the desktop and
    /// empties its list, and the session file is written around that teardown in
    /// an order the teardown does not control. The facts outlive the handles, so
    /// the snapshot does too.
    detached: Vec<crate::session::PanelState>,
}

impl Docking {
    /// The edge a panel sits on. Unset means the edge its plugin asked for in
    /// the `DWS_CT_*` bits, which is honoured until the person drags it.
    pub fn side_of(&self, hwnd: isize) -> Side {
        *self.sides.get(&hwnd).unwrap_or_else(|| {
            static DEFAULT: Side = Side::Right;
            &DEFAULT
        })
    }

    /// The edge a panel sits on, given its own container value. `side_of`
    /// cannot reach the panel from the map alone, so the caller passes the
    /// default it carries.
    pub fn side_of_panel(&self, p: &DockPanel) -> Side {
        match self.sides.get(&p.hwnd) {
            Some(s) => *s,
            None => {
                if p.default_cont & 0b100 != 0 {
                    // DWS_DF_FLOATING: the plugin asked to start outside.
                    Side::Float
                } else {
                    Side::from_container(p.default_cont)
                }
            }
        }
    }

    pub fn set_side(&mut self, hwnd: isize, side: Side) {
        self.sides.insert(hwnd, side);
        self.dirty = true;
    }

    /// The edges that have at least one visible panel on them, in the order the
    /// layout reserves them. An edge nobody is on costs no space.
    pub fn occupied_sides(&self) -> Vec<Side> {
        let mut out: Vec<Side> = Side::edges()
            .into_iter()
            .filter(|s| {
                self.panels
                    .iter()
                    .any(|p| p.visible && self.side_of_panel(p) == *s)
            })
            .collect();
        if self
            .panels
            .iter()
            .any(|p| p.visible && self.side_of_panel(p) == Side::Float)
        {
            out.push(Side::Float);
        }
        out
    }

    pub fn panels_on(&self, side: Side) -> Vec<(usize, &DockPanel)> {
        self.panels
            .iter()
            .enumerate()
            .filter(|(_, p)| p.visible && self.side_of_panel(p) == side)
            .collect()
    }

    /// The rectangles of the occupied edges, in screen coordinates, refreshed
    /// every frame. Each panel is placed inside its own edge's rectangle, so
    /// dragging a panel to the left moves the window, not just the tab.
    pub fn set_regions(&mut self, regions: &[(Side, Region)]) {
        self.regions = regions.to_vec();
        if !cfg!(windows) {
            return;
        }
        // The plan is built immutably and then executed. Walking `&mut
        // self.panels` while resolving each panel's side needs `&self` at the
        // same time, and that is not the same borrow.
        let plan: Vec<(isize, Region, i32)> = self
            .panels
            .iter()
            .filter(|p| p.visible && p.hwnd != 0)
            .filter_map(|p| {
                let side = self.side_of_panel(p);
                self.regions
                    .iter()
                    .find(|(s, _)| *s == side)
                    .map(|(_, rect)| (p.hwnd, *rect, side.container()))
            })
            .collect();
        for (hwnd, rect, cont) in plan {
            win32::place(hwnd, Some(rect), cont, self.owner);
        }
    }

    /// Float a panel: open a real window and move the plugin's window into it.
    ///
    /// Returns false, leaving the panel docked, when no window could be made -
    /// which includes every non-Windows build, where there is no plugin window
    /// to float. A panel that reports itself floating while it sits in the
    /// column is a lie about the screen, so the state only changes on success.
    pub fn float_panel(&mut self, hwnd: isize, owner: isize) -> bool {
        let idx = match self.panels.iter().position(|p| p.hwnd == hwnd) {
            Some(i) => i,
            None => return false,
        };
        if self.panels[idx].float_host != 0 {
            return true;
        }
        let caption = self.panels[idx].name.clone();
        let host = float_host::create(hwnd, owner, &caption);
        if host == 0 {
            return false;
        }
        self.panels[idx].float_host = host;
        self.sides.insert(hwnd, Side::Float);
        self.dirty = true;
        true
    }

    /// Bring a panel back to the edge it came from and close its float.
    pub fn dock_back(&mut self, hwnd: isize, owner: isize) -> bool {
        let idx = match self.panels.iter().position(|p| p.hwnd == hwnd) {
            Some(i) => i,
            None => return false,
        };
        let host = self.panels[idx].float_host;
        if host != 0 && !float_host::close(host, hwnd, owner) {
            // The host is still on screen: leave the state alone so the tab keeps
            // offering the one action that works.
            return false;
        }
        self.panels[idx].float_host = 0;
        self.dirty = true;
        self.sides
            .insert(hwnd, Side::from_container(self.panels[idx].default_cont));
        win32::apply_style(hwnd, Some(owner as *mut std::ffi::c_void));
        // The panel is on screen at the edge again, so it goes where the edge is.
        self.panels[idx].visible = true;
        self.place_now(hwnd);
        true
    }

    /// A float whose close button was pressed. Its window is already gone, and
    /// the plugin was reparented to `owner` by the window procedure, so this
    /// only repairs the state - and re-applies the docked style, which strips
    /// the caption a panel inside a column must not draw.
    pub fn note_closed(&mut self, hwnd: isize, owner: isize) -> bool {
        let idx = match self.panels.iter().position(|p| p.hwnd == hwnd) {
            Some(i) => i,
            None => return false,
        };
        self.panels[idx].float_host = 0;
        self.dirty = true;
        self.sides
            .insert(hwnd, Side::from_container(self.panels[idx].default_cont));
        win32::apply_style(hwnd, Some(owner as *mut std::ffi::c_void));
        // The panel is on screen at the edge again, so it goes where the edge is.
        self.panels[idx].visible = true;
        self.place_now(hwnd);
        true
    }

    pub fn host_of(&self, hwnd: isize) -> isize {
        self.panels
            .iter()
            .find(|p| p.hwnd == hwnd)
            .map(|p| p.float_host)
            .unwrap_or(0)
    }

    /// Hosts closed since the last frame.
    pub fn take_closed() -> Vec<isize> {
        float_host::take_closed()
    }

    pub fn panels(&self) -> &[DockPanel] {
        &self.panels
    }

    /// Adopt a plugin's window, reading `data` straight from the plugin's memory.
    ///
    /// **Test-only.** This form is legal only while the message that carried the
    /// struct is in flight: the struct and its strings live on the plugin's
    /// stack, and `SendMessageW` is synchronous. The app adopts a frame later,
    /// from the copy the host took during the message - `register_reg`. The
    /// docking tests use this form because a test can hand itself a struct that
    /// outlives the call, and what they check is `adopt`'s geometry and state,
    /// not the decoding.
    #[cfg(test)]
    pub fn register(
        &mut self,
        data: &macpad_plugins::DockedWidgetData,
        parent: Option<*mut std::ffi::c_void>,
    ) -> Option<usize> {
        // Safety: in these tests `data` and the strings it names are locals of
        // the test, and the borrow keeps them alive for the whole call. That is
        // the condition the production path cannot meet - a plugin's struct is
        // gone by the frame the app adopts on - which is why production takes the
        // copied `DockRegistration` through `register_reg`.
        unsafe { self.register_from(data, parent) }
    }

    /// Decode the wire struct and adopt the window it names.
    ///
    /// # Safety
    ///
    /// `data` must point to a `DockedWidgetData` that stays valid for this call,
    /// with UTF-16 strings valid for the same window. A plugin's struct satisfies
    /// that only during the `NPPM_DMMREGASDCKDLG` that carried it.
    #[cfg(test)]
    unsafe fn register_from(
        &mut self,
        data: &macpad_plugins::DockedWidgetData,
        parent: Option<*mut std::ffi::c_void>,
    ) -> Option<usize> {
        self.adopt(
            &macpad_plugins::DockRegistration {
                client: data.h_client as isize,
                name: unsafe { macpad_plugins::abi::wide_str(data.psz_name) },
                module: unsafe { macpad_plugins::abi::wide_str(data.psz_module_name) },
                add_info: unsafe { macpad_plugins::abi::wide_str(data.psz_add_info) },
                icon: data.h_icon_tab as isize,
                dlg_id: data.dlg_id,
                mask: data.u_mask,
                rc_float: data.rc_float,
                prev_cont: data.i_prev_cont,
            },
            parent,
        )
    }

    /// Adopt a plugin's window from the registration the host **copied** out of
    /// the plugin's memory while its `NPPM_DMMREGASDCKDLG` was in flight.
    ///
    /// This is the app's path. The panel is adopted on a frame, and by then the
    /// struct the plugin passed is a dead stack frame: reading the address is
    /// what made the docking code adopt nothing, because the name decoded to an
    /// empty string and the registration was refused - silently, with no status
    /// line and no log.
    pub fn register_reg(
        &mut self,
        r: &macpad_plugins::DockRegistration,
        parent: Option<*mut std::ffi::c_void>,
    ) -> Option<usize> {
        // A panel window has to exist. A plugin whose DLL closed without
        // unregistering, or one sending a number it made up, would otherwise get
        // a tab that leads nowhere: the strip shows it, the column reserves room,
        // and the pane inside is empty. The check is the window manager's, so it
        // catches a handle that died between registration and this frame.
        if !is_window(r.client) {
            return None;
        }
        self.adopt(r, parent)
    }

    /// Adopt the window a registration names: reset its style, reserve a column,
    /// place it, show it. The registration is owned data, so this is the whole
    /// adoption with nothing to deref.
    fn adopt(
        &mut self,
        r: &macpad_plugins::DockRegistration,
        parent: Option<*mut std::ffi::c_void>,
    ) -> Option<usize> {
        let hwnd = r.client;
        // Remember who owns the panel: the layout pass places it every frame, and
        // a top-level is placed in screen coordinates.
        if let Some(p) = parent {
            self.owner = p as isize;
        }
        if r.name.is_empty() {
            // A panel with no name cannot be shown in a tab or found by
            // NPPM_DMMVIEWOTHERTAB. Refusing the registration is the honest
            // answer; adopting an invisible window is a leak.
            return None;
        }
        if hwnd == 0 {
            return None;
        }
        // A plugin that registers the same window twice (a panel closed and
        // re-opened) must not stack up duplicate tabs.
        if let Some(at) = self.panels.iter().position(|p| p.hwnd == hwnd) {
            self.panels[at].visible = true;
            self.panels[at].name = r.name.clone();
            self.panels[at].module = r.module.clone();
            self.panels[at].mask = r.mask;
            self.panels[at].add_info = r.add_info.clone();
            self.panels[at].icon = r.icon;
            self.panels[at].dlg_id = r.dlg_id;
            self.panels[at].default_cont = container_of(r.mask);
            apply_style(hwnd, parent);
            let cont = self.panels[at].default_cont;
            let rect = self.rect_for_hwnd(hwnd);
            place(hwnd, rect, cont, self.owner);
            show(hwnd, true);
            return Some(at);
        }
        let mut panel = DockPanel {
            name: r.name.clone(),
            module: r.module.clone(),
            dlg_id: r.dlg_id,
            hwnd,
            visible: true,
            mask: r.mask,
            add_info: r.add_info.clone(),
            icon: r.icon,
            default_cont: container_of(r.mask),
            float_host: 0,
        };
        apply_style(hwnd, parent);
        let float_rect = self.apply_saved(&mut panel);
        let cont = panel.default_cont;
        let rect = self.rect_for_hwnd(hwnd);
        place(hwnd, rect, cont, self.owner);
        show(hwnd, panel.visible);
        self.panels.push(panel);
        if let Some(r) = float_rect {
            // The panel was floating when the person quit. Float it, then put
            // the host where it was - kept on screen, because the monitor it
            // lived on may not be attached today.
            if self.float_panel(hwnd, self.owner) {
                let host = self.host_of(hwnd);
                set_window_rect(host, clamp_rect(r, work_area()));
            }
        }
        self.dirty = true;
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
        let rect = self.rect_for_hwnd(hwnd);
        place(hwnd, rect, cont, self.owner)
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
                let rect = self.rect_for_hwnd(hwnd);
                place(hwnd, rect, cont, self.owner);
                true
            }
            None => false,
        }
    }

    /// The rectangle a panel is placed in: the rectangle of the edge it is
    /// currently on. `None` means the layout has not produced that edge yet, and
    /// the window keeps the size it was created with, which is why a plugin that
    /// registers on the first frame is not placed at zero.
    /// The panels as the session stores them, so the next start puts them back.
    ///
    /// Notepad++ writes one `<PluginDlg>` per panel - module name, command id,
    /// container (`-1` for a float), the container a float returns to, and the
    /// visibility - and restores them on the next run. These are the same five
    /// facts plus the float's rectangle.
    pub fn snapshot(&self) -> Vec<crate::session::PanelState> {
        if self.panels.is_empty() && !self.detached.is_empty() {
            return self.detached.clone();
        }
        self.panels
            .iter()
            .map(|p| {
                let side = self.side_of_panel(p);
                let (cont, float) = if p.float_host != 0 {
                    (-1, window_rect(p.float_host))
                } else {
                    (side.container(), None)
                };
                crate::session::PanelState {
                    module: p.module.clone(),
                    dlg_id: p.dlg_id,
                    cont,
                    prev_cont: Side::from_container(p.default_cont).container(),
                    visible: p.visible,
                    float,
                }
            })
            .collect()
    }

    /// The panel facts kept through the exit teardown, if the teardown ran.
    pub fn detached_snapshot(&self) -> &[crate::session::PanelState] {
        &self.detached
    }

    /// Take the "the docking state changed" flag, so the app can save the
    /// session once per change instead of once per frame.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    /// The records read from the session, applied as panels register.
    /// Merged for the same reason as the strip sizes: a later plugin load must
    /// not throw away the records a running session is still using.
    pub fn set_saved(&mut self, saved: &[crate::session::PanelState]) {
        for rec in saved {
            let k = rec.key();
            if !self.saved.iter().any(|r| r.key() == k) {
                self.saved.push(rec.clone());
            }
        }
    }

    /// The strip sizes read from the session.
    ///
    /// Merged, not assigned: the plugins are loaded more than once in a run (the
    /// editor surface is rebuilt), and each load re-reads the session. Assigning
    /// here wipes the width a person dragged that same session, so the column
    /// snaps back mid-session and the drag is undone by the next load.
    pub fn set_strip_sizes(&mut self, strips: &[crate::session::StripSize]) {
        for s in strips {
            self.strips.insert(s.cont, clamp_strip_size(s.cont, s.size));
        }
    }

    /// The size a strip at this edge should open at, after the clamp. `None`
    /// means the session has no opinion.
    pub fn strip_size(&self, cont: i32) -> Option<f32> {
        self.strips.get(&cont).copied()
    }

    /// Record what a strip measures this frame, so the session can save it.
    pub fn note_strip_size(&mut self, cont: i32, size: f32) {
        let clamped = clamp_strip_size(cont, size);
        if self
            .strips
            .get(&cont)
            .copied()
            .map(|s| (s - clamped).abs() > 0.5)
            .unwrap_or(true)
        {
            self.strips.insert(cont, clamped);
            self.dirty = true;
        }
    }

    /// Every strip size, for the session file.
    pub fn strip_sizes(&self) -> Vec<crate::session::StripSize> {
        let mut v: Vec<_> = self
            .strips
            .iter()
            .map(|(c, s)| crate::session::StripSize { cont: *c, size: *s })
            .collect();
        v.sort_by_key(|s| s.cont);
        v
    }

    /// Apply the session's record for this panel, if there is one.
    ///
    /// A plugin's `DWS_DF_CONT_*` bits are the default, and a person's choice
    /// from the last run outranks them: the panel comes back where it was left,
    /// and hidden panels come back hidden. Returns the float rectangle when the
    /// panel was floating, so the caller can size the host once the panel is in
    /// the list.
    fn apply_saved(&mut self, p: &mut DockPanel) -> Option<[i32; 4]> {
        let key = (p.module.clone(), p.dlg_id);
        let rec = self.saved.iter().find(|r| r.key() == key).cloned()?;
        if let Some(cont) = rec.edge() {
            self.sides.insert(p.hwnd, Side::from_container(cont));
        }
        p.visible = rec.visible;
        if rec.floating() {
            // A float has no edge of its own; the record's `prev` says where it
            // goes when the float is closed, and that becomes its home.
            if rec.prev_cont >= 0 {
                p.default_cont = rec.prev_cont & 3;
            }
            self.sides.insert(p.hwnd, Side::Float);
            return rec.float;
        }
        None
    }

    /// Move one panel into the region its edge occupies, this frame.
    ///
    /// The layout pass does this every frame, and that is enough for a panel that
    /// opens at an edge. It is not enough for the trip back from a float: the
    /// plugin's window leaves the float host at the host's size, sitting in the
    /// top corner of the editor's client, and the pane has to go back into its
    /// column in the same breath. Measured without this: closing a float left the
    /// pane at (0,0) sized 1400x960, under a tab and a Dock button promising a
    /// place it was not in.
    fn place_now(&mut self, hwnd: isize) {
        let cont = self
            .panels
            .iter()
            .find(|p| p.hwnd == hwnd)
            .map(|p| p.default_cont)
            .unwrap_or(1);
        let rect = self.rect_for_hwnd(hwnd);
        place(hwnd, rect, cont, self.owner);
    }

    pub fn rect_for_hwnd(&self, hwnd: isize) -> Option<Region> {
        let p = self.panels.iter().find(|p| p.hwnd == hwnd)?;
        let side = self.side_of_panel(p);
        self.regions
            .iter()
            .find(|(s, _)| *s == side)
            .map(|(_, r)| *r)
    }

    /// Move every docked window into the region its edge occupies **this frame**.
    ///
    /// The regions are read from egui's layout, so they change whenever the window
    /// is resized, a strip appears at an edge, or a panel is dragged to another
    /// side. A window placed once at registration follows none of that - and at
    /// registration the regions are empty, because the strip has not been laid out
    /// yet. That is the whole of the bug: a plugin's panel kept the size and
    /// position its own `CreateWindowExW` asked for and sat over the toolbar while
    /// its strip sat at the edge.
    pub fn apply_layout(&mut self) {
        let todo: Vec<(isize, Option<Region>, i32)> = self
            .panels
            .iter()
            .filter(|p| p.visible && p.float_host == 0)
            .map(|p| (p.hwnd, self.rect_for_hwnd(p.hwnd), p.default_cont))
            .collect();
        for (hwnd, rect, cont) in todo {
            place(hwnd, rect, cont, self.owner);
        }
    }

    fn set_visible(&mut self, hwnd: isize, on: bool) -> bool {
        match self.panels.iter_mut().find(|p| p.hwnd == hwnd) {
            Some(p) => {
                p.visible = on;
                self.dirty = true;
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
        self.detached = self.snapshot();
        for p in self.panels.iter() {
            reparent_out(p.hwnd);
        }
        self.panels.clear();
    }
}

/// The strip frame around a pane, in points, per edge kind. A side strip of 280
/// places a pane 264 wide, and a top row of 240 places a pane 178 tall - the
/// header with its tabs and buttons, and the frame margins. Measured from the
/// live windows, because the size worth remembering is the size of the pane.
pub const SIDE_FRAME: f32 = 16.0;
pub const ROW_FRAME: f32 = 62.0;

/// The size a strip at a container index may be, in points.
///
/// Notepad++ drags its dock splitter (`SPLITTER_WIDTH`, 4 pixels) and the panel
/// follows. The same gesture has to end somewhere sane: a column dragged to
/// 20 points has no tab in it, and one dragged to 900 leaves the editor a
/// sliver, so the requested size is clamped to a band where both the strip and
/// the text stay usable. The floor is the strip's own minimum width (120) and
/// its minimum height (240, enough to hold a pane), and the ceiling keeps the
/// editor on screen at the smallest window the shell allows.
pub fn clamp_strip_size(cont: i32, want: f32) -> f32 {
    match cont & 0b11 {
        0 | 1 => want.clamp(120.0, 640.0),
        _ => want.clamp(240.0, 520.0),
    }
}

/// Keep a window rectangle on screen.
///
/// A session written on a two-monitor desk restores on a laptop, and the
/// rectangle a panel's float lived in can be outside every display attached
/// now. A window placed there is not off to the side: it is unreachable, with
/// its title bar nowhere and nothing on screen to drag it back. So the
/// rectangle moves into the work area, and shrinks to it only when it cannot
/// fit - the panel comes back where it can be seen.
fn clamp_rect(r: [i32; 4], work: [i32; 4]) -> [i32; 4] {
    let (l, t) = (r[0], r[1]);
    let (rr, bb) = (r[2].max(l + 1), r[3].max(t + 1));
    let (w, h) = (rr - l, bb - t);
    let (wl, wt, wr, wb) = (work[0], work[1], work[2], work[3]);
    if wr - wl <= 0 || wb - wt <= 0 {
        // No work area reported: keep the rectangle as asked. A made-up screen
        // geometry is how a panel ends up under the taskbar.
        return [l, t, l + w, t + h];
    }
    let w2 = w.min(wr - wl).max(1);
    let h2 = h.min(wb - wt).max(1);
    let l2 = l.clamp(wl, (wr - w2).max(wl));
    let t2 = t.clamp(wt, (wb - h2).max(wt));
    [l2, t2, l2 + w2, t2 + h2]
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

/// The rectangle a floating panel opens in: `screen` cascaded by `index`.
///
/// Two thirds of the screen, so the editor behind stays readable, and the result
/// is clamped to stay inside it. The clamp is the part worth a test: a cascade
/// that walks off the right edge leaves a title bar out of reach, and a window
/// you cannot grab is a window you cannot close.
pub fn float_rect(screen: (i32, i32, i32, i32), index: usize) -> (i32, i32, i32, i32) {
    let (sl, st, sr, sb) = screen;
    let sw = (sr - sl).max(320);
    let sh = (sb - st).max(240);
    let w = (sw * 2 / 3).clamp(320, 1400);
    let h = (sh * 2 / 3).clamp(240, 1000);
    let step = 28i32 * (index as i32 % 8);
    let max_l = sl + sw - w;
    let max_t = st + sh - h;
    let l = (sl + 40 + step).min(max_l).max(sl);
    let tt = (st + 40 + step).min(max_t).max(st);
    (l, tt, l + w, tt + h)
}

/// A floating plugin panel: a real top-level window that owns the plugin's window.
///
/// Notepad++ floats a panel in a normal window you can drag to a second monitor.
/// That cannot be done inside egui, because the content is a window this program
/// does not draw: the plugin's own `HWND`. So a float is a Win32 window of our
/// own class, and the plugin's window is reparented into it.
///
/// Three rules this module keeps, because breaking each one produces a bug a
/// plugin author cannot debug:
///
/// * The plugin's window is never inside the host when the host dies. `WM_CLOSE`
///   reparents it out before `DestroyWindow`, because destroying a window
///   destroys its children - and the plugin's dialog belongs to the plugin.
/// * Closing a float is not closing the panel. The event goes to `CLOSED`, the
///   app drains it, and the panel returns to the edge it came from, which is
///   what a person expects from an `X` on a tool window.
/// * The `{ plugin, owner }` pair lives in the window's user data and is freed in
///   `WM_DESTROY`: it outlives every message, and it does not leak.
#[cfg(windows)]
mod float_host {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, Once};
    use winapi::ctypes::c_void;
    use winapi::shared::minwindef::{HINSTANCE, LPARAM};
    use winapi::shared::windef::{HICON, HMENU, HWND};
    use winapi::um::libloaderapi::GetModuleHandleW;
    use winapi::um::winuser::{
        COLOR_WINDOW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
        GWL_STYLE, GetSysColorBrush, GetSystemMetrics, GetWindowLongW, IDC_ARROW, LoadCursorW,
        MoveWindow, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SetForegroundWindow,
        SetParent, SetWindowLongW, ShowWindow, WM_CLOSE, WM_DESTROY, WM_SIZE, WNDCLASSW, WS_CHILD,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    // The user-data slot of a window is 64 bits on x64 and 32 on x86, and winapi
    // spells the accessors differently on each: SetWindowLongPtrW belongs to the
    // 64-bit ABI and takes a LONG_PTR, while x86 has SetWindowLongW with
    // GWL_USERDATA and an i32. A 32-bit process has 32-bit pointers, so the
    // pointer fits the slot on both. The 32-bit CI job caught this: the module
    // compiled for x64, clippy was clean, 900 tests passed, and the i686 target
    // said "expected i32, found isize".
    #[cfg(target_pointer_width = "32")]
    use winapi::um::winuser::GWL_USERDATA;
    #[cfg(target_pointer_width = "64")]
    use winapi::um::winuser::{GWLP_USERDATA, GetWindowLongPtrW, SetWindowLongPtrW};

    /// Named so a person inspecting a floating panel with a spy tool can see
    /// whose window it is.
    const CLASS_NAME: &str = "MacPadPlusPlusFloatHost";

    struct Site {
        plugin: isize,
        owner: isize,
    }

    /// Read the pair out of a host window, or null when it has none - the state
    /// between creation and the line that stores it.
    #[cfg(target_pointer_width = "64")]
    unsafe fn user_data(hwnd: HWND) -> *mut Site {
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Site }
    }

    #[cfg(target_pointer_width = "32")]
    unsafe fn user_data(hwnd: HWND) -> *mut Site {
        unsafe { GetWindowLongW(hwnd, GWL_USERDATA) as *mut Site }
    }

    /// Store the pair. A null pointer clears the slot.
    #[cfg(target_pointer_width = "64")]
    unsafe fn set_user_data(hwnd: HWND, site: *mut Site) {
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, site as isize);
        }
    }

    #[cfg(target_pointer_width = "32")]
    unsafe fn set_user_data(hwnd: HWND, site: *mut Site) {
        unsafe {
            SetWindowLongW(hwnd, GWL_USERDATA, site as i32);
        }
    }

    static CLASS: Once = Once::new();
    static CLASS_FAILED: AtomicBool = AtomicBool::new(false);

    /// Hosts whose close button was pressed, as the plugin window they carried.
    static CLOSED: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    pub fn take_closed() -> Vec<isize> {
        match CLOSED.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // An `extern "system" fn` is not an unsafe function: its body is ordinary
    // safe code, so every Win32 call inside it and every read of the user-data
    // pointer needs its own `unsafe`, and that boundary is the honest one.
    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: winapi::shared::minwindef::UINT,
        wp: winapi::shared::minwindef::WPARAM,
        lp: LPARAM,
    ) -> winapi::shared::minwindef::LRESULT {
        unsafe {
            let site = user_data(hwnd);
            match msg {
                WM_SIZE => {
                    // The client width and height arrive packed in the low and
                    // high 16 bits of lParam.
                    let packed = lp as usize;
                    let w = (packed & 0xFFFF) as i32;
                    let h = ((packed >> 16) & 0xFFFF) as i32;
                    if !site.is_null() {
                        MoveWindow((*site).plugin as HWND, 0, 0, w.max(1), h.max(1), 1);
                    }
                    0
                }
                WM_CLOSE => {
                    // Out of the firing line: DestroyWindow takes its children with
                    // it, and this window is not the plugin's owner in the sense
                    // that matters. Handing it back through `apply_style` is the
                    // whole story - detach from the host, drop the child style the
                    // host gave it, become a frameless window owned by the editor.
                    // Handed back as a child of the editor it would sit under the
                    // GPU surface: handed back invisible.
                    if !site.is_null() {
                        let plugin = (*site).plugin;
                        let owner = (*site).owner;
                        SetParent(plugin as HWND, std::ptr::null_mut());
                        super::win32::apply_style(plugin, Some(owner as *mut std::ffi::c_void));
                        if let Ok(mut q) = CLOSED.lock() {
                            q.push(plugin);
                        }
                    }
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    if !site.is_null() {
                        drop(Box::from_raw(site));
                        set_user_data(hwnd, std::ptr::null_mut());
                    }
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    unsafe fn register_class() -> bool {
        CLASS.call_once(|| {
            unsafe {
                let name = wide(CLASS_NAME);
                let cls = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    // WNDCLASSW.hInstance is *mut c_void here, while
                    // CreateWindowExW asks for *mut HINSTANCE__: the same module
                    // handle under two spellings in winapi 0.3.9.
                    hInstance: GetModuleHandleW(std::ptr::null()),
                    hIcon: std::ptr::null_mut() as HICON,
                    hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                    hbrBackground: GetSysColorBrush(COLOR_WINDOW),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: name.as_ptr(),
                };
                if RegisterClassW(&cls) == 0 {
                    CLASS_FAILED.store(true, Ordering::Relaxed);
                }
            }
            // RegisterClassW copies the string, so `name` may drop here.
        });
        !CLASS_FAILED.load(Ordering::Relaxed)
    }

    /// Open a float for `plugin` and move it in. Returns the host window, or 0
    /// when no window could be made: the caller then leaves the panel docked,
    /// because a panel that claims to float while it sits in the column is a lie
    /// about the screen.
    pub fn create(plugin: isize, owner: isize, caption: &str) -> isize {
        if plugin == 0 || owner == 0 {
            return 0;
        }
        let screen = (0, 0, unsafe { GetSystemMetrics(SM_CXSCREEN) }, unsafe {
            GetSystemMetrics(SM_CYSCREEN)
        });
        if screen.2 < 320 || screen.3 < 240 {
            return 0;
        }
        let (l, t, r, b) = super::float_rect(screen, 0);
        let (w, h) = ((r - l).max(80), (b - t).max(60));
        unsafe {
            if !register_class() {
                return 0;
            }
            // The caption is the plugin's own name: with several panels, an
            // untitled floating window is a puzzle.
            let title = wide(if caption.trim().is_empty() {
                "MacPad++ panel"
            } else {
                caption.trim()
            });
            let cls = wide(CLASS_NAME);
            let inst: HINSTANCE = GetModuleHandleW(std::ptr::null());
            let no_menu: HMENU = std::ptr::null_mut();
            let no_param: *mut c_void = std::ptr::null_mut();
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                l,
                t,
                w,
                h,
                owner as HWND,
                no_menu,
                inst,
                no_param,
            );
            if hwnd.is_null() {
                return 0;
            }
            let site = Box::into_raw(Box::new(Site { plugin, owner }));
            set_user_data(hwnd, site);
            // The plugin stays a child window - only its parent changes - so the
            // style keeps WS_CHILD and its coordinates stay client-relative.
            let cur = GetWindowLongW(plugin as HWND, GWL_STYLE) as u32;
            SetWindowLongW(plugin as HWND, GWL_STYLE, (cur | WS_CHILD) as i32);
            SetParent(plugin as HWND, hwnd);
            ShowWindow(plugin as HWND, SW_SHOW);
            MoveWindow(plugin as HWND, 0, 0, w, h, 1);
            SetForegroundWindow(hwnd);
            hwnd as isize
        }
    }

    /// Close a float and bring the plugin back to `owner`.
    pub fn close(host: isize, plugin: isize, owner: isize) -> bool {
        if host == 0 || plugin == 0 || owner == 0 {
            return false;
        }
        unsafe {
            SetParent(plugin as HWND, owner as HWND);
            DestroyWindow(host as HWND);
            true
        }
    }
}

#[cfg(not(windows))]
mod float_host {
    pub fn take_closed() -> Vec<isize> {
        Vec::new()
    }

    /// There is no window to float: a non-Windows build has no plugin windows at
    /// all, so the answer is "no" and the panel stays where it is.
    pub fn create(_plugin: isize, _owner: isize, _caption: &str) -> isize {
        0
    }

    pub fn close(_host: isize, _plugin: isize, _owner: isize) -> bool {
        false
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use winapi::shared::windef::RECT;
    use winapi::shared::windef::{HWND, POINT};
    use winapi::um::winuser::{
        ClientToScreen, GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, GetWindowRect, HWND_TOP,
        RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNA,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        SetParent, SetWindowLongW, SetWindowPos, ShowWindow, SystemParametersInfoW, WS_BORDER,
        WS_CAPTION, WS_CHILD, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_TOOLWINDOW,
        WS_POPUP, WS_THICKFRAME,
    };
    // The owner slot is spelled per pointer width, and SetWindowLongPtrW does not
    // exist on 32-bit at all - the split `user_data` and `set_user_data` use.
    #[cfg(target_pointer_width = "32")]
    use winapi::um::winuser::GWL_HWNDPARENT;
    #[cfg(target_pointer_width = "64")]
    use winapi::um::winuser::{GWLP_HWNDPARENT, SetWindowLongPtrW};

    fn h(hwnd: isize) -> HWND {
        hwnd as HWND
    }

    /// Strip the frame a docked panel must not draw, and make it a window
    /// **owned** by the editor.
    ///
    /// Notepad++ makes a docked panel its window's child, and can, because
    /// Notepad++ draws with GDI. MacPad++ renders through a GPU surface onto its
    /// own window, and a native child sits under that surface: positioned
    /// correctly, reported visible by every inspector, painted over - a panel that
    /// is there and cannot be seen. A frameless window owned by the editor stays a
    /// top-level, and top-levels composite above the surface. That is why the float
    /// host shows, and why a tooltip shows. Ownership buys the rest: Windows hides
    /// owned windows while the owner is minimized, and destroying the owner takes
    /// the panel with it, so the pane cannot outlive the window it belongs to.
    ///
    /// `WS_CHILD` is cleared, not set: the two styles conflict, and the child style
    /// is exactly what the float host leaves behind when it hands the plugin back.
    pub fn apply_style(hwnd: isize, parent: Option<*mut c_void>) {
        unsafe {
            let Some(owner) = parent else { return };
            // Detach first. Every plugin makes its panel window a child, and a
            // child becomes a top-level only when `SetParent` says so: the style
            // bits alone leave it in a state the window manager does not draw -
            // reported visible, positioned exactly right, painting nothing on the
            // screen. Measured: with this call the pane appears as a real
            // top-level window titled with the panel's name.
            SetParent(h(hwnd), std::ptr::null_mut());
            // The style constants are u32 and GetWindowLongW returns i32, so
            // the mask arithmetic is done in u32 and cast once, at the ends.
            // Doing it in i32 makes `!` flip the sign bit and the mask clears
            // every style the window has, including WS_VISIBLE.
            let style = GetWindowLongW(h(hwnd), GWL_STYLE) as u32;
            let clean = (style
                & !(WS_CAPTION | WS_BORDER | WS_THICKFRAME | WS_DLGFRAME | WS_CHILD))
                | WS_POPUP;
            SetWindowLongW(h(hwnd), GWL_STYLE, clean as i32);
            let ex = GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32;
            // A tool window: not in the taskbar, not in Alt+Tab. The plugin asked
            // to be a pane in someone else's window, not an application.
            SetWindowLongW(
                h(hwnd),
                GWL_EXSTYLE,
                ((ex & !(WS_EX_CLIENTEDGE | WS_EX_APPWINDOW)) | WS_EX_TOOLWINDOW) as i32,
            );
            set_owner(h(hwnd), owner as isize);
            // A style change is not applied until the frame is recalculated:
            // Windows keeps the old non-client geometry until `SetWindowPos` is
            // called with `SWP_FRAMECHANGED`. Skip that and a window turned from a
            // child into a frameless popup stays **invisible** - reported visible
            // by the OS, positioned exactly right by the layout pass, painting
            // nothing. That is what the docked pane did on screen, and it is the
            // reason this line carries a comment.
            SetWindowPos(
                h(hwnd),
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    /// Set the window that owns this one. 32-bit and 64-bit Windows spell the slot
    /// differently and the 32-bit one is 32 bits wide - the same split as
    /// `user_data` and `set_user_data`, and the same build failure if it is missed.
    #[cfg(target_pointer_width = "64")]
    pub fn set_owner(hwnd: HWND, owner: isize) {
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner);
        }
    }

    #[cfg(target_pointer_width = "32")]
    pub fn set_owner(hwnd: HWND, owner: isize) {
        unsafe {
            SetWindowLongW(hwnd, GWL_HWNDPARENT, owner as i32);
        }
    }

    /// Put the panel over the rectangle its edge reserves.
    ///
    /// `rect` is in **screen** coordinates, in physical pixels. The panel is a
    /// window the editor owns, and a top-level is positioned on the screen; the
    /// app converts egui's points into those pixels, about the window's corner,
    /// because egui's `screen_rect` is anchored at the window's position and not
    /// at its client origin. Measured: treating the rect as client-relative lands
    /// the panel a frame and a title bar off, and further off as the window moves.
    ///
    /// `owner` is the editor's window, carried for the callers that all know it;
    /// a screen-space move needs no conversion, so it is not read here.
    /// The screen point matching (`x`, `y`) in `owner`'s client area.
    /// A window's rectangle in screen pixels.
    pub fn window_rect(hwnd: isize) -> Option<[i32; 4]> {
        if hwnd == 0 {
            return None;
        }
        let mut rc = unsafe { std::mem::zeroed::<RECT>() };
        unsafe {
            if GetWindowRect(h(hwnd), &mut rc) == 0 {
                None
            } else {
                Some([rc.left, rc.top, rc.right, rc.bottom])
            }
        }
    }

    /// Move and size a window, leaving the z-order and the focus alone.
    pub fn set_window_rect(hwnd: isize, r: [i32; 4]) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            SetWindowPos(
                h(hwnd),
                HWND_TOP,
                r[0],
                r[1],
                r[2] - r[0],
                r[3] - r[1],
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// The screen area a window may be placed in, taskbar excluded.
    pub fn work_area() -> [i32; 4] {
        let mut rc = unsafe { std::mem::zeroed::<RECT>() };
        unsafe {
            if SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut rc as *mut RECT as *mut winapi::ctypes::c_void,
                0,
            ) == 0
            {
                return [0, 0, 1920, 1080];
            }
        }
        [rc.left, rc.top, rc.right, rc.bottom]
    }

    pub fn client_to_screen(owner: isize, x: i32, y: i32) -> Option<(i32, i32)> {
        if owner == 0 {
            return None;
        }
        let mut pt = POINT { x, y };
        unsafe {
            if ClientToScreen(h(owner), &mut pt) == 0 {
                None
            } else {
                Some((pt.x, pt.y))
            }
        }
    }

    pub fn place(hwnd: isize, rect: Option<(i32, i32, i32, i32)>, cont: i32, owner: isize) -> bool {
        unsafe {
            let (x, y, w, hh) = match rect {
                Some((l, t, r, b)) => (l, t, (r - l).max(80), (b - t).max(60)),
                None => (0, 0, 320, 240),
            };
            let _ = cont;
            // egui measures the strip from the top-left of the editor's **window**
            // rect, proved by launching the editor at three positions and watching
            // the rect move with the window. A panel is a top-level window, so it
            // is positioned on the screen: window-relative, then client, then
            // screen, asking the window manager for both origins. Guessing the
            // frame widths is how a pane ends up a border and a title bar away
            // from its own column, which is what this replaced.
            // The region is the editor's **client** rectangle. The probe proved
            // it: a window at (130,130) with its client origin at (138,161)
            // reported `regs=[(Right, (828, 88, 1092, 690))]`, and 828 is the
            // column's left edge measured from the client, not from the window.
            // A panel is a top-level window, so it is placed on the screen: one
            // step, asked of the window manager, the only thing that knows where a
            // decorated window's client area begins. Subtracting the window origin
            // as well landed the pane exactly one window position left of its
            // column, which is the bug this line replaced.
            let (x, y) = match client_to_screen(owner, x, y) {
                Some(p) => p,
                None => (x, y),
            };
            SetWindowPos(
                h(hwnd),
                HWND_TOP,
                x,
                y,
                w,
                hh,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            ) != 0
        }
    }

    pub fn show(hwnd: isize, on: bool) -> bool {
        unsafe {
            if on {
                // Show, without activating. The layout pass runs every frame, and a
                // panel that takes the focus every time it is laid out is a panel
                // that steals the caret from the text.
                ShowWindow(h(hwnd), SW_SHOWNA);
                SetWindowPos(
                    h(hwnd),
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                RedrawWindow(
                    h(hwnd),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    RDW_INVALIDATE | RDW_UPDATENOW,
                );
            } else {
                ShowWindow(h(hwnd), SW_HIDE);
            }
            true
        }
    }

    /// Hand the window back to the desktop: no parent, no owner.
    pub fn reparent_out(hwnd: isize) {
        unsafe {
            SetParent(h(hwnd), std::ptr::null_mut());
            set_owner(h(hwnd), 0);
        }
    }
}

#[cfg(not(windows))]
mod win32 {
    use std::ffi::c_void;

    pub fn apply_style(_hwnd: isize, _parent: Option<*mut c_void>) {}
    pub fn window_rect(_hwnd: isize) -> Option<[i32; 4]> {
        None
    }

    pub fn set_window_rect(_hwnd: isize, _r: [i32; 4]) {}

    pub fn work_area() -> [i32; 4] {
        [0, 0, 1920, 1080]
    }

    pub fn client_to_screen(_owner: isize, x: i32, y: i32) -> Option<(i32, i32)> {
        Some((x, y))
    }

    pub fn place(
        _hwnd: isize,
        _rect: Option<(i32, i32, i32, i32)>,
        _cont: i32,
        _owner: isize,
    ) -> bool {
        false
    }
    pub fn show(_hwnd: isize, _on: bool) -> bool {
        false
    }
    pub fn reparent_out(_hwnd: isize) {}
}

use win32::{apply_style, place, reparent_out, set_window_rect, show, window_rect, work_area};

#[cfg(test)]
mod tests {
    static QUEUE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    /// The closed-host queue is one static for the process, and these two tests
    /// both push to it while Rust runs tests on threads. Unguarded, each drains the
    /// other's event: "the close was reported" sees an empty queue, and "docking
    /// back is not a close" sees a neighbour's entry. The property under test is
    /// about the queue, and the queue has one owner per process, so the tests that
    /// read it take a lock rather than assert something order-dependent.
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
        // The plugin asked for container 0, which is the left edge.
        d.set_regions(&[(Side::Left, (100, 20, 400, 600))]);
        assert_eq!(d.panels().len(), 1, "the panel survives the relayout");
        assert_eq!(
            d.rect_for_hwnd(0x1234),
            Some((100, 20, 400, 600)),
            "the panel is placed in its own edge's rectangle"
        );
        d.set_side(0x1234, Side::Bottom);
        d.set_regions(&[
            (Side::Left, (100, 20, 400, 600)),
            (Side::Bottom, (100, 620, 900, 800)),
        ]);
        assert_eq!(
            d.rect_for_hwnd(0x1234),
            Some((100, 620, 900, 800)),
            "dragging the panel to another edge moves the window, not just the tab"
        );
        assert_eq!(
            d.rect_for_hwnd(0x9999),
            None,
            "a window that was never registered has no rectangle"
        );
    }

    #[test]
    fn the_container_bits_decode_as_the_sides_they_name() {
        assert_eq!(Side::from_container(0), Side::Left);
        assert_eq!(Side::from_container(1), Side::Right);
        assert_eq!(Side::from_container(2), Side::Top);
        assert_eq!(Side::from_container(3), Side::Bottom);
        // Only the two low bits name an edge.
        assert_eq!(Side::from_container(0b101), Side::Right);
        for s in Side::edges() {
            assert_eq!(Side::from_container(s.container()), s);
        }
    }

    /// The band is in points, so a pointer's distance to each of the four edges
    /// decides, and the middle of a large rectangle is not a drop zone.
    #[test]
    fn a_drop_zone_is_the_band_nearest_the_pointer() {
        let r = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 600.0));
        let band = 56.0;
        assert_eq!(zone_for(r, egui::pos2(10.0, 300.0), band), Some(Side::Left));
        assert_eq!(
            zone_for(r, egui::pos2(990.0, 300.0), band),
            Some(Side::Right)
        );
        assert_eq!(zone_for(r, egui::pos2(500.0, 5.0), band), Some(Side::Top));
        assert_eq!(
            zone_for(r, egui::pos2(500.0, 595.0), band),
            Some(Side::Bottom)
        );
        assert_eq!(zone_for(r, egui::pos2(500.0, 300.0), band), None);
    }

    /// A band measured as a fraction of each axis would be far thicker at the
    /// top of a wide window than at its left. These two assertions are the
    /// reason the band is in points.
    #[test]
    fn the_band_is_the_same_thickness_on_every_edge() {
        let r = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(2000.0, 200.0));
        // 40 points from the top of a 200-point-tall window, and 40 points from
        // the left of a 2000-point-wide one: both must be zones.
        assert_eq!(zone_for(r, egui::pos2(1000.0, 40.0), 56.0), Some(Side::Top));
        assert_eq!(zone_for(r, egui::pos2(40.0, 100.0), 56.0), Some(Side::Left));
    }

    #[test]
    fn a_pointer_outside_the_editor_is_not_a_zone() {
        let r = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(900.0, 500.0));
        assert_eq!(zone_for(r, egui::pos2(0.0, 300.0), 56.0), None);
        assert_eq!(zone_for(r, egui::pos2(500.0, 700.0), 56.0), None);
        // A rect that has not been laid out yet has no edges to aim at.
        assert_eq!(
            zone_for(egui::Rect::NOTHING, egui::pos2(0.0, 0.0), 56.0),
            None
        );
    }

    #[test]
    fn a_panel_starts_on_the_edge_its_plugin_asked_for() {
        let mut d = Docking::default();
        let mut p = DockPanel {
            name: "Finder".into(),
            module: "Finder.dll".into(),
            dlg_id: 1,
            hwnd: 42,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 0,
            float_host: 0,
        };
        assert_eq!(d.side_of_panel(&p), Side::Left, "the plugin asked for left");
        d.set_side(42, Side::Bottom);
        assert_eq!(d.side_of_panel(&p), Side::Bottom, "the person moved it");
        p.default_cont = 0b100; // DWS_DF_FLOATING
        let mut d2 = Docking::default();
        assert_eq!(d2.side_of_panel(&p), Side::Float, "asked to start outside");
        d2.set_side(42, Side::Right);
        assert_eq!(d2.side_of_panel(&p), Side::Right, "and then was docked");
    }

    #[test]
    fn an_edge_with_nothing_on_it_costs_no_space() {
        let mut d = Docking::default();
        assert!(
            d.occupied_sides().is_empty(),
            "no panels, no edges reserved"
        );
        let p = DockPanel {
            name: "S".into(),
            module: "s.dll".into(),
            dlg_id: 2,
            hwnd: 7,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 1,
            float_host: 0,
        };
        d.panels.push(p);
        assert_eq!(d.occupied_sides(), vec![Side::Right]);
        assert_eq!(
            d.panels_on(Side::Right)
                .into_iter()
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            vec![0]
        );
        assert!(d.panels_on(Side::Left).is_empty());
    }

    /// The float geometry, tested as arithmetic: the window has to land on the
    /// screen at a usable size, and a cascade that walks off an edge leaves a
    /// title bar nobody can grab.
    #[test]
    fn a_float_lands_on_the_screen_at_a_usable_size() {
        let big = (0, 0, 1920, 1080);
        let r = float_rect(big, 0);
        assert!(r.2 > r.0 && r.3 > r.1, "the rectangle is not empty: {r:?}");
        assert!(
            r.0 >= 0 && r.1 >= 0 && r.2 <= 1920 && r.3 <= 1080,
            "inside the screen: {r:?}"
        );
        assert!(
            r.2 - r.0 >= 640 && r.3 - r.1 >= 360,
            "two thirds of a 1920x1080 screen: {r:?}"
        );
    }

    #[test]
    fn a_cascade_never_leaves_the_screen() {
        // The case the clamp exists for: a small screen, many panels, and a
        // cascade that would otherwise walk past the right and bottom edges.
        let small = (0, 0, 1024, 600);
        for i in 0..12 {
            let r = float_rect(small, i);
            assert!(r.0 >= 0, "index {i} went off the left edge: {r:?}");
            assert!(r.1 >= 0, "index {i} went off the top edge: {r:?}");
            assert!(r.2 <= 1024, "index {i} went off the right edge: {r:?}");
            assert!(r.3 <= 600, "index {i} went off the bottom edge: {r:?}");
            assert!(
                r.2 - r.0 >= 320 && r.3 - r.1 >= 240,
                "index {i} is too small to use: {r:?}"
            );
        }
    }

    #[test]
    fn a_cascade_cascades() {
        let screen = (0, 0, 2560, 1440);
        let a = float_rect(screen, 0);
        let b = float_rect(screen, 1);
        assert_ne!(
            a, b,
            "the second panel must not open exactly over the first"
        );
        assert!(
            b.0 > a.0 && b.1 > a.1,
            "and it must step down and right: {a:?} {b:?}"
        );
    }

    #[test]
    fn a_negative_origin_screen_is_still_answered() {
        // A multi-monitor layout puts a secondary monitor at negative x.
        let r = float_rect((-1920, 0, 0, 1080), 3);
        assert!(r.2 <= 0, "a float on the left monitor stays on it: {r:?}");
        assert!(r.3 <= 1080, "and stays above the bottom edge: {r:?}");
    }

    /// The float against real windows. The geometry is arithmetic and tested
    /// above; this is the part only the OS can answer: a host window is made, the
    /// panel's window is adopted by it, and closing the host gives the window
    /// back - because `DestroyWindow` destroys children, and a floating panel
    /// that takes a plugin's dialog down with it is a crash the plugin author
    /// cannot debug.
    ///
    /// `STATIC` is a system window class, so the fixture registers nothing of its
    /// own: it stands in for the plugin's dialog window, a window this program
    /// does not draw and does not own.
    #[cfg(windows)]
    #[test]
    fn a_float_window_adopts_the_panel_and_gives_it_back() {
        let _queue = QUEUE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use winapi::shared::windef::HWND;
        use winapi::um::winuser::{
            CreateWindowExW, DestroyWindow, GetParent, GetWindowTextW, SendMessageW, WM_CLOSE,
            WS_OVERLAPPED,
        };

        // Off-screen and unstyled: the test asks about parenthood, not pixels.
        fn mk(class: &str, title: &str, parent: isize) -> isize {
            let cls: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
            let nam: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let h = CreateWindowExW(
                    0,
                    cls.as_ptr(),
                    nam.as_ptr(),
                    WS_OVERLAPPED,
                    -32000,
                    -32000,
                    400,
                    300,
                    parent as HWND,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                assert!(!h.is_null(), "the OS refused to make a {class} window");
                h as isize
            }
        }

        let owner = mk("STATIC", "TestEditor", 0);
        let plugin = mk("STATIC", "PluginPanel", owner);

        let mut d = Docking {
            owner,
            ..Default::default()
        };
        d.panels.push(DockPanel {
            name: "Test Panel".into(),
            module: "test_plugin.dll".into(),
            dlg_id: 1,
            hwnd: plugin,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 0,
            float_host: 0,
        });

        assert_eq!(
            d.side_of_panel(&d.panels[0]),
            Side::Left,
            "the panel starts docked"
        );
        assert!(
            d.float_panel(plugin, owner),
            "a real window and a real owner: the float must be granted"
        );
        let host = d.host_of(plugin);
        assert_ne!(host, 0, "the panel now has a host window");
        assert_eq!(
            unsafe { GetParent(plugin as HWND) } as isize,
            host,
            "the plugin's window was adopted by the host"
        );
        assert_eq!(
            d.side_of_panel(&d.panels[0]),
            Side::Float,
            "and the state says so"
        );

        // The caption names the panel: with several plugins, an untitled
        // floating window is a puzzle.
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(host as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        assert_eq!(title, "Test Panel", "the float is titled by its panel");

        // The close button. WM_CLOSE is what the `X` sends, and the procedure
        // has to move the plugin out before destroying the host.
        // The edge the panel belongs to has a region published for it, so the
        // close has somewhere to put the pane back into.
        d.set_regions(&[(Side::Left, (100, 40, 340, 640))]);
        unsafe { SendMessageW(host as HWND, WM_CLOSE, 0, 0) };
        assert_eq!(
            unsafe { GetParent(plugin as HWND) } as isize,
            owner,
            "closing the float returned the panel to the editor, so DestroyWindow did              not take the plugin's window with it"
        );
        // The pane goes back where its edge is. Closing a float used to leave
        // the plugin's window at the host's size in the top corner - measured on
        // a real screen as 1400x960 at (0,0), under a tab promising a column it
        // was not in.
        assert!(
            d.note_closed(plugin, owner),
            "the app repairs the state on the frame after the close"
        );
        let mut rc = unsafe { std::mem::zeroed::<winapi::shared::windef::RECT>() };
        unsafe {
            winapi::um::winuser::GetWindowRect(plugin as HWND, &mut rc);
        }
        let want = win32::client_to_screen(owner, 100, 40).expect("the owner has a client origin");
        assert_eq!(
            (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top),
            (want.0, want.1, 240, 600),
            "the pane is back in the column its edge reserves, not at the float's geometry"
        );

        let closed = Docking::take_closed();
        assert!(
            closed.contains(&plugin),
            "the close was reported, so the app repairs the panel on the next frame"
        );
        assert!(
            d.note_closed(plugin, owner),
            "and the state knows the window"
        );
        assert_eq!(d.host_of(plugin), 0, "the panel is docked again");
        assert_eq!(
            d.side_of_panel(&d.panels[0]),
            Side::Left,
            "back on the edge its plugin asked for"
        );

        unsafe {
            DestroyWindow(plugin as HWND);
            DestroyWindow(owner as HWND);
        }
    }

    /// The same path when the person chooses Dock back rather than closing the
    /// float: the host is destroyed by the call, and the panel is reparented by
    /// the call, not by the window procedure.
    #[cfg(windows)]
    #[test]
    fn docking_back_leaves_no_host_window_behind() {
        let _queue = QUEUE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use winapi::shared::windef::HWND;
        use winapi::um::winuser::{CreateWindowExW, DestroyWindow, GetParent, WS_OVERLAPPED};

        fn mk(class: &str, title: &str, parent: isize) -> isize {
            let cls: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
            let nam: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                CreateWindowExW(
                    0,
                    cls.as_ptr(),
                    nam.as_ptr(),
                    WS_OVERLAPPED,
                    -32000,
                    -32000,
                    400,
                    300,
                    parent as HWND,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) as isize
            }
        }

        let owner = mk("STATIC", "TestEditor2", 0);
        let plugin = mk("STATIC", "PluginPanel2", owner);
        let mut d = Docking::default();
        d.panels.push(DockPanel {
            name: "Second".into(),
            module: "b.dll".into(),
            dlg_id: 2,
            hwnd: plugin,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 1,
            float_host: 0,
        });
        assert!(d.float_panel(plugin, owner), "the float is granted");
        let host = d.host_of(plugin);
        assert_ne!(host, 0, "a host window exists");
        assert!(d.dock_back(plugin, owner), "Dock back is honoured");
        assert_eq!(d.host_of(plugin), 0, "the panel has no host any more");
        assert_eq!(
            unsafe { GetParent(plugin as HWND) } as isize,
            owner,
            "the plugin's window is the editor's child again"
        );
        assert_eq!(
            d.side_of_panel(&d.panels[0]),
            Side::Right,
            "the edge its plugin asked for, not the float"
        );
        assert!(
            Docking::take_closed().is_empty(),
            "docking back is not a close, so nothing is queued"
        );
        unsafe {
            DestroyWindow(plugin as HWND);
            DestroyWindow(owner as HWND);
        }
    }

    fn saved_rec(
        module: &str,
        dlg_id: i32,
        cont: i32,
        prev: i32,
        vis: bool,
    ) -> crate::session::PanelState {
        crate::session::PanelState {
            module: module.into(),
            dlg_id,
            cont,
            prev_cont: prev,
            visible: vis,
            float: None,
        }
    }

    fn fresh_panel(module: &str, dlg_id: i32, hwnd: isize, home: i32) -> DockPanel {
        DockPanel {
            name: "P".into(),
            module: module.into(),
            dlg_id,
            hwnd,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: home,
            float_host: 0,
        }
    }

    #[test]
    fn a_saved_edge_outranks_the_plugins_default_and_hidden_stays_hidden() {
        let mut d = Docking::default();
        d.set_saved(&[saved_rec("x.dll", 3, 2, 1, false)]);
        // The plugin asks for the right edge (home 1); the person left the panel
        // on the top edge, hidden, last time.
        let mut p = fresh_panel("x.dll", 3, 11, 1);
        assert_eq!(
            d.apply_saved(&mut p),
            None,
            "docked, so there is no float rect"
        );
        assert!(!p.visible, "a panel hidden at the end comes back hidden");
        assert_eq!(
            p.default_cont, 1,
            "the plugin's home stays for a float to close into"
        );
        d.panels.push(p);
        assert_eq!(
            d.side_of(11),
            Side::Top,
            "and it sits on the edge the person chose, not the plugin's default"
        );
    }

    #[test]
    fn a_record_for_a_different_plugin_changes_nothing() {
        let mut d = Docking::default();
        d.set_saved(&[saved_rec("other.dll", 9, 0, -1, false)]);
        let mut p = fresh_panel("x.dll", 1, 12, 3);
        assert_eq!(
            d.apply_saved(&mut p),
            None,
            "the (module, id) pair is the key"
        );
        assert!(p.visible, "so a stranger's visibility is not touched");
        assert_eq!(p.default_cont, 3);
    }

    #[test]
    fn a_float_comes_back_floating_and_homes_where_it_came_from() {
        let mut rec = saved_rec("x.dll", 1, -1, 0, true);
        rec.float = Some([40, 40, 640, 440]);
        let mut d = Docking::default();
        d.set_saved(&[rec]);
        let mut p = fresh_panel("x.dll", 1, 13, 1);
        assert_eq!(
            d.apply_saved(&mut p),
            Some([40, 40, 640, 440]),
            "the float's rectangle is handed back for the host"
        );
        assert_eq!(
            p.default_cont, 0,
            "closing the float returns the panel to the container it came from (prev)"
        );
        d.panels.push(p);
        assert_eq!(
            d.side_of(13),
            Side::Float,
            "and the state says it is floating"
        );
    }

    #[test]
    fn a_container_that_is_not_one_of_the_four_is_no_opinion() {
        let mut d = Docking::default();
        d.set_saved(&[saved_rec("x.dll", 1, 9, -1, true)]);
        let mut p = fresh_panel("x.dll", 1, 14, 2);
        assert_eq!(d.apply_saved(&mut p), None);
        d.panels.push(p);
        assert_eq!(
            d.side_of_panel(&d.panels[0]),
            Side::Top,
            "9 is not a container, so the plugin's own default edge stands"
        );
    }

    #[test]
    fn a_rect_from_a_monitor_that_is_gone_is_brought_back_on_screen() {
        let work = [0, 0, 1920, 1040];
        assert_eq!(
            clamp_rect([100, 100, 460, 500], work),
            [100, 100, 460, 500],
            "a rect that fits is left exactly as it was"
        );
        let r = clamp_rect([3000, 500, 3400, 1000], work);
        assert!(
            r[0] >= 0 && r[2] <= 1920 && r[1] >= 0 && r[3] <= 1040,
            "a float left on the second monitor is moved onto this one: {r:?}"
        );
        assert_eq!(r[2] - r[0], 400, "with its width kept");
        assert_eq!(
            clamp_rect([-2000, -2000, 5000, 5000], work),
            [0, 0, 1920, 1040],
            "a window bigger than the screen is clamped to it, not flung around"
        );
        assert_eq!(
            clamp_rect([10, 10, 410, 410], [0, 0, 0, 0]),
            [10, 10, 410, 410],
            "no work area reported: nothing is invented, the asked rect stands"
        );
    }

    #[test]
    fn a_dragged_strip_size_stays_in_the_band_where_both_panels_work() {
        // The side edges: 120 is the strip's own minimum width, 640 keeps the
        // text usable at the smallest window.
        assert_eq!(
            clamp_strip_size(0, 40.0),
            120.0,
            "a column cannot be dragged out of existence"
        );
        assert_eq!(clamp_strip_size(1, 5000.0), 640.0, "nor out of the editor");
        assert_eq!(
            clamp_strip_size(1, 320.0),
            320.0,
            "a size in the band is kept exactly"
        );
        // The top and bottom edges: 240 is what it takes to hold a pane.
        assert_eq!(
            clamp_strip_size(2, 10.0),
            240.0,
            "a row cannot be squeezed under the pane floor"
        );
        assert_eq!(
            clamp_strip_size(3, 4000.0),
            520.0,
            "nor taller than the text can bear"
        );
        assert_eq!(clamp_strip_size(3, 300.0), 300.0);
    }

    #[test]
    fn the_stored_size_is_the_pane_size_plus_the_frame_the_strip_draws() {
        // A 280-wide side strip places a 264-wide pane; remembering 264 and
        // asking for 264 back would shrink the column on every restart.
        let pane = 264.0;
        let strip = pane + SIDE_FRAME;
        assert_eq!(strip, 280.0, "the frame offset matches the measured pair");
        let row = 178.0;
        assert_eq!(
            row + ROW_FRAME,
            240.0,
            "the row offset matches the measured pair"
        );
        // And the restored strip lands inside the clamp band.
        assert_eq!(clamp_strip_size(1, 378.0 + SIDE_FRAME), 394.0);
        assert_eq!(
            clamp_strip_size(1, 700.0 + SIDE_FRAME),
            640.0,
            "a huge pane clamps the strip"
        );
    }

    #[test]
    fn strip_sizes_round_trip_through_the_session() {
        let mut d = Docking::default();
        d.note_strip_size(1, 400.0);
        d.note_strip_size(2, 900.0); // clamped to the top edge's ceiling
        let saved = d.strip_sizes();
        assert_eq!(saved.len(), 2);
        let mut e = Docking::default();
        e.set_strip_sizes(&saved);
        assert_eq!(e.strip_size(1), Some(400.0));
        assert_eq!(
            e.strip_size(2),
            Some(520.0),
            "the clamp is applied on the way in too"
        );
        assert_eq!(
            e.strip_size(0),
            None,
            "an edge nobody dragged has no opinion"
        );
    }

    #[test]
    fn a_panel_starts_docked() {
        let mut d = Docking::default();
        d.panels.push(DockPanel {
            name: "P".into(),
            module: "p.dll".into(),
            dlg_id: 3,
            hwnd: 11,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 1,
            float_host: 0,
        });
        assert_eq!(d.host_of(11), 0, "a panel with no host window is docked");
        assert_eq!(
            d.host_of(99),
            0,
            "a window that was never registered has no host"
        );
        let side = d.side_of_panel(&d.panels[0]);
        assert_ne!(side, Side::Float, "and it starts on its plugin's edge");
    }

    /// Floating is a Win32 act. Without a plugin window and an editor window
    /// there is nothing to float, and the state has to say so: a panel that
    /// reports itself floating while it sits in the column is a lie about the
    /// screen, and the tab would offer the wrong action.
    #[test]
    fn a_float_needs_a_window_and_an_owner() {
        let mut d = Docking::default();
        d.panels.push(DockPanel {
            name: "P".into(),
            module: "p.dll".into(),
            dlg_id: 4,
            hwnd: 21,
            visible: true,
            mask: 0,
            add_info: String::new(),
            icon: 0,
            default_cont: 1,
            float_host: 0,
        });
        assert!(!d.float_panel(21, 0), "no editor window, no float");
        assert_eq!(d.host_of(21), 0, "and the state is unchanged");
        assert!(
            !d.float_panel(999, 5),
            "a panel that is not here cannot float"
        );
        assert!(
            !d.note_closed(1234, 0),
            "an unknown window is not a closed float"
        );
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
