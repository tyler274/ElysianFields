//! G140 QA verification suite for `ef-divergent-universe-equations`.
//!
//! Covers equation activation thresholds (`2/1`, `4/2`, `6/3`), dormant/active/
//! expanded transitions (including same-path and overflow cases), synergy
//! stacking and blessing caps, extraction scaling/retention isolation,
//! `DivergentRunState` error/floor invariants, and deterministic digests.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_divergent_universe_equations::{
    AscensionLevel, BASE_BPS, Blessing, BlessingId, BlessingRarity, Curio, CurioPolarity,
    DivergentEquation, DivergentError, DivergentRunState, DivergentUniverseShowcase,
    EquationActivation, EquationBonus, EquationTier, EquationTierThreshold,
    ExtractionCarryoverLedger, ExtractionOutcomeKind, HARD_PATH_BLESSING_CAP,
    MAX_HAZARD_MULTIPLIER_BPS, MAX_REWARD_MULTIPLIER_BPS, MAX_SCALING_ASCENSION, PathId,
    ResonanceStage, SpoilerTier, add_blessing_clamped_pure, clamp_blessing_count_pure,
    compute_equation_synergy_bps_pure, compute_extraction_scaling, compute_path_counts,
    effective_blessing_cap_pure, evaluate_equation, evaluate_equation_bounds,
    highest_equation_tier_pure, is_equation_active_pure, run_divergent_universe_showcase,
    run_divergent_universe_showcase_json, settle_extraction_outcome,
};

#[test]
fn qa_equation_activation_thresholds_and_dormant_active_expanded_transitions() {
    // EquationBonus enforces expanded_bps >= base_bps.
    let clamped_bonus = EquationBonus::new(2_000, 1_000);
    assert_eq!(clamped_bonus.base_bps, 2_000);
    assert_eq!(clamped_bonus.expanded_bps, 2_000);

    // Exhaustive single-axis and dual-axis expansion transitions across all 3 tiers.
    for (tier, p_req, s_req) in [
        (EquationTier::Tier1, 2_u32, 1_u32),
        (EquationTier::Tier2, 4_u32, 2_u32),
        (EquationTier::Tier3, 6_u32, 3_u32),
    ] {
        let eq = DivergentEquation::from_tier(
            "qa-tier",
            "QA Tier Check",
            tier,
            PathId::Erudition,
            PathId::Harmony,
            EquationBonus::new(1_000, 2_000),
            "threshold check",
        );

        let mut counts = BTreeMap::new();
        counts.insert(PathId::Erudition, p_req - 1);
        counts.insert(PathId::Harmony, s_req);
        assert!(matches!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Dormant { .. }
        ));

        counts.insert(PathId::Erudition, p_req);
        counts.insert(PathId::Harmony, s_req - 1);
        assert!(matches!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Dormant { .. }
        ));

        counts.insert(PathId::Harmony, s_req);
        assert_eq!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Active { bonus_bps: 1_000 }
        );

        // One-axis surplus must remain Active until BOTH axes exceed expansion margin.
        counts.insert(PathId::Erudition, p_req + 5);
        counts.insert(PathId::Harmony, s_req);
        assert_eq!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Active { bonus_bps: 1_000 }
        );

        counts.insert(PathId::Erudition, p_req);
        counts.insert(PathId::Harmony, s_req + 5);
        assert_eq!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Active { bonus_bps: 1_000 }
        );

        // Both axes at +1 expand with 0 extra stacks.
        counts.insert(PathId::Erudition, p_req + 1);
        counts.insert(PathId::Harmony, s_req + 1);
        assert_eq!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Expanded {
                bonus_bps: 2_000,
                extra_stacks: 0,
            }
        );

        // Asymmetric surplus yields min(primary_extra, secondary_extra).
        counts.insert(PathId::Erudition, p_req + 4);
        counts.insert(PathId::Harmony, s_req + 2);
        assert_eq!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Expanded {
                bonus_bps: 2_000,
                extra_stacks: 1,
            }
        );

        // u32::MAX counts never overflow.
        counts.insert(PathId::Erudition, u32::MAX);
        counts.insert(PathId::Harmony, u32::MAX);
        assert!(matches!(
            evaluate_equation(&eq, &counts),
            EquationActivation::Expanded {
                bonus_bps: 2_000,
                ..
            }
        ));
    }

    // Same-path equations for Tier2 (total 6/8) and Tier3 (total 9/11).
    for (tier, req_total, exp_total) in [
        (EquationTier::Tier2, 6_u32, 8_u32),
        (EquationTier::Tier3, 9_u32, 11_u32),
    ] {
        let same_eq = DivergentEquation::from_tier(
            "qa-same",
            "QA Same Path",
            tier,
            PathId::Trailblaze,
            PathId::Trailblaze,
            EquationBonus::new(1_200, 2_400),
            "mono check",
        );
        let mut c = BTreeMap::new();
        c.insert(PathId::Trailblaze, req_total - 1);
        assert!(!evaluate_equation(&same_eq, &c).is_active());

        c.insert(PathId::Trailblaze, req_total);
        assert_eq!(
            evaluate_equation(&same_eq, &c),
            EquationActivation::Active { bonus_bps: 1_200 }
        );

        c.insert(PathId::Trailblaze, exp_total - 1);
        assert_eq!(
            evaluate_equation(&same_eq, &c),
            EquationActivation::Active { bonus_bps: 1_200 }
        );

        c.insert(PathId::Trailblaze, exp_total);
        assert_eq!(
            evaluate_equation(&same_eq, &c),
            EquationActivation::Expanded {
                bonus_bps: 2_400,
                extra_stacks: 0,
            }
        );

        c.insert(PathId::Trailblaze, u32::MAX);
        assert!(matches!(
            evaluate_equation(&same_eq, &c),
            EquationActivation::Expanded {
                bonus_bps: 2_400,
                ..
            }
        ));
    }

    // Pure threshold edge cases: zero primary_required fails closed.
    assert!(!is_equation_active_pure(
        u8::MAX,
        u8::MAX,
        EquationTierThreshold {
            primary_required: 0,
            secondary_required: 0,
        },
    ));
    assert_eq!(highest_equation_tier_pure(6, 2), 2);
    assert_eq!(highest_equation_tier_pure(6, 1), 1);
    assert_eq!(highest_equation_tier_pure(6, 0), 0);
}

