//! Thermal and battery adaptive frame pacer with fast throttling downgrades
//! and dwell-gated hysteresis recovery.

use serde::{Deserialize, Serialize};

use crate::error::MobileShellError;

/// Target refresh pacing tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FramePacerMode {
    /// 30 Hz power/thermal conservation mode (`33_333 us` budget).
    BatterySaver30,
    /// 60 Hz balanced mobile mode (`16_666 us` budget).
    Balanced60,
    /// 120 Hz high-refresh mode for capable displays under nominal thermals (`8_333 us` budget).
    Performance120,
}

impl FramePacerMode {
    /// Target frames per second for this mode.
    #[must_use]
    pub const fn target_fps(self) -> u16 {
        match self {
            Self::BatterySaver30 => 30,
            Self::Balanced60 => 60,
            Self::Performance120 => 120,
        }
    }

    /// Integer microsecond frame budget.
    #[must_use]
    pub const fn frame_budget_us(self) -> u32 {
        match self {
            Self::BatterySaver30 => 33_333,
            Self::Balanced60 => 16_666,
            Self::Performance120 => 8_333,
        }
    }

    /// Particle density scaling in basis points (`0..=10_000`).
    #[must_use]
    pub const fn particle_budget_bps(self) -> u32 {
        match self {
            Self::BatterySaver30 => 4_000,
            Self::Balanced60 => 7_500,
            Self::Performance120 => 10_000,
        }
    }

    /// Dynamic render resolution scale in basis points (`0..=10_000`).
    #[must_use]
    pub const fn render_scale_bps(self) -> u32 {
        match self {
            Self::BatterySaver30 => 7_500,
            Self::Balanced60 => 9_000,
            Self::Performance120 => 10_000,
        }
    }

    /// Next lower mode, saturating at `BatterySaver30`.
    #[must_use]
    pub const fn step_down(self) -> Self {
        match self {
            Self::Performance120 => Self::Balanced60,
            Self::Balanced60 | Self::BatterySaver30 => Self::BatterySaver30,
        }
    }

    /// Next higher mode, saturating at `Performance120`.
    #[must_use]
    pub const fn step_up(self) -> Self {
        match self {
            Self::BatterySaver30 => Self::Balanced60,
            Self::Balanced60 | Self::Performance120 => Self::Performance120,
        }
    }

    /// ASCII-only HUD label for the active frame pacing tier.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::BatterySaver30 => "30 FPS SAVER",
            Self::Balanced60 => "60 FPS BALANCED",
            Self::Performance120 => "120 FPS PERF",
        }
    }
}

/// Device thermal severity reported or inferred from integer temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ThermalState {
    Nominal,
    Fair,
    Serious,
    Critical,
}

/// Telemetry sample driving the adaptive frame pacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerInput {
    /// Battery charge percentage (`0..=100`).
    pub battery_pct: u8,
    /// Whether the device is connected to external power.
    pub charging: bool,
    /// Whether the OS low-power mode toggle is active.
    pub low_power_os_flag: bool,
    /// Chassis/SoC temperature in tenths of deg C (e.g., `385` = 38.5 deg C).
    pub temperature_deci_c: i32,
    /// Display hardware maximum refresh rate in Hz (e.g., `60`, `90`, `120`).
    pub device_max_refresh_hz: u16,
    /// Monotonic sample timestamp in milliseconds.
    pub now_ms: u64,
}

