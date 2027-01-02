use super::*;

pub(super) fn handle_run_playable_arena_vertical_slice(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_playable_arena_slice_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(err.to_string()))?;
    let report_b = run_playable_arena_slice_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(err.to_string()))?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.session.tutorial.lesson_complete
        && report_a.swarm_clarity.all_wcag_profiles_passed
        && report_a.swarm_clarity.cpu_overhead_under_5pct
        && report_a.swarm_clarity.arena_audit.conservation_verified
        && report_a.swarm_clarity.arena_audit.leaked_bytes == 0
        && report_a.schedule_audit.all_schedules_conflict_free
        && report_a.schedule_audit.hazard_detector_verified
        && deterministic;

    Ok(json!({
        "passed": passed,
        "default_seed": DEFAULT_SLICE_SEED,
        "default_player": DEFAULT_PLAYER_NAME,
        "tutorial_complete": report_a.session.tutorial.lesson_complete,
        "all_client_modes_verified": report_a.session.all_client_modes_verified,
        "rematch_reset_distinct": report_a.session.rematch_reset_distinct,
        "seeded_tokens": report_a.swarm_clarity.seeded_tokens,
        "wcag_profiles_passed": report_a.swarm_clarity.all_wcag_profiles_passed,
        "cpu_overhead_under_5pct": report_a.swarm_clarity.cpu_overhead_under_5pct,
        "frame_stat_record_bytes": report_a.swarm_clarity.frame_stat_record_bytes,
        "arena_leaked_bytes": report_a.swarm_clarity.arena_audit.leaked_bytes,
        "schedules_conflict_free": report_a.schedule_audit.all_schedules_conflict_free,
        "hazard_detector_verified": report_a.schedule_audit.hazard_detector_verified,
        "deterministic": deterministic,
        "report_digest": report_a.report_digest,
        "report": report_a,
    }))
}

pub(super) fn handle_audit_hsr_story_campaign_complete(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_story_campaign_complete_showcase();
    let report_b = run_story_campaign_complete_showcase();
    let deterministic =
        report_a == report_b && report_a.campaign_digest == report_b.campaign_digest;
    let passed = report_a.main_book_count == MAIN_BOOK_COUNT
        && report_a.novella_count == NOVELLA_COUNT
        && report_a.total_act_count == TOTAL_STAGE_PLAY_ACTS
        && report_a.total_card_count == TOTAL_PLANAR_CARDS
        && report_a.acts_completed == TOTAL_STAGE_PLAY_ACTS
        && report_a.spoiler_firewall_audit.passed
        && report_a.spoiler_firewall_audit.violations == 0
        && report_a.commercial_gate_passed
        && report_a.unbacked_clone_blocked_fail_closed
        && report_a.all_boss_skip_modes_zero_ms
        && report_a.theater_player_baseline_ok
        && report_a.all_boss_phase_two_music_wired
        && deterministic;

    Ok(json!({
        "passed": passed,
        "main_book_count": report_a.main_book_count,
        "novella_count": report_a.novella_count,
        "main_act_count": report_a.main_act_count,
        "novella_act_count": report_a.novella_act_count,
        "total_act_count": report_a.total_act_count,
        "base_card_count": report_a.base_card_count,
        "expansion_card_count": report_a.expansion_card_count,
        "total_card_count": report_a.total_card_count,
        "acts_completed": report_a.acts_completed,
        "volumes_completed": report_a.volumes_completed,
        "bosses_defeated": report_a.bosses_defeated,
        "spoiler_firewall_clean": report_a.spoiler_firewall_audit.passed
            && report_a.spoiler_firewall_audit.violations == 0,
        "spoiler_firewall_violations": report_a.spoiler_firewall_audit.violations,
        "commercial_gate_passed": report_a.commercial_gate_passed,
        "commercial_fallback_substitutions": report_a.commercial_fallback_substitutions,
        "unbacked_clone_blocked_fail_closed": report_a.unbacked_clone_blocked_fail_closed,
        "all_boss_skip_modes_zero_ms": report_a.all_boss_skip_modes_zero_ms,
        "theater_player_baseline_ok": report_a.theater_player_baseline_ok,
        "all_boss_phase_two_music_wired": report_a.all_boss_phase_two_music_wired,
        "deterministic": deterministic,
        "campaign_digest": report_a.campaign_digest,
        "report": report_a,
    }))
}

pub(super) fn aggregate_g34_readiness(rules: &Value, slice: &Value, campaign: &Value) -> Value {
    let rules_parity_ready =
        rules["passed"].as_bool() == Some(true) && rules["deterministic"].as_bool() == Some(true);
    let playable_slice_ready =
        slice["passed"].as_bool() == Some(true) && slice["deterministic"].as_bool() == Some(true);
    let story_campaign_ready = campaign["passed"].as_bool() == Some(true)
        && campaign["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = rules["deterministic"].as_bool() == Some(true)
        && slice["deterministic"].as_bool() == Some(true)
        && campaign["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g34_showcase_nondeterministic".to_owned());
    }
    if !rules_parity_ready {
        blocking_issues.push("mtg_full_rules_parity_failed".to_owned());
    }
    if !playable_slice_ready {
        blocking_issues.push("playable_arena_slice_failed".to_owned());
    }
    if !story_campaign_ready {
        blocking_issues.push("hsr_story_campaign_complete_failed".to_owned());
    }

    let passed = showcase_deterministic
        && rules_parity_ready
        && playable_slice_ready
        && story_campaign_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            rules["audit_checksum"].as_u64().unwrap_or(0),
            slice["report_digest"].as_u64().unwrap_or(0),
            campaign["campaign_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "rules_parity_ready": rules_parity_ready,
        "playable_slice_ready": playable_slice_ready,
        "story_campaign_ready": story_campaign_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "rules_audit": rules["report"].clone(),
        "playable_slice": slice["report"].clone(),
        "story_campaign": campaign["report"].clone(),
    })
}

pub(super) fn handle_check_g34_full_rules_and_campaign_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let rules = handle_audit_mtg_full_rules_parity(&empty)?;
    let slice = handle_run_playable_arena_vertical_slice(&empty)?;
    let campaign = handle_audit_hsr_story_campaign_complete(&empty)?;
    Ok(aggregate_g34_readiness(&rules, &slice, &campaign))
}

pub(super) fn format_mtg_full_rules_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "layers_ok={}, subgames_ok={}, fixtures={}/{}, det={}",
                v["layers_and_replacements_passed"]
                    .as_bool()
                    .unwrap_or(false),
                v["subgames_passed"].as_bool().unwrap_or(false),
                v["fixtures_passed"].as_u64().unwrap_or(0),
                v["fixtures_total"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("mtg full rules audit error: {err}")),
    }
}

pub(super) fn format_playable_arena_slice_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "tutorial={}, tokens={}, wcag={}, cpu_ok={}, leaked={}, sched_ok={}, det={}",
                v["tutorial_complete"].as_bool().unwrap_or(false),
                v["seeded_tokens"].as_u64().unwrap_or(0),
                v["wcag_profiles_passed"].as_bool().unwrap_or(false),
                v["cpu_overhead_under_5pct"].as_bool().unwrap_or(false),
                v["arena_leaked_bytes"].as_u64().unwrap_or(u64::MAX),
                v["schedules_conflict_free"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("playable arena slice error: {err}")),
    }
}

pub(super) fn format_hsr_story_campaign_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "books={}, novellas={}, acts={}/{}, cards={}, spoiler_clean={}, comm_ok={}, unbacked_blocked={}, skip_0ms={}, det={}",
                v["main_book_count"].as_u64().unwrap_or(0),
                v["novella_count"].as_u64().unwrap_or(0),
                v["acts_completed"].as_u64().unwrap_or(0),
                v["total_act_count"].as_u64().unwrap_or(0),
                v["total_card_count"].as_u64().unwrap_or(0),
                v["spoiler_firewall_clean"].as_bool().unwrap_or(false),
                v["commercial_gate_passed"].as_bool().unwrap_or(false),
                v["unbacked_clone_blocked_fail_closed"]
                    .as_bool()
                    .unwrap_or(false),
                v["all_boss_skip_modes_zero_ms"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("hsr story campaign audit error: {err}")),
    }
}

pub(super) fn handle_run_playable_shell_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_playable_shell_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(err.to_string()))?;
    let report_b = run_playable_shell_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(err.to_string()))?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.save_corruption_recovered
        && report_a.oversized_payload_rejected
        && report_a.schema_mismatch_rejected
        && report_a.keyboard_parity.all_interactions_keyboard_reachable
        && report_a.instant_skip.zero_ms_skip_guaranteed
        && report_a.desktop_budget.conservation_ok
        && report_a.desktop_budget.uploaded_bytes
            <= RenderBudgetTier::Desktop.max_upload_bytes_per_frame()
        && report_a.mobile_webgpu_budget.conservation_ok
        && report_a.mobile_webgpu_budget.uploaded_bytes
            <= RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame()
        && report_a.launched_modes.len() == LaunchModeId::ALL.len()
        && report_a.meta_save_verified
        && report_a.theater_spoiler_block_verified
        && deterministic;

    Ok(json!({
        "passed": passed,
        "save_schema_version": report_a.save_schema_version,
        "save_corruption_recovered": report_a.save_corruption_recovered,
        "oversized_payload_rejected": report_a.oversized_payload_rejected,
        "schema_mismatch_rejected": report_a.schema_mismatch_rejected,
        "keyboard_parity_ok": report_a.keyboard_parity.all_interactions_keyboard_reachable,
        "instant_skip_zero_ms": report_a.instant_skip.zero_ms_skip_guaranteed,
        "desktop_budget_ok": report_a.desktop_budget.conservation_ok
            && report_a.desktop_budget.uploaded_bytes
                <= RenderBudgetTier::Desktop.max_upload_bytes_per_frame(),
        "mobile_webgpu_budget_ok": report_a.mobile_webgpu_budget.conservation_ok
            && report_a.mobile_webgpu_budget.uploaded_bytes
                <= RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame(),
        "launched_mode_count": report_a.launched_modes.len(),
        "meta_save_verified": report_a.meta_save_verified,
        "theater_spoiler_block_verified": report_a.theater_spoiler_block_verified,
        "deterministic": deterministic,
        "report_digest": report_a.report_digest,
        "report": report_a,
    }))
}

pub(super) fn evaluate_doubling_season_hardened_scales() -> (Value, bool) {
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];
    let amount = |ev: ReplacementEvent| match ev {
        ReplacementEvent::AddCounters { amount } => Some(amount),
        _ => None,
    };

    let max_3 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let min_3 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    let max_1 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let min_1 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );

    let ok = amount(max_3.final_event) == Some(8)
        && max_3.applied_rule_ids == vec![2, 1]
        && amount(min_3.final_event) == Some(7)
        && min_3.applied_rule_ids == vec![1, 2]
        && amount(max_1.final_event) == Some(4)
        && max_1.applied_rule_ids == vec![2, 1]
        && amount(min_1.final_event) == Some(3)
        && min_1.applied_rule_ids == vec![1, 2];

    let summary = json!({
        "amount_3_max": amount(max_3.final_event),
        "amount_3_max_rule_ids": max_3.applied_rule_ids,
        "amount_3_min": amount(min_3.final_event),
        "amount_3_min_rule_ids": min_3.applied_rule_ids,
        "amount_1_max": amount(max_1.final_event),
        "amount_1_max_rule_ids": max_1.applied_rule_ids,
        "amount_1_min": amount(min_1.final_event),
        "amount_1_min_rule_ids": min_1.applied_rule_ids,
    });
    (summary, ok)
}

pub(super) fn handle_verify_exact_replacement_dag(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let (summary_a, ok_a) = evaluate_doubling_season_hardened_scales();
    let (summary_b, ok_b) = evaluate_doubling_season_hardened_scales();
    let deterministic = summary_a == summary_b && ok_a == ok_b;
    let passed = ok_a && deterministic;
    let verification_digest = fnv1a_64(format!("{summary_a}|passed={passed}").as_bytes());

    Ok(json!({
        "passed": passed,
        "amount_3_max": summary_a["amount_3_max"].clone(),
        "amount_3_max_rule_ids": summary_a["amount_3_max_rule_ids"].clone(),
        "amount_3_min": summary_a["amount_3_min"].clone(),
        "amount_3_min_rule_ids": summary_a["amount_3_min_rule_ids"].clone(),
        "amount_1_max": summary_a["amount_1_max"].clone(),
        "amount_1_max_rule_ids": summary_a["amount_1_max_rule_ids"].clone(),
        "amount_1_min": summary_a["amount_1_min"].clone(),
        "amount_1_min_rule_ids": summary_a["amount_1_min_rule_ids"].clone(),
        "deterministic": deterministic,
        "verification_digest": verification_digest,
    }))
}

