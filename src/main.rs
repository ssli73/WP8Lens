#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod config;
mod gemini;
mod horse_ui;
mod ui;
mod wp8_breeding;
mod wp8_cycle;
mod wp8_data;
mod wp8_mem;
mod wp8_races;

use eframe::egui;
use ui::{SelectMode, TranslatorUi};

#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex};
#[cfg(target_os = "windows")]
use winapi::um::wingdi::{GetDeviceCaps, LOGPIXELSX};
#[cfg(target_os = "windows")]
use winapi::um::winuser::{
    AttachThreadInput, BringWindowToTop, GWL_EXSTYLE, GetAsyncKeyState, GetCursorPos, GetDC,
    GetForegroundWindow, GetSystemMetrics, GetWindowLongW, GetWindowThreadProcessId, IsWindow,
    ReleaseDC, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, ScreenToClient, SetForegroundWindow, SetWindowLongW, SetWindowPos,
    VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MENU, VK_RWIN, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

#[cfg(target_os = "windows")]
const ERROR_ALREADY_EXISTS: u32 = 183;
#[cfg(target_os = "windows")]
const VK_KEY_1: i32 = 0x31;
#[cfg(target_os = "windows")]
const VK_KEY_2: i32 = 0x32;
#[cfg(target_os = "windows")]
const VK_KEY_H: i32 = 0x48;
#[cfg(target_os = "windows")]
const VK_KEY_Q: i32 = 0x51;
#[cfg(target_os = "windows")]
const VK_KEY_T: i32 = 0x54;

#[cfg(target_os = "windows")]
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
#[cfg(target_os = "windows")]
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(uperiod: u32) -> u32;
    fn timeEndPeriod(uperiod: u32) -> u32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn CreateMutexW(
        lp_mutex_attributes: *mut std::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowDisplayAffinity(
        hwnd: winapi::shared::windef::HWND,
        dw_affinity: winapi::shared::minwindef::DWORD,
    ) -> winapi::shared::minwindef::BOOL;
    fn SwitchToThisWindow(
        hwnd: winapi::shared::windef::HWND,
        f_alt_tab: winapi::shared::minwindef::BOOL,
    );
}

#[cfg(target_os = "windows")]
struct SingleInstanceGuard(*mut std::ffi::c_void);

#[cfg(target_os = "windows")]
impl SingleInstanceGuard {
    fn acquire() -> Option<Self> {
        let name: Vec<u16> = "Local\\WP8_Translator_SingleInstance_Mutex"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
            if handle.is_null() {
                return Some(Self(std::ptr::null_mut()));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(target_os = "windows")]
fn get_virtual_screen_rect() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

#[cfg(target_os = "windows")]
fn get_primary_screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

#[cfg(target_os = "windows")]
fn get_system_dpi_scale() -> f32 {
    unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        if hdc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(hdc, LOGPIXELSX);
        ReleaseDC(std::ptr::null_mut(), hdc);
        if dpi > 0 {
            (dpi as f32 / 96.0).max(0.5)
        } else {
            1.0
        }
    }
}

fn setup_native_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    #[cfg(target_os = "windows")]
    {
        let win_dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
        let sys_font_dir = std::path::Path::new(&win_dir).join("Fonts");

        let font_groups: &[(&str, &[&str], bool)] = &[
            ("win_en", &["times.ttf"], true),
            ("win_cjk", &["msjh.ttc", "msyh.ttc", "mingliu.ttc"], true),
            ("win_intl", &["segoeui.ttf", "tahoma.ttf"], false),
            (
                "win_jp",
                &["YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"],
                false,
            ),
        ];

        let mut primary_idx = 0;
        for &(name, candidates, as_primary) in font_groups {
            let font_bytes = candidates
                .iter()
                .find_map(|file| std::fs::read(sys_font_dir.join(file)).ok());

            if let Some(bytes) = font_bytes {
                let mut font_data = egui::FontData::from_owned(bytes);
                if name == "win_en" {
                    font_data.tweak.scale = 1.08;
                }
                fonts.font_data.insert(name.to_owned(), font_data);

                let prop = fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default();
                if as_primary {
                    prop.insert(primary_idx, name.to_owned());
                    primary_idx += 1;
                } else {
                    prop.push(name.to_owned());
                }

                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push(name.to_owned());
            }
        }
    }

    ctx.set_fonts(fonts);
}

#[cfg(target_os = "windows")]
struct HitTestState {
    rects: Vec<egui::Rect>,
    ppp: f32,
    force_interactive: bool,
    pending_toggle: bool,
    pending_slot1: bool,
    pending_slot2: bool,
    pending_adhoc: bool,
    pending_toggle_horse: bool,
}

struct Wp8TranslatorApp {
    ui: TranslatorUi,
    horse_ui: horse_ui::HorseViewerUi,
    show_window: bool,
    prev_selecting: bool,
    window_pos: egui::Pos2,
    last_rect: Option<egui::Rect>,
    horse_pos: egui::Pos2,
    last_rect_horse: Option<egui::Rect>,
    cycle_ui: wp8_cycle::Cycle8Ui,
    show_cycle_window: bool,
    cycle_pos: egui::Pos2,
    last_rect_cycle: Option<egui::Rect>,
    last_cycle_sync_rev: u64,
    positions_dirty: bool,
    positions_initialized: bool,
    layout_wait_frames: u8,
    virtual_origin: (i32, i32),
    last_ppp: f32,

    #[cfg(target_os = "windows")]
    cached_wp8_pid: u32,
    #[cfg(target_os = "windows")]
    applied_virtual_rect: Option<(i32, i32, i32, i32)>,
    #[cfg(target_os = "windows")]
    hit_test_state: Arc<Mutex<HitTestState>>,
    #[cfg(target_os = "windows")]
    hit_test_started: bool,
    #[cfg(target_os = "windows")]
    affinity_applied: bool,
}

impl Default for Wp8TranslatorApp {
    fn default() -> Self {
        let cfg = config::load_config();
        let (vx, vy, init_ppp) = {
            #[cfg(target_os = "windows")]
            {
                let (x, y, _, _) = get_virtual_screen_rect();
                (x, y, get_system_dpi_scale())
            }
            #[cfg(not(target_os = "windows"))]
            {
                (0, 0, 1.0)
            }
        };

        let mut horse_ui = horse_ui::HorseViewerUi::new(&cfg);
        horse_ui.refresh();

        let mut cycle_ui = wp8_cycle::Cycle8Ui::default();
        let last_cycle_sync_rev = horse_ui.snapshot_rev();
        if let Some(snap) = horse_ui.snapshot() {
            cycle_ui.sync_with_snapshot(snap);
        }

        Self {
            ui: TranslatorUi::new(cfg),
            horse_ui,
            cycle_ui,
            show_window: false,
            show_cycle_window: false,
            prev_selecting: false,
            window_pos: egui::pos2(80.0, 80.0),
            last_rect: None,
            horse_pos: egui::pos2(60.0, 60.0),
            last_rect_horse: None,
            cycle_pos: egui::pos2(110.0, 90.0),
            last_rect_cycle: None,
            last_cycle_sync_rev,
            positions_dirty: false,
            positions_initialized: false,
            layout_wait_frames: 0,
            virtual_origin: (vx, vy),
            last_ppp: init_ppp,

            #[cfg(target_os = "windows")]
            cached_wp8_pid: 0,
            #[cfg(target_os = "windows")]
            applied_virtual_rect: None,
            #[cfg(target_os = "windows")]
            hit_test_state: Arc::new(Mutex::new(HitTestState {
                rects: Vec::new(),
                ppp: init_ppp,
                force_interactive: false,
                pending_toggle: false,
                pending_slot1: false,
                pending_slot2: false,
                pending_adhoc: false,
                pending_toggle_horse: false,
            })),
            #[cfg(target_os = "windows")]
            hit_test_started: false,
            #[cfg(target_os = "windows")]
            affinity_applied: false,
        }
    }
}

impl Wp8TranslatorApp {
    fn save_position(&self) {
        let ppp = self.last_ppp.max(0.5);
        let origin_x = self.virtual_origin.0 as f32 / ppp;
        let origin_y = self.virtual_origin.1 as f32 / ppp;
        let tr_pos = self.last_rect.map(|r| r.min).unwrap_or(self.window_pos);
        let horse_pos = self
            .last_rect_horse
            .map(|r| r.min)
            .unwrap_or(self.horse_pos);
        let cycle_pos = self
            .last_rect_cycle
            .map(|r| r.min)
            .unwrap_or(self.cycle_pos);
        config::save_window_positions(
            [tr_pos.x + origin_x, tr_pos.y + origin_y],
            [horse_pos.x + origin_x, horse_pos.y + origin_y],
            [cycle_pos.x + origin_x, cycle_pos.y + origin_y],
        );
    }
}

impl eframe::App for Wp8TranslatorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.positions_initialized {
            self.save_position();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && self.positions_initialized {
            self.save_position();
        }

        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let screen_rect = ctx.screen_rect();
        if is_minimized || screen_rect.width() < 100.0 || screen_rect.height() < 100.0 {
            self.ui.cancel_selection();
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }

        #[cfg(target_os = "windows")]
        let overlay_hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            _frame
                .window_handle()
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get() as usize),
                    _ => None,
                })
                .unwrap_or(0)
        };

        #[cfg(target_os = "windows")]
        let viewport_ready = {
            let ppp = ctx.pixels_per_point().max(0.5);
            let (vx, vy, vw, vh) = get_virtual_screen_rect();
            let (pw, ph) = get_primary_screen_size();
            let target_h = (vh - 1).max(100);

            if overlay_hwnd != 0 && self.applied_virtual_rect != Some((vx, vy, vw, target_h)) {
                unsafe {
                    SetWindowPos(
                        overlay_hwnd as winapi::shared::windef::HWND,
                        std::ptr::null_mut(),
                        vx,
                        vy,
                        vw,
                        target_h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                self.applied_virtual_rect = Some((vx, vy, vw, target_h));
            }

            self.virtual_origin = (vx, vy);
            self.last_ppp = ppp;

            let p_rect = egui::Rect::from_min_size(
                egui::pos2((-vx) as f32 / ppp, (-vy) as f32 / ppp),
                egui::vec2(pw as f32 / ppp, ph as f32 / ppp),
            );
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("virtual_screen_origin"), (vx, vy));
                d.insert_temp(egui::Id::new("primary_screen_rect"), p_rect);
            });

            let expected_w = vw as f32 / ppp;
            let expected_h = target_h as f32 / ppp;
            overlay_hwnd != 0
                && (screen_rect.width() - expected_w).abs() <= 4.0
                && (screen_rect.height() - expected_h).abs() <= 4.0
        };
        #[cfg(not(target_os = "windows"))]
        let viewport_ready = true;

        // 等雙螢幕畫布尺寸同步完再還原上次儲存的兩個視窗座標
        if !self.positions_initialized {
            if !viewport_ready && self.layout_wait_frames < 15 {
                self.layout_wait_frames += 1;
                ctx.request_repaint();
                return;
            }
            let ppp = self.last_ppp.max(0.5);
            let origin_x = self.virtual_origin.0 as f32 / ppp;
            let origin_y = self.virtual_origin.1 as f32 / ppp;
            let max_x = (screen_rect.width() - 80.0).max(0.0);
            let max_y = (screen_rect.height() - 80.0).max(0.0);

            let saved_tr = self.ui.cfg.window_pos.unwrap_or([80.0, 80.0]);
            self.window_pos = egui::pos2(
                (saved_tr[0] - origin_x).clamp(0.0, max_x),
                (saved_tr[1] - origin_y).clamp(0.0, max_y),
            );

            let saved_horse = self.ui.cfg.horse_window_pos.unwrap_or([60.0, 60.0]);
            self.horse_pos = egui::pos2(
                (saved_horse[0] - origin_x).clamp(0.0, max_x),
                (saved_horse[1] - origin_y).clamp(0.0, max_y),
            );
            let saved_cycle = self.ui.cfg.cycle_window_pos.unwrap_or([110.0, 90.0]);
            self.cycle_pos = egui::pos2(
                (saved_cycle[0] - origin_x).clamp(0.0, max_x),
                (saved_cycle[1] - origin_y).clamp(0.0, max_y),
            );
            self.positions_initialized = true;
        }

        // 處理全域快捷鍵（僅在前景為 WP8_2018.exe 或本工具時生效）
        #[cfg(target_os = "windows")]
        {
            let (hk_toggle, hk_s1, hk_s2, hk_adhoc, hk_horse) =
                if let Ok(mut s) = self.hit_test_state.lock() {
                    (
                        std::mem::take(&mut s.pending_toggle),
                        std::mem::take(&mut s.pending_slot1),
                        std::mem::take(&mut s.pending_slot2),
                        std::mem::take(&mut s.pending_adhoc),
                        std::mem::take(&mut s.pending_toggle_horse),
                    )
                } else {
                    (false, false, false, false, false)
                };

            if hk_toggle || hk_s1 || hk_s2 || hk_adhoc || hk_horse {
                let fg_hwnd = unsafe { GetForegroundWindow() } as usize;
                let is_allowed_fg = (overlay_hwnd != 0 && fg_hwnd == overlay_hwnd)
                    || capture::is_wp8_foreground(fg_hwnd, &mut self.cached_wp8_pid);

                if is_allowed_fg {
                    if hk_toggle {
                        self.show_window = !self.show_window;
                        if !self.show_window {
                            self.ui.cancel_selection();
                        }
                    }
                    if hk_s1 {
                        self.show_window = true;
                        self.ui.trigger_slot(ctx, 1);
                    }
                    if hk_s2 {
                        self.show_window = true;
                        self.ui.trigger_slot(ctx, 2);
                    }
                    if hk_adhoc {
                        self.show_window = true;
                        self.ui.start_select(SelectMode::AdHoc);
                    }
                    if hk_horse {
                        self.horse_ui.refresh();
                    }
                }
            }
        }

        let mut interactive_rects = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::TRANSPARENT))
            .show(ctx, |_ui| {
                // 1. 翻譯助手視窗與全螢幕框選遮罩
                if let Some(rect) = self.ui.show(
                    ctx,
                    &mut self.show_window,
                    self.window_pos,
                    self.horse_ui.version(),
                ) {
                    if !self.ui.is_selecting() && rect.width() > 20.0 && rect.height() > 20.0 {
                        if let Some(prev) = self.last_rect {
                            if (rect.min - prev.min).length_sq() > 0.25 {
                                self.positions_dirty = true;
                            }
                        }
                        self.last_rect = Some(rect);
                        self.window_pos = rect.min;
                    }
                    interactive_rects.push(rect);
                }

                // 2. 常駐記憶體看馬器視窗（框選翻譯範圍時暫時隱藏，避免擋住畫面）
                if !self.ui.is_selecting() {
                    let cycle_sire_tags = self
                        .horse_ui
                        .snapshot()
                        .map(|snap| self.cycle_ui.cycle_sire_tags(snap))
                        .unwrap_or_default();

                    if let Some(rect) = self.horse_ui.show(
                        ctx,
                        &mut self.show_window,
                        &mut self.show_cycle_window,
                        &cycle_sire_tags,
                        self.ui.cfg.lock_window,
                        self.horse_pos,
                    ) {
                        if rect.width() > 20.0 && rect.height() > 20.0 {
                            if let Some(prev) = self.last_rect_horse {
                                if (rect.min - prev.min).length_sq() > 0.25 {
                                    self.positions_dirty = true;
                                }
                            }
                            self.last_rect_horse = Some(rect);
                            self.horse_pos = rect.min;
                        }
                        interactive_rects.push(rect);
                    }

                    // 只要看馬器重新讀取記憶體，就自動同步預備種公馬轉正狀態
                    let cur_rev = self.horse_ui.snapshot_rev();
                    if cur_rev != self.last_cycle_sync_rev {
                        self.last_cycle_sync_rev = cur_rev;
                        if let Some(snap) = self.horse_ui.snapshot() {
                            self.cycle_ui.sync_with_snapshot(snap);
                        }
                    }

                    // 3. 八系循環獨立規劃視窗
                    if let Some(rect) = self.cycle_ui.show(
                        ctx,
                        &mut self.show_cycle_window,
                        self.horse_ui.snapshot(),
                        self.ui.cfg.lock_window,
                        self.cycle_pos,
                    ) {
                        if rect.width() > 20.0 && rect.height() > 20.0 {
                            if let Some(prev) = self.last_rect_cycle {
                                if (rect.min - prev.min).length_sq() > 0.25 {
                                    self.positions_dirty = true;
                                }
                            }
                            self.last_rect_cycle = Some(rect);
                            self.cycle_pos = rect.min;
                        }
                        interactive_rects.push(rect);
                    }
                }
            });

        if self.positions_dirty && !ctx.is_using_pointer() {
            self.save_position();
            self.positions_dirty = false;
        }

        let is_selecting = self.ui.is_selecting();
        let selecting_just_started = is_selecting && !self.prev_selecting;
        self.prev_selecting = is_selecting;

        let force_interactive =
            is_selecting || ctx.is_using_pointer() || ctx.memory(|mem| mem.any_popup_open());

        #[cfg(target_os = "windows")]
        {
            if let Ok(mut s) = self.hit_test_state.lock() {
                s.rects = interactive_rects;
                s.ppp = ctx.pixels_per_point();
                s.force_interactive = force_interactive;
            }

            if overlay_hwnd != 0 {
                let hwnd = overlay_hwnd as winapi::shared::windef::HWND;

                if !self.affinity_applied {
                    unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
                    self.affinity_applied = true;
                }

                if selecting_just_started || force_interactive {
                    let currently_ct = unsafe {
                        (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT as i32) != 0
                    };
                    if currently_ct {
                        set_click_through(hwnd, false, true);
                    }
                }
                if selecting_just_started {
                    focus_overlay_window(hwnd);
                }

                if !self.hit_test_started {
                    self.hit_test_started = true;
                    let shared = Arc::clone(&self.hit_test_state);
                    let ctx_clone = ctx.clone();
                    std::thread::spawn(move || {
                        run_hit_test_loop(overlay_hwnd, shared, ctx_clone);
                    });
                }
            }
        }

        let repaint_ms = if force_interactive || self.ui.is_busy() {
            16
        } else {
            50
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(repaint_ms));
    }
}

