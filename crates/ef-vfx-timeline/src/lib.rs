//! Synchronized 3D summon, Path VFX, camera, and audio choreography with
//! Cinematic / FastTurbo / InstantTacticalSkip pace modes.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod timeline;
pub mod vfx_keyframe_and_duration_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    EnqueueChoreographyMessage, EnqueueCompiledChoreographyMessage,
    FlushActiveChoreographiesMessage, VfxKeyframeEmittedMessage, VfxRigAnimationDriver,
    VfxShaderPbrMaterials, VfxTimelineBevyPlugin, VfxTimelineCompletedMessage, VfxTimelineConfig,
    VfxTimelineDirector, VfxTimelineSystemSet, build_vfx_shader_material,
};

pub use timeline::{
    AnimationPaceMode, BOSS_PHASE_TWO_STINGER_ID, ChoreographyKeyframe, ChoreographyKind,
    ChoreographyPlayer, ChoreographySuiteReport, ChoreographySummary, CompiledChoreography,
    DEFAULT_VOICE_DUCK_DB, FAST_TURBO_SCALE, KeyframeTrack, SHADER_HOLOGRAM_AVATAR,
    SHADER_SUMMON_CIRCLE, SHADER_WEAKNESS_BREAK_FLASH, TimelineError, compile_choreography,
    compile_vfx_choreography_showcase, validate_choreography,
};
pub use vfx_keyframe_and_duration_bounds::{
    DEFAULT_MAX_ACTIVE_VFX, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS, VFX_BPS_SCALE,
    VFX_TIMELINE_BOUNDS_KANI_HARNESS_COUNT, VfxTimelineBoundsError, acquire_vfx_slots_bounded_pure,
    clamp_active_vfx_cap_pure, clamp_intensity_bps_pure, release_vfx_slots_bounded_pure,
    validate_compiled_choreography_timestamps, validate_keyframe_step_pure,
    validate_keyframe_timestamps_slice,
};

#[cfg(test)]
mod tests {
    use ef_arena_table_ux::{AnimClipState, CameraFocusTarget, SfxCue};
    use ef_vfx_summon::SummonPhase;

    use super::*;

    fn drain_with_step(
        choreo: CompiledChoreography,
        step_ms: u64,
    ) -> (Vec<ChoreographyKeyframe>, ChoreographyPlayer) {
        let mut player = ChoreographyPlayer::new(choreo);
        let mut emitted = Vec::new();
        emitted.extend(player.step_ms(0));
        for _ in 0..10_000 {
            if player.is_finished() {
                break;
            }
            emitted.extend(player.step_ms(step_ms));
        }
        (emitted, player)
    }

    #[test]
    fn showcase_compiles_all_fifteen_timelines_validly() {
        let report = compile_vfx_choreography_showcase();
        assert_eq!(report.total_entries, 15);
        assert_eq!(report.entries.len(), 15);
        assert!(report.all_sorted_chronologically);
        assert!(report.all_skip_modes_non_blocking);
        assert!(report.total_keyframes >= 60);
    }

    #[test]
    fn instant_tactical_skip_has_zero_blocking_duration_for_all_kinds() {
        for &kind in &ChoreographyKind::ALL {
            let compiled = compile_choreography(kind, 42, AnimationPaceMode::InstantTacticalSkip);
            assert_eq!(compiled.blocking_duration_ms, 0);
            assert_eq!(compiled.total_duration_ms, 0);
            assert!(!compiled.pace_mode.is_blocking());
            assert!(validate_choreography(&compiled).is_ok());
            assert!(compiled.keyframes.iter().all(|kf| kf.time_ms == 0));

            let has_chime = compiled
                .keyframes
                .iter()
                .any(|kf| matches!(kf.track, KeyframeTrack::AudioSfx { cue, .. } if cue == kind.compact_skip_sfx()));
            let has_completed_vfx = compiled.keyframes.iter().any(|kf| {
                matches!(
                    kf.track,
                    KeyframeTrack::VfxShader {
                        phase: SummonPhase::Completed,
                        ..
                    }
                )
            });
            let has_final_rig = compiled.keyframes.iter().any(|kf| {
                matches!(
                    kf.track,
                    KeyframeTrack::RigClip { clip, .. } if clip == kind.final_rig_clip()
                )
            });
            assert!(
                has_chime,
                "skip mode must preserve compact audio chime for {kind:?}"
            );
            assert!(
                has_completed_vfx,
                "skip mode must snap VFX to Completed for {kind:?}"
            );
            assert!(
                has_final_rig,
                "skip mode must apply final rig clip for {kind:?}"
            );
        }
    }

