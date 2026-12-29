//! Kinetic combat choreography juice: blocker slash curves, keyword hit-stop schedules,
//! lethal Commander lightning/thunder sync (`343 m/s`), and Intaglio/Essex finisher
//! camera-shake and audio-ducking envelopes.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};

use crate::arrows::{CombatArrowKind, compute_quadratic_control_bps, sample_quadratic_bezier_bps};
use crate::types::{Keyword, ViewportPoint};

/// Basis-point full-scale constant (`10_000` = `100.00%`).
pub const JUICE_BPS_FULL: u16 = 10_000;

/// Speed of sound in dry air at ~20 C (meters per second).
pub const SPEED_OF_SOUND_M_PER_S: u32 = 343;

/// Maximum modeled acoustic distance for thunder delay clamping (meters).
pub const MAX_THUNDER_DISTANCE_M: u32 = 10_000;

/// Maximum total hit-stop duration under standard motion (frames at 60 Hz = 200 ms).
pub const MAX_HIT_STOP_FRAMES_STANDARD: u16 = 12;

/// Maximum total hit-stop duration under reduced motion (frames at 60 Hz ~= 33 ms).
pub const MAX_HIT_STOP_FRAMES_REDUCED_MOTION: u16 = 2;

/// Milliseconds per 60 Hz frame rounded to nearest integer (`16 ms`).
pub const MS_PER_FRAME_60HZ: u32 = 16;

/// Maximum lightning flash intensity under reduced motion (BPS = 35%).
pub const REDUCED_MOTION_MAX_FLASH_BPS: u16 = 3_500;

/// Minimum cooldown between flashes under reduced motion (`600 ms`, <= 1.67 Hz).
pub const REDUCED_MOTION_MIN_COOLDOWN_MS: u32 = 600;

/// Minimum cooldown between flashes under standard motion (`350 ms`, < 3 Hz photosensitive cap).
pub const STANDARD_MIN_COOLDOWN_MS: u32 = 350;

/// Hard ceiling for finisher camera-shake peak amplitude (BPS = 4.5% viewport width).
pub const MAX_CAMERA_SHAKE_BPS: u16 = 450;

/// Minimum audio-ducking gain floor so critical combat cues remain audible (BPS = 15%).
pub const MIN_AUDIO_DUCK_FLOOR_BPS: u16 = 1_500;

/// Maximum slash curve sample points allowed per curve.
pub const MAX_SLASH_SAMPLES: usize = 32;

/// Maximum target slash curves emitted per [`CombatJuicePlan`].
pub const MAX_JUICE_TARGETS: usize = 64;

/// Motion accessibility setting governing hit-stop, flash intensity, and camera shake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatMotionMode {
    /// Full kinetic combat juice with photosensitive flash rate capping.
    #[default]
    Standard,
    /// Caps hit-stop to <= 2 frames, zeroes camera shake, and softens lightning flashes.
    ReducedMotion,
}

impl CombatMotionMode {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        if value.is_multiple_of(2) {
            Self::Standard
        } else {
            Self::ReducedMotion
        }
    }
}

/// Visual styling for a kinetic blocker or attacker slash arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlashStyle {
    /// Standard melee impact arc.
    StandardArc,
    /// Razor-sharp cyan-white streak for first strike.
    FirstStrikeFlash,
    /// Twin staggered arcs for double strike.
    DoubleStrikeTwin,
    /// Acid-emerald ribbon for deathtouch.
    DeathtouchVenom,
    /// Heavy amber-gold breakthrough arc for trample spillover.
    TrampleBreakthrough,
    /// Warm rose-gold siphon arc for lifelink.
    LifelinkSiphon,
}

/// One sampled waypoint along a kinetic slash arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashArcPoint {
    /// Viewport coordinate clamped to `0..=10_000` BPS.
    pub point: ViewportPoint,
    /// Normalized arc progress (`0..=10_000` BPS).
    pub progress_bps: u16,
    /// Relative stroke width tapering at entry/exit (`0..=10_000` BPS).
    pub width_scale_bps: u16,
}

