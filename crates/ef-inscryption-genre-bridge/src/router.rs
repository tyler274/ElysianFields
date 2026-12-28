//! Inscryption-style seamless genre transition state machine bridging Tabletop Duel,
//! Stage3D Acted Play, Roguelike StS Map, PvPvE Betrayal Lobby, Tutorial Coach, and the
//! dormant isolated Clinic Minigame entrypoint.

use std::collections::BTreeSet;
use std::fmt;

use ef_interactive_duel::{
    InteractiveSession, InteractiveSessionReport, PlayMode, default_script_for_mode,
    run_scripted_session_with_seed,
};
use ef_playable_shell::{
    AudioDistributionMode, LaunchModeId, ModeLaunchResult, PlayableShell, RenderBudgetTier,
    ShellCommand, TheaterReplayRequest,
};
use ef_pvpve_betrayal_engine::{RaidPhase, simulate_pvpve_raccoon_betrayal};
use ef_roguelike_run_engine::{
    DEFAULT_SIMULATION_LAYERS, generate_run_map, simulate_roguelike_run_with_ascension,
};
use ef_stage3d_theater_player::{
    DistributionProfile, PlaybackSpeedMode, run_stage3d_theater_showcase,
};
use serde::{Deserialize, Serialize};

use crate::error::GenreBridgeError;

/// Canonical FNV-1a 64-bit offset basis.
pub const FNV1A_64_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Canonical FNV-1a 64-bit prime.
pub const FNV1A_64_PRIME: u64 = ef_core::digest::FNV1A_PRIME_64;

/// Default deterministic seed used across showcase and fallback bridge sessions.
pub const DEFAULT_BRIDGE_SEED: u64 = 2026_1226;

/// All six genre nodes coordinated by [`GenreRouter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreNode {
    /// Tabletop MTG/HSR Commander & story duel arena (`ef-interactive-duel`).
    TabletopMtgDuel,
    /// Full-cast 3D acted stage play theater (`ef-stage3d-theater-player`).
    Stage3dActedPlay,
    /// Branching Slay-the-Spire style Divergent Universe map (`ef-roguelike-run-engine`).
    RoguelikeStsMap,
    /// 2-4p Co-Op & Trashy Raccoon 1v3 betrayal raid lobby (`ef-pvpve-betrayal-engine`).
    PvPvEBetrayalLobby,
    /// Guided Herta Space Station onboarding coach (`ef-interactive-duel` + `ef-playable-shell`).
    TutorialCoach,
    /// Dormant, unmounted Sealed Archive Terminal slot; zero runtime clinical links.
    ClinicMinigame,
}

impl GenreNode {
    /// All six genre nodes in canonical order.
    pub const ALL: [Self; 6] = [
        Self::TabletopMtgDuel,
        Self::Stage3dActedPlay,
        Self::RoguelikeStsMap,
        Self::PvPvEBetrayalLobby,
        Self::TutorialCoach,
        Self::ClinicMinigame,
    ];

    /// Live (non-dormant) genre nodes permitted in normal gameplay.
    pub const LIVE: [Self; 5] = [
        Self::TabletopMtgDuel,
        Self::Stage3dActedPlay,
        Self::RoguelikeStsMap,
        Self::PvPvEBetrayalLobby,
        Self::TutorialCoach,
    ];

    /// Stable machine-readable slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::TabletopMtgDuel => "tabletop_mtg_duel",
            Self::Stage3dActedPlay => "stage3d_acted_play",
            Self::RoguelikeStsMap => "roguelike_sts_map",
            Self::PvPvEBetrayalLobby => "pvpve_betrayal_lobby",
            Self::TutorialCoach => "tutorial_coach",
            Self::ClinicMinigame => "clinic_minigame",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TabletopMtgDuel => "Tabletop MTG Duel",
            Self::Stage3dActedPlay => "Stage3D Acted Play",
            Self::RoguelikeStsMap => "Roguelike StS Map",
            Self::PvPvEBetrayalLobby => "PvPvE Betrayal Lobby",
            Self::TutorialCoach => "Tutorial Coach",
            Self::ClinicMinigame => "Clinic Minigame (Dormant)",
        }
    }

    /// Returns `true` only for the isolated dormant `ClinicMinigame` entrypoint.
    #[must_use]
    pub const fn is_dormant(self) -> bool {
        matches!(self, Self::ClinicMinigame)
    }

    /// Maps this node to its corresponding `ef-playable-shell` [`LaunchModeId`].
    #[must_use]
    pub const fn launch_mode_id(self) -> Option<LaunchModeId> {
        match self {
            Self::TabletopMtgDuel => Some(LaunchModeId::CommanderPod),
            Self::Stage3dActedPlay => Some(LaunchModeId::TheaterArchive),
            Self::RoguelikeStsMap => Some(LaunchModeId::RoguelikeEndgame),
            Self::PvPvEBetrayalLobby => Some(LaunchModeId::PvpveBetrayal),
            Self::TutorialCoach => Some(LaunchModeId::StoryCampaign),
            Self::ClinicMinigame => None,
        }
    }

    /// Maps this node to its corresponding `ef-interactive-duel` [`PlayMode`].
    #[must_use]
    pub const fn play_mode(self) -> Option<PlayMode> {
        match self {
            Self::TabletopMtgDuel => Some(PlayMode::Commander),
            Self::Stage3dActedPlay => Some(PlayMode::Stage3d),
            Self::RoguelikeStsMap => Some(PlayMode::Roguelike),
            Self::PvPvEBetrayalLobby => Some(PlayMode::PvPvE),
            Self::TutorialCoach => Some(PlayMode::Tutorial),
            Self::ClinicMinigame => None,
        }
    }
}

