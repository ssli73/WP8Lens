use crate::wp8_mem::{GameVersion, ProcessReader, VersionAddresses};
use std::collections::{HashMap, HashSet};

pub const NULL_BLOOD_NUM: u32 = 43_000;
pub const NULL_FAMILY_LINE_NUM: u32 = 200;

const NULL_ABILITY_NUM: u32 = 27_157;
const NULL_NAME_NUM: u32 = 65_535;
const NULL_SHIZITSU_NUM: u32 = 13_000;
const USER_NAME_START: u32 = 22_500;
const PLAYER_OWNER_ID: u32 = 44;
const NULL_MARE_LINE_NUM: u32 = 51_200;
const MY_MARE_START_NUM: u32 = 50;
const NULL_MARE_NUM: u32 = 55;
const SANKAN_RACE_ID_LIST: [u32; 25] = [
    2118, // 3冠
    2119, // 牝馬3冠
    2120, // 米国3冠
    2121, // 欧州3冠
    2137, // カナダ3冠
    2268, // トリプルティアラ
    2269, // 欧州オークス3冠
    2270, // 仏国牝馬3冠
    2272, // BHBサマートリプルC
    2273, // BHBグランドスラム
    2276, // 秋古馬3冠
    2323, // 英国3冠
    2324, // 英国牝馬3冠
    2325, // 仏国3冠
    2326, // 愛国3冠
    2327, // 欧州牡馬マイル3冠
    2328, // 欧州牝馬マイル3冠
    2399, // 南関東3冠
    2413, // ドイツ3冠
    2766, // 春古馬3冠
    2768, // 無敗3冠
    2769, // 古馬王道完全制覇
    2770, // 古馬王道制覇
    2771, // 愛国牝馬3冠
    2772, // 国内牝馬GI完全制覇
];

#[inline]
fn is_sankan_race_id(race_id: u32) -> bool {
    SANKAN_RACE_ID_LIST.contains(&race_id)
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn MultiByteToWideChar(
        code_page: u32,
        dw_flags: u32,
        lp_multi_byte_str: *const u8,
        cb_multi_byte: i32,
        lp_wide_char_str: *mut u16,
        cch_wide_char: i32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
fn decode_sjis_zstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    if len == 0 {
        return String::new();
    }
    unsafe {
        let wide_len = MultiByteToWideChar(932, 0, bytes.as_ptr(), len as i32, std::ptr::null_mut(), 0);
        if wide_len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; wide_len as usize];
        let written = MultiByteToWideChar(932, 0, bytes.as_ptr(), len as i32, buf.as_mut_ptr(), wide_len);
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
            .trim_end_matches('\0')
            .to_string()
    }
}

#[inline]
fn u32_at(slice: &[u8], word_idx: usize) -> u32 {
    let off = word_idx * 4;
    u32::from_le_bytes([slice[off], slice[off + 1], slice[off + 2], slice[off + 3]])
}

#[inline]
fn bits(word: u32, shift: u32, mask: u32) -> u32 {
    (word >> shift) & mask
}

#[inline]
fn area_from_bokuzyou(bokuzyou: u32) -> usize {
    if bokuzyou < 231 && bokuzyou != 33 && bokuzyou != 34 {
        0 // 日本
    } else if bokuzyou < 250 && bokuzyou != 34 {
        1 // 美國
    } else {
        2 // 歐洲
    }
}

pub fn is_player_farm(bokuzyou: u32) -> bool {
    matches!(bokuzyou, 30 | 31 | 33 | 34)
}

pub fn farm_label_zh(bokuzyou: u32) -> String {
    match bokuzyou {
        30 => "日本自家".to_string(),
        31 => "日本分場".to_string(),
        32 => "俱樂部".to_string(),
        33 => "美國自家".to_string(),
        34 => "歐洲自家".to_string(),
        n => format!("他牧場(#{})", n),
    }
}

pub fn area_label_zh(area: usize) -> &'static str {
    match area {
        0 => "日本",
        1 => "美國",
        _ => "歐洲",
    }
}

pub fn area_short_zh(area: usize) -> &'static str {
    match area {
        0 => "日",
        1 => "美",
        _ => "歐",
    }
}

pub fn farm_short_label(bokuzyou: u32) -> &'static str {
    match bokuzyou {
        30 => "本",
        31 => "分",
        33 => "美",
        34 => "歐",
        _ => "其他",
    }
}

pub fn farm_sort_rank(bokuzyou: u32) -> u8 {
    match bokuzyou {
        30 => 0, // 本
        31 => 1, // 分
        33 => 2, // 美
        34 => 3, // 歐
        _ => 4,  // 其他
    }
}

pub fn inherit_attr_label(attr: u8) -> &'static str {
    match attr {
        1 => "SP",
        2 => "ST",
        _ => "X",
    }
}

/// 系統確立時的系統特性繼承判定（對應 WP8_2018ULV DispSireLineAttribute.cs）
/// 回傳 1 = 繼承父方系統特性、0 = 繼承母方系統特性
fn decision_sire_line_attribute(father_blood_num: u32, mother_blood_num: u32) -> u32 {
    let temp = father_blood_num.wrapping_add(196);
    let mut seq_idx = temp % 218;
    let period_idx = temp / 218;

    let decision1 = if seq_idx < 13 {
        0
    } else {
        let t = seq_idx - 13;
        seq_idx = t % 41;
        t / 41
    };

    let decision2 = if (seq_idx % 13) == 0 || seq_idx > 39 {
        0
    } else {
        ((seq_idx % 13) - 1) / 2
    };

    let decision3 = (period_idx + mother_blood_num) % 2;
    (decision1 + decision2 + decision3) % 2
}

/// 計算馬匹的系統繼承特性：(0=X/無, 1=SP, 2=ST, 是否來自父系)
fn calc_inherit_attr(
    blood_entries: &[BloodEntry],
    family_lines: &[FamilyLineEntry],
    father_blood_num: u32,
    mother_blood_num: u32,
) -> (u8, bool) {
    if father_blood_num == NULL_BLOOD_NUM || mother_blood_num == NULL_BLOOD_NUM {
        return (0, true);
    }
    let from_father = decision_sire_line_attribute(father_blood_num, mother_blood_num) == 1;
    let src_bn = if from_father { father_blood_num } else { mother_blood_num };
    let attr = blood_entries
        .get(src_bn as usize)
        .and_then(|b| family_lines.get(b.family_line_num as usize))
        .map(|fl| match fl.attr {
            1 => 1u8,
            2 => 2u8,
            _ => 0u8,
        })
        .unwrap_or(0);
    (attr, from_father)
}

#[inline]
fn pct(part: u32, total: u32) -> f64 {
    if total == 0 {
        0.0
    } else {
        (part as f64) * 100.0 / (total as f64)
    }
}

// ----------------------------------------------------------------------------
// 基礎資料結構（與遊戲記憶體位元布局對應）
// ----------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct HorseAbility {
    pub speed: u32,
    pub stamina: u32,
    pub health: u32,
    pub power: u32,
    pub zyuunan: u32,
    pub syunpatsu: u32,
    pub konzyou: u32,
    pub kashikosa: u32,
    pub seishin: u32,
    pub syunpatsu_old: u32, // 0..=3（3=S，供稻妻／疾風判定）
    pub konzyou_old: u32,   // 0..=3（3=S、<2=B以下）
    pub kashikosa_old: u32, // 0..=3（2=A、3=S，供お笑い／お似合い判定）
    pub kodashi: u32,
    pub babatekisei: u32,
    pub seichougata: u32,
    pub seichouryoku: u32,
    pub keiro: u32,   // 毛色
    pub ryuusei: u32, // 臉部白徴（供 2018 そっくりさん配合）
    pub kisyou: u32,
    pub senpou: u32,
    pub bokuzyou: u32,
    pub tokusei_mask: u32,
    pub raw_words: [u32; 7],
}

impl HorseAbility {
    fn from_bytes(raw: &[u8]) -> Self {
        let w0 = u32_at(raw, 0);
        let w1 = u32_at(raw, 1);
        let w2 = u32_at(raw, 2);
        let w3 = u32_at(raw, 3);
        let w4 = u32_at(raw, 4);
        let w5 = u32_at(raw, 5);
        let w6 = u32_at(raw, 6);

        Self {
            speed: bits(w0, 0, 0x7F),
            stamina: bits(w0, 7, 0x7F),
            kodashi: bits(w0, 16, 0x0F),
            syunpatsu_old: bits(w0, 26, 0x03),
            konzyou_old: bits(w0, 28, 0x03),
            kashikosa_old: bits(w0, 30, 0x03),
            babatekisei: bits(w1, 0, 0x03),
            seichougata: bits(w1, 2, 0x07),
            keiro: bits(w1, 8, 0x1F),
            ryuusei: bits(w1, 16, 0x3F),
            seichouryoku: bits(w1, 26, 0x03),
            kisyou: bits(w1, 28, 0x07),
            senpou: bits(w2, 12, 0x07),
            tokusei_mask: bits(w3, 0, 0x00FF_FFFF),
            bokuzyou: bits(w4, 0, 0x1FF),
            // 2018 版 0..=15 細分副參數（G ~ S+）
            health: bits(w6, 0, 0x0F),
            power: bits(w6, 4, 0x0F),
            zyuunan: bits(w6, 8, 0x0F),
            syunpatsu: bits(w6, 12, 0x0F),
            konzyou: bits(w6, 16, 0x0F),
            kashikosa: bits(w6, 20, 0x0F),
            seishin: bits(w6, 24, 0x0F),
            raw_words: [w0, w1, w2, w3, w4, w5, w6],
        }
    }

