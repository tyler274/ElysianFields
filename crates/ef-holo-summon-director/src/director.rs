//! Compilation, validation, deterministic playback, and `0 ms` instant tactical skip
//! settlement for Yu-Gi-Oh-style 3D holographic summon sequences.

use serde::{Deserialize, Serialize};

use crate::budget::{BossPhase2Transition, BudgetAudit, TierBudgetSpec, audit_budgets};
use crate::camera::{CameraRailPose, CameraRailSpline, CameraSafeZone, ClearanceAudit};
use crate::error::{HoloSummonError, Result};
use crate::hash::{FNV_OFFSET_BASIS, fnv_bool, fnv_str, fnv_u8, fnv_u64};
use crate::types::{
    AEON_EPIPHANY_STINGER_ID, AnimClipHook, BOSS_PHASE_TWO_STINGER_ID, BoardSnapshot,
    CameraFocusHook, CardTransform, CueKeyframe, CueTrack, DEFAULT_VOICE_DUCK_DB, MusicStateHook,
    PaceMode, SHADER_AEON_EPIPHANY_VEIL, SHADER_HOLOGRAM_AVATAR, SHADER_SUMMON_CIRCLE,
    SHADER_WEAKNESS_BREAK_FLASH, SfxCueHook, SpeakingStateHook, StageSlotHook, SummonPhase,
    SummonTier,
};

/// Input specification describing one holographic summon sequence to compile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonRequest {
    /// Stable logical identifier for the summon sequence.
    pub summon_id: String,
    /// Stage3D actor identifier bound to the holographic avatar.
    pub actor_id: String,
    /// Tabletop permanent object ID owning the summon.
    pub card_object_id: u64,
    /// Spectacle tier scaling camera motion, duration, hitstop, and particle budgets.
    pub tier: SummonTier,
    /// Playback pacing mode (`Cinematic`, `FastTurbo`, or `InstantTacticalSkip`).
    pub pace_mode: PaceMode,
    /// Target Stage3D anchor slot on the tabletop.
    pub slot: StageSlotHook,
    /// Optional Boss Phase 2 transformation payload (required for [`SummonTier::BossPhase2`]).
    pub boss_phase2: Option<BossPhase2Transition>,
    /// Authoritative board state immediately prior to summon settlement.
    pub initial_board: BoardSnapshot,
}

impl SummonRequest {
    /// Constructs a canonical request with a clean baseline board snapshot.
    #[must_use]
    pub fn canonical(
        summon_id: impl Into<String>,
        actor_id: impl Into<String>,
        card_object_id: u64,
        tier: SummonTier,
        pace_mode: PaceMode,
        slot: StageSlotHook,
    ) -> Self {
        let boss_phase2 = match tier {
            SummonTier::BossPhase2 => Some(BossPhase2Transition::canonical(
                "boss_form_phase1",
                "boss_form_phase2_awakened",
            )),
            SummonTier::Standard
            | SummonTier::Signature
            | SummonTier::Ultimate
            | SummonTier::AeonEpiphany => None,
        };
        let initial_form = boss_phase2
            .as_ref()
            .map_or("base_form", |b| b.from_form_id.as_str());
        let initial_board = BoardSnapshot::baseline(card_object_id, slot, initial_form);
        Self {
            summon_id: summon_id.into(),
            actor_id: actor_id.into(),
            card_object_id,
            tier,
            pace_mode,
            slot,
            boss_phase2,
            initial_board,
        }
    }
}

/// Immutable, safe-zone-verified, budget-audited, FNV-1a-sealed summon plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledHoloSummon {
    /// Logical summon identifier.
    pub summon_id: String,
    /// Bound Stage3D actor identifier.
    pub actor_id: String,
    /// Owning tabletop permanent object ID.
    pub card_object_id: u64,
    /// Spectacle tier.
    pub tier: SummonTier,
    /// Applied pace mode.
    pub pace_mode: PaceMode,
    /// Target Stage3D slot.
    pub slot: StageSlotHook,
    /// Total compiled playback duration in milliseconds (`0` for skip mode).
    pub total_duration_ms: u64,
    /// Priority-blocking duration in milliseconds (`0` for skip mode).
    pub blocking_duration_ms: u64,
    /// True when compiled for guaranteed `0 ms` instant tactical skip.
    pub skip_instant: bool,
    /// Validated Catmull-Rom camera rail spline.
    pub camera_rail: CameraRailSpline,
    /// Arena safe-zone collision envelope verified against the camera rail.
    pub safe_zone: CameraSafeZone,
    /// Clearance audit emitted by [`CameraRailSpline::validate`].
    pub clearance_audit: ClearanceAudit,
    /// Hitstop and particle phase budget audit.
    pub budget_audit: BudgetAudit,
    /// Optional validated Boss Phase 2 transformation contract.
    pub boss_phase2: Option<BossPhase2Transition>,
    /// Chronologically sorted choreography cues.
    pub keyframes: Vec<CueKeyframe>,
    /// Authoritative final tabletop board state reached on completion OR instant skip.
    pub final_board: BoardSnapshot,
    /// Bit-exact 64-bit FNV-1a digest of `final_board`.
    pub final_board_digest: u64,
    /// Deterministic 64-bit FNV-1a digest sealing the entire compiled plan.
    pub digest: u64,
}

