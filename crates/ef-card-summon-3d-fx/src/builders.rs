//! Timeline builders for card summon entrances, HSR Path/Element VFX, combat clashes, and stack FX.

use crate::keyframes::{
    AudioChannel, AudioCueTrigger, CameraImpulseKeyframe, EaseCurve, ElementalBurstKeyframe,
    FloatingNameplate, HologramKeyframe, PortalRingKeyframe, SummonTimeline,
};
use crate::types::{
    CardArchetype, CombatFxKind, CombatFxRequest, FxMode, HsrVfxProfile, SummonFxError,
    SummonRequest, TimelineKind, Vec3Mm, route_hsr_vfx,
};

fn build_nameplate(req: &SummonRequest, stack_count: u32) -> FloatingNameplate {
    let badge = format!("x{stack_count}");
    let extra_scale = if stack_count <= 1 {
        1000
    } else {
        // Logarithmic-like capped badge scaling so 500x tokens stay crisp and never block the board.
        let bonus = ((stack_count.ilog2() as u16) * 45).min(360);
        1000 + bonus
    };
    FloatingNameplate {
        card_name: req.card_name.clone(),
        power_toughness: req.stats,
        loyalty_or_counters: req.loyalty_or_counters,
        keywords: req.keywords.clone(),
        stack_badge: badge,
        offset_mm: Vec3Mm::new(0, 1450, 0),
        opacity_permille: 1000,
        scale_permille: extra_scale,
    }
}

fn duration_for_archetype(archetype: CardArchetype, mode: FxMode) -> u32 {
    let base = match archetype {
        CardArchetype::Commander => 1800,
        CardArchetype::Planeswalker => 1550,
        CardArchetype::Creature => 1250,
        CardArchetype::ArtifactCurio => 980,
        CardArchetype::Instant | CardArchetype::Sorcery => 760,
        CardArchetype::TokenCreature => 620,
    };
    match mode {
        FxMode::FullCinematic => base,
        FxMode::StandardHologram => (base * 65) / 100,
        FxMode::MicroFlash => 220,
        FxMode::BatchedBanner => 160,
    }
}

fn timeline_kind_for_archetype(archetype: CardArchetype) -> TimelineKind {
    match archetype {
        CardArchetype::Commander => TimelineKind::CommanderSummon,
        CardArchetype::Creature => TimelineKind::CreatureSummon,
        CardArchetype::Planeswalker => TimelineKind::PlaneswalkerSummon,
        CardArchetype::ArtifactCurio => TimelineKind::ArtifactCurioSummon,
        CardArchetype::Instant | CardArchetype::Sorcery => TimelineKind::SpellCast,
        CardArchetype::TokenCreature => TimelineKind::TokenMonolithUpdate,
    }
}

fn build_audio_cues(
    req: &SummonRequest,
    profile: &HsrVfxProfile,
    mode: FxMode,
    total_ms: u32,
) -> Vec<AudioCueTrigger> {
    let mut cues = Vec::new();
    match mode {
        FxMode::BatchedBanner => {
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.batch_tick", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: 0,
                volume_permille: 320,
                duck_db_x10: 0,
            });
        }
        FxMode::MicroFlash => {
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.micro_chime", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: 0,
                volume_permille: 520,
                duck_db_x10: -15,
            });
        }
        FxMode::StandardHologram => {
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.portal_open", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: 0,
                volume_permille: 760,
                duck_db_x10: -30,
            });
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.materialize", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: total_ms / 2,
                volume_permille: 800,
                duck_db_x10: -25,
            });
        }
        FxMode::FullCinematic => {
            cues.push(AudioCueTrigger {
                cue_id: "bus.music.duck".to_string(),
                channel: AudioChannel::MusicDuckBus,
                offset_ms: 0,
                volume_permille: 1000,
                duck_db_x10: -75,
            });
            cues.push(AudioCueTrigger {
                cue_id: req
                    .ost_stinger_id
                    .clone()
                    .unwrap_or_else(|| format!("{}.grand_stinger", profile.stinger_cue_prefix)),
                channel: AudioChannel::OstStinger,
                offset_ms: 40,
                volume_permille: 950,
                duck_db_x10: -75,
            });
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.portal_ignite", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: 120,
                volume_permille: 880,
                duck_db_x10: -60,
            });
            if let Some(voice) = &req.voice_cue_id {
                cues.push(AudioCueTrigger {
                    cue_id: voice.clone(),
                    channel: AudioChannel::Voice,
                    offset_ms: (total_ms * 28) / 100,
                    volume_permille: 1000,
                    duck_db_x10: -90,
                });
            }
            cues.push(AudioCueTrigger {
                cue_id: format!("{}.summon_lock", profile.stinger_cue_prefix),
                channel: AudioChannel::Sfx,
                offset_ms: (total_ms * 72) / 100,
                volume_permille: 920,
                duck_db_x10: -35,
            });
        }
    }
    cues
}

