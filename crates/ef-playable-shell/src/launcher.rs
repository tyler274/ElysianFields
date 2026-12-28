#![forbid(unsafe_code)]
//! 6-mode interactive launcher shell integrating story campaign, playable arena slice,
//! 4-6 player Commander pod setup, roguelike endgame, PvPvE betrayal raid, 51-act
//! theater archive replay, meta-progression persistence, and per-frame streaming budgets.

use ef_arena_playable_slice::run_playable_arena_slice_showcase;
use ef_asset_streaming::{
    DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, FrameUploadBudget,
    MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME, PageKey, UploadPriorityQueue,
};
use ef_hsr_story_campaign_complete::{
    build_campaign_catalog, check_volume_metadata_spoiler_safe, probe_unbacked_commercial_block,
    report_is_fail_closed_blocked, run_story_campaign_complete_showcase,
};
use ef_meta_progression::{MetaProfile, encode_meta_save};
use ef_pvpve_betrayal_engine::simulate_pvpve_raccoon_betrayal;
use ef_roguelike_run_engine::simulate_roguelike_run_with_ascension;
use serde::{Deserialize, Serialize};

use crate::ShellError;
use crate::input_routing::{InputRouter, LaunchModeId, NavDirection, ShellCommand};
use crate::save_profile::{
    AudioDistributionMode, FNV1A_64_OFFSET_BASIS, SaveProfileV1, SaveSlotStore,
};

/// Minimum players allowed in a Commander pod.
pub const MIN_COMMANDER_POD_SEATS: u8 = 4;

/// Maximum players allowed in a Commander pod.
pub const MAX_COMMANDER_POD_SEATS: u8 = 6;

/// Maximum number of entries retained in [`PlayableShell::launched_history`].
const MAX_LAUNCH_HISTORY: usize = 256;

/// Target platform streaming upload budget tier checked by the shell.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderBudgetTier {
    /// Desktop hardware tier (`<= 4 MiB/frame`).
    #[default]
    Desktop,
    /// Mobile and browser WebGPU tier (`<= 1.5 MiB/frame`).
    MobileWebGpu,
}

impl RenderBudgetTier {
    /// Strict per-frame upload budget limit in bytes.
    #[must_use]
    pub const fn max_upload_bytes_per_frame(self) -> u64 {
        match self {
            Self::Desktop => DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME,
            Self::MobileWebGpu => MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME,
        }
    }
}

/// Summary produced when draining queued streaming uploads against a [`RenderBudgetTier`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamingBudgetCheck {
    /// Evaluated platform tier.
    pub tier: RenderBudgetTier,
    /// Configured hard byte cap per frame.
    pub limit_bytes: u64,
    /// Sum of requested tile upload bytes before scheduling.
    pub requested_bytes: u64,
    /// Bytes committed in the active frame (`<= limit_bytes`).
    pub uploaded_bytes: u64,
    /// Remaining allowance inside the active frame.
    pub remaining_bytes: u64,
    /// Valid requests deferred to subsequent frames.
    pub deferred_requests: usize,
    /// Oversized single requests rejected permanently.
    pub oversized_rejected: usize,
    /// `true` iff `uploaded_bytes <= limit_bytes` and conservation verified cleanly.
    pub conservation_ok: bool,
}

/// High-level screen state machine for the interactive 6-mode launcher shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LauncherState {
    /// Landing title screen prior to mode selection.
    Title,
    /// Main 6-mode interactive hub carousel/grid.
    ModeSelect,
    /// Active gameplay mode.
    ActiveMode {
        /// Running mode identifier.
        mode: LaunchModeId,
    },
    /// Pause overlay preserving the mode to resume into.
    Paused {
        /// Mode that was paused.
        return_to: LaunchModeId,
    },
    /// Active stage-play replay inside the 51-act Theater Archive.
    ArchiveReplay {
        /// Owning volume identifier.
        volume_id: String,
        /// Replayed stage-play act identifier.
        act_id: String,
    },
}

