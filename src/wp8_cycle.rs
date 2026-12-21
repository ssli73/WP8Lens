use crate::wp8_breeding::{OverallGrade, PairEval, evaluate_pair_full};
use crate::wp8_data::{
    HorseCategory, HorseRow, Wp8Snapshot, area_label_zh, farm_label_zh, is_player_farm,
};
use eframe::egui;
use ini::Ini;
use std::collections::{HashMap, HashSet};

const CYCLE_CONFIG_FILE: &str = "cycle8.ini";
const SLOT_LABELS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CycleStep {
    Step1Lines = 1,
    Step2Sires = 2,
    Step3Pairing = 3,
    Step4Work = 4,
    Step7Gen2 = 7,
}

impl CycleStep {
    fn from_u8(v: u8) -> Self {
        match v {
            2 => Self::Step2Sires,
            3 => Self::Step3Pairing,
            4 => Self::Step4Work,
            7 => Self::Step7Gen2,
            _ => Self::Step1Lines,
        }
    }
}

/// 可指向正式種公馬（blood_num = Some）或未退役預備種公馬（blood_num = None，透過馬名＋雙親血統比對並自動轉正）
#[derive(Clone, Debug, PartialEq, Eq)]
struct SireRef {
    name: String,
    blood_num: Option<u32>,
    father_blood_num: Option<u32>,
    mother_blood_num: Option<u32>,
    root_parent_line_id: Option<u32>,
}

impl SireRef {
    fn from_row(h: &HorseRow) -> Self {
        Self {
            name: h.name.clone(),
            blood_num: h.blood_num,
            father_blood_num: h.father_blood_num,
            mother_blood_num: h.mother_blood_num,
            root_parent_line_id: h.root_parent_line_id,
        }
    }

    fn encode(&self) -> String {
        let opt_s = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        format!(
            "{}|{}|{}|{}|{}",
            opt_s(self.blood_num),
            opt_s(self.father_blood_num),
            opt_s(self.mother_blood_num),
            opt_s(self.root_parent_line_id),
            self.name
        )
    }

    fn decode(raw: &str) -> Option<Self> {
        let mut it = raw.splitn(5, '|');
        let parse_opt = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                t.parse::<u32>().ok()
            }
        };
        let blood_num = parse_opt(it.next()?);
        let father_blood_num = parse_opt(it.next()?);
        let mother_blood_num = parse_opt(it.next()?);
        let root_parent_line_id = parse_opt(it.next()?);
        let name = it.next()?.trim().to_string();
        if name.is_empty() {
            return None;
        }
        Some(Self {
            name,
            blood_num,
            father_blood_num,
            mother_blood_num,
            root_parent_line_id,
        })
    }

    fn matches_row(&self, h: &HorseRow) -> bool {
        if let (Some(a), Some(b)) = (self.blood_num, h.blood_num) {
            return a == b;
        }
        if self.name != h.name {
            return false;
        }
        if let (Some(af), Some(bf)) = (self.father_blood_num, h.father_blood_num) {
            if af != bf {
                return false;
            }
        }
        if let (Some(am), Some(bm)) = (self.mother_blood_num, h.mother_blood_num) {
            if am != bm {
                return false;
            }
        }
        true
    }
}

struct ResolvedSire<'a> {
    row: &'a HorseRow,
    is_prospective: bool,
}

#[derive(Clone, Copy)]
struct PairCellScore {
    best_gen3: usize,
    best_exp: i32,
    top_grade: OverallGrade,
    top_exp: i32,
    top_gen3: usize,
    top_risk: i32,
    dam_count: usize,
}

impl Default for PairCellScore {
    fn default() -> Self {
        Self {
            best_gen3: 0,
            best_exp: 0,
            top_grade: OverallGrade::D,
            top_exp: 0,
            top_gen3: 0,
            top_risk: 0,
            dam_count: 0,
        }
    }
}

#[derive(Clone)]
struct PairingSuggestion {
    pairing: [usize; 8],
    full8_count: usize,
    next_gen_all_8: bool,
    diffs: Vec<(usize, usize, usize)>,
}

struct Step3Cache {
    sync_gen: u64,
    parent_lines: [Option<u32>; 8],
    sires: [Option<SireRef>; 8],
    mat: [[PairCellScore; 8]; 8],
    pair_masks: [u8; 8],
}

struct Step7Cache {
    sync_gen: u64,
    parent_lines: [Option<u32>; 8],
    current_sires: [Option<SireRef>; 8],
    next_sires: [Option<SireRef>; 8],
    mare_lines: [Option<String>; 8],
    filter_key: (bool, bool, bool, bool), // (only_player, hide_retired, same_area_only, include_prospective)
    mat: [[PairCellScore; 8]; 8],
    pair_masks: [u8; 8],
}

pub struct Cycle8Ui {
    step: CycleStep,
    parent_lines: [Option<u32>; 8],
    current_sires: [Option<SireRef>; 8],
    pairing: [usize; 8],
    next_sires: [Option<SireRef>; 8],
    next_pairing: [usize; 8],
    gen2_mare_lines: [Option<String>; 8],
    active_slot: usize,
    gen2_active_slot: usize,

    step1_filter: String,
    step2_include_npc: bool,
    dam_only_player: bool,
    dam_hide_retired: bool,
    dam_same_area_only: bool,
    step5_only_visible_dams: bool,
    dm_strict_maternal_line: bool,
    step5_age_desc: bool,
    next_only_player: bool,
    next_only_direct_offspring: bool,
    selected_dam_key: Option<(HorseCategory, u32)>,
    gen2_only_player: bool,
    gen2_hide_retired: bool,
    gen2_same_area_only: bool,
    gen2_include_prospective_dams: bool,
    gen2_show_all_dams: bool,
    gen2_selected_dam_key: Option<(HorseCategory, u32)>,
    suggestion: Option<PairingSuggestion>,
    gen2_suggestion: Option<PairingSuggestion>,
    notice: String,
    copy_feedback: Option<(String, f64)>,
    sync_gen: u64,
    step3_cache: Option<Step3Cache>,
    step7_cache: Option<Step7Cache>,
}

impl Default for Cycle8Ui {
    fn default() -> Self {
        let mut ui = Self {
            step: CycleStep::Step1Lines,
            parent_lines: [None; 8],
            current_sires: std::array::from_fn(|_| None),
            pairing: [1, 0, 3, 2, 5, 4, 7, 6],
            next_sires: std::array::from_fn(|_| None),
            next_pairing: [1, 0, 3, 2, 5, 4, 7, 6],
            gen2_mare_lines: std::array::from_fn(|_| None),
            active_slot: 0,
            gen2_active_slot: 0,
            step1_filter: String::new(),
            step2_include_npc: true,
            dam_only_player: true,
            dam_hide_retired: true,
            dam_same_area_only: false,
            step5_only_visible_dams: true,
            dm_strict_maternal_line: true,
            step5_age_desc: true,
            next_only_player: true,
            next_only_direct_offspring: false,
            selected_dam_key: None,
            gen2_only_player: true,
            gen2_hide_retired: true,
            gen2_same_area_only: false,
            gen2_include_prospective_dams: true,
            gen2_show_all_dams: false,
            gen2_selected_dam_key: None,
            suggestion: None,
            gen2_suggestion: None,
            notice: String::new(),
            copy_feedback: None,
            sync_gen: 0,
            step3_cache: None,
            step7_cache: None,
        };
        ui.load_state();
        ui
    }
}

impl Cycle8Ui {
    fn load_state(&mut self) {
        let Ok(conf) = Ini::load_from_file(CYCLE_CONFIG_FILE) else {
            return;
        };
        if let Some(sec) = conf.section(Some("STATE")) {
            if let Some(s) = sec.get("step").and_then(|v| v.parse::<u8>().ok()) {
                self.step = CycleStep::from_u8(s);
            }
            if let Some(slot) = sec.get("activeSlot").and_then(|v| v.parse::<usize>().ok()) {
                if slot < 8 {
                    self.active_slot = slot;
                }
            }
            if let Some(slot) = sec
                .get("gen2ActiveSlot")
                .and_then(|v| v.parse::<usize>().ok())
            {
                if slot < 8 {
                    self.gen2_active_slot = slot;
                }
            }
        }
        if let Some(sec) = conf.section(Some("LINES")) {
            for i in 0..8 {
                self.parent_lines[i] = sec
                    .get(format!("L{}", i))
                    .and_then(|v| v.trim().parse::<u32>().ok());
            }
        }
        if let Some(sec) = conf.section(Some("PAIRING")) {
            for i in 0..8 {
                if let Some(p) = sec
                    .get(format!("P{}", i))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                {
                    if p < 8 && p != i {
                        self.pairing[i] = p;
                    }
                }
            }
        }
        if let Some(sec) = conf.section(Some("NEXT_PAIRING")) {
            for i in 0..8 {
                if let Some(p) = sec
                    .get(format!("NP{}", i))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                {
                    if p < 8 && p != i {
                        self.next_pairing[i] = p;
                    }
                }
            }
        }
        if let Some(sec) = conf.section(Some("NEXT_MARE_LINES")) {
            for i in 0..8 {
                self.gen2_mare_lines[i] = sec
                    .get(format!("NM{}", i))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
            }
        }
        if let Some(sec) = conf.section(Some("SIRES")) {
            for i in 0..8 {
                self.current_sires[i] = sec.get(format!("S{}", i)).and_then(SireRef::decode);
            }
        }
        if let Some(sec) = conf.section(Some("NEXT_SIRES")) {
            for i in 0..8 {
                self.next_sires[i] = sec.get(format!("N{}", i)).and_then(SireRef::decode);
            }
        }
    }

    fn save_state(&self) {
        let mut conf = Ini::new();
        conf.with_section(Some("STATE"))
            .set("step", (self.step as u8).to_string())
            .set("activeSlot", self.active_slot.to_string())
            .set("gen2ActiveSlot", self.gen2_active_slot.to_string());
        {
            let mut sec = conf.with_section(Some("LINES"));
            for i in 0..8 {
                sec.set(
                    format!("L{}", i),
                    self.parent_lines[i]
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                );
            }
        }
        {
            let mut sec = conf.with_section(Some("PAIRING"));
            for i in 0..8 {
                sec.set(format!("P{}", i), self.pairing[i].to_string());
            }
        }
        {
            let mut sec = conf.with_section(Some("NEXT_PAIRING"));
            for i in 0..8 {
                sec.set(format!("NP{}", i), self.next_pairing[i].to_string());
            }
        }
        {
            let mut sec = conf.with_section(Some("NEXT_MARE_LINES"));
            for i in 0..8 {
                sec.set(
                    format!("NM{}", i),
                    self.gen2_mare_lines[i].clone().unwrap_or_default(),
                );
            }
        }
        {
            let mut sec = conf.with_section(Some("SIRES"));
            for i in 0..8 {
                sec.set(
                    format!("S{}", i),
                    self.current_sires[i]
                        .as_ref()
                        .map(SireRef::encode)
                        .unwrap_or_default(),
                );
            }
        }
        {
            let mut sec = conf.with_section(Some("NEXT_SIRES"));
            for i in 0..8 {
                sec.set(
                    format!("N{}", i),
                    self.next_sires[i]
                        .as_ref()
                        .map(SireRef::encode)
                        .unwrap_or_default(),
                );
            }
        }
        let _ = conf.write_to_file(CYCLE_CONFIG_FILE);
    }

    /// 每次重新讀取遊戲記憶體後同步：自動將已退役的「預備種公馬」無縫轉正為正式種公馬
    pub fn sync_with_snapshot(&mut self, snap: &Wp8Snapshot) {
        self.sync_gen = self.sync_gen.wrapping_add(1);
        self.step3_cache = None;
        self.step7_cache = None;
        let mut promoted_names = Vec::new();
        let mut changed = false;

        for slot_ref in self
            .current_sires
            .iter_mut()
            .chain(self.next_sires.iter_mut())
        {
            let Some(sr) = slot_ref.as_mut() else {
                continue;
            };
            if sr.blood_num.is_none() {
                if let Some(formal) = snap.sire_horses.iter().find(|h| sr.matches_row(h)) {
                    sr.blood_num = formal.blood_num;
                    sr.father_blood_num = formal.father_blood_num;
                    sr.mother_blood_num = formal.mother_blood_num;
                    sr.root_parent_line_id = formal.root_parent_line_id;
                    promoted_names.push(formal.name.clone());
                    changed = true;
                }
            }
        }

        if changed {
            self.save_state();
            self.notice = format!("已自動轉正為正式種公馬：{}", promoted_names.join("、"));
        }
    }

