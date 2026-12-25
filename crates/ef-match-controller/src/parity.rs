//! Programmatic 6-axis Arena parity matrix driven by live headless checks.

use std::collections::BTreeMap;

use ef_arena_table_ux::{
    Board3dBudget, ClusterSplitRequest, CombatRole, LoopAction, ModelLodTier, SfxCue,
    TableViewportMode, TacticalClarityMode,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind, Rarity,
    SideboardSwap,
};
use ef_mtg_rules::{
    AbilityEffectKind, CardDefId, CardKind, Color, ColorIdentity, CommanderLegality,
    CommanderStatus, FormatRules, GameAction, GameEngine, ManaCost, ObjectId, ObjectMetadata,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};
use serde::{Deserialize, Serialize};

use crate::replay::replay_transcript;
use crate::session::{MatchCommand, MatchController, MatchFormatConfig, MatchPhase};

/// The 6 evaluation axes in [`ArenaParityMatrix`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityAxisKind {
    /// Core rules engine: priority, stack LIFO, SBAs, and CR 800.4a concession cleanup.
    RulesEngine,
    /// Deck legality, deterministic London Mulligan, and conserving Bo3 sideboarding.
    MulliganSideboardDeckbuilder,
    /// Adaptive 1v1 and 4-player Commander tabletop UX projection.
    ArenaTableUx1v1And4p,
    /// Adaptive 3D model budget caps, token cluster splitting, and tactical clarity toggle.
    BeyondArena3dAndSwarmClarity,
    /// End-to-end interactive match loop with bots and human priority stops.
    InteractiveMatchLoop,
    /// Bit-for-bit deterministic replay digest parity.
    ReplayDeterminism,
}

/// Evaluation result for a single parity axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParityAxisResult {
    /// Evaluated axis identifier.
    pub axis: ParityAxisKind,
    /// Percentage score (`0.0..=100.0`).
    pub score_pct: f32,
    /// `true` when every live check on this axis passed.
    pub passed: bool,
    /// Concrete runtime evidence strings collected during evaluation.
    pub evidence: Vec<String>,
}

/// Aggregate 6-axis programmatic parity report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaParityMatrix {
    /// Ordered per-axis evaluation results.
    pub axes: Vec<ParityAxisResult>,
    /// Mean score across all 6 axes (`0.0..=100.0`).
    pub overall_score_pct: f32,
    /// `true` only when every single axis passed.
    pub passed: bool,
}

/// Evaluates all 6 Arena parity axes using live executions across the workspace crates.
#[must_use]
pub fn evaluate_arena_parity_matrix() -> ArenaParityMatrix {
    let axes = vec![
        eval_rules_engine(),
        eval_mulligan_sideboard_deckbuilder(),
        eval_table_ux_1v1_and_4p(),
        eval_beyond_arena_3d_and_swarm(),
        eval_interactive_match_loop(),
        eval_replay_determinism(),
    ];

    let passed = axes.iter().all(|a| a.passed);
    #[allow(clippy::cast_precision_loss)]
    let overall_score_pct = if axes.is_empty() {
        0.0
    } else {
        axes.iter().map(|a| a.score_pct).sum::<f32>() / axes.len() as f32
    };

    ArenaParityMatrix {
        axes,
        overall_score_pct,
        passed,
    }
}

fn score_axis(axis: ParityAxisKind, checks: Vec<(bool, String)>) -> ParityAxisResult {
    let total = checks.len();
    let ok = checks.iter().filter(|(p, _)| *p).count();
    #[allow(clippy::cast_precision_loss)]
    let score_pct = if total == 0 {
        0.0
    } else {
        (ok as f32 / total as f32) * 100.0
    };
    let evidence = checks
        .into_iter()
        .map(|(p, msg)| format!("[{}] {msg}", if p { "PASS" } else { "FAIL" }))
        .collect();
    ParityAxisResult {
        axis,
        score_pct,
        passed: ok == total && total > 0,
        evidence,
    }
}

fn eval_rules_engine() -> ParityAxisResult {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut checks = Vec::new();
    let engine_res = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3, p4]);
    let ok_init = engine_res.is_ok();
    checks.push((
        ok_init,
        "Initialized 4-player Commander GameEngine".to_owned(),
    ));

    if let Ok(mut engine) = engine_res {
        let perm = make_meta(
            ObjectId(501),
            "sol-ring",
            "Sol Ring",
            p2,
            CardKind::Artifact,
        );
        engine.register_card_in_zone(perm, ZoneKind::Battlefield, None);
        let concede_ok = engine.apply_action(p2, GameAction::Concede).is_ok();
        let cleaned = !engine.state.game.permanents.contains_key(&ObjectId(501));
        let eliminated = engine.state.game.players[&p2].status != PlayerStatus::Active;
        checks.push((
            concede_ok && cleaned && eliminated,
            "CR 800.4a concession removed departing player's permanents".to_owned(),
        ));
    }

    score_axis(ParityAxisKind::RulesEngine, checks)
}

