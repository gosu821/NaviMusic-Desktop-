using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using NaviMusic.Core;

namespace NaviMusicDesktop
{
    /// <summary>Cat / thu nho anh va nen JPEG baseline (JPEGDEC tren ESP32 khong doc JPEG progressive).</summary>
    public static class ImageUtil
    {
        static readonly ImageCodecInfo Jpeg = ImageCodecInfo.GetImageEncoders().First(c => c.FormatID == ImageFormat.Jpeg.Guid);

        public static byte[] Fill(byte[] src, int w, int h, int maxBytes)
        {
            using (var ms = new MemoryStream(src))
            using (var img = Image.FromStream(ms))
                return Fill(img, w, h, maxBytes);
        }

        public static byte[] FillFile(string path, int w, int h, int maxBytes)
        {
            using (var img = Image.FromFile(path))
                return Fill(img, w, h, maxBytes);
        }

        public static byte[] Fill(Image img, int w, int h, int maxBytes)
        {
            var (x, y, cw, chh) = Geo.CropFill(img.Width, img.Height, w, h);
            using (var bmp = new Bitmap(w, h, PixelFormat.Format24bppRgb))
            {
                using (var g = Graphics.FromImage(bmp))
                {
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    g.CompositingQuality = CompositingQuality.HighQuality;
                    g.DrawImage(img, new Rectangle(0, 0, w, h), new Rectangle(x, y, cw, chh), GraphicsUnit.Pixel);
                }
                for (long q = 82; ; q -= 8)
                {
                    using (var o = new MemoryStream())
                    using (var ep = new EncoderParameters(1))
                    {
                        ep.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, q);
                        bmp.Save(o, Jpeg, ep);
                        if (o.Length <= maxBytes || q <= 34) return o.ToArray();
                    }
                }
            }
        }

        /// <summary>Anh xem truoc nho cho giao dien (PNG).</summary>
        public static byte[] Thumb(string path, int w, int h)
        {
            try { return FillFile(path, w, h, 1 << 20); } catch { return null; }
        }
    }
}
