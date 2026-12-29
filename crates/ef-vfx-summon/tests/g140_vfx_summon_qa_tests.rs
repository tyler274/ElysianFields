#![forbid(unsafe_code)]
//! Integration QA tests for `ef-vfx-summon`.

use ef_hsr_sets::{ElementalType, PathIdentity};
use ef_vfx_summon::{
    AudioCrossfadeCommand, BETRAYAL_STINGER_CUE_ID, BPS_SCALE, BossPhaseAudioDirector,
    DEFAULT_MISCHIEF_TRACK_ID, DEFAULT_STINGER_CROSSFADE_MS, MAX_SINGLE_BURST_PARTICLES,
    ParticleBudgetError, ParticleBudgetPool, ShaderAssetCatalog, SummonPhase, SummonSequence,
    VfxQualityTier, allocate_particles_pure, element_palette, path_palette, retire_particles_pure,
    summon_phase_particle_weight_bps,
};

#[test]
fn summon_timeline_monotonicity_invalid_duration_and_skip_safety() {
    // Non-positive and non-finite durations fall back safely to 1.0s.
    for bad_dur in [0.0_f32, -2.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let seq = SummonSequence::new("seq-bad", "Test", PathIdentity::Destruction, None, bad_dur);
        assert_eq!(seq.duration_secs, 1.0);
        assert_eq!(seq.current_phase(), SummonPhase::CardZoom);
    }

    // Monotonic phase and hologram_progress across full timeline.
    let mut seq = SummonSequence::new(
        "seq-main",
        "Hologram Rise",
        PathIdentity::Harmony,
        Some(ElementalType::Imaginary),
        2.0,
    );
    let mut prev_phase = SummonPhase::CardZoom;
    let mut prev_progress = 0.0_f32;
    for step in 0..=100 {
        let t = (step as f32 / 100.0) * seq.duration_secs;
        let pose = seq.sample_at(t);
        assert!(pose.phase >= prev_phase);
        assert!(pose.hologram_progress.is_finite());
        assert!((0.0..=1.0).contains(&pose.hologram_progress));
        assert!(pose.hologram_progress >= prev_progress);
        assert!(pose.position.iter().all(|v| v.is_finite()));
        assert!(pose.look_at.iter().all(|v| v.is_finite()));
        assert!(pose.fov_deg.is_finite() && pose.fov_deg > 0.0);
        prev_phase = pose.phase;
        prev_progress = pose.hologram_progress;
    }
    assert_eq!(prev_phase, SummonPhase::Completed);
    assert_eq!(prev_progress, 1.0);

    // Negative / NaN / Inf dt values are ignored (no rewind or corruption).
    let _ = seq.advance(0.5);
    let before = seq.elapsed_secs;
    for bad_dt in [-1.0_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let _ = seq.advance(bad_dt);
        assert_eq!(seq.elapsed_secs, before);
    }

    // Instant skip (clamping dt >= duration) lands cleanly at Completed with progress 1.0.
    let skipped = seq.advance(f32::MAX);
    assert_eq!(skipped, SummonPhase::Completed);
    assert!(seq.is_completed());
    assert_eq!(seq.elapsed_secs, seq.duration_secs);
    let end_pose = seq.current_pose();
    assert_eq!(end_pose.phase, SummonPhase::Completed);
    assert_eq!(end_pose.hologram_progress, 1.0);
}

