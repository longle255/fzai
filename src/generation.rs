use std::fmt;

use anyhow::{Result, bail};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MAX_PROMPT_BYTES: usize = 4_096;
pub const MAX_CANDIDATES: usize = 4;
pub const MAX_COMMAND_BYTES: usize = 8_192;
pub const MAX_EXPLANATION_BYTES: usize = 2_048;
pub const MAX_ASSUMPTIONS: usize = 8;
pub const MAX_ASSUMPTION_BYTES: usize = 512;
pub const MAX_CONTEXT_BYTES: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TargetShell {
    Bash,
    Zsh,
}

impl fmt::Display for TargetShell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bash => f.write_str("bash"),
            Self::Zsh => f.write_str("zsh"),
        }
    }
}

impl std::str::FromStr for TargetShell {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.rsplit('/').next().unwrap_or(value) {
            "bash" => Ok(Self::Bash),
            "zsh" => Ok(Self::Zsh),
            other => bail!("unsupported shell {other:?}; supported shells are bash and zsh"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlatformContext {
    pub os: String,
    pub architecture: String,
    pub current_directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectoryContext {
    pub visible_entries: Vec<String>,
    pub git_root: Option<String>,
    pub git_branch: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationRequest {
    pub prompt: String,
    pub target_shell: TargetShell,
    pub platform: PlatformContext,
    pub directory: Option<DirectoryContext>,
}

impl GenerationRequest {
    pub fn validate(&self) -> Result<()> {
        validate_text("prompt", &self.prompt, 1, MAX_PROMPT_BYTES)?;
        let encoded = serde_json::to_vec(self)?;
        if encoded.len() > MAX_CONTEXT_BYTES {
            bail!("generation request exceeds {MAX_CONTEXT_BYTES} bytes");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ModelRiskHint {
    Low,
    Moderate,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratedCandidate {
    pub command: String,
    pub explanation: String,
    pub assumptions: Vec<String>,
    pub model_risk_hint: ModelRiskHint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationResult {
    pub candidates: Vec<GeneratedCandidate>,
}

impl GenerationResult {
    pub fn validate(&self) -> Result<()> {
        if self.candidates.is_empty() || self.candidates.len() > MAX_CANDIDATES {
            bail!("candidate count must be between 1 and {MAX_CANDIDATES}");
        }
        for candidate in &self.candidates {
            validate_text("command", &candidate.command, 1, MAX_COMMAND_BYTES)?;
            if candidate.command.chars().any(char::is_control)
                && candidate.command.chars().any(|c| !matches!(c, '\n' | '\t'))
            {
                bail!("command contains unsupported control characters");
            }
            validate_text(
                "explanation",
                &candidate.explanation,
                1,
                MAX_EXPLANATION_BYTES,
            )?;
            if candidate.assumptions.len() > MAX_ASSUMPTIONS {
                bail!("too many assumptions");
            }
            for assumption in &candidate.assumptions {
                validate_text("assumption", assumption, 1, MAX_ASSUMPTION_BYTES)?;
            }
        }
        Ok(())
    }
}

fn validate_text(name: &str, value: &str, min: usize, max: usize) -> Result<()> {
    let size = value.len();
    if !(min..=max).contains(&size) {
        bail!("{name} must be between {min} and {max} bytes");
    }
    if value.contains('\0') {
        bail!("{name} contains a null byte");
    }
    Ok(())
}

#[must_use]
pub fn response_json_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "candidates": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_CANDIDATES,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "command": { "type": "string", "minLength": 1, "maxLength": MAX_COMMAND_BYTES },
                        "explanation": { "type": "string", "minLength": 1, "maxLength": MAX_EXPLANATION_BYTES },
                        "assumptions": {
                            "type": "array",
                            "maxItems": MAX_ASSUMPTIONS,
                            "items": { "type": "string", "minLength": 1, "maxLength": MAX_ASSUMPTION_BYTES }
                        },
                        "model_risk_hint": { "type": "string", "enum": ["low", "moderate", "high"] }
                    },
                    "required": ["command", "explanation", "assumptions", "model_risk_hint"]
                }
            }
        },
        "required": ["candidates"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_oversized_and_control_character_output() {
        let oversized = GenerationResult {
            candidates: vec![GeneratedCandidate {
                command: "x".repeat(MAX_COMMAND_BYTES + 1),
                explanation: "no".into(),
                assumptions: vec![],
                model_risk_hint: ModelRiskHint::Low,
            }],
        };
        assert!(oversized.validate().is_err());

        let control = GenerationResult {
            candidates: vec![GeneratedCandidate {
                command: "echo \u{1b}[2J".into(),
                explanation: "no".into(),
                assumptions: vec![],
                model_risk_hint: ModelRiskHint::Low,
            }],
        };
        assert!(control.validate().is_err());
    }

    #[test]
    fn strict_schema_disallows_unknown_properties() {
        let schema = response_json_schema();
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["properties"]["candidates"]["maxItems"], 4);
        assert_eq!(
            schema["properties"]["candidates"]["items"]["additionalProperties"],
            false
        );
    }
}
