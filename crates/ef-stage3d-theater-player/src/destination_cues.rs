//! Planetary destination cue mapping uniting Stage3D theater timelines with
//! Solari lighting preset IDs, 3-layer HOYO-MiX intensity states, reduced-motion
//! calm locks, and spoiler-safe Aeon Aha commercial narrator cue hooks.

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, MusicState, WorldAlbum,
};
use ef_stage3d_core::{DistributionProfile, Stage3dAct};
use serde::{Deserialize, Serialize};

use crate::player::{CompiledActTimeline, Stage3dTheaterPlayer};
use crate::timeline::{CameraShotKind, TheaterCueFrame, TheaterPlayerError};

/// Canonical six planetary destinations matching Solari lighting & HOYO-MiX profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StagePlanetaryDestination {
    /// Herta Space Station.
    HertaSpaceStation,
    /// Belobog Eternal Freeze.
    BelobogEternalFreeze,
    /// Xianzhou Luofu.
    XianzhouLuofu,
    /// Penacony Dreamscape.
    PenaconyDreamscape,
    /// Amphoreus Dawn.
    AmphoreusDawn,
    /// Astral Express Cosmos.
    AstralExpressCosmos,
}

impl StagePlanetaryDestination {
    /// Ordered list of all six Stage3D planetary destinations.
    pub const ALL: [Self; 6] = [
        Self::HertaSpaceStation,
        Self::BelobogEternalFreeze,
        Self::XianzhouLuofu,
        Self::PenaconyDreamscape,
        Self::AmphoreusDawn,
        Self::AstralExpressCosmos,
    ];

    /// Pure-ASCII snake_case identifier matching Solari lighting presets.
    #[must_use]
    pub const fn lighting_preset_id(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta_space_station",
            Self::BelobogEternalFreeze => "belobog_eternal_freeze",
            Self::XianzhouLuofu => "xianzhou_luofu",
            Self::PenaconyDreamscape => "penacony_dreamscape",
            Self::AmphoreusDawn => "amphoreus_dawn",
            Self::AstralExpressCosmos => "astral_express_cosmos",
        }
    }

    /// Soundtrack world album paired with this destination.
    #[must_use]
    pub const fn world_album(self) -> WorldAlbum {
        match self {
            Self::HertaSpaceStation | Self::AstralExpressCosmos => WorldAlbum::Hss,
            Self::BelobogEternalFreeze => WorldAlbum::Jvi,
            Self::XianzhouLuofu => WorldAlbum::Xlu,
            Self::PenaconyDreamscape => WorldAlbum::Pnc,
            Self::AmphoreusDawn => WorldAlbum::Amp,
        }
    }

    /// Short pure-ASCII destination code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "hss",
            Self::BelobogEternalFreeze => "jvi",
            Self::XianzhouLuofu => "xlu",
            Self::PenaconyDreamscape => "pnc",
            Self::AmphoreusDawn => "amp",
            Self::AstralExpressCosmos => "cos",
        }
    }
}

/// Three-layer dynamic intensity classification synced with HOYO-MiX transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageIntensityLayer {
    /// Layer 1: Exploration / ambient bed.
    Exploration,
    /// Layer 2: Skirmish / active tension.
    Skirmish,
    /// Layer 3: Boss Phase 2 climax.
    BossPhase2,
    /// Layer 3 variant: Betrayal heel-turn escalation.
    Betrayal,
}

impl StageIntensityLayer {
    /// All four intensity states in canonical progression order.
    pub const ALL: [Self; 4] = [
        Self::Exploration,
        Self::Skirmish,
        Self::BossPhase2,
        Self::Betrayal,
    ];

