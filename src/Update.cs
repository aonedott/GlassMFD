// Keeps a program up to date with its releases on GitHub. Used by both the hub and the companion.
//
// The hub looks for the newest release. The companion only ever goes to the version its hub runs, so the two match.
// A download counts only if it has the size and SHA-256 that GitHub lists for that release, and says that it is this
// program in that version. It is never installed while Star Citizen runs. To install it, a copy of the old program, the
// guard, waits until this one has quit, puts the new file in its place, starts it and watches it come up. If it doesn't,
// the guard puts the old program and its settings file back and starts that again.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

using Map = System.Collections.Generic.Dictionary<string, object>;

// What GitHub says about one program in one release.
class Release
{
    public Version Version; public string Url, Hash; public int Size;
    const int Largest = 100 << 20;

    // "v1.2.3" or "1.2.3"; null for anything else.
    public static Version Number(string s)
    {
        var m = Regex.Match(s ?? "", @"^v?(\d{1,5})\.(\d{1,5})\.(\d{1,5})$");
        return m.Success ? new Version(int.Parse(m.Groups[1].Value), int.Parse(m.Groups[2].Value), int.Parse(m.Groups[3].Value)) : null;
    }

    // Null unless it is a finished release that holds both programs, because they work as a pair.
    public static Release Read(Map m, string program, string home)
    {
        object v; Release mine = null; int complete = 0;
        var version = Number(m.TryGetValue("tag_name", out v) ? v as string : null);
        if (version == null || Yes(m, "draft") || Yes(m, "prerelease") || !m.TryGetValue("assets", out v) || !(v is IEnumerable)) return null;
        foreach (object o in (IEnumerable)v)
        {
            var a = o as Map; if (a == null) continue;
            string name = Text(a, "name"), hash = Text(a, "digest"), url = Text(a, "browser_download_url"); object size; a.TryGetValue("size", out size);
            if (name != Updater.Hub && name != Updater.Companion) continue;
            if (Text(a, "state") != "uploaded" || !Regex.IsMatch(hash, "^sha256:[0-9a-f]{64}$") || !(size is int) || (int)size <= 0 || (int)size > Largest || !url.StartsWith(home, StringComparison.Ordinal)) return null;
            complete++;
            if (name == program) mine = new Release { Version = version, Url = url, Hash = hash.Substring(7), Size = (int)size };
        }
        return complete == 2 ? mine : null;
    }
    static string Text(Map m, string key) { object v; return m.TryGetValue(key, out v) ? v as string ?? "" : ""; }
    static bool Yes(Map m, string key) { object v; return m.TryGetValue(key, out v) && v is bool && (bool)v; }

    // Is this file the program this release has, whole and unchanged?
    public bool Matches(string file, string program)
    {
        if (!File.Exists(file) || new FileInfo(file).Length != Size || Secret.Hash(File.ReadAllBytes(file)) != Hash) return false;
        var about = FileVersionInfo.GetVersionInfo(file);
        return about.OriginalFilename == program && about.FileMajorPart == Version.Major && about.FileMinorPart == Version.Minor && about.FileBuildPart == Version.Build;
    }
}

class Updater
{
    public const string Hub = "GlasspitHub.exe", Companion = "GlasspitCompanion.exe"; // as they are called in a release
    public static readonly string Now = Assembly.GetExecutingAssembly().GetName().Version.ToString(3);
    public static readonly Version Current = new Version(Now);
    public static volatile bool Ready; // this program is up, windows included
    static long touched = DateTime.UtcNow.Ticks; // when someone last pressed something, in ticks
    public static void Touched() { Interlocked.Exchange(ref touched, DateTime.UtcNow.Ticks); }

    // What the program using this fills in.
    public string Program;
    public Func<bool> On = delegate { return true; };      // does the player want updates?
    public Func<string> Want = delegate { return null; };  // the version to go to: null for the newest, "" when that isn't known
    public Func<bool> Playing = delegate { return GameRuns(); };
    public Func<string> Windows = delegate { return ""; }; // the open panels, to be opened again
    public Action Quit = delegate { };
    public Action<string> Say = delegate { };              // the answer, when someone asked
    public string Keep = "", Args = ""; public int Port;   // the settings file, and how this program was started

    public const string Real = "https://api.github.com/repos/aonedott/GlassMFD/releases/", RealHome = "https://github.com/";
    string api = Real, home = RealHome;
    readonly string exe = Assembly.GetExecutingAssembly().Location, folder;
    readonly object gate = new object();
    readonly AutoResetEvent wake = new AutoResetEvent(false);
    Release ready; string note = "", wanted; Version failed; bool asked, busy;
    DateTime next = DateTime.MinValue;

    public Updater(string program, string[] args)
    {
        Program = program; folder = Path.Combine(Path.GetDirectoryName(exe), "update");
        // Tests bring their own releases, from this PC only.
        string from = Ui.Arg(args, "update-from");
        if (from != null && from.StartsWith("http://127.0.0.1:", StringComparison.Ordinal)) api = home = from;
        // The windows are listed afresh for each update.
        Args = Join(Array.FindAll(args, delegate(string a) { return a != "--updated" && !a.StartsWith("--windows=") && !a.StartsWith("--panel=") && !a.StartsWith("--pair="); }));
        var last = new Store(Plan(folder, program));
        if (last.Get("failed", false)) failed = Release.Number(last.Get("to", ""));
        if (failed != null && failed <= Current) failed = null;
        if (failed != null) note = Failure();
    }

