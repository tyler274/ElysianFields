#![forbid(unsafe_code)]
//! Wave G161.3 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Planeswalker loyalty abilities, Chain Veil extra activations, combat damage, and
//!   CR 704.5i zero-loyalty SBAs (CR 306 / CR 606)
//! - Triggered ability ordering, intervening-if at trigger and resolution, and LKI
//!   dies/LTB triggers across 4-player APNAP (CR 603.4 / CR 603.10)
//! - Mana pool emptying, spend-restricted mana, non-emptying/converting pools, London
//!   Mulligan, and extra land drops (CR 106 / CR 103.5 / CR 305.2)
//! - Crew/Saddle Vehicles and Mounts, animated-Equipment detach SBA, and Aura
//!   illegal-target/protection detach SBA (CR 301.5c / CR 301.7 / CR 702.122 /
//!   CR 702.171 / CR 704.5m-n)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::triggers::{InterveningIfCondition, InterveningIfResolution, TurnWatchers};
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry, AttachmentUnattachReason};
use ef_mtg_rules::{
    AbilityId, AttachmentSbaSnapshot, BeginningStep, CardDefId, ChainVeilPlaneswalker, Color,
    CombatStep, CrewCandidate, CrewError, EndingStep, ExtendedManaPool, FormatRules, GameState,
    InterveningIfTriggerSpec, LandDropError, LandDropTracker, LkiPermanentSnapshot,
    LkiTriggerEvent, LkiTriggerKind, LondonMulliganState, LoyaltyActivationContext,
    LoyaltyActivationError, ManaCost, ManaError, ManaPersistence, ManaSpendRestriction, ManaSymbol,
    ManaUnit, MountState, MulliganError, ObjectId, PendingTrigger, PermanentState, Phase, PlayerId,
    RULE_PLANESWALKER_ZERO_LOYALTY, SpellCategory, Stack, TapState, TriggerTiming, TurnOrder,
    VehicleState, ZoneContents, ZoneId, ZoneKind, apply_planeswalker_zero_loyalty_sbas,
    build_lki_trigger, check_single_planeswalker_sba, evaluate_wave_i_attachment_sbas,
    resolve_next_apnap_trigger, resolve_planeswalker_combat_damage, stack_intervening_if_apnap,
};

struct ParityCase {
    id: &'static str,
    category: &'static str,
    run: fn() -> Result<String, String>,
}

struct ParitySummary {
    total: usize,
    passed: usize,
    failed: usize,
    failures: Vec<String>,
    digest: u64,
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    label: &str,
    actual: T,
    expected: T,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "MISMATCH[{label}]: expected={expected:?} actual={actual:?}"
        ))
    }
}

fn expect_true(label: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected true, got false"))
    }
}

fn pw_ctx(
    object_id: ObjectId,
    controller: PlayerId,
    actor: PlayerId,
    active_player: PlayerId,
    phase: Phase,
    stack_empty: bool,
) -> LoyaltyActivationContext {
    LoyaltyActivationContext {
        object_id,
        controller,
        actor,
        active_player,
        phase,
        stack_empty,
    }
}

fn make_perm(object_id: ObjectId, controller: PlayerId, owner: PlayerId) -> PermanentState {
    PermanentState {
        object_id,
        card_def_id: CardDefId(object_id.0.to_string()),
        controller,
        owner,
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 0,
        toughness: 0,
        marked_damage: 0,
        is_creature: false,
    }
}

fn four_player_game() -> Result<(GameState, TurnOrder, [PlayerId; 4]), String> {
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let game = GameState::new_game(FormatRules::Commander, players.to_vec())
        .map_err(|e| format!("new_game: {e}"))?;
    let order = TurnOrder::new(players.to_vec()).map_err(|e| format!("turn_order: {e}"))?;
    Ok((game, order, players))
}

fn cand(
    id: u64,
    power: i32,
    tapped: bool,
    is_creature: bool,
    summoning_sick: bool,
) -> CrewCandidate {
    CrewCandidate {
        object_id: ObjectId(id),
        power,
        tapped,
        is_creature,
        summoning_sick,
    }
}

// ---------------------------------------------------------------------------
// 1. Planeswalker Loyalty, Chain Veil & 0-Loyalty SBA (16 scenarios)
// ---------------------------------------------------------------------------

fn pw_01_starting_loyalty_matches_printed() -> Result<String, String> {
    let pw = ChainVeilPlaneswalker::new(4);
    expect_eq("start", pw.inner.starting_loyalty, 4)?;
    expect_eq("curr", pw.inner.loyalty_counters, 4)?;
    expect_eq("rem", pw.remaining_activations(), 1)?;
    Ok("pw_start_4".to_owned())
}

fn pw_02_plus_ability_increments_and_caps() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(10),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let out = pw
        .activate_with_allowance(ctx, 2)
        .map_err(|e| e.to_string())?;
    expect_eq("prev", out.previous_loyalty, 3)?;
    expect_eq("new", out.new_loyalty, 5)?;
    expect_eq("rem", pw.remaining_activations(), 0)?;
    Ok("pw_plus2_5".to_owned())
}

fn pw_03_second_activation_rejected_without_chain_veil() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(10),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let _ = pw
        .activate_with_allowance(ctx, 1)
        .map_err(|e| e.to_string())?;
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_eq(
        "err",
        err,
        LoyaltyActivationError::AlreadyActivatedThisTurn {
            object_id: ObjectId(10),
        },
    )?;
    Ok("pw_once_cap".to_owned())
}

fn pw_04_chain_veil_allows_second_activation() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    pw.grant_extra_activations(1);
    let ctx = pw_ctx(
        ObjectId(10),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let _ = pw
        .activate_with_allowance(ctx, 1)
        .map_err(|e| e.to_string())?;
    let out2 = pw
        .activate_with_allowance(ctx, -2)
        .map_err(|e| e.to_string())?;
    expect_eq("new", out2.new_loyalty, 2)?;
    expect_eq("rem", pw.remaining_activations(), 0)?;
    Ok("pw_veil_2".to_owned())
}

fn pw_05_chain_veil_third_activation_blocked() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(5);
    pw.grant_extra_activations(1);
    let ctx = pw_ctx(
        ObjectId(11),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PostcombatMain,
        true,
    );
    let _ = pw
        .activate_with_allowance(ctx, 0)
        .map_err(|e| e.to_string())?;
    let _ = pw
        .activate_with_allowance(ctx, -1)
        .map_err(|e| e.to_string())?;
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_eq(
        "err",
        err,
        LoyaltyActivationError::AlreadyActivatedThisTurn {
            object_id: ObjectId(11),
        },
    )?;
    Ok("pw_veil_cap".to_owned())
}

fn pw_06_oath_of_teferi_stacking_grants_three() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(4);
    pw.grant_extra_activations(2);
    expect_eq("rem", pw.remaining_activations(), 3)?;
    let ctx = pw_ctx(
        ObjectId(12),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    for d in [1, 1, -3] {
        let _ = pw
            .activate_with_allowance(ctx, d)
            .map_err(|e| e.to_string())?;
    }
    expect_eq("loyalty", pw.inner.loyalty_counters, 3)?;
    Ok("pw_three_acts".to_owned())
}

