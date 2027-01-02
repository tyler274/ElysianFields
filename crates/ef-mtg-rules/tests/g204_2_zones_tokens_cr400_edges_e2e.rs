//! Wave G204.2 clean-room CR 111 / 400-408 Zones, LKI, Tokens, Phasing & Exile audit suite.
//!
//! Exercises 32 deterministic scenarios across 4 clusters:
//! 1. CR 400.7 zone-change identity, LKI, BlinkScheduler, Manifest blink, and CR 111.8
//!    fixes blocking ceased-to-exist tokens from moving or returning to the battlefield.
//! 2. Library Discover/Surveil/Explore/Dredge, Hand/Library hidden-zone visibility (CR 400.2),
//!    and ZoneContents ordering invariants.
//! 3. Tokens (CR 111.7/111.8): evaporation across non-battlefield zones, TokenStackLedger
//!    conservation & caps, and Graveyard exile-instead-of-GY replacements.
//! 4. Phasing (CR 702.26), Oblivion Ring vs Banishing Light (CR 610.3), Suspend/Hideaway/
//!    Impulsive/Madness/Escape exile ownership, and illegal-attachment SBAs.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::autopass_and_token_scale_guards::{
    MAX_TOKENS_PER_BUCKET, TokenScaleError, TokenStackLedger,
};
use ef_mtg_rules::g150_blink_emblem_coin::{
    BlinkError, BlinkScheduler, ExiledCardCounterKind, ExiledCardCounterLedger,
    ManifestBlinkOutcome, ManifestCardKind, ManifestCardSpec, TargetBlink, manifest_card,
    run_manifest_then_blink,
};
use ef_mtg_rules::g157_layers_flashback_sagas::{
    GraveyardCastExitReason, GraveyardCastKind, cast_from_graveyard,
    graveyard_cast_exit_destination,
};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownMethod, FaceDownPermanentState, PhasingState,
};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    DredgeError, apply_dredge_draw_replacement, resolve_explore, resolve_surveil,
};
use ef_mtg_rules::g169_facedown_exile_phasing_politics::{
    BanishTargetLocation, EscapeError, ExileBanishKind, ExileBanishState, MadnessError,
    MadnessState, cast_with_escape, phase_in_with_attachments, phase_out_with_attachments,
    reveal_face_down_on_leave,
};
use ef_mtg_rules::g171_counters_exile_saga_commander::{
    DiscoverCardSpec, ExileCastGateError, HideawayState, ImpulsiveExileCard, resolve_discover,
};
use ef_mtg_rules::g175_combat_artifacts_graveyard_zones::{
    GraveyardCastMechanic, flush_delayed_end_step_returns, graveyard_cast_leave_replacement,
    schedule_delayed_blink_entry, transition_object_cr400_7,
};
use ef_mtg_rules::g183_facedown_zcc_partners_views::{
    OriginalCardData, assert_public_only_for_other_viewer, prepare_zone_and_zcc, project_card_view,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::mana::{Color, ManaCost, ManaPool, ManaSymbol, ManaUnit};
use ef_mtg_rules::state::{CounterKind, FormatRules, GameState, PermanentState, TapState};
use ef_mtg_rules::zones::{
    AttachmentKind, AttachmentRegistry, AttachmentUnattachReason, ZoneContents, ZoneKind,
    evaporate_tokens_in_zone,
};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn mk_perm(id: u64, owner: u32, ctrl: u32, p: i32, t: i32) -> PermanentState {
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new("perm"),
        controller: PlayerId(ctrl),
        owner: PlayerId(owner),
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 2)]),
        power: p,
        toughness: t,
        marked_damage: 1,
        is_creature: true,
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 400.7 Identity, LKI, Blink & CR 111.8 Fixes
// ---------------------------------------------------------------------------

fn zn01_token_cannot_resurrect_via_zcc_transition_fix_cr111_8() -> String {
    let orig = OriginalCardData::new("Saproling", 0, 1, 1, &["Creature", "Saproling"]);
    let mut rec = prepare_zone_and_zcc(
        ObjectId(1),
        ObjectId(2),
        orig,
        ZoneKind::Battlefield,
        ZoneKind::Graveyard,
        true,
    );
    assert_eq!(rec.current_id, None);
    assert_eq!(rec.zone, ZoneKind::Graveyard);
    assert_eq!(rec.zcc, 1);

    // CR 111.8: attempting to move or reanimate a ceased token must stay gone without ZCC bump.
    let retry = rec.transition(ObjectId(99), ZoneKind::Battlefield);
    assert_eq!(retry.new_id, None);
    assert!(retry.ceases_to_exist);
    assert_eq!(retry.from, ZoneKind::Graveyard);
    assert_eq!(retry.to, ZoneKind::Graveyard);
    assert_eq!(rec.current_id, None);
    assert_eq!(rec.zone, ZoneKind::Graveyard);
    assert_eq!(rec.zcc, 1);
    assert_eq!(rec.history.len(), 1);
    "fix:zcc_tok_111_8".to_owned()
}