/// Result returned when invoking [`HoloSummonPlayer::trigger_instant_skip`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkipSettlement {
    /// Playback cursor prior to instant skip in milliseconds.
    pub elapsed_before_skip_ms: u64,
    /// Blocking time remaining after instant skip (always guaranteed `0`).
    pub blocking_after_skip_ms: u64,
    /// Compact non-blocking SFX chime emitted to acknowledge the skip.
    pub compact_sfx: SfxCueHook,
    /// Authoritative final board state immediately applied.
    pub final_board: BoardSnapshot,
    /// Bit-exact 64-bit FNV-1a digest matching full cinematic completion.
    pub final_board_digest: u64,
    /// Final settle cues emitted at `0 ms` skip offset.
    pub settle_cues: Vec<CueKeyframe>,
}

/// Stateful deterministic single-fire player stepping a [`CompiledHoloSummon`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoloSummonPlayer {
    compiled: CompiledHoloSummon,
    elapsed_ms: u64,
    next_index: usize,
    hitstop_remaining_ms: u64,
    skipped_instantly: bool,
    board_settled: bool,
}

impl HoloSummonPlayer {
    /// Creates a new player positioned at `elapsed_ms = 0`.
    #[must_use]
    pub const fn new(compiled: CompiledHoloSummon) -> Self {
        Self {
            compiled,
            elapsed_ms: 0,
            next_index: 0,
            hitstop_remaining_ms: 0,
            skipped_instantly: false,
            board_settled: false,
        }
    }

    /// Returns the logical summon identifier for this player.
    #[must_use]
    pub fn compiled_summon_id(&self) -> &str {
        &self.compiled.summon_id
    }

    /// Advances playback by `dt_ms` and returns every newly due cue strictly once.
    pub fn step_ms(&mut self, dt_ms: u64) -> Vec<CueKeyframe> {
        if self.skipped_instantly {
            return Vec::new();
        }
        self.hitstop_remaining_ms = self.hitstop_remaining_ms.saturating_sub(dt_ms);
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);

        let mut emitted = Vec::new();
        while let Some(kf) = self.compiled.keyframes.get(self.next_index) {
            if kf.time_ms <= self.elapsed_ms {
                if let CueTrack::HitstopPulse { duration_ms, .. } = kf.track {
                    self.hitstop_remaining_ms =
                        self.hitstop_remaining_ms.max(u64::from(duration_ms));
                }
                emitted.push(kf.clone());
                self.next_index += 1;
            } else {
                break;
            }
        }
        if self.is_finished() {
            self.board_settled = true;
        }
        emitted
    }

    /// Triggers guaranteed **`0 ms` instant tactical skip** from any point in playback,
    /// snapping straight to the bit-exact final board state and emitting a compact chime.
    pub fn trigger_instant_skip(&mut self) -> SkipSettlement {
        let elapsed_before_skip_ms = self.elapsed_ms;
        self.elapsed_ms = self.compiled.total_duration_ms;
        self.next_index = self.compiled.keyframes.len();
        self.hitstop_remaining_ms = 0;
        self.skipped_instantly = true;
        self.board_settled = true;

        let settle_cues = build_skip_keyframes(
            self.compiled.tier,
            &self.compiled.actor_id,
            self.compiled.card_object_id,
            self.compiled.slot,
            self.compiled.boss_phase2.as_ref(),
        );

        SkipSettlement {
            elapsed_before_skip_ms,
            blocking_after_skip_ms: 0,
            compact_sfx: self.compiled.tier.compact_skip_sfx(),
            final_board: self.compiled.final_board.clone(),
            final_board_digest: self.compiled.final_board_digest,
            settle_cues,
        }
    }

    /// Current camera pose along the spline (`Completed` settled pose once finished or skipped).
    #[must_use]
    pub fn current_camera_pose(&self) -> CameraRailPose {
        if self.skipped_instantly || self.compiled.total_duration_ms == 0 {
            return self.compiled.camera_rail.sample(1.0);
        }
        #[allow(clippy::cast_precision_loss)]
        let u = (self.elapsed_ms as f64 / self.compiled.total_duration_ms as f64).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation)]
        self.compiled.camera_rail.sample(u as f32)
    }

    /// Elapsed playback time in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Remaining active hitstop freeze duration in milliseconds.
    #[must_use]
    pub const fn hitstop_remaining_ms(&self) -> u64 {
        self.hitstop_remaining_ms
    }

    /// True once all cues fired and blocking time elapsed, or after instant skip.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.skipped_instantly
            || (self.next_index >= self.compiled.keyframes.len()
                && self.elapsed_ms >= self.compiled.blocking_duration_ms)
    }

    /// True when the sequence ended via [`Self::trigger_instant_skip`].
    #[must_use]
    pub const fn was_skipped_instantly(&self) -> bool {
        self.skipped_instantly
    }

    /// Normalized playback progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.skipped_instantly || self.compiled.total_duration_ms == 0 {
            return 1.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let ratio = self.elapsed_ms as f64 / self.compiled.total_duration_ms as f64;
        #[allow(clippy::cast_possible_truncation)]
        {
            ratio.clamp(0.0, 1.0) as f32
        }
    }

    /// Authoritative board state once finished or skipped (`None` while still mid-playback).
    #[must_use]
    pub const fn settled_board(&self) -> Option<&BoardSnapshot> {
        if self.board_settled {
            Some(&self.compiled.final_board)
        } else {
            None
        }
    }

    /// Immutable reference to the underlying compiled plan.
    #[must_use]
    pub const fn compiled(&self) -> &CompiledHoloSummon {
        &self.compiled
    }
}

