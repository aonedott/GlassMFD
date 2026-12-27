// Text recognition with the engine built into Windows 10 and 11. Nothing leaves the PC.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Windows.Foundation;
using Windows.Globalization;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;
using Windows.Security.Cryptography;

static class ScreenText
{
    static OcrEngine engine; static bool tried;

    public static bool Ready
    {
        get
        {
            if (!tried)
            {
                tried = true;
                try { engine = OcrEngine.TryCreateFromLanguage(new Language("en-US")) ?? OcrEngine.TryCreateFromLanguage(new Language("en-GB")) ?? OcrEngine.TryCreateFromUserProfileLanguages(); } catch (Exception) { }
            }
            return engine != null;
        }
    }

    // Dark text on white, by how much brighter each dot is than what surrounds it, so a bright planet behind the text doesn't matter.
    static byte[] Clean(Bitmap shot, int zoom, out int w, out int h)
    {
        w = shot.Width * zoom; h = shot.Height * zoom;
        using (var big = new Bitmap(w, h, PixelFormat.Format32bppRgb))
        {
            using (var g = Graphics.FromImage(big))
            { g.InterpolationMode = InterpolationMode.HighQualityBicubic; g.PixelOffsetMode = PixelOffsetMode.HighQuality; g.DrawImage(shot, new Rectangle(0, 0, w, h)); }
            var bits = big.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
            var p = new byte[w * h * 4];
            try { Marshal.Copy(bits.Scan0, p, 0, p.Length); } finally { big.UnlockBits(bits); }
            var sum = new int[(w + 1) * (h + 1)]; var light = new byte[w * h];
            for (int y = 0; y < h; y++)
                for (int x = 0, row = 0; x < w; x++)
                {
                    int i = y * w + x; light[i] = (byte)((p[i * 4] * 29 + p[i * 4 + 1] * 150 + p[i * 4 + 2] * 77) >> 8);
                    row += light[i]; sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
                }
            int reach = 14 * zoom;
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                {
                    int l = Math.Max(0, x - reach), r = Math.Min(w, x + reach + 1), t = Math.Max(0, y - reach), b = Math.Min(h, y + reach + 1);
                    int mean = (sum[b * (w + 1) + r] - sum[t * (w + 1) + r] - sum[b * (w + 1) + l] + sum[t * (w + 1) + l]) / ((r - l) * (b - t)), i = y * w + x;
                    byte v = (byte)(255 - Math.Max(0, Math.Min(255, (light[i] - mean - 12) * 4)));
                    p[i * 4] = p[i * 4 + 1] = p[i * 4 + 2] = v; p[i * 4 + 3] = 255;
                }
            return p;
        }
    }

    public static List<string> Read(Bitmap shot)
    {
        var lines = new List<string>(); if (!Ready) return lines;
        int w, h, zoom = shot.Height > 700 ? 1 : 2; byte[] p = Clean(shot, zoom, out w, out h);
        OcrResult result;
        using (var picture = SoftwareBitmap.CreateCopyFromBuffer(CryptographicBuffer.CreateFromByteArray(p), BitmapPixelFormat.Bgra8, w, h))
        {
            var work = engine.RecognizeAsync(picture);
            for (int i = 0; work.Status == AsyncStatus.Started && i < 500; i++) Thread.Sleep(10);
            if (work.Status != AsyncStatus.Completed) return lines;
            result = work.GetResults();
        }
        // The engine splits wide lines at the gaps, so put words that share a height back on one line.
        var words = new List<OcrWord>();
        foreach (var l in result.Lines) words.AddRange(l.Words);
        words.Sort(delegate(OcrWord a, OcrWord b) { return Middle(a).CompareTo(Middle(b)); });
        for (int i = 0; i < words.Count; )
        {
            var row = new List<OcrWord>(); double from = Middle(words[i]), tall = Math.Max(8, words[i].BoundingRect.Height);
            for (; i < words.Count && Middle(words[i]) - from < tall * .6; i++) row.Add(words[i]);
            row.Sort(delegate(OcrWord a, OcrWord b) { return a.BoundingRect.X.CompareTo(b.BoundingRect.X); });
            var s = new StringBuilder(); foreach (var o in row) s.Append(o.Text).Append(' ');
            lines.Add(s.ToString().Trim());
        }
        return lines;
    }

    static double Middle(OcrWord w) { return w.BoundingRect.Y + w.BoundingRect.Height / 2; }
}
