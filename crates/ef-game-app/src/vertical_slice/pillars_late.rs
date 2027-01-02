use super::*;

pub(super) fn run_pillar_33_oracle_compiler_chaos_sim_and_fv5()
-> Result<OracleCompilerChaosSimAndFv5Report, VerticalSliceError> {
    let oracle_a = run_oracle_rule_compiler_showcase();
    let oracle_b = run_oracle_rule_compiler_showcase();
    let oracle_deterministic = oracle_a == oracle_b && oracle_a.digest_hex == oracle_b.digest_hex;
    let audit = &oracle_a.corpus_audit;
    let oracle_ok = audit.total_cards > 0
        && audit.total_clauses > 0
        && audit.clause_compiled_bps >= 8_000
        && !oracle_a.showcase_cards.is_empty()
        && oracle_a.showcase_clean_count == oracle_a.showcase_cards.len()
        && !oracle_a.digest_hex.is_empty()
        && oracle_deterministic;

    let chaos_a = run_commander_chaos_sim_showcase().map_err(|err| {
        VerticalSliceError::OracleCompilerChaosSimAndFv5(format!(
            "commander chaos sim failed: {err}"
        ))
    })?;
    let chaos_b = run_commander_chaos_sim_showcase().map_err(|err| {
        VerticalSliceError::OracleCompilerChaosSimAndFv5(format!(
            "commander chaos sim failed: {err}"
        ))
    })?;
    let chaos_deterministic = chaos_a == chaos_b && chaos_a.report_digest == chaos_b.report_digest;
    let chaos_ok = chaos_a.all_checks_passed
        && chaos_a.metrics.total_pods == 1_000
        && chaos_a.metrics.invariants.is_clean()
        && chaos_a.bridges.all_bridges_ok
        && chaos_a.report_digest != 0
        && chaos_deterministic;

    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let fv5_deterministic =
        formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;
    let ratchet_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formal/proof-ratchet.json");
    let ratchet_raw = fs::read_to_string(&ratchet_path).map_err(|err| {
        VerticalSliceError::OracleCompilerChaosSimAndFv5(format!(
            "failed to read formal/proof-ratchet.json: {err}"
        ))
    })?;
    let ratchet_json: serde_json::Value = serde_json::from_str(&ratchet_raw).map_err(|err| {
        VerticalSliceError::OracleCompilerChaosSimAndFv5(format!(
            "failed to parse formal/proof-ratchet.json: {err}"
        ))
    })?;
    let fv5_ratchet_kani_harnesses = ratchet_json["kani_harnesses"].as_u64().unwrap_or(0) as usize;
    let fv5_ratchet_verus_proof_fns =
        ratchet_json["verus_proof_fns"].as_u64().unwrap_or(0) as usize;
    let fv5_ratchet_lean_theorems = ratchet_json["lean_theorems"].as_u64().unwrap_or(0) as usize;
    let fv5_formal_kani_harness_count =
        FORMAL_KANI_HARNESS_COUNT + FORMAL_KANI_FV4_HARNESS_COUNT + FORMAL_KANI_FV5_HARNESS_COUNT;
    let fv5_ok = formal_a.all_models_verified
        && fv5_deterministic
        && fv5_formal_kani_harness_count >= 27
        && fv5_ratchet_kani_harnesses >= 34
        && fv5_ratchet_verus_proof_fns >= 66
        && fv5_ratchet_lean_theorems >= 105;

    let passed = oracle_ok && chaos_ok && fv5_ok;
    if !passed {
        return Err(VerticalSliceError::OracleCompilerChaosSimAndFv5(format!(
            "pillar 33 failed: oracle_ok={oracle_ok} (cards={}, clause_bps={}, det={oracle_deterministic}), chaos_ok={chaos_ok} (pods={}, violations={}, bridges={}, det={chaos_deterministic}), fv5_ok={fv5_ok} (kani={fv5_ratchet_kani_harnesses}, verus={fv5_ratchet_verus_proof_fns}, lean={fv5_ratchet_lean_theorems}, det={fv5_deterministic})",
            audit.total_cards,
            audit.clause_compiled_bps,
            chaos_a.metrics.total_pods,
            chaos_a.metrics.invariants.total_violations,
            chaos_a.bridges.all_bridges_ok,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "oracle={}|chaos={}|fv5={}/{}/{}|{passed}",
            oracle_a.digest_hex,
            chaos_a.report_digest,
            fv5_ratchet_kani_harnesses,
            fv5_ratchet_verus_proof_fns,
            fv5_ratchet_lean_theorems,
        )
        .as_bytes(),
    );

    Ok(OracleCompilerChaosSimAndFv5Report {
        status: PillarStatus::Passed,
        passed,
        oracle_total_cards: audit.total_cards,
        oracle_total_clauses: audit.total_clauses,
        oracle_compiled_bps: audit.compiled_bps,
        oracle_clause_compiled_bps: audit.clause_compiled_bps,
        oracle_showcase_clean_count: oracle_a.showcase_clean_count,
        oracle_digest_hex: oracle_a.digest_hex,
        oracle_deterministic,
        chaos_total_pods: chaos_a.metrics.total_pods,
        chaos_pods_4p: chaos_a.metrics.pods_4p,
        chaos_pods_5p: chaos_a.metrics.pods_5p,
        chaos_pods_6p: chaos_a.metrics.pods_6p,
        chaos_total_violations: chaos_a.metrics.invariants.total_violations,
        chaos_all_bridges_ok: chaos_a.bridges.all_bridges_ok,
        chaos_report_digest: chaos_a.report_digest,
        chaos_deterministic,
        fv5_formal_kani_harness_count,
        fv5_ratchet_kani_harnesses,
        fv5_ratchet_verus_proof_fns,
        fv5_ratchet_lean_theorems,
        fv5_all_models_verified: formal_a.all_models_verified,
        fv5_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_34_tabletop_hud_coach_and_corpus_bridge()
-> Result<TabletopHudCoachAndCorpusBridgeReport, VerticalSliceError> {
    let hud_a = run_tabletop_hud_ux_showcase();
    let hud_b = run_tabletop_hud_ux_showcase();
    let hud_deterministic = hud_a == hud_b && hud_a.digest == hud_b.digest;
    let hud_ok = hud_a.all_passed
        && hud_a.all_member_ids_preserved
        && hud_a.token_count_tested == 1_024
        && hud_a.autotap_life_cost == 0
        && hud_a.autotap_utility_preserved
        && hud_a.autotap_override_and_undo_verified
        && hud_a.stack_top_resolves_first
        && hud_a.priority_holder_marked
        && hud_a.telemetry_hud_budget_ok
        && hud_a.digest != 0
        && hud_deterministic;

    let coach_a = run_tutorial_campaign_coach_showcase();
    let coach_b = run_tutorial_campaign_coach_showcase();
    let coach_deterministic = coach_a == coach_b && coach_a.report_digest == coach_b.report_digest;
    let coach_ok = coach_a.lessons_completed == 5
        && coach_a.total_steps_completed == 20
        && coach_a.hint_escalation_verified
        && coach_a.undo_parity_verified
        && coach_a.save_profile_verified
        && coach_a.mastery.all_lessons_complete
        && coach_a.mastery.overall_mastery_pct >= 90
        && coach_a.report_digest != 0
        && coach_deterministic;

    let corpus_a = run_corpus_ingestor_bridge_showcase();
    let corpus_b = run_corpus_ingestor_bridge_showcase();
    let corpus_deterministic =
        corpus_a == corpus_b && corpus_a.bundle.bundle_sha256 == corpus_b.bundle.bundle_sha256;
    let corpus_ok = corpus_a.showcase_passed
        && corpus_a.gates.all_five_sources_verified
        && corpus_a.gates.tamper_and_network_rejected
        && corpus_a.gates.regression_rejected
        && corpus_a.gates.passed_checks == corpus_a.gates.total_checks
        && corpus_a.bundle.sources_present == 5
        && corpus_a.bundle.offline_only
        && !corpus_a.bundle.bundle_sha256.is_empty()
        && corpus_a.diff_summary.monotonic_passed
        && corpus_a.bridged_metrics.bulk_ratchet_passed
        && corpus_deterministic;

    let passed = hud_ok && coach_ok && corpus_ok;
    if !passed {
        return Err(VerticalSliceError::TabletopHudCoachAndCorpusBridge(
            format!(
                "pillar 34 failed: hud_ok={hud_ok} (tokens={}, det={hud_deterministic}), coach_ok={coach_ok} (lessons={}, steps={}, mastery={}%, det={coach_deterministic}), corpus_ok={corpus_ok} (sources={}, checks={}/{}, det={corpus_deterministic})",
                hud_a.token_count_tested,
                coach_a.lessons_completed,
                coach_a.total_steps_completed,
                coach_a.mastery.overall_mastery_pct,
                corpus_a.bundle.sources_present,
                corpus_a.gates.passed_checks,
                corpus_a.gates.total_checks,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "hud={}|coach={}|corpus={}|{passed}",
            hud_a.digest, coach_a.report_digest, corpus_a.bundle.bundle_sha256,
        )
        .as_bytes(),
    );

    Ok(TabletopHudCoachAndCorpusBridgeReport {
        status: PillarStatus::Passed,
        passed,
        hud_token_count_tested: hud_a.token_count_tested,
        hud_grouping_stack_count: hud_a.grouping_stack_count,
        hud_grouping_sub_bucket_count: hud_a.grouping_sub_bucket_count,
        hud_all_member_ids_preserved: hud_a.all_member_ids_preserved,
        hud_autotap_life_cost: hud_a.autotap_life_cost,
        hud_autotap_utility_preserved: hud_a.autotap_utility_preserved,
        hud_autotap_override_and_undo_verified: hud_a.autotap_override_and_undo_verified,
        hud_stack_top_resolves_first: hud_a.stack_top_resolves_first,
        hud_priority_holder_marked: hud_a.priority_holder_marked,
        hud_telemetry_budget_ok: hud_a.telemetry_hud_budget_ok,
        hud_digest: hud_a.digest,
        hud_deterministic,
        coach_lessons_completed: coach_a.lessons_completed,
        coach_total_steps_completed: coach_a.total_steps_completed,
        coach_overall_mastery_pct: coach_a.mastery.overall_mastery_pct,
        coach_hint_escalation_verified: coach_a.hint_escalation_verified,
        coach_undo_parity_verified: coach_a.undo_parity_verified,
        coach_save_profile_verified: coach_a.save_profile_verified,
        coach_report_digest: coach_a.report_digest,
        coach_deterministic,
        corpus_sources_present: corpus_a.bundle.sources_present,
        corpus_passed_checks: corpus_a.gates.passed_checks,
        corpus_total_checks: corpus_a.gates.total_checks,
        corpus_all_five_sources_verified: corpus_a.gates.all_five_sources_verified,
        corpus_tamper_and_network_rejected: corpus_a.gates.tamper_and_network_rejected,
        corpus_regression_rejected: corpus_a.gates.regression_rejected,
        corpus_diff_monotonic_passed: corpus_a.diff_summary.monotonic_passed,
        corpus_bundle_sha256: corpus_a.bundle.bundle_sha256,
        corpus_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_35_hsrmd_stage3d_audiobook_and_genre_bridge()
-> Result<HsrmdStage3dAudiobookAndGenreBridgeReport, VerticalSliceError> {
    let hsrmd_a = run_hsrmd_stage_compiler_showcase();
    let hsrmd_b = run_hsrmd_stage_compiler_showcase();
    let hsrmd_deterministic = hsrmd_a == hsrmd_b && hsrmd_a.normal_digest == hsrmd_b.normal_digest;
    let hsrmd_ok = hsrmd_a.act_id == "book-01-act-05"
        && hsrmd_a.campaign_main_books == 7
        && hsrmd_a.campaign_novellas == 16
        && hsrmd_a.campaign_total_acts == 51
        && hsrmd_a.direction_cues_parsed == 5
        && hsrmd_a.omnivoice_tags_extracted >= 5
        && hsrmd_a.boss_phase_transitions == 1
        && hsrmd_a.vfx_choreographies_compiled >= 1
        && hsrmd_a.skip_duration_ms == 0
        && hsrmd_a.skip_blocking_ms == 0
        && hsrmd_a.spoiler_firewall_passed
        && hsrmd_a.early_leak_blocked_fail_closed
        && hsrmd_a.late_volume_reveal_permitted
        && hsrmd_a.commercial_gate_passed
        && hsrmd_a.normal_digest != 0
        && hsrmd_deterministic;

    let audio_a = run_audiobook_cast_export_showcase();
    let audio_b = run_audiobook_cast_export_showcase();
    let audio_deterministic = audio_a == audio_b
        && audio_a.manifest_sha256_commercial == audio_b.manifest_sha256_commercial
        && audio_a.manifest_sha256_non_commercial == audio_b.manifest_sha256_non_commercial;
    let audio_commercial_gate_passed = audio_a.commercial_gate_status.is_passed();
    let audio_commercial_blocked_probe_passed = audio_a.commercial_blocked_probe_status.is_passed();
    let audio_sha256_nist_vectors_passed = audio_a.sha256_nist_vectors_status.is_passed();
    let audio_ok = audio_a.all_invariants_passed
        && audio_commercial_gate_passed
        && audio_commercial_blocked_probe_passed
        && audio_sha256_nist_vectors_passed
        && audio_a.pronunciation_gap_report.passed
        && audio_a.commercial_fallback_count == 3
        && audio_a.non_commercial_cloned_count == 3
        && !audio_a.manifest_sha256_commercial.is_empty()
        && audio_a.manifest_sha256_commercial != audio_a.manifest_sha256_non_commercial
        && audio_deterministic;

    let genre_a = run_inscryption_genre_bridge_showcase().map_err(|err| {
        VerticalSliceError::HsrmdStage3dAudiobookAndGenreBridge(format!(
            "genre bridge showcase failed: {err}"
        ))
    })?;
    let genre_b = run_inscryption_genre_bridge_showcase().map_err(|err| {
        VerticalSliceError::HsrmdStage3dAudiobookAndGenreBridge(format!(
            "genre bridge showcase failed: {err}"
        ))
    })?;
    let genre_deterministic = genre_a == genre_b && genre_a.report_digest == genre_b.report_digest;
    let genre_ok = genre_a.all_checks_passed
        && genre_a.total_genre_nodes == 6
        && genre_a.live_genre_nodes == 5
        && genre_a.legal_transition_edges == 16
        && genre_a.blocked_transition_edges == 20
        && genre_a.zero_ms_skip_verified
        && genre_a.context_preserved_verified
        && genre_a.rollback_verified
        && genre_a.snapshot_restore_verified
        && genre_a.dormant_clinic_audit.isolated
        && genre_a.roguelike_boss_defeated
        && genre_a.pvpve_economy_conserved
        && genre_a.stage3d_skip_blocking_ms == 0
        && genre_a.report_digest != 0
        && genre_deterministic;

    let passed = hsrmd_ok && audio_ok && genre_ok;
    if !passed {
        return Err(VerticalSliceError::HsrmdStage3dAudiobookAndGenreBridge(
            format!(
                "pillar 35 failed: hsrmd_ok={hsrmd_ok} (act={}, skip_ms={}, fw={}, det={hsrmd_deterministic}), audio_ok={audio_ok} (comm_fb={}, noncomm_cl={}, nist={}, det={audio_deterministic}), genre_ok={genre_ok} (nodes={}/{}, edges={}/{}, clinic_iso={}, det={genre_deterministic})",
                hsrmd_a.act_id,
                hsrmd_a.skip_blocking_ms,
                hsrmd_a.spoiler_firewall_passed,
                audio_a.commercial_fallback_count,
                audio_a.non_commercial_cloned_count,
                audio_sha256_nist_vectors_passed,
                genre_a.live_genre_nodes,
                genre_a.total_genre_nodes,
                genre_a.legal_transition_edges,
                genre_a.blocked_transition_edges,
                genre_a.dormant_clinic_audit.isolated,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "hsrmd={}|audio={}|genre={}|{passed}",
            hsrmd_a.normal_digest, audio_a.manifest_sha256_commercial, genre_a.report_digest,
        )
        .as_bytes(),
    );

    Ok(HsrmdStage3dAudiobookAndGenreBridgeReport {
        status: PillarStatus::Passed,
        passed,
        hsrmd_act_id: hsrmd_a.act_id,
        hsrmd_campaign_total_acts: hsrmd_a.campaign_total_acts,
        hsrmd_direction_cues_parsed: hsrmd_a.direction_cues_parsed,
        hsrmd_omnivoice_tags_extracted: hsrmd_a.omnivoice_tags_extracted,
        hsrmd_boss_phase_transitions: hsrmd_a.boss_phase_transitions,
        hsrmd_skip_blocking_ms: hsrmd_a.skip_blocking_ms,
        hsrmd_spoiler_firewall_passed: hsrmd_a.spoiler_firewall_passed,
        hsrmd_early_leak_blocked_fail_closed: hsrmd_a.early_leak_blocked_fail_closed,
        hsrmd_commercial_gate_passed: hsrmd_a.commercial_gate_passed,
        hsrmd_normal_digest: hsrmd_a.normal_digest,
        hsrmd_deterministic,
        audio_narrator_voice_id: audio_a.narrator_voice_id,
        audio_commercial_gate_passed,
        audio_commercial_blocked_probe_passed,
        audio_commercial_fallback_count: audio_a.commercial_fallback_count,
        audio_non_commercial_cloned_count: audio_a.non_commercial_cloned_count,
        audio_pronunciation_lexicon_passed: audio_a.pronunciation_gap_report.passed,
        audio_sha256_nist_vectors_passed,
        audio_manifest_sha256_commercial: audio_a.manifest_sha256_commercial,
        audio_deterministic,
        genre_total_nodes: genre_a.total_genre_nodes,
        genre_live_nodes: genre_a.live_genre_nodes,
        genre_legal_transition_edges: genre_a.legal_transition_edges,
        genre_blocked_transition_edges: genre_a.blocked_transition_edges,
        genre_zero_ms_skip_verified: genre_a.zero_ms_skip_verified,
        genre_context_preserved_verified: genre_a.context_preserved_verified,
        genre_rollback_verified: genre_a.rollback_verified,
        genre_snapshot_restore_verified: genre_a.snapshot_restore_verified,
        genre_dormant_clinic_isolated: genre_a.dormant_clinic_audit.isolated,
        genre_roguelike_boss_defeated: genre_a.roguelike_boss_defeated,
        genre_pvpve_economy_conserved: genre_a.pvpve_economy_conserved,
        genre_report_digest: genre_a.report_digest,
        genre_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_36_holo_summon_scene11_and_board_clarity()
-> Result<HoloSummonScene11AndBoardClarityReport, VerticalSliceError> {
    let dir_a = run_holo_summon_director_showcase();
    let dir_b = run_holo_summon_director_showcase();
    let director_deterministic = dir_a == dir_b && dir_a.suite_digest == dir_b.suite_digest;
    let director_ok = dir_a.all_invariants_passed
        && dir_a.total_entries == 15
        && dir_a.tier_count == 5
        && dir_a.pace_mode_count == 3
        && dir_a.total_keyframes > 0
        && dir_a.all_sorted_chronologically
        && dir_a.all_skip_modes_zero_ms
        && dir_a.all_safe_zones_clear
        && dir_a.all_budgets_within_cap
        && dir_a.all_final_board_digests_match
        && dir_a.boss_phase2_verified
        && dir_a.aeon_epiphany_verified
        && dir_a.rejected_clipping_verified
        && dir_a.suite_digest != 0
        && director_deterministic;

    let gpu_a = run_gpu_holo_summon_showcase();
    let gpu_b = run_gpu_holo_summon_showcase();
    let gpu_deterministic =
        gpu_a.report_digest == gpu_b.report_digest && gpu_a.all_passed == gpu_b.all_passed;
    let s11 = gpu_a.scene11_holo_summon.as_ref();
    let gpu_ok = gpu_a.all_passed
        && s11.is_some_and(|r| {
            r.passed
                && r.width == SCENE11_DEFAULT_SIZE
                && r.height == SCENE11_DEFAULT_SIZE
                && r.nan_pixel_count == 0
                && r.leaked_bytes == 0
                && r.holo_silhouette_pixel_count > 0
                && r.hosiery_spec_active_pixel_count > 0
                && r.hosiery_spec_masked_pixel_count > 0
                && r.foil_card_pixel_count > 0
        })
        && gpu_a.total_nan_pixels == 0
        && gpu_a.total_leaked_bytes == 0
        && gpu_a.error_message.is_none()
        && gpu_a.report_digest != 0
        && gpu_deterministic;

    let clarity_a = run_board_clarity_governor_showcase();
    let clarity_b = run_board_clarity_governor_showcase();
    let clarity_deterministic = clarity_a == clarity_b && clarity_a.digest == clarity_b.digest;
    let clarity_ok = clarity_a.all_passed
        && clarity_a.swarm_token_count >= 1_024
        && clarity_a.hitboxes_ok
        && clarity_a.color_vision_profiles_audited == 5
        && clarity_a.contrast_halos_ok
        && clarity_a.arrows_visible_count <= clarity_a.arrows_budget_cap
        && clarity_a.arrows_ok
        && clarity_a.occlusion_ok
        && clarity_a.storm_animated_duration_ms <= 600
        && clarity_a.storm_skip_duration_ms == 0
        && clarity_a.storm_parity_ok
        && clarity_a.upstream_tabletop_hud_passed
        && clarity_a.upstream_telemetry_budget_ok
        && clarity_a.upstream_gpu_swarm_peak_tokens >= 1_024
        && clarity_a.upstream_gpu_swarm_leaked_bytes == 0
        && clarity_a.digest != 0
        && clarity_deterministic;

    let passed = director_ok && gpu_ok && clarity_ok;
    if !passed {
        return Err(VerticalSliceError::HoloSummonScene11AndBoardClarity(
            format!(
                "director_ok={director_ok} (entries={}, skip0={}, safe={}, match={}, boss2={}, clip_rej={}), \
                 gpu_ok={gpu_ok} (backend={}, skipped_no_adapter={}, nan={}, leaked={}), \
                 clarity_ok={clarity_ok} (tokens={}, hb={}, halos={}, arrows={}/{}, occ={}, storm={}ms/{}ms)",
                dir_a.total_entries,
                dir_a.all_skip_modes_zero_ms,
                dir_a.all_safe_zones_clear,
                dir_a.all_final_board_digests_match,
                dir_a.boss_phase2_verified,
                dir_a.rejected_clipping_verified,
                gpu_a.adapter.backend_kind.label(),
                gpu_a.adapter.skipped_no_adapter,
                gpu_a.total_nan_pixels,
                gpu_a.total_leaked_bytes,
                clarity_a.swarm_token_count,
                clarity_a.hitboxes_ok,
                clarity_a.contrast_halos_ok,
                clarity_a.arrows_visible_count,
                clarity_a.arrows_budget_cap,
                clarity_a.occlusion_ok,
                clarity_a.storm_animated_duration_ms,
                clarity_a.storm_skip_duration_ms,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "dir={}|gpu={}|clarity={}|{passed}",
            dir_a.suite_digest, gpu_a.report_digest, clarity_a.digest,
        )
        .as_bytes(),
    );

    Ok(HoloSummonScene11AndBoardClarityReport {
        status: PillarStatus::Passed,
        passed,
        director_total_entries: dir_a.total_entries,
        director_tier_count: dir_a.tier_count,
        director_pace_mode_count: dir_a.pace_mode_count,
        director_total_keyframes: dir_a.total_keyframes,
        director_all_skip_modes_zero_ms: dir_a.all_skip_modes_zero_ms,
        director_all_safe_zones_clear: dir_a.all_safe_zones_clear,
        director_all_budgets_within_cap: dir_a.all_budgets_within_cap,
        director_all_final_board_digests_match: dir_a.all_final_board_digests_match,
        director_boss_phase2_verified: dir_a.boss_phase2_verified,
        director_aeon_epiphany_verified: dir_a.aeon_epiphany_verified,
        director_rejected_clipping_verified: dir_a.rejected_clipping_verified,
        director_suite_digest: dir_a.suite_digest,
        director_deterministic,
        gpu_backend_kind: gpu_a.adapter.backend_kind.label().to_owned(),
        gpu_adapter_name: gpu_a.adapter.adapter_name,
        gpu_skipped_no_adapter: gpu_a.adapter.skipped_no_adapter,
        gpu_scene11_passed: s11.is_some_and(|r| r.passed),
        gpu_scene11_psnr_db: s11.map_or(0.0, |r| r.psnr_db),
        gpu_scene11_ssim: s11.map_or(0.0, |r| r.ssim),
        gpu_scene11_holo_silhouette_pixel_count: s11.map_or(0, |r| r.holo_silhouette_pixel_count),
        gpu_scene11_hosiery_spec_active_pixel_count: s11
            .map_or(0, |r| r.hosiery_spec_active_pixel_count),
        gpu_scene11_hosiery_spec_masked_pixel_count: s11
            .map_or(0, |r| r.hosiery_spec_masked_pixel_count),
        gpu_scene11_foil_card_pixel_count: s11.map_or(0, |r| r.foil_card_pixel_count),
        gpu_total_nan_pixels: gpu_a.total_nan_pixels,
        gpu_total_leaked_bytes: gpu_a.total_leaked_bytes,
        gpu_report_digest: gpu_a.report_digest,
        gpu_deterministic,
        clarity_swarm_token_count: clarity_a.swarm_token_count,
        clarity_hitbox_cluster_count: clarity_a.hitbox_cluster_count,
        clarity_hitboxes_ok: clarity_a.hitboxes_ok,
        clarity_color_vision_profiles_audited: clarity_a.color_vision_profiles_audited,
        clarity_worst_contrast_ratio_x100: clarity_a.worst_contrast_ratio_x100,
        clarity_contrast_halos_ok: clarity_a.contrast_halos_ok,
        clarity_arrows_raw_count: clarity_a.arrows_raw_count,
        clarity_arrows_visible_count: clarity_a.arrows_visible_count,
        clarity_arrows_budget_cap: clarity_a.arrows_budget_cap,
        clarity_arrows_ok: clarity_a.arrows_ok,
        clarity_silhouettes_clamped_count: clarity_a.silhouettes_clamped_count,
        clarity_occlusion_ok: clarity_a.occlusion_ok,
        clarity_storm_animated_duration_ms: clarity_a.storm_animated_duration_ms,
        clarity_storm_skip_duration_ms: clarity_a.storm_skip_duration_ms,
        clarity_storm_parity_ok: clarity_a.storm_parity_ok,
        clarity_upstream_gpu_swarm_peak_tokens: clarity_a.upstream_gpu_swarm_peak_tokens,
        clarity_upstream_gpu_swarm_leaked_bytes: clarity_a.upstream_gpu_swarm_leaked_bytes,
        clarity_digest: clarity_a.digest,
        clarity_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_37_recursive_subgames_layers_and_permutations()
-> Result<RecursiveSubgamesLayersAndPermutationsReport, VerticalSliceError> {
    let subgame_a = run_recursive_subgame_showcase().map_err(|err| {
        VerticalSliceError::RecursiveSubgamesLayersAndPermutations(format!(
            "recursive subgame showcase failed: {err}"
        ))
    })?;
    let subgame_b = run_recursive_subgame_showcase().map_err(|err| {
        VerticalSliceError::RecursiveSubgamesLayersAndPermutations(format!(
            "recursive subgame showcase failed: {err}"
        ))
    })?;
    let subgame_deterministic =
        subgame_a == subgame_b && subgame_a.showcase_digest == subgame_b.showcase_digest;
    let subgame_ok = subgame_a.max_depth_cap == 4
        && subgame_a.max_depth_reached == 4
        && subgame_a.depth_5_rejected_fail_closed
        && subgame_a.all_parent_digests_exact
        && subgame_a.all_commander_scopes_isolated
        && subgame_a.sideboard_boundary_enforced
        && subgame_a.unwound_frame_count == 4
        && subgame_a.halving_checks.len() == 4
        && subgame_a.final_root_lives.len() == 4
        && subgame_a.final_root_commander_tax_casts > 0
        && subgame_a.final_root_commander_damage == 6
        && subgame_a.showcase_digest != 0
        && subgame_deterministic;

    let layer_a = run_layer_dependency_solver_showcase();
    let layer_b = run_layer_dependency_solver_showcase();
    let layer_deterministic = layer_a == layer_b && layer_a.digest_hex == layer_b.digest_hex;
    let layer_ok = layer_a.schema_version == 1
        && layer_a.all_invariants_passed
        && layer_a.fixtures_run == 15
        && layer_a.total_dependency_edges > 0
        && layer_a.total_cycles_broken >= 3
        && !layer_a.digest_hex.is_empty()
        && layer_a.digest_hex != "0000000000000000"
        && layer_deterministic;

    let perm_a = run_commander_permutation_matrix_showcase();
    let perm_b = run_commander_permutation_matrix_showcase();
    let perm_deterministic =
        perm_a == perm_b && perm_a.report_digest_hex == perm_b.report_digest_hex;
    let perm_ok = perm_a.schema_version == 1
        && perm_a.all_passed
        && perm_a.axes_covered == 12
        && perm_a.t2_verification.complete
        && perm_a.t2_verification.unordered_pairs_covered == 66
        && perm_a.t2_verification.ordered_pairs_covered == 132
        && perm_a.t2_verification.politics_submodes_covered == 4
        && perm_a.t3_verification.complete
        && perm_a.t3_verification.triples_covered == 24
        && perm_a.oracle_parity.engines_verified == 3
        && perm_a.oracle_parity.unverified_mismatches == 0
        && perm_a.divergence_self_test_caught.is_some()
        && perm_a.corpus_bridge.complete
        && perm_a.xmage_oracle_bridge.cross_log_parity_passed
        && perm_a.xmage_oracle_bridge.divergence_detection_verified
        && perm_a.ratchet_result.passed
        && perm_a.report_digest_hex != "0000000000000000"
        && perm_deterministic;

    let passed = subgame_ok && layer_ok && perm_ok;
    if !passed {
        return Err(VerticalSliceError::RecursiveSubgamesLayersAndPermutations(
            format!(
                "subgame_ok={subgame_ok} (depth={}/{}, rej5={}, digest_exact={}, scope_iso={}, wish={}), \
                 layer_ok={layer_ok} (fixtures={}, edges={}, cycles={}, inv={}), \
                 perm_ok={perm_ok} (axes={}, t2={}/{}, t3={}, oracles={}, mm={}, ratchet={})",
                subgame_a.max_depth_reached,
                subgame_a.max_depth_cap,
                subgame_a.depth_5_rejected_fail_closed,
                subgame_a.all_parent_digests_exact,
                subgame_a.all_commander_scopes_isolated,
                subgame_a.sideboard_boundary_enforced,
                layer_a.fixtures_run,
                layer_a.total_dependency_edges,
                layer_a.total_cycles_broken,
                layer_a.all_invariants_passed,
                perm_a.axes_covered,
                perm_a.t2_verification.unordered_pairs_covered,
                perm_a.t2_verification.ordered_pairs_covered,
                perm_a.t3_verification.triples_covered,
                perm_a.oracle_parity.engines_verified,
                perm_a.oracle_parity.unverified_mismatches,
                perm_a.ratchet_result.passed,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "subgame={}|layer={}|perm={}|{passed}",
            subgame_a.showcase_digest, layer_a.digest_hex, perm_a.report_digest_hex,
        )
        .as_bytes(),
    );

    Ok(RecursiveSubgamesLayersAndPermutationsReport {
        status: PillarStatus::Passed,
        passed,
        subgame_max_depth_cap: subgame_a.max_depth_cap,
        subgame_max_depth_reached: subgame_a.max_depth_reached,
        subgame_depth_5_rejected_fail_closed: subgame_a.depth_5_rejected_fail_closed,
        subgame_all_parent_digests_exact: subgame_a.all_parent_digests_exact,
        subgame_all_commander_scopes_isolated: subgame_a.all_commander_scopes_isolated,
        subgame_sideboard_boundary_enforced: subgame_a.sideboard_boundary_enforced,
        subgame_unwound_frame_count: subgame_a.unwound_frame_count,
        subgame_showcase_digest: subgame_a.showcase_digest,
        subgame_deterministic,
        layer_fixtures_run: layer_a.fixtures_run,
        layer_total_dependency_edges: layer_a.total_dependency_edges,
        layer_total_cycles_broken: layer_a.total_cycles_broken,
        layer_all_invariants_passed: layer_a.all_invariants_passed,
        layer_digest_hex: layer_a.digest_hex,
        layer_deterministic,
        perm_axes_covered: perm_a.axes_covered,
        perm_unordered_t2_pairs_covered: perm_a.t2_verification.unordered_pairs_covered,
        perm_ordered_t2_pairs_covered: perm_a.t2_verification.ordered_pairs_covered,
        perm_politics_submodes_covered: perm_a.t2_verification.politics_submodes_covered,
        perm_targeted_t3_triples_covered: perm_a.t3_verification.triples_covered,
        perm_oracle_engines_verified: perm_a.oracle_parity.engines_verified,
        perm_oracle_parity_bps: perm_a.oracle_parity.parity_bps,
        perm_unverified_mismatches: perm_a.oracle_parity.unverified_mismatches,
        perm_corpus_bridge_complete: perm_a.corpus_bridge.complete,
        perm_xmage_cross_log_parity_passed: perm_a.xmage_oracle_bridge.cross_log_parity_passed,
        perm_ratchet_passed: perm_a.ratchet_result.passed,
        perm_report_digest_hex: perm_a.report_digest_hex,
        perm_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_38_divergent_currency_and_raccoon_betrayal()
-> Result<DivergentCurrencyAndRaccoonBetrayalReport, VerticalSliceError> {
    let div_a = run_divergent_universe_showcase();
    let div_b = run_divergent_universe_showcase();
    let divergent_deterministic =
        div_a == div_b && div_a.primary_digest_hex == div_b.primary_digest_hex;
    let divergent_ok = div_a.path_count == 12
        && div_a.early_book_path_labels.len() == 12
        && div_a.equation_catalog_count > 0
        && div_a.peak_active_equations > 0
        && div_a.replay_parity_verified
        && div_a.primary_digest_hex == div_a.replay_digest_hex
        && !div_a.primary_digest_hex.is_empty()
        && div_a.primary_digest_hex != "0000000000000000"
        && div_a.ascension_comparison.a0 != div_a.ascension_comparison.a20
        && divergent_deterministic;

    let mkt_a = run_currency_wars_market_showcase().map_err(|err| {
        VerticalSliceError::DivergentCurrencyAndRaccoonBetrayal(format!(
            "currency wars market showcase failed: {err}"
        ))
    })?;
    let mkt_b = run_currency_wars_market_showcase().map_err(|err| {
        VerticalSliceError::DivergentCurrencyAndRaccoonBetrayal(format!(
            "currency wars market showcase failed: {err}"
        ))
    })?;
    let market_deterministic = mkt_a == mkt_b && mkt_a.report_digest == mkt_b.report_digest;
    let market_all_bonds_verified =
        mkt_a.bronze_bond_verified && mkt_a.silver_bond_verified && mkt_a.gold_bond_verified;
    let market_ok = mkt_a.all_checks_passed
        && mkt_a.seat_count == 4
        && mkt_a.rounds_simulated == 4
        && mkt_a.transactions_recorded > 0
        && mkt_a.interest_tiers_verified == 6
        && mkt_a.shop_levels_verified == 8
        && mkt_a.cascade_merge_verified
        && mkt_a.cascade_merge_events == 4
        && market_all_bonds_verified
        && mkt_a.auction_lots_settled == 2
        && mkt_a.auction_tie_break_verified
        && mkt_a.auction_escrow_refunded > 0
        && mkt_a.auction_burned > 0
        && mkt_a.insufficient_funds_rejected
        && mkt_a.ledger_conserved_every_tx
        && mkt_a.zero_floats_guaranteed
        && mkt_a.final_ledger.conserved
        && mkt_a.report_digest != 0
        && market_deterministic;

    let rac_a = run_raccoon_betrayal_director_showcase();
    let rac_b = run_raccoon_betrayal_director_showcase();
    let raccoon_deterministic = rac_a == rac_b && rac_a.fnv1a_digest == rac_b.fnv1a_digest;
    let soak = &rac_a.soak_summary;
    let soak_outcomes_sum_ok =
        soak.coop_wins + soak.traitor_heist_wins + soak.double_losses == soak.raid_count;
    let raccoon_ok = rac_a.schema_version == 1
        && rac_a.all_invariants_passed
        && rac_a.music_progression.len() == 3
        && rac_a.sample_conservation_verified
        && rac_a.sample_redaction_violations == 0
        && soak.raid_count == 200
        && soak_outcomes_sum_ok
        && soak.conservation_violations == 0
        && soak.redaction_violations == 0
        && rac_a.fnv1a_digest != 0
        && raccoon_deterministic;

    let passed = divergent_ok && market_ok && raccoon_ok;
    if !passed {
        return Err(VerticalSliceError::DivergentCurrencyAndRaccoonBetrayal(
            format!(
                "divergent_ok={divergent_ok} (paths={}, eq={}, active={}, replay={}), \
                 market_ok={market_ok} (seats={}, rounds={}, merges={}, conserved={}), \
                 raccoon_ok={raccoon_ok} (cues={}, raids={}, cons_v={}, red_v={})",
                div_a.path_count,
                div_a.equation_catalog_count,
                div_a.peak_active_equations,
                div_a.replay_parity_verified,
                mkt_a.seat_count,
                mkt_a.rounds_simulated,
                mkt_a.cascade_merge_events,
                mkt_a.ledger_conserved_every_tx,
                rac_a.music_progression.len(),
                soak.raid_count,
                soak.conservation_violations,
                soak.redaction_violations,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "divergent={}|market={}|raccoon={}|{passed}",
            div_a.primary_digest_hex, mkt_a.report_digest, rac_a.fnv1a_digest,
        )
        .as_bytes(),
    );

    Ok(DivergentCurrencyAndRaccoonBetrayalReport {
        status: PillarStatus::Passed,
        passed,
        divergent_path_count: div_a.path_count,
        divergent_equation_catalog_count: div_a.equation_catalog_count,
        divergent_peak_active_equations: div_a.peak_active_equations,
        divergent_peak_expanded_equations: div_a.peak_expanded_equations,
        divergent_replay_parity_verified: div_a.replay_parity_verified,
        divergent_primary_digest_hex: div_a.primary_digest_hex,
        divergent_deterministic,
        market_seat_count: mkt_a.seat_count,
        market_rounds_simulated: mkt_a.rounds_simulated,
        market_transactions_recorded: mkt_a.transactions_recorded,
        market_interest_tiers_verified: mkt_a.interest_tiers_verified,
        market_shop_levels_verified: mkt_a.shop_levels_verified,
        market_cascade_merge_verified: mkt_a.cascade_merge_verified,
        market_cascade_merge_events: mkt_a.cascade_merge_events,
        market_all_bonds_verified,
        market_auction_lots_settled: mkt_a.auction_lots_settled,
        market_auction_tie_break_verified: mkt_a.auction_tie_break_verified,
        market_ledger_conserved_every_tx: mkt_a.ledger_conserved_every_tx,
        market_zero_floats_guaranteed: mkt_a.zero_floats_guaranteed,
        market_report_digest: mkt_a.report_digest,
        market_deterministic,
        raccoon_music_cue_count: rac_a.music_progression.len(),
        raccoon_sample_conservation_verified: rac_a.sample_conservation_verified,
        raccoon_sample_redaction_violations: rac_a.sample_redaction_violations,
        raccoon_soak_raid_count: soak.raid_count,
        raccoon_soak_coop_wins: soak.coop_wins,
        raccoon_soak_traitor_heist_wins: soak.traitor_heist_wins,
        raccoon_soak_double_losses: soak.double_losses,
        raccoon_soak_conservation_violations: soak.conservation_violations,
        raccoon_soak_redaction_violations: soak.redaction_violations,
        raccoon_fnv1a_digest: rac_a.fnv1a_digest,
        raccoon_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_39_formal_ratchet_vi_triad_and_release_gate()
-> Result<FormalRatchetViTriadAndReleaseGateReport, VerticalSliceError> {
    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let fv6_deterministic =
        formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;
    let ratchet_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formal/proof-ratchet.json");
    let ratchet_raw = fs::read_to_string(&ratchet_path).map_err(|err| {
        VerticalSliceError::FormalRatchetViTriadAndReleaseGate(format!(
            "failed to read formal/proof-ratchet.json: {err}"
        ))
    })?;
    let ratchet_json: serde_json::Value = serde_json::from_str(&ratchet_raw).map_err(|err| {
        VerticalSliceError::FormalRatchetViTriadAndReleaseGate(format!(
            "failed to parse formal/proof-ratchet.json: {err}"
        ))
    })?;
    let fv6_ratchet_kani_harnesses = ratchet_json["kani_harnesses"].as_u64().unwrap_or(0) as usize;
    let fv6_ratchet_verus_proof_fns =
        ratchet_json["verus_proof_fns"].as_u64().unwrap_or(0) as usize;
    let fv6_ratchet_lean_theorems = ratchet_json["lean_theorems"].as_u64().unwrap_or(0) as usize;

    let gpu_arena_kani_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/ef-gpu-arena-verifier/src/proofs.rs");
    let gpu_arena_kani_count = fs::read_to_string(&gpu_arena_kani_path)
        .map(|src| {
            src.lines()
                .filter(|line| line.trim() == "#[kani::proof]")
                .count()
        })
        .unwrap_or(0);
    let fv6_formal_kani_total = FORMAL_KANI_HARNESS_COUNT
        + FORMAL_KANI_FV4_HARNESS_COUNT
        + FORMAL_KANI_FV5_HARNESS_COUNT
        + FORMAL_KANI_FV6_HARNESS_COUNT;
    let fv6_workspace_kani_harness_count = fv6_formal_kani_total + gpu_arena_kani_count;
    let fv6_loom_total_model_count = LOOM_TOTAL_MODEL_COUNT;
    let fv6_loom_total_async_future_count = LOOM_TOTAL_ASYNC_FUTURE_COUNT;
    let fv6_ok = formal_a.all_models_verified
        && fv6_deterministic
        && FORMAL_KANI_FV6_HARNESS_COUNT >= 4
        && fv6_formal_kani_total >= 31
        && fv6_workspace_kani_harness_count >= 38
        && fv6_ratchet_kani_harnesses >= 34
        && fv6_ratchet_verus_proof_fns >= 66
        && fv6_ratchet_lean_theorems >= 105
        && fv6_loom_total_model_count >= 15
        && fv6_loom_total_async_future_count >= 10;

    let triad_a = run_diff_triad_harness_showcase();
    let triad_b = run_diff_triad_harness_showcase();
    let triad_deterministic = triad_a == triad_b && triad_a.triad_digest == triad_b.triad_digest;
    let triad_ok = triad_a.all_domains_passed
        && triad_a.total_regression_deltas == 0
        && triad_a.domains.len() == 3
        && triad_a.render.arena_leaked_bytes == 0
        && triad_a.gameplay.total_divergences == 0
        && triad_a.gui.total_a11y_violations == 0
        && triad_a.gui.max_skip_latency_ms == 0
        && triad_a.triad_digest != 0
        && triad_deterministic;

    let gate_a = run_live_release_gate_showcase();
    let gate_b = run_live_release_gate_showcase();
    let gate_deterministic = gate_a == gate_b && gate_a.signature == gate_b.signature;
    let gate_approved = gate_a.decision.is_approved();
    let gate_blocker_count = gate_a.decision.blockers().len();
    let gate_all_domains_passed =
        !gate_a.domains.is_empty() && gate_a.domains.iter().all(|d| d.passed);
    let gate_digest_verified = gate_a.verify_digest();
    let gate_ok = gate_approved
        && gate_blocker_count == 0
        && gate_all_domains_passed
        && gate_digest_verified
        && gate_a.monotonic_counts.pillars >= 39
        && gate_a.monotonic_counts.mcp_tools >= 158
        && gate_a.monotonic_counts.ci_gates >= 137
        && gate_a.formal_proofs.kani_harnesses >= 38
        && gate_a.formal_proofs.verus_proof_fns >= 76
        && gate_a.formal_proofs.lean_theorems >= 123
        && gate_a.formal_proofs.loom_models >= 15
        && gate_a.formal_proofs.escapes == 0
        && gate_a.corpus.total_catalog_cards_audited >= 28_000
        && gate_a.packaging_report.passed
        && gate_a.voice_report.passed
        && gate_deterministic;

    let passed = fv6_ok && triad_ok && gate_ok;
    if !passed {
        return Err(VerticalSliceError::FormalRatchetViTriadAndReleaseGate(
            format!(
                "fv6_ok={fv6_ok} (kani={fv6_workspace_kani_harness_count}, loom={fv6_loom_total_model_count}/{fv6_loom_total_async_future_count}, det={fv6_deterministic}), \
                 triad_ok={triad_ok} (all={}, deltas={}, det={triad_deterministic}), \
                 gate_ok={gate_ok} (approved={gate_approved}, blockers={gate_blocker_count}, digest={gate_digest_verified}, det={gate_deterministic})",
                triad_a.all_domains_passed, triad_a.total_regression_deltas,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "fv6={fv6_workspace_kani_harness_count}/{fv6_loom_total_model_count}|triad={}|gate={}|{passed}",
            triad_a.triad_digest, gate_a.signature.payload_fnv1a64_hex,
        )
        .as_bytes(),
    );

    Ok(FormalRatchetViTriadAndReleaseGateReport {
        status: PillarStatus::Passed,
        passed,
        fv6_formal_kani_fv6_harness_count: FORMAL_KANI_FV6_HARNESS_COUNT,
        fv6_formal_kani_total,
        fv6_workspace_kani_harness_count,
        fv6_ratchet_kani_harnesses,
        fv6_ratchet_verus_proof_fns,
        fv6_ratchet_lean_theorems,
        fv6_loom_total_model_count,
        fv6_loom_total_async_future_count,
        fv6_all_models_verified: formal_a.all_models_verified,
        fv6_deterministic,
        triad_all_domains_passed: triad_a.all_domains_passed,
        triad_total_regression_deltas: triad_a.total_regression_deltas,
        triad_domain_count: triad_a.domains.len(),
        triad_render_arena_leaked_bytes: triad_a.render.arena_leaked_bytes,
        triad_gameplay_total_divergences: triad_a.gameplay.total_divergences,
        triad_gui_total_a11y_violations: triad_a.gui.total_a11y_violations,
        triad_gui_max_skip_latency_ms: triad_a.gui.max_skip_latency_ms,
        triad_digest: triad_a.triad_digest,
        triad_deterministic,
        gate_approved,
        gate_blocker_count,
        gate_all_domains_passed,
        gate_digest_verified,
        gate_pillars: gate_a.monotonic_counts.pillars,
        gate_mcp_tools: gate_a.monotonic_counts.mcp_tools,
        gate_ci_gates: gate_a.monotonic_counts.ci_gates,
        gate_kani_harnesses: gate_a.formal_proofs.kani_harnesses,
        gate_verus_proof_fns: gate_a.formal_proofs.verus_proof_fns,
        gate_lean_theorems: gate_a.formal_proofs.lean_theorems,
        gate_loom_models: gate_a.formal_proofs.loom_models,
        gate_proof_escapes: gate_a.formal_proofs.escapes,
        gate_corpus_cards_audited: gate_a.corpus.total_catalog_cards_audited,
        gate_packaging_passed: gate_a.packaging_report.passed,
        gate_voice_licensing_passed: gate_a.voice_report.passed,
        gate_signature_fnv1a64_hex: gate_a.signature.payload_fnv1a64_hex,
        gate_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_40_multiplayer_commander_and_deckbuilder()
-> Result<MultiplayerCommanderAndDeckbuilderReport, VerticalSliceError> {
    let srv = showcase_dedicated_server()
        .map_err(|err| VerticalSliceError::MultiplayerCommanderAndDeckbuilder(err.to_string()))?;
    let db = run_arena_deckbuilder_ui_showcase();
    let imp = showcase_import_report();
    let passed = srv.rooms_created >= 1
        && srv.spectator_redaction_verified
        && srv.reconnect_catchup_verified
        && srv.replay_verified
        && db.all_checks_passed
        && imp.formats_tested > 0
        && imp.all_roundtrips_ok;
    if !passed {
        return Err(VerticalSliceError::MultiplayerCommanderAndDeckbuilder(
            format!(
                "srv_ok={} db_ok={} imp_ok={}",
                srv.replay_verified, db.all_checks_passed, imp.all_roundtrips_ok
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "srv={}|db={}|imp={}|{passed}",
            srv.final_digest, db.final_state_digest, imp.formats_tested
        )
        .as_bytes(),
    );
    Ok(MultiplayerCommanderAndDeckbuilderReport {
        status: PillarStatus::Passed,
        passed,
        server_rooms_created: srv.rooms_created,
        server_pod_seats: srv.pod_seats,
        server_spectator_redaction_verified: srv.spectator_redaction_verified,
        server_reconnect_catchup_verified: srv.reconnect_catchup_verified,
        server_replay_verified: srv.replay_verified,
        deckbuilder_catalog_card_count: db.catalog_card_count,
        deckbuilder_all_checks_passed: db.all_checks_passed,
        import_formats_tested: imp.formats_tested,
        import_all_roundtrips_ok: imp.all_roundtrips_ok,
        pillar_digest,
    })
}

pub(super) fn run_pillar_41_story_roguelike_betrayal_and_tutorial_hub()
-> Result<StoryRoguelikeBetrayalAndTutorialHubReport, VerticalSliceError> {
    let story = showcase_hsr_story_campaign();
    let roguelike = showcase_divergent_roguelike();
    let raccoon = showcase_pvpve_raccoon_mode();
    let bots = showcase_commander_smart_bots();
    let tutorial = showcase_interactive_tutorial();
    let passed = story.validation_passed
        && story.spoiler_findings_count == 0
        && roguelike.invariants_verified
        && raccoon.turn_one_betrayal_blocked
        && raccoon.conservation.conserved
        && bots.personalities.len() >= 4
        && tutorial.chapters_completed == 5
        && tutorial.completion_percent == 100
        && tutorial.mistake_undo_verified
        && tutorial.save_round_trip_verified;
    if !passed {
        return Err(VerticalSliceError::StoryRoguelikeBetrayalAndTutorialHub(
            format!(
                "story={} rogue={} rac={} bots={} tut={}",
                story.validation_passed,
                roguelike.invariants_verified,
                raccoon.conservation.conserved,
                bots.personalities.len(),
                tutorial.chapters_completed
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "story={}|rogue={}|rac={}|tut={}|{passed}",
            story.determinism_digest,
            roguelike.replay_digest,
            raccoon.replay_digest,
            tutorial.digest
        )
        .as_bytes(),
    );
    Ok(StoryRoguelikeBetrayalAndTutorialHubReport {
        status: PillarStatus::Passed,
        passed,
        story_chapter_count: story.chapter_count,
        story_total_cards: story.total_cards,
        story_validation_passed: story.validation_passed,
        roguelike_nodes_cleared: roguelike.nodes_cleared,
        roguelike_invariants_verified: roguelike.invariants_verified,
        raccoon_turn_one_betrayal_blocked: raccoon.turn_one_betrayal_blocked,
        raccoon_conserved: raccoon.conservation.conserved,
        smart_bot_personality_count: bots.personalities.len(),
        tutorial_chapters_completed: tutorial.chapters_completed,
        tutorial_completion_percent: tutorial.completion_percent,
        pillar_digest,
    })
}

pub(super) fn run_pillar_42_card_renderer_and_mechanic_explainer()
-> Result<CardRendererAndMechanicExplainerReport, VerticalSliceError> {
    let renderer = showcase_card_renderer_core();
    let rich_text = showcase_rich_card_text();
    let explainer = showcase_mechanic_explainer();
    let renderer_all_clean = renderer.lod_count > 0
        && renderer
            .entries
            .iter()
            .all(|e| e.zero_primary_overlaps && e.all_in_bounds);
    let passed = renderer_all_clean
        && rich_text.verbose_card_fits
        && rich_text.saga_card_fits
        && explainer.total_mechanics > 0
        && explainer.rejection_code_count > 0;
    if !passed {
        return Err(VerticalSliceError::CardRendererAndMechanicExplainer(
            format!(
                "renderer={renderer_all_clean} verbose={} saga={} mechanics={}",
                rich_text.verbose_card_fits, rich_text.saga_card_fits, explainer.total_mechanics
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "renderer={}|text={}|explainer={}|{passed}",
            renderer.combined_digest_fnv1a, rich_text.verbose_digest_hex, explainer.catalog_digest
        )
        .as_bytes(),
    );
    Ok(CardRendererAndMechanicExplainerReport {
        status: PillarStatus::Passed,
        passed,
        renderer_lod_count: renderer.lod_count,
        renderer_total_svg_bytes: renderer.total_svg_bytes,
        renderer_all_clean,
        rich_text_verbose_card_fits: rich_text.verbose_card_fits,
        rich_text_saga_card_fits: rich_text.saga_card_fits,
        explainer_total_mechanics: explainer.total_mechanics,
        explainer_rejection_code_count: explainer.rejection_code_count,
        pillar_digest,
    })
}

pub(super) fn run_pillar_43_browser_wasm_gateway_and_arena_gui()
-> Result<BrowserWasmGatewayAndArenaGuiReport, VerticalSliceError> {
    let gw = showcase_ws_multiplayer_gateway()
        .map_err(|err| VerticalSliceError::BrowserWasmGatewayAndArenaGui(err.to_string()))?;
    let gui = run_arena_bevy_gui_showcase()
        .map_err(|err| VerticalSliceError::BrowserWasmGatewayAndArenaGui(err.to_string()))?;
    let passed = gw.healthz_verified
        && gw.ws_handshake_verified
        && gw.efnt_relay_verified
        && gui.solo_flow_verified
        && gui.multiplayer_lobby_verified
        && gui.hidden_info_isolated;
    if !passed {
        return Err(VerticalSliceError::BrowserWasmGatewayAndArenaGui(format!(
            "gw=({},{},{}) gui=({},{},{})",
            gw.healthz_verified,
            gw.ws_handshake_verified,
            gw.efnt_relay_verified,
            gui.solo_flow_verified,
            gui.multiplayer_lobby_verified,
            gui.hidden_info_isolated
        )));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "gw={}|gui={}|{passed}",
            gw.peak_active_ws_clients, gui.outcome_digest
        )
        .as_bytes(),
    );
    Ok(BrowserWasmGatewayAndArenaGuiReport {
        status: PillarStatus::Passed,
        passed,
        gateway_healthz_verified: gw.healthz_verified,
        gateway_ws_handshake_verified: gw.ws_handshake_verified,
        gateway_efnt_relay_verified: gw.efnt_relay_verified,
        gui_solo_flow_verified: gui.solo_flow_verified,
        gui_multiplayer_lobby_verified: gui.multiplayer_lobby_verified,
        gui_hidden_info_isolated: gui.hidden_info_isolated,
        pillar_digest,
    })
}

pub(super) fn run_pillar_44_worktree_orchestrator_and_design_workbench()
-> Result<WorktreeOrchestratorAndDesignWorkbenchReport, VerticalSliceError> {
    let wt = showcase_worktree_orchestrator();
    let wb = showcase_design_workbench();
    let passed = !wt.subcommands.is_empty()
        && !wt.invariants.is_empty()
        && wb.merge_valid
        && wb.merged_card_count > 0
        && wb.sample_pack_count >= 2;
    if !passed {
        return Err(VerticalSliceError::WorktreeOrchestratorAndDesignWorkbench(
            format!(
                "wt_cmds={} wb_valid={} wb_cards={}",
                wt.subcommands.len(),
                wb.merge_valid,
                wb.merged_card_count
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "wt={}|wb={}|{passed}",
            wt.subcommands.len(),
            wb.merged_card_count
        )
        .as_bytes(),
    );
    Ok(WorktreeOrchestratorAndDesignWorkbenchReport {
        status: PillarStatus::Passed,
        passed,
        worktree_subcommand_count: wt.subcommands.len(),
        worktree_invariant_count: wt.invariants.len(),
        workbench_sample_pack_count: wb.sample_pack_count,
        workbench_merged_card_count: wb.merged_card_count,
        workbench_merge_valid: wb.merge_valid,
        pillar_digest,
    })
}

pub(super) fn run_pillar_45_deck_collection_upgrade_and_search()
-> Result<DeckCollectionUpgradeAndSearchReport, VerticalSliceError> {
    let collection = showcase_deck_collection_manager();
    let advisor = showcase_deck_upgrade_advisor();
    let search = showcase_card_search_filter();
    let passed = collection.deck_count >= 3
        && collection.json_roundtrip_ok
        && advisor.catalog_size > 0
        && advisor.recommendation_count > 0
        && search.catalog_size > 0
        && !search.matched_names.is_empty();
    if !passed {
        return Err(VerticalSliceError::DeckCollectionUpgradeAndSearch(format!(
            "decks={} rt={} advisor_recs={} search_hits={}",
            collection.deck_count,
            collection.json_roundtrip_ok,
            advisor.recommendation_count,
            search.matched_names.len()
        )));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "col={}|adv={}|src={}|{passed}",
            collection.vault_digest, advisor.digest, search.digest
        )
        .as_bytes(),
    );
    Ok(DeckCollectionUpgradeAndSearchReport {
        status: PillarStatus::Passed,
        passed,
        collection_deck_count: collection.deck_count,
        collection_json_roundtrip_ok: collection.json_roundtrip_ok,
        advisor_catalog_size: advisor.catalog_size,
        advisor_recommendation_count: advisor.recommendation_count,
        search_catalog_size: search.catalog_size,
        search_matched_count: search.matched_names.len(),
        pillar_digest,
    })
}

pub(super) fn run_pillar_46_hsr_dfc_sagas_limited_and_sideboard()
-> Result<HsrDfcSagasLimitedAndSideboardReport, VerticalSliceError> {
    let dfc = showcase_hsr_dfc_sagas();
    let limited = showcase_draft_sealed_gui_ux();
    let sideboard = showcase_sideboard_bo3_ux();
    let passed = dfc.card_count > 0
        && dfc.pack_valid
        && dfc.issue_count == 0
        && limited.draft_seat_count == 8
        && limited.redaction_verified
        && limited.sealed_deck_legal
        && sideboard.lurrus_still_legal
        && sideboard.reverted_cleanly;
    if !passed {
        return Err(VerticalSliceError::HsrDfcSagasLimitedAndSideboard(format!(
            "dfc_valid={} issues={} draft_redacted={} sealed_legal={} sb_reverted={}",
            dfc.pack_valid,
            dfc.issue_count,
            limited.redaction_verified,
            limited.sealed_deck_legal,
            sideboard.reverted_cleanly
        )));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "dfc={}|lim={}|sb={}|{passed}",
            dfc.card_count, limited.total_pod_cards, sideboard.showcase_digest
        )
        .as_bytes(),
    );
    Ok(HsrDfcSagasLimitedAndSideboardReport {
        status: PillarStatus::Passed,
        passed,
        dfc_card_count: dfc.card_count,
        dfc_pack_valid: dfc.pack_valid,
        draft_seat_count: limited.draft_seat_count,
        draft_redaction_verified: limited.redaction_verified,
        sealed_deck_legal: limited.sealed_deck_legal,
        sideboard_lurrus_still_legal: sideboard.lurrus_still_legal,
        sideboard_reverted_cleanly: sideboard.reverted_cleanly,
        pillar_digest,
    })
}

pub(super) fn run_pillar_47_commander_politics_stack_and_board_presets()
-> Result<CommanderPoliticsStackAndBoardPresetsReport, VerticalSliceError> {
    let politics = showcase_commander_politics_hud();
    let stack = showcase_stack_trigger_ux();
    let board = showcase_arena_board_presets();
    let passed = politics.seat_count == 4
        && !politics.deals.is_empty()
        && !stack.ordered_triggers_bottom_to_top.is_empty()
        && board.preset_count > 0
        && board.raw_token_count > board.grouped_stack_count;
    if !passed {
        return Err(VerticalSliceError::CommanderPoliticsStackAndBoardPresets(
            format!(
                "seats={} deals={} triggers={} presets={} tokens={}->{}",
                politics.seat_count,
                politics.deals.len(),
                stack.ordered_triggers_bottom_to_top.len(),
                board.preset_count,
                board.raw_token_count,
                board.grouped_stack_count
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "pol={}|stk={}|brd={}|{passed}",
            politics.digest, stack.state_digest, board.snapshot_digest
        )
        .as_bytes(),
    );
    Ok(CommanderPoliticsStackAndBoardPresetsReport {
        status: PillarStatus::Passed,
        passed,
        politics_seat_count: politics.seat_count,
        politics_deal_count: politics.deals.len(),
        stack_ordered_trigger_count: stack.ordered_triggers_bottom_to_top.len(),
        board_preset_count: board.preset_count,
        board_raw_token_count: board.raw_token_count,
        board_grouped_stack_count: board.grouped_stack_count,
        pillar_digest,
    })
}

pub(super) fn run_pillar_48_matchmaker_quests_and_cosmetics()
-> Result<MatchmakerQuestsAndCosmeticsReport, VerticalSliceError> {
    let matchmaker = showcase_commander_matchmaker();
    let quests = showcase_quests_mastery_pass()
        .map_err(|err| VerticalSliceError::MatchmakerQuestsAndCosmetics(err.to_string()))?;
    let cosmetics = showcase_cosmetics_playmats();
    let passed = !matchmaker.matched_pods.is_empty()
        && !matchmaker.swiss_standings.is_empty()
        && quests.mastery_level >= 1
        && quests.roundtrip_verified
        && cosmetics.sleeve_count > 0
        && cosmetics.playmat_count > 0
        && cosmetics.svg_checks.zero_external_urls_ok
        && cosmetics.runtime_checks.commercial_fallback_active
        && cosmetics.runtime_checks.json_roundtrip_digest_match;
    if !passed {
        return Err(VerticalSliceError::MatchmakerQuestsAndCosmetics(format!(
            "pods={} swiss={} mastery={} rt={} comm_fb={}",
            matchmaker.matched_pods.len(),
            matchmaker.swiss_standings.len(),
            quests.mastery_level,
            quests.roundtrip_verified,
            cosmetics.runtime_checks.commercial_fallback_active
        )));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "mm={}|q={}|cos={}|{passed}",
            matchmaker.digest_hex, quests.profile_digest, cosmetics.combined_digest_fnv1a
        )
        .as_bytes(),
    );
    Ok(MatchmakerQuestsAndCosmeticsReport {
        status: PillarStatus::Passed,
        passed,
        matchmaker_matched_pod_count: matchmaker.matched_pods.len(),
        matchmaker_swiss_player_count: matchmaker.swiss_standings.len(),
        quests_mastery_level: quests.mastery_level,
        quests_roundtrip_verified: quests.roundtrip_verified,
        cosmetics_sleeve_count: cosmetics.sleeve_count,
        cosmetics_playmat_count: cosmetics.playmat_count,
        cosmetics_commercial_fallback_active: cosmetics.runtime_checks.commercial_fallback_active,
        pillar_digest,
    })
}

pub(super) fn run_pillar_49_mobile_touch_voice_emote_and_spectator_hud()
-> Result<MobileTouchVoiceEmoteAndSpectatorHudReport, VerticalSliceError> {
    let mobile = showcase_mobile_touch_shell();
    let voice = showcase_voice_emote_director();
    let spectator = showcase_live_match_spectator_hud();
    let passed = !mobile.breakpoints_verified.is_empty()
        && mobile.json_round_trip_ok
        && voice.catalog_cue_count > 0
        && voice.covered_event_count >= 12
        && spectator.win_prob_conservation_verified
        && spectator.anti_snipe_redaction_verified
        && spectator.bookmark_count > 0;
    if !passed {
        return Err(VerticalSliceError::MobileTouchVoiceEmoteAndSpectatorHud(
            format!(
                "bp={} mob_rt={} cues={} events={} wp={} anti_snipe={}",
                mobile.breakpoints_verified.len(),
                mobile.json_round_trip_ok,
                voice.catalog_cue_count,
                voice.covered_event_count,
                spectator.win_prob_conservation_verified,
                spectator.anti_snipe_redaction_verified
            ),
        ));
    }
    let pillar_digest = fnv1a_64(
        format!(
            "mob={}|vox={}|spec={}|{passed}",
            mobile.state_digest, voice.commercial_digest, spectator.digest_fnv1a_64
        )
        .as_bytes(),
    );
    Ok(MobileTouchVoiceEmoteAndSpectatorHudReport {
        status: PillarStatus::Passed,
        passed,
        mobile_breakpoint_count: mobile.breakpoints_verified.len(),
        mobile_json_roundtrip_ok: mobile.json_round_trip_ok,
        voice_catalog_cue_count: voice.catalog_cue_count,
        voice_covered_event_count: voice.covered_event_count,
        spectator_win_prob_conserved: spectator.win_prob_conservation_verified,
        spectator_anti_snipe_verified: spectator.anti_snipe_redaction_verified,
        spectator_bookmark_count: spectator.bookmark_count,
        pillar_digest,
    })
}
