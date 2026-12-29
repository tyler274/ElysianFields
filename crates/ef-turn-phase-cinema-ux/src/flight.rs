//! Pure-integer `0..=10_000` bps ease-out-cubic card-flight tweens and trigger popout strip.

use serde::{Deserialize, Serialize};

use crate::error::CinemaUxError;
use crate::phase_rail::SeatId;

/// Basis-point scale constant (`10_000` = 100.00%).
pub const BPS_SCALE: u32 = 10_000;

/// Canonical normalized viewport coordinate in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenPoint {
    pub x_bps: i32,
    pub y_bps: i32,
}

impl ScreenPoint {
    /// Creates a new normalized viewport coordinate.
    #[must_use]
    pub const fn new(x_bps: i32, y_bps: i32) -> Self {
        Self { x_bps, y_bps }
    }
}

/// Supported card zone-transition trajectories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlightKind {
    LibraryToHand,
    HandToStack,
    StackToBattlefield,
    BattlefieldToGraveyard,
    CommandZoneToStack,
    GraveyardToCommandZone,
}

impl FlightKind {
    /// All six supported zone-to-zone card flight kinds.
    pub const ALL: [Self; 6] = [
        Self::LibraryToHand,
        Self::HandToStack,
        Self::StackToBattlefield,
        Self::BattlefieldToGraveyard,
        Self::CommandZoneToStack,
        Self::GraveyardToCommandZone,
    ];

    /// Default duration in milliseconds.
    #[must_use]
    pub const fn default_duration_ms(self) -> u64 {
        match self {
            Self::LibraryToHand => 380,
            Self::HandToStack => 320,
            Self::StackToBattlefield => 420,
            Self::BattlefieldToGraveyard => 450,
            Self::CommandZoneToStack => 500,
            Self::GraveyardToCommandZone => 520,
        }
    }

    /// Default upward parabolic arc loft in basis points (`y_bps` subtracted at mid-flight).
    #[must_use]
    pub const fn default_arc_height_bps(self) -> i32 {
        match self {
            Self::LibraryToHand => 900,
            Self::HandToStack => 1_100,
            Self::StackToBattlefield => 750,
            Self::BattlefieldToGraveyard => 600,
            Self::CommandZoneToStack => 1_400,
            Self::GraveyardToCommandZone => 1_300,
        }
    }

    /// Default `(start_scale_bps, end_scale_bps)`.
    #[must_use]
    pub const fn default_scale_range_bps(self) -> (u32, u32) {
        match self {
            Self::LibraryToHand => (6_500, 10_000),
            Self::HandToStack => (10_000, 9_200),
            Self::StackToBattlefield => (9_200, 7_600),
            Self::BattlefieldToGraveyard => (7_600, 6_000),
            Self::CommandZoneToStack => (8_200, 10_500),
            Self::GraveyardToCommandZone => (6_000, 8_200),
        }
    }
}

/// Default viewport start/end anchor coordinates (`0..=10_000` bps) for each flight kind.
#[must_use]
pub const fn default_zone_endpoints(kind: FlightKind) -> (ScreenPoint, ScreenPoint) {
    match kind {
        FlightKind::LibraryToHand => (
            ScreenPoint::new(8_900, 7_900),
            ScreenPoint::new(5_000, 8_800),
        ),
        FlightKind::HandToStack => (
            ScreenPoint::new(5_000, 8_800),
            ScreenPoint::new(7_600, 4_600),
        ),
        FlightKind::StackToBattlefield => (
            ScreenPoint::new(7_600, 4_600),
            ScreenPoint::new(5_000, 5_800),
        ),
        FlightKind::BattlefieldToGraveyard => (
            ScreenPoint::new(5_000, 5_800),
            ScreenPoint::new(9_100, 6_600),
        ),
        FlightKind::CommandZoneToStack => (
            ScreenPoint::new(1_100, 7_600),
            ScreenPoint::new(7_600, 4_600),
        ),
        FlightKind::GraveyardToCommandZone => (
            ScreenPoint::new(9_100, 6_600),
            ScreenPoint::new(1_100, 7_600),
        ),
    }
}

/// Pure-integer ease-out-cubic curve mapped onto `0..=10_000` basis points.
///
/// Exact identity: `10_000 - round((10_000 - t)^3 / 10_000^2)`.
/// Guaranteed monotonic across `0..=10_000` with `f(0) = 0`, `f(5_000) = 8_750`,
/// and `f(10_000) = 10_000`.
#[must_use]
pub const fn ease_out_cubic_bps(t_bps: u32) -> u32 {
    let clamped = if t_bps > BPS_SCALE { BPS_SCALE } else { t_bps } as u64;
    let inv = (BPS_SCALE as u64) - clamped;
    let inv_cubed = inv * inv * inv;
    let remainder = (inv_cubed + 50_000_000) / 100_000_000;
    ((BPS_SCALE as u64) - remainder) as u32
}

