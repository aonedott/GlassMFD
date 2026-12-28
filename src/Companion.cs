// The companion runs on a second Windows device. It finds the hub, pairs with it, and shows the same
// panels full screen. All traffic to the hub is encrypted and tied to that hub's certificate.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Authentication;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

using Map = System.Collections.Generic.Dictionary<string, object>;

class Found { public string Name, Host, Id; public int Port; public override string ToString() { return Name + "  (" + Host + ")"; } }

class CompanionSettings
{
    public string Host = "", HubName = "", Pin = "", Token = "";
    public int Port;
    public bool AutoFull, Update = true; public int Display;
    public Map PanelPrefs = new Map();
    public string WindowAt = "";
    string file;

    public bool Paired { get { return Token != "" && Pin != ""; } }

    public static CompanionSettings Load(string file)
    {
        var f = new Store(file);
        return new CompanionSettings { file = file, Host = f.Get("host", ""), Port = f.Get("port", 8950), HubName = f.Get("hub", ""), Pin = f.Get("pin", ""),
            Token = Encoding.ASCII.GetString(Secret.Unprotect(f.Get("token", ""))), AutoFull = f.Get("auto_full", false), Update = f.Get("update", true), Display = f.Get("display", 0), PanelPrefs = f.Get("panel", new Map()), WindowAt = f.Get("window", "") };
    }

    public void Save()
    {
        lock (this) Store.Save(file, new Map { { "host", Host }, { "port", Port }, { "hub", HubName }, { "pin", Pin }, { "token", Secret.Protect(Encoding.ASCII.GetBytes(Token)) },
            { "auto_full", AutoFull }, { "update", Update }, { "display", Display }, { "panel", PanelPrefs }, { "window", WindowAt } });
    }
}

class HubLink
{
    readonly CompanionSettings settings;
    readonly IPAddress ask; // tests ask one address instead of the whole network
    readonly int askPort;
    readonly object searching = new object();
    DateTime lastSearch = DateTime.MinValue;
    // What the hub said when it was last asked. Without a fresh answer the game may be running.
    volatile string hubVersion = ""; volatile bool hubPlaying = true; DateTime heard = DateTime.MinValue;
    public string HubVersion { get { return hubVersion; } }
    public bool Playing { get { return hubPlaying || Updater.GameRuns() || DateTime.UtcNow - heard > TimeSpan.FromSeconds(20); } }

    public HubLink(CompanionSettings s, IPAddress ask, int askPort) { settings = s; this.ask = ask; this.askPort = askPort; }

    public List<Found> Search()
    {
        var sockets = new List<UdpClient>(); var found = new List<Found>();
        byte[] q = Encoding.ASCII.GetBytes("glasspit?");
        try
        {
            if (ask != null) { var u = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0)); sockets.Add(u); u.Send(q, q.Length, new IPEndPoint(ask, askPort)); }
            else foreach (var a in Lan.Addresses())
                try
                {
                    var u = new UdpClient(new IPEndPoint(a.Address, 0)) { EnableBroadcast = true };
                    sockets.Add(u);
                    byte[] ip = a.Address.GetAddressBytes(), mask = a.IPv4Mask.GetAddressBytes();
                    for (int i = 0; i < 4; i++) ip[i] |= (byte)~mask[i];
                    u.Send(q, q.Length, new IPEndPoint(new IPAddress(ip), askPort));
                    u.Send(q, q.Length, new IPEndPoint(IPAddress.Broadcast, askPort));
                }
                catch (SocketException) { }

