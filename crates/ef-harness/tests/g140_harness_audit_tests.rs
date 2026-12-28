#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-harness`.

use ef_core::{AttemptId, ChatId, SourceKey, WorkItemId, WorkspaceId};
use ef_harness::{
    AgentLoop, AgentTool, CancellationToken, FinalAnswerDraft, HarnessBoundsError, HarnessError,
    HarnessTrialAccounting, MAX_RECORDED_REQUESTS, MAX_TELEMETRY_SPANS, MAX_TOOL_CALLS_PER_ROUND,
    ModelProvider, ProviderError, ProviderRequest, ProviderRoundOutcome, StreamSink, StubProvider,
    ToolCall, ToolError, ToolOutput, TrialOutcomeKind, TurnContext, TurnExecutionOutcome,
    TurnStateAdapter,
};

struct AuditAdapter {
    ctx: TurnContext,
    tool_calls_seen: usize,
}

impl AuditAdapter {
    fn new(workspace: &str) -> Self {
        Self {
            ctx: TurnContext {
                workspace_id: WorkspaceId::new(workspace).expect("ws"),
                chat_id: ChatId::new("chat-audit").expect("chat"),
                work_item_id: WorkItemId::new("wi-audit").expect("wi"),
                prompt_text: "audit prompt".to_owned(),
                failed_attempts: 0,
            },
            tool_calls_seen: 0,
        }
    }
}

impl TurnStateAdapter for AuditAdapter {
    fn load_turn_context(&self, _work_item_id: &WorkItemId) -> Result<TurnContext, HarnessError> {
        Ok(self.ctx.clone())
    }

    fn append_delta(
        &mut self,
        _work_item_id: &WorkItemId,
        _text_delta: &str,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        Ok(())
    }

    fn record_tool_output(
        &mut self,
        _work_item_id: &WorkItemId,
        _output: &ToolOutput,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        self.tool_calls_seen += 1;
        Ok(())
    }

    fn complete_turn(
        &mut self,
        _work_item_id: &WorkItemId,
        _answer: FinalAnswerDraft,
        _attempt_id: AttemptId,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        Ok(())
    }

    fn record_attempt_failure(
        &mut self,
        _work_item_id: &WorkItemId,
        _now_secs: u64,
    ) -> Result<u32, HarnessError> {
        self.ctx.failed_attempts = self.ctx.failed_attempts.saturating_add(1);
        Ok(self.ctx.failed_attempts)
    }
}

struct AuditTool;

impl AgentTool for AuditTool {
    fn name(&self) -> &'static str {
        "audit_tool"
    }

    fn execute(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput {
            call_id: call.call_id.clone(),
            tool_name: call.tool_name.clone(),
            step_payload: serde_json::json!({}),
            cited_sources: Vec::new(),
            summary: "ok".to_owned(),
        })
    }
}

struct CustomToolRoundProvider {
    calls: Vec<ToolCall>,
    invocations: usize,
}

impl ModelProvider for CustomToolRoundProvider {
    fn execute_round(
        &mut self,
        _request: &ProviderRequest,
        _sink: &mut dyn StreamSink,
        _cancel: &CancellationToken,
    ) -> Result<ProviderRoundOutcome, ProviderError> {
        self.invocations += 1;
        Ok(ProviderRoundOutcome::ToolCalls(self.calls.clone()))
    }
}

#[test]
fn pre_cancelled_token_stops_before_calling_provider() {
    let mut adapter = AuditAdapter::new("ws-a");
    let wi = adapter.ctx.work_item_id.clone();
    let cancel = CancellationToken::new();
    cancel.cancel();

    let mut provider = CustomToolRoundProvider {
        calls: Vec::new(),
        invocations: 0,
    };
    let mut agent = AgentLoop::new();
    let outcome = agent
        .run_turn_attempt(&mut adapter, &wi, &mut provider, &[], &cancel, 1)
        .expect("returns StoppedMidStream");
    assert_eq!(outcome, TurnExecutionOutcome::StoppedMidStream);
    assert_eq!(provider.invocations, 0);
}

