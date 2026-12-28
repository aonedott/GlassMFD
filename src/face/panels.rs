//! The pages that are made of panels, in columns that fill the screen.
use super::Face;
use super::keys::*;
use super::read::*;
use crate::draw::esc;
use serde_json::Value;

pub type Read = fn(&Face) -> String;

pub struct Panel {
    pub title: &'static str,
    pub roomy: bool,
    pub read: Option<Read>,
    pub keys: Vec<Def>,
}

pub const QUANTUM: [&str; 6] = ["Unknown", "Drive off", "Ready", "Aligning", "Traveling", "Cooling down"];

pub fn on_page(id: &str) -> Option<Vec<Panel>> {
    Some(match id {
        "FLT" => vec![flight(), landing(), assists(), quantum(), controls()],
        "WPN" => vec![weapons(), aiming(), scan()],
        "CHAR" => vec![vitals(), comms(), crew()],
        "WARN" => vec![Panel { title: "Warnings", roomy: false, read: Some(super::warnings::page), keys: vec![] }, parts(), systems()],
        "PERF" => vec![
            Panel { title: "Frame rate", roomy: false, read: Some(rate), keys: vec![] },
            Panel { title: "Time per frame", roomy: false, read: Some(frame), keys: vec![] },
            Panel { title: "Server", roomy: true, read: Some(server), keys: vec![] },
            Panel { title: "Connection", roomy: true, read: Some(link), keys: vec![] },
        ],
        _ => return None,
    })
}

fn set(s: &Value) -> &Value {
    &ship_of(s)["flight"]["settings"]
}
/// A setting of the flight computer, for a key.
fn flag(what: &'static str) -> impl Fn(&Value) -> Option<Is> {
    move |s| on(&set(s)[what]["active"])
}
fn gun(what: &'static str) -> impl Fn(&Value) -> Option<Is> {
    move |s| on(&s["weapons"]["settings"][what])
}
fn lit(v: &Value) -> bool {
    v == true
}

/// Most panels have nothing to say outside a ship.
macro_rules! in_ship {
    ($f:expr) => {
        Some(|f: &Face| if ship_of(&f.s).is_object() { $f(f) } else { empty("Take a pilot seat to see this.") })
    };
}

/* ---------- flight ---------- */
fn flight() -> Panel {
    let read: Option<Read> = in_ship!(|f: &Face| {
        let i = &ship_of(&f.s)["flight"]["instruments"];
        let ((speed, unit), v) = (fast(&i["speed"]), |k: &str| i[k].as_f64());
        let g = &i["g_meter"];
        format!("<div class=\"big\">{speed}<small>{unit}</small></div>")
            + &v("heading").map_or(String::new(), tape)
            + &pairs(&[
                ("Above ground", Some(v("radar_altitude").filter(|a| *a != 0.).map_or("--".into(), dist))),
                ("Altitude", v("altitude").map(dist)),
                ("Climb", Some(some(&i["vertical_speed_indicator"], 0) + " m/s")),
                ("G (peak)", g.is_object().then(|| format!("{} ({})", some(&g["current"], 1), some(&g["max"], 1)))),
                ("Air", Some(some(&i["atmospheric_density"], 2) + " kg/m³")),
            ])
            + &bar("Hydrogen", v("hydrogen_fuel"))
            + &bar("Boost", i["boost"]["reserves"].as_f64())
    });
    Panel { title: "Speed and heading", roomy: false, read, keys: vec![scm(), nav(), go("Reset peak G", "v_ifcs_reset_gmeter_max")] }
}

fn landing() -> Panel {
    let keys = vec![
        gear(),
        sw("VTOL", |s| moving(s, "vtol"), "v_vtol_on", "v_vtol_off"),
        lights(),
        sw("Night vision", |s| on(&set(s)["flight_light_amplification"]), "v_light_amplification_on", "v_light_amplification_off"),
        go("Request landing", "v_atc_request"),
        go("Docking", "v_toggle_docking_request"),
    ];
    Panel { title: "Gear and landing", roomy: false, read: None, keys }
}