            for (int i = 0; i < 24; i++)
            {
                Thread.Sleep(50);
                foreach (var u in sockets)
                    while (u.Available > 0)
                        try
                        {
                            var from = new IPEndPoint(IPAddress.Any, 0);
                            var m = new JavaScriptSerializer().Deserialize<Map>(Encoding.UTF8.GetString(u.Receive(ref from)));
                            if (m == null || (string)m["app"] != "glasspit") continue;
                            var f = new Found { Name = (string)m["name"], Port = (int)m["port"], Id = (string)m["id"], Host = from.Address.ToString() };
                            if (!found.Exists(delegate(Found x) { return x.Id == f.Id; })) found.Add(f);
                        }
                        catch { } // not a hub's answer
            }
        }
        finally { foreach (var u in sockets) u.Close(); }
        return found;
    }

    static SslStream Dial(string host, int port, string pin, out string seen)
    {
        var tcp = new TcpClient { NoDelay = true, ReceiveTimeout = 6000, SendTimeout = 5000 };
        string print = "";
        try
        {
            var ar = tcp.BeginConnect(host, port, null, null);
            if (!ar.AsyncWaitHandle.WaitOne(2500)) throw new IOException("No answer from " + host + ".");
            tcp.EndConnect(ar);
            var ssl = new SslStream(tcp.GetStream(), false, delegate(object o, System.Security.Cryptography.X509Certificates.X509Certificate c, System.Security.Cryptography.X509Certificates.X509Chain ch, SslPolicyErrors e)
            {
                print = c == null ? "" : Secret.Hash(c.GetRawCertData());
                return print != "" && (pin == null || Secret.Same(pin, print));
            });
            ssl.AuthenticateAsClient("glasspit", null, SslProtocols.Tls12, false);
            seen = print;
            return ssl;
        }
        catch { tcp.Close(); throw; }
    }

    // Opens an encrypted connection to our hub, looking it up again if its address changed.
    public SslStream Connect()
    {
        string seen;
        try { return Dial(settings.Host, settings.Port, settings.Pin, out seen); }
        catch (Exception)
        {
            lock (searching)
            {
                if ((DateTime.UtcNow - lastSearch).TotalSeconds < 5) throw;
                lastSearch = DateTime.UtcNow;
                var f = Search().Find(delegate(Found x) { return settings.Pin.StartsWith(x.Id) && x.Id.Length == 16; });
                if (f == null || (f.Host == settings.Host && f.Port == settings.Port)) throw;
                var ssl = Dial(f.Host, f.Port, settings.Pin, out seen);
                settings.Host = f.Host; settings.Port = f.Port; settings.Save();
                return ssl;
            }
        }
    }

    public static void Write(Stream s, string method, string path, string cookie, byte[] body)
    {
        byte[] h = Encoding.ASCII.GetBytes(method + " " + path + " HTTP/1.1\r\nHost: glasspit\r\nX-Glasspit: 1\r\n" + (cookie == "" ? "" : "Cookie: glasspit=" + cookie + "\r\n") + "Content-Length: " + body.Length + "\r\n\r\n");
        var all = new byte[h.Length + body.Length];
        h.CopyTo(all, 0); body.CopyTo(all, h.Length);
        s.Write(all, 0, all.Length); s.Flush();
    }

    // For short answers: returns the body, and the status code through the out parameter.
    static string Answer(Stream s, out int status)
    {
        var m = new MemoryStream(); var b = new byte[4096]; int n;
        try { while (m.Length < 1 << 16 && (n = s.Read(b, 0, b.Length)) > 0) m.Write(b, 0, n); } catch (IOException) { if (m.Length == 0) throw; }
        string all = Encoding.UTF8.GetString(m.ToArray());
        int cut = all.IndexOf("\r\n\r\n");
        if (cut < 0) throw new IOException("The hub sent an incomplete answer.");
        status = int.Parse(all.Split(' ')[1]);
        return all.Substring(cut + 4);
    }

    public void Pair(string host, int port, string code)
    {
        if (Secret.Clean(code).Length != 8) throw new IOException("The code has 8 letters and numbers.");
        string seen, nonce = Secret.Hex(Secret.Random(16)); int status;
        using (var s = Dial(host, port, null, out seen))
        {
            byte[] key = Secret.PairKey(code, nonce);
            Write(s, "POST", "/api/pair", "", Encoding.UTF8.GetBytes(Web.Json(new Map { { "name", Environment.MachineName }, { "nonce", nonce }, { "proof", Secret.Proof(key, "companion", nonce, seen) } })));
            string answer = Answer(s, out status);
            if (status != 200) throw new IOException(status == 403 ? answer : "The hub refused (" + status + ").");
            var m = new JavaScriptSerializer().Deserialize<Map>(answer);
            if (!Secret.Same((string)m["proof"], Secret.Proof(key, "hub", nonce, seen))) throw new IOException("That isn't your hub. Something on this network is posing as it.");
            settings.Host = host; settings.Port = port; settings.Pin = seen; settings.Token = (string)m["token"]; settings.HubName = (string)m["name"];
            settings.Save();
        }
    }

    // "ok", "removed" when the hub no longer knows us, or "offline".
    public string Check()
    {
        try
        {
            int status;
            using (var s = Connect())
            {
                Write(s, "GET", "/api/me", settings.Token, new byte[0]);
                var m = new JavaScriptSerializer().Deserialize<Map>(Answer(s, out status));
                object v; hubVersion = m.TryGetValue("version", out v) ? v as string ?? "" : ""; // an older hub doesn't say
                hubPlaying = !m.TryGetValue("playing", out v) || !(v is bool) || (bool)v; heard = DateTime.UtcNow;
                return (bool)m["paired"] ? "ok" : "removed";
            }
        }
        catch { return "offline"; }
    }

    // The page on this device talks to us on 127.0.0.1; we pass its requests to the hub.
    public void Serve(TcpClient c)
    {
        Request r = Request.Read(new BufferedStream(c.GetStream()));
        if (r == null) return;
        if (!r.LoopbackHost || !r.FromOurPage || (Side.Is(c) && !Side.Allows(r, ((IPEndPoint)c.Client.LocalEndPoint).Port))) { Web.Refuse(r.Out, "403 Forbidden", "Not allowed"); return; }
        if (Web.Static(r)) return;
        if (LocalUi.Handle(r, "http://" + r.Header("host") + "/", delegate { return settings.PanelPrefs; }, delegate(Map m) { settings.PanelPrefs = m; settings.Save(); })) return;
        if (r.Route == "GET /api/me")
        {
            string state = settings.Paired ? Check() : "removed";
            Web.ReplyJson(r.Out, new Map { { "role", "companion" }, { "hub", settings.HubName }, { "paired", state != "removed" }, { "version", Updater.Now }, { "ready", Updater.Ready } });
            return;
        }
        if (r.Route != "GET /events" && r.Route != "GET /api/pictures" && !r.Route.StartsWith("GET /api/picture/", StringComparison.Ordinal) && r.Route != "GET /api/actions" && r.Route != "POST /api/action" && r.Route != "POST /api/view" && r.Route != "GET /api/loadouts" && r.Route != "POST /api/loadout" && r.Route != "GET /api/pages" && r.Route != "POST /api/page" && r.Route != "GET /api/history" && r.Route != "POST /api/history" && !r.Route.StartsWith("GET /api/history/", StringComparison.Ordinal)) { Web.Refuse(r.Out, "404 Not Found", ""); return; }
        SslStream hub;
        try { hub = Connect(); } catch { Web.Refuse(r.Out, "502 Bad Gateway", "Can't reach the hub"); return; }
        using (hub)
        {
            Write(hub, r.Method, r.Path, settings.Token, r.Body);
            var b = new byte[16384]; int n, from = 0;
            while ((n = hub.Read(b, from, b.Length - from)) > 0)
            {
                n += from; from = 0;
                if (r.Extra != "")
                {
                    // Our own header lines go after the first line of the hub's answer.
                    int end = Array.IndexOf(b, (byte)'\n', 0, n) + 1; if (end == 0) { from = n; continue; }
                    byte[] extra = Encoding.ASCII.GetBytes(r.Extra); r.Extra = "";
                    r.Out.Write(b, 0, end); r.Out.Write(extra, 0, extra.Length); r.Out.Write(b, end, n - end);
                }
                else r.Out.Write(b, 0, n);
                r.Out.Flush();
            }
        }
    }
}

