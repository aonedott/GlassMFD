using System;
using System.Collections.Generic;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Threading;

using Map = System.Collections.Generic.Dictionary<string, object>;

// Keeps one connection to the game alive and holds the latest merged telemetry.
class GameLink
{
    const string Service = "/sc.game.telemetry.v1.GameTelemetryService/";

    // Never offered or forwarded: one stray tap would end the flight.
    static readonly HashSet<string> Blocked = new HashSet<string> { "v_self_destruct", "v_eject", "v_emergency_exit" };

    readonly Settings settings;
    readonly object gate = new object();
    readonly Map sections = new Map();
    readonly Dictionary<string, DateTime> seen = new Dictionary<string, DateTime>();
    readonly Dictionary<string, bool> actions = new Dictionary<string, bool>(); // name -> holdable
    List<object> actionList = new List<object>();
    Map contract; long contractRevision = -1;
    string status = "connecting", message = "";
    int actionsVersion;
    volatile int generation;
    volatile GrpcClient client;
    MockGame mock;
    static readonly Atlas atlas = new Atlas();
    readonly Locator locator = new Locator(atlas); Spotter spotter;
    readonly Journal journal; Journal pretend; // the demo has its own, so nothing made up gets into the real one

    public GameLink(Settings s, string history = null)
    {
        settings = s;
        journal = new Journal(history, delegate { return settings.History; }, DateTime.UtcNow);
        if (history != null) journal.Watch();
        var t = new Thread(Run); t.IsBackground = true; t.Start();
    }

    // Starts watching the clipboard and the screen, each only while its setting is on.
    public void Watch() { spotter = new Spotter(settings, locator, atlas, delegate { lock (gate) { var p = locator.State(DateTime.UtcNow); return p == null ? null : (string)p["system"]; } }); }

    public void Reconnect()
    {
        generation++;
        var c = client; if (c != null) c.Dispose();
    }

    Journal Demo() { lock (gate) return pretend ?? (pretend = Journal.Pretend(DateTime.UtcNow)); }
    public Journal Log { get { return settings.Demo ? Demo() : journal; } }
    // Is the game on, whether it lets us in or not?
    public bool Playing { get { return Updater.GameRuns() || (status == "live" && !settings.Demo); } }
    public void Quit() { journal.Save(DateTime.UtcNow); }

    void Set(string s, string m) { lock (gate) { status = s; message = m; } }

    void Run()
    {
        while (true)
        {
            int gen = generation;
            bool wait = false;
            try { wait = Session(gen); }
            catch (Exception e)
            {
                Set("offline", e is SocketException
                    ? "Can't reach the game. Start Star Citizen and set Game Telemetry to Yes."
                    : "Connection problem: " + e.Message);
            }
            lock (gate)
            {
                sections.Clear(); seen.Clear(); locator.Forget(); contract = null; contractRevision = -1;
                if (actions.Count > 0) { actions.Clear(); actionList = new List<object>(); actionsVersion++; }
            }
            // A rejected passphrase stays rejected, so hold still until the player changes something.
            for (int i = 0; gen == generation && (wait || i < 10); i++) Thread.Sleep(200);
        }
    }

    // Returns true when retrying is pointless until the settings change.
    bool Session(int gen)
    {
        bool demo; string pass; int port;
        lock (settings) { demo = settings.Demo; pass = settings.Passphrase; port = settings.GamePort; }
        if (demo)
        {
            if (mock == null) mock = new MockGame();
            pass = MockGame.Passphrase; port = mock.Port;
        }
        else
        {
            if (mock != null) { mock.Stop(); mock = null; }
            if (string.IsNullOrEmpty(pass)) { Set("setup", "Add the passphrase from the game to connect."); return true; }
        }

        // Stay on "offline" between retries so the screen does not flicker.
        lock (gate) if (status != "offline") { status = "connecting"; message = "Connecting to the game"; }
        using (var c = new GrpcClient("127.0.0.1", port, pass))
        {
            client = c;
            if (gen != generation) return false;
            var log = demo ? Demo() : journal;
            var stream = c.Start(Service + "TelemetryStream", new byte[0], delegate(byte[] raw) { OnFrame(raw, log); });
            DateTime nextList = DateTime.MinValue;
            while (!stream.Done.WaitOne(200) && gen == generation)
            {
                bool need;
                lock (gate) need = status == "live" && actions.Count == 0;
                if (need && DateTime.UtcNow >= nextList)
                {
                    LoadActions(c);
                    nextList = DateTime.UtcNow.AddSeconds(10);
                }
            }
            client = null;
            if (gen != generation) return false;
            if (stream.Status == 16)
            {
                Set("denied", "The game refused the passphrase. Copy it from the game's options again.");
                return true;
            }
            Set("offline", stream.Status == 14 ? "Lost the game. Reconnecting." : "The game ended the stream (" + stream.Status + "). " + stream.Message);
            return false;
        }
    }

