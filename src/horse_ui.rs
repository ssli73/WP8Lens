use crate::config::{AppConfig, save_horse_filters};
use crate::wp8_breeding::{
    BreedingResult, cycle_shunrai_state, cycle_shunran_state, diff_horse_raw_bits, get_assume_player_extreme, get_shunrai_state,
    get_shunran_state, is_marked_extreme, set_assume_player_extreme, simulate_for_horse, toggle_marked_extreme,
};
use crate::wp8_data::{
    DominanceStats, HorseCategory, HorseRow, Wp8Snapshot, area_label_zh, area_short_zh, farm_short_label, farm_sort_rank,
    growth_power_zh, growth_type_zh, inherit_attr_label, read_wp8_snapshot, running_style_zh, sub_grade, temperament_zh,
    turf_label_zh, write_child_horse_lifespan, write_race_horse_status,
};
use crate::wp8_mem::GameVersion;
use crate::wp8_races::{
    DREAM_MATCH_CATEGORIES, HorseWinEstimate, RaceCpuPool, SERIES_LIST, SUMMIT_EUROPE, SUMMIT_USA, SeriesGroup,
    build_race_cpu_pool, dream_match_race_spec, estimate_horse_win_rate, matches_dream_match, matches_race, matches_series,
    series_host_area,
};
use eframe::egui;
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Speed,
    Stamina,
    SubTotal,
    Age,
    Lifespan,
    Area,
    Farm,
    SubLine,
    ParentLine,
    MareLine,
    InheritAttr,
    DreamMatch,
    TripleCrown,
    StudFee,
    WinRate,
}

impl SortKey {
    const ALL: [Self; 15] = [
        Self::Speed,
        Self::Stamina,
        Self::SubTotal,
        Self::Age,
        Self::Lifespan,
        Self::Area,
        Self::Farm,
        Self::SubLine,
        Self::ParentLine,
        Self::MareLine,
        Self::InheritAttr,
        Self::DreamMatch,
        Self::TripleCrown,
        Self::StudFee,
        Self::WinRate,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Speed => "速度 SP",
            Self::Stamina => "耐力 ST",
            Self::SubTotal => "副參總和",
            Self::Age => "年齡",
            Self::Lifespan => "壽命",
            Self::Area => "地區",
            Self::Farm => "牧場",
            Self::SubLine => "子系統",
            Self::ParentLine => "父系統",
            Self::MareLine => "牝系",
            Self::InheritAttr => "繼承特性",
            Self::DreamMatch => "DM",
            Self::TripleCrown => "三冠",
            Self::StudFee => "配種額",
            Self::WinRate => "預估勝率",
        }
    }
}

fn cmp_non_empty_str(a: &str, b: &str, desc: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater, // 空白資料固定排在最下方
        (false, true) => Ordering::Less,
        (false, false) => {
            let ord = a.cmp(b);
            if desc { ord.reverse() } else { ord }
        }
    }
}

fn cmp_horse_by_key(
    a: &HorseRow,
    b: &HorseRow,
    key: SortKey,
    desc: bool,
    win_map: &HashMap<(HorseCategory, u32), HorseWinEstimate>,
) -> Ordering {
    match key {
        SortKey::SubLine => cmp_non_empty_str(&a.family_line_name, &b.family_line_name, desc),
        SortKey::ParentLine => cmp_non_empty_str(&a.parent_line_name, &b.parent_line_name, desc),
        SortKey::MareLine => cmp_non_empty_str(&a.mare_line_name, &b.mare_line_name, desc),
        _ => {
            let inherit_rank = |v: u8| match v {
                1 => 2u8, // SP
                2 => 1u8, // ST
                _ => 0u8, // X
            };
            let win_bps = |h: &HorseRow| -> u32 {
                win_map
                    .get(&(h.category, h.id))
                    .map(|w| (w.win_rate * 1000.0).round() as u32)
                    .unwrap_or(0)
            };
            let ord = match key {
                SortKey::Speed => a.abl.speed.cmp(&b.abl.speed),
                SortKey::Stamina => a.abl.stamina.cmp(&b.abl.stamina),
                SortKey::SubTotal => a.abl.sub_total().cmp(&b.abl.sub_total()),
                SortKey::Age => a.age.cmp(&b.age),
                SortKey::Lifespan => a.lifespan.cmp(&b.lifespan),
                SortKey::Area => (2usize.saturating_sub(a.area)).cmp(&(2usize.saturating_sub(b.area))),
                SortKey::Farm => (4u8.saturating_sub(farm_sort_rank(a.abl.bokuzyou)))
                    .cmp(&(4u8.saturating_sub(farm_sort_rank(b.abl.bokuzyou)))),
                SortKey::InheritAttr => inherit_rank(a.inherit_attr).cmp(&inherit_rank(b.inherit_attr)),
                SortKey::DreamMatch => a.is_dmatch_winner.cmp(&b.is_dmatch_winner),
                SortKey::TripleCrown => a.is_triple_crown.cmp(&b.is_triple_crown),
                SortKey::StudFee => a.stud_fee.cmp(&b.stud_fee),
                SortKey::WinRate => win_bps(a).cmp(&win_bps(b)),
                SortKey::SubLine | SortKey::ParentLine | SortKey::MareLine => Ordering::Equal,
            };
            if desc { ord.reverse() } else { ord }
        }
    }
}

/// 固定寬高且防溢出的單列儲存格，確保 show_rows 虛擬捲動時表頭與內容像素級對齊
fn fixed_cell(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut child = ui.child_ui(rect, egui::Layout::left_to_right(egui::Align::Center));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.style_mut().wrap = Some(false);
    add(&mut child);
}