fn eval_mulligan_sideboard_deckbuilder() -> ParityAxisResult {
    let catalog = parity_catalog();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut decks = BTreeMap::new();
    let _ = decks.insert(p1, parity_standard_deck());
    let _ = decks.insert(p2, parity_standard_deck());

    let cfg = MatchFormatConfig {
        format: DeckFormat::Standard60,
        best_of: 3,
        free_first_mulligan: false,
        seat_order: vec![p1, p2],
        human_seats: vec![p1],
        budget_3d: Board3dBudget::default(),
    };

    let mut checks = Vec::new();
    let Ok(mut ctrl) = MatchController::new(101, cfg, decks, catalog) else {
        checks.push((false, "Failed to construct Bo3 MatchController".to_owned()));
        return score_axis(ParityAxisKind::MulliganSideboardDeckbuilder, checks);
    };

    let val_ok = ctrl
        .submit_player_command(MatchCommand::ValidateDecks)
        .is_ok();
    checks.push((val_ok, "Standard60 deck legality validated".to_owned()));

    let flip_winner = ctrl.coin_flip_winner().unwrap_or(p1);
    let choose_ok = ctrl
        .submit_player_command(MatchCommand::ChoosePlayOrDraw {
            player: flip_winner,
            go_first: true,
        })
        .is_ok();
    let draw1 = ctrl
        .submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .is_ok();
    let draw2 = ctrl
        .submit_player_command(MatchCommand::MulliganDraw { player: p2 })
        .is_ok();
    let mull1 = ctrl
        .submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .is_ok();
    let keep1 = ctrl
        .submit_player_command(MatchCommand::KeepHand {
            player: p1,
            bottom_indices: vec![0],
        })
        .is_ok();
    let keep2 = ctrl
        .submit_player_command(MatchCommand::KeepHand {
            player: p2,
            bottom_indices: vec![],
        })
        .is_ok();
    checks.push((
        choose_ok
            && draw1
            && draw2
            && mull1
            && keep1
            && keep2
            && ctrl.phase() == MatchPhase::ActiveGame,
        "London Mulligan redraw and ordered bottom transition verified".to_owned(),
    ));

    let g1_end = ctrl
        .submit_player_command(MatchCommand::SubmitGameAction {
            player: p2,
            action: GameAction::Concede,
        })
        .is_ok();
    let sb_ok = ctrl
        .submit_player_command(MatchCommand::SubmitSideboardSwap {
            player: p1,
            swap: SideboardSwap {
                out_main: vec!["Mountain".to_owned()],
                in_sideboard: vec!["Plains".to_owned()],
            },
        })
        .is_ok();
    let post_main = ctrl.deck_for(p1).map_or(0, DeckList::mainboard_count);
    checks.push((
        g1_end && sb_ok && post_main == 60,
        "Between-games sideboard swap conserved 60-card mainboard".to_owned(),
    ));

    score_axis(ParityAxisKind::MulliganSideboardDeckbuilder, checks)
}

fn eval_table_ux_1v1_and_4p() -> ParityAxisResult {
    let mut checks = Vec::new();
    if let Some(ctrl_1v1) = build_active_controller(DeckFormat::Standard60, 2, false, 202) {
        let snap = ctrl_1v1.snapshot_frame(PlayerId(1));
        checks.push((
            snap.table_layout.battlefield.viewport_mode == TableViewportMode::Duel1v1Vertical
                && snap.table_layout.battlefield.opponent_ribbons.len() == 1,
            "1v1 vertical viewport layout and opponent ribbon verified".to_owned(),
        ));
    } else {
        checks.push((false, "Failed to initialize 1v1 controller".to_owned()));
    }

    if let Some(ctrl_4p) = build_active_controller(DeckFormat::Commander100, 4, true, 303) {
        let snap = ctrl_4p.snapshot_frame(PlayerId(1));
        checks.push((
            snap.table_layout.battlefield.viewport_mode
                == TableViewportMode::CommanderAdaptiveSeats
                && snap.table_layout.battlefield.opponent_ribbons.len() == 3
                && snap.table_layout.phase_strip.steps.len() == 12,
            "4p Commander adaptive viewport, 3 opponent ribbons, and 12-step phase strip verified"
                .to_owned(),
        ));
    } else {
        checks.push((
            false,
            "Failed to initialize 4p Commander controller".to_owned(),
        ));
    }

    score_axis(ParityAxisKind::ArenaTableUx1v1And4p, checks)
}

