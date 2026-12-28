//! Deterministic tests for CR 704.5d, CR 704.5j, simultaneous lethal loss SBAs,
//! and CR 903.9b optional Hand/Library commander replacement.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    CardDefId, CommanderStatus, FormatRules, GameState, LegendEntry, LibraryDrawState, LossReason,
    ObjectId, PermanentState, PlayerId, ReplacementEffect, ReplacementEvent, ReplacementKind,
    ReplacementOutcome, ReplacementState, SbaAction, TapState, TokenCeaseSba, ZoneContents, ZoneId,
    ZoneKind, apply_commander_hand_or_library_replacement, apply_replacement,
};

fn test_permanent(object_id: u64, controller: u32, owner: u32, name: &str) -> PermanentState {
    PermanentState {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(name),
        controller: PlayerId(controller),
        owner: PlayerId(owner),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 2,
        toughness: 2,
        marked_damage: 0,
        is_creature: true,
    }
}

#[test]
fn cr_704_5d_tokens_in_non_battlefield_zones_cease_to_exist() {
    let mut state = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("valid game");

    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let mut gy1 = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    let mut exile = ZoneContents::new(ZoneId(3), ZoneKind::Exile, None);
    let mut hand2 = ZoneContents::new(ZoneId(4), ZoneKind::Hand, Some(PlayerId(2)));
    let mut lib1 = ZoneContents::new(ZoneId(5), ZoneKind::Library, Some(PlayerId(1)));

    let tok_bf = ObjectId(101);
    let tok_gy = ObjectId(102);
    let tok_exile = ObjectId(103);
    let tok_hand = ObjectId(104);
    let tok_lib = ObjectId(105);
    let nontoken_gy = ObjectId(201);

    bf.push_top(tok_bf);
    gy1.push_top(tok_gy);
    gy1.push_top(nontoken_gy);
    exile.push_top(tok_exile);
    hand2.push_top(tok_hand);
    lib1.push_top(tok_lib);

    let _ = state.zones.insert(ZoneId(1), bf);
    let _ = state.zones.insert(ZoneId(2), gy1);
    let _ = state.zones.insert(ZoneId(3), exile);
    let _ = state.zones.insert(ZoneId(4), hand2);
    let _ = state.zones.insert(ZoneId(5), lib1);

    let tokens = BTreeSet::from([tok_bf, tok_gy, tok_exile, tok_hand, tok_lib]);
    let sbas = state.check_token_cease_to_exist_sbas(&tokens);
    assert_eq!(
        sbas,
        vec![
            TokenCeaseSba {
                object_id: tok_gy,
                zone_id: ZoneId(2),
                zone_kind: ZoneKind::Graveyard,
            },
            TokenCeaseSba {
                object_id: tok_exile,
                zone_id: ZoneId(3),
                zone_kind: ZoneKind::Exile,
            },
            TokenCeaseSba {
                object_id: tok_hand,
                zone_id: ZoneId(4),
                zone_kind: ZoneKind::Hand,
            },
            TokenCeaseSba {
                object_id: tok_lib,
                zone_id: ZoneId(5),
                zone_kind: ZoneKind::Library,
            },
        ]
    );

    // Defensive guard: a manually crafted battlefield entry is ignored on apply.
    let mut with_bogus_bf = sbas.clone();
    with_bogus_bf.push(TokenCeaseSba {
        object_id: tok_bf,
        zone_id: ZoneId(1),
        zone_kind: ZoneKind::Battlefield,
    });
    state.apply_token_cease_to_exist_sbas(&with_bogus_bf);

    assert!(state.zones[&ZoneId(1)].contains(tok_bf));
    assert!(!state.zones[&ZoneId(2)].contains(tok_gy));
    assert!(state.zones[&ZoneId(2)].contains(nontoken_gy));
    assert!(!state.zones[&ZoneId(3)].contains(tok_exile));
    assert!(!state.zones[&ZoneId(4)].contains(tok_hand));
    assert!(!state.zones[&ZoneId(5)].contains(tok_lib));
}

