#![forbid(unsafe_code)]

//! Wave G213.1 clean-room CR edge-case E2E suite covering:
//! - `commander.rs`: Commander deck validation, tax, lethal damage, Monarch, Initiative/Undercity
//!   (incl. `Stash -> Catacombs` fix), and Goad (CR 903 / 724 / 725 / 701.15).
//! - `g166_banding_splice_delirium_counters.rs`: Banding, Rampage, Provoke, Lure, Splice, Cipher,
//!   Soulbond, Conspire, Delirium/Threshold/Descend/Metalcraft, Energy/Experience/Rad/Stun/Oil,
//!   Proliferate, and Toxic/Corrupted (CR 702.22/23/39/47/78/95/99/164, CR 122.1, CR 701.27).
//! - `g167_devotion_dredge_cycling_regen.rs`: Devotion, Domain, Affinity, Converge, Dredge,
//!   Surveil, Explore, Connive, Manifest Dread, Cycling, Forecast, Transmute, Unearth/Encore,
//!   Dash, Regenerate/Umbra Armor/Indestructible, and multi-blocker damage order.
//! - `g168_mutate_daynight_dungeons_costs.rs`: Bestow, Reconfigure, Living Weapon/For Mirrodin!,
//!   Daybound/Nightbound, Disturb, Craft, Classic Dungeons (incl. Lost Mine right branches),
//!   Ring Tempts You, Case, Split Second, Phyrexian mana, Improvise, Emerge, Undaunted, Assist.
//! - `g169_facedown_exile_phasing_politics.rs`: Paid face-up flip, reveal-on-leave, Madness,
//!   Escape, indirect phasing, Oblivion Ring vs Banishing Light timing, and PodOutcomeRules.

use std::collections::BTreeMap;