fn pw_07_non_controller_rejected() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(13),
        PlayerId(1),
        PlayerId(2),
        PlayerId(2),
        Phase::PrecombatMain,
        true,
    );
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_eq(
        "err",
        err,
        LoyaltyActivationError::NotController {
            object_id: ObjectId(13),
            expected: PlayerId(1),
            actual: PlayerId(2),
        },
    )?;
    Ok("pw_not_ctrl".to_owned())
}

fn pw_08_opponent_turn_rejected_not_sorcery() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(14),
        PlayerId(1),
        PlayerId(1),
        PlayerId(2),
        Phase::PrecombatMain,
        true,
    );
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_true(
        "not_sorcery",
        matches!(err, LoyaltyActivationError::NotSorcerySpeed { .. }),
    )?;
    Ok("pw_opp_turn".to_owned())
}

fn pw_09_combat_phase_rejected() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(15),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::Combat(CombatStep::DeclareAttackers),
        true,
    );
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_true(
        "combat_block",
        matches!(err, LoyaltyActivationError::NotSorcerySpeed { .. }),
    )?;
    Ok("pw_combat_no".to_owned())
}

fn pw_10_non_empty_stack_rejected() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(16),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        false,
    );
    let err = pw.activate_with_allowance(ctx, 1).unwrap_err();
    expect_true(
        "stack_block",
        matches!(err, LoyaltyActivationError::NotSorcerySpeed { .. }),
    )?;
    Ok("pw_stack_no".to_owned())
}

fn pw_11_insufficient_loyalty_preserves_allowance() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(17),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let err = pw.activate_with_allowance(ctx, -4).unwrap_err();
    expect_eq(
        "err",
        err,
        LoyaltyActivationError::InsufficientLoyalty {
            object_id: ObjectId(17),
            required: 4,
            available: 3,
        },
    )?;
    expect_eq("rem", pw.remaining_activations(), 1)?;
    Ok("pw_unafford".to_owned())
}

fn pw_12_exact_minus_to_zero_triggers_sba() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(3);
    let ctx = pw_ctx(
        ObjectId(18),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let out = pw
        .activate_with_allowance(ctx, -3)
        .map_err(|e| e.to_string())?;
    expect_eq("new", out.new_loyalty, 0)?;
    let sba = check_single_planeswalker_sba(ObjectId(18), PlayerId(1), &pw);
    expect_true("sba_some", sba.is_some())?;
    expect_eq(
        "rule",
        sba.map(|s| s.rule),
        Some(RULE_PLANESWALKER_ZERO_LOYALTY),
    )?;
    Ok("pw_minus_sba".to_owned())
}

fn pw_13_combat_damage_reduces_loyalty_survives() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(5);
    let dmg = resolve_planeswalker_combat_damage(&mut pw, ObjectId(19), 3);
    expect_eq("rem", dmg.remaining_loyalty, 2)?;
    expect_true("no_sba", !dmg.triggers_zero_loyalty_sba)?;
    Ok("pw_dmg_2".to_owned())
}

fn pw_14_combat_damage_overkill_saturates_and_sba_moves_to_owner_gy() -> Result<String, String> {
    let (mut game, _, players) = four_player_game()?;
    let id = ObjectId(20);
    // Seed battlefield and owner's graveyard zones (GameState::new_game starts with empty zones).
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    bf.push_top(id);
    let _ = game.zones.insert(bf.id(), bf);
    let gy_p1 = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(players[0]));
    let _ = game.zones.insert(gy_p1.id(), gy_p1);
    let gy_p2 = ZoneContents::new(ZoneId(3), ZoneKind::Graveyard, Some(players[1]));
    let _ = game.zones.insert(gy_p2.id(), gy_p2);
    // Controlled by P2, owned by P1 (CR 704.5i puts into OWNER's graveyard).
    let _ = game
        .permanents
        .insert(id, make_perm(id, players[1], players[0]));
    let mut pw = ChainVeilPlaneswalker::new(4);
    let dmg = resolve_planeswalker_combat_damage(&mut pw, id, 9);
    expect_eq("rem", dmg.remaining_loyalty, 0)?;
    expect_true("sba_flag", dmg.triggers_zero_loyalty_sba)?;
    let sba = check_single_planeswalker_sba(id, players[1], &pw).ok_or("missing sba")?;
    let moved = apply_planeswalker_zero_loyalty_sbas(&mut game, &[sba]);
    expect_eq("moved", moved, vec![id])?;
    expect_true("not_on_bf", !game.permanents.contains_key(&id))?;
    let owner_gy_has = game.zones.values().any(|z| {
        z.kind() == ZoneKind::Graveyard && z.owner() == Some(players[0]) && z.contains(id)
    });
    let ctrl_gy_has = game.zones.values().any(|z| {
        z.kind() == ZoneKind::Graveyard && z.owner() == Some(players[1]) && z.contains(id)
    });
    expect_true("owner_gy", owner_gy_has)?;
    expect_true("ctrl_gy_empty", !ctrl_gy_has)?;
    Ok("pw_kill_gy".to_owned())
}

fn pw_15_zero_damage_does_not_change_loyalty() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(2);
    let dmg = resolve_planeswalker_combat_damage(&mut pw, ObjectId(21), 0);
    expect_eq("rem", dmg.remaining_loyalty, 2)?;
    expect_true("no_sba", !dmg.triggers_zero_loyalty_sba)?;
    Ok("pw_dmg_0".to_owned())
}

fn pw_16_new_turn_resets_activations_and_extra_grants() -> Result<String, String> {
    let mut pw = ChainVeilPlaneswalker::new(4);
    pw.grant_extra_activations(2);
    let ctx = pw_ctx(
        ObjectId(22),
        PlayerId(1),
        PlayerId(1),
        PlayerId(1),
        Phase::PrecombatMain,
        true,
    );
    let _ = pw
        .activate_with_allowance(ctx, 1)
        .map_err(|e| e.to_string())?;
    pw.reset_turn_activations();
    expect_eq("rem", pw.remaining_activations(), 1)?;
    expect_eq("extra", pw.extra_activations_granted, 0)?;
    Ok("pw_reset".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Intervening-If, LKI Dies/LTB & 4-Player APNAP (16 scenarios)
// ---------------------------------------------------------------------------

fn trg_01_apnap_4p_stack_order_lifo() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 500;
    let specs = p
        .iter()
        .enumerate()
        .map(|(i, &controller)| InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(100 + i as u64),
                controller,
                ability_id: AbilityId(1),
                timing: TriggerTiming::UpkeepStart,
                order_hint: 0,
            },
            condition: None,
        })
        .collect();
    let (entries, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("push_count", entries.len(), 4)?;
    // Active player P1 is bottom; P4 resolves first (LIFO).
    let mut order_resolved = Vec::new();
    while let Some(res) = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers) {
        order_resolved.push(res.controller);
    }
    expect_eq("lifo", order_resolved, vec![p[3], p[2], p[1], p[0]])?;
    Ok("apnap_4321".to_owned())
}

