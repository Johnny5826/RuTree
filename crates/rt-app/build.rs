// Embed the RuTree application icon and version metadata on Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/images/logo.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/images/logo.ico")
            .set_language(0x0804)
            .set("ProductName", "RuTree")
            .set("CompanyName", "OPC")
            .set("FileDescription", "RuTree Git 客户端")
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .set("FileVersion", env!("CARGO_PKG_VERSION"))
            .set("LegalCopyright", "MIT License");
        // gpui_platform already embeds the asInvoker / PerMonitorV2 manifest;
        // adding a second RT_MANIFEST conflicts in GNU ld, so only icon + version.
        res.compile().expect("compile Windows resources");
    }
}
