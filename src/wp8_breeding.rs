use crate::wp8_data::{HorseCategory, HorseRow, NULL_BLOOD_NUM, NULL_FAMILY_LINE_NUM, Wp8Snapshot, format_factors_zh};
use ini::Ini;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

const BREEDING_FLAGS_FILE: &str = "breeding_flags.ini";

#[derive(Default)]
struct SpecialFlagStore {
    assume_player_extreme: bool,
    extreme_trained: HashSet<u32>,
    shunran_sires: HashMap<u32, bool>, // blood_num -> true=事件完成(+10), false=未完成(+8)
    shunrai_dams: HashMap<u32, bool>,  // blood_num -> true=事件完成(+10), false=未完成(+8)
}

impl SpecialFlagStore {
    fn load() -> Self {
        let mut store = Self::default();
        let Ok(conf) = Ini::load_from_file(BREEDING_FLAGS_FILE) else {
            return store;
        };
        if let Some(sec) = conf.section(Some("SETTING")) {
            store.assume_player_extreme = sec.get("assumePlayerExtreme").unwrap_or("0") == "1";
        }
        if let Some(sec) = conf.section(Some("EXTREME")) {
            if let Some(raw) = sec.get("list") {
                for tok in raw.split(',') {
                    if let Ok(bn) = tok.trim().parse::<u32>() {
                        store.extreme_trained.insert(bn);
                    }
                }
            }
        }
        let parse_pair_map = |raw: &str, out: &mut HashMap<u32, bool>| {
            for tok in raw.split(',') {
                let mut it = tok.trim().split(':');
                if let (Some(a), Some(b)) = (it.next(), it.next()) {
                    if let Ok(bn) = a.trim().parse::<u32>() {
                        out.insert(bn, b.trim() == "1");
                    }
                }
            }
        };
        if let Some(sec) = conf.section(Some("SHUNRAN")) {
            if let Some(raw) = sec.get("list") {
                parse_pair_map(raw, &mut store.shunran_sires);
            }
        }
        if let Some(sec) = conf.section(Some("SHUNRAI")) {
            if let Some(raw) = sec.get("list") {
                parse_pair_map(raw, &mut store.shunrai_dams);
            }
        }
        store
    }

    fn save(&self) {
        let mut conf = Ini::new();
        conf.with_section(Some("SETTING"))
            .set("assumePlayerExtreme", if self.assume_player_extreme { "1" } else { "0" });

        let mut ext_ids: Vec<u32> = self.extreme_trained.iter().copied().collect();
        ext_ids.sort_unstable();
        let ext_str = ext_ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        conf.with_section(Some("EXTREME")).set("list", ext_str);

        let encode_map = |m: &HashMap<u32, bool>| -> String {
            let mut pairs: Vec<(u32, bool)> = m.iter().map(|(&k, &v)| (k, v)).collect();
            pairs.sort_unstable_by_key(|p| p.0);
            pairs
                .iter()
                .map(|(k, v)| format!("{}:{}", k, if *v { 1 } else { 0 }))
                .collect::<Vec<_>>()
                .join(",")
        };
        conf.with_section(Some("SHUNRAN"))
            .set("list", encode_map(&self.shunran_sires));
        conf.with_section(Some("SHUNRAI")).set("list", encode_map(&self.shunrai_dams));

        let _ = conf.write_to_file(BREEDING_FLAGS_FILE);
    }
}

fn flag_store() -> &'static Mutex<SpecialFlagStore> {
    static STORE: OnceLock<Mutex<SpecialFlagStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(SpecialFlagStore::load()))
}

pub fn get_assume_player_extreme() -> bool {
    flag_store().lock().map(|s| s.assume_player_extreme).unwrap_or(false)
}

pub fn set_assume_player_extreme(val: bool) {
    if let Ok(mut s) = flag_store().lock() {
        s.assume_player_extreme = val;
        s.save();
    }
}

pub fn is_marked_extreme(blood_num: u32) -> bool {
    flag_store()
        .lock()
        .map(|s| s.extreme_trained.contains(&blood_num))
        .unwrap_or(false)
}

pub fn toggle_marked_extreme(blood_num: u32) -> bool {
    if let Ok(mut s) = flag_store().lock() {
        let now_on = if s.extreme_trained.contains(&blood_num) {
            s.extreme_trained.remove(&blood_num);
            false
        } else {
            s.extreme_trained.insert(blood_num);
            true
        };
        s.save();
        return now_on;
    }
    false
}

pub fn get_shunran_state(blood_num: u32) -> Option<bool> {
    flag_store()
        .lock()
        .ok()
        .and_then(|s| s.shunran_sires.get(&blood_num).copied())
}

pub fn cycle_shunran_state(blood_num: u32) -> Option<bool> {
    if let Ok(mut s) = flag_store().lock() {
        let next = match s.shunran_sires.get(&blood_num).copied() {
            None => {
                s.shunran_sires.insert(blood_num, false);
                Some(false)
            }
            Some(false) => {
                s.shunran_sires.insert(blood_num, true);
                Some(true)
            }
            Some(true) => {
                s.shunran_sires.remove(&blood_num);
                None
            }
        };
        s.save();
        return next;
    }
    None
}

pub fn get_shunrai_state(blood_num: u32) -> Option<bool> {
    flag_store().lock().ok().and_then(|s| s.shunrai_dams.get(&blood_num).copied())
}

pub fn cycle_shunrai_state(blood_num: u32) -> Option<bool> {
    if let Ok(mut s) = flag_store().lock() {
        let next = match s.shunrai_dams.get(&blood_num).copied() {
            None => {
                s.shunrai_dams.insert(blood_num, false);
                Some(false)
            }
            Some(false) => {
                s.shunrai_dams.insert(blood_num, true);
                Some(true)
            }
            Some(true) => {
                s.shunrai_dams.remove(&blood_num);
                None
            }
        };
        s.save();
        return next;
    }
    None
}

