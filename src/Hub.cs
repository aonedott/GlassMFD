// The hub runs on the Star Citizen PC. It reads the game's telemetry and serves it to paired devices.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Authentication;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

using Map = System.Collections.Generic.Dictionary<string, object>;

class Device
{
    public string Id, Name, Kind, TokenHash;
    public int Online; // open live streams, not saved
    public Map View = new Map(); // what its screens show: screens (0 automatic, -1 one MFD filling the window) and pages
    public int ViewVersion; // changes when the hub picks the view, so the device knows to follow
}

class Settings
{
    public string Passphrase = "";
    public bool Demo, Lan, PowerKeys, Locate, ReadScreen, History = true, Update = true;
    public Map PanelPrefs = new Map(); // the private panel window cannot remember these itself
    public string WindowAt = ""; // where the last small window stood
    public int GamePort = 2942;
    public List<Device> Devices = new List<Device>();
    public List<Map> OwnPages = new List<Map>(); // the pages the player put together, the same for every device
    public int OwnVersion; // changes with them, so the devices know to fetch them again
    public Map Loadouts = new Map(); // the parts the player says each ship has: ship to slot to part, the same for every device
    public int LoadoutVersion;
    public byte[] Certificate = new byte[0];
    string file;

    public static Settings Load(string file)
    {
        var f = new Store(file);
        var s = new Settings { file = file, Demo = f.Get("demo", false), GamePort = f.Get("game_port", 2942), PanelPrefs = f.Get("panel", new Map()) };
        s.WindowAt = f.Get("window", ""); s.Lan = f.Get("lan", false); s.PowerKeys = f.Get("power_keys", false); s.Locate = f.Get("locate", false); s.ReadScreen = f.Get("read_screen", false); s.History = f.Get("history", true); s.Update = f.Get("update", true);
        s.Passphrase = Encoding.UTF8.GetString(Secret.Unprotect(f.Get("passphrase", "")));
        s.Certificate = Secret.Unprotect(f.Get("certificate", ""));
        foreach (object o in f.Get("devices", new ArrayList()))
        {
            var m = o as Map;
            try { s.Devices.Add(new Device { Id = (string)m["id"], Name = (string)m["name"], Kind = (string)m["kind"], TokenHash = (string)m["token_hash"],
                View = m.ContainsKey("view") ? CleanView((Map)m["view"]) : new Map(), ViewVersion = m.ContainsKey("view_version") ? (int)m["view_version"] : 0 }); } catch { }
        }
        foreach (object o in f.Get("own_pages", new ArrayList())) { var p = CleanPage(o as Map ?? new Map()); if (p != null) s.OwnPages.Add(p); }
        s.OwnVersion = f.Get("own_version", 0);
        foreach (var pair in f.Get("loadouts", new Map())) { var fit = CleanFit(pair.Value as Map); if (IsShip(pair.Key) && fit.Count > 0) s.Loadouts[pair.Key] = fit; }
        s.LoadoutVersion = f.Get("loadout_version", 0);
        if (s.Certificate.Length == 0) s.Certificate = NewCertificate();
        return s;
    }

    // Counts up by the time, so a new number also differs from any that a device saw before the settings were lost.
    public static int Next(int last) { return Math.Max(last + 1, (int)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds); }

    // Devices send this, so keep only what makes sense.
    public static Map CleanView(Map m)
    {
        object screens, pages; var list = new List<object>();
        m.TryGetValue("screens", out screens); m.TryGetValue("pages", out pages);
        if (pages is IEnumerable && !(pages is string))
            foreach (object p in (IEnumerable)pages)
                if (list.Count < 3 && p is string && Regex.IsMatch((string)p, "^([A-Z]{2,5}|OWN[0-9]{1,6})$")) list.Add(p);
        return new Map { { "screens", screens is int && (int)screens >= -1 && (int)screens <= 3 ? (int)screens : 0 }, { "pages", list } };
    }

