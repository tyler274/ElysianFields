use super::*;

pub(super) fn handle_run_gpu_pathtrace_tabletop_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_gpu_pathtrace_tabletop_showcase();
    let report_b = run_gpu_pathtrace_tabletop_showcase();
    let deterministic = report_a.report_digest == report_b.report_digest
        && report_a.all_passed == report_b.all_passed;
    let scene9_ok = report_a.scene9_tabletop.as_ref().is_some_and(|s9| {
        s9.passed
            && s9.width == SCENE9_DEFAULT_SIZE
            && s9.height == SCENE9_DEFAULT_SIZE
            && s9.solari_foil_psr_routed
            && s9.nan_pixel_count == 0
            && s9.leaked_bytes == 0
    });
    let scene10_ok = report_a.scene10_hosiery_ii.as_ref().is_some_and(|s10| {
        s10.passed
            && s10.width == SCENE10_DEFAULT_SIZE
            && s10.height == SCENE10_DEFAULT_SIZE
            && s10.solari_hosiery_psr_routed
            && s10.spec_masked_out_pixel_count > 0
            && s10.nan_pixel_count == 0
            && s10.leaked_bytes == 0
    });
    let passed = report_a.all_passed
        && scene9_ok
        && scene10_ok
        && report_a.total_nan_pixels == 0
        && report_a.total_leaked_bytes == 0
        && report_a.error_message.is_none()
        && report_a.report_digest != 0
        && deterministic;

    let s9 = report_a.scene9_tabletop.as_ref();
    let s10 = report_a.scene10_hosiery_ii.as_ref();
    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "backend_kind": report_a.adapter.backend_kind.label(),
        "adapter_name": report_a.adapter.adapter_name,
        "api_backend": report_a.adapter.api_backend,
        "driver_info": report_a.adapter.driver_info,
        "skipped_no_adapter": report_a.adapter.skipped_no_adapter,
        "scene9_passed": s9.is_some_and(|r| r.passed),
        "scene9_psnr_db": s9.map(|r| r.psnr_db),
        "scene9_solari_foil_psr_routed": s9.is_some_and(|r| r.solari_foil_psr_routed),
        "scene10_passed": s10.is_some_and(|r| r.passed),
        "scene10_psnr_db": s10.map(|r| r.psnr_db),
        "scene10_solari_hosiery_psr_routed": s10.is_some_and(|r| r.solari_hosiery_psr_routed),
        "scene10_spec_masked_out_pixel_count": s10.map(|r| r.spec_masked_out_pixel_count),
        "total_nan_pixels": report_a.total_nan_pixels,
        "total_leaked_bytes": report_a.total_leaked_bytes,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_upscaler_framegen_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_upscaler_framegen_showcase();
    let report_b = run_upscaler_framegen_showcase();
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_budgets_ok
        && report_a.capability_matrix_count == 7
        && report_a.desktop_jitter_phases > 0
        && report_a.neural_dvsm_kv_cache_bytes == 0
        && !report_a.dlss_rr_restir_policy.restir_enabled
        && report_a.desktop_negotiation.selected == UpscalerBackend::DlssRayReconstruction
        && report_a.mobile_negotiation.fallback_applied
        && report_a.webgpu_negotiation.fallback_applied
        && report_a.desktop_framegen.vram_within_budget
        && report_a.desktop_framegen.latency_within_cap
        && report_a.mobile_framegen.vram_within_budget
        && report_a.mobile_framegen.latency_within_cap
        && report_a.webgpu_framegen.vram_within_budget
        && report_a.webgpu_framegen.latency_within_cap
        && report_a.report_digest != 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "all_budgets_ok": report_a.all_budgets_ok,
        "capability_matrix_count": report_a.capability_matrix_count,
        "desktop_upscaler": report_a.desktop_negotiation.selected.label(),
        "mobile_upscaler": report_a.mobile_negotiation.selected.label(),
        "mobile_fallback_applied": report_a.mobile_negotiation.fallback_applied,
        "webgpu_upscaler": report_a.webgpu_negotiation.selected.label(),
        "webgpu_fallback_applied": report_a.webgpu_negotiation.fallback_applied,
        "desktop_jitter_phases": report_a.desktop_jitter_phases,
        "dlss_rr_restir_enabled": report_a.dlss_rr_restir_policy.restir_enabled,
        "desktop_framegen_mode": report_a.desktop_framegen.active_mode.label(),
        "mobile_framegen_mode": report_a.mobile_framegen.active_mode.label(),
        "webgpu_framegen_mode": report_a.webgpu_framegen.active_mode.label(),
        "viewport_pass_count_desktop": report_a.viewport_pass_count_desktop,
        "neural_dvsm_kv_cache_bytes": report_a.neural_dvsm_kv_cache_bytes,
        "virtual_geometry_page_bytes": report_a.virtual_geometry_page_bytes,
        "virtual_geometry_visible_clusters": report_a.virtual_geometry_visible_clusters,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_vrm_summon_rig_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_vrm_summon_rig_showcase();
    let report_b = run_vrm_summon_rig_showcase();
    let deterministic = report_a == report_b && report_a.digest == report_b.digest;
    let passed = report_a.all_invariants_passed
        && report_a.hair_sim_all_finite
        && report_a.all_skip_modes_zero_ms
        && report_a.binding_count == 2
        && report_a.spring_chain_count > 0
        && report_a.spring_node_count > 0
        && report_a.collider_capsule_count > 0
        && report_a.hosiery_preset_count == 7
        && report_a.card_foil_finish_count == 4
        && report_a.choreography_plan_count > 0
        && report_a.total_emitted_events > 0
        && report_a.digest != 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "all_invariants_passed": report_a.all_invariants_passed,
        "binding_count": report_a.binding_count,
        "spring_chain_count": report_a.spring_chain_count,
        "spring_node_count": report_a.spring_node_count,
        "collider_capsule_count": report_a.collider_capsule_count,
        "hair_sim_all_finite": report_a.hair_sim_all_finite,
        "hosiery_preset_count": report_a.hosiery_preset_count,
        "card_foil_finish_count": report_a.card_foil_finish_count,
        "choreography_plan_count": report_a.choreography_plan_count,
        "total_emitted_events": report_a.total_emitted_events,
        "all_skip_modes_zero_ms": report_a.all_skip_modes_zero_ms,
        "digest": report_a.digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn aggregate_g43_readiness(pathtrace: &Value, upscaler: &Value, vrm: &Value) -> Value {
    let pathtrace_tabletop_ready = pathtrace["passed"].as_bool() == Some(true);
    let upscaler_framegen_ready = upscaler["passed"].as_bool() == Some(true);
    let vrm_summon_rig_ready = vrm["passed"].as_bool() == Some(true);
    let showcase_deterministic = pathtrace["deterministic"].as_bool() == Some(true)
        && upscaler["deterministic"].as_bool() == Some(true)
        && vrm["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !pathtrace_tabletop_ready {
        blocking_issues.push("g43_gpu_pathtrace_tabletop_scenes9_10");
    }
    if !upscaler_framegen_ready {
        blocking_issues.push("g43_upscaler_framegen_bridge");
    }
    if !vrm_summon_rig_ready {
        blocking_issues.push("g43_vrm_summon_rig_bridge");
    }
    if !showcase_deterministic {
        blocking_issues.push("g43_showcase_nondeterministic");
    }

    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            pathtrace["report_digest"].as_u64().unwrap_or(0),
            upscaler["report_digest"].as_u64().unwrap_or(0),
            vrm["digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "pathtrace_tabletop_ready": pathtrace_tabletop_ready,
        "upscaler_framegen_ready": upscaler_framegen_ready,
        "vrm_summon_rig_ready": vrm_summon_rig_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "gpu_pathtrace_tabletop": {
            "backend_kind": pathtrace["backend_kind"],
            "adapter_name": pathtrace["adapter_name"],
            "skipped_no_adapter": pathtrace["skipped_no_adapter"],
            "scene9_passed": pathtrace["scene9_passed"],
            "scene9_psnr_db": pathtrace["scene9_psnr_db"],
            "scene10_passed": pathtrace["scene10_passed"],
            "scene10_psnr_db": pathtrace["scene10_psnr_db"],
            "total_nan_pixels": pathtrace["total_nan_pixels"],
            "total_leaked_bytes": pathtrace["total_leaked_bytes"],
            "report_digest": pathtrace["report_digest"],
        },
        "upscaler_framegen_bridge": {
            "capability_matrix_count": upscaler["capability_matrix_count"],
            "desktop_upscaler": upscaler["desktop_upscaler"],
            "mobile_upscaler": upscaler["mobile_upscaler"],
            "webgpu_upscaler": upscaler["webgpu_upscaler"],
            "dlss_rr_restir_enabled": upscaler["dlss_rr_restir_enabled"],
            "neural_dvsm_kv_cache_bytes": upscaler["neural_dvsm_kv_cache_bytes"],
            "report_digest": upscaler["report_digest"],
        },
        "vrm_summon_rig_bridge": {
            "binding_count": vrm["binding_count"],
            "spring_chain_count": vrm["spring_chain_count"],
            "hosiery_preset_count": vrm["hosiery_preset_count"],
            "card_foil_finish_count": vrm["card_foil_finish_count"],
            "all_skip_modes_zero_ms": vrm["all_skip_modes_zero_ms"],
            "digest": vrm["digest"],
        },
    })
}

pub(super) fn handle_check_g43_pathtrace_upscaler_vrm_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let pathtrace = handle_run_gpu_pathtrace_tabletop_showcase(&empty)?;
    let upscaler = handle_run_upscaler_framegen_showcase(&empty)?;
    let vrm = handle_run_vrm_summon_rig_showcase(&empty)?;
    Ok(aggregate_g43_readiness(&pathtrace, &upscaler, &vrm))
}

pub(super) fn format_g43_pathtrace_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "backend={}, adapter={}, skipped_no_adapter={}, s9={}, s10={}, nan={}, leaked={}, det={}",
                v["backend_kind"].as_str().unwrap_or("unknown"),
                v["adapter_name"].as_str().unwrap_or("unknown"),
                v["skipped_no_adapter"].as_bool().unwrap_or(true),
                v["scene9_passed"].as_bool().unwrap_or(false),
                v["scene10_passed"].as_bool().unwrap_or(false),
                v["total_nan_pixels"].as_u64().unwrap_or(u64::MAX),
                v["total_leaked_bytes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("pathtrace tabletop showcase error: {err}")),
    }
}

pub(super) fn format_g43_upscaler_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "backends={}, desktop={}, mobile_fb={}, webgpu_fb={}, restir={}, kv_bytes={}, det={}",
                v["capability_matrix_count"].as_u64().unwrap_or(0),
                v["desktop_upscaler"].as_str().unwrap_or("unknown"),
                v["mobile_fallback_applied"].as_bool().unwrap_or(false),
                v["webgpu_fallback_applied"].as_bool().unwrap_or(false),
                v["dlss_rr_restir_enabled"].as_bool().unwrap_or(true),
                v["neural_dvsm_kv_cache_bytes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("upscaler framegen showcase error: {err}")),
    }
}

pub(super) fn format_g43_vrm_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "bindings={}, chains={}, hosiery={}, foils={}, plans={}, skip_0ms={}, finite={}, det={}",
                v["binding_count"].as_u64().unwrap_or(0),
                v["spring_chain_count"].as_u64().unwrap_or(0),
                v["hosiery_preset_count"].as_u64().unwrap_or(0),
                v["card_foil_finish_count"].as_u64().unwrap_or(0),
                v["choreography_plan_count"].as_u64().unwrap_or(0),
                v["all_skip_modes_zero_ms"].as_bool().unwrap_or(false),
                v["hair_sim_all_finite"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("vrm summon rig showcase error: {err}")),
    }
}