/// Deterministic quadratic Bezier slash curve between two combat creatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCurveSpec {
    /// Semantic visual style of this slash.
    pub style: SlashStyle,
    /// Start viewport coordinate.
    pub start: ViewportPoint,
    /// Quadratic control point viewport coordinate.
    pub control: ViewportPoint,
    /// End viewport coordinate.
    pub end: ViewportPoint,
    /// Total animation duration in milliseconds.
    pub duration_ms: u16,
    /// True if twin staggered trail offsets should render (e.g., Double Strike).
    pub twin_trail: bool,
    /// Ordered waypoints sampled strictly inside `0..=10_000` BPS.
    pub samples: Vec<SlashArcPoint>,
}

/// Chooses the primary [`SlashStyle`] for a combatant's keyword set.
#[must_use]
pub fn primary_slash_style(keywords: &[Keyword]) -> SlashStyle {
    if keywords.contains(&Keyword::DoubleStrike) {
        SlashStyle::DoubleStrikeTwin
    } else if keywords.contains(&Keyword::FirstStrike) {
        SlashStyle::FirstStrikeFlash
    } else if keywords.contains(&Keyword::Deathtouch) {
        SlashStyle::DeathtouchVenom
    } else if keywords.contains(&Keyword::Trample) {
        SlashStyle::TrampleBreakthrough
    } else if keywords.contains(&Keyword::Lifelink) {
        SlashStyle::LifelinkSiphon
    } else {
        SlashStyle::StandardArc
    }
}

/// Builds a deterministic quadratic Bezier blocker/attacker slash curve.
#[must_use]
pub fn build_blocker_slash_curve(
    start: ViewportPoint,
    end: ViewportPoint,
    style: SlashStyle,
    sample_count: usize,
    motion_mode: CombatMotionMode,
) -> SlashCurveSpec {
    let clamped_samples = sample_count.clamp(2, MAX_SLASH_SAMPLES);
    let (arrow_kind, lane_index) = match style {
        SlashStyle::StandardArc => (CombatArrowKind::BlockAttacker, 0),
        SlashStyle::FirstStrikeFlash => (CombatArrowKind::AttackPlayer, 0),
        SlashStyle::DoubleStrikeTwin => (CombatArrowKind::AttackPlayer, 1),
        SlashStyle::DeathtouchVenom => (CombatArrowKind::AttackPlaneswalker, 0),
        SlashStyle::TrampleBreakthrough => (CombatArrowKind::TrampleSpillover, 0),
        SlashStyle::LifelinkSiphon => (CombatArrowKind::LethalCommanderWarning, 0),
    };

    let control = compute_quadratic_control_bps(start, end, arrow_kind, lane_index);
    let denom = u32::try_from(clamped_samples - 1).unwrap_or(1);
    let mut samples = Vec::with_capacity(clamped_samples);
    for idx in 0..clamped_samples {
        let num = u32::try_from(idx).unwrap_or(0);
        let t_bps = u16::try_from((num.saturating_mul(u32::from(JUICE_BPS_FULL))) / denom)
            .unwrap_or(JUICE_BPS_FULL);
        let point = sample_quadratic_bezier_bps(start, control, end, t_bps);
        // Parabolic width taper: 0 at endpoints, 10_000 at midpoint t = 5_000.
        let one_minus = u32::from(JUICE_BPS_FULL.saturating_sub(t_bps));
        let width_scale_bps = u16::try_from(
            (4u32
                .saturating_mul(u32::from(t_bps))
                .saturating_mul(one_minus))
                / u32::from(JUICE_BPS_FULL),
        )
        .unwrap_or(JUICE_BPS_FULL)
        .min(JUICE_BPS_FULL);
        samples.push(SlashArcPoint {
            point,
            progress_bps: t_bps,
            width_scale_bps,
        });
    }

    let base_duration_ms = match style {
        SlashStyle::FirstStrikeFlash => 140,
        SlashStyle::DoubleStrikeTwin => 260,
        SlashStyle::DeathtouchVenom => 200,
        SlashStyle::TrampleBreakthrough => 240,
        SlashStyle::LifelinkSiphon => 220,
        SlashStyle::StandardArc => 180,
    };
    let duration_ms = match motion_mode {
        CombatMotionMode::Standard => base_duration_ms,
        CombatMotionMode::ReducedMotion => (base_duration_ms / 2).max(60),
    };

    SlashCurveSpec {
        style,
        start,
        control,
        end,
        duration_ms,
        twin_trail: matches!(style, SlashStyle::DoubleStrikeTwin),
        samples,
    }
}

