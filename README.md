<img src="docs/icon.png" width="96" alt="icon">

# NaviMusic Desktop (Windows)

App Windows nghe YouTube Music và điều khiển màn hình **ESP32-S3 NaviMusic** (JC3248W535, 3,5 inch) qua **Bluetooth LE** (desktop mode).

Từ bản 3.0, phần nghe nhạc là **[ytm-rs](https://github.com/grapedjuice/ytm-rs)** của grapedjuice (Rust, egui, rodio), lấy nguyên mã nguồn, cộng thêm phần ESP32 của NaviMusic. Vì vậy app theo giấy phép **GPL-3.0** như ytm-rs (xem `LICENSE`); ghi công ytm-rs giữ nguyên. README gốc của ytm-rs: [docs/ytm-rs-README.md](docs/ytm-rs-README.md).

- Firmware ESP32: [gosu821/NaviMusicESP32-S3](https://github.com/gosu821/NaviMusicESP32-S3) (từ v8.37)
- App Android: [gosu821/NaviMusic-APK](https://github.com/gosu821/NaviMusic-APK) (từ v8.45)

## Tính năng
- **Toàn bộ giao diện và trình phát của ytm-rs** (0.4.2, nhánh main): trang chủ, khám phá, thư viện, tìm kiếm, nghệ sĩ, đĩa nhạc, danh sách phát; màn Đang phát với lời bài hát lớn chạy theo nhạc (karaoke từng chữ khi có), 30 chủ đề giao diện có kính mờ thật, mini player, bộ chỉnh âm, crossfade, Last.fm, Discord, phím tắt, khay hệ thống.
- Đăng nhập Google bằng cửa sổ của ytm-rs. Lần đầu mở bản 3.0, app tự dùng lại đăng nhập đã có ở bản 2.x (`%APPDATA%\NaviMusicDesktop\account.json`) nên không phải đăng nhập lại.
- Chạy tách riêng với ytm-rs nếu máy có cài: dữ liệu ở `%APPDATA%\NaviMusicDesktop\ytm`, đăng nhập và mục khởi động cùng Windows riêng.
- Chỉ phát trực tuyến: nút Tải bài, mục Tải xuống và mục Cài đặt › Tải xuống của ytm-rs bị tắt.
- **Cài đặt › ESP32**: trạng thái kết nối, phiên bản firmware, CPU / RAM / pin; gửi tên bài, ca sĩ, **bài tiếp theo** (từ hàng chờ), ảnh bìa, lời bài hát lên ESP32. Lời là đúng lời app đang hiện (nguồn và độ lệch theo cài đặt Lyrics của app), kèm thời gian từng chữ khi nguồn có karaoke, để ESP32 (firmware 8.40 trở lên) cho câu đang hát sáng dần từng chữ. Nút và cử chỉ trên ESP32 điều khiển phát / dừng, bài trước / sau của app (như phím media), âm lượng Windows.
- Vẫn nhận nhạc từ trình phát khác trên Windows (Spotify, trình duyệt, ...) khi app không phát.
- Màn chờ ESP32: đồng hồ, ảnh nền Windows hoặc ảnh tự chọn (tối đa 20 ảnh, chỉnh thời gian đổi ảnh); bật / tắt lời trên ESP32; âm lượng laptop.
- **Tự theo ytm-rs nightly**: mỗi 3 giờ GitHub Actions xem ytm-rs có bản nightly mới không; có thì ghép vào, tăng phiên bản (3.0.x), chạy thử, build và phát hành, app trên máy tự thấy bản mới như mọi lần cập nhật. Nếu gặp lỗi, workflow tự sửa (giải xung đột, ưu tiên phần NaviMusic; `cargo fix`; chạy lại test và build bị lỗi ngẫu nhiên). Chỉ phát hành khi build và test đạt. Mỗi lần phải tự sửa hoặc không sửa được, GitHub tạo một Issue kèm tóm tắt lỗi, log debug và gửi mail.
- **App cho Samsung TV** (Tizen 4.0+, đời 2018 trở lên), trong thư mục `tv/`: chạy riêng trên TV, trang chủ, khám phá, tìm kiếm, đài phát, thư viện trên TV, lời chạy từng chữ, điều khiển bằng remote, tự cập nhật. Cách cài: [tv/README.md](tv/README.md).
- Cập nhật firmware ESP32 qua Bluetooth (từ GitHub Release hoặc **Nạp file .bin**). Cập nhật app từ Release của repo này (token GitHub chỉ đọc, chỉ lưu trên máy); trình cập nhật riêng của ytm-rs bị tắt.

## Cài đặt
1. Máy đang chạy bản 2.x tự cập nhật lên 3.0 (Cài đặt › Kiểm tra cập nhật). Hoặc tải `NaviMusicDesktop.exe` ở **Releases** rồi chạy.
2. Bật Bluetooth trên laptop, bật ESP32 ở gần. App tự tìm và nối.
3. **Cài đặt › ESP32**: dán token GitHub chỉ đọc (Contents: Read cho NaviMusic-Desktop- và NaviMusicESP32-S3) để nhận bản cập nhật. Cài đặt ESP32 và token lưu ở `%APPDATA%\NaviMusicDesktop\settings.json`.

## Build
- Rust stable (edition 2024). Phiên bản app nằm ở `version` trong `Cargo.toml`.
- Phần ESP32 nằm trong `src/nav/`; chỗ nối với ytm-rs: `src/main.rs` (`nav::start`), `src/ui/mod.rs` (`nav::sync` mỗi khung hình), `src/ui/pages.rs` (mục Cài đặt › ESP32).
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`.
- GitHub Actions chạy thử trên Linux, build trên Windows mỗi lần đẩy lên main rồi tạo Release `v<version>` kèm `NaviMusicDesktop.exe`.

## Bản mới nhất
<!-- CHANGELOG:START -->
- **v3.0.10** (2026-12-22): theo ytm-rs v0.5.1-nightly.20261222
<!-- CHANGELOG:END -->