use ef_mtg_rules::commander::{
    COMMANDER_DECK_SIZE, CardDef, CommanderDeckSpec, CommanderLegality, CommanderPairingKind,
    CommanderTracker, DeckValidationError, RulesGoadTracker, RulesInitiativeState,
    RulesMonarchState, RulesUndercityRoom, combined_commander_identity, validate_commander_deck,
    validate_commander_pair_rule, validate_companion_deck,
};
use ef_mtg_rules::dfc::DfcFaceSpec;
use ef_mtg_rules::g155_attachments_daynight_xspells::DayNightController;
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownMethod, FaceDownPermanentState, PhasingState,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::ExiledPlanCard;
use ef_mtg_rules::g166_banding_splice_delirium_counters::{
    BandingError, CardTypeKind, CipherEncodedSpell, ConspireError, CounterLedgerError,
    GraveyardCardRecord, LureError, PermanentCounterLedger, PlayerCounterLedger, SoulbondPair,
    SpliceError, WaveLCombatCreature, apply_provoke, apply_toxic_combat_damage,
    distribute_band_damage, evaluate_rampage_bonus, evaluate_zone_predicates, proliferate_subset,
    resolve_conspire, splice_onto_spell, validate_attacking_band, validate_blocking_band,
    validate_lure_blocks,
};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    AlternateHandError, BasicLandType, BlockerDamageSlot, DamageAssignmentError, DestructionCause,
    DredgeError, DurabilityState, ForecastTracker, GraveyardBlitzKind, GraveyardBlitzState,
    SurvivalOutcome, activate_cycling, activate_dash, activate_transmute, affinity_generic_cost,
    apply_dredge_draw_replacement, converge_colors_spent, devotion_to, domain_count,
    evaluate_durability, resolve_connive, resolve_explore, resolve_manifest_dread, resolve_surveil,
    validate_multiblocker_damage_assignment,
};
use ef_mtg_rules::g168_mutate_daynight_dungeons_costs::{
    BestowState, CaseEnchantment, CaseError, ClassicDungeon, CraftError, CraftMaterial,
    DisturbError, DisturbPermanent, DungeonBranch, DungeonProgressState, ImproviseError,
    LivingEquipmentKind, PhyrexianChoice, PhyrexianPaymentError, ReconfigureContext,
    ReconfigureState, RingTemptsState, SplitSecondActionKind, check_action_under_split_second,
    compute_emerge_cost, compute_improvise_cost, compute_undaunted_cost,
    enter_daybound_or_nightbound, living_equipment_token_survives_detach, pay_cost_with_phyrexian,
    resolve_assist_cost, resolve_craft_ability, resolve_living_equipment_etb, single_color_pool,
};
use ef_mtg_rules::g169_facedown_exile_phasing_politics::{
    BanishTargetLocation, EscapeError, ExileBanishKind, ExileBanishState, FaceUpPaymentError,
    MadnessError, MadnessState, OutcomeLockKind, OutcomeVerdict, PodOutcomeRules,
    PodPoliticsCoordinator, cast_planned_from_exile_with_mana, cast_with_escape,
    face_down_ward_tax, phase_in_with_attachments, phase_out_with_attachments,
    reveal_face_down_on_leave, turn_face_up_with_cost,
};
use ef_mtg_rules::zones::AttachmentRegistry;
use ef_mtg_rules::{
    CardDefId, Color, ColorIdentity, CounterKind, DayNightState, DfcFace, DfcState, ManaCost,
    ManaPool, ManaSymbol, ManaUnit, ObjectId, PlayerId, TapState, ZoneKind,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_hash_str(mut hash: u64, text: &str) -> u64 {
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash ^= u64::from(b'|');
    hash.wrapping_mul(FNV_PRIME)
}

fn combat_creature(id: u64, banding: bool, tap_state: TapState) -> WaveLCombatCreature {
    WaveLCombatCreature {
        object_id: ObjectId(id),
        controller: PlayerId(1),
        power: 2,
        toughness: 2,
        banding,
        rampage: 2,
        provoke: true,
        lure: false,
        tap_state,
        must_block_target: None,
    }
}

fn make_card(id: &str, name: &str, ci: ColorIdentity, legendary: bool, basic: bool) -> CardDef {
    CardDef {
        id: CardDefId(id.to_owned()),
        name: name.to_owned(),
        color_identity: ci,
        is_legendary: legendary,
        is_basic_land: basic,
        can_be_commander: false,
        commander_legality: if legendary {
            CommanderLegality::Single
        } else {
            CommanderLegality::NotEligible
        },
        power_toughness: None,
    }
}

fn s01_undercity_stash_routes_to_catacombs() -> String {
    assert_eq!(
        RulesUndercityRoom::SecretEntrance.next_default(),
        Some(RulesUndercityRoom::Forge)
    );
    assert_eq!(
        RulesUndercityRoom::Forge.next_default(),
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        RulesUndercityRoom::LostWell.next_default(),
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        RulesUndercityRoom::Trap.next_default(),
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        RulesUndercityRoom::Arena.next_default(),
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        RulesUndercityRoom::Stash.next_default(),
        Some(RulesUndercityRoom::Catacombs)
    );
    assert_eq!(
        RulesUndercityRoom::Archives.next_default(),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(
        RulesUndercityRoom::Catacombs.next_default(),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(
        RulesUndercityRoom::ThroneOfTheDeadThree.next_default(),
        None
    );
    "s01:undercity_stash_catacombs".to_owned()
}

fn s02_commander_deck_and_pair_validation() -> String {
    let mut cmdr = make_card(
        "c1",
        "Solo Hero",
        ColorIdentity::from_color(Color::Green),
        true,
        false,
    );
    cmdr.commander_legality = CommanderLegality::Single;
    let forest = make_card(
        "forest",
        "Forest",
        ColorIdentity::from_color(Color::Green),
        false,
        true,
    );
    let main_deck = vec![forest; COMMANDER_DECK_SIZE - 1];
    let spec = CommanderDeckSpec {
        commanders: vec![cmdr.clone()],
        main_deck,
    };
    validate_commander_deck(&spec).expect("valid mono-G deck");

    assert!(matches!(
        validate_commander_pair_rule(
            "A",
            &CommanderPairingKind::PartnerWith("B".to_owned()),
            "B",
            &CommanderPairingKind::PartnerWith("A".to_owned()),
        ),
        Ok(())
    ));
    assert!(matches!(
        validate_commander_pair_rule(
            "A",
            &CommanderPairingKind::Doctor,
            "B",
            &CommanderPairingKind::Background,
        ),
        Err(DeckValidationError::IncompatibleCommanders)
    ));
    let ci = combined_commander_identity(&[cmdr]);
    let off_color = make_card(
        "comp",
        "Off",
        ColorIdentity::from_color(Color::Black),
        false,
        false,
    );
    assert!(matches!(
        validate_companion_deck(&off_color, ci, COMMANDER_DECK_SIZE),
        Err(DeckValidationError::ColorIdentityViolation { .. })
    ));
    "s02:cmdr_deck_pair".to_owned()
}

fn s03_commander_tax_and_lethal_damage() -> String {
    let mut tr = CommanderTracker::new();
    let c = ObjectId(10);
    assert_eq!(tr.record_cast_from_command_zone(c), 2);
    assert_eq!(tr.record_cast_from_command_zone(c), 4);
    assert_eq!(tr.commander_tax(c), 4);
    assert_eq!(tr.record_commander_combat_damage(PlayerId(2), c, 20), 20);
    assert_eq!(tr.lethal_commander_damage(PlayerId(2)), None);
    assert_eq!(tr.record_commander_combat_damage(PlayerId(2), c, 1), 21);
    assert_eq!(tr.lethal_commander_damage(PlayerId(2)), Some((c, 21)));
    "s03:cmdr_tax_damage".to_owned()
}

fn s04_monarch_initiative_and_goad_lifecycle() -> String {
    let mut m = RulesMonarchState::new();
    m.become_monarch(PlayerId(1));
    assert!(m.transfer_on_combat_damage(PlayerId(2), PlayerId(1)));
    assert!(m.should_draw_at_end_step(PlayerId(2)));
    m.on_player_left_game(PlayerId(2), Some(PlayerId(3)));
    assert_eq!(m.current(), Some(PlayerId(3)));

    let mut init = RulesInitiativeState::new();
    assert_eq!(
        init.take_initiative(PlayerId(1)),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(
        init.upkeep_venture(PlayerId(1)),
        Some(RulesUndercityRoom::Forge)
    );
    assert_eq!(
        init.steal_on_combat_damage(PlayerId(2), PlayerId(1)),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    init.on_player_left_game(PlayerId(2), Some(PlayerId(3)));
    assert_eq!(init.holder(), Some(PlayerId(3)));

    let mut goad = RulesGoadTracker::new();
    goad.goad_creature(ObjectId(5), PlayerId(2));
    assert_eq!(
        goad.legal_attack_targets(ObjectId(5), &[PlayerId(2), PlayerId(3)]),
        vec![PlayerId(3)]
    );
    assert_eq!(
        goad.legal_attack_targets(ObjectId(5), &[PlayerId(2)]),
        vec![PlayerId(2)]
    );
    goad.clear_for_goader_turn_start(PlayerId(2));
    assert!(!goad.is_goaded(ObjectId(5)));
    "s04:monarch_init_goad".to_owned()
}

fn s05_banding_attack_block_and_damage_distribution() -> String {
    let b1 = combat_creature(1, true, TapState::Untapped);
    let n1 = combat_creature(2, false, TapState::Untapped);
    let n2 = combat_creature(3, false, TapState::Untapped);
    assert!(validate_attacking_band(&[b1.clone(), n1.clone()]).is_ok());
    assert!(matches!(
        validate_attacking_band(&[n1.clone(), n2]),
        Err(BandingError::TooManyNonBandingAttackers {
            non_banding_count: 2
        })
    ));
    assert!(validate_blocking_band(&[b1.clone(), n1.clone()]).unwrap());
    assert!(matches!(
        distribute_band_damage(
            4,
            &[b1.clone(), n1.clone()],
            true,
            false,
            &[(ObjectId(1), 4)]
        ),
        Err(BandingError::DefenderControlsDistribution)
    ));
    let dist = distribute_band_damage(
        4,
        &[b1, n1],
        true,
        true,
        &[(ObjectId(1), 1), (ObjectId(2), 3)],
    )
    .expect("defender assigns");
    assert_eq!(dist.get(&ObjectId(1)).copied(), Some(1));
    assert_eq!(dist.get(&ObjectId(2)).copied(), Some(3));
    "s05:banding_cr702_22".to_owned()
}

fn s06_rampage_provoke_and_lure() -> String {
    assert_eq!(evaluate_rampage_bonus(2, 1), (0, 0));
    assert_eq!(evaluate_rampage_bonus(2, 3), (4, 4));
    let mut target = combat_creature(10, false, TapState::Tapped);
    assert!(apply_provoke(ObjectId(1), &mut target));
    assert_eq!(target.tap_state, TapState::Untapped);
    assert_eq!(target.must_block_target, Some(ObjectId(1)));
    assert!(matches!(
        validate_lure_blocks(
            ObjectId(1),
            true,
            &[ObjectId(10), ObjectId(11)],
            &[(ObjectId(10), ObjectId(1))]
        ),
        Err(LureError::RequiredBlockerMissing {
            blocker_id: ObjectId(11),
            ..
        })
    ));
    assert!(
        validate_lure_blocks(
            ObjectId(1),
            true,
            &[ObjectId(10), ObjectId(11)],
            &[(ObjectId(10), ObjectId(1)), (ObjectId(11), ObjectId(1))]
        )
        .is_ok()
    );
    "s06:rampage_provoke_lure".to_owned()
}

fn s07_splice_keeps_card_in_hand_and_atomic_mana() -> String {
    let base = ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]);
    let splice = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Red),
    ]);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 2);
    assert!(matches!(
        splice_onto_spell(
            &base,
            &["Instant"],
            "Arcane",
            &splice,
            ObjectId(7),
            &mut pool
        ),
        Err(SpliceError::SubtypeMismatch { .. })
    ));
    assert_eq!(pool.total(), 2);
    assert!(matches!(
        splice_onto_spell(
            &base,
            &["Arcane"],
            "Arcane",
            &splice,
            ObjectId(7),
            &mut pool
        ),
        Err(SpliceError::InsufficientMana { .. })
    ));
    pool.add(ManaUnit::Colored(Color::Red), 1);
    let out = splice_onto_spell(
        &base,
        &["Arcane"],
        "Arcane",
        &splice,
        ObjectId(7),
        &mut pool,
    )
    .expect("splice ok");
    assert!(out.card_remained_in_hand);
    assert_eq!(out.total_mana_value, 3);
    assert_eq!(pool.total(), 0);
    "s07:splice_cr702_47".to_owned()
}

