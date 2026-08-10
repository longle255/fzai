use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Phase};
use crate::candidate::RiskLevel;
use crate::input::{Command, KeyBindings};

const SHORT_MAX_HEIGHT: u16 = 5;
const LOADING_FRAME_MILLIS: u128 = 100;
const GENERATION_STATUS_GUTTER: &str = "   ";

struct LoadingIndicator;

impl LoadingIndicator {
    const WIDTH: usize = 1;
    const CYCLE_LENGTH: usize = 8;
    const TRAIL_LENGTH: usize = 3;
    const PATH: [(usize, usize); Self::CYCLE_LENGTH] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (0, 3),
        (1, 3),
        (1, 2),
        (1, 1),
        (1, 0),
    ];

    fn frame(frame: usize) -> String {
        let frame = frame % Self::CYCLE_LENGTH;
        let mut cells = [0_u8; Self::WIDTH];
        for x in (0..Self::WIDTH * 2).step_by(4) {
            for trail in 0..Self::TRAIL_LENGTH {
                let (dx, dy) = Self::PATH[(frame + trail) % Self::PATH.len()];
                let position = x + dx;
                let column = position / 2;
                let dot = position % 2;
                let bit = match (dot, dy) {
                    (0, 0) => 0x01,
                    (0, 1) => 0x02,
                    (0, 2) => 0x04,
                    (0, 3) => 0x40,
                    (1, 0) => 0x08,
                    (1, 1) => 0x10,
                    (1, 2) => 0x20,
                    (1, 3) => 0x80,
                    _ => unreachable!(),
                };
                cells[column] |= bit;
            }
        }
        cells
            .into_iter()
            .map(|cell| char::from_u32(0x2800 + u32::from(cell)).unwrap_or('\u{2800}'))
            .collect()
    }
}

pub fn render(frame: &mut Frame<'_>, app: &App) {
    render_with_bindings(frame, app, &KeyBindings::default());
}

pub fn render_with_bindings(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings) {
    let area = frame.area();
    if matches!(
        app.phase,
        Phase::Results | Phase::History | Phase::ConfirmRisk | Phase::ConfirmDelete
    ) && area.height <= SHORT_MAX_HEIGHT
    {
        render_short(frame, app, bindings, area);
    } else if matches!(
        app.phase,
        Phase::Results | Phase::History | Phase::ConfirmRisk | Phase::ConfirmDelete
    ) {
        render_result(frame, app, bindings, area);
    } else {
        render_request(frame, app, bindings, area);
    }
    if app.phase == Phase::ConfirmRisk {
        render_confirmation(frame, app, bindings, area);
    } else if app.phase == Phase::ConfirmDelete {
        render_delete_confirmation(frame, bindings, area);
    }
}

fn render_request(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let prompt_height = 2.min(area.height);
    let available_status_height = area.height.saturating_sub(prompt_height);
    let status_height = match app.phase {
        Phase::Error => available_status_height.min(3),
        Phase::Generating if !app.streamed_commands().is_empty() => available_status_height,
        _ => available_status_height.min(1),
    };
    let prompt_area = Rect {
        y: area.bottom().saturating_sub(prompt_height),
        height: prompt_height,
        ..area
    };
    let status_area = Rect {
        y: prompt_area.y.saturating_sub(status_height),
        height: status_height,
        ..area
    };
    render_status(frame, app, bindings, status_area);
    render_prompt(frame, app, prompt_area);
}

fn render_result(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(area);
    render_candidate(frame, app, rows[0]);
    render_result_help(frame, app, bindings, rows[1]);
}

fn render_short(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(area);
    render_request_summary(frame, app, rows[0]);
    let selected = app
        .selected_candidate()
        .map_or_else(|| state_message(app), |candidate| candidate.command.clone());
    let marker = if app.selected_candidate().is_some() {
        "> "
    } else {
        "  "
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                marker,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(selected),
        ])),
        rows[1],
    );
    render_result_help(frame, app, bindings, rows[2]);
}