    // One of the player's own pages: a name, up to four letters for its key, a number of columns, and what stands where.
    // Any paired device can send one, and every other one shows it.
    public static Map CleanPage(Map m)
    {
        object v; var items = new List<object>(); string id = Text(m, "id", 20);
        if (!Regex.IsMatch(id, "^OWN[0-9]{1,6}$")) return null;
        string name = Text(m, "name", 24), tag = Text(m, "tag", 4); int cols = Number(m, "cols", 2, 8);
        if (m.TryGetValue("items", out v) && v is IEnumerable && !(v is string))
            foreach (object o in (IEnumerable)v)
            {
                var i = o as Map; if (i == null || items.Count >= 40 || !Regex.IsMatch(Text(i, "id", 80), "^[A-Za-z0-9_:]+$")) continue;
                int w = Number(i, "w", 1, cols); string label = Text(i, "label", 20);
                var c = new Map { { "id", Text(i, "id", 80) }, { "x", Number(i, "x", 0, cols - w) }, { "y", Number(i, "y", 0, 400) }, { "w", w }, { "h", Number(i, "h", 1, 8) } };
                if (label != "") c["label"] = label;
                items.Add(c);
            }
        return new Map { { "id", id }, { "name", name == "" ? "My page" : name }, { "tag", tag == "" ? "PAGE" : tag }, { "cols", cols }, { "items", items } };
    }
    public static bool IsShip(string name) { return Regex.IsMatch(name, "^[A-Za-z0-9_]{1,80}$"); }
    // The parts of one ship. An empty part means that nothing is fitted there. The page knows which parts fit where.
    public static Map CleanFit(Map m)
    {
        var fit = new Map();
        if (m != null) foreach (var p in m)
            if (fit.Count < 100 && Regex.IsMatch(p.Key, "^[a-z]{1,10}[0-9]{1,3}$") && p.Value is string && Regex.IsMatch((string)p.Value, "^[A-Za-z0-9_]{0,80}$")) fit[p.Key] = p.Value;
        return fit;
    }
    static string Text(Map m, string key, int most)
    {
        object v; string s = m.TryGetValue(key, out v) && v is string ? Regex.Replace((string)v, @"\p{Cc}", "").Trim() : "";
        return s.Length > most ? s.Substring(0, most) : s;
    }
    static int Number(Map m, string key, int least, int most) { object v; return Math.Max(least, Math.Min(most, m.TryGetValue(key, out v) && v is int ? (int)v : least)); }

    static byte[] NewCertificate()
    {
        using (var rsa = RSA.Create(2048))
        {
            var r = new CertificateRequest("CN=Glasspit hub", rsa, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);
            using (var c = r.CreateSelfSigned(DateTimeOffset.UtcNow.AddDays(-1), DateTimeOffset.UtcNow.AddYears(10))) return c.Export(X509ContentType.Pfx, "");
        }
    }

    // Call with the settings locked.
    public void Save()
    {
        if (file == null) return;
        var devices = new List<object>();
        foreach (var d in Devices) devices.Add(new Map { { "id", d.Id }, { "name", d.Name }, { "kind", d.Kind }, { "token_hash", d.TokenHash }, { "view", d.View }, { "view_version", d.ViewVersion } });
        Store.Save(file, new Map { { "passphrase", Secret.Protect(Encoding.UTF8.GetBytes(Passphrase)) }, { "certificate", Secret.Protect(Certificate) },
            { "demo", Demo }, { "lan", Lan }, { "power_keys", PowerKeys }, { "locate", Locate }, { "read_screen", ReadScreen }, { "history", History }, { "update", Update }, { "game_port", GamePort }, { "panel", PanelPrefs }, { "window", WindowAt }, { "own_pages", OwnPages }, { "own_version", OwnVersion },
            { "loadouts", Loadouts }, { "loadout_version", LoadoutVersion }, { "devices", devices } });
    }
}

// One short-lived code at a time, good for one device and a handful of tries.
class Pairing
{
    string code; DateTime expires; int tries;
    readonly object gate = new object();

    public string New()
    {
        lock (gate) { code = Secret.Code(); expires = DateTime.UtcNow.AddMinutes(5); tries = 0; return code; }
    }

    // Returns true and uses the code up when the check passes.
    public bool Use(Func<string, bool> check)
    {
        lock (gate)
        {
            if (code == null || DateTime.UtcNow > expires || ++tries > 6) { code = null; return false; }
            if (!check(code)) return false;
            code = null; return true;
        }
    }
}

