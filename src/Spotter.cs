// The two ways to read an exact position that the telemetry doesn't offer. Both are off until the player turns them on.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

// Types one fixed command, /showlocation, into the game's chat: one press of the button, one command.
static class ChatCommand
{
    const int Enter = 0x1C, Escape = 0x01, Shift = 0x2A; // keyboard scan codes
    static readonly object busy = new object();
    static DateTime sent = DateTime.MinValue;

    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr w, out int process);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(int thread);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScanEx(char c, IntPtr layout);
    [DllImport("user32.dll")] static extern int MapVirtualKeyEx(int code, int type, IntPtr layout);

    static bool Tap(int scan) { bool ok; try { ok = PowerKeys.Send(scan, true); Thread.Sleep(25); } finally { PowerKeys.Send(scan, false); } Thread.Sleep(25); return ok; }

    // Returns what went wrong, or "".
    public static string ShowLocation()
    {
        if (!Monitor.TryEnter(busy)) return "Still asking the game";
        try
        {
            if ((DateTime.UtcNow - sent).TotalSeconds < 3) return "Wait a moment between presses";
            if (!PowerKeys.GameInFront()) return "Click into the game first. This only works while it is the active window.";
            int process; IntPtr layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), out process));
            var keys = new List<int>();
            foreach (char c in "/showlocation")
            {
                short k = VkKeyScanEx(c, layout); int scan = k == -1 ? 0 : MapVirtualKeyEx(k & 0xFF, 0, layout);
                if (scan == 0 || (k >> 9) != 0) return "This keyboard layout can't type the command";
                keys.Add((k >> 8 & 1) != 0 ? -scan : scan);
            }
            sent = DateTime.UtcNow;
            bool ok = Tap(Enter); Thread.Sleep(350);
            foreach (int k in keys)
            {
                // Stop at once if the player switches to another program.
                if (!PowerKeys.GameInFront()) return "Stopped, because the game is no longer the active window";
                try { if (k < 0) PowerKeys.Send(Shift, true); ok &= Tap(Math.Abs(k)); }
                finally { if (k < 0) PowerKeys.Send(Shift, false); }
            }
            Thread.Sleep(80); ok &= Tap(Enter); Thread.Sleep(300);
            if (PowerKeys.GameInFront()) Tap(Escape); // leaves the chat box
            return ok ? "" : "Windows blocked the key presses";
        }
        finally { Monitor.Exit(busy); }
    }
}

class Spotter
{
    [DllImport("user32.dll")] static extern int GetClipboardSequenceNumber();
    [DllImport("user32.dll")] static extern bool IsClipboardFormatAvailable(int format);
    [DllImport("user32.dll")] static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32.dll")] static extern bool CloseClipboard();
    [DllImport("user32.dll")] static extern IntPtr GetClipboardData(int format);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h);
    [DllImport("kernel32.dll")] static extern UIntPtr GlobalSize(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out Box r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w, ref Point p);
    [StructLayout(LayoutKind.Sequential)] struct Box { public int Left, Top, Right, Bottom; }

    readonly Settings settings; readonly Locator locator; readonly Atlas atlas; readonly Func<string> system;
    public volatile string Screen = "off";

    public Spotter(Settings s, Locator l, Atlas a, Func<string> starSystem)
    {
        settings = s; locator = l; atlas = a; system = starSystem;
        Start(Clipboard); Start(Look);
    }

    static void Start(Action loop)
    {
        var t = new Thread(delegate() { while (true) { try { loop(); } catch (Exception) { Thread.Sleep(2000); } } });
        t.IsBackground = true; t.Start();
    }

    // Looks at the clipboard only when it changes while the game is the active window, and keeps nothing but /showlocation's text.
    int number;
    void Clipboard()
    {
        Thread.Sleep(200);
        int now = GetClipboardSequenceNumber(); if (now == number) return;
        bool first = number == 0;
        if (first || !settings.Locate || settings.Demo || !PowerKeys.GameInFront()) { number = now; return; }
        if (!IsClipboardFormatAvailable(13)) { number = now; return; }
        if (!OpenClipboard(IntPtr.Zero)) return; // busy, try again
        string text = null;
        try
        {
            IntPtr h = GetClipboardData(13);
            if (h != IntPtr.Zero && GlobalSize(h).ToUInt64() < 1000)
            {
                IntPtr p = GlobalLock(h);
                if (p != IntPtr.Zero) try { text = Marshal.PtrToStringUni(p); } finally { GlobalUnlock(h); }
            }
        }
        finally { CloseClipboard(); }
        number = now;
        Vec? at = Atlas.Coordinates(text); if (at != null) locator.Fix(at.Value, DateTime.UtcNow);
    }

    // Reads the debug text in the top right of the game's window. The picture stays in memory and is dropped after reading.
    int empty;
    void Look()
    {
        if (!settings.ReadScreen || settings.Demo) { Screen = "off"; Thread.Sleep(500); return; }
        if (!ScreenText.Ready) { Screen = "missing"; Thread.Sleep(5000); return; }
        IntPtr w = GetForegroundWindow(); Box r; var corner = new Point();
        if (!PowerKeys.GameInFront() || !GetClientRect(w, out r) || r.Right < 640 || !ClientToScreen(w, ref corner)) { Screen = "waiting"; Thread.Sleep(1000); return; }
        int width = Math.Min(r.Right, (int)(r.Bottom * .9)), height = (int)(r.Bottom * .42); // the text's size follows the height
        List<string> lines;
        using (var shot = new Bitmap(width, height))
        {
            using (var g = Graphics.FromImage(shot)) g.CopyFromScreen(corner.X + r.Right - width, corner.Y, 0, 0, shot.Size);
            lines = ScreenText.Read(shot);
        }
        var read = Readout.Parse(lines, atlas, system()); bool used = read.Local != null && locator.Seen(read, DateTime.UtcNow);
        empty = used ? 0 : empty + 1;
        if (used) Screen = "reading"; else if (empty > 4) Screen = read.Seen ? "unclear" : "nothing";
        Thread.Sleep(1500);
    }
}