fn trg_02_apnap_rotated_active_player_p3() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 510;
    let specs = p
        .iter()
        .enumerate()
        .map(|(i, &controller)| InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(200 + i as u64),
                controller,
                ability_id: AbilityId(2),
                timing: TriggerTiming::EndStepStart,
                order_hint: 0,
            },
            condition: None,
        })
        .collect();
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[2],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    let mut resolved = Vec::new();
    while let Some(res) = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers) {
        resolved.push(res.controller);
    }
    // Push: P3, P4, P1, P2 -> Resolve: P2, P1, P4, P3.
    expect_eq("rot_lifo", resolved, vec![p[1], p[0], p[3], p[2]])?;
    Ok("apnap_2143".to_owned())
}

fn trg_03_apnap_same_player_order_hint() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 520;
    let specs = vec![
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(30),
                controller: p[0],
                ability_id: AbilityId(10),
                timing: TriggerTiming::Dies,
                order_hint: 2,
            },
            condition: None,
        },
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(31),
                controller: p[0],
                ability_id: AbilityId(11),
                timing: TriggerTiming::Dies,
                order_hint: 1,
            },
            condition: None,
        },
    ];
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    let first =
        resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers).ok_or("missing first")?;
    let second =
        resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers).ok_or("missing second")?;
    expect_eq("first_hint2", first.ability_id, AbilityId(10))?;
    expect_eq("second_hint1", second.ability_id, AbilityId(11))?;
    Ok("apnap_hint".to_owned())
}

fn trg_04_eliminated_player_skipped_apnap() -> Result<String, String> {
    let (game, mut order, p) = four_player_game()?;
    order.mark_eliminated(p[2]);
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 530;
    let specs = p
        .iter()
        .enumerate()
        .map(|(i, &controller)| InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(300 + i as u64),
                controller,
                ability_id: AbilityId(3),
                timing: TriggerTiming::UpkeepStart,
                order_hint: 0,
            },
            condition: None,
        })
        .collect();
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    let mut resolved = Vec::new();
    while let Some(res) = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers) {
        resolved.push(res.controller);
    }
    expect_eq("skip_p3", resolved, vec![p[3], p[1], p[0]])?;
    Ok("apnap_skip".to_owned())
}

fn trg_05_intervening_if_morbid_blocks_creation() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 540;
    let specs = vec![InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: ObjectId(40),
            controller: p[0],
            ability_id: AbilityId(20),
            timing: TriggerTiming::EndStepStart,
            order_hint: 0,
        },
        condition: Some(InterveningIfCondition::Morbid),
    }];
    let (entries, _) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("blocked", entries.len(), 0)?;
    Ok("if_morbid_no".to_owned())
}

fn trg_06_intervening_if_morbid_allows_and_resolves() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let mut watchers = TurnWatchers::new();
    watchers.record_creature_died();
    let mut stack = Stack::new();
    let mut next_id = 550;
    let specs = vec![InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: ObjectId(41),
            controller: p[0],
            ability_id: AbilityId(21),
            timing: TriggerTiming::EndStepStart,
            order_hint: 0,
        },
        condition: Some(InterveningIfCondition::Morbid),
    }];
    let (entries, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("created", entries.len(), 1)?;
    let out = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing trigger")?;
    expect_eq("res", out.resolution, InterveningIfResolution::Resolve)?;
    Ok("if_morbid_ok".to_owned())
}

fn trg_07_intervening_if_fizzles_when_life_changes() -> Result<String, String> {
    let (mut game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 560;
    // Triggers while P1 has 40 life (>= 35), then drops to 30 before resolution.
    let specs = vec![InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: ObjectId(42),
            controller: p[0],
            ability_id: AbilityId(22),
            timing: TriggerTiming::UpkeepStart,
            order_hint: 0,
        },
        condition: Some(InterveningIfCondition::PlayerLifeAtLeast {
            player: p[0],
            min_life: 35,
        }),
    }];
    let (entries, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("queued", entries.len(), 1)?;
    if let Some(pl) = game.players.get_mut(&p[0]) {
        pl.life = 30;
    }
    let out = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing trigger")?;
    expect_eq(
        "fizzle",
        out.resolution,
        InterveningIfResolution::FizzledOnResolution,
    )?;
    Ok("if_fizzle_life".to_owned())
}

fn trg_08_intervening_if_fizzles_when_permanent_removed() -> Result<String, String> {
    let (mut game, order, p) = four_player_game()?;
    let perm_id = ObjectId(43);
    let _ = game
        .permanents
        .insert(perm_id, make_perm(perm_id, p[0], p[0]));
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 570;
    let specs = vec![InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: perm_id,
            controller: p[0],
            ability_id: AbilityId(23),
            timing: TriggerTiming::UpkeepStart,
            order_hint: 0,
        },
        condition: Some(InterveningIfCondition::PermanentStillOnBattlefield(perm_id)),
    }];
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    let _ = game.permanents.remove(&perm_id);
    let out = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing trigger")?;
    expect_eq(
        "fizzle",
        out.resolution,
        InterveningIfResolution::FizzledOnResolution,
    )?;
    Ok("if_fizzle_gone".to_owned())
}

fn trg_09_intervening_if_raid_checks_attack_watcher() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let mut watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 580;
    let cond = InterveningIfCondition::Raid { player: p[1] };
    let spec = InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: ObjectId(44),
            controller: p[1],
            ability_id: AbilityId(24),
            timing: TriggerTiming::EndStepStart,
            order_hint: 0,
        },
        condition: Some(cond.clone()),
    };
    let (e0, _) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[1],
        vec![spec.clone()],
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("no_raid", e0.len(), 0)?;
    watchers.record_player_attacked(p[1]);
    let (e1, _) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[1],
        vec![spec],
        &game,
        &watchers,
        &mut next_id,
    );
    expect_eq("raid_ok", e1.len(), 1)?;
    Ok("if_raid".to_owned())
}

fn trg_10_lki_dies_trigger_uses_former_controller() -> Result<String, String> {
    let snap = LkiPermanentSnapshot {
        object_id: ObjectId(60),
        owner: PlayerId(1),
        controller: PlayerId(2),
        power: 5,
        toughness: 4,
        counter_total: 2,
        left_from: ZoneKind::Battlefield,
        entered_zone: ZoneKind::Graveyard,
    };
    let trig = build_lki_trigger(&LkiTriggerEvent {
        snapshot: snap,
        kind: LkiTriggerKind::Dies,
        ability_id: AbilityId(30),
        order_hint: 0,
    })
    .ok_or("expected dies trigger")?;
    expect_eq("ctrl_p2", trig.controller, PlayerId(2))?;
    expect_eq("timing", trig.timing, TriggerTiming::Dies)?;
    Ok("lki_dies_ctrl".to_owned())
}

