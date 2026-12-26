//! Deterministic `O(log K)` keyframe seek/scrub forward and backward with exact replay parity.

use ef_stage3d_theater_player::PlaybackSpeedMode;
use serde::{Deserialize, Serialize};

use crate::error::ReplayTheaterError;
use crate::format::{ReplayArchiveV1, ReplayState};

/// Diagnostic outcome returned by a seek/scrub operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeekResult {
    /// Tick requested by the caller.
    pub requested_tick: u64,
    /// Actual simulation tick resolved by the scrubber.
    pub resolved_tick: u64,
    /// Index of the last applied delta frame, or `None` when positioned at `initial_state`.
    pub frame_index: Option<usize>,
    /// Index inside `archive.keyframes` selected as the starting snapshot, if any.
    pub keyframe_used: Option<usize>,
    /// Number of delta frames replayed on top of the selected keyframe (or `initial_state`).
    pub deltas_replayed: usize,
    /// Number of binary-search probes performed over `archive.keyframes` (`O(log K)`).
    pub keyframe_probes: usize,
    /// Exact authoritative state at `resolved_tick`.
    pub state: ReplayState,
    /// FNV-1a 64-bit digest of `state`.
    pub state_digest: u64,
}

/// Aggregated verification metrics proving seek parity across an entire archive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeekParitySummary {
    /// Total distinct ticks verified in forward, reverse, and alternating jump passes.
    pub ticks_verified: usize,
    /// Maximum binary-search keyframe probes observed on any single seek.
    pub max_keyframe_probes: usize,
    /// Average delta frames replayed per seek.
    pub avg_deltas_replayed: f64,
    /// True when every forward, backward, and random-order seek matched full linear replay.
    pub all_exact_matches: bool,
}

/// Random-access deterministic scrubber over a validated [`ReplayArchiveV1`].
#[derive(Debug, Clone)]
pub struct ReplayScrubber<'a> {
    archive: &'a ReplayArchiveV1,
    current_state: ReplayState,
    current_tick: u64,
    current_frame_index: Option<usize>,
    speed_mode: PlaybackSpeedMode,
}

impl<'a> ReplayScrubber<'a> {
    /// Creates a scrubber positioned at `archive.initial_state` after validating archive invariants.
    pub fn new(archive: &'a ReplayArchiveV1) -> Result<Self, ReplayTheaterError> {
        archive.validate()?;
        Ok(Self {
            archive,
            current_state: archive.initial_state.clone(),
            current_tick: archive.initial_state.tick,
            current_frame_index: None,
            speed_mode: PlaybackSpeedMode::Normal1x,
        })
    }

    /// Current playback speed mode bridged from [`ef_stage3d_theater_player`].
    #[must_use]
    pub const fn speed_mode(&self) -> PlaybackSpeedMode {
        self.speed_mode
    }

    /// Updates playback speed mode for scrub duration estimation.
    pub const fn set_speed_mode(&mut self, speed_mode: PlaybackSpeedMode) {
        self.speed_mode = speed_mode;
    }

    /// Scales a tick interval duration according to the active [`PlaybackSpeedMode`].
    #[must_use]
    pub const fn scaled_scrub_duration_ms(
        &self,
        from_tick: u64,
        to_tick: u64,
        ms_per_tick: u64,
    ) -> u64 {
        let span = from_tick.abs_diff(to_tick);
        let normal_ms = span.saturating_mul(ms_per_tick);
        self.speed_mode.scale_duration_ms(normal_ms)
    }

    /// Current authoritative state snapshot.
    #[must_use]
    pub const fn current_state(&self) -> &ReplayState {
        &self.current_state
    }

    /// Current resolved simulation tick.
    #[must_use]
    pub const fn current_tick(&self) -> u64 {
        self.current_tick
    }

    /// Current applied delta frame index (`None` if at `initial_state`).
    #[must_use]
    pub const fn current_frame_index(&self) -> Option<usize> {
        self.current_frame_index
    }

