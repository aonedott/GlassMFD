// Used by both the hub and the companion.
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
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

using Map = System.Collections.Generic.Dictionary<string, object>;

class Request
{
    public string Method, Path, Query = "";
    public Dictionary<string, string> Headers = new Dictionary<string, string>();
    public byte[] Body;
    public Stream Out;
    public string Extra = ""; // header lines that go with a stream

    public string Route { get { return Method + " " + Path; } }
    public string Header(string name) { string v; return Headers.TryGetValue(name, out v) ? v : ""; }

    public Map Json()
    {
        return Body.Length == 0 ? new Map() : new JavaScriptSerializer().Deserialize<Map>(Encoding.UTF8.GetString(Body)) ?? new Map();
    }

    public string Cookie(string name)
    {
        foreach (string part in Header("cookie").Split(';'))
            if (part.Trim().StartsWith(name + "=")) return part.Trim().Substring(name.Length + 1);
        return "";
    }

    // Pages opened on the same PC must use a loopback name, which stops DNS rebinding.
    public bool LoopbackHost { get { string h = Header("host").Split(':')[0]; return h == "127.0.0.1" || h == "localhost" || h.StartsWith("127.0.1.", StringComparison.Ordinal); } }
    // Other websites cannot send this header, so they cannot press buttons.
    public bool FromOurPage { get { return Method != "POST" || Header("x-glasspit") != ""; } }

    static string ReadLine(Stream s, ref int budget)
    {
        var b = new StringBuilder();
        while (true)
        {
            int c = s.ReadByte();
            if (c < 0 || --budget < 0) throw new IOException("bad request");
            if (c == '\n') return b.ToString().TrimEnd('\r');
            b.Append((char)c);
        }
    }

    // picture: how large a planet picture may be; everything else is small.
    public static Request Read(Stream s, int picture = 0)
    {
        int budget = 16384, length;
        string[] first = ReadLine(s, ref budget).Split(' ');
        if (first.Length < 2) return null;
        var r = new Request { Method = first[0], Path = first[1].Split('?')[0], Out = s };
        if (r.Path.Length < first[1].Length) r.Query = first[1].Substring(r.Path.Length + 1);
        string line;
        while ((line = ReadLine(s, ref budget)) != "")
        {
            int i = line.IndexOf(':');
            if (i > 0) r.Headers[line.Substring(0, i).ToLowerInvariant()] = line.Substring(i + 1).Trim();
        }
        int.TryParse(r.Header("content-length"), out length);
        // Someone pressed something, so this is no moment for an update. These three the pages send by themselves.
        if (r.Method == "POST" && r.Path != "/api/panel" && r.Path != "/api/view" && r.Path != "/api/prefs") Updater.Touched();
        if (length < 0 || length > (r.Route.StartsWith("POST /api/picture/", StringComparison.Ordinal) ? Math.Max(8192, picture) : 8192)) return null;
        r.Body = new byte[length];
        for (int got = 0; got < length; ) { int n = s.Read(r.Body, got, length - got); if (n <= 0) return null; got += n; }
        return r;
    }
}

static class Web
{
    public static string Json(object o) { return new JavaScriptSerializer { MaxJsonLength = 1 << 24 }.Serialize(o); }

    public static void Reply(Stream s, string status, string type, byte[] body, string extra = "")
    {
        byte[] h = Encoding.ASCII.GetBytes("HTTP/1.1 " + status + "\r\nContent-Type: " + type + "\r\nContent-Length: " + body.Length + "\r\n" + extra +
            (extra.StartsWith("Cache-Control") ? "" : "Cache-Control: no-store\r\n") + "Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n");
        s.Write(h, 0, h.Length); s.Write(body, 0, body.Length); s.Flush();
    }

    public static void ReplyJson(Stream s, object o, string extra = "") { Reply(s, "200 OK", "application/json; charset=utf-8", Encoding.UTF8.GetBytes(Json(o)), extra); }
    public static void Refuse(Stream s, string status, string why) { Reply(s, status, "text/plain; charset=utf-8", Encoding.UTF8.GetBytes(why)); }

    public static void StartEvents(Request r)
    {
        byte[] h = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n" + r.Extra + "Connection: close\r\n\r\n");
        r.Out.Write(h, 0, h.Length); r.Out.Flush();
    }

    public static void Event(Stream s, string data)
    {
        byte[] b = Encoding.UTF8.GetBytes(data == null ? ":\n\n" : "data: " + data + "\n\n");
        s.Write(b, 0, b.Length); s.Flush();
    }

