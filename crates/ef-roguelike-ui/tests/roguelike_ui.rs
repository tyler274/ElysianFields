//! Integration tests for headless Bevy `0.20.1` roguelike UI view models, AccessKit nodes,
//! redaction invariants, and plugin synchronization.

use accesskit::{Live, Role};
use bevy::a11y::AccessibilityNode;
use ef_currency_wars::{
    BondBreakpoint, BondTrait, CoOpRaidLedger, CurrencyBoard, EconomyWallet, EquipmentComponent,
    InvestmentStrategy, OfferState, ShopLockState, ShopOffer, StarRank, StreakState, UnitPosition,
    default_unit_pool,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, Curio, CurioKind, DayNightPhase,
    DivergentEquation, EquationStatus, EquationTier, ExpeditionMode, GoldenBloodBoon, HsrPath,
    MapVoteTally, PLANE_COUNT, RoguelikeRunState, ThresholdProtocol,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, PvPvERaidState, RaccoonAction, SuspicionTier,
};
use ef_roguelike_ui::{
    ActionAvailability, BetrayalStingerState, BondDisplayScope, CurrencyRaidResource,
    CurrencyShopPanelNode, CurrencyShopViewModel, DivergentHudModel, DivergentHudPanelNode,
    ExtractionBarStatus, HintTopic, HintVisibility, INTEREST_THRESHOLDS, InterestBreakpoint,
    InterestCapState, LobbyRuleBadge, MapVoteTallyResource, NodeReachability,
    OnboardingHintsPanelNode, PlaneMapPanelNode, PlaneMapViewModel, PvPvERaidResource,
    RoguelikeOnboardingHints, RoguelikeRunResource, RoguelikeUiConfig, RoguelikeUiState,
    SeatDisplayRole, SeatViewerRelation, StarMergeBadge, StreakStepState, SynthesisAnvilPreview,
    TrashyRaccoonHudModel, TrashyRaccoonPanelNode, VoteLeaderState,
    build_headless_roguelike_ui_app,
};
use ef_vfx_summon::BETRAYAL_STINGER_CUE_ID;
use serde::de::DeserializeOwned;

fn seat_id<T: DeserializeOwned>(raw: u32) -> T {
    serde_json::from_value(serde_json::Value::from(raw))
        .expect("PlayerId deserializes from integer seat ID")
}

fn sample_equation() -> DivergentEquation {
    DivergentEquation {
        id: "eq-silver-trail".to_owned(),
        name: "Silver Trail".to_owned(),
        tier: EquationTier::TwoStar,
        primary_path: HsrPath::Hunt,
        primary_required: 2,
        secondary_path: HsrPath::Preservation,
        secondary_required: 1,
        effect_summary: "Advance allies when shields break.".to_owned(),
    }
}

fn make_blessing(id: &str, path: HsrPath, enhancement: BlessingEnhancement) -> Blessing {
    Blessing {
        id: id.to_owned(),
        name: id.to_owned(),
        path,
        tier: BlessingTier::OneStar,
        enhancement,
        summary: "Sample blessing.".to_owned(),
    }
}

fn sample_boon() -> GoldenBloodBoon {
    GoldenBloodBoon {
        id: "boon-sun-moon".to_owned(),
        name: "Solstice Crest".to_owned(),
        day_bonus: "+20% speed at dawn".to_owned(),
        night_bonus: "+25% crit damage at dusk".to_owned(),
        active_phase: DayNightPhase::Day,
    }
}

fn sample_coop_run() -> RoguelikeRunState {
    let mode = ExpeditionMode::co_op(vec![seat_id(0), seat_id(1), seat_id(2)], seat_id(0))
        .expect("valid 3-player co-op expedition");
    let protocol = ThresholdProtocol::new(4).expect("valid threshold protocol 4");
    RoguelikeRunState::new(42, mode, protocol, 120, vec![sample_equation()])
        .expect("valid run state")
}