fn render_candidate(frame: &mut Frame<'_>, app: &App, area: Rect) {
    if let Some(candidate) = app.selected_candidate() {
        let command_height = wrapped_height(&candidate.command, area.width.saturating_sub(2))
            .min(area.height.saturating_sub(2).max(1));
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(command_height),
            Constraint::Min(1),
        ])
        .split(area);
        render_request_summary(frame, app, rows[0]);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    "> ",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    candidate.command.clone(),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            ]))
            .wrap(Wrap { trim: false }),
            rows[1],
        );

        let mut lines = Vec::new();
        lines.push(Line::from(candidate.explanation.clone()));
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(
                format!("Syntax {}", syntax_name(candidate.syntax_valid)),
                syntax_style(candidate.syntax_valid),
            ),
            Span::styled("  |  ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!("Risk {}", risk_name(candidate.risk)),
                risk_style(candidate.risk),
            ),
        ]));
        for assumption in &candidate.assumptions {
            lines.push(Line::from(vec![
                Span::styled("Assumes  ", Style::default().fg(Color::DarkGray)),
                Span::raw(assumption.clone()),
            ]));
        }
        for reason in &candidate.risk_reasons {
            lines.push(Line::from(vec![
                Span::styled("Risk  ", risk_style(candidate.risk)),
                Span::raw(reason.clone()),
            ]));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), rows[2]);
    }
}

fn render_request_summary(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let mut spans = Vec::new();
    if let Some((position, total)) = app.history_position() {
        spans.push(Span::styled(
            format!("History {position}/{total}  "),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ));
    }
    spans.extend([
        Span::styled("Request  ", Style::default().fg(Color::DarkGray)),
        Span::raw(app.prompt.clone()),
    ]);
    frame.render_widget(
        Paragraph::new(Line::from(spans)).wrap(Wrap { trim: true }),
        area,
    );
}

fn render_status(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let lines = match app.phase {
        Phase::Prompt => vec![prompt_help(app, bindings, area.width)],
        Phase::Generating => {
            let mut lines = vec![Line::from(vec![
                Span::styled(
                    loading_indicator(app),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    "  Generating commands...  ",
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                key(binding_hint(bindings, Command::Cancel, "Esc")),
                label(" stop"),
            ])];
            lines.extend(
                app.streamed_commands()
                    .iter()
                    .enumerate()
                    .map(|(index, command)| {
                        let label = if index == 0 {
                            "Draft  ".into()
                        } else {
                            format!("Draft {}  ", index + 1)
                        };
                        Line::from(vec![
                            Span::raw(GENERATION_STATUS_GUTTER),
                            Span::styled(label, Style::default().fg(Color::DarkGray)),
                            Span::styled(command.clone(), Style::default().fg(Color::Cyan)),
                        ])
                    }),
            );
            lines
        }
        Phase::Error => vec![
            Line::from(vec![
                Span::styled(
                    "Error  ",
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    app.error.as_deref().unwrap_or("Something went wrong."),
                    Style::default().fg(Color::LightRed),
                ),
            ]),
            Line::from(vec![
                key(binding_hint(bindings, Command::InsertResult, "Enter")),
                label(" retry   "),
                key(binding_hint(bindings, Command::Cancel, "Esc")),
                label(" close"),
            ]),
        ],
        _ => vec![Line::from("")],
    };
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap {
            trim: app.phase != Phase::Generating,
        }),
        area,
    );
}

fn loading_indicator(app: &App) -> String {
    let frame = app.generation_elapsed().map_or(0, |elapsed| {
        usize::try_from(elapsed.as_millis() / LOADING_FRAME_MILLIS).unwrap_or(usize::MAX)
    });
    loading_indicator_frame(frame)
}

fn prompt_help(app: &App, bindings: &KeyBindings, width: u16) -> Line<'static> {
    let mut spans = if width >= 48 {
        vec![
            label("Describe the command you need   "),
            key(binding_hint(bindings, Command::InsertResult, "Enter")),
            label(" generate"),
        ]
    } else {
        vec![label("Describe the command you need")]
    };
    if !app.history_records().is_empty() && width >= 65 {
        spans.extend([
            label("   "),
            key(binding_hint(bindings, Command::Previous, "Up")),
            label(" history"),
        ]);
    }
    Line::from(spans)
}

fn loading_indicator_frame(frame: usize) -> String {
    LoadingIndicator::frame(frame)
}

