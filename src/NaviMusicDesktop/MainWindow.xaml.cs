using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace NaviMusicDesktop
{
    public partial class MainWindow : Window
    {
        readonly DispatcherTimer timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(400) };
        Settings S => App.S;
        Desk D => App.Desk;
        bool loading = true, secDrag;
        DateTime volAt;
        string coverKeyShown = null;
        int logCount = -1;

        public MainWindow()
        {
            InitializeComponent();
            LoadSettings();
            timer.Tick += (s, e) => Refresh();
            timer.Start();
            Refresh();
            loading = false;
        }

        void LoadSettings()
        {
            SvClock.IsChecked = S.SaverMode == 0; SvWall.IsChecked = S.SaverMode == 1; SvCustom.IsChecked = S.SaverMode == 2;
            SecSlider.Value = Math.Clamp(S.SaverSec, 10, 600); TSec.Text = S.SaverSec + " giây";
            ThLight.IsChecked = S.Theme == "light"; ThDark.IsChecked = S.Theme == "dark"; ThSys.IsChecked = S.Theme == "system";
            SwAuto.IsChecked = S.AutoStart; SwLyr.IsChecked = S.Lyrics;
            SwChk.IsChecked = S.UpdCheck; SwNoti.IsChecked = S.UpdNotify; SwAutoUpd.IsChecked = S.UpdAuto;
            Tok.Password = S.GhToken;
            BuildImgList();
        }

        static string Mmss(long ms) { if (ms < 0) ms = 0; long s = ms / 1000; return s / 60 + ":" + (s % 60).ToString("00"); }

        void Refresh()
        {
            var n = D.Media.Now;
            bool con = D.Link.Connected;
            StatusText.Text = D.Link.Status;
            StatusDot.Fill = (Brush)FindResource(con ? "Ok" : "Accent");

            // nhac
            TTitle.Text = string.IsNullOrEmpty(n.Title) ? "Chưa có bài đang phát" : n.Title;
            TArtist.Text = n.Artist;
            TApp.Text = string.IsNullOrEmpty(n.App) ? "" : n.App.Split('!').Last().Replace(".exe", "").ToUpperInvariant();
            long pos = n.PosNow();
            PBar.Value = n.DurMs > 0 ? Math.Clamp(pos * 1000 / n.DurMs, 0, 1000) : 0;
            TPos.Text = Mmss(Math.Min(pos, n.DurMs > 0 ? n.DurMs : pos)); TDur.Text = Mmss(n.DurMs);
            PlayBtn.Content = n.Playing ? "" : "";
            if (DateTime.Now - volAt > TimeSpan.FromSeconds(1.5) && D.Vol >= 0) { loading = true; VolSlider.Value = D.Vol; loading = false; }
            TVol.Text = D.Vol >= 0 ? D.Vol + "%" : "";
            TLyr.Text = D.LyrLines != null ? "LỜI · " + D.LyrLines.Count + " DÒNG" : "";
            if (coverKeyShown != n.Key)
            {
                var th = D.Media.Thumb(n.Key);
                if (th != null || string.IsNullOrEmpty(n.Title))
                {
                    coverKeyShown = n.Key;
                    CoverBrush.ImageSource = th == null ? null : ToImage(th);
                }
            }

            // gio + may
            var now = DateTime.Now;
            DClock.Text = now.ToString("HH:mm");
            TDate.Text = now.ToString("dddd, dd/MM/yyyy", new System.Globalization.CultureInfo("vi-VN"));
            DCpu.Text = D.Cpu >= 0 ? D.Cpu.ToString() : "--";
            DRam.Text = D.Ram >= 0 ? D.Ram.ToString() : "--";
            DBat.Text = D.Bat >= 0 ? D.Bat.ToString() : "AC";
            TBatCap.Text = D.Bat < 0 ? "NGUỒN" : (D.Chg ? "PIN % +" : "PIN %");

            // ESP32
            TEsp.Text = con ? "Desktop mode" + (D.EspFw.Length > 0 ? " · v" + D.EspFw : D.EspVer.Length > 0 ? " · v8.36 (bản cũ)" : " · firmware cũ") : "Chưa kết nối";

            // man cho
            TSaver.Text = D.SaverStatus;
            CustomCard.Opacity = S.SaverMode == 2 ? 1 : 0.5;

            // cap nhat
            TVer.Text = "App: " + Updater.Current + (Updater.App != null ? "  ·  mới nhất " + Updater.App.Tag : "") +
                        "\nESP32: " + (D.EspVer.Length > 0 ? D.EspVer : (con ? "chưa rõ" : "chưa kết nối")) + (Updater.Fw != null ? "  ·  mới nhất " + Updater.Fw.Tag : "");
            TUpd.Text = Updater.LastError.Length > 0 ? "Lỗi: " + Updater.LastError :
                        Updater.CheckedAt == default ? "Chưa kiểm tra" : "Kiểm tra lúc " + Updater.CheckedAt.ToString("HH:mm") +
                        (Updater.AppNew ? " · có bản app mới" : "") + (Updater.FwNew(D.EspVer) ? " · có firmware mới" : "");
            BtnApp.IsEnabled = Updater.AppNew && !updBusy;
            BtnFw.IsEnabled = Updater.Fw != null && Updater.Fw.Url.Length > 0 && con && !updBusy && !D.OtaBusy;
            UpdDot.Visibility = Updater.AppNew || Updater.FwNew(D.EspVer) ? Visibility.Visible : Visibility.Collapsed;
            if (D.OtaBusy || D.OtaStatus.Length > 0 && !updBusy) TUpdMsg.Text = D.OtaStatus;
            if (D.OtaBusy) { UpdBar.Visibility = Visibility.Visible; UpdBar.Value = ParsePct(D.OtaStatus); }
            else if (!updBusy) UpdBar.Visibility = Visibility.Collapsed;

            // nhat ky
            if (PageLog.Visibility == Visibility.Visible)
            {
                var l = Log.Snapshot();
                if (l.Length != logCount) { logCount = l.Length; TLog.Text = string.Join("\n", l); LogScroll.ScrollToEnd(); }
            }
        }

        static double ParsePct(string s)
        {
            int i = s.LastIndexOf(':'); if (i < 0) return 0;
            return double.TryParse(s.Substring(i + 1).Trim().TrimEnd('%'), out double v) ? v : 0;
        }

        static BitmapImage ToImage(byte[] b)
        {
            try
            {
                var bi = new BitmapImage();
                using (var ms = new MemoryStream(b))
                {
                    bi.BeginInit(); bi.CacheOption = BitmapCacheOption.OnLoad; bi.DecodePixelWidth = 460; bi.StreamSource = ms; bi.EndInit();
                }
                bi.Freeze(); return bi;
            }
            catch { return null; }
        }

        // ------------------------------------------------------------ thanh tieu de + tab
        void Close_Click(object s, RoutedEventArgs e) => Hide();
        void Min_Click(object s, RoutedEventArgs e) => WindowState = WindowState.Minimized;
        void Theme_Click(object s, RoutedEventArgs e)
        {
            S.Theme = App.IsDark ? "light" : "dark"; S.Save(); App.ApplyTheme(S.Theme);
            loading = true; ThLight.IsChecked = S.Theme == "light"; ThDark.IsChecked = S.Theme == "dark"; ThSys.IsChecked = false; loading = false;
        }

        void Tab_Checked(object s, RoutedEventArgs e)
        {
            if (PageMusic == null) return;
            PageMusic.Visibility = TabMusic.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            PageSaver.Visibility = TabSaver.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            PageSet.Visibility = TabSet.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            PageLog.Visibility = TabLog.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            logCount = -1;
        }

        // ------------------------------------------------------------ nhac
        void Prev_Click(object s, RoutedEventArgs e) => D.Prev();
        void Next_Click(object s, RoutedEventArgs e) => D.Next();
        void Play_Click(object s, RoutedEventArgs e) => D.PlayPause();
        void Vol_Changed(object s, RoutedPropertyChangedEventArgs<double> e)
        {
            if (loading || VolSlider == null) return;
            volAt = DateTime.Now;
            int v = Volume.Set((int)e.NewValue);
            if (v >= 0) { D.Vol = v; TVol.Text = v + "%"; }
        }
        void Vol_Up(object s, MouseButtonEventArgs e) { if (D.Link.Connected && D.Vol >= 0) D.Link.Cfg("V" + D.Vol); }

        // ------------------------------------------------------------ man cho
        void Saver_Checked(object s, RoutedEventArgs e)
        {
            if (loading) return;
            S.SaverMode = SvClock.IsChecked == true ? 0 : SvWall.IsChecked == true ? 1 : 2;
            S.Save(); D.SaverChanged();
        }
        void Sec_Changed(object s, RoutedPropertyChangedEventArgs<double> e) { if (TSec != null) TSec.Text = (int)e.NewValue + " giây"; secDrag = true; }
        void Sec_Up(object s, MouseButtonEventArgs e)
        {
            if (!secDrag || loading) return;
            secDrag = false; S.SaverSec = (int)SecSlider.Value; S.Save();
            if (D.Link.Connected) D.Link.Cfg("AS" + S.SaverSec);
        }
        void SaverResend_Click(object s, RoutedEventArgs e) => D.SaverChanged();

        void AddImg_Click(object s, RoutedEventArgs e)
        {
            var dlg = new Microsoft.Win32.OpenFileDialog { Multiselect = true, Filter = "Ảnh|*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.webp" };
            if (dlg.ShowDialog(this) != true) return;
            foreach (var f in dlg.FileNames) if (!S.SaverImages.Contains(f) && S.SaverImages.Count < 20) S.SaverImages.Add(f);
            S.Save(); BuildImgList();
            if (S.SaverMode != 2) SvCustom.IsChecked = true; else D.SaverChanged();
        }
        void ClearImg_Click(object s, RoutedEventArgs e) { S.SaverImages.Clear(); S.Save(); BuildImgList(); D.SaverChanged(); }

        void BuildImgList()
        {
            ImgList.Children.Clear();
            foreach (var f in S.SaverImages.ToList())
            {
                var path = f;
                var g = new Grid { Width = 150, Height = 100, Margin = new Thickness(0, 0, 10, 10) };
                var b = new Border { CornerRadius = new CornerRadius(12), Background = (Brush)FindResource("Card2"), ClipToBounds = true };
                if (File.Exists(path))
                {
                    var bytes = ImageUtil.Thumb(path, 300, 200);
                    if (bytes != null) b.Background = new ImageBrush(ToImage(bytes)) { Stretch = Stretch.UniformToFill };
                }
                g.Children.Add(b);
                var x = new Button { Content = "", Style = (Style)FindResource("Chrome"), Width = 26, Height = 26, FontSize = 10, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 6, 6, 0), Background = (Brush)FindResource("Bg"), ToolTip = "Bỏ ảnh này" };
                x.Click += (s, e) => { S.SaverImages.Remove(path); S.Save(); BuildImgList(); D.SaverChanged(); };
                g.Children.Add(x);
                ImgList.Children.Add(g);
            }
        }

        // ------------------------------------------------------------ cai dat
        void ThemeOpt_Checked(object s, RoutedEventArgs e)
        {
            if (loading) return;
            S.Theme = ThLight.IsChecked == true ? "light" : ThDark.IsChecked == true ? "dark" : "system";
            S.Save(); App.ApplyTheme(S.Theme);
        }

        void Sw_Click(object s, RoutedEventArgs e)
        {
            bool auto0 = S.AutoStart;
            S.AutoStart = SwAuto.IsChecked == true; S.Lyrics = SwLyr.IsChecked == true;
            S.UpdCheck = SwChk.IsChecked == true; S.UpdNotify = SwNoti.IsChecked == true; S.UpdAuto = SwAutoUpd.IsChecked == true;
            S.Save();
            if (auto0 != S.AutoStart) AutoStart.Apply(S.AutoStart);
        }

        void Tok_Changed(object s, RoutedEventArgs e) { if (loading) return; S.GhToken = Tok.Password.Trim(); S.Save(); }

        bool updBusy;

        async void Check_Click(object s, RoutedEventArgs e)
        {
            TUpdMsg.Text = "Đang kiểm tra…";
            bool ok = await Updater.Check(S);
            TUpdMsg.Text = !ok ? "Lỗi: " + Updater.LastError : Updater.AppNew || Updater.FwNew(D.EspVer) ? "Có bản mới" : "Đang dùng bản mới nhất";
        }

        async void UpdApp_Click(object s, RoutedEventArgs e)
        {
            if (Updater.App == null) return;
            updBusy = true; UpdBar.Visibility = Visibility.Visible;
            await App.InstallAppUpdate(m => Dispatcher.Invoke(() => { TUpdMsg.Text = m; UpdBar.Value = ParsePct(m); }));
            updBusy = false;
        }

        void FwFile_Click(object s, RoutedEventArgs e)
        {
            if (!D.Link.Connected) { TUpdMsg.Text = "ESP32 chưa kết nối"; return; }
            if (!D.Link.Has(NaviMusic.Core.Proto.Ota)) { TUpdMsg.Text = "Firmware trên ESP32 chưa hỗ trợ cập nhật qua Bluetooth: nạp bằng dây 1 lần"; return; }
            var dlg = new Microsoft.Win32.OpenFileDialog { Filter = "Firmware ESP32|*.bin" };
            if (dlg.ShowDialog(this) != true) return;
            byte[] bin;
            try { bin = File.ReadAllBytes(dlg.FileName); } catch (Exception ex) { TUpdMsg.Text = "Không đọc được file: " + ex.Message; return; }
            if (bin.Length < 100000 || bin[0] != 0xE9) { TUpdMsg.Text = "File không phải firmware ESP32 (dùng firmware_ota.bin)"; return; }
            var r = MessageBox.Show(this, "Gửi " + Path.GetFileName(dlg.FileName) + " (" + bin.Length / 1024 + " KB) sang ESP32 qua Bluetooth?", "Cập nhật ESP32", MessageBoxButton.OKCancel, MessageBoxImage.Question);
            if (r != MessageBoxResult.OK) return;
            UpdBar.Visibility = Visibility.Visible;
            D.StartFwOta(bin);
        }

        async void UpdFw_Click(object s, RoutedEventArgs e)
        {
            if (Updater.Fw == null) return;
            if (!D.Link.Connected) { TUpdMsg.Text = "ESP32 chưa kết nối"; return; }
            var r = MessageBox.Show(this, "Gửi firmware " + Updater.Fw.Tag + " sang ESP32 qua Bluetooth?\nGiữ ESP32 gần máy và không tắt nguồn trong lúc gửi (khoảng 1-3 phút).",
                "Cập nhật ESP32", MessageBoxButton.OKCancel, MessageBoxImage.Question);
            if (r != MessageBoxResult.OK) return;
            updBusy = true; UpdBar.Visibility = Visibility.Visible;
            try
            {
                var bin = await Updater.Download(S, Updater.Fw.Url, p => Dispatcher.Invoke(() => { TUpdMsg.Text = "Đang tải firmware " + Updater.Fw.Tag + ": " + p + "%"; UpdBar.Value = p; }));
                D.StartFwOta(bin);
            }
            catch (Exception ex) { TUpdMsg.Text = "Lỗi tải firmware: " + ex.Message; }
            updBusy = false;
        }
    }
}