#[test]
fn particle_budget_clamping_conservation_and_phase_weights() {
    // Pure allocator/retirer conservation across extreme integer boundaries.
    for (active, cap, requested, retired) in [
        (0_u32, 0_u32, u32::MAX, u32::MAX),
        (u32::MAX, 100, u32::MAX, u32::MAX),
        (50, 100, 75, 200),
        (100, 100, 1, 0),
        (0, 500, 0, 10),
    ] {
        let (new_active, granted, dropped) = allocate_particles_pure(active, cap, requested);
        assert!(new_active <= cap);
        assert_eq!(granted.checked_add(dropped), Some(requested));
        assert_eq!(new_active, active.min(cap) + granted);

        let (post_active, actually_retired) = retire_particles_pure(new_active, cap, retired);
        assert!(post_active <= cap);
        assert_eq!(post_active.checked_add(actually_retired), Some(new_active));
    }

    // Phase density weights remain bounded in 0..=BPS_SCALE.
    for phase in [
        SummonPhase::CardZoom,
        SummonPhase::CircleIgnite,
        SummonPhase::HologramRise,
        SummonPhase::BossRoar,
        SummonPhase::TabletopReturn,
        SummonPhase::Completed,
    ] {
        let w = summon_phase_particle_weight_bps(phase);
        assert!(w <= BPS_SCALE);
    }
    assert_eq!(
        summon_phase_particle_weight_bps(SummonPhase::BossRoar),
        BPS_SCALE
    );
    assert_eq!(
        summon_phase_particle_weight_bps(SummonPhase::HologramRise),
        BPS_SCALE
    );
    assert_eq!(summon_phase_particle_weight_bps(SummonPhase::Completed), 0);

    // Custom cap above tier ceiling clamps to tier.particle_cap().
    let pool = ParticleBudgetPool::with_custom_cap(VfxQualityTier::Low, u32::MAX)
        .expect("custom cap clamps cleanly");
    assert_eq!(pool.cap(), VfxQualityTier::Low.particle_cap());
    assert!(pool.is_conserved());
    assert!(VfxQualityTier::Ultra.burst_cap() <= MAX_SINGLE_BURST_PARTICLES);

    // Error messages are pure ASCII.
    for err in [
        ParticleBudgetError::ZeroBudgetCap,
        ParticleBudgetError::ZeroBurstRequest,
        ParticleBudgetError::BudgetExhausted {
            active: 256,
            cap: 256,
        },
    ] {
        assert!(err.to_string().is_ascii());
    }

    // Embedded WGSL catalog validates and all Path/Element HDR palettes are safe.
    assert!(ShaderAssetCatalog::embedded().validate_catalog().is_ok());
    for path in [
        PathIdentity::Destruction,
        PathIdentity::Preservation,
        PathIdentity::Hunt,
        PathIdentity::Abundance,
        PathIdentity::Nihility,
        PathIdentity::Elation,
        PathIdentity::Harmony,
        PathIdentity::Erudition,
        PathIdentity::Remembrance,
        PathIdentity::Propagation,
    ] {
        assert!(path_palette(path).is_hdr_safe());
    }
    for elem in [
        ElementalType::Physical,
        ElementalType::Fire,
        ElementalType::Ice,
        ElementalType::Lightning,
        ElementalType::Wind,
        ElementalType::Quantum,
        ElementalType::Imaginary,
    ] {
        assert!(element_palette(elem).is_hdr_safe());
    }
}

#[test]
fn deterministic_sequence_audio_and_json_roundtrip() {
    let run_seq = || {
        let mut s = SummonSequence::new(
            "det-1",
            "Deterministic Summon",
            PathIdentity::Preservation,
            Some(ElementalType::Ice),
            3.0,
        );
        let _ = s.advance(1.25);
        (
            s.current_pose(),
            serde_json::to_string(&s).expect("seq json"),
        )
    };
    let (pose_a, json_a) = run_seq();
    let (pose_b, json_b) = run_seq();
    assert_eq!(pose_a, pose_b);
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    let seq_rt: SummonSequence = serde_json::from_str(&json_a).expect("seq roundtrip");
    assert_eq!(seq_rt.current_pose(), pose_a);

    // ParticleBudgetPool JSON round-trip stays pure ASCII and conserved.
    let mut pool = ParticleBudgetPool::new(VfxQualityTier::Medium);
    let _ = pool
        .request_burst(120, 4_000, SummonPhase::HologramRise)
        .expect("burst");
    let pool_json = serde_json::to_string(&pool).expect("pool json");
    assert!(pool_json.is_ascii());
    let pool_rt: ParticleBudgetPool = serde_json::from_str(&pool_json).expect("pool roundtrip");
    assert_eq!(pool_rt, pool);
    assert!(pool_rt.is_conserved());

    // Betrayal stinger falls back to DEFAULT_MISCHIEF_TRACK_ID when silent and preserves active track.
    let mut silent_dir = BossPhaseAudioDirector::new();
    let cmd_fallback = silent_dir.trigger_betrayal_stinger();
    assert_eq!(cmd_fallback.from_track, None);
    assert_eq!(cmd_fallback.to_track, DEFAULT_MISCHIEF_TRACK_ID);
    assert_eq!(cmd_fallback.crossfade_ms, DEFAULT_STINGER_CROSSFADE_MS);
    assert_eq!(
        cmd_fallback.stinger_cue_id.as_deref(),
        Some(BETRAYAL_STINGER_CUE_ID)
    );

    let mut active_dir = BossPhaseAudioDirector::with_initial_track("battle-theme-01");
    let cmd_keep = active_dir.trigger_betrayal_stinger();
    assert_eq!(cmd_keep.from_track.as_deref(), Some("battle-theme-01"));
    assert_eq!(cmd_keep.to_track, "battle-theme-01");
    let cmd_json = serde_json::to_string(&cmd_keep).expect("cmd json");
    assert!(cmd_json.is_ascii());
    let cmd_rt: AudioCrossfadeCommand = serde_json::from_str(&cmd_json).expect("cmd roundtrip");
    assert_eq!(cmd_rt, cmd_keep);
}