fn s08_cipher_soulbond_and_conspire() -> String {
    let mut ciph = CipherEncodedSpell::new_exiled(ObjectId(50));
    ciph.encode_on(ObjectId(51));
    assert!(!ciph.on_combat_damage_to_player(ObjectId(52)));
    assert!(ciph.on_combat_damage_to_player(ObjectId(51)));
    assert_eq!(ciph.copies_cast, 1);
    assert!(ciph.on_host_left_battlefield(ObjectId(51)));
    assert!(!ciph.on_combat_damage_to_player(ObjectId(51)));

    let mut pair = SoulbondPair::try_pair(ObjectId(1), ObjectId(2), false, false, 1, 1, vec![])
        .expect("pair ok");
    assert_eq!(pair.active_stat_bonus(ObjectId(1)), (1, 1));
    assert!(pair.on_member_departed(ObjectId(2)));
    assert_eq!(pair.active_stat_bonus(ObjectId(1)), (0, 0));

    let g = ColorIdentity::from_color(Color::Green);
    let r = ColorIdentity::from_color(Color::Red);
    assert!(matches!(
        resolve_conspire(
            ObjectId(9),
            g,
            &[(ObjectId(1), g, false), (ObjectId(2), r, false)]
        ),
        Err(ConspireError::InsufficientCreatures { valid: 1 })
    ));
    let con = resolve_conspire(
        ObjectId(9),
        g,
        &[
            (ObjectId(1), g, false),
            (ObjectId(1), g, false),
            (ObjectId(2), g, true),
            (ObjectId(3), g, false),
        ],
    )
    .expect("conspire ok");
    assert_eq!(con.tapped_creatures, [ObjectId(1), ObjectId(3)]);
    "s08:cipher_soulbond_conspire".to_owned()
}

fn s09_zone_predicates_delirium_descend_threshold_metalcraft() -> String {
    let gy = vec![
        GraveyardCardRecord {
            object_id: ObjectId(1),
            types: vec![CardTypeKind::Artifact, CardTypeKind::Creature],
        },
        GraveyardCardRecord {
            object_id: ObjectId(2),
            types: vec![CardTypeKind::Land],
        },
        GraveyardCardRecord {
            object_id: ObjectId(3),
            types: vec![CardTypeKind::Instant],
        },
        GraveyardCardRecord {
            object_id: ObjectId(4),
            types: vec![CardTypeKind::Enchantment],
        },
        GraveyardCardRecord {
            object_id: ObjectId(5),
            types: vec![CardTypeKind::Planeswalker],
        },
        GraveyardCardRecord {
            object_id: ObjectId(6),
            types: vec![CardTypeKind::Sorcery],
        },
        GraveyardCardRecord {
            object_id: ObjectId(7),
            types: vec![CardTypeKind::Sorcery],
        },
    ];
    let rep = evaluate_zone_predicates(&gy, 3);
    assert!(rep.delirium());
    assert!(rep.threshold());
    assert!(rep.descend_4());
    assert!(!rep.descend_8());
    assert!(rep.metalcraft());
    assert_eq!(rep.permanent_card_count, 4);
    "s09:zone_predicates".to_owned()
}

