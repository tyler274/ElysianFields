//! Deterministic offline HSR character and Aeon Aha frame-narrator event cues plus
//! the offline local-LLM prompt/response JSON contract.
//!
//! Covers:
//! - `DecklistVisibilityReveal` (`Closed` hidden-tech surprise vs `Open` revealed list)
//! - `RaccoonBetrayalDrop` (unsecured satchel stolen!)
//! - `AnteWagerLocked` / `AnteSettled` (`PlayerNegotiated` / `NpcEnforced` / `EnvironmentalEnforced`)
//! - `GemCutCompleted` (`Raw..=Flawless`, `FrontSignetIntaglio`, `ReverseCharacterIntaglio`,
//!   `EssexCrystalMasterwork`)
//!
//! Zero live network calls: local-LLM support is strictly an offline prompt builder,
//! JSON codec, spoiler firewall scrubber, and commercial narrator fallback validator.

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::dynamic_narrator::{
    DirectedAudioCue, NarrationTriggerReason, contains_spoiler_leak, is_printable_ascii,
};
use crate::error::VoiceDirectorError;
use crate::local_llm_persona::format_speaker_display_name;
use crate::types::{
    AHA_NARRATOR_SPEAKER_ID, BPS_SCALE, CuePriority, FALLBACK_VOICE_ID, VoiceEventKind,
};

/// Schema tag versioned on offline local-LLM prompt and response JSON documents.
pub const LOCAL_LLM_CUE_SCHEMA_VERSION: &str = "hsr_narrator_cue_v1";

/// Maximum accepted character length for a local-LLM generated spoken cue line.
pub const MAX_LOCAL_LLM_LINE_LEN: usize = 240;

/// Minimum `iso` optical score (BPS) required for `EssexCrystalMasterwork`.
pub const ESSEX_MIN_ISO_BPS: u16 = 9_000;

/// Minimum `cos` optical score (BPS) required for `EssexCrystalMasterwork`.
pub const ESSEX_MIN_COS_BPS: u16 = 9_000;

/// Minimum `fire` optical score (BPS) required for `EssexCrystalMasterwork`.
pub const ESSEX_MIN_FIRE_BPS: u16 = 8_500;

/// Maximum `windowing_penalty` (BPS) allowed for `EssexCrystalMasterwork`.
pub const ESSEX_MAX_WINDOWING_PENALTY_BPS: u16 = 500;

/// Canonical decklist visibility mode reused from `ef-mtg-deckbuilder`.
pub use ef_mtg_deckbuilder::DecklistVisibility as DecklistVisibilityMode;

/// Compatibility label helper for [`DecklistVisibilityMode`].
pub trait DecklistVisibilityLabelExt {
    /// Canonical pure-ASCII label.
    #[allow(clippy::wrong_self_convention)]
    #[must_use]
    fn as_str(self) -> &'static str;
}

impl DecklistVisibilityLabelExt for DecklistVisibilityMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
        }
    }
}

/// Political/ante wager enforcement mode mirroring `ef-mtg-politics::WagerEnforcementKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteEnforcementMode {
    /// Direct unanimous agreement between human/player seats.
    PlayerNegotiated,
    /// Broker-enforced wager with optional fee in BPS.
    NpcEnforced,
    /// Hazard-enforced environmental toll (`beneficiary: None`).
    EnvironmentalEnforced,
}

impl AnteEnforcementMode {
    /// Canonical pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlayerNegotiated => "player_negotiated",
            Self::NpcEnforced => "npc_enforced",
            Self::EnvironmentalEnforced => "environmental_enforced",
        }
    }
}

/// Settlement outcome for a locked ante wager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteSettlementOutcome {
    /// Winner claimed the escrowed stakes.
    WinnerClaimed,
    /// Breach penalty transferred stakes to the wronged party.
    BreachForfeited,
    /// Environmental hazard absorbed the forfeited stake.
    HazardClaimed,
    /// Match ended in a draw; stakes refunded cleanly.
    DrawRefunded,
}

impl AnteSettlementOutcome {
    /// Canonical pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WinnerClaimed => "winner_claimed",
            Self::BreachForfeited => "breach_forfeited",
            Self::HazardClaimed => "hazard_claimed",
            Self::DrawRefunded => "draw_refunded",
        }
    }
}

/// Lapidary ascendancy grade mirroring `ef-lapidary-extraction::AscendancyGrade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemAscendancyGrade {
    Raw,
    Cut,
    Faceted,
    Radiant,
    Prismatic,
    Flawless,
}

impl GemAscendancyGrade {
    /// All six canonical ascendancy grades in ascending quality order.
    pub const ALL: [Self; 6] = [
        Self::Raw,
        Self::Cut,
        Self::Faceted,
        Self::Radiant,
        Self::Prismatic,
        Self::Flawless,
    ];

