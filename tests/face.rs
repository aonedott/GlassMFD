//! The panel that is drawn without Edge: what it shows, what touches on it do, and that painting only what changed is enough.
use glasspit::draw::{Area, Canvas, TOP};
use glasspit::face::{Ask, Face};
use serde_json::{Map, Value, json};

const W: i32 = 700;
const H: i32 = 760;

fn state(n: usize) -> Value {
    let n = n as f64;
    json!({
        "link": { "status": "live", "message": "", "demo": true, "actions": 1 },
        "vehicle": { "state": {
            "class_name": "ANVL_Hornet_F7C_Mk2", "name": "Anvil F7C Hornet Mk II", "health": 0.93, "lights_enabled": true, "master_mode": { "mode": 2 },
            "shields": { "level": 0.7 - n * 0.01, "faces": [0.9, 1.0 - n * 0.03, 0.2, 0.6] },
            "power": { "shield_generators": true, "shield_emitters": false }, "doors": { "open_state": 1, "lock_state": 2 }, "annunciators": { "pwr": 1, "cool": 3, "hit": 5 },
            "flight": { "state": { "gear": 1 }, "instruments": { "speed": 180.0 + n * 7.0, "heading": 355.0 + n, "vertical_speed_indicator": -12.0, "radar_altitude": 12345.0, "hydrogen_fuel": 0.8, "g_meter": { "current": 1.0 + n / 10.0 } } }
        } },
        "actor": { "state": { "operator_mode": 2 } },
        "weapons": { "weapons": [{ "ready_to_fire": true }, { "ready_to_fire": false }], "countermeasures": [{ "type": 1, "amount": 48 }] }
    })
}

fn prefs(skin: &str, count: i32, page: &str) -> Map<String, Value> {
    json!({ "skin": skin, "count": count, "pages": [page, page, page] }).as_object().unwrap().clone()
}

fn face(skin: &str) -> Face {
    let mut f = Face::new(prefs(skin, -1, "SHIP"));
    let action = |name: &str| json!({ "action_name": name, "category": "spaceship_general", "holdable": name == "v_invoke_ping" });
    let all: Vec<Value> = ["v_lights_on", "v_lights_off", "v_open_all_doors", "v_invoke_ping", "silence_warnings"].map(action).into();
    f.actions(&json!({ "actions": all }));
    f.resize(W, H, 1.0);
    f.update(state(0));
    f.asks();
    f
}

fn draw(f: &mut Face, px: &mut [u32]) -> i64 {
    f.draw(&mut Canvas { px, at: Area { l: 0, t: 0, r: W, b: H } }).iter().map(|a| a.size()).sum()
}

fn key(f: &Face, label: &str) -> (f32, f32) {
    let k = f.doc.find(TOP, |d, n| d.name(n) == "button" && d.says(n).starts_with(label))[0];
    let p = f.doc.place(k);
    (p.x + p.w / 2.0, p.y + p.h / 2.0)
}

fn tap(f: &mut Face, (x, y): (f32, f32)) -> Vec<Ask> {
    f.down(1, x, y);
    f.up(1, x, y);
    f.asks()
}

#[test]
fn shows_the_ship() {
    let mut f = face("hornet");
    draw(&mut f, &mut vec![0; (W * H) as usize]);
    let says = f.doc.says(TOP);
    for part in ["Shields70%", "Front90%", "Left20%", "Hull93%", "180 m/s", "355", "Climb▼ 12", "12.3 km", "Guns ready1 of 2", "Decoys48", "SCM Flight", "CoolingCaution", "HitsCritical"] {
        assert!(says.contains(part), "no {part} in {says}");
    }
    // The whole page fits, and its parts lie beside each other in the window.
    let over = f.doc.place(f.doc.by_class(TOP, "over").unwrap());
    assert!(over.x >= 0.0 && over.x + over.w <= W as f32 && over.y + over.h <= H as f32, "{over:?}");
}

