//! Deterministic 3D animated hologram card summon choreography, HSR Path/Element VFX routing,
//! combat clash & spell-stack FX, and combo/token-swarm board-clarity governor.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod builders;
pub mod choreographer;
pub mod governor;
pub mod keyframes;
pub mod summon_timeline_and_fx_cap_bounds;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    BeginTurnFxMessage, CardSummon3dFxBevyPlugin, CardSummon3dFxSystemSet,
    CardSummonAudioCueMessage, CardSummonChoreographerResource, CardSummonFxConfig,
    CardSummonPbrMaterials, SubmitCombatFxMessage, SubmitStormSpellFxMessage,
    SubmitSummonFxMessage, SubmitTokenBatchFxMessage, SummonPortalEntity, build_hologram_material,
    rgba8_to_color,
};

pub use builders::{build_combat_fx_timeline, build_summon_timeline};
pub use choreographer::{
    ChoreographerTelemetry, FrameSnapshot, ShowcaseReport, SubmissionOutcome, SummonChoreographer,
    showcase_card_summon_3d_fx,
};
pub use governor::{
    ClarityThrottlePolicy, TokenCluster, TokenClusterKey, monolith_scale_for_count,
};
pub use keyframes::{
    AudioChannel, AudioCueTrigger, CameraImpulseKeyframe, EaseCurve, ElementalBurstKeyframe,
    FloatingNameplate, HologramKeyframe, PortalRingKeyframe, SampledTimelinePose, SummonTimeline,
};
pub use summon_timeline_and_fx_cap_bounds::{
    DEFAULT_FX_EMITTER_CAP, EmitterReservationOutcome, FlashEnvelope, MAX_FX_EMITTER_CAP,
    MAX_SUMMON_DURATION_MS, MIN_FX_EMITTER_CAP, MIN_SUMMON_DURATION_MS,
    REDUCED_MOTION_MAX_FLASH_HZ, REDUCED_MOTION_MAX_FLASH_PERMILLE, STANDARD_MAX_FLASH_HZ,
    STANDARD_MAX_FLASH_PERMILLE, SummonTimelineBoundsState, SummonTimelinePhase,
    advance_summon_timeline_pure, clamp_emitter_cap_pure, clamp_flash_envelope_pure,
    clamp_summon_duration_ms_pure, phase_for_progress_pure, release_emitters_bounded_pure,
    reserve_emitters_bounded_pure, select_clamped_mode_for_emitter_budget_pure,
    timeline_progress_permille_pure,
};
pub use types::{
    CardArchetype, CombatFxKind, CombatFxRequest, FNV1A_OFFSET_BASIS, FNV1A_PRIME, Fnv1aHasher,
    FxMode, HsrElement, HsrPath, HsrVfxProfile, PowerToughness, Rgba8, SummonFxError,
    SummonRequest, TimelineKind, Vec3Mm, element_signature, lerp_i32, lerp_u16, path_signature,
    route_hsr_vfx,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn sample_req(
        card_id: u64,
        name: &str,
        archetype: CardArchetype,
        path: HsrPath,
        element: HsrElement,
    ) -> SummonRequest {
        SummonRequest {
            card_id,
            card_name: name.to_string(),
            owner_seat: 0,
            archetype,
            path,
            element,
            origin_mm: Vec3Mm::new(0, 0, 1800),
            target_mm: Vec3Mm::new(0, 0, 400),
            stats: if matches!(
                archetype,
                CardArchetype::Commander | CardArchetype::Creature | CardArchetype::TokenCreature
            ) {
                Some(PowerToughness::new(3, 4))
            } else {
                None
            },
            loyalty_or_counters: if matches!(archetype, CardArchetype::Planeswalker) {
                Some(4)
            } else {
                None
            },
            keywords: vec!["Vigilance".to_string()],
            voice_cue_id: Some("vo.test.enter".to_string()),
            ost_stinger_id: Some("hoyomix.test.stinger".to_string()),
        }
    }

    #[test]
    fn commander_full_cinematic_summon_has_all_tracks_and_cues() {
        let mut choreo = SummonChoreographer::with_defaults();
        let req = sample_req(
            101,
            "Astraea, Starforged Sovereign",
            CardArchetype::Commander,
            HsrPath::Preservation,
            HsrElement::Imaginary,
        );
        let outcome = choreo.submit_summon(&req).expect("commander submit");
        assert_eq!(outcome.assigned_mode, FxMode::FullCinematic);
        assert!(!outcome.clustered_into_existing);
        assert_eq!(choreo.active_count(), 1);

        let tl = &choreo.active_timelines()[0];
        assert_eq!(tl.kind, TimelineKind::CommanderSummon);
        assert_eq!(tl.portal_track.len(), 4);
        assert_eq!(tl.hologram_track.len(), 4);
        assert_eq!(tl.burst_track.len(), 3);
        assert_eq!(tl.camera_track.len(), 4);
        assert!(
            tl.audio_cues
                .iter()
                .any(|c| c.channel == AudioChannel::Voice)
        );
        assert!(
            tl.audio_cues
                .iter()
                .any(|c| c.channel == AudioChannel::OstStinger)
        );
        assert!(
            tl.audio_cues
                .iter()
                .any(|c| c.channel == AudioChannel::MusicDuckBus)
        );
        assert_eq!(
            tl.nameplate.power_toughness,
            Some(PowerToughness::new(3, 4))
        );
        assert_eq!(tl.nameplate.keywords, vec!["Vigilance".to_string()]);
    }

    #[test]
    fn all_card_archetypes_map_to_expected_timeline_kinds() {
        let expected = [
            (CardArchetype::Commander, TimelineKind::CommanderSummon),
            (CardArchetype::Creature, TimelineKind::CreatureSummon),
            (
                CardArchetype::Planeswalker,
                TimelineKind::PlaneswalkerSummon,
            ),
            (
                CardArchetype::ArtifactCurio,
                TimelineKind::ArtifactCurioSummon,
            ),
            (CardArchetype::Instant, TimelineKind::SpellCast),
            (CardArchetype::Sorcery, TimelineKind::SpellCast),
            (
                CardArchetype::TokenCreature,
                TimelineKind::TokenMonolithUpdate,
            ),
        ];
        for (idx, (arch, kind)) in expected.into_iter().enumerate() {
            let req = sample_req(
                idx as u64 + 1,
                "Archetype Check",
                arch,
                HsrPath::Erudition,
                HsrElement::Quantum,
            );
            let tl = build_summon_timeline(idx as u64 + 1, &req, FxMode::StandardHologram, 1)
                .expect("build timeline");
            assert_eq!(tl.kind, kind);
        }
    }

    #[test]
    fn hsr_path_and_element_vfx_routing_produces_unique_combinations() {
        let mut hologram_shaders = BTreeSet::new();
        let mut portal_shaders = BTreeSet::new();
        let mut burst_shaders = BTreeSet::new();
        for path in HsrPath::ALL {
            for elem in HsrElement::ALL {
                let profile = route_hsr_vfx(path, elem);
                assert!(profile.ring_count >= 2);
                assert!(profile.stinger_cue_prefix.starts_with("hoyomix."));
                assert!(hologram_shaders.insert(profile.hologram_shader_id));
                let _ = portal_shaders.insert(profile.portal_shader_id);
                let _ = burst_shaders.insert(profile.burst_shader_id);
            }
        }
        assert_eq!(hologram_shaders.len(), 9 * 7);
        assert_eq!(portal_shaders.len(), 9);
        assert_eq!(burst_shaders.len(), 7);
    }

    #[test]
    fn planeswalker_summon_carries_loyalty_counter_and_camera_zoom() {
        let req = sample_req(
            202,
            "March, Prism Seeker",
            CardArchetype::Planeswalker,
            HsrPath::Remembrance,
            HsrElement::Ice,
        );
        let tl = build_summon_timeline(202, &req, FxMode::FullCinematic, 1).expect("pw timeline");
        assert_eq!(tl.kind, TimelineKind::PlaneswalkerSummon);
        assert_eq!(tl.nameplate.loyalty_or_counters, Some(4));
        assert!(tl.camera_track.iter().any(|kf| kf.zoom_permille > 1200));
    }

    #[test]
    fn artifact_curio_and_spell_cast_differ_in_duration_and_radius() {
        let curio = sample_req(
            301,
            "Astral Astrolabe",
            CardArchetype::ArtifactCurio,
            HsrPath::Erudition,
            HsrElement::Quantum,
        );
        let spell = sample_req(
            302,
            "Nova Snap",
            CardArchetype::Instant,
            HsrPath::Destruction,
            HsrElement::Fire,
        );
        let t_curio =
            build_summon_timeline(1, &curio, FxMode::FullCinematic, 1).expect("curio timeline");
        let t_spell =
            build_summon_timeline(2, &spell, FxMode::FullCinematic, 1).expect("spell timeline");
        assert!(t_curio.total_duration_ms > t_spell.total_duration_ms);
        assert!(t_spell.portal_track[1].radius_mm > t_curio.portal_track[1].radius_mm);
    }

    #[test]
    fn attacker_lunge_arc_rises_mid_flight_and_lands_on_target() {
        let req = CombatFxRequest {
            kind: CombatFxKind::AttackerLunge {
                attacker_id: 50,
                defender_seat: 1,
            },
            label: "Vanguard Lunge".to_string(),
            owner_seat: 0,
            path: HsrPath::Hunt,
            element: HsrElement::Wind,
            origin_mm: Vec3Mm::new(0, 0, 500),
            target_mm: Vec3Mm::new(0, 0, -500),
        };
        let mut tl = build_combat_fx_timeline(1, &req, FxMode::StandardHologram).expect("lunge");
        let start = tl.sample();
        tl.elapsed_ms = tl.total_duration_ms / 2;
        let mid = tl.sample();
        tl.elapsed_ms = tl.total_duration_ms;
        let end = tl.sample();

        assert_eq!(start.hologram_pos_mm, Vec3Mm::new(0, 0, 500));
        assert!(mid.hologram_pos_mm.y > 400);
        assert_eq!(end.hologram_pos_mm, Vec3Mm::new(0, 0, -500));
        assert_eq!(tl.nameplate.stack_badge, "ATK");
    }

    #[test]
    fn multi_blocker_intercept_scales_radius_with_blocker_count() {
        let base = CombatFxRequest {
            kind: CombatFxKind::MultiBlockerIntercept {
                attacker_id: 7,
                blocker_count: 1,
            },
            label: "Block 1".to_string(),
            owner_seat: 1,
            path: HsrPath::Preservation,
            element: HsrElement::Physical,
            origin_mm: Vec3Mm::default(),
            target_mm: Vec3Mm::new(0, 0, -200),
        };
        let crowd = CombatFxRequest {
            kind: CombatFxKind::MultiBlockerIntercept {
                attacker_id: 7,
                blocker_count: 5,
            },
            label: "Block 5".to_string(),
            ..base.clone()
        };
        let t1 = build_combat_fx_timeline(1, &base, FxMode::StandardHologram).expect("b1");
        let t5 = build_combat_fx_timeline(2, &crowd, FxMode::StandardHologram).expect("b5");
        assert!(t5.burst_track[1].burst_radius_mm > t1.burst_track[1].burst_radius_mm);
        assert_eq!(t5.nameplate.stack_badge, "BLK x5");
    }

    #[test]
    fn multi_blocker_intercept_rejects_zero_blockers() {
        let req = CombatFxRequest {
            kind: CombatFxKind::MultiBlockerIntercept {
                attacker_id: 7,
                blocker_count: 0,
            },
            label: "Invalid Block".to_string(),
            owner_seat: 1,
            path: HsrPath::Hunt,
            element: HsrElement::Physical,
            origin_mm: Vec3Mm::default(),
            target_mm: Vec3Mm::default(),
        };
        assert_eq!(
            build_combat_fx_timeline(1, &req, FxMode::StandardHologram),
            Err(SummonFxError::ZeroBlockerCount(0))
        );
    }

    #[test]
    fn lethal_trample_shockwave_scales_with_excess_damage() {
        let low = CombatFxRequest {
            kind: CombatFxKind::LethalTrampleShockwave {
                attacker_id: 12,
                excess_damage: 2,
            },
            label: "Trample Low".to_string(),
            owner_seat: 0,
            path: HsrPath::Destruction,
            element: HsrElement::Fire,
            origin_mm: Vec3Mm::default(),
            target_mm: Vec3Mm::new(0, 0, -900),
        };
        let high = CombatFxRequest {
            kind: CombatFxKind::LethalTrampleShockwave {
                attacker_id: 12,
                excess_damage: 15,
            },
            label: "Trample High".to_string(),
            ..low.clone()
        };
        let tl_low = build_combat_fx_timeline(1, &low, FxMode::FullCinematic).expect("low");
        let tl_high = build_combat_fx_timeline(2, &high, FxMode::FullCinematic).expect("high");
        assert!(tl_high.burst_track[1].burst_radius_mm > tl_low.burst_track[1].burst_radius_mm);
        assert_eq!(tl_high.nameplate.stack_badge, "TRAMPLE +15");
    }

    #[test]
    fn counterspell_shatter_dissolves_solid_to_zero_with_glitch() {
        let req = CombatFxRequest {
            kind: CombatFxKind::CounterspellShatter {
                countered_card_id: 88,
            },
            label: "Cancel Spell".to_string(),
            owner_seat: 1,
            path: HsrPath::Erudition,
            element: HsrElement::Ice,
            origin_mm: Vec3Mm::new(200, 400, 0),
            target_mm: Vec3Mm::new(200, 0, 0),
        };
        let mut tl = build_combat_fx_timeline(9, &req, FxMode::FullCinematic).expect("counter");
        tl.elapsed_ms = tl.total_duration_ms;
        let end = tl.sample();
        assert_eq!(tl.kind, TimelineKind::CounterspellShatter);
        assert_eq!(end.solid_opacity_permille, 0);
        assert!(end.glitch_intensity_permille >= 500);
        assert_eq!(tl.nameplate.stack_badge, "COUNTERED");
    }

    #[test]
    fn board_wipe_sweep_and_death_dissolve_build_cleanly() {
        let wipe = CombatFxRequest {
            kind: CombatFxKind::BoardWipeSweep {
                affected_permanents: 18,
            },
            label: "Star Collapse".to_string(),
            owner_seat: 0,
            path: HsrPath::Nihility,
            element: HsrElement::Quantum,
            origin_mm: Vec3Mm::new(-1800, 300, 0),
            target_mm: Vec3Mm::new(1800, 300, 0),
        };
        let dissolve = CombatFxRequest {
            kind: CombatFxKind::DeathDissolve { card_id: 44 },
            label: "Fade Out".to_string(),
            owner_seat: 1,
            path: HsrPath::Abundance,
            element: HsrElement::Wind,
            origin_mm: Vec3Mm::default(),
            target_mm: Vec3Mm::new(0, 600, 0),
        };
        let tw = build_combat_fx_timeline(1, &wipe, FxMode::FullCinematic).expect("wipe");
        let td =
            build_combat_fx_timeline(2, &dissolve, FxMode::StandardHologram).expect("dissolve");
        assert_eq!(tw.nameplate.stack_badge, "WIPE x18");
        assert!(tw.portal_track[1].radius_mm >= 3000);
        assert_eq!(td.nameplate.stack_badge, "DISSOLVE");
        assert_eq!(
            td.hologram_track
                .last()
                .expect("end")
                .solid_opacity_permille,
            0
        );
    }

    #[test]
    fn token_swarm_500_clusters_into_single_monolith_and_respects_budget() {
        let mut choreo = SummonChoreographer::with_defaults();
        let token = sample_req(
            900,
            "Clockie Sprout",
            CardArchetype::TokenCreature,
            HsrPath::Harmony,
            HsrElement::Lightning,
        );
        let o1 = choreo.submit_token_batch(&token, 1).expect("first");
        let o2 = choreo.submit_token_batch(&token, 19).expect("add 19");
        let o3 = choreo.submit_token_batch(&token, 480).expect("add 480");

        assert_eq!(o1.cluster_badge.as_deref(), Some("x1"));
        assert_eq!(o2.cluster_badge.as_deref(), Some("x20"));
        assert_eq!(o3.cluster_badge.as_deref(), Some("x500"));
        assert!(o2.clustered_into_existing);
        assert!(o3.clustered_into_existing);
        assert_eq!(choreo.cluster_count(), 1);
        assert_eq!(choreo.active_count(), 1);
        assert_eq!(choreo.telemetry().total_tokens_submitted, 500);

        let snap = choreo.tick_ms(80);
        assert!(snap.within_budget);
        assert!(snap.frame_cost_us <= 2000);
        assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);
    }

    #[test]
    fn token_monolith_scale_grows_logarithmically_and_is_capped() {
        let s1 = monolith_scale_for_count(1);
        let s20 = monolith_scale_for_count(20);
        let s500 = monolith_scale_for_count(500);
        let s100k = monolith_scale_for_count(100_000);
        assert_eq!(s1, 1000);
        assert!(s20 > s1);
        assert!(s500 > s20);
        assert_eq!(s500, 1360);
        assert_eq!(s100k, 1360);
    }

    #[test]
    fn distinct_token_archetypes_create_separate_clusters() {
        let mut choreo = SummonChoreographer::with_defaults();
        let a = sample_req(
            1,
            "Soldier Token",
            CardArchetype::TokenCreature,
            HsrPath::Preservation,
            HsrElement::Physical,
        );
        let mut b = a.clone();
        b.stats = Some(PowerToughness::new(2, 2));
        let mut c = a.clone();
        c.owner_seat = 1;

        let _ = choreo.submit_token_batch(&a, 10).expect("a");
        let _ = choreo.submit_token_batch(&b, 15).expect("b");
        let _ = choreo.submit_token_batch(&c, 25).expect("c");

        assert_eq!(choreo.cluster_count(), 3);
        let ka = TokenClusterKey::from_request(&a);
        assert_eq!(choreo.token_cluster(&ka).expect("ka").badge_label, "x10");
    }

    #[test]
    fn storm_40_throttles_excess_copies_and_holds_frame_budget_under_2000us() {
        let mut choreo = SummonChoreographer::with_defaults();
        let storm = sample_req(
            777,
            "Grapeshot Arc",
            CardArchetype::Sorcery,
            HsrPath::Destruction,
            HsrElement::Fire,
        );
        let outcomes = choreo.submit_storm_spell(&storm, 40).expect("storm 40");
        assert_eq!(outcomes.len(), 40);
        let batched = outcomes
            .iter()
            .filter(|o| o.assigned_mode == FxMode::BatchedBanner)
            .count();
        assert!(batched >= 36);
        assert_eq!(choreo.telemetry().peak_storm_count, 40);

        for _ in 0..10 {
            let snap = choreo.tick_ms(60);
            assert!(
                snap.within_budget,
                "cost {} us, emitters {}",
                snap.frame_cost_us, snap.active_emitters
            );
            assert!(snap.frame_cost_us <= 2000);
            assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);
        }
    }

    #[test]
    fn full_3d_summon_per_turn_cap_demotes_fourth_commander_or_creature() {
        let mut choreo = SummonChoreographer::with_defaults();
        let mut full_count = 0usize;
        for i in 0..5u64 {
            let req = sample_req(
                100 + i,
                &format!("Hero {i}"),
                CardArchetype::Commander,
                HsrPath::Harmony,
                HsrElement::Imaginary,
            );
            let out = choreo.submit_summon(&req).expect("hero summon");
            if out.assigned_mode == FxMode::FullCinematic {
                full_count += 1;
            }
            // Clear active timelines between casts so only the per-turn cap governs mode.
            let _ = choreo.tick_ms(2000);
        }
        assert_eq!(
            full_count,
            usize::from(choreo.policy().max_full_3d_summons_per_turn)
        );
    }

    #[test]
    fn begin_turn_resets_per_turn_full_cinematic_quota() {
        let mut choreo = SummonChoreographer::with_defaults();
        for i in 0..3u64 {
            let req = sample_req(
                i + 1,
                "Turn 1 Boss",
                CardArchetype::Commander,
                HsrPath::Destruction,
                HsrElement::Fire,
            );
            let _ = choreo.submit_summon(&req).expect("turn 1");
            let _ = choreo.tick_ms(2000);
        }
        let fourth = sample_req(
            99,
            "Turn 1 Fourth",
            CardArchetype::Commander,
            HsrPath::Destruction,
            HsrElement::Fire,
        );
        assert_ne!(
            choreo.submit_summon(&fourth).expect("4th").assigned_mode,
            FxMode::FullCinematic
        );

        let _ = choreo.tick_ms(2000);
        choreo.begin_turn(2);
        let turn2_first = sample_req(
            100,
            "Turn 2 Boss",
            CardArchetype::Commander,
            HsrPath::Destruction,
            HsrElement::Fire,
        );
        assert_eq!(
            choreo
                .submit_summon(&turn2_first)
                .expect("turn 2")
                .assigned_mode,
            FxMode::FullCinematic
        );
    }

    #[test]
    fn deterministic_tick_playback_yields_identical_digests_and_cues() {
        let run = || {
            let mut choreo = SummonChoreographer::with_defaults();
            let req = sample_req(
                55,
                "Chrono Weaver",
                CardArchetype::Commander,
                HsrPath::Erudition,
                HsrElement::Quantum,
            );
            let _ = choreo.submit_summon(&req).expect("submit");
            let mut digests = Vec::new();
            let mut cue_ids = Vec::new();
            for _ in 0..12 {
                let snap = choreo.tick_ms(200);
                digests.push(snap.digest_fnv1a64);
                cue_ids.extend(snap.triggered_audio_cues.into_iter().map(|c| c.cue_id));
            }
            (digests, cue_ids, choreo.digest_fnv1a64())
        };

        let (d1, c1, f1) = run();
        let (d2, c2, f2) = run();
        assert_eq!(d1, d2);
        assert_eq!(c1, c2);
        assert_eq!(f1, f2);
        assert!(c1.iter().any(|id| id == "vo.test.enter"));
        assert!(c1.iter().any(|id| id == "hoyomix.test.stinger"));
        // Verify each cue fires strictly once (zero duplicates).
        let unique: BTreeSet<&String> = c1.iter().collect();
        assert_eq!(unique.len(), c1.len());
    }

    #[test]
    fn zero_ms_cues_fire_once_even_across_multiple_ticks() {
        let mut choreo = SummonChoreographer::with_defaults();
        let req = sample_req(
            1,
            "Instant Ping",
            CardArchetype::Instant,
            HsrPath::Hunt,
            HsrElement::Wind,
        );
        let _ = choreo.submit_summon(&req).expect("submit");
        let s1 = choreo.tick_ms(100);
        let s2 = choreo.tick_ms(100);
        assert!(!s1.triggered_audio_cues.is_empty());
        let first_ids: BTreeSet<_> = s1.triggered_audio_cues.iter().map(|c| &c.cue_id).collect();
        for cue in &s2.triggered_audio_cues {
            assert!(!first_ids.contains(&cue.cue_id));
        }
    }

    #[test]
    fn ease_curves_preserve_endpoints_and_monotonic_bounds() {
        for curve in [
            EaseCurve::Linear,
            EaseCurve::EaseOutCubic,
            EaseCurve::EaseInOutQuad,
            EaseCurve::BackOutOvershoot,
            EaseCurve::SpringSnap,
            EaseCurve::Step,
        ] {
            assert_eq!(curve.eval_permille(0), 0, "{curve:?} at 0");
            assert_eq!(curve.eval_permille(1000), 1000, "{curve:?} at 1000");
            for t in (0..=1000).step_by(50) {
                let v = curve.eval_permille(t);
                assert!(v <= 1120, "{curve:?} exceeded cap at {t}: {v}");
            }
        }
        assert!(EaseCurve::BackOutOvershoot.eval_permille(700) > 1000);
    }

    #[test]
    fn timeline_demotion_strips_camera_track_and_clamps_cost_and_emitters() {
        let req = sample_req(
            42,
            "Big Dragon",
            CardArchetype::Commander,
            HsrPath::Destruction,
            HsrElement::Fire,
        );
        let mut tl = build_summon_timeline(42, &req, FxMode::FullCinematic, 1).expect("build");
        assert!(!tl.camera_track.is_empty());
        tl.demote_mode();
        assert_eq!(tl.mode, FxMode::StandardHologram);
        tl.demote_mode();
        assert_eq!(tl.mode, FxMode::MicroFlash);
        assert!(tl.camera_track.is_empty());
        assert_eq!(tl.frame_cost_us, FxMode::MicroFlash.frame_cost_us());
        assert!(tl.max_emitters <= FxMode::MicroFlash.emitter_cap());
        tl.demote_mode();
        assert_eq!(tl.mode, FxMode::BatchedBanner);
        assert_eq!(tl.total_duration_ms, 160);
    }

    #[test]
    fn policy_validation_rejects_zero_budgets() {
        let p = ClarityThrottlePolicy {
            max_frame_cost_us: 0,
            ..ClarityThrottlePolicy::default()
        };
        assert_eq!(p.validate(), Err(SummonFxError::InvalidFrameBudget(0)));

        let p2 = ClarityThrottlePolicy {
            max_active_particle_emitters: 0,
            ..ClarityThrottlePolicy::default()
        };
        assert_eq!(p2.validate(), Err(SummonFxError::InvalidEmitterBudget(0)));

        let p3 = ClarityThrottlePolicy {
            max_concurrent_timelines: 0,
            ..ClarityThrottlePolicy::default()
        };
        assert_eq!(
            p3.validate(),
            Err(SummonFxError::InvalidConcurrentTimelineBudget(0))
        );
    }

    #[test]
    fn submission_validation_rejects_empty_names_and_zero_counts() {
        let mut choreo = SummonChoreographer::with_defaults();
        let bad = sample_req(
            1,
            "   ",
            CardArchetype::Creature,
            HsrPath::Hunt,
            HsrElement::Physical,
        );
        assert_eq!(
            choreo.submit_summon(&bad),
            Err(SummonFxError::EmptyCardName)
        );

        let ok_token = sample_req(
            2,
            "Drone",
            CardArchetype::TokenCreature,
            HsrPath::Elation,
            HsrElement::Lightning,
        );
        assert_eq!(
            choreo.submit_token_batch(&ok_token, 0),
            Err(SummonFxError::ZeroTokenCount)
        );
        assert_eq!(
            choreo.submit_storm_spell(&ok_token, 0),
            Err(SummonFxError::ZeroStormCount)
        );
    }

    #[test]
    fn serde_json_round_trip_preserves_choreographer_and_showcase_report() {
        let mut choreo = SummonChoreographer::with_defaults();
        let req = sample_req(
            808,
            "Serde Sovereign",
            CardArchetype::Commander,
            HsrPath::Nihility,
            HsrElement::Quantum,
        );
        let _ = choreo.submit_summon(&req).expect("submit");
        let _ = choreo.tick_ms(320);

        let before_digest = choreo.digest_fnv1a64();
        let json = serde_json::to_string(&choreo).expect("serialize");
        let mut restored: SummonChoreographer = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.digest_fnv1a64(), before_digest);
        assert_eq!(
            restored.tick_ms(200).digest_fnv1a64,
            choreo.tick_ms(200).digest_fnv1a64
        );

        let report = showcase_card_summon_3d_fx();
        let rjson = serde_json::to_string(&report).expect("serialize report");
        let rback: ShowcaseReport = serde_json::from_str(&rjson).expect("deserialize report");
        assert_eq!(rback, report);
    }

    #[test]
    fn showcase_meets_all_frame_budget_and_swarm_clarity_invariants() {
        let report = showcase_card_summon_3d_fx();
        assert_eq!(report.scenarios_executed, 5);
        assert_eq!(report.commander_mode, FxMode::FullCinematic);
        assert_eq!(report.token_swarm_badge, "x500");
        assert_eq!(report.token_swarm_cluster_count, 1);
        assert!(report.storm_40_batched_count >= 36);
        assert!(report.peak_frame_cost_us <= report.max_frame_cost_us);
        assert_eq!(report.max_frame_cost_us, 2000);
        assert!(report.peak_active_emitters <= report.max_active_emitters);
        assert!(report.total_audio_cues_fired > 0);
        assert_ne!(report.final_digest_fnv1a64, 0);
    }
}