pub(super) fn handle_run_oracle_rule_compiler_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_oracle_rule_compiler_showcase();
    let report_b = run_oracle_rule_compiler_showcase();
    let deterministic = report_a == report_b && report_a.digest_hex == report_b.digest_hex;
    let audit = &report_a.corpus_audit;
    let showcase_card_count = report_a.showcase_cards.len();
    let passed = audit.total_cards > 0
        && audit.total_clauses > 0
        && audit.clause_compiled_bps >= 8_000
        && showcase_card_count > 0
        && report_a.showcase_clean_count == showcase_card_count
        && !report_a.digest_hex.is_empty()
        && deterministic;

    Ok(json!({
        "passed": passed,
        "corpus_label": audit.corpus_label,
        "total_cards": audit.total_cards,
        "total_clauses": audit.total_clauses,
        "compiled_cards": audit.compiled_cards,
        "partial_cards": audit.partial_cards,
        "fallback_cards": audit.fallback_cards,
        "compiled_bps": audit.compiled_bps,
        "clause_compiled_bps": audit.clause_compiled_bps,
        "layouts_covered": audit.layouts_covered,
        "factory_families_covered": audit.factory_families_covered,
        "showcase_card_count": showcase_card_count,
        "showcase_clean_count": report_a.showcase_clean_count,
        "digest_hex": report_a.digest_hex,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_commander_chaos_sim_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_commander_chaos_sim_showcase().map_err(|err| {
        EngineMcpError::InvalidParams(format!("commander chaos sim failed: {err}"))
    })?;
    let report_b = run_commander_chaos_sim_showcase().map_err(|err| {
        EngineMcpError::InvalidParams(format!("commander chaos sim failed: {err}"))
    })?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let m = &report_a.metrics;
    let b = &report_a.bridges;
    let passed = report_a.all_checks_passed
        && m.total_pods == 1_000
        && m.invariants.is_clean()
        && b.all_bridges_ok
        && report_a.report_digest != 0
        && deterministic;

    Ok(json!({
        "passed": passed,
        "all_checks_passed": report_a.all_checks_passed,
        "total_pods": m.total_pods,
        "pods_4p": m.pods_4p,
        "pods_5p": m.pods_5p,
        "pods_6p": m.pods_6p,
        "winner_pods": m.winner_pods,
        "simultaneous_draw_pods": m.simultaneous_draw_pods,
        "mandatory_loop_draw_pods": m.mandatory_loop_draw_pods,
        "total_eliminations": m.total_eliminations,
        "total_commander_damage_kills": m.total_commander_damage_kills,
        "total_subgame_cap_rejections": m.total_subgame_cap_rejections,
        "total_optional_loop_escapes": m.total_optional_loop_escapes,
        "total_violations": m.invariants.total_violations,
        "all_bridges_ok": b.all_bridges_ok,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_check_g44_formal_ratchet_v_summary(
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

    let ratchet_ok = ratchet_kani >= 34
        && ratchet_verus >= 66
        && ratchet_lean >= 105
        && workspace_kani_harness_count >= ratchet_kani
        && verus_proof_fn_count >= ratchet_verus
        && lean_theorem_count >= ratchet_lean;
    let passed = formal_a.all_models_verified
        && formal_kani_total >= 27
        && workspace_kani_harness_count >= 34
        && verus_module_count >= 8
        && verus_proof_fn_count >= 66
        && lean_module_count >= 5
        && lean_theorem_count >= 105
        && ratchet_ok
        && zero_escapes
        && deterministic;

    let ratchet_digest = fnv1a_64(
        format!(
            "fv5|kani={formal_kani_total}/{workspace_kani_harness_count}/{ratchet_kani}|verus={verus_proof_fn_count}/{verus_module_count}/{ratchet_verus}|lean={lean_theorem_count}/{lean_module_count}/{ratchet_lean}|escapes={proof_escapes}|{passed}"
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
        "formal_kani_fv5_harness_count": FORMAL_KANI_FV5_HARNESS_COUNT,
        "gpu_arena_kani_harness_count": gpu_arena_kani_count,
        "workspace_kani_harness_count": workspace_kani_harness_count,
        "verus_module_count": verus_module_count,
        "verus_proof_fn_count": verus_proof_fn_count,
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

pub(super) fn aggregate_g44_readiness(oracle: &Value, chaos: &Value, fv5: &Value) -> Value {
    let oracle_compiler_ready =
        oracle["passed"].as_bool() == Some(true) && oracle["deterministic"].as_bool() == Some(true);
    let chaos_simulator_ready =
        chaos["passed"].as_bool() == Some(true) && chaos["deterministic"].as_bool() == Some(true);
    let formal_ratchet_v_ready =
        fv5["passed"].as_bool() == Some(true) && fv5["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = oracle["deterministic"].as_bool() == Some(true)
        && chaos["deterministic"].as_bool() == Some(true)
        && fv5["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !oracle_compiler_ready {
        blocking_issues.push("g44_oracle_rule_compiler_showcase");
    }
    if !chaos_simulator_ready {
        blocking_issues.push("g44_commander_chaos_sim_1000_pods");
    }
    if !formal_ratchet_v_ready {
        blocking_issues.push("g44_formal_ratchet_5_kani34_verus66_lean105");
    }
    if !showcase_deterministic {
        blocking_issues.push("g44_showcase_nondeterministic");
    }

    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            oracle["digest_hex"].as_str().unwrap_or(""),
            chaos["report_digest"].as_u64().unwrap_or(0),
            fv5["ratchet_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "oracle_compiler_ready": oracle_compiler_ready,
        "chaos_simulator_ready": chaos_simulator_ready,
        "formal_ratchet_v_ready": formal_ratchet_v_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "oracle_rule_compiler": {
            "total_cards": oracle["total_cards"],
            "total_clauses": oracle["total_clauses"],
            "compiled_bps": oracle["compiled_bps"],
            "clause_compiled_bps": oracle["clause_compiled_bps"],
            "showcase_clean_count": oracle["showcase_clean_count"],
            "digest_hex": oracle["digest_hex"],
        },
        "commander_chaos_simulator": {
            "total_pods": chaos["total_pods"],
            "pods_4p": chaos["pods_4p"],
            "pods_5p": chaos["pods_5p"],
            "pods_6p": chaos["pods_6p"],
            "total_violations": chaos["total_violations"],
            "all_bridges_ok": chaos["all_bridges_ok"],
            "report_digest": chaos["report_digest"],
        },
        "formal_ratchet_v": {
            "workspace_kani_harness_count": fv5["workspace_kani_harness_count"],
            "verus_proof_fn_count": fv5["verus_proof_fn_count"],
            "lean_theorem_count": fv5["lean_theorem_count"],
            "proof_escapes": fv5["proof_escapes"],
            "ratchet_digest": fv5["ratchet_digest"],
        },
    })
}

pub(super) fn handle_check_g44_oracle_chaos_fv5_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let oracle = handle_run_oracle_rule_compiler_showcase(&empty)?;
    let chaos = handle_run_commander_chaos_sim_showcase(&empty)?;
    let fv5 = handle_check_g44_formal_ratchet_v_summary(&empty)?;
    Ok(aggregate_g44_readiness(&oracle, &chaos, &fv5))
}

pub(super) fn format_g44_oracle_compiler_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "cards={}, clauses={}, card_bps={}, clause_bps={}, showcase={}/{}, det={}",
                v["total_cards"].as_u64().unwrap_or(0),
                v["total_clauses"].as_u64().unwrap_or(0),
                v["compiled_bps"].as_u64().unwrap_or(0),
                v["clause_compiled_bps"].as_u64().unwrap_or(0),
                v["showcase_clean_count"].as_u64().unwrap_or(0),
                v["showcase_card_count"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("oracle rule compiler showcase error: {err}")),
    }
}

pub(super) fn format_g44_chaos_sim_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "pods={}({}/{}/{}), violations={}, bridges={}, cmd_kills={}, subgame_caps={}, det={}",
                v["total_pods"].as_u64().unwrap_or(0),
                v["pods_4p"].as_u64().unwrap_or(0),
                v["pods_5p"].as_u64().unwrap_or(0),
                v["pods_6p"].as_u64().unwrap_or(0),
                v["total_violations"].as_u64().unwrap_or(u64::MAX),
                v["all_bridges_ok"].as_bool().unwrap_or(false),
                v["total_commander_damage_kills"].as_u64().unwrap_or(0),
                v["total_subgame_cap_rejections"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("commander chaos sim showcase error: {err}")),
    }
}

pub(super) fn format_g44_fv5_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "kani={}, verus={}({}mods), lean={}({}mods), escapes={}, ratchet_ok={}, det={}",
                v["workspace_kani_harness_count"].as_u64().unwrap_or(0),
                v["verus_proof_fn_count"].as_u64().unwrap_or(0),
                v["verus_module_count"].as_u64().unwrap_or(0),
                v["lean_theorem_count"].as_u64().unwrap_or(0),
                v["lean_module_count"].as_u64().unwrap_or(0),
                v["proof_escapes"].as_u64().unwrap_or(u64::MAX),
                v["ratchet_baseline_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("g44 formal ratchet v error: {err}")),
    }
}

pub(super) fn handle_run_tabletop_hud_ux_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_tabletop_hud_ux_showcase();
    let report_b = run_tabletop_hud_ux_showcase();
    let deterministic = report_a == report_b && report_a.digest == report_b.digest;
    let passed = report_a.all_passed
        && report_a.all_member_ids_preserved
        && report_a.token_count_tested == 1_024
        && report_a.autotap_life_cost == 0
        && report_a.autotap_utility_preserved
        && report_a.autotap_override_and_undo_verified
        && report_a.stack_top_resolves_first
        && report_a.priority_holder_marked
        && report_a.telemetry_hud_budget_ok
        && report_a.digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "deterministic": deterministic,
        "token_count_tested": report_a.token_count_tested,
        "grouping_stack_count": report_a.grouping_stack_count,
        "grouping_sub_bucket_count": report_a.grouping_sub_bucket_count,
        "grouping_compression_ratio_x100": report_a.grouping_compression_ratio_x100,
        "all_member_ids_preserved": report_a.all_member_ids_preserved,
        "autotap_tapped_count": report_a.autotap_tapped_count,
        "autotap_life_cost": report_a.autotap_life_cost,
        "autotap_utility_preserved": report_a.autotap_utility_preserved,
        "autotap_override_and_undo_verified": report_a.autotap_override_and_undo_verified,
        "stack_raw_entries": report_a.stack_raw_entries,
        "stack_cluster_count": report_a.stack_cluster_count,
        "stack_top_resolves_first": report_a.stack_top_resolves_first,
        "priority_holder_marked": report_a.priority_holder_marked,
        "contextual_hint_count": report_a.contextual_hint_count,
        "telemetry_hud_min_contrast_x100": report_a.telemetry_hud_min_contrast_x100,
        "telemetry_hud_budget_ok": report_a.telemetry_hud_budget_ok,
        "telemetry_hud_digest": report_a.telemetry_hud_digest,
        "digest": report_a.digest,
    }))
}

pub(super) fn handle_run_tutorial_campaign_coach_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_tutorial_campaign_coach_showcase();
    let report_b = run_tutorial_campaign_coach_showcase();
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.lessons_completed == 5
        && report_a.total_steps_completed == 20
        && report_a.hint_escalation_verified
        && report_a.undo_parity_verified
        && report_a.save_profile_verified
        && report_a.mastery.all_lessons_complete
        && report_a.mastery.overall_mastery_pct >= 90
        && report_a.save_checksum_fnv1a64 != 0
        && report_a.report_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "seed": report_a.seed,
        "lessons_completed": report_a.lessons_completed,
        "total_steps_completed": report_a.total_steps_completed,
        "hint_escalation_verified": report_a.hint_escalation_verified,
        "undo_parity_verified": report_a.undo_parity_verified,
        "save_profile_verified": report_a.save_profile_verified,
        "all_lessons_complete": report_a.mastery.all_lessons_complete,
        "overall_mastery_pct": report_a.mastery.overall_mastery_pct,
        "total_undos_performed": report_a.mastery.total_undos_performed,
        "save_checksum_fnv1a64": report_a.save_checksum_fnv1a64,
        "report_digest": report_a.report_digest,
    }))
}

pub(super) fn handle_run_corpus_ingestor_bridge_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_corpus_ingestor_bridge_showcase();
    let report_b = run_corpus_ingestor_bridge_showcase();
    let deterministic =
        report_a == report_b && report_a.bundle.bundle_sha256 == report_b.bundle.bundle_sha256;
    let passed = report_a.showcase_passed
        && report_a.gates.all_five_sources_verified
        && report_a.gates.tamper_and_network_rejected
        && report_a.gates.regression_rejected
        && report_a.gates.passed_checks == report_a.gates.total_checks
        && report_a.bundle.sources_present == 5
        && report_a.bundle.offline_only
        && !report_a.bundle.bundle_sha256.is_empty()
        && report_a.diff_summary.monotonic_passed
        && report_a.bridged_metrics.bulk_ratchet_passed
        && deterministic;
    Ok(json!({
        "passed": passed,
        "showcase_passed": report_a.showcase_passed,
        "deterministic": deterministic,
        "bundle_id": report_a.bundle.bundle_id,
        "sources_present": report_a.bundle.sources_present,
        "bundle_sha256": report_a.bundle.bundle_sha256,
        "offline_only": report_a.bundle.offline_only,
        "total_checks": report_a.gates.total_checks,
        "passed_checks": report_a.gates.passed_checks,
        "all_five_sources_verified": report_a.gates.all_five_sources_verified,
        "tamper_and_network_rejected": report_a.gates.tamper_and_network_rejected,
        "regression_rejected": report_a.gates.regression_rejected,
        "diff_monotonic_passed": report_a.diff_summary.monotonic_passed,
        "mtgjson_stream_cards": report_a.bridged_metrics.mtgjson_stream_cards,
        "committed_ratchet_target_cards": report_a.bridged_metrics.committed_ratchet_target_cards,
        "bulk_campaign_cards": report_a.bridged_metrics.bulk_campaign_cards,
        "bulk_auto_complete_cards": report_a.bridged_metrics.bulk_auto_complete_cards,
        "bulk_ratchet_passed": report_a.bridged_metrics.bulk_ratchet_passed,
        "judge_scenarios_available": report_a.bridged_metrics.judge_scenarios_available,
        "corpus_bridge_hash": report_a.bridged_metrics.corpus_bridge_hash,
    }))
}

