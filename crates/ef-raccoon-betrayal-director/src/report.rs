//! Typed showcase report and JSON export API for `[G49.4]` integration wiring.

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    DEFAULT_BASE_BOSS_HP, DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_LOOT_HEIST_PCT,
    DEFAULT_SEAT_STARTING_GOLD,
};
use serde::{Deserialize, Serialize};

use crate::audio::AudioShiftCue;
use crate::director::RaccoonBetrayalDirector;
use crate::settlement::DirectorOutcome;
use crate::soak::{DEFAULT_SOAK_SEED, SOAK_RAID_COUNT, SoakSummaryReport, run_fairness_soak};

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Deterministic showcase report summarizing a featured raid plus the 200-raid fairness soak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonBetrayalShowcaseReport {
    /// Stable report schema version (`1`).
    pub schema_version: u32,
    /// Session identifier of the featured walkthrough raid.
    pub featured_session_id: String,
    /// Ordered music shift cues captured across `CoOpRaid -> HeelTurnBetrayal -> FinalHeist`.
    pub music_progression: Vec<AudioShiftCue>,
    /// Terminal outcome of the featured walkthrough raid.
    pub sample_outcome: DirectorOutcome,
    /// True if the featured raid conserved gold and shards strictly.
    pub sample_conservation_verified: bool,
    /// Number of fog-of-war redaction leaks detected during the featured raid (`0`).
    pub sample_redaction_violations: usize,
    /// Aggregated deterministic 200-raid fairness soak summary.
    pub soak_summary: SoakSummaryReport,
    /// Fail-closed gate confirming zero conservation violations and zero redaction leaks.
    pub all_invariants_passed: bool,
    /// Deterministic 64-bit FNV-1a digest over the showcase report.
    pub fnv1a_digest: u64,
}

/// Runs the deterministic Trashy Raccoon 1v3 betrayal director showcase and 200-raid soak.
#[must_use]
pub fn run_raccoon_betrayal_director_showcase() -> RaccoonBetrayalShowcaseReport {
    let session_id = "raccoon-director-showcase-001";
    let mut director = RaccoonBetrayalDirector::new_1v3(
        session_id,
        0x0000_0000_0000_cafe,
        "Stellaron Trash-Lord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        DEFAULT_INITIAL_TEAM_VAULT,
        DEFAULT_LOOT_HEIST_PCT,
    )
    .expect("valid showcase director session");

    let mut sample_redaction_violations = 0usize;
    let _ = director.start_raid().expect("opening raid music cue");
    sample_redaction_violations += director.verify_all_views_redacted().len();

    let traitor = director.authoritative_traitor();
    let _ = director
        .perform_covert_skim(traitor, 20)
        .expect("featured covert skim");
    sample_redaction_violations += director.verify_all_views_redacted().len();

    let attacks = [
        (PlayerId(1), 30),
        (PlayerId(2), 30),
        (PlayerId(3), 30),
        (PlayerId(4), 15),
    ];
    let _ = director
        .execute_coop_turn(&attacks, 4)
        .expect("featured co-op turn");
    if !director.is_revealed() {
        let _ = director
            .trigger_mid_boss_heel_turn(true)
            .expect("featured Heel-Turn cue");
    }
    let _ = director
        .enter_final_heist()
        .expect("featured FinalHeist cue");

    for loyalist in director.living_loyalists() {
        if director.is_seat_alive(traitor) && !director.phase().is_terminal() {
            let _ = director
                .resolve_combat_attack_seat(loyalist, traitor, 25)
                .expect("featured loyalist strike");
        }
    }
    if !director.phase().is_terminal() {
        let remaining_boss = u32::try_from(director.boss_hp().max(1)).unwrap_or(1);
        if let Some(&finisher) = director.living_loyalists().first() {
            let _ = director
                .resolve_combat_attack_boss(finisher, remaining_boss)
                .expect("featured boss kill");
        }
    }

    let ledger = director.settle().expect("featured raid settles");
    let soak_summary = run_fairness_soak(DEFAULT_SOAK_SEED, SOAK_RAID_COUNT);
    let all_invariants_passed = ledger.conservation_verified
        && sample_redaction_violations == 0
        && soak_summary.conservation_violations == 0
        && soak_summary.redaction_violations == 0
        && director.audio_cues().len() == 3;

    let mut digest = FNV1A_64_OFFSET_BASIS;
    for byte in session_id.bytes() {
        digest ^= u64::from(byte);
        digest = digest.wrapping_mul(FNV1A_64_PRIME);
    }
    for byte in soak_summary.fnv1a_digest.to_le_bytes() {
        digest ^= u64::from(byte);
        digest = digest.wrapping_mul(FNV1A_64_PRIME);
    }
    digest ^= u64::from(u8::from(all_invariants_passed));
    digest = digest.wrapping_mul(FNV1A_64_PRIME);

    RaccoonBetrayalShowcaseReport {
        schema_version: 1,
        featured_session_id: session_id.to_owned(),
        music_progression: director.audio_cues().to_vec(),
        sample_outcome: ledger.outcome,
        sample_conservation_verified: ledger.conservation_verified,
        sample_redaction_violations,
        soak_summary,
        all_invariants_passed,
        fnv1a_digest: digest,
    }
}

/// Runs [`run_raccoon_betrayal_director_showcase`] and returns deterministic pretty JSON.
#[must_use]
pub fn run_raccoon_betrayal_director_showcase_json() -> String {
    serde_json::to_string_pretty(&run_raccoon_betrayal_director_showcase())
        .expect("showcase report serializes to JSON")
}
