use std::sync::OnceLock;

use regex::Regex;
use tracing_subscriber::EnvFilter;

static SECRET_PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();

pub fn init(debug: bool) {
    let default = if debug { "fzai=debug" } else { "fzai=warn" };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

#[must_use]
pub fn redact(input: &str) -> String {
    let mut value = input.to_owned();
    for pattern in SECRET_PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r"(?i)(authorization\s*:\s*bearer\s+)[^\s]+")
                .expect("valid authorization regex"),
            Regex::new(r"\bsk-[A-Za-z0-9_-]{8,}\b").expect("valid API key regex"),
            Regex::new(r"(?i)((?:api[_-]?key|token|password)\s*[=:]\s*)[^\s,;]+")
                .expect("valid assignment regex"),
        ]
    }) {
        value = pattern.replace_all(&value, "$1[REDACTED]").into_owned();
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_common_secret_forms() {
        let input = "Authorization: Bearer abc123 api_key=secret token:xyz sk-abcdefghijk";
        let output = redact(input);
        assert!(!output.contains("abc123"));
        assert!(!output.contains("secret"));
        assert!(!output.contains("xyz"));
        assert!(!output.contains("abcdefghijk"));
    }
}
