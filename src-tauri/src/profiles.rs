use std::fs;
use std::path::{Path, PathBuf};

use gazedesk_core::config::Config;
use gazedesk_core::types::{MonitorLayoutSignature, ProfileData, ProfileInfo};
use tauri::{AppHandle, Manager};

const ACTIVE_PROFILE_FILE: &str = "active_profile.txt";

pub fn gazedesk_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(data) = app.path().data_dir() {
        return Ok(data.join("GazeDesk"));
    }
    app.path().app_data_dir().map_err(|e| e.to_string())
}

#[must_use]
pub fn profiles_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("profiles")
}

fn validate_profile_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
    {
        return Err(format!("invalid profile name '{name}'"));
    }
    Ok(())
}

#[must_use]
pub fn load_active_profile_name(app_data_dir: &Path) -> String {
    let path = app_data_dir.join(ACTIVE_PROFILE_FILE);
    if let Ok(raw) = fs::read_to_string(path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && validate_profile_name(trimmed).is_ok() {
            return trimmed.to_owned();
        }
    }
    "default".to_owned()
}

pub fn save_active_profile_name(app_data_dir: &Path, name: &str) -> Result<(), String> {
    validate_profile_name(name)?;
    fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    fs::write(app_data_dir.join(ACTIVE_PROFILE_FILE), name.trim()).map_err(|e| e.to_string())
}

#[must_use]
pub fn layouts_mismatch(saved: &MonitorLayoutSignature, cur: &MonitorLayoutSignature) -> bool {
    if saved.virtual_desktop != cur.virtual_desktop {
        return true;
    }
    if saved.monitors.len() != cur.monitors.len() {
        return true;
    }
    saved
        .monitors
        .iter()
        .zip(cur.monitors.iter())
        .any(|(a, b)| {
            a.id != b.id
                || a.rect != b.rect
                || a.is_primary != b.is_primary
                || (a.scale_factor - b.scale_factor).abs() > 1e-3
        })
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
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn save_profile_config(
    app_data_dir: &Path,
    name: &str,
    config: &Config,
    layout: Option<MonitorLayoutSignature>,
) -> Result<(), String> {
    validate_profile_name(name)?;
    let dir = profiles_root(app_data_dir).join(name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("profile.json");

    let existing = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ProfileData>(&raw).ok());

    let data = if let Some(mut prev) = existing {
        prev.name = name.to_owned();
        prev.config = config.clone();
        if let Some(l) = layout {
            prev.monitor_layout = Some(l);
        }
        prev
    } else {
        ProfileData {
            version: 1,
            name: name.to_owned(),
            config: config.clone(),
            ear_baseline: None,
            model_json: None,
            calibrated_at: None,
            median_error_px: None,
            monitor_layout: layout,
        }
    };

    let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    let _ = save_active_profile_name(app_data_dir, name);
    Ok(())
}

pub fn load_profile(
    app_data_dir: &Path,
    name: &str,
    current_layout: Option<&MonitorLayoutSignature>,
) -> Result<(Option<ProfileData>, ProfileInfo), String> {
    validate_profile_name(name)?;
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
        (Some(saved), Some(cur)) => layouts_mismatch(saved, cur),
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
    validate_profile_name(name)?;
    if name == "default" {
        return Err("cannot delete default profile".to_owned());
    }
    let dir = profiles_root(app_data_dir).join(name);
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazedesk_core::types::{MonitorInfo, RectI32};

    fn sample_layout(width: i32) -> MonitorLayoutSignature {
        let rect = RectI32 {
            x: 0,
            y: 0,
            width,
            height: 1080,
        };
        MonitorLayoutSignature {
            virtual_desktop: rect,
            monitors: vec![MonitorInfo {
                id: "DISPLAY1".to_owned(),
                name: "Primary".to_owned(),
                rect,
                scale_factor: 1.0,
                is_primary: true,
            }],
        }
    }

    #[test]
    fn profile_crud_and_layout_mismatch_work() {
        let tmp =
            std::env::temp_dir().join(format!("gazedesk_profile_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let cfg = Config {
            profile: "work".to_owned(),
            ..Default::default()
        };
        let saved_layout = sample_layout(1920);
        save_profile_config(&tmp, "work", &cfg, Some(saved_layout.clone())).expect("save");

        let (data, info) = load_profile(&tmp, "work", Some(&saved_layout)).expect("load matching");
        assert!(data.is_some());
        assert!(!info.layout_mismatch);

        let changed_layout = sample_layout(2560);
        let (_, mismatch_info) =
            load_profile(&tmp, "work", Some(&changed_layout)).expect("load mismatched");
        assert!(mismatch_info.layout_mismatch);

        let listed = list_profiles(&tmp, "work").expect("list");
        assert!(listed.iter().any(|p| p.name == "work" && p.active));

        assert!(delete_profile(&tmp, "default").is_err());
        delete_profile(&tmp, "work").expect("delete work");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_path_traversal_profile_names() {
        let tmp = std::env::temp_dir();
        assert!(save_profile_config(&tmp, "../evil", &Config::default(), None).is_err());
        assert!(load_profile(&tmp, "..\\evil", None).is_err());
    }
}