class CompanionWindow : Form
{
    static readonly Color Hull = Color.FromArgb(18, 23, 21), Key = Color.FromArgb(38, 48, 45), Accent = Color.FromArgb(240, 166, 60), Dim = Color.FromArgb(155, 170, 163);
    readonly CompanionSettings settings; readonly HubLink link; readonly string url;
    readonly FlowLayoutPanel body = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoScroll = true, Padding = new Padding(20) };
    Label status; ListBox hubs; TextBox address, code;
    int view; // changes whenever the window switches, so late answers are dropped

    readonly Updater updates;

    public CompanionWindow(CompanionSettings s, HubLink l, string url, Updater updates, bool updated)
    {
        settings = s; link = l; this.url = url; this.updates = updates;
        Text = "Glasspit Companion"; Icon = Ui.Icon(); BackColor = Hull; ForeColor = Color.White;
        Font = new Font("Segoe UI", 10.5f); AutoScaleMode = AutoScaleMode.Dpi; AutoScaleDimensions = new SizeF(96, 96);
        ClientSize = new Size(440, 680); StartPosition = FormStartPosition.CenterScreen; MaximizeBox = false;
        Controls.Add(body);
        Show(settings.Paired);
        Shown += delegate { if (settings.Paired && settings.AutoFull && !updated) FullScreen(); };
    }

    float Zoom { get { return DeviceDpi / 96f; } }
    int Wide { get { return (int)(395 * Zoom); } }

    Label Say(string text, float size, Color color)
    {
        var l = new Label { Text = text, AutoSize = true, MaximumSize = new Size(Wide, 0), Font = new Font("Segoe UI", size, size > 12 ? FontStyle.Bold : FontStyle.Regular), ForeColor = color, Margin = new Padding(0, 0, 0, (int)(8 * Zoom)) };
        body.Controls.Add(l); return l;
    }

    Button Push(string text, bool main, Action act)
    {
        var b = new Button { Text = text, Width = Wide, Height = (int)(46 * Zoom), FlatStyle = FlatStyle.Flat, BackColor = main ? Accent : Key, ForeColor = main ? Color.Black : Color.White, Margin = new Padding(0, (int)(4 * Zoom), 0, (int)(4 * Zoom)) };
        b.FlatAppearance.BorderSize = 0;
        b.Click += delegate { act(); };
        body.Controls.Add(b); return b;
    }

    TextBox Box(string label, string name)
    {
        Say(label, 10.5f, Dim).Margin = new Padding(0, (int)(8 * Zoom), 0, 2);
        var t = new TextBox { Width = Wide, BackColor = Key, ForeColor = Color.White, BorderStyle = BorderStyle.FixedSingle, Font = new Font("Segoe UI", 13f), AccessibleName = name };
        body.Controls.Add(t); return t;
    }

    void Background(Action work) { ThreadPool.QueueUserWorkItem(delegate { try { work(); } catch { } }); }
    void Later(int forView, Action a) { try { BeginInvoke((Action)delegate { if (view == forView) a(); }); } catch (InvalidOperationException) { } }

    void Show(bool paired)
    {
        int mine = ++view;
        body.SuspendLayout(); body.Controls.Clear();
        if (paired) PairedView(mine); else PairView(mine);
        body.ResumeLayout();
    }

    void PairView(int mine)
    {
        Say("Connect to your gaming PC", 16f, Color.White);
        Say("On that PC, run Glasspit Hub, right-click its icon by the clock and choose Add a device.", 10.5f, Dim);
        hubs = new ListBox { Width = Wide, Height = (int)(76 * Zoom), BackColor = Key, ForeColor = Color.White, BorderStyle = BorderStyle.None, IntegralHeight = false, AccessibleName = "Hubs found" };
        body.Controls.Add(hubs);
        address = Box("Address (filled in when a hub is found)", "Address");
        code = Box("Pairing code", "Pairing code"); code.CharacterCasing = CharacterCasing.Upper; code.MaxLength = 9;
        hubs.SelectedIndexChanged += delegate { var f = hubs.SelectedItem as Found; if (f != null) address.Text = f.Host + ":" + f.Port; };
        Button go = null;
        go = Push("Connect", true, delegate { TryPair(mine, go); }); AcceptButton = go;
        status = Say("Looking for hubs on this network", 10.5f, Dim);
        ThreadStart look = delegate
        {
            while (view == mine && !IsDisposed)
            {
                if (IsHandleCreated)
                {
                    var found = link.Search();
                    Later(mine, delegate
                    {
                        foreach (var f in found)
                        {
                            bool known = false; foreach (Found h in hubs.Items) if (h.Id == f.Id) known = true;
                            if (!known) hubs.Items.Add(f);
                        }
                        if (hubs.Items.Count > 0 && hubs.SelectedIndex < 0 && address.Text == "") hubs.SelectedIndex = 0;
                        if (status.ForeColor == Dim) status.Text = hubs.Items.Count > 0 ? "Hub found. Enter the code shown on it." : "No hub found yet. Check that both devices are on the same Wi-Fi.";
                    });
                }
                Thread.Sleep(2000);
            }
        };
        new Thread(look) { IsBackground = true }.Start();
    }

    void TryPair(int mine, Button go)
    {
        string[] at = address.Text.Trim().Split(':'); string typed = code.Text; int port = 8950;
        if (at[0] == "" || (at.Length > 1 && !int.TryParse(at[1], out port))) { status.ForeColor = Accent; status.Text = "Enter the address shown on the hub, like 192.168.1.20:8950."; return; }
        go.Enabled = false; status.ForeColor = Dim; status.Text = "Connecting";
        Background(delegate
        {
            string problem = null;
            try { link.Pair(at[0], port, typed); }
            catch (Exception e) { problem = e is SocketException ? "No answer from " + at[0] + ". Is the hub running, and allowed through Windows Firewall?" : e.Message; }
            Later(mine, delegate
            {
                if (problem == null) { Show(true); return; }
                go.Enabled = true; status.ForeColor = Accent; status.Text = problem;
            });
        });
    }

    void PairedView(int mine)
    {
        Say(settings.HubName, 16f, Color.White);
        status = Say("Checking the connection", 10.5f, Dim);
        if (settings.Display >= Screen.AllScreens.Length) settings.Display = 0;
        var pick = new ComboBox { Width = Wide, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Key, ForeColor = Color.White, FlatStyle = FlatStyle.Flat, Font = new Font("Segoe UI", 12f), AccessibleName = "Display" };
        for (int i = 0; i < Screen.AllScreens.Length; i++) pick.Items.Add(Ui.Describe(Screen.AllScreens[i], i + 1));
        pick.SelectedIndex = settings.Display;
        pick.SelectedIndexChanged += delegate { settings.Display = pick.SelectedIndex; settings.Save(); };
        body.Controls.Add(pick);
        Push("Show full screen", true, FullScreen);
        Push("Open in a browser window", false, delegate { Process.Start(url); });
        Push("Open a single MFD window", false, delegate { Background(delegate { Panel.Window(url, ""); }); });
        var auto = new CheckBox { Text = "Go full screen when this app starts", AutoSize = true, Checked = settings.AutoFull, Margin = new Padding(0, (int)(8 * Zoom), 0, (int)(8 * Zoom)) };
        auto.CheckedChanged += delegate { settings.AutoFull = auto.Checked; settings.Save(); };
        body.Controls.Add(auto);
        Say("To leave full screen, open settings in the top right corner of the panel.", 10.5f, Dim);
        Push("Pair with a different hub", false, delegate { Panel.CloseAll(); settings.Token = settings.Pin = ""; settings.Save(); Show(false); });
        var fresh = new CheckBox { Text = "Update by itself together with the hub", AutoSize = true, Checked = settings.Update, Margin = new Padding(0, (int)(8 * Zoom), 0, (int)(4 * Zoom)) };
        fresh.CheckedChanged += delegate { settings.Update = fresh.Checked; settings.Save(); };
        body.Controls.Add(fresh);
        var news = Say("Version " + Updater.Now, 10.5f, Dim);
        new Thread((ThreadStart)delegate
        {
            while (view == mine && !IsDisposed)
            {
                string s = link.Check(), about = ("Version " + Updater.Now + ". " + updates.Text).Trim();
                if (IsHandleCreated) Later(mine, delegate { news.Text = about; });
                if (IsHandleCreated) Later(mine, delegate { status.Text = s == "ok" ? "Connected, encrypted" : s == "removed" ? "This device was removed on the hub. Pair it again below." : "Can't reach the hub. Is it running, and on the same Wi-Fi?"; status.ForeColor = s == "ok" ? Dim : Accent; });
                Thread.Sleep(4000);
            }
        }) { IsBackground = true }.Start();
    }

    void FullScreen()
    {
        var area = Screen.AllScreens[Math.Min(settings.Display, Screen.AllScreens.Length - 1)].Bounds;
        Background(delegate { Panel.Open(url, area); });
    }
}

