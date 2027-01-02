#![forbid(unsafe_code)]
//! Wave G205.1 tests for Synth IR Bridge Phase 2 and cross-review CR fixes
//! (`H1`-`H3`, `M1`-`M4`, `L1`-`L3`).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::mana::{Color, ManaUnit};
use ef_mtg_rules::state::{PermanentState, TapState};
use ef_mtg_rules::{
    CardDefId, FormatRules, GameState, KeywordAbility, ObjectId, PlayerId, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_oracle_ability_synthesizer::{AtomicEffect, EffectAmount, TriggerEvent};
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, apply_static_keyword_grants_ir, execute_activated_ir_fallback,
    execute_atomic_effect, execute_ir_triggers_for_event, execute_modal_ir_fallback,
    execute_saga_chapter_ir, execute_trigger_ir_fallback, merge_synthesized_keywords,
    state_fingerprint,
};

fn zid(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let code = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Exile => 5,
        ZoneKind::Command => 6,
        ZoneKind::Stack => 7,
    };
    let own = owner.map_or(0u64, |p| u64::from(p.0).saturating_add(1));
    ZoneId((own << 8) | code)
}

struct Rig {
    state: GameState,
    next_oid: u64,
    obj_names: BTreeMap<ObjectId, String>,
    obj_owners: BTreeMap<ObjectId, PlayerId>,
    obj_is_token: BTreeSet<ObjectId>,
    obj_keywords: BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords>,
    eot_pt_deltas: Vec<(ObjectId, i32, i32)>,
}

impl Rig {
    fn new_players(players: &[PlayerId]) -> Self {
        let mut state =
            GameState::new_game(FormatRules::Commander, players.to_vec()).expect("game");
        for &p in players {
            if let Some(ps) = state.players.get_mut(&p) {
                ps.life = 20;
            }
            for k in [
                ZoneKind::Library,
                ZoneKind::Hand,
                ZoneKind::Battlefield,
                ZoneKind::Graveyard,
            ] {
                let z = zid(k, Some(p));
                let _ = state.zones.insert(z, ZoneContents::new(z, k, Some(p)));
            }
        }
        let ex = zid(ZoneKind::Exile, None);
        let _ = state
            .zones
            .insert(ex, ZoneContents::new(ex, ZoneKind::Exile, None));
        Self {
            state,
            next_oid: 200,
            obj_names: BTreeMap::new(),
            obj_owners: BTreeMap::new(),
            obj_is_token: BTreeSet::new(),
            obj_keywords: BTreeMap::new(),
            obj_keyword_names: BTreeMap::new(),
            obj_ext_keywords: BTreeMap::new(),
            eot_pt_deltas: Vec::new(),
        }
    }

    fn spawn_perm(&mut self, controller: PlayerId, name: &str, is_creature: bool) -> ObjectId {
        let oid = ObjectId(self.next_oid);
        self.next_oid += 1;
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, controller);
        self.state
            .zones
            .get_mut(&zid(ZoneKind::Battlefield, Some(controller)))
            .unwrap()
            .push_top(oid);
        let _ = self.state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(name),
                controller,
                owner: controller,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: if is_creature { 2 } else { 0 },
                toughness: if is_creature { 2 } else { 0 },
                marked_damage: 0,
                is_creature,
            },
        );
        oid
    }

    fn push_gy(&mut self, owner: PlayerId, name: &str) -> ObjectId {
        let oid = ObjectId(self.next_oid);
        self.next_oid += 1;
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, owner);
        self.state
            .zones
            .get_mut(&zid(ZoneKind::Graveyard, Some(owner)))
            .unwrap()
            .push_top(oid);
        oid
    }

    fn ctx(&mut self) -> SynthExecCtx<'_> {
        SynthExecCtx {
            next_oid: &mut self.next_oid,
            state: &mut self.state,
            obj_names: &mut self.obj_names,
            obj_owners: &mut self.obj_owners,
            obj_is_token: &mut self.obj_is_token,
            obj_keywords: &mut self.obj_keywords,
            obj_keyword_names: &mut self.obj_keyword_names,
            obj_ext_keywords: &mut self.obj_ext_keywords,
            eot_pt_deltas: Some(&mut self.eot_pt_deltas),
        }
    }
}