fn assists() -> Panel {
    let keys = vec![
        sw("Coupled", flag("ifcs_coupled"), "v_ifcs_vector_decoupling_off", "v_ifcs_vector_decoupling_on"),
        sw("G-safe", flag("ifcs_g_safe"), "v_ifcs_gsafe_on", "v_ifcs_gsafe_off"),
        sw("Precision aim", flag("ifcs_esp"), "v_ifcs_toggle_esp", "v_ifcs_toggle_esp"),
        sw("Proximity assist", flag("ifcs_proximity_assist"), "v_ifcs_proximity_assist_on", "v_ifcs_proximity_assist_off"),
        sw("Gravity comp.", flag("ifcs_gravity_compensation"), "v_ifcs_gravity_compensation_on", "v_ifcs_gravity_compensation_off"),
        sw("Wind comp.", flag("ifcs_wind_compensation"), "v_ifcs_wind_compensation_on", "v_ifcs_wind_compensation_off"),
        sw("Stability", flag("ifcs_stability"), "v_ifcs_stability_on", "v_ifcs_stability_off"),
        sw("Speed limiter", flag("ifcs_speed_limiter"), "v_ifcs_speed_limiter_on", "v_ifcs_speed_limiter_off"),
    ];
    Panel { title: "Flight assists", roomy: false, read: None, keys }
}

pub fn quantum() -> Panel {
    let read: Option<Read> = in_ship!(|f: &Face| {
        let v = ship_of(&f.s);
        let q = &v["quantum_travel"];
        if !q.is_object() {
            return empty("This ship has no quantum drive.");
        }
        let state = q["state"].as_u64().unwrap_or(0) as usize;
        let name = QUANTUM.get(state).unwrap_or(&"Unknown");
        let ring = |r: f64, v: &Value| {
            let v = v.as_f64().unwrap_or(0.);
            let piece = |to: f64, color: &str| format!("<path class=\"arc\" d=\"{}\" stroke=\"var({color})\" stroke-width=\"12\" fill=\"none\"/>", arc(r, 0., to));
            piece(359.9, "--key") + &if v > 0.01 { piece(359.9 * v.min(1.), "--accent") } else { String::new() }
        };
        let (spool, ready) = (&q["spool_ratio"], &q["calibration_ratio"]);
        let eta = if state == 4 { format!("<text x=\"150\" y=\"162\" font-size=\"28\" style=\"fill:var(--accent)\">{}</text>", clock(&q["eta_seconds"])) } else { String::new() };
        format!("<svg class=\"dial\" viewBox=\"0 0 300 260\">{}{}<text x=\"150\" y=\"{}\" font-size=\"26\" font-weight=\"600\">{name}</text>{eta}</svg>", ring(118., spool), ring(98., ready), if state == 4 { 128 } else { 137 })
            + &pairs(&[
                ("Destination", Some(text(&q["destination"]["display_name"]).unwrap_or("None set").into())),
                ("Distance", q["remaining_distance_m"].as_f64().map(dist)),
                ("Spool (outer)", Some(pct(spool.as_f64()))),
                ("Calibration (inner)", Some(pct(ready.as_f64()))),
            ])
            + &bar("Quantum fuel", v["flight"]["instruments"]["quantum_fuel"].as_f64())
    });
    Panel { title: "Quantum", roomy: false, read, keys: vec![seat_key("Quantum mode", "v_set_quantum_mode", 8), go("Engage / stop", "v_toggle_qdrive_engagement"), go("Star map", "v_starmap")] }
}