/// 取得視窗目前所在螢幕的可用工作區高度（自動排除 Windows 工作列，並相容不同解析度雙螢幕）
fn current_monitor_work_height(ctx: &egui::Context, win_pos: egui::Pos2) -> f32 {
    let screen_h = ctx.screen_rect().height();
    #[cfg(target_os = "windows")]
    {
        let ppp = ctx.pixels_per_point().max(0.5);
        let (vx, vy) = ctx.data(|d| {
            d.get_temp::<(i32, i32)>(egui::Id::new("virtual_screen_origin"))
                .unwrap_or((0, 0))
        });
        let pt = winapi::shared::windef::POINT {
            x: vx + (win_pos.x * ppp).round() as i32,
            y: vy + (win_pos.y * ppp).round() as i32,
        };
        unsafe {
            let hmon = winapi::um::winuser::MonitorFromPoint(pt, winapi::um::winuser::MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let mut mi: winapi::um::winuser::MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<winapi::um::winuser::MONITORINFO>() as u32;
                if winapi::um::winuser::GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let work_h = (mi.rcWork.bottom - mi.rcWork.top) as f32 / ppp;
                    if work_h > 200.0 {
                        return work_h.min(screen_h);
                    }
                }
            }
        }
    }
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("primary_screen_rect")))
        .map(|r| r.height())
        .unwrap_or(screen_h)
        .min(screen_h)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BreedingSortKey {
    Overall,
    Explosion,
    Risk,
    PartnerSp,
    PartnerSt,
    PartnerSub,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RaceFilterMode {
    None,
    Series,
    Summit,
    DreamMatch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SummitRegion {
    Europe,
    Usa,
}

pub struct HorseViewerUi {
    version: GameVersion,
    category: HorseCategory,
    only_player: bool,
    only_current_char: bool,
    hide_retired: bool,
    only_has_factor: bool,
    only_special_tag: bool,
    only_meihin: bool,
    only_cycle8: bool,

    // 各分頁年齡與地區勾選篩選
    filter_race_age2: bool,
    filter_race_age3: bool,
    filter_race_age_old: bool,
    filter_child_age0: bool,
    filter_child_age1: bool,
    filter_area_jp: bool,
    filter_area_us: bool,
    filter_area_eu: bool,

    // 搜尋與 1～3 欄依序排序
    search: String,
    sort_key_1: SortKey,
    sort_desc_1: bool,
    sort_key_2: Option<SortKey>,
    sort_desc_2: bool,
    sort_key_3: Option<SortKey>,
    sort_desc_3: bool,

    selected_id: Option<(HorseCategory, u32)>,
    dominance_base: Option<u32>,
    dominance_target: Option<u32>,
    dominance_depth: u32,
    dominance_cache: Option<DominanceStats>,
    snapshot: Option<Wp8Snapshot>,
    status: String,
    copy_feedback: Option<(String, f64)>,
    snapshot_rev: u64,

    // 重要比賽篩選狀態（3冠・シリーズ一覧 / 世界頂上決戦）
    race_filter_mode: RaceFilterMode,
    series_group: SeriesGroup,
    selected_series_idx: usize,
    selected_series_race_idx: Option<usize>,
    summit_region: SummitRegion,
    selected_summit_race_idx: usize,
    filter_race_gender: bool,
    filter_race_age: bool,
    filter_cpu_same_region: bool,
    selected_dm_idx: usize,
    selected_dm_dist: Option<u32>,
    dm_exclude_won: bool,
    dm_exclude_gelding: bool,
    dm_only_default_courses: bool,
    dm_allow_dist_margin: bool,
    win_pool_cache_key: Option<(u64, u8, usize, Option<usize>, u8, usize, usize, Option<u32>, bool, bool, bool)>,
    win_pool_cache: Vec<RaceCpuPool>,

    // 配種模擬（一對多全場爆發力排行）
    breeding_base: Option<HorseRow>,
    breeding_results: Vec<BreedingResult>,
    breeding_selected_partner: Option<u32>,
    breeding_only_player: bool,
    breeding_hide_retired: bool,
    breeding_outbreed_only: bool,
    breeding_low_risk_only: bool,
    breeding_area_filter: Option<usize>,
    breeding_search: String,
    breeding_sort: BreedingSortKey,
    probe_ref_horse: Option<HorseRow>,
}

impl Default for HorseViewerUi {
    fn default() -> Self {
        Self {
            version: GameVersion::V105,
            category: HorseCategory::Race,
            only_player: true,
            only_current_char: false,
            hide_retired: true,
            only_has_factor: false,
            only_special_tag: false,
            only_meihin: false,
            only_cycle8: false,
            filter_race_age2: true,
            filter_race_age3: true,
            filter_race_age_old: true,
            filter_child_age0: true,
            filter_child_age1: true,
            filter_area_jp: true,
            filter_area_us: true,
            filter_area_eu: true,
            search: String::new(),
            sort_key_1: SortKey::Speed,
            sort_desc_1: true,
            sort_key_2: None,
            sort_desc_2: true,
            sort_key_3: None,
            sort_desc_3: true,
            selected_id: None,
            dominance_base: None,
            dominance_target: None,
            dominance_depth: 0,
            dominance_cache: None,
            snapshot: None,
            status: "按「讀取記憶體」同步遊戲內馬匹資料".to_string(),
            copy_feedback: None,
            snapshot_rev: 0,
            race_filter_mode: RaceFilterMode::None,
            series_group: SeriesGroup::Japan,
            selected_series_idx: 0,
            selected_series_race_idx: None,
            summit_region: SummitRegion::Europe,
            selected_summit_race_idx: 0,
            filter_race_gender: true,
            filter_race_age: true,
            filter_cpu_same_region: true,
            selected_dm_idx: 0,
            selected_dm_dist: None,
            dm_exclude_won: true,
            dm_exclude_gelding: true,
            dm_only_default_courses: false,
            dm_allow_dist_margin: false,
            win_pool_cache_key: None,
            win_pool_cache: Vec::new(),
            breeding_base: None,
            breeding_results: Vec::new(),
            breeding_selected_partner: None,
            breeding_only_player: false,
            breeding_hide_retired: true,
            breeding_outbreed_only: false,
            breeding_low_risk_only: false,
            breeding_area_filter: None,
            breeding_search: String::new(),
            breeding_sort: BreedingSortKey::Overall,
            probe_ref_horse: None,
        }
    }
}

impl HorseViewerUi {
    fn show_window_contents(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        show_translator: &mut bool,
        show_cycle: &mut bool,
        cycle_sire_tags: &HashMap<u32, String>,
        now: f64,
    ) {
        // 放大看馬器整體字體，提升高解析度螢幕閱讀舒適度
        let style = ui.style_mut();
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.5));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(15.5));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, egui::FontId::monospace(15.5));

        // 第一排：版本選擇、讀取按鈕、馬匹分頁、重要比賽選項與翻譯助手開關
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_source("wp8_ver_combo")
                .selected_text(self.version.label())
                .show_ui(ui, |ui| {
                    for v in GameVersion::ALL {
                        ui.selectable_value(&mut self.version, v, v.label());
                    }
                });

            let btn_reload = egui::Button::new(egui::RichText::new("讀取記憶體").color(egui::Color32::WHITE).strong())
                .fill(egui::Color32::from_rgb(11, 102, 173));
            if ui.add(btn_reload).clicked() {
                self.refresh();
            }

            ui.separator();
            let mut tab_clicked = false;
            tab_clicked |= ui
                .selectable_value(&mut self.category, HorseCategory::Race, "現役馬")
                .clicked();
            tab_clicked |= ui
                .selectable_value(&mut self.category, HorseCategory::Child, "幼駒")
                .clicked();
            tab_clicked |= ui
                .selectable_value(&mut self.category, HorseCategory::Sire, "種公馬")
                .clicked();
            tab_clicked |= ui
                .selectable_value(&mut self.category, HorseCategory::Dam, "繁殖母馬")
                .clicked();
            if tab_clicked {
                self.close_breeding_sim();
            }

            ui.separator();
            let series_active = self.breeding_base.is_none() && self.race_filter_mode == RaceFilterMode::Series;
            let btn_series = egui::Button::new(egui::RichText::new("3冠・シリーズ一覧").color(egui::Color32::WHITE).strong())
                .fill(if series_active {
                    egui::Color32::from_rgb(185, 115, 20)
                } else {
                    egui::Color32::from_rgb(70, 70, 78)
                });
            if ui
                .add(btn_series)
                .on_hover_text("依 3冠與各系列賽道篩選符合距離適性(±200m)與場地的馬匹")
                .clicked()
            {
                self.close_breeding_sim();
                self.race_filter_mode = if series_active {
                    RaceFilterMode::None
                } else {
                    RaceFilterMode::Series
                };
            }

            let summit_active = self.breeding_base.is_none() && self.race_filter_mode == RaceFilterMode::Summit;
            let btn_summit = egui::Button::new(egui::RichText::new("世界頂上決戦").color(egui::Color32::WHITE).strong()).fill(
                if summit_active {
                    egui::Color32::from_rgb(125, 65, 175)
                } else {
                    egui::Color32::from_rgb(70, 70, 78)
                },
            );
            if ui
                .add(btn_summit)
                .on_hover_text("依世界頂上決戦（欧州／米国）各戰篩選符合距離適性(±200m)與場地的馬匹")
                .clicked()
            {
                self.close_breeding_sim();
                self.race_filter_mode = if summit_active {
                    RaceFilterMode::None
                } else {
                    RaceFilterMode::Summit
                };
            }

            let dm_active = self.breeding_base.is_none() && self.race_filter_mode == RaceFilterMode::DreamMatch;
            let btn_dm =
                egui::Button::new(egui::RichText::new("Dream Match").color(egui::Color32::WHITE).strong()).fill(if dm_active {
                    egui::Color32::from_rgb(195, 70, 95)
                } else {
                    egui::Color32::from_rgb(70, 70, 78)
                });
            if ui
                .add(btn_dm)
                .on_hover_text("依 Dream Match 5 個場地篩選適跑馬匹，並預設排除已奪 DM 冠馬（刷配種爆發力 +3）")
                .clicked()
            {
                self.close_breeding_sim();
                self.race_filter_mode = if dm_active {
                    RaceFilterMode::None
                } else {
                    RaceFilterMode::DreamMatch
                };
            }

            let btn_cycle = egui::Button::new(
                egui::RichText::new(if *show_cycle { "8系循環：開" } else { "8系循環" })
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(if *show_cycle {
                egui::Color32::from_rgb(20, 145, 130)
            } else {
                egui::Color32::from_rgb(70, 70, 78)
            });
            if ui.add(btn_cycle).on_hover_text("開啟／隱藏 8 系循環獨立規劃視窗").clicked() {
                *show_cycle = !*show_cycle;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (tr_label, tr_bg) = if *show_translator {
                    ("翻譯助手：開 (Alt+T)", egui::Color32::from_rgb(28, 125, 65))
                } else {
                    ("翻譯助手 (Alt+T)", egui::Color32::from_rgb(75, 85, 110))
                };
                let btn_tr = egui::Button::new(egui::RichText::new(tr_label).color(egui::Color32::WHITE).strong()).fill(tr_bg);
                if ui.add(btn_tr).clicked() {
                    *show_translator = !*show_translator;
                }
            });
        });

        // 若已進入「配種模擬」檢視，直接顯示配種排行榜面板
        if self.breeding_base.is_some() {
            ui.separator();
            self.show_breeding_panel(ui);
            return;
        }

        // 第二排：基本篩選、年齡與地區篩選、搜尋
        ui.horizontal_wrapped(|ui| {
            let mut filter_changed = false;
            filter_changed |= ui.checkbox(&mut self.only_player, "只看自家馬").changed();
            filter_changed |= ui.checkbox(&mut self.only_current_char, "只看畫面中馬匹").changed();
            filter_changed |= ui.checkbox(&mut self.hide_retired, "隱藏引退").changed();
            if filter_changed {
                save_horse_filters(self.only_player, self.only_current_char, self.hide_retired);
            }

            if matches!(self.category, HorseCategory::Sire | HorseCategory::Dam) {
                ui.checkbox(&mut self.only_has_factor, "有因子");
            }
            ui.checkbox(&mut self.only_special_tag, "稻妻/疾風");
            ui.checkbox(&mut self.only_meihin, "名牝系");
            if self.category == HorseCategory::Sire {
                ui.checkbox(&mut self.only_cycle8, "8系循環")
                    .on_hover_text("只看 8 系循環設定的一代、二代種公馬（若公馬在他牧場，請取消勾選「只看自家馬」）");
            }

            ui.separator();
            match self.category {
                HorseCategory::Race => {
                    ui.label(
                        egui::RichText::new("年齡：")
                            .color(egui::Color32::from_rgb(255, 220, 130))
                            .strong(),
                    );
                    ui.checkbox(&mut self.filter_race_age2, "2");
                    ui.checkbox(&mut self.filter_race_age3, "3");
                    ui.checkbox(&mut self.filter_race_age_old, "古馬");
                    ui.separator();
                }
                HorseCategory::Child => {
                    ui.label(
                        egui::RichText::new("年齡：")
                            .color(egui::Color32::from_rgb(255, 220, 130))
                            .strong(),
                    );
                    ui.checkbox(&mut self.filter_child_age0, "0");
                    ui.checkbox(&mut self.filter_child_age1, "1");
                    ui.separator();
                }
                HorseCategory::Sire | HorseCategory::Dam => {}
            }

            ui.label(
                egui::RichText::new("地區：")
                    .color(egui::Color32::from_rgb(130, 215, 255))
                    .strong(),
            );
            ui.checkbox(&mut self.filter_area_jp, "日");
            ui.checkbox(&mut self.filter_area_us, "美");
            ui.checkbox(&mut self.filter_area_eu, "歐");

            ui.separator();
            ui.label("搜尋：");
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("馬名 / 父母 / 子父系統 / 牝系")
                    .desired_width(190.0),
            );
        });

        // 第三排：多欄位依序排序（1～3 個欄位，各自可切換升冪／降冪）
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("排序 1：")
                    .color(egui::Color32::from_rgb(255, 220, 130))
                    .strong(),
            );
            egui::ComboBox::from_id_source("wp8_sort_combo_1")
                .width(108.0)
                .selected_text(self.sort_key_1.label())
                .show_ui(ui, |ui| {
                    for k in SortKey::ALL {
                        ui.selectable_value(&mut self.sort_key_1, k, k.label());
                    }
                });
            if ui
                .button(if self.sort_desc_1 { "▼" } else { "▲" })
                .on_hover_text(if self.sort_desc_1 {
                    "第 1 排序：目前降冪，點擊改升冪"
                } else {
                    "第 1 排序：目前升冪，點擊改降冪"
                })
                .clicked()
            {
                self.sort_desc_1 = !self.sort_desc_1;
            }

            ui.label("→");
            ui.label(
                egui::RichText::new("排序 2：")
                    .color(egui::Color32::from_rgb(160, 220, 255))
                    .strong(),
            );
            let s2_text = self.sort_key_2.map(SortKey::label).unwrap_or("（無）");
            let prev_s2 = self.sort_key_2;
            egui::ComboBox::from_id_source("wp8_sort_combo_2")
                .width(108.0)
                .selected_text(s2_text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort_key_2, None, "（無）");
                    for k in SortKey::ALL {
                        ui.selectable_value(&mut self.sort_key_2, Some(k), k.label());
                    }
                });
            if self.sort_key_2.is_none() && prev_s2.is_some() {
                self.sort_key_3 = None;
            }
            if self.sort_key_2.is_some() {
                if ui
                    .button(if self.sort_desc_2 { "▼" } else { "▲" })
                    .on_hover_text(if self.sort_desc_2 {
                        "第 2 排序：目前降冪，點擊改升冪"
                    } else {
                        "第 2 排序：目前升冪，點擊改降冪"
                    })
                    .clicked()
                {
                    self.sort_desc_2 = !self.sort_desc_2;
                }

                ui.label("→");
                ui.label(
                    egui::RichText::new("排序 3：")
                        .color(egui::Color32::from_rgb(175, 235, 175))
                        .strong(),
                );
                let s3_text = self.sort_key_3.map(SortKey::label).unwrap_or("（無）");
                egui::ComboBox::from_id_source("wp8_sort_combo_3")
                    .width(108.0)
                    .selected_text(s3_text)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort_key_3, None, "（無）");
                        for k in SortKey::ALL {
                            ui.selectable_value(&mut self.sort_key_3, Some(k), k.label());
                        }
                    });
                if self.sort_key_3.is_some()
                    && ui
                        .button(if self.sort_desc_3 { "▼" } else { "▲" })
                        .on_hover_text(if self.sort_desc_3 {
                            "第 3 排序：目前降冪，點擊改升冪"
                        } else {
                            "第 3 排序：目前升冪，點擊改降冪"
                        })
                        .clicked()
                {
                    self.sort_desc_3 = !self.sort_desc_3;
                }

                if ui.button("重設排序").clicked() {
                    self.sort_key_1 = SortKey::Speed;
                    self.sort_desc_1 = true;
                    self.sort_key_2 = None;
                    self.sort_desc_2 = true;
                    self.sort_key_3 = None;
                    self.sort_desc_3 = true;
                }
            }
        });

        // 重要比賽篩選面板（點擊「3冠・シリーズ一覧」或「世界頂上決戦」時展開）
        match self.race_filter_mode {
            RaceFilterMode::Series => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(45, 38, 22, 160))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("3冠・シリーズ一覧：")
                                    .color(egui::Color32::from_rgb(255, 215, 110))
                                    .strong(),
                            );
                            for g in SeriesGroup::ALL {
                                if ui.selectable_label(self.series_group == g, g.label()).clicked() {
                                    self.series_group = g;
                                    if let Some(first_idx) = SERIES_LIST.iter().position(|s| s.group == g) {
                                        self.selected_series_idx = first_idx;
                                        self.selected_series_race_idx = None;
                                    }
                                }
                            }
                            ui.separator();
                            ui.checkbox(&mut self.filter_race_gender, "套用性別限定");
                            ui.checkbox(&mut self.filter_race_age, "套用年齡限定")
                                .on_hover_text("僅套用於現役馬（2歲／3歲／3歲以上）；幼駒與種馬分頁不受限制");
                            ui.checkbox(&mut self.filter_cpu_same_region, "電腦對手限賽區")
                                .on_hover_text("勾選時，日／美／歐地區賽只比對該賽區電腦馬；國際系列賽一律比對全球電腦馬");
                            if ui.button("按勝率排序").clicked() {
                                self.sort_key_1 = SortKey::WinRate;
                                self.sort_desc_1 = true;
                            }
                            if ui.button("關閉篩選").clicked() {
                                self.race_filter_mode = RaceFilterMode::None;
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            for (idx, s) in SERIES_LIST.iter().enumerate() {
                                if s.group != self.series_group {
                                    continue;
                                }
                                if ui
                                    .selectable_label(self.selected_series_idx == idx, s.name)
                                    .on_hover_text(s.summary_text())
                                    .clicked()
                                {
                                    self.selected_series_idx = idx;
                                    self.selected_series_race_idx = None;
                                }
                            }
                        });

                        if let Some(series) = SERIES_LIST.get(self.selected_series_idx) {
                            ui.horizontal_wrapped(|ui| {
                                let all_lbl = format!("全賽道通吃 ({})", series.summary_text());
                                if ui
                                    .selectable_label(self.selected_series_race_idx.is_none(), all_lbl)
                                    .clicked()
                                {
                                    self.selected_series_race_idx = None;
                                }
                                for (r_idx, r) in series.races.iter().enumerate() {
                                    let lbl = format!("{} ({}{}・{})", r.name, r.surface.label(), r.dist_label(), r.age.label());
                                    if ui
                                        .selectable_label(self.selected_series_race_idx == Some(r_idx), lbl)
                                        .on_hover_text(format!("舉辦：{}｜{}｜{}", r.week, r.age.label(), r.gender.label()))
                                        .clicked()
                                    {
                                        self.selected_series_race_idx = Some(r_idx);
                                    }
                                }
                            });
                        }
                    });
            }
            RaceFilterMode::Summit => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(36, 26, 52, 160))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("世界頂上決戦：")
                                    .color(egui::Color32::from_rgb(205, 165, 255))
                                    .strong(),
                            );
                            if ui
                                .selectable_label(self.summit_region == SummitRegion::Europe, "欧州（西元尾數 5 年）")
                                .clicked()
                            {
                                self.summit_region = SummitRegion::Europe;
                                self.selected_summit_race_idx = 0;
                            }
                            if ui
                                .selectable_label(self.summit_region == SummitRegion::Usa, "米国（西元尾數 0 年）")
                                .clicked()
                            {
                                self.summit_region = SummitRegion::Usa;
                                self.selected_summit_race_idx = 0;
                            }
                            ui.separator();
                            ui.checkbox(&mut self.filter_race_gender, "套用性別限定");
                            ui.checkbox(&mut self.filter_race_age, "套用年齡限定")
                                .on_hover_text("僅套用於現役馬（2歲／3歲／3歲以上）；幼駒與種馬分頁不受限制");
                            if ui.button("按勝率排序").clicked() {
                                self.sort_key_1 = SortKey::WinRate;
                                self.sort_desc_1 = true;
                            }
                            if ui.button("關閉篩選").clicked() {
                                self.race_filter_mode = RaceFilterMode::None;
                            }
                        });

                        let summit_races = match self.summit_region {
                            SummitRegion::Europe => SUMMIT_EUROPE,
                            SummitRegion::Usa => SUMMIT_USA,
                        };
                        ui.horizontal_wrapped(|ui| {
                            for (r_idx, r) in summit_races.iter().enumerate() {
                                let lbl = format!("{} ({}{}・{})", r.name, r.surface.label(), r.dist_label(), r.age.label());
                                if ui
                                    .selectable_label(self.selected_summit_race_idx == r_idx, lbl)
                                    .on_hover_text(format!("舉辦：{}｜{}｜{}", r.week, r.age.label(), r.gender.label()))
                                    .clicked()
                                {
                                    self.selected_summit_race_idx = r_idx;
                                }
                            }
                        });
                    });
            }
            RaceFilterMode::DreamMatch => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(54, 24, 34, 165))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("Dream Match（5 場地）：")
                                    .color(egui::Color32::from_rgb(255, 175, 185))
                                    .strong(),
                            );
                            for (idx, cat) in DREAM_MATCH_CATEGORIES.iter().enumerate() {
                                let lbl = format!(
                                    "{}・{} ({})",
                                    cat.name,
                                    cat.label_zh,
                                    cat.range_label(self.dm_only_default_courses)
                                );
                                if ui
                                    .selectable_label(self.selected_dm_idx == idx, lbl)
                                    .on_hover_text(cat.strategy_tip)
                                    .clicked()
                                {
                                    self.selected_dm_idx = idx;
                                    self.selected_dm_dist = None;
                                }
                            }
                            ui.separator();
                            if ui.button("關閉篩選").clicked() {
                                self.race_filter_mode = RaceFilterMode::None;
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.dm_exclude_won, "排除已贏過 DM")
                                .on_hover_text("自動排除已取得 Dream Match 冠軍的馬匹（刷配種爆發力 +3 用）");
                            ui.checkbox(&mut self.dm_exclude_gelding, "排除騸馬")
                                .on_hover_text("騸馬（閹馬）無法配種，勾選後自動隱藏");
                            if ui
                                .checkbox(&mut self.dm_only_default_courses, "僅限初始場地")
                                .on_hover_text("只比對遊戲一開始即開放的場地距離，不含需累積勝場才解鎖的距離")
                                .changed()
                            {
                                if self.dm_only_default_courses {
                                    if let (Some(cat), Some(d)) =
                                        (DREAM_MATCH_CATEGORIES.get(self.selected_dm_idx), self.selected_dm_dist)
                                    {
                                        if !cat.default_distances.contains(&d) {
                                            self.selected_dm_dist = None;
                                        }
                                    }
                                }
                            }
                            ui.checkbox(&mut self.dm_allow_dist_margin, "適距容許 ±200m")
                                .on_hover_text("未勾選時僅顯示「純最適距離」內的馬匹；勾選後放寬至 ±200m");
                            if self.selected_dm_dist.is_some() && ui.button("按勝率排序").clicked() {
                                self.sort_key_1 = SortKey::WinRate;
                                self.sort_desc_1 = true;
                            }
                        });

                        if let Some(cat) = DREAM_MATCH_CATEGORIES.get(self.selected_dm_idx) {
                            let dists = if self.dm_only_default_courses {
                                cat.default_distances
                            } else {
                                cat.distances
                            };
                            ui.horizontal_wrapped(|ui| {
                                if ui.selectable_label(self.selected_dm_dist.is_none(), "任一可選距離").clicked() {
                                    self.selected_dm_dist = None;
                                }
                                for &d in dists {
                                    if ui
                                        .selectable_label(
                                            self.selected_dm_dist == Some(d),
                                            format!("{}{}m", cat.surface.label(), d),
                                        )
                                        .clicked()
                                    {
                                        self.selected_dm_dist = Some(d);
                                    }
                                }
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(cat.strategy_tip)
                                        .size(13.5)
                                        .color(egui::Color32::from_rgb(255, 225, 145)),
                                );
                            });
                        }
                    });
            }
            RaceFilterMode::None => {}
        }

        // 更新所選賽程的符合資格電腦馬戰力池快取（僅在版本資料或賽程條件變動時重算）
        if self.race_filter_mode != RaceFilterMode::None {
            let pool_key = (
                self.snapshot_rev,
                self.race_filter_mode as u8,
                self.selected_series_idx,
                self.selected_series_race_idx,
                self.summit_region as u8,
                self.selected_summit_race_idx,
                self.selected_dm_idx,
                self.selected_dm_dist,
                self.filter_race_gender,
                self.filter_race_age,
                self.filter_cpu_same_region,
            );
            if self.win_pool_cache_key != Some(pool_key) {
                let pools = if let Some(snap) = &self.snapshot {
                    let mut v = Vec::new();
                    match self.race_filter_mode {
                        RaceFilterMode::Series => {
                            if let Some(series) = SERIES_LIST.get(self.selected_series_idx) {
                                let host_area = series_host_area(series);
                                let cpu_area = if self.filter_cpu_same_region { host_area } else { None };
                                if let Some(ri) = self.selected_series_race_idx {
                                    if let Some(race) = series.races.get(ri) {
                                        v.push(build_race_cpu_pool(
                                            &snap.race_horses,
                                            race,
                                            host_area,
                                            cpu_area,
                                            self.filter_race_gender,
                                            self.filter_race_age,
                                        ));
                                    }
                                } else {
                                    for race in series.races {
                                        v.push(build_race_cpu_pool(
                                            &snap.race_horses,
                                            race,
                                            host_area,
                                            cpu_area,
                                            self.filter_race_gender,
                                            self.filter_race_age,
                                        ));
                                    }
                                }
                            }
                        }
                        RaceFilterMode::Summit => {
                            let summit_races = match self.summit_region {
                                SummitRegion::Europe => SUMMIT_EUROPE,
                                SummitRegion::Usa => SUMMIT_USA,
                            };
                            let host_area = match self.summit_region {
                                SummitRegion::Europe => Some(2),
                                SummitRegion::Usa => Some(1),
                            };
                            if let Some(race) = summit_races.get(self.selected_summit_race_idx) {
                                v.push(build_race_cpu_pool(
                                    &snap.race_horses,
                                    race,
                                    host_area,
                                    None, // 世界頂上決戰比對全球符合資格電腦馬
                                    self.filter_race_gender,
                                    self.filter_race_age,
                                ));
                            }
                        }
                        RaceFilterMode::DreamMatch => {
                            if let (Some(cat), Some(dist)) =
                                (DREAM_MATCH_CATEGORIES.get(self.selected_dm_idx), self.selected_dm_dist)
                            {
                                let race = dream_match_race_spec(cat, dist);
                                v.push(build_race_cpu_pool(&snap.race_horses, &race, None, None, false, false));
                            }
                        }
                        RaceFilterMode::None => {}
                    }
                    v
                } else {
                    Vec::new()
                };
                self.win_pool_cache = pools;
                self.win_pool_cache_key = Some(pool_key);
            }
        }

        // 篩選與排序
        let mut rows: Vec<&HorseRow> = Vec::new();
        let mut current_id = 0;
        if let Some(snap) = &self.snapshot {
            current_id = snap.current_char_id;
            let source = match self.category {
                HorseCategory::Race => &snap.race_horses,
                HorseCategory::Child => &snap.child_horses,
                HorseCategory::Sire => &snap.sire_horses,
                HorseCategory::Dam => &snap.dam_horses,
            };
            let kw = self.search.trim().to_lowercase();
            for h in source {
                if self.only_current_char && h.id != current_id {
                    continue;
                }
                if self.only_player && !h.is_player_owned {
                    continue;
                }
                if self.hide_retired && h.is_retired {
                    continue;
                }
                if self.only_has_factor
                    && matches!(self.category, HorseCategory::Sire | HorseCategory::Dam)
                    && h.factors_text.is_empty()
                {
                    continue;
                }
                if self.only_special_tag && h.breeding_tag.is_empty() {
                    continue;
                }
                if self.only_meihin && h.mare_rank < 2 {
                    continue;
                }

                if self.only_cycle8 && self.category == HorseCategory::Sire && !cycle_sire_tags.contains_key(&h.id) {
                    continue;
                }

                // 地區勾選篩選（全部 4 分頁）
                let area_ok = match h.area {
                    0 => self.filter_area_jp,
                    1 => self.filter_area_us,
                    _ => self.filter_area_eu,
                };
                if !area_ok {
                    continue;
                }

                // 年齡勾選篩選（現役馬：2 / 3 / 古馬；幼駒：0 / 1）
                match self.category {
                    HorseCategory::Race => {
                        let age_ok = match h.age {
                            2 => self.filter_race_age2,
                            3 => self.filter_race_age3,
                            _ => self.filter_race_age_old,
                        };
                        if !age_ok {
                            continue;
                        }
                    }
                    HorseCategory::Child => {
                        let age_ok = match h.age {
                            0 => self.filter_child_age0,
                            _ => self.filter_child_age1,
                        };
                        if !age_ok {
                            continue;
                        }
                    }
                    HorseCategory::Sire | HorseCategory::Dam => {}
                }

                if !kw.is_empty()
                    && !h.name.to_lowercase().contains(&kw)
                    && !h.father_name.to_lowercase().contains(&kw)
                    && !h.mother_name.to_lowercase().contains(&kw)
                    && !h.family_line_name.to_lowercase().contains(&kw)
                    && !h.parent_line_name.to_lowercase().contains(&kw)
                    && !h.mare_line_name.to_lowercase().contains(&kw)
                {
                    continue;
                }

                match self.race_filter_mode {
                    RaceFilterMode::Series => {
                        if let Some(series) = SERIES_LIST.get(self.selected_series_idx) {
                            if !matches_series(
                                h,
                                series,
                                self.selected_series_race_idx,
                                self.filter_race_gender,
                                self.filter_race_age,
                            ) {
                                continue;
                            }
                        }
                    }
                    RaceFilterMode::Summit => {
                        let summit_races = match self.summit_region {
                            SummitRegion::Europe => SUMMIT_EUROPE,
                            SummitRegion::Usa => SUMMIT_USA,
                        };
                        if let Some(race) = summit_races.get(self.selected_summit_race_idx) {
                            if !matches_race(h, race, self.filter_race_gender, self.filter_race_age) {
                                continue;
                            }
                        }
                    }
                    RaceFilterMode::DreamMatch => {
                        if self.dm_exclude_won && h.is_dmatch_winner {
                            continue;
                        }
                        if self.dm_exclude_gelding && h.gender_zh == "騸" {
                            continue;
                        }
                        if let Some(cat) = DREAM_MATCH_CATEGORIES.get(self.selected_dm_idx) {
                            if !matches_dream_match(
                                h,
                                cat,
                                self.selected_dm_dist,
                                self.dm_only_default_courses,
                                self.dm_allow_dist_margin,
                            ) {
                                continue;
                            }
                        }
                    }
                    RaceFilterMode::None => {}
                }

                rows.push(h);
            }
        }

        let show_win_rate = self.race_filter_mode != RaceFilterMode::None && !self.win_pool_cache.is_empty();
        let mut win_map: HashMap<(HorseCategory, u32), HorseWinEstimate> = HashMap::new();
        if show_win_rate {
            for &h in &rows {
                win_map.insert((h.category, h.id), estimate_horse_win_rate(h, &self.win_pool_cache));
            }
        }

        rows.sort_by(|a, b| {
            let mut ord = cmp_horse_by_key(a, b, self.sort_key_1, self.sort_desc_1, &win_map);
            if ord == Ordering::Equal {
                if let Some(k2) = self.sort_key_2 {
                    ord = cmp_horse_by_key(a, b, k2, self.sort_desc_2, &win_map);
                }
            }
            if ord == Ordering::Equal {
                if let Some(k3) = self.sort_key_3 {
                    ord = cmp_horse_by_key(a, b, k3, self.sort_desc_3, &win_map);
                }
            }
            ord.then_with(|| b.abl.speed.cmp(&a.abl.speed))
        });

        // 狀態列（含對比電腦馬頭數與右鍵複製成功即時回饋）
        let cpu_cnt_max = self.win_pool_cache.iter().map(|p| p.total_cpu_count).max().unwrap_or(0);
        let status_line = match self.race_filter_mode {
            RaceFilterMode::None => {
                format!("{} ｜ 顯示 {} 頭（馬名右鍵可複製貼入 Excel）", self.status, rows.len())
            }
            RaceFilterMode::Series => {
                let s_name = SERIES_LIST
                    .get(self.selected_series_idx)
                    .map(|s| match self.selected_series_race_idx {
                        Some(ri) => format!("{}・{}", s.name, s.races[ri].name),
                        None => format!("{}・全賽道", s.name),
                    })
                    .unwrap_or_default();
                format!(
                    "{} ｜ 篩選【{}】符合 {} 頭 ｜ 對比符合資格電腦馬 {} 頭",
                    self.status,
                    s_name,
                    rows.len(),
                    cpu_cnt_max
                )
            }
            RaceFilterMode::DreamMatch => {
                let dm_desc = DREAM_MATCH_CATEGORIES
                    .get(self.selected_dm_idx)
                    .map(|cat| match self.selected_dm_dist {
                        Some(d) => format!("{}・{}{}m", cat.name, cat.surface.label(), d),
                        None => format!("{}({})", cat.name, cat.range_label(self.dm_only_default_courses)),
                    })
                    .unwrap_or_default();
                let excl_tag = if self.dm_exclude_won { "・已排除DM冠馬" } else { "" };
                if self.selected_dm_dist.is_some() && cpu_cnt_max > 0 {
                    format!(
                        "{} ｜ 篩選【Dream Match・{}】符合 {} 頭{} ｜ 對比電腦馬 {} 頭",
                        self.status,
                        dm_desc,
                        rows.len(),
                        excl_tag,
                        cpu_cnt_max
                    )
                } else {
                    format!(
                        "{} ｜ 篩選【Dream Match・{}】符合 {} 頭{}",
                        self.status,
                        dm_desc,
                        rows.len(),
                        excl_tag
                    )
                }
            }
            RaceFilterMode::Summit => {
                let summit_races = match self.summit_region {
                    SummitRegion::Europe => SUMMIT_EUROPE,
                    SummitRegion::Usa => SUMMIT_USA,
                };
                let r_name = summit_races.get(self.selected_summit_race_idx).map(|r| r.name).unwrap_or("");
                let reg = match self.summit_region {
                    SummitRegion::Europe => "欧州",
                    SummitRegion::Usa => "米国",
                };
                format!(
                    "{} ｜ 篩選【世界頂上決戦({})・{}】符合 {} 頭 ｜ 對比符合資格電腦馬 {} 頭",
                    self.status,
                    reg,
                    r_name,
                    rows.len(),
                    cpu_cnt_max
                )
            }
        };

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(status_line)
                    .size(14.5)
                    .color(egui::Color32::from_rgb(150, 210, 255)),
            );
            if let Some((msg, until)) = &self.copy_feedback {
                if now < *until {
                    ui.separator();
                    ui.colored_label(
                        egui::Color32::from_rgb(90, 235, 130),
                        egui::RichText::new(msg).size(14.5).strong(),
                    );
                    ctx.request_repaint();
                } else {
                    self.copy_feedback = None;
                }
            }
        });
        ui.separator();

        let selected_detail: Option<HorseRow> = self.selected_id.and_then(|(cat, id)| {
            if cat == self.category {
                rows.iter().find(|h| h.id == id).map(|&h| h.clone())
            } else {
                None
            }
        });

        // 先用底部面板保留詳細資訊實際高度（含種公馬血統支配率），避免被表格擠出視窗或只剩一半
        let mut pending_open_breeding: Option<HorseRow> = None;
        let mut pending_edit_refresh: Option<String> = None;

        if let Some(h) = selected_detail {
            egui::TopBottomPanel::bottom(egui::Id::new(("wp8_horse_detail_panel", self.category as u8)))
                .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 4.0)))
                .show_separator_line(true)
                .show_inside(ui, |ui| {
                    let traits = h.abl.tokusei_list_zh();
                    let traits_str = if traits.is_empty() {
                        "無".to_string()
                    } else {
                        traits.join("、")
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "【{}】父：{} ｜ 母：{} ｜ 子出：{} ｜ 特性：{}",
                            h.name, h.father_name, h.mother_name, h.abl.kodashi, traits_str
                        ))
                        .size(15.5)
                        .color(egui::Color32::from_rgb(255, 230, 140)),
                    );

                    // 配種基因標籤列＋「配種模擬」入口按鈕
                    ui.horizontal_wrapped(|ui| {
                        let line_txt = if h.family_line_name.is_empty() {
                            "系統：未知".to_string()
                        } else if h.parent_line_name.is_empty() || h.family_line_name.starts_with(&h.parent_line_name) {
                            format!("系統：{}", h.family_line_name)
                        } else {
                            format!("系統：{}（親：{}）", h.family_line_name, h.parent_line_name)
                        };
                        let factor_txt = if h.factors_text.is_empty() {
                            "無".to_string()
                        } else {
                            h.factors_text.clone()
                        };
                        let mare_txt = if h.mare_line_name.is_empty() {
                            String::new()
                        } else if h.mare_rank == 2 {
                            format!(" ｜ 名牝系：{}", h.mare_line_name)
                        } else if h.mare_rank == 1 {
                            format!(" ｜ 主流牝系：{}", h.mare_line_name)
                        } else {
                            format!(" ｜ 牝系：{}", h.mare_line_name)
                        };
                        let mut badges = Vec::new();
                        if !h.breeding_tag.is_empty() {
                            badges.push(h.breeding_tag.to_string());
                        }
                        if h.hyaku_rank > 0 {
                            badges.push(format!("100選#{}", h.hyaku_rank));
                        }
                        if h.is_dmatch_winner {
                            badges.push("DM冠".to_string());
                        }
                        if h.is_triple_crown {
                            badges.push("三冠".to_string());
                        }
                        if let Some(bn) = h.blood_num {
                            if is_marked_extreme(bn) {
                                badges.push("極限150%".to_string());
                            }
                            if h.category == HorseCategory::Sire {
                                if let Some(done) = get_shunran_state(bn) {
                                    badges.push(if done { "春嵐(完)" } else { "春嵐" }.to_string());
                                }
                            } else if h.category == HorseCategory::Dam {
                                if let Some(done) = get_shunrai_state(bn) {
                                    badges.push(if done { "春雷(完)" } else { "春雷" }.to_string());
                                }
                            }
                        }
                        let badge_txt = if badges.is_empty() {
                            String::new()
                        } else {
                            format!(" ｜ [{}]", badges.join(" / "))
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "{}{} ｜ 因子：{} ｜ 毛色：{}（白徴#{}）{}",
                                line_txt,
                                mare_txt,
                                factor_txt,
                                h.abl.keiro_label_zh(),
                                h.abl.ryuusei,
                                badge_txt
                            ))
                            .size(14.5)
                            .color(egui::Color32::from_rgb(175, 225, 255)),
                        );

                        if matches!(h.category, HorseCategory::Sire | HorseCategory::Dam) {
                            ui.separator();
                            let sim_btn_lbl = if h.category == HorseCategory::Dam {
                                "配種模擬（全場種公馬排行）"
                            } else {
                                "配種模擬（全場繁殖母馬排行）"
                            };
                            let btn_sim =
                                egui::Button::new(egui::RichText::new(sim_btn_lbl).color(egui::Color32::WHITE).strong())
                                    .fill(egui::Color32::from_rgb(35, 130, 75));
                            if ui.add(btn_sim).clicked() {
                                pending_open_breeding = Some(h.clone());
                            }
                            if let Some(bn) = h.blood_num {
                                let ext_on = is_marked_extreme(bn);
                                let btn_ext = egui::Button::new(
                                    egui::RichText::new(if ext_on { "極限150%：開" } else { "標記極限150%" })
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(if ext_on {
                                    egui::Color32::from_rgb(175, 95, 25)
                                } else {
                                    egui::Color32::from_rgb(70, 72, 82)
                                });
                                if ui
                                    .add(btn_ext)
                                    .on_hover_text(
                                        "標記到達成長度 150%+（雙親皆具即觸發極限調教配合 +4，存於 breeding_flags.ini）",
                                    )
                                    .clicked()
                                {
                                    toggle_marked_extreme(bn);
                                }

                                if h.category == HorseCategory::Sire {
                                    let st = get_shunran_state(bn);
                                    let lbl = match st {
                                        None => "春嵐：無",
                                        Some(false) => "春嵐：未完",
                                        Some(true) => "春嵐：完成",
                                    };
                                    if ui
                                        .button(lbl)
                                        .on_hover_text("點擊切換：無 → 未完成(+8) → 完成(+10)，供雷嵐配合計算")
                                        .clicked()
                                    {
                                        cycle_shunran_state(bn);
                                    }
                                } else if h.category == HorseCategory::Dam {
                                    let st = get_shunrai_state(bn);
                                    let lbl = match st {
                                        None => "春雷：無",
                                        Some(false) => "春雷：未完",
                                        Some(true) => "春雷：完成",
                                    };
                                    if ui
                                        .button(lbl)
                                        .on_hover_text("點擊切換：無 → 未完成(+8) → 完成(+10)，供雷嵐配合計算")
                                        .clicked()
                                    {
                                        cycle_shunrai_state(bn);
                                    }
                                }

                                if ui
                                    .button("設對照A")
                                    .on_hover_text(
                                        "記憶本馬原始記憶體位元，再點另一匹馬按「比對位元」即可抓出極限調教／春嵐春雷位址",
                                    )
                                    .clicked()
                                {
                                    self.probe_ref_horse = Some(h.clone());
                                    self.copy_feedback = Some((
                                        format!("已設對照 A：【{}】，請再選另一匹同類馬按「比對位元」", h.name),
                                        now + 3.5,
                                    ));
                                }
                                if let Some(ref_h) = self.probe_ref_horse.as_ref() {
                                    if ref_h.category == h.category && ref_h.id != h.id {
                                        if ui.button("比對位元").clicked() {
                                            let diff = diff_horse_raw_bits(ref_h, &h);
                                            ctx.output_mut(|o| o.copied_text = diff);
                                            self.copy_feedback = Some((
                                                format!("已複製【{} vs {}】位元差異到剪貼簿", ref_h.name, h.name),
                                                now + 4.0,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    });

                    // 種公馬：即時血統支配率與往上一代追溯
                    if h.category == HorseCategory::Sire {
                        if let Some(base_blood_num) = h.blood_num {
                            if self.dominance_base != Some(base_blood_num) {
                                self.dominance_base = Some(base_blood_num);
                                self.dominance_target = Some(base_blood_num);
                                self.dominance_depth = 0;
                                self.dominance_cache = None;
                            }

                            if self.dominance_cache.as_ref().map(|d| d.target_blood_num) != self.dominance_target {
                                self.dominance_cache = self
                                    .dominance_target
                                    .and_then(|bn| self.snapshot.as_ref().and_then(|s| s.calc_dominance(bn)));
                            }

                            if let Some(dom) = self.dominance_cache.clone() {
                                let gen_tag = match self.dominance_depth {
                                    0 => "本馬".to_string(),
                                    1 => "↑1代(父)".to_string(),
                                    2 => "↑2代(祖父)".to_string(),
                                    n => format!("↑{}代", n),
                                };

                                let region_color = |val: f64| {
                                    if val >= 5.0 {
                                        egui::Color32::from_rgb(90, 235, 130)
                                    } else if val >= 3.5 {
                                        egui::Color32::from_rgb(255, 215, 95)
                                    } else {
                                        egui::Color32::LIGHT_GRAY
                                    }
                                };
                                let world_color = if dom.world >= 2.0 {
                                    egui::Color32::from_rgb(90, 235, 130)
                                } else if dom.world >= 1.4 {
                                    egui::Color32::from_rgb(255, 215, 95)
                                } else {
                                    egui::Color32::LIGHT_GRAY
                                };

                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "支配率 [{}・{} (#{})]：",
                                            gen_tag, dom.target_name, dom.target_blood_num
                                        ))
                                        .size(15.0)
                                        .color(egui::Color32::from_rgb(120, 205, 255))
                                        .strong(),
                                    );
                                    ui.colored_label(region_color(dom.jp), format!("日本 {:.2}%", dom.jp));
                                    ui.colored_label(region_color(dom.us), format!("美國 {:.2}%", dom.us));
                                    ui.colored_label(region_color(dom.eu), format!("歐洲 {:.2}%", dom.eu));
                                    ui.colored_label(world_color, format!("世界 {:.2}%", dom.world));

                                    if dom.jp >= 12.0 || dom.us >= 12.0 || dom.eu >= 12.0 || dom.world >= 10.0 {
                                        ui.colored_label(egui::Color32::from_rgb(255, 135, 135), "★達親系統門檻");
                                    } else if dom.jp >= 5.0 || dom.us >= 5.0 || dom.eu >= 5.0 || dom.world >= 2.0 {
                                        ui.colored_label(egui::Color32::from_rgb(90, 235, 130), "★達子系統確立線");
                                    }
                                });

                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "子孫現役數｜種牡 日{}/美{}/歐{} ｜ 繁殖 日{}/美{}/歐{} ｜ 競走 日{}/美{}/歐{}",
                                            dom.sire_count[0],
                                            dom.sire_count[1],
                                            dom.sire_count[2],
                                            dom.dam_count[0],
                                            dom.dam_count[1],
                                            dom.dam_count[2],
                                            dom.race_count[0],
                                            dom.race_count[1],
                                            dom.race_count[2],
                                        ))
                                        .size(14.0)
                                        .color(egui::Color32::GRAY),
                                    );
                                    ui.separator();

                                    if let (Some(f_bn), Some(f_name)) = (dom.father_blood_num, dom.father_name.as_deref()) {
                                        let btn_up = egui::Button::new(
                                            egui::RichText::new(format!("⬆ 追溯父代 ({})", f_name)).color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(45, 95, 150));
                                        if ui.add(btn_up).clicked() {
                                            self.dominance_target = Some(f_bn);
                                            self.dominance_depth += 1;
                                        }
                                    } else {
                                        ui.label(egui::RichText::new("（已達最高父代）").size(14.0).color(egui::Color32::GRAY));
                                    }

                                    if self.dominance_depth > 0 {
                                        if ui.button("↩ 回到本馬").clicked() {
                                            self.dominance_target = Some(base_blood_num);
                                            self.dominance_depth = 0;
                                        }
                                    }
                                });
                            }
                        }
                    } else if h.category == HorseCategory::Race {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("疲勞 {} ｜ 壽命 {} ｜ 狀態 {}", h.fatigue, h.lifespan, h.condition))
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(160, 235, 180)),
                            );
                            ui.separator();

                            let mut edit_res: Option<Result<&str, String>> = None;
                            if ui.button("疲勞歸零").clicked() {
                                edit_res = Some(
                                    write_race_horse_status(self.version, h.id, Some(0), None, None, false)
                                        .map(|_| "已將疲勞歸零"),
                                );
                            }
                            if ui.button("疲勞-10").clicked() {
                                edit_res = Some(
                                    write_race_horse_status(
                                        self.version,
                                        h.id,
                                        Some(h.fatigue.saturating_sub(10)),
                                        None,
                                        None,
                                        false,
                                    )
                                    .map(|_| "疲勞已減少 10"),
                                );
                            }
                            if ui.button("壽命全滿").clicked() {
                                edit_res = Some(
                                    write_race_horse_status(self.version, h.id, None, Some(100), None, false)
                                        .map(|_| "競爭壽命已回復至 100"),
                                );
                            }
                            if ui.button("絕好調↑").clicked() {
                                edit_res = Some(
                                    write_race_horse_status(self.version, h.id, None, None, Some(45), true)
                                        .map(|_| "狀態已設為絕好調並上揚"),
                                );
                            }
                            if ui.button("狀態+5").clicked() {
                                edit_res = Some(
                                    write_race_horse_status(
                                        self.version,
                                        h.id,
                                        None,
                                        None,
                                        Some((h.condition + 5).min(50)),
                                        false,
                                    )
                                    .map(|_| "狀態已提升 5"),
                                );
                            }

                            if let Some(res) = edit_res {
                                match res {
                                    Ok(msg) => pending_edit_refresh = Some(format!("【{}】{}", h.name, msg)),
                                    Err(e) => self.status = format!("修改失敗：{}", e),
                                }
                            }
                        });
                    } else if h.category == HorseCategory::Child {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("幼駒壽命 {}", h.lifespan))
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(160, 235, 180)),
                            );
                            ui.separator();
                            if ui.button("壽命全滿").clicked() {
                                match write_child_horse_lifespan(self.version, h.id, 100) {
                                    Ok(()) => pending_edit_refresh = Some(format!("【{}】幼駒壽命已回復至 100", h.name)),
                                    Err(e) => self.status = format!("修改失敗：{}", e),
                                }
                            }
                        });
                    }
                });
        }

        let show_farm = matches!(self.category, HorseCategory::Child | HorseCategory::Dam | HorseCategory::Sire);
        let show_dm = matches!(self.category, HorseCategory::Race | HorseCategory::Dam | HorseCategory::Sire);
        let show_stud_fee = self.category == HorseCategory::Sire;

        // 表格顯示（預留表頭 + 分隔線 + 水平捲軸共 36px，絕不反向撐大視窗）
        let mut copied_notice: Option<(String, String)> = None;
        let row_h = 24.0_f32;
        let col_gap = 8.0_f32;
        let body_h = (ui.available_height() - row_h - 36.0).max(80.0);

        const W_NAME: f32 = 195.0;
        const W_WIN: f32 = 78.0;
        const W_AGE: f32 = 36.0;
        const W_GEN: f32 = 32.0;
        const W_AREA: f32 = 42.0;
        const W_FARM: f32 = 46.0;
        const W_SP: f32 = 42.0;
        const W_ST: f32 = 42.0;
        const W_SUB: f32 = 48.0;
        const W_SUB7: f32 = 215.0;
        const W_DIST: f32 = 105.0;
        const W_TURF: f32 = 62.0;
        const W_STYLE: f32 = 52.0;
        const W_GROWTH: f32 = 82.0;
        const W_GPROG: f32 = 48.0;
        const W_LIFE: f32 = 48.0;
        const W_TEMP: f32 = 52.0;
        const W_SUBLINE: f32 = 175.0;
        const W_PARLINE: f32 = 145.0;
        const W_MARE: f32 = 145.0;
        const W_INH: f32 = 48.0;
        const W_DM: f32 = 38.0;
        const W_TC: f32 = 48.0;
        const W_FEE: f32 = 72.0;
        const W_NOTE: f32 = 105.0;

        let mut col_widths = vec![W_NAME];
        if show_win_rate {
            col_widths.push(W_WIN);
        }
        col_widths.extend_from_slice(&[W_AGE, W_GEN, W_AREA]);
        if show_farm {
            col_widths.push(W_FARM);
        }
        col_widths.extend_from_slice(&[
            W_SP, W_ST, W_SUB, W_SUB7, W_DIST, W_TURF, W_STYLE, W_GROWTH, W_GPROG, W_LIFE, W_TEMP, W_SUBLINE, W_PARLINE, W_MARE,
            W_INH,
        ]);
        if show_dm {
            col_widths.push(W_DM);
            col_widths.push(W_TC);
        }
        if show_stud_fee {
            col_widths.push(W_FEE);
        }
        col_widths.push(W_NOTE);
        let total_w: f32 = col_widths.iter().sum::<f32>() + col_gap * col_widths.len().saturating_sub(1) as f32;

        egui::ScrollArea::horizontal()
            .id_source("wp8_horse_table_hscroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(total_w + 16.0);

                // 固定表頭（垂直捲動時置頂，水平捲動時與內容同步）
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    fixed_cell(ui, W_NAME, row_h, |ui| {
                        ui.label(egui::RichText::new("馬名").strong());
                    });
                    if show_win_rate {
                        let hdr_txt = if self.win_pool_cache.len() > 1 {
                            "均勝率"
                        } else {
                            "預估勝率"
                        };
                        fixed_cell(ui, W_WIN, row_h, |ui| {
                            ui.label(egui::RichText::new(hdr_txt).strong());
                        });
                    }
                    for (hdr, w) in [("齡", W_AGE), ("性", W_GEN), ("地區", W_AREA)] {
                        fixed_cell(ui, w, row_h, |ui| {
                            ui.label(egui::RichText::new(hdr).strong());
                        });
                    }
                    if show_farm {
                        fixed_cell(ui, W_FARM, row_h, |ui| {
                            ui.label(egui::RichText::new("牧場").strong());
                        });
                    }
                    for (hdr, w) in [
                        ("SP", W_SP),
                        ("ST", W_ST),
                        ("副和", W_SUB),
                        ("力/瞬/根/柔/精/賢/健", W_SUB7),
                        ("適距", W_DIST),
                        ("場地", W_TURF),
                        ("跑法", W_STYLE),
                        ("成型/力", W_GROWTH),
                        ("成度", W_GPROG),
                        ("壽命", W_LIFE),
                        ("氣性", W_TEMP),
                        ("子系統", W_SUBLINE),
                        ("父系統", W_PARLINE),
                        ("牝系", W_MARE),
                        ("繼承", W_INH),
                    ] {
                        fixed_cell(ui, w, row_h, |ui| {
                            ui.label(egui::RichText::new(hdr).strong());
                        });
                    }
                    if show_dm {
                        fixed_cell(ui, W_DM, row_h, |ui| {
                            ui.label(egui::RichText::new("DM").strong());
                        });
                        fixed_cell(ui, W_TC, row_h, |ui| {
                            ui.label(egui::RichText::new("三冠").strong()).on_hover_text(
                                "是否拿過任何三冠勝利賽事（O=有 / X=無；現役未退役馬無公開勝鞍欄位，退役後自動判讀）",
                            );
                        });
                    }

                    if show_stud_fee {
                        fixed_cell(ui, W_FEE, row_h, |ui| {
                            ui.label(egui::RichText::new("配種額").strong());
                        });
                    }
                    fixed_cell(ui, W_NOTE, row_h, |ui| {
                        ui.label(egui::RichText::new("備註").strong());
                    });
                });
                ui.separator();

                // 虛擬捲動資料列
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::vertical()
                    .id_source(("wp8_horse_table_vscroll", self.category as u8))
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .max_height(body_h)
                    .show_rows(ui, row_h, rows.len(), |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for idx in row_range {
                            let h = rows[idx];
                            let is_sel = self.selected_id == Some((h.category, h.id));
                            let is_cur = h.id == current_id && current_id != 0;
                            let mut name_txt = if is_cur { format!("★ {}", h.name) } else { h.name.clone() };
                            if self.only_cycle8 && self.category == HorseCategory::Sire {
                                if let Some(tag) = cycle_sire_tags.get(&h.id) {
                                    name_txt = format!("[{}] {}", tag, name_txt);
                                }
                            }

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = col_gap;
                                let row_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(total_w, row_h));
                                if is_sel {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        2.0,
                                        egui::Color32::from_rgba_unmultiplied(45, 95, 160, 110),
                                    );
                                } else if idx % 2 == 1 {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        0.0,
                                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                                    );
                                }

                                fixed_cell(ui, W_NAME, row_h, |ui| {
                                    let name_resp = ui.selectable_label(is_sel, name_txt).on_hover_text(format!(
                                        "{}\n左鍵選取｜右鍵複製「馬名 / 子系統 / 父系統 / 牝系 / 齡 / 性 / 適距 / 場地」貼入 Excel",
                                        h.name
                                    ));
                                    if name_resp.clicked() {
                                        self.selected_id = Some((h.category, h.id));
                                        ctx.request_repaint();
                                    }
                                    if name_resp.secondary_clicked() {
                                        let (d_min, d_max) = h.abl.distance_range();
                                        let tsv = format!(
                                            "{}\t{}\t{}\t{}\t{}\t{}\t{}~{}\t{}",
                                            h.name,
                                            h.family_line_name,
                                            h.parent_line_name,
                                            h.mare_line_name,
                                            h.age,
                                            h.gender_zh,
                                            d_min,
                                            d_max,
                                            turf_label_zh(h.abl.babatekisei),
                                        );
                                        copied_notice = Some((h.name.clone(), tsv));
                                    }
                                });

                                if show_win_rate {
                                    fixed_cell(ui, W_WIN, row_h, |ui| {
                                        if let Some(est) = win_map.get(&(h.category, h.id)) {
                                            let wr_col = if est.win_rate >= 60.0 {
                                                egui::Color32::from_rgb(90, 235, 130)
                                            } else if est.win_rate >= 30.0 {
                                                egui::Color32::from_rgb(255, 215, 95)
                                            } else if est.win_rate >= 10.0 {
                                                egui::Color32::from_rgb(135, 210, 255)
                                            } else {
                                                egui::Color32::GRAY
                                            };
                                            let mut tip = format!(
                                                "綜合戰力：{:.1}｜對上符合資格電腦馬排名：第 {} / {} 頭（取最強 15 頭模擬出賽）",
                                                est.avg_power, est.rank_vs_cpu, est.total_cpu
                                            );
                                            if let Some(sweep) = est.sweep_rate {
                                                tip.push_str(&format!("\n全制霸預估機率：{:.1}%", sweep));
                                                let detail: Vec<String> =
                                                    est.per_race.iter().map(|(rn, r)| format!("{} {:.1}%", rn, r)).collect();
                                                tip.push_str(&format!("\n各場勝率：{}", detail.join(" / ")));
                                            }
                                            if !est.top3_rivals.is_empty() {
                                                let rivals_str: Vec<String> = est
                                                    .top3_rivals
                                                    .iter()
                                                    .map(|(name, sp, pw)| format!("{} (SP{}・戰力{:.1})", name, sp, pw))
                                                    .collect();
                                                tip.push_str(&format!("\n最強電腦對手：{}", rivals_str.join("、")));
                                            }
                                            ui.colored_label(
                                                wr_col,
                                                egui::RichText::new(format!("{:.1}%", est.win_rate)).strong(),
                                            )
                                            .on_hover_text(tip);
                                        } else {
                                            ui.label("-");
                                        }
                                    });
                                }

                                fixed_cell(ui, W_AGE, row_h, |ui| {
                                    ui.label(format!("{}", h.age));
                                });
                                fixed_cell(ui, W_GEN, row_h, |ui| {
                                    ui.label(h.gender_zh);
                                });
                                fixed_cell(ui, W_AREA, row_h, |ui| {
                                    ui.label(area_short_zh(h.area));
                                });

                                if show_farm {
                                    fixed_cell(ui, W_FARM, row_h, |ui| {
                                        let f_lbl = farm_short_label(h.abl.bokuzyou);
                                        let f_col = match h.abl.bokuzyou {
                                            30 => egui::Color32::from_rgb(115, 230, 155),
                                            31 => egui::Color32::from_rgb(130, 215, 255),
                                            33 => egui::Color32::from_rgb(255, 210, 100),
                                            34 => egui::Color32::from_rgb(210, 165, 255),
                                            _ => egui::Color32::GRAY,
                                        };
                                        ui.colored_label(f_col, f_lbl);
                                    });
                                }

                                fixed_cell(ui, W_SP, row_h, |ui| {
                                    let sp_color = if h.abl.speed >= 70 {
                                        egui::Color32::from_rgb(255, 110, 110)
                                    } else if h.abl.speed >= 65 {
                                        egui::Color32::from_rgb(255, 210, 90)
                                    } else {
                                        egui::Color32::LIGHT_GRAY
                                    };
                                    ui.colored_label(sp_color, format!("{}", h.abl.speed));
                                });
                                fixed_cell(ui, W_ST, row_h, |ui| {
                                    ui.label(format!("{}", h.abl.stamina));
                                });
                                fixed_cell(ui, W_SUB, row_h, |ui| {
                                    ui.label(format!("{}", h.abl.sub_total()));
                                });
                                fixed_cell(ui, W_SUB7, row_h, |ui| {
                                    ui.label(format!(
                                        "{}/{}/{}/{}/{}/{}/{}",
                                        sub_grade(h.abl.power),
                                        sub_grade(h.abl.syunpatsu),
                                        sub_grade(h.abl.konzyou),
                                        sub_grade(h.abl.zyuunan),
                                        sub_grade(h.abl.seishin),
                                        sub_grade(h.abl.kashikosa),
                                        sub_grade(h.abl.health),
                                    ));
                                });
                                fixed_cell(ui, W_DIST, row_h, |ui| {
                                    let (d_min, d_max) = h.abl.distance_range();
                                    ui.label(format!("{}~{}", d_min, d_max));
                                });
                                fixed_cell(ui, W_TURF, row_h, |ui| {
                                    ui.label(turf_label_zh(h.abl.babatekisei));
                                });
                                fixed_cell(ui, W_STYLE, row_h, |ui| {
                                    ui.label(running_style_zh(h.abl.senpou));
                                });
                                fixed_cell(ui, W_GROWTH, row_h, |ui| {
                                    ui.label(format!(
                                        "{}/{}",
                                        growth_type_zh(h.abl.seichougata),
                                        growth_power_zh(h.abl.seichouryoku)
                                    ));
                                });
                                fixed_cell(ui, W_GPROG, row_h, |ui| {
                                    ui.label(format!("{}", h.growth_prog));
                                });
                                fixed_cell(ui, W_LIFE, row_h, |ui| {
                                    ui.label(format!("{}", h.lifespan));
                                });
                                fixed_cell(ui, W_TEMP, row_h, |ui| {
                                    ui.label(temperament_zh(h.abl.kisyou));
                                });
                                fixed_cell(ui, W_SUBLINE, row_h, |ui| {
                                    if h.family_line_name.is_empty() {
                                        ui.colored_label(egui::Color32::GRAY, "-");
                                    } else {
                                        ui.label(&h.family_line_name).on_hover_text(&h.family_line_name);
                                    }
                                });
                                fixed_cell(ui, W_PARLINE, row_h, |ui| {
                                    if h.parent_line_name.is_empty() {
                                        ui.colored_label(egui::Color32::GRAY, "-");
                                    } else {
                                        ui.label(&h.parent_line_name).on_hover_text(&h.parent_line_name);
                                    }
                                });
                                fixed_cell(ui, W_MARE, row_h, |ui| {
                                    if h.mare_line_name.is_empty() {
                                        ui.colored_label(egui::Color32::GRAY, "-");
                                    } else {
                                        let (m_col, m_tip) = match h.mare_rank {
                                            2 => (egui::Color32::from_rgb(255, 175, 210), "名牝系（配種爆發加成）"),
                                            1 => (egui::Color32::from_rgb(170, 220, 255), "主流牝系"),
                                            _ => (egui::Color32::LIGHT_GRAY, "一般／My牝系"),
                                        };
                                        ui.colored_label(m_col, &h.mare_line_name)
                                            .on_hover_text(format!("{}｜{}", h.mare_line_name, m_tip));
                                    }
                                });
                                fixed_cell(ui, W_INH, row_h, |ui| {
                                    let inh_lbl = inherit_attr_label(h.inherit_attr);
                                    let inh_col = match h.inherit_attr {
                                        1 => egui::Color32::from_rgb(255, 130, 120),
                                        2 => egui::Color32::from_rgb(120, 205, 255),
                                        _ => egui::Color32::GRAY,
                                    };
                                    let inh_tip = if h.inherit_from_father {
                                        "系統確立繼承：父系特性"
                                    } else {
                                        "系統確立繼承：母系特性"
                                    };
                                    ui.colored_label(inh_col, inh_lbl).on_hover_text(inh_tip);
                                });
                                if show_dm {
                                    fixed_cell(ui, W_DM, row_h, |ui| {
                                        if h.is_dmatch_winner {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(255, 215, 85),
                                                egui::RichText::new("O").strong(),
                                            );
                                        } else {
                                            ui.colored_label(egui::Color32::GRAY, "X");
                                        }
                                    });
                                    fixed_cell(ui, W_TC, row_h, |ui| {
                                        if h.is_triple_crown {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(255, 165, 75),
                                                egui::RichText::new("O").strong(),
                                            )
                                            .on_hover_text("曾獲三冠頭銜（含各國3冠／牝馬3冠／古馬3冠等）");
                                        } else {
                                            let resp = ui.colored_label(egui::Color32::GRAY, "X");
                                            if h.category == HorseCategory::Race && !h.is_retired {
                                                resp.on_hover_text(
                                                    "現役未退役馬資料表無公開勝鞍欄位，退役轉種牡／繁殖後自動判讀",
                                                );
                                            }
                                        }
                                    });
                                }
                                if show_stud_fee {
                                    fixed_cell(ui, W_FEE, row_h, |ui| {
                                        ui.label(format!("{}萬", h.stud_fee));
                                    });
                                }
                                fixed_cell(ui, W_NOTE, row_h, |ui| {
                                    ui.label(&h.extra_note);
                                });
                            });
                        }
                    });
            });

        drop(rows);

        if let Some((horse_name, tsv)) = copied_notice {
            ctx.output_mut(|o| o.copied_text = tsv);
            self.copy_feedback = Some((
                format!(
                    "已複製【{}】（馬名 / 子系統 / 父系統 / 牝系 / 齡 / 性 / 適距 / 場地）",
                    horse_name
                ),
                now + 3.0,
            ));
            ctx.request_repaint();
        }

        if let Some(base_horse) = pending_open_breeding {
            self.open_breeding_sim(&base_horse);
            ctx.request_repaint();
            return;
        }
        if let Some(prefix_msg) = pending_edit_refresh {
            self.refresh();
            self.status = format!("{}（{}）", prefix_msg, self.status);
        }
    }

    pub fn new(cfg: &AppConfig) -> Self {
        Self {
            only_player: cfg.only_player,
            only_current_char: cfg.only_current_char,
            hide_retired: cfg.hide_retired,
            ..Self::default()
        }
    }

    pub fn refresh(&mut self) {
        #[cfg(target_os = "windows")]
        match read_wp8_snapshot(self.version) {
            Ok(snap) => {
                self.status = format!(
                    "{}年{}月{}週｜現役 {} / 幼駒 {} / 種牡 {} / 繁殖 {}",
                    snap.year,
                    snap.month,
                    snap.week,
                    snap.race_horses.len(),
                    snap.child_horses.len(),
                    snap.sire_horses.len(),
                    snap.dam_horses.len()
                );
                self.snapshot = Some(snap);
                self.dominance_cache = None;

                // 若正處於配種模擬畫面，同步以新快照重算
                if let Some(base) = self.breeding_base.clone() {
                    self.open_breeding_sim(&base);
                }
                self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
            }
            Err(e) => {
                self.status = format!("讀取失敗：{}", e);
            }
        }
    }

    pub fn snapshot(&self) -> Option<&Wp8Snapshot> {
        self.snapshot.as_ref()
    }

    pub fn snapshot_rev(&self) -> u64 {
        self.snapshot_rev
    }

    pub fn version(&self) -> GameVersion {
        self.version
    }

    fn close_breeding_sim(&mut self) {
        self.breeding_base = None;
        self.breeding_results.clear();
        self.breeding_selected_partner = None;
    }

    fn open_breeding_sim(&mut self, base: &HorseRow) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let refreshed_base = match base.category {
            HorseCategory::Sire => snap
                .sire_horses
                .iter()
                .find(|x| x.id == base.id)
                .cloned()
                .unwrap_or_else(|| base.clone()),
            HorseCategory::Dam => snap
                .dam_horses
                .iter()
                .find(|x| x.id == base.id)
                .cloned()
                .unwrap_or_else(|| base.clone()),
            _ => return,
        };
        let results = simulate_for_horse(snap, &refreshed_base);
        let was_same_base = self
            .breeding_base
            .as_ref()
            .is_some_and(|b| b.category == refreshed_base.category && b.id == refreshed_base.id);
        self.breeding_selected_partner = if was_same_base {
            self.breeding_selected_partner
                .filter(|pid| results.iter().any(|r| r.partner_id == *pid))
                .or_else(|| results.first().map(|r| r.partner_id))
        } else {
            results.first().map(|r| r.partner_id)
        };

        self.breeding_base = Some(refreshed_base);
        self.breeding_results = results;
    }

    fn show_breeding_panel(&mut self, ui: &mut egui::Ui) {
        let Some(base) = self.breeding_base.clone() else {
            return;
        };
        let partner_role = if base.category == HorseCategory::Dam {
            "種公馬"
        } else {
            "繁殖母馬"
        };

        // 模擬標頭與返回按鈕
        ui.horizontal_wrapped(|ui| {
            let btn_back = egui::Button::new(egui::RichText::new("← 返回馬匹清單").color(egui::Color32::WHITE).strong())
                .fill(egui::Color32::from_rgb(90, 90, 100));
            if ui.add(btn_back).clicked() {
                self.close_breeding_sim();
                return;
            }

            let tag_str = if base.breeding_tag.is_empty() {
                String::new()
            } else {
                format!(" [{}]", base.breeding_tag)
            };
            let factor_str = if base.factors_text.is_empty() {
                "無".to_string()
            } else {
                base.factors_text.clone()
            };
            ui.label(
                egui::RichText::new(format!(
                    "配種模擬對象：【{}】({} / SP:{} ST:{} / {} / 因子:{} / 毛色:{}{})",
                    base.name,
                    area_label_zh(base.area),
                    base.abl.speed,
                    base.abl.stamina,
                    base.family_line_name,
                    factor_str,
                    base.abl.keiro_label_zh(),
                    tag_str
                ))
                .size(16.0)
                .color(egui::Color32::from_rgb(255, 225, 130))
                .strong(),
            );
        });

        // 對象篩選與排序列
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.breeding_only_player, format!("只看自家{}", partner_role));
            ui.checkbox(&mut self.breeding_hide_retired, "隱藏引退");
            ui.checkbox(&mut self.breeding_outbreed_only, "僅限非近親(Out)");
            ui.checkbox(&mut self.breeding_low_risk_only, "危險度≤2");
            let mut assume_ext = get_assume_player_extreme();
            if ui
                .checkbox(&mut assume_ext, "自家馬視為極限調教(150%+)")
                .on_hover_text("勾選後自家種公馬×自家繁殖母馬皆計入極限調教配合(+4)；也可回清單逐匹單獨標記")
                .changed()
            {
                set_assume_player_extreme(assume_ext);
                self.open_breeding_sim(&base);
            }

            ui.separator();
            ui.label("地區：");
            ui.selectable_value(&mut self.breeding_area_filter, None, "全部");
            ui.selectable_value(&mut self.breeding_area_filter, Some(0), "日本");
            ui.selectable_value(&mut self.breeding_area_filter, Some(1), "美國");
            ui.selectable_value(&mut self.breeding_area_filter, Some(2), "歐洲");
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("搜尋對象：");
            ui.add(
                egui::TextEdit::singleline(&mut self.breeding_search)
                    .hint_text("對象馬名 / 系統名 / 理論關鍵字")
                    .desired_width(220.0),
            );
            ui.separator();
            ui.label("排序：");
            egui::ComboBox::from_id_source("wp8_breeding_sort_combo")
                .selected_text(match self.breeding_sort {
                    BreedingSortKey::Overall => "總合評價→爆發→危險",
                    BreedingSortKey::Explosion => "總爆發力",
                    BreedingSortKey::Risk => "危險度(低優先)",
                    BreedingSortKey::PartnerSp => "對象 SP",
                    BreedingSortKey::PartnerSt => "對象 ST",
                    BreedingSortKey::PartnerSub => "對象副參和",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::Overall, "總合評價→爆發→危險");
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::Explosion, "總爆發力");
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::Risk, "危險度(低優先)");
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::PartnerSp, "對象 SP");
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::PartnerSt, "對象 ST");
                    ui.selectable_value(&mut self.breeding_sort, BreedingSortKey::PartnerSub, "對象副參和");
                });
        });

        // 過濾與排序候選配對
        let kw = self.breeding_search.trim().to_lowercase();
        let mut filtered: Vec<&BreedingResult> = self
            .breeding_results
            .iter()
            .filter(|r| {
                if self.breeding_only_player && !r.partner_is_player {
                    return false;
                }
                if self.breeding_hide_retired && r.partner_is_retired {
                    return false;
                }
                if self.breeding_outbreed_only && !r.is_outbreed {
                    return false;
                }
                if self.breeding_low_risk_only && r.risk > 2 {
                    return false;
                }
                if let Some(a) = self.breeding_area_filter {
                    if r.partner_area != a {
                        return false;
                    }
                }
                if !kw.is_empty()
                    && !r.partner_name.to_lowercase().contains(&kw)
                    && !r.partner_line_name.to_lowercase().contains(&kw)
                    && !r.summary.to_lowercase().contains(&kw)
                {
                    return false;
                }
                true
            })
            .collect();

        filtered.sort_by(|a, b| match self.breeding_sort {
            BreedingSortKey::Overall => b
                .overall_grade
                .cmp(&a.overall_grade)
                .then_with(|| b.explosion.cmp(&a.explosion))
                .then_with(|| a.risk.cmp(&b.risk))
                .then_with(|| b.overall_score.cmp(&a.overall_score))
                .then_with(|| b.partner_sp.cmp(&a.partner_sp)),
            BreedingSortKey::Explosion => b
                .explosion
                .cmp(&a.explosion)
                .then_with(|| b.overall_grade.cmp(&a.overall_grade))
                .then_with(|| a.risk.cmp(&b.risk))
                .then_with(|| b.partner_sp.cmp(&a.partner_sp)),
            BreedingSortKey::Risk => a
                .risk
                .cmp(&b.risk)
                .then_with(|| b.overall_grade.cmp(&a.overall_grade))
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSp => b
                .partner_sp
                .cmp(&a.partner_sp)
                .then_with(|| b.overall_grade.cmp(&a.overall_grade))
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSt => b
                .partner_st
                .cmp(&a.partner_st)
                .then_with(|| b.overall_grade.cmp(&a.overall_grade))
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSub => b
                .partner_sub_total
                .cmp(&a.partner_sub_total)
                .then_with(|| b.overall_grade.cmp(&a.overall_grade))
                .then_with(|| b.explosion.cmp(&a.explosion)),
        });

        ui.label(
            egui::RichText::new(format!(
                "共比對 {} 頭{}，符合條件 {} 筆（虛擬捲動全列顯示；爆發力已含種牡馬設施 +3）",
                self.breeding_results.len(),
                partner_role,
                filtered.len()
            ))
            .size(14.5)
            .color(egui::Color32::from_rgb(150, 210, 255)),
        );
        ui.separator();

        let selected_pair: Option<BreedingResult> = self
            .breeding_selected_partner
            .and_then(|pid| filtered.iter().find(|r| r.partner_id == pid).map(|&r| r.clone()));

        // 與血統支配率相同做法：先用底部面板固定配種爆發力明細並限制捲軸高度，不撐大視窗
        if let Some(pair) = selected_pair {
            let detail_scroll_h = (ui.available_height() * 0.30).clamp(110.0, 210.0);
            egui::TopBottomPanel::bottom(egui::Id::new("wp8_breeding_detail_panel"))
                .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 4.0)))
                .show_separator_line(true)
                .show_inside(ui, |ui| {
                    let mut extra_tags = Vec::new();
                    if !pair.partner_mare_line.is_empty() {
                        let prefix = match pair.partner_mare_rank {
                            2 => "名牝系:",
                            1 => "主流牝系:",
                            _ => "牝系:",
                        };
                        extra_tags.push(format!("{}{}", prefix, pair.partner_mare_line));
                    }
                    if pair.partner_hyaku_rank > 0 {
                        extra_tags.push(format!("100選#{}", pair.partner_hyaku_rank));
                    }
                    if pair.partner_is_dmatch {
                        extra_tags.push("DM冠".to_string());
                    }
                    if pair.partner_is_triple_crown {
                        extra_tags.push("三冠".to_string());
                    }
                    if !pair.partner_breeding_tag.is_empty() {
                        extra_tags.push(pair.partner_breeding_tag.to_string());
                    }
                    let extra_str = if extra_tags.is_empty() {
                        String::new()
                    } else {
                        format!(" ｜ {}", extra_tags.join(" / "))
                    };

                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("配對明細：【{} × {}】", base.name, pair.partner_name))
                                .size(15.5)
                                .color(egui::Color32::from_rgb(255, 230, 140))
                                .strong(),
                        );
                        let (gr, gg, gb) = pair.overall_grade.color_rgb();
                        ui.label("總合評價");
                        ui.colored_label(
                            egui::Color32::from_rgb(gr, gg, gb),
                            egui::RichText::new(format!("{}({})", pair.overall_grade.label(), pair.overall_score)).strong(),
                        );
                        ui.label("｜ 總爆發力");
                        let exp_color = if pair.explosion >= 30 {
                            egui::Color32::from_rgb(255, 115, 115)
                        } else if pair.explosion >= 20 {
                            egui::Color32::from_rgb(90, 235, 130)
                        } else if pair.explosion >= 12 {
                            egui::Color32::from_rgb(255, 215, 95)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        };
                        ui.colored_label(exp_color, egui::RichText::new(format!("{}", pair.explosion)).strong());
                        ui.label("｜ 危險度");
                        let risk_color = if pair.risk == 0 {
                            egui::Color32::from_rgb(100, 225, 140)
                        } else if pair.risk <= 2 {
                            egui::Color32::from_rgb(255, 215, 95)
                        } else {
                            egui::Color32::from_rgb(255, 110, 110)
                        };
                        ui.colored_label(risk_color, egui::RichText::new(format!("{}", pair.risk)).strong());
                        ui.label(
                            egui::RichText::new(format!(
                                "｜ 對象系統：{} ｜ 毛色：{}{}",
                                pair.partner_line_name, pair.partner_keiro, extra_str
                            ))
                            .size(14.5)
                            .color(egui::Color32::from_rgb(175, 225, 255)),
                        );
                    });

                    if !pair.inbreeds.is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 140, 115),
                            format!("近親祖先：{}", pair.inbreeds.join("、")),
                        );
                    }

                    egui::ScrollArea::vertical()
                        .id_source("wp8_breeding_detail_scroll")
                        .auto_shrink([false, true])
                        .max_height(detail_scroll_h)
                        .show(ui, |ui| {
                            egui::Grid::new("wp8_breeding_detail_grid")
                                .striped(true)
                                .spacing([12.0, 3.0])
                                .show(ui, |ui| {
                                    for it in &pair.items {
                                        ui.label(egui::RichText::new(&it.name).strong());
                                        if it.points > 0 {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(90, 235, 130),
                                                format!("爆發 +{}", it.points),
                                            );
                                        } else {
                                            ui.label("-");
                                        }
                                        if it.risk > 0 {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(255, 120, 120),
                                                format!("危險 +{}", it.risk),
                                            );
                                        } else {
                                            ui.label("");
                                        }
                                        ui.label(egui::RichText::new(&it.detail).size(14.5).color(egui::Color32::GRAY));
                                        ui.end_row();
                                    }
                                });
                        });
                });
        }

        let row_h = 24.0_f32;
        let col_gap = 8.0_f32;
        let body_h = (ui.available_height() - row_h - 36.0).max(80.0);
        let br_cols: [(&str, f32); 10] = [
            ("對象馬名", 195.0),
            ("區", 48.0),
            ("齡", 38.0),
            ("SP", 42.0),
            ("ST", 42.0),
            ("副和", 48.0),
            ("評價", 46.0),
            ("爆發力", 60.0),
            ("危險", 48.0),
            ("成立配合理論摘要", 620.0),
        ];
        let total_w: f32 = br_cols.iter().map(|(_, w)| *w).sum::<f32>() + col_gap * (br_cols.len() - 1) as f32;

        egui::ScrollArea::horizontal()
            .id_source("wp8_breeding_table_hscroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(total_w + 16.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    for &(hdr, w) in &br_cols {
                        fixed_cell(ui, w, row_h, |ui| {
                            ui.label(egui::RichText::new(hdr).strong());
                        });
                    }
                });
                ui.separator();

                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::vertical()
                    .id_source("wp8_breeding_table_vscroll")
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .max_height(body_h)
                    .show_rows(ui, row_h, filtered.len(), |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for idx in row_range {
                            let r = filtered[idx];
                            let is_sel = self.breeding_selected_partner == Some(r.partner_id);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = col_gap;
                                let row_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(total_w, row_h));
                                if is_sel {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        2.0,
                                        egui::Color32::from_rgba_unmultiplied(45, 95, 160, 110),
                                    );
                                } else if idx % 2 == 1 {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        0.0,
                                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                                    );
                                }

                                fixed_cell(ui, br_cols[0].1, row_h, |ui| {
                                    if ui.selectable_label(is_sel, &r.partner_name).clicked() {
                                        self.breeding_selected_partner = Some(r.partner_id);
                                        ui.ctx().request_repaint();
                                    }
                                });
                                fixed_cell(ui, br_cols[1].1, row_h, |ui| {
                                    ui.label(area_label_zh(r.partner_area));
                                });
                                fixed_cell(ui, br_cols[2].1, row_h, |ui| {
                                    ui.label(format!("{}", r.partner_age));
                                });
                                fixed_cell(ui, br_cols[3].1, row_h, |ui| {
                                    ui.label(format!("{}", r.partner_sp));
                                });
                                fixed_cell(ui, br_cols[4].1, row_h, |ui| {
                                    ui.label(format!("{}", r.partner_st));
                                });
                                fixed_cell(ui, br_cols[5].1, row_h, |ui| {
                                    ui.label(format!("{}", r.partner_sub_total));
                                });
                                fixed_cell(ui, br_cols[6].1, row_h, |ui| {
                                    let (gr, gg, gb) = r.overall_grade.color_rgb();
                                    ui.colored_label(
                                        egui::Color32::from_rgb(gr, gg, gb),
                                        egui::RichText::new(r.overall_grade.label()).strong(),
                                    )
                                    .on_hover_text(format!("綜合評分：{}", r.overall_score));
                                });
                                fixed_cell(ui, br_cols[7].1, row_h, |ui| {
                                    let exp_color = if r.explosion >= 30 {
                                        egui::Color32::from_rgb(255, 115, 115)
                                    } else if r.explosion >= 20 {
                                        egui::Color32::from_rgb(90, 235, 130)
                                    } else if r.explosion >= 12 {
                                        egui::Color32::from_rgb(255, 215, 95)
                                    } else {
                                        egui::Color32::LIGHT_GRAY
                                    };
                                    ui.colored_label(exp_color, egui::RichText::new(format!("{}", r.explosion)).strong());
                                });
                                fixed_cell(ui, br_cols[8].1, row_h, |ui| {
                                    let risk_color = if r.risk == 0 {
                                        egui::Color32::from_rgb(100, 225, 140)
                                    } else if r.risk <= 2 {
                                        egui::Color32::from_rgb(255, 215, 95)
                                    } else {
                                        egui::Color32::from_rgb(255, 110, 110)
                                    };
                                    ui.colored_label(risk_color, format!("{}", r.risk));
                                });
                                fixed_cell(ui, br_cols[9].1, row_h, |ui| {
                                    ui.label(&r.summary).on_hover_text(&r.summary);
                                });
                            });
                        }
                    });
            });
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        show_translator: &mut bool,
        show_cycle: &mut bool,
        cycle_sire_tags: &HashMap<u32, String>,
        locked: bool,
        default_pos: egui::Pos2,
    ) -> Option<egui::Rect> {
        let mut win_open = true;
        let now = ctx.input(|i| i.time);
        let screen_size = ctx.screen_rect().size();
        let monitor_h = current_monitor_work_height(ctx, default_pos);
        // 預留標題列與視窗邊框（約 44px），使看馬器總高限制在目前螢幕可用高度（不含工作列）的 90%
        let max_h = (monitor_h * 0.90 - 44.0).max(420.0).min(screen_size.y);
        let default_w = 1440.0_f32.min((screen_size.x - 40.0).max(860.0));
        let default_h = max_h;

        let resp = egui::Window::new(
            egui::RichText::new(concat!(
                "WP8 2018 看馬器 (Alt+H 重讀 / Alt+T 翻譯) Ver. ",
                env!("CARGO_PKG_VERSION")
            ))
            .size(17.5)
            .strong(),
        )
        .id(egui::Id::new("wp8_horse_viewer_window"))
        .open(&mut win_open)
        .collapsible(false)
        .resizable(true)
        .movable(!locked)
        .default_pos(default_pos)
        .default_size(egui::vec2(default_w, default_h))
        .min_width(820.0)
        .min_height(420.0)
        .max_size(egui::vec2(screen_size.x, max_h))
        .show(ctx, |ui| {
            self.show_window_contents(ctx, ui, show_translator, show_cycle, cycle_sire_tags, now);
        });

        if !win_open {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        resp.map(|r| r.response.rect)
    }
}