fn trg_11_lki_dies_rejects_exile_zone() -> Result<String, String> {
    let snap = LkiPermanentSnapshot {
        object_id: ObjectId(61),
        owner: PlayerId(1),
        controller: PlayerId(1),
        power: 2,
        toughness: 2,
        counter_total: 0,
        left_from: ZoneKind::Battlefield,
        entered_zone: ZoneKind::Exile,
    };
    let res = build_lki_trigger(&LkiTriggerEvent {
        snapshot: snap,
        kind: LkiTriggerKind::Dies,
        ability_id: AbilityId(31),
        order_hint: 0,
    });
    expect_true("none_on_exile", res.is_none())?;
    Ok("lki_dies_exile_no".to_owned())
}

fn trg_12_lki_ltb_fires_on_exile_and_bounce() -> Result<String, String> {
    for dest in [ZoneKind::Exile, ZoneKind::Hand, ZoneKind::Library] {
        let snap = LkiPermanentSnapshot {
            object_id: ObjectId(62),
            owner: PlayerId(1),
            controller: PlayerId(3),
            power: 1,
            toughness: 3,
            counter_total: 1,
            left_from: ZoneKind::Battlefield,
            entered_zone: dest,
        };
        let trig = build_lki_trigger(&LkiTriggerEvent {
            snapshot: snap,
            kind: LkiTriggerKind::LeavesBattlefield,
            ability_id: AbilityId(32),
            order_hint: 0,
        })
        .ok_or("expected LTB trigger")?;
        expect_eq("ctrl", trig.controller, PlayerId(3))?;
    }
    Ok("lki_ltb_all".to_owned())
}

fn trg_13_lki_dies_rejects_hand_to_graveyard() -> Result<String, String> {
    let snap = LkiPermanentSnapshot {
        object_id: ObjectId(63),
        owner: PlayerId(1),
        controller: PlayerId(1),
        power: 3,
        toughness: 3,
        counter_total: 0,
        left_from: ZoneKind::Hand,
        entered_zone: ZoneKind::Graveyard,
    };
    let res = build_lki_trigger(&LkiTriggerEvent {
        snapshot: snap,
        kind: LkiTriggerKind::Dies,
        ability_id: AbilityId(33),
        order_hint: 0,
    });
    expect_true("discard_no_dies", res.is_none())?;
    Ok("lki_discard_no".to_owned())
}

fn trg_14_lki_ltb_rejects_battlefield_to_battlefield() -> Result<String, String> {
    let snap = LkiPermanentSnapshot {
        object_id: ObjectId(64),
        owner: PlayerId(1),
        controller: PlayerId(1),
        power: 1,
        toughness: 1,
        counter_total: 0,
        left_from: ZoneKind::Battlefield,
        entered_zone: ZoneKind::Battlefield,
    };
    let res = build_lki_trigger(&LkiTriggerEvent {
        snapshot: snap,
        kind: LkiTriggerKind::LeavesBattlefield,
        ability_id: AbilityId(34),
        order_hint: 0,
    });
    expect_true("same_zone_no", res.is_none())?;
    Ok("lki_same_no".to_owned())
}

fn trg_15_mixed_intervening_if_and_unconditional_apnap() -> Result<String, String> {
    let (mut game, order, p) = four_player_game()?;
    let watchers = TurnWatchers::new();
    let mut stack = Stack::new();
    let mut next_id = 590;
    let specs = vec![
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(70),
                controller: p[0],
                ability_id: AbilityId(40),
                timing: TriggerTiming::UpkeepStart,
                order_hint: 0,
            },
            condition: None,
        },
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(71),
                controller: p[3],
                ability_id: AbilityId(41),
                timing: TriggerTiming::UpkeepStart,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::PlayerLifeAtLeast {
                player: p[3],
                min_life: 30,
            }),
        },
    ];
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    if let Some(pl) = game.players.get_mut(&p[3]) {
        pl.life = 10;
    }
    let first = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing P4 trigger")?;
    let second = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing P1 trigger")?;
    expect_eq(
        "p4_fizzle",
        first.resolution,
        InterveningIfResolution::FizzledOnResolution,
    )?;
    expect_eq(
        "p1_resolve",
        second.resolution,
        InterveningIfResolution::Resolve,
    )?;
    Ok("apnap_mixed_if".to_owned())
}

fn trg_16_apnap_all_condition_conjunction() -> Result<String, String> {
    let (game, order, p) = four_player_game()?;
    let mut watchers = TurnWatchers::new();
    watchers.record_creature_died();
    watchers.record_spell_cast(p[0], false);
    watchers.record_spell_cast(p[0], true);
    let cond = InterveningIfCondition::All(vec![
        InterveningIfCondition::Morbid,
        InterveningIfCondition::MinSpellsCastThisTurn(2),
    ]);
    let mut stack = Stack::new();
    let mut next_id = 600;
    let specs = vec![InterveningIfTriggerSpec {
        pending: PendingTrigger {
            source: ObjectId(72),
            controller: p[0],
            ability_id: AbilityId(42),
            timing: TriggerTiming::EndStepStart,
            order_hint: 0,
        },
        condition: Some(cond),
    }];
    let (_, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p[0],
        specs,
        &game,
        &watchers,
        &mut next_id,
    );
    let out = resolve_next_apnap_trigger(&mut stack, &conds, &game, &watchers)
        .ok_or("missing all cond trigger")?;
    expect_eq("res", out.resolution, InterveningIfResolution::Resolve)?;
    Ok("if_all_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Mana Pool, Restrictions, London Mulligan & Land Drops (16 scenarios)
// ---------------------------------------------------------------------------

fn mana_01_standard_empties_on_step_end() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Red),
        3,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    pool.on_step_end();
    expect_eq("total", pool.total(), 0)?;
    Ok("mana_empty".to_owned())
}

fn mana_02_omnath_persists_green_across_steps() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Green),
        4,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::PersistsAcrossSteps,
    );
    pool.add(
        ManaUnit::Colored(Color::Blue),
        1,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    pool.on_step_end();
    expect_eq("green", pool.amount_of(ManaUnit::Colored(Color::Green)), 4)?;
    expect_eq("blue", pool.amount_of(ManaUnit::Colored(Color::Blue)), 0)?;
    Ok("mana_persist_g".to_owned())
}

fn mana_03_horizon_stone_converts_to_colorless() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Black),
        2,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::ConvertsToColorlessAtStepEnd,
    );
    pool.add(
        ManaUnit::Colored(Color::White),
        1,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::ConvertsToColorlessAtStepEnd,
    );
    pool.on_step_end();
    expect_eq("colorless", pool.amount_of(ManaUnit::Colorless), 3)?;
    expect_eq("black", pool.amount_of(ManaUnit::Colored(Color::Black)), 0)?;
    Ok("mana_conv_c".to_owned())
}

