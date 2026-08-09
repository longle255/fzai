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
        let (modifiers, key) = match parts.as_slice() {
            [key] => (KeyModifiers::NONE, *key),
            ["ctrl", key] => (KeyModifiers::CONTROL, *key),
            ["alt", key] => (KeyModifiers::ALT, *key),
            _ => bail!("invalid key chord {value:?}"),
        };
        let code = match key {
            "enter" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" | "escape" => KeyCode::Esc,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "backspace" => KeyCode::Backspace,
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
        Ok(bindings)
    }

    pub fn set(&mut self, chord: &str, command: Command) -> Result<()> {
        self.bindings.insert(chord.parse()?, command);
        Ok(())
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
                (Command::InsertResult, Phase::Results) => Some(AppEvent::RequestInsert),
                (Command::Execute | Command::ConfirmExecute, Phase::Results) => {
                    Some(AppEvent::RequestExecute)
                }
                (Command::Execute | Command::ConfirmExecute, Phase::ConfirmRisk) => {
                    Some(AppEvent::ConfirmExecute)
                }
                (Command::Refine | Command::Preview, Phase::Results) => {
                    Some(AppEvent::RefinePrompt)
                }
                (Command::Previous, _) => Some(AppEvent::SelectPrevious),
                (Command::Next, _) => Some(AppEvent::SelectNext),
                _ => None,
            };
        }
        match key.code {
            KeyCode::Char(character)
                if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT =>
            {
                Some(AppEvent::Insert(character))
            }
            KeyCode::Backspace => Some(AppEvent::Backspace),
            KeyCode::Left => Some(AppEvent::MoveCursorLeft),
            KeyCode::Right => Some(AppEvent::MoveCursorRight),
            _ => None,
        }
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
}