#[test]
fn plane_map_reflects_three_plane_reachability_and_coop_votes() {
    let mut run = sample_coop_run();
    let entry_next = run.map.node(run.current_node).unwrap().next.clone();
    assert!(entry_next.len() >= 2);
    let node_a = entry_next[0];
    let node_b = entry_next[1];

    let mut tally = MapVoteTally::new();
    tally.cast_vote(seat_id(0), node_a);
    tally.cast_vote(seat_id(1), node_b);

    // Tied 1-1: leader (seat 0) breaks tie toward node_a.
    let tied_model = PlaneMapViewModel::from_run(&run, Some(&tally));
    assert_eq!(tied_model.planes.len(), usize::from(PLANE_COUNT));
    assert_eq!(tied_model.current_plane, 1);
    assert_eq!(tied_model.total_votes_cast, 2);
    assert_eq!(tied_model.winning_vote_node, Some(node_a));
    assert_eq!(tied_model.reachable_count(), entry_next.len());

    let plane_one = &tied_model.planes[0];
    let entry_card = plane_one
        .iter()
        .find(|card| card.node_id == run.current_node)
        .unwrap();
    assert_eq!(entry_card.reachability, NodeReachability::Current);

    let card_a = plane_one.iter().find(|c| c.node_id == node_a).unwrap();
    let card_b = plane_one.iter().find(|c| c.node_id == node_b).unwrap();
    assert_eq!(card_a.reachability, NodeReachability::ReachableNext);
    assert_eq!(card_a.vote_count, 1);
    assert_eq!(card_a.vote_leader, VoteLeaderState::Tied);
    assert_eq!(card_b.vote_leader, VoteLeaderState::Tied);

    // Plane 3 boss must be locked from plane 1 row 0.
    let final_boss = tied_model.planes[2].last().unwrap();
    assert_eq!(final_boss.reachability, NodeReachability::Locked);

    // Seat 2 breaks tie outright in favor of node_b.
    tally.cast_vote(seat_id(2), node_b);
    let voted_model = PlaneMapViewModel::from_run(&run, Some(&tally));
    assert_eq!(voted_model.total_votes_cast, 3);
    assert_eq!(voted_model.winning_vote_node, Some(node_b));
    let card_b_win = voted_model.planes[0]
        .iter()
        .find(|c| c.node_id == node_b)
        .unwrap();
    assert_eq!(card_b_win.vote_leader, VoteLeaderState::Leading);

    // Move forward to node_b and verify old entry flips to Cleared.
    run.move_to_node(node_b).expect("legal move");
    let moved_model = PlaneMapViewModel::from_run(&run, None);
    let old_entry = moved_model.planes[0]
        .iter()
        .find(|c| c.node_id == entry_card.node_id)
        .unwrap();
    assert_eq!(old_entry.reachability, NodeReachability::Cleared);
    assert_eq!(moved_model.current_node, node_b);

    let a11y = voted_model.to_accesskit_node();
    assert_eq!(a11y.role(), Role::Region);
    assert!(a11y.label().unwrap().contains("Plane 1 of 3"));
    assert!(a11y.description().unwrap().contains("3 vote(s) cast"));
}

#[test]
fn divergent_hud_tracks_equation_progression_day_night_protocol_and_curios() {
    let mut run = sample_coop_run();
    run.add_boon(sample_boon());
    run.add_curio(Curio {
        id: "curio-compass".to_owned(),
        name: "Astral Compass".to_owned(),
        kind: CurioKind::Weighted {
            target_path: HsrPath::Hunt,
        },
        summary: "Favors Hunt blessings.".to_owned(),
    });

    // Initially Dormant (0 Hunt, 0 Preservation) & Day phase & Protocol 4.
    let dormant = DivergentHudModel::from_run(&run);
    assert_eq!(dormant.protocol.level, 4);
    assert_eq!(dormant.protocol.label, "Protocol 4");
    assert_eq!(dormant.day_night_phase, DayNightPhase::Day);
    assert_eq!(dormant.boons[0].active_bonus, "+20% speed at dawn");
    assert_eq!(dormant.dormant_equation_count, 1);
    assert_eq!(dormant.active_equation_count, 0);
    assert_eq!(dormant.expanded_equation_count, 0);
    assert_eq!(dormant.equations[0].status, EquationStatus::Dormant);
    assert_eq!(dormant.curios.len(), 1);

    // Add 2 Hunt (base) + 1 Preservation (base) across co-op seats -> Active.
    run.add_blessing(
        seat_id(0),
        make_blessing("h1", HsrPath::Hunt, BlessingEnhancement::Base),
    )
    .unwrap();
    run.add_blessing(
        seat_id(1),
        make_blessing("h2", HsrPath::Hunt, BlessingEnhancement::Base),
    )
    .unwrap();
    run.add_blessing(
        seat_id(2),
        make_blessing("p1", HsrPath::Preservation, BlessingEnhancement::Base),
    )
    .unwrap();
    let active = DivergentHudModel::from_run(&run);
    assert_eq!(active.equations[0].status, EquationStatus::Active);
    assert_eq!(active.active_equation_count, 1);
    assert_eq!(active.equations[0].primary_count, 2);
    assert_eq!(active.equations[0].secondary_count, 1);

    // Enhance past thresholds (add 1 Hunt base + 1 Preservation base) & flip Day -> Night.
    run.add_blessing(
        seat_id(0),
        make_blessing("h3", HsrPath::Hunt, BlessingEnhancement::Base),
    )
    .unwrap();
    run.add_blessing(
        seat_id(1),
        make_blessing("p2", HsrPath::Preservation, BlessingEnhancement::Base),
    )
    .unwrap();
    run.advance_day_night_cycle();

    let expanded = DivergentHudModel::from_run(&run);
    assert_eq!(expanded.equations[0].status, EquationStatus::Expanded);
    assert_eq!(expanded.expanded_equation_count, 1);
    assert_eq!(expanded.day_night_phase, DayNightPhase::Night);
    assert_eq!(expanded.phase_badge, "Golden Blood: Night");
    assert_eq!(expanded.boons[0].active_bonus, "+25% crit damage at dusk");

    let a11y = expanded.to_accesskit_node();
    assert_eq!(a11y.role(), Role::Region);
    assert!(a11y.label().unwrap().contains("Protocol 4"));
    assert!(a11y.description().unwrap().contains("1 expanded"));
}