    static readonly byte[] Page = Load("index.html"), Ships = Load("ships.js"), Rocks = Load("mining.js"), Pips = Load("power.js"), Alarms = Load("warnings.js"), Own = Load("custom.js"), Chart = Load("map.json"), Guide = Load("guide.json");
    static byte[] Load(string name)
    {
        using (var r = Assembly.GetExecutingAssembly().GetManifestResourceStream(name))
        {
            var m = new MemoryStream(); if (r != null) r.CopyTo(m); return m.ToArray();
        }
    }

    // Files that hold nothing private.
    public static bool Static(Request r)
    {
        if (r.Route == "GET /") Reply(r.Out, "200 OK", "text/html; charset=utf-8", Page);
        else if (r.Route == "GET /ships.js") Reply(r.Out, "200 OK", "text/javascript; charset=utf-8", Ships);
        else if (r.Route == "GET /warnings.js") Reply(r.Out, "200 OK", "text/javascript; charset=utf-8", Alarms);
        else if (r.Route == "GET /power.js") Reply(r.Out, "200 OK", "text/javascript; charset=utf-8", Pips);
        else if (r.Route == "GET /mining.js") Reply(r.Out, "200 OK", "text/javascript; charset=utf-8", Rocks);
        else if (r.Route == "GET /custom.js") Reply(r.Out, "200 OK", "text/javascript; charset=utf-8", Own);
        else if (r.Route == "GET /map.json") Reply(r.Out, "200 OK", "application/json; charset=utf-8", Chart);
        else if (r.Route == "GET /guide.json") Reply(r.Out, "200 OK", "application/json; charset=utf-8", Guide);
        else if (r.Route.StartsWith("GET /planets/", StringComparison.Ordinal))
        {
            // Only names built into the program exist, so a made-up path finds nothing.
            byte[] b = Load("planets." + r.Route.Substring(13));
            if (b.Length == 0) return false;
            Reply(r.Out, "200 OK", r.Route.EndsWith(".json", StringComparison.Ordinal) ? "application/json; charset=utf-8" : "image/webp", b);
        }
        else if (r.Route.StartsWith("GET /fonts/", StringComparison.Ordinal))
        {
            byte[] b = Load("fonts." + r.Route.Substring(11));
            if (b.Length == 0) return false;
            Reply(r.Out, "200 OK", r.Route.EndsWith(".txt", StringComparison.Ordinal) ? "text/plain; charset=utf-8" : "font/woff2", b);
        }
        else if (r.Route == "GET /manifest.json")
            Reply(r.Out, "200 OK", "application/manifest+json", Encoding.UTF8.GetBytes(Json(new Map { { "name", "Glasspit" }, { "short_name", "Glasspit" }, { "start_url", "/" }, { "display", "fullscreen" },
                { "background_color", "#0c0f0e" }, { "theme_color", "#0c0f0e" }, { "icons", new[] { new Map { { "src", "/icon.png" }, { "sizes", "192x192" }, { "type", "image/png" } } } } })));
        else if (r.Route == "GET /icon.png")
            using (var bmp = Ui.Logo(192)) { var m = new MemoryStream(); bmp.Save(m, System.Drawing.Imaging.ImageFormat.Png); Reply(r.Out, "200 OK", "image/png", m.ToArray()); }
        else return false;
        return true;
    }
}

static class Lan
{
    [DllImport("kernel32.dll")] static extern bool SetHandleInformation(IntPtr h, int mask, int flags);
    // Edge is started by us and would inherit our connections. The port then stays taken until Edge closes, also after we have quit.
    public static void Own(Socket s) { try { SetHandleInformation(s.Handle, 1, 0); } catch (Exception) { } }

    public static TcpListener Listen(IPAddress ip, int port, bool exclusive, Action<TcpClient> serve)
    {
        var l = new TcpListener(ip, port);
        if (exclusive) l.ExclusiveAddressUse = true;
        l.Start(); Own(l.Server);
        int open = 0;
        var t = new Thread(delegate()
        {
            try
            {
                while (true)
                {
                    TcpClient c = l.AcceptTcpClient(); Own(c.Client);
                    if (open > 60) { c.Close(); continue; }
                    var w = new Thread(delegate()
                    {
                        Interlocked.Increment(ref open);
                        try { c.NoDelay = true; c.ReceiveTimeout = 5000; c.SendTimeout = 5000; serve(c); }
                        catch { }
                        finally { c.Close(); Interlocked.Decrement(ref open); }
                    });
                    w.IsBackground = true; w.Start();
                }
            }
            catch { } // listener stopped
        });
        t.IsBackground = true; t.Start();
        return l;
    }