impl fmt::Display for GenreNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// Static status descriptor for the dormant Sealed Archive Terminal cartridge slot.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DormantCartridgeStatus {
    /// No external cartridge mounted; zero clinical crate links or data access.
    #[default]
    Unmounted,
}

/// Serializable entry describing one directed edge in the 6x6 transition legality matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionRule {
    /// Origin genre node.
    pub from: GenreNode,
    /// Candidate destination genre node.
    pub to: GenreNode,
    /// Whether the transition is legal in normal runtime execution.
    pub allowed: bool,
    /// Canonical choreography latency in milliseconds when instant-skip is disabled.
    pub base_latency_ms: u64,
    /// Whether the target is isolated behind the dormant cartridge gate.
    pub dormant_blocked: bool,
}

/// Returns whether a direct transition `from -> to` is permitted by the legality matrix.
#[must_use]
pub const fn is_transition_legal(from: GenreNode, to: GenreNode) -> bool {
    if from.is_dormant() || to.is_dormant() {
        return false;
    }
    matches!(
        (from, to),
        (GenreNode::TabletopMtgDuel, GenreNode::Stage3dActedPlay)
            | (GenreNode::TabletopMtgDuel, GenreNode::RoguelikeStsMap)
            | (GenreNode::TabletopMtgDuel, GenreNode::PvPvEBetrayalLobby)
            | (GenreNode::TabletopMtgDuel, GenreNode::TutorialCoach)
            | (GenreNode::Stage3dActedPlay, GenreNode::TabletopMtgDuel)
            | (GenreNode::Stage3dActedPlay, GenreNode::RoguelikeStsMap)
            | (GenreNode::Stage3dActedPlay, GenreNode::PvPvEBetrayalLobby)
            | (GenreNode::Stage3dActedPlay, GenreNode::TutorialCoach)
            | (GenreNode::RoguelikeStsMap, GenreNode::TabletopMtgDuel)
            | (GenreNode::RoguelikeStsMap, GenreNode::Stage3dActedPlay)
            | (GenreNode::RoguelikeStsMap, GenreNode::PvPvEBetrayalLobby)
            | (GenreNode::PvPvEBetrayalLobby, GenreNode::TabletopMtgDuel)
            | (GenreNode::PvPvEBetrayalLobby, GenreNode::Stage3dActedPlay)
            | (GenreNode::PvPvEBetrayalLobby, GenreNode::RoguelikeStsMap)
            | (GenreNode::TutorialCoach, GenreNode::TabletopMtgDuel)
            | (GenreNode::TutorialCoach, GenreNode::Stage3dActedPlay)
    )
}

/// Returns all legal destination nodes directly reachable from `from`.
#[must_use]
pub const fn legal_targets_from(from: GenreNode) -> &'static [GenreNode] {
    match from {
        GenreNode::TabletopMtgDuel => &[
            GenreNode::Stage3dActedPlay,
            GenreNode::RoguelikeStsMap,
            GenreNode::PvPvEBetrayalLobby,
            GenreNode::TutorialCoach,
        ],
        GenreNode::Stage3dActedPlay => &[
            GenreNode::TabletopMtgDuel,
            GenreNode::RoguelikeStsMap,
            GenreNode::PvPvEBetrayalLobby,
            GenreNode::TutorialCoach,
        ],
        GenreNode::RoguelikeStsMap => &[
            GenreNode::TabletopMtgDuel,
            GenreNode::Stage3dActedPlay,
            GenreNode::PvPvEBetrayalLobby,
        ],
        GenreNode::PvPvEBetrayalLobby => &[
            GenreNode::TabletopMtgDuel,
            GenreNode::Stage3dActedPlay,
            GenreNode::RoguelikeStsMap,
        ],
        GenreNode::TutorialCoach => &[GenreNode::TabletopMtgDuel, GenreNode::Stage3dActedPlay],
        GenreNode::ClinicMinigame => &[],
    }
}