    void LoadActions(GrpcClient c)
    {
        var r = c.Unary(Service + "ListTriggerableActions", new byte[0], 5000);
        if (r.Status != 0 || r.Last == null) return;
        var list = (List<object>)Schema.Decode("ActionList", r.Last)["actions"];
        lock (gate)
        {
            actions.Clear(); actionList = new List<object>();
            foreach (Map a in list)
            {
                string name = (string)a["action_name"];
                if (Blocked.Contains(name)) continue;
                actions[name] = (bool)a["holdable"];
                actionList.Add(a);
            }
            actionsVersion++;
        }
    }

    void OnFrame(byte[] raw, Journal log)
    {
        Map f = Schema.Decode("Frame", raw);
        log.Frame(f, DateTime.UtcNow);
        lock (gate)
        {
            status = "live"; message = "";
            object v, state0;
            if (f.TryGetValue("vehicle", out v) && ((Map)v).TryGetValue("state", out state0))
            {
                string now = Convert.ToString(((Map)state0)["class_name"]);
                if (now != ship) { ship = now; Moved("power_reset"); } // another ship starts from its own split
            }
            foreach (var kv in f) { sections[kv.Key] = kv.Value; seen[kv.Key] = DateTime.UtcNow; }

            object who, craft, craftState = null;
            if (f.TryGetValue("actor", out who))
            {
                if (f.TryGetValue("vehicle", out craft)) ((Map)craft).TryGetValue("state", out craftState);
                else if (sections.TryGetValue("vehicle", out craft) && (DateTime.UtcNow - seen["vehicle"]).TotalSeconds < 3) ((Map)craft).TryGetValue("state", out craftState);
                locator.Frame((Map)who, craftState as Map, DateTime.UtcNow);
            }

            // Contract details arrive once per revision; keep them for the frames that follow.
            object actor, state, tracked;
            if (!f.TryGetValue("actor", out actor) || !((Map)actor).TryGetValue("state", out state)) return;
            if (!((Map)state).TryGetValue("tracked_contract", out tracked)) return;
            var t = (Map)tracked; object details;
            if (t.TryGetValue("details", out details)) { contract = (Map)details; contractRevision = (long)t["revision"]; }
            else if (contract != null && contractRevision == (long)t["revision"]) t["details"] = contract;
        }
    }

    public Map Snapshot()
    {
        lock (gate)
        {
            var o = new Map();
            // A frame may carry only some sections, so each one expires on its own.
            foreach (var kv in sections)
                if ((DateTime.UtcNow - seen[kv.Key]).TotalSeconds < 3) o[kv.Key] = kv.Value;
            o["power_moves"] = new Map(moves);
            o["silenced"] = silenced;
            o["log"] = Log.State();
            Map position = status == "live" ? locator.State(DateTime.UtcNow) : null;
            if (position != null) { position["screen"] = spotter == null ? "off" : spotter.Screen; o["position"] = position; }
            o["link"] = new Map { { "status", status }, { "message", message }, { "demo", settings.Demo }, { "actions", actionsVersion } };
            return o;
        }
    }

    public Map Actions()
    {
        lock (gate)
        {
            var all = new List<object>(actionList);
            if (settings.PowerKeys || settings.Demo)
                foreach (string name in PowerKeys.Names) all.Add(new Map { { "action_name", name }, { "category", "power_priority" }, { "holdable", false } });
            if (settings.Locate || settings.Demo) all.Add(new Map { { "action_name", "show_location" }, { "category", "map" }, { "holdable", false } });
            all.Add(new Map { { "action_name", "silence_warnings" }, { "category", "warnings" }, { "holdable", false } });
            return new Map { { "version", actionsVersion }, { "actions", all } };
        }
    }