#[test]
fn cr_704_5j_legend_rule_applies_per_controller_and_routes_to_owner_graveyard() {
    let mut state = GameState::new_game(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3)],
    )
    .expect("valid game");

    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let gy1 = ZoneContents::new(ZoneId(11), ZoneKind::Graveyard, Some(PlayerId(1)));
    let gy2 = ZoneContents::new(ZoneId(12), ZoneKind::Graveyard, Some(PlayerId(2)));
    let _ = state.zones.insert(ZoneId(11), gy1);
    let _ = state.zones.insert(ZoneId(12), gy2);

    // Player 1 controls two "Atraxa": one owned by P1, one stolen from P2.
    let _ = state
        .permanents
        .insert(ObjectId(10), test_permanent(10, 1, 1, "atraxa"));
    let _ = state
        .permanents
        .insert(ObjectId(20), test_permanent(20, 1, 2, "atraxa"));
    // Player 2 controls their own "Atraxa" -> separate controller, no conflict with P1.
    let _ = state
        .permanents
        .insert(ObjectId(30), test_permanent(30, 2, 2, "atraxa"));
    // Player 3 controls two non-legendary "Grizzly Bears" -> no conflict.
    let _ = state
        .permanents
        .insert(ObjectId(40), test_permanent(40, 3, 3, "bear"));
    let _ = state
        .permanents
        .insert(ObjectId(41), test_permanent(41, 3, 3, "bear"));
    for id in [10, 20, 30, 40, 41] {
        bf.push_top(ObjectId(id));
    }
    let _ = state.zones.insert(ZoneId(1), bf);

    let entries = vec![
        // Intentionally pass stale caller controller and duplicate entry for ObjectId(10).
        LegendEntry {
            object_id: ObjectId(10),
            controller: PlayerId(1),
            name: "Atraxa, Praetors' Voice".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(10),
            controller: PlayerId(1),
            name: "Atraxa, Praetors' Voice".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(20),
            controller: PlayerId(2), // Stale; authoritative state says PlayerId(1).
            name: "Atraxa, Praetors' Voice".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(30),
            controller: PlayerId(2),
            name: "Atraxa, Praetors' Voice".to_owned(),
            is_legendary: true,
        },
        // Off-battlefield legend must be ignored.
        LegendEntry {
            object_id: ObjectId(99),
            controller: PlayerId(2),
            name: "Atraxa, Praetors' Voice".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(40),
            controller: PlayerId(3),
            name: "Grizzly Bears".to_owned(),
            is_legendary: false,
        },
        LegendEntry {
            object_id: ObjectId(41),
            controller: PlayerId(3),
            name: "Grizzly Bears".to_owned(),
            is_legendary: false,
        },
    ];

    let conflicts = state.check_legend_rule_sbas(&entries);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].controller, PlayerId(1));
    assert_eq!(conflicts[0].name, "Atraxa, Praetors' Voice");
    assert_eq!(conflicts[0].permanents, vec![ObjectId(10), ObjectId(20)]);

    // Invalid keep target is rejected without mutating state.
    assert_eq!(
        state.apply_legend_rule_sba(&conflicts[0], ObjectId(999)),
        None
    );
    assert!(state.permanents.contains_key(&ObjectId(10)));
    assert!(state.permanents.contains_key(&ObjectId(20)));

    // Keep P1's ObjectId(10); stolen ObjectId(20) goes to its OWNER's (P2's) graveyard.
    let moved = state.apply_legend_rule_sba(&conflicts[0], ObjectId(10));
    assert_eq!(moved, Some(vec![ObjectId(20)]));
    assert!(state.permanents.contains_key(&ObjectId(10)));
    assert!(!state.permanents.contains_key(&ObjectId(20)));
    assert!(state.permanents.contains_key(&ObjectId(30)));
    assert!(state.zones[&ZoneId(1)].contains(ObjectId(10)));
    assert!(!state.zones[&ZoneId(1)].contains(ObjectId(20)));
    assert!(!state.zones[&ZoneId(11)].contains(ObjectId(20)));
    assert!(state.zones[&ZoneId(12)].contains(ObjectId(20)));
}