/// Canonical transition choreography duration in milliseconds when 0 ms instant-skip is off.
#[must_use]
pub const fn base_transition_latency_ms(from: GenreNode, to: GenreNode) -> u64 {
    if !is_transition_legal(from, to) {
        return 0;
    }
    match (from, to) {
        (GenreNode::TabletopMtgDuel, GenreNode::Stage3dActedPlay)
        | (GenreNode::Stage3dActedPlay, GenreNode::TabletopMtgDuel) => 280,
        (GenreNode::TabletopMtgDuel, GenreNode::RoguelikeStsMap)
        | (GenreNode::RoguelikeStsMap, GenreNode::TabletopMtgDuel) => 340,
        (GenreNode::TabletopMtgDuel, GenreNode::PvPvEBetrayalLobby)
        | (GenreNode::PvPvEBetrayalLobby, GenreNode::TabletopMtgDuel) => 380,
        (GenreNode::Stage3dActedPlay, GenreNode::RoguelikeStsMap)
        | (GenreNode::Stage3dActedPlay, GenreNode::PvPvEBetrayalLobby) => 400,
        (GenreNode::RoguelikeStsMap, GenreNode::PvPvEBetrayalLobby)
        | (GenreNode::PvPvEBetrayalLobby, GenreNode::RoguelikeStsMap) => 360,
        _ => 250,
    }
}

/// Returns the complete 6x6 transition legality matrix (36 directed entries).
#[must_use]
pub fn transition_matrix() -> Vec<TransitionRule> {
    let mut rules = Vec::with_capacity(GenreNode::ALL.len() * GenreNode::ALL.len());
    for from in GenreNode::ALL {
        for to in GenreNode::ALL {
            rules.push(TransitionRule {
                from,
                to,
                allowed: is_transition_legal(from, to),
                base_latency_ms: base_transition_latency_ms(from, to),
                dormant_blocked: from.is_dormant() || to.is_dormant(),
            });
        }
    }
    rules
}

/// Cross-genre persistent state carried intact across every genre transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunContext {
    /// Player identifier matching `ef-playable-shell`'s profile ID.
    pub player_id: String,
    /// Deterministic root seed shared across duel, roguelike, PvPvE, and theater hooks.
    pub seed: u64,
    /// Highest story book ordinal unlocked under the Spoiler Firewall (`>= 1`).
    pub max_unlocked_book: u32,
    /// Active campaign or Commander deck identifier preserved across modes.
    pub active_deck_id: String,
    /// Active distribution profile for audio/voice checks.
    pub audio_mode: AudioDistributionMode,
    /// When `true`, all transitions execute with strict `0 ms` instant-skip latency.
    pub skip_transitions_instant: bool,
    /// Accumulated transition choreography latency in milliseconds.
    pub total_transition_latency_ms: u64,
    /// Completed transitions recorded on this run context.
    pub transition_count: u64,
    /// Campaign volume indices marked cleared (`0..23`).
    pub cleared_volumes: BTreeSet<u8>,
    /// Tutorial lesson identifiers completed.
    pub completed_lessons: BTreeSet<String>,
    /// Active roguelike Ascension tier (`0..=8`).
    pub roguelike_ascension: u8,
    /// Shards carried forward from roguelike expeditions.
    pub roguelike_shards: u32,
    /// Count of roguelike nodes cleared in the active run context.
    pub roguelike_nodes_cleared: usize,
    /// Whether a roguelike apex boss has been cleared during this run context.
    pub roguelike_boss_cleared: bool,
    /// Most recent PvPvE raid phase observed.
    pub last_pvpve_phase: Option<RaidPhase>,
    /// Most recent Stage3D act replayed.
    pub last_stage3d_act_id: Option<String>,
    /// Active Curio anomaly tags grafted onto the campaign deck.
    pub curio_tags: BTreeSet<String>,
    /// Latest verified `SaveProfileV1` FNV-1a 64-bit checksum.
    pub save_checksum_fnv1a64: u64,
    /// Dormant Sealed Archive Terminal cartridge status (always `Unmounted`).
    pub dormant_clinic_status: DormantCartridgeStatus,
}

