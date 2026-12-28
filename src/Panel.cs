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

// Shows the page in Edge windows under an invisible touch layer. Edge would take focus from the
// game on every tap; the layer refuses focus and passes the touches to the page instead.
// There is one full-screen panel, and any number of small windows with one MFD each.
static class Panel
{
    public static string Profile = "glasspit-panel"; // the hub and the companion each need their own
    public static string Last = ""; // where the newest small window stood, as x,y,width,height
    public static Action Save = delegate { };
    static readonly List<Pane> panes = new List<Pane>();
    static Control ui;

    // Called once on the UI thread.
    public static void Init(string last)
    {
        Last = last;
        ui = new Control(); IntPtr force = ui.Handle;
        var t = new System.Windows.Forms.Timer { Interval = 300 };
        t.Tick += delegate { foreach (var p in All()) if (!p.Check()) Drop(p); };
        t.Start();
    }

    public static Pane[] All() { lock (panes) return panes.ToArray(); }
    static Pane Get(string id) { lock (panes) return panes.Find(delegate(Pane p) { return p.Id == id; }); }
    public static void Do(Action a) { if (ui != null) ui.BeginInvoke(a); }

    static string EdgePath()
    {
        using (var k = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe"))
        {
            string edge = k == null ? null : k.GetValue(null) as string;
            return edge != null && File.Exists(edge) ? edge : null;
        }
    }

    // Fills a display. Call Open and Window from a background thread: they wait for Edge.
    public static void Open(string url, Rectangle where)
    {
        Pane p; lock (panes) p = panes.Find(delegate(Pane x) { return !x.Small; });
        if (p != null) { ui.Invoke((Action)delegate { p.Area = where; p.Place(); }); return; }
        Start(url, "", where, false);
    }

    // The display the browser is on, when someone asks for the full-screen panel from a browser tab.
    public static Rectangle Here() { return Screen.FromHandle(Win.GetForegroundWindow()).Bounds; }

    // A small window with one MFD. Open as many as you like; each keeps its own page.
    public static void Window(string url, string page)
    {
        var area = Rectangle.Empty; float zoom = Win.Zoom(Screen.PrimaryScreen.Bounds);
        try { if (Last != "") area = Ui.Area(Last); } catch (Exception) { }
        if (area.Width < Pane.Least || area.Height < Pane.Least || !Seen(area))
        {
            var s = Screen.PrimaryScreen.WorkingArea; int w = (int)(560 * zoom), h = Math.Min((int)(680 * zoom), s.Height - (int)(80 * zoom));
            area = new Rectangle(s.X + (s.Width - w) / 2, s.Y + (s.Height - h) / 2, w, h);
        }
        if (Array.Exists(All(), delegate(Pane p) { return p.Small && Math.Abs(p.Area.X - area.X) < 20 && Math.Abs(p.Area.Y - area.Y) < 20; })) area.Location = Free(area, (int)(48 * zoom));
        Start(url, page, area, true);
    }

    // Where the last window's place is taken: the spot on the same screen that covers the least of the others, the nearest of those.
    // All of the window stays on the screen, with room for its bar above.
    static Point Free(Rectangle area, int bar)
    {
        var s = Screen.FromRectangle(area).WorkingArea; int right = Math.Max(s.X, s.Right - area.Width), low = Math.Max(s.Y + bar, s.Bottom - area.Height);
        var taken = Array.FindAll(All(), delegate(Pane p) { return p.Small; });
        Point best = new Point(right, low); double least = double.MaxValue;
        for (int y = s.Y + bar; ; y = Math.Min(y + bar, low))
        {
            for (int x = s.X; ; x = Math.Min(x + bar, right))
            {
                var spot = new Rectangle(x, y, area.Width, area.Height); double cost = (Math.Abs(x - area.X) + Math.Abs(y - area.Y)) / 1e6;
                foreach (var p in taken) { var both = Rectangle.Intersect(spot, new Rectangle(p.Area.X, p.Area.Y - bar, p.Area.Width, p.Area.Height + bar)); cost += (double)both.Width * both.Height; }
                if (cost < least) { least = cost; best = spot.Location; }
                if (x >= right) break;
            }
            if (y >= low) break;
        }
        return best;
    }

    // The open panels in one word, so that they can be opened again after an update: FULL or the page, then the place.
    public static string Layout()
    {
        return string.Join(";", Array.ConvertAll(All(), delegate(Pane p) { return (p.Small ? p.Page : "FULL") + ":" + p.Area.X + "," + p.Area.Y + "," + p.Area.Width + "," + p.Area.Height; }));
    }
    public static void Reopen(string url, string layout)
    {
        foreach (string one in layout.Split(';'))
            try
            {
                string[] p = one.Split(':'); var area = Ui.Area(p[1]);
                if (p[0] == "FULL") Open(url, area); else if (Seen(area)) Start(url, p[0], area, true);
            }
            catch (Exception) { } // the others can still open
    }

    // The bar above the page must stay within reach.
    static bool Seen(Rectangle area)
    {
        foreach (var s in Screen.AllScreens) if (s.WorkingArea.Contains(area.X + area.Width / 2, area.Y + 1)) return true;
        return false;
    }

    static void Start(string url, string page, Rectangle area, bool small)
    {
        if (ui == null) return; // running without windows
        string edge = EdgePath(), one = small ? "single=" + Uri.EscapeDataString(page) : "";
        if (edge == null) { Process.Start(url + (small ? "?" + one : "")); return; }
        IntPtr before = Win.GetForegroundWindow(); var old = Win.Browsers();
        var p = new Pane(Secret.Hex(Secret.Random(4)), area, small);
        Showing(p, page);
        ui.Invoke((Action)p.Build);
        lock (panes) { p.Lane = 1; while (panes.Exists(delegate(Pane x) { return x.Lane == p.Lane; })) p.Lane++; panes.Add(p); }
        string lane = Side.Open(new Uri(url).Port, p.Lane) ? "&lane=" + p.Lane : "";
        // Private window, sign-in off: a plain new profile makes Edge sign in with the Windows account and sync into it.
        // Touches passed on by the layer don't count as touches to Edge, so it has to be told that warnings may make a sound.
        Process.Start(new ProcessStartInfo(edge, "--app=\"" + url + "?panel=" + p.Id + lane + (small ? "&" + one : "") + "\" --user-data-dir=\"" + Path.Combine(Path.GetTempPath(), Profile) +
            "\" --inprivate --disable-sync --allow-browser-signin=false --disable-features=msImplicitSignin --no-first-run --no-default-browser-check --autoplay-policy=no-user-gesture-required" + (small ? " --window-size=560,680" : "")) { UseShellExecute = false });
        // A new Edge window takes focus when it opens, and sometimes again a moment later. Return it to whatever had it.
        for (int i = 0, clear = 0; i < 400 && clear < 20; i++)
        {
            Thread.Sleep(50);
            IntPtr now = Win.GetForegroundWindow();
            bool ours = p.Window != IntPtr.Zero ? now == p.Window : now != before && !old.Contains(now) && Win.Browsers().Contains(now);
            if (ours && !p.Typing) { Win.GiveFocus(before); clear = 0; }
            else if (p.Window != IntPtr.Zero) clear++;
            if (p.Window == IntPtr.Zero)
                foreach (IntPtr h in Win.Browsers())
                    // The page calls itself by the pane's id until it hears that it was found.
                    if (Win.Title(h).Contains(p.Id)) { ui.Invoke((Action)delegate { p.Adopt(h); }); break; }
        }
        if (p.Window == IntPtr.Zero) Do(delegate { Drop(p); });
    }

    static void Drop(Pane p) { lock (panes) panes.Remove(p); p.Dispose(); }

    // What the pages ask for, by the id in their address.
    public static void Trim(string id, int top, int side) { var p = Get(id); if (p != null) Do(delegate { p.Trim(top, side); }); }
    public static void Showing(string id, string page) { var p = Get(id); if (p != null) Showing(p, page); }
    static void Showing(Pane p, string page) { if (System.Text.RegularExpressions.Regex.IsMatch(page ?? "", "^[A-Z]{2,5}[0-9]{0,6}$")) p.Page = page; }
    public static void AllowTyping(string id, bool on) { var p = Get(id); if (p != null) Do(delegate { p.Type(on); }); }
    // Usually asked for by a tap. If the window went at once, Windows would finish that touch on whatever
    // is behind it and make that the active window, so wait until the finger is long gone.
    public static void Close(string id)
    {
        var p = Get(id); if (p == null) return;
        Do(delegate { var t = new System.Windows.Forms.Timer { Interval = 400 }; t.Tick += delegate { t.Dispose(); Drop(p); }; t.Start(); });
    }
    public static BlockingCollection<string> Listen(string id) { var p = Get(id); return p == null ? null : p.Listen(); }
    public static void Unlisten(string id, BlockingCollection<string> q) { var p = Get(id); if (p != null) lock (p.Listeners) p.Listeners.Remove(q); }

    public static void CloseFull() { Do(delegate { foreach (var p in All()) if (!p.Small) Drop(p); }); }
    public static void CloseAll() { foreach (var p in All()) Drop(p); } // on the UI thread

    public static int Settle(int now, int next) { return next < now && now - next <= 4 ? now : next; }
}

// One Edge window, the touch layer over it and, for a small window, the frame around it.
class Pane
{
    public const int Least = 240;
    public readonly string Id; public readonly bool Small;
    public volatile string Page = "SHIP"; // what a small window shows
    public readonly List<BlockingCollection<string>> Listeners = new List<BlockingCollection<string>>();
    public volatile bool Typing;
    public int Lane; // which address of its own the window has, see Side
    public Rectangle Area; // where the page shows
    IntPtr window, before; Rectangle asked;
    int top, side, tries; bool away;
    TouchLayer layer; PaneFrame frame;

