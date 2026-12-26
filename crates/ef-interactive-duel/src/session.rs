//! Unified deterministic turn-by-turn [`InteractiveSession`] across all 6 play modes.

use ef_match_controller::fnv1a_64;
use ef_mtg_tutorial::GuidanceLevel;
use ef_playable_shell::{SaveProfileV1, SaveSlotStore};

use crate::modes::ModeRuntime;
use crate::{
    ActionOutcome, InteractiveError, InteractiveSessionReport, LegalAction, PlayMode, ReplayEntry,
};

/// Default player identifier stamped into [`SaveProfileV1`] snapshots.
pub const DEFAULT_PLAYER_ID: &str = "stelle-interactive";

/// Cohesive, deterministic turn-by-turn interactive session uniting Tutorial, Story,
/// 4-player Commander, Roguelike, PvPvE Betrayal, and Stage3D Theater Archive.
#[derive(Debug, Clone)]
pub struct InteractiveSession {
    mode: PlayMode,
    seed: u64,
    runtime: ModeRuntime,
    guidance_enabled: bool,
    guidance_level: GuidanceLevel,
    replay_log: Vec<ReplayEntry>,
    emitted_cues: Vec<String>,
    profile: SaveProfileV1,
    save_store: SaveSlotStore,
}

impl InteractiveSession {
    /// Creates a new deterministic interactive session for `mode` and `seed`.
    pub fn new(mode: PlayMode, seed: u64) -> Result<Self, InteractiveError> {
        let profile = SaveProfileV1::new_default(DEFAULT_PLAYER_ID)?;
        let (runtime, initial_cues) = ModeRuntime::new(mode, seed)?;
        let mut save_store = SaveSlotStore::new();
        let mut initial_profile = profile;
        let _ = save_store.save_atomic(&mut initial_profile)?;
        let guidance_level = match mode {
            PlayMode::Tutorial => GuidanceLevel::HandHeld,
            PlayMode::Story => GuidanceLevel::ContextualHints,
            PlayMode::Commander | PlayMode::Roguelike | PlayMode::PvPvE | PlayMode::Stage3d => {
                GuidanceLevel::CoachOnDemand
            }
        };
        let guidance_enabled = matches!(mode, PlayMode::Tutorial | PlayMode::Story);

        Ok(Self {
            mode,
            seed,
            runtime,
            guidance_enabled,
            guidance_level,
            replay_log: Vec::new(),
            emitted_cues: initial_cues,
            profile: initial_profile,
            save_store,
        })
    }

    /// Creates a new session restored onto a checksum-verified [`SaveProfileV1`] payload.
    pub fn from_saved_profile(
        mode: PlayMode,
        seed: u64,
        saved_bytes: &[u8],
    ) -> Result<Self, InteractiveError> {
        let restored = SaveProfileV1::decode_and_verify(saved_bytes)?;
        let mut session = Self::new(mode, seed)?;
        session.profile = restored;
        session.save_store = SaveSlotStore::new();
        session.save_store.replace_primary_raw(saved_bytes.to_vec());
        Ok(session)
    }

    /// Active play mode.
    #[must_use]
    pub const fn mode(&self) -> PlayMode {
        self.mode
    }

    /// Deterministic seed governing RNG and encounter setup.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Current 1-based turn or step progression number.
    #[must_use]
    pub fn turn_number(&self) -> u32 {
        self.runtime.turn_number()
    }

    /// Human-readable label for the current phase or lifecycle state.
    #[must_use]
    pub fn phase_label(&self) -> String {
        self.runtime.phase_label()
    }

