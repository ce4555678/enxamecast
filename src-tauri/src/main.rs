// Hides the extra console on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    enxamecast_lib::run()
}
