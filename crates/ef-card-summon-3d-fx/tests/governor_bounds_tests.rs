//! Cross-mode governor bound, deterministic replay, and ASCII-safe HUD label tests.

use ef_card_summon_3d_fx::{
    CardArchetype, ClarityThrottlePolicy, CombatFxKind, CombatFxRequest, FxMode, HsrElement,
    HsrPath, PowerToughness, SummonChoreographer, SummonRequest, Vec3Mm,
    showcase_card_summon_3d_fx,
};

fn summon_req(id: u64, name: &str, archetype: CardArchetype, owner_seat: u8) -> SummonRequest {
    SummonRequest {
        card_id: id,
        card_name: name.to_owned(),
        owner_seat,
        archetype,
        path: match id % 4 {
            0 => HsrPath::Preservation,
            1 => HsrPath::Hunt,
            2 => HsrPath::Erudition,
            _ => HsrPath::Destruction,
        },
        element: match id % 4 {
            0 => HsrElement::Fire,
            1 => HsrElement::Lightning,
            2 => HsrElement::Quantum,
            _ => HsrElement::Imaginary,
        },
        origin_mm: Vec3Mm::new(0, 0, 1200),
        target_mm: Vec3Mm::new(0, 0, 0),
        stats: Some(PowerToughness::new(3, 4)),
        loyalty_or_counters: None,
        keywords: vec!["Vigilance".to_owned()],
        voice_cue_id: Some(format!("vo.test.{id}")),
        ost_stinger_id: Some("ost.test.cue".to_owned()),
    }
}

#[test]
fn concurrent_summons_1_to_64_stay_within_governor_bounds_and_replay_deterministically() {
    let policy = ClarityThrottlePolicy::default();
    let max_timelines = usize::from(policy.max_concurrent_timelines);
    let max_cost = policy.max_frame_cost_us;
    let max_emitters = policy.max_active_particle_emitters;

    let run_sweep = |count: u64| {
        let mut choreo = SummonChoreographer::new(policy.clone()).expect("valid policy");
        choreo.begin_turn(1);
        for i in 1..=count {
            let archetype = if i % 7 == 0 {
                CardArchetype::Commander
            } else if i % 5 == 0 {
                CardArchetype::TokenCreature
            } else {
                CardArchetype::Creature
            };
            let name = if archetype.is_token() {
                "Silvermane Drone".to_owned()
            } else {
                format!("Astral Unit {i}")
            };
            let req = summon_req(i, &name, archetype, (i % 4) as u8);
            let outcome = choreo.submit_summon(&req).expect("summon accepted");
            assert!(
                choreo.active_count() <= max_timelines,
                "active_count {} exceeded {max_timelines} at concurrent count {count} step {i}",
                choreo.active_count()
            );
            assert!(
                choreo.current_frame_cost_us() <= max_cost,
                "frame_cost_us {} exceeded {max_cost} at concurrent count {count} step {i}",
                choreo.current_frame_cost_us()
            );
            assert!(
                choreo.current_emitter_cap() <= max_emitters,
                "emitter_cap {} exceeded {max_emitters} at concurrent count {count} step {i}",
                choreo.current_emitter_cap()
            );
            if let Some(badge) = &outcome.cluster_badge {
                assert!(badge.is_ascii(), "non-ASCII badge: {badge:?}");
            }
        }

        let snap = choreo.tick_ms(16);
        assert!(
            snap.within_budget,
            "snapshot out of budget at count={count}: cost={} emitters={}",
            snap.frame_cost_us, snap.active_emitters
        );
        assert!(snap.frame_cost_us <= max_cost);
        assert!(snap.active_emitters <= max_emitters);
        assert!(snap.active_timelines.len() <= max_timelines);

        // Nameplate text emitted on every active timeline must be strictly ASCII.
        for tl in choreo.active_timelines() {
            assert!(
                tl.nameplate.card_name.is_ascii(),
                "non-ASCII nameplate card_name: {:?}",
                tl.nameplate.card_name
            );
            assert!(
                tl.nameplate.stack_badge.is_ascii(),
                "non-ASCII nameplate badge: {:?}",
                tl.nameplate.stack_badge
            );
            for kw in &tl.nameplate.keywords {
                assert!(kw.is_ascii(), "non-ASCII nameplate keyword: {kw:?}");
            }
        }
        (choreo.digest_fnv1a64(), snap.digest_fnv1a64)
    };

    for concurrent in 1u64..=64 {
        let a = run_sweep(concurrent);
        let b = run_sweep(concurrent);
        assert_eq!(a, b, "nondeterministic digest at count={concurrent}");
    }
}

#[test]
fn showcase_and_combat_fx_labels_are_ascii_safe() {
    let report = showcase_card_summon_3d_fx();
    assert_eq!(report.commander_mode, FxMode::FullCinematic);
    assert!(report.token_swarm_badge.is_ascii());
    assert!(report.peak_frame_cost_us <= report.max_frame_cost_us);
    assert!(report.peak_active_emitters <= report.max_active_emitters);

    let json = serde_json::to_string(&report).expect("showcase JSON serializes");
    assert!(json.is_ascii(), "non-ASCII showcase JSON: {json:?}");

    let mut choreo = SummonChoreographer::with_defaults();
    let combat = CombatFxRequest {
        kind: CombatFxKind::CounterspellShatter {
            countered_card_id: 99,
        },
        label: "Spell Shatter".to_owned(),
        owner_seat: 0,
        path: HsrPath::Erudition,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(0, 500, 0),
        target_mm: Vec3Mm::new(0, 0, 0),
    };
    let _ = choreo.submit_combat_event(&combat).expect("combat fx");
    let snap = choreo.tick_ms(16);
    assert!(snap.within_budget);
    for tl in choreo.active_timelines() {
        assert!(tl.nameplate.card_name.is_ascii());
        assert!(tl.nameplate.stack_badge.is_ascii());
        for kw in &tl.nameplate.keywords {
            assert!(kw.is_ascii());
        }
    }
}
