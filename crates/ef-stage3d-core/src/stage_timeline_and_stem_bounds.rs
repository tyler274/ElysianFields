//! Pure-integer monotonic stage cue timestamp ordering
//! (`start_ms <= end_ms`, `next.start_ms >= prev.start_ms`), concurrent stem
//! gain basis-point clamping (`0..=10_000`), and active-stem polyphony cap
//! clamping (`<= MAX_ACTIVE_STEMS`) for `ef-stage3d-core`.

/// Minimum allowed stem gain in basis points.
pub const MIN_STEM_GAIN_BPS: u16 = 0;

/// Maximum allowed stem gain in basis points (`100.00%`).
pub const MAX_STEM_GAIN_BPS: u16 = 10_000;

/// Default stem playback gain in basis points (`80.00%`).
pub const DEFAULT_STEM_GAIN_BPS: u16 = 8_000;

/// Minimum allowed active-stem polyphony cap.
pub const MIN_ACTIVE_STEM_CAP: u16 = 1;

/// Maximum allowed concurrent active stems.
pub const MAX_ACTIVE_STEMS: u16 = 16;

/// Number of unconditional Kani proof harnesses in this module.
pub const STAGE3D_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Inclusive/exclusive millisecond window for a single Stage3D timeline cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageCueWindow {
    /// Cue start time in milliseconds.
    pub start_ms: u64,
    /// Cue end time in milliseconds (`>= start_ms`).
    pub end_ms: u64,
}

impl StageCueWindow {
    /// Checked cue duration (`end_ms - start_ms`), or `None` if inverted.
    #[must_use]
    pub const fn duration_ms(self) -> Option<u64> {
        self.end_ms.checked_sub(self.start_ms)
    }
}

/// Errors returned by bounded Stage3D timeline or stem-polyphony validators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageTimelineBoundsError {
    /// Cue window violated `start_ms <= end_ms`.
    InvertedCueWindow {
        /// Window start timestamp.
        start_ms: u64,
        /// Window end timestamp (`< start_ms`).
        end_ms: u64,
    },
    /// Consecutive cue violated `next.start_ms >= prev.start_ms`.
    NonMonotonicCueStart {
        /// Previous cue start timestamp.
        prev_start_ms: u64,
        /// Regressing next cue start timestamp.
        next_start_ms: u64,
    },
    /// Acquiring a stem would exceed the active polyphony cap.
    StemPolyphonyExceeded {
        /// Current active stem count.
        active: u16,
        /// Effective clamped cap.
        cap: u16,
    },
    /// Releasing a stem when zero stems are active.
    StemReleaseUnderflow,
}

/// Validates a single cue window (`start_ms <= end_ms`), returning duration.
///
/// # Errors
///
/// Returns [`StageTimelineBoundsError::InvertedCueWindow`] when
/// `start_ms > end_ms`.
pub const fn validate_cue_window_pure(
    window: StageCueWindow,
) -> Result<u64, StageTimelineBoundsError> {
    match window.duration_ms() {
        Some(duration) => Ok(duration),
        None => Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: window.start_ms,
            end_ms: window.end_ms,
        }),
    }
}

/// Validates both cue windows and monotonic start progression
/// (`next.start_ms >= prev.start_ms`).
///
/// # Errors
///
/// Returns [`StageTimelineBoundsError::InvertedCueWindow`] if either window is
/// inverted, or [`StageTimelineBoundsError::NonMonotonicCueStart`] if
/// `next.start_ms < prev.start_ms`.
pub const fn validate_cue_pair_monotonic_pure(
    prev: StageCueWindow,
    next: StageCueWindow,
) -> Result<u64, StageTimelineBoundsError> {
    if let Err(err) = validate_cue_window_pure(prev) {
        return Err(err);
    }
    let next_dur = match validate_cue_window_pure(next) {
        Ok(d) => d,
        Err(err) => return Err(err),
    };
    if next.start_ms < prev.start_ms {
        return Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: prev.start_ms,
            next_start_ms: next.start_ms,
        });
    }
    Ok(next_dur)
}

/// Validates an ordered slice of Stage3D cue windows.
///
/// # Errors
///
/// Returns [`StageTimelineBoundsError`] on the first inverted window or
/// non-monotonic start timestamp.
pub fn validate_cue_timeline_slice(
    cues: &[StageCueWindow],
) -> Result<usize, StageTimelineBoundsError> {
    let Some((first, rest)) = cues.split_first() else {
        return Ok(0);
    };
    let _ = validate_cue_window_pure(*first)?;
    let mut prev = *first;
    for &next in rest {
        let _ = validate_cue_pair_monotonic_pure(prev, next)?;
        prev = next;
    }
    Ok(cues.len())
}

/// Clamps a concurrent stem gain into `[MIN_STEM_GAIN_BPS, MAX_STEM_GAIN_BPS]`.
#[must_use]
pub const fn clamp_stem_gain_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > MAX_STEM_GAIN_BPS {
        MAX_STEM_GAIN_BPS
    } else {
        raw_bps
    }
}

/// Clamps an active-stem polyphony cap into
/// `[MIN_ACTIVE_STEM_CAP, MAX_ACTIVE_STEMS]`.
#[must_use]
pub const fn clamp_active_stem_cap_pure(raw_cap: u16) -> u16 {
    if raw_cap < MIN_ACTIVE_STEM_CAP {
        MIN_ACTIVE_STEM_CAP
    } else if raw_cap > MAX_ACTIVE_STEMS {
        MAX_ACTIVE_STEMS
    } else {
        raw_cap
    }
}

