//! Builds every script, data file and planet map in src into the programs, each at its own address, so a new one needs no code here.
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let mut list = String::new();
    for (dir, at) in [("src", "/"), ("src/planets", "/planets/")] {
        println!("cargo:rerun-if-changed={dir}");
        let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        for f in files {
            let kind = match f.extension().and_then(|e| e.to_str()) {
                Some("js") => "text/javascript; charset=utf-8",
                Some("json") => "application/json; charset=utf-8",
                Some("webp") => "image/webp",
                _ => continue,
            };
            let name = f.file_name().unwrap().to_str().unwrap();
            writeln!(list, "({:?}, {kind:?}, include_bytes!({:?})),", format!("{at}{name}"), fs::canonicalize(&f).unwrap().to_str().unwrap()).unwrap();
        }
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), format!("static FILES: &[(&str, &str, &[u8])] = &[\n{list}];\n")).unwrap();
}
