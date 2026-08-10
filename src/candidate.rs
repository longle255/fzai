use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    Low,
    Moderate,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub command: String,
    pub explanation: String,
    pub assumptions: Vec<String>,
    pub risk: RiskLevel,
    pub risk_reasons: Vec<String>,
    pub syntax_valid: Option<bool>,
}
