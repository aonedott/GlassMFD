// Tests.exe update: the built programs find, install and undo new versions from a stand-in for GitHub on this PC.
// It opens windows and takes about four minutes, so test.cmd leaves it out; run tests\update.cmd. GitHub runs it on every push.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;

using Map = System.Collections.Generic.Dictionary<string, object>;

static class Updates
{
    const int G = 18990, H = 18991, C = 18992;
    const string Site = "http://127.0.0.1:18990/", Pc = "http://127.0.0.1:18991", Pad = "http://127.0.0.1:18992";
    static readonly object gate = new object();
    static string offer = "", folder = ""; static bool damaged; static int asked;

    // A release the way GitHub describes it.
    static Map Listing(string version, string from)
    {
        var list = new List<object>();
        foreach (string name in new[] { Updater.Hub, Updater.Companion })
        {
            byte[] b = File.ReadAllBytes(Path.Combine(from, name));
            list.Add(new Map { { "name", name }, { "state", "uploaded" }, { "size", b.Length }, { "digest", "sha256:" + Secret.Hash(b) }, { "browser_download_url", Site + name } });
        }
        return new Map { { "tag_name", "v" + version }, { "draft", false }, { "prerelease", false }, { "assets", list } };
    }

    static void Serve(TcpClient c)
    {
        var r = Request.Read(new BufferedStream(c.GetStream())); if (r == null) return;
        lock (gate)
        {
            asked++;
            if (r.Path == "/latest" || r.Path == "/tags/v" + offer) Web.ReplyJson(r.Out, Listing(offer, folder));
            else if (r.Path == "/" + Updater.Hub || r.Path == "/" + Updater.Companion)
            {
                byte[] b = File.ReadAllBytes(Path.Combine(folder, r.Path.Substring(1)));
                if (damaged) b[b.Length / 2] ^= 1;
                Web.Reply(r.Out, "200 OK", "application/octet-stream", b);
            }
            else Web.Refuse(r.Out, "404 Not Found", "");
        }
    }

    static Map Ask(string url, string body = null) { int st; string s = Tests.Http(body == null ? "GET" : "POST", url, body, null, out st); try { return new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<Map>(s) ?? new Map(); } catch (Exception) { return new Map(); } }
    static string Get(string url, string key) { object v; return Ask(url).TryGetValue(key, out v) ? v + "" : ""; }
    static bool Runs(string url, string version) { return Get(url + "/api/me", "version") == version && Get(url + "/api/me", "ready") == "True"; }
    static bool Says(string part) { return Get(Pc + "/api/settings", "update_text").Contains(part); }
    static bool Wait(int seconds, Func<bool> f) { for (var end = DateTime.UtcNow.AddSeconds(seconds); DateTime.UtcNow < end; Thread.Sleep(500)) if (f()) return true; return false; }
    static bool Shows(string title) { foreach (IntPtr h in Win.Browsers()) if (Win.Title(h).Contains(title)) return true; return false; }
    static int Running(string name) { var all = Process.GetProcessesByName(Path.GetFileNameWithoutExtension(name)); return all.Length == 1 ? all[0].Id : -all.Length; }
    static Process Open(string exe, string args) { return Process.Start(new ProcessStartInfo(exe, args) { UseShellExecute = false }); }

    // The real thing once: the newest release, read and downloaded the way the programs do it.
    static void Real(Action<string, bool> check)
    {
        Map m;
        try { m = new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<Map>(Encoding.UTF8.GetString(Updater.Fetch(Updater.Real + "latest", 1 << 20))); }
        catch (WebException e)
        {
            var a = e.Response as HttpWebResponse; // GitHub allows each address 60 questions an hour, and its test machines share theirs
            if (a != null && ((int)a.StatusCode == 403 || (int)a.StatusCode == 429)) { Console.WriteLine("skip  GitHub has had enough questions from this address"); return; }
            throw;
        }
        var r = Release.Read(m, Updater.Companion, Updater.RealHome);
        check("the newest release on GitHub can be read (" + (r == null ? "no" : r.Version + "") + ")", r != null);
        if (r == null) return;
        byte[] b = Updater.Fetch(r.Url, r.Size);
        check("and downloaded unchanged", b.Length == r.Size && Secret.Hash(b) == r.Hash);
    }