#[test]
fn qa_synergy_stacking_caps_and_blessing_overflow_clamping() {
    assert_eq!(effective_blessing_cap_pure(0), 0);
    assert_eq!(
        effective_blessing_cap_pure(HARD_PATH_BLESSING_CAP),
        HARD_PATH_BLESSING_CAP
    );
    assert_eq!(
        effective_blessing_cap_pure(HARD_PATH_BLESSING_CAP + 1),
        HARD_PATH_BLESSING_CAP
    );
    assert_eq!(effective_blessing_cap_pure(u8::MAX), HARD_PATH_BLESSING_CAP);

    assert_eq!(clamp_blessing_count_pure(10, 0), 0);
    assert_eq!(add_blessing_clamped_pure(5, 5, 0), (0, 0));
    assert_eq!(
        add_blessing_clamped_pure(250, 250, u8::MAX),
        (HARD_PATH_BLESSING_CAP, 0)
    );
    assert_eq!(add_blessing_clamped_pure(4, 200, 10), (10, 6));

    // Synergy multiplier respects cap=0, caps per-axis bonus at 16, and stays in bounds.
    assert_eq!(compute_equation_synergy_bps_pure(32, 32, 0), BASE_BPS);
    let m16 = compute_equation_synergy_bps_pure(16, 16, HARD_PATH_BLESSING_CAP);
    let m32 = compute_equation_synergy_bps_pure(32, 32, HARD_PATH_BLESSING_CAP);
    assert_eq!(m16, m32);
    assert!((BASE_BPS..=MAX_REWARD_MULTIPLIER_BPS).contains(&m16));

    // compute_path_counts ignores zero curio bonuses and saturates cleanly at u32::MAX.
    let blessing = Blessing::new(
        "qa-sat",
        "Saturated",
        PathId::Preservation,
        BlessingRarity::OneStar,
        "sat",
    );
    let bonuses = BTreeMap::from([(PathId::Preservation, u32::MAX), (PathId::Elation, 0)]);
    let counts = compute_path_counts(&[blessing], &bonuses);
    assert_eq!(counts.get(&PathId::Preservation), Some(&u32::MAX));
    assert!(!counts.contains_key(&PathId::Elation));

    // ResonanceStage boundaries are strictly monotonic.
    assert_eq!(ResonanceStage::from_weight(0), ResonanceStage::Unawakened);
    assert_eq!(ResonanceStage::from_weight(2), ResonanceStage::Unawakened);
    assert_eq!(ResonanceStage::from_weight(3), ResonanceStage::Awakened);
    assert_eq!(ResonanceStage::from_weight(5), ResonanceStage::Awakened);
    assert_eq!(ResonanceStage::from_weight(6), ResonanceStage::Formed);
    assert_eq!(ResonanceStage::from_weight(8), ResonanceStage::Formed);
    assert_eq!(ResonanceStage::from_weight(9), ResonanceStage::Overdrive);
    assert_eq!(
        ResonanceStage::from_weight(u32::MAX),
        ResonanceStage::Overdrive
    );
    assert!(ResonanceStage::Unawakened.bonus_bps() < ResonanceStage::Awakened.bonus_bps());
    assert!(ResonanceStage::Awakened.bonus_bps() < ResonanceStage::Formed.bonus_bps());
    assert!(ResonanceStage::Formed.bonus_bps() < ResonanceStage::Overdrive.bonus_bps());
}