/// Hysteresis thresholds for thermal throttling and recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramePacerConfig {
    /// Temperature (deci-deg C) entering `Fair` thermal state (`400` = 40.0 deg C).
    pub fair_enter_deci_c: i32,
    /// Temperature (deci-deg C) clearing `Fair` back to `Nominal` (`370` = 37.0 deg C).
    pub fair_exit_deci_c: i32,
    /// Temperature (deci-deg C) entering `Serious` thermal state (`450` = 45.0 deg C).
    pub serious_enter_deci_c: i32,
    /// Temperature (deci-deg C) clearing `Serious` back to `Fair` (`420` = 42.0 deg C).
    pub serious_exit_deci_c: i32,
    /// Temperature (deci-deg C) entering `Critical` thermal state (`490` = 49.0 deg C).
    pub critical_enter_deci_c: i32,
    /// Temperature (deci-deg C) clearing `Critical` back to `Serious` (`460` = 46.0 deg C).
    pub critical_exit_deci_c: i32,
    /// Battery % below/equal which `BatterySaver30` is enforced when discharging.
    pub low_battery_saver_pct: u8,
    /// Battery % below/equal which `Balanced60` is the ceiling when discharging.
    pub mid_battery_balanced_pct: u8,
    /// Extra battery % margin required before lifting a battery-driven cap.
    pub battery_hysteresis_pct: u8,
    /// Continuous dwell time (ms) required before stepping UP one pacing tier.
    pub recovery_dwell_ms: u64,
}

impl Default for FramePacerConfig {
    fn default() -> Self {
        Self {
            fair_enter_deci_c: 400,
            fair_exit_deci_c: 370,
            serious_enter_deci_c: 450,
            serious_exit_deci_c: 420,
            critical_enter_deci_c: 490,
            critical_exit_deci_c: 460,
            low_battery_saver_pct: 15,
            mid_battery_balanced_pct: 30,
            battery_hysteresis_pct: 5,
            recovery_dwell_ms: 5_000,
        }
    }
}

impl FramePacerConfig {
    /// Validates monotonic ordering and hysteresis gaps.
    pub fn validate(self) -> Result<Self, MobileShellError> {
        if self.fair_exit_deci_c >= self.fair_enter_deci_c
            || self.serious_exit_deci_c >= self.serious_enter_deci_c
            || self.critical_exit_deci_c >= self.critical_enter_deci_c
        {
            return Err(MobileShellError::InvalidPacerConfig {
                reason: "exit temperature must be strictly below enter temperature".to_owned(),
            });
        }
        if self.fair_enter_deci_c >= self.serious_enter_deci_c
            || self.serious_enter_deci_c >= self.critical_enter_deci_c
        {
            return Err(MobileShellError::InvalidPacerConfig {
                reason: "thermal thresholds must satisfy fair < serious < critical".to_owned(),
            });
        }
        if self.low_battery_saver_pct >= self.mid_battery_balanced_pct
            || self.mid_battery_balanced_pct > 95
        {
            return Err(MobileShellError::InvalidPacerConfig {
                reason: "battery thresholds must satisfy low < mid <= 95".to_owned(),
            });
        }
        if self.recovery_dwell_ms == 0 {
            return Err(MobileShellError::InvalidPacerConfig {
                reason: "recovery_dwell_ms must be > 0".to_owned(),
            });
        }
        Ok(self)
    }
}

/// Emitted whenever the pacer changes effective [`FramePacerMode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacerTransition {
    pub from_mode: FramePacerMode,
    pub to_mode: FramePacerMode,
    pub thermal_state: ThermalState,
    pub reason: String,
    pub timestamp_ms: u64,
}

/// Stateful thermal & battery adaptive frame pacer with hysteresis recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThermalFramePacer {
    pub config: FramePacerConfig,
    pub user_preference: FramePacerMode,
    pub current_mode: FramePacerMode,
    pub thermal_state: ThermalState,
    pub recovery_eligible_since_ms: Option<u64>,
    pub transition_count: u64,
    pub last_reason: String,
}

impl ThermalFramePacer {
    /// Creates a new pacer starting at `user_preference` in `Nominal` thermal state.
    pub fn new(
        config: FramePacerConfig,
        user_preference: FramePacerMode,
    ) -> Result<Self, MobileShellError> {
        let config = config.validate()?;
        Ok(Self {
            config,
            user_preference,
            current_mode: user_preference,
            thermal_state: ThermalState::Nominal,
            recovery_eligible_since_ms: None,
            transition_count: 0,
            last_reason: "initialized".to_owned(),
        })
    }

