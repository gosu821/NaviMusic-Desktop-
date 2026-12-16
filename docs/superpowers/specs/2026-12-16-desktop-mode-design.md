# NaviMusic Desktop + desktop mode trên ESP32 (thiết kế)

## Mục đích
Để ESP32 trên bàn làm màn phụ cho laptop Windows: điều khiển nhạc đang phát trên máy tính, chỉnh âm lượng, xem thông số máy, màn chờ ảnh. Kết nối Bluetooth LE trực tiếp với laptop, không dùng WiFi.

## Đã chốt với người dùng
- Desktop mode cũ (ảnh Bing, thời tiết, AQI qua WiFi) bị xóa và viết lại toàn bộ.
- Phương án A: điện thoại và laptop cùng nối ESP32. Laptop nối => màn nhạc lấy nhạc của laptop. Điện thoại vẫn gửi cuộc gọi, thông báo, cảnh báo tốc độ, bản đồ.
- Mỗi dự án đều cập nhật từ xa (OTA): app Android (đã có), firmware ESP32 (đã có, qua app Android), app Windows (mới).
- Màn chờ chuyển được giữa: đồng hồ, ảnh nền Windows hiện tại, ảnh tự chọn trong app Windows.
- Thông báo Windows: chưa làm.

## App Windows (repo này)
- C# .NET 8, chạy nền với biểu tượng ở khay hệ thống, tự khởi động cùng Windows, tự tìm và nối ESP32 (BLE GATT, dịch vụ NaviMusic).
- Nhạc: bộ điều khiển media của Windows (GlobalSystemMediaTransportControlsSessionManager): tên bài, ca sĩ, ảnh bìa, thời gian, phát/dừng/trước/sau, từ mọi trình phát (Spotify, trình duyệt, ...).
- Âm lượng hệ thống: đặt / tắt tiếng theo lệnh từ ESP32.
- Lời bài hát: cùng nguồn với app Android.
- Thông số: CPU %, RAM %, pin laptop, giờ.
- Màn chờ: đồng hồ / ảnh nền Windows / ảnh tự chọn (trình chiếu, đổi mỗi N phút). Ảnh thu về kích thước màn ESP32 và gửi dạng JPEG qua kênh ảnh sẵn có.
- Cập nhật: GitHub Release (`NaviMusicDesktop.exe`), đọc bằng token chỉ đọc giống app Android; tự kiểm tra, thông báo, tự tải, cài lại khi người dùng đồng ý.
- Cập nhật firmware ESP32 cũng làm được từ app Windows (cùng giao thức OTA qua BLE).
- GitHub Actions build file `.exe` mỗi lần đẩy lên main và tạo Release `v<phiên bản>`.

## Firmware
- Cho phép nhiều kết nối cùng lúc (bỏ "chỉ giữ kết nối mới nhất"); nhớ kết nối nào là laptop.
- Laptop gửi lệnh nhận diện => bật desktop mode; laptop ngắt => về chế độ thường.
- Nhạc: khi desktop mode bật, màn nhạc dùng dữ liệu từ laptop; lệnh nút / cử chỉ gửi về laptop.
- Thanh trên hiện giờ, CPU, RAM, pin laptop.
- Màn chờ desktop: đồng hồ hoặc ảnh do laptop gửi.

## Ngoài phạm vi (lúc này)
- Thông báo Windows.
- Ảnh Bing, thời tiết, AQI, WiFi.

## Để lại cho người làm
- Kiểm tra giới hạn số kết nối của NimBLE-Arduino trong bản đang dùng.
- Tên lệnh BLE cụ thể cho desktop mode.
