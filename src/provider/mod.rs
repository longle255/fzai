mod openai;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use thiserror::Error;

use crate::generation::{GenerationRequest, GenerationResult};

pub use openai::OpenAiProvider;

use crate::generation::{GeneratedCandidate, ModelRiskHint};

#[derive(Debug, Clone)]
pub struct CancellationToken(Arc<AtomicBool>);

impl Default for CancellationToken {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }
}

impl CancellationToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderEvent {
    Started,
    HeadersReceived(Duration),
    OutputTextDelta(String),
    Completed(Duration),
}

pub type LatencyEvent = ProviderEvent;

pub trait EventSink: Send + Sync {
    fn emit(&self, event: ProviderEvent);
}

impl<F> EventSink for F
where
    F: Fn(ProviderEvent) + Send + Sync,
{
    fn emit(&self, event: ProviderEvent) {
        self(event);
    }
}

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("request was cancelled")]
    Cancelled,
    #[error("provider request timed out")]
    Timeout,
    #[error("authentication failed; check OPENAI_API_KEY")]
    Authentication,
    #[error("provider rate limit reached; retry later")]
    RateLimited,
    #[error("invalid provider configuration: {0}")]
    Configuration(String),
    #[error("network unavailable: {0}")]
    Offline(String),
    #[error("provider returned malformed output: {0}")]
    Malformed(String),
    #[error("provider error ({status}): {message}")]
    Api { status: u16, message: String },
}

pub trait Provider: Send + Sync {
    fn generate(
        &self,
        request: &GenerationRequest,
        cancellation: &CancellationToken,
        events: &dyn EventSink,
    ) -> Result<GenerationResult, ProviderError>;
}

#[derive(Debug, Default)]
pub struct FixtureProvider;

impl Provider for FixtureProvider {
    fn generate(
        &self,
        request: &GenerationRequest,
        cancellation: &CancellationToken,
        events: &dyn EventSink,
    ) -> Result<GenerationResult, ProviderError> {
        let started = std::time::Instant::now();
        events.emit(ProviderEvent::Started);
        if cancellation.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let escaped = request.prompt.replace('\'', "'\\''");
        let result = GenerationResult {
            candidates: vec![
                GeneratedCandidate {
                    command: format!("printf '%s\\n' '{escaped}'"),
                    explanation: "Prints the request as a deterministic offline fixture.".into(),
                    assumptions: vec!["printf is provided by the target shell".into()],
                    model_risk_hint: ModelRiskHint::Low,
                },
                GeneratedCandidate {
                    command: "printf '%s\\n' 'fzai offline alternative'".into(),
                    explanation: "A second deterministic candidate for navigation tests.".into(),
                    assumptions: vec![],
                    model_risk_hint: ModelRiskHint::Low,
                },
            ],
        };
        events.emit(ProviderEvent::Completed(started.elapsed()));
        Ok(result)
    }
}
