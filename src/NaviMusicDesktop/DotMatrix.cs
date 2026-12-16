using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;

namespace NaviMusicDesktop
{
    /// <summary>Chu ma tran diem 5x7 kieu Nothing (cham sang + cham mo nen).</summary>
    public sealed class DotMatrix : FrameworkElement
    {
        public static readonly DependencyProperty TextProperty = DependencyProperty.Register(nameof(Text), typeof(string), typeof(DotMatrix),
            new FrameworkPropertyMetadata("", FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender));
        public static readonly DependencyProperty DotProperty = DependencyProperty.Register(nameof(Dot), typeof(double), typeof(DotMatrix),
            new FrameworkPropertyMetadata(4.0, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender));
        public static readonly DependencyProperty ForegroundProperty = DependencyProperty.Register(nameof(Foreground), typeof(Brush), typeof(DotMatrix),
            new FrameworkPropertyMetadata(Brushes.Black, FrameworkPropertyMetadataOptions.AffectsRender));
        public static readonly DependencyProperty GhostProperty = DependencyProperty.Register(nameof(Ghost), typeof(bool), typeof(DotMatrix),
            new FrameworkPropertyMetadata(true, FrameworkPropertyMetadataOptions.AffectsRender));

        public string Text { get => (string)GetValue(TextProperty); set => SetValue(TextProperty, value); }
        public double Dot { get => (double)GetValue(DotProperty); set => SetValue(DotProperty, value); }
        public Brush Foreground { get => (Brush)GetValue(ForegroundProperty); set => SetValue(ForegroundProperty, value); }
        public bool Ghost { get => (bool)GetValue(GhostProperty); set => SetValue(GhostProperty, value); }

        static readonly Dictionary<char, string[]> F = new Dictionary<char, string[]>
        {
            ['0'] = new[] { "01110", "10001", "10011", "10101", "11001", "10001", "01110" },
            ['1'] = new[] { "00100", "01100", "00100", "00100", "00100", "00100", "01110" },
            ['2'] = new[] { "01110", "10001", "00001", "00010", "00100", "01000", "11111" },
            ['3'] = new[] { "11111", "00010", "00100", "00010", "00001", "10001", "01110" },
            ['4'] = new[] { "00010", "00110", "01010", "10010", "11111", "00010", "00010" },
            ['5'] = new[] { "11111", "10000", "11110", "00001", "00001", "10001", "01110" },
            ['6'] = new[] { "00110", "01000", "10000", "11110", "10001", "10001", "01110" },
            ['7'] = new[] { "11111", "00001", "00010", "00100", "01000", "01000", "01000" },
            ['8'] = new[] { "01110", "10001", "10001", "01110", "10001", "10001", "01110" },
            ['9'] = new[] { "01110", "10001", "10001", "01111", "00001", "00010", "01100" },
            ['A'] = new[] { "01110", "10001", "10001", "11111", "10001", "10001", "10001" },
            ['B'] = new[] { "11110", "10001", "10001", "11110", "10001", "10001", "11110" },
            ['C'] = new[] { "01110", "10001", "10000", "10000", "10000", "10001", "01110" },
            ['D'] = new[] { "11100", "10010", "10001", "10001", "10001", "10010", "11100" },
            ['E'] = new[] { "11111", "10000", "10000", "11110", "10000", "10000", "11111" },
            ['F'] = new[] { "11111", "10000", "10000", "11110", "10000", "10000", "10000" },
            ['G'] = new[] { "01110", "10001", "10000", "10111", "10001", "10001", "01111" },
            ['H'] = new[] { "10001", "10001", "10001", "11111", "10001", "10001", "10001" },
            ['I'] = new[] { "01110", "00100", "00100", "00100", "00100", "00100", "01110" },
            ['J'] = new[] { "00111", "00010", "00010", "00010", "00010", "10010", "01100" },
            ['K'] = new[] { "10001", "10010", "10100", "11000", "10100", "10010", "10001" },
            ['L'] = new[] { "10000", "10000", "10000", "10000", "10000", "10000", "11111" },
            ['M'] = new[] { "10001", "11011", "10101", "10101", "10001", "10001", "10001" },
            ['N'] = new[] { "10001", "10001", "11001", "10101", "10011", "10001", "10001" },
            ['O'] = new[] { "01110", "10001", "10001", "10001", "10001", "10001", "01110" },
            ['P'] = new[] { "11110", "10001", "10001", "11110", "10000", "10000", "10000" },
            ['Q'] = new[] { "01110", "10001", "10001", "10001", "10101", "10010", "01101" },
            ['R'] = new[] { "11110", "10001", "10001", "11110", "10100", "10010", "10001" },
            ['S'] = new[] { "01111", "10000", "10000", "01110", "00001", "00001", "11110" },
            ['T'] = new[] { "11111", "00100", "00100", "00100", "00100", "00100", "00100" },
            ['U'] = new[] { "10001", "10001", "10001", "10001", "10001", "10001", "01110" },
            ['V'] = new[] { "10001", "10001", "10001", "10001", "10001", "01010", "00100" },
            ['W'] = new[] { "10001", "10001", "10001", "10101", "10101", "10101", "01010" },
            ['X'] = new[] { "10001", "10001", "01010", "00100", "01010", "10001", "10001" },
            ['Y'] = new[] { "10001", "10001", "10001", "01010", "00100", "00100", "00100" },
            ['Z'] = new[] { "11111", "00001", "00010", "00100", "01000", "10000", "11111" },
            [':'] = new[] { "00000", "01100", "01100", "00000", "01100", "01100", "00000" },
            ['%'] = new[] { "11000", "11001", "00010", "00100", "01000", "10011", "00011" },
            ['-'] = new[] { "00000", "00000", "00000", "11111", "00000", "00000", "00000" },
            ['.'] = new[] { "00000", "00000", "00000", "00000", "00000", "01100", "01100" },
            ['/'] = new[] { "00000", "00001", "00010", "00100", "01000", "10000", "00000" },
            ['+'] = new[] { "00000", "00100", "00100", "11111", "00100", "00100", "00000" },
            [' '] = new[] { "00000", "00000", "00000", "00000", "00000", "00000", "00000" },
        };

        double Pitch => Dot * 1.5;

        protected override Size MeasureOverride(Size available)
        {
            int n = (Text ?? "").Length;
            return n == 0 ? new Size(0, 0) : new Size(n * 6 * Pitch - Pitch + Dot * 0.5, 7 * Pitch);
        }

        protected override void OnRender(DrawingContext dc)
        {
            string t = (Text ?? "").ToUpperInvariant();
            double p = Pitch, r = Dot / 2;
            Brush ghost = null;
            if (Ghost && Foreground is SolidColorBrush sb) { var c = sb.Color; ghost = new SolidColorBrush(Color.FromArgb(28, c.R, c.G, c.B)); ghost.Freeze(); }
            for (int i = 0; i < t.Length; i++)
            {
                if (!F.TryGetValue(t[i], out var g)) g = F[' '];
                double ox = i * 6 * p;
                for (int y = 0; y < 7; y++)
                    for (int x = 0; x < 5; x++)
                    {
                        bool on = g[y][x] == '1';
                        if (!on && ghost == null) continue;
                        dc.DrawEllipse(on ? Foreground : ghost, null, new Point(ox + x * p + r, y * p + r), r, r);
                    }
            }
        }
    }
}