static class CompanionProgram
{
    [STAThread]
    static int Main(string[] args)
    {
        if (Array.IndexOf(args, "--guard") >= 0) return Updater.Guard();
        Ui.SharpText();
        Application.EnableVisualStyles();
        string dir = Ui.Arg(args, "data") ?? AppDomain.CurrentDomain.BaseDirectory;
        int port = int.Parse(Ui.Arg(args, "local-port") ?? "8960");
        string ask = Ui.Arg(args, "ask"), pair = Ui.Arg(args, "pair"), spot = Ui.Arg(args, "panel"), url = "http://127.0.0.1:" + port + "/";
        bool headless = Array.IndexOf(args, "--headless") >= 0, updated = Array.IndexOf(args, "--updated") >= 0;
        if (updated) Updater.AwaitPort(port);
        var settings = CompanionSettings.Load(Path.Combine(dir, "companion.json"));
        // --ask=address:port looks for the hub there instead of across the network.
        var link = ask == null ? new HubLink(settings, null, 8950) : new HubLink(settings, IPAddress.Parse(ask.Split(':')[0]), int.Parse(ask.Split(':')[1]));
        try { Lan.Listen(IPAddress.Loopback, port, true, link.Serve); Side.Serves(port, link.Serve); }
        catch (SocketException)
        {
            if (!headless && !updated) MessageBox.Show("Glasspit Companion is already running.", "Glasspit Companion");
            return 1;
        }
        if (pair != null) // --pair=address:port,code
        {
            string[] p = pair.Split(',', ':');
            try { link.Pair(p[0], int.Parse(p[1]), p[2]); } catch (Exception e) { File.WriteAllText(Path.Combine(dir, "pair-error.txt"), e.Message); return 2; }
        }
        if (headless) { Thread.Sleep(Timeout.Infinite); return 0; }

        Panel.Profile = "glasspit-companion-panel";
        Panel.Save = delegate { settings.WindowAt = Panel.Last; settings.Save(); };
        Panel.Init(settings.WindowAt);
        var updates = new Updater(Updater.Companion, args) { Port = port, Keep = Path.Combine(dir, "companion.json"), On = delegate { return settings.Update; }, Want = delegate { return settings.Paired ? link.HubVersion : ""; }, Playing = delegate { return link.Playing; },
            Windows = Panel.Layout, Quit = delegate { Panel.Do(Application.Exit); } };
        var w = new CompanionWindow(settings, link, url, updates, updated);
        string windows = Ui.Arg(args, "windows");
        if (updated && windows != null) ThreadPool.QueueUserWorkItem(delegate { Panel.Reopen(url, windows); });
        updates.Start();
        Panel.Do(delegate { Updater.Ready = true; }); // runs once the windows do
        if (spot != null) ThreadPool.QueueUserWorkItem(delegate { Panel.Open(url, Ui.Area(spot)); });
        Application.Run(w);
        Panel.CloseAll();
        return 0;
    }
}