#[test]
fn currency_shop_computes_exact_interest_breakpoints_lock_merge_badges_bonds_and_anvil() {
    assert_eq!(INTEREST_THRESHOLDS, [10, 20, 30, 40, 50]);

    // Exact breakpoint math requested: 27g -> 2 earned, 3g to 30g.
    let bp27 = InterestBreakpoint::compute(27, 5);
    assert_eq!(bp27.interest_earned, 2);
    assert_eq!(bp27.active_threshold, 20);
    assert_eq!(bp27.next_breakpoint_gold, Some(30));
    assert_eq!(bp27.gold_to_next_breakpoint, Some(3));
    assert_eq!(bp27.cap_state, InterestCapState::BelowCap);

    // At 50g cap reached.
    let bp50 = InterestBreakpoint::compute(50, 5);
    assert_eq!(bp50.interest_earned, 5);
    assert_eq!(bp50.next_breakpoint_gold, None);
    assert_eq!(bp50.gold_to_next_breakpoint, None);
    assert_eq!(bp50.cap_state, InterestCapState::AtCap);

    // Expanded cap (CompoundDividend +2 -> cap 7).
    let bp55 = InterestBreakpoint::compute(55, 7);
    assert_eq!(bp55.interest_earned, 5);
    assert_eq!(bp55.next_breakpoint_gold, Some(60));
    assert_eq!(bp55.gold_to_next_breakpoint, Some(5));

    let pool = default_unit_pool();
    let march = pool.iter().find(|u| u.unit_id == "march_7th").unwrap();
    let dan_heng = pool.iter().find(|u| u.unit_id == "dan_heng").unwrap();
    let asta = pool.iter().find(|u| u.unit_id == "asta").unwrap();

    let mut wallet = EconomyWallet::new(27);
    wallet.shop_locked = ShopLockState::Locked;
    wallet.streak = StreakState::WinStreak(4);
    wallet.apply_investment_strategy(InvestmentStrategy::ExpandedBench { extra_slots: 2 });

    let mut board = CurrencyBoard::new(99);
    // 2 copies of March 7th (one OnField, one Bench) -> PairOwned badge on shop offer!
    board.add_unit_direct(march, StarRank::One, UnitPosition::OnField);
    board.add_unit_direct(march, StarRank::One, UnitPosition::Bench);
    // Dan Heng OffField -> AstralExpress has 1 OnField + 1 OffField = 2 unique deployed (Bronze)!
    board.add_unit_direct(dan_heng, StarRank::One, UnitPosition::OffField);
    // Extra Asta on Bench must NOT count toward deployed bonds.
    board.add_unit_direct(asta, StarRank::One, UnitPosition::Bench);

    board.shop = vec![
        ShopOffer {
            slot: 0,
            unit: march.clone(),
            purchased: OfferState::Available,
        },
        ShopOffer {
            slot: 1,
            unit: dan_heng.clone(),
            purchased: OfferState::Available,
        },
        ShopOffer {
            slot: 2,
            unit: asta.clone(),
            purchased: OfferState::Sold,
        },
    ];

    let model = CurrencyShopViewModel::from_wallet_and_board(
        0,
        &wallet,
        &board,
        &[
            EquipmentComponent::StarlightCore,
            EquipmentComponent::AmberPlate,
        ],
        Some([
            EquipmentComponent::AmberPlate,
            EquipmentComponent::StarlightCore,
        ]),
    );

    assert_eq!(model.gold, 27);
    assert_eq!(model.shop_lock, ShopLockState::Locked);
    assert_eq!(model.interest.interest_earned, 2);
    assert_eq!(model.interest.gold_to_next_breakpoint, Some(3));
    assert_eq!(model.streak_ladder.active_bonus, 2);
    assert!(
        model
            .streak_ladder
            .ladder
            .iter()
            .any(|e| e.min_streak == 4 && e.state == StreakStepState::Active)
    );

    // Star-Merge pair highlight badges.
    assert_eq!(
        model.offers[0].merge_badge,
        StarMergeBadge::PairOwned { owned_one_stars: 2 }
    );
    assert_eq!(
        model.offers[1].merge_badge,
        StarMergeBadge::SingleOwned { owned_one_stars: 1 }
    );
    assert_eq!(model.offers[2].merge_badge, StarMergeBadge::None);

    // Bond tracker splits OnField vs OffField and ignores Bench.
    let astral = model
        .bonds
        .iter()
        .find(|b| b.trait_kind == BondTrait::AstralExpress)
        .unwrap();
    assert_eq!(astral.count, 2);
    assert_eq!(astral.on_field_count, 1);
    assert_eq!(astral.off_field_count, 1);
    assert_eq!(astral.breakpoint, BondBreakpoint::Bronze);
    assert_eq!(astral.next_breakpoint, Some(4));

    // Symmetric synthesis preview regardless of selection order.
    let forward = SynthesisAnvilPreview::preview(
        EquipmentComponent::StarlightCore,
        EquipmentComponent::AmberPlate,
    );
    let reverse = model.synthesis_preview.as_ref().unwrap();
    assert_eq!(forward.result, reverse.result);
    assert_eq!(reverse.result.id, "radiant_aegis");

    let a11y = model.to_accesskit_node();
    assert_eq!(a11y.role(), Role::Region);
    assert!(a11y.label().unwrap().contains("27g"));
    assert!(a11y.label().unwrap().contains("Locked"));
    assert!(a11y.description().unwrap().contains("3g to 30g"));
}