impl RunContext {
    /// Creates a new validated [`RunContext`] with instant-skip disabled by default.
    pub fn new(player_id: impl Into<String>, seed: u64) -> Result<Self, GenreBridgeError> {
        let player_id = player_id.into();
        if player_id
            .chars()
            .any(ef_core::spoiler_norm::is_control_or_invisible_char)
            || player_id.trim().is_empty()
        {
            return Err(GenreBridgeError::InvalidContextField {
                field: "player_id",
                reason: "player_id must not be empty or contain control/invisible characters"
                    .to_owned(),
            });
        }
        Ok(Self {
            player_id,
            seed,
            max_unlocked_book: 1,
            active_deck_id: "astral-express-starter".to_owned(),
            audio_mode: AudioDistributionMode::Commercial,
            skip_transitions_instant: false,
            total_transition_latency_ms: 0,
            transition_count: 0,
            cleared_volumes: BTreeSet::new(),
            completed_lessons: BTreeSet::new(),
            roguelike_ascension: 0,
            roguelike_shards: 100,
            roguelike_nodes_cleared: 0,
            roguelike_boss_cleared: false,
            last_pvpve_phase: None,
            last_stage3d_act_id: None,
            curio_tags: BTreeSet::new(),
            save_checksum_fnv1a64: 0,
            dormant_clinic_status: DormantCartridgeStatus::Unmounted,
        })
    }

    /// Computes a deterministic 64-bit FNV-1a digest over every field of this context.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut h = ef_core::digest::Fnv1a64Hasher::new();
        h.write_str(&self.player_id);
        h.write_u64(self.seed);
        h.write_u32(self.max_unlocked_book);
        h.write_str(&self.active_deck_id);
        h.write_u8(u8::from(matches!(
            self.audio_mode,
            AudioDistributionMode::Commercial
        )));
        h.write_u8(u8::from(self.skip_transitions_instant));
        h.write_u64(self.total_transition_latency_ms);
        h.write_u64(self.transition_count);
        h.write_u64(self.cleared_volumes.len() as u64);
        for &v in &self.cleared_volumes {
            h.write_u8(v);
        }
        h.write_u64(self.completed_lessons.len() as u64);
        for lesson in &self.completed_lessons {
            h.write_str(lesson);
        }
        h.write_u8(self.roguelike_ascension);
        h.write_u32(self.roguelike_shards);
        h.write_u64(self.roguelike_nodes_cleared as u64);
        h.write_u8(u8::from(self.roguelike_boss_cleared));
        match self.last_pvpve_phase {
            Some(phase) => {
                h.write_u8(1);
                h.write_str(&format!("{phase:?}"));
            }
            None => h.write_u8(0),
        }
        match &self.last_stage3d_act_id {
            Some(act_id) => {
                h.write_u8(1);
                h.write_str(act_id);
            }
            None => h.write_u8(0),
        }
        h.write_u64(self.curio_tags.len() as u64);
        for tag in &self.curio_tags {
            h.write_str(tag);
        }
        h.write_u64(self.save_checksum_fnv1a64);
        h.write_u8(u8::from(matches!(
            self.dormant_clinic_status,
            DormantCartridgeStatus::Unmounted
        )));
        h.finish()
    }
}

/// Immutable atomic snapshot captured immediately before every genre transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenreSnapshot {
    /// Zero-based snapshot identifier inside [`GenreRouter::snapshots`].
    pub snapshot_id: u64,
    /// Active genre node at snapshot capture time.
    pub active_node: GenreNode,
    /// Full cloned cross-genre [`RunContext`].
    pub context: RunContext,
    /// Number of committed transition receipts at capture time.
    pub history_len: usize,
    /// FNV-1a 64-bit digest sealing `snapshot_id`, `active_node`, `context`, and `history_len`.
    pub digest: u64,
}

impl GenreSnapshot {
    /// Computes the canonical FNV-1a digest for the supplied snapshot contents.
    #[must_use]
    pub fn compute_digest(
        snapshot_id: u64,
        active_node: GenreNode,
        context: &RunContext,
        history_len: usize,
    ) -> u64 {
        let mut h = ef_core::digest::Fnv1a64Hasher::new();
        h.write_u64(snapshot_id);
        h.write_str(active_node.slug());
        h.write_u64(context.digest());
        h.write_u64(history_len as u64);
        h.finish()
    }

    /// Returns `true` iff this snapshot's stored digest matches its contents.
    #[must_use]
    pub fn verify_digest(&self) -> bool {
        self.digest
            == Self::compute_digest(
                self.snapshot_id,
                self.active_node,
                &self.context,
                self.history_len,
            )
    }
}

