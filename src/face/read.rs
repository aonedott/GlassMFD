//! Reading what the game sent, and writing it down.
use crate::draw::esc;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Is {
    Off,
    On,
    Moving,
}

pub const MODES: [&str; 12] = ["Not seated", "None", "Flight", "Guns", "Turret", "Missiles", "Scanning", "Mining", "Quantum", "Refueling", "", "Salvage"];

/* ---------- reading what the game sent ---------- */
pub fn ship_of(s: &Value) -> &Value {
    &s["vehicle"]["state"]
}
pub fn on(b: &Value) -> Option<Is> {
    b.as_bool().map(|b| if b { Is::On } else { Is::Off })
}
pub fn moving(s: &Value, what: &str) -> Option<Is> {
    match ship_of(s)["flight"]["state"][what].as_i64()? {
        0 => None,
        3 => Some(Is::On),
        1 => Some(Is::Off),
        _ => Some(Is::Moving),
    }
}
pub fn mode(s: &Value, n: i64) -> Option<Is> {
    ship_of(s)["master_mode"]["mode"].as_i64().map(|m| if m == n { Is::On } else { Is::Off })
}
pub fn seat(s: &Value, n: i64) -> Option<Is> {
    s["actor"]["state"]["operator_mode"].as_i64().map(|m| if m == n { Is::On } else { Is::Off })
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |l| l)
}
pub fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}
/// How full something is that has a most.
pub fn ratio(g: &Value) -> Option<f64> {
    let most = g["max"].as_f64().filter(|m| *m != 0.)?;
    Some(g["current"].as_f64()? / most)
}

/* ---------- formatting ---------- */
pub fn num(v: f64, d: usize) -> String {
    let s = format!("{v:.d$}");
    let (whole, rest) = s.split_once('.').map_or((&*s, None), |(a, b)| (a, Some(b)));
    let (sign, digits) = whole.strip_prefix('-').map_or(("", whole), |d| ("-", d));
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    rest.map_or(out.clone(), |r| out + "." + r)
}
pub fn some(v: &Value, d: usize) -> String {
    v.as_f64().map_or("--".into(), |v| num(v, d))
}
pub fn round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}
pub fn pct(v: Option<f64>) -> String {
    v.map_or("--".into(), |v| format!("{}%", round(v * 100.)))
}
pub fn dist(m: f64) -> String {
    if m >= 1e9 {
        num(m / 1e9, 1) + " Gm"
    } else if m >= 1e6 {
        num(m / 1e6, 1) + " Mm"
    } else if m >= 1e4 {
        num(m / 1e3, 1) + " km"
    } else {
        num(m, 0) + " m"
    }
}
pub fn fast(v: &Value) -> (String, &'static str) {
    match v.as_f64() {
        Some(v) if v >= 1e5 => (num(v / 1000., 0), "km/s"),
        _ => (some(v, 0), "m/s"),
    }
}
/// Minutes and seconds.
pub fn clock(s: &Value) -> String {
    s.as_f64().map_or("--".into(), |s| format!("{}:{:02}", (s / 60.) as i64, (s % 60.) as i64))
}
pub fn part(v: f64) -> f64 {
    (v.clamp(0., 1.) * 1e4).round() / 100.
}

pub fn tape(h: f64) -> String {
    let mut t = String::new();
    let mut d = ((h - 40.) / 10.).ceil() as i64 * 10;
    while d as f64 <= h + 40. {
        let (x, n) = (d * 5, (d + 360) % 360);
        t += &format!("<path d=\"M{x} 0v{}\" stroke=\"var(--dim)\" stroke-width=\"1.5\"/>", if n % 30 != 0 { 7 } else { 12 });
        if n % 30 == 0 {
            let name = match n { 0 => "N".into(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), n => n.to_string() };
            t += &format!("<text x=\"{x}\" y=\"29\" font-size=\"15\">{name}</text>");
        }
        d += 10;
    }
    format!("<svg class=\"tape\" viewBox=\"0 0 400 42\"><g transform=\"translate({})\">{t}</g><path d=\"M200 32l-7 9h14z\" fill=\"var(--accent)\"/></svg>", 200. - h * 5.)
}


/* ---------- what the pages are made of ---------- */
pub fn bar_low(name: &str, v: Option<f64>, low: f64) -> String {
    v.map_or(String::new(), |v| format!("<div class=\"bar{}\"><span>{name}</span><u><b style=\"width:{}%\"></b></u><span>{}</span></div>", if v < low { " low" } else { "" }, part(v), pct(Some(v))))
}
pub fn bar(name: &str, v: Option<f64>) -> String {
    bar_low(name, v, 0.25)
}
pub fn pairs(list: &[(&str, Option<String>)]) -> String {
    let one = |(n, v): &(&str, Option<String>)| v.as_ref().map(|v| format!("<div><span>{n}</span>{}</div>", esc(v)));
    format!("<div class=\"pairs\">{}</div>", list.iter().filter_map(one).collect::<String>())
}
pub fn row(name: &str, value: &str, kind: &str) -> String {
    format!("<div class=\"row {kind}\"><span>{}</span><span>{}</span></div>", esc(name), esc(value)).replacen("row \"", "row\"", 1)
}
/// Name, value and whether it is lit. Those without a value are left out.
pub fn rows(list: &[(&str, Option<String>, bool)]) -> String {
    list.iter().filter_map(|(n, v, up)| Some(row(n, v.as_deref()?, if *up { "up" } else { "" }))).collect()
}
pub fn in_rows(list: &[(&str, Option<String>, bool)]) -> String {
    format!("<div class=\"rows\">{}</div>", rows(list))
}
pub fn hint(t: &str) -> String {
    format!("<p class=\"hint\">{t}</p>")
}
pub fn empty(t: &str) -> String {
    format!("<p class=\"empty\">{t}</p>")
}
pub fn on_off(v: &Value) -> Option<String> {
    v.as_bool().map(|b| if b { "On" } else { "Off" }.into())
}
/// A piece of a circle around the middle of a dial, in degrees from the top.
pub fn arc(r: f64, a: f64, b: f64) -> String {
    let p = |d: f64| {
        let t = (d - 90.).to_radians();
        format!("{:.1} {:.1}", 150. + r * t.cos(), 130. + r * t.sin())
    };
    format!("M{}A{r} {r} 0 {} 1 {}", p(a), (b - a > 180.) as u8, p(b))
}