fn mana_04_converted_colorless_persists_subsequent_steps() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Red),
        2,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::ConvertsToColorlessAtStepEnd,
    );
    pool.on_step_end();
    pool.on_step_end();
    expect_eq("colorless", pool.amount_of(ManaUnit::Colorless), 2)?;
    Ok("mana_conv_keep".to_owned())
}

fn mana_05_creature_only_pays_creature_spell() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Green),
        1,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]);
    pool.spend_for_spell(&cost, &[SpellCategory::Creature])
        .map_err(|e| e.to_string())?;
    expect_eq("rem", pool.total(), 0)?;
    Ok("mana_cre_ok".to_owned())
}

fn mana_06_creature_only_rejects_instant_and_preserves_pool() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Blue),
        2,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]);
    let err = pool
        .spend_for_spell(&cost, &[SpellCategory::InstantOrSorcery])
        .unwrap_err();
    expect_true(
        "insufficient",
        matches!(err, ManaError::InsufficientColored { .. }),
    )?;
    expect_eq("preserved", pool.total(), 2)?;
    Ok("mana_cre_reject".to_owned())
}

fn mana_07_artifact_only_prefers_restricted_before_unrestricted() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colorless,
        1,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    pool.add(
        ManaUnit::Colorless,
        1,
        ManaSpendRestriction::ArtifactsOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let cost = ManaCost::new(vec![ManaSymbol::Generic(1)]);
    pool.spend_for_spell(&cost, &[SpellCategory::Artifact])
        .map_err(|e| e.to_string())?;
    // Unrestricted bucket should remain so an instant can still be cast!
    pool.spend_for_spell(&cost, &[SpellCategory::InstantOrSorcery])
        .map_err(|e| e.to_string())?;
    expect_eq("rem", pool.total(), 0)?;
    Ok("mana_art_pref".to_owned())
}

fn mana_08_colorless_spells_only_restriction() -> Result<String, String> {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colorless,
        2,
        ManaSpendRestriction::ColorlessSpellsOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let cost = ManaCost::new(vec![ManaSymbol::Generic(2)]);
    assert_err_colorless_on_cre(&mut pool, &cost)?;
    pool.spend_for_spell(&cost, &[SpellCategory::ColorlessSpell])
        .map_err(|e| e.to_string())?;
    expect_eq("rem", pool.total(), 0)?;
    Ok("mana_c_only".to_owned())
}

fn assert_err_colorless_on_cre(pool: &mut ExtendedManaPool, cost: &ManaCost) -> Result<(), String> {
    let err = pool
        .spend_for_spell(cost, &[SpellCategory::Creature])
        .unwrap_err();
    expect_true(
        "err_generic",
        matches!(err, ManaError::InsufficientGeneric { .. }),
    )
}

fn mana_09_london_mulligan_start_draws_seven() -> Result<String, String> {
    let lib: Vec<ObjectId> = (1..=20).map(ObjectId).collect();
    let m = LondonMulliganState::start(lib);
    expect_eq("hand", m.hand.len(), 7)?;
    expect_eq("lib", m.library.len(), 13)?;
    expect_eq("mulls", m.mulligans_taken, 0)?;
    Ok("mull_7".to_owned())
}

fn mana_10_london_mulligan_redraws_seven_keeps_total() -> Result<String, String> {
    let lib: Vec<ObjectId> = (1..=20).map(ObjectId).collect();
    let mut m = LondonMulliganState::start(lib);
    let count = m.mulligan().map_err(|e| e.to_string())?;
    expect_eq("count", count, 1)?;
    expect_eq("hand", m.hand.len(), 7)?;
    expect_eq("total", m.hand.len() + m.library.len(), 20)?;
    Ok("mull_1_7".to_owned())
}

fn mana_11_london_mulligan_keep_bottoms_exact_n() -> Result<String, String> {
    let lib: Vec<ObjectId> = (1..=20).map(ObjectId).collect();
    let mut m = LondonMulliganState::start(lib);
    let _ = m.mulligan().map_err(|e| e.to_string())?;
    let _ = m.mulligan().map_err(|e| e.to_string())?;
    let b0 = m.hand[0];
    let b1 = m.hand[3];
    m.keep_and_bottom(&[0, 3]).map_err(|e| e.to_string())?;
    expect_true("kept", m.kept)?;
    expect_eq("hand_5", m.hand.len(), 5)?;
    expect_eq("bot0", m.library[0], b0)?;
    expect_eq("bot1", m.library[1], b1)?;
    Ok("mull_2_keep5".to_owned())
}

fn mana_12_london_mulligan_rejects_wrong_bottom_and_duplicate() -> Result<String, String> {
    let lib: Vec<ObjectId> = (1..=15).map(ObjectId).collect();
    let mut m = LondonMulliganState::start(lib);
    let _ = m.mulligan().map_err(|e| e.to_string())?;
    let _ = m.mulligan().map_err(|e| e.to_string())?;
    expect_eq(
        "wrong_cnt",
        m.keep_and_bottom(&[0]).unwrap_err(),
        MulliganError::WrongBottomCount {
            expected: 2,
            actual: 1,
        },
    )?;
    expect_eq(
        "dup_idx",
        m.keep_and_bottom(&[2, 2]).unwrap_err(),
        MulliganError::InvalidHandIndex { index: 2 },
    )?;
    Ok("mull_errs".to_owned())
}

fn mana_13_london_mulligan_rejects_after_keep() -> Result<String, String> {
    let lib: Vec<ObjectId> = (1..=12).map(ObjectId).collect();
    let mut m = LondonMulliganState::start(lib);
    m.keep_and_bottom(&[]).map_err(|e| e.to_string())?;
    expect_eq(
        "already_kept",
        m.mulligan().unwrap_err(),
        MulliganError::AlreadyKept,
    )?;
    Ok("mull_locked".to_owned())
}

fn mana_14_land_drop_default_one_per_turn() -> Result<String, String> {
    let mut drops = LandDropTracker::new();
    expect_eq("rem0", drops.remaining(), 1)?;
    let rem = drops.try_play_land(true, true).map_err(|e| e.to_string())?;
    expect_eq("rem1", rem, 0)?;
    expect_eq(
        "no_more",
        drops.try_play_land(true, true).unwrap_err(),
        LandDropError::NoLandDropsRemaining,
    )?;
    Ok("land_1_cap".to_owned())
}

fn mana_15_extra_land_drops_exploration_and_reset() -> Result<String, String> {
    let mut drops = LandDropTracker::new();
    drops.grant_extra(2);
    expect_eq("rem_start", drops.remaining(), 3)?;
    for expected in [2, 1, 0] {
        let r = drops.try_play_land(true, true).map_err(|e| e.to_string())?;
        expect_eq("rem", r, expected)?;
    }
    drops.reset_for_new_turn();
    expect_eq("reset_rem", drops.remaining(), 1)?;
    Ok("land_extra_3".to_owned())
}