    /// Canonical pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Cut => "cut",
            Self::Faceted => "faceted",
            Self::Radiant => "radiant",
            Self::Prismatic => "prismatic",
            Self::Flawless => "flawless",
        }
    }

    /// Returns `true` when this grade qualifies for intaglio carving.
    #[must_use]
    pub const fn is_intaglio_eligible(self) -> bool {
        matches!(self, Self::Prismatic | Self::Flawless)
    }
}

/// Peak intaglio carving tier mirroring `ef-lapidary-extraction::IntaglioTier`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemIntaglioTier {
    /// No relief carving unlocked (`Raw..=Radiant`).
    None,
    /// Front-table signet relief unlocked at `Prismatic`.
    FrontSignetIntaglio,
    /// Reverse-pavilion character relief unlocked at `Flawless`.
    ReverseCharacterIntaglio,
    /// Peak Essex dome reverse intaglio requiring schematic and peak optics.
    EssexCrystalMasterwork,
}

impl GemIntaglioTier {
    /// All four canonical intaglio tiers in ascending order.
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::FrontSignetIntaglio,
        Self::ReverseCharacterIntaglio,
        Self::EssexCrystalMasterwork,
    ];

    /// Canonical pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::FrontSignetIntaglio => "front_signet_intaglio",
            Self::ReverseCharacterIntaglio => "reverse_character_intaglio",
            Self::EssexCrystalMasterwork => "essex_crystal_masterwork",
        }
    }
}

/// Derives the deterministic [`GemIntaglioTier`] from grade, schematic ownership, and BPS optics.
#[must_use]
pub const fn derive_intaglio_tier(
    grade: GemAscendancyGrade,
    has_master_schematic: bool,
    iso_bps: u16,
    cos_bps: u16,
    fire_bps: u16,
    windowing_penalty_bps: u16,
) -> GemIntaglioTier {
    match grade {
        GemAscendancyGrade::Raw
        | GemAscendancyGrade::Cut
        | GemAscendancyGrade::Faceted
        | GemAscendancyGrade::Radiant => GemIntaglioTier::None,
        GemAscendancyGrade::Prismatic => GemIntaglioTier::FrontSignetIntaglio,
        GemAscendancyGrade::Flawless => {
            if has_master_schematic
                && iso_bps >= ESSEX_MIN_ISO_BPS
                && cos_bps >= ESSEX_MIN_COS_BPS
                && fire_bps >= ESSEX_MIN_FIRE_BPS
                && windowing_penalty_bps <= ESSEX_MAX_WINDOWING_PENALTY_BPS
            {
                GemIntaglioTier::EssexCrystalMasterwork
            } else {
                GemIntaglioTier::ReverseCharacterIntaglio
            }
        }
    }
}

/// Event payload emitted when a decklist visibility reveal or surprise tech occurs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecklistVisibilityRevealEvent {
    /// Active visibility mode (`Closed` hidden-tech surprise vs `Open` revealed list).
    pub visibility: DecklistVisibilityMode,
    /// Player seat label.
    pub player_seat: String,
    /// Optional revealed card name.
    pub card_name: Option<String>,
    /// Surprise swing metric in basis points (`0..=10_000`).
    pub surprise_power_bps: u16,
}

/// Event payload emitted when a raccoon betrayal drops/steals an unsecured satchel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonBetrayalDropEvent {
    /// Thief / betrayer identifier.
    pub thief_id: String,
    /// Victim identifier whose unsecured satchel dropped.
    pub victim_id: String,
    /// Number of unsecured items lost.
    pub satchel_items_lost: u32,
    /// Total scrap value stolen.
    pub scrap_value_lost: u64,
    /// `true` when soulbound starter items remained protected.
    pub soulbound_spared: bool,
}

/// Event payload emitted when an ante wager locks into escrow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteWagerLockedEvent {
    /// Deal or wager identifier.
    pub deal_id: String,
    /// Enforcement mechanism.
    pub enforcement: AnteEnforcementMode,
    /// Number of staked items or cards locked.
    pub stake_count: u32,
    /// Number of consenting participants.
    pub participant_count: u32,
    /// Clamped broker fee in BPS (used for `NpcEnforced`).
    pub broker_fee_bps: u16,
    /// Optional environmental hazard label (used for `EnvironmentalEnforced`).
    pub hazard_label: Option<String>,
}

/// Event payload emitted when a locked ante wager settles once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteSettledEvent {
    /// Deal or wager identifier.
    pub deal_id: String,
    /// Enforcement mechanism.
    pub enforcement: AnteEnforcementMode,
    /// Final settlement outcome.
    pub outcome: AnteSettlementOutcome,
    /// Optional winner/counterparty ID (`None` for environmental hazard or draw refund).
    pub beneficiary_id: Option<String>,
    /// Clamped broker fee in BPS (used for `NpcEnforced`).
    pub broker_fee_bps: u16,
}

