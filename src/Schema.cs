// Field map for the package sc.game.telemetry.v1 (Star Citizen Alpha 5.0.0) and a small protobuf codec.
// When a game patch changes the API, compare Text below with the .proto files in
// https://github.com/cig-oss/starcitizen-sdk
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

using Map = System.Collections.Generic.Dictionary<string, object>;

static class Schema
{
    // Types: b bool, f float, d double, i integer/enum, s string, otherwise a message name.
    // "?" = optional (left out when the game does not send it), "*" = repeated.
    const string Text = @"
Frame: 1 header Header, 3 vehicle VehicleFrame, 4 weapons Weapons, 5 events Events, 6 actor Actor, 7 force_feedback ForceFeedback, 8 turret Turret, 9 game Game
Header: 1 sequence i, 2 game_time_unix_ms i
VehicleFrame: 2 state Vehicle
Vehicle: 1 name s, 2 class_name s, 3 manufacturer s, 4 type i, 5 lights_enabled b, 6 doors Doors, 7 annunciators Annunciators, 8 flight Flight, 9 power Power, 10 shields Shields, 11 health ?f, 12 master_mode MasterMode, 13 quantum_travel Quantum
Doors: 1 open_state i, 2 lock_state i
Annunciators: 1 pwr i, 2 wpn i, 3 thr i, 4 shld i, 5 cool i, 6 qdrv i, 7 radr i, 8 prox i, 9 hit i, 10 misl i
Flight: 1 state FlightState, 2 settings FlightSettings, 3 instruments Instruments
FlightState: 1 is_landed b, 2 gear ?i, 3 vtol ?i, 4 transformation ?i
Availability: 1 enabled b, 2 active b
FlightSettings: 1 ifcs_coupled Availability, 2 ifcs_esp Availability, 3 ifcs_gravity_compensation Availability, 4 ifcs_g_safe Availability, 5 ifcs_cruise_mode Availability, 6 ifcs_spacebreak_enables_boost b, 7 ifcs_speed_limiter Availability, 8 ifcs_proximity_assist Availability, 9 ifcs_proximity_assist_landing Availability, 10 ifcs_stability Availability, 11 ifcs_core Availability, 12 advanced_hud_enabled_scm b, 13 advanced_hud_enabled_nav b, 14 advanced_hud_labels b, 15 course_prediction b, 16 ifcs_wind_compensation Availability, 17 ifcs_g_safe_disabled_by_boost b, 18 ifcs_command_behaviour Availability, 19 flight_light_amplification b
Instruments: 1 speed f, 2 hydrogen_fuel f, 3 quantum_fuel ?f, 4 g_meter Gauge, 5 boost Boost, 6 altitude ?f, 7 radar_altitude f, 8 vertical_speed_indicator f, 9 atmospheric_density f, 10 heading f
Gauge: 1 current f, 2 max f
Boost: 1 engaged b, 2 output f, 3 reserves f, 4 critical b
Power: 1 powerplants b, 2 engines b, 3 weapons b, 4 coolers b, 5 life_support b, 6 gravity_generators b, 7 sensors b, 8 shield_generators b, 9 shield_emitters b
Shields: 1 level f, 2 faces *f
MasterMode: 1 mode i, 2 spooled b
Quantum: 1 state i, 2 spool_ratio f, 3 calibration_ratio f, 4 destination Place, 5 eta_seconds ?f, 6 remaining_distance_m ?d
Place: 1 id s, 2 display_name s
Weapons: 1 settings WeaponSettings, 2 preset_index i, 3 preset_name s, 4 weapons *Weapon, 5 countermeasures *Countermeasure
WeaponSettings: 1 fallback_convergence_distance b, 2 magnified_ui b, 3 precision_lines b, 4 staggered_fire b, 5 use_lag_pips b, 6 use_single_pips b, 7 use_fading_pips b, 8 gimbals_locked b
Weapon: 1 name s, 2 is_powered b, 3 ready_to_fire b, 4 contained_in_preset b
Countermeasure: 1 type i, 2 amount i
Actor: 1 vitals Vitals, 2 state ActorState, 3 environment Environment
Vitals: 1 health Gauge, 2 oxygen Gauge, 3 hunger Gauge, 4 thirst Gauge, 5 body_temperature Gauge, 7 heart_rate f, 8 gravity f, 9 pressure f, 10 intoxication_level i
ActorState: 1 locomotion i, 2 crew_role i, 3 seat_name s, 4 uec_balance i, 5 operator_mode ?i, 6 location Location, 7 tracked_contract Contract, 8 crime_stat i, 9 player_name s
Location: 1 hierarchy *Place, 2 jurisdiction Place, 3 armistice_zone b
Contract: 1 revision i, 2 details ContractDetails
ContractDetails: 1 contract_id s, 2 title s, 3 giver_name s, 4 current_objective Objective, 5 objectives_completed i, 6 objectives_total i, 7 ends_at_unix_ms ?i
Objective: 1 text s
Environment: 1 external_temperature f, 2 ambient_radiation_rate f, 3 breathable_atmosphere b
ForceFeedback: 5 stick_shaker f
Events: 1 events *Event
Event: 1 type i
Turret: 1 light_amplification b
Game: 1 state i, 2 menu_open b, 3 game_mode s, 5 debug Debug
Debug: 1 fps f, 2 frame_time_ms f, 3 main_thread_ms f, 4 render_thread_ms f, 5 gpu_ms ?f, 6 vram VideoMemory, 7 network Network, 8 server Server, 10 shard_id ?s, 11 shard_name ?s
VideoMemory: 1 used_mb i, 2 budget_mb i
Network: 1 ping_ms f, 2 packet_loss_percent f, 3 bits_per_second_in i, 4 bits_per_second_out i
Server: 1 fps f, 2 min_frame_time_ms f, 3 max_frame_time_ms f, 4 hitch_count i
TriggerRequest: 1 action_name s, 2 hold_ms ?i
TriggerResponse: 1 status i, 2 message s
Action: 1 action_name s, 2 category s, 3 holdable b
ActionList: 1 actions *Action
";

