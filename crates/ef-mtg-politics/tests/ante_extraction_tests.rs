use ef_mtg_politics::ante_extraction::{
    model_learned_design_transition, model_pod_escrow_conservation,
    model_starter_protected_settlement,
};
use ef_mtg_politics::{
    AnteEscrowSession, AnteExtractionError, AssetTransferKind, BPS_SCALE, CardAsset, DealTerms,
    EscrowSessionStatus, ExtractionOutcome, FacetingDesignId, FacetingDesignRecord, GoadTracker,
    InitiativeState, LearnedDesignVault, MAX_POD_SEATS, MonarchState, PodPoliticsContext,
    PodSettlementOutcome, PoliticsBoard, RawGemLot, RedactedHiddenDealView, RedactedZoneView,
    SeatInventory, StarterDeckProtection, TreatyWagerStatus, WagerEnforcementKind,
    WagerEnforcementMode, compute_broker_fee_units,
};
use ef_mtg_rules::{FormatRules, GameState, ObjectId, PlayerId, ZoneContents, ZoneId, ZoneKind};

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const P4: PlayerId = PlayerId(4);
const P5: PlayerId = PlayerId(5);

fn build_four_player_session(enforcement: WagerEnforcementMode) -> AnteEscrowSession {
    let mut session = AnteEscrowSession::new(700, enforcement);

    for (idx, seat) in [P1, P2, P3, P4].into_iter().enumerate() {
        let base = (idx as u64 + 1) * 100;
        let mut inv = SeatInventory::new(seat);
        // One starter-protected card per seat.
        inv.add_card(CardAsset::new(
            base + 1,
            format!("starter_anchor_{idx}"),
            true,
            Some(format!("starter_deck_{idx}")),
        ))
        .expect("starter card");
        // Two tradable non-starter cards per seat.
        inv.add_card(CardAsset::new(
            base + 2,
            format!("trade_a_{idx}"),
            false,
            None,
        ))
        .expect("trade a");
        inv.add_card(CardAsset::new(
            base + 3,
            format!("trade_b_{idx}"),
            false,
            None,
        ))
        .expect("trade b");
        // One extracted gem lot and one unextracted raw gem lot per seat.
        inv.add_gem_lot(RawGemLot::new_extracted(base + 50, "ruby", 100))
            .expect("extracted lot");
        inv.add_gem_lot(RawGemLot::new_unextracted(base + 51, "sapphire", 250))
            .expect("unextracted lot");

        session.add_seat(inv).expect("add seat");
        session
            .register_starter_deck(seat, format!("starter_deck_{idx}"), [base + 1])
            .expect("register starter deck");
        let _ = session.learn_design(
            seat,
            FacetingDesignRecord::new(
                FacetingDesignId(base + 90),
                format!("cut_{idx}"),
                idx % 2 == 1,
                1,
            ),
        );
    }

    session
}

#[test]
fn starter_deck_protection_blocks_all_transfer_vectors() {
    let mut prot = StarterDeckProtection::new();
    assert_eq!(
        prot.register_starter_deck(P1, "", [1]),
        Err(AnteExtractionError::InvalidStarterDeck {
            deck_id: String::new()
        })
    );
    assert_eq!(
        prot.register_starter_deck(P1, "deck_empty", []),
        Err(AnteExtractionError::InvalidStarterDeck {
            deck_id: "deck_empty".to_owned()
        })
    );

    prot.register_starter_deck(P1, "starter_alpha", [10, 11])
        .expect("register starter deck");
    assert!(prot.has_legal_starter_deck(P1));
    assert!(!prot.has_legal_starter_deck(P2));
    assert_eq!(prot.protected_card_count(), 2);
    assert_eq!(prot.protected_deck_count(), 1);

    let by_flag = CardAsset::new(99, "anchor", true, None);
    let by_id = CardAsset::new(10, "land", false, None);
    let by_deck = CardAsset::new(12, "sol_ring", false, Some("starter_alpha".to_owned()));
    let tradable = CardAsset::new(50, "mythic", false, Some("side_deck".to_owned()));

    for action in [
        AssetTransferKind::AnteWager,
        AssetTransferKind::Trade,
        AssetTransferKind::ExtractionLoss,
        AssetTransferKind::BetrayalForfeit,
        AssetTransferKind::EnvironmentalToll,
    ] {
        for protected in [&by_flag, &by_id, &by_deck] {
            assert_eq!(
                prot.validate_transfer(protected, action),
                Err(AnteExtractionError::StarterProtectedCard {
                    card_id: protected.instance_id,
                    action,
                })
            );
        }
        assert_eq!(prot.validate_transfer(&tradable, action), Ok(()));
    }
}