    pub fn sub_total(&self) -> u32 {
        self.power + self.syunpatsu + self.konzyou + self.zyuunan + self.seishin + self.kashikosa + self.health
    }

    /// 計算適性距離區間（公尺）
    pub fn distance_range(&self) -> (u32, u32) {
        let basic = 1000.0 + self.stamina as f64 * 20.0;
        let pm = (self.stamina as f64 + 100.0) * (self.zyuunan as f64 * 25.0 + 75.0) / 100.0;
        let min_d = ((basic - pm) / 100.0).ceil() * 100.0;
        let max_d = ((basic + pm) / 100.0).floor() * 100.0;
        (min_d.max(1000.0) as u32, max_d.max(1000.0) as u32)
    }

    pub fn keiro_label_zh(&self) -> &'static str {
        match self.keiro {
            0 => "鹿",
            1 => "黑鹿",
            2 => "栗",
            3 => "栃栗",
            4 => "青鹿",
            5 => "青",
            6 => "芦黑",
            7 => "芦灰",
            8 => "芦白",
            9 => "白",
            10 => "尻花栗",
            11 => "白斑",
            12 => "鹿斑",
            13 => "月",
            14 => "縞",
            15 => "赤",
            19 => "粕",
            20 => "阿帕",
            21 => "濃栃栗",
            22 => "尾花栗",
            _ => "他",
        }
    }

    /// 單馬自帶特殊配合資格（真稻妻／稻妻／真疾風／疾風）
    pub fn special_breeding_tag(&self) -> &'static str {
        if self.syunpatsu_old == 3 && self.konzyou_old < 2 {
            if (6..=9).contains(&self.keiro) {
                "真稻妻"
            } else {
                "稻妻"
            }
        } else if self.konzyou_old == 3 && self.syunpatsu_old < 2 {
            if matches!(self.keiro, 1 | 4 | 5) {
                "真疾風"
            } else {
                "疾風"
            }
        } else {
            ""
        }
    }

    pub fn tokusei_list_zh(&self) -> Vec<&'static str> {
        const NAMES: [&str; 24] = [
            "大舞台",
            "GII橫綱",
            "交流重賞",
            "地方強手",
            "起步佳",
            "超長距離",
            "耐操",
            "海外遠征",
            "巾幗不讓鬚眉",
            "夏馬",
            "輕負磅",
            "越級挑戰",
            "乾坤一擲",
            "爆冷門",
            "久休強",
            "越跑越好",
            "冬馬",
            "重負磅",
            "根幹距離",
            "非根幹距離",
            "連勝氣勢",
            "高速領放",
            "直路爆發",
            "狀態精調",
        ];
        (0..24)
            .filter(|i| (self.tokusei_mask >> i) & 1 != 0)
            .map(|i| NAMES[i])
            .collect()
    }
}

#[derive(Clone, Default)]
pub(crate) struct BloodEntry {
    pub display_en: bool,
    pub name_left: u32,
    pub name_right: u32,
    pub father_num: u32,
    pub mother_num: u32,
    pub family_line_num: u32,
    pub factor_left: u32,
    pub factor_right: u32,
    pub mare_line_num: u32,
}

#[derive(Clone, Copy)]
struct MareLineEntry {
    mare_num_1: u32,
    mare_num_2: u32,
}

#[derive(Clone)]
struct MareEntry {
    meihin: bool,
    name: String,
}

#[derive(Clone, Default)]
pub struct FamilyLineEntry {
    pub id: u32,
    pub parent_line_num: u32,
    pub root_parent_num: u32,
    pub attr: u32, // 0=無, 1=SP, 2=ST
    pub founder_blood_num: u32,
    pub share: [u32; 3],
    pub sire_count: [u32; 3],
    pub sire_pct: [f64; 3],
    pub nicks: Vec<u32>,
    pub name: String,
}

impl FamilyLineEntry {
    pub fn is_popular(&self, area: usize) -> bool {
        let a = area.min(2);
        self.sire_pct[a] >= 10.0 || self.share[a] >= 100
    }

    pub fn is_minor(&self, area: usize) -> bool {
        let a = area.min(2);
        self.sire_count[a] < 2 || self.sire_pct[a] <= 1.0 || self.share[a] <= 10
    }

    pub fn attr_label_zh(&self) -> &'static str {
        match self.attr {
            1 => "SP",
            2 => "ST",
            _ => "",
        }
    }
}

#[derive(Clone)]
struct NameEntry {
    kana: String,
    english: String,
    is_user: bool,
}

#[derive(Clone)]
struct ActiveSireStat {
    blood_num: u32,
    area: usize,
    tanetsuke: u32,
}

#[derive(Clone)]
struct ActiveDamStat {
    father_blood_num: u32,
    area: usize,
}

#[derive(Clone)]
struct ActiveRaceStat {
    father_blood_num: u32,
    area: usize,
}

