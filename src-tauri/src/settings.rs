use crate::session::Session;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    #[default]
    Lid,
    Play,
    Pulse,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub keep_display_awake: bool,
    pub stay_awake_with_lid_closed: bool,
    pub default_duration_seconds: Option<u64>,
    pub battery_threshold: u8,
    pub appearance: Appearance,
    pub show_countdown: bool,
    pub hide_countdown_seconds: bool,
    pub show_in_dock: bool,
    pub start_at_login: bool,
    pub hotkey: String,
    pub icon_style: IconStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_display_awake: true,
            stay_awake_with_lid_closed: false,
            default_duration_seconds: None,
            battery_threshold: 0,
            appearance: Appearance::System,
            show_countdown: true,
            hide_countdown_seconds: false,
            show_in_dock: false,
            start_at_login: false,
            hotkey: String::new(),
            icon_style: IconStyle::Lid,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        Session::new(self.default_duration_seconds, Instant::now())?;
        if self.battery_threshold > 50 || !self.battery_threshold.is_multiple_of(5) {
            return Err("电量阈值须为 0 到 50 之间的 5 的倍数。".into());
        }
        Ok(())
    }
}

pub fn load(path: &Path) -> Result<Settings, String> {
    match fs::read(path) {
        Ok(contents) => {
            let settings: Settings = serde_json::from_slice(&contents)
                .map_err(|error| format!("无法解析设置文件：{error}"))?;
            settings.validate()?;
            Ok(settings)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(format!("无法读取设置文件：{error}")),
    }
}

pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    save_json(path, settings)
}

pub fn save_json(path: &Path, data: &impl Serialize) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let mut temporary = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer_pretty(&mut temporary, data)?;
    temporary.flush()?;
    temporary.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_defaults_and_valid_settings_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        assert!(load(&path).unwrap() == Settings::default());
        let settings = Settings {
            battery_threshold: 25,
            icon_style: IconStyle::Pulse,
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        assert!(load(&path).unwrap() == settings);
        save(&path, &Settings::default()).unwrap();
        assert!(load(&path).unwrap() == Settings::default());
    }

    #[test]
    fn malformed_and_invalid_values_fail_validation() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, b"{").unwrap();
        assert!(load(&path).is_err());
        fs::write(&path, br#"{"batteryThreshold":51}"#).unwrap();
        assert!(load(&path).is_err());
        fs::write(&path, br#"{"defaultDurationSeconds":0}"#).unwrap();
        assert!(load(&path).is_err());
    }
}