fn mana_16_land_drop_rejects_non_sorcery_speed() -> Result<String, String> {
    let mut drops = LandDropTracker::new();
    expect_eq(
        "opp_turn",
        drops.try_play_land(false, true).unwrap_err(),
        LandDropError::NotSorcerySpeed,
    )?;
    expect_eq(
        "instant_spd",
        drops.try_play_land(true, false).unwrap_err(),
        LandDropError::NotSorcerySpeed,
    )?;
    expect_eq("still_1", drops.remaining(), 1)?;
    Ok("land_timing".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Crew / Saddle, Animated-Equipment & Aura Detach SBAs (16 scenarios)
// ---------------------------------------------------------------------------

fn crw_01_crew_with_exact_power() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(80), 3);
    let tapped = v
        .crew(&[
            cand(1, 2, false, true, false),
            cand(2, 1, false, true, false),
        ])
        .map_err(|e| e.to_string())?;
    expect_true("crewed", v.crewed_this_turn)?;
    expect_eq("tapped", tapped, vec![ObjectId(1), ObjectId(2)])?;
    Ok("crew_exact".to_owned())
}

fn crw_02_crew_allows_summoning_sick_creature() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(81), 3);
    let tapped = v
        .crew(&[cand(3, 3, false, true, true)])
        .map_err(|e| e.to_string())?;
    expect_true("crewed", v.crewed_this_turn)?;
    expect_eq("tapped", tapped, vec![ObjectId(3)])?;
    Ok("crew_sick_ok".to_owned())
}

fn crw_03_crew_clamps_negative_power_to_zero() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(82), 2);
    let err = v
        .crew(&[
            cand(4, 2, false, true, false),
            cand(5, -3, false, true, false),
        ])
        .map_err(|e| e.to_string())?;
    expect_eq("both_tapped", err.len(), 2)?;
    Ok("crew_neg_clamp".to_owned())
}

fn crw_04_crew_rejects_insufficient_power() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(83), 4);
    let err = v.crew(&[cand(6, 3, false, true, false)]).unwrap_err();
    expect_eq(
        "err",
        err,
        CrewError::InsufficientPower {
            required: 4,
            provided: 3,
        },
    )?;
    expect_true("not_crewed", !v.crewed_this_turn)?;
    Ok("crew_short".to_owned())
}

fn crw_05_crew_rejects_tapped_creature() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(84), 2);
    let err = v.crew(&[cand(7, 5, true, true, false)]).unwrap_err();
    expect_eq(
        "err",
        err,
        CrewError::AlreadyTapped {
            object_id: ObjectId(7),
        },
    )?;
    Ok("crew_tapped".to_owned())
}

fn crw_06_crew_rejects_non_creature() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(85), 1);
    let err = v.crew(&[cand(8, 3, false, false, false)]).unwrap_err();
    expect_eq(
        "err",
        err,
        CrewError::NotCreature {
            object_id: ObjectId(8),
        },
    )?;
    Ok("crew_non_cre".to_owned())
}

fn crw_07_crew_rejects_duplicate_creature() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(86), 4);
    let err = v
        .crew(&[
            cand(9, 2, false, true, false),
            cand(9, 2, false, true, false),
        ])
        .unwrap_err();
    expect_eq(
        "err",
        err,
        CrewError::DuplicateCandidate {
            object_id: ObjectId(9),
        },
    )?;
    Ok("crew_dup".to_owned())
}

fn crw_08_vehicle_clears_crewed_at_eot() -> Result<String, String> {
    let mut v = VehicleState::new(ObjectId(87), 1);
    let _ = v
        .crew(&[cand(10, 1, false, true, false)])
        .map_err(|e| e.to_string())?;
    v.clear_end_of_turn();
    expect_true("cleared", !v.crewed_this_turn)?;
    Ok("crew_eot".to_owned())
}

fn crw_09_saddle_succeeds_at_sorcery_speed_with_sick_creature() -> Result<String, String> {
    let mut m = MountState::new(ObjectId(90), 2);
    let tapped = m
        .saddle(&[cand(11, 2, false, true, true)], true, true)
        .map_err(|e| e.to_string())?;
    expect_true("saddled", m.saddled_this_turn)?;
    expect_eq("tapped", tapped, vec![ObjectId(11)])?;
    Ok("saddle_ok".to_owned())
}

fn crw_10_saddle_rejects_instant_speed() -> Result<String, String> {
    let mut m = MountState::new(ObjectId(91), 2);
    let err = m
        .saddle(&[cand(12, 3, false, true, false)], true, false)
        .unwrap_err();
    expect_eq("err", err, CrewError::NotSorcerySpeed)?;
    expect_true("not_saddled", !m.saddled_this_turn)?;
    Ok("saddle_inst_no".to_owned())
}

fn crw_11_saddle_rejects_opponent_turn() -> Result<String, String> {
    let mut m = MountState::new(ObjectId(92), 1);
    let err = m
        .saddle(&[cand(13, 2, false, true, false)], false, true)
        .unwrap_err();
    expect_eq("err", err, CrewError::NotSorcerySpeed)?;
    Ok("saddle_opp_no".to_owned())
}

fn crw_12_saddle_clears_at_eot() -> Result<String, String> {
    let mut m = MountState::new(ObjectId(93), 1);
    let _ = m
        .saddle(&[cand(14, 1, false, true, false)], true, true)
        .map_err(|e| e.to_string())?;
    m.clear_end_of_turn();
    expect_true("cleared", !m.saddled_this_turn)?;
    Ok("saddle_eot".to_owned())
}

fn crw_13_animated_equipment_detaches_without_graveyard() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let equip = ObjectId(200);
    let host = ObjectId(201);
    reg.attach(equip, host, AttachmentKind::Equipment)
        .map_err(|e| e.to_string())?;
    let snap = AttachmentSbaSnapshot {
        present_attachments: BTreeSet::from([equip]),
        valid_hosts: BTreeSet::from([host]),
        creature_hosts: BTreeSet::from([host]),
        animated_equipment: BTreeSet::from([equip]),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
    };
    let out = evaluate_wave_i_attachment_sbas(&mut reg, &snap);
    expect_eq("detached", out.detached_equipment, vec![equip])?;
    expect_true("no_gy", out.auras_to_graveyard.is_empty())?;
    expect_true("unattached", reg.host_of(equip).is_none())?;
    Ok("sba_anim_eq".to_owned())
}

fn crw_14_equipment_host_loses_creature_type_detaches() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let equip = ObjectId(202);
    let host = ObjectId(203);
    reg.attach(equip, host, AttachmentKind::Equipment)
        .map_err(|e| e.to_string())?;
    let snap = AttachmentSbaSnapshot {
        present_attachments: BTreeSet::from([equip]),
        valid_hosts: BTreeSet::from([host]),
        creature_hosts: BTreeSet::new(),
        animated_equipment: BTreeSet::new(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
    };
    let out = evaluate_wave_i_attachment_sbas(&mut reg, &snap);
    expect_eq("detached", out.detached_equipment, vec![equip])?;
    expect_true("no_gy", out.auras_to_graveyard.is_empty())?;
    expect_eq(
        "reason",
        out.unattach_sbas[0].reason,
        AttachmentUnattachReason::HostNotCreature,
    )?;
    Ok("sba_eq_noncre".to_owned())
}

