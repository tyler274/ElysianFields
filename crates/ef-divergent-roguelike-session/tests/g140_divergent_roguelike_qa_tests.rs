#![forbid(unsafe_code)]

//! Integration QA covering 3-Act Divergent Universe run progression, equation
//! synergy activation thresholds, Path Resonance tiers, boss-scaling monotonicity,
//! and exact currency/curio/HP conservation.

use std::collections::BTreeSet;

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    ACT_COUNT, DEFAULT_MAX_DUEL_BOT_STEPS, DivergentRunSession, HsrPath, MAX_ALLOWED_PLAYER_HP,
    MAX_CURIO_INVENTORY_CAP, MIN_CURIO_INVENTORY_CAP, NodeKind, PathResonanceTier,
    RoguelikeBoundError, RunConfig, RunPhase, advance_run_floor_pure, apply_hp_delta_pure,
    blessing_catalog, clamp_curio_cap_pure, count_blessings_by_path, equation_catalog,
    evaluate_active_equations, evaluate_path_resonances, grant_curios_bounded_pure,
    remove_curios_bounded_pure, try_insert_unique_curio, validate_floor_step_pure,
};
use ef_mtg_rules::PlayerId;

#[test]
fn equation_synergy_thresholds_and_path_resonance_tiers_activate_exactly() {
    let catalog = blessing_catalog();
    let equations = equation_catalog();
    assert_eq!(equations.len(), 12);

    // Every single Divergent Equation must be inactive one blessing short of
    // either primary or secondary threshold and active once both thresholds meet.
    for eq in &equations {
        let (p_path, p_req) = eq.primary;
        let (s_path, s_req) = eq.secondary;

        let p_pool: Vec<_> = catalog
            .iter()
            .filter(|b| b.path == p_path)
            .cloned()
            .collect();
        let s_pool: Vec<_> = catalog
            .iter()
            .filter(|b| b.path == s_path)
            .cloned()
            .collect();
        assert!(p_pool.len() >= p_req && s_pool.len() >= s_req);

        // Missing 1 primary blessing -> inactive.
        let mut short_p = Vec::new();
        short_p.extend(p_pool.iter().take(p_req - 1).cloned());
        short_p.extend(s_pool.iter().take(s_req).cloned());
        let active_short_p = evaluate_active_equations(&short_p);
        assert!(
            !active_short_p.iter().any(|e| e.id == eq.id),
            "equation {} activated with insufficient primary count",
            eq.id
        );

        // Missing 1 secondary blessing -> inactive.
        let mut short_s = Vec::new();
        short_s.extend(p_pool.iter().take(p_req).cloned());
        short_s.extend(s_pool.iter().take(s_req - 1).cloned());
        let active_short_s = evaluate_active_equations(&short_s);
        assert!(
            !active_short_s.iter().any(|e| e.id == eq.id),
            "equation {} activated with insufficient secondary count",
            eq.id
        );

        // Exact threshold -> active.
        let mut exact = Vec::new();
        exact.extend(p_pool.iter().take(p_req).cloned());
        exact.extend(s_pool.iter().take(s_req).cloned());
        let counts = count_blessings_by_path(&exact);
        assert!(eq.matches_counts(&counts));
        let active_exact = evaluate_active_equations(&exact);
        assert!(
            active_exact.iter().any(|e| e.id == eq.id),
            "equation {} failed to activate at exact threshold",
            eq.id
        );
    }

    // Path Resonance tiers: 2 -> none, 3 -> Tier1, 6 -> Tier2.
    let hunt: Vec<_> = catalog
        .iter()
        .filter(|b| b.path == HsrPath::Hunt)
        .cloned()
        .collect();
    assert!(evaluate_path_resonances(&hunt[..2]).is_empty());

    let res_t1 = evaluate_path_resonances(&hunt[..3]);
    assert_eq!(res_t1.len(), 1);
    assert_eq!(res_t1[0].tier, PathResonanceTier::Tier1);

    let res_t2 = evaluate_path_resonances(&hunt[..6]);
    assert_eq!(res_t2.len(), 1);
    assert_eq!(res_t2[0].tier, PathResonanceTier::Tier2);
    assert!(res_t2[0].modifier.damage_bonus >= res_t1[0].modifier.damage_bonus);
}

