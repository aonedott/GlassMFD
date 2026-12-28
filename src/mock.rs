//! A pretend game speaking the real protocol, used for demo mode. It is not a model of real ship behaviour.
use crate::http2::*;
use crate::lan::{Closer, listen};
use crate::schema;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const PASSPHRASE: &str = "demo";

/// Switch name, action stem and whether it starts on.
const SWITCHES: [(&str, &str, bool); 21] = [
    ("lights", "v_lights", true),
    ("power", "v_power_set", true),
    ("shields", "v_power_set_shields", true),
    ("thrusters", "v_power_set_thrusters", true),
    ("weapons", "v_power_set_weapons", true),
    ("decoupled", "v_ifcs_vector_decoupling", false),
    ("gsafe", "v_ifcs_gsafe", true),
    ("prox", "v_ifcs_proximity_assist", true),
    ("grav", "v_ifcs_gravity_compensation", true),
    ("wind", "v_ifcs_wind_compensation", true),
    ("stab", "v_ifcs_stability", true),
    ("limiter", "v_ifcs_speed_limiter", false),
    ("core", "v_ifcs_core", true),
    ("nv", "v_light_amplification", false),
    ("vtol", "v_vtol", false),
    ("stagger", "v_weapon_staggered_fire", false),
    ("command", "v_ifcs_command", true),
    ("hud", "v_flight_advanced_hud", true),
    ("lines", "v_weapon_pip_prec_line", false),
    ("fade", "v_weapon_pip_fade", false),
    ("large", "v_weapon_ui_scale", false),
];

const EXTRA: &str = "\
    v_lights v_deploy_landing_system v_retract_landing_system v_master_mode_set_nav v_master_mode_set_scm v_weapon_gimbals_state_set_locked \
    v_weapon_gimbals_state_set_unlocked v_ifcs_toggle_esp v_toggle_qdrive_engagement v_atc_request v_flightready v_starmap mobiglas v_target_hail \
    v_toggle_docking_request v_ifcs_reset_gmeter_max v_set_flight_mode v_set_guns_mode v_set_quantum_mode v_set_scan_mode v_set_mining_mode \
    v_set_salvage_mode v_open_all_doors v_close_all_doors v_lock_all_doors v_unlock_all_doors toggle_flashlight pc_pit_inventory emote_wave emote_salute v_set_refuel_mode \
    v_operator_mode_cycle_back v_operator_mode_cycle_forward v_enter_remote_turret_1 v_atc_loading_area_request v_inc_scan_focus_level \
    v_dec_scan_focus_level v_weapon_pip_set_lag v_weapon_pip_set_lead v_weapon_pip_combination_type_toggle v_toggle_mining_laser_type \
    v_mining_use_consumable1 v_mining_use_consumable2 v_mining_use_consumable3 v_mining_use_permanent_modifier v_jettison_volatile_cargo \
    v_salvage_focus_all_heads v_salvage_focus_left v_salvage_focus_right v_salvage_focus_fracture v_salvage_focus_disintegrate \
    v_salvage_cycle_modifiers_focused v_salvage_increase_beam_spacing v_salvage_decrease_beam_spacing v_salvage_toggle_beam_spacing_axis \
    v_salvage_toggle_gimbal_mode v_salvage_reset_gimbal";

const SEATS: [(&str, i32); 7] = [
    ("v_set_flight_mode", 2),
    ("v_set_guns_mode", 3),
    ("v_set_scan_mode", 6),
    ("v_set_mining_mode", 7),
    ("v_set_quantum_mode", 8),
    ("v_set_salvage_mode", 11),
    ("v_set_refuel_mode", 9),
];

/// The demo flies back and forth between these.
const STOPS: [(&str, &str); 2] = [("microTech", "Port Tressler"), ("Hurston", "Everus Harbor")];

struct Ship {
    start: Instant,
    last: Instant,
    on: BTreeSet<&'static str>,
    moving: HashMap<&'static str, Instant>, // until when
    speed: f64,
    heading: f64,
    quantum: f64, // seconds since the drive was engaged, or below zero
    mode: i32,
    operator_mode: i32,
    stop: usize,
    arrived: Option<f64>, // when, until it has paid
    balance: i64,
    sequence: i64,
}

