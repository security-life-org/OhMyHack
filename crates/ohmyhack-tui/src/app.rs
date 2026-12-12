//! Rendering for the interactive terminal.

use crate::{
    state::{AppState, UiRole},
    terminal::suggestions,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

pub fn render(frame: &mut Frame, state: &AppState) {
    render_chat(frame, state, "Offline preview", 0, None);
}

/// Pending tool-call approval shown as a modal overlay.
#[derive(Debug, Clone)]
pub struct ApprovalView {
    /// Correlation id from the agent event channel.
    pub id: crate::events::RunId,
    /// Tool requesting authorization.
    pub tool: String,
    /// Policy reason.
    pub reason: String,
    /// Serialized action target.
    pub target: String,
}

impl ApprovalView {
    /// One-line summary for the status bar.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "approval needed: {} — y allow once · n deny · Esc deny",
            self.tool
        )
    }
}

/// Renders the approval modal over the chat frame.
pub fn render_approval(frame: &mut Frame, view: &ApprovalView) {
    use ratatui::{
        layout::{Constraint, Direction, Layout},
        widgets::{Clear, Paragraph},
    };
    let area = frame.area();
    if area.width < 40 || area.height < 10 {
        frame.render_widget(Paragraph::new("Enlarge terminal to review approval"), area);
        return;
    }
    let width = (area.width.saturating_sub(8)).clamp(40, 76).max(40);
    let height = 11u16.min(area.height.saturating_sub(4));
    let centered = |total: u16, size: u16| total.saturating_sub(size) / 2;
    let modal = ratatui::layout::Rect::new(
        centered(area.width, width),
        centered(area.height, height),
        width,
        height,
    );
    frame.render_widget(Clear, modal);
    let [title, body, controls] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(modal);
    frame.render_widget(
        Paragraph::new(format!(" Approval: {} ", view.tool)).block(
            Block::new()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::LightRed)),
        ),
        title,
    );
    let mut text = format!("Reason: {}\nTarget: {}", view.reason, view.target);
    if text.len() > 600 {
        text.truncate(600);
        text.push('…');
    }
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(Block::new().borders(Borders::LEFT | Borders::RIGHT)),
        body,
    );
    frame.render_widget(
        Paragraph::new(" y: allow once · n/Esc: deny — nothing runs until you answer ").block(
            Block::new()
                .borders(Borders::ALL)
                .border_style(Style::default().add_modifier(Modifier::DIM)),
        ),
        controls,
    );
}

pub(crate) fn render_chat(
    frame: &mut Frame,
    state: &AppState,
    title: &str,
    choice: usize,
    activity: Option<&str>,
) {
    let area = frame.area();
    if area.height < 7 || area.width < 16 {
        frame.render_widget(Paragraph::new("Enlarge terminal"), area);
        return;
    }
    let accent = Style::default().fg(Color::LightRed);
    let muted = Style::default().add_modifier(Modifier::DIM);
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let menu = suggestions(state.input());
    let rows = (area.height - 7).min(menu.len() as u16);
    let [header, transcript, status, composer, palette, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Length(rows),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled(" ✦ ohmyhack", accent.patch(bold)),
                Span::raw(concat!("  v", env!("CARGO_PKG_VERSION"))),
            ]),
            Line::styled(format!("   {}", clean(title)), muted),
        ]),
        header,
    );
    if state.messages().is_empty() {
        frame.render_widget(empty_state(transcript, accent, muted), transcript);
    } else {
        let width = transcript.width.saturating_sub(3).max(1);
        let items = state.messages().iter().map(|message| {
            let (label, style) = match message.role {
                UiRole::User => ("❯ You", bold),
                UiRole::Assistant => ("✦ ohmyhack", accent.patch(bold)),
                UiRole::System => ("· System", muted),
                UiRole::Error => ("! Error", Style::default().fg(Color::LightRed).patch(bold)),
            };
            let text = clean(&message.text);
            let mut lines = vec![Line::styled(format!(" {label}"), style)];
            for raw in text.split('\n') {
                let chars: Vec<_> = raw.chars().collect();
                if chars.is_empty() {
                    lines.push(Line::default());
                }
                for part in chars.chunks(usize::from(width)) {
                    lines.push(Line::raw(format!("   {}", part.iter().collect::<String>())));
                }
            }
            lines.push(Line::default());
            ListItem::new(lines)
        });
        frame.render_stateful_widget(
            List::new(items),
            transcript,
            &mut ListState::default().with_selected(state.selected()),
        );
    }
    frame.render_widget(
        Paragraph::new(activity.unwrap_or(state.status())).style(if activity.is_some() {
            accent
        } else {
            muted
        }),
        status,
    );
    let width = usize::from(composer.width.saturating_sub(4));
    let tail: String = state
        .input()
        .chars()
        .rev()
        .take(width)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let input = if tail.is_empty() {
        Span::styled("Ask a question or type /", muted)
    } else {
        Span::raw(&tail)
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::styled(" ❯ ", accent), input]))
            .block(Block::new().borders(Borders::TOP).border_style(accent)),
        composer,
    );
    frame.set_cursor_position((composer.x + 3 + tail.chars().count() as u16, composer.y + 1));
    let offset = choice.saturating_sub(usize::from(rows).saturating_sub(1));
    let entries = menu
        .iter()
        .enumerate()
        .skip(offset)
        .take(rows.into())
        .map(|(i, (name, detail))| {
            let selected = i == choice;
            Line::styled(
                format!(" {} {name:<11} {detail}", if selected { "›" } else { " " }),
                if selected {
                    bold.add_modifier(Modifier::REVERSED)
                } else {
                    Style::default()
                },
            )
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(entries), palette);
    frame.render_widget(
        Paragraph::new(if menu.is_empty() {
            " ohmyhack by sudo3rs · / commands · ↑↓ scroll · Ctrl+C exit"
        } else {
            " ↑↓ navigate · Tab complete · Enter select/run · by sudo3rs"
        })
        .style(muted),
        footer,
    );
}

