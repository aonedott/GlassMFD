//! Builds the scripts, data, planet maps and fonts in src and its folders into the programs, each at its own address, so a new one needs no code here.
use std::{env, fmt::Write, fs, path::Path};

fn add(dir: &Path, at: &str, list: &mut String) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    for f in files {
        let name = f.file_name().unwrap().to_str().unwrap();
        if f.is_dir() {
            add(&f, &format!("{at}{name}/"), list);
            continue;
        }
        let kind = match f.extension().and_then(|e| e.to_str()) {
            Some("js") => "text/javascript; charset=utf-8",
            Some("json") => "application/json; charset=utf-8",
            Some("txt") => "text/plain; charset=utf-8",
            Some("webp") => "image/webp",
            Some("woff2") => "font/woff2",
            _ => continue,
        };
        writeln!(list, "({:?}, {kind:?}, include_bytes!({:?})),", format!("{at}{name}"), fs::canonicalize(&f).unwrap().to_str().unwrap()).unwrap();
    }
}

fn main() {
    // The number in VERSION goes into the programs, so that a hub can tell its companions and pages.
    println!("cargo:rerun-if-changed=VERSION");
    println!("cargo:rustc-env=GLASSPIT_VERSION={}", fs::read_to_string("VERSION").unwrap().trim().trim_start_matches('v'));
    let mut list = String::new();
    add(Path::new("src"), "/", &mut list);
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), format!("static FILES: &[(&str, &str, &[u8])] = &[\n{list}];\n")).unwrap();
}