/// 比對兩匹同類型馬的原始記憶體字組（供定位 2018 極限調教 / 春嵐 / 春雷 未知位元）
pub fn diff_horse_raw_bits(a: &HorseRow, b: &HorseRow) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "=== 記憶體位元差異：A={} (bn={:?}) vs B={} (bn={:?}) ===",
        a.name, a.blood_num, b.name, b.blood_num
    ));
    let rec_len = a.raw_rec_words.len().min(b.raw_rec_words.len());
    for i in 0..rec_len {
        let va = a.raw_rec_words[i];
        let vb = b.raw_rec_words[i];
        if va != vb {
            lines.push(format!(
                "REC w{:02} (+0x{:02X}): A=0x{:08X} B=0x{:08X} XOR=0x{:08X}",
                i,
                i * 4,
                va,
                vb,
                va ^ vb
            ));
        }
    }
    for i in 0..7 {
        let va = a.abl.raw_words[i];
        let vb = b.abl.raw_words[i];
        if va != vb {
            lines.push(format!(
                "ABL w{:02} (+0x{:02X}): A=0x{:08X} B=0x{:08X} XOR=0x{:08X}",
                i,
                i * 4,
                va,
                vb,
                va ^ vb
            ));
        }
    }
    lines.join("\n")
}

#[derive(Clone)]
pub struct BreedingItem {
    pub name: String,
    pub points: i32,
    pub risk: i32,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum OverallGrade {
    D,
    C,
    B,
    A,
    S,
}

impl OverallGrade {
    pub fn from_score(score: i32) -> Self {
        if score >= 305 {
            Self::S
        } else if score >= 275 {
            Self::A
        } else if score >= 245 {
            Self::B
        } else if score >= 215 {
            Self::C
        } else {
            Self::D
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }

    pub fn color_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::S => (255, 115, 115), // 亮紅
            Self::A => (90, 235, 130),  // 亮綠
            Self::B => (255, 215, 95),  // 金黃
            Self::C => (135, 210, 255), // 淺藍
            Self::D => (170, 170, 175), // 灰
        }
    }
}

#[derive(Clone)]
pub struct PairEval {
    pub overall_score: i32,
    pub overall_grade: OverallGrade,
    pub explosion: i32,
    pub risk: i32,
    pub is_outbreed: bool,
    pub gen3_parent_count: usize, // 3代前8頭含幾種不同親系統（8 = 完整 8 血活）
    pub summary: String,
    pub items: Vec<BreedingItem>,
    pub inbreeds: Vec<String>,
}

#[derive(Clone)]
pub struct BreedingResult {
    pub partner_id: u32,
    pub partner_name: String,
    pub partner_age: u32,
    pub partner_sp: u32,
    pub partner_st: u32,
    pub partner_sub_total: u32,
    pub partner_area: usize,
    pub partner_is_player: bool,
    pub partner_is_retired: bool,
    pub partner_line_name: String,
    pub partner_mare_line: String,
    pub partner_mare_rank: u8,
    pub partner_hyaku_rank: u32,
    pub partner_is_dmatch: bool,
    pub partner_is_triple_crown: bool,
    pub partner_keiro: &'static str,
    pub partner_breeding_tag: &'static str,
    pub overall_score: i32,
    pub overall_grade: OverallGrade,
    pub explosion: i32,
    pub risk: i32,
    pub is_outbreed: bool,
    pub summary: String,
    pub items: Vec<BreedingItem>,
    pub inbreeds: Vec<String>,
}

// 4 代血統二元樹（1-indexed：2=父, 3=母, 2*i=該馬之父, 2*i+1=該馬之母）
const SIRE_INDICES: [usize; 15] = [2, 4, 5, 8, 9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23];
const DAM_INDICES: [usize; 15] = [3, 6, 7, 12, 13, 14, 15, 24, 25, 26, 27, 28, 29, 30, 31];
const SIRE_MALE_INDICES: [usize; 8] = [2, 4, 8, 10, 16, 18, 20, 22];
const DAM_MALE_INDICES: [usize; 7] = [6, 12, 14, 24, 26, 28, 30];

#[derive(Clone, Copy)]
struct PedNode {
    blood_num: u32,
    sub_line: u32,
    parent_line: u32,
    attr: u32,
    factor_left: u32,
    factor_right: u32,
}

impl Default for PedNode {
    fn default() -> Self {
        Self {
            blood_num: NULL_BLOOD_NUM,
            sub_line: NULL_FAMILY_LINE_NUM,
            parent_line: NULL_FAMILY_LINE_NUM,
            attr: 0,
            factor_left: 9,
            factor_right: 9,
        }
    }
}

impl PedNode {
    /// 僅計算能力系因子（0=速, 1=耐, 2=力, 3=瞬, 4=根, 5=柔；不含 6=早熟, 7=晚成, 8=氣難）
    fn ability_factor_count(self) -> u32 {
        u32::from(self.factor_left < 6) + u32::from(self.factor_right < 6)
    }

    fn has_any_factor(self) -> bool {
        self.factor_left < 9 || self.factor_right < 9
    }
}

