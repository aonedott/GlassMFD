#![cfg(windows)]
//! The whole path against the simulated game.
use glasspit::game::{GAME, GameLink, POWER_KEYS};
use glasspit::hub::Settings;
use glasspit::mock::{MockGame, PASSPHRASE};
use serde_json::{Value, json};
use std::thread::sleep;
use std::time::Duration;

fn shows(link: &GameLink) -> Value {
    sleep(Duration::from_millis(90)); // past the time a snapshot is reused
    serde_json::from_str(&link.text()).unwrap()
}

fn becomes(what: &str, ready: impl Fn() -> bool) {
    assert!((0..100).any(|_| ready() || { sleep(Duration::from_millis(100)); false }), "{what}");
}

#[test]
fn link() {
    let dir = std::env::temp_dir().join(format!("glasspit-link-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let s = Settings::load(dir.join("settings.json"));
    s.lock().demo = true;
    let link = GameLink::new(s.clone(), None);
    let refused = |name: &str, why: &str| {
        let r = link.trigger(name, 0);
        assert!(r["ok"] == false && r["text"].as_str().unwrap().starts_with(why), "{name}: {r}");
    };
    let done = |name: &str| assert_eq!(link.trigger(name, 0)["ok"], true, "{name}");

    becomes("the action list arrives", || link.actions()["actions"].as_array().unwrap().len() > POWER_KEYS.len() + 2);
    assert_eq!(shows(&link)["link"]["status"], "live");
    done("v_lights_off");
    sleep(Duration::from_millis(300));
    assert_eq!(shows(&link)["vehicle"]["state"]["lights_enabled"], false, "telemetry shows lights off");

    // The demo accepts power keys without pressing any.
    ["power_weapons_max", "power_weapons_down", "power_shields_up"].iter().for_each(|n| done(n));
    let moves = &shows(&link)["power_moves"];
    assert!(moves["weapons"] == json!([1, -1]) && moves["shields"] == json!([0, 1]), "counted from the maximum and from the default: {moves}");
    done("power_reset");
    done("show_location");
    let now = shows(&link);
    assert_eq!(now["position"]["read_by"], "command", "the demo has a position to show");
    assert_eq!(now["power_moves"]["weapons"], json!([0, 0]), "reset clears the power moves");

    let quiet = now["silenced"].as_i64().unwrap();
    done("silence_warnings");
    assert_eq!(shows(&link)["silenced"], quiet + 1, "silencing warnings reaches every screen");

    // Nothing is pressed or typed until it is turned on, or unless the game is in front.
    *GAME.lock().unwrap() = "no such program.exe";
    s.lock().demo = false;
    refused("power_weapons_up", "Turn on");
    refused("show_location", "Turn on");
    (s.lock().power_keys, s.lock().locate) = (true, true);
    refused("power_weapons_up", "Click into");
    refused("show_location", "Click into");
    refused("v_self_destruct", "This action isn't available");

    let status = |want: &str| becomes(want, || shows(&link)["link"]["status"] == want);
    let game = MockGame::start().unwrap();
    let set = |pass: &str, port| {
        let mut s = s.lock();
        (s.passphrase, s.game_port) = (pass.into(), port);
        drop(s);
        link.reconnect();
    };
    set("wrong", game.port);
    status("denied");
    set(PASSPHRASE, game.port);
    status("live");
    drop(game);
    set(PASSPHRASE, 1);
    status("offline");
    let _ = std::fs::remove_dir_all(dir);
}