/// Event payload emitted when lapidary gem cutting completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemCutCompletedEvent {
    /// Pure-ASCII gem or schematic name.
    pub gem_name: String,
    /// Final ascendancy grade (`Raw..=Flawless`).
    pub grade: GemAscendancyGrade,
    /// Resulting intaglio relief tier.
    pub intaglio_tier: GemIntaglioTier,
    /// Optical `iso` score in BPS (`0..=10_000`).
    pub iso_bps: u16,
    /// Optical `cos` score in BPS (`0..=10_000`).
    pub cos_bps: u16,
    /// Optical `fire` score in BPS (`0..=10_000`).
    pub fire_bps: u16,
    /// Windowing optical penalty in BPS (`0..=10_000`).
    pub windowing_penalty_bps: u16,
}

/// Unified high-signal tabletop event input for HSR character + Aeon Aha narrator cues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TableEventCueInput {
    /// Decklist visibility reveal (`Closed` hidden-tech surprise vs `Open` revealed list).
    DecklistVisibilityReveal(DecklistVisibilityRevealEvent),
    /// Unsecured satchel stolen during a raccoon betrayal drop.
    RaccoonBetrayalDrop(RaccoonBetrayalDropEvent),
    /// Ante wager escrowed and locked unanimously.
    AnteWagerLocked(AnteWagerLockedEvent),
    /// Ante wager settled atomically.
    AnteSettled(AnteSettledEvent),
    /// Lapidary gem cut completed with ascendancy and intaglio tier.
    GemCutCompleted(GemCutCompletedEvent),
}

impl TableEventCueInput {
    /// Stable pure-ASCII event tag for cue IDs and prompt serialization.
    #[must_use]
    pub const fn event_tag(&self) -> &'static str {
        match self {
            Self::DecklistVisibilityReveal(e) => match e.visibility {
                DecklistVisibilityMode::Closed => "decklist_reveal_closed",
                DecklistVisibilityMode::Open => "decklist_reveal_open",
            },
            Self::RaccoonBetrayalDrop(_) => "raccoon_betrayal_drop",
            Self::AnteWagerLocked(e) => match e.enforcement {
                AnteEnforcementMode::PlayerNegotiated => "ante_locked_player",
                AnteEnforcementMode::NpcEnforced => "ante_locked_npc",
                AnteEnforcementMode::EnvironmentalEnforced => "ante_locked_env",
            },
            Self::AnteSettled(e) => match e.enforcement {
                AnteEnforcementMode::PlayerNegotiated => "ante_settled_player",
                AnteEnforcementMode::NpcEnforced => "ante_settled_npc",
                AnteEnforcementMode::EnvironmentalEnforced => "ante_settled_env",
            },
            Self::GemCutCompleted(e) => match e.intaglio_tier {
                GemIntaglioTier::None => "gem_cut_standard",
                GemIntaglioTier::FrontSignetIntaglio => "gem_cut_front_signet",
                GemIntaglioTier::ReverseCharacterIntaglio => "gem_cut_reverse_intaglio",
                GemIntaglioTier::EssexCrystalMasterwork => "gem_cut_essex_masterwork",
            },
        }
    }

    /// Maps this domain event onto the closest canonical [`VoiceEventKind`].
    #[must_use]
    pub const fn voice_event_kind(&self) -> VoiceEventKind {
        match self {
            Self::DecklistVisibilityReveal(e) => match e.visibility {
                DecklistVisibilityMode::Closed => VoiceEventKind::TopdeckMiracle,
                DecklistVisibilityMode::Open => VoiceEventKind::MulliganKeep,
            },
            Self::RaccoonBetrayalDrop(_) => VoiceEventKind::Betrayal,
            Self::AnteWagerLocked(_) => VoiceEventKind::CommanderCast,
            Self::AnteSettled(e) => match e.outcome {
                AnteSettlementOutcome::BreachForfeited | AnteSettlementOutcome::HazardClaimed => {
                    VoiceEventKind::Betrayal
                }
                AnteSettlementOutcome::WinnerClaimed => VoiceEventKind::MatchVictory,
                AnteSettlementOutcome::DrawRefunded => VoiceEventKind::MulliganKeep,
            },
            Self::GemCutCompleted(e) => match e.intaglio_tier {
                GemIntaglioTier::EssexCrystalMasterwork => VoiceEventKind::MatchVictory,
                GemIntaglioTier::ReverseCharacterIntaglio => VoiceEventKind::TopdeckMiracle,
                GemIntaglioTier::FrontSignetIntaglio => VoiceEventKind::CommanderCast,
                GemIntaglioTier::None => VoiceEventKind::EmoteTriggered,
            },
        }
    }

    /// Returns the cue priority tier appropriate for this event's dramatic weight.
    #[must_use]
    pub const fn priority(&self) -> CuePriority {
        match self {
            Self::DecklistVisibilityReveal(e) => match e.visibility {
                DecklistVisibilityMode::Closed => CuePriority::Dramatic,
                DecklistVisibilityMode::Open => CuePriority::Standard,
            },
            Self::RaccoonBetrayalDrop(_) => CuePriority::Critical,
            Self::AnteWagerLocked(_) => CuePriority::Dramatic,
            Self::AnteSettled(e) => match e.outcome {
                AnteSettlementOutcome::BreachForfeited => CuePriority::Critical,
                AnteSettlementOutcome::HazardClaimed | AnteSettlementOutcome::WinnerClaimed => {
                    CuePriority::Dramatic
                }
                AnteSettlementOutcome::DrawRefunded => CuePriority::Standard,
            },
            Self::GemCutCompleted(e) => match e.intaglio_tier {
                GemIntaglioTier::EssexCrystalMasterwork => CuePriority::Critical,
                GemIntaglioTier::ReverseCharacterIntaglio => CuePriority::Dramatic,
                GemIntaglioTier::FrontSignetIntaglio => CuePriority::Standard,
                GemIntaglioTier::None => CuePriority::Ambient,
            },
        }
    }
}

