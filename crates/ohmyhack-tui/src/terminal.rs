//! Terminal lifecycle and event loop.

use crate::{
    app,
    state::{AppState, UiAction},
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use std::{
    future::Future,
    io,
    time::{Duration, Instant},
};
use tokio::task::JoinHandle;

pub(crate) const COMMANDS: &[(&str, &str)] = &[
    ("/help", "Show commands"),
    ("/plan", "Planner: /plan OBJECTIVE (offline if omitted)"),
    (
        "/pentest",
        "Pentest workflow: /pentest OBJECTIVE (offline if omitted)",
    ),
    (
        "/redteam",
        "Red-team workflow: /redteam OBJECTIVE (offline if omitted)",
    ),
    ("/tabletop", "Offline red-team tabletop checklist"),
    (
        "/exploit-dev",
        "Authorized lab PoC workflow: /exploit-dev [OBJECTIVE]",
    ),
    ("/triage", "Offline findings triage checklist"),
    (
        "/engagement",
        "Authorized scope and acceptance status: /engagement [show ID]",
    ),
    ("/models", "Choose a configured model"),
    ("/connect", "Choose a configured provider"),
    ("/model", "Set chat model: /model NAME"),
    ("/config", "Open custom provider setup wizard"),
    ("/config show", "Show effective configuration"),
    ("/config set", "Apply SECTION.KEY TOML_VALUE for this chat"),
    ("/config reload", "Reload configuration from disk"),
    ("/providers", "List providers, including custom gateways"),
    ("/provider", "Switch provider: /provider NAME"),
    ("/sessions", "Inspect saved sessions"),
    ("/files", "Find workspace paths: /files [QUERY]"),
    ("/attach", "Stage a path: /attach PATH"),
    ("/attachments", "List staged paths"),
    (
        "/detach",
        "Remove a staged path: /detach PATH (or omit PATH to clear)",
    ),
    ("/review", "Preview a defensive review: /review PROMPT"),
    ("/skill", "Show skill availability"),
    ("/clear", "Clear transcript"),
    ("/quit", "Exit chat"),
];

pub(crate) fn suggestions(input: &str) -> Vec<(&'static str, &'static str)> {
    if !input.starts_with('/') {
        return Vec::new();
    }
    COMMANDS
        .iter()
        .copied()
        .filter(|(name, _)| name.starts_with(input))
        .collect()
}

/// Runs the standalone, offline shell.
pub fn run() -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _guard = runtime.enter();
    run_with("Offline preview".into(), |_| async {
        Err("Start `ohmyhack chat` to connect a provider.".into())
    })
}

/// Runs an interactive terminal with a caller-supplied asynchronous backend.
pub fn run_with<F, Fut>(title: String, handler: F) -> io::Result<()>
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<String, String>> + Send + 'static,
{
    run_with_picker(title, |_| Vec::new(), handler)
}

/// Runs chat with a local catalog for the provider and model pickers.
pub fn run_with_picker<F, Fut>(
    title: String,
    catalog: impl Fn(bool) -> Vec<(String, String)>,
    handler: F,
) -> io::Result<()>
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<String, String>> + Send + 'static,
{
    run_with_review(title, catalog, move |input| {
        let response = handler(input);
        async move { response.await.map(ChatReply::Text) }
    })
}

/// A response is either display-only text or a preview with a deferred request.
pub enum ChatReply {
    Text(String),
    Local(String),
    Review {
        preview: String,
        send: Box<dyn FnOnce() -> SendReview + Send>,
    },
}

impl std::fmt::Debug for ChatReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Text(_) => "ChatReply::Text(..)",
            Self::Local(_) => "ChatReply::Local(..)",
            Self::Review { .. } => "ChatReply::Review(..)",
        })
    }
}

pub type SendReview = std::pin::Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;

/// Runs chat wired to a live agent backend.
///
/// `spawn` receives the submitted prompt plus a clone of the shared event
/// sender; the agent runtime streams [`AgentEvent`] values back while parking
/// tool approvals on [`ChannelApprovalGate`] until the operator answers `y`,
/// `n`, or Esc.
pub fn run_with_agent<F>(title: String, spawn: F) -> io::Result<()>
where
    F: Fn(String, tokio::sync::mpsc::UnboundedSender<crate::events::AgentEvent>)
        + Send
        + Sync
        + 'static,
{
    let hub = std::sync::Arc::new(crate::events::ApprovalHub::new());
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    run_agent_loop(title, hub, receiver, sender, spawn)
}