fn s10_player_counters_rad_stun_oil_proliferate_toxic() -> String {
    let mut p = PlayerCounterLedger::new();
    p.gain_energy(2);
    assert!(matches!(
        p.spend_energy(3),
        Err(CounterLedgerError::InsufficientEnergy { .. })
    ));
    p.gain_experience(1);
    p.add_rad(3);
    let rad = p.resolve_rad_upkeep(2);
    assert_eq!(
        (rad.cards_milled, rad.life_lost, rad.rad_remaining),
        (3, 2, 1)
    );
    assert_eq!(apply_toxic_combat_damage(&mut p, &[1, 2]), 3);
    assert!(p.is_corrupted());
    assert!(!p.has_lethal_poison());

    let mut perm = PermanentCounterLedger::new(true);
    perm.add_counter(CounterKind::Stun, 1);
    perm.add_oil(2);
    assert!(matches!(
        perm.remove_oil(3),
        Err(CounterLedgerError::InsufficientOil { .. })
    ));
    let mut pm = BTreeMap::new();
    let _ = pm.insert(PlayerId(1), p);
    let mut om = BTreeMap::new();
    let _ = om.insert(ObjectId(1), perm);
    let pro = proliferate_subset(
        &mut pm,
        &[PlayerId(1), PlayerId(1)],
        &mut om,
        &[ObjectId(1)],
    );
    assert_eq!(pro.player_counters_added, 4);
    assert_eq!(pro.permanent_counters_added, 2);

    let stun_out = om.get_mut(&ObjectId(1)).unwrap().apply_untap_with_stun();
    assert!(stun_out.replaced_by_stun && stun_out.tapped && stun_out.stun_remaining == 1);
    "s10:counters_rad_stun_prolif".to_owned()
}

fn s11_devotion_domain_affinity_converge() -> String {
    let costs = vec![
        ManaCost::new(vec![
            ManaSymbol::Hybrid(Color::White, Color::Blue),
            ManaSymbol::Phyrexian(Color::White),
            ManaSymbol::Colored(Color::White),
        ]),
        ManaCost::new(vec![ManaSymbol::Generic(2), ManaSymbol::Colorless]),
    ];
    assert_eq!(devotion_to(&costs, &[Color::White, Color::Blue]), 3);
    assert_eq!(
        domain_count(&[
            BasicLandType::Plains,
            BasicLandType::Plains,
            BasicLandType::Island,
            BasicLandType::Swamp,
        ]),
        3
    );
    assert_eq!(affinity_generic_cost(5, 8), 0);
    assert_eq!(
        converge_colors_spent(&[Color::Red, Color::Red, Color::Green, Color::Blue]),
        3
    );
    "s11:devotion_domain_affinity".to_owned()
}

fn s12_dredge_surveil_explore_connive_manifest_dread() -> String {
    assert!(matches!(
        apply_dredge_draw_replacement(5, 4, ObjectId(1)),
        Err(DredgeError::InsufficientLibrary { .. })
    ));
    let dr = apply_dredge_draw_replacement(3, 3, ObjectId(1)).expect("dredge ok");
    assert_eq!(dr.milled_count, 3);
    let sv = resolve_surveil(&[ObjectId(1), ObjectId(2), ObjectId(3)], &[ObjectId(2)]);
    assert_eq!(sv.to_graveyard, vec![ObjectId(2)]);
    assert_eq!(sv.kept_on_top, vec![ObjectId(1), ObjectId(3)]);
    assert_eq!(
        resolve_explore(ObjectId(4), true, false).destination,
        ZoneKind::Hand
    );
    assert_eq!(
        resolve_explore(ObjectId(5), false, false).plus_one_counters_added,
        1
    );
    assert_eq!(
        resolve_connive(ObjectId(6), ObjectId(7), true).plus_one_counters_added,
        1
    );
    assert_eq!(
        resolve_manifest_dread([ObjectId(8), ObjectId(9)], false).manifested_card,
        ObjectId(9)
    );
    "s12:dredge_surveil_explore".to_owned()
}