fn empty_state(area: ratatui::layout::Rect, accent: Style, muted: Style) -> Paragraph<'static> {
    let width = usize::from(area.width);
    let height = usize::from(area.height);
    let logo_width = crate::brand::logo_width();
    let mut lines = Vec::new();
    if width >= logo_width + 4 && height >= 10 {
        let indent = " ".repeat((width - logo_width) / 2);
        for line in crate::brand::LOGO.lines() {
            lines.push(Line::styled(format!("{indent}{line}"), accent));
        }
        let tagline = crate::brand::TAGLINE;
        let tagline_indent = " ".repeat(width.saturating_sub(tagline.chars().count()) / 2);
        lines.push(Line::styled(format!("{tagline_indent}{tagline}"), muted));
        lines.push(Line::default());
        let prompt = "What are we working on?";
        let prompt_indent = " ".repeat(width.saturating_sub(prompt.len()) / 2);
        lines.push(Line::raw(format!("{prompt_indent}{prompt}")));
        let hint = "Type / to browse commands.";
        let hint_indent = " ".repeat(width.saturating_sub(hint.len()) / 2);
        lines.push(Line::styled(format!("{hint_indent}{hint}"), muted));
    } else {
        lines.push(Line::default());
        lines.push(Line::raw("   What are we working on?"));
        lines.push(Line::styled("   Type / to browse commands.", muted));
    }
    Paragraph::new(lines).wrap(Wrap { trim: false })
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_control() || *ch == '\n')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn rendered(width: u16, height: u16, state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render_chat(frame, state, "fixture", 0, None))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn palette_and_activity_render_at_common_terminal_sizes() {
        for (width, height, expected) in
            [(80, 24, "/providers"), (30, 8, "/help"), (10, 4, "Enlarge")]
        {
            let mut state = AppState::new("Ready");
            state.set_input("/".into());
            let content = rendered(width, height, &state);
            assert!(content.contains(expected), "{content}");
        }
    }

    #[test]
    fn empty_chat_shows_the_signed_ascii_banner() {
        let mut state = AppState::new("Ready");
        state.clear_messages();
        let content = rendered(100, 30, &state);
        assert!(content.contains("sudo3rs"), "{content}");
        assert!(content.contains("What are we working on?"), "{content}");
        assert!(content.contains("___"), "{content}");
        let compact = rendered(30, 8, &state);
        assert!(compact.contains("What are we working on?"), "{compact}");
        assert!(!compact.contains("___"), "{compact}");
    }
}