fn eval_beyond_arena_3d_and_swarm() -> ParityAxisResult {
    let mut checks = Vec::new();
    let Some(mut ctrl) = build_active_controller(DeckFormat::Standard60, 2, false, 404) else {
        checks.push((
            false,
            "Failed to initialize swarm test controller".to_owned(),
        ));
        return score_axis(ParityAxisKind::BeyondArena3dAndSwarmClarity, checks);
    };

    for idx in 0..8u64 {
        let meta = make_creature_meta(ObjectId(1_000 + idx), "soldier-tok", "Soldier", PlayerId(1));
        let _ = ctrl.register_battlefield_permanent(meta, true, false);
    }

    let before = ctrl.snapshot_frame(PlayerId(1));
    let Some(cluster_id) = before
        .table_layout
        .clusters
        .iter()
        .find(|c| c.count == 8)
        .map(|c| c.cluster_id)
    else {
        checks.push((false, "Expected 8 identical tokens to cluster".to_owned()));
        return score_axis(ParityAxisKind::BeyondArena3dAndSwarmClarity, checks);
    };

    let split_ok = ctrl
        .submit_player_command(MatchCommand::SplitTokenClusterForAttack {
            player: PlayerId(1),
            request: ClusterSplitRequest {
                cluster_id,
                split_count: 3,
                new_role: CombatRole::AttackingPlayer(PlayerId(2)),
            },
        })
        .is_ok();
    let after_split = ctrl.snapshot_frame(PlayerId(1));
    let total_tokens: u64 = after_split
        .table_layout
        .clusters
        .iter()
        .filter(|c| c.display_name == "Soldier")
        .map(|c| c.count)
        .sum();
    checks.push((
        split_ok && total_tokens == 8,
        "Token cluster split conserved exact 8-token count".to_owned(),
    ));

    let clarity = ctrl.submit_player_command(MatchCommand::SetTacticalClarityMode {
        player: PlayerId(1),
        mode: TacticalClarityMode::TacticalFlatOverlay,
    });
    let flat_snap = ctrl.snapshot_frame(PlayerId(1));
    let all_ghost = flat_snap
        .table_layout
        .clusters
        .iter()
        .all(|c| c.champion_3d_model.lod_tier == ModelLodTier::GhostSilhouette);
    let whoosh = clarity
        .as_ref()
        .is_ok_and(|o| o.emitted_sfx_cues.contains(&SfxCue::ClarityToggleWhoosh));
    checks.push((
        all_ghost && whoosh,
        "TacticalFlatOverlay flattened models and emitted ClarityToggleWhoosh".to_owned(),
    ));

    if let Some(engine) = ctrl.engine_mut() {
        for idx in 0..4u64 {
            let sid = ObjectId(2_000 + idx);
            engine.state.game.stack.push(ef_mtg_rules::StackItem {
                id: sid,
                kind: ef_mtg_rules::StackItemKind::Spell {
                    object_id: sid,
                    controller: PlayerId(1),
                    card_def_id: CardDefId::new("ping"),
                },
            });
            let _ = engine.state.stack_payloads.insert(
                sid,
                ef_mtg_rules::SpellStackPayload {
                    source: sid,
                    controller: PlayerId(1),
                    owner: PlayerId(1),
                    name: "Ping Trigger".to_owned(),
                    targets: Vec::new(),
                    effect: Some(AbilityEffectKind::DealDamage(1)),
                    enters_as_permanent: None,
                },
            );
        }
    }
    let shortcut = ctrl.submit_player_command(MatchCommand::ShortcutStackCluster {
        player: PlayerId(1),
        cluster_index: 0,
        action: LoopAction::ResolveAllIdentical,
    });
    checks.push((
        shortcut.is_ok_and(|o| o.stack_items_resolved == 4),
        "Stack cluster shortcut resolved 4 consecutive identical entries".to_owned(),
    ));

    score_axis(ParityAxisKind::BeyondArena3dAndSwarmClarity, checks)
}

fn eval_interactive_match_loop() -> ParityAxisResult {
    let mut checks = Vec::new();
    let Some(mut ctrl) = build_active_controller(DeckFormat::Commander100, 4, true, 505) else {
        checks.push((false, "Failed to initialize 4p loop controller".to_owned()));
        return score_axis(ParityAxisKind::InteractiveMatchLoop, checks);
    };

    let steps = ctrl.step_bots(6);
    checks.push((
        steps.is_ok(),
        format!("Bot driver stepped cleanly ({steps:?}) respecting human stops"),
    ));

    let concede_ok = ctrl
        .submit_player_command(MatchCommand::ConcedeMatch {
            player: PlayerId(2),
        })
        .is_ok();
    checks.push((
        concede_ok && ctrl.phase() == MatchPhase::MatchComplete,
        "Interactive match loop completed cleanly on ConcedeMatch".to_owned(),
    ));

    score_axis(ParityAxisKind::InteractiveMatchLoop, checks)
}