/// Configuration for a 4-6 player Commander pod session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPodConfig {
    /// Pod seat count (`4..=6`).
    pub seat_count: u8,
    /// Rule 0 agreed power bracket (`1..=5`).
    pub power_bracket: u8,
    /// Whether delayed spectator feeds are permitted.
    pub allow_spectators: bool,
    /// Delay applied to spectator feeds in turns.
    pub spectator_delay_turns: u8,
}

impl Default for CommanderPodConfig {
    fn default() -> Self {
        Self {
            seat_count: 4,
            power_bracket: 3,
            allow_spectators: true,
            spectator_delay_turns: 1,
        }
    }
}

impl CommanderPodConfig {
    /// Validate seat count (`4..=6`) and Rule 0 power bracket (`1..=5`).
    pub fn validate(&self) -> Result<(), ShellError> {
        if !(MIN_COMMANDER_POD_SEATS..=MAX_COMMANDER_POD_SEATS).contains(&self.seat_count) {
            return Err(ShellError::InvalidCommanderPodSeats {
                seats: self.seat_count,
                min: MIN_COMMANDER_POD_SEATS,
                max: MAX_COMMANDER_POD_SEATS,
            });
        }
        if !(1..=5).contains(&self.power_bracket) {
            return Err(ShellError::InvalidPodBracket {
                bracket: self.power_bracket,
            });
        }
        Ok(())
    }
}

/// Request to replay an act inside the 51-act Theater Archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterReplayRequest {
    /// Target volume identifier (e.g., `"book-01"`).
    pub volume_id: String,
    /// Target stage-play act identifier (e.g., `"book-01-act-05"`).
    pub act_id: String,
    /// Highest book ordinal unlocked by the player for Spoiler Firewall enforcement (`1..=5`).
    pub max_unlocked_book: u32,
    /// Requested audio licensing profile.
    pub audio_mode: AudioDistributionMode,
}

/// Deterministic launch receipt returned for each of the 6 shell modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeLaunchResult {
    /// Receipt from `ef-hsr-story-campaign-complete`.
    StoryCampaign {
        /// Total volumes verified (`23`).
        volumes_total: usize,
        /// Total stage-play acts verified (`51`).
        acts_total: usize,
        /// Total unique planar cards linked (`416`).
        cards_total: usize,
        /// Whether the Spoiler Firewall audit passed.
        spoiler_audit_passed: bool,
        /// Whether Commercial voice licensing cleared cleanly via fallback.
        commercial_gate_passed: bool,
        /// Wiki-cloned voice references rerouted to canonical narrator under Commercial.
        commercial_fallback_substitutions: usize,
        /// Deterministic campaign digest.
        campaign_digest: u64,
    },
    /// Receipt from `ef-arena-playable-slice`.
    ArenaMatch {
        /// Deterministic playable session digest.
        session_digest: u64,
        /// Number of WCAG color-vision profiles passing contrast/glyph checks.
        wcag_profiles_passed: usize,
        /// Total swarm tokens represented in the clarity bridge.
        tokens_represented: u32,
        /// Whether the ECS schedule audit confirmed zero conflicts.
        schedule_conflict_free: bool,
        /// Consolidated slice report digest.
        report_digest: u64,
    },
    /// Receipt from 4-6 player Commander pod setup.
    CommanderPod {
        /// Validated pod configuration.
        pod_config: CommanderPodConfig,
        /// Deterministic FNV-1a 64-bit pod configuration digest.
        pod_digest: u64,
    },
    /// Receipt from `ef-roguelike-run-engine`.
    RoguelikeEndgame {
        /// Run seed.
        seed: u64,
        /// Ascension tier played.
        ascension: u8,
        /// Whether the terminal boss was defeated.
        boss_defeated: bool,
        /// Final deck size after drafts/upgrades/removals.
        final_deck_size: usize,
        /// Deterministic challenge score.
        score: u64,
        /// Deterministic replay digest.
        replay_digest: u64,
    },
    /// Receipt from `ef-pvpve-betrayal-engine`.
    PvpveBetrayal {
        /// Simulation seed.
        seed: u64,
        /// Total raid seats (`4`).
        player_count: usize,
        /// Economy conservation check result.
        economy_conserved: bool,
        /// Terminal raid phase label.
        final_phase_label: String,
    },
    /// Receipt from the 51-act Theater Archive replay.
    TheaterArchive {
        /// Replayed volume ID.
        volume_id: String,
        /// Replayed act ID.
        act_id: String,
        /// Total acts verified in the archive catalog (`51`).
        total_acts_available: usize,
        /// Whether Spoiler Firewall and alias checks passed.
        spoiler_safe: bool,
        /// Active audio distribution mode.
        audio_mode: AudioDistributionMode,
        /// Verified skip blocking latency (`0 ms`).
        skip_latency_ms: u64,
        /// Whether the unbacked-clone commercial block probe failed closed.
        unbacked_clone_blocked_fail_closed: bool,
        /// Narrator fallback substitutions verified under Commercial mode.
        commercial_fallback_count: usize,
    },
}

