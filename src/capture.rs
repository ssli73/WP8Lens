#[cfg(target_os = "windows")]
pub fn capture_screen_rgba(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        use std::mem::{size_of, zeroed};
        use winapi::um::wingdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, SRCCOPY,
            SelectObject,
        };
        use winapi::um::winuser::{GetDC, ReleaseDC};

        let hdc_screen = GetDC(std::ptr::null_mut());
        if hdc_screen.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return None;
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        if hbm.is_null() {
            DeleteDC(hdc_mem);
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return None;
        }
        let old_obj = SelectObject(hdc_mem, hbm as _);

        BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY);

        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut buf = vec![0u8; (w * h * 4) as usize];
        GetDIBits(
            hdc_mem,
            hbm,
            0,
            h as u32,
            buf.as_mut_ptr() as *mut _,
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_obj);
        DeleteObject(hbm as _);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);

        for pixel in buf.chunks_exact_mut(4) {
            pixel.swap(0, 2); // BGRA -> RGBA
            pixel[3] = 255;
        }
        Some(buf)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn capture_screen_rgba(_x: i32, _y: i32, _w: i32, _h: i32) -> Option<Vec<u8>> {
    None
}

/// 判斷前景視窗是否屬於 WP8_2018.exe（含主視窗與子對話框）
#[cfg(target_os = "windows")]
pub fn is_wp8_foreground(fg_hwnd: usize, cached_pid: &mut u32) -> bool {
    if fg_hwnd == 0 {
        return false;
    }
    unsafe {
        use std::ffi::CStr;
        use std::mem::{size_of, zeroed};
        use winapi::shared::minwindef::DWORD;
        use winapi::shared::windef::HWND;
        use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
        use winapi::um::tlhelp32::{
            CreateToolhelp32Snapshot, PROCESSENTRY32, Process32First, Process32Next,
            TH32CS_SNAPPROCESS,
        };
        use winapi::um::winuser::GetWindowThreadProcessId;

        let mut fg_pid: DWORD = 0;
        GetWindowThreadProcessId(fg_hwnd as HWND, &mut fg_pid);
        if fg_pid == 0 {
            return false;
        }
        if *cached_pid != 0 && fg_pid == *cached_pid {
            return true;
        }

        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }

        let mut entry: PROCESSENTRY32 = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32>() as u32;
        let mut found_pid: DWORD = 0;

        if Process32First(snapshot, &mut entry) != 0 {
            loop {
                let exe_name = CStr::from_ptr(entry.szExeFile.as_ptr()).to_string_lossy();
                if exe_name.eq_ignore_ascii_case("WP8_2018.exe") {
                    found_pid = entry.th32ProcessID;
                    break;
                }
                if Process32Next(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);

        *cached_pid = found_pid;
        found_pid != 0 && fg_pid == found_pid
    }
}
