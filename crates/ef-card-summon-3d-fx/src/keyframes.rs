//! Deterministic integer/fixed-point keyframes, interpolation curves, and sampled frame states.

use serde::{Deserialize, Serialize};

use crate::types::{
    Fnv1aHasher, FxMode, HsrVfxProfile, PowerToughness, Rgba8, TimelineKind, Vec3Mm, lerp_i32,
    lerp_u16,
};

/// Fixed-point easing curve evaluated strictly with integer arithmetic (zero float drift).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EaseCurve {
    Linear,
    EaseOutCubic,
    EaseInOutQuad,
    BackOutOvershoot,
    SpringSnap,
    Step,
}

impl EaseCurve {
    /// Evaluate easing curve for `t_permille` in `[0, 1000]`. Output is in `[0, 1000]`
    /// (except `BackOutOvershoot` which peaks briefly above 1000 before settling at 1000,
    /// clamped to `[0, 1120]` for safe fixed-point overshoot).
    #[must_use]
    pub fn eval_permille(self, t_permille: u16) -> u16 {
        let t = u64::from(t_permille.min(1000));
        match self {
            Self::Linear => t as u16,
            Self::Step => {
                if t >= 1000 {
                    1000
                } else {
                    0
                }
            }
            Self::EaseOutCubic => {
                let inv = 1000 - t;
                let inv3 = (inv * inv * inv) / 1_000_000;
                (1000 - inv3) as u16
            }
            Self::EaseInOutQuad => {
                if t < 500 {
                    ((2 * t * t) / 1000) as u16
                } else {
                    let inv = 1000 - t;
                    (1000 - (2 * inv * inv) / 1000) as u16
                }
            }
            Self::BackOutOvershoot => {
                let inv = 1000_i64 - t as i64;
                // Mild overshoot (~1080 max) settling cleanly at 1000 when t == 1000.
                let base = 1000_i64 - (inv * inv * inv) / 1_000_000;
                let bump = (inv * t as i64 * (1000_i64 - inv)) / 1_250_000;
                (base + bump).clamp(0, 1120) as u16
            }
            Self::SpringSnap => {
                if t >= 1000 {
                    1000
                } else if t < 650 {
                    let inv = 650 - t;
                    let v = 1080 - (inv * inv * 1080) / (650 * 650);
                    v as u16
                } else {
                    let u = t - 650;
                    (1080 - (80 * u) / 350) as u16
                }
            }
        }
    }
}

/// Portal-ring rise & spin keyframe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PortalRingKeyframe {
    pub time_ms: u32,
    pub radius_mm: i32,
    pub elevation_mm: i32,
    pub rotation_deg_x10: i32,
    pub opacity_permille: u16,
    pub ring_count: u8,
    pub curve: EaseCurve,
}

/// Hologram wireframe-to-solid materialization keyframe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HologramKeyframe {
    pub time_ms: u32,
    pub position_mm: Vec3Mm,
    pub scale_permille: u16,
    pub scanline_progress_permille: u16,
    pub wireframe_opacity_permille: u16,
    pub solid_opacity_permille: u16,
    pub glitch_intensity_permille: u16,
    pub curve: EaseCurve,
}

/// Elemental burst overlay keyframe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ElementalBurstKeyframe {
    pub time_ms: u32,
    pub emitter_count: u16,
    pub burst_radius_mm: i32,
    pub intensity_permille: u16,
    pub color: Rgba8,
    pub shader_id: String,
    pub curve: EaseCurve,
}

/// Camera impulse, zoom rail, and micro-shake keyframe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CameraImpulseKeyframe {
    pub time_ms: u32,
    pub offset_mm: Vec3Mm,
    pub zoom_permille: u16,
    pub shake_amp_mm: i32,
    pub fov_delta_x10: i32,
    pub focus_weight_permille: u16,
    pub curve: EaseCurve,
}

/// Audio bus channel for synchronized voice, SFX, and OST cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioChannel {
    Voice,
    Sfx,
    OstStinger,
    MusicDuckBus,
}

