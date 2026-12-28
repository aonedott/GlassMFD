// Run with test.cmd, which runs the parts (codec, map, link, pair, net) side by side.
// The net part checks the gRPC client against nghttp2.org, a public HTTP/2 server.
using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Web.Script.Serialization;
using System.Text;
using System.Threading;

using Map = System.Collections.Generic.Dictionary<string, object>;

static class Tests
{
    static int failed;
    static void Check(string name, bool ok) { Console.WriteLine((ok ? "ok    " : "FAIL  ") + name); if (!ok) failed++; }

    static byte[] Hex(string s)
    {
        s = s.Replace(" ", "");
        var b = new byte[s.Length / 2];
        for (int i = 0; i < b.Length; i++) b[i] = Convert.ToByte(s.Substring(i * 2, 2), 16);
        return b;
    }

    static bool Status(GameLink link, string want)
    {
        for (int i = 0; i < 100; i++) { if ((string)((Map)link.Snapshot()["link"])["status"] == want) return true; Thread.Sleep(100); }
        return false;
    }

    static string Show(List<Header> l)
    {
        var s = new StringBuilder();
        foreach (var h in l) s.Append(h.Name + "=" + h.Value + ";");
        return s.ToString();
    }

    static int Main(string[] args)
    {
        if (args[0] == "codec") Codec(); else if (args[0] == "map") Position(); else if (args[0] == "link") Link(); else if (args[0] == "pair") Pair(); else Net();
        Console.WriteLine(args[0] + (failed == 0 ? ": all passed" : ": " + failed + " failed"));
        return failed;
    }

    static void Codec()
    {
        // Header compression, with the worked examples from RFC 7541 appendix C.4 and C.6.
        Check("huffman table is complete", Hpack.TableIsComplete());
        var hp = new Hpack();
        Check("RFC C.4.1", Show(hp.Decode(Hex("828684418cf1e3c2e5f23a6ba0ab90f4ff"))) == ":method=GET;:scheme=http;:path=/;:authority=www.example.com;");
        Check("RFC C.4.2 (dynamic table)", Show(hp.Decode(Hex("828684be5886a8eb10649cbf"))) == ":method=GET;:scheme=http;:path=/;:authority=www.example.com;cache-control=no-cache;");
        Check("RFC C.6.1", Show(new Hpack().Decode(Hex("488264025885aec3771a4b6196d07abe941054d444a8200595040b8166e082a62d1bff6e919d29ad171863c78f0b97c8e9ae82ae43d3"))) ==
            ":status=302;cache-control=private;date=Mon, 21 Oct 2013 20:13:21 GMT;location=https://www.example.com;");

        // Protobuf, with bytes written by hand: Vitals{health{current=100,max=100}, heart_rate=60}, field 6 unknown.
        var v = Schema.Decode("Vitals", Hex("0a0a 0d0000c842 150000c842 3005 3d00007042"));
        Check("decodes nested floats and skips unknown fields", (double)((Map)v["health"])["max"] == 100 && (double)v["heart_rate"] == 60);
        Check("optional fields stay absent", !Schema.Decode("Vehicle", new byte[0]).ContainsKey("health"));
        Check("plain fields default to false", (bool)Schema.Decode("Vehicle", new byte[0])["lights_enabled"] == false);
        Check("largest float becomes null", Schema.Decode("Gauge", Hex("0dffff7f7f"))["current"] == null);
        Check("packed shield faces", ((List<object>)Schema.Decode("Shields", Hex("1208 0000803f 0000003f"))["faces"]).Count == 2);
        bool threw = false; try { Schema.Decode("Vitals", Hex("0aff01")); } catch { threw = true; }
        Check("truncated message is rejected", threw);

    }