    string Failure() { return "Version " + failed + " didn't start properly, so Glasspit went back to " + Now + ". It will try again with the next release."; }
    public bool Failed { get { return failed != null; } }
    public static bool GameRuns()
    {
        var all = Process.GetProcessesByName("StarCitizen"); foreach (var p in all) p.Dispose();
        return all.Length > 0;
    }

    public void Start() { var t = new Thread(Run) { IsBackground = true }; t.Start(); }

    // Someone wants it now. It still waits for the game to close.
    public void Ask() { lock (gate) { asked = true; busy = true; next = DateTime.MinValue; } wake.Set(); }

    // One or two sentences for the settings.
    public string Text
    {
        get
        {
            lock (gate)
            {
                if (busy) return "Looking for a new version.";
                if (ready != null && (asked || On())) return "Version " + ready.Version + " is downloaded. It will install " + (Playing() ? "after you close Star Citizen." : "in a moment, once nobody is using the panels.");
                return note;
            }
        }
    }

    void Run()
    {
        wake.WaitOne(8000); // let the program start in peace
        while (true)
        {
            try { Step(); } catch (Exception) { } // whatever it was, the next round tries again
            wake.WaitOne(5000);
        }
    }

    void Step()
    {
        bool now; string want = Want(); lock (gate) now = asked;
        if (!now && !On()) { lock (gate) { ready = null; wanted = null; next = DateTime.MinValue; note = ""; } return; }
        if (DateTime.UtcNow >= next || want != wanted)
        {
            wanted = want; string said; Release found = null; bool again = false;
            try { found = Look(want, now, out said); }
            catch (UnauthorizedAccessException) { said = "Glasspit can't update because it isn't allowed to write to its own folder. Move it somewhere like Documents."; }
            catch (WebException) { said = "Can't reach GitHub right now. Glasspit will try again later."; again = true; }
            catch (Exception) { said = "The download didn't work. Glasspit will try again later."; again = true; }
            lock (gate) { ready = found; note = said; busy = false; next = DateTime.UtcNow.AddMinutes(again ? 15 : 360); if (found == null) asked = false; }
            if (now) Say(Text);
        }
        if (ready == null || Playing()) return;
        if (!now && DateTime.UtcNow.Ticks - Interlocked.Read(ref touched) < TimeSpan.FromSeconds(60).Ticks) return;
        if (!ready.Matches(New, Program)) { lock (gate) { ready = null; next = DateTime.MinValue; } return; }
        try { Install(); }
        catch (Exception) { lock (gate) { ready = null; asked = false; note = "Couldn't install the new version. Glasspit will try again later."; next = DateTime.UtcNow.AddMinutes(15); } }
    }

    string New { get { return Path.Combine(folder, Program + ".new"); } }
    static string Plan(string folder, string program) { return Path.Combine(folder, Path.GetFileNameWithoutExtension(program) + ".json"); }
    static string Guarding(string folder, string program) { return Path.Combine(folder, Path.GetFileNameWithoutExtension(program) + ".old.exe"); }

    // Finds and downloads the version to go to. Null when there is nothing to install, and why.
    Release Look(string want, bool insist, out string said)
    {
        if (want == "") { said = "Updates together with the hub once it's connected."; return null; }
        var to = Release.Number(want);
        if (want != null && (to == null || to <= Current)) { said = to == Current ? "Same version as the hub." : "The hub runs an older version, " + want + ". Update it too."; return null; }
        var r = Release.Read(new JavaScriptSerializer().Deserialize<Map>(Encoding.UTF8.GetString(Fetch(api + (want == null ? "latest" : "tags/v" + to), 1 << 20))), Program, home);
        if (r == null || (to != null && r.Version != to)) { said = "The new version isn't complete on GitHub yet."; return null; }
        if (r.Version <= Current) { said = "This is the newest version."; return null; }
        if (r.Version == failed && !insist) { said = Failure(); return null; }
        said = "";
        if (r.Matches(New, Program)) return r;
        Directory.CreateDirectory(folder);
        string part = New + ".part";
        File.WriteAllBytes(part, Fetch(r.Url, r.Size));
        if (!r.Matches(part, Program)) { File.Delete(part); throw new IOException("not the file that the release lists"); }
        File.Delete(New); File.Move(part, New);
        return r;
    }