/// Interactive cross-platform 6-mode launcher shell controller.
#[derive(Debug, Clone)]
pub struct PlayableShell {
    /// Current screen state.
    pub state: LauncherState,
    /// Focused launcher mode index (`0..6`).
    pub focused_index: usize,
    /// Active player save profile (`SaveProfileV1`).
    pub profile: SaveProfileV1,
    /// Two-slot atomic save store backing `profile`.
    pub save_store: SaveSlotStore,
    /// Linked `ef-meta-progression` profile (ladder, Ascension, cosmetics, wildcards).
    pub meta_profile: MetaProfile,
    /// Unified cross-platform input router.
    pub input_router: InputRouter,
    /// Active streaming budget tier (`Desktop` or `MobileWebGpu`).
    pub budget_tier: RenderBudgetTier,
    /// Whether flat tactical clarity view is active.
    pub flat_tactical_clarity: bool,
    /// History of modes launched during this session.
    pub launched_history: Vec<LaunchModeId>,
    /// Most recent streaming budget check, if executed.
    pub last_budget_check: Option<StreamingBudgetCheck>,
}

impl PlayableShell {
    /// Construct a new playable shell initialized at [`LauncherState::Title`].
    pub fn new(
        player_id: impl Into<String>,
        budget_tier: RenderBudgetTier,
    ) -> Result<Self, ShellError> {
        let player_id_str = player_id.into();
        let profile = SaveProfileV1::new_default(player_id_str.clone())?;
        let meta_profile = MetaProfile::with_starting_shards(player_id_str, 500);
        Ok(Self {
            state: LauncherState::Title,
            focused_index: 0,
            profile,
            save_store: SaveSlotStore::new(),
            meta_profile,
            input_router: InputRouter::default(),
            budget_tier,
            flat_tactical_clarity: false,
            launched_history: Vec::new(),
            last_budget_check: None,
        })
    }

    /// Currently focused mode in the 6-mode launcher grid.
    #[must_use]
    pub const fn focused_mode(&self) -> LaunchModeId {
        match LaunchModeId::from_index(self.focused_index) {
            Some(mode) => mode,
            None => LaunchModeId::StoryCampaign,
        }
    }

    /// Encode the active `meta_profile` into `profile.meta_save_envelope` and commit atomically.
    pub fn sync_meta_save_into_profile(&mut self) -> Result<u64, ShellError> {
        let envelope = encode_meta_save(&self.meta_profile)?;
        self.profile.meta_save_envelope = Some(envelope);
        self.save_store.save_atomic(&mut self.profile)
    }