#[cfg(target_os = "windows")]
fn focus_overlay_window(hwnd: winapi::shared::windef::HWND) {
    unsafe {
        let fg_hwnd = GetForegroundWindow();
        if fg_hwnd == hwnd {
            return;
        }
        SwitchToThisWindow(hwnd, 1);
        if GetForegroundWindow() == hwnd {
            return;
        }

        let fg_tid = if !fg_hwnd.is_null() {
            GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

#[cfg(target_os = "windows")]
fn set_click_through(hwnd: winapi::shared::windef::HWND, click_through: bool, sync: bool) {
    unsafe {
        let mut ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if click_through {
            ex_style |= (WS_EX_TRANSPARENT | WS_EX_LAYERED) as i32;
        } else {
            ex_style &= !(WS_EX_TRANSPARENT as i32);
            ex_style |= WS_EX_LAYERED as i32;
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style);

        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        if !sync {
            flags |= SWP_ASYNCWINDOWPOS;
        }
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, flags);
    }
}

#[cfg(target_os = "windows")]
fn run_hit_test_loop(hwnd_addr: usize, shared: Arc<Mutex<HitTestState>>, ctx: egui::Context) {
    let hwnd = hwnd_addr as winapi::shared::windef::HWND;
    let mut prev_lmb_down = false;
    let mut dragging_overlay = false;
    let mut prev_t = false;
    let mut prev_1 = false;
    let mut prev_2 = false;
    let mut prev_q = false;
    let mut prev_h = false;
    let mut last_trigger: Option<std::time::Instant> = None;

    unsafe { timeBeginPeriod(1) };

    loop {
        unsafe {
            if IsWindow(hwnd) == 0 {
                break;
            }

            let lmb_down = (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0;
            if !lmb_down {
                dragging_overlay = false;
            }

            let alt_down = (GetAsyncKeyState(VK_MENU) as u16 & 0x8000) != 0;
            let other_mod = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_LWIN) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_RWIN) as u16 & 0x8000) != 0;
            let alt_only = alt_down && !other_mod;

            let t_down = (GetAsyncKeyState(VK_KEY_T) as u16 & 0x8000) != 0;
            let k1_down = (GetAsyncKeyState(VK_KEY_1) as u16 & 0x8000) != 0;
            let k2_down = (GetAsyncKeyState(VK_KEY_2) as u16 & 0x8000) != 0;
            let q_down = (GetAsyncKeyState(VK_KEY_Q) as u16 & 0x8000) != 0;
            let h_down = (GetAsyncKeyState(VK_KEY_H) as u16 & 0x8000) != 0;

            let now = std::time::Instant::now();
            let cooled = last_trigger.map_or(true, |t| {
                now.duration_since(t) >= std::time::Duration::from_millis(220)
            });

            if alt_only && cooled {
                let mut fired = false;
                if let Ok(mut s) = shared.lock() {
                    if t_down && !prev_t {
                        s.pending_toggle = true;
                        fired = true;
                    } else if k1_down && !prev_1 {
                        s.pending_slot1 = true;
                        fired = true;
                    } else if k2_down && !prev_2 {
                        s.pending_slot2 = true;
                        fired = true;
                    } else if q_down && !prev_q {
                        s.pending_adhoc = true;
                        fired = true;
                    } else if h_down && !prev_h {
                        s.pending_toggle_horse = true;
                        fired = true;
                    }
                }
                if fired {
                    last_trigger = Some(now);
                    ctx.request_repaint();
                }
            }

            prev_t = t_down;
            prev_1 = k1_down;
            prev_2 = k2_down;
            prev_q = q_down;
            prev_h = h_down;

            let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
            let (pointer_in_overlay, force_interactive) = if GetCursorPos(&mut pt) != 0 {
                ScreenToClient(hwnd, &mut pt);
                if let Ok(s) = shared.lock() {
                    let ppp = s.ppp.max(0.5);
                    let mouse_pos = egui::pos2(pt.x as f32 / ppp, pt.y as f32 / ppp);
                    let in_rect = s.rects.iter().any(|r| r.expand(10.0).contains(mouse_pos));
                    (in_rect, s.force_interactive)
                } else {
                    (false, false)
                }
            } else {
                (false, false)
            };

            if lmb_down && !prev_lmb_down && (pointer_in_overlay || force_interactive) {
                dragging_overlay = true;
            }
            prev_lmb_down = lmb_down;

            let should_click_through =
                !(pointer_in_overlay || force_interactive || dragging_overlay);
            let currently_ct = (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT as i32) != 0;

            if currently_ct != should_click_through {
                set_click_through(hwnd, should_click_through, false);
                if !should_click_through {
                    ctx.request_repaint();
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }

    unsafe { timeEndPeriod(1) };
}

fn load_app_icon() -> egui::IconData {
    let icon_bytes = include_bytes!("../assets/favicon.ico");
    let image = image::load_from_memory(icon_bytes)
        .expect("無法載入 favicon.ico")
        .into_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

fn main() -> Result<(), eframe::Error> {
    #[cfg(target_os = "windows")]
    let _single_instance = match SingleInstanceGuard::acquire() {
        Some(g) => g,
        None => return Ok(()),
    };

    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let _ = std::env::set_current_dir(exe_dir);
        }
    }

    let (init_x, init_y, init_w, init_h) = {
        #[cfg(target_os = "windows")]
        {
            let (vx, vy, vw, vh) = get_virtual_screen_rect();
            let scale = get_system_dpi_scale();
            (
                vx as f32 / scale,
                vy as f32 / scale,
                vw as f32 / scale,
                (vh - 1).max(100) as f32 / scale,
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            (0.0, 0.0, 1920.0, 1079.0)
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_window_level(egui::WindowLevel::Normal)
            .with_inner_size(egui::vec2(init_w, init_h))
            .with_position(egui::pos2(init_x, init_y))
            .with_active(true)
            .with_icon(load_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "WP8Lens Overlay",
        options,
        Box::new(|cc| {
            setup_native_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Box::new(Wp8TranslatorApp::default())
        }),
    )
}