/// Pure-ASCII offline prompt document emitted for a local-LLM narrator/character backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmCuePrompt {
    /// Contract schema version (`LOCAL_LLM_CUE_SCHEMA_VERSION`).
    pub schema_version: String,
    /// Stable event tag matching `TableEventCueInput::event_tag`.
    pub event_tag: String,
    /// Target speaker ID (`aha_narrator` in Commercial builds).
    pub speaker_id: String,
    /// Short pure-ASCII persona direction hint.
    pub persona_style: String,
    /// Active licensing distribution profile.
    pub distribution_profile: DistributionProfile,
    /// Maximum requested line length in ASCII bytes.
    pub max_chars: usize,
    /// Always `true`: responses must contain printable ASCII only.
    pub require_pure_ascii: bool,
    /// Always `true`: responses must pass the fail-closed spoiler firewall.
    pub spoiler_firewall_enabled: bool,
    /// Pure-ASCII system instruction for the local LLM.
    pub system_instruction: String,
    /// Pure-ASCII sanitized event description prompt.
    pub user_prompt: String,
    /// Locked commercial narrator fallback UUID.
    pub fallback_voice_id: String,
}

/// Pure-ASCII offline JSON response expected from a local-LLM narrator/character backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmCueResponse {
    /// Contract schema version (`LOCAL_LLM_CUE_SCHEMA_VERSION`).
    pub schema_version: String,
    /// Proposed speaker identifier.
    pub speaker_id: String,
    /// Proposed spoken line (printable ASCII, spoiler-free, `<= MAX_LOCAL_LLM_LINE_LEN`).
    pub line: String,
    /// Bracketed OmniVoice cue tag (e.g. `[laugh]`, `[heh]`, `[sigh]`, `[tone:wry]`).
    pub omnivoice_tag: String,
    /// Pure-ASCII Qwen-TTS prosody directive.
    pub qwen_tts_style: String,
    /// Proposed HOYO-MiX stem intensity in basis points (`0..=10_000`).
    pub stem_intensity_bps: u16,
}

/// Audit record returned when validating an offline local-LLM JSON response with fail-closed fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmCueResolution {
    /// Final validated or deterministically substituted audio cue.
    pub cue: DirectedAudioCue,
    /// `true` when the response failed validation and fell back to the deterministic line.
    pub used_offline_fallback: bool,
    /// Diagnostic reason when `used_offline_fallback == true`.
    pub rejection_reason: Option<String>,
}

/// Returns `true` when `text` is non-empty, printable ASCII, and free of spoiler leaks.
#[must_use]
pub fn is_spoiler_safe_line(text: &str) -> bool {
    !text.trim().is_empty() && is_printable_ascii(text) && !contains_spoiler_leak(text)
}

fn sanitize_label<'a>(raw: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !is_printable_ascii(trimmed) || contains_spoiler_leak(trimmed) {
        fallback
    } else {
        trimmed
    }
}

fn sanitize_speaker_for_profile(
    preferred_speaker: Option<&str>,
    profile: DistributionProfile,
) -> (String, bool) {
    if profile == DistributionProfile::Commercial {
        let rerouted = preferred_speaker.is_some_and(|s| s.trim() != AHA_NARRATOR_SPEAKER_ID);
        return (AHA_NARRATOR_SPEAKER_ID.to_owned(), rerouted);
    }
    match preferred_speaker {
        Some(raw) if is_spoiler_safe_line(raw) => (raw.trim().to_owned(), false),
        Some(_) => (AHA_NARRATOR_SPEAKER_ID.to_owned(), true),
        None => (AHA_NARRATOR_SPEAKER_ID.to_owned(), false),
    }
}

fn pick_deterministic<'a>(seed: u64, options: &[&'a str]) -> &'a str {
    if options.is_empty() {
        return "";
    }
    let idx = usize::try_from(seed % (options.len() as u64)).unwrap_or(0);
    options[idx]
}

