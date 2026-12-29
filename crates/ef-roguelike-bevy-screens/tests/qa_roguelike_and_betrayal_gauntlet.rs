//! Integrated G60 QA gauntlet covering:
//! 1. Full 3-Act Solo & 4-Player Co-op Divergent Universe roguelike soak (10 seeded runs)
//!    driven end-to-end through [`RoguelikeScreensState`].
//! 2. Adversarial Currency Wars economy exploit probes verifying clean rejection
//!    and zero balance corruption.
//! 3. Live Co-op -> 1v3 Arch-Traitor -> FFA PvPvE Trashy Raccoon betrayal soak
//!    (30 seeded 4-player raids) driven through [`RaccoonRaidHudView`].

use std::collections::BTreeSet;

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    BASE_BLESSING_REROLL_COST, CurrencyLedger, DivergentRunSession, HsrPath, NodeKind, RunConfig,
    RunError, RunPhase, WalletMode,
};
use ef_mtg_rules::PlayerId;
use ef_pvpve_raccoon_mode::{
    AllianceState, BetrayalGuard, BetrayalResponse, DEFAULT_BETRAY_HP_THRESHOLD_PCT,
    FORTIFY_BARRIER_BONUS, RALLY_BONUS_MANA, RALLY_CARDS_DRAWN, RaccoonRaidSession, RaidOutcome,
    RaidPhase, SeatId, SeatSetup, TrashPandaAgenda,
};
use ef_roguelike_bevy_screens::{
    ActiveScreen, EdgeHighlightState, NodeHighlightState, RaccoonRaidHudView,
    RoguelikeScreensState, ScreensAction, SeatAllianceBadge, ShopRespiteMode, ToastKind,
};

struct Xorshift64(u64);

