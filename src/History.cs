// The trip history: time played, money, ships and places, worked out from the telemetry. Each trip is one small file in the
// history folder beside the hub. It stays on this PC; only paired devices can look at it.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

using Map = System.Collections.Generic.Dictionary<string, object>;

// One line of the log. Kinds: money, ship, place, jump, crime, death.
class Entry
{
    public int N; public long At, Amount; public string Kind, Text = "", Place = "";
    public bool Skip; // the player left this payment out of the profit

    public Map Data()
    {
        var m = new Map { { "n", N }, { "at", At }, { "kind", Kind } };
        if (Text != "") m["text"] = Text;
        if (Place != "") m["place"] = Place;
        if (Kind == "money" || Kind == "crime") m["amount"] = Amount;
        if (Skip) m["skip"] = true;
        return m;
    }
}

class Trip
{
    public string Id; public long Start, End; public double Seconds, Far, Top; public int Jumps, Deaths;
    public int Version; // changes with the entries, so a page knows when to fetch them again
    public readonly Dictionary<string, double> Ships = new Dictionary<string, double>(); // seconds in each
    public readonly List<Entry> Entries = new List<Entry>();
    const int Most = 400; // other entries make room beyond this, payments never do

    public Entry Add(string kind, DateTime now, string text)
    {
        if (Entries.Count >= Most) { int i = Entries.FindIndex(delegate(Entry x) { return x.Kind != "money"; }); if (i >= 0) Entries.RemoveAt(i); }
        var e = new Entry { N = Entries.Count == 0 ? 1 : Entries[Entries.Count - 1].N + 1, At = Journal.Unix(now), Kind = kind, Text = text ?? "" };
        Entries.Add(e); Version++;
        return e;
    }

    public bool Paid { get { return Entries.Exists(delegate(Entry e) { return e.Kind == "money"; }); } }

    // Everything but the entries, with what the money entries add up to.
    public Map Summary()
    {
        long earned = 0, spent = 0; var jobs = new Dictionary<string, long[]>();
        foreach (var e in Entries)
        {
            if (e.Kind != "money" || e.Skip) continue;
            if (e.Amount > 0) earned += e.Amount; else spent -= e.Amount;
            if (e.Amount <= 0 || e.Text == "") continue;
            if (!jobs.ContainsKey(e.Text)) jobs[e.Text] = new long[2];
            jobs[e.Text][0]++; jobs[e.Text][1] += e.Amount;
        }
        var ships = new Map(); foreach (var s in Ships) ships[s.Key] = Math.Round(s.Value);
        return new Map { { "id", Id }, { "version", Version }, { "start", Start }, { "end", End }, { "seconds", Math.Round(Seconds) }, { "earned", earned }, { "spent", spent },
            { "far", Math.Round(Far) }, { "top", Math.Round(Top) }, { "jumps", Jumps }, { "deaths", Deaths }, { "ships", ships }, { "jobs", jobs } };
    }

    public Map Data()
    {
        var m = Summary(); var l = new List<object>();
        foreach (var e in Entries) l.Add(e.Data());
        m["entries"] = l;
        return m;
    }

    static double Number(Map m, string key) { object v; return m.TryGetValue(key, out v) && v != null && !(v is string) ? Convert.ToDouble(v, CultureInfo.InvariantCulture) : 0; }
    static string Words(Map m, string key) { object v; return m.TryGetValue(key, out v) && v is string ? (string)v : ""; }

    // Reads what Data wrote. shift moves all its times, for the pretend trips.
    public static Trip Read(string id, Map m, long shift)
    {
        var t = new Trip { Id = id, Start = (long)Number(m, "start") + shift, End = (long)Number(m, "end") + shift, Seconds = Number(m, "seconds"), Far = Number(m, "far"), Top = Number(m, "top"),
            Jumps = (int)Number(m, "jumps"), Deaths = (int)Number(m, "deaths"), Version = (int)Number(m, "version") };
        object v;
        if (m.TryGetValue("ships", out v) && v is Map) foreach (string name in ((Map)v).Keys) t.Ships[name] = Number((Map)v, name);
        if (m.TryGetValue("entries", out v) && v is ArrayList)
            foreach (object o in (ArrayList)v)
            {
                var e = (Map)o; object skip;
                t.Entries.Add(new Entry { N = (int)Number(e, "n"), At = (long)Number(e, "at") + shift, Kind = Words(e, "kind"), Text = Words(e, "text"), Place = Words(e, "place"),
                    Amount = (long)Number(e, "amount"), Skip = e.TryGetValue("skip", out skip) && skip is bool && (bool)skip });
            }
        if (t.Start <= 0 || t.End < t.Start) throw new IOException("bad trip");
        return t;
    }
}