pub struct MockGame {
    pub port: u16,
    _listener: Closer,
}

fn entry(name: &str, holdable: bool) -> Value {
    let category = match name {
        n if n.starts_with("emote_") => "player_emotes",
        n if n.starts_with("v_power") => "spaceship_power",
        n if n.starts_with("v_weapon") => "spaceship_weapons",
        n if n.starts_with("v_set") => "seat_general",
        _ => "spaceship_movement",
    };
    json!({ "action_name": name, "category": category, "holdable": holdable })
}

fn action_list() -> Vec<Value> {
    let switches = SWITCHES.iter().flat_map(|s| ["_on", "_off"].map(|end| entry(&format!("{}{end}", s.1), false)));
    let holds = ["v_invoke_ping", "v_scanning_trigger_scan"].map(|n| entry(n, true));
    switches.chain(EXTRA.split_whitespace().map(|n| entry(n, false))).chain(holds).collect()
}

fn place(name: &str) -> Value {
    json!({ "id": name, "display_name": name })
}

fn debug_info(t: f64) -> Value {
    let ms = 13.5 + 2.0 * (t / 7.0).sin() + (t / 2.3).sin() + if t % 23.0 < 1.5 { 9.0 } else { 0.0 };
    json!({ "fps": 1000.0 / ms, "frame_time_ms": ms, "main_thread_ms": ms - 0.6, "render_thread_ms": ms * 0.55, "gpu_ms": ms * 0.8,
        "vram": { "used_mb": 9420, "budget_mb": 11264 }, "shard_name": "Demo shard",
        "network": { "ping_ms": 42.0 + 4.0 * (t / 5.0).sin(), "packet_loss_percent": 0.2, "bits_per_second_in": 1850000, "bits_per_second_out": 240000 },
        "server": { "fps": 28.0 + 2.0 * (t / 9.0).sin(), "min_frame_time_ms": 31.0, "max_frame_time_ms": 58.0, "hitch_count": 3 } })
}

impl Ship {
    fn set(&mut self, key: &'static str, on: bool) {
        if on {
            self.on.insert(key);
        } else {
            self.on.remove(key);
        }
    }

    /// Returns the game's result code: 1 done, 2 no such action, 3 not now.
    fn trigger(&mut self, name: &str) -> i32 {
        if !action_list().iter().any(|a| a["action_name"] == name) {
            return 2;
        }
        let after = |s: f64| Instant::now() + Duration::from_secs_f64(s);
        for (key, stem, _) in SWITCHES {
            let Some(end @ ("_on" | "_off")) = name.strip_prefix(stem) else { continue };
            self.set(key, end == "_on");
            if key == "vtol" {
                self.moving.insert(key, after(2.0));
            }
        }
        match name {
            "v_deploy_landing_system" | "v_retract_landing_system" => {
                self.set("gear", name.starts_with("v_d"));
                self.moving.insert("gear", after(2.5));
            }
            "v_master_mode_set_nav" => self.mode = 1,
            "v_master_mode_set_scm" => (self.mode, self.quantum) = (2, -1.0),
            "v_weapon_gimbals_state_set_locked" | "v_weapon_gimbals_state_set_unlocked" => self.set("locked", name.ends_with("_locked")),
            "v_weapon_pip_set_lag" | "v_weapon_pip_set_lead" => self.set("lag", name.ends_with("_lag")),
            "v_open_all_doors" | "v_close_all_doors" => self.set("open", name.starts_with("v_o")),
            "v_lock_all_doors" | "v_unlock_all_doors" => self.set("bolted", name.starts_with("v_l")),
            "v_ifcs_toggle_esp" => self.set("esp", !self.on.contains("esp")),
            "v_toggle_qdrive_engagement" if self.mode != 1 => return 3,
            "v_toggle_qdrive_engagement" => self.quantum = if self.quantum < 0.0 { 0.0 } else { -1.0 },
            _ => {}
        }
        if let Some((_, mode)) = SEATS.iter().find(|s| s.0 == name) {
            self.operator_mode = *mode;
        }
        1
    }

