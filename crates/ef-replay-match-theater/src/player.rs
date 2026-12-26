//! Interactive [`ReplayTheaterPlayer`] with checkpointed bounded scrubbing and timeline controls.

use std::collections::BTreeMap;

use ef_commander_live_session::{CommanderLiveSession, SessionConfig, SessionPhase};
use ef_mtg_rules::{Phase, PlayerId};
use serde::{Deserialize, Serialize};

use crate::analytics::{AnalyticsAccumulator, PostGameAnalytics};
use crate::highlights::{FrameObservation, HighlightMarker, HighlightScanner};
use crate::perspective::{PerspectiveMode, TheaterFrameView, build_theater_frame_view};
use crate::schema::{
    ParsedReplay, ReplayCommandRecord, ReplayTheaterError, apply_starting_life,
    parse_efreplay_jsonl,
};

/// Default interval between cached full-session checkpoints for bounded scrubbing.
pub const DEFAULT_CHECKPOINT_INTERVAL: usize = 8;

/// Discrete replay playback speeds expressed in integer basis points (`10_000` = `1x`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackSpeed {
    /// Half speed (`0.5x`, `5_000` bps).
    HalfX,
    /// Normal speed (`1x`, `10_000` bps).
    #[default]
    OneX,
    /// Double speed (`2x`, `20_000` bps).
    TwoX,
    /// Quadruple speed (`4x`, `40_000` bps).
    FourX,
}

impl PlaybackSpeed {
    /// All supported speed presets in ascending order.
    pub const ALL: [Self; 4] = [Self::HalfX, Self::OneX, Self::TwoX, Self::FourX];

    /// Integer basis-point multiplier (`10_000` = `1.0x`).
    #[must_use]
    pub const fn as_bps(self) -> u32 {
        match self {
            Self::HalfX => 5_000,
            Self::OneX => 10_000,
            Self::TwoX => 20_000,
            Self::FourX => 40_000,
        }
    }

    /// Parses one of the supported basis-point presets (`5000`, `10000`, `20000`, `40000`).
    pub const fn from_bps(bps: u32) -> Result<Self, ReplayTheaterError> {
        match bps {
            5_000 => Ok(Self::HalfX),
            10_000 => Ok(Self::OneX),
            20_000 => Ok(Self::TwoX),
            40_000 => Ok(Self::FourX),
            _ => Err(ReplayTheaterError::InvalidSpeedBps { bps }),
        }
    }

    /// Short display label (`"0.5x"`, `"1x"`, `"2x"`, `"4x"`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HalfX => "0.5x",
            Self::OneX => "1x",
            Self::TwoX => "2x",
            Self::FourX => "4x",
        }
    }
}

/// Transport state of [`ReplayTheaterPlayer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    /// Playback is paused at the current frame.
    #[default]
    Paused,
    /// Playback is actively advancing according to `speed`.
    Playing,
}

/// Typed timeline control command accepted by [`ReplayTheaterPlayer::apply_control`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlaybackControl {
    /// Start or resume playback.
    Play,
    /// Pause playback at the current frame.
    Pause,
    /// Set playback speed in basis points (`5000`, `10000`, `20000`, or `40000`).
    SetSpeed {
        /// Speed multiplier in basis points.
        bps: u32,
    },
    /// Advance by one frame (no-op at the last frame).
    StepForward,
    /// Step back by one frame (no-op at frame 0).
    StepBackward,
    /// Jump to the earliest frame matching `turn`.
    JumpToTurn {
        /// Target 1-based turn number.
        turn: u32,
    },
    /// Jump to the start frame of highlight bookmark `idx`.
    JumpToHighlight {
        /// Zero-based bookmark index.
        idx: usize,
    },
    /// Scrub directly to `frame_idx`.
    ScrubToFrame {
        /// Target zero-based frame index.
        frame_idx: usize,
    },
}

/// Summary returned after applying a [`PlaybackControl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayControlOutcome {
    /// Current frame index after applying the control.
    pub frame_idx: usize,
    /// Current turn number at `frame_idx`.
    pub turn_number: u32,
    /// Transport state after applying the control.
    pub playback_state: PlaybackState,
    /// Active speed multiplier in basis points.
    pub speed_bps: u32,
    /// Whether the frame cursor actually moved.
    pub moved: bool,
}