    // The game never sends its power split. This counts the moves made through the hub: { from, steps }, where from is
    // 1 after a hold to the maximum, -1 after a hold to the minimum and 0 after a reset.
    readonly Map moves = new Map(); string ship = "";
    void Moved(string name)
    {
        lock (gate)
        {
            if (name == "power_reset") { foreach (string s in new[] { "weapons", "engines", "shields" }) moves[s] = new[] { 0, 0 }; return; }
            string[] part = name.Split('_');
            object was; int[] m = moves.TryGetValue(part[1], out was) ? (int[])was : new[] { 0, 0 };
            int from = part[2] == "max" ? 1 : part[2] == "min" ? -1 : m[0];
            int steps = part[2] == "up" ? m[1] + 1 : part[2] == "down" ? m[1] - 1 : 0;
            if (from > 0) steps = Math.Min(steps, 0);
            if (from < 0) steps = Math.Max(steps, 0);
            moves[part[1]] = new[] { from, steps };
        }
    }

    // Goes up with each tap on a warning, so that every screen goes quiet, not only the one that was touched. Nothing is sent to the game.
    int silenced;

    // Makes every page fetch the action list again.
    public void Changed() { lock (gate) actionsVersion++; }

    static readonly string[] Results = {
        "The game gave no reason", "", "This game version doesn't have that action", "Not available right now",
        "Too fast, try again", "The game couldn't do that", "That action can't be held", "Blocked by the game for now" };

    public Map Trigger(string name, int holdMs)
    {
        if (Array.IndexOf(PowerKeys.Names, name) >= 0)
        {
            if (settings.Demo) { Moved(name); return Result(true, ""); }
            if (!settings.PowerKeys) return Result(false, "Turn on power priority keys in the hub's settings");
            string problem = PowerKeys.Press(name);
            if (problem == "") Moved(name);
            return Result(problem == "", problem);
        }
        if (name == "show_location")
        {
            if (settings.Demo) { locator.Pretend(DateTime.UtcNow); return Result(true, ""); }
            if (!settings.Locate) return Result(false, "Turn on the location button in the hub's settings");
            string problem = ChatCommand.ShowLocation();
            return Result(problem == "", problem);
        }
        if (name == "silence_warnings") { lock (gate) silenced++; return Result(true, ""); }
        bool known, holdable;
        lock (gate) known = actions.TryGetValue(name, out holdable);
        var c = client;
        if (c == null) return Result(false, "Not connected to the game");
        if (!known) return Result(false, "This action isn't available. Is Game Telemetry Actions set to Yes?");
        var req = new Map { { "action_name", name } };
        if (holdable && holdMs >= 300) req["hold_ms"] = Math.Min(holdMs, 10000);
        var r = c.Unary(Service + "TriggerGameAction", Schema.Encode("TriggerRequest", req), 4000);
        if (r.Status != 0 || r.Last == null) return Result(false, r.Message == "" ? "The game didn't answer" : r.Message);
        var a = Schema.Decode("TriggerResponse", r.Last);
        long s = (long)a["status"];
        string text = s >= 0 && s < Results.Length ? Results[s] : "Refused (" + s + ")";
        return Result(s == 1, text);
    }

    static Map Result(bool ok, string text) { return new Map { { "ok", ok }, { "text", text } }; }
}

// The API has no power assignment, so these press the game's own default keys: one short press or one hold per touch,
// only from this fixed list, and only while the game is the active window.
static class PowerKeys
{
    public static readonly string[] Names = {
        "power_weapons_up", "power_weapons_down", "power_weapons_max", "power_weapons_min",
        "power_engines_up", "power_engines_down", "power_engines_max", "power_engines_min",
        "power_shields_up", "power_shields_down", "power_shields_max", "power_shields_min", "power_reset" };
    public static string Game = "StarCitizen"; // the only program that ever gets a key press
    const int LeftAlt = 0x38, F5 = 0x3F, TapMs = 60, HoldMs = 800; // keyboard scan codes; F6, F7 and F8 follow F5
    static readonly object busy = new object();

