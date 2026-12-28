// Where the player is, worked out from three sources: the telemetry's place names, speed and heading, the coordinates
// /showlocation copies, and (when turned on) the game's r_DisplayInfo text. Only a reading is ever called exact.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

using Map = System.Collections.Generic.Dictionary<string, object>;

struct Vec
{
    public readonly double X, Y, Z;
    public Vec(double x, double y, double z) { X = x; Y = y; Z = z; }
    public double Length { get { return Math.Sqrt(X * X + Y * Y + Z * Z); } }
    public static Vec operator +(Vec a, Vec b) { return new Vec(a.X + b.X, a.Y + b.Y, a.Z + b.Z); }
    public static Vec operator -(Vec a, Vec b) { return new Vec(a.X - b.X, a.Y - b.Y, a.Z - b.Z); }
    public static Vec operator *(Vec a, double k) { return new Vec(a.X * k, a.Y * k, a.Z * k); }
    public Vec Turn(double degrees)
    {
        double r = degrees * Math.PI / 180, c = Math.Cos(r), s = Math.Sin(r);
        return new Vec(X * c - Y * s, X * s + Y * c, Z);
    }
    public double[] List() { return new[] { Math.Round(X), Math.Round(Y), Math.Round(Z) }; }
}

class Body
{
    public string Id, Name, Kind, System; public Vec Pos; public double Radius, Grid, SpinHours; public double? Offset;
    public double? Correction; // from a screen that showed both frames at once
    static readonly DateTime Epoch = new DateTime(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    public bool Turns { get { return SpinHours > 0; } }
    public double? Angle(DateTime at)
    {
        if (!Turns || Offset == null) return null;
        double turns = (at - Epoch).TotalHours / SpinHours;
        return Offset.Value + (Correction ?? 0) + (turns - Math.Floor(turns)) * 360;
    }
    public Vec? ToLocal(Vec system, DateTime at) { double? a = Angle(at); return a == null ? (Vec?)null : (system - Pos).Turn(-a.Value); }
    public Vec? ToSystem(Vec local, DateTime at) { double? a = Angle(at); return a == null ? (Vec?)null : Pos + local.Turn(a.Value); }
}

class Place { public string Id, Name, Kind, System; public Body Body; public Vec Pos; } // Pos turns with Body when there is one

class Atlas
{
    public readonly List<Body> Bodies = new List<Body>();
    public readonly List<Place> Places = new List<Place>();
    // By system and id, and by system and name. A name many places share, such as "Rock cave", says nothing about where it is, so it finds null.
    readonly Dictionary<string, Place> ids = new Dictionary<string, Place>(StringComparer.OrdinalIgnoreCase), names = new Dictionary<string, Place>();

    public static byte[] Raw()
    {
        using (var r = Assembly.GetExecutingAssembly().GetManifestResourceStream("map.json"))
        { var m = new MemoryStream(); if (r != null) r.CopyTo(m); return m.ToArray(); }
    }

    public Atlas()
    {
        var all = new JavaScriptSerializer().Deserialize<Map>(global::System.Text.Encoding.UTF8.GetString(Raw()));
        if (all == null) return;
        foreach (System.Collections.ArrayList b in (System.Collections.ArrayList)all["bodies"])
            Bodies.Add(new Body { Id = (string)b[0], Name = (string)b[1], Kind = (string)b[2], System = (string)b[3], Pos = Point(b, 5), Radius = N(b[8]), Grid = N(b[9]), SpinHours = N(b[10]), Offset = b[11] == null ? (double?)null : N(b[11]) });
        foreach (System.Collections.ArrayList p in (System.Collections.ArrayList)all["places"])
            Places.Add(new Place { Id = (string)p[0], Name = (string)p[1], Kind = (string)p[2], System = (string)p[3], Body = p[4] == null ? null : Find((string)p[4]), Pos = Point(p, 5) });
        foreach (var p in Places)
        {
            if (p.Id != "") ids[p.System + "|" + p.Id] = p;
            string n = p.System + "|" + Plain(p.Name); names[n] = names.ContainsKey(n) ? null : p;
        }
    }

    static double N(object o) { return Convert.ToDouble(o, CultureInfo.InvariantCulture); }
    static Vec Point(System.Collections.ArrayList l, int i) { return new Vec(N(l[i]), N(l[i + 1]), N(l[i + 2])); }
    static string Plain(string s) { return Regex.Replace((s ?? "").ToLowerInvariant(), "[^a-z0-9]", ""); }

