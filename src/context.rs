use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use crate::generation::{DirectoryContext, PlatformContext};

pub const DEFAULT_MAX_ENTRIES: usize = 100;
pub const DEFAULT_MAX_BYTES: usize = 8_192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextOptions {
    pub include_directory: bool,
    pub include_git: bool,
    pub full_path: bool,
    pub max_entries: usize,
    pub max_bytes: usize,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            include_directory: false,
            include_git: false,
            full_path: false,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedContext {
    pub platform: PlatformContext,
    pub directory: Option<DirectoryContext>,
}

impl CollectedContext {
    pub fn collect(path: &Path, options: ContextOptions) -> Result<Self> {
        let current_directory = if options.full_path {
            path.display().to_string()
        } else {
            path.file_name()
                .unwrap_or_else(|| OsStr::new("/"))
                .to_string_lossy()
                .into_owned()
        };
        let platform = PlatformContext {
            os: std::env::consts::OS.into(),
            architecture: std::env::consts::ARCH.into(),
            current_directory,
        };
        let directory = (options.include_directory || options.include_git)
            .then(|| collect_directory(path, options))
            .transpose()?;
        Ok(Self {
            platform,
            directory,
        })
    }

    pub fn preview(&self) -> Result<String> {
        serde_json::to_string_pretty(&serde_json::json!({
            "platform": self.platform,
            "directory": self.directory,
        }))
        .context("serialize request context preview")
    }
}

fn collect_directory(path: &Path, options: ContextOptions) -> Result<DirectoryContext> {
    let mut visible_entries = Vec::new();
    let mut used_bytes: usize = 0;
    let mut truncated = false;
    if options.include_directory {
        let mut names = fs::read_dir(path)
            .with_context(|| format!("cannot read directory {}", path.display()))?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect::<Vec<_>>();
        names.sort_unstable();
        for name in names {
            if visible_entries.len() >= options.max_entries
                || used_bytes.saturating_add(name.len()) > options.max_bytes
            {
                truncated = true;
                break;
            }
            used_bytes += name.len();
            visible_entries.push(name);
        }
    }

    let (git_root, git_branch) = if options.include_git {
        (
            git_value(path, &["rev-parse", "--show-toplevel"]),
            git_value(path, &["branch", "--show-current"]),
        )
    } else {
        (None, None)
    };
    Ok(DirectoryContext {
        visible_entries,
        git_root,
        git_branch,
        truncated,
    })
}

fn git_value(path: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
        .output()
        .ok()?;
    output.status.success().then(|| {
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .chars()
            .take(1024)
            .collect()
    })
}

#[must_use]
pub fn current_path() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_hidden_entries_and_applies_count_limit() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("one"), "").unwrap();
        fs::write(directory.path().join("two"), "").unwrap();
        fs::write(directory.path().join(".secret"), "do not send").unwrap();
        let context = CollectedContext::collect(
            directory.path(),
            ContextOptions {
                include_directory: true,
                max_entries: 1,
                ..ContextOptions::default()
            },
        )
        .unwrap();
        let directory = context.directory.as_ref().unwrap();
        assert_eq!(directory.visible_entries, vec!["one"]);
        assert!(directory.truncated);
        assert!(!context.preview().unwrap().contains("secret"));
    }
}
