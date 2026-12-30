// Shared by the RuTree native Windows binaries (main app and installer).
pub fn embed(description: &str) {
    let icon = "../../assets/images/logo.ico";
    println!("cargo:rerun-if-changed={icon}");
    let version = env!("CARGO_PKG_VERSION");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(icon)
        .set_language(0x0804)
        .set("ProductName", "RuTree")
        .set("CompanyName", "OPC")
        .set("FileDescription", description)
        .set("ProductVersion", version)
        .set("FileVersion", version)
        .set("LegalCopyright", "MIT License");
    // gpui_platform already embeds the asInvoker / PerMonitorV2 manifest;
    // adding a second RT_MANIFEST conflicts in GNU ld.
    resource.compile().expect("compile Windows resources");
}
