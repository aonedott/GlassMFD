// Tests.exe touch: real Edge windows and simulated fingers beside a stand-in for the game, in a program of its own.
// It takes over the screen for a minute, so test.cmd leaves it out; GitHub runs it on every push.
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

static class Touch
{
    [StructLayout(LayoutKind.Sequential)] struct Contact
    {
        public int type, id, frame, flags; public IntPtr device, target; public Point pixel, himetric, pixelRaw, himetricRaw;
        public int time, history, input, keys; public long counter; public int change, unused;
        public int touchFlags, touchMask; public int l, t, r, b, rl, rt, rr, rb; public int orientation, pressure;
    }
    [StructLayout(LayoutKind.Sequential)] struct RawDevice { public ushort page, usage; public int flags; public IntPtr target; }
    [DllImport("user32.dll", SetLastError = true)] static extern bool InitializeTouchInjection(int count, int mode);
    [DllImport("user32.dll", SetLastError = true)] static extern bool InjectTouchInput(int count, Contact[] list);
    [DllImport("user32.dll")] static extern bool RegisterRawInputDevices(RawDevice[] d, int n, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);

    // The stand-in: notes when it loses focus and every mouse movement it is told about, the way games read the mouse.
    class Game : Form
    {
        readonly string file; int lost, mouse;
        public Game(string file) { this.file = file; Text = "Pretend game"; Bounds = new Rectangle(0, 0, 500, 300); StartPosition = FormStartPosition.Manual; BackColor = Color.DarkSlateBlue; }
        protected override void OnShown(EventArgs e) { base.OnShown(e); RegisterRawInputDevices(new[] { new RawDevice { page = 1, usage = 2, flags = 0x100, target = Handle } }, 1, Marshal.SizeOf(typeof(RawDevice))); Win.GiveFocus(Handle); Note(); }
        void Note() { try { File.WriteAllText(file, lost + " " + mouse + " " + Handle); } catch (IOException) { } }
        protected override void WndProc(ref Message m)
        {
            if (m.Msg == 0x1C && m.WParam == IntPtr.Zero) { lost++; Note(); } // another program became active
            if (m.Msg == 0xFF) { mouse++; Note(); }
            base.WndProc(ref m);
        }
    }
    public static void Pretend(string file) { Application.Run(new Game(file)); }

    static int refused; // counted, so that only the first is printed
    static void Finger(int flags, params Point[] at)
    {
        var list = new Contact[at.Length];
        for (int i = 0; i < at.Length; i++)
            list[i] = new Contact { type = 2, id = i, flags = flags, pixel = at[i], touchMask = 7, l = at[i].X - 2, t = at[i].Y - 2, r = at[i].X + 2, b = at[i].Y + 2, orientation = 90, pressure = 32000 };
        if (!InjectTouchInput(list.Length, list) && refused++ == 0) Console.WriteLine("        touch refused: " + Marshal.GetLastWin32Error());
        Thread.Sleep(15);
    }
    static void Stroke(Point a, Point b, int steps)
    {
        Finger(0x10000 | 2 | 4, a);
        for (int i = 1; i <= steps; i++) Finger(0x20000 | 2 | 4, new Point(a.X + (b.X - a.X) * i / steps, a.Y + (b.Y - a.Y) * i / steps));
        Finger(0x40000, b); Thread.Sleep(700);
    }
    static void Tap(int x, int y) { Stroke(new Point(x, y), new Point(x, y), 3); }

    static void Shot(string name)
    {
        var s = Screen.PrimaryScreen.Bounds;
        using (var b = new Bitmap(s.Width, s.Height)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(s.Location, Point.Empty, s.Size); b.Save(Path.Combine("tests", "touch-" + name + ".png")); }
    }

    static IntPtr Titled(string part) { foreach (IntPtr h in Win.Browsers()) if (Win.Title(h).Contains(part)) return h; return IntPtr.Zero; }
    static bool Wait(Func<bool> f) { for (int i = 0; i < 100; i++) { if (f()) return true; Thread.Sleep(100); } return false; }