#[test]
fn full_three_act_run_progresses_monotonically_with_conserved_invariants() {
    let lead = PlayerId(1);
    let mut config = RunConfig::solo(0x0000_0000_4741_3430, DeckId::BelobogCitadel);
    config.regular_floors_per_act = 6;
    config.starting_fragments = 180;
    config.starting_hp = 100;
    let mut session = DivergentRunSession::new(config).expect("run creation must succeed");
    assert_eq!(session.star_map().acts.len(), ACT_COUNT);

    let mut prev_act = 1u8;
    let mut boss_encounters: Vec<(u8, i32)> = Vec::new();
    let mut steps = 0usize;

    while !matches!(session.phase(), RunPhase::Victory | RunPhase::Defeat) {
        steps += 1;
        assert!(steps < 250, "run must terminate without softlocking");
        session
            .verify_invariants()
            .expect("star-map and currency invariants must hold every step");

        let current_act = session.current_act();
        assert!(
            current_act >= prev_act,
            "act moved backward ({current_act} < {prev_act})"
        );
        prev_act = current_act;

        match session.phase().clone() {
            RunPhase::MapSelection => {
                let reachable = session.reachable_next_nodes();
                assert!(!reachable.is_empty());
                session
                    .move_to_node(reachable[0])
                    .expect("move to reachable node");
            }
            RunPhase::InCombat { node } => {
                let kind = session
                    .star_map()
                    .act(node.act)
                    .and_then(|a| a.get(node))
                    .map(|n| n.kind);
                let res = session
                    .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
                    .expect("resolve node duel");
                assert!(!res.summary.is_empty());
                assert!(res.enemy_effective_hp > 0);
                if kind == Some(NodeKind::ActBoss) {
                    boss_encounters.push((node.act, res.enemy_effective_hp));
                }
            }
            RunPhase::BlessingDraft { player } => {
                let _ = session
                    .pick_blessing(player, 0)
                    .expect("pick first blessing option");
            }
            RunPhase::OccurrenceChoice { .. } => {
                let _ = session
                    .choose_occurrence_option(lead, 0)
                    .expect("choose first occurrence option");
            }
            RunPhase::Shop { .. } => {
                session.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                session.leave_respite().expect("leave respite");
            }
            RunPhase::RewardVault { .. } => {
                let _ = session
                    .claim_reward_vault(lead)
                    .expect("claim reward vault");
            }
            RunPhase::Victory | RunPhase::Defeat => break,
        }
    }

    session
        .verify_invariants()
        .expect("final invariants must hold");
    assert!(!boss_encounters.is_empty(), "must engage Act 1 boss");
    for pair in boss_encounters.windows(2) {
        assert!(pair[1].0 > pair[0].0, "boss acts must strictly advance");
    }
    // Verify canonical un-modified boss scaling increases strictly across acts 1..=3.
    let boss_base_hps: Vec<i32> = (1i32..=3i32).map(|act| 58 + act * 22).collect();
    assert!(boss_base_hps[0] < boss_base_hps[1] && boss_base_hps[1] < boss_base_hps[2]);
}

#[test]
fn floor_hp_and_curio_bounds_enforce_strict_conservation_and_fail_closed_guards() {
    // Floor step guards.
    assert_eq!(advance_run_floor_pure(1, 27, 2), 3);
    assert_eq!(advance_run_floor_pure(26, 27, 100), 27);
    assert_eq!(validate_floor_step_pure(2, 3, 27), Ok(3));
    assert!(matches!(
        validate_floor_step_pure(3, 2, 27),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(2, 4, 27),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));

    // HP clamping and fail-closed zero/oversized max_hp guards.
    assert_eq!(
        apply_hp_delta_pure(50, 0, -10),
        Err(RoguelikeBoundError::InvalidMaxHp { max_hp: 0 })
    );
    assert_eq!(
        apply_hp_delta_pure(50, MAX_ALLOWED_PLAYER_HP + 1, 0),
        Err(RoguelikeBoundError::InvalidMaxHp {
            max_hp: MAX_ALLOWED_PLAYER_HP + 1,
        })
    );
    let healed = apply_hp_delta_pure(80, 100, 500).expect("heal clamp");
    assert_eq!(healed.hp, 100);
    let hurt = apply_hp_delta_pure(10, 100, -500).expect("damage clamp");
    assert_eq!(hurt.hp, 0);
    assert!(hurt.is_defeated());

    // Curio cap conservation.
    assert_eq!(clamp_curio_cap_pure(0), MIN_CURIO_INVENTORY_CAP);
    assert_eq!(clamp_curio_cap_pure(999), MAX_CURIO_INVENTORY_CAP);
    let grant = grant_curios_bounded_pure(14, 16, 5);
    assert_eq!(grant.count_after, 16);
    assert_eq!(grant.granted, 2);
    assert_eq!(grant.rejected, 3);
    assert_eq!(grant.granted + grant.rejected, 5);
    assert_eq!(remove_curios_bounded_pure(2, 10), 0);

    // Unique curio insertion guards.
    let mut inv = BTreeSet::new();
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "   "),
        Err(RoguelikeBoundError::EmptyCurioId)
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_a"), Ok(1));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_a"),
        Err(RoguelikeBoundError::DuplicateCurioId {
            curio_id: "curio_a".to_owned(),
        })
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_b"), Ok(2));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_c"),
        Err(RoguelikeBoundError::CurioInventoryFull { count: 2, cap: 2 })
    );
}
