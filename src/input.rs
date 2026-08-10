use std::collections::BTreeMap;
use std::collections::HashMap;
use std::str::FromStr;

use anyhow::{Result, bail};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::{AppEvent, Phase};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Cancel,
    InsertResult,
    Execute,
    ConfirmExecute,
    Previous,
    Next,
    Refine,
    Preview,
    DeleteHistory,
}

impl FromStr for Command {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.replace('-', "_").as_str() {
            "cancel" => Ok(Self::Cancel),
            "insert" | "insert_result" => Ok(Self::InsertResult),
            "execute" => Ok(Self::Execute),
            "confirm" | "confirm_execute" => Ok(Self::ConfirmExecute),
            "previous" => Ok(Self::Previous),
            "next" => Ok(Self::Next),
            "refine" | "refine_prompt" => Ok(Self::Refine),
            "preview" | "toggle_preview" => Ok(Self::Preview),
            "delete_history" => Ok(Self::DeleteHistory),
            _ => bail!("unknown key command {value:?}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl FromStr for KeyChord {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        let parts = normalized.split('+').collect::<Vec<_>>();
        let Some(key) = parts.last().copied() else {
            bail!("invalid key chord {value:?}");
        };
        let mut modifiers = KeyModifiers::NONE;
        for modifier in &parts[..parts.len().saturating_sub(1)] {
            let flag = match *modifier {
                "ctrl" | "control" => KeyModifiers::CONTROL,
                "alt" | "option" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                "super" | "cmd" | "command" | "meta" => KeyModifiers::SUPER,
                _ => bail!("invalid key chord {value:?}"),
            };
            modifiers.insert(flag);
        }
        let code = match key {
            "enter" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" | "escape" => KeyCode::Esc,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "backspace" => KeyCode::Backspace,
            "delete" | "del" => KeyCode::Delete,
            key if key.chars().count() == 1 => KeyCode::Char(key.chars().next().unwrap()),
            _ => bail!("unknown key {key:?}"),
        };
        Ok(Self { code, modifiers })
    }
}

#[derive(Debug, Clone)]
pub struct KeyBindings {
    bindings: HashMap<KeyChord, Command>,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            bindings: HashMap::from([
                ("esc".parse().unwrap(), Command::Cancel),
                ("ctrl+c".parse().unwrap(), Command::Cancel),
                ("tab".parse().unwrap(), Command::Refine),
                ("enter".parse().unwrap(), Command::InsertResult),
                ("ctrl+y".parse().unwrap(), Command::ConfirmExecute),
                ("up".parse().unwrap(), Command::Previous),
                ("down".parse().unwrap(), Command::Next),
                ("ctrl+d".parse().unwrap(), Command::DeleteHistory),
            ]),
        }
    }
}

impl KeyBindings {
    pub fn with_overrides(overrides: &BTreeMap<String, String>) -> Result<Self> {
        let mut bindings = Self::default();
        for (command, chord) in overrides {
            bindings.set(chord, command.parse()?)?;
        }
        bindings.validate_required_actions()?;
        Ok(bindings)
    }

    pub fn set(&mut self, chord: &str, command: Command) -> Result<()> {
        self.bindings.insert(chord.parse()?, command);
        Ok(())
    }

    #[must_use]
    pub fn hint(&self, command: Command) -> Option<String> {
        let preferred = match command {
            Command::Cancel => &["esc", "ctrl+c"][..],
            Command::InsertResult => &["enter"][..],
            Command::Execute | Command::Preview => &[][..],
            Command::ConfirmExecute => &["ctrl+y"][..],
            Command::Previous => &["up"][..],
            Command::Next => &["down"][..],
            Command::Refine => &["tab"][..],
            Command::DeleteHistory => &["ctrl+d"][..],
        };
        for value in preferred {
            let chord = value.parse().expect("built-in key chord is valid");
            if self.bindings.get(&chord) == Some(&command) {
                return Some(chord_label(chord));
            }
        }
        let mut labels = self
            .bindings
            .iter()
            .filter(|(_, mapped)| **mapped == command)
            .map(|(chord, _)| chord_label(*chord))
            .collect::<Vec<_>>();
        labels.sort();
        labels.into_iter().next()
    }