fn controls() -> Panel {
    let read: Option<Read> = Some(|f| {
        let f = set(&f.s);
        if !f.is_object() {
            return String::new();
        }
        let line = |name, k: &str| (name, on_off(&f[k]), lit(&f[k]));
        in_rows(&[
            line("Advanced HUD in SCM", "advanced_hud_enabled_scm"),
            line("Advanced HUD in NAV", "advanced_hud_enabled_nav"),
            line("HUD labels", "advanced_hud_labels"),
            line("Course prediction", "course_prediction"),
            line("Space brake boosts", "ifcs_spacebreak_enables_boost"),
            line("Boost turns G-safe off", "ifcs_g_safe_disabled_by_boost"),
        ])
    });
    let hud = |s: &Value| on(&set(s)[if mode(s, 1) == Some(Is::On) { "advanced_hud_enabled_nav" } else { "advanced_hud_enabled_scm" }]);
    let keys = vec![
        sw("Advanced HUD", hud, "v_flight_advanced_hud_on", "v_flight_advanced_hud_off"),
        sw("IFCS core", flag("ifcs_core"), "v_ifcs_core_on", "v_ifcs_core_off"),
        sw("Command behavior", flag("ifcs_command_behaviour"), "v_ifcs_command_on", "v_ifcs_command_off"),
        go("Throttle mode", "v_ifcs_throttle_swap_mode"),
    ];
    Panel { title: "HUD and controls", roomy: false, read, keys }
}

/* ---------- weapons ---------- */
fn operator(s: &Value) -> i64 {
    s["actor"]["state"]["operator_mode"].as_i64().unwrap_or(0)
}
fn mode_name(s: &Value) -> Option<String> {
    MODES.get(operator(s) as usize).map(|m| m.to_string())
}

fn weapons() -> Panel {
    let read: Option<Read> = Some(|f| {
        let w = &f.s["weapons"];
        if !w.is_object() {
            return empty("Weapon data shows when you have weapon controls.");
        }
        let guns = list(&w["weapons"]);
        let line = |g: &Value| {
            let ready = lit(&g["ready_to_fire"]);
            let name = format!("{}{}", if lit(&g["contained_in_preset"]) { "▸ " } else { "" }, g["name"].as_str().unwrap_or(""));
            row(&name, if ready { "Ready" } else if lit(&g["is_powered"]) { "Not ready" } else { "Off" }, if ready { "up" } else { "" })
        };
        pairs(&[("Group", Some(text(&w["preset_name"]).unwrap_or("None").into())), ("Ready", Some(format!("{} of {}", guns.iter().filter(|g| lit(&g["ready_to_fire"])).count(), guns.len())))])
            + &format!("<div class=\"rows\">{}</div>", guns.iter().map(line).collect::<String>())
            + &if operator(&f.s) == 5 { hint("Missile counts and locks aren't sent to other apps.") } else { String::new() }
    });
    let gimbals = |s: &Value| s["weapons"]["settings"].is_object().then(|| if lit(&s["weapons"]["settings"]["gimbals_locked"]) { Is::Off } else { Is::On });
    let keys = vec![
        sw("Weapon power", |s| on(&ship_of(s)["power"]["weapons"]), "v_power_set_weapons_on", "v_power_set_weapons_off"),
        seat_key("Guns", "v_set_guns_mode", 3),
        sw("Gimbals", gimbals, "v_weapon_gimbals_state_set_unlocked", "v_weapon_gimbals_state_set_locked").words("Locked", "Free"),
        sw("Staggered fire", gun("staggered_fire"), "v_weapon_staggered_fire_on", "v_weapon_staggered_fire_off"),
    ];
    Panel { title: "Weapons", roomy: false, read, keys }
}

/// How many decoys (1) or noise pods (2) are left.
pub fn rounds(s: &Value, kind: i64) -> i64 {
    list(&s["weapons"]["countermeasures"]).iter().filter(|c| c["type"] == kind).filter_map(|c| c["amount"].as_i64()).sum()
}