pub(super) fn aggregate_g45_readiness(hud: &Value, coach: &Value, corpus: &Value) -> Value {
    let tabletop_hud_ux_ready =
        hud["passed"].as_bool() == Some(true) && hud["deterministic"].as_bool() == Some(true);
    let tutorial_coach_ready =
        coach["passed"].as_bool() == Some(true) && coach["deterministic"].as_bool() == Some(true);
    let corpus_bridge_ready =
        corpus["passed"].as_bool() == Some(true) && corpus["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = hud["deterministic"].as_bool() == Some(true)
        && coach["deterministic"].as_bool() == Some(true)
        && corpus["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !tabletop_hud_ux_ready {
        blocking_issues.push("g45_tabletop_hud_ux_showcase");
    }
    if !tutorial_coach_ready {
        blocking_issues.push("g45_tutorial_campaign_coach_showcase");
    }
    if !corpus_bridge_ready {
        blocking_issues.push("g45_corpus_ingestor_bridge_showcase");
    }
    if !showcase_deterministic {
        blocking_issues.push("g45_showcase_nondeterministic");
    }

    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            hud["digest"].as_u64().unwrap_or(0),
            coach["report_digest"].as_u64().unwrap_or(0),
            corpus["bundle_sha256"].as_str().unwrap_or(""),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "tabletop_hud_ux_ready": tabletop_hud_ux_ready,
        "tutorial_coach_ready": tutorial_coach_ready,
        "corpus_bridge_ready": corpus_bridge_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "tabletop_hud_ux": {
            "token_count_tested": hud["token_count_tested"],
            "grouping_sub_bucket_count": hud["grouping_sub_bucket_count"],
            "all_member_ids_preserved": hud["all_member_ids_preserved"],
            "autotap_life_cost": hud["autotap_life_cost"],
            "digest": hud["digest"],
        },
        "tutorial_campaign_coach": {
            "lessons_completed": coach["lessons_completed"],
            "total_steps_completed": coach["total_steps_completed"],
            "overall_mastery_pct": coach["overall_mastery_pct"],
            "save_profile_verified": coach["save_profile_verified"],
            "report_digest": coach["report_digest"],
        },
        "corpus_ingestor_bridge": {
            "sources_present": corpus["sources_present"],
            "passed_checks": corpus["passed_checks"],
            "total_checks": corpus["total_checks"],
            "bundle_sha256": corpus["bundle_sha256"],
            "diff_monotonic_passed": corpus["diff_monotonic_passed"],
        },
    })
}

pub(super) fn handle_check_g45_hud_coach_corpus_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let hud = handle_run_tabletop_hud_ux_showcase(&empty)?;
    let coach = handle_run_tutorial_campaign_coach_showcase(&empty)?;
    let corpus = handle_run_corpus_ingestor_bridge_showcase(&empty)?;
    Ok(aggregate_g45_readiness(&hud, &coach, &corpus))
}

pub(super) fn format_g45_tabletop_hud_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "tokens={}, stacks={}, sub_buckets={}, ids_ok={}, tap_life={}, stack_top={}, prio={}, det={}",
                v["token_count_tested"].as_u64().unwrap_or(0),
                v["grouping_stack_count"].as_u64().unwrap_or(0),
                v["grouping_sub_bucket_count"].as_u64().unwrap_or(0),
                v["all_member_ids_preserved"].as_bool().unwrap_or(false),
                v["autotap_life_cost"].as_u64().unwrap_or(u64::MAX),
                v["stack_top_resolves_first"].as_bool().unwrap_or(false),
                v["priority_holder_marked"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("tabletop hud ux showcase error: {err}")),
    }
}

pub(super) fn format_g45_tutorial_coach_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "lessons={}, steps={}, mastery={}%, hints={}, undo={}, save={}, det={}",
                v["lessons_completed"].as_u64().unwrap_or(0),
                v["total_steps_completed"].as_u64().unwrap_or(0),
                v["overall_mastery_pct"].as_u64().unwrap_or(0),
                v["hint_escalation_verified"].as_bool().unwrap_or(false),
                v["undo_parity_verified"].as_bool().unwrap_or(false),
                v["save_profile_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("tutorial campaign coach showcase error: {err}"),
        ),
    }
}

pub(super) fn format_g45_corpus_ingestor_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "sources={}, checks={}/{}, tamper_net_rej={}, reg_rej={}, diff_ok={}, bulk_ok={}, det={}",
                v["sources_present"].as_u64().unwrap_or(0),
                v["passed_checks"].as_u64().unwrap_or(0),
                v["total_checks"].as_u64().unwrap_or(0),
                v["tamper_and_network_rejected"].as_bool().unwrap_or(false),
                v["regression_rejected"].as_bool().unwrap_or(false),
                v["diff_monotonic_passed"].as_bool().unwrap_or(false),
                v["bulk_ratchet_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("corpus ingestor bridge showcase error: {err}"),
        ),
    }
}

pub(super) fn handle_run_hsrmd_stage_compiler_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_hsrmd_stage_compiler_showcase();
    let report_b = run_hsrmd_stage_compiler_showcase();
    let deterministic = report_a == report_b && report_a.normal_digest == report_b.normal_digest;
    let passed = report_a.act_id == "book-01-act-05"
        && report_a.campaign_main_books == 7
        && report_a.campaign_novellas == 16
        && report_a.campaign_total_acts == 51
        && report_a.direction_cues_parsed == 5
        && report_a.omnivoice_tags_extracted >= 5
        && report_a.boss_phase_transitions == 1
        && report_a.vfx_choreographies_compiled >= 1
        && report_a.skip_duration_ms == 0
        && report_a.skip_blocking_ms == 0
        && report_a.spoiler_firewall_passed
        && report_a.early_leak_blocked_fail_closed
        && report_a.late_volume_reveal_permitted
        && report_a.commercial_gate_passed
        && report_a.normal_digest != 0
        && report_a.turbo_digest != 0
        && report_a.skip_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "act_id": report_a.act_id,
        "volume_id": report_a.volume_id,
        "narrator_persona": report_a.narrator_persona,
        "campaign_main_books": report_a.campaign_main_books,
        "campaign_novellas": report_a.campaign_novellas,
        "campaign_total_acts": report_a.campaign_total_acts,
        "direction_cues_parsed": report_a.direction_cues_parsed,
        "omnivoice_tags_extracted": report_a.omnivoice_tags_extracted,
        "boss_phase_transitions": report_a.boss_phase_transitions,
        "vfx_choreographies_compiled": report_a.vfx_choreographies_compiled,
        "frame_count": report_a.frame_count,
        "normal_duration_ms": report_a.normal_duration_ms,
        "turbo_duration_ms": report_a.turbo_duration_ms,
        "skip_duration_ms": report_a.skip_duration_ms,
        "skip_blocking_ms": report_a.skip_blocking_ms,
        "spoiler_firewall_passed": report_a.spoiler_firewall_passed,
        "early_leak_blocked_fail_closed": report_a.early_leak_blocked_fail_closed,
        "late_volume_reveal_permitted": report_a.late_volume_reveal_permitted,
        "commercial_gate_passed": report_a.commercial_gate_passed,
        "commercial_fallback_substitutions": report_a.commercial_fallback_substitutions,
        "camera_shots_count": report_a.camera_shots_used.len(),
        "music_states_count": report_a.music_states_visited.len(),
        "normal_digest": report_a.normal_digest,
        "turbo_digest": report_a.turbo_digest,
        "skip_digest": report_a.skip_digest,
    }))
}

pub(super) fn handle_run_audiobook_cast_export_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_audiobook_cast_export_showcase();
    let report_b = run_audiobook_cast_export_showcase();
    let deterministic = report_a == report_b
        && report_a.manifest_sha256_commercial == report_b.manifest_sha256_commercial
        && report_a.manifest_sha256_non_commercial == report_b.manifest_sha256_non_commercial;
    let commercial_gate_passed = report_a.commercial_gate_status.is_passed();
    let commercial_blocked_probe_passed = report_a.commercial_blocked_probe_status.is_passed();
    let sha256_nist_vectors_passed = report_a.sha256_nist_vectors_status.is_passed();
    let passed = report_a.all_invariants_passed
        && commercial_gate_passed
        && commercial_blocked_probe_passed
        && sha256_nist_vectors_passed
        && report_a.pronunciation_gap_report.passed
        && report_a.commercial_fallback_count == 3
        && report_a.non_commercial_cloned_count == 3
        && !report_a.manifest_sha256_commercial.is_empty()
        && !report_a.manifest_sha256_non_commercial.is_empty()
        && report_a.manifest_sha256_commercial != report_a.manifest_sha256_non_commercial
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_invariants_passed": report_a.all_invariants_passed,
        "deterministic": deterministic,
        "schema_version": report_a.schema_version,
        "narrator_name": report_a.narrator_name,
        "narrator_voice_id": report_a.narrator_voice_id,
        "commercial_gate_passed": commercial_gate_passed,
        "commercial_blocked_probe_passed": commercial_blocked_probe_passed,
        "commercial_fallback_count": report_a.commercial_fallback_count,
        "non_commercial_cloned_count": report_a.non_commercial_cloned_count,
        "pronunciation_lexicon_passed": report_a.pronunciation_gap_report.passed,
        "pronunciation_entries": report_a.pronunciation_gap_report.entry_count,
        "pronunciation_complete_entries": report_a.pronunciation_gap_report.complete_entry_count,
        "stem_track_cue_count": report_a.commercial_snapshot.stem_track_cues.len(),
        "manifest_sha256_commercial": report_a.manifest_sha256_commercial,
        "manifest_sha256_non_commercial": report_a.manifest_sha256_non_commercial,
        "sha256_nist_vectors_passed": sha256_nist_vectors_passed,
        "invariant_check_count": report_a.invariant_checks.len(),
    }))
}

pub(super) fn handle_run_inscryption_genre_bridge_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_inscryption_genre_bridge_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("genre bridge failed: {err}")))?;
    let report_b = run_inscryption_genre_bridge_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("genre bridge failed: {err}")))?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.total_genre_nodes == 6
        && report_a.live_genre_nodes == 5
        && report_a.legal_transition_edges == 16
        && report_a.blocked_transition_edges == 20
        && report_a.zero_ms_skip_verified
        && report_a.context_preserved_verified
        && report_a.rollback_verified
        && report_a.snapshot_restore_verified
        && report_a.dormant_clinic_audit.isolated
        && report_a.roguelike_boss_defeated
        && report_a.pvpve_economy_conserved
        && report_a.stage3d_skip_blocking_ms == 0
        && report_a.report_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_checks_passed": report_a.all_checks_passed,
        "deterministic": deterministic,
        "seed": report_a.seed,
        "total_genre_nodes": report_a.total_genre_nodes,
        "live_genre_nodes": report_a.live_genre_nodes,
        "legal_transition_edges": report_a.legal_transition_edges,
        "blocked_transition_edges": report_a.blocked_transition_edges,
        "transitions_committed": report_a.transitions_committed,
        "zero_ms_skip_verified": report_a.zero_ms_skip_verified,
        "context_preserved_verified": report_a.context_preserved_verified,
        "rollback_verified": report_a.rollback_verified,
        "snapshot_restore_verified": report_a.snapshot_restore_verified,
        "dormant_clinic_isolated": report_a.dormant_clinic_audit.isolated,
        "shell_modes_launched": report_a.shell_modes_launched,
        "roguelike_boss_defeated": report_a.roguelike_boss_defeated,
        "roguelike_nodes_cleared": report_a.roguelike_nodes_cleared,
        "pvpve_economy_conserved": report_a.pvpve_economy_conserved,
        "pvpve_player_count": report_a.pvpve_player_count,
        "stage3d_frame_count": report_a.stage3d_frame_count,
        "stage3d_skip_blocking_ms": report_a.stage3d_skip_blocking_ms,
        "duel_modes_verified": report_a.duel_modes_verified,
        "report_digest": report_a.report_digest,
    }))
}

