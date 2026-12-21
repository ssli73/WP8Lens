use crate::config::{AppConfig, save_horse_filters};
use crate::wp8_breeding::{BreedingResult, simulate_for_horse};
use crate::wp8_data::{
    DominanceStats, HorseCategory, HorseRow, Wp8Snapshot, area_label_zh, growth_power_zh,
    growth_type_zh, read_wp8_snapshot, running_style_zh, sub_grade, temperament_zh, turf_label_zh,
    write_child_horse_lifespan, write_race_horse_status,
};
use crate::wp8_mem::GameVersion;
use crate::wp8_races::{
    SERIES_LIST, SUMMIT_EUROPE, SUMMIT_USA, SeriesGroup, matches_race, matches_series,
};
use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Speed,
    Stamina,
    SubTotal,
    Age,
    Lifespan,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BreedingSortKey {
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
    search: String,
    sort_key: SortKey,
    sort_desc: bool,
    selected_id: Option<(HorseCategory, u32)>,
    dominance_base: Option<u32>,
    dominance_target: Option<u32>,
    dominance_depth: u32,
    dominance_cache: Option<DominanceStats>,
    snapshot: Option<Wp8Snapshot>,
    status: String,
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

    // 配種模擬（第一階段：一對多全場爆發力排行）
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
            search: String::new(),
            sort_key: SortKey::Speed,
            sort_desc: true,
            selected_id: None,
            dominance_base: None,
            dominance_target: None,
            dominance_depth: 0,
            dominance_cache: None,
            snapshot: None,
            status: "按「讀取記憶體」同步遊戲內馬匹資料".to_string(),
            snapshot_rev: 0,
            race_filter_mode: RaceFilterMode::None,
            series_group: SeriesGroup::Japan,
            selected_series_idx: 0,
            selected_series_race_idx: None,
            summit_region: SummitRegion::Europe,
            selected_summit_race_idx: 0,
            filter_race_gender: true,
            filter_race_age: true,
            breeding_base: None,
            breeding_results: Vec::new(),
            breeding_selected_partner: None,
            breeding_only_player: false,
            breeding_hide_retired: true,
            breeding_outbreed_only: false,
            breeding_low_risk_only: false,
            breeding_area_filter: None,
            breeding_search: String::new(),
            breeding_sort: BreedingSortKey::Explosion,
        }
    }
}

