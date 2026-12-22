use std::ffi::c_void;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameVersion {
    V105,
    V104,
    V102,
    V101,
}

impl GameVersion {
    pub const ALL: [Self; 4] = [Self::V105, Self::V104, Self::V102, Self::V101];

    pub fn label(self) -> &'static str {
        match self {
            Self::V105 => "v1.05 (Steam 最新版)",
            Self::V104 => "v1.04",
            Self::V102 => "v1.02",
            Self::V101 => "v1.01",
        }
    }
}

#[derive(Clone, Copy)]
pub struct TableSpec {
    pub ptr_addr: u32,
    pub rec_size: usize,
    pub rec_count: usize,
}

#[derive(Clone, Copy)]
pub struct VersionAddresses {
    pub current_char_ptr: u32,
    pub text_buf_addr: u32,
    pub text_scan_range: (u32, u32),
    pub current_week_addr: u32,
    pub current_year_addr: u32,
    pub abl_table: TableSpec,
    pub blood_table: TableSpec,
    pub family_line_table: TableSpec,
    pub mare_line_table: TableSpec,
    pub mare_table: TableSpec,
    pub hyaku_table: TableSpec,
    pub dmatch_table: TableSpec,
    pub race_table: TableSpec,
    pub child_table: TableSpec,
    pub sire_table: TableSpec,
    pub dam_table: TableSpec,
    pub sys_name_table: TableSpec,
    pub user_name_table: TableSpec,
    pub shizitsu_name_table: TableSpec,
}

impl VersionAddresses {
    pub fn for_version(ver: GameVersion) -> Self {
        // 相對於 v1.01 的各區段位址位移
        let (d_char, d_mare, d_main, d_shizitsu, d_time_sire_name, d_child) = match ver {
            GameVersion::V101 => (0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000),
            GameVersion::V102 => (0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100),
            GameVersion::V104 => (0x00E0, 0x0100, 0x00E0, 0x00E0, 0x00E0, 0x00E0),
            GameVersion::V105 => (0x10E0, 0x1100, 0x11F0, 0x11F4, 0x1248, 0x124C),
        };

        Self {
            current_char_ptr: 0x00DC_5F9C + d_char,
            text_buf_addr: match ver {
                GameVersion::V105 => 0x00DC_9B5C,
                GameVersion::V104 => 0x00DC_8B4C,
                GameVersion::V102 => 0x00DC_8B6C,
                GameVersion::V101 => 0x00DC_8A6C,
            },
            text_scan_range: match ver {
                GameVersion::V105 => (0x00DC_7000, 0x00DC_F000),
                _ => (0x00DC_6000, 0x00DC_E000),
            },
            current_week_addr: 0x00E2_9FDC + d_time_sire_name,
            current_year_addr: 0x00E5_44E4 + d_time_sire_name,
            abl_table: TableSpec {
                ptr_addr: 0x00E2_2A54 + d_main,
                rec_size: 0x1C,
                rec_count: 0x7530,
            },
            blood_table: TableSpec {
                ptr_addr: 0x00E2_2A4C + d_main,
                rec_size: 0x18,
                rec_count: 0xA7F8,
            },
            family_line_table: TableSpec {
                ptr_addr: 0x00E2_2A60 + d_main,
                rec_size: 0x2C,
                rec_count: 0xC8,
            },
            mare_line_table: TableSpec {
                ptr_addr: 0x00D2_0678 + d_mare,
                rec_size: 0x48,
                rec_count: 0xC800,
            },
            mare_table: TableSpec {
                ptr_addr: 0x00D2_0670 + d_mare,
                rec_size: 0x5B8,
                rec_count: 0x37,
            },
            hyaku_table: TableSpec {
                ptr_addr: 0x00E2_EDC4 + d_time_sire_name,
                rec_size: 0xDC,
                rec_count: 100,
            },
            dmatch_table: TableSpec {
                ptr_addr: 0x00E3_4578 + d_time_sire_name,
                rec_size: 0x10,
                rec_count: 5000,
            },
            race_table: TableSpec {
                ptr_addr: 0x00E2_3568 + d_main,
                rec_size: 0x84,
                rec_count: 0x17C0,
            },
            child_table: TableSpec {
                ptr_addr: 0x00E2_40E4 + d_child,
                rec_size: 0x18,
                rec_count: 0x0C58,
            },
            sire_table: TableSpec {
                ptr_addr: 0x00E2_9E78 + d_time_sire_name,
                rec_size: 0x4C,
                rec_count: 0x07D0,
            },
            dam_table: TableSpec {
                ptr_addr: 0x00E2_3FA8 + d_main,
                rec_size: 0x30,
                rec_count: 0x2710,
            },
            sys_name_table: TableSpec {
                ptr_addr: 0x00E4_F990 + d_time_sire_name,
                rec_size: 68,
                rec_count: 0x52E9,
            },
            user_name_table: TableSpec {
                ptr_addr: 0x00E4_F97C + d_time_sire_name,
                rec_size: 9,
                rec_count: 26_000,
            },
            shizitsu_name_table: TableSpec {
                ptr_addr: 0x00E2_40A8 + d_shizitsu,
                rec_size: 2,
                rec_count: 13_000,
            },
        }
    }
}

#[cfg(target_os = "windows")]
pub struct ProcessReader {
    handle: *mut c_void,
}

#[cfg(target_os = "windows")]
impl ProcessReader {
    pub fn open_wp8() -> Result<Self, String> {
        let pid =
            find_wp8_pid().ok_or_else(|| "找不到 WP8_2018.exe，請確認遊戲已開啟".to_string())?;
        unsafe {
            use winapi::um::processthreadsapi::OpenProcess;
            use winapi::um::winnt::{PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

            let handle = OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, 0, pid);
            if handle.is_null() {
                return Err(
                    "無法開啟遊戲行程（若遊戲以系統管理員啟動，翻譯器也需相同權限）".to_string(),
                );
            }
            Ok(Self {
                handle: handle as *mut c_void,
            })
        }
    }