class HubServer
{
    readonly Settings settings;
    readonly GameLink link;
    readonly Pictures pictures;
    readonly int port;
    readonly IPAddress only; // tests use this instead of the real network addresses
    readonly X509Certificate2 certificate;
    readonly string fingerprint;
    readonly Pairing pairing = new Pairing();
    readonly Dictionary<string, TcpListener> lan = new Dictionary<string, TcpListener>();
    UdpClient finder;
    public Updater Updates; // none while running without windows

    public HubServer(Settings s, GameLink l, int port, IPAddress only, string dir)
    {
        pictures = new Pictures(Path.Combine(dir, "pictures"), new Atlas());
        settings = s; link = l; this.port = port; this.only = only;
        certificate = new X509Certificate2(s.Certificate, "");
        fingerprint = Secret.Hash(certificate.RawData);
        Lan.Listen(IPAddress.Loopback, port, true, Serve); Side.Serves(port, Serve);
        Refresh();
        NetworkChange.NetworkAddressChanged += delegate { ThreadPool.QueueUserWorkItem(delegate { Thread.Sleep(1500); Refresh(); }); };
    }

    List<string> Addresses()
    {
        var l = new List<string>();
        if (only != null) l.Add(only.ToString());
        else foreach (var a in Lan.Addresses()) l.Add(a.Address.ToString());
        return l;
    }

    // Listen on exactly the addresses this PC has now, and on none when other devices are not allowed.
    void Refresh()
    {
        lock (lan)
        {
            var want = settings.Lan ? Addresses() : new List<string>();
            foreach (string ip in new List<string>(lan.Keys)) if (!want.Contains(ip)) { lan[ip].Stop(); lan.Remove(ip); }
            foreach (string ip in want)
                if (!lan.ContainsKey(ip)) try { lan[ip] = Lan.Listen(IPAddress.Parse(ip), port, false, Serve); } catch (SocketException) { }
            if (!settings.Lan && finder != null) { finder.Close(); finder = null; }
            if (settings.Lan && finder == null) try { StartFinder(); } catch (SocketException) { }
        }
    }

    // Answers companions that ask the network where the hub is.
    void StartFinder()
    {
        var u = finder = new UdpClient(new IPEndPoint(only ?? IPAddress.Any, port)); Lan.Own(u.Client);
        byte[] reply = Encoding.UTF8.GetBytes(Web.Json(new Map { { "app", "glasspit" }, { "name", Environment.MachineName }, { "port", port }, { "id", fingerprint.Substring(0, 16) } }));
        var t = new Thread(delegate()
        {
            while (finder == u)
                try
                {
                    var from = new IPEndPoint(IPAddress.Any, 0);
                    byte[] q = u.Receive(ref from);
                    if (Encoding.ASCII.GetString(q) == "glasspit?" && Lan.IsPrivate(from.Address)) u.Send(reply, reply.Length, from);
                }
                catch (SocketException) { Thread.Sleep(50); }
                catch (ObjectDisposedException) { return; }
        });
        t.IsBackground = true; t.Start();
    }