fn zn02_stranded_non_bf_token_transition_stays_put_fix_cr111_8() -> String {
    for zone in [
        ZoneKind::Graveyard,
        ZoneKind::Exile,
        ZoneKind::Hand,
        ZoneKind::Library,
    ] {
        let rec = transition_object_cr400_7(
            ObjectId(10),
            ObjectId(11),
            zone,
            ZoneKind::Battlefield,
            true,
        );
        assert_eq!(rec.new_id, None);
        assert!(rec.ceases_to_exist);
        assert_eq!(rec.from, zone);
        assert_eq!(rec.to, zone);
    }
    // Stack -> Battlefield remains valid for spell-copy permanent tokens.
    let ok = transition_object_cr400_7(
        ObjectId(10),
        ObjectId(11),
        ZoneKind::Stack,
        ZoneKind::Battlefield,
        true,
    );
    assert_eq!(ok.new_id, Some(ObjectId(11)));
    assert!(!ok.ceases_to_exist);
    "fix:tok_nonbf_stay".to_owned()
}

fn zn03_immediate_blink_strips_counters_damage_tap_and_returns_to_owner() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(ObjectId(5), mk_perm(5, 1, 2, 3, 4));
    let mut sched = BlinkScheduler::new();
    let out = sched
        .execute_blink(
            &mut gs,
            TargetBlink::immediate(ObjectId(5)),
            Some(ObjectId(6)),
            None,
        )
        .expect("blink succeeds");
    assert_eq!(out.returned_id(), Some(ObjectId(6)));
    assert!(out.ltb_triggered);
    assert!(out.etb_triggered);
    assert_eq!(out.lki.previous_controller, PlayerId(2));
    assert_eq!(out.lki.previous_marked_damage, 1);
    assert!(!gs.permanents.contains_key(&ObjectId(5)));
    let ret = &gs.permanents[&ObjectId(6)];
    assert_eq!(ret.controller, PlayerId(1));
    assert_eq!(ret.tapped_state, TapState::Untapped);
    assert!(ret.counters.is_empty());
    assert_eq!(ret.marked_damage, 0);
    "c400:imm_blink".to_owned()
}

fn zn04_blink_rejects_same_id_and_occupied_fresh_id() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(ObjectId(5), mk_perm(5, 1, 1, 2, 2));
    let _ = gs.permanents.insert(ObjectId(6), mk_perm(6, 1, 1, 2, 2));
    let mut sched = BlinkScheduler::new();
    assert_eq!(
        sched.execute_blink(
            &mut gs,
            TargetBlink::immediate(ObjectId(5)),
            Some(ObjectId(5)),
            None,
        ),
        Err(BlinkError::FreshIdEqualsOldId {
            old_id: ObjectId(5),
            fresh_id: ObjectId(5),
        })
    );
    assert_eq!(
        sched.execute_blink(
            &mut gs,
            TargetBlink::immediate(ObjectId(5)),
            Some(ObjectId(6)),
            None,
        ),
        Err(BlinkError::FreshIdOccupied {
            fresh_id: ObjectId(6),
        })
    );
    "c400:blink_ids".to_owned()
}