#[test]
fn painting_changes_is_enough() {
    for skin in ["hornet", "zeus", "talon", "plain"] {
        let mut f = face(skin);
        let mut px = vec![0u32; (W * H) as usize];
        assert_eq!(draw(&mut f, &mut px), (W * H) as i64);
        assert_eq!(draw(&mut f, &mut px), 0, "nothing new, nothing painted");
        for n in 1..20 {
            f.update(state(n));
            let painted = draw(&mut f, &mut px);
            assert!(painted > 0 && painted < (W * H) as i64 / 2, "{painted} pixels");
        }
        let mut all = vec![0u32; px.len()];
        f.doc.repaint();
        draw(&mut f, &mut all);
        // The soft edge of a line can come out a little different when only a part of it is painted.
        let far = px.iter().zip(&all).filter(|(a, b)| a.to_le_bytes().iter().zip(b.to_le_bytes()).any(|(a, b)| a.abs_diff(b) > 40)).count();
        assert_eq!(far, 0, "{skin}");
    }
}

#[test]
fn touches() {
    let mut f = face("hornet");
    let mut px = vec![0u32; (W * H) as usize];
    draw(&mut f, &mut px);
    let (lights, doors, gear) = (key(&f, "Lights"), key(&f, "Open doors"), key(&f, "Landing gear"));
    assert_eq!(tap(&mut f, lights), [Ask::action("v_lights_off", 0)]);
    assert_eq!(tap(&mut f, gear), [], "the game doesn't offer this one");
    assert_eq!(tap(&mut f, doors), [], "a tap isn't enough for the doors");
    f.down(2, doors.0, doors.1);
    f.held();
    assert_eq!(f.asks(), []);
    std::thread::sleep(std::time::Duration::from_millis(720));
    f.held();
    f.up(2, doors.0, doors.1);
    assert_eq!(f.asks(), [Ask::action("v_open_all_doors", 0)], "once is enough");
    // A serious warning makes the edge of the whole screen flash, which fingers go through.
    let mut hit = state(0);
    hit["vehicle"]["state"]["health"] = json!(0.1);
    f.update(hit.clone());
    std::thread::sleep(std::time::Duration::from_millis(320));
    f.update(hit);
    f.held();
    assert!(f.doc.says(TOP).contains("Hull critical"), "{}", f.doc.says(TOP));
    assert!(f.doc.value(f.doc.by_id("warnEdge").unwrap(), "hidden").is_none(), "it flashes");
    assert!(tap(&mut f, lights).contains(&Ask::action("v_lights_off", 0)));
    // A swipe goes to the next page, and one that starts on a key doesn't press it.
    f.down(3, lights.0, lights.1);
    f.up(3, lights.0 - 120.0, lights.1);
    let saved = |f: &mut Face| matches!(&f.asks()[..], [Ask::Post(p, v)] if p == "prefs" && v["pages"][0] == f.page(0));
    assert!(saved(&mut f) && f.page(0) == "FLT");
    f.down(3, 200.0, 300.0);
    f.up(3, 330.0, 300.0);
    assert!(saved(&mut f) && f.page(0) == "SHIP");
}