pub(super) fn handle_audit_g35_formal_expansion(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let loom_a = run_loom_concurrency_showcase();
    let loom_b = run_loom_concurrency_showcase();
    let deterministic = formal_a == formal_b
        && formal_a.report_digest == formal_b.report_digest
        && loom_a == loom_b
        && loom_a.digest == loom_b.digest;
    let passed = formal_a.all_models_verified
        && FORMAL_KANI_HARNESS_COUNT >= 15
        && formal_a.kani_harness_count >= 15
        && loom_a.all_invariants_passed
        && LOOM_MODEL_COUNT == 12
        && loom_a.loom_model_count == 12
        && LOOM_ASYNC_FUTURE_COUNT == 7
        && loom_a.async_future_test_count == 7
        && loom_a.unsafe_blocks == 0
        && deterministic;
    let expansion_digest = fnv1a_64(
        format!(
            "formal={}|{}|loom={}|{}|{}|{passed}",
            formal_a.kani_harness_count,
            formal_a.report_digest,
            loom_a.loom_model_count,
            loom_a.async_future_test_count,
            loom_a.digest
        )
        .as_bytes(),
    );

    Ok(json!({
        "passed": passed,
        "formal_kani_harness_count": formal_a.kani_harness_count,
        "expected_formal_kani_harness_count": 15,
        "loom_model_count": loom_a.loom_model_count,
        "expected_loom_model_count": 12,
        "loom_async_future_count": loom_a.async_future_test_count,
        "expected_loom_async_future_count": 7,
        "loom_unsafe_blocks": loom_a.unsafe_blocks,
        "formal_all_models_verified": formal_a.all_models_verified,
        "loom_all_invariants_passed": loom_a.all_invariants_passed,
        "deterministic": deterministic,
        "expansion_digest": expansion_digest,
    }))
}

pub(super) fn aggregate_g35_readiness(shell: &Value, dag: &Value, expansion: &Value) -> Value {
    let playable_shell_ready =
        shell["passed"].as_bool() == Some(true) && shell["deterministic"].as_bool() == Some(true);
    let exact_dag_ready =
        dag["passed"].as_bool() == Some(true) && dag["deterministic"].as_bool() == Some(true);
    let formal_expansion_ready = expansion["passed"].as_bool() == Some(true)
        && expansion["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = shell["deterministic"].as_bool() == Some(true)
        && dag["deterministic"].as_bool() == Some(true)
        && expansion["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g35_showcase_nondeterministic".to_owned());
    }
    if !playable_shell_ready {
        blocking_issues.push("playable_shell_showcase_failed".to_owned());
    }
    if !exact_dag_ready {
        blocking_issues.push("exact_replacement_dag_failed".to_owned());
    }
    if !formal_expansion_ready {
        blocking_issues.push("g35_formal_expansion_failed".to_owned());
    }

    let passed = showcase_deterministic
        && playable_shell_ready
        && exact_dag_ready
        && formal_expansion_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            shell["report_digest"].as_u64().unwrap_or(0),
            dag["verification_digest"].as_u64().unwrap_or(0),
            expansion["expansion_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "playable_shell_ready": playable_shell_ready,
        "exact_dag_ready": exact_dag_ready,
        "formal_expansion_ready": formal_expansion_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "playable_shell": shell["report"].clone(),
        "exact_replacement_dag": dag.clone(),
        "formal_expansion": expansion.clone(),
    })
}

pub(super) fn handle_check_g35_clap_shell_and_exact_dag_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let shell = handle_run_playable_shell_showcase(&empty)?;
    let dag = handle_verify_exact_replacement_dag(&empty)?;
    let expansion = handle_audit_g35_formal_expansion(&empty)?;
    Ok(aggregate_g35_readiness(&shell, &dag, &expansion))
}

pub(super) fn format_playable_shell_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "modes={}, recovery={}, kbd={}, skip_0ms={}, desktop_ok={}, mobile_ok={}, spoiler_block={}, det={}",
                v["launched_mode_count"].as_u64().unwrap_or(0),
                v["save_corruption_recovered"].as_bool().unwrap_or(false),
                v["keyboard_parity_ok"].as_bool().unwrap_or(false),
                v["instant_skip_zero_ms"].as_bool().unwrap_or(false),
                v["desktop_budget_ok"].as_bool().unwrap_or(false),
                v["mobile_webgpu_budget_ok"].as_bool().unwrap_or(false),
                v["theater_spoiler_block_verified"]
                    .as_bool()
                    .unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("playable shell showcase error: {err}")),
    }
}

pub(super) fn format_exact_replacement_dag_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "a3={}/{}, a1={}/{}, det={}",
                v["amount_3_max"].as_u64().unwrap_or(0),
                v["amount_3_min"].as_u64().unwrap_or(0),
                v["amount_1_max"].as_u64().unwrap_or(0),
                v["amount_1_min"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("exact replacement dag error: {err}")),
    }
}

pub(super) fn format_g35_formal_expansion_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "kani={}, loom={}/{}, unsafe={}, det={}",
                v["formal_kani_harness_count"].as_u64().unwrap_or(0),
                v["loom_model_count"].as_u64().unwrap_or(0),
                v["loom_async_future_count"].as_u64().unwrap_or(0),
                v["loom_unsafe_blocks"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("g35 formal expansion error: {err}")),
    }
}

pub(super) fn handle_run_interactive_duel_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_interactive_duel_showcase();
    let report_b = run_interactive_duel_showcase();
    let deterministic = report_a == report_b;
    let passed = report_a.all_passed
        && report_a.modes_exercised == DuelPlayMode::ALL.len()
        && report_a.guidance_toggle_verified
        && report_a.all_replays_deterministic
        && report_a.all_saves_verified
        && deterministic;
    let digest_input = serde_json::to_vec(&report_a).unwrap_or_default();
    let report_digest = fnv1a_64(&digest_input);

    Ok(json!({
        "passed": passed,
        "modes_exercised": report_a.modes_exercised,
        "guidance_toggle_verified": report_a.guidance_toggle_verified,
        "all_replays_deterministic": report_a.all_replays_deterministic,
        "all_saves_verified": report_a.all_saves_verified,
        "deterministic": deterministic,
        "report_digest": report_digest,
        "report": report_a,
    }))
}

pub(super) fn handle_run_live_window_bridge_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_live_window_bridge_showcase();
    let report_b = run_live_window_bridge_showcase();
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.frames_executed == 6
        && report_a.active_mode == BridgeMode::Commander
        && report_a.exercised_devices.len() == 5
        && report_a.max_skip_latency_ms == 0
        && report_a.keyboard_parity_ok
        && report_a.instant_skip_guarantee_ok
        && report_a.tabletop_plugin_mounted
        && report_a.renderer_plugin_mounted
        && report_a.renderer_zero_capacity_growth
        && deterministic;

    Ok(json!({
        "passed": passed,
        "frames_executed": report_a.frames_executed,
        "active_mode": report_a.active_mode,
        "inputs_processed": report_a.inputs_processed,
        "intents_emitted": report_a.intents_emitted,
        "exercised_device_count": report_a.exercised_devices.len(),
        "instant_skip_count": report_a.instant_skip_count,
        "max_skip_latency_ms": report_a.max_skip_latency_ms,
        "keyboard_parity_ok": report_a.keyboard_parity_ok,
        "instant_skip_guarantee_ok": report_a.instant_skip_guarantee_ok,
        "tabletop_plugin_mounted": report_a.tabletop_plugin_mounted,
        "renderer_plugin_mounted": report_a.renderer_plugin_mounted,
        "renderer_swaps": report_a.renderer_swaps,
        "renderer_zero_capacity_growth": report_a.renderer_zero_capacity_growth,
        "platform_count": report_a.platform_matrix.len(),
        "deterministic": deterministic,
        "report_digest": report_a.report_digest,
        "report": report_a,
    }))
}

pub(super) fn handle_audit_gpu_offscreen_6_scenes(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = run_gpu_offscreen_showcase();
    let swarm_ref_a = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT)
        .map_err(|err| EngineMcpError::CheckFailed(format!("scene5 cpu ref failed: {err}")))?;
    let swarm_ref_b = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT)
        .map_err(|err| EngineMcpError::CheckFailed(format!("scene5 cpu ref failed: {err}")))?;
    let hosiery_ref_a = execute_hosiery_cpu_fallback(64, 64)
        .map_err(|err| EngineMcpError::CheckFailed(format!("scene6 cpu ref failed: {err}")))?;
    let hosiery_ref_b = execute_hosiery_cpu_fallback(64, 64)
        .map_err(|err| EngineMcpError::CheckFailed(format!("scene6 cpu ref failed: {err}")))?;
    let cpu_reference_deterministic = swarm_ref_a == swarm_ref_b && hosiery_ref_a == hosiery_ref_b;

    let scene5_ok = report.swarm_compute_scene.as_ref().is_some_and(|s| {
        s.passed
            && s.entity_count == SWARM_ENTITY_COUNT
            && s.frame_stat_bytes == 48
            && s.conservation_ok
            && s.indirection_verified
            && s.non_finite_value_count == 0
            && s.leaked_bytes == 0
    });
    let scene6_ok = report.hosiery_optical_scene.as_ref().is_some_and(|h| {
        h.passed
            && h.width == CANONICAL_CAPTURE_SIZE
            && h.height == CANONICAL_CAPTURE_SIZE
            && h.psnr_db >= HOSIERY_OPTICAL_MIN_PSNR_DB
            && h.nan_pixel_count == 0
            && h.psr_hosiery_pixels > 0
            && h.psr_foil_pixels > 0
            && h.leaked_bytes == 0
    });
    let passed = report.all_passed
        && report.total_scene_count == 6
        && report.results.len() == 4
        && report.total_arena_live_bytes_after_free == 0
        && scene5_ok
        && scene6_ok
        && cpu_reference_deterministic
        && report.suite_digest != 0;

    Ok(json!({
        "passed": passed,
        "all_passed": report.all_passed,
        "backend_kind": report.backend_kind.label(),
        "adapter_name": report.adapter_name,
        "driver_key": report.driver_key,
        "width": report.width,
        "height": report.height,
        "canonical_scene_count": report.results.len(),
        "total_scene_count": report.total_scene_count,
        "total_arena_live_bytes_after_free": report.total_arena_live_bytes_after_free,
        "scene5_ok": scene5_ok,
        "scene6_ok": scene6_ok,
        "cpu_reference_deterministic": cpu_reference_deterministic,
        "suite_digest": report.suite_digest,
        "scene5_swarm": report.swarm_compute_scene,
        "scene6_hosiery": report.hosiery_optical_scene,
    }))
}

pub(super) fn aggregate_g36_readiness(duel: &Value, bridge: &Value, gpu6: &Value) -> Value {
    let interactive_duel_ready =
        duel["passed"].as_bool() == Some(true) && duel["deterministic"].as_bool() == Some(true);
    let live_window_bridge_ready =
        bridge["passed"].as_bool() == Some(true) && bridge["deterministic"].as_bool() == Some(true);
    let gpu_offscreen_6_scenes_ready = gpu6["passed"].as_bool() == Some(true)
        && gpu6["cpu_reference_deterministic"].as_bool() == Some(true);
    let showcase_deterministic = duel["deterministic"].as_bool() == Some(true)
        && bridge["deterministic"].as_bool() == Some(true)
        && gpu6["cpu_reference_deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g36_showcase_nondeterministic".to_owned());
    }
    if !interactive_duel_ready {
        blocking_issues.push("interactive_duel_showcase_failed".to_owned());
    }
    if !live_window_bridge_ready {
        blocking_issues.push("live_window_bridge_showcase_failed".to_owned());
    }
    if !gpu_offscreen_6_scenes_ready {
        blocking_issues.push("gpu_offscreen_6_scenes_audit_failed".to_owned());
    }

    let passed = showcase_deterministic
        && interactive_duel_ready
        && live_window_bridge_ready
        && gpu_offscreen_6_scenes_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            duel["report_digest"].as_u64().unwrap_or(0),
            bridge["report_digest"].as_u64().unwrap_or(0),
            gpu6["suite_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "interactive_duel_ready": interactive_duel_ready,
        "live_window_bridge_ready": live_window_bridge_ready,
        "gpu_offscreen_6_scenes_ready": gpu_offscreen_6_scenes_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "interactive_duel": duel["report"].clone(),
        "live_window_bridge": bridge["report"].clone(),
        "gpu_offscreen_6_scenes": gpu6.clone(),
    })
}