    public Pane(string id, Rectangle area, bool small) { Id = id; Area = area; Small = small; }
    public IntPtr Window { get { return window; } }
    public bool Covered { get { return layer.Visible && layer.Bounds == Area && Win.Bounds(window) == asked && Win.Above(layer.Handle, window); } }
    bool Alive { get { return window != IntPtr.Zero && Win.IsWindow(window); } }

    public void Build()
    {
        layer = new TouchLayer(this); IntPtr force = layer.Handle;
        if (Small) { frame = new PaneFrame(this); frame.Put(false); }
    }

    public void Adopt(IntPtr h)
    {
        window = h;
        Win.Unframe(h);
        Place();
        Send("{\"kind\":\"ready\"}");
    }

    // Edge goes below the frame and the touch layer. Its title bar and thin borders are pushed outside the area and clipped off.
    // Edge sometimes undoes the clipping, so the frame covers them as well.
    public void Place()
    {
        if (!Alive) return;
        int edge = side / 2, bar = Math.Max(0, top - edge); // the measured height includes the bottom border
        var want = new Rectangle(Area.X - edge, Area.Y - bar, Area.Width + side, Area.Height + top);
        if (want != asked) { asked = want; tries = 0; }
        Win.Top(window, asked, true);
        Win.Clip(window, new Rectangle(edge, bar, Area.Width, Area.Height));
        if (frame != null) frame.Put(true);
        if (Typing) layer.Hide(); else layer.Put(Area);
    }