#[test]
fn trashy_raccoon_hud_strictly_redacts_covert_allegiance_from_loyalists() {
    let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: 80,
        max_syndicate_size: 2,
    };
    let mut raid = PvPvERaidState::new(rule, [seat_id(0), seat_id(1), seat_id(2)], 120, 100);

    // Seat 1 becomes covert raccoon, skims 40g (+20 suspicion -> Calm), slips curio (+30 -> 50 Shifty).
    raid.apply_action(seat_id(1), RaccoonAction::EnterCovertRaccoon)
        .unwrap();
    raid.apply_action(seat_id(1), RaccoonAction::SkimSharedLoot { amount: 40 })
        .unwrap();
    raid.apply_action(
        seat_id(1),
        RaccoonAction::SlipNegativeCurio {
            victim: seat_id(2),
            curio_id: "rusted-trash-lid".to_owned(),
        },
    )
    .unwrap();

    // Loyalist viewer (seat 0): MUST see ONLY SuspicionTier::Shifty for seat 1, zero covert leak!
    let loyalist_hud = TrashyRaccoonHudModel::from_raid_state(&raid, 0).unwrap();
    let seat1_as_loyalist = loyalist_hud.seats.iter().find(|s| s.seat_id == 1).unwrap();
    assert_eq!(
        seat1_as_loyalist.viewer_relation,
        SeatViewerRelation::OtherSeat
    );
    assert_eq!(
        seat1_as_loyalist.role,
        SeatDisplayRole::LoyalistOrUnproven {
            suspicion_tier: SuspicionTier::Shifty
        }
    );
    assert_eq!(loyalist_hud.extraction_progress.current_stash, 0);
    assert_eq!(loyalist_hud.extraction_progress.percent_complete, 0);
    assert!(loyalist_hud.own_planted_curios.is_empty());

    // Neither seat 1's serialized card, full HUD JSON, nor AccessKit node may leak covert status,
    // exact suspicion (50), stolen stash (40), or contraband curio.
    let seat1_json = serde_json::to_string(seat1_as_loyalist).unwrap();
    assert!(!seat1_json.contains("covert"));
    assert!(!seat1_json.contains("stolen_gold"));
    assert!(!seat1_json.contains("50"));
    assert!(!seat1_json.contains("40"));

    let loyalist_json = serde_json::to_string(&loyalist_hud).unwrap();
    assert!(!loyalist_json.contains("self_covert_raccoon"));
    assert!(!loyalist_json.contains("stolen_gold"));
    assert!(!loyalist_json.contains("contraband_curios"));
    assert!(!loyalist_json.contains("rusted-trash-lid"));
    let loyalist_a11y = loyalist_hud.to_accesskit_node();
    assert!(!loyalist_a11y.description().unwrap().contains("covert"));
    assert!(!loyalist_a11y.description().unwrap().contains("40"));
    assert!(!loyalist_a11y.description().unwrap().contains("50"));
    assert_eq!(loyalist_a11y.live(), None);

    // Self covert viewer (seat 1): sees exact suspicion, stolen gold, extraction progress.
    let covert_hud = TrashyRaccoonHudModel::from_raid_state(&raid, 1).unwrap();
    let seat1_as_self = covert_hud.seats.iter().find(|s| s.seat_id == 1).unwrap();
    assert_eq!(seat1_as_self.viewer_relation, SeatViewerRelation::SelfSeat);
    assert_eq!(
        seat1_as_self.role,
        SeatDisplayRole::SelfCovertRaccoon {
            suspicion: 50,
            suspicion_tier: SuspicionTier::Shifty,
            stolen_gold: 40,
            contraband_curios: Vec::new(),
        }
    );
    assert_eq!(covert_hud.extraction_progress.current_stash, 40);
    assert_eq!(covert_hud.extraction_progress.percent_complete, 50);
    assert_eq!(
        covert_hud.extraction_progress.status,
        ExtractionBarStatus::Accumulating
    );

    // Victim seat 2 sees only its own planted curio, still nothing about seat 1's covert status.
    let victim_hud = TrashyRaccoonHudModel::from_raid_state(&raid, 2).unwrap();
    assert_eq!(
        victim_hud.own_planted_curios,
        vec!["rusted-trash-lid".to_owned()]
    );
    let seat1_as_victim = victim_hud.seats.iter().find(|s| s.seat_id == 1).unwrap();
    assert!(matches!(
        seat1_as_victim.role,
        SeatDisplayRole::LoyalistOrUnproven {
            suspicion_tier: SuspicionTier::Shifty
        }
    ));

    // Overt betrayal flips stinger cue & assertive AccessKit live region.
    raid.apply_action(
        seat_id(1),
        RaccoonAction::TriggerOvertBetrayal {
            mode: BetrayalMode::SoloHeist,
        },
    )
    .unwrap();
    let post_betrayal = TrashyRaccoonHudModel::from_raid_state(&raid, 0).unwrap();
    assert_eq!(
        post_betrayal.stinger_state,
        BetrayalStingerState::Triggered {
            cue_id: BETRAYAL_STINGER_CUE_ID.to_owned()
        }
    );
    assert_eq!(
        post_betrayal.to_accesskit_node().live(),
        Some(Live::Assertive)
    );
}