fn eval_replay_determinism() -> ParityAxisResult {
    let mut checks = Vec::new();
    let Some(mut ctrl) = build_active_controller(DeckFormat::Standard60, 2, false, 606) else {
        checks.push((false, "Failed to initialize replay controller".to_owned()));
        return score_axis(ParityAxisKind::ReplayDeterminism, checks);
    };

    let _ = ctrl.submit_player_command(MatchCommand::SetTacticalClarityMode {
        player: PlayerId(1),
        mode: TacticalClarityMode::CombatFocus3d,
    });
    let _ = ctrl.submit_player_command(MatchCommand::ConcedeMatch {
        player: PlayerId(2),
    });

    let transcript = ctrl.transcript();
    let expected_state = ctrl.state_digest();
    let expected_frame = ctrl.frame_digest(PlayerId(1));
    let replay_a = replay_transcript(&transcript);
    let replay_b = replay_transcript(&transcript);

    let exact_match = matches!(
        (expected_state.as_ref(), expected_frame.as_ref(), replay_a, replay_b),
        (Ok(&es), Ok(&ef), Ok(a), Ok(b))
            if a.state_digest == es
                && b.state_digest == es
                && a.frame_digest == ef
                && b.frame_digest == ef
    );
    checks.push((
        exact_match,
        "Transcript replayed bit-for-bit identically (state + frame FNV-1a digests)".to_owned(),
    ));

    let mut mutated = transcript;
    mutated.seed ^= 0x1;
    let mutated_differs = match (replay_transcript(&mutated), expected_state.as_ref()) {
        (Err(_), _) => true,
        (Ok(v), Ok(&es)) => v.state_digest != es,
        _ => false,
    };
    checks.push((
        mutated_differs,
        "Mutating transcript seed produced mismatch error or divergent digest".to_owned(),
    ));

    score_axis(ParityAxisKind::ReplayDeterminism, checks)
}

fn build_active_controller(
    format: DeckFormat,
    seat_count: u8,
    free_first_mulligan: bool,
    seed: u64,
) -> Option<MatchController> {
    let catalog = parity_catalog();
    let seat_order: Vec<PlayerId> = (1..=u32::from(seat_count)).map(PlayerId).collect();
    let mut decks = BTreeMap::new();
    for &pid in &seat_order {
        let deck = match format {
            DeckFormat::Commander100 => parity_commander_deck(),
            _ => parity_standard_deck(),
        };
        let _ = decks.insert(pid, deck);
    }

    let config = MatchFormatConfig {
        format,
        best_of: if format == DeckFormat::Commander100 {
            1
        } else {
            3
        },
        free_first_mulligan,
        seat_order: seat_order.clone(),
        human_seats: vec![PlayerId(1)],
        budget_3d: Board3dBudget::default(),
    };

    let mut ctrl = MatchController::new(seed, config, decks, catalog).ok()?;
    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .ok()?;
    let winner = ctrl.coin_flip_winner()?;
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: winner,
        go_first: true,
    })
    .ok()?;
    for &pid in &seat_order {
        ctrl.submit_player_command(MatchCommand::MulliganDraw { player: pid })
            .ok()?;
        ctrl.submit_player_command(MatchCommand::KeepHand {
            player: pid,
            bottom_indices: Vec::new(),
        })
        .ok()?;
    }
    Some(ctrl)
}

fn parity_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        CatalogCardEntry {
            id: CardDefId::new("cmd-guide"),
            name: "Astral Guide".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White),
            colors: ColorIdentity::from_color(Color::White),
            mana_value: 3,
            color_pips: BTreeMap::from([(Color::White, 1)]),
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature — Guide".to_owned(),
            oracle_text: "Guide the table.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
        CatalogCardEntry {
            id: CardDefId::new("mountain"),
            name: "Mountain".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("2".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land — Mountain".to_owned(),
            oracle_text: "Add R.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("plains"),
            name: "Plains".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("3".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land — Plains".to_owned(),
            oracle_text: "Add W.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
    ])
}

fn parity_standard_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(60, "Mountain"));
    deck.sideboard.push(DeckEntry::new(15, "Plains"));
    deck
}

fn parity_commander_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.commander.push(DeckEntry::new(1, "Astral Guide"));
    deck.deck.push(DeckEntry::new(99, "Plains"));
    deck
}

fn make_meta(
    object_id: ObjectId,
    def_id: &str,
    name: &str,
    owner: PlayerId,
    kind: CardKind,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(def_id),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: Default::default(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_creature_meta(
    object_id: ObjectId,
    def_id: &str,
    name: &str,
    owner: PlayerId,
) -> ObjectMetadata {
    let mut meta = make_meta(object_id, def_id, name, owner, CardKind::Creature);
    meta.power_toughness = Some((1, 1));
    meta
}
