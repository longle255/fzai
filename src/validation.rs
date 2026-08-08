use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::generation::TargetShell;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationResult {
    pub valid: bool,
    pub diagnostic: Option<String>,
    pub elapsed: Duration,
}

pub fn validate(shell: TargetShell, command: &str) -> Result<ValidationResult> {
    let executable = shell.to_string();
    let started = Instant::now();
    let mut child = Command::new(&executable)
        .arg("-n")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
        .spawn()
        .with_context(|| format!("cannot start {executable} for parse-only validation"))?;
    child
        .stdin
        .take()
        .context("validation stdin unavailable")?
        .write_all(command.as_bytes())
        .context("write command to validator")?;
    let output = child
        .wait_with_output()
        .context("wait for shell validator")?;
    let elapsed = started.elapsed();
    if elapsed > Duration::from_secs(2) {
        bail!("shell validation exceeded the 2 second local budget");
    }
    let diagnostic = (!output.status.success()).then(|| {
        String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(1024)
            .collect()
    });
    Ok(ValidationResult {
        valid: output.status.success(),
        diagnostic,
        elapsed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_without_executing() {
        let directory = tempfile::tempdir().unwrap();
        let marker = directory.path().join("must-not-exist");
        let command = format!("touch {}; if then", marker.display());
        let result = validate(TargetShell::Bash, &command).unwrap();
        assert!(!result.valid);
        assert!(!marker.exists());
    }

    #[test]
    fn accepts_valid_multiline_shell() {
        let result = validate(TargetShell::Zsh, "for x in a b; do\n echo $x\ndone").unwrap();
        assert!(result.valid, "{:?}", result.diagnostic);
    }
}
