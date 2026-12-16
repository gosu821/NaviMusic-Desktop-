using System;
using System.Diagnostics;
using System.IO;

namespace NaviMusicDesktop
{
    /// <summary>
    /// Tu cai: lan dau chay tu Tai xuong => chep app vao %LOCALAPPDATA%\Programs\NaviMusic Desktop,
    /// tao loi tat ngoai Desktop va trong Start Menu (co icon), roi mo ban da cai. Khong can quyen admin.
    /// </summary>
    public static class Install
    {
        public static string Dir => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "NaviMusic Desktop");
        public static string Exe => Path.Combine(Dir, "NaviMusicDesktop.exe");
        static string DesktopLnk => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "NaviMusic Desktop.lnk");
        static string StartLnk => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "NaviMusic Desktop.lnk");

        public static bool IsInstalled => string.Equals(Path.GetFullPath(Environment.ProcessPath), Path.GetFullPath(Exe), StringComparison.OrdinalIgnoreCase);

        /// <summary>true = da chep sang ban cai va mo no (ban nay can thoat).</summary>
        public static bool Run(string[] args)
        {
            if (IsInstalled) { if (!File.Exists(StartLnk)) Shortcuts(); return false; }
            try
            {
                Directory.CreateDirectory(Dir);
                File.Copy(Environment.ProcessPath, Exe, true);
            }
            catch (Exception e) { Log.Add("CÀI ĐẶT", "Không chép được vào " + Dir + ": " + e.Message); return false; }
            Shortcuts();
            var psi = new ProcessStartInfo(Exe) { UseShellExecute = false, WorkingDirectory = Dir };
            foreach (var a in args) psi.ArgumentList.Add(a);
            Process.Start(psi);
            return true;
        }

        static void Shortcuts()
        {
            Make(DesktopLnk);
            Make(StartLnk);
        }

        static void Make(string lnk)
        {
            try
            {
                var t = Type.GetTypeFromProgID("WScript.Shell");
                dynamic sh = Activator.CreateInstance(t);
                dynamic s = sh.CreateShortcut(lnk);
                s.TargetPath = Exe;
                s.WorkingDirectory = Dir;
                s.IconLocation = Exe + ",0";
                s.Description = "NaviMusic Desktop";
                s.Save();
            }
            catch (Exception e) { Log.Add("CÀI ĐẶT", "Không tạo được lối tắt: " + e.Message); }
        }
    }
}
