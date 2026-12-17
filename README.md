<img src="docs/icon.png" width="96" alt="icon">

# NaviMusic Desktop (Windows)

App Windows nghe YouTube Music và điều khiển màn hình **ESP32-S3 NaviMusic** (JC3248W535, 3,5 inch): biến ESP32 trên bàn thành màn phụ của laptop qua **Bluetooth LE** (desktop mode).

- Firmware ESP32: [gosu821/NaviMusicESP32-S3](https://github.com/gosu821/NaviMusicESP32-S3) (từ v8.37)
- App Android: [gosu821/NaviMusic-APK](https://github.com/gosu821/NaviMusic-APK) (từ v8.45)

## Tính năng
- **Tab nhạc YouTube Music ngay trong app** (bản 2.0, viết lại bằng Rust): Trang chủ, Khám phá, Bảng xếp hạng, Tâm trạng và thể loại, Bản phát hành mới; tìm bài, nghệ sĩ, đĩa nhạc, danh sách phát (có gợi ý khi gõ, lọc theo loại); trang nghệ sĩ, đĩa nhạc, danh sách phát với nút Phát, Trộn bài, Radio.
- **App tự phát nhạc**, không cần ytm-rs hay trình duyệt: hàng chờ Tiếp theo (bấm để chuyển bài, chuột phải để đưa lên / xuống / bỏ), Phát tiếp theo, Thêm vào hàng chờ, trộn bài, lặp lại (tắt / cả danh sách / một bài), tự phát bài tương tự khi hết hàng chờ, tua, âm lượng riêng, phím Space để phát / dừng. Nhớ hàng chờ và vị trí khi tắt app.
- **Đăng nhập Google** (bản 2.1): đăng nhập bằng một cửa sổ Chrome / Edge riêng (app đọc cookie qua cổng DevTools rồi tự đóng, không đụng Chrome đang dùng), hoặc cửa sổ của app (WebView2), hoặc lấy đăng nhập YouTube từ trình duyệt (Firefox ổn định nhất). Trang chủ gợi ý theo gu của bạn, mục Thư viện có Bài hát đã thích, Danh sách phát, Đã nghe gần đây, nút Thích ở thanh phát. Cookie đăng nhập chỉ lưu trên máy (`%APPDATA%\NaviMusicDesktop\account.json`), chỉ gửi cho YouTube; Đăng xuất trong Cài đặt.
- Ô tìm kiếm có khung gợi ý nổi: tìm gần đây, từ khóa gợi ý và kết quả nhanh (bài, nghệ sĩ, video) bấm được ngay.
- Lời bài hát chạy theo nhạc trong app (bấm một dòng để tua tới), màn **Đang phát** ảnh bìa lớn và lời.
- Chỉ phát trực tuyến, không lưu nhạc về máy. Luồng âm thanh lấy bằng yt-dlp và deno (chương trình riêng, app tự tải lần đầu, nút Cập nhật yt-dlp trong Cài đặt). Khi YouTube đòi xác minh, có thể chọn dùng đăng nhập YouTube của trình duyệt.
- ESP32 desktop mode qua **Bluetooth LE**: tên bài, ca sĩ, **bài tiếp theo** (lấy từ hàng chờ của app), ảnh bìa, lời bài hát chạy theo nhạc. Nút và cử chỉ trên ESP32 điều khiển phát / dừng, bài trước / sau của app, âm lượng Windows.
- Vẫn nhận nhạc từ trình phát khác trên Windows (Spotify, trình duyệt, ...) khi app không phát.
- Điện thoại và laptop nối ESP32 cùng lúc: laptop lo phần nhạc, điện thoại vẫn lo cuộc gọi, thông báo, bản đồ, cảnh báo tốc độ.
- Mục **ESP32 và màn chờ** gộp: trạng thái kết nối, phiên bản firmware, giờ, CPU, RAM, pin; màn chờ chọn được đồng hồ, ảnh nền Windows hoặc ảnh tự chọn (tối đa 20 ảnh, chỉnh thời gian đổi ảnh); bật / tắt lời trên ESP32; âm lượng laptop.
- Chạy nền ở khay hệ thống, tự khởi động cùng Windows, tự cài vào Programs và tạo lối tắt có icon.
- Cập nhật từ xa: tự kiểm tra bản mới trên GitHub Release (token chỉ đọc, chỉ lưu trên máy), tự tải và cài lại. Cập nhật firmware ESP32 qua Bluetooth, hoặc **Nạp file .bin** có sẵn trên máy.
- Giao diện kiểu Nothing kèm kính mờ: chữ ma trận điểm, đen trắng điểm đỏ, nền là ảnh bìa bài đang phát làm mờ, các khung kính bo tròn nổi lên trên với khe hở xung quanh; sáng / tối / theo Windows. App tự phóng to theo cỡ cửa sổ (toàn màn hình to hơn). Ảnh bìa cắt vừa khung, không bị méo. Cửa sổ trong suốt kiểu acrylic: thấy desktop phía sau bị làm mờ (Windows 11 và Windows 10; nếu máy không hỗ trợ, app tự mở lại ở chế độ thường). Menu và popup cũng là kính. Tiêu đề trang chữ thường, Cài đặt chỉ còn tài khoản, chung, cập nhật và mục Nâng cao thu gọn (token, cookie, yt-dlp); giải thích gọn vào nút **?**. Thanh bên gọn: 5 mục chính, mục thư viện khi đã đăng nhập, và một hàng icon nhỏ cho Đang phát, ESP32 (chấm xanh khi đã kết nối), Cài đặt, Nhật ký.

## Cài đặt
1. Vào **Releases**, tải `NaviMusicDesktop.exe` (1 file). Máy đang chạy bản 1.x sẽ tự cập nhật lên 2.0.
2. Chạy file. Lần đầu app tự cài vào `%LOCALAPPDATA%\Programs\NaviMusic Desktop` và tạo lối tắt ngoài Desktop và trong Start Menu. Windows SmartScreen có thể cảnh báo vì file chưa ký: bấm **More info** rồi **Run anyway**.
3. Bài đầu tiên phát lâu hơn một chút vì app tải yt-dlp và deno vào `%LOCALAPPDATA%\NaviMusic Desktop\tools`. Nếu app báo YouTube yêu cầu xác minh: **Cài đặt › Phát nhạc**, chọn trình duyệt đã đăng nhập YouTube (Firefox ổn định nhất).
4. Bật Bluetooth trên laptop, bật ESP32 ở gần. App tự tìm và nối (không cần ghép đôi trong Cài đặt Windows).
5. **Cài đặt**: dán token GitHub chỉ đọc (fine-grained, quyền Contents: Read cho 2 repo NaviMusic-Desktop- và NaviMusicESP32-S3) để nhận bản cập nhật.

Cài đặt và token lưu ở `%APPDATA%\NaviMusicDesktop\settings.json` (giữ nguyên từ bản 1.x).

## Build
- Rust stable (edition 2024). Phiên bản app nằm ở `version` trong `Cargo.toml`.
- `cargo test --lib` (giao thức BLE, lời bài hát, trang YouTube Music đã lưu, hàng chờ, luồng nhạc, giải mã AAC).
- `cargo test --lib -- --ignored live_` (gọi YouTube Music thật, tải yt-dlp và deno).
- `cargo build --release`, rồi `NaviMusicDesktop.exe --selftest` mở cửa sổ, vẽ mọi trang rồi thoát.
- GitHub Actions chạy các bài thử trên Linux và Windows mỗi lần đẩy lên main rồi tạo Release `v<version>`.

## Bản mới nhất
<!-- CHANGELOG:START -->
- **v2.4.0** (2026-12-17): nền kính mờ acrylic xuyên thấy desktop (Windows 10 và 11)
<!-- CHANGELOG:END -->