pub fn run_with_review<F, Fut>(
    title: String,
    catalog: impl Fn(bool) -> Vec<(String, String)>,
    handler: F,
) -> io::Result<()>
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<ChatReply, String>> + Send + 'static,
{
    let mut terminal = ratatui::try_init()?;
    let result = run_loop(&mut terminal, &title, catalog, handler);
    ratatui::restore();
    result
}

const SETUP_FIELDS: &[&str] = &[
    "Provider name (e.g. my_gateway)",
    "Base URL (e.g. https://gateway.example/v1)",
    "Model ID (exactly as listed by your server)",
    "API key environment variable name (not the key); Enter to skip",
];

#[derive(Default)]
struct ProviderSetup(Vec<String>);

impl ProviderSetup {
    fn prompt(&self) -> String {
        if self.0.len() == SETUP_FIELDS.len() {
            return format!(
                "Test {} at {}? Type yes + Enter · Esc cancel",
                self.0[0], self.0[1]
            );
        }
        format!(
            "Setup {}/4 · {} · Esc cancel",
            self.0.len() + 1,
            SETUP_FIELDS[self.0.len()]
        )
    }

    fn submit(&mut self, input: &str) -> Result<Option<String>, &'static str> {
        let input = input.trim();
        if self.0.len() == SETUP_FIELDS.len() {
            return if input.eq_ignore_ascii_case("yes") {
                Ok(Some(format!(
                    "/config custom {}",
                    self.0.join(" ").trim_end()
                )))
            } else {
                Err("Type yes to test the connection, or press Esc to cancel.")
            };
        }
        if (input.is_empty() && self.0.len() < 3) || input.chars().any(char::is_whitespace) {
            return Err("Enter one value without spaces.");
        }
        self.0.push(input.into());
        Ok(None)
    }
}

struct Picker {
    providers: bool,
    entries: Vec<(String, String)>,
    selected: usize,
}

impl Picker {
    fn render(&self, frame: &mut ratatui::Frame) {
        use ratatui::widgets::{Block, Borders, Clear, List, ListState};
        let area = frame.area();
        frame.render_widget(Clear, area);
        let title = if self.providers {
            " Providers "
        } else {
            " Models "
        };
        let list = List::new(self.entries.iter().map(|(label, _)| label.as_str()))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(title)
                    .title_bottom(" ↑/↓ select · Enter confirm · Esc back "),
            )
            .highlight_symbol("› ");
        frame.render_stateful_widget(
            list,
            area,
            &mut ListState::default().with_selected(Some(self.selected)),
        );
    }
}

type ReviewSender = Box<dyn FnOnce() -> SendReview + Send>;

struct Review {
    preview: String,
    send: ReviewSender,
    scroll: u16,
}

enum ReviewAction {
    Stay,
    Cancel,
    Approve,
}

impl Review {
    fn key(&mut self, key: event::KeyEvent) -> ReviewAction {
        use event::KeyModifiers;
        match (key.code, key.modifiers, key.kind) {
            (KeyCode::Char('y'), KeyModifiers::NONE, KeyEventKind::Press) => {
                return ReviewAction::Approve;
            }
            (KeyCode::Esc, _, _) => return ReviewAction::Cancel,
            (KeyCode::Up, _, _) => self.scroll = self.scroll.saturating_sub(1),
            (KeyCode::Down, _, _) => self.scroll = self.scroll.saturating_add(1),
            (KeyCode::PageUp, _, _) => self.scroll = self.scroll.saturating_sub(10),
            (KeyCode::PageDown, _, _) => self.scroll = self.scroll.saturating_add(10),
            (KeyCode::Home, _, _) => self.scroll = 0,
            _ => {}
        }
        ReviewAction::Stay
    }

    fn render(&mut self, frame: &mut ratatui::Frame) {
        use ratatui::{
            layout::{Constraint, Layout},
            widgets::{Block, Borders, Paragraph, Wrap},
        };
        if frame.area().width < 40 || frame.area().height < 8 {
            frame.render_widget(
                Paragraph::new("Enlarge terminal to review\nEsc: discard")
                    .wrap(Wrap { trim: false }),
                frame.area(),
            );
            return;
        }
        let [controls, body] =
            Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(frame.area());
        frame.render_widget(Paragraph::new("Review snapshot — not sent\ny: approve and send · Esc: discard\n↑/↓ or PgUp/PgDn: scroll"), controls);
        let preview = Paragraph::new(self.preview.as_str()).wrap(Wrap { trim: false });
        let max_scroll = preview
            .line_count(body.width.saturating_sub(2))
            .saturating_sub(usize::from(body.height.saturating_sub(2)));
        self.scroll = self
            .scroll
            .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
        frame.render_widget(
            preview
                .scroll((self.scroll, 0))
                .block(Block::new().borders(Borders::ALL)),
            body,
        );
    }
}