    void Serve(TcpClient c)
    {
        // This PC always arrives through 127.0.0.1, or a panel window's own address; every other address is the network side.
        bool side = Side.Is(c), local = side || ((IPEndPoint)c.Client.LocalEndPoint).Address.Equals(IPAddress.Loopback);
        if (!local && (!settings.Lan || !Lan.IsPrivate(((IPEndPoint)c.Client.RemoteEndPoint).Address))) return;

        // Encrypted and plain connections share the port; 0x16 opens a TLS handshake.
        var first = new byte[1];
        if (c.Client.Receive(first, 0, 1, SocketFlags.Peek) != 1) return;
        Stream raw = c.GetStream(); bool tls = first[0] == 0x16;
        if (tls)
        {
            var ssl = new SslStream(raw, false);
            ssl.AuthenticateAsServer(certificate, false, SslProtocols.Tls12, false);
            raw = ssl;
        }
        Request r = Request.Read(new BufferedStream(raw), local ? Pictures.Largest : 0);
        if (r == null) return;
        if ((local && !r.LoopbackHost) || !r.FromOurPage || (side && !Side.Allows(r, port))) { Web.Refuse(r.Out, "403 Forbidden", "Not allowed"); return; }
        if (Web.Static(r)) return;

        Device device = local ? null : Find(r.Cookie("glasspit"));
        if (r.Route == "GET /api/me")
        {
            var me = new Map { { "role", local ? "pc" : device != null ? "device" : "none" }, { "hub", Environment.MachineName }, { "paired", local || device != null } };
            // A companion goes to this version, and waits like the hub while the game runs.
            if (local || device != null) { me["version"] = Updater.Now; me["ready"] = Updater.Ready; me["playing"] = link.Playing; }
            Web.ReplyJson(r.Out, me);
            return;
        }
        if (r.Route == "POST /api/pair" && !local) { Pair(r, tls); return; }
        if (!local && device == null) { Web.Refuse(r.Out, "401 Unauthorized", "Pair this device first"); return; }

        if (r.Route == "GET /events") Events(r, device);
        else if (pictures.Read(r)) { }
        else if (r.Route == "GET /api/actions") Web.ReplyJson(r.Out, link.Actions());
        else if (r.Route == "POST /api/action")
        {
            var b = r.Json(); object name, hold;
            b.TryGetValue("name", out name); b.TryGetValue("hold_ms", out hold);
            Web.ReplyJson(r.Out, link.Trigger(name as string ?? "", hold is int ? (int)hold : 0));
        }
        else if (r.Route == "GET /api/history") Web.ReplyJson(r.Out, link.Log.List());
        else if (r.Route.StartsWith("GET /api/history/", StringComparison.Ordinal)) Reply(r, link.Log.Read(r.Path.Substring(13)));
        else if (r.Route == "POST /api/history")
        {
            var b = r.Json(); object id, n, counts;
            b.TryGetValue("id", out id); b.TryGetValue("n", out n); b.TryGetValue("counts", out counts);
            Reply(r, id is string && n is int && counts is bool ? link.Log.Count((string)id, (int)n, (bool)counts) : null);
        }
        else if (r.Route == "POST /api/view" && device != null) { Report(device, r.Json()); Web.ReplyJson(r.Out, new Map()); }
        else if (r.Route == "GET /api/pages") { Map all; lock (settings) all = new Map { { "version", settings.OwnVersion }, { "pages", settings.OwnPages.ToArray() } }; Web.ReplyJson(r.Out, all); }
        else if (r.Route == "POST /api/page") Web.ReplyJson(r.Out, SavePage(r.Json()));
        else if (r.Route == "GET /api/loadouts") { Map all; lock (settings) all = new Map { { "version", settings.LoadoutVersion }, { "ships", new Map(settings.Loadouts) } }; Web.ReplyJson(r.Out, all); }
        else if (r.Route == "POST /api/loadout") Reply(r, SaveLoadout(r.Json()));
        else if (local && (Manage(r) || pictures.Write(r))) { }
        else if (local && LocalUi.Handle(r, "http://127.0.0.1:" + port + "/", delegate { return settings.PanelPrefs; }, delegate(Map m) { lock (settings) { settings.PanelPrefs = m; settings.Save(); } })) { }
        else Web.Refuse(r.Out, "404 Not Found", "");
    }

    static void Reply(Request r, Map m) { if (m == null) Web.Refuse(r.Out, "404 Not Found", ""); else Web.ReplyJson(r.Out, m); }

    Device Find(string token)
    {
        if (token == "") return null;
        string hash = Secret.Hash(Encoding.ASCII.GetBytes(token));
        lock (settings) return settings.Devices.Find(delegate(Device d) { return Secret.Same(d.TokenHash, hash); });
    }

    // A device says what it shows now. One that has not caught up with the hub's latest pick is ignored.
    void Report(Device d, Map m)
    {
        object v; m.TryGetValue("version", out v);
        lock (settings)
        {
            if (d.ViewVersion != 0 && !(v is int && (int)v == d.ViewVersion)) return;
            d.View = Settings.CleanView(m); settings.Save();
        }
    }