    // While the frame is dragged. Edge follows when it can, without holding up the finger.
    public void Move(Rectangle to)
    {
        asked.Offset(to.X - Area.X, to.Y - Area.Y); Area = to; tries = 0;
        frame.Follow(); layer.Bounds = to;
        if (Alive) Win.Follow(window, asked.Location);
    }

    public void Dropped() { Place(); Panel.Last = Area.X + "," + Area.Y + "," + Area.Width + "," + Area.Height; Panel.Save(); }

    // Runs a few times a second. Returns false when Edge has closed its window.
    public bool Check()
    {
        if (window == IntPtr.Zero) return true; // still opening
        if (!Alive) return false;
        if (Win.IsIconic(window) || !Win.IsWindowVisible(window)) { away = true; layer.Hide(); if (frame != null) frame.Hide(); return true; }
        if (frame != null && frame.Held) return true;
        // The layer must cover Edge exactly, or a tap would reach Edge. Moving between displays or
        // picking the window from the taskbar can change that.
        bool wrong = away || (!Typing && !Win.Above(layer.Handle, window)) || ((Win.Bounds(window) != asked || !Win.Clipped(window)) && tries++ < 5);
        away = false;
        if (wrong) Place();
        return true;
    }

    public void Trim(int newTop, int newSide)
    {
        if (newTop < 0 || newTop > 300 || newSide < 0 || newSide > 100) return;
        // On scaled displays the page's rounding flips by a pixel or two after every move. Following it
        // would move Edge forever, and Windows holds touches back while it does. Keep the larger value.
        newTop = Panel.Settle(top, newTop); newSide = Panel.Settle(side, newSide);
        if (newTop == top && newSide == side) return;
        top = newTop; side = newSide;
        Place();
    }

