#![allow(non_snake_case)]

use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, c_void};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};

type HMODULE = *mut c_void;
type HANDLE = *mut c_void;
type HWND = *mut c_void;
type HIMC = *mut c_void;
type WndProc = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;

const DLL_PROCESS_ATTACH: u32 = 1;
const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
const PAGE_READWRITE: u32 = 0x04;
const GWL_WNDPROC: i32 = -4;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_CHAR: u32 = 0x0286;
const GCS_COMPSTR: u32 = 0x0008;
const GCS_RESULTSTR: u32 = 0x0800;
const WC_NO_BEST_FIT_CHARS: u32 = 0x0000_0400;
const CP_SJIS: u32 = 932;

#[repr(C)]
#[derive(Default)]
struct SYSTEMTIME {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
#[derive(Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct ImageImportDescriptor {
    original_first_thunk: u32,
    time_date_stamp: u32,
    forwarder_chain: u32,
    name: u32,
    first_thunk: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameA(h_module: HMODULE, lp_filename: *mut u8, n_size: u32) -> u32;
    fn GetSystemDirectoryA(lp_buffer: *mut u8, u_size: u32) -> u32;
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> HMODULE;
    fn GetProcAddress(h_module: HMODULE, lp_proc_name: *const u8) -> *const c_void;
    fn GetModuleHandleA(lp_module_name: *const u8) -> HMODULE;
    fn GetCurrentProcessId() -> u32;
    fn DisableThreadLibraryCalls(h_lib_module: HMODULE) -> i32;
    fn CreateThread(
        lp_thread_attributes: *mut c_void,
        dw_stack_size: usize,
        lp_start_address: Option<unsafe extern "system" fn(*mut c_void) -> u32>,
        lp_parameter: *mut c_void,
        dw_creation_flags: u32,
        lp_thread_id: *mut u32,
    ) -> HANDLE;
    fn CloseHandle(h_object: HANDLE) -> i32;
    fn Sleep(dw_milliseconds: u32);
    fn VirtualProtect(
        lp_address: *mut c_void,
        dw_size: usize,
        fl_new_protect: u32,
        lpfl_old_protect: *mut u32,
    ) -> i32;
    fn WideCharToMultiByte(
        code_page: u32,
        dw_flags: u32,
        lp_wide_char_str: *const u16,
        cch_wide_char: i32,
        lp_multi_byte_str: *mut u8,
        cb_multi_byte: i32,
        lp_default_char: *const u8,
        lp_used_default_char: *mut i32,
    ) -> i32;
    fn GetLocalTime(lp_system_time: *mut SYSTEMTIME);
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(
        lp_enum_func: Option<unsafe extern "system" fn(HWND, isize) -> i32>,
        l_param: isize,
    ) -> i32;
    fn GetWindowThreadProcessId(h_wnd: HWND, lpdw_process_id: *mut u32) -> u32;
    fn IsWindowVisible(h_wnd: HWND) -> i32;
    fn GetWindowRect(h_wnd: HWND, lp_rect: *mut RECT) -> i32;
    fn GetWindowTextA(h_wnd: HWND, lp_string: *mut u8, n_max_count: i32) -> i32;
    fn SetWindowLongA(h_wnd: HWND, n_index: i32, dw_new_long: i32) -> i32;
    fn CallWindowProcA(
        lp_prev_wnd_func: WndProc,
        h_wnd: HWND,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize;
}

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetContext(h_wnd: HWND) -> HIMC;
    fn ImmReleaseContext(h_wnd: HWND, h_imc: HIMC) -> i32;
    fn ImmGetCompositionStringA(
        h_imc: HIMC,
        dw_index: u32,
        lp_buf: *mut c_void,
        dw_buf_len: u32,
    ) -> i32;
    fn ImmGetCompositionStringW(
        h_imc: HIMC,
        dw_index: u32,
        lp_buf: *mut c_void,
        dw_buf_len: u32,
    ) -> i32;
}

// ============================================================================
// 全域狀態與執行緒安全 Log
// ============================================================================
static SELF_MODULE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static BASE_DIR: OnceLock<PathBuf> = OnceLock::new();
static LOG_MUTEX: Mutex<()> = Mutex::new(());