fn render_result_help(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let prefix = (app.candidates.len() > 1)
        .then(|| format!("{}/{}", app.selected + 1, app.candidates.len()));
    let spans = if app.history_position().is_some() {
        history_help(bindings, prefix, area.width)
    } else {
        result_help(bindings, prefix, area.width)
    };
    frame.render_widget(
        Paragraph::new(Line::from(spans)).block(
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::default().fg(Color::DarkGray)),
        ),
        Rect {
            y: area.y.saturating_sub(1),
            height: area.height.saturating_add(1),
            ..area
        },
    );
}

fn result_help(bindings: &KeyBindings, prefix: Option<String>, width: u16) -> Vec<Span<'static>> {
    let hints = vec![
        (
            binding_hint(bindings, Command::InsertResult, "Enter"),
            "insert",
        ),
        (run_hint(bindings), "run"),
        (binding_hint(bindings, Command::Refine, "Tab"), "edit"),
        (
            navigation_hint(bindings, Command::Previous, Command::Next, "Up/Down"),
            "options",
        ),
        (binding_hint(bindings, Command::Cancel, "Esc"), "close"),
    ];
    adaptive_help(prefix, hints, width)
}

fn history_help(bindings: &KeyBindings, prefix: Option<String>, width: u16) -> Vec<Span<'static>> {
    let hints = vec![
        (
            navigation_hint(bindings, Command::Previous, Command::Next, "Up/Down"),
            "history",
        ),
        (
            binding_hint(bindings, Command::InsertResult, "Enter"),
            "insert",
        ),
        (run_hint(bindings), "run"),
        (
            binding_hint(bindings, Command::DeleteHistory, "Ctrl+D"),
            "delete",
        ),
        (binding_hint(bindings, Command::Refine, "Tab"), "edit"),
        ("Left/Right".into(), "options"),
        (binding_hint(bindings, Command::Cancel, "Esc"), "close"),
    ];
    adaptive_help(prefix, hints, width)
}

fn adaptive_help(
    prefix: Option<String>,
    hints: Vec<(String, &'static str)>,
    width: u16,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut used = 0_usize;
    if let Some(prefix) = prefix {
        used = prefix.width();
        spans.push(Span::styled(prefix, Style::default().fg(Color::DarkGray)));
    }
    for (shortcut, action) in hints {
        let hint_width = shortcut.width() + 1 + action.width();
        let separator_width = usize::from(!spans.is_empty()) * 3;
        if used + separator_width + hint_width > usize::from(width) {
            continue;
        }
        if separator_width > 0 {
            spans.push(label("   "));
            used += separator_width;
        }
        spans.push(key(shortcut));
        spans.push(label(format!(" {action}")));
        used += hint_width;
    }
    spans
}

fn binding_hint(bindings: &KeyBindings, command: Command, fallback: &str) -> String {
    bindings.hint(command).unwrap_or_else(|| fallback.into())
}

fn run_hint(bindings: &KeyBindings) -> String {
    bindings
        .hint_any(&[Command::ConfirmExecute, Command::Execute])
        .unwrap_or_else(|| "Ctrl+Y".into())
}

fn navigation_hint(
    bindings: &KeyBindings,
    previous: Command,
    next: Command,
    fallback: &str,
) -> String {
    match (bindings.hint(previous), bindings.hint(next)) {
        (Some(previous), Some(next)) => format!("{previous}/{next}"),
        _ => fallback.into(),
    }
}

fn key(value: impl Into<String>) -> Span<'static> {
    Span::styled(
        value.into(),
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )
}

fn label(value: impl Into<String>) -> Span<'static> {
    Span::styled(value.into(), Style::default().fg(Color::DarkGray))
}