fn crw_15_aura_detaches_to_gy_on_protection() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let aura = ObjectId(204);
    let host = ObjectId(205);
    reg.attach(aura, host, AttachmentKind::Aura)
        .map_err(|e| e.to_string())?;
    let snap = AttachmentSbaSnapshot {
        present_attachments: BTreeSet::from([aura]),
        valid_hosts: BTreeSet::from([host]),
        creature_hosts: BTreeSet::from([host]),
        animated_equipment: BTreeSet::new(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::from([aura]),
    };
    let out = evaluate_wave_i_attachment_sbas(&mut reg, &snap);
    expect_eq("gy", out.auras_to_graveyard, vec![aura])?;
    expect_eq(
        "reason",
        out.unattach_sbas[0].reason,
        AttachmentUnattachReason::HostHasProtection,
    )?;
    Ok("sba_aura_prot".to_owned())
}

fn crw_16_aura_missing_host_goes_to_gy_but_phased_host_does_not() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let aura_gone = ObjectId(206);
    let aura_phased = ObjectId(207);
    let host_phased = ObjectId(208);
    reg.attach(aura_gone, ObjectId(999), AttachmentKind::Aura)
        .map_err(|e| e.to_string())?;
    reg.attach(aura_phased, host_phased, AttachmentKind::Aura)
        .map_err(|e| e.to_string())?;
    let snap = AttachmentSbaSnapshot {
        present_attachments: BTreeSet::from([aura_gone, aura_phased]),
        valid_hosts: BTreeSet::from([host_phased]),
        creature_hosts: BTreeSet::from([host_phased]),
        animated_equipment: BTreeSet::new(),
        phased_out_hosts: BTreeSet::from([host_phased]),
        protected_attachments: BTreeSet::new(),
    };
    let out = evaluate_wave_i_attachment_sbas(&mut reg, &snap);
    expect_eq("only_missing_gy", out.auras_to_graveyard, vec![aura_gone])?;
    expect_eq("both_detached", out.unattach_sbas.len(), 2)?;
    Ok("sba_aura_phase".to_owned())
}