#[derive(Clone)]
pub struct DominanceStats {
    pub target_blood_num: u32,
    pub target_name: String,
    pub father_blood_num: Option<u32>,
    pub father_name: Option<String>,
    pub jp: f64,
    pub us: f64,
    pub eu: f64,
    pub world: f64,
    pub sire_count: [u32; 3],
    pub dam_count: [u32; 3],
    pub race_count: [u32; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum HorseCategory {
    Race,
    Child,
    Sire,
    Dam,
}

#[derive(Clone)]
pub struct HorseRow {
    pub id: u32,
    pub blood_num: Option<u32>,
    pub father_blood_num: Option<u32>,
    pub mother_blood_num: Option<u32>,
    pub sub_line_id: Option<u32>,
    pub root_parent_line_id: Option<u32>,
    pub category: HorseCategory,
    pub name: String,
    pub father_name: String,
    pub mother_name: String,
    pub is_player_owned: bool,
    pub is_retired: bool,
    pub age: u32,
    pub gender_zh: &'static str,
    pub area: usize, // 0=日本, 1=美國, 2=歐洲
    pub family_line_name: String,
    pub parent_line_name: String,
    pub mare_line_name: String,
    pub mare_rank: u8,          // 0=非主流/無, 1=主流牝系, 2=名牝系
    pub hyaku_rank: u32,        // 0=未入選, 1..=100=100選排名
    pub is_dmatch_winner: bool, // 是否曾以自家所有馬於 Dream Match 奪冠
    pub inherit_attr: u8,       // 系統確立繼承特性：0=X(無), 1=SP, 2=ST
    pub inherit_from_father: bool,
    pub stud_fee: u32,           // 種公馬配種額（萬：tanetsuke * 50）
    pub dam_price: u32,          // 繁殖母馬評價額（單位 100 萬，100 = 1 億）
    pub breed_career_years: u32, // 種牡馬／繁殖母馬繁育年數（0 = 第 1 年）
    pub is_triple_crown: bool,   // 是否具三冠主要勝鞍（供三冠配合 +4）
    pub has_major_win: bool,     // 主要勝鞍非空（供お披露目配合 +2）
    pub factors_text: String,
    pub breeding_tag: &'static str,
    pub abl: HorseAbility,
    pub growth_prog: u32, // 目前成長度
    pub lifespan: u32,    // 競爭壽命
    pub fatigue: u32,     // 疲勞
    pub condition: u32,   // 狀態
    pub extra_note: String,
    pub raw_rec_words: Vec<u32>,
}

pub struct Wp8Snapshot {
    pub year: u16,
    pub month: u8,
    pub week: u8,
    pub current_char_id: u32,
    pub race_horses: Vec<HorseRow>,
    pub child_horses: Vec<HorseRow>,
    pub sire_horses: Vec<HorseRow>,
    pub dam_horses: Vec<HorseRow>,

    name_map: HashMap<u32, NameEntry>,
    blood_entries: Vec<BloodEntry>,
    family_lines: Vec<FamilyLineEntry>,
    great_sire_founders: HashSet<u32>,
    famous_sire_founders: HashSet<u32>,
    active_sires: Vec<ActiveSireStat>,
    active_dams: Vec<ActiveDamStat>,
    active_races: Vec<ActiveRaceStat>,
}

impl Wp8Snapshot {
    pub(crate) fn blood_entry(&self, blood_num: u32) -> Option<&BloodEntry> {
        if blood_num == NULL_BLOOD_NUM {
            return None;
        }
        self.blood_entries.get(blood_num as usize)
    }

    pub(crate) fn family_line(&self, line_num: u32) -> Option<&FamilyLineEntry> {
        if line_num >= NULL_FAMILY_LINE_NUM {
            return None;
        }
        self.family_lines.get(line_num as usize).filter(|l| !l.name.is_empty())
    }

    pub(crate) fn is_great_sire(&self, blood_num: u32) -> bool {
        blood_num != NULL_BLOOD_NUM && self.great_sire_founders.contains(&blood_num)
    }

    pub(crate) fn is_famous_sire(&self, blood_num: u32) -> bool {
        blood_num != NULL_BLOOD_NUM && self.famous_sire_founders.contains(&blood_num)
    }

    pub(crate) fn has_nicks(&self, sire_line: u32, partner_line: u32) -> bool {
        if sire_line >= NULL_FAMILY_LINE_NUM || partner_line >= NULL_FAMILY_LINE_NUM {
            return false;
        }
        self.family_line(sire_line).is_some_and(|l| l.nicks.contains(&partner_line))
    }

    /// 回傳目前遊戲內所有已確立的親系統清單 (line_id, 顯示名稱)，依現役種公馬總數降冪排序
    pub fn parent_family_lines(&self) -> Vec<(u32, String)> {
        let mut list: Vec<(u32, u32, String)> = self
            .family_lines
            .iter()
            .filter(|fl| !fl.name.is_empty() && fl.parent_line_num == fl.id)
            .map(|fl| {
                let total_sires: u32 = self
                    .family_lines
                    .iter()
                    .filter(|sub| sub.root_parent_num == fl.id)
                    .map(|sub| sub.sire_count[0] + sub.sire_count[1] + sub.sire_count[2])
                    .sum();
                let attr = fl.attr_label_zh();
                let label = if attr.is_empty() {
                    format!("{}系", fl.name)
                } else {
                    format!("{}系({})", fl.name, attr)
                };
                (fl.id, total_sires, label)
            })
            .collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list.into_iter().map(|(id, _, label)| (id, label)).collect()
    }

    pub fn parent_line_display_name(&self, line_id: u32) -> String {
        self.family_line(line_id)
            .map(|fl| format!("{}系", fl.name))
            .unwrap_or_else(|| format!("系統#{}", line_id))
    }

    pub fn root_parent_of_blood(&self, blood_num: u32) -> Option<u32> {
        let b = self.blood_entry(blood_num)?;
        self.family_line(b.family_line_num).map(|fl| fl.root_parent_num)
    }

    /// 取得任意馬匹（含正式種馬與未退役現役／幼駒）的 2 代前 4 頭親系統編號 [父父, 父母, 母父, 母母]
    pub fn grandparent_root_lines(&self, h: &HorseRow) -> [Option<u32>; 4] {
        let f_entry = h.father_blood_num.and_then(|bn| self.blood_entry(bn));
        let m_entry = h.mother_blood_num.and_then(|bn| self.blood_entry(bn));
        [
            f_entry.and_then(|b| self.root_parent_of_blood(b.father_num)),
            f_entry.and_then(|b| self.root_parent_of_blood(b.mother_num)),
            m_entry.and_then(|b| self.root_parent_of_blood(b.father_num)),
            m_entry.and_then(|b| self.root_parent_of_blood(b.mother_num)),
        ]
    }

    /// 判斷 start_blood_num 自身或父系 5 代內是否包含 target_blood_num
    fn is_in_paternal_line(&self, start_blood_num: u32, target_blood_num: u32) -> bool {
        if start_blood_num == NULL_BLOOD_NUM {
            return false;
        }
        if start_blood_num == target_blood_num {
            return true;
        }
        let mut cur = start_blood_num;
        for _ in 0..5 {
            let Some(entry) = self.blood_entries.get(cur as usize) else {
                break;
            };
            let father = entry.father_num;
            if father == NULL_BLOOD_NUM || father == cur {
                break;
            }
            if father == target_blood_num {
                return true;
            }
            cur = father;
        }
        false
    }

    pub(crate) fn resolve_blood_name(&self, blood_num: u32) -> Option<String> {
        if blood_num == NULL_BLOOD_NUM {
            return None;
        }
        let b = self.blood_entries.get(blood_num as usize)?;
        if b.name_left == NULL_NAME_NUM {
            return None;
        }
        Some(resolve_name(&self.name_map, b.name_left, b.name_right, b.display_en))
    }

    /// 計算指定血統編號（種公馬或其任一父系祖先）的日／美／歐／世界血統支配率
    pub fn calc_dominance(&self, target_blood_num: u32) -> Option<DominanceStats> {
        if target_blood_num == NULL_BLOOD_NUM {
            return None;
        }
        let target_entry = self.blood_entries.get(target_blood_num as usize)?;
        let target_name = self.resolve_blood_name(target_blood_num)?;

        let (father_blood_num, father_name) =
            if target_entry.father_num != NULL_BLOOD_NUM && target_entry.father_num != target_blood_num {
                match self.resolve_blood_name(target_entry.father_num) {
                    Some(fname) => (Some(target_entry.father_num), Some(fname)),
                    None => (None, None),
                }
            } else {
                (None, None)
            };

        let mut sire_total_hyo = [0u32; 3];
        let mut sire_hit_hyo = [0u32; 3];
        let mut sire_total_num = [0u32; 3];
        let mut sire_hit_num = [0u32; 3];

        for s in &self.active_sires {
            sire_total_hyo[s.area] += s.tanetsuke;
            sire_total_num[s.area] += 1;
            if self.is_in_paternal_line(s.blood_num, target_blood_num) {
                sire_hit_hyo[s.area] += s.tanetsuke;
                sire_hit_num[s.area] += 1;
            }
        }

        let mut dam_total_num = [0u32; 3];
        let mut dam_hit_num = [0u32; 3];
        for d in &self.active_dams {
            dam_total_num[d.area] += 1;
            if self.is_in_paternal_line(d.father_blood_num, target_blood_num) {
                dam_hit_num[d.area] += 1;
            }
        }

        let mut race_total_num = [0u32; 3];
        let mut race_hit_num = [0u32; 3];
        for r in &self.active_races {
            race_total_num[r.area] += 1;
            if self.is_in_paternal_line(r.father_blood_num, target_blood_num) {
                race_hit_num[r.area] += 1;
            }
        }

        let mut area_dom = [0.0f64; 3];
        for a in 0..3 {
            let hyo_p = pct(sire_hit_hyo[a], sire_total_hyo[a]);
            let snum_p = pct(sire_hit_num[a], sire_total_num[a]);
            let dnum_p = pct(dam_hit_num[a], dam_total_num[a]);
            let rnum_p = pct(race_hit_num[a], race_total_num[a]);
            area_dom[a] = (hyo_p + snum_p + dnum_p + rnum_p) / 4.0;
        }
        let world = (area_dom[0] + area_dom[1] + area_dom[2]) / 3.0;

        Some(DominanceStats {
            target_blood_num,
            target_name,
            father_blood_num,
            father_name,
            jp: area_dom[0],
            us: area_dom[1],
            eu: area_dom[2],
            world,
            sire_count: sire_hit_num,
            dam_count: dam_hit_num,
            race_count: race_hit_num,
        })
    }
}

/// 沿母系最多追溯 10 代解析所屬牝系等級（0=無/純My牝系, 1=主流牝系, 2=名牝系）與名稱
fn resolve_mare_info(
    blood_entries: &[BloodEntry],
    mare_lines: &[MareLineEntry],
    mares: &[MareEntry],
    start_blood_num: u32,
) -> (u8, String) {
    if start_blood_num == NULL_BLOOD_NUM || mare_lines.is_empty() || mares.is_empty() {
        return (0, String::new());
    }
    let mut cur_blood = start_blood_num;
    for _ in 0..=10 {
        let Some(b) = blood_entries.get(cur_blood as usize) else {
            break;
        };
        if b.mare_line_num < NULL_MARE_LINE_NUM {
            if let Some(ml) = mare_lines.get(b.mare_line_num as usize) {
                let rank = if ml.mare_num_1 < MY_MARE_START_NUM {
                    match mares.get(ml.mare_num_1 as usize) {
                        Some(m) if m.meihin => 2,
                        Some(_) => 1,
                        None => 0,
                    }
                } else {
                    0
                };
                let disp_id = if ml.mare_num_2 == NULL_MARE_NUM {
                    ml.mare_num_1
                } else {
                    ml.mare_num_2
                };
                let name = mares
                    .get(disp_id as usize)
                    .filter(|m| !m.name.is_empty())
                    .map(|m| format!("{}系", m.name))
                    .unwrap_or_default();
                return (rank, name);
            }
            return (0, String::new());
        }
        if b.mother_num == NULL_BLOOD_NUM || b.mother_num == cur_blood {
            break;
        }
        cur_blood = b.mother_num;
    }
    (0, String::new())
}

// ----------------------------------------------------------------------------
// 數值轉繁體中文標籤
// ----------------------------------------------------------------------------

pub fn factor_label_zh(code: u32) -> &'static str {
    match code {
        0 => "速",
        1 => "耐",
        2 => "力",
        3 => "瞬",
        4 => "根",
        5 => "柔",
        6 => "早熟",
        7 => "晚成",
        8 => "氣難",
        _ => "",
    }
}

pub fn format_factors_zh(left: u32, right: u32) -> String {
    let l = factor_label_zh(left);
    let r = factor_label_zh(right);
    match (l.is_empty(), r.is_empty()) {
        (true, true) => String::new(),
        (false, true) => l.to_string(),
        (true, false) => r.to_string(),
        (false, false) => format!("{}/{}", l, r),
    }
}

pub fn sub_grade(v: u32) -> &'static str {
    const GRADES: [&str; 16] = [
        "G", "G+", "F", "F+", "E", "E+", "D", "D+", "C", "C+", "B", "B+", "A", "A+", "S", "S+",
    ];
    GRADES.get(v as usize).copied().unwrap_or("?")
}

pub fn turf_label_zh(v: u32) -> &'static str {
    match v {
        0 => "草地",
        1 => "泥地",
        2 => "萬能○",
        3 => "萬能",
        _ => "?",
    }
}