/// Type of hit-stop pause phase within a combat impact sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitStopPhaseKind {
    /// Standard melee impact freeze.
    ImpactFreeze,
    /// Crisp pause during first-strike damage resolution.
    FirstStrikeFreeze,
    /// Follow-up regular combat damage pause (used by Double Strike).
    RegularStrikeFreeze,
    /// Brief punch hold when lethal excess tramples through to the defending player.
    TrampleBreakFreeze,
    /// Sharp venomous freeze for lethal deathtouch contact.
    DeathtouchLethalFreeze,
    /// Soft glowing pulse hold for lifelink gain.
    LifelinkPulseHold,
    /// Climactic hold on lethal Commander damage (`>= 21` or lethal life blow).
    CommanderLethalHold,
}

/// One scheduled hit-stop frame window (at 60 Hz reference timing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitStopPhase {
    /// Semantic reason for this pause window.
    pub kind: HitStopPhaseKind,
    /// Duration of this window in 60 Hz frames.
    pub frames_60hz: u16,
    /// Simulation time-scale during this window (`0` = full freeze, `10_000` = normal speed).
    pub time_scale_bps: u16,
}

/// Compact bitmask summary of active combat keywords used by hit-stop scheduling and formal proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CombatKeywordFlags {
    /// Encoded keyword bits: bit0=FirstStrike, bit1=DoubleStrike, bit2=Trample, bit3=Deathtouch, bit4=Lifelink.
    pub bits: u8,
}

impl CombatKeywordFlags {
    /// Bit flag for `FirstStrike`.
    pub const FIRST_STRIKE: u8 = 1 << 0;
    /// Bit flag for `DoubleStrike`.
    pub const DOUBLE_STRIKE: u8 = 1 << 1;
    /// Bit flag for `Trample`.
    pub const TRAMPLE: u8 = 1 << 2;
    /// Bit flag for `Deathtouch`.
    pub const DEATHTOUCH: u8 = 1 << 3;
    /// Bit flag for `Lifelink`.
    pub const LIFELINK: u8 = 1 << 4;

    /// Builds flags from a slice of [`Keyword`].
    #[must_use]
    pub fn from_keywords(keywords: &[Keyword]) -> Self {
        let mut bits = 0u8;
        for kw in keywords {
            match kw {
                Keyword::FirstStrike => bits |= Self::FIRST_STRIKE,
                Keyword::DoubleStrike => bits |= Self::DOUBLE_STRIKE,
                Keyword::Trample => bits |= Self::TRAMPLE,
                Keyword::Deathtouch => bits |= Self::DEATHTOUCH,
                Keyword::Lifelink => bits |= Self::LIFELINK,
                _ => {}
            }
        }
        Self { bits }
    }

    /// Returns `true` when `flag` is set.
    #[must_use]
    pub const fn has(self, flag: u8) -> bool {
        (self.bits & flag) != 0
    }
}

/// Complete hit-stop frame schedule for one combat clash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitStopSchedule {
    /// Ordered pause phases played across the impact sequence.
    pub phases: Vec<HitStopPhase>,
    /// Total hit-stop duration in 60 Hz frames (`<= 12` Standard, `<= 2` ReducedMotion).
    pub total_frames_60hz: u16,
    /// Total hit-stop duration in milliseconds (`total_frames_60hz * 16`).
    pub total_ms: u32,
    /// True when the schedule was shortened by `ReducedMotion` or the standard ceiling.
    pub capped: bool,
    /// Active motion accessibility mode.
    pub motion_mode: CombatMotionMode,
}

/// Computes the deterministic hit-stop frame cap for `motion_mode`.
#[must_use]
pub const fn hit_stop_frame_cap(motion_mode: CombatMotionMode) -> u16 {
    match motion_mode {
        CombatMotionMode::Standard => MAX_HIT_STOP_FRAMES_STANDARD,
        CombatMotionMode::ReducedMotion => MAX_HIT_STOP_FRAMES_REDUCED_MOTION,
    }
}

