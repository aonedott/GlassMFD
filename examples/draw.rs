//! Draws the panel into a picture, to look at it or compare it with a browser: draw frames.json out.png width height style page [steps...]
use glasspit::draw::{Area, Canvas};
use glasspit::face::{Ask, Face};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h): (i32, i32) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let frames: Vec<Value> = serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(&a[1]).unwrap()).unwrap().into_iter().map(|f| f.as_str().map_or(f.clone(), |s| serde_json::from_str(s).unwrap())).collect();
    let pages: Vec<String> = a[6].split('+').map(Into::into).collect();
    let count = if pages.len() == 1 { -1 } else { pages.len() as i32 };
    let start = Instant::now();
    let mut f = Face::new(json!({ "skin": a[5], "count": count, "pages": pages }).as_object().unwrap().clone());
    let mut px = vec![0u32; (w * h) as usize];
    let at = Area { l: 0, t: 0, r: w, b: h };
    // The list of actions, as /api/actions gives it.
    f.actions(&std::env::var("ACTIONS").ok().and_then(|p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()).unwrap_or(Value::Null));
    f.resize(w, h, 1.);
    f.update(frames[0].clone());
    answers(&mut f, &frames[0]);
    f.draw(&mut Canvas { px: &mut px, at });
    println!("first picture {:?}", start.elapsed());
    // Taps before the picture is taken: "x,y x,y".
    for (x, y) in std::env::var("TAPS").unwrap_or_default().split(' ').filter_map(|t| t.split_once(',')).map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap())) {
        f.down(1, x, y);
        f.up(1, x, y);
        answers(&mut f, &frames[0]);
        while !f.resting() {
            std::thread::sleep(Duration::from_millis(10));
            f.held();
        }
        f.draw(&mut Canvas { px: &mut px, at });
    }
    // The star map loads its planets while it is shown.
    while !f.resting() {
        std::thread::sleep(Duration::from_millis(20));
        f.held();
    }
    let (mut busy, mut most, mut painted) = (Duration::ZERO, Duration::ZERO, 0);
    let mut updating = Duration::ZERO;
    let n = a.get(7).map_or(1, |n| n.parse().unwrap());
    for i in 0..n {
        let s = frames[i % frames.len()].clone();
        let t = Instant::now();
        f.update(s);
        updating += t.elapsed();
        let spots = f.draw(&mut Canvas { px: &mut px, at });
        painted += spots.iter().map(|a| a.size()).sum::<i64>();
        if std::env::var_os("SPOTS").is_some() {
            println!("{:?} {:?}", t.elapsed(), spots);
        }
        busy += t.elapsed();
        most = most.max(t.elapsed());
    }
    println!("{n} steps, {:?} each ({:?} before painting), longest {most:?}, {} pixels each", busy / n as u32, updating / n as u32, painted / n as i64);
    // Painting only what changed has to give the same picture as painting everything.
    let mut again = vec![0u32; px.len()];
    f.doc.repaint();
    f.draw(&mut Canvas { px: &mut again, at });
    let wrong = px.iter().zip(&again).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| (i as i32 % w, i as i32 / w)).collect::<Vec<_>>();
    if !wrong.is_empty() {
        let (l, r) = (wrong.iter().map(|p| p.0).min().unwrap(), wrong.iter().map(|p| p.0).max().unwrap());
        let most = px.iter().zip(&again).flat_map(|(a, b)| a.to_le_bytes().into_iter().zip(b.to_le_bytes())).map(|(a, b)| a.abs_diff(b)).max().unwrap();
        println!("{} pixels are not up to date, by up to {most} of 255, within {l} {} to {r} {}", wrong.len(), wrong[0].1, wrong[wrong.len() - 1].1);
    }
    // Where elements with these classes are, for a comparison with the browser.
    for class in std::env::var("SHOW").unwrap_or_default().split(',').filter(|c| !c.is_empty()) {
        for n in f.doc.find(0, |d, n| d.value(n, "class").is_some_and(|c| c.split(' ').any(|c| c == class))) {
            println!("{class} {:?} {:?}", f.doc.place(n), f.doc.value(n, "style"));
        }
    }
    let mut p = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
    for (to, c) in p.data_mut().chunks_exact_mut(4).zip(&px) {
        let [b, g, r, _] = c.to_le_bytes();
        to.copy_from_slice(&[r, g, b, 255]);
    }
    std::fs::write(&a[2], ppm(&p)).unwrap();
}

/// What the hub would answer: files such as history.json in the folder API. Other requests are listed.
fn answers(f: &mut Face, s: &Value) {
    let Ok(api) = std::env::var("API") else { return };
    for _ in 0..3 {
        for ask in f.asks() {
            let Ask::Get(p) = &ask else {
                println!("{ask:?}");
                continue;
            };
            let text = std::fs::read_to_string(format!("{api}/{}.json", p.replace('/', "_")));
            f.answered(&ask, text.ok().and_then(|t| serde_json::from_str(&t).ok()));
        }
        f.update(s.clone());
    }
}

fn ppm(p: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut out = format!("P6 {} {} 255\n", p.width(), p.height()).into_bytes();
    p.data().chunks_exact(4).for_each(|c| out.extend(&c[..3]));
    out
}