fn s13_cycling_forecast_transmute_unearth_dash() -> String {
    let mut pool = single_color_pool(Color::Blue, 3);
    let cyc = activate_cycling(
        ObjectId(1),
        &ManaCost::new(vec![ManaSymbol::Generic(2)]),
        None,
        &mut pool,
    )
    .expect("cycle ok");
    assert!(cyc.draws_card);

    let mut fc = ForecastTracker::new();
    assert!(matches!(
        fc.activate(ObjectId(2), false),
        Err(AlternateHandError::ForecastRequiresUpkeep)
    ));
    fc.activate(ObjectId(2), true).expect("fc ok");
    assert!(matches!(
        fc.activate(ObjectId(2), true),
        Err(AlternateHandError::ForecastAlreadyUsedThisTurn { .. })
    ));
    fc.begin_turn(2);
    fc.activate(ObjectId(2), true).expect("fc turn 2");

    let mut tpool = single_color_pool(Color::Black, 3);
    assert!(matches!(
        activate_transmute(
            ObjectId(3),
            2,
            ObjectId(4),
            3,
            &ManaCost::new(vec![ManaSymbol::Generic(1)]),
            true,
            &mut tpool
        ),
        Err(AlternateHandError::TransmuteManaValueMismatch { .. })
    ));
    let _ = activate_transmute(
        ObjectId(3),
        2,
        ObjectId(4),
        2,
        &ManaCost::new(vec![ManaSymbol::Generic(1)]),
        true,
        &mut tpool,
    )
    .expect("transmute ok");

    let un = GraveyardBlitzState::new(ObjectId(5), GraveyardBlitzKind::Unearth, PlayerId(1));
    assert_eq!(
        un.leave_battlefield_destination(ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    let dash =
        activate_dash(&ManaCost::new(vec![ManaSymbol::Generic(1)]), &mut tpool).expect("dash ok");
    assert_eq!(dash.end_step_destination, ZoneKind::Hand);
    "s13:hand_graveyard_alts".to_owned()
}

fn s14_durability_regen_umbra_indestructible_and_multiblocker() -> String {
    let mut d = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 5,
        indestructible: true,
        regen_shields: 1,
        umbra_armors: 1,
    };
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::LethalDamage),
        SurvivalOutcome::SurvivedIndestructible
    );
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::ZeroOrLessToughness),
        SurvivalOutcome::PutIntoGraveyard
    );
    d.indestructible = false;
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::DestroyEffect),
        SurvivalOutcome::Regenerated
    );
    assert!(d.tap_state == TapState::Tapped && !d.in_combat && d.marked_damage == 0);
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::DestroyEffect),
        SurvivalOutcome::SavedByUmbraArmor
    );

    let slots = [
        BlockerDamageSlot {
            blocker_id: ObjectId(1),
            lethal_needed: 3,
        },
        BlockerDamageSlot {
            blocker_id: ObjectId(2),
            lethal_needed: 2,
        },
    ];
    assert!(matches!(
        validate_multiblocker_damage_assignment(5, true, &slots, &[2, 2], 1),
        Err(DamageAssignmentError::OrderViolation { .. })
    ));
    assert!(matches!(
        validate_multiblocker_damage_assignment(6, false, &slots, &[3, 2], 1),
        Err(DamageAssignmentError::TrampleRequired { .. })
    ));
    assert!(validate_multiblocker_damage_assignment(6, true, &slots, &[3, 2], 1).is_ok());
    "s14:durability_multiblocker".to_owned()
}

fn s15_bestow_reconfigure_living_weapon_for_mirrodin() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut bestow = BestowState::resolve_bestow(ObjectId(1), ObjectId(2), true, &mut reg);
    assert!(bestow.is_aura() && !bestow.is_creature());
    assert!(bestow.on_host_left_battlefield(&mut reg));
    assert!(bestow.is_creature());

    let ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    let mut rec = ReconfigureState::new(ObjectId(10));
    rec.attach(ctx, ObjectId(2), true, &mut reg)
        .expect("reconfig attach");
    assert!(!rec.is_creature());
    assert_eq!(rec.unattach(ctx, &mut reg).unwrap(), ObjectId(2));
    assert!(rec.is_creature());

    let lw = resolve_living_equipment_etb(
        LivingEquipmentKind::LivingWeapon,
        ObjectId(20),
        ObjectId(21),
        (4, 4),
        &mut reg,
    );
    assert!(lw.token_survives_sba);
    assert!(!living_equipment_token_survives_detach(
        LivingEquipmentKind::LivingWeapon,
        0
    ));
    assert!(living_equipment_token_survives_detach(
        LivingEquipmentKind::ForMirrodin,
        0
    ));
    "s15:bestow_reconfig_living_eq".to_owned()
}

fn s16_daybound_disturb_and_craft() -> String {
    let mut dn = DayNightController::new();
    assert_eq!(
        enter_daybound_or_nightbound(&mut dn, ObjectId(1), true),
        DayNightState::Night
    );
    assert!(matches!(
        DisturbPermanent::cast_from_graveyard(ObjectId(2), ZoneKind::Hand),
        Err(DisturbError::NotInGraveyard { .. })
    ));
    let dist = DisturbPermanent::cast_from_graveyard(ObjectId(2), ZoneKind::Graveyard).unwrap();
    assert_eq!(dist.route_destination(ZoneKind::Graveyard), ZoneKind::Exile);

    let mut dfc = DfcState::new(
        DfcFaceSpec::creature("Front", CardDefId("f".to_owned()), 2, 1, 2),
        DfcFaceSpec::creature("Back", CardDefId("b".to_owned()), 2, 4, 4),
    );
    let mats = [
        CraftMaterial {
            object_id: ObjectId(3),
            source_zone: ZoneKind::Battlefield,
            tag: "Artifact".to_owned(),
        },
        CraftMaterial {
            object_id: ObjectId(4),
            source_zone: ZoneKind::Graveyard,
            tag: "artifact".to_owned(),
        },
    ];
    assert!(matches!(
        resolve_craft_ability(ObjectId(5), &mut dfc, false, "Artifact", 2, &mats),
        Err(CraftError::NotSorcerySpeed { .. })
    ));
    let co = resolve_craft_ability(ObjectId(5), &mut dfc, true, "Artifact", 2, &mats).unwrap();
    assert_eq!(co.active_face, DfcFace::Back);
    assert_eq!(co.effective_mana_value, 2);
    "s16:daybound_disturb_craft".to_owned()
}

fn s17_lost_mine_all_branches_existing_graph() -> String {
    let mut d = DungeonProgressState::new();
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Cave Entrance")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Goblin Lair")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Storeroom")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    assert!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .completed
    );

    let mut d2 = DungeonProgressState::new();
    let _ = d2.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right);
    assert_eq!(
        d2.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Mine Tunnels")
    );
    assert_eq!(
        d2.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Fungi Cavern")
    );
    assert_eq!(
        d2.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    "s17:lost_mine_existing_graph".to_owned()
}

fn s18_tomb_and_mad_mage_dungeons() -> String {
    let mut tomb = DungeonProgressState::new();
    let _ = tomb.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    assert_eq!(
        tomb.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right)
            .room_entered,
        Some("Oubliette")
    );
    assert_eq!(
        tomb.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Left)
            .room_entered,
        Some("Cradle of the Death God")
    );
    assert!(
        tomb.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Left)
            .completed
    );
    "s18:tomb_of_annihilation".to_owned()
}

