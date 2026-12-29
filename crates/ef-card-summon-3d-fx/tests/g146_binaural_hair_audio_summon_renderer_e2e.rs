#![forbid(unsafe_code)]

use ef_card_summon_3d_fx::choreographer::{MAX_STORM_BATCH_COUNT, showcase_card_summon_3d_fx};
use ef_card_summon_3d_fx::{
    CardArchetype, FxMode, HsrElement, HsrPath, PowerToughness, SummonChoreographer, SummonRequest,
    Vec3Mm, clamp_flash_envelope_pure, reserve_emitters_bounded_pure,
};

#[test]
fn summon_choreographer_caps_extreme_batches_and_ticks() {
    let req = SummonRequest {
        card_id: 42_001,
        card_name: "Astral Surge".to_owned(),
        owner_seat: 0,
        archetype: CardArchetype::Instant,
        path: HsrPath::Erudition,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(0, 0, 1_000),
        target_mm: Vec3Mm::new(0, 0, 0),
        stats: Some(PowerToughness::new(2, 2)),
        loyalty_or_counters: None,
        keywords: Vec::new(),
        voice_cue_id: None,
        ost_stinger_id: None,
    };

    let mut choreo = SummonChoreographer::with_defaults();
    let storm = choreo
        .submit_storm_spell(&req, u32::MAX)
        .expect("extreme storm count must clamp cleanly");
    assert_eq!(storm.len(), MAX_STORM_BATCH_COUNT as usize);

    let snap = choreo.tick_ms(u32::MAX);
    assert!(snap.within_budget);
    assert!(snap.frame_cost_us <= choreo.policy().max_frame_cost_us);
    assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);

    let reserved = reserve_emitters_bounded_pure(u16::MAX, u16::MAX, u16::MAX);
    assert!(reserved.active_after <= reserved.cap);
    assert_eq!(reserved.granted + reserved.rejected, u16::MAX);

    let std_flash = clamp_flash_envelope_pure(u16::MAX, u16::MAX, false);
    let red_flash = clamp_flash_envelope_pure(u16::MAX, u16::MAX, true);
    assert!(red_flash.intensity_permille <= std_flash.intensity_permille);
    assert!(red_flash.pulse_rate_hz <= std_flash.pulse_rate_hz);
}

#[test]
fn showcase_is_deterministic_and_stays_within_budgets() {
    let r1 = showcase_card_summon_3d_fx();
    let r2 = showcase_card_summon_3d_fx();
    assert_eq!(r1, r2);
    assert_eq!(r1.commander_mode, FxMode::FullCinematic);
    assert!(r1.peak_frame_cost_us <= r1.max_frame_cost_us);
    assert!(r1.peak_active_emitters <= r1.max_active_emitters);
}
