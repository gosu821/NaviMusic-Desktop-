// Gan icon va thong tin phien ban vao exe (khong co thi van build tiep).
fn main() {
    println!("cargo:rerun-if-changed=../../src/NaviMusicDesktop/Assets/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../../src/NaviMusicDesktop/Assets/app.ico");
    r.set("ProductName", "NaviMusic Desktop");
    r.set("FileDescription", "NaviMusic Desktop");
    if let Err(e) = r.compile() {
        println!("cargo:warning=không gắn được icon: {e}");
    }
}
