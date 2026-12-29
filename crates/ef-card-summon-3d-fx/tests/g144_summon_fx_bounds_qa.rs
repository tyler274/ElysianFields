#![forbid(unsafe_code)]

//! G144 QA suite verifying storm batch caps, unclustered token caps, and
//! deterministic budget enforcement in `ef-card-summon-3d-fx`.

use ef_card_summon_3d_fx::choreographer::MAX_STORM_BATCH_COUNT;
use ef_card_summon_3d_fx::{
    CardArchetype, ClarityThrottlePolicy, HsrElement, HsrPath, PowerToughness, SummonChoreographer,
    SummonRequest, Vec3Mm,
};

fn sample_request(card_id: u64, name: &str, archetype: CardArchetype) -> SummonRequest {
    SummonRequest {
        card_id,
        card_name: name.to_owned(),
        owner_seat: 0,
        archetype,
        path: HsrPath::Erudition,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(0, 0, 1_000),
        target_mm: Vec3Mm::new(0, 0, 0),
        stats: Some(PowerToughness::new(1, 1)),
        loyalty_or_counters: None,
        keywords: Vec::new(),
        voice_cue_id: None,
        ost_stinger_id: None,
    }
}

#[test]
fn storm_spell_clamps_to_max_batch_count_and_respects_budgets() {
    let req = sample_request(9001, "Quantum Cascade", CardArchetype::Instant);
    let mut a = SummonChoreographer::with_defaults();
    let mut b = SummonChoreographer::with_defaults();

    let out_a = a
        .submit_storm_spell(&req, u32::MAX)
        .expect("storm spell should clamp safely");
    let out_b = b
        .submit_storm_spell(&req, MAX_STORM_BATCH_COUNT)
        .expect("max storm spell should succeed");

    assert_eq!(out_a.len(), MAX_STORM_BATCH_COUNT as usize);
    assert_eq!(out_a.len(), out_b.len());
    assert_eq!(a.digest_fnv1a64(), b.digest_fnv1a64());

    let snap = a.tick_ms(16);
    assert!(snap.within_budget);
    assert!(snap.frame_cost_us <= a.policy().max_frame_cost_us);
    assert!(snap.active_emitters <= a.policy().max_active_particle_emitters);
}

#[test]
fn unclustered_token_batch_caps_active_timelines_deterministically() {
    let policy = ClarityThrottlePolicy {
        cluster_identical_tokens: false,
        ..ClarityThrottlePolicy::default()
    };
    let mut choreo = SummonChoreographer::new(policy).expect("valid policy");
    let req = sample_request(9002, "Drone Token", CardArchetype::TokenCreature);

    let outcome = choreo
        .submit_token_batch(&req, 5_000)
        .expect("unclustered token batch should stay bounded");
    assert!(!outcome.clustered_into_existing);
    assert!(choreo.active_count() <= usize::from(choreo.policy().max_concurrent_timelines));
    assert!(choreo.tick_ms(32).within_budget);
}