pub(super) fn aggregate_g46_readiness(hsrmd: &Value, audio: &Value, genre: &Value) -> Value {
    let hsrmd_stage_compiler_ready =
        hsrmd["passed"].as_bool() == Some(true) && hsrmd["deterministic"].as_bool() == Some(true);
    let audiobook_cast_export_ready =
        audio["passed"].as_bool() == Some(true) && audio["deterministic"].as_bool() == Some(true);
    let genre_bridge_ready =
        genre["passed"].as_bool() == Some(true) && genre["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = hsrmd["deterministic"].as_bool() == Some(true)
        && audio["deterministic"].as_bool() == Some(true)
        && genre["deterministic"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !hsrmd_stage_compiler_ready {
        blocking_issues.push("g46_hsrmd_stage_compiler_showcase");
    }
    if !audiobook_cast_export_ready {
        blocking_issues.push("g46_audiobook_cast_export_showcase");
    }
    if !genre_bridge_ready {
        blocking_issues.push("g46_inscryption_genre_bridge_showcase");
    }
    if !showcase_deterministic {
        blocking_issues.push("g46_showcase_nondeterministic");
    }

    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            hsrmd["normal_digest"].as_u64().unwrap_or(0),
            audio["manifest_sha256_commercial"].as_str().unwrap_or(""),
            genre["report_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );

    json!({
        "passed": passed,
        "hsrmd_stage_compiler_ready": hsrmd_stage_compiler_ready,
        "audiobook_cast_export_ready": audiobook_cast_export_ready,
        "genre_bridge_ready": genre_bridge_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "hsrmd_stage_compiler": {
            "act_id": hsrmd["act_id"],
            "campaign_total_acts": hsrmd["campaign_total_acts"],
            "direction_cues_parsed": hsrmd["direction_cues_parsed"],
            "spoiler_firewall_passed": hsrmd["spoiler_firewall_passed"],
            "skip_blocking_ms": hsrmd["skip_blocking_ms"],
            "normal_digest": hsrmd["normal_digest"],
        },
        "audiobook_cast_export": {
            "narrator_voice_id": audio["narrator_voice_id"],
            "commercial_fallback_count": audio["commercial_fallback_count"],
            "non_commercial_cloned_count": audio["non_commercial_cloned_count"],
            "manifest_sha256_commercial": audio["manifest_sha256_commercial"],
            "sha256_nist_vectors_passed": audio["sha256_nist_vectors_passed"],
        },
        "inscryption_genre_bridge": {
            "total_genre_nodes": genre["total_genre_nodes"],
            "legal_transition_edges": genre["legal_transition_edges"],
            "dormant_clinic_isolated": genre["dormant_clinic_isolated"],
            "zero_ms_skip_verified": genre["zero_ms_skip_verified"],
            "report_digest": genre["report_digest"],
        },
    })
}

pub(super) fn handle_check_g46_hsrmd_audiobook_genre_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let hsrmd = handle_run_hsrmd_stage_compiler_showcase(&empty)?;
    let audio = handle_run_audiobook_cast_export_showcase(&empty)?;
    let genre = handle_run_inscryption_genre_bridge_showcase(&empty)?;
    Ok(aggregate_g46_readiness(&hsrmd, &audio, &genre))
}

pub(super) fn format_g46_hsrmd_compiler_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "act={}, acts={}, cues={}, tags={}, boss={}, skip_ms={}, fw={}, leak_blk={}, comm={}, det={}",
                v["act_id"].as_str().unwrap_or(""),
                v["campaign_total_acts"].as_u64().unwrap_or(0),
                v["direction_cues_parsed"].as_u64().unwrap_or(0),
                v["omnivoice_tags_extracted"].as_u64().unwrap_or(0),
                v["boss_phase_transitions"].as_u64().unwrap_or(0),
                v["skip_blocking_ms"].as_u64().unwrap_or(u64::MAX),
                v["spoiler_firewall_passed"].as_bool().unwrap_or(false),
                v["early_leak_blocked_fail_closed"]
                    .as_bool()
                    .unwrap_or(false),
                v["commercial_gate_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("hsrmd stage compiler showcase error: {err}")),
    }
}

pub(super) fn format_g46_audiobook_export_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "narrator_ok={}, comm_fb={}, noncomm_cl={}, lex={}, nist={}, comm_blk={}, det={}",
                v["narrator_voice_id"].as_str() == Some("00613a3b-6460-4b4c-81df-13b06418310e"),
                v["commercial_fallback_count"].as_u64().unwrap_or(0),
                v["non_commercial_cloned_count"].as_u64().unwrap_or(0),
                v["pronunciation_lexicon_passed"].as_bool().unwrap_or(false),
                v["sha256_nist_vectors_passed"].as_bool().unwrap_or(false),
                v["commercial_blocked_probe_passed"]
                    .as_bool()
                    .unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("audiobook cast export showcase error: {err}"),
        ),
    }
}

pub(super) fn format_g46_genre_bridge_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "nodes={}/{}, edges={}/{}, skip0={}, ctx={}, rollback={}, clinic_iso={}, det={}",
                v["live_genre_nodes"].as_u64().unwrap_or(0),
                v["total_genre_nodes"].as_u64().unwrap_or(0),
                v["legal_transition_edges"].as_u64().unwrap_or(0),
                v["blocked_transition_edges"].as_u64().unwrap_or(0),
                v["zero_ms_skip_verified"].as_bool().unwrap_or(false),
                v["context_preserved_verified"].as_bool().unwrap_or(false),
                v["rollback_verified"].as_bool().unwrap_or(false),
                v["dormant_clinic_isolated"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("inscryption genre bridge showcase error: {err}"),
        ),
    }
}

pub(super) fn handle_run_holo_summon_director_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_holo_summon_director_showcase();
    let report_b = run_holo_summon_director_showcase();
    let deterministic = report_a == report_b && report_a.suite_digest == report_b.suite_digest;
    let passed = report_a.all_invariants_passed
        && report_a.total_entries == 15
        && report_a.tier_count == 5
        && report_a.pace_mode_count == 3
        && report_a.total_keyframes > 0
        && report_a.all_sorted_chronologically
        && report_a.all_skip_modes_zero_ms
        && report_a.all_safe_zones_clear
        && report_a.all_budgets_within_cap
        && report_a.all_final_board_digests_match
        && report_a.boss_phase2_verified
        && report_a.aeon_epiphany_verified
        && report_a.rejected_clipping_verified
        && report_a.suite_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_invariants_passed": report_a.all_invariants_passed,
        "deterministic": deterministic,
        "seed": report_a.seed,
        "total_entries": report_a.total_entries,
        "tier_count": report_a.tier_count,
        "pace_mode_count": report_a.pace_mode_count,
        "total_keyframes": report_a.total_keyframes,
        "all_sorted_chronologically": report_a.all_sorted_chronologically,
        "all_skip_modes_zero_ms": report_a.all_skip_modes_zero_ms,
        "all_safe_zones_clear": report_a.all_safe_zones_clear,
        "all_budgets_within_cap": report_a.all_budgets_within_cap,
        "all_final_board_digests_match": report_a.all_final_board_digests_match,
        "boss_phase2_verified": report_a.boss_phase2_verified,
        "aeon_epiphany_verified": report_a.aeon_epiphany_verified,
        "rejected_clipping_verified": report_a.rejected_clipping_verified,
        "suite_digest": report_a.suite_digest,
    }))
}

pub(super) fn handle_run_gpu_holo_summon_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_gpu_holo_summon_showcase();
    let report_b = run_gpu_holo_summon_showcase();
    let deterministic = report_a.report_digest == report_b.report_digest
        && report_a.all_passed == report_b.all_passed;
    let scene11_ok = report_a.scene11_holo_summon.as_ref().is_some_and(|s11| {
        s11.passed
            && s11.width == SCENE11_DEFAULT_SIZE
            && s11.height == SCENE11_DEFAULT_SIZE
            && s11.nan_pixel_count == 0
            && s11.leaked_bytes == 0
            && s11.holo_silhouette_pixel_count > 0
            && s11.hosiery_spec_active_pixel_count > 0
            && s11.hosiery_spec_masked_pixel_count > 0
            && s11.foil_card_pixel_count > 0
    });
    let passed = report_a.all_passed
        && scene11_ok
        && report_a.total_nan_pixels == 0
        && report_a.total_leaked_bytes == 0
        && report_a.error_message.is_none()
        && report_a.report_digest != 0
        && deterministic;
    let s11 = report_a.scene11_holo_summon.as_ref();
    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "backend_kind": report_a.adapter.backend_kind.label(),
        "adapter_name": report_a.adapter.adapter_name,
        "api_backend": report_a.adapter.api_backend,
        "driver_info": report_a.adapter.driver_info,
        "skipped_no_adapter": report_a.adapter.skipped_no_adapter,
        "scene11_passed": s11.is_some_and(|r| r.passed),
        "scene11_width": s11.map(|r| r.width),
        "scene11_height": s11.map(|r| r.height),
        "scene11_psnr_db": s11.map(|r| r.psnr_db),
        "scene11_ssim": s11.map(|r| r.ssim),
        "scene11_uniform_byte_size": s11.map(|r| r.uniform_byte_size),
        "scene11_holo_silhouette_pixel_count": s11.map(|r| r.holo_silhouette_pixel_count),
        "scene11_hosiery_spec_active_pixel_count": s11.map(|r| r.hosiery_spec_active_pixel_count),
        "scene11_hosiery_spec_masked_pixel_count": s11.map(|r| r.hosiery_spec_masked_pixel_count),
        "scene11_foil_card_pixel_count": s11.map(|r| r.foil_card_pixel_count),
        "total_nan_pixels": report_a.total_nan_pixels,
        "total_leaked_bytes": report_a.total_leaked_bytes,
        "report_digest": report_a.report_digest,
        "deterministic": deterministic,
        "report": report_a,
    }))
}

pub(super) fn handle_run_board_clarity_governor_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_board_clarity_governor_showcase();
    let report_b = run_board_clarity_governor_showcase();
    let deterministic = report_a == report_b && report_a.digest == report_b.digest;
    let passed = report_a.all_passed
        && report_a.swarm_token_count >= 1_024
        && report_a.hitboxes_ok
        && report_a.color_vision_profiles_audited == 5
        && report_a.contrast_halos_ok
        && report_a.arrows_visible_count <= report_a.arrows_budget_cap
        && report_a.arrows_ok
        && report_a.occlusion_ok
        && report_a.storm_animated_duration_ms <= 600
        && report_a.storm_skip_duration_ms == 0
        && report_a.storm_parity_ok
        && report_a.upstream_tabletop_hud_passed
        && report_a.upstream_telemetry_budget_ok
        && report_a.upstream_gpu_swarm_peak_tokens >= 1_024
        && report_a.upstream_gpu_swarm_leaked_bytes == 0
        && report_a.digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "deterministic": deterministic,
        "swarm_token_count": report_a.swarm_token_count,
        "hitbox_cluster_count": report_a.hitbox_cluster_count,
        "min_hitbox_width_px": report_a.min_hitbox_width_px,
        "min_hitbox_height_px": report_a.min_hitbox_height_px,
        "hitboxes_ok": report_a.hitboxes_ok,
        "color_vision_profiles_audited": report_a.color_vision_profiles_audited,
        "contrast_halos_verified": report_a.contrast_halos_verified,
        "worst_contrast_ratio_x100": report_a.worst_contrast_ratio_x100,
        "contrast_halos_ok": report_a.contrast_halos_ok,
        "arrows_raw_count": report_a.arrows_raw_count,
        "arrows_visible_count": report_a.arrows_visible_count,
        "arrows_budget_cap": report_a.arrows_budget_cap,
        "arrows_ok": report_a.arrows_ok,
        "silhouettes_clamped_count": report_a.silhouettes_clamped_count,
        "peak_zone_occlusion_fraction": report_a.peak_zone_occlusion_fraction,
        "occlusion_ok": report_a.occlusion_ok,
        "storm_animated_duration_ms": report_a.storm_animated_duration_ms,
        "storm_skip_duration_ms": report_a.storm_skip_duration_ms,
        "storm_parity_ok": report_a.storm_parity_ok,
        "upstream_tabletop_hud_passed": report_a.upstream_tabletop_hud_passed,
        "upstream_telemetry_budget_ok": report_a.upstream_telemetry_budget_ok,
        "upstream_gpu_swarm_peak_tokens": report_a.upstream_gpu_swarm_peak_tokens,
        "upstream_gpu_swarm_max_cpu_bps": report_a.upstream_gpu_swarm_max_cpu_bps,
        "upstream_gpu_swarm_leaked_bytes": report_a.upstream_gpu_swarm_leaked_bytes,
        "digest": report_a.digest,
    }))
}