    [StructLayout(LayoutKind.Sequential)] struct Input { public int type; public Body body; }
    [StructLayout(LayoutKind.Explicit)] struct Body { [FieldOffset(0)] public Mouse mouse; [FieldOffset(0)] public Key key; }
    [StructLayout(LayoutKind.Sequential)] struct Mouse { public int x, y, data, flags, time; public IntPtr extra; } // sets the size Windows expects
    [StructLayout(LayoutKind.Sequential)] struct Key { public ushort code, scan; public int flags, time; public IntPtr extra; }
    [DllImport("user32.dll")] static extern uint SendInput(uint n, Input[] list, int size);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr w, out int process);

    public static bool GameInFront()
    {
        int id; GetWindowThreadProcessId(GetForegroundWindow(), out id);
        try { using (var p = System.Diagnostics.Process.GetProcessById(id)) return p.ProcessName.Equals(Game, StringComparison.OrdinalIgnoreCase); }
        catch (Exception) { return false; }
    }

    public static bool Send(int scan, bool down)
    {
        var i = new Input { type = 1 };
        i.body.key = new Key { scan = (ushort)scan, flags = down ? 8 : 8 | 2 }; // 8: scan code, 2: key up
        return SendInput(1, new[] { i }, Marshal.SizeOf(typeof(Input))) == 1;
    }

    // Returns what went wrong, or "".
    public static string Press(string name)
    {
        string[] part = name.Split('_');
        int key = F5 + (part[1] == "weapons" ? 0 : part[1] == "engines" ? 1 : part[1] == "shields" ? 2 : 3);
        string how = part.Length > 2 ? part[2] : "up";
        bool alt = how == "down" || how == "min", hold = how == "max" || how == "min";
        if (!Monitor.TryEnter(busy)) return "Still pressing the last one";
        try
        {
            if (!GameInFront()) return "Click into the game first. Power keys only work while it is the active window.";
            bool ok = true;
            try
            {
                if (alt) { ok = Send(LeftAlt, true); Thread.Sleep(30); }
                ok &= Send(key, true);
                Thread.Sleep(hold ? HoldMs : TapMs);
            }
            finally { Send(key, false); if (alt) { Thread.Sleep(30); Send(LeftAlt, false); } }
            return ok ? "" : "Windows blocked the key press";
        }
        finally { Monitor.Exit(busy); }
    }
}

// A pretend game speaking the real protocol, used for demo mode. It is not a model of real ship behaviour.
class MockGame
{
    public const string Passphrase = "demo";
    public readonly int Port;
    readonly TcpListener listener;
    readonly object gate = new object();
    readonly DateTime start = DateTime.UtcNow;
    readonly Dictionary<string, bool> on = new Dictionary<string, bool>();
    readonly Dictionary<string, DateTime> moving = new Dictionary<string, DateTime>();
    double speed = 180, heading = 40, quantum = -1, arrived = double.MaxValue; long balance = 1284500; int mode = 2, operatorMode = 3, stop;
    static readonly string[][] Stops = { new[] { "microTech", "Port Tressler" }, new[] { "Hurston", "Everus Harbor" } }; // the demo flies back and forth
    DateTime last = DateTime.UtcNow;
    long sequence;