/// Indexed metadata entry for one frame (`0..=command_count`) on the replay timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayKeyframe {
    /// Zero-based frame index (`0` = initial post-setup state).
    pub frame_idx: usize,
    /// Monotonic command sequence number (`0` for initial frame).
    pub seq: u64,
    /// Seat that issued the command producing this frame (`None` for frame `0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_seat: Option<u8>,
    /// Short command kind label.
    pub command_label: String,
    /// Human-readable command summary.
    pub summary: String,
    /// 1-based turn number at this frame.
    pub turn_number: u32,
    /// Rules phase/step at this frame.
    pub phase: Phase,
    /// Active player at this frame.
    pub active_player: PlayerId,
    /// Priority holder at this frame, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_player: Option<PlayerId>,
    /// Authoritative FNV-1a replay digest at this frame.
    pub state_digest: u64,
    /// Session lifecycle phase at this frame.
    pub session_phase: SessionPhase,
    /// Winner if the match ended by this frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<PlayerId>,
    /// Whether a full `CommanderLiveSession` checkpoint is cached at this exact frame.
    pub is_checkpoint: bool,
}

/// Interactive Match Replay Theater player backed by deterministic checkpoint reconstruction.
#[derive(Debug, Clone)]
pub struct ReplayTheaterPlayer {
    replay: ParsedReplay,
    keyframes: Vec<ReplayKeyframe>,
    turn_index: BTreeMap<u32, usize>,
    checkpoints: BTreeMap<usize, CommanderLiveSession>,
    checkpoint_interval: usize,
    highlights: Vec<HighlightMarker>,
    analytics: PostGameAnalytics,
    current_frame: usize,
    current_session: CommanderLiveSession,
    playback_state: PlaybackState,
    speed: PlaybackSpeed,
    perspective: PerspectiveMode,
    pending_ms_scaled: u128,
    last_replay_steps: usize,
}

impl ReplayTheaterPlayer {
    /// Parses, deterministically verifies, indexes, and analyzes a `.efreplay` JSONL transcript.
    pub fn from_efreplay_jsonl(jsonl: &str) -> Result<Self, ReplayTheaterError> {
        Self::from_efreplay_jsonl_with_interval(jsonl, DEFAULT_CHECKPOINT_INTERVAL)
    }

    /// Parses and loads a `.efreplay` transcript with an explicit checkpoint spacing.
    pub fn from_efreplay_jsonl_with_interval(
        jsonl: &str,
        checkpoint_interval: usize,
    ) -> Result<Self, ReplayTheaterError> {
        let parsed = parse_efreplay_jsonl(jsonl)?;
        Self::from_parsed_with_interval(parsed, checkpoint_interval)
    }

