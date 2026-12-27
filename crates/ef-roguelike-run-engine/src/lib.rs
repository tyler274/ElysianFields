//! Branching Divergent Universe run engine, card drafts, Curios/Equations, and seeded Daily runs.
#![forbid(unsafe_code)]

pub mod daily;
pub mod draft;
pub mod extraction_raid_and_loot_loop;
pub mod map;
pub mod modifiers;

pub use daily::{
    ChallengeAction, ChallengeKind, ChallengeSeed, DailyChallengeVerification,
    derive_challenge_seed, verify_daily_challenge_seed,
};
pub use draft::{
    CardDraftOption, DRAFT_CHOICE_COUNT, DraftActionError, DraftOffer, RunDeckCard,
    apply_draft_pick, generate_draft_offer, is_valid_hsr_card_id, remove_card_from_deck,
    run_deck_to_decklist, starter_run_deck, upgrade_card_in_deck,
};
pub use extraction_raid_and_loot_loop::{
    EXTRACTION_RAID_KANI_HARNESS_COUNT, ExtractionRaidLedger, MAX_RAID_LOOT_SLOTS,
    MAX_STACK_PER_LOOT_SLOT, RaidLootItemKind, RaidLootSlot, RaidPhase, RaidSettlementPure,
    RaidSettlementReport, RaidTransitionError, can_add_loot_slot_pure, next_raid_phase_pure,
    settle_raid_pure,
};
pub use map::{MIN_RUN_LAYERS, RunMap, RunMapError, RunNode, RunNodeKind, generate_run_map};
pub use modifiers::{
    EncounterScaling, RunModifierBundle, build_node_match_config, compute_encounter_scaling,
    starter_curio_catalog, starter_equation_catalog,
};

use ef_match_controller::MatchFormatConfig;
use ef_mtg_rules::PlayerId;
use ef_roguelike_core::RunRng;
use serde::{Deserialize, Serialize};

/// Default layer count used by [`simulate_roguelike_run`].
pub const DEFAULT_SIMULATION_LAYERS: usize = 10;

/// Summary report emitted by [`simulate_roguelike_run`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeRunReport {
    /// Root seed driving the simulated run.
    pub seed: u64,
    /// Ascension tier executed during the run.
    pub ascension: u8,
    /// Total layers in the generated [`RunMap`].
    pub total_layers: usize,
    /// Number of nodes visited from layer `0` to the boss.
    pub nodes_visited: usize,
    /// Number of nodes cleared during the simulation.
    pub nodes_cleared: usize,
    /// Whether the terminal [`RunNodeKind::FinalAeonBoss`] was cleared.
    pub boss_defeated: bool,
    /// Final deck card count after drafts and removals.
    pub final_deck_size: usize,
    /// Count of upgraded cards remaining in the final deck.
    pub upgraded_cards: usize,
    /// Total cards removed during the run.
    pub removed_cards: usize,
    /// Cosmic shards left unspent at run completion.
    pub shards_remaining: u32,
    /// Total curios collected during the run.
    pub curios_collected: usize,
    /// Total Aeon/Divergent Equations active at run completion.
    pub active_equations: usize,
    /// Ordered node identifiers traversed from layer `0` to the end of the run.
    pub path_node_ids: Vec<u32>,
    /// Deterministic score computed by [`verify_daily_challenge_seed`].
    pub score: u64,
    /// Deterministic FNV-1a replay digest over the simulated action log.
    pub replay_digest: u64,
    /// Starting match configuration produced for the opening encounter node.
    pub starting_match_config: MatchFormatConfig,
}

/// Deterministically simulates a complete end-to-end roguelike run from layer `0`
/// through the mid-point [`RunNodeKind::DomainBoss`] and terminal
/// [`RunNodeKind::FinalAeonBoss`].
#[must_use]
pub fn simulate_roguelike_run(seed: u64) -> RoguelikeRunReport {
    simulate_roguelike_run_with_ascension(seed, 0)
}