fn s19_ring_tempts_and_case_enchantment() -> String {
    let mut ring = RingTemptsState::new();
    assert_eq!(ring.tempt(Some(ObjectId(1))), 1);
    assert!(ring.bearer_is_legendary());
    assert!(ring.can_block_bearer(2, 2));
    assert!(!ring.can_block_bearer(3, 2));
    let _ = ring.tempt(Some(ObjectId(1)));
    let _ = ring.tempt(Some(ObjectId(1)));
    assert_eq!(ring.tempt(Some(ObjectId(1))), 4);
    assert_eq!(ring.tempt(Some(ObjectId(1))), 4);
    assert_eq!(ring.combat_damage_opponent_life_loss(), 3);
    assert!(ring.clear_bearer_if_matches(ObjectId(1)));
    assert_eq!(ring.combat_damage_opponent_life_loss(), 0);

    let mut case = CaseEnchantment::new("Case", "base", "solved");
    assert!(matches!(
        case.try_solve_at_end_step(false, true),
        Err(CaseError::NotControllersEndStep)
    ));
    assert!(!case.try_solve_at_end_step(true, false).unwrap());
    assert!(case.try_solve_at_end_step(true, true).unwrap());
    assert!(!case.try_solve_at_end_step(true, false).unwrap());
    assert_eq!(case.active_abilities(), vec!["base", "solved"]);
    "s19:ring_and_case".to_owned()
}

fn s20_split_second_and_phyrexian_mana() -> String {
    assert!(check_action_under_split_second(true, SplitSecondActionKind::CastSpell).is_err());
    assert!(
        check_action_under_split_second(true, SplitSecondActionKind::ActivatedAbility).is_err()
    );
    assert!(check_action_under_split_second(true, SplitSecondActionKind::ManaAbility).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::SpecialAction).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::TriggeredAbility).is_ok());

    let mut pool = single_color_pool(Color::Green, 1);
    let mut life = 1;
    let cost = ManaCost::new(vec![ManaSymbol::Phyrexian(Color::Green)]);
    assert!(matches!(
        pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayTwoLife]),
        Err(PhyrexianPaymentError::InsufficientLife { available: 1 })
    ));
    life = 4;
    let out = pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayTwoLife])
        .expect("phyrexian ok");
    assert_eq!((out.remaining_life, out.life_paid), (2, 2));
    "s20:split_second_phyrexian".to_owned()
}

fn s21_improvise_emerge_undaunted_and_assist() -> String {
    assert!(matches!(
        compute_improvise_cost(2, &[Color::Blue], &[ObjectId(1), ObjectId(1)]),
        Err(ImproviseError::DuplicateArtifact { .. })
    ));
    let imp = compute_improvise_cost(3, &[Color::Blue], &[ObjectId(1), ObjectId(2)]).unwrap();
    assert_eq!(imp.remaining_generic, 1);
    assert_eq!(
        compute_emerge_cost(6, &[Color::Blue], 4).remaining_generic,
        2
    );
    assert_eq!(compute_undaunted_cost(4, 3), 1);

    let mut assist = single_color_pool(Color::White, 2);
    let mut caster = single_color_pool(Color::Blue, 3);
    let out = resolve_assist_cost(5, 2, &mut assist, &mut caster).unwrap();
    assert_eq!(
        (out.assistant_paid, out.caster_paid, out.total_paid),
        (2, 3, 5)
    );
    "s21:improvise_emerge_assist".to_owned()
}

fn s22_face_up_payment_ward_and_reveal_on_leave() -> String {
    let mut perm = FaceDownPermanentState::new_face_down(
        ObjectId(1),
        CardDefId("disg".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    assert_eq!(face_down_ward_tax(&perm), 2);
    let mut short_pool = single_color_pool(Color::Red, 1);
    let cost = ManaCost::new(vec![ManaSymbol::Generic(2)]);
    assert!(matches!(
        turn_face_up_with_cost(&mut perm, &mut short_pool, &cost),
        Err(FaceUpPaymentError::Mana(_))
    ));
    assert!(perm.is_face_down);
    let rev = reveal_face_down_on_leave(&mut perm, ZoneKind::Graveyard);
    assert!(rev.was_revealed && rev.revealed_card_def == "disg");
    "s22:face_up_ward_reveal".to_owned()
}

fn s23_planned_exile_cast_with_mana() -> String {
    let mut ft = ExiledPlanCard::foretell(ObjectId(10), PlayerId(1), 1, 2);
    let mut short = single_color_pool(Color::White, 1);
    assert!(cast_planned_from_exile_with_mana(&mut ft, PlayerId(1), 2, false, &mut short).is_err());
    assert!(!ft.consumed);
    let mut enough = single_color_pool(Color::White, 2);
    assert_eq!(
        cast_planned_from_exile_with_mana(&mut ft, PlayerId(1), 2, false, &mut enough).unwrap(),
        2
    );
    assert!(ft.consumed && enough.total() == 0);
    "s23:foretell_atomic_mana".to_owned()
}

fn s24_madness_cast_and_decline() -> String {
    let mut m1 = MadnessState::discard_to_exile(ObjectId(1), PlayerId(1));
    let mut pool = single_color_pool(Color::Red, 1);
    let cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]);
    assert!(matches!(
        m1.cast(PlayerId(2), &mut pool, &cost),
        Err(MadnessError::NotOwner { .. })
    ));
    assert_eq!(
        m1.cast(PlayerId(1), &mut pool, &cost).unwrap(),
        ZoneKind::Stack
    );
    assert!(matches!(m1.decline(), Err(MadnessError::NotPending { .. })));
    let mut m2 = MadnessState::discard_to_exile(ObjectId(2), PlayerId(1));
    assert_eq!(m2.decline().unwrap(), ZoneKind::Graveyard);
    "s24:madness_cr702_35".to_owned()
}