struct Pending(JoinHandle<Result<ChatReply, String>>, Instant);
impl Drop for Pending {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Event-driven chat loop: agent activity arrives on `events` while key input
/// drives submission and approval answers. Approvals block the runtime, so the
/// TUI must answer every [`AgentEvent::ApprovalNeeded`] with `y`, `n`, or Esc.
fn run_agent_loop<F>(
    title: String,
    hub: std::sync::Arc<crate::events::ApprovalHub>,
    mut events: tokio::sync::mpsc::UnboundedReceiver<crate::events::AgentEvent>,
    sender: tokio::sync::mpsc::UnboundedSender<crate::events::AgentEvent>,
    spawn: F,
) -> io::Result<()>
where
    F: Fn(String, tokio::sync::mpsc::UnboundedSender<crate::events::AgentEvent>)
        + Send
        + Sync
        + 'static,
{
    use crate::events::{AgentEvent, ApprovalAnswer};
    let mut terminal = ratatui::try_init()?;
    let result = (|| -> io::Result<()> {
        let mut state = AppState::new("Ready");
        state.clear_messages();
        let mut approval: Option<crate::app::ApprovalView> = None;
        let mut busy_run: Option<crate::events::RunId> = None;
        let mut choice = 0usize;
        let mut next_run: crate::events::RunId = 0;
        loop {
            // Drain every pending agent event before rendering.
            while let Ok(event) = events.try_recv() {
                match event {
                    AgentEvent::Status { text, .. } => state.set_status(text),
                    AgentEvent::AssistantText { text, .. } => state.push_assistant(text),
                    AgentEvent::ToolStarted { tool, summary, .. } => {
                        state.push_system(format!("◌ {tool} — {summary}"));
                        state.set_status(format!("running {tool}…"));
                    }
                    AgentEvent::ToolFinished {
                        tool,
                        success,
                        duration_ms,
                        ..
                    } => {
                        let mark = if success { "✓" } else { "✗" };
                        state.push_system(format!("{mark} {tool} ({duration_ms} ms)"));
                        state.set_status("Ready");
                    }
                    AgentEvent::Completed { text, .. } => {
                        if !text.trim().is_empty() {
                            state.push_assistant(text);
                        }
                        state.set_status("Ready");
                        busy_run = None;
                    }
                    AgentEvent::Failed { message, .. } => {
                        state.push_error(message);
                        state.set_status("Ready");
                        busy_run = None;
                    }
                    AgentEvent::ApprovalNeeded {
                        id,
                        tool,
                        reason,
                        target,
                        ..
                    } => {
                        state.set_status(format!("approval needed: {tool}"));
                        approval = Some(crate::app::ApprovalView {
                            id,
                            tool: tool.clone(),
                            reason: reason.clone(),
                            target: target.clone(),
                        });
                        state.push_system(format!(
                            "approval requested: {tool}\nreason: {reason}\ntarget: {target}"
                        ));
                    }
                    AgentEvent::ApprovalResolved { approved, .. } => {
                        state.push_system(if approved {
                            String::from("approved: allow once")
                        } else {
                            String::from("denied by operator")
                        });
                    }
                }
            }
            terminal.draw(|frame| {
                app::render_chat(frame, &state, &title, choice, None);
                if let Some(view) = &approval {
                    app::render_approval(frame, view);
                }
            })?;
            if !event::poll(Duration::from_millis(80))? {
                continue;
            }
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            // Approval modal captures all keys until answered.
            if let Some(view) = approval.take() {
                let ctrl = key.modifiers.contains(event::KeyModifiers::CONTROL);
                if key.code == KeyCode::Char('c') && ctrl {
                    break;
                }
                match key.code {
                    KeyCode::Char('y') if !ctrl => {
                        hub.resolve(view.id, ApprovalAnswer::AllowOnce);
                        state.push_system(format!("{}: allowed once", view.tool));
                    }
                    KeyCode::Char('n') | KeyCode::Esc => {
                        hub.resolve(view.id, ApprovalAnswer::Deny);
                        state.push_system(format!("{}: denied", view.tool));
                        state.set_status("Ready");
                    }
                    _ => {
                        approval = Some(view);
                    }
                }
                continue;
            }
            if key.code == KeyCode::Esc {
                if state.input().starts_with('/') {
                    state.set_input(String::new());
                    choice = 0;
                } else {
                    break;
                }
                continue;
            }
            let menu = suggestions(state.input());
            if !menu.is_empty() {
                match key.code {
                    KeyCode::Up => {
                        choice = (choice + menu.len() - 1) % menu.len();
                        continue;
                    }
                    KeyCode::Down => {
                        choice = (choice + 1) % menu.len();
                        continue;
                    }
                    KeyCode::Tab | KeyCode::Enter
                        if key.code == KeyCode::Tab
                            || !menu.iter().any(|(name, _)| *name == state.input()) =>
                    {
                        state.set_input(menu[choice % menu.len()].0.into());
                        choice = 0;
                        continue;
                    }
                    _ => {}
                }
            }
            match state.handle_key(key) {
                UiAction::Quit => break,
                UiAction::Submit(text) => match text.as_str() {
                    "/quit" => break,
                    "/clear" => {
                        state.clear_messages();
                        state.set_status("Transcript cleared");
                    }
                    "/help" => state.push_system(
                        COMMANDS
                            .iter()
                            .map(|(name, detail)| format!("{name:<11} {detail}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    _ if busy_run.is_some() => {
                        state.push_error("an agent run is already active");
                    }
                    _ => {
                        next_run = next_run.saturating_add(1);
                        busy_run = Some(next_run);
                        spawn(text, sender.clone());
                        state.set_status("agent running…");
                    }
                },
                UiAction::None => {}
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

fn run_loop<F, Fut>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    catalog: impl Fn(bool) -> Vec<(String, String)>,
    handler: F,
) -> io::Result<()>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<ChatReply, String>> + Send + 'static,
{
    let mut review: Option<Review> = None;
    let mut state = AppState::new("Ready");
    state.clear_messages();
    let mut pending: Option<Pending> = None;
    let mut choice = 0usize;
    let mut setup: Option<ProviderSetup> = None;
    let mut picker: Option<Picker> = None;
    let motion = std::env::var_os("OHMYHACK_REDUCED_MOTION").is_none();
    loop {
        if pending.as_ref().is_some_and(|job| job.0.is_finished())
            && let Some(mut job) = pending.take()
        {
            match tokio::runtime::Handle::current().block_on(&mut job.0) {
                Ok(Ok(ChatReply::Text(text))) => state.push_assistant(text),
                Ok(Ok(ChatReply::Local(text))) => state.push_system(text),
                Ok(Ok(ChatReply::Review { preview, send })) => {
                    review = Some(Review {
                        preview,
                        send,
                        scroll: 0,
                    });
                }
                Ok(Err(error)) => state.push_error(error),
                Err(_) => state.push_error("Request task failed"),
            }
            state.set_status("Ready");
        }
        let activity = pending.as_ref().map(|job| {
            let ms = job.1.elapsed().as_millis();
            let frames = ['✦', '✧', '✶', '✳', '✻'];
            let glyph = if motion {
                frames[(ms / 110 % frames.len() as u128) as usize]
            } else {
                '·'
            };
            format!("{glyph} Working… {}s  ·  Esc cancel", ms / 1000)
        });
        terminal.draw(|frame| {
            if let Some(snapshot) = review.as_mut() {
                snapshot.render(frame);
            } else if let Some(menu) = &picker {
                menu.render(frame);
            } else {
                app::render_chat(frame, &state, title, choice, activity.as_deref());
            }
        })?;
        if !event::poll(Duration::from_millis(if pending.is_some() {
            80
        } else {
            500
        }))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if let Some(snapshot) = review.as_mut() {
            if key.code == KeyCode::Char('c')
                && key.modifiers.contains(event::KeyModifiers::CONTROL)
            {
                break;
            }
            match snapshot.key(key) {
                ReviewAction::Stay => {}
                ReviewAction::Cancel => {
                    review = None;
                    state.set_status("Snapshot discarded; nothing sent");
                }
                ReviewAction::Approve
                    if terminal.size()?.width < 40 || terminal.size()?.height < 8 => {}
                ReviewAction::Approve => {
                    let snapshot = review.take().expect("active review");
                    pending = Some(Pending(
                        tokio::spawn(async move { (snapshot.send)().await.map(ChatReply::Text) }),
                        Instant::now(),
                    ));
                }
            }
            continue;
        }
        if let Some(menu) = picker.as_mut() {
            match key.code {
                KeyCode::Up => menu.selected = menu.selected.saturating_sub(1),
                KeyCode::Down => menu.selected = (menu.selected + 1).min(menu.entries.len() - 1),
                KeyCode::Esc => picker = None,
                KeyCode::Enter => {
                    let command = menu.entries[menu.selected].1.clone();
                    picker = None;
                    pending = Some(Pending(tokio::spawn(handler(command)), Instant::now()));
                }
                _ if state.handle_key(key) == UiAction::Quit => break,
                _ => state.set_input(String::new()),
            }
            continue;
        }
        if let Some(wizard) = setup.as_mut() {
            match key.code {
                KeyCode::Esc => {
                    setup = None;
                    state.set_input(String::new());
                    state.set_status("Provider setup cancelled");
                }
                KeyCode::BackTab => {
                    if let Some(previous) = wizard.0.pop() {
                        state.set_input(previous);
                        state.set_status(wizard.prompt());
                    }
                }
                KeyCode::Enter => match wizard.submit(state.input()) {
                    Ok(Some(command)) => {
                        setup = None;
                        state.set_input(String::new());
                        pending = Some(Pending(tokio::spawn(handler(command)), Instant::now()));
                    }
                    Ok(None) => {
                        state.set_input(String::new());
                        state.set_status(wizard.prompt());
                    }
                    Err(error) => state.push_error(error),
                },
                _ => {
                    if state.handle_key(key) == UiAction::Quit {
                        break;
                    }
                }
            }
            continue;
        }
        if key.code == KeyCode::Esc {
            if pending.take().is_some() {
                state.set_status("Request cancelled");
            } else if state.input().starts_with('/') {
                state.set_input(String::new());
                choice = 0;
            } else {
                break;
            }
            continue;
        }
        let menu = suggestions(state.input());
        if !menu.is_empty() {
            match key.code {
                KeyCode::Up => {
                    choice = (choice + menu.len() - 1) % menu.len();
                    continue;
                }
                KeyCode::Down => {
                    choice = (choice + 1) % menu.len();
                    continue;
                }
                KeyCode::Tab | KeyCode::Enter
                    if key.code == KeyCode::Tab
                        || !menu.iter().any(|(name, _)| *name == state.input()) =>
                {
                    state.set_input(menu[choice % menu.len()].0.into());
                    choice = 0;
                    continue;
                }
                _ => {}
            }
        }
        if key.code == KeyCode::Enter && pending.is_some() {
            continue;
        }
        let before = state.input().len();
        match state.handle_key(key) {
            UiAction::Quit => break,
            UiAction::Submit(text) => match text.as_str() {
                "/quit" => break,
                "/connect" | "/models" => {
                    let providers = text == "/connect";
                    let entries = catalog(providers);
                    if entries.is_empty() {
                        state.push_system(
                            "No available entries. Use /config to set up a custom provider.",
                        );
                    } else {
                        picker = Some(Picker {
                            providers,
                            entries,
                            selected: 0,
                        });
                    }
                }
                "/config" => {
                    let wizard = ProviderSetup::default();
                    state.set_status(wizard.prompt());
                    setup = Some(wizard);
                }
                "/clear" => {
                    state.clear_messages();
                    state.set_status("Transcript cleared");
                }
                "/help" => state.push_system(
                    COMMANDS
                        .iter()
                        .map(|(name, detail)| format!("{name:<11} {detail}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                _ => pending = Some(Pending(tokio::spawn(handler(text)), Instant::now())),
            },
            UiAction::None => {}
        }
        if state.input().len() != before {
            choice = 0;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_setup_requires_confirmation_and_allows_no_auth() {
        let mut setup = ProviderSetup::default();
        assert!(setup.submit("").is_err());
        for input in ["gateway", "https://example.com/v1", "model", ""] {
            assert_eq!(setup.submit(input), Ok(None));
        }
        assert!(setup.submit("no").is_err());
        assert_eq!(
            setup.submit("yes"),
            Ok(Some(
                "/config custom gateway https://example.com/v1 model".into()
            ))
        );
    }

    #[test]
    fn review_ignores_enter_and_repeat_and_requires_explicit_approval() {
        use event::{KeyEvent, KeyModifiers};
        let mut review = Review {
            preview: "fixture".into(),
            send: Box::new(|| panic!("key handler must not send")),
            scroll: 0,
        };
        for key in [
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
            KeyEvent::new_with_kind(KeyCode::Char('y'), KeyModifiers::NONE, KeyEventKind::Repeat),
        ] {
            assert!(matches!(review.key(key), ReviewAction::Stay));
        }
        assert!(matches!(
            review.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            ReviewAction::Cancel
        ));
        assert!(matches!(
            review.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
            ReviewAction::Approve
        ));
    }

    #[test]
    fn slash_palette_filters_without_matching_regular_prompts() {
        assert_eq!(suggestions("/").len(), COMMANDS.len());
        assert_eq!(suggestions("/mod")[0].0, "/models");
        assert!(suggestions("hello").is_empty());
    }
}