    /// Pure-ASCII snake_case state identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exploration => "exploration",
            Self::Skirmish => "skirmish",
            Self::BossPhase2 => "boss_phase_2",
            Self::Betrayal => "betrayal",
        }
    }

    /// Maps this layer to `ef_audio_director::MusicState`.
    #[must_use]
    pub const fn to_music_state(self) -> MusicState {
        match self {
            Self::Exploration => MusicState::ExplorationAmbient,
            Self::Skirmish => MusicState::CombatEscalation,
            Self::BossPhase2 => MusicState::BossPhaseTwoTransition,
            Self::Betrayal => MusicState::StackTension,
        }
    }

    /// Computes normalized 3-layer stem gains `[exploration, skirmish, climax]`.
    #[must_use]
    pub fn stem_gains(self, reduced_motion: bool) -> [f32; 3] {
        let raw = match self {
            Self::Exploration => [1.0, 0.0, 0.0],
            Self::Skirmish => [0.35, 0.94, 0.0],
            Self::BossPhase2 => [0.15, 0.45, 0.88],
            Self::Betrayal => [0.08, 0.52, 0.85],
        };
        if reduced_motion {
            [raw[0], raw[1].min(0.82), raw[2].min(0.75)]
        } else {
            raw
        }
    }
}

/// Commercial-safe Aeon Aha narrator cue hook attached to a Stage3D destination frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageAhaNarratorCue {
    /// Pure-ASCII cue identifier.
    pub cue_id: String,
    /// Destination context.
    pub destination: StagePlanetaryDestination,
    /// Intensity layer context.
    pub intensity: StageIntensityLayer,
    /// Resolved narrator voice UUID (always [`CANONICAL_NARRATOR_FALLBACK_ID`] in `Commercial`).
    pub resolved_voice_id: String,
    /// `true` when fallback substitution enforced the commercial narrator UUID.
    pub fallback_applied: bool,
    /// Spoiler-safe pure-ASCII subtitle text.
    pub subtitle_text: String,
    /// Camera framing shot.
    pub camera_shot: CameraShotKind,
    /// Sidechain music ducking depth in dB.
    pub ducking_db: f32,
}

/// Synchronized Stage3D cue combining lighting preset ID, 3-layer audio gains, and narrator hook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageDestinationCueFrame {
    /// Planetary destination.
    pub destination: StagePlanetaryDestination,
    /// Intensity layer.
    pub intensity: StageIntensityLayer,
    /// Paired `CombatMusicDirector` state.
    pub music_state: MusicState,
    /// Pure-ASCII Solari lighting preset ID.
    pub lighting_preset_id: String,
    /// Normalized 3-layer stem gains `[exploration, skirmish, climax]`.
    pub stem_layer_gains: [f32; 3],
    /// `true` when reduced-motion calm lock softened audio and camera dynamics.
    pub reduced_motion_calm: bool,
    /// Active camera shot framing.
    pub camera_shot: CameraShotKind,
    /// Optional Aeon Aha commercial narrator cue hook.
    pub narrator_cue: Option<StageAhaNarratorCue>,
    /// Spoiler-firewall verification flag.
    pub spoiler_safe: bool,
}

/// Checks pure ASCII (no control chars) and absence of early-volume gated spoilers.
#[must_use]
pub fn is_stage_text_spoiler_safe_ascii(text: &str) -> bool {
    if !text.is_ascii() || text.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return false;
    }
    !ef_core::spoiler_norm::contains_gated_spoiler(text, 0)
}

fn classify_intensity(frame: &TheaterCueFrame) -> StageIntensityLayer {
    let lower_id = frame.audio_cue_id.to_ascii_lowercase();
    let lower_sub = frame.subtitle_text.to_ascii_lowercase();
    if lower_id.contains("betray") || lower_sub.contains("betray") || lower_sub.contains("backstab")
    {
        return StageIntensityLayer::Betrayal;
    }
    match frame.music_state {
        MusicState::BossPhaseTwoTransition => StageIntensityLayer::BossPhase2,
        MusicState::CombatEscalation | MusicState::BossPhaseOne => StageIntensityLayer::Skirmish,
        MusicState::StackTension => StageIntensityLayer::Betrayal,
        MusicState::ExplorationAmbient
        | MusicState::MatchSetup
        | MusicState::DuelCalm
        | MusicState::VictoryFanfare
        | MusicState::DefeatElegy => StageIntensityLayer::Exploration,
    }
}

