#![forbid(unsafe_code)]

use ef_core::{AttemptId, ChatId, SourceKey, WorkItemId, WorkspaceId};
use ef_harness::{
    AgentLoop, AgentTool, CancellationToken, DEFAULT_MAX_FAILURE_ATTEMPTS,
    DEFAULT_TIMEOUT_BUDGET_MS, FinalAnswerDraft, HARNESS_BOUNDS_KANI_HARNESS_COUNT,
    HarnessBoundsError, HarnessError, HarnessTrialAccounting, MAX_HARNESS_TRIALS,
    MAX_TIMEOUT_BUDGET_MS, MIN_HARNESS_TRIALS, MIN_TIMEOUT_BUDGET_MS, ModelProvider, ProviderError,
    ProviderRequest, ProviderRoundOutcome, StreamSink, StubProvider, ToolCall, ToolError,
    ToolOutput, TrialOutcomeKind, TurnContext, TurnExecutionOutcome, TurnStateAdapter,
    clamp_timeout_budget_ms_pure, clamp_trial_count_pure, step_trial_accounting_pure,
    tick_timeout_budget_pure,
};

struct MemoryAdapter {
    context: TurnContext,
    deltas: Vec<String>,
    tool_outputs: Vec<ToolOutput>,
    final_answer: Option<FinalAnswerDraft>,
    max_failures: u32,
}

impl MemoryAdapter {
    fn new(prompt_text: &str, max_failures: u32) -> Self {
        Self {
            context: TurnContext {
                workspace_id: WorkspaceId::new("ws-qa").expect("ws"),
                chat_id: ChatId::new("chat-qa").expect("chat"),
                work_item_id: WorkItemId::new("wi-qa").expect("wi"),
                prompt_text: prompt_text.to_owned(),
                failed_attempts: 0,
            },
            deltas: Vec::new(),
            tool_outputs: Vec::new(),
            final_answer: None,
            max_failures,
        }
    }
}

impl TurnStateAdapter for MemoryAdapter {
    fn load_turn_context(&self, _work_item_id: &WorkItemId) -> Result<TurnContext, HarnessError> {
        Ok(self.context.clone())
    }

    fn append_delta(
        &mut self,
        _work_item_id: &WorkItemId,
        text_delta: &str,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        self.deltas.push(text_delta.to_owned());
        Ok(())
    }

    fn record_tool_output(
        &mut self,
        _work_item_id: &WorkItemId,
        output: &ToolOutput,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        self.tool_outputs.push(output.clone());
        Ok(())
    }

    fn complete_turn(
        &mut self,
        _work_item_id: &WorkItemId,
        answer: FinalAnswerDraft,
        _attempt_id: AttemptId,
        _now_secs: u64,
    ) -> Result<(), HarnessError> {
        self.final_answer = Some(answer);
        Ok(())
    }

    fn record_attempt_failure(
        &mut self,
        _work_item_id: &WorkItemId,
        _now_secs: u64,
    ) -> Result<u32, HarnessError> {
        self.context.failed_attempts = self.context.failed_attempts.saturating_add(1);
        Ok(self.context.failed_attempts)
    }

    fn max_failure_attempts(&self) -> u32 {
        self.max_failures
    }
}

struct EchoTool(&'static str);

impl AgentTool for EchoTool {
    fn name(&self) -> &'static str {
        self.0
    }

    fn execute(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput {
            call_id: call.call_id.clone(),
            tool_name: call.tool_name.clone(),
            step_payload: serde_json::json!({ "ok": true }),
            cited_sources: Vec::new(),
            summary: format!("ran {}", call.tool_name),
        })
    }
}

struct InfiniteToolProvider;

impl ModelProvider for InfiniteToolProvider {
    fn execute_round(
        &mut self,
        request: &ProviderRequest,
        _sink: &mut dyn StreamSink,
        _cancel: &CancellationToken,
    ) -> Result<ProviderRoundOutcome, ProviderError> {
        Ok(ProviderRoundOutcome::ToolCalls(vec![ToolCall {
            call_id: format!("loop-{}", request.round),
            tool_name: "echo".to_owned(),
            workspace_id: request.workspace_id.clone(),
            arguments: serde_json::json!({}),
        }]))
    }
}