    // Writing in a text field needs the real keyboard, so only then Edge gets focus and the layer steps
    // aside. Afterwards focus goes back to the game.
    public void Type(bool on)
    {
        if (!Alive || on == Typing) return;
        Typing = on;
        if (on) before = Win.GetForegroundWindow();
        Place();
        if (on) Win.GiveFocus(window);
        else if (Win.GetForegroundWindow() == window) Win.GiveFocus(before);
    }

    public BlockingCollection<string> Listen()
    {
        var q = new BlockingCollection<string>(1024);
        lock (Listeners) { Listeners.Add(q); if (window != IntPtr.Zero) q.TryAdd("{\"kind\":\"ready\"}"); }
        return q;
    }

    public void Touch(string kind, int id, int x, int y) { Send("{\"kind\":\"" + kind + "\",\"id\":" + id + ",\"x\":" + (x - Area.X) + ",\"y\":" + (y - Area.Y) + "}"); }
    public void Wheel(int by, int x, int y) { Send("{\"kind\":\"wheel\",\"by\":" + by + ",\"x\":" + (x - Area.X) + ",\"y\":" + (y - Area.Y) + "}"); }
    void Send(string json) { lock (Listeners) foreach (var q in Listeners) q.TryAdd(json); }

    public void Dispose()
    {
        if (Alive) Win.PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
        window = IntPtr.Zero;
        if (layer != null) layer.Dispose();
        if (frame != null) frame.Dispose();
    }
}

// A window that takes touch, pen and mouse without ever becoming the active window.
abstract class QuietForm : Form
{
    protected QuietForm()
    {
        FormBorderStyle = FormBorderStyle.None; ShowInTaskbar = false; StartPosition = FormStartPosition.Manual; AutoScaleMode = AutoScaleMode.None;
    }

    protected override bool ShowWithoutActivation { get { return true; } }

    protected override CreateParams CreateParams
    {
        get { var p = base.CreateParams; p.ExStyle |= 0x08000000 | 0x80 | 0x8; return p; } // no activate, tool window, topmost
    }

    public void Put(Rectangle where)
    {
        Bounds = where;
        if (!Visible) Show();
        Win.Top(Handle, where, false);
    }

    // In screen pixels; kind is down, move, up or cancel.
    protected abstract void Contact(string kind, int id, int x, int y);
    protected virtual void Wheel(int by, int x, int y) { }