fn calm_camera_shot(shot: CameraShotKind, reduced_motion: bool) -> CameraShotKind {
    if reduced_motion && shot == CameraShotKind::BossPhaseReveal {
        CameraShotKind::TwoShotConversation
    } else {
        shot
    }
}

/// Maps a compiled [`TheaterCueFrame`] onto a destination lighting & 3-layer audio cue frame.
pub fn map_theater_frame_to_destination_cue(
    frame: &TheaterCueFrame,
    destination: StagePlanetaryDestination,
    profile: DistributionProfile,
    reduced_motion: bool,
) -> Result<StageDestinationCueFrame, TheaterPlayerError> {
    if !frame.spoiler_safe
        || !is_stage_text_spoiler_safe_ascii(&frame.audio_cue_id)
        || !is_stage_text_spoiler_safe_ascii(&frame.speaker_display_name)
        || !is_stage_text_spoiler_safe_ascii(&frame.subtitle_text)
    {
        return Err(TheaterPlayerError::SpoilerFirewallBreach {
            act_id: frame.act_id.clone(),
            volume_id: String::new(),
            book_ordinal: 1,
            max_unlocked_book: 1,
            reason: "frame failed destination cue ASCII/spoiler firewall check".to_owned(),
        });
    }

    let intensity = classify_intensity(frame);
    let camera_shot = calm_camera_shot(frame.camera_shot, reduced_motion);
    let is_narrator_cue = frame.speaker.eq_ignore_ascii_case("narrator") || frame.fallback_applied;
    let narrator_cue = if is_narrator_cue {
        let (resolved_voice_id, fallback_applied) = match profile {
            DistributionProfile::Commercial => (
                CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                frame.resolved_voice_id != CANONICAL_NARRATOR_FALLBACK_ID || frame.fallback_applied,
            ),
            DistributionProfile::NonCommercial => {
                (frame.resolved_voice_id.clone(), frame.fallback_applied)
            }
        };
        Some(StageAhaNarratorCue {
            cue_id: format!("stage.aha.{}.{}", destination.code(), intensity.as_str()),
            destination,
            intensity,
            resolved_voice_id,
            fallback_applied,
            subtitle_text: frame.subtitle_text.clone(),
            camera_shot,
            ducking_db: DEFAULT_DUCK_ATTENUATION_DB,
        })
    } else {
        None
    };

    Ok(StageDestinationCueFrame {
        destination,
        intensity,
        music_state: intensity.to_music_state(),
        lighting_preset_id: destination.lighting_preset_id().to_owned(),
        stem_layer_gains: intensity.stem_gains(reduced_motion),
        reduced_motion_calm: reduced_motion,
        camera_shot,
        narrator_cue,
        spoiler_safe: frame.spoiler_safe,
    })
}