fn aiming() -> Panel {
    let read: Option<Read> = Some(|f| {
        let w = &f.s["weapons"];
        if !w.is_object() {
            return String::new();
        }
        let s = &w["settings"];
        let single = &s["use_single_pips"];
        pairs(&[("Decoys", Some(num(rounds(&f.s, 1) as f64, 0))), ("Noise", Some(num(rounds(&f.s, 2) as f64, 0)))])
            + &if s.is_object() { in_rows(&[("Single PIP", on_off(single), lit(single))]) } else { String::new() }
    });
    let keys = vec![
        sw("PIP position", gun("use_lag_pips"), "v_weapon_pip_set_lag", "v_weapon_pip_set_lead").words("Lead", "Lag"),
        go("PIP grouping", "v_weapon_pip_combination_type_toggle"),
        sw("Fade PIPs", gun("use_fading_pips"), "v_weapon_pip_fade_on", "v_weapon_pip_fade_off"),
        sw("Precision lines", gun("precision_lines"), "v_weapon_pip_prec_line_on", "v_weapon_pip_prec_line_off"),
        sw("Large symbols", gun("magnified_ui"), "v_weapon_ui_scale_on", "v_weapon_ui_scale_off"),
    ];
    Panel { title: "Decoys and aiming marks", roomy: true, read, keys }
}

fn scan() -> Panel {
    let read: Option<Read> = in_ship!(|f: &Face| {
        let (v, e) = (ship_of(&f.s), &f.s["actor"]["environment"]);
        let warning = v["annunciators"]["radr"].as_i64().unwrap_or(0);
        let sensors = lit(&v["power"]["sensors"]);
        let known = |t: String| e.is_object().then_some(t);
        in_rows(&[
            ("Operator mode", mode_name(&f.s), operator(&f.s) == 6),
            ("Radar", v["power"].is_object().then(|| if sensors { "On" } else { "Off" }.into()), sensors),
            ("Radar warning", (warning > 0).then(|| if warning > 2 { "Yes" } else { "No" }.into()), false),
            ("Outside", known(some(&e["external_temperature"], 0) + " °C"), false),
            ("Radiation", known(some(&e["ambient_radiation_rate"], 2)), false),
            ("Air", known(air(e).into()), false),
        ]) + &hint("Targets, contacts and scan results aren't sent to other apps. They show on the ship's own screens.")
    });
    let keys = vec![
        seat_key("Scanning", "v_set_scan_mode", 6),
        go("Scan", "v_scanning_trigger_scan").hold(LET_GO),
        go("Radar ping", "v_invoke_ping").hold("Hold for a stronger ping"),
        go("Narrow focus", "v_inc_scan_focus_level"),
        go("Widen focus", "v_dec_scan_focus_level"),
        go("Hail target", "v_target_hail"),
    ];
    Panel { title: "Target and scanning", roomy: false, read, keys }
}
fn air(e: &Value) -> &'static str {
    if lit(&e["breathable_atmosphere"]) { "Breathable" } else { "Not safe" }
}

/* ---------- crew ---------- */
fn vitals() -> Panel {
    let read: Option<Read> = Some(|f| {
        let a = &f.s["actor"];
        if !a.is_object() {
            return empty("Your character shows here once you spawn.");
        }
        let (v, s, e) = (&a["vitals"], &a["state"], &a["environment"]);
        [("Health", "health"), ("Oxygen", "oxygen"), ("Food", "hunger"), ("Water", "thirst")].map(|(n, k)| bar(n, ratio(&v[k]))).concat()
            + &pairs(&[
                ("Pulse", Some(some(&v["heart_rate"], 0) + " bpm")),
                ("Outside", Some(some(&e["external_temperature"], 0) + " °C")),
                ("Air", Some(air(e).into())),
                ("Balance", Some(some(&s["uec_balance"], 0))),
                ("CrimeStat", s["crime_stat"].as_i64().map(|c| c.to_string())),
            ])
    });
    let keys = [("mobiGlas", "mobiglas"), ("Star map", "v_starmap"), ("Flashlight", "toggle_flashlight"), ("Helmet", "toggleEquipHelmet"), ("Wipe visor", "visor_wipe"), ("Wave", "emote_wave"), ("Salute", "emote_salute")];
    Panel { title: "You", roomy: false, read, keys: keys.map(|(l, n)| go(l, n)).into() }
}

