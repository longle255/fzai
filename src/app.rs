use std::time::{Duration, Instant};

use unicode_segmentation::UnicodeSegmentation;

pub use crate::candidate::{Candidate, RiskLevel};
use crate::contract::ShellAction;
use crate::history::{HistoryRecord, retain_newest_records};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Prompt,
    Generating,
    Results,
    History,
    ConfirmRisk,
    ConfirmDelete,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    Insert(char),
    Backspace,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    DeleteToStart,
    DeleteToEnd,
    MoveCursorLeft,
    MoveCursorRight,
    MoveCursorStart,
    MoveCursorEnd,
    MoveCursorWordLeft,
    MoveCursorWordRight,
    SubmitPrompt,
    GenerationPreview(Vec<String>),
    GenerationFinished(Vec<Candidate>),
    GenerationFailed(String),
    SelectPrevious,
    SelectNext,
    HistoryPrevious,
    HistoryNext,
    RefinePrompt,
    RequestDeleteHistory,
    ConfirmDeleteHistory,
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
    request_started: Option<Instant>,
    request_timeout: Duration,
    streamed_commands: Vec<String>,
    history_records: Vec<HistoryRecord>,
    history_index: Option<usize>,
    draft_prompt: Option<String>,
    history_dirty: bool,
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
            streamed_commands: Vec::new(),
            history_records: Vec::new(),
            history_index: None,
            draft_prompt: None,
            history_dirty: false,
        }
    }
}

impl App {
    #[must_use]
    pub fn with_history(mut history_records: Vec<HistoryRecord>) -> Self {
        retain_newest_records(&mut history_records);
        Self {
            history_records,
            ..Self::default()
        }
    }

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

    #[must_use]
    pub fn history_position(&self) -> Option<(usize, usize)> {
        self.history_index
            .map(|index| (index + 1, self.history_records.len()))
    }

    #[must_use]
    pub fn history_records(&self) -> &[HistoryRecord] {
        &self.history_records
    }

    #[must_use]
    pub fn history_dirty(&self) -> bool {
        self.history_dirty
    }

    #[must_use]
    pub fn streamed_commands(&self) -> &[String] {
        &self.streamed_commands
    }

    pub fn set_request_timeout(&mut self, timeout: Duration) {
        self.request_timeout = timeout;
    }

    #[must_use]
    pub fn generation_elapsed(&self) -> Option<Duration> {
        self.request_started.map(|started| started.elapsed())
    }

    #[must_use]
    pub fn generation_timed_out(&self) -> bool {
        self.phase == Phase::Generating
            && self
                .generation_elapsed()
                .is_some_and(|elapsed| elapsed >= self.request_timeout)
    }