/// Compile a deterministic card summon or spell-cast 3D hologram choreography timeline.
pub fn build_summon_timeline(
    timeline_id: u64,
    req: &SummonRequest,
    mode: FxMode,
    stack_count: u32,
) -> Result<SummonTimeline, SummonFxError> {
    if req.card_name.trim().is_empty() {
        return Err(SummonFxError::EmptyCardName);
    }
    let profile = route_hsr_vfx(req.path, req.element);
    let total_ms = duration_for_archetype(req.archetype, mode);
    let max_emitters = mode.emitter_cap();
    let kind = timeline_kind_for_archetype(req.archetype);

    let peak_radius_mm = match req.archetype {
        CardArchetype::Commander => 1850,
        CardArchetype::Planeswalker => 1550,
        CardArchetype::Creature => 1200,
        CardArchetype::ArtifactCurio => 900,
        CardArchetype::Instant | CardArchetype::Sorcery => 1400,
        CardArchetype::TokenCreature => 820,
    };
    let peak_elev_mm = match req.archetype {
        CardArchetype::Commander => 680,
        CardArchetype::Planeswalker => 520,
        CardArchetype::ArtifactCurio => 440,
        _ => 260,
    };

    let portal_track = vec![
        PortalRingKeyframe {
            time_ms: 0,
            radius_mm: 180,
            elevation_mm: 0,
            rotation_deg_x10: 0,
            opacity_permille: 200,
            ring_count: profile.ring_count,
            curve: EaseCurve::Linear,
        },
        PortalRingKeyframe {
            time_ms: (total_ms * 30) / 100,
            radius_mm: peak_radius_mm,
            elevation_mm: peak_elev_mm,
            rotation_deg_x10: 2400,
            opacity_permille: 1000,
            ring_count: profile.ring_count,
            curve: EaseCurve::BackOutOvershoot,
        },
        PortalRingKeyframe {
            time_ms: (total_ms * 78) / 100,
            radius_mm: (peak_radius_mm * 92) / 100,
            elevation_mm: peak_elev_mm / 3,
            rotation_deg_x10: 5400,
            opacity_permille: 820,
            ring_count: profile.ring_count,
            curve: EaseCurve::EaseInOutQuad,
        },
        PortalRingKeyframe {
            time_ms: total_ms,
            radius_mm: (peak_radius_mm * 115) / 100,
            elevation_mm: 0,
            rotation_deg_x10: 7200,
            opacity_permille: 0,
            ring_count: profile.ring_count,
            curve: EaseCurve::EaseOutCubic,
        },
    ];

    let rise_pos = Vec3Mm::new(
        req.target_mm.x,
        req.target_mm.y.saturating_add(420),
        req.target_mm.z,
    );
    let hover_pos = Vec3Mm::new(
        req.target_mm.x,
        req.target_mm.y.saturating_add(180),
        req.target_mm.z,
    );
    let peak_scale = match req.archetype {
        CardArchetype::Commander => 1180,
        CardArchetype::Planeswalker => 1100,
        _ => 1040,
    };
    let glitch = profile.wireframe_glitch_permille;

    let hologram_track = vec![
        HologramKeyframe {
            time_ms: 0,
            position_mm: req.origin_mm,
            scale_permille: 300,
            scanline_progress_permille: 0,
            wireframe_opacity_permille: 950,
            solid_opacity_permille: 0,
            glitch_intensity_permille: glitch,
            curve: EaseCurve::Linear,
        },
        HologramKeyframe {
            time_ms: (total_ms * 35) / 100,
            position_mm: rise_pos,
            scale_permille: peak_scale,
            scanline_progress_permille: 520,
            wireframe_opacity_permille: 1000,
            solid_opacity_permille: 280,
            glitch_intensity_permille: glitch / 2,
            curve: EaseCurve::BackOutOvershoot,
        },
        HologramKeyframe {
            time_ms: (total_ms * 70) / 100,
            position_mm: hover_pos,
            scale_permille: 1000,
            scanline_progress_permille: 1000,
            wireframe_opacity_permille: 220,
            solid_opacity_permille: 1000,
            glitch_intensity_permille: 0,
            curve: EaseCurve::EaseOutCubic,
        },
        HologramKeyframe {
            time_ms: total_ms,
            position_mm: req.target_mm,
            scale_permille: 1000,
            scanline_progress_permille: 1000,
            wireframe_opacity_permille: 0,
            solid_opacity_permille: 1000,
            glitch_intensity_permille: 0,
            curve: EaseCurve::SpringSnap,
        },
    ];

    let peak_emitters = match mode {
        FxMode::FullCinematic => max_emitters,
        FxMode::StandardHologram => max_emitters.min(36),
        FxMode::MicroFlash => max_emitters.min(10),
        FxMode::BatchedBanner => max_emitters.min(4),
    };

    let burst_track = vec![
        ElementalBurstKeyframe {
            time_ms: 0,
            emitter_count: peak_emitters / 4,
            burst_radius_mm: 240,
            intensity_permille: 220,
            color: profile.primary_color,
            shader_id: profile.burst_shader_id.clone(),
            curve: EaseCurve::Linear,
        },
        ElementalBurstKeyframe {
            time_ms: (total_ms * 52) / 100,
            emitter_count: peak_emitters,
            burst_radius_mm: peak_radius_mm + 400,
            intensity_permille: 1000,
            color: profile.accent_color,
            shader_id: profile.burst_shader_id.clone(),
            curve: EaseCurve::EaseOutCubic,
        },
        ElementalBurstKeyframe {
            time_ms: total_ms,
            emitter_count: 0,
            burst_radius_mm: peak_radius_mm + 900,
            intensity_permille: 0,
            color: profile.accent_color,
            shader_id: profile.burst_shader_id.clone(),
            curve: EaseCurve::EaseInOutQuad,
        },
    ];

    let camera_track = if mode == FxMode::FullCinematic {
        let zoom = match req.archetype {
            CardArchetype::Commander => 1360,
            CardArchetype::Planeswalker => 1260,
            _ => 1140,
        };
        let shake = match req.archetype {
            CardArchetype::Commander => 55,
            CardArchetype::Planeswalker => 38,
            _ => 22,
        };
        vec![
            CameraImpulseKeyframe {
                time_ms: 0,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::Linear,
            },
            CameraImpulseKeyframe {
                time_ms: (total_ms * 32) / 100,
                offset_mm: Vec3Mm::new(0, 260, -480),
                zoom_permille: zoom,
                shake_amp_mm: shake,
                fov_delta_x10: -60,
                focus_weight_permille: 1000,
                curve: EaseCurve::EaseOutCubic,
            },
            CameraImpulseKeyframe {
                time_ms: (total_ms * 76) / 100,
                offset_mm: Vec3Mm::new(0, 120, -200),
                zoom_permille: 1000 + (zoom - 1000) / 3,
                shake_amp_mm: shake / 2,
                fov_delta_x10: -20,
                focus_weight_permille: 700,
                curve: EaseCurve::EaseInOutQuad,
            },
            CameraImpulseKeyframe {
                time_ms: total_ms,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::EaseOutCubic,
            },
        ]
    } else if mode == FxMode::StandardHologram {
        vec![
            CameraImpulseKeyframe {
                time_ms: 0,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::Linear,
            },
            CameraImpulseKeyframe {
                time_ms: total_ms / 2,
                offset_mm: Vec3Mm::new(0, 60, -90),
                zoom_permille: 1045,
                shake_amp_mm: 10,
                fov_delta_x10: -10,
                focus_weight_permille: 300,
                curve: EaseCurve::EaseOutCubic,
            },
            CameraImpulseKeyframe {
                time_ms: total_ms,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::EaseOutCubic,
            },
        ]
    } else {
        Vec::new()
    };

    let audio_cues = build_audio_cues(req, &profile, mode, total_ms);
    let nameplate = build_nameplate(req, stack_count);

    Ok(SummonTimeline {
        id: timeline_id,
        kind,
        card_id: req.card_id,
        card_name: req.card_name.clone(),
        owner_seat: req.owner_seat,
        profile,
        mode,
        total_duration_ms: total_ms,
        elapsed_ms: 0,
        frame_cost_us: mode.frame_cost_us(),
        max_emitters,
        stack_count,
        portal_track,
        hologram_track,
        burst_track,
        camera_track,
        audio_cues,
        nameplate,
    })
}