    class Field { public int Number; public string Name, Type; public bool Optional, Repeated; }

    static readonly Dictionary<string, List<Field>> Messages = Parse();

    static Dictionary<string, List<Field>> Parse()
    {
        var all = new Dictionary<string, List<Field>>();
        foreach (string raw in Text.Split('\n'))
        {
            string line = raw.Trim();
            if (line == "") continue;
            int colon = line.IndexOf(':');
            var fields = new List<Field>();
            foreach (string part in line.Substring(colon + 1).Split(','))
            {
                string[] w = part.Trim().Split(' ');
                fields.Add(new Field {
                    Number = int.Parse(w[0]), Name = w[1], Type = w[2].TrimStart('?', '*'),
                    Optional = w[2][0] == '?', Repeated = w[2][0] == '*' });
            }
            all[line.Substring(0, colon)] = fields;
        }
        return all;
    }

    static ulong Varint(byte[] b, ref int p, int end)
    {
        ulong v = 0;
        for (int shift = 0; shift < 64; shift += 7)
        {
            if (p >= end) break;
            byte x = b[p++];
            v |= (ulong)(x & 127) << shift;
            if ((x & 128) == 0) return v;
        }
        throw new IOException("bad message");
    }

    // The game uses the largest float for "no reading", which JSON consumers should see as null.
    static object Number(double d)
    {
        if (double.IsNaN(d) || double.IsInfinity(d) || Math.Abs(d) > 1e30) return null;
        return Math.Round(d, 4);
    }

    static object Scalar(string type, int wire, byte[] b, ref int p, int end)
    {
        if (wire == 0)
        {
            ulong v = Varint(b, ref p, end);
            return type == "b" ? (object)(v != 0) : (long)v;
        }
        int size = wire == 5 ? 4 : 8;
        if (end - p < size) throw new IOException("bad message");
        double d = wire == 5 ? BitConverter.ToSingle(b, p) : BitConverter.ToDouble(b, p);
        p += size;
        return Number(d);
    }

