using System;
using System.Linq;
using System.Text.RegularExpressions;

namespace NaviMusic.Core
{
    /// <summary>So phien ban "v1.2.3" / "8.37".</summary>
    public static class Ver
    {
        static int[] Parts(string v)
        {
            if (v == null) return null;
            string s = v.Trim().TrimStart('v', 'V');
            if (!Regex.IsMatch(s, @"^\d+(\.\d+)*$")) return null;
            return s.Split('.').Select(int.Parse).ToArray();
        }

        /// <summary>latest moi hon current? Khong doc duoc thi coi la khong moi.</summary>
        public static bool Newer(string latest, string current)
        {
            int[] a = Parts(latest), b = Parts(current);
            if (a == null || b == null) return false;
            for (int i = 0; i < Math.Max(a.Length, b.Length); i++)
            {
                int x = i < a.Length ? a[i] : 0, y = i < b.Length ? b[i] : 0;
                if (x != y) return x > y;
            }
            return false;
        }
    }
}
