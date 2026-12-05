#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if lumen_lib::maybe_run_taskbar_guardian() {
        return;
    }
    lumen_lib::run();
}