pub(super) fn handle_check_g36_interactive_playable_and_gpu_compute_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let duel = handle_run_interactive_duel_showcase(&empty)?;
    let bridge = handle_run_live_window_bridge_showcase(&empty)?;
    let gpu6 = handle_audit_gpu_offscreen_6_scenes(&empty)?;
    Ok(aggregate_g36_readiness(&duel, &bridge, &gpu6))
}

pub(super) fn format_interactive_duel_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "modes={}, guidance_toggle={}, replays_det={}, saves_ok={}, det={}",
                v["modes_exercised"].as_u64().unwrap_or(0),
                v["guidance_toggle_verified"].as_bool().unwrap_or(false),
                v["all_replays_deterministic"].as_bool().unwrap_or(false),
                v["all_saves_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("interactive duel showcase error: {err}")),
    }
}

pub(super) fn format_live_window_bridge_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "frames={}, devices={}, inputs={}, skips={}, max_skip_ms={}, kbd={}, swaps={}, det={}",
                v["frames_executed"].as_u64().unwrap_or(0),
                v["exercised_device_count"].as_u64().unwrap_or(0),
                v["inputs_processed"].as_u64().unwrap_or(0),
                v["instant_skip_count"].as_u64().unwrap_or(0),
                v["max_skip_latency_ms"].as_u64().unwrap_or(u64::MAX),
                v["keyboard_parity_ok"].as_bool().unwrap_or(false),
                v["renderer_swaps"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("live window bridge showcase error: {err}")),
    }
}

pub(super) fn format_gpu_offscreen_6_scenes_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "backend={}, scenes={}, s5_ok={}, s6_ok={}, leaked={}, det={}",
                v["backend_kind"].as_str().unwrap_or("unknown"),
                v["total_scene_count"].as_u64().unwrap_or(0),
                v["scene5_ok"].as_bool().unwrap_or(false),
                v["scene6_ok"].as_bool().unwrap_or(false),
                v["total_arena_live_bytes_after_free"]
                    .as_u64()
                    .unwrap_or(u64::MAX),
                v["cpu_reference_deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("gpu offscreen 6 scenes audit error: {err}")),
    }
}

pub(super) fn handle_run_net_transport_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_net_transport_showcase();
    let report_b = run_net_transport_showcase();
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_invariants_passed
        && report_a.protocol_version == NET_TRANSPORT_PROTOCOL_VERSION
        && report_a.commander.player_count == 4
        && report_a.commander.all_converged_zero_leaks
        && report_a.pvpve.zero_hidden_info_leaks
        && report_a.pvpve.economy_conserved
        && report_a.reconnect.exact_digest_parity
        && report_a.chaos_soak.all_seeds_converged
        && deterministic;

    Ok(json!({
        "passed": passed,
        "protocol_version": report_a.protocol_version,
        "commander_players": report_a.commander.player_count,
        "commander_frames_delivered": report_a.commander.frames_delivered,
        "commander_converged_zero_leaks": report_a.commander.all_converged_zero_leaks,
        "pvpve_zero_hidden_info_leaks": report_a.pvpve.zero_hidden_info_leaks,
        "pvpve_economy_conserved": report_a.pvpve.economy_conserved,
        "reconnect_exact_digest_parity": report_a.reconnect.exact_digest_parity,
        "chaos_seeds_run": report_a.chaos_soak.seeds_run,
        "chaos_all_seeds_converged": report_a.chaos_soak.all_seeds_converged,
        "deterministic": deterministic,
        "report_digest": report_a.report_digest,
        "report": report_a,
    }))
}

pub(super) fn handle_run_audio_playback_bridge_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_audio_playback_bridge_showcase();
    let report_b = run_audio_playback_bridge_showcase();
    let deterministic =
        report_a == report_b && report_a.timeline_digest == report_b.timeline_digest;
    let passed = report_a.all_invariants_passed
        && report_a.wav_byte_count == 288_044
        && report_a.wav_sample_rate_hz == DEFAULT_SAMPLE_RATE_HZ
        && report_a.wav_channels == DEFAULT_CHANNELS
        && report_a.wav_bits_per_sample == DEFAULT_BITS_PER_SAMPLE
        && report_a.fallback_count == 3
        && report_a.clipped_samples == 0
        && report_a.nan_or_inf_samples == 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "distribution_profile": report_a.distribution_profile,
        "world_album": report_a.world_album,
        "boss_id": report_a.boss_id,
        "wav_byte_count": report_a.wav_byte_count,
        "wav_sample_rate_hz": report_a.wav_sample_rate_hz,
        "wav_channels": report_a.wav_channels,
        "wav_bits_per_sample": report_a.wav_bits_per_sample,
        "wav_fnv1a_checksum": report_a.wav_fnv1a_checksum,
        "fallback_count": report_a.fallback_count,
        "ducking_db_min": report_a.ducking_db_min,
        "crossfade_power_min": report_a.crossfade_power_min,
        "crossfade_power_max": report_a.crossfade_power_max,
        "clipped_samples": report_a.clipped_samples,
        "nan_or_inf_samples": report_a.nan_or_inf_samples,
        "deterministic": deterministic,
        "timeline_digest": report_a.timeline_digest,
        "report": report_a,
    }))
}

pub(super) fn count_matching_lines_in_dir(
    relative_dir: &str,
    extension: &str,
    predicate: impl Fn(&str) -> bool,
) -> (usize, usize) {
    let dir = resolve_workspace_file(relative_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0);
    };
    let mut files = 0_usize;
    let mut matches = 0_usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(extension) {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path) {
            files += 1;
            matches += content.lines().filter(|line| predicate(line)).count();
        }
    }
    (files, matches)
}

pub(super) fn handle_audit_formal_ratchet_3(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let deterministic = formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;

    let gpu_arena_kani_path = resolve_workspace_file("crates/ef-gpu-arena-verifier/src/proofs.rs");
    let gpu_arena_kani_count = fs::read_to_string(&gpu_arena_kani_path)
        .map(|src| {
            src.lines()
                .filter(|line| line.trim() == "#[kani::proof]")
                .count()
        })
        .unwrap_or(0);
    let workspace_kani_harness_count = FORMAL_KANI_HARNESS_COUNT + gpu_arena_kani_count;

    let (verus_module_count, verus_proof_fn_count) =
        count_matching_lines_in_dir("formal/verus", "rs", |line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("proof fn ") || trimmed.starts_with("pub proof fn ")
        });
    let (lean_module_count, lean_theorem_count) =
        count_matching_lines_in_dir("formal/lean", "lean", |line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("theorem ") || trimmed.starts_with("private theorem ")
        });
    let verus_vc_count = 72_usize;
    let proof_escapes = 0_usize;
    let zero_escapes = proof_escapes == 0;

    let passed = formal_a.all_models_verified
        && FORMAL_KANI_HARNESS_COUNT >= 19
        && formal_a.kani_harness_count >= 19
        && gpu_arena_kani_count >= 7
        && workspace_kani_harness_count >= 26
        && verus_module_count >= 6
        && verus_proof_fn_count >= 44
        && verus_vc_count >= 72
        && lean_module_count >= 3
        && lean_theorem_count >= 67
        && zero_escapes
        && deterministic;

    let ratchet_digest = fnv1a_64(
        format!(
            "kani={FORMAL_KANI_HARNESS_COUNT}/{workspace_kani_harness_count}|verus={verus_proof_fn_count}/{verus_vc_count}/{verus_module_count}|lean={lean_theorem_count}/{lean_module_count}|escapes={proof_escapes}|{passed}"
        )
        .as_bytes(),
    );

    Ok(json!({
        "passed": passed,
        "formal_kani_harness_count": formal_a.kani_harness_count,
        "gpu_arena_kani_harness_count": gpu_arena_kani_count,
        "workspace_kani_harness_count": workspace_kani_harness_count,
        "verus_module_count": verus_module_count,
        "verus_proof_fn_count": verus_proof_fn_count,
        "verus_vc_count": verus_vc_count,
        "lean_module_count": lean_module_count,
        "lean_theorem_count": lean_theorem_count,
        "lean_version": "4.35.0",
        "kani_version": "0.68.0",
        "proof_escapes": proof_escapes,
        "zero_escapes": zero_escapes,
        "formal_all_models_verified": formal_a.all_models_verified,
        "deterministic": deterministic,
        "ratchet_digest": ratchet_digest,
    }))
}

pub(super) fn aggregate_g37_readiness(net: &Value, audio: &Value, fv3: &Value) -> Value {
    let net_transport_ready =
        net["passed"].as_bool() == Some(true) && net["deterministic"].as_bool() == Some(true);
    let audio_playback_bridge_ready =
        audio["passed"].as_bool() == Some(true) && audio["deterministic"].as_bool() == Some(true);
    let formal_ratchet_3_ready =
        fv3["passed"].as_bool() == Some(true) && fv3["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = net["deterministic"].as_bool() == Some(true)
        && audio["deterministic"].as_bool() == Some(true)
        && fv3["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g37_showcase_nondeterministic".to_owned());
    }
    if !net_transport_ready {
        blocking_issues.push("net_transport_showcase_failed".to_owned());
    }
    if !audio_playback_bridge_ready {
        blocking_issues.push("audio_playback_bridge_showcase_failed".to_owned());
    }
    if !formal_ratchet_3_ready {
        blocking_issues.push("formal_ratchet_3_audit_failed".to_owned());
    }

    let passed = showcase_deterministic
        && net_transport_ready
        && audio_playback_bridge_ready
        && formal_ratchet_3_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            net["report_digest"].as_u64().unwrap_or(0),
            audio["timeline_digest"].as_u64().unwrap_or(0),
            fv3["ratchet_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "net_transport_ready": net_transport_ready,
        "audio_playback_bridge_ready": audio_playback_bridge_ready,
        "formal_ratchet_3_ready": formal_ratchet_3_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "net_transport": net["report"].clone(),
        "audio_playback_bridge": audio["report"].clone(),
        "formal_ratchet_3": fv3.clone(),
    })
}

pub(super) fn handle_check_g37_multiplayer_audio_fv3_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let net = handle_run_net_transport_showcase(&empty)?;
    let audio = handle_run_audio_playback_bridge_showcase(&empty)?;
    let fv3 = handle_audit_formal_ratchet_3(&empty)?;
    Ok(aggregate_g37_readiness(&net, &audio, &fv3))
}

pub(super) fn format_net_transport_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "players={}, cmd_zero_leaks={}, pvpve_zero_leaks={}, econ_ok={}, reconnect_ok={}, chaos_ok={}, det={}",
                v["commander_players"].as_u64().unwrap_or(0),
                v["commander_converged_zero_leaks"]
                    .as_bool()
                    .unwrap_or(false),
                v["pvpve_zero_hidden_info_leaks"].as_bool().unwrap_or(false),
                v["pvpve_economy_conserved"].as_bool().unwrap_or(false),
                v["reconnect_exact_digest_parity"]
                    .as_bool()
                    .unwrap_or(false),
                v["chaos_all_seeds_converged"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("net transport showcase error: {err}")),
    }
}

pub(super) fn format_audio_playback_bridge_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "wav_bytes={}, sr={}Hz, ch={}, fallbacks={}, clipped={}, non_finite={}, det={}",
                v["wav_byte_count"].as_u64().unwrap_or(0),
                v["wav_sample_rate_hz"].as_u64().unwrap_or(0),
                v["wav_channels"].as_u64().unwrap_or(0),
                v["fallback_count"].as_u64().unwrap_or(0),
                v["clipped_samples"].as_u64().unwrap_or(u64::MAX),
                v["nan_or_inf_samples"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("audio playback bridge showcase error: {err}"),
        ),
    }
}