/// Receipt emitted for every committed genre transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenreTransitionReceipt {
    /// Origin genre node.
    pub from: GenreNode,
    /// Activated destination genre node.
    pub to: GenreNode,
    /// Effective transition duration in milliseconds (`0` when instant-skip is enabled).
    pub latency_ms: u64,
    /// Whether the `0 ms` instant-skip flag governed this transition.
    pub instant_skip_used: bool,
    /// `RunContext::digest()` immediately prior to transitioning.
    pub context_digest_before: u64,
    /// `RunContext::digest()` immediately after committing the transition.
    pub context_digest_after: u64,
    /// Snapshot ID saved prior to entering `to`.
    pub snapshot_id: u64,
    /// Audio/stage/shell cues emitted during transition.
    pub emitted_cues: Vec<String>,
}

/// Audit proving the dormant `ClinicMinigame` entrypoint remains completely isolated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DormantIsolationAudit {
    /// Always `DormantCartridgeStatus::Unmounted` in base builds.
    pub cartridge_status: DormantCartridgeStatus,
    /// Number of incoming edges allowed into `ClinicMinigame` (must be `0`).
    pub incoming_allowed_edges: usize,
    /// Number of outgoing edges allowed from `ClinicMinigame` (must be `0`).
    pub outgoing_allowed_edges: usize,
    /// Whether `ClinicMinigame` was rejected when probed from every live node.
    pub all_live_probes_blocked: bool,
    /// `true` iff isolation holds completely.
    pub isolated: bool,
}

/// Seamless Inscryption-style genre transition router uniting all five live game subsystems
/// and isolating the dormant `ClinicMinigame` slot.
#[derive(Debug, Clone)]
pub struct GenreRouter {
    active_node: GenreNode,
    context: RunContext,
    history: Vec<GenreTransitionReceipt>,
    snapshots: Vec<GenreSnapshot>,
    next_snapshot_id: u64,
    rollback_count: u64,
    last_error: Option<String>,
    shell: PlayableShell,
    active_session: Option<InteractiveSession>,
}

impl GenreRouter {
    /// Constructs a new [`GenreRouter`] positioned on `starting_node`.
    ///
    /// Rejects [`GenreNode::ClinicMinigame`] fail-closed with
    /// [`GenreBridgeError::DormantEntrypointBlocked`].
    pub fn new(
        player_id: impl Into<String>,
        seed: u64,
        starting_node: GenreNode,
    ) -> Result<Self, GenreBridgeError> {
        if starting_node.is_dormant() {
            return Err(GenreBridgeError::DormantEntrypointBlocked {
                from: starting_node,
                target: GenreNode::ClinicMinigame,
            });
        }
        let player_id = player_id.into();
        let mut context = RunContext::new(player_id.clone(), seed)?;
        let mut shell = PlayableShell::new(&player_id, RenderBudgetTier::Desktop)
            .map_err(|err| GenreBridgeError::Shell(err.to_string()))?;
        context.save_checksum_fnv1a64 = shell
            .save_store
            .save_atomic(&mut shell.profile)
            .map_err(|err| GenreBridgeError::Shell(err.to_string()))?;

        let active_session = match starting_node.play_mode() {
            Some(mode) => Some(
                InteractiveSession::new(mode, seed)
                    .map_err(|err| GenreBridgeError::InteractiveDuel(err.to_string()))?,
            ),
            None => None,
        };

        Ok(Self {
            active_node: starting_node,
            context,
            history: Vec::new(),
            snapshots: Vec::new(),
            next_snapshot_id: 1,
            rollback_count: 0,
            last_error: None,
            shell,
            active_session,
        })
    }

    /// Currently active genre node.
    #[must_use]
    pub const fn active_node(&self) -> GenreNode {
        self.active_node
    }

    /// Immutable reference to the cross-genre [`RunContext`].
    #[must_use]
    pub const fn context(&self) -> &RunContext {
        &self.context
    }

    /// Mutable reference to the cross-genre [`RunContext`].
    pub fn context_mut(&mut self) -> &mut RunContext {
        &mut self.context
    }

    /// Committed transition receipts in chronological order.
    #[must_use]
    pub fn history(&self) -> &[GenreTransitionReceipt] {
        &self.history
    }

    /// Atomic pre-transition snapshots retained for auditing and rollback.
    #[must_use]
    pub fn snapshots(&self) -> &[GenreSnapshot] {
        &self.snapshots
    }

    /// Total number of interrupted transitions rolled back cleanly.
    #[must_use]
    pub const fn rollback_count(&self) -> u64 {
        self.rollback_count
    }

    /// Most recent error message captured during a failed/rolled-back transition, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Active bridged `ef-interactive-duel` session for the current live node.
    #[must_use]
    pub const fn active_session(&self) -> Option<&InteractiveSession> {
        self.active_session.as_ref()
    }