fn zn05_delayed_end_step_blink_filters_by_player_and_ceases_token() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(ObjectId(1), mk_perm(1, 1, 1, 2, 2));
    let _ = gs.permanents.insert(ObjectId(2), mk_perm(2, 2, 2, 2, 2));
    let _ = gs.permanents.insert(ObjectId(3), mk_perm(3, 1, 1, 1, 1));
    let mut sched = BlinkScheduler::new();
    let _ = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(1)),
            None,
            Some(PlayerId(1)),
        )
        .unwrap();
    let _ = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(2)),
            None,
            Some(PlayerId(2)),
        )
        .unwrap();
    let tok = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(3)).as_token(),
            None,
            None,
        )
        .unwrap();
    assert!(tok.ceased_as_token());
    assert_eq!(sched.pending_len(), 2);

    let mut next_id = 100;
    let p1_ret = sched
        .flush_end_step_blinks(&mut gs, PlayerId(1), &mut next_id)
        .unwrap();
    assert_eq!(p1_ret.len(), 1);
    assert_eq!(p1_ret[0].returned_id(), Some(ObjectId(100)));
    assert_eq!(sched.pending_len(), 1);
    let p2_ret = sched
        .flush_end_step_blinks(&mut gs, PlayerId(2), &mut next_id)
        .unwrap();
    assert_eq!(p2_ret[0].returned_id(), Some(ObjectId(101)));
    assert!(sched.is_empty());
    "c603:delay_blink".to_owned()
}

fn zn06_manifest_blink_returns_permanent_keeps_instant_exiled() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let m_perm = manifest_card(
        &mut gs,
        ObjectId(20),
        ManifestCardSpec {
            card_def_id: CardDefId::new("titan"),
            owner: PlayerId(1),
            controller: PlayerId(2),
            kind: ManifestCardKind::Permanent {
                power: 6,
                toughness: 6,
                is_creature: true,
            },
        },
    )
    .unwrap();
    let out_p = run_manifest_then_blink(&mut gs, &m_perm, ObjectId(21)).unwrap();
    assert!(matches!(
        out_p,
        ManifestBlinkOutcome::ReturnedFaceUp {
            new_id: ObjectId(21),
            owner: PlayerId(1),
            power: 6,
            toughness: 6,
            etb_triggered: true,
            ..
        }
    ));

    let m_inst = manifest_card(
        &mut gs,
        ObjectId(30),
        ManifestCardSpec {
            card_def_id: CardDefId::new("bolt"),
            owner: PlayerId(1),
            controller: PlayerId(1),
            kind: ManifestCardKind::Instant,
        },
    )
    .unwrap();
    let out_i = run_manifest_then_blink(&mut gs, &m_inst, ObjectId(31)).unwrap();
    assert!(matches!(
        out_i,
        ManifestBlinkOutcome::StayedExiledNonPermanent {
            etb_triggered: false,
            ..
        }
    ));
    assert!(!gs.permanents.contains_key(&ObjectId(31)));
    "c701:manif_blink".to_owned()
}

fn zn07_delayed_blink_entry_helper_drops_tokens() -> String {
    assert!(
        schedule_delayed_blink_entry(TargetBlink::end_step(ObjectId(1)).as_token(), PlayerId(1))
            .is_none()
    );
    assert!(
        schedule_delayed_blink_entry(TargetBlink::immediate(ObjectId(1)), PlayerId(1)).is_none()
    );
    let mut list = vec![
        schedule_delayed_blink_entry(TargetBlink::end_step(ObjectId(2)), PlayerId(1)).unwrap(),
    ];
    let flushed = flush_delayed_end_step_returns(&mut list);
    assert_eq!(flushed, vec![(ObjectId(2), PlayerId(1))]);
    assert!(list.is_empty());
    "c603:sched_drop".to_owned()
}

fn zn08_blink_detaches_attachments_from_registry() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(ObjectId(1), mk_perm(1, 1, 1, 2, 2));
    let _ = gs.permanents.insert(ObjectId(2), mk_perm(2, 1, 1, 0, 0));
    gs.attachments
        .attach(ObjectId(2), ObjectId(1), AttachmentKind::Equipment)
        .unwrap();
    let out = BlinkScheduler::new()
        .execute_blink(
            &mut gs,
            TargetBlink::immediate(ObjectId(1)),
            Some(ObjectId(9)),
            None,
        )
        .unwrap();
    assert_eq!(out.lki.detached_attachments, vec![ObjectId(2)]);
    assert_eq!(gs.attachments.host_of(ObjectId(2)), None);
    "c400:detach".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Library Discover/Surveil/Explore/Dredge & Hidden-Zone Views
// ---------------------------------------------------------------------------

fn zn09_discover_skips_lands_and_bottoms_misses() -> String {
    let lib = [
        DiscoverCardSpec {
            object_id: ObjectId(1),
            mana_value: 0,
            is_land: true,
        },
        DiscoverCardSpec {
            object_id: ObjectId(2),
            mana_value: 5,
            is_land: false,
        },
        DiscoverCardSpec {
            object_id: ObjectId(3),
            mana_value: 3,
            is_land: false,
        },
    ];
    let cast = resolve_discover(3, &lib, true);
    assert_eq!(cast.hit, Some(ObjectId(3)));
    assert_eq!(cast.hit_destination, Some(ZoneKind::Stack));
    assert_eq!(cast.bottomed_cards, vec![ObjectId(1), ObjectId(2)]);

    let to_hand = resolve_discover(3, &lib, false);
    assert_eq!(to_hand.hit_destination, Some(ZoneKind::Hand));
    "c701:discover".to_owned()
}