/// Linear integer interpolation between `a` and `b` using `t_bps` in `0..=10_000`.
#[must_use]
pub const fn lerp_i32_bps(a: i32, b: i32, t_bps: u32) -> i32 {
    let clamped = if t_bps > BPS_SCALE { BPS_SCALE } else { t_bps } as i64;
    let diff = (b as i64) - (a as i64);
    (a as i64 + (diff * clamped) / (BPS_SCALE as i64)) as i32
}

/// Linear integer interpolation between `a` and `b` using `t_bps` in `0..=10_000`.
#[must_use]
pub const fn lerp_u32_bps(a: u32, b: u32, t_bps: u32) -> u32 {
    let clamped = if t_bps > BPS_SCALE { BPS_SCALE } else { t_bps } as i64;
    let diff = (b as i64) - (a as i64);
    let result = (a as i64) + (diff * clamped) / (BPS_SCALE as i64);
    if result < 0 { 0 } else { result as u32 }
}

/// Parabolic arc loft (`0` at `t=0` and `t=10_000`, `arc_height_bps` at `t=5_000`).
#[must_use]
pub const fn parabolic_arc_loft_bps(t_bps: u32, arc_height_bps: i32) -> i32 {
    let clamped = if t_bps > BPS_SCALE { BPS_SCALE } else { t_bps } as i64;
    let factor = 4_i64 * clamped * ((BPS_SCALE as i64) - clamped);
    let denom = (BPS_SCALE as i64) * (BPS_SCALE as i64);
    ((factor * (arc_height_bps as i64)) / denom) as i32
}

/// Deterministic animated card flight interpolating along a parabolic cubic-eased arc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFlightTween {
    pub id: u64,
    pub card_id: String,
    pub card_name: String,
    pub owner_seat: SeatId,
    pub kind: FlightKind,
    pub start: ScreenPoint,
    pub end: ScreenPoint,
    pub arc_height_bps: i32,
    pub duration_ms: u64,
    pub elapsed_ms: u64,
    pub scale_start_bps: u32,
    pub scale_end_bps: u32,
    pub current_pos: ScreenPoint,
    pub current_scale_bps: u32,
    pub progress_bps: u32,
    pub eased_bps: u32,
    pub completed: bool,
}

impl CardFlightTween {
    /// Creates a new card flight tween positioned at its start point.
    #[must_use]
    pub fn new(
        id: u64,
        card_id: String,
        card_name: String,
        owner_seat: SeatId,
        kind: FlightKind,
        endpoints: (ScreenPoint, ScreenPoint),
        duration_ms: u64,
    ) -> Self {
        let (start, end) = endpoints;
        let (scale_start_bps, scale_end_bps) = kind.default_scale_range_bps();
        Self {
            id,
            card_id,
            card_name,
            owner_seat,
            kind,
            start,
            end,
            arc_height_bps: kind.default_arc_height_bps(),
            duration_ms,
            elapsed_ms: 0,
            scale_start_bps,
            scale_end_bps,
            current_pos: start,
            current_scale_bps: scale_start_bps,
            progress_bps: 0,
            eased_bps: 0,
            completed: false,
        }
    }

    /// Evaluates the interpolated position, scale, and eased progress at `progress_bps`.
    #[must_use]
    pub const fn sample_at_bps(&self, progress_bps: u32) -> (ScreenPoint, u32, u32) {
        let clamped = if progress_bps > BPS_SCALE {
            BPS_SCALE
        } else {
            progress_bps
        };
        let eased = ease_out_cubic_bps(clamped);
        let x = lerp_i32_bps(self.start.x_bps, self.end.x_bps, eased);
        let base_y = lerp_i32_bps(self.start.y_bps, self.end.y_bps, eased);
        let loft = parabolic_arc_loft_bps(clamped, self.arc_height_bps);
        let scale = lerp_u32_bps(self.scale_start_bps, self.scale_end_bps, eased);
        (
            ScreenPoint::new(x, base_y.saturating_sub(loft)),
            scale,
            eased,
        )
    }