fn build_pedigree_for_rows(snap: &Wp8Snapshot, sire: &HorseRow, dam: &HorseRow) -> Option<[PedNode; 32]> {
    let mut tree = [PedNode::default(); 32];

    let fill_node = |bn: u32| -> PedNode {
        let Some(b) = snap.blood_entry(bn) else {
            return PedNode::default();
        };
        let (parent_line, attr) = snap
            .family_line(b.family_line_num)
            .map(|l| (l.root_parent_num, l.attr))
            .unwrap_or((NULL_FAMILY_LINE_NUM, 0));
        PedNode {
            blood_num: bn,
            sub_line: b.family_line_num,
            parent_line,
            attr,
            factor_left: b.factor_left,
            factor_right: b.factor_right,
        }
    };

    // 父方：若為正式種公馬直接用 blood_num；若為未退役預備種公馬則直接以父母血統展開 4 代樹
    if let Some(sb) = sire.blood_num {
        tree[2] = fill_node(sb);
    } else if sire.father_blood_num.is_some() || sire.mother_blood_num.is_some() {
        let sub_line = sire.sub_line_id.unwrap_or(NULL_FAMILY_LINE_NUM);
        let (parent_line, attr) = snap
            .family_line(sub_line)
            .map(|l| (l.root_parent_num, l.attr))
            .unwrap_or((sire.root_parent_line_id.unwrap_or(NULL_FAMILY_LINE_NUM), 0));
        tree[2] = PedNode {
            blood_num: NULL_BLOOD_NUM,
            sub_line,
            parent_line,
            attr,
            factor_left: 9,
            factor_right: 9,
        };
        if let Some(fb) = sire.father_blood_num {
            tree[4] = fill_node(fb);
        }
        if let Some(mb) = sire.mother_blood_num {
            tree[5] = fill_node(mb);
        }
    } else {
        return None;
    }

    // 母方：若為正式繁殖母馬直接用 blood_num；若為未退役預備母馬（現役／幼駒）則以父母血統展開 4 代樹
    if let Some(db) = dam.blood_num {
        tree[3] = fill_node(db);
    } else if dam.father_blood_num.is_some() || dam.mother_blood_num.is_some() {
        let sub_line = dam.sub_line_id.unwrap_or(NULL_FAMILY_LINE_NUM);
        let (parent_line, attr) = snap
            .family_line(sub_line)
            .map(|l| (l.root_parent_num, l.attr))
            .unwrap_or((dam.root_parent_line_id.unwrap_or(NULL_FAMILY_LINE_NUM), 0));
        tree[3] = PedNode {
            blood_num: NULL_BLOOD_NUM,
            sub_line,
            parent_line,
            attr,
            factor_left: 9,
            factor_right: 9,
        };
        if let Some(fb) = dam.father_blood_num {
            tree[6] = fill_node(fb);
        }
        if let Some(mb) = dam.mother_blood_num {
            tree[7] = fill_node(mb);
        }
    } else {
        return None;
    }

    for i in 2..=15 {
        let bn = tree[i].blood_num;
        if let Some(b) = snap.blood_entry(bn) {
            tree[i * 2] = fill_node(b.father_num);
            tree[i * 2 + 1] = fill_node(b.mother_num);
        }
    }
    Some(tree)
}

fn mark_subtree(covered: &mut [bool; 32], idx: usize) {
    if idx < 32 {
        covered[idx] = true;
        mark_subtree(covered, idx * 2);
        mark_subtree(covered, idx * 2 + 1);
    }
}

fn inbreed_risk(g1: u32, g2: u32) -> i32 {
    match (g1.min(g2), g1.max(g2)) {
        (1, 1) => 10,
        (1, 2) => 9,
        (1, 3) => 8,
        (1, 4) => 7,
        (2, 2) => 6,
        (2, 3) => 5,
        (2, 4) => 3,
        (3, 3) => 3,
        (3, 4) => 2, // 奇跡的血量 (18.75%)
        (4, 4) => 1,
        _ => 1,
    }
}

/// 依近親血量濃度計算基礎爆發力（1×1:+8, 1×2:+6, 2×2:+4, 2×3:+3, 3×3/2×4:+2, 3×4/4×4:+1）
fn inbreed_base_explosion(g1: u32, g2: u32) -> i32 {
    let units = (16u32 >> g1) + (16u32 >> g2);
    (units / 2) as i32
}