pub(super) fn aggregate_g47_readiness(dir: &Value, gpu: &Value, clarity: &Value) -> Value {
    let holo_summon_director_ready =
        dir["passed"].as_bool() == Some(true) && dir["deterministic"].as_bool() == Some(true);
    let gpu_holo_summon_render_ready =
        gpu["passed"].as_bool() == Some(true) && gpu["deterministic"].as_bool() == Some(true);
    let board_clarity_governor_ready = clarity["passed"].as_bool() == Some(true)
        && clarity["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = dir["deterministic"].as_bool() == Some(true)
        && gpu["deterministic"].as_bool() == Some(true)
        && clarity["deterministic"].as_bool() == Some(true);
    let mut blocking_issues = Vec::new();
    if !holo_summon_director_ready {
        blocking_issues.push("holo_summon_director_showcase_failed");
    }
    if !gpu_holo_summon_render_ready {
        blocking_issues.push("gpu_holo_summon_showcase_failed");
    }
    if !board_clarity_governor_ready {
        blocking_issues.push("board_clarity_governor_showcase_failed");
    }
    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "g47|dir={}|gpu={}|clarity={}|ok={passed}",
            dir["suite_digest"].as_u64().unwrap_or(0),
            gpu["report_digest"].as_u64().unwrap_or(0),
            clarity["digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );
    json!({
        "passed": passed,
        "holo_summon_director_ready": holo_summon_director_ready,
        "gpu_holo_summon_render_ready": gpu_holo_summon_render_ready,
        "board_clarity_governor_ready": board_clarity_governor_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "holo_summon_director": {
            "total_entries": dir["total_entries"],
            "all_skip_modes_zero_ms": dir["all_skip_modes_zero_ms"],
            "all_safe_zones_clear": dir["all_safe_zones_clear"],
            "all_final_board_digests_match": dir["all_final_board_digests_match"],
            "boss_phase2_verified": dir["boss_phase2_verified"],
            "rejected_clipping_verified": dir["rejected_clipping_verified"],
            "suite_digest": dir["suite_digest"],
        },
        "gpu_holo_summon_render": {
            "backend_kind": gpu["backend_kind"],
            "adapter_name": gpu["adapter_name"],
            "skipped_no_adapter": gpu["skipped_no_adapter"],
            "scene11_passed": gpu["scene11_passed"],
            "scene11_psnr_db": gpu["scene11_psnr_db"],
            "total_nan_pixels": gpu["total_nan_pixels"],
            "total_leaked_bytes": gpu["total_leaked_bytes"],
            "report_digest": gpu["report_digest"],
        },
        "board_clarity_governor": {
            "swarm_token_count": clarity["swarm_token_count"],
            "hitboxes_ok": clarity["hitboxes_ok"],
            "contrast_halos_ok": clarity["contrast_halos_ok"],
            "arrows_visible_count": clarity["arrows_visible_count"],
            "occlusion_ok": clarity["occlusion_ok"],
            "storm_animated_duration_ms": clarity["storm_animated_duration_ms"],
            "storm_skip_duration_ms": clarity["storm_skip_duration_ms"],
            "storm_parity_ok": clarity["storm_parity_ok"],
            "digest": clarity["digest"],
        },
    })
}

pub(super) fn handle_check_g47_holo_summon_clarity_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let dir = handle_run_holo_summon_director_showcase(&empty)?;
    let gpu = handle_run_gpu_holo_summon_showcase(&empty)?;
    let clarity = handle_run_board_clarity_governor_showcase(&empty)?;
    Ok(aggregate_g47_readiness(&dir, &gpu, &clarity))
}

pub(super) fn format_g47_holo_director_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "entries={}, tiers={}, modes={}, kf={}, skip0={}, safe={}, match={}, boss2={}, clip_rej={}, det={}",
                v["total_entries"].as_u64().unwrap_or(0),
                v["tier_count"].as_u64().unwrap_or(0),
                v["pace_mode_count"].as_u64().unwrap_or(0),
                v["total_keyframes"].as_u64().unwrap_or(0),
                v["all_skip_modes_zero_ms"].as_bool().unwrap_or(false),
                v["all_safe_zones_clear"].as_bool().unwrap_or(false),
                v["all_final_board_digests_match"]
                    .as_bool()
                    .unwrap_or(false),
                v["boss_phase2_verified"].as_bool().unwrap_or(false),
                v["rejected_clipping_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("holo summon director showcase error: {err}")),
    }
}

pub(super) fn format_g47_gpu_holo_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "backend={}, adapter={}, skipped_no_adapter={}, s11={}, nan={}, leaked={}, det={}",
                v["backend_kind"].as_str().unwrap_or("unknown"),
                v["adapter_name"].as_str().unwrap_or("unknown"),
                v["skipped_no_adapter"].as_bool().unwrap_or(true),
                v["scene11_passed"].as_bool().unwrap_or(false),
                v["total_nan_pixels"].as_u64().unwrap_or(u64::MAX),
                v["total_leaked_bytes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("gpu holo summon showcase error: {err}")),
    }
}

pub(super) fn format_g47_board_clarity_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "tokens={}, hb={}, halos={}({}), arrows={}/{}, occ={}, storm={}ms/{}ms({}), swarm={}, det={}",
                v["swarm_token_count"].as_u64().unwrap_or(0),
                v["hitboxes_ok"].as_bool().unwrap_or(false),
                v["contrast_halos_ok"].as_bool().unwrap_or(false),
                v["worst_contrast_ratio_x100"].as_u64().unwrap_or(0),
                v["arrows_visible_count"].as_u64().unwrap_or(0),
                v["arrows_budget_cap"].as_u64().unwrap_or(0),
                v["occlusion_ok"].as_bool().unwrap_or(false),
                v["storm_animated_duration_ms"].as_u64().unwrap_or(u64::MAX),
                v["storm_skip_duration_ms"].as_u64().unwrap_or(u64::MAX),
                v["storm_parity_ok"].as_bool().unwrap_or(false),
                v["upstream_gpu_swarm_peak_tokens"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("board clarity governor showcase error: {err}"),
        ),
    }
}

pub(super) fn handle_run_recursive_subgame_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_recursive_subgame_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("recursive subgame showcase: {err}")))?;
    let report_b = run_recursive_subgame_showcase()
        .map_err(|err| EngineMcpError::CheckFailed(format!("recursive subgame showcase: {err}")))?;
    let deterministic =
        report_a == report_b && report_a.showcase_digest == report_b.showcase_digest;
    let passed = report_a.max_depth_cap == 4
        && report_a.max_depth_reached == 4
        && report_a.depth_5_rejected_fail_closed
        && report_a.all_parent_digests_exact
        && report_a.all_commander_scopes_isolated
        && report_a.sideboard_boundary_enforced
        && report_a.unwound_frame_count == 4
        && report_a.halving_checks.len() == 4
        && report_a.final_root_lives.len() == 4
        && report_a.final_root_commander_tax_casts > 0
        && report_a.final_root_commander_damage == 6
        && report_a.showcase_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "max_depth_cap": report_a.max_depth_cap,
        "max_depth_reached": report_a.max_depth_reached,
        "depth_5_rejected_fail_closed": report_a.depth_5_rejected_fail_closed,
        "all_parent_digests_exact": report_a.all_parent_digests_exact,
        "all_commander_scopes_isolated": report_a.all_commander_scopes_isolated,
        "sideboard_boundary_enforced": report_a.sideboard_boundary_enforced,
        "halving_check_count": report_a.halving_checks.len(),
        "final_root_commander_tax_casts": report_a.final_root_commander_tax_casts,
        "final_root_commander_damage": report_a.final_root_commander_damage,
        "unwound_frame_count": report_a.unwound_frame_count,
        "showcase_digest": report_a.showcase_digest,
    }))
}

pub(super) fn handle_run_layer_dependency_solver_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_layer_dependency_solver_showcase();
    let report_b = run_layer_dependency_solver_showcase();
    let deterministic = report_a == report_b && report_a.digest_hex == report_b.digest_hex;
    let passed = report_a.schema_version == 1
        && report_a.all_invariants_passed
        && report_a.fixtures_run == 15
        && report_a.total_dependency_edges > 0
        && report_a.total_cycles_broken >= 3
        && !report_a.digest_hex.is_empty()
        && report_a.digest_hex != "0000000000000000"
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_invariants_passed": report_a.all_invariants_passed,
        "deterministic": deterministic,
        "schema_version": report_a.schema_version,
        "fixtures_run": report_a.fixtures_run,
        "total_dependency_edges": report_a.total_dependency_edges,
        "total_cycles_broken": report_a.total_cycles_broken,
        "digest_hex": report_a.digest_hex,
    }))
}

pub(super) fn handle_run_commander_permutation_matrix_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_commander_permutation_matrix_showcase();
    let report_b = run_commander_permutation_matrix_showcase();
    let deterministic =
        report_a == report_b && report_a.report_digest_hex == report_b.report_digest_hex;
    let passed = report_a.schema_version == 1
        && report_a.all_passed
        && report_a.axes_covered == 12
        && report_a.t2_verification.complete
        && report_a.t2_verification.unordered_pairs_covered == 66
        && report_a.t2_verification.ordered_pairs_covered == 132
        && report_a.t2_verification.politics_submodes_covered == 4
        && report_a.t3_verification.complete
        && report_a.t3_verification.triples_covered == 24
        && report_a.oracle_parity.engines_verified == 3
        && report_a.oracle_parity.unverified_mismatches == 0
        && report_a.divergence_self_test_caught.is_some()
        && report_a.corpus_bridge.complete
        && report_a.xmage_oracle_bridge.cross_log_parity_passed
        && report_a.xmage_oracle_bridge.divergence_detection_verified
        && report_a.ratchet_result.passed
        && report_a.report_digest_hex != "0000000000000000"
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_passed": report_a.all_passed,
        "deterministic": deterministic,
        "schema_version": report_a.schema_version,
        "axes_covered": report_a.axes_covered,
        "unordered_t2_pairs_covered": report_a.t2_verification.unordered_pairs_covered,
        "ordered_t2_pairs_covered": report_a.t2_verification.ordered_pairs_covered,
        "politics_submodes_covered": report_a.t2_verification.politics_submodes_covered,
        "targeted_t3_triples_covered": report_a.t3_verification.triples_covered,
        "oracle_engines_verified": report_a.oracle_parity.engines_verified,
        "oracle_parity_bps": report_a.oracle_parity.parity_bps,
        "unverified_mismatches": report_a.oracle_parity.unverified_mismatches,
        "divergence_self_test_caught": report_a.divergence_self_test_caught,
        "corpus_bridge_complete": report_a.corpus_bridge.complete,
        "xmage_cross_log_parity_passed": report_a.xmage_oracle_bridge.cross_log_parity_passed,
        "xmage_divergence_detection_verified": report_a.xmage_oracle_bridge.divergence_detection_verified,
        "ratchet_passed": report_a.ratchet_result.passed,
        "t2_digest_hex": report_a.t2_digest_hex,
        "t3_digest_hex": report_a.t3_digest_hex,
        "report_digest_hex": report_a.report_digest_hex,
    }))
}

