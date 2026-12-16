//! File pickers (Windows dialogs).

#[cfg(windows)]
pub fn pick_images() -> Option<Vec<String>> {
    rfd::FileDialog::new()
        .set_title("Chọn ảnh cho màn chờ ESP32")
        .add_filter("Ảnh", &["jpg", "jpeg", "png", "bmp", "webp", "gif"])
        .pick_files()
        .map(|v| v.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
}

#[cfg(windows)]
pub fn pick_bin() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title("Chọn firmware ESP32").add_filter("Firmware", &["bin"]).pick_file()
}

#[cfg(not(windows))]
pub fn pick_images() -> Option<Vec<String>> {
    None
}

#[cfg(not(windows))]
pub fn pick_bin() -> Option<std::path::PathBuf> {
    None
}