pub fn growth_type_zh(v: u32) -> &'static str {
    match v {
        0 => "早熟",
        1 => "普早",
        2 => "普遲",
        3 => "晚成",
        4 => "超晚",
        5 => "早鍋",
        6 => "普鍋",
        7 => "覺醒",
        _ => "?",
    }
}

pub fn growth_power_zh(v: u32) -> &'static str {
    match v {
        0 => "無",
        1 => "普",
        2 => "有",
        3 => "持續",
        _ => "?",
    }
}

pub fn running_style_zh(v: u32) -> &'static str {
    match v {
        0 => "大逃",
        1 => "領放",
        2 => "先行",
        3 => "居中",
        4 => "後追",
        5 => "自先",
        6 => "自差",
        7 => "自在",
        _ => "?",
    }
}

pub fn temperament_zh(v: u32) -> &'static str {
    match v {
        0 => "超激",
        1 => "激",
        2 => "暴躁",
        3 => "普通",
        4 => "溫順",
        _ => "?",
    }
}

// ----------------------------------------------------------------------------
// 光榮內部字碼解碼（對應 KoeiCode.cs）
// ----------------------------------------------------------------------------

fn is_koei_kana(b: u8) -> bool {
    (0x01..=0x56).contains(&b) || (0xA2..=0xAB).contains(&b) || (0xB6..=0xC5).contains(&b) || b == 0xFE
}

fn is_koei_english(b: u8) -> bool {
    (0x57..=0xA1).contains(&b) || (0xAC..=0xB4).contains(&b) || b == 0xFD
}

fn decode_koei_byte(b: u8) -> Option<char> {
    match b {
        0x00 => None,
        0x01..=0x54 => char::from_u32(0x30A1 + (b as u32 - 1)),
        0x55 => Some('ヵ'),
        0x56 => Some('ヶ'),
        0x57..=0x60 => Some((b'0' + (b - 0x57)) as char),
        0x61..=0x6A => Some((b'0' + (b - 0x61)) as char),
        0x6B..=0x84 => Some((b'A' + (b - 0x6B)) as char),
        0x85..=0x9E => Some((b'a' + (b - 0x85)) as char),
        0x9F => Some(' '),
        0xA0 => Some('\''),
        0xA1 => Some('.'),
        0xA2..=0xAB => char::from_u32(0x2160 + (b as u32 - 0xA2)),
        0xAC..=0xB4 => char::from_u32(0x2460 + (b as u32 - 0xAC)),
        0xB5 => Some(' '),
        0xB6 => Some('第'),
        0xB7 => Some('一'),
        0xB8 => Some('二'),
        0xB9 => Some('三'),
        0xBA => Some('四'),
        0xBB => Some('五'),
        0xBC => Some('六'),
        0xBD => Some('七'),
        0xBE => Some('八'),
        0xBF => Some('九'),
        0xC0 => Some('十'),
        0xC1 => Some('壱'),
        0xC2 => Some('弐'),
        0xC3 => Some('参'),
        0xC4 => Some('拾'),
        0xC5 => Some('☆'),
        0xFD => Some('-'),
        0xFE => Some('ー'),
        _ => None,
    }
}

fn decode_koei_str(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if b == 0 {
            break;
        }
        if let Some(ch) = decode_koei_byte(b) {
            out.push(ch);
        }
    }
    out
}

fn resolve_name(names: &HashMap<u32, NameEntry>, left: u32, right: u32, prefer_en: bool) -> String {
    let l = names.get(&left);
    let r = if right != NULL_NAME_NUM { names.get(&right) } else { None };

    let use_en = prefer_en && l.is_some_and(|e| !e.is_user && !e.english.is_empty()) && r.map_or(true, |e| !e.is_user);

    let mut out = match l {
        Some(e) if use_en => e.english.clone(),
        Some(e) => e.kana.clone(),
        None => format!("(#{})", left),
    };

    if right != NULL_NAME_NUM {
        if let Some(re) = r {
            if use_en {
                let no_space = out.ends_with('.')
                    || out.ends_with('-')
                    || re.english.starts_with(' ')
                    || re.english.chars().next().is_some_and(|c| c.is_lowercase());
                if !no_space && !re.english.is_empty() {
                    out.push(' ');
                }
                out.push_str(&re.english);
            } else {
                out.push_str(&re.kana);
            }
        }
    }
    out
}

// ----------------------------------------------------------------------------
// 一次快照讀取遊戲記憶體
// ----------------------------------------------------------------------------

