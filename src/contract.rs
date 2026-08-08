use std::fmt;
use std::io::{self, Write};
use std::process::ExitCode;

pub const PROTOCOL_VERSION: u8 = 1;
pub const EXIT_INSERT: u8 = 0;
pub const EXIT_EXECUTE: u8 = 10;
pub const EXIT_CANCEL: u8 = 130;
pub const EXIT_ERROR: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellAction {
    Insert(String),
    Execute(String),
    Cancel,
}

impl ShellAction {
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Insert(_) => EXIT_INSERT,
            Self::Execute(_) => EXIT_EXECUTE,
            Self::Cancel => EXIT_CANCEL,
        }
    }

    pub fn write_stdout(&self, mut output: impl Write) -> io::Result<()> {
        match self {
            Self::Insert(command) | Self::Execute(command) => output.write_all(command.as_bytes()),
            Self::Cancel => Ok(()),
        }
    }

    pub fn finish(&self) -> io::Result<ExitCode> {
        self.write_stdout(io::stdout().lock())?;
        Ok(ExitCode::from(self.exit_code()))
    }
}

impl fmt::Display for ShellAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Insert(_) => f.write_str("insert"),
            Self::Execute(_) => f.write_str("execute"),
            Self::Cancel => f.write_str("cancel"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdout_is_exact_and_has_no_implicit_newline() {
        let action = ShellAction::Insert("printf 'a\\nb'".into());
        let mut output = Vec::new();
        action.write_stdout(&mut output).unwrap();
        assert_eq!(output, b"printf 'a\\nb'");
        assert_eq!(action.exit_code(), EXIT_INSERT);
    }

    #[test]
    fn actions_have_stable_exit_codes() {
        assert_eq!(ShellAction::Execute("true".into()).exit_code(), 10);
        assert_eq!(ShellAction::Cancel.exit_code(), 130);
        assert_eq!(PROTOCOL_VERSION, 1);
    }
}