fn get_base_dir() -> &'static PathBuf {
    BASE_DIR.get_or_init(|| {
        let mut buf = [0u8; 512];
        let hmod = SELF_MODULE.load(Ordering::Relaxed);
        let len = unsafe { GetModuleFileNameA(hmod, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len > 0 {
            let s = String::from_utf8_lossy(&buf[..len]);
            let mut p = PathBuf::from(s.as_ref());
            p.pop();
            p
        } else {
            PathBuf::from(".")
        }
    })
}

fn log_line(msg: &str) {
    let _guard = LOG_MUTEX.lock().ok();
    let log_path = get_base_dir().join("wp8_ime_proxy.log");
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(
            file,
            "[{:02}:{:02}:{:02}.{:03}] {}",
            st.hour, st.minute, st.second, st.milliseconds, msg
        );
    }
}

// ============================================================================
// 1. 原版系統 XINPUT1_3.dll 載入與轉發
// ============================================================================
type FnGetState = unsafe extern "system" fn(u32, *mut c_void) -> u32;
type FnSetState = unsafe extern "system" fn(u32, *mut c_void) -> u32;
type FnGetCapabilities = unsafe extern "system" fn(u32, u32, *mut c_void) -> u32;
type FnEnable = unsafe extern "system" fn(i32);
type FnGetAudioGuids = unsafe extern "system" fn(u32, *mut c_void, *mut c_void) -> u32;
type FnGetBattery = unsafe extern "system" fn(u32, u8, *mut c_void) -> u32;
type FnGetKeystroke = unsafe extern "system" fn(u32, u32, *mut c_void) -> u32;
type FnWaitGuide = unsafe extern "system" fn(u32, u32, *mut c_void) -> u32;
type FnSingleIdx = unsafe extern "system" fn(u32) -> u32;

struct RealXInput {
    get_state: Option<FnGetState>,
    set_state: Option<FnSetState>,
    get_capabilities: Option<FnGetCapabilities>,
    enable: Option<FnEnable>,
    get_audio_guids: Option<FnGetAudioGuids>,
    get_battery: Option<FnGetBattery>,
    get_keystroke: Option<FnGetKeystroke>,
    get_state_ex: Option<FnGetState>,
    wait_guide: Option<FnWaitGuide>,
    cancel_guide: Option<FnSingleIdx>,
    power_off: Option<FnSingleIdx>,
}

static REAL_XINPUT: OnceLock<RealXInput> = OnceLock::new();

unsafe fn load_proc_by_name<T>(hmod: HMODULE, name: &[u8]) -> Option<T> {
    let p = unsafe { GetProcAddress(hmod, name.as_ptr()) };
    if p.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) })
    }
}

unsafe fn load_proc_by_ordinal<T>(hmod: HMODULE, ordinal: usize) -> Option<T> {
    let p = unsafe { GetProcAddress(hmod, ordinal as *const u8) };
    if p.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) })
    }
}