    static Map Actor(params string[] levels)
    {
        var l = new List<object>();
        foreach (string s in levels) l.Add(new Map { { "id", s.Split('|')[0] }, { "display_name", s.Split('|')[1] } });
        return new Map { { "state", new Map { { "location", new Map { { "hierarchy", l } } } } } };
    }
    static Map Ship(double speed, double heading) { return new Map { { "flight", new Map { { "instruments", new Map { { "speed", speed }, { "heading", heading }, { "vertical_speed_indicator", 0.0 } } } } } }; }

    // Where the player is: the clipboard text, the debug text and the estimate between readings.
    static void Position()
    {
        var atlas = new Atlas(); var now = new DateTime(2026, 12, 27, 12, 0, 0, DateTimeKind.Utc); Body daymar = atlas.Find("Stanton2b"); Map s;
        Check("map loads", atlas.Bodies.Count > 25 && atlas.Places.Count > 1000 && daymar != null);
        var c = Atlas.Coordinates("Coordinates: x:-18930539540.392 y:-2610158765.5 z:33676.674324");
        Check("reads the game's coordinates", c != null && c.Value.X == -18930539540.392 && c.Value.Z == 33676.674324);
        Check("ignores any other clipboard text", Atlas.Coordinates("x:1 y:2 z:3") == null && Atlas.Coordinates("Coordinates: x:1 y:2") == null && Atlas.Coordinates("my password") == null && Atlas.Coordinates("Coordinates: x:1 y:2 z:3 and more") == null);
        var spot = new Vec(100000, -200000, 193000);
        Check("body and system frames convert back and forth", (daymar.ToLocal(daymar.ToSystem(spot, now).Value, now).Value - spot).Length < 1);

        string[] near = { "StantonSolarSystem|Stanton System", "StantonStar|Stanton", "Stanton2|Crusader", "Stanton2b|Daymar" };
        var l = new Locator(atlas);
        Check("a reading waits until the star system is known", l.Fix(daymar.ToSystem(spot, now).Value, now) != "" && l.State(now) == null);
        l.Frame(Actor(near), Ship(0, 0), now); s = l.State(now);
        Check("only a name gives no position", (string)s["how"] == "name" && (string)s["body"] == "Stanton2b" && !s.ContainsKey("at"));
        l.Fix(daymar.ToSystem(spot, now).Value, now); s = l.State(now);
        Check("a reading is exact", (string)s["how"] == "exact" && (string)s["body"] == "Stanton2b" && Math.Abs((double)s["height"] - (spot.Length - 295167)) < 2);
        var start = (double[])s["local"];
        for (int i = 1; i <= 100; i++) l.Frame(Actor(near), Ship(100, 0), now.AddSeconds(i)); s = l.State(now.AddSeconds(100)); var end = (double[])s["local"];
        Check("moving makes it an estimate, further north", (string)s["how"] == "estimate" && (double)s["error"] > 1000 && end[2] > start[2] && Math.Abs(new Vec(end[0] - start[0], end[1] - start[1], end[2] - start[2]).Length - 10000) < 200);
        l.Frame(Actor("PyroSolarSystem|Pyro System"), Ship(0, 0), now.AddSeconds(101));
        Check("another star system drops the position", (string)l.State(now)["how"] == "name");

        l = new Locator(atlas); string[] port = { "StantonSolarSystem|Stanton System", "Stanton4|microTech", "RR_MIC_LEO|Port Tressler" };
        l.Frame(Actor(port), Ship(0, 0), now); s = l.State(now);
        Check("a place on the map gives a rough position", (string)s["how"] == "place" && (double)s["error"] == 5000);
        var jump = Ship(5e7, 0); jump["quantum_travel"] = new Map { { "state", 4L }, { "remaining_distance_m", 2e10 }, { "destination", new Map { { "id", "Stanton1" }, { "display_name", "Hurston" } } } };
        l.Frame(Actor("StantonSolarSystem|Stanton System"), jump, now.AddSeconds(1)); s = l.State(now.AddSeconds(1)); var mid = (double[])s["at"]; Body hurston = atlas.Find("Stanton1");
        Check("a quantum jump is placed by the distance left", (string)s["how"] == "jump" && Math.Abs((new Vec(mid[0], mid[1], mid[2]) - hurston.Pos).Length - 2e10) < 1e5);

        var there = daymar.ToSystem(spot, now).Value;
        string[] text = { "FPS 60.1", "Zone: ARGO_MOLE_871458443445 Pos: -1.00m 20.13m 0.81m", "Zone: OOC_Stanton_2b_Daymar Pos: 100.0000km -200.0000km 193.0000km",
            string.Format(System.Globalization.CultureInfo.InvariantCulture, "Zone: Root Pos: {0:0.0000}km {1:0.0000}km {2:0.0000}km", there.X / 1000, there.Y / 1000, there.Z / 1000),
            "CamPos Planet Zone: 100000.000000 -200000.000000 193000.000000", "Planet: OOC Stanton 2b Daymar  (Load Complete)" };
        var r = Readout.Parse(text, atlas, "Stanton");
        Check("reads the debug text", r.Body == daymar && r.Agrees && r.Local != null && (r.Local.Value - spot).Length < 1 && r.System != null);
        text[4] = "CamPos Planet Zone: 100000. 000000 -200000 .000000 193000000000";
        r = Readout.Parse(text, atlas, "Stanton"); Check("mends lost decimal points", r.Local != null && (r.Local.Value - spot).Length < 1);
        text[4] = "CamPos Planet Zone: 100000.000000 200000.000000 193000.000000";
        r = Readout.Parse(text, atlas, "Stanton"); Check("lines that disagree are dropped", r.Local == null);
        r = Readout.Parse(new[] { "Zone: OOC Stanton 2b_Daymar Pose. lee. eeeekm -2ee.eeeekm 193. eeeekm", "CamPos Planet Zone: løøoee.øoeeøø -2øøoee.øeeeøø 1930ee.øoeeeø" }, atlas, "Stanton"); Check("reads slashed zeros", r.Agrees && r.Local != null && (r.Local.Value - spot).Length < 1);
        l = new Locator(atlas); text[4] = ""; r = Readout.Parse(text, atlas, null);
        Check("one look at the screen isn't enough", !l.Seen(r, now) && l.Seen(r, now.AddSeconds(2)) && (string)l.State(now)["read_by"] == "screen");

        // Windows' own text recognition, on text drawn over a bright and uneven background.
        if (!ScreenText.Ready) { Console.WriteLine("skip  no text recognition on this machine"); return; }
        text[4] = "CamPos Planet Zone: 100000.000000 -200000.000000 193000.000000";
        foreach (int size in new[] { 12, 14, 20 })
            using (var shot = new System.Drawing.Bitmap(size * 60, size * 26))
            {
                using (var g = System.Drawing.Graphics.FromImage(shot)) using (var font = new System.Drawing.Font("Consolas", size, System.Drawing.GraphicsUnit.Pixel))
                using (var back = new System.Drawing.Drawing2D.LinearGradientBrush(new System.Drawing.Rectangle(0, 0, shot.Width, shot.Height), System.Drawing.Color.FromArgb(20, 24, 40), System.Drawing.Color.FromArgb(150, 130, 100), 30f))
                {
                    g.FillRectangle(back, 0, 0, shot.Width, shot.Height); g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                    for (int i = 0; i < text.Length; i++) g.DrawString(text[i], font, System.Drawing.Brushes.White, shot.Width - g.MeasureString(text[i], font).Width - 4, 6 + i * size * 1.25f);
                }
                var lines = ScreenText.Read(shot); r = Readout.Parse(lines, atlas, "Stanton");
                bool ok = r.Body == daymar && r.Local != null && (r.Local.Value - spot).Length < 1;
                Check("reads debug text " + size + " dots high off the screen", ok); if (!ok) foreach (string line in lines) Console.WriteLine("        " + line);
            }
    }