/// Bounded active-stem polyphony tracker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemPolyphonyState {
    /// Currently active stems (`<= cap`).
    pub active: u16,
    /// Clamped maximum concurrent stems (`1..=MAX_ACTIVE_STEMS`).
    pub cap: u16,
}

impl StemPolyphonyState {
    /// Creates an empty tracker with a clamped polyphony cap.
    #[must_use]
    pub const fn new(raw_cap: u16) -> Self {
        Self {
            active: 0,
            cap: clamp_active_stem_cap_pure(raw_cap),
        }
    }

    /// Acquires one stem slot, failing closed when `active >= eff_cap`.
    ///
    /// # Errors
    ///
    /// Returns [`StageTimelineBoundsError::StemPolyphonyExceeded`] when no
    /// headroom remains.
    pub const fn acquire_one_checked(self) -> Result<Self, StageTimelineBoundsError> {
        let eff_cap = clamp_active_stem_cap_pure(self.cap);
        if self.active >= eff_cap {
            return Err(StageTimelineBoundsError::StemPolyphonyExceeded {
                active: self.active,
                cap: eff_cap,
            });
        }
        Ok(Self {
            active: self.active + 1,
            cap: eff_cap,
        })
    }

    /// Releases one active stem slot, failing closed when `active == 0`.
    ///
    /// # Errors
    ///
    /// Returns [`StageTimelineBoundsError::StemReleaseUnderflow`] when zero
    /// stems are active.
    pub const fn release_one_checked(self) -> Result<Self, StageTimelineBoundsError> {
        let eff_cap = clamp_active_stem_cap_pure(self.cap);
        if self.active == 0 {
            return Err(StageTimelineBoundsError::StemReleaseUnderflow);
        }
        Ok(Self {
            active: self.active - 1,
            cap: eff_cap,
        })
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_stage_cue_window_and_timeline_monotonic() {
        let prev = StageCueWindow {
            start_ms: kani::any(),
            end_ms: kani::any(),
        };
        let next = StageCueWindow {
            start_ms: kani::any(),
            end_ms: kani::any(),
        };

        match validate_cue_window_pure(prev) {
            Ok(dur) => {
                assert!(prev.start_ms <= prev.end_ms);
                assert_eq!(dur, prev.end_ms - prev.start_ms);
            }
            Err(StageTimelineBoundsError::InvertedCueWindow { start_ms, end_ms }) => {
                assert_eq!(start_ms, prev.start_ms);
                assert_eq!(end_ms, prev.end_ms);
                assert!(prev.start_ms > prev.end_ms);
            }
            Err(_) => unreachable!(),
        }

        match validate_cue_pair_monotonic_pure(prev, next) {
            Ok(next_dur) => {
                assert!(prev.start_ms <= prev.end_ms);
                assert!(next.start_ms <= next.end_ms);
                assert!(next.start_ms >= prev.start_ms);
                assert_eq!(next_dur, next.end_ms - next.start_ms);
            }
            Err(StageTimelineBoundsError::InvertedCueWindow { .. }) => {
                assert!(prev.start_ms > prev.end_ms || next.start_ms > next.end_ms);
            }
            Err(StageTimelineBoundsError::NonMonotonicCueStart {
                prev_start_ms,
                next_start_ms,
            }) => {
                assert!(prev.start_ms <= prev.end_ms);
                assert!(next.start_ms <= next.end_ms);
                assert_eq!(prev_start_ms, prev.start_ms);
                assert_eq!(next_start_ms, next.start_ms);
                assert!(next.start_ms < prev.start_ms);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_stem_gain_clamp_and_polyphony_cap_bounds() {
        let raw_bps: u16 = kani::any();
        let clamped_bps = clamp_stem_gain_bps_pure(raw_bps);
        assert!(clamped_bps <= MAX_STEM_GAIN_BPS);
        assert_eq!(clamp_stem_gain_bps_pure(clamped_bps), clamped_bps);

        let raw_cap: u16 = kani::any();
        let active: u16 = kani::any();
        let eff_cap = clamp_active_stem_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_ACTIVE_STEM_CAP);
        assert!(eff_cap <= MAX_ACTIVE_STEMS);
        assert_eq!(clamp_active_stem_cap_pure(eff_cap), eff_cap);

        let state = StemPolyphonyState {
            active,
            cap: raw_cap,
        };
        match state.acquire_one_checked() {
            Ok(next) => {
                assert!(active < eff_cap);
                assert_eq!(next.active, active + 1);
                assert!(next.active <= eff_cap);
                assert_eq!(next.cap, eff_cap);
            }
            Err(StageTimelineBoundsError::StemPolyphonyExceeded {
                active: err_active,
                cap: err_cap,
            }) => {
                assert_eq!(err_active, active);
                assert_eq!(err_cap, eff_cap);
                assert!(active >= eff_cap);
            }
            Err(_) => unreachable!(),
        }

        match state.release_one_checked() {
            Ok(next) => {
                assert!(active > 0);
                assert_eq!(next.active + 1, active);
                assert_eq!(next.cap, eff_cap);
            }
            Err(StageTimelineBoundsError::StemReleaseUnderflow) => assert_eq!(active, 0),
            Err(_) => unreachable!(),
        }
    }
}
