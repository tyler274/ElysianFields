#![forbid(unsafe_code)]

use ef_clinic_domain::auth::{AuthError, EmailAddress};
use ef_clinic_domain::chat::{
    AnswerState, ChatCommandError, ChatEngine, CommandEnvelope, CommandPayload, ResumeWorkPayload,
    RetryBackoffMode, StopWorkPayload, SubmitMessagePayload,
};
use ef_clinic_domain::harness_adapter::ReadRecordsTool;
use ef_clinic_domain::workspace::WorkspaceEvidenceStore;
use ef_core::{ChatId, IdempotencyKey, PhysicianId, PracticeId, WorkspaceId};
use ef_harness::{AgentTool, ToolCall, ToolError};

#[test]
fn chat_engine_enforces_workspace_and_chat_scope_on_stop_resume_and_submit() {
    let ws_a = WorkspaceId::new("pw-a").expect("ws a");
    let ws_b = WorkspaceId::new("pw-b").expect("ws b");
    let chat_a = ChatId::new("chat-a").expect("chat a");
    let chat_b = ChatId::new("chat-b").expect("chat b");

    let mut engine = ChatEngine::new(RetryBackoffMode::DeterministicTest);
    let submitted = engine
        .execute_command(
            CommandEnvelope {
                idempotency_key: IdempotencyKey::new("k-submit-a").expect("key"),
                command: CommandPayload::MessageSubmit(SubmitMessagePayload {
                    patient_workspace_id: ws_a.clone(),
                    chat_id: chat_a.clone(),
                    text: "Check potassium trend.".to_owned(),
                    physician_time_zone: "UTC".to_owned(),
                    delivery: None,
                }),
            },
            100,
        )
        .expect("submit in workspace A");

    // Cross-workspace stop must fail with NotFound (404 non-disclosure).
    let cross_stop = engine.execute_command(
        CommandEnvelope {
            idempotency_key: IdempotencyKey::new("k-cross-stop").expect("key"),
            command: CommandPayload::WorkStop(StopWorkPayload {
                patient_workspace_id: ws_b.clone(),
                chat_id: chat_b.clone(),
                work_item_id: submitted.work_item_id.clone(),
            }),
        },
        101,
    );
    assert!(matches!(cross_stop, Err(ChatCommandError::NotFound { .. })));

    // Same-workspace stop succeeds and exposes a resume handle.
    engine
        .execute_command(
            CommandEnvelope {
                idempotency_key: IdempotencyKey::new("k-stop-a").expect("key"),
                command: CommandPayload::WorkStop(StopWorkPayload {
                    patient_workspace_id: ws_a.clone(),
                    chat_id: chat_a.clone(),
                    work_item_id: submitted.work_item_id.clone(),
                }),
            },
            102,
        )
        .expect("owner stop succeeds");

    let resume_run = match &engine.exchange(&submitted.work_item_id).expect("ex").answer {
        AnswerState::Stopped {
            resume: Some(handle),
        } => handle.expected_run_id.clone(),
        other => panic!("expected Stopped with resume handle, got {other:?}"),
    };

    // Submitting a message in Workspace B must NOT clear Workspace A's resume handle.
    engine
        .execute_command(
            CommandEnvelope {
                idempotency_key: IdempotencyKey::new("k-submit-b").expect("key"),
                command: CommandPayload::MessageSubmit(SubmitMessagePayload {
                    patient_workspace_id: ws_b.clone(),
                    chat_id: chat_b.clone(),
                    text: "Unrelated patient question.".to_owned(),
                    physician_time_zone: "UTC".to_owned(),
                    delivery: None,
                }),
            },
            103,
        )
        .expect("submit in workspace B");
    assert!(matches!(
        engine.exchange(&submitted.work_item_id).expect("ex").answer,
        AnswerState::Stopped { resume: Some(_) }
    ));

    // Cross-workspace resume must fail with NotFound (404 non-disclosure).
    let cross_resume = engine.execute_command(
        CommandEnvelope {
            idempotency_key: IdempotencyKey::new("k-cross-resume").expect("key"),
            command: CommandPayload::WorkResume(ResumeWorkPayload {
                patient_workspace_id: ws_b,
                chat_id: chat_b,
                work_item_id: submitted.work_item_id.clone(),
                expected_run_id: resume_run.clone(),
            }),
        },
        104,
    );
    assert!(matches!(
        cross_resume,
        Err(ChatCommandError::NotFound { .. })
    ));

    // Owner resume still succeeds.
    engine
        .execute_command(
            CommandEnvelope {
                idempotency_key: IdempotencyKey::new("k-resume-a").expect("key"),
                command: CommandPayload::WorkResume(ResumeWorkPayload {
                    patient_workspace_id: ws_a,
                    chat_id: chat_a,
                    work_item_id: submitted.work_item_id,
                    expected_run_id: resume_run,
                }),
            },
            105,
        )
        .expect("owner resume succeeds");
}

#[test]
fn read_records_tool_denies_access_even_with_empty_source_keys() {
    let store = WorkspaceEvidenceStore::new();
    let tool = ReadRecordsTool {
        practice_id: PracticeId::new("prac-a").expect("prac"),
        physician_id: PhysicianId::new("phys-a").expect("phys"),
        store: &store,
    };
    let call = ToolCall {
        call_id: "call-1".to_owned(),
        tool_name: "read_records".to_owned(),
        workspace_id: WorkspaceId::new("pw-other").expect("ws"),
        arguments: serde_json::json!({ "source_keys": [] }),
    };
    assert!(matches!(
        tool.execute(&call),
        Err(ToolError::AccessDenied { .. })
    ));
}

#[test]
fn email_address_parse_rejects_malformed_at_shapes() {
    for bad in ["@", "local@", "@domain.org", "a@b@c.org", "   "] {
        assert_eq!(
            EmailAddress::parse(bad),
            Err(AuthError::BlankOrMalformedCredentials)
        );
    }
    assert_eq!(
        EmailAddress::parse(" Dr.A@Example.ORG ")
            .expect("valid")
            .as_str(),
        "dr.a@example.org"
    );
}