pub(crate) fn is_invisible_or_bidi_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

pub(crate) fn is_blank_or_invisible(s: &str) -> bool {
    !s.chars()
        .any(|ch| !ch.is_whitespace() && !ch.is_control() && !is_invisible_or_bidi_char(ch))
}

/// Compiles, validates safe-zone clearance, audits phase budgets, and seals a [`CompiledHoloSummon`].
pub fn compile_holo_summon(
    req: &SummonRequest,
    safe_zone: &CameraSafeZone,
) -> Result<CompiledHoloSummon> {
    if is_blank_or_invisible(&req.summon_id) {
        return Err(HoloSummonError::EmptyIdentifier { field: "summon_id" });
    }
    if is_blank_or_invisible(&req.actor_id) {
        return Err(HoloSummonError::EmptyIdentifier { field: "actor_id" });
    }
    if req.tier == SummonTier::BossPhase2 && req.boss_phase2.is_none() {
        return Err(HoloSummonError::InvalidBossPhase2(
            "boss_phase_2 tier requires a BossPhase2Transition payload".to_owned(),
        ));
    }
    if let Some(p2) = &req.boss_phase2 {
        p2.validate(req.tier)?;
    }

    let anchor = req.slot.anchor_position();
    let base_duration = req.tier.cinematic_duration_ms();
    let (total_duration_ms, blocking_duration_ms, skip_instant, camera_rail, mut keyframes) =
        match req.pace_mode {
            PaceMode::InstantTacticalSkip => (
                0,
                0,
                true,
                CameraRailSpline::instant_skip_settled(req.tier, anchor),
                build_skip_keyframes(
                    req.tier,
                    &req.actor_id,
                    req.card_object_id,
                    req.slot,
                    req.boss_phase2.as_ref(),
                ),
            ),
            PaceMode::Cinematic | PaceMode::FastTurbo => {
                let scaled_total = req.pace_mode.scale_duration_ms(base_duration);
                let raw = build_cinematic_keyframes(
                    req.tier,
                    &req.actor_id,
                    req.card_object_id,
                    req.slot,
                    req.boss_phase2.as_ref(),
                );
                let scaled = raw
                    .into_iter()
                    .map(|mut kf| {
                        kf.time_ms = req
                            .pace_mode
                            .scale_duration_ms(kf.time_ms)
                            .min(scaled_total);
                        kf
                    })
                    .collect();
                (
                    scaled_total,
                    scaled_total,
                    false,
                    CameraRailSpline::for_tier(req.tier, anchor),
                    scaled,
                )
            }
        };

    keyframes.sort_by(|a, b| {
        a.time_ms
            .cmp(&b.time_ms)
            .then_with(|| a.track.sort_rank().cmp(&b.track.sort_rank()))
            .then_with(|| a.label.cmp(&b.label))
    });

    let clearance_audit = camera_rail.validate(safe_zone)?;
    let budget_spec = TierBudgetSpec::for_tier(req.tier);
    let budget_audit = audit_budgets(&keyframes, &budget_spec)?;

    let final_board = compute_final_board(req);
    validate_board_finiteness(&final_board)?;
    let final_board_digest = final_board.digest();

    let mut compiled = CompiledHoloSummon {
        summon_id: req.summon_id.clone(),
        actor_id: req.actor_id.clone(),
        card_object_id: req.card_object_id,
        tier: req.tier,
        pace_mode: req.pace_mode,
        slot: req.slot,
        total_duration_ms,
        blocking_duration_ms,
        skip_instant,
        camera_rail,
        safe_zone: safe_zone.clone(),
        clearance_audit,
        budget_audit,
        boss_phase2: req.boss_phase2.clone(),
        keyframes,
        final_board,
        final_board_digest,
        digest: 0,
    };
    compiled.digest = compute_compiled_digest(&compiled);
    Ok(compiled)
}