    /// Advances the tween by `delta_ms`, returning `true` once it reaches its end point.
    pub fn advance(&mut self, delta_ms: u64) -> bool {
        if self.completed {
            return true;
        }
        if self.duration_ms == 0 {
            self.elapsed_ms = 0;
            self.progress_bps = BPS_SCALE;
            self.eased_bps = BPS_SCALE;
            self.current_pos = self.end;
            self.current_scale_bps = self.scale_end_bps;
            self.completed = true;
            return true;
        }
        self.elapsed_ms = self
            .elapsed_ms
            .saturating_add(delta_ms)
            .min(self.duration_ms);
        let ratio =
            (u128::from(self.elapsed_ms) * u128::from(BPS_SCALE)) / u128::from(self.duration_ms);
        let progress = u32::try_from(ratio).unwrap_or(BPS_SCALE);
        let (pos, scale, eased) = self.sample_at_bps(progress);
        self.progress_bps = progress;
        self.eased_bps = eased;
        self.current_pos = pos;
        self.current_scale_bps = scale;
        if self.elapsed_ms >= self.duration_ms {
            self.current_pos = self.end;
            self.current_scale_bps = self.scale_end_bps;
            self.progress_bps = BPS_SCALE;
            self.eased_bps = BPS_SCALE;
            self.completed = true;
        }
        self.completed
    }
}

/// Floating strip notification anchored near the stack for triggered abilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggeredAbilityPopout {
    pub id: u64,
    pub source_card_id: String,
    pub source_name: String,
    pub controller_seat: SeatId,
    pub summary_text: String,
    pub stack_slot: usize,
    pub duration_ms: u64,
    pub elapsed_ms: u64,
    pub opacity_bps: u32,
    pub slide_offset_bps: i32,
    pub completed: bool,
}

impl TriggeredAbilityPopout {
    /// Creates a new floating triggered-ability popout strip entry.
    #[must_use]
    pub fn new(
        id: u64,
        source_card_id: String,
        source_name: String,
        controller_seat: SeatId,
        summary_text: String,
        stack_slot: usize,
        duration_ms: u64,
    ) -> Self {
        Self {
            id,
            source_card_id,
            source_name,
            controller_seat,
            summary_text,
            stack_slot,
            duration_ms,
            elapsed_ms: 0,
            opacity_bps: 0,
            slide_offset_bps: 1_200,
            completed: false,
        }
    }

    /// Advances the popout strip entry by `delta_ms`, returning `true` when expired.
    pub fn advance(&mut self, delta_ms: u64) -> bool {
        if self.completed {
            return true;
        }
        if self.duration_ms == 0 {
            self.opacity_bps = BPS_SCALE;
            self.slide_offset_bps = 0;
            self.completed = true;
            return true;
        }
        self.elapsed_ms = self
            .elapsed_ms
            .saturating_add(delta_ms)
            .min(self.duration_ms);
        let progress = u32::try_from(
            (u128::from(self.elapsed_ms) * u128::from(BPS_SCALE)) / u128::from(self.duration_ms),
        )
        .unwrap_or(BPS_SCALE);

        if progress < 2_000 {
            let enter_t = progress * 5;
            let eased = ease_out_cubic_bps(enter_t);
            self.opacity_bps = eased;
            self.slide_offset_bps = lerp_i32_bps(1_200, 0, eased);
        } else if progress < 8_000 {
            self.opacity_bps = BPS_SCALE;
            self.slide_offset_bps = 0;
        } else {
            let exit_t = (progress - 8_000) * 5;
            let eased = ease_out_cubic_bps(exit_t);
            self.opacity_bps = BPS_SCALE.saturating_sub(eased);
            self.slide_offset_bps = lerp_i32_bps(0, -600, eased);
        }

        if self.elapsed_ms >= self.duration_ms {
            self.opacity_bps = 0;
            self.completed = true;
        }
        self.completed
    }
}

/// Manages active card-flight tweens and floating triggered-ability popouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightAndPopoutTrack {
    pub next_flight_id: u64,
    pub next_popout_id: u64,
    pub reduced_motion: bool,
    pub flights: Vec<CardFlightTween>,
    pub popouts: Vec<TriggeredAbilityPopout>,
    pub completed_flights_count: u64,
    pub completed_popouts_count: u64,
}

impl Default for FlightAndPopoutTrack {
    fn default() -> Self {
        Self::new(false)
    }
}

impl FlightAndPopoutTrack {
    /// Creates an empty motion & trigger-popout track.
    #[must_use]
    pub fn new(reduced_motion: bool) -> Self {
        Self {
            next_flight_id: 1,
            next_popout_id: 1,
            reduced_motion,
            flights: Vec::new(),
            popouts: Vec::new(),
            completed_flights_count: 0,
            completed_popouts_count: 0,
        }
    }