    /// Verifies and builds a player directly from a [`ParsedReplay`].
    pub fn from_parsed_with_interval(
        replay: ParsedReplay,
        checkpoint_interval: usize,
    ) -> Result<Self, ReplayTheaterError> {
        let interval = checkpoint_interval.max(1);
        let header = &replay.header;

        let mut session =
            CommanderLiveSession::new(SessionConfig::new(header.seed, header.seats.clone()))
                .map_err(|err| ReplayTheaterError::SessionInit(err.to_string()))?;
        apply_starting_life(&mut session, header.starting_life);

        let mut checkpoints = BTreeMap::new();
        let _ = checkpoints.insert(0, session.clone());

        let initial_digest = session.replay_digest();
        let initial_turn = session.turn_number();
        let mut turn_index = BTreeMap::new();
        let _ = turn_index.insert(initial_turn, 0);

        let mut keyframes = Vec::with_capacity(replay.commands.len().saturating_add(1));
        keyframes.push(ReplayKeyframe {
            frame_idx: 0,
            seq: 0,
            actor_seat: None,
            command_label: "match_start".to_owned(),
            summary: format!("Match initialized ({})", header.room_name),
            turn_number: initial_turn,
            phase: session.phase(),
            active_player: session.active_player(),
            priority_player: session.priority_player(),
            state_digest: initial_digest,
            session_phase: session.session_phase(),
            winner: session.winner(),
            is_checkpoint: true,
        });

        let mut prev_obs = FrameObservation::capture(&session, 0);
        let mut scanner = HighlightScanner::new(header);
        let mut analytics_acc = AnalyticsAccumulator::new(header, &session);

        for (idx, rec) in replay.commands.iter().enumerate() {
            let frame_idx = idx + 1;
            let prev_active_pid = session.active_player();
            let prev_commander_tax = match &rec.command {
                ef_commander_live_session::ClientCommand::CastCommander { object_id, .. }
                | ef_commander_live_session::ClientCommand::AutoTapAndCast {
                    object_id,
                    from_command_zone: true,
                    ..
                } => session
                    .engine()
                    .state
                    .game
                    .commander_tracker
                    .commander_tax(*object_id),
                _ => 0,
            };
            let seat_pid = PlayerId(u32::from(rec.seat));
            session
                .submit_command(seat_pid, rec.command.clone())
                .map_err(|err| ReplayTheaterError::CommandRejected {
                    seq: rec.seq,
                    seat: rec.seat,
                    reason: err.to_string(),
                })?;

            let actual_digest = session.replay_digest();
            if actual_digest != rec.state_digest_after {
                return Err(ReplayTheaterError::DigestMismatch {
                    seq: rec.seq,
                    expected: rec.state_digest_after,
                    actual: actual_digest,
                });
            }

            let curr_obs = FrameObservation::capture(&session, frame_idx);
            scanner.observe_step(&prev_obs, &curr_obs, rec);
            analytics_acc.observe_command(prev_active_pid, prev_commander_tax, &session, rec);
            prev_obs = curr_obs;

            let turn = session.turn_number();
            let _ = turn_index.entry(turn).or_insert(frame_idx);

            let is_checkpoint = frame_idx % interval == 0 || frame_idx == replay.commands.len();
            if is_checkpoint {
                let _ = checkpoints.insert(frame_idx, session.clone());
            }

            keyframes.push(ReplayKeyframe {
                frame_idx,
                seq: rec.seq,
                actor_seat: Some(rec.seat),
                command_label: command_label(&rec.command).to_owned(),
                summary: rec.summary.clone(),
                turn_number: turn,
                phase: session.phase(),
                active_player: session.active_player(),
                priority_player: session.priority_player(),
                state_digest: actual_digest,
                session_phase: session.session_phase(),
                winner: session.winner(),
                is_checkpoint,
            });
        }

        let actual_final_digest = session.replay_digest();
        if actual_final_digest != replay.footer.final_digest {
            return Err(ReplayTheaterError::FooterMismatch(format!(
                "final_digest expected {:#018x}, actual {:#018x}",
                replay.footer.final_digest, actual_final_digest
            )));
        }
        if session.winner() != replay.footer.winner {
            return Err(ReplayTheaterError::FooterMismatch(format!(
                "winner expected {:?}, actual {:?}",
                replay.footer.winner,
                session.winner()
            )));
        }

        let highlights = scanner.finish(replay.commands.len());
        let analytics = analytics_acc.finish(
            header,
            &session,
            replay.commands.len(),
            session.winner(),
            &highlights,
        );

        let initial_session = checkpoints
            .get(&0)
            .cloned()
            .ok_or_else(|| ReplayTheaterError::ViewUnavailable("missing frame 0".to_owned()))?;

        Ok(Self {
            replay,
            keyframes,
            turn_index,
            checkpoints,
            checkpoint_interval: interval,
            highlights,
            analytics,
            current_frame: 0,
            current_session: initial_session,
            playback_state: PlaybackState::Paused,
            speed: PlaybackSpeed::OneX,
            perspective: PerspectiveMode::SpectatorPublic,
            pending_ms_scaled: 0,
            last_replay_steps: 0,
        })
    }

    /// Returns the parsed `.efreplay` header, commands, and footer.
    #[must_use]
    pub const fn parsed_replay(&self) -> &ParsedReplay {
        &self.replay
    }