#[test]
fn learned_design_vault_is_strictly_monotonic_across_defeats() {
    let mut vault = LearnedDesignVault::new();
    let d1 = FacetingDesignRecord::new(FacetingDesignId(1), "Brilliant Oval", false, 1);
    let d1_dup = FacetingDesignRecord::new(FacetingDesignId(1), "Overwrite Attempt", true, 9);
    let d2 = FacetingDesignRecord::new(FacetingDesignId(2), "Essex Intaglio", true, 3);

    assert!(vault.learn(P1, d1));
    let snapshot = vault.clone();
    assert!(!vault.learn(P1, d1_dup));
    assert_eq!(
        vault.designs_for(P1)[0].label,
        "Brilliant Oval",
        "re-learn must not overwrite original record"
    );
    assert_eq!(vault.retain_on_defeat(P1), 1);

    assert!(vault.learn(P1, d2));
    assert_eq!(vault.design_count(P1), 2);
    assert_eq!(vault.retain_on_defeat(P1), 2);
    assert!(vault.is_superset_of(&snapshot));
    assert!(!snapshot.is_superset_of(&vault));
    assert!(vault.has_design(P1, FacetingDesignId(2)));
    assert_eq!(vault.total_design_count(), 2);
}

#[test]
fn pod_caps_at_four_seats_and_resets_consent_on_stake_change() {
    let mut session = build_four_player_session(WagerEnforcementMode::PlayerNegotiated);
    let mut fifth = SeatInventory::new(P5);
    fifth
        .add_card(CardAsset::new(900, "extra", false, None))
        .expect("extra card");
    assert_eq!(
        session.add_seat(fifth),
        Err(AnteExtractionError::PodFull { max: MAX_POD_SEATS })
    );

    // Pledging a starter-protected card fails closed.
    assert_eq!(
        session.pledge_stake(P1, [101], [], true),
        Err(AnteExtractionError::StarterProtectedCard {
            card_id: 101,
            action: AssetTransferKind::AnteWager,
        })
    );

    // Valid pledges reset prior seats' opt-in flags to prevent bait-and-switch.
    session
        .pledge_stake(P1, [102], [151], true)
        .expect("p1 pledge");
    assert!(session.opted_in_seats.contains(&P1));
    session
        .pledge_stake(P2, [202], [251], true)
        .expect("p2 pledge");
    assert!(!session.opted_in_seats.contains(&P1));
    assert!(session.opted_in_seats.contains(&P2));

    assert_eq!(
        session.lock(),
        Err(AnteExtractionError::NonUnanimousConsent { seat: P1 })
    );
}

#[test]
fn winner_takes_pot_player_negotiated_conserves_assets_and_protects_starters() {
    let mut session = build_four_player_session(WagerEnforcementMode::PlayerNegotiated);
    let mut board = PoliticsBoard::new();

    let cards_before = session.total_card_count();
    let gems_before = session.total_gem_units();

    session.pledge_stake(P1, [102], [151], false).expect("p1");
    session.pledge_stake(P2, [202], [251], false).expect("p2");
    session.pledge_stake(P3, [302], [351], false).expect("p3");
    session.pledge_stake(P4, [402], [451], false).expect("p4");
    for seat in [P1, P2, P3, P4] {
        session.set_seat_consent(seat, true).expect("opt in");
    }
    session.lock().expect("lock ok");

    // Atomic validation failure leaves session cleanly locked.
    assert!(matches!(
        session.settle_atomic(
            &mut board,
            PodSettlementOutcome::WinnerTakesPot { winner: P5 }
        ),
        Err(AnteExtractionError::UnknownSeat { seat: P5, .. })
    ));
    assert_eq!(session.status, EscrowSessionStatus::Locked);

    let summary = session
        .settle_atomic(
            &mut board,
            PodSettlementOutcome::WinnerTakesPot { winner: P1 },
        )
        .expect("settle winner");

    assert_eq!(summary.status, EscrowSessionStatus::Settled);
    assert_eq!(summary.broker_fee_units, 0);
    assert_eq!(summary.cards_before, cards_before);
    assert_eq!(summary.cards_after, cards_before);
    assert_eq!(summary.gem_units_before, gems_before);
    assert_eq!(summary.gem_units_after, gems_before);

    // P1 owns its original 3 cards plus 3 won cards = 6 cards.
    assert_eq!(session.seats[&P1].card_count(), 6);
    // Every seat still holds its starter-protected card and learned design.
    for (idx, seat) in [P1, P2, P3, P4].into_iter().enumerate() {
        let starter_id = (idx as u64 + 1) * 100 + 1;
        assert!(session.seats[&seat].cards.contains_key(&starter_id));
        assert_eq!(session.learned_designs.design_count(seat), 1);
    }

    // Single-shot guard rejects replay.
    assert_eq!(
        session.settle_atomic(&mut board, PodSettlementOutcome::RefundAll),
        Err(AnteExtractionError::AlreadySettled {
            session_id: 700,
            status: EscrowSessionStatus::Settled,
        })
    );
}

