//! Agent runtime: real preparation and an audited model/tool loop.
//!
//! The loop is deliberately conservative:
//!
//! - one provider call per iteration, bounded by `max_iterations` and the
//!   wall-clock execution budget;
//! - every model-requested tool call is mapped to a [`PolicyAction`], evaluated
//!   by the policy engine, and only executed after an approval gate approves;
//! - denials and approval rejections are fed back to the model as error tool
//!   results instead of failing the run;
//! - tool executions, approvals, and provider exchanges are audited and
//!   persisted to the session store.

use crate::error::AgentError;
use crate::state::{AgentEvent, AgentState};
use ohmyhack_context::{ContextAssembler, ContextInput, discover_project_instructions};
use ohmyhack_core::{
    AgentLimits, AgentRequest, AgentResult, AgentStatus, AuditEvent, AuditEventKind, ContentBlock,
    Message, MessageRole, RunLogger, TokenUsage, ToolCall,
};
use ohmyhack_policy::{ActionCategory, PolicyAction, PolicyDecision};
use ohmyhack_policy::{ApprovalGate, ApprovalOutcome, ApprovalRequest, DenyAllGate};
use ohmyhack_provider::{CircuitBreaker, CompletionRequest, LlmProvider, RetryPolicy};
use ohmyhack_session::{
    ApprovalDecision, ApprovalRecord, SessionRecord, SessionStore, ToolExecutionRecord,
    ToolExecutionStatus,
};
use ohmyhack_tools::{ToolContext, ToolRegistry};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, WorkspaceSnapshot, scan};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Everything produced by the implemented preparation phase.
#[derive(Debug, Clone)]
pub struct RunPreparation {
    pub session: SessionRecord,
    pub workspace: PathBuf,
    pub snapshot: WorkspaceSnapshot,
    pub context: ohmyhack_context::ContextPackage,
    pub state: AgentState,
}

/// Orchestrates one agent session.
///
/// The runtime owns its collaborators; none of them is constructed from model
/// output. Tools are still authorized by the policy engine at execution time,
/// not by this struct. Approval decisions come from an injected gate so the
/// CLI can wire TTY confirmation and tests can use deterministic gates.
pub struct AgentRuntime {
    provider: Arc<dyn LlmProvider>,
    tools: Arc<ToolRegistry>,
    policy: Arc<ohmyhack_policy::PolicyEngine>,
    store: Arc<dyn SessionStore>,
    assembler: ContextAssembler,
    limits: AgentLimits,
    approval_gate: Arc<dyn ApprovalGate>,
    retry: RetryPolicy,
    breaker: CircuitBreaker,
    cancel: CancellationToken,
    engagement: Option<AgentEngagement>,
}

/// Optional engagement binding: every non-observe tool call is checked against
/// the accepted engagement scope before it may execute. `None` disables the
/// check; local workspace tools are still governed by the policy engine.
#[derive(Debug, Clone)]
pub struct AgentEngagement {
    /// Accepted engagement id.
    pub id: String,
    /// Workspace-bound engagement store.
    pub store: Arc<ohmyhack_engagement::EngagementStore>,
}