/// Validates ordering, bounds, skip zero-blocking invariant, safe-zone clearance,
/// budgets, Boss Phase 2 invariants, finiteness, and both FNV-1a digests.
pub fn validate_holo_summon(compiled: &CompiledHoloSummon) -> Result<()> {
    if is_blank_or_invisible(&compiled.summon_id) {
        return Err(HoloSummonError::EmptyIdentifier { field: "summon_id" });
    }
    if is_blank_or_invisible(&compiled.actor_id) {
        return Err(HoloSummonError::EmptyIdentifier { field: "actor_id" });
    }
    if compiled.pace_mode == PaceMode::InstantTacticalSkip
        && (compiled.blocking_duration_ms != 0
            || compiled.total_duration_ms != 0
            || !compiled.skip_instant)
    {
        return Err(HoloSummonError::SkipModeBlocks {
            actual_ms: compiled
                .blocking_duration_ms
                .max(compiled.total_duration_ms),
        });
    }
    if compiled.tier == SummonTier::BossPhase2 && compiled.boss_phase2.is_none() {
        return Err(HoloSummonError::InvalidBossPhase2(
            "boss_phase_2 tier requires a BossPhase2Transition payload".to_owned(),
        ));
    }
    if let Some(p2) = &compiled.boss_phase2 {
        p2.validate(compiled.tier)?;
    }

    let mut prev_ms = 0_u64;
    for (index, kf) in compiled.keyframes.iter().enumerate() {
        if index > 0 && kf.time_ms < prev_ms {
            return Err(HoloSummonError::OutOfOrder {
                index,
                prev_ms,
                curr_ms: kf.time_ms,
            });
        }
        if kf.time_ms > compiled.total_duration_ms {
            return Err(HoloSummonError::TimestampPastEnd {
                index,
                time_ms: kf.time_ms,
                total_duration_ms: compiled.total_duration_ms,
            });
        }
        validate_track_finiteness(index, &kf.track)?;
        prev_ms = kf.time_ms;
    }

    let _ = compiled.camera_rail.validate(&compiled.safe_zone)?;
    let _ = audit_budgets(
        &compiled.keyframes,
        &TierBudgetSpec::for_tier(compiled.tier),
    )?;
    validate_board_finiteness(&compiled.final_board)?;

    let computed_board = compiled.final_board.digest();
    if computed_board != compiled.final_board_digest {
        return Err(HoloSummonError::DigestMismatch {
            scope: "final_board",
            expected: compiled.final_board_digest,
            computed: computed_board,
        });
    }

    let computed_plan = compute_compiled_digest(compiled);
    if computed_plan != compiled.digest {
        return Err(HoloSummonError::DigestMismatch {
            scope: "compiled_holo_summon",
            expected: compiled.digest,
            computed: computed_plan,
        });
    }

    Ok(())
}

/// Computes the deterministic authoritative final board state for `req`,
/// completely independent of [`PaceMode`].
#[must_use]
pub fn compute_final_board(req: &SummonRequest) -> BoardSnapshot {
    let mut board = req.initial_board.clone();
    board.active_card_id = req.card_object_id;
    board.summoned_slot = req.slot;
    board.hologram_materialized = true;
    board.speaking_state = SpeakingStateHook::Idle;
    board.camera_focus = req.tier.final_camera_focus();
    board.music_state = req
        .boss_phase2
        .as_ref()
        .map_or_else(|| req.tier.final_music_state(), |p2| p2.target_music_state);
    board.rig_clip = req
        .boss_phase2
        .as_ref()
        .map_or_else(|| req.tier.final_rig_clip(), |p2| p2.final_rig_clip);

    if let Some(p2) = &req.boss_phase2 {
        board.active_form_id = p2.to_form_id.clone();
        board.counters = board.counters.saturating_add(1);
    }

    let anchor = req.slot.anchor_position();
    if let Some(card) = board
        .card_positions
        .iter_mut()
        .find(|c| c.object_id == req.card_object_id)
    {
        card.position = anchor;
        card.form_id = board.active_form_id.clone();
    } else {
        board.card_positions.push(CardTransform {
            object_id: req.card_object_id,
            owner_seat: 0,
            position: anchor,
            tapped: false,
            form_id: board.active_form_id.clone(),
        });
    }
    board.card_positions.sort_by_key(|c| c.object_id);
    board
}