#[test]
fn npc_enforced_splits_clamped_broker_fee_with_zero_unit_drift() {
    let mut session = build_four_player_session(WagerEnforcementMode::NpcEnforced {
        broker_id: "jade-syndicate".to_owned(),
        fee_bps: 750,
    });
    let mut board = PoliticsBoard::new();
    let gem_units_before = session.total_gem_units();

    session.pledge_stake(P1, [102], [151], false).expect("p1");
    session.pledge_stake(P2, [202], [251], false).expect("p2");
    session.pledge_stake(P3, [], [], false).expect("p3");
    session.pledge_stake(P4, [], [], false).expect("p4");
    for seat in [P1, P2, P3, P4] {
        session.set_seat_consent(seat, true).expect("opt in");
    }
    session.lock().expect("lock ok");

    let summary = session
        .settle_atomic(
            &mut board,
            PodSettlementOutcome::WinnerTakesPot { winner: P1 },
        )
        .expect("settle npc");

    // 250 * 750 / 10_000 = 18 fee units, 232 net units to P1.
    assert_eq!(summary.broker_fee_units, 18);
    assert_eq!(session.broker_treasury_units, 18);
    assert_eq!(session.seats[&P1].gem_lots[&251].units, 232);
    assert_eq!(summary.gem_units_before, gem_units_before);
    assert_eq!(summary.gem_units_after, gem_units_before);
    assert_eq!(session.total_gem_units(), gem_units_before);

    // 100%+ fee clamping edge case.
    assert_eq!(compute_broker_fee_units(500, 15_000), 500);
    assert_eq!(compute_broker_fee_units(500, BPS_SCALE), 500);
}

#[test]
fn extraction_run_and_betrayal_preserve_extracted_gems_starters_and_designs() {
    let mut session = build_four_player_session(WagerEnforcementMode::NpcEnforced {
        broker_id: "rift-broker".to_owned(),
        fee_bps: 500,
    });
    let mut board = PoliticsBoard::new();
    let cards_before = session.total_card_count();
    let gems_before = session.total_gem_units();

    session.pledge_stake(P1, [102], [151], false).expect("p1");
    session.pledge_stake(P2, [202], [], false).expect("p2");
    session.pledge_stake(P3, [302], [351], false).expect("p3");
    session.pledge_stake(P4, [], [], false).expect("p4");
    for seat in [P1, P2, P3, P4] {
        session.set_seat_consent(seat, true).expect("opt in");
    }
    session.lock().expect("lock ok");

    let summary = session
        .settle_atomic(
            &mut board,
            PodSettlementOutcome::ExtractionRun {
                outcomes: vec![
                    ExtractionOutcome::Extracted { seat: P1 },
                    ExtractionOutcome::FailedExtraction {
                        seat: P2,
                        reason: "boss wipe".to_owned(),
                    },
                    ExtractionOutcome::Betrayal {
                        offender: P3,
                        salvage_to: Some(P1),
                        reason: "stole extraction flare".to_owned(),
                    },
                    ExtractionOutcome::Extracted { seat: P4 },
                ],
                salvage_recipient: None,
                turn_number: 7,
            },
        )
        .expect("extraction settle");

    // P1 & P4 unextracted lots became extracted/secured.
    assert!(session.seats[&P1].gem_lots[&151].extracted);
    assert!(session.seats[&P4].gem_lots[&451].extracted);
    assert!(summary.secured_gem_lots.contains(&(151, P1)));
    assert!(summary.secured_gem_lots.contains(&(451, P4)));

    // P2 failed extraction: loses pledged non-starter card 202 and unextracted lot 251
    // to environmental sink, keeps extracted lot 250, starter card 201, and learned design.
    assert!(!session.seats[&P2].cards.contains_key(&202));
    assert!(session.seats[&P2].cards.contains_key(&201));
    assert!(session.seats[&P2].gem_lots.contains_key(&250));
    assert!(!session.seats[&P2].gem_lots.contains_key(&251));
    assert!(session.environmental_card_sink.contains_key(&202));
    assert!(session.environmental_gem_sink.contains_key(&251));
    assert_eq!(session.learned_designs.design_count(P2), 1);

    // P3 betrayed: penalty recorded, salvage routed to P1, starter card 301 and design intact.
    assert_eq!(session.betrayal_score(P3), 1);
    assert_eq!(summary.betrayal_entries.len(), 1);
    assert!(session.seats[&P1].cards.contains_key(&302));
    assert!(session.seats[&P3].cards.contains_key(&301));
    assert_eq!(session.learned_designs.design_count(P3), 1);

    // Global conservation holds identically.
    assert_eq!(summary.cards_before, cards_before);
    assert_eq!(summary.cards_after, cards_before);
    assert_eq!(summary.gem_units_before, gems_before);
    assert_eq!(summary.gem_units_after, gems_before);
}

