#![cfg(windows)]
//! Hub, companion and web pairing. 127.0.0.2 plays the part of the home network.
use glasspit::companion::{self, HubLink};
use glasspit::game::GameLink;
use glasspit::hub::{Device, HubServer, Settings};
use glasspit::{lan, panel, ui};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

const NET: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
const HOME: &str = "127.0.0.1:18970";
const LAN: &str = "127.0.0.2:18970";
const VIA: &str = "127.0.0.1:18971"; // the companion's own page

fn send(at: &str, method: &str, path: &str, body: &str, cookie: &str, extra: &str) -> std::io::Result<BufReader<TcpStream>> {
    let mut c = TcpStream::connect_timeout(&at.parse().unwrap(), Duration::from_secs(2))?;
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(c, "{method} {path} HTTP/1.1\r\nHost: {at}\r\nCookie: {cookie}\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len())?;
    Ok(BufReader::new(c))
}

/// The status (0 when nobody answers) and the head and body together.
fn ask(at: &str, method: &str, path: &str, body: &str, cookie: &str, extra: &str) -> (u32, String) {
    let mut all = Vec::new();
    let _ = send(at, method, path, body, cookie, extra).and_then(|mut c| c.read_to_end(&mut all));
    let all = String::from_utf8_lossy(&all).into_owned();
    (all.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0), all)
}
fn get(at: &str, path: &str, cookie: &str) -> (u32, String) {
    ask(at, "GET", path, "", cookie, "")
}
fn post(at: &str, path: &str, body: Value, cookie: &str) -> (u32, String) {
    ask(at, "POST", path, &body.to_string(), cookie, "X-Glasspit: 1\r\n")
}
fn new_code(at: &str) -> String {
    let (_, all) = post(at, "/api/newcode", json!({}), "");
    serde_json::from_str::<Value>(all.split_once("\r\n\r\n").unwrap().1).unwrap()["code"].as_str().unwrap().into()
}
fn first_event(at: &str, cookie: &str) -> String {
    let c = send(at, "GET", "/events", "", cookie, "").unwrap();
    c.lines().map_while(Result::ok).find(|l| l.starts_with("data:")).unwrap()
}