impl AudioChannel {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Voice => 0,
            Self::Sfx => 1,
            Self::OstStinger => 2,
            Self::MusicDuckBus => 3,
        }
    }
}

/// Synchronized voice/SFX/music cue trigger fired once when timeline crosses `offset_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AudioCueTrigger {
    pub cue_id: String,
    pub channel: AudioChannel,
    pub offset_ms: u32,
    pub volume_permille: u16,
    pub duck_db_x10: i16,
}

impl AudioCueTrigger {
    pub fn hash_into(&self, h: &mut Fnv1aHasher) {
        h.write_str(&self.cue_id);
        h.write_u8(self.channel.as_u8());
        h.write_u32(self.offset_ms);
        h.write_u16(self.volume_permille);
        h.write_bytes(&self.duck_db_x10.to_le_bytes());
    }
}

/// Floating P/T, keyword, and monolith stack-count nameplate attached to the hologram.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FloatingNameplate {
    pub card_name: String,
    pub power_toughness: Option<PowerToughness>,
    pub loyalty_or_counters: Option<i32>,
    pub keywords: Vec<String>,
    pub stack_badge: String,
    pub offset_mm: Vec3Mm,
    pub opacity_permille: u16,
    pub scale_permille: u16,
}

impl FloatingNameplate {
    pub fn hash_into(&self, h: &mut Fnv1aHasher) {
        h.write_str(&self.card_name);
        match self.power_toughness {
            Some(pt) => {
                h.write_u8(1);
                h.write_i32(pt.power);
                h.write_i32(pt.toughness);
            }
            None => h.write_u8(0),
        }
        match self.loyalty_or_counters {
            Some(v) => {
                h.write_u8(1);
                h.write_i32(v);
            }
            None => h.write_u8(0),
        }
        h.write_u16(self.keywords.len() as u16);
        for kw in &self.keywords {
            h.write_str(kw);
        }
        h.write_str(&self.stack_badge);
        self.offset_mm.hash_into(h);
        h.write_u16(self.opacity_permille);
        h.write_u16(self.scale_permille);
    }
}

/// Evaluated instantaneous pose of a timeline at a given `elapsed_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampledTimelinePose {
    pub timeline_id: u64,
    pub kind: TimelineKind,
    pub mode: FxMode,
    pub elapsed_ms: u32,
    pub progress_permille: u16,
    pub portal_radius_mm: i32,
    pub portal_elevation_mm: i32,
    pub portal_rotation_deg_x10: i32,
    pub portal_opacity_permille: u16,
    pub hologram_pos_mm: Vec3Mm,
    pub hologram_scale_permille: u16,
    pub wireframe_opacity_permille: u16,
    pub solid_opacity_permille: u16,
    pub scanline_progress_permille: u16,
    pub glitch_intensity_permille: u16,
    pub active_emitters: u16,
    pub burst_intensity_permille: u16,
    pub camera_offset_mm: Vec3Mm,
    pub camera_zoom_permille: u16,
    pub camera_shake_amp_mm: i32,
    pub nameplate_opacity_permille: u16,
}

impl SampledTimelinePose {
    pub fn hash_into(&self, h: &mut Fnv1aHasher) {
        h.write_u64(self.timeline_id);
        h.write_u8(self.kind.as_u8());
        h.write_u8(self.mode.as_u8());
        h.write_u32(self.elapsed_ms);
        h.write_u16(self.progress_permille);
        h.write_i32(self.portal_radius_mm);
        h.write_i32(self.portal_elevation_mm);
        h.write_i32(self.portal_rotation_deg_x10);
        h.write_u16(self.portal_opacity_permille);
        self.hologram_pos_mm.hash_into(h);
        h.write_u16(self.hologram_scale_permille);
        h.write_u16(self.wireframe_opacity_permille);
        h.write_u16(self.solid_opacity_permille);
        h.write_u16(self.scanline_progress_permille);
        h.write_u16(self.glitch_intensity_permille);
        h.write_u16(self.active_emitters);
        h.write_u16(self.burst_intensity_permille);
        self.camera_offset_mm.hash_into(h);
        h.write_u16(self.camera_zoom_permille);
        h.write_i32(self.camera_shake_amp_mm);
        h.write_u16(self.nameplate_opacity_permille);
    }
}