#[test]
fn leading_keyword_filter_ignores_granted_prose_keywords() {
    let mut kws = Vec::new();
    let mut names = BTreeSet::new();
    let mut ext = ExtendedCombatKeywords::default();
    let _ = merge_synthesized_keywords(
        "Vigilance, ward {2}\nWhen this enters, target creature gains flying until end of turn.",
        &mut kws,
        &mut names,
        &mut ext,
    );
    assert!(names.contains("vigilance"));
    assert!(names.contains("ward"));
    assert!(!names.contains("flying"));
}

#[test]
fn review_fixes_player_targets_poison_sacrifice_and_guards() {
    let players = [PlayerId(0), PlayerId(1), PlayerId(2)];
    let mut rig = Rig::new_players(&players);
    let c0 = rig.spawn_perm(PlayerId(0), "Own Creature", true);
    let _c1 = rig.spawn_perm(PlayerId(1), "Opp1 Creature", true);
    let _c2 = rig.spawn_perm(PlayerId(2), "Opp2 Creature", true);

    // H3: target_player must NEVER override "you".
    let p_with_tp = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(c0),
        target_player: Some(PlayerId(2)),
        target_perm: None,
        target_card: None,
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::GainLife {
            amount: EffectAmount::Fixed(3),
            target: "you".to_owned(),
        },
        &p_with_tp,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.players[&PlayerId(0)].life, 23);
    assert_eq!(rig.state.players[&PlayerId(2)].life, 20);

    // H3: unknown DealDamage target fails closed (never damages controller).
    assert!(!execute_atomic_effect(
        &AtomicEffect::DealDamage {
            amount: EffectAmount::Fixed(5),
            target: "something weird".to_owned(),
        },
        &p_with_tp,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.players[&PlayerId(0)].life, 23);

    // H3: "each player" damages all 3 players.
    assert!(execute_atomic_effect(
        &AtomicEffect::DealDamage {
            amount: EffectAmount::Fixed(1),
            target: "each player".to_owned(),
        },
        &p_with_tp,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.players[&PlayerId(0)].life, 22);
    assert_eq!(rig.state.players[&PlayerId(1)].life, 19);
    assert_eq!(rig.state.players[&PlayerId(2)].life, 19);

    // M1: "each opponent sacrifices a creature" removes BOTH opponents' creatures (CR 101.4).
    assert!(execute_atomic_effect(
        &AtomicEffect::SacrificePermanent {
            filter: "a creature".to_owned(),
            target: "each opponent".to_owned(),
        },
        &p_with_tp,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.permanents.len(), 1);
    assert!(rig.state.permanents.contains_key(&c0));

    // M2: poison counters rejected on permanents (CR 122.1f / 704.5c).
    assert!(!execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(1),
            counter_type: "poison".to_owned(),
            target: "target creature".to_owned(),
        },
        &SynthTargetParams {
            target_perm: Some(c0),
            ..p_with_tp
        },
        &mut rig.ctx(),
    ));

    // M3: partial-support activated ability fails closed (no partial execution).
    assert_eq!(
        execute_activated_ir_fallback("0: You gain 3 life. Scry 2.", &p_with_tp, &mut rig.ctx()),
        0
    );
    assert_eq!(rig.state.players[&PlayerId(0)].life, 22);

    // M4: conditional/optional triggers are skipped (CR 603.4).
    assert_eq!(
        execute_trigger_ir_fallback(
            "You may gain 5 life if you control a creature.",
            &p_with_tp,
            &mut rig.ctx()
        ),
        0
    );
    assert_eq!(rig.state.players[&PlayerId(0)].life, 22);

    // L1: state_fingerprint detects poison and keyword changes.
    let fp_before = state_fingerprint(&rig.state, &rig.obj_keyword_names, &rig.obj_ext_keywords);
    rig.state
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .poison_counters = 2;
    let fp_after_poison =
        state_fingerprint(&rig.state, &rig.obj_keyword_names, &rig.obj_ext_keywords);
    assert_ne!(fp_before, fp_after_poison);
}