fn s25_escape_atomic_fodder_and_mana() -> String {
    let mut gy = vec![ObjectId(1), ObjectId(2), ObjectId(3)];
    let mut pool = single_color_pool(Color::Black, 2);
    let cost = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Black),
        ManaSymbol::Colored(Color::Black),
    ]);
    assert!(matches!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            2,
            &cost,
            &mut pool,
            &mut gy,
            &[ObjectId(1), ObjectId(2)]
        ),
        Err(EscapeError::CannotExileSelf { .. })
    ));
    assert!(matches!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            2,
            &cost,
            &mut pool,
            &mut gy,
            &[ObjectId(2), ObjectId(2)]
        ),
        Err(EscapeError::DuplicateFodder { .. })
    ));
    let out = cast_with_escape(
        ObjectId(1),
        ZoneKind::Graveyard,
        2,
        &cost,
        &mut pool,
        &mut gy,
        &[ObjectId(2), ObjectId(3)],
    )
    .expect("escape ok");
    assert!(out.remaining_graveyard.is_empty());
    "s25:escape_cr702_138".to_owned()
}

fn s26_indirect_phasing_with_attachments() -> String {
    let mut host = PhasingState::new();
    let out = phase_out_with_attachments(&mut host, &[ObjectId(2), ObjectId(3)]);
    assert!(out.host_transition.phased_out);
    assert!(!out.host_transition.triggers_ltb && !out.host_transition.triggers_etb);
    assert_eq!(out.indirectly_phased_attachments.len(), 2);
    let back = phase_in_with_attachments(&mut host, &[ObjectId(2), ObjectId(3)]);
    assert!(!back.host_transition.phased_out);
    assert!(!back.host_transition.triggers_ltb && !back.host_transition.triggers_etb);
    "s26:indirect_phasing".to_owned()
}

fn s27_oblivion_ring_vs_banishing_light_ltb_before_etb() -> String {
    let mut oring =
        ExileBanishState::new(ObjectId(1), ObjectId(2), ExileBanishKind::LegacyTwoTrigger);
    let _ = oring.on_banisher_leaves();
    assert_eq!(oring.resolve_etb(), BanishTargetLocation::PermanentlyExiled);

    let mut blight = ExileBanishState::new(
        ObjectId(3),
        ObjectId(4),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    let _ = blight.on_banisher_leaves();
    assert_eq!(
        blight.resolve_etb(),
        BanishTargetLocation::StillOnBattlefield
    );

    let mut normal = ExileBanishState::new(
        ObjectId(5),
        ObjectId(6),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    assert_eq!(
        normal.resolve_etb(),
        BanishTargetLocation::ExiledUnderBanisher
    );
    assert_eq!(
        normal.on_banisher_leaves(),
        BanishTargetLocation::ReturnedToBattlefield
    );
    "s27:oring_vs_banishing_light".to_owned()
}

fn s28_pod_outcome_locks_cant_win_cant_lose_life_lock() -> String {
    let mut pod = PodOutcomeRules::with_players(&[(PlayerId(1), 40), (PlayerId(2), 40)]);
    pod.add_lock(PlayerId(1), OutcomeLockKind::LifeTotalCantChange);
    assert_eq!(pod.apply_life_change(PlayerId(1), -10), (40, false));
    pod.add_lock(PlayerId(2), OutcomeLockKind::CantLose);
    assert_eq!(
        pod.check_loss(PlayerId(2), true),
        OutcomeVerdict::BlockedByLock
    );
    assert_eq!(
        pod.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::BlockedByLock
    );
    pod.remove_lock(PlayerId(2), OutcomeLockKind::CantLose);
    assert_eq!(
        pod.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::PlayerWins(PlayerId(1))
    );
    pod.add_lock(PlayerId(1), OutcomeLockKind::CantWin);
    assert_eq!(
        pod.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::BlockedByLock
    );
    "s28:pod_outcome_locks".to_owned()
}

fn s29_pod_politics_coordinator_steal_and_cleanup() -> String {
    let mut pol = PodPoliticsCoordinator::new();
    pol.monarch.become_monarch(PlayerId(1));
    let _ = pol.initiative.take_initiative(PlayerId(1));
    pol.goad.goad_creature(ObjectId(99), PlayerId(1));
    let xfer = pol.on_combat_damage(PlayerId(2), PlayerId(1));
    assert!(xfer.monarch_stolen && xfer.monarch == Some(PlayerId(2)));
    assert_eq!(xfer.initiative_holder, Some(PlayerId(2)));
    pol.on_player_left_game(PlayerId(1), Some(PlayerId(3)));
    assert!(!pol.goad.is_goaded(ObjectId(99)));
    pol.on_player_left_game(PlayerId(2), Some(PlayerId(3)));
    assert_eq!(pol.monarch.current(), Some(PlayerId(3)));
    assert_eq!(pol.initiative.holder(), Some(PlayerId(3)));
    "s29:pod_politics_coord".to_owned()
}

fn s30_banding_single_member_and_empty_error() -> String {
    assert!(matches!(
        validate_attacking_band(&[]),
        Err(BandingError::EmptyBand)
    ));
    assert!(matches!(
        validate_blocking_band(&[]),
        Err(BandingError::EmptyBand)
    ));
    let solo = combat_creature(1, false, TapState::Untapped);
    assert!(validate_attacking_band(&[solo]).is_ok());
    "s30:banding_edges".to_owned()
}

fn s31_rad_zero_and_over_milled_clamping() -> String {
    let mut p = PlayerCounterLedger::new();
    p.add_rad(2);
    let out = p.resolve_rad_upkeep(5);
    assert_eq!(
        (
            out.cards_milled,
            out.life_lost,
            out.rad_removed,
            out.rad_remaining
        ),
        (2, 2, 2, 0)
    );
    "s31:rad_clamp".to_owned()
}

fn s32_stun_on_untapped_permanent_does_not_decrement() -> String {
    let mut perm = PermanentCounterLedger::new(false);
    perm.add_counter(CounterKind::Stun, 2);
    let out = perm.apply_untap_with_stun();
    assert!(!out.replaced_by_stun && out.stun_remaining == 2 && !out.tapped);
    "s32:stun_untapped".to_owned()
}

fn s33_serde_roundtrips_g213_models() -> String {
    let tracker = CommanderTracker::new();
    let rt: CommanderTracker =
        serde_json::from_str(&serde_json::to_string(&tracker).unwrap()).expect("tracker rt");
    assert_eq!(tracker, rt);

    let pol = PodPoliticsCoordinator::new();
    let pol_rt: PodPoliticsCoordinator =
        serde_json::from_str(&serde_json::to_string(&pol).unwrap()).expect("pol rt");
    assert_eq!(pol, pol_rt);

    let d = DungeonProgressState::new();
    let d_rt: DungeonProgressState =
        serde_json::from_str(&serde_json::to_string(&d).unwrap()).expect("dungeon rt");
    assert_eq!(d, d_rt);
    "s33:serde_rt".to_owned()
}

fn s34_reconfigure_self_and_timing_guards() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(5));
    let ctx_bad = ReconfigureContext {
        actor: PlayerId(2),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    assert!(rec.attach(ctx_bad, ObjectId(6), true, &mut reg).is_err());
    let ctx_ok = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    assert!(rec.attach(ctx_ok, ObjectId(5), true, &mut reg).is_err());
    assert!(rec.unattach(ctx_ok, &mut reg).is_err());
    "s34:reconfig_guards".to_owned()
}

fn s35_phyrexian_choice_count_mismatch() -> String {
    let mut pool = single_color_pool(Color::White, 1);
    let mut life = 20;
    let cost = ManaCost::new(vec![
        ManaSymbol::Phyrexian(Color::White),
        ManaSymbol::Phyrexian(Color::White),
    ]);
    assert!(matches!(
        pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayMana]),
        Err(PhyrexianPaymentError::ChoiceCountMismatch {
            expected: 2,
            provided: 1
        })
    ));
    assert_eq!(life, 20);
    "s35:phyrexian_mismatch".to_owned()
}