/// Complete keyframed 3D summon, combat clash, or spell-stack choreography timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummonTimeline {
    pub id: u64,
    pub kind: TimelineKind,
    pub card_id: u64,
    pub card_name: String,
    pub owner_seat: u8,
    pub profile: HsrVfxProfile,
    pub mode: FxMode,
    pub total_duration_ms: u32,
    pub elapsed_ms: u32,
    pub frame_cost_us: u32,
    pub max_emitters: u16,
    pub stack_count: u32,
    pub portal_track: Vec<PortalRingKeyframe>,
    pub hologram_track: Vec<HologramKeyframe>,
    pub burst_track: Vec<ElementalBurstKeyframe>,
    pub camera_track: Vec<CameraImpulseKeyframe>,
    pub audio_cues: Vec<AudioCueTrigger>,
    pub nameplate: FloatingNameplate,
}

impl SummonTimeline {
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.elapsed_ms >= self.total_duration_ms
    }

    #[must_use]
    pub fn progress_permille(&self) -> u16 {
        if self.total_duration_ms == 0 {
            return 1000;
        }
        ((u64::from(self.elapsed_ms.min(self.total_duration_ms)) * 1000)
            / u64::from(self.total_duration_ms)) as u16
    }

    /// Evaluate the timeline pose deterministically at `self.elapsed_ms`.
    #[must_use]
    pub fn sample(&self) -> SampledTimelinePose {
        let t = self.elapsed_ms.min(self.total_duration_ms);
        let (portal_radius_mm, portal_elevation_mm, portal_rotation_deg_x10, portal_opacity) =
            sample_portal(&self.portal_track, t);
        let (hologram_pos_mm, hologram_scale, wireframe_op, solid_op, scanline, glitch) =
            sample_hologram(&self.hologram_track, t);
        let (raw_emitters, burst_intensity) = sample_burst(&self.burst_track, t);
        let (camera_offset_mm, camera_zoom, camera_shake) = sample_camera(&self.camera_track, t);
        let progress = self.progress_permille();
        let nameplate_opacity = if progress < 150 {
            ((u32::from(progress) * 1000) / 150) as u16
        } else if progress > 850 {
            ((u32::from(1000 - progress) * 1000) / 150) as u16
        } else {
            1000
        };

        SampledTimelinePose {
            timeline_id: self.id,
            kind: self.kind,
            mode: self.mode,
            elapsed_ms: t,
            progress_permille: progress,
            portal_radius_mm,
            portal_elevation_mm,
            portal_rotation_deg_x10,
            portal_opacity_permille: portal_opacity,
            hologram_pos_mm,
            hologram_scale_permille: hologram_scale,
            wireframe_opacity_permille: wireframe_op,
            solid_opacity_permille: solid_op,
            scanline_progress_permille: scanline,
            glitch_intensity_permille: glitch,
            active_emitters: raw_emitters.min(self.max_emitters),
            burst_intensity_permille: burst_intensity,
            camera_offset_mm,
            camera_zoom_permille: camera_zoom,
            camera_shake_amp_mm: camera_shake,
            nameplate_opacity_permille: nameplate_opacity,
        }
    }

    /// Demote this timeline down one fidelity tier and clamp its emitters/cost/camera impulse.
    pub fn demote_mode(&mut self) {
        let next = self.mode.demote();
        if next == self.mode {
            return;
        }
        self.mode = next;
        self.frame_cost_us = next.frame_cost_us();
        self.max_emitters = self.max_emitters.min(next.emitter_cap());
        for kf in &mut self.burst_track {
            kf.emitter_count = kf.emitter_count.min(self.max_emitters);
        }
        if matches!(next, FxMode::MicroFlash | FxMode::BatchedBanner) {
            self.camera_track.clear();
            let shortened = match next {
                FxMode::MicroFlash => 220,
                FxMode::BatchedBanner => 160,
                _ => self.total_duration_ms,
            };
            if self.total_duration_ms > shortened {
                self.total_duration_ms = shortened;
            }
            for cue in &mut self.audio_cues {
                cue.offset_ms = cue.offset_ms.min(self.total_duration_ms);
            }
        }
    }

    /// Collect audio cues triggered in the half-open window `(prev_ms, new_ms]`,
    /// or `[0, new_ms]` when `include_zero` is true.
    pub fn collect_triggered_cues(
        &self,
        prev_ms: u32,
        new_ms: u32,
        include_zero: bool,
    ) -> Vec<AudioCueTrigger> {
        self.audio_cues
            .iter()
            .filter(|cue| {
                if include_zero && cue.offset_ms == 0 {
                    true
                } else {
                    cue.offset_ms > prev_ms && cue.offset_ms <= new_ms
                }
            })
            .cloned()
            .collect()
    }

    /// Compute deterministic FNV-1a 64-bit digest covering structure, tracks, and state.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let mut h = Fnv1aHasher::new();
        h.write_u64(self.id);
        h.write_u8(self.kind.as_u8());
        h.write_u64(self.card_id);
        h.write_str(&self.card_name);
        h.write_u8(self.owner_seat);
        self.profile.hash_into(&mut h);
        h.write_u8(self.mode.as_u8());
        h.write_u32(self.total_duration_ms);
        h.write_u32(self.elapsed_ms);
        h.write_u32(self.frame_cost_us);
        h.write_u16(self.max_emitters);
        h.write_u32(self.stack_count);
        h.write_u16(self.portal_track.len() as u16);
        for p in &self.portal_track {
            h.write_u32(p.time_ms);
            h.write_i32(p.radius_mm);
            h.write_i32(p.elevation_mm);
            h.write_i32(p.rotation_deg_x10);
            h.write_u16(p.opacity_permille);
            h.write_u8(p.ring_count);
        }
        h.write_u16(self.hologram_track.len() as u16);
        for hg in &self.hologram_track {
            h.write_u32(hg.time_ms);
            hg.position_mm.hash_into(&mut h);
            h.write_u16(hg.scale_permille);
            h.write_u16(hg.scanline_progress_permille);
            h.write_u16(hg.wireframe_opacity_permille);
            h.write_u16(hg.solid_opacity_permille);
            h.write_u16(hg.glitch_intensity_permille);
        }
        h.write_u16(self.burst_track.len() as u16);
        for b in &self.burst_track {
            h.write_u32(b.time_ms);
            h.write_u16(b.emitter_count);
            h.write_i32(b.burst_radius_mm);
            h.write_u16(b.intensity_permille);
            b.color.hash_into(&mut h);
            h.write_str(&b.shader_id);
        }
        h.write_u16(self.camera_track.len() as u16);
        for c in &self.camera_track {
            h.write_u32(c.time_ms);
            c.offset_mm.hash_into(&mut h);
            h.write_u16(c.zoom_permille);
            h.write_i32(c.shake_amp_mm);
            h.write_i32(c.fov_delta_x10);
            h.write_u16(c.focus_weight_permille);
        }
        h.write_u16(self.audio_cues.len() as u16);
        for cue in &self.audio_cues {
            cue.hash_into(&mut h);
        }
        self.nameplate.hash_into(&mut h);
        h.finish()
    }
}

