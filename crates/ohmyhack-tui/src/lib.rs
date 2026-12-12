//! Terminal UI shell.
//!
//! Phase 0 ships a working terminal shell: message list, input line, status
//! bar, keyboard handling. It is explicitly **not** connected to the agent
//! runtime; submitted messages are captured locally and never sent to a model.
//! Phase 1 replaces the local echo with the agent event loop.

pub mod app;
pub mod brand;
pub mod events;
pub mod state;
pub mod terminal;

pub use events::{AgentEvent, ApprovalAnswer, ApprovalHub, ChannelApprovalGate, RunId};
pub use state::{AppState, UiAction, UiMessage, UiRole};
pub use terminal::{run, run_with, run_with_agent, run_with_picker};