fn s36_undercity_stash_through_initiative_state() -> String {
    let mut init = RulesInitiativeState::new();
    assert_eq!(
        init.take_initiative(PlayerId(1)),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(
        init.advance_room(PlayerId(1)),
        Some(RulesUndercityRoom::Forge)
    );
    assert_eq!(
        init.advance_room(PlayerId(1)),
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        init.advance_room(PlayerId(1)),
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        init.advance_room(PlayerId(1)),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(init.advance_room(PlayerId(1)), None);
    assert_eq!(init.completed_runs(PlayerId(1)), 1);
    "s36:undercity_full_run".to_owned()
}

#[test]
fn g213_1_commander_g166_g169_edges_suite() {
    type ScenarioFn = (&'static str, fn() -> String);
    let scenarios: &[ScenarioFn] = &[
        ("s01", s01_undercity_stash_routes_to_catacombs),
        ("s02", s02_commander_deck_and_pair_validation),
        ("s03", s03_commander_tax_and_lethal_damage),
        ("s04", s04_monarch_initiative_and_goad_lifecycle),
        ("s05", s05_banding_attack_block_and_damage_distribution),
        ("s06", s06_rampage_provoke_and_lure),
        ("s07", s07_splice_keeps_card_in_hand_and_atomic_mana),
        ("s08", s08_cipher_soulbond_and_conspire),
        (
            "s09",
            s09_zone_predicates_delirium_descend_threshold_metalcraft,
        ),
        ("s10", s10_player_counters_rad_stun_oil_proliferate_toxic),
        ("s11", s11_devotion_domain_affinity_converge),
        ("s12", s12_dredge_surveil_explore_connive_manifest_dread),
        ("s13", s13_cycling_forecast_transmute_unearth_dash),
        (
            "s14",
            s14_durability_regen_umbra_indestructible_and_multiblocker,
        ),
        ("s15", s15_bestow_reconfigure_living_weapon_for_mirrodin),
        ("s16", s16_daybound_disturb_and_craft),
        ("s17", s17_lost_mine_all_branches_existing_graph),
        ("s18", s18_tomb_and_mad_mage_dungeons),
        ("s19", s19_ring_tempts_and_case_enchantment),
        ("s20", s20_split_second_and_phyrexian_mana),
        ("s21", s21_improvise_emerge_undaunted_and_assist),
        ("s22", s22_face_up_payment_ward_and_reveal_on_leave),
        ("s23", s23_planned_exile_cast_with_mana),
        ("s24", s24_madness_cast_and_decline),
        ("s25", s25_escape_atomic_fodder_and_mana),
        ("s26", s26_indirect_phasing_with_attachments),
        ("s27", s27_oblivion_ring_vs_banishing_light_ltb_before_etb),
        ("s28", s28_pod_outcome_locks_cant_win_cant_lose_life_lock),
        ("s29", s29_pod_politics_coordinator_steal_and_cleanup),
        ("s30", s30_banding_single_member_and_empty_error),
        ("s31", s31_rad_zero_and_over_milled_clamping),
        ("s32", s32_stun_on_untapped_permanent_does_not_decrement),
        ("s33", s33_serde_roundtrips_g213_models),
        ("s34", s34_reconfigure_self_and_timing_guards),
        ("s35", s35_phyrexian_choice_count_mismatch),
        ("s36", s36_undercity_stash_through_initiative_state),
    ];

    let mut digest = FNV_OFFSET_BASIS;
    for (id, func) in scenarios {
        let label = func();
        digest = fnv1a_hash_str(digest, id);
        digest = fnv1a_hash_str(digest, &label);
    }

    println!(
        "G213_1_DIGEST=0x{digest:016x} SCENARIOS={}",
        scenarios.len()
    );
    assert_eq!(scenarios.len(), 36);
    assert_eq!(digest, 0x91cc_9f9c_7e18_8658);
}
