using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

// Shows the page in an Edge window under an invisible touch layer. Edge would take focus from the
// game on every tap; the layer refuses focus and passes the touches to the page instead.
static class Panel
{
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
    [DllImport("user32.dll")] static extern int SetWindowRgn(IntPtr h, IntPtr rgn, bool redraw);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool on);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int l, int t, int r, int b);
    const int GWL_STYLE = -16, FRAME = 0xC00000 | 0x40000; // WS_CAPTION | WS_THICKFRAME
    const uint NOACTIVATE = 0x10, SHOW = 0x40, FRAMECHANGED = 0x20;

    public static readonly List<BlockingCollection<string>> Listeners = new List<BlockingCollection<string>>();
    public static string Profile = "glasspit-panel"; // the hub and the companion each need their own
    static IntPtr window;
    static Rectangle area;
    static int top, side;
    static TouchLayer layer;
    static volatile bool typing;

    // Called once on the UI thread.
    public static void Init()
    {
        layer = new TouchLayer();
        IntPtr force = layer.Handle;
        // The layer is invisible, so it must never outlive the window under it.
        var t = new System.Windows.Forms.Timer { Interval = 300 };
        t.Tick += delegate { if (layer.Visible && (!Alive() || IsIconic(window) || !IsWindowVisible(window))) layer.Hide(); };
        t.Start();
    }

    static bool Alive() { return window != IntPtr.Zero && IsWindow(window); }

    static string EdgePath()
    {
        using (var k = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe"))
            return k == null ? null : k.GetValue(null) as string;
    }

    // An ordinary small window with one MFD. Open as many as you like; each keeps its own page.
    public static void Window(string url)
    {
        string edge = EdgePath(); url += "?single";
        try { if (edge != null && File.Exists(edge)) { Process.Start(new ProcessStartInfo(edge, "--app=" + url + " --window-size=560,680") { UseShellExecute = false }); return; } } catch (Exception) { }
        Process.Start(url);
    }

    public static void Open(string url, Rectangle where)
    {
        string edge = EdgePath();
        if (edge == null || !File.Exists(edge)) { Process.Start(url); return; }
        area = where; typing = false;
        IntPtr before = GetForegroundWindow();
        if (!Alive())
        {
            top = side = 0;
            // Private window, sign-in off: a plain new profile makes Edge sign in with the Windows account and sync into it.
            // Touches passed on by the layer don't count as touches to Edge, so it has to be told that warnings may make a sound.
            string profile = Path.Combine(Path.GetTempPath(), Profile);
            var p = Process.Start(new ProcessStartInfo(edge, "--app=" + url + "?panel=1 --user-data-dir=\"" + profile + "\" --inprivate --disable-sync --allow-browser-signin=false --disable-features=msImplicitSignin --no-first-run --no-default-browser-check --autoplay-policy=no-user-gesture-required") { UseShellExecute = false });
            IntPtr found = IntPtr.Zero;
            for (int i = 0; i < 75 && found == IntPtr.Zero; i++) { Thread.Sleep(200); found = Find((uint)p.Id); }
            if (found == IntPtr.Zero) return;
            window = found;
            SetWindowLong(window, GWL_STYLE, GetWindowLong(window, GWL_STYLE) & ~FRAME);
        }
        layer.BeginInvoke((Action)Arrange);
        // Edge may take focus a moment after its window appears.
        for (int i = 0, clear = 0; i < 30 && clear < 10; i++) { Thread.Sleep(100); if (GetForegroundWindow() == window) { GiveBackFocus(before); clear = 0; } else clear++; }
    }

    // A new Edge window takes focus once when it opens; return it to whatever had it (usually the game).
    static void GiveBackFocus(IntPtr to)
    {
        IntPtr now = GetForegroundWindow();
        if (now != window || !IsWindow(to)) return;
        uint pid, owner = GetWindowThreadProcessId(now, out pid), me = GetCurrentThreadId();
        AttachThreadInput(me, owner, true);
        SetForegroundWindow(to);
        AttachThreadInput(me, owner, false);
    }

    static void Arrange()
    {
        if (!Alive()) return;
        if (typing) layer.Hide();
        else
        {
            layer.Bounds = area;
            layer.Show();
            SetWindowPos(layer.Handle, new IntPtr(-1), area.X, area.Y, area.Width, area.Height, NOACTIVATE | SHOW);
        }
        // Edge goes just below the layer, with its title bar and thin borders pushed outside the area and clipped off.
        int edge = side / 2, bar = Math.Max(0, top - edge); // the measured height includes the bottom border
        SetWindowPos(window, typing ? new IntPtr(-1) : layer.Handle, area.X - edge, area.Y - bar, area.Width + side, area.Height + top, NOACTIVATE | SHOW | FRAMECHANGED);
        SetWindowRgn(window, CreateRectRgn(edge, bar, edge + area.Width, bar + area.Height), true);
    }

    public static void Trim(int newTop, int newSide)
    {
        if (!Alive() || newTop < 0 || newTop > 300 || newSide < 0 || newSide > 100) return;
        // On scaled displays the page's rounding flips by a pixel or two after every move. Following it
        // would move Edge forever, and Windows holds touches back while it does. Keep the larger value.
        newTop = Settle(top, newTop); newSide = Settle(side, newSide);
        if (newTop == top && newSide == side) return;
        top = newTop; side = newSide;
        layer.BeginInvoke((Action)Arrange);
    }

    public static int Settle(int now, int next) { return next < now && now - next <= 4 ? now : next; }

    static IntPtr Find(uint pid)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l)
        {
            uint p; GetWindowThreadProcessId(h, out p);
            var c = new StringBuilder(64); GetClassName(h, c, 64);
            if (p == pid && IsWindowVisible(h) && c.ToString().StartsWith("Chrome_WidgetWin")) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    // Settings need a real keyboard, so the layer steps aside while they are open.
    public static void AllowTyping(bool on)
    {
        if (!Alive()) return;
        typing = on;
        layer.BeginInvoke((Action)Arrange);
    }

    public static void Close()
    {
        if (layer != null && layer.InvokeRequired) { layer.BeginInvoke((Action)Close); return; }
        if (layer != null) layer.Hide();
        if (Alive()) PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
        window = IntPtr.Zero;
    }

    public static void Touch(string kind, int id, int x, int y)
    {
        string json = "{\"kind\":\"" + kind + "\",\"id\":" + id + ",\"x\":" + x + ",\"y\":" + y + "}";
        lock (Listeners) foreach (var q in Listeners) q.TryAdd(json);
    }
}