fn render_prompt(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let (prompt, _) = prompt_view(app, area.width);
    let line = Line::from(vec![
        Span::styled(
            "> ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(prompt),
    ]);
    frame.render_widget(
        Paragraph::new(line).block(Block::default().borders(Borders::TOP)),
        area,
    );
}

fn render_confirmation(frame: &mut Frame<'_>, app: &App, bindings: &KeyBindings, area: Rect) {
    let width = if area.width < 20 {
        area.width
    } else {
        area.width.saturating_sub(4).clamp(20, 68)
    };
    let height = 6.min(area.height);
    let popup = centered_rect(width, height, area);
    frame.render_widget(Clear, popup);
    let candidate = app.selected_candidate();
    let risk = candidate.map_or(RiskLevel::High, |candidate| candidate.risk);
    let reasons = candidate
        .map(|candidate| candidate.risk_reasons.join("; "))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "This command can make consequential changes".into());
    let lines = if popup.height < 6 || popup.width < 40 {
        vec![
            Line::from(Span::styled(
                format!("{} risk: run?", title_case(risk_name(risk))),
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(vec![
                key(run_hint(bindings)),
                label(" run   "),
                key(binding_hint(bindings, Command::Cancel, "Esc")),
                label(" back"),
            ]),
        ]
    } else {
        vec![
            Line::from(Span::styled(
                format!("Run this {}-risk command?", risk_name(risk)),
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(reasons),
            Line::from(vec![
                key(run_hint(bindings)),
                label(" run anyway   "),
                key(binding_hint(bindings, Command::Cancel, "Esc")),
                label(" go back"),
            ]),
        ]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL)),
        popup,
    );
}

fn render_delete_confirmation(frame: &mut Frame<'_>, bindings: &KeyBindings, area: Rect) {
    let width = if area.width < 20 {
        area.width
    } else {
        area.width.saturating_sub(4).clamp(20, 54)
    };
    let popup = centered_rect(width, 6.min(area.height), area);
    frame.render_widget(Clear, popup);
    let lines = if popup.height < 5 {
        vec![
            Line::from(Span::styled(
                "Delete saved request?",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from("Y delete   N/Esc keep"),
        ]
    } else if popup.width < 30 {
        vec![
            Line::from(Span::styled(
                "Delete request?",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from("Cannot be undone"),
            Line::from("Y del   N/Esc keep"),
        ]
    } else {
        vec![
            Line::from(Span::styled(
                "Delete saved request?",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from("This removes the request and its commands. It cannot be undone."),
            Line::from(vec![
                key("Y"),
                label(" delete   "),
                key("N"),
                label(" or "),
                key(binding_hint(bindings, Command::Cancel, "Esc")),
                label(" keep"),
            ]),
        ]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL)),
        popup,
    );
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

fn state_message(app: &App) -> String {
    match app.phase {
        Phase::Prompt => "Describe the command you need, then press Enter".into(),
        Phase::Generating => "Generating...".into(),
        Phase::Error => app
            .error
            .clone()
            .unwrap_or_else(|| "Something went wrong.".into()),
        Phase::History | Phase::ConfirmDelete => "No saved request".into(),
        _ => "No command options".into(),
    }
}

fn risk_name(risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::Low => "low",
        RiskLevel::Moderate => "moderate",
        RiskLevel::High => "high",
        RiskLevel::Critical => "critical",
    }
}

fn title_case(value: &str) -> String {
    let mut characters = value.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

fn risk_style(risk: RiskLevel) -> Style {
    match risk {
        RiskLevel::Low => Style::default().fg(Color::Green),
        RiskLevel::Moderate => Style::default().fg(Color::Yellow),
        RiskLevel::High | RiskLevel::Critical => Style::default().fg(Color::Red),
    }
}

fn syntax_name(valid: Option<bool>) -> &'static str {
    match valid {
        Some(true) => "valid",
        Some(false) => "invalid",
        None => "unchecked",
    }
}

fn syntax_style(valid: Option<bool>) -> Style {
    match valid {
        Some(true) => Style::default().fg(Color::Green),
        Some(false) => Style::default().fg(Color::Red),
        None => Style::default().fg(Color::Yellow),
    }
}

#[must_use]
pub fn prompt_cursor_x(app: &App, area: Rect) -> u16 {
    let (_, prompt_width) = prompt_view(app, area.width);
    area.x + 2 + prompt_width
}

fn prompt_view(app: &App, area_width: u16) -> (String, u16) {
    let graphemes = app.prompt.graphemes(true).collect::<Vec<_>>();
    let cursor = app.cursor.min(graphemes.len());
    let available = usize::from(area_width.saturating_sub(3));
    let prefix_width = graphemes[..cursor]
        .iter()
        .map(|value| value.width())
        .sum::<usize>();
    if prefix_width <= available {
        return (
            graphemes.concat(),
            u16::try_from(prefix_width).unwrap_or(u16::MAX),
        );
    }

    let mut start = cursor;
    let mut cursor_width = 1_usize;
    while start > 0 {
        let width = graphemes[start - 1].width();
        if cursor_width + width > available {
            break;
        }
        start -= 1;
        cursor_width += width;
    }
    let mut visible = String::from("…");
    visible.extend(graphemes[start..cursor].iter().copied());
    let mut used = cursor_width;
    for grapheme in &graphemes[cursor..] {
        if used + grapheme.width() > available {
            break;
        }
        visible.push_str(grapheme);
        used += grapheme.width();
    }
    (visible, u16::try_from(cursor_width).unwrap_or(u16::MAX))
}

fn wrapped_height(value: &str, width: u16) -> u16 {
    let width = usize::from(width.max(1));
    let lines = value
        .lines()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum::<usize>();
    u16::try_from(lines).unwrap_or(u16::MAX).max(1)
}

#[cfg(test)]
mod tests {
    use insta::assert_snapshot;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::candidate::Candidate;
    use crate::history::HistoryRecord;

    fn populated_app(width: u16, height: u16) -> App {
        let mut app = App::default();
        app.terminal_size = (width, height);
        app.prompt = "find files modified today".into();
        app.cursor = app.prompt.chars().count();
        app.phase = Phase::Results;
        app.candidates = vec![Candidate {
            command: "find . -type f -mtime -1 -print".into(),
            explanation: "Finds regular files changed in the last 24 hours.".into(),
            assumptions: vec!["GNU or BSD find is available".into()],
            risk: RiskLevel::Low,
            risk_reasons: vec![],
            syntax_valid: Some(true),
        }];
        app
    }

    fn draw(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn normal_layout_snapshot() {
        assert_snapshot!(draw(&populated_app(90, 9), 90, 9));
    }

    #[test]
    fn narrow_layout_snapshot() {
        assert_snapshot!(draw(&populated_app(48, 9), 48, 9));
    }

    #[test]
    fn short_layout_keeps_selected_command_visible() {
        let output = draw(&populated_app(48, 5), 48, 5);
        assert!(output.contains("find . -type f"));
        assert_snapshot!(output);
    }

    #[test]
    fn generating_layout_keeps_request_and_shows_loading_state() {
        let mut app = App::default();
        app.prompt = "print the current directory".into();
        app.cursor = app.prompt.chars().count();
        app.phase = Phase::Generating;

        let output = draw(&app, 72, 9);

        assert!(output.contains("Generating command"));
        assert!(output.contains("> print the current directory"));
    }

    #[test]
    fn generating_layout_shows_streamed_command_draft() {
        let mut app = App::default();
        app.prompt = "print the current directory".into();
        app.cursor = app.prompt.chars().count();
        app.update(crate::app::AppEvent::SubmitPrompt);
        app.update(crate::app::AppEvent::GenerationPreview(vec!["pwd".into()]));

        let output = draw(&app, 72, 9);

        assert!(output.contains("Draft  pwd"));
        assert!(output.lines().any(|line| line.starts_with("   Draft  pwd")));
        assert!(output.contains("> print the current directory"));
    }

    #[test]
    fn loading_indicator_animates_without_changing_width() {
        let frames = (0..LoadingIndicator::CYCLE_LENGTH)
            .map(loading_indicator_frame)
            .collect::<Vec<_>>();

        assert!(frames.windows(2).any(|frames| frames[0] != frames[1]));
        assert!(
            frames
                .iter()
                .all(|frame| frame.width() == frames[0].width())
        );
        assert_eq!(frames[0].width(), 1);
    }

    #[test]
    fn error_layout_shows_message_and_preserves_request() {
        let mut app = App::default();
        app.prompt = "print the current directory".into();
        app.cursor = app.prompt.chars().count();
        app.phase = Phase::Error;
        app.error = Some("authentication failed; check OPENAI_API_KEY".into());

        let output = draw(&app, 72, 9);

        assert!(output.contains("Error  authentication failed; check OPENAI_API_KEY"));
        assert!(output.contains("Enter retry"));
        assert!(output.contains("Esc close"));
        assert!(output.contains("> print the current directory"));
    }

    #[test]
    fn history_layout_shows_position_navigation_and_delete_action() {
        let record = HistoryRecord {
            prompt: "print the current directory".into(),
            candidates: populated_app(90, 9).candidates,
        };
        let mut app = App::with_history(vec![record]);
        app.update(crate::app::AppEvent::HistoryPrevious);

        let output = draw(&app, 90, 9);

        assert!(output.contains("History 1/1"));
        assert!(output.contains("Up/Down history"));
        assert!(output.contains("Ctrl+D delete"));
        assert!(output.contains("find . -type f -mtime -1 -print"));
    }

    #[test]
    fn history_delete_confirmation_explains_the_permanent_action() {
        let record = HistoryRecord {
            prompt: "print the current directory".into(),
            candidates: populated_app(90, 9).candidates,
        };
        let mut app = App::with_history(vec![record]);
        app.update(crate::app::AppEvent::HistoryPrevious);
        app.update(crate::app::AppEvent::RequestDeleteHistory);

        let output = draw(&app, 90, 9);

        assert!(output.contains("Delete saved request?"));
        assert!(output.contains("It cannot"));
        assert!(output.contains("be undone."));
        assert!(output.contains("Y delete"));
    }

    #[test]
    fn short_history_delete_confirmation_keeps_both_choices_visible() {
        let record = HistoryRecord {
            prompt: "print the current directory".into(),
            candidates: populated_app(48, 4).candidates,
        };
        let mut app = App::with_history(vec![record]);
        app.update(crate::app::AppEvent::HistoryPrevious);
        app.update(crate::app::AppEvent::RequestDeleteHistory);

        let output = draw(&app, 48, 4);

        assert!(output.contains("Delete saved request?"));
        assert!(output.contains("Y delete   N/Esc keep"));
    }

    #[test]
    fn long_prompt_scrolls_and_keeps_a_grapheme_cursor_visible() {
        let mut app = App::default();
        app.prompt = format!(
            "find every cafe{} log modified during the previous week",
            '\u{301}'
        );
        app.cursor = app.prompt.graphemes(true).count();

        let output = draw(&app, 32, 5);

        assert!(output.contains("…"));
        assert!(output.contains("previous week"));
        assert!(prompt_cursor_x(&app, Rect::new(0, 0, 32, 5)) < 32);
    }

    #[test]
    fn long_commands_wrap_before_safety_details_are_sacrificed() {
        let mut app = populated_app(48, 9);
        app.candidates[0].command =
            "find . -type f -name '*.log' -mtime -7 -print0 | xargs -0 wc -l".into();

        let output = draw(&app, 48, 9);

        assert!(output.contains("xargs -0 wc -l"));
        assert!(output.contains("Risk low"));
    }

    #[test]
    fn critical_confirmation_names_the_risk_and_both_actions() {
        let mut app = populated_app(72, 9);
        app.candidates[0].risk = RiskLevel::Critical;
        app.candidates[0].risk_reasons = vec!["Deletes files recursively".into()];
        app.phase = Phase::ConfirmRisk;

        let output = draw(&app, 72, 9);

        assert!(output.contains("Run this critical-risk command?"));
        assert!(output.contains("Ctrl+Y run anyway"));
        assert!(output.contains("Esc go back"));
    }

    #[test]
    fn short_risk_confirmation_keeps_both_actions_visible() {
        let mut app = populated_app(32, 4);
        app.candidates[0].risk = RiskLevel::High;
        app.candidates[0].risk_reasons = vec!["Changes system files".into()];
        app.phase = Phase::ConfirmRisk;

        let output = draw(&app, 32, 4);

        assert!(output.contains("High risk: run?"));
        assert!(output.contains("Ctrl+Y run"));
        assert!(output.contains("Esc back"));
    }

    #[test]
    fn prompt_discloses_saved_history_when_it_exists() {
        let record = HistoryRecord {
            prompt: "print the current directory".into(),
            candidates: populated_app(72, 9).candidates,
        };
        let app = App::with_history(vec![record]);

        let output = draw(&app, 72, 9);

        assert!(output.contains("Enter generate"));
        assert!(output.contains("Up history"));
    }
}
