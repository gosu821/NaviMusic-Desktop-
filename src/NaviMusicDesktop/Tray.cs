using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using WF = System.Windows.Forms;

namespace NaviMusicDesktop
{
    /// <summary>Bieu tuong khay he thong: cham trang tren nen den (kieu Nothing), cham do khi co ban moi.</summary>
    public sealed class Tray : IDisposable
    {
        readonly WF.NotifyIcon ni;
        Icon cur;

        public Tray(Action show, Action quit)
        {
            ni = new WF.NotifyIcon { Text = "NaviMusic Desktop", Visible = true };
            var m = new WF.ContextMenuStrip();
            m.Items.Add("Mở NaviMusic Desktop", null, (s, e) => show());
            m.Items.Add("Thoát", null, (s, e) => quit());
            ni.ContextMenuStrip = m;
            ni.MouseClick += (s, e) => { if (e.Button == WF.MouseButtons.Left) show(); };
            SetBadge(false);
        }

        public void SetBadge(bool on)
        {
            var bmp = new Bitmap(32, 32);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.Clear(Color.Transparent);
                g.FillEllipse(Brushes.Black, 1, 1, 30, 30);
                for (int y = 0; y < 3; y++) for (int x = 0; x < 3; x++)
                    g.FillEllipse(Brushes.White, 7 + x * 7, 7 + y * 7, 4, 4);
                if (on) g.FillEllipse(new SolidBrush(Color.FromArgb(215, 25, 33)), 19, 1, 12, 12);
            }
            var old = cur;
            cur = Icon.FromHandle(bmp.GetHicon());
            ni.Icon = cur;
            old?.Dispose();
        }

        public void Balloon(string title, string text)
        {
            try { ni.ShowBalloonTip(6000, title, text, WF.ToolTipIcon.Info); } catch { }
        }

        public void Dispose() { ni.Visible = false; ni.Dispose(); }
    }
}
