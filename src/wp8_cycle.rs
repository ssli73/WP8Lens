use crate::wp8_breeding::{PairEval, evaluate_pair_full};
use crate::wp8_data::{
    HorseCategory, HorseRow, Wp8Snapshot, area_label_zh, farm_label_zh, is_player_farm,
};
use eframe::egui;
use ini::Ini;
use std::collections::HashSet;

const CYCLE_CONFIG_FILE: &str = "cycle8.ini";
const SLOT_LABELS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CycleStep {
    Step1Lines = 1,
    Step2Sires = 2,
    Step3Pairing = 3,
    Step4Work = 4,
}

impl CycleStep {
    fn from_u8(v: u8) -> Self {
        match v {
            2 => Self::Step2Sires,
            3 => Self::Step3Pairing,
            4 => Self::Step4Work,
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

#[derive(Clone, Copy, Default)]
struct PairCellScore {
    best_gen3: usize,
    best_exp: i32,
    dam_count: usize,
}

#[derive(Clone)]
struct PairingSuggestion {
    pairing: [usize; 8],
    full8_count: usize,
    next_gen_all_8: bool,
    diffs: Vec<(usize, usize, usize)>, // (slot, old_partner, new_partner)
}

struct Step3Cache {
    sync_gen: u64,
    parent_lines: [Option<u32>; 8],
    current_sires: [Option<SireRef>; 8],
    mat: [[PairCellScore; 8]; 8],
    pair_masks: [u8; 8],
}

pub struct Cycle8Ui {
    step: CycleStep,
    parent_lines: [Option<u32>; 8],
    current_sires: [Option<SireRef>; 8],
    pairing: [usize; 8],
    next_sires: [Option<SireRef>; 8],
    active_slot: usize,

    // UI 輔助篩選與快取狀態
    step1_filter: String,
    step2_include_npc: bool,
    dam_only_player: bool,
    dam_hide_retired: bool,
    dam_same_area_only: bool,
    dm_strict_maternal_line: bool,
    next_only_player: bool,
    next_only_direct_offspring: bool,
    selected_dam_id: Option<u32>,
    suggestion: Option<PairingSuggestion>,
    notice: String,
    sync_gen: u64,
    step3_cache: Option<Step3Cache>,
}

impl Default for Cycle8Ui {
    fn default() -> Self {
        let mut ui = Self {
            step: CycleStep::Step1Lines,
            parent_lines: [None; 8],
            current_sires: std::array::from_fn(|_| None),
            pairing: [1, 0, 3, 2, 5, 4, 7, 6],
            next_sires: std::array::from_fn(|_| None),
            active_slot: 0,
            step1_filter: String::new(),
            step2_include_npc: true,
            dam_only_player: true,
            dam_hide_retired: true,
            dam_same_area_only: false,
            dm_strict_maternal_line: true,
            next_only_player: true,
            next_only_direct_offspring: false,
            selected_dam_id: None,
            suggestion: None,
            notice: String::new(),
            sync_gen: 0,
            step3_cache: None,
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
        }
        if let Some(sec) = conf.section(Some("LINES")) {
            for i in 0..8 {
                let key = format!("L{}", i);
                self.parent_lines[i] = sec.get(&key).and_then(|v| v.trim().parse::<u32>().ok());
            }
        }
        if let Some(sec) = conf.section(Some("PAIRING")) {
            for i in 0..8 {
                let key = format!("P{}", i);
                if let Some(p) = sec.get(&key).and_then(|v| v.trim().parse::<usize>().ok()) {
                    if p < 8 && p != i {
                        self.pairing[i] = p;
                    }
                }
            }
        }
        if let Some(sec) = conf.section(Some("SIRES")) {
            for i in 0..8 {
                let key = format!("S{}", i);
                self.current_sires[i] = sec.get(&key).and_then(SireRef::decode);
            }
        }
        if let Some(sec) = conf.section(Some("NEXT_SIRES")) {
            for i in 0..8 {
                let key = format!("N{}", i);
                self.next_sires[i] = sec.get(&key).and_then(SireRef::decode);
            }
        }
    }

    fn save_state(&self) {
        let mut conf = Ini::new();
        conf.with_section(Some("STATE"))
            .set("step", (self.step as u8).to_string())
            .set("activeSlot", self.active_slot.to_string());

        {
            let mut sec = conf.with_section(Some("LINES"));
            for i in 0..8 {
                let val = self.parent_lines[i]
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                sec.set(format!("L{}", i), val);
            }
        }
        {
            let mut sec = conf.with_section(Some("PAIRING"));
            for i in 0..8 {
                sec.set(format!("P{}", i), self.pairing[i].to_string());
            }
        }
        {
            let mut sec = conf.with_section(Some("SIRES"));
            for i in 0..8 {
                let val = self.current_sires[i]
                    .as_ref()
                    .map(SireRef::encode)
                    .unwrap_or_default();
                sec.set(format!("S{}", i), val);
            }
        }
        {
            let mut sec = conf.with_section(Some("NEXT_SIRES"));
            for i in 0..8 {
                let val = self.next_sires[i]
                    .as_ref()
                    .map(SireRef::encode)
                    .unwrap_or_default();
                sec.set(format!("N{}", i), val);
            }
        }
        let _ = conf.write_to_file(CYCLE_CONFIG_FILE);
    }

    /// 每次重新讀取遊戲記憶體後同步：自動將已退役的「預備種公馬」無縫轉正為正式種公馬
    pub fn sync_with_snapshot(&mut self, snap: &Wp8Snapshot) {
        self.sync_gen = self.sync_gen.wrapping_add(1);
        self.step3_cache = None;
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

    /// 步驟 2：依親系統自動挑選 8 匹最適合的種公馬（優先：自家牧場 30/31/33/34 → 未引退 → <27歲 → SP＋副參和）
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
                let a_own = is_player_farm(a.abl.bokuzyou);
                let b_own = is_player_farm(b.abl.bokuzyou);
                let a_ok_age = a.age < 27;
                let b_ok_age = b.age < 27;
                let a_gp_cnt = snap
                    .grandparent_root_lines(a)
                    .into_iter()
                    .flatten()
                    .collect::<HashSet<_>>()
                    .len();
                let b_gp_cnt = snap
                    .grandparent_root_lines(b)
                    .into_iter()
                    .flatten()
                    .collect::<HashSet<_>>()
                    .len();

                b_own
                    .cmp(&a_own)
                    .then_with(|| b_ok_age.cmp(&a_ok_age))
                    .then_with(|| b_gp_cnt.cmp(&a_gp_cnt))
                    .then_with(|| b.abl.speed.cmp(&a.abl.speed))
                    .then_with(|| b.abl.sub_total().cmp(&a.abl.sub_total()))
            });

            self.current_sires[i] = cands.first().map(|h| SireRef::from_row(h));
        }
        self.save_state();
    }