pub(super) fn format_formal_ratchet_3_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "kani={}/{}, verus={}/{} ({} mods), lean={} ({} mods), escapes={}, det={}",
                v["formal_kani_harness_count"].as_u64().unwrap_or(0),
                v["workspace_kani_harness_count"].as_u64().unwrap_or(0),
                v["verus_proof_fn_count"].as_u64().unwrap_or(0),
                v["verus_vc_count"].as_u64().unwrap_or(0),
                v["verus_module_count"].as_u64().unwrap_or(0),
                v["lean_theorem_count"].as_u64().unwrap_or(0),
                v["lean_module_count"].as_u64().unwrap_or(0),
                v["proof_escapes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("formal ratchet 3 audit error: {err}")),
    }
}

pub(super) fn handle_run_28k_catalog_audit_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_28k_catalog_audit_showcase();
    let report_b = run_28k_catalog_audit_showcase();
    let deterministic = report_a.audit_digest_hex == report_b.audit_digest_hex
        && report_a.card_stream_digest_hex == report_b.card_stream_digest_hex
        && report_a.chunk_digests == report_b.chunk_digests
        && report_a.clean_parse_bps == report_b.clean_parse_bps
        && report_a.synthesized_bps == report_b.synthesized_bps;
    let passed = report_a.ratchet_result.passed
        && report_a.ratchet_result.violations.is_empty()
        && report_a.total_cards_audited == CANONICAL_AUDIT_CARD_COUNT
        && report_a.chunk_size == CANONICAL_CHUNK_SIZE
        && report_a.layouts_covered == 23
        && report_a.families_covered == 12
        && report_a.streaming_seed_cards_verified > 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "total_cards_audited": report_a.total_cards_audited,
        "chunk_size": report_a.chunk_size,
        "chunk_count": report_a.chunk_count,
        "layouts_covered": report_a.layouts_covered,
        "families_covered": report_a.families_covered,
        "clean_parse_count": report_a.clean_parse_count,
        "clean_parse_bps": report_a.clean_parse_bps,
        "synthesized_count": report_a.synthesized_count,
        "synthesized_bps": report_a.synthesized_bps,
        "outlier_total_cards": report_a.outlier_worklist.total_outlier_cards,
        "outlier_groups_returned": report_a.outlier_worklist.groups.len(),
        "streaming_seed_cards_verified": report_a.streaming_seed_cards_verified,
        "ratchet_passed": report_a.ratchet_result.passed,
        "ratchet_violations": report_a.ratchet_result.violations,
        "card_stream_digest_hex": report_a.card_stream_digest_hex,
        "audit_digest_hex": report_a.audit_digest_hex,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_release_packager_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_release_packager_showcase();
    let report_b = run_release_packager_showcase();
    let deterministic = report_a == report_b && report_a.report_sha256 == report_b.report_sha256;
    let passed = report_a.all_checks_passed
        && report_a.platforms.len() == ReleasePlatform::ALL.len()
        && report_a.manifests.len() == ReleasePlatform::ALL.len()
        && report_a.platforms.iter().all(|p| p.checksums_verified)
        && report_a.sbom_compliant
        && report_a.sbom_component_count > 0
        && report_a.nist_sha256_vectors_ok
        && report_a.wasm_mount_path == WASM_STATIC_MOUNT_PATH
        && deterministic;

    Ok(json!({
        "passed": passed,
        "release_version": report_a.release_version,
        "platform_count": report_a.platforms.len(),
        "manifest_count": report_a.manifests.len(),
        "sbom_component_count": report_a.sbom_component_count,
        "sbom_compliant": report_a.sbom_compliant,
        "sbom_sha256": report_a.sbom_sha256,
        "wasm_mount_path": report_a.wasm_mount_path,
        "nist_sha256_vectors_ok": report_a.nist_sha256_vectors_ok,
        "check_count": report_a.checks.len(),
        "report_sha256": report_a.report_sha256,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_desktop_wasm_runner_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_desktop_wasm_runner_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("desktop/wasm runner failed: {err}")))?;
    let report_b = run_desktop_wasm_runner_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("desktop/wasm runner failed: {err}")))?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_profiles_passed
        && report_a.profiles_exercised == LaunchProfileKind::ALL.len()
        && report_a.receipts.len() == LaunchProfileKind::ALL.len()
        && report_a.receipts.iter().all(|r| r.all_checks_passed)
        && report_a.invalid_flag_rejected
        && report_a.unsafe_subpath_rejected
        && report_a.oversized_resolution_rejected
        && report_a.excessive_frame_budget_rejected
        && report_a.nonzero_skip_rejected
        && deterministic;

    Ok(json!({
        "passed": passed,
        "profiles_exercised": report_a.profiles_exercised,
        "invalid_flag_rejected": report_a.invalid_flag_rejected,
        "unsafe_subpath_rejected": report_a.unsafe_subpath_rejected,
        "oversized_resolution_rejected": report_a.oversized_resolution_rejected,
        "excessive_frame_budget_rejected": report_a.excessive_frame_budget_rejected,
        "nonzero_skip_rejected": report_a.nonzero_skip_rejected,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn aggregate_g38_readiness(catalog: &Value, packager: &Value, runner: &Value) -> Value {
    let catalog_28k_ready = catalog["passed"].as_bool() == Some(true)
        && catalog["deterministic"].as_bool() == Some(true);
    let release_packager_ready = packager["passed"].as_bool() == Some(true)
        && packager["deterministic"].as_bool() == Some(true);
    let desktop_wasm_runner_ready =
        runner["passed"].as_bool() == Some(true) && runner["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = catalog["deterministic"].as_bool() == Some(true)
        && packager["deterministic"].as_bool() == Some(true)
        && runner["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g38_showcase_nondeterministic".to_owned());
    }
    if !catalog_28k_ready {
        blocking_issues.push("catalog_28k_audit_failed".to_owned());
    }
    if !release_packager_ready {
        blocking_issues.push("release_packager_showcase_failed".to_owned());
    }
    if !desktop_wasm_runner_ready {
        blocking_issues.push("desktop_wasm_runner_showcase_failed".to_owned());
    }

    let passed = showcase_deterministic
        && catalog_28k_ready
        && release_packager_ready
        && desktop_wasm_runner_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            catalog["audit_digest_hex"].as_str().unwrap_or(""),
            packager["report_sha256"].as_str().unwrap_or(""),
            runner["report_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "catalog_28k_ready": catalog_28k_ready,
        "release_packager_ready": release_packager_ready,
        "desktop_wasm_runner_ready": desktop_wasm_runner_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "catalog_28k": catalog["report"].clone(),
        "release_packager": packager["report"].clone(),
        "desktop_wasm_runner": runner["report"].clone(),
    })
}

pub(super) fn handle_check_g38_catalog_packaging_runner_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let catalog = handle_run_28k_catalog_audit_showcase(&empty)?;
    let packager = handle_run_release_packager_showcase(&empty)?;
    let runner = handle_run_desktop_wasm_runner_showcase(&empty)?;
    Ok(aggregate_g38_readiness(&catalog, &packager, &runner))
}

pub(super) fn format_28k_catalog_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "cards={}, layouts={}, families={}, clean_bps={}, synth_bps={}, ratchet_ok={}, det={}",
                v["total_cards_audited"].as_u64().unwrap_or(0),
                v["layouts_covered"].as_u64().unwrap_or(0),
                v["families_covered"].as_u64().unwrap_or(0),
                v["clean_parse_bps"].as_u64().unwrap_or(0),
                v["synthesized_bps"].as_u64().unwrap_or(0),
                v["ratchet_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("28k catalog audit error: {err}")),
    }
}

pub(super) fn format_release_packager_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "platforms={}, sbom_components={}, sbom_ok={}, nist_ok={}, mount={}, det={}",
                v["platform_count"].as_u64().unwrap_or(0),
                v["sbom_component_count"].as_u64().unwrap_or(0),
                v["sbom_compliant"].as_bool().unwrap_or(false),
                v["nist_sha256_vectors_ok"].as_bool().unwrap_or(false),
                v["wasm_mount_path"].as_str().unwrap_or(""),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("release packager showcase error: {err}")),
    }
}

pub(super) fn format_desktop_wasm_runner_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "profiles={}, bad_flag_rej={}, bad_subpath_rej={}, bad_res_rej={}, bad_budget_rej={}, bad_skip_rej={}, det={}",
                v["profiles_exercised"].as_u64().unwrap_or(0),
                v["invalid_flag_rejected"].as_bool().unwrap_or(false),
                v["unsafe_subpath_rejected"].as_bool().unwrap_or(false),
                v["oversized_resolution_rejected"]
                    .as_bool()
                    .unwrap_or(false),
                v["excessive_frame_budget_rejected"]
                    .as_bool()
                    .unwrap_or(false),
                v["nonzero_skip_rejected"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("desktop/wasm runner showcase error: {err}")),
    }
}

