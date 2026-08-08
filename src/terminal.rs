use std::fs::{File, OpenOptions};
use std::io;
use std::panic::{self, PanicHookInfo};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use crossterm::cursor::Show;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};

use crate::app::{App, AppEvent};
use crate::contract::ShellAction;
use crate::input::KeyBindings;
use crate::ui;

pub type InlineTerminal = Terminal<CrosstermBackend<File>>;

pub struct TerminalGuard {
    terminal: Option<InlineTerminal>,
    test_viewport: bool,
}

impl TerminalGuard {
    pub fn new(height: u16) -> io::Result<Self> {
        enable_raw_mode()?;
        let tty = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
            Ok(tty) => tty,
            Err(error) => {
                let _ = disable_raw_mode();
                return Err(error);
            }
        };
        let backend = CrosstermBackend::new(tty);
        let test_viewport = std::env::var_os("FZAI_TEST_NO_CURSOR_QUERY").is_some();
        let viewport = if test_viewport {
            let (width, _) = crossterm::terminal::size().unwrap_or((80, height));
            Viewport::Fixed(Rect::new(0, 0, width, height))
        } else {
            Viewport::Inline(height)
        };
        let terminal = match Terminal::with_options(backend, TerminalOptions { viewport }) {
            Ok(terminal) => terminal,
            Err(error) => {
                let _ = disable_raw_mode();
                return Err(error);
            }
        };
        Ok(Self {
            terminal: Some(terminal),
            test_viewport,
        })
    }

    pub fn terminal(&mut self) -> &mut InlineTerminal {
        self.terminal.as_mut().expect("terminal guard is active")
    }

    pub fn restore(&mut self) -> io::Result<()> {
        if let Some(mut terminal) = self.terminal.take() {
            if !self.test_viewport {
                let _ = terminal.clear();
            }
            let _ = terminal.show_cursor();
            disable_raw_mode()?;
            let backend = terminal.backend_mut();
            execute!(backend, Show)?;
        }
        Ok(())
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

pub fn install_panic_restore_hook() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
        let _ = disable_raw_mode();
        if let Ok(mut tty) = OpenOptions::new().write(true).open("/dev/tty") {
            let _ = execute!(tty, Show);
        }
        previous(info);
    }));
}

pub fn run<F>(app: &mut App, bindings: &KeyBindings, mut on_event: F) -> io::Result<ShellAction>
where
    F: FnMut(&mut App) -> Option<AppEvent>,
{
    install_panic_restore_hook();
    let height = crossterm::terminal::size()?.1.clamp(4, 18);
    let mut guard = TerminalGuard::new(height)?;
    let input = TtyInput::new()?;
    let mut dirty = true;
    let mut previous_size = (0, 0);
    loop {
        let size = guard.terminal().size()?;
        if previous_size != (size.width, size.height) {
            if previous_size != (0, 0) {
                guard.terminal().autoresize()?;
            }
            previous_size = (size.width, size.height);
            app.update(AppEvent::Resize {
                width: size.width,
                height: size.height,
            });
            dirty = true;
        }
        if dirty {
            guard.terminal().draw(|frame| {
                ui::render(frame, app);
                if app.phase != crate::app::Phase::ConfirmRisk {
                    let area = frame.area();
                    let y = area.y + area.height.saturating_sub(1);
                    let x = ui::prompt_cursor_x(app, area).min(area.right().saturating_sub(1));
                    frame.set_cursor_position((x, y));
                }
            })?;
            dirty = false;
        }

        if let Some(event) = on_event(app) {
            dirty = true;
            if let Some(action) = app.update(event) {
                guard.restore()?;
                return Ok(action);
            }
        }
        if let Some(key) = input.read_key(Duration::from_millis(50))?
            && let Some(event) = bindings.event(key, app.phase)
        {
            dirty = true;
            if let Some(action) = app.update(event) {
                guard.restore()?;
                return Ok(action);
            }
        }
    }
}

struct TtyInput {
    bytes: Receiver<io::Result<u8>>,
}

impl TtyInput {
    fn new() -> io::Result<Self> {
        let mut tty = OpenOptions::new().read(true).open("/dev/tty")?;
        let (sender, bytes) = mpsc::sync_channel(64);
        thread::spawn(move || {
            loop {
                let mut byte = [0_u8; 1];
                let result = io::Read::read_exact(&mut tty, &mut byte).map(|()| byte[0]);
                let failed = result.is_err();
                if sender.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self { bytes })
    }

    fn read_key(&self, timeout: Duration) -> io::Result<Option<KeyEvent>> {
        let first = match self.bytes.recv_timeout(timeout) {
            Ok(result) => result?,
            Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "TTY input closed",
                ));
            }
        };
        self.decode(first).map(Some)
    }

    fn decode(&self, first: u8) -> io::Result<KeyEvent> {
        match first {
            b'\r' | b'\n' => Ok(key(KeyCode::Enter, KeyModifiers::NONE)),
            b'\t' => Ok(key(KeyCode::Tab, KeyModifiers::NONE)),
            0x7f | 0x08 => Ok(key(KeyCode::Backspace, KeyModifiers::NONE)),
            0x1b => self.decode_escape(),
            0x01..=0x1a => Ok(key(
                KeyCode::Char(char::from(b'a' + first - 1)),
                KeyModifiers::CONTROL,
            )),
            byte if byte.is_ascii() => Ok(key(KeyCode::Char(char::from(byte)), KeyModifiers::NONE)),
            byte => self.decode_unicode(byte),
        }
    }

    fn decode_escape(&self) -> io::Result<KeyEvent> {
        let second = match self.bytes.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => result?,
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {
                return Ok(key(KeyCode::Esc, KeyModifiers::NONE));
            }
        };
        if matches!(second, b'[' | b'O') {
            let third = self
                .bytes
                .recv_timeout(Duration::from_millis(20))
                .map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "incomplete escape key")
                })??;
            let code = match third {
                b'A' => KeyCode::Up,
                b'B' => KeyCode::Down,
                b'C' => KeyCode::Right,
                b'D' => KeyCode::Left,
                _ => KeyCode::Null,
            };
            return Ok(key(code, KeyModifiers::NONE));
        }
        Ok(key(KeyCode::Char(char::from(second)), KeyModifiers::ALT))
    }

    fn decode_unicode(&self, first: u8) -> io::Result<KeyEvent> {
        let length = match first {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid UTF-8 input",
                ));
            }
        };
        let mut bytes = vec![first];
        for _ in 1..length {
            bytes.push(
                self.bytes
                    .recv_timeout(Duration::from_millis(20))
                    .map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidData, "incomplete UTF-8 input")
                    })??,
            );
        }
        let character = std::str::from_utf8(&bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
            .chars()
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty UTF-8 input"))?;
        Ok(key(KeyCode::Char(character), KeyModifiers::NONE))
    }
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_type_is_not_copy_so_cleanup_has_single_owner() {
        assert!(std::mem::needs_drop::<TerminalGuard>());
    }
}