    public static void Run(Action<string, bool> check)
    {
        Ui.SharpText();
        string file = Path.GetTempFileName(), dir = Path.Combine(Path.GetTempPath(), "glasspit-touch-" + Guid.NewGuid().ToString("N")); Directory.CreateDirectory(dir);
        const int P = 18980; string url = "http://127.0.0.1:" + P + "/";
        var s = Settings.Load(Path.Combine(dir, "settings.json")); s.Demo = true;
        new HubServer(s, new GameLink(s), P, IPAddress.Parse("127.0.0.2"), dir);
        var ready = new ManualResetEvent(false); Control back = null;
        var ui = new Thread((ThreadStart)delegate { Panel.Profile = "glasspit-test-" + Process.GetCurrentProcess().Id; Panel.Init(""); back = new Control(); IntPtr force = back.Handle; ready.Set(); Application.Run(); });
        ui.SetApartmentState(ApartmentState.STA); ui.IsBackground = true; ui.Start(); ready.WaitOne();
        var game = Process.Start(new ProcessStartInfo(System.Reflection.Assembly.GetExecutingAssembly().Location, "game \"" + file + "\"") { UseShellExecute = false });
        try
        {
            Wait(delegate { return new FileInfo(file).Length > 0; }); Thread.Sleep(1000); IntPtr g = new IntPtr(int.Parse(File.ReadAllText(file).Split(' ')[2]));
            Func<bool> front = delegate { return Win.GetForegroundWindow() == g; };
            Func<int[]> seen = delegate { return Array.ConvertAll(File.ReadAllText(file).Split(' '), int.Parse); };
            check("touch can be simulated here", InitializeTouchInjection(4, 1));
            Win.GiveFocus(g); check("the stand-in game is in front", Wait(front));

            Panel.Window(url, "SHIP"); IntPtr one = IntPtr.Zero;
            check("a small window opens", Wait(delegate { one = Titled("Ship overview"); return one != IntPtr.Zero; }));
            Thread.Sleep(1500); Shot("small");
            if (one == IntPtr.Zero) return; check("and hands focus back to the game", front());
            Func<string, Pane> pane = delegate(string title) { IntPtr h = Titled(title); foreach (var x in Panel.All()) if (x.Window == h) return x; return null; };
            var p = pane("Ship overview"); float zoom = Win.Zoom(p.Area); SetCursorPos(5, 5); Thread.Sleep(300);
            int[] start = seen();

            Tap(p.Area.Right - (int)(30 * zoom), p.Area.Bottom - (int)(28 * zoom));
            check("a tap turns the page", Win.Title(one).StartsWith("Flight"));
            Point mid = new Point(p.Area.X + p.Area.Width / 2, p.Area.Y + p.Area.Height / 2);
            Stroke(new Point(mid.X + 120, mid.Y), new Point(mid.X - 120, mid.Y), 8);
            check("a swipe turns the page", Win.Title(one).StartsWith("Power"));
            Stroke(new Point(mid.X, mid.Y + 100), new Point(mid.X, mid.Y - 100), 8);
            Rectangle was = p.Area; int bar = was.Y - (int)(20 * zoom);
            Stroke(new Point(mid.X, bar), new Point(mid.X - 90, bar + 30), 10);
            check("dragging its bar moves it", p.Area.X == was.X - 90 && p.Area.Y == was.Y + 30 && p.Area.Size == was.Size);
            was = p.Area; Stroke(new Point(was.X + 15, was.Y - 15), new Point(was.X + 75, was.Y + 35), 10); Thread.Sleep(500); Shot("resized");
            check("dragging its corner resizes it", p.Area.Width == was.Width - 60 && p.Area.Right == was.Right && p.Area.Bottom == was.Bottom);
            check("the touch layer covers Edge", p.Covered);
            int[] end = seen();
            check("the game never lost focus (" + (end[0] - start[0]) + " times)", front() && end[0] == start[0]);
            check("the mouse didn't move, and the game saw no mouse input (" + (end[1] - start[1]) + ")", Cursor.Position == new Point(5, 5) && end[1] == start[1]);

            Panel.AllowTyping(p.Id, true); check("a text field gets the keyboard", Wait(delegate { return Win.GetForegroundWindow() == one; }));
            Panel.AllowTyping(p.Id, false); check("and focus returns to the game after it", Wait(front));

            Panel.Window(url, "FLT"); check("a second window opens beside it", Wait(delegate { return Titled("Flight") != IntPtr.Zero; }) && Panel.All().Length == 2);
            Thread.Sleep(1000); Shot("two"); var two = pane("Flight");
            Tap(two.Area.Right - (int)(20 * zoom), two.Area.Y - (int)(20 * zoom));
            check("its cross closes it", Wait(delegate { return Panel.All().Length == 1 && !Win.IsWindow(two.Window); }) && Win.IsWindow(one)); Thread.Sleep(500);
            check("without handing focus to what is behind it", front());
            // A browser has six connections for one address, so with a few windows open there must still be one left for the last of them.
            foreach (string page in new[] { "PWR", "CHAR", "WPN" }) Panel.Window(url, page);
            check("three more windows open", Wait(delegate { return Titled("Weapons") != IntPtr.Zero; }) && Panel.All().Length == 4); Thread.Sleep(1500);
            var last = pane("Weapons"); check("every window is all on the screen", Array.TrueForAll(Panel.All(), delegate(Pane x) { return Screen.PrimaryScreen.WorkingArea.Contains(x.Area); }));
            Tap(last.Area.Right - (int)(30 * zoom), last.Area.Bottom - (int)(28 * zoom));
            check("the last one still reaches the hub", Wait(delegate { return last.Page != "WPN"; })); check("and fits its frame", last.Covered); Shot("four");
            back.Invoke((Action)Panel.CloseAll); check("all windows close", Wait(delegate { return !Win.IsWindow(one); }));

            check("the game is still in front", front());
            Panel.Open(url, Screen.PrimaryScreen.Bounds); Thread.Sleep(1500); Shot("full"); start = seen(); check("it fills the display", Panel.All()[0].Covered); check("the full-screen panel leaves the game in front", front());
            var area = Screen.PrimaryScreen.Bounds; mid = new Point(area.Width / 4, area.Height / 2);
            for (int i = 0; i < 3; i++) Tap(mid.X, mid.Y); Stroke(mid, new Point(mid.X, mid.Y - 150), 8);
            Finger(0x10000 | 2 | 4, mid, new Point(mid.X + 60, mid.Y)); for (int i = 1; i < 8; i++) Finger(0x20000 | 2 | 4, mid, new Point(mid.X + 60 + i * 8, mid.Y)); Finger(0x40000, mid, new Point(mid.X + 116, mid.Y)); Thread.Sleep(500);
            end = seen(); check("and so do taps, drags and two fingers on it", front() && end[0] == start[0] && end[1] == start[1]);
            var full = Panel.All()[0]; Tap(mid.X, mid.Y); Panel.Close(full.Id); check("closing it from its page keeps the game in front too", Wait(delegate { return !Win.IsWindow(full.Window); }) && front());

            // The same touch on a plain Edge window, to show that this test would notice.
            Process.Start(new ProcessStartInfo("msedge.exe", "--app=" + url + "?single=SHIP --inprivate --no-first-run --user-data-dir=\"" + Path.Combine(dir, "plain") + "\" --window-position=300,100 --window-size=500,500")); IntPtr plain = IntPtr.Zero;
            Wait(delegate { plain = Titled("Ship overview"); return plain != IntPtr.Zero; }); Thread.Sleep(1500); Win.GiveFocus(g); Wait(front); var at = Win.Bounds(plain); start = seen();
            Tap(at.X + at.Width / 2, at.Y + at.Height / 2); end = seen();
            Console.WriteLine("        a plain Edge window: focus lost " + (end[0] - start[0]) + " times, pointer now at " + Cursor.Position + ", mouse input " + (end[1] - start[1]));
            check("a plain Edge window does take focus", !front());
            Win.PostMessage(plain, 0x10, IntPtr.Zero, IntPtr.Zero);
        }
        finally { try { game.Kill(); } catch (InvalidOperationException) { } }
    }
}
