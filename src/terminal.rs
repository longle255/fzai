use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::panic::{self, PanicHookInfo};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::{
    Hide, MoveDown, MoveToColumn, MoveToNextLine, MoveUp, RestorePosition, SavePosition, Show,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crossterm::style::{
    Attribute, Color as CrosstermColor, Print, ResetColor, SetAttribute, SetBackgroundColor,
    SetForegroundColor,
};
use crossterm::terminal::{Clear, ClearType, disable_raw_mode, enable_raw_mode};
use crossterm::{execute, queue};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::{Terminal, TerminalOptions, Viewport};

use crate::app::{App, AppEvent};
use crate::contract::ShellAction;
use crate::input::KeyBindings;
use crate::ui;

pub type InlineTerminal = Terminal<TestBackend>;

const LOADING_REFRESH_INTERVAL: Duration = Duration::from_millis(80);

pub struct TerminalGuard {
    terminal: Option<InlineTerminal>,
    output: File,
    height: u16,
    presented: Option<Buffer>,
}

impl TerminalGuard {
    pub fn new(height: u16) -> io::Result<Self> {
        let mut output = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        enable_raw_mode()?;
        let (width, screen_height) = crossterm::terminal::size().unwrap_or((80, height));
        let height = height.min(screen_height);
        if let Err(error) = reserve_widget_space(&mut output, height) {
            let _ = disable_raw_mode();
            return Err(error);
        }
        let viewport = Viewport::Fixed(Rect::new(0, 0, width, height));
        let backend = TestBackend::new(width, height);
        let terminal = Terminal::with_options(backend, TerminalOptions { viewport })
            .expect("test backend initialization is infallible");
        Ok(Self {
            terminal: Some(terminal),
            output,
            height,
            presented: None,
        })
    }

    pub fn terminal(&mut self) -> &mut InlineTerminal {
        self.terminal.as_mut().expect("terminal guard is active")
    }

    pub fn resize(&mut self, width: u16, height: u16) -> io::Result<()> {
        if self.height != height {
            clear_widget_space(&mut self.output)?;
            reserve_widget_space(&mut self.output, height)?;
            self.height = height;
        }
        let backend = TestBackend::new(width, height);
        self.terminal = Some(
            Terminal::with_options(
                backend,
                TerminalOptions {
                    viewport: Viewport::Fixed(Rect::new(0, 0, width, height)),
                },
            )
            .expect("test backend initialization is infallible"),
        );
        self.presented = None;
        Ok(())
    }

    pub fn present(&mut self, app: &App) -> io::Result<()> {
        let terminal = self.terminal.as_ref().expect("terminal guard is active");
        let buffer = terminal.backend().buffer();
        let mut update = Vec::new();
        queue!(update, Hide)?;
        present_buffer(&mut update, buffer, self.presented.as_ref())?;
        let area = buffer.area;
        if matches!(
            app.phase,
            crate::app::Phase::Prompt | crate::app::Phase::Generating | crate::app::Phase::Error
        ) {
            let x = ui::prompt_cursor_x(app, area).min(area.right().saturating_sub(1));
            queue!(
                update,
                RestorePosition,
                MoveDown(area.height.saturating_sub(1)),
                MoveToColumn(x),
                Show
            )?;
        }
        self.output.write_all(&update)?;
        self.presented = Some(buffer.clone());
        self.output.flush()
    }

    pub fn restore(&mut self) -> io::Result<()> {
        if self.terminal.take().is_some() {
            let clear_result = clear_widget_space(&mut self.output);
            let raw_mode_result = disable_raw_mode();
            clear_result?;
            raw_mode_result?;
        }
        Ok(())
    }
}

fn reserve_widget_space(output: &mut impl Write, height: u16) -> io::Result<()> {
    queue!(output, MoveToNextLine(1))?;
    for _ in 1..height {
        output.write_all(b"\r\n")?;
    }
    queue!(
        output,
        MoveUp(height.saturating_sub(1)),
        MoveToColumn(0),
        SavePosition,
        Clear(ClearType::FromCursorDown)
    )?;
    output.flush()
}

fn clear_widget_space(output: &mut impl Write) -> io::Result<()> {
    execute!(
        output,
        RestorePosition,
        Clear(ClearType::FromCursorDown),
        MoveUp(1),
        MoveToColumn(0),
        ResetColor,
        SetAttribute(Attribute::Reset),
        Show
    )
}

fn present_buffer(
    output: &mut impl Write,
    buffer: &Buffer,
    previous: Option<&Buffer>,
) -> io::Result<()> {
    let mut foreground = Color::Reset;
    let mut background = Color::Reset;
    let mut modifiers = Modifier::empty();
    let mut rendered = false;
    for y in 0..buffer.area.height {
        let changed = |x| {
            previous.is_none_or(|previous| {
                previous.area != buffer.area || previous[(x, y)] != buffer[(x, y)]
            })
        };
        let Some(start) = (0..buffer.area.width).find(|&x| changed(x)) else {
            continue;
        };
        let end = (start..buffer.area.width)
            .rfind(|&x| changed(x))
            .unwrap_or(start);
        rendered = true;
        queue!(output, RestorePosition, MoveDown(y), MoveToColumn(start))?;
        for x in start..=end {
            let cell = &buffer[(x, y)];
            if cell.modifier != modifiers {
                queue!(output, SetAttribute(Attribute::Reset))?;
                queue_modifiers(output, cell.modifier)?;
                modifiers = cell.modifier;
            }
            if cell.fg != foreground {
                queue!(output, SetForegroundColor(terminal_color(cell.fg)))?;
                foreground = cell.fg;
            }
            if cell.bg != background {
                queue!(output, SetBackgroundColor(terminal_color(cell.bg)))?;
                background = cell.bg;
            }
            queue!(output, Print(cell.symbol()))?;
        }
    }
    if rendered {
        queue!(output, ResetColor, SetAttribute(Attribute::Reset))?;
    }
    Ok(())
}

fn queue_modifiers(output: &mut impl Write, modifiers: Modifier) -> io::Result<()> {
    let attributes = [
        (Modifier::BOLD, Attribute::Bold),
        (Modifier::DIM, Attribute::Dim),
        (Modifier::ITALIC, Attribute::Italic),
        (Modifier::UNDERLINED, Attribute::Underlined),
        (Modifier::SLOW_BLINK, Attribute::SlowBlink),
        (Modifier::RAPID_BLINK, Attribute::RapidBlink),
        (Modifier::REVERSED, Attribute::Reverse),
        (Modifier::HIDDEN, Attribute::Hidden),
        (Modifier::CROSSED_OUT, Attribute::CrossedOut),
    ];
    for (modifier, attribute) in attributes {
        if modifiers.contains(modifier) {
            queue!(output, SetAttribute(attribute))?;
        }
    }
    Ok(())
}

fn terminal_color(color: Color) -> CrosstermColor {
    match color {
        Color::Reset => CrosstermColor::Reset,
        Color::Black => CrosstermColor::Black,
        Color::Red => CrosstermColor::DarkRed,
        Color::Green => CrosstermColor::DarkGreen,
        Color::Yellow => CrosstermColor::DarkYellow,
        Color::Blue => CrosstermColor::DarkBlue,
        Color::Magenta => CrosstermColor::DarkMagenta,
        Color::Cyan => CrosstermColor::DarkCyan,
        Color::Gray => CrosstermColor::Grey,
        Color::DarkGray => CrosstermColor::DarkGrey,
        Color::LightRed => CrosstermColor::Red,
        Color::LightGreen => CrosstermColor::Green,
        Color::LightYellow => CrosstermColor::Yellow,
        Color::LightBlue => CrosstermColor::Blue,
        Color::LightMagenta => CrosstermColor::Magenta,
        Color::LightCyan => CrosstermColor::Cyan,
        Color::White => CrosstermColor::White,
        Color::Rgb(red, green, blue) => CrosstermColor::Rgb {
            r: red,
            g: green,
            b: blue,
        },
        Color::Indexed(index) => CrosstermColor::AnsiValue(index),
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
    let height = crossterm::terminal::size()?.1.clamp(4, 9);
    let mut guard = TerminalGuard::new(height)?;
    let input = TtyInput::new()?;
    let mut dirty = true;
    let mut previous_size = (0, 0);
    let mut last_loading_refresh = Instant::now();
    loop {
        let (width, screen_height) = crossterm::terminal::size()?;
        let height = screen_height.clamp(4, 9);
        if previous_size != (width, height) {
            if previous_size != (0, 0) {
                guard.resize(width, height)?;
            }
            previous_size = (width, height);
            app.update(AppEvent::Resize { width, height });
            dirty = true;
        }
        if let Some(event) = on_event(app) {
            dirty = true;
            if let Some(action) = app.update(event) {
                guard.restore()?;
                return Ok(action);
            }
        }
        if dirty {
            guard
                .terminal()
                .draw(|frame| {
                    ui::render_with_bindings(frame, app, bindings);
                    if matches!(
                        app.phase,
                        crate::app::Phase::Prompt
                            | crate::app::Phase::Generating
                            | crate::app::Phase::Error
                    ) {
                        let area = frame.area();
                        let y = area.y + area.height.saturating_sub(1);
                        let x = ui::prompt_cursor_x(app, area).min(area.right().saturating_sub(1));
                        frame.set_cursor_position((x, y));
                    }
                })
                .expect("test backend drawing is infallible");
            guard.present(app)?;
            dirty = false;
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
        if app.phase == crate::app::Phase::Generating
            && last_loading_refresh.elapsed() >= LOADING_REFRESH_INTERVAL
        {
            dirty = true;
            last_loading_refresh = Instant::now();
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
            b'\r' => Ok(key(KeyCode::Enter, KeyModifiers::NONE)),
            // Raw terminals commonly report Ctrl+Enter as LF while Enter is CR.
            b'\n' => Ok(key(KeyCode::Enter, KeyModifiers::CONTROL)),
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
        let Some(second) = self.read_escape_byte()? else {
            return Ok(key(KeyCode::Esc, KeyModifiers::NONE));
        };
        match second {
            b'[' => self.decode_csi(),
            b'O' => {
                let Some(final_byte) = self.read_escape_byte()? else {
                    return Ok(key(KeyCode::Esc, KeyModifiers::NONE));
                };
                Ok(key(ss3_code(final_byte), KeyModifiers::NONE))
            }
            _ => Ok(key(alt_code(second), KeyModifiers::ALT)),
        }
    }

    fn read_escape_byte(&self) -> io::Result<Option<u8>> {
        match self.bytes.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => result.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => Ok(None),
        }
    }

    fn decode_csi(&self) -> io::Result<KeyEvent> {
        let mut sequence = Vec::with_capacity(8);
        for _ in 0..32 {
            let Some(byte) = self.read_escape_byte()? else {
                return Ok(key(KeyCode::Esc, KeyModifiers::NONE));
            };
            sequence.push(byte);
            if (0x40..=0x7e).contains(&byte) {
                return Ok(decode_csi_sequence(&sequence));
            }
        }
        Ok(key(KeyCode::Null, KeyModifiers::NONE))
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

fn modifier_from_csi(value: Option<u16>) -> KeyModifiers {
    let Some(value) = value else {
        return KeyModifiers::NONE;
    };
    let bits = value.saturating_sub(1);
    let mut modifiers = KeyModifiers::NONE;
    if bits & 1 != 0 {
        modifiers.insert(KeyModifiers::SHIFT);
    }
    if bits & 2 != 0 {
        modifiers.insert(KeyModifiers::ALT);
    }
    if bits & 4 != 0 {
        modifiers.insert(KeyModifiers::CONTROL);
    }
    if bits & 8 != 0 {
        modifiers.insert(KeyModifiers::SUPER);
    }
    modifiers
}

fn decode_csi_sequence(sequence: &[u8]) -> KeyEvent {
    let Some((&final_byte, body)) = sequence.split_last() else {
        return key(KeyCode::Null, KeyModifiers::NONE);
    };
    let text = String::from_utf8_lossy(body);
    let values = text
        .split(';')
        .filter_map(|value| value.parse::<u16>().ok())
        .collect::<Vec<_>>();
    let modifier = modifier_from_csi(values.get(1).copied());
    let code = match final_byte {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'H' => KeyCode::Home,
        b'F' => KeyCode::End,
        b'Z' => KeyCode::Tab,
        b'~' => match values.first().copied() {
            Some(1 | 7) => KeyCode::Home,
            Some(3) => KeyCode::Delete,
            Some(4 | 8) => KeyCode::End,
            Some(13) if values.get(1).is_some() => KeyCode::Enter,
            Some(27) if values.get(2) == Some(&13) => KeyCode::Enter,
            _ => KeyCode::Null,
        },
        b'u' if values.first() == Some(&13) => KeyCode::Enter,
        _ => KeyCode::Null,
    };
    let modifier = if final_byte == b'Z' {
        KeyModifiers::SHIFT
    } else {
        modifier
    };
    key(code, modifier)
}

fn ss3_code(byte: u8) -> KeyCode {
    match byte {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'H' => KeyCode::Home,
        b'F' => KeyCode::End,
        _ => KeyCode::Null,
    }
}

fn alt_code(byte: u8) -> KeyCode {
    match byte {
        b'\r' | b'\n' => KeyCode::Enter,
        0x7f | 0x08 => KeyCode::Backspace,
        0x01..=0x1a => KeyCode::Char(char::from(b'a' + byte - 1)),
        _ => KeyCode::Char(char::from(byte)),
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

    #[test]
    fn widget_reservation_uses_relative_cursor_commands_without_a_query() {
        let mut output = Vec::new();
        reserve_widget_space(&mut output, 4).unwrap();
        assert!(!output.windows(4).any(|bytes| bytes == b"\x1b[6n"));
        assert_eq!(output.windows(2).filter(|pair| *pair == b"\r\n").count(), 3);
    }

    #[test]
    fn unchanged_cells_are_not_repainted() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 1));
        buffer[(0, 0)].set_symbol("a");
        buffer[(1, 0)].set_symbol("b");
        let mut previous = buffer.clone();
        buffer[(1, 0)].set_symbol("c");

        let mut output = Vec::new();
        present_buffer(&mut output, &buffer, Some(&previous)).unwrap();

        let rendered = String::from_utf8_lossy(&output);
        assert!(rendered.contains('c'));
        assert!(!rendered.contains('a'));

        previous[(1, 0)].set_symbol("c");
        output.clear();
        present_buffer(&mut output, &buffer, Some(&previous)).unwrap();
        assert!(output.is_empty());
    }

    #[test]
    fn decodes_modified_csi_navigation_and_enter() {
        assert_eq!(
            decode_csi_sequence(b"1;5D"),
            key(KeyCode::Left, KeyModifiers::CONTROL)
        );
        assert_eq!(
            decode_csi_sequence(b"1;3C"),
            key(KeyCode::Right, KeyModifiers::ALT)
        );
        assert_eq!(
            decode_csi_sequence(b"H"),
            key(KeyCode::Home, KeyModifiers::NONE)
        );
        assert_eq!(
            decode_csi_sequence(b"1;2F"),
            key(KeyCode::End, KeyModifiers::SHIFT)
        );
        assert_eq!(
            decode_csi_sequence(b"3~"),
            key(KeyCode::Delete, KeyModifiers::NONE)
        );
        assert_eq!(
            decode_csi_sequence(b"13;2u"),
            key(KeyCode::Enter, KeyModifiers::SHIFT)
        );
        assert_eq!(
            decode_csi_sequence(b"27;5;13~"),
            key(KeyCode::Enter, KeyModifiers::CONTROL)
        );
    }

    #[test]
    fn decodes_lf_as_control_enter() {
        let (_sender, receiver) = mpsc::sync_channel(1);
        let input = TtyInput { bytes: receiver };
        assert_eq!(
            input.decode(b'\n').unwrap(),
            key(KeyCode::Enter, KeyModifiers::CONTROL)
        );
    }
}
