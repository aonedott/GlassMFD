#![cfg(windows)]
//! Where the player is: the clipboard text, the debug text and the estimate between readings.
use glasspit::atlas::{Atlas, Body, Locator, Readout, Vec3, vec3};
use glasspit::screen_text;
use serde_json::{Value, json};

const NOW: f64 = 1798372800.0; // 27 December 2026, 12:00
const SPOT: Vec3 = Vec3 { x: 100000.0, y: -200000.0, z: 193000.0 };

fn body<'a>(a: &'a Atlas, id: &str) -> &'a Body {
    &a.bodies[a.find(id).unwrap()]
}
fn actor(levels: &[&str]) -> Value {
    let level = |s: &&str| s.split_once('|').map(|(id, name)| json!({ "id": id, "display_name": name }));
    json!({ "state": { "location": { "hierarchy": levels.iter().map(level).collect::<Vec<_>>() } } })
}
fn ship(speed: f64) -> Value {
    json!({ "flight": { "instruments": { "speed": speed, "heading": 0.0, "vertical_speed_indicator": 0.0 } } })
}
fn point(v: &Value) -> Vec3 {
    vec3(v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap())
}
fn near(at: Option<Vec3>) -> bool {
    at.is_some_and(|a| (a - SPOT).length() < 1.0)
}

#[test]
fn clipboard() {
    let c = Atlas::coordinates("Coordinates: x:-18930539540.392 y:-2610158765.5 z:33676.674324").unwrap();
    assert!(c.x == -18930539540.392 && c.z == 33676.674324);
    for other in ["x:1 y:2 z:3", "Coordinates: x:1 y:2", "my password", "Coordinates: x:1 y:2 z:3 and more"] {
        assert_eq!(Atlas::coordinates(other), None);
    }
}

#[test]
fn estimate() {
    let atlas = Atlas::load();
    assert!(atlas.bodies.len() > 25 && atlas.places.len() > 1000);
    let place = |id, name| atlas.find_place("Stanton", id, name);
    assert!(place("", "Rock cave").is_none(), "a name that many places share finds none of them");
    assert!(place("", "Port Tressler").is_some() && place("", "Port Tressler") == place("rr_mic_leo", ""));
    let daymar = body(&atlas, "Stanton2b");
    let there = daymar.to_system(SPOT, NOW, 0.0).unwrap();
    assert!(near(daymar.to_local(there, NOW, 0.0)), "body and system frames convert back and forth");
    let hurston = body(&atlas, "Stanton1").pos;

    let moon = actor(&["StantonSolarSystem|Stanton System", "StantonStar|Stanton", "Stanton2|Crusader", "Stanton2b|Daymar"]);
    let mut l = Locator::new(atlas);
    assert!(l.fix(there, NOW).is_err() && l.state(NOW).is_none(), "a reading waits until the star system is known");
    l.frame(&moon, &ship(0.0), NOW);
    let s = l.state(NOW).unwrap();
    assert!(s["how"] == "name" && s["body"] == "Stanton2b" && !s.contains_key("at"), "only a name gives no position");
    l.fix(there, NOW).unwrap();
    let s = l.state(NOW).unwrap();
    assert!(s["how"] == "exact" && s["body"] == "Stanton2b" && (s["height"].as_f64().unwrap() - (SPOT.length() - 295167.0)).abs() < 2.0, "a reading is exact");
    let start = point(&s["local"]);
    for i in 1..=100 {
        l.frame(&moon, &ship(100.0), NOW + i as f64);
    }
    let s = l.state(NOW + 100.0).unwrap();
    let end = point(&s["local"]);
    assert!(s["how"] == "estimate" && s["error"].as_f64() > Some(1000.0) && end.z > start.z && ((end - start).length() - 10000.0).abs() < 200.0, "moving north");
    l.frame(&actor(&["PyroSolarSystem|Pyro System"]), &ship(0.0), NOW + 101.0);
    assert_eq!(l.state(NOW).unwrap()["how"], "name", "another star system drops the position");

    let mut l = Locator::new(Atlas::load());
    l.frame(&actor(&["StantonSolarSystem|Stanton System", "Stanton4|microTech", "RR_MIC_LEO|Port Tressler"]), &ship(0.0), NOW);
    let s = l.state(NOW).unwrap();
    assert!(s["how"] == "place" && s["error"] == 5000.0, "a place on the map gives a rough position");
    let mut jump = ship(5e7);
    jump["quantum_travel"] = json!({ "state": 4, "remaining_distance_m": 2e10, "destination": { "id": "Stanton1", "display_name": "Hurston" } });
    l.frame(&actor(&["StantonSolarSystem|Stanton System"]), &jump, NOW + 1.0);
    let s = l.state(NOW + 1.0).unwrap();
    assert!(s["how"] == "jump" && ((point(&s["at"]) - hurston).length() - 2e10).abs() < 1e5, "a quantum jump is placed by the distance left");
}