fn validate_board_finiteness(board: &BoardSnapshot) -> Result<()> {
    for (index, card) in board.card_positions.iter().enumerate() {
        for (axis, v) in card.position.into_iter().enumerate() {
            if !v.is_finite() {
                return Err(HoloSummonError::NonFiniteParameter {
                    index,
                    field: match axis {
                        0 => "card_position.x",
                        1 => "card_position.y",
                        _ => "card_position.z",
                    },
                });
            }
        }
    }
    Ok(())
}

fn validate_track_finiteness(index: usize, track: &CueTrack) -> Result<()> {
    let invalid = match track {
        CueTrack::VfxShader { intensity, .. } if !intensity.is_finite() => Some("intensity"),
        CueTrack::CameraBeat {
            shake_intensity, ..
        } if !shake_intensity.is_finite() => Some("shake_intensity"),
        CueTrack::AudioSfx { duck_music_db, .. } | CueTrack::VoiceLineCue { duck_music_db, .. }
            if !duck_music_db.is_finite() =>
        {
            Some("duck_music_db")
        }
        CueTrack::StageRigCue { scale, .. } if !scale.is_finite() => Some("scale"),
        CueTrack::HitstopPulse { intensity, .. } if !intensity.is_finite() => Some("intensity"),
        _ => None,
    };
    if let Some(field) = invalid {
        return Err(HoloSummonError::NonFiniteParameter { index, field });
    }
    Ok(())
}

fn build_skip_keyframes(
    tier: SummonTier,
    actor_id: &str,
    card_object_id: u64,
    slot: StageSlotHook,
    boss_phase2: Option<&BossPhase2Transition>,
) -> Vec<CueKeyframe> {
    let music_state =
        boss_phase2.map_or_else(|| tier.final_music_state(), |p| p.target_music_state);
    let rig_clip = boss_phase2.map_or_else(|| tier.final_rig_clip(), |p| p.final_rig_clip);
    let scale = boss_phase2.map_or(1.0, |p| p.rematerialize_scale);

    vec![
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::CameraBeat {
                focus: tier.final_camera_focus(),
                shake_intensity: 0.0,
            },
            label: "skip_instant_camera_settle".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::MusicTransition {
                target_state: music_state,
                beat_sync: false,
                stinger_id: None,
            },
            label: "skip_instant_music_settle".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::StageRigCue {
                actor_id: actor_id.to_owned(),
                slot,
                speaking_state: SpeakingStateHook::Idle,
                scale,
            },
            label: "skip_instant_stage_slot".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::VfxShader {
                phase: SummonPhase::Completed,
                shader_id: SHADER_HOLOGRAM_AVATAR.to_owned(),
                intensity: 0.0,
                target_object_id: card_object_id,
            },
            label: "skip_instant_vfx_complete".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::RigClip {
                clip: rig_clip,
                rig_clip_name: rig_clip.clip_name().to_owned(),
                target_object_id: card_object_id,
            },
            label: "skip_instant_rig_final".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::AudioSfx {
                cue: tier.compact_skip_sfx(),
                duck_music_db: 0.0,
                stinger_id: None,
            },
            label: "skip_compact_audio_chime".to_owned(),
        },
    ]
}

