fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/favicon.ico");

    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/favicon.ico");

        // 僅在 release 正式版嵌入管理員權限，避免平時一般權限執行 cargo run 報 os error 740
        // 若想連 debug 版也強制提權，把外層 if 判斷拿掉即可
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            res.set_manifest(
                r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#,
            );
        }

        res.compile().expect("winres 編譯圖示與 Manifest 失敗");
    }
}
