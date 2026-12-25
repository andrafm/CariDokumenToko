//! Ikon + info versi pada CariDokumenToko.exe (Windows). Ikon sama dengan versi Python: assets/ikon.ico.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/ikon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/ikon.ico")
            .set("ProductName", "Cari Dokumen Toko")
            .set("FileDescription", "Cari Dokumen Toko")
            .set("CompanyName", "AndraFM")
            .set("OriginalFilename", "CariDokumenToko.exe")
            .set("LegalCopyright", "© 2026 AndraFM");
        if let Err(e) = res.compile() {
            println!("cargo:warning=ikon tidak terpasang: {e}");
        }
    }
}
