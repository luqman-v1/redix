// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if redix_app_lib::mcp::maybe_run_from_args() {
        return;
    }
    redix_app_lib::run()
}