    public Body Find(string id) { return Bodies.Find(delegate(Body b) { return b.Id.Equals(id, StringComparison.OrdinalIgnoreCase); }); }
    public Body FindBody(string system, string id, string name)
    {
        string n = Plain(name);
        return Bodies.Find(delegate(Body b) { return b.System == system && b.Kind != "star" && (b.Id.Equals(id, StringComparison.OrdinalIgnoreCase) || n != "" && Plain(b.Name) == n); });
    }
    public Place FindPlace(string system, string id, string name)
    {
        Place p;
        if (!string.IsNullOrEmpty(id) && ids.TryGetValue(system + "|" + id, out p)) return p;
        string n = Plain(name); return n != "" && names.TryGetValue(system + "|" + n, out p) ? p : null;
    }
    // The body whose turning zone holds a point.
    public Body Around(string system, Vec at)
    {
        Body best = null;
        foreach (var b in Bodies) if (b.System == system && b.Kind != "star" && (at - b.Pos).Length < b.Grid && (best == null || b.Grid < best.Grid)) best = b;
        return best;
    }

    // The exact text /showlocation copies, and nothing else.
    static readonly Regex Copied = new Regex(@"^\s*Coordinates:\s*x:\s*(-?\d+(?:\.\d+)?)\s+y:\s*(-?\d+(?:\.\d+)?)\s+z:\s*(-?\d+(?:\.\d+)?)\s*$");
    public static Vec? Coordinates(string text)
    {
        if (text == null || text.Length > 200) return null;
        var m = Copied.Match(text); if (!m.Success) return null;
        return new Vec(Readout.Number(m.Groups[1].Value), Readout.Number(m.Groups[2].Value), Readout.Number(m.Groups[3].Value));
    }
}

// The position lines of r_DisplayInfo, as text recognition gives them. Each line is in its own frame:
//   Zone: OOC_Stanton_2b_Daymar Pos: 12.3456km ...   turning with the planet or moon
//   Zone: Root Pos: -18930539.5400km ...             star centred
//   CamPos Planet Zone: 12345.678901 ...             turning with the planet or moon, metres
//   Planet: OOC Stanton 2b Daymar  (Load Complete)
class Readout
{
    public Body Body; public Vec? Local, System; public bool Agrees, Seen;

    public static double Number(string s) { return double.Parse(s, NumberStyles.Float, CultureInfo.InvariantCulture); }

    // Three numbers with their units. Text recognition loses points and adds spaces, so the known number of decimals puts them back.
    static Vec? Three(string text, int decimals)
    {
        text = Regex.Replace(text, "[eEoOøØQ]", "0"); text = Regex.Replace(text, @"[lI|!ł]", "1"); text = text.Replace('s', '5').Replace('S', '5').Replace('B', '8'); // a slashed zero often comes out as e or ø
        text = Regex.Replace(text.Replace(',', '.').Replace('\u2212', '-').Replace('\u2013', '-').Replace('\u2014', '-'), @"(?<=\d)\s*\.\s*(?=\d)", ".");
        text = Regex.Replace(text, @"-\s+(?=\d)", "-");
        var l = new List<double>();
        foreach (Match m in Regex.Matches(text, @"(-?\d+(?:\.\d+)?)\s*(km|m)?(?![\d.])", RegexOptions.IgnoreCase))
        {
            string n = m.Groups[1].Value; bool km = m.Groups[2].Value.ToLowerInvariant() == "km";
            int d = decimals > 0 ? decimals : km ? 4 : 2;
            double v = Number(n);
            if (n.IndexOf('.') < 0) { if (n.TrimStart('-').Length <= d) return null; v /= Math.Pow(10, d); }
            l.Add(km ? v * 1000 : v);
        }
        return l.Count == 3 ? new Vec(l[0], l[1], l[2]) : (Vec?)null;
    }