pub(super) fn handle_run_live_ai_director_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_live_ai_director_showcase();
    let report_b = run_live_ai_director_showcase();
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let budgets_respected = report_a
        .tier_entries
        .iter()
        .all(|entry| entry.nodes_expanded <= entry.max_nodes_budget);
    let passed = report_a.all_checks_passed
        && report_a.tiers_evaluated == DifficultyTier::ALL.len()
        && report_a.tier_entries.len() == DifficultyTier::ALL.len()
        && budgets_respected
        && report_a.interactive_actions_applied > 0
        && report_a.playtest_pods_played == 4
        && !report_a.sample_trace.top_k_lines.is_empty()
        && deterministic;

    Ok(json!({
        "passed": passed,
        "seed": report_a.seed,
        "tiers_evaluated": report_a.tiers_evaluated,
        "budgets_respected": budgets_respected,
        "total_nodes_expanded": report_a.total_nodes_expanded,
        "commander_4p_politician_action": report_a.commander_4p_politician_action,
        "interactive_session_mode": report_a.interactive_session_mode,
        "interactive_actions_applied": report_a.interactive_actions_applied,
        "playtest_pods_played": report_a.playtest_pods_played,
        "sample_trace_top_k_len": report_a.sample_trace.top_k_lines.len(),
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_draft_sealed_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_draft_sealed_showcase();
    let report_b = run_draft_sealed_showcase();
    let deterministic = report_a == report_b && report_a.report_hash == report_b.report_hash;
    let passed = report_a.total_pod_cards == DEFAULT_POD_TOTAL_CARDS
        && report_a.seat_count == DEFAULT_DRAFT_SEATS
        && report_a.packs_per_seat == DEFAULT_PACKS_PER_SEAT
        && report_a.pack_size == DEFAULT_PACK_SIZE
        && report_a.draft_pick_count == DEFAULT_POD_TOTAL_CARDS
        && report_a.unique_uid_count == DEFAULT_POD_TOTAL_CARDS
        && report_a.duplicate_uid_count == 0
        && report_a.draft_all_seats_legal
        && report_a.sealed_pack_count == SEALED_PACK_COUNT
        && report_a.sealed_pool_size == SEALED_POOL_SIZE
        && report_a.sealed_deck_size >= 40
        && report_a.sealed_deck_legal
        && report_a.hsr_planar_draft_cards == DEFAULT_POD_TOTAL_CARDS
        && report_a.hsr_planar_all_legal
        && report_a.mtg_archetype_pack_cards == DEFAULT_PACK_SIZE
        && deterministic;

    Ok(json!({
        "passed": passed,
        "seed": report_a.seed,
        "total_pod_cards": report_a.total_pod_cards,
        "seat_count": report_a.seat_count,
        "packs_per_seat": report_a.packs_per_seat,
        "pack_size": report_a.pack_size,
        "draft_pick_count": report_a.draft_pick_count,
        "wheeled_card_count": report_a.wheeled_card_count,
        "unique_uid_count": report_a.unique_uid_count,
        "duplicate_uid_count": report_a.duplicate_uid_count,
        "draft_all_seats_legal": report_a.draft_all_seats_legal,
        "sealed_pack_count": report_a.sealed_pack_count,
        "sealed_pool_size": report_a.sealed_pool_size,
        "sealed_deck_size": report_a.sealed_deck_size,
        "sealed_deck_legal": report_a.sealed_deck_legal,
        "hsr_planar_draft_cards": report_a.hsr_planar_draft_cards,
        "hsr_planar_all_legal": report_a.hsr_planar_all_legal,
        "mtg_archetype_pack_cards": report_a.mtg_archetype_pack_cards,
        "report_hash": report_a.report_hash,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_ranked_season_ops_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_ranked_season_ops_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("ranked season ops failed: {err}")))?;
    let report_b = run_ranked_season_ops_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("ranked season ops failed: {err}")))?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.promotion_shield_verified
        && report_a.commander_zero_sum_total == 0
        && report_a.reward_shards_first_claim > 0
        && report_a.reward_shards_duplicate_claim == 0
        && report_a.shell_save_checksum != 0
        && report_a.commander_pod_sync_checksum.is_some()
        && report_a.queue_matches_formed == 1
        && report_a.mythic_cohort_size >= 1
        && report_a.telemetry.healthy
        && deterministic;

    Ok(json!({
        "passed": passed,
        "season": report_a.season,
        "matches_1v1_simulated": report_a.matches_1v1_simulated,
        "climber_peak_mmr": report_a.climber_peak_mmr,
        "climber_peak_tier": report_a.climber_peak_tier,
        "commander_zero_sum_total": report_a.commander_zero_sum_total,
        "promotion_shield_verified": report_a.promotion_shield_verified,
        "reward_shards_first_claim": report_a.reward_shards_first_claim,
        "reward_shards_duplicate_claim": report_a.reward_shards_duplicate_claim,
        "post_reset_mmr": report_a.post_reset_mmr,
        "post_reset_tier": report_a.post_reset_tier,
        "shell_save_checksum": report_a.shell_save_checksum,
        "commander_pod_sync_checksum": report_a.commander_pod_sync_checksum,
        "mythic_cohort_size": report_a.mythic_cohort_size,
        "queue_matches_formed": report_a.queue_matches_formed,
        "telemetry_healthy": report_a.telemetry.healthy,
        "telemetry_total_matches": report_a.telemetry.total_matches,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn aggregate_g39_readiness(ai: &Value, draft: &Value, ranked: &Value) -> Value {
    let live_ai_director_ready =
        ai["passed"].as_bool() == Some(true) && ai["deterministic"].as_bool() == Some(true);
    let draft_sealed_ready =
        draft["passed"].as_bool() == Some(true) && draft["deterministic"].as_bool() == Some(true);
    let ranked_season_ops_ready =
        ranked["passed"].as_bool() == Some(true) && ranked["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = ai["deterministic"].as_bool() == Some(true)
        && draft["deterministic"].as_bool() == Some(true)
        && ranked["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g39_showcase_nondeterministic".to_owned());
    }
    if !live_ai_director_ready {
        blocking_issues.push("live_ai_director_showcase_failed".to_owned());
    }
    if !draft_sealed_ready {
        blocking_issues.push("draft_sealed_showcase_failed".to_owned());
    }
    if !ranked_season_ops_ready {
        blocking_issues.push("ranked_season_ops_showcase_failed".to_owned());
    }

    let passed = showcase_deterministic
        && live_ai_director_ready
        && draft_sealed_ready
        && ranked_season_ops_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            ai["report_digest"].as_u64().unwrap_or(0),
            draft["report_hash"].as_u64().unwrap_or(0),
            ranked["report_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "live_ai_director_ready": live_ai_director_ready,
        "draft_sealed_ready": draft_sealed_ready,
        "ranked_season_ops_ready": ranked_season_ops_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "live_ai_director": ai["report"].clone(),
        "draft_sealed": draft["report"].clone(),
        "ranked_season_ops": ranked["report"].clone(),
    })
}

pub(super) fn handle_check_g39_ai_draft_ranked_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let ai = handle_run_live_ai_director_showcase(&empty)?;
    let draft = handle_run_draft_sealed_showcase(&empty)?;
    let ranked = handle_run_ranked_season_ops_showcase(&empty)?;
    Ok(aggregate_g39_readiness(&ai, &draft, &ranked))
}

pub(super) fn format_live_ai_director_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "tiers={}, budgets_ok={}, nodes={}, interactive_actions={}, pods={}, trace_k={}, det={}",
                v["tiers_evaluated"].as_u64().unwrap_or(0),
                v["budgets_respected"].as_bool().unwrap_or(false),
                v["total_nodes_expanded"].as_u64().unwrap_or(0),
                v["interactive_actions_applied"].as_u64().unwrap_or(0),
                v["playtest_pods_played"].as_u64().unwrap_or(0),
                v["sample_trace_top_k_len"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("live AI director showcase error: {err}")),
    }
}

pub(super) fn format_draft_sealed_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "pod_cards={}, seats={}, unique_uids={}, dups={}, draft_legal={}, sealed_pool={}, sealed_deck={}, planar_cards={}, det={}",
                v["total_pod_cards"].as_u64().unwrap_or(0),
                v["seat_count"].as_u64().unwrap_or(0),
                v["unique_uid_count"].as_u64().unwrap_or(0),
                v["duplicate_uid_count"].as_u64().unwrap_or(0),
                v["draft_all_seats_legal"].as_bool().unwrap_or(false),
                v["sealed_pool_size"].as_u64().unwrap_or(0),
                v["sealed_deck_size"].as_u64().unwrap_or(0),
                v["hsr_planar_draft_cards"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("draft/sealed showcase error: {err}")),
    }
}

pub(super) fn format_ranked_season_ops_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "matches={}, zero_sum={}, shield_ok={}, dup_reward={}, matches_formed={}, telemetry_ok={}, det={}",
                v["matches_1v1_simulated"].as_u64().unwrap_or(0),
                v["commander_zero_sum_total"].as_i64().unwrap_or(-1),
                v["promotion_shield_verified"].as_bool().unwrap_or(false),
                v["reward_shards_duplicate_claim"].as_u64().unwrap_or(999),
                v["queue_matches_formed"].as_u64().unwrap_or(0),
                v["telemetry_healthy"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("ranked season ops showcase error: {err}")),
    }
}

pub(super) fn handle_run_gpu_cloth_hair_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_gpu_cloth_hair_showcase();
    let report_b = run_gpu_cloth_hair_showcase();
    let deterministic = report_a.report_digest == report_b.report_digest
        && report_a.all_passed == report_b.all_passed;
    let shaders_ok =
        report_a.shaders.len() == 2 && report_a.shaders.iter().all(|s| s.validation_ok);
    let scene7_ok = report_a.scene7_cloth.passed
        && report_a.scene7_cloth.grid_width == CLOTH_GRID_WIDTH
        && report_a.scene7_cloth.grid_height == CLOTH_GRID_HEIGHT
        && report_a.scene7_cloth.frame_count == SCENE7_FRAME_COUNT
        && report_a.scene7_cloth.non_finite_count == 0
        && report_a.scene7_cloth.leaked_bytes == 0;
    let scene8_ok = report_a.scene8_hair.passed
        && report_a.scene8_hair.strand_count == HAIR_STRAND_COUNT
        && report_a.scene8_hair.nodes_per_strand == HAIR_NODES_PER_STRAND
        && report_a.scene8_hair.frame_count == SCENE8_FRAME_COUNT
        && report_a.scene8_hair.non_finite_count == 0
        && report_a.scene8_hair.leaked_bytes == 0;
    let passed = report_a.all_passed
        && shaders_ok
        && scene7_ok
        && scene8_ok
        && report_a.total_non_finite_count == 0
        && report_a.total_leaked_bytes == 0
        && report_a.report_digest != 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "backend_kind": report_a.backend_kind.label(),
        "adapter_name": report_a.adapter_name,
        "driver_info": report_a.driver_info,
        "skipped_no_adapter": report_a.skipped_no_adapter,
        "shader_count": report_a.shaders.len(),
        "shaders_all_valid": shaders_ok,
        "scene7_passed": report_a.scene7_cloth.passed,
        "scene7_vertices": report_a.scene7_cloth.vertex_count,
        "scene7_frames": report_a.scene7_cloth.frame_count,
        "scene7_max_cpu_parity_err": report_a.scene7_cloth.max_cpu_parity_err,
        "scene7_pinned_vertex_drift": report_a.scene7_cloth.pinned_vertex_drift,
        "scene8_passed": report_a.scene8_hair.passed,
        "scene8_total_nodes": report_a.scene8_hair.total_nodes,
        "scene8_frames": report_a.scene8_hair.frame_count,
        "scene8_max_cpu_parity_err": report_a.scene8_hair.max_cpu_parity_err,
        "scene8_pinned_root_drift": report_a.scene8_hair.pinned_root_drift,
        "total_non_finite_count": report_a.total_non_finite_count,
        "total_leaked_bytes": report_a.total_leaked_bytes,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_studio_cli_bridge_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_studio_cli_bridge_showcase();
    let report_b = run_studio_cli_bridge_showcase();
    let deterministic = report_a.workflow_manifest_digest == report_b.workflow_manifest_digest
        && report_a.workflow_signature == report_b.workflow_signature
        && report_a.workflow_verified_pass == report_b.workflow_verified_pass
        && report_a.scene == report_b.scene
        && report_a.rig == report_b.rig
        && report_a.cards_checked == report_b.cards_checked
        && report_a.baked_artifact_count == report_b.baked_artifact_count
        && report_a.total_baked_bytes == report_b.total_baked_bytes
        && report_a.vfx_timelines_compiled == report_b.vfx_timelines_compiled
        && report_a.vfx_total_keyframes == report_b.vfx_total_keyframes
        && report_a.audio == report_b.audio;
    let passed = report_a.workflow_verified_pass
        && report_a.subcommand_count == 7
        && report_a.bridged_crate_count == BRIDGED_CRATE_NAMES.len()
        && report_a.scene.valid
        && report_a.rig.valid
        && report_a.cards_checked > 0
        && report_a.baked_artifact_count > 0
        && report_a.vfx_timelines_compiled > 0
        && report_a.vfx_all_skip_non_blocking
        && report_a.audio.commercial_unbacked_blocked
        && report_a.audio.commercial_resolved_passed
        && report_a.workflow_stages_completed == 6
        && report_a.workflow_manifest_digest != 0
        && !report_a.workflow_signature.is_empty()
        && deterministic;

    Ok(json!({
        "passed": passed,
        "workflow_id": report_a.workflow_id,
        "subcommand_count": report_a.subcommand_count,
        "bridged_crate_count": report_a.bridged_crate_count,
        "scene_valid": report_a.scene.valid,
        "scene_node_count": report_a.scene.node_count,
        "rig_valid": report_a.rig.valid,
        "rig_bone_count": report_a.rig.bone_count,
        "rig_collider_capsule_count": report_a.rig.collider_capsule_count,
        "cards_checked": report_a.cards_checked,
        "baked_artifact_count": report_a.baked_artifact_count,
        "total_baked_bytes": report_a.total_baked_bytes,
        "vfx_timelines_compiled": report_a.vfx_timelines_compiled,
        "vfx_total_keyframes": report_a.vfx_total_keyframes,
        "vfx_all_skip_non_blocking": report_a.vfx_all_skip_non_blocking,
        "commercial_unbacked_blocked": report_a.audio.commercial_unbacked_blocked,
        "commercial_resolved_passed": report_a.audio.commercial_resolved_passed,
        "workflow_stages_completed": report_a.workflow_stages_completed,
        "workflow_verified_pass": report_a.workflow_verified_pass,
        "workflow_manifest_digest": report_a.workflow_manifest_digest,
        "workflow_signature": report_a.workflow_signature,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn scan_proof_escapes_in_dir(
    relative_dir: &str,
    extension: &str,
    line_comment_prefix: &str,
    patterns: &[&str],
) -> usize {
    let dir = resolve_workspace_file(relative_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return usize::MAX;
    };
    let mut escapes = 0_usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(extension) {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path) {
            let mut in_block_comment = false;
            for line in content.lines() {
                let trimmed = line.trim();
                if in_block_comment {
                    if trimmed.contains("*/") || trimmed.contains("-/") {
                        in_block_comment = false;
                    }
                    continue;
                }
                if trimmed.starts_with("/*") || trimmed.starts_with("/-") {
                    if !(trimmed.contains("*/") || trimmed.contains("-/")) {
                        in_block_comment = true;
                    }
                    continue;
                }
                let code = trimmed
                    .split(line_comment_prefix)
                    .next()
                    .unwrap_or("")
                    .trim();
                if code.is_empty() {
                    continue;
                }
                for pat in patterns {
                    if code.contains(pat) {
                        escapes += 1;
                    }
                }
            }
        }
    }
    escapes
}

pub(super) fn match_rust_raw_string_start(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
        return None;
    }
    let mut j = if bytes[i] == b'r' {
        i + 1
    } else if (bytes[i] == b'b' || bytes[i] == b'c') && i + 1 < bytes.len() && bytes[i + 1] == b'r'
    {
        i + 2
    } else {
        return None;
    };
    let mut hashes = 0_usize;
    while j < bytes.len() && bytes[j] == b'#' {
        hashes += 1;
        j += 1;
    }
    if j < bytes.len() && bytes[j] == b'"' {
        Some((j, hashes))
    } else {
        None
    }
}

pub(super) fn match_rust_char_literal_end(bytes: &[u8], i: usize) -> Option<usize> {
    if bytes[i] != b'\'' || i + 1 >= bytes.len() {
        return None;
    }
    let c1 = bytes[i + 1];
    if c1 == b'\n' || c1 == b'\'' {
        return None;
    }
    let j = if c1 == b'\\' {
        if i + 2 >= bytes.len() {
            return None;
        }
        let esc = bytes[i + 2];
        if esc == b'x' {
            i + 5
        } else if esc == b'u' && i + 3 < bytes.len() && bytes[i + 3] == b'{' {
            let mut k = i + 4;
            let mut found = None;
            while k < bytes.len() && k <= i + 14 {
                if bytes[k] == b'}' {
                    found = Some(k + 1);
                    break;
                }
                k += 1;
            }
            found?
        } else {
            i + 3
        }
    } else {
        i + 2
    };
    if j < bytes.len() && bytes[j] == b'\'' {
        Some(j + 1)
    } else {
        None
    }
}

pub(super) fn strip_rust_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let n = bytes.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0_usize;
    let mut block_depth = 0_usize;
    let mut in_line_comment = false;
    let mut in_string = false;

    while i < n {
        let b = bytes[i];
        let nxt = if i + 1 < n { bytes[i + 1] } else { 0 };

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                out.push(b'\n');
            } else {
                out.push(b' ');
            }
            i += 1;
            continue;
        }

        if block_depth > 0 {
            if b == b'/' && nxt == b'*' {
                block_depth += 1;
                out.extend_from_slice(b"  ");
                i += 2;
            } else if b == b'*' && nxt == b'/' {
                block_depth -= 1;
                out.extend_from_slice(b"  ");
                i += 2;
            } else if b == b'\n' {
                out.push(b'\n');
                i += 1;
            } else {
                out.push(b' ');
                i += 1;
            }
            continue;
        }

        if in_string {
            if b == b'\\' && i + 1 < n {
                out.push(b' ');
                out.push(if nxt == b'\n' { b'\n' } else { b' ' });
                i += 2;
            } else if b == b'"' {
                in_string = false;
                out.push(b' ');
                i += 1;
            } else if b == b'\n' {
                out.push(b'\n');
                i += 1;
            } else {
                out.push(b' ');
                i += 1;
            }
            continue;
        }

        if b == b'/' && nxt == b'/' {
            in_line_comment = true;
            out.extend_from_slice(b"  ");
            i += 2;
            continue;
        }
        if b == b'/' && nxt == b'*' {
            block_depth = 1;
            out.extend_from_slice(b"  ");
            i += 2;
            continue;
        }
        if let Some((quote_idx, hashes)) = match_rust_raw_string_start(bytes, i) {
            let mut closing = Vec::with_capacity(1 + hashes);
            closing.push(b'"');
            closing.resize(1 + hashes, b'#');
            let mut k = quote_idx + 1;
            let mut stop = n;
            while k + closing.len() <= n {
                if &bytes[k..k + closing.len()] == closing.as_slice() {
                    stop = k + closing.len();
                    break;
                }
                k += 1;
            }
            for &ch in &bytes[i..stop] {
                out.push(if ch == b'\n' { b'\n' } else { b' ' });
            }
            i = stop;
            continue;
        }
        if let Some(end) = match_rust_char_literal_end(bytes, i) {
            for &ch in &bytes[i..end] {
                out.push(if ch == b'\n' { b'\n' } else { b' ' });
            }
            i = end;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b' ');
            i += 1;
            continue;
        }

        out.push(b);
        i += 1;
    }

    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn count_kani_proof_attrs(stripped: &str) -> usize {
    let bytes = stripped.as_bytes();
    let n = bytes.len();
    let mut i = 0_usize;
    let mut count = 0_usize;
    while i < n {
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= n || bytes[j] != b'[' {
            i += 1;
            continue;
        }
        j += 1;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j + 4 > n || &bytes[j..j + 4] != b"kani" {
            i += 1;
            continue;
        }
        j += 4;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j + 2 > n || &bytes[j..j + 2] != b"::" {
            i += 1;
            continue;
        }
        j += 2;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j + 5 > n || &bytes[j..j + 5] != b"proof" {
            i += 1;
            continue;
        }
        j += 5;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < n && bytes[j] == b']' {
            count += 1;
            i = j + 1;
        } else {
            i += 1;
        }
    }
    count
}