#[cfg(target_os = "windows")]
pub fn read_wp8_snapshot(ver: GameVersion) -> Result<Wp8Snapshot, String> {
    let addr = VersionAddresses::for_version(ver);
    let reader = ProcessReader::open_wp8()?;

    let year = reader.read_u16(addr.current_year_addr)?;
    let week_byte = reader.read_u8(addr.current_week_addr)?;
    let month = (week_byte & 0x0F) + 1;
    let week = (week_byte >> 4) + 1;

    let current_char_id = reader
        .read_u32(addr.current_char_ptr)
        .ok()
        .filter(|&p1| p1 >= 0x0010_0000)
        .and_then(|p1| reader.read_u32(p1 + 0xC0).ok())
        .filter(|&p2| p2 >= 0x0010_0000)
        .and_then(|p2| reader.read_u16(p2 + 0x60).ok())
        .map(u32::from)
        .unwrap_or(0);

    // 1. 建立馬名對照表（系統名 + 玩家自訂名）
    let mut name_map: HashMap<u32, NameEntry> = HashMap::with_capacity(30_000);
    let sys_raw = reader.read_table(addr.sys_name_table)?;
    for (i, rec) in sys_raw.chunks_exact(addr.sys_name_table.rec_size).enumerate() {
        let kana_bytes: Vec<u8> = rec[0..31].iter().copied().filter(|&b| is_koei_kana(b)).collect();
        let en_bytes: Vec<u8> = rec[31..62].iter().copied().filter(|&b| is_koei_english(b)).collect();
        name_map.insert(
            i as u32,
            NameEntry {
                kana: decode_koei_str(&kana_bytes),
                english: decode_koei_str(&en_bytes),
                is_user: false,
            },
        );
    }

    if let Ok(user_raw) = reader.read_table(addr.user_name_table) {
        for (i, rec) in user_raw.chunks_exact(addr.user_name_table.rec_size).enumerate() {
            if rec[0] != 0 {
                let text = decode_koei_str(rec);
                name_map.insert(
                    USER_NAME_START + i as u32,
                    NameEntry {
                        kana: text.clone(),
                        english: text,
                        is_user: true,
                    },
                );
            }
        }
    }

    // 史實馬名索引表（供幼駒顯示史實名）
    let shizitsu_raw = reader.read_table(addr.shizitsu_name_table).unwrap_or_default();
    let get_shizitsu_name_id = |idx: u32| -> Option<u32> {
        let off = idx as usize * 2;
        if off + 2 <= shizitsu_raw.len() {
            let v = u16::from_le_bytes([shizitsu_raw[off], shizitsu_raw[off + 1]]) as u32;
            if v != NULL_NAME_NUM {
                return Some(v);
            }
        }
        None
    };

    // 2. 讀取能力表、血統表、系統表、牝系表、100選與 Dream Match 表
    let abl_raw = reader.read_table(addr.abl_table)?;
    let get_abl = |idx: u32| -> Option<HorseAbility> {
        if idx == NULL_ABILITY_NUM {
            return None;
        }
        let off = idx as usize * addr.abl_table.rec_size;
        if off + addr.abl_table.rec_size <= abl_raw.len() {
            Some(HorseAbility::from_bytes(&abl_raw[off..off + addr.abl_table.rec_size]))
        } else {
            None
        }
    };

    let blood_raw = reader.read_table(addr.blood_table)?;
    let blood_entries: Vec<BloodEntry> = blood_raw
        .chunks_exact(addr.blood_table.rec_size)
        .map(|rec| {
            let w0 = u32_at(rec, 0);
            let w1 = u32_at(rec, 1);
            let w2 = u32_at(rec, 2);
            let w4 = u32_at(rec, 4);
            let w5 = u32_at(rec, 5);
            BloodEntry {
                display_en: bits(w0, 31, 1) == 1,
                family_line_num: bits(w1, 1, 0xFF),
                factor_left: bits(w1, 24, 0x0F),
                factor_right: bits(w1, 28, 0x0F),
                mare_line_num: w2,
                name_left: bits(w4, 0, 0xFFFF),
                name_right: bits(w4, 16, 0xFFFF),
                father_num: bits(w5, 0, 0xFFFF),
                mother_num: bits(w5, 16, 0xFFFF),
            }
        })
        .collect();

    // 牝系圖表與牝系表
    let mare_lines: Vec<MareLineEntry> = reader
        .read_table(addr.mare_line_table)
        .map(|raw| {
            raw.chunks_exact(addr.mare_line_table.rec_size)
                .map(|rec| MareLineEntry {
                    mare_num_1: u32_at(rec, 0),
                    mare_num_2: u32_at(rec, 1),
                })
                .collect()
        })
        .unwrap_or_default();

    let mares: Vec<MareEntry> = reader
        .read_table(addr.mare_table)
        .map(|raw| {
            raw.chunks_exact(addr.mare_table.rec_size)
                .map(|rec| {
                    let w1 = u32_at(rec, 1);
                    let meihin = bits(w1, 14, 0x01) == 1;
                    let name = decode_sjis_zstr(&rec[264 * 4..277 * 4]);
                    MareEntry { meihin, name }
                })
                .collect()
        })
        .unwrap_or_default();

    // 歷代名馬 100 選（直接位址，每筆 0xDC bytes，馬名位於 byte 9..18）
    let mut hyaku_ranks: HashMap<String, u32> = HashMap::with_capacity(100);
    if let Ok(hyaku_raw) = reader.read_direct_table(addr.hyaku_table) {
        for (i, rec) in hyaku_raw.chunks_exact(addr.hyaku_table.rec_size).enumerate() {
            let kname = decode_koei_str(&rec[9..18]);
            if !kname.is_empty() {
                hyaku_ranks.entry(kname).or_insert((i + 1) as u32);
            }
        }
    }

    // Dream Match 歷代勝馬（直接位址，每筆 0x10 bytes，byte 2 bit 4 = 所有馬旗標，byte 3..16 = 馬名）
    let mut dmatch_winners: HashSet<String> = HashSet::new();
    if let Ok(dm_raw) = reader.read_direct_table(addr.dmatch_table) {
        for rec in dm_raw.chunks_exact(addr.dmatch_table.rec_size) {
            if ((rec[2] >> 4) & 0x01) == 1 {
                let kname = decode_koei_str(&rec[3..16]);
                if !kname.is_empty() {
                    dmatch_winners.insert(kname);
                }
            }
        }
    }

    // 系統表
    let fline_raw = reader.read_table(addr.family_line_table)?;
    let mut family_lines: Vec<FamilyLineEntry> = fline_raw
        .chunks_exact(addr.family_line_table.rec_size)
        .enumerate()
        .map(|(i, rec)| {
            let w0 = u32_at(rec, 0);
            let w1 = u32_at(rec, 1);
            let parent_line_num = bits(w0, 0, 0xFF);
            let attr = bits(w0, 8, 0x03);
            let founder_blood_num = bits(w0, 16, 0xFFFF);
            let share = [bits(w1, 0, 0x3FF), bits(w1, 10, 0x3FF), bits(w1, 20, 0x3FF)];

            let name = decode_koei_str(&rec[28..42]);
            let mut nicks = Vec::new();
            if !name.is_empty() {
                for word_idx in 2..=6 {
                    let w = u32_at(rec, word_idx);
                    for shift in [0u32, 16u32] {
                        let n_num = bits(w, shift, 0xFF);
                        let n_share = bits(w, shift + 8, 0xFF);
                        if n_num < NULL_FAMILY_LINE_NUM && (n_share > 0 || n_num != 0) {
                            nicks.push(n_num);
                        }
                    }
                }
            }

            FamilyLineEntry {
                id: i as u32,
                parent_line_num,
                root_parent_num: i as u32,
                attr,
                founder_blood_num,
                share,
                sire_count: [0; 3],
                sire_pct: [0.0; 3],
                nicks,
                name,
            }
        })
        .collect();

    // 解析每個系統最上層的親系統編號（對應 FamilyLineInfo.cs）
    let fline_count = family_lines.len();
    for i in 0..fline_count {
        let mut cur = i as u32;
        for _ in 0..fline_count {
            let Some(entry) = family_lines.get(cur as usize) else {
                break;
            };
            let p = entry.parent_line_num;
            if p == cur || p >= NULL_FAMILY_LINE_NUM || (p as usize) >= fline_count {
                break;
            }
            cur = p;
        }
        family_lines[i].root_parent_num = cur;
    }

    // 建立大種牡馬因子（親系統始祖）與名種牡馬因子（子系統始祖）索引
    let mut great_sire_founders = HashSet::new();
    let mut famous_sire_founders = HashSet::new();
    for fl in &family_lines {
        if fl.name.is_empty() || fl.founder_blood_num == NULL_BLOOD_NUM {
            continue;
        }
        if fl.parent_line_num == fl.id {
            great_sire_founders.insert(fl.founder_blood_num);
        } else {
            famous_sire_founders.insert(fl.founder_blood_num);
        }
    }
    for &g in &great_sire_founders {
        famous_sire_founders.remove(&g);
    }

    let lookup_blood_name = |blood_idx: u32, prefer_display: bool| -> String {
        if blood_idx == NULL_BLOOD_NUM {
            return String::new();
        }
        let Some(b) = blood_entries.get(blood_idx as usize) else {
            return String::new();
        };
        if b.name_left == NULL_NAME_NUM {
            return String::new();
        }
        resolve_name(&name_map, b.name_left, b.name_right, prefer_display && b.display_en)
    };

    let lookup_line_names = |lines: &[FamilyLineEntry], line_num: u32| -> (String, String) {
        if line_num >= NULL_FAMILY_LINE_NUM {
            return (String::new(), String::new());
        }
        let Some(sub) = lines.get(line_num as usize) else {
            return (String::new(), String::new());
        };
        let sub_name = if sub.name.is_empty() {
            String::new()
        } else {
            let attr = sub.attr_label_zh();
            if attr.is_empty() {
                format!("{}系", sub.name)
            } else {
                format!("{}系({})", sub.name, attr)
            }
        };
        let parent_name = lines
            .get(sub.root_parent_num as usize)
            .filter(|p| !p.name.is_empty())
            .map(|p| format!("{}系", p.name))
            .unwrap_or_default();
        (sub_name, parent_name)
    };

    let lookup_line_ids = |lines: &[FamilyLineEntry], line_num: u32| -> (Option<u32>, Option<u32>) {
        if line_num >= NULL_FAMILY_LINE_NUM {
            return (None, None);
        }
        lines
            .get(line_num as usize)
            .filter(|fl| !fl.name.is_empty())
            .map(|fl| (Some(fl.id), Some(fl.root_parent_num)))
            .unwrap_or((None, None))
    };

    // 3. 讀取種公馬與繁殖母馬
    let sire_raw = reader.read_table(addr.sire_table)?;
    let mut sire_blood_ids = Vec::with_capacity(addr.sire_table.rec_count);
    let mut sire_horses = Vec::new();
    let mut active_sires = Vec::new();
    let mut area_sire_totals = [0u32; 3];
    let mut triple_crown_keys: HashSet<(String, Option<u32>, Option<u32>)> = HashSet::new();

    for (i, rec) in sire_raw.chunks_exact(addr.sire_table.rec_size).enumerate() {
        let w0 = u32_at(rec, 0);
        let w2 = u32_at(rec, 2);
        let w3 = u32_at(rec, 3);
        let w18 = u32_at(rec, 18);
        let w8 = u32_at(rec, 8);
        let w9 = u32_at(rec, 9);
        let breed_career_years = bits(w0, 27, 0x1F);
        let kachikuras = [
            bits(w8, 0, 0x0FFF),
            bits(w8, 12, 0x0FFF),
            bits(w9, 0, 0x0FFF),
            bits(w9, 12, 0x0FFF),
        ];
        let is_triple_crown = kachikuras.iter().any(|&k| is_sankan_race_id(k));
        let has_major_win = kachikuras.iter().any(|&k| k != 0x0FFF);
        let tanetsuke = bits(w0, 20, 0x7F);
        let abl_num = bits(w2, 0, 0x7FFF);
        let intai = bits(w2, 30, 0x03);
        let age = bits(w3, 20, 0x3F);
        let blood_num = bits(w18, 0, 0xFFFF);
        sire_blood_ids.push(blood_num);

        let Some(abl) = get_abl(abl_num) else {
            continue;
        };
        let area = area_from_bokuzyou(abl.bokuzyou);
        let Some(blood) = blood_entries.get(blood_num as usize) else {
            continue;
        };

        if intai == 0 {
            active_sires.push(ActiveSireStat {
                blood_num,
                area,
                tanetsuke,
            });
            area_sire_totals[area] += 1;
            if let Some(fl) = family_lines.get_mut(blood.family_line_num as usize) {
                fl.sire_count[area] += 1;
            }
        }

        let name = resolve_name(&name_map, blood.name_left, blood.name_right, blood.display_en);
        let kana_name = resolve_name(&name_map, blood.name_left, blood.name_right, false);
        let hyaku_rank = hyaku_ranks.get(&kana_name).copied().unwrap_or(0);
        let is_dmatch_winner = dmatch_winners.contains(&kana_name);
        if is_triple_crown {
            triple_crown_keys.insert((
                kana_name,
                (blood.father_num != NULL_BLOOD_NUM).then_some(blood.father_num),
                (blood.mother_num != NULL_BLOOD_NUM).then_some(blood.mother_num),
            ));
        }

        let (mare_rank, mare_line_name) = resolve_mare_info(&blood_entries, &mare_lines, &mares, blood_num);

        let is_retired = intai == 1 || intai == 2;
        let kodashi = abl.kodashi;
        let breeding_tag = abl.special_breeding_tag();
        let (family_line_name, parent_line_name) = lookup_line_names(&family_lines, blood.family_line_num);
        let (sub_line_id, root_parent_line_id) = lookup_line_ids(&family_lines, blood.family_line_num);
        let factors_text = format_factors_zh(blood.factor_left, blood.factor_right);
        let (inherit_attr, inherit_from_father) =
            calc_inherit_attr(&blood_entries, &family_lines, blood.father_num, blood.mother_num);

        sire_horses.push(HorseRow {
            id: i as u32,
            blood_num: Some(blood_num),
            father_blood_num: (blood.father_num != NULL_BLOOD_NUM).then_some(blood.father_num),
            mother_blood_num: (blood.mother_num != NULL_BLOOD_NUM).then_some(blood.mother_num),
            sub_line_id,
            root_parent_line_id,
            category: HorseCategory::Sire,
            name,
            father_name: lookup_blood_name(blood.father_num, true),
            mother_name: lookup_blood_name(blood.mother_num, true),
            is_player_owned: is_player_farm(abl.bokuzyou),
            is_retired,
            age,
            gender_zh: "牡",
            area,
            family_line_name,
            parent_line_name,
            mare_line_name,
            mare_rank,
            hyaku_rank,
            is_dmatch_winner,
            inherit_attr,
            inherit_from_father,
            stud_fee: tanetsuke * 50,
            dam_price: 0,
            breed_career_years,
            is_triple_crown,
            has_major_win,
            factors_text,
            breeding_tag,
            abl,
            growth_prog: 0,
            lifespan: 0,
            fatigue: 0,
            condition: 0,
            extra_note: format!("子出 {}", kodashi),
            raw_rec_words: (0..19).map(|idx| u32_at(rec, idx)).collect(),
        });
    }

    // 計算各系統於日／美／歐的現役種公馬占比（無條件捨去至小數第 1 位，對齊 FamilyLineInfo.cs）
    for fl in &mut family_lines {
        for a in 0..3 {
            if area_sire_totals[a] > 0 {
                let raw = (fl.sire_count[a] as f64 / area_sire_totals[a] as f64) * 100.0;
                fl.sire_pct[a] = (raw * 10.0).floor() / 10.0;
            }
        }
    }

    let dam_raw = reader.read_table(addr.dam_table)?;
    let mut dam_blood_ids = Vec::with_capacity(addr.dam_table.rec_count);
    let mut dam_horses = Vec::new();
    let mut active_dams = Vec::new();

    for (i, rec) in dam_raw.chunks_exact(addr.dam_table.rec_size).enumerate() {
        let w0 = u32_at(rec, 0);
        let w1 = u32_at(rec, 1);
        let w2 = u32_at(rec, 2);
        let w3 = u32_at(rec, 3);
        let w11 = u32_at(rec, 11);
        let dam_price = bits(w0, 0, 0x3FF);
        let breed_career_years = bits(w1, 0, 0x1F);
        let kachikura = bits(w3, 0, 0x0FFF);
        let is_triple_crown = is_sankan_race_id(kachikura);
        let has_major_win = kachikura != 0x0FFF;
        let status = bits(w1, 14, 0x03);
        let intai = bits(w1, 16, 0x01);
        let age = bits(w1, 26, 0x1F);
        let abl_num = bits(w2, 0, 0x7FFF);
        let blood_num = bits(w11, 0, 0xFFFF);
        dam_blood_ids.push(blood_num);

        let Some(abl) = get_abl(abl_num) else {
            continue;
        };
        let Some(blood) = blood_entries.get(blood_num as usize) else {
            continue;
        };
        let area = area_from_bokuzyou(abl.bokuzyou);
        if intai == 0 {
            active_dams.push(ActiveDamStat {
                father_blood_num: blood.father_num,
                area,
            });
        }

        let name = resolve_name(&name_map, blood.name_left, blood.name_right, blood.display_en);
        let kana_name = resolve_name(&name_map, blood.name_left, blood.name_right, false);
        let hyaku_rank = hyaku_ranks.get(&kana_name).copied().unwrap_or(0);
        let is_dmatch_winner = dmatch_winners.contains(&kana_name);
        if is_triple_crown {
            triple_crown_keys.insert((
                kana_name,
                (blood.father_num != NULL_BLOOD_NUM).then_some(blood.father_num),
                (blood.mother_num != NULL_BLOOD_NUM).then_some(blood.mother_num),
            ));
        }
        let (mare_rank, mare_line_name) = resolve_mare_info(&blood_entries, &mare_lines, &mares, blood_num);

        let status_zh = match status {
            0 => "空胎",
            1 => "受胎",
            2 => "不受胎",
            _ => "未確認",
        };
        let breeding_tag = abl.special_breeding_tag();
        let (family_line_name, parent_line_name) = lookup_line_names(&family_lines, blood.family_line_num);
        let (sub_line_id, root_parent_line_id) = lookup_line_ids(&family_lines, blood.family_line_num);
        let factors_text = format_factors_zh(blood.factor_left, blood.factor_right);
        let (inherit_attr, inherit_from_father) =
            calc_inherit_attr(&blood_entries, &family_lines, blood.father_num, blood.mother_num);

        dam_horses.push(HorseRow {
            id: i as u32,
            blood_num: Some(blood_num),
            father_blood_num: (blood.father_num != NULL_BLOOD_NUM).then_some(blood.father_num),
            mother_blood_num: (blood.mother_num != NULL_BLOOD_NUM).then_some(blood.mother_num),
            sub_line_id,
            root_parent_line_id,
            category: HorseCategory::Dam,
            name,
            father_name: lookup_blood_name(blood.father_num, true),
            mother_name: lookup_blood_name(blood.mother_num, true),
            is_player_owned: is_player_farm(abl.bokuzyou),
            is_retired: intai != 0,
            age,
            gender_zh: "牝",
            area,
            family_line_name,
            parent_line_name,
            mare_line_name,
            mare_rank,
            hyaku_rank,
            is_dmatch_winner,
            inherit_attr,
            inherit_from_father,
            stud_fee: 0,
            dam_price,
            breed_career_years,
            is_triple_crown,
            has_major_win,
            factors_text,
            breeding_tag,
            abl,
            growth_prog: 0,
            lifespan: 0,
            fatigue: 0,
            condition: 0,
            extra_note: status_zh.to_string(),
            raw_rec_words: (0..12).map(|idx| u32_at(rec, idx)).collect(),
        });
    }

    let lookup_sire_name = |sire_idx: u32| -> String {
        sire_blood_ids
            .get(sire_idx as usize)
            .map(|&bid| lookup_blood_name(bid, false))
            .unwrap_or_default()
    };
    let lookup_dam_name = |dam_idx: u32| -> String {
        dam_blood_ids
            .get(dam_idx as usize)
            .map(|&bid| lookup_blood_name(bid, false))
            .unwrap_or_default()
    };

    // 4. 讀取現役競走馬
    let race_raw = reader.read_table(addr.race_table)?;
    let mut race_horses = Vec::new();
    let mut active_races = Vec::new();
    for (i, rec) in race_raw.chunks_exact(addr.race_table.rec_size).enumerate() {
        let w0 = u32_at(rec, 0);
        let w2 = u32_at(rec, 2);
        let w3 = u32_at(rec, 3);
        let w4 = u32_at(rec, 4);
        let w5 = u32_at(rec, 5);
        let w6 = u32_at(rec, 6);
        let w8 = u32_at(rec, 8);
        let w10 = u32_at(rec, 10);
        let w15 = u32_at(rec, 15);

        let abl_num = bits(w0, 0, 0x7FFF);
        let Some(abl) = get_abl(abl_num) else {
            continue;
        };

        let mother_num = bits(w2, 0, 0x3FFF);
        let gender = bits(w2, 31, 0x01);
        let zyumyou = bits(w3, 21, 0x7F);
        let age = bits(w3, 28, 0x07) + 2;
        let seichou = bits(w4, 0, 0x7F);
        let choushi = bits(w4, 21, 0x3F);
        let hirou = bits(w5, 0, 0x7F);
        let father_num = bits(w5, 13, 0x7FF);
        let intai = bits(w6, 2, 0x01);
        let owner = bits(w8, 20, 0xFFF);
        let senba = bits(w10, 31, 0x01);
        let name_left = bits(w15, 0, 0xFFFF);
        let name_right = bits(w15, 16, 0xFFFF);

        let area = area_from_bokuzyou(abl.bokuzyou);
        let father_blood_num = sire_blood_ids.get(father_num as usize).copied().unwrap_or(NULL_BLOOD_NUM);
        active_races.push(ActiveRaceStat { father_blood_num, area });

        let (family_line_name, parent_line_name) = blood_entries
            .get(father_blood_num as usize)
            .map(|b| lookup_line_names(&family_lines, b.family_line_num))
            .unwrap_or_default();
        let (sub_line_id, root_parent_line_id) = blood_entries
            .get(father_blood_num as usize)
            .map(|b| lookup_line_ids(&family_lines, b.family_line_num))
            .unwrap_or((None, None));

        let mother_blood_num = dam_blood_ids.get(mother_num as usize).copied().unwrap_or(NULL_BLOOD_NUM);
        let (mare_rank, mare_line_name) = resolve_mare_info(&blood_entries, &mare_lines, &mares, mother_blood_num);

        let is_jp = (abl.bokuzyou < 231 && abl.bokuzyou != 33 && abl.bokuzyou != 34) || owner == PLAYER_OWNER_ID;
        let name = resolve_name(&name_map, name_left, name_right, !is_jp);
        let kana_name = resolve_name(&name_map, name_left, name_right, false);
        let hyaku_rank = hyaku_ranks.get(&kana_name).copied().unwrap_or(0);
        let is_dmatch_winner = dmatch_winners.contains(&kana_name);
        let is_triple_crown = triple_crown_keys.contains(&(
            kana_name,
            (father_blood_num != NULL_BLOOD_NUM).then_some(father_blood_num),
            (mother_blood_num != NULL_BLOOD_NUM).then_some(mother_blood_num),
        ));

        let gender_zh = if senba == 1 && gender == 0 {
            "騸"
        } else if gender == 0 {
            "牡"
        } else {
            "牝"
        };
        let breeding_tag = abl.special_breeding_tag();
        let (inherit_attr, inherit_from_father) =
            calc_inherit_attr(&blood_entries, &family_lines, father_blood_num, mother_blood_num);

        race_horses.push(HorseRow {
            id: i as u32,
            blood_num: None,
            father_blood_num: (father_blood_num != NULL_BLOOD_NUM).then_some(father_blood_num),
            mother_blood_num: (mother_blood_num != NULL_BLOOD_NUM).then_some(mother_blood_num),
            sub_line_id,
            root_parent_line_id,
            category: HorseCategory::Race,
            name,
            father_name: lookup_sire_name(father_num),
            mother_name: lookup_dam_name(mother_num),
            is_player_owned: owner == PLAYER_OWNER_ID,
            is_retired: intai != 0,
            age,
            gender_zh,
            area,
            family_line_name,
            parent_line_name,
            mare_line_name,
            mare_rank,
            hyaku_rank,
            is_dmatch_winner,
            inherit_attr,
            inherit_from_father,
            stud_fee: 0,
            dam_price: 0,
            breed_career_years: 0,
            is_triple_crown,
            has_major_win: false,
            factors_text: String::new(),
            breeding_tag,
            abl,
            growth_prog: seichou,
            lifespan: zyumyou,
            fatigue: hirou,
            condition: choushi,
            extra_note: format!("疲{} 調{}", hirou, choushi),
            raw_rec_words: Vec::new(),
        });
    }

    // 5. 讀取幼駒（0～1 歲）
    let child_raw = reader.read_table(addr.child_table)?;
    let mut child_horses = Vec::new();
    for (i, rec) in child_raw.chunks_exact(addr.child_table.rec_size).enumerate() {
        let w0 = u32_at(rec, 0);
        let w1 = u32_at(rec, 1);
        let w2 = u32_at(rec, 2);
        let w3 = u32_at(rec, 3);
        let w4 = u32_at(rec, 4);

        let abl_num = bits(w3, 0, 0x7FFF);
        let Some(abl) = get_abl(abl_num) else {
            continue;
        };

        let price = bits(w0, 0, 0x3FFF);
        let mother_num = bits(w0, 14, 0x3FFF);
        let age = bits(w0, 30, 0x01);
        let gender = bits(w0, 31, 0x01);
        let zyumyou = bits(w1, 24, 0x7F);
        let seichou = bits(w2, 10, 0x7F);
        let father_num = bits(w2, 19, 0x7FF);
        let owner = bits(w3, 15, 0xFFF);
        let shizitsu_num = bits(w4, 0, 0x3FFF);
        let fuda = bits(w4, 16, 0x07);

        let area = area_from_bokuzyou(abl.bokuzyou);
        let father_blood_num = sire_blood_ids.get(father_num as usize).copied().unwrap_or(NULL_BLOOD_NUM);
        let (family_line_name, parent_line_name) = blood_entries
            .get(father_blood_num as usize)
            .map(|b| lookup_line_names(&family_lines, b.family_line_num))
            .unwrap_or_default();
        let (sub_line_id, root_parent_line_id) = blood_entries
            .get(father_blood_num as usize)
            .map(|b| lookup_line_ids(&family_lines, b.family_line_num))
            .unwrap_or((None, None));

        let mother_blood_num = dam_blood_ids.get(mother_num as usize).copied().unwrap_or(NULL_BLOOD_NUM);
        let (mare_rank, mare_line_name) = resolve_mare_info(&blood_entries, &mare_lines, &mares, mother_blood_num);

        let mother_name = lookup_dam_name(mother_num);
        let birth_year = year.saturating_sub(age as u16);
        let name = if shizitsu_num != NULL_SHIZITSU_NUM {
            get_shizitsu_name_id(shizitsu_num)
                .map(|nid| resolve_name(&name_map, nid, NULL_NAME_NUM, false))
                .unwrap_or_else(|| format!("{}の{}", mother_name, birth_year))
        } else {
            format!("{}の{}", mother_name, birth_year)
        };

        let fuda_zh = match fuda {
            1 => "紅",
            2 => "銅",
            3 => "銀",
            4 => "金",
            _ => "",
        };
        let breeding_tag = abl.special_breeding_tag();
        let (inherit_attr, inherit_from_father) =
            calc_inherit_attr(&blood_entries, &family_lines, father_blood_num, mother_blood_num);

        child_horses.push(HorseRow {
            id: i as u32,
            blood_num: None,
            father_blood_num: (father_blood_num != NULL_BLOOD_NUM).then_some(father_blood_num),
            mother_blood_num: (mother_blood_num != NULL_BLOOD_NUM).then_some(mother_blood_num),
            sub_line_id,
            root_parent_line_id,
            category: HorseCategory::Child,
            name,
            father_name: lookup_sire_name(father_num),
            mother_name,
            is_player_owned: owner == PLAYER_OWNER_ID || is_player_farm(abl.bokuzyou),
            is_retired: false,
            age,
            gender_zh: if gender == 0 { "牡" } else { "牝" },
            area,
            family_line_name,
            parent_line_name,
            mare_line_name,
            mare_rank,
            hyaku_rank: 0,
            is_dmatch_winner: false,
            inherit_attr,
            inherit_from_father,
            stud_fee: 0,
            dam_price: 0,
            breed_career_years: 0,
            is_triple_crown: false,
            has_major_win: false,
            factors_text: String::new(),
            breeding_tag,
            abl,
            growth_prog: seichou,
            lifespan: zyumyou,
            fatigue: 0,
            condition: 0,
            extra_note: if fuda_zh.is_empty() {
                format!("{}萬", price * 100)
            } else {
                format!("{}札 {}萬", fuda_zh, price * 100)
            },
            raw_rec_words: Vec::new(),
        });
    }

    Ok(Wp8Snapshot {
        year,
        month,
        week,
        current_char_id,
        race_horses,
        child_horses,
        sire_horses,
        dam_horses,
        name_map,
        blood_entries,
        family_lines,
        great_sire_founders,
        famous_sire_founders,
        active_sires,
        active_dams,
        active_races,
    })
}