    fn deploy(&self, key: &str) -> i32 {
        match (self.on.contains(key), self.moving.get(key).is_some_and(|until| *until > Instant::now())) {
            (true, true) => 2,
            (true, false) => 3,
            (false, true) => 4,
            (false, false) => 1,
        }
    }

    fn frame(&mut self) -> Vec<u8> {
        let now = Instant::now();
        let (dt, t) = ((now - self.last).as_secs_f64(), (now - self.start).as_secs_f64());
        self.last = now;
        self.sequence += 1;
        let set = self.on.clone();
        let on = |key: &str| set.contains(key);
        let power = on("power");
        let (thr, guns) = (power && on("thrusters"), power && on("weapons"));
        if self.quantum >= 0.0 {
            if self.quantum <= 28.0 && self.quantum + dt > 28.0 {
                (self.stop, self.arrived) = (1 - self.stop, Some(t));
            }
            self.quantum += dt;
            if self.quantum > 34.0 {
                self.quantum = -1.0;
            }
        }
        if self.arrived.is_some_and(|a| t > a + 6.0) {
            (self.arrived, self.balance) = (None, self.balance + 24500);
        }
        let (quantum, mode) = (self.quantum, self.mode);
        let travelling = quantum > 8.0 && quantum <= 28.0;
        let target = match () {
            _ if travelling => 82000000.0,
            _ if !thr => 0.0,
            _ if on("limiter") => 60.0,
            _ => (if mode == 1 { 820.0 } else { 190.0 }) + 25.0 * (t / 5.0).sin(),
        };
        self.speed += (target - self.speed) * (dt * 1.2).min(1.0);
        self.heading = (self.heading + dt * if thr && !travelling { 5.0 * (t / 9.0).sin() } else { 0.0 }).rem_euclid(360.0);
        let shields_up = power && on("shields") && mode == 2;
        let mut faces = [0.0, 1.0, 2.0, 3.0].map(|i| if shields_up { (0.72 + 0.4 * (t / (7.0 + i * 2.0) + i * 2.0).sin()).clamp(0.05, 1.0) } else { 0.0 });
        // Now and then somebody attacks the pretend ship, so that the warnings have something to show.
        let raid = t % 92.0;
        if raid > 22.0 && raid < 28.0 {
            faces[1] = 0.0;
        }

        let state = match quantum {
            _ if !power => 1,
            q if q < 0.0 => 2,
            q if q <= 8.0 => 3,
            _ if travelling => 4,
            _ => 5,
        };
        let mut qt = json!({ "state": state, "spool_ratio": (quantum / 5.0).clamp(0.0, 1.0), "calibration_ratio": (quantum / 8.0).clamp(0.0, 1.0) });
        if (0.0..=28.0).contains(&quantum) {
            qt["destination"] = place(STOPS[1 - self.stop].1);
        }
        if travelling {
            qt["eta_seconds"] = (28.0 - quantum).into();
            qt["remaining_distance_m"] = ((28.0 - quantum) * 1.4e9).into();
        }

        let lamp = |ok: bool| if power && ok { 1 } else { 2 };
        let avail = |active: bool| json!({ "enabled": true, "active": active });
        let vehicle = json!({
            "name": "Anvil F7C Hornet Mk II", "class_name": "ANVL_Hornet_F7C_Mk2", "manufacturer": "Anvil Aerospace", "type": 1,
            "lights_enabled": power && on("lights"), "health": 0.93,
            "doors": { "open_state": if on("open") { 1 } else { 2 }, "lock_state": if on("bolted") { 2 } else { 1 } },
            "annunciators": { "pwr": lamp(true), "wpn": lamp(on("weapons")), "thr": lamp(on("thrusters")), "shld": lamp(on("shields")),
                "cool": if power { 4 } else { 2 }, "qdrv": lamp(true), "radr": lamp(true), "prox": 1, "hit": if shields_up && t % 23.0 < 2.0 { 5 } else { 1 },
                "misl": if raid > 20.0 && raid < 23.0 { 5 } else { 1 } },
            "power": { "powerplants": power, "engines": thr, "weapons": guns, "coolers": power, "life_support": power, "gravity_generators": power,
                "sensors": power, "shield_generators": power && on("shields"), "shield_emitters": power && on("shields") },
            "shields": { "level": faces.iter().sum::<f64>() / 4.0, "faces": faces },
            "master_mode": { "mode": mode, "spooled": true }, "quantum_travel": qt,
            "flight": {
                "state": { "gear": self.deploy("gear"), "vtol": self.deploy("vtol") },
                "settings": { "ifcs_coupled": avail(!on("decoupled")), "ifcs_esp": avail(on("esp")), "ifcs_g_safe": avail(on("gsafe")),
                    "ifcs_proximity_assist": avail(on("prox")), "ifcs_gravity_compensation": avail(on("grav")), "ifcs_wind_compensation": avail(on("wind")),
                    "ifcs_stability": avail(on("stab")), "ifcs_speed_limiter": avail(on("limiter")), "ifcs_core": avail(on("core")), "ifcs_cruise_mode": avail(false),
                    "ifcs_command_behaviour": avail(on("command")), "advanced_hud_enabled_scm": on("hud"), "advanced_hud_enabled_nav": on("hud"), "flight_light_amplification": on("nv") },
                "instruments": { "speed": self.speed, "hydrogen_fuel": (0.81 - t / 4000.0).max(0.1), "quantum_fuel": 0.64, "heading": self.heading,
                    "g_meter": { "current": 1.0 + 1.4 * (t / 4.0).sin().abs(), "max": 5.2 }, "boost": { "reserves": 0.65 + 0.35 * (t / 6.0).cos() },
                    "altitude": 12400.0 + 600.0 * (t / 12.0).sin(), "radar_altitude": 9800.0 + 600.0 * (t / 12.0).sin(), "vertical_speed_indicator": 50.0 * (t / 12.0).cos() } } });

        let weapon = |name: &str| json!({ "name": name, "is_powered": guns, "ready_to_fire": guns && mode == 2, "contained_in_preset": name.starts_with('C') });
        let weapons = ["CF-337 Panther Repeater", "CF-337 Panther Repeater", "M5A Cannon", "M5A Cannon"].map(weapon);
        let (port, station) = STOPS[self.stop];
        let gauge = |current: f64, max: f64| json!({ "current": current, "max": max });
        let actor = json!({
            "vitals": { "health": gauge(100.0, 100.0), "oxygen": gauge(96.0, 100.0), "hunger": gauge(68.0, 100.0), "thirst": gauge(41.0, 100.0),
                "body_temperature": gauge(36.8, 45.0), "heart_rate": 74.0 + 8.0 * (t / 8.0).sin(), "gravity": 1 },
            "environment": { "external_temperature": 21, "breathable_atmosphere": true },
            "state": { "locomotion": 3, "crew_role": 1, "seat_name": "Pilot", "uec_balance": self.balance, "operator_mode": self.operator_mode, "player_name": "DemoPilot",
                "location": { "hierarchy": [place("Stanton"), place(port), place(station)], "jurisdiction": place(port) },
                "tracked_contract": { "revision": 1, "details": { "title": "Local Delivery Run", "giver_name": "Demo Logistics", "objectives_completed": 1,
                    "objectives_total": 3, "current_objective": { "text": "Deliver 2/5 boxes to Port Tressler" } } } } });
        let frame = json!({
            "header": { "sequence": self.sequence }, "vehicle": { "state": vehicle }, "actor": actor,
            "weapons": { "settings": { "gimbals_locked": on("locked"), "staggered_fire": on("stagger"), "precision_lines": on("lines"), "use_fading_pips": on("fade"),
                    "magnified_ui": on("large"), "use_lag_pips": on("lag") }, "preset_name": "Repeaters",
                "weapons": weapons,
                "countermeasures": [{ "type": 1, "amount": 48 }, { "type": 2, "amount": 12 }] },
            "game": { "state": 3, "game_mode": "SC_Default", "debug": debug_info(t) } });
        schema::encode("Frame", &frame)
    }
}