pub(super) fn aggregate_g48_readiness(subgame: &Value, layer: &Value, perm: &Value) -> Value {
    let recursive_subgame_ready = subgame["passed"].as_bool() == Some(true)
        && subgame["deterministic"].as_bool() == Some(true);
    let layer_dependency_solver_ready =
        layer["passed"].as_bool() == Some(true) && layer["deterministic"].as_bool() == Some(true);
    let permutation_matrix_ready =
        perm["passed"].as_bool() == Some(true) && perm["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = subgame["deterministic"].as_bool() == Some(true)
        && layer["deterministic"].as_bool() == Some(true)
        && perm["deterministic"].as_bool() == Some(true);
    let mut blocking_issues = Vec::new();
    if !recursive_subgame_ready {
        blocking_issues.push("recursive_subgame_showcase_failed");
    }
    if !layer_dependency_solver_ready {
        blocking_issues.push("layer_dependency_solver_showcase_failed");
    }
    if !permutation_matrix_ready {
        blocking_issues.push("commander_permutation_matrix_showcase_failed");
    }
    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "g48|subgame={}|layer={}|perm={}|ok={passed}",
            subgame["showcase_digest"].as_u64().unwrap_or(0),
            layer["digest_hex"].as_str().unwrap_or(""),
            perm["report_digest_hex"].as_str().unwrap_or(""),
        )
        .as_bytes(),
    );
    json!({
        "passed": passed,
        "recursive_subgame_ready": recursive_subgame_ready,
        "layer_dependency_solver_ready": layer_dependency_solver_ready,
        "permutation_matrix_ready": permutation_matrix_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "recursive_subgame_engine": {
            "max_depth_reached": subgame["max_depth_reached"],
            "depth_5_rejected_fail_closed": subgame["depth_5_rejected_fail_closed"],
            "all_parent_digests_exact": subgame["all_parent_digests_exact"],
            "all_commander_scopes_isolated": subgame["all_commander_scopes_isolated"],
            "sideboard_boundary_enforced": subgame["sideboard_boundary_enforced"],
            "unwound_frame_count": subgame["unwound_frame_count"],
            "showcase_digest": subgame["showcase_digest"],
        },
        "layer_dependency_solver": {
            "fixtures_run": layer["fixtures_run"],
            "total_dependency_edges": layer["total_dependency_edges"],
            "total_cycles_broken": layer["total_cycles_broken"],
            "all_invariants_passed": layer["all_invariants_passed"],
            "digest_hex": layer["digest_hex"],
        },
        "commander_permutation_matrix": {
            "axes_covered": perm["axes_covered"],
            "unordered_t2_pairs_covered": perm["unordered_t2_pairs_covered"],
            "ordered_t2_pairs_covered": perm["ordered_t2_pairs_covered"],
            "targeted_t3_triples_covered": perm["targeted_t3_triples_covered"],
            "oracle_engines_verified": perm["oracle_engines_verified"],
            "unverified_mismatches": perm["unverified_mismatches"],
            "ratchet_passed": perm["ratchet_passed"],
            "report_digest_hex": perm["report_digest_hex"],
        },
    })
}

pub(super) fn handle_check_g48_recursive_layers_permutations_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let subgame = handle_run_recursive_subgame_showcase(&empty)?;
    let layer = handle_run_layer_dependency_solver_showcase(&empty)?;
    let perm = handle_run_commander_permutation_matrix_showcase(&empty)?;
    Ok(aggregate_g48_readiness(&subgame, &layer, &perm))
}

pub(super) fn format_g48_recursive_subgame_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "depth={}/{}, rej5={}, digest_exact={}, scope_iso={}, wish={}, unwound={}, det={}",
                v["max_depth_reached"].as_u64().unwrap_or(0),
                v["max_depth_cap"].as_u64().unwrap_or(0),
                v["depth_5_rejected_fail_closed"].as_bool().unwrap_or(false),
                v["all_parent_digests_exact"].as_bool().unwrap_or(false),
                v["all_commander_scopes_isolated"]
                    .as_bool()
                    .unwrap_or(false),
                v["sideboard_boundary_enforced"].as_bool().unwrap_or(false),
                v["unwound_frame_count"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("recursive subgame showcase error: {err}")),
    }
}

pub(super) fn format_g48_layer_dependency_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "fixtures={}, edges={}, cycles={}, inv={}, det={}",
                v["fixtures_run"].as_u64().unwrap_or(0),
                v["total_dependency_edges"].as_u64().unwrap_or(0),
                v["total_cycles_broken"].as_u64().unwrap_or(0),
                v["all_invariants_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("layer dependency solver showcase error: {err}"),
        ),
    }
}

pub(super) fn format_g48_permutation_matrix_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "axes={}, t2={}/{}, t3={}, oracles={}, mm={}, ratchet={}, det={}",
                v["axes_covered"].as_u64().unwrap_or(0),
                v["unordered_t2_pairs_covered"].as_u64().unwrap_or(0),
                v["ordered_t2_pairs_covered"].as_u64().unwrap_or(0),
                v["targeted_t3_triples_covered"].as_u64().unwrap_or(0),
                v["oracle_engines_verified"].as_u64().unwrap_or(0),
                v["unverified_mismatches"].as_u64().unwrap_or(u64::MAX),
                v["ratchet_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("commander permutation matrix showcase error: {err}"),
        ),
    }
}

pub(super) fn handle_run_divergent_universe_equations_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_divergent_universe_showcase();
    let report_b = run_divergent_universe_showcase();
    let deterministic =
        report_a == report_b && report_a.primary_digest_hex == report_b.primary_digest_hex;
    let passed = report_a.path_count == 12
        && report_a.early_book_path_labels.len() == 12
        && report_a.equation_catalog_count > 0
        && report_a.peak_active_equations > 0
        && report_a.replay_parity_verified
        && report_a.primary_digest_hex == report_a.replay_digest_hex
        && !report_a.primary_digest_hex.is_empty()
        && report_a.primary_digest_hex != "0000000000000000"
        && report_a.ascension_comparison.a0 != report_a.ascension_comparison.a20
        && deterministic;
    Ok(json!({
        "passed": passed,
        "deterministic": deterministic,
        "path_count": report_a.path_count,
        "early_book_path_label_count": report_a.early_book_path_labels.len(),
        "equation_catalog_count": report_a.equation_catalog_count,
        "peak_active_equations": report_a.peak_active_equations,
        "peak_expanded_equations": report_a.peak_expanded_equations,
        "final_broken_curios": report_a.final_broken_curios,
        "ascension_scaling_distinct": report_a.ascension_comparison.a0 != report_a.ascension_comparison.a20,
        "replay_parity_verified": report_a.replay_parity_verified,
        "primary_digest_hex": report_a.primary_digest_hex,
        "replay_digest_hex": report_a.replay_digest_hex,
    }))
}

pub(super) fn handle_run_currency_wars_market_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_currency_wars_market_showcase().map_err(|err| {
        EngineMcpError::CheckFailed(format!("currency wars market showcase: {err}"))
    })?;
    let report_b = run_currency_wars_market_showcase().map_err(|err| {
        EngineMcpError::CheckFailed(format!("currency wars market showcase: {err}"))
    })?;
    let deterministic = report_a == report_b && report_a.report_digest == report_b.report_digest;
    let passed = report_a.all_checks_passed
        && report_a.seat_count == 4
        && report_a.rounds_simulated == 4
        && report_a.transactions_recorded > 0
        && report_a.interest_tiers_verified == 6
        && report_a.shop_levels_verified == 8
        && report_a.cascade_merge_verified
        && report_a.cascade_merge_events == 4
        && report_a.bronze_bond_verified
        && report_a.silver_bond_verified
        && report_a.gold_bond_verified
        && report_a.auction_lots_settled == 2
        && report_a.auction_tie_break_verified
        && report_a.auction_escrow_refunded > 0
        && report_a.auction_burned > 0
        && report_a.insufficient_funds_rejected
        && report_a.ledger_conserved_every_tx
        && report_a.zero_floats_guaranteed
        && report_a.final_ledger.conserved
        && report_a.report_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_checks_passed": report_a.all_checks_passed,
        "deterministic": deterministic,
        "seed": report_a.seed,
        "seat_count": report_a.seat_count,
        "rounds_simulated": report_a.rounds_simulated,
        "transactions_recorded": report_a.transactions_recorded,
        "interest_tiers_verified": report_a.interest_tiers_verified,
        "shop_levels_verified": report_a.shop_levels_verified,
        "cascade_merge_verified": report_a.cascade_merge_verified,
        "cascade_merge_events": report_a.cascade_merge_events,
        "bronze_bond_verified": report_a.bronze_bond_verified,
        "silver_bond_verified": report_a.silver_bond_verified,
        "gold_bond_verified": report_a.gold_bond_verified,
        "auction_lots_settled": report_a.auction_lots_settled,
        "auction_tie_break_verified": report_a.auction_tie_break_verified,
        "auction_escrow_refunded": report_a.auction_escrow_refunded,
        "auction_burned": report_a.auction_burned,
        "insufficient_funds_rejected": report_a.insufficient_funds_rejected,
        "ledger_conserved_every_tx": report_a.ledger_conserved_every_tx,
        "zero_floats_guaranteed": report_a.zero_floats_guaranteed,
        "final_ledger_conserved": report_a.final_ledger.conserved,
        "report_digest": report_a.report_digest,
    }))
}

pub(super) fn handle_run_raccoon_betrayal_director_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_raccoon_betrayal_director_showcase();
    let report_b = run_raccoon_betrayal_director_showcase();
    let deterministic = report_a == report_b && report_a.fnv1a_digest == report_b.fnv1a_digest;
    let soak = &report_a.soak_summary;
    let soak_outcomes_sum_ok =
        soak.coop_wins + soak.traitor_heist_wins + soak.double_losses == soak.raid_count;
    let passed = report_a.schema_version == 1
        && report_a.all_invariants_passed
        && report_a.music_progression.len() == 3
        && report_a.sample_conservation_verified
        && report_a.sample_redaction_violations == 0
        && soak.raid_count == 200
        && soak_outcomes_sum_ok
        && soak.conservation_violations == 0
        && soak.redaction_violations == 0
        && report_a.fnv1a_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "all_invariants_passed": report_a.all_invariants_passed,
        "deterministic": deterministic,
        "schema_version": report_a.schema_version,
        "featured_session_id": report_a.featured_session_id,
        "music_cue_count": report_a.music_progression.len(),
        "sample_conservation_verified": report_a.sample_conservation_verified,
        "sample_redaction_violations": report_a.sample_redaction_violations,
        "soak_raid_count": soak.raid_count,
        "soak_coop_wins": soak.coop_wins,
        "soak_traitor_heist_wins": soak.traitor_heist_wins,
        "soak_double_losses": soak.double_losses,
        "soak_outcomes_sum_ok": soak_outcomes_sum_ok,
        "soak_conservation_violations": soak.conservation_violations,
        "soak_redaction_violations": soak.redaction_violations,
        "soak_digest": soak.fnv1a_digest,
        "fnv1a_digest": report_a.fnv1a_digest,
    }))
}

pub(super) fn aggregate_g49_readiness(divergent: &Value, market: &Value, raccoon: &Value) -> Value {
    let divergent_equations_ready = divergent["passed"].as_bool() == Some(true)
        && divergent["deterministic"].as_bool() == Some(true);
    let currency_wars_market_ready =
        market["passed"].as_bool() == Some(true) && market["deterministic"].as_bool() == Some(true);
    let raccoon_betrayal_director_ready = raccoon["passed"].as_bool() == Some(true)
        && raccoon["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = divergent["deterministic"].as_bool() == Some(true)
        && market["deterministic"].as_bool() == Some(true)
        && raccoon["deterministic"].as_bool() == Some(true);
    let mut blocking_issues = Vec::new();
    if !divergent_equations_ready {
        blocking_issues.push("divergent_universe_equations_showcase_failed");
    }
    if !currency_wars_market_ready {
        blocking_issues.push("currency_wars_market_showcase_failed");
    }
    if !raccoon_betrayal_director_ready {
        blocking_issues.push("raccoon_betrayal_director_showcase_failed");
    }
    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "g49|divergent={}|market={}|raccoon={}|ok={passed}",
            divergent["primary_digest_hex"].as_str().unwrap_or(""),
            market["report_digest"].as_u64().unwrap_or(0),
            raccoon["fnv1a_digest"].as_u64().unwrap_or(0),
        )
        .as_bytes(),
    );
    json!({
        "passed": passed,
        "divergent_equations_ready": divergent_equations_ready,
        "currency_wars_market_ready": currency_wars_market_ready,
        "raccoon_betrayal_director_ready": raccoon_betrayal_director_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "divergent_universe_equations": {
            "path_count": divergent["path_count"],
            "equation_catalog_count": divergent["equation_catalog_count"],
            "peak_active_equations": divergent["peak_active_equations"],
            "replay_parity_verified": divergent["replay_parity_verified"],
            "primary_digest_hex": divergent["primary_digest_hex"],
        },
        "currency_wars_market": {
            "seat_count": market["seat_count"],
            "rounds_simulated": market["rounds_simulated"],
            "transactions_recorded": market["transactions_recorded"],
            "cascade_merge_verified": market["cascade_merge_verified"],
            "auction_tie_break_verified": market["auction_tie_break_verified"],
            "ledger_conserved_every_tx": market["ledger_conserved_every_tx"],
            "report_digest": market["report_digest"],
        },
        "raccoon_betrayal_director": {
            "music_cue_count": raccoon["music_cue_count"],
            "sample_redaction_violations": raccoon["sample_redaction_violations"],
            "soak_raid_count": raccoon["soak_raid_count"],
            "soak_conservation_violations": raccoon["soak_conservation_violations"],
            "soak_redaction_violations": raccoon["soak_redaction_violations"],
            "fnv1a_digest": raccoon["fnv1a_digest"],
        },
    })
}

pub(super) fn handle_check_g49_divergent_currency_raccoon_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let divergent = handle_run_divergent_universe_equations_showcase(&empty)?;
    let market = handle_run_currency_wars_market_showcase(&empty)?;
    let raccoon = handle_run_raccoon_betrayal_director_showcase(&empty)?;
    Ok(aggregate_g49_readiness(&divergent, &market, &raccoon))
}

