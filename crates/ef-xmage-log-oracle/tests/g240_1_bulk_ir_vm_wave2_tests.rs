//! Wave G240.1 integration tests verifying all new G229.1 + G237.1 synthesizer
//! IR variants wired into `synth_ir_bridge` (CR 613 static effects, new
//! `AtomicEffect` arms, `TriggerEvent` coverage, and `CostAtom` zero-cost checks).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::{
    CardDefId, CounterKind, FormatRules, GameState, KeywordAbility, ObjectId, PermanentState,
    PlayerId, TapState, ZoneContents, ZoneId, ZoneKind,
};
use ef_oracle_ability_synthesizer::{
    AtomicEffect, CostAtom, EffectAmount, PredefinedTokenKind, StaticRestrictionKind, TriggerEvent,
};
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, apply_static_effects_ir, execute_atomic_effect,
    extract_ir_triggers_by_event, has_only_zero_cost_atoms, static_cost_mods_ir,
    static_restrictions_ir, trigger_event_supported,
};

struct TestBoard {
    state: GameState,
    obj_names: BTreeMap<ObjectId, String>,
    obj_owners: BTreeMap<ObjectId, PlayerId>,
    obj_keywords: BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords>,
    obj_is_token: BTreeSet<ObjectId>,
    next_oid: u64,
}

impl TestBoard {
    fn new(players: &[PlayerId], next_oid: u64) -> Self {
        let mut state =
            GameState::new_game(FormatRules::Standard, players.to_vec()).expect("init game");
        for &p in players {
            for (kind, code) in [
                (ZoneKind::Library, 1u64),
                (ZoneKind::Hand, 2),
                (ZoneKind::Battlefield, 3),
                (ZoneKind::Graveyard, 4),
            ] {
                let zid = ZoneId(((u64::from(p.0) + 1) << 8) | code);
                let _ = state
                    .zones
                    .insert(zid, ZoneContents::new(zid, kind, Some(p)));
            }
        }
        let exile = ZoneId(5);
        let _ = state
            .zones
            .insert(exile, ZoneContents::new(exile, ZoneKind::Exile, None));
        Self {
            state,
            obj_names: BTreeMap::new(),
            obj_owners: BTreeMap::new(),
            obj_keywords: BTreeMap::new(),
            obj_keyword_names: BTreeMap::new(),
            obj_ext_keywords: BTreeMap::new(),
            obj_is_token: BTreeSet::new(),
            next_oid,
        }
    }

    fn insert_perm(&mut self, oid: ObjectId, name: &str, ctrl: PlayerId, stats: (i32, i32)) {
        let bf = ZoneId(((u64::from(ctrl.0) + 1) << 8) | 3);
        self.state
            .zones
            .entry(bf)
            .or_insert_with(|| ZoneContents::new(bf, ZoneKind::Battlefield, Some(ctrl)))
            .push_top(oid);
        let _ = self.state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(name),
                controller: ctrl,
                owner: ctrl,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: stats.0,
                toughness: stats.1,
                marked_damage: 0,
                is_creature: true,
            },
        );
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, ctrl);
    }

    fn as_ctx(&mut self) -> SynthExecCtx<'_> {
        SynthExecCtx {
            state: &mut self.state,
            next_oid: &mut self.next_oid,
            obj_names: &mut self.obj_names,
            obj_owners: &mut self.obj_owners,
            obj_keywords: &mut self.obj_keywords,
            obj_keyword_names: &mut self.obj_keyword_names,
            obj_ext_keywords: &mut self.obj_ext_keywords,
            obj_is_token: &mut self.obj_is_token,
            eot_pt_deltas: None,
        }
    }
}