    /// Enables or disables the strict `0 ms` instant-skip transition flag.
    pub fn set_skip_transitions(&mut self, instant: bool) {
        self.context.skip_transitions_instant = instant;
    }

    /// Captures a sealed [`GenreSnapshot`] of the current active node, context, and history length.
    #[must_use]
    pub fn capture_snapshot(&self) -> GenreSnapshot {
        let snapshot_id = self.next_snapshot_id;
        let history_len = self.history.len();
        let digest = GenreSnapshot::compute_digest(
            snapshot_id,
            self.active_node,
            &self.context,
            history_len,
        );
        GenreSnapshot {
            snapshot_id,
            active_node: self.active_node,
            context: self.context.clone(),
            history_len,
            digest,
        }
    }

    /// Restores `self` to a previously captured [`GenreSnapshot`], failing closed on digest mismatch.
    pub fn restore_snapshot(&mut self, snapshot: &GenreSnapshot) -> Result<(), GenreBridgeError> {
        let expected = GenreSnapshot::compute_digest(
            snapshot.snapshot_id,
            snapshot.active_node,
            &snapshot.context,
            snapshot.history_len,
        );
        if expected != snapshot.digest {
            return Err(GenreBridgeError::SnapshotDigestMismatch {
                expected,
                actual: snapshot.digest,
            });
        }
        if snapshot.active_node.is_dormant() {
            return Err(GenreBridgeError::DormantEntrypointBlocked {
                from: self.active_node,
                target: snapshot.active_node,
            });
        }
        let next_session = match snapshot.active_node.play_mode() {
            Some(mode) => Some(
                InteractiveSession::new(mode, snapshot.context.seed)
                    .map_err(|err| GenreBridgeError::InteractiveDuel(err.to_string()))?,
            ),
            None => None,
        };
        self.active_node = snapshot.active_node;
        self.context = snapshot.context.clone();
        self.history.truncate(snapshot.history_len);
        self.active_session = next_session;
        self.last_error = None;
        Ok(())
    }

    /// Transitions cleanly from the active node to `target`, preserving [`RunContext`],
    /// saving an atomic pre-transition snapshot, honoring the `0 ms` instant-skip flag,
    /// and rolling back automatically if any subsystem step fails.
    pub fn transition_to(
        &mut self,
        target: GenreNode,
    ) -> Result<GenreTransitionReceipt, GenreBridgeError> {
        self.transition_inner(target, None)
    }

    /// Exercises the exact atomic snapshot + rollback path by injecting an interruption
    /// at `fault_stage` before committing `target`.
    pub fn transition_with_fault(
        &mut self,
        target: GenreNode,
        fault_stage: &str,
    ) -> Result<GenreTransitionReceipt, GenreBridgeError> {
        self.transition_inner(target, Some(fault_stage))
    }

    fn transition_inner(
        &mut self,
        target: GenreNode,
        fault_stage: Option<&str>,
    ) -> Result<GenreTransitionReceipt, GenreBridgeError> {
        let from = self.active_node;

        // Fail closed on dormant entrypoint before modifying anything.
        if from.is_dormant() || target.is_dormant() {
            let err = GenreBridgeError::DormantEntrypointBlocked { from, target };
            self.last_error = Some(err.to_string());
            return Err(err);
        }

        // Enforce the canonical legality matrix.
        if !is_transition_legal(from, target) {
            let err = GenreBridgeError::IllegalTransition { from, to: target };
            self.last_error = Some(err.to_string());
            return Err(err);
        }

        let snapshot = self.capture_snapshot();
        let saved_shell = self.shell.clone();
        let saved_session = self.active_session.clone();
        let context_digest_before = self.context.digest();
        let instant_skip_used = self.context.skip_transitions_instant;
        let latency_ms = if instant_skip_used {
            if let Err(err) = self.shell.apply_command(ShellCommand::skip_instant()) {
                self.rollback_internal(&snapshot, saved_shell, saved_session);
                let wrapped = GenreBridgeError::Shell(scrub_ascii_diag(&err.to_string()));
                self.last_error = Some(wrapped.to_string());
                return Err(wrapped);
            }
            0
        } else {
            base_transition_latency_ms(from, target)
        };

        if instant_skip_used && latency_ms != 0 {
            self.rollback_internal(&snapshot, saved_shell, saved_session);
            let err = GenreBridgeError::SkipLatencyViolation { latency_ms };
            self.last_error = Some(err.to_string());
            return Err(err);
        }

        let result = self.activate_target_node(from, target, latency_ms, fault_stage);
        match result {
            Ok(mut emitted_cues) => {
                self.active_node = target;
                self.context.transition_count = self.context.transition_count.saturating_add(1);
                self.context.total_transition_latency_ms = self
                    .context
                    .total_transition_latency_ms
                    .saturating_add(latency_ms);
                self.next_snapshot_id = self.next_snapshot_id.saturating_add(1);

                // Persist updated checksum via ef-playable-shell.
                let checksum = match self.shell.save_store.save_atomic(&mut self.shell.profile) {
                    Ok(c) => c,
                    Err(err) => {
                        self.rollback_internal(&snapshot, saved_shell, saved_session);
                        let wrapped = GenreBridgeError::Shell(err.to_string());
                        self.last_error = Some(wrapped.to_string());
                        return Err(wrapped);
                    }
                };
                self.context.save_checksum_fnv1a64 = checksum;

                let context_digest_after = self.context.digest();
                if instant_skip_used {
                    emitted_cues.push("genre.transition.skip_0ms".to_owned());
                }
                let receipt = GenreTransitionReceipt {
                    from,
                    to: target,
                    latency_ms,
                    instant_skip_used,
                    context_digest_before,
                    context_digest_after,
                    snapshot_id: snapshot.snapshot_id,
                    emitted_cues,
                };
                self.snapshots.push(snapshot);
                self.history.push(receipt.clone());
                self.last_error = None;
                Ok(receipt)
            }
            Err(err) => {
                self.rollback_internal(&snapshot, saved_shell, saved_session);
                self.last_error = Some(scrub_ascii_diag(&err.to_string()));
                Err(err)
            }
        }
    }