fn summarize_event_ascii(event: &TableEventCueInput) -> String {
    match event {
        TableEventCueInput::DecklistVisibilityReveal(e) => {
            let seat = sanitize_label(&e.player_seat, "a seat");
            let card = e
                .card_name
                .as_deref()
                .map(|c| sanitize_label(c, "an unnamed card"));
            match (e.visibility, card) {
                (DecklistVisibilityMode::Closed, Some(c)) => format!(
                    "Closed decklist surprise reveal by {seat}: {c} ({} bps surprise).",
                    e.surprise_power_bps.min(BPS_SCALE)
                ),
                (DecklistVisibilityMode::Closed, None) => format!(
                    "Closed decklist hidden-tech reveal by {seat} ({} bps surprise).",
                    e.surprise_power_bps.min(BPS_SCALE)
                ),
                (DecklistVisibilityMode::Open, Some(c)) => {
                    format!("Open decklist list reveal for {seat}: highlighting {c}.")
                }
                (DecklistVisibilityMode::Open, None) => {
                    format!("Open decklist mode active for {seat}: every card on the ledger.")
                }
            }
        }
        TableEventCueInput::RaccoonBetrayalDrop(e) => {
            let thief = sanitize_label(&e.thief_id, "the rival");
            let victim = sanitize_label(&e.victim_id, "the carrier");
            let spared = if e.soulbound_spared {
                "soulbound starter spared"
            } else {
                "no soulbound ward triggered"
            };
            format!(
                "Raccoon betrayal drop: {thief} snatched {} unsecured item(s) worth {} scrap from {victim} ({spared}).",
                e.satchel_items_lost, e.scrap_value_lost
            )
        }
        TableEventCueInput::AnteWagerLocked(e) => {
            let deal = sanitize_label(&e.deal_id, "deal");
            let hazard = e
                .hazard_label
                .as_deref()
                .map(|h| sanitize_label(h, "the hazard"))
                .unwrap_or("the hazard");
            match e.enforcement {
                AnteEnforcementMode::PlayerNegotiated => format!(
                    "Ante locked ({deal}): player-negotiated wager with {} stake(s) across {} seat(s).",
                    e.stake_count, e.participant_count
                ),
                AnteEnforcementMode::NpcEnforced => format!(
                    "Ante locked ({deal}): NPC-enforced wager with {} stake(s), broker fee {} bps.",
                    e.stake_count,
                    e.broker_fee_bps.min(BPS_SCALE)
                ),
                AnteEnforcementMode::EnvironmentalEnforced => format!(
                    "Ante locked ({deal}): environmental toll enforced by {hazard} on {} stake(s).",
                    e.stake_count
                ),
            }
        }
        TableEventCueInput::AnteSettled(e) => {
            let deal = sanitize_label(&e.deal_id, "deal");
            let beneficiary = e
                .beneficiary_id
                .as_deref()
                .map(|b| sanitize_label(b, "the claimant"))
                .unwrap_or("the escrow vault");
            format!(
                "Ante settled ({deal}): {} via {} for {beneficiary} (fee {} bps).",
                e.outcome.as_str(),
                e.enforcement.as_str(),
                e.broker_fee_bps.min(BPS_SCALE)
            )
        }
        TableEventCueInput::GemCutCompleted(e) => {
            let gem = sanitize_label(&e.gem_name, "uncut crystal");
            format!(
                "Gem cut completed: {gem} graded {} with tier {} (iso={} cos={} fire={} windowing={}).",
                e.grade.as_str(),
                e.intaglio_tier.as_str(),
                e.iso_bps.min(BPS_SCALE),
                e.cos_bps.min(BPS_SCALE),
                e.fire_bps.min(BPS_SCALE),
                e.windowing_penalty_bps.min(BPS_SCALE)
            )
        }
    }
}

