//! Field map for the package sc.game.telemetry.v1 (Star Citizen Alpha 5.0.0) and a small protobuf codec.
//! When a game patch changes the API, compare TEXT below with the .proto files in
//! https://github.com/cig-oss/starcitizen-sdk
use crate::http2::bad;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io;
use std::sync::OnceLock;

/// Types: b bool, f float, d double, i integer/enum, s string, otherwise a message name.
/// "?" = optional (left out when the game does not send it), "*" = repeated.
const TEXT: &str = "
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

struct Field {
    number: u64,
    name: &'static str,
    kind: &'static str,
    optional: bool,
    repeated: bool,
}

fn fields(message: &str) -> &'static [Field] {
    static MESSAGES: OnceLock<HashMap<&str, Vec<Field>>> = OnceLock::new();
    let all = MESSAGES.get_or_init(|| {
        let field = |part: &'static str| {
            let mut w = part.split_whitespace();
            let (number, name, kind) = (w.next().unwrap().parse().unwrap(), w.next().unwrap(), w.next().unwrap());
            Field { number, name, kind: kind.trim_start_matches(['?', '*']), optional: kind.starts_with('?'), repeated: kind.starts_with('*') }
        };
        TEXT.lines().filter_map(|l| l.split_once(':')).map(|(name, list)| (name, list.split(',').map(field).collect())).collect()
    });
    &all[message]
}

fn varint(b: &mut &[u8]) -> io::Result<u64> {
    let mut v = 0;
    for shift in (0..64).step_by(7) {
        let (x, rest) = b.split_first().ok_or_else(|| bad("bad message"))?;
        *b = rest;
        v |= ((x & 127) as u64) << shift;
        if x & 128 == 0 {
            return Ok(v);
        }
    }
    Err(bad("bad message"))
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    let (a, rest) = b.split_at_checked(n).ok_or_else(|| bad("bad message"))?;
    *b = rest;
    Ok(a)
}

/// The game uses the largest float for "no reading", which JSON consumers should see as null.
fn number(d: f64) -> Value {
    if d.is_finite() && d.abs() <= 1e30 { ((d * 1e4).round() / 1e4).into() } else { Value::Null }
}

fn scalar(kind: &str, wire: u64, b: &mut &[u8]) -> io::Result<Value> {
    Ok(match wire {
        0 if kind == "b" => (varint(b)? != 0).into(),
        0 => (varint(b)? as i64).into(),
        5 => number(f32::from_le_bytes(take(b, 4)?.try_into().unwrap()) as f64),
        1 => number(f64::from_le_bytes(take(b, 8)?.try_into().unwrap())),
        _ => return Err(bad("bad message")),
    })
}

fn put(o: &mut Map<String, Value>, f: &Field, v: Value) {
    match o.get_mut(f.name) {
        Some(Value::Array(l)) if f.repeated => l.push(v),
        Some(old) => *old = v,
        None => _ = o.insert(f.name.into(), v),
    }
}

pub fn decode(message: &str, mut b: &[u8]) -> io::Result<Map<String, Value>> {
    let (fields, mut o) = (fields(message), Map::new());
    for f in fields {
        // proto3 does not send zero/false/"" for plain fields
        let empty: Value = match f.kind {
            _ if f.repeated => Value::Array(Vec::new()),
            _ if f.optional => continue,
            "b" => false.into(),
            "s" => "".into(),
            "f" | "d" => 0.0.into(),
            "i" => 0.into(),
            _ => continue,
        };
        o.insert(f.name.into(), empty);
    }
    while !b.is_empty() {
        let tag = varint(&mut b)?;
        let (field, wire) = (fields.iter().find(|f| f.number == tag >> 3), tag & 7);
        if wire != 2 {
            let v = scalar(field.map_or("i", |f| f.kind), wire, &mut b)?;
            if let Some(f) = field {
                put(&mut o, f, v);
            }
            continue;
        }
        let len = varint(&mut b)?;
        let mut body = take(&mut b, usize::try_from(len).map_err(|_| bad("bad message"))?)?;
        let Some(f) = field else { continue }; // a field newer than this app
        match f.kind {
            "s" => put(&mut o, f, String::from_utf8_lossy(body).into()),
            "f" | "d" | "i" | "b" => {
                // packed list of numbers
                let w = if f.kind == "f" { 5 } else if f.kind == "d" { 1 } else { 0 };
                while !body.is_empty() {
                    put(&mut o, f, scalar(f.kind, w, &mut body)?);
                }
            }
            kind => put(&mut o, f, decode(kind, body)?.into()),
        }
    }
    Ok(o)
}

fn put_varint(o: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        o.push((v & 127 | 128) as u8);
        v >>= 7;
    }
    o.push(v as u8);
}

pub fn encode(message: &str, m: &Value) -> Vec<u8> {
    let mut o = Vec::new();
    for f in fields(message) {
        let items = match &m[f.name] {
            Value::Null => continue,
            Value::Array(l) if f.repeated => l.as_slice(),
            v => std::slice::from_ref(v),
        };
        for v in items {
            let mut tag = |wire| put_varint(&mut o, f.number << 3 | wire);
            match f.kind {
                "f" => {
                    tag(5);
                    o.extend_from_slice(&(v.as_f64().unwrap_or(0.0) as f32).to_le_bytes());
                }
                "d" => {
                    tag(1);
                    o.extend_from_slice(&v.as_f64().unwrap_or(0.0).to_le_bytes());
                }
                "i" | "b" => {
                    tag(0);
                    put_varint(&mut o, v.as_i64().unwrap_or(v.as_bool().unwrap_or(false) as i64) as u64);
                }
                kind => {
                    tag(2);
                    let d = if kind == "s" { v.as_str().unwrap_or("").as_bytes().to_vec() } else { encode(kind, v) };
                    put_varint(&mut o, d.len() as u64);
                    o.extend_from_slice(&d);
                }
            }
        }
    }
    o
}