#[test]
fn hidden_deals_redaction_treaty_breach_and_politics_integration() {
    let mut session = build_four_player_session(WagerEnforcementMode::EnvironmentalEnforced {
        hazard_id: "void-maw".to_owned(),
        toll_label: "Abyssal Toll".to_owned(),
    });
    let mut board = PoliticsBoard::new();

    session.pledge_stake(P1, [102], [151], false).expect("p1");
    session.pledge_stake(P2, [202], [], false).expect("p2");
    for seat in [P1, P2, P3, P4] {
        session.set_seat_consent(seat, true).expect("opt in");
    }

    let deal_id = session
        .propose_hidden_deal(
            &mut board,
            P1,
            P2,
            DealTerms::NoAttackUntilTurn { until_turn: 6 },
            "secret truce over lot 151",
            vec![102],
            vec![151],
            2,
        )
        .expect("propose hidden deal");
    board.accept_deal(deal_id, P2).expect("accept deal");

    // Verify bridge into BindingTreatyWager.
    let mut wager = session
        .build_binding_treaty_wager(&board, 99, deal_id, 555)
        .expect("build wager");
    wager.lock_escrow(&board).expect("lock wager");
    assert_eq!(wager.status, TreatyWagerStatus::EscrowLocked);

    // Verify goad + truce target filtering integration.
    let mut goad = GoadTracker::new();
    goad.goad_creature(ObjectId(77), P3, P3);
    let targets = session.valid_targets_respecting_goad_and_truces(
        &goad,
        &board,
        ObjectId(77),
        P1,
        &[P2, P3, P4],
        4,
    );
    // P3 goaded it and P2 is protected by the active truce -> only P4 remains.
    assert_eq!(targets, vec![P4]);

    let mut monarch = MonarchState::new();
    monarch.claim(P2);
    let mut initiative = InitiativeState::new();
    let _ = initiative.take_initiative(P4);

    let mut game_state =
        GameState::new_game(FormatRules::Commander, vec![P1, P2, P3, P4]).expect("game state");
    let mut p2_hand = ZoneContents::new(ZoneId(10), ZoneKind::Hand, Some(P2));
    p2_hand.push_top(ObjectId(888));
    let _ = game_state.zones.insert(p2_hand.id(), p2_hand);

    // Non-participant P3 sees hidden deal redacted without summary or IDs.
    let p3_view = session.redact_for_seat(
        P3,
        PodPoliticsContext {
            monarch: Some(&monarch),
            initiative: Some(&initiative),
            goad: Some(&goad),
            game_state: Some(&game_state),
        },
    );
    assert_eq!(p3_view.monarch_holder, Some(P2));
    assert_eq!(p3_view.initiative_holder, Some(P4));
    assert_eq!(p3_view.active_goad_count, 1);
    assert_eq!(
        p3_view.hidden_deals,
        vec![RedactedHiddenDealView::Hidden {
            deal_id,
            enforcement_kind: WagerEnforcementKind::EnvironmentalEnforced,
            referenced_item_count: 2,
        }]
    );
    let p3_json = serde_json::to_string(&p3_view).expect("serialize p3 view");
    assert!(!p3_json.contains("secret truce"));
    assert!(!p3_json.contains("102"));
    assert!(!p3_json.contains("151"));
    assert!(!p3_json.contains("888"));
    let p2_projected = p3_view
        .game_view
        .as_ref()
        .and_then(|gv| gv.players.iter().find(|p| p.player == P2))
        .expect("p2 game view");
    assert_eq!(p2_projected.hand, RedactedZoneView::HiddenCount(1));

    // Participant P1 sees full deal details.
    let p1_view = session.redact_for_seat(P1, PodPoliticsContext::default());
    assert!(matches!(
        p1_view.hidden_deals.as_slice(),
        [RedactedHiddenDealView::Visible { summary, .. }] if summary == "secret truce over lot 151"
    ));

    // Lock and settle a TreatyBreach under EnvironmentalEnforced mode -> reveals deal,
    // routes forfeited stakes to environmental sink (beneficiary: None), updates PoliticsBoard.
    session.lock().expect("lock session");
    let summary = session
        .settle_atomic(
            &mut board,
            PodSettlementOutcome::TreatyBreach {
                deal_id: Some(deal_id),
                offender: P1,
                beneficiary: Some(P2),
                reason: "attacked during truce".to_owned(),
                turn_number: 4,
            },
        )
        .expect("settle breach");

    assert_eq!(board.breach_count(P1), 1);
    assert_eq!(session.betrayal_score(P1), 1);
    assert_eq!(summary.betrayal_entries[0].beneficiary, None);
    assert!(session.environmental_card_sink.contains_key(&102));
    assert!(session.environmental_gem_sink.contains_key(&151));
    assert!(session.hidden_deals[&deal_id].revealed);

    // Now P3 can see the revealed deal.
    let p3_after = session.redact_for_seat(P3, PodPoliticsContext::default());
    assert!(matches!(
        p3_after.hidden_deals.as_slice(),
        [RedactedHiddenDealView::Visible { .. }]
    ));

    // Deterministic serde round-trip.
    let json = serde_json::to_string(&session).expect("serialize session");
    let decoded: AnteEscrowSession = serde_json::from_str(&json).expect("deserialize session");
    assert_eq!(decoded, session);
}