#[test]
fn add_mana_gy_return_gy_exile_and_token_keywords() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut rig = Rig::new_players(&players);
    let gy_card = rig.push_gy(PlayerId(0), "Relic Golem");
    let opp_gy = rig.push_gy(PlayerId(1), "Grave Stalker");

    let p = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: None,
        target_player: None,
        target_perm: None,
        target_card: Some("Relic Golem"),
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::AddMana {
            symbols: "{G}{U}{2}".to_owned(),
        },
        &p,
        &mut rig.ctx(),
    ));
    let pool = rig.state.players[&PlayerId(0)].mana_pool;
    assert_eq!(pool.amount(ManaUnit::Colored(Color::Green)), 1);
    assert_eq!(pool.amount(ManaUnit::Colored(Color::Blue)), 1);
    assert_eq!(pool.amount(ManaUnit::Colorless), 2);

    assert!(execute_atomic_effect(
        &AtomicEffect::ReturnFromGraveyard {
            filter: "target creature card".to_owned(),
            destination: "hand".to_owned(),
        },
        &p,
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Hand, Some(PlayerId(0)))].contains(gy_card));

    let p_ex = SynthTargetParams {
        target_card: Some("Grave Stalker"),
        ..p
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::ExileTarget {
            target: "target card from an opponent's graveyard".to_owned(),
        },
        &p_ex,
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Exile, None)].contains(opp_gy));

    assert!(execute_atomic_effect(
        &AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(1),
            power: Some(1),
            toughness: Some(1),
            name_or_types: "Spirit with flying and lifelink".to_owned(),
        },
        &p,
        &mut rig.ctx(),
    ));
    let tok_oid = *rig.obj_is_token.iter().next().expect("token spawned");
    assert!(rig.obj_keyword_names[&tok_oid].contains("flying"));
    assert!(rig.obj_keyword_names[&tok_oid].contains("lifelink"));
}

#[test]
fn modal_saga_static_grant_and_event_triggers_execute() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut rig = Rig::new_players(&players);
    let src = rig.spawn_perm(PlayerId(0), "Banner Bearer", true);
    let ally = rig.spawn_perm(PlayerId(0), "Squire", true);
    let params = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(src),
        target_player: None,
        target_perm: None,
        target_card: None,
    };

    let granted = apply_static_keyword_grants_ir(
        src,
        PlayerId(0),
        "Other creatures you control have flying and vigilance.",
        &mut rig.ctx(),
    );
    assert!(granted >= 2);
    assert!(rig.obj_keyword_names[&ally].contains("flying"));
    assert!(rig.obj_keyword_names[&ally].contains("vigilance"));
    assert!(
        !rig.obj_keyword_names
            .get(&src)
            .is_some_and(|s| s.contains("flying"))
    );

    let modal_text = "Choose one -\n- You gain 3 life.\n- Each opponent loses 2 life.";
    assert!(
        execute_modal_ir_fallback(
            "Choice Spell",
            modal_text,
            Some("2"),
            &params,
            &mut rig.ctx()
        ) >= 1
    );
    assert_eq!(rig.state.players[&PlayerId(1)].life, 18);
    assert_eq!(rig.state.players[&PlayerId(0)].life, 20);

    let saga_text = "I - You gain 4 life.\nII - Create a 1/1 Soldier creature token.";
    assert!(execute_saga_chapter_ir("Hero Tale", saga_text, 1, &params, &mut rig.ctx()) >= 1);
    assert_eq!(rig.state.players[&PlayerId(0)].life, 24);
    assert!(execute_saga_chapter_ir("Hero Tale", saga_text, 2, &params, &mut rig.ctx()) >= 1);
    assert_eq!(rig.obj_is_token.len(), 1);

    let trig_text = "When this enters, each opponent loses 1 life.";
    assert!(
        execute_ir_triggers_for_event(
            "Ping Bearer",
            "Creature",
            trig_text,
            &TriggerEvent::EntersBattlefield,
            &params,
            &mut rig.ctx(),
        ) >= 1
    );
    assert_eq!(rig.state.players[&PlayerId(1)].life, 17);
}