    public static Readout Parse(IEnumerable<string> lines, Atlas atlas, string system)
    {
        var r = new Readout(); Vec? cam = null, zone = null; Body zoneBody = null, planet = null;
        foreach (string raw in lines)
        {
            string line = raw.Trim(); Match m;
            if ((m = Regex.Match(line, @"p[l1i]anet\s*z[o0]ne\s*[:;.il1]?\s*(.*)$", RegexOptions.IgnoreCase)).Success) { r.Seen = true; cam = Three(m.Groups[1].Value, 6); }
            else if ((m = Regex.Match(line, @"z[o0]ne\s*[:;.]?\s*(.+?)\s*p[o0]s(?:e[.:]?\s|\s*[:;.•])?\s*(.*)$", RegexOptions.IgnoreCase)).Success)
            {
                r.Seen = true; string name = m.Groups[1].Value; var at = Three(m.Groups[2].Value, 0);
                if (Regex.IsMatch(name, @"^r[o0][o0]t$|s[o0][l1i]arsystem", RegexOptions.IgnoreCase)) r.System = at ?? r.System;
                else { var b = Name(name, atlas, system); if (b != null) { zoneBody = b; zone = at; } }
            }
            else if ((m = Regex.Match(line, @"^p[l1i]anet\s*[:;.]\s*([^(]+)", RegexOptions.IgnoreCase)).Success) { r.Seen = true; planet = Name(m.Groups[1].Value, atlas, system); }
        }
        r.Body = zoneBody ?? planet;
        if (r.Body == null || planet != null && zoneBody != null && planet != zoneBody) { r.Body = null; return r; }
        r.Local = cam ?? zone;
        r.Agrees = cam != null && zone != null && (cam.Value - zone.Value).Length < 20;
        if (cam != null && zone != null && !r.Agrees) r.Local = null; // one of them was misread
        if (r.Local != null && r.System != null)
        {
            // Both frames put the player at the same height and distance from the middle.
            Vec there = r.System.Value - r.Body.Pos, here = r.Local.Value;
            bool same = Math.Abs(there.Z - here.Z) < 50 && Math.Abs(there.Length - here.Length) < 50;
            r.Agrees |= same; if (!same) r.System = null;
        }
        if (r.Local != null && (r.Local.Value.Length < r.Body.Radius * .97 || r.Local.Value.Length > r.Body.Grid * 1.3)) r.Local = null;
        return r;
    }

    // "OOC_Stanton_2b_Daymar", "nyx1" and "OOC Pyro 5a" all name a body.
    static Body Name(string text, Atlas atlas, string system)
    {
        string t = Regex.Replace(text.ToLowerInvariant(), "[^a-z0-9]", "");
        Body best = null; int length = 0;
        foreach (var b in atlas.Bodies)
        {
            if (b.Kind == "star" || system != null && b.System != system) continue;
            string id = b.Id.ToLowerInvariant(), name = Regex.Replace(b.Name.ToLowerInvariant(), "[^a-z0-9]", "");
            bool byName = name.Length > 3 && t.EndsWith(name), byId = t == id || t == "ooc" + id;
            if (byName && name.Length + 100 > length) { best = b; length = name.Length + 100; }
            else if (byId && id.Length > length) { best = b; length = id.Length; }
        }
        return best;
    }
}

// Keeps the best known position. Between readings it moves the last one along by speed and heading, and says how far off that may be.
class Locator
{
    readonly Atlas atlas; readonly object gate = new object();
    string system, placeName, how = "", source; Body named, body; Place place; string placeKey = "";
    bool known; Vec at; // turning with body when there is one, else star centred
    double error; DateTime last, readAt; Vec? jumpFrom; string jumpSystem = "";
    Readout before; DateTime beforeAt; int same;

    public Locator(Atlas a) { atlas = a; }

    static object Get(object m, string key) { object v; return m is Map && ((Map)m).TryGetValue(key, out v) ? v : null; }
    static double? Num(object o) { return o == null || o is string ? (double?)null : Convert.ToDouble(o, CultureInfo.InvariantCulture); }

    Vec? InSystem(DateTime now) { return !known ? (Vec?)null : body == null ? at : body.ToSystem(at, now); }

    void Put(Vec systemPos, DateTime now)
    {
        var b = atlas.Around(system, systemPos); Vec? local = b == null ? null : b.ToLocal(systemPos, now);
        body = local == null ? null : b; at = local ?? systemPos; known = true;
    }