/// Builds the canonical 4-step `Exploration -> Skirmish -> BossPhase2 -> Betrayal` cue plan
/// for a planetary destination with Aeon Aha commercial narrator hooks.
pub fn build_destination_cue_plan(
    destination: StagePlanetaryDestination,
    profile: DistributionProfile,
    reduced_motion: bool,
) -> Result<Vec<StageDestinationCueFrame>, TheaterPlayerError> {
    let mut frames = Vec::with_capacity(StageIntensityLayer::ALL.len());
    for layer in StageIntensityLayer::ALL {
        let base_shot = match layer {
            StageIntensityLayer::Exploration => CameraShotKind::EstablishingWide,
            StageIntensityLayer::Skirmish => CameraShotKind::TwoShotConversation,
            StageIntensityLayer::BossPhase2 | StageIntensityLayer::Betrayal => {
                CameraShotKind::BossPhaseReveal
            }
        };
        let camera_shot = calm_camera_shot(base_shot, reduced_motion);
        let subtitle = match layer {
            StageIntensityLayer::Exploration => "Curtain up across the quiet horizon.",
            StageIntensityLayer::Skirmish => "Drums rise as the opening gambit lands.",
            StageIntensityLayer::BossPhase2 => "Phase two arrives with full brass.",
            StageIntensityLayer::Betrayal => "An unexpected heel-turn doubles the bounty.",
        };
        let cue_id = format!("stage.aha.{}.{}", destination.code(), layer.as_str());
        if !is_stage_text_spoiler_safe_ascii(&cue_id) || !is_stage_text_spoiler_safe_ascii(subtitle)
        {
            return Err(TheaterPlayerError::SpoilerFirewallBreach {
                act_id: cue_id,
                volume_id: String::new(),
                book_ordinal: 1,
                max_unlocked_book: 1,
                reason: "destination cue plan breached spoiler firewall".to_owned(),
            });
        }
        let fallback_applied = profile == DistributionProfile::Commercial;
        frames.push(StageDestinationCueFrame {
            destination,
            intensity: layer,
            music_state: layer.to_music_state(),
            lighting_preset_id: destination.lighting_preset_id().to_owned(),
            stem_layer_gains: layer.stem_gains(reduced_motion),
            reduced_motion_calm: reduced_motion,
            camera_shot,
            narrator_cue: Some(StageAhaNarratorCue {
                cue_id,
                destination,
                intensity: layer,
                resolved_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                fallback_applied,
                subtitle_text: subtitle.to_owned(),
                camera_shot,
                ducking_db: DEFAULT_DUCK_ATTENUATION_DB,
            }),
            spoiler_safe: true,
        });
    }
    Ok(frames)
}

/// Compiles `act` through `player` and produces matching destination cues for every emitted frame.
pub fn compile_act_with_destination_cues(
    player: &Stage3dTheaterPlayer,
    act: &Stage3dAct,
    destination: StagePlanetaryDestination,
    reduced_motion: bool,
) -> Result<(CompiledActTimeline, Vec<StageDestinationCueFrame>), TheaterPlayerError> {
    let compiled = player.compile_act(act, destination.world_album())?;
    let mut cues = Vec::with_capacity(compiled.frames.len());
    for frame in &compiled.frames {
        cues.push(map_theater_frame_to_destination_cue(
            frame,
            destination,
            player.distribution_profile(),
            reduced_motion,
        )?);
    }
    Ok((compiled, cues))
}