    public static Map Decode(string message, byte[] b) { return Decode(message, b, 0, b.Length); }

    static Map Decode(string message, byte[] b, int p, int end)
    {
        var fields = Messages[message];
        var o = new Map();
        foreach (var f in fields) // proto3 does not send zero/false/"" for plain fields
        {
            if (f.Repeated) o[f.Name] = new List<object>();
            else if (f.Optional) continue;
            else if (f.Type == "b") o[f.Name] = false;
            else if (f.Type == "s") o[f.Name] = "";
            else if (f.Type == "f" || f.Type == "d") o[f.Name] = 0.0;
            else if (f.Type == "i") o[f.Name] = 0L;
        }
        while (p < end)
        {
            ulong tag = Varint(b, ref p, end);
            int number = (int)(tag >> 3), wire = (int)(tag & 7), next = -1;
            if (wire == 2)
            {
                ulong len = Varint(b, ref p, end);
                if (len > (ulong)(end - p)) throw new IOException("bad message");
                next = p + (int)len;
            }
            else if (wire != 0 && wire != 1 && wire != 5) throw new IOException("bad message");

            Field f = fields.Find(delegate(Field x) { return x.Number == number; });
            if (f == null) // a field newer than this app
            {
                if (wire == 2) p = next; else Scalar("i", wire, b, ref p, end);
                continue;
            }
            if (wire != 2)
            {
                object v = Scalar(f.Type, wire, b, ref p, end);
                if (f.Repeated) ((List<object>)o[f.Name]).Add(v); else o[f.Name] = v;
                continue;
            }
            if (f.Type.Length == 1 && f.Type != "s") // packed list of numbers
            {
                int w = f.Type == "f" ? 5 : f.Type == "d" ? 1 : 0;
                while (p < next)
                {
                    object v = Scalar(f.Type, w, b, ref p, next);
                    if (f.Repeated) ((List<object>)o[f.Name]).Add(v); else o[f.Name] = v;
                }
                continue;
            }
            object item = f.Type == "s" ? (object)Encoding.UTF8.GetString(b, p, next - p) : Decode(f.Type, b, p, next);
            p = next;
            if (f.Repeated) ((List<object>)o[f.Name]).Add(item); else o[f.Name] = item;
        }
        return o;
    }

    static void PutVarint(Stream o, ulong v)
    {
        while (v >= 128) { o.WriteByte((byte)(v & 127 | 128)); v >>= 7; }
        o.WriteByte((byte)v);
    }

    static void PutBytes(Stream o, int number, byte[] d)
    {
        PutVarint(o, (ulong)(number << 3 | 2)); PutVarint(o, (ulong)d.Length); o.Write(d, 0, d.Length);
    }

    public static byte[] Encode(string message, Map m)
    {
        var o = new MemoryStream();
        foreach (var f in Messages[message])
        {
            object v;
            if (!m.TryGetValue(f.Name, out v) || v == null) continue;
            var items = f.Repeated ? (System.Collections.IEnumerable)v : new[] { v };
            foreach (object item in items)
            {
                if (f.Type == "s") PutBytes(o, f.Number, Encoding.UTF8.GetBytes((string)item));
                else if (f.Type.Length > 1) PutBytes(o, f.Number, Encode(f.Type, (Map)item));
                else if (f.Type == "f" || f.Type == "d")
                {
                    byte[] d = f.Type == "f" ? BitConverter.GetBytes(Convert.ToSingle(item)) : BitConverter.GetBytes(Convert.ToDouble(item));
                    PutVarint(o, (ulong)(f.Number << 3 | (f.Type == "f" ? 5 : 1)));
                    o.Write(d, 0, d.Length);
                }
                else
                {
                    long n = item is bool ? ((bool)item ? 1 : 0) : Convert.ToInt64(item);
                    PutVarint(o, (ulong)(f.Number << 3)); PutVarint(o, (ulong)n);
                }
            }
        }
        return o.ToArray();
    }
}