impl HorseViewerUi {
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
        self.breeding_selected_partner = results.first().map(|r| r.partner_id);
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
            let btn_back = egui::Button::new(
                egui::RichText::new("← 返回馬匹清單")
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(egui::Color32::from_rgb(90, 90, 100));
            if ui.add(btn_back).clicked() {
                self.breeding_base = None;
                self.breeding_results.clear();
                self.breeding_selected_partner = None;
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
                .size(14.0)
                .color(egui::Color32::from_rgb(255, 225, 130))
                .strong(),
            );
        });

        // 對象篩選與排序列
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.breeding_only_player,
                format!("只看自家{}", partner_role),
            );
            ui.checkbox(&mut self.breeding_hide_retired, "隱藏引退");
            ui.checkbox(&mut self.breeding_outbreed_only, "僅限非近親(Out)");
            ui.checkbox(&mut self.breeding_low_risk_only, "危險度≤2");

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
                    .desired_width(200.0),
            );
            ui.separator();
            ui.label("排序：");
            egui::ComboBox::from_id_source("wp8_breeding_sort_combo")
                .selected_text(match self.breeding_sort {
                    BreedingSortKey::Explosion => "總爆發力",
                    BreedingSortKey::Risk => "危險度(低優先)",
                    BreedingSortKey::PartnerSp => "對象 SP",
                    BreedingSortKey::PartnerSt => "對象 ST",
                    BreedingSortKey::PartnerSub => "對象副參和",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.breeding_sort,
                        BreedingSortKey::Explosion,
                        "總爆發力",
                    );
                    ui.selectable_value(
                        &mut self.breeding_sort,
                        BreedingSortKey::Risk,
                        "危險度(低優先)",
                    );
                    ui.selectable_value(
                        &mut self.breeding_sort,
                        BreedingSortKey::PartnerSp,
                        "對象 SP",
                    );
                    ui.selectable_value(
                        &mut self.breeding_sort,
                        BreedingSortKey::PartnerSt,
                        "對象 ST",
                    );
                    ui.selectable_value(
                        &mut self.breeding_sort,
                        BreedingSortKey::PartnerSub,
                        "對象副參和",
                    );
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
            BreedingSortKey::Explosion => b
                .explosion
                .cmp(&a.explosion)
                .then_with(|| a.risk.cmp(&b.risk))
                .then_with(|| b.partner_sp.cmp(&a.partner_sp)),
            BreedingSortKey::Risk => a
                .risk
                .cmp(&b.risk)
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSp => b
                .partner_sp
                .cmp(&a.partner_sp)
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSt => b
                .partner_st
                .cmp(&a.partner_st)
                .then_with(|| b.explosion.cmp(&a.explosion)),
            BreedingSortKey::PartnerSub => b
                .partner_sub_total
                .cmp(&a.partner_sub_total)
                .then_with(|| b.explosion.cmp(&a.explosion)),
        });

        ui.label(
            egui::RichText::new(format!(
                "共比對 {} 頭{}，符合條件 {} 筆（顯示前 150 名；爆發力未計入牧場設施 +0~3）",
                self.breeding_results.len(),
                partner_role,
                filtered.len()
            ))
            .size(12.5)
            .color(egui::Color32::from_rgb(150, 210, 255)),
        );
        ui.separator();

        let mut selected_pair: Option<BreedingResult> = None;
        egui::ScrollArea::both()
            .id_source("wp8_breeding_table_scroll")
            .max_height(300.0)
            .show(ui, |ui| {
                egui::Grid::new("wp8_breeding_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for hdr in [
                            "對象馬名",
                            "區",
                            "齡",
                            "SP",
                            "ST",
                            "副和",
                            "爆發力",
                            "危險",
                            "成立配合理論摘要",
                        ] {
                            ui.label(egui::RichText::new(hdr).strong());
                        }
                        ui.end_row();

                        for &r in filtered.iter().take(150) {
                            let is_sel = self.breeding_selected_partner == Some(r.partner_id);
                            if is_sel {
                                selected_pair = Some(r.clone());
                            }
                            if ui.selectable_label(is_sel, &r.partner_name).clicked() {
                                self.breeding_selected_partner = Some(r.partner_id);
                                selected_pair = Some(r.clone());
                            }
                            ui.label(area_label_zh(r.partner_area));
                            ui.label(format!("{}", r.partner_age));
                            ui.label(format!("{}", r.partner_sp));
                            ui.label(format!("{}", r.partner_st));
                            ui.label(format!("{}", r.partner_sub_total));

                            let exp_color = if r.explosion >= 30 {
                                egui::Color32::from_rgb(255, 115, 115)
                            } else if r.explosion >= 20 {
                                egui::Color32::from_rgb(90, 235, 130)
                            } else if r.explosion >= 12 {
                                egui::Color32::from_rgb(255, 215, 95)
                            } else {
                                egui::Color32::LIGHT_GRAY
                            };
                            ui.colored_label(
                                exp_color,
                                egui::RichText::new(format!("{}", r.explosion)).strong(),
                            );

                            let risk_color = if r.risk == 0 {
                                egui::Color32::from_rgb(100, 225, 140)
                            } else if r.risk <= 2 {
                                egui::Color32::from_rgb(255, 215, 95)
                            } else {
                                egui::Color32::from_rgb(255, 110, 110)
                            };
                            ui.colored_label(risk_color, format!("{}", r.risk));
                            ui.label(&r.summary);
                            ui.end_row();
                        }
                    });
            });

        // 底部：選中配對的逐項計分明細
        if let Some(pair) = selected_pair {
            ui.separator();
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
            if !pair.partner_breeding_tag.is_empty() {
                extra_tags.push(pair.partner_breeding_tag.to_string());
            }
            let extra_str = if extra_tags.is_empty() {
                String::new()
            } else {
                format!(" ｜ {}", extra_tags.join(" / "))
            };
            ui.label(
                egui::RichText::new(format!(
                    "配對明細：【{} × {}】總爆發力 {} ｜ 危險度 {} ｜ 對象系統：{} ｜ 毛色：{}{}",
                    base.name,
                    pair.partner_name,
                    pair.explosion,
                    pair.risk,
                    pair.partner_line_name,
                    pair.partner_keiro,
                    extra_str
                ))
                .size(13.5)
                .color(egui::Color32::from_rgb(255, 230, 140))
                .strong(),
            );

            if !pair.inbreeds.is_empty() {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 140, 115),
                    format!("近親祖先：{}", pair.inbreeds.join("、")),
                );
            }

            egui::ScrollArea::vertical()
                .id_source("wp8_breeding_detail_scroll")
                .max_height(125.0)
                .show(ui, |ui| {
                    egui::Grid::new("wp8_breeding_detail_grid")
                        .striped(true)
                        .spacing([12.0, 2.0])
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
                                ui.label(
                                    egui::RichText::new(&it.detail)
                                        .size(12.5)
                                        .color(egui::Color32::GRAY),
                                );
                                ui.end_row();
                            }
                        });
                });
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        show_translator: &mut bool,
        show_cycle: &mut bool,
        locked: bool,
        default_pos: egui::Pos2,
    ) -> Option<egui::Rect> {
        let mut win_open = true;
        let resp = egui::Window::new(
            egui::RichText::new(concat!(
                "WP8 2018 看馬器 (Alt+H 重讀 / Alt+T 翻譯) Ver. ",
                env!("CARGO_PKG_VERSION")
            ))
            .size(15.5)
            .strong(),
        )
        .id(egui::Id::new("wp8_horse_viewer_window"))
        .open(&mut win_open)
        .collapsible(false)
        .resizable(true)
        .movable(!locked)
        .default_pos(default_pos)
        .default_size(egui::vec2(980.0, 640.0))
        .min_width(720.0)
        .show(ctx, |ui| {
            // 第一排：版本選擇、讀取按鈕、馬匹分頁、重要比賽選項與翻譯助手開關
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_source("wp8_ver_combo")
                    .selected_text(self.version.label())
                    .show_ui(ui, |ui| {
                        for v in GameVersion::ALL {
                            ui.selectable_value(&mut self.version, v, v.label());
                        }
                    });

                let btn_reload = egui::Button::new(
                    egui::RichText::new("讀取記憶體")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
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
                    self.breeding_base = None;
                }

                ui.separator();
                let series_active =
                    self.breeding_base.is_none() && self.race_filter_mode == RaceFilterMode::Series;
                let btn_series = egui::Button::new(
                    egui::RichText::new("3冠・シリーズ一覧")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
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
                    self.breeding_base = None;
                    self.race_filter_mode = if series_active {
                        RaceFilterMode::None
                    } else {
                        RaceFilterMode::Series
                    };
                }

                let summit_active =
                    self.breeding_base.is_none() && self.race_filter_mode == RaceFilterMode::Summit;
                let btn_summit = egui::Button::new(
                    egui::RichText::new("世界頂上決戦")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(if summit_active {
                    egui::Color32::from_rgb(125, 65, 175)
                } else {
                    egui::Color32::from_rgb(70, 70, 78)
                });
                if ui
                    .add(btn_summit)
                    .on_hover_text("依世界頂上決戦（欧州／米国）各戰篩選符合距離適性(±200m)與場地的馬匹")
                    .clicked()
                {
                    self.breeding_base = None;
                    self.race_filter_mode = if summit_active {
                        RaceFilterMode::None
                    } else {
                        RaceFilterMode::Summit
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
                if ui
                    .add(btn_cycle)
                    .on_hover_text("開啟／隱藏 8 系循環獨立規劃視窗")
                    .clicked()
                {
                    *show_cycle = !*show_cycle;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (tr_label, tr_bg) = if *show_translator {
                        ("翻譯助手：開 (Alt+T)", egui::Color32::from_rgb(28, 125, 65))
                    } else {
                        ("翻譯助手 (Alt+T)", egui::Color32::from_rgb(75, 85, 110))
                    };
                    let btn_tr = egui::Button::new(
                        egui::RichText::new(tr_label)
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(tr_bg);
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

            // 第二排：篩選與搜尋
            ui.horizontal_wrapped(|ui| {
                let mut filter_changed = false;
                filter_changed |= ui.checkbox(&mut self.only_player, "只看自家馬").changed();
                filter_changed |= ui
                    .checkbox(&mut self.only_current_char, "只看畫面中馬匹")
                    .changed();
                filter_changed |= ui.checkbox(&mut self.hide_retired, "隱藏引退").changed();
                if filter_changed {
                    save_horse_filters(
                        self.only_player,
                        self.only_current_char,
                        self.hide_retired,
                    );
                }

                // 方案 1：配種胚子快篩（能力因子／稻妻疾風資格）
                if matches!(self.category, HorseCategory::Sire | HorseCategory::Dam) {
                    ui.checkbox(&mut self.only_has_factor, "有因子");
                }
                ui.checkbox(&mut self.only_special_tag, "稻妻/疾風");
                ui.checkbox(&mut self.only_meihin, "名牝系");

                ui.separator();
                ui.label("搜尋：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("馬名 / 父名 / 母名 / 系統")
                        .desired_width(150.0),
                );
                ui.separator();
                ui.label("排序：");
                egui::ComboBox::from_id_source("wp8_sort_combo")
                    .selected_text(match self.sort_key {
                        SortKey::Speed => "速度 SP",
                        SortKey::Stamina => "耐力 ST",
                        SortKey::SubTotal => "副參總和",
                        SortKey::Age => "年齡",
                        SortKey::Lifespan => "壽命",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort_key, SortKey::Speed, "速度 SP");
                        ui.selectable_value(&mut self.sort_key, SortKey::Stamina, "耐力 ST");
                        ui.selectable_value(&mut self.sort_key, SortKey::SubTotal, "副參總和");
                        ui.selectable_value(&mut self.sort_key, SortKey::Age, "年齡");
                        ui.selectable_value(&mut self.sort_key, SortKey::Lifespan, "壽命");
                    });
                if ui
                    .button(if self.sort_desc {
                        "降冪 ▼"
                    } else {
                        "升冪 ▲"
                    })
                    .clicked()
                {
                    self.sort_desc = !self.sort_desc;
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
                                    if ui
                                        .selectable_label(self.series_group == g, g.label())
                                        .clicked()
                                    {
                                        self.series_group = g;
                                        if let Some(first_idx) =
                                            SERIES_LIST.iter().position(|s| s.group == g)
                                        {
                                            self.selected_series_idx = first_idx;
                                            self.selected_series_race_idx = None;
                                        }
                                    }
                                }
                                ui.separator();
                                ui.checkbox(&mut self.filter_race_gender, "套用性別限定");
                                ui.checkbox(&mut self.filter_race_age, "套用年齡限定")
                                    .on_hover_text("僅套用於現役馬（2歲／3歲／3歲以上）；幼駒與種馬分頁不受限制");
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
                                        .selectable_label(
                                            self.selected_series_race_idx.is_none(),
                                            all_lbl,
                                        )
                                        .clicked()
                                    {
                                        self.selected_series_race_idx = None;
                                    }
                                    for (r_idx, r) in series.races.iter().enumerate() {
                                        let lbl = format!(
                                            "{} ({}{}・{})",
                                            r.name,
                                            r.surface.label(),
                                            r.dist_label(),
                                            r.age.label()
                                        );
                                        if ui
                                            .selectable_label(
                                                self.selected_series_race_idx == Some(r_idx),
                                                lbl,
                                            )
                                            .on_hover_text(format!(
                                                "舉辦：{}｜{}｜{}",
                                                r.week,
                                                r.age.label(),
                                                r.gender.label()
                                            ))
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
                                    .selectable_label(
                                        self.summit_region == SummitRegion::Europe,
                                        "欧州（西元尾數 5 年）",
                                    )
                                    .clicked()
                                {
                                    self.summit_region = SummitRegion::Europe;
                                    self.selected_summit_race_idx = 0;
                                }
                                if ui
                                    .selectable_label(
                                        self.summit_region == SummitRegion::Usa,
                                        "米国（西元尾數 0 年）",
                                    )
                                    .clicked()
                                {
                                    self.summit_region = SummitRegion::Usa;
                                    self.selected_summit_race_idx = 0;
                                }
                                ui.separator();
                                ui.checkbox(&mut self.filter_race_gender, "套用性別限定");
                                ui.checkbox(&mut self.filter_race_age, "套用年齡限定")
                                    .on_hover_text("僅套用於現役馬（2歲／3歲／3歲以上）；幼駒與種馬分頁不受限制");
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
                                    let lbl = format!(
                                        "{} ({}{}・{})",
                                        r.name,
                                        r.surface.label(),
                                        r.dist_label(),
                                        r.age.label()
                                    );
                                    if ui
                                        .selectable_label(self.selected_summit_race_idx == r_idx, lbl)
                                        .on_hover_text(format!(
                                            "舉辦：{}｜{}｜{}",
                                            r.week,
                                            r.age.label(),
                                            r.gender.label()
                                        ))
                                        .clicked()
                                    {
                                        self.selected_summit_race_idx = r_idx;
                                    }
                                }
                            });
                        });
                }
                RaceFilterMode::None => {}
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

                    if !kw.is_empty()
                        && !h.name.to_lowercase().contains(&kw)
                        && !h.father_name.to_lowercase().contains(&kw)
                        && !h.mother_name.to_lowercase().contains(&kw)
                        && !h.family_line_name.to_lowercase().contains(&kw)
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
                                if !matches_race(
                                    h,
                                    race,
                                    self.filter_race_gender,
                                    self.filter_race_age,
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

            rows.sort_by(|a, b| {
                let ord = match self.sort_key {
                    SortKey::Speed => a.abl.speed.cmp(&b.abl.speed),
                    SortKey::Stamina => a.abl.stamina.cmp(&b.abl.stamina),
                    SortKey::SubTotal => a.abl.sub_total().cmp(&b.abl.sub_total()),
                    SortKey::Age => a.age.cmp(&b.age),
                    SortKey::Lifespan => a.lifespan.cmp(&b.lifespan),
                };
                if self.sort_desc { ord.reverse() } else { ord }
            });

            // 狀態列
            let status_line = match self.race_filter_mode {
                RaceFilterMode::None => self.status.clone(),
                RaceFilterMode::Series => {
                    let s_name = SERIES_LIST
                        .get(self.selected_series_idx)
                        .map(|s| match self.selected_series_race_idx {
                            Some(ri) => format!("{}・{}", s.name, s.races[ri].name),
                            None => format!("{}・全賽道", s.name),
                        })
                        .unwrap_or_default();
                    format!(
                        "{} ｜ 篩選【{}】符合 {} 頭（適距±200m＋場地＋性別＋年齡）",
                        self.status,
                        s_name,
                        rows.len()
                    )
                }
                RaceFilterMode::Summit => {
                    let summit_races = match self.summit_region {
                        SummitRegion::Europe => SUMMIT_EUROPE,
                        SummitRegion::Usa => SUMMIT_USA,
                    };
                    let r_name = summit_races
                        .get(self.selected_summit_race_idx)
                        .map(|r| r.name)
                        .unwrap_or("");
                    let reg = match self.summit_region {
                        SummitRegion::Europe => "欧州",
                        SummitRegion::Usa => "米国",
                    };
                    format!(
                        "{} ｜ 篩選【世界頂上決戦({})・{}】符合 {} 頭（適距±200m＋場地＋性別＋年齡）",
                        self.status,
                        reg,
                        r_name,
                        rows.len()
                    )
                }
            };
            ui.label(
                egui::RichText::new(status_line)
                    .size(13.0)
                    .color(egui::Color32::from_rgb(150, 210, 255)),
            );
            ui.separator();

            // 表格顯示（上限前 300 筆維持 60fps 流暢捲動）
            let mut selected_detail: Option<HorseRow> = None;
            egui::ScrollArea::both()
                .id_source("wp8_horse_table_scroll")
                .max_height(330.0)
                .show(ui, |ui| {
                    egui::Grid::new("wp8_horse_grid")
                        .striped(true)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            for h in [
                                "馬名",
                                "齡",
                                "性",
                                "SP",
                                "ST",
                                "副和",
                                "力/瞬/根/柔/精/賢/健",
                                "適距",
                                "場地",
                                "跑法",
                                "成型/力",
                                "成度",
                                "壽命",
                                "氣性",
                                "備註",
                            ] {
                                ui.label(egui::RichText::new(h).strong());
                            }
                            ui.end_row();

                            for &h in rows.iter().take(300) {
                                let is_sel = self.selected_id == Some((h.category, h.id));
                                if is_sel {
                                    selected_detail = Some(h.clone());
                                }
                                let is_cur = h.id == current_id && current_id != 0;
                                let name_txt = if is_cur {
                                    format!("★ {}", h.name)
                                } else {
                                    h.name.clone()
                                };

                                if ui.selectable_label(is_sel, name_txt).clicked() {
                                    self.selected_id = Some((h.category, h.id));
                                    selected_detail = Some(h.clone());
                                }
                                ui.label(format!("{}", h.age));
                                ui.label(h.gender_zh);

                                let sp_color = if h.abl.speed >= 70 {
                                    egui::Color32::from_rgb(255, 110, 110)
                                } else if h.abl.speed >= 65 {
                                    egui::Color32::from_rgb(255, 210, 90)
                                } else {
                                    egui::Color32::LIGHT_GRAY
                                };
                                ui.colored_label(sp_color, format!("{}", h.abl.speed));
                                ui.label(format!("{}", h.abl.stamina));
                                ui.label(format!("{}", h.abl.sub_total()));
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

                                let (d_min, d_max) = h.abl.distance_range();
                                ui.label(format!("{}~{}", d_min, d_max));
                                ui.label(turf_label_zh(h.abl.babatekisei));
                                ui.label(running_style_zh(h.abl.senpou));
                                ui.label(format!(
                                    "{}/{}",
                                    growth_type_zh(h.abl.seichougata),
                                    growth_power_zh(h.abl.seichouryoku)
                                ));
                                ui.label(format!("{}", h.growth_prog));
                                ui.label(format!("{}", h.lifespan));
                                ui.label(temperament_zh(h.abl.kisyou));
                                ui.label(&h.extra_note);
                                ui.end_row();
                            }
                        });
                });

            drop(rows);

            // 底部選中馬匹詳細列、配種基因標籤、配種模擬按鈕、種公馬支配率與快捷修改
            if let Some(h) = selected_detail {
                ui.separator();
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
                    .size(14.0)
                    .color(egui::Color32::from_rgb(255, 230, 140)),
                );

                // 方案 1：配種基因標籤列＋方案 2「配種模擬」入口按鈕
                ui.horizontal_wrapped(|ui| {
                    let line_txt = if h.family_line_name.is_empty() {
                        "系統：未知".to_string()
                    } else if h.parent_line_name.is_empty()
                        || h.family_line_name.starts_with(&h.parent_line_name)
                    {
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
                        .size(13.0)
                        .color(egui::Color32::from_rgb(175, 225, 255)),
                    );

                    if matches!(h.category, HorseCategory::Sire | HorseCategory::Dam) {
                        ui.separator();
                        let sim_btn_lbl = if h.category == HorseCategory::Dam {
                            "配種模擬（全場種公馬排行）"
                        } else {
                            "配種模擬（全場繁殖母馬排行）"
                        };
                        let btn_sim = egui::Button::new(
                            egui::RichText::new(sim_btn_lbl)
                                .color(egui::Color32::WHITE)
                                .strong(),
                        )
                        .fill(egui::Color32::from_rgb(35, 130, 75));
                        if ui.add(btn_sim).clicked() {
                            self.open_breeding_sim(&h);
                            return;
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

                        if self.dominance_cache.as_ref().map(|d| d.target_blood_num)
                            != self.dominance_target
                        {
                            self.dominance_cache = self.dominance_target.and_then(|bn| {
                                self.snapshot.as_ref().and_then(|s| s.calc_dominance(bn))
                            });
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
                                    .size(13.5)
                                    .color(egui::Color32::from_rgb(120, 205, 255))
                                    .strong(),
                                );
                                ui.colored_label(
                                    region_color(dom.jp),
                                    format!("日本 {:.2}%", dom.jp),
                                );
                                ui.colored_label(
                                    region_color(dom.us),
                                    format!("美國 {:.2}%", dom.us),
                                );
                                ui.colored_label(
                                    region_color(dom.eu),
                                    format!("歐洲 {:.2}%", dom.eu),
                                );
                                ui.colored_label(world_color, format!("世界 {:.2}%", dom.world));

                                if dom.jp >= 12.0
                                    || dom.us >= 12.0
                                    || dom.eu >= 12.0
                                    || dom.world >= 10.0
                                {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(255, 135, 135),
                                        "★達親系統門檻",
                                    );
                                } else if dom.jp >= 5.0
                                    || dom.us >= 5.0
                                    || dom.eu >= 5.0
                                    || dom.world >= 2.0
                                {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(90, 235, 130),
                                        "★達子系統確立線",
                                    );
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
                                    .size(12.5)
                                    .color(egui::Color32::GRAY),
                                );
                                ui.separator();

                                if let (Some(f_bn), Some(f_name)) =
                                    (dom.father_blood_num, dom.father_name.as_deref())
                                {
                                    let btn_up = egui::Button::new(
                                        egui::RichText::new(format!("⬆ 追溯父代 ({})", f_name))
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgb(45, 95, 150));
                                    if ui.add(btn_up).clicked() {
                                        self.dominance_target = Some(f_bn);
                                        self.dominance_depth += 1;
                                    }
                                } else {
                                    ui.label(
                                        egui::RichText::new("（已達最高父代）")
                                            .size(12.5)
                                            .color(egui::Color32::GRAY),
                                    );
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
                            egui::RichText::new(format!(
                                "疲勞 {} ｜ 壽命 {} ｜ 狀態 {}",
                                h.fatigue, h.lifespan, h.condition
                            ))
                            .size(13.5)
                            .color(egui::Color32::from_rgb(160, 235, 180)),
                        );
                        ui.separator();

                        let mut edit_res: Option<Result<&str, String>> = None;

                        if ui.button("疲勞歸零").clicked() {
                            edit_res = Some(
                                write_race_horse_status(
                                    self.version,
                                    h.id,
                                    Some(0),
                                    None,
                                    None,
                                    false,
                                )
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
                                write_race_horse_status(
                                    self.version,
                                    h.id,
                                    None,
                                    Some(100),
                                    None,
                                    false,
                                )
                                .map(|_| "競爭壽命已回復至 100"),
                            );
                        }
                        if ui.button("絕好調↑").clicked() {
                            edit_res = Some(
                                write_race_horse_status(
                                    self.version,
                                    h.id,
                                    None,
                                    None,
                                    Some(45),
                                    true,
                                )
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
                                Ok(msg) => {
                                    self.refresh();
                                    self.status = format!("【{}】{}（{}）", h.name, msg, self.status);
                                }
                                Err(e) => {
                                    self.status = format!("修改失敗：{}", e);
                                }
                            }
                        }
                    });
                } else if h.category == HorseCategory::Child {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("幼駒壽命 {}", h.lifespan))
                                .size(13.5)
                                .color(egui::Color32::from_rgb(160, 235, 180)),
                        );
                        ui.separator();
                        if ui.button("壽命全滿").clicked() {
                            match write_child_horse_lifespan(self.version, h.id, 100) {
                                Ok(()) => {
                                    self.refresh();
                                    self.status = format!("【{}】幼駒壽命已回復至 100", h.name);
                                }
                                Err(e) => {
                                    self.status = format!("修改失敗：{}", e);
                                }
                            }
                        }
                    });
                }
            }
        });

        if !win_open {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        resp.map(|r| r.response.rect)
    }
}
