//! The facts, services and shops beside the star map, from guide.json, made by tools/guide.py. What it doesn't have is shown as not known.
use super::map::{Chart, KINDS, Pos, SMALL, Thing, V, gap, turn};
use super::read::{dist, list, num};
use crate::draw::esc;
use serde_json::Value;
use std::collections::HashSet;

const SIZES: [&str; 5] = ["XS", "S", "M", "L", "XL"];
pub const SEEK: [(&str, &[&str]); 12] = [
    ("Refinery", &["Refinery"]), ("Medical", &["Clinic", "Hospital"]), ("Repair and refuel", &["Repair, refuel and rearm", "Repair", "Refuel"]), ("Cargo elevator", &["Freight elevator", "Loading dock"]), ("Large pads", &["Landing Pad L", "Landing Pad XL"]),
    ("Ships for sale", &["Ships for sale", "Ships for sale and rent"]), ("Ship rental", &["Ship rental", "Ships for sale and rent"]), ("Ship parts", &["Ship parts and weapons"]), ("Weapons", &["Personal weapons"]), ("Armor", &["Armor"]), ("Clothing", &["Clothing"]), ("Food", &["Food"]),
];

#[derive(Default)]
pub struct Guide {
    g: Value,
    pub open: HashSet<String>,
    pub seek: Option<usize>,
    pub good: Option<usize>,
    pub text: String, // what is looked for
}

/// What the guide has to know about the map while it writes.
pub struct Around<'a> {
    pub chart: &'a Chart,
    pub p: Option<&'a Pos>,
    pub s: &'a Value,
}

fn row(name: &str, right: &str, small: &str) -> String {
    let small = if small.is_empty() { String::new() } else { format!("<small>{}</small>", esc(small)) };
    format!("<div class=\"row\"><span>{}</span><span>{}{small}</span></div>", esc(name), esc(right))
}
fn price(v: f64) -> String {
    num(v, 0) + "\u{a0}aUEC"
}
fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty())
}
fn low(a: &str) -> String {
    a.to_lowercase()
}

impl Around<'_> {
    fn away(&self, t: &Thing) -> Option<f64> {
        let p = self.p?;
        (t.sys == p.system).then(|| p.at.map(|at| gap(at, self.chart.spot(t, Some(p))))).flatten()
    }
    fn link(&self, t: usize, right: &str, small: &str) -> String {
        let small = if small.is_empty() { String::new() } else { format!("<small>{}</small>", esc(small)) };
        format!("<button class=\"row\" data-do=\"map pick {t}\"><span>{}{small}</span><span>{}</span></button>", esc(&self.chart.all[t].name), esc(right))
    }
    fn near(&self, l: impl Iterator<Item = usize>) -> Vec<(usize, Option<f64>)> {
        let mut l: Vec<_> = l.map(|t| (t, self.away(&self.chart.all[t]))).collect();
        l.sort_by(|a, b| a.1.unwrap_or(1e99).total_cmp(&b.1.unwrap_or(1e99)).then_with(|| low(&self.chart.all[a.0].name).cmp(&low(&self.chart.all[b.0].name))));
        l
    }
    /// Many small sites share a name, so those show where they are.
    fn line(&self, (n, d): (usize, Option<f64>)) -> String {
        let t = &self.chart.all[n];
        let twice = t.body.is_some() && self.chart.all.iter().filter(|o| o.name == t.name && o.sys == t.sys).count() > 1;
        self.link(n, &d.map_or_else(|| if t.body.is_some() { String::new() } else { kind(t).into() }, dist), &if twice { coords(t.at) } else { String::new() })
    }
}
pub fn kind(t: &Thing) -> &'static str {
    KINDS.iter().find(|k| k.0 == t.kind).map_or("", |k| k.1)
}
fn angle(v: f64, a: &str, b: &str) -> String {
    num(v.abs(), 1) + "\u{b0} " + if v < 0. { b } else { a }
}
fn coords([x, y, z]: V) -> String {
    angle((z / (x * x + y * y + z * z).sqrt()).asin().to_degrees(), "N", "S") + ", " + &angle(y.atan2(x).to_degrees(), "E", "W")
}

