using System;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using Microsoft.Win32;

namespace NaviMusicDesktop
{
    public partial class App : Application
    {
        public static Settings S;
        public static Desk Desk;
        static Mutex single;
        Tray tray;
        MainWindow win;

        protected override void OnStartup(StartupEventArgs e)
        {
            base.OnStartup(e);
            DispatcherUnhandledException += (s, a) => { Crash(a.Exception); a.Handled = true; };
            AppDomain.CurrentDomain.UnhandledException += (s, a) => Crash(a.ExceptionObject as Exception);
            TaskScheduler.UnobservedTaskException += (s, a) => { Log.Add("APP", "Lỗi nền: " + a.Exception?.GetBaseException().Message); a.SetObserved(); };
            if (Install.Run(e.Args)) { Shutdown(); return; }      // lan dau: chep vao Programs, tao loi tat, mo ban da cai
            single = new Mutex(true, "NaviMusicDesktop.single", out bool first);
            if (!first) { NativeShow.Signal(); Shutdown(); return; }
            S = Settings.Load();
            ApplyTheme(S.Theme);
            SystemEvents.UserPreferenceChanged += (s, a) => { if (S.Theme == "system") Dispatcher.Invoke(() => ApplyTheme("system")); };
            AutoStart.Apply(S.AutoStart);
            Log.Add("APP", "NaviMusic Desktop " + Updater.Current + " khởi động");
            Desk = new Desk(S);
            Desk.Start();
            tray = new Tray(ShowMain, Quit);
            NativeShow.Listen(() => Dispatcher.Invoke(ShowMain));
            if (!e.Args.Contains("--tray")) ShowMain();
            _ = UpdateLoop();
        }

        /// <summary>Ghi loi vao %APPDATA%\NaviMusicDesktop\crash.log va bao cho nguoi dung.</summary>
        static void Crash(Exception ex)
        {
            string t = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "  " + ex + "\r\n\r\n";
            try { System.IO.Directory.CreateDirectory(Settings.Dir); System.IO.File.AppendAllText(System.IO.Path.Combine(Settings.Dir, "crash.log"), t); } catch { }
            Log.Add("LỖI", ex?.Message ?? "?");
            try { MessageBox.Show("NaviMusic Desktop gặp lỗi:\n" + ex?.Message + "\n\nChi tiết: " + System.IO.Path.Combine(Settings.Dir, "crash.log"), "NaviMusic Desktop", MessageBoxButton.OK, MessageBoxImage.Error); } catch { }
        }

        public void ShowMain()
        {
            if (win == null) { win = new MainWindow(); win.Closed += (s, a) => win = null; }
            win.Show();
            if (win.WindowState == WindowState.Minimized) win.WindowState = WindowState.Normal;
            win.Activate();
        }

        public void Quit()
        {
            try { Desk?.Stop(); } catch { }
            try { tray?.Dispose(); } catch { }
            Shutdown();
        }

        /// <summary>Kiem tra ban moi khi mo va moi 6 gio.</summary>
        async Task UpdateLoop()
        {
            await Task.Delay(8000);
            while (true)
            {
                if (S.UpdCheck && !string.IsNullOrWhiteSpace(S.GhToken))
                {
                    if (await Updater.Check(S))
                    {
                        if (Updater.AppNew)
                        {
                            if (S.UpdAuto) await InstallAppUpdate(null);
                            else if (S.UpdNotify) tray?.Balloon("Có bản NaviMusic Desktop mới", Updater.App.Tag + ": mở app, tab Cài đặt để cập nhật.");
                        }
                        else if (Updater.FwNew(Desk.EspVer) && S.UpdNotify)
                            tray?.Balloon("Có firmware ESP32 mới", Updater.Fw.Tag + ": mở app, tab Cài đặt để cập nhật ESP32.");
                    }
                    tray?.SetBadge(Updater.AppNew || Updater.FwNew(Desk.EspVer));
                }
                await Task.Delay(TimeSpan.FromHours(6));
            }
        }

        public static async Task InstallAppUpdate(Action<string> status)
        {
            try
            {
                status?.Invoke("Đang tải " + Updater.App.Tag + "…");
                var exe = await Updater.Download(S, Updater.App.Url, p => status?.Invoke("Đang tải " + Updater.App.Tag + ": " + p + "%"));
                status?.Invoke("Đang cài, app sẽ tự mở lại…");
                Updater.InstallApp(exe);
                ((App)Current).Dispatcher.Invoke(() => ((App)Current).Quit());
            }
            catch (Exception e) { status?.Invoke("Lỗi cập nhật: " + e.Message); Log.Add("CẬP NHẬT", "Lỗi: " + e.Message); }
        }

        public static void ApplyTheme(string t)
        {
            bool dark = t == "dark" || (t == "system" && SystemDark());
            var md = Current.Resources.MergedDictionaries;
            md[0] = new ResourceDictionary { Source = new Uri(dark ? "pack://application:,,,/Themes/Dark.xaml" : "pack://application:,,,/Themes/Light.xaml", UriKind.Absolute) };
        }

        public static bool IsDark => Current.Resources["Bg"] is System.Windows.Media.SolidColorBrush b && b.Color.R < 100;

        static bool SystemDark()
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
                    return k?.GetValue("AppsUseLightTheme") is int v && v == 0;
            }
            catch { return true; }
        }
    }

    public static class AutoStart
    {
        const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run";
        public static void Apply(bool on)
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(Key, true) ?? Registry.CurrentUser.CreateSubKey(Key))
                {
                    if (on) k.SetValue("NaviMusicDesktop", "\"" + Environment.ProcessPath + "\" --tray");
                    else k.DeleteValue("NaviMusicDesktop", false);
                }
            }
            catch (Exception e) { Log.Add("APP", "Không đặt được tự khởi động: " + e.Message); }
        }
    }

    /// <summary>Mo lai cua so khi chay app lan 2 (app dang o khay).</summary>
    static class NativeShow
    {
        static EventWaitHandle ev;
        public static void Signal()
        {
            try { if (EventWaitHandle.TryOpenExisting("NaviMusicDesktop.show", out var e)) e.Set(); } catch { }
        }
        public static void Listen(Action show)
        {
            ev = new EventWaitHandle(false, EventResetMode.AutoReset, "NaviMusicDesktop.show");
            var t = new Thread(() => { while (true) { ev.WaitOne(); show(); } }) { IsBackground = true };
            t.Start();
        }
    }
}
