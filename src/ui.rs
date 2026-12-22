use crate::config::{AppConfig, load_config, save_lock_window, save_slot_rect};
use crate::gemini::{translate_wp8_rect, translate_wp8_text};
use crate::wp8_data::DialogueWatcher;
use crate::wp8_mem::GameVersion;
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    None,
    SetSlot1,
    SetSlot2,
    AdHoc, // 臨時框選即翻，不覆蓋 Slot1 / Slot2
}

struct TranslationDone {
    tag: String,
    source_jp: Option<String>,
    result: Result<String, String>,
}

pub struct TranslatorUi {
    pub cfg: AppConfig,

    select_mode: SelectMode,
    drag_start: Option<egui::Pos2>,
    drag_curr: Option<egui::Pos2>,
    pending_capture: Option<([i32; 4], String, u8)>,

    // 記憶體即時對話翻譯狀態
    auto_mem_translate: bool,
    show_raw_jp: bool,
    last_mem_poll: f64,
    last_seen_jp: String,
    last_raw_jp: String,
    last_raw_addr: Option<u32>,
    dialogue_watcher: DialogueWatcher,
    text_cache: HashMap<String, String>,

    is_loading: bool,
    display_text: String,
    history: Vec<(String, String)>, // (來源標籤, 譯文)
    history_idx: Option<usize>,
    status_msg: Option<(String, bool, f64)>,

    tx: Sender<TranslationDone>,
    rx: Receiver<TranslationDone>,
}

impl TranslatorUi {
    pub fn new(cfg: AppConfig) -> Self {
        let (tx, rx) = channel();
        Self {
            cfg,
            select_mode: SelectMode::None,
            drag_start: None,
            drag_curr: None,
            pending_capture: None,
            auto_mem_translate: false,
            show_raw_jp: true,
            last_mem_poll: 0.0,
            last_seen_jp: String::new(),
            last_raw_jp: String::new(),
            last_raw_addr: None,
            dialogue_watcher: DialogueWatcher::default(),
            text_cache: HashMap::new(),
            is_loading: false,
            display_text: String::new(),
            history: Vec::new(),
            history_idx: None,
            status_msg: None,
            tx,
            rx,
        }
    }

    pub fn is_selecting(&self) -> bool {
        self.select_mode != SelectMode::None
    }

    pub fn is_busy(&self) -> bool {
        self.is_loading || self.pending_capture.is_some()
    }

    pub fn cancel_selection(&mut self) {
        self.select_mode = SelectMode::None;
        self.drag_start = None;
        self.drag_curr = None;
    }

    pub fn start_select(&mut self, mode: SelectMode) {
        if self.is_loading {
            return;
        }
        self.select_mode = mode;
        self.drag_start = None;
        self.drag_curr = None;
    }

    pub fn trigger_slot(&mut self, ctx: &egui::Context, slot: u8) {
        let now = ctx.input(|i| i.time);
        let rect_opt = if slot == 1 {
            self.cfg.slot1_rect
        } else {
            self.cfg.slot2_rect
        };
        let tag = if slot == 1 {
            "對話框".to_string()
        } else {
            "資訊框".to_string()
        };

        if let Some(rect) = rect_opt {
            self.start_capture_translate(ctx, rect, tag);
        } else {
            self.status_msg = Some((
                format!("尚未設定{}範圍，請先按「設範圍{}」框選", tag, slot),
                false,
                now + 3.5,
            ));
        }
    }

    /// 自動掃描對話記憶體區段並翻譯最新日文對話（不依賴單一固定位址）
    pub fn trigger_mem_translate(
        &mut self,
        ctx: &egui::Context,
        ver: GameVersion,
        from_auto: bool,
    ) {
        let now = ctx.input(|i| i.time);
        match self.dialogue_watcher.poll(ver, from_auto) {
            Ok(Some(hit)) => {
                let jp = hit.text;
                if from_auto && jp == self.last_seen_jp {
                    return;
                }
                self.last_seen_jp = jp.clone();
                self.last_raw_jp = jp.clone();
                self.last_raw_addr = Some(hit.addr);

                // 命中快取直接顯示，不消耗 API 額度
                if let Some(cached) = self.text_cache.get(&jp).cloned() {
                    self.display_text = cached.clone();
                    self.push_history("記憶體對話(快取)".to_string(), cached);
                    self.status_msg = Some((
                        format!("記憶體對話翻譯完成（快取・0x{:08X}）", hit.addr),
                        true,
                        now + 2.0,
                    ));
                    return;
                }

                self.start_text_translate(ctx, jp, "記憶體對話".to_string());
            }
            Ok(None) => {
                if !from_auto {
                    self.status_msg = Some((
                        "對話記憶體區段內暫無偵測到日文（可改用 Alt+1 / Alt+Q 截圖翻譯）"
                            .to_string(),
                        false,
                        now + 3.5,
                    ));
                }
            }
            Err(e) => {
                if !from_auto {
                    self.status_msg =
                        Some((format!("讀取記憶體對話失敗：{}", e), false, now + 4.0));
                }
            }
        }
    }