    #[must_use]
    pub fn hint_any(&self, commands: &[Command]) -> Option<String> {
        commands.iter().find_map(|command| self.hint(*command))
    }

    fn validate_required_actions(&self) -> Result<()> {
        let required = [
            (&[Command::Cancel][..], "close"),
            (&[Command::InsertResult][..], "insert"),
            (&[Command::Execute, Command::ConfirmExecute][..], "run"),
            (&[Command::Refine, Command::Preview][..], "edit"),
            (&[Command::Previous][..], "previous"),
            (&[Command::Next][..], "next"),
            (&[Command::DeleteHistory][..], "delete history"),
        ];
        for (commands, action) in required {
            if !self
                .bindings
                .values()
                .any(|mapped| commands.contains(mapped))
            {
                bail!("key configuration leaves the {action} action without a shortcut");
            }
        }
        Ok(())
    }

    fn editing_event(key: KeyEvent, phase: Phase) -> Option<AppEvent> {
        if !matches!(
            phase,
            Phase::Prompt | Phase::Error | Phase::Results | Phase::History
        ) {
            return None;
        }
        let word_modifiers = KeyModifiers::ALT | KeyModifiers::CONTROL | KeyModifiers::SUPER;
        match key.code {
            KeyCode::Home => Some(AppEvent::MoveCursorStart),
            KeyCode::End => Some(AppEvent::MoveCursorEnd),
            KeyCode::Left if key.modifiers.intersects(word_modifiers) => {
                Some(AppEvent::MoveCursorWordLeft)
            }
            KeyCode::Right if key.modifiers.intersects(word_modifiers) => {
                Some(AppEvent::MoveCursorWordRight)
            }
            KeyCode::Left if phase != Phase::History => Some(AppEvent::MoveCursorLeft),
            KeyCode::Right if phase != Phase::History => Some(AppEvent::MoveCursorRight),
            KeyCode::Backspace if key.modifiers.intersects(word_modifiers) => {
                Some(AppEvent::DeleteWordBackward)
            }
            KeyCode::Backspace => Some(AppEvent::Backspace),
            KeyCode::Delete if key.modifiers.intersects(word_modifiers) => {
                Some(AppEvent::DeleteWordForward)
            }
            KeyCode::Delete => Some(AppEvent::DeleteForward),
            KeyCode::Char('b' | 'B') if key.modifiers.contains(KeyModifiers::ALT) => {
                Some(AppEvent::MoveCursorWordLeft)
            }
            KeyCode::Char('f' | 'F') if key.modifiers.contains(KeyModifiers::ALT) => {
                Some(AppEvent::MoveCursorWordRight)
            }
            KeyCode::Char('a' | 'A') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AppEvent::MoveCursorStart)
            }
            KeyCode::Char('e' | 'E') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AppEvent::MoveCursorEnd)
            }
            KeyCode::Char('w' | 'W') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AppEvent::DeleteWordBackward)
            }
            KeyCode::Char('u' | 'U') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AppEvent::DeleteToStart)
            }
            KeyCode::Char('k' | 'K') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AppEvent::DeleteToEnd)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn event(&self, key: KeyEvent, phase: Phase) -> Option<AppEvent> {
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return None;
        }
        let chord = KeyChord {
            code: key.code,
            modifiers: key.modifiers,
        };
        if let Some(command) = self.bindings.get(&chord) {
            return match (command, phase) {
                (Command::Cancel, _) => Some(AppEvent::Cancel),
                (Command::InsertResult, Phase::Prompt | Phase::Error) => {
                    Some(AppEvent::SubmitPrompt)
                }
                (Command::InsertResult, Phase::Results | Phase::History) => {
                    Some(AppEvent::RequestInsert)
                }
                (Command::Execute | Command::ConfirmExecute, Phase::Results | Phase::History) => {
                    Some(AppEvent::RequestExecute)
                }
                (Command::Execute | Command::ConfirmExecute, Phase::ConfirmRisk) => {
                    Some(AppEvent::ConfirmExecute)
                }
                (Command::Refine | Command::Preview, Phase::Results | Phase::History) => {
                    Some(AppEvent::RefinePrompt)
                }
                (Command::Previous, Phase::Prompt | Phase::Error | Phase::History) => {
                    Some(AppEvent::HistoryPrevious)
                }
                (Command::Next, Phase::Prompt | Phase::Error | Phase::History) => {
                    Some(AppEvent::HistoryNext)
                }
                (Command::Previous, Phase::Results) => Some(AppEvent::SelectPrevious),
                (Command::Next, Phase::Results) => Some(AppEvent::SelectNext),
                (Command::DeleteHistory, Phase::History) => Some(AppEvent::RequestDeleteHistory),
                _ => None,
            };
        }
        if let Some(event) = Self::editing_event(key, phase) {
            return Some(event);
        }
        match key.code {
            KeyCode::Char('y' | 'Y') if phase == Phase::ConfirmDelete => {
                Some(AppEvent::ConfirmDeleteHistory)
            }
            KeyCode::Char('n' | 'N') if phase == Phase::ConfirmDelete => Some(AppEvent::Cancel),
            KeyCode::Char(character)
                if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT =>
            {
                Some(AppEvent::Insert(character))
            }
            KeyCode::Backspace => Some(AppEvent::Backspace),
            KeyCode::Delete => Some(AppEvent::DeleteForward),
            KeyCode::Left if phase == Phase::History => Some(AppEvent::SelectPrevious),
            KeyCode::Right if phase == Phase::History => Some(AppEvent::SelectNext),
            KeyCode::Enter if matches!(phase, Phase::Prompt | Phase::Error) => {
                Some(AppEvent::SubmitPrompt)
            }
            KeyCode::Enter if matches!(phase, Phase::Results | Phase::History) => {
                Some(AppEvent::RequestInsert)
            }
            KeyCode::Enter if phase == Phase::ConfirmRisk => Some(AppEvent::ConfirmExecute),
            _ => None,
        }
    }
}