fn zn10_surveil_splits_graveyard_and_top_order() -> String {
    let out = resolve_surveil(&[ObjectId(1), ObjectId(2), ObjectId(3)], &[ObjectId(2)]);
    assert_eq!(out.to_graveyard, vec![ObjectId(2)]);
    assert_eq!(out.kept_on_top, vec![ObjectId(1), ObjectId(3)]);
    "c701:surveil".to_owned()
}

fn zn11_explore_land_vs_nonland_destinations() -> String {
    let land = resolve_explore(ObjectId(1), true, false);
    assert_eq!(land.destination, ZoneKind::Hand);
    assert_eq!(land.plus_one_counters_added, 0);
    let top = resolve_explore(ObjectId(2), false, true);
    assert_eq!(top.destination, ZoneKind::Library);
    assert_eq!(top.plus_one_counters_added, 1);
    let gy = resolve_explore(ObjectId(3), false, false);
    assert_eq!(gy.destination, ZoneKind::Graveyard);
    assert_eq!(gy.plus_one_counters_added, 1);
    "c701:explore".to_owned()
}

fn zn12_dredge_draw_replacement_rejects_short_library() -> String {
    assert_eq!(
        apply_dredge_draw_replacement(4, 3, ObjectId(7)),
        Err(DredgeError::InsufficientLibrary {
            required: 4,
            available: 3,
        })
    );
    let ok = apply_dredge_draw_replacement(3, 3, ObjectId(7)).unwrap();
    assert_eq!(ok.milled_count, 3);
    assert_eq!(ok.returned_to_hand, ObjectId(7));
    assert_eq!(ok.destination, ZoneKind::Hand);
    "c702:dredge".to_owned()
}

fn zn13_hidden_zone_hand_and_library_visibility_cr400_2() -> String {
    let perm = FaceDownPermanentState::new_face_down(
        ObjectId(1),
        CardDefId::new("secret"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    // In Hand: owner sees name, opponent does not.
    let owner_hand = project_card_view(&perm, ZoneKind::Hand, PlayerId(1));
    assert_eq!(owner_hand.visible_name.as_deref(), Some("secret"));
    assert!(assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(2),
        ZoneKind::Hand,
        &perm
    ));
    // In Library: even owner does not see name.
    let owner_lib = project_card_view(&perm, ZoneKind::Library, PlayerId(1));
    assert!(owner_lib.visible_name.is_none());
    assert!(assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(2),
        ZoneKind::Library,
        &perm
    ));
    // On Battlefield face-down: controller sees name, opponent does not.
    let opp_bf = project_card_view(&perm, ZoneKind::Battlefield, PlayerId(2));
    assert!(opp_bf.visible_name.is_none());
    "c400:visibility".to_owned()
}

fn zn14_face_down_reveal_on_leave_cr708_9() -> String {
    let mut perm = FaceDownPermanentState::new_face_down(
        ObjectId(4),
        CardDefId::new("morph_card"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 3,
        },
    );
    let rev = reveal_face_down_on_leave(&mut perm, ZoneKind::Graveyard);
    assert!(rev.was_revealed);
    assert_eq!(rev.revealed_card_def, "morph_card");
    assert!(!perm.is_face_down);
    "c708:reveal".to_owned()
}

fn zn15_zone_contents_top_bottom_remove_order() -> String {
    let mut z = ZoneContents::new(ZoneId(1), ZoneKind::Library, Some(PlayerId(1)));
    z.push_top(ObjectId(1));
    z.push_top(ObjectId(2));
    z.push_bottom(ObjectId(0));
    assert_eq!(z.objects(), &[ObjectId(0), ObjectId(1), ObjectId(2)]);
    let td: Vec<ObjectId> = z.iter_top_down().collect();
    assert_eq!(td, vec![ObjectId(2), ObjectId(1), ObjectId(0)]);
    assert_eq!(z.remove(ObjectId(1)), Some(ObjectId(1)));
    assert_eq!(z.pop_top(), Some(ObjectId(2)));
    assert_eq!(z.objects(), &[ObjectId(0)]);
    "c401:zone_ord".to_owned()
}

