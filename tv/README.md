# NaviMusic TV (Samsung TV)

App nghe YouTube Music cho Samsung TV chạy Tizen 4.0 trở lên (đời 2018 trở lên). Chạy riêng trên TV, không cần bật máy tính, không cần đăng nhập.

## Cài lần đầu (khoảng 10 phút, làm một lần)

Samsung chỉ cho cài app ngoài kho khi app được ký riêng cho TV của bạn. Công cụ miễn phí [Apps2Samsung](https://github.com/Apps2Samsung/Apps2Samsung/releases) (của bên thứ ba, có tiếng Việt) làm việc đó. TV và điện thoại/máy tính phải chung Wi-Fi.

1. Tải [NaviMusicTV.wgt](https://github.com/gosu821/NaviMusic-Desktop-/releases/download/tv/NaviMusicTV.wgt).
2. Cài Apps2Samsung: Android tải file `-android.apk`, Windows tải file `-win-x64.zip`.
3. Trên TV: mở **Ứng dụng (Apps)**, bấm `1 2 3 4 5` (remote không có phím số thì dùng bàn phím số trên màn hình). Bật **Developer Mode**, nhập **Host PC IP** là IP của điện thoại/máy tính đang chạy Apps2Samsung (app có hiện IP này), bấm OK.
4. Giữ nút nguồn trên remote tới khi TV khởi động lại.
5. Mở Apps2Samsung, chọn TV, chọn **Cài tệp .wgt hoặc .tpk**, chọn `NaviMusicTV.wgt`. Lần đầu công cụ mở trang đăng nhập Samsung để tạo chứng chỉ.
6. Mở **NaviMusic** trong danh sách ứng dụng của TV.

## Cập nhật

Tự động. Mỗi lần mở, app tải giao diện và lõi mới nhất từ release `tv`. Chỉ phải cài lại khi Cài đặt > Chẩn đoán báo "cần cài lại app" hoặc khi chứng chỉ Samsung hết hạn.

## Remote

| Phím | Việc |
|---|---|
| Mũi tên, OK, Quay lại | Di chuyển, chọn, lùi |
| Đỏ | Thích bài đang chọn hoặc đang phát |
| Xanh lá | Phát bài đang chọn tiếp theo |
| Vàng | Danh sách chờ |
| Xanh dương | Mở/đóng màn hình đang phát |
| Phát/Dừng, Tới, Lùi | Điều khiển nhạc |

Trên thanh thời gian: trái/phải tua 10 giây.

## Khi có lỗi

Vào Cài đặt trong app, chụp phần **Chẩn đoán**.

## Cho người sửa code

- `index.html`: vỏ, bật dịch vụ nền rồi tải `app.js`, `app.css` từ nó.
- `service/service.js`: máy chủ nhỏ trên TV (127.0.0.1:8931), tự cập nhật. `service/core.js`: lấy dữ liệu và luồng nhạc, viết theo `src/ytmapi.rs`, `src/ytm.rs`, `src/innertube.rs`, `src/lyrics.rs`. Cả hai là ES5 (Node.js 4 trên TV 2018).
- `js/app.js`, `css/app.css`: giao diện (Chromium 56).
- Phát hành: tăng `version` trong `version.json` rồi đẩy lên `main`. Đổi `index.html`, `config.xml` hoặc `service.js` thì tăng cả `shell`: bản đã cài sẽ báo cần cài lại thay vì tự cập nhật.
- Thử: `python3 tv/test/ui.py` (YouTube giả, bấm như remote), `node tv/test/live.js` (YouTube thật).