#[test]
fn g240_new_atomic_effects_execute_with_cr_fidelity() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 100);
    board.insert_perm(ObjectId(1), "Alpha", p1, (2, 3));
    board.insert_perm(ObjectId(2), "Beta", p2, (4, 1));
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(1)) {
        let _ = p.counters.insert(CounterKind::PlusOnePlusOne, 2);
    }
    if let Some(ps) = board.state.players.get_mut(&p2) {
        ps.poison_counters = 1;
    }

    let params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(1)),
        target_perm: Some(ObjectId(2)),
        target_player: None,
        target_card: None,
    };
    let mut ctx = board.as_ctx();

    // Proliferate increments controller permanent counters and opponent poison.
    assert!(execute_atomic_effect(
        &AtomicEffect::Proliferate,
        &params,
        &mut ctx
    ));
    assert_eq!(
        ctx.state.permanents[&ObjectId(1)].counters[&CounterKind::PlusOnePlusOne],
        3
    );
    assert_eq!(ctx.state.players[&p2].poison_counters, 2);

    // RemoveCounters decrements cleanly.
    let rem = AtomicEffect::RemoveCounters {
        count: EffectAmount::Fixed(2),
        counter_type: "+1/+1".to_owned(),
        target: "this creature".to_owned(),
    };
    assert!(execute_atomic_effect(&rem, &params, &mut ctx));
    assert_eq!(
        ctx.state.permanents[&ObjectId(1)].counters[&CounterKind::PlusOnePlusOne],
        1
    );

    // Fight deals simultaneous non-combat damage equal to effective power.
    let fight = AtomicEffect::Fight {
        subject: "this creature".to_owned(),
        target: "target creature".to_owned(),
    };
    assert!(execute_atomic_effect(&fight, &params, &mut ctx));
    assert_eq!(ctx.state.permanents[&ObjectId(1)].marked_damage, 4);
    assert_eq!(ctx.state.permanents[&ObjectId(2)].marked_damage, 3);

    // Investigate + CreatePredefinedToken create non-creature artifact tokens.
    let inv = AtomicEffect::Investigate {
        count: EffectAmount::Fixed(1),
    };
    assert!(execute_atomic_effect(&inv, &params, &mut ctx));
    let treasure = AtomicEffect::CreatePredefinedToken {
        count: EffectAmount::Fixed(2),
        kind: PredefinedTokenKind::Treasure,
    };
    assert!(execute_atomic_effect(&treasure, &params, &mut ctx));
    assert_eq!(ctx.obj_is_token.len(), 3);

    // SetBasePt fails closed without an EOT rollback buffer (CR 514.2 / CR 611.2).
    let set_pt = AtomicEffect::SetBasePt {
        target: "this creature".to_owned(),
        power: 5,
        toughness: 6,
    };
    assert!(!execute_atomic_effect(&set_pt, &params, &mut ctx));
    assert_eq!(ctx.state.permanents[&ObjectId(1)].power, 2);
    assert_eq!(ctx.state.permanents[&ObjectId(1)].toughness, 3);

    // With an EOT rollback buffer, SetBasePt updates stats and records exact deltas.
    let mut eot_deltas = Vec::new();
    let mut ctx_eot = SynthExecCtx {
        state: &mut board.state,
        next_oid: &mut board.next_oid,
        obj_names: &mut board.obj_names,
        obj_owners: &mut board.obj_owners,
        obj_keywords: &mut board.obj_keywords,
        obj_keyword_names: &mut board.obj_keyword_names,
        obj_ext_keywords: &mut board.obj_ext_keywords,
        obj_is_token: &mut board.obj_is_token,
        eot_pt_deltas: Some(&mut eot_deltas),
    };
    assert!(execute_atomic_effect(&set_pt, &params, &mut ctx_eot));
    assert_eq!(ctx_eot.state.permanents[&ObjectId(1)].power, 5);
    assert_eq!(ctx_eot.state.permanents[&ObjectId(1)].toughness, 6);
    assert_eq!(
        ctx_eot.eot_pt_deltas.as_deref().map(Vec::as_slice),
        Some(&[(ObjectId(1), 3, 3)][..])
    );

    // Permanent GainControl transfers controller & battlefield zone; EOT fails closed.
    let gain_eot = AtomicEffect::GainControl {
        target: "target creature".to_owned(),
        until_end_of_turn: true,
    };
    assert!(!execute_atomic_effect(&gain_eot, &params, &mut ctx_eot));
    let gain_perm = AtomicEffect::GainControl {
        target: "target creature".to_owned(),
        until_end_of_turn: false,
    };
    assert!(execute_atomic_effect(&gain_perm, &params, &mut ctx_eot));
    assert_eq!(ctx_eot.state.permanents[&ObjectId(2)].controller, p1);

    // Populate clones a creature token owned by controller.
    board.insert_perm(ObjectId(50), "Saproling", p1, (1, 1));
    let _ = board.obj_is_token.insert(ObjectId(50));
    let mut ctx2 = board.as_ctx();
    let before = ctx2.state.permanents.len();
    assert!(execute_atomic_effect(
        &AtomicEffect::Populate,
        &params,
        &mut ctx2
    ));
    assert_eq!(ctx2.state.permanents.len(), before + 1);
}