pub(super) fn format_g49_divergent_equations_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "paths={}, eq={}, active={}, expanded={}, replay_parity={}, det={}",
                v["path_count"].as_u64().unwrap_or(0),
                v["equation_catalog_count"].as_u64().unwrap_or(0),
                v["peak_active_equations"].as_u64().unwrap_or(0),
                v["peak_expanded_equations"].as_u64().unwrap_or(0),
                v["replay_parity_verified"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("divergent universe equations showcase error: {err}"),
        ),
    }
}

pub(super) fn format_g49_currency_market_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "seats={}, rounds={}, txs={}, merges={}, lots={}, conserved={}, zero_f={}, det={}",
                v["seat_count"].as_u64().unwrap_or(0),
                v["rounds_simulated"].as_u64().unwrap_or(0),
                v["transactions_recorded"].as_u64().unwrap_or(0),
                v["cascade_merge_events"].as_u64().unwrap_or(0),
                v["auction_lots_settled"].as_u64().unwrap_or(0),
                v["ledger_conserved_every_tx"].as_bool().unwrap_or(false),
                v["zero_floats_guaranteed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("currency wars market showcase error: {err}")),
    }
}

pub(super) fn format_g49_raccoon_director_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "cues={}, raids={}, cons_v={}, red_v={}, sample_red_v={}, det={}",
                v["music_cue_count"].as_u64().unwrap_or(0),
                v["soak_raid_count"].as_u64().unwrap_or(0),
                v["soak_conservation_violations"]
                    .as_u64()
                    .unwrap_or(u64::MAX),
                v["soak_redaction_violations"].as_u64().unwrap_or(u64::MAX),
                v["sample_redaction_violations"]
                    .as_u64()
                    .unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (
            false,
            format!("raccoon betrayal director showcase error: {err}"),
        ),
    }
}

pub(super) fn handle_run_formal_ratchet_vi_showcase(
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

    let loom_total_models = LOOM_TOTAL_MODEL_COUNT;
    let loom_total_async_futures = LOOM_TOTAL_ASYNC_FUTURE_COUNT;
    let loom_ok = loom_total_models >= 15 && loom_total_async_futures >= 10;

    let ratchet_ok = ratchet_kani >= 34
        && ratchet_verus >= 66
        && ratchet_lean >= 105
        && workspace_kani_harness_count >= ratchet_kani
        && verus_proof_fn_count >= ratchet_verus
        && lean_theorem_count >= ratchet_lean;
    let passed = formal_a.all_models_verified
        && FORMAL_KANI_FV6_HARNESS_COUNT >= 4
        && formal_kani_total >= 31
        && workspace_kani_harness_count >= 38
        && verus_module_count >= 9
        && verus_proof_fn_count >= 76
        && lean_module_count >= 6
        && lean_theorem_count >= 123
        && loom_ok
        && ratchet_ok
        && zero_escapes
        && deterministic;

    let ratchet_digest = fnv1a_64(
        format!(
            "fv6|kani={formal_kani_total}/{workspace_kani_harness_count}/{ratchet_kani}|verus={verus_proof_fn_count}/{verus_module_count}/{ratchet_verus}|lean={lean_theorem_count}/{lean_module_count}/{ratchet_lean}|loom={loom_total_models}/{loom_total_async_futures}|escapes={proof_escapes}|{passed}"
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
        "formal_kani_fv5_harness_count": FORMAL_KANI_FV5_HARNESS_COUNT,
        "formal_kani_fv6_harness_count": FORMAL_KANI_FV6_HARNESS_COUNT,
        "gpu_arena_kani_harness_count": gpu_arena_kani_count,
        "workspace_kani_harness_count": workspace_kani_harness_count,
        "verus_module_count": verus_module_count,
        "verus_proof_fn_count": verus_proof_fn_count,
        "lean_module_count": lean_module_count,
        "lean_theorem_count": lean_theorem_count,
        "loom_total_model_count": loom_total_models,
        "loom_total_async_future_count": loom_total_async_futures,
        "proof_escapes": proof_escapes,
        "zero_escapes": zero_escapes,
        "ratchet_baseline_verified": ratchet_ok,
        "formal_all_models_verified": formal_a.all_models_verified,
        "deterministic": deterministic,
        "ratchet_digest": ratchet_digest,
    }))
}

pub(super) fn handle_run_diff_triad_harness_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report_a = run_diff_triad_harness_showcase();
    let report_b = run_diff_triad_harness_showcase();
    let deterministic = report_a == report_b && report_a.triad_digest == report_b.triad_digest;
    let passed = report_a.all_domains_passed
        && report_a.total_regression_deltas == 0
        && report_a.domains.len() == 3
        && report_a.triad_digest != 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "schema_version": report_a.schema_version,
        "all_domains_passed": report_a.all_domains_passed,
        "total_regression_deltas": report_a.total_regression_deltas,
        "domain_count": report_a.domains.len(),
        "render_checks_passed": report_a.render.checks_passed,
        "render_checks_total": report_a.render.checks_total,
        "render_arena_leaked_bytes": report_a.render.arena_leaked_bytes,
        "gameplay_checks_passed": report_a.gameplay.checks_passed,
        "gameplay_checks_total": report_a.gameplay.checks_total,
        "gameplay_total_divergences": report_a.gameplay.total_divergences,
        "gui_checks_passed": report_a.gui.checks_passed,
        "gui_checks_total": report_a.gui.checks_total,
        "gui_total_a11y_violations": report_a.gui.total_a11y_violations,
        "gui_max_skip_latency_ms": report_a.gui.max_skip_latency_ms,
        "triad_digest": report_a.triad_digest,
        "deterministic": deterministic,
    }))
}

pub(super) fn handle_run_live_release_gate_showcase(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let card_a = run_live_release_gate_showcase();
    let card_b = run_live_release_gate_showcase();
    let deterministic = card_a == card_b && card_a.signature == card_b.signature;
    let digest_verified = card_a.verify_digest();
    let approved = card_a.decision.is_approved();
    let blocker_count = card_a.decision.blockers().len();
    let all_domains_passed = !card_a.domains.is_empty() && card_a.domains.iter().all(|d| d.passed);
    let passed = approved
        && blocker_count == 0
        && all_domains_passed
        && digest_verified
        && card_a.monotonic_counts.pillars >= 39
        && card_a.monotonic_counts.mcp_tools >= 158
        && card_a.monotonic_counts.ci_gates >= 137
        && card_a.formal_proofs.kani_harnesses >= 38
        && card_a.formal_proofs.verus_proof_fns >= 76
        && card_a.formal_proofs.lean_theorems >= 123
        && card_a.formal_proofs.loom_models >= 15
        && card_a.formal_proofs.escapes == 0
        && deterministic;
    Ok(json!({
        "passed": passed,
        "schema_version": card_a.schema_version,
        "release_version": card_a.release_version,
        "approved": approved,
        "blocker_count": blocker_count,
        "domain_count": card_a.domains.len(),
        "all_domains_passed": all_domains_passed,
        "digest_verified": digest_verified,
        "pillars": card_a.monotonic_counts.pillars,
        "mcp_tools": card_a.monotonic_counts.mcp_tools,
        "ci_gates": card_a.monotonic_counts.ci_gates,
        "kani_harnesses": card_a.formal_proofs.kani_harnesses,
        "verus_proof_fns": card_a.formal_proofs.verus_proof_fns,
        "lean_theorems": card_a.formal_proofs.lean_theorems,
        "loom_models": card_a.formal_proofs.loom_models,
        "proof_escapes": card_a.formal_proofs.escapes,
        "corpus_cards_audited": card_a.corpus.total_catalog_cards_audited,
        "corpus_unique_coverage_bps": card_a.corpus.unique_coverage_bps,
        "corpus_pairwise_coverage_bps": card_a.corpus.pairwise_coverage_bps,
        "packaging_passed": card_a.packaging_report.passed,
        "voice_licensing_passed": card_a.voice_report.passed,
        "signature_algorithm": card_a.signature.algorithm,
        "signature_sha256_hex": card_a.signature.payload_sha256_hex,
        "signature_fnv1a64_hex": card_a.signature.payload_fnv1a64_hex,
        "deterministic": deterministic,
    }))
}

pub(super) fn aggregate_g50_readiness(fv6: &Value, triad: &Value, gate: &Value) -> Value {
    let formal_ratchet_vi_ready =
        fv6["passed"].as_bool() == Some(true) && fv6["deterministic"].as_bool() == Some(true);
    let diff_triad_ready =
        triad["passed"].as_bool() == Some(true) && triad["deterministic"].as_bool() == Some(true);
    let live_release_gate_ready =
        gate["passed"].as_bool() == Some(true) && gate["deterministic"].as_bool() == Some(true);
    let showcase_deterministic = fv6["deterministic"].as_bool() == Some(true)
        && triad["deterministic"].as_bool() == Some(true)
        && gate["deterministic"].as_bool() == Some(true);
    let mut blocking_issues = Vec::new();
    if !formal_ratchet_vi_ready {
        blocking_issues.push("g50_formal_ratchet_vi_showcase_failed");
    }
    if !diff_triad_ready {
        blocking_issues.push("g50_diff_triad_harness_showcase_failed");
    }
    if !live_release_gate_ready {
        blocking_issues.push("g50_live_release_gate_showcase_failed");
    }
    if !showcase_deterministic {
        blocking_issues.push("g50_showcase_nondeterministic");
    }
    let passed = blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "g50|fv6={}|triad={}|gate={}|ok={passed}",
            fv6["ratchet_digest"].as_u64().unwrap_or(0),
            triad["triad_digest"].as_u64().unwrap_or(0),
            gate["signature_fnv1a64_hex"].as_str().unwrap_or(""),
        )
        .as_bytes(),
    );
    json!({
        "passed": passed,
        "formal_ratchet_vi_ready": formal_ratchet_vi_ready,
        "diff_triad_ready": diff_triad_ready,
        "live_release_gate_ready": live_release_gate_ready,
        "showcase_deterministic": showcase_deterministic,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "formal_ratchet_vi": {
            "workspace_kani_harness_count": fv6["workspace_kani_harness_count"],
            "verus_proof_fn_count": fv6["verus_proof_fn_count"],
            "lean_theorem_count": fv6["lean_theorem_count"],
            "loom_total_model_count": fv6["loom_total_model_count"],
            "loom_total_async_future_count": fv6["loom_total_async_future_count"],
            "proof_escapes": fv6["proof_escapes"],
            "ratchet_digest": fv6["ratchet_digest"],
        },
        "diff_triad_harness": {
            "all_domains_passed": triad["all_domains_passed"],
            "total_regression_deltas": triad["total_regression_deltas"],
            "domain_count": triad["domain_count"],
            "triad_digest": triad["triad_digest"],
        },
        "live_release_gate": {
            "approved": gate["approved"],
            "blocker_count": gate["blocker_count"],
            "digest_verified": gate["digest_verified"],
            "pillars": gate["pillars"],
            "mcp_tools": gate["mcp_tools"],
            "ci_gates": gate["ci_gates"],
            "signature_fnv1a64_hex": gate["signature_fnv1a64_hex"],
        },
    })
}

pub(super) fn handle_check_g50_formal_triad_release_gate_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let fv6 = handle_run_formal_ratchet_vi_showcase(&empty)?;
    let triad = handle_run_diff_triad_harness_showcase(&empty)?;
    let gate = handle_run_live_release_gate_showcase(&empty)?;
    Ok(aggregate_g50_readiness(&fv6, &triad, &gate))
}

pub(super) fn handle_decklist_import_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = showcase_import_report();
    let passed = report.formats_tested > 0 && report.all_roundtrips_ok;
    let payload = serde_json::to_value(&report)?;
    Ok(json!({
        "tool": "decklist_import_report",
        "passed": passed,
        "formats_tested": report.formats_tested,
        "all_roundtrips_ok": report.all_roundtrips_ok,
        "report": payload,
    }))
}

pub(super) fn handle_dedicated_server_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = showcase_dedicated_server().map_err(|err| {
        EngineMcpError::InvalidParams(format!("dedicated server showcase failed: {err}"))
    })?;
    let passed = report.rooms_created >= 1
        && report.spectator_redaction_verified
        && report.reconnect_catchup_verified
        && report.replay_verified;
    let payload = serde_json::to_value(&report)?;
    Ok(json!({
        "tool": "dedicated_server_report",
        "passed": passed,
        "rooms_created": report.rooms_created,
        "pod_seats": report.pod_seats,
        "spectator_redaction_verified": report.spectator_redaction_verified,
        "reconnect_catchup_verified": report.reconnect_catchup_verified,
        "replay_verified": report.replay_verified,
        "final_digest": report.final_digest,
        "report": payload,
    }))
}