fn build_cinematic_keyframes(
    tier: SummonTier,
    actor_id: &str,
    card_object_id: u64,
    slot: StageSlotHook,
    boss_phase2: Option<&BossPhase2Transition>,
) -> Vec<CueKeyframe> {
    let focus_card = CameraFocusHook::InspectCard(card_object_id);
    let dur = tier.cinematic_duration_ms();
    let pct = |p: u64| (dur * p) / 100;
    let peak_p = tier.peak_particle_budget();

    let mut kfs = vec![
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::CameraBeat {
                focus: focus_card,
                shake_intensity: 0.12,
            },
            label: "camera_summon_open".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::StageRigCue {
                actor_id: actor_id.to_owned(),
                slot,
                speaking_state: SpeakingStateHook::Idle,
                scale: 1.0,
            },
            label: "stage_rig_bind".to_owned(),
        },
        CueKeyframe {
            time_ms: 0,
            track: CueTrack::RigClip {
                clip: if tier == SummonTier::BossPhase2 {
                    AnimClipHook::TakeHit
                } else {
                    AnimClipHook::SummonEntry
                },
                rig_clip_name: if tier == SummonTier::BossPhase2 {
                    AnimClipHook::TakeHit.clip_name().to_owned()
                } else {
                    AnimClipHook::SummonEntry.clip_name().to_owned()
                },
                target_object_id: card_object_id,
            },
            label: "rig_entry_clip".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(5),
            track: CueTrack::ParticleBurst {
                phase: SummonPhase::CardZoom,
                count: peak_p / 10,
                emitter_id: "card_lift_sparks".to_owned(),
            },
            label: "particles_card_zoom".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(18),
            track: CueTrack::VfxShader {
                phase: SummonPhase::CircleIgnite,
                shader_id: SHADER_SUMMON_CIRCLE.to_owned(),
                intensity: 0.90,
                target_object_id: card_object_id,
            },
            label: "vfx_summon_circle_ignite".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(20),
            track: CueTrack::ParticleBurst {
                phase: SummonPhase::CircleIgnite,
                count: peak_p / 3,
                emitter_id: "sigil_rune_ring".to_owned(),
            },
            label: "particles_circle_ignite".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(42),
            track: CueTrack::VfxShader {
                phase: SummonPhase::HologramRise,
                shader_id: if tier == SummonTier::AeonEpiphany {
                    SHADER_AEON_EPIPHANY_VEIL.to_owned()
                } else {
                    SHADER_HOLOGRAM_AVATAR.to_owned()
                },
                intensity: 1.0,
                target_object_id: card_object_id,
            },
            label: "vfx_hologram_rise".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(45),
            track: CueTrack::ParticleBurst {
                phase: SummonPhase::HologramRise,
                count: (peak_p * 3) / 5,
                emitter_id: "hologram_scan_motes".to_owned(),
            },
            label: "particles_hologram_rise".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(84),
            track: CueTrack::VfxShader {
                phase: SummonPhase::TabletopReturn,
                shader_id: SHADER_HOLOGRAM_AVATAR.to_owned(),
                intensity: 0.35,
                target_object_id: card_object_id,
            },
            label: "vfx_tabletop_settle_aura".to_owned(),
        },
        CueKeyframe {
            time_ms: pct(86),
            track: CueTrack::CameraBeat {
                focus: tier.final_camera_focus(),
                shake_intensity: 0.0,
            },
            label: "camera_return_settle".to_owned(),
        },
        CueKeyframe {
            time_ms: dur,
            track: CueTrack::VfxShader {
                phase: SummonPhase::Completed,
                shader_id: SHADER_HOLOGRAM_AVATAR.to_owned(),
                intensity: 0.0,
                target_object_id: card_object_id,
            },
            label: "vfx_complete".to_owned(),
        },
    ];

    match tier {
        SummonTier::Standard => {
            kfs.push(CueKeyframe {
                time_ms: pct(62),
                track: CueTrack::HitstopPulse {
                    phase: SummonPhase::BossRoar,
                    duration_ms: 25,
                    intensity: 0.35,
                },
                label: "hitstop_standard_land".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(62),
                track: CueTrack::AudioSfx {
                    cue: SfxCueHook::CreatureHeavyThud,
                    duck_music_db: 0.0,
                    stinger_id: None,
                },
                label: "sfx_standard_thud".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(65),
                track: CueTrack::ParticleBurst {
                    phase: SummonPhase::BossRoar,
                    count: (peak_p * 3) / 4,
                    emitter_id: "landing_dust_ring".to_owned(),
                },
                label: "particles_standard_land".to_owned(),
            });
        }
        SummonTier::Signature => {
            kfs.push(CueKeyframe {
                time_ms: pct(28),
                track: CueTrack::VoiceLineCue {
                    cue_id: format!("vo-signature-{card_object_id}"),
                    speaker_role: "commander".to_owned(),
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    non_verbal_tag: Some("[surprise-wa]".to_owned()),
                },
                label: "vo_signature_entry".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(28),
                track: CueTrack::StageRigCue {
                    actor_id: actor_id.to_owned(),
                    slot,
                    speaking_state: SpeakingStateHook::Speaking,
                    scale: 1.08,
                },
                label: "stage_rig_signature_speak".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(66),
                track: CueTrack::HitstopPulse {
                    phase: SummonPhase::BossRoar,
                    duration_ms: 55,
                    intensity: 0.55,
                },
                label: "hitstop_signature_reveal".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(66),
                track: CueTrack::AudioSfx {
                    cue: SfxCueHook::CommanderVoiceLine,
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    stinger_id: Some("signature-cut-in".to_owned()),
                },
                label: "sfx_signature_stinger".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(68),
                track: CueTrack::ParticleBurst {
                    phase: SummonPhase::BossRoar,
                    count: (peak_p * 4) / 5,
                    emitter_id: "commander_crest_flare".to_owned(),
                },
                label: "particles_signature_flare".to_owned(),
            });
        }
        SummonTier::Ultimate => {
            kfs.push(CueKeyframe {
                time_ms: pct(14),
                track: CueTrack::MusicTransition {
                    target_state: MusicStateHook::StackTension,
                    beat_sync: true,
                    stinger_id: None,
                },
                label: "music_ultimate_tension".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(32),
                track: CueTrack::VoiceLineCue {
                    cue_id: format!("vo-ultimate-{card_object_id}"),
                    speaker_role: "planeswalker".to_owned(),
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    non_verbal_tag: Some("[confirmation-en]".to_owned()),
                },
                label: "vo_ultimate_declaration".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(60),
                track: CueTrack::RigClip {
                    clip: AnimClipHook::UltimateBurst,
                    rig_clip_name: AnimClipHook::UltimateBurst.clip_name().to_owned(),
                    target_object_id: card_object_id,
                },
                label: "rig_ultimate_burst".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(64),
                track: CueTrack::HitstopPulse {
                    phase: SummonPhase::BossRoar,
                    duration_ms: 110,
                    intensity: 0.80,
                },
                label: "hitstop_ultimate_impact".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(64),
                track: CueTrack::VfxShader {
                    phase: SummonPhase::BossRoar,
                    shader_id: SHADER_WEAKNESS_BREAK_FLASH.to_owned(),
                    intensity: 1.0,
                    target_object_id: card_object_id,
                },
                label: "vfx_ultimate_flash".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(64),
                track: CueTrack::AudioSfx {
                    cue: SfxCueHook::MythicEtbCutIn,
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    stinger_id: Some("planeswalker-ult-stinger".to_owned()),
                },
                label: "sfx_ultimate_detonation".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(66),
                track: CueTrack::ParticleBurst {
                    phase: SummonPhase::BossRoar,
                    count: (peak_p * 9) / 10,
                    emitter_id: "ultimate_nova_sparks".to_owned(),
                },
                label: "particles_ultimate_nova".to_owned(),
            });
        }
        SummonTier::BossPhase2 => {
            let stinger = boss_phase2.map_or(BOSS_PHASE_TWO_STINGER_ID, |p| p.stinger_id.as_str());
            let shatter_ms = boss_phase2.map_or(90, |p| p.shatter_hitstop_ms);
            let target_music = boss_phase2.map_or(MusicStateHook::BossPhaseTwoTransition, |p| {
                p.target_music_state
            });
            let scale = boss_phase2.map_or(1.35, |p| p.rematerialize_scale);

            kfs.push(CueKeyframe {
                time_ms: pct(10),
                track: CueTrack::MusicTransition {
                    target_state: target_music,
                    beat_sync: true,
                    stinger_id: Some(stinger.to_owned()),
                },
                label: "music_boss_phase2_shift".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(10),
                track: CueTrack::AudioSfx {
                    cue: SfxCueHook::PhaseShift,
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    stinger_id: Some(stinger.to_owned()),
                },
                label: "sfx_boss_phase2_stinger".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(20),
                track: CueTrack::VfxShader {
                    phase: SummonPhase::CircleIgnite,
                    shader_id: SHADER_WEAKNESS_BREAK_FLASH.to_owned(),
                    intensity: 0.95,
                    target_object_id: card_object_id,
                },
                label: "vfx_boss_armor_shatter".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(30),
                track: CueTrack::VoiceLineCue {
                    cue_id: format!("vo-boss-p2-{card_object_id}"),
                    speaker_role: "boss".to_owned(),
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    non_verbal_tag: Some("[dissatisfaction-hnn]".to_owned()),
                },
                label: "vo_boss_phase2_taunt".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(46),
                track: CueTrack::StageRigCue {
                    actor_id: actor_id.to_owned(),
                    slot,
                    speaking_state: SpeakingStateHook::Speaking,
                    scale,
                },
                label: "stage_rig_boss_p2_rematerialize".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(62),
                track: CueTrack::HitstopPulse {
                    phase: SummonPhase::BossRoar,
                    duration_ms: shatter_ms,
                    intensity: 0.95,
                },
                label: "hitstop_boss_p2_shatter".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(64),
                track: CueTrack::RigClip {
                    clip: AnimClipHook::UltimateBurst,
                    rig_clip_name: AnimClipHook::UltimateBurst.clip_name().to_owned(),
                    target_object_id: card_object_id,
                },
                label: "rig_boss_p2_roar".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(65),
                track: CueTrack::ParticleBurst {
                    phase: SummonPhase::BossRoar,
                    count: (peak_p * 19) / 20,
                    emitter_id: "boss_shatter_shards".to_owned(),
                },
                label: "particles_boss_p2_shatter".to_owned(),
            });
        }
        SummonTier::AeonEpiphany => {
            kfs.push(CueKeyframe {
                time_ms: pct(8),
                track: CueTrack::MusicTransition {
                    target_state: MusicStateHook::BossPhaseTwoTransition,
                    beat_sync: true,
                    stinger_id: Some(AEON_EPIPHANY_STINGER_ID.to_owned()),
                },
                label: "music_aeon_epiphany_ascend".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(16),
                track: CueTrack::AudioSfx {
                    cue: SfxCueHook::MythicEtbCutIn,
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    stinger_id: Some(AEON_EPIPHANY_STINGER_ID.to_owned()),
                },
                label: "sfx_aeon_epiphany_stinger".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(34),
                track: CueTrack::VoiceLineCue {
                    cue_id: format!("vo-aeon-epiphany-{card_object_id}"),
                    speaker_role: "aeon".to_owned(),
                    duck_music_db: DEFAULT_VOICE_DUCK_DB,
                    non_verbal_tag: Some("[surprise-ah]".to_owned()),
                },
                label: "vo_aeon_epiphany_gaze".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(58),
                track: CueTrack::VfxShader {
                    phase: SummonPhase::BossRoar,
                    shader_id: SHADER_AEON_EPIPHANY_VEIL.to_owned(),
                    intensity: 1.0,
                    target_object_id: card_object_id,
                },
                label: "vfx_aeon_zenith_veil".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(60),
                track: CueTrack::HitstopPulse {
                    phase: SummonPhase::BossRoar,
                    duration_ms: 180,
                    intensity: 1.0,
                },
                label: "hitstop_aeon_epiphany".to_owned(),
            });
            kfs.push(CueKeyframe {
                time_ms: pct(62),
                track: CueTrack::ParticleBurst {
                    phase: SummonPhase::BossRoar,
                    count: (peak_p * 19) / 20,
                    emitter_id: "aeon_starlight_choir".to_owned(),
                },
                label: "particles_aeon_starlight".to_owned(),
            });
        }
    }

    let final_rig = boss_phase2.map_or_else(|| tier.final_rig_clip(), |p| p.final_rig_clip);
    kfs.push(CueKeyframe {
        time_ms: dur,
        track: CueTrack::RigClip {
            clip: final_rig,
            rig_clip_name: final_rig.clip_name().to_owned(),
            target_object_id: card_object_id,
        },
        label: "rig_final_settle".to_owned(),
    });
    kfs.push(CueKeyframe {
        time_ms: dur,
        track: CueTrack::StageRigCue {
            actor_id: actor_id.to_owned(),
            slot,
            speaking_state: SpeakingStateHook::Idle,
            scale: boss_phase2.map_or(1.0, |p| p.rematerialize_scale),
        },
        label: "stage_rig_final_settle".to_owned(),
    });

    kfs
}

fn compute_compiled_digest(c: &CompiledHoloSummon) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    fnv_str(&mut h, &c.summon_id);
    fnv_str(&mut h, &c.actor_id);
    fnv_u64(&mut h, c.card_object_id);
    fnv_u8(&mut h, c.tier.discriminant());
    fnv_str(&mut h, c.pace_mode.label());
    fnv_str(&mut h, c.slot.label());
    fnv_u64(&mut h, c.total_duration_ms);
    fnv_u64(&mut h, c.blocking_duration_ms);
    fnv_bool(&mut h, c.skip_instant);
    c.camera_rail.hash_into(&mut h);
    c.safe_zone.hash_into(&mut h);
    if let Some(p2) = &c.boss_phase2 {
        fnv_u8(&mut h, 1);
        p2.hash_into(&mut h);
    } else {
        fnv_u8(&mut h, 0);
    }
    fnv_u64(&mut h, c.keyframes.len() as u64);
    for kf in &c.keyframes {
        fnv_u64(&mut h, kf.time_ms);
        fnv_str(&mut h, &kf.label);
        kf.track.hash_into(&mut h);
    }
    fnv_u64(&mut h, c.final_board_digest);
    h
}
