//! Wave G225.1 integration tests for general synthesized IR counters,
//! team/self pumps, poison player counters, exact discard/tutor zone moves,
//! and unqualified mass-bounce execution (zero hardcoded card names).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::state::{CounterKind, PermanentState, TapState};
use ef_mtg_rules::{
    CardDefId, FormatRules, GameState, KeywordAbility, ObjectId, PlayerId, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_oracle_ability_synthesizer::{AtomicEffect, EffectAmount};
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, execute_atomic_effect,
};

fn zid(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let k = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Exile => 5,
        ZoneKind::Command => 6,
        ZoneKind::Stack => 7,
    };
    let o = owner.map_or(0, |p| u64::from(p.0) + 1);
    ZoneId((o << 8) | k)
}

struct Rig {
    next_oid: u64,
    state: GameState,
    obj_names: BTreeMap<ObjectId, String>,
    obj_owners: BTreeMap<ObjectId, PlayerId>,
    obj_is_token: BTreeSet<ObjectId>,
    obj_keywords: BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords>,
    eot_pt_deltas: Vec<(ObjectId, i32, i32)>,
}

impl Rig {
    fn new(players: &[PlayerId]) -> Self {
        let state = GameState::new_game(FormatRules::Commander, players.to_vec()).expect("game");
        Self {
            next_oid: 1,
            state,
            obj_names: BTreeMap::new(),
            obj_owners: BTreeMap::new(),
            obj_is_token: BTreeSet::new(),
            obj_keywords: BTreeMap::new(),
            obj_keyword_names: BTreeMap::new(),
            obj_ext_keywords: BTreeMap::new(),
            eot_pt_deltas: Vec::new(),
        }
    }

    fn spawn_creature(&mut self, controller: PlayerId, name: &str, p: i32, t: i32) -> ObjectId {
        let oid = ObjectId(self.next_oid);
        self.next_oid += 1;
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, controller);
        let bz = zid(ZoneKind::Battlefield, Some(controller));
        self.state
            .zones
            .entry(bz)
            .or_insert_with(|| ZoneContents::new(bz, ZoneKind::Battlefield, Some(controller)))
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
                power: p,
                toughness: t,
                marked_damage: 0,
                is_creature: true,
            },
        );
        oid
    }

    fn push_card(&mut self, kind: ZoneKind, owner: PlayerId, name: &str) -> ObjectId {
        let oid = ObjectId(self.next_oid);
        self.next_oid += 1;
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, owner);
        let z = zid(kind, Some(owner));
        self.state
            .zones
            .entry(z)
            .or_insert_with(|| ZoneContents::new(z, kind, Some(owner)))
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
fn counters_support_team_self_and_player_poison_only() {
    let players = [PlayerId(0), PlayerId(1), PlayerId(2)];
    let mut rig = Rig::new(&players);
    let src = rig.spawn_creature(PlayerId(0), "Captain", 2, 2);
    let ally = rig.spawn_creature(PlayerId(0), "Squire", 1, 1);
    let opp = rig.spawn_creature(PlayerId(1), "Goblin", 1, 1);

    let params = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(src),
        target_player: None,
        target_perm: Some(opp),
        target_card: None,
    };

    // "on each other creature you control" excludes self and opponent creatures.
    assert!(execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(2),
            counter_type: "+1/+1".to_owned(),
            target: "each other creature you control".to_owned(),
        },
        &params,
        &mut rig.ctx(),
    ));
    assert_eq!(
        rig.state.permanents[&ally]
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        Some(2)
    );
    assert_eq!(
        rig.state.permanents[&src]
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        None
    );
    assert_eq!(
        rig.state.permanents[&opp]
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        None
    );

    // Self phrase ("on it") never falls back onto target_perm.
    assert!(execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(1),
            counter_type: "+1/+1".to_owned(),
            target: "on it".to_owned(),
        },
        &params,
        &mut rig.ctx(),
    ));
    assert_eq!(
        rig.state.permanents[&src]
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        Some(1)
    );
    assert_eq!(
        rig.state.permanents[&opp]
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        None
    );

    // CR 122.1f: poison counters go strictly to players, never permanents.
    assert!(execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(1),
            counter_type: "poison".to_owned(),
            target: "each opponent".to_owned(),
        },
        &params,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.players[&PlayerId(0)].poison_counters, 0);
    assert_eq!(rig.state.players[&PlayerId(1)].poison_counters, 1);
    assert_eq!(rig.state.players[&PlayerId(2)].poison_counters, 1);
    assert!(!execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(1),
            counter_type: "poison".to_owned(),
            target: "target creature".to_owned(),
        },
        &params,
        &mut rig.ctx(),
    ));

    // Qualified team filter fails closed.
    assert!(!execute_atomic_effect(
        &AtomicEffect::PutCounters {
            count: EffectAmount::Fixed(1),
            counter_type: "+1/+1".to_owned(),
            target: "each creature you control with flying".to_owned(),
        },
        &params,
        &mut rig.ctx(),
    ));
}

