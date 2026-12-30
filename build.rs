//! Embed the icon and version details in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/windows/voice-training-pro.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/windows/voice-training-pro.ico")
        .set("ProductName", "Voice Training Pro")
        .set("FileDescription", "Voice Training Pro")
        .set("CompanyName", "Voice Training Pro contributors")
        .set("LegalCopyright", "MIT License")
        .set("OriginalFilename", "voice-training-pro.exe");
    if let Err(e) = res.compile() {
        // A missing resource compiler only costs the icon.
        println!("cargo:warning=could not embed Windows resources: {e}");
    }
}