#[test]
fn trashy_raccoon_hud_fails_closed_for_unseated_viewer_and_pure_coop() {
    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PureCoOpOnly,
        [seat_id(0), seat_id(1)],
        50,
        100,
    );
    assert!(TrashyRaccoonHudModel::from_raid_state(&raid, 99).is_none());

    let coop_hud = TrashyRaccoonHudModel::from_raid_state(&raid, 0).unwrap();
    assert!(matches!(
        coop_hud.lobby_rule,
        LobbyRuleBadge::PureCoOpOnly { .. }
    ));
    assert_eq!(
        coop_hud.extraction_progress.status,
        ExtractionBarStatus::HiddenNoExtractionTarget
    );
    assert!(
        coop_hud
            .available_actions
            .iter()
            .all(|action| action.availability == ActionAvailability::DisabledPureCoOp)
    );
}

#[test]
fn onboarding_hints_adapt_verbosity_across_guidance_levels() {
    let handheld = RoguelikeOnboardingHints::for_level(GuidanceLevel::HandHeld);
    let contextual = RoguelikeOnboardingHints::for_level(GuidanceLevel::ContextualHints);
    let on_demand = RoguelikeOnboardingHints::for_level(GuidanceLevel::CoachOnDemand);
    let experienced = RoguelikeOnboardingHints::for_level(GuidanceLevel::Experienced);

    assert_eq!(handheld.visibility, HintVisibility::ProactiveExpanded);
    assert_eq!(contextual.visibility, HintVisibility::ContextualCompact);
    assert_eq!(on_demand.visibility, HintVisibility::OnDemandCollapsed);
    assert_eq!(experienced.visibility, HintVisibility::MinimalHidden);

    assert_eq!(handheld.hints.len(), 4);
    assert_eq!(contextual.hints.len(), 4);
    assert!(experienced.hints.is_empty());

    let handheld_len: usize = handheld.hints.iter().map(|h| h.body.len()).sum();
    let contextual_len: usize = contextual.hints.iter().map(|h| h.body.len()).sum();
    assert!(handheld_len > contextual_len);

    let topics: Vec<HintTopic> = handheld.hints.iter().map(|h| h.topic).collect();
    assert!(topics.contains(&HintTopic::DualPathEquations));
    assert!(topics.contains(&HintTopic::InterestBreakpoints));
    assert!(topics.contains(&HintTopic::StarMerge));
    assert!(topics.contains(&HintTopic::PvPvEOptIn));

    assert_eq!(handheld.to_accesskit_node().role(), Role::Status);
    assert!(
        experienced
            .to_accesskit_node()
            .description()
            .unwrap()
            .contains("hidden")
    );
}