    public static void Run(Action<string, bool> check)
    {
        Real(check);
        string dir = Path.Combine(Path.GetTempPath(), "glasspit update " + Guid.NewGuid().ToString("N")), pc = Path.Combine(dir, "the pc"), pad = Path.Combine(dir, "the pad");
        string old = new Version(FileVersionInfo.GetVersionInfo(Updater.Hub).FileVersion).ToString(3), hub = Path.Combine(pc, Updater.Hub), companion = Path.Combine(pad, Updater.Companion);
        Directory.CreateDirectory(Path.Combine(pc, "history")); Directory.CreateDirectory(pad);
        File.Copy(Updater.Hub, hub); File.Copy(Updater.Companion, companion);
        File.WriteAllText(Path.Combine(pc, "settings.json"), "{\"demo\":true,\"lan\":true}");
        string trip = Path.Combine(pc, "history", "20250101-120000.json"); File.WriteAllText(trip, "{\"start\":1735732800,\"end\":1735736400}");
        Lan.Listen(IPAddress.Loopback, G, true, Serve);
        Process game = null;
        try
        {
            offer = "99.0.0"; folder = Path.Combine("tests", "new"); damaged = true;
            Open(hub, "--port=" + H + " --bind=127.0.0.2 \"--data=" + pc + "\\\\\" --update-from=" + Site);
            check("the old hub runs", Wait(40, delegate { return Runs(Pc, old); }));
            Ask(Pc + "/api/window", "{\"page\":\"WPN\"}");
            check("with a small window open", Wait(40, delegate { return Shows("Weapons - Glasspit"); }));
            Ask(Pc + "/api/update", "{}");
            check("a damaged download is thrown away", Wait(40, delegate { return Says("didn't work"); }) && !File.Exists(Path.Combine(pc, "update", Updater.Hub + ".new")) && Runs(Pc, old));
            damaged = false;

            object v; Ask(Pc + "/api/newcode", "{}").TryGetValue("code", out v); string code = v + "";
            Open(companion, "--local-port=" + C + " --ask=127.0.0.2:" + H + " --pair=127.0.0.2:" + H + "," + code + " --update-from=" + Site);
            check("a companion of the same version is paired", Wait(40, delegate { return Runs(Pad, old) && Get(Pad + "/api/me", "paired") == "True"; }));

            string pretend = Path.Combine(dir, "StarCitizen.exe"); File.Copy(System.Reflection.Assembly.GetExecutingAssembly().Location, pretend);
            game = Open(pretend, "game \"" + Path.Combine(dir, "focus.txt") + "\"");
            Wait(20, delegate { return Updater.GameRuns(); });
            int before = Running(hub); Ask(Pc + "/api/update", "{}");
            check("a new version is downloaded while the game runs", Wait(40, delegate { return Says("after you close Star Citizen"); }));
            Thread.Sleep(12000);
            check("but not installed", before > 0 && Running(hub) == before && Runs(Pc, old));
            string settings = File.ReadAllText(Path.Combine(pc, "settings.json"));
            game.Kill(); game.WaitForExit();
            check("it is installed once the game has closed", Wait(60, delegate { return Runs(Pc, "99.0.0"); }) && Running(hub) != before && FileVersionInfo.GetVersionInfo(hub).FileMajorPart == 99);
            check("the small window comes back with its page", Wait(40, delegate { return Shows("Weapons - Glasspit"); }));
            check("trips are left alone", File.ReadAllText(trip) == "{\"start\":1735732800,\"end\":1735736400}");
            check("devices stay paired", settings.Contains("\"kind\":\"companion\"") && Wait(30, delegate { return Get(Pad + "/api/me", "paired") == "True" && File.ReadAllText(Path.Combine(pc, "settings.json")).Contains("\"kind\":\"companion\""); }));
            check("the companion follows by itself", Wait(150, delegate { return Runs(Pad, "99.0.0"); }));
            check("and is still paired", Get(Pad + "/api/me", "paired") == "True");
            string plan = Path.Combine(pc, "update", "GlasspitHub.json"); // the guard writes how it went, then ends
            check("the guard is done", Wait(30, delegate { return File.ReadAllText(plan).Contains("\"failed\":false") && Process.GetProcessesByName("GlasspitHub.old").Length == 0 && Process.GetProcessesByName("GlasspitCompanion.old").Length == 0; }));

            lock (gate) { offer = "99.0.1"; folder = Path.Combine("tests", "broken"); }
            Ask(Pc + "/api/update", "{}");
            check("a version that doesn't come up is undone", Wait(150, delegate { return File.ReadAllText(plan).Contains("\"failed\":true") && Runs(Pc, "99.0.0"); }) && FileVersionInfo.GetVersionInfo(hub).FileBuildPart == 0);
            check("with the settings as they were", File.ReadAllText(Path.Combine(pc, "settings.json")).Contains("\"kind\":\"companion\"") && !File.Exists(Path.Combine(pc, "update", "settings.json.before")));
            check("and it says so", Wait(20, delegate { return Says("Version 99.0.1 didn't start properly"); }));
            Thread.Sleep(15000);
            check("it isn't tried again", Runs(Pc, "99.0.0") && Says("didn't start properly"));
            check("the companion stays with the hub's version", Runs(Pad, "99.0.0"));

            Ask(Pc + "/api/settings", "{\"update\":false}"); Thread.Sleep(6000); int count = asked; Thread.Sleep(12000);
            check("turned off, it asks GitHub nothing", asked == count && Get(Pc + "/api/settings", "update") == "False" && File.ReadAllText(Path.Combine(pc, "settings.json")).Contains("\"update\":false"));
        }
        finally
        {
            foreach (string name in new[] { "GlasspitHub.old", "GlasspitCompanion.old", "GlasspitHub", "GlasspitCompanion", "StarCitizen" })
                foreach (var p in Process.GetProcessesByName(name)) try { if (p.MainModule.FileName.StartsWith(dir, StringComparison.OrdinalIgnoreCase)) { p.Kill(); p.WaitForExit(5000); } } catch (Exception) { }
            Thread.Sleep(1000);
            try { Directory.Delete(dir, true); } catch (Exception) { }
        }
    }
}
