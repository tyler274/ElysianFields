#![forbid(unsafe_code)]
//! Wave G204.1 unit & integration tests for `synth_ir_bridge` (updated for all
//! Comprehensive Rules fixes from cross-review).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::state::{CounterKind, LibraryDrawState, PermanentState, TapState};
use ef_mtg_rules::{
    CardDefId, FormatRules, GameState, KeywordAbility, ObjectId, PlayerId, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_oracle_ability_synthesizer::{AtomicEffect, EffectAmount, TapAction, WipeAction};
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, compile_card_ir, execute_activated_ir_fallback,
    execute_atomic_effect, execute_spell_ir_fallback, execute_trigger_ir_fallback,
    merge_synthesized_keywords, state_fingerprint,
};

fn test_zone_id(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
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

struct Harness {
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

impl Harness {
    fn new() -> Self {
        let mut state = GameState::new_game(FormatRules::Commander, vec![PlayerId(0), PlayerId(1)])
            .expect("2p game");
        for p in [PlayerId(0), PlayerId(1)] {
            if let Some(ps) = state.players.get_mut(&p) {
                ps.life = 20;
            }
            for k in [
                ZoneKind::Library,
                ZoneKind::Hand,
                ZoneKind::Battlefield,
                ZoneKind::Graveyard,
            ] {
                let zid = test_zone_id(k, Some(p));
                let _ = state.zones.insert(zid, ZoneContents::new(zid, k, Some(p)));
            }
        }
        let ex = test_zone_id(ZoneKind::Exile, None);
        let _ = state
            .zones
            .insert(ex, ZoneContents::new(ex, ZoneKind::Exile, None));
        Self {
            state,
            next_oid: 100,
            obj_names: BTreeMap::new(),
            obj_owners: BTreeMap::new(),
            obj_is_token: BTreeSet::new(),
            obj_keywords: BTreeMap::new(),
            obj_keyword_names: BTreeMap::new(),
            obj_ext_keywords: BTreeMap::new(),
            eot_pt_deltas: Vec::new(),
        }
    }

    fn spawn_creature(&mut self, controller: PlayerId, name: &str, pwr: i32, tgh: i32) -> ObjectId {
        let oid = ObjectId(self.next_oid);
        self.next_oid += 1;
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, controller);
        let zid = test_zone_id(ZoneKind::Battlefield, Some(controller));
        self.state.zones.get_mut(&zid).unwrap().push_top(oid);
        let _ = self.state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(name),
                controller,
                owner: controller,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: pwr,
                toughness: tgh,
                marked_damage: 0,
                is_creature: true,
            },
        );
        oid
    }

    fn push_library(&mut self, player: PlayerId, count: usize) {
        let zid = test_zone_id(ZoneKind::Library, Some(player));
        for i in 0..count {
            let oid = ObjectId(self.next_oid);
            self.next_oid += 1;
            let _ = self.obj_names.insert(oid, format!("Card {i}"));
            let _ = self.obj_owners.insert(oid, player);
            self.state.zones.get_mut(&zid).unwrap().push_top(oid);
        }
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
fn synth_bridge_merges_evergreen_and_deciduous_keywords() {
    let mut kws = Vec::new();
    let mut names = BTreeSet::new();
    let mut ext = ExtendedCombatKeywords::default();
    let added = merge_synthesized_keywords(
        "Flying, vigilance, double strike, indestructible, prowess",
        &mut kws,
        &mut names,
        &mut ext,
    );
    assert!(added > 0);
    assert!(kws.contains(&KeywordAbility::Flying));
    assert!(kws.contains(&KeywordAbility::Vigilance));
    assert!(names.contains("doublestrike"));
    assert!(names.contains("indestructible"));
    assert!(names.contains("prowess"));
    assert!(ext.has_double_strike());
    assert!(ext.is_indestructible());
}

#[test]
fn synth_bridge_executes_tokens_draw_mill_discard_and_life() {
    let mut h = Harness::new();
    h.push_library(PlayerId(0), 2);
    h.push_library(PlayerId(1), 2);
    let players = [PlayerId(0), PlayerId(1)];
    let params = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: None,
        target_player: None,
        target_perm: None,
        target_card: None,
    };
    let fp0 = state_fingerprint(&h.state, &h.obj_keyword_names, &h.obj_ext_keywords);

    // Creature tokens with P/T are creatures; Clue/Treasure tokens without P/T are NOT creatures.
    assert!(execute_atomic_effect(
        &AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(2),
            power: Some(1),
            toughness: Some(1),
            name_or_types: "Soldier".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert!(execute_atomic_effect(
        &AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(1),
            power: None,
            toughness: None,
            name_or_types: "Clue artifact token".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(h.state.permanents.len(), 3);
    assert_eq!(
        h.state
            .permanents
            .values()
            .filter(|p| p.is_creature)
            .count(),
        2
    );
    assert_eq!(h.obj_is_token.len(), 3);
    assert_ne!(
        state_fingerprint(&h.state, &h.obj_keyword_names, &h.obj_ext_keywords),
        fp0
    );

    assert!(execute_atomic_effect(
        &AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(2),
            target: "you".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.zones[&test_zone_id(ZoneKind::Hand, Some(PlayerId(0)))].len(),
        2
    );

    // Empty-library draw sets CR 704.5b DrewFromEmpty flag.
    assert!(execute_atomic_effect(
        &AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(1),
            target: "you".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.players[&PlayerId(0)].library_draw_state,
        LibraryDrawState::DrewFromEmpty
    );

    assert!(execute_atomic_effect(
        &AtomicEffect::DiscardCards {
            count: EffectAmount::Fixed(1),
            target: "you".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.zones[&test_zone_id(ZoneKind::Graveyard, Some(PlayerId(0)))].len(),
        1
    );

    assert!(execute_atomic_effect(
        &AtomicEffect::Mill {
            count: EffectAmount::Fixed(2),
            target: "target opponent".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.zones[&test_zone_id(ZoneKind::Graveyard, Some(PlayerId(1)))].len(),
        2
    );

    assert!(execute_atomic_effect(
        &AtomicEffect::GainLife {
            amount: EffectAmount::Fixed(3),
            target: "you".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert!(execute_atomic_effect(
        &AtomicEffect::LoseLife {
            amount: EffectAmount::Fixed(4),
            target: "each opponent".to_owned(),
        },
        &params,
        &mut h.ctx(),
    ));
    assert_eq!(h.state.players[&PlayerId(0)].life, 23);
    assert_eq!(h.state.players[&PlayerId(1)].life, 16);
}

#[test]
fn synth_bridge_executes_destroy_exile_bounce_tap_counters_pump_and_wipe() {
    let mut h = Harness::new();
    let c0 = h.spawn_creature(PlayerId(0), "Attacker", 2, 2);
    let c1 = h.spawn_creature(PlayerId(1), "Blocker", 3, 3);
    let c2 = h.spawn_creature(PlayerId(1), "Indestructible Guard", 2, 2);
    let _ = h
        .obj_ext_keywords
        .insert(c2, ExtendedCombatKeywords::INDESTRUCTIBLE);
    let players = [PlayerId(0), PlayerId(1)];

    let p0 = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(c0),
        target_player: None,
        target_perm: Some(c0),
        target_card: None,
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(2),
            counter_type: "+1/+1".to_owned(),
            target: "target creature".to_owned(),
        },
        &p0,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.permanents[&c0]
            .counters
            .get(&CounterKind::PlusOnePlusOne),
        Some(&2)
    );
    // Temporary PumpCreature records EOT rollback delta (CR 514.2 / CR 611.2).
    assert!(execute_atomic_effect(
        &AtomicEffect::PumpCreature {
            power: 1,
            toughness: 2,
            target: "target creature".to_owned(),
            until_end_of_turn: true,
            keywords: vec!["vigilance".to_owned()],
        },
        &p0,
        &mut h.ctx(),
    ));
    assert_eq!(h.state.permanents[&c0].power, 3);
    assert_eq!(h.state.permanents[&c0].toughness, 4);
    assert_eq!(h.eot_pt_deltas, vec![(c0, 1, 2)]);
    assert!(execute_atomic_effect(
        &AtomicEffect::TapOrUntap {
            action: TapAction::Tap,
            target: "target creature".to_owned(),
        },
        &p0,
        &mut h.ctx(),
    ));
    assert_eq!(h.state.permanents[&c0].tapped_state, TapState::Tapped);

    let p1 = SynthTargetParams {
        target_perm: Some(c1),
        ..p0
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::DestroyTarget {
            target: "target creature".to_owned(),
            cant_regenerate: false,
        },
        &p1,
        &mut h.ctx(),
    ));
    assert_eq!(
        h.state.zones[&test_zone_id(ZoneKind::Graveyard, Some(PlayerId(1)))].len(),
        1
    );

    assert!(execute_atomic_effect(
        &AtomicEffect::BoardWipe {
            filter: "all creatures".to_owned(),
            action: WipeAction::Destroy,
            cant_regenerate: false,
        },
        &p0,
        &mut h.ctx(),
    ));
    assert!(h.state.permanents.contains_key(&c2));
    assert!(!h.state.permanents.contains_key(&c0));

    let p2 = SynthTargetParams {
        target_perm: Some(c2),
        ..p0
    };
    assert!(execute_atomic_effect(
        &AtomicEffect::ExileTarget {
            target: "target permanent".to_owned(),
        },
        &p2,
        &mut h.ctx(),
    ));
    assert_eq!(h.state.zones[&test_zone_id(ZoneKind::Exile, None)].len(), 1);
}

#[test]
fn synth_bridge_compiles_spell_trigger_and_activated_fallbacks() {
    let mut h = Harness::new();
    h.push_library(PlayerId(0), 2);
    let players = [PlayerId(0), PlayerId(1)];
    let params = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: None,
        target_player: None,
        target_perm: None,
        target_card: None,
    };

    let ir = compile_card_ir("Test Draw", "{1}{U}", "Sorcery", "Draw two cards.");
    assert!(!ir.spell_effects.is_empty());

    let applied_spell = execute_spell_ir_fallback(
        "Test Draw",
        "{1}{U}",
        "Sorcery",
        "Draw two cards.",
        &params,
        &mut h.ctx(),
    );
    assert!(applied_spell >= 1);
    assert_eq!(
        h.state.zones[&test_zone_id(ZoneKind::Hand, Some(PlayerId(0)))].len(),
        2
    );

    let applied_trig = execute_trigger_ir_fallback("You gain 4 life.", &params, &mut h.ctx());
    assert!(applied_trig >= 1);
    assert_eq!(h.state.players[&PlayerId(0)].life, 24);

    // Zero-cost activated ability runs cleanly; paid {T} cost fails closed (CR 602.2b).
    let applied_free =
        execute_activated_ir_fallback("0: Each opponent loses 2 life.", &params, &mut h.ctx());
    assert!(applied_free >= 1);
    assert_eq!(h.state.players[&PlayerId(1)].life, 18);
    assert_eq!(
        execute_activated_ir_fallback("{T}: Each opponent loses 2 life.", &params, &mut h.ctx()),
        0
    );
    assert_eq!(h.state.players[&PlayerId(1)].life, 18);
}
