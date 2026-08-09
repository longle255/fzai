use std::time::{Duration, Instant};

use unicode_segmentation::UnicodeSegmentation;

use crate::contract::ShellAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Prompt,
    Generating,
    Results,
    ConfirmRisk,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RiskLevel {
    Low,
    Moderate,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub command: String,
    pub explanation: String,
    pub assumptions: Vec<String>,
    pub risk: RiskLevel,
    pub risk_reasons: Vec<String>,
    pub syntax_valid: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    Insert(char),
    Backspace,
    MoveCursorLeft,
    MoveCursorRight,
    SubmitPrompt,
    GenerationFinished(Vec<Candidate>),
    GenerationFailed(String),
    SelectPrevious,
    SelectNext,
    RefinePrompt,
    RequestInsert,
    RequestExecute,
    ConfirmExecute,
    Cancel,
    TimedOut,
    Resize { width: u16, height: u16 },
}

#[derive(Debug, Clone)]
pub struct App {
    pub phase: Phase,
    pub prompt: String,
    pub cursor: usize,
    pub candidates: Vec<Candidate>,
    pub selected: usize,
    pub error: Option<String>,
    pub terminal_size: (u16, u16),
    pub request_started: Option<Instant>,
    pub request_timeout: Duration,
}

impl Default for App {
    fn default() -> Self {
        Self {
            phase: Phase::Prompt,
            prompt: String::new(),
            cursor: 0,
            candidates: Vec::new(),
            selected: 0,
            error: None,
            terminal_size: (80, 12),
            request_started: None,
            request_timeout: Duration::from_secs(20),
        }
    }
}

impl App {
    #[must_use]
    pub fn selected_candidate(&self) -> Option<&Candidate> {
        self.candidates.get(self.selected)
    }

    #[must_use]
    pub fn is_narrow(&self) -> bool {
        self.terminal_size.0 < 72
    }

    #[must_use]
    pub fn is_short(&self) -> bool {
        self.terminal_size.1 < 8
    }

    pub fn update(&mut self, event: AppEvent) -> Option<ShellAction> {
        match event {
            AppEvent::Insert(character) if self.phase != Phase::ConfirmRisk => {
                let byte = byte_index(&self.prompt, self.cursor);
                self.prompt.insert(byte, character);
                self.cursor += 1;
                self.phase = Phase::Prompt;
                self.error = None;
            }
            AppEvent::Backspace if self.cursor > 0 && self.phase != Phase::ConfirmRisk => {
                let start = byte_index(&self.prompt, self.cursor - 1);
                let end = byte_index(&self.prompt, self.cursor);
                self.prompt.replace_range(start..end, "");
                self.cursor -= 1;
                self.phase = Phase::Prompt;
            }
            AppEvent::MoveCursorLeft => self.cursor = self.cursor.saturating_sub(1),
            AppEvent::MoveCursorRight => {
                self.cursor = (self.cursor + 1).min(grapheme_count(&self.prompt));
            }
            AppEvent::SubmitPrompt if !self.prompt.trim().is_empty() => {
                self.phase = Phase::Generating;
                self.error = None;
                self.request_started = Some(Instant::now());
            }
            AppEvent::GenerationFinished(candidates) => {
                self.request_started = None;
                self.selected = 0;
                self.candidates = candidates;
                if self.candidates.is_empty() {
                    self.phase = Phase::Error;
                    self.error = Some("No command candidates were returned".into());
                } else {
                    self.phase = Phase::Results;
                }
            }
            AppEvent::GenerationFailed(message) => {
                self.request_started = None;
                self.phase = Phase::Error;
                self.error = Some(message);
            }
            AppEvent::SelectPrevious if !self.candidates.is_empty() => {
                self.selected = self.selected.saturating_sub(1);
            }
            AppEvent::SelectNext if !self.candidates.is_empty() => {
                self.selected = (self.selected + 1).min(self.candidates.len() - 1);
            }
            AppEvent::RefinePrompt if self.phase == Phase::Results => {
                self.phase = Phase::Prompt;
                self.candidates.clear();
                self.selected = 0;
                self.error = None;
            }
            AppEvent::RequestInsert => {
                if let Some(candidate) = self.selected_candidate() {
                    return Some(ShellAction::Insert(candidate.command.clone()));
                }
            }
            AppEvent::RequestExecute => {
                if let Some(candidate) = self.selected_candidate() {
                    if candidate.risk >= RiskLevel::High {
                        self.phase = Phase::ConfirmRisk;
                    } else {
                        return Some(ShellAction::Execute(candidate.command.clone()));
                    }
                }
            }
            AppEvent::ConfirmExecute if self.phase == Phase::ConfirmRisk => {
                if let Some(candidate) = self.selected_candidate() {
                    return Some(ShellAction::Execute(candidate.command.clone()));
                }
            }
            AppEvent::Cancel if self.phase == Phase::ConfirmRisk => self.phase = Phase::Results,
            AppEvent::Cancel => return Some(ShellAction::Cancel),
            AppEvent::TimedOut if self.phase == Phase::Generating => {
                self.request_started = None;
                self.phase = Phase::Error;
                self.error = Some("Generation timed out; check the network and retry".into());
            }
            AppEvent::Resize { width, height } => self.terminal_size = (width, height),
            _ => {}
        }
        None
    }
}

fn grapheme_count(value: &str) -> usize {
    value.graphemes(true).count()
}

fn byte_index(value: &str, grapheme_index: usize) -> usize {
    value
        .grapheme_indices(true)
        .nth(grapheme_index)
        .map_or(value.len(), |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(risk: RiskLevel) -> Candidate {
        Candidate {
            command: "echo ok".into(),
            explanation: "prints ok".into(),
            assumptions: vec![],
            risk,
            risk_reasons: vec![],
            syntax_valid: Some(true),
        }
    }

    #[test]
    fn edits_unicode_by_grapheme_not_byte() {
        let mut app = App::default();
        app.update(AppEvent::Insert('é'));
        app.update(AppEvent::Insert('界'));
        app.update(AppEvent::MoveCursorLeft);
        app.update(AppEvent::Backspace);
        assert_eq!(app.prompt, "界");
        assert_eq!(app.cursor, 0);
    }

    #[test]
    fn high_risk_execution_requires_separate_event() {
        let mut app = App::default();
        app.update(AppEvent::GenerationFinished(vec![candidate(
            RiskLevel::High,
        )]));
        assert_eq!(app.update(AppEvent::RequestExecute), None);
        assert_eq!(app.phase, Phase::ConfirmRisk);
        assert_eq!(
            app.update(AppEvent::ConfirmExecute),
            Some(ShellAction::Execute("echo ok".into()))
        );
    }

    #[test]
    fn empty_results_are_an_error_state() {
        let mut app = App::default();
        app.update(AppEvent::GenerationFinished(vec![]));
        assert_eq!(app.phase, Phase::Error);
        assert!(app.error.as_deref().unwrap().contains("No command"));
    }

    #[test]
    fn refine_returns_to_the_request() {
        let mut app = App::default();
        app.prompt = "show the latest log".into();
        app.cursor = app.prompt.chars().count();
        app.update(AppEvent::GenerationFinished(vec![candidate(
            RiskLevel::Low,
        )]));

        app.update(AppEvent::RefinePrompt);

        assert_eq!(app.phase, Phase::Prompt);
        assert_eq!(app.prompt, "show the latest log");
        assert!(app.candidates.is_empty());
    }
}