    // Home-network ranges only: nothing from the internet is ever answered.
    public static bool IsPrivate(IPAddress a)
    {
        byte[] b = a.GetAddressBytes();
        if (b.Length != 4) return false;
        return b[0] == 10 || b[0] == 127 || (b[0] == 172 && b[1] >= 16 && b[1] < 32) || (b[0] == 192 && b[1] == 168) || (b[0] == 169 && b[1] == 254) || (b[0] == 100 && b[1] >= 64 && b[1] < 128);
    }

    // This PC's own addresses, the one with a route to the router first.
    public static List<UnicastIPAddressInformation> Addresses()
    {
        var with = new List<UnicastIPAddressInformation>(); var without = new List<UnicastIPAddressInformation>();
        foreach (var n in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (n.OperationalStatus != OperationalStatus.Up || n.NetworkInterfaceType == NetworkInterfaceType.Loopback) continue;
            var p = n.GetIPProperties();
            bool gateway = false;
            foreach (var g in p.GatewayAddresses) if (g.Address.AddressFamily == AddressFamily.InterNetwork && !g.Address.Equals(IPAddress.Any)) gateway = true;
            foreach (var a in p.UnicastAddresses)
                if (a.Address.AddressFamily == AddressFamily.InterNetwork && IsPrivate(a.Address)) (gateway ? with : without).Add(a);
        }
        with.AddRange(without);
        return with;
    }
}

// A browser opens at most six connections to one address, and every panel window keeps two for good: the state and its touches.
// The third window would leave none for anything else. So each window gets those two from an address of its own on this PC,
// 127.0.1.1 and up. Nothing else is answered there, and only to the page on 127.0.0.1.
static class Side
{
    static readonly Dictionary<int, Action<TcpClient>> serving = new Dictionary<int, Action<TcpClient>>();
    static readonly Dictionary<string, TcpListener> open = new Dictionary<string, TcpListener>();

    public static void Serves(int port, Action<TcpClient> serve) { lock (open) serving[port] = serve; }
    public static bool Open(int port, int n)
    {
        lock (open)
        {
            Action<TcpClient> serve; string key = n + ":" + port;
            if (open.ContainsKey(key)) return true;
            if (n < 1 || n > 254 || !serving.TryGetValue(port, out serve)) return false;
            try { open[key] = Lan.Listen(new IPAddress(new byte[] { 127, 0, 1, (byte)n }), port, true, serve); return true; } catch (SocketException) { return false; }
        }
    }

    public static bool Is(TcpClient c) { byte[] b = ((IPEndPoint)c.Client.LocalEndPoint).Address.GetAddressBytes(); return b.Length == 4 && b[0] == 127 && b[1] == 0 && b[2] == 1; }
    public static bool Allows(Request r, int port)
    {
        string page = "http://127.0.0.1:" + port;
        if (r.Header("origin") != page || (r.Route != "GET /events" && r.Route != "GET /taps")) return false;
        r.Extra = "Access-Control-Allow-Origin: " + page + "\r\n"; return true;
    }
}

static class Secret
{
    public const string Alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no I, O, 0 or 1

    public static byte[] Random(int n)
    {
        var b = new byte[n];
        using (var r = RandomNumberGenerator.Create()) r.GetBytes(b);
        return b;
    }
    public static string Hex(byte[] b) { return BitConverter.ToString(b).Replace("-", "").ToLowerInvariant(); }
    public static string Hash(byte[] b) { using (var s = SHA256.Create()) return Hex(s.ComputeHash(b)); }
    public static string Code() { var s = ""; foreach (byte b in Random(8)) s += Alphabet[b & 31]; return s; }
    public static string Clean(string code)
    {
        var s = new StringBuilder();
        foreach (char c in (code ?? "").ToUpperInvariant()) if (Alphabet.IndexOf(c) >= 0) s.Append(c);
        return s.ToString();
    }

    public static bool Same(string a, string b)
    {
        int d = a.Length ^ b.Length;
        for (int i = 0; i < a.Length && i < b.Length; i++) d |= a[i] ^ b[i];
        return d == 0;
    }

    // Both sides prove they know the pairing code and see the same certificate, so nobody in between
    // can pose as the hub. The slow key keeps the code from being guessed out of the proof.
    public static byte[] PairKey(string code, string nonce)
    {
        using (var k = new Rfc2898DeriveBytes(Clean(code), Encoding.UTF8.GetBytes("glasspit pairing " + nonce), 150000, HashAlgorithmName.SHA256)) return k.GetBytes(32);
    }
    public static string Proof(byte[] key, string side, string nonce, string fingerprint)
    {
        using (var h = new HMACSHA256(key)) return Hex(h.ComputeHash(Encoding.UTF8.GetBytes(side + "|" + nonce + "|" + fingerprint)));
    }

