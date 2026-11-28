use std::fs;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use tracing_subscriber::filter::LevelFilter;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientConfig {
    pub log_level: String,
    pub ignore_certificate_errors: bool,
    pub pixel_perfect_overlay: bool,
    pub pixel_perfect_objects: bool,
    pub object_capture: String,
    pub remote_debugging: bool,
    pub max_object_fps: u32,
    pub apk_assets: bool,
    pub external_plugins: bool,
}

impl Default for ClientConfig {
    fn default() -> Self {
        ClientConfig {
            log_level: "info".to_owned(),
            ignore_certificate_errors: false,
            pixel_perfect_overlay: false,
            pixel_perfect_objects: true,
            object_capture: "hardware".to_owned(),
            remote_debugging: false,
            max_object_fps: 0,
            apk_assets: true,
            external_plugins: false,
        }
    }
}

impl ClientConfig {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }
}

pub fn parse_log_level(value: &str) -> Option<LevelFilter> {
    LevelFilter::from_str(value.trim().to_ascii_lowercase().as_str()).ok()
}

pub fn read_config(path: &Path) -> (ClientConfig, Option<String>) {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (ClientConfig::default(), None);
        }
        Err(error) => {
            return (
                ClientConfig::default(),
                Some(format!("cannot read configuration: {error}")),
            );
        }
    };

    match serde_json::from_str::<ClientConfig>(&contents) {
        Ok(config) => {
            if parse_log_level(&config.log_level).is_none() {
                let warning = format!("unknown log level {:?}; using info", config.log_level);
                return (
                    ClientConfig {
                        log_level: "info".to_owned(),
                        ..config
                    },
                    Some(warning),
                );
            }

            (config, None)
        }
        Err(error) => (
            ClientConfig::default(),
            Some(format!("cannot parse configuration: {error}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_config_uses_defaults() {
        let path = std::env::temp_dir().join(format!(
            "samp-cef-android-missing-config-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        assert_eq!(read_config(&path), (ClientConfig::default(), None));
    }

    #[test]
    fn parses_supported_log_levels_case_insensitively() {
        assert_eq!(parse_log_level("off"), Some(LevelFilter::OFF));
        assert_eq!(parse_log_level("ERROR"), Some(LevelFilter::ERROR));
        assert_eq!(parse_log_level(" warn "), Some(LevelFilter::WARN));
        assert_eq!(parse_log_level("trace"), Some(LevelFilter::TRACE));
        assert_eq!(parse_log_level("verbose"), None);
    }
}
