use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn validate_profile_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
    {
        return Err(format!("invalid profile name '{name}'"));
    }
    Ok(trimmed)
}

fn format_utc_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[must_use]
pub fn load_active_profile_name(app_data_dir: &Path) -> String {
    let path = app_data_dir.join(ACTIVE_PROFILE_FILE);
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(trimmed) = validate_profile_name(&raw) {
            return trimmed.to_owned();
        }
    }
    "default".to_owned()
}

pub fn save_active_profile_name(app_data_dir: &Path, name: &str) -> Result<(), String> {
    let trimmed = validate_profile_name(name)?;
    fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    fs::write(app_data_dir.join(ACTIVE_PROFILE_FILE), trimmed).map_err(|e| e.to_string())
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
    let active_trimmed = active_name.trim();
    let root = profiles_root(app_data_dir);
    if !root.exists() {
        return Ok(vec![ProfileInfo {
            name: "default".to_owned(),
            calibrated_at: None,
            median_error_px: None,
            layout_mismatch: false,
            active: active_trimmed == "default",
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
                        active: name == active_trimmed,
                    });
                    continue;
                }
            }
            out.push(ProfileInfo {
                name: name.clone(),
                calibrated_at: None,
                median_error_px: None,
                layout_mismatch: false,
                active: name == active_trimmed,
            });
        }
    }
    if out.is_empty() {
        out.push(ProfileInfo {
            name: "default".to_owned(),
            calibrated_at: None,
            median_error_px: None,
            layout_mismatch: false,
            active: active_trimmed == "default",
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
    let trimmed = validate_profile_name(name)?;
    let dir = profiles_root(app_data_dir).join(trimmed);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("profile.json");

    let existing = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ProfileData>(&raw).ok());

    let data = if let Some(mut prev) = existing {
        prev.name = trimmed.to_owned();
        prev.config = config.clone();
        if let Some(l) = layout {
            prev.monitor_layout = Some(l);
        }
        prev
    } else {
        ProfileData {
            version: 1,
            name: trimmed.to_owned(),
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
    let _ = save_active_profile_name(app_data_dir, trimmed);
    Ok(())
}

pub fn save_profile_calibration(
    app_data_dir: &Path,
    name: &str,
    model_json: Option<String>,
    ear_baseline: Option<[f32; 2]>,
    median_error_px: f64,
    monitor_layout: MonitorLayoutSignature,
) -> Result<ProfileData, String> {
    let trimmed = validate_profile_name(name)?;
    let dir = profiles_root(app_data_dir).join(trimmed);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("profile.json");

    let existing = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ProfileData>(&raw).ok());

    let mut data = existing.unwrap_or_else(|| ProfileData {
        version: 1,
        name: trimmed.to_owned(),
        config: Config {
            profile: trimmed.to_owned(),
            ..Default::default()
        },
        ear_baseline: None,
        model_json: None,
        calibrated_at: None,
        median_error_px: None,
        monitor_layout: None,
    });

    data.name = trimmed.to_owned();
    if let Some(mj) = model_json {
        data.model_json = Some(mj);
    }
    if let Some(eb) = ear_baseline {
        data.ear_baseline = Some(eb);
    }
    data.calibrated_at = Some(format_utc_timestamp_now());
    data.median_error_px = Some(median_error_px);
    data.monitor_layout = Some(monitor_layout);

    let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    let _ = save_active_profile_name(app_data_dir, trimmed);
    Ok(data)
}

pub fn load_profile(
    app_data_dir: &Path,
    name: &str,
    current_layout: Option<&MonitorLayoutSignature>,
) -> Result<(Option<ProfileData>, ProfileInfo), String> {
    let trimmed = validate_profile_name(name)?;
    let path = profiles_root(app_data_dir)
        .join(trimmed)
        .join("profile.json");
    if !path.exists() {
        return Ok((
            None,
            ProfileInfo {
                name: trimmed.to_owned(),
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
    let trimmed = validate_profile_name(name)?;
    if trimmed == "default" {
        return Err("cannot delete default profile".to_owned());
    }
    let dir = profiles_root(app_data_dir).join(trimmed);
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazedesk_core::model::{model_from_json, CalibrationSample, GazeModel, KernelRidgeModel};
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
        assert!(
            save_profile_calibration(&tmp, "../evil", None, None, 12.0, sample_layout(1920))
                .is_err()
        );
    }

    #[test]
    fn save_profile_calibration_persists_non_ridge_model_and_ear_baseline() {
        let tmp =
            std::env::temp_dir().join(format!("gazedesk_profile_cal_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let mut cfg = Config {
            profile: "custom".to_owned(),
            ..Default::default()
        };
        cfg.click.dwell_ms = 1250;
        let layout = sample_layout(1920);
        save_profile_config(&tmp, " custom ", &cfg, Some(layout.clone())).expect("save config");

        let mut samples = Vec::new();
        for i in 0..9 {
            let fx = (i as f64) * 0.1 - 0.4;
            let fy = ((i / 3) as f64) * 0.1 - 0.1;
            let mut feat = [0.0f64; 15];
            feat[0] = fx;
            feat[1] = fy;
            feat[2] = fx;
            feat[3] = fy;
            feat[4] = fx;
            feat[5] = fy;
            feat[14] = 1.0;
            samples.push(CalibrationSample::unweighted(
                feat,
                960.0 + fx * 600.0,
                540.0 + fy * 400.0,
            ));
        }
        let kmodel = KernelRidgeModel::fit(&samples, 0.25, 0.1).expect("fit kernel ridge");
        let model_json = kmodel.to_json().expect("serialize kernel ridge");
        let ear = [0.31_f32, 0.29_f32];

        let saved = save_profile_calibration(
            &tmp,
            " custom ",
            Some(model_json),
            Some(ear),
            18.5,
            layout.clone(),
        )
        .expect("save calibration");

        assert_eq!(saved.name, "custom");
        assert_eq!(saved.config.click.dwell_ms, 1250);
        assert_eq!(saved.ear_baseline, Some(ear));
        assert_eq!(saved.median_error_px, Some(18.5));
        assert!(saved.calibrated_at.is_some());

        let (loaded_opt, info) = load_profile(&tmp, "custom", Some(&layout)).expect("load");
        let loaded = loaded_opt.expect("profile exists");
        assert!(!info.layout_mismatch);
        assert_eq!(loaded.config.click.dwell_ms, 1250);
        assert_eq!(loaded.ear_baseline, Some(ear));
        let reloaded_model =
            model_from_json(loaded.model_json.as_deref().expect("model json present"))
                .expect("reload kernel ridge via model_from_json");
        assert_eq!(reloaded_model.kind_name(), "kernel_ridge_rbf");

        let _ = fs::remove_dir_all(&tmp);
    }
}
