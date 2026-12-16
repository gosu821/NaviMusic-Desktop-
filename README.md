<img src="docs/icon.png" width="96" alt="icon">

# NaviMusic Desktop (Windows)

App Windows cho màn hình **ESP32-S3 NaviMusic** (JC3248W535, 3,5 inch): biến ESP32 trên bàn thành màn phụ của laptop qua **Bluetooth LE** (desktop mode).

- Firmware ESP32: [gosu821/NaviMusicESP32-S3](https://github.com/gosu821/NaviMusicESP32-S3) (từ v8.37)
- App Android: [gosu821/NaviMusic-APK](https://github.com/gosu821/NaviMusic-APK) (từ v8.45)

## Tính năng
- Chạy nền ở khay hệ thống, tự khởi động cùng Windows, tự tìm và nối ESP32.
- Điện thoại và laptop nối ESP32 cùng lúc: laptop lo phần nhạc, điện thoại vẫn lo cuộc gọi, thông báo, bản đồ, cảnh báo tốc độ.
- Nhạc từ mọi trình phát trên Windows (Spotify, trình duyệt, Apple Music, ...): tên bài, ca sĩ, ảnh bìa, thời gian. Nút và cử chỉ trên ESP32 điều khiển phát / dừng, bài trước / sau, âm lượng Windows.
- Tích hợp [ytm-rs](https://github.com/grapedjuice/ytm-rs): tab **Tìm nhạc** tìm bài trên YouTube Music, bấm là ytm-rs phát ngay hoặc thêm vào sau bài đang phát; xem và bấm danh sách **Tiếp theo**. Khi nghe bằng ytm-rs, ESP32 hiện cả bài tiếp theo như bên điện thoại (cần bật trong ytm-rs: Settings › Connections › Stream Deck). Tiếp theo và Thêm vào hàng chờ cần ytm-rs 0.4.3 nightly trở lên; bản 0.4.2 vẫn tìm, phát, dừng, chuyển bài được.
- Lời bài hát chạy theo nhạc, cùng nguồn với app Android (Musixmatch, LRCLIB, NetEase).
- Thanh trên ESP32 hiện giờ, CPU, RAM, pin laptop.
- Màn chờ chọn được: đồng hồ, ảnh nền Windows hiện tại, hoặc ảnh tự chọn (tối đa 20 ảnh, trình chiếu, chỉnh thời gian đổi ảnh).
- Cập nhật từ xa: tự kiểm tra bản mới trên GitHub Release (token chỉ đọc, chỉ lưu trên máy), thông báo, tự tải và cài lại. Cập nhật luôn firmware ESP32 qua Bluetooth từ app này. Nút **Nạp file .bin** gửi `firmware_ota.bin` có sẵn trên máy sang ESP32, không cần token.
- Giao diện kiểu Nothing: chữ ma trận điểm, đen trắng điểm đỏ, sáng / tối / theo Windows.

## Cài đặt
1. Vào **Releases**, tải `NaviMusicDesktop.exe` (1 file, không cần cài .NET).
2. Chạy file. Lần đầu app tự cài vào `%LOCALAPPDATA%\Programs\NaviMusic Desktop` và tạo lối tắt có icon ngoài Desktop và trong Start Menu. Windows SmartScreen có thể cảnh báo vì file chưa ký: bấm **More info** rồi **Run anyway**.
3. Bật Bluetooth trên laptop, bật ESP32 ở gần. App tự tìm và nối (không cần ghép đôi trong Cài đặt Windows).
4. Tab **Cài đặt**: dán token GitHub chỉ đọc (fine-grained, quyền Contents: Read cho 2 repo NaviMusic-Desktop- và NaviMusicESP32-S3) để nhận bản cập nhật.

Cài đặt và token lưu ở `%APPDATA%\NaviMusicDesktop\settings.json`.

## Build
- .NET 8 SDK, Windows 10 19041 trở lên.
- `dotnet run --project tests/ProtoTests` (bài thử giao thức BLE, lời bài hát, phiên bản).
- `dotnet publish src/NaviMusicDesktop/NaviMusicDesktop.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o out`
- GitHub Actions build mỗi lần đẩy lên main và tạo Release `v<Version>`.

### Bản Rust (nhánh `rust-rewrite`, đang thử)
- Viết lại cùng tính năng bằng Rust: `rust/core` (giao thức BLE, bộ não, lời bài hát, kiểm thử được trên mọi hệ điều hành) và `rust/desktop` (app Windows, giao diện egui).
- `cd rust`, `cargo test --workspace`, `cargo build --release -p navimusic-desktop`.
- `NaviMusicDesktop.exe --selftest out.txt` tự kiểm tra trên máy Windows (mạng thật, ytm-rs giả, ESP32 giả), không cần laptop hay ESP32.
- ytm-rs chỉ được nói chuyện qua WebSocket như một chương trình riêng, không dùng mã nguồn của nó.
- Có thêm trình phát NaviMusic trong app: tab **Tìm nhạc** phát bài và radio của bài ngay trong app khi không mở ytm-rs, có hàng chờ, tự phát bài tiếp theo, nút trên ESP32 điều khiển được. Âm thanh lấy bằng yt-dlp (chương trình riêng, giấy phép Unlicense, app tự tải bản mới nhất khi cần). Chọn nguồn nhạc trong tab **Cài đặt** › Nguồn nhạc.

## Bản mới nhất
<!-- CHANGELOG:START -->
- **v1.1.1** (2026-12-17): nhan ra ytm-rs 0.4.2 (chua co hang cho) va bao ro, tim ytm-rs ban portable de nut Phat chay
<!-- CHANGELOG:END -->