/// Computes a bounded [`HitStopSchedule`] from keyword flags, commander lethality, and damage.
#[must_use]
pub fn compute_hit_stop_schedule(
    flags: CombatKeywordFlags,
    is_commander_lethal: bool,
    impact_damage: u32,
    motion_mode: CombatMotionMode,
) -> HitStopSchedule {
    let cap = hit_stop_frame_cap(motion_mode);
    let mut raw_phases = Vec::with_capacity(6);

    if flags.has(CombatKeywordFlags::DOUBLE_STRIKE) {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::FirstStrikeFreeze,
            frames_60hz: 3,
            time_scale_bps: 0,
        });
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::RegularStrikeFreeze,
            frames_60hz: 3,
            time_scale_bps: 1_000,
        });
    } else if flags.has(CombatKeywordFlags::FIRST_STRIKE) {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::FirstStrikeFreeze,
            frames_60hz: 3,
            time_scale_bps: 0,
        });
    } else if impact_damage >= 5 {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::ImpactFreeze,
            frames_60hz: 3,
            time_scale_bps: 500,
        });
    } else if impact_damage > 0 {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::ImpactFreeze,
            frames_60hz: 2,
            time_scale_bps: 1_500,
        });
    }

    if flags.has(CombatKeywordFlags::DEATHTOUCH) && impact_damage > 0 {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::DeathtouchLethalFreeze,
            frames_60hz: 2,
            time_scale_bps: 500,
        });
    }
    if flags.has(CombatKeywordFlags::TRAMPLE) && impact_damage > 0 {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::TrampleBreakFreeze,
            frames_60hz: 2,
            time_scale_bps: 1_000,
        });
    }
    if flags.has(CombatKeywordFlags::LIFELINK) && impact_damage > 0 {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::LifelinkPulseHold,
            frames_60hz: 1,
            time_scale_bps: 3_500,
        });
    }
    if is_commander_lethal {
        raw_phases.push(HitStopPhase {
            kind: HitStopPhaseKind::CommanderLethalHold,
            frames_60hz: 4,
            time_scale_bps: 0,
        });
    }

    let mut remaining = cap;
    let mut phases = Vec::with_capacity(raw_phases.len());
    let mut total_frames_60hz = 0u16;
    let mut capped = false;

    for mut phase in raw_phases {
        if remaining == 0 {
            capped = true;
            break;
        }
        if phase.frames_60hz > remaining {
            phase.frames_60hz = remaining;
            capped = true;
        }
        remaining = remaining.saturating_sub(phase.frames_60hz);
        total_frames_60hz = total_frames_60hz.saturating_add(phase.frames_60hz);
        if matches!(motion_mode, CombatMotionMode::ReducedMotion) && phase.time_scale_bps < 2_500 {
            // Keep motion flowing softly instead of jarring hard zero-frame freezes.
            phase.time_scale_bps = 2_500;
        }
        phases.push(phase);
    }

    HitStopSchedule {
        phases,
        total_frames_60hz,
        total_ms: u32::from(total_frames_60hz).saturating_mul(MS_PER_FRAME_60HZ),
        capped,
        motion_mode,
    }
}

/// Weather/lightning flash + `343 m/s` acoustic thunder-delay sync cue for lethal Commander hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderLightningSyncCue {
    /// True when the lightning-flash and thunder cue fires.
    pub triggered: bool,
    /// Clamped distance from strike source to listener camera (meters).
    pub distance_m: u32,
    /// Exact acoustic delay in milliseconds (`distance_m * 1000 / 343`).
    pub thunder_delay_ms: u32,
    /// Flash luminance peak in basis points (`<= 3_500` under `ReducedMotion`).
    pub flash_intensity_bps: u16,
    /// Flash visual decay duration in milliseconds.
    pub flash_duration_ms: u16,
    /// Enforced minimum cooldown between consecutive flashes (ms, strictly `< 3 Hz`).
    pub min_cooldown_ms: u32,
    /// Thunder crack gain in basis points (attenuated gently with distance).
    pub thunder_gain_bps: u16,
    /// High-frequency rain-muffling intensity in basis points (`0..=10_000`).
    pub rain_muffle_bps: u16,
}