impl Guide {
    pub fn ready(&mut self) -> bool {
        if self.g.is_null() {
            self.g = super::file("/guide.json").and_then(|f| serde_json::from_slice(f).ok()).unwrap_or(Value::Bool(false));
        }
        self.g.is_object()
    }
    fn fold(&self, key: &str, name: &str, right: &str, inside: impl FnOnce() -> String) -> String {
        let on = self.open.contains(key);
        format!("<button class=\"row\" data-do=\"map fold {}\" aria-expanded=\"{on}\"><span>{}</span><span>{}</span></button>", esc(key), esc(name), esc(right)) + &if on { format!("<div class=\"fold\">{}</div>", inside()) } else { String::new() }
    }
    fn offered(&self, t: &Thing) -> Vec<&str> {
        let f = &self.g["places"][&*t.id];
        list(&f["has"]).iter().filter_map(|i| self.g["services"][i.as_u64()? as usize].as_str()).chain(list(&f["told"]).iter().filter_map(Value::as_str)).collect()
    }
    fn source(&self) -> String {
        let build: Vec<&str> = self.g["build"].as_str().unwrap_or("").split('.').take(2).collect();
        format!("<p class=\"hint\">From the files of Alpha {}. Shops and prices were reported by players to UEX, as of {}, and can differ in the game.</p>", esc(&build.join(".")), self.g["prices"].as_str().unwrap_or(""))
    }

    /// `titled`: nothing else on the page says which place this is.
    pub fn about(&self, a: &Around, n: usize, titled: bool) -> String {
        let t = &a.chart.all[n];
        let title = if titled { format!("<h2>{}{}</h2>", esc(&t.name), if t.kind == "star" { " system" } else { "" }) } else { String::new() };
        title + &if t.solid { self.body(a, n) } else { self.place(a, t) } + &self.source()
    }