fn parity_suite() -> Vec<ParityCase> {
    vec![
        // 1. Planeswalker Loyalty, Chain Veil & 0-Loyalty SBA (16)
        ParityCase {
            id: "pw-01",
            category: "planeswalker",
            run: pw_01_starting_loyalty_matches_printed,
        },
        ParityCase {
            id: "pw-02",
            category: "planeswalker",
            run: pw_02_plus_ability_increments_and_caps,
        },
        ParityCase {
            id: "pw-03",
            category: "planeswalker",
            run: pw_03_second_activation_rejected_without_chain_veil,
        },
        ParityCase {
            id: "pw-04",
            category: "planeswalker",
            run: pw_04_chain_veil_allows_second_activation,
        },
        ParityCase {
            id: "pw-05",
            category: "planeswalker",
            run: pw_05_chain_veil_third_activation_blocked,
        },
        ParityCase {
            id: "pw-06",
            category: "planeswalker",
            run: pw_06_oath_of_teferi_stacking_grants_three,
        },
        ParityCase {
            id: "pw-07",
            category: "planeswalker",
            run: pw_07_non_controller_rejected,
        },
        ParityCase {
            id: "pw-08",
            category: "planeswalker",
            run: pw_08_opponent_turn_rejected_not_sorcery,
        },
        ParityCase {
            id: "pw-09",
            category: "planeswalker",
            run: pw_09_combat_phase_rejected,
        },
        ParityCase {
            id: "pw-10",
            category: "planeswalker",
            run: pw_10_non_empty_stack_rejected,
        },
        ParityCase {
            id: "pw-11",
            category: "planeswalker",
            run: pw_11_insufficient_loyalty_preserves_allowance,
        },
        ParityCase {
            id: "pw-12",
            category: "planeswalker",
            run: pw_12_exact_minus_to_zero_triggers_sba,
        },
        ParityCase {
            id: "pw-13",
            category: "planeswalker",
            run: pw_13_combat_damage_reduces_loyalty_survives,
        },
        ParityCase {
            id: "pw-14",
            category: "planeswalker",
            run: pw_14_combat_damage_overkill_saturates_and_sba_moves_to_owner_gy,
        },
        ParityCase {
            id: "pw-15",
            category: "planeswalker",
            run: pw_15_zero_damage_does_not_change_loyalty,
        },
        ParityCase {
            id: "pw-16",
            category: "planeswalker",
            run: pw_16_new_turn_resets_activations_and_extra_grants,
        },
        // 2. Intervening-If, LKI Dies/LTB & 4-Player APNAP (16)
        ParityCase {
            id: "trg-01",
            category: "triggers",
            run: trg_01_apnap_4p_stack_order_lifo,
        },
        ParityCase {
            id: "trg-02",
            category: "triggers",
            run: trg_02_apnap_rotated_active_player_p3,
        },
        ParityCase {
            id: "trg-03",
            category: "triggers",
            run: trg_03_apnap_same_player_order_hint,
        },
        ParityCase {
            id: "trg-04",
            category: "triggers",
            run: trg_04_eliminated_player_skipped_apnap,
        },
        ParityCase {
            id: "trg-05",
            category: "triggers",
            run: trg_05_intervening_if_morbid_blocks_creation,
        },
        ParityCase {
            id: "trg-06",
            category: "triggers",
            run: trg_06_intervening_if_morbid_allows_and_resolves,
        },
        ParityCase {
            id: "trg-07",
            category: "triggers",
            run: trg_07_intervening_if_fizzles_when_life_changes,
        },
        ParityCase {
            id: "trg-08",
            category: "triggers",
            run: trg_08_intervening_if_fizzles_when_permanent_removed,
        },
        ParityCase {
            id: "trg-09",
            category: "triggers",
            run: trg_09_intervening_if_raid_checks_attack_watcher,
        },
        ParityCase {
            id: "trg-10",
            category: "triggers",
            run: trg_10_lki_dies_trigger_uses_former_controller,
        },
        ParityCase {
            id: "trg-11",
            category: "triggers",
            run: trg_11_lki_dies_rejects_exile_zone,
        },
        ParityCase {
            id: "trg-12",
            category: "triggers",
            run: trg_12_lki_ltb_fires_on_exile_and_bounce,
        },
        ParityCase {
            id: "trg-13",
            category: "triggers",
            run: trg_13_lki_dies_rejects_hand_to_graveyard,
        },
        ParityCase {
            id: "trg-14",
            category: "triggers",
            run: trg_14_lki_ltb_rejects_battlefield_to_battlefield,
        },
        ParityCase {
            id: "trg-15",
            category: "triggers",
            run: trg_15_mixed_intervening_if_and_unconditional_apnap,
        },
        ParityCase {
            id: "trg-16",
            category: "triggers",
            run: trg_16_apnap_all_condition_conjunction,
        },
        // 3. Mana Pool, Restrictions, London Mulligan & Land Drops (16)
        ParityCase {
            id: "mana-01",
            category: "mana_mulligan",
            run: mana_01_standard_empties_on_step_end,
        },
        ParityCase {
            id: "mana-02",
            category: "mana_mulligan",
            run: mana_02_omnath_persists_green_across_steps,
        },
        ParityCase {
            id: "mana-03",
            category: "mana_mulligan",
            run: mana_03_horizon_stone_converts_to_colorless,
        },
        ParityCase {
            id: "mana-04",
            category: "mana_mulligan",
            run: mana_04_converted_colorless_persists_subsequent_steps,
        },
        ParityCase {
            id: "mana-05",
            category: "mana_mulligan",
            run: mana_05_creature_only_pays_creature_spell,
        },
        ParityCase {
            id: "mana-06",
            category: "mana_mulligan",
            run: mana_06_creature_only_rejects_instant_and_preserves_pool,
        },
        ParityCase {
            id: "mana-07",
            category: "mana_mulligan",
            run: mana_07_artifact_only_prefers_restricted_before_unrestricted,
        },
        ParityCase {
            id: "mana-08",
            category: "mana_mulligan",
            run: mana_08_colorless_spells_only_restriction,
        },
        ParityCase {
            id: "mana-09",
            category: "mana_mulligan",
            run: mana_09_london_mulligan_start_draws_seven,
        },
        ParityCase {
            id: "mana-10",
            category: "mana_mulligan",
            run: mana_10_london_mulligan_redraws_seven_keeps_total,
        },
        ParityCase {
            id: "mana-11",
            category: "mana_mulligan",
            run: mana_11_london_mulligan_keep_bottoms_exact_n,
        },
        ParityCase {
            id: "mana-12",
            category: "mana_mulligan",
            run: mana_12_london_mulligan_rejects_wrong_bottom_and_duplicate,
        },
        ParityCase {
            id: "mana-13",
            category: "mana_mulligan",
            run: mana_13_london_mulligan_rejects_after_keep,
        },
        ParityCase {
            id: "mana-14",
            category: "mana_mulligan",
            run: mana_14_land_drop_default_one_per_turn,
        },
        ParityCase {
            id: "mana-15",
            category: "mana_mulligan",
            run: mana_15_extra_land_drops_exploration_and_reset,
        },
        ParityCase {
            id: "mana-16",
            category: "mana_mulligan",
            run: mana_16_land_drop_rejects_non_sorcery_speed,
        },
        // 4. Crew / Saddle, Animated-Equipment & Aura Detach SBAs (16)
        ParityCase {
            id: "crw-01",
            category: "crew_attach",
            run: crw_01_crew_with_exact_power,
        },
        ParityCase {
            id: "crw-02",
            category: "crew_attach",
            run: crw_02_crew_allows_summoning_sick_creature,
        },
        ParityCase {
            id: "crw-03",
            category: "crew_attach",
            run: crw_03_crew_clamps_negative_power_to_zero,
        },
        ParityCase {
            id: "crw-04",
            category: "crew_attach",
            run: crw_04_crew_rejects_insufficient_power,
        },
        ParityCase {
            id: "crw-05",
            category: "crew_attach",
            run: crw_05_crew_rejects_tapped_creature,
        },
        ParityCase {
            id: "crw-06",
            category: "crew_attach",
            run: crw_06_crew_rejects_non_creature,
        },
        ParityCase {
            id: "crw-07",
            category: "crew_attach",
            run: crw_07_crew_rejects_duplicate_creature,
        },
        ParityCase {
            id: "crw-08",
            category: "crew_attach",
            run: crw_08_vehicle_clears_crewed_at_eot,
        },
        ParityCase {
            id: "crw-09",
            category: "crew_attach",
            run: crw_09_saddle_succeeds_at_sorcery_speed_with_sick_creature,
        },
        ParityCase {
            id: "crw-10",
            category: "crew_attach",
            run: crw_10_saddle_rejects_instant_speed,
        },
        ParityCase {
            id: "crw-11",
            category: "crew_attach",
            run: crw_11_saddle_rejects_opponent_turn,
        },
        ParityCase {
            id: "crw-12",
            category: "crew_attach",
            run: crw_12_saddle_clears_at_eot,
        },
        ParityCase {
            id: "crw-13",
            category: "crew_attach",
            run: crw_13_animated_equipment_detaches_without_graveyard,
        },
        ParityCase {
            id: "crw-14",
            category: "crew_attach",
            run: crw_14_equipment_host_loses_creature_type_detaches,
        },
        ParityCase {
            id: "crw-15",
            category: "crew_attach",
            run: crw_15_aura_detaches_to_gy_on_protection,
        },
        ParityCase {
            id: "crw-16",
            category: "crew_attach",
            run: crw_16_aura_missing_host_goes_to_gy_but_phased_host_does_not,
        },
    ]
}

fn run_suite(cases: &[ParityCase]) -> ParitySummary {
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut transcript = String::new();

    for case in cases {
        match (case.run)() {
            Ok(token) => {
                passed += 1;
                transcript.push_str(case.id);
                transcript.push(':');
                transcript.push_str(case.category);
                transcript.push('=');
                transcript.push_str(&token);
                transcript.push('\n');
            }
            Err(err) => {
                failed += 1;
                failures.push(format!("{} ({}): {}", case.id, case.category, err));
            }
        }
    }

    // Exercise Phase imports explicitly via JSON round-trip check across non-main phases.
    let _ = serde_json::to_string(&[
        Phase::Beginning(BeginningStep::Upkeep),
        Phase::Ending(EndingStep::End),
    ])
    .expect("phase json");

    ParitySummary {
        total: cases.len(),
        passed,
        failed,
        failures,
        digest: fnv1a_64_str(&transcript),
    }
}

#[test]
fn g161_mechanics_i_parity_64_scenarios_deterministic() {
    let cases = parity_suite();
    assert_eq!(cases.len(), 64, "expected 64 scenarios");
    let run1 = run_suite(&cases);
    let run2 = run_suite(&cases);
    println!(
        "G161_3_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
    assert_eq!(run1.failed, 0, "failures: {:?}", run1.failures);
    assert_eq!(run1.passed, 64);
    assert_eq!(run1.digest, run2.digest, "non-deterministic digest");
}

#[test]
fn g161_mechanics_i_json_roundtrip_and_negative_diagnostics() {
    let mut pool = ExtendedManaPool::new();
    pool.add(
        ManaUnit::Colored(Color::Green),
        2,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::PersistsAcrossSteps,
    );
    let json = serde_json::to_string(&pool).expect("serialize extended mana pool");
    let decoded: ExtendedManaPool = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, pool);

    let err = expect_eq("neg_diag", 1u32, 2u32).unwrap_err();
    assert!(err.contains("MISMATCH[neg_diag]"));
}