    // Adds, replaces or removes one of the player's own pages.
    Map SavePage(Map m)
    {
        object remove; m.TryGetValue("remove", out remove); var page = Settings.CleanPage(m);
        if (page == null) return new Map { { "error", "That page can't be saved." } };
        lock (settings)
        {
            var all = settings.OwnPages; int at = all.FindIndex(delegate(Map p) { return (string)p["id"] == (string)page["id"]; });
            if (remove is bool && (bool)remove) { if (at >= 0) all.RemoveAt(at); }
            else if (at >= 0) all[at] = page;
            else if (all.Count < 20) all.Add(page);
            else return new Map { { "error", "There can be 20 of your own pages. Delete one first." } };
            settings.OwnVersion = Settings.Next(settings.OwnVersion); settings.Save();
            return new Map { { "version", settings.OwnVersion } };
        }
    }

    // Keeps the parts the player says a ship has. None at all means the stock ship.
    Map SaveLoadout(Map m)
    {
        object ship, fit; m.TryGetValue("ship", out ship); m.TryGetValue("fit", out fit);
        if (!(ship is string) || !Settings.IsShip((string)ship) || !(fit is Map)) return null;
        lock (settings)
        {
            var clean = Settings.CleanFit((Map)fit);
            if (clean.Count == 0) settings.Loadouts.Remove((string)ship);
            else if (settings.Loadouts.Count < 200 || settings.Loadouts.ContainsKey((string)ship)) settings.Loadouts[(string)ship] = clean;
            else return null;
            settings.LoadoutVersion = Settings.Next(settings.LoadoutVersion); settings.Save();
            return new Map { { "version", settings.LoadoutVersion } };
        }
    }

    void Pair(Request r, bool tls)
    {
        var b = r.Json(); object v;
        Func<string, string> text = delegate(string k) { return b.TryGetValue(k, out v) && v is string ? (string)v : ""; };
        string proof = text("proof"), nonce = text("nonce"), code = Secret.Clean(text("code")), answer = "";
        bool ok = pairing.Use(delegate(string real)
        {
            if (proof == "") return Secret.Same(code, real);
            if (!tls || nonce.Length < 16) return false;
            byte[] key = Secret.PairKey(real, nonce);
            answer = Secret.Proof(key, "hub", nonce, fingerprint);
            return Secret.Same(proof, Secret.Proof(key, "companion", nonce, fingerprint));
        });
        if (!ok) { Web.Refuse(r.Out, "403 Forbidden", "That code is wrong or has expired."); return; }

        string token = Secret.Hex(Secret.Random(32)), name = text("name").Trim();
        if (name == "") name = "Device";
        if (name.Length > 40) name = name.Substring(0, 40);
        lock (settings)
        {
            settings.Devices.Add(new Device { Id = Secret.Hex(Secret.Random(4)), Name = name, Kind = proof == "" ? "web" : "companion", TokenHash = Secret.Hash(Encoding.ASCII.GetBytes(token)) });
            settings.Save();
        }
        if (proof == "") Web.ReplyJson(r.Out, new Map { { "ok", true } }, "Set-Cookie: glasspit=" + token + "; Max-Age=31536000; Path=/; HttpOnly; SameSite=Strict\r\n");
        else Web.ReplyJson(r.Out, new Map { { "token", token }, { "proof", answer }, { "name", Environment.MachineName } });
    }

    void Events(Request r, Device d)
    {
        Stream s = r.Out;
        if (d != null) Interlocked.Increment(ref d.Online);
        try
        {
            Web.StartEvents(r);
            string before = ""; int quiet = 0;
            // Removing a device, or closing the hub to the network, ends its stream at once.
            while (d == null || (settings.Lan && settings.Devices.Contains(d)))
            {
                var state = link.Snapshot(); state["own_pages"] = settings.OwnVersion; state["loadouts"] = settings.LoadoutVersion;
                if (d != null) lock (settings) if (d.ViewVersion != 0) state["view"] = new Map(d.View) { { "version", d.ViewVersion } };
                if (pictures.Version != 0) state["pictures"] = pictures.Version;
                string now = Web.Json(state);
                if (now != before || ++quiet >= 10) { Web.Event(s, now); before = now; quiet = 0; }
                Thread.Sleep(100);
            }
        }
        finally { if (d != null) Interlocked.Decrement(ref d.Online); }
    }