#[test]
fn power() {
    let mut f = Face::new(prefs("hornet", -1, "PWR"));
    let all: Vec<Value> = ["power_reset", "power_weapons_up", "power_shields_down", "power_shields_min"].map(|n| json!({ "action_name": n, "category": "spaceship_power" })).into();
    f.actions(&json!({ "actions": all }));
    f.resize(W, H, 1.0);
    f.update(state(0));
    let mut px = vec![0u32; (W * H) as usize];
    draw(&mut f, &mut px);
    f.asks();
    let says = f.doc.says(TOP);
    for part in ["8.3KIR max", "/ 18pips free", "ShieldsOn", "NAV only", "2 × AllStop"] {
        assert!(says.contains(part), "no {part} in {says}");
    }
    let tracks = f.doc.find(TOP, |d, n| d.value(n, "class").is_some_and(|c| c.starts_with("track")));
    let (shields, coolers) = (f.doc.place(tracks[2]), f.doc.place(tracks[6]));
    // Two pips down: the presses go out one after the other.
    let (x, y) = (shields.x + shields.w / 2.0, shields.y + shields.h - 60.0);
    f.down(1, x, y);
    f.moved(1, x, y + 85.0);
    f.up(1, x, y + 85.0);
    let down = Ask::action("power_shields_down", 0);
    assert_eq!(f.asks(), [down.clone()]);
    f.answered(&down, Some(json!({ "ok": true, "text": "" })));
    assert_eq!(f.asks(), [down.clone()]);
    f.answered(&down, Some(json!({ "ok": true, "text": "" })));
    assert_eq!(f.asks(), []);
    let (x, y) = (coolers.x + coolers.w / 2.0, coolers.y + coolers.h - 5.0);
    assert_eq!(tap(&mut f, (x, y)), [], "the game has no key for these");
    // Another cooler, and back to the one it had.
    let place = f.doc.find(TOP, |d, n| d.name(n) == "button" && d.value(n, "data-do").is_some_and(|v| v.starts_with("fit cooler")))[0];
    let at = f.doc.place(place);
    assert_eq!(tap(&mut f, (at.x + 9.0, at.y + 9.0)), []);
    draw(&mut f, &mut px);
    assert!(f.doc.says(TOP).contains("Now: Bracer (stock)."));
    // The list is longer than the window, and a finger moves it.
    f.down(1, 350.0, 600.0);
    f.moved(1, 350.0, 200.0);
    f.moved(1, 350.0, 50.0);
    f.up(1, 350.0, 50.0);
    draw(&mut f, &mut px);
    let nothing = key(&f, "Nothing fitted");
    let asks = tap(&mut f, nothing);
    assert_eq!(asks, [Ask::Post("loadout".into(), json!({ "ship": "ANVL_Hornet_F7C_Mk2", "fit": { "cooler0": "" } }))]);
    draw(&mut f, &mut px);
    let says = f.doc.says(TOP);
    assert!(says.contains("Nothing fitted") && !says.contains("Now:"), "{says}");
}

#[test]
fn mining() {
    let mut f = Face::new(prefs("hornet", -1, "MINE"));
    f.resize(W, 1100, 1.0);
    let mut s = state(0);
    s["position"] = json!({ "body": "Stanton2b" });
    f.update(s);
    let mut px = vec![0u32; (W * 1100) as usize];
    let mut draw = |f: &mut Face| _ = f.draw(&mut Canvas { px: &mut px, at: Area { l: 0, t: 0, r: W, b: 1100 } });
    draw(&mut f);
    assert!(f.doc.says(TOP).contains("Here: Daymar"));
    if f.doc.says(TOP).contains("Look up a number") {
        let k = key(&f, "Look up a number");
        tap(&mut f, k);
        draw(&mut f);
    }
    for d in ["4", "2", "5", "5"] {
        let k = key(&f, d);
        tap(&mut f, k);
    }
    let says = f.doc.says(TOP);
    assert!(says.contains("SiliconFound here") && says.contains("4,255"), "{says}");
    draw(&mut f);
    let k = key(&f, "Silicon");
    tap(&mut f, k);
    assert!(f.doc.says(TOP).contains("Silicon rocks"));
    f.asks();
    draw(&mut f);
    let k = key(&f, "Hand");
    assert!(matches!(&tap(&mut f, k)[..], [Ask::Post(p, v)] if p == "prefs" && v["mining"] == 2));
    assert!(f.doc.says(TOP).contains("Hadanite"));
}

#[test]
fn every_style_and_size() {
    for (i, skin) in ["lightning", "paladin", "gladius", "sabre", "avenger", "mole", "mustang", "ares", "spirit", "cutlass", "caterpillar", "buccaneer", "wolf", "guardian", "guardianmx", "starlancer", "m80", "m60", "aurora", "constellation", "perseus", "defender", "santokyai", "khartual", "railen", "ship"].iter().enumerate() {
        let mut f = Face::new(prefs(skin, [-1, 0, 3][i % 3], ["SHIP", "PWR", "MINE", "LOG"][i % 4]));
        for (w, h) in [(1280, 720), (240, 240), (600, 1024)] {
            f.resize(w, h, 1.0 + (i % 2) as f32 / 2.0);
            f.update(state(i));
            let mut px = vec![0u32; (w * h) as usize];
            f.draw(&mut Canvas { px: &mut px, at: Area { l: 0, t: 0, r: w, b: h } });
            assert!(px.iter().all(|p| p >> 24 == 255), "{skin} {w} {h}: a hole in the picture");
        }
    }
}