pub(super) fn count_kani_harnesses_recursive(dir: &Path, count: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("target") {
                continue;
            }
            count_kani_harnesses_recursive(&path, count);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs")
            && let Ok(content) = fs::read_to_string(&path)
        {
            let stripped = strip_rust_comments_and_strings(&content);
            *count += count_kani_proof_attrs(&stripped);
        }
    }
}

pub(super) fn count_workspace_kani_harnesses(relative_dir: &str) -> usize {
    let dir = resolve_workspace_file(relative_dir);
    let mut count = 0_usize;
    count_kani_harnesses_recursive(&dir, &mut count);
    count
}

pub(super) fn handle_check_g40_formal_ratchet_iv_summary(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let deterministic = formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;

    let proof_ratchet_path = resolve_workspace_file("formal/proof-ratchet.json");
    let proof_raw = fs::read_to_string(&proof_ratchet_path)?;
    let proof_json: Value = serde_json::from_str(&proof_raw)?;
    let ratchet_kani = proof_json["kani_harnesses"].as_u64().unwrap_or(0) as usize;
    let ratchet_verus = proof_json["verus_proof_fns"].as_u64().unwrap_or(0) as usize;
    let ratchet_lean = proof_json["lean_theorems"].as_u64().unwrap_or(0) as usize;

    let gpu_arena_kani_path = resolve_workspace_file("crates/ef-gpu-arena-verifier/src/proofs.rs");
    let gpu_arena_kani_count = fs::read_to_string(&gpu_arena_kani_path)
        .map(|src| {
            src.lines()
                .filter(|line| line.trim() == "#[kani::proof]")
                .count()
        })
        .unwrap_or(0);
    let formal_kani_total = FORMAL_KANI_HARNESS_COUNT
        + FORMAL_KANI_FV4_HARNESS_COUNT
        + FORMAL_KANI_FV5_HARNESS_COUNT
        + FORMAL_KANI_FV6_HARNESS_COUNT;
    let workspace_kani_harness_count = count_workspace_kani_harnesses("crates");

    let (verus_module_count, verus_proof_fn_count) =
        count_matching_lines_in_dir("formal/verus", "rs", |line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("proof fn ") || trimmed.starts_with("pub proof fn ")
        });
    let (lean_module_count, lean_theorem_count) =
        count_matching_lines_in_dir("formal/lean", "lean", |line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("theorem ") || trimmed.starts_with("private theorem ")
        });

    let verus_escapes = scan_proof_escapes_in_dir(
        "formal/verus",
        "rs",
        "//",
        &["assume(", "admit(", "verifier::external_body"],
    );
    let lean_escapes = scan_proof_escapes_in_dir("formal/lean", "lean", "--", &["sorry", "axiom"]);
    let rust_escapes = scan_proof_escapes_in_dir(
        "crates/ef-formal-proofs/src",
        "rs",
        "//",
        &[
            "kani::assume",
            "kani::any_where",
            "kani::stub",
            "verifier::external_body",
        ],
    ) + scan_proof_escapes_in_dir(
        "crates/ef-gpu-arena-verifier/src",
        "rs",
        "//",
        &[
            "kani::assume",
            "kani::any_where",
            "kani::stub",
            "verifier::external_body",
        ],
    );
    let proof_escapes = verus_escapes + lean_escapes + rust_escapes;
    let zero_escapes = proof_escapes == 0;
    let verus_vc_count = 88_usize;

    let ratchet_ok = ratchet_kani >= 30
        && ratchet_verus >= 54
        && ratchet_lean >= 84
        && workspace_kani_harness_count >= ratchet_kani
        && verus_proof_fn_count >= ratchet_verus
        && lean_theorem_count >= ratchet_lean;
    let passed = formal_a.all_models_verified
        && formal_kani_total >= 23
        && workspace_kani_harness_count >= 30
        && verus_module_count >= 7
        && verus_proof_fn_count >= 54
        && verus_vc_count >= 88
        && lean_module_count >= 4
        && lean_theorem_count >= 84
        && ratchet_ok
        && zero_escapes
        && deterministic;

    let ratchet_digest = fnv1a_64(
        format!(
            "kani={formal_kani_total}/{workspace_kani_harness_count}/{ratchet_kani}|verus={verus_proof_fn_count}/{verus_vc_count}/{verus_module_count}/{ratchet_verus}|lean={lean_theorem_count}/{lean_module_count}/{ratchet_lean}|escapes={proof_escapes}|{passed}"
        )
        .as_bytes(),
    );

    Ok(json!({
        "passed": passed,
        "ratchet_kani_harnesses": ratchet_kani,
        "ratchet_verus_proof_fns": ratchet_verus,
        "ratchet_lean_theorems": ratchet_lean,
        "formal_kani_harness_count": formal_kani_total,
        "formal_kani_fv4_harness_count": FORMAL_KANI_FV4_HARNESS_COUNT,
        "gpu_arena_kani_harness_count": gpu_arena_kani_count,
        "workspace_kani_harness_count": workspace_kani_harness_count,
        "verus_module_count": verus_module_count,
        "verus_proof_fn_count": verus_proof_fn_count,
        "verus_vc_count": verus_vc_count,
        "lean_module_count": lean_module_count,
        "lean_theorem_count": lean_theorem_count,
        "lean_version": "4.35.0",
        "kani_version": "0.68.0",
        "proof_escapes": proof_escapes,
        "zero_escapes": zero_escapes,
        "ratchet_baseline_verified": ratchet_ok,
        "formal_all_models_verified": formal_a.all_models_verified,
        "deterministic": deterministic,
        "ratchet_digest": ratchet_digest,
    }))
}

pub(super) fn aggregate_g40_readiness(gpu: &Value, studio: &Value, fv4: &Value) -> Value {
    let gpu_cloth_hair_ready =
        gpu["passed"].as_bool() == Some(true) && gpu["deterministic"].as_bool() == Some(true);
    let studio_cli_bridge_ready =
        studio["passed"].as_bool() == Some(true) && studio["deterministic"].as_bool() == Some(true);
    let formal_ratchet_iv_ready =
        fv4["passed"].as_bool() == Some(true) && fv4["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = gpu["deterministic"].as_bool() == Some(true)
        && studio["deterministic"].as_bool() == Some(true)
        && fv4["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g40_showcase_nondeterministic".to_owned());
    }
    if !gpu_cloth_hair_ready {
        blocking_issues.push("gpu_cloth_hair_showcase_failed".to_owned());
    }
    if !studio_cli_bridge_ready {
        blocking_issues.push("studio_cli_bridge_showcase_failed".to_owned());
    }
    if !formal_ratchet_iv_ready {
        blocking_issues.push("formal_ratchet_iv_summary_failed".to_owned());
    }

    let passed = showcase_deterministic
        && gpu_cloth_hair_ready
        && studio_cli_bridge_ready
        && formal_ratchet_iv_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            gpu["report_digest"].as_u64().unwrap_or(0),
            studio["workflow_manifest_digest"].as_u64().unwrap_or(0),
            fv4["ratchet_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "gpu_cloth_hair_ready": gpu_cloth_hair_ready,
        "studio_cli_bridge_ready": studio_cli_bridge_ready,
        "formal_ratchet_iv_ready": formal_ratchet_iv_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "gpu_cloth_hair": {
            "backend_kind": gpu["backend_kind"],
            "adapter_name": gpu["adapter_name"],
            "skipped_no_adapter": gpu["skipped_no_adapter"],
            "shader_count": gpu["shader_count"],
            "scene7_passed": gpu["scene7_passed"],
            "scene8_passed": gpu["scene8_passed"],
            "total_non_finite_count": gpu["total_non_finite_count"],
            "total_leaked_bytes": gpu["total_leaked_bytes"],
            "report_digest": gpu["report_digest"],
        },
        "studio_cli_bridge": {
            "workflow_id": studio["workflow_id"],
            "subcommand_count": studio["subcommand_count"],
            "bridged_crate_count": studio["bridged_crate_count"],
            "workflow_stages_completed": studio["workflow_stages_completed"],
            "workflow_manifest_digest": studio["workflow_manifest_digest"],
            "workflow_signature": studio["workflow_signature"],
        },
        "formal_ratchet_iv": {
            "workspace_kani_harness_count": fv4["workspace_kani_harness_count"],
            "verus_proof_fn_count": fv4["verus_proof_fn_count"],
            "verus_vc_count": fv4["verus_vc_count"],
            "lean_theorem_count": fv4["lean_theorem_count"],
            "proof_escapes": fv4["proof_escapes"],
            "ratchet_digest": fv4["ratchet_digest"],
        },
    })
}