#[test]
fn headless_bevy_app_syncs_view_models_and_accesskit_nodes() {
    let mut app = build_headless_roguelike_ui_app();
    app.update();

    // Initially empty run/ledger/raid with HandHeld onboarding hints.
    {
        let ui = app.world().resource::<RoguelikeUiState>();
        assert!(ui.plane_map.is_none());
        assert!(ui.divergent_hud.is_none());
        assert!(ui.currency_shop.is_none());
        assert!(ui.trashy_raccoon_hud.is_none());
        assert_eq!(ui.onboarding_hints.guidance_level, GuidanceLevel::HandHeld);
    }

    // Populate authoritative resources cleanly.
    let run = sample_coop_run();
    let entry_next = run.map.node(run.current_node).unwrap().next[0];
    let mut tally = MapVoteTally::new();
    tally.cast_vote(seat_id(0), entry_next);

    let mut ledger = CoOpRaidLedger::new(vec![seat_id(0), seat_id(1)], 27, 7).unwrap();
    let pool = default_unit_pool();
    let march = pool.iter().find(|u| u.unit_id == "march_7th").unwrap();
    let dan_heng = pool.iter().find(|u| u.unit_id == "dan_heng").unwrap();
    ledger.seat_mut(seat_id(0)).unwrap().board.add_unit_direct(
        march,
        StarRank::One,
        UnitPosition::OnField,
    );
    ledger.seat_mut(seat_id(1)).unwrap().board.add_unit_direct(
        dan_heng,
        StarRank::One,
        UnitPosition::OffField,
    );

    let mut raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 100,
            max_syndicate_size: 2,
        },
        [seat_id(0), seat_id(1)],
        80,
        100,
    );
    raid.apply_action(seat_id(1), RaccoonAction::EnterCovertRaccoon)
        .unwrap();

    app.world_mut().resource_mut::<RoguelikeRunResource>().0 = Some(run);
    app.world_mut().resource_mut::<MapVoteTallyResource>().0 = tally;
    app.world_mut().resource_mut::<CurrencyRaidResource>().0 = Some(ledger);
    app.world_mut().resource_mut::<PvPvERaidResource>().0 = Some(raid);
    {
        let mut cfg = app.world_mut().resource_mut::<RoguelikeUiConfig>();
        cfg.viewer_seat = 0;
        cfg.guidance_level = GuidanceLevel::Experienced;
        cfg.bond_scope = BondDisplayScope::CoOpPooled;
        cfg.synthesis_selection = Some([
            EquipmentComponent::HuntFeather,
            EquipmentComponent::VoidPrism,
        ]);
    }

    app.update();

    let ui = app.world().resource::<RoguelikeUiState>();
    assert_eq!(
        ui.plane_map.as_ref().unwrap().winning_vote_node,
        Some(entry_next)
    );
    assert_eq!(ui.divergent_hud.as_ref().unwrap().protocol.level, 4);
    let shop = ui.currency_shop.as_ref().unwrap();
    assert_eq!(shop.interest.gold_to_next_breakpoint, Some(3));
    assert_eq!(
        shop.synthesis_preview.as_ref().unwrap().result.id,
        "rift_arrow"
    );
    let astral = shop
        .bonds
        .iter()
        .find(|b| b.trait_kind == BondTrait::AstralExpress)
        .unwrap();
    assert_eq!(astral.count, 2); // CoOpPooled combines seat 0 + seat 1!
    assert_eq!(
        ui.onboarding_hints.visibility,
        HintVisibility::MinimalHidden
    );

    // Seat 0 must NOT see seat 1's covert allegiance through the synced HUD.
    let seat1_card = ui
        .trashy_raccoon_hud
        .as_ref()
        .unwrap()
        .seats
        .iter()
        .find(|s| s.seat_id == 1)
        .unwrap();
    assert!(matches!(
        seat1_card.role,
        SeatDisplayRole::LoyalistOrUnproven { .. }
    ));

    // Verify AccessKit nodes on all 5 spawned UI panel entities updated cleanly.
    let plane_a11y = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, bevy::ecs::query::With<PlaneMapPanelNode>>()
        .single(app.world())
        .unwrap();
    assert!(plane_a11y.0.label().unwrap().contains("Plane 1 of 3"));

    let hud_a11y = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, bevy::ecs::query::With<DivergentHudPanelNode>>()
        .single(app.world())
        .unwrap();
    assert!(hud_a11y.0.label().unwrap().contains("Protocol 4"));

    let shop_a11y = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, bevy::ecs::query::With<CurrencyShopPanelNode>>()
        .single(app.world())
        .unwrap();
    assert!(shop_a11y.0.description().unwrap().contains("3g to 30g"));

    let pvpve_a11y = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, bevy::ecs::query::With<TrashyRaccoonPanelNode>>()
        .single(app.world())
        .unwrap();
    assert!(!pvpve_a11y.0.description().unwrap().contains("covert"));

    let hints_a11y = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, bevy::ecs::query::With<OnboardingHintsPanelNode>>()
        .single(app.world())
        .unwrap();
    assert_eq!(hints_a11y.0.role(), Role::Status);
    assert_eq!(hints_a11y.0.value(), Some("Experienced"));
}

#[test]
fn view_models_serde_json_round_trip() {
    let run = sample_coop_run();
    let plane_map = PlaneMapViewModel::from_run(&run, None);
    let divergent_hud = DivergentHudModel::from_run(&run);

    let wallet = EconomyWallet::new(34);
    let board = CurrencyBoard::new(11);
    let currency_shop = CurrencyShopViewModel::from_wallet_and_board(
        0,
        &wallet,
        &board,
        &[EquipmentComponent::ElationDie],
        Some([
            EquipmentComponent::ElationDie,
            EquipmentComponent::HarmonicTuningFork,
        ]),
    );

    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PureCoOpOnly,
        [seat_id(0), seat_id(1)],
        100,
        100,
    );
    let trashy_raccoon_hud = TrashyRaccoonHudModel::from_raid_state(&raid, 0).unwrap();
    let onboarding_hints = RoguelikeOnboardingHints::for_level(GuidanceLevel::ContextualHints);

    let snapshot = RoguelikeUiState {
        plane_map: Some(plane_map),
        divergent_hud: Some(divergent_hud),
        currency_shop: Some(currency_shop),
        trashy_raccoon_hud: Some(trashy_raccoon_hud),
        onboarding_hints,
    };

    let json = serde_json::to_string(&snapshot).expect("serialize RoguelikeUiState");
    let decoded: RoguelikeUiState =
        serde_json::from_str(&json).expect("deserialize RoguelikeUiState");
    assert_eq!(snapshot, decoded);
}