#[test]
fn g240_move_zone_and_flicker_variants_work() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 200);
    board.insert_perm(ObjectId(10), "Blinker", p1, (2, 2));
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(10)) {
        p.tapped_state = TapState::Tapped;
        p.marked_damage = 1;
    }

    let params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(10)),
        target_perm: Some(ObjectId(10)),
        target_player: None,
        target_card: None,
    };
    let mut ctx = board.as_ctx();

    // Immediate flicker resets; delayed flicker fails closed.
    assert!(!execute_atomic_effect(
        &AtomicEffect::FlickerExileReturn {
            target: "this creature".to_owned(),
            delayed_end_step: true,
        },
        &params,
        &mut ctx
    ));
    assert!(execute_atomic_effect(
        &AtomicEffect::FlickerExileReturn {
            target: "this creature".to_owned(),
            delayed_end_step: false,
        },
        &params,
        &mut ctx
    ));
    assert_eq!(
        ctx.state.permanents[&ObjectId(10)].tapped_state,
        TapState::Untapped
    );
    assert_eq!(ctx.state.permanents[&ObjectId(10)].marked_damage, 0);

    // MoveZone from battlefield to exile.
    assert!(execute_atomic_effect(
        &AtomicEffect::MoveZone {
            target: "this creature".to_owned(),
            from: "battlefield".to_owned(),
            to: "exile".to_owned(),
        },
        &params,
        &mut ctx
    ));
    assert!(!ctx.state.permanents.contains_key(&ObjectId(10)));
    assert!(
        ctx.state.zones[&ZoneId(5)]
            .objects()
            .contains(&ObjectId(10))
    );
}

