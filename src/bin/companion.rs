#![windows_subsystem = "windows"]

fn main() {
    #[cfg(windows)]
    std::process::exit(glasspit::companion::main());
}
