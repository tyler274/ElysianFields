#![forbid(unsafe_code)]

use ef_card_summon_3d_fx::summon_timeline_and_fx_cap_bounds::{
    DEFAULT_FX_EMITTER_CAP, MAX_FX_EMITTER_CAP, MAX_SUMMON_DURATION_MS, MIN_FX_EMITTER_CAP,
    MIN_SUMMON_DURATION_MS, REDUCED_MOTION_MAX_FLASH_HZ, REDUCED_MOTION_MAX_FLASH_PERMILLE,
    STANDARD_MAX_FLASH_HZ, STANDARD_MAX_FLASH_PERMILLE, SummonTimelineBoundsState,
    SummonTimelinePhase, advance_summon_timeline_pure, clamp_emitter_cap_pure,
    clamp_flash_envelope_pure, clamp_summon_duration_ms_pure, phase_for_progress_pure,
    release_emitters_bounded_pure, reserve_emitters_bounded_pure,
    select_clamped_mode_for_emitter_budget_pure, timeline_progress_permille_pure,
};
use ef_card_summon_3d_fx::{
    CardArchetype, ClarityThrottlePolicy, CombatFxKind, CombatFxRequest, FxMode, HsrElement,
    HsrPath, PowerToughness, ShowcaseReport, SummonChoreographer, SummonFxError, SummonRequest,
    Vec3Mm, build_combat_fx_timeline, build_summon_timeline, monolith_scale_for_count,
    showcase_card_summon_3d_fx,
};

fn sample_request(
    card_id: u64,
    card_name: &str,
    owner_seat: u8,
    archetype: CardArchetype,
    path: HsrPath,
    element: HsrElement,
) -> SummonRequest {
    SummonRequest {
        card_id,
        card_name: card_name.to_owned(),
        owner_seat,
        archetype,
        path,
        element,
        origin_mm: Vec3Mm::new(0, 0, 0),
        target_mm: Vec3Mm::new(120, 40, -80),
        stats: Some(PowerToughness::new(4, 4)),
        loyalty_or_counters: None,
        keywords: vec!["vigilance".to_owned()],
        voice_cue_id: Some("cue_vo_01".to_owned()),
        ost_stinger_id: Some("cue_ost_01".to_owned()),
    }
}