fn deterministic_line_and_style(
    event: &TableEventCueInput,
    seed: u64,
) -> (String, &'static str, &'static str, u16) {
    match event {
        TableEventCueInput::DecklistVisibilityReveal(e) => {
            let seat = sanitize_label(&e.player_seat, "someone");
            let card = e
                .card_name
                .as_deref()
                .map(|c| sanitize_label(c, "a secret card"));
            match e.visibility {
                DecklistVisibilityMode::Closed => {
                    let line = match card {
                        Some(c) => format!(
                            "Surprise! Nobody had {c} on their scouting sheet when {seat} flipped it face up."
                        ),
                        None => pick_deterministic(
                            seed,
                            &[
                                "Closed decklists strike again! Nobody saw that hidden tech coming.",
                                "Surprise off the top! That card was never in the rumor mill.",
                            ],
                        )
                        .to_owned(),
                    };
                    (line, "[gasp]", "wry_delighted_reveal", 8_200)
                }
                DecklistVisibilityMode::Open => {
                    let line = match card {
                        Some(c) => format!(
                            "Open ledger on the felt: {seat} telegraphed {c} from turn one and dared the table to answer."
                        ),
                        None => pick_deterministic(
                            seed,
                            &[
                                "Every decklist sits open in daylight. Bold of anyone to bluff now.",
                                "Open lists, sharp eyes, zero excuses when the combo drops.",
                            ],
                        )
                        .to_owned(),
                    };
                    (line, "[heh]", "dry_observant_analytical", 5_800)
                }
            }
        }
        TableEventCueInput::RaccoonBetrayalDrop(e) => {
            let thief = sanitize_label(&e.thief_id, "the rival");
            let victim = sanitize_label(&e.victim_id, "the carrier");
            let tail = if e.soulbound_spared {
                " At least the soulbound starter survived the ambush."
            } else {
                ""
            };
            let line = format!(
                "Unsecured satchel down! {thief} walked off with {} item(s) worth {} scrap from {victim}.{tail}",
                e.satchel_items_lost, e.scrap_value_lost
            );
            (line, "[laugh]", "theatrical_chaotic_betrayal", 9_400)
        }
        TableEventCueInput::AnteWagerLocked(e) => {
            let deal = sanitize_label(&e.deal_id, "the ledger");
            match e.enforcement {
                AnteEnforcementMode::PlayerNegotiated => {
                    let line = format!(
                        "Handshake sealed on {deal}: {} stake(s) locked between consenting rivals.",
                        e.stake_count
                    );
                    (line, "[heh]", "warm_conspiratorial_wry", 6_800)
                }
                AnteEnforcementMode::NpcEnforced => {
                    let fee = e.broker_fee_bps.min(BPS_SCALE) / 100;
                    let line = format!(
                        "Broker lock on {deal}: {} stake(s) in escrow, and the house skims {fee} percent.",
                        e.stake_count
                    );
                    (line, "[sigh]", "dry_mercantile_deadpan", 7_100)
                }
                AnteEnforcementMode::EnvironmentalEnforced => {
                    let hazard = e
                        .hazard_label
                        .as_deref()
                        .map(|h| sanitize_label(h, "the storm"))
                        .unwrap_or("the storm");
                    let line = format!(
                        "{hazard} claims the escrow on {deal}. Pay the toll or lose {} stake(s).",
                        e.stake_count
                    );
                    (line, "[gasp]", "ominous_cosmic_echo", 7_900)
                }
            }
        }
        TableEventCueInput::AnteSettled(e) => {
            let deal = sanitize_label(&e.deal_id, "the ledger");
            let beneficiary = e
                .beneficiary_id
                .as_deref()
                .map(|b| sanitize_label(b, "the winner"));
            let line = match (e.enforcement, e.outcome, beneficiary) {
                (AnteEnforcementMode::EnvironmentalEnforced, _, _)
                | (_, AnteSettlementOutcome::HazardClaimed, _) => format!(
                    "The hazard collects on {deal}. No seat keeps a prize that the environment already ate."
                ),
                (_, AnteSettlementOutcome::DrawRefunded, _) => format!(
                    "Escrow unlocked on {deal}: a clean draw returns every stake untouched."
                ),
                (_, AnteSettlementOutcome::BreachForfeited, Some(b)) => {
                    format!("Broken oath on {deal}! The escrow slams shut and pays {b} in full.")
                }
                (
                    AnteEnforcementMode::NpcEnforced,
                    AnteSettlementOutcome::WinnerClaimed,
                    Some(b),
                ) => {
                    let fee = e.broker_fee_bps.min(BPS_SCALE) / 100;
                    format!(
                        "Settled on {deal}: {b} collects the pot after the broker takes {fee} percent."
                    )
                }
                (_, AnteSettlementOutcome::WinnerClaimed, Some(b)) => {
                    format!("Settled on {deal}: {b} walks away with the entire wager.")
                }
                (_, _, None) => {
                    format!(
                        "Settled on {deal}: escrow closed cleanly with {} outcome.",
                        e.outcome.as_str()
                    )
                }
            };
            let (tag, style, intensity) = match e.outcome {
                AnteSettlementOutcome::BreachForfeited => ("[laugh]", "gleeful_karma_snap", 9_100),
                AnteSettlementOutcome::HazardClaimed => ("[sigh]", "dry_fatalistic_wry", 7_800),
                AnteSettlementOutcome::WinnerClaimed => ("[heh]", "wry_applause_warm", 7_600),
                AnteSettlementOutcome::DrawRefunded => ("[deadpan]", "flat_tidy_closure", 5_400),
            };
            (line, tag, style, intensity)
        }
        TableEventCueInput::GemCutCompleted(e) => {
            let gem = sanitize_label(&e.gem_name, "that stone");
            match e.intaglio_tier {
                GemIntaglioTier::EssexCrystalMasterwork => (
                    format!(
                        "Behold {gem}, an Essex Crystal Masterwork! Peak optics and flawless reverse relief!"
                    ),
                    "[gasp]",
                    "reverent_cosmic_awe",
                    9_600,
                ),
                GemIntaglioTier::ReverseCharacterIntaglio => (
                    format!(
                        "Flawless reverse intaglio in {gem}. Tilt the table and the silhouette watches right back."
                    ),
                    "[tone:wry]",
                    "admiring_hushed_wonder",
                    8_400,
                ),
                GemIntaglioTier::FrontSignetIntaglio => (
                    format!(
                        "Prismatic signet relief carved into {gem}. Crisp enough to stamp a treaty."
                    ),
                    "[heh]",
                    "brisk_artisan_approval",
                    7_000,
                ),
                GemIntaglioTier::None => {
                    let line = match e.grade {
                        GemAscendancyGrade::Raw => {
                            format!("{gem} is still raw rough. Give it a wheel before admiring it.")
                        }
                        GemAscendancyGrade::Cut => {
                            format!("Clean starter cut on {gem}. Honest angles, modest sparkle.")
                        }
                        GemAscendancyGrade::Faceted => {
                            format!("{gem} holds a tidy facet grid. Ready for better light.")
                        }
                        GemAscendancyGrade::Radiant => {
                            format!("Radiant shine on {gem}. One more push unlocks signet carving.")
                        }
                        GemAscendancyGrade::Prismatic | GemAscendancyGrade::Flawless => {
                            format!("Polished {} finish on {gem}.", e.grade.as_str())
                        }
                    };
                    (line, "[deadpan]", "calm_bench_commentary", 5_200)
                }
            }
        }
    }
}

