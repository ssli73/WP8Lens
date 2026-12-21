use crate::capture::capture_screen_rgba;
use crate::config::GLOSSARY_FILE;
use base64::{Engine as _, engine::general_purpose};
use image::imageops::FilterType;
use serde_json::{Value, json};
use std::fs;
use std::io::Cursor;
use std::sync::OnceLock;
use std::time::Duration;

static HTTP_AGENT: OnceLock<ureq::Agent> = OnceLock::new();

fn get_http_agent() -> &'static ureq::Agent {
    HTTP_AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .max_idle_connections(0)
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .build()
    })
}

/// 依模型世代自動設定最低消耗的 thinkingConfig
fn build_thinking_config(model: &str) -> Value {
    let lower = model.to_ascii_lowercase();
    if lower.starts_with("gemini-3.6-flash")
        || lower.starts_with("gemini-3.5-flash")
        || lower.starts_with("gemini-3.1-flash")
        || lower.starts_with("gemini-3-flash")
    {
        json!({ "thinkingLevel": "MINIMAL" })
    } else {
        json!({ "thinkingLevel": "LOW" })
    }
}

/// 讀取同目錄選用的 glossary.txt（忽略空白與 # 註解行）
fn load_user_glossary() -> String {
    let Ok(content) = fs::read_to_string(GLOSSARY_FILE) else {
        return String::new();
    };
    let lines: Vec<&str> = content
        .lines()
        .map(|l| l.trim_start_matches('\u{FEFF}').trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(120)
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("\n額外指定譯名表（優先採用）：\n{}", lines.join("\n"))
    }
}

fn extract_json_string_field(raw: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let key_idx = raw.find(&pattern)?;
    let rest = &raw[key_idx + pattern.len()..];
    let colon_idx = rest.find(':')?;
    let after_colon = rest[colon_idx + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }

    let mut escaped = false;
    for (i, ch) in after_colon.char_indices().skip(1) {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                let quoted = &after_colon[..=i];
                return serde_json::from_str::<String>(quoted).ok().or_else(|| {
                    Some(after_colon[1..i].replace("\\n", "\n").replace("\\\"", "\""))
                });
            }
            _ => {}
        }
    }
    None
}

/// 擷取指定螢幕區域並交由 Gemini 翻譯為《Winning Post 8 2018》繁體中文
pub fn translate_wp8_rect(api_key: &str, model: &str, rect: [i32; 4]) -> Result<String, String> {
    let [x, y, w, h] = rect;
    let rgba = capture_screen_rgba(x, y, w, h)
        .ok_or_else(|| "螢幕截圖失敗，請重新框選範圍".to_string())?;

    let rgba_img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or_else(|| "影像緩衝轉換失敗".to_string())?;

    // 控制圖片最大邊在 1280px 以內，兼顧日文漢字辨識清晰度與圖片 Token 成本
    let max_dim = w.max(h) as u32;
    let final_img = if max_dim > 1280 {
        let scale = 1280.0 / max_dim as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(&rgba_img, nw, nh, FilterType::Triangle)
    } else {
        rgba_img
    };

    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(final_img)
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("PNG 編碼失敗: {}", e))?;

    let b64_img = general_purpose::STANDARD.encode(&png_bytes);
    let user_glossary = load_user_glossary();

    let prompt = format!(
        "\
辨識《Winning Post 8 2018》（賽馬大亨 8 2018）日文遊戲截圖中的文字，翻譯成自然流暢的繁體中文（台灣賽馬習慣用語）。
規則：
1. 賽馬術語：芝＝草地、ダート＝泥地、逃げ＝領放、先行＝先行、差し＝居中、追込＝後追、調教＝訓練、配合＝配種、牡馬＝公馬、牝馬＝母馬、騸馬＝閹馬、種牡馬＝種公馬、繁殖牝馬＝繁殖母馬、幼駒＝幼馬、重賞＝分級賽、斤量＝負磅、馬場状態＝場地狀態、疲労＝疲勞、調子＝狀態。
2. 若為人物對話，格式為「角色名：台詞」；若為選單、選項或馬匹能力介面，依視覺結構簡潔條列翻譯。
3. 史實馬名、騎師、調教師與賽事名若為常見譯名直接翻譯，若為冷門外來語馬名可採自然音譯並可括號保留原文。
4. 嚴禁輸出開場白、結語或無關解釋；若畫面無日文文字，lines 回傳 [\"畫面中未偵測到文字\"]。
5. lines 為字串陣列，每個獨立段落、對話或選項放一個元素。{}",
        user_glossary
    );

    let payload = json!({
        "contents": [{
            "parts": [
                { "text": prompt },
                {
                    "inline_data": {
                        "mime_type": "image/png",
                        "data": b64_img
                    }
                }
            ]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "maxOutputTokens": 2048,
            "mediaResolution": "MEDIA_RESOLUTION_MEDIUM",
            "thinkingConfig": build_thinking_config(model),
            "responseMimeType": "application/json",
            "responseSchema": {
                "type": "OBJECT",
                "properties": {
                    "lines": {
                        "type": "ARRAY",
                        "items": { "type": "STRING" }
                    }
                },
                "required": ["lines"]
            }
        }
    });

    let raw_text = call_gemini_api(api_key, model, &payload)?;
    let cleaned = raw_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Ok(parsed) = serde_json::from_str::<Value>(cleaned) {
        let joined = match parsed.get("lines") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            Some(Value::String(s)) => s.trim().to_string(),
            _ => String::new(),
        };
        if !joined.is_empty() {
            return Ok(joined);
        }
    }

    if let Some(fallback) = extract_json_string_field(cleaned, "lines") {
        let trimmed = fallback.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }

    Ok(cleaned.to_string())
}

