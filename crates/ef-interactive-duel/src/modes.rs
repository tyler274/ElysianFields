//! Per-mode runtime adapters reusing existing headless workspace crates without duplicating rules.

use ef_arena_ux::{
    ControlMode, PauseDecision, PriorityStopConfig, build_action_tooltip, should_pause_for_player,
};
use ef_match_controller::parse_step_key;
use ef_mtg_rules::{
    ActionLegality, FormatRules, GameState, PlayerId, PlayerStatus, PriorityOutcome,
};
use ef_mtg_tutorial::{GuidanceDirector, GuidanceLevel, LessonId, PlayerEvent, TutorialPrompt};
use ef_playable_shell::{
    AudioDistributionMode, CommanderPodConfig, ModeLaunchResult, PlayableShell, RenderBudgetTier,
    SaveProfileV1, ShellCommand, ShellError, TheaterReplayRequest,
};
use ef_pvpve_betrayal_engine::{
    BetrayalEvent, BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DEFAULT_BASE_BOSS_HP,
    DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_LOOT_HEIST_PCT, DEFAULT_SEAT_STARTING_GOLD,
    PvPvERaidSession, RaidPayoutReport, RaidPhase, arm_betrayal_plan, derive_secret_token,
    settle_raid, trigger_raccoon_betrayal,
};
use ef_roguelike_pvpve::{BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET};
use ef_roguelike_run_engine::{
    ChallengeAction, DRAFT_CHOICE_COUNT, DraftOffer, RunDeckCard, RunMap, RunNodeKind,
    apply_draft_pick, generate_draft_offer, generate_run_map, starter_curio_catalog,
    starter_equation_catalog, starter_run_deck, upgrade_card_in_deck, verify_daily_challenge_seed,
};
use ef_story_duel::{
    BotDecision, BotPersona, PodScriptEvent, PodSimulationReport, StoryBeatTrigger,
    StoryEncounterSpec, choose_bot_decision, find_encounter, run_pod_turn_loop,
    run_pod_turn_loop_with_events,
};

use crate::{InteractiveError, LegalAction, PlayMode};

/// Default layer count for interactive roguelike expeditions (keeps scripted sessions brisk).
pub(crate) const DEFAULT_ROGUELIKE_LAYERS: usize = 6;

/// Canonical Book 1 Theater Archive act count exposed in interactive Stage3D mode.
const STAGE3D_BOOK1_ACT_COUNT: u8 = 5;

/// Result emitted internally by executing a single mode action.
pub(crate) struct ModeStepResult {
    pub summary: String,
    pub cues: Vec<String>,
    pub guidance_prompt: Option<TutorialPrompt>,
    pub completed: bool,
}

/// Active mode runtime holding authoritative state from the corresponding domain crate.
#[derive(Debug, Clone)]
pub(crate) enum ModeRuntime {
    Tutorial {
        encounter: StoryEncounterSpec,
        game: GameState,
        director: GuidanceDirector,
        priority_cfg: PriorityStopConfig,
        boss_phase: u8,
        completed: bool,
    },
    Story {
        encounter: StoryEncounterSpec,
        game: GameState,
        director: GuidanceDirector,
        boss_phase: u8,
        pod_report: Option<PodSimulationReport>,
        completed: bool,
    },
    Commander {
        encounter: StoryEncounterSpec,
        pod_config: CommanderPodConfig,
        game: GameState,
        priority_cfg: PriorityStopConfig,
        commander_damage_dealt: u32,
        pod_report: Option<PodSimulationReport>,
        completed: bool,
    },
    Roguelike {
        map: RunMap,
        deck: Vec<RunDeckCard>,
        shards: u32,
        curios_collected: usize,
        equations_active: usize,
        pending_offer: Option<DraftOffer>,
        offer_counter: u64,
        action_log: Vec<ChallengeAction>,
        player_life: i32,
        node_cleared: bool,
        boss_defeated: bool,
        score: u64,
        challenge_digest: u64,
        completed: bool,
    },
    PvPvE {
        raid: PvPvERaidSession,
        betrayer_seat: PlayerId,
        secret_token: String,
        betrayal_armed: bool,
        betrayal_event: Option<BetrayalEvent>,
        payout_report: Option<RaidPayoutReport>,
        completed: bool,
    },
    Stage3d {
        shell: Box<PlayableShell>,
        next_act_index: u8,
        max_unlocked_book: u32,
        replayed_acts: Vec<String>,
        spoiler_block_verified: bool,
        skip_latency_ms: Option<u64>,
        completed: bool,
    },
}