#[test]
fn round2_review_fixes_fail_closed_and_exact_matching() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut rig = Rig::new_players(&players);
    let _c0 = rig.spawn_perm(PlayerId(0), "Bear", true);
    let _c1 = rig.spawn_perm(PlayerId(1), "Goblin", true);
    let gy_long = rig.push_gy(PlayerId(0), "Relic Golem Mk2");
    let gy_opp = rig.push_gy(PlayerId(1), "Shade Elder");

    let base = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: None,
        target_player: None,
        target_perm: None,
        target_card: None,
    };

    // H1: ReturnFromGraveyard to battlefield fails closed (no 0/0 SBA death).
    assert!(!execute_atomic_effect(
        &AtomicEffect::ReturnFromGraveyard {
            filter: "target creature card".to_owned(),
            destination: "battlefield".to_owned(),
        },
        &SynthTargetParams {
            target_card: Some("Relic Golem Mk2"),
            ..base
        },
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Graveyard, Some(PlayerId(0)))].contains(gy_long));

    // M1: ReturnFromGraveyard to hand without target_card fails closed.
    assert!(!execute_atomic_effect(
        &AtomicEffect::ReturnFromGraveyard {
            filter: "target creature card".to_owned(),
            destination: "hand".to_owned(),
        },
        &base,
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Graveyard, Some(PlayerId(0)))].contains(gy_long));

    // L2: exact card-name matching rejects substring hits in ReturnFromGraveyard and ExileTarget.
    assert!(!execute_atomic_effect(
        &AtomicEffect::ReturnFromGraveyard {
            filter: "target creature card".to_owned(),
            destination: "hand".to_owned(),
        },
        &SynthTargetParams {
            target_card: Some("Relic Golem"),
            ..base
        },
        &mut rig.ctx(),
    ));
    assert!(!execute_atomic_effect(
        &AtomicEffect::ExileTarget {
            target: "target card from an opponent's graveyard".to_owned(),
        },
        &SynthTargetParams {
            target_card: Some("Shade"),
            ..base
        },
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Graveyard, Some(PlayerId(1)))].contains(gy_opp));

    // M2: qualified "each creature" damage phrases fail closed.
    for phrase in [
        "each creature without flying",
        "each creature with flying",
        "each creature you don't control",
        "each creature your opponents control",
        "each other creature",
        "each creature that isn't a Dragon",
    ] {
        assert!(
            !execute_atomic_effect(
                &AtomicEffect::DealDamage {
                    amount: EffectAmount::Fixed(2),
                    target: phrase.to_owned(),
                },
                &base,
                &mut rig.ctx(),
            ),
            "should fail closed for: {phrase}"
        );
    }

    // M3: non-player permanent damage phrases never hit a player's life total.
    for phrase in [
        "target creature you don't control",
        "creature you control",
        "target creature an opponent controls",
        "target planeswalker",
    ] {
        assert!(
            !execute_atomic_effect(
                &AtomicEffect::DealDamage {
                    amount: EffectAmount::Fixed(3),
                    target: phrase.to_owned(),
                },
                &base,
                &mut rig.ctx(),
            ),
            "should not damage player for: {phrase}"
        );
    }
    assert_eq!(rig.state.players[&PlayerId(0)].life, 20);
    assert_eq!(rig.state.players[&PlayerId(1)].life, 20);

    // M4: creature tokens with unknown P/T fail closed instead of spawning 0/0.
    assert!(!execute_atomic_effect(
        &AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(1),
            power: None,
            toughness: None,
            name_or_types: "Construct creature".to_owned(),
        },
        &base,
        &mut rig.ctx(),
    ));
    assert!(rig.obj_is_token.is_empty());
}