    #[test]
    fn fast_turbo_scales_duration_to_thirty_five_percent() {
        for &kind in &ChoreographyKind::ALL {
            let cinematic = compile_choreography(kind, 77, AnimationPaceMode::Cinematic);
            let turbo = compile_choreography(kind, 77, AnimationPaceMode::FastTurbo);
            assert_eq!(
                turbo.total_duration_ms,
                AnimationPaceMode::FastTurbo.scale_duration_ms(cinematic.total_duration_ms)
            );
            assert_eq!(turbo.blocking_duration_ms, turbo.total_duration_ms);
            assert!(turbo.total_duration_ms < cinematic.total_duration_ms);
            assert_eq!(turbo.keyframes.len(), cinematic.keyframes.len());
            assert!(validate_choreography(&turbo).is_ok());
        }
    }

    #[test]
    fn player_emits_every_keyframe_exactly_once_for_mythic_etb() {
        let choreo = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            101,
            AnimationPaceMode::Cinematic,
        );
        let expected = choreo.keyframes.clone();
        let (emitted, mut player) = drain_with_step(choreo, 16);
        assert!(player.is_finished());
        assert_eq!(emitted, expected);
        assert_eq!(player.emitted_count(), expected.len());
        assert_eq!(player.remaining_count(), 0);
        assert!(player.step_ms(500).is_empty());
    }

    #[test]
    fn player_emits_every_keyframe_exactly_once_for_planeswalker_ultimate() {
        let choreo = compile_choreography(
            ChoreographyKind::PlaneswalkerUltimate,
            202,
            AnimationPaceMode::Cinematic,
        );
        let expected = choreo.keyframes.clone();
        let (emitted, player) = drain_with_step(choreo, 33);
        assert!(player.is_finished());
        assert_eq!(emitted, expected);
        assert!(emitted.iter().any(|kf| {
            matches!(
                kf.track,
                KeyframeTrack::RigClip {
                    clip: AnimClipState::UltimateBurst,
                    ..
                }
            )
        }));
    }

    #[test]
    fn player_emits_every_keyframe_exactly_once_for_commander_summon() {
        let choreo = compile_choreography(
            ChoreographyKind::CommanderSummon,
            303,
            AnimationPaceMode::FastTurbo,
        );
        let expected = choreo.keyframes.clone();
        let (emitted, player) = drain_with_step(choreo, 10);
        assert!(player.is_finished());
        assert_eq!(emitted, expected);
        assert!(emitted.iter().any(|kf| {
            matches!(
                kf.track,
                KeyframeTrack::AudioSfx {
                    cue: SfxCue::CommanderVoiceLine,
                    ..
                }
            )
        }));
    }

    #[test]
    fn boss_phase_two_includes_stinger_voice_and_combat_lane_return() {
        let choreo = compile_choreography(
            ChoreographyKind::BossPhaseTwoTransition,
            404,
            AnimationPaceMode::Cinematic,
        );
        assert!(validate_choreography(&choreo).is_ok());
        assert!(choreo.keyframes.iter().any(|kf| {
            matches!(
                &kf.track,
                KeyframeTrack::AudioSfx {
                    cue: SfxCue::PhaseShift,
                    stinger_id: Some(id),
                    ..
                } if id == BOSS_PHASE_TWO_STINGER_ID
            )
        }));
        assert!(choreo.keyframes.iter().any(|kf| {
            matches!(
                &kf.track,
                KeyframeTrack::VoiceLineCue {
                    duck_music_db,
                    ..
                } if (*duck_music_db - DEFAULT_VOICE_DUCK_DB).abs() < f32::EPSILON
            )
        }));
        assert!(choreo.keyframes.iter().any(|kf| {
            matches!(
                kf.track,
                KeyframeTrack::CameraBeat {
                    focus: CameraFocusTarget::CombatLane,
                    shake_intensity,
                } if shake_intensity == 0.0
            )
        }));
    }

    #[test]
    fn token_swarm_surge_emits_swarm_split_and_attack_strike() {
        let choreo = compile_choreography(
            ChoreographyKind::TokenSwarmSurge,
            505,
            AnimationPaceMode::Cinematic,
        );
        assert!(validate_choreography(&choreo).is_ok());
        assert!(choreo.keyframes.iter().any(|kf| {
            matches!(
                kf.track,
                KeyframeTrack::AudioSfx {
                    cue: SfxCue::SwarmSplitClick,
                    ..
                }
            )
        }));
        assert!(choreo.keyframes.iter().any(|kf| {
            matches!(
                kf.track,
                KeyframeTrack::RigClip {
                    clip: AnimClipState::AttackStrike,
                    ..
                }
            )
        }));
    }

    #[test]
    fn instant_skip_player_finishes_on_first_zero_step() {
        let choreo = compile_choreography(
            ChoreographyKind::BossPhaseTwoTransition,
            99,
            AnimationPaceMode::InstantTacticalSkip,
        );
        let expected_len = choreo.keyframes.len();
        let mut player = ChoreographyPlayer::new(choreo);
        assert!(!player.is_finished());
        let first = player.step_ms(0);
        assert_eq!(first.len(), expected_len);
        assert!(player.is_finished());
        assert!((player.progress() - 1.0).abs() < f32::EPSILON);
        assert!(player.step_ms(16).is_empty());
    }

    #[test]
    fn chronological_ordering_holds_across_all_modes_and_kinds() {
        for &kind in &ChoreographyKind::ALL {
            for &mode in &AnimationPaceMode::ALL {
                let choreo = compile_choreography(kind, 888, mode);
                assert!(
                    choreo
                        .keyframes
                        .windows(2)
                        .all(|w| w[0].time_ms <= w[1].time_ms)
                );
                assert!(validate_choreography(&choreo).is_ok());
            }
        }
    }

    #[test]
    fn digest_is_deterministic_and_sensitive_to_inputs() {
        let a = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            1234,
            AnimationPaceMode::Cinematic,
        );
        let b = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            1234,
            AnimationPaceMode::Cinematic,
        );
        let diff_obj = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            1235,
            AnimationPaceMode::Cinematic,
        );
        let diff_mode = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            1234,
            AnimationPaceMode::FastTurbo,
        );
        let diff_kind = compile_choreography(
            ChoreographyKind::CommanderSummon,
            1234,
            AnimationPaceMode::Cinematic,
        );
        assert_eq!(a.digest, b.digest);
        assert_ne!(a.digest, diff_obj.digest);
        assert_ne!(a.digest, diff_mode.digest);
        assert_ne!(a.digest, diff_kind.digest);
    }

    #[test]
    fn serde_json_round_trip_preserves_compiled_choreography_and_player() {
        let choreo = compile_choreography(
            ChoreographyKind::PlaneswalkerUltimate,
            777,
            AnimationPaceMode::FastTurbo,
        );
        let json = serde_json::to_string(&choreo).expect("serialize choreography");
        let restored: CompiledChoreography =
            serde_json::from_str(&json).expect("deserialize choreography");
        assert_eq!(restored, choreo);
        assert!(validate_choreography(&restored).is_ok());

        let mut player = ChoreographyPlayer::new(restored);
        let _ = player.step_ms(250);
        let p_json = serde_json::to_string(&player).expect("serialize player");
        let p_restored: ChoreographyPlayer =
            serde_json::from_str(&p_json).expect("deserialize player");
        assert_eq!(p_restored, player);
    }

    #[test]
    fn flush_remaining_emits_only_unplayed_keyframes() {
        let choreo = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            606,
            AnimationPaceMode::Cinematic,
        );
        let total_expected = choreo.keyframes.clone();
        let mut player = ChoreographyPlayer::new(choreo);
        let early = player.step_ms(500);
        assert!(!early.is_empty());
        assert!(!player.is_finished());
        let tail = player.flush_remaining();
        assert!(player.is_finished());
        let combined: Vec<ChoreographyKeyframe> = early.into_iter().chain(tail).collect();
        assert_eq!(combined, total_expected);
    }

    #[test]
    fn validate_choreography_rejects_tampered_digest_and_blocking_skip() {
        let mut tampered = compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            12,
            AnimationPaceMode::Cinematic,
        );
        tampered.digest ^= 1;
        assert!(matches!(
            validate_choreography(&tampered),
            Err(TimelineError::DigestMismatch { .. })
        ));

        let mut blocking_skip = compile_choreography(
            ChoreographyKind::CommanderSummon,
            12,
            AnimationPaceMode::InstantTacticalSkip,
        );
        blocking_skip.blocking_duration_ms = 50;
        assert!(matches!(
            validate_choreography(&blocking_skip),
            Err(TimelineError::SkipModeBlocks(50))
        ));
    }

    #[test]
    fn validate_choreography_rejects_out_of_order_and_nan_parameters() {
        let mut out_of_order = compile_choreography(
            ChoreographyKind::TokenSwarmSurge,
            19,
            AnimationPaceMode::Cinematic,
        );
        let last = out_of_order.keyframes.len() - 1;
        out_of_order.keyframes.swap(0, last);
        assert!(matches!(
            validate_choreography(&out_of_order),
            Err(TimelineError::OutOfOrder { .. })
        ));

        let mut nan_shake = compile_choreography(
            ChoreographyKind::TokenSwarmSurge,
            20,
            AnimationPaceMode::Cinematic,
        );
        if let KeyframeTrack::CameraBeat {
            shake_intensity, ..
        } = &mut nan_shake.keyframes[0].track
        {
            *shake_intensity = f32::NAN;
        }
        assert!(matches!(
            validate_choreography(&nan_shake),
            Err(TimelineError::NonFiniteParameter {
                field: "shake_intensity",
                ..
            })
        ));
    }

    #[test]
    fn step_ms_saturates_cleanly_at_u64_max() {
        let choreo = compile_choreography(
            ChoreographyKind::CommanderSummon,
            42,
            AnimationPaceMode::Cinematic,
        );
        let expected_len = choreo.keyframes.len();
        let mut player = ChoreographyPlayer::new(choreo);
        let emitted = player.step_ms(u64::MAX);
        assert_eq!(emitted.len(), expected_len);
        assert_eq!(player.elapsed_ms(), u64::MAX);
        assert!(player.is_finished());
        assert!(player.step_ms(u64::MAX).is_empty());
    }
}