    fn activate_target_node(
        &mut self,
        from: GenreNode,
        target: GenreNode,
        latency_ms: u64,
        fault_stage: Option<&str>,
    ) -> Result<Vec<String>, GenreBridgeError> {
        let mut cues = vec![
            format!("genre.exit.{}", from.slug()),
            format!("genre.enter.{}", target.slug()),
        ];

        // Mutate provisional context state before fault injection to prove full rollback.
        self.context.last_stage3d_act_id = match target {
            GenreNode::Stage3dActedPlay => {
                let theater = run_stage3d_theater_showcase();
                cues.push(format!("stage3d.act.{}", theater.act_id));
                let _speed = if self.context.skip_transitions_instant {
                    PlaybackSpeedMode::SkipInstant
                } else {
                    PlaybackSpeedMode::Normal1x
                };
                let _dist = match self.context.audio_mode {
                    AudioDistributionMode::Commercial => DistributionProfile::Commercial,
                    AudioDistributionMode::NonCommercial => DistributionProfile::NonCommercial,
                };
                Some(theater.act_id)
            }
            _ => self.context.last_stage3d_act_id.clone(),
        };

        if let Some(stage) = fault_stage {
            return Err(GenreBridgeError::TransitionInterrupted {
                from,
                to: target,
                stage: stage.to_owned(),
                rolled_back: true,
            });
        }

        // Launch corresponding ef-playable-shell mode receipt.
        let launch_mode =
            target
                .launch_mode_id()
                .ok_or(GenreBridgeError::DormantEntrypointBlocked {
                    from,
                    target: GenreNode::ClinicMinigame,
                })?;

        let launch_result = match target {
            GenreNode::Stage3dActedPlay => self
                .shell
                .launch_theater_archive(TheaterReplayRequest {
                    volume_id: "book-01".to_owned(),
                    act_id: "book-01-act-01".to_owned(),
                    max_unlocked_book: self.context.max_unlocked_book,
                    audio_mode: self.context.audio_mode,
                })
                .map_err(|err| GenreBridgeError::Stage3d(err.to_string()))?,
            _ => self
                .shell
                .launch_default_for_mode(launch_mode)
                .map_err(|err| GenreBridgeError::Shell(err.to_string()))?,
        };

        match launch_result {
            ModeLaunchResult::RoguelikeEndgame { boss_defeated, .. } => {
                let map = generate_run_map(
                    self.context.seed,
                    self.context.roguelike_ascension,
                    DEFAULT_SIMULATION_LAYERS,
                );
                let run = simulate_roguelike_run_with_ascension(
                    self.context.seed,
                    self.context.roguelike_ascension,
                );
                self.context.roguelike_boss_cleared = boss_defeated || run.boss_defeated;
                self.context.roguelike_nodes_cleared =
                    self.context.roguelike_nodes_cleared.max(run.nodes_cleared);
                self.context.roguelike_shards =
                    self.context.roguelike_shards.max(run.shards_remaining);
                cues.push(format!("roguelike.map_layers.{}", map.layers));
            }
            ModeLaunchResult::PvpveBetrayal { .. } => {
                let report = simulate_pvpve_raccoon_betrayal(self.context.seed);
                self.context.last_pvpve_phase = Some(report.final_phase);
                cues.push(format!("pvpve.phase.{:?}", report.final_phase));
            }
            ModeLaunchResult::TheaterArchive {
                total_acts_available,
                ..
            } => {
                cues.push(format!("theater.acts.{total_acts_available}"));
            }
            ModeLaunchResult::CommanderPod { pod_digest, .. } => {
                cues.push(format!("duel.pod_digest.{pod_digest:016x}"));
            }
            ModeLaunchResult::StoryCampaign { acts_total, .. } => {
                cues.push(format!("tutorial.story_acts.{acts_total}"));
            }
            ModeLaunchResult::ArenaMatch {
                wcag_profiles_passed,
                ..
            } => {
                cues.push(format!("arena.wcag.{wcag_profiles_passed}"));
            }
        }

        // Open synchronized ef-interactive-duel session for the target live mode.
        let play_mode = target
            .play_mode()
            .ok_or(GenreBridgeError::DormantEntrypointBlocked {
                from,
                target: GenreNode::ClinicMinigame,
            })?;
        let session = InteractiveSession::new(play_mode, self.context.seed)
            .map_err(|err| GenreBridgeError::InteractiveDuel(err.to_string()))?;
        self.active_session = Some(session);

        cues.push(format!("genre.latency_ms.{latency_ms}"));
        Ok(cues)
    }