// A reading that has to hold still for a moment before it counts. Loading and borders between places make values flicker.
class Steady
{
    public object Value; object next; DateTime since, first;

    // True once, when a new value has settled. One that never settles counts after 20 seconds.
    public bool Change(object now, DateTime at, double seconds)
    {
        if (now.Equals(Value)) { next = null; return false; }
        if (next == null) first = at;
        if (!now.Equals(next)) { next = now; since = at; }
        if ((at - since).TotalSeconds < seconds && (at - first).TotalSeconds < 20) return false;
        Value = now; next = null;
        return true;
    }

    public void Forget() { Value = next = null; }
}

class Journal
{
    const double Break = 1800; // seconds away from the game that end a trip
    const double Brief = 60;   // after a longer gap a different balance isn't counted: it may even be another game version's
    const double Near = 15;    // seconds between a payment and the end of the contract it probably belongs to
    static readonly DateTime Epoch = new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    readonly object gate = new object(), writing = new object();
    readonly string folder; // null keeps everything in memory
    readonly Func<bool> keep;
    readonly List<Trip> past = new List<Trip>(); // newest first
    Trip trip; int version; bool failed, dirty; DateTime saved = DateTime.MinValue;

    public Journal(string folder, Func<bool> keep, DateTime now)
    {
        this.folder = folder; this.keep = keep;
        if (folder == null || !Directory.Exists(folder)) return;
        foreach (string file in Directory.GetFiles(folder, "*.json"))
            try { past.Add(Trip.Read(Path.GetFileNameWithoutExtension(file), new JavaScriptSerializer { MaxJsonLength = 1 << 24 }.Deserialize<Map>(File.ReadAllText(file)), 0)); }
            catch (Exception) { } // a damaged file stays where it is and is left out
        Sort();
        // The hub was restarted in the middle of a trip.
        if (past.Count > 0 && Unix(now) - past[0].End <= Break) { trip = past[0]; past.RemoveAt(0); }
    }

    // Made-up trips for the demo. Their times count from last midnight, and those of the one under way from now.
    public static Journal Pretend(DateTime now)
    {
        var j = new Journal(null, delegate { return false; }, now); long midnight = Unix(now.ToLocalTime().Date.ToUniversalTime());
        using (var r = Assembly.GetExecutingAssembly().GetManifestResourceStream("demo-trips.json"))
        {
            if (r == null) return j;
            foreach (object o in new JavaScriptSerializer().Deserialize<ArrayList>(new StreamReader(r, Encoding.UTF8).ReadToEnd()))
                if (((Map)o).ContainsKey("live")) j.trip = Trip.Read("live", (Map)o, Unix(now)); else j.past.Add(Trip.Read("demo" + j.past.Count, (Map)o, midnight));
        }
        j.Sort();
        return j;
    }

    public static long Unix(DateTime t) { return (long)(t - Epoch).TotalSeconds; }
    void Sort() { past.Sort(delegate(Trip a, Trip b) { return b.Start.CompareTo(a.Start); }); }

    // Saves now and then. Run once by the hub.
    public void Watch()
    {
        var t = new Thread(delegate() { while (true) { Thread.Sleep(5000); Tick(DateTime.UtcNow); } });
        t.IsBackground = true; t.Start();
    }

    public void Tick(DateTime now)
    {
        lock (gate)
        {
            if (trip != null && Unix(now) - trip.End > Break) Close();
            if (!dirty || (now - saved).TotalSeconds < 30) return;
        }
        Save(now);
    }

    public void Save(DateTime now)
    {
        lock (writing)
        {
            Trip t; Map data;
            lock (gate) { saved = now; dirty = false; t = trip; if (t == null) return; data = t.Data(); }
            if (keep()) Write(t.Id, data); else Erase(t.Id);
        }
    }

    void Write(string id, Map data)
    {
        if (folder == null) return;
        try { Directory.CreateDirectory(folder); Store.Save(Path.Combine(folder, id + ".json"), data); failed = false; }
        catch (IOException) { failed = true; } catch (UnauthorizedAccessException) { failed = true; }
    }