#[test]
fn runner_bounds_round_cap_and_retry_exhaustion_fail_closed() {
    assert_eq!(HARNESS_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_trial_count_pure(0, 0), MIN_HARNESS_TRIALS);
    assert_eq!(
        clamp_trial_count_pure(u32::MAX, u32::MAX),
        MAX_HARNESS_TRIALS
    );
    assert_eq!(clamp_timeout_budget_ms_pure(1), MIN_TIMEOUT_BUDGET_MS);
    assert_eq!(
        clamp_timeout_budget_ms_pure(u64::MAX),
        MAX_TIMEOUT_BUDGET_MS
    );
    assert_eq!(DEFAULT_TIMEOUT_BUDGET_MS, 30_000);

    // Exhausted trial step leaves counts unchanged and returns false.
    assert_eq!(
        step_trial_accounting_pure(2, 1, 0, 3, TrialOutcomeKind::Skip),
        (2, 1, 0, false)
    );
    // Timeout tick saturates cleanly at timeout_ms even on u64::MAX delta.
    assert_eq!(tick_timeout_budget_pure(100, 500, u64::MAX), (500, 0, true));

    // AgentLoop enforces hard 8-round tool budget.
    let mut adapter = MemoryAdapter::new("Loop forever", DEFAULT_MAX_FAILURE_ATTEMPTS);
    let wi = adapter.context.work_item_id.clone();
    let echo = EchoTool("echo");
    let tools: [&dyn AgentTool; 1] = [&echo];
    let mut provider = InfiniteToolProvider;
    let cancel = CancellationToken::new();
    let mut agent = AgentLoop::new();
    let err = agent.run_turn_attempt(&mut adapter, &wi, &mut provider, &tools, &cancel, 10);
    assert!(matches!(
        err,
        Err(HarnessError::Provider(ProviderError::NonRetryableRejection { message }))
        if message.contains("tool round budget exceeded")
    ));
    assert_eq!(adapter.tool_outputs.len(), 8);

    // Unknown tool fails closed with ToolError::UnknownTool.
    let mut adapter_u = MemoryAdapter::new("Unknown tool", 2);
    let wi_u = adapter_u.context.work_item_id.clone();
    let mut provider_u = InfiniteToolProvider;
    let err_u = agent.run_turn_attempt(&mut adapter_u, &wi_u, &mut provider_u, &[], &cancel, 11);
    assert!(matches!(
        err_u,
        Err(HarnessError::Tool(ToolError::UnknownTool { name })) if name == "echo"
    ));

    // Adapter returning max_failure_attempts() == 0 clamps floor to 1 before exhaustion.
    let mut adapter_r = MemoryAdapter::new("Transient fail", 0);
    let wi_r = adapter_r.context.work_item_id.clone();
    let source = SourceKey::new("lab:001").expect("source");
    let mut stub = StubProvider::clinical_two_round_fixture(source);
    stub.remaining_failures = 1;
    let out = agent
        .run_turn_attempt(&mut adapter_r, &wi_r, &mut stub, &[], &cancel, 12)
        .expect("transient returns outcome");
    assert_eq!(
        out,
        TurnExecutionOutcome::ExhaustedCouldntFinish { failed_attempts: 1 }
    );
}

#[test]
fn stub_provider_determinism_transcript_and_content_free_telemetry() {
    let run_once = || {
        let source = SourceKey::new("lab:panel-1").expect("source");
        let secret_prompt = "SENSITIVE_PROMPT_SENTINEL_12345";
        let mut adapter = MemoryAdapter::new(secret_prompt, 3);
        let wi = adapter.context.work_item_id.clone();
        let search = EchoTool("search_chart");
        let read = EchoTool("read_records");
        let tools: [&dyn AgentTool; 2] = [&search, &read];
        let mut stub = StubProvider::clinical_two_round_fixture(source);
        let cancel = CancellationToken::new();
        let mut agent = AgentLoop::new();
        let outcome = agent
            .run_turn_attempt(&mut adapter, &wi, &mut stub, &tools, &cancel, 1_000)
            .expect("turn succeeds");
        (
            outcome,
            adapter.deltas,
            adapter.tool_outputs,
            stub.recorded_requests_jsonl().to_vec(),
            agent.telemetry_spans().to_vec(),
            secret_prompt,
        )
    };

    let (o1, d1, t1, req1, sp1, sentinel) = run_once();
    let (o2, d2, t2, req2, sp2, _) = run_once();
    assert_eq!(o1, o2);
    assert_eq!(d1, d2);
    assert_eq!(t1, t2);
    assert_eq!(req1, req2);
    assert_eq!(sp1, sp2);
    assert_eq!(t1[0].call_id, "fixed-1-1");
    assert_eq!(t1[1].call_id, "fixed-2-1");
    assert_eq!(sp1.len(), 3);

    // Telemetry spans serialize cleanly as JSON Values and never leak prompt or answer text.
    // Note: TelemetrySpan stores `&'static str` fields, so runtime JSON parses via Value rather than owned TelemetrySpan.
    let spans_json = serde_json::to_string(&sp1).expect("serialize spans");
    assert!(!spans_json.contains(sentinel));
    assert!(!spans_json.contains("Synthetic renal clearance"));
    let parsed: Vec<serde_json::Value> =
        serde_json::from_str(&spans_json).expect("parse spans json");
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0]["span_name"], "harness.tool.execute");
    assert_eq!(parsed[2]["span_name"], "harness.turn.complete");
    assert_eq!(parsed[2]["outcome"], "finished");
}

#[test]
fn trial_accounting_report_formatting_and_serde_roundtrip() {
    let mut acct = HarnessTrialAccounting::new(4, 2_000).expect("valid accounting");
    acct.record_trial(TrialOutcomeKind::Pass, 250)
        .expect("pass 1");
    acct.record_trial(TrialOutcomeKind::Fail, 300)
        .expect("fail 1");
    acct.record_trial(TrialOutcomeKind::Skip, 50)
        .expect("skip 1");
    assert!(acct.is_conserved());
    assert_eq!(acct.remaining_trials(), 1);
    assert_eq!(acct.remaining_ms(), 1_400);

    let json = serde_json::to_string(&acct).expect("serialize accounting");
    assert!(json.is_ascii());
    let round: HarnessTrialAccounting = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(round, acct);

    // Error display strings remain pure ASCII and descriptive.
    let errors = [
        HarnessBoundsError::InvalidTrialCount { count: 0 },
        HarnessBoundsError::InvalidTimeoutBudgetMs { timeout_ms: 10 },
        HarnessBoundsError::TrialBudgetExhausted {
            executed: 4,
            total: 4,
        },
        HarnessBoundsError::TimeoutBudgetExhausted {
            elapsed_ms: 2_000,
            timeout_ms: 2_000,
        },
    ];
    for err in errors {
        let msg = err.to_string();
        assert!(!msg.is_empty());
        assert!(msg.is_ascii());
    }
}