    // Only the page on this PC gets here.
    bool Manage(Request r)
    {
        if (r.Route == "GET /api/settings") Web.ReplyJson(r.Out, Public());
        else if (r.Route == "POST /api/settings") { Apply(r.Json()); Web.ReplyJson(r.Out, Public()); }
        else if (r.Route == "POST /api/update") { if (Updates != null) Updates.Ask(); Web.ReplyJson(r.Out, Public()); }
        else if (r.Route == "POST /api/unpair")
        {
            string id = r.Json()["id"] as string;
            lock (settings) { settings.Devices = settings.Devices.FindAll(delegate(Device d) { return d.Id != id; }); settings.Save(); }
            Web.ReplyJson(r.Out, Public());
        }
        else if (r.Route == "POST /api/device")
        {
            var m = r.Json(); object id, name; m.TryGetValue("id", out id); m.TryGetValue("name", out name);
            lock (settings)
            {
                var d = settings.Devices.Find(delegate(Device x) { return x.Id == id as string; });
                if (d != null)
                {
                    string n = (name as string ?? "").Trim();
                    if (n != "") d.Name = n.Length > 40 ? n.Substring(0, 40) : n;
                    if (m.ContainsKey("pages"))
                    {
                        d.View = Settings.CleanView(m);
                        d.ViewVersion = Settings.Next(d.ViewVersion);
                    }
                    settings.Save();
                }
            }
            Web.ReplyJson(r.Out, Public());
        }
        else if (r.Route == "POST /api/forget")
        {
            var b = r.Json(); object id, all; b.TryGetValue("id", out id); b.TryGetValue("all", out all);
            if (all is bool && (bool)all) link.Log.Delete(null); else if (id is string) link.Log.Delete((string)id);
            Web.ReplyJson(r.Out, link.Log.List());
        }
        else if (r.Route == "POST /api/newcode")
        {
            lock (settings) { settings.Lan = true; settings.Save(); }
            Refresh();
            var ips = Addresses();
            if (ips.Count == 0) { Web.ReplyJson(r.Out, new Map { { "error", "This PC isn't on a home network. Connect it to your router first." } }); return true; }
            string code = pairing.New(), at = ips[0] + ":" + port;
            Web.ReplyJson(r.Out, new Map { { "code", code.Substring(0, 4) + "-" + code.Substring(4) }, { "address", at }, { "url", "http://" + at + "/#" + code }, { "seconds", 300 } });
        }
        else return false;
        return true;
    }

    Map Public()
    {
        string news = Updates == null ? "" : Updates.Text;
        lock (settings)
        {
            var l = new List<object>();
            foreach (var d in settings.Devices) l.Add(new Map { { "id", d.Id }, { "name", d.Name }, { "kind", d.Kind }, { "online", d.Online > 0 }, { "view", d.View } });
            return new Map { { "has_passphrase", settings.Passphrase != "" }, { "demo", settings.Demo }, { "lan", settings.Lan }, { "power_keys", settings.PowerKeys }, { "locate", settings.Locate }, { "read_screen", settings.ReadScreen }, { "history", settings.History }, { "update", settings.Update }, { "version", Updater.Now }, { "update_text", news }, { "devices", l } };
        }
    }

    void Apply(Map m)
    {
        object v; bool game = false;
        lock (settings)
        {
            if (m.TryGetValue("passphrase", out v) && v is string && ((string)v).Trim() != "")
            {
                string p = ((string)v).Trim();
                foreach (char ch in p) if (ch < 32 || ch > 126) throw new IOException("bad passphrase");
                settings.Passphrase = p; settings.Demo = false; game = true;
            }
            if (m.TryGetValue("demo", out v) && v is bool) { settings.Demo = (bool)v; game = true; }
            if (m.TryGetValue("lan", out v) && v is bool) settings.Lan = (bool)v;
            if (m.TryGetValue("power_keys", out v) && v is bool) settings.PowerKeys = (bool)v;
            if (m.TryGetValue("locate", out v) && v is bool) settings.Locate = (bool)v;
            if (m.TryGetValue("read_screen", out v) && v is bool) settings.ReadScreen = (bool)v;
            if (m.TryGetValue("history", out v) && v is bool) settings.History = (bool)v;
            if (m.TryGetValue("update", out v) && v is bool) settings.Update = (bool)v;
            settings.Save();
        }
        Refresh();
        link.Changed();
        if (game) link.Reconnect();
    }
}