    fn rollback_internal(
        &mut self,
        snapshot: &GenreSnapshot,
        saved_shell: PlayableShell,
        saved_session: Option<InteractiveSession>,
    ) {
        self.active_node = snapshot.active_node;
        self.context = snapshot.context.clone();
        self.history.truncate(snapshot.history_len);
        self.shell = saved_shell;
        self.active_session = saved_session;
        self.rollback_count = self.rollback_count.saturating_add(1);
    }

    /// Executes the default deterministic scripted playthrough for the active node via
    /// `ef-interactive-duel` and synchronizes unlocked progression into [`RunContext`].
    pub fn execute_active_mode_script(
        &mut self,
    ) -> Result<InteractiveSessionReport, GenreBridgeError> {
        let mode =
            self.active_node
                .play_mode()
                .ok_or(GenreBridgeError::DormantEntrypointBlocked {
                    from: self.active_node,
                    target: GenreNode::ClinicMinigame,
                })?;
        let script = default_script_for_mode(mode);
        let report = run_scripted_session_with_seed(mode, self.context.seed, &script)
            .map_err(|err| GenreBridgeError::InteractiveDuel(err.to_string()))?;
        if report.save_cleared_volumes > 0 {
            let _ = self.context.cleared_volumes.insert(0);
        }
        if report.save_completed_lessons > 0 {
            let _ = self
                .context
                .completed_lessons
                .insert("mana-and-casting".to_owned());
        }
        Ok(report)
    }

    /// Audits that the dormant `ClinicMinigame` entrypoint has zero incoming edges,
    /// zero outgoing edges, and fails closed from every live node.
    #[must_use]
    pub fn audit_dormant_clinic_isolation(&self) -> DormantIsolationAudit {
        let incoming_allowed_edges = GenreNode::ALL
            .iter()
            .filter(|&&from| is_transition_legal(from, GenreNode::ClinicMinigame))
            .count();
        let outgoing_allowed_edges = GenreNode::ALL
            .iter()
            .filter(|&&to| is_transition_legal(GenreNode::ClinicMinigame, to))
            .count();
        let mut all_live_probes_blocked = true;
        for &origin in &GenreNode::LIVE {
            if let Ok(mut probe) = Self::new("audit-probe", self.context.seed, origin) {
                let blocked = matches!(
                    probe.transition_to(GenreNode::ClinicMinigame),
                    Err(GenreBridgeError::DormantEntrypointBlocked {
                        target: GenreNode::ClinicMinigame,
                        ..
                    })
                );
                if !blocked {
                    all_live_probes_blocked = false;
                }
            } else {
                all_live_probes_blocked = false;
            }
        }
        let cartridge_status = self.context.dormant_clinic_status;
        let isolated = cartridge_status == DormantCartridgeStatus::Unmounted
            && incoming_allowed_edges == 0
            && outgoing_allowed_edges == 0
            && all_live_probes_blocked;

        DormantIsolationAudit {
            cartridge_status,
            incoming_allowed_edges,
            outgoing_allowed_edges,
            all_live_probes_blocked,
            isolated,
        }
    }
}

pub(crate) fn scrub_ascii_diag(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii() && (0x20..=0x7e).contains(&(c as u8)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}