    fn listed(&self, a: &Around, places: &[usize]) -> String {
        KINDS.iter().map(|(k, name)| {
            let l: Vec<usize> = places.iter().copied().filter(|&t| a.chart.all[t].kind == *k).collect();
            if l.is_empty() { String::new() } else { self.fold(&format!("k{k}"), name, &num(l.len() as f64, 0), || a.near(l.iter().copied()).into_iter().map(|l| a.line(l)).collect()) }
        }).collect()
    }
    fn body(&self, a: &Around, n: usize) -> String {
        let (c, b) = (a.chart, &a.chart.all[n]);
        let f = &self.g["bodies"][&*b.id];
        let star = b.kind == "star";
        let env = &a.s["actor"]["environment"];
        let here = env.is_object() && a.p.is_some_and(|p| p.body == Some(n));
        let places: Vec<usize> = (c.bodies..c.all.len()).filter(|&t| if star { c.all[t].sys == b.sys && c.all[t].body.is_none() } else { c.all[t].body == Some(n) }).collect();
        let moons: Vec<usize> = (0..c.bodies).filter(|&t| if star { c.all[t].sys == b.sys && c.all[t].kind == "planet" } else { c.all[t].parent == Some(n) }).collect();
        let some = |k: &str, name: &str, show: &dyn Fn(f64) -> String, small: &str| f[k].as_f64().filter(|v| *v != 0. || k == "temp").map_or(String::new(), |v| row(name, &show(v), small));
        let mut h = text(f, "text").map_or(String::new(), |t| format!("<p>{}</p>", esc(t)));
        if !star {
            h += "<div class=\"rows\">";
            if here {
                h += &row("Where you are now", &(num(env["external_temperature"].as_f64().unwrap_or(0.), 0) + " \u{b0}C"), if env["breathable_atmosphere"] == true { "Breathable air" } else { "Air not safe to breathe" });
            }
            h += &row("Air", text(f, "air").unwrap_or("Not known"), "");
            h += &text(f, "law").map_or(String::new(), |l| row("Owner", l, ""));
            h += &some("g", "Gravity", &|v| num(v, 2) + " g", "");
            h += &some("bar", "Air pressure", &|v| num(v, 2) + " bar", "");
            h += &some("temp", "Base temperature", &|v| num(v, 0) + " \u{b0}C", "Changes with height and time of day");
            h += &some("day", "Day length", &|v| num(v, 1) + " hours", "");
            h += &row("Radius", &(num(b.r / 1000., 0) + " km"), "");
            h += &some("sky", "Atmosphere up to", &dist, "");
            h += &some("qt", "Quantum travel from", &|v| dist(v) + " up", "");
            let plants = words(&f["plants"]);
            if !plants.is_empty() {
                h += &row("Plants to gather", &plants, "");
            }
            h += "</div>";
        }
        let regions = words(&f["regions"]);
        if !regions.is_empty() {
            h += &format!("<p class=\"hint\">Regions: {}</p>", esc(&regions));
        }
        let ores: String = [("ship", "Mined by ship"), ("roc", "Mined by vehicle"), ("hand", "Mined by hand")].iter().map(|(k, name)| {
            let l = list(&f[*k]);
            if l.is_empty() { String::new() } else { self.fold(k, name, &format!("{} ore{}", l.len(), if l.len() == 1 { "" } else { "s" }), || l.iter().map(|o| row(o[0].as_str().unwrap_or(""), &plain(&o[1]), "")).collect()) }
        }).collect();
        if !ores.is_empty() {
            h += &format!("<h2>Mining</h2><div>{ores}</div>");
        }
        if !moons.is_empty() {
            h += &format!("<h2>{}</h2><div>{}</div>", if star { "Planets" } else { "Around it" }, moons.iter().map(|&t| a.link(t, kind(&c.all[t]), "")).collect::<String>());
        }
        if star {
            h += &format!("<h2>Other systems</h2><div>{}</div>", (0..c.bodies).filter(|&t| c.all[t].kind == "star" && t != n).map(|t| a.link(t, "Star system", "")).collect::<String>());
        }
        if !places.is_empty() {
            h += &format!("<h2>Places</h2><div>{}</div>", self.listed(a, &places));
        }
        h
    }

