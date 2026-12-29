#![forbid(unsafe_code)]

//! Targeted audit regression tests for coordinate overflow safety in timeline
//! builders, bounded storm/token batch execution, and `.expect()` elimination.

use ef_card_summon_3d_fx::choreographer::MAX_STORM_BATCH_COUNT;
use ef_card_summon_3d_fx::{
    CardArchetype, ClarityThrottlePolicy, CombatFxKind, CombatFxRequest, FxMode, HsrElement,
    HsrPath, SummonChoreographer, SummonRequest, Vec3Mm, build_combat_fx_timeline,
    build_summon_timeline,
};

fn base_summon_request(archetype: CardArchetype, target_mm: Vec3Mm) -> SummonRequest {
    SummonRequest {
        card_id: 9001,
        card_name: "Audit Unit".to_owned(),
        owner_seat: 0,
        archetype,
        path: HsrPath::Preservation,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(0, 0, 0),
        target_mm,
        stats: None,
        loyalty_or_counters: None,
        keywords: Vec::new(),
        voice_cue_id: None,
        ost_stinger_id: None,
    }
}

#[test]
fn build_combat_fx_timeline_handles_extreme_i32_coordinates_without_overflow() {
    let req = CombatFxRequest {
        kind: CombatFxKind::AttackerLunge {
            attacker_id: 42,
            defender_seat: 1,
        },
        label: "Extreme Midpoint".to_owned(),
        owner_seat: 0,
        path: HsrPath::Destruction,
        element: HsrElement::Fire,
        origin_mm: Vec3Mm::new(i32::MAX, i32::MAX, i32::MIN),
        target_mm: Vec3Mm::new(i32::MAX, i32::MAX, i32::MIN),
    };

    let tl = build_combat_fx_timeline(1, &req, FxMode::FullCinematic).expect("no overflow");
    assert_eq!(tl.hologram_track.len(), 3);
    assert_eq!(tl.hologram_track[1].position_mm.x, i32::MAX);
    assert_eq!(tl.hologram_track[1].position_mm.y, i32::MAX);
    assert_eq!(tl.hologram_track[1].position_mm.z, i32::MIN);
}

#[test]
fn build_summon_timeline_saturates_extreme_target_y_coordinates() {
    let req = base_summon_request(
        CardArchetype::Commander,
        Vec3Mm::new(100, i32::MAX - 10, -100),
    );
    let tl = build_summon_timeline(2, &req, FxMode::FullCinematic, 1).expect("no overflow");
    assert_eq!(tl.hologram_track[1].position_mm.y, i32::MAX);
    assert_eq!(tl.hologram_track[2].position_mm.y, i32::MAX);
}

#[test]
fn submit_storm_spell_caps_extreme_batch_count() {
    let mut choreo = SummonChoreographer::with_defaults();
    let req = base_summon_request(CardArchetype::Instant, Vec3Mm::new(0, 0, 0));
    let outcomes = choreo
        .submit_storm_spell(&req, u32::MAX)
        .expect("capped without OOM");
    assert_eq!(outcomes.len(), MAX_STORM_BATCH_COUNT as usize);
    assert_eq!(choreo.telemetry().peak_storm_count, MAX_STORM_BATCH_COUNT);
    assert!(choreo.current_frame_cost_us() <= choreo.policy().max_frame_cost_us);
    assert!(choreo.current_emitter_cap() <= choreo.policy().max_active_particle_emitters);
}

#[test]
fn unclustered_token_batch_caps_iterations_without_panic() {
    let policy = ClarityThrottlePolicy {
        cluster_identical_tokens: false,
        ..ClarityThrottlePolicy::default()
    };
    let mut choreo = SummonChoreographer::new(policy).expect("valid policy");
    let req = base_summon_request(CardArchetype::TokenCreature, Vec3Mm::new(0, 0, 0));
    let outcome = choreo
        .submit_token_batch(&req, 10_000)
        .expect("bounded unclustered batch");
    assert!(!outcome.clustered_into_existing);
    assert_eq!(choreo.telemetry().total_tokens_submitted, 10_000);
    assert!(choreo.active_count() <= usize::from(choreo.policy().max_concurrent_timelines));
    assert!(choreo.current_frame_cost_us() <= choreo.policy().max_frame_cost_us);
}