    // GitHub hears nothing but the address asked for and the word Glasspit.
    public static byte[] Fetch(string url, int most)
    {
        ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12; // the compiler in Windows would leave it at one GitHub refuses
        var q = (HttpWebRequest)WebRequest.Create(url);
        q.UserAgent = "Glasspit"; q.Timeout = q.ReadWriteTimeout = 20000;
        using (var a = q.GetResponse())
        {
            if (a.ResponseUri.Scheme != "https" && !a.ResponseUri.IsLoopback) throw new IOException("not encrypted");
            var m = new MemoryStream(); var b = new byte[65536]; int n;
            using (var s = a.GetResponseStream()) while ((n = s.Read(b, 0, b.Length)) > 0) { m.Write(b, 0, n); if (m.Length > most) throw new IOException("too long"); }
            return m.ToArray();
        }
    }

    void Install()
    {
        string guard = Guarding(folder, Program), windows = Windows();
        File.WriteAllBytes(guard, File.ReadAllBytes(exe)); // a plain copy would keep the mark of a downloaded file, and Windows would ask about it
        Store.Save(Plan(folder, Program), new Map { { "to", ready.Version.ToString() }, { "exe", exe }, { "process", Process.GetCurrentProcess().Id }, { "port", Port }, { "keep", Keep }, { "args", (Args + (windows == "" ? "" : " --windows=" + windows)).Trim() } });
        // Started by the shell, the guard inherits none of our connections, which would keep the port taken.
        using (Process.Start(new ProcessStartInfo(guard, "--guard") { UseShellExecute = true, WorkingDirectory = folder })) { }
        Quit();
        Thread.Sleep(10000); // normally the program has ended by now
        Environment.Exit(0);
    }

    // The old program's last job, done by its copy in the update folder.
    public static int Guard()
    {
        string me = Assembly.GetExecutingAssembly().Location, folder = Path.GetDirectoryName(me), program = Path.GetFileName(me).Replace(".old.exe", ".exe"), plan = Plan(folder, program);
        var p = new Store(plan); string exe = p.Get("exe", ""), to = p.Get("to", ""), keep = p.Get("keep", ""), args = p.Get("args", ""); int port = p.Get("port", 0);
        string fresh = Path.Combine(folder, program + ".new"), saved = Path.Combine(folder, Path.GetFileName(keep) + ".before");
        if (exe == "" || to == "") return 1;
        try { using (var old = Process.GetProcessById(p.Get("process", 0))) if (!old.WaitForExit(30000)) return 1; } catch (ArgumentException) { } // already gone
        if (keep != "" && File.Exists(keep)) File.Copy(keep, saved, true);
        bool good = false;
        if (Swap(fresh, exe))
        {
            using (var started = Run(exe, args))
            {
                good = started != null && ComesUp(started, port, to);
                if (!good && started != null) try { started.Kill(); started.WaitForExit(10000); } catch (Exception) { } // it may have ended by itself
            }
            if (!good)
            {
                File.WriteAllBytes(fresh, File.ReadAllBytes(me));
                Swap(fresh, exe);
                if (keep != "" && File.Exists(saved)) File.Copy(saved, keep, true);
            }
        }
        Store.Save(plan, new Map { { "to", to }, { "failed", !good } });
        if (File.Exists(saved)) File.Delete(saved);
        if (!good) using (Run(exe, args)) { }
        return 0;
    }

    // Virus scanners like to hold a new file for a moment.
    static bool Swap(string from, string to)
    {
        for (int i = 0; i < 40; i++) try { File.Replace(from, to, null); return true; } catch (Exception) { Thread.Sleep(500); }
        return false;
    }

    static Process Run(string exe, string args)
    {
        try { return Process.Start(new ProcessStartInfo(exe, (args + " --updated").Trim()) { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(exe) }); } catch (Exception) { return null; }
    }

    // It has to answer as the new version with its windows running, and still do so a few seconds later.
    static bool ComesUp(Process p, int port, string version)
    {
        int good = 0;
        for (var end = DateTime.UtcNow.AddSeconds(60); DateTime.UtcNow < end; Thread.Sleep(1000))
        {
            if (p.HasExited) return false;
            good = Answers(port, version) ? good + 1 : 0;
            if (good == 4) return true;
        }
        return false;
    }

    static bool Answers(int port, string version)
    {
        try
        {
            var q = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + port + "/api/me"); q.Proxy = null; q.Timeout = q.ReadWriteTimeout = 8000;
            using (var a = q.GetResponse()) using (var s = new StreamReader(a.GetResponseStream()))
            {
                var m = new JavaScriptSerializer().Deserialize<Map>(s.ReadToEnd());
                return m["version"] as string == version && (bool)m["ready"];
            }
        }
        catch (Exception) { return false; }
    }

    // After an update the old program's port can stay taken for a moment.
    public static void AwaitPort(int port)
    {
        for (int i = 0; i < 80; i++)
            try { var l = new TcpListener(IPAddress.Loopback, port) { ExclusiveAddressUse = true }; l.Start(); l.Stop(); return; } catch (SocketException) { Thread.Sleep(250); }
    }

    static string Join(string[] args)
    {
        var s = new StringBuilder();
        // A backslash before the closing quote would swallow it.
        foreach (string a in args) s.Append(s.Length > 0 ? " " : "").Append(a.IndexOf(' ') < 0 ? a : "\"" + a + (a.EndsWith("\\") ? "\\" : "") + "\"");
        return s.ToString();
    }
}