#[inline]
fn set_bits(word: u32, shift: u32, mask: u32, val: u32) -> u32 {
    (word & !(mask << shift)) | ((val & mask) << shift)
}

/// 修改現役競走馬的疲勞（0~127）、競爭壽命（0~127）、狀態（0~63）與狀態趨勢向上
#[cfg(target_os = "windows")]
pub fn write_race_horse_status(
    ver: GameVersion,
    horse_id: u32,
    fatigue: Option<u32>,
    lifespan: Option<u32>,
    condition: Option<u32>,
    cond_up: bool,
) -> Result<(), String> {
    let addr = VersionAddresses::for_version(ver);
    let rw = ProcessReader::open_wp8_rw()?;
    let rec_addr = rw.table_record_addr(addr.race_table, horse_id)?;

    if let Some(val) = lifespan {
        let off = rec_addr + 12;
        let w3 = rw.read_u32(off)?;
        rw.write_u32(off, set_bits(w3, 21, 0x7F, val.min(127)))?;
    }

    if condition.is_some() || cond_up {
        let off = rec_addr + 16;
        let mut w4 = rw.read_u32(off)?;
        let cur_status = bits(w4, 30, 0x03);
        if cond_up && cur_status != 3 {
            w4 = set_bits(w4, 30, 0x03, 2);
        }
        if let Some(val) = condition {
            w4 = set_bits(w4, 21, 0x3F, val.min(63));
        }
        rw.write_u32(off, w4)?;
    }

    if let Some(val) = fatigue {
        let off = rec_addr + 20;
        let w5 = rw.read_u32(off)?;
        rw.write_u32(off, set_bits(w5, 0, 0x7F, val.min(127)))?;
    }

    Ok(())
}

