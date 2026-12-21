fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    println!("cargo:rerun-if-changed=../metadata.json");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string("../metadata.json").expect("metadata.json")).expect("metadata.json is JSON");
    let version = meta["APP_VERSION"].as_str().expect("APP_VERSION");
    let parts: Vec<u64> = version.split('.').map(|p| p.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().expect("APP_VERSION is YYYY.MM.XX[b]")).collect();
    assert_eq!(parts.len(), 3, "APP_VERSION is YYYY.MM.XX[b]");
    let packed = parts[0] << 48 | parts[1] << 32 | parts[2] << 16;

    let mut res = winresource::WindowsResource::new();
    res.set_icon_with_id("assets/icons/icon.ico", "1");
    res.set_version_info(winresource::VersionInfo::FILEVERSION, packed);
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
    res.set("FileVersion", version);
    res.set("ProductVersion", version);
    res.set("ProductName", "Better Trove Tools");
    res.set("FileDescription", "Better Trove Tools");
    res.set("CompanyName", "Aallyn Reed");
    res.set("LegalCopyright", "Aallyn Reed 2026-Present");
    res.set("OriginalFilename", "BetterTroveTools.exe");
    res.set("InternalName", "BetterTroveTools");
    res.compile().expect("Windows resources");
}
