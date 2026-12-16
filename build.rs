// Windows: put the app icon and version info into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/app.ico");
        r.set("ProductName", "NaviMusic Desktop");
        r.set("FileDescription", "NaviMusic Desktop");
        if let Err(e) = r.compile() {
            println!("cargo:warning=icon: {e}");
        }
    }
}