    // A /showlocation result. It doesn't name the star system, so the telemetry has to.
    public string Fix(Vec p, DateTime now)
    {
        lock (gate)
        {
            if (system == null) return "The game hasn't said which star system you're in yet";
            Put(p, now); how = "exact"; source = "command"; readAt = now;
            // How far each body has turned comes from a clock that can be a third of a degree out.
            error = body == null || body.Correction != null ? 10 : 10 + .006 * Math.Sqrt(at.X * at.X + at.Y * at.Y);
            return "";
        }
    }

    // One look at the screen. It counts once two lines agree, or three looks in a row do.
    public bool Seen(Readout r, DateTime now)
    {
        lock (gate)
        {
            if (r.Local == null) return false;
            double since = before == null ? 1e9 : (now - beforeAt).TotalSeconds;
            bool near = before != null && before.Body == r.Body && since < 15 && (before.Local.Value - r.Local.Value).Length < 2000 + 1500 * since;
            same = near ? same + 1 : 1; before = r; beforeAt = now;
            if (r.Agrees ? same < 2 : same < 3) return false;
            system = r.Body.System; body = r.Body; at = r.Local.Value; known = true; how = "exact"; source = "screen"; readAt = now; error = 10;
            if (r.System != null && body.Angle(now) != null)
            {
                Vec d = r.System.Value - body.Pos;
                double off = (Math.Atan2(d.Y, d.X) - Math.Atan2(at.Y, at.X)) * 180 / Math.PI - body.Angle(now).Value;
                off -= 360 * Math.Round(off / 360);
                if (Math.Abs(off) < 5) body.Correction = (body.Correction ?? 0) + off;
            }
            return true;
        }
    }

    public void Forget() { lock (gate) { system = null; known = false; named = body = null; place = null; placeKey = ""; jumpFrom = null; last = DateTime.MinValue; before = null; } }

    // Every telemetry frame with an actor in it.
    public void Frame(Map actor, Map vehicle, DateTime now)
    {
        lock (gate)
        {
            double dt = last == DateTime.MinValue ? 0 : Math.Max(0, Math.Min(5, (now - last).TotalSeconds)); last = now;
            object state = Get(actor, "state"), location = Get(state, "location");
            Body b = null; Place p = null; string sys = null, name = null, key = "";
            var levels = Get(location, "hierarchy") as System.Collections.IEnumerable;
            if (levels != null)
                foreach (object level in levels)
                {
                    string id = Convert.ToString(Get(level, "id")), n = Convert.ToString(Get(level, "display_name"));
                    if (sys == null) { foreach (string s in new[] { "Stanton", "Pyro", "Nyx" }) if (id.StartsWith(s, StringComparison.OrdinalIgnoreCase) || n.StartsWith(s, StringComparison.OrdinalIgnoreCase)) sys = s; if (sys == null) break; name = n; continue; }
                    name = n; b = atlas.FindBody(sys, id, n) ?? b; p = atlas.FindPlace(sys, id, n); key = id + "|" + n;
                }
            placeName = name;
            if (sys == null) return; // unknown for a moment, such as while loading
            if (sys != system) { system = sys; known = false; jumpFrom = null; placeKey = ""; }
            named = b; place = p;

            object flight = Get(vehicle, "flight"), dials = Get(flight, "instruments"), q = Get(vehicle, "quantum_travel"), dest = Get(q, "destination");
            double speed = Num(Get(dials, "speed")) ?? 0, left = Num(Get(q, "remaining_distance_m")) ?? -1;
            if (Num(Get(q, "state")) == 4 && left >= 0 && dest != null)
            {
                string id = Convert.ToString(Get(dest, "id")), n = Convert.ToString(Get(dest, "display_name")); Vec? end = Where(id, n, now);
                if (jumpFrom == null || jumpSystem != id + n) { jumpFrom = InSystem(now); jumpSystem = id + n; }
                if (end != null && jumpFrom != null)
                {
                    Vec way = jumpFrom.Value - end.Value; double length = way.Length;
                    if (length > 1) { body = null; at = end.Value + way * Math.Min(1, left / length); known = true; how = "jump"; error = 1e5 + .02 * Math.Min(left, Math.Abs(length - left)); }
                }
                else if (end != null && left < 1e6) { body = null; at = end.Value; known = true; how = "jump"; error = 1e6; }
                else known = false;
                return;
            }
            if (jumpFrom != null || how == "jump")
            {
                jumpFrom = null;
                if (known) { Put(InSystem(now) ?? at, now); how = "estimate"; error = Math.Max(error, 2e5); }
            }

            if (p != null)
            {
                Vec? spot = p.Body == null ? p.Pos : p.Body.ToSystem(p.Pos, now), here = InSystem(now);
                double gap = spot == null || here == null ? double.MaxValue : (spot.Value - here.Value).Length;
                bool arrived = key != placeKey;
                // Being told the name is worth more than an old estimate, and less than a reading.
                if (!known || gap > 60000 && how != "exact" || arrived && error > 5000 && how != "exact")
                {
                    body = p.Body; at = p.Pos; known = true; how = "place"; error = 5000; dt = 0;
                }
            }
            placeKey = key;

            if (known && dt > 0)
            {
                bool walking = vehicle == null; double moved = walking ? 0 : speed * dt;
                double? heading = Num(Get(dials, "heading"));
                if (moved > .5 * dt && speed < 5000)
                {
                    if (body != null && heading != null && at.Length > 1)
                    {
                        double up = Num(Get(dials, "vertical_speed_indicator")) ?? 0, flat = Math.Sqrt(Math.Max(0, speed * speed - up * up)) * dt, h = heading.Value * Math.PI / 180;
                        double r = at.Length, rho = Math.Max(1, Math.Sqrt(at.X * at.X + at.Y * at.Y));
                        Vec east = new Vec(-at.Y / rho, at.X / rho, 0), north = new Vec(-at.X * at.Z / (rho * r), -at.Y * at.Z / (rho * r), rho / r);
                        Vec next = at + east * (flat * Math.Sin(h)) + north * (flat * Math.Cos(h));
                        at = next * ((r + up * dt) / next.Length);
                        error += moved * .15; // the ship doesn't always fly where its nose points
                        if (at.Length > body.Grid) Put(body.ToSystem(at, now) ?? body.Pos, now);
                    }
                    else error += moved; // out in space the heading doesn't give a direction
                    if (how == "exact" || how == "place") how = "estimate";
                }
                else if (walking) { error += 3 * dt; if (how == "exact" && (now - readAt).TotalSeconds > 60) how = "estimate"; }
            }

            // Give up on an estimate the telemetry contradicts or that has drifted too far to mean anything.
            if (known && how != "exact")
            {
                Vec? here = InSystem(now);
                if (b != null && here != null && (here.Value - b.Pos).Length > b.Grid * 3 + error) known = false;
                if (body != null ? error > body.Radius : error > 1e9) known = false;
            }
        }
    }