#[test]
fn tool_call_workspace_mismatch_and_per_round_cap_fail_closed() {
    let mut adapter = AuditAdapter::new("ws-alpha");
    let wi = adapter.ctx.work_item_id.clone();
    let tool = AuditTool;
    let tools: [&dyn AgentTool; 1] = [&tool];
    let cancel = CancellationToken::new();
    let mut agent = AgentLoop::new();

    // Cross-workspace spoofed call must fail closed before executing tool.
    let mut spoof_provider = CustomToolRoundProvider {
        calls: vec![ToolCall {
            call_id: "spoof-1".to_owned(),
            tool_name: "audit_tool".to_owned(),
            workspace_id: WorkspaceId::new("ws-beta").expect("ws"),
            arguments: serde_json::json!({}),
        }],
        invocations: 0,
    };
    let err = agent
        .run_turn_attempt(&mut adapter, &wi, &mut spoof_provider, &tools, &cancel, 2)
        .expect_err("workspace mismatch must fail closed");
    assert!(matches!(
        err,
        HarnessError::Tool(ToolError::AccessDenied { .. })
    ));
    assert_eq!(adapter.tool_calls_seen, 0);

    // Oversized tool call batch in a single round must fail closed.
    let ws_ok = WorkspaceId::new("ws-alpha").expect("ws");
    let calls: Vec<ToolCall> = (0..=MAX_TOOL_CALLS_PER_ROUND)
        .map(|i| ToolCall {
            call_id: format!("c-{i}"),
            tool_name: "audit_tool".to_owned(),
            workspace_id: ws_ok.clone(),
            arguments: serde_json::json!({}),
        })
        .collect();
    let mut flood_provider = CustomToolRoundProvider {
        calls,
        invocations: 0,
    };
    let err_cap = agent
        .run_turn_attempt(&mut adapter, &wi, &mut flood_provider, &tools, &cancel, 3)
        .expect_err("oversized tool round must fail closed");
    assert!(matches!(
        err_cap,
        HarnessError::Provider(ProviderError::NonRetryableRejection { .. })
    ));
    assert_eq!(adapter.tool_calls_seen, 0);
}

#[test]
fn telemetry_and_stub_transcripts_stay_bounded() {
    let mut adapter = AuditAdapter::new("ws-bound");
    let wi = adapter.ctx.work_item_id.clone();
    let cancel = CancellationToken::new();
    cancel.cancel();

    let mut provider = CustomToolRoundProvider {
        calls: Vec::new(),
        invocations: 0,
    };
    let mut agent = AgentLoop::new();
    for i in 0..(MAX_TELEMETRY_SPANS + 20) {
        let _ = agent
            .run_turn_attempt(&mut adapter, &wi, &mut provider, &[], &cancel, i as u64)
            .expect("cancelled");
    }
    assert_eq!(agent.telemetry_spans().len(), MAX_TELEMETRY_SPANS);

    let src = SourceKey::new("lab:01").expect("src");
    let mut stub = StubProvider::clinical_two_round_fixture(src);
    stub.tool_rounds.clear();
    let fresh_cancel = CancellationToken::new();
    for i in 0..(MAX_RECORDED_REQUESTS + 10) {
        let _ = agent
            .run_turn_attempt(&mut adapter, &wi, &mut stub, &[], &fresh_cancel, i as u64)
            .expect("completes");
    }
    assert_eq!(stub.recorded_requests_jsonl().len(), MAX_RECORDED_REQUESTS);
}

#[test]
fn trial_accounting_exhausted_error_saturates_instead_of_truncating() {
    let json = serde_json::json!({
        "total_trials": 3,
        "passed": u32::MAX,
        "failed": 1,
        "skipped": 0,
        "timeout_ms": 1_000,
        "elapsed_ms": 0
    });
    let mut tampered: HarnessTrialAccounting =
        serde_json::from_value(json).expect("deserialize tampered");
    assert_eq!(
        tampered.record_trial(TrialOutcomeKind::Pass, 10),
        Err(HarnessBoundsError::TrialBudgetExhausted {
            executed: u32::MAX,
            total: 3
        })
    );
}