    /// Updates user preference; downgrades apply immediately while upgrades wait for `update`.
    pub fn set_user_preference(&mut self, pref: FramePacerMode) {
        self.user_preference = pref;
        if pref < self.current_mode {
            self.current_mode = pref;
            self.recovery_eligible_since_ms = None;
            self.transition_count = self.transition_count.saturating_add(1);
            self.last_reason = "user_preference_lowered".to_owned();
        }
    }

    /// Returns `true` when `elapsed_us` meets or exceeds the current frame budget.
    #[must_use]
    pub fn should_render_frame(&self, elapsed_us: u64) -> bool {
        elapsed_us >= u64::from(self.current_mode.frame_budget_us())
    }

    /// Computes the next frame presentation deadline in microseconds.
    #[must_use]
    pub fn next_frame_deadline_us(&self, last_frame_us: u64) -> u64 {
        last_frame_us.saturating_add(u64::from(self.current_mode.frame_budget_us()))
    }

    /// Evaluates a new [`PowerInput`] sample and returns a transition if the mode changed.
    pub fn update(
        &mut self,
        input: PowerInput,
    ) -> Result<Option<PacerTransition>, MobileShellError> {
        if input.battery_pct > 100 {
            return Err(MobileShellError::InvalidBatteryPercent {
                battery_pct: input.battery_pct,
            });
        }

        // 1. Update thermal state with hysteresis bands.
        self.thermal_state = self.advance_thermal_state(input.temperature_deci_c);

        // 2. Compute hard ceiling from display, thermal state, OS low power flag, and battery.
        let (ceiling, ceiling_reason) = self.compute_mode_ceiling(input);

        // 3. Immediate downgrade whenever current mode exceeds ceiling.
        if self.current_mode > ceiling {
            let from_mode = self.current_mode;
            self.current_mode = ceiling;
            self.recovery_eligible_since_ms = None;
            self.transition_count = self.transition_count.saturating_add(1);
            self.last_reason = ceiling_reason.to_owned();
            return Ok(Some(PacerTransition {
                from_mode,
                to_mode: ceiling,
                thermal_state: self.thermal_state,
                reason: self.last_reason.clone(),
                timestamp_ms: input.now_ms,
            }));
        }

        // 4. Stepwise dwell-gated recovery when ceiling permits a higher mode.
        if self.current_mode < ceiling {
            match self.recovery_eligible_since_ms {
                None => {
                    self.recovery_eligible_since_ms = Some(input.now_ms);
                    Ok(None)
                }
                Some(since_ms) => {
                    if input.now_ms.saturating_sub(since_ms) >= self.config.recovery_dwell_ms {
                        let from_mode = self.current_mode;
                        let next_mode = from_mode.step_up().min(ceiling);
                        self.current_mode = next_mode;
                        // Reset dwell timer so a two-step recovery (30 -> 60 -> 120) waits per step.
                        self.recovery_eligible_since_ms =
                            (next_mode < ceiling).then_some(input.now_ms);
                        self.transition_count = self.transition_count.saturating_add(1);
                        self.last_reason = "thermal_hysteresis_recovery".to_owned();
                        Ok(Some(PacerTransition {
                            from_mode,
                            to_mode: next_mode,
                            thermal_state: self.thermal_state,
                            reason: self.last_reason.clone(),
                            timestamp_ms: input.now_ms,
                        }))
                    } else {
                        Ok(None)
                    }
                }
            }
        } else {
            self.recovery_eligible_since_ms = None;
            Ok(None)
        }
    }

