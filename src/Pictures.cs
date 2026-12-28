// Flat maps of the planets that the player added from their own files. They stay in a folder beside the hub and go only to paired devices.
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

using Map = System.Collections.Generic.Dictionary<string, object>;

class Pictures
{
    public const int Largest = 16 << 20;
    readonly string dir; readonly HashSet<string> known = new HashSet<string>(StringComparer.Ordinal);
    readonly object gate = new object();
    public volatile int Version; // 0 when there are none; a change tells the pages to look again

    public Pictures(string folder, Atlas atlas)
    {
        dir = folder;
        foreach (var b in atlas.Bodies) { known.Add(b.Id); known.Add(b.Id + "-small"); }
        Count();
    }

    // How each picture lies on its body. The page works that out and only reads it back, so just numbers for known names are kept.
    string Layout { get { return Path.Combine(dir, "layout.json"); } }
    string FileOf(string name) { return Path.Combine(dir, name + ".img"); }
    void Count() { Version = Directory.Exists(dir) && Directory.GetFiles(dir, "*.img").Length > 0 ? Math.Max(Version + 1, (int)(DateTime.UtcNow - new DateTime(2026, 1, 1)).TotalSeconds) : 0; }

    static string Type(byte[] b)
    {
        if (b.Length > 12 && Encoding.ASCII.GetString(b, 0, 4) == "RIFF" && Encoding.ASCII.GetString(b, 8, 4) == "WEBP") return "image/webp";
        if (b.Length > 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF) return "image/jpeg";
        if (b.Length > 8 && b[0] == 0x89 && b[1] == 'P' && b[2] == 'N' && b[3] == 'G') return "image/png";
        return null;
    }

    // For the PC and every paired device.
    public bool Read(Request r)
    {
        if (r.Route == "GET /api/pictures")
        {
            var layout = new Store(Layout); var m = new Map();
            foreach (string name in known) if (File.Exists(FileOf(name))) m[name] = layout.Get<object>(name, new Map());
            Web.ReplyJson(r.Out, m); return true;
        }
        if (!r.Route.StartsWith("GET /api/picture/", StringComparison.Ordinal)) return false;
        string want = r.Path.Substring(13); byte[] b = known.Contains(want) && File.Exists(FileOf(want)) ? File.ReadAllBytes(FileOf(want)) : new byte[0]; string type = Type(b);
        if (type == null) Web.Refuse(r.Out, "404 Not Found", ""); else Web.Reply(r.Out, "200 OK", type, b, "Cache-Control: private, max-age=31536000, immutable\r\n");
        return true;
    }

    // Only for the page on this PC.
    public bool Write(Request r)
    {
        lock (gate)
        {
            if (r.Route.StartsWith("POST /api/picture/", StringComparison.Ordinal))
            {
                string name = r.Path.Substring(13);
                if (!known.Contains(name) || Type(r.Body) == null) { Web.Refuse(r.Out, "400 Bad Request", "Not a planet picture"); return true; }
                Directory.CreateDirectory(dir); File.WriteAllBytes(FileOf(name), r.Body);
            }
            else if (r.Route == "POST /api/pictures")
            {
                Map m = r.Json(), keep = new Map(); var old = new Store(Layout);
                foreach (string name in known)
                {
                    object v = m.ContainsKey(name) ? m[name] : old.Get<object>(name, null); if (!(v is Map)) continue;
                    var one = new Map(); foreach (string k in new[] { "shift", "lift" }) { object n; if (((Map)v).TryGetValue(k, out n) && (n is int || n is decimal || n is double)) one[k] = n; }
                    keep[name] = one;
                }
                Directory.CreateDirectory(dir); Store.Save(Layout, keep); Count();
            }
            else if (r.Route == "POST /api/nopictures")
            {
                foreach (string name in known) if (File.Exists(FileOf(name))) File.Delete(FileOf(name));
                if (File.Exists(Layout)) File.Delete(Layout);
                Count();
            }
            else return false;
        }
        Web.ReplyJson(r.Out, new Map()); return true;
    }
}