    /// 建立 8×8 相容性矩陣：(slot i 公馬 × slot j 母系母馬群) 的最高 3 代親系統數與最高爆發力
    fn build_compat_matrix(&self, snap: &Wp8Snapshot) -> [[PairCellScore; 8]; 8] {
        let mut mat = [[PairCellScore::default(); 8]; 8];
        let resolved: [Option<ResolvedSire<'_>>; 8] = std::array::from_fn(|i| {
            self.current_sires[i]
                .as_ref()
                .and_then(|sr| self.resolve_sire(snap, sr))
        });

        // 預先收集各槽位可用母馬（優先自家未引退 <=21歲，無自家則退回全場未引退 <=21歲）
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
                let dams = &slot_dams[j];
                if dams.is_empty() {
                    // 若該母系暫無母馬，改用該系種公馬的 4 祖輩估算互補血脈數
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
                        best_exp: 0,
                        dam_count: 0,
                    };
                } else {
                    let mut best_g3 = 0usize;
                    let mut best_exp = i32::MIN;
                    for &dam in dams {
                        if let Some(ev) = evaluate_pair_full(snap, sire.row, dam) {
                            if ev.gen3_parent_count > best_g3
                                || (ev.gen3_parent_count == best_g3 && ev.explosion > best_exp)
                            {
                                best_g3 = ev.gen3_parent_count;
                                best_exp = ev.explosion;
                            }
                        }
                    }
                    mat[i][j] = PairCellScore {
                        best_gen3: best_g3,
                        best_exp: if best_exp == i32::MIN { 0 } else { best_exp },
                        dam_count: dams.len(),
                    };
                }
            }
        }
        mat
    }

    /// 計算各槽位目前代表父母親系統遮罩（2 bit），用來檢查下一代能否延續 8/8 全 8 血活
    fn slot_parent_pair_masks(&self, snap: &Wp8Snapshot) -> [u8; 8] {
        let mut masks = [0u8; 8];
        let slot_of_line = |line_id: u32| -> Option<usize> {
            self.parent_lines.iter().position(|&l| l == Some(line_id))
        };

        for i in 0..8 {
            let mut m = 1u8 << i;
            if let Some(sr) = self.current_sires[i].as_ref() {
                if let Some(res) = self.resolve_sire(snap, sr) {
                    if let Some(mb) = res.row.mother_blood_num {
                        if let Some(mr) = snap.root_parent_of_blood(mb) {
                            if let Some(slot_idx) = slot_of_line(mr) {
                                m |= 1u8 << slot_idx;
                            }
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
                && c.current_sires == self.current_sires
        });
        if !valid {
            let mat = self.build_compat_matrix(snap);
            let pair_masks = self.slot_parent_pair_masks(snap);
            self.step3_cache = Some(Step3Cache {
                sync_gen: self.sync_gen,
                parent_lines: self.parent_lines,
                current_sires: self.current_sires.clone(),
                mat,
                pair_masks,
            });
        }
        let c = self.step3_cache.as_ref().unwrap();
        (c.mat, c.pair_masks)
    }

    /// 檢查依 `pairing` 配對產出的下一代 8 系，是否仍存在一組可全數達成 8 血活的配對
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

    /// 窮舉所有錯位排列，求解最接近 8 血活（並優先滿足下一代可延續 8 血活）的最佳配對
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
                if full8 + rem < b.0 {
                    return;
                }
                if full8 + rem == b.0 && sum_g3 + rem * 8 < b.1 {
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
        let mut diffs = Vec::new();
        for i in 0..8 {
            if i != edited_slot && perm[i] != self.pairing[i] {
                diffs.push((i, self.pairing[i], perm[i]));
            }
        }
        self.suggestion = Some(PairingSuggestion {
            pairing: perm,
            full8_count: full8,
            next_gen_all_8: next_ok,
            diffs,
        });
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
        let screen_size = ctx.screen_rect().size();
        let default_w = 1180.0_f32.min((screen_size.x - 40.0).max(860.0));
        let default_h = (screen_size.y * 0.85).max(680.0).min(screen_size.y);

        let resp = egui::Window::new(
            egui::RichText::new("WP8 2018 八系循環規劃盤")
                .size(17.5)
                .strong(),
        )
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
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(16.5));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(15.5));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(14.0));
            let Some(snap) = snap_opt else {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 200, 90),
                    "尚未讀取遊戲記憶體，請先於主看馬器點擊「讀取記憶體」或按 Alt+H。",
                );
                return;
            };

            // 頂部步驟導覽列
            let lines_ok = self.all_lines_valid();
            let sires_ok = lines_ok && self.all_sires_resolved(snap);
            let pairing_ok = sires_ok && self.pairing_is_bijection();

            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.step == CycleStep::Step1Lines, "1. 選8親系統")
                    .clicked()
                {
                    self.step = CycleStep::Step1Lines;
                    self.save_state();
                }
                ui.label("→");
                if ui
                    .add_enabled(
                        lines_ok,
                        egui::SelectableLabel::new(
                            self.step == CycleStep::Step2Sires,
                            "2. 選8系公馬",
                        ),
                    )
                    .clicked()
                {
                    self.step = CycleStep::Step2Sires;
                    self.save_state();
                }
                ui.label("→");
                if ui
                    .add_enabled(
                        sires_ok,
                        egui::SelectableLabel::new(
                            self.step == CycleStep::Step3Pairing,
                            "3. 8血活自動配對",
                        ),
                    )
                    .clicked()
                {
                    self.step = CycleStep::Step3Pairing;
                    self.save_state();
                }
                ui.label("→");
                if ui
                    .add_enabled(
                        pairing_ok,
                        egui::SelectableLabel::new(
                            self.step == CycleStep::Step4Work,
                            "4~6. 母馬排行 / DM子代 / 升格下代",
                        ),
                    )
                    .clicked()
                {
                    self.step = CycleStep::Step4Work;
                    self.save_state();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("重設循環")
                        .on_hover_text("清除目前 8 系設定並回到步驟 1")
                        .clicked()
                    {
                        self.step3_cache = None;
                        self.step = CycleStep::Step1Lines;
                        self.parent_lines = [None; 8];
                        self.current_sires = std::array::from_fn(|_| None);
                        self.next_sires = std::array::from_fn(|_| None);
                        self.pairing = [1, 0, 3, 2, 5, 4, 7, 6];
                        self.suggestion = None;
                        self.notice = "已重設 8 系循環設定".to_string();
                        self.save_state();
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{}年{}月{}週",
                            snap.year, snap.month, snap.week
                        ))
                        .size(12.5)
                        .color(egui::Color32::GRAY),
                    );
                });
            });

            if !self.notice.is_empty() {
                ui.label(
                    egui::RichText::new(&self.notice)
                        .size(13.0)
                        .color(egui::Color32::from_rgb(130, 225, 160)),
                );
            }
            ui.separator();

            match self.step {
                CycleStep::Step1Lines => self.show_step1_lines(ui, snap),
                CycleStep::Step2Sires => self.show_step2_sires(ui, snap),
                CycleStep::Step3Pairing => self.show_step3_pairing(ui, snap),
                CycleStep::Step4Work => self.show_step4_to_6(ui, snap),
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

    fn pairing_is_bijection(&self) -> bool {
        let mut seen = [false; 8];
        for i in 0..8 {
            let p = self.pairing[i];
            if p >= 8 || p == i || seen[p] {
                return false;
            }
            seen[p] = true;
        }
        true
    }

    // ========================================================================
    // 步驟 1：選擇 8 個親系統
    // ========================================================================
    fn show_step1_lines(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        let all_parents = snap.parent_family_lines();

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 1：請選擇循環使用的 8 個不重複親系統（A～H）")
                    .size(14.5)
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
                            .size(14.0)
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
                                let used_elsewhere = self
                                    .parent_lines
                                    .iter()
                                    .enumerate()
                                    .any(|(idx, &v)| idx != i && v == Some(*lid));
                                let text = if used_elsewhere {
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

    // ========================================================================
    // 步驟 2：選擇每系公馬（預設已選出 8 匹，可微調；支援預備種公馬）
    // ========================================================================
    fn show_step2_sires(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("步驟 2：確認或調整各系第一代種公馬")
                    .size(14.5)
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
                            let line_name = snap.parent_line_display_name(line_id);
                            ui.label(
                                egui::RichText::new(SLOT_LABELS[i])
                                    .size(14.0)
                                    .color(egui::Color32::from_rgb(120, 205, 255))
                                    .strong(),
                            );
                            ui.label(&line_name);

                            let cur_resolved = self.current_sires[i]
                                .as_ref()
                                .and_then(|sr| self.resolve_sire(snap, sr));

                            // 候選公馬：同親系統未引退種公馬（自家優先）＋若目前為預備種公馬保留於清單頂端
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
                                .width(310.0)
                                .selected_text(sel_label)
                                .show_ui(ui, |ui| {
                                    for (cand, is_prosp) in &cands {
                                        let farm_txt = farm_label_zh(cand.abl.bokuzyou);
                                        let area_txt = area_label_zh(cand.area);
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
                                            area_txt,
                                            farm_txt,
                                            cand.abl.speed,
                                            cand.abl.stamina
                                        );
                                        let is_selected = cur_resolved.as_ref().is_some_and(|r| {
                                            r.row.category == cand.category && r.row.id == cand.id
                                        });
                                        if ui.selectable_label(is_selected, lbl).clicked() {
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

    // ========================================================================
    // 步驟 3：8 血活自動配對 ＋ 手動異動與連動建議
    // ========================================================================
    fn show_step3_pairing(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        let (mat, pair_masks) = self.get_step3_data(snap);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(
                    "步驟 3：8 系配對規劃（手動修改任一系，系統即時建議其他系連動調整）",
                )
                .size(14.5)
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

        // 統計每個母系被分配幾次（抓重複配對）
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
                    let s_line_name = self.parent_lines[i]
                        .map(|id| snap.parent_line_display_name(id))
                        .unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!("{} ({})", SLOT_LABELS[i], s_line_name))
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
                        .width(230.0)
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
                    let g3_col = if cell.best_gen3 == 8 {
                        egui::Color32::from_rgb(90, 235, 130)
                    } else if cell.best_gen3 >= 7 {
                        egui::Color32::from_rgb(255, 215, 95)
                    } else {
                        egui::Color32::from_rgb(255, 120, 110)
                    };
                    ui.colored_label(
                        g3_col,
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

        // 連動異動建議框
        if let Some(sug) = self.suggestion.clone() {
            ui.add_space(6.0);
            egui::Frame::group(ui.style())
                .fill(egui::Color32::from_rgba_unmultiplied(45, 52, 26, 175))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "★ 連動調整建議：套用後當代 {}/8 系達 8 血活｜下代 8 血活延續：{}",
                                sug.full8_count,
                                if sug.next_gen_all_8 {
                                    "可全數維持 8/8"
                                } else {
                                    "部分需過渡調整"
                                }
                            ))
                            .color(egui::Color32::from_rgb(255, 230, 125))
                            .strong(),
                        );

                        let btn_apply = egui::Button::new(
                            egui::RichText::new("一鍵套用建議調整")
                                .color(egui::Color32::WHITE)
                                .strong(),
                        )
                        .fill(egui::Color32::from_rgb(30, 120, 175));
                        if ui.add(btn_apply).clicked() {
                            self.pairing = sug.pairing;
                            self.suggestion = None;
                            self.notice = "已套用連動調整建議".to_string();
                            self.save_state();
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
        }

        ui.separator();
        let is_bij = self.pairing_is_bijection();
        let cur_full8 = (0..8)
            .filter(|&i| mat[i][self.pairing[i]].best_gen3 == 8)
            .count();
        let cur_next_ok = is_bij && Self::check_next_gen_all_8(&pair_masks, &self.pairing);

        ui.horizontal_wrapped(|ui| {
            let btn = egui::Button::new(
                egui::RichText::new(
                    "確定 8 系配對 → 進入步驟 4～6（母馬排行 / DM子代 / 升格下代）",
                )
                .color(egui::Color32::WHITE)
                .strong(),
            )
            .fill(egui::Color32::from_rgb(28, 125, 65));
            if ui.add_enabled(is_bij, btn).clicked() {
                self.suggestion = None;
                self.step = CycleStep::Step4Work;
                self.selected_dam_id = None;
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
                    .size(12.5)
                    .color(egui::Color32::LIGHT_GRAY),
                );
            }
        });
    }

    // ========================================================================
    // 步驟 4、5、6：每系 20 匹母馬排行 / DM 子代 / 設定下代公馬與全部升格
    // ========================================================================
    fn show_step4_to_6(&mut self, ui: &mut egui::Ui, snap: &Wp8Snapshot) {
        let next_ready_count = self
            .next_sires
            .iter()
            .filter(|opt| {
                opt.as_ref()
                    .and_then(|sr| self.resolve_sire(snap, sr))
                    .is_some()
            })
            .count();

        // 頂部：8 系槽位切換列 ＋ 全部升格按鈕
        ui.horizontal_wrapped(|ui| {
            for i in 0..8 {
                let target = self.pairing[i];
                let has_next = self.next_sires[i]
                    .as_ref()
                    .and_then(|sr| self.resolve_sire(snap, sr))
                    .is_some();
                let sire_alert = self.current_sires[i]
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
                    sire_alert,
                    SLOT_LABELS[i],
                    SLOT_LABELS[target],
                    if has_next { "✅" } else { "⬜" }
                );
                if ui.selectable_label(self.active_slot == i, lbl).clicked() {
                    self.active_slot = i;
                    self.selected_dam_id = None;
                    self.save_state();
                }
            }

            ui.separator();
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
                .on_hover_text("將 8 匹已指定的下一代公馬升格成第一代公馬並回到步驟 2（未退役馬會以預備種公馬模擬，退役重讀後自動轉正）")
                .clicked()
            {
                self.current_sires = self.next_sires.clone();
                self.next_sires = std::array::from_fn(|_| None);
                self.suggestion = None;
                self.selected_dam_id = None;
                self.step = CycleStep::Step2Sires;
                self.sync_with_snapshot(snap);
                self.notice = "已完成 8 系升格！請於步驟 2 確認新第一代公馬後進入步驟 3 自動配對".to_string();
                self.save_state();
                return;
            }
        });

        ui.separator();

        let slot = self.active_slot;
        let target_slot = self.pairing[slot];
        let Some(sire_line_id) = self.parent_lines[slot] else {
            return;
        };
        let Some(dam_line_id) = self.parent_lines[target_slot] else {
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

        // 區塊 A：本系公馬摘要列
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
                .size(13.5)
                .color(egui::Color32::from_rgb(255, 225, 130))
                .strong(),
            );
            if let Some((col, txt)) = Self::sire_age_badge(sire.age) {
                ui.colored_label(col, format!("{}歲 {}", sire.age, txt));
            } else {
                ui.label(format!("{}歲", sire.age));
            }
        });

        // --------------------------------------------------------------------
        // 區塊 B（步驟 4）：20 匹可配種母馬排行（依爆發力排序）
        // --------------------------------------------------------------------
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

        let mut dam_ranked: Vec<(&HorseRow, PairEval)> = snap
            .dam_horses
            .iter()
            .filter(|d| {
                if d.root_parent_line_id != Some(dam_line_id) {
                    return false;
                }
                if self.dam_only_player && !is_player_farm(d.abl.bokuzyou) {
                    return false;
                }
                if self.dam_hide_retired && (d.is_retired || d.age >= 22) {
                    return false;
                }
                if self.dam_same_area_only && d.area != sire.area {
                    return false;
                }
                true
            })
            .filter_map(|d| evaluate_pair_full(snap, sire, d).map(|ev| (d, ev)))
            .collect();

        dam_ranked.sort_by(|a, b| {
            b.1.overall_grade
                .cmp(&a.1.overall_grade)
                .then_with(|| b.1.explosion.cmp(&a.1.explosion))
                .then_with(|| a.1.risk.cmp(&b.1.risk))
                .then_with(|| b.1.gen3_parent_count.cmp(&a.1.gen3_parent_count))
                .then_with(|| b.1.overall_score.cmp(&a.1.overall_score))
        });

        let mut selected_dam_eval: Option<(&HorseRow, PairEval)> = None;

        let dam_table_h = (ui.available_height() - 320.0).max(220.0);
        egui::ScrollArea::both()
            .id_source("wp8_cycle_step4_dams_scroll")
            .auto_shrink([false, false])
            .min_scrolled_height(dam_table_h)
            .max_height(dam_table_h)
            .show(ui, |ui| {
                egui::Grid::new("wp8_cycle_step4_dams_grid")
                    .striped(true)
                    .spacing([10.0, 3.0])
                    .show(ui, |ui| {
                        for hdr in [
                            "#",
                            "母馬名",
                            "評價",
                            "爆發力",
                            "血活",
                            "危險",
                            "年齡／神之手・最後生育",
                            "地區・所在牧場",
                            "狀態",
                            "SP/ST",
                            "成立理論摘要",
                        ] {
                            ui.label(egui::RichText::new(hdr).strong());
                        }
                        ui.end_row();

                        for (rank, (dam, ev)) in dam_ranked.iter().take(20).enumerate() {
                            let is_sel = self.selected_dam_id == Some(dam.id);
                            if is_sel {
                                selected_dam_eval = Some((dam, ev.clone()));
                            }
                            ui.label(format!("{}", rank + 1));
                            if ui.selectable_label(is_sel, &dam.name).clicked() {
                                self.selected_dam_id = Some(dam.id);
                                selected_dam_eval = Some((dam, ev.clone()));
                            }

                            let (gr, gg, gb) = ev.overall_grade.color_rgb();
                            ui.colored_label(
                                egui::Color32::from_rgb(gr, gg, gb),
                                egui::RichText::new(ev.overall_grade.label()).strong(),
                            )
                            .on_hover_text(format!("綜合評分：{}", ev.overall_score));

                            let exp_col = if ev.explosion >= 30 {
                                egui::Color32::from_rgb(255, 115, 115)
                            } else if ev.explosion >= 20 {
                                egui::Color32::from_rgb(90, 235, 130)
                            } else if ev.explosion >= 12 {
                                egui::Color32::from_rgb(255, 215, 95)
                            } else {
                                egui::Color32::LIGHT_GRAY
                            };
                            ui.colored_label(
                                exp_col,
                                egui::RichText::new(format!("{}", ev.explosion)).strong(),
                            );

                            let g3_col = if ev.gen3_parent_count == 8 {
                                egui::Color32::from_rgb(90, 235, 130)
                            } else {
                                egui::Color32::from_rgb(255, 185, 90)
                            };
                            ui.colored_label(g3_col, format!("{}/8", ev.gen3_parent_count));

                            let risk_col = if ev.risk == 0 {
                                egui::Color32::from_rgb(100, 225, 140)
                            } else if ev.risk <= 2 {
                                egui::Color32::from_rgb(255, 215, 95)
                            } else {
                                egui::Color32::from_rgb(255, 110, 110)
                            };
                            ui.colored_label(risk_col, format!("{}", ev.risk));

                            if let Some((col, txt)) = Self::dam_age_badge(dam.age) {
                                ui.colored_label(col, format!("{}歲 {}", dam.age, txt));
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

                            ui.label(&dam.extra_note);
                            ui.label(format!("{}/{}", dam.abl.speed, dam.abl.stamina));
                            ui.label(&ev.summary);
                            ui.end_row();
                        }
                    });
            });

        if let Some((dam, ev)) = selected_dam_eval {
            let detail_txt = ev
                .items
                .iter()
                .map(|it| {
                    if it.points > 0 {
                        format!("{}+{}", it.name, it.points)
                    } else {
                        format!("{}(危+{})", it.name, it.risk)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ｜ ");
            ui.label(
                egui::RichText::new(format!(
                    "選中明細【{} × {}】{}",
                    sire.name, dam.name, detail_txt
                ))
                .size(12.5)
                .color(egui::Color32::from_rgb(200, 230, 255)),
            );
        }

        ui.separator();

        // --------------------------------------------------------------------
        // 區塊 C（步驟 5）：本系公馬 × 目標母系 所生之 Dream Match 冠軍子代（公馬與母馬）
        // --------------------------------------------------------------------
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(
                    "步驟 5：本組配對子代中具 Dream Match 冠軍資格（未來可觸發 DM 配合 +3）",
                )
                .color(egui::Color32::from_rgb(255, 195, 120))
                .strong(),
            );
            ui.checkbox(&mut self.dm_strict_maternal_line, "僅限對應母系所生");
        });

        if let Some(sire_bn) = sire.blood_num {
            let mut seen_dm = HashSet::new();
            let mut dm_children: Vec<&HorseRow> = snap
                .sire_horses
                .iter()
                .chain(snap.dam_horses.iter())
                .chain(snap.race_horses.iter())
                .filter(|h| {
                    if !h.is_dmatch_winner || h.father_blood_num != Some(sire_bn) {
                        return false;
                    }
                    if self.dm_strict_maternal_line {
                        let m_root = h
                            .mother_blood_num
                            .and_then(|mb| snap.root_parent_of_blood(mb));
                        if m_root != Some(dam_line_id) {
                            return false;
                        }
                    }
                    seen_dm.insert((h.name.as_str(), h.gender_zh, h.mother_blood_num))
                })
                .collect();

            dm_children.sort_by(|a, b| {
                (a.gender_zh != "牡")
                    .cmp(&(b.gender_zh != "牡"))
                    .then_with(|| b.abl.speed.cmp(&a.abl.speed))
            });

            if dm_children.is_empty() {
                ui.label(
                    egui::RichText::new("目前查無符合條件之 Dream Match 冠軍子代。")
                        .size(12.5)
                        .color(egui::Color32::GRAY),
                );
            } else {
                let mut set_next_from_dm: Option<SireRef> = None;
                egui::ScrollArea::both()
                    .id_source("wp8_cycle_step5_dm_scroll")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        egui::Grid::new("wp8_cycle_step5_dm_grid")
                            .striped(true)
                            .spacing([10.0, 3.0])
                            .show(ui, |ui| {
                                for hdr in [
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

                                for &ch in &dm_children {
                                    let cat_zh = match ch.category {
                                        HorseCategory::Race => {
                                            if ch.is_retired {
                                                "退役"
                                            } else {
                                                "現役"
                                            }
                                        }
                                        HorseCategory::Sire => "種公馬",
                                        HorseCategory::Dam => "繁殖母馬",
                                        HorseCategory::Child => "幼駒",
                                    };
                                    ui.colored_label(
                                        if ch.gender_zh == "牡" {
                                            egui::Color32::from_rgb(120, 200, 255)
                                        } else {
                                            egui::Color32::from_rgb(255, 160, 195)
                                        },
                                        ch.gender_zh,
                                    );
                                    ui.label(format!("🏆 {}", ch.name));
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

                                    if ch.gender_zh == "牡" {
                                        if ui.small_button("設為下代公馬").clicked() {
                                            set_next_from_dm = Some(SireRef::from_row(ch));
                                        }
                                    } else {
                                        ui.label("-");
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                if let Some(sr) = set_next_from_dm {
                    self.notice =
                        format!("已將「{}」設為 {} 系下一代公馬", sr.name, SLOT_LABELS[slot]);
                    self.next_sires[slot] = Some(sr);
                    self.save_state();
                }
            }
        } else {
            ui.label(
                egui::RichText::new("（此槽位目前為未退役之預備種公馬，尚未產生子代）")
                    .size(12.5)
                    .color(egui::Color32::GRAY),
            );
        }

        ui.separator();

        // --------------------------------------------------------------------
        // 區塊 D（步驟 6）：設定本系下一代公馬（允許指定現役／幼駒作為預備種公馬）
        // --------------------------------------------------------------------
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
                if h.gender_zh != "牡" || h.is_retired {
                    return false;
                }
                if h.root_parent_line_id != Some(sire_line_id) {
                    return false;
                }
                // 排除目前第一代公馬本人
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
                if self.next_only_direct_offspring && !is_direct {
                    return false;
                }
                true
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
            Some(res) => {
                let st = if res.is_prospective {
                    "預備"
                } else {
                    "正式"
                };
                format!(
                    "[{}] {} ({}歲・SP{} ST{})",
                    st, res.row.name, res.row.age, res.row.abl.speed, res.row.abl.stamina
                )
            }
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
                        let dir_tag = if is_direct { "★直系 " } else { "" };
                        let dm_tag = if cand.is_dmatch_winner { "🏆DM " } else { "" };
                        let lbl = format!(
                            "{}{}[{}] {} ({}歲 | SP{} ST{} 副{} | 母:{})",
                            dir_tag,
                            dm_tag,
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
            self.save_state();
        }

        // 底部一覽 8 系下代接班進度
        let summary_parts: Vec<String> = (0..8)
            .map(|i| {
                let name = self.next_sires[i]
                    .as_ref()
                    .map(|sr| sr.name.as_str())
                    .unwrap_or("未定");
                format!("{}:{}", SLOT_LABELS[i], name)
            })
            .collect();
        ui.label(
            egui::RichText::new(format!("下代接班總覽｜{}", summary_parts.join(" ｜ ")))
                .size(12.0)
                .color(egui::Color32::GRAY),
        );
    }
}
