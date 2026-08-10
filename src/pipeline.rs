use crate::candidate::Candidate;
use crate::generation::{GenerationResult, TargetShell};
use crate::{risk, validation};

#[must_use]
pub fn prepare_candidates(result: GenerationResult, shell: TargetShell) -> Vec<Candidate> {
    result
        .candidates
        .into_iter()
        .map(|generated| {
            let validation = validation::validate(shell, &generated.command).ok();
            let risk = risk::assess(&generated.command);
            Candidate {
                command: generated.command,
                explanation: generated.explanation,
                assumptions: generated.assumptions,
                risk: risk.level,
                risk_reasons: risk.reasons,
                syntax_valid: validation.map(|result| result.valid),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::RiskLevel;
    use crate::generation::{GeneratedCandidate, ModelRiskHint};

    #[test]
    fn ignores_model_hint_and_recomputes_local_risk() {
        let result = GenerationResult {
            candidates: vec![GeneratedCandidate {
                command: "sudo rm -rf /tmp/example".into(),
                explanation: "removes files".into(),
                assumptions: vec![],
                model_risk_hint: ModelRiskHint::Low,
            }],
        };
        let candidates = prepare_candidates(result, TargetShell::Bash);
        assert_eq!(candidates[0].risk, RiskLevel::Critical);
        assert_eq!(candidates[0].syntax_valid, Some(true));
    }
}