#[test]
fn settings() {
    use glasspit::face::forms::Press;
    let mut calm = prefs("hornet", -1, "SHIP");
    calm.insert("warnings".into(), json!({ "on": false })); // their bar covers the title
    let mut f = Face::new(calm);
    f.resize(W, H, 1.0);
    f.update(state(0));
    f.asks();
    f.answered(&Ask::Get("me".into()), Some(json!({ "role": "pc" })));
    let mut px = vec![0u32; (W * H) as usize];
    draw(&mut f, &mut px);
    let near = |f: &mut Face, what: &str| {
        draw(f, &mut vec![0; (W * H) as usize]);
        let n = f.doc.find(TOP, |d, n| d.value(n, "data-do") == Some(what)).pop().unwrap_or_else(|| panic!("no {what}"));
        let v = f.doc.scroller(n).unwrap();
        let y = f.doc.scroll(v).1 + f.doc.place(n).y - f.doc.place(v).y - 90.0;
        f.doc.scroll_to(v, 0.0, y);
        draw(f, &mut vec![0; (W * H) as usize]);
        let p = f.doc.place(n);
        (p.x + 12.0, p.y + 12.0)
    };
    let title = f.doc.place(f.doc.by_class(TOP, "title").unwrap());
    assert_eq!(tap(&mut f, (title.x + 90.0, title.y + 20.0)), []);
    draw(&mut f, &mut px);
    let at = key(&f, "Settings");
    let get = Ask::Get("settings".into());
    assert_eq!(tap(&mut f, at), std::slice::from_ref(&get));
    f.answered(&get, Some(json!({ "has_passphrase": false, "demo": true, "lan": false, "power_keys": false, "locate": false, "read_screen": false, "history": true, "devices": [] })));
    // Writing, with fingers and with a keyboard.
    let at = near(&mut f, "write pass");
    tap(&mut f, at);
    assert!(f.typing());
    draw(&mut f, &mut px);
    let at = key(&f, "q");
    tap(&mut f, at);
    f.typed(Press::Char('Z'));
    f.typed(Press::Back);
    f.paste("-7\n");
    assert!(f.doc.says(TOP).contains("•••"));
    f.typed(Press::Enter);
    assert!(!f.typing());
    let at = near(&mut f, "toggle lan");
    tap(&mut f, at);
    let at = near(&mut f, "choose skin");
    tap(&mut f, at);
    draw(&mut f, &mut px);
    let at = key(&f, "Sabre");
    tap(&mut f, at);
    assert_eq!(f.doc.value(TOP, "data-look"), Some("sabre"), "looked at before it is saved");
    let at = near(&mut f, "save");
    let asks = tap(&mut f, at);
    assert!(matches!(&asks[0], Ask::Post(p, v) if p == "prefs" && v["skin"] == "sabre"));
    assert_eq!(asks[1..], [Ask::Post("settings".into(), json!({ "lan": true, "passphrase": "q-7" }))]);
}

