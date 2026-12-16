# Checks that yt-dlp (+deno) can resolve an audio stream URL and that the URL serves byte ranges.
OUT=$1
VID=$(cat $OUT/vid.txt)
echo "vid=$VID"
set -x
curl -sSL -o yt-dlp.exe https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe
./yt-dlp.exe --version
./yt-dlp.exe --help | grep -i -A3 "js-runtimes"
./yt-dlp.exe -v -f "140/bestaudio[ext=m4a]" --print urls "https://music.youtube.com/watch?v=$VID" > url_nojs.txt 2> $OUT/log_nojs.txt
tail -25 $OUT/log_nojs.txt
curl -sSL -o deno.zip https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip
unzip -o deno.zip
./deno.exe --version
./yt-dlp.exe -v --js-runtimes "deno:$(pwd)/deno.exe" -f "140/bestaudio[ext=m4a]" -J "https://music.youtube.com/watch?v=$VID" > $OUT/ytdlp_info.json 2> $OUT/log_js.txt
tail -25 $OUT/log_js.txt
./yt-dlp.exe --js-runtimes "deno:$(pwd)/deno.exe" -f "140/bestaudio[ext=m4a]" --print urls "https://music.youtube.com/watch?v=$VID" > url_js.txt
for f in url_nojs.txt url_js.txt; do
  U=$(head -1 $f)
  echo "$f: ${U:0:90}"
  [ -n "$U" ] && curl -s -o $OUT/part_$f.m4a -r 0-299999 -w "code=%{http_code} size=%{size_download}\n" "$U"
  [ -n "$U" ] && curl -s -o /dev/null -r 2000000-2099999 -w "mid code=%{http_code} size=%{size_download}\n" "$U"
done
ls -la $OUT