    // Encrypted for this Windows user.
    public static string Protect(byte[] b) { return b == null || b.Length == 0 ? "" : Convert.ToBase64String(ProtectedData.Protect(b, null, DataProtectionScope.CurrentUser)); }
    public static byte[] Unprotect(string s)
    {
        try { return s == "" ? new byte[0] : ProtectedData.Unprotect(Convert.FromBase64String(s), null, DataProtectionScope.CurrentUser); }
        catch { return new byte[0]; } // copied from another PC or user
    }
}

// A JSON file whose missing or damaged entries fall back to defaults.
class Store
{
    readonly Map map = new Map();
    public Store(string file)
    {
        try { map = new JavaScriptSerializer().Deserialize<Map>(File.ReadAllText(file)) ?? map; } catch { }
    }
    public T Get<T>(string key, T fallback) { object v; return map.TryGetValue(key, out v) && v is T ? (T)v : fallback; }
    public static void Save(string file, Map m)
    {
        string temp = file + ".new";
        File.WriteAllText(temp, Web.Json(m));
        if (File.Exists(file)) File.Replace(temp, file, null); else File.Move(temp, file);
    }
}

// Requests about the panel windows on this PC, answered the same way by hub and companion.
static class LocalUi
{
    public static bool Handle(Request r, string url, Func<Map> prefs, Action<Map> save)
    {
        if (r.Route == "GET /taps") Taps(r);
        else if (r.Route == "GET /api/prefs") Web.ReplyJson(r.Out, prefs());
        else if (r.Route == "POST /api/prefs") { save(r.Json()); Web.ReplyJson(r.Out, new Map()); }
        else if (r.Route == "POST /api/typing") { var b = r.Json(); Panel.AllowTyping(b["id"] as string, (bool)b["on"]); Web.ReplyJson(r.Out, new Map()); }
        else if (r.Route == "POST /api/panel") { var b = r.Json(); object page; b.TryGetValue("page", out page); Panel.Showing(b["id"] as string, page as string); Panel.Trim(b["id"] as string, (int)b["top"], (int)b["side"]); Web.ReplyJson(r.Out, new Map()); }
        else if (r.Route == "POST /api/closepanel") { Web.ReplyJson(r.Out, new Map()); Panel.Close(r.Json()["id"] as string); }
        else if (r.Route == "POST /api/window")
        {
            string page = r.Json()["page"] as string ?? "";
            ThreadPool.QueueUserWorkItem(delegate { Panel.Window(url, page); }); Web.ReplyJson(r.Out, new Map());
        }
        else if (r.Route == "POST /api/fill")
        {
            var here = Panel.Here();
            ThreadPool.QueueUserWorkItem(delegate { Panel.Open(url, here); }); Web.ReplyJson(r.Out, new Map());
        }
        else return false;
        return true;
    }

    // The touches on one panel window, named by its id.
    static void Taps(Request r)
    {
        var taps = Panel.Listen(r.Query); Stream s = r.Out;
        if (taps == null) { Web.Refuse(s, "404 Not Found", ""); return; }
        try
        {
            Web.StartEvents(r);
            while (true) { string t; Web.Event(s, taps.TryTake(out t, 1000) ? t : null); }
        }
        finally { Panel.Unlisten(r.Query, taps); }
    }
}

static class Ui
{
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
    public static void SharpText() { try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch { } }

    public static Bitmap Logo(int size)
    {
        var bmp = new Bitmap(size, size); float u = size / 32f;
        using (var g = Graphics.FromImage(bmp))
        using (var pen = new Pen(Color.FromArgb(240, 166, 60), 3 * u))
        {
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            g.Clear(Color.FromArgb(18, 23, 21));
            g.DrawRectangle(pen, 4 * u, 4 * u, 24 * u, 24 * u);
            g.DrawLines(pen, new[] { new PointF(9 * u, 20 * u), new PointF(16 * u, 11 * u), new PointF(23 * u, 20 * u) });
        }
        return bmp;
    }
    public static Icon Icon() { return System.Drawing.Icon.FromHandle(Logo(32).GetHicon()); }

    public static string Arg(string[] args, string name)
    {
        string a = Array.Find(args, delegate(string x) { return x.StartsWith("--" + name + "="); });
        return a == null ? null : a.Substring(name.Length + 3);
    }
    public static Rectangle Area(string s) { int[] r = Array.ConvertAll(s.Split(','), int.Parse); return new Rectangle(r[0], r[1], r[2], r[3]); }
    public static string Describe(Screen s, int n) { return "Display " + n + " (" + s.Bounds.Width + " x " + s.Bounds.Height + (s.Primary ? ", main)" : ")"); }
}