#[test]
fn own_pages() {
    let mut f = Face::new(prefs("hornet", 1, "OWN1"));
    f.resize(W, H, 1.0);
    f.update(state(0));
    f.asks();
    let item = |id: &str, x: i32, y: i32| json!({ "id": id, "x": x, "y": y, "w": 1, "h": 1 });
    f.answered(&Ask::Get("pages".into()), Some(json!({ "pages": [{ "id": "OWN1", "name": "Mine", "tag": "MINE", "cols": 4, "items": [item("speed", 0, 0), item("heading", 1, 0)] }] })));
    let mut px = vec![0u32; (W * H) as usize];
    draw(&mut f, &mut px);
    assert!(f.doc.says(TOP).contains("355"), "{}", f.doc.says(TOP));
    let title = f.doc.place(f.doc.by_class(TOP, "title").unwrap());
    tap(&mut f, (title.x + title.w / 2.0, title.y + 20.0));
    draw(&mut f, &mut px);
    let near = |f: &mut Face, what: &str| {
        draw(f, &mut vec![0; (W * H) as usize]);
        let p = f.doc.place(f.doc.find(TOP, |d, n| d.value(n, "data-do").is_some_and(|v| v.starts_with(what))).pop().unwrap_or_else(|| panic!("no {what}")));
        (p.x + p.w / 2.0, p.y + p.h / 2.0)
    };
    let tile = |f: &mut Face, n: usize| {
        draw(f, &mut vec![0; (W * H) as usize]);
        f.doc.place(f.doc.find(TOP, |d, n| d.value(n, "class").is_some_and(|c| c.split(" ").any(|c| c == "tile")))[n])
    };
    let saved = |f: &mut Face| {
        std::thread::sleep(std::time::Duration::from_millis(450));
        f.held();
        let sent = f.asks().into_iter().find_map(|a| match a { Ask::Post(p, v) if p == "page" => Some(v), _ => None }).expect("nothing is saved");
        f.answered(&Ask::Post("page".into(), sent.clone()), Some(json!({ "ok": true })));
        sent["items"].as_array().unwrap().iter().map(|i| (i["id"].as_str().unwrap().to_string(), ["x", "y", "w", "h"].map(|k| i[k].as_i64().unwrap()))).collect::<Vec<_>>()
    };
    let spot = |id: &str, at: [i64; 4]| (id.to_string(), at);
    let pencil = near(&mut f, "change OWN1");
    tap(&mut f, pencil);
    // Dragged one column on: the other one makes room.
    let (a, b) = (tile(&mut f, 0), tile(&mut f, 1));
    let (x, y) = (a.x + a.w / 2.0, a.y + 20.0);
    f.down(1, x, y);
    f.moved(1, x + 20.0, y);
    f.moved(1, x + b.x - a.x, y);
    draw(&mut f, &mut px);
    f.up(1, x + b.x - a.x, y);
    let now = saved(&mut f);
    assert_eq!(now[0], spot("speed", [1, 0, 1, 1]));
    assert_ne!(now[1].1[..2], [1, 0], "{now:?}");
    // Pulled at its corner until it is two wide.
    let a = tile(&mut f, 0);
    let (x, y) = (a.x + a.w - 2.0, a.y + a.h - 2.0);
    f.down(1, x, y);
    f.moved(1, x + a.w, y);
    f.up(1, x + a.w, y);
    assert_eq!(saved(&mut f)[0], spot("speed", [1, 0, 2, 1]));
    // Taken back, then picked and removed.
    let at = near(&mut f, "own undo");
    tap(&mut f, at);
    assert_eq!(saved(&mut f), now);
    let a = tile(&mut f, 0);
    tap(&mut f, (a.x + 30.0, a.y + 30.0));
    let at = near(&mut f, "own remove");
    tap(&mut f, at);
    assert_eq!(saved(&mut f).len(), 1);
    // Something new from the list.
    let at = near(&mut f, "own add");
    tap(&mut f, at);
    draw(&mut f, &mut px);
    let at = near(&mut f, "put climb");
    tap(&mut f, at);
    let at = near(&mut f, "own done");
    assert_eq!(saved(&mut f).len(), 2);
    let _ = at;
}