impl Xorshift64 {
    fn new(seed: u64) -> Self {
        let mixed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
        Self(if mixed == 0 { 0xdead_beef } else { mixed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, upper: u64) -> u64 {
        if upper == 0 {
            0
        } else {
            self.next_u64() % upper
        }
    }
}

fn solo_config(seed: u64, starting_hp: i32, starting_fragments: u64) -> RunConfig {
    RunConfig {
        seed,
        players: vec![(PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments,
        starting_hp,
    }
}

fn coop4_config(
    seed: u64,
    wallet_mode: WalletMode,
    starting_hp: i32,
    starting_fragments: u64,
) -> RunConfig {
    RunConfig {
        seed,
        players: vec![
            (PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel),
            (PlayerId(2), "March 7th".to_owned(), DeckId::XianzhouLuofu),
            (PlayerId(3), "Dan Heng".to_owned(), DeckId::AstralExpress),
            (PlayerId(4), "Welt".to_owned(), DeckId::PenaconyReverie),
        ],
        wallet_mode,
        regular_floors_per_act: 6,
        starting_fragments,
        starting_hp,
    }
}

fn four_player_raid_setups(rng: &mut Xorshift64) -> Vec<SeatSetup> {
    let names = ["Stelle", "March 7th", "Dan Heng", "Silver Wolf"];
    (0..4)
        .map(|idx| {
            let agenda = match idx {
                0 => TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                    hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
                },
                1 => TrashPandaAgenda::SurviveAsLoyalTrailblazer,
                2 => TrashPandaAgenda::DealKillingBlowToBoss,
                _ => TrashPandaAgenda::HoardCurios { target: 2 },
            };
            SeatSetup {
                seat: SeatId(idx),
                name: names[idx as usize].to_owned(),
                max_hp: 45 + (rng.range(16) as u32),
                starting_fragments: 5 + rng.range(15),
                agenda,
            }
        })
        .collect()
}

fn new_raid_screens_state(run_seed: u64, raid: RaccoonRaidSession) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(solo_config(run_seed, 50, 120)).expect("valid solo run");
    let mut state = RoguelikeScreensState::new(run, Some(raid));
    state
        .apply(ScreensAction::SwitchScreen {
            screen: ActiveScreen::RaccoonRaidHud,
        })
        .expect("switch to raid hud");
    state
}

#[derive(Debug, Default)]
struct RunTelemetry {
    blessing_rerolls: usize,
    equation_activations: usize,
    occurrences: usize,
    shop_purchases: usize,
    shop_upgrades: usize,
    shop_removals: usize,
    respite_trades: usize,
    acts_seen: BTreeSet<u8>,
}

fn verify_run_invariants_step(state: &RoguelikeScreensState, label: &str) {
    state
        .run_session
        .verify_invariants()
        .unwrap_or_else(|err| panic!("invariants violated at {label}: {err}"));
    state
        .run_session
        .ledger()
        .verify_conservation()
        .unwrap_or_else(|err| panic!("ledger conservation violated at {label}: {err}"));
}

fn drive_full_three_act_run(config: RunConfig, bot_steps: usize) -> (u64, RunTelemetry, RunPhase) {
    let is_coop = config.players.len() > 1;
    let wallet_mode = config.wallet_mode;
    let mut rng = Xorshift64::new(config.seed ^ 0xA5A5_1234_5678_9ABC);
    let session = DivergentRunSession::new(config).expect("valid run config");
    let mut state = RoguelikeScreensState::new(session, None);
    let mut telemetry = RunTelemetry::default();

    // Seed Path progress toward "Molten Knight's Bastion" (3 Destruction + 2 Preservation)
    // so every soaked run exercises Dual-Path Equation activation during live play.
    let lead = state.run_actor;
    let _ = state
        .run_session
        .grant_path_blessing(lead, HsrPath::Destruction)
        .expect("grant destruction 1");
    let _ = state
        .run_session
        .grant_path_blessing(lead, HsrPath::Destruction)
        .expect("grant destruction 2");
    let _ = state
        .run_session
        .grant_path_blessing(lead, HsrPath::Preservation)
        .expect("grant preservation 1");
    let _ = state
        .run_session
        .grant_path_blessing(lead, HsrPath::Preservation)
        .expect("grant preservation 2");
    let _ = state
        .run_session
        .grant_path_blessing(lead, HsrPath::Destruction)
        .expect("grant destruction 3");
    let active_eqs = state.run_session.active_equations(lead);
    if active_eqs
        .iter()
        .any(|e| e.name == "Molten Knight's Bastion")
    {
        telemetry.equation_activations += 1;
    }

    let mut rerolled_once = false;
    for step in 0..160 {
        verify_run_invariants_step(&state, &format!("step-{step}"));
        telemetry.acts_seen.insert(state.run_session.current_act());

        match state.run_session.phase().clone() {
            RunPhase::MapSelection => {
                let view = state.star_map_view();
                assert!(view.travel_enabled);
                assert!(!view.reachable_nodes.is_empty());
                assert_eq!(view.act, state.run_session.current_act());
                for node in &view.nodes {
                    assert!(node.x_bps <= 10_000);
                    assert!(node.y_bps <= 10_000);
                }
                if let Some(current) = view.current_node {
                    let cur_view = view
                        .nodes
                        .iter()
                        .find(|n| n.id == current)
                        .expect("current node present");
                    assert_eq!(cur_view.highlight, NodeHighlightState::Current);
                    assert!(!cur_view.clickable);
                    for &rid in &view.reachable_nodes {
                        let edge = view
                            .edges
                            .iter()
                            .find(|e| e.from == current && e.to == rid)
                            .expect("edge to reachable node");
                        assert_eq!(edge.highlight, EdgeHighlightState::ActiveChoice);
                    }
                }
                // Prefer unexercised utility node kinds so each 3-Act run covers Shop,
                // Occurrence, Respite, and RewardVault before climbing to ActBoss.
                let pick = view
                    .nodes
                    .iter()
                    .find(|n| {
                        n.clickable
                            && n.kind == NodeKind::CurioShop
                            && telemetry.shop_purchases == 0
                    })
                    .or_else(|| {
                        view.nodes.iter().find(|n| {
                            n.clickable
                                && n.kind == NodeKind::Respite
                                && telemetry.respite_trades == 0
                        })
                    })
                    .or_else(|| {
                        view.nodes.iter().find(|n| {
                            n.clickable
                                && n.kind == NodeKind::Occurrence
                                && telemetry.occurrences == 0
                        })
                    })
                    .or_else(|| {
                        view.nodes
                            .iter()
                            .find(|n| n.clickable && n.kind == NodeKind::RewardVault)
                    })
                    .map(|n| n.id)
                    .unwrap_or_else(|| {
                        let idx = (rng.range(view.reachable_nodes.len() as u64)) as usize;
                        view.reachable_nodes[idx]
                    });
                state
                    .apply(ScreensAction::TravelToNode { node: pick })
                    .expect("travel to reachable node");
            }
            RunPhase::InCombat { .. } => {
                state
                    .apply(ScreensAction::ResolveCurrentDuel {
                        max_bot_steps: bot_steps,
                    })
                    .expect("resolve node duel");
            }
            RunPhase::BlessingDraft { .. } => {
                assert_eq!(state.active_screen, ActiveScreen::BlessingDraft);
                let modal = state.blessing_draft_modal().expect("draft modal open");
                assert!(modal.visible);
                assert_eq!(modal.cards.len(), 3);
                if !modal.active_equations.is_empty() {
                    telemetry.equation_activations += 1;
                }
                if !rerolled_once && modal.can_reroll {
                    let prev_bal = modal.wallet_balance;
                    let cost = modal.reroll_cost;
                    state
                        .apply(ScreensAction::RerollBlessingDraft)
                        .expect("reroll draft");
                    let after = state.blessing_draft_modal().expect("draft after reroll");
                    assert_eq!(after.wallet_balance, prev_bal - cost);
                    assert_eq!(after.rerolls_used, 1);
                    rerolled_once = true;
                    telemetry.blessing_rerolls += 1;
                    verify_run_invariants_step(&state, &format!("step-{step}-reroll"));
                }
                // Exercise skip + reopen once on the first draft of the run.
                let offer_id = state.blessing_draft_modal().expect("modal").offer_id;
                state
                    .apply(ScreensAction::SkipBlessingDraft)
                    .expect("skip draft");
                assert!(!state.blessing_draft_modal().expect("modal").visible);
                state
                    .apply(ScreensAction::ReopenBlessingDraft)
                    .expect("reopen draft");
                assert_eq!(
                    state.blessing_draft_modal().expect("modal").offer_id,
                    offer_id
                );

                let option_index = (rng.range(3)) as usize;
                state
                    .apply(ScreensAction::PickBlessing { option_index })
                    .expect("pick blessing");
            }
            RunPhase::OccurrenceChoice { .. } => {
                assert_eq!(state.active_screen, ActiveScreen::Occurrence);
                let occ = state.occurrence_view().expect("occurrence view");
                assert!(!occ.choices.is_empty());
                let choice_index = (rng.range(occ.choices.len() as u64)) as usize;
                state
                    .apply(ScreensAction::ChooseOccurrence { choice_index })
                    .expect("choose occurrence");
                telemetry.occurrences += 1;
            }
            RunPhase::RewardVault { .. } => {
                state
                    .apply(ScreensAction::ClaimRewardVault)
                    .expect("claim reward vault");
                assert_eq!(state.active_screen, ActiveScreen::BlessingDraft);
            }
            RunPhase::Shop { .. } => {
                assert_eq!(state.active_screen, ActiveScreen::ShopRespite);
                let view = state.shop_respite_view();
                assert_eq!(view.mode, ShopRespiteMode::Shop);

                if let Some(offer) = view.curio_offers.iter().find(|c| c.affordable) {
                    let curio_id = offer.id.clone();
                    state
                        .apply(ScreensAction::ShopBuyCurio {
                            curio_index: offer.curio_index,
                        })
                        .expect("buy affordable curio");
                    assert!(
                        state
                            .run_session
                            .player(state.run_actor)
                            .expect("actor")
                            .curios
                            .iter()
                            .any(|c| c.id == curio_id)
                    );
                    telemetry.shop_purchases += 1;
                    verify_run_invariants_step(&state, &format!("step-{step}-buy-curio"));
                } else if let Some(pack) = view.card_pack_offers.first()
                    && let Some(card) = pack.cards.iter().find(|c| c.affordable)
                {
                    state
                        .apply(ScreensAction::ShopBuyCard {
                            pack_index: pack.pack_index,
                            card_index: card.card_index,
                        })
                        .expect("buy affordable card");
                    telemetry.shop_purchases += 1;
                    verify_run_invariants_step(&state, &format!("step-{step}-buy-card"));
                }

                let v2 = state.shop_respite_view();
                if let Some(up) = v2.deck_cards.iter().find(|c| c.can_upgrade) {
                    let idx = up.deck_index;
                    state
                        .apply(ScreensAction::ShopUpgradeCard { deck_index: idx })
                        .expect("shop upgrade card");
                    telemetry.shop_upgrades += 1;
                    verify_run_invariants_step(&state, &format!("step-{step}-shop-upgrade"));
                }

                let v3 = state.shop_respite_view();
                if v3.removal_affordable
                    && let Some(rem) = v3.deck_cards.iter().find(|c| c.can_remove)
                {
                    let idx = rem.deck_index;
                    state
                        .apply(ScreensAction::ShopRemoveCard { deck_index: idx })
                        .expect("shop remove card");
                    telemetry.shop_removals += 1;
                    verify_run_invariants_step(&state, &format!("step-{step}-shop-remove"));
                }

                state.apply(ScreensAction::LeaveShop).expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                assert_eq!(state.active_screen, ActiveScreen::ShopRespite);
                let view = state.shop_respite_view();
                assert_eq!(view.mode, ShopRespiteMode::Respite);
                assert_eq!(view.upgrade_price, 0);
                assert_eq!(view.removal_price, 0);

                state
                    .apply(ScreensAction::RespiteHeal { amount: 12 })
                    .expect("free respite heal");

                if is_coop {
                    if let Some(mate) = view.teammates.first().map(|t| t.seat) {
                        if let Some(share) = view.blessing_shares.first() {
                            state
                                .apply(ScreensAction::RespiteShareBlessing {
                                    to_player: mate,
                                    blessing_index: share.blessing_index,
                                })
                                .expect("coop blessing share");
                            telemetry.respite_trades += 1;
                        }
                        if wallet_mode == WalletMode::Individual && view.wallet_balance >= 20 {
                            assert!(view.fragment_share_enabled);
                            state
                                .apply(ScreensAction::RespiteShareFragments {
                                    to_player: mate,
                                    amount: 20,
                                })
                                .expect("coop fragment share");
                            telemetry.respite_trades += 1;
                        }
                    }
                } else if let Some(up) = view.deck_cards.iter().find(|c| !c.upgraded) {
                    state
                        .apply(ScreensAction::RespiteUpgradeCard {
                            deck_index: up.deck_index,
                        })
                        .expect("free respite upgrade");
                    telemetry.respite_trades += 1;
                }

                verify_run_invariants_step(&state, &format!("step-{step}-respite"));
                state
                    .apply(ScreensAction::LeaveRespite)
                    .expect("leave respite");
            }
            RunPhase::Victory | RunPhase::Defeat => break,
        }
    }

    verify_run_invariants_step(&state, "final");
    (
        state.state_digest(),
        telemetry,
        state.run_session.phase().clone(),
    )
}

#[test]
fn ten_seeded_three_act_solo_and_coop_runs_soak_and_replay_invariance() {
    let mut total_shop = 0;
    let mut total_upgrade = 0;
    let mut total_remove = 0;
    let mut total_reroll = 0;
    let mut total_occ = 0;
    let mut total_eq = 0;
    let mut total_trade = 0;

    // 5 Solo runs + 5 4-player Co-op runs (mix of SharedPool and Individual wallets).
    for idx in 0_u64..10 {
        let seed = 0x6000_0000_u64 + idx * 7919;
        let config = if idx < 5 {
            solo_config(seed, 90, 420)
        } else {
            let mode = if idx % 2 == 0 {
                WalletMode::SharedPool
            } else {
                WalletMode::Individual
            };
            coop4_config(seed, mode, 95, 420)
        };

        let (digest_a, telemetry, phase_a) = drive_full_three_act_run(config.clone(), 12);
        let (digest_b, _, phase_b) = drive_full_three_act_run(config, 12);

        assert_eq!(
            phase_a,
            RunPhase::Victory,
            "run idx {idx} (seed {seed:#x}) did not reach Victory: {phase_a:?}"
        );
        assert_eq!(phase_a, phase_b);
        assert_eq!(
            digest_a, digest_b,
            "replay digest mismatch on run idx {idx} (seed {seed:#x})"
        );
        assert_eq!(
            telemetry.acts_seen,
            BTreeSet::from([1, 2, 3]),
            "run idx {idx} must traverse all 3 Acts"
        );

        total_shop += telemetry.shop_purchases;
        total_upgrade += telemetry.shop_upgrades;
        total_remove += telemetry.shop_removals;
        total_reroll += telemetry.blessing_rerolls;
        total_occ += telemetry.occurrences;
        total_eq += telemetry.equation_activations;
        total_trade += telemetry.respite_trades;
    }

    assert!(total_shop > 0, "expected shop purchases across 10-run soak");
    assert!(
        total_upgrade > 0,
        "expected shop upgrades across 10-run soak"
    );
    assert!(
        total_remove > 0,
        "expected shop removals across 10-run soak"
    );
    assert!(
        total_reroll > 0,
        "expected blessing rerolls across 10-run soak"
    );
    assert!(total_occ > 0, "expected occurrences across 10-run soak");
    assert!(
        total_eq > 0,
        "expected equation activations across 10-run soak"
    );
    assert!(
        total_trade > 0,
        "expected respite trading across 10-run soak"
    );
}

#[test]
fn adversarial_currency_wars_economy_exploit_probes_reject_cleanly() {
    // 1. Direct ledger negative / overflow / self-transfer / unknown seat probes.
    let mut ledger = CurrencyLedger::new(WalletMode::Individual, &[PlayerId(1), PlayerId(2)], 80);
    let snap_minted = ledger.total_minted;
    let snap_spent = ledger.total_spent;
    let snap_taxed = ledger.total_taxed;
    let snap_p1 = ledger.balance_for(PlayerId(1));

    assert!(matches!(
        ledger.spend(PlayerId(1), 81),
        Err(RunError::InsufficientFragments {
            needed: 81,
            available: 80
        })
    ));
    assert!(matches!(
        ledger.spend(PlayerId(1), u64::MAX),
        Err(RunError::FragmentOverflow { .. }) | Err(RunError::InsufficientFragments { .. })
    ));
    assert!(matches!(
        ledger.mint(PlayerId(1), u64::MAX),
        Err(RunError::FragmentOverflow { .. })
    ));
    assert!(matches!(
        ledger.mint_with_tax(PlayerId(1), u64::MAX, 1_000),
        Err(RunError::FragmentOverflow { .. })
    ));
    assert!(matches!(
        ledger.transfer(PlayerId(1), PlayerId(1), 10),
        Err(RunError::SelfTransfer { .. })
    ));
    assert!(matches!(
        ledger.transfer(PlayerId(1), PlayerId(99), 10),
        Err(RunError::UnknownPlayer { .. })
    ));
    assert!(matches!(
        ledger.transfer(PlayerId(1), PlayerId(2), 81),
        Err(RunError::InsufficientFragments { .. })
    ));
    assert_eq!(ledger.total_minted, snap_minted);
    assert_eq!(ledger.total_spent, snap_spent);
    assert_eq!(ledger.total_taxed, snap_taxed);
    assert_eq!(ledger.balance_for(PlayerId(1)), snap_p1);
    ledger
        .verify_conservation()
        .expect("ledger conserved after adversarial probes");

    // 2. Find a CurioShop via RoguelikeScreensState and probe phase/slot/bounds/funds exploits.
    let mut state = (1_u64..150)
        .find_map(|seed| {
            let mut s = RoguelikeScreensState::new(
                DivergentRunSession::new(solo_config(seed, 60, 500)).expect("solo"),
                None,
            );
            for _ in 0..40 {
                match s.run_session.phase().clone() {
                    RunPhase::Shop { .. } => return Some(s),
                    RunPhase::MapSelection => {
                        let view = s.star_map_view();
                        let next = view
                            .nodes
                            .iter()
                            .find(|n| n.clickable && n.kind == NodeKind::CurioShop)
                            .map(|n| n.id)
                            .or_else(|| view.reachable_nodes.first().copied())?;
                        s.apply(ScreensAction::TravelToNode { node: next }).ok()?;
                    }
                    RunPhase::InCombat { .. } => {
                        s.apply(ScreensAction::ResolveCurrentDuel { max_bot_steps: 10 })
                            .ok()?;
                    }
                    RunPhase::BlessingDraft { .. } => {
                        s.apply(ScreensAction::PickBlessing { option_index: 0 })
                            .ok()?;
                    }
                    RunPhase::OccurrenceChoice { .. } => {
                        s.apply(ScreensAction::ChooseOccurrence { choice_index: 0 })
                            .ok()?;
                    }
                    RunPhase::RewardVault { .. } => {
                        s.apply(ScreensAction::ClaimRewardVault).ok()?;
                    }
                    RunPhase::Respite { .. } => {
                        s.apply(ScreensAction::LeaveRespite).ok()?;
                    }
                    RunPhase::Victory | RunPhase::Defeat => return None,
                }
            }
            None
        })
        .expect("find seed reaching shop");

    // Negative heal input probe (must not corrupt HP or throw off balances outside respite).
    let bal_before_shop_exploits = state.shop_respite_view().wallet_balance;
    assert!(
        state
            .apply(ScreensAction::RespiteHeal { amount: -50 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopRemoveCard { deck_index: 999 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopUpgradeCard { deck_index: 999 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopBuyCurio { curio_index: 999 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopBuyCard {
                pack_index: 999,
                card_index: 0
            })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopBuyCard {
                pack_index: 0,
                card_index: 999
            })
            .is_err()
    );
    assert_eq!(
        state.shop_respite_view().wallet_balance,
        bal_before_shop_exploits
    );
    verify_run_invariants_step(&state, "after-oob-probes");

    // Double-buying same shop slot: drain all curios from slot 0 and verify exact removal,
    // no duplicate curio IDs awarded from same slot, and final repeat purchase fails cleanly.
    let initial_curio_ids: Vec<String> = state
        .shop_respite_view()
        .curio_offers
        .iter()
        .map(|c| c.id.clone())
        .collect();
    assert!(!initial_curio_ids.is_empty());
    let mut bought_ids = BTreeSet::new();
    let max_slots = initial_curio_ids.len();
    for _ in 0..max_slots {
        let view = state.shop_respite_view();
        let Some(first) = view.curio_offers.first() else {
            break;
        };
        if !first.affordable {
            break;
        }
        let bought_id = first.id.clone();
        let bal_before = view.wallet_balance;
        let price = first.effective_price;
        state
            .apply(ScreensAction::ShopBuyCurio { curio_index: 0 })
            .expect("buy slot 0 curio");
        let after = state.shop_respite_view();
        // Account for curios that grant fragments on pick (like Rubert Piston / Abacus / IOU).
        let after_ids: BTreeSet<String> = after.curio_offers.iter().map(|c| c.id.clone()).collect();
        assert!(
            !after_ids.contains(&bought_id),
            "purchased curio {bought_id} must not remain in shop"
        );
        assert!(
            bought_ids.insert(bought_id.clone()),
            "same curio slot should never yield duplicate offer {bought_id}"
        );
        let delta_on_pick = state
            .run_session
            .player(state.run_actor)
            .expect("actor")
            .curios
            .iter()
            .find(|c| c.id == bought_id)
            .expect("acquired curio")
            .fragment_delta_on_pick;
        let expected_after = if delta_on_pick >= 0 {
            bal_before - price + (delta_on_pick as u64)
        } else {
            (bal_before - price).saturating_sub(delta_on_pick.unsigned_abs())
        };
        assert_eq!(after.wallet_balance, expected_after);
        verify_run_invariants_step(&state, "after-curio-slot-buy");
    }

    // Attempt to re-buy the same exhausted slot index; must fail cleanly if empty or unaffordable.
    let pre_repeat = state.shop_respite_view().wallet_balance;
    let remaining_count = state.shop_respite_view().curio_offers.len();
    if remaining_count == 0 {
        assert!(
            state
                .apply(ScreensAction::ShopBuyCurio { curio_index: 0 })
                .is_err()
        );
        assert_eq!(state.shop_respite_view().wallet_balance, pre_repeat);
    }

    // Upgrade card twice must fail cleanly without charging fragments.
    let pre_dup_up = state.shop_respite_view();
    if pre_dup_up.wallet_balance >= pre_dup_up.upgrade_price {
        state
            .apply(ScreensAction::ShopUpgradeCard { deck_index: 0 })
            .expect("first upgrade succeeds");
        let after_first_up = state.shop_respite_view().wallet_balance;
        assert!(
            state
                .apply(ScreensAction::ShopUpgradeCard { deck_index: 0 })
                .is_err()
        );
        assert_eq!(state.shop_respite_view().wallet_balance, after_first_up);
    }

    // Wrong-phase buying: leave shop and verify all shop actions fail with zero balance change.
    state.apply(ScreensAction::LeaveShop).expect("leave shop");
    let pre_wrong_phase = state.shop_respite_view().wallet_balance;
    assert_eq!(state.shop_respite_view().mode, ShopRespiteMode::Closed);
    assert!(
        state
            .apply(ScreensAction::ShopBuyCurio { curio_index: 0 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopBuyCard {
                pack_index: 0,
                card_index: 0
            })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopUpgradeCard { deck_index: 0 })
            .is_err()
    );
    assert!(
        state
            .apply(ScreensAction::ShopRemoveCard { deck_index: 0 })
            .is_err()
    );
    assert!(state.apply(ScreensAction::RerollBlessingDraft).is_err());
    assert!(state.apply(ScreensAction::ClaimRewardVault).is_err());
    assert_eq!(state.shop_respite_view().wallet_balance, pre_wrong_phase);
    verify_run_invariants_step(&state, "after-wrong-phase-probes");

    // 3. Reroll with 0 fragments must fail cleanly with InsufficientFragments toast.
    let mut broke = RoguelikeScreensState::new(
        DivergentRunSession::new(solo_config(55, 60, 0)).expect("broke solo"),
        None,
    );
    let first = broke.star_map_view().reachable_nodes[0];
    broke
        .apply(ScreensAction::TravelToNode { node: first })
        .expect("travel");
    if matches!(broke.run_session.phase(), RunPhase::InCombat { .. }) {
        broke
            .apply(ScreensAction::ResolveCurrentDuel { max_bot_steps: 10 })
            .expect("win first combat");
    }
    // Drain whatever combat fragments were awarded so balance < BASE_BLESSING_REROLL_COST.
    if matches!(broke.run_session.phase(), RunPhase::BlessingDraft { .. }) {
        while broke.shop_respite_view().wallet_balance >= BASE_BLESSING_REROLL_COST {
            broke
                .apply(ScreensAction::RerollBlessingDraft)
                .expect("reroll while affordable");
        }
        let bal_before_fail = broke.shop_respite_view().wallet_balance;
        let err = broke.apply(ScreensAction::RerollBlessingDraft);
        assert!(matches!(
            err,
            Err(ef_roguelike_bevy_screens::ScreensError::Run(
                RunError::InsufficientFragments { .. }
            ))
        ));
        assert_eq!(broke.shop_respite_view().wallet_balance, bal_before_fail);
        assert_eq!(
            broke.toasts.last().expect("error toast").kind,
            ToastKind::Error
        );
        verify_run_invariants_step(&broke, "after-broke-reroll");
    }
}

fn assert_all_four_viewer_redactions(state: &RoguelikeScreensState, label: &str) {
    let raid = state.raid_session.as_ref().expect("raid attached");
    let finished = raid.phase == RaidPhase::Finished;

    for viewer_idx in 0_u8..4 {
        let viewer = SeatId(viewer_idx);
        let hud: RaccoonRaidHudView = state
            .raccoon_raid_hud_for(viewer)
            .expect("hud projection for viewer");
        assert_eq!(hud.viewer_seat, viewer, "{label}: viewer mismatch");

        let my_secret = hud
            .my_secret_agenda
            .as_ref()
            .expect("own secret always present");
        assert_eq!(my_secret.seat, viewer);
        assert!(my_secret.redaction_notice.contains("PRIVATE"));

        for row in &hud.seats {
            let authoritative = &raid.players[&row.seat];
            let should_reveal = finished || authoritative.is_traitor || row.seat == viewer;
            if should_reveal {
                assert!(
                    row.revealed_agenda_description.is_some(),
                    "{label}: expected agenda revealed for seat {:?} to viewer {:?}",
                    row.seat,
                    viewer
                );
            } else {
                assert!(
                    row.revealed_agenda_description.is_none(),
                    "{label}: SECRET LEAK! viewer {:?} saw agenda of hidden seat {:?}",
                    viewer,
                    row.seat
                );
            }
        }
    }
}

fn assert_raid_conserved(state: &RoguelikeScreensState, label: &str) {
    let report = state
        .raid_session
        .as_ref()
        .expect("raid attached")
        .verify_loot_conservation();
    assert!(
        report.conserved,
        "{label}: raid loot conservation violated: {report:?}"
    );
    assert!(
        report.all_curios_unique,
        "{label}: duplicate curio detected: {report:?}"
    );
}

#[test]
fn thirty_seeded_four_player_raccoon_betrayal_raids_hud_soak() {
    let mut saw_bounty_split = false;
    let mut saw_double_betrayal_ffa = false;
    let mut saw_chaos_flip_ffa = false;
    let mut saw_coop_victory = false;
    let mut saw_traitor_escape = false;

    for raid_idx in 0_u64..30 {
        let mut rng = Xorshift64::new(0xBEEF_6040_u64 + raid_idx * 104_729);
        let setups = four_player_raid_setups(&mut rng);
        let boss_hp = 120 + (rng.range(60) as u32);
        let raid = RaccoonRaidSession::new(
            format!("qa-raid-{raid_idx}"),
            setups,
            "Lordly Trashcan Prime",
            boss_hp,
            0,
            BetrayalGuard::default(),
        )
        .expect("valid 4p raid");
        let mut state = new_raid_screens_state(0xC000 + raid_idx, raid);

        // Turn 1: verify Turn-1 betrayal block across ALL 4 viewer perspectives and redaction.
        assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-t1"));
        assert_raid_conserved(&state, &format!("raid-{raid_idx}-t1"));
        for seat_idx in 0_u8..4 {
            state
                .apply(ScreensAction::SelectRaidViewer {
                    seat: SeatId(seat_idx),
                })
                .expect("select viewer");
            let hud = state.raccoon_raid_hud().expect("hud");
            assert!(!hud.betray_button.enabled);
            let tooltip = hud
                .betray_button
                .lockout_tooltip
                .expect("turn 1 lockout tooltip");
            assert!(tooltip.contains("Anti-Griefing Guard"));
            assert!(state.apply(ScreensAction::OpenBetrayalConfirm).is_err());
        }

        // Deposit loot into the shared vault and advance to Turn 2.
        let loot_a = 80 + rng.range(120);
        let loot_b = 40 + rng.range(80);
        state
            .apply(ScreensAction::RaidDepositLoot {
                fragments: loot_a,
                curio: Some(("Golden Trash Lid".to_owned(), "Stellar".to_owned())),
            })
            .expect("deposit 1");
        state
            .apply(ScreensAction::RaidDepositLoot {
                fragments: loot_b,
                curio: Some(("Weighted Receipt".to_owned(), "Weighted".to_owned())),
            })
            .expect("deposit 2");
        state
            .apply(ScreensAction::RaidDepositLoot {
                fragments: 20,
                curio: Some(("Dented Spoon".to_owned(), "Stellar".to_owned())),
            })
            .expect("deposit 3");
        state
            .apply(ScreensAction::RaidAdvanceTurn)
            .expect("advance to turn 2");
        assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-t2"));
        assert_raid_conserved(&state, &format!("raid-{raid_idx}-t2"));

        // Weaken boss below betrayal threshold so agenda triggers are observable.
        state
            .apply(ScreensAction::RaidAttackBoss {
                attacker: SeatId(1),
                damage: (boss_hp * 65) / 100,
            })
            .expect("weaken boss");

        match raid_idx % 5 {
            0 => {
                // Path A: Pure co-op joint victory.
                state
                    .apply(ScreensAction::RaidAttackBoss {
                        attacker: SeatId(2),
                        damage: boss_hp,
                    })
                    .expect("finish boss co-op");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-coop-end"));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-coop-end"));
                assert!(matches!(
                    state.raid_session.as_ref().expect("raid").outcome,
                    Some(RaidOutcome::CoopJointVictory { .. })
                ));
                saw_coop_victory = true;
            }
            1 | 2 => {
                // Path B: 1v3 Arch-Traitor vault heist -> loyalist rally -> traitor killed & bounty split!
                let traitor = SeatId((raid_idx % 4) as u8);
                state
                    .apply(ScreensAction::SelectRaidViewer { seat: traitor })
                    .expect("select traitor viewer");
                state
                    .apply(ScreensAction::OpenBetrayalConfirm)
                    .expect("open confirm modal");
                assert!(state.raccoon_raid_hud().expect("hud").confirm_modal.open);
                state
                    .apply(ScreensAction::ConfirmBetrayal)
                    .expect("confirm betrayal");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-pending"));

                let loyalists: Vec<SeatId> =
                    (0_u8..4).map(SeatId).filter(|&s| s != traitor).collect();
                for (pos, &loyalist) in loyalists.iter().enumerate() {
                    let response = match pos {
                        0 => BetrayalResponse::FortifyStash,
                        1 => BetrayalResponse::BraceForCounterattack,
                        _ => BetrayalResponse::Pass,
                    };
                    state
                        .apply(ScreensAction::RespondToBetrayal {
                            seat: loyalist,
                            response,
                        })
                        .expect("loyalist respond");
                    assert_all_four_viewer_redactions(
                        &state,
                        &format!("raid-{raid_idx}-resp-{pos}"),
                    );
                }
                state
                    .apply(ScreensAction::FinalizeBetrayalWindow)
                    .expect("finalize 1v3");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-1v3"));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-1v3"));

                let hud_1v3 = state.raccoon_raid_hud_for(traitor).expect("1v3 hud");
                assert_eq!(
                    hud_1v3.alliance_state,
                    AllianceState::ArchTraitorVsLoyalists { traitor }
                );
                let bounty = hud_1v3.bounty_tracker.total_bounty_fragments;
                assert!(bounty > 0);
                let stolen =
                    state.raid_session.as_ref().expect("raid").players[&traitor].stolen_fragments;
                assert!(stolen > 0);

                let fortified = loyalists[0];
                let braced = loyalists[1];
                let fort_row = hud_1v3
                    .seats
                    .iter()
                    .find(|s| s.seat == fortified)
                    .expect("fortified row");
                let brace_row = hud_1v3
                    .seats
                    .iter()
                    .find(|s| s.seat == braced)
                    .expect("braced row");
                assert_eq!(fort_row.rally_barrier, FORTIFY_BARRIER_BONUS);
                assert_eq!(fort_row.rally_bonus_mana, RALLY_BONUS_MANA);
                assert_eq!(brace_row.rally_bonus_cards, RALLY_CARDS_DRAWN + 1);

                // Kill the traitor and verify exact bounty + stolen fragment split to loyalists.
                let pre_loyalist_sum: u64 = loyalists
                    .iter()
                    .map(|s| state.raid_session.as_ref().expect("raid").players[s].fragments)
                    .sum();
                state
                    .apply(ScreensAction::RaidAttackPlayer {
                        attacker: braced,
                        target: traitor,
                        damage: 100,
                    })
                    .expect("eliminate traitor");
                let post_loyalist_sum: u64 = loyalists
                    .iter()
                    .map(|s| state.raid_session.as_ref().expect("raid").players[s].fragments)
                    .sum();
                assert_eq!(post_loyalist_sum - pre_loyalist_sum, bounty + stolen);
                assert_eq!(
                    state
                        .raccoon_raid_hud_for(braced)
                        .expect("hud")
                        .bounty_tracker
                        .total_bounty_fragments,
                    0
                );
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-post-kill"));
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-post-kill"));

                // Finish boss -> surviving loyalists claim joint victory.
                state
                    .apply(ScreensAction::RaidAttackBoss {
                        attacker: braced,
                        damage: boss_hp,
                    })
                    .expect("finish boss after traitor killed");
                assert!(matches!(
                    state.raid_session.as_ref().expect("raid").outcome,
                    Some(RaidOutcome::CoopJointVictory { .. })
                ));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-end"));
                saw_bounty_split = true;
            }
            3 => {
                // Path C: Double betrayal -> FFA escalation!
                let t1 = SeatId(0);
                let t2 = SeatId(1);
                state
                    .apply(ScreensAction::SelectRaidViewer { seat: t1 })
                    .expect("select t1");
                state
                    .apply(ScreensAction::OpenBetrayalConfirm)
                    .expect("open t1");
                state
                    .apply(ScreensAction::ConfirmBetrayal)
                    .expect("confirm t1");
                state
                    .apply(ScreensAction::FinalizeBetrayalWindow)
                    .expect("finalize t1");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-after-t1"));

                // Advance past cooldown and trigger second betrayal.
                state
                    .apply(ScreensAction::RaidAdvanceTurn)
                    .expect("advance to turn 3");
                state
                    .apply(ScreensAction::RaidDepositLoot {
                        fragments: 60,
                        curio: Some(("Spare Cog".to_owned(), "Weighted".to_owned())),
                    })
                    .expect("refill vault");
                state
                    .apply(ScreensAction::SelectRaidViewer { seat: t2 })
                    .expect("select t2");
                state
                    .apply(ScreensAction::OpenBetrayalConfirm)
                    .expect("open t2");
                state
                    .apply(ScreensAction::ConfirmBetrayal)
                    .expect("confirm t2");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-t2-pending"));
                state
                    .apply(ScreensAction::FinalizeBetrayalWindow)
                    .expect("finalize double betrayal");

                let ffa_hud = state.raccoon_raid_hud_for(SeatId(2)).expect("ffa hud");
                assert_eq!(ffa_hud.alliance_state, AllianceState::AllAgainstAll);
                assert!(
                    ffa_hud
                        .seats
                        .iter()
                        .all(|s| s.alliance_badge == SeatAllianceBadge::FreeForAll)
                );
                assert!(ffa_hud.alert_banner.expect("banner").is_chaos_escalation);
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-ffa"));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-ffa"));

                // Play down to last raccoon standing.
                state
                    .apply(ScreensAction::RaidAttackPlayer {
                        attacker: SeatId(2),
                        target: SeatId(0),
                        damage: 100,
                    })
                    .expect("ko 0");
                state
                    .apply(ScreensAction::RaidAttackPlayer {
                        attacker: SeatId(2),
                        target: SeatId(1),
                        damage: 100,
                    })
                    .expect("ko 1");
                state
                    .apply(ScreensAction::RaidAttackPlayer {
                        attacker: SeatId(2),
                        target: SeatId(3),
                        damage: 100,
                    })
                    .expect("ko 3");
                assert!(matches!(
                    state.raid_session.as_ref().expect("raid").outcome,
                    Some(RaidOutcome::FfaLastRaccoonStanding {
                        winner: SeatId(2),
                        ..
                    })
                ));
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-ffa-end"));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-ffa-end"));
                saw_double_betrayal_ffa = true;
            }
            _ => {
                // Path D: Arch-Traitor Chaos Flip or Extraction Escape!
                state
                    .apply(ScreensAction::SelectRaidViewer { seat: SeatId(0) })
                    .expect("select seat 0");
                state
                    .apply(ScreensAction::RaidDepositLoot {
                        fragments: 180,
                        curio: None,
                    })
                    .expect("boost vault for escape test");
                state
                    .apply(ScreensAction::OpenBetrayalConfirm)
                    .expect("open confirm");
                state
                    .apply(ScreensAction::ConfirmBetrayal)
                    .expect("confirm");
                state
                    .apply(ScreensAction::FinalizeBetrayalWindow)
                    .expect("finalize");
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-d-1v3"));

                if raid_idx % 2 == 0 {
                    let hud = state.raccoon_raid_hud().expect("hud");
                    assert!(hud.can_attempt_escape);
                    state
                        .apply(ScreensAction::AttemptTraitorEscape { traitor: SeatId(0) })
                        .expect("traitor escape");
                    assert!(matches!(
                        state.raid_session.as_ref().expect("raid").outcome,
                        Some(RaidOutcome::ArchTraitorHeistVictory { .. })
                    ));
                    saw_traitor_escape = true;
                } else {
                    state
                        .apply(ScreensAction::ChaosFlip { traitor: SeatId(0) })
                        .expect("chaos flip");
                    let ffa = state.raccoon_raid_hud().expect("ffa");
                    assert_eq!(ffa.alliance_state, AllianceState::AllAgainstAll);
                    state
                        .apply(ScreensAction::RaidAttackBoss {
                            attacker: SeatId(0),
                            damage: boss_hp,
                        })
                        .expect("finish boss in ffa");
                    assert!(matches!(
                        state.raid_session.as_ref().expect("raid").outcome,
                        Some(RaidOutcome::FfaLastRaccoonStanding { .. })
                    ));
                    saw_chaos_flip_ffa = true;
                }
                assert_all_four_viewer_redactions(&state, &format!("raid-{raid_idx}-d-end"));
                assert_raid_conserved(&state, &format!("raid-{raid_idx}-d-end"));
            }
        }
    }

    assert!(saw_coop_victory);
    assert!(saw_bounty_split);
    assert!(saw_double_betrayal_ffa);
    assert!(saw_chaos_flip_ffa);
    assert!(saw_traitor_escape);
}

#[test]
fn double_betrayal_reports_empty_rallied_loyalists() {
    let mut rng = Xorshift64::new(0xD00B_1E87);
    let mut raid = RaccoonRaidSession::new(
        "qa-double-betrayal-rally",
        four_player_raid_setups(&mut rng),
        "Lordly Trashcan Prime",
        150,
        120,
        BetrayalGuard::default(),
    )
    .expect("valid raid");
    raid.advance_turn().expect("turn 2");
    raid.trigger_betrayal(SeatId(0)).expect("first betrayal");
    let first = raid.finalize_betrayal_window().expect("finalize first");
    assert_eq!(first.rallied_loyalists.len(), 3);

    raid.advance_turn().expect("turn 3");
    raid.trigger_betrayal(SeatId(1)).expect("second betrayal");
    let second = raid.finalize_betrayal_window().expect("finalize second");
    assert_eq!(second.new_alliance, AllianceState::AllAgainstAll);
    assert!(second.rallied_loyalists.is_empty());
    assert_eq!(raid.players[&SeatId(2)].rally.rally_stacks, 1);
    assert!(raid.verify_loot_conservation().conserved);
}
