#![cfg(windows)]
//! The trip history: when a trip starts and ends, what counts as money, and what is kept on disk.
use glasspit::history::Journal;
use glasspit::schema;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};

const EVENING: f64 = 1798401600.0; // 27 December 2026, 20:00
const PORT: &str = "Stanton>Hurston>Everus Harbor";
const SPACE: &str = "Stanton>Hurston";
const HOUR: f64 = 3600.0;

/// A frame from the game. The ship is its speed and the state of its quantum drive.
fn playing(balance: i64, at: &str, ship: Option<(f64, i64)>, contract: Option<&str>) -> Map<String, Value> {
    static FRAMES: AtomicI64 = AtomicI64::new(1);
    let places: Vec<Value> = at.split('>').map(|s| json!({ "id": s, "display_name": s })).collect();
    let mut state = json!({ "uec_balance": balance, "crime_stat": 0, "location": { "hierarchy": places } });
    if let Some(c) = contract {
        state["tracked_contract"] = json!({ "revision": 1, "details": { "title": c } });
    }
    let mut f = json!({ "header": { "sequence": FRAMES.fetch_add(1, SeqCst) }, "game": { "state": 3, "game_mode": "SC_Default" }, "actor": { "state": state } });
    if let Some((speed, quantum)) = ship {
        f["vehicle"] = json!({ "state": { "name": "Hornet", "flight": { "instruments": { "speed": speed } },
            "quantum_travel": { "state": quantum, "destination": { "display_name": "Everus Harbor" } } } });
    }
    let Value::Object(f) = f else { unreachable!() };
    f
}

/// Sends the same frame twice a second for a while and moves the time on.
fn play(j: &Journal, t: &mut f64, seconds: i32, f: Map<String, Value>) {
    for i in 0..seconds * 2 {
        j.frame(&f, *t + i as f64 / 2.0);
    }
    *t += seconds as f64;
}

