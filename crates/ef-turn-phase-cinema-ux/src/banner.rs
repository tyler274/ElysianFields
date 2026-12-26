//! Deterministic timed turn & phase transition cinema banners with `reduced_motion` support.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::flight::{BPS_SCALE, ease_out_cubic_bps};

/// Maximum retained completed/skipped banners in the audit history ring.
pub const MAX_BANNER_HISTORY: usize = 32;

/// Semantic banner types for MTG Arena-style turn and dramatic moment transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BannerKind {
    YourTurn {
        turn_number: u32,
    },
    PlayerTurn {
        player_name: String,
        turn_number: u32,
    },
    CombatPhase,
    TriggeredAbility {
        source_name: String,
    },
    CommanderCast {
        commander_name: String,
        cast_count: u32,
    },
    BossPhaseTransition {
        phase_number: u8,
        boss_name: String,
    },
    RaccoonBetrayal {
        traitor_name: String,
    },
}

impl BannerKind {
    /// Headline string displayed prominently in the banner ribbon.
    #[must_use]
    pub fn headline(&self) -> String {
        match self {
            Self::YourTurn { turn_number } => format!("YOUR TURN — TURN {turn_number}"),
            Self::PlayerTurn { player_name, .. } => format!("{player_name}'s TURN"),
            Self::CombatPhase => "COMBAT PHASE".to_owned(),
            Self::TriggeredAbility { .. } => "TRIGGERED ABILITY".to_owned(),
            Self::CommanderCast { .. } => "COMMANDER CAST!".to_owned(),
            Self::BossPhaseTransition { .. } => "BOSS PHASE TRANSITION".to_owned(),
            Self::RaccoonBetrayal { .. } => "RACCOON BETRAYAL!".to_owned(),
        }
    }

    /// Secondary descriptive caption under the banner headline.
    #[must_use]
    pub fn subtitle(&self) -> String {
        match self {
            Self::YourTurn { .. } => "Priority begins at your upkeep".to_owned(),
            Self::PlayerTurn { turn_number, .. } => format!("Turn {turn_number}"),
            Self::CombatPhase => "Declare attackers and blockers".to_owned(),
            Self::TriggeredAbility { source_name } => source_name.clone(),
            Self::CommanderCast {
                commander_name,
                cast_count,
            } => format!("{commander_name} (Cast #{cast_count})"),
            Self::BossPhaseTransition {
                phase_number,
                boss_name,
            } => format!("{boss_name} enters Phase {phase_number}"),
            Self::RaccoonBetrayal { traitor_name } => {
                format!("{traitor_name} switched allegiance!")
            }
        }
    }

    /// Display priority (higher values jump ahead of lower values in the pending queue).
    #[must_use]
    pub const fn priority(&self) -> u8 {
        match self {
            Self::TriggeredAbility { .. } => 20,
            Self::CombatPhase => 40,
            Self::YourTurn { .. } | Self::PlayerTurn { .. } => 60,
            Self::CommanderCast { .. } => 80,
            Self::BossPhaseTransition { .. } => 90,
            Self::RaccoonBetrayal { .. } => 100,
        }
    }

    /// Default enter / hold / exit timing triad in milliseconds.
    #[must_use]
    pub const fn default_timings_ms(&self) -> (u64, u64, u64) {
        match self {
            Self::TriggeredAbility { .. } => (160, 800, 160),
            Self::CombatPhase => (180, 900, 220),
            Self::YourTurn { .. } | Self::PlayerTurn { .. } => (220, 1_100, 260),
            Self::CommanderCast { .. } => (240, 1_300, 280),
            Self::BossPhaseTransition { .. } => (280, 1_600, 320),
            Self::RaccoonBetrayal { .. } => (260, 1_700, 340),
        }
    }
}

/// Lifecycle phase of a `CinemaBanner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BannerVisualState {
    Pending,
    Entering,
    Holding,
    Exiting,
    Completed,
    Skipped,
}

/// A single timed cinema banner instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CinemaBanner {
    pub id: u64,
    pub kind: BannerKind,
    pub headline: String,
    pub subtitle: String,
    pub priority: u8,
    pub enter_ms: u64,
    pub hold_ms: u64,
    pub exit_ms: u64,
    pub elapsed_ms: u64,
    pub state: BannerVisualState,
    pub opacity_bps: u32,
    pub scale_bps: u32,
    pub instant_skipped: bool,
}

