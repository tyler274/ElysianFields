//! Exact 3D bolt-to-listener speed-of-sound (`343.0 m/s`) thunder delay scheduling.
//!
//! Visual lightning flashes trigger immediately at strike time while the audio crack
//! waits in [`PendingThunderQueue`] until `remaining_s` counts down from
//! `distance_m / 343.0`, emitting a binaurally-positioned [`ThunderCrackReadyEvent`].

use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy_binaural_dsp::SpatialDspParams;
use bevy_raytraced_audio::{
    ListenerPose, MAX_MUFFLE_CUTOFF_HZ, MIN_MUFFLE_CUTOFF_HZ, SPEED_OF_SOUND_MPS,
    Vec3 as AcousticVec3, compute_air_absorption,
};
use bevy_weather_core::{LightningBoltGeometry, ThunderEvent};
use ef_audio_playback_bridge::ThunderAudioEvent;
use serde::{Deserialize, Serialize};

use crate::raytracer_dir_to_binaural_dir;

/// Maximum number of in-flight thunder entries buffered in [`PendingThunderQueue`].
pub const MAX_PENDING_THUNDER_ENTRIES: usize = 64;

/// Small countdown epsilon so fixed-step ticks summing to exact `delay_s` fire cleanly.
const COUNTDOWN_EPSILON_S: f32 = 1.0e-5;

/// Single thunder strike awaiting acoustic arrival at the listener.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingThunderEntry {
    /// Monotonic identifier matching the originating lightning strike.
    pub strike_id: u64,
    /// Nearest world-space point along the lightning bolt channel (meters).
    pub bolt_world_pos: [f32; 3],
    /// Listener world-space position captured at strike time (meters).
    pub listener_pos_at_strike: [f32; 3],
    /// Exact Euclidean 3D distance `(bolt_world_pos - listener_pos).length()` in meters.
    pub distance_m: f32,
    /// Exact propagation delay `distance_m / 343.0` in seconds.
    pub total_delay_s: f32,
    /// Countdown timer remaining until [`ThunderCrackReadyEvent`] fires (seconds).
    pub remaining_s: f32,
    /// Normalized strike audio intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// Horizontal stereo pan relative to listener (`[-1.0, 1.0]`).
    pub pan: f32,
    /// Photosensitivity/audio transient softening flag propagated to DSP synthesis.
    pub reduced_motion: bool,
    /// Immediate visual flash flag (always `true` when scheduled at strike time).
    pub visual_flash_triggered: bool,
    /// Listener-local arrival direction in `bevy-binaural-dsp` convention (`+X` right, `+Y` up, `-Z` forward).
    pub direction_local_dsp: [f32; 3],
    /// Validated `ef-audio-playback-bridge` thunder synthesis descriptor.
    pub audio_event: ThunderAudioEvent,
}

/// ECS message emitted the moment a queued lightning strike's acoustic wave reaches the listener.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThunderCrackReadyEvent {
    /// Monotonic strike identifier matching [`PendingThunderEntry::strike_id`].
    pub strike_id: u64,
    /// Nearest world-space point on the originating bolt (meters).
    pub bolt_world_pos: [f32; 3],
    /// Acoustic propagation distance in meters.
    pub distance_m: f32,
    /// Original scheduled propagation delay (`distance_m / 343.0`) in seconds.
    pub scheduled_delay_s: f32,
    /// Total elapsed seconds from strike flash to crack arrival.
    pub elapsed_s: f32,
    /// Distance-attenuated peak audio intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// Stereo horizontal pan (`[-1.0, 1.0]`).
    pub pan: f32,
    /// Whether `ReducedMotion` transient softening applies.
    pub reduced_motion: bool,
    /// Listener-local arrival direction in `bevy-binaural-dsp` space (`+X` right, `+Y` up, `-Z` forward).
    pub direction_local_dsp: [f32; 3],
    /// Pre-configured binaural spatial parameters ready for `BinauralSpatialProcessor`.
    pub spatial_params: SpatialDspParams,
    /// Validated `ef-audio-playback-bridge` thunder synthesis descriptor.
    pub audio_event: ThunderAudioEvent,
}

/// ECS resource buffering in-flight lightning acoustic wavefronts travelling at `343.0 m/s`.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct PendingThunderQueue {
    /// Strikes currently in transit toward the listener.
    pub entries: Vec<PendingThunderEntry>,
    /// Monotonic ID counter for strikes scheduled directly via helper functions.
    pub next_local_strike_id: u64,
    /// Total visual flashes recorded immediately at strike time.
    pub visual_flashes_triggered: u64,
    /// Strike ID of the most recent visual flash.
    pub last_flash_strike_id: Option<u64>,
    /// Total thunder cracks that have completed travel and fired.
    pub cracks_fired: u64,
    /// Most recent thunder crack fired (convenient for inspection and HUD feedback).
    pub last_ready_thunder: Option<ThunderCrackReadyEvent>,
}

