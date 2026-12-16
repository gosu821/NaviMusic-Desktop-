using System;

namespace NaviMusic.Core
{
    public static class Geo
    {
        /// <summary>Vung cat giua anh nguon (x, y, w, h) de lap day khung dich ma khong meo.</summary>
        public static (int x, int y, int w, int h) CropFill(int sw, int sh, int dw, int dh)
        {
            if (sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0) return (0, 0, Math.Max(sw, 0), Math.Max(sh, 0));
            double rs = (double)sw / sh, rd = (double)dw / dh;
            if (rs > rd) { int w = (int)Math.Round(sh * rd); return ((sw - w) / 2, 0, w, sh); }
            int h = (int)Math.Round(sw / rd); return (0, (sh - h) / 2, sw, h);
        }
    }

    /// <summary>Lenh CTRL tu ESP32: "NEXT", "VOLS:-2", "ACK:C:12:1", ...</summary>
    public static class Cmd
    {
        public static (string name, string arg) Parse(string raw)
        {
            string c = (raw ?? "").Trim();
            int i = c.IndexOf(':');
            return i < 0 ? (c, "") : (c.Substring(0, i), c.Substring(i + 1));
        }
    }
}