    void Erase(string id)
    {
        if (folder == null) return;
        try { File.Delete(Path.Combine(folder, id + ".json")); }
        catch (IOException) { failed = true; } catch (UnauthorizedAccessException) { failed = true; }
    }

    // Ends the trip. One that never got going isn't worth a line. Call with the gate locked.
    void Close()
    {
        Trip t = trip; trip = null; version++;
        if (folder != null && !keep() || t.Seconds < 60 && !t.Paid) { Erase(t.Id); return; }
        past.Insert(0, t); Write(t.Id, t.Data());
    }

    /* ---------- what the game sends ---------- */
    readonly Steady ship = new Steady(), place = new Steady(), money = new Steady(), crime = new Steady();
    DateTime last = DateTime.MinValue, craftAt = DateTime.MinValue, contractAt, endedAt, paidAt;
    Map craft; string here = "", target = "", contract = "", ended = ""; Entry paid; bool traveling; long sequence = -1;

    static Map Part(Map m, string key) { object v; return m != null && m.TryGetValue(key, out v) ? v as Map : null; }
    static long Whole(Map m, string key) { object v; return m != null && m.TryGetValue(key, out v) && v is long ? (long)v : 0; }
    static double Real(Map m, string key) { object v; return m != null && m.TryGetValue(key, out v) && v is double ? (double)v : 0; }
    static string Words(Map m, string key) { object v; return m != null && m.TryGetValue(key, out v) && v is string ? (string)v : ""; }

    // Every frame as it arrives.
    public void Frame(Map f, DateTime now)
    {
        lock (gate)
        {
            Map game = Part(f, "game"), who = Part(Part(f, "actor"), "state"); long state = Whole(game, "state");
            // Menus and loading screens don't count, and neither does Arena Commander, whose modes start with EA_.
            if (who == null || state == 1 || state == 2 || Words(game, "game_mode").StartsWith("EA_", StringComparison.Ordinal)) return;

            double gap = last == DateTime.MinValue ? double.MaxValue : Math.Max(0, (now - last).TotalSeconds); last = now;
            if (trip != null && Unix(now) - trip.End > Break) Close();
            if (trip == null) Begin(now);
            if (gap > Brief) { money.Forget(); crime.Forget(); contract = ended = ""; paid = null; traveling = false; craft = null; }
            double dt = gap > 2 ? 0 : gap;
            trip.Seconds += dt; trip.End = Math.Max(trip.End, Unix(now)); dirty = true;

            Fly(Part(Part(f, "vehicle"), "state"), dt, now);
            Visit(who, now);
            Contract(Part(who, "tracked_contract"), now);
            Pay(Whole(who, "uec_balance"), now);
            object level = Whole(who, "crime_stat"), before = crime.Value;
            if (crime.Change(level, now, 3) && before != null) trip.Add("crime", now, "").Amount = (long)level;

            // A repeated number means the same frame was sent again.
            long number = Whole(Part(f, "header"), "sequence"); object list;
            if (number != sequence && Part(f, "events") != null && Part(f, "events").TryGetValue("events", out list))
                foreach (Map e in (List<object>)list) if (Whole(e, "type") == 2) { trip.Deaths++; trip.Add("death", now, "").Place = here; }
            sequence = number;
        }
    }

