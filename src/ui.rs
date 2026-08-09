use agents_are_thinking::effect::Effect;
use agents_are_thinking::effects::BrailleSpin;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Phase, RiskLevel};

const SHORT_MAX_HEIGHT: u16 = 5;
const LOADING_FRAME_MILLIS: u128 = 100;

pub fn render(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    if matches!(app.phase, Phase::Results | Phase::ConfirmRisk) && area.height <= SHORT_MAX_HEIGHT {
        render_short(frame, app, area);
    } else if matches!(app.phase, Phase::Results | Phase::ConfirmRisk) {
        render_result(frame, app, area);
    } else {
        render_request(frame, app, area);
    }
    if app.phase == Phase::ConfirmRisk {
        render_confirmation(frame, app, area);
    }
}

fn render_request(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let prompt_height = 2.min(area.height);
    let available_status_height = area.height.saturating_sub(prompt_height);
    let status_height = match app.phase {
        Phase::Error => available_status_height.min(3),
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
    render_status(frame, app, status_area);
    render_prompt(frame, app, prompt_area);
}

fn render_result(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(area);
    render_candidate(frame, app, rows[0]);
    render_result_help(frame, app, rows[1]);
}

fn render_short(frame: &mut Frame<'_>, app: &App, area: Rect) {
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
    render_result_help(frame, app, rows[2]);
}

fn render_candidate(frame: &mut Frame<'_>, app: &App, area: Rect) {
    if let Some(candidate) = app.selected_candidate() {
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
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
            ])),
            rows[1],
        );

        let mut lines = Vec::new();
        lines.push(Line::from(candidate.explanation.clone()));
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(
                syntax_name(candidate.syntax_valid),
                syntax_style(candidate.syntax_valid),
            ),
            Span::styled("  |  ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!("{} risk", risk_name(candidate.risk)),
                risk_style(candidate.risk),
            ),
        ]));
        for assumption in &candidate.assumptions {
            lines.push(Line::from(vec![
                Span::styled("Note  ", Style::default().fg(Color::DarkGray)),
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
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Request  ", Style::default().fg(Color::DarkGray)),
            Span::raw(app.prompt.clone()),
        ]))
        .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_status(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let line = match app.phase {
        Phase::Prompt => Line::from(Span::styled(
            "Type a request, then press Enter",
            Style::default().fg(Color::DarkGray),
        )),
        Phase::Generating => Line::from(vec![
            Span::styled(
                loading_indicator(app),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  Generating command...  ",
                Style::default().add_modifier(Modifier::BOLD),
            ),
            key("Esc"),
            label(" cancel"),
        ]),
        Phase::Error => Line::from(vec![
            Span::styled(
                "Error  ",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                app.error.as_deref().unwrap_or("Unknown error"),
                Style::default().fg(Color::LightRed),
            ),
            Span::styled("  Enter to retry", Style::default().fg(Color::DarkGray)),
        ]),
        _ => Line::from(""),
    };
    frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: true }), area);
}

fn loading_indicator(app: &App) -> String {
    let frame = app.request_started.map_or(0, |started| {
        usize::try_from(started.elapsed().as_millis() / LOADING_FRAME_MILLIS).unwrap_or(usize::MAX)
    });
    loading_indicator_frame(frame)
}

fn loading_indicator_frame(frame: usize) -> String {
    let mut effect = BrailleSpin::new();
    let frame = frame % BrailleSpin::cycle_length();
    (0..=frame).fold(String::new(), |_, _| effect.step())
}

fn render_result_help(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let mut spans = if area.width >= 54 {
        vec![
            key("Esc"),
            label(" cancel   "),
            key("Enter"),
            label(" use command   "),
            key("Tab"),
            label(" refine request"),
        ]
    } else {
        vec![
            key("Esc"),
            label(" cancel  "),
            key("Enter"),
            label(" use  "),
            key("Tab"),
            label(" refine"),
        ]
    };
    if area.width >= 82 {
        spans.extend([label("   "), key("Up/Down"), label(" alternatives")]);
    }
    if app.candidates.len() > 1 {
        spans.insert(
            0,
            Span::styled(
                format!("{}/{}   ", app.selected + 1, app.candidates.len()),
                Style::default().fg(Color::DarkGray),
            ),
        );
    }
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

fn key(value: &'static str) -> Span<'static> {
    Span::styled(
        value,
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )
}

fn label(value: &'static str) -> Span<'static> {
    Span::styled(value, Style::default().fg(Color::DarkGray))
}

fn render_prompt(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let line = Line::from(vec![
        Span::styled(
            "> ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(app.prompt.clone()),
    ]);
    frame.render_widget(
        Paragraph::new(line).block(Block::default().borders(Borders::TOP)),
        area,
    );
}

fn render_confirmation(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let width = if area.width < 20 {
        area.width
    } else {
        area.width.saturating_sub(4).clamp(20, 68)
    };
    let height = 5.min(area.height);
    let popup = centered_rect(width, height, area);
    frame.render_widget(Clear, popup);
    let reasons = app
        .selected_candidate()
        .map(|candidate| candidate.risk_reasons.join(", "))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "This command can make consequential changes".into());
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                "High-risk command",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(reasons),
            Line::from("Press Ctrl+Y to execute; Esc returns to results"),
        ])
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
        Phase::Prompt => "Type a request, then press Enter".into(),
        Phase::Generating => "Generating...".into(),
        Phase::Error => app.error.clone().unwrap_or_else(|| "Unknown error".into()),
        _ => "No candidates".into(),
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

fn risk_style(risk: RiskLevel) -> Style {
    match risk {
        RiskLevel::Low => Style::default().fg(Color::Green),
        RiskLevel::Moderate => Style::default().fg(Color::Yellow),
        RiskLevel::High | RiskLevel::Critical => Style::default().fg(Color::Red),
    }
}

fn syntax_name(valid: Option<bool>) -> &'static str {
    match valid {
        Some(true) => "valid syntax",
        Some(false) => "invalid syntax",
        None => "syntax unchecked",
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
    let cursor_byte = app
        .prompt
        .char_indices()
        .nth(app.cursor)
        .map_or(app.prompt.len(), |(index, _)| index);
    let prompt_width = u16::try_from(app.prompt[..cursor_byte].width()).unwrap_or(u16::MAX);
    area.x + 2 + prompt_width
}

#[cfg(test)]
mod tests {
    use insta::assert_snapshot;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::app::Candidate;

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
    fn loading_indicator_animates_without_changing_width() {
        let frames = (0..BrailleSpin::cycle_length())
            .map(loading_indicator_frame)
            .collect::<Vec<_>>();

        assert!(frames.windows(2).any(|frames| frames[0] != frames[1]));
        assert!(
            frames
                .iter()
                .all(|frame| frame.width() == frames[0].width())
        );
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
        assert!(output.contains("Enter to retry"));
        assert!(output.contains("> print the current directory"));
    }
}
