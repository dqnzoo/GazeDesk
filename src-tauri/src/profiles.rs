use std::fs;
use std::path::{Path, PathBuf};

use gazedesk_core::config::Config;
use gazedesk_core::types::{MonitorLayoutSignature, ProfileData, ProfileInfo};

#[must_use]
pub fn profiles_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("profiles")
}

pub fn list_profiles(app_data_dir: &Path, active_name: &str) -> Result<Vec<ProfileInfo>, String> {
    let root = profiles_root(app_data_dir);
    if !root.exists() {
        return Ok(vec![ProfileInfo {
            name: "default".to_owned(),
            calibrated_at: None,
            median_error_px: None,
            layout_mismatch: false,
            active: active_name == "default",
        }]);
    }
    let mut out = Vec::new();
    let entries = fs::read_dir(&root).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            let profile_path = entry.path().join("profile.json");
            if let Ok(raw) = fs::read_to_string(&profile_path) {
                if let Ok(data) = serde_json::from_str::<ProfileData>(&raw) {
                    out.push(ProfileInfo {
                        name: data.name,
                        calibrated_at: data.calibrated_at,
                        median_error_px: data.median_error_px,
                        layout_mismatch: false,
                        active: name == active_name,
                    });
                    continue;
                }
            }
            out.push(ProfileInfo {
                name: name.clone(),
                calibrated_at: None,
                median_error_px: None,
                layout_mismatch: false,
                active: name == active_name,
            });
        }
    }
    if out.is_empty() {
        out.push(ProfileInfo {
            name: "default".to_owned(),
            calibrated_at: None,
            median_error_px: None,
            layout_mismatch: false,
            active: active_name == "default",
        });
    }
    Ok(out)
}

pub fn save_profile_config(
    app_data_dir: &Path,
    name: &str,
    config: &Config,
    layout: Option<MonitorLayoutSignature>,
) -> Result<(), String> {
    let dir = profiles_root(app_data_dir).join(name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("profile.json");
    let data = ProfileData {
        version: 1,
        name: name.to_owned(),
        config: config.clone(),
        ear_baseline: None,
        model_json: None,
        calibrated_at: None,
        median_error_px: None,
        monitor_layout: layout,
    };
    let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn load_profile(
    app_data_dir: &Path,
    name: &str,
    current_layout: Option<&MonitorLayoutSignature>,
) -> Result<(Option<ProfileData>, ProfileInfo), String> {
    let path = profiles_root(app_data_dir).join(name).join("profile.json");
    if !path.exists() {
        return Ok((
            None,
            ProfileInfo {
                name: name.to_owned(),
                calibrated_at: None,
                median_error_px: None,
                layout_mismatch: false,
                active: true,
            },
        ));
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let data: ProfileData = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let layout_mismatch = match (&data.monitor_layout, current_layout) {
        (Some(saved), Some(cur)) => saved != cur,
        _ => false,
    };
    let info = ProfileInfo {
        name: data.name.clone(),
        calibrated_at: data.calibrated_at.clone(),
        median_error_px: data.median_error_px,
        layout_mismatch,
        active: true,
    };
    Ok((Some(data), info))
}

pub fn delete_profile(app_data_dir: &Path, name: &str) -> Result<(), String> {
    if name == "default" {
        return Err("cannot delete default profile".to_owned());
    }
    let dir = profiles_root(app_data_dir).join(name);
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
