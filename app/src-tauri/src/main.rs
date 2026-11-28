// Prevents an extra console window on Windows dev builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    fathom_app::run()
}