    // Whole path against the simulated game.
    static void Link()
    {
        var s = new Settings { Demo = true };
        var link = new GameLink(s);
        Map snap = null;
        for (int i = 0; i < 50; i++) { Thread.Sleep(100); snap = link.Snapshot(); if (((List<object>)link.Actions()["actions"]).Count > PowerKeys.Names.Length + 1) break; }
        Check("demo goes live", (string)((Map)snap["link"])["status"] == "live");
        Check("lights turn off", (bool)link.Trigger("v_lights_off", 0)["ok"]);
        Thread.Sleep(300);
        Check("telemetry shows lights off", !(bool)((Map)((Map)link.Snapshot()["vehicle"])["state"])["lights_enabled"]);
        Check("demo accepts power keys without pressing any", (bool)link.Trigger("power_weapons_max", 0)["ok"]);
        link.Trigger("power_weapons_down", 0); link.Trigger("power_shields_up", 0);
        var moves = (Map)link.Snapshot()["power_moves"];
        Check("power moves are counted from the maximum and from the default", string.Join(",", (int[])moves["weapons"]) == "1,-1" && string.Join(",", (int[])moves["shields"]) == "0,1");
        link.Trigger("power_reset", 0);
        link.Trigger("show_location", 0);
        Check("the demo has a position to show", (string)((Map)link.Snapshot()["position"])["read_by"] == "command");
        Check("reset clears the power moves", string.Join(",", (int[])((Map)link.Snapshot()["power_moves"])["weapons"]) == "0,0");
        s.Demo = false;
        Check("power keys are off until turned on", ((string)link.Trigger("power_weapons_up", 0)["text"]).StartsWith("Turn on"));
        s.PowerKeys = true; PowerKeys.Game = "no such program";
        Check("no key is pressed unless the game is in front", ((string)link.Trigger("power_weapons_up", 0)["text"]).StartsWith("Click into"));
        Check("the location button is off until turned on", ((string)link.Trigger("show_location", 0)["text"]).StartsWith("Turn on"));
        s.Locate = true; Check("nothing is typed unless the game is in front", ((string)link.Trigger("show_location", 0)["text"]).StartsWith("Click into")); s.Locate = false;
        s.PowerKeys = false; s.Demo = true;
        Check("self-destruct is never forwarded", !(bool)link.Trigger("v_self_destruct", 0)["ok"]);

        var mock = new MockGame();
        s.Demo = false; s.GamePort = mock.Port; s.Passphrase = "wrong"; link.Reconnect();
        Check("wrong passphrase is reported", Status(link, "denied"));
        s.Passphrase = MockGame.Passphrase; link.Reconnect();
        Check("right passphrase recovers", Status(link, "live"));
        mock.Stop(); s.GamePort = 1; link.Reconnect();
        Check("missing game is reported", Status(link, "offline"));

    }

