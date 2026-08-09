use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    model: Option<String>,
    timeout_seconds: Option<u64>,
    max_candidates: Option<usize>,
    debug: Option<bool>,
    include_directory: Option<bool>,
    include_git: Option<bool>,
    api_key: Option<String>,
    keys: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigOverrides {
    pub model: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub max_candidates: Option<usize>,
    pub debug: Option<bool>,
    pub include_directory: Option<bool>,
    pub include_git: Option<bool>,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    pub model: String,
    #[serde(with = "duration_seconds")]
    pub timeout: Duration,
    pub max_candidates: usize,
    pub debug: bool,
    pub include_directory: bool,
    pub include_git: bool,
    #[serde(skip_serializing)]
    pub api_key: Option<String>,
    #[serde(skip_serializing)]
    pub openai_base_url: Option<String>,
    pub config_path: PathBuf,
    pub warnings: Vec<String>,
    pub keys: BTreeMap<String, String>,
}

impl Config {
    pub fn load(overrides: ConfigOverrides) -> Result<Self> {
        let config_path = overrides
            .config_path
            .clone()
            .unwrap_or_else(default_config_path);
        let file = read_file_config(&config_path)?;
        let mut warnings = Vec::new();
        if file.api_key.is_some() {
            warnings.push(
                "api_key in config is discouraged; use OPENAI_API_KEY or a credential command"
                    .into(),
            );
        }

        let model = overrides
            .model
            .or_else(|| env::var("FZAI_MODEL").ok())
            .or(file.model)
            .unwrap_or_else(|| "gpt-5-mini".into());
        let timeout_seconds = overrides
            .timeout_seconds
            .or_else(|| env_parse("FZAI_TIMEOUT_SECONDS"))
            .or(file.timeout_seconds)
            .unwrap_or(20);
        let max_candidates = overrides
            .max_candidates
            .or_else(|| env_parse("FZAI_MAX_CANDIDATES"))
            .or(file.max_candidates)
            .unwrap_or(4);
        if !(1..=4).contains(&max_candidates) {
            bail!("max_candidates must be between 1 and 4");
        }

        Ok(Self {
            model,
            timeout: Duration::from_secs(timeout_seconds.clamp(1, 120)),
            max_candidates,
            debug: overrides
                .debug
                .or_else(|| env_bool("FZAI_DEBUG"))
                .or(file.debug)
                .unwrap_or(false),
            include_directory: overrides
                .include_directory
                .or_else(|| env_bool("FZAI_INCLUDE_DIRECTORY"))
                .or(file.include_directory)
                .unwrap_or(false),
            include_git: overrides
                .include_git
                .or_else(|| env_bool("FZAI_INCLUDE_GIT"))
                .or(file.include_git)
                .unwrap_or(false),
            api_key: env::var("OPENAI_API_KEY").ok().or(file.api_key),
            openai_base_url: env::var("OPENAI_BASE_URL").ok(),
            config_path,
            warnings,
            keys: file.keys.unwrap_or_default(),
        })
    }
}

#[must_use]
pub fn default_config_path() -> PathBuf {
    ProjectDirs::from("dev", "fzai", "fzai").map_or_else(
        || PathBuf::from("fzai.toml"),
        |dirs| dirs.config_dir().join("config.toml"),
    )
}

fn read_file_config(path: &Path) -> Result<FileConfig> {
    match fs::read_to_string(path) {
        Ok(contents) => toml::from_str(&contents)
            .with_context(|| format!("invalid configuration at {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(FileConfig::default()),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
    env::var(name).ok().and_then(|value| value.parse().ok())
}

fn env_bool(name: &str) -> Option<bool> {
    env::var(name).ok().and_then(|value| match value.as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    })
}

mod duration_seconds {
    use std::time::Duration;

    use serde::Serializer;

    pub fn serialize<S>(value: &Duration, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u64(value.as_secs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_override_wins_and_limits_are_checked() {
        let config = Config::load(ConfigOverrides {
            model: Some("test-model".into()),
            max_candidates: Some(2),
            config_path: Some(PathBuf::from("/definitely/missing/fzai.toml")),
            ..ConfigOverrides::default()
        })
        .unwrap();
        assert_eq!(config.model, "test-model");
        assert_eq!(config.max_candidates, 2);

        assert!(
            Config::load(ConfigOverrides {
                max_candidates: Some(9),
                config_path: Some(PathBuf::from("/definitely/missing/fzai.toml")),
                ..ConfigOverrides::default()
            })
            .is_err()
        );
    }
}