    /// 以讀寫權限開啟遊戲行程（僅在實際寫入修改時呼叫）
    pub fn open_wp8_rw() -> Result<Self, String> {
        let pid =
            find_wp8_pid().ok_or_else(|| "找不到 WP8_2018.exe，請確認遊戲已開啟".to_string())?;
        unsafe {
            use winapi::um::processthreadsapi::OpenProcess;
            use winapi::um::winnt::{
                PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
            };

            let access = PROCESS_QUERY_INFORMATION
                | PROCESS_VM_READ
                | PROCESS_VM_WRITE
                | PROCESS_VM_OPERATION;
            let handle = OpenProcess(access, 0, pid);
            if handle.is_null() {
                return Err(
                    "無法取得記憶體寫入權限（請確認以系統管理員身分執行 WP8Lens）".to_string(),
                );
            }
            Ok(Self {
                handle: handle as *mut c_void,
            })
        }
    }

    /// 計算指定資料表第 index 筆紀錄在遊戲記憶體中的實際位址
    pub fn table_record_addr(&self, spec: TableSpec, index: u32) -> Result<u32, String> {
        if (index as usize) >= spec.rec_count {
            return Err(format!("馬匹編號 {} 超出資料表範圍", index));
        }
        let base_addr = self.read_u32(spec.ptr_addr)?;
        if base_addr < 0x0010_0000 {
            return Err(format!(
                "資料表指標無效 (0x{:08X} -> 0x{:08X})，請確認已載入存檔",
                spec.ptr_addr, base_addr
            ));
        }
        Ok(base_addr + index * spec.rec_size as u32)
    }

    pub fn write_bytes(&self, addr: u32, data: &[u8]) -> Result<(), String> {
        if addr < 0x0010_0000 {
            return Err(format!("拒絕寫入無效位址 (0x{:08X})", addr));
        }
        let mut written: usize = 0;
        let ok = unsafe {
            use winapi::um::memoryapi::WriteProcessMemory;
            WriteProcessMemory(
                self.handle as _,
                addr as usize as *mut _,
                data.as_ptr() as *const _,
                data.len(),
                &mut written,
            )
        };
        if ok == 0 || written != data.len() {
            return Err(format!(
                "寫入記憶體失敗 (0x{:08X}, len={})",
                addr,
                data.len()
            ));
        }
        Ok(())
    }

    pub fn write_u32(&self, addr: u32, val: u32) -> Result<(), String> {
        self.write_bytes(addr, &val.to_le_bytes())
    }

    pub fn read_bytes(&self, addr: u32, len: usize) -> Result<Vec<u8>, String> {
        if addr == 0 {
            return Err("目標位址為 0（遊戲尚未讀取存檔，或請切換版本設定）".to_string());
        }
        let mut buf = vec![0u8; len];
        let mut read_len: usize = 0;
        let ok = unsafe {
            use winapi::um::memoryapi::ReadProcessMemory;
            ReadProcessMemory(
                self.handle as _,
                addr as usize as *const _,
                buf.as_mut_ptr() as *mut _,
                len,
                &mut read_len,
            )
        };
        if ok == 0 {
            return Err(format!("讀取記憶體失敗 (0x{:08X}, len={})", addr, len));
        }
        Ok(buf)
    }

    pub fn read_u8(&self, addr: u32) -> Result<u8, String> {
        Ok(self.read_bytes(addr, 1)?[0])
    }

    pub fn read_u16(&self, addr: u32) -> Result<u16, String> {
        let b = self.read_bytes(addr, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn read_u32(&self, addr: u32) -> Result<u32, String> {
        let b = self.read_bytes(addr, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// 先從指標位址讀出資料表基底位址，再整塊讀入表格資料
    pub fn read_table(&self, spec: TableSpec) -> Result<Vec<u8>, String> {
        let base_addr = self.read_u32(spec.ptr_addr)?;
        if base_addr < 0x0010_0000 {
            return Err(format!(
                "資料表指標無效 (0x{:08X} -> 0x{:08X})，請確認已進入存檔或切換遊戲版本",
                spec.ptr_addr, base_addr
            ));
        }
        self.read_bytes(base_addr, spec.rec_size * spec.rec_count)
    }

    /// 直接從固定資料位址整塊讀入表格（如 100 選與 Dream Match 表，不先解參照指標）
    pub fn read_direct_table(&self, spec: TableSpec) -> Result<Vec<u8>, String> {
        if spec.ptr_addr < 0x0010_0000 {
            return Err(format!("資料表位址無效 (0x{:08X})", spec.ptr_addr));
        }
        self.read_bytes(spec.ptr_addr, spec.rec_size * spec.rec_count)
    }
}

#[cfg(target_os = "windows")]
impl Drop for ProcessReader {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                winapi::um::handleapi::CloseHandle(self.handle as _);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn find_wp8_pid() -> Option<u32> {
    unsafe {
        use std::ffi::CStr;
        use std::mem::{size_of, zeroed};
        use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
        use winapi::um::tlhelp32::{
            CreateToolhelp32Snapshot, PROCESSENTRY32, Process32First, Process32Next,
            TH32CS_SNAPPROCESS,
        };

        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32 = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32>() as u32;
        let mut found = None;

        if Process32First(snap, &mut entry) != 0 {
            loop {
                let name = CStr::from_ptr(entry.szExeFile.as_ptr()).to_string_lossy();
                if name.eq_ignore_ascii_case("WP8_2018.exe") {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                if Process32Next(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}