impl MockGame {
    pub fn start() -> io::Result<MockGame> {
        let now = Instant::now();
        let on = SWITCHES.iter().filter(|s| s.2).map(|s| s.0).chain(["esp", "bolted"]).collect();
        let (moving, speed, heading, quantum) = (HashMap::new(), 180.0, 40.0, -1.0);
        let ship = Ship { start: now, last: now, on, moving, speed, heading, quantum, mode: 2, operator_mode: 3, stop: 0, arrived: None, balance: 1284500, sequence: 0 };
        let ship = Arc::new(Mutex::new(ship));
        let listener = listen(Ipv4Addr::LOCALHOST, 0, true, move |c| _ = serve(c, &ship))?;
        Ok(MockGame { port: listener.port, _listener: listener })
    }
}

/// One connection from the hub.
fn serve(mut c: TcpStream, ship: &Arc<Mutex<Ship>>) -> io::Result<()> {
    c.set_read_timeout(None)?;
    c.read_exact(&mut [0; PREFACE.len()])?;
    let conn = Conn::new(&c)?;
    conn.send(SETTINGS, 0, 0, &[])?;
    conn.read_loop(&c, &Peer { conn: conn.clone(), ship: ship.clone(), calls: Mutex::default() });
    Ok(())
}

struct Peer {
    conn: Arc<Conn>,
    ship: Arc<Mutex<Ship>>,
    calls: Mutex<HashMap<u32, (String, Vec<u8>)>>, // method, bytes so far
}