fn segment_t(start_ms: u32, end_ms: u32, now_ms: u32, curve: EaseCurve) -> u16 {
    if end_ms <= start_ms {
        return 1000;
    }
    let linear =
        ((u64::from(now_ms.saturating_sub(start_ms)) * 1000) / u64::from(end_ms - start_ms)) as u16;
    curve.eval_permille(linear.min(1000))
}

fn sample_portal(track: &[PortalRingKeyframe], t: u32) -> (i32, i32, i32, u16) {
    let Some(first) = track.first() else {
        return (0, 0, 0, 0);
    };
    if t <= first.time_ms {
        return (
            first.radius_mm,
            first.elevation_mm,
            first.rotation_deg_x10,
            first.opacity_permille,
        );
    }
    for pair in track.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t <= b.time_ms {
            let k = segment_t(a.time_ms, b.time_ms, t, b.curve);
            let k_clamped = k.min(1000);
            return (
                lerp_i32(a.radius_mm, b.radius_mm, k),
                lerp_i32(a.elevation_mm, b.elevation_mm, k),
                lerp_i32(a.rotation_deg_x10, b.rotation_deg_x10, k_clamped),
                lerp_u16(a.opacity_permille, b.opacity_permille, k_clamped),
            );
        }
    }
    let last = &track[track.len() - 1];
    (
        last.radius_mm,
        last.elevation_mm,
        last.rotation_deg_x10,
        last.opacity_permille,
    )
}