#[test]
fn timeline_duration_bounds_monotonic_phases_instant_skip_and_flash_ceilings() {
    const {
        assert!(MIN_SUMMON_DURATION_MS < MAX_SUMMON_DURATION_MS);
        assert!(REDUCED_MOTION_MAX_FLASH_PERMILLE < STANDARD_MAX_FLASH_PERMILLE);
        assert!(REDUCED_MOTION_MAX_FLASH_HZ < STANDARD_MAX_FLASH_HZ);
    }

    assert_eq!(clamp_summon_duration_ms_pure(0), MIN_SUMMON_DURATION_MS);
    assert_eq!(
        clamp_summon_duration_ms_pure(MIN_SUMMON_DURATION_MS - 1),
        MIN_SUMMON_DURATION_MS
    );
    assert_eq!(
        clamp_summon_duration_ms_pure(MAX_SUMMON_DURATION_MS + 5_000),
        MAX_SUMMON_DURATION_MS
    );
    assert_eq!(clamp_summon_duration_ms_pure(1_200), 1_200);

    let duration_ms = 1_000;
    let mut state = SummonTimelineBoundsState {
        elapsed_ms: 0,
        duration_ms,
        phase: phase_for_progress_pure(0, duration_ms),
    };
    assert_eq!(state.phase, SummonTimelinePhase::Intro);
    assert_eq!(timeline_progress_permille_pure(0, duration_ms), 0);

    let zero_step = advance_summon_timeline_pure(state, 0);
    assert_eq!(zero_step, state);

    let mut seen_phases = vec![state.phase];
    let mut prev_permille = 0u16;
    for _ in 0..8 {
        let next = advance_summon_timeline_pure(state, 150);
        let permille = timeline_progress_permille_pure(next.elapsed_ms, next.duration_ms);
        assert!(next.elapsed_ms >= state.elapsed_ms);
        assert!(next.elapsed_ms <= next.duration_ms);
        assert!(next.phase.rank() >= state.phase.rank());
        assert!(permille >= prev_permille);
        assert!(permille <= 1_000);
        if seen_phases.last().copied() != Some(next.phase) {
            seen_phases.push(next.phase);
        }
        prev_permille = permille;
        state = next;
    }

    assert_eq!(state.elapsed_ms, duration_ms);
    assert_eq!(state.phase, SummonTimelinePhase::Complete);
    assert_eq!(prev_permille, 1_000);
    assert_eq!(
        seen_phases,
        vec![
            SummonTimelinePhase::Intro,
            SummonTimelinePhase::Manifest,
            SummonTimelinePhase::Peak,
            SummonTimelinePhase::Settle,
            SummonTimelinePhase::Complete,
        ]
    );

    let instant_skip = advance_summon_timeline_pure(
        SummonTimelineBoundsState {
            elapsed_ms: 0,
            duration_ms: MAX_SUMMON_DURATION_MS,
            phase: SummonTimelinePhase::Intro,
        },
        u32::MAX,
    );
    assert_eq!(instant_skip.elapsed_ms, MAX_SUMMON_DURATION_MS);
    assert_eq!(instant_skip.phase, SummonTimelinePhase::Complete);

    for (intensity, hz) in [
        (0, 0),
        (250, 2),
        (600, 6),
        (1_000, 12),
        (u16::MAX, u16::MAX),
    ] {
        let standard = clamp_flash_envelope_pure(intensity, hz, false);
        let reduced = clamp_flash_envelope_pure(intensity, hz, true);
        assert!(standard.intensity_permille <= STANDARD_MAX_FLASH_PERMILLE);
        assert!(standard.pulse_rate_hz <= STANDARD_MAX_FLASH_HZ);
        assert!(reduced.intensity_permille <= REDUCED_MOTION_MAX_FLASH_PERMILLE);
        assert!(reduced.pulse_rate_hz <= REDUCED_MOTION_MAX_FLASH_HZ);
        assert!(reduced.intensity_permille <= standard.intensity_permille);
        assert!(reduced.pulse_rate_hz <= standard.pulse_rate_hz);
    }

    let mut choreo = SummonChoreographer::with_defaults();
    let req = sample_request(
        101,
        "Astral Vanguard",
        0,
        CardArchetype::Commander,
        HsrPath::Preservation,
        HsrElement::Ice,
    );
    let _ = choreo.submit_summon(&req).expect("submit commander");
    let hold_snap = choreo.tick_ms(0);
    assert_eq!(hold_snap.clock_ms, 0);
    assert!(hold_snap.retired_timeline_ids.is_empty());
    assert_eq!(choreo.active_count(), 1);
    assert!(hold_snap.within_budget);

    let finish_snap = choreo.tick_ms(MAX_SUMMON_DURATION_MS);
    assert_eq!(finish_snap.retired_timeline_ids.len(), 1);
    assert_eq!(choreo.active_count(), 0);
    assert!(finish_snap.within_budget);
}