fn zn16_zone_contents_remove_missing_returns_none() -> String {
    let mut z = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    z.push_top(ObjectId(5));
    assert_eq!(z.remove(ObjectId(99)), None);
    assert_eq!(z.len(), 1);
    assert!(!z.is_empty());
    "c404:gy_miss".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Tokens (CR 111.7/111.8), Evaporation, Ledger & GY Exile
// ---------------------------------------------------------------------------

fn zn17_evaporate_tokens_preserves_bf_clears_other_zones() -> String {
    let tokens = BTreeSet::from([ObjectId(1), ObjectId(2)]);
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    bf.push_top(ObjectId(1));
    bf.push_top(ObjectId(3));
    let out_bf = evaporate_tokens_in_zone(&mut bf, &tokens);
    assert_eq!(out_bf.preserved_on_battlefield, vec![ObjectId(1)]);
    assert!(out_bf.evaporated.is_empty());
    assert_eq!(bf.len(), 2);

    let mut gy = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    gy.push_top(ObjectId(2));
    gy.push_top(ObjectId(3));
    let out_gy = evaporate_tokens_in_zone(&mut gy, &tokens);
    assert_eq!(out_gy.evaporated, vec![ObjectId(2)]);
    assert_eq!(gy.objects(), &[ObjectId(3)]);
    "c704:evap".to_owned()
}

fn zn18_token_stack_ledger_conservation_and_split_merge_destroy() -> String {
    let mut ledger = TokenStackLedger::new();
    let _ = ledger.spawn_tokens(1, 1000).unwrap();
    ledger.split_bucket(1, 2, 400).unwrap();
    assert_eq!(ledger.bucket_tokens(1), 600);
    assert_eq!(ledger.bucket_tokens(2), 400);
    assert_eq!(ledger.total_tokens(), 1000);
    let _ = ledger.merge_buckets(2, 1).unwrap();
    assert_eq!(ledger.bucket_tokens(1), 1000);
    assert_eq!(ledger.bucket_count(), 1);
    let killed = ledger.destroy_tokens(1, 1200).unwrap();
    assert_eq!(killed, 1000);
    assert_eq!(ledger.total_tokens(), 0);
    "c111:ledger_ok".to_owned()
}

fn zn19_token_stack_ledger_rejects_bucket_cap_and_unknown_bucket() -> String {
    let mut ledger = TokenStackLedger::new();
    let err = ledger
        .spawn_tokens(1, MAX_TOKENS_PER_BUCKET + 1)
        .unwrap_err();
    assert!(matches!(
        err,
        TokenScaleError::BucketTokenCapExceeded { .. }
    ));
    assert!(matches!(
        ledger.destroy_tokens(9, 1),
        Err(TokenScaleError::UnknownBucket { bucket_id: 9 })
    ));
    "c111:ledger_cap".to_owned()
}

fn zn20_graveyard_cast_leave_replacements_flashback_jumpstart_aftermath() -> String {
    for mech in [
        GraveyardCastMechanic::Flashback,
        GraveyardCastMechanic::JumpStart,
        GraveyardCastMechanic::Aftermath,
    ] {
        assert_eq!(
            graveyard_cast_leave_replacement(mech, ZoneKind::Graveyard),
            ZoneKind::Exile
        );
        assert_eq!(
            graveyard_cast_leave_replacement(mech, ZoneKind::Hand),
            ZoneKind::Exile
        );
    }
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Retrace, ZoneKind::Graveyard),
        ZoneKind::Graveyard
    );
    "c702:gy_exile".to_owned()
}