    protected override void WndProc(ref Message m)
    {
        const int MOUSEACTIVATE = 0x21, MOVE = 0x200, DOWN = 0x201, UP = 0x202, WHEEL = 0x20A;
        const int PUPDATE = 0x245, PDOWN = 0x246, PUP = 0x247, PACTIVATE = 0x24B, PLOST = 0x24C;
        if (m.Msg == MOUSEACTIVATE || m.Msg == PACTIVATE) { m.Result = new IntPtr(3); return; } // stay inactive, keep the input
        long w = m.WParam.ToInt64(), l = m.LParam.ToInt64();
        int x = (short)(l & 0xffff), y = (short)((l >> 16) & 0xffff);
        if (m.Msg == PDOWN || m.Msg == PUP || m.Msg == PUPDATE || m.Msg == PLOST)
        {
            bool contact = ((w >> 16) & 4) != 0;
            if (m.Msg != PUPDATE || contact)
                Contact(m.Msg == PDOWN ? "down" : m.Msg == PUP ? "up" : m.Msg == PUPDATE ? "move" : "cancel", (int)(w & 0xffff), x, y);
            m.Result = IntPtr.Zero; return; // handled here, so Windows neither adds mouse clicks nor moves the pointer
        }
        if (m.Msg == WHEEL) { Wheel((short)((w >> 16) & 0xffff), x, y); return; }
        if (m.Msg == DOWN || m.Msg == UP || (m.Msg == MOVE && (w & 1) != 0))
        {
            var at = Cursor.Position; // the window itself may be moving
            if (m.Msg == DOWN) Capture = true;
            Contact(m.Msg == DOWN ? "down" : m.Msg == UP ? "up" : "move", 0, at.X, at.Y);
            if (m.Msg == UP) Capture = false;
            return;
        }
        base.WndProc(ref m);
    }
}

class TouchLayer : QuietForm
{
    readonly Pane pane;
    public TouchLayer(Pane p) { pane = p; BackColor = Color.Black; Opacity = 0.01; Text = "Glasspit touch layer"; }
    protected override void Contact(string kind, int id, int x, int y) { pane.Touch(kind, id, x, y); }
    protected override void Wheel(int by, int x, int y) { pane.Wheel(by, x, y); }
}

// The bar above a small window: drag it to move, drag the left corner to resize, tap the cross to close.
class PaneFrame : QuietForm
{
    readonly Pane pane;
    int finger = -1; char part; Point from; Rectangle start; // what is being dragged, and since where
    public PaneFrame(Pane p) { pane = p; BackColor = Color.FromArgb(18, 23, 21); DoubleBuffered = true; Text = "Glasspit"; }
    public bool Held { get { return finger >= 0; } }
    int Bar { get { return (int)(40 * Win.Zoom(pane.Area)); } }

    Rectangle Outside { get { var a = pane.Area; int line = Bar / 5; return new Rectangle(a.X - line, a.Y - Bar, a.Width + 2 * line, a.Height + Bar + line); } }
    public void Follow() { Bounds = Outside; }

    // Open in the middle for the page, or closed while there is none to show.
    public void Put(bool open)
    {
        var r = Outside; Region hole = null;
        if (open) { hole = new Region(new Rectangle(Point.Empty, r.Size)); hole.Exclude(new Rectangle(new Point(pane.Area.X - r.X, pane.Area.Y - r.Y), pane.Area.Size)); }
        Region = hole;
        Put(r);
        Invalidate();
    }

