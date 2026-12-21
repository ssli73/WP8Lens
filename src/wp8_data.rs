use crate::wp8_mem::{GameVersion, ProcessReader, VersionAddresses};
use std::collections::HashMap;

const NULL_ABILITY_NUM: u32 = 27_157;
const NULL_BLOOD_NUM: u32 = 43_000;
const NULL_NAME_NUM: u32 = 65_535;
const NULL_SHIZITSU_NUM: u32 = 13_000;
const USER_NAME_START: u32 = 22_500;
const PLAYER_OWNER_ID: u32 = 44;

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
    pub kodashi: u32,
    pub babatekisei: u32,
    pub seichougata: u32,
    pub seichouryoku: u32,
    pub kisyou: u32,
    pub senpou: u32,
    pub bokuzyou: u32,
    pub tokusei_mask: u32,
}

impl HorseAbility {
    fn from_bytes(raw: &[u8]) -> Self {
        let w0 = u32_at(raw, 0);
        let w1 = u32_at(raw, 1);
        let w2 = u32_at(raw, 2);
        let w3 = u32_at(raw, 3);
        let w4 = u32_at(raw, 4);
        let w6 = u32_at(raw, 6);

        Self {
            speed: bits(w0, 0, 0x7F),
            stamina: bits(w0, 7, 0x7F),
            kodashi: bits(w0, 16, 0x0F),
            babatekisei: bits(w1, 0, 0x03),
            seichougata: bits(w1, 2, 0x07),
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
        }
    }

    pub fn sub_total(&self) -> u32 {
        self.power
            + self.syunpatsu
            + self.konzyou
            + self.zyuunan
            + self.seishin
            + self.kashikosa
            + self.health
    }