impl CinemaBanner {
    /// Builds a new banner with default timings for `kind`.
    #[must_use]
    pub fn new(id: u64, kind: BannerKind) -> Self {
        let (enter_ms, hold_ms, exit_ms) = kind.default_timings_ms();
        let headline = kind.headline();
        let subtitle = kind.subtitle();
        let priority = kind.priority();
        Self {
            id,
            kind,
            headline,
            subtitle,
            priority,
            enter_ms,
            hold_ms,
            exit_ms,
            elapsed_ms: 0,
            state: BannerVisualState::Pending,
            opacity_bps: 0,
            scale_bps: 8_500,
            instant_skipped: false,
        }
    }

    /// Total nominal duration (`enter + hold + exit`) in milliseconds.
    #[must_use]
    pub const fn total_duration_ms(&self) -> u64 {
        self.enter_ms
            .saturating_add(self.hold_ms)
            .saturating_add(self.exit_ms)
    }

    /// Overall normalized progress (`0..=10_000` bps).
    #[must_use]
    pub fn progress_bps(&self) -> u32 {
        let total = self.total_duration_ms();
        if total == 0 {
            return BPS_SCALE;
        }
        let ratio =
            (u128::from(self.elapsed_ms.min(total)) * u128::from(BPS_SCALE)) / u128::from(total);
        u32::try_from(ratio).unwrap_or(BPS_SCALE)
    }

    /// Immediately completes the banner in `0 ms` for `reduced_motion` or manual skip.
    pub fn skip_immediately(&mut self) {
        self.enter_ms = 0;
        self.hold_ms = 0;
        self.exit_ms = 0;
        self.elapsed_ms = 0;
        self.opacity_bps = BPS_SCALE;
        self.scale_bps = BPS_SCALE;
        self.state = BannerVisualState::Skipped;
        self.instant_skipped = true;
    }

    /// Advances the banner timeline by `delta_ms`, returning `true` when finished.
    pub fn advance(&mut self, delta_ms: u64) -> bool {
        if matches!(
            self.state,
            BannerVisualState::Completed | BannerVisualState::Skipped
        ) {
            return true;
        }
        let total = self.total_duration_ms();
        if total == 0 {
            self.state = BannerVisualState::Completed;
            self.opacity_bps = BPS_SCALE;
            self.scale_bps = BPS_SCALE;
            return true;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms).min(total);
        let enter_end = self.enter_ms;
        let hold_end = self.enter_ms.saturating_add(self.hold_ms);

        if self.elapsed_ms < enter_end {
            self.state = BannerVisualState::Entering;
            let raw_t = ratio_bps(self.elapsed_ms, self.enter_ms);
            let eased = ease_out_cubic_bps(raw_t);
            self.opacity_bps = eased;
            self.scale_bps = 8_500 + ((1_500_u64 * u64::from(eased)) / u64::from(BPS_SCALE)) as u32;
            false
        } else if self.elapsed_ms < hold_end {
            self.state = BannerVisualState::Holding;
            self.opacity_bps = BPS_SCALE;
            self.scale_bps = BPS_SCALE;
            false
        } else if self.elapsed_ms < total {
            self.state = BannerVisualState::Exiting;
            let exit_elapsed = self.elapsed_ms.saturating_sub(hold_end);
            let raw_t = ratio_bps(exit_elapsed, self.exit_ms);
            let eased = ease_out_cubic_bps(raw_t);
            self.opacity_bps = BPS_SCALE.saturating_sub(eased);
            self.scale_bps =
                BPS_SCALE + ((400_u64 * u64::from(eased)) / u64::from(BPS_SCALE)) as u32;
            false
        } else {
            self.state = BannerVisualState::Completed;
            self.opacity_bps = 0;
            self.scale_bps = BPS_SCALE;
            true
        }
    }
}

fn ratio_bps(numerator: u64, denominator: u64) -> u32 {
    if denominator == 0 {
        return BPS_SCALE;
    }
    let scaled =
        (u128::from(numerator.min(denominator)) * u128::from(BPS_SCALE)) / u128::from(denominator);
    u32::try_from(scaled).unwrap_or(BPS_SCALE)
}