const fn midpoint_i32(a: i32, b: i32) -> i32 {
    ((a as i64 + b as i64) / 2) as i32
}

/// Compile a deterministic combat clash or spell-stack FX timeline.
pub fn build_combat_fx_timeline(
    timeline_id: u64,
    req: &CombatFxRequest,
    mode: FxMode,
) -> Result<SummonTimeline, SummonFxError> {
    if req.label.trim().is_empty() {
        return Err(SummonFxError::EmptyCardName);
    }
    let profile = route_hsr_vfx(req.path, req.element);

    let (kind, card_id, base_ms, shake_mm, burst_radius_mm, sfx_suffix, badge) = match req.kind {
        CombatFxKind::AttackerLunge { attacker_id, .. } => (
            TimelineKind::AttackerLunge,
            attacker_id,
            560,
            24,
            780,
            "lunge_arc",
            "ATK".to_string(),
        ),
        CombatFxKind::MultiBlockerIntercept {
            attacker_id,
            blocker_count,
        } => {
            if blocker_count == 0 {
                return Err(SummonFxError::ZeroBlockerCount(blocker_count));
            }
            (
                TimelineKind::MultiBlockerIntercept,
                attacker_id,
                680,
                34,
                700 + i32::from(blocker_count.min(8)) * 180,
                "multi_block_sparks",
                format!("BLK x{blocker_count}"),
            )
        }
        CombatFxKind::LethalTrampleShockwave {
            attacker_id,
            excess_damage,
        } => (
            TimelineKind::LethalTrampleShockwave,
            attacker_id,
            920,
            68,
            1800 + (excess_damage.min(20) as i32) * 85,
            "trample_shockwave",
            format!("TRAMPLE +{excess_damage}"),
        ),
        CombatFxKind::CounterspellShatter { countered_card_id } => (
            TimelineKind::CounterspellShatter,
            countered_card_id,
            780,
            42,
            1350,
            "counter_shatter",
            "COUNTERED".to_string(),
        ),
        CombatFxKind::BoardWipeSweep {
            affected_permanents,
        } => (
            TimelineKind::BoardWipeSweep,
            0,
            1400,
            76,
            3200,
            "board_wipe_sweep",
            format!("WIPE x{affected_permanents}"),
        ),
        CombatFxKind::DeathDissolve { card_id } => (
            TimelineKind::DeathDissolve,
            card_id,
            720,
            14,
            820,
            "death_dissolve",
            "DISSOLVE".to_string(),
        ),
    };

    let total_ms = match mode {
        FxMode::FullCinematic => base_ms,
        FxMode::StandardHologram => (base_ms * 70) / 100,
        FxMode::MicroFlash => 220,
        FxMode::BatchedBanner => 160,
    };
    let max_emitters = mode.emitter_cap();
    let mid_pos = Vec3Mm::new(
        midpoint_i32(req.origin_mm.x, req.target_mm.x),
        midpoint_i32(req.origin_mm.y, req.target_mm.y).saturating_add(520),
        midpoint_i32(req.origin_mm.z, req.target_mm.z),
    );

    let (end_solid, end_glitch) = match kind {
        TimelineKind::CounterspellShatter | TimelineKind::DeathDissolve => (0, 620),
        TimelineKind::BoardWipeSweep => (100, 480),
        _ => (1000, 0),
    };

    let hologram_track = vec![
        HologramKeyframe {
            time_ms: 0,
            position_mm: req.origin_mm,
            scale_permille: 1000,
            scanline_progress_permille: 1000,
            wireframe_opacity_permille: 120,
            solid_opacity_permille: 1000,
            glitch_intensity_permille: 40,
            curve: EaseCurve::Linear,
        },
        HologramKeyframe {
            time_ms: total_ms / 2,
            position_mm: mid_pos,
            scale_permille: 1120,
            scanline_progress_permille: 640,
            wireframe_opacity_permille: 740,
            solid_opacity_permille: 820,
            glitch_intensity_permille: end_glitch / 2 + 120,
            curve: EaseCurve::EaseOutCubic,
        },
        HologramKeyframe {
            time_ms: total_ms,
            position_mm: req.target_mm,
            scale_permille: if end_solid == 0 { 420 } else { 1000 },
            scanline_progress_permille: if end_solid == 0 { 0 } else { 1000 },
            wireframe_opacity_permille: if end_solid == 0 { 0 } else { 40 },
            solid_opacity_permille: end_solid,
            glitch_intensity_permille: end_glitch,
            curve: EaseCurve::SpringSnap,
        },
    ];

    let portal_track = vec![
        PortalRingKeyframe {
            time_ms: 0,
            radius_mm: 240,
            elevation_mm: 120,
            rotation_deg_x10: 0,
            opacity_permille: 700,
            ring_count: profile.ring_count,
            curve: EaseCurve::Linear,
        },
        PortalRingKeyframe {
            time_ms: total_ms / 2,
            radius_mm: burst_radius_mm,
            elevation_mm: 80,
            rotation_deg_x10: 1800,
            opacity_permille: 1000,
            ring_count: profile.ring_count,
            curve: EaseCurve::EaseOutCubic,
        },
        PortalRingKeyframe {
            time_ms: total_ms,
            radius_mm: (burst_radius_mm * 130) / 100,
            elevation_mm: 0,
            rotation_deg_x10: 3600,
            opacity_permille: 0,
            ring_count: profile.ring_count,
            curve: EaseCurve::EaseOutCubic,
        },
    ];

    let burst_track = vec![
        ElementalBurstKeyframe {
            time_ms: 0,
            emitter_count: max_emitters / 3,
            burst_radius_mm: 180,
            intensity_permille: 300,
            color: profile.primary_color,
            shader_id: format!("shader/fx/{sfx_suffix}"),
            curve: EaseCurve::Linear,
        },
        ElementalBurstKeyframe {
            time_ms: (total_ms * 45) / 100,
            emitter_count: max_emitters,
            burst_radius_mm,
            intensity_permille: 1000,
            color: profile.accent_color,
            shader_id: format!("shader/fx/{sfx_suffix}"),
            curve: EaseCurve::BackOutOvershoot,
        },
        ElementalBurstKeyframe {
            time_ms: total_ms,
            emitter_count: 0,
            burst_radius_mm: (burst_radius_mm * 140) / 100,
            intensity_permille: 0,
            color: profile.accent_color,
            shader_id: format!("shader/fx/{sfx_suffix}"),
            curve: EaseCurve::EaseInOutQuad,
        },
    ];

    let camera_track = if matches!(mode, FxMode::FullCinematic | FxMode::StandardHologram) {
        let scaled_shake = if mode == FxMode::FullCinematic {
            shake_mm
        } else {
            shake_mm / 2
        };
        vec![
            CameraImpulseKeyframe {
                time_ms: 0,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::Linear,
            },
            CameraImpulseKeyframe {
                time_ms: (total_ms * 42) / 100,
                offset_mm: Vec3Mm::new(0, 90, -180),
                zoom_permille: 1085,
                shake_amp_mm: scaled_shake,
                fov_delta_x10: -25,
                focus_weight_permille: 650,
                curve: EaseCurve::EaseOutCubic,
            },
            CameraImpulseKeyframe {
                time_ms: total_ms,
                offset_mm: Vec3Mm::default(),
                zoom_permille: 1000,
                shake_amp_mm: 0,
                fov_delta_x10: 0,
                focus_weight_permille: 0,
                curve: EaseCurve::EaseOutCubic,
            },
        ]
    } else {
        Vec::new()
    };

    let audio_cues = vec![AudioCueTrigger {
        cue_id: format!("{}.{}", profile.stinger_cue_prefix, sfx_suffix),
        channel: AudioChannel::Sfx,
        offset_ms: (total_ms * 15) / 100,
        volume_permille: if mode == FxMode::BatchedBanner {
            420
        } else {
            920
        },
        duck_db_x10: if mode == FxMode::FullCinematic {
            -45
        } else {
            -10
        },
    }];

    let nameplate = FloatingNameplate {
        card_name: req.label.clone(),
        power_toughness: None,
        loyalty_or_counters: None,
        keywords: Vec::new(),
        stack_badge: badge,
        offset_mm: Vec3Mm::new(0, 1280, 0),
        opacity_permille: 1000,
        scale_permille: 1000,
    };

    Ok(SummonTimeline {
        id: timeline_id,
        kind,
        card_id,
        card_name: req.label.clone(),
        owner_seat: req.owner_seat,
        profile,
        mode,
        total_duration_ms: total_ms,
        elapsed_ms: 0,
        frame_cost_us: mode.frame_cost_us(),
        max_emitters,
        stack_count: 1,
        portal_track,
        hologram_track,
        burst_track,
        camera_track,
        audio_cues,
        nameplate,
    })
}