/// Computes exact acoustic thunder delay in milliseconds for `distance_m` at `343 m/s`.
#[must_use]
pub const fn thunder_delay_ms_from_distance(distance_m: u32) -> u32 {
    let clamped = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    clamped.saturating_mul(1_000) / SPEED_OF_SOUND_M_PER_S
}

/// Builds the lethal Commander lightning-flash and `343 m/s` thunder-delay audio sync cue.
#[must_use]
pub const fn build_commander_lightning_cue(
    is_commander_lethal: bool,
    distance_m: u32,
    rain_intensity_bps: u16,
    motion_mode: CombatMotionMode,
) -> CommanderLightningSyncCue {
    let clamped_dist = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    let clamped_rain = if rain_intensity_bps > JUICE_BPS_FULL {
        JUICE_BPS_FULL
    } else {
        rain_intensity_bps
    };
    let min_cooldown_ms = match motion_mode {
        CombatMotionMode::Standard => STANDARD_MIN_COOLDOWN_MS,
        CombatMotionMode::ReducedMotion => REDUCED_MOTION_MIN_COOLDOWN_MS,
    };

    if !is_commander_lethal {
        return CommanderLightningSyncCue {
            triggered: false,
            distance_m: clamped_dist,
            thunder_delay_ms: 0,
            flash_intensity_bps: 0,
            flash_duration_ms: 0,
            min_cooldown_ms,
            thunder_gain_bps: 0,
            rain_muffle_bps: clamped_rain / 2,
        };
    }

    let thunder_delay_ms = thunder_delay_ms_from_distance(clamped_dist);
    let flash_intensity_bps = match motion_mode {
        CombatMotionMode::Standard => 8_500,
        CombatMotionMode::ReducedMotion => REDUCED_MOTION_MAX_FLASH_BPS,
    };
    let flash_duration_ms = match motion_mode {
        CombatMotionMode::Standard => 190,
        CombatMotionMode::ReducedMotion => 240,
    };

    // Smooth integer distance attenuation: 100% at 0 m down to 25% at MAX_THUNDER_DISTANCE_M.
    let drop_bps = (clamped_dist.saturating_mul(7_500)) / MAX_THUNDER_DISTANCE_M;
    let thunder_gain_bps = JUICE_BPS_FULL.saturating_sub(drop_bps as u16);

    CommanderLightningSyncCue {
        triggered: true,
        distance_m: clamped_dist,
        thunder_delay_ms,
        flash_intensity_bps,
        flash_duration_ms,
        min_cooldown_ms,
        thunder_gain_bps,
        rain_muffle_bps: clamped_rain / 2,
    }
}

/// Intaglio gemstone carving tier driving finisher VFX, camera shake, and audio ducking.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FinisherTier {
    /// Standard uncarved card combat resolution.
    #[default]
    None,
    /// Front-table intaglio signet glint.
    FrontSignet,
    /// Reverse-pavilion character intaglio refraction pulse.
    ReversePavilion,
    /// Peak Essex Crystal masterwork finisher sequence.
    EssexCrystalMasterwork,
}

impl FinisherTier {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 4 {
            0 => Self::None,
            1 => Self::FrontSignet,
            2 => Self::ReversePavilion,
            _ => Self::EssexCrystalMasterwork,
        }
    }
}

/// Damped camera-shake envelope specification (integer BPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraShakeEnvelope {
    /// Peak displacement amplitude in BPS (`0..=450`, strictly `0` under `ReducedMotion`).
    pub peak_amplitude_bps: u16,
    /// Total decay duration in milliseconds.
    pub duration_ms: u16,
    /// Nominal oscillation frequency scaled by 10 (`180` = `18.0 Hz`).
    pub frequency_hz_x10: u16,
    /// Exponential-style linear damping rate in BPS.
    pub damping_bps: u16,
    /// True when zeroed specifically because `ReducedMotion` is active.
    pub disabled_by_motion_mode: bool,
}

/// Audio-ducking sidechain envelope applied to background music during finisher impacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDuckingEnvelope {
    /// Attack ramp time down into ducked gain (ms).
    pub attack_ms: u16,
    /// Hold duration at ducked gain floor (ms).
    pub hold_ms: u16,
    /// Smooth release ramp back to full `10_000` BPS gain (ms).
    pub release_ms: u16,
    /// Maximum gain reduction in BPS (`10_000 - master_floor_bps` max).
    pub duck_depth_bps: u16,
    /// Hard minimum gain floor in BPS (`>= MIN_AUDIO_DUCK_FLOOR_BPS`).
    pub master_floor_bps: u16,
    /// Low-end sub-bass emphasis during impact hold (BPS).
    pub bass_boost_bps: u16,
}