impl ModeRuntime {
    pub(crate) fn new(mode: PlayMode, seed: u64) -> Result<(Self, Vec<String>), InteractiveError> {
        match mode {
            PlayMode::Tutorial => {
                let encounter = load_encounter("hss-act-00-doomsday-beast")?;
                let seats = vec![PlayerId(0), PlayerId(1)];
                let game = GameState::new_game(FormatRules::HsrStoryDuel, seats)
                    .map_err(|err| InteractiveError::Rules(err.to_string()))?;
                let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
                director
                    .start_lesson(LessonId::ManaAndCasting)
                    .map_err(|err| InteractiveError::Story(err.to_string()))?;
                let mut priority_cfg = PriorityStopConfig::default();
                if let Some(m1) = parse_step_key("M1") {
                    let _ = priority_cfg.own_turn_stops.insert(m1);
                }
                let start_cues = collect_start_cues(&encounter);
                Ok((
                    Self::Tutorial {
                        encounter,
                        game,
                        director,
                        priority_cfg,
                        boss_phase: 1,
                        completed: false,
                    },
                    start_cues,
                ))
            }
            PlayMode::Story => {
                let encounter = load_encounter("jarilo-act-01-cocolia")?;
                let seats = vec![PlayerId(0), PlayerId(1)];
                let game = GameState::new_game(FormatRules::HsrStoryDuel, seats)
                    .map_err(|err| InteractiveError::Rules(err.to_string()))?;
                let director = GuidanceDirector::new(GuidanceLevel::ContextualHints);
                let start_cues = collect_start_cues(&encounter);
                Ok((
                    Self::Story {
                        encounter,
                        game,
                        director,
                        boss_phase: 1,
                        pod_report: None,
                        completed: false,
                    },
                    start_cues,
                ))
            }
            PlayMode::Commander => {
                let encounter = load_encounter("parlor-pod-01-astral-express")?;
                let pod_config = CommanderPodConfig::default();
                pod_config.validate()?;
                let seats = vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
                let game = GameState::new_game(FormatRules::Commander, seats)
                    .map_err(|err| InteractiveError::Rules(err.to_string()))?;
                let priority_cfg = PriorityStopConfig::default();
                let start_cues = collect_start_cues(&encounter);
                Ok((
                    Self::Commander {
                        encounter,
                        pod_config,
                        game,
                        priority_cfg,
                        commander_damage_dealt: 0,
                        pod_report: None,
                        completed: false,
                    },
                    start_cues,
                ))
            }
            PlayMode::Roguelike => {
                let map = generate_run_map(seed, 1, DEFAULT_ROGUELIKE_LAYERS);
                let deck = starter_run_deck(seed);
                let cues = vec![format!("du.map.generated.layers={}", map.layers)];
                Ok((
                    Self::Roguelike {
                        map,
                        deck,
                        shards: 100,
                        curios_collected: 0,
                        equations_active: 0,
                        pending_offer: None,
                        offer_counter: 1,
                        action_log: Vec::new(),
                        player_life: 40,
                        node_cleared: false,
                        boss_defeated: false,
                        score: 0,
                        challenge_digest: 0,
                        completed: false,
                    },
                    cues,
                ))
            }
            PlayMode::PvPvE => {
                let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
                let session_id = format!("interactive-pvpve-{seed:016x}");
                let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
                    extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
                    max_syndicate_size: 2,
                };
                let raid = PvPvERaidSession::new(
                    session_id.clone(),
                    seats.clone(),
                    rule,
                    "Stellaron Trash-Lord",
                    DEFAULT_BASE_BOSS_HP,
                    DEFAULT_SEAT_STARTING_GOLD,
                    DEFAULT_INITIAL_TEAM_VAULT,
                )
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
                let betrayer_idx = usize::try_from(seed % 4).unwrap_or(0);
                let betrayer_seat = seats[betrayer_idx];
                let secret_token = derive_secret_token(&session_id, betrayer_seat, seed);
                let cues = vec![format!("pvpve.lobby.ready.seats={}", seats.len())];
                Ok((
                    Self::PvPvE {
                        raid,
                        betrayer_seat,
                        secret_token,
                        betrayal_armed: false,
                        betrayal_event: None,
                        payout_report: None,
                        completed: false,
                    },
                    cues,
                ))
            }
            PlayMode::Stage3d => {
                let shell = PlayableShell::new("stelle-interactive", RenderBudgetTier::Desktop)?;
                let cues = vec!["stage3d.theater.ready.acts=51".to_owned()];
                Ok((
                    Self::Stage3d {
                        shell: Box::new(shell),
                        next_act_index: 1,
                        max_unlocked_book: 1,
                        replayed_acts: Vec::new(),
                        spoiler_block_verified: false,
                        skip_latency_ms: None,
                        completed: false,
                    },
                    cues,
                ))
            }
        }
    }

    pub(crate) fn turn_number(&self) -> u32 {
        match self {
            Self::Tutorial { game, .. }
            | Self::Story { game, .. }
            | Self::Commander { game, .. } => game.turn_order.turn_number(),
            Self::Roguelike { map, .. } => {
                u32::try_from(map.completed_layers.saturating_add(1)).unwrap_or(u32::MAX)
            }
            Self::PvPvE { raid, .. } => match raid.phase {
                RaidPhase::Lobby => 1,
                RaidPhase::CoOpBossFight => 2,
                RaidPhase::BetrayalRevealed1v3 => 3,
                RaidPhase::SurvivorsWin | RaidPhase::ArchRaccoonWins | RaidPhase::BossWins => 4,
            },
            Self::Stage3d { replayed_acts, .. } => {
                u32::try_from(replayed_acts.len().saturating_add(1)).unwrap_or(u32::MAX)
            }
        }
    }

    pub(crate) fn phase_label(&self) -> String {
        match self {
            Self::Tutorial { game, .. }
            | Self::Story { game, .. }
            | Self::Commander { game, .. } => format!("{:?}", game.phase),
            Self::Roguelike {
                map,
                pending_offer,
                boss_defeated,
                ..
            } => {
                if *boss_defeated {
                    "run_complete".to_owned()
                } else if pending_offer.is_some() {
                    "draft_offer".to_owned()
                } else if let Some(node_id) = map.current_node_id {
                    format!("node_{node_id}")
                } else {
                    "map_entry".to_owned()
                }
            }
            Self::PvPvE { raid, .. } => format!("{:?}", raid.phase),
            Self::Stage3d { shell, .. } => match &shell.state {
                ef_playable_shell::LauncherState::Title => "title".to_owned(),
                ef_playable_shell::LauncherState::ModeSelect => "mode_select".to_owned(),
                ef_playable_shell::LauncherState::ActiveMode { mode } => {
                    format!("active_{}", mode.label())
                }
                ef_playable_shell::LauncherState::Paused { .. } => "paused".to_owned(),
                ef_playable_shell::LauncherState::ArchiveReplay { act_id, .. } => {
                    format!("replay_{act_id}")
                }
            },
        }
    }

    pub(crate) fn is_complete(&self) -> bool {
        match self {
            Self::Tutorial { completed, .. }
            | Self::Story { completed, .. }
            | Self::Commander { completed, .. }
            | Self::Roguelike { completed, .. }
            | Self::PvPvE { completed, .. }
            | Self::Stage3d { completed, .. } => *completed,
        }
    }

    pub(crate) fn legal_actions(&self, guidance_level: GuidanceLevel) -> Vec<LegalAction> {
        if self.is_complete() {
            return Vec::new();
        }
        match self {
            Self::Tutorial {
                game,
                director,
                priority_cfg,
                ..
            } => {
                let mut actions = Vec::new();
                let active_prompt = director
                    .current_prompt(game, PlayerId(0))
                    .map(|(_, prompt)| prompt);
                let pass_note = match should_pause_for_player(
                    game,
                    PlayerId(0),
                    1,
                    !game.stack.is_empty(),
                    priority_cfg,
                ) {
                    PauseDecision::Pause { reason } => reason,
                    PauseDecision::AutoPass => "Auto-pass eligible on quiet windows.".to_owned(),
                };
                if let Some(step) = director.current_step() {
                    actions.push(make_action(
                        step.expected_action_tag.clone(),
                        step.prompt.suggested_action_label.clone(),
                        step.prompt.plain_language_explanation.clone(),
                        step.prompt.cr_reference.clone(),
                        guidance_level,
                        active_prompt.clone(),
                    ));
                    actions.push(make_action(
                        "request_hint",
                        "Request Hint",
                        "Ask Asta for a gentle reminder on the current tutorial step.",
                        step.prompt.cr_reference.clone(),
                        guidance_level,
                        active_prompt.clone(),
                    ));
                    actions.push(make_action(
                        "safe_rewind",
                        "Safe Rewind",
                        "Clear any misclick warning and replay the current lesson step.",
                        "TUT-REWIND",
                        guidance_level,
                        active_prompt,
                    ));
                }
                actions.push(make_action(
                    "pass_priority",
                    "Pass Priority",
                    format!(
                        "Pass priority along APNAP order and advance the turn step. {pass_note}"
                    ),
                    "CR 117.4",
                    guidance_level,
                    None,
                ));
                actions.push(make_action(
                    "complete_duel",
                    "Complete Tutorial Duel",
                    "Finish the guided Herta Space Station awakening duel.",
                    "CR 104.2a",
                    guidance_level,
                    None,
                ));
                actions
            }
            Self::Story {
                game,
                boss_phase,
                encounter,
                ..
            } => {
                let boss_life = game.players.get(&PlayerId(1)).map_or(0, |p| p.life);
                vec![
                    make_action(
                        "pass_priority",
                        "Pass Priority",
                        "Pass priority and advance toward the next story beat.",
                        "CR 117.4",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "strike_boss",
                        format!("Strike Cocolia (HP {boss_life}, Phase {boss_phase})"),
                        "Deal 10 story combat damage to advance the Jarilo-VI boss phase.",
                        "CR 120.3",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "advance_turn",
                        "Advance Turn",
                        "Move to the next player turn in the story duel.",
                        "CR 500.1",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "simulate_encounter",
                        format!("Simulate {}", encounter.encounter_id),
                        "Run the deterministic story encounter turn loop with boss triggers.",
                        "CR 500-514",
                        guidance_level,
                        None,
                    ),
                ]
            }
            Self::Commander {
                game,
                pod_config,
                priority_cfg,
                commander_damage_dealt,
                ..
            } => {
                let pause_decision = should_pause_for_player(
                    game,
                    PlayerId(0),
                    4,
                    !game.stack.is_empty(),
                    priority_cfg,
                );
                let control_hint = match pause_decision {
                    PauseDecision::Pause { reason } => reason,
                    PauseDecision::AutoPass => {
                        "SmartPass active; auto-passing quiet windows.".to_owned()
                    }
                };
                vec![
                    make_action(
                        "pass_priority",
                        "Pass Priority",
                        format!(
                            "Rotate APNAP priority across all {} seats (bracket {}). {control_hint}",
                            pod_config.seat_count, pod_config.power_bracket
                        ),
                        "CR 117.3d",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "advance_turn",
                        "Advance Turn",
                        "Advance turn order clockwise across the 4-player Commander pod.",
                        "CR 800.4",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "toggle_full_control",
                        "Toggle Full Control",
                        "Switch priority stop behavior between SmartPass and FullControl.",
                        "CR 117.3",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "deal_commander_damage",
                        format!("Commander Strike ({commander_damage_dealt}/21)"),
                        "Deal 7 commander combat damage toward seat 1 (21 lethal per CR 903.10a).",
                        "CR 903.10a",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "simulate_pod",
                        "Simulate Pod Turn Loop",
                        "Run the deterministic 4-player Commander pod simulation.",
                        "CR 903.1",
                        guidance_level,
                        None,
                    ),
                ]
            }
            Self::Roguelike {
                map,
                pending_offer,
                node_cleared,
                ..
            } => {
                let mut actions = Vec::new();
                if let Some(offer) = pending_offer {
                    for (idx, option) in offer.choices.iter().enumerate() {
                        actions.push(make_action(
                            format!("pick_draft:{idx}"),
                            format!("Draft {}", option.card_def_id.0),
                            format!(
                                "Add {} ({:?}) to the run deck.",
                                option.card_def_id.0, option.rarity
                            ),
                            "DU-DRAFT",
                            guidance_level,
                            None,
                        ));
                    }
                    actions.push(make_action(
                        "skip_draft",
                        "Skip Draft",
                        format!(
                            "Skip the draft and earn +{} shards.",
                            offer.skip_bonus_shards
                        ),
                        "DU-DRAFT",
                        guidance_level,
                        None,
                    ));
                } else if map.current_node_id.is_some() && !*node_cleared {
                    actions.push(make_action(
                        "clear_node",
                        "Clear Active Node",
                        "Resolve the current Divergent Universe node and claim rewards.",
                        "DU-NODE",
                        guidance_level,
                        None,
                    ));
                    actions.push(make_action(
                        "upgrade_card",
                        "Upgrade Starter Card",
                        "Upgrade the first un-upgraded card in the run deck.",
                        "DU-FORGE",
                        guidance_level,
                        None,
                    ));
                } else {
                    for node_id in map.legal_next_nodes() {
                        let kind = map
                            .node(node_id)
                            .map_or(RunNodeKind::Combat, |node| node.kind);
                        actions.push(make_action(
                            format!("enter_node:{node_id}"),
                            format!("Enter {kind} #{node_id}"),
                            format!("Traverse the run DAG to layer node #{node_id} ({kind})."),
                            "DU-MAP",
                            guidance_level,
                            None,
                        ));
                    }
                }
                actions
            }
            Self::PvPvE {
                raid,
                betrayal_armed,
                ..
            } => match raid.phase {
                RaidPhase::Lobby => vec![make_action(
                    "start_boss_fight",
                    "Start Co-Op Boss Fight",
                    "Transition the 4-seat raid lobby into the co-op boss fight.",
                    "PVPVE-LOBBY",
                    guidance_level,
                    None,
                )],
                RaidPhase::CoOpBossFight => {
                    let mut actions = vec![
                        make_action(
                            "contribute_vault",
                            "Contribute 20g Each to Vault",
                            "Move 20 personal gold from each seat into the shared team vault.",
                            "PVPVE-VAULT",
                            guidance_level,
                            None,
                        ),
                        make_action(
                            "attack_boss",
                            "Co-Op Boss Strike",
                            "Each seated player strikes the Stellaron Trash-Lord for 25 damage.",
                            "PVPVE-BOSS",
                            guidance_level,
                            None,
                        ),
                    ];
                    if !*betrayal_armed {
                        actions.push(make_action(
                            "arm_betrayal",
                            "Arm Secret Betrayal Plan",
                            "Arm the hidden Trashy Raccoon heist plan for the designated seat.",
                            "PVPVE-SECRET",
                            guidance_level,
                            None,
                        ));
                    } else {
                        actions.push(make_action(
                            "trigger_betrayal",
                            "Reveal Trashy Raccoon Betrayal",
                            "Flip the raid into 1v3 betrayal mode and escrow the bounty pool.",
                            "PVPVE-HEIST",
                            guidance_level,
                            None,
                        ));
                    }
                    actions
                }
                RaidPhase::BetrayalRevealed1v3 => vec![
                    make_action(
                        "survivors_finish_raid",
                        "Survivors Defeat Betrayer & Boss",
                        "Eliminate the Arch-Raccoon, claim the bounty, slay the boss, and settle.",
                        "PVPVE-SETTLE",
                        guidance_level,
                        None,
                    ),
                    make_action(
                        "betrayer_steal_vault",
                        "Arch-Raccoon Wipes Survivors",
                        "Eliminate loyalists as the Arch-Raccoon and settle the stolen vault.",
                        "PVPVE-SETTLE",
                        guidance_level,
                        None,
                    ),
                ],
                RaidPhase::SurvivorsWin | RaidPhase::ArchRaccoonWins | RaidPhase::BossWins => {
                    vec![make_action(
                        "settle_raid",
                        "Settle Raid Payouts",
                        "Verify gold/shard conservation and assign title badges.",
                        "PVPVE-SETTLE",
                        guidance_level,
                        None,
                    )]
                }
            },
            Self::Stage3d {
                next_act_index,
                spoiler_block_verified,
                skip_latency_ms,
                ..
            } => {
                let mut actions = Vec::new();
                if *next_act_index <= STAGE3D_BOOK1_ACT_COUNT {
                    actions.push(make_action(
                        "replay_next_act",
                        format!("Replay book-01-act-{next_act_index:02}"),
                        "Launch the next Book 1 Stage3D act under Commercial narrator fallback.",
                        "STAGE3D-ACT",
                        guidance_level,
                        None,
                    ));
                }
                if !*spoiler_block_verified {
                    actions.push(make_action(
                        "probe_spoiler_block",
                        "Probe Spoiler Firewall",
                        "Verify future Book 5B replay fails closed at Book 1 unlock.",
                        "STAGE3D-FIREWALL",
                        guidance_level,
                        None,
                    ));
                }
                if skip_latency_ms.is_none() {
                    actions.push(make_action(
                        "instant_skip",
                        "Instant Skip (0 ms)",
                        "Verify cutscene skip completes with zero blocking milliseconds.",
                        "STAGE3D-SKIP",
                        guidance_level,
                        None,
                    ));
                }
                actions.push(make_action(
                    "toggle_clarity",
                    "Toggle Tactical Clarity",
                    "Switch between 3D cinematic and flat tactical clarity presentation.",
                    "UX-CLARITY",
                    guidance_level,
                    None,
                ));
                actions.push(make_action(
                    "cycle_color_vision",
                    "Cycle WCAG Color Vision",
                    "Advance the saved accessibility color-vision profile.",
                    "UX-WCAG",
                    guidance_level,
                    None,
                ));
                actions.push(make_action(
                    "finish_theater",
                    "Complete Theater Showcase",
                    "Close the Stage3D Theater Archive session cleanly.",
                    "STAGE3D-DONE",
                    guidance_level,
                    None,
                ));
                actions
            }
        }
    }

    pub(crate) fn apply_action(
        &mut self,
        mode: PlayMode,
        action_id: &str,
        profile: &mut SaveProfileV1,
        guidance_enabled: bool,
        seed: u64,
    ) -> Result<ModeStepResult, InteractiveError> {
        match self {
            Self::Tutorial {
                encounter,
                game,
                director,
                priority_cfg: _,
                boss_phase,
                completed,
            } => apply_tutorial_action(
                mode,
                action_id,
                encounter,
                game,
                director,
                boss_phase,
                completed,
                profile,
                guidance_enabled,
            ),
            Self::Story {
                encounter,
                game,
                director: _,
                boss_phase,
                pod_report,
                completed,
            } => apply_story_action(
                mode, action_id, encounter, game, boss_phase, pod_report, completed, profile,
            ),
            Self::Commander {
                encounter,
                pod_config: _,
                game,
                priority_cfg,
                commander_damage_dealt,
                pod_report,
                completed,
            } => apply_commander_action(
                mode,
                action_id,
                encounter,
                game,
                priority_cfg,
                commander_damage_dealt,
                pod_report,
                completed,
            ),
            Self::Roguelike {
                map,
                deck,
                shards,
                curios_collected,
                equations_active,
                pending_offer,
                offer_counter,
                action_log,
                player_life,
                node_cleared,
                boss_defeated,
                score,
                challenge_digest,
                completed,
            } => apply_roguelike_action(
                mode,
                action_id,
                seed,
                map,
                deck,
                shards,
                curios_collected,
                equations_active,
                pending_offer,
                offer_counter,
                action_log,
                player_life,
                node_cleared,
                boss_defeated,
                score,
                challenge_digest,
                completed,
            ),
            Self::PvPvE {
                raid,
                betrayer_seat,
                secret_token,
                betrayal_armed,
                betrayal_event,
                payout_report,
                completed,
            } => apply_pvpve_action(
                mode,
                action_id,
                raid,
                *betrayer_seat,
                secret_token,
                betrayal_armed,
                betrayal_event,
                payout_report,
                completed,
            ),
            Self::Stage3d {
                shell,
                next_act_index,
                max_unlocked_book,
                replayed_acts,
                spoiler_block_verified,
                skip_latency_ms,
                completed,
            } => apply_stage3d_action(
                mode,
                action_id,
                shell,
                next_act_index,
                *max_unlocked_book,
                replayed_acts,
                spoiler_block_verified,
                skip_latency_ms,
                completed,
                profile,
            ),
        }
    }

    pub(crate) fn set_guidance_level(&mut self, level: GuidanceLevel) {
        match self {
            Self::Tutorial { director, .. } | Self::Story { director, .. } => {
                director.set_guidance_level(level);
            }
            _ => {}
        }
    }

    pub(crate) fn digest_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        match self {
            Self::Tutorial {
                game,
                director,
                boss_phase,
                completed,
                ..
            } => {
                buf.extend_from_slice(&game.turn_order.turn_number().to_le_bytes());
                buf.extend_from_slice(format!("{:?}", game.phase).as_bytes());
                buf.extend_from_slice(&(director.current_step_index() as u64).to_le_bytes());
                buf.extend_from_slice(director.guidance_level().label().as_bytes());
                buf.push(*boss_phase);
                buf.push(u8::from(*completed));
            }
            Self::Story {
                game,
                boss_phase,
                pod_report,
                completed,
                ..
            } => {
                buf.extend_from_slice(&game.turn_order.turn_number().to_le_bytes());
                buf.extend_from_slice(format!("{:?}", game.phase).as_bytes());
                let boss_life = game.players.get(&PlayerId(1)).map_or(0, |p| p.life);
                buf.extend_from_slice(&boss_life.to_le_bytes());
                buf.push(*boss_phase);
                buf.push(u8::from(pod_report.is_some()));
                buf.push(u8::from(*completed));
            }
            Self::Commander {
                game,
                priority_cfg,
                commander_damage_dealt,
                pod_report,
                completed,
                ..
            } => {
                buf.extend_from_slice(&game.turn_order.turn_number().to_le_bytes());
                buf.extend_from_slice(format!("{:?}", game.phase).as_bytes());
                buf.extend_from_slice(format!("{:?}", priority_cfg.control_mode).as_bytes());
                buf.extend_from_slice(&commander_damage_dealt.to_le_bytes());
                buf.push(u8::from(pod_report.is_some()));
                buf.push(u8::from(*completed));
            }
            Self::Roguelike {
                map,
                deck,
                shards,
                curios_collected,
                equations_active,
                boss_defeated,
                score,
                challenge_digest,
                completed,
                ..
            } => {
                buf.extend_from_slice(&(map.completed_layers as u64).to_le_bytes());
                buf.extend_from_slice(&map.current_node_id.unwrap_or(u32::MAX).to_le_bytes());
                buf.extend_from_slice(&(deck.len() as u64).to_le_bytes());
                buf.extend_from_slice(&shards.to_le_bytes());
                buf.extend_from_slice(&(*curios_collected as u64).to_le_bytes());
                buf.extend_from_slice(&(*equations_active as u64).to_le_bytes());
                buf.extend_from_slice(&score.to_le_bytes());
                buf.extend_from_slice(&challenge_digest.to_le_bytes());
                buf.push(u8::from(*boss_defeated));
                buf.push(u8::from(*completed));
            }
            Self::PvPvE {
                raid,
                betrayal_armed,
                payout_report,
                completed,
                ..
            } => {
                buf.extend_from_slice(format!("{:?}", raid.phase).as_bytes());
                buf.extend_from_slice(&raid.boss_hp.to_le_bytes());
                buf.extend_from_slice(&raid.team_vault_gold.to_le_bytes());
                buf.extend_from_slice(&raid.bounty_escrow_gold.to_le_bytes());
                buf.push(u8::from(*betrayal_armed));
                buf.push(u8::from(payout_report.is_some()));
                buf.push(u8::from(*completed));
            }
            Self::Stage3d {
                shell,
                next_act_index,
                replayed_acts,
                spoiler_block_verified,
                skip_latency_ms,
                completed,
                ..
            } => {
                buf.push(*next_act_index);
                buf.extend_from_slice(&(replayed_acts.len() as u64).to_le_bytes());
                buf.push(u8::from(shell.flat_tactical_clarity));
                buf.extend_from_slice(format!("{:?}", shell.profile.color_vision).as_bytes());
                buf.push(u8::from(*spoiler_block_verified));
                buf.extend_from_slice(&skip_latency_ms.unwrap_or(u64::MAX).to_le_bytes());
                buf.push(u8::from(*completed));
            }
        }
        buf
    }
}

