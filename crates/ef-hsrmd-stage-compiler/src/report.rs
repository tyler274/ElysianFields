//! Deterministic showcase report bridging HSR-MD parsing, Spoiler Firewall verification,
//! Stage3D timeline compilation, 0 ms instant-skip safety, and campaign catalog metadata.

use ef_hsr_story_campaign_complete::build_campaign_catalog;
use ef_stage3d_core::DistributionProfile;
use ef_stage3d_theater_player::{CameraShotKind, MusicState, PlaybackSpeedMode, WorldAlbum};
use serde::{Deserialize, Serialize};

use crate::compile::{HsrmdCompileOptions, compile_hsrmd_to_stage};
use crate::error::HsrmdCompilerError;
use crate::spoiler::{LATE_V4_FORBIDDEN_ALIAS_HASH, contains_restricted_alias};

/// Canonical Book 1 Act 5 showcase HSR-MD script exercising `@dir`, OmniVoice tags,
/// boss phase transitions, sound directives, stage captions, and frame narrator attribution.
#[must_use]
pub const fn showcase_hsrmd_script() -> &'static str {
    r#"---
volume_id: "book-01"
chapter_id: "B01.P5.C01"
act_number: 5
act_title: "Dawn Over the Supply Zone"
pov: "stelle"
location: "hss_supply_zone_platform"
lighting_mood: "cool_slate"
narrator_persona: "aeon_aha_nihilux"
world_album: "hss"
epigraph: "Curio logs insist the platform railings are rated for micro-meteoroid shear. Nobody asked them about dragons."
---

# Supply Zone Rupture

<!-- @amb: id=amb_hss_hull_groan action=start gain_db=-18.0 -->
The reinforced glass shuddered once, holding back the silent dark while alert runes bloomed across the steel.

<!-- @dir: speaker=stelle mood=neutral intensity=0 pace=normal pause_ms=250 camera_shot=medium_two_shot -->
[sigh] Did someone forget to lock the orbital loading bay again?

<!-- @dir: speaker=dan_heng mood=suspicion intensity=1 pace=normal pause_ms=120 camera_shot=closeup_dialogue lighting_mood=amber_alert -->
That isn't a bulkhead alarm. Hull resonance is spiking beneath the rail anchors.

<!-- @dir: speaker=march_7th mood=fear intensity=1 pace=fast pause_ms=120 nv_prefix=surprise-ah camera_shot=medium_two_shot -->
Wait--is that thing unfolding its wings right over the Express?!

<!-- @boss_phase: phase=2 boss="Doomsday Beast" track="ost.hss.boss_phase_two_transition" lighting="crimson_rupture" detail="Antimatter core ignites" -->
<!-- @sfx: id=sfx_antimatter_roar gain_db=-3.0 -->
<!-- @play: stage="Crimson arcs snap across the shattered gantry as the core flares." -->
<!-- @dir: speaker=herta mood=anger intensity=2 pace=fast pause_ms=500 vocal_fx=radio_comm -->
[dissatisfaction-hnn] [pause] [whisper] Clear the deck before my station needs a third coat of paint.

<!-- @dir: speaker=narrator mood=relief intensity=0 pace=slow pause_ms=0 camera_shot=narrator_overlook lighting_mood=cool_slate -->
Once the final blast faded into humming ozone, even the stars seemed to blink politely.
"#
}

/// Deterministic summary report emitted by [`run_hsrmd_stage_compiler_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report surfaces independent boolean readiness gates for CLI/MCP checks"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdStageCompilerReport {
    /// Compiled showcase act identifier.
    pub act_id: String,
    /// Source volume identifier.
    pub volume_id: String,
    /// Internal frame narrator persona attribution lock.
    pub narrator_persona: String,
    /// Total campaign books linked via `ef-hsr-story-campaign-complete`.
    pub campaign_main_books: usize,
    /// Total campaign novellas linked via `ef-hsr-story-campaign-complete`.
    pub campaign_novellas: usize,
    /// Total campaign stage-play acts linked via `ef-hsr-story-campaign-complete`.
    pub campaign_total_acts: usize,
    /// Total parsed `<!-- @dir -->` direction cues in the showcase script.
    pub direction_cues_parsed: usize,
    /// Total extracted OmniVoice and stage-performance tags.
    pub omnivoice_tags_extracted: usize,
    /// Total boss phase transition markers compiled.
    pub boss_phase_transitions: usize,
    /// Total VFX choreography timelines compiled.
    pub vfx_choreographies_compiled: usize,
    /// Total synchronized theater cue frames emitted.
    pub frame_count: usize,
    /// Total compiled duration under `Normal1x` (ms).
    pub normal_duration_ms: u64,
    /// Total compiled duration under `Turbo2x` (ms).
    pub turbo_duration_ms: u64,
    /// Total compiled duration under `SkipInstant` (`0` ms).
    pub skip_duration_ms: u64,
    /// Blocking duration under `SkipInstant` (`0` ms).
    pub skip_blocking_ms: u64,
    /// `true` iff every frame passed the Spoiler Firewall.
    pub spoiler_firewall_passed: bool,
    /// `true` iff a synthetic early-volume restricted alias leak was blocked fail-closed.
    pub early_leak_blocked_fail_closed: bool,
    /// `true` iff a Book 5+ script permits late-v4.x alias text.
    pub late_volume_reveal_permitted: bool,
    /// `true` iff the Commercial licensing gate resolved backed clones to the canonical narrator.
    pub commercial_gate_passed: bool,
    /// Count of cue frames rerouted to the canonical narrator fallback under `Commercial`.
    pub commercial_fallback_substitutions: usize,
    /// Distinct camera shot kinds exercised across the showcase timeline.
    pub camera_shots_used: Vec<CameraShotKind>,
    /// Distinct music states visited across the showcase timeline.
    pub music_states_visited: Vec<MusicState>,
    /// Deterministic FNV-1a digest under `Normal1x`.
    pub normal_digest: u64,
    /// Deterministic FNV-1a digest under `Turbo2x`.
    pub turbo_digest: u64,
    /// Deterministic FNV-1a digest under `SkipInstant`.
    pub skip_digest: u64,
}