fn real_xinput() -> &'static RealXInput {
    REAL_XINPUT.get_or_init(|| unsafe {
        let mut sys_dir = [0u8; 260];
        let len = GetSystemDirectoryA(sys_dir.as_mut_ptr(), sys_dir.len() as u32) as usize;
        let mut path = Vec::with_capacity(len + 20);
        path.extend_from_slice(&sys_dir[..len]);
        path.extend_from_slice(b"\\XINPUT1_3.dll\0");

        let hmod = LoadLibraryA(path.as_ptr());
        if hmod.is_null() {
            return RealXInput {
                get_state: None,
                set_state: None,
                get_capabilities: None,
                enable: None,
                get_audio_guids: None,
                get_battery: None,
                get_keystroke: None,
                get_state_ex: None,
                wait_guide: None,
                cancel_guide: None,
                power_off: None,
            };
        }

        RealXInput {
            get_state: load_proc_by_name(hmod, b"XInputGetState\0"),
            set_state: load_proc_by_name(hmod, b"XInputSetState\0"),
            get_capabilities: load_proc_by_name(hmod, b"XInputGetCapabilities\0"),
            enable: load_proc_by_name(hmod, b"XInputEnable\0"),
            get_audio_guids: load_proc_by_name(hmod, b"XInputGetDSoundAudioDeviceGuids\0"),
            get_battery: load_proc_by_name(hmod, b"XInputGetBatteryInformation\0"),
            get_keystroke: load_proc_by_name(hmod, b"XInputGetKeystroke\0"),
            get_state_ex: load_proc_by_ordinal(hmod, 100),
            wait_guide: load_proc_by_ordinal(hmod, 101),
            cancel_guide: load_proc_by_ordinal(hmod, 102),
            power_off: load_proc_by_ordinal(hmod, 103),
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetState(idx: u32, state: *mut c_void) -> u32 {
    match real_xinput().get_state {
        Some(f) => unsafe { f(idx, state) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputSetState(idx: u32, vib: *mut c_void) -> u32 {
    match real_xinput().set_state {
        Some(f) => unsafe { f(idx, vib) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetCapabilities(
    idx: u32,
    flags: u32,
    caps: *mut c_void,
) -> u32 {
    match real_xinput().get_capabilities {
        Some(f) => unsafe { f(idx, flags, caps) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputEnable(enable: i32) {
    if let Some(f) = real_xinput().enable {
        unsafe { f(enable) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetDSoundAudioDeviceGuids(
    idx: u32,
    render_guid: *mut c_void,
    capture_guid: *mut c_void,
) -> u32 {
    match real_xinput().get_audio_guids {
        Some(f) => unsafe { f(idx, render_guid, capture_guid) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetBatteryInformation(
    idx: u32,
    dev_type: u8,
    bat: *mut c_void,
) -> u32 {
    match real_xinput().get_battery {
        Some(f) => unsafe { f(idx, dev_type, bat) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetKeystroke(
    idx: u32,
    reserved: u32,
    key: *mut c_void,
) -> u32 {
    match real_xinput().get_keystroke {
        Some(f) => unsafe { f(idx, reserved, key) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetStateEx(idx: u32, state: *mut c_void) -> u32 {
    match real_xinput().get_state_ex {
        Some(f) => unsafe { f(idx, state) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputWaitForGuideButton(
    idx: u32,
    flag: u32,
    unk: *mut c_void,
) -> u32 {
    match real_xinput().wait_guide {
        Some(f) => unsafe { f(idx, flag, unk) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputCancelGuideButtonWait(idx: u32) -> u32 {
    match real_xinput().cancel_guide {
        Some(f) => unsafe { f(idx) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputPowerOffController(idx: u32) -> u32 {
    match real_xinput().power_off {
        Some(f) => unsafe { f(idx) },
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

// ============================================================================
// 2. 自訂替換字碼表（ime_charmap.tsv）與 Unicode -> 遊戲雙位元組轉換
// ============================================================================
static CUSTOM_MAP: OnceLock<HashMap<char, u16>> = OnceLock::new();

fn load_custom_char_map() -> &'static HashMap<char, u16> {
    CUSTOM_MAP.get_or_init(|| {
        let mut map = HashMap::new();
        let path = get_base_dir().join("ime_charmap.tsv");
        let Ok(content) = fs::read_to_string(&path) else {
            log_line("[MAP] ime_charmap.tsv not found, using pure CP932 (Shift-JIS).");
            return map;
        };

        for raw_line in content.lines() {
            let line = raw_line.trim_start_matches('\u{FEFF}').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            if let (Some(ch_part), Some(hex_part)) = (parts.next(), parts.next()) {
                if let (Some(ch), Ok(val)) = (ch_part.chars().next(), u16::from_str_radix(hex_part, 16)) {
                    if val > 0 {
                        map.insert(ch, val);
                    }
                }
            }
        }
        log_line(&format!("[MAP] Loaded {} entries from ime_charmap.tsv", map.len()));
        map
    })
}

struct ConvertedResult {
    bytes: Vec<u8>,
    ime_tokens: Vec<u16>,
}

fn convert_utf16_to_game_bytes(wslice: &[u16]) -> ConvertedResult {
    let custom_map = load_custom_char_map();
    let mut bytes = Vec::with_capacity(wslice.len() * 2);
    let mut ime_tokens = Vec::with_capacity(wslice.len());

    for decoded in char::decode_utf16(wslice.iter().copied()) {
        let Ok(ch) = decoded else {
            continue;
        };

        if let Some(&code) = custom_map.get(&ch) {
            if code > 0xFF {
                bytes.push(((code >> 8) & 0xFF) as u8);
                bytes.push((code & 0xFF) as u8);
            } else {
                bytes.push((code & 0xFF) as u8);
            }
            ime_tokens.push(code);
            continue;
        }

        let mut u16_buf = [0u16; 2];
        let encoded = ch.encode_utf16(&mut u16_buf);
        let mut sjis = [0u8; 4];
        let mut used_default: i32 = 0;

        let n = unsafe {
            WideCharToMultiByte(
                CP_SJIS,
                WC_NO_BEST_FIT_CHARS,
                encoded.as_ptr(),
                encoded.len() as i32,
                sjis.as_mut_ptr(),
                sjis.len() as i32,
                null(),
                &mut used_default,
            )
        };

        if n == 2 && used_default == 0 {
            bytes.push(sjis[0]);
            bytes.push(sjis[1]);
            ime_tokens.push(((sjis[0] as u16) << 8) | (sjis[1] as u16));
        } else if n == 1 && used_default == 0 {
            bytes.push(sjis[0]);
            ime_tokens.push(sjis[0] as u16);
        } else {
            log_line(&format!(
                "[UNMAPPED] U+{:04X} ('{}') not in ime_charmap.tsv or CP932",
                ch as u32, ch
            ));
            bytes.push(b'?');
            ime_tokens.push(b'?' as u16);
        }
    }

    ConvertedResult { bytes, ime_tokens }
}

// ============================================================================
// 3. 雙路徑 IME 攔截（IAT Hook + 視窗訊息 Subclassing）
// ============================================================================
type FnImmGetCompositionStringA = unsafe extern "system" fn(HIMC, u32, *mut c_void, u32) -> i32;

static ORIG_IMM_GET_COMP_STR_A: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static ORIG_WND_PROC: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static GAME_HWND: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static PENDING_IME_TOKENS: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());

unsafe extern "system" fn hooked_imm_get_composition_string_a(
    h_imc: HIMC,
    dw_index: u32,
    lp_buf: *mut c_void,
    dw_buf_len: u32,
) -> i32 {
    if dw_index == GCS_RESULTSTR || dw_index == GCS_COMPSTR {
        let w_bytes = unsafe { ImmGetCompositionStringW(h_imc, dw_index, null_mut(), 0) };
        if w_bytes <= 0 {
            return w_bytes;
        }

        let w_count = (w_bytes as usize) / 2;
        let mut wbuf = vec![0u16; w_count + 1];
        let actual_w_bytes = unsafe {
            ImmGetCompositionStringW(h_imc, dw_index, wbuf.as_mut_ptr() as *mut c_void, w_bytes as u32)
        };
        if actual_w_bytes <= 0 {
            return actual_w_bytes;
        }

        let actual_count = (actual_w_bytes as usize) / 2;
        let conv = convert_utf16_to_game_bytes(&wbuf[..actual_count]);

        if dw_index == GCS_RESULTSTR {
            if let Ok(mut q) = PENDING_IME_TOKENS.lock() {
                q.clear();
            }
            log_line(&format!(
                "[IMM] GCS_RESULTSTR wchars={} -> bytes={} (reqBuf={})",
                actual_count,
                conv.bytes.len(),
                dw_buf_len
            ));
        }

        if lp_buf.is_null() || dw_buf_len == 0 {
            return conv.bytes.len() as i32;
        }

        let copy_len = conv.bytes.len().min(dw_buf_len as usize);
        if copy_len > 0 {
            unsafe {
                std::ptr::copy_nonoverlapping(conv.bytes.as_ptr(), lp_buf as *mut u8, copy_len);
            }
        }
        return copy_len as i32;
    }

    let orig_ptr = ORIG_IMM_GET_COMP_STR_A.load(Ordering::Relaxed);
    if !orig_ptr.is_null() {
        let orig_fn: FnImmGetCompositionStringA = unsafe { std::mem::transmute(orig_ptr) };
        unsafe { orig_fn(h_imc, dw_index, lp_buf, dw_buf_len) }
    } else {
        unsafe { ImmGetCompositionStringA(h_imc, dw_index, lp_buf, dw_buf_len) }
    }
}

unsafe extern "system" fn hooked_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let orig_ptr = ORIG_WND_PROC.load(Ordering::Relaxed);
    let orig_proc: WndProc = unsafe { std::mem::transmute(orig_ptr) };

    if msg == WM_IME_COMPOSITION && (l_param as u32 & GCS_RESULTSTR) != 0 {
        if let Ok(mut q) = PENDING_IME_TOKENS.lock() {
            q.clear();
        }
        let h_imc = unsafe { ImmGetContext(hwnd) };
        if !h_imc.is_null() {
            let w_bytes = unsafe { ImmGetCompositionStringW(h_imc, GCS_RESULTSTR, null_mut(), 0) };
            if w_bytes > 0 {
                let w_count = (w_bytes as usize) / 2;
                let mut wbuf = vec![0u16; w_count + 1];
                let actual_w_bytes = unsafe {
                    ImmGetCompositionStringW(
                        h_imc,
                        GCS_RESULTSTR,
                        wbuf.as_mut_ptr() as *mut c_void,
                        w_bytes as u32,
                    )
                };
                if actual_w_bytes > 0 {
                    let actual_count = (actual_w_bytes as usize) / 2;
                    let conv = convert_utf16_to_game_bytes(&wbuf[..actual_count]);
                    let queued = conv.ime_tokens.len();
                    if let Ok(mut q) = PENDING_IME_TOKENS.lock() {
                        for tok in conv.ime_tokens {
                            q.push_back(tok);
                        }
                    }
                    log_line(&format!(
                        "[WND] WM_IME_COMPOSITION GCS_RESULTSTR wchars={} -> queued={}",
                        actual_count, queued
                    ));
                }
            }
            unsafe { ImmReleaseContext(hwnd, h_imc) };
        }
    } else if msg == WM_IME_CHAR {
        let next_tok = PENDING_IME_TOKENS.lock().ok().and_then(|mut q| q.pop_front());
        if let Some(tok) = next_tok {
            log_line(&format!(
                "[WND] WM_IME_CHAR orig=0x{:04X} -> replaced=0x{:04X}",
                w_param, tok
            ));
            return unsafe { CallWindowProcA(orig_proc, hwnd, msg, tok as usize, l_param) };
        }
    }

    unsafe { CallWindowProcA(orig_proc, hwnd, msg, w_param, l_param) }
}

// ============================================================================
// 4. 32 位元 PE IAT Hook 與主視窗掛載執行緒
// ============================================================================
unsafe fn patch_iat_x86(
    target_mod: HMODULE,
    dll_name: &str,
    func_name: &str,
    new_func: *mut c_void,
) -> Option<*mut c_void> {
    if target_mod.is_null() {
        return None;
    }

    let base = target_mod as *const u8;
    let dos_magic = unsafe { *(base as *const u16) };
    if dos_magic != 0x5A4D {
        return None;
    }

    let e_lfanew = unsafe { *(base.add(0x3C) as *const i32) };
    if e_lfanew <= 0 {
        return None;
    }

    let nt = unsafe { base.add(e_lfanew as usize) };
    let nt_sig = unsafe { *(nt as *const u32) };
    let opt_magic = unsafe { *(nt.add(0x18) as *const u16) };
    // 確認為 PE32 (0x010B)
    if nt_sig != 0x0000_4550 || opt_magic != 0x010B {
        return None;
    }

    // PE32 OptionalHeader 的 DataDirectory[1] (Import Table) 位於 NT Header + 0x80
    let import_rva = unsafe { *(nt.add(0x80) as *const u32) } as usize;
    if import_rva == 0 {
        return None;
    }

    let mut desc = unsafe { base.add(import_rva) as *const ImageImportDescriptor };
    while unsafe { (*desc).name } != 0 {
        let cur_dll_ptr = unsafe { base.add((*desc).name as usize) as *const i8 };
        let cur_dll = unsafe { CStr::from_ptr(cur_dll_ptr) }.to_string_lossy();

        if cur_dll.eq_ignore_ascii_case(dll_name) {
            let orig_rva = unsafe {
                if (*desc).original_first_thunk != 0 {
                    (*desc).original_first_thunk
                } else {
                    (*desc).first_thunk
                }
            } as usize;
            let iat_rva = unsafe { (*desc).first_thunk } as usize;

            let mut orig_thunk = unsafe { base.add(orig_rva) as *const u32 };
            let mut iat_thunk = unsafe { base.add(iat_rva) as *mut u32 };

            while unsafe { *orig_thunk } != 0 {
                let val = unsafe { *orig_thunk };
                if (val & 0x8000_0000) == 0 {
                    // IMAGE_IMPORT_BY_NAME: 前 2 bytes 為 Hint，接著為函式名稱
                    let imp_name_ptr = unsafe { base.add((val as usize) + 2) as *const i8 };
                    let imp_name = unsafe { CStr::from_ptr(imp_name_ptr) }.to_bytes();
                    if imp_name == func_name.as_bytes() {
                        let mut old_prot: u32 = 0;
                        let ok = unsafe {
                            VirtualProtect(
                                iat_thunk as *mut c_void,
                                4,
                                PAGE_READWRITE,
                                &mut old_prot,
                            )
                        };
                        if ok != 0 {
                            let orig_addr = unsafe { *iat_thunk } as usize as *mut c_void;
                            unsafe {
                                *iat_thunk = new_func as usize as u32;
                                VirtualProtect(
                                    iat_thunk as *mut c_void,
                                    4,
                                    old_prot,
                                    &mut old_prot,
                                );
                            }
                            return Some(orig_addr);
                        }
                    }
                }
                orig_thunk = unsafe { orig_thunk.add(1) };
                iat_thunk = unsafe { iat_thunk.add(1) };
            }
        }
        desc = unsafe { desc.add(1) };
    }

    None
}

unsafe extern "system" fn find_game_window_proc(hwnd: HWND, _l_param: isize) -> i32 {
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != unsafe { GetCurrentProcessId() } {
        return 1;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }

    let mut rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rc) };
    if (rc.right - rc.left) < 300 || (rc.bottom - rc.top) < 200 {
        return 1;
    }

    GAME_HWND.store(hwnd, Ordering::Relaxed);
    0
}

unsafe extern "system" fn init_worker_thread(_param: *mut c_void) -> u32 {
    let _ = get_base_dir();
    log_line("==== WP8 2018 Rust XINPUT1_3 IME Proxy Loaded ====");
    let _ = real_xinput();
    let _ = load_custom_char_map();

    let exe_mod = unsafe { GetModuleHandleA(null()) };
    if let Some(orig) = unsafe {
        patch_iat_x86(
            exe_mod,
            "IMM32.dll",
            "ImmGetCompositionStringA",
            hooked_imm_get_composition_string_a as *mut c_void,
        )
    } {
        ORIG_IMM_GET_COMP_STR_A.store(orig, Ordering::Relaxed);
        log_line("[INIT] IAT Hook ImmGetCompositionStringA: OK");
    } else {
        log_line("[INIT] IAT Hook ImmGetCompositionStringA: NOT FOUND");
    }

    for _ in 0..150 {
        if !GAME_HWND.load(Ordering::Relaxed).is_null() {
            break;
        }
        unsafe {
            EnumWindows(Some(find_game_window_proc), 0);
            if GAME_HWND.load(Ordering::Relaxed).is_null() {
                Sleep(200);
            }
        }
    }

    let hwnd = GAME_HWND.load(Ordering::Relaxed);
    if !hwnd.is_null() {
        let mut title_buf = [0u8; 128];
        let tlen = unsafe { GetWindowTextA(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
        let title = if tlen > 0 {
            String::from_utf8_lossy(&title_buf[..tlen as usize]).into_owned()
        } else {
            String::new()
        };

        let orig = unsafe {
            SetWindowLongA(
                hwnd,
                GWL_WNDPROC,
                hooked_wnd_proc as *const () as usize as i32,
            )
        };
        ORIG_WND_PROC.store(orig as usize as *mut c_void, Ordering::Relaxed);
        log_line(&format!(
            "[INIT] Subclassed HWND={:p} Title=\"{}\" OrigWndProc=0x{:08X}",
            hwnd, title, orig as u32
        ));
    } else {
        log_line("[INIT] Timeout waiting for main game window.");
    }

    0
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    h_module: HMODULE,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        SELF_MODULE.store(h_module, Ordering::Relaxed);
        unsafe {
            DisableThreadLibraryCalls(h_module);
            let h_thread = CreateThread(
                null_mut(),
                0,
                Some(init_worker_thread),
                null_mut(),
                0,
                null_mut(),
            );
            if !h_thread.is_null() {
                CloseHandle(h_thread);
            }
        }
    }
    1
}