#[test]
fn pairing() {
    let dir = std::env::temp_dir().join(format!("glasspit-pair-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hub = |file: &str, port| {
        let s = Settings::load(dir.join(file));
        s.lock().demo = true;
        let h = HubServer::start(s.clone(), GameLink::new(s.clone(), Some(dir.join("history"))), port, Some(NET)).unwrap();
        (s, h)
    };
    let (s, server) = hub("settings.json", 18970);
    let device = |kind: &str| -> Device { s.lock().devices.iter().find(|d| d.kind == kind).unwrap().clone() };
    assert_eq!(get(LAN, "/", "").0, 0, "closed to the network until a device is added");
    assert!(get(HOME, "/planets/index.json", "").1.contains("Stanton2b") && get(HOME, "/planets/Stanton2b.webp", "").1.len() > 1000, "planet maps are served");
    assert_eq!(get(HOME, "/planets/../settings.json", "").0, 404, "and nothing beside them");
    assert!(get(HOME, "/ships.js", "").1.contains("anvl_hornet_f7c_mk2"), "ship outlines are served");
    assert!(get(HOME, "/guide.json", "").1.contains("\"RR_MIC_LEO\""), "the place guide is served");
    assert!(get(HOME, "/warnings.js", "").1.contains("'Missile warning'"), "warnings are served");
    let page = get(HOME, "/", "").1;
    let scripts: Vec<&str> = page.split("<script src=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
    assert!(scripts.len() > 4 && scripts.iter().all(|s| get(HOME, &format!("/{s}"), "").0 == 200), "every script of the page is served: {scripts:?}");
    let font = get(HOME, "/fonts/vt323-400.woff2", "").1;
    assert!(font.contains("font/woff2") && font.contains("\r\n\r\nwOF2"), "lettering is served");
    assert!(get(HOME, "/fonts/OFL.txt", "").1.contains("SIL OPEN FONT LICENSE"), "and its license");
    assert!(get(HOME, "/custom.js", "").1.contains("const custom"), "the page editor is served");
    assert!(get(HOME, "/mining.js", "").1.contains("Quantainium"), "mining rocks are served");
    assert!(!dir.join("history").exists(), "the demo's trips never reach the real history");
    assert_eq!([(0, 43), (43, 45), (45, 43), (45, 0)].map(|(a, b)| panel::settle(a, b)), [43, 45, 45, 0], "panel frame settles");
    let (screen, one) = (ui::Area { x: 0, y: 0, w: 1920, h: 1040 }, ui::Area { x: 680, y: 180, w: 560, h: 680 });
    let at = panel::free(one, screen, 48, &[one]);
    assert!(at.0 >= 0 && at.0 + 560 <= 1920 && at.1 >= 48 && at.1 + 680 <= 1040 && (at.0 + 560 <= one.x || at.0 >= one.x + 560), "a new window goes beside the last one, all on the screen: {at:?}");

    let code = new_code(HOME);
    let companion = |file: &str, port| HubLink::new(companion::Settings::load(dir.join(file)), Some((NET, port)));
    let link = Arc::new(companion("companion.json", 18970));
    let refuses = |l: &HubLink, port, code: &str| assert!(l.pair("127.0.0.2", port, code).unwrap_err().contains("wrong"));
    let found = link.search();
    assert!(found.len() == 1 && found[0].host == "127.0.0.2" && found[0].port == 18970, "companion finds the hub: {found:?}");
    refuses(&link, 18970, "AAAA-AAAA");
    link.pair("127.0.0.2", 18970, &code.to_lowercase()).unwrap();
    assert!(link.settings.lock().paired());
    assert_eq!(link.check(), Some(true), "companion pairs");
    let me = get(HOME, "/api/me", "").1;
    assert!(me.contains(&format!("\"version\":\"{}\"", glasspit::web::NOW)) && me.contains("\"playing\":false"), "the hub tells its version");
    assert!(!get(LAN, "/api/me", "").1.contains("version"), "but not to an unpaired browser");
    refuses(&link, 18970, &code); // a code works once

    let me = link.clone();
    let _page = lan::listen(Ipv4Addr::LOCALHOST, 18971, true, move |c| _ = me.serve(c)).unwrap();
    let arrived = (0..40).any(|_| get(VIA, "/api/actions", "").1.contains("v_lights_off") || { sleep(Duration::from_millis(100)); false });
    assert!(arrived, "actions arrive through the companion");
    assert!(post(VIA, "/api/action", json!({ "name": "v_lights_off" }), "").1.contains("\"ok\":true"), "a tap reaches the game");
    assert_eq!(ask(VIA, "POST", "/api/action", "{\"name\":\"v_lights_on\"}", "", "").0, 403, "other websites can't press buttons");
    assert_eq!(get(VIA, "/api/settings", "").0, 404, "hub settings stay on the PC");

    assert!(get(VIA, "/api/history", "").1.contains("\"jobs\"") && get(VIA, "/api/history/demo0", "").1.contains("\"entries\""), "trips arrive through the companion");
    assert_eq!(post(VIA, "/api/forget", json!({ "all": true }), "").0, 404, "only the gaming PC can delete them");
    assert!(post(HOME, "/api/forget", json!({ "id": "demo0" }), "").1.contains("demo1") && get(HOME, "/api/history/demo0", "").0 == 404);
    assert_eq!(get(LAN, "/api/history", "").0, 401, "an unpaired browser gets no history");

    assert_eq!(get(LAN, "/api/actions", "").0, 401, "unpaired browser is refused");
    let (_, answer) = post(LAN, "/api/pair", json!({ "code": new_code(HOME).replace('-', ""), "name": "Phone" }), "");
    let cookie = answer.split_once("Set-Cookie: ").unwrap().1.split(';').next().unwrap();
    assert_eq!(get(LAN, "/api/actions", cookie).0, 200, "browser pairs");
    assert!(get(LAN, "/api/settings", cookie).0 == 404 && post(LAN, "/api/newcode", json!({}), cookie).0 == 404, "paired devices can't change the hub");

    // Planet pictures the player adds on the PC.
    let ours = "X-Glasspit: 1\r\n";
    let (picture, same) = (format!("RIFF1234WEBP{}", "x".repeat(20000)), |r: (u32, String), want: &str| r.0 == 200 && r.1.split_once("\r\n\r\n").unwrap().1 == want);
    assert_eq!(ask(HOME, "POST", "/api/picture/Stanton2", &picture, "", ours).0, 200, "the PC can add a planet picture");
    let layout = json!({ "Stanton2": { "shift": 0.5, "lift": 1.2, "x": "<b>" }, "..\\x": { "shift": 1 } });
    assert_eq!(post(HOME, "/api/pictures", layout, "").0, 200);
    assert!(same(get(HOME, "/api/pictures", ""), "{\"Stanton2\":{\"lift\":1.2,\"shift\":0.5}}"), "with only numbers beside it");
    assert!([(HOME, ""), (LAN, cookie), (VIA, "")].iter().all(|(at, c)| same(get(at, "/api/picture/Stanton2?v=1", c), &picture)), "paired devices get it");
    assert!(first_event(LAN, cookie).contains("\"pictures\":"));
    assert_eq!(get(LAN, "/api/picture/Stanton2", "").0, 401, "nobody else gets it");
    assert_ne!(ask(LAN, "POST", "/api/picture/Stanton2", &picture, cookie, ours).0, 200, "and devices can't change it");
    assert_eq!(post(LAN, "/api/nopictures", json!({}), cookie).0, 404);
    for name in ["..\\settings", "../settings", "..%5Csettings", "settings"] {
        assert_eq!(ask(HOME, "POST", &format!("/api/picture/{name}"), "RIFF1234WEBPx", "", ours).0, 400, "only pictures of known planets are taken: {name}");
    }
    assert_eq!(ask(HOME, "POST", "/api/picture/Stanton1", "hello", "", ours).0, 400, "and only pictures");
    assert!(post(HOME, "/api/nopictures", json!({}), "").0 == 200 && same(get(HOME, "/api/pictures", ""), "{}"), "the PC can remove them");

    // Two devices at once, each with its own screens, picked on the hub.
    let screens = |kind| device(kind).view["screens"].clone();
    assert_eq!(post(LAN, "/api/view", json!({ "version": 0, "screens": 2, "pages": ["FLT", "SHLD", "<b>"] }), cookie).0, 200);
    assert_eq!(device("web").view, json!({ "screens": 2, "pages": ["FLT", "SHLD"] }), "a device reports what it shows");
    assert_eq!(post(VIA, "/api/view", json!({ "version": 0, "screens": 1, "pages": ["QTM"] }), "").0, 200);
    assert_eq!(screens("companion"), 1, "so does a companion");
    post(HOME, "/api/device", json!({ "id": device("web").id, "name": "Left phone", "screens": -1, "pages": ["DIAG"] }), "");
    assert!(device("web").name == "Left phone" && screens("web") == -1 && screens("companion") == 1, "the hub picks one device's screens and name");
    let (web_sees, companion_sees) = (first_event(LAN, cookie), first_event(VIA, ""));
    assert!(web_sees.contains("\"DIAG\"") && !companion_sees.contains("\"view\""), "each device is told only its own");
    assert!(serde_json::from_str::<Value>(&web_sees[5..]).unwrap()["view"]["version"].as_i64() > Some(0));
    post(LAN, "/api/view", json!({ "version": 0, "screens": 3, "pages": ["FLT"] }), cookie);
    assert_eq!(screens("web"), -1, "a late report doesn't undo the hub's pick");
    assert_eq!(post(LAN, "/api/device", json!({ "id": device("companion").id, "name": "x" }), cookie).0, 404);
    assert_ne!(device("companion").name, "x", "a device can't set up another");

    // The player's own pages, made on any device and shown on all of them.
    let mut mine = json!({ "id": "OWN123456", "name": " Land\ning ", "tag": "LAND", "cols": 4, "items": [
        { "id": "speed", "x": 3, "y": 0, "w": 2, "h": 1, "label": "<b>" }, { "id": "key:v_lights_on", "x": -5, "y": 1, "w": 99, "h": 99 }, { "id": "<script>" }, 5] });
    let pages = || s.lock().own_pages.clone();
    assert!(post(LAN, "/api/page", mine.clone(), "").0 == 401 && get(LAN, "/api/pages", "").0 == 401 && pages().is_empty(), "an unpaired browser can't see or change pages");
    assert_eq!(post(VIA, "/api/page", mine.clone(), "").0, 200);
    let version = s.lock().own_version;
    assert!(get(LAN, "/api/pages", cookie).1.contains("\"name\":\"Landing\""), "a page made on one device reaches the others");
    assert!(first_event(VIA, "").contains(&format!("\"own_pages\":{version},")));
    let kept = json!([{ "id": "speed", "x": 2, "y": 0, "w": 2, "h": 1, "label": "<b>" }, { "id": "key:v_lights_on", "x": 0, "y": 1, "w": 4, "h": 8 }]);
    assert_eq!(pages()[0]["items"], kept, "only what fits the grid is kept");
    assert!(post(HOME, "/api/page", json!({ "id": "FLT", "name": "x" }), "").1.contains("error") && pages().len() == 1, "a page needs an id of its own");
    mine["tag"] = "PADS".into();
    post(LAN, "/api/page", mine, cookie);
    assert!(pages().len() == 1 && pages()[0]["tag"] == "PADS" && s.lock().own_version > version, "sending it again replaces it");
    post(VIA, "/api/view", json!({ "version": 0, "screens": 1, "pages": ["OWN123456", "own1", "OWN1234567"] }), "");
    assert_eq!(device("companion").view["pages"], json!(["OWN123456"]), "a device can show one");
    let again = Settings::load(dir.join("settings.json"));
    assert!(again.lock().own_pages == pages() && again.lock().own_version > version, "own pages survive a restart");
    let last = (0..25).map(|i| post(HOME, "/api/page", json!({ "id": format!("OWN{i}"), "name": "Page" }), "").1).last().unwrap();
    assert!(pages().len() == 20 && last.contains("20 of your own pages"), "there is a limit to them");
    post(VIA, "/api/page", json!({ "id": "OWN123456", "remove": true }), "");
    assert!(pages().len() == 19 && !get(HOME, "/api/pages", "").1.contains("OWN123456"), "a page can be deleted");

    // What a ship has fitted, picked on any device and shown on all of them.
    let fitted = json!({ "ship": "RSI_Zeus_CL", "fit": { "shields0": "SHLD_GODI_S02_FR76", "cooler1": "", "<b>": "x", "radar0": "<b>", "plant0": 7 } });
    let fits = || s.lock().loadouts.clone();
    assert!(post(LAN, "/api/loadout", fitted.clone(), "").0 == 401 && get(LAN, "/api/loadouts", "").0 == 401 && fits().is_empty(), "an unpaired browser can't see or change loadouts");
    assert_eq!(post(VIA, "/api/loadout", fitted, "").0, 200);
    let version = s.lock().loadout_version;
    assert!(get(LAN, "/api/loadouts", cookie).1.contains("\"shields0\":\"SHLD_GODI_S02_FR76\""), "a part picked on one device reaches the others");
    assert!(first_event(VIA, "").contains(&format!("\"loadouts\":{version},")));
    assert_eq!(fits()["RSI_Zeus_CL"], json!({ "shields0": "SHLD_GODI_S02_FR76", "cooler1": "" }), "only slots and parts are kept");
    assert!(post(HOME, "/api/loadout", json!({ "ship": "<b>", "fit": {} }), "").0 == 404 && fits().len() == 1, "a loadout needs a ship");
    let again = Settings::load(dir.join("settings.json"));
    assert!(again.lock().loadouts == fits() && again.lock().loadout_version == version, "loadouts survive a restart");
    assert_eq!(post(LAN, "/api/loadout", json!({ "ship": "RSI_Zeus_CL", "fit": {} }), cookie).0, 200);
    assert!(fits().is_empty() && s.lock().loadout_version > version, "back to stock forgets the ship");

    let code = new_code(HOME);
    for _ in 0..6 {
        post(LAN, "/api/pair", json!({ "code": "WRONGWRG" }), "");
    }
    assert_eq!(post(LAN, "/api/pair", json!({ "code": code }), "").0, 403, "guessing burns the code");

    // An impostor with its own certificate sits at the hub's address.
    let (_, impostor) = hub("fake.json", 18972);
    new_code("127.0.0.1:18972");
    let token = link.settings.lock().token.clone();
    link.settings.lock().port = 18972;
    // Search still finds the real hub, so the link must recover without trusting the impostor.
    assert_eq!(link.check(), Some(true));
    assert!(link.settings.lock().port == 18970 && link.settings.lock().token == token, "impostor is rejected and the real hub found again");
    let other = companion("other.json", 18972);
    refuses(&other, 18972, &new_code(HOME)); // nor can it use the real hub's code
    assert!(!other.settings.lock().paired());

    let file = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    assert!(!file("companion.json").contains(&token) && !file("settings.json").contains(&token), "the token is not stored readably");
    let again = Settings::load(dir.join("settings.json"));
    let views: Vec<Value> = again.lock().devices.iter().map(|d| d.view["screens"].clone()).collect();
    assert!(views == [json!(1), json!(-1)] && companion("companion.json", 18970).check() == Some(true), "pairing survives a restart");
    post(HOME, "/api/unpair", json!({ "id": device("companion").id }), "");
    assert_eq!(link.check(), Some(false), "removed device loses access");
    post(HOME, "/api/settings", json!({ "lan": false }), "");
    assert_eq!(get(LAN, "/api/actions", cookie).0, 0, "turning network access off closes it");

    server.forget_key();
    impostor.forget_key();
    let _ = std::fs::remove_dir_all(dir);
}