    /// 計算適性距離區間（公尺）
    pub fn distance_range(&self) -> (u32, u32) {
        let basic = 1000.0 + self.stamina as f64 * 20.0;
        let pm = (self.stamina as f64 + 100.0) * (self.zyuunan as f64 * 25.0 + 75.0) / 100.0;
        let min_d = ((basic - pm) / 100.0).ceil() * 100.0;
        let max_d = ((basic + pm) / 100.0).floor() * 100.0;
        (min_d.max(1000.0) as u32, max_d.max(1000.0) as u32)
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
struct BloodEntry {
    display_en: bool,
    name_left: u32,
    name_right: u32,
    father_num: u32,
    mother_num: u32,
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

#[derive(Clone, Copy, PartialEq, Eq)]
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
    pub category: HorseCategory,
    pub name: String,
    pub father_name: String,
    pub mother_name: String,
    pub is_player_owned: bool,
    pub is_retired: bool,
    pub age: u32,
    pub gender_zh: &'static str,
    pub abl: HorseAbility,
    pub growth_prog: u32, // 目前成長度
    pub lifespan: u32,    // 競爭壽命
    pub fatigue: u32,     // 疲勞
    pub condition: u32,   // 狀態
    pub extra_note: String,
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

    // 供即時支配率與父代追溯使用（零額外記憶體讀取）
    name_map: HashMap<u32, NameEntry>,
    blood_entries: Vec<BloodEntry>,
    active_sires: Vec<ActiveSireStat>,
    active_dams: Vec<ActiveDamStat>,
    active_races: Vec<ActiveRaceStat>,
}

impl Wp8Snapshot {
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

    fn resolve_blood_name(&self, blood_num: u32) -> Option<String> {
        if blood_num == NULL_BLOOD_NUM {
            return None;
        }
        let b = self.blood_entries.get(blood_num as usize)?;
        if b.name_left == NULL_NAME_NUM {
            return None;
        }
        Some(resolve_name(
            &self.name_map,
            b.name_left,
            b.name_right,
            b.display_en,
        ))
    }

    /// 計算指定血統編號（種公馬或其任一父系祖先）的日／美／歐／世界血統支配率
    pub fn calc_dominance(&self, target_blood_num: u32) -> Option<DominanceStats> {
        if target_blood_num == NULL_BLOOD_NUM {
            return None;
        }
        let target_entry = self.blood_entries.get(target_blood_num as usize)?;
        let target_name = self.resolve_blood_name(target_blood_num)?;

        let (father_blood_num, father_name) = if target_entry.father_num != NULL_BLOOD_NUM
            && target_entry.father_num != target_blood_num
        {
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

// ----------------------------------------------------------------------------
// 數值轉繁體中文標籤
// ----------------------------------------------------------------------------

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
// 光榮內部字碼解碼（程式化對映片假名、英數與常見符號）
// ----------------------------------------------------------------------------

fn is_koei_kana(b: u8) -> bool {
    (0x01..=0x56).contains(&b)
        || (0xA2..=0xAB).contains(&b)
        || (0xB6..=0xC4).contains(&b)
        || b == 0xFE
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
    let r = if right != NULL_NAME_NUM {
        names.get(&right)
    } else {
        None
    };

    let use_en = prefer_en
        && l.is_some_and(|e| !e.is_user && !e.english.is_empty())
        && r.map_or(true, |e| !e.is_user);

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
    for (i, rec) in sys_raw
        .chunks_exact(addr.sys_name_table.rec_size)
        .enumerate()
    {
        let kana_bytes: Vec<u8> = rec[0..31]
            .iter()
            .copied()
            .filter(|&b| is_koei_kana(b))
            .collect();
        let en_bytes: Vec<u8> = rec[31..62]
            .iter()
            .copied()
            .filter(|&b| is_koei_english(b))
            .collect();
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
        for (i, rec) in user_raw
            .chunks_exact(addr.user_name_table.rec_size)
            .enumerate()
        {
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
    let shizitsu_raw = reader
        .read_table(addr.shizitsu_name_table)
        .unwrap_or_default();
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

    // 2. 讀取能力表與血統表
    let abl_raw = reader.read_table(addr.abl_table)?;
    let get_abl = |idx: u32| -> Option<HorseAbility> {
        if idx == NULL_ABILITY_NUM {
            return None;
        }
        let off = idx as usize * addr.abl_table.rec_size;
        if off + addr.abl_table.rec_size <= abl_raw.len() {
            Some(HorseAbility::from_bytes(
                &abl_raw[off..off + addr.abl_table.rec_size],
            ))
        } else {
            None
        }
    };

    let blood_raw = reader.read_table(addr.blood_table)?;
    let blood_entries: Vec<BloodEntry> = blood_raw
        .chunks_exact(addr.blood_table.rec_size)
        .map(|rec| {
            let w0 = u32_at(rec, 0);
            let w4 = u32_at(rec, 4);
            let w5 = u32_at(rec, 5);
            BloodEntry {
                display_en: bits(w0, 31, 1) == 1,
                name_left: bits(w4, 0, 0xFFFF),
                name_right: bits(w4, 16, 0xFFFF),
                father_num: bits(w5, 0, 0xFFFF),
                mother_num: bits(w5, 16, 0xFFFF),
            }
        })
        .collect();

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
        resolve_name(
            &name_map,
            b.name_left,
            b.name_right,
            prefer_display && b.display_en,
        )
    };

    // 3. 讀取種公馬與繁殖母馬
    let sire_raw = reader.read_table(addr.sire_table)?;
    let mut sire_blood_ids = Vec::with_capacity(addr.sire_table.rec_count);
    let mut sire_horses = Vec::new();
    let mut active_sires = Vec::new();

    for (i, rec) in sire_raw.chunks_exact(addr.sire_table.rec_size).enumerate() {
        let w0 = u32_at(rec, 0);
        let w2 = u32_at(rec, 2);
        let w3 = u32_at(rec, 3);
        let w18 = u32_at(rec, 18);
        let tanetsuke = bits(w0, 20, 0x7F);
        let abl_num = bits(w2, 0, 0x7FFF);
        let intai = bits(w2, 30, 0x03);
        let age = bits(w3, 20, 0x3F);
        let blood_num = bits(w18, 0, 0xFFFF);
        sire_blood_ids.push(blood_num);

        let Some(abl) = get_abl(abl_num) else {
            continue;
        };
        if intai == 0 {
            active_sires.push(ActiveSireStat {
                blood_num,
                area: area_from_bokuzyou(abl.bokuzyou),
                tanetsuke,
            });
        }

        let Some(blood) = blood_entries.get(blood_num as usize) else {
            continue;
        };
        let name = resolve_name(
            &name_map,
            blood.name_left,
            blood.name_right,
            blood.display_en,
        );
        let is_retired = intai == 1 || intai == 2;
        let kodashi = abl.kodashi;

        sire_horses.push(HorseRow {
            id: i as u32,
            blood_num: Some(blood_num),
            category: HorseCategory::Sire,
            name,
            father_name: lookup_blood_name(blood.father_num, true),
            mother_name: lookup_blood_name(blood.mother_num, true),
            is_player_owned: abl.bokuzyou == 0 || abl.bokuzyou == 33 || abl.bokuzyou == 34,
            is_retired,
            age,
            gender_zh: "牡",
            abl,
            growth_prog: 0,
            lifespan: 0,
            fatigue: 0,
            condition: 0,
            extra_note: format!("子出 {}", kodashi),
        });
    }

    let dam_raw = reader.read_table(addr.dam_table)?;
    let mut dam_blood_ids = Vec::with_capacity(addr.dam_table.rec_count);
    let mut dam_horses = Vec::new();
    let mut active_dams = Vec::new();

    for (i, rec) in dam_raw.chunks_exact(addr.dam_table.rec_size).enumerate() {
        let w1 = u32_at(rec, 1);
        let w2 = u32_at(rec, 2);
        let w11 = u32_at(rec, 11);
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
        if intai == 0 {
            active_dams.push(ActiveDamStat {
                father_blood_num: blood.father_num,
                area: area_from_bokuzyou(abl.bokuzyou),
            });
        }

        let name = resolve_name(
            &name_map,
            blood.name_left,
            blood.name_right,
            blood.display_en,
        );
        let status_zh = match status {
            0 => "空胎",
            1 => "受胎",
            2 => "不受胎",
            _ => "未確認",
        };

        dam_horses.push(HorseRow {
            id: i as u32,
            blood_num: Some(blood_num),
            category: HorseCategory::Dam,
            name,
            father_name: lookup_blood_name(blood.father_num, true),
            mother_name: lookup_blood_name(blood.mother_num, true),
            is_player_owned: abl.bokuzyou == 0 || abl.bokuzyou == 33 || abl.bokuzyou == 34,
            is_retired: intai != 0,
            age,
            gender_zh: "牝",
            abl,
            growth_prog: 0,
            lifespan: 0,
            fatigue: 0,
            condition: 0,
            extra_note: status_zh.to_string(),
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

        let father_blood_num = sire_blood_ids
            .get(father_num as usize)
            .copied()
            .unwrap_or(NULL_BLOOD_NUM);
        active_races.push(ActiveRaceStat {
            father_blood_num,
            area: area_from_bokuzyou(abl.bokuzyou),
        });

        let is_jp = (abl.bokuzyou < 231 && abl.bokuzyou != 33 && abl.bokuzyou != 34)
            || owner == PLAYER_OWNER_ID;
        let name = resolve_name(&name_map, name_left, name_right, !is_jp);
        let gender_zh = if senba == 1 && gender == 0 {
            "騸"
        } else if gender == 0 {
            "牡"
        } else {
            "牝"
        };

        race_horses.push(HorseRow {
            id: i as u32,
            blood_num: None,
            category: HorseCategory::Race,
            name,
            father_name: lookup_sire_name(father_num),
            mother_name: lookup_dam_name(mother_num),
            is_player_owned: owner == PLAYER_OWNER_ID,
            is_retired: intai != 0,
            age,
            gender_zh,
            abl,
            growth_prog: seichou,
            lifespan: zyumyou,
            fatigue: hirou,
            condition: choushi,
            extra_note: format!("疲{} 調{}", hirou, choushi),
        });
    }

    // 5. 讀取幼駒（0～1 歲）
    let child_raw = reader.read_table(addr.child_table)?;
    let mut child_horses = Vec::new();
    for (i, rec) in child_raw
        .chunks_exact(addr.child_table.rec_size)
        .enumerate()
    {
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

        child_horses.push(HorseRow {
            id: i as u32,
            blood_num: None,
            category: HorseCategory::Child,
            name,
            father_name: lookup_sire_name(father_num),
            mother_name,
            is_player_owned: owner == PLAYER_OWNER_ID || abl.bokuzyou == 0,
            is_retired: false,
            age,
            gender_zh: if gender == 0 { "牡" } else { "牝" },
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

    // 1. 競爭壽命 zyumyou：__bitfield3 (offset +12), bit 21..=27 (mask 0x7F)
    if let Some(val) = lifespan {
        let off = rec_addr + 12;
        let w3 = rw.read_u32(off)?;
        rw.write_u32(off, set_bits(w3, 21, 0x7F, val.min(127)))?;
    }

    // 2. 狀態 choushi：__bitfield4 (offset +16), bit 21..=26 (mask 0x3F)
    //    狀態趨勢 choushi_status：__bitfield4 (offset +16), bit 30..=31 (mask 0x03；2=↑, 3=出賽中↑)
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

    // 3. 疲勞度 hirou：__bitfield5 (offset +20), bit 0..=6 (mask 0x7F)
    if let Some(val) = fatigue {
        let off = rec_addr + 20;
        let w5 = rw.read_u32(off)?;
        rw.write_u32(off, set_bits(w5, 0, 0x7F, val.min(127)))?;
    }

    Ok(())
}

/// 修改幼駒的競爭壽命（0~127）
#[cfg(target_os = "windows")]
pub fn write_child_horse_lifespan(
    ver: GameVersion,
    horse_id: u32,
    lifespan: u32,
) -> Result<(), String> {
    let addr = VersionAddresses::for_version(ver);
    let rw = ProcessReader::open_wp8_rw()?;
    let rec_addr = rw.table_record_addr(addr.child_table, horse_id)?;

    // 幼駒競爭壽命 zyumyou：__bitfield1 (offset +4), bit 24..=30 (mask 0x7F)
    let off = rec_addr + 4;
    let w1 = rw.read_u32(off)?;
    rw.write_u32(off, set_bits(w1, 24, 0x7F, lifespan.min(127)))
}