#[test]
fn emitter_and_timeline_caps_mode_demotion_and_fail_closed_validation() {
    const {
        assert!(MIN_FX_EMITTER_CAP <= DEFAULT_FX_EMITTER_CAP);
        assert!(DEFAULT_FX_EMITTER_CAP <= MAX_FX_EMITTER_CAP);
    }

    assert_eq!(clamp_emitter_cap_pure(0), MIN_FX_EMITTER_CAP);
    assert_eq!(
        clamp_emitter_cap_pure(DEFAULT_FX_EMITTER_CAP),
        DEFAULT_FX_EMITTER_CAP
    );
    assert_eq!(clamp_emitter_cap_pure(u16::MAX), MAX_FX_EMITTER_CAP);

    for (active, cap, requested) in [
        (0, 0, 10),
        (0, DEFAULT_FX_EMITTER_CAP, 64),
        (200, DEFAULT_FX_EMITTER_CAP, 128),
        (DEFAULT_FX_EMITTER_CAP, DEFAULT_FX_EMITTER_CAP, 32),
        (1_500, u16::MAX, u16::MAX),
    ] {
        let out = reserve_emitters_bounded_pure(active, cap, requested);
        assert_eq!(out.cap, clamp_emitter_cap_pure(cap));
        assert!(out.active_after <= out.cap);
        assert_eq!(
            u32::from(out.granted) + u32::from(out.rejected),
            u32::from(requested)
        );
    }
    assert_eq!(release_emitters_bounded_pure(12, 4), 8);
    assert_eq!(release_emitters_bounded_pure(12, 99), 0);

    let cap = FxMode::FullCinematic.emitter_cap();
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(FxMode::FullCinematic, 0, cap),
        FxMode::FullCinematic
    );
    let mid_active = cap.saturating_sub(FxMode::StandardHologram.emitter_cap());
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(FxMode::FullCinematic, mid_active, cap),
        FxMode::StandardHologram
    );
    let tight_active = cap.saturating_sub(FxMode::MicroFlash.emitter_cap());
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(FxMode::FullCinematic, tight_active, cap),
        FxMode::MicroFlash
    );
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(FxMode::FullCinematic, cap, cap),
        FxMode::BatchedBanner
    );

    let req = sample_request(
        202,
        "Starlight Lancer",
        1,
        CardArchetype::Creature,
        HsrPath::Hunt,
        HsrElement::Wind,
    );
    let mut tl = build_summon_timeline(7, &req, FxMode::FullCinematic, 1).expect("timeline");
    assert_eq!(tl.mode, FxMode::FullCinematic);
    assert!(!tl.camera_track.is_empty());
    tl.demote_mode();
    assert_eq!(tl.mode, FxMode::StandardHologram);
    tl.demote_mode();
    assert_eq!(tl.mode, FxMode::MicroFlash);
    assert!(tl.camera_track.is_empty());
    assert!(tl.max_emitters <= FxMode::MicroFlash.emitter_cap());
    assert_eq!(tl.frame_cost_us, FxMode::MicroFlash.frame_cost_us());
    tl.demote_mode();
    assert_eq!(tl.mode, FxMode::BatchedBanner);
    assert_eq!(tl.total_duration_ms, MIN_SUMMON_DURATION_MS);

    let combat_req = CombatFxRequest {
        kind: CombatFxKind::CounterspellShatter {
            countered_card_id: 202,
        },
        label: "Spell Shatter".to_owned(),
        owner_seat: 2,
        path: HsrPath::Erudition,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(0, 0, 0),
        target_mm: Vec3Mm::new(0, 80, 0),
    };
    let combat_tl = build_combat_fx_timeline(8, &combat_req, FxMode::MicroFlash).expect("combat");
    assert!(combat_tl.max_emitters <= FxMode::MicroFlash.emitter_cap());
    assert!(combat_tl.total_duration_ms >= MIN_SUMMON_DURATION_MS);
    assert!(combat_tl.total_duration_ms <= MAX_SUMMON_DURATION_MS);

    let zero_frame = ClarityThrottlePolicy {
        max_frame_cost_us: 0,
        ..ClarityThrottlePolicy::default()
    };
    assert_eq!(
        zero_frame.validate(),
        Err(SummonFxError::InvalidFrameBudget(0))
    );
    assert!(matches!(
        SummonChoreographer::new(zero_frame),
        Err(SummonFxError::InvalidFrameBudget(0))
    ));

    let zero_emitters = ClarityThrottlePolicy {
        max_active_particle_emitters: 0,
        ..ClarityThrottlePolicy::default()
    };
    assert_eq!(
        zero_emitters.validate(),
        Err(SummonFxError::InvalidEmitterBudget(0))
    );

    let zero_timelines = ClarityThrottlePolicy {
        max_concurrent_timelines: 0,
        ..ClarityThrottlePolicy::default()
    };
    assert_eq!(
        zero_timelines.validate(),
        Err(SummonFxError::InvalidConcurrentTimelineBudget(0))
    );

    let mut choreo = SummonChoreographer::with_defaults();
    let blank = sample_request(
        303,
        "   ",
        0,
        CardArchetype::Creature,
        HsrPath::Destruction,
        HsrElement::Fire,
    );
    assert_eq!(
        choreo.submit_summon(&blank),
        Err(SummonFxError::EmptyCardName)
    );
    let token = sample_request(
        304,
        "Clockwork Drone",
        0,
        CardArchetype::TokenCreature,
        HsrPath::Elation,
        HsrElement::Lightning,
    );
    assert_eq!(
        choreo.submit_token_batch(&token, 0),
        Err(SummonFxError::ZeroTokenCount)
    );
    assert_eq!(
        choreo.submit_storm_spell(&token, 0),
        Err(SummonFxError::ZeroStormCount)
    );

    assert!(monolith_scale_for_count(500) >= monolith_scale_for_count(10));
    assert!(monolith_scale_for_count(10) >= monolith_scale_for_count(1));
}

