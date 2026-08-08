use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Phase, RiskLevel};

const NORMAL_MIN_WIDTH: u16 = 72;
const SHORT_MAX_HEIGHT: u16 = 7;

pub fn render(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    if area.height <= SHORT_MAX_HEIGHT {
        render_short(frame, app, area);
    } else if area.width < NORMAL_MIN_WIDTH {
        render_narrow(frame, app, area);
    } else {
        render_split(frame, app, area);
    }
    if app.phase == Phase::ConfirmRisk {
        render_confirmation(frame, app, area);
    }
}

fn render_split(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(2)]).split(area);
    let panes =
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).split(rows[0]);
    render_candidates(frame, app, panes[0]);
    render_preview(frame, app, panes[1], true);
    render_prompt(frame, app, rows[1]);
}

fn render_narrow(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(2)]).split(area);
    if app.preview_visible && !app.candidates.is_empty() {
        let content = Layout::vertical([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(rows[0]);
        render_candidates(frame, app, content[0]);
        render_preview(frame, app, content[1], false);
    } else {
        render_candidates(frame, app, rows[0]);
    }
    render_prompt(frame, app, rows[1]);
}

fn render_short(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(2)]).split(area);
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
        ]))
        .wrap(Wrap { trim: false }),
        rows[0],
    );
    render_prompt(frame, app, rows[1]);
}

fn render_candidates(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let items = if app.candidates.is_empty() {
        vec![ListItem::new(state_message(app))]
    } else {
        app.candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| {
                let marker = if index == app.selected { "> " } else { "  " };
                let style = if index == app.selected {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(marker, style),
                    Span::styled(candidate.command.clone(), style),
                ]))
            })
            .collect()
    };
    frame.render_widget(List::new(items), area);
}

fn render_preview(frame: &mut Frame<'_>, app: &App, area: Rect, bordered: bool) {
    let mut lines = Vec::new();
    if let Some(candidate) = app.selected_candidate() {
        lines.push(Line::from(candidate.explanation.clone()));
        lines.push(Line::from(""));
        lines.push(Line::from(format!(
            "syntax: {}",
            match candidate.syntax_valid {
                Some(true) => "valid",
                Some(false) => "invalid",
                None => "unchecked",
            }
        )));
        lines.push(Line::from(vec![
            Span::raw("risk: "),
            Span::styled(risk_name(candidate.risk), risk_style(candidate.risk)),
        ]));
        for assumption in &candidate.assumptions {
            lines.push(Line::from(format!("assumes: {assumption}")));
        }
        for reason in &candidate.risk_reasons {
            lines.push(Line::from(format!("risk: {reason}")));
        }
    }
    let block = bordered.then(|| Block::default().borders(Borders::LEFT).title(" preview "));
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(
        match block {
            Some(block) => paragraph.block(block),
            None => paragraph,
        },
        area,
    );
}

fn render_prompt(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let count = if app.candidates.is_empty() {
        String::new()
    } else {
        format!("{}/{}  ", app.selected + 1, app.candidates.len())
    };
    let prefix = match app.phase {
        Phase::Generating => "* ",
        Phase::Error => "! ",
        _ => "> ",
    };
    let line = Line::from(vec![
        Span::styled(count, Style::default().fg(Color::DarkGray)),
        Span::styled(
            prefix,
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

#[must_use]
pub fn prompt_cursor_x(app: &App, area: Rect) -> u16 {
    let count_width = if app.candidates.is_empty() {
        0
    } else {
        u16::try_from(format!("{}/{}  ", app.selected + 1, app.candidates.len()).width())
            .unwrap_or(u16::MAX)
    };
    let cursor_byte = app
        .prompt
        .char_indices()
        .nth(app.cursor)
        .map_or(app.prompt.len(), |(index, _)| index);
    let prompt_width = u16::try_from(app.prompt[..cursor_byte].width()).unwrap_or(u16::MAX);
    area.x + count_width + 2 + prompt_width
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
        assert_snapshot!(draw(&populated_app(90, 12), 90, 12));
    }

    #[test]
    fn narrow_layout_snapshot() {
        assert_snapshot!(draw(&populated_app(48, 12), 48, 12));
    }

    #[test]
    fn short_layout_keeps_selected_command_visible() {
        let output = draw(&populated_app(48, 5), 48, 5);
        assert!(output.contains("find . -type f"));
        assert_snapshot!(output);
    }
}