    static string Http(string method, string url, string body, string cookie, out int status, bool header = true)
    {
        var r = (HttpWebRequest)WebRequest.Create(url);
        r.Method = method; r.Timeout = 5000; r.Proxy = null;
        if (header) r.Headers["X-Glasspit"] = "1";
        if (cookie != null) r.Headers["Cookie"] = cookie;
        if (body != null) using (var s = r.GetRequestStream()) { var b = Encoding.UTF8.GetBytes(body); s.Write(b, 0, b.Length); }
        HttpWebResponse a;
        try { a = (HttpWebResponse)r.GetResponse(); } catch (WebException e) { a = (HttpWebResponse)e.Response; if (a == null) { status = 0; return ""; } }
        using (a) { status = (int)a.StatusCode; string set = a.Headers["Set-Cookie"]; return set != null ? set.Split(';')[0] : new StreamReader(a.GetResponseStream()).ReadToEnd(); }
    }

    static string NewCode(int port)
    {
        int st; return (string)new JavaScriptSerializer().Deserialize<Map>(Http("POST", "http://127.0.0.1:" + port + "/api/newcode", "{}", null, out st))["code"];
    }

    static string FirstEvent(string at, string cookie)
    {
        var r = (HttpWebRequest)WebRequest.Create(at + "/events"); r.Timeout = r.ReadWriteTimeout = 5000; r.Proxy = null;
        if (cookie != null) r.Headers["Cookie"] = cookie;
        using (var a = r.GetResponse()) using (var s = new StreamReader(a.GetResponseStream())) { string line = s.ReadLine(); r.Abort(); return line ?? ""; }
    }