    // Switch name -> action stem and whether it starts on.
    static readonly string[] Switches = {
        "lights|v_lights|1", "power|v_power_set|1", "shields|v_power_set_shields|1", "thrusters|v_power_set_thrusters|1",
        "weapons|v_power_set_weapons|1", "decoupled|v_ifcs_vector_decoupling|0", "gsafe|v_ifcs_gsafe|1",
        "prox|v_ifcs_proximity_assist|1", "grav|v_ifcs_gravity_compensation|1", "wind|v_ifcs_wind_compensation|1",
        "stab|v_ifcs_stability|1", "limiter|v_ifcs_speed_limiter|0", "core|v_ifcs_core|1", "nv|v_light_amplification|0",
        "vtol|v_vtol|0", "stagger|v_weapon_staggered_fire|0",
        "command|v_ifcs_command|1", "hud|v_flight_advanced_hud|1", "lines|v_weapon_pip_prec_line|0", "fade|v_weapon_pip_fade|0", "large|v_weapon_ui_scale|0" };
    const string Extra = "v_lights,v_deploy_landing_system,v_retract_landing_system,v_master_mode_set_nav,v_master_mode_set_scm," +
        "v_weapon_gimbals_state_set_locked,v_weapon_gimbals_state_set_unlocked,v_ifcs_toggle_esp,v_toggle_qdrive_engagement," +
        "v_atc_request,v_flightready,v_starmap,mobiglas,v_target_hail,v_toggle_docking_request,v_ifcs_reset_gmeter_max," +
        "v_set_flight_mode,v_set_guns_mode,v_set_quantum_mode,v_set_scan_mode,v_set_mining_mode,v_set_salvage_mode," +
        "v_open_all_doors,v_close_all_doors,v_lock_all_doors,v_unlock_all_doors,toggle_flashlight,pc_pit_inventory,emote_wave,emote_salute," +
        "v_set_refuel_mode,v_operator_mode_cycle_back,v_operator_mode_cycle_forward,v_enter_remote_turret_1,v_atc_loading_area_request," +
        "v_inc_scan_focus_level,v_dec_scan_focus_level,v_weapon_pip_set_lag,v_weapon_pip_set_lead,v_weapon_pip_combination_type_toggle," +
        "v_toggle_mining_laser_type,v_mining_use_consumable1,v_mining_use_consumable2,v_mining_use_consumable3,v_mining_use_permanent_modifier,v_jettison_volatile_cargo," +
        "v_salvage_focus_all_heads,v_salvage_focus_left,v_salvage_focus_right,v_salvage_focus_fracture,v_salvage_focus_disintegrate,v_salvage_cycle_modifiers_focused," +
        "v_salvage_increase_beam_spacing,v_salvage_decrease_beam_spacing,v_salvage_toggle_beam_spacing_axis,v_salvage_toggle_gimbal_mode,v_salvage_reset_gimbal";

    public MockGame()
    {
        foreach (string s in Switches) { string[] p = s.Split('|'); on[p[0]] = p[2] == "1"; }
        on["gear"] = false; on["locked"] = false; on["esp"] = true; on["lag"] = false; on["open"] = false; on["bolted"] = true;
        listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        Port = ((IPEndPoint)listener.LocalEndpoint).Port;
        var t = new Thread(delegate()
        {
            try { while (true) new Peer(this, listener.AcceptTcpClient()); } catch { }
        });
        t.IsBackground = true; t.Start();
    }

    public void Stop() { listener.Stop(); }

    static List<object> ActionList()
    {
        var l = new List<object>();
        foreach (string s in Switches)
            foreach (string end in new[] { "_on", "_off" }) l.Add(Entry(s.Split('|')[1] + end, false));
        foreach (string s in Extra.Split(',')) l.Add(Entry(s, false));
        l.Add(Entry("v_invoke_ping", true)); l.Add(Entry("v_scanning_trigger_scan", true));
        return l;
    }

    static Map Entry(string name, bool holdable)
    {
        string cat = name.StartsWith("emote_") ? "player_emotes" : name.StartsWith("v_power") ? "spaceship_power" :
            name.StartsWith("v_weapon") ? "spaceship_weapons" : name.StartsWith("v_set") ? "seat_general" : "spaceship_movement";
        return new Map { { "action_name", name }, { "category", cat }, { "holdable", holdable } };
    }

    int Trigger(string name)
    {
        if (!ActionList().Exists(delegate(object o) { return (string)((Map)o)["action_name"] == name; })) return 2;
        lock (gate)
        {
            foreach (string s in Switches)
            {
                string[] p = s.Split('|');
                if (name != p[1] + "_on" && name != p[1] + "_off") continue;
                on[p[0]] = name.EndsWith("_on");
                if (p[0] == "vtol") moving["vtol"] = DateTime.UtcNow.AddSeconds(2);
            }
            if (name == "v_deploy_landing_system" || name == "v_retract_landing_system")
            {
                on["gear"] = name[2] == 'd'; moving["gear"] = DateTime.UtcNow.AddSeconds(2.5);
            }
            if (name == "v_master_mode_set_nav") mode = 1;
            if (name == "v_master_mode_set_scm") { mode = 2; quantum = -1; }
            if (name.StartsWith("v_weapon_gimbals")) on["locked"] = name.EndsWith("_locked");
            if (name.StartsWith("v_weapon_pip_set_l")) on["lag"] = name.EndsWith("_lag");
            if (name == "v_open_all_doors" || name == "v_close_all_doors") on["open"] = name[2] == 'o';
            if (name == "v_lock_all_doors" || name == "v_unlock_all_doors") on["bolted"] = name[2] == 'l';
            if (name == "v_ifcs_toggle_esp") on["esp"] = !on["esp"];
            if (name == "v_toggle_qdrive_engagement")
            {
                if (mode != 1) return 3;
                quantum = quantum < 0 ? 0 : -1;
            }
            string[] seats = { "v_set_flight_mode", "2", "v_set_guns_mode", "3", "v_set_scan_mode", "6", "v_set_mining_mode", "7", "v_set_quantum_mode", "8", "v_set_salvage_mode", "11", "v_set_refuel_mode", "9" };
            int i = Array.IndexOf(seats, name);
            if (i >= 0) operatorMode = int.Parse(seats[i + 1]);
        }
        return 1;
    }