    /// Evaluate queued tile upload byte sizes against the active [`RenderBudgetTier`].
    pub fn check_streaming_budget(
        &mut self,
        tile_byte_sizes: &[u64],
    ) -> Result<StreamingBudgetCheck, ShellError> {
        let limit_bytes = self.budget_tier.max_upload_bytes_per_frame();
        let mut budget = FrameUploadBudget::new(limit_bytes)
            .map_err(|err| ShellError::StreamingBudget(err.to_string()))?;
        let mut queue = UploadPriorityQueue::new();
        let mut requested_bytes = 0_u64;

        for (idx, &size) in tile_byte_sizes.iter().enumerate() {
            requested_bytes = requested_bytes.saturating_add(size);
            let tile_x = u16::try_from(idx % usize::from(u16::MAX)).unwrap_or(0);
            let urgency =
                u16::try_from(10_000_usize.saturating_sub(idx.saturating_mul(10))).unwrap_or(1);
            let coverage =
                8_000_u32.saturating_sub(u32::try_from(idx.saturating_mul(50)).unwrap_or(0));
            let _seq = queue
                .push(PageKey::new(1, 0, tile_x, 0), size, coverage, urgency, 0)
                .map_err(|err| ShellError::StreamingBudget(err.to_string()))?;
        }

        let drain = queue.drain_within_budget(&mut budget);
        budget
            .check_conservation()
            .map_err(|err| ShellError::StreamingBudget(err.to_string()))?;

        let check = StreamingBudgetCheck {
            tier: self.budget_tier,
            limit_bytes,
            requested_bytes,
            uploaded_bytes: drain.scheduled_bytes,
            remaining_bytes: budget.remaining_bytes(),
            deferred_requests: drain.deferred_count,
            oversized_rejected: drain.oversized_rejected.len(),
            conservation_ok: drain.scheduled_bytes <= limit_bytes
                && drain.scheduled_bytes + budget.remaining_bytes() == limit_bytes,
        };
        self.last_budget_check = Some(check.clone());
        Ok(check)
    }

    /// Apply a canonical [`ShellCommand`] to the launcher FSM, optionally returning a launch receipt.
    pub fn apply_command(
        &mut self,
        cmd: ShellCommand,
    ) -> Result<Option<ModeLaunchResult>, ShellError> {
        match cmd {
            ShellCommand::SkipInstant { latency_ms } => {
                if latency_ms != 0 {
                    return Err(ShellError::SkipLatencyViolation { latency_ms });
                }
                self.input_router.cutscene_active = false;
                self.input_router.last_skip_latency_ms = Some(0);
                self.profile.tutorial.instant_skip_verified = true;
                Ok(None)
            }
            ShellCommand::ToggleClarity => {
                self.flat_tactical_clarity = !self.flat_tactical_clarity;
                Ok(None)
            }
            ShellCommand::CycleColorVision => {
                self.profile.color_vision = self.profile.color_vision.cycle_next();
                Ok(None)
            }
            ShellCommand::Navigate(dir) => {
                let len = LaunchModeId::ALL.len();
                let cur = self.focused_index % len;
                self.focused_index = match dir {
                    NavDirection::Left | NavDirection::Up => (cur + len - 1) % len,
                    NavDirection::Right | NavDirection::Down => (cur + 1) % len,
                };
                Ok(None)
            }
            ShellCommand::OpenPause => {
                self.state = match &self.state {
                    LauncherState::ActiveMode { mode } => {
                        LauncherState::Paused { return_to: *mode }
                    }
                    LauncherState::Paused { return_to } => {
                        LauncherState::ActiveMode { mode: *return_to }
                    }
                    _ => LauncherState::Paused {
                        return_to: self.focused_mode(),
                    },
                };
                Ok(None)
            }
            ShellCommand::Back => {
                self.state = match self.state {
                    LauncherState::Title | LauncherState::ModeSelect => LauncherState::Title,
                    LauncherState::ActiveMode { .. }
                    | LauncherState::Paused { .. }
                    | LauncherState::ArchiveReplay { .. } => LauncherState::ModeSelect,
                };
                Ok(None)
            }
            ShellCommand::Confirm => match self.state {
                LauncherState::Title => {
                    self.state = LauncherState::ModeSelect;
                    Ok(None)
                }
                LauncherState::Paused { return_to } => {
                    self.state = LauncherState::ActiveMode { mode: return_to };
                    Ok(None)
                }
                LauncherState::ModeSelect => {
                    self.launch_default_for_mode(self.focused_mode()).map(Some)
                }
                LauncherState::ActiveMode { .. } | LauncherState::ArchiveReplay { .. } => Ok(None),
            },
            ShellCommand::LaunchMode(mode) => {
                self.focused_index = mode.index();
                self.launch_default_for_mode(mode).map(Some)
            }
        }
    }

