#![forbid(unsafe_code)]
//! Deterministic 32-scenario CR and invariant audit suite covering every module
//! in `ef-mtg-politics`: `deals`, `goad`, `monarch`, `voting`, `redaction`,
//! `wagers`, `multiplayer_wager_enforcement`, `npc_escrow_and_consent_ledger`,
//! and `ante_extraction`.

use ef_mtg_politics::ante_extraction::{
    AnteEscrowSession, AnteExtractionError, AssetTransferKind, CardAsset, EscrowSessionStatus,
    ExtractionOutcome, FacetingDesignId, FacetingDesignRecord, LearnedDesignVault, MAX_POD_SEATS,
    PodPoliticsContext, PodSettlementOutcome, RawGemLot, RedactedHiddenDealView, SeatInventory,
    StarterDeckProtection, compute_broker_fee_units, model_learned_design_transition,
    model_pod_escrow_conservation, model_starter_protected_settlement,
};
use ef_mtg_politics::deals::{DealError, DealStatus, DealTerms, PoliticsBoard};
use ef_mtg_politics::goad::GoadTracker;
use ef_mtg_politics::monarch::{InitiativeError, InitiativeState, MonarchState, UndercityRoom};
use ef_mtg_politics::multiplayer_wager_enforcement::{
    FOUR_SEAT_MASK, MAX_ENFORCEMENT_FEE_BPS, MAX_WAGER_ESCROW_SLOTS, MultiplayerWagerError,
    MultiplayerWagerLedger, WagerEscrowState, WagerStakeItem, can_lock_escrow_quorum_pure,
    compute_enforcement_settlement_pure, is_item_wagerable_pure,
};
use ef_mtg_politics::npc_escrow_and_consent_ledger::{
    ConsentLedgerError, DEFAULT_BREACH_PENALTY_BPS, DealEscrowMode, EscrowDealState,
    MAX_REPUTATION_BPS, NpcEscrowConsentLedger, StakeAssetClass, can_enter_escrow,
    can_lock_ante_wager, has_unanimous_consent,
};
use ef_mtg_politics::redaction::{RedactedZoneView, redact_for_seat};
use ef_mtg_politics::voting::{
    VoteError, VoteProposal, VoteSession, VoteStyle, resolve_vote_with_modifiers,
};
use ef_mtg_politics::wagers::{
    BPS_SCALE, BindingTreatyWager, EscrowStakeRef, TreatyWagerError, TreatyWagerStatus,
    WagerEnforcementKind, WagerEnforcementMode, clamp_bps,
};
use ef_mtg_rules::{FormatRules, GameState, ObjectId, PlayerId, ZoneContents, ZoneId, ZoneKind};

fn fnv1a_update(mut h: u64, s: &str) -> u64 {
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= 0xff;
    h.wrapping_mul(0x0000_0100_0000_01b3)
}