    void Begin(DateTime now)
    {
        string id = now.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture);
        while (past.Exists(delegate(Trip t) { return t.Id == id; })) id += "b";
        trip = new Trip { Id = id, Start = Unix(now), End = Unix(now) };
        ship.Forget(); place.Forget(); money.Forget(); crime.Forget();
    }

    string Latest(string kind) { Entry e = trip.Entries.FindLast(delegate(Entry x) { return x.Kind == kind; }); return e == null ? "" : e.Text; }

    void Fly(Map v, double dt, DateTime now)
    {
        if (v != null) { craft = v; craftAt = now; }
        else if (craft != null && (now - craftAt).TotalSeconds > 1) craft = null;
        if (craft == null) return; // a jump goes on while the pilot walks around, so it isn't over yet
        double speed = Real(Part(Part(craft, "flight"), "instruments"), "speed"); Map q = Part(craft, "quantum_travel"); long state = Whole(q, "state"); string name = Words(craft, "name");
        trip.Far += speed * dt;
        // The drive also reports huge speeds just after a jump.
        if (state != 4 && state != 5 && speed < 5000) trip.Top = Math.Max(trip.Top, speed);
        if (name != "")
        {
            double had; trip.Ships.TryGetValue(name, out had); trip.Ships[name] = had + dt;
            if (ship.Change(name, now, 2) && Latest("ship") != name) trip.Add("ship", now, name);
        }
        string to = Words(Part(q, "destination"), "display_name"); if (to != "") target = to;
        if (state == 4 && !traveling) { trip.Jumps++; trip.Add("jump", now, target); }
        traveling = state == 4; if (state != 3 && state != 4) target = "";
    }

    void Visit(Map who, DateTime now)
    {
        object list; Map l = Part(who, "location"); if (l == null || !l.TryGetValue("hierarchy", out list)) return;
        var names = new List<string>(); foreach (Map p in (List<object>)list) if (Words(p, "display_name") != "") names.Add(Words(p, "display_name"));
        if (names.Count == 0) return;
        string path = string.Join("\n", names.ToArray()) + "\n", before = place.Value as string;
        if (!place.Change(path, now, 2)) return;
        here = names[names.Count - 1];
        if (before != null && before.StartsWith(path, StringComparison.Ordinal)) return; // left a station for the space around it
        if (Latest("place") != here) trip.Add("place", now, here);
    }

    // Only the tracked contract is known, and only while it is on the HUD. Its details come once and are kept here.
    void Contract(Map t, DateTime now)
    {
        Map details = Part(t, "details"); string title = Words(details, "title");
        if (t != null) contractAt = now;
        bool over = contract != "" && (t == null ? (now - contractAt).TotalSeconds > 1 : title != "" && title != contract);
        if (over)
        {
            ended = contract; endedAt = now; contract = "";
            if (paid != null && paid.Text == "" && (now - paidAt).TotalSeconds < Near) { paid.Text = ended; ended = ""; trip.Version++; }
        }
        if (title != "") contract = title;
    }

    void Pay(long balance, DateTime now)
    {
        if (balance == 0) return; // also what a balance that hasn't loaded yet looks like
        object before = money.Value;
        if (!money.Change(balance, now, 1.5) || before == null) return;
        var e = trip.Add("money", now, ""); e.Amount = balance - (long)before; e.Place = here;
        if (e.Amount <= 0) return;
        if (ended != "" && (now - endedAt).TotalSeconds < Near) { e.Text = ended; ended = ""; }
        else { paid = e; paidAt = now; }
    }

    /* ---------- what the pages ask for ---------- */
    // Goes out with the live data: the trip so far, and a number that changes when a past trip does.
    public Map State()
    {
        lock (gate) return new Map { { "version", version }, { "count", past.Count }, { "saving", folder == null ? "demo" : !keep() ? "off" : failed ? "failed" : "on" }, { "now", trip == null ? null : trip.Summary() } };
    }

    public Map List()
    {
        lock (gate) { var l = new List<object>(); foreach (var t in past) l.Add(t.Summary()); return new Map { { "version", version }, { "trips", l } }; }
    }

    Trip Find(string id) { return trip != null && trip.Id == id ? trip : past.Find(delegate(Trip t) { return t.Id == id; }); }

    // One trip with its entries, or null.
    public Map Read(string id) { lock (gate) { Trip t = Find(id); return t == null ? null : t.Data(); } }

    // Leaves one payment out of the profit, or counts it again.
    public Map Count(string id, int n, bool counts)
    {
        Map data; bool old;
        lock (gate)
        {
            Trip t = Find(id); Entry e = t == null ? null : t.Entries.Find(delegate(Entry x) { return x.N == n && x.Kind == "money"; });
            if (e == null) return null;
            e.Skip = !counts; t.Version++; old = t != trip; if (old) version++; else dirty = true;
            data = t.Data();
        }
        if (old) lock (writing) Write(id, data);
        return data;
    }

    // Deletes one trip, or all of them when id is null. A trip under way starts again from nothing.
    public void Delete(string id)
    {
        lock (writing) lock (gate)
        {
            foreach (var t in past) if (id == null || t.Id == id) Erase(t.Id);
            past.RemoveAll(delegate(Trip t) { return id == null || t.Id == id; });
            if (trip != null && (id == null || trip.Id == id)) { Erase(trip.Id); trip = null; paid = null; }
            version++;
        }
    }
}
