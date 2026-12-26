//! Deterministic end-to-end showcase runner for `ef-voice-emote-director`.

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::director::VoiceEmoteDirector;
use crate::types::{DirectorCounters, DispatchDecision, VoiceDirectorConfig, VoiceEventKind};

/// Summary report emitted by [`showcase_voice_emote_director`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceEmoteShowcaseReport {
    /// Total cues registered in the canonical catalog.
    pub catalog_cue_count: usize,
    /// Number of distinct events covered by the canonical catalog.
    pub covered_event_count: usize,
    /// Dispatches from a scripted non-commercial Commander match highlighting preemption and cooldown.
    pub non_commercial_decisions: Vec<DispatchDecision>,
    /// Counters for the non-commercial run.
    pub non_commercial_counters: DirectorCounters,
    /// FNV-1a 64-bit state digest for the non-commercial run.
    pub non_commercial_digest: u64,
    /// Dispatches from the same match under `Commercial` fail-closed fallback gating.
    pub commercial_decisions: Vec<DispatchDecision>,
    /// Counters for the commercial run.
    pub commercial_counters: DirectorCounters,
    /// FNV-1a 64-bit state digest for the commercial run.
    pub commercial_digest: u64,
}

fn run_scripted_match(
    profile: DistributionProfile,
) -> (Vec<DispatchDecision>, DirectorCounters, u64) {
    let config = VoiceDirectorConfig {
        distribution_profile: profile,
        ..VoiceDirectorConfig::default()
    };
    let mut director = VoiceEmoteDirector::new(config).expect("canonical showcase config valid");
    let script = [
        (VoiceEventKind::MulliganKeep, 0),
        (VoiceEventKind::EmoteTriggered, 300), // suppressed or active priority
        (VoiceEventKind::CommanderCast, 800),  // preempts ambient mulligan
        (VoiceEventKind::Counterspell, 4_500),
        (VoiceEventKind::BoardWipe, 9_000),
        (VoiceEventKind::Betrayal, 14_000),
        (VoiceEventKind::TopdeckMiracle, 19_000),
        (VoiceEventKind::MonarchCrownStolen, 24_000),
        (VoiceEventKind::StackOverflowChain, 29_000),
        (VoiceEventKind::EmoteTriggered, 34_000),
        (VoiceEventKind::LethalSwing, 34_500), // preempts ambient emote
        (VoiceEventKind::MatchVictory, 35_000), // preempts lethal swing
    ];
    let decisions = script
        .into_iter()
        .map(|(ev, ts)| director.dispatch_event(ev, ts))
        .collect();
    let counters = director.counters().clone();
    let digest = director.state_digest();
    (decisions, counters, digest)
}

/// Runs a deterministic dual-profile showcase across all 12 tabletop event triggers.
#[must_use]
pub fn showcase_voice_emote_director() -> VoiceEmoteShowcaseReport {
    let baseline = VoiceEmoteDirector::new(VoiceDirectorConfig::default())
        .expect("canonical showcase config valid");
    let catalog_cue_count = baseline.catalog().len();
    let covered_event_count = VoiceEventKind::all().len();

    let (non_commercial_decisions, non_commercial_counters, non_commercial_digest) =
        run_scripted_match(DistributionProfile::NonCommercial);
    let (commercial_decisions, commercial_counters, commercial_digest) =
        run_scripted_match(DistributionProfile::Commercial);

    VoiceEmoteShowcaseReport {
        catalog_cue_count,
        covered_event_count,
        non_commercial_decisions,
        non_commercial_counters,
        non_commercial_digest,
        commercial_decisions,
        commercial_counters,
        commercial_digest,
    }
}

/// Serializes [`showcase_voice_emote_director`] output as pretty-printed JSON.
#[must_use]
pub fn showcase_voice_emote_director_json() -> String {
    serde_json::to_string_pretty(&showcase_voice_emote_director())
        .expect("showcase report serialization infallible")
}