#[test]
fn g240_static_effects_triggers_and_cost_atoms_wire_cleanly() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 300);
    board.insert_perm(ObjectId(1), "Lord", p1, (2, 2));
    board.insert_perm(ObjectId(2), "Ally", p1, (1, 1));
    let mut ctx = board.as_ctx();

    let applied = apply_static_effects_ir(
        ObjectId(1),
        p1,
        "Creature - Soldier",
        "Other creatures you control get +1/+1.\nCreatures you control have vigilance.",
        &mut ctx,
    );
    assert!(applied >= 2);
    assert_eq!(ctx.state.permanents[&ObjectId(2)].power, 2);
    assert_eq!(ctx.state.permanents[&ObjectId(2)].toughness, 2);
    assert_eq!(ctx.state.permanents[&ObjectId(1)].power, 2);
    assert!(ctx.obj_keyword_names[&ObjectId(2)].contains("vigilance"));

    let restrictions = static_restrictions_ir(
        "Test Rule",
        "Enchantment",
        "Your opponents can't cast spells during your turn.",
    );
    assert!(restrictions.contains(&StaticRestrictionKind::CantCast));

    let cost_mods = static_cost_mods_ir(
        "Test Tax",
        "Artifact",
        "Noncreature spells cost {1} more to cast.",
    );
    assert!(!cost_mods.is_empty());

    assert!(trigger_event_supported(&TriggerEvent::Blocks));
    assert!(trigger_event_supported(&TriggerEvent::BecomesTapped));
    assert!(trigger_event_supported(&TriggerEvent::LeavesGraveyard));
    assert!(!trigger_event_supported(&TriggerEvent::Custom(
        "x".to_owned()
    )));

    let trigs = extract_ir_triggers_by_event(
        "Test Blocker",
        "Creature",
        "Whenever this creature blocks, draw a card.",
        &TriggerEvent::Blocks,
    );
    assert_eq!(trigs.len(), 1);

    assert!(has_only_zero_cost_atoms(&[CostAtom::Mana(
        "{0}".to_owned()
    )]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::SacrificeSelf]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::ExileSelf]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::ExileFromHand(1)]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::BounceSelf]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::RemoveAnyCounter(1)]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::TapUntappedCreature(
        1
    )]));
    assert!(!has_only_zero_cost_atoms(&[CostAtom::MillSelf(2)]));
}

#[test]
fn g240_m1_m3_l1_layer_order_proliferate_filtering_and_self_fight() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 400);
    board.insert_perm(ObjectId(1), "Switcher", p1, (2, 3));
    board.insert_perm(ObjectId(2), "OwnStunned", p1, (2, 2));
    board.insert_perm(ObjectId(3), "OppWithered", p2, (2, 2));
    board.insert_perm(ObjectId(4), "OppMixed", p2, (2, 2));
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(2)) {
        let _ = p.counters.insert(CounterKind::Stun, 1);
    }
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(3)) {
        let _ = p.counters.insert(CounterKind::MinusOneMinusOne, 1);
    }
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(4)) {
        let _ = p.counters.insert(CounterKind::MinusOneMinusOne, 1);
        let _ = p.counters.insert(CounterKind::PlusOnePlusOne, 1);
    }

    let mut ctx = board.as_ctx();

    // M1: CR 613.4c (ModifyPt) runs before CR 613.4d (SwitchPt) regardless of line order:
    // (2, 3) -> ModifyPt (+1/+2) -> (3, 5) -> SwitchPt -> (5, 3).
    let _ = apply_static_effects_ir(
        ObjectId(1),
        p1,
        "Creature",
        "This creature's power and toughness are switched.\nCreatures you control get +1/+2.",
        &mut ctx,
    );
    assert_eq!(ctx.state.permanents[&ObjectId(1)].power, 5);
    assert_eq!(ctx.state.permanents[&ObjectId(1)].toughness, 3);

    // M3: CR 701.27a Proliferate skips own Stunned and opponent mixed, increments
    // strictly harmful opponent MinusOneMinusOne.
    let params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(1)),
        target_perm: Some(ObjectId(1)),
        target_player: None,
        target_card: None,
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::Proliferate,
        &params,
        &mut ctx
    ));
    assert_eq!(
        ctx.state.permanents[&ObjectId(2)].counters[&CounterKind::Stun],
        1
    );
    assert_eq!(
        ctx.state.permanents[&ObjectId(3)].counters[&CounterKind::MinusOneMinusOne],
        2
    );
    assert_eq!(
        ctx.state.permanents[&ObjectId(4)].counters[&CounterKind::PlusOnePlusOne],
        1
    );

    // L1: CR 701.12b self-fight deals 2 * power damage to itself.
    let self_fight = AtomicEffect::Fight {
        subject: "this creature".to_owned(),
        target: "this creature".to_owned(),
    };
    assert!(execute_atomic_effect(&self_fight, &params, &mut ctx));
    assert_eq!(ctx.state.permanents[&ObjectId(1)].marked_damage, 10);
}