    int Deploy(string key)
    {
        DateTime until;
        bool busy = moving.TryGetValue(key, out until) && until > DateTime.UtcNow;
        return on[key] ? (busy ? 2 : 3) : (busy ? 4 : 1);
    }

    static Map Avail(bool active) { return new Map { { "enabled", true }, { "active", active } }; }
    static Map Pair(string a, object x, string b, object y) { return new Map { { a, x }, { b, y } }; }
    static Map DebugInfo(double t)
    {
        double ms = 13.5 + 2 * Math.Sin(t / 7) + Math.Sin(t / 2.3); if (t % 23 < 1.5) ms += 9;
        return new Map { { "fps", 1000 / ms }, { "frame_time_ms", ms }, { "main_thread_ms", ms - 0.6 }, { "render_thread_ms", ms * 0.55 }, { "gpu_ms", ms * 0.8 },
            { "vram", Pair("used_mb", 9420, "budget_mb", 11264) }, { "shard_name", "Demo shard" },
            { "network", new Map { { "ping_ms", 42 + 4 * Math.Sin(t / 5) }, { "packet_loss_percent", 0.2 }, { "bits_per_second_in", 1850000 }, { "bits_per_second_out", 240000 } } },
            { "server", new Map { { "fps", 28 + 2 * Math.Sin(t / 9) }, { "min_frame_time_ms", 31.0 }, { "max_frame_time_ms", 58.0 }, { "hitch_count", 3 } } } };
    }
    static Map Place(string n) { return Pair("id", n, "display_name", n); }