#[test]
fn star_map() {
    let mut f = Face::new(prefs("hornet", 1, "MAP"));
    let mut s = state(0);
    let turned = json!({ "Stanton1": 40.0, "Stanton4": 10.0 });
    s["position"] = json!({ "system": "Stanton", "body": "Stanton4", "how": "exact", "read_by": "screen", "read_age": 3, "error": 5, "at": [22462016306.0f64, 37185625645.0f64, 1000000.0], "local": [0.0, 0.0, 1000000.0], "turned": turned });
    f.resize(900, 900, 1.0);
    f.update(s.clone());
    f.asks();
    let mut px = vec![0u32; 900 * 900];
    let at = Area { l: 0, t: 0, r: 900, b: 900 };
    let wait = |f: &mut Face, px: &mut [u32]| {
        for _ in 0..400 {
            f.held();
            f.draw(&mut Canvas { px, at });
            if f.resting() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        panic!("the map never comes to rest");
    };
    wait(&mut f, &mut px);
    let says = |f: &Face| f.doc.says(TOP);
    assert!(says(&f).contains("ExactRead 3 s ago from the screen, within 5 m"), "{}", says(&f));
    assert!(says(&f).contains("Stanton\u{203a}microTech"));
    let color = |px: &[u32], x: usize, y: usize| px[y * 900 + x];
    let before = px.clone();
    // Turned with a finger: other ground, and the camera no longer follows.
    f.down(1, 600.0, 430.0);
    (1..=10).for_each(|i| f.moved(1, 600.0 + 15.0 * i as f32, 430.0));
    f.up(1, 750.0, 430.0);
    std::thread::sleep(std::time::Duration::from_millis(200));
    wait(&mut f, &mut px);
    assert!((0..100).filter(|i| color(&px, 550 + i, 400) != color(&before, 550 + i, 400)).count() > 50);
    // Two fingers apart make it larger, and the edge of the globe leaves the screen.
    f.down(1, 580.0, 430.0);
    f.down(2, 640.0, 430.0);
    f.moved(1, 500.0, 430.0);
    f.moved(2, 720.0, 430.0);
    f.up(1, 500.0, 430.0);
    f.up(2, 720.0, 430.0);
    std::thread::sleep(std::time::Duration::from_millis(200));
    wait(&mut f, &mut px);
    // Out to the system, and a planet picked there.
    for _ in 0..3 {
        let at = key(&f, "Step back");
        tap(&mut f, at);
        wait(&mut f, &mut px);
    }
    assert!(says(&f).contains("Stanton system"));
    let at = key(&f, "Hurston");
    tap(&mut f, at);
    wait(&mut f, &mut px);
    assert!(says(&f).contains("Gravity"), "{}", says(&f));
    // Looking for something.
    let at = key(&f, "Search");
    f.down(0, at.0, at.1);
    f.up(0, at.0, at.1);
    assert!(f.typing());
    "tressler".chars().for_each(|c| f.typed(glasspit::face::forms::Press::Char(c)));
    assert!(says(&f).contains("Port Tressler"), "{}", says(&f));
    let at = key(&f, "Port Tressler");
    tap(&mut f, at);
    assert!(!f.typing());
    wait(&mut f, &mut px);
    assert!(says(&f).contains("Landing pads"));
    // What changed is all that was painted.
    let mut again = vec![0u32; px.len()];
    f.doc.repaint();
    f.draw(&mut Canvas { px: &mut again, at: Area { l: 0, t: 0, r: 900, b: 900 } });
    assert!(px == again);
}

#[test]
fn small_window() {
    let mut f = Face::small(prefs("hornet", 3, "FLT"), "power");
    let mut f2 = Face::small(prefs("hornet", 3, "FLT"), "WPN");
    for f in [&mut f, &mut f2] {
        f.resize(700, 1200, 1.0);
        f.update(state(0));
        f.asks();
    }
    assert_eq!((f.page(0), f2.page(0)), ("FLT", "WPN"), "one of them is a name that isn't known");
    let title = f2.doc.place(f2.doc.find(TOP, |d, n| d.value(n, "class") == Some("title"))[0]);
    // It turns its page without changing what the full screen shows.
    f2.down(1, 400.0, 300.0);
    f2.up(1, 200.0, 300.0);
    assert!(f2.page(0) != "WPN" && f2.asks().iter().all(|a| !matches!(a, Ask::Post(p, _) if p == "prefs")));
    let now = f2.page(0).to_string();
    f2.choose(prefs("plain", 3, "MIN"));
    assert_eq!(f2.page(0), now, "another style keeps the page");
    tap(&mut f2, (title.x + title.w / 2.0, title.y + title.h / 2.0));
    f2.draw(&mut Canvas { px: &mut vec![0; 700 * 1200], at: Area { l: 0, t: 0, r: 700, b: 1200 } });
    let at = key(&f2, "Settings");
    tap(&mut f2, at);
    f2.answered(&Ask::Get("settings".into()), Some(json!({ "devices": [] })));
    let says = f2.doc.says(TOP);
    assert!(says.contains("Close this window") && !says.contains("Screens on this device"), "{says}");
}