    pub fn update(&mut self, event: AppEvent) -> Option<ShellAction> {
        if self.update_generation_event(&event) || self.update_history_event(&event) {
            return None;
        }
        if self.update_edit_event(&event) {
            return None;
        }
        match event {
            AppEvent::SubmitPrompt if !self.prompt.trim().is_empty() => {
                self.phase = Phase::Generating;
                self.error = None;
                self.streamed_commands.clear();
                self.request_started = Some(Instant::now());
            }
            AppEvent::GenerationFailed(message) => {
                self.request_started = None;
                self.phase = Phase::Error;
                self.error = Some(message);
                self.streamed_commands.clear();
            }
            AppEvent::SelectPrevious if !self.candidates.is_empty() => {
                self.selected = self.selected.saturating_sub(1);
            }
            AppEvent::SelectNext if !self.candidates.is_empty() => {
                self.selected = (self.selected + 1).min(self.candidates.len() - 1);
            }
            AppEvent::RefinePrompt if matches!(self.phase, Phase::Results | Phase::History) => {
                self.phase = Phase::Prompt;
                self.candidates.clear();
                self.selected = 0;
                self.error = None;
                self.history_index = None;
                self.draft_prompt = None;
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
            AppEvent::Cancel if self.phase == Phase::ConfirmRisk => {
                self.phase = if self.history_index.is_some() {
                    Phase::History
                } else {
                    Phase::Results
                };
            }
            AppEvent::Cancel if self.phase == Phase::ConfirmDelete => self.phase = Phase::History,
            AppEvent::Cancel => return Some(ShellAction::Cancel),
            AppEvent::TimedOut if self.phase == Phase::Generating => {
                self.request_started = None;
                self.phase = Phase::Error;
                self.error = Some("The request timed out. Check your connection.".into());
                self.streamed_commands.clear();
            }
            AppEvent::Resize { width, height } => self.terminal_size = (width, height),
            _ => {}
        }
        None
    }

    fn update_edit_event(&mut self, event: &AppEvent) -> bool {
        if matches!(self.phase, Phase::ConfirmRisk | Phase::ConfirmDelete) {
            return false;
        }
        match event {
            AppEvent::Insert(character) => {
                self.begin_editing();
                let byte = byte_index(&self.prompt, self.cursor);
                self.prompt.insert(byte, *character);
                self.cursor += 1;
                self.phase = Phase::Prompt;
                self.error = None;
            }
            AppEvent::Backspace if self.cursor > 0 => {
                self.begin_editing();
                let start = byte_index(&self.prompt, self.cursor - 1);
                let end = byte_index(&self.prompt, self.cursor);
                self.prompt.replace_range(start..end, "");
                self.cursor -= 1;
                self.phase = Phase::Prompt;
            }
            AppEvent::DeleteForward if self.cursor < grapheme_count(&self.prompt) => {
                self.begin_editing();
                let start = byte_index(&self.prompt, self.cursor);
                let end = byte_index(&self.prompt, self.cursor + 1);
                self.prompt.replace_range(start..end, "");
                self.phase = Phase::Prompt;
            }
            AppEvent::DeleteWordBackward if self.cursor > 0 => {
                self.begin_editing();
                let new_cursor = previous_word_boundary(&self.prompt, self.cursor);
                let start = byte_index(&self.prompt, new_cursor);
                let end = byte_index(&self.prompt, self.cursor);
                self.prompt.replace_range(start..end, "");
                self.cursor = new_cursor;
                self.phase = Phase::Prompt;
            }
            AppEvent::DeleteWordForward if self.cursor < grapheme_count(&self.prompt) => {
                self.begin_editing();
                let new_cursor = next_word_boundary(&self.prompt, self.cursor);
                let start = byte_index(&self.prompt, self.cursor);
                let end = byte_index(&self.prompt, new_cursor);
                self.prompt.replace_range(start..end, "");
                self.phase = Phase::Prompt;
            }
            AppEvent::DeleteToStart if self.cursor > 0 => {
                self.begin_editing();
                let end = byte_index(&self.prompt, self.cursor);
                self.prompt.replace_range(..end, "");
                self.cursor = 0;
                self.phase = Phase::Prompt;
            }
            AppEvent::DeleteToEnd if self.cursor < grapheme_count(&self.prompt) => {
                self.begin_editing();
                let start = byte_index(&self.prompt, self.cursor);
                self.prompt.replace_range(start.., "");
                self.phase = Phase::Prompt;
            }
            AppEvent::MoveCursorLeft => self.cursor = self.cursor.saturating_sub(1),
            AppEvent::MoveCursorRight => {
                self.cursor = (self.cursor + 1).min(grapheme_count(&self.prompt));
            }
            AppEvent::MoveCursorStart => self.cursor = 0,
            AppEvent::MoveCursorEnd => self.cursor = grapheme_count(&self.prompt),
            AppEvent::MoveCursorWordLeft => {
                self.cursor = previous_word_boundary(&self.prompt, self.cursor);
            }
            AppEvent::MoveCursorWordRight => {
                self.cursor = next_word_boundary(&self.prompt, self.cursor);
            }
            _ => return false,
        }
        true
    }

    fn update_generation_event(&mut self, event: &AppEvent) -> bool {
        match event {
            AppEvent::GenerationPreview(commands) if self.phase == Phase::Generating => {
                self.streamed_commands.clone_from(commands);
            }
            AppEvent::GenerationPreview(_) => {}
            AppEvent::GenerationFinished(candidates) if candidates.is_empty() => {
                self.request_started = None;
                self.selected = 0;
                self.candidates.clear();
                self.streamed_commands.clear();
                self.phase = Phase::Error;
                self.error = Some(
                    "No usable commands were returned. Edit the request and try again.".into(),
                );
            }
            AppEvent::GenerationFinished(candidates) => {
                self.request_started = None;
                self.selected = 0;
                self.streamed_commands.clear();
                self.history_records.push(HistoryRecord {
                    prompt: self.prompt.clone(),
                    candidates: candidates.clone(),
                });
                retain_newest_records(&mut self.history_records);
                self.history_dirty = true;
                self.history_index = None;
                self.draft_prompt = None;
                self.candidates.clone_from(candidates);
                self.phase = Phase::Results;
            }
            _ => return false,
        }
        true
    }

    fn update_history_event(&mut self, event: &AppEvent) -> bool {
        match event {
            AppEvent::HistoryPrevious => self.show_previous_history(),
            AppEvent::HistoryNext => self.show_next_history(),
            AppEvent::RequestDeleteHistory if self.phase == Phase::History => {
                self.phase = Phase::ConfirmDelete;
            }
            AppEvent::ConfirmDeleteHistory if self.phase == Phase::ConfirmDelete => {
                self.delete_current_history();
            }
            _ => return false,
        }
        true
    }

    fn begin_editing(&mut self) {
        if matches!(self.phase, Phase::Results | Phase::History) {
            self.candidates.clear();
            self.selected = 0;
        }
        self.history_index = None;
        self.draft_prompt = None;
    }

    fn show_previous_history(&mut self) {
        if self.history_records.is_empty() {
            return;
        }
        let index = match (self.phase, self.history_index) {
            (Phase::Prompt | Phase::Error, None) => {
                self.draft_prompt = Some(self.prompt.clone());
                self.history_records.len() - 1
            }
            (Phase::History, Some(index)) => index.saturating_sub(1),
            _ => return,
        };
        self.load_history(index);
    }

    fn show_next_history(&mut self) {
        let Some(index) = self.history_index else {
            return;
        };
        if index + 1 < self.history_records.len() {
            self.load_history(index + 1);
        } else {
            self.restore_draft();
        }
    }

    fn load_history(&mut self, index: usize) {
        let record = &self.history_records[index];
        self.prompt.clone_from(&record.prompt);
        self.cursor = grapheme_count(&self.prompt);
        self.candidates.clone_from(&record.candidates);
        self.selected = 0;
        self.error = None;
        self.history_index = Some(index);
        self.phase = Phase::History;
    }

    fn restore_draft(&mut self) {
        self.prompt = self.draft_prompt.take().unwrap_or_default();
        self.cursor = grapheme_count(&self.prompt);
        self.candidates.clear();
        self.selected = 0;
        self.error = None;
        self.history_index = None;
        self.phase = Phase::Prompt;
    }

    fn delete_current_history(&mut self) {
        let Some(index) = self.history_index else {
            self.phase = Phase::Prompt;
            return;
        };
        self.history_records.remove(index);
        self.history_dirty = true;
        if self.history_records.is_empty() {
            self.restore_draft();
        } else {
            self.load_history(index.min(self.history_records.len() - 1));
        }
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

fn previous_word_boundary(value: &str, cursor: usize) -> usize {
    let graphemes = value.graphemes(true).collect::<Vec<_>>();
    let mut index = cursor.min(graphemes.len());
    while index > 0 && graphemes[index - 1].chars().all(char::is_whitespace) {
        index -= 1;
    }
    while index > 0 && !graphemes[index - 1].chars().all(char::is_whitespace) {
        index -= 1;
    }
    index
}

fn next_word_boundary(value: &str, cursor: usize) -> usize {
    let graphemes = value.graphemes(true).collect::<Vec<_>>();
    let mut index = cursor.min(graphemes.len());
    while index < graphemes.len() && graphemes[index].chars().all(char::is_whitespace) {
        index += 1;
    }
    while index < graphemes.len() && !graphemes[index].chars().all(char::is_whitespace) {
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::MAX_HISTORY_RECORDS;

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

    fn history_record(prompt: &str, command: &str) -> HistoryRecord {
        HistoryRecord {
            prompt: prompt.into(),
            candidates: vec![Candidate {
                command: command.into(),
                ..candidate(RiskLevel::Low)
            }],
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
    fn prompt_supports_line_and_word_navigation_and_deletion() {
        let mut app = App::default();
        app.prompt = "alpha beta".into();
        app.cursor = grapheme_count(&app.prompt);

        app.update(AppEvent::MoveCursorWordLeft);
        assert_eq!(app.cursor, 6);
        app.update(AppEvent::DeleteWordBackward);
        assert_eq!(app.prompt, "beta");
        assert_eq!(app.cursor, 0);

        app.update(AppEvent::Insert('X'));
        app.update(AppEvent::MoveCursorEnd);
        assert_eq!(app.prompt, "Xbeta");
        app.update(AppEvent::MoveCursorStart);
        app.update(AppEvent::DeleteForward);
        assert_eq!(app.prompt, "beta");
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
        assert!(app.error.as_deref().unwrap().contains("No usable commands"));
    }

    #[test]
    fn generation_timeout_is_owned_by_app_state() {
        let mut app = App {
            prompt: "print a greeting".into(),
            ..App::default()
        };
        app.set_request_timeout(Duration::ZERO);
        app.update(AppEvent::SubmitPrompt);

        assert!(app.generation_timed_out());
        app.update(AppEvent::TimedOut);
        assert!(!app.generation_timed_out());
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

    #[test]
    fn history_navigation_crosses_sessions_and_restores_the_draft() {
        let mut app = App::with_history(vec![
            history_record("first request", "echo first"),
            history_record("second request", "echo second"),
        ]);
        app.prompt = "unfinished draft".into();
        app.cursor = grapheme_count(&app.prompt);

        app.update(AppEvent::HistoryPrevious);
        assert_eq!(app.phase, Phase::History);
        assert_eq!(app.prompt, "second request");
        assert_eq!(app.selected_candidate().unwrap().command, "echo second");
        assert_eq!(app.history_position(), Some((2, 2)));

        app.update(AppEvent::HistoryPrevious);
        assert_eq!(app.prompt, "first request");
        app.update(AppEvent::HistoryNext);
        assert_eq!(app.prompt, "second request");
        app.update(AppEvent::HistoryNext);

        assert_eq!(app.phase, Phase::Prompt);
        assert_eq!(app.prompt, "unfinished draft");
        assert!(app.candidates.is_empty());
    }

    #[test]
    fn deleting_history_requires_confirmation_and_selects_an_adjacent_record() {
        let mut app = App::with_history(vec![
            history_record("first request", "echo first"),
            history_record("second request", "echo second"),
        ]);
        app.update(AppEvent::HistoryPrevious);

        app.update(AppEvent::RequestDeleteHistory);
        assert_eq!(app.phase, Phase::ConfirmDelete);
        assert_eq!(app.history_records().len(), 2);

        app.update(AppEvent::Cancel);
        assert_eq!(app.phase, Phase::History);
        app.update(AppEvent::RequestDeleteHistory);
        app.update(AppEvent::ConfirmDeleteHistory);

        assert_eq!(app.phase, Phase::History);
        assert_eq!(app.prompt, "first request");
        assert_eq!(app.history_records().len(), 1);
        assert!(app.history_dirty());
    }

    #[test]
    fn successful_generation_is_added_to_bounded_history() {
        let existing = (0..MAX_HISTORY_RECORDS)
            .map(|index| history_record(&format!("request {index}"), "echo ok"))
            .collect();
        let mut app = App::with_history(existing);
        app.prompt = "new request".into();

        app.update(AppEvent::GenerationFinished(vec![candidate(
            RiskLevel::Low,
        )]));

        assert_eq!(app.history_records().len(), MAX_HISTORY_RECORDS);
        assert_eq!(app.history_records().first().unwrap().prompt, "request 1");
        assert_eq!(app.history_records().last().unwrap().prompt, "new request");
        assert!(app.history_dirty());
    }
}