/// Routes a [`TableEventCueInput`] deterministically into a pure-ASCII, spoiler-safe
/// [`DirectedAudioCue`].
///
/// Under [`DistributionProfile::Commercial`], every emitted cue fails closed to
/// `aha_narrator` bound to `FALLBACK_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
#[must_use]
pub fn route_table_event_cue(
    event: &TableEventCueInput,
    profile: DistributionProfile,
    preferred_speaker: Option<&str>,
    seed: u64,
) -> DirectedAudioCue {
    let (speaker_id, speaker_rerouted) = sanitize_speaker_for_profile(preferred_speaker, profile);
    let (line, omnivoice_tag, qwen_tts_style, stem_intensity_bps) =
        deterministic_line_and_style(event, seed);
    let is_narrator = speaker_id == AHA_NARRATOR_SPEAKER_ID;
    let non_commercial_only = !is_narrator && profile == DistributionProfile::NonCommercial;
    let voice_id = if non_commercial_only {
        format!("clone:{speaker_id}")
    } else {
        FALLBACK_VOICE_ID.to_owned()
    };
    let cue_id = if speaker_rerouted {
        format!("evt_{}.commercial_fallback", event.event_tag())
    } else {
        format!("evt_{}_{speaker_id}", event.event_tag())
    };
    let trigger_reason = match event {
        TableEventCueInput::RaccoonBetrayalDrop(_) => NarrationTriggerReason::PvpveBetrayal,
        TableEventCueInput::DecklistVisibilityReveal(e)
            if e.visibility == DecklistVisibilityMode::Closed =>
        {
            NarrationTriggerReason::TopdeckMiracleUnder8Pct
        }
        _ if !is_narrator => NarrationTriggerReason::PersonaOverlay,
        _ => NarrationTriggerReason::StandardNarrator,
    };

    DirectedAudioCue {
        cue_id,
        event_kind: event.voice_event_kind(),
        speaker_id,
        line,
        omnivoice_tag: omnivoice_tag.to_owned(),
        qwen_tts_style: qwen_tts_style.to_owned(),
        stem_intensity_bps: stem_intensity_bps.min(BPS_SCALE),
        priority: event.priority(),
        voice_id,
        fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
        non_commercial_only,
        fallback_applied: speaker_rerouted,
        trigger_reason,
    }
}

/// Builds a pure-ASCII offline prompt payload for a local-LLM character/narrator backend.
///
/// Zero network calls are performed.
#[must_use]
pub fn build_local_llm_cue_prompt(
    event: &TableEventCueInput,
    profile: DistributionProfile,
    preferred_speaker: Option<&str>,
) -> LocalLlmCuePrompt {
    let (speaker_id, _) = sanitize_speaker_for_profile(preferred_speaker, profile);
    let persona_style = if speaker_id == AHA_NARRATOR_SPEAKER_ID {
        "wry_cosmic_storyteller_deadpan".to_owned()
    } else {
        format!("in_character_{speaker_id}_concise")
    };
    let summary = summarize_event_ascii(event);
    LocalLlmCuePrompt {
        schema_version: LOCAL_LLM_CUE_SCHEMA_VERSION.to_owned(),
        event_tag: event.event_tag().to_owned(),
        speaker_id: speaker_id.clone(),
        persona_style,
        distribution_profile: profile,
        max_chars: 180,
        require_pure_ascii: true,
        spoiler_firewall_enabled: true,
        system_instruction: format!(
            "Respond strictly with JSON matching schema {LOCAL_LLM_CUE_SCHEMA_VERSION}. Use printable ASCII only, keep lines concise, include a bracketed OmniVoice tag, and obey the spoiler firewall."
        ),
        user_prompt: format!("Speaker={speaker_id}. Event={summary}"),
        fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
    }
}