#[test]
fn choreographer_determinism_showcase_budget_ascii_and_serde_round_trip() {
    let run_sequence = || {
        let mut choreo = SummonChoreographer::with_defaults();
        choreo.begin_turn(3);
        let cmd = sample_request(
            401,
            "Radiant Helmsman",
            0,
            CardArchetype::Commander,
            HsrPath::Harmony,
            HsrElement::Imaginary,
        );
        let tok = sample_request(
            402,
            "Scout Automaton",
            0,
            CardArchetype::TokenCreature,
            HsrPath::Elation,
            HsrElement::Lightning,
        );
        let combat = CombatFxRequest {
            kind: CombatFxKind::BoardWipeSweep {
                affected_permanents: 18,
            },
            label: "Sweep Pulse".to_owned(),
            owner_seat: 1,
            path: HsrPath::Nihility,
            element: HsrElement::Quantum,
            origin_mm: Vec3Mm::new(-100, 0, 0),
            target_mm: Vec3Mm::new(100, 0, 0),
        };
        let _ = choreo.submit_summon(&cmd).expect("commander");
        let _ = choreo.submit_token_batch(&tok, 250).expect("tokens");
        let _ = choreo.submit_storm_spell(&tok, 12).expect("storm");
        let _ = choreo.submit_combat_event(&combat).expect("combat");

        let mut snapshots = Vec::new();
        for _ in 0..6 {
            let snap = choreo.tick_ms(200);
            assert!(snap.within_budget);
            assert!(snap.frame_cost_us <= choreo.policy().max_frame_cost_us);
            assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);
            snapshots.push(snap);
        }
        (choreo, snapshots)
    };

    let (first_choreo, first_snaps) = run_sequence();
    let (second_choreo, second_snaps) = run_sequence();
    assert_eq!(first_snaps, second_snaps);
    assert_eq!(first_choreo.telemetry(), second_choreo.telemetry());
    assert_eq!(
        first_choreo.digest_fnv1a64(),
        second_choreo.digest_fnv1a64()
    );
    assert!(first_choreo.current_frame_cost_us() <= first_choreo.policy().max_frame_cost_us);
    assert!(
        first_choreo.current_emitter_cap() <= first_choreo.policy().max_active_particle_emitters
    );

    let report = showcase_card_summon_3d_fx();
    assert_eq!(report.scenarios_executed, 5);
    assert_eq!(report.commander_mode, FxMode::FullCinematic);
    assert_eq!(report.token_swarm_cluster_count, 1);
    assert!(report.storm_40_batched_count >= 36);
    assert!(report.peak_frame_cost_us <= report.max_frame_cost_us);
    assert!(report.peak_active_emitters <= report.max_active_emitters);
    assert!(report.total_audio_cues_fired > 0);
    assert_ne!(report.final_digest_fnv1a64, 0);
    assert!(report.token_swarm_badge.is_ascii());

    assert!(first_choreo.cluster_count() >= 1);
    let clustered_json = serde_json::to_string(&first_choreo).expect("serialize active clusters");
    assert!(clustered_json.is_ascii());
    let mut restored_clustered: SummonChoreographer =
        serde_json::from_str(&clustered_json).expect("deserialize active clusters");
    assert_eq!(
        restored_clustered.cluster_count(),
        first_choreo.cluster_count()
    );
    assert_eq!(restored_clustered.telemetry(), first_choreo.telemetry());
    assert_eq!(
        restored_clustered.digest_fnv1a64(),
        first_choreo.digest_fnv1a64()
    );
    let mut compare_clustered = first_choreo;
    assert_eq!(
        restored_clustered.tick_ms(160),
        compare_clustered.tick_ms(160)
    );
    assert_eq!(
        restored_clustered.digest_fnv1a64(),
        compare_clustered.digest_fnv1a64()
    );

    let snaps_json = serde_json::to_string(&first_snaps).expect("serialize snapshots");
    assert!(snaps_json.is_ascii());

    let mut plain_choreo = SummonChoreographer::with_defaults();
    let plain_cmd = sample_request(
        409,
        "Orbit Sentinel",
        0,
        CardArchetype::Commander,
        HsrPath::Preservation,
        HsrElement::Ice,
    );
    let _ = plain_choreo.submit_summon(&plain_cmd).expect("commander");
    let _ = plain_choreo.tick_ms(240);
    let choreo_json = serde_json::to_string(&plain_choreo).expect("serialize choreo");
    assert!(choreo_json.is_ascii());
    let mut restored: SummonChoreographer =
        serde_json::from_str(&choreo_json).expect("deserialize choreo");
    assert_eq!(restored.digest_fnv1a64(), plain_choreo.digest_fnv1a64());
    assert_eq!(
        restored.tick_ms(160).digest_fnv1a64,
        plain_choreo.tick_ms(160).digest_fnv1a64
    );

    let report_json = serde_json::to_string(&report).expect("serialize report");
    assert!(report_json.is_ascii());
    let restored_report: ShowcaseReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(restored_report, report);
}