    Vec? Where(string id, string name, DateTime now)
    {
        var p = atlas.FindPlace(system, id, name); if (p != null) return p.Body == null ? p.Pos : p.Body.ToSystem(p.Pos, now);
        var b = atlas.FindBody(system, id, name); return b == null ? (Vec?)null : b.Pos;
    }

    // In demo mode there is no game to ask.
    public void Pretend(DateTime now)
    {
        Vec? p = null;
        lock (gate) if (known) p = InSystem(now); else if (place != null) p = place.Body == null ? place.Pos : place.Body.ToSystem(place.Pos, now);
        if (p != null) Fix(p.Value, now);
    }

    public Map State(DateTime now)
    {
        lock (gate)
        {
            if (system == null) return null;
            var m = new Map { { "system", system }, { "place", placeName }, { "body", named == null ? body == null || !known ? null : body.Id : named.Id }, { "how", known ? how : "name" } };
            if (source != null) { m["read_by"] = source; m["read_age"] = Math.Round((now - readAt).TotalSeconds); }
            var turned = new Map(); // so the page can draw places that turn
            foreach (var b in atlas.Bodies) if (b.System == system) { double? a = b.Angle(now); if (a != null) turned[b.Id] = Math.Round(a.Value % 360, 2); }
            m["turned"] = turned;
            if (!known) return m;
            Vec? s = InSystem(now); if (s != null) m["at"] = s.Value.List();
            if (body != null)
            {
                m["body"] = body.Id; m["local"] = at.List();
                m["lat"] = Math.Round(Math.Asin(at.Z / at.Length) * 180 / Math.PI, 3); m["lon"] = Math.Round(Math.Atan2(at.Y, at.X) * 180 / Math.PI, 3); m["height"] = Math.Round(at.Length - body.Radius);
            }
            m["error"] = Math.Round(error);
            return m;
        }
    }
}