    /// Whether the session has reached its terminal completion state.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.runtime.is_complete()
    }

    /// Whether live tutorial guidance overlays are currently enabled.
    #[must_use]
    pub const fn tutorial_guidance_enabled(&self) -> bool {
        self.guidance_enabled
    }

    /// Current [`GuidanceLevel`] active on tooltips and tutorial director hooks.
    #[must_use]
    pub const fn guidance_level(&self) -> GuidanceLevel {
        self.guidance_level
    }

    /// Toggles tutorial guidance on or off mid-session without resetting progress.
    pub fn toggle_tutorial_guidance(&mut self, enabled: bool) {
        self.guidance_enabled = enabled;
        self.guidance_level = if enabled {
            match self.mode {
                PlayMode::Tutorial => GuidanceLevel::HandHeld,
                _ => GuidanceLevel::ContextualHints,
            }
        } else {
            GuidanceLevel::Experienced
        };
        self.runtime.set_guidance_level(self.guidance_level);
    }

    /// Lists all currently legal actions for this mode and phase.
    #[must_use]
    pub fn legal_actions(&self) -> Vec<LegalAction> {
        self.runtime.legal_actions(self.guidance_level)
    }

    /// Applies one legal action deterministically, records it in the replay log, and returns its outcome.
    pub fn apply_action(&mut self, action_id: &str) -> Result<ActionOutcome, InteractiveError> {
        if self.runtime.is_complete() {
            return Err(InteractiveError::SessionComplete { mode: self.mode });
        }

        let step = self.runtime.apply_action(
            self.mode,
            action_id,
            &mut self.profile,
            self.guidance_enabled,
            self.seed,
        )?;
        let step_index = self.replay_log.len();
        let turn_number = self.runtime.turn_number();
        let phase_label = self.runtime.phase_label();
        self.emitted_cues.extend(step.cues.iter().cloned());

        let entry_placeholder = ReplayEntry {
            step_index,
            action_id: action_id.to_owned(),
            turn_number,
            phase_label: phase_label.clone(),
            state_digest: 0,
        };
        self.replay_log.push(entry_placeholder);
        let state_digest = self.state_digest();
        if let Some(last) = self.replay_log.last_mut() {
            last.state_digest = state_digest;
        }

        Ok(ActionOutcome {
            action_id: action_id.to_owned(),
            step_index,
            turn_number,
            phase_label,
            summary: step.summary,
            emitted_cues: step.cues,
            session_complete: step.completed,
            guidance_prompt: step.guidance_prompt,
            state_digest,
        })
    }

    /// Returns the ordered deterministic replay log of all accepted actions.
    #[must_use]
    pub fn replay_log(&self) -> &[ReplayEntry] {
        &self.replay_log
    }

    /// Returns all audio/stage/narrative cues emitted since session creation.
    #[must_use]
    pub fn emitted_cues(&self) -> &[String] {
        &self.emitted_cues
    }

    /// Returns a reference to the backing [`SaveProfileV1`].
    #[must_use]
    pub const fn profile(&self) -> &SaveProfileV1 {
        &self.profile
    }

    /// Computes a deterministic FNV-1a 64-bit digest covering mode, seed, guidance, runtime state,
    /// and replay command sequence.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(self.mode.slug().as_bytes());
        buf.extend_from_slice(&self.seed.to_le_bytes());
        buf.push(u8::from(self.guidance_enabled));
        buf.extend_from_slice(self.guidance_level.label().as_bytes());
        buf.extend_from_slice(&self.runtime.digest_bytes());
        for entry in &self.replay_log {
            buf.extend_from_slice(&(entry.step_index as u64).to_le_bytes());
            buf.extend_from_slice(entry.action_id.as_bytes());
            buf.extend_from_slice(&entry.turn_number.to_le_bytes());
            buf.extend_from_slice(entry.phase_label.as_bytes());
        }
        buf.extend_from_slice(&self.profile.campaign_clear_bitset.to_le_bytes());
        buf.extend_from_slice(
            &(self.profile.tutorial.completed_lesson_ids.len() as u64).to_le_bytes(),
        );
        buf.push(u8::from(self.profile.tutorial.onboarding_complete));
        buf.push(u8::from(self.profile.tutorial.instant_skip_verified));
        buf.extend_from_slice(format!("{:?}", self.profile.color_vision).as_bytes());
        fnv1a_64(&buf)
    }

    /// Produces a checksum-verified [`SaveProfileV1`] snapshot via `ef-playable-shell`.
    #[must_use]
    pub fn save_snapshot(&self) -> SaveProfileV1 {
        let mut snapshot = self.profile.clone();
        if let Ok(bytes) = snapshot.encode_bytes()
            && let Ok(verified) = SaveProfileV1::decode_and_verify(&bytes)
        {
            return verified;
        }
        snapshot
    }

    /// Atomically commits and verifies the session's [`SaveProfileV1`], returning raw encoded bytes.
    pub fn save_snapshot_bytes(&mut self) -> Result<Vec<u8>, InteractiveError> {
        let _checksum = self.save_store.save_atomic(&mut self.profile)?;
        let bytes = self.profile.encode_bytes()?;
        let _verified = SaveProfileV1::decode_and_verify(&bytes)?;
        Ok(bytes)
    }

    /// Builds a serializable [`InteractiveSessionReport`] capturing final state and metrics.
    #[must_use]
    pub fn summary_report(&self) -> InteractiveSessionReport {
        let snapshot = self.save_snapshot();
        let legal_action_count = self.legal_actions().len();
        InteractiveSessionReport {
            mode: self.mode,
            seed: self.seed,
            actions_executed: self.replay_log.len(),
            final_turn: self.turn_number(),
            final_phase: self.phase_label(),
            session_complete: self.is_complete(),
            guidance_enabled: self.guidance_enabled,
            guidance_level: self.guidance_level,
            legal_actions_remaining: legal_action_count,
            emitted_cues: self.emitted_cues.clone(),
            replay_log: self.replay_log.clone(),
            state_digest: self.state_digest(),
            save_schema_version: snapshot.schema_version,
            save_checksum_fnv1a64: snapshot.checksum_fnv1a64,
            save_cleared_volumes: snapshot.cleared_volume_count(),
            save_completed_lessons: snapshot.tutorial.completed_lesson_ids.len(),
        }
    }
}
