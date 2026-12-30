#![forbid(unsafe_code)]

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    BandingError, CardTypeKind, CipherEncodedSpell, Color, ColorIdentity, ConspireError,
    CounterKind, CounterLedgerError, GraveyardCardRecord, KeywordAbility, LureError, ManaCost,
    ManaPool, ManaSymbol, ObjectId, PermanentCounterLedger, PlayerCounterLedger, PlayerId,
    SoulbondPair, SpliceError, TapState, WaveLCombatCreature, apply_provoke,
    apply_toxic_combat_damage, distribute_band_damage, evaluate_rampage_bonus,
    evaluate_zone_predicates, proliferate_subset, resolve_conspire, splice_onto_spell,
    validate_attacking_band, validate_blocking_band, validate_lure_blocks,
};
use std::collections::BTreeMap;

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

fn creature(id: u64, ctrl: u32, banding: bool, tap_state: TapState) -> WaveLCombatCreature {
    WaveLCombatCreature {
        object_id: o(id),
        controller: p(ctrl),
        power: 2,
        toughness: 2,
        banding,
        rampage: 0,
        provoke: false,
        lure: false,
        tap_state,
        must_block_target: None,
    }
}

fn ci_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().fold(ColorIdentity::EMPTY, |acc, &c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn pool_of(w: u32, u: u32, b: u32, r: u32, g: u32, c: u32) -> ManaPool {
    ManaPool {
        white: w,
        blue: u,
        black: b,
        red: r,
        green: g,
        colorless: c,
    }
}

fn run_all_64_scenarios() -> Vec<String> {
    let mut log = Vec::with_capacity(64);

    // ========================================================================
    // Subsystem 1: Banding, Rampage, Provoke & Lure (B01-B16)
    // ========================================================================
    {
        let b1 = creature(1, 1, true, TapState::Untapped);
        let b2 = creature(2, 1, true, TapState::Untapped);
        let nb1 = creature(3, 1, false, TapState::Untapped);
        let nb2 = creature(4, 1, false, TapState::Untapped);

        // B01: Empty attacking band rejected
        assert_eq!(validate_attacking_band(&[]), Err(BandingError::EmptyBand));
        log.push("B01:ok".to_owned());

        // B02: Single non-banding attacker is valid
        assert!(validate_attacking_band(std::slice::from_ref(&nb1)).is_ok());
        log.push("B02:ok".to_owned());

        // B03: Banding + one non-banding attacker is legal (CR 702.22c)
        assert!(validate_attacking_band(&[b1.clone(), nb1.clone()]).is_ok());
        log.push("B03:ok".to_owned());

        // B04: Multiple banding + one non-banding attacker is legal
        assert!(validate_attacking_band(&[b1.clone(), b2.clone(), nb1.clone()]).is_ok());
        log.push("B04:ok".to_owned());

        // B05: Banding + two non-banding attackers rejected
        assert_eq!(
            validate_attacking_band(&[b1.clone(), nb1.clone(), nb2.clone()]),
            Err(BandingError::TooManyNonBandingAttackers {
                non_banding_count: 2
            })
        );
        log.push("B05:ok".to_owned());

        // B06: Blocking band with Banding grants defender damage override (CR 702.22j)
        assert_eq!(validate_blocking_band(&[b1.clone(), nb1.clone()]), Ok(true));
        log.push("B06:ok".to_owned());

        // B07: Blocking group without Banding leaves attacker controlling damage
        assert_eq!(
            validate_blocking_band(&[nb1.clone(), nb2.clone()]),
            Ok(false)
        );
        log.push("B07:ok".to_owned());

        // B08: Attacker blocked from overriding when defender has Banding
        assert_eq!(
            distribute_band_damage(4, &[b1.clone(), nb1.clone()], true, false, &[(o(1), 4)]),
            Err(BandingError::DefenderControlsDistribution)
        );
        log.push("B08:ok".to_owned());

        // B09: Defender overrides damage distribution across band
        let d9 = distribute_band_damage(
            4,
            &[b1.clone(), nb1.clone()],
            true,
            true,
            &[(o(1), 3), (o(3), 1)],
        )
        .expect("defender override");
        assert_eq!(d9.get(&o(1)), Some(&3));
        assert_eq!(d9.get(&o(3)), Some(&1));
        log.push("B09:ok".to_owned());

        // B10: Damage sum mismatch rejected
        assert_eq!(
            distribute_band_damage(4, &[b1.clone(), nb1.clone()], true, true, &[(o(1), 2)]),
            Err(BandingError::DamageSumMismatch {
                expected: 4,
                assigned: 2
            })
        );
        log.push("B10:ok".to_owned());

        // B11: Damage to non-band creature rejected
        assert_eq!(
            distribute_band_damage(2, std::slice::from_ref(&b1), false, false, &[(o(99), 2)]),
            Err(BandingError::NonMemberTarget { object_id: o(99) })
        );
        log.push("B11:ok".to_owned());

        // B12: Rampage 2 with 0 or 1 blocker grants +0/+0
        assert_eq!(evaluate_rampage_bonus(2, 0), (0, 0));
        assert_eq!(evaluate_rampage_bonus(2, 1), (0, 0));
        log.push("B12:ok".to_owned());

        // B13: Rampage 2 with 3 blockers grants +4/+4
        assert_eq!(evaluate_rampage_bonus(2, 3), (4, 4));
        log.push("B13:ok".to_owned());

        // B14: Provoke untaps tapped target and records must-block
        let mut target = creature(20, 2, false, TapState::Tapped);
        let untapped = apply_provoke(o(10), &mut target);
        assert!(untapped);
        assert_eq!(target.tap_state, TapState::Untapped);
        assert_eq!(target.must_block_target, Some(o(10)));
        log.push("B14:ok".to_owned());

        // B15: Lure passes when all able blockers block the Lure attacker
        assert!(
            validate_lure_blocks(
                o(30),
                true,
                &[o(40), o(41)],
                &[(o(40), o(30)), (o(41), o(30))]
            )
            .is_ok()
        );
        log.push("B15:ok".to_owned());

        // B16: Lure rejects when an able blocker fails to block the Lure attacker
        assert_eq!(
            validate_lure_blocks(o(30), true, &[o(40), o(41)], &[(o(40), o(30))]),
            Err(LureError::RequiredBlockerMissing {
                blocker_id: o(41),
                attacker_id: o(30),
            })
        );
        log.push("B16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 2: Splice, Cipher, Soulbond & Conspire (S01-S16)
    // ========================================================================
    {
        let base_cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]);
        let splice_cost = ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Red),
        ]);

        // S01: Splice onto matching Arcane subtype pays combined cost and keeps card in hand
        let mut sp1 = pool_of(0, 0, 0, 2, 0, 1);
        let s1 = splice_onto_spell(
            &base_cost,
            &["Arcane"],
            "Arcane",
            &splice_cost,
            o(101),
            &mut sp1,
        )
        .expect("splice arcane");
        assert!(s1.card_remained_in_hand);
        assert_eq!(s1.total_mana_value, 3);
        assert_eq!(sp1.total(), 0);
        log.push("S01:ok".to_owned());

        // S02: Splice onto non-matching subtype rejected without spending mana
        let mut sp2 = pool_of(0, 0, 0, 3, 0, 3);
        assert_eq!(
            splice_onto_spell(
                &base_cost,
                &["Sorcery"],
                "Arcane",
                &splice_cost,
                o(101),
                &mut sp2
            ),
            Err(SpliceError::SubtypeMismatch {
                required: "Arcane".to_owned()
            })
        );
        assert_eq!(sp2.total(), 6);
        log.push("S02:ok".to_owned());

        // S03: Splice fails atomically when mana pool is insufficient
        let mut sp3 = pool_of(0, 0, 0, 1, 0, 1);
        assert_eq!(
            splice_onto_spell(
                &base_cost,
                &["Instant"],
                "Instant",
                &splice_cost,
                o(102),
                &mut sp3
            ),
            Err(SpliceError::InsufficientMana {
                total_mana_value: 3
            })
        );
        assert_eq!(sp3.total(), 2);
        log.push("S03:ok".to_owned());

        // S04: Cipher encode on exiled spell starts with 0 copies cast
        let mut cipher = CipherEncodedSpell::new_exiled(o(110));
        cipher.encode_on(o(111));
        assert_eq!(cipher.encoded_on, Some(o(111)));
        assert_eq!(cipher.copies_cast, 0);
        log.push("S04:ok".to_owned());

        // S05: Combat damage from encoded creature triggers free Cipher copy
        assert!(cipher.on_combat_damage_to_player(o(111)));
        assert_eq!(cipher.copies_cast, 1);
        log.push("S05:ok".to_owned());

        // S06: Combat damage from non-encoded creature does not trigger Cipher copy
        assert!(!cipher.on_combat_damage_to_player(o(112)));
        assert_eq!(cipher.copies_cast, 1);
        log.push("S06:ok".to_owned());

        // S07: Host leaving battlefield unlinks Cipher encoding
        assert!(cipher.on_host_left_battlefield(o(111)));
        assert_eq!(cipher.encoded_on, None);
        assert!(!cipher.on_combat_damage_to_player(o(111)));
        log.push("S07:ok".to_owned());

        // S08: Soulbond pairs two unpaired distinct creatures
        let mut pair = SoulbondPair::try_pair(
            o(120),
            o(121),
            false,
            false,
            1,
            1,
            vec![KeywordAbility::FirstStrike],
        )
        .expect("soulbond pair");
        assert!(pair.active);
        assert_eq!(pair.active_stat_bonus(o(120)), (1, 1));
        assert_eq!(pair.active_stat_bonus(o(121)), (1, 1));
        log.push("S08:ok".to_owned());

        // S09: Soulbond rejects pairing a creature with itself
        assert!(SoulbondPair::try_pair(o(120), o(120), false, false, 1, 1, vec![]).is_none());
        log.push("S09:ok".to_owned());

        // S10: Soulbond rejects pairing when either creature is already paired
        assert!(SoulbondPair::try_pair(o(120), o(121), true, false, 1, 1, vec![]).is_none());
        assert!(SoulbondPair::try_pair(o(120), o(121), false, true, 1, 1, vec![]).is_none());
        log.push("S10:ok".to_owned());

        // S11: Soulbond unpairs cleanly when either member leaves
        assert!(pair.on_member_departed(o(121)));
        assert!(!pair.active);
        assert_eq!(pair.active_stat_bonus(o(120)), (0, 0));
        log.push("S11:ok".to_owned());

        // S12: Non-member departing does not break active Soulbond
        let mut pair2 = SoulbondPair::try_pair(o(122), o(123), false, false, 2, 0, vec![])
            .expect("soulbond pair 2");
        assert!(!pair2.on_member_departed(o(999)));
        assert!(pair2.active);
        log.push("S12:ok".to_owned());

        // S13: Conspire succeeds with 2 untapped creatures sharing a color with spell
        let c13 = resolve_conspire(
            o(130),
            ci_of(&[Color::Red, Color::Green]),
            &[
                (o(131), ci_of(&[Color::Red]), false),
                (o(132), ci_of(&[Color::Green]), false),
            ],
        )
        .expect("conspire ok");
        assert_eq!(c13.stack_copies_created, 1);
        assert_eq!(c13.tapped_creatures, [o(131), o(132)]);
        log.push("S13:ok".to_owned());

        // S14: Conspire skips tapped creatures and off-color creatures
        let c14 = resolve_conspire(
            o(130),
            ci_of(&[Color::White]),
            &[
                (o(131), ci_of(&[Color::White]), true),
                (o(132), ci_of(&[Color::Blue]), false),
                (o(133), ci_of(&[Color::White]), false),
                (o(134), ci_of(&[Color::White, Color::Black]), false),
            ],
        )
        .expect("conspire skip");
        assert_eq!(c14.tapped_creatures, [o(133), o(134)]);
        log.push("S14:ok".to_owned());

        // S15: Conspire fails with only 1 valid creature
        assert_eq!(
            resolve_conspire(
                o(130),
                ci_of(&[Color::Black]),
                &[(o(131), ci_of(&[Color::Black]), false)],
            ),
            Err(ConspireError::InsufficientCreatures { valid: 1 })
        );
        log.push("S15:ok".to_owned());

        // S16: Conspire deduplicates repeated creature IDs
        assert_eq!(
            resolve_conspire(
                o(130),
                ci_of(&[Color::Green]),
                &[
                    (o(131), ci_of(&[Color::Green]), false),
                    (o(131), ci_of(&[Color::Green]), false),
                ],
            ),
            Err(ConspireError::InsufficientCreatures { valid: 1 })
        );
        log.push("S16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 3: Delirium, Threshold, Descend 4/8 & Metalcraft (Z01-Z16)
    // ========================================================================
    {
        let card = |id: u64, types: Vec<CardTypeKind>| GraveyardCardRecord {
            object_id: o(id),
            types,
        };

        // Z01: Empty graveyard & 0 artifacts -> all false
        let z1 = evaluate_zone_predicates(&[], 0);
        assert!(
            !z1.delirium()
                && !z1.threshold()
                && !z1.descend_4()
                && !z1.descend_8()
                && !z1.metalcraft()
        );
        log.push("Z01:ok".to_owned());

        // Z02: 3 distinct types -> no Delirium
        let gy2 = vec![
            card(1, vec![CardTypeKind::Creature]),
            card(2, vec![CardTypeKind::Instant]),
            card(3, vec![CardTypeKind::Sorcery]),
        ];
        assert!(!evaluate_zone_predicates(&gy2, 0).delirium());
        log.push("Z02:ok".to_owned());

        // Z03: 4 distinct types -> Delirium active
        let mut gy3 = gy2.clone();
        gy3.push(card(4, vec![CardTypeKind::Land]));
        let z3 = evaluate_zone_predicates(&gy3, 0);
        assert!(z3.delirium());
        assert_eq!(z3.distinct_card_types, 4);
        log.push("Z03:ok".to_owned());

        // Z04: Multi-type Artifact Creature counts both types toward Delirium
        let gy4 = vec![
            card(1, vec![CardTypeKind::Artifact, CardTypeKind::Creature]),
            card(2, vec![CardTypeKind::Enchantment, CardTypeKind::Land]),
        ];
        let z4 = evaluate_zone_predicates(&gy4, 0);
        assert!(z4.delirium());
        assert_eq!(z4.distinct_card_types, 4);
        assert_eq!(z4.permanent_card_count, 2);
        log.push("Z04:ok".to_owned());

        // Z05: Kindred Instant counts both types for Delirium, NOT permanent for Descend
        let gy5 = vec![card(1, vec![CardTypeKind::Kindred, CardTypeKind::Instant])];
        let z5 = evaluate_zone_predicates(&gy5, 0);
        assert_eq!(z5.distinct_card_types, 2);
        assert_eq!(z5.permanent_card_count, 0);
        log.push("Z05:ok".to_owned());

        // Z06: 6 cards in graveyard -> Threshold false
        let gy6: Vec<_> = (1..=6)
            .map(|i| card(i, vec![CardTypeKind::Instant]))
            .collect();
        assert!(!evaluate_zone_predicates(&gy6, 0).threshold());
        log.push("Z06:ok".to_owned());

        // Z07: 7 cards in graveyard -> Threshold true
        let mut gy7 = gy6.clone();
        gy7.push(card(7, vec![CardTypeKind::Sorcery]));
        assert!(evaluate_zone_predicates(&gy7, 0).threshold());
        log.push("Z07:ok".to_owned());

        // Z08: 7 instants/sorceries trigger Threshold but NOT Descend 4
        let z8 = evaluate_zone_predicates(&gy7, 0);
        assert!(z8.threshold());
        assert!(!z8.descend_4());
        log.push("Z08:ok".to_owned());

        // Z09: 3 permanents -> Descend 4 false
        let gy9: Vec<_> = (1..=3)
            .map(|i| card(i, vec![CardTypeKind::Creature]))
            .collect();
        assert!(!evaluate_zone_predicates(&gy9, 0).descend_4());
        log.push("Z09:ok".to_owned());

        // Z10: 4 permanents -> Descend 4 true, Descend 8 false
        let gy10: Vec<_> = (1..=4)
            .map(|i| card(i, vec![CardTypeKind::Creature]))
            .collect();
        let z10 = evaluate_zone_predicates(&gy10, 0);
        assert!(z10.descend_4() && !z10.descend_8());
        log.push("Z10:ok".to_owned());

        // Z11: 8 permanents including Battle/Planeswalker -> Descend 8 true
        let mut gy11 = gy10.clone();
        gy11.push(card(5, vec![CardTypeKind::Battle]));
        gy11.push(card(6, vec![CardTypeKind::Planeswalker]));
        gy11.push(card(7, vec![CardTypeKind::Enchantment]));
        gy11.push(card(8, vec![CardTypeKind::Land]));
        let z11 = evaluate_zone_predicates(&gy11, 0);
        assert!(z11.descend_8() && z11.descend_4() && z11.threshold() && z11.delirium());
        log.push("Z11:ok".to_owned());

        // Z12: Metalcraft false at 0, 1, 2 artifacts
        assert!(!evaluate_zone_predicates(&[], 0).metalcraft());
        assert!(!evaluate_zone_predicates(&[], 1).metalcraft());
        assert!(!evaluate_zone_predicates(&[], 2).metalcraft());
        log.push("Z12:ok".to_owned());

        // Z13: Metalcraft true at 3+ artifacts
        assert!(evaluate_zone_predicates(&[], 3).metalcraft());
        assert!(evaluate_zone_predicates(&[], 5).metalcraft());
        log.push("Z13:ok".to_owned());

        // Z14: Multi-type permanent card counts only ONCE toward Descend
        let gy14 = vec![
            card(1, vec![CardTypeKind::Artifact, CardTypeKind::Creature]),
            card(2, vec![CardTypeKind::Enchantment, CardTypeKind::Creature]),
        ];
        assert_eq!(evaluate_zone_predicates(&gy14, 0).permanent_card_count, 2);
        log.push("Z14:ok".to_owned());

        // Z15: Duplicate card types across 5 creatures give distinct_card_types == 1
        let gy15: Vec<_> = (1..=5)
            .map(|i| card(i, vec![CardTypeKind::Creature]))
            .collect();
        let z15 = evaluate_zone_predicates(&gy15, 0);
        assert_eq!(z15.distinct_card_types, 1);
        assert!(!z15.delirium());
        log.push("Z15:ok".to_owned());

        // Z16: Combined report serde round-trip holds exact flags
        let json = serde_json::to_string(&z11).expect("serialize report");
        let back: ef_mtg_rules::ZonePredicateReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(z11, back);
        log.push("Z16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 4: Energy, Experience, Rad, Stun, Oil, Proliferate, Toxic
    //              (C01-C16)
    // ========================================================================
    {
        let mut pl = PlayerCounterLedger::new();

        // C01: Energy gain and spend
        pl.gain_energy(4);
        assert!(pl.spend_energy(3).is_ok());
        assert_eq!(pl.energy, 1);
        log.push("C01:ok".to_owned());

        // C02: Energy spend fails atomically when short
        assert_eq!(
            pl.spend_energy(2),
            Err(CounterLedgerError::InsufficientEnergy {
                required: 2,
                available: 1
            })
        );
        assert_eq!(pl.energy, 1);
        log.push("C02:ok".to_owned());

        // C03: Experience counters accumulate cleanly
        pl.gain_experience(2);
        pl.gain_experience(3);
        assert_eq!(pl.experience, 5);
        log.push("C03:ok".to_owned());

        // C04: Rad upkeep mills `rad` cards and decays per nonland
        pl.add_rad(4);
        let rad4 = pl.resolve_rad_upkeep(3);
        assert_eq!(rad4.cards_milled, 4);
        assert_eq!(rad4.life_lost, 3);
        assert_eq!(rad4.rad_removed, 3);
        assert_eq!(rad4.rad_remaining, 1);
        log.push("C04:ok".to_owned());

        // C05: Rad upkeep with 0 nonlands removes 0 rad counters
        let rad5 = pl.resolve_rad_upkeep(0);
        assert_eq!(rad5.life_lost, 0);
        assert_eq!(rad5.rad_remaining, 1);
        log.push("C05:ok".to_owned());

        // C06: Stun counter replaces untap step (CR 122.1d)
        let mut perm = PermanentCounterLedger::new(true);
        perm.add_counter(CounterKind::Stun, 2);
        let u6 = perm.apply_untap_with_stun();
        assert!(u6.replaced_by_stun && u6.tapped && u6.stun_remaining == 1);
        log.push("C06:ok".to_owned());

        // C07: Second untap removes final stun counter while staying tapped
        let u7 = perm.apply_untap_with_stun();
        assert!(u7.replaced_by_stun && u7.tapped && u7.stun_remaining == 0);
        log.push("C07:ok".to_owned());

        // C08: Third untap actually untaps the permanent
        let u8 = perm.apply_untap_with_stun();
        assert!(!u8.replaced_by_stun && !u8.tapped);
        log.push("C08:ok".to_owned());

        // C09: Oil counters add and spend atomically
        perm.add_oil(3);
        assert!(perm.remove_oil(2).is_ok());
        assert_eq!(perm.oil, 1);
        assert_eq!(
            perm.remove_oil(2),
            Err(CounterLedgerError::InsufficientOil {
                required: 2,
                available: 1
            })
        );
        log.push("C09:ok".to_owned());

        // C10: Proliferate adds +1 only to existing counter kinds on chosen players/permanents
        let mut players = BTreeMap::new();
        let mut p1 = PlayerCounterLedger {
            energy: 2,
            experience: 0,
            rad: 1,
            poison: 2,
        };
        let p2 = PlayerCounterLedger {
            energy: 5,
            experience: 1,
            rad: 0,
            poison: 0,
        };
        let _ = players.insert(p(1), p1);
        let _ = players.insert(p(2), p2);

        let mut perms = BTreeMap::new();
        let mut pm1 = PermanentCounterLedger::new(false);
        pm1.add_counter(CounterKind::PlusOnePlusOne, 1);
        pm1.add_oil(2);
        let pm2 = PermanentCounterLedger::new(false);
        let _ = perms.insert(o(1), pm1);
        let _ = perms.insert(o(2), pm2);

        let prol = proliferate_subset(&mut players, &[p(1)], &mut perms, &[o(1)]);
        assert_eq!(prol.player_counters_added, 3); // energy, rad, poison (NOT experience=0)
        assert_eq!(prol.permanent_counters_added, 2); // +1/+1, oil
        assert_eq!(players[&p(1)].experience, 0);
        assert_eq!(players[&p(2)].energy, 5); // unchosen player untouched
        log.push("C10:ok".to_owned());

        // C11: Proliferate deduplicates repeated target IDs
        let prol_dup = proliferate_subset(&mut players, &[p(1), p(1)], &mut perms, &[o(1), o(1)]);
        assert_eq!(prol_dup.player_counters_added, 3);
        assert_eq!(prol_dup.permanent_counters_added, 2);
        log.push("C11:ok".to_owned());

        // C12: Corrupted inactive below 3 poison
        p1.poison = 2;
        assert!(!p1.is_corrupted());
        log.push("C12:ok".to_owned());

        // C13: Corrupted active at 3 poison
        p1.poison = 3;
        assert!(p1.is_corrupted());
        log.push("C13:ok".to_owned());

        // C14: Toxic combat damage adds poison additively
        let mut tp = PlayerCounterLedger::new();
        let added = apply_toxic_combat_damage(&mut tp, &[1, 2, 1]);
        assert_eq!(added, 4);
        assert_eq!(tp.poison, 4);
        assert!(tp.is_corrupted());
        log.push("C14:ok".to_owned());

        // C15: Lethal poison check triggers at 10+ (CR 704.5c)
        assert!(!tp.has_lethal_poison());
        let _ = apply_toxic_combat_damage(&mut tp, &[6]);
        assert!(tp.has_lethal_poison());
        log.push("C15:ok".to_owned());

        // C16: Counter ledger zero-amount add is a safe no-op
        let mut zpm = PermanentCounterLedger::new(false);
        zpm.add_counter(CounterKind::Charge, 0);
        assert_eq!(zpm.count(CounterKind::Charge), 0);
        assert_eq!(zpm.proliferate(), 0);
        log.push("C16:ok".to_owned());
    }

    log
}

#[test]
fn wave_l_64_parity_scenarios_are_deterministic() {
    let run_a = run_all_64_scenarios();
    let run_b = run_all_64_scenarios();
    assert_eq!(run_a.len(), 64);
    assert_eq!(run_a, run_b);

    let digest_a = fnv1a_64_str(&run_a.join("\n"));
    let digest_b = fnv1a_64_str(&run_b.join("\n"));
    assert_eq!(digest_a, digest_b);
    println!(
        "G166_2_STATS total={} passed={} failed=0 digest={digest_a:016x}",
        run_a.len(),
        run_a.len()
    );
}

#[test]
fn wave_l_serde_roundtrips_and_negative_diagnostics() {
    let mut pl = PlayerCounterLedger::new();
    pl.gain_energy(3);
    pl.add_rad(2);
    let json = serde_json::to_string(&pl).expect("serialize ledger");
    let back: PlayerCounterLedger = serde_json::from_str(&json).expect("deserialize ledger");
    assert_eq!(pl, back);

    let mut pm = PermanentCounterLedger::new(true);
    pm.add_counter(CounterKind::Stun, 1);
    pm.add_oil(4);
    let pm_json = serde_json::to_string(&pm).expect("serialize perm ledger");
    let pm_back: PermanentCounterLedger =
        serde_json::from_str(&pm_json).expect("deserialize perm ledger");
    assert_eq!(pm, pm_back);
}