/// Parses and validates a raw local-LLM JSON response strictly offline without fallback.
pub fn try_parse_local_llm_response(
    raw_json: &str,
) -> Result<LocalLlmCueResponse, VoiceDirectorError> {
    if raw_json.len() > crate::director::MAX_DIRECTOR_JSON_BYTES {
        return Err(VoiceDirectorError::JsonCodec(format!(
            "local LLM response JSON length {} exceeds max {}",
            raw_json.len(),
            crate::director::MAX_DIRECTOR_JSON_BYTES
        )));
    }
    let resp: LocalLlmCueResponse =
        serde_json::from_str(raw_json).map_err(|e| VoiceDirectorError::JsonCodec(e.to_string()))?;

    if resp.schema_version != LOCAL_LLM_CUE_SCHEMA_VERSION {
        return Err(VoiceDirectorError::InvalidCue {
            cue_id: "local_llm".to_owned(),
            reason: format!(
                "schema_version mismatch: expected `{LOCAL_LLM_CUE_SCHEMA_VERSION}`, got `{}`",
                resp.schema_version
            ),
        });
    }
    if !is_spoiler_safe_line(&resp.speaker_id) {
        return Err(VoiceDirectorError::InvalidCue {
            cue_id: "local_llm".to_owned(),
            reason: "speaker_id failed ASCII or spoiler firewall check".to_owned(),
        });
    }
    if resp.line.len() > MAX_LOCAL_LLM_LINE_LEN || !is_spoiler_safe_line(&resp.line) {
        return Err(VoiceDirectorError::InvalidCue {
            cue_id: "local_llm".to_owned(),
            reason: "line failed length, ASCII, or spoiler firewall check".to_owned(),
        });
    }
    if !is_spoiler_safe_line(&resp.omnivoice_tag)
        || !resp.omnivoice_tag.starts_with('[')
        || !resp.omnivoice_tag.ends_with(']')
    {
        return Err(VoiceDirectorError::InvalidCue {
            cue_id: "local_llm".to_owned(),
            reason: "omnivoice_tag must be bracketed printable ASCII without spoilers".to_owned(),
        });
    }
    if !is_spoiler_safe_line(&resp.qwen_tts_style) {
        return Err(VoiceDirectorError::InvalidCue {
            cue_id: "local_llm".to_owned(),
            reason: "qwen_tts_style failed ASCII or spoiler firewall check".to_owned(),
        });
    }
    Ok(resp)
}

/// Validates a local-LLM JSON response offline, failing closed to the deterministic
/// offline cue on any schema, ASCII, length, or spoiler-firewall violation.
#[must_use]
pub fn resolve_local_llm_cue_or_fallback(
    raw_json: &str,
    event: &TableEventCueInput,
    profile: DistributionProfile,
    preferred_speaker: Option<&str>,
    seed: u64,
) -> LocalLlmCueResolution {
    match try_parse_local_llm_response(raw_json) {
        Ok(resp) => {
            let (speaker_id, commercial_rerouted) =
                sanitize_speaker_for_profile(Some(&resp.speaker_id), profile);
            let is_narrator = speaker_id == AHA_NARRATOR_SPEAKER_ID;
            let non_commercial_only = !is_narrator && profile == DistributionProfile::NonCommercial;
            let voice_id = if non_commercial_only {
                format!("clone:{speaker_id}")
            } else {
                FALLBACK_VOICE_ID.to_owned()
            };
            let line = if commercial_rerouted {
                format!(
                    "As {} puts it: {}",
                    format_speaker_display_name(&resp.speaker_id),
                    resp.line.trim()
                )
            } else {
                resp.line.trim().to_owned()
            };
            let cue = DirectedAudioCue {
                cue_id: if commercial_rerouted {
                    format!("llm_{}.commercial_fallback", event.event_tag())
                } else {
                    format!("llm_{}_{speaker_id}", event.event_tag())
                },
                event_kind: event.voice_event_kind(),
                speaker_id,
                line,
                omnivoice_tag: if commercial_rerouted {
                    "[heh]".to_owned()
                } else {
                    resp.omnivoice_tag.trim().to_owned()
                },
                qwen_tts_style: if commercial_rerouted {
                    "wry_narrator_commercial".to_owned()
                } else {
                    resp.qwen_tts_style.trim().to_owned()
                },
                stem_intensity_bps: resp.stem_intensity_bps.min(BPS_SCALE),
                priority: event.priority(),
                voice_id,
                fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
                non_commercial_only,
                fallback_applied: commercial_rerouted,
                trigger_reason: if is_narrator {
                    NarrationTriggerReason::StandardNarrator
                } else {
                    NarrationTriggerReason::PersonaOverlay
                },
            };
            LocalLlmCueResolution {
                cue,
                used_offline_fallback: false,
                rejection_reason: None,
            }
        }
        Err(err) => {
            let mut fallback = route_table_event_cue(event, profile, preferred_speaker, seed);
            fallback.fallback_applied = true;
            LocalLlmCueResolution {
                cue: fallback,
                used_offline_fallback: true,
                rejection_reason: Some(err.to_string()),
            }
        }
    }
}