fn zn21_flashback_escape_disturb_exit_matrix() -> String {
    let fb = cast_from_graveyard(
        ObjectId(1),
        PlayerId(1),
        CardDefId::new("fb"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .unwrap();
    assert_eq!(
        graveyard_cast_exit_destination(&fb, GraveyardCastExitReason::Countered, false),
        ZoneKind::Exile
    );
    let esc = cast_from_graveyard(
        ObjectId(2),
        PlayerId(1),
        CardDefId::new("esc"),
        ZoneKind::Graveyard,
        3,
        GraveyardCastKind::Escape { exile_count: 3 },
    )
    .unwrap();
    assert_eq!(
        graveyard_cast_exit_destination(&esc, GraveyardCastExitReason::PutIntoGraveyard, true),
        ZoneKind::Graveyard
    );
    "c702:gy_matrix".to_owned()
}

fn zn22_escape_rejects_self_exile_duplicate_and_missing_fodder() -> String {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 2);
    let cost = ManaCost::new(vec![ManaSymbol::Generic(2)]);
    let mut gy = vec![ObjectId(1), ObjectId(2), ObjectId(3)];
    assert_eq!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            2,
            &cost,
            &mut pool,
            &mut gy,
            &[ObjectId(1), ObjectId(2)]
        ),
        Err(EscapeError::CannotExileSelf {
            object_id: ObjectId(1)
        })
    );
    assert_eq!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            2,
            &cost,
            &mut pool,
            &mut gy,
            &[ObjectId(2), ObjectId(2)]
        ),
        Err(EscapeError::DuplicateFodder {
            object_id: ObjectId(2)
        })
    );
    assert_eq!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            2,
            &cost,
            &mut pool,
            &mut gy,
            &[ObjectId(2), ObjectId(99)]
        ),
        Err(EscapeError::FodderMissingFromGraveyard {
            object_id: ObjectId(99)
        })
    );
    let ok = cast_with_escape(
        ObjectId(1),
        ZoneKind::Graveyard,
        2,
        &cost,
        &mut pool,
        &mut gy,
        &[ObjectId(2), ObjectId(3)],
    )
    .unwrap();
    assert_eq!(ok.exiled_fodder, vec![ObjectId(2), ObjectId(3)]);
    assert!(gy.is_empty());
    "c702:escape_err".to_owned()
}

fn zn23_token_leaving_bf_to_command_or_library_ceases() -> String {
    let cmd = transition_object_cr400_7(
        ObjectId(1),
        ObjectId(2),
        ZoneKind::Battlefield,
        ZoneKind::Command,
        true,
    );
    let lib = transition_object_cr400_7(
        ObjectId(1),
        ObjectId(2),
        ZoneKind::Battlefield,
        ZoneKind::Library,
        true,
    );
    assert!(cmd.ceases_to_exist && cmd.new_id.is_none());
    assert!(lib.ceases_to_exist && lib.new_id.is_none());
    "c111:cmd_lib".to_owned()
}