/// 直接將從遊戲記憶體讀取到的日文對話交由 Gemini 翻譯為繁體中文（免截圖、低 Token 消耗）
pub fn translate_wp8_text(api_key: &str, model: &str, jp_text: &str) -> Result<String, String> {
    let trimmed = jp_text.trim();
    if trimmed.is_empty() {
        return Err("記憶體對話緩衝區目前為空".to_string());
    }
    let user_glossary = load_user_glossary();

    let prompt = format!(
        "\
你是《Winning Post 8 2018》（賽馬大亨 8 2018）繁體中文翻譯助手，請將以下遊戲日文原文翻譯成自然流暢的繁體中文（台灣賽馬習慣用語）。
規則：
1. 賽馬術語：芝＝草地、ダート＝泥地、逃げ＝領放、先行＝先行、差し＝居中、追込＝後追、調教＝訓練、配合＝配種、牡馬＝公馬、牝馬＝母馬、騸馬＝閹馬、種牡馬＝種公馬、繁殖牝馬＝繁殖母馬、幼駒＝幼馬、重賞＝分級賽、斤量＝負磅、馬場状態＝場地狀態、疲労＝疲勞、調子＝狀態。
2. 史實馬名、騎師、調教師與賽事名若為常見譯名直接翻譯，冷門外來語可採自然音譯。
3. 僅輸出翻譯後的繁體中文內容，嚴禁輸出開場白、解釋或重複日文原文。{}

日文原文：
{}",
        user_glossary, trimmed
    );

    let payload = json!({
        "contents": [{
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "maxOutputTokens": 1024,
            "thinkingConfig": build_thinking_config(model)
        }
    });

    call_gemini_api(api_key, model, &payload)
}

fn call_gemini_api(api_key: &str, model: &str, payload: &Value) -> Result<String, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model.trim()
    );
    let body = serde_json::to_string(payload).map_err(|e| format!("JSON 序列化失敗: {}", e))?;

    let mut resp_text = None;
    let mut last_transport_err = None;

    for attempt in 0..2 {
        match get_http_agent()
            .post(&url)
            .set("Content-Type", "application/json")
            .set("Connection", "close")
            .set("x-goog-api-key", api_key)
            .send_string(&body)
        {
            Ok(resp) => {
                resp_text = Some(
                    resp.into_string()
                        .map_err(|e| format!("讀取 API 回應失敗: {}", e))?,
                );
                break;
            }
            Err(ureq::Error::Status(503, _)) => {
                return Err("此模型目前壅塞，請稍後再試或更換模型".to_string());
            }
            Err(ureq::Error::Status(429, _)) => {
                return Err("API 額度已達上限".to_string());
            }
            Err(ureq::Error::Status(402, _)) => {
                return Err("已達本月預算上限，服務暫停".to_string());
            }
            Err(ureq::Error::Status(code, resp)) => {
                let err_detail = resp.into_string().unwrap_or_default();
                let short = err_detail.chars().take(240).collect::<String>();
                return Err(format!("Gemini API 錯誤 ({}): {}", code, short));
            }
            Err(ureq::Error::Transport(t)) => {
                last_transport_err = Some(t);
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
            }
        }
    }

    let resp_text = match resp_text {
        Some(text) => text,
        None => {
            return Err(format!(
                "網路連線失敗: {}",
                last_transport_err
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "未知連線錯誤".to_string())
            ));
        }
    };

    let parsed: Value =
        serde_json::from_str(&resp_text).map_err(|e| format!("解析 API 回應失敗: {}", e))?;

    #[cfg(debug_assertions)]
    if let Some(usage) = parsed.get("usageMetadata") {
        let prompt_tok = usage["promptTokenCount"].as_u64().unwrap_or(0);
        let out_tok = usage["candidatesTokenCount"].as_u64().unwrap_or(0);
        let think_tok = usage["thoughtsTokenCount"].as_u64().unwrap_or(0);
        eprintln!("[Gemini:{model}] input={prompt_tok}, output={out_tok}, thoughts={think_tok}");
    }

    let text = parsed["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| !p.get("thought").and_then(|t| t.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
        .trim()
        .to_string();

    if text.is_empty() {
        return Err("API 回傳空白結果，請稍後再試".to_string());
    }
    Ok(text)
}