    /// Total number of frames (`command_count + 1`, including initial frame `0`).
    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.keyframes.len()
    }

    /// Highest valid frame index (`command_count`).
    #[must_use]
    pub fn max_frame(&self) -> usize {
        self.keyframes.len().saturating_sub(1)
    }

    /// Zero-based index of the currently active frame.
    #[must_use]
    pub const fn current_frame(&self) -> usize {
        self.current_frame
    }

    /// Returns the checkpoint spacing used for bounded scrubbing.
    #[must_use]
    pub const fn checkpoint_interval(&self) -> usize {
        self.checkpoint_interval
    }

    /// Returns the number of commands replayed during the most recent scrub operation.
    #[must_use]
    pub const fn last_replay_steps(&self) -> usize {
        self.last_replay_steps
    }

    /// Returns the number of cached full-session checkpoints.
    #[must_use]
    pub fn checkpoint_count(&self) -> usize {
        self.checkpoints.len()
    }

    /// Returns all indexed keyframes in timeline order.
    #[must_use]
    pub fn keyframes(&self) -> &[ReplayKeyframe] {
        &self.keyframes
    }

    /// Returns the keyframe metadata at `frame_idx`.
    #[must_use]
    pub fn keyframe(&self, frame_idx: usize) -> Option<&ReplayKeyframe> {
        self.keyframes.get(frame_idx)
    }

    /// Returns all automatically bookmarked highlights.
    #[must_use]
    pub fn highlights(&self) -> &[HighlightMarker] {
        &self.highlights
    }

    /// Returns the deterministic post-game Commander stat sheet.
    #[must_use]
    pub const fn analytics(&self) -> &PostGameAnalytics {
        &self.analytics
    }

    /// Returns the current transport state (`Paused` or `Playing`).
    #[must_use]
    pub const fn playback_state(&self) -> PlaybackState {
        self.playback_state
    }

    /// Returns the active playback speed preset.
    #[must_use]
    pub const fn speed(&self) -> PlaybackSpeed {
        self.speed
    }

    /// Returns the active playback speed in integer basis points (`10_000` = `1x`).
    #[must_use]
    pub const fn speed_bps(&self) -> u32 {
        self.speed.as_bps()
    }

    /// Returns the active Fog-of-War perspective mode.
    #[must_use]
    pub const fn perspective(&self) -> PerspectiveMode {
        self.perspective
    }

    /// Switches the active Fog-of-War perspective mode.
    pub fn set_perspective(&mut self, mode: PerspectiveMode) {
        self.perspective = mode;
    }

    /// Starts or resumes timeline playback.
    pub fn play(&mut self) {
        self.playback_state = PlaybackState::Playing;
    }

    /// Pauses timeline playback.
    pub fn pause(&mut self) {
        self.playback_state = PlaybackState::Paused;
        self.pending_ms_scaled = 0;
    }

    /// Sets the playback speed preset (`0.5x`, `1x`, `2x`, or `4x`).
    pub fn set_speed(&mut self, speed: PlaybackSpeed) {
        self.speed = speed;
    }

    /// Sets the playback speed from integer basis points (`5000`, `10000`, `20000`, or `40000`).
    pub fn set_speed_bps(&mut self, bps: u32) -> Result<(), ReplayTheaterError> {
        self.speed = PlaybackSpeed::from_bps(bps)?;
        Ok(())
    }

    /// Advances by one frame if not already at the final frame. Returns `true` if moved.
    pub fn step_forward(&mut self) -> Result<bool, ReplayTheaterError> {
        if self.current_frame >= self.max_frame() {
            return Ok(false);
        }
        let target = self.current_frame + 1;
        let _ = self.scrub_to_frame(target)?;
        Ok(true)
    }

    /// Steps back by one frame if not already at frame `0`. Returns `true` if moved.
    pub fn step_backward(&mut self) -> Result<bool, ReplayTheaterError> {
        if self.current_frame == 0 {
            return Ok(false);
        }
        let target = self.current_frame - 1;
        let _ = self.scrub_to_frame(target)?;
        Ok(true)
    }

    /// Jumps to the earliest frame corresponding to `turn`.
    pub fn jump_to_turn(&mut self, turn: u32) -> Result<usize, ReplayTheaterError> {
        let Some(&frame_idx) = self.turn_index.get(&turn) else {
            return Err(ReplayTheaterError::TurnNotFound { turn });
        };
        self.scrub_to_frame(frame_idx)
    }

    /// Jumps to the starting frame of highlight bookmark `idx`.
    pub fn jump_to_highlight(&mut self, idx: usize) -> Result<usize, ReplayTheaterError> {
        let Some(marker) = self.highlights.get(idx) else {
            return Err(ReplayTheaterError::HighlightOutOfBounds {
                idx,
                count: self.highlights.len(),
            });
        };
        let target = marker.start_frame;
        self.scrub_to_frame(target)
    }

    /// Scrubs deterministically to `frame_idx` using the nearest cached checkpoint.
    ///
    /// Guarantees bounded replay work of at most `checkpoint_interval - 1` commands.
    pub fn scrub_to_frame(&mut self, frame_idx: usize) -> Result<usize, ReplayTheaterError> {
        let max_frame = self.max_frame();
        if frame_idx > max_frame {
            return Err(ReplayTheaterError::FrameOutOfBounds {
                frame_idx,
                max_frame,
            });
        }
        if frame_idx == self.current_frame {
            self.last_replay_steps = 0;
            return Ok(frame_idx);
        }
        if frame_idx == self.current_frame.saturating_add(1) {
            let rec = &self.replay.commands[frame_idx - 1];
            let mut next = self.current_session.clone();
            apply_verified_command(&mut next, rec)?;
            self.current_session = next;
            self.current_frame = frame_idx;
            self.last_replay_steps = 1;
            return Ok(frame_idx);
        }

        let (rebuilt, steps) = self.reconstruct_session_at(frame_idx)?;
        self.current_session = rebuilt;
        self.current_frame = frame_idx;
        self.last_replay_steps = steps;
        Ok(frame_idx)
    }

    /// Advances playback deterministically using integer basis-point speed math.
    ///
    /// Automatically pauses once the final frame is reached. Returns number of frames advanced.
    pub fn advance_elapsed_ms(
        &mut self,
        elapsed_ms: u64,
        base_frame_ms: u64,
    ) -> Result<usize, ReplayTheaterError> {
        if self.playback_state != PlaybackState::Playing || base_frame_ms == 0 {
            return Ok(0);
        }
        let scaled = u128::from(elapsed_ms).saturating_mul(u128::from(self.speed.as_bps()));
        self.pending_ms_scaled = self.pending_ms_scaled.saturating_add(scaled);
        let frame_threshold = u128::from(base_frame_ms).saturating_mul(10_000);
        let steps_raw = self.pending_ms_scaled / frame_threshold;
        if steps_raw == 0 {
            return Ok(0);
        }
        self.pending_ms_scaled %= frame_threshold;

        let remaining = self.max_frame().saturating_sub(self.current_frame);
        let advance = usize::try_from(steps_raw)
            .unwrap_or(usize::MAX)
            .min(remaining);
        if advance > 0 {
            let target = self.current_frame + advance;
            let _ = self.scrub_to_frame(target)?;
        }
        if self.current_frame >= self.max_frame() {
            self.pause();
        }
        Ok(advance)
    }

    /// Dispatches a typed [`PlaybackControl`] command and returns the updated transport status.
    pub fn apply_control(
        &mut self,
        control: PlaybackControl,
    ) -> Result<ReplayControlOutcome, ReplayTheaterError> {
        let before = self.current_frame;
        match control {
            PlaybackControl::Play => self.play(),
            PlaybackControl::Pause => self.pause(),
            PlaybackControl::SetSpeed { bps } => self.set_speed_bps(bps)?,
            PlaybackControl::StepForward => {
                let _ = self.step_forward()?;
            }
            PlaybackControl::StepBackward => {
                let _ = self.step_backward()?;
            }
            PlaybackControl::JumpToTurn { turn } => {
                let _ = self.jump_to_turn(turn)?;
            }
            PlaybackControl::JumpToHighlight { idx } => {
                let _ = self.jump_to_highlight(idx)?;
            }
            PlaybackControl::ScrubToFrame { frame_idx } => {
                let _ = self.scrub_to_frame(frame_idx)?;
            }
        }
        let turn_number = self
            .keyframes
            .get(self.current_frame)
            .map_or(1, |kf| kf.turn_number);
        Ok(ReplayControlOutcome {
            frame_idx: self.current_frame,
            turn_number,
            playback_state: self.playback_state,
            speed_bps: self.speed.as_bps(),
            moved: self.current_frame != before,
        })
    }

    /// Renders the currently selected frame under the active [`PerspectiveMode`].
    pub fn current_view(&self) -> Result<TheaterFrameView, ReplayTheaterError> {
        self.view_session(self.current_frame, &self.current_session, self.perspective)
    }

    /// Scrubs to `frame_idx` and renders it under `perspective` (without mutating saved mode).
    pub fn view_frame(
        &mut self,
        frame_idx: usize,
        perspective: PerspectiveMode,
    ) -> Result<TheaterFrameView, ReplayTheaterError> {
        let _ = self.scrub_to_frame(frame_idx)?;
        self.view_session(frame_idx, &self.current_session, perspective)
    }

    /// Returns the authoritative digest of the currently reconstructed session state.
    #[must_use]
    pub fn current_state_digest(&self) -> u64 {
        self.current_session.replay_digest()
    }

    fn view_session(
        &self,
        frame_idx: usize,
        session: &CommanderLiveSession,
        perspective: PerspectiveMode,
    ) -> Result<TheaterFrameView, ReplayTheaterError> {
        let kf = self
            .keyframes
            .get(frame_idx)
            .ok_or(ReplayTheaterError::FrameOutOfBounds {
                frame_idx,
                max_frame: self.max_frame(),
            })?;
        build_theater_frame_view(session, frame_idx, kf.seq, kf.summary.clone(), perspective)
    }

    fn reconstruct_session_at(
        &self,
        target_frame: usize,
    ) -> Result<(CommanderLiveSession, usize), ReplayTheaterError> {
        let (&ckpt_frame, ckpt_session) = self
            .checkpoints
            .range(..=target_frame)
            .next_back()
            .ok_or_else(|| {
                ReplayTheaterError::ViewUnavailable("no checkpoint <= target".to_owned())
            })?;

        let mut session = ckpt_session.clone();
        let mut steps = 0usize;
        for rec in &self.replay.commands[ckpt_frame..target_frame] {
            apply_verified_command(&mut session, rec)?;
            steps = steps.saturating_add(1);
        }
        Ok((session, steps))
    }
}