pub fn evaluate_pair_full(snap: &Wp8Snapshot, sire: &HorseRow, dam: &HorseRow) -> Option<PairEval> {
    let tree = build_pedigree_for_rows(snap, sire, dam)?;

    let mut items: Vec<BreedingItem> = Vec::new();
    let mut inbreeds: Vec<String> = Vec::new();
    let area = dam.area;

    // ------------------------------------------------------------------------
    // 1. 近親交配（インブリード）爆發力與風險計算
    // ------------------------------------------------------------------------
    let mut s_cov = [false; 32];
    let mut d_cov = [false; 32];
    let mut total_inbreed_points = 0i32;
    let mut total_inbreed_risk = 0i32;
    let mut has_miracle_blood = false;

    for &si in &SIRE_INDICES {
        let bn = tree[si].blood_num;
        if s_cov[si] || bn == NULL_BLOOD_NUM {
            continue;
        }
        let mut matched_gens = Vec::new();
        for &di in &DAM_INDICES {
            if d_cov[di] || tree[di].blood_num != bn {
                continue;
            }
            let g1 = si.ilog2();
            let g2 = di.ilog2();
            total_inbreed_risk += inbreed_risk(g1, g2);
            total_inbreed_points += inbreed_base_explosion(g1, g2);
            if (g1 == 3 && g2 == 4) || (g1 == 4 && g2 == 3) {
                has_miracle_blood = true;
            }
            matched_gens.push((g1, g2));
            mark_subtree(&mut d_cov, di);
        }
        if !matched_gens.is_empty() {
            mark_subtree(&mut s_cov, si);
            let sp_factors = i32::from(tree[si].factor_left == 0) + i32::from(tree[si].factor_right == 0);
            total_inbreed_points += sp_factors * 3;

            let horse_name = snap.resolve_blood_name(bn).unwrap_or_else(|| format!("#{}", bn));
            let f_txt = format_factors_zh(tree[si].factor_left, tree[si].factor_right);
            let gen_str = matched_gens
                .iter()
                .map(|(a, b)| format!("{}×{}", a, b))
                .collect::<Vec<_>>()
                .join(", ");
            if f_txt.is_empty() {
                inbreeds.push(format!("{} ({})", horse_name, gen_str));
            } else {
                inbreeds.push(format!("{} ({}・{})", horse_name, gen_str, f_txt));
            }
        }
    }

    let is_outbreed = inbreeds.is_empty();
    if !is_outbreed {
        items.push(BreedingItem {
            name: if has_miracle_blood && inbreeds.len() == 1 {
                "近親交配(奇跡血量)".to_string()
            } else {
                "近親交配".to_string()
            },
            points: total_inbreed_points,
            risk: total_inbreed_risk,
            detail: format!("{}（活力源化因子減半）", inbreeds.join("、")),
        });
    }

    // ------------------------------------------------------------------------
    // 2. 血脈活性化配合（3 代前 8 格親系統種類：6->+4, 7->+6, 8->+8）
    // ------------------------------------------------------------------------
    let mut gen3_parents = HashSet::new();
    for idx in 8..=15 {
        let p = tree[idx].parent_line;
        if p < NULL_FAMILY_LINE_NUM {
            gen3_parents.insert(p);
        }
    }
    let gen3_parent_cnt = gen3_parents.len();
    if gen3_parent_cnt >= 6 {
        let pts = match gen3_parent_cnt {
            8 => 8,
            7 => 6,
            _ => 4,
        };
        items.push(BreedingItem {
            name: format!("血脈活性化({}本)", gen3_parent_cnt),
            points: pts,
            risk: 0,
            detail: format!("3代前8頭含 {} 種親系統", gen3_parent_cnt),
        });
    }

    // ------------------------------------------------------------------------
    // 3. 活力源化大種牡馬因子 / 名種牡馬因子（雙方皆有>=1，每頭+1，近親折半）
    // ------------------------------------------------------------------------
    let great_s = SIRE_MALE_INDICES
        .iter()
        .filter(|&&i| snap.is_great_sire(tree[i].blood_num))
        .count() as i32;
    let great_d = DAM_MALE_INDICES
        .iter()
        .filter(|&&i| snap.is_great_sire(tree[i].blood_num))
        .count() as i32;
    if great_s > 0 && great_d > 0 {
        let raw = great_s + great_d;
        let pts = if is_outbreed { raw } else { raw / 2 };
        items.push(BreedingItem {
            name: "活力源化大種牡馬".to_string(),
            points: pts,
            risk: 0,
            detail: format!("父系{}＋母系{}頭（共{}）", great_s, great_d, raw),
        });
    }

    let famous_s = SIRE_MALE_INDICES
        .iter()
        .filter(|&&i| snap.is_famous_sire(tree[i].blood_num))
        .count() as i32;
    let famous_d = DAM_MALE_INDICES
        .iter()
        .filter(|&&i| snap.is_famous_sire(tree[i].blood_num))
        .count() as i32;
    if famous_s > 0 && famous_d > 0 {
        let raw = famous_s + famous_d;
        let pts = if is_outbreed { raw } else { raw / 2 };
        items.push(BreedingItem {
            name: "活力源化名種牡馬".to_string(),
            points: pts,
            risk: 0,
            detail: format!("父系{}＋母系{}頭（共{}）", famous_s, famous_d, raw),
        });
    }

    // ------------------------------------------------------------------------
    // 4. 母父◎ / 母父○（母父為大／名種牡馬，僅計能力系因子：2 因子=+4、1 因子=+2）
    // ------------------------------------------------------------------------
    let bms = tree[6];
    let bms_is_founder = snap.is_great_sire(bms.blood_num) || snap.is_famous_sire(bms.blood_num);
    if bms_is_founder {
        match bms.ability_factor_count() {
            2 => items.push(BreedingItem {
                name: "母父◎".to_string(),
                points: 4,
                risk: 0,
                detail: "母父已確立系統且具 2 項能力因子".to_string(),
            }),
            1 => items.push(BreedingItem {
                name: "母父○".to_string(),
                points: 2,
                risk: 0,
                detail: "母父已確立系統且具 1 項能力因子".to_string(),
            }),
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    // 5. ニックス（相性配合：父子系統 vs 母父 / 母母父 / 母母母父 / 母母母母父）
    // ------------------------------------------------------------------------
    let s_line = tree[2].sub_line;
    let dddds_line = snap
        .blood_entry(tree[31].blood_num)
        .and_then(|b| snap.blood_entry(b.father_num))
        .map(|b| b.family_line_num)
        .unwrap_or(NULL_FAMILY_LINE_NUM);

    let n1 = snap.has_nicks(s_line, tree[6].sub_line); // DS
    let n2 = snap.has_nicks(s_line, tree[14].sub_line); // DDS
    let n3 = snap.has_nicks(s_line, tree[30].sub_line); // DDDS
    let n4 = snap.has_nicks(s_line, dddds_line); // DDDDS

    if n1 && n2 && n3 && n4 {
        items.push(BreedingItem {
            name: "四重相性(フォース)".to_string(),
            points: 8,
            risk: 0,
            detail: "母父～母母母母父 4 代連貫相性".to_string(),
        });
    } else if n1 && n2 && n3 {
        items.push(BreedingItem {
            name: "三重相性(トリプル)".to_string(),
            points: 6,
            risk: 0,
            detail: "母父～母母母父 3 代連貫相性".to_string(),
        });
    } else if n1 && n2 {
        items.push(BreedingItem {
            name: "雙重相性(ダブル)".to_string(),
            points: 4,
            risk: 0,
            detail: "母父＋母母父 2 代連貫相性".to_string(),
        });
        if n4 {
            items.push(BreedingItem {
                name: "4次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母母母父相性成立".to_string(),
            });
        }
    } else if n1 {
        items.push(BreedingItem {
            name: "單一相性(シングル)".to_string(),
            points: 2,
            risk: 0,
            detail: "父與母父相性成立".to_string(),
        });
        if n3 {
            items.push(BreedingItem {
                name: "3次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母母父相性成立".to_string(),
            });
        }
        if n4 {
            items.push(BreedingItem {
                name: "4次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母母母父相性成立".to_string(),
            });
        }
    } else {
        if n2 {
            items.push(BreedingItem {
                name: "2次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母父相性成立".to_string(),
            });
        }
        if n3 {
            items.push(BreedingItem {
                name: "3次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母母父相性成立".to_string(),
            });
        }
        if n4 {
            items.push(BreedingItem {
                name: "4次相性".to_string(),
                points: 1,
                risk: 0,
                detail: "父與母母母母父相性成立".to_string(),
            });
        }
    }

    // ------------------------------------------------------------------------
    // 6. ラインブリード（同親系統／同子系統爆發配合）
    // ------------------------------------------------------------------------
    let s_parent = tree[2].parent_line;
    let d_parent = tree[3].parent_line;
    if s_parent < NULL_FAMILY_LINE_NUM && s_parent == d_parent {
        let is_sp = tree[2].attr == 1;
        let gen2_same = [4, 5, 6, 7].iter().filter(|&&i| tree[i].parent_line == s_parent).count();
        let reduced = i32::from(gen3_parent_cnt >= 5);

        if gen2_same == 4 {
            items.push(BreedingItem {
                name: if is_sp {
                    "親系統4本爆發SP型".to_string()
                } else {
                    "親系統4本爆發型".to_string()
                },
                points: if is_sp { 13 } else { 11 },
                risk: (4 - reduced).max(1),
                detail: "2代前4頭皆為同一親系統".to_string(),
            });
        } else if gen2_same == 3 {
            items.push(BreedingItem {
                name: if is_sp {
                    "親系統3本爆發SP型".to_string()
                } else {
                    "親系統3本爆發型".to_string()
                },
                points: if is_sp { 9 } else { 7 },
                risk: (3 - reduced).max(1),
                detail: "2代前3頭為同一親系統".to_string(),
            });
        } else if tree[2].sub_line < NULL_FAMILY_LINE_NUM && tree[2].sub_line == tree[3].sub_line {
            items.push(BreedingItem {
                name: if is_sp {
                    "子系統LB(SP型)".to_string()
                } else {
                    "子系統LB".to_string()
                },
                points: if is_sp { 5 } else { 3 },
                risk: (2 - reduced).max(0),
                detail: "父母同屬一個子系統".to_string(),
            });
        } else {
            items.push(BreedingItem {
                name: if is_sp {
                    "親系統LB(SP型)".to_string()
                } else {
                    "親系統LB".to_string()
                },
                points: if is_sp { 3 } else { 2 },
                risk: (1 - reduced).max(0),
                detail: "父母同屬一個親系統".to_string(),
            });
        }
    }

    // ------------------------------------------------------------------------
    // 7. メールライン活性配合 / ボトムライン活性配合（流行 × 零細）
    // ------------------------------------------------------------------------
    let is_minor = |idx: usize| -> bool { snap.family_line(tree[idx].sub_line).is_some_and(|l| l.is_minor(area)) };
    let is_pop = |idx: usize| -> bool { snap.family_line(tree[idx].sub_line).is_some_and(|l| l.is_popular(area)) };
    let is_pop_or_factor = |idx: usize| -> bool { is_pop(idx) || tree[idx].has_any_factor() };

    if is_minor(3) && is_pop_or_factor(2) && is_pop_or_factor(4) && is_pop_or_factor(8) {
        let dam_all_minor = [3, 6, 7, 12, 13, 14, 15].iter().all(|&i| is_minor(i));
        let sire_all_pop = [2, 4, 5, 8, 9, 10, 11].iter().all(|&i| is_pop(i));
        let (lv, pts) = if dam_all_minor && sire_all_pop {
            (3, 10)
        } else if dam_all_minor {
            (2, 6)
        } else {
            (1, 3)
        };
        items.push(BreedingItem {
            name: format!("父系活性Lv{}", lv),
            points: pts,
            risk: 0,
            detail: "父系流行(或因子) × 母系零細".to_string(),
        });
    } else if is_minor(2) && is_pop_or_factor(3) && is_pop_or_factor(7) && is_pop_or_factor(15) {
        let sire_all_minor = [2, 4, 5, 8, 9, 10, 11].iter().all(|&i| is_minor(i));
        let dam_all_pop = [3, 6, 7, 12, 13, 14, 15].iter().all(|&i| is_pop(i));
        let (lv, pts) = if sire_all_minor && dam_all_pop {
            (3, 10)
        } else if sire_all_minor {
            (2, 6)
        } else {
            (1, 3)
        };
        items.push(BreedingItem {
            name: format!("母系活性Lv{}", lv),
            points: pts,
            risk: 0,
            detail: "父系零細 × 母系流行(或因子)".to_string(),
        });
    }

    // ------------------------------------------------------------------------
    // 8. SP / ST 昇華配合與 SPST 融合配合（+6）
    //    （母方牝馬為無特性系統且帶有任一因子時可豁免）
    // ------------------------------------------------------------------------
    let sire_match_attr = |indices: &[usize], a: u32| indices.iter().all(|&i| tree[i].attr == a);
    let dam_match_attr = |indices: &[usize], a: u32| {
        indices
            .iter()
            .all(|&i| tree[i].attr == a || (i % 2 == 1 && tree[i].attr == 0 && tree[i].has_any_factor()))
    };

    if tree[2].attr == 1 && dam_match_attr(&[3], 1) {
        let (lv, pts) = if sire_match_attr(&[4, 5, 8, 9, 10, 11], 1) && dam_match_attr(&[6, 7, 12, 13, 14, 15], 1) {
            (3, 5)
        } else if sire_match_attr(&[4, 5], 1) && dam_match_attr(&[6, 7], 1) {
            (2, 3)
        } else {
            (1, 1)
        };
        items.push(BreedingItem {
            name: format!("SP昇華Lv{}", lv),
            points: pts,
            risk: 0,
            detail: "父母系統特性皆為 SP".to_string(),
        });
    } else if tree[2].attr == 2 && dam_match_attr(&[3], 2) {
        let (lv, pts) = if sire_match_attr(&[4, 5, 8, 9, 10, 11], 2) && dam_match_attr(&[6, 7, 12, 13, 14, 15], 2) {
            (3, 3)
        } else if sire_match_attr(&[4, 5], 2) && dam_match_attr(&[6, 7], 2) {
            (2, 2)
        } else {
            (1, 1)
        };
        items.push(BreedingItem {
            name: format!("ST昇華Lv{}", lv),
            points: pts,
            risk: 0,
            detail: "父母系統特性皆為 ST".to_string(),
        });
    }

    // SPST融合配合（父方 3 代前 4 頭皆 SP、母方 3 代前 4 頭皆 ST，或相反；爆發 +6）
    let spst_fusion = (sire_match_attr(&[8, 9, 10, 11], 1) && dam_match_attr(&[12, 13, 14, 15], 2))
        || (sire_match_attr(&[8, 9, 10, 11], 2) && dam_match_attr(&[12, 13, 14, 15], 1));
    if spst_fusion {
        items.push(BreedingItem {
            name: "SPST融合配合".to_string(),
            points: 6,
            risk: 0,
            detail: "3代前父方4頭與母方4頭分屬 SP / ST 系統特性（力量↑）".to_string(),
        });
    }

    // ------------------------------------------------------------------------
    // 9. 完全型活力補完（3代前 8 格皆具因子／確立始祖／零細血統）
    // ------------------------------------------------------------------------
    let full_vitality = (8..=15).all(|i| {
        let n = tree[i];
        n.blood_num != NULL_BLOOD_NUM
            && (n.has_any_factor() || snap.is_great_sire(n.blood_num) || snap.is_famous_sire(n.blood_num) || is_minor(i))
    });
    if full_vitality {
        items.push(BreedingItem {
            name: "完全型活力補完".to_string(),
            points: 3,
            risk: 0,
            detail: "3代前8頭皆滿足名種牡馬／能力因子／異系條件".to_string(),
        });
    }

    // ------------------------------------------------------------------------
    // 9.5. 隔世遺傳（父母皆無因子，父父優先／其次母父具能力因子；每個速度因子 +3）
    // ------------------------------------------------------------------------
    if sire.blood_num.is_some() && dam.blood_num.is_some() && !tree[2].has_any_factor() && !tree[3].has_any_factor() {
        let inherited = if tree[4].ability_factor_count() > 0 {
            Some(("父父", tree[4]))
        } else if tree[6].ability_factor_count() > 0 {
            Some(("母父", tree[6]))
        } else {
            None
        };
        if let Some((role, node)) = inherited {
            let sp_cnt = i32::from(node.factor_left == 0) + i32::from(node.factor_right == 0);
            if sp_cnt > 0 {
                let gname = snap
                    .resolve_blood_name(node.blood_num)
                    .unwrap_or_else(|| format!("#{}", node.blood_num));
                items.push(BreedingItem {
                    name: "隔世遺傳".to_string(),
                    points: sp_cnt * 3,
                    risk: 0,
                    detail: format!("父母皆無因子，自{}「{}」繼承 {} 個速度因子", role, gname, sp_cnt),
                });
            }
        }
    }

    // ------------------------------------------------------------------------
    // 10. 特殊配合（真稻妻／稻妻、真疾風／疾風、そっくりさん、サヨナラ、お笑い、お似合い、三冠、お披露目、極限調教、雷嵐）
    // ------------------------------------------------------------------------
    if sire.abl.syunpatsu_old == 3 && sire.abl.konzyou_old < 2 && dam.abl.syunpatsu_old == 3 && dam.abl.konzyou_old < 2 {
        let is_true = (6..=9).contains(&sire.abl.keiro) && (6..=9).contains(&dam.abl.keiro);
        items.push(BreedingItem {
            name: if is_true {
                "真稻妻配合".to_string()
            } else {
                "稻妻配合".to_string()
            },
            points: if is_true { 12 } else { 6 },
            risk: 0,
            detail: "父母瞬發S且根性B以下（瞬發柔軟↑、根性↓）".to_string(),
        });
    } else if sire.abl.konzyou_old == 3 && sire.abl.syunpatsu_old < 2 && dam.abl.konzyou_old == 3 && dam.abl.syunpatsu_old < 2 {
        let is_true = matches!(sire.abl.keiro, 1 | 4 | 5) && matches!(dam.abl.keiro, 1 | 4 | 5);
        items.push(BreedingItem {
            name: if is_true {
                "真疾風配合".to_string()
            } else {
                "疾風配合".to_string()
            },
            points: if is_true { 12 } else { 6 },
            risk: 0,
            detail: "父母根性S且瞬發B以下（根性氣力↑、瞬發↓）".to_string(),
        });
    }

    // 2018 新增：そっくりさん配合（毛色與臉部白徴相同）
    if sire.abl.keiro == dam.abl.keiro && sire.abl.ryuusei == dam.abl.ryuusei {
        items.push(BreedingItem {
            name: "そっくりさん配合".to_string(),
            points: 2,
            risk: 0,
            detail: format!("父母同毛色({})且同臉部白徴", sire.abl.keiro_label_zh()),
        });
    }

    // サヨナラ配合 / Wサヨナラ配合
    if sire.age >= 23 && !sire.is_retired {
        let sole_in_area = snap
            .family_line(tree[2].sub_line)
            .is_some_and(|l| l.sire_count[sire.area.min(2)] <= 1);
        if sole_in_area {
            let is_w = dam.age >= 15 && is_minor(3);
            items.push(BreedingItem {
                name: if is_w {
                    "Wサヨナラ配合".to_string()
                } else {
                    "サヨナラ配合".to_string()
                },
                points: if is_w { 8 } else { 5 },
                risk: 0,
                detail: "23歲以上且同區該子系統僅餘1頭現役種公馬".to_string(),
            });
        }
    }

    // お笑い配合（種付料 100萬以下 × 評價額 1億以上且賢さ A 以上，爆發 +5）
    if sire.category == HorseCategory::Sire
        && dam.category == HorseCategory::Dam
        && sire.stud_fee <= 100
        && dam.dam_price >= 100
        && dam.abl.kashikosa_old >= 2
    {
        items.push(BreedingItem {
            name: "お笑い配合".to_string(),
            points: 5,
            risk: 0,
            detail: format!(
                "種付料{}萬(≤100萬) × 母評價{:.2}億(≥1億)且賢さA以上",
                sire.stud_fee,
                dam.dam_price as f64 / 100.0
            ),
        });
    }

    // お似合い配合（種付料 200萬以下 × 評價額 1000萬以下且父母賢さ皆為 S，爆發 +5）
    if sire.category == HorseCategory::Sire
        && dam.category == HorseCategory::Dam
        && sire.stud_fee <= 200
        && dam.dam_price <= 10
        && sire.abl.kashikosa_old > 2
        && dam.abl.kashikosa_old > 2
    {
        items.push(BreedingItem {
            name: "お似合い配合".to_string(),
            points: 5,
            risk: 0,
            detail: format!(
                "種付料{}萬(≤200萬) × 母評價{}萬(≤1000萬)且父母賢さ皆為S",
                sire.stud_fee,
                dam.dam_price * 100
            ),
        });
    }

    // 三冠配合（父母皆具三冠頭銜，爆發 +4）
    if sire.is_triple_crown && dam.is_triple_crown {
        items.push(BreedingItem {
            name: "三冠配合".to_string(),
            points: 4,
            risk: 0,
            detail: "父母皆具三冠頭銜（含各國3冠／牝馬3冠／古馬3冠等）".to_string(),
        });
    }

    // お披露目配合（父母皆為種牡／繁殖第 1 年且具主要勝鞍，爆發 +2）
    if sire.category == HorseCategory::Sire
        && dam.category == HorseCategory::Dam
        && sire.breed_career_years == 0
        && dam.breed_career_years == 0
        && sire.has_major_win
        && dam.has_major_win
    {
        items.push(BreedingItem {
            name: "お披露目配合".to_string(),
            points: 2,
            risk: 0,
            detail: "父母皆為種牡／繁殖第1年且具主要勝鞍".to_string(),
        });
    }

    // 極限調教配合（2018 新增：父母到達成長度皆達 150% 以上，爆發 +4）
    if sire.category == HorseCategory::Sire && dam.category == HorseCategory::Dam {
        let assume_own = get_assume_player_extreme();
        let sire_ext = sire.blood_num.is_some_and(is_marked_extreme) || (assume_own && sire.is_player_owned);
        let dam_ext = dam.blood_num.is_some_and(is_marked_extreme) || (assume_own && dam.is_player_owned);
        if sire_ext && dam_ext {
            items.push(BreedingItem {
                name: "極限調教配合".to_string(),
                points: 4,
                risk: 0,
                detail: "父母到達成長度皆達 150% 以上".to_string(),
            });
        }
    }

    // 雷嵐配合（父＝春嵐 × 母＝春雷，且雙方皆於繁育 3 年內；事件皆完成 +10、未完成 +8）
    if sire.category == HorseCategory::Sire
        && dam.category == HorseCategory::Dam
        && sire.breed_career_years < 3
        && dam.breed_career_years < 3
    {
        if let (Some(ran_done), Some(rai_done)) = (
            sire.blood_num.and_then(get_shunran_state),
            dam.blood_num.and_then(get_shunrai_state),
        ) {
            let both_done = ran_done && rai_done;
            items.push(BreedingItem {
                name: if both_done {
                    "雷嵐配合(完)".to_string()
                } else {
                    "雷嵐配合".to_string()
                },
                points: if both_done { 10 } else { 8 },
                risk: 0,
                detail: if both_done {
                    "春嵐×春雷（繁育3年內・雙方事件完成）".to_string()
                } else {
                    "春嵐×春雷（繁育3年內・事件未完全達成）".to_string()
                },
            });
        }
    }

    // ------------------------------------------------------------------------
    // 11. 牝系／名牝系／W名牝系配合（對齊 Breeding.cs ChkMareLine）
    // ------------------------------------------------------------------------
    if sire.mare_rank > 0 && dam.mare_rank > 0 {
        let (name, pts) = match (sire.mare_rank, dam.mare_rank) {
            (2, 2) => ("W名牝系配合", 4),
            (2, _) | (_, 2) => ("名牝系配合", 3),
            _ => ("牝系配合", 2),
        };
        items.push(BreedingItem {
            name: name.to_string(),
            points: pts,
            risk: 0,
            detail: format!("父：{} × 母：{}", sire.mare_line_name, dam.mare_line_name),
        });
    }

    // ------------------------------------------------------------------------
    // 12. 100 選配合（父母皆入選歷代名馬 100 選，爆發 +4）
    // ------------------------------------------------------------------------
    if sire.hyaku_rank > 0 && dam.hyaku_rank > 0 {
        items.push(BreedingItem {
            name: "100選配合".to_string(),
            points: 4,
            risk: 0,
            detail: format!("父母皆入選歷代名馬100選（父 #{} × 母 #{}）", sire.hyaku_rank, dam.hyaku_rank),
        });
    }

    // ------------------------------------------------------------------------
    // 13. ドリームマッチ配合（父母皆曾以自家所有馬於 Dream Match 奪冠，爆發 +3）
    // ------------------------------------------------------------------------
    if sire.is_dmatch_winner && dam.is_dmatch_winner {
        items.push(BreedingItem {
            name: "Dream Match配合".to_string(),
            points: 3,
            risk: 0,
            detail: "父母皆為自家所有之 Dream Match 冠軍馬".to_string(),
        });
    }

    // ------------------------------------------------------------------------
    // 14. 種牡馬施設效果 Lv3（牧場種牡馬設施最高級，固定爆發 +3）
    // ------------------------------------------------------------------------
    items.push(BreedingItem {
        name: "種牡馬施設Lv3".to_string(),
        points: 3,
        risk: 0,
        detail: "牧場種牡馬施設最高級固定加成".to_string(),
    });

    let total_explosion: i32 = items.iter().map(|it| it.points).sum();
    let total_risk: i32 = items.iter().map(|it| it.risk).sum();
    let summary = build_summary(&items);

    let overall_score = (sire.abl.speed + dam.abl.speed) as i32
        + (sire.abl.sub_total() + dam.abl.sub_total()) as i32
        + (total_explosion.clamp(0, 50) / 4);
    let overall_grade = OverallGrade::from_score(overall_score);

    Some(PairEval {
        overall_score,
        overall_grade,
        explosion: total_explosion,
        risk: total_risk,
        is_outbreed,
        gen3_parent_count: gen3_parent_cnt,
        summary,
        items,
        inbreeds,
    })
}

/// 對指定種公馬或繁殖母馬執行全場異性一對多配種模擬，預設依總合評價→爆發力→低危險排序
pub fn simulate_for_horse(snap: &Wp8Snapshot, base: &HorseRow) -> Vec<BreedingResult> {
    let mut results = Vec::new();

    match base.category {
        HorseCategory::Dam => {
            for sire in &snap.sire_horses {
                if let Some(ev) = evaluate_pair_full(snap, sire, base) {
                    results.push(BreedingResult {
                        partner_id: sire.id,
                        partner_name: sire.name.clone(),
                        partner_age: sire.age,
                        partner_sp: sire.abl.speed,
                        partner_st: sire.abl.stamina,
                        partner_sub_total: sire.abl.sub_total(),
                        partner_area: sire.area,
                        partner_is_player: sire.is_player_owned,
                        partner_is_retired: sire.is_retired,
                        partner_line_name: sire.family_line_name.clone(),
                        partner_mare_line: sire.mare_line_name.clone(),
                        partner_mare_rank: sire.mare_rank,
                        partner_hyaku_rank: sire.hyaku_rank,
                        partner_is_dmatch: sire.is_dmatch_winner,
                        partner_is_triple_crown: sire.is_triple_crown,
                        partner_keiro: sire.abl.keiro_label_zh(),
                        partner_breeding_tag: sire.breeding_tag,
                        overall_score: ev.overall_score,
                        overall_grade: ev.overall_grade,
                        explosion: ev.explosion,
                        risk: ev.risk,
                        is_outbreed: ev.is_outbreed,
                        summary: ev.summary,
                        items: ev.items,
                        inbreeds: ev.inbreeds,
                    });
                }
            }
        }
        HorseCategory::Sire => {
            for dam in &snap.dam_horses {
                if let Some(ev) = evaluate_pair_full(snap, base, dam) {
                    results.push(BreedingResult {
                        partner_id: dam.id,
                        partner_name: dam.name.clone(),
                        partner_age: dam.age,
                        partner_sp: dam.abl.speed,
                        partner_st: dam.abl.stamina,
                        partner_sub_total: dam.abl.sub_total(),
                        partner_area: dam.area,
                        partner_is_player: dam.is_player_owned,
                        partner_is_retired: dam.is_retired,
                        partner_line_name: dam.family_line_name.clone(),
                        partner_mare_line: dam.mare_line_name.clone(),
                        partner_mare_rank: dam.mare_rank,
                        partner_hyaku_rank: dam.hyaku_rank,
                        partner_is_dmatch: dam.is_dmatch_winner,
                        partner_is_triple_crown: dam.is_triple_crown,
                        partner_keiro: dam.abl.keiro_label_zh(),
                        partner_breeding_tag: dam.breeding_tag,
                        overall_score: ev.overall_score,
                        overall_grade: ev.overall_grade,
                        explosion: ev.explosion,
                        risk: ev.risk,
                        is_outbreed: ev.is_outbreed,
                        summary: ev.summary,
                        items: ev.items,
                        inbreeds: ev.inbreeds,
                    });
                }
            }
        }
        _ => {}
    }

    results.sort_by(|a, b| {
        b.overall_grade
            .cmp(&a.overall_grade)
            .then_with(|| b.explosion.cmp(&a.explosion))
            .then_with(|| a.risk.cmp(&b.risk))
            .then_with(|| b.overall_score.cmp(&a.overall_score))
            .then_with(|| b.partner_sp.cmp(&a.partner_sp))
    });
    results
}

fn build_summary(items: &[BreedingItem]) -> String {
    let mut parts: Vec<String> = items
        .iter()
        .filter(|it| it.points > 0)
        .map(|it| format!("{}+{}", it.name, it.points))
        .collect();
    if parts.is_empty() {
        return "無明顯加成".to_string();
    }
    if parts.len() > 5 {
        parts.truncate(5);
        parts.push("…".to_string());
    }
    parts.join(" / ")
}