#[test]
fn simultaneous_lethal_life_and_commander_damage_emitted_by_all_loss_helper() {
    let mut state = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("valid game");

    let cmdr_a = ObjectId(700);
    let cmdr_b = ObjectId(701);
    let p1 = state.players.get_mut(&PlayerId(1)).expect("p1");
    p1.life = -3;
    p1.poison_counters = 10;
    p1.library_draw_state = LibraryDrawState::DrewFromEmpty;
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(PlayerId(1), cmdr_a, 21);
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(PlayerId(1), cmdr_b, 24);

    // Existing primary-loss contract remains unchanged for downstream parity callers.
    assert_eq!(
        state.check_state_based_actions(),
        vec![SbaAction::PlayerLoses {
            player: PlayerId(1),
            reason: LossReason::ZeroOrLessLife,
        }]
    );

    // Full simultaneous loss evaluator reports every active loss condition deterministically.
    assert_eq!(
        state.check_all_player_loss_sbas(),
        vec![
            SbaAction::PlayerLoses {
                player: PlayerId(1),
                reason: LossReason::ZeroOrLessLife,
            },
            SbaAction::PlayerLoses {
                player: PlayerId(1),
                reason: LossReason::EmptyLibraryDraw,
            },
            SbaAction::PlayerLoses {
                player: PlayerId(1),
                reason: LossReason::LethalPoison,
            },
            SbaAction::PlayerLoses {
                player: PlayerId(1),
                reason: LossReason::LethalCommanderDamage(cmdr_a),
            },
            SbaAction::PlayerLoses {
                player: PlayerId(1),
                reason: LossReason::LethalCommanderDamage(cmdr_b),
            },
        ]
    );
}

#[test]
fn cr_903_9b_optional_hand_and_library_replacement_preserves_903_9a_default() {
    let cmdr = ObjectId(900);

    // Opting in redirects Hand and Library destinations from any origin zone to Command.
    for (from, to) in [
        (ZoneKind::Battlefield, ZoneKind::Hand),
        (ZoneKind::Battlefield, ZoneKind::Library),
        (ZoneKind::Graveyard, ZoneKind::Hand),
        (ZoneKind::Exile, ZoneKind::Library),
        (ZoneKind::Stack, ZoneKind::Hand),
    ] {
        let outcome = apply_commander_hand_or_library_replacement(
            ReplacementEvent::ZoneChange {
                object_id: cmdr,
                commander_status: CommanderStatus::Commander,
                from,
                to,
            },
            true,
            42,
        );
        assert_eq!(
            outcome,
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange {
                    object_id: cmdr,
                    commander_status: CommanderStatus::Commander,
                    from,
                    to: ZoneKind::Command,
                },
                applied_effect_id: 42,
                rule_ref: "CR 903.9b".to_owned(),
            }
        );
    }

    // Declining the optional replacement leaves Hand/Library unchanged.
    let declined = apply_commander_hand_or_library_replacement(
        ReplacementEvent::ZoneChange {
            object_id: cmdr,
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Hand,
        },
        false,
        42,
    );
    assert_eq!(
        declined,
        ReplacementOutcome::Unchanged(ReplacementEvent::ZoneChange {
            object_id: cmdr,
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Hand,
        })
    );

    // Non-commanders are never redirected by CR 903.9b.
    let non_cmdr = apply_commander_hand_or_library_replacement(
        ReplacementEvent::ZoneChange {
            object_id: cmdr,
            commander_status: CommanderStatus::Standard,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Library,
        },
        true,
        42,
    );
    assert!(matches!(non_cmdr, ReplacementOutcome::Unchanged(_)));

    // Graveyard and Exile are NOT intercepted by CR 903.9b (those belong to CR 903.9a).
    let gy_event = ReplacementEvent::ZoneChange {
        object_id: cmdr,
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Graveyard,
    };
    assert_eq!(
        apply_commander_hand_or_library_replacement(gy_event, true, 42),
        ReplacementOutcome::Unchanged(gy_event)
    );

    // Existing CR 903.9a ReplacementKind::CommanderDeathOrExileToCommandZone behavior is unchanged.
    let mut effects = vec![ReplacementEffect {
        id: 7,
        source: cmdr,
        target: cmdr,
        kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
        state: ReplacementState::Active,
    }];
    let bounce_default = apply_replacement(
        ReplacementEvent::ZoneChange {
            object_id: cmdr,
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Hand,
        },
        &mut effects,
    );
    assert!(matches!(
        bounce_default,
        ReplacementOutcome::Unchanged(ReplacementEvent::ZoneChange {
            to: ZoneKind::Hand,
            ..
        })
    ));
}
