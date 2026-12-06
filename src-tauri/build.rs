fn main() {
    let attrs =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "ingest_frame",
            "report_camera_event",
            "send_preview_frame",
            "get_config",
            "get_engine_state",
            "save_config",
            "list_profiles",
            "select_profile",
            "delete_profile",
            "set_preview_active",
            "start_switch_capture",
            "cancel_switch_capture",
            "start_calibration",
            "cancel_calibration",
            "quick_correction",
            "set_mode",
            "selector_choose",
            "keyboard_key",
            "pause",
            "resume",
            "confirm_risky",
            "magnifier_click",
            "magnifier_dismiss",
            "quit_app",
        ]));
    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}