    /// Launch a mode with canonical default parameters.
    pub fn launch_default_for_mode(
        &mut self,
        mode: LaunchModeId,
    ) -> Result<ModeLaunchResult, ShellError> {
        match mode {
            LaunchModeId::StoryCampaign => self.launch_story_campaign(),
            LaunchModeId::ArenaMatch => self.launch_arena_match(),
            LaunchModeId::CommanderPod => self.launch_commander_pod(CommanderPodConfig::default()),
            LaunchModeId::RoguelikeEndgame => self.launch_roguelike_endgame(2026_1226),
            LaunchModeId::PvpveBetrayal => self.launch_pvpve_betrayal(0x00A3_5001),
            LaunchModeId::TheaterArchive => self.launch_theater_archive(TheaterReplayRequest {
                volume_id: "book-01".to_owned(),
                act_id: "book-01-act-05".to_owned(),
                max_unlocked_book: 1,
                audio_mode: self.profile.audio_prefs.distribution_mode,
            }),
        }
    }

    fn record_launch(&mut self, mode: LaunchModeId) {
        if self.launched_history.len() >= MAX_LAUNCH_HISTORY {
            let _ = self.launched_history.remove(0);
        }
        self.launched_history.push(mode);
    }

    /// Launch Mode 1: Complete Book 1-5B (`v1.0`-`v4.8`) HSR Story Campaign.
    pub fn launch_story_campaign(&mut self) -> Result<ModeLaunchResult, ShellError> {
        let report = run_story_campaign_complete_showcase();
        self.state = LauncherState::ActiveMode {
            mode: LaunchModeId::StoryCampaign,
        };
        self.record_launch(LaunchModeId::StoryCampaign);
        Ok(ModeLaunchResult::StoryCampaign {
            volumes_total: report.main_book_count + report.novella_count,
            acts_total: report.total_act_count,
            cards_total: report.total_card_count,
            spoiler_audit_passed: report.spoiler_firewall_audit.passed,
            commercial_gate_passed: report.commercial_gate_passed,
            commercial_fallback_substitutions: report.commercial_fallback_substitutions,
            campaign_digest: report.campaign_digest,
        })
    }

    /// Launch Mode 2: Live Headless Playable Arena Slice.
    pub fn launch_arena_match(&mut self) -> Result<ModeLaunchResult, ShellError> {
        let report = run_playable_arena_slice_showcase()
            .map_err(|err| ShellError::ArenaLaunch(err.to_string()))?;
        self.state = LauncherState::ActiveMode {
            mode: LaunchModeId::ArenaMatch,
        };
        self.record_launch(LaunchModeId::ArenaMatch);
        Ok(ModeLaunchResult::ArenaMatch {
            session_digest: report.session.session_digest,
            wcag_profiles_passed: report
                .swarm_clarity
                .wcag_profiles
                .iter()
                .filter(|p| p.contrast_passed && p.unique_shape_glyphs && p.budget_ok)
                .count(),
            tokens_represented: report.swarm_clarity.seeded_tokens,
            schedule_conflict_free: report.schedule_audit.all_schedules_conflict_free,
            report_digest: report.report_digest,
        })
    }

    /// Launch Mode 3: 4-6 Player Commander Pod setup with deterministic Rule 0 digest.
    pub fn launch_commander_pod(
        &mut self,
        pod_config: CommanderPodConfig,
    ) -> Result<ModeLaunchResult, ShellError> {
        pod_config.validate()?;
        let mut digest = FNV1A_64_OFFSET_BASIS;
        digest = ef_core::digest::fnv1a_64_update(digest, &[pod_config.seat_count]);
        digest = ef_core::digest::fnv1a_64_update(digest, &[pod_config.power_bracket]);
        digest = ef_core::digest::fnv1a_64_update(digest, &[u8::from(pod_config.allow_spectators)]);
        digest = ef_core::digest::fnv1a_64_update(digest, &[pod_config.spectator_delay_turns]);
        digest = ef_core::digest::fnv1a_64_update(digest, self.profile.player_id.as_bytes());

        self.state = LauncherState::ActiveMode {
            mode: LaunchModeId::CommanderPod,
        };
        self.record_launch(LaunchModeId::CommanderPod);
        Ok(ModeLaunchResult::CommanderPod {
            pod_config,
            pod_digest: digest,
        })
    }