fn sample_hologram(track: &[HologramKeyframe], t: u32) -> (Vec3Mm, u16, u16, u16, u16, u16) {
    let Some(first) = track.first() else {
        return (Vec3Mm::default(), 1000, 0, 0, 0, 0);
    };
    if t <= first.time_ms {
        return (
            first.position_mm,
            first.scale_permille,
            first.wireframe_opacity_permille,
            first.solid_opacity_permille,
            first.scanline_progress_permille,
            first.glitch_intensity_permille,
        );
    }
    for pair in track.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t <= b.time_ms {
            let k = segment_t(a.time_ms, b.time_ms, t, b.curve);
            let k_clamped = k.min(1000);
            return (
                a.position_mm.lerp(b.position_mm, k_clamped),
                lerp_u16(a.scale_permille, b.scale_permille, k),
                lerp_u16(
                    a.wireframe_opacity_permille,
                    b.wireframe_opacity_permille,
                    k_clamped,
                ),
                lerp_u16(
                    a.solid_opacity_permille,
                    b.solid_opacity_permille,
                    k_clamped,
                ),
                lerp_u16(
                    a.scanline_progress_permille,
                    b.scanline_progress_permille,
                    k_clamped,
                ),
                lerp_u16(
                    a.glitch_intensity_permille,
                    b.glitch_intensity_permille,
                    k_clamped,
                ),
            );
        }
    }
    let last = &track[track.len() - 1];
    (
        last.position_mm,
        last.scale_permille,
        last.wireframe_opacity_permille,
        last.solid_opacity_permille,
        last.scanline_progress_permille,
        last.glitch_intensity_permille,
    )
}

fn sample_burst(track: &[ElementalBurstKeyframe], t: u32) -> (u16, u16) {
    let Some(first) = track.first() else {
        return (0, 0);
    };
    if t <= first.time_ms {
        return (first.emitter_count, first.intensity_permille);
    }
    for pair in track.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t <= b.time_ms {
            let k = segment_t(a.time_ms, b.time_ms, t, b.curve).min(1000);
            return (
                lerp_u16(a.emitter_count, b.emitter_count, k),
                lerp_u16(a.intensity_permille, b.intensity_permille, k),
            );
        }
    }
    let last = &track[track.len() - 1];
    (last.emitter_count, last.intensity_permille)
}

fn sample_camera(track: &[CameraImpulseKeyframe], t: u32) -> (Vec3Mm, u16, i32) {
    let Some(first) = track.first() else {
        return (Vec3Mm::default(), 1000, 0);
    };
    if t <= first.time_ms {
        return (first.offset_mm, first.zoom_permille, first.shake_amp_mm);
    }
    for pair in track.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t <= b.time_ms {
            let k = segment_t(a.time_ms, b.time_ms, t, b.curve);
            let k_clamped = k.min(1000);
            return (
                a.offset_mm.lerp(b.offset_mm, k_clamped),
                lerp_u16(a.zoom_permille, b.zoom_permille, k),
                lerp_i32(a.shake_amp_mm, b.shake_amp_mm, k_clamped),
            );
        }
    }
    let last = &track[track.len() - 1];
    (last.offset_mm, last.zoom_permille, last.shake_amp_mm)
}
