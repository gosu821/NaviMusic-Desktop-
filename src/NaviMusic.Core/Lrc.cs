using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace NaviMusic.Core
{
    public sealed class LrcLine
    {
        public long T; public string Text;
        public LrcLine(long t, string text) { T = t; Text = text; }
    }

    /// <summary>Loi co thoi gian tu mot nguon + thoi luong bai ma nguon do bao (de cham diem).</summary>
    public sealed class LrcCand
    {
        public List<LrcLine> Lines; public string Src; public long RepDurMs;
        public LrcCand(List<LrcLine> l, string src, long rep) { Lines = l; Src = src; RepDurMs = rep; }
    }

    /// <summary>Phan tich LRC, cham diem do khop, so sanh ten (giong app Android).</summary>
    public static class Lrc
    {
        static readonly Regex Ts = new Regex(@"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]");
        static readonly Regex Enh = new Regex(@"<\d+:\d+(?:[.:]\d+)?>");
        static readonly Regex Meta = new Regex(@"^(作词|作曲|编曲|制作人?|混音|母带|录音|监制|词|曲|lyrics?|music|composed?|arranged|produced|written)\s*(by)?\s*[:：]", RegexOptions.IgnoreCase);

        public static List<LrcLine> Parse(string text)
        {
            var o = new List<LrcLine>();
            if (string.IsNullOrEmpty(text)) return o;
            foreach (string raw in text.Replace("\r", "").Split('\n'))
            {
                var ms = Ts.Matches(raw);
                if (ms.Count == 0) continue;
                var last = ms[ms.Count - 1];
                string body = Enh.Replace(raw.Substring(last.Index + last.Length), "").Trim();
                if (body.Length == 0) continue;
                foreach (Match m in ms)
                {
                    long mm = long.Parse(m.Groups[1].Value), ss = long.Parse(m.Groups[2].Value);
                    string f = m.Groups[3].Value;
                    long frac = f.Length == 0 ? 0 : f.Length == 1 ? long.Parse(f) * 100 : f.Length == 2 ? long.Parse(f) * 10 : long.Parse(f.Substring(0, 3));
                    o.Add(new LrcLine(mm * 60000 + ss * 1000 + frac, body));
                }
            }
            return o.OrderBy(x => x.T).ToList();
        }

        /// <summary>Loi co thoi gian hop le (>= 3 dong, bo dong "tac gia / sang tac").</summary>
        public static LrcCand Cand(string text, string src, long repDurMs)
        {
            var l = Parse(text).Where(x => !Meta.IsMatch(x.Text)).ToList();
            return l.Count >= 3 ? new LrcCand(l, src, repDurMs) : null;
        }

        /// <summary>Diem 0..100: loi nay co khop bai dang phat (thoi luong) khong.</summary>
        public static int Score(LrcCand c, long durMs)
        {
            int s = 100;
            long first = c.Lines[0].T, last = c.Lines[c.Lines.Count - 1].T;
            if (c.Lines.Count < 8) s -= 25;
            if (durMs > 0)
            {
                if (c.RepDurMs > 0)
                {
                    long d = Math.Abs(c.RepDurMs - durMs) / 1000;
                    s -= d <= 2 ? 0 : d <= 5 ? 10 : d <= 10 ? 35 : 60;
                }
                double cov = (double)last / durMs;
                s -= cov > 1.03 ? 60 : cov >= 0.80 ? 0 : cov >= 0.60 ? 15 : 40;
                if (first > durMs * 0.3) s -= 30;
            }
            else s -= 10;
            return Math.Clamp(s, 0, 100);
        }

        public static string Norm(string s)
        {
            string n = (s ?? "").ToLowerInvariant().Normalize(NormalizationForm.FormD);
            var sb = new StringBuilder();
            foreach (char ch in n)
            {
                if (CharUnicodeInfo.GetUnicodeCategory(ch) == UnicodeCategory.NonSpacingMark) continue;
                char c = ch == 'đ' ? 'd' : ch;
                sb.Append((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == ' ' ? c : ' ');
            }
            return Regex.Replace(sb.ToString(), @"\s+", " ").Trim();
        }

        /// <summary>Do giong 2 chuoi (Dice theo cap ky tu), 0..1.</summary>
        public static double Sim(string a0, string b0)
        {
            string a = Norm(a0).Replace(" ", ""), b = Norm(b0).Replace(" ", "");
            if (a.Length == 0 || b.Length == 0) return 0;
            if (a == b) return 1;
            if (a.Length < 2 || b.Length < 2) return 0;
            var m = new Dictionary<string, int>();
            for (int i = 0; i < a.Length - 1; i++) { string g = a.Substring(i, 2); m[g] = m.TryGetValue(g, out int v) ? v + 1 : 1; }
            int hit = 0;
            for (int i = 0; i < b.Length - 1; i++) { string g = b.Substring(i, 2); if (m.TryGetValue(g, out int v) && v > 0) { hit++; m[g] = v - 1; } }
            return 2.0 * hit / (a.Length - 1 + b.Length - 1);
        }

        public static string CleanTitle(string t)
        {
            string s = t ?? "";
            s = Regex.Replace(s, @"\s*[\(\[][^\)\]]*(official|video|audio|lyric|lyrics|mv|m/v|hd|4k|remaster|visualizer|live)[^\)\]]*[\)\]]", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s*(feat\.?|ft\.?)\s.*$", "", RegexOptions.IgnoreCase);
            return s.Trim();
        }

        public static string CleanArtist(string a)
        {
            string s = Regex.Replace(a ?? "", @"\s*-\s*Topic$", "", RegexOptions.IgnoreCase);
            int i = s.IndexOf(" & ", StringComparison.Ordinal); if (i >= 0) s = s.Substring(0, i);
            i = s.IndexOf(", ", StringComparison.Ordinal); if (i >= 0) s = s.Substring(0, i);
            return s.Trim();
        }

        /// <summary>Dong dang hat tai vi tri posMs (-1 = chua toi dong dau).</summary>
        public static int IndexAt(IList<LrcLine> l, long posMs)
        {
            int r = -1;
            for (int i = 0; i < l.Count; i++) { if (l[i].T <= posMs) r = i; else break; }
            return r;
        }
    }
}