    protected override void Contact(string kind, int id, int x, int y)
    {
        if (kind == "down")
        {
            if (finger >= 0) return;
            finger = id; from = new Point(x, y); start = pane.Area;
            part = x >= Right - Bar * 5 / 4 ? 'x' : x < Left + Bar * 5 / 4 ? 'r' : 'm';
            return;
        }
        if (id != finger) return;
        int dx = x - from.X, dy = y - from.Y;
        if (kind == "move")
        {
            if (part == 'm') pane.Move(new Rectangle(start.X + dx, start.Y + dy, start.Width, start.Height));
            if (part == 'r')
            {
                // The bottom right corner stays put. Edge follows when the finger lifts.
                int w = Math.Max(Pane.Least, start.Width - dx), h = Math.Max(Pane.Least, start.Height - dy);
                pane.Area = new Rectangle(start.Right - w, start.Bottom - h, w, h); Put(false);
            }
            return;
        }
        finger = -1;
        if (part == 'x') { if (kind == "up" && Math.Abs(dx) < Bar && Math.Abs(dy) < Bar) Panel.Close(pane.Id); }
        else pane.Dropped();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics; float b = Bar, u = b / 40; g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
        using (var pen = new Pen(Color.FromArgb(155, 170, 163), 2 * u))
        {
            g.DrawLine(pen, 17 * u, 12 * u, 33 * u, 28 * u); // resize
            g.DrawLines(pen, new[] { new PointF(17 * u, 19 * u), new PointF(17 * u, 12 * u), new PointF(24 * u, 12 * u) });
            g.DrawLines(pen, new[] { new PointF(33 * u, 21 * u), new PointF(33 * u, 28 * u), new PointF(26 * u, 28 * u) });
            float r = Width - 25 * u; // close
            g.DrawLine(pen, r - 7 * u, 13 * u, r + 7 * u, 27 * u); g.DrawLine(pen, r - 7 * u, 27 * u, r + 7 * u, 13 * u);
            for (int i = -1; i <= 1; i++) g.DrawLine(pen, Width / 2f - 16 * u, (20 + i * 5) * u, Width / 2f + 16 * u, (20 + i * 5) * u); // grip
        }
    }
}

// The parts of Windows used to place and watch other programs' windows.
static class Win
{
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] struct Box { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box r);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint how);
    [DllImport("user32.dll")] static extern int SetWindowRgn(IntPtr h, IntPtr rgn, bool redraw);
    [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr h, out Box r);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool on);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int l, int t, int r, int b);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(Point p, int how);
    [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr monitor, int kind, out uint x, out uint y);
    const uint NOSIZE = 1, NOZORDER = 4, NOACTIVATE = 0x10, FRAMECHANGED = 0x20, SHOW = 0x40, NOSENDCHANGING = 0x400, ASYNC = 0x4000;

    public static float Zoom(Rectangle at)
    {
        uint x = 96, y;
        try { GetDpiForMonitor(MonitorFromPoint(new Point(at.X + at.Width / 2, at.Y + at.Height / 2), 2), 0, out x, out y); } catch (Exception) { }
        return x / 96f;
    }

    public static HashSet<IntPtr> Browsers()
    {
        var found = new HashSet<IntPtr>();
        EnumWindows(delegate(IntPtr h, IntPtr l)
        {
            var c = new StringBuilder(64); GetClassName(h, c, 64);
            if (IsWindowVisible(h) && c.ToString().StartsWith("Chrome_WidgetWin")) found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string Title(IntPtr h) { var s = new StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
    public static Rectangle Bounds(IntPtr h) { Box b; GetWindowRect(h, out b); return Rectangle.FromLTRB(b.Left, b.Top, b.Right, b.Bottom); }
    public static void Unframe(IntPtr h) { SetWindowLong(h, -16, GetWindowLong(h, -16) & ~(0xC00000 | 0x40000)); } // WS_CAPTION | WS_THICKFRAME
    // Without NOSENDCHANGING, Windows would cut a window that has to be larger than the desktop.
    public static void Top(IntPtr h, Rectangle r, bool reframe) { SetWindowPos(h, new IntPtr(-1), r.X, r.Y, r.Width, r.Height, NOACTIVATE | SHOW | (reframe ? FRAMECHANGED | NOSENDCHANGING : 0)); }
    public static void Follow(IntPtr h, Point to) { SetWindowPos(h, IntPtr.Zero, to.X, to.Y, 0, 0, NOSIZE | NOZORDER | NOACTIVATE | ASYNC); }
    public static void Clip(IntPtr h, Rectangle r) { SetWindowRgn(h, CreateRectRgn(r.Left, r.Top, r.Right, r.Bottom), true); }

    public static bool Clipped(IntPtr h) { Box b; return GetWindowRgnBox(h, out b) != 0; }

    public static bool Above(IntPtr upper, IntPtr lower)
    {
        for (IntPtr h = GetWindow(lower, 3); h != IntPtr.Zero; h = GetWindow(h, 3)) if (h == upper) return true; // 3: the next one up
        return false;
    }

    // Windows lets only the active program hand focus over, so join it for a moment.
    public static void GiveFocus(IntPtr to)
    {
        if (!IsWindow(to)) return;
        uint pid, owner = GetWindowThreadProcessId(GetForegroundWindow(), out pid), me = GetCurrentThreadId();
        bool joined = owner != 0 && owner != me && AttachThreadInput(me, owner, true);
        SetForegroundWindow(to);
        if (joined) AttachThreadInput(me, owner, false);
    }
}