fn synthesize_masked_alias() -> String {
    // XOR mask 0x5A matches ef-hsr-story-campaign-complete unit fixtures so no restricted
    // literal appears anywhere in early-volume showcase source code.
    let masked: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    masked.iter().map(|b| char::from(b ^ 0x5A)).collect()
}

/// Runs the deterministic HSR-MD Stage3D compiler showcase across `Normal1x`, `Turbo2x`,
/// `SkipInstant`, `Commercial` fallback, and Spoiler Firewall positive/negative probes.
///
/// # Panics
/// Panics only if the built-in static showcase script or campaign catalog fails self-checks.
#[must_use]
pub fn run_hsrmd_stage_compiler_showcase() -> HsrmdStageCompilerReport {
    let catalog = build_campaign_catalog().expect("canonical campaign catalog must be valid");
    let script = showcase_hsrmd_script();

    let normal = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::NonCommercial,
            max_unlocked_book: 1,
            world_album: Some(WorldAlbum::Hss),
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("showcase Normal1x compile must succeed");

    let turbo = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Turbo2x,
            distribution_profile: DistributionProfile::NonCommercial,
            max_unlocked_book: 1,
            world_album: Some(WorldAlbum::Hss),
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("showcase Turbo2x compile must succeed");

    let skip_commercial = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::SkipInstant,
            distribution_profile: DistributionProfile::Commercial,
            max_unlocked_book: 1,
            world_album: Some(WorldAlbum::Hss),
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("showcase SkipInstant+Commercial compile must succeed");

    let restricted = synthesize_masked_alias();
    debug_assert!(contains_restricted_alias(
        &restricted,
        &[LATE_V4_FORBIDDEN_ALIAS_HASH]
    ));

    let early_leak_script = script.replace(
        "Once the final blast faded",
        &format!("Whispering {restricted}, once the final blast faded"),
    );
    let early_leak_blocked_fail_closed =
        compile_hsrmd_to_stage(&early_leak_script, &HsrmdCompileOptions::default()).is_err();

    let late_reveal_script = format!(
        "---\nvolume_id: \"book-05a\"\nact_number: 1\nact_title: \"Late Reveal\"\npov: \"stelle\"\n---\n\nThe archive finally named {restricted}.\n"
    );
    let late_volume_reveal_permitted =
        compile_hsrmd_to_stage(&late_reveal_script, &HsrmdCompileOptions::default()).is_ok();

    let mut camera_shots_used = Vec::new();
    let mut music_states_visited = Vec::new();
    for frame in &normal.theater_timeline.frames {
        if !camera_shots_used.contains(&frame.camera_shot) {
            camera_shots_used.push(frame.camera_shot);
        }
        if !music_states_visited.contains(&frame.music_state) {
            music_states_visited.push(frame.music_state);
        }
    }

    HsrmdStageCompilerReport {
        act_id: normal.act_id,
        volume_id: normal.volume_id,
        narrator_persona: normal.narrator_persona,
        campaign_main_books: catalog.main_book_count,
        campaign_novellas: catalog.novella_count,
        campaign_total_acts: catalog.total_act_count,
        direction_cues_parsed: normal.direction_cue_count,
        omnivoice_tags_extracted: normal.omnivoice_tag_count,
        boss_phase_transitions: normal.boss_transitions.len(),
        vfx_choreographies_compiled: normal.vfx_choreographies.len(),
        frame_count: normal.theater_timeline.frames.len(),
        normal_duration_ms: normal.total_duration_ms,
        turbo_duration_ms: turbo.total_duration_ms,
        skip_duration_ms: skip_commercial.total_duration_ms,
        skip_blocking_ms: skip_commercial.blocking_duration_ms,
        spoiler_firewall_passed: normal.spoiler_report.passed
            && normal
                .theater_timeline
                .frames
                .iter()
                .all(|f| f.spoiler_safe),
        early_leak_blocked_fail_closed,
        late_volume_reveal_permitted,
        commercial_gate_passed: skip_commercial
            .theater_timeline
            .commercial_gate_report
            .passed,
        commercial_fallback_substitutions: skip_commercial
            .theater_timeline
            .commercial_gate_report
            .substituted_count,
        camera_shots_used,
        music_states_visited,
        normal_digest: normal.digest,
        turbo_digest: turbo.digest,
        skip_digest: skip_commercial.digest,
    }
}

/// Runs [`run_hsrmd_stage_compiler_showcase`] and serializes the report as pretty JSON.
///
/// # Errors
/// Returns [`HsrmdCompilerError::SerializationError`] if JSON serialization fails.
pub fn run_hsrmd_stage_compiler_showcase_json() -> Result<String, HsrmdCompilerError> {
    let report = run_hsrmd_stage_compiler_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| HsrmdCompilerError::SerializationError(err.to_string()))
}