    static bool Refuses(Action a, string part) { try { a(); return false; } catch (Exception e) { return e.Message.Contains(part); } }

    // Hub, companion and web pairing. 127.0.0.2 plays the part of the home network.
    static void Pair()
    {
        string dir = Path.Combine(Path.GetTempPath(), "glasspit-test-" + Guid.NewGuid().ToString("N")); Directory.CreateDirectory(dir);
        try
        {
            const int P = 18970, Q = 18971; int st; var net = IPAddress.Parse("127.0.0.2");
            string pc = "http://127.0.0.1:" + P, lan = "http://127.0.0.2:" + P;
            var s = Settings.Load(Path.Combine(dir, "settings.json")); s.Demo = true;
            new HubServer(s, new GameLink(s), P, net, dir);
            Http("GET", lan + "/", null, null, out st);
            Check("closed to the network until a device is added", st == 0);
            Check("planet maps are served, and nothing beside them", Http("GET", pc + "/planets/index.json", null, null, out st).Contains("Stanton2b") && st == 200 && Http("GET", pc + "/planets/Stanton2b.webp", null, null, out st).Length > 1000 && Http("GET", pc + "/planets/../settings.json", null, null, out st).IndexOf("passphrase") < 0 && st != 200);
            Check("ship outlines are served", Http("GET", pc + "/ships.js", null, null, out st).Contains("anvl_hornet_f7c_mk2") && st == 200);
            Check("mining rocks are served", Http("GET", pc + "/mining.js", null, null, out st).Contains("Quantainium") && st == 200);

            string code = NewCode(P);
            var cs = CompanionSettings.Load(Path.Combine(dir, "companion.json"));
            var link = new HubLink(cs, net, P);
            var found = link.Search();
            Check("panel frame settles", Panel.Settle(0, 43) == 43 && Panel.Settle(43, 45) == 45 && Panel.Settle(45, 43) == 45 && Panel.Settle(45, 0) == 0);
            Check("companion finds the hub", found.Count == 1 && found[0].Host == "127.0.0.2" && found[0].Port == P);
            Check("wrong code is refused", Refuses(delegate { link.Pair("127.0.0.2", P, "AAAA-AAAA"); }, "wrong"));
            link.Pair("127.0.0.2", P, code.ToLowerInvariant());
            Check("companion pairs", cs.Paired && link.Check() == "ok");
            Check("a code works once", Refuses(delegate { link.Pair("127.0.0.2", P, code); }, "wrong"));

            Lan.Listen(IPAddress.Loopback, Q, true, link.Serve);
            string via = "http://127.0.0.1:" + Q, body = "";
            for (int i = 0; i < 40 && !body.Contains("v_lights_off"); i++) { Thread.Sleep(100); body = Http("GET", via + "/api/actions", null, null, out st); }
            Check("actions arrive through the companion", body.Contains("v_lights_off"));
            Check("a tap reaches the game", Http("POST", via + "/api/action", "{\"name\":\"v_lights_off\"}", null, out st).Contains("\"ok\":true"));
            Check("other websites can't press buttons", Http("POST", via + "/api/action", "{\"name\":\"v_lights_on\"}", null, out st, false) != null && st == 403);
            Http("GET", via + "/api/settings", null, null, out st);
            Check("hub settings stay on the PC", st == 404);

            Http("GET", lan + "/api/actions", null, null, out st);
            Check("unpaired browser is refused", st == 401);
            string web = NewCode(P).Replace("-", "");
            string cookie = Http("POST", lan + "/api/pair", "{\"code\":\"" + web + "\",\"name\":\"Phone\"}", null, out st);
            Http("GET", lan + "/api/actions", null, cookie, out st);
            Check("browser pairs", st == 200);
            Http("GET", lan + "/api/settings", null, cookie, out st);
            bool hidden = st == 404; Http("POST", lan + "/api/newcode", "{}", cookie, out st);
            Check("paired devices can't change the hub", hidden && st == 404);

            // Planet pictures the player adds on the PC.
            string picture = "RIFF1234WEBP" + new string('x', 20000);
            Http("POST", pc + "/api/picture/Stanton2", picture, null, out st); bool saved = st == 200;
            Http("POST", pc + "/api/pictures", "{\"Stanton2\":{\"shift\":0.5,\"lift\":1.2,\"x\":\"<b>\"},\"..\\\\x\":{\"shift\":1}}", null, out st);
            Check("the PC can add a planet picture", saved && st == 200 && Http("GET", pc + "/api/picture/Stanton2", null, null, out st) == picture && Http("GET", pc + "/api/pictures", null, null, out st) == "{\"Stanton2\":{\"shift\":0.5,\"lift\":1.2}}");
            Check("paired devices get it", Http("GET", lan + "/api/picture/Stanton2", null, cookie, out st) == picture && Http("GET", via + "/api/picture/Stanton2", null, null, out st) == picture && FirstEvent(lan, cookie).Contains("\"pictures\":"));
            Http("GET", lan + "/api/picture/Stanton2", null, null, out st); bool closed = st == 401;
            Http("POST", lan + "/api/picture/Stanton2", picture, cookie, out st); closed &= st != 200; Http("POST", lan + "/api/nopictures", "{}", cookie, out st);
            Check("nobody else gets it, and devices can't change it", closed && st == 404);
            // Sent by hand, because Windows' web client tidies such an address before sending it.
            bool odd = true; int at = new Uri(pc).Port;
            foreach (string name in new[] { "..\\settings", "../settings", "..%5Csettings", "settings" })
                using (var raw = new System.Net.Sockets.TcpClient("127.0.0.1", at))
                {
                    byte[] ask = Encoding.ASCII.GetBytes("POST /api/picture/" + name + " HTTP/1.1\r\nHost: 127.0.0.1:" + at + "\r\nX-Glasspit: 1\r\nContent-Length: 13\r\n\r\nRIFF1234WEBPx");
                    raw.GetStream().Write(ask, 0, ask.Length); odd &= new StreamReader(raw.GetStream()).ReadLine().Contains(" 400 ");
                }
            Http("POST", pc + "/api/picture/Stanton1", "hello", null, out st);
            Check("only pictures of known planets are taken", odd && st == 400 && !File.Exists(Path.Combine(dir, "pictures", "Stanton1.img")));
            Http("POST", pc + "/api/nopictures", "{}", null, out st); Check("the PC can remove them", st == 200 && Http("GET", pc + "/api/pictures", null, null, out st) == "{}");

            // Two devices at once, each with its own screens, picked on the hub.
            Device phone = s.Devices.Find(delegate(Device d) { return d.Kind == "web"; }), pad = s.Devices.Find(delegate(Device d) { return d.Kind == "companion"; });
            Http("POST", lan + "/api/view", "{\"version\":0,\"screens\":2,\"pages\":[\"FLT\",\"SHLD\",\"<b>\"]}", cookie, out st);
            Check("a device reports what it shows", st == 200 && (int)phone.View["screens"] == 2 && ((List<object>)phone.View["pages"]).Count == 2);
            Http("POST", via + "/api/view", "{\"version\":0,\"screens\":1,\"pages\":[\"QTM\"]}", null, out st);
            Check("so does a companion", st == 200 && (int)pad.View["screens"] == 1);
            Http("POST", pc + "/api/device", "{\"id\":\"" + phone.Id + "\",\"name\":\"Left phone\",\"screens\":-1,\"pages\":[\"DIAG\"]}", null, out st);
            Check("the hub picks one device's screens and name", phone.Name == "Left phone" && (int)phone.View["screens"] == -1 && (int)pad.View["screens"] == 1);
            Check("each device is told only its own", FirstEvent(lan, cookie).Contains("\"DIAG\"") && !FirstEvent(via, null).Contains("\"view\""));
            Http("POST", lan + "/api/view", "{\"version\":0,\"screens\":3,\"pages\":[\"FLT\"]}", cookie, out st);
            Check("a late report doesn't undo the hub's pick", (int)phone.View["screens"] == -1);
            Http("POST", lan + "/api/device", "{\"id\":\"" + pad.Id + "\",\"name\":\"x\"}", cookie, out st);
            Check("a device can't set up another", st == 404 && pad.Name != "x");

            code = NewCode(P);
            for (int i = 0; i < 6; i++) Http("POST", lan + "/api/pair", "{\"code\":\"WRONGWRG\"}", null, out st);
            Http("POST", lan + "/api/pair", "{\"code\":\"" + code + "\"}", null, out st);
            Check("guessing burns the code", st == 403);

            // An impostor with its own certificate sits at the hub's address.
            const int F = 18972; var fs = Settings.Load(Path.Combine(dir, "fake.json")); fs.Demo = true;
            new HubServer(fs, new GameLink(fs), F, net, Path.Combine(dir, "fake")); string fakeCode = NewCode(F);
            string good = cs.Token; int port = cs.Port; cs.Port = F;
            // Search still finds the real hub, so the link must recover without trusting the impostor.
            Check("impostor is rejected and the real hub found again", link.Check() == "ok" && cs.Port == P && cs.Token == good);
            var other = CompanionSettings.Load(Path.Combine(dir, "other.json")); code = NewCode(P);
            Check("impostor can't use the real hub's code", Refuses(delegate { new HubLink(other, net, F).Pair("127.0.0.2", F, code); }, "wrong") && !other.Paired);

            Check("token and passphrase are not stored readably", !File.ReadAllText(Path.Combine(dir, "companion.json")).Contains(cs.Token) && !File.ReadAllText(Path.Combine(dir, "settings.json")).Contains(cs.Token));
            Check("pairing survives a restart", Settings.Load(Path.Combine(dir, "settings.json")).Devices.Count == 2 && (int)Settings.Load(Path.Combine(dir, "settings.json")).Devices.Find(delegate(Device d) { return d.Kind == "web"; }).View["screens"] == -1 && new HubLink(CompanionSettings.Load(Path.Combine(dir, "companion.json")), net, P).Check() == "ok");
            string id = s.Devices.Find(delegate(Device d) { return d.Kind == "companion"; }).Id;
            Http("POST", pc + "/api/unpair", "{\"id\":\"" + id + "\"}", null, out st);
            Check("removed device loses access", link.Check() == "removed");
            Http("POST", pc + "/api/settings", "{\"lan\":false}", null, out st);
            Http("GET", lan + "/api/actions", null, cookie, out st);
            Check("turning network access off closes it", st == 0);
        }
        finally { Directory.Delete(dir, true); }
    }
    static void Net()
    {
        // Not a gRPC service, but it checks framing, header compression and multiplexing against the reference HTTP/2 server.
        using (var c = new GrpcClient("nghttp2.org", 80, null))
        {
            var a = c.Start("/no-such-page", new byte[0], null);
            var b = c.Start("/no-such-page-2", new byte[0], null);
            Check("reference HTTP/2 server: two streams at once (" + a.Message + ")", a.Done.WaitOne(10000) && a.Message == "HTTP 404" && b.Done.WaitOne(10000) && b.Message == "HTTP 404");
            var d = c.Unary("/no-such-page", new byte[0], 10000);
            Check("reference HTTP/2 server: later stream (" + d.Message + ")", d.Message == "HTTP 404");
        }
    }
}