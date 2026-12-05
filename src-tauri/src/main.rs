#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gazedesk_core::traits::InputInjector;
use gazedesk_core::types::Action;
use gazedesk_platform::injector::WinInputInjector;

fn main() {
    let _dpi_ok = gazedesk_platform::dpi::enable_per_monitor_dpi_awareness();
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut inj = WinInputInjector::new();
        let _ = inj.execute(&Action::ReleaseAll);
        original_hook(info);
    }));
    gazedesk_lib::run();
}