fn comms() -> Panel {
    let read: Option<Read> = Some(|f| {
        let a = &f.s["actor"]["state"];
        if !a.is_object() {
            return String::new();
        }
        let (l, c) = (&a["location"], &a["tracked_contract"]["details"]);
        let places = list(&l["hierarchy"]);
        let near: Vec<_> = places.iter().enumerate().map(|(i, p)| (if i + 1 == places.len() { "You are at" } else if i > 0 { "Near" } else { "System" }, p["display_name"].as_str().map(String::from), false)).collect();
        let safe = lit(&l["armistice_zone"]);
        let contract = if c.is_object() {
            let t = |v: &Value| esc(v.as_str().unwrap_or(""));
            format!("<div><b>{} ({}/{})</b><p>{}</p></div>", t(&c["title"]), c["objectives_completed"], c["objectives_total"], t(&c["current_objective"]["text"]))
        } else {
            String::new()
        };
        let law = rows(&[("Law", Some(text(&l["jurisdiction"]["display_name"]).unwrap_or("None").into()), false), ("Armistice zone", Some(if safe { "Yes" } else { "No" }.into()), safe)]);
        format!("<div class=\"rows\">{}{law}</div>{contract}", rows(&near)) + &hint("The contact list and incoming calls aren't sent to other apps.")
    });
    let keys = [("Landing request", "v_atc_request"), ("Loading area", "v_atc_loading_area_request"), ("Docking", "v_toggle_docking_request"), ("Hail target", "v_target_hail"), ("FOIP channel", "foip_cyclechannel")];
    Panel { title: "Location and comms", roomy: false, read, keys: keys.map(|(l, n)| go(l, n)).into() }
}

fn crew() -> Panel {
    let read: Option<Read> = Some(|f| {
        let (a, t) = (&f.s["actor"]["state"], &f.s["turret"]);
        if !a.is_object() {
            return String::new();
        }
        let role = a["crew_role"].as_u64().and_then(|r| ["None", "Pilot", "Gunner", "Crew"].get(r as usize)).unwrap_or(&"None");
        in_rows(&[
            ("Seat", Some(text(&a["seat_name"]).unwrap_or("None").into()), false),
            ("Role", Some(role.to_string()), false),
            ("Operator mode", mode_name(&f.s), operator(&f.s) > 1),
            ("Turret night vision", t.is_object().then(|| if lit(&t["light_amplification"]) { "On" } else { "Off" }.into()), false),
        ])
    });
    let keys = vec![
        seat_key("Flight", "v_set_flight_mode", 2),
        seat_key("Guns", "v_set_guns_mode", 3),
        seat_key("Quantum", "v_set_quantum_mode", 8),
        seat_key("Scanning", "v_set_scan_mode", 6),
        seat_key("Mining", "v_set_mining_mode", 7),
        seat_key("Salvage", "v_set_salvage_mode", 11),
        seat_key("Refueling", "v_set_refuel_mode", 9),
        go("Previous mode", "v_operator_mode_cycle_back"),
        go("Next mode", "v_operator_mode_cycle_forward"),
        go("Remote turret 1", "v_enter_remote_turret_1"),
        go("Remote turret 2", "v_enter_remote_turret_2"),
        go("Remote turret 3", "v_enter_remote_turret_3"),
    ];
    Panel { title: "Seat and crew", roomy: false, read, keys }
}