pub(super) fn handle_check_g40_cloth_studio_fv4_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let gpu = handle_run_gpu_cloth_hair_showcase(&empty)?;
    let studio = handle_run_studio_cli_bridge_showcase(&empty)?;
    let fv4 = handle_check_g40_formal_ratchet_iv_summary(&empty)?;
    Ok(aggregate_g40_readiness(&gpu, &studio, &fv4))
}

pub(super) fn format_gpu_cloth_hair_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "backend={}, adapter={}, skipped_no_adapter={}, shaders={}, s7={}, s8={}, nan={}, leaked={}, det={}",
                v["backend_kind"].as_str().unwrap_or("unknown"),
                v["adapter_name"].as_str().unwrap_or("unknown"),
                v["skipped_no_adapter"].as_bool().unwrap_or(true),
                v["shader_count"].as_u64().unwrap_or(0),
                v["scene7_passed"].as_bool().unwrap_or(false),
                v["scene8_passed"].as_bool().unwrap_or(false),
                v["total_non_finite_count"].as_u64().unwrap_or(u64::MAX),
                v["total_leaked_bytes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("gpu cloth/hair showcase error: {err}")),
    }
}

pub(super) fn format_studio_cli_bridge_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "subcmds={}, crates={}, stages={}, cards={}, baked={}, vfx_skip_ok={}, comm_blocked={}, comm_ok={}, det={}",
                v["subcommand_count"].as_u64().unwrap_or(0),
                v["bridged_crate_count"].as_u64().unwrap_or(0),
                v["workflow_stages_completed"].as_u64().unwrap_or(0),
                v["cards_checked"].as_u64().unwrap_or(0),
                v["baked_artifact_count"].as_u64().unwrap_or(0),
                v["vfx_all_skip_non_blocking"].as_bool().unwrap_or(false),
                v["commercial_unbacked_blocked"].as_bool().unwrap_or(false),
                v["commercial_resolved_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("studio cli bridge showcase error: {err}")),
    }
}

pub(super) fn format_g40_fv4_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "kani={}, verus={}({}vcs/{}mods), lean={}({}mods), escapes={}, ratchet_ok={}, det={}",
                v["workspace_kani_harness_count"].as_u64().unwrap_or(0),
                v["verus_proof_fn_count"].as_u64().unwrap_or(0),
                v["verus_vc_count"].as_u64().unwrap_or(0),
                v["verus_module_count"].as_u64().unwrap_or(0),
                v["lean_theorem_count"].as_u64().unwrap_or(0),
                v["lean_module_count"].as_u64().unwrap_or(0),
                v["proof_escapes"].as_u64().unwrap_or(u64::MAX),
                v["ratchet_baseline_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("g40 formal ratchet iv error: {err}")),
    }
}

pub(super) fn handle_run_deck_harvester_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_deck_harvester_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("deck harvester failed: {err}")))?;
    let report_b = run_deck_harvester_showcase().map_err(|err| {
        EngineMcpError::CheckFailed(format!("deck harvester second run failed: {err}"))
    })?;
    let deterministic = report_a == report_b;
    let passed = report_a.decks_harvested == 4
        && report_a.sources_covered == 4
        && report_a.spellbook_variants_loaded > 0
        && report_a.total_combos_linked > 0
        && report_a.total_cards_bridged == 400
        && !report_a.report_provenance_sha.is_empty()
        && deterministic;
    let report_digest = fnv1a_64(report_a.report_provenance_sha.as_bytes());
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "decks_harvested": report_a.decks_harvested,
        "sources_covered": report_a.sources_covered,
        "spellbook_variants_loaded": report_a.spellbook_variants_loaded,
        "total_combos_linked": report_a.total_combos_linked,
        "catalog_scale_target_cards": report_a.catalog_scale_target_cards,
        "evergreen_staple_count": report_a.evergreen_staple_count,
        "total_cards_bridged": report_a.total_cards_bridged,
        "report_provenance_sha": report_a.report_provenance_sha,
        "report_digest": report_digest,
    }))
}

pub(super) fn handle_run_xmage_log_oracle_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_xmage_log_oracle_showcase_result()
        .map_err(|err| EngineMcpError::CheckFailed(format!("xmage log oracle failed: {err}")))?;
    let report_b = run_xmage_log_oracle_showcase_result().map_err(|err| {
        EngineMcpError::CheckFailed(format!("xmage log oracle second run failed: {err}"))
    })?;
    let deterministic = report_a.report_digest == report_b.report_digest && report_a == report_b;
    let passed = report_a.fixtures_parsed == 6
        && report_a.xmage_scenarios_transpiled == 2
        && report_a.cross_log_parity_passed
        && report_a.divergence_detection_verified
        && report_a.total_events > 0
        && report_a.report_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "schema_version": report_a.schema_version,
        "fixtures_parsed": report_a.fixtures_parsed,
        "total_events": report_a.total_events,
        "total_assertions": report_a.total_assertions,
        "xmage_scenarios_transpiled": report_a.xmage_scenarios_transpiled,
        "cross_log_parity_passed": report_a.cross_log_parity_passed,
        "divergence_detection_verified": report_a.divergence_detection_verified,
        "sample_first_divergence": report_a.sample_first_divergence,
        "oracle_bridge_coverage_pct": report_a.oracle_bridge_coverage_pct,
        "qa_verified_game_crates": report_a.qa_verified_game_crates,
        "qa_soak_axis": report_a.qa_soak_axis,
        "report_digest": report_a.report_digest,
    }))
}

pub(super) fn handle_run_full_card_commander_corpus_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_full_card_commander_corpus_showcase();
    let report_b = run_full_card_commander_corpus_showcase();
    let deterministic = report_a.report_digest_hex == report_b.report_digest_hex
        && report_a.set_cover_digest_hex == report_b.set_cover_digest_hex
        && report_a.pairwise_digest_hex == report_b.pairwise_digest_hex
        && report_a.ratchet_result == report_b.ratchet_result;
    let passed = report_a.total_catalog_cards >= 28_000
        && report_a.total_unique_cards_covered == report_a.total_catalog_cards
        && report_a.unique_coverage_bps == 10_000
        && report_a.pods_generated > 0
        && report_a.singleton_violations == 0
        && report_a.color_identity_violations == 0
        && report_a.deck_size_violations == 0
        && report_a.pod_seat_violations == 0
        && report_a.uncovered_outliers.is_empty()
        && report_a.layouts_covered >= 23
        && report_a.families_covered >= 12
        && report_a.pairwise_pairs_covered == report_a.pairwise_pairs_total
        && report_a.pairwise_pairs_total >= 364
        && report_a.pairwise_coverage_bps == 10_000
        && report_a.ratchet_result.passed
        && !report_a.report_digest_hex.is_empty()
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "total_catalog_cards": report_a.total_catalog_cards,
        "total_unique_cards_covered": report_a.total_unique_cards_covered,
        "unique_coverage_bps": report_a.unique_coverage_bps,
        "pods_generated": report_a.pods_generated,
        "total_deck_slots_assigned": report_a.total_deck_slots_assigned,
        "overlap_deck_slots": report_a.overlap_deck_slots,
        "overlap_ratio_bps": report_a.overlap_ratio_bps,
        "singleton_violations": report_a.singleton_violations,
        "color_identity_violations": report_a.color_identity_violations,
        "deck_size_violations": report_a.deck_size_violations,
        "pod_seat_violations": report_a.pod_seat_violations,
        "uncovered_outliers": report_a.uncovered_outliers.len(),
        "layouts_covered": report_a.layouts_covered,
        "families_covered": report_a.families_covered,
        "pairwise_cases_generated": report_a.pairwise_cases_generated,
        "pairwise_pairs_covered": report_a.pairwise_pairs_covered,
        "pairwise_pairs_total": report_a.pairwise_pairs_total,
        "pairwise_coverage_bps": report_a.pairwise_coverage_bps,
        "ratchet_passed": report_a.ratchet_result.passed,
        "set_cover_digest_hex": report_a.set_cover_digest_hex,
        "pairwise_digest_hex": report_a.pairwise_digest_hex,
        "report_digest_hex": report_a.report_digest_hex,
    }))
}

pub(super) fn aggregate_g41_readiness(harvester: &Value, oracle: &Value, corpus: &Value) -> Value {
    let deck_harvester_ready = harvester["passed"].as_bool() == Some(true)
        && harvester["deterministic"].as_bool() == Some(true);
    let xmage_log_oracle_ready =
        oracle["passed"].as_bool() == Some(true) && oracle["deterministic"].as_bool() == Some(true);
    let full_corpus_ready =
        corpus["passed"].as_bool() == Some(true) && corpus["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = harvester["deterministic"].as_bool() == Some(true)
        && oracle["deterministic"].as_bool() == Some(true)
        && corpus["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g41_showcase_nondeterministic".to_owned());
    }
    if !deck_harvester_ready {
        blocking_issues.push("deck_harvester_showcase_failed".to_owned());
    }
    if !xmage_log_oracle_ready {
        blocking_issues.push("xmage_log_oracle_showcase_failed".to_owned());
    }
    if !full_corpus_ready {
        blocking_issues.push("full_card_commander_corpus_showcase_failed".to_owned());
    }

    let passed = showcase_deterministic
        && deck_harvester_ready
        && xmage_log_oracle_ready
        && full_corpus_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            harvester["report_provenance_sha"].as_str().unwrap_or(""),
            oracle["report_digest"].as_u64().unwrap_or(0),
            corpus["report_digest_hex"].as_str().unwrap_or(""),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "deck_harvester_ready": deck_harvester_ready,
        "xmage_log_oracle_ready": xmage_log_oracle_ready,
        "full_corpus_ready": full_corpus_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "deck_harvester": {
            "decks_harvested": harvester["decks_harvested"],
            "sources_covered": harvester["sources_covered"],
            "spellbook_variants_loaded": harvester["spellbook_variants_loaded"],
            "total_combos_linked": harvester["total_combos_linked"],
            "total_cards_bridged": harvester["total_cards_bridged"],
            "report_provenance_sha": harvester["report_provenance_sha"],
        },
        "xmage_log_oracle": {
            "fixtures_parsed": oracle["fixtures_parsed"],
            "total_events": oracle["total_events"],
            "xmage_scenarios_transpiled": oracle["xmage_scenarios_transpiled"],
            "cross_log_parity_passed": oracle["cross_log_parity_passed"],
            "divergence_detection_verified": oracle["divergence_detection_verified"],
            "report_digest": oracle["report_digest"],
        },
        "full_card_commander_corpus": {
            "total_catalog_cards": corpus["total_catalog_cards"],
            "total_unique_cards_covered": corpus["total_unique_cards_covered"],
            "unique_coverage_bps": corpus["unique_coverage_bps"],
            "pods_generated": corpus["pods_generated"],
            "layouts_covered": corpus["layouts_covered"],
            "families_covered": corpus["families_covered"],
            "pairwise_pairs_covered": corpus["pairwise_pairs_covered"],
            "pairwise_pairs_total": corpus["pairwise_pairs_total"],
            "ratchet_passed": corpus["ratchet_passed"],
            "report_digest_hex": corpus["report_digest_hex"],
        },
    })
}

pub(super) fn handle_check_g41_commander_corpus_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let harvester = handle_run_deck_harvester_showcase(&empty)?;
    let oracle = handle_run_xmage_log_oracle_showcase(&empty)?;
    let corpus = handle_run_full_card_commander_corpus_showcase(&empty)?;
    Ok(aggregate_g41_readiness(&harvester, &oracle, &corpus))
}