    /// Seeks deterministically (forward or backward) to the latest state at or before `target_tick`
    /// using binary search over periodic keyframes (`O(log K)`).
    pub fn seek_tick(&mut self, target_tick: u64) -> Result<SeekResult, ReplayTheaterError> {
        let min_tick = self.archive.initial_state.tick;
        let max_tick = self.archive.deltas.last().map_or(min_tick, |d| d.tick);
        if target_tick < min_tick || target_tick > max_tick {
            return Err(ReplayTheaterError::SeekOutOfRange {
                requested_tick: target_tick,
                min_tick,
                max_tick,
            });
        }

        let (keyframe_used, keyframe_probes) =
            binary_search_keyframe_by_tick(self.archive, target_tick);
        let (mut state, start_idx) = if let Some(kf_idx) = keyframe_used {
            let kf = &self.archive.keyframes[kf_idx];
            (kf.state.clone(), kf.frame_index + 1)
        } else {
            (self.archive.initial_state.clone(), 0)
        };

        let mut last_applied: Option<usize> =
            keyframe_used.map(|idx| self.archive.keyframes[idx].frame_index);
        let mut deltas_replayed = 0usize;
        for (offset, delta) in self.archive.deltas[start_idx..].iter().enumerate() {
            if delta.tick > target_tick {
                break;
            }
            state.apply_delta(delta)?;
            last_applied = Some(start_idx + offset);
            deltas_replayed += 1;
        }

        let state_digest = state.state_digest();
        self.current_state = state.clone();
        self.current_tick = state.tick;
        self.current_frame_index = last_applied;

        Ok(SeekResult {
            requested_tick: target_tick,
            resolved_tick: state.tick,
            frame_index: last_applied,
            keyframe_used,
            deltas_replayed,
            keyframe_probes,
            state,
            state_digest,
        })
    }

    /// Seeks deterministically (forward or backward) to the exact state after `frame_index`.
    pub fn seek_frame(&mut self, frame_index: usize) -> Result<SeekResult, ReplayTheaterError> {
        if self.archive.deltas.is_empty() {
            return Err(ReplayTheaterError::EmptyReplay);
        }
        if frame_index >= self.archive.deltas.len() {
            return Err(ReplayTheaterError::FrameIndexOutOfRange {
                requested_index: frame_index,
                frame_count: self.archive.deltas.len(),
            });
        }

        let (keyframe_used, keyframe_probes) =
            binary_search_keyframe_by_frame(self.archive, frame_index);
        let (mut state, start_idx) = if let Some(kf_idx) = keyframe_used {
            let kf = &self.archive.keyframes[kf_idx];
            (kf.state.clone(), kf.frame_index + 1)
        } else {
            (self.archive.initial_state.clone(), 0)
        };

        let mut deltas_replayed = 0usize;
        for delta in &self.archive.deltas[start_idx..=frame_index] {
            state.apply_delta(delta)?;
            deltas_replayed += 1;
        }

        let state_digest = state.state_digest();
        self.current_state = state.clone();
        self.current_tick = state.tick;
        self.current_frame_index = Some(frame_index);

        Ok(SeekResult {
            requested_tick: state.tick,
            resolved_tick: state.tick,
            frame_index: Some(frame_index),
            keyframe_used,
            deltas_replayed,
            keyframe_probes,
            state,
            state_digest,
        })
    }

    /// Advances forward by `count` delta frames, clamping cleanly at the final frame.
    pub fn step_forward(&mut self, count: usize) -> Result<SeekResult, ReplayTheaterError> {
        if self.archive.deltas.is_empty() {
            return Err(ReplayTheaterError::EmptyReplay);
        }
        let max_idx = self.archive.deltas.len() - 1;
        let next_idx = match self.current_frame_index {
            None => count.saturating_sub(1).min(max_idx),
            Some(cur) => cur.saturating_add(count).min(max_idx),
        };
        self.seek_frame(next_idx)
    }

    /// Steps backward by `count` delta frames; stepping before frame `0` resets to `initial_state`.
    pub fn step_backward(&mut self, count: usize) -> Result<SeekResult, ReplayTheaterError> {
        match self.current_frame_index {
            None => self.seek_tick(self.archive.initial_state.tick),
            Some(cur) if count > cur => self.seek_tick(self.archive.initial_state.tick),
            Some(cur) => self.seek_frame(cur - count),
        }
    }
}

