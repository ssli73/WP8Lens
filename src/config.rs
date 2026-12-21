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
    pub slot1_rect: Option<[i32; 4]>,
    pub slot2_rect: Option<[i32; 4]>,
    pub lock_window: bool,
    pub window_pos: Option<[f32; 2]>,
    pub horse_window_pos: Option<[f32; 2]>,
    pub cycle_window_pos: Option<[f32; 2]>,
    pub only_player: bool,
    pub only_current_char: bool,
    pub hide_retired: bool,
    pub text_addr_override: Option<u32>,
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
            cycle_window_pos: None,
            only_player: true,
            only_current_char: false,
            hide_retired: true,
            text_addr_override: None,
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
        if let Some(raw) = sec.get("textAddr") {
            let trimmed = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
            if let Ok(addr) = u32::from_str_radix(trimmed, 16) {
                if addr >= 0x0010_0000 {
                    cfg.text_addr_override = Some(addr);
                }
            }
        }
    }

    if let Some(sec) = conf.section(Some("FLOAT_LOC")) {
        cfg.window_pos = parse_pos(sec.get("TranslatorLoc"));
        cfg.horse_window_pos = parse_pos(sec.get("HorseViewerLoc"));
        cfg.cycle_window_pos = parse_pos(sec.get("Cycle8Loc"));
    }

    if let Some(sec) = conf.section(Some("HORSE_VIEWER")) {
        if let Some(v) = sec.get("onlyPlayer") {
            cfg.only_player = v == "1";
        }
        if let Some(v) = sec.get("onlyCurrentChar") {
            cfg.only_current_char = v == "1";
        }
        if let Some(v) = sec.get("hideRetired") {
            cfg.hide_retired = v == "1";
        }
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

pub fn save_window_positions(translator: [f32; 2], horse: [f32; 2], cycle: [f32; 2]) {
    let mut conf = Ini::load_from_file(CONFIG_FILE).unwrap_or_else(|_| Ini::new());
    conf.with_section(Some("FLOAT_LOC"))
        .set(
            "TranslatorLoc",
            format!("{:.0},{:.0}", translator[0], translator[1]),
        )
        .set("HorseViewerLoc", format!("{:.0},{:.0}", horse[0], horse[1]))
        .set("Cycle8Loc", format!("{:.0},{:.0}", cycle[0], cycle[1]));
    let _ = conf.write_to_file(CONFIG_FILE);
}

pub fn save_horse_filters(only_player: bool, only_current_char: bool, hide_retired: bool) {
    let mut conf = Ini::load_from_file(CONFIG_FILE).unwrap_or_else(|_| Ini::new());
    conf.with_section(Some("HORSE_VIEWER"))
        .set("onlyPlayer", if only_player { "1" } else { "0" })
        .set("onlyCurrentChar", if only_current_char { "1" } else { "0" })
        .set("hideRetired", if hide_retired { "1" } else { "0" });
    let _ = conf.write_to_file(CONFIG_FILE);
}
