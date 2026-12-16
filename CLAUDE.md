## Approach
- Read existing files before writing. Don't re-read unless changed.
- Thorough in reasoning, concise in output.
- Skip files over 100KB unless required.
- No sycophantic openers or closing fluff.
- No emojis or em-dashes.
- Do not guess APIs, versions, flags, commit SHAs, or package names. Verify by reading code or docs before asserting.

## README
- Khi thêm hoặc đổi tính năng: cập nhật mục "Tính năng" trong README.md cùng commit đó.
- Commit phát hành ghi dạng `vX.Y.Z: mô tả ngắn` để workflow `readme.yml` tự ghi vào mục "Bản mới nhất". Không sửa tay khối giữa `<!-- CHANGELOG:START -->` và `<!-- CHANGELOG:END -->`.
- Phiên bản app nằm ở `<Version>` trong `src/NaviMusicDesktop/NaviMusicDesktop.csproj`; CI tạo Release `v<Version>` kèm `NaviMusicDesktop.exe`.
