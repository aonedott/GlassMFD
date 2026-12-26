// Run with test.cmd, which runs the parts (codec, link, pair, net) side by side.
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
        if (args[0] == "codec") Codec(); else if (args[0] == "link") Link(); else if (args[0] == "pair") Pair(); else Net();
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

    // Whole path against the simulated game.
    static void Link()
    {
        var s = new Settings { Demo = true };
        var link = new GameLink(s);
        Map snap = null;
        for (int i = 0; i < 50; i++) { Thread.Sleep(100); snap = link.Snapshot(); if (((List<object>)link.Actions()["actions"]).Count > PowerKeys.Names.Length) break; }
        Check("demo goes live", (string)((Map)snap["link"])["status"] == "live");
        Check("lights turn off", (bool)link.Trigger("v_lights_off", 0)["ok"]);
        Thread.Sleep(300);
        Check("telemetry shows lights off", !(bool)((Map)((Map)link.Snapshot()["vehicle"])["state"])["lights_enabled"]);
        Check("demo accepts power keys without pressing any", (bool)link.Trigger("power_weapons_max", 0)["ok"]);
        link.Trigger("power_weapons_down", 0); link.Trigger("power_shields_up", 0);
        var moves = (Map)link.Snapshot()["power_moves"];
        Check("power moves are counted from the maximum and from the default", string.Join(",", (int[])moves["weapons"]) == "1,-1" && string.Join(",", (int[])moves["shields"]) == "0,1");
        link.Trigger("power_reset", 0);
        Check("reset clears the power moves", string.Join(",", (int[])((Map)link.Snapshot()["power_moves"])["weapons"]) == "0,0");
        s.Demo = false;
        Check("power keys are off until turned on", ((string)link.Trigger("power_weapons_up", 0)["text"]).StartsWith("Turn on"));
        s.PowerKeys = true; PowerKeys.Game = "no such program";
        Check("no key is pressed unless the game is in front", ((string)link.Trigger("power_weapons_up", 0)["text"]).StartsWith("Click into"));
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
            new HubServer(s, new GameLink(s), P, net);
            Http("GET", lan + "/", null, null, out st);
            Check("closed to the network until a device is added", st == 0);
            Check("ship outlines are served", Http("GET", pc + "/ships.js", null, null, out st).Contains("anvl_hornet_f7c_mk2") && st == 200);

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
            new HubServer(fs, new GameLink(fs), F, net); string fakeCode = NewCode(F);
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