/// 修改幼駒的競爭壽命（0~127）
#[cfg(target_os = "windows")]
pub fn write_child_horse_lifespan(ver: GameVersion, horse_id: u32, lifespan: u32) -> Result<(), String> {
    let addr = VersionAddresses::for_version(ver);
    let rw = ProcessReader::open_wp8_rw()?;
    let rec_addr = rw.table_record_addr(addr.child_table, horse_id)?;

    let off = rec_addr + 4;
    let w1 = rw.read_u32(off)?;
    rw.write_u32(off, set_bits(w1, 24, 0x7F, lifespan.min(127)))
}

/// 清理光榮對話緩衝內的控制碼並完整保留 Shift-JIS 雙位元組漢字
fn clean_wp8_dialogue_bytes(raw: &[u8]) -> Vec<u8> {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let slice = &raw[..end];
    let mut out = Vec::with_capacity(slice.len());
    let mut i = 0;

    while i < slice.len() {
        let b = slice[i];
        // Shift-JIS 雙位元組字元（避免漢字第二碼碰巧為 0x92 / 0x8A 時被誤濾）
        if ((0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b)) && i + 1 < slice.len() {
            out.push(b);
            out.push(slice[i + 1]);
            i += 2;
            continue;
        }
        // 光榮控制碼：(0x15, 0x92) 與 (0x11, 0x8A)
        if i + 1 < slice.len() && ((b == 0x15 && slice[i + 1] == 0x92) || (b == 0x11 && slice[i + 1] == 0x8A)) {
            i += 2;
            continue;
        }
        // 保留換行與一般字元，濾除 0x1F (31) 等控制碼
        if b == b'\n' || b >= 0x20 {
            out.push(b);
        }
        i += 1;
    }
    out
}