    /// Updates `reduced_motion`. Enabling completes and clears any active flights and popouts immediately.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        if enabled {
            let cleared_flights = u64::try_from(self.flights.len()).unwrap_or(u64::MAX);
            self.flights.clear();
            self.completed_flights_count =
                self.completed_flights_count.saturating_add(cleared_flights);

            let cleared_popouts = u64::try_from(self.popouts.len()).unwrap_or(u64::MAX);
            self.popouts.clear();
            self.completed_popouts_count =
                self.completed_popouts_count.saturating_add(cleared_popouts);
        }
    }

    /// Spawns a card-flight tween using the canonical anchor points and duration for `kind`.
    pub fn spawn_flight(
        &mut self,
        card_id: impl Into<String>,
        card_name: impl Into<String>,
        owner_seat: SeatId,
        kind: FlightKind,
    ) -> u64 {
        let (start, end) = default_zone_endpoints(kind);
        let id = self.next_flight_id;
        self.next_flight_id = self.next_flight_id.saturating_add(1);
        if self.reduced_motion {
            self.completed_flights_count = self.completed_flights_count.saturating_add(1);
            return id;
        }
        let tween = CardFlightTween::new(
            id,
            card_id.into(),
            card_name.into(),
            owner_seat,
            kind,
            (start, end),
            kind.default_duration_ms(),
        );
        self.flights.push(tween);
        id
    }

    /// Spawns a card-flight tween with explicit endpoints and duration validation.
    pub fn spawn_flight_with_points(
        &mut self,
        card_id: impl Into<String>,
        card_name: impl Into<String>,
        owner_seat: SeatId,
        kind: FlightKind,
        endpoints: (ScreenPoint, ScreenPoint),
        duration_ms: u64,
    ) -> Result<u64, CinemaUxError> {
        if duration_ms == 0 && !self.reduced_motion {
            return Err(CinemaUxError::ZeroFlightDuration);
        }
        let id = self.next_flight_id;
        self.next_flight_id = self.next_flight_id.saturating_add(1);
        if self.reduced_motion {
            self.completed_flights_count = self.completed_flights_count.saturating_add(1);
            return Ok(id);
        }
        let tween = CardFlightTween::new(
            id,
            card_id.into(),
            card_name.into(),
            owner_seat,
            kind,
            endpoints,
            duration_ms,
        );
        self.flights.push(tween);
        Ok(id)
    }

    /// Spawns a floating triggered-ability popout strip entry.
    pub fn spawn_trigger_popout(
        &mut self,
        source_card_id: impl Into<String>,
        source_name: impl Into<String>,
        controller_seat: SeatId,
        summary_text: impl Into<String>,
        stack_slot: usize,
        duration_ms: u64,
    ) -> Result<u64, CinemaUxError> {
        if duration_ms == 0 && !self.reduced_motion {
            return Err(CinemaUxError::ZeroPopoutDuration);
        }
        let id = self.next_popout_id;
        self.next_popout_id = self.next_popout_id.saturating_add(1);
        if self.reduced_motion {
            self.completed_popouts_count = self.completed_popouts_count.saturating_add(1);
            return Ok(id);
        }
        let popout = TriggeredAbilityPopout::new(
            id,
            source_card_id.into(),
            source_name.into(),
            controller_seat,
            summary_text.into(),
            stack_slot,
            duration_ms,
        );
        self.popouts.push(popout);
        Ok(id)
    }

    /// Advances all active flights and popouts by `delta_ms`, pruning completed items.
    ///
    /// Returns `(completed_flight_ids, completed_popout_ids)`.
    pub fn tick(&mut self, delta_ms: u64) -> (Vec<u64>, Vec<u64>) {
        let mut completed_flights = Vec::new();
        self.flights.retain_mut(|flight| {
            let done = flight.advance(delta_ms);
            if done {
                completed_flights.push(flight.id);
            }
            !done
        });
        self.completed_flights_count = self
            .completed_flights_count
            .saturating_add(u64::try_from(completed_flights.len()).unwrap_or(u64::MAX));

        let mut completed_popouts = Vec::new();
        self.popouts.retain_mut(|popout| {
            let done = popout.advance(delta_ms);
            if done {
                completed_popouts.push(popout.id);
            }
            !done
        });
        self.completed_popouts_count = self
            .completed_popouts_count
            .saturating_add(u64::try_from(completed_popouts.len()).unwrap_or(u64::MAX));

        (completed_flights, completed_popouts)
    }
}