impl PendingThunderQueue {
    /// Creates an empty thunder delay queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of strikes currently waiting for acoustic arrival.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no strikes are in flight.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Schedules a strike directly from its nearest 3D world position using the default
    /// right-handed listener orientation (`forward = -Z`, `up = +Y`).
    ///
    /// Computes `dist = (bolt_nearest_pos - listener_pos).length()` and
    /// `delay_s = dist / 343.0`, immediately marking the visual flash as triggered.
    pub fn schedule_thunder_from_bolt_world_pos(
        &mut self,
        bolt_nearest_pos: [f32; 3],
        listener_pos: [f32; 3],
        intensity: f32,
        reduced_motion: bool,
    ) -> PendingThunderEntry {
        self.schedule_thunder_from_bolt_oriented(
            bolt_nearest_pos,
            listener_pos,
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            intensity,
            reduced_motion,
        )
    }

    /// Schedules a strike with explicit listener orientation for exact binaural bearing/elevation.
    pub fn schedule_thunder_from_bolt_oriented(
        &mut self,
        bolt_nearest_pos: [f32; 3],
        listener_pos: [f32; 3],
        listener_forward: [f32; 3],
        listener_up: [f32; 3],
        intensity: f32,
        reduced_motion: bool,
    ) -> PendingThunderEntry {
        self.next_local_strike_id = self.next_local_strike_id.wrapping_add(1);
        let entry = schedule_thunder_from_bolt_oriented(
            self.next_local_strike_id,
            bolt_nearest_pos,
            listener_pos,
            listener_forward,
            listener_up,
            intensity,
            reduced_motion,
        );
        self.enqueue(entry.clone());
        entry
    }

    /// Enqueues a [`bevy_weather_core::ThunderEvent`], optionally using `active_bolt` to
    /// derive the nearest 3D point along the branching bolt channel.
    pub fn enqueue_weather_thunder_event(
        &mut self,
        event: &ThunderEvent,
        listener_pos: [f32; 3],
        listener_forward: [f32; 3],
        listener_up: [f32; 3],
        active_bolt: Option<&LightningBoltGeometry>,
        reduced_motion: bool,
    ) -> PendingThunderEntry {
        let lp = AcousticVec3::from_array(listener_pos).sanitize();
        let distance_m = sanitize_distance(event.distance_m);
        let delay_s = distance_m / SPEED_OF_SOUND_MPS;

        // Recover exact 3D bolt point when geometry matches the strike; otherwise reconstruct
        // from listener position, horizontal distance, and pan while preserving exact distance_m.
        let bolt_pos = if let Some(bolt) = active_bolt
            && let Some(nearest) = nearest_point_on_bolt(bolt, lp)
        {
            nearest
        } else {
            let pan = clamp_pan(event.pan);
            let z_sign = if listener_forward[2] > 0.0 { 1.0 } else { -1.0 };
            let cos_z = (1.0 - pan * pan).max(0.0).sqrt() * z_sign;
            let dx = pan * distance_m;
            let dz = cos_z * distance_m;
            AcousticVec3::new(lp.x() + dx, lp.y(), lp.z() + dz)
        };

        let to_bolt = bolt_pos - lp;
        let dir_world = to_bolt.normalize_or(AcousticVec3::FORWARD);
        let pose = ListenerPose::new(
            lp,
            AcousticVec3::from_array(listener_forward).sanitize(),
            AcousticVec3::from_array(listener_up).sanitize(),
            AcousticVec3::ZERO,
        );
        let dir_dsp = raytracer_dir_to_binaural_dir(pose.local_direction(dir_world));
        let intensity = clamp_unit(event.peak_intensity);
        let pan = clamp_pan(event.pan);
        let audio_event = ThunderAudioEvent::from_distance(distance_m, intensity, pan);

        let entry = PendingThunderEntry {
            strike_id: event.strike_id,
            bolt_world_pos: bolt_pos.to_array(),
            listener_pos_at_strike: lp.to_array(),
            distance_m,
            total_delay_s: delay_s,
            remaining_s: delay_s,
            intensity,
            pan,
            reduced_motion,
            visual_flash_triggered: true,
            direction_local_dsp: dir_dsp,
            audio_event,
        };
        self.enqueue(entry.clone());
        entry
    }

