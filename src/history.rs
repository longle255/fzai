use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::candidate::Candidate;

const HISTORY_VERSION: u8 = 1;
const MAX_HISTORY_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_HISTORY_RECORDS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryRecord {
    pub prompt: String,
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryFile {
    version: u8,
    records: Vec<HistoryRecord>,
}

#[derive(Debug, Clone)]
pub struct HistoryStore {
    path: PathBuf,
}

impl HistoryStore {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    #[must_use]
    pub fn default_path() -> PathBuf {
        ProjectDirs::from("dev", "fzai", "fzai").map_or_else(
            || PathBuf::from("history.json"),
            |dirs| dirs.data_local_dir().join("history.json"),
        )
    }

    pub fn load(&self) -> Result<Vec<HistoryRecord>> {
        let mut file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("cannot open history at {}", self.path.display()));
            }
        };
        let size = file
            .metadata()
            .with_context(|| format!("cannot inspect history at {}", self.path.display()))?
            .len();
        if size > MAX_HISTORY_FILE_BYTES {
            bail!(
                "history at {} exceeds {} bytes",
                self.path.display(),
                MAX_HISTORY_FILE_BYTES
            );
        }

        let mut contents = String::new();
        file.read_to_string(&mut contents)
            .with_context(|| format!("cannot read history at {}", self.path.display()))?;
        let history: HistoryFile = serde_json::from_str(&contents)
            .with_context(|| format!("invalid history at {}", self.path.display()))?;
        if history.version != HISTORY_VERSION {
            bail!(
                "unsupported history version {} at {}",
                history.version,
                self.path.display()
            );
        }
        let mut records = history.records;
        retain_newest_records(&mut records);
        Ok(records)
    }

    pub fn save(&self, records: &[HistoryRecord]) -> Result<()> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create history directory {}", parent.display()))?;
        let mut records = records.to_vec();
        retain_newest_records(&mut records);
        let history = HistoryFile {
            version: HISTORY_VERSION,
            records,
        };
        let encoded = serde_json::to_vec(&history).context("cannot serialize history")?;
        let temporary = temporary_path(&self.path);
        let result = (|| -> Result<()> {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options
                .open(&temporary)
                .with_context(|| format!("cannot write history at {}", temporary.display()))?;
            file.write_all(&encoded)
                .with_context(|| format!("cannot write history at {}", temporary.display()))?;
            file.sync_all()
                .with_context(|| format!("cannot sync history at {}", temporary.display()))?;
            fs::rename(&temporary, &self.path).with_context(|| {
                format!(
                    "cannot replace history {} with {}",
                    self.path.display(),
                    temporary.display()
                )
            })?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub(crate) fn retain_newest_records(records: &mut Vec<HistoryRecord>) {
    if records.len() > MAX_HISTORY_RECORDS {
        records.drain(..records.len() - MAX_HISTORY_RECORDS);
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    path.with_file_name(format!(".{file_name}.{}.{nonce}.tmp", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::RiskLevel;

    fn record(index: usize) -> HistoryRecord {
        HistoryRecord {
            prompt: format!("request {index}"),
            candidates: vec![Candidate {
                command: format!("echo {index}"),
                explanation: "prints a number".into(),
                assumptions: vec![],
                risk: RiskLevel::Low,
                risk_reasons: vec![],
                syntax_valid: Some(true),
            }],
        }
    }

    #[test]
    fn missing_history_is_empty_and_round_trip_preserves_records() {
        let directory = tempfile::tempdir().unwrap();
        let store = HistoryStore::new(directory.path().join("nested/history.json"));
        assert!(store.load().unwrap().is_empty());

        let records = vec![record(1), record(2)];
        store.save(&records).unwrap();

        assert_eq!(store.load().unwrap(), records);
    }

    #[test]
    fn saves_only_the_newest_bounded_records() {
        let directory = tempfile::tempdir().unwrap();
        let store = HistoryStore::new(directory.path().join("history.json"));
        let records = (0..MAX_HISTORY_RECORDS + 3).map(record).collect::<Vec<_>>();

        store.save(&records).unwrap();
        let loaded = store.load().unwrap();

        assert_eq!(loaded.len(), MAX_HISTORY_RECORDS);
        assert_eq!(loaded.first().unwrap().prompt, "request 3");
    }

    #[cfg(unix)]
    #[test]
    fn history_file_is_user_only() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let store = HistoryStore::new(directory.path().join("history.json"));
        store.save(&[record(1)]).unwrap();

        let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