#[test]
fn pure_formal_models_hold_over_boundary_cases() {
    for owner in [0u8, 0b0001_0101, 0b1111_0000, u8::MAX] {
        for prot_sel in [0u8, 0b0000_1111, 0b1010_1010, u8::MAX] {
            for req in [0u8, 0b1111_1111, 0b0011_0011] {
                for forfeit in [false, true] {
                    let protected = owner & prot_sel;
                    let (after, moved) =
                        model_starter_protected_settlement(owner, prot_sel, req, forfeit);
                    assert_eq!(after & protected, protected);
                    assert_eq!(moved & protected, 0);
                    assert_eq!(after | moved, owner);
                    assert_eq!(after & moved, 0);
                }
            }
        }
    }

    for initial in [0u16, 0b101, 0x00FF, 0xFF00] {
        for newly in [0u16, 0b101, 0b1000, 0xFFFF] {
            let after = model_learned_design_transition(initial, newly, 3);
            assert_eq!(after & initial, initial);
            if (newly & !initial) != 0 {
                assert!(after.count_ones() > initial.count_ones());
            }
        }
    }

    let cards = [5u8, 7, 3, 9];
    let gems = [100u16, 255, 1001, 777];
    let pledge_c = [2u8, 10, 1, 4];
    let pledge_g = [50u16, 300, 999, 1];
    let c_before: u32 = cards.iter().map(|&c| u32::from(c)).sum();
    let g_before: u64 = gems.iter().map(|&g| u64::from(g)).sum();

    for fee in [0u16, 1, 333, 5_000, 10_000, 20_000] {
        for mode in 0u8..4 {
            let (c_after, g_after) =
                model_pod_escrow_conservation(cards, gems, pledge_c, pledge_g, fee, mode);
            assert_eq!(c_after, c_before);
            assert_eq!(g_after, g_before);
        }
    }
}
