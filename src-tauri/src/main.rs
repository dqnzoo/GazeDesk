#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let _dpi_ok = gazedesk_platform::dpi::enable_per_monitor_dpi_awareness();
    gazedesk_lib::run();
}
