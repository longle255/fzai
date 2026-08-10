use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use crate::contract::ShellAction;
use crate::generation::MAX_CANDIDATES;
use crate::history::{HistoryRecord, MAX_HISTORY_RECORDS};

const MAX_STREAMED_OUTPUT_BYTES: usize = 256 * 1024;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    Insert(char),
    Backspace,
    MoveCursorLeft,
    MoveCursorRight,
    SubmitPrompt,
    GenerationDelta(String),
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
    pub request_started: Option<Instant>,
    pub request_timeout: Duration,
    streamed_output: String,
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
            streamed_output: String::new(),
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
    pub fn with_history(history_records: Vec<HistoryRecord>) -> Self {
        Self {
            history_records: newest_history(history_records),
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

    pub fn update(&mut self, event: AppEvent) -> Option<ShellAction> {
        if self.update_generation_event(&event) || self.update_history_event(&event) {
            return None;
        }
        match event {
            AppEvent::Insert(character)
                if !matches!(self.phase, Phase::ConfirmRisk | Phase::ConfirmDelete) =>
            {
                self.begin_editing();
                let byte = byte_index(&self.prompt, self.cursor);
                self.prompt.insert(byte, character);
                self.cursor += 1;
                self.phase = Phase::Prompt;
                self.error = None;
            }
            AppEvent::Backspace
                if self.cursor > 0
                    && !matches!(self.phase, Phase::ConfirmRisk | Phase::ConfirmDelete) =>
            {
                self.begin_editing();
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
                self.streamed_output.clear();
                self.streamed_commands.clear();
                self.request_started = Some(Instant::now());
            }
            AppEvent::GenerationFailed(message) => {
                self.request_started = None;
                self.phase = Phase::Error;
                self.error = Some(message);
                self.streamed_output.clear();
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
                self.streamed_output.clear();
                self.streamed_commands.clear();
            }
            AppEvent::Resize { width, height } => self.terminal_size = (width, height),
            _ => {}
        }
        None
    }

    fn update_generation_event(&mut self, event: &AppEvent) -> bool {
        match event {
            AppEvent::GenerationDelta(delta) if self.phase == Phase::Generating => {
                if self.streamed_output.len().saturating_add(delta.len())
                    <= MAX_STREAMED_OUTPUT_BYTES
                {
                    self.streamed_output.push_str(delta);
                    self.streamed_commands = command_previews(&self.streamed_output);
                }
            }
            AppEvent::GenerationDelta(_) => {}
            AppEvent::GenerationFinished(candidates) if candidates.is_empty() => {
                self.request_started = None;
                self.selected = 0;
                self.candidates.clear();
                self.streamed_output.clear();
                self.streamed_commands.clear();
                self.phase = Phase::Error;
                self.error = Some(
                    "No usable commands were returned. Edit the request and try again.".into(),
                );
            }
            AppEvent::GenerationFinished(candidates) => {
                self.request_started = None;
                self.selected = 0;
                self.streamed_output.clear();
                self.streamed_commands.clear();
                self.history_records.push(HistoryRecord {
                    prompt: self.prompt.clone(),
                    candidates: candidates.clone(),
                });
                self.history_records = newest_history(std::mem::take(&mut self.history_records));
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

fn newest_history(mut records: Vec<HistoryRecord>) -> Vec<HistoryRecord> {
    if records.len() > MAX_HISTORY_RECORDS {
        records.drain(..records.len() - MAX_HISTORY_RECORDS);
    }
    records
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

fn command_previews(output: &str) -> Vec<String> {
    let bytes = output.as_bytes();
    let mut commands = Vec::new();
    let mut index = 0;

    while index < bytes.len() && commands.len() < MAX_CANDIDATES {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let (key, complete, next) = decode_json_string(bytes, index + 1);
        if !complete {
            break;
        }
        index = next;
        if key != "command" {
            continue;
        }
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        if bytes.get(index) != Some(&b':') {
            continue;
        }
        index += 1;
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        if bytes.get(index) != Some(&b'"') {
            continue;
        }
        let (command, complete, next) = decode_json_string(bytes, index + 1);
        if !command.is_empty() {
            commands.push(
                command
                    .chars()
                    .map(|character| {
                        if character.is_control() {
                            ' '
                        } else {
                            character
                        }
                    })
                    .collect(),
            );
        }
        index = next;
        if !complete {
            break;
        }
    }
    commands
}

fn decode_json_string(input: &[u8], mut index: usize) -> (String, bool, usize) {
    let mut decoded = String::new();
    while index < input.len() {
        match input[index] {
            b'"' => return (decoded, true, index + 1),
            b'\\' => {
                let Some(escape) = input.get(index + 1).copied() else {
                    break;
                };
                match escape {
                    b'"' => decoded.push('"'),
                    b'\\' => decoded.push('\\'),
                    b'/' => decoded.push('/'),
                    b'b' => decoded.push('\u{0008}'),
                    b'f' => decoded.push('\u{000c}'),
                    b'n' => decoded.push('\n'),
                    b'r' => decoded.push('\r'),
                    b't' => decoded.push('\t'),
                    b'u' => {
                        let Some(first) = decode_hex_quad(input, index + 2) else {
                            break;
                        };
                        if (0xd800..=0xdbff).contains(&first) {
                            if input.get(index + 6..index + 8) != Some(b"\\u") {
                                break;
                            }
                            let Some(second) = decode_hex_quad(input, index + 8) else {
                                break;
                            };
                            if !(0xdc00..=0xdfff).contains(&second) {
                                break;
                            }
                            let scalar = 0x1_0000
                                + ((u32::from(first) - 0xd800) << 10)
                                + (u32::from(second) - 0xdc00);
                            let Some(character) = char::from_u32(scalar) else {
                                break;
                            };
                            decoded.push(character);
                            index += 12;
                            continue;
                        }
                        let Some(character) = char::from_u32(u32::from(first)) else {
                            break;
                        };
                        decoded.push(character);
                        index += 6;
                        continue;
                    }
                    _ => break,
                }
                index += 2;
            }
            byte if byte < 0x20 => break,
            _ => {
                let Ok(value) = std::str::from_utf8(&input[index..]) else {
                    break;
                };
                let Some(character) = value.chars().next() else {
                    break;
                };
                decoded.push(character);
                index += character.len_utf8();
            }
        }
    }
    (decoded, false, input.len())
}

fn decode_hex_quad(input: &[u8], start: usize) -> Option<u16> {
    let digits = input.get(start..start + 4)?;
    let digits = std::str::from_utf8(digits).ok()?;
    u16::from_str_radix(digits, 16).ok()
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
    fn structured_output_deltas_expose_decoded_command_previews() {
        let mut app = App {
            prompt: "print a greeting".into(),
            ..App::default()
        };
        app.update(AppEvent::SubmitPrompt);

        app.update(AppEvent::GenerationDelta(
            r#"{"candidates":[{"command":"printf \"hel"#.into(),
        ));
        assert_eq!(app.streamed_commands(), &[r#"printf "hel"#]);

        app.update(AppEvent::GenerationDelta(
            r#"lo\"\u0020world","explanation":"Prints"},{"command":"echo sec"#.into(),
        ));
        assert_eq!(
            app.streamed_commands(),
            &[r#"printf "hello" world"#, "echo sec"]
        );
    }

    #[test]
    fn incomplete_json_escape_is_withheld_until_it_can_be_decoded() {
        let mut app = App {
            prompt: "print a symbol".into(),
            ..App::default()
        };
        app.update(AppEvent::SubmitPrompt);
        app.update(AppEvent::GenerationDelta(
            r#"{"candidates":[{"command":"echo \u26"#.into(),
        ));
        assert_eq!(app.streamed_commands(), &["echo "]);

        app.update(AppEvent::GenerationDelta("03\"}".into()));
        assert_eq!(app.streamed_commands(), &["echo ☃"]);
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