#[test]
fn qa_extraction_scaling_caps_and_permanent_design_retention() {
    let min_scale = compute_extraction_scaling(0, 0, 0, 1_000);
    assert_eq!(min_scale.reward_multiplier_bps, BASE_BPS);
    assert_eq!(min_scale.hazard_multiplier_bps, BASE_BPS);
    assert_eq!(min_scale.scaled_reward_shards, 1_000);

    let at_caps = compute_extraction_scaling(MAX_SCALING_ASCENSION, 12, 20, 1_000);
    let over_caps = compute_extraction_scaling(u8::MAX, u16::MAX, u16::MAX, 1_000);
    assert_eq!(at_caps, over_caps);
    assert_eq!(at_caps.reward_multiplier_bps, MAX_REWARD_MULTIPLIER_BPS);
    assert_eq!(at_caps.hazard_multiplier_bps, MAX_HAZARD_MULTIPLIER_BPS);

    let overflow_shards = compute_extraction_scaling(u8::MAX, u16::MAX, u16::MAX, u64::MAX);
    assert_eq!(overflow_shards.scaled_reward_shards, u64::MAX);

    // Learned design mask ignores slots >= 64 and is strictly monotonic/idempotent.
    let ledger = ExtractionCarryoverLedger::new(2)
        .with_learned_design(0)
        .with_learned_design(0)
        .with_learned_design(63)
        .with_learned_design(64)
        .with_learned_design(255);
    assert_eq!(ledger.learned_design_count(), 2);

    let pending = ExtractionCarryoverLedger {
        banked_materials: 100,
        banked_gem_shards: 50,
        pending_raid_materials: 40,
        ..ledger
    };

    let extracted = settle_extraction_outcome(pending, ExtractionOutcomeKind::Extracted, 25);
    assert_eq!(extracted.starter_decks_count, 2);
    assert_eq!(extracted.learned_design_mask, ledger.learned_design_mask);
    assert_eq!(extracted.banked_materials, 140);
    assert_eq!(extracted.banked_gem_shards, 75);
    assert_eq!(extracted.pending_raid_materials, 0);
    assert_eq!(extracted.forfeited_raid_materials, 0);
    assert_eq!(extracted.extracted_runs, 1);
    assert_eq!(extracted.failed_runs, 0);

    for loss in [
        ExtractionOutcomeKind::Failed,
        ExtractionOutcomeKind::Betrayed,
    ] {
        let after = settle_extraction_outcome(pending, loss, 999);
        assert_eq!(after.starter_decks_count, 2);
        assert_eq!(after.learned_design_mask, ledger.learned_design_mask);
        assert_eq!(after.banked_materials, 100);
        assert_eq!(after.banked_gem_shards, 50);
        assert_eq!(after.pending_raid_materials, 0);
        assert_eq!(after.forfeited_raid_materials, 40);
        assert_eq!(after.extracted_runs, 0);
        assert_eq!(after.failed_runs, 1);
    }

    // Saturation safety at u64::MAX counters.
    let sat_in = ExtractionCarryoverLedger {
        starter_decks_count: u32::MAX,
        learned_design_mask: u64::MAX,
        banked_materials: u64::MAX,
        banked_gem_shards: u64::MAX,
        pending_raid_materials: u64::MAX,
        forfeited_raid_materials: u64::MAX,
        extracted_runs: u32::MAX,
        failed_runs: u32::MAX,
    };
    let sat_ext = settle_extraction_outcome(sat_in, ExtractionOutcomeKind::Extracted, u64::MAX);
    assert_eq!(sat_ext.banked_materials, u64::MAX);
    assert_eq!(sat_ext.banked_gem_shards, u64::MAX);
    assert_eq!(sat_ext.extracted_runs, u32::MAX);
}