#[derive(Clone, Debug)]
pub struct DialogueHit {
    pub addr: u32,
    pub text: String,
}

#[derive(Clone)]
struct DialogueEntry {
    text: String,
    hiragana_count: usize,
    jp_count: usize,
}

#[derive(Default)]
pub struct DialogueWatcher {
    initialized: bool,
    last_raw_block: Vec<u8>,
    prev_entries: HashMap<u32, DialogueEntry>,
    last_active_addr: Option<u32>,
    last_emitted_text: String,
}

#[inline]
fn is_sjis_lead(b: u8) -> bool {
    (0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b)
}

#[inline]
fn is_sjis_trail(b: u8) -> bool {
    (0x40..=0x7E).contains(&b) || (0x80..=0xFC).contains(&b)
}

#[inline]
fn is_koei_ctrl2(slice: &[u8], i: usize) -> bool {
    i + 1 < slice.len() && ((slice[i] == 0x15 && slice[i + 1] == 0x92) || (slice[i] == 0x11 && slice[i + 1] == 0x8A))
}

fn is_clean_sjis_segment(slice: &[u8]) -> bool {
    let mut i = 0;
    let mut invalid = 0usize;
    let mut valid_units = 0usize;

    while i < slice.len() {
        let b = slice[i];
        if is_sjis_lead(b) && i + 1 < slice.len() && is_sjis_trail(slice[i + 1]) {
            valid_units += 1;
            i += 2;
            continue;
        }
        if is_koei_ctrl2(slice, i) {
            i += 2;
            continue;
        }
        if b == 0x1F || b == b'\n' || b == b'\r' {
            i += 1;
            continue;
        }
        if (0x20..=0x7E).contains(&b) {
            valid_units += 1;
        } else {
            invalid += 1;
        }
        i += 1;
    }

    valid_units >= 4 && invalid * 5 <= valid_units
}

#[cfg(target_os = "windows")]
fn extract_dialogue_entries(buf: &[u8], base_addr: u32) -> HashMap<u32, DialogueEntry> {
    let mut out = HashMap::new();
    let mut i = 0usize;
    let n = buf.len();

    while i < n {
        if buf[i] == 0 {
            i += 1;
            continue;
        }
        let end = buf[i..].iter().position(|&b| b == 0).map(|p| i + p).unwrap_or(n);
        let seg = &buf[i..end];

        // 跳過前段非字串控制位元組直到合法 Shift-JIS / ASCII 起點
        let mut rel = 0usize;
        while rel < seg.len() {
            let b = seg[rel];
            if is_koei_ctrl2(seg, rel)
                || (is_sjis_lead(b) && rel + 1 < seg.len() && is_sjis_trail(seg[rel + 1]))
                || (0x20..=0x7E).contains(&b)
            {
                break;
            }
            rel += 1;
        }

        if rel < seg.len() {
            let cand_raw = &seg[rel..];
            if cand_raw.len() >= 8 && is_clean_sjis_segment(cand_raw) {
                let cleaned = clean_wp8_dialogue_bytes(cand_raw);
                if cleaned.len() >= 8 {
                    let text = decode_sjis_zstr(&cleaned).trim().to_string();
                    if !text.is_empty() && !text.contains('\u{FFFD}') {
                        let hiragana_count = text.chars().filter(|c| ('\u{3040}'..='\u{309F}').contains(c)).count();
                        let kata_kanji_count = text
                            .chars()
                            .filter(|c| ('\u{30A0}'..='\u{30FF}').contains(c) || ('\u{4E00}'..='\u{9FFF}').contains(c))
                            .count();
                        let jp_count = hiragana_count + kata_kanji_count;
                        if jp_count >= 4 && (hiragana_count >= 1 || jp_count >= 6) {
                            out.insert(
                                base_addr + (i + rel) as u32,
                                DialogueEntry {
                                    text,
                                    hiragana_count,
                                    jp_count,
                                },
                            );
                        }
                    }
                }
            }
        }
        i = end + 1;
    }

    out
}

impl DialogueWatcher {
    /// 重設基準快照（切換自動監聽開關時呼叫）
    pub fn reset(&mut self) {
        self.initialized = false;
        self.last_raw_block.clear();
        self.prev_entries.clear();
        self.last_emitted_text.clear();
    }

    fn pick_best_entry<'a>(
        entries: impl Iterator<Item = (u32, &'a DialogueEntry)>,
        last_active_addr: Option<u32>,
        hint_addr: u32,
    ) -> Option<DialogueHit> {
        entries
            .max_by_key(|(addr, e)| {
                let is_active = last_active_addr == Some(*addr);
                let near_hint = addr.abs_diff(hint_addr) <= 0x40;
                (e.hiragana_count > 0, e.jp_count, is_active, near_hint)
            })
            .map(|(addr, e)| DialogueHit {
                addr,
                text: e.text.clone(),
            })
    }

    /// 讀取整個對話記憶體區間並自動差分定位最新日文對話
    /// - `from_auto = true`：首次只建立基準不誤翻舊字；之後只要任一位址出現新日文即自動回傳
    /// - `from_auto = false`：優先回傳剛變動的對話，若無變動則回傳目前活躍／最可能的對話
    #[cfg(target_os = "windows")]
    pub fn poll(&mut self, ver: GameVersion, from_auto: bool) -> Result<Option<DialogueHit>, String> {
        let va = VersionAddresses::for_version(ver);
        let (start_addr, end_addr) = va.text_scan_range;
        let total_len = (end_addr - start_addr) as usize;
        let reader = ProcessReader::open_wp8()?;

        // 優先整塊 32 KB 一次讀取；若邊界頁未配置則退回逐頁讀取
        let raw = match reader.read_bytes(start_addr, total_len) {
            Ok(b) => b,
            Err(_) => {
                let mut merged = vec![0u8; total_len];
                let mut off = 0usize;
                while off < total_len {
                    let chunk = (total_len - off).min(0x1000);
                    if let Ok(page) = reader.read_bytes(start_addr + off as u32, chunk) {
                        merged[off..off + chunk].copy_from_slice(&page);
                    }
                    off += chunk;
                }
                merged
            }
        };

        // 原始位元組完全未變動：自動模式零成本直接結束；手動模式直接沿用目前活躍句
        if self.initialized && raw == self.last_raw_block {
            if from_auto {
                return Ok(None);
            }
            return Ok(self.pick_current_fallback(va.text_buf_addr));
        }

        let curr_entries = extract_dialogue_entries(&raw, start_addr);

        // 自動模式首次建立基準快照，避免一開始把記憶體殘留舊字當新對話翻譯
        if !self.initialized {
            self.initialized = true;
            self.last_raw_block = raw;
            self.prev_entries = curr_entries;
            if from_auto {
                return Ok(None);
            }
            let hit = self.pick_current_fallback(va.text_buf_addr);
            if let Some(h) = &hit {
                self.last_active_addr = Some(h.addr);
                self.last_emitted_text = h.text.clone();
            }
            return Ok(hit);
        }

        // 找出所有相對於前一次快照「新增或內容變動」的位址
        let changed: Vec<(u32, &DialogueEntry)> = curr_entries
            .iter()
            .filter(|(addr, e)| self.prev_entries.get(addr).map(|old| old.text != e.text).unwrap_or(true))
            .filter(|(_, e)| !from_auto || e.text != self.last_emitted_text)
            .map(|(&addr, e)| (addr, e))
            .collect();

        let changed_hit = Self::pick_best_entry(changed.into_iter(), self.last_active_addr, va.text_buf_addr);

        self.last_raw_block = raw;
        self.prev_entries = curr_entries;

        if let Some(hit) = changed_hit {
            self.last_active_addr = Some(hit.addr);
            self.last_emitted_text = hit.text.clone();
            return Ok(Some(hit));
        }

        if from_auto {
            Ok(None)
        } else {
            Ok(self.pick_current_fallback(va.text_buf_addr))
        }
    }

    #[cfg(target_os = "windows")]
    fn pick_current_fallback(&self, hint_addr: u32) -> Option<DialogueHit> {
        if let Some(addr) = self.last_active_addr {
            if let Some(e) = self.prev_entries.get(&addr) {
                return Some(DialogueHit {
                    addr,
                    text: e.text.clone(),
                });
            }
        }
        for &cand in &[hint_addr, hint_addr.saturating_sub(0x10), 0x00DC_AA30] {
            if let Some(e) = self.prev_entries.get(&cand) {
                return Some(DialogueHit {
                    addr: cand,
                    text: e.text.clone(),
                });
            }
        }
        Self::pick_best_entry(
            self.prev_entries.iter().map(|(&a, e)| (a, e)),
            self.last_active_addr,
            hint_addr,
        )
    }

    #[cfg(not(target_os = "windows"))]
    pub fn poll(&mut self, _ver: GameVersion, _from_auto: bool) -> Result<Option<DialogueHit>, String> {
        Err("記憶體讀取僅支援 Windows".to_string())
    }
}