    byte[] Frame()
    {
        lock (gate)
        {
            DateTime now = DateTime.UtcNow;
            double dt = (now - last).TotalSeconds, t = (now - start).TotalSeconds;
            last = now;
            bool power = on["power"], thr = power && on["thrusters"];
            if (quantum >= 0) { if (quantum <= 28 && quantum + dt > 28) { stop = 1 - stop; arrived = t; } quantum += dt; if (quantum > 34) quantum = -1; }
            if (t > arrived + 6) { balance += 24500; arrived = double.MaxValue; } // each arrival pays
            bool travelling = quantum > 8 && quantum <= 28;
            double target = travelling ? 82000000 : !thr ? 0 : on["limiter"] ? 60 : (mode == 1 ? 820 : 190) + 25 * Math.Sin(t / 5);
            speed += (target - speed) * Math.Min(1, dt * 1.2);
            heading = (heading + dt * (thr && !travelling ? 5 * Math.Sin(t / 9) : 0) + 360) % 360;
            bool shieldsUp = power && on["shields"] && mode == 2;
            var faces = new List<object>();
            for (int i = 0; i < 4; i++) faces.Add(shieldsUp ? Math.Max(0.05, Math.Min(1, 0.72 + 0.4 * Math.Sin(t / (7 + i * 2) + i * 2))) : 0.0);
            // Now and then somebody attacks the pretend ship, so that the warnings have something to show.
            double raid = t % 92; if (shieldsUp && raid > 22 && raid < 28) faces[1] = 0.0;
            double level = 0; foreach (object f in faces) level += (double)f / 4;
            bool hit = shieldsUp && t % 23 < 2;

            var qt = new Map { { "state", !power ? 1 : quantum < 0 ? 2 : quantum <= 8 ? 3 : travelling ? 4 : 5 },
                { "spool_ratio", quantum < 0 ? 0 : Math.Min(1, quantum / 5) }, { "calibration_ratio", quantum < 0 ? 0 : Math.Min(1, quantum / 8) } };
            if (quantum >= 0 && quantum <= 28) qt["destination"] = Place(Stops[1 - stop][1]);
            if (travelling) { qt["eta_seconds"] = 28 - quantum; qt["remaining_distance_m"] = (28 - quantum) * 1.4e9; }

            Func<bool, int> lamp = delegate(bool ok) { return !power ? 2 : ok ? 1 : 2; };
            var vehicle = new Map {
                { "name", "Anvil F7C Hornet Mk II" }, { "class_name", "ANVL_Hornet_F7C_Mk2" }, { "manufacturer", "Anvil Aerospace" }, { "type", 1 },
                { "lights_enabled", power && on["lights"] }, { "health", 0.93 }, { "doors", Pair("open_state", on["open"] ? 1 : 2, "lock_state", on["bolted"] ? 2 : 1) },
                { "annunciators", new Map { { "pwr", lamp(true) }, { "wpn", lamp(on["weapons"]) }, { "thr", lamp(on["thrusters"]) },
                    { "shld", lamp(on["shields"]) }, { "cool", power ? 4 : 2 }, { "qdrv", lamp(true) }, { "radr", lamp(true) },
                    { "prox", 1 }, { "hit", hit ? 5 : 1 }, { "misl", raid > 20 && raid < 23 ? 5 : 1 } } },
                { "power", new Map { { "powerplants", power }, { "engines", thr }, { "weapons", power && on["weapons"] }, { "coolers", power },
                    { "life_support", power }, { "gravity_generators", power }, { "sensors", power },
                    { "shield_generators", power && on["shields"] }, { "shield_emitters", power && on["shields"] } } },
                { "shields", Pair("level", level, "faces", faces) },
                { "master_mode", Pair("mode", mode, "spooled", true) }, { "quantum_travel", qt },
                { "flight", new Map {
                    { "state", new Map { { "gear", Deploy("gear") }, { "vtol", Deploy("vtol") } } },
                    { "settings", new Map { { "ifcs_coupled", Avail(!on["decoupled"]) }, { "ifcs_esp", Avail(on["esp"]) }, { "ifcs_g_safe", Avail(on["gsafe"]) },
                        { "ifcs_proximity_assist", Avail(on["prox"]) }, { "ifcs_gravity_compensation", Avail(on["grav"]) }, { "ifcs_wind_compensation", Avail(on["wind"]) },
                        { "ifcs_stability", Avail(on["stab"]) }, { "ifcs_speed_limiter", Avail(on["limiter"]) }, { "ifcs_core", Avail(on["core"]) },
                        { "ifcs_cruise_mode", Avail(false) }, { "ifcs_command_behaviour", Avail(on["command"]) }, { "advanced_hud_enabled_scm", on["hud"] }, { "advanced_hud_enabled_nav", on["hud"] }, { "flight_light_amplification", on["nv"] } } },
                    { "instruments", new Map { { "speed", speed }, { "hydrogen_fuel", Math.Max(0.1, 0.81 - t / 4000) }, { "quantum_fuel", 0.64 },
                        { "g_meter", Pair("current", 1 + 1.4 * Math.Abs(Math.Sin(t / 4)), "max", 5.2) },
                        { "boost", new Map { { "reserves", 0.65 + 0.35 * Math.Cos(t / 6) } } },
                        { "altitude", 12400 + 600 * Math.Sin(t / 12) }, { "radar_altitude", 9800 + 600 * Math.Sin(t / 12) },
                        { "vertical_speed_indicator", 50 * Math.Cos(t / 12) }, { "heading", heading } } } } } };

            var guns = new List<object>();
            foreach (string g in new[] { "CF-337 Panther Repeater", "CF-337 Panther Repeater", "M5A Cannon", "M5A Cannon" })
                guns.Add(new Map { { "name", g }, { "is_powered", power && on["weapons"] }, { "ready_to_fire", power && on["weapons"] && mode == 2 }, { "contained_in_preset", g[0] == 'C' } });

            return Schema.Encode("Frame", new Map {
                { "header", new Map { { "sequence", ++sequence } } },
                { "vehicle", new Map { { "state", vehicle } } },
                { "weapons", new Map { { "settings", new Map { { "gimbals_locked", on["locked"] }, { "staggered_fire", on["stagger"] }, { "precision_lines", on["lines"] },
                        { "use_fading_pips", on["fade"] }, { "magnified_ui", on["large"] }, { "use_lag_pips", on["lag"] } } }, { "preset_name", "Repeaters" }, { "weapons", guns },
                    { "countermeasures", new List<object> { Pair("type", 1, "amount", 48), Pair("type", 2, "amount", 12) } } } },
                { "actor", new Map {
                    { "vitals", new Map { { "health", Pair("current", 100, "max", 100) }, { "oxygen", Pair("current", 96, "max", 100) }, { "hunger", Pair("current", 68, "max", 100) },
                        { "thirst", Pair("current", 41, "max", 100) }, { "body_temperature", Pair("current", 36.8, "max", 45) }, { "heart_rate", 74 + 8 * Math.Sin(t / 8) }, { "gravity", 1 } } },
                    { "environment", new Map { { "external_temperature", 21 }, { "breathable_atmosphere", true } } },
                    { "state", new Map { { "locomotion", 3 }, { "crew_role", 1 }, { "seat_name", "Pilot" }, { "uec_balance", balance }, { "operator_mode", operatorMode }, { "player_name", "DemoPilot" },
                        { "location", new Map { { "hierarchy", new List<object> { Place("Stanton"), Place(Stops[stop][0]), Place(Stops[stop][1]) } }, { "jurisdiction", Place(Stops[stop][0]) } } },
                        { "tracked_contract", new Map { { "revision", 1 }, { "details", new Map { { "title", "Local Delivery Run" }, { "giver_name", "Demo Logistics" }, { "objectives_completed", 1 }, { "objectives_total", 3 },
                            { "current_objective", new Map { { "text", "Deliver 2/5 boxes to Port Tressler" } } } } } } } } } } },
                { "game", new Map { { "state", 3 }, { "game_mode", "SC_Default" }, { "debug", DebugInfo((now - start).TotalSeconds) } } } });
        }
    }