#[test]
fn qa_deterministic_digests_and_run_state_clamping() {
    // Equation bounds digest determinism and sensitivity.
    let b1 = evaluate_equation_bounds(4, 2, 16);
    let b2 = evaluate_equation_bounds(4, 2, 16);
    let b_diff = evaluate_equation_bounds(4, 2, 3);
    assert_eq!(b1, b2);
    assert_ne!(b1.digest, 0);
    assert_ne!(b1.digest, b_diff.digest);

    // Extraction ledger hex digest format, determinism, and mutation sensitivity.
    let l1 = ExtractionCarryoverLedger::new(1).with_learned_design(3);
    let l2 = ExtractionCarryoverLedger::new(1).with_learned_design(3);
    let l3 = l1.with_learned_design(4);
    let d1 = l1.digest_hex();
    assert_eq!(d1.len(), 16);
    assert!(d1.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(d1, l2.digest_hex());
    assert_ne!(d1, l3.digest_hex());

    // DivergentRunState error handling and extreme negative curio clamping.
    let eq = DivergentEquation::from_tier(
        "qa-dup-eq",
        "QA Dup Eq",
        EquationTier::Tier1,
        PathId::Hunt,
        PathId::Destruction,
        EquationBonus::new(800, 1_400),
        "dup",
    );
    let mut state = DivergentRunState::new(
        99,
        AscensionLevel::ZERO,
        SpoilerTier::EarlyBook,
        vec![eq.clone()],
    );
    assert!(matches!(
        state.acquire_equation(eq),
        Err(DivergentError::DuplicateEquation(_))
    ));
    assert!(matches!(
        state.enhance_blessing(&BlessingId::new("missing")),
        Err(DivergentError::UnknownBlessing(_))
    ));
    assert!(matches!(
        state.remove_blessing(&BlessingId::new("missing")),
        Err(DivergentError::UnknownBlessing(_))
    ));

    let brutal_curse = Curio::new(
        "qa-brutal-curse",
        "Brutal Curse",
        CurioPolarity::Negative {
            damage_penalty_bps: i32::MIN,
            enemy_hp_bonus_bps: u32::MAX,
            max_hp_delta: i32::MIN,
        },
        "extreme negative clamp check",
    );
    state.acquire_curio(brutal_curse).expect("acquire curse");
    assert_eq!(state.effective_max_hp(), 1);
    assert_eq!(state.hp, 1);
    assert_eq!(state.effective_modifiers().net_player_damage_bps, 1_000);

    // Showcase determinism and JSON round-trip.
    let s1 = run_divergent_universe_showcase();
    let s2 = run_divergent_universe_showcase();
    assert_eq!(s1, s2);
    assert!(s1.replay_parity_verified);
    assert_eq!(s1.primary_digest_hex, s1.replay_digest_hex);

    let json = run_divergent_universe_showcase_json().expect("showcase json");
    let decoded: DivergentUniverseShowcase = serde_json::from_str(&json).expect("decode json");
    assert_eq!(decoded, s1);
}