fn debug_text(atlas: &Atlas) -> Vec<String> {
    let t = body(atlas, "Stanton2b").to_system(SPOT, NOW, 0.0).unwrap() * 0.001;
    vec![
        "FPS 60.1".into(),
        "Zone: ARGO_MOLE_871458443445 Pos: -1.00m 20.13m 0.81m".into(),
        "Zone: OOC_Stanton_2b_Daymar Pos: 100.0000km -200.0000km 193.0000km".into(),
        format!("Zone: Root Pos: {:.4}km {:.4}km {:.4}km", t.x, t.y, t.z),
        "CamPos Planet Zone: 100000.000000 -200000.000000 193000.000000".into(),
        "Planet: OOC Stanton 2b Daymar  (Load Complete)".into(),
    ]
}

#[test]
fn debug_lines() {
    let atlas = Atlas::load();
    let (daymar, mut text) = (atlas.find("Stanton2b"), debug_text(&atlas));
    let read = |text: &[String]| Readout::parse(text, &atlas, Some("Stanton"));
    let r = read(&text);
    assert!(r.body == daymar && r.agrees && near(r.local) && r.system.is_some(), "reads the debug text");
    text[4] = "CamPos Planet Zone: 100000. 000000 -200000 .000000 193000000000".into();
    assert!(near(read(&text).local), "mends lost decimal points");
    text[4] = "CamPos Planet Zone: 100000.000000 200000.000000 193000.000000".into();
    assert!(read(&text).local.is_none(), "lines that disagree are dropped");
    let zeros = ["Zone: OOC Stanton 2b_Daymar Pose. lee. eeeekm -2ee.eeeekm 193. eeeekm", "CamPos Planet Zone: løøoee.øoeeøø -2øøoee.øeeeøø 1930ee.øoeeeø"];
    let r = read(&zeros.map(String::from));
    assert!(r.agrees && near(r.local), "reads slashed zeros");

    text[4].clear();
    let r = Readout::parse(&text, &atlas, None);
    let mut l = Locator::new(Atlas::load());
    assert!(!l.seen(r, NOW) && l.seen(r, NOW + 2.0) && l.state(NOW).unwrap()["read_by"] == "screen", "one look at the screen isn't enough");
}

/// Windows' own text recognition, on text drawn over a bright and uneven background.
#[test]
fn off_the_screen() {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::w;
    let Some(engine) = screen_text::engine() else { return println!("skipped: no text recognition on this machine") };
    let atlas = Atlas::load();
    // Windows misreads thinner letters drawn this way. The game draws its own, larger on anything above 1080p.
    for size in [14, 16, 20] {
        let (width, height, text) = (size * 60, size * 26, debug_text(&atlas));
        let shot = screen_text::draw(width, height, |dc| unsafe {
            let part = |x: i32, a: i32, b: i32| (a + (b - a) * x / width) as u32;
            for x in 0..width {
                let brush = CreateSolidBrush(COLORREF(part(x, 20, 150) | part(x, 24, 130) << 8 | part(x, 40, 100) << 16));
                FillRect(dc, &RECT { left: x, top: 0, right: x + 1, bottom: height }, brush);
                let _ = DeleteObject(brush.into());
            }
            let font = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Consolas"));
            let old = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xffffff));
            for (i, line) in text.iter().enumerate() {
                let mut line: Vec<u16> = line.encode_utf16().collect();
                let mut r = RECT { left: 0, top: 6 + i as i32 * size * 5 / 4, right: width - 4, bottom: height };
                DrawTextW(dc, &mut line, &mut r, DT_RIGHT | DT_SINGLELINE | DT_NOPREFIX);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
        });
        let lines = screen_text::read(&engine, &shot.unwrap());
        let r = Readout::parse(&lines, &atlas, Some("Stanton"));
        assert!(r.body == atlas.find("Stanton2b") && near(r.local), "text {size} dots high was read as {lines:#?}");
    }
}
