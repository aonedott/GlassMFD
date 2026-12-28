// Run with test.cmd, which runs the parts (codec, map, log, link, pair, net) side by side.
// Tests.exe touch checks that touching the panels leaves the game in front; see Touch.cs.
// Tests.exe update checks that the programs update themselves and undo a version that fails; see Updates.cs.
// The net part checks the gRPC client against nghttp2.org, a public HTTP/2 server.
using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Sockets;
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
        if (args[0] == "codec") Codec(); else if (args[0] == "map") Position(); else if (args[0] == "log") Log(); else if (args[0] == "link") Link(); else if (args[0] == "pair") Pair(); else if (args[0] == "game") { Touch.Pretend(args[1]); return 0; } else if (args[0] == "touch") Touch.Run(Check); else if (args[0] == "update") Updates.Run(Check); else Net();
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

        // What counts as a release to update to.
        Check("version numbers", Release.Number("v0.10.2") > Release.Number("0.9.9") && Release.Number("v1.2") == null && Release.Number("v1.2.3-beta") == null && Release.Number("") == null && Release.Number(null) == null);
        Func<string, string, string, string, string, Release> offer = delegate(string tag, string extra, string digest, string url, string second)
        {
            string one = "{\"name\":\"GlasspitHub.exe\",\"state\":\"uploaded\",\"size\":5,\"digest\":" + digest + ",\"browser_download_url\":\"" + url + "\"}";
            string text = "{\"tag_name\":\"" + tag + "\"," + extra + "\"assets\":[" + one + (second == "" ? "" : "," + one.Replace("GlasspitHub.exe", second)) + "]}";
            return Release.Read(new JavaScriptSerializer().Deserialize<Map>(text), Updater.Hub, "https://github.com/");
        };
        string sum = "\"sha256:" + new string('a', 64) + "\"", place = "https://github.com/a/b", pal = Updater.Companion;
        var fine = offer("v1.2.3", "", sum, place, pal);
        Check("a complete release counts", fine != null && fine.Version == new Version(1, 2, 3) && fine.Size == 5 && fine.Hash == new string('a', 64));
        Check("drafts, trial versions and odd names don't", offer("v1.2.3", "\"draft\":true,", sum, place, pal) == null && offer("v1.2.3", "\"prerelease\":true,", sum, place, pal) == null && offer("newest", "", sum, place, pal) == null);
        Check("nor one without a checksum, without the other program or from elsewhere", offer("v1.2.3", "", "null", place, pal) == null && offer("v1.2.3", "", "\"md5:1\"", place, pal) == null && offer("v1.2.3", "", sum, place, "") == null && offer("v1.2.3", "", sum, "https://example.com/", pal) == null);

        // Protobuf, with bytes written by hand: Vitals{health{current=100,max=100}, heart_rate=60}, field 6 unknown.
        var v = Schema.Decode("Vitals", Hex("0a0a 0d0000c842 150000c842 3005 3d00007042"));
        Check("decodes nested floats and skips unknown fields", (double)((Map)v["health"])["max"] == 100 && (double)v["heart_rate"] == 60);
        Check("optional fields stay absent", !Schema.Decode("Vehicle", new byte[0]).ContainsKey("health"));
        Check("plain fields default to false", (bool)Schema.Decode("Vehicle", new byte[0])["lights_enabled"] == false);
        Check("largest float becomes null", Schema.Decode("Gauge", Hex("0dffff7f7f"))["current"] == null);
        Check("the stall warning is read", Math.Abs((double)((Map)Schema.Decode("Frame", Hex("3a05 2d0000003f"))["force_feedback"])["stick_shaker"] - 0.5) < 0.001);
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
        Check("a name that many places share finds none of them", atlas.FindPlace("Stanton", "", "Rock cave") == null && atlas.FindPlace("Stanton", "", "Port Tressler").Id == "RR_MIC_LEO" && atlas.FindPlace("Stanton", "rr_mic_leo", "") != null);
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

    static readonly DateTime Evening = new DateTime(2026, 12, 27, 20, 0, 0, DateTimeKind.Utc);
    static long frames;
    static Map Playing(long balance, string at, string ship, double speed, long quantum, string contract)
    {
        var places = new List<object>(); foreach (string s in at.Split('>')) places.Add(new Map { { "id", s }, { "display_name", s } });
        var state = new Map { { "uec_balance", balance }, { "crime_stat", 0L }, { "location", new Map { { "hierarchy", places } } } };
        if (contract != null) state["tracked_contract"] = new Map { { "revision", 1L }, { "details", new Map { { "title", contract } } } };
        var f = new Map { { "header", new Map { { "sequence", ++frames } } }, { "game", new Map { { "state", 3L }, { "game_mode", "SC_Default" } } }, { "actor", new Map { { "state", state } } } };
        if (ship != null) f["vehicle"] = new Map { { "state", new Map { { "name", ship }, { "flight", new Map { { "instruments", new Map { { "speed", speed } } } } }, { "quantum_travel", new Map { { "state", quantum }, { "destination", new Map { { "display_name", "Everus Harbor" } } } } } } } };
        return f;
    }
    // Sends the same frame twice a second for a while and returns the time after it.
    static DateTime Play(Journal j, DateTime t, double seconds, Map f) { for (double s = 0; s < seconds; s += .5) j.Frame(f, t.AddSeconds(s)); return t.AddSeconds(seconds); }
    static Map Now(Journal j) { return (Map)j.State()["now"]; }
    static long Sum(Map trip, string what) { return Convert.ToInt64(trip[what]); }
    static List<object> Entries(Journal j, string kind) { return ((List<object>)j.Read((string)Now(j)["id"])["entries"]).FindAll(delegate(object o) { return (string)((Map)o)["kind"] == kind; }); }

    // The trip history: when a trip starts and ends, what counts as money, and what is kept on disk.
    static void Log()
    {
        string dir = Path.Combine(Path.GetTempPath(), "glasspit-log-" + Guid.NewGuid().ToString("N")), folder = Path.Combine(dir, "history"); bool keep = true;
        try
        {
            const string Port = "Stanton>Hurston>Everus Harbor", Space = "Stanton>Hurston";
            var j = new Journal(folder, delegate { return keep; }, Evening); var t = Evening;
            Check("no trip before the game is running", Now(j) == null);
            var menu = Playing(5000, Port, null, 0, 0, null); ((Map)menu["game"])["state"] = 1L; t = Play(j, t, 5, menu);
            var arena = Playing(5000, Port, null, 0, 0, null); ((Map)arena["game"])["game_mode"] = "EA_Duel"; t = Play(j, t, 5, arena);
            Check("menus and Arena Commander don't start one", Now(j) == null);
            t = Play(j, t, 5, Playing(0, Port, null, 0, 0, null));
            t = Play(j, t, 60, Playing(100000, Port, "Hornet", 100, 2, "Delivery"));
            Check("a balance that loads late isn't income", Sum(Now(j), "earned") == 0 && Math.Abs(Sum(Now(j), "seconds") - 65) <= 1);
            Check("distance follows the speed", Math.Abs(Sum(Now(j), "far") - 6000) <= 100 && Sum(Now(j), "top") == 100);
            t = Play(j, t, 1, Playing(100500, Port, "Hornet", 0, 2, "Delivery")); t = Play(j, t, 1, Playing(101000, Port, "Hornet", 0, 2, "Delivery")); t = Play(j, t, 5, Playing(124500, Port, "Hornet", 0, 2, "Delivery"));
            var paid = Entries(j, "money");
            Check("quick steps count as one payment", paid.Count == 1 && (long)((Map)paid[0])["amount"] == 24500 && (string)((Map)paid[0])["place"] == "Everus Harbor");
            t = Play(j, t, 5, Playing(124500, Port, "Hornet", 0, 2, null));
            Check("a contract that ends just after a payment names it", (string)((Map)Entries(j, "money")[0])["text"] == "Delivery");
            t = Play(j, t, 5, Playing(124500, Port, "Hornet", 0, 2, "Bounty")); t = Play(j, t, 5, Playing(124500, Port, "Hornet", 0, 2, null)); t = Play(j, t, 5, Playing(134500, Port, "Hornet", 0, 2, null));
            Check("so does one that ended just before", (string)((Map)Entries(j, "money")[1])["text"] == "Bounty");
            t = Play(j, t, 30, Playing(134500, Port, "Hornet", 0, 2, null)); t = Play(j, t, 5, Playing(104500, Port, "Hornet", 0, 2, null));
            Check("spending is kept apart", Sum(Now(j), "earned") == 34500 && Sum(Now(j), "spent") == 30000);
            t = Play(j, t, 5, Playing(104500, Space, "Hornet", 200, 2, null)); t = Play(j, t, 5, Playing(104500, Port, "Hornet", 0, 2, null));
            Check("leaving a station and coming back isn't another arrival", Entries(j, "place").Count == 1 && Entries(j, "ship").Count == 1);
            t = Play(j, t, 5, Playing(104500, Space, "Hornet", 100, 3, null)); t = Play(j, t, 5, Playing(104500, "Stanton", "Hornet", 8e7, 4, null)); t = Play(j, t, 10, Playing(104500, "Stanton", null, 0, 0, null)); t = Play(j, t, 5, Playing(104500, "Stanton", "Hornet", 8e7, 4, null));
            t = Play(j, t, 5, Playing(104500, Port, "Hornet", 6e6, 5, null));
            Check("leaving the seat during a jump doesn't make it two", Sum(Now(j), "jumps") == 1 && (string)((Map)Entries(j, "jump")[0])["text"] == "Everus Harbor" && Sum(Now(j), "top") == 200);
            var dead = Playing(104500, Port, null, 0, 0, null); dead["events"] = Schema.Decode("Events", Hex("0a020802")); j.Frame(dead, t); j.Frame(dead, t.AddSeconds(.1)); t = t.AddSeconds(1);
            Check("a death counts once", Sum(Now(j), "deaths") == 1);

            string id = (string)Now(j)["id"]; int n = (int)((Map)Entries(j, "money")[2])["n"];
            j.Count(id, n, false); Check("a payment can be left out of the profit", Sum(Now(j), "spent") == 0 && j.Count(id, 999, false) == null && j.Count("..", n, false) == null);
            j.Count(id, n, true); Check("and counted again", Sum(Now(j), "spent") == 30000);
            j.Save(t);
            Check("the trip is saved", File.Exists(Path.Combine(folder, id + ".json")));

            j = new Journal(folder, delegate { return keep; }, t.AddMinutes(10));
            Check("a restarted hub goes on with the same trip", Now(j) != null && (string)Now(j)["id"] == id && Sum(Now(j), "earned") == 34500 && Entries(j, "money").Count == 3);
            t = Play(j, t.AddMinutes(10), 90, Playing(900000000, Port, "Hornet", 0, 2, null));
            Check("a balance that changed while away isn't income", Sum(Now(j), "earned") == 34500 && (string)Now(j)["id"] == id);
            j.Tick(t.AddMinutes(29)); bool open = Now(j) != null; j.Tick(t.AddMinutes(31));
            Check("half an hour away ends the trip", open && Now(j) == null && ((List<object>)j.List()["trips"]).Count == 1);

            t = Play(j, t.AddHours(20), 20, Playing(900000000, Port, "Hornet", 0, 2, null)); j.Save(t); j.Tick(t.AddHours(1));
            Check("a trip of a few seconds isn't kept", ((List<object>)j.List()["trips"]).Count == 1 && Directory.GetFiles(folder).Length == 1);
            File.WriteAllText(Path.Combine(folder, "20200101-000000.json"), "{\"start\":");
            t = Play(j, t.AddHours(20), 90, Playing(900000000, Port, "Hornet", 0, 2, null)); j.Tick(t.AddHours(1));
            j = new Journal(folder, delegate { return keep; }, t.AddHours(2)); var list = (List<object>)j.List()["trips"];
            Check("a damaged file is skipped and left alone, newest trip first", list.Count == 2 && Sum((Map)list[0], "start") > Sum((Map)list[1], "start") && File.Exists(Path.Combine(folder, "20200101-000000.json")));
            j.Delete((string)((Map)list[0])["id"]);
            Check("one trip can be deleted", ((List<object>)j.List()["trips"]).Count == 1 && Directory.GetFiles(folder).Length == 2);
            keep = false; t = Play(j, t.AddHours(20), 90, Playing(900000000, Port, "Hornet", 0, 2, null)); j.Save(t); j.Tick(t.AddHours(1));
            Check("nothing new is saved when it is turned off", (string)j.State()["saving"] == "off" && Directory.GetFiles(folder).Length == 2);
            j.Delete(null); Check("all trips can be deleted", ((List<object>)j.List()["trips"]).Count == 0 && Directory.GetFiles(folder, "2026*").Length == 0);

            var demo = Journal.Pretend(Evening);
            Check("the demo has trips of its own", ((List<object>)demo.List()["trips"]).Count > 10 && Sum(Now(demo), "earned") > 0 && (string)demo.State()["saving"] == "demo");
        }
        finally { if (Directory.Exists(dir)) Directory.Delete(dir, true); }
    }

    // Whole path against the simulated game.
    static void Link()
    {
        var s = new Settings { Demo = true };
        var link = new GameLink(s);
        Map snap = null;
        for (int i = 0; i < 50; i++) { Thread.Sleep(100); snap = link.Snapshot(); if (((List<object>)link.Actions()["actions"]).Count > PowerKeys.Names.Length + 2) break; }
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
        int quiet = (int)link.Snapshot()["silenced"];
        Check("silencing warnings reaches every screen", (bool)link.Trigger("silence_warnings", 0)["ok"] && (int)link.Snapshot()["silenced"] == quiet + 1);
        Check("self-destruct is never forwarded", !(bool)link.Trigger("v_self_destruct", 0)["ok"]);

        var mock = new MockGame();
        s.Demo = false; s.GamePort = mock.Port; s.Passphrase = "wrong"; link.Reconnect();
        Check("wrong passphrase is reported", Status(link, "denied"));
        s.Passphrase = MockGame.Passphrase; link.Reconnect();
        Check("right passphrase recovers", Status(link, "live"));
        mock.Stop(); s.GamePort = 1; link.Reconnect();
        Check("missing game is reported", Status(link, "offline"));

    }

    public static string Http(string method, string url, string body, string cookie, out int status, bool header = true)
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

    // The start of the answer to a page of this origin that asks another address of this PC.
    static string Aside(string host, int port, string path, string origin)
    {
        using (var c = new TcpClient(host, port))
        {
            c.ReceiveTimeout = 5000; var s = c.GetStream();
            byte[] q = Encoding.ASCII.GetBytes("GET " + path + " HTTP/1.1\r\nHost: " + host + ":" + port + "\r\n" + (origin == "" ? "" : "Origin: " + origin + "\r\n") + "\r\n"); s.Write(q, 0, q.Length);
            string all = ""; var b = new byte[4096]; int n;
            while (!all.Contains("\r\n\r\n") && (n = s.Read(b, 0, b.Length)) > 0) all += Encoding.UTF8.GetString(b, 0, n);
            return all;
        }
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
            new HubServer(s, new GameLink(s, Path.Combine(dir, "history")), P, net, dir);
            Http("GET", lan + "/", null, null, out st);
            Check("closed to the network until a device is added", st == 0);
            Check("the place guide is served", Http("GET", pc + "/guide.json", null, null, out st).Contains("\"RR_MIC_LEO\"") && st == 200);
            Check("planet maps are served, and nothing beside them", Http("GET", pc + "/planets/index.json", null, null, out st).Contains("Stanton2b") && st == 200 && Http("GET", pc + "/planets/Stanton2b.webp", null, null, out st).Length > 1000 && Http("GET", pc + "/planets/../settings.json", null, null, out st).IndexOf("passphrase") < 0 && st != 200);
            Check("lettering is served", Http("GET", pc + "/fonts/vt323-400.woff2", null, null, out st).StartsWith("wOF2", StringComparison.Ordinal) && st == 200);
            Check("and its license", Http("GET", pc + "/fonts/OFL.txt", null, null, out st).Contains("SIL OPEN FONT LICENSE") && st == 200);
            Check("warnings are served", Http("GET", pc + "/warnings.js", null, null, out st).Contains("'Missile warning'") && st == 200);
            Check("ship outlines are served", Http("GET", pc + "/ships.js", null, null, out st).Contains("anvl_hornet_f7c_mk2") && st == 200);
            Check("power figures are served", Http("GET", pc + "/power.js", null, null, out st).Contains("anvl_hornet_f7c_mk2") && st == 200);
            Check("the page editor is served", Http("GET", pc + "/custom.js", null, null, out st).Contains("const custom") && st == 200);
            Check("mining rocks are served", Http("GET", pc + "/mining.js", null, null, out st).Contains("Quantainium") && st == 200);

            Check("the demo's trips never reach the real history", !Directory.Exists(Path.Combine(dir, "history")));
            string body0 = Http("GET", pc + "/api/me", null, null, out st);
            Check("a panel window has an address of its own for its streams", Side.Open(P, 1) && Aside("127.0.1.1", P, "/events", pc).Contains("Access-Control-Allow-Origin: " + pc + "\r\n"));
            Check("which answers nobody else, and nothing else", Aside("127.0.1.1", P, "/events", "http://evil.example").StartsWith("HTTP/1.1 403") && Aside("127.0.1.1", P, "/events", "").StartsWith("HTTP/1.1 403") && Aside("127.0.1.1", P, "/api/settings", pc).StartsWith("HTTP/1.1 403"));
            Check("the hub tells its version", body0.Contains("\"version\":\"" + Updater.Now + "\"") && body0.Contains("\"playing\":false"));
            string code = NewCode(P);
            var cs = CompanionSettings.Load(Path.Combine(dir, "companion.json"));
            var link = new HubLink(cs, net, P);
            var found = link.Search();
            Check("panel frame settles", Panel.Settle(0, 43) == 43 && Panel.Settle(43, 45) == 45 && Panel.Settle(45, 43) == 45 && Panel.Settle(45, 0) == 0);
            Check("companion finds the hub", found.Count == 1 && found[0].Host == "127.0.0.2" && found[0].Port == P);
            Check("wrong code is refused", Refuses(delegate { link.Pair("127.0.0.2", P, "AAAA-AAAA"); }, "wrong"));
            link.Pair("127.0.0.2", P, code.ToLowerInvariant());
            Check("nobody hears about the game before asking the hub", link.Playing && link.HubVersion == "");
            Check("companion pairs", cs.Paired && link.Check() == "ok");
            Check("and hears which version to go to, and that no game is on", link.HubVersion == Updater.Now && !link.Playing);
            Check("an unpaired browser doesn't", !Http("GET", lan + "/api/me", null, null, out st).Contains("version") && st == 200);
            Check("a code works once", Refuses(delegate { link.Pair("127.0.0.2", P, code); }, "wrong"));

            Lan.Listen(IPAddress.Loopback, Q, true, link.Serve); Side.Serves(Q, link.Serve);
            string via = "http://127.0.0.1:" + Q, body = "";
            for (int i = 0; i < 40 && !body.Contains("v_lights_off"); i++) { Thread.Sleep(100); body = Http("GET", via + "/api/actions", null, null, out st); }
            Check("actions arrive through the companion", body.Contains("v_lights_off"));
            Check("a tap reaches the game", Http("POST", via + "/api/action", "{\"name\":\"v_lights_off\"}", null, out st).Contains("\"ok\":true"));
            Check("other websites can't press buttons", Http("POST", via + "/api/action", "{\"name\":\"v_lights_on\"}", null, out st, false) != null && st == 403);
            Http("GET", via + "/api/settings", null, null, out st);
            Check("hub settings stay on the PC", st == 404);
            Check("a companion's windows have addresses of their own too", Side.Open(Q, 2) && Aside("127.0.1.2", Q, "/events", via).StartsWith("HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: " + via + "\r\n") && Aside("127.0.1.2", Q, "/events", pc).StartsWith("HTTP/1.1 403"));

            Check("trips arrive through the companion", Http("GET", via + "/api/history", null, null, out st).Contains("\"jobs\"") && Http("GET", via + "/api/history/demo0", null, null, out st).Contains("\"entries\"") && st == 200);
            Http("POST", via + "/api/forget", "{\"all\":true}", null, out st);
            Check("only the gaming PC can delete them", st == 404 && Http("POST", pc + "/api/forget", "{\"id\":\"demo0\"}", null, out st).Contains("demo1") && st == 200 && Http("GET", pc + "/api/history/demo0", null, null, out st) == "" && st == 404);
            Http("GET", lan + "/api/history", null, null, out st);
            Check("an unpaired browser gets no history", st == 401);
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

            // The player's own pages, made on any device and shown on all of them.
            string mine = "{\"id\":\"OWN123456\",\"name\":\" Land\\ning \",\"tag\":\"LAND\",\"cols\":4,\"items\":[{\"id\":\"speed\",\"x\":3,\"y\":0,\"w\":2,\"h\":1,\"label\":\"<b>\"},{\"id\":\"key:v_lights_on\",\"x\":-5,\"y\":1,\"w\":99,\"h\":99},{\"id\":\"<script>\"},5]}";
            Http("POST", lan + "/api/page", mine, null, out st); bool shut = st == 401; Http("GET", lan + "/api/pages", null, null, out st);
            Check("an unpaired browser can't see or change pages", shut && st == 401 && s.OwnPages.Count == 0);
            Http("POST", via + "/api/page", mine, null, out st); string pages = Http("GET", lan + "/api/pages", null, cookie, out st);
            Check("a page made on one device reaches the others", st == 200 && pages.Contains("\"name\":\"Landing\"") && FirstEvent(via, null).Contains("\"own_pages\":" + s.OwnVersion));
            var kept = (List<object>)s.OwnPages[0]["items"]; Map first = (Map)kept[0], second = (Map)kept[1];
            Check("only what fits the grid is kept", kept.Count == 2 && (int)first["x"] == 2 && (int)first["w"] == 2 && (int)second["x"] == 0 && (int)second["w"] == 4 && (int)second["h"] == 8 && !second.ContainsKey("label"));
            Check("a page needs an id of its own", Http("POST", pc + "/api/page", "{\"id\":\"FLT\",\"name\":\"x\"}", null, out st).Contains("error") && s.OwnPages.Count == 1);
            int before = s.OwnVersion; Http("POST", lan + "/api/page", mine.Replace("LAND", "PADS"), cookie, out st);
            Check("sending it again replaces it", s.OwnPages.Count == 1 && (string)s.OwnPages[0]["tag"] == "PADS" && s.OwnVersion > before);
            Http("POST", via + "/api/view", "{\"version\":0,\"screens\":1,\"pages\":[\"OWN123456\",\"own1\",\"OWN1234567\"]}", null, out st);
            Check("a device can show one", ((List<object>)pad.View["pages"]).Count == 1 && (string)((List<object>)pad.View["pages"])[0] == "OWN123456");
            var again = Settings.Load(Path.Combine(dir, "settings.json"));
            Check("own pages survive a restart", again.OwnPages.Count == 1 && again.OwnVersion == s.OwnVersion && ((List<object>)again.OwnPages[0]["items"]).Count == 2);
            for (int i = 0; i < 25; i++) body = Http("POST", pc + "/api/page", "{\"id\":\"OWN" + i + "\",\"name\":\"Page " + i + "\"}", null, out st);
            Check("there is a limit to them", s.OwnPages.Count == 20 && body.Contains("20 of your own pages"));
            Http("POST", via + "/api/page", "{\"id\":\"OWN123456\",\"remove\":true}", null, out st);
            Check("a page can be deleted", s.OwnPages.Count == 19 && !Http("GET", pc + "/api/pages", null, null, out st).Contains("OWN123456"));

            // What a ship has fitted, picked on any device and shown on all of them.
            string fitted = "{\"ship\":\"RSI_Zeus_CL\",\"fit\":{\"shields0\":\"SHLD_GODI_S02_FR76\",\"cooler1\":\"\",\"<b>\":\"x\",\"radar0\":\"<b>\",\"plant0\":7}}";
            Http("POST", lan + "/api/loadout", fitted, null, out st); shut = st == 401; Http("GET", lan + "/api/loadouts", null, null, out st);
            Check("an unpaired browser can't see or change loadouts", shut && st == 401 && s.Loadouts.Count == 0);
            Http("POST", via + "/api/loadout", fitted, null, out st); body = Http("GET", lan + "/api/loadouts", null, cookie, out st);
            Check("a part picked on one device reaches the others", st == 200 && body.Contains("\"shields0\":\"SHLD_GODI_S02_FR76\"") && FirstEvent(via, null).Contains("\"loadouts\":" + s.LoadoutVersion));
            Check("only slots and parts are kept", ((Map)s.Loadouts["RSI_Zeus_CL"]).Count == 2 && (string)((Map)s.Loadouts["RSI_Zeus_CL"])["cooler1"] == "");
            Http("POST", pc + "/api/loadout", "{\"ship\":\"<b>\",\"fit\":{}}", null, out st);
            Check("a loadout needs a ship", st == 404 && s.Loadouts.Count == 1);
            again = Settings.Load(Path.Combine(dir, "settings.json"));
            Check("loadouts survive a restart", again.LoadoutVersion == s.LoadoutVersion && ((Map)again.Loadouts["RSI_Zeus_CL"]).Count == 2);
            before = s.LoadoutVersion; Http("POST", lan + "/api/loadout", "{\"ship\":\"RSI_Zeus_CL\",\"fit\":{}}", cookie, out st);
            Check("back to stock forgets the ship", st == 200 && s.Loadouts.Count == 0 && s.LoadoutVersion > before);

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