    class Peer : Http2Connection
    {
        readonly MockGame game;
        readonly Dictionary<int, string> paths = new Dictionary<int, string>();
        readonly Dictionary<int, byte[]> bodies = new Dictionary<int, byte[]>();

        public Peer(MockGame g, TcpClient c)
        {
            game = g; tcp = c; net = c.GetStream();
            var t = new Thread(delegate()
            {
                try { ReadExact(Preface.Length); Send(SETTINGS, 0, 0, new byte[0]); } catch { Dispose(); return; }
                ReadLoop();
            });
            t.IsBackground = true; t.Start();
        }

        protected override void OnHeaders(int id, List<Header> headers, bool end)
        {
            string path = "", auth = "";
            foreach (var h in headers) { if (h.Name == ":path") path = h.Value; if (h.Name == "authorization") auth = h.Value; }
            if (auth != "Bearer " + Passphrase)
            {
                Send(HEADERS, END_HEADERS | END_STREAM, id, Hpack.Encode(":status", "200", "content-type", "application/grpc", "grpc-status", "16", "grpc-message", "bad passphrase"));
                return;
            }
            paths[id] = path.Substring(path.LastIndexOf('/') + 1);
            bodies[id] = new byte[0];
        }

        protected override void OnData(int id, byte[] data, bool end)
        {
            if (!paths.ContainsKey(id)) return;
            byte[] pending = Join(bodies[id], data), msg = TakeMessage(ref pending);
            bodies[id] = pending;
            if (msg == null) return;
            Send(HEADERS, END_HEADERS, id, Hpack.Encode(":status", "200", "content-type", "application/grpc"));
            if (paths[id] == "TelemetryStream")
            {
                var t = new Thread(delegate()
                {
                    try { while (!Closed) { Send(DATA, 0, id, Wrap(game.Frame())); Thread.Sleep(50); } } catch { Dispose(); }
                });
                t.IsBackground = true; t.Start();
                return;
            }
            byte[] reply = paths[id] == "ListTriggerableActions"
                ? Schema.Encode("ActionList", new Map { { "actions", ActionList() } })
                : Schema.Encode("TriggerResponse", new Map { { "status", game.Trigger((string)Schema.Decode("TriggerRequest", msg)["action_name"]) } });
            Send(DATA, 0, id, Wrap(reply));
            Send(HEADERS, END_HEADERS | END_STREAM, id, Hpack.Encode("grpc-status", "0"));
        }

        protected override void OnReset(int id, int code) { }
        protected override void OnClosed(string why) { }
    }
}