fn zn24_non_token_zcc_round_trip_increments_and_preserves_original() -> String {
    let orig = OriginalCardData::new("Relic", 2, 0, 0, &["Artifact"]);
    let mut rec = prepare_zone_and_zcc(
        ObjectId(1),
        ObjectId(2),
        orig,
        ZoneKind::Library,
        ZoneKind::Hand,
        false,
    );
    let _ = rec.transition(ObjectId(3), ZoneKind::Graveyard);
    let _ = rec.transition(ObjectId(4), ZoneKind::Exile);
    let _ = rec.transition(ObjectId(5), ZoneKind::Battlefield);
    assert_eq!(rec.zcc, 4);
    assert_eq!(rec.current_id, Some(ObjectId(5)));
    assert_eq!(rec.zone, ZoneKind::Battlefield);
    "c400:zcc_4".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Phasing, Banish Timing, Exile Gates & Attachments
// ---------------------------------------------------------------------------

fn zn25_phasing_with_attachments_triggers_no_ltb_or_etb_cr702_26() -> String {
    let mut host = PhasingState::new();
    let out = phase_out_with_attachments(&mut host, &[ObjectId(2), ObjectId(3)]);
    assert!(out.host_transition.phased_out);
    assert!(!out.host_transition.triggers_ltb);
    assert!(!out.host_transition.triggers_etb);
    assert_eq!(
        out.indirectly_phased_attachments,
        vec![ObjectId(2), ObjectId(3)]
    );

    let back = phase_in_with_attachments(&mut host, &[ObjectId(2), ObjectId(3)]);
    assert!(!back.host_transition.phased_out);
    assert!(!back.host_transition.triggers_ltb);
    assert!(!back.host_transition.triggers_etb);
    "c702:phasing".to_owned()
}

fn zn26_oblivion_ring_vs_banishing_light_ltb_before_etb_cr610_3() -> String {
    let mut oring =
        ExileBanishState::new(ObjectId(1), ObjectId(2), ExileBanishKind::LegacyTwoTrigger);
    assert_eq!(
        oring.on_banisher_leaves(),
        BanishTargetLocation::StillOnBattlefield
    );
    assert_eq!(oring.resolve_etb(), BanishTargetLocation::PermanentlyExiled);

    let mut blight = ExileBanishState::new(
        ObjectId(3),
        ObjectId(4),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    assert_eq!(
        blight.on_banisher_leaves(),
        BanishTargetLocation::StillOnBattlefield
    );
    assert_eq!(
        blight.resolve_etb(),
        BanishTargetLocation::StillOnBattlefield
    );
    "c610:or_vs_bl".to_owned()
}

fn zn27_suspend_time_counter_ticks_and_triggers_free_cast_cr702_62() -> String {
    let mut ledger = ExiledCardCounterLedger::new();
    let count = ledger.register_suspended(ObjectId(1), PlayerId(1), CardDefId::new("vision"), 2);
    assert_eq!(count, 2);
    // Opponent upkeep does not tick P1's suspended card.
    assert!(
        ledger
            .tick_suspend_upkeep(PlayerId(2))
            .ticked_cards
            .is_empty()
    );
    let t1 = ledger.tick_suspend_upkeep(PlayerId(1));
    assert_eq!(t1.ticked_cards, vec![ObjectId(1)]);
    assert!(t1.free_cast_triggers.is_empty());
    let t2 = ledger.tick_suspend_upkeep(PlayerId(1));
    assert_eq!(t2.free_cast_triggers.len(), 1);
    assert_eq!(ledger.count(ObjectId(1), &ExiledCardCounterKind::Time), 0);
    "c702:suspend".to_owned()
}

fn zn28_hideaway_ownership_condition_and_reuse_guards() -> String {
    let mut h = HideawayState::new(ObjectId(5), PlayerId(1));
    assert!(matches!(
        h.cast_free(PlayerId(2), true),
        Err(ExileCastGateError::NotOwner { .. })
    ));
    assert_eq!(
        h.cast_free(PlayerId(1), false),
        Err(ExileCastGateError::ConditionUnmet)
    );
    assert_eq!(h.cast_free(PlayerId(1), true), Ok(ObjectId(5)));
    assert!(matches!(
        h.cast_free(PlayerId(1), true),
        Err(ExileCastGateError::AlreadyConsumed { .. })
    ));
    "c702:hideaway".to_owned()
}

fn zn29_impulsive_exile_expiration_and_ownership() -> String {
    let mut imp = ImpulsiveExileCard::new(ObjectId(7), PlayerId(1), 3);
    assert!(matches!(
        imp.play_or_cast(PlayerId(2), 3),
        Err(ExileCastGateError::NotOwner { .. })
    ));
    assert!(matches!(
        imp.play_or_cast(PlayerId(1), 4),
        Err(ExileCastGateError::Expired {
            expires_on_turn: 3,
            current_turn: 4,
        })
    ));
    assert_eq!(imp.play_or_cast(PlayerId(1), 3), Ok(ObjectId(7)));
    "c406:impulsive".to_owned()
}

fn zn30_madness_cast_or_decline_lifecycle_cr702_35() -> String {
    let mut m = MadnessState::discard_to_exile(ObjectId(1), PlayerId(1));
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 1);
    let r = ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]);
    assert!(matches!(
        m.cast(PlayerId(2), &mut pool, &r),
        Err(MadnessError::NotOwner { .. })
    ));
    assert_eq!(m.cast(PlayerId(1), &mut pool, &r), Ok(ZoneKind::Stack));
    assert!(matches!(m.decline(), Err(MadnessError::NotPending { .. })));

    let mut m2 = MadnessState::discard_to_exile(ObjectId(2), PlayerId(1));
    assert_eq!(m2.decline(), Ok(ZoneKind::Graveyard));
    "c702:madness".to_owned()
}

fn zn31_attachment_sba_phased_out_host_does_not_graveyard_aura() -> String {
    let mut reg = AttachmentRegistry::new();
    reg.attach(ObjectId(10), ObjectId(1), AttachmentKind::Aura)
        .unwrap();
    reg.attach(ObjectId(11), ObjectId(2), AttachmentKind::Aura)
        .unwrap();
    let sbas = reg.check_illegal_attachments(
        &BTreeSet::from([ObjectId(10), ObjectId(11)]),
        &BTreeSet::from([ObjectId(1)]),
        &BTreeSet::from([ObjectId(1)]),
        &BTreeSet::from([ObjectId(1)]),
        &BTreeSet::new(),
    );
    assert_eq!(sbas.len(), 2);
    assert_eq!(sbas[0].reason, AttachmentUnattachReason::HostPhasedOut);
    assert!(!sbas[0].move_aura_to_graveyard);
    assert_eq!(sbas[1].reason, AttachmentUnattachReason::MissingHost);
    assert!(sbas[1].move_aura_to_graveyard);
    let gy = reg.apply_unattach_sbas(&sbas);
    assert_eq!(gy, vec![ObjectId(11)]);
    "c704:aura_ph".to_owned()
}

