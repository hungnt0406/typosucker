// Prevents an extra console window on Windows release builds (not a supported target).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    typosucker_lib::run()
}
