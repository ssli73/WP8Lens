use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if arch != "x86" {
        panic!("WP8_2018.exe 為 32 位元程式，請使用 i686 目標編譯（例如 i686-pc-windows-gnu 或 i686-pc-windows-msvc）。");
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let def_path = out_dir.join("XINPUT1_3.def");

    if target_env == "gnu" {
        // MinGW ld 需明確對應 x86 stdcall 的 @N 裝飾符號
        let def_content = "\
LIBRARY XINPUT1_3
EXPORTS
    XInputGetState = XInputGetState@8 @2
    XInputSetState = XInputSetState@8 @3
    XInputGetCapabilities = XInputGetCapabilities@12 @4
    XInputEnable = XInputEnable@4 @5
    XInputGetDSoundAudioDeviceGuids = XInputGetDSoundAudioDeviceGuids@12 @6
    XInputGetBatteryInformation = XInputGetBatteryInformation@12 @7
    XInputGetKeystroke = XInputGetKeystroke@12 @8
    XInputGetStateEx = XInputGetStateEx@8 @100 NONAME
    XInputWaitForGuideButton = XInputWaitForGuideButton@12 @101 NONAME
    XInputCancelGuideButtonWait = XInputCancelGuideButtonWait@4 @102 NONAME
    XInputPowerOffController = XInputPowerOffController@4 @103 NONAME
";
        fs::write(&def_path, def_content).expect("無法寫入 GNU .def 檔");
        println!("cargo:rustc-cdylib-link-arg={}", def_path.display());
        println!("cargo:rustc-cdylib-link-arg=-static-libgcc");
    } else {
        // MSVC link.exe 會自動解析 stdcall 裝飾符號
        let def_content = "\
LIBRARY XINPUT1_3
EXPORTS
    XInputGetState @2
    XInputSetState @3
    XInputGetCapabilities @4
    XInputEnable @5
    XInputGetDSoundAudioDeviceGuids @6
    XInputGetBatteryInformation @7
    XInputGetKeystroke @8
    XInputGetStateEx @100 NONAME
    XInputWaitForGuideButton @101 NONAME
    XInputCancelGuideButtonWait @102 NONAME
    XInputPowerOffController @103 NONAME
";
        fs::write(&def_path, def_content).expect("無法寫入 MSVC .def 檔");
        println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
    }
}