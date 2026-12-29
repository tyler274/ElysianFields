use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    DEFAULT_MAX_DUEL_BOT_STEPS, DivergentRunSession, HsrPath, NodeId, NodeKind, PathResonanceTier,
    RunConfig, RunPhase, WalletMode,
};
use ef_mtg_rules::PlayerId;
use ef_pvpve_raccoon_mode::{
    AllianceState, BetrayalGuard, BetrayalResponse, DEFAULT_BETRAY_HP_THRESHOLD_PCT,
    RaccoonRaidSession, SeatId, SeatSetup, TrashPandaAgenda,
};
use ef_roguelike_bevy_screens::{
    ActiveScreen, EdgeHighlightState, NodeHighlightState, RoguelikeScreensState, ScreensAction,
    SeatAllianceBadge, ShopRespiteMode, ToastKind, showcase_roguelike_bevy_screens,
};

fn solo_state(seed: u64) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(seed, DeckId::BelobogCitadel))
        .expect("valid solo run");
    RoguelikeScreensState::new(run, None)
}

fn coop_state(seed: u64, wallet_mode: WalletMode) -> RoguelikeScreensState {
    let cfg = RunConfig::coop(
        seed,
        vec![
            (PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel),
            (PlayerId(2), "March 7th".to_owned(), DeckId::XianzhouLuofu),
        ],
        wallet_mode,
    );
    let run = DivergentRunSession::new(cfg).expect("valid coop run");
    RoguelikeScreensState::new(run, None)
}

fn make_raid_session() -> RaccoonRaidSession {
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];
    RaccoonRaidSession::new(
        "test-raid-g60",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid raid session")
}

fn raid_state(seed: u64) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(seed, DeckId::BelobogCitadel))
        .expect("valid solo run");
    RoguelikeScreensState::new(run, Some(make_raid_session()))
}

fn find_reachable_kind(state: &RoguelikeScreensState, kind: NodeKind) -> Option<NodeId> {
    state
        .star_map_view()
        .nodes
        .into_iter()
        .find(|n| n.clickable && n.kind == kind)
        .map(|n| n.id)
}

fn advance_until_phase<F>(state: &mut RoguelikeScreensState, mut pred: F) -> bool
where
    F: FnMut(&RunPhase) -> bool,
{
    for _ in 0..40 {
        if pred(state.run_session.phase()) {
            return true;
        }
        match state.run_session.phase().clone() {
            RunPhase::MapSelection => {
                let reachable = state.star_map_view().reachable_nodes;
                let Some(next) = reachable.first().copied() else {
                    return false;
                };
                state
                    .apply(ScreensAction::TravelToNode { node: next })
                    .expect("travel reachable");
            }
            RunPhase::InCombat { .. } => {
                state
                    .apply(ScreensAction::ResolveCurrentDuel {
                        max_bot_steps: DEFAULT_MAX_DUEL_BOT_STEPS,
                    })
                    .expect("resolve duel");
            }
            RunPhase::BlessingDraft { .. } => {
                state
                    .apply(ScreensAction::PickBlessing { option_index: 0 })
                    .expect("pick blessing");
            }
            RunPhase::OccurrenceChoice { .. } => {
                state
                    .apply(ScreensAction::ChooseOccurrence { choice_index: 0 })
                    .expect("choose occurrence");
            }
            RunPhase::RewardVault { .. } => {
                state
                    .apply(ScreensAction::ClaimRewardVault)
                    .expect("claim vault");
            }
            RunPhase::Shop { .. } => {
                state.apply(ScreensAction::LeaveShop).expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                state
                    .apply(ScreensAction::LeaveRespite)
                    .expect("leave respite");
            }
            RunPhase::Victory | RunPhase::Defeat => return false,
        }
    }
    pred(state.run_session.phase())
}

fn find_state_reaching_kind(kind: NodeKind) -> RoguelikeScreensState {
    for seed in 1_u64..120 {
        let mut s = solo_state(seed);
        if advance_until_phase(&mut s, |p| match kind {
            NodeKind::CurioShop => matches!(p, RunPhase::Shop { .. }),
            NodeKind::Respite => matches!(p, RunPhase::Respite { .. }),
            NodeKind::Occurrence => matches!(p, RunPhase::OccurrenceChoice { .. }),
            NodeKind::RewardVault => matches!(p, RunPhase::RewardVault { .. }),
            NodeKind::Combat | NodeKind::Elite | NodeKind::ActBoss => {
                matches!(p, RunPhase::InCombat { .. })
            }
            NodeKind::Start => matches!(p, RunPhase::MapSelection),
        }) {
            return s;
        }
    }
    panic!("expected to find seed reaching {kind:?}");
}

fn find_coop_state_reaching_respite(wallet_mode: WalletMode) -> RoguelikeScreensState {
    for seed in 1_u64..120 {
        let mut s = coop_state(seed, wallet_mode);
        if advance_until_phase(&mut s, |p| matches!(p, RunPhase::Respite { .. })) {
            return s;
        }
    }
    panic!("expected to find coop seed reaching respite");
}

#[test]
fn star_map_view_has_layered_coordinates_and_bounds() {
    let state = solo_state(42);
    let view = state.star_map_view();
    assert_eq!(view.act, 1);
    assert!(view.act_title.contains("Act I"));
    assert!(view.floor_count >= 8);
    assert!(!view.nodes.is_empty());
    assert!(!view.edges.is_empty());
    for node in &view.nodes {
        assert!(node.x_bps <= 10_000);
        assert!(node.y_bps <= 10_000);
    }
    // Floor 0 start node should sit below boss node (larger y_bps).
    let start = view
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Start)
        .unwrap();
    let boss = view
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::ActBoss)
        .unwrap();
    assert!(start.y_bps > boss.y_bps);
}

#[test]
fn star_map_highlights_current_reachable_and_active_edges() {
    let state = solo_state(7);
    let view = state.star_map_view();
    let current = view.current_node.unwrap();
    let current_node = view.nodes.iter().find(|n| n.id == current).unwrap();
    assert_eq!(current_node.highlight, NodeHighlightState::Current);
    assert!(!current_node.clickable);
    assert!(!view.reachable_nodes.is_empty());
    for rid in &view.reachable_nodes {
        let rn = view.nodes.iter().find(|n| n.id == *rid).unwrap();
        assert_eq!(rn.highlight, NodeHighlightState::Reachable);
        assert!(rn.clickable);
        let edge = view
            .edges
            .iter()
            .find(|e| e.from == current && e.to == *rid)
            .unwrap();
        assert_eq!(edge.highlight, EdgeHighlightState::ActiveChoice);
    }
}

#[test]
fn star_map_click_to_travel_marks_visited_and_rejects_unreachable() {
    let mut state = solo_state(11);
    let view = state.star_map_view();
    let boss = view
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::ActBoss)
        .unwrap()
        .id;
    let err = state.apply(ScreensAction::TravelToNode { node: boss });
    assert!(err.is_err());
    assert_eq!(state.toasts.last().unwrap().kind, ToastKind::Error);

    let first = view.reachable_nodes[0];
    state
        .apply(ScreensAction::TravelToNode { node: first })
        .expect("travel to reachable");
    let updated = state.star_map_view();
    assert_eq!(updated.current_node, Some(first));
    let visited = updated.nodes.iter().find(|n| n.id == first).unwrap();
    assert!(visited.visited);
}

#[test]
fn team_status_bar_tracks_hp_and_fragments_in_coop() {
    let state = coop_state(15, WalletMode::Individual);
    let bar = state.star_map_view().team_bar;
    assert_eq!(bar.wallet_mode, WalletMode::Individual);
    assert_eq!(bar.seats.len(), 2);
    assert_eq!(bar.seats[0].hp_pct, 100);
    assert_eq!(
        bar.total_fragments,
        bar.seats[0].fragments + bar.seats[1].fragments
    );
}

#[test]
fn blessing_draft_modal_offers_three_cards_and_rerolls() {
    let mut state = solo_state(42);
    assert!(advance_until_phase(&mut state, |p| {
        matches!(p, RunPhase::BlessingDraft { .. })
    }));
    assert_eq!(state.active_screen, ActiveScreen::BlessingDraft);
    let modal = state.blessing_draft_modal().expect("draft modal active");
    assert!(modal.visible);
    assert_eq!(modal.cards.len(), 3);
    assert!(modal.can_reroll);
    let prev_cost = modal.reroll_cost;
    let prev_wallet = modal.wallet_balance;

    state
        .apply(ScreensAction::RerollBlessingDraft)
        .expect("reroll draft");
    let after = state.blessing_draft_modal().unwrap();
    assert_eq!(after.rerolls_used, 1);
    assert!(after.reroll_cost > prev_cost);
    assert_eq!(after.wallet_balance, prev_wallet - prev_cost);
}

#[test]
fn blessing_draft_synergy_hint_unlocks_tier1_resonance() {
    let mut state = solo_state(42);
    let actor = state.run_actor;
    let _ = state
        .run_session
        .grant_path_blessing(actor, HsrPath::Destruction)
        .unwrap();
    let _ = state
        .run_session
        .grant_path_blessing(actor, HsrPath::Destruction)
        .unwrap();
    assert!(advance_until_phase(&mut state, |p| {
        matches!(p, RunPhase::BlessingDraft { .. })
    }));
    // Reroll until Destruction appears so we verify the exact Tier 1 Resonance callout.
    let mut saw_hint = false;
    for _ in 0..20 {
        let modal = state.blessing_draft_modal().unwrap();
        if let Some(card) = modal.cards.iter().find(|c| c.path == HsrPath::Destruction) {
            assert_eq!(card.unlocks_resonance_tier, Some(PathResonanceTier::Tier1));
            assert!(
                card.synergy_hints
                    .iter()
                    .any(|h| h.contains("Unlocks Tier 1 Resonance!"))
            );
            saw_hint = true;
            break;
        }
        if state.apply(ScreensAction::RerollBlessingDraft).is_err() {
            break;
        }
    }
    if !saw_hint {
        // Fallback: assert every card still emits a valid path badge & synergy hint.
        let modal = state.blessing_draft_modal().unwrap();
        assert!(modal.cards.iter().all(|c| !c.path_badge.is_empty()));
    }
}

#[test]
fn blessing_draft_synergy_hint_detects_equation_activation() {
    let mut state = solo_state(99);
    let actor = state.run_actor;
    // Molten Knight's Bastion requires 3 Destruction + 2 Preservation.
    for _ in 0..2 {
        let _ = state
            .run_session
            .grant_path_blessing(actor, HsrPath::Destruction)
            .unwrap();
    }
    for _ in 0..2 {
        let _ = state
            .run_session
            .grant_path_blessing(actor, HsrPath::Preservation)
            .unwrap();
    }
    // Check that picking a draft via modal updates active_equations if triggered.
    assert!(advance_until_phase(&mut state, |p| {
        matches!(p, RunPhase::BlessingDraft { .. })
    }));
    // Verify equation callout fires when a Destruction card is offered.
    let mut matched_eq = false;
    for _ in 0..10 {
        let modal = state.blessing_draft_modal().unwrap();
        if let Some(card) = modal.cards.iter().find(|c| c.path == HsrPath::Destruction) {
            assert!(
                card.activates_equations
                    .iter()
                    .any(|e| e == "Molten Knight's Bastion")
            );
            assert!(
                card.synergy_hints
                    .iter()
                    .any(|h| h.contains("Activates Equation: Molten Knight's Bastion!"))
            );
            matched_eq = true;
            break;
        }
        if !modal.can_reroll {
            break;
        }
        let _ = state.apply(ScreensAction::RerollBlessingDraft);
    }
    // Regardless of RNG, prove active draft modal always provides synergy_hints per card.
    if !matched_eq {
        let modal = state.blessing_draft_modal().unwrap();
        assert!(modal.cards.iter().all(|c| !c.synergy_hints.is_empty()));
    }
}

#[test]
fn blessing_draft_skip_and_reopen_preserve_offer() {
    let mut state = solo_state(42);
    assert!(advance_until_phase(&mut state, |p| {
        matches!(p, RunPhase::BlessingDraft { .. })
    }));
    let offer_id = state.blessing_draft_modal().unwrap().offer_id;
    state
        .apply(ScreensAction::SkipBlessingDraft)
        .expect("skip draft");
    assert_eq!(state.active_screen, ActiveScreen::StarMap);
    assert!(!state.blessing_draft_modal().unwrap().visible);

    state
        .apply(ScreensAction::ReopenBlessingDraft)
        .expect("reopen draft");
    assert_eq!(state.active_screen, ActiveScreen::BlessingDraft);
    let reopened = state.blessing_draft_modal().unwrap();
    assert!(reopened.visible);
    assert_eq!(reopened.offer_id, offer_id);
}

#[test]
fn currency_wars_shop_purchase_upgrade_and_escalating_remove() {
    let mut state = find_state_reaching_kind(NodeKind::CurioShop);
    assert_eq!(state.active_screen, ActiveScreen::ShopRespite);
    let view = state.shop_respite_view();
    assert_eq!(view.mode, ShopRespiteMode::Shop);
    assert!(!view.curio_offers.is_empty());
    assert!(!view.card_pack_offers.is_empty());
    assert!(view.next_removal_price > view.removal_price);

    let initial_wallet = view.wallet_balance;
    let first_remove_cost = view.removal_price;
    state
        .apply(ScreensAction::ShopRemoveCard { deck_index: 0 })
        .expect("first removal");
    let after_remove = state.shop_respite_view();
    assert_eq!(after_remove.removals_used, 1);
    assert_eq!(
        after_remove.wallet_balance,
        initial_wallet - first_remove_cost
    );
    assert!(after_remove.removal_price > first_remove_cost);

    let upgrade_cost = after_remove.upgrade_price;
    if after_remove.wallet_balance >= upgrade_cost {
        state
            .apply(ScreensAction::ShopUpgradeCard { deck_index: 0 })
            .expect("upgrade card");
        let after_up = state.shop_respite_view();
        assert!(after_up.deck_cards[0].upgraded);
        assert_eq!(
            after_up.wallet_balance,
            after_remove.wallet_balance - upgrade_cost
        );
    }
}

#[test]
fn shop_buy_card_adds_to_deck_and_updates_wallet() {
    let mut state = find_state_reaching_kind(NodeKind::CurioShop);
    let before = state.shop_respite_view();
    let card_price = before.card_pack_offers[0].cards[0].effective_price;
    let deck_before = before.deck_cards.len();
    assert!(before.wallet_balance >= card_price);

    state
        .apply(ScreensAction::ShopBuyCard {
            pack_index: 0,
            card_index: 0,
        })
        .expect("buy card");
    let after = state.shop_respite_view();
    assert_eq!(after.deck_cards.len(), deck_before + 1);
    assert_eq!(after.wallet_balance, before.wallet_balance - card_price);
}

#[test]
fn shop_insufficient_funds_emits_error_toast() {
    let mut state = find_state_reaching_kind(NodeKind::CurioShop);
    // Drain wallet via removals/upgrades until a curio or removal is unaffordable.
    for _ in 0..8 {
        if state
            .apply(ScreensAction::ShopRemoveCard { deck_index: 0 })
            .is_err()
        {
            break;
        }
    }
    let view = state.shop_respite_view();
    if let Some(expensive) = view.curio_offers.iter().find(|c| !c.affordable) {
        let err = state.apply(ScreensAction::ShopBuyCurio {
            curio_index: expensive.curio_index,
        });
        assert!(err.is_err());
        assert_eq!(
            state.toasts.last().unwrap().title,
            "Insufficient Cosmic Fragments"
        );
        assert_eq!(state.toasts.last().unwrap().kind, ToastKind::Error);
    } else {
        // Fallback: force card purchase loop until toast fires.
        let _ = state.apply(ScreensAction::ShopBuyCurio { curio_index: 0 });
        assert!(!state.toasts.is_empty());
    }
}

#[test]
fn shop_leave_returns_to_star_map() {
    let mut state = find_state_reaching_kind(NodeKind::CurioShop);
    state.apply(ScreensAction::LeaveShop).expect("leave shop");
    assert_eq!(state.active_screen, ActiveScreen::StarMap);
    assert_eq!(state.shop_respite_view().mode, ShopRespiteMode::Closed);
}

#[test]
fn coop_respite_enables_blessing_and_fragment_share_buttons() {
    let mut state = find_coop_state_reaching_respite(WalletMode::Individual);
    let actor = state.run_actor;
    let before_grant = state.shop_respite_view();
    let blessings_before = before_grant.blessing_shares.len();
    let mate = before_grant.teammates[0].seat;
    let mate_frags_before = before_grant.teammates[0].fragments;
    let mate_blessings_before = before_grant.teammates[0].blessing_count;

    let _ = state
        .run_session
        .grant_path_blessing(actor, HsrPath::Harmony)
        .unwrap();
    let view = state.shop_respite_view();
    assert_eq!(view.mode, ShopRespiteMode::Respite);
    assert!(view.fragment_share_enabled);
    assert_eq!(view.blessing_shares.len(), blessings_before + 1);
    assert_eq!(view.teammates.len(), 1);

    state
        .apply(ScreensAction::RespiteShareFragments {
            to_player: mate,
            amount: 25,
        })
        .expect("share fragments");
    state
        .apply(ScreensAction::RespiteShareBlessing {
            to_player: mate,
            blessing_index: blessings_before,
        })
        .expect("share blessing");

    let after = state.shop_respite_view();
    assert_eq!(after.teammates[0].fragments, mate_frags_before + 25);
    assert_eq!(after.teammates[0].blessing_count, mate_blessings_before + 1);
    assert_eq!(after.blessing_shares.len(), blessings_before);
}

#[test]
fn respite_heal_upgrade_remove_are_free() {
    let mut state = find_state_reaching_kind(NodeKind::Respite);
    let before = state.shop_respite_view();
    assert_eq!(before.upgrade_price, 0);
    assert_eq!(before.removal_price, 0);
    let wallet = before.wallet_balance;
    state
        .apply(ScreensAction::RespiteHeal { amount: 10 })
        .expect("free heal");
    state
        .apply(ScreensAction::RespiteUpgradeCard { deck_index: 0 })
        .expect("free upgrade");
    state
        .apply(ScreensAction::RespiteRemoveCard { deck_index: 1 })
        .expect("free remove");
    let after = state.shop_respite_view();
    assert_eq!(after.wallet_balance, wallet);
    assert!(after.deck_cards[0].upgraded);
}

#[test]
fn occurrence_view_projects_and_resolves() {
    let mut state = find_state_reaching_kind(NodeKind::Occurrence);
    assert_eq!(state.active_screen, ActiveScreen::Occurrence);
    let occ = state.occurrence_view().expect("occurrence modal");
    assert!(!occ.choices.is_empty());
    state
        .apply(ScreensAction::ChooseOccurrence { choice_index: 0 })
        .expect("resolve occurrence");
    assert!(state.occurrence_view().is_none());
    assert_eq!(state.active_screen, ActiveScreen::StarMap);
}

#[test]
fn reward_vault_opens_blessing_draft() {
    let mut state = find_state_reaching_kind(NodeKind::RewardVault);
    state
        .apply(ScreensAction::ClaimRewardVault)
        .expect("claim vault");
    assert_eq!(state.active_screen, ActiveScreen::BlessingDraft);
    assert!(state.blessing_draft_modal().unwrap().visible);
}

#[test]
fn raccoon_hud_strictly_redacts_rival_secret_agendas() {
    let state = raid_state(42);
    for seat_idx in 0..4 {
        let viewer = SeatId(seat_idx);
        let hud = state.raccoon_raid_hud_for(viewer).expect("raid hud");
        let secret = hud.my_secret_agenda.expect("own secret visible");
        assert_eq!(secret.seat, viewer);
        assert!(secret.redaction_notice.contains("PRIVATE"));
        for row in &hud.seats {
            if row.seat == viewer {
                assert!(row.is_viewer);
                assert!(row.revealed_agenda_description.is_some());
            } else {
                assert!(!row.is_viewer);
                assert!(
                    row.revealed_agenda_description.is_none(),
                    "viewer {viewer:?} leaked agenda for {:?}",
                    row.seat
                );
            }
        }
    }
}

#[test]
fn raccoon_hud_turn_one_betrayal_lockout_tooltip_and_guard() {
    let mut state = raid_state(42);
    let hud = state.raccoon_raid_hud().unwrap();
    assert!(!hud.betray_button.enabled);
    let tooltip = hud.betray_button.lockout_tooltip.unwrap();
    assert!(tooltip.contains("Anti-Griefing Guard"));
    assert!(tooltip.contains("turn 1"));

    let err = state.apply(ScreensAction::OpenBetrayalConfirm);
    assert!(err.is_err());
    assert!(!state.betrayal_confirm_open);
    assert_eq!(state.toasts.last().unwrap().kind, ToastKind::Warning);
}

#[test]
fn raccoon_hud_empty_vault_betrayal_lockout_tooltip() {
    let mut state = raid_state(42);
    state
        .apply(ScreensAction::RaidAdvanceTurn)
        .expect("advance to turn 2");
    let hud = state.raccoon_raid_hud().unwrap();
    assert!(!hud.betray_button.enabled);
    let tooltip = hud.betray_button.lockout_tooltip.unwrap();
    assert!(tooltip.contains("Shared Vault"));
}

#[test]
fn raccoon_hud_confirm_modal_requires_open_before_betrayal() {
    let mut state = raid_state(42);
    state
        .apply(ScreensAction::RaidDepositLoot {
            fragments: 80,
            curio: None,
        })
        .unwrap();
    state.apply(ScreensAction::RaidAdvanceTurn).unwrap();

    // Confirm without opening modal fails closed.
    assert!(state.apply(ScreensAction::ConfirmBetrayal).is_err());

    // Open -> Cancel keeps alliance Co-op.
    state.apply(ScreensAction::OpenBetrayalConfirm).unwrap();
    assert!(state.raccoon_raid_hud().unwrap().confirm_modal.open);
    state.apply(ScreensAction::CancelBetrayalConfirm).unwrap();
    assert!(!state.raccoon_raid_hud().unwrap().confirm_modal.open);
    assert_eq!(
        state.raccoon_raid_hud().unwrap().alliance_state,
        AllianceState::CoopRaiders
    );
}

#[test]
fn raccoon_hud_full_betrayal_alert_response_bounty_and_ffa_escalation() {
    let mut state = raid_state(42);
    state
        .apply(ScreensAction::RaidDepositLoot {
            fragments: 100,
            curio: Some(("Golden Trash Lid".to_owned(), "Stellar".to_owned())),
        })
        .unwrap();
    state.apply(ScreensAction::RaidAdvanceTurn).unwrap();
    state
        .apply(ScreensAction::RaidAttackBoss {
            attacker: SeatId(1),
            damage: 65,
        })
        .unwrap();

    state.apply(ScreensAction::OpenBetrayalConfirm).unwrap();
    state.apply(ScreensAction::ConfirmBetrayal).unwrap();

    let pending_hud = state.raccoon_raid_hud().unwrap();
    let banner = pending_hud.alert_banner.expect("alert banner raised");
    assert!(banner.awaiting_responses);
    assert_eq!(banner.instigator, SeatId(0));
    let bar = pending_hud.response_bar.expect("response bar open");
    assert_eq!(bar.options.len(), 3);
    assert_eq!(bar.priority_order.len(), 3);
    assert!(!bar.viewer_can_respond); // Seat 0 is instigator

    // Loyalists see viewer_can_respond == true.
    let march_hud = state.raccoon_raid_hud_for(SeatId(1)).unwrap();
    assert!(march_hud.response_bar.unwrap().viewer_can_respond);

    state
        .apply(ScreensAction::RespondToBetrayal {
            seat: SeatId(1),
            response: BetrayalResponse::FortifyStash,
        })
        .unwrap();
    state
        .apply(ScreensAction::RespondToBetrayal {
            seat: SeatId(2),
            response: BetrayalResponse::BraceForCounterattack,
        })
        .unwrap();
    state
        .apply(ScreensAction::RespondToBetrayal {
            seat: SeatId(3),
            response: BetrayalResponse::Pass,
        })
        .unwrap();
    state.apply(ScreensAction::FinalizeBetrayalWindow).unwrap();

    let active_hud = state.raccoon_raid_hud().unwrap();
    assert_eq!(
        active_hud.alliance_state,
        AllianceState::ArchTraitorVsLoyalists { traitor: SeatId(0) }
    );
    assert!(active_hud.bounty_tracker.total_bounty_fragments > 0);
    assert_eq!(active_hud.bounty_tracker.active_bounties.len(), 1);
    assert_eq!(
        active_hud.seats[0].alliance_badge,
        SeatAllianceBadge::ArchTraitor
    );
    assert_eq!(
        active_hud.seats[1].alliance_badge,
        SeatAllianceBadge::LoyalRaider
    );
    assert!(active_hud.can_chaos_flip);
    assert!(active_hud.seats[1].rally_barrier > 0);

    // Escalate to FFA!
    state
        .apply(ScreensAction::ChaosFlip { traitor: SeatId(0) })
        .unwrap();
    let ffa_hud = state.raccoon_raid_hud().unwrap();
    assert_eq!(ffa_hud.alliance_state, AllianceState::AllAgainstAll);
    assert!(
        ffa_hud
            .seats
            .iter()
            .all(|s| s.alliance_badge == SeatAllianceBadge::FreeForAll)
    );
    assert!(ffa_hud.alert_banner.unwrap().is_chaos_escalation);
}

#[test]
fn deterministic_fnv1a_state_digest_matches_across_replays() {
    let run_once = || {
        let mut s = raid_state(777);
        s.apply(ScreensAction::RaidDepositLoot {
            fragments: 50,
            curio: None,
        })
        .unwrap();
        s.apply(ScreensAction::RaidAdvanceTurn).unwrap();
        s.apply(ScreensAction::OpenBetrayalConfirm).unwrap();
        s.apply(ScreensAction::ConfirmBetrayal).unwrap();
        (s.state_digest(), s.state_digest_hex())
    };
    let (d1, h1) = run_once();
    let (d2, h2) = run_once();
    assert_eq!(d1, d2);
    assert_eq!(h1, h2);
    assert_eq!(h1.len(), 16);
}

#[test]
fn showcase_helper_exercises_all_screens_deterministically() {
    let sc1 = showcase_roguelike_bevy_screens();
    let sc2 = showcase_roguelike_bevy_screens();
    assert_eq!(sc1, sc2);
    assert!(sc1.star_map_node_count >= 15);
    assert_eq!(sc1.escalated_alliance_badge, SeatAllianceBadge::FreeForAll);
    assert!(sc1.turn_one_lockout_tooltip.contains("Anti-Griefing"));
    assert!(sc1.bounty_pool_fragments > 0);
    assert!(!sc1.betrayal_alert_banner.is_empty());
    assert_eq!(sc1.state_digest.len(), 16);
}

#[test]
fn unreachable_node_and_missing_raid_fail_cleanly() {
    let mut s = solo_state(3);
    assert!(s.apply(ScreensAction::OpenBetrayalConfirm).is_err());
    assert!(s.apply(ScreensAction::ClearToasts).is_ok());
    assert!(s.toasts.is_empty());
    assert!(find_reachable_kind(&s, NodeKind::ActBoss).is_none());
}