/// Deterministically simulates a complete roguelike run at the requested `ascension` tier.
#[must_use]
pub fn simulate_roguelike_run_with_ascension(seed: u64, ascension: u8) -> RoguelikeRunReport {
    let mut map = generate_run_map(seed, ascension, DEFAULT_SIMULATION_LAYERS);
    let mut rng = RunRng::new(seed ^ 0x91e1_0da5_c79e_7b1d);
    let mut deck = starter_run_deck(seed);
    let mut shards: u32 = 100;
    let mut removed_cards: usize = 0;

    let curio_catalog = starter_curio_catalog();
    let equation_catalog = starter_equation_catalog();
    let mut curios = Vec::new();
    let mut equations = Vec::new();

    let starting_modifiers =
        RunModifierBundle::from_progression(ascension, curios.clone(), equations.clone());
    let starting_match_config =
        build_node_match_config(PlayerId(0), ascension, &starting_modifiers, seed);

    let mut path_node_ids = Vec::new();
    let mut action_log = Vec::new();
    let mut offer_counter: u64 = 1;
    let mut boss_defeated = false;
    let mut nodes_cleared: usize = 0;
    let mut player_life: i32 = starting_modifiers.effective_player_starting_life(40);

    while !map.legal_next_nodes().is_empty() || map.current_node_id.is_none() {
        let candidates = map.legal_next_nodes();
        if candidates.is_empty() {
            break;
        }
        let chosen_id = candidates[rng.gen_range(candidates.len())];
        let Ok(entered) = map.advance_to(chosen_id) else {
            break;
        };
        let node_id = entered.node_id;
        let node_kind = entered.kind;
        let reward_seed = entered.reward_seed;

        path_node_ids.push(node_id);
        action_log.push(ChallengeAction::EnterNode { node_id });

        match node_kind {
            RunNodeKind::Combat
            | RunNodeKind::Elite
            | RunNodeKind::DomainBoss
            | RunNodeKind::FinalAeonBoss => {
                let is_boss = matches!(
                    node_kind,
                    RunNodeKind::DomainBoss | RunNodeKind::FinalAeonBoss
                );
                let turns_taken = match node_kind {
                    RunNodeKind::Combat => 4 + u16::try_from(rng.gen_range(4)).unwrap_or(0),
                    RunNodeKind::Elite => 6 + u16::try_from(rng.gen_range(4)).unwrap_or(0),
                    RunNodeKind::DomainBoss => 8 + u16::try_from(rng.gen_range(4)).unwrap_or(0),
                    RunNodeKind::FinalAeonBoss => 10 + u16::try_from(rng.gen_range(5)).unwrap_or(0),
                    _ => 1,
                };
                let chip_damage = match node_kind {
                    RunNodeKind::Combat => 1,
                    RunNodeKind::Elite => 3,
                    RunNodeKind::DomainBoss => 4,
                    RunNodeKind::FinalAeonBoss => 5,
                    _ => 0,
                };
                player_life = (player_life - chip_damage).max(1);
                shards = shards.saturating_add(if is_boss { 75 } else { 35 });

                action_log.push(ChallengeAction::ClearNode {
                    node_id,
                    turns_taken,
                    life_remaining: player_life,
                });
                if map.mark_current_cleared().is_ok() {
                    nodes_cleared = nodes_cleared.saturating_add(1);
                }

                if node_kind == RunNodeKind::FinalAeonBoss {
                    boss_defeated = true;
                } else {
                    let offer =
                        generate_draft_offer(offer_counter, reward_seed, ascension, is_boss);
                    offer_counter = offer_counter.saturating_add(1);
                    let pick = if deck.len() >= 14 {
                        None
                    } else {
                        Some(rng.gen_range(DRAFT_CHOICE_COUNT))
                    };
                    if apply_draft_pick(&mut deck, &mut shards, &offer, pick).is_ok() {
                        action_log.push(ChallengeAction::PickDraft {
                            offer_id: offer.offer_id,
                            choice_index: pick,
                        });
                    }
                }

                if (node_kind == RunNodeKind::Elite || node_kind == RunNodeKind::DomainBoss)
                    && curios.len() < curio_catalog.len()
                {
                    let curio = curio_catalog[curios.len()].clone();
                    action_log.push(ChallengeAction::AcquireCurio {
                        curio_id: curio.id.clone(),
                    });
                    curios.push(curio);
                }
            }
            RunNodeKind::RestForge => {
                if let Some(target) = deck
                    .iter()
                    .find(|c| !c.upgraded)
                    .map(|c| c.card_def_id.clone())
                    && upgrade_card_in_deck(&mut deck, &target).is_ok()
                {
                    action_log.push(ChallengeAction::UpgradeCard {
                        card_def_id: target.0,
                    });
                }
                player_life = player_life.saturating_add(6);
                action_log.push(ChallengeAction::ClearNode {
                    node_id,
                    turns_taken: 1,
                    life_remaining: player_life,
                });
                if map.mark_current_cleared().is_ok() {
                    nodes_cleared = nodes_cleared.saturating_add(1);
                }
            }
            RunNodeKind::CurioShop => {
                if shards >= 60 && curios.len() < curio_catalog.len() {
                    shards = shards.saturating_sub(60);
                    let curio = curio_catalog[curios.len()].clone();
                    action_log.push(ChallengeAction::AcquireCurio {
                        curio_id: curio.id.clone(),
                    });
                    curios.push(curio);
                } else if shards >= 45
                    && deck.len() > 6
                    && let Some(card_id) = deck.last().map(|c| c.card_def_id.clone())
                    && remove_card_from_deck(&mut deck, &card_id).is_ok()
                {
                    shards = shards.saturating_sub(45);
                    removed_cards = removed_cards.saturating_add(1);
                    action_log.push(ChallengeAction::RemoveCard {
                        card_def_id: card_id.0,
                    });
                }
                action_log.push(ChallengeAction::ClearNode {
                    node_id,
                    turns_taken: 1,
                    life_remaining: player_life,
                });
                if map.mark_current_cleared().is_ok() {
                    nodes_cleared = nodes_cleared.saturating_add(1);
                }
            }
            RunNodeKind::BlessingAltar => {
                if equations.len() < equation_catalog.len() {
                    equations.push(equation_catalog[equations.len()].clone());
                }
                action_log.push(ChallengeAction::ClearNode {
                    node_id,
                    turns_taken: 1,
                    life_remaining: player_life,
                });
                if map.mark_current_cleared().is_ok() {
                    nodes_cleared = nodes_cleared.saturating_add(1);
                }
            }
            RunNodeKind::Occurrence => {
                shards = shards.saturating_add(40);
                action_log.push(ChallengeAction::ClearNode {
                    node_id,
                    turns_taken: 1,
                    life_remaining: player_life,
                });
                if map.mark_current_cleared().is_ok() {
                    nodes_cleared = nodes_cleared.saturating_add(1);
                }
            }
        }

        if map.legal_next_nodes().is_empty() {
            break;
        }
    }

    let seed_key = format!("daily:sim-{seed}-a{ascension}");
    let verification = verify_daily_challenge_seed(&seed_key, &action_log);
    let upgraded_cards = deck.iter().filter(|c| c.upgraded).count();

    RoguelikeRunReport {
        seed,
        ascension,
        total_layers: map.layers,
        nodes_visited: path_node_ids.len(),
        nodes_cleared,
        boss_defeated,
        final_deck_size: deck.len(),
        upgraded_cards,
        removed_cards,
        shards_remaining: shards,
        curios_collected: curios.len(),
        active_equations: equations.len(),
        path_node_ids,
        score: verification.score,
        replay_digest: verification.replay_digest,
        starting_match_config,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ef_hsr_sets::full_catalog;
    use ef_mtg_deckbuilder::DeckFormat;
    use ef_mtg_rules::CardDefId;
    use ef_roguelike_core::{CurioKind, EquationStatus, HsrPath};

    use super::*;

    #[test]
    fn run_map_is_deterministic_valid_dag_with_domain_and_final_bosses() {
        let a = generate_run_map(42_007, 2, 12);
        let b = generate_run_map(42_007, 2, 12);
        assert_eq!(a, b);
        assert_eq!(a.layers, 12);
        assert!(a.is_valid_dag());
        assert!(a.has_domain_boss());
        assert!(a.final_boss_id().is_some());
        assert!(
            a.nodes_in_layer(0)
                .iter()
                .all(|n| n.kind == RunNodeKind::Combat)
        );
        assert_eq!(a.nodes_in_layer(6).len(), 1);
        assert_eq!(a.nodes_in_layer(6)[0].kind, RunNodeKind::DomainBoss);
        assert_eq!(a.nodes_in_layer(11).len(), 1);
        assert_eq!(a.nodes_in_layer(11)[0].kind, RunNodeKind::FinalAeonBoss);
    }

    #[test]
    fn run_map_guarantees_node_variety_across_intermediate_layers() {
        for seed in [1_u64, 77, 999, 20_261_225] {
            let map = generate_run_map(seed, 3, 10);
            assert!(map.is_valid_dag(), "invalid DAG for seed {seed}");
            for required in [
                RunNodeKind::CurioShop,
                RunNodeKind::RestForge,
                RunNodeKind::BlessingAltar,
                RunNodeKind::Occurrence,
                RunNodeKind::Elite,
                RunNodeKind::DomainBoss,
                RunNodeKind::FinalAeonBoss,
            ] {
                assert!(
                    map.nodes.iter().any(|n| n.kind == required),
                    "seed {seed} missing {required}"
                );
            }
        }
    }

    #[test]
    fn run_map_handles_small_layer_count_and_enforces_edge_transitions() {
        let mut map = generate_run_map(13, 0, 1);
        assert_eq!(map.layers, MIN_RUN_LAYERS);
        assert!(map.is_valid_dag());
        assert!(map.has_domain_boss());

        // Cannot jump straight to final boss from before layer 0.
        let boss_id = map.final_boss_id().expect("final boss exists");
        assert!(matches!(
            map.advance_to(boss_id),
            Err(RunMapError::InvalidTransition { from: None, to }) if to == boss_id
        ));
        assert!(matches!(
            map.mark_current_cleared(),
            Err(RunMapError::NoCurrentNode)
        ));

        let entry = map.legal_next_nodes()[0];
        map.advance_to(entry).expect("enter layer 0");
        map.mark_current_cleared().expect("clear layer 0");
        assert_eq!(map.completed_layers, 1);
        // Clearing same node twice must not double-count.
        map.mark_current_cleared().expect("idempotent clear");
        assert_eq!(map.completed_layers, 1);
    }

    #[test]
    fn run_map_edges_are_sorted_deduplicated_and_strictly_forward() {
        let map = generate_run_map(314_159, 6, 14);
        for node in &map.nodes {
            let mut sorted = node.edges_out.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(node.edges_out, sorted);
            for &next_id in &node.edges_out {
                let target = map.node(next_id).expect("edge target exists");
                assert_eq!(target.layer, node.layer + 1);
            }
            if node.kind == RunNodeKind::FinalAeonBoss {
                assert!(node.edges_out.is_empty());
            } else {
                assert!(!node.edges_out.is_empty());
            }
        }
    }

    #[test]
    fn draft_offer_contains_three_distinct_real_hsr_catalog_cards() {
        let catalog_ids: Vec<CardDefId> = full_catalog().into_iter().map(|c| c.id).collect();
        let offer_a = generate_draft_offer(1, 555, 2, false);
        let offer_b = generate_draft_offer(1, 555, 2, false);
        assert_eq!(offer_a, offer_b);

        for choice in &offer_a.choices {
            assert!(catalog_ids.contains(&choice.card_def_id));
            assert!(is_valid_hsr_card_id(&choice.card_def_id));
        }
        assert_ne!(
            offer_a.choices[0].card_def_id,
            offer_a.choices[1].card_def_id
        );
        assert_ne!(
            offer_a.choices[1].card_def_id,
            offer_a.choices[2].card_def_id
        );
        assert_ne!(
            offer_a.choices[0].card_def_id,
            offer_a.choices[2].card_def_id
        );
    }

    #[test]
    fn boss_draft_offer_guarantees_high_rarity_and_pre_upgraded_options() {
        let offer = generate_draft_offer(99, 8_888, 4, true);
        assert!(matches!(
            offer.choices[0].rarity,
            ef_hsr_sets::CardRarity::Rare | ef_hsr_sets::CardRarity::Mythic
        ));
        assert!(offer.choices.iter().all(|c| c.upgraded));
        assert_eq!(offer.skip_bonus_shards, 50);
    }

    #[test]
    fn apply_draft_pick_adds_card_or_awards_skip_shards_and_rejects_bad_index() {
        let mut deck = starter_run_deck(7);
        let initial_len = deck.len();
        let mut shards = 10_u32;
        let offer = generate_draft_offer(2, 7, 1, false);

        let picked = apply_draft_pick(&mut deck, &mut shards, &offer, Some(1))
            .expect("valid pick")
            .expect("picked card");
        assert_eq!(picked.card_def_id, offer.choices[1].card_def_id);
        assert_eq!(deck.len(), initial_len + 1);
        assert_eq!(shards, 10);

        let skipped = apply_draft_pick(&mut deck, &mut shards, &offer, None).expect("skip ok");
        assert!(skipped.is_none());
        assert_eq!(deck.len(), initial_len + 1);
        assert_eq!(shards, 10 + offer.skip_bonus_shards);

        assert!(matches!(
            apply_draft_pick(&mut deck, &mut shards, &offer, Some(3)),
            Err(DraftActionError::InvalidChoiceIndex { index: 3 })
        ));
    }

    #[test]
    fn apply_draft_pick_rejects_fabricated_non_catalog_card_id() {
        let mut deck = starter_run_deck(1);
        let mut shards = 0;
        let mut offer = generate_draft_offer(3, 1, 0, false);
        offer.choices[0].card_def_id = CardDefId::new("fake-999");

        assert!(matches!(
            apply_draft_pick(&mut deck, &mut shards, &offer, Some(0)),
            Err(DraftActionError::UnknownCatalogCard(id)) if id.0 == "fake-999"
        ));
    }

    #[test]
    fn upgrade_and_remove_card_in_deck_enforce_catalog_and_deck_invariants() {
        let mut deck = starter_run_deck(21);
        let target_id = deck[0].card_def_id.clone();
        let upgraded = upgrade_card_in_deck(&mut deck, &target_id).expect("upgrade succeeds");
        assert!(upgraded.upgraded);

        assert!(matches!(
            upgrade_card_in_deck(&mut deck, &target_id),
            Err(DraftActionError::AlreadyUpgraded(id)) if id == target_id
        ));

        let removed = remove_card_from_deck(&mut deck, &target_id).expect("remove succeeds");
        assert_eq!(removed.card_def_id, target_id);
        assert!(matches!(
            remove_card_from_deck(&mut deck, &target_id),
            Err(DraftActionError::CardNotInDeck(id)) if id == target_id
        ));

        // Trim down to 1 card and confirm last card cannot be removed.
        while deck.len() > 1 {
            let id = deck[0].card_def_id.clone();
            let _ = remove_card_from_deck(&mut deck, &id).expect("remove down to one");
        }
        let last_id = deck[0].card_def_id.clone();
        assert!(matches!(
            remove_card_from_deck(&mut deck, &last_id),
            Err(DraftActionError::DeckTooSmall)
        ));

        let decklist = run_deck_to_decklist(&deck);
        assert_eq!(decklist.mainboard_count(), 1);
    }

    #[test]
    fn modifier_bundle_aggregates_curios_equations_and_ascension_scaling() {
        let curios = starter_curio_catalog();
        let equations = starter_equation_catalog();
        let bundle = RunModifierBundle::from_progression(4, curios.clone(), equations);

        // ThresholdProtocol(4) = 16_000 bps -> 160%, plus 1 negative curio (+5%) = 165%.
        assert_eq!(bundle.enemy_life_scale_pct, 165);
        // Curios: +3 + 2 + 2 + 2 - 2 = +7; Equations: +2 + 4 + 6 + 8 = +20 => +27.
        assert_eq!(bundle.starting_life_bonus, 27);
        // Equations turn-1 mana: 0 + 1 + 1 + 2 = 4 (capped at 4).
        assert_eq!(bundle.bonus_mana_turn1, 4);
        assert_eq!(bundle.effective_player_starting_life(40), 67);
        assert_eq!(bundle.effective_enemy_starting_life(40), 66);
        assert_eq!(
            bundle.weighted_paths(),
            vec![HsrPath::Hunt, HsrPath::Elation, HsrPath::Remembrance]
        );
        assert!(curios.iter().any(|c| c.kind == CurioKind::Negative));

        let mut counts = BTreeMap::new();
        counts.insert(HsrPath::Preservation, 2);
        counts.insert(HsrPath::Abundance, 1);
        let statuses = bundle.equation_statuses(&counts);
        assert_eq!(
            statuses[0],
            ("eq-silver-rampart".to_owned(), EquationStatus::Active)
        );
        assert_eq!(
            statuses[1],
            ("eq-stellar-lance".to_owned(), EquationStatus::Dormant)
        );
    }

    #[test]
    fn build_node_match_config_integrates_with_match_controller_contract() {
        let bundle = RunModifierBundle::from_progression(
            2,
            starter_curio_catalog().into_iter().take(2).collect(),
            starter_equation_catalog().into_iter().take(2).collect(),
        );
        let cfg = build_node_match_config(PlayerId(0), 2, &bundle, 101);
        assert_eq!(cfg.format, DeckFormat::HsrStoryDuel);
        assert_eq!(cfg.best_of, 1);
        assert!(cfg.free_first_mulligan);
        assert_eq!(cfg.seat_order, vec![PlayerId(0), PlayerId(1)]);
        assert_eq!(cfg.human_seats, vec![PlayerId(0)]);

        let high_asc_cfg = build_node_match_config(PlayerId(1), 7, &bundle, 102);
        assert!(!high_asc_cfg.free_first_mulligan);
        assert_eq!(high_asc_cfg.seat_order, vec![PlayerId(1), PlayerId(0)]);
        assert_eq!(high_asc_cfg.human_seats, vec![PlayerId(1)]);

        let boss_scaling = compute_encounter_scaling(&bundle, RunNodeKind::FinalAeonBoss, 40, 40);
        assert!(boss_scaling.enemy_starting_life > 80);
        assert_eq!(boss_scaling.player_bonus_mana_turn1, 1);
    }

    #[test]
    fn daily_and_weekly_challenge_seeds_are_deterministic_and_distinct() {
        let d1 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-25");
        let d2 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-25");
        let w1 = derive_challenge_seed(ChallengeKind::Weekly, "2026-W52");

        assert_eq!(d1, d2);
        assert_ne!(d1.seed, w1.seed);
        assert_eq!(d1.mutators.len(), 2);
        assert_eq!(w1.mutators.len(), 3);
        assert!(d1.ascension <= 8);
        assert!((3..=8).contains(&w1.ascension));
    }

    #[test]
    fn verify_daily_challenge_seed_produces_stable_fnv1a_digest_and_score() {
        let actions = vec![
            ChallengeAction::EnterNode { node_id: 0 },
            ChallengeAction::ClearNode {
                node_id: 0,
                turns_taken: 5,
                life_remaining: 36,
            },
            ChallengeAction::PickDraft {
                offer_id: 1,
                choice_index: Some(0),
            },
            ChallengeAction::UpgradeCard {
                card_def_id: "hss-001".to_owned(),
            },
        ];

        let v1 = verify_daily_challenge_seed("daily:2026-12-25", &actions);
        let v2 = verify_daily_challenge_seed("2026-12-25", &actions);
        assert!(v1.verified);
        assert_eq!(v1, v2);
        assert!(v1.score > 0);
        assert_eq!(v1.actions_replayed, 4);

        let mut tampered = actions;
        tampered.push(ChallengeAction::AcquireCurio {
            curio_id: "curio-amber-talisman".to_owned(),
        });
        let v3 = verify_daily_challenge_seed("daily:2026-12-25", &tampered);
        assert!(v3.verified);
        assert_ne!(v1.replay_digest, v3.replay_digest);
        assert!(v3.score > v1.score);
    }

    #[test]
    fn verify_daily_challenge_seed_rejects_empty_key_and_causal_violations() {
        let empty = verify_daily_challenge_seed("   ", &[]);
        assert!(!empty.verified);
        assert!(empty.failure_reason.is_some());

        let uncleared_entry = vec![ChallengeAction::ClearNode {
            node_id: 7,
            turns_taken: 3,
            life_remaining: 30,
        }];
        let bad_order = verify_daily_challenge_seed("weekly:2026-W52", &uncleared_entry);
        assert!(!bad_order.verified);
        assert_eq!(bad_order.score, 0);

        let post_abandon = vec![
            ChallengeAction::AbandonRun,
            ChallengeAction::EnterNode { node_id: 0 },
        ];
        let bad_abandon = verify_daily_challenge_seed("daily:2026-12-25", &post_abandon);
        assert!(!bad_abandon.verified);
    }

    #[test]
    fn simulate_roguelike_run_completes_boss_and_is_bit_for_bit_deterministic() {
        let r1 = simulate_roguelike_run(2026_1225);
        let r2 = simulate_roguelike_run(2026_1225);
        let r3 = simulate_roguelike_run(999_999);

        assert_eq!(r1, r2);
        assert!(r1.boss_defeated);
        assert_eq!(r1.total_layers, DEFAULT_SIMULATION_LAYERS);
        assert_eq!(r1.nodes_visited, DEFAULT_SIMULATION_LAYERS);
        assert_eq!(r1.nodes_cleared, DEFAULT_SIMULATION_LAYERS);
        assert!(r1.score > 0);
        assert!(r1.final_deck_size >= 6);
        assert_ne!(r1.replay_digest, r3.replay_digest);
    }

    #[test]
    fn core_engine_types_round_trip_through_serde_json() {
        let map = generate_run_map(1234, 2, 8);
        let map_json = serde_json::to_string(&map).expect("serialize map");
        let map_back: RunMap = serde_json::from_str(&map_json).expect("deserialize map");
        assert_eq!(map, map_back);

        let offer = generate_draft_offer(5, 1234, 2, false);
        let offer_json = serde_json::to_string(&offer).expect("serialize offer");
        let offer_back: DraftOffer = serde_json::from_str(&offer_json).expect("deserialize offer");
        assert_eq!(offer, offer_back);

        let report = simulate_roguelike_run(1234);
        let report_json = serde_json::to_string(&report).expect("serialize report");
        let report_back: RoguelikeRunReport =
            serde_json::from_str(&report_json).expect("deserialize report");
        assert_eq!(report, report_back);
    }
}