fn zn32_exiled_card_counter_ledger_custom_and_clear() -> String {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.add_counter_for_owner(
        ObjectId(42),
        PlayerId(1),
        CardDefId::new("caged"),
        ExiledCardCounterKind::Cage,
        2,
    );
    let _ = ledger.add_counter(ObjectId(42), ExiledCardCounterKind::Silver, 1);
    assert_eq!(ledger.total_for(ObjectId(42)), 3);
    assert_eq!(
        ledger.remove_counter(ObjectId(42), &ExiledCardCounterKind::Cage, 5),
        0
    );
    assert!(!ledger.has_counter_kind(ObjectId(42), &ExiledCardCounterKind::Cage));
    ledger.clear_card(ObjectId(42));
    assert_eq!(ledger.tracked_card_count(), 0);
    "c406:ex_cnt".to_owned()
}

#[test]
fn wave_g204_2_zones_tokens_cr400_edges_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        (
            "zn01",
            zn01_token_cannot_resurrect_via_zcc_transition_fix_cr111_8,
        ),
        (
            "zn02",
            zn02_stranded_non_bf_token_transition_stays_put_fix_cr111_8,
        ),
        (
            "zn03",
            zn03_immediate_blink_strips_counters_damage_tap_and_returns_to_owner,
        ),
        ("zn04", zn04_blink_rejects_same_id_and_occupied_fresh_id),
        (
            "zn05",
            zn05_delayed_end_step_blink_filters_by_player_and_ceases_token,
        ),
        (
            "zn06",
            zn06_manifest_blink_returns_permanent_keeps_instant_exiled,
        ),
        ("zn07", zn07_delayed_blink_entry_helper_drops_tokens),
        ("zn08", zn08_blink_detaches_attachments_from_registry),
        ("zn09", zn09_discover_skips_lands_and_bottoms_misses),
        ("zn10", zn10_surveil_splits_graveyard_and_top_order),
        ("zn11", zn11_explore_land_vs_nonland_destinations),
        ("zn12", zn12_dredge_draw_replacement_rejects_short_library),
        ("zn13", zn13_hidden_zone_hand_and_library_visibility_cr400_2),
        ("zn14", zn14_face_down_reveal_on_leave_cr708_9),
        ("zn15", zn15_zone_contents_top_bottom_remove_order),
        ("zn16", zn16_zone_contents_remove_missing_returns_none),
        (
            "zn17",
            zn17_evaporate_tokens_preserves_bf_clears_other_zones,
        ),
        (
            "zn18",
            zn18_token_stack_ledger_conservation_and_split_merge_destroy,
        ),
        (
            "zn19",
            zn19_token_stack_ledger_rejects_bucket_cap_and_unknown_bucket,
        ),
        (
            "zn20",
            zn20_graveyard_cast_leave_replacements_flashback_jumpstart_aftermath,
        ),
        ("zn21", zn21_flashback_escape_disturb_exit_matrix),
        (
            "zn22",
            zn22_escape_rejects_self_exile_duplicate_and_missing_fodder,
        ),
        ("zn23", zn23_token_leaving_bf_to_command_or_library_ceases),
        (
            "zn24",
            zn24_non_token_zcc_round_trip_increments_and_preserves_original,
        ),
        (
            "zn25",
            zn25_phasing_with_attachments_triggers_no_ltb_or_etb_cr702_26,
        ),
        (
            "zn26",
            zn26_oblivion_ring_vs_banishing_light_ltb_before_etb_cr610_3,
        ),
        (
            "zn27",
            zn27_suspend_time_counter_ticks_and_triggers_free_cast_cr702_62,
        ),
        ("zn28", zn28_hideaway_ownership_condition_and_reuse_guards),
        ("zn29", zn29_impulsive_exile_expiration_and_ownership),
        ("zn30", zn30_madness_cast_or_decline_lifecycle_cr702_35),
        (
            "zn31",
            zn31_attachment_sba_phased_out_host_does_not_graveyard_aura,
        ),
        ("zn32", zn32_exiled_card_counter_ledger_custom_and_clear),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
}