pub(super) fn handle_worktree_orchestrator_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = showcase_worktree_orchestrator();
    let passed = !report.subcommands.is_empty() && !report.invariants.is_empty();
    let payload = serde_json::to_value(&report)?;
    Ok(json!({
        "tool": "worktree_orchestrator_report",
        "passed": passed,
        "crate_name": report.crate_name,
        "binary_name": report.binary_name,
        "subcommand_count": report.subcommands.len(),
        "invariant_count": report.invariants.len(),
        "report": payload,
    }))
}

pub(super) fn handle_design_workbench_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = showcase_design_workbench();
    let passed =
        report.merge_valid && report.merged_card_count > 0 && report.sample_pack_count >= 2;
    let payload = serde_json::to_value(&report)?;
    Ok(json!({
        "tool": "design_workbench_report",
        "passed": passed,
        "sample_pack_count": report.sample_pack_count,
        "merged_card_count": report.merged_card_count,
        "precon_count": report.precon_count,
        "encounter_count": report.encounter_count,
        "relic_count": report.relic_count,
        "merge_valid": report.merge_valid,
        "report": payload,
    }))
}

pub(super) fn handle_card_renderer_and_explainer_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let renderer = showcase_card_renderer_core();
    let rich_text = showcase_rich_card_text();
    let explainer = showcase_mechanic_explainer();
    let renderer_ok = renderer.lod_count > 0
        && renderer
            .entries
            .iter()
            .all(|e| e.zero_primary_overlaps && e.all_in_bounds);
    let rich_text_ok = rich_text.verbose_card_fits && rich_text.saga_card_fits;
    let explainer_ok = explainer.total_mechanics > 0 && explainer.rejection_code_count > 0;
    let passed = renderer_ok && rich_text_ok && explainer_ok;
    Ok(json!({
        "tool": "card_renderer_and_explainer_report",
        "passed": passed,
        "renderer_ok": renderer_ok,
        "rich_text_ok": rich_text_ok,
        "explainer_ok": explainer_ok,
        "card_renderer": serde_json::to_value(&renderer)?,
        "rich_card_text": serde_json::to_value(&rich_text)?,
        "mechanic_explainer": serde_json::to_value(&explainer)?,
    }))
}

pub(super) fn handle_playable_modes_hub_report(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let story = showcase_hsr_story_campaign();
    let roguelike = showcase_divergent_roguelike();
    let raccoon = showcase_pvpve_raccoon_mode();
    let smart_bots = showcase_commander_smart_bots();
    let tutorial = showcase_interactive_tutorial();
    let story_ok = story.validation_passed && story.spoiler_findings_count == 0;
    let roguelike_ok = roguelike.invariants_verified;
    let raccoon_ok = raccoon.turn_one_betrayal_blocked && raccoon.conservation.conserved;
    let smart_bots_ok = smart_bots.personalities.len() >= 4;
    let tutorial_ok = tutorial.chapters_completed == 5
        && tutorial.completion_percent == 100
        && tutorial.mistake_undo_verified
        && tutorial.save_round_trip_verified;
    let passed = story_ok && roguelike_ok && raccoon_ok && smart_bots_ok && tutorial_ok;
    Ok(json!({
        "tool": "playable_modes_hub_report",
        "passed": passed,
        "story_ok": story_ok,
        "roguelike_ok": roguelike_ok,
        "raccoon_ok": raccoon_ok,
        "smart_bots_ok": smart_bots_ok,
        "tutorial_ok": tutorial_ok,
        "story_campaign": serde_json::to_value(&story)?,
        "divergent_roguelike": serde_json::to_value(&roguelike)?,
        "pvpve_raccoon": serde_json::to_value(&raccoon)?,
        "commander_smart_bots": serde_json::to_value(&smart_bots)?,
        "interactive_tutorial": serde_json::to_value(&tutorial)?,
    }))
}

pub(super) fn format_g50_fv6_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "kani={}, verus={}, lean={}, loom={}/{}, escapes={}, det={}",
                v["workspace_kani_harness_count"].as_u64().unwrap_or(0),
                v["verus_proof_fn_count"].as_u64().unwrap_or(0),
                v["lean_theorem_count"].as_u64().unwrap_or(0),
                v["loom_total_model_count"].as_u64().unwrap_or(0),
                v["loom_total_async_future_count"].as_u64().unwrap_or(0),
                v["proof_escapes"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("formal ratchet vi showcase error: {err}")),
    }
}

pub(super) fn format_g50_triad_ci_result(res: &Result<Value, EngineMcpError>) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "domains={}, all_ok={}, deltas={}, render_leak={}, gp_div={}, gui_a11y={}, det={}",
                v["domain_count"].as_u64().unwrap_or(0),
                v["all_domains_passed"].as_bool().unwrap_or(false),
                v["total_regression_deltas"].as_u64().unwrap_or(u64::MAX),
                v["render_arena_leaked_bytes"].as_u64().unwrap_or(u64::MAX),
                v["gameplay_total_divergences"].as_u64().unwrap_or(u64::MAX),
                v["gui_total_a11y_violations"].as_u64().unwrap_or(u64::MAX),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("diff triad harness showcase error: {err}")),
    }
}

pub(super) fn format_g50_release_gate_ci_result(
    res: &Result<Value, EngineMcpError>,
) -> (bool, String) {
    match res {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "approved={}, blockers={}, digest_ok={}, counts={}/{}/{}, pkg={}, voice={}, det={}",
                v["approved"].as_bool().unwrap_or(false),
                v["blocker_count"].as_u64().unwrap_or(u64::MAX),
                v["digest_verified"].as_bool().unwrap_or(false),
                v["pillars"].as_u64().unwrap_or(0),
                v["mcp_tools"].as_u64().unwrap_or(0),
                v["ci_gates"].as_u64().unwrap_or(0),
                v["packaging_passed"].as_bool().unwrap_or(false),
                v["voice_licensing_passed"].as_bool().unwrap_or(false),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("live release gate showcase error: {err}")),
    }
}

pub(super) fn run_deckbuilder_mulligan_sideboard_ci_check() -> (bool, String) {
    let std_res = handle_parse_decklist_and_mulligan(&serde_json::Map::from_iter([
        ("format".to_owned(), json!("standard")),
        ("seed".to_owned(), json!(DEFAULT_DECK_MULLIGAN_SEED)),
        ("mulligans".to_owned(), json!(1)),
        ("free_first_mulligan".to_owned(), json!(false)),
        ("perform_sideboard_swap".to_owned(), json!(true)),
    ]));
    let cmd_res = handle_parse_decklist_and_mulligan(&serde_json::Map::from_iter([
        ("format".to_owned(), json!("commander")),
        ("seed".to_owned(), json!(DEFAULT_DECK_MULLIGAN_SEED + 1)),
        ("mulligans".to_owned(), json!(1)),
        ("free_first_mulligan".to_owned(), json!(true)),
        ("perform_sideboard_swap".to_owned(), json!(false)),
    ]));
    match (std_res, cmd_res) {
        (Ok(std_val), Ok(cmd_val)) => {
            let std_ok = std_val["passed"].as_bool() == Some(true)
                && std_val["round_trip_lossless"].as_bool() == Some(true)
                && std_val["mulligan"]["required_bottom_count"].as_u64() == Some(1)
                && std_val["sideboard_swap"]["pool_conserved"].as_bool() == Some(true);
            let cmd_ok = cmd_val["passed"].as_bool() == Some(true)
                && cmd_val["mulligan"]["required_bottom_count"].as_u64() == Some(0);
            let ok = std_ok && cmd_ok;
            (
                ok,
                format!("standard_ok={std_ok}, commander_free_first_ok={cmd_ok}"),
            )
        }
        (std_err, cmd_err) => (
            false,
            format!("deckbuilder check error: std={std_err:?}, cmd={cmd_err:?}"),
        ),
    }
}

pub(super) fn run_arena_table_ux_3d_swarm_clarity_ci_check() -> (bool, String) {
    let budget = Board3dBudget::default();
    let (mut frame, _) = build_arena_table_layout_frame(
        true,
        TacticalClarityMode::Cinematic3d,
        true,
        DEFAULT_STRESS_TOKEN_COUNT,
        DEFAULT_STRESS_TRIGGER_COUNT,
        budget,
    );
    let hero_count = frame
        .clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_hero_3d())
        .count();
    let total_3d = frame
        .clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_3d_entity())
        .count();
    let budget_ok =
        hero_count <= budget.max_hero_3d_models && total_3d <= budget.max_total_3d_entities;
    let total_count: u64 = frame.clusters.iter().map(|c| c.count).sum();
    let count_ok = total_count == (DEFAULT_STRESS_TOKEN_COUNT as u64) + 4;
    let loop_ok = frame.stack_overlay.total_raw_entries == DEFAULT_STRESS_TRIGGER_COUNT
        && frame.stack_overlay.clusters.len() == 1
        && !frame.stack_overlay.loop_banners.is_empty();
    let arrow_ok = frame.arrows.effective_filter_mode == ArrowFilterMode::HoveredOrActiveOnly
        && frame.arrows.hidden_count > 0;

    // Split a token cluster and verify exact count conservation.
    let split_ok = frame
        .clusters
        .iter()
        .find(|c| c.count > 100)
        .map(|c| c.cluster_id)
        .and_then(|cid| {
            split_cluster(
                &frame.clusters,
                &ClusterSplitRequest {
                    cluster_id: cid,
                    split_count: 5,
                    new_role: CombatRole::AttackingPlayer(PlayerId(3)),
                },
            )
            .ok()
        })
        .is_some_and(|split| split.iter().map(|c| c.count).sum::<u64>() == total_count);

    // Toggle to CombatFocus3d -> TacticalFlatOverlay and assert ghosting.
    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    let flat_ok = frame.clarity_mode == TacticalClarityMode::TacticalFlatOverlay
        && frame.clusters.iter().all(|c| {
            c.champion_3d_model.lod_tier == ModelLodTier::GhostSilhouette
                && c.champion_3d_model.mesh_opacity <= 0.25
                && c.champion_3d_model.elevation_scale == 0.0
        })
        && frame.active_sfx_cues.contains(&SfxCue::ClarityToggleWhoosh);

    let ok = budget_ok && count_ok && loop_ok && arrow_ok && split_ok && flat_ok;
    let detail = format!(
        "hero_3d={hero_count}/{}, total_3d={total_3d}/{}, perms={total_count}, stack_clusters={}, banners={}, split_ok={split_ok}, flat_ghost_ok={flat_ok}, arrow_auto_filtered={arrow_ok}",
        budget.max_hero_3d_models,
        budget.max_total_3d_entities,
        frame.stack_overlay.clusters.len(),
        frame.stack_overlay.loop_banners.len(),
    );
    (ok, detail)
}

pub(super) fn run_interactive_match_replay_parity_ci_check() -> (bool, String) {
    let bo3 = run_interactive_match_script(
        false,
        DEFAULT_INTERACTIVE_MATCH_SEED,
        TacticalClarityMode::TacticalFlatOverlay,
        3,
    );
    let cmd = run_interactive_match_script(
        true,
        DEFAULT_INTERACTIVE_MATCH_SEED + 1,
        TacticalClarityMode::CombatFocus3d,
        2,
    );
    let matrix = evaluate_arena_parity_matrix();
    match (bo3, cmd) {
        (Ok(bo3_val), Ok(cmd_val)) => {
            let bo3_ok = bo3_val["passed"].as_bool() == Some(true)
                && bo3_val["replay_digest_match"].as_bool() == Some(true)
                && bo3_val["sideboard_swapped"].as_bool() == Some(true);
            let cmd_ok = cmd_val["passed"].as_bool() == Some(true)
                && cmd_val["replay_digest_match"].as_bool() == Some(true);
            let matrix_ok = matrix.passed && matrix.axes.len() == EXPECTED_PARITY_AXES_COUNT;
            let ok = bo3_ok && cmd_ok && matrix_ok;
            let detail = format!(
                "bo3_ok={bo3_ok}, cmd_4p_ok={cmd_ok}, parity_axes={}/{EXPECTED_PARITY_AXES_COUNT}, overall_pct={:.1}",
                matrix.axes.iter().filter(|a| a.passed).count(),
                matrix.overall_score_pct,
            );
            (ok, detail)
        }
        (bo3_err, cmd_err) => (
            false,
            format!("match replay check error: bo3={bo3_err:?}, cmd={cmd_err:?}"),
        ),
    }
}

/// Re-exported lowercase hexadecimal FIPS 180-4 SHA-256 digest from `ef_core::digest`.
pub use ef_core::digest::sha256_hex;