fn chord_label(chord: KeyChord) -> String {
    let key = match chord.code {
        KeyCode::Enter => "Enter".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::Esc => "Esc".into(),
        KeyCode::Up => "Up".into(),
        KeyCode::Down => "Down".into(),
        KeyCode::Left => "Left".into(),
        KeyCode::Right => "Right".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Char(character) => character.to_ascii_uppercase().to_string(),
        _ => return "Key".into(),
    };
    let mut prefix = Vec::new();
    if chord.modifiers.contains(KeyModifiers::CONTROL) {
        prefix.push("Ctrl");
    }
    if chord.modifiers.contains(KeyModifiers::ALT) {
        prefix.push("Alt");
    }
    if chord.modifiers.contains(KeyModifiers::SHIFT) {
        prefix.push("Shift");
    }
    if chord.modifiers.contains(KeyModifiers::SUPER) {
        prefix.push("Cmd");
    }
    if prefix.is_empty() {
        key
    } else {
        format!("{}+{key}", prefix.join("+"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_map_is_configurable() {
        let mut bindings = KeyBindings::default();
        bindings.set("ctrl+j", Command::Next).unwrap();
        let key = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
        assert_eq!(
            bindings.event(key, Phase::Results),
            Some(AppEvent::SelectNext)
        );
    }

    #[test]
    fn config_override_names_are_validated() {
        let bindings =
            KeyBindings::with_overrides(&BTreeMap::from([("next".into(), "ctrl+j".into())]))
                .unwrap();
        let key = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
        assert_eq!(
            bindings.event(key, Phase::Results),
            Some(AppEvent::SelectNext)
        );
        assert!(
            KeyBindings::with_overrides(&BTreeMap::from([(
                "launch-missiles".into(),
                "ctrl+j".into(),
            )]))
            .is_err()
        );
    }

    #[test]
    fn enter_submits_prompt_but_inserts_result() {
        let bindings = KeyBindings::default();
        let key = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(
            bindings.event(key, Phase::Prompt),
            Some(AppEvent::SubmitPrompt)
        );
        assert_eq!(
            bindings.event(key, Phase::Results),
            Some(AppEvent::RequestInsert)
        );
        for modifiers in [
            KeyModifiers::SHIFT,
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
        ] {
            let modified = KeyEvent::new(KeyCode::Enter, modifiers);
            assert_eq!(
                bindings.event(modified, Phase::Prompt),
                Some(AppEvent::SubmitPrompt)
            );
        }
    }

    #[test]
    fn prompt_editing_uses_terminal_word_and_line_shortcuts() {
        let bindings = KeyBindings::default();
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Home, KeyModifiers::NONE),
                Phase::Prompt
            ),
            Some(AppEvent::MoveCursorStart)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Left, KeyModifiers::ALT),
                Phase::Prompt
            ),
            Some(AppEvent::MoveCursorWordLeft)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL),
                Phase::Prompt
            ),
            Some(AppEvent::MoveCursorWordRight)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Backspace, KeyModifiers::ALT),
                Phase::Prompt
            ),
            Some(AppEvent::DeleteWordBackward)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
                Phase::Prompt
            ),
            Some(AppEvent::MoveCursorStart)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT),
                Phase::Prompt
            ),
            Some(AppEvent::MoveCursorWordLeft)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Delete, KeyModifiers::ALT),
                Phase::Prompt
            ),
            Some(AppEvent::DeleteWordForward)
        );
    }

    #[test]
    fn tab_refines_and_ctrl_y_executes() {
        let bindings = KeyBindings::default();
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
                Phase::Results
            ),
            Some(AppEvent::RefinePrompt)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
                Phase::Results
            ),
            Some(AppEvent::RequestExecute)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
                Phase::ConfirmRisk
            ),
            Some(AppEvent::ConfirmExecute)
        );
    }

    #[test]
    fn arrows_browse_history_outside_current_results() {
        let bindings = KeyBindings::default();
        let up = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
        let down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);

        assert_eq!(
            bindings.event(up, Phase::Prompt),
            Some(AppEvent::HistoryPrevious)
        );
        assert_eq!(
            bindings.event(up, Phase::History),
            Some(AppEvent::HistoryPrevious)
        );
        assert_eq!(
            bindings.event(down, Phase::History),
            Some(AppEvent::HistoryNext)
        );
        assert_eq!(
            bindings.event(up, Phase::Results),
            Some(AppEvent::SelectPrevious)
        );
    }

    #[test]
    fn history_delete_has_separate_request_and_confirmation_keys() {
        let bindings = KeyBindings::default();

        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
                Phase::History
            ),
            Some(AppEvent::RequestDeleteHistory)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
                Phase::ConfirmDelete
            ),
            Some(AppEvent::ConfirmDeleteHistory)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
                Phase::ConfirmDelete
            ),
            Some(AppEvent::Cancel)
        );
    }

    #[test]
    fn delete_confirmation_accepts_uppercase_choices() {
        let bindings = KeyBindings::default();
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT),
                Phase::ConfirmDelete
            ),
            Some(AppEvent::ConfirmDeleteHistory)
        );
        assert_eq!(
            bindings.event(
                KeyEvent::new(KeyCode::Char('N'), KeyModifiers::SHIFT),
                Phase::ConfirmDelete
            ),
            Some(AppEvent::Cancel)
        );
    }

    #[test]
    fn hints_follow_reassigned_shortcuts() {
        let mut bindings = KeyBindings::default();
        bindings.set("enter", Command::Cancel).unwrap();
        bindings.set("alt+i", Command::InsertResult).unwrap();

        assert_eq!(bindings.hint(Command::Cancel).as_deref(), Some("Esc"));
        assert_eq!(
            bindings.hint(Command::InsertResult).as_deref(),
            Some("Alt+I")
        );
    }

    #[test]
    fn conflicting_overrides_cannot_remove_a_required_action() {
        let result =
            KeyBindings::with_overrides(&BTreeMap::from([("cancel".into(), "enter".into())]));

        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("insert action without a shortcut")
        );
    }
}