    /// Launch Mode 4: Divergent Universe Roguelike Endgame at the profile's unlocked Ascension tier.
    pub fn launch_roguelike_endgame(&mut self, seed: u64) -> Result<ModeLaunchResult, ShellError> {
        let ascension = self.meta_profile.max_ascension;
        let report = simulate_roguelike_run_with_ascension(seed, ascension);
        self.state = LauncherState::ActiveMode {
            mode: LaunchModeId::RoguelikeEndgame,
        };
        self.record_launch(LaunchModeId::RoguelikeEndgame);
        Ok(ModeLaunchResult::RoguelikeEndgame {
            seed: report.seed,
            ascension: report.ascension,
            boss_defeated: report.boss_defeated,
            final_deck_size: report.final_deck_size,
            score: report.score,
            replay_digest: report.replay_digest,
        })
    }

    /// Launch Mode 5: 4-Player Co-Op + Trashy Raccoon Betrayal PvPvE raid.
    pub fn launch_pvpve_betrayal(&mut self, seed: u64) -> Result<ModeLaunchResult, ShellError> {
        let report = simulate_pvpve_raccoon_betrayal(seed);
        self.state = LauncherState::ActiveMode {
            mode: LaunchModeId::PvpveBetrayal,
        };
        self.record_launch(LaunchModeId::PvpveBetrayal);
        Ok(ModeLaunchResult::PvpveBetrayal {
            seed: report.seed,
            player_count: report.player_count,
            economy_conserved: report.economy_conserved,
            final_phase_label: format!("{:?}", report.final_phase),
        })
    }

    /// Launch Mode 6: 51-Act Theater Archive replay enforcing Spoiler Firewall and Commercial fallback.
    pub fn launch_theater_archive(
        &mut self,
        req: TheaterReplayRequest,
    ) -> Result<ModeLaunchResult, ShellError> {
        let catalog =
            build_campaign_catalog().map_err(|err| ShellError::TheaterArchive(err.to_string()))?;
        let volume = catalog.find_volume(&req.volume_id).ok_or_else(|| {
            ShellError::TheaterArchive(format!("unknown volume `{}`", req.volume_id))
        })?;

        if volume.book_ordinal > req.max_unlocked_book {
            return Err(ShellError::SpoilerFirewallBlocked {
                volume_id: req.volume_id,
                required_book: volume.book_ordinal,
                unlocked_book: req.max_unlocked_book,
            });
        }
        check_volume_metadata_spoiler_safe(volume, &[])
            .map_err(|err| ShellError::TheaterArchive(err.to_string()))?;

        if !volume.acts.iter().any(|act| act.act_id == req.act_id) {
            return Err(ShellError::TheaterArchive(format!(
                "act `{}` does not belong to volume `{}`",
                req.act_id, req.volume_id
            )));
        }

        let showcase = run_story_campaign_complete_showcase();
        let unbacked_clone_blocked_fail_closed =
            report_is_fail_closed_blocked(&probe_unbacked_commercial_block());
        let commercial_fallback_count = match req.audio_mode {
            AudioDistributionMode::Commercial => {
                if !showcase.commercial_gate_passed || !unbacked_clone_blocked_fail_closed {
                    return Err(ShellError::CommercialVoiceGateFailed(
                        "commercial narrator fallback verification failed".to_owned(),
                    ));
                }
                showcase.commercial_fallback_substitutions
            }
            AudioDistributionMode::NonCommercial => 0,
        };

        self.state = LauncherState::ArchiveReplay {
            volume_id: req.volume_id.clone(),
            act_id: req.act_id.clone(),
        };
        self.record_launch(LaunchModeId::TheaterArchive);
        Ok(ModeLaunchResult::TheaterArchive {
            volume_id: req.volume_id,
            act_id: req.act_id,
            total_acts_available: catalog.total_act_count,
            spoiler_safe: true,
            audio_mode: req.audio_mode,
            skip_latency_ms: 0,
            unbacked_clone_blocked_fail_closed,
            commercial_fallback_count,
        })
    }
}