class TouchLayer : Form
{
    public TouchLayer()
    {
        FormBorderStyle = FormBorderStyle.None; ShowInTaskbar = false; StartPosition = FormStartPosition.Manual;
        AutoScaleMode = AutoScaleMode.None; BackColor = Color.Black; Opacity = 0.01; Text = "Glasspit touch layer";
    }

    protected override bool ShowWithoutActivation { get { return true; } }

    protected override CreateParams CreateParams
    {
        get { var p = base.CreateParams; p.ExStyle |= 0x08000000 | 0x80 | 0x8; return p; } // no activate, tool window, topmost
    }

    protected override void WndProc(ref Message m)
    {
        const int MOUSEACTIVATE = 0x21, MOVE = 0x200, DOWN = 0x201, UP = 0x202;
        const int PUPDATE = 0x245, PDOWN = 0x246, PUP = 0x247, PACTIVATE = 0x24B, PLOST = 0x24C;
        if (m.Msg == MOUSEACTIVATE || m.Msg == PACTIVATE) { m.Result = new IntPtr(3); return; } // stay inactive, keep the input
        long w = m.WParam.ToInt64(), l = m.LParam.ToInt64();
        int x = (short)(l & 0xffff), y = (short)((l >> 16) & 0xffff);
        if (m.Msg == PDOWN || m.Msg == PUP || m.Msg == PUPDATE || m.Msg == PLOST)
        {
            bool contact = ((w >> 16) & 4) != 0;
            if (m.Msg != PUPDATE || contact)
                Panel.Touch(m.Msg == PDOWN ? "down" : m.Msg == PUP ? "up" : m.Msg == PUPDATE ? "move" : "cancel", (int)(w & 0xffff), x - Left, y - Top);
            m.Result = IntPtr.Zero; return; // handled here, so Windows does not add delayed mouse clicks
        }
        if (m.Msg == DOWN) { Capture = true; Panel.Touch("down", 0, x, y); return; }
        if (m.Msg == UP) { Panel.Touch("up", 0, x, y); Capture = false; return; }
        if (m.Msg == MOVE && (w & 1) != 0) { Panel.Touch("move", 0, x, y); return; }
        base.WndProc(ref m);
    }
}