const GRPC: [(&str, &str); 2] = [(":status", "200"), ("content-type", "application/grpc")];

impl Handler for Peer {
    fn on_headers(&self, id: u32, headers: Vec<Header>, _end: bool) -> io::Result<()> {
        let find = |name| headers.iter().find(|h| h.0 == name).map_or("", |h| h.1.as_str());
        if find("authorization").strip_prefix("Bearer ") != Some(PASSPHRASE) {
            let refusal = Hpack::encode(&[GRPC[0], GRPC[1], ("grpc-status", "16"), ("grpc-message", "bad passphrase")]);
            return self.conn.send(HEADERS, END_HEADERS | END_STREAM, id, &refusal);
        }
        let method = find(":path").rsplit('/').next().unwrap_or("").to_string();
        self.calls.lock().unwrap().insert(id, (method, Vec::new()));
        Ok(())
    }

    fn on_data(&self, id: u32, data: &[u8], _end: bool) -> io::Result<()> {
        let mut calls = self.calls.lock().unwrap();
        let Some((_, pending)) = calls.get_mut(&id) else { return Ok(()) };
        pending.extend_from_slice(data);
        let Some(msg) = take_message(pending)? else { return Ok(()) };
        let (method, _) = calls.remove(&id).unwrap();
        self.conn.send(HEADERS, END_HEADERS, id, &Hpack::encode(&GRPC))?;
        let reply = match method.as_str() {
            "TelemetryStream" => {
                let (conn, ship) = (self.conn.clone(), self.ship.clone());
                thread::spawn(move || {
                    while !conn.closed() {
                        let frame = ship.lock().unwrap().frame();
                        if conn.send(DATA, 0, id, &wrap(&frame)).is_err() {
                            conn.close();
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                });
                return Ok(());
            }
            "ListTriggerableActions" => schema::encode("ActionList", &json!({ "actions": action_list() })),
            _ => {
                let request = schema::decode("TriggerRequest", &msg)?;
                let status = self.ship.lock().unwrap().trigger(request["action_name"].as_str().unwrap_or(""));
                schema::encode("TriggerResponse", &json!({ "status": status }))
            }
        };
        self.conn.send(DATA, 0, id, &wrap(&reply))?;
        self.conn.send(HEADERS, END_HEADERS | END_STREAM, id, &Hpack::encode(&[("grpc-status", "0")]))
    }
}