    fn goods(&self, l: &[Value], key: &str) -> String {
        type Good<'a> = (&'a str, f64, f64);
        let mut groups: Vec<(&str, Vec<Good>)> = vec![];
        for g in l.chunks_exact(3) {
            let n = g[0].as_u64().unwrap_or(0) as usize;
            let group = self.g["groups"][self.g["goodGroup"][n].as_u64().unwrap_or(0) as usize].as_str().unwrap_or("");
            let one = (self.g["goods"][n].as_str().unwrap_or(""), g[1].as_f64().unwrap_or(0.), g[2].as_f64().unwrap_or(0.));
            match groups.iter_mut().find(|o| o.0 == group) {
                Some(o) => o.1.push(one),
                None => groups.push((group, vec![one])),
            }
        }
        groups.iter_mut().for_each(|g| g.1.sort_by_key(|g| low(g.0)));
        groups.sort_by_key(|g| low(g.0));
        let show = |l: &[Good]| l.iter().map(|&(n, buy, sell)| row(n, &if buy != 0. { price(buy) } else { format!("Sell for {}", price(sell)) }, &if buy != 0. && sell != 0. { format!("Sell for {}", price(sell)) } else { String::new() })).collect::<String>();
        match &groups[..] {
            [(name, l)] => format!("<p class=\"hint\">{}</p>", esc(name)) + &show(l),
            all => all.iter().map(|(g, l)| self.fold(&format!("{key}{g}"), g, &num(l.len() as f64, 0), || show(l))).collect(),
        }
    }
    fn place(&self, a: &Around, t: &Thing) -> String {
        let f = &self.g["places"][&*t.id];
        let all = self.offered(t);
        let sizes = |w: &str| SIZES.iter().filter(|s| all.contains(&&*format!("{w} {s}"))).copied().collect::<Vec<_>>().join(", ");
        let (told, known, hangars) = (words(&f["pads"]), sizes("Landing Pad"), sizes("Hangar"));
        let pads = if known.is_empty() { &told } else { &known };
        let rest: Vec<&str> = all.iter().copied().filter(|n| !n.starts_with("Landing Pad ") && !n.starts_with("Hangar ")).collect();
        let shops = list(&self.g["shops"][&*t.id]);
        let small = SMALL.contains(&&*t.kind);
        let day = t.body.and_then(|b| {
            let [x, y, z] = turn(a.chart.all[b].at.map(|v| -v), -*a.p?.turned.get(&b)?);
            Some(x * t.at[0] + y * t.at[1] + z * t.at[2] > 0.)
        });
        let mut h = text(f, "note").map_or(String::new(), |n| format!("<p>{}</p>", esc(n))) + "<div class=\"rows\">";
        for (k, name) in [("type", "Type"), ("by", "Held by"), ("law", "Law")] {
            h += &text(f, k).map_or(String::new(), |v| row(name, v, ""));
        }
        if !pads.is_empty() || !small {
            let none = if f["pad"].is_null() { "Not known".into() } else { format!("Up to {} m", plain(&f["pad"])) };
            let by = if told.is_empty() { String::new() } else if known.is_empty() { "Reported by players".into() } else { format!("Players report {told}") };
            h += &row("Landing pads", if pads.is_empty() { &none } else { pads }, &by);
        }
        if !hangars.is_empty() {
            h += &row("Hangars", &hangars, "");
        }
        if !rest.is_empty() || !small {
            h += &row("Services", &if rest.is_empty() { "Not known".into() } else { rest.join(", ") }, "");
        }
        let yes = |k: &str| !matches!(&f[k], Value::Null | Value::Bool(false)) && f[k] != 0;
        if yes("safe") {
            h += &row("Armistice zone", "Weapons are off", "");
        }
        if yes("jam") {
            h += &row("Quantum jammer", "Yes", "");
        }
        if t.body.is_some() && t.kind != "station" {
            h += &row("Coordinates", &coords(t.at), "");
        }
        if let Some(day) = day {
            h += &row("Light right now", if day { "Day" } else { "Night" }, "");
        }
        h += "</div>";
        if !shops.is_empty() {
            let one = |(i, s): (usize, &Value)| {
                let l = list(&s[2]);
                self.fold(&format!("s{i}"), s[0].as_str().unwrap_or(""), &format!("{} item{}", num(l.len() as f64 / 3., 0), if l.len() == 3 { "" } else { "s" }), || self.goods(l, &format!("s{i}")) + &format!("<p class=\"hint\">Last report {}</p>", s[1].as_str().unwrap_or("")))
            };
            h += &format!("<h2>Shops</h2><div>{}</div>", shops.iter().enumerate().map(one).collect::<String>());
        } else if !small {
            h += "<p class=\"hint\">No shops are listed here.</p>";
        }
        h
    }

    pub fn chips(&self) -> String {
        SEEK.iter().enumerate().map(|(i, s)| format!("<button class=\"act\" data-do=\"map seek {i}\" aria-pressed=\"{}\">{}</button>", self.seek == Some(i), s.0)).collect()
    }
    pub fn results(&self, a: &Around) -> String {
        let c = a.chart;
        let goods = list(&self.g["goods"]);
        let group = |i: usize| self.g["groups"][self.g["goodGroup"][i].as_u64().unwrap_or(0) as usize].as_str().unwrap_or("");
        let inside = |t: &Thing| t.body.map_or(t.sys.clone(), |b| c.all[b].name.clone());
        if let Some(good) = self.good {
            let mut l: Vec<(usize, &str, f64, f64)> = vec![];
            for (n, t) in c.all.iter().enumerate().skip(c.bodies) {
                for s in list(&self.g["shops"][&*t.id]) {
                    l.extend(list(&s[2]).chunks_exact(3).filter(|g| g[0] == good).map(|g| (n, s[0].as_str().unwrap_or(""), g[1].as_f64().unwrap_or(0.), g[2].as_f64().unwrap_or(0.))));
                }
            }
            let side = |title: &str, mut l: Vec<(usize, &str, f64)>, up: bool| {
                l.retain(|o| o.2 != 0.);
                l.sort_by(|a, b| if up { a.2.total_cmp(&b.2) } else { b.2.total_cmp(&a.2) });
                if l.is_empty() {
                    return String::new();
                }
                format!("<h2>{title}</h2>") + &l.iter().map(|&(n, shop, v)| {
                    let t = &c.all[n];
                    let where_: Vec<String> = [Some(shop.to_string()).filter(|s| *s != t.name), Some(inside(t)), a.away(t).map(dist)].into_iter().flatten().collect();
                    a.link(n, &price(v), &where_.join(", "))
                }).collect::<String>()
            };
            return format!("<button class=\"act\" data-do=\"map back\">Back</button><p><b>{}</b><br><span class=\"hint\">{}</span></p>", esc(goods[good].as_str().unwrap_or("")), esc(group(good)))
                + &side("Where to buy it", l.iter().map(|o| (o.0, o.1, o.2)).collect(), true) + &side("Where to sell it", l.iter().map(|o| (o.0, o.1, o.3)).collect(), false) + &self.source();
        }
        if let Some(seek) = self.seek {
            let l = a.near((c.bodies..c.all.len()).filter(|&t| self.offered(&c.all[t]).iter().any(|n| SEEK[seek].1.contains(n))));
            let h: String = l.into_iter().take(60).map(|(t, d)| a.link(t, &d.map_or_else(|| kind(&c.all[t]).into(), dist), &inside(&c.all[t]))).collect();
            return if h.is_empty() { "<p class=\"empty\">Nothing is listed.</p>".into() } else { h };
        }
        let q = low(self.text.trim());
        if q.chars().count() < 2 {
            return String::new();
        }
        let inner = format!(" {q}");
        let rank = |n: &str| {
            let n = low(n);
            if n.starts_with(&q) { 0 } else if n.contains(&inner) { 1 } else if n.contains(&q) { 2 } else { 9 }
        };
        let mut places: Vec<(usize, i32)> = c.all.iter().enumerate().map(|(i, t)| (i, rank(&t.name))).filter(|r| r.1 < 9).collect();
        places.sort_by_key(|&(i, r)| (r, SMALL.contains(&&*c.all[i].kind), low(&c.all[i].name)));
        let mut things: Vec<(usize, i32)> = goods.iter().enumerate().map(|(i, g)| (i, rank(g.as_str().unwrap_or("")))).filter(|r| r.1 < 9).collect();
        things.sort_by_key(|&(i, r)| (r, low(goods[i].as_str().unwrap_or(""))));
        let mut h = String::new();
        if !places.is_empty() {
            h += "<h2>Places</h2>";
            h += &places.iter().take(25).map(|&(t, _)| a.link(t, kind(&c.all[t]), &inside(&c.all[t]))).collect::<String>();
        }
        if !things.is_empty() {
            h += "<h2>Things to buy or sell</h2>";
            h += &things.iter().take(25).map(|&(i, _)| format!("<button class=\"row\" data-do=\"map good {i}\"><span>{}</span><span>{}</span></button>", esc(goods[i].as_str().unwrap_or("")), esc(group(i)))).collect::<String>();
        }
        if h.is_empty() { "<p class=\"empty\">Nothing found.</p>".into() } else { h }
    }
}

fn plain(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), Into::into)
}
fn words(v: &Value) -> String {
    list(v).iter().map(plain).collect::<Vec<_>>().join(", ")
}