    /// Inserts a pre-built entry and immediately marks its visual flash as triggered.
    pub fn enqueue(&mut self, entry: PendingThunderEntry) {
        if self.entries.len() >= MAX_PENDING_THUNDER_ENTRIES {
            let excess = self.entries.len().saturating_add(1) - MAX_PENDING_THUNDER_ENTRIES;
            self.entries.drain(0..excess);
        }
        self.visual_flashes_triggered = self.visual_flashes_triggered.wrapping_add(1);
        self.last_flash_strike_id = Some(entry.strike_id);
        self.entries.push(entry);
    }

    /// Advances all pending countdowns by `dt_s` and drains any ready [`ThunderCrackReadyEvent`]s.
    pub fn tick(&mut self, dt_s: f32) -> Vec<ThunderCrackReadyEvent> {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        let mut ready = Vec::new();
        let mut i = 0usize;
        while i < self.entries.len() {
            self.entries[i].remaining_s -= dt;
            if !self.entries[i].remaining_s.is_finite()
                || self.entries[i].remaining_s <= COUNTDOWN_EPSILON_S
            {
                let entry = self.entries.swap_remove(i);
                let raw_elapsed = entry.total_delay_s - entry.remaining_s;
                let elapsed_s = if raw_elapsed.is_finite() {
                    raw_elapsed.max(0.0)
                } else if entry.total_delay_s.is_finite() {
                    entry.total_delay_s.max(0.0)
                } else {
                    0.0
                };
                let event = build_crack_ready_event(entry, elapsed_s);
                self.cracks_fired = self.cracks_fired.wrapping_add(1);
                self.last_ready_thunder = Some(event.clone());
                ready.push(event);
            } else {
                i += 1;
            }
        }
        ready
    }
}

/// Pure helper computing a [`PendingThunderEntry`] from exact 3D bolt and listener positions.
///
/// Uses the default listener basis (`forward = -Z`, `up = +Y`).
#[must_use]
pub fn schedule_thunder_from_bolt_world_pos(
    bolt_nearest_pos: [f32; 3],
    listener_pos: [f32; 3],
    intensity: f32,
    reduced_motion: bool,
) -> PendingThunderEntry {
    schedule_thunder_from_bolt_oriented(
        1,
        bolt_nearest_pos,
        listener_pos,
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        intensity,
        reduced_motion,
    )
}

/// Pure helper computing a [`PendingThunderEntry`] with explicit listener orientation.
#[must_use]
pub fn schedule_thunder_from_bolt_oriented(
    strike_id: u64,
    bolt_nearest_pos: [f32; 3],
    listener_pos: [f32; 3],
    listener_forward: [f32; 3],
    listener_up: [f32; 3],
    intensity: f32,
    reduced_motion: bool,
) -> PendingThunderEntry {
    let bp = AcousticVec3::from_array(bolt_nearest_pos).sanitize();
    let lp = AcousticVec3::from_array(listener_pos).sanitize();
    let delta = bp - lp;
    // Compute Euclidean distance in f64 so extreme finite bolt coordinates saturate
    // to the 50 km horizon instead of overflowing f32 squared length to +Inf -> 0.0 m.
    let dx = f64::from(bp.x()) - f64::from(lp.x());
    let dy = f64::from(bp.y()) - f64::from(lp.y());
    let dz = f64::from(bp.z()) - f64::from(lp.z());
    let dist_sq = dx * dx + dy * dy + dz * dz;
    let distance_m = if dist_sq.is_finite() {
        dist_sq.sqrt().clamp(0.0, 50_000.0) as f32
    } else if dx.is_finite() && dy.is_finite() && dz.is_finite() {
        50_000.0
    } else {
        0.0
    };
    let delay_s = distance_m / SPEED_OF_SOUND_MPS;

    let dir_world = delta.normalize_or(AcousticVec3::FORWARD);
    let pose = ListenerPose::new(
        lp,
        AcousticVec3::from_array(listener_forward).sanitize(),
        AcousticVec3::from_array(listener_up).sanitize(),
        AcousticVec3::ZERO,
    );
    let dir_local_dsp = raytracer_dir_to_binaural_dir(pose.local_direction(dir_world));
    let pan = clamp_pan(dir_local_dsp[0]);
    let safe_intensity = clamp_unit(intensity);
    let audio_event = ThunderAudioEvent::from_distance(distance_m, safe_intensity, pan);

    PendingThunderEntry {
        strike_id,
        bolt_world_pos: bp.to_array(),
        listener_pos_at_strike: lp.to_array(),
        distance_m,
        total_delay_s: delay_s,
        remaining_s: delay_s,
        intensity: safe_intensity,
        pan,
        reduced_motion,
        visual_flash_triggered: true,
        direction_local_dsp: dir_local_dsp,
        audio_event,
    }
}