fn apply_verified_command(
    session: &mut CommanderLiveSession,
    rec: &ReplayCommandRecord,
) -> Result<(), ReplayTheaterError> {
    let seat_pid = PlayerId(u32::from(rec.seat));
    session
        .submit_command(seat_pid, rec.command.clone())
        .map_err(|err| ReplayTheaterError::CommandRejected {
            seq: rec.seq,
            seat: rec.seat,
            reason: err.to_string(),
        })?;
    let actual_digest = session.replay_digest();
    if actual_digest != rec.state_digest_after {
        return Err(ReplayTheaterError::DigestMismatch {
            seq: rec.seq,
            expected: rec.state_digest_after,
            actual: actual_digest,
        });
    }
    Ok(())
}

fn command_label(command: &ef_commander_live_session::ClientCommand) -> &'static str {
    use ef_commander_live_session::ClientCommand as C;
    match command {
        C::KeepHand { .. } => "keep_hand",
        C::Mulligan => "mulligan",
        C::PlayLand { .. } => "play_land",
        C::TapForMana { .. } => "tap_for_mana",
        C::CastSpell { .. } => "cast_spell",
        C::CastCommander { .. } => "cast_commander",
        C::ActivateAbility { .. } => "activate_ability",
        C::PassPriority => "pass_priority",
        C::DeclareAttackers { .. } => "declare_attackers",
        C::DeclareBlockers { .. } => "declare_blockers",
        C::Concede => "concede",
        C::AutoTapAndCast { .. } => "auto_tap_and_cast",
        C::ChatEmote { .. } => "chat_emote",
        C::UpdateLobbyRuleset { .. } => "update_lobby_ruleset",
        C::SubmitCustomDeck { .. } => "submit_custom_deck",
    }
}