/// Deterministic 64-bit FNV-1a digest over a slice of [`StageDestinationCueFrame`] entries.
#[must_use]
pub fn destination_cues_digest(cues: &[StageDestinationCueFrame]) -> u64 {
    let mut h = ef_core::digest::Fnv1a64Hasher::new();
    for cue in cues {
        h.write_str(&cue.lighting_preset_id);
        h.write_str(cue.intensity.as_str());
        h.write_str(cue.music_state.as_str());
        for gain in cue.stem_layer_gains {
            let norm = if gain.is_nan() {
                f32::NAN
            } else if gain == 0.0 {
                0.0
            } else {
                gain
            };
            h.write_u32(norm.to_bits());
        }
        h.write_bool(cue.reduced_motion_calm);
        h.write_str(cue.camera_shot.label());
        if let Some(hook) = &cue.narrator_cue {
            h.write_u8(1);
            h.write_str(&hook.cue_id);
            h.write_str(&hook.resolved_voice_id);
            h.write_bool(hook.fallback_applied);
        } else {
            h.write_u8(0);
        }
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_destinations_build_clean_commercial_cue_plans() {
        let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
        assert_eq!(StagePlanetaryDestination::ALL.len(), 6);
        let mut digests = std::collections::BTreeSet::new();

        for dest in StagePlanetaryDestination::ALL {
            let plan = build_destination_cue_plan(dest, DistributionProfile::Commercial, false)
                .expect("commercial plan");
            assert_eq!(plan.len(), 4);
            assert_eq!(plan[0].intensity, StageIntensityLayer::Exploration);
            assert_eq!(plan[1].intensity, StageIntensityLayer::Skirmish);
            assert_eq!(plan[2].intensity, StageIntensityLayer::BossPhase2);
            assert_eq!(plan[3].intensity, StageIntensityLayer::Betrayal);

            for cue in &plan {
                assert!(cue.spoiler_safe);
                assert!(cue.lighting_preset_id.is_ascii());
                let hook = cue.narrator_cue.as_ref().expect("aha hook");
                assert_eq!(hook.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
                assert!(hook.fallback_applied);
                assert!(is_stage_text_spoiler_safe_ascii(&hook.cue_id));
                assert!(is_stage_text_spoiler_safe_ascii(&hook.subtitle_text));
            }
            let json = serde_json::to_string(&plan).expect("serialize plan");
            assert!(json.is_ascii());
            assert!(!json.to_ascii_lowercase().contains(&forbidden));
            assert!(digests.insert(destination_cues_digest(&plan)));
        }
        assert_eq!(digests.len(), 6);
    }

    #[test]
    fn reduced_motion_softens_stage_camera_and_climax_gains() {
        let normal = build_destination_cue_plan(
            StagePlanetaryDestination::PenaconyDreamscape,
            DistributionProfile::Commercial,
            false,
        )
        .expect("normal");
        let calm = build_destination_cue_plan(
            StagePlanetaryDestination::PenaconyDreamscape,
            DistributionProfile::Commercial,
            true,
        )
        .expect("calm");

        assert_eq!(normal[2].camera_shot, CameraShotKind::BossPhaseReveal);
        assert_eq!(calm[2].camera_shot, CameraShotKind::TwoShotConversation);
        assert!(calm[2].stem_layer_gains[2] < normal[2].stem_layer_gains[2]);
        assert!(calm[3].reduced_motion_calm);
        assert_ne!(
            destination_cues_digest(&normal),
            destination_cues_digest(&calm)
        );
    }

    #[test]
    fn theater_frame_mapper_blocks_forbidden_text_and_enforces_commercial_uuid() {
        let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
        let bad_frame = TheaterCueFrame {
            frame_ms: 0,
            duration_ms: 100,
            end_ms: 100,
            act_id: "book-01-act-01".to_owned(),
            audio_cue_id: "b-01".to_owned(),
            scene_id: "sc-01".to_owned(),
            speaker: "narrator".to_owned(),
            speaker_display_name: "Narrator".to_owned(),
            resolved_voice_id: "non-canonical-uuid".to_owned(),
            voice_resolution_mode: ef_voice_cast_bridge::VoiceResolutionMode::ClonedOfflineProfile,
            fallback_applied: false,
            viseme_hint: crate::timeline::VisemeHint {
                channel: "neutral".to_owned(),
                weight: 0.0,
                pose: ef_stage3d_core::VrmExpressionPose::default(),
            },
            subtitle_text: format!("whispers of {forbidden}"),
            non_verbal_caption: None,
            music_state: MusicState::BossPhaseTwoTransition,
            music_track_id: "ost.hss.boss_phase_two_transition".to_owned(),
            music_gain_db: DEFAULT_DUCK_ATTENUATION_DB,
            camera_shot: CameraShotKind::BossPhaseReveal,
            vfx_choreography: None,
            spoiler_safe: true,
        };
        assert!(matches!(
            map_theater_frame_to_destination_cue(
                &bad_frame,
                StagePlanetaryDestination::HertaSpaceStation,
                DistributionProfile::Commercial,
                false,
            ),
            Err(TheaterPlayerError::SpoilerFirewallBreach { .. })
        ));

        let mut clean_frame = bad_frame;
        clean_frame.subtitle_text = "Betrayal strikes at the peak.".to_owned();
        let mapped = map_theater_frame_to_destination_cue(
            &clean_frame,
            StagePlanetaryDestination::AstralExpressCosmos,
            DistributionProfile::Commercial,
            false,
        )
        .expect("clean mapped frame");
        assert_eq!(mapped.intensity, StageIntensityLayer::Betrayal);
        let hook = mapped.narrator_cue.expect("narrator hook");
        assert_eq!(hook.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
        assert!(hook.fallback_applied);
    }
}