/// Combined Intaglio/Essex Crystal masterwork finisher VFX and audio envelope cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntaglioFinisherVfxCue {
    /// Triggered carving tier.
    pub tier: FinisherTier,
    /// Specular shimmer bloom peak in BPS (`0..=10_000`).
    pub shimmer_bloom_bps: u16,
    /// Chromatic dispersion prism split peak in BPS (`0..=10_000`).
    pub chromatic_dispersion_bps: u16,
    /// Damped camera-shake envelope.
    pub camera_shake: CameraShakeEnvelope,
    /// Music/ambient sidechain audio-ducking envelope.
    pub audio_ducking: AudioDuckingEnvelope,
    /// Total finisher cue length in milliseconds.
    pub total_duration_ms: u32,
}

/// Builds the finisher VFX cue for `tier` and `motion_mode`.
#[must_use]
pub const fn build_intaglio_finisher_cue(
    tier: FinisherTier,
    motion_mode: CombatMotionMode,
) -> IntaglioFinisherVfxCue {
    let (
        shimmer,
        dispersion,
        raw_shake_amp,
        shake_dur,
        freq_x10,
        attack,
        hold,
        release,
        duck,
        bass,
    ) = match tier {
        FinisherTier::None => (0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
        FinisherTier::FrontSignet => (3_500, 1_500, 120, 180, 160, 20, 120, 260, 2_500, 1_000),
        FinisherTier::ReversePavilion => (6_200, 4_000, 240, 280, 180, 25, 220, 380, 4_500, 2_200),
        FinisherTier::EssexCrystalMasterwork => {
            (9_500, 7_500, 420, 420, 210, 30, 360, 540, 6_500, 3_500)
        }
    };

    let (peak_amplitude_bps, disabled_by_motion_mode) = match motion_mode {
        CombatMotionMode::Standard => {
            let clamped = if raw_shake_amp > MAX_CAMERA_SHAKE_BPS {
                MAX_CAMERA_SHAKE_BPS
            } else {
                raw_shake_amp
            };
            (clamped, false)
        }
        CombatMotionMode::ReducedMotion => (0, raw_shake_amp > 0),
    };

    let shimmer_bloom_bps = match motion_mode {
        CombatMotionMode::Standard => shimmer,
        CombatMotionMode::ReducedMotion => shimmer / 2,
    };
    let chromatic_dispersion_bps = match motion_mode {
        CombatMotionMode::Standard => dispersion,
        CombatMotionMode::ReducedMotion => dispersion / 3,
    };

    let max_allowed_duck = JUICE_BPS_FULL - MIN_AUDIO_DUCK_FLOOR_BPS;
    let duck_depth_bps = if duck > max_allowed_duck {
        max_allowed_duck
    } else {
        duck
    };

    let audio_total = (attack as u32)
        .saturating_add(hold as u32)
        .saturating_add(release as u32);
    let total_duration_ms = if (shake_dur as u32) > audio_total {
        shake_dur as u32
    } else {
        audio_total
    };

    IntaglioFinisherVfxCue {
        tier,
        shimmer_bloom_bps,
        chromatic_dispersion_bps,
        camera_shake: CameraShakeEnvelope {
            peak_amplitude_bps,
            duration_ms: if disabled_by_motion_mode {
                0
            } else {
                shake_dur
            },
            frequency_hz_x10: freq_x10,
            damping_bps: 7_500,
            disabled_by_motion_mode,
        },
        audio_ducking: AudioDuckingEnvelope {
            attack_ms: attack,
            hold_ms: hold,
            release_ms: release,
            duck_depth_bps,
            master_floor_bps: MIN_AUDIO_DUCK_FLOOR_BPS,
            bass_boost_bps: bass,
        },
        total_duration_ms,
    }
}

/// Evaluates the damped camera-shake amplitude envelope at `elapsed_ms` (returns BPS).
#[must_use]
pub const fn sample_shake_envelope_bps(env: &CameraShakeEnvelope, elapsed_ms: u32) -> u16 {
    if env.peak_amplitude_bps == 0 || env.duration_ms == 0 || elapsed_ms >= (env.duration_ms as u32)
    {
        return 0;
    }
    let dur = env.duration_ms as u32;
    let rem = dur - elapsed_ms;
    // Quadratic falloff keeps decay crisp and strictly bounded in [0, peak_amplitude_bps].
    let linear_num = (env.peak_amplitude_bps as u32).saturating_mul(rem);
    let scaled = (linear_num / dur).saturating_mul(rem) / dur;
    if scaled > (env.peak_amplitude_bps as u32) {
        env.peak_amplitude_bps
    } else {
        scaled as u16
    }
}

/// Evaluates the background-music gain multiplier at `elapsed_ms` under `env` (returns BPS).
///
/// Always stays strictly within `[env.master_floor_bps, 10_000]`.
#[must_use]
pub const fn sample_ducking_gain_bps(env: &AudioDuckingEnvelope, elapsed_ms: u32) -> u16 {
    let floor = if env.master_floor_bps > JUICE_BPS_FULL {
        JUICE_BPS_FULL
    } else {
        env.master_floor_bps
    };
    let max_depth = JUICE_BPS_FULL - floor;
    let depth = if env.duck_depth_bps > max_depth {
        max_depth
    } else {
        env.duck_depth_bps
    };

    if depth == 0 {
        return JUICE_BPS_FULL;
    }

    let attack = env.attack_ms as u32;
    let hold_end = attack.saturating_add(env.hold_ms as u32);
    let release_end = hold_end.saturating_add(env.release_ms as u32);

    let gain = if elapsed_ms < attack && attack > 0 {
        let drop = (depth as u32).saturating_mul(elapsed_ms) / attack;
        (JUICE_BPS_FULL as u32).saturating_sub(drop)
    } else if elapsed_ms < hold_end {
        (JUICE_BPS_FULL as u32).saturating_sub(depth as u32)
    } else if elapsed_ms < release_end && env.release_ms > 0 {
        let rel_elapsed = elapsed_ms - hold_end;
        let recovered = (depth as u32).saturating_mul(rel_elapsed) / (env.release_ms as u32);
        (JUICE_BPS_FULL as u32)
            .saturating_sub(depth as u32)
            .saturating_add(recovered)
    } else {
        JUICE_BPS_FULL as u32
    };

    let min_gain = floor as u32;
    if gain < min_gain {
        floor
    } else if gain > (JUICE_BPS_FULL as u32) {
        JUICE_BPS_FULL
    } else {
        gain as u16
    }
}

/// Request payload for building a full [`CombatJuicePlan`].
#[derive(Debug, Clone)]
pub struct CombatJuiceRequest {
    /// Attacker viewport origin.
    pub attacker_pos: ViewportPoint,
    /// Ordered blocker or target viewport coordinates.
    pub target_positions: Vec<ViewportPoint>,
    /// Keywords on the attacking creature.
    pub keywords: Vec<Keyword>,
    /// Total combat impact damage dealt.
    pub impact_damage: u32,
    /// True when the strike deals lethal Commander damage or eliminates a player.
    pub is_commander_lethal: bool,
    /// Active weather rain intensity in BPS (`0..=10_000`).
    pub rain_intensity_bps: u16,
    /// Distance from strike source to listener camera (meters).
    pub thunder_distance_m: u32,
    /// Intaglio carving tier of the attacking card (if any).
    pub finisher_tier: FinisherTier,
    /// Accessibility motion mode.
    pub motion_mode: CombatMotionMode,
}

/// Full deterministic combat juice bundle consumed by presentation and audio shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatJuicePlan {
    /// Active motion accessibility mode.
    pub motion_mode: CombatMotionMode,
    /// Kinetic slash arcs connecting attacker to each target/blocker.
    pub slash_curves: Vec<SlashCurveSpec>,
    /// Keyword-aware bounded hit-stop schedule.
    pub hit_stop: HitStopSchedule,
    /// Lethal Commander lightning-flash and `343 m/s` thunder-delay sync cue.
    pub lightning_cue: CommanderLightningSyncCue,
    /// Intaglio / Essex Crystal finisher VFX, camera-shake, and audio-ducking envelope.
    pub finisher_cue: IntaglioFinisherVfxCue,
}