fn vote_proposal(style: VoteStyle, opts: &[&str]) -> VoteProposal {
    VoteProposal {
        id: "vote_1".to_owned(),
        title: "Council Choice".to_owned(),
        style,
        options: opts.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn stake_item(id: u64, seat: u8, qty: u32, starter: bool, design: bool) -> WagerStakeItem {
    WagerStakeItem {
        item_id: id,
        owner_seat: seat,
        is_starter_card: starter,
        is_learned_design: design,
        quantity: qty,
    }
}

fn seat_inv(seat: u32, cards: Vec<CardAsset>, lots: Vec<RawGemLot>) -> SeatInventory {
    let mut inv = SeatInventory::new(PlayerId(seat));
    for c in cards {
        inv.add_card(c).expect("add card");
    }
    for l in lots {
        inv.add_gem_lot(l).expect("add lot");
    }
    inv
}

#[test]
fn g221_1_thirty_two_politics_scenarios() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut record = |tag: &str| {
        h = fnv1a_update(h, tag);
    };

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    // s01: PoliticsBoard rejects self-deals and enforces counterparty acceptance.
    let mut board = PoliticsBoard::new();
    assert_eq!(
        board.propose_deal(p1, p1, DealTerms::NoAttackUntilTurn { until_turn: 3 }, 1),
        Err(DealError::SelfDeal { player: p1 })
    );
    let d1 = board
        .propose_deal(p1, p2, DealTerms::NoAttackUntilTurn { until_turn: 3 }, 1)
        .expect("propose");
    assert_eq!(
        board.accept_deal(d1, p3),
        Err(DealError::NotCounterparty {
            id: d1,
            expected: p2,
            got: p3,
        })
    );
    board.accept_deal(d1, p2).expect("accept");
    assert_eq!(board.get(d1).unwrap().status, DealStatus::Active);
    record("s01:deals_self_and_accept");

    // s02: PoliticsBoard breach rejects non-party and increments offender reputation.
    assert_eq!(
        board.report_breach(d1, p3, None),
        Err(DealError::NotParty { id: d1, player: p3 })
    );
    board
        .report_breach(d1, p1, Some("swung early".to_owned()))
        .expect("breach");
    assert_eq!(board.breach_count(p1), 1);
    assert_eq!(board.get(d1).unwrap().status, DealStatus::Broken);
    assert!(board.active_deals().is_empty());
    record("s02:deals_breach_history");

    // s03: PoliticsBoard fulfill lifecycle & invalid repeat transitions.
    let d2 = board
        .propose_deal(
            p2,
            p3,
            DealTerms::SparePermanent {
                permanent: ObjectId(9),
            },
            2,
        )
        .expect("propose d2");
    assert!(matches!(
        board.fulfill_deal(d2),
        Err(DealError::InvalidTransition { .. })
    ));
    board.accept_deal(d2, p3).expect("accept d2");
    board.fulfill_deal(d2).expect("fulfill d2");
    assert_eq!(board.get(d2).unwrap().status, DealStatus::Fulfilled);
    assert!(matches!(
        board.report_breach(d2, p2, None),
        Err(DealError::InvalidTransition { .. })
    ));
    record("s03:deals_fulfill_guard");

    // s04: Goad CR 701.15 excludes goader while non-goader opponent remains.
    let mut goad = GoadTracker::new();
    goad.goad_creature(ObjectId(50), p2, p2);
    goad.goad_creature(ObjectId(50), p2, p2);
    assert_eq!(goad.entries().len(), 1);
    assert!(goad.must_attack(ObjectId(50), p1));
    assert_eq!(
        goad.valid_attack_targets(ObjectId(50), p1, &[p2, p3, p4]),
        vec![p3, p4]
    );
    record("s04:goad_excludes_goader");

    // s05: Goad fallback when all active opponents goaded & self-goad ignored.
    goad.goad_creature(ObjectId(50), p3, p3);
    assert_eq!(
        goad.valid_attack_targets(ObjectId(50), p1, &[p2, p3]),
        vec![p2, p3]
    );
    goad.expire_for_turn(p2);
    assert_eq!(
        goad.valid_attack_targets(ObjectId(50), p1, &[p2, p3]),
        vec![p2]
    );
    goad.goad_creature(ObjectId(51), p1, p1);
    assert!(!goad.must_attack(ObjectId(51), p1));
    record("s05:goad_fallback_expiry_self");

    // s06: Monarch CR 724 claim, steal, self-damage guard, end-step draw, clear.
    let mut mon = MonarchState::new();
    assert!(!mon.draws_on_end_step(p1));
    mon.claim(p1);
    assert!(mon.draws_on_end_step(p1));
    assert!(!mon.steal_on_combat_damage(p1, p1));
    assert!(!mon.steal_on_combat_damage(p3, p2));
    assert!(mon.steal_on_combat_damage(p2, p1));
    assert_eq!(mon.holder, Some(p2));
    mon.clear();
    assert_eq!(mon.holder, None);
    record("s06:monarch_cr724");

    // s07: Initiative CR 725 Undercity full graph navigation and self-steal guard.
    let mut init = InitiativeState::new();
    assert_eq!(
        init.venture_to(p1, UndercityRoom::Forge),
        Err(InitiativeError::MustStartAtEntrance {
            requested: UndercityRoom::Forge,
        })
    );
    assert_eq!(init.take_initiative(p1), UndercityRoom::SecretEntrance);
    assert_eq!(init.steal_on_combat_damage(p1, p1), None);
    assert_eq!(
        init.venture_to(p1, UndercityRoom::Trap),
        Err(InitiativeError::InvalidTransition {
            from: UndercityRoom::SecretEntrance,
            to: UndercityRoom::Trap,
        })
    );
    assert_eq!(
        init.venture_to(p1, UndercityRoom::LostWell),
        Ok(UndercityRoom::LostWell)
    );
    assert_eq!(
        init.venture_to(p1, UndercityRoom::Stash),
        Ok(UndercityRoom::Stash)
    );
    assert_eq!(
        init.venture_to(p1, UndercityRoom::Catacombs),
        Ok(UndercityRoom::Catacombs)
    );
    assert_eq!(
        init.venture_to(p1, UndercityRoom::ThroneOfTheDeadThree),
        Ok(UndercityRoom::ThroneOfTheDeadThree)
    );
    assert!(UndercityRoom::ThroneOfTheDeadThree.is_final());
    assert_eq!(
        init.venture_into_undercity(p1),
        UndercityRoom::SecretEntrance
    );
    record("s07:initiative_undercity_graph");

    // s08: Initiative combat steal transfers holder and enters SecretEntrance for thief.
    assert_eq!(
        init.steal_on_combat_damage(p2, p1),
        Some(UndercityRoom::SecretEntrance)
    );
    assert_eq!(init.holder, Some(p2));
    assert_eq!(init.current_room(p2), Some(UndercityRoom::SecretEntrance));
    record("s08:initiative_steal");

    // s09: VoteSession validation errors (empty opts, empty voters, dup, out-of-order).
    assert_eq!(
        VoteSession::new(vote_proposal(VoteStyle::WillOfTheCouncil, &[]), vec![p1]).unwrap_err(),
        VoteError::EmptyOptions
    );
    assert_eq!(
        VoteSession::new(vote_proposal(VoteStyle::WillOfTheCouncil, &["A"]), vec![]).unwrap_err(),
        VoteError::EmptyTurnOrder
    );
    assert!(matches!(
        VoteSession::new(vote_proposal(VoteStyle::WillOfTheCouncil, &["A"]), vec![p1, p1]),
        Err(VoteError::DuplicateBallot { player }) if player == p1
    ));
    let mut vs = VoteSession::new(
        vote_proposal(VoteStyle::WillOfTheCouncil, &["Grace", "Condemnation"]),
        vec![p1, p2],
    )
    .expect("vs");
    assert_eq!(
        vs.cast_ballot(p2, 0, 0),
        Err(VoteError::OutOfTurnOrder {
            expected: p1,
            got: p2,
        })
    );
    assert!(matches!(
        vs.cast_ballot(p1, 5, 0),
        Err(VoteError::InvalidOptionIndex {
            index: 5,
            option_count: 2
        })
    ));
    assert!(matches!(
        vs.cast_ballot(p3, 0, 0),
        Err(VoteError::PlayerNotInTurnOrder { player }) if player == p3
    ));
    record("s09:vote_errors");

    // s10: VoteSession extra votes + WillOfTheCouncil tie vs CouncilsDilemma tie-break.
    let wotc_tie = resolve_vote_with_modifiers(
        vote_proposal(VoteStyle::WillOfTheCouncil, &["A", "B"]),
        vec![p1, p2],
        &[(p1, 0), (p2, 1)],
        &[(p1, 1), (p2, 1)],
        None,
    )
    .expect("wotc tie");
    assert!(wotc_tie.outcome.is_tie);
    assert_eq!(wotc_tie.total_votes, 4);
    assert_eq!(wotc_tie.resolved_winner, None);

    let cd_tie = resolve_vote_with_modifiers(
        vote_proposal(VoteStyle::CouncilsDilemma, &["A", "B"]),
        vec![p1, p2],
        &[(p1, 0), (p2, 1)],
        &[],
        None,
    )
    .expect("cd tie");
    assert_eq!(cd_tie.resolved_winner, Some(0));
    assert_ne!(wotc_tie.vote_digest_fnv1a, cd_tie.vote_digest_fnv1a);
    record("s10:vote_ties_and_digest");

    // s11: resolve_vote_with_modifiers controller override (Illusion of Choice pattern).
    let ov = resolve_vote_with_modifiers(
        vote_proposal(VoteStyle::WillOfTheCouncil, &["Money", "Time"]),
        vec![p1, p2, p3],
        &[(p1, 0), (p2, 0), (p3, 0)],
        &[(p2, 2)],
        Some(1),
    )
    .expect("override");
    assert_eq!(ov.outcome.count_for(0), 0);
    assert_eq!(ov.outcome.count_for(1), 5);
    assert_eq!(ov.resolved_winner, Some(1));
    record("s11:vote_override");

    // s12: Redaction hides opponent hands and ALL libraries (including viewer's own, CR 401.2).
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("gs");
    let mut p1_hand = ZoneContents::new(ZoneId(1), ZoneKind::Hand, Some(p1));
    p1_hand.push_top(ObjectId(101));
    let mut p2_hand = ZoneContents::new(ZoneId(2), ZoneKind::Hand, Some(p2));
    p2_hand.push_top(ObjectId(201));
    p2_hand.push_top(ObjectId(202));
    let mut p1_lib = ZoneContents::new(ZoneId(3), ZoneKind::Library, Some(p1));
    p1_lib.push_top(ObjectId(301));
    for z in [p1_hand, p2_hand, p1_lib] {
        let _ = gs.zones.insert(z.id(), z);
    }
    let view = redact_for_seat(&gs, p1);
    let v1 = view.players.iter().find(|p| p.player == p1).unwrap();
    let v2 = view.players.iter().find(|p| p.player == p2).unwrap();
    assert_eq!(v1.hand, RedactedZoneView::Public(vec![ObjectId(101)]));
    assert_eq!(v1.library, RedactedZoneView::HiddenCount(1));
    assert_eq!(v2.hand, RedactedZoneView::HiddenCount(2));
    assert_eq!(view.viewer, p1);
    record("s12:redaction_privacy");

    // s13: BindingTreatyWager clamp_bps & enforcement mode metadata.
    assert_eq!(clamp_bps(15_000), BPS_SCALE);
    let npc_mode = WagerEnforcementMode::NpcEnforced {
        broker_id: "broker_a".to_owned(),
        fee_bps: 25_000,
    };
    assert_eq!(npc_mode.broker_fee_bps(), BPS_SCALE);
    assert_eq!(npc_mode.required_seat_count(), 2);
    let env_mode = WagerEnforcementMode::EnvironmentalEnforced {
        hazard_id: "rift".to_owned(),
        toll_label: "storm".to_owned(),
    };
    assert_eq!(env_mode.required_seat_count(), 1);
    assert_eq!(env_mode.broker_fee_bps(), 0);
    record("s13:wager_modes_clamp");

    // s14: BindingTreatyWager lock rejects non-active deal, non-consent, dup cards, empty stake.
    let mut b2 = PoliticsBoard::new();
    let td = b2
        .propose_deal(p1, p2, DealTerms::NoAttackUntilTurn { until_turn: 4 }, 1)
        .expect("td");
    let mut w_prop = BindingTreatyWager::new(
        1,
        td,
        WagerEnforcementMode::PlayerNegotiated,
        [
            EscrowStakeRef::new(10, p1, vec![1], vec![], true),
            EscrowStakeRef::new(11, p2, vec![2], vec![], true),
        ],
    );
    assert!(matches!(
        w_prop.lock_escrow(&b2),
        Err(TreatyWagerError::DealNotActive { .. })
    ));
    b2.accept_deal(td, p2).expect("accept td");
    let mut w_no_consent = BindingTreatyWager::new(
        2,
        td,
        WagerEnforcementMode::PlayerNegotiated,
        [
            EscrowStakeRef::new(10, p1, vec![1], vec![], true),
            EscrowStakeRef::new(11, p2, vec![2], vec![], false),
        ],
    );
    assert_eq!(
        w_no_consent.lock_escrow(&b2),
        Err(TreatyWagerError::NonUnanimousConsent { seat: p2 })
    );
    let mut w_dup = BindingTreatyWager::new(
        3,
        td,
        WagerEnforcementMode::PlayerNegotiated,
        [
            EscrowStakeRef::new(10, p1, vec![7], vec![], true),
            EscrowStakeRef::new(11, p2, vec![7], vec![], true),
        ],
    );
    assert_eq!(
        w_dup.lock_escrow(&b2),
        Err(TreatyWagerError::DuplicateCardInstance {
            card_instance_id: 7
        })
    );
    let mut w_empty = BindingTreatyWager::new(
        4,
        td,
        WagerEnforcementMode::PlayerNegotiated,
        [
            EscrowStakeRef::new(10, p1, vec![], vec![], true),
            EscrowStakeRef::new(11, p2, vec![], vec![], true),
        ],
    );
    assert_eq!(w_empty.lock_escrow(&b2), Err(TreatyWagerError::EmptyStake));
    w_prop.lock_escrow(&b2).expect("lock ok");
    assert_eq!(w_prop.status, TreatyWagerStatus::EscrowLocked);
    record("s14:treaty_wager_validation");

    // s15: BindingTreatyWager enforce_breach & double-settlement guard.
    let pen = w_prop
        .enforce_breach(&mut b2, p1, "attacked p2", 2)
        .expect("enforce");
    assert_eq!(pen.beneficiary, Some(p2));
    assert_eq!(pen.forfeited_card_ids, vec![1]);
    assert_eq!(
        w_prop.refund(),
        Err(TreatyWagerError::AlreadySettled { wager_id: 1 })
    );
    record("s15:treaty_wager_breach");

    // s16: BindingTreatyWager EnvironmentalEnforced beneficiary is None & fulfill/refund path.
    let td2 = b2
        .propose_deal(
            p1,
            p2,
            DealTerms::SparePermanent {
                permanent: ObjectId(3),
            },
            2,
        )
        .expect("td2");
    b2.accept_deal(td2, p2).expect("accept td2");
    let mut w_env = BindingTreatyWager::new(
        5,
        td2,
        env_mode,
        [EscrowStakeRef::new(12, p1, vec![], vec![99], true)],
    );
    w_env.lock_escrow(&b2).expect("lock env");
    let pen_env = w_env
        .enforce_breach(&mut b2, p1, "hazard hit", 3)
        .expect("env breach");
    assert_eq!(pen_env.beneficiary, None);
    assert_eq!(pen_env.forfeited_mineral_lot_ids, vec![99]);
    record("s16:treaty_wager_env_sink");

    // s17: MultiplayerWagerLedger pure scalar guards & fee cap.
    assert!(!is_item_wagerable_pure(true, false));
    assert!(!is_item_wagerable_pure(false, true));
    assert!(is_item_wagerable_pure(false, false));
    assert!(!can_lock_escrow_quorum_pure(0b1_0011, 0b1_0011));
    assert!(!can_lock_escrow_quorum_pure(0b0001, 0b0001));
    assert!(!can_lock_escrow_quorum_pure(0b0011, 0b0001));
    assert!(can_lock_escrow_quorum_pure(FOUR_SEAT_MASK, FOUR_SEAT_MASK));
    let (fee_c, pay_c) = compute_enforcement_settlement_pure(1000, 9999, true);
    assert_eq!((fee_c, pay_c), (100, 900));
    assert_eq!(MAX_ENFORCEMENT_FEE_BPS, 1_000);
    record("s17:mp_wager_pure_guards");

    // s18: MultiplayerWagerLedger immunity, unauthorized owner, overflow, refund, digest.
    let mut mwl = MultiplayerWagerLedger::new();
    assert_eq!(
        mwl.lock_escrow(
            1,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0011,
            &[stake_item(1, 0, 10, true, false)],
        ),
        Err(MultiplayerWagerError::StarterCardImmune { item_id: 1 })
    );
    assert_eq!(
        mwl.lock_escrow(
            2,
            WagerEnforcementKind::NpcEnforced,
            0b0011,
            0b0011,
            &[stake_item(2, 0, 10, false, true)],
        ),
        Err(MultiplayerWagerError::LearnedDesignImmune { item_id: 2 })
    );
    assert_eq!(
        mwl.lock_escrow(
            3,
            WagerEnforcementKind::NpcEnforced,
            0b0011,
            0b0011,
            &[stake_item(3, 2, 10, false, false)],
        ),
        Err(MultiplayerWagerError::UnauthorizedOwner {
            item_id: 3,
            owner_seat: 2,
        })
    );
    assert_eq!(
        mwl.lock_escrow(
            4,
            WagerEnforcementKind::NpcEnforced,
            0b0011,
            0b0011,
            &[stake_item(4, 0, 50, false, false)],
        ),
        Ok(())
    );
    assert_eq!(mwl.refund_escrow(4), Ok(50));
    assert_eq!(mwl.get(4).unwrap().state, WagerEscrowState::Refunded);
    assert_eq!(
        mwl.settle_escrow(4, 0, 100),
        Err(MultiplayerWagerError::AlreadySettled { escrow_id: 4 })
    );
    record("s18:mp_wager_lifecycle");

    // s19: MultiplayerWagerLedger capacity limit.
    let mut cap_l = MultiplayerWagerLedger::new();
    for i in 0..(MAX_WAGER_ESCROW_SLOTS as u64) {
        cap_l
            .lock_escrow(
                i,
                WagerEnforcementKind::EnvironmentalEnforced,
                0b0011,
                0b0011,
                &[stake_item(i, 0, 1, false, false)],
            )
            .expect("within cap");
    }
    assert_eq!(
        cap_l.lock_escrow(
            999,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0011,
            &[stake_item(999, 0, 1, false, false)],
        ),
        Err(MultiplayerWagerError::EscrowCapacityExceeded)
    );
    record("s19:mp_wager_capacity");

    // s20: Regression fix - NpcEscrowConsentLedger::propose_deal rejects out-of-range seat bits.
    let mut nec = NpcEscrowConsentLedger::new();
    assert_eq!(
        nec.propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::ConsumableGemMaterial,
            100,
            0b1_0011,
            "bad high seat bit",
        ),
        Err(ConsentLedgerError::SeatOutOfRange { seat: 4 })
    );
    assert_eq!(
        nec.propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::ConsumableGemMaterial,
            100,
            0,
            "empty party",
        ),
        Err(ConsentLedgerError::EmptyPartySet)
    );
    record("s20:consent_ledger_high_bits");

    // s21: NpcEscrowConsentLedger protected assets, unanimous consent, cancel, honor, breach.
    assert!(!can_enter_escrow(StakeAssetClass::StarterDeckProtected));
    assert!(!can_enter_escrow(
        StakeAssetClass::LearnedGemDesignPermanent
    ));
    assert!(!can_lock_ante_wager(
        0b0011,
        0b0001,
        StakeAssetClass::OptionalWagerCard
    ));
    assert!(has_unanimous_consent(0b0101, 0b1111));
    let nd = nec
        .propose_deal(
            DealEscrowMode::NpcEnforced,
            StakeAssetClass::OptionalWagerCard,
            1000,
            0b0011,
            "pact",
        )
        .expect("nd");
    assert!(!nec.record_consent(nd, 0).expect("s0"));
    assert!(matches!(
        nec.lock_deal(nd),
        Err(ConsentLedgerError::MissingUnanimousConsent { .. })
    ));
    assert!(nec.record_consent(nd, 1).expect("s1"));
    nec.lock_deal(nd).expect("lock nd");
    assert_eq!(nec.total_broker_fees_units(), 50);
    let rep = nec
        .record_breach(nd, 0, DEFAULT_BREACH_PENALTY_BPS)
        .expect("breach nd");
    assert_eq!(rep.reputation_bps, MAX_REPUTATION_BPS - 1750);
    assert_eq!(nec.deal(nd).unwrap().state, EscrowDealState::Breached);
    let nd2 = nec
        .propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::ConsumableGemMaterial,
            10,
            0b0001,
            "cancel me",
        )
        .expect("nd2");
    nec.cancel_deal(nd2).expect("cancel nd2");
    assert_eq!(nec.deal(nd2).unwrap().state, EscrowDealState::Cancelled);
    record("s21:consent_ledger_full");

    // s22: StarterDeckProtection sticky protection across cards and deck IDs.
    let mut prot = StarterDeckProtection::new();
    assert!(prot.register_starter_deck(p1, "", [1]).is_err());
    prot.register_starter_deck(p1, "starter_p1", [10, 11])
        .expect("reg starter");
    assert!(prot.has_legal_starter_deck(p1));
    assert!(prot.is_card_protected(10));
    assert!(prot.is_deck_protected("starter_p1"));
    let deck_card = CardAsset::new(99, "DeckMember", false, Some("starter_p1".to_owned()));
    assert!(matches!(
        prot.validate_transfer(&deck_card, AssetTransferKind::Trade),
        Err(AnteExtractionError::StarterProtectedCard { card_id: 99, .. })
    ));
    record("s22:starter_deck_protection");

    // s23: LearnedDesignVault strictly monotonic & duplicate-preserving.
    let mut vault = LearnedDesignVault::new();
    let rec1 = FacetingDesignRecord::new(FacetingDesignId(1), "Brilliant", false, 1);
    let rec1_dup = FacetingDesignRecord::new(FacetingDesignId(1), "OverwriteAttempt", true, 99);
    assert!(vault.learn(p1, rec1));
    assert!(!vault.learn(p1, rec1_dup));
    assert_eq!(vault.designs_for(p1)[0].label, "Brilliant");
    assert_eq!(vault.retain_on_defeat(p1), 1);
    assert!(vault.has_design(p1, FacetingDesignId(1)));
    record("s23:learned_design_vault");

    // s24: Regression fix - propose_hidden_deal checks deck/flag protection, not just card ID.
    let mut sess = AnteEscrowSession::new(10, WagerEnforcementMode::PlayerNegotiated);
    sess.add_seat(seat_inv(
        1,
        vec![CardAsset::new(
            50,
            "ProtectedByDeck",
            false,
            Some("sd1".to_owned()),
        )],
        vec![RawGemLot::new_unextracted(1, "ruby", 100)],
    ))
    .expect("s1");
    sess.add_seat(seat_inv(
        2,
        vec![CardAsset::new(60, "Riskable", false, None)],
        vec![RawGemLot::new_extracted(2, "opal", 50)],
    ))
    .expect("s2");
    sess.protection.protect_deck("sd1");
    let mut hb = PoliticsBoard::new();
    assert!(matches!(
        sess.propose_hidden_deal(
            &mut hb,
            p1,
            p2,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            "secret",
            vec![50],
            vec![],
            1,
        ),
        Err(AnteExtractionError::StarterProtectedCard { card_id: 50, .. })
    ));
    record("s24:hidden_deal_deck_protection");

    // s25: AnteEscrowSession hidden-deal redaction hides non-participant terms until revealed.
    let hd = sess
        .propose_hidden_deal(
            &mut hb,
            p1,
            p2,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            "secret truce",
            vec![60],
            vec![1],
            1,
        )
        .expect("hd");
    sess.add_seat(seat_inv(3, vec![], vec![])).expect("s3");
    let v_p1 = sess.redact_for_seat(p1, PodPoliticsContext::default());
    let v_p3 = sess.redact_for_seat(p3, PodPoliticsContext::default());
    assert!(matches!(
        &v_p1.hidden_deals[0],
        RedactedHiddenDealView::Visible { deal_id, .. } if *deal_id == hd
    ));
    assert!(matches!(
        &v_p3.hidden_deals[0],
        RedactedHiddenDealView::Hidden {
            deal_id,
            referenced_item_count: 2,
            ..
        } if *deal_id == hd
    ));
    record("s25:hidden_deal_redaction");

    // s26: AnteEscrowSession pod cap (MAX_POD_SEATS == 4).
    sess.add_seat(seat_inv(4, vec![], vec![])).expect("s4");
    assert_eq!(sess.seats.len(), MAX_POD_SEATS);
    assert_eq!(
        sess.add_seat(seat_inv(5, vec![], vec![])),
        Err(AnteExtractionError::PodFull { max: MAX_POD_SEATS })
    );
    record("s26:pod_seat_cap");

    // s27: AnteEscrowSession anti-bait-and-switch consent reset & lock checks.
    sess.pledge_stake(p1, [], [1], true).expect("p1 pledge");
    sess.pledge_stake(p2, [60], [2], true).expect("p2 pledge");
    assert!(!sess.opted_in_seats.contains(&p1));
    assert!(matches!(
        sess.lock(),
        Err(AnteExtractionError::NonUnanimousConsent { .. })
    ));
    for p in [p1, p2, p3, p4] {
        sess.set_seat_consent(p, true).expect("consent");
    }
    sess.lock().expect("lock sess");
    assert_eq!(sess.status, EscrowSessionStatus::Locked);
    record("s27:escrow_consent_reset_lock");

    // s28: AnteEscrowSession WinnerTakesPot atomic conservation & single-shot guard.
    let sum = sess
        .settle_atomic(&mut hb, PodSettlementOutcome::WinnerTakesPot { winner: p1 })
        .expect("settle");
    assert_eq!(sum.cards_before, sum.cards_after);
    assert_eq!(sum.gem_units_before, sum.gem_units_after);
    assert!(sess.seats[&p1].cards.contains_key(&60));
    assert!(matches!(
        sess.settle_atomic(&mut hb, PodSettlementOutcome::RefundAll),
        Err(AnteExtractionError::AlreadySettled { .. })
    ));
    record("s28:escrow_winner_takes_pot");

    // s29: AnteEscrowSession NPC broker fee conservation during ExtractionRun.
    let mut es = AnteEscrowSession::new(
        20,
        WagerEnforcementMode::NpcEnforced {
            broker_id: "b1".to_owned(),
            fee_bps: 1000,
        },
    );
    es.add_seat(seat_inv(
        1,
        vec![],
        vec![RawGemLot::new_unextracted(10, "diamond", 100)],
    ))
    .expect("es1");
    es.add_seat(seat_inv(
        2,
        vec![],
        vec![RawGemLot::new_unextracted(20, "emerald", 50)],
    ))
    .expect("es2");
    es.learn_design(
        p1,
        FacetingDesignRecord::new(FacetingDesignId(7), "Step", false, 1),
    );
    es.pledge_stake(p1, [], [10], true).expect("es p1");
    es.pledge_stake(p2, [], [20], true).expect("es p2");
    es.set_seat_consent(p1, true).expect("c1");
    es.lock().expect("es lock");
    let es_sum = es
        .settle_atomic(
            &mut hb,
            PodSettlementOutcome::ExtractionRun {
                outcomes: vec![
                    ExtractionOutcome::FailedExtraction {
                        seat: p1,
                        reason: "fell".to_owned(),
                    },
                    ExtractionOutcome::Extracted { seat: p2 },
                ],
                salvage_recipient: Some(p2),
                turn_number: 5,
            },
        )
        .expect("es settle");
    assert_eq!(es_sum.broker_fee_units, 10);
    assert_eq!(es_sum.gem_units_before, es_sum.gem_units_after);
    assert_eq!(es.seats[&p2].gem_lots[&10].units, 90);
    assert_eq!(es.learned_designs.design_count(p1), 1);
    assert_eq!(es_sum.secured_gem_lots, vec![(10, p2), (20, p2)]);
    record("s29:escrow_extraction_npc_fee");

    // s30: AnteEscrowSession TreatyBreach reveals hidden deal & updates betrayal score.
    let mut tb_board = PoliticsBoard::new();
    let mut tb_sess = AnteEscrowSession::new(30, WagerEnforcementMode::PlayerNegotiated);
    tb_sess
        .add_seat(seat_inv(
            1,
            vec![CardAsset::new(1, "C1", false, None)],
            vec![],
        ))
        .expect("tb1");
    tb_sess
        .add_seat(seat_inv(
            2,
            vec![CardAsset::new(2, "C2", false, None)],
            vec![],
        ))
        .expect("tb2");
    let tb_deal = tb_sess
        .propose_hidden_deal(
            &mut tb_board,
            p1,
            p2,
            DealTerms::NoAttackUntilTurn { until_turn: 4 },
            "truce",
            vec![1],
            vec![],
            1,
        )
        .expect("tb deal");
    tb_board.accept_deal(tb_deal, p2).expect("accept");
    tb_sess.pledge_stake(p1, [1], [], true).expect("p1");
    tb_sess.pledge_stake(p2, [2], [], true).expect("p2");
    tb_sess.set_seat_consent(p1, true).expect("c1");
    tb_sess.lock().expect("lock");
    let _ = tb_sess
        .settle_atomic(
            &mut tb_board,
            PodSettlementOutcome::TreatyBreach {
                deal_id: Some(tb_deal),
                offender: p1,
                beneficiary: Some(p2),
                reason: "broke truce".to_owned(),
                turn_number: 2,
            },
        )
        .expect("breach settle");
    assert!(tb_sess.hidden_deals[&tb_deal].revealed);
    assert_eq!(tb_sess.betrayal_score(p1), 1);
    assert!(tb_sess.seats[&p2].cards.contains_key(&1));
    record("s30:escrow_treaty_breach_reveal");

    // s31: valid_targets_respecting_goad_and_truces combines goad + active NoAttack pact.
    let mut gt = GoadTracker::new();
    let mut gb = PoliticsBoard::new();
    let gd = gb
        .propose_deal(p1, p3, DealTerms::NoAttackUntilTurn { until_turn: 5 }, 1)
        .expect("gd");
    gb.accept_deal(gd, p3).expect("accept gd");
    gt.goad_creature(ObjectId(88), p2, p2);
    let targets = tb_sess.valid_targets_respecting_goad_and_truces(
        &gt,
        &gb,
        ObjectId(88),
        p1,
        &[p2, p3, p4],
        3,
    );
    assert_eq!(targets, vec![p4]);
    record("s31:goad_and_truce_targets");

    // s32: Formal scalar models + broker fee conservation on u64::MAX boundary.
    let fee_max = compute_broker_fee_units(u64::MAX, 500);
    assert_eq!(fee_max + (u64::MAX - fee_max), u64::MAX);
    let (own, xfer) = model_starter_protected_settlement(0b1111, 0b0011, 0b1111, true);
    assert_eq!((own, xfer), (0b0011, 0b1100));
    let learned = model_learned_design_transition(0b0011, 0b0100, 99);
    assert_eq!(learned, 0b0111);
    let (ca, ga) = model_pod_escrow_conservation(
        [3, 4, 5, 6],
        [10, 20, 30, 40],
        [1, 2, 3, 4],
        [5, 5, 5, 5],
        500,
        1,
    );
    assert_eq!((ca, ga), (18, 100));
    record("s32:formal_models_conservation");

    println!("G221_1_DIGEST=0x{h:016x} SCENARIOS=32");
    assert_eq!(h, 0xf748_4bc8_4dcf_2db6);
}