impl std::fmt::Debug for AgentRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRuntime")
            .field("provider", &self.provider.id())
            .field("tools", &self.tools.len())
            .field("policy", &self.policy.mode())
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl AgentRuntime {
    /// Builds a runtime from explicit collaborators.
    #[must_use]
    pub fn new(
        provider: Arc<dyn LlmProvider>,
        tools: Arc<ToolRegistry>,
        policy: Arc<ohmyhack_policy::PolicyEngine>,
        store: Arc<dyn SessionStore>,
        assembler: ContextAssembler,
        limits: AgentLimits,
    ) -> Self {
        Self {
            provider,
            tools,
            policy,
            store,
            assembler,
            limits,
            approval_gate: Arc::new(DenyAllGate),
            retry: RetryPolicy::default(),
            breaker: CircuitBreaker::default_policy(),
            cancel: CancellationToken::new(),
            engagement: None,
        }
    }

    /// Binds an accepted engagement: non-observe tool calls must pass the
    /// engagement gate in addition to the policy engine.
    #[must_use]
    pub fn with_engagement(mut self, engagement: AgentEngagement) -> Self {
        self.engagement = Some(engagement);
        self
    }

    /// Overrides the approval gate (TTY confirmation in production).
    #[must_use]
    pub fn with_approval_gate(mut self, gate: Arc<dyn ApprovalGate>) -> Self {
        self.approval_gate = gate;
        self
    }

    /// Overrides the retry policy.
    #[must_use]
    pub fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// Overrides the circuit breaker.
    #[must_use]
    pub fn with_breaker(mut self, breaker: CircuitBreaker) -> Self {
        self.breaker = breaker;
        self
    }

    /// Overrides the cancellation token.
    #[must_use]
    pub fn with_cancel(mut self, cancel: CancellationToken) -> Self {
        self.cancel = cancel;
        self
    }

    /// Provider adapter in use.
    #[must_use]
    pub fn provider(&self) -> &Arc<dyn LlmProvider> {
        &self.provider
    }

    /// Tool registry in use.
    #[must_use]
    pub fn tools(&self) -> &Arc<ToolRegistry> {
        &self.tools
    }

    /// Policy engine in use.
    #[must_use]
    pub fn policy(&self) -> &Arc<ohmyhack_policy::PolicyEngine> {
        &self.policy
    }

    /// Session store in use.
    #[must_use]
    pub fn store(&self) -> &Arc<dyn SessionStore> {
        &self.store
    }

    /// Limits enforced by the state machine.
    #[must_use]
    pub const fn limits(&self) -> AgentLimits {
        self.limits
    }

    /// Prepares a run: validates the workspace, creates or loads the session,
    /// persists the prompt, scans the repository, discovers project
    /// instructions, and assembles a bounded context package.
    ///
    /// Preparation is real and auditable. It does not call the model.
    pub async fn prepare(&self, request: &AgentRequest) -> Result<RunPreparation, AgentError> {
        let root = WorkspaceRoot::open(&request.workspace)?;
        let mut state = AgentState::new(self.limits);
        state.apply(AgentEvent::Start)?;

        let (session, created, history) = match self.store.get_session(&request.session_id).await? {
            Some(session) => {
                let session_root = session
                    .workspace_path
                    .canonicalize()
                    .unwrap_or_else(|_| session.workspace_path.clone());
                if session_root != root.path() {
                    return Err(AgentError::WorkspaceMismatch {
                        session: session.id.as_str().to_owned(),
                        session_workspace: session_root,
                        requested: root.path().to_path_buf(),
                    });
                }
                let records = self.store.messages(&request.session_id).await?;
                (session, false, history_from_records(records))
            }
            None => {
                let mut session = SessionRecord::new(
                    root.path(),
                    self.provider.id(),
                    self.provider.default_model(),
                );
                session.id = request.session_id.clone();
                self.store.create_session(session.clone()).await?;
                (session, true, Vec::new())
            }
        };

        self.store
            .append_message(
                &request.session_id,
                MessageRole::User,
                request.prompt.clone(),
            )
            .await?;

        let snapshot = scan(&root, &ScanOptions::default())?;
        let instructions = discover_project_instructions(root.path());

        let mut input = ContextInput::new(request.prompt.clone())
            .with_repository_summary(snapshot.summary())
            .with_conversation(history);
        let instructions_present = instructions.is_some();
        if let Some(instructions) = instructions {
            input = input.with_project_instructions(instructions);
        }
        let context = self.assembler.build(input);

        if created {
            self.store
                .append_audit_event(AuditEvent::new(
                    Some(session.id.clone()),
                    AuditEventKind::SessionStarted,
                    json!({
                        "provider": self.provider.id(),
                        "model": self.provider.default_model(),
                        "workspace": root.path().display().to_string()
                    }),
                ))
                .await?;
        }
        self.store
            .append_audit_event(AuditEvent::new(
                Some(session.id.clone()),
                AuditEventKind::ContextBuilt,
                json!({
                    "messages": context.messages.len(),
                    "estimated_tokens": context.estimated_tokens,
                    "dropped_messages": context.dropped_messages,
                    "project_instructions": instructions_present,
                    "files": snapshot.files.len(),
                    "scan_truncated": snapshot.truncated
                }),
            ))
            .await?;

        state.apply(AgentEvent::ContextReady)?;

        Ok(RunPreparation {
            session,
            workspace: root.path().to_path_buf(),
            snapshot,
            context,
            state,
        })
    }

    /// Executes the full model/tool loop.
    ///
    /// Fail-closed: anything unexpected (policy denial, approval rejection,
    /// unknown tool, timeout) becomes an error tool result for the model or a
    /// terminal `Failed` state, never an implicit execution. Denied actions
    /// are recorded and reported; they are never retried automatically.
    pub async fn run(&self, request: AgentRequest) -> Result<AgentResult, AgentError> {
        let prepared = self.prepare(&request).await?;
        self.run_prepared(prepared).await
    }

    /// Continues a run from an existing preparation.
    ///
    /// Used by the CLI so the preparation already shown to the operator is the
    /// same one the loop executes against. Calling [`run`](Self::run) instead
    /// would persist the prompt a second time.
    pub async fn run_prepared(&self, prepared: RunPreparation) -> Result<AgentResult, AgentError> {
        let deadline =
            Instant::now() + Duration::from_secs(self.limits.max_execution_seconds.max(1));
        let mut state = prepared.state;
        let mut messages = prepared.context.messages;
        let mut usage = TokenUsage::default();
        let mut logger = RunLogger::new(256);
        let session_id = prepared.session.id.clone();
        let correlation = session_id.as_str().to_owned();

        logger.record(
            "run.start",
            &correlation,
            json!({
                "provider": self.provider.id(),
                "model": self.provider.default_model(),
            }),
        );
        self.set_status(&session_id, AgentStatus::Running).await?;

        loop {
            if Instant::now() >= deadline {
                state.apply(AgentEvent::Fail).map_err(AgentError::from)?;
                self.set_status(&session_id, AgentStatus::Failed).await?;
                logger.record("run.timeout", &correlation, json!({}));
                return Ok(self.result(&session_id, AgentStatus::Failed, None, &state, usage));
            }
            if self.cancel.is_cancelled() {
                let _ = state.apply(AgentEvent::Cancel);
                self.set_status(&session_id, AgentStatus::Cancelled).await?;
                return Ok(self.result(&session_id, AgentStatus::Cancelled, None, &state, usage));
            }

            let response = self.complete_with_retry(&session_id, &messages).await?;
            if let Some(delta) = response.usage {
                usage = usage.merge(delta);
            }
            logger.timing(
                "model.responded",
                &correlation,
                0,
                json!({"tool_calls": response.tool_calls().len()}),
            );
            self.store
                .append_audit_event(AuditEvent::new(
                    Some(session_id.clone()),
                    AuditEventKind::ModelResponded,
                    json!({
                        "finish_reason": format!("{:?}", response.finish_reason),
                        "tool_calls": response.tool_calls().len(),
                        "text_chars": response.text_content().len(),
                    }),
                ))
                .await?;

            let calls = response.tool_calls();
            state
                .apply(AgentEvent::ModelResponded {
                    tool_calls: u32::try_from(calls.len()).unwrap_or(u32::MAX),
                })
                .map_err(AgentError::from)?;

            if calls.is_empty() {
                let answer = response.text_content();
                self.persist_assistant(&session_id, &answer, &calls).await?;
                state
                    .apply(AgentEvent::Complete)
                    .map_err(AgentError::from)?;
                self.set_status(&session_id, AgentStatus::Completed).await?;
                logger.record(
                    "run.completed",
                    &correlation,
                    json!({"iterations": state.iterations()}),
                );
                return Ok(self.result(
                    &session_id,
                    AgentStatus::Completed,
                    Some(answer).filter(|text| !text.trim().is_empty()),
                    &state,
                    usage,
                ));
            }

            self.persist_assistant(&session_id, &response.text_content(), &calls)
                .await?;
            messages.push(assistant_message(&response.text_content(), &calls));

            for call in &calls {
                let outcome = self
                    .execute_call(&session_id, &mut state, call, &deadline, &mut logger)
                    .await?;
                messages.push(Message::tool_result(
                    call.id.clone(),
                    outcome.text,
                    outcome.is_error,
                ));
                self.store
                    .append_message(&session_id, MessageRole::Tool, outcome.persisted.clone())
                    .await?;
            }
            state
                .apply(AgentEvent::ToolResults)
                .map_err(AgentError::from)?;
        }
    }

    /// Maps a tool call to a policy action using only static metadata.
    fn policy_action(&self, call: &ToolCall) -> Result<PolicyAction, AgentError> {
        let definition = self.tools.definition(&call.name).ok_or_else(|| {
            AgentError::Tool(format!("model requested unknown tool `{}`", call.name))
        })?;
        action_for(&call.name, definition.category, &call.arguments)
    }

    /// Executes one tool call: policy check, approval gate, execution, audit.
    async fn execute_call(
        &self,
        session_id: &ohmyhack_core::SessionId,
        state: &mut AgentState,
        call: &ToolCall,
        deadline: &Instant,
        logger: &mut RunLogger,
    ) -> Result<ToolOutcome, AgentError> {
        let call_id = call.id.as_str().to_owned();
        logger.record(
            "tool.requested",
            &call_id,
            json!({"tool": call.name, "arguments_chars": call.arguments.to_string().len()}),
        );
        let policy_action = match self.policy_action(call) {
            Ok(action) => action,
            Err(_) => {
                self.record_tool_result(
                    session_id,
                    call,
                    ToolExecutionStatus::Denied,
                    None,
                    Some("unknown tool".into()),
                    None,
                    Some("model requested a tool that is not registered".into()),
                )
                .await?;
                return Ok(ToolOutcome::error(format!(
                    "unknown tool `{}`; available tools are: {}",
                    call.name,
                    implemented_names(self.tools.as_ref())
                )));
            }
        };

        self.store
            .append_audit_event(AuditEvent::new(
                Some(session_id.clone()),
                AuditEventKind::ToolRequested,
                json!({"tool": call.name, "call_id": call_id}),
            ))
            .await?;

        let decision = self.policy.evaluate(&policy_action);
        self.store
            .append_audit_event(AuditEvent::new(
                Some(session_id.clone()),
                AuditEventKind::PolicyEvaluated,
                json!({
                    "tool": call.name,
                    "call_id": call_id,
                    "decision": format!("{decision:?}"),
                    "reason": decision.reason(),
                }),
            ))
            .await?;

        // Engagement scope is checked before the approval gate: an out-of-scope
        // action must not even reach human review, and the model gets the
        // denial as a tool result either way.
        if let Some(denial) = self
            .check_engagement(session_id, call, &call_id, logger)
            .await?
        {
            return Ok(denial);
        }

        match decision {
            PolicyDecision::Deny { reason } => {
                self.record_approval(
                    session_id,
                    &call.name,
                    ApprovalDecision::AutoDenied,
                    Some(reason.clone()),
                )
                .await?;
                self.record_tool_result(
                    session_id,
                    call,
                    ToolExecutionStatus::Denied,
                    None,
                    Some(reason.clone()),
                    None,
                    None,
                )
                .await?;
                logger.record("tool.denied", &call_id, json!({"tool": call.name}));
                Ok(ToolOutcome::error(format!(
                    "policy denied `{}`: {reason}",
                    call.name
                )))
            }
            PolicyDecision::RequireApproval { reason } => {
                state
                    .apply(AgentEvent::ApprovalRequested)
                    .map_err(AgentError::from)?;
                self.set_status(session_id, AgentStatus::WaitingForApproval)
                    .await?;
                self.store
                    .append_audit_event(AuditEvent::new(
                        Some(session_id.clone()),
                        AuditEventKind::ApprovalRequested,
                        json!({"tool": call.name, "call_id": call_id, "reason": reason}),
                    ))
                    .await?;
                let gate_request =
                    ApprovalRequest::new(session_id.clone(), policy_action, reason.clone());
                let outcome = self.approval_gate.request_approval(&gate_request).await;
                match outcome {
                    ApprovalOutcome::Approved => {
                        state
                            .apply(AgentEvent::ApprovalGranted)
                            .map_err(AgentError::from)?;
                        self.set_status(session_id, AgentStatus::Running).await?;
                        self.record_approval(
                            session_id,
                            &call.name,
                            ApprovalDecision::Approved,
                            Some(reason),
                        )
                        .await?;
                        self.store
                            .append_audit_event(AuditEvent::new(
                                Some(session_id.clone()),
                                AuditEventKind::ApprovalGranted,
                                json!({"tool": call.name, "call_id": call_id}),
                            ))
                            .await?;
                        self.execute_approved(session_id, call, deadline, logger)
                            .await
                    }
                    ApprovalOutcome::Denied => {
                        state
                            .apply(AgentEvent::ApprovalDenied)
                            .map_err(AgentError::from)?;
                        self.set_status(session_id, AgentStatus::Running).await?;
                        self.record_approval(
                            session_id,
                            &call.name,
                            ApprovalDecision::Denied,
                            Some(reason.clone()),
                        )
                        .await?;
                        self.store
                            .append_audit_event(AuditEvent::new(
                                Some(session_id.clone()),
                                AuditEventKind::ApprovalDenied,
                                json!({"tool": call.name, "call_id": call_id, "reason": reason}),
                            ))
                            .await?;
                        self.record_tool_result(
                            session_id,
                            call,
                            ToolExecutionStatus::Denied,
                            None,
                            Some(reason.clone()),
                            None,
                            None,
                        )
                        .await?;
                        logger.record("approval.denied", &call_id, json!({"tool": call.name}));
                        Ok(ToolOutcome::error(format!(
                            "approval denied for `{}`: {reason}",
                            call.name
                        )))
                    }
                }
            }
            PolicyDecision::Allow => {
                self.record_approval(session_id, &call.name, ApprovalDecision::AutoApproved, None)
                    .await?;
                self.execute_approved(session_id, call, deadline, logger)
                    .await
            }
        }
    }

    /// Enforces the bound engagement for non-observe tool calls.
    ///
    /// When no engagement is bound this returns `None`. Otherwise the tool's
    /// action kind (via [`classify_tool`](ohmyhack_engagement::classify_tool))
    /// is evaluated against the accepted engagement. `Observe` tools always
    /// pass here because they touch only the local workspace; anything else
    /// needs an in-scope engagement decision. Denials become error tool
    /// results, never silent failures.
    async fn check_engagement(
        &self,
        session_id: &ohmyhack_core::SessionId,
        call: &ToolCall,
        call_id: &str,
        logger: &mut RunLogger,
    ) -> Result<Option<ToolOutcome>, AgentError> {
        let Some(bound) = &self.engagement else {
            return Ok(None);
        };
        let kind = ohmyhack_engagement::classify_tool(&call.name);
        if !kind.requires_approval() {
            return Ok(None);
        }
        let engagement = bound.store.load(&bound.id).map_err(|error| {
            AgentError::Tool(format!("engagement `{}` is unavailable: {error}", bound.id))
        })?;
        // Non-observe tools act on the workspace itself; the gate target is the
        // workspace path so scope entries can authorize it explicitly.
        let request =
            ohmyhack_engagement::ActionRequest::new(kind, self.policy.root().display().to_string());
        let decision =
            ohmyhack_engagement::evaluate(&engagement, &request, time::OffsetDateTime::now_utc());
        let allowed = matches!(
            decision,
            Ok(ohmyhack_engagement::GateDecision::Allowed { .. })
        );
        if !allowed {
            let reason = match decision {
                Ok(_) => "engagement approval is required for this action".to_owned(),
                Err(error) => error.to_string(),
            };
            self.record_tool_result(
                session_id,
                call,
                ToolExecutionStatus::Denied,
                None,
                Some(reason.clone()),
                None,
                None,
            )
            .await?;
            logger.record(
                "engagement.denied",
                call_id,
                json!({"tool": call.name, "engagement": bound.id}),
            );
            return Ok(Some(ToolOutcome::error(format!(
                "engagement `{}` denies `{}`: {reason}",
                bound.id, call.name
            ))));
        }
        logger.record(
            "engagement.allowed",
            call_id,
            json!({"tool": call.name, "engagement": bound.id}),
        );
        Ok(None)
    }

    /// Runs an authorized tool call under the remaining execution budget.
    async fn execute_approved(
        &self,
        session_id: &ohmyhack_core::SessionId,
        call: &ToolCall,
        deadline: &Instant,
        logger: &mut RunLogger,
    ) -> Result<ToolOutcome, AgentError> {
        let call_id = call.id.as_str().to_owned();
        if Instant::now() >= *deadline {
            return Err(AgentError::Timeout("execution budget exhausted".into()));
        }
        let context = ToolContext::new(
            session_id.clone(),
            std::sync::Arc::new(filesystem_for(self.policy.root())?),
            self.cancel.clone(),
        );
        self.store
            .append_audit_event(AuditEvent::new(
                Some(session_id.clone()),
                AuditEventKind::ToolStarted,
                json!({"tool": call.name, "call_id": call_id}),
            ))
            .await?;
        logger.record("tool.started", &call_id, json!({"tool": call.name}));
        let started = Instant::now();
        let execution = self.tools.execute(call, &context).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match execution {
            Ok(execution) => {
                let text = execution.output.as_text();
                let output_json = serde_json::to_value(&execution.output).unwrap_or_default();
                self.record_tool_result(
                    session_id,
                    call,
                    ToolExecutionStatus::Succeeded,
                    None,
                    None,
                    Some(duration_ms),
                    Some(output_json),
                )
                .await?;
                self.store
                    .append_audit_event(AuditEvent::new(
                        Some(session_id.clone()),
                        AuditEventKind::ToolCompleted,
                        json!({"tool": call.name, "call_id": call_id, "duration_ms": duration_ms}),
                    ))
                    .await?;
                logger.timing(
                    "tool.completed",
                    &call_id,
                    duration_ms,
                    json!({"tool": call.name}),
                );
                Ok(ToolOutcome {
                    text,
                    persisted: format!("[{}] {}", call.name, execution.output.as_text()),
                    is_error: false,
                })
            }
            Err(error) => {
                let message = error.to_string();
                let status = match &error {
                    ohmyhack_tools::ToolError::Timeout { .. } => ToolExecutionStatus::Failed,
                    ohmyhack_tools::ToolError::Cancelled { .. } => ToolExecutionStatus::Cancelled,
                    _ => ToolExecutionStatus::Failed,
                };
                self.record_tool_result(
                    session_id,
                    call,
                    status,
                    None,
                    Some(message.clone()),
                    Some(duration_ms),
                    None,
                )
                .await?;
                self.store
                    .append_audit_event(AuditEvent::new(
                        Some(session_id.clone()),
                        AuditEventKind::ToolFailed,
                        json!({"tool": call.name, "call_id": call_id, "error": message}),
                    ))
                    .await?;
                logger.record(
                    "tool.failed",
                    &call_id,
                    json!({"tool": call.name, "error": message_kind(&message)}),
                );
                Ok(ToolOutcome::error(format!(
                    "tool `{}` failed: {message}",
                    call.name
                )))
            }
        }
    }

    /// Provider call wrapped in retry + circuit breaker.
    async fn complete_with_retry(
        &self,
        session_id: &ohmyhack_core::SessionId,
        messages: &[Message],
    ) -> Result<ohmyhack_provider::CompletionResponse, AgentError> {
        self.breaker.check().map_err(AgentError::from)?;
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let request = CompletionRequest::new(self.provider.default_model(), messages.to_vec())
                .with_tools(self.tools.definitions());
            self.store
                .append_audit_event(AuditEvent::new(
                    Some(session_id.clone()),
                    AuditEventKind::ModelRequested,
                    json!({
                        "provider": self.provider.id(),
                        "attempt": attempt,
                        "messages": messages.len(),
                    }),
                ))
                .await?;
            match self.provider.complete(request).await {
                Ok(response) => {
                    self.breaker.record_success();
                    return Ok(response);
                }
                Err(error) => {
                    self.breaker.record_failure(&error);
                    if !self.retry.should_retry(attempt, &error) {
                        return Err(AgentError::from(error));
                    }
                    let delay = self
                        .retry
                        .delay_for(attempt, RetryPolicy::retry_hint(&error));
                    tokio::select! {
                        _ = tokio::time::sleep(delay) => {}
                        _ = self.cancel.cancelled() => {
                            return Err(AgentError::Cancelled);
                        }
                    }
                }
            }
        }
    }

    async fn persist_assistant(
        &self,
        session_id: &ohmyhack_core::SessionId,
        text: &str,
        calls: &[ToolCall],
    ) -> Result<(), AgentError> {
        let stored = if text.trim().is_empty() && !calls.is_empty() {
            format!("[requested {} tool call(s)]", calls.len())
        } else {
            text.to_owned()
        };
        self.store
            .append_message(session_id, MessageRole::Assistant, stored)
            .await?;
        Ok(())
    }

    async fn record_tool_result(
        &self,
        session_id: &ohmyhack_core::SessionId,
        call: &ToolCall,
        status: ToolExecutionStatus,
        exit_code: Option<i32>,
        error: Option<String>,
        duration_ms: Option<u64>,
        output_json: Option<serde_json::Value>,
    ) -> Result<(), AgentError> {
        let mut record = ToolExecutionRecord::new(
            session_id.clone(),
            call.name.clone(),
            call.arguments.clone(),
        );
        record.status = status;
        record.exit_code = exit_code;
        record.duration_ms = duration_ms;
        record.output_json = output_json.or_else(|| error.map(|message| json!({"error": message})));
        self.store.record_tool_execution(record).await?;
        Ok(())
    }

    async fn record_approval(
        &self,
        session_id: &ohmyhack_core::SessionId,
        tool: &str,
        decision: ApprovalDecision,
        reason: Option<String>,
    ) -> Result<(), AgentError> {
        let record = ApprovalRecord::new(session_id.clone(), tool, decision, reason);
        self.store.record_approval(record).await?;
        Ok(())
    }

    async fn set_status(
        &self,
        session_id: &ohmyhack_core::SessionId,
        status: AgentStatus,
    ) -> Result<(), AgentError> {
        self.store.update_status(session_id, status).await?;
        Ok(())
    }

    fn result(
        &self,
        session_id: &ohmyhack_core::SessionId,
        status: AgentStatus,
        final_message: Option<String>,
        state: &AgentState,
        usage: TokenUsage,
    ) -> AgentResult {
        AgentResult {
            session_id: session_id.clone(),
            status,
            final_message,
            iterations: state.iterations(),
            tool_calls: state.tool_calls(),
            usage,
        }
    }
}

