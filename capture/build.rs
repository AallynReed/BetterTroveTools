fn main() {
    println!("cargo:rerun-if-changed=../metadata.json");
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string("../metadata.json").expect("metadata.json")).expect("metadata.json is JSON");
    let version = meta["APP_VERSION"].as_str().expect("APP_VERSION");
    println!("cargo:rustc-env=BTT_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Load DLLs from System32 only: `install` runs elevated from the app's own folder.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");

    println!("cargo:rerun-if-changed=../native/assets/icons/icon.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon_with_id("../native/assets/icons/icon.ico", "1");
    res.set("FileVersion", version);
    res.set("ProductVersion", version);
    res.set("ProductName", "Better Trove Tools");
    res.set("FileDescription", "Better Trove Tools capture service");
    res.set("CompanyName", "Aallyn Reed");
    res.set("LegalCopyright", "Aallyn Reed 2026-Present");
    res.set("OriginalFilename", "BetterTroveToolsCapture.exe");
    res.set("InternalName", "BetterTroveToolsCapture");
    res.compile().expect("Windows resources");
}