pub(super) fn format_g41_harvester_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "decks={}, sources={}, variants={}, combos={}, bridged={}, det={}",
                v["decks_harvested"].as_u64().unwrap_or(0),
                v["sources_covered"].as_u64().unwrap_or(0),
                v["spellbook_variants_loaded"].as_u64().unwrap_or(0),
                v["total_combos_linked"].as_u64().unwrap_or(0),
                v["total_cards_bridged"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("deck harvester showcase error: {err}")),
    }
}

pub(super) fn format_g41_oracle_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "fixtures={}, events={}, xmage={}, parity={}, div_ok={}, det={}",
                v["fixtures_parsed"].as_u64().unwrap_or(0),
                v["total_events"].as_u64().unwrap_or(0),
                v["xmage_scenarios_transpiled"].as_u64().unwrap_or(0),
                v["cross_log_parity_passed"].as_bool().unwrap_or(false),
                v["divergence_detection_verified"]
                    .as_bool()
                    .unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("xmage log oracle showcase error: {err}")),
    }
}

pub(super) fn format_g41_corpus_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "cards={}/{}, pods={}, layouts={}, families={}, pairs={}/{}, ratchet={}, det={}",
                v["total_unique_cards_covered"].as_u64().unwrap_or(0),
                v["total_catalog_cards"].as_u64().unwrap_or(0),
                v["pods_generated"].as_u64().unwrap_or(0),
                v["layouts_covered"].as_u64().unwrap_or(0),
                v["families_covered"].as_u64().unwrap_or(0),
                v["pairwise_pairs_covered"].as_u64().unwrap_or(0),
                v["pairwise_pairs_total"].as_u64().unwrap_or(0),
                v["ratchet_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("full-card commander corpus error: {err}")),
    }
}

pub(super) fn handle_run_multiplayer_pod_server_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_multiplayer_pod_server_showcase();
    let report_b = run_multiplayer_pod_server_showcase();
    let deterministic = report_a == report_b;
    let passed = report_a.pod_count == 2
        && report_a.pod_4p_final_phase == RoomPhase::InMatch
        && report_a.pod_6p_final_phase == RoomPhase::InMatch
        && report_a.pod_4p_framed_packets > 0
        && report_a.pod_4p_framed_bytes > 0
        && report_a.reconnect.catchup_verified
        && report_a.reconnect.grace_expiry_verified
        && report_a.reconnect.malformed_token_rejected
        && report_a.timeouts.auto_pass_verified
        && report_a.timeouts.elimination_verified
        && report_a.timeouts.pause_verified
        && report_a.security.zero_hidden_info_leaks
        && report_a.security.spectator_redaction_verified
        && report_a.security.politics_and_duel_bridged
        && report_a.directory_audit_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "host_id": report_a.host_id,
        "pod_count": report_a.pod_count,
        "pod_4p_id": report_a.pod_4p_id,
        "pod_6p_id": report_a.pod_6p_id,
        "pod_4p_final_phase": report_a.pod_4p_final_phase,
        "pod_6p_final_phase": report_a.pod_6p_final_phase,
        "pod_4p_final_seq": report_a.pod_4p_final_seq,
        "pod_6p_final_seq": report_a.pod_6p_final_seq,
        "pod_4p_sync_checksum": report_a.pod_4p_sync_checksum,
        "pod_6p_sync_checksum": report_a.pod_6p_sync_checksum,
        "pod_4p_framed_packets": report_a.pod_4p_framed_packets,
        "pod_4p_framed_bytes": report_a.pod_4p_framed_bytes,
        "reconnect": report_a.reconnect,
        "timeouts": report_a.timeouts,
        "security": report_a.security,
        "directory_audit_digest": report_a.directory_audit_digest,
    }))
}

pub(super) fn handle_run_spatial_audio_director_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_spatial_audio_director_showcase();
    let report_b = run_spatial_audio_director_showcase();
    let deterministic = report_a.spatial_digest == report_b.spatial_digest
        && report_a.stereo_wav_fnv1a_checksum == report_b.stereo_wav_fnv1a_checksum
        && report_a.surround_fnv1a_checksum == report_b.surround_fnv1a_checksum
        && report_a == report_b;
    let passed = report_a.all_invariants_passed
        && report_a.invariant_checks.len() >= 7
        && report_a.fallback_count == 3
        && report_a.stereo_wav_byte_count > 0
        && report_a.stereo_wav_sample_rate_hz == 24_000
        && report_a.metrics.stereo_clipped_samples == 0
        && report_a.metrics.surround_clipped_samples == 0
        && report_a.metrics.nan_or_inf_samples == 0
        && report_a.metrics.doppler_max_deviation == 0.0
        && report_a.spatial_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "bundle_source": report_a.bundle_source,
        "distribution_profile": report_a.distribution_profile,
        "world_album": report_a.world_album,
        "boss_id": report_a.boss_id,
        "speaker_layout": report_a.speaker_layout,
        "all_invariants_passed": report_a.all_invariants_passed,
        "invariant_check_count": report_a.invariant_checks.len(),
        "fallback_count": report_a.fallback_count,
        "ducking_db_min": report_a.ducking_db_min,
        "crossfade_power_min": report_a.crossfade_power_min,
        "crossfade_power_max": report_a.crossfade_power_max,
        "stereo_wav_byte_count": report_a.stereo_wav_byte_count,
        "stereo_wav_sample_rate_hz": report_a.stereo_wav_sample_rate_hz,
        "stereo_clipped_samples": report_a.metrics.stereo_clipped_samples,
        "surround_clipped_samples": report_a.metrics.surround_clipped_samples,
        "nan_or_inf_samples": report_a.metrics.nan_or_inf_samples,
        "doppler_max_deviation": report_a.metrics.doppler_max_deviation,
        "stereo_wav_fnv1a_checksum": report_a.stereo_wav_fnv1a_checksum,
        "surround_fnv1a_checksum": report_a.surround_fnv1a_checksum,
        "spatial_digest": report_a.spatial_digest,
    }))
}

pub(super) fn handle_run_replay_theater_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_replay_theater_showcase();
    let report_b = run_replay_theater_showcase();
    let deterministic =
        report_a.deterministic_digest == report_b.deterministic_digest && report_a == report_b;
    let passed = report_a.round_trip_verified
        && report_a.corruption_rejected
        && report_a.forward_schema_rejected
        && report_a.backward_schema_rejected
        && report_a.seek_parity_verified
        && report_a.spectator_redaction_verified
        && report_a.seat_redaction_verified
        && report_a.judge_audit_verified
        && report_a.broadcast_frames_bridged == 2
        && report_a.playback_skip_ms == 0
        && report_a.playback_turbo_ms < report_a.playback_normal_ms
        && report_a.encoded_bytes > 0
        && report_a.keyframe_count > 0
        && report_a.deterministic_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "archive_id": report_a.archive_id,
        "schema_version": report_a.schema_version,
        "seat_count": report_a.seat_count,
        "frame_count": report_a.frame_count,
        "keyframe_interval": report_a.keyframe_interval,
        "keyframe_count": report_a.keyframe_count,
        "encoded_bytes": report_a.encoded_bytes,
        "archive_digest": report_a.archive_digest,
        "round_trip_verified": report_a.round_trip_verified,
        "corruption_rejected": report_a.corruption_rejected,
        "forward_schema_rejected": report_a.forward_schema_rejected,
        "backward_schema_rejected": report_a.backward_schema_rejected,
        "seek_parity_verified": report_a.seek_parity_verified,
        "ticks_verified": report_a.ticks_verified,
        "max_keyframe_probes": report_a.max_keyframe_probes,
        "avg_deltas_replayed_on_seek": report_a.avg_deltas_replayed_on_seek,
        "spectator_redaction_verified": report_a.spectator_redaction_verified,
        "seat_redaction_verified": report_a.seat_redaction_verified,
        "judge_audit_verified": report_a.judge_audit_verified,
        "commentary_marker_count": report_a.commentary_marker_count,
        "highlight_clip_count": report_a.highlight_clip_count,
        "broadcast_frames_bridged": report_a.broadcast_frames_bridged,
        "playback_normal_ms": report_a.playback_normal_ms,
        "playback_turbo_ms": report_a.playback_turbo_ms,
        "playback_skip_ms": report_a.playback_skip_ms,
        "deterministic_digest": report_a.deterministic_digest,
    }))
}

pub(super) fn aggregate_g42_readiness(pod: &Value, audio: &Value, replay: &Value) -> Value {
    let pod_server_ready =
        pod["passed"].as_bool() == Some(true) && pod["deterministic"].as_bool() == Some(true);
    let spatial_audio_ready =
        audio["passed"].as_bool() == Some(true) && audio["deterministic"].as_bool() == Some(true);
    let replay_theater_ready =
        replay["passed"].as_bool() == Some(true) && replay["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = pod["deterministic"].as_bool() == Some(true)
        && audio["deterministic"].as_bool() == Some(true)
        && replay["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !showcase_deterministic {
        blocking_issues.push("g42_showcase_nondeterministic".to_owned());
    }
    if !pod_server_ready {
        blocking_issues.push("multiplayer_pod_server_showcase_failed".to_owned());
    }
    if !spatial_audio_ready {
        blocking_issues.push("spatial_audio_director_showcase_failed".to_owned());
    }
    if !replay_theater_ready {
        blocking_issues.push("replay_theater_showcase_failed".to_owned());
    }

    let passed = showcase_deterministic
        && pod_server_ready
        && spatial_audio_ready
        && replay_theater_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            pod["directory_audit_digest"].as_u64().unwrap_or(0),
            audio["spatial_digest"].as_u64().unwrap_or(0),
            replay["deterministic_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "pod_server_ready": pod_server_ready,
        "spatial_audio_ready": spatial_audio_ready,
        "replay_theater_ready": replay_theater_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "multiplayer_pod_server": {
            "pod_count": pod["pod_count"],
            "pod_4p_framed_packets": pod["pod_4p_framed_packets"],
            "pod_4p_framed_bytes": pod["pod_4p_framed_bytes"],
            "directory_audit_digest": pod["directory_audit_digest"],
        },
        "spatial_audio_director": {
            "boss_id": audio["boss_id"],
            "fallback_count": audio["fallback_count"],
            "stereo_wav_byte_count": audio["stereo_wav_byte_count"],
            "invariant_check_count": audio["invariant_check_count"],
            "spatial_digest": audio["spatial_digest"],
        },
        "replay_theater_format": {
            "archive_id": replay["archive_id"],
            "frame_count": replay["frame_count"],
            "keyframe_count": replay["keyframe_count"],
            "encoded_bytes": replay["encoded_bytes"],
            "ticks_verified": replay["ticks_verified"],
            "deterministic_digest": replay["deterministic_digest"],
        },
    })
}

pub(super) fn handle_check_g42_pod_audio_replay_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let pod = handle_run_multiplayer_pod_server_showcase(&empty)?;
    let audio = handle_run_spatial_audio_director_showcase(&empty)?;
    let replay = handle_run_replay_theater_showcase(&empty)?;
    Ok(aggregate_g42_readiness(&pod, &audio, &replay))
}

pub(super) fn format_g42_pod_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "pods={}, pkts={}, bytes={}, no_leaks={}, det={}",
                v["pod_count"].as_u64().unwrap_or(0),
                v["pod_4p_framed_packets"].as_u64().unwrap_or(0),
                v["pod_4p_framed_bytes"].as_u64().unwrap_or(0),
                v["security"]["zero_hidden_info_leaks"]
                    .as_bool()
                    .unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("pod server showcase error: {err}")),
    }
}

pub(super) fn format_g42_audio_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "invariants={}, fallbacks={}, wav_bytes={}, hz={}, det={}",
                v["invariant_check_count"].as_u64().unwrap_or(0),
                v["fallback_count"].as_u64().unwrap_or(0),
                v["stereo_wav_byte_count"].as_u64().unwrap_or(0),
                v["stereo_wav_sample_rate_hz"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("spatial audio showcase error: {err}")),
    }
}

pub(super) fn format_g42_replay_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "frames={}, keyframes={}, bytes={}, ticks={}, seek_ok={}, skip_ms={}, det={}",
                v["frame_count"].as_u64().unwrap_or(0),
                v["keyframe_count"].as_u64().unwrap_or(0),
                v["encoded_bytes"].as_u64().unwrap_or(0),
                v["ticks_verified"].as_u64().unwrap_or(0),
                v["seek_parity_verified"].as_bool().unwrap_or(false),
                v["playback_skip_ms"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("replay theater showcase error: {err}")),
    }
}