fn trip(j: &Journal) -> Value {
    j.state()["now"].take()
}
fn sum(trip: &Value, what: &str) -> i64 {
    trip[what].as_i64().unwrap()
}
fn entries(j: &Journal, kind: &str) -> Vec<Value> {
    let all = j.read(trip(j)["id"].as_str().unwrap()).unwrap();
    all["entries"].as_array().unwrap().iter().filter(|e| e["kind"] == kind).cloned().collect()
}
fn past(j: &Journal) -> Vec<Value> {
    j.list()["trips"].as_array().unwrap().clone()
}
fn files(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

#[test]
fn trips() {
    let dir = std::env::temp_dir().join(format!("glasspit-log-{}", std::process::id()));
    let (folder, keep) = (dir.join("history"), Arc::new(AtomicBool::new(true)));
    let open = |now| {
        let keep = keep.clone();
        Journal::new(Some(folder.clone()), move || keep.load(SeqCst), now)
    };
    let (j, mut t) = (open(EVENING), EVENING);
    let flying = |balance, speed, quantum, contract| playing(balance, PORT, Some((speed, quantum)), contract);

    assert!(trip(&j).is_null(), "no trip before the game is running");
    let mut menu = playing(5000, PORT, None, None);
    menu["game"]["state"] = 1.into();
    play(&j, &mut t, 5, menu);
    let mut arena = playing(5000, PORT, None, None);
    arena["game"]["game_mode"] = "EA_Duel".into();
    play(&j, &mut t, 5, arena);
    assert!(trip(&j).is_null(), "menus and Arena Commander don't start one");

    play(&j, &mut t, 5, playing(0, PORT, None, None));
    play(&j, &mut t, 60, flying(100000, 100.0, 2, Some("Delivery")));
    let now = trip(&j);
    assert!(now["id"].as_str().unwrap().starts_with("20261227-2000"), "named after its start: {now}");
    assert!(sum(&now, "earned") == 0 && (sum(&now, "seconds") - 65).abs() <= 1, "a balance that loads late isn't income: {now}");
    assert!((sum(&now, "far") - 6000).abs() <= 100 && sum(&now, "top") == 100, "distance follows the speed: {now}");

    play(&j, &mut t, 1, flying(100500, 0.0, 2, Some("Delivery")));
    play(&j, &mut t, 1, flying(101000, 0.0, 2, Some("Delivery")));
    play(&j, &mut t, 5, flying(124500, 0.0, 2, Some("Delivery")));
    let paid = entries(&j, "money");
    assert!(paid.len() == 1 && paid[0]["amount"] == 24500 && paid[0]["place"] == "Everus Harbor", "quick steps count as one payment: {paid:?}");
    play(&j, &mut t, 5, flying(124500, 0.0, 2, None));
    assert_eq!(entries(&j, "money")[0]["text"], "Delivery", "a contract that ends just after a payment names it");
    play(&j, &mut t, 5, flying(124500, 0.0, 2, Some("Bounty")));
    play(&j, &mut t, 5, flying(124500, 0.0, 2, None));
    play(&j, &mut t, 5, flying(134500, 0.0, 2, None));
    assert_eq!(entries(&j, "money")[1]["text"], "Bounty", "so does one that ended just before");
    play(&j, &mut t, 30, flying(134500, 0.0, 2, None));
    play(&j, &mut t, 5, flying(104500, 0.0, 2, None));
    assert_eq!([sum(&trip(&j), "earned"), sum(&trip(&j), "spent")], [34500, 30000], "spending is kept apart");

    play(&j, &mut t, 5, playing(104500, SPACE, Some((200.0, 2)), None));
    play(&j, &mut t, 5, flying(104500, 0.0, 2, None));
    assert_eq!([entries(&j, "place").len(), entries(&j, "ship").len()], [1, 1], "leaving a station and coming back isn't another arrival");
    play(&j, &mut t, 5, playing(104500, SPACE, Some((100.0, 3)), None));
    play(&j, &mut t, 5, playing(104500, "Stanton", Some((8e7, 4)), None));
    play(&j, &mut t, 10, playing(104500, "Stanton", None, None));
    play(&j, &mut t, 5, playing(104500, "Stanton", Some((8e7, 4)), None));
    play(&j, &mut t, 5, flying(104500, 6e6, 5, None));
    let now = trip(&j);
    assert!(sum(&now, "jumps") == 1 && sum(&now, "top") == 200, "leaving the seat during a jump doesn't make it two: {now}");
    assert_eq!(entries(&j, "jump")[0]["text"], "Everus Harbor");
    let mut dead = playing(104500, PORT, None, None);
    dead.insert("events".into(), schema::decode("Events", &[0x0a, 2, 8, 2]).unwrap().into());
    j.frame(&dead, t);
    j.frame(&dead, t + 0.1);
    t += 1.0;
    assert_eq!(sum(&trip(&j), "deaths"), 1, "a death counts once");

    let id = trip(&j)["id"].as_str().unwrap().to_string();
    let n = entries(&j, "money")[2]["n"].as_i64().unwrap();
    j.count(&id, n, false).unwrap();
    assert!(sum(&trip(&j), "spent") == 0 && j.count(&id, 999, false).is_none() && j.count("..", n, false).is_none(), "a payment can be left out of the profit");
    j.count(&id, n, true).unwrap();
    assert_eq!(sum(&trip(&j), "spent"), 30000, "and counted again");
    j.save(t);
    assert!(folder.join(format!("{id}.json")).exists(), "the trip is saved");

    let j = open(t + 600.0);
    let now = trip(&j);
    assert!(now["id"] == *id && sum(&now, "earned") == 34500 && entries(&j, "money").len() == 3, "a restarted hub goes on with the same trip: {now}");
    t += 600.0;
    play(&j, &mut t, 90, flying(900000000, 0.0, 2, None));
    assert!(sum(&trip(&j), "earned") == 34500 && trip(&j)["id"] == *id, "a balance that changed while away isn't income");
    assert!(j.tick(t + 29.0 * 60.0) && !trip(&j).is_null());
    assert!(!j.tick(t + 31.0 * 60.0) && trip(&j).is_null() && past(&j).len() == 1, "half an hour away ends the trip");

    let mut again = |j: &Journal, seconds| {
        t += 20.0 * HOUR;
        play(j, &mut t, seconds, flying(900000000, 0.0, 2, None));
        j.save(t);
        j.tick(t + HOUR);
    };
    again(&j, 20);
    assert_eq!([past(&j).len(), files(&folder)], [1, 1], "a trip of a few seconds isn't kept");
    let damaged = folder.join("20200101-000000.json");
    fs::write(&damaged, "{\"start\":").unwrap();
    again(&j, 90);
    let j = open(EVENING + 1000.0 * HOUR);
    let list = past(&j);
    assert!(list.len() == 2 && sum(&list[0], "start") > sum(&list[1], "start") && damaged.exists(), "a damaged file is skipped and left alone, newest trip first");
    j.delete(list[0]["id"].as_str());
    assert_eq!([past(&j).len(), files(&folder)], [1, 2], "one trip can be deleted");
    keep.store(false, SeqCst);
    again(&j, 90);
    assert!(j.state()["saving"] == "off" && files(&folder) == 2, "nothing new is saved when it is turned off");
    j.delete(None);
    assert_eq!([past(&j).len(), files(&folder)], [0, 1], "all trips can be deleted");

    let demo = Journal::pretend(EVENING);
    assert!(past(&demo).len() > 10 && sum(&trip(&demo), "earned") > 0 && demo.state()["saving"] == "demo", "the demo has trips of its own");
    let _ = fs::remove_dir_all(dir);
}