/// Performs binary search returning the greatest keyframe index whose `tick <= target_tick`,
/// paired with the exact probe count (`<= ceil(log2(K + 1))`).
fn binary_search_keyframe_by_tick(
    archive: &ReplayArchiveV1,
    target_tick: u64,
) -> (Option<usize>, usize) {
    let kfs = &archive.keyframes;
    if kfs.is_empty() {
        return (None, 0);
    }
    let mut lo = 0usize;
    let mut hi = kfs.len();
    let mut probes = 0usize;
    while lo < hi {
        probes += 1;
        let mid = lo + (hi - lo) / 2;
        if kfs[mid].tick <= target_tick {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo == 0 {
        (None, probes)
    } else {
        (Some(lo - 1), probes)
    }
}

/// Performs binary search returning the greatest keyframe index whose `frame_index <= target_frame`,
/// paired with the exact probe count (`<= ceil(log2(K + 1))`).
fn binary_search_keyframe_by_frame(
    archive: &ReplayArchiveV1,
    target_frame: usize,
) -> (Option<usize>, usize) {
    let kfs = &archive.keyframes;
    if kfs.is_empty() {
        return (None, 0);
    }
    let mut lo = 0usize;
    let mut hi = kfs.len();
    let mut probes = 0usize;
    while lo < hi {
        probes += 1;
        let mid = lo + (hi - lo) / 2;
        if kfs[mid].frame_index <= target_frame {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo == 0 {
        (None, probes)
    } else {
        (Some(lo - 1), probes)
    }
}

/// Linear reference replay from `archive.initial_state` through `target_tick` used to verify
/// exact keyframe-seek state and digest parity.
pub fn full_replay_to_tick(
    archive: &ReplayArchiveV1,
    target_tick: u64,
) -> Result<ReplayState, ReplayTheaterError> {
    let min_tick = archive.initial_state.tick;
    let max_tick = archive.deltas.last().map_or(min_tick, |d| d.tick);
    if target_tick < min_tick || target_tick > max_tick {
        return Err(ReplayTheaterError::SeekOutOfRange {
            requested_tick: target_tick,
            min_tick,
            max_tick,
        });
    }
    let mut state = archive.initial_state.clone();
    for delta in &archive.deltas {
        if delta.tick > target_tick {
            break;
        }
        state.apply_delta(delta)?;
    }
    Ok(state)
}

/// Verifies exact seek parity against linear full replay across every unique tick in forward,
/// reverse, and alternating jump orders.
pub fn verify_all_ticks_seek_parity(
    archive: &ReplayArchiveV1,
) -> Result<SeekParitySummary, ReplayTheaterError> {
    let mut ticks: Vec<u64> = vec![archive.initial_state.tick];
    for delta in &archive.deltas {
        if ticks.last().copied() != Some(delta.tick) {
            ticks.push(delta.tick);
        }
    }

    let mut scrubber = ReplayScrubber::new(archive)?;
    let mut max_probes = 0usize;
    let mut total_replayed = 0usize;
    let mut total_seeks = 0usize;

    let mut check_tick = |tick: u64| -> Result<(), ReplayTheaterError> {
        let seeked = scrubber.seek_tick(tick)?;
        let reference = full_replay_to_tick(archive, tick)?;
        if seeked.state != reference || seeked.state_digest != reference.state_digest() {
            return Err(ReplayTheaterError::KeyframeMismatch {
                tick,
                expected_digest: reference.state_digest(),
                actual_digest: seeked.state_digest,
            });
        }
        max_probes = max_probes.max(seeked.keyframe_probes);
        total_replayed += seeked.deltas_replayed;
        total_seeks += 1;
        Ok(())
    };

    for &tick in &ticks {
        check_tick(tick)?;
    }
    for &tick in ticks.iter().rev() {
        check_tick(tick)?;
    }
    let mut left = 0usize;
    let mut right = ticks.len();
    while left < right {
        right -= 1;
        check_tick(ticks[right])?;
        if left < right {
            check_tick(ticks[left])?;
            left += 1;
        }
    }

    let avg_deltas_replayed = if total_seeks == 0 {
        0.0
    } else {
        total_replayed as f64 / total_seeks as f64
    };
    Ok(SeekParitySummary {
        ticks_verified: ticks.len(),
        max_keyframe_probes: max_probes,
        avg_deltas_replayed,
        all_exact_matches: true,
    })
}