/// Priority-ordered queue driving cinema transition banners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BannerQueue {
    pub next_id: u64,
    pub reduced_motion: bool,
    pub active: Option<CinemaBanner>,
    pub queue: VecDeque<CinemaBanner>,
    pub history: Vec<CinemaBanner>,
}

impl Default for BannerQueue {
    fn default() -> Self {
        Self::new(false)
    }
}

impl BannerQueue {
    /// Creates a new empty banner queue.
    #[must_use]
    pub fn new(reduced_motion: bool) -> Self {
        Self {
            next_id: 1,
            reduced_motion,
            active: None,
            queue: VecDeque::new(),
            history: Vec::new(),
        }
    }

    /// Enables or disables `reduced_motion`. Enabling immediately skips active and queued banners.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        if enabled {
            if let Some(mut active) = self.active.take() {
                active.skip_immediately();
                self.push_history(active);
            }
            while let Some(mut pending) = self.queue.pop_front() {
                pending.skip_immediately();
                self.push_history(pending);
            }
        }
    }

    /// Enqueues a banner. Under `reduced_motion`, it resolves instantly in `0 ms` to history.
    pub fn enqueue(&mut self, kind: BannerKind) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let mut banner = CinemaBanner::new(id, kind);

        if self.reduced_motion {
            banner.skip_immediately();
            self.push_history(banner);
            return id;
        }

        if self.active.is_none() {
            banner.state = BannerVisualState::Entering;
            self.active = Some(banner);
        } else {
            let insert_at = self
                .queue
                .iter()
                .position(|existing| banner.priority > existing.priority)
                .unwrap_or(self.queue.len());
            self.queue.insert(insert_at, banner);
        }
        id
    }

    /// Advances the active banner by `delta_ms`, promoting queued banners as needed.
    ///
    /// Returns the IDs of banners that finished or were skipped during this tick.
    pub fn tick(&mut self, delta_ms: u64) -> Vec<u64> {
        let mut finished = Vec::new();

        if self.reduced_motion {
            if let Some(mut active) = self.active.take() {
                active.skip_immediately();
                finished.push(active.id);
                self.push_history(active);
            }
            while let Some(mut pending) = self.queue.pop_front() {
                pending.skip_immediately();
                finished.push(pending.id);
                self.push_history(pending);
            }
            return finished;
        }

        let mut remaining_ms = delta_ms;
        loop {
            let Some(mut active) = self.active.take() else {
                if let Some(mut next) = self.queue.pop_front() {
                    next.state = BannerVisualState::Entering;
                    self.active = Some(next);
                    continue;
                }
                break;
            };

            let time_left = active.total_duration_ms().saturating_sub(active.elapsed_ms);
            let step = remaining_ms.min(time_left);
            let done = active.advance(step);
            if done {
                remaining_ms = remaining_ms.saturating_sub(step);
                finished.push(active.id);
                self.push_history(active);
                if let Some(mut next) = self.queue.pop_front() {
                    next.state = BannerVisualState::Entering;
                    self.active = Some(next);
                    if remaining_ms > 0 {
                        continue;
                    }
                }
                break;
            }
            self.active = Some(active);
            break;
        }

        finished
    }

    /// Manually skips the currently active banner and promotes the next queued banner.
    pub fn skip_active(&mut self) -> Option<u64> {
        let mut active = self.active.take()?;
        let id = active.id;
        active.skip_immediately();
        self.push_history(active);
        if let Some(mut next) = self.queue.pop_front() {
            if self.reduced_motion {
                next.skip_immediately();
                self.push_history(next);
            } else {
                next.state = BannerVisualState::Entering;
                self.active = Some(next);
            }
        }
        Some(id)
    }

    /// Currently displaying banner, if any.
    #[must_use]
    pub fn active_banner(&self) -> Option<&CinemaBanner> {
        self.active.as_ref()
    }

    /// Number of banners waiting behind the active banner.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }

    fn push_history(&mut self, banner: CinemaBanner) {
        self.history.push(banner);
        if self.history.len() > MAX_BANNER_HISTORY {
            let overflow = self.history.len() - MAX_BANNER_HISTORY;
            let _ = self.history.drain(0..overflow);
        }
    }
}