static class HubProgram
{
    [STAThread]
    static int Main(string[] args)
    {
        if (Array.IndexOf(args, "--guard") >= 0) return Updater.Guard();
        Ui.SharpText();
        Application.EnableVisualStyles();
        string dir = Ui.Arg(args, "data") ?? AppDomain.CurrentDomain.BaseDirectory;
        int port = int.Parse(Ui.Arg(args, "port") ?? "8950");
        bool headless = Array.IndexOf(args, "--headless") >= 0, updated = Array.IndexOf(args, "--updated") >= 0;
        if (updated) Updater.AwaitPort(port);
        string bind = Ui.Arg(args, "bind"), spot = Ui.Arg(args, "panel"), url = "http://127.0.0.1:" + port + "/";
        var settings = Settings.Load(Path.Combine(dir, "settings.json"));
        GameLink link; HubServer server;
        try { link = new GameLink(settings, Path.Combine(dir, "history")); server = new HubServer(settings, link, port, bind == null ? null : IPAddress.Parse(bind), dir); if (!headless) link.Watch(); }
        catch (SocketException)
        {
            if (!headless && !updated) MessageBox.Show("Glasspit is already running, or something else uses port " + port + ".\n\nLook for its icon by the clock.", "Glasspit Hub");
            return 1;
        }
        lock (settings) settings.Save();
        if (headless) { Thread.Sleep(Timeout.Infinite); return 0; }

        Panel.Profile = "glasspit-hub-panel";
        Panel.Save = delegate { lock (settings) { settings.WindowAt = Panel.Last; settings.Save(); } };
        Panel.Init(settings.WindowAt);
        var menu = new ContextMenuStrip();
        menu.Items.Add("Open in the browser", null, delegate { Process.Start(url); });
        menu.Items.Add("Open a single MFD window", null, delegate { ThreadPool.QueueUserWorkItem(delegate { Panel.Window(url, ""); }); });
        menu.Items.Add("Add a device", null, delegate { Process.Start(url + "?add"); });
        menu.Items.Add(new ToolStripSeparator());
        int n = 1;
        foreach (Screen sc in Screen.AllScreens)
        {
            Screen screen = sc;
            menu.Items.Add("Full screen on " + Ui.Describe(sc, n++).Replace("Display", "display"), null, delegate { ThreadPool.QueueUserWorkItem(delegate { Panel.Open(url, screen.Bounds); }); });
        }
        menu.Items.Add("Close full screen", null, delegate { Panel.CloseFull(); });
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Check for updates", null, delegate { server.Updates.Ask(); });
        menu.Items.Add("Quit", null, delegate { Application.Exit(); });

        var icon = new NotifyIcon { Icon = Ui.Icon(), Text = "Glasspit Hub " + Updater.Now, ContextMenuStrip = menu, Visible = true };
        icon.DoubleClick += delegate { Process.Start(url); };
        var updates = new Updater(Updater.Hub, args) { Port = port, Keep = Path.Combine(dir, "settings.json"), On = delegate { return settings.Update; }, Playing = delegate { return link.Playing; },
            Windows = Panel.Layout, Quit = delegate { Panel.Do(Application.Exit); }, Say = delegate(string text) { Panel.Do(delegate { icon.ShowBalloonTip(4000, "Glasspit Hub " + Updater.Now, text, ToolTipIcon.Info); }); } };
        string windows = Ui.Arg(args, "windows");
        if (updated)
        {
            icon.ShowBalloonTip(4000, "Glasspit Hub " + Updater.Now, updates.Failed ? updates.Text : "Updated to this version.", ToolTipIcon.Info);
            if (windows != null) ThreadPool.QueueUserWorkItem(delegate { Panel.Reopen(url, windows); });
        }
        else if (spot != null) ThreadPool.QueueUserWorkItem(delegate { Panel.Open(url, Ui.Area(spot)); });
        else
        {
            icon.ShowBalloonTip(4000, "Glasspit Hub is running", "Right-click this icon to add a device or use a touchscreen.", ToolTipIcon.Info);
            Process.Start(url);
        }
        server.Updates = updates; updates.Start();
        Panel.Do(delegate { Updater.Ready = true; }); // runs once the windows do
        Application.Run();
        link.Quit();
        Panel.CloseAll();
        icon.Visible = false;
        return 0;
    }
}