    fn advance_thermal_state(&self, temp_deci_c: i32) -> ThermalState {
        // Immediate upward escalation across any skipped band.
        if temp_deci_c >= self.config.critical_enter_deci_c {
            return ThermalState::Critical;
        }
        if temp_deci_c >= self.config.serious_enter_deci_c {
            return if self.thermal_state == ThermalState::Critical
                && temp_deci_c > self.config.critical_exit_deci_c
            {
                ThermalState::Critical
            } else {
                ThermalState::Serious
            };
        }
        if temp_deci_c >= self.config.fair_enter_deci_c {
            return match self.thermal_state {
                ThermalState::Critical if temp_deci_c > self.config.critical_exit_deci_c => {
                    ThermalState::Critical
                }
                ThermalState::Critical | ThermalState::Serious
                    if temp_deci_c > self.config.serious_exit_deci_c =>
                {
                    ThermalState::Serious
                }
                _ => ThermalState::Fair,
            };
        }

        // Cooling side obeys exit thresholds strictly before stepping down.
        match self.thermal_state {
            ThermalState::Critical if temp_deci_c > self.config.critical_exit_deci_c => {
                ThermalState::Critical
            }
            ThermalState::Critical | ThermalState::Serious
                if temp_deci_c > self.config.serious_exit_deci_c =>
            {
                ThermalState::Serious
            }
            ThermalState::Critical | ThermalState::Serious | ThermalState::Fair
                if temp_deci_c > self.config.fair_exit_deci_c =>
            {
                ThermalState::Fair
            }
            _ => ThermalState::Nominal,
        }
    }

    fn compute_mode_ceiling(&self, input: PowerInput) -> (FramePacerMode, &'static str) {
        let mut ceiling = self.user_preference;
        let mut reason = "nominal";

        let hw_cap = if input.device_max_refresh_hz >= 120 {
            FramePacerMode::Performance120
        } else if input.device_max_refresh_hz >= 60 {
            FramePacerMode::Balanced60
        } else {
            FramePacerMode::BatterySaver30
        };
        if hw_cap < ceiling {
            ceiling = hw_cap;
            reason = "display_refresh_cap";
        }

        if input.low_power_os_flag && FramePacerMode::BatterySaver30 < ceiling {
            ceiling = FramePacerMode::BatterySaver30;
            reason = "os_low_power_mode";
        }

        if !input.charging {
            let low_exit = self
                .config
                .low_battery_saver_pct
                .saturating_add(self.config.battery_hysteresis_pct);
            let mid_exit = self
                .config
                .mid_battery_balanced_pct
                .saturating_add(self.config.battery_hysteresis_pct);

            let battery_cap = if input.battery_pct <= self.config.low_battery_saver_pct
                || (self.current_mode == FramePacerMode::BatterySaver30
                    && input.battery_pct < low_exit)
            {
                FramePacerMode::BatterySaver30
            } else if input.battery_pct <= self.config.mid_battery_balanced_pct
                || (self.current_mode <= FramePacerMode::Balanced60 && input.battery_pct < mid_exit)
            {
                FramePacerMode::Balanced60
            } else {
                FramePacerMode::Performance120
            };

            if battery_cap < ceiling {
                ceiling = battery_cap;
                reason = if battery_cap == FramePacerMode::BatterySaver30 {
                    "battery_critical_saver"
                } else {
                    "battery_balanced_cap"
                };
            }
        }

        let thermal_cap = match self.thermal_state {
            ThermalState::Critical => (FramePacerMode::BatterySaver30, "thermal_critical_throttle"),
            ThermalState::Serious => (FramePacerMode::BatterySaver30, "thermal_serious_throttle"),
            ThermalState::Fair => (FramePacerMode::Balanced60, "thermal_fair_throttle"),
            ThermalState::Nominal => (FramePacerMode::Performance120, "nominal"),
        };
        if thermal_cap.0 < ceiling {
            ceiling = thermal_cap.0;
            reason = thermal_cap.1;
        }

        (ceiling, reason)
    }
}