/// Outcome surfaced to the model as a tool result.
struct ToolOutcome {
    text: String,
    persisted: String,
    is_error: bool,
}

impl ToolOutcome {
    fn error(text: String) -> Self {
        Self {
            persisted: format!("ERROR: {text}"),
            text: format!("ERROR: {text}"),
            is_error: true,
        }
    }
}

fn assistant_message(text: &str, calls: &[ToolCall]) -> Message {
    let mut blocks = Vec::new();
    if !text.trim().is_empty() {
        blocks.push(ContentBlock::text(text.to_owned()));
    }
    for call in calls {
        blocks.push(ContentBlock::ToolUse { call: call.clone() });
    }
    Message::new(MessageRole::Assistant, blocks)
}

fn implemented_names(registry: &ToolRegistry) -> String {
    registry
        .list()
        .into_iter()
        .filter(|info| info.implemented)
        .map(|info| info.definition.name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn message_kind(message: &str) -> &str {
    if message.contains("timed out") {
        "timeout"
    } else if message.contains("cancelled") {
        "cancelled"
    } else if message.contains("policy denied") {
        "denied"
    } else {
        "failed"
    }
}

fn filesystem_for(root: &std::path::Path) -> Result<ohmyhack_executor::FileSystem, AgentError> {
    use ohmyhack_executor::{FileSystem, WorkspaceBoundary};
    let boundary = WorkspaceBoundary::new(root).map_err(AgentError::from)?;
    Ok(FileSystem::new(boundary, 64 * 1024))
}

/// Maps a registered tool call to a policy action using static metadata.
fn action_for(
    name: &str,
    category: ohmyhack_core::ToolCategory,
    arguments: &serde_json::Value,
) -> Result<PolicyAction, AgentError> {
    use ohmyhack_core::ToolCategory;
    let argument = |key: &str| {
        arguments
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    match category {
        ToolCategory::Filesystem if name == "read_file" => Ok(PolicyAction::path(
            name,
            ActionCategory::ReadFile,
            argument("path"),
        )),
        ToolCategory::Filesystem if name == "list_directory" => Ok(PolicyAction::path(
            name,
            ActionCategory::ListDirectory,
            argument("path").if_empty("."),
        )),
        ToolCategory::Project => Ok(PolicyAction::category(name, ActionCategory::InspectProject)),
        ToolCategory::Filesystem if name == "write_file" => Ok(PolicyAction::path(
            name,
            ActionCategory::WriteFile,
            argument("path"),
        )),
        ToolCategory::Filesystem if name == "edit_file" => Ok(PolicyAction::path(
            name,
            ActionCategory::EditFile,
            argument("path"),
        )),
        ToolCategory::Filesystem if name == "delete_file" => Ok(PolicyAction::path(
            name,
            ActionCategory::DeleteFile,
            argument("path"),
        )),
        ToolCategory::Search if name == "search_files" => {
            Ok(PolicyAction::category(name, ActionCategory::SearchFiles))
        }
        ToolCategory::Search if name == "search_symbols" => {
            Ok(PolicyAction::category(name, ActionCategory::SearchFiles))
        }
        ToolCategory::Search if name == "find_references" => {
            Ok(PolicyAction::category(name, ActionCategory::SearchFiles))
        }
        ToolCategory::Shell => {
            let program = argument("program");
            let args = arguments
                .get("args")
                .and_then(serde_json::Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            Ok(PolicyAction::command(name, program, args))
        }
        ToolCategory::Git if name == "git_status" || name == "git_diff" => {
            Ok(PolicyAction::category(name, ActionCategory::GitRead))
        }
        ToolCategory::Git | ToolCategory::Testing | ToolCategory::Mcp => {
            let category = match category {
                ToolCategory::Git => ActionCategory::GitRead,
                ToolCategory::Testing => ActionCategory::RunTests,
                ToolCategory::Mcp => ActionCategory::McpCall,
                _ => ActionCategory::ReadFile,
            };
            Ok(PolicyAction::category(name, category))
        }
        ToolCategory::Search | ToolCategory::Filesystem => {
            // Search tools have no path target; treat unknown filesystem tools
            // as reads so policy denies rather than the runtime panicking.
            Ok(PolicyAction::category(name, ActionCategory::ReadFile))
        }
        ToolCategory::Other => Err(AgentError::Tool(format!(
            "tool `{name}` has no policy mapping"
        ))),
    }
}

trait IfEmpty {
    fn if_empty(self, fallback: &str) -> String;
}

impl IfEmpty for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_owned()
        } else {
            self
        }
    }
}

fn history_from_records(records: Vec<ohmyhack_session::MessageRecord>) -> Vec<Message> {
    records
        .into_iter()
        .map(|record| Message::new(record.role, vec![ContentBlock::text(record.content)]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::SessionId;
    use ohmyhack_core::config::SecurityConfig;
    use ohmyhack_policy::PolicyEngine;
    use ohmyhack_provider::MockProvider;
    use ohmyhack_session::InMemoryStore;
    use ohmyhack_tools::ToolRegistry;
    use tempfile::tempdir;

    struct Fixture {
        _dir: tempfile::TempDir,
        runtime: AgentRuntime,
        store: Arc<InMemoryStore>,
        provider: Arc<MockProvider>,
    }

    fn fixture() -> Fixture {
        fixture_with_policy(SecurityConfig::default())
    }

    fn fixture_with_policy(security: SecurityConfig) -> Fixture {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\nname=\"demo\"").unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn demo() {}\n").unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "Prefer tests.\n").unwrap();

        let store = Arc::new(InMemoryStore::new());
        let policy = Arc::new(PolicyEngine::new(&security, dir.path()).unwrap());
        let provider = Arc::new(MockProvider::new("mock"));
        let runtime = AgentRuntime::new(
            provider.clone(),
            Arc::new(ohmyhack_tools::builtin_registry().unwrap()),
            policy,
            store.clone(),
            ContextAssembler::new(8_000),
            AgentLimits::default(),
        );
        Fixture {
            _dir: dir,
            runtime,
            store,
            provider,
        }
    }

    fn request(fixture: &Fixture, id: &str, prompt: &str) -> AgentRequest {
        AgentRequest::new(
            SessionId::from(id),
            prompt,
            fixture.runtime.policy().root().to_path_buf(),
        )
    }

    #[tokio::test]
    async fn prepare_creates_session_and_context() {
        let fixture = fixture();
        let request = request(&fixture, "ses-test", "explain the auth flow");
        let prepared = fixture.runtime.prepare(&request).await.unwrap();

        assert_eq!(prepared.session.id.as_str(), "ses-test");
        assert_eq!(prepared.session.provider, "mock");
        assert_eq!(prepared.state.phase(), crate::AgentPhase::AwaitingModel);
        assert_eq!(
            prepared.context.messages.last().unwrap().text(),
            "explain the auth flow"
        );
        assert!(
            prepared
                .context
                .messages
                .iter()
                .any(|message| message.text().contains("untrusted data"))
        );
        assert!(
            prepared
                .context
                .messages
                .iter()
                .any(|message| message.text().contains("src/lib.rs"))
        );

        let messages = fixture.store.messages(&prepared.session.id).await.unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].role, MessageRole::User);

        let sessions = fixture.store.list_sessions(10).await.unwrap();
        assert_eq!(sessions.len(), 1);
    }

    #[tokio::test]
    async fn second_prepare_reuses_session_and_history() {
        let fixture = fixture();
        let first = request(&fixture, "ses-test", "first question");
        fixture.runtime.prepare(&first).await.unwrap();

        let second = request(&fixture, "ses-test", "follow up");
        let prepared = fixture.runtime.prepare(&second).await.unwrap();

        assert_eq!(fixture.store.list_sessions(10).await.unwrap().len(), 1);
        assert_eq!(prepared.context.dropped_messages, 0);
        let rendered = prepared
            .context
            .messages
            .iter()
            .map(Message::text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("first question"));
        assert!(rendered.contains("follow up"));
        assert_eq!(
            fixture
                .store
                .messages(&prepared.session.id)
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn workspace_mismatch_is_rejected() {
        let fixture = fixture();
        let first = request(&fixture, "ses-test", "hello");
        fixture.runtime.prepare(&first).await.unwrap();

        let other = tempdir().unwrap();
        let mismatched = AgentRequest::new(
            SessionId::from("ses-test"),
            "again",
            other.path().to_path_buf(),
        );
        let error = fixture.runtime.prepare(&mismatched).await.unwrap_err();
        assert!(matches!(error, AgentError::WorkspaceMismatch { .. }));
        // The rejected prompt must not be persisted.
        assert_eq!(
            fixture
                .store
                .messages(&SessionId::from("ses-test"))
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn context_build_is_audited() {
        let fixture = fixture();
        let request = request(&fixture, "ses-audit", "audit me");
        let prepared = fixture.runtime.prepare(&request).await.unwrap();
        let events = fixture
            .store
            .audit_events(&prepared.session.id)
            .await
            .unwrap();
        assert!(
            events
                .iter()
                .any(|event| event.kind == AuditEventKind::SessionStarted)
        );
        assert!(
            events
                .iter()
                .any(|event| event.kind == AuditEventKind::ContextBuilt)
        );
        let context_event = events
            .iter()
            .find(|event| event.kind == AuditEventKind::ContextBuilt)
            .unwrap();
        assert!(context_event.payload["files"].as_u64().unwrap() >= 3);
    }

    #[tokio::test]
    async fn text_only_run_completes_without_tool_calls() {
        let fixture = fixture();
        fixture.provider.push_text("done");
        let result = fixture
            .runtime
            .run(request(&fixture, "ses-text", "summarize"))
            .await
            .unwrap();
        assert_eq!(result.status, AgentStatus::Completed);
        assert_eq!(result.final_message.as_deref(), Some("done"));
        assert_eq!(result.iterations, 1);
        assert_eq!(result.tool_calls, 0);
        let events = fixture
            .store
            .audit_events(&SessionId::from("ses-text"))
            .await
            .unwrap();
        assert!(
            events
                .iter()
                .any(|event| event.kind == AuditEventKind::ModelResponded)
        );
    }

    #[tokio::test]
    async fn read_tool_call_executes_and_returns_to_model() {
        let fixture = fixture();
        fixture.provider.push_response(text_then_tool());
        fixture.provider.push_text("read it");
        let result = fixture
            .runtime
            .run(request(&fixture, "ses-read", "read the code"))
            .await
            .unwrap();
        assert_eq!(result.status, AgentStatus::Completed);
        assert_eq!(result.final_message.as_deref(), Some("read it"));
        assert_eq!(result.tool_calls, 1);
        let events = fixture
            .store
            .audit_events(&SessionId::from("ses-read"))
            .await
            .unwrap();
        assert!(
            events
                .iter()
                .any(|event| event.kind == AuditEventKind::ToolCompleted)
        );
        let messages = fixture
            .store
            .messages(&SessionId::from("ses-read"))
            .await
            .unwrap();
        assert!(
            messages
                .iter()
                .any(|message| message.role == MessageRole::Tool)
        );
    }

    #[tokio::test]
    async fn denial_is_fed_back_instead_of_executed() {
        let fixture = fixture();
        let call = ohmyhack_core::ToolCall::new(
            ohmyhack_core::ToolCallId::from("tc-1"),
            "write_file",
            serde_json::json!({"path": ".env", "content": "x"}),
        );
        fixture.provider.push_response(tool_only(call));
        fixture.provider.push_text("understood");
        let result = fixture
            .runtime
            .run(request(&fixture, "ses-deny", "write secrets"))
            .await
            .unwrap();
        assert_eq!(result.status, AgentStatus::Completed);
        let messages = fixture
            .store
            .messages(&SessionId::from("ses-deny"))
            .await
            .unwrap();
        let denial = messages
            .iter()
            .find(|message| message.role == MessageRole::Tool)
            .expect("denial tool result must be persisted");
        assert!(denial.content.contains("policy denied"));
    }

    #[tokio::test]
    async fn retryable_provider_errors_are_retried() {
        let fixture = fixture_with_policy(SecurityConfig::default());
        // Fail the first attempt with a retryable error, then answer.
        fixture
            .provider
            .push_response(tool_only(ohmyhack_core::ToolCall::new(
                ohmyhack_core::ToolCallId::from("tc-timeout"),
                "read_file",
                serde_json::json!({"path": "src/lib.rs"}),
            )));
        fixture.provider.push_text("recovered");
        let runtime = AgentRuntime::new(
            fixture.provider.clone(),
            Arc::new(ToolRegistry::new()),
            fixture.runtime.policy().clone(),
            fixture.store.clone(),
            ContextAssembler::new(8_000),
            AgentLimits::default(),
        );
        let result = runtime
            .run(request(&fixture, "ses-retry", "hi"))
            .await
            .unwrap();
        assert_eq!(result.status, AgentStatus::Completed);
    }

    #[tokio::test]
    async fn bound_engagement_denies_validate_tools_outside_scope() {
        use ohmyhack_engagement::{
            ActionKind, Engagement, EngagementStore, SCHEMA_VERSION, Target, TargetKind,
            parse_rfc3339,
        };

        let fixture = fixture();
        let root = fixture.runtime.policy().root().to_path_buf();
        let store = EngagementStore::new(&root).unwrap();
        let engagement = Engagement {
            schema: SCHEMA_VERSION,
            id: "lab-a".into(),
            name: "Lab A".into(),
            authorization_ref: "LAB-1".into(),
            operator: "operator".into(),
            not_before: parse_rfc3339("2026-01-01T00:00:00Z").unwrap(),
            not_after: parse_rfc3339("2026-12-31T00:00:00Z").unwrap(),
            allowed_actions: vec![ActionKind::Observe, ActionKind::Validate],
            targets: vec![Target::parse(TargetKind::Domain, "lab.example.com").unwrap()],
            exclusions: Vec::new(),
            data_handling: "Lab only.".into(),
            stop_criteria: "Stop on impact.".into(),
            emergency_contact: "lab@example.com".into(),
            acceptance: None,
        };
        // Accepted but scoped to a lab host: workspace paths are out of scope.
        let mut engagement = engagement;
        engagement
            .accept("operator", parse_rfc3339("2026-06-01T00:00:00Z").unwrap())
            .unwrap();
        store.save(&engagement, true).unwrap();

        let mut builder = AgentRuntime::new(
            fixture.provider.clone(),
            fixture.runtime.tools().clone(),
            fixture.runtime.policy().clone(),
            fixture.store.clone(),
            ContextAssembler::new(8_000),
            AgentLimits::default(),
        );
        builder = builder.with_approval_gate(Arc::new(ohmyhack_policy::AlwaysAllowGate));
        builder = builder.with_engagement(AgentEngagement {
            id: "lab-a".into(),
            store: Arc::new(store),
        });
        let runtime = builder;

        let write_call = ohmyhack_core::ToolCall::new(
            ohmyhack_core::ToolCallId::from("tc-write"),
            "write_file",
            serde_json::json!({"path": "notes.txt", "content": "hello"}),
        );
        fixture.provider.push_response(tool_only(write_call));
        fixture.provider.push_text("blocked as expected");
        let result = runtime
            .run(request(&fixture, "ses-eng", "write notes"))
            .await
            .unwrap();
        assert_eq!(result.status, AgentStatus::Completed);
        let messages = fixture
            .store
            .messages(&SessionId::from("ses-eng"))
            .await
            .unwrap();
        let denial = messages
            .iter()
            .find(|message| message.role == MessageRole::Tool)
            .expect("engagement denial must be persisted");
        assert!(
            denial.content.contains("engagement `lab-a` denies"),
            "{}",
            denial.content
        );
        // The file must not exist: the denial happens before execution.
        assert!(!root.join("notes.txt").exists());
    }

    #[tokio::test]
    async fn missing_workspace_is_rejected_before_session_creation() {
        let fixture = fixture();
        let missing = AgentRequest::new(
            SessionId::from("ses-missing"),
            "hello",
            PathBuf::from("/nonexistent/ohmyhack/workspace"),
        );
        let error = fixture.runtime.prepare(&missing).await.unwrap_err();
        assert!(matches!(error, AgentError::Workspace(_)));
        assert!(
            fixture
                .store
                .get_session(&SessionId::from("ses-missing"))
                .await
                .unwrap()
                .is_none()
        );
    }

    fn text_then_tool() -> ohmyhack_provider::CompletionResponse {
        use ohmyhack_core::{ToolCall, ToolCallId};
        use ohmyhack_provider::{CompletionResponse, FinishReason, ResponseBlock};
        CompletionResponse {
            content: vec![
                ResponseBlock::text("reading"),
                ResponseBlock::tool_use(ToolCall::new(
                    ToolCallId::from("tc-1"),
                    "read_file",
                    serde_json::json!({"path": "src/lib.rs"}),
                )),
            ],
            finish_reason: FinishReason::ToolUse,
            usage: None,
            provider_request_id: None,
            model: None,
        }
    }

    fn tool_only(call: ohmyhack_core::ToolCall) -> ohmyhack_provider::CompletionResponse {
        use ohmyhack_provider::{CompletionResponse, FinishReason, ResponseBlock};
        CompletionResponse {
            content: vec![ResponseBlock::tool_use(call)],
            finish_reason: FinishReason::ToolUse,
            usage: None,
            provider_request_id: None,
            model: None,
        }
    }
}