/// Computes the nearest point on a finite 3D line segment `[a, b]` to `p`.
#[must_use]
pub fn nearest_point_on_segment(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let av = AcousticVec3::from_array(a).sanitize();
    let bv = AcousticVec3::from_array(b).sanitize();
    let pv = AcousticVec3::from_array(p).sanitize();
    // Use f64 so extreme finite f32 coordinates (e.g. 1e25 or f32::MAX) do not
    // overflow squared length to +Inf and yield Inf / Inf = NaN.
    let ax = f64::from(av.x());
    let ay = f64::from(av.y());
    let az = f64::from(av.z());
    let abx = f64::from(bv.x()) - ax;
    let aby = f64::from(bv.y()) - ay;
    let abz = f64::from(bv.z()) - az;
    let len_sq = abx * abx + aby * aby + abz * abz;
    if !len_sq.is_finite() || len_sq <= 1.0e-8 {
        return av.to_array();
    }
    let apx = f64::from(pv.x()) - ax;
    let apy = f64::from(pv.y()) - ay;
    let apz = f64::from(pv.z()) - az;
    let dot = apx * abx + apy * aby + apz * abz;
    let t = if dot.is_finite() {
        (dot / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let rx = (ax + abx * t) as f32;
    let ry = (ay + aby * t) as f32;
    let rz = (az + abz * t) as f32;
    if rx.is_finite() && ry.is_finite() && rz.is_finite() {
        [rx, ry, rz]
    } else {
        av.to_array()
    }
}

/// Finds the closest point along any segment of a procedural lightning bolt.
#[must_use]
pub fn nearest_point_on_bolt(
    bolt: &LightningBoltGeometry,
    listener_pos: AcousticVec3,
) -> Option<AcousticVec3> {
    let lp = listener_pos.sanitize().to_array();
    let lx = f64::from(lp[0]);
    let ly = f64::from(lp[1]);
    let lz = f64::from(lp[2]);
    let mut best_dist_sq = f64::INFINITY;
    let mut best_pt = None;
    for seg in &bolt.segments {
        let cand_arr = nearest_point_on_segment(seg.start, seg.end, lp);
        let dx = f64::from(cand_arr[0]) - lx;
        let dy = f64::from(cand_arr[1]) - ly;
        let dz = f64::from(cand_arr[2]) - lz;
        let d_sq = dx * dx + dy * dy + dz * dz;
        if d_sq.is_finite() && (best_pt.is_none() || d_sq < best_dist_sq) {
            best_dist_sq = d_sq;
            best_pt = Some(AcousticVec3::from_array(cand_arr));
        }
    }
    best_pt
}

fn build_crack_ready_event(entry: PendingThunderEntry, elapsed_s: f32) -> ThunderCrackReadyEvent {
    let air = compute_air_absorption(entry.distance_m);
    let dist_atten = 1.0 / (1.0 + entry.distance_m / 350.0);
    let base_gain = (entry.intensity * dist_atten).clamp(0.0, 1.0);
    let direct_gain = [
        (air.low * base_gain).clamp(0.0, 1.0),
        (air.mid * base_gain).clamp(0.0, 1.0),
        (air.high * base_gain).clamp(0.0, 1.0),
    ];
    let raw_cutoff = (7_500.0 / (1.0 + entry.distance_m / 240.0))
        .clamp(MIN_MUFFLE_CUTOFF_HZ, MAX_MUFFLE_CUTOFF_HZ);
    let muffle_cutoff_hz = if entry.reduced_motion {
        raw_cutoff.min(1_250.0)
    } else {
        raw_cutoff
    };

    let spatial_params = SpatialDspParams {
        direction_local: entry.direction_local_dsp,
        direct_gain,
        muffle_cutoff_hz,
        // Propagation delay was already honored by PendingThunderQueue.
        propagation_delay_s: 0.0,
        doppler_ratio: 1.0,
        early_taps: Vec::new(),
        rt60_s: [1.8, 1.4, 0.9],
        room_volume_m3: 2_500.0,
        outdoor_factor: 0.85,
    };

    ThunderCrackReadyEvent {
        strike_id: entry.strike_id,
        bolt_world_pos: entry.bolt_world_pos,
        distance_m: entry.distance_m,
        scheduled_delay_s: entry.total_delay_s,
        elapsed_s,
        intensity: entry.intensity,
        pan: entry.pan,
        reduced_motion: entry.reduced_motion,
        direction_local_dsp: entry.direction_local_dsp,
        spatial_params,
        audio_event: entry.audio_event,
    }
}

#[inline]
fn sanitize_distance(distance_m: f32) -> f32 {
    if distance_m.is_finite() {
        distance_m.clamp(0.0, 50_000.0)
    } else {
        0.0
    }
}

#[inline]
fn clamp_pan(pan: f32) -> f32 {
    if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
