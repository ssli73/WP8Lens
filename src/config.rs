use ini::Ini;
use std::fs;
use std::path::Path;

pub const CONFIG_FILE: &str = "config.ini";
pub const GLOSSARY_FILE: &str = "glossary.txt";
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.5-flash-lite";

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub api_key: String,
    pub model: String,
    pub slot1_rect: Option<[i32; 4]>, // 對話框固定範圍 [x, y, w, h]
    pub slot2_rect: Option<[i32; 4]>, // 資訊框固定範圍 [x, y, w, h]
    pub lock_window: bool,
    pub window_pos: Option<[f32; 2]>, // 翻譯助手座標（相對於主螢幕左上角）
    pub horse_window_pos: Option<[f32; 2]>, // 看馬器座標（相對於主螢幕左上角）
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: DEFAULT_GEMINI_MODEL.to_string(),
            slot1_rect: None,
            slot2_rect: None,
            lock_window: false,
            window_pos: None,
            horse_window_pos: None,
        }
    }
}

pub fn ensure_default_config() {
    if Path::new(CONFIG_FILE).exists() {
        return;
    }
    let template = format!(
        "[GEMINI]\napiKey=\nmodel={}\n\n[SETTING]\nlockWindow=0\n",
        DEFAULT_GEMINI_MODEL
    );
    let _ = fs::write(CONFIG_FILE, template);
}

fn parse_rect(val: Option<&str>) -> Option<[i32; 4]> {
    let nums: Vec<i32> = val?
        .split(',')
        .filter_map(|p| p.trim().parse::<i32>().ok())
        .collect();
    if nums.len() == 4 && nums[2] >= 15 && nums[3] >= 15 {
        Some([nums[0], nums[1], nums[2], nums[3]])
    } else {
        None
    }
}

fn parse_pos(val: Option<&str>) -> Option<[f32; 2]> {
    let parts: Vec<&str> = val?.split(',').collect();
    if parts.len() == 2 {
        if let (Ok(x), Ok(y)) = (
            parts[0].trim().parse::<f32>(),
            parts[1].trim().parse::<f32>(),
        ) {
            return Some([x, y]);
        }
    }
    None
}

pub fn load_config() -> AppConfig {
    ensure_default_config();
    let mut cfg = AppConfig::default();

    let Ok(conf) = Ini::load_from_file(CONFIG_FILE) else {
        return cfg;
    };

    if let Some(sec) = conf.section(Some("GEMINI")) {
        if let Some(k) = sec.get("apiKey") {
            cfg.api_key = k.trim().to_string();
        }
        if let Some(m) = sec.get("model").map(str::trim).filter(|s| !s.is_empty()) {
            cfg.model = m.to_string();
        }
        cfg.slot1_rect = parse_rect(sec.get("slot1Rect"));
        cfg.slot2_rect = parse_rect(sec.get("slot2Rect"));
    }

    if let Some(sec) = conf.section(Some("SETTING")) {
        cfg.lock_window = sec.get("lockWindow").unwrap_or("0") == "1";
    }

    if let Some(sec) = conf.section(Some("FLOAT_LOC")) {
        cfg.window_pos = parse_pos(sec.get("TranslatorLoc"));
        cfg.horse_window_pos = parse_pos(sec.get("HorseViewerLoc"));
    }

    cfg
}

pub fn save_slot_rect(slot: u8, rect: [i32; 4]) {
    let mut conf = Ini::load_from_file(CONFIG_FILE).unwrap_or_else(|_| Ini::new());
    let key = if slot == 1 { "slot1Rect" } else { "slot2Rect" };
    conf.with_section(Some("GEMINI")).set(
        key,
        format!("{},{},{},{}", rect[0], rect[1], rect[2], rect[3]),
    );
    let _ = conf.write_to_file(CONFIG_FILE);
}

pub fn save_lock_window(locked: bool) {
    let mut conf = Ini::load_from_file(CONFIG_FILE).unwrap_or_else(|_| Ini::new());
    conf.with_section(Some("SETTING"))
        .set("lockWindow", if locked { "1" } else { "0" });
    let _ = conf.write_to_file(CONFIG_FILE);
}

pub fn save_window_positions(translator: [f32; 2], horse: [f32; 2]) {
    let mut conf = Ini::load_from_file(CONFIG_FILE).unwrap_or_else(|_| Ini::new());
    conf.with_section(Some("FLOAT_LOC"))
        .set(
            "TranslatorLoc",
            format!("{:.0},{:.0}", translator[0], translator[1]),
        )
        .set("HorseViewerLoc", format!("{:.0},{:.0}", horse[0], horse[1]));
    let _ = conf.write_to_file(CONFIG_FILE);
}