    /// 取得目前 8 系循環中已設定的一代、二代正式種公馬標籤（Key = 種公馬 id，Value 如 "1代A"、"2代H"）
    pub fn cycle_sire_tags(&self, snap: &Wp8Snapshot) -> HashMap<u32, String> {
        let mut map: HashMap<u32, String> = HashMap::new();
        for (i, slot_ref) in self.current_sires.iter().enumerate() {
            if let Some(sr) = slot_ref.as_ref() {
                if let Some(h) = snap.sire_horses.iter().find(|h| sr.matches_row(h)) {
                    map.insert(h.id, format!("1代{}", SLOT_LABELS[i]));
                }
            }
        }
        for (i, slot_ref) in self.next_sires.iter().enumerate() {
            if let Some(sr) = slot_ref.as_ref() {
                if let Some(h) = snap.sire_horses.iter().find(|h| sr.matches_row(h)) {
                    let tag = format!("2代{}", SLOT_LABELS[i]);
                    map.entry(h.id)
                        .and_modify(|s| {
                            s.push('/');
                            s.push_str(&tag);
                        })
                        .or_insert(tag);
                }
            }
        }
        map
    }

    fn resolve_sire<'a>(&self, snap: &'a Wp8Snapshot, sr: &SireRef) -> Option<ResolvedSire<'a>> {
        if let Some(h) = snap.sire_horses.iter().find(|h| sr.matches_row(h)) {
            return Some(ResolvedSire {
                row: h,
                is_prospective: false,
            });
        }
        if let Some(h) = snap
            .race_horses
            .iter()
            .find(|h| h.gender_zh == "牡" && sr.matches_row(h))
        {
            return Some(ResolvedSire {
                row: h,
                is_prospective: true,
            });
        }
        if let Some(h) = snap
            .child_horses
            .iter()
            .find(|h| h.gender_zh == "牡" && sr.matches_row(h))
        {
            return Some(ResolvedSire {
                row: h,
                is_prospective: true,
            });
        }
        None
    }

    /// 取得指定槽位第一代種公馬的血統編號（用於強制過濾二代預選母馬的父親）
    fn gen1_sire_blood_num(&self, snap: &Wp8Snapshot, slot: usize) -> Option<u32> {
        let sr = self.current_sires[slot].as_ref()?;
        self.resolve_sire(snap, sr)
            .and_then(|r| r.row.blood_num)
            .or(sr.blood_num)
    }

    fn sire_age_badge(age: u32) -> Option<(egui::Color32, &'static str)> {
        if age >= 27 {
            Some((egui::Color32::from_rgb(255, 95, 95), "🔴退休年限(27+)"))
        } else if age >= 23 {
            Some((egui::Color32::from_rgb(255, 210, 75), "🟡神之手(23+)"))
        } else {
            None
        }
    }

    fn dam_age_badge(age: u32) -> Option<(egui::Color32, &'static str)> {
        if age >= 22 {
            Some((egui::Color32::from_rgb(255, 95, 95), "🔴已退休(22+)"))
        } else if age == 21 {
            Some((egui::Color32::from_rgb(255, 145, 60), "🟠最後生育年(21)"))
        } else if age >= 15 {
            Some((egui::Color32::from_rgb(255, 210, 75), "🟡神之手(15+)"))
        } else {
            None
        }
    }

    fn exp_color(exp: i32) -> egui::Color32 {
        if exp >= 30 {
            egui::Color32::from_rgb(255, 115, 115)
        } else if exp >= 20 {
            egui::Color32::from_rgb(90, 235, 130)
        } else if exp >= 12 {
            egui::Color32::from_rgb(255, 215, 95)
        } else {
            egui::Color32::LIGHT_GRAY
        }
    }

    fn gen3_color(gen3: usize) -> egui::Color32 {
        if gen3 == 8 {
            egui::Color32::from_rgb(90, 235, 130)
        } else if gen3 >= 7 {
            egui::Color32::from_rgb(255, 215, 95)
        } else {
            egui::Color32::from_rgb(255, 120, 110)
        }
    }

    fn risk_color(risk: i32) -> egui::Color32 {
        if risk == 0 {
            egui::Color32::from_rgb(100, 225, 140)
        } else if risk <= 2 {
            egui::Color32::from_rgb(255, 215, 95)
        } else {
            egui::Color32::from_rgb(255, 110, 110)
        }
    }

    fn collect_ranked_dams<'a>(
        snap: &'a Wp8Snapshot,
        sire: &HorseRow,
        dam_line_id: u32,
        only_player: bool,
        hide_retired: bool,
        same_area_only: bool,
    ) -> Vec<(&'a HorseRow, PairEval)> {
        let mut ranked: Vec<(&'a HorseRow, PairEval)> = snap
            .dam_horses
            .iter()
            .filter(|d| {
                d.root_parent_line_id == Some(dam_line_id)
                    && (!only_player || is_player_farm(d.abl.bokuzyou))
                    && (!hide_retired || (!d.is_retired && d.age < 22))
                    && (!same_area_only || d.area == sire.area)
            })
            .filter_map(|d| evaluate_pair_full(snap, sire, d).map(|ev| (d, ev)))
            .collect();

        ranked.sort_by(|a, b| {
            b.1.overall_grade
                .cmp(&a.1.overall_grade)
                .then_with(|| b.1.explosion.cmp(&a.1.explosion))
                .then_with(|| a.1.risk.cmp(&b.1.risk))
                .then_with(|| b.1.gen3_parent_count.cmp(&a.1.gen3_parent_count))
                .then_with(|| b.1.overall_score.cmp(&a.1.overall_score))
        });
        ranked
    }

    /// 收集指定目標槽位（母系）的二代候選母馬：
    /// 1. 父親「必須」是該槽位的一代種公馬（current_sires[target_slot]）
    /// 2. 若有指定 mare_line_filter（Some），必須符合該牝系；若為 None，有無牝系皆可不判斷
    /// 3. 支援正式繁殖母馬，並可一併納入尚未退役的現役牝馬／幼駒牝馬（自動去重）
    fn collect_gen2_candidate_dams<'a>(
        &self,
        snap: &'a Wp8Snapshot,
        target_slot: usize,
        sire_area: Option<usize>,
        mare_line_filter: Option<&str>,
        only_player: bool,
        hide_retired: bool,
        same_area_only: bool,
        include_prospective: bool,
    ) -> Vec<&'a HorseRow> {
        let Some(gen1_sire_bn) = self.gen1_sire_blood_num(snap, target_slot) else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        let mut out = Vec::new();

        let mut try_push = |d: &'a HorseRow| {
            if d.gender_zh != "牝" || d.father_blood_num != Some(gen1_sire_bn) {
                return;
            }
            if only_player && !d.is_player_owned {
                return;
            }
            if hide_retired {
                match d.category {
                    HorseCategory::Dam if d.is_retired || d.age >= 22 => return,
                    HorseCategory::Race if d.is_retired => return,
                    _ => {}
                }
            }
            if same_area_only {
                if let Some(sa) = sire_area {
                    if d.area != sa {
                        return;
                    }
                }
            }
            if let Some(ml) = mare_line_filter {
                if d.mare_line_name != ml {
                    return;
                }
            }
            if seen.insert((d.name.as_str(), d.father_blood_num, d.mother_blood_num)) {
                out.push(d);
            }
        };

        for d in &snap.dam_horses {
            try_push(d);
        }
        if include_prospective {
            for d in &snap.race_horses {
                try_push(d);
            }
            for d in &snap.child_horses {
                try_push(d);
            }
        }
        out
    }

    /// 取得目標槽位一代公馬所生母馬的所有可選牝系清單：(牝系名, 牝系等級, 符合目前篩選條件頭數)
    fn available_gen2_mare_lines(
        &self,
        snap: &Wp8Snapshot,
        target_slot: usize,
        sire_area: Option<usize>,
    ) -> Vec<(String, u8, usize)> {
        let all_daughters = self.collect_gen2_candidate_dams(
            snap,
            target_slot,
            None,
            None,
            false,
            false,
            false,
            true,
        );
        let filtered_daughters = self.collect_gen2_candidate_dams(
            snap,
            target_slot,
            sire_area,
            None,
            self.gen2_only_player,
            self.gen2_hide_retired,
            self.gen2_same_area_only,
            self.gen2_include_prospective_dams,
        );

        let mut map: HashMap<String, (u8, usize)> = HashMap::new();
        for d in all_daughters {
            if !d.mare_line_name.is_empty() {
                let entry = map
                    .entry(d.mare_line_name.clone())
                    .or_insert((d.mare_rank, 0));
                if d.mare_rank > entry.0 {
                    entry.0 = d.mare_rank;
                }
            }
        }
        for d in filtered_daughters {
            if !d.mare_line_name.is_empty() {
                let entry = map
                    .entry(d.mare_line_name.clone())
                    .or_insert((d.mare_rank, 0));
                entry.1 += 1;
            }
        }

        let mut list: Vec<(String, u8, usize)> = map
            .into_iter()
            .map(|(name, (rank, cnt))| (name, rank, cnt))
            .collect();
        list.sort_by(|a, b| {
            (b.2 > 0)
                .cmp(&(a.2 > 0))
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        list
    }

    fn collect_gen2_ranked_dams<'a>(
        &self,
        snap: &'a Wp8Snapshot,
        sire: &HorseRow,
        target_slot: usize,
        mare_line_filter: Option<&str>,
    ) -> Vec<(&'a HorseRow, PairEval)> {
        let cands = self.collect_gen2_candidate_dams(
            snap,
            target_slot,
            Some(sire.area),
            mare_line_filter,
            self.gen2_only_player,
            self.gen2_hide_retired,
            self.gen2_same_area_only,
            self.gen2_include_prospective_dams,
        );
        let mut ranked: Vec<(&'a HorseRow, PairEval)> = cands
            .into_iter()
            .filter_map(|d| evaluate_pair_full(snap, sire, d).map(|ev| (d, ev)))
            .collect();

        ranked.sort_by(|a, b| {
            b.1.overall_grade
                .cmp(&a.1.overall_grade)
                .then_with(|| b.1.explosion.cmp(&a.1.explosion))
                .then_with(|| a.1.risk.cmp(&b.1.risk))
                .then_with(|| b.1.gen3_parent_count.cmp(&a.1.gen3_parent_count))
                .then_with(|| b.1.overall_score.cmp(&a.1.overall_score))
        });
        ranked
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dam_ranking_table<'a>(
        ui: &mut egui::Ui,
        scroll_id: &str,
        grid_id: &str,
        max_height: f32,
        sire: &HorseRow,
        dam_ranked: &[(&'a HorseRow, PairEval)],
        limit: usize,
        show_mare_line_col: bool,
        selected_dam_key: &mut Option<(HorseCategory, u32)>,
    ) -> (Option<(&'a HorseRow, PairEval)>, Option<(String, String)>) {
        let mut selected = None;
        let mut copied = None;

        egui::ScrollArea::both()
            .id_source(scroll_id)
            .auto_shrink([false, false])
            .min_scrolled_height(max_height)
            .max_height(max_height)
            .show(ui, |ui| {
                egui::Grid::new(grid_id)
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for hdr in ["#", "母馬名", "評價", "爆發力", "血活", "危險"] {
                            ui.label(egui::RichText::new(hdr).strong());
                        }
                        if show_mare_line_col {
                            ui.label(egui::RichText::new("牝系").strong());
                        }
                        for hdr in [
                            "年齡／神之手・最後生育",
                            "地區・所在牧場",
                            "狀態",
                            "SP/ST",
                            "成立理論摘要",
                        ] {
                            ui.label(egui::RichText::new(hdr).strong());
                        }
                        ui.end_row();

                        for (rank, &(dam, ref ev)) in dam_ranked.iter().take(limit).enumerate() {
                            let key = (dam.category, dam.id);
                            let is_sel = *selected_dam_key == Some(key);
                            if is_sel {
                                selected = Some((dam, ev.clone()));
                            }
                            ui.label(format!("{}", rank + 1));

                            let disp_name = match dam.category {
                                HorseCategory::Dam => dam.name.clone(),
                                HorseCategory::Race => format!("[預] {}", dam.name),
                                HorseCategory::Child => format!("[幼] {}", dam.name),
                                HorseCategory::Sire => dam.name.clone(),
                            };
                            let resp = ui.selectable_label(is_sel, disp_name).on_hover_text(
                                "左鍵選取明細｜右鍵複製「馬名 / 子系統 / 父系統 / 牝系」貼入 Excel",
                            );
                            if resp.clicked() {
                                *selected_dam_key = Some(key);
                                selected = Some((dam, ev.clone()));
                            }
                            if resp.secondary_clicked() {
                                copied = Some((
                                    dam.name.clone(),
                                    format!(
                                        "{}\t{}\t{}\t{}",
                                        dam.name,
                                        dam.family_line_name,
                                        dam.parent_line_name,
                                        dam.mare_line_name
                                    ),
                                ));
                            }

                            let (gr, gg, gb) = ev.overall_grade.color_rgb();
                            ui.colored_label(
                                egui::Color32::from_rgb(gr, gg, gb),
                                egui::RichText::new(ev.overall_grade.label()).strong(),
                            )
                            .on_hover_text(format!("綜合評分：{}", ev.overall_score));
                            ui.colored_label(
                                Self::exp_color(ev.explosion),
                                egui::RichText::new(format!("{}", ev.explosion)).strong(),
                            );
                            ui.colored_label(
                                Self::gen3_color(ev.gen3_parent_count),
                                format!("{}/8", ev.gen3_parent_count),
                            );
                            ui.colored_label(Self::risk_color(ev.risk), format!("{}", ev.risk));

                            if show_mare_line_col {
                                if dam.mare_line_name.is_empty() {
                                    ui.colored_label(egui::Color32::GRAY, "-");
                                } else {
                                    let m_col = match dam.mare_rank {
                                        2 => egui::Color32::from_rgb(255, 175, 210),
                                        1 => egui::Color32::from_rgb(170, 220, 255),
                                        _ => egui::Color32::LIGHT_GRAY,
                                    };
                                    ui.colored_label(m_col, &dam.mare_line_name);
                                }
                            }

                            if dam.category == HorseCategory::Dam {
                                if let Some((col, txt)) = Self::dam_age_badge(dam.age) {
                                    ui.colored_label(col, format!("{}歲 {}", dam.age, txt));
                                } else {
                                    ui.label(format!("{}歲", dam.age));
                                }
                            } else {
                                ui.label(format!("{}歲", dam.age));
                            }

                            let loc = format!(
                                "{}・{}",
                                area_label_zh(dam.area),
                                farm_label_zh(dam.abl.bokuzyou)
                            );
                            if dam.area != sire.area {
                                ui.colored_label(
                                    egui::Color32::from_rgb(255, 180, 95),
                                    format!("⚠跨區 {}", loc),
                                );
                            } else {
                                ui.label(loc);
                            }

                            let status_txt = match dam.category {
                                HorseCategory::Dam => dam.extra_note.as_str(),
                                HorseCategory::Race => {
                                    if dam.is_retired {
                                        "退役"
                                    } else {
                                        "現役(預備)"
                                    }
                                }
                                HorseCategory::Child => "幼駒(預備)",
                                HorseCategory::Sire => "-",
                            };
                            ui.label(status_txt);
                            ui.label(format!("{}/{}", dam.abl.speed, dam.abl.stamina));
                            ui.label(&ev.summary);
                            ui.end_row();
                        }
                    });
            });

        (selected, copied)
    }

    fn render_suggestion_box(
        ui: &mut egui::Ui,
        title_prefix: &str,
        next_label: &str,
        sug: &PairingSuggestion,
    ) -> bool {
        let mut applied = false;
        ui.add_space(4.0);
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgba_unmultiplied(45, 52, 26, 175))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "★ {}：套用後 {}/8 系達 8 血活｜{}：{}",
                            title_prefix,
                            sug.full8_count,
                            next_label,
                            if sug.next_gen_all_8 {
                                "可維持 8/8"
                            } else {
                                "部分需過渡調整"
                            }
                        ))
                        .color(egui::Color32::from_rgb(255, 230, 125))
                        .strong(),
                    );
                    let btn = egui::Button::new(
                        egui::RichText::new("一鍵套用建議調整")
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(egui::Color32::from_rgb(30, 120, 175));
                    if ui.add(btn).clicked() {
                        applied = true;
                    }
                });

                if sug.diffs.is_empty() {
                    ui.label("目前其餘 7 系不需異動即已為最佳配對。");
                } else {
                    let diff_strs: Vec<String> = sug
                        .diffs
                        .iter()
                        .map(|&(s, old_p, new_p)| {
                            format!(
                                "{}系：原配 {} → 改配 {}",
                                SLOT_LABELS[s], SLOT_LABELS[old_p], SLOT_LABELS[new_p]
                            )
                        })
                        .collect();
                    ui.label(
                        egui::RichText::new(format!("建議異動：{}", diff_strs.join(" ｜ ")))
                            .color(egui::Color32::from_rgb(175, 235, 190)),
                    );
                }
            });
        applied
    }

    fn format_eval_detail(ev: &PairEval) -> String {
        ev.items
            .iter()
            .map(|it| {
                if it.points > 0 {
                    format!("{}+{}", it.name, it.points)
                } else {
                    format!("{}(危+{})", it.name, it.risk)
                }
            })
            .collect::<Vec<_>>()
            .join(" ｜ ")
    }

    fn auto_pick_default_sires(&mut self, snap: &Wp8Snapshot) {
        for i in 0..8 {
            let Some(line_id) = self.parent_lines[i] else {
                self.current_sires[i] = None;
                continue;
            };
            let mut cands: Vec<&HorseRow> = snap
                .sire_horses
                .iter()
                .filter(|h| !h.is_retired && h.root_parent_line_id == Some(line_id))
                .collect();

            cands.sort_by(|a, b| {
                let a_gp = snap
                    .grandparent_root_lines(a)
                    .into_iter()
                    .flatten()
                    .collect::<HashSet<_>>()
                    .len();
                let b_gp = snap
                    .grandparent_root_lines(b)
                    .into_iter()
                    .flatten()
                    .collect::<HashSet<_>>()
                    .len();
                is_player_farm(b.abl.bokuzyou)
                    .cmp(&is_player_farm(a.abl.bokuzyou))
                    .then_with(|| (b.age < 27).cmp(&(a.age < 27)))
                    .then_with(|| b_gp.cmp(&a_gp))
                    .then_with(|| b.abl.speed.cmp(&a.abl.speed))
                    .then_with(|| b.abl.sub_total().cmp(&a.abl.sub_total()))
            });

            self.current_sires[i] = cands.first().map(|h| SireRef::from_row(h));
        }
        self.step3_cache = None;
        self.step7_cache = None;
        self.save_state();
    }

    fn eval_dams_cell(snap: &Wp8Snapshot, sire: &HorseRow, dams: &[&HorseRow]) -> PairCellScore {
        let mut best_g3 = 0usize;
        let mut best_exp = i32::MIN;
        let mut has_top = false;
        let mut top_grade = OverallGrade::D;
        let mut top_exp = i32::MIN;
        let mut top_risk = i32::MAX;
        let mut top_gen3 = 0usize;
        let mut top_score = i32::MIN;

        for &dam in dams {
            if let Some(ev) = evaluate_pair_full(snap, sire, dam) {
                if ev.gen3_parent_count > best_g3
                    || (ev.gen3_parent_count == best_g3 && ev.explosion > best_exp)
                {
                    best_g3 = ev.gen3_parent_count;
                    best_exp = ev.explosion;
                }
                if !has_top
                    || (
                        ev.overall_grade,
                        ev.explosion,
                        -ev.risk,
                        ev.gen3_parent_count,
                        ev.overall_score,
                    ) > (top_grade, top_exp, -top_risk, top_gen3, top_score)
                {
                    has_top = true;
                    top_grade = ev.overall_grade;
                    top_exp = ev.explosion;
                    top_risk = ev.risk;
                    top_gen3 = ev.gen3_parent_count;
                    top_score = ev.overall_score;
                }
            }
        }

        PairCellScore {
            best_gen3: best_g3,
            best_exp: if best_exp == i32::MIN { 0 } else { best_exp },
            top_grade,
            top_exp: if has_top { top_exp } else { 0 },
            top_gen3: if has_top { top_gen3 } else { 0 },
            top_risk: if has_top { top_risk } else { 0 },
            dam_count: dams.len(),
        }
    }

    fn build_step3_compat_matrix(&self, snap: &Wp8Snapshot) -> [[PairCellScore; 8]; 8] {
        let mut mat = [[PairCellScore::default(); 8]; 8];
        let resolved: [Option<ResolvedSire<'_>>; 8] = std::array::from_fn(|i| {
            self.current_sires[i]
                .as_ref()
                .and_then(|sr| self.resolve_sire(snap, sr))
        });

        let slot_dams: [Vec<&HorseRow>; 8] = std::array::from_fn(|j| {
            let Some(line_id) = self.parent_lines[j] else {
                return Vec::new();
            };
            let own: Vec<&HorseRow> = snap
                .dam_horses
                .iter()
                .filter(|d| {
                    !d.is_retired
                        && d.age <= 21
                        && is_player_farm(d.abl.bokuzyou)
                        && d.root_parent_line_id == Some(line_id)
                })
                .collect();
            if !own.is_empty() {
                own
            } else {
                snap.dam_horses
                    .iter()
                    .filter(|d| {
                        !d.is_retired && d.age <= 21 && d.root_parent_line_id == Some(line_id)
                    })
                    .take(40)
                    .collect()
            }
        });

        for i in 0..8 {
            let Some(sire) = resolved[i].as_ref() else {
                continue;
            };
            let sire_gp = snap.grandparent_root_lines(sire.row);
            for j in 0..8 {
                if i == j {
                    continue;
                }
                if slot_dams[j].is_empty() {
                    let mut set = HashSet::new();
                    for x in sire_gp.into_iter().flatten() {
                        set.insert(x);
                    }
                    if let Some(other_s) = resolved[j].as_ref() {
                        for x in snap
                            .grandparent_root_lines(other_s.row)
                            .into_iter()
                            .flatten()
                        {
                            set.insert(x);
                        }
                    }
                    mat[i][j] = PairCellScore {
                        best_gen3: set.len().min(8),
                        ..PairCellScore::default()
                    };
                } else {
                    mat[i][j] = Self::eval_dams_cell(snap, sire.row, &slot_dams[j]);
                }
            }
        }
        mat
    }

    /// 建立步驟 7 二代相容性矩陣：目標母馬父親強制為對應槽位的一代種公馬；
    /// `apply_mare_line_filter` 為 true 時套用各槽位下拉指定的牝系（None = 不判斷牝系）。
    fn build_step7_compat_matrix(
        &self,
        snap: &Wp8Snapshot,
        apply_mare_line_filter: bool,
        fallback_bloodline_if_empty: bool,
    ) -> [[PairCellScore; 8]; 8] {
        let mut mat = [[PairCellScore::default(); 8]; 8];
        let resolved: [Option<ResolvedSire<'_>>; 8] = std::array::from_fn(|i| {
            self.next_sires[i]
                .as_ref()
                .and_then(|sr| self.resolve_sire(snap, sr))
        });

        for i in 0..8 {
            let Some(sire) = resolved[i].as_ref() else {
                continue;
            };
            let sire_gp = snap.grandparent_root_lines(sire.row);
            let ml_filter = if apply_mare_line_filter {
                self.gen2_mare_lines[i].as_deref()
            } else {
                None
            };

            for j in 0..8 {
                if i == j {
                    continue;
                }
                let dams = self.collect_gen2_candidate_dams(
                    snap,
                    j,
                    Some(sire.row.area),
                    ml_filter,
                    self.gen2_only_player,
                    self.gen2_hide_retired,
                    self.gen2_same_area_only,
                    self.gen2_include_prospective_dams,
                );
                if dams.is_empty() {
                    if fallback_bloodline_if_empty {
                        // 若一代公馬於現行篩選條件下尚無符合母馬，先放寬成該一代公馬全部女兒；再無則以二代血脈估算
                        let relaxed = self.collect_gen2_candidate_dams(
                            snap, j, None, None, false, false, false, true,
                        );
                        if !relaxed.is_empty() {
                            let mut cell = Self::eval_dams_cell(snap, sire.row, &relaxed);
                            cell.dam_count = 0;
                            mat[i][j] = cell;
                        } else {
                            let mut set = HashSet::new();
                            for x in sire_gp.into_iter().flatten() {
                                set.insert(x);
                            }
                            if let Some(other_s) = resolved[j].as_ref() {
                                for x in snap
                                    .grandparent_root_lines(other_s.row)
                                    .into_iter()
                                    .flatten()
                                {
                                    set.insert(x);
                                }
                            }
                            mat[i][j] = PairCellScore {
                                best_gen3: set.len().min(8),
                                ..PairCellScore::default()
                            };
                        }
                    }
                } else {
                    mat[i][j] = Self::eval_dams_cell(snap, sire.row, &dams);
                }
            }
        }
        mat
    }

    fn slot_parent_pair_masks_for(
        &self,
        snap: &Wp8Snapshot,
        sires: &[Option<SireRef>; 8],
    ) -> [u8; 8] {
        let mut masks = [0u8; 8];
        for i in 0..8 {
            let mut m = 1u8 << i;
            if let Some(sr) = sires[i].as_ref() {
                if let Some(res) = self.resolve_sire(snap, sr) {
                    if let Some(mr) = res
                        .row
                        .mother_blood_num
                        .and_then(|mb| snap.root_parent_of_blood(mb))
                    {
                        if let Some(slot_idx) =
                            self.parent_lines.iter().position(|&l| l == Some(mr))
                        {
                            m |= 1u8 << slot_idx;
                        }
                    }
                }
            }
            masks[i] = m;
        }
        masks
    }

    fn get_step3_data(&mut self, snap: &Wp8Snapshot) -> ([[PairCellScore; 8]; 8], [u8; 8]) {
        let valid = self.step3_cache.as_ref().is_some_and(|c| {
            c.sync_gen == self.sync_gen
                && c.parent_lines == self.parent_lines
                && c.sires == self.current_sires
        });
        if !valid {
            let mat = self.build_step3_compat_matrix(snap);
            let pair_masks = self.slot_parent_pair_masks_for(snap, &self.current_sires);
            self.step3_cache = Some(Step3Cache {
                sync_gen: self.sync_gen,
                parent_lines: self.parent_lines,
                sires: self.current_sires.clone(),
                mat,
                pair_masks,
            });
        }
        let c = self.step3_cache.as_ref().unwrap();
        (c.mat, c.pair_masks)
    }

    fn get_step7_data(&mut self, snap: &Wp8Snapshot) -> ([[PairCellScore; 8]; 8], [u8; 8]) {
        let filter_key = (
            self.gen2_only_player,
            self.gen2_hide_retired,
            self.gen2_same_area_only,
            self.gen2_include_prospective_dams,
        );
        let valid = self.step7_cache.as_ref().is_some_and(|c| {
            c.sync_gen == self.sync_gen
                && c.parent_lines == self.parent_lines
                && c.current_sires == self.current_sires
                && c.next_sires == self.next_sires
                && c.mare_lines == self.gen2_mare_lines
                && c.filter_key == filter_key
        });
        if !valid {
            let mat = self.build_step7_compat_matrix(snap, true, false);
            let pair_masks = self.slot_parent_pair_masks_for(snap, &self.next_sires);
            self.step7_cache = Some(Step7Cache {
                sync_gen: self.sync_gen,
                parent_lines: self.parent_lines,
                current_sires: self.current_sires.clone(),
                next_sires: self.next_sires.clone(),
                mare_lines: self.gen2_mare_lines.clone(),
                filter_key,
                mat,
                pair_masks,
            });
        }
        let c = self.step7_cache.as_ref().unwrap();
        (c.mat, c.pair_masks)
    }

    fn check_next_gen_all_8(pair_masks: &[u8; 8], pairing: &[usize; 8]) -> bool {
        let mut gp_masks = [0u8; 8];
        for i in 0..8 {
            gp_masks[i] = pair_masks[i] | pair_masks[pairing[i]];
            if gp_masks[i].count_ones() != 4 {
                return false;
            }
        }
        let mut compat = [0u8; 8];
        for i in 0..8 {
            for k in 0..8 {
                if k != i && (gp_masks[i] | gp_masks[k]) == 0xFF && (gp_masks[i] & gp_masks[k]) == 0
                {
                    compat[i] |= 1u8 << k;
                }
            }
        }
        fn dfs(i: usize, used: u8, compat: &[u8; 8]) -> bool {
            if i == 8 {
                return true;
            }
            let mut avail = compat[i] & !used;
            while avail != 0 {
                let lsb = avail & avail.wrapping_neg();
                if dfs(i + 1, used | lsb, compat) {
                    return true;
                }
                avail ^= lsb;
            }
            false
        }
        dfs(0, 0, &compat)
    }

    fn solve_best_pairing(
        mat: &[[PairCellScore; 8]; 8],
        pair_masks: &[u8; 8],
        locked: Option<(usize, usize)>,
        prefer_keep: Option<&[usize; 8]>,
    ) -> ([usize; 8], usize, bool) {
        let mut best_score: Option<(usize, usize, usize, usize, usize, i32)> = None;
        let mut best_perm = [1, 0, 3, 2, 5, 4, 7, 6];
        let mut used = [false; 8];
        let mut cur = [0usize; 8];

        if let Some((li, lj)) = locked {
            used[lj] = true;
            cur[li] = lj;
        }

        #[allow(clippy::too_many_arguments)]
        fn dfs(
            i: usize,
            full8: usize,
            sum_g3: usize,
            sum_exp: i32,
            mat: &[[PairCellScore; 8]; 8],
            pair_masks: &[u8; 8],
            locked: Option<(usize, usize)>,
            prefer_keep: Option<&[usize; 8]>,
            used: &mut [bool; 8],
            cur: &mut [usize; 8],
            best_score: &mut Option<(usize, usize, usize, usize, usize, i32)>,
            best_perm: &mut [usize; 8],
        ) {
            if i == 8 {
                let next_ok = usize::from(Cycle8Ui::check_next_gen_all_8(pair_masks, cur));
                let kept = prefer_keep
                    .map(|p| (0..8).filter(|&k| cur[k] == p[k]).count())
                    .unwrap_or(0);
                let sym = (0..8).filter(|&k| cur[cur[k]] == k).count();
                let sc = (full8, sum_g3, next_ok, kept, sym, sum_exp);
                if best_score.map_or(true, |b| sc > b) {
                    *best_score = Some(sc);
                    *best_perm = *cur;
                }
                return;
            }
            let rem = 8 - i;
            if let Some(b) = *best_score {
                if full8 + rem < b.0 || (full8 + rem == b.0 && sum_g3 + rem * 8 < b.1) {
                    return;
                }
            }
            if let Some((li, lj)) = locked {
                if i == li {
                    let c = mat[li][lj];
                    dfs(
                        i + 1,
                        full8 + usize::from(c.best_gen3 == 8),
                        sum_g3 + c.best_gen3,
                        sum_exp + c.best_exp,
                        mat,
                        pair_masks,
                        locked,
                        prefer_keep,
                        used,
                        cur,
                        best_score,
                        best_perm,
                    );
                    return;
                }
            }
            for j in 0..8 {
                if j != i && !used[j] {
                    used[j] = true;
                    cur[i] = j;
                    let c = mat[i][j];
                    dfs(
                        i + 1,
                        full8 + usize::from(c.best_gen3 == 8),
                        sum_g3 + c.best_gen3,
                        sum_exp + c.best_exp,
                        mat,
                        pair_masks,
                        locked,
                        prefer_keep,
                        used,
                        cur,
                        best_score,
                        best_perm,
                    );
                    used[j] = false;
                }
            }
        }

        dfs(
            0,
            0,
            0,
            0,
            mat,
            pair_masks,
            locked,
            prefer_keep,
            &mut used,
            &mut cur,
            &mut best_score,
            &mut best_perm,
        );
        let full8 = best_score.map(|s| s.0).unwrap_or(0);
        let next_ok = best_score.map(|s| s.2 == 1).unwrap_or(false);
        (best_perm, full8, next_ok)
    }

    fn build_suggestion(
        perm: [usize; 8],
        current: &[usize; 8],
        edited_slot: usize,
        full8: usize,
        next_ok: bool,
    ) -> PairingSuggestion {
        let diffs = (0..8)
            .filter(|&i| i != edited_slot && perm[i] != current[i])
            .map(|i| (i, current[i], perm[i]))
            .collect();
        PairingSuggestion {
            pairing: perm,
            full8_count: full8,
            next_gen_all_8: next_ok,
            diffs,
        }
    }

    fn auto_optimize_pairing(&mut self, snap: &Wp8Snapshot) {
        let (mat, pair_masks) = self.get_step3_data(snap);
        let (perm, full8, next_ok) = Self::solve_best_pairing(&mat, &pair_masks, None, None);
        self.pairing = perm;
        self.suggestion = None;
        self.notice = format!(
            "已完成 8 系自動配對：當代 {}/8 系達 8 血活{}",
            full8,
            if next_ok {
                "（下代可延續全 8 血活）"
            } else {
                ""
            }
        );
        self.save_state();
    }

    fn auto_optimize_gen2_pairing(&mut self, snap: &Wp8Snapshot) {
        let mat = self.build_step7_compat_matrix(snap, false, true);
        let pair_masks = self.slot_parent_pair_masks_for(snap, &self.next_sires);
        let (perm, full8, next_ok) = Self::solve_best_pairing(&mat, &pair_masks, None, None);
        let set_count = (0..8)
            .filter(|&i| {
                self.next_sires[i]
                    .as_ref()
                    .and_then(|sr| self.resolve_sire(snap, sr))
                    .is_some()
            })
            .count();
        self.next_pairing = perm;
        self.gen2_suggestion = None;
        self.step7_cache = None;
        self.notice = format!(
            "已完成二代 8 血活自動預排：已選 {} 系中有 {}/{} 系達 8 血活{}",
            set_count,
            full8,
            set_count,
            if set_count == 8 && next_ok {
                "（下下代可延續全 8 血活）"
            } else {
                ""
            }
        );
        self.save_state();
    }

    fn compute_suggestion_after_edit(
        &mut self,
        snap: &Wp8Snapshot,
        edited_slot: usize,
        new_partner: usize,
        prev_pairing: [usize; 8],
    ) {
        let (mat, pair_masks) = self.get_step3_data(snap);
        let (perm, full8, next_ok) = Self::solve_best_pairing(
            &mat,
            &pair_masks,
            Some((edited_slot, new_partner)),
            Some(&prev_pairing),
        );
        self.suggestion = Some(Self::build_suggestion(
            perm,
            &self.pairing,
            edited_slot,
            full8,
            next_ok,
        ));
    }

    fn compute_gen2_suggestion_after_edit(
        &mut self,
        snap: &Wp8Snapshot,
        edited_slot: usize,
        new_partner: usize,
        prev_pairing: [usize; 8],
    ) {
        let mat = self.build_step7_compat_matrix(snap, false, true);
        let pair_masks = self.slot_parent_pair_masks_for(snap, &self.next_sires);
        let (perm, full8, next_ok) = Self::solve_best_pairing(
            &mat,
            &pair_masks,
            Some((edited_slot, new_partner)),
            Some(&prev_pairing),
        );
        self.gen2_suggestion = Some(Self::build_suggestion(
            perm,
            &self.next_pairing,
            edited_slot,
            full8,
            next_ok,
        ));
    }

    fn record_copy(&mut self, ctx: &egui::Context, name: &str, tsv: String) {
        let now = ctx.input(|i| i.time);
        ctx.output_mut(|o| o.copied_text = tsv);
        self.copy_feedback = Some((
            format!("已複製【{}】（馬名 / 子系統 / 父系統 / 牝系）", name),
            now + 3.0,
        ));
        ctx.request_repaint();
    }

    fn promote_next_sires(&mut self, snap: &Wp8Snapshot) {
        self.current_sires = self.next_sires.clone();
        self.next_sires = std::array::from_fn(|_| None);
        if Self::is_bijection(&self.next_pairing) {
            self.pairing = self.next_pairing;
        }
        self.next_pairing = [1, 0, 3, 2, 5, 4, 7, 6];
        self.gen2_mare_lines = std::array::from_fn(|_| None);
        self.suggestion = None;
        self.gen2_suggestion = None;
        self.selected_dam_key = None;
        self.gen2_selected_dam_key = None;
        self.step = CycleStep::Step2Sires;
        self.sync_with_snapshot(snap);
        self.notice = "已完成 8 系升格！請於步驟 2 確認新第一代公馬後進入步驟 3".to_string();
        self.save_state();
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        is_open: &mut bool,
        snap_opt: Option<&Wp8Snapshot>,
        locked: bool,
        default_pos: egui::Pos2,
    ) -> Option<egui::Rect> {
        if !*is_open {
            return None;
        }

        let mut win_open = *is_open;
        let now = ctx.input(|i| i.time);
        let screen_size = ctx.screen_rect().size();
        let default_w = 1320.0_f32.min((screen_size.x - 40.0).max(860.0));
        let default_h = (screen_size.y * 0.88).max(700.0).min(screen_size.y);

        let resp = egui::Window::new(egui::RichText::new("WP8 2018 八系循環規劃盤").size(17.5).strong())
            .id(egui::Id::new("wp8_cycle8_window"))
            .open(&mut win_open)
            .collapsible(false)
            .resizable(true)
            .movable(!locked)
            .default_pos(default_pos)
            .default_size(egui::vec2(default_w, default_h))
            .min_width(820.0)
            .min_height(460.0)
            .max_size(screen_size)
            .show(ctx, |ui| {
                let style = ui.style_mut();
                style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
                style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
                style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(14.0));

                let Some(snap) = snap_opt else {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 200, 90),
                        "尚未讀取遊戲記憶體，請先於主看馬器點擊「讀取記憶體」或按 Alt+H。",
                    );
                    return;
                };

                let lines_ok = self.all_lines_valid();
                let sires_ok = lines_ok && self.all_sires_resolved(snap);
                let pairing_ok = sires_ok && Self::is_bijection(&self.pairing);
                let next_ready_count = self
                    .next_sires
                    .iter()
                    .filter(|opt| opt.as_ref().and_then(|sr| self.resolve_sire(snap, sr)).is_some())
                    .count();

                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(self.step == CycleStep::Step1Lines, "1. 選8親系統").clicked() {
                        self.step = CycleStep::Step1Lines;
                        self.save_state();
                    }
                    ui.label("→");
                    if ui
                        .add_enabled(lines_ok, egui::SelectableLabel::new(self.step == CycleStep::Step2Sires, "2. 選8系公馬"))
                        .clicked()
                    {
                        self.step = CycleStep::Step2Sires;
                        self.save_state();
                    }
                    ui.label("→");
                    if ui
                        .add_enabled(sires_ok, egui::SelectableLabel::new(self.step == CycleStep::Step3Pairing, "3. 8血活自動配對"))
                        .clicked()
                    {
                        self.step = CycleStep::Step3Pairing;
                        self.save_state();
                    }
                    ui.label("→");
                    if ui
                        .add_enabled(
                            pairing_ok,
                            egui::SelectableLabel::new(self.step == CycleStep::Step4Work, "4~6. 母馬 / 子代 / 選下代"),
                        )
                        .clicked()
                    {
                        self.step = CycleStep::Step4Work;
                        self.save_state();
                    }
                    ui.label("→");
                    if ui
                        .add_enabled(
                            lines_ok && next_ready_count > 0,
                            egui::SelectableLabel::new(
                                self.step == CycleStep::Step7Gen2,
                                format!("7. 二代配對預排 ({}/8)", next_ready_count),
                            ),
                        )
                        .on_hover_text("幫二代公馬挑選配合親系統與指定牝系（候選母馬父親強制為對應槽位之一代公馬）")
                        .clicked()
                    {
                        if self.next_sires[self.gen2_active_slot].is_none() {
                            if let Some(first) = (0..8).find(|&i| self.next_sires[i].is_some()) {
                                self.gen2_active_slot = first;
                            }
                        }
                        self.step = CycleStep::Step7Gen2;
                        self.save_state();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("重設循環").on_hover_text("清除目前 8 系設定並回到步驟 1").clicked() {
                            self.step3_cache = None;
                            self.step7_cache = None;
                            self.step = CycleStep::Step1Lines;
                            self.parent_lines = [None; 8];
                            self.current_sires = std::array::from_fn(|_| None);
                            self.next_sires = std::array::from_fn(|_| None);
                            self.pairing = [1, 0, 3, 2, 5, 4, 7, 6];
                            self.next_pairing = [1, 0, 3, 2, 5, 4, 7, 6];
                            self.gen2_mare_lines = std::array::from_fn(|_| None);
                            self.suggestion = None;
                            self.gen2_suggestion = None;
                            self.notice = "已重設 8 系循環設定".to_string();
                            self.save_state();
                        }
                        ui.label(
                            egui::RichText::new(format!("{}年{}月{}週", snap.year, snap.month, snap.week))
                                .size(13.5)
                                .color(egui::Color32::GRAY),
                        );
                    });
                });

                if !self.notice.is_empty() || self.copy_feedback.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        if !self.notice.is_empty() {
                            ui.label(
                                egui::RichText::new(&self.notice)
                                    .size(14.0)
                                    .color(egui::Color32::from_rgb(130, 225, 160)),
                            );
                        }
                        if let Some((msg, until)) = &self.copy_feedback {
                            if now < *until {
                                if !self.notice.is_empty() {
                                    ui.separator();
                                }
                                ui.colored_label(
                                    egui::Color32::from_rgb(90, 235, 130),
                                    egui::RichText::new(msg).size(14.0).strong(),
                                );
                                ctx.request_repaint();
                            } else {
                                self.copy_feedback = None;
                            }
                        }
                    });
                }
                ui.separator();

                match self.step {
                    CycleStep::Step1Lines => self.show_step1_lines(ui, snap),
                    CycleStep::Step2Sires => self.show_step2_sires(ui, snap),
                    CycleStep::Step3Pairing => self.show_step3_pairing(ui, snap),
                    CycleStep::Step4Work => self.show_step4_to_6(ctx, ui, snap, next_ready_count),
                    CycleStep::Step7Gen2 => self.show_step7_gen2(ctx, ui, snap, next_ready_count),
                }
            });

        *is_open = win_open;
        resp.map(|r| r.response.rect)
    }

    fn all_lines_valid(&self) -> bool {
        let mut set = HashSet::new();
        for l in self.parent_lines {
            match l {
                Some(id) if set.insert(id) => {}
                _ => return false,
            }
        }
        true
    }

    fn all_sires_resolved(&self, snap: &Wp8Snapshot) -> bool {
        self.current_sires.iter().all(|opt| {
            opt.as_ref()
                .and_then(|sr| self.resolve_sire(snap, sr))
                .is_some()
        })
    }

    fn is_bijection(pairing: &[usize; 8]) -> bool {
        let mut seen = [false; 8];
        for i in 0..8 {
            let p = pairing[i];
            if p >= 8 || p == i || seen[p] {
                return false;
            }
            seen[p] = true;
        }
        true
    }

    // 步驟 1：選擇 8 個親系統
    fn show_step1_lines(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        let all_parents = snap.parent_family_lines();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 1：請選擇循環使用的 8 個不重複親系統（A～H）")
                    .size(15.0)
                    .color(egui::Color32::from_rgb(255, 225, 130))
                    .strong(),
            );
            ui.separator();
            ui.label("快速過濾系統名：");
            ui.add(
                egui::TextEdit::singleline(&mut self.step1_filter)
                    .hint_text("輸入關鍵字縮短選單")
                    .desired_width(160.0),
            );
        });

        let kw = self.step1_filter.trim().to_lowercase();
        let mut changed = false;

        egui::Grid::new("wp8_cycle_step1_grid")
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for hdr in [
                    "槽位",
                    "親系統選擇",
                    "自家種公馬",
                    "自家繁殖母馬(≤21歲)",
                    "全場現役種公馬",
                ] {
                    ui.label(egui::RichText::new(hdr).strong());
                }
                ui.end_row();

                for i in 0..8 {
                    ui.label(
                        egui::RichText::new(format!("系 {}", SLOT_LABELS[i]))
                            .size(15.0)
                            .color(egui::Color32::from_rgb(120, 205, 255))
                            .strong(),
                    );
                    let selected_text = self.parent_lines[i]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_else(|| "（請選擇親系統）".to_string());

                    egui::ComboBox::from_id_source(format!("cycle8_line_combo_{}", i))
                        .width(240.0)
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.parent_lines[i].is_none(), "（未選擇）")
                                .clicked()
                            {
                                self.parent_lines[i] = None;
                                changed = true;
                            }
                            for (lid, label) in &all_parents {
                                if !kw.is_empty() && !label.to_lowercase().contains(&kw) {
                                    continue;
                                }
                                let used = self
                                    .parent_lines
                                    .iter()
                                    .enumerate()
                                    .any(|(idx, &v)| idx != i && v == Some(*lid));
                                let text = if used {
                                    format!("{} [已選]", label)
                                } else {
                                    label.clone()
                                };
                                if ui
                                    .selectable_label(self.parent_lines[i] == Some(*lid), text)
                                    .clicked()
                                {
                                    self.parent_lines[i] = Some(*lid);
                                    changed = true;
                                }
                            }
                        });

                    if let Some(lid) = self.parent_lines[i] {
                        let own_sires = snap
                            .sire_horses
                            .iter()
                            .filter(|h| {
                                !h.is_retired
                                    && is_player_farm(h.abl.bokuzyou)
                                    && h.root_parent_line_id == Some(lid)
                            })
                            .count();
                        let own_dams = snap
                            .dam_horses
                            .iter()
                            .filter(|h| {
                                !h.is_retired
                                    && h.age <= 21
                                    && is_player_farm(h.abl.bokuzyou)
                                    && h.root_parent_line_id == Some(lid)
                            })
                            .count();
                        let all_sires = snap
                            .sire_horses
                            .iter()
                            .filter(|h| !h.is_retired && h.root_parent_line_id == Some(lid))
                            .count();
                        ui.label(format!("{} 頭", own_sires));
                        ui.label(format!("{} 頭", own_dams));
                        ui.label(format!("{} 頭", all_sires));
                    } else {
                        ui.label("-");
                        ui.label("-");
                        ui.label("-");
                    }
                    ui.end_row();
                }
            });

        if changed {
            self.step3_cache = None;
            self.step7_cache = None;
            self.save_state();
        }

        ui.separator();
        let valid = self.all_lines_valid();
        ui.horizontal(|ui| {
            let btn = egui::Button::new(
                egui::RichText::new("確定 8 個親系統 → 進入步驟 2（自動選出 8 匹公馬）")
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(egui::Color32::from_rgb(28, 125, 65));
            if ui.add_enabled(valid, btn).clicked() {
                self.auto_pick_default_sires(snap);
                self.step = CycleStep::Step2Sires;
                self.notice = "已依 8 個親系統自動選出預設公馬，請確認或微調".to_string();
                self.save_state();
            }
            if !valid {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 130, 110),
                    "請選滿 8 個不重複的親系統",
                );
            }
        });
    }

    // 步驟 2：選擇每系第一代公馬
    fn show_step2_sires(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 2：確認或調整各系第一代種公馬")
                    .size(15.0)
                    .color(egui::Color32::from_rgb(255, 225, 130))
                    .strong(),
            );
            ui.separator();
            ui.checkbox(&mut self.step2_include_npc, "下拉選單包含他牧場公馬");
            if ui.button("重新自動挑 8 匹").clicked() {
                self.auto_pick_default_sires(snap);
                self.notice = "已重新自動挑選 8 匹公馬".to_string();
            }
        });

        let mut changed = false;
        let step2_h = (ui.available_height() - 60.0).max(260.0);
        egui::ScrollArea::vertical()
            .id_source("wp8_cycle_step2_scroll")
            .auto_shrink([false, false])
            .min_scrolled_height(step2_h)
            .max_height(step2_h)
            .show(ui, |ui| {
                egui::Grid::new("wp8_cycle_step2_grid")
                    .striped(true)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        for hdr in [
                            "槽位",
                            "親系統",
                            "選擇種公馬（含年齡／SP／ST）",
                            "身分",
                            "地區・所在牧場",
                            "年齡／神之手提醒",
                        ] {
                            ui.label(egui::RichText::new(hdr).strong());
                        }
                        ui.end_row();

                        for i in 0..8 {
                            let Some(line_id) = self.parent_lines[i] else {
                                continue;
                            };
                            ui.label(
                                egui::RichText::new(SLOT_LABELS[i])
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(120, 205, 255))
                                    .strong(),
                            );
                            ui.label(snap.parent_line_display_name(line_id));

                            let cur_resolved = self.current_sires[i]
                                .as_ref()
                                .and_then(|sr| self.resolve_sire(snap, sr));
                            let mut cands: Vec<(&HorseRow, bool)> = snap
                                .sire_horses
                                .iter()
                                .filter(|h| {
                                    !h.is_retired
                                        && h.root_parent_line_id == Some(line_id)
                                        && (self.step2_include_npc
                                            || is_player_farm(h.abl.bokuzyou))
                                })
                                .map(|h| (h, false))
                                .collect();
                            cands.sort_by(|a, b| {
                                is_player_farm(b.0.abl.bokuzyou)
                                    .cmp(&is_player_farm(a.0.abl.bokuzyou))
                                    .then_with(|| (b.0.age < 27).cmp(&(a.0.age < 27)))
                                    .then_with(|| b.0.abl.speed.cmp(&a.0.abl.speed))
                                    .then_with(|| b.0.abl.sub_total().cmp(&a.0.abl.sub_total()))
                            });
                            if let Some(res) = cur_resolved.as_ref() {
                                if res.is_prospective {
                                    cands.insert(0, (res.row, true));
                                }
                            }

                            let sel_label = match cur_resolved.as_ref() {
                                Some(res) => format!(
                                    "{}（{}歲・SP{} ST{}）",
                                    res.row.name,
                                    res.row.age,
                                    res.row.abl.speed,
                                    res.row.abl.stamina
                                ),
                                None => self.current_sires[i]
                                    .as_ref()
                                    .map(|sr| format!("⚠ 找不到：{}", sr.name))
                                    .unwrap_or_else(|| "（請選擇公馬）".to_string()),
                            };

                            egui::ComboBox::from_id_source(format!("cycle8_sire_combo_{}", i))
                                .width(320.0)
                                .selected_text(sel_label)
                                .show_ui(ui, |ui| {
                                    for (cand, is_prosp) in &cands {
                                        let prefix = if *is_prosp {
                                            "[預備] "
                                        } else if is_player_farm(cand.abl.bokuzyou) {
                                            "★"
                                        } else {
                                            ""
                                        };
                                        let age_flag = if cand.age >= 27 {
                                            " [27退]"
                                        } else if cand.age >= 23 {
                                            " [神]"
                                        } else {
                                            ""
                                        };
                                        let lbl = format!(
                                            "{}{} ({}歲{} | {}・{} | SP{} ST{})",
                                            prefix,
                                            cand.name,
                                            cand.age,
                                            age_flag,
                                            area_label_zh(cand.area),
                                            farm_label_zh(cand.abl.bokuzyou),
                                            cand.abl.speed,
                                            cand.abl.stamina
                                        );
                                        let is_sel = cur_resolved.as_ref().is_some_and(|r| {
                                            r.row.category == cand.category && r.row.id == cand.id
                                        });
                                        if ui.selectable_label(is_sel, lbl).clicked() {
                                            self.current_sires[i] = Some(SireRef::from_row(cand));
                                            changed = true;
                                        }
                                    }
                                });

                            if let Some(res) = cur_resolved {
                                if res.is_prospective {
                                    let cat_txt = if res.row.category == HorseCategory::Child {
                                        "預備(幼駒)"
                                    } else {
                                        "預備(現役)"
                                    };
                                    ui.colored_label(
                                        egui::Color32::from_rgb(140, 210, 255),
                                        cat_txt,
                                    );
                                } else {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(130, 230, 150),
                                        "正式種牡",
                                    );
                                }
                                ui.label(format!(
                                    "{}・{}",
                                    area_label_zh(res.row.area),
                                    farm_label_zh(res.row.abl.bokuzyou)
                                ));
                                if let Some((col, txt)) = Self::sire_age_badge(res.row.age) {
                                    ui.colored_label(col, format!("{}歲 {}", res.row.age, txt));
                                } else {
                                    ui.label(format!("{}歲", res.row.age));
                                }
                            } else {
                                ui.colored_label(egui::Color32::from_rgb(255, 110, 110), "未指定");
                                ui.label("-");
                                ui.label("-");
                            }
                            ui.end_row();
                        }
                    });
            });

        if changed {
            self.step3_cache = None;
            self.step7_cache = None;
            self.save_state();
        }

        ui.separator();
        let ready = self.all_sires_resolved(snap);
        ui.horizontal(|ui| {
            let btn = egui::Button::new(
                egui::RichText::new("確定 8 匹公馬 → 進入步驟 3（自動計算最接近 8 血活配對）")
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(egui::Color32::from_rgb(28, 125, 65));
            if ui.add_enabled(ready, btn).clicked() {
                self.auto_optimize_pairing(snap);
                self.step = CycleStep::Step3Pairing;
                self.save_state();
            }
            if !ready {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 130, 110),
                    "請確認 8 個系統皆已選定有效公馬",
                );
            }
        });
    }

    // 步驟 3：一代 8 血活自動配對 ＋ 連動調整建議
    fn show_step3_pairing(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        let (mat, pair_masks) = self.get_step3_data(snap);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(
                    "步驟 3：8 系配對規劃（手動修改任一系，系統即時建議其他系連動調整）",
                )
                .size(15.0)
                .color(egui::Color32::from_rgb(255, 225, 130))
                .strong(),
            );
            ui.separator();
            if ui.button("重新自動計算最佳 8 血活配對").clicked() {
                self.step3_cache = None;
                self.auto_optimize_pairing(snap);
            }
        });

        let mut edited: Option<(usize, usize, [usize; 8])> = None;
        let mut target_counts = [0usize; 8];
        for &p in &self.pairing {
            if p < 8 {
                target_counts[p] += 1;
            }
        }

        egui::Grid::new("wp8_cycle_step3_grid")
            .striped(true)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                for hdr in [
                    "公馬槽位",
                    "選定種公馬（齡／區・牧場）",
                    "配對目標母系（可調整）",
                    "最高 3 代親系統數",
                    "最高爆發力",
                    "該系可用母馬數",
                ] {
                    ui.label(egui::RichText::new(hdr).strong());
                }
                ui.end_row();

                for i in 0..8 {
                    let s_name = self.parent_lines[i]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!("{} ({})", SLOT_LABELS[i], s_name))
                            .color(egui::Color32::from_rgb(120, 205, 255))
                            .strong(),
                    );

                    if let Some(res) = self.current_sires[i]
                        .as_ref()
                        .and_then(|sr| self.resolve_sire(snap, sr))
                    {
                        let tag = if res.is_prospective { "[預] " } else { "" };
                        ui.label(format!(
                            "{}{} ({}歲・{}・{})",
                            tag,
                            res.row.name,
                            res.row.age,
                            area_label_zh(res.row.area),
                            farm_label_zh(res.row.abl.bokuzyou)
                        ));
                    } else {
                        ui.label("-");
                    }

                    let cur_p = self.pairing[i];
                    let cur_p_name = self.parent_lines[cur_p]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_default();
                    let dup_warn = if target_counts[cur_p] > 1 {
                        " ⚠重複"
                    } else {
                        ""
                    };

                    egui::ComboBox::from_id_source(format!("cycle8_pair_combo_{}", i))
                        .width(240.0)
                        .selected_text(format!(
                            "配 {} ({}){}",
                            SLOT_LABELS[cur_p], cur_p_name, dup_warn
                        ))
                        .show_ui(ui, |ui| {
                            for j in 0..8 {
                                if j == i {
                                    continue;
                                }
                                let j_name = self.parent_lines[j]
                                    .map(|id| snap.parent_line_display_name(id))
                                    .unwrap_or_default();
                                let c = mat[i][j];
                                let lbl = format!(
                                    "配 {} ({}) ｜ {}/8本 ｜ 爆發{}",
                                    SLOT_LABELS[j], j_name, c.best_gen3, c.best_exp
                                );
                                if ui.selectable_label(cur_p == j, lbl).clicked() && cur_p != j {
                                    let prev = self.pairing;
                                    self.pairing[i] = j;
                                    edited = Some((i, j, prev));
                                }
                            }
                        });

                    let cell = mat[i][cur_p];
                    ui.colored_label(
                        Self::gen3_color(cell.best_gen3),
                        egui::RichText::new(format!("{}/8 本", cell.best_gen3)).strong(),
                    );
                    ui.label(format!("+{}", cell.best_exp));
                    ui.label(format!("{} 頭", cell.dam_count));
                    ui.end_row();
                }
            });

        if let Some((ei, ej, prev)) = edited {
            self.compute_suggestion_after_edit(snap, ei, ej, prev);
            self.save_state();
        }
        if let Some(sug) = self.suggestion.clone() {
            if Self::render_suggestion_box(ui, "連動調整建議", "下代 8 血活延續", &sug)
            {
                self.pairing = sug.pairing;
                self.suggestion = None;
                self.notice = "已套用連動調整建議".to_string();
                self.save_state();
            }
        }

        ui.separator();
        let is_bij = Self::is_bijection(&self.pairing);
        let cur_full8 = (0..8)
            .filter(|&i| mat[i][self.pairing[i]].best_gen3 == 8)
            .count();
        let cur_next_ok = is_bij && Self::check_next_gen_all_8(&pair_masks, &self.pairing);

        ui.horizontal_wrapped(|ui| {
            let btn = egui::Button::new(
                egui::RichText::new("確定 8 系配對 → 進入步驟 4～6（母馬 / 子代 / 選下代）")
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(egui::Color32::from_rgb(28, 125, 65));
            if ui.add_enabled(is_bij, btn).clicked() {
                self.suggestion = None;
                self.step = CycleStep::Step4Work;
                self.selected_dam_key = None;
                self.save_state();
            }
            if !is_bij {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 120, 110),
                    "目前目標母系有重複分配，請點上方「一鍵套用建議調整」或手動調成 1 對 1",
                );
            } else {
                ui.label(
                    egui::RichText::new(format!(
                        "目前狀態：當代 {}/8 系達 8 血活{}",
                        cur_full8,
                        if cur_next_ok {
                            "｜下代可延續 8 血活"
                        } else {
                            ""
                        }
                    ))
                    .size(13.5)
                    .color(egui::Color32::LIGHT_GRAY),
                );
            }
        });
    }

    // 步驟 4～6：母馬前 20 名 / 上方母馬所生全部子代（DM優先排序＋右鍵複製）/ 選下代與升格
    fn show_step4_to_6(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        snap: &Wp8Snapshot,
        next_ready_count: usize,
    ) {
        ui.horizontal_wrapped(|ui| {
            for i in 0..8 {
                let has_next = self.next_sires[i]
                    .as_ref()
                    .and_then(|sr| self.resolve_sire(snap, sr))
                    .is_some();
                let alert = self.current_sires[i]
                    .as_ref()
                    .and_then(|sr| self.resolve_sire(snap, sr))
                    .and_then(|r| {
                        if r.row.age >= 27 {
                            Some("🔴")
                        } else if r.row.age >= 23 {
                            Some("🟡")
                        } else {
                            None
                        }
                    })
                    .unwrap_or("");
                let lbl = format!(
                    "{}{}→{} {}",
                    alert,
                    SLOT_LABELS[i],
                    SLOT_LABELS[self.pairing[i]],
                    if has_next { "✅" } else { "⬜" }
                );
                if ui.selectable_label(self.active_slot == i, lbl).clicked() {
                    self.active_slot = i;
                    self.selected_dam_key = None;
                    self.save_state();
                }
            }

            ui.separator();
            let gen2_btn = egui::Button::new(
                egui::RichText::new(format!("步驟7：二代配對預排 ({}/8)", next_ready_count))
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(if next_ready_count > 0 {
                egui::Color32::from_rgb(35, 115, 175)
            } else {
                egui::Color32::from_rgb(75, 75, 82)
            });
            if ui.add_enabled(next_ready_count > 0, gen2_btn).clicked() {
                self.gen2_active_slot = if self.next_sires[self.active_slot].is_some() {
                    self.active_slot
                } else {
                    (0..8).find(|&i| self.next_sires[i].is_some()).unwrap_or(0)
                };
                self.step = CycleStep::Step7Gen2;
                self.save_state();
                return;
            }

            let promote_btn = egui::Button::new(
                egui::RichText::new(format!(
                    "⬆ 全部升格為第一代 ({}/8) → 回步驟2",
                    next_ready_count
                ))
                .color(egui::Color32::WHITE)
                .strong(),
            )
            .fill(if next_ready_count == 8 {
                egui::Color32::from_rgb(195, 115, 20)
            } else {
                egui::Color32::from_rgb(75, 75, 82)
            });
            if ui
                .add_enabled(next_ready_count == 8, promote_btn)
                .on_hover_text("升格後回到步驟 2；若步驟 7 二代預排已是合法 1 對 1 會自動套用")
                .clicked()
            {
                self.promote_next_sires(snap);
                return;
            }
        });

        ui.separator();

        let slot = self.active_slot;
        let target_slot = self.pairing[slot];
        let (Some(sire_line_id), Some(dam_line_id)) =
            (self.parent_lines[slot], self.parent_lines[target_slot])
        else {
            return;
        };
        let Some(sire_ref) = self.current_sires[slot].clone() else {
            ui.colored_label(
                egui::Color32::from_rgb(255, 120, 110),
                "此槽位尚未指定公馬，請回步驟 2 設定。",
            );
            return;
        };
        let Some(sire_res) = self.resolve_sire(snap, &sire_ref) else {
            ui.colored_label(
                egui::Color32::from_rgb(255, 120, 110),
                format!("找不到公馬「{}」，請回步驟 2 重新選擇。", sire_ref.name),
            );
            return;
        };
        let sire = sire_res.row;

        ui.horizontal_wrapped(|ui| {
            let status_tag = if sire_res.is_prospective {
                "[預備種公馬・模擬中]"
            } else {
                "[正式種公馬]"
            };
            ui.label(
                egui::RichText::new(format!(
                    "【{}系・{}】{} {} ｜ SP:{} ST:{} 副和:{} ｜ {}・{} → 配 {}系({})",
                    SLOT_LABELS[slot],
                    snap.parent_line_display_name(sire_line_id),
                    sire.name,
                    status_tag,
                    sire.abl.speed,
                    sire.abl.stamina,
                    sire.abl.sub_total(),
                    area_label_zh(sire.area),
                    farm_label_zh(sire.abl.bokuzyou),
                    SLOT_LABELS[target_slot],
                    snap.parent_line_display_name(dam_line_id)
                ))
                .size(14.5)
                .color(egui::Color32::from_rgb(255, 225, 130))
                .strong(),
            );
            if let Some((col, txt)) = Self::sire_age_badge(sire.age) {
                ui.colored_label(col, format!("{}歲 {}", sire.age, txt));
            } else {
                ui.label(format!("{}歲", sire.age));
            }
        });

        // 步驟 4：可配種母馬前 20 名
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 4：可配種母馬前 20 名")
                    .color(egui::Color32::from_rgb(130, 215, 255))
                    .strong(),
            );
            ui.checkbox(&mut self.dam_only_player, "只看自家母馬(30/31/33/34)");
            ui.checkbox(&mut self.dam_hide_retired, "隱藏引退與22歲以上");
            ui.checkbox(&mut self.dam_same_area_only, "只看與公馬同區");
        });

        let dam_ranked = Self::collect_ranked_dams(
            snap,
            sire,
            dam_line_id,
            self.dam_only_player,
            self.dam_hide_retired,
            self.dam_same_area_only,
        );
        let visible_dam_bloods: HashSet<u32> = dam_ranked
            .iter()
            .take(20)
            .filter_map(|(d, _)| d.blood_num)
            .collect();
        let dam_table_h = (ui.available_height() - 395.0).max(170.0);

        let (selected_dam_eval, dam_copied) = Self::render_dam_ranking_table(
            ui,
            "wp8_cycle_step4_dams_scroll",
            "wp8_cycle_step4_dams_grid",
            dam_table_h,
            sire,
            &dam_ranked,
            20,
            false,
            &mut self.selected_dam_key,
        );
        let mut copied_notice = dam_copied;

        if let Some((dam, ev)) = selected_dam_eval {
            ui.label(
                egui::RichText::new(format!(
                    "選中明細【{} × {}】{}",
                    sire.name,
                    dam.name,
                    Self::format_eval_detail(&ev)
                ))
                .size(13.5)
                .color(egui::Color32::from_rgb(200, 230, 255)),
            );
        }

        ui.separator();

        // 步驟 5：上方母馬與本系公馬所生全部子代（排序：1.DM → 2.性別 → 3.年齡 → 4.SP）
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 5：上方母馬與本系公馬所生子代（右鍵馬名複製貼入 Excel）")
                    .color(egui::Color32::from_rgb(255, 195, 120))
                    .strong(),
            );
            ui.checkbox(&mut self.step5_only_visible_dams, "僅限上方母馬所生");
            if !self.step5_only_visible_dams {
                ui.checkbox(&mut self.dm_strict_maternal_line, "僅限對應母系所生");
            }
            if ui
                .button(if self.step5_age_desc {
                    "年齡：▼降冪"
                } else {
                    "年齡：▲升冪"
                })
                .on_hover_text("排序順序固定為：1.DM → 2.性別 → 3.年齡 → 4.SP")
                .clicked()
            {
                self.step5_age_desc = !self.step5_age_desc;
            }
        });

        if let Some(sire_bn) = sire.blood_num {
            let mut seen_children = HashSet::new();
            let mut children: Vec<&HorseRow> = snap
                .sire_horses
                .iter()
                .chain(snap.dam_horses.iter())
                .chain(snap.race_horses.iter())
                .chain(snap.child_horses.iter())
                .filter(|h| {
                    if h.father_blood_num != Some(sire_bn) {
                        return false;
                    }
                    if self.step5_only_visible_dams {
                        let Some(mb) = h.mother_blood_num else {
                            return false;
                        };
                        if !visible_dam_bloods.contains(&mb) {
                            return false;
                        }
                    } else if self.dm_strict_maternal_line
                        && h.mother_blood_num
                            .and_then(|mb| snap.root_parent_of_blood(mb))
                            != Some(dam_line_id)
                    {
                        return false;
                    }
                    seen_children.insert((h.name.as_str(), h.gender_zh, h.mother_blood_num))
                })
                .collect();

            let gender_rank = |g: &str| match g {
                "牡" => 0u8,
                "牝" => 1u8,
                _ => 2u8,
            };
            children.sort_by(|a, b| {
                b.is_dmatch_winner
                    .cmp(&a.is_dmatch_winner)
                    .then_with(|| gender_rank(a.gender_zh).cmp(&gender_rank(b.gender_zh)))
                    .then_with(|| {
                        if self.step5_age_desc {
                            b.age.cmp(&a.age)
                        } else {
                            a.age.cmp(&b.age)
                        }
                    })
                    .then_with(|| b.abl.speed.cmp(&a.abl.speed))
                    .then_with(|| b.abl.sub_total().cmp(&a.abl.sub_total()))
            });

            let dm_cnt = children.iter().filter(|c| c.is_dmatch_winner).count();
            ui.label(
                egui::RichText::new(format!(
                    "共 {} 頭（DM冠 {} 頭）｜排序：1.DM → 2.性別 → 3.年齡({}) → 4.SP",
                    children.len(),
                    dm_cnt,
                    if self.step5_age_desc {
                        "高→低"
                    } else {
                        "低→高"
                    }
                ))
                .size(13.0)
                .color(egui::Color32::from_rgb(160, 210, 245)),
            );

            if children.is_empty() {
                ui.label(
                    egui::RichText::new(
                        if self.step5_only_visible_dams && visible_dam_bloods.is_empty() {
                            "目前上方無符合篩選條件的母馬。"
                        } else {
                            "目前查無符合條件的子代。"
                        },
                    )
                    .size(13.5)
                    .color(egui::Color32::GRAY),
                );
            } else {
                let mut set_next_from_child: Option<SireRef> = None;
                egui::ScrollArea::both()
                    .id_source("wp8_cycle_step5_children_scroll")
                    .max_height(185.0)
                    .show(ui, |ui| {
                        egui::Grid::new("wp8_cycle_step5_children_grid")
                            .striped(true)
                            .spacing([10.0, 3.0])
                            .show(ui, |ui| {
                                for hdr in [
                                    "DM",
                                    "性別",
                                    "馬名",
                                    "狀態",
                                    "年齡",
                                    "SP/ST/副和",
                                    "母馬",
                                    "地區・牧場",
                                    "操作",
                                ] {
                                    ui.label(egui::RichText::new(hdr).strong());
                                }
                                ui.end_row();

                                for &ch in &children {
                                    if ch.is_dmatch_winner {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(255, 215, 85),
                                            egui::RichText::new("O").strong(),
                                        );
                                    } else {
                                        ui.colored_label(egui::Color32::GRAY, "X");
                                    }
                                    ui.colored_label(
                                        if ch.gender_zh == "牡" {
                                            egui::Color32::from_rgb(120, 200, 255)
                                        } else if ch.gender_zh == "牝" {
                                            egui::Color32::from_rgb(255, 160, 195)
                                        } else {
                                            egui::Color32::GRAY
                                        },
                                        ch.gender_zh,
                                    );

                                    let disp_name = if ch.is_dmatch_winner {
                                        format!("🏆 {}", ch.name)
                                    } else {
                                        ch.name.clone()
                                    };
                                    let is_next_sel = self.next_sires[slot]
                                        .as_ref()
                                        .is_some_and(|sr| sr.matches_row(ch));
                                    let name_resp =
                                        ui.selectable_label(is_next_sel, disp_name).on_hover_text(
                                            "右鍵複製「馬名 / 子系統 / 父系統 / 牝系」貼入 Excel",
                                        );
                                    if name_resp.secondary_clicked() {
                                        copied_notice = Some((
                                            ch.name.clone(),
                                            format!(
                                                "{}\t{}\t{}\t{}",
                                                ch.name,
                                                ch.family_line_name,
                                                ch.parent_line_name,
                                                ch.mare_line_name
                                            ),
                                        ));
                                    }

                                    let cat_zh = match ch.category {
                                        HorseCategory::Race => {
                                            if ch.is_retired {
                                                "退役"
                                            } else {
                                                "現役"
                                            }
                                        }
                                        HorseCategory::Sire => {
                                            if ch.is_retired {
                                                "種牡(退)"
                                            } else {
                                                "種公馬"
                                            }
                                        }
                                        HorseCategory::Dam => {
                                            if ch.is_retired {
                                                "繁殖(退)"
                                            } else {
                                                "繁殖母馬"
                                            }
                                        }
                                        HorseCategory::Child => "幼駒",
                                    };
                                    ui.label(cat_zh);
                                    ui.label(format!("{}歲", ch.age));
                                    ui.label(format!(
                                        "{}/{}/{}",
                                        ch.abl.speed,
                                        ch.abl.stamina,
                                        ch.abl.sub_total()
                                    ));
                                    ui.label(&ch.mother_name);
                                    ui.label(format!(
                                        "{}・{}",
                                        area_label_zh(ch.area),
                                        farm_label_zh(ch.abl.bokuzyou)
                                    ));

                                    if ch.gender_zh == "牡" && !ch.is_retired {
                                        if ui.small_button("設為下代公馬").clicked() {
                                            set_next_from_child = Some(SireRef::from_row(ch));
                                        }
                                    } else {
                                        ui.label("-");
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                if let Some(sr) = set_next_from_child {
                    self.notice =
                        format!("已將「{}」設為 {} 系下一代公馬", sr.name, SLOT_LABELS[slot]);
                    self.next_sires[slot] = Some(sr);
                    self.step7_cache = None;
                    self.gen2_suggestion = None;
                    self.save_state();
                }
            }
        } else {
            ui.label(
                egui::RichText::new("（此槽位目前為未退役之預備種公馬，尚未產生子代）")
                    .size(13.5)
                    .color(egui::Color32::GRAY),
            );
        }

        if let Some((horse_name, tsv)) = copied_notice {
            self.record_copy(ctx, &horse_name, tsv);
        }

        ui.separator();

        // 步驟 6：設定本系下一代公馬
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format!("步驟 6：設定 {} 系下一代公馬", SLOT_LABELS[slot]))
                    .color(egui::Color32::from_rgb(130, 235, 175))
                    .strong(),
            );
            ui.checkbox(&mut self.next_only_player, "只看自家馬");
            ui.checkbox(&mut self.next_only_direct_offspring, "只看本組配對直系子代");
        });

        let sire_bn_opt = sire.blood_num;
        let mut next_cands: Vec<(&HorseRow, bool)> = snap
            .race_horses
            .iter()
            .chain(snap.child_horses.iter())
            .chain(snap.sire_horses.iter())
            .filter(|h| {
                if h.gender_zh != "牡"
                    || h.is_retired
                    || h.root_parent_line_id != Some(sire_line_id)
                {
                    return false;
                }
                if h.category == sire.category && h.id == sire.id {
                    return false;
                }
                if self.next_only_player && !h.is_player_owned {
                    return false;
                }
                let is_direct = sire_bn_opt.is_some()
                    && h.father_blood_num == sire_bn_opt
                    && h.mother_blood_num
                        .and_then(|mb| snap.root_parent_of_blood(mb))
                        == Some(dam_line_id);
                !self.next_only_direct_offspring || is_direct
            })
            .map(|h| {
                let is_direct = sire_bn_opt.is_some()
                    && h.father_blood_num == sire_bn_opt
                    && h.mother_blood_num
                        .and_then(|mb| snap.root_parent_of_blood(mb))
                        == Some(dam_line_id);
                (h, is_direct)
            })
            .collect();
        next_cands.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.0.is_dmatch_winner.cmp(&a.0.is_dmatch_winner))
                .then_with(|| b.0.abl.speed.cmp(&a.0.abl.speed))
                .then_with(|| b.0.abl.sub_total().cmp(&a.0.abl.sub_total()))
        });

        let cur_next_resolved = self.next_sires[slot]
            .as_ref()
            .and_then(|sr| self.resolve_sire(snap, sr));
        let cur_next_txt = match cur_next_resolved.as_ref() {
            Some(res) => format!(
                "[{}] {} ({}歲・SP{} ST{})",
                if res.is_prospective {
                    "預備"
                } else {
                    "正式"
                },
                res.row.name,
                res.row.age,
                res.row.abl.speed,
                res.row.abl.stamina
            ),
            None => self.next_sires[slot]
                .as_ref()
                .map(|sr| format!("⚠ 找不到：{}", sr.name))
                .unwrap_or_else(|| "（尚未指定下一代公馬）".to_string()),
        };

        let mut next_changed = false;
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_source(format!("cycle8_next_sire_combo_{}", slot))
                .width(420.0)
                .selected_text(cur_next_txt)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.next_sires[slot].is_none(), "（清除指定）")
                        .clicked()
                    {
                        self.next_sires[slot] = None;
                        next_changed = true;
                    }
                    for &(cand, is_direct) in next_cands.iter().take(100) {
                        let cat_tag = match cand.category {
                            HorseCategory::Sire => "種牡",
                            HorseCategory::Race => "現役",
                            HorseCategory::Child => "幼駒",
                            HorseCategory::Dam => "母",
                        };
                        let lbl = format!(
                            "{}{}[{}] {} ({}歲 | SP{} ST{} 副{} | 母:{})",
                            if is_direct { "★直系 " } else { "" },
                            if cand.is_dmatch_winner { "🏆DM " } else { "" },
                            cat_tag,
                            cand.name,
                            cand.age,
                            cand.abl.speed,
                            cand.abl.stamina,
                            cand.abl.sub_total(),
                            cand.mother_name
                        );
                        let is_sel = cur_next_resolved.as_ref().is_some_and(|r| {
                            r.row.category == cand.category && r.row.id == cand.id
                        });
                        if ui.selectable_label(is_sel, lbl).clicked() {
                            self.next_sires[slot] = Some(SireRef::from_row(cand));
                            next_changed = true;
                        }
                    }
                });
            if self.next_sires[slot].is_some() && ui.button("清除").clicked() {
                self.next_sires[slot] = None;
                next_changed = true;
            }
        });

        if next_changed {
            self.step7_cache = None;
            self.gen2_suggestion = None;
            self.save_state();
        }

        let summary_parts: Vec<String> = (0..8)
            .map(|i| {
                format!(
                    "{}:{}",
                    SLOT_LABELS[i],
                    self.next_sires[i]
                        .as_ref()
                        .map(|sr| sr.name.as_str())
                        .unwrap_or("未定")
                )
            })
            .collect();
        ui.label(
            egui::RichText::new(format!("下代接班總覽｜{}", summary_parts.join(" ｜ ")))
                .size(13.0)
                .color(egui::Color32::GRAY),
        );
    }

    // 步驟 7：二代公馬挑選配合系與指定牝系（預選母馬父親強制為對應槽位的一代公馬）
    fn show_step7_gen2(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        snap: &Wp8Snapshot,
        next_ready_count: usize,
    ) {
        let mut filter_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 7：二代配對預排（母馬父親限定為一代公馬）")
                    .size(15.0)
                    .color(egui::Color32::from_rgb(255, 225, 130))
                    .strong(),
            );
            ui.separator();
            filter_changed |= ui
                .checkbox(&mut self.gen2_only_player, "只看自家母馬")
                .changed();
            filter_changed |= ui
                .checkbox(&mut self.gen2_hide_retired, "隱藏引退與22歲以上")
                .changed();
            filter_changed |= ui
                .checkbox(&mut self.gen2_same_area_only, "只看同區")
                .changed();
            filter_changed |= ui
                .checkbox(
                    &mut self.gen2_include_prospective_dams,
                    "含現役/幼駒預備母馬",
                )
                .on_hover_text("一併納入一代公馬所生、尚未退役的現役牝馬與幼駒牝馬進行模擬")
                .changed();

            if ui
                .button("二代 8 血活自動預排")
                .on_hover_text("針對已選定的二代公馬自動計算最接近 8 血活的配合親系統")
                .clicked()
            {
                self.step7_cache = None;
                self.auto_optimize_gen2_pairing(snap);
            }

            let promote_btn = egui::Button::new(
                egui::RichText::new(format!("⬆ 全部升格為第一代 ({}/8)", next_ready_count))
                    .color(egui::Color32::WHITE)
                    .strong(),
            )
            .fill(if next_ready_count == 8 {
                egui::Color32::from_rgb(195, 115, 20)
            } else {
                egui::Color32::from_rgb(75, 75, 82)
            });
            if ui
                .add_enabled(next_ready_count == 8, promote_btn)
                .on_hover_text("升格後會把目前二代預排表直接帶入為新第一代配對")
                .clicked()
            {
                self.promote_next_sires(snap);
                return;
            }
        });

        if filter_changed {
            self.step7_cache = None;
            self.gen2_suggestion = None;
        }

        let (mat, pair_masks) = self.get_step7_data(snap);
        let mut target_counts = [0usize; 8];
        for &p in &self.next_pairing {
            if p < 8 {
                target_counts[p] += 1;
            }
        }

        let mut edited: Option<(usize, usize, [usize; 8])> = None;
        let mut mare_line_changed = false;

        egui::Grid::new("wp8_cycle_step7_grid")
            .striped(true)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                for hdr in [
                    "檢視",
                    "二代公馬（齡／身分／SP ST）",
                    "預排配合母系（父＝一代公馬）",
                    "指定牝系（未選＝不限）",
                    "評價",
                    "爆發力",
                    "血活",
                    "危險",
                    "母馬數",
                ] {
                    ui.label(egui::RichText::new(hdr).strong());
                }
                ui.end_row();

                for i in 0..8 {
                    let s_name = self.parent_lines[i]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_default();
                    if ui
                        .selectable_label(
                            self.gen2_active_slot == i,
                            format!("{} ({})", SLOT_LABELS[i], s_name),
                        )
                        .clicked()
                    {
                        self.gen2_active_slot = i;
                        self.gen2_selected_dam_key = None;
                        self.save_state();
                    }

                    let resolved = self.next_sires[i]
                        .as_ref()
                        .and_then(|sr| self.resolve_sire(snap, sr));
                    if let Some(res) = resolved.as_ref() {
                        ui.label(format!(
                            "{}{}{} ({}歲・SP{} ST{})",
                            if res.is_prospective {
                                "[預] "
                            } else {
                                "[種] "
                            },
                            if res.row.is_dmatch_winner { "🏆" } else { "" },
                            res.row.name,
                            res.row.age,
                            res.row.abl.speed,
                            res.row.abl.stamina
                        ));
                    } else if let Some(sr) = self.next_sires[i].as_ref() {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 130, 110),
                            format!("⚠ 找不到：{}", sr.name),
                        );
                    } else {
                        ui.colored_label(egui::Color32::GRAY, "（尚未於步驟6指定）");
                    }

                    let cur_p = self.next_pairing[i];
                    let cur_p_name = self.parent_lines[cur_p]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_default();
                    let dup_warn = if target_counts[cur_p] > 1 {
                        " ⚠重複"
                    } else {
                        ""
                    };

                    egui::ComboBox::from_id_source(format!("cycle8_gen2_pair_combo_{}", i))
                        .width(215.0)
                        .selected_text(format!(
                            "配 {} ({}){}",
                            SLOT_LABELS[cur_p], cur_p_name, dup_warn
                        ))
                        .show_ui(ui, |ui| {
                            for j in 0..8 {
                                if j == i {
                                    continue;
                                }
                                let j_name = self.parent_lines[j]
                                    .map(|id| snap.parent_line_display_name(id))
                                    .unwrap_or_default();
                                let c = mat[i][j];
                                let lbl = if c.dam_count > 0 {
                                    format!(
                                        "配 {} ({}) ｜ {} 爆發{} ｜ {}/8本 危{} ｜ {}頭",
                                        SLOT_LABELS[j],
                                        j_name,
                                        c.top_grade.label(),
                                        c.top_exp,
                                        c.top_gen3,
                                        c.top_risk,
                                        c.dam_count
                                    )
                                } else {
                                    format!("配 {} ({}) ｜ 0 頭", SLOT_LABELS[j], j_name)
                                };
                                if ui.selectable_label(cur_p == j, lbl).clicked() && cur_p != j {
                                    let prev = self.next_pairing;
                                    self.next_pairing[i] = j;
                                    self.gen2_active_slot = i;
                                    self.gen2_selected_dam_key = None;
                                    edited = Some((i, j, prev));
                                }
                            }
                        });

                    // 每槽位獨立指定候選母馬的牝系（None = 有無牝系皆可不判斷）
                    let sire_area = resolved.as_ref().map(|r| r.row.area);
                    let ml_opts = self.available_gen2_mare_lines(snap, cur_p, sire_area);
                    let cur_ml_txt = self.gen2_mare_lines[i].as_deref().unwrap_or("（不限）");

                    egui::ComboBox::from_id_source(format!("cycle8_gen2_mareline_combo_{}", i))
                        .width(155.0)
                        .selected_text(cur_ml_txt)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    self.gen2_mare_lines[i].is_none(),
                                    "（不限・有無牝系皆可）",
                                )
                                .clicked()
                            {
                                if self.gen2_mare_lines[i].is_some() {
                                    self.gen2_mare_lines[i] = None;
                                    self.gen2_active_slot = i;
                                    self.gen2_selected_dam_key = None;
                                    mare_line_changed = true;
                                }
                            }
                            for (ml_name, ml_rank, cnt) in &ml_opts {
                                let badge = match *ml_rank {
                                    2 => "★名牝・",
                                    1 => "主流・",
                                    _ => "",
                                };
                                let lbl = format!("{} ({}{}頭)", ml_name, badge, cnt);
                                let is_sel =
                                    self.gen2_mare_lines[i].as_deref() == Some(ml_name.as_str());
                                if ui.selectable_label(is_sel, lbl).clicked() && !is_sel {
                                    self.gen2_mare_lines[i] = Some(ml_name.clone());
                                    self.gen2_active_slot = i;
                                    self.gen2_selected_dam_key = None;
                                    mare_line_changed = true;
                                }
                            }
                        });

                    let cell = mat[i][cur_p];
                    if resolved.is_some() && cell.dam_count > 0 {
                        let (gr, gg, gb) = cell.top_grade.color_rgb();
                        ui.colored_label(
                            egui::Color32::from_rgb(gr, gg, gb),
                            egui::RichText::new(cell.top_grade.label()).strong(),
                        );
                        ui.colored_label(
                            Self::exp_color(cell.top_exp),
                            egui::RichText::new(format!("{}", cell.top_exp)).strong(),
                        );
                        ui.colored_label(
                            Self::gen3_color(cell.top_gen3),
                            egui::RichText::new(format!("{}/8", cell.top_gen3)).strong(),
                        );
                        ui.colored_label(
                            Self::risk_color(cell.top_risk),
                            format!("{}", cell.top_risk),
                        );
                        ui.label(format!("{} 頭", cell.dam_count));
                    } else {
                        ui.label("-");
                        ui.label("-");
                        ui.label("-");
                        ui.label("-");
                        ui.label(format!("{} 頭", cell.dam_count));
                    }
                    ui.end_row();
                }
            });

        if mare_line_changed {
            self.step7_cache = None;
            self.save_state();
        }
        if let Some((ei, ej, prev)) = edited {
            // 若原本選了某個牝系，但換過去的目標系一代公馬女兒中沒有該牝系，自動清回「不限」避免空清單
            if let Some(cur_ml) = self.gen2_mare_lines[ei].as_deref() {
                let has_ml = self
                    .available_gen2_mare_lines(snap, ej, None)
                    .iter()
                    .any(|(name, _, _)| name == cur_ml);
                if !has_ml {
                    self.gen2_mare_lines[ei] = None;
                }
            }
            self.step7_cache = None;
            self.compute_gen2_suggestion_after_edit(snap, ei, ej, prev);
            self.save_state();
        }
        if let Some(sug) = self.gen2_suggestion.clone() {
            if Self::render_suggestion_box(ui, "二代連動建議", "下下代 8 血活延續", &sug)
            {
                self.next_pairing = sug.pairing;
                self.gen2_suggestion = None;
                self.step7_cache = None;
                self.notice = "已套用二代連動調整建議".to_string();
                self.save_state();
            }
        }

        let is_bij = Self::is_bijection(&self.next_pairing);
        let next_ok = is_bij && Self::check_next_gen_all_8(&pair_masks, &self.next_pairing);
        if !is_bij {
            ui.colored_label(
                egui::Color32::from_rgb(255, 120, 110),
                "⚠ 目前二代目標母系有重複分配，升格時不會自動套用，請點「一鍵套用建議調整」或調成 1 對 1。",
            );
        } else if next_ok {
            ui.label(
                egui::RichText::new("✓ 目前二代預排為 1 對 1，且下下代可延續 8 血活。")
                    .size(13.0)
                    .color(egui::Color32::from_rgb(120, 225, 155)),
            );
        }

        ui.separator();

        let slot = self.gen2_active_slot;
        let target_slot = self.next_pairing[slot];
        let (Some(sire_line_id), Some(dam_line_id)) =
            (self.parent_lines[slot], self.parent_lines[target_slot])
        else {
            return;
        };
        let Some(sire_ref) = self.next_sires[slot].clone() else {
            ui.colored_label(
                egui::Color32::GRAY,
                format!("【{}系・{}】尚未在步驟 6 指定二代公馬，請先點上方其他槽位檢視或回步驟 6 指定。", SLOT_LABELS[slot], snap.parent_line_display_name(sire_line_id)),
            );
            return;
        };
        let Some(sire_res) = self.resolve_sire(snap, &sire_ref) else {
            ui.colored_label(
                egui::Color32::from_rgb(255, 120, 110),
                format!("找不到二代公馬「{}」，請回步驟 6 重新選擇。", sire_ref.name),
            );
            return;
        };
        let sire = sire_res.row;

        let gen1_father_name = self.current_sires[target_slot]
            .as_ref()
            .map(|sr| sr.name.as_str())
            .unwrap_or("未指定一代公馬");
        let active_ml_filter = self.gen2_mare_lines[slot].clone();
        let dam_ranked =
            self.collect_gen2_ranked_dams(snap, sire, target_slot, active_ml_filter.as_deref());

        let mut lower_ml_changed = false;
        ui.horizontal_wrapped(|ui| {
            let ml_tag = match active_ml_filter.as_deref() {
                Some(ml) => format!("・指定牝系:{}", ml),
                None => "・牝系:不限".to_string(),
            };
            ui.label(
                egui::RichText::new(format!(
                    "二代配合母馬明細：【{}系 {} {}】× {}系({})（父＝一代 {} {}｜共 {} 頭）",
                    SLOT_LABELS[slot],
                    sire.name,
                    if sire_res.is_prospective {
                        "[預備模擬]"
                    } else {
                        "[正式種牡]"
                    },
                    SLOT_LABELS[target_slot],
                    snap.parent_line_display_name(dam_line_id),
                    gen1_father_name,
                    ml_tag,
                    dam_ranked.len()
                ))
                .size(14.5)
                .color(egui::Color32::from_rgb(130, 215, 255))
                .strong(),
            );
            if self.gen2_mare_lines[slot].is_some() && ui.small_button("清除牝系篩選").clicked()
            {
                self.gen2_mare_lines[slot] = None;
                lower_ml_changed = true;
            }
            ui.checkbox(&mut self.gen2_show_all_dams, "顯示全部（預設前 20）");
        });
        if lower_ml_changed {
            self.step7_cache = None;
            self.save_state();
        }

        let limit = if self.gen2_show_all_dams {
            dam_ranked.len()
        } else {
            20
        };
        let table_h = (ui.available_height() - 42.0).max(180.0);
        let (selected_dam_eval, copied_notice) = Self::render_dam_ranking_table(
            ui,
            "wp8_cycle_step7_dams_scroll",
            "wp8_cycle_step7_dams_grid",
            table_h,
            sire,
            &dam_ranked,
            limit,
            true,
            &mut self.gen2_selected_dam_key,
        );

        if let Some((dam, ev)) = selected_dam_eval {
            ui.label(
                egui::RichText::new(format!(
                    "選中明細【{} × {}】評價 {}({}) ｜ {}",
                    sire.name,
                    dam.name,
                    ev.overall_grade.label(),
                    ev.overall_score,
                    Self::format_eval_detail(&ev)
                ))
                .size(13.5)
                .color(egui::Color32::from_rgb(200, 230, 255)),
            );
        }
        if let Some((horse_name, tsv)) = copied_notice {
            self.record_copy(ctx, &horse_name, tsv);
        }
    }
}