    fn push_history(&mut self, tag: String, text: String) {
        self.history.push((tag, text));
        if self.history.len() > 20 {
            self.history.remove(0);
        }
        self.history_idx = Some(self.history.len() - 1);
    }

    fn start_text_translate(&mut self, ctx: &egui::Context, jp_text: String, tag: String) {
        let now = ctx.input(|i| i.time);
        if self.cfg.api_key.is_empty() {
            self.status_msg = Some((
                "尚未設定 apiKey，請編輯 config.ini 後按「重讀設定」".to_string(),
                false,
                now + 4.5,
            ));
            return;
        }
        if self.is_loading {
            return;
        }

        self.is_loading = true;
        let api_key = self.cfg.api_key.clone();
        let model = self.cfg.model.clone();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            let result = translate_wp8_text(&api_key, &model, &jp_text);
            let _ = tx.send(TranslationDone {
                tag,
                source_jp: Some(jp_text),
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn start_capture_translate(&mut self, ctx: &egui::Context, rect: [i32; 4], tag: String) {
        let now = ctx.input(|i| i.time);
        if self.cfg.api_key.is_empty() {
            self.status_msg = Some((
                "尚未設定 apiKey，請編輯 config.ini 後按「重讀設定」".to_string(),
                false,
                now + 4.5,
            ));
            return;
        }
        if self.is_loading {
            return;
        }

        self.is_loading = true;
        let api_key = self.cfg.api_key.clone();
        let model = self.cfg.model.clone();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            let result = translate_wp8_rect(&api_key, &model, rect);
            let _ = tx.send(TranslationDone {
                tag,
                source_jp: None,
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn reload_config(&mut self, now: f64) {
        let new_cfg = load_config();
        let ok = !new_cfg.api_key.is_empty();
        self.cfg = new_cfg;
        if ok {
            self.status_msg = Some((
                format!("已重新載入設定（模型：{}）", self.cfg.model),
                true,
                now + 3.0,
            ));
        } else {
            self.status_msg = Some(("config.ini 中仍未填入 apiKey".to_string(), false, now + 4.0));
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        is_open: &mut bool,
        pos: egui::Pos2,
        ver: GameVersion,
    ) -> Option<egui::Rect> {
        let now = ctx.input(|i| i.time);

        // 1. 接收背景執行緒回傳的翻譯結果
        while let Ok(done) = self.rx.try_recv() {
            self.is_loading = false;
            match done.result {
                Ok(text) => {
                    if let Some(jp) = done.source_jp {
                        if self.text_cache.len() > 200 {
                            self.text_cache.clear();
                        }
                        self.text_cache.insert(jp, text.clone());
                    }
                    self.display_text = text.clone();
                    self.push_history(done.tag.clone(), text);
                    self.status_msg = Some((format!("{}翻譯完成", done.tag), true, now + 2.5));
                }
                Err(e) => {
                    self.status_msg = Some((e, false, now + 5.0));
                }
            }
        }

        // 2. 框選結束後等待 2 幀讓半透明遮罩完全退場再截圖
        if let Some((rect, tag, wait_frames)) = self.pending_capture.take() {
            if wait_frames > 0 {
                self.pending_capture = Some((rect, tag, wait_frames - 1));
                ctx.request_repaint();
                return None;
            } else {
                self.start_capture_translate(ctx, rect, tag);
            }
        }

        // 3. 全螢幕框選模式（支援雙螢幕負座標）
        if self.is_selecting() {
            let screen_rect = ctx.screen_rect();
            let primary_rect = ctx.data(|d| {
                d.get_temp::<egui::Rect>(egui::Id::new("primary_screen_rect"))
                    .unwrap_or(screen_rect)
            });

            if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.secondary_clicked()) {
                self.cancel_selection();
                return None;
            }

            let (tip_text, stroke_color) = match self.select_mode {
                SelectMode::SetSlot1 => (
                    "拖曳框選【範圍 1：對話框】（放開自動存檔並翻譯，Esc / 右鍵取消）",
                    egui::Color32::from_rgb(0, 220, 255),
                ),
                SelectMode::SetSlot2 => (
                    "拖曳框選【範圍 2：資訊／選單框】（放開自動存檔並翻譯，Esc / 右鍵取消）",
                    egui::Color32::from_rgb(255, 190, 60),
                ),
                SelectMode::AdHoc => (
                    "拖曳框選【臨時翻譯範圍】（不覆蓋固定範圍，Esc / 右鍵取消）",
                    egui::Color32::from_rgb(100, 255, 160),
                ),
                SelectMode::None => ("", egui::Color32::WHITE),
            };

            egui::Area::new(egui::Id::new("wp8_region_selector"))
                .fixed_pos(screen_rect.min)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    let resp = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);

                    let painter = ui.painter();
                    painter.rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(70));

                    let tip_rect = egui::Rect::from_center_size(
                        egui::pos2(primary_rect.center().x, primary_rect.min.y + 38.0),
                        egui::vec2(620.0, 38.0),
                    );
                    painter.rect_filled(tip_rect, 6.0, egui::Color32::from_black_alpha(215));
                    painter.text(
                        tip_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        tip_text,
                        egui::FontId::proportional(16.0),
                        egui::Color32::from_rgb(255, 235, 130),
                    );

                    let (pressed, down, released, pointer_pos) = ui.input(|i| {
                        (
                            i.pointer.primary_pressed(),
                            i.pointer.primary_down(),
                            i.pointer.primary_released(),
                            i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()),
                        )
                    });

                    if pressed && resp.hovered() {
                        if let Some(p) = pointer_pos {
                            self.drag_start = Some(p);
                            self.drag_curr = Some(p);
                        }
                    } else if down && self.drag_start.is_some() {
                        if let Some(p) = pointer_pos {
                            self.drag_curr = Some(p);
                        }
                    }

                    if let (Some(p0), Some(p1)) = (self.drag_start, self.drag_curr) {
                        let sel_rect = egui::Rect::from_two_pos(p0, p1);
                        painter.rect_filled(
                            sel_rect,
                            0.0,
                            egui::Color32::from_rgba_unmultiplied(
                                stroke_color.r(),
                                stroke_color.g(),
                                stroke_color.b(),
                                28,
                            ),
                        );
                        painter.rect_stroke(
                            sel_rect,
                            0.0,
                            egui::Stroke::new(2.0_f32, stroke_color),
                        );

                        if released {
                            let ppp = ctx.pixels_per_point();
                            let (vx, vy) = ctx.data(|d| {
                                d.get_temp::<(i32, i32)>(egui::Id::new("virtual_screen_origin"))
                                    .unwrap_or((0, 0))
                            });
                            let x = vx + (sel_rect.min.x * ppp).round() as i32;
                            let y = vy + (sel_rect.min.y * ppp).round() as i32;
                            let w = (sel_rect.width() * ppp).round() as i32;
                            let h = (sel_rect.height() * ppp).round() as i32;

                            let mode = self.select_mode;
                            self.cancel_selection();

                            if w >= 15 && h >= 15 {
                                let px_rect = [x, y, w, h];
                                let tag = match mode {
                                    SelectMode::SetSlot1 => {
                                        self.cfg.slot1_rect = Some(px_rect);
                                        save_slot_rect(1, px_rect);
                                        "對話框".to_string()
                                    }
                                    SelectMode::SetSlot2 => {
                                        self.cfg.slot2_rect = Some(px_rect);
                                        save_slot_rect(2, px_rect);
                                        "資訊框".to_string()
                                    }
                                    _ => "臨時框選".to_string(),
                                };
                                *is_open = true;
                                self.pending_capture = Some((px_rect, tag, 2));
                                ctx.request_repaint();
                            } else {
                                self.status_msg = Some((
                                    "框選範圍過小，請重新拖曳".to_string(),
                                    false,
                                    now + 2.5,
                                ));
                            }
                        }
                    }
                });

            return Some(screen_rect);
        }

        if !*is_open {
            return None;
        }

        // 4. 開啟「自動翻對話」時每 0.35 秒輪詢一次記憶體對話緩衝
        if self.auto_mem_translate && !self.is_loading && now - self.last_mem_poll >= 0.35 {
            self.last_mem_poll = now;
            self.trigger_mem_translate(ctx, ver, true);
        }

        // 5. 翻譯助手主視窗
        let mut window_open = *is_open;
        let mut window_rect = None;
        let response = egui::Window::new(
            egui::RichText::new("WP8 2018 翻譯助手 (Alt+T 隱藏)")
                .size(15.5)
                .strong(),
        )
        .id(egui::Id::new("wp8_translator_main_window"))
        .open(&mut window_open)
        .collapsible(false)
        .resizable(true)
        .movable(!self.cfg.lock_window)
        .default_pos(pos)
        .default_width(540.0)
        .min_width(420.0)
        .show(ctx, |ui| {
            let style = ui.style_mut();
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(17.5));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(13.0));

            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);

            if self.cfg.api_key.is_empty() {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 200, 90),
                        "請先於 config.ini 填入 Gemini apiKey",
                    );
                    if ui.button("重讀設定").clicked() {
                        self.reload_config(now);
                    }
                });
                ui.separator();
            }

            // 第一排：記憶體純文字翻譯（免截圖、自動監聽）
            ui.horizontal_wrapped(|ui| {
                let mem_label = if self.is_loading {
                    "翻譯中..."
                } else {
                    "讀記憶體翻"
                };
                let btn_mem = egui::Button::new(
                    egui::RichText::new(mem_label)
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(egui::Color32::from_rgb(130, 58, 165));
                if ui
                    .add_enabled(!self.is_loading, btn_mem.min_size(egui::vec2(114.0, 30.0)))
                    .on_hover_text("直接從 WP8_2018.exe 記憶體讀取日文對話並翻譯（免截圖、低 Token）")
                    .clicked()
                {
                    self.trigger_mem_translate(ctx, ver, false);
                }

                if ui
                    .checkbox(&mut self.auto_mem_translate, "自動翻對話")
                    .on_hover_text("開啟後自動監聽 0xDC7000..0xDCF000，對話一換句即自動追蹤位址並翻譯")
                    .changed()
                {
                    self.dialogue_watcher.reset();
                    if self.auto_mem_translate {
                        self.last_seen_jp.clear();
                        self.last_mem_poll = 0.0;
                        self.status_msg = Some((
                            "已啟動自動監聽（下一句對話出現時將自動定位並翻譯）".to_string(),
                            true,
                            now + 3.0,
                        ));
                    }
                }

                ui.checkbox(&mut self.show_raw_jp, "顯示日文原文");
            });

            // 第二排：截圖翻譯觸發按鈕（適合選單、介面、馬匹說明等非對話區塊）
            ui.horizontal_wrapped(|ui| {
                let btn_s1 = egui::Button::new(
                    egui::RichText::new("截對話 (Alt+1)")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(egui::Color32::from_rgb(11, 102, 173));
                if ui
                    .add_enabled(
                        self.cfg.slot1_rect.is_some() && !self.is_loading,
                        btn_s1.min_size(egui::vec2(124.0, 28.0)),
                    )
                    .on_hover_text("重新擷取【範圍 1】並翻譯（快捷鍵 Alt+1）")
                    .clicked()
                {
                    self.trigger_slot(ctx, 1);
                }

                let btn_s2 = egui::Button::new(
                    egui::RichText::new("截畫面 (Alt+2)")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(egui::Color32::from_rgb(28, 105, 45));
                if ui
                    .add_enabled(
                        self.cfg.slot2_rect.is_some() && !self.is_loading,
                        btn_s2.min_size(egui::vec2(124.0, 28.0)),
                    )
                    .on_hover_text("重新擷取【範圍 2】並翻譯（快捷鍵 Alt+2）")
                    .clicked()
                {
                    self.trigger_slot(ctx, 2);
                }

                let btn_adhoc = egui::Button::new(
                    egui::RichText::new("臨時框選 (Alt+Q)")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(egui::Color32::from_rgb(148, 96, 24));
                if ui
                    .add_enabled(!self.is_loading, btn_adhoc.min_size(egui::vec2(134.0, 28.0)))
                    .on_hover_text("臨時拖曳框選任何區塊並翻譯，不覆蓋固定範圍（快捷鍵 Alt+Q）")
                    .clicked()
                {
                    self.start_select(SelectMode::AdHoc);
                }
            });

            // 第三排：設定固定範圍、歷史翻頁、鎖定與清除
            ui.horizontal_wrapped(|ui| {
                let s1_tip = match self.cfg.slot1_rect {
                    Some([_, _, w, h]) => format!("重設範圍 1（目前 {}×{}）", w, h),
                    None => "設定範圍 1（對話框）".to_string(),
                };
                if ui
                    .add_enabled(!self.is_loading, egui::Button::new("設範圍1"))
                    .on_hover_text(s1_tip)
                    .clicked()
                {
                    self.start_select(SelectMode::SetSlot1);
                }

                let s2_tip = match self.cfg.slot2_rect {
                    Some([_, _, w, h]) => format!("重設範圍 2（目前 {}×{}）", w, h),
                    None => "設定範圍 2（資訊／選單框）".to_string(),
                };
                if ui
                    .add_enabled(!self.is_loading, egui::Button::new("設範圍2"))
                    .on_hover_text(s2_tip)
                    .clicked()
                {
                    self.start_select(SelectMode::SetSlot2);
                }

                let hist_len = self.history.len();
                let cur_idx = self.history_idx.unwrap_or(0);
                if ui
                    .add_enabled(hist_len > 1 && cur_idx > 0, egui::Button::new("◀"))
                    .on_hover_text("上一筆譯文")
                    .clicked()
                {
                    let next = cur_idx - 1;
                    self.history_idx = Some(next);
                    self.display_text = self.history[next].1.clone();
                }
                if hist_len > 0 {
                    ui.label(
                        egui::RichText::new(format!("{}/{}", cur_idx + 1, hist_len))
                            .size(13.0)
                            .color(egui::Color32::GRAY),
                    );
                }
                if ui
                    .add_enabled(
                        hist_len > 1 && cur_idx + 1 < hist_len,
                        egui::Button::new("▶"),
                    )
                    .on_hover_text("下一筆譯文")
                    .clicked()
                {
                    let next = cur_idx + 1;
                    self.history_idx = Some(next);
                    self.display_text = self.history[next].1.clone();
                }

                let lock_txt = if self.cfg.lock_window { "已鎖定" } else { "鎖定" };
                if ui.button(lock_txt).clicked() {
                    self.cfg.lock_window = !self.cfg.lock_window;
                    save_lock_window(self.cfg.lock_window);
                }

                if ui.button("清除").clicked() {
                    self.display_text.clear();
                    self.last_raw_jp.clear();
                    self.last_raw_addr = None;
                }
            });

            // 記憶體日文原文預覽
            if self.show_raw_jp && !self.last_raw_jp.is_empty() {
                let raw_line = match self.last_raw_addr {
                    Some(addr) => format!("原文 [0x{:08X}]：{}", addr, self.last_raw_jp),
                    None => format!("原文：{}", self.last_raw_jp),
                };
                ui.label(
                    egui::RichText::new(raw_line)
                        .size(13.5)
                        .color(egui::Color32::from_rgb(170, 195, 220)),
                );
            }

            // 譯文顯示區（可捲動與滑鼠選取複製）
            egui::ScrollArea::vertical()
                .id_source("wp8_translator_scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.display_text)
                            .hint_text(
                                "1. 勾選「自動翻對話」或點「讀記憶體翻」可直接翻譯遊戲對話（免截圖）\n2. 選單／能力畫面可按 Alt+Q 臨時框選或設範圍1/2 截圖翻譯",
                            )
                            .desired_rows(6)
                            .desired_width(f32::INFINITY),
                    );
                });

            // 底部狀態列
            ui.horizontal(|ui| {
                if let Some((msg, is_ok, until)) = &self.status_msg {
                    if now < *until {
                        let color = if *is_ok {
                            egui::Color32::from_rgb(80, 220, 100)
                        } else {
                            egui::Color32::from_rgb(255, 110, 110)
                        };
                        ui.colored_label(color, egui::RichText::new(msg).size(13.5));
                        ctx.request_repaint();
                    } else {
                        self.status_msg = None;
                    }
                } else {
                    let s1 = self
                        .cfg
                        .slot1_rect
                        .map(|[_, _, w, h]| format!("範圍1:{}×{}", w, h))
                        .unwrap_or_else(|| "範圍1:未設".to_string());
                    let s2 = self
                        .cfg
                        .slot2_rect
                        .map(|[_, _, w, h]| format!("範圍2:{}×{}", w, h))
                        .unwrap_or_else(|| "範圍2:未設".to_string());
                    ui.label(
                        egui::RichText::new(format!(
                            "{} | {} | 快取:{} | {}",
                            s1,
                            s2,
                            self.text_cache.len(),
                            self.cfg.model
                        ))
                        .size(12.5)
                        .color(egui::Color32::GRAY),
                    );
                }
            });
        });

        if !window_open {
            *is_open = false;
            self.cancel_selection();
        }

        if let Some(inner) = response {
            window_rect = Some(inner.response.rect);
        }

        window_rect
    }
}