/// Builds a complete deterministic [`CombatJuicePlan`] for one combat clash.
#[must_use]
pub fn build_combat_juice_plan(req: &CombatJuiceRequest) -> CombatJuicePlan {
    let style = primary_slash_style(&req.keywords);
    let slash_curves: Vec<SlashCurveSpec> = req
        .target_positions
        .iter()
        .take(MAX_JUICE_TARGETS)
        .map(|&target| {
            build_blocker_slash_curve(req.attacker_pos, target, style, 9, req.motion_mode)
        })
        .collect();

    let flags = CombatKeywordFlags::from_keywords(&req.keywords);
    let hit_stop = compute_hit_stop_schedule(
        flags,
        req.is_commander_lethal,
        req.impact_damage,
        req.motion_mode,
    );
    let lightning_cue = build_commander_lightning_cue(
        req.is_commander_lethal,
        req.thunder_distance_m,
        req.rain_intensity_bps,
        req.motion_mode,
    );
    let finisher_cue = build_intaglio_finisher_cue(req.finisher_tier, req.motion_mode);

    CombatJuicePlan {
        motion_mode: req.motion_mode,
        slash_curves,
        hit_stop,
        lightning_cue,
        finisher_cue,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_hit_stop_and_flash_respect_reduced_motion_caps() {
        let flags = CombatKeywordFlags {
            bits: kani::any::<u8>() & 0b0001_1111,
        };
        let is_commander_lethal = kani::any::<bool>();
        let impact_damage = u32::from(kani::any::<u8>());
        let distance_m = u32::from(kani::any::<u16>());
        let rain_bps = kani::any::<u16>();

        let reduced_hs = compute_hit_stop_schedule(
            flags,
            is_commander_lethal,
            impact_damage,
            CombatMotionMode::ReducedMotion,
        );
        assert!(reduced_hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);

        let std_hs = compute_hit_stop_schedule(
            flags,
            is_commander_lethal,
            impact_damage,
            CombatMotionMode::Standard,
        );
        assert!(std_hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_STANDARD);

        let reduced_cue = build_commander_lightning_cue(
            is_commander_lethal,
            distance_m,
            rain_bps,
            CombatMotionMode::ReducedMotion,
        );
        assert!(reduced_cue.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
        assert!(reduced_cue.min_cooldown_ms >= REDUCED_MOTION_MIN_COOLDOWN_MS);

        let expected_delay = thunder_delay_ms_from_distance(distance_m);
        if is_commander_lethal {
            assert_eq!(reduced_cue.thunder_delay_ms, expected_delay);
        } else {
            assert_eq!(reduced_cue.thunder_delay_ms, 0);
        }

        let std_cue = build_commander_lightning_cue(
            is_commander_lethal,
            distance_m,
            rain_bps,
            CombatMotionMode::Standard,
        );
        assert!(std_cue.min_cooldown_ms >= STANDARD_MIN_COOLDOWN_MS);
    }

    #[kani::proof]
    fn verify_finisher_shake_and_ducking_bounds() {
        let tier = FinisherTier::from_u8_mod(kani::any::<u8>());
        let mode = CombatMotionMode::from_u8_mod(kani::any::<u8>());
        let elapsed_ms = u32::from(kani::any::<u16>());

        let cue = build_intaglio_finisher_cue(tier, mode);
        assert!(cue.camera_shake.peak_amplitude_bps <= MAX_CAMERA_SHAKE_BPS);

        let shake = sample_shake_envelope_bps(&cue.camera_shake, elapsed_ms);
        assert!(shake <= cue.camera_shake.peak_amplitude_bps);
        if matches!(mode, CombatMotionMode::ReducedMotion) {
            assert_eq!(cue.camera_shake.peak_amplitude_bps, 0);
            assert_eq!(shake, 0);
        }

        let gain = sample_ducking_gain_bps(&cue.audio_ducking, elapsed_ms);
        assert!(gain >= cue.audio_ducking.master_floor_bps);
        assert!(gain <= JUICE_BPS_FULL);
    }
}