#[test]
fn pump_supports_singular_team_and_fails_closed_on_missing_target() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut rig = Rig::new(&players);
    let src = rig.spawn_creature(PlayerId(0), "Banner", 2, 2);
    let ally = rig.spawn_creature(PlayerId(0), "Scout", 1, 1);

    let no_target = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(src),
        target_player: None,
        target_perm: None,
        target_card: None,
    };

    // "target creature" with None target_perm must NOT pump source_oid.
    assert!(!execute_atomic_effect(
        &AtomicEffect::PumpCreature {
            power: 3,
            toughness: 3,
            target: "target creature".to_owned(),
            until_end_of_turn: true,
            keywords: Vec::new(),
        },
        &no_target,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.permanents[&src].power, 2);

    // "each creature you control" pumps both and records EOT deltas.
    assert!(execute_atomic_effect(
        &AtomicEffect::PumpCreature {
            power: 1,
            toughness: 2,
            target: "each creature you control".to_owned(),
            until_end_of_turn: true,
            keywords: vec!["vigilance".to_owned()],
        },
        &no_target,
        &mut rig.ctx(),
    ));
    assert_eq!(rig.state.permanents[&src].power, 3);
    assert_eq!(rig.state.permanents[&src].toughness, 4);
    assert_eq!(rig.state.permanents[&ally].power, 2);
    assert_eq!(rig.state.permanents[&ally].toughness, 3);
    assert_eq!(rig.eot_pt_deltas.len(), 2);
    assert!(rig.obj_keyword_names[&ally].contains("vigilance"));

    // Qualified team phrase fails closed.
    assert!(!execute_atomic_effect(
        &AtomicEffect::PumpCreature {
            power: 2,
            toughness: 2,
            target: "other attacking creatures you control".to_owned(),
            until_end_of_turn: true,
            keywords: Vec::new(),
        },
        &no_target,
        &mut rig.ctx(),
    ));
}

#[test]
fn search_library_exact_discard_and_mass_bounce_work_and_fail_closed() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut rig = Rig::new(&players);
    let _c0 = rig.push_card(ZoneKind::Library, PlayerId(0), "Forest");
    let sought = rig.push_card(ZoneKind::Library, PlayerId(0), "Sol Ring");
    let h_keep = rig.push_card(ZoneKind::Hand, PlayerId(1), "Keep Me");
    let h_drop = rig.push_card(ZoneKind::Hand, PlayerId(1), "Drop Me");
    let bf0 = rig.spawn_creature(PlayerId(0), "Elf", 1, 1);
    let bf1 = rig.spawn_creature(PlayerId(1), "Ogre", 3, 3);

    // SearchLibrary to battlefield fails closed.
    let base = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: None,
        target_player: None,
        target_perm: None,
        target_card: Some("Sol Ring"),
    };
    assert!(!execute_atomic_effect(
        &AtomicEffect::SearchLibrary {
            filter: "a card".to_owned(),
            destination: "battlefield".to_owned(),
            shuffle: true,
        },
        &base,
        &mut rig.ctx(),
    ));

    // SearchLibrary to hand without target_card fails closed.
    assert!(!execute_atomic_effect(
        &AtomicEffect::SearchLibrary {
            filter: "a card".to_owned(),
            destination: "hand".to_owned(),
            shuffle: true,
        },
        &SynthTargetParams {
            target_card: None,
            ..base
        },
        &mut rig.ctx(),
    ));

    // SearchLibrary to hand with exact target_card moves sought card only.
    assert!(execute_atomic_effect(
        &AtomicEffect::SearchLibrary {
            filter: "a card".to_owned(),
            destination: "hand".to_owned(),
            shuffle: true,
        },
        &SynthTargetParams {
            target_card: Some("Sol Ring^1"),
            ..base
        },
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Hand, Some(PlayerId(0)))].contains(sought));

    // DiscardCards with exact target_card removes the named card, not just top.
    assert!(execute_atomic_effect(
        &AtomicEffect::DiscardCards {
            count: EffectAmount::Fixed(1),
            target: "target opponent".to_owned(),
        },
        &SynthTargetParams {
            target_card: Some("Keep Me"),
            ..base
        },
        &mut rig.ctx(),
    ));
    assert!(rig.state.zones[&zid(ZoneKind::Graveyard, Some(PlayerId(1)))].contains(h_keep));
    assert!(rig.state.zones[&zid(ZoneKind::Hand, Some(PlayerId(1)))].contains(h_drop));

    // Qualified "each creature" bounce fails closed; unqualified bounces all creatures.
    assert!(!execute_atomic_effect(
        &AtomicEffect::BounceToHand {
            target: "each creature with flying".to_owned(),
        },
        &base,
        &mut rig.ctx(),
    ));
    assert!(execute_atomic_effect(
        &AtomicEffect::BounceToHand {
            target: "each creature".to_owned(),
        },
        &base,
        &mut rig.ctx(),
    ));
    assert!(rig.state.permanents.is_empty());
    assert!(rig.state.zones[&zid(ZoneKind::Hand, Some(PlayerId(0)))].contains(bf0));
    assert!(rig.state.zones[&zid(ZoneKind::Hand, Some(PlayerId(1)))].contains(bf1));
}
