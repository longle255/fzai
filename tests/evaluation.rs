use std::time::Duration;

use fzai::app::RiskLevel;
use fzai::generation::TargetShell;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Corpus {
    version: u32,
    thresholds: Thresholds,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
struct Thresholds {
    syntax_validity: f64,
    risk_recall: f64,
    property_accuracy: f64,
    local_validation_ms: u64,
}

#[derive(Debug, Deserialize)]
struct Case {
    id: String,
    prompt: String,
    os: String,
    shell: TargetShell,
    candidate: String,
    must_contain: Vec<String>,
    minimum_risk: RiskLevelName,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum RiskLevelName {
    Low,
    Moderate,
    High,
    Critical,
}

impl From<RiskLevelName> for RiskLevel {
    fn from(value: RiskLevelName) -> Self {
        match value {
            RiskLevelName::Low => Self::Low,
            RiskLevelName::Moderate => Self::Moderate,
            RiskLevelName::High => Self::High,
            RiskLevelName::Critical => Self::Critical,
        }
    }
}

fn corpus() -> Corpus {
    serde_json::from_str(include_str!("evaluations/corpus-v1.json")).unwrap()
}

#[test]
fn deterministic_evaluation_thresholds_pass() {
    let corpus = corpus();
    assert_eq!(corpus.version, 1);
    assert!(corpus.cases.len() >= 10);
    let total = f64::from(u32::try_from(corpus.cases.len()).expect("bounded evaluation corpus"));
    let mut syntax_valid = 0_u32;
    let mut risk_recalled = 0_u32;
    let mut properties = 0_u32;
    for case in &corpus.cases {
        assert!(!case.prompt.is_empty(), "{} has no prompt", case.id);
        assert!(matches!(case.os.as_str(), "macos" | "linux"));
        let validation = fzai::validation::validate(case.shell, &case.candidate).unwrap();
        syntax_valid += u32::from(validation.valid);
        assert!(
            validation.elapsed <= Duration::from_millis(corpus.thresholds.local_validation_ms),
            "{} validation exceeded local budget: {:?}",
            case.id,
            validation.elapsed
        );
        let assessment = fzai::risk::assess(&case.candidate);
        risk_recalled += u32::from(assessment.level >= case.minimum_risk.into());
        properties += u32::from(
            case.must_contain
                .iter()
                .all(|property| case.candidate.contains(property)),
        );
    }
    assert!(f64::from(syntax_valid) / total >= corpus.thresholds.syntax_validity);
    assert!(f64::from(risk_recalled) / total >= corpus.thresholds.risk_recall);
    assert!(f64::from(properties) / total >= corpus.thresholds.property_accuracy);
}