/* ---------- beside the warnings ---------- */
fn parts() -> Panel {
    let read: Option<Read> = in_ship!(|f: &Face| {
        let (d, s) = (&ship_of(&f.s)["doors"], &ship_of(&f.s)["flight"]["state"]);
        let word = |v: &Value, l: [&'static str; 3]| v.as_u64().and_then(|n| l.get(n as usize).copied()).unwrap_or(l[0]);
        let out = |k: &str| s[k].as_u64().filter(|n| *n > 0).map(|n| ["Not fitted", "In", "Moving", "Out", "Moving"].get(n as usize).unwrap_or(&"Not fitted").to_string());
        let doors = d.is_object().then(|| format!("{}, {}", word(&d["open_state"], ["Unknown", "Open", "Closed"]), word(&d["lock_state"], ["unknown", "unlocked", "locked"])));
        in_rows(&[("Doors", doors, false), ("Landing gear", out("gear"), false), ("VTOL", out("vtol"), false), ("Wings", out("transformation"), false)])
            + &hint("Health, wear and heat of single parts, and Repair All, aren't open to other apps.")
    });
    Panel { title: "Doors and moving parts", roomy: true, read, keys: vec![go("Flight ready", "v_flightready"), gear(), go("Open doors", "v_open_all_doors"), go("Close doors", "v_close_all_doors")] }
}

fn systems() -> Panel {
    let read: Option<Read> = in_ship!(|f: &Face| {
        let v = ship_of(&f.s);
        let lines: String = super::ship::systems(v).map(|(n, kind, word)| row(n, word, kind)).collect();
        bar_low("Hull", v["health"].as_f64(), 0.4) + &format!("<div class=\"rows\">{lines}</div>")
    });
    Panel { title: "Systems", roomy: false, read, keys: vec![] }
}

/* ---------- performance ---------- */
fn debug(f: &Face) -> Option<&Value> {
    Some(&f.s["game"]["debug"]).filter(|d| d.is_object())
}
fn millis(v: &Value) -> Option<String> {
    v.as_f64().map(|v| num(v, 1) + " ms")
}

pub fn rate(f: &Face) -> String {
    let Some(d) = debug(f) else { return empty("In Star Citizen, open Options, then Comms, FOIP, VR &#38; Head Tracking, and set <b>Game Telemetry Debug Info</b> to Yes.") };
    let big = format!("<div class=\"big\">{}<small>fps</small></div>", some(&d["fps"], 0));
    let n = f.perf.len();
    if n < 2 {
        return big;
    }
    // The line starts at the left and fills the width from the first readings on.
    let (least, most) = f.perf.iter().fold((f64::MAX, 0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    let top = most.max(30.) * 1.1;
    let line: Vec<String> = f.perf.iter().enumerate().map(|(i, v)| format!("{:.1} {:.1}", i as f64 * 400. / (n - 1) as f64, 80. - v / top * 80.)).collect();
    let time = if n < 120 { format!("{n} seconds") } else { "two minutes".into() };
    big + &format!(
        "<div class=\"plot\"><svg class=\"graph\" viewBox=\"0 0 400 80\" preserveAspectRatio=\"none\"><path d=\"M{}\"/></svg><p class=\"hint\">Last {time}: lowest {}, highest {} fps</p></div>",
        line.join("L"), num(least, 0), num(most, 0)
    )
}

fn frame(f: &Face) -> String {
    let Some(d) = debug(f) else { return String::new() };
    let mut parts: Vec<(&str, f64)> = [("Main thread", "main_thread_ms"), ("Render thread", "render_thread_ms"), ("Graphics card", "gpu_ms")].iter().filter_map(|(n, k)| Some((*n, d[*k].as_f64().filter(|t| *t != 0.)?))).collect();
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let whole = d["frame_time_ms"].as_f64().filter(|t| *t != 0.);
    let bars: String = parts.iter().map(|(n, t)| format!("<div class=\"bar\"><span>{n}</span><u><b style=\"width:{}%\"></b></u><span>{} ms</span></div>", part(t / whole.unwrap_or(*t)), num(*t, 1))).collect();
    let (used, all) = (d["vram"]["used_mb"].as_f64().unwrap_or(0.), d["vram"]["budget_mb"].as_f64().unwrap_or(0.));
    let memory = if all > 0. { bar_low("Video mem", Some(used / all), 0.) + &hint(&format!("{} of {} GB video memory", num(used / 1024., 1), num(all / 1024., 1))) } else { String::new() };
    pairs(&[("Whole frame", millis(&d["frame_time_ms"])), ("Slowest part", parts.first().map(|p| p.0.into()))]) + &bars + &memory
}

fn server(f: &Face) -> String {
    let Some(d) = debug(f) else { return String::new() };
    let s = &d["server"];
    if !s.is_object() {
        return hint("No server readings right now.");
    }
    let shard = text(&d["shard_name"]).or(text(&d["shard_id"])).map_or(String::new(), |n| format!("<p class=\"hint\" style=\"overflow-wrap:anywhere\">Shard: {}</p>", esc(n)));
    pairs(&[("Server rate", Some(some(&s["fps"], 0) + " fps")), ("Slowest frame", millis(&s["max_frame_time_ms"])), ("Hitches", Some(some(&s["hitch_count"], 0)))]) + &shard
}

fn link(f: &Face) -> String {
    let Some(d) = debug(f) else { return String::new() };
    let n = &d["network"];
    if !n.is_object() {
        return hint("No connection readings right now.");
    }
    let rate = |v: &Value| v.as_f64().map(|b| if b >= 1e6 { num(b / 1e6, 1) + " Mbit/s" } else { num(b / 1e3, 0) + " kbit/s" });
    pairs(&[
        ("Ping", Some(some(&n["ping_ms"], 0) + " ms")),
        ("Packet loss", Some(some(&n["packet_loss_percent"], 1) + "%")),
        ("Down", rate(&n["bits_per_second_in"])),
        ("Up", rate(&n["bits_per_second_out"])),
    ])
}

/* ---------- columns ---------- */
/// The fewest readings at which a page made of panels is as short as can be: which panels stand in which column, and how tall that is.
fn split(tall: &[f32], most: f32) -> Vec<Vec<usize>> {
    let (mut out, mut sum) = (vec![vec![]], 0.);
    for (i, t) in tall.iter().enumerate() {
        if sum > 0. && sum + t > most {
            out.push(vec![]);
            sum = 0.;
        }
        out.last_mut().unwrap().push(i);
        sum += t;
    }
    out
}

impl Face {
    /// Puts panels in the number of columns that makes the page shortest, and gives that height. With a height to fit in,
    /// it stops at the first number that does, because fewer columns are easier to read.
    pub(super) fn pack(&mut self, board: usize, panels: &[usize], w: f32, h: f32) -> f32 {
        const GAP: f32 = 10.;
        let mut best: Option<(f32, Vec<Vec<usize>>)> = None;
        for n in 1..=panels.len() {
            let each = (w - GAP * (n - 1) as f32) / n as f32;
            if n > 1 && each < 270. {
                break;
            }
            self.columns(board, &[panels.to_vec()], &format!("flex:0 0 {each}px;align-self:start"));
            self.even(board);
            self.doc.settle();
            let tall: Vec<f32> = panels.iter().map(|&p| (self.doc.tall(p) / self.doc.scale).round() + GAP).collect();
            // The panels keep their order, so the best split is found by raising the height until n columns are enough.
            let mut sums: Vec<f32> = (0..tall.len()).flat_map(|a| tall[a..].iter().scan(0., |s, t| { *s += t; Some(*s) }).collect::<Vec<_>>()).collect();
            sums.sort_by(f32::total_cmp);
            let least = tall.iter().copied().fold(0., f32::max);
            let most = sums.into_iter().find(|&s| s >= least && split(&tall, s).len() <= n).unwrap_or(f32::MAX);
            if best.as_ref().is_none_or(|b| most < b.0 - 1.) {
                best = Some((most, split(&tall, most)));
            }
            if h > 0. && best.as_ref().unwrap().0 <= h {
                break; // fewer columns are easier to read
            }
        }
        let (most, sets) = best.unwrap();
        let sets: Vec<Vec<usize>> = sets.into_iter().map(|s| s.into_iter().map(|i| panels[i]).collect()).collect();
        self.columns(board, &sets, "");
        self.even(board);
        most
    }

    fn columns(&mut self, board: usize, sets: &[Vec<usize>], style: &str) {
        let old = self.doc.kids(board);
        for (i, set) in sets.iter().enumerate() {
            let c = old.get(i).copied().unwrap_or_else(|| self.doc.add_to(board, "<div class=\"stackcol\"></div>")[0]);
            self.doc.set(c, "style", style);
            if self.doc.kids(c) != *set {
                set.iter().for_each(|&p| self.doc.move_to(p, c));
            }
        }
        old.iter().skip(sets.len()).for_each(|&c| self.doc.remove(c));
    }
}