fn load_encounter(id: &str) -> Result<StoryEncounterSpec, InteractiveError> {
    find_encounter(id).ok_or_else(|| InteractiveError::Story(format!("missing encounter `{id}`")))
}

fn collect_start_cues(encounter: &StoryEncounterSpec) -> Vec<String> {
    encounter
        .cue_hooks
        .iter()
        .filter(|hook| matches!(hook.trigger, StoryBeatTrigger::OnDuelStart))
        .map(|hook| hook.audio_cue_id.clone())
        .collect()
}

fn make_action(
    action_id: impl Into<String>,
    label: impl Into<String>,
    description: impl Into<String>,
    cr_rule_ref: impl Into<String>,
    guidance_level: GuidanceLevel,
    guidance_prompt: Option<TutorialPrompt>,
) -> LegalAction {
    let label = label.into();
    let tooltip = build_action_tooltip(&label, &ActionLegality::Legal, guidance_level);
    LegalAction {
        action_id: action_id.into(),
        label,
        description: description.into(),
        cr_rule_ref: cr_rule_ref.into(),
        tooltip,
        guidance_prompt,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal mode adapter mutates authoritative tutorial state and save profile together"
)]
fn apply_tutorial_action(
    mode: PlayMode,
    action_id: &str,
    encounter: &StoryEncounterSpec,
    game: &mut GameState,
    director: &mut GuidanceDirector,
    boss_phase: &mut u8,
    completed: &mut bool,
    profile: &mut SaveProfileV1,
    guidance_enabled: bool,
) -> Result<ModeStepResult, InteractiveError> {
    if let Some(step) = director.current_step().cloned()
        && action_id == step.expected_action_tag
    {
        let next_prompt = director
            .on_player_event(PlayerEvent::MatchedGoal {
                step_id: step.step_id.clone(),
            })
            .map(|(_, p)| p);
        let mut cues = Vec::new();
        if action_id == "pass_priority" {
            let apnap = game.turn_order.apnap_order();
            let outcome = game.priority.pass_priority(&apnap);
            if matches!(outcome, PriorityOutcome::ResolveTopOrAdvanceStep) {
                advance_game_step(game);
            }
        }
        if director.is_lesson_complete() {
            let _ = profile
                .tutorial
                .completed_lesson_ids
                .insert(LessonId::ManaAndCasting.slug().to_owned());
            profile.tutorial.hand_held_completed = true;
            profile.tutorial.onboarding_complete = true;
            cues.push("hss-00-lesson-complete".to_owned());
        }
        if game.turn_order.turn_number() >= 2 && *boss_phase < 2 {
            *boss_phase = 2;
            cues.extend(
                encounter
                    .cue_hooks
                    .iter()
                    .filter(|h| {
                        matches!(
                            h.trigger,
                            StoryBeatTrigger::OnTurnNumber(2)
                                | StoryBeatTrigger::OnBossPhaseShift { phase: 2 }
                        )
                    })
                    .map(|h| h.audio_cue_id.clone()),
            );
        }
        return Ok(ModeStepResult {
            summary: format!(
                "completed tutorial step `{}` via `{action_id}`",
                step.step_id
            ),
            cues,
            guidance_prompt: if guidance_enabled { next_prompt } else { None },
            completed: false,
        });
    }

    match action_id {
        "request_hint" => {
            let prompt = director
                .on_player_event(PlayerEvent::AskedForHint)
                .map(|(_, p)| p);
            Ok(ModeStepResult {
                summary: "displayed tutorial coaching hint".to_owned(),
                cues: vec!["vo.hss.asta.hint".to_owned()],
                guidance_prompt: prompt,
                completed: false,
            })
        }
        "safe_rewind" => {
            let prompt = director
                .on_player_event(PlayerEvent::RequestedRewind)
                .map(|(_, p)| p);
            Ok(ModeStepResult {
                summary: "executed safe rewind on active tutorial step".to_owned(),
                cues: vec!["ui.tutorial.safe_rewind".to_owned()],
                guidance_prompt: if guidance_enabled { prompt } else { None },
                completed: false,
            })
        }
        "pass_priority" => {
            let apnap = game.turn_order.apnap_order();
            let outcome = game.priority.pass_priority(&apnap);
            if matches!(outcome, PriorityOutcome::ResolveTopOrAdvanceStep) {
                advance_game_step(game);
            }
            Ok(ModeStepResult {
                summary: format!("passed priority in tutorial (phase {:?})", game.phase),
                cues: Vec::new(),
                guidance_prompt: if guidance_enabled {
                    director.current_prompt(game, PlayerId(0)).map(|(_, p)| p)
                } else {
                    None
                },
                completed: false,
            })
        }
        "complete_duel" => {
            let _ = profile
                .tutorial
                .completed_lesson_ids
                .insert(LessonId::ManaAndCasting.slug().to_owned());
            profile.tutorial.onboarding_complete = true;
            profile.tutorial.hand_held_completed = true;
            *completed = true;
            let cues = encounter
                .cue_hooks
                .iter()
                .filter(|h| matches!(h.trigger, StoryBeatTrigger::OnDuelVictory))
                .map(|h| h.audio_cue_id.clone())
                .collect();
            Ok(ModeStepResult {
                summary: "completed guided tutorial duel on Herta Space Station".to_owned(),
                cues,
                guidance_prompt: None,
                completed: true,
            })
        }
        _ => {
            let _ = director.on_player_event(PlayerEvent::WrongAction {
                attempted_label: action_id.to_owned(),
                reason: "Action is not currently legal for this tutorial step.".to_owned(),
            });
            Err(InteractiveError::InvalidAction {
                action_id: action_id.to_owned(),
                mode,
            })
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal story adapter updates rules state, boss phase, cues, and campaign save bitset"
)]
fn apply_story_action(
    mode: PlayMode,
    action_id: &str,
    encounter: &StoryEncounterSpec,
    game: &mut GameState,
    boss_phase: &mut u8,
    pod_report: &mut Option<PodSimulationReport>,
    completed: &mut bool,
    profile: &mut SaveProfileV1,
) -> Result<ModeStepResult, InteractiveError> {
    match action_id {
        "pass_priority" => {
            let apnap = game.turn_order.apnap_order();
            let outcome = game.priority.pass_priority(&apnap);
            if matches!(outcome, PriorityOutcome::ResolveTopOrAdvanceStep) {
                advance_game_step(game);
            }
            Ok(ModeStepResult {
                summary: format!("passed priority in story duel (phase {:?})", game.phase),
                cues: Vec::new(),
                guidance_prompt: None,
                completed: false,
            })
        }
        "advance_turn" => {
            let next_active = game.turn_order.advance_turn();
            if let Some(seat) = next_active {
                game.priority.grant_to_active(seat);
            }
            let turn = game.turn_order.turn_number();
            let cues = encounter
                .cue_hooks
                .iter()
                .filter(|h| matches!(h.trigger, StoryBeatTrigger::OnTurnNumber(t) if t == turn))
                .map(|h| h.audio_cue_id.clone())
                .collect();
            Ok(ModeStepResult {
                summary: format!("advanced story duel to turn {turn}"),
                cues,
                guidance_prompt: None,
                completed: false,
            })
        }
        "strike_boss" => {
            let mut cues = Vec::new();
            if let Some(boss) = game.players.get_mut(&PlayerId(1)) {
                boss.life = boss.life.saturating_sub(10);
            }
            let boss_life = game.players.get(&PlayerId(1)).map_or(0, |p| p.life);
            if boss_life <= 20 && *boss_phase < 2 {
                *boss_phase = 2;
                cues.extend(
                    encounter
                        .cue_hooks
                        .iter()
                        .filter(|h| {
                            matches!(
                                h.trigger,
                                StoryBeatTrigger::OnPlayerLifeAtOrBelow { .. }
                                    | StoryBeatTrigger::OnBossPhaseShift { phase: 2 }
                            )
                        })
                        .map(|h| h.audio_cue_id.clone()),
                );
            }
            let sbas = game.check_state_based_actions();
            game.apply_sba(&sbas);
            let done = game.turn_order.apnap_order().len() <= 1;
            if done {
                *completed = true;
                profile.mark_volume_cleared(0)?;
                cues.extend(
                    encounter
                        .cue_hooks
                        .iter()
                        .filter(|h| matches!(h.trigger, StoryBeatTrigger::OnDuelVictory))
                        .map(|h| h.audio_cue_id.clone()),
                );
            }
            Ok(ModeStepResult {
                summary: format!("struck Cocolia for 10 damage (remaining life {boss_life})"),
                cues,
                guidance_prompt: None,
                completed: done,
            })
        }
        "simulate_encounter" => {
            let events = [
                PodScriptEvent::BossPhaseShift { turn: 2, phase: 2 },
                PodScriptEvent::SetPlayerLife {
                    turn: 3,
                    player: PlayerId(1),
                    life: 0,
                },
            ];
            let report = run_pod_turn_loop_with_events(encounter, 6, &events)
                .map_err(|err| InteractiveError::Story(err.to_string()))?;
            let cues = report.fired_cue_hooks.clone();
            *pod_report = Some(report);
            *completed = true;
            profile.mark_volume_cleared(0)?;
            Ok(ModeStepResult {
                summary: "simulated Jarilo-VI Cocolia encounter to completion".to_owned(),
                cues,
                guidance_prompt: None,
                completed: true,
            })
        }
        _ => Err(InteractiveError::InvalidAction {
            action_id: action_id.to_owned(),
            mode,
        }),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal commander adapter tracks 4-seat rules state, control mode, and pod report"
)]
fn apply_commander_action(
    mode: PlayMode,
    action_id: &str,
    encounter: &StoryEncounterSpec,
    game: &mut GameState,
    priority_cfg: &mut PriorityStopConfig,
    commander_damage_dealt: &mut u32,
    pod_report: &mut Option<PodSimulationReport>,
    completed: &mut bool,
) -> Result<ModeStepResult, InteractiveError> {
    match action_id {
        "pass_priority" => {
            let apnap = game.turn_order.apnap_order();
            let holder = game.priority.holder().unwrap_or(PlayerId(0));
            let bot_note = if holder == PlayerId(0) {
                "human".to_owned()
            } else {
                match choose_bot_decision(game, holder, BotPersona::PoliticalCommander) {
                    BotDecision::HoldForResponse { .. } => "bot_hold".to_owned(),
                    BotDecision::PassPriority | BotDecision::AdvanceStep => "bot_pass".to_owned(),
                    BotDecision::Concede => "bot_concede".to_owned(),
                }
            };
            let outcome = game.priority.pass_priority(&apnap);
            if matches!(outcome, PriorityOutcome::ResolveTopOrAdvanceStep) {
                advance_game_step(game);
            }
            Ok(ModeStepResult {
                summary: format!("passed commander priority ({holder}: {bot_note})"),
                cues: Vec::new(),
                guidance_prompt: None,
                completed: false,
            })
        }
        "advance_turn" => {
            let next_active = game.turn_order.advance_turn();
            if let Some(seat) = next_active {
                game.priority.grant_to_active(seat);
            }
            let turn = game.turn_order.turn_number();
            let cues = encounter
                .cue_hooks
                .iter()
                .filter(|h| matches!(h.trigger, StoryBeatTrigger::OnTurnNumber(t) if t == turn))
                .map(|h| h.audio_cue_id.clone())
                .collect();
            Ok(ModeStepResult {
                summary: format!("advanced 4-player commander pod to turn {turn}"),
                cues,
                guidance_prompt: None,
                completed: false,
            })
        }
        "toggle_full_control" => {
            priority_cfg.control_mode = match priority_cfg.control_mode {
                ControlMode::SmartPass => ControlMode::FullControl,
                ControlMode::FullControl => ControlMode::SmartPass,
            };
            Ok(ModeStepResult {
                summary: format!("set control mode to {:?}", priority_cfg.control_mode),
                cues: vec!["ui.control.toggled".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "deal_commander_damage" => {
            *commander_damage_dealt = commander_damage_dealt.saturating_add(7);
            if let Some(opponent) = game.players.get_mut(&PlayerId(1)) {
                opponent.life = opponent.life.saturating_sub(7);
                if *commander_damage_dealt >= 21 {
                    opponent.status = PlayerStatus::Lost(
                        ef_mtg_rules::LossReason::LethalCommanderDamage(ef_mtg_rules::ObjectId(1)),
                    );
                    game.turn_order.mark_eliminated(PlayerId(1));
                }
            }
            let sbas = game.check_state_based_actions();
            game.apply_sba(&sbas);
            let done = *commander_damage_dealt >= 21;
            if done {
                *completed = true;
            }
            Ok(ModeStepResult {
                summary: format!(
                    "dealt 7 commander damage to seat 1 (total {commander_damage_dealt}/21)"
                ),
                cues: if done {
                    vec!["commander.lethal.cr_903_10a".to_owned()]
                } else {
                    vec!["commander.combat.hit".to_owned()]
                },
                guidance_prompt: None,
                completed: done,
            })
        }
        "simulate_pod" => {
            let report = run_pod_turn_loop(encounter, 4)
                .map_err(|err| InteractiveError::Story(err.to_string()))?;
            let cues = report.fired_cue_hooks.clone();
            *pod_report = Some(report);
            *completed = true;
            Ok(ModeStepResult {
                summary: "simulated 4-player Astral Express Parlor pod (4 turns)".to_owned(),
                cues,
                guidance_prompt: None,
                completed: true,
            })
        }
        _ => Err(InteractiveError::InvalidAction {
            action_id: action_id.to_owned(),
            mode,
        }),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal roguelike adapter owns map, deck, draft offer, modifiers, and challenge log"
)]
fn apply_roguelike_action(
    mode: PlayMode,
    action_id: &str,
    seed: u64,
    map: &mut RunMap,
    deck: &mut Vec<RunDeckCard>,
    shards: &mut u32,
    curios_collected: &mut usize,
    equations_active: &mut usize,
    pending_offer: &mut Option<DraftOffer>,
    offer_counter: &mut u64,
    action_log: &mut Vec<ChallengeAction>,
    player_life: &mut i32,
    node_cleared: &mut bool,
    boss_defeated: &mut bool,
    score: &mut u64,
    challenge_digest: &mut u64,
    completed: &mut bool,
) -> Result<ModeStepResult, InteractiveError> {
    if let Some(node_str) = action_id.strip_prefix("enter_node:") {
        let node_id: u32 =
            node_str
                .parse()
                .map_err(|_parse_err| InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                })?;
        if pending_offer.is_some() {
            return Err(InteractiveError::InvalidAction {
                action_id: action_id.to_owned(),
                mode,
            });
        }
        let entered = map
            .advance_to(node_id)
            .map_err(|err| InteractiveError::Roguelike(err.to_string()))?;
        let kind = entered.kind;
        *node_cleared = false;
        action_log.push(ChallengeAction::EnterNode { node_id });
        return Ok(ModeStepResult {
            summary: format!("entered roguelike node #{node_id} ({kind})"),
            cues: vec![format!("du.node.enter.{kind}")],
            guidance_prompt: None,
            completed: false,
        });
    }

    if let Some(pick_str) = action_id.strip_prefix("pick_draft:") {
        let choice_idx: usize =
            pick_str
                .parse()
                .map_err(|_parse_err| InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                })?;
        let offer = pending_offer
            .take()
            .ok_or_else(|| InteractiveError::InvalidAction {
                action_id: action_id.to_owned(),
                mode,
            })?;
        if choice_idx >= DRAFT_CHOICE_COUNT || choice_idx >= offer.choices.len() {
            *pending_offer = Some(offer);
            return Err(InteractiveError::InvalidAction {
                action_id: action_id.to_owned(),
                mode,
            });
        }
        let picked = match apply_draft_pick(deck, shards, &offer, Some(choice_idx)) {
            Ok(card) => card,
            Err(err) => {
                *pending_offer = Some(offer);
                return Err(InteractiveError::Roguelike(err.to_string()));
            }
        };
        action_log.push(ChallengeAction::PickDraft {
            offer_id: offer.offer_id,
            choice_index: Some(choice_idx),
        });
        let card_label = picked
            .map(|c| c.card_def_id.0)
            .unwrap_or_else(|| "none".to_owned());
        return Ok(ModeStepResult {
            summary: format!("drafted `{card_label}` (deck size {})", deck.len()),
            cues: vec!["du.draft.picked".to_owned()],
            guidance_prompt: None,
            completed: false,
        });
    }

    match action_id {
        "skip_draft" => {
            let offer = pending_offer
                .take()
                .ok_or_else(|| InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                })?;
            let _ = match apply_draft_pick(deck, shards, &offer, None) {
                Ok(card) => card,
                Err(err) => {
                    *pending_offer = Some(offer);
                    return Err(InteractiveError::Roguelike(err.to_string()));
                }
            };
            action_log.push(ChallengeAction::PickDraft {
                offer_id: offer.offer_id,
                choice_index: None,
            });
            Ok(ModeStepResult {
                summary: format!(
                    "skipped draft (+{} shards, total {shards})",
                    offer.skip_bonus_shards
                ),
                cues: vec!["du.draft.skipped".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "upgrade_card" => {
            let target = deck
                .iter()
                .find(|c| !c.upgraded)
                .map(|c| c.card_def_id.clone())
                .ok_or_else(|| {
                    InteractiveError::Roguelike("no un-upgraded cards remain".to_owned())
                })?;
            let _ = upgrade_card_in_deck(deck, &target)
                .map_err(|err| InteractiveError::Roguelike(err.to_string()))?;
            action_log.push(ChallengeAction::UpgradeCard {
                card_def_id: target.0.clone(),
            });
            Ok(ModeStepResult {
                summary: format!("upgraded card `{}`", target.0),
                cues: vec!["du.forge.upgrade".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "clear_node" => {
            let node_id = map
                .current_node_id
                .ok_or_else(|| InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                })?;
            if *node_cleared {
                return Err(InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                });
            }
            let (kind, reward_seed) = map
                .node(node_id)
                .map(|n| (n.kind, n.reward_seed))
                .ok_or_else(|| InteractiveError::Roguelike(format!("missing node {node_id}")))?;
            let _ = map
                .mark_current_cleared()
                .map_err(|err| InteractiveError::Roguelike(err.to_string()))?;
            *node_cleared = true;
            *player_life = player_life.saturating_sub(2).max(1);
            *shards = shards.saturating_add(35);
            action_log.push(ChallengeAction::ClearNode {
                node_id,
                turns_taken: 4,
                life_remaining: *player_life,
            });
            let mut cues = vec![format!("du.node.cleared.{kind}")];
            match kind {
                RunNodeKind::FinalAeonBoss => {
                    *boss_defeated = true;
                    *completed = true;
                    let key = format!("daily:interactive-{seed}");
                    let verified = verify_daily_challenge_seed(&key, action_log);
                    *score = verified.score;
                    *challenge_digest = verified.replay_digest;
                    cues.push("du.boss.defeated".to_owned());
                }
                RunNodeKind::Elite | RunNodeKind::DomainBoss => {
                    let catalog = starter_curio_catalog();
                    if *curios_collected < catalog.len() {
                        let curio_id = catalog[*curios_collected].id.clone();
                        *curios_collected += 1;
                        action_log.push(ChallengeAction::AcquireCurio { curio_id });
                        cues.push("du.curio.acquired".to_owned());
                    }
                    let offer = generate_draft_offer(
                        *offer_counter,
                        reward_seed,
                        1,
                        kind == RunNodeKind::DomainBoss,
                    );
                    *offer_counter = offer_counter.saturating_add(1);
                    *pending_offer = Some(offer);
                }
                RunNodeKind::BlessingAltar => {
                    let eq_catalog = starter_equation_catalog();
                    if *equations_active < eq_catalog.len() {
                        *equations_active += 1;
                        cues.push("du.equation.activated".to_owned());
                    }
                }
                _ => {
                    let offer = generate_draft_offer(*offer_counter, reward_seed, 1, false);
                    *offer_counter = offer_counter.saturating_add(1);
                    *pending_offer = Some(offer);
                }
            }
            Ok(ModeStepResult {
                summary: format!("cleared node #{node_id} ({kind}, shards {shards})"),
                cues,
                guidance_prompt: None,
                completed: *completed,
            })
        }
        _ => Err(InteractiveError::InvalidAction {
            action_id: action_id.to_owned(),
            mode,
        }),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal PvPvE adapter drives live PvPvERaidSession, secret plan, and settlement"
)]
fn apply_pvpve_action(
    mode: PlayMode,
    action_id: &str,
    raid: &mut PvPvERaidSession,
    betrayer_seat: PlayerId,
    secret_token: &str,
    betrayal_armed: &mut bool,
    betrayal_event: &mut Option<BetrayalEvent>,
    payout_report: &mut Option<RaidPayoutReport>,
    completed: &mut bool,
) -> Result<ModeStepResult, InteractiveError> {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    match action_id {
        "start_boss_fight" => {
            let phase = raid
                .start_boss_fight()
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            Ok(ModeStepResult {
                summary: format!("started co-op boss fight (phase {phase:?})"),
                cues: vec!["pvpve.boss.engaged".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "contribute_vault" => {
            for seat in seats {
                let _ = raid
                    .contribute_to_vault(seat, 20)
                    .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            }
            Ok(ModeStepResult {
                summary: format!(
                    "4 seats contributed 20g each (vault {}g)",
                    raid.team_vault_gold
                ),
                cues: vec!["pvpve.vault.funded".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "attack_boss" => {
            for seat in seats {
                let _ = raid
                    .attack_boss(seat, 25)
                    .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            }
            Ok(ModeStepResult {
                summary: format!("co-op round struck boss (remaining HP {})", raid.boss_hp),
                cues: vec!["pvpve.boss.damaged".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "arm_betrayal" => {
            let plan = BetrayalPlan::new(
                betrayer_seat,
                DEFAULT_LOOT_HEIST_PCT,
                DEFAULT_AHA_ANNOUNCEMENT_CUE,
            )
            .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            arm_betrayal_plan(raid, plan, secret_token.to_owned())
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            *betrayal_armed = true;
            Ok(ModeStepResult {
                summary: format!("armed hidden betrayal gambit for seat {betrayer_seat}"),
                cues: vec!["pvpve.betrayal.armed_redacted".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "trigger_betrayal" => {
            let event = trigger_raccoon_betrayal(raid, betrayer_seat, secret_token)
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let cue = event.aha_announcement_cue.clone();
            let gold_stolen = event.gold_stolen;
            *betrayal_event = Some(event);
            Ok(ModeStepResult {
                summary: format!(
                    "seat {betrayer_seat} betrayed squad, stealing {gold_stolen}g into 1v3 phase"
                ),
                cues: vec![cue],
                guidance_prompt: None,
                completed: false,
            })
        }
        "survivors_finish_raid" => {
            let loyalists: Vec<PlayerId> = seats
                .into_iter()
                .filter(|&seat| seat != betrayer_seat)
                .collect();
            let _ = raid
                .attack_seat(loyalists[0], betrayer_seat, 20)
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let _ = raid
                .attack_seat(loyalists[1], betrayer_seat, 25)
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let remaining = u32::try_from(raid.boss_hp.max(1)).unwrap_or(1);
            let _ = raid
                .attack_boss(loyalists[2], remaining)
                .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let report =
                settle_raid(raid).map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let conserved = report.economy_conserved;
            *payout_report = Some(report);
            *completed = true;
            Ok(ModeStepResult {
                summary: format!("survivors won and settled raid (economy_conserved={conserved})"),
                cues: vec!["pvpve.raid.survivors_win".to_owned()],
                guidance_prompt: None,
                completed: true,
            })
        }
        "betrayer_steal_vault" => {
            for seat in seats {
                if seat != betrayer_seat {
                    let _ = raid
                        .attack_seat(betrayer_seat, seat, 50)
                        .map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
                }
            }
            let report =
                settle_raid(raid).map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let conserved = report.economy_conserved;
            *payout_report = Some(report);
            *completed = true;
            Ok(ModeStepResult {
                summary: format!(
                    "arch-raccoon won and settled raid (economy_conserved={conserved})"
                ),
                cues: vec!["pvpve.raid.arch_raccoon_win".to_owned()],
                guidance_prompt: None,
                completed: true,
            })
        }
        "settle_raid" => {
            let report =
                settle_raid(raid).map_err(|err| InteractiveError::PvPvE(err.to_string()))?;
            let conserved = report.economy_conserved;
            *payout_report = Some(report);
            *completed = true;
            Ok(ModeStepResult {
                summary: format!("settled terminal raid (economy_conserved={conserved})"),
                cues: vec!["pvpve.raid.settled".to_owned()],
                guidance_prompt: None,
                completed: true,
            })
        }
        _ => Err(InteractiveError::InvalidAction {
            action_id: action_id.to_owned(),
            mode,
        }),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal Stage3D adapter orchestrates PlayableShell archive, firewall probe, and profile prefs"
)]
fn apply_stage3d_action(
    mode: PlayMode,
    action_id: &str,
    shell: &mut PlayableShell,
    next_act_index: &mut u8,
    max_unlocked_book: u32,
    replayed_acts: &mut Vec<String>,
    spoiler_block_verified: &mut bool,
    skip_latency_ms: &mut Option<u64>,
    completed: &mut bool,
    profile: &mut SaveProfileV1,
) -> Result<ModeStepResult, InteractiveError> {
    match action_id {
        "replay_next_act" => {
            if *next_act_index > STAGE3D_BOOK1_ACT_COUNT {
                return Err(InteractiveError::InvalidAction {
                    action_id: action_id.to_owned(),
                    mode,
                });
            }
            let act_id = format!("book-01-act-{next_act_index:02}");
            let receipt = shell.launch_theater_archive(TheaterReplayRequest {
                volume_id: "book-01".to_owned(),
                act_id: act_id.clone(),
                max_unlocked_book,
                audio_mode: AudioDistributionMode::Commercial,
            })?;
            let fallbacks = match receipt {
                ModeLaunchResult::TheaterArchive {
                    commercial_fallback_count,
                    ..
                } => commercial_fallback_count,
                _ => 0,
            };
            replayed_acts.push(act_id.clone());
            *next_act_index = next_act_index.saturating_add(1);
            Ok(ModeStepResult {
                summary: format!("replayed `{act_id}` (commercial fallbacks: {fallbacks})"),
                cues: vec![format!("stage3d.act.{act_id}")],
                guidance_prompt: None,
                completed: false,
            })
        }
        "probe_spoiler_block" => {
            let blocked = matches!(
                shell.launch_theater_archive(TheaterReplayRequest {
                    volume_id: "book-05b".to_owned(),
                    act_id: "book-05b-act-01".to_owned(),
                    max_unlocked_book: 1,
                    audio_mode: AudioDistributionMode::Commercial,
                }),
                Err(ShellError::SpoilerFirewallBlocked { .. })
            );
            *spoiler_block_verified = blocked;
            Ok(ModeStepResult {
                summary: format!("spoiler firewall probe for book-05b blocked={blocked}"),
                cues: vec!["stage3d.firewall.verified".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "instant_skip" => {
            let _ = shell.apply_command(ShellCommand::skip_instant())?;
            let audit = shell.input_router.audit_instant_skip_guarantee();
            *skip_latency_ms = Some(audit.max_skip_latency_ms);
            profile.tutorial.instant_skip_verified = audit.zero_ms_skip_guaranteed;
            Ok(ModeStepResult {
                summary: format!("instant skip verified ({} ms)", audit.max_skip_latency_ms),
                cues: vec!["stage3d.skip.0ms".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "toggle_clarity" => {
            let _ = shell.apply_command(ShellCommand::ToggleClarity)?;
            Ok(ModeStepResult {
                summary: format!(
                    "toggled tactical clarity to {}",
                    shell.flat_tactical_clarity
                ),
                cues: vec!["ui.clarity.toggled".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "cycle_color_vision" => {
            let _ = shell.apply_command(ShellCommand::CycleColorVision)?;
            profile.color_vision = shell.profile.color_vision;
            Ok(ModeStepResult {
                summary: format!("cycled color vision to {:?}", profile.color_vision),
                cues: vec!["ui.wcag.cycled".to_owned()],
                guidance_prompt: None,
                completed: false,
            })
        }
        "finish_theater" => {
            *completed = true;
            profile.mark_volume_cleared(0)?;
            Ok(ModeStepResult {
                summary: format!(
                    "completed Stage3D theater showcase ({} acts replayed)",
                    replayed_acts.len()
                ),
                cues: vec!["stage3d.theater.complete".to_owned()],
                guidance_prompt: None,
                completed: true,
            })
        }
        _ => Err(InteractiveError::InvalidAction {
            action_id: action_id.to_owned(),
            mode,
        }),
    }
}

fn advance_game_step(game: &mut GameState) {
    let (next_phase, is_new_turn) = game.phase.next_step();
    game.phase = next_phase;
    if is_new_turn {
        if let Some(next_active) = game.turn_order.advance_turn() {
            game.priority.grant_to_active(next_active);
        }
    } else if next_phase.grants_normal_priority() {
        game.priority
            .grant_to_active(game.turn_order.active_player());
    }
}
