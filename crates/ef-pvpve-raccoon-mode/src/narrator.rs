//! Aeon Aha Commercial-safe frame narrator callouts for PvPvE Trash-Raccoon raids.
//!
//! All callouts are pure ASCII, strictly spoiler-firewalled, and pinned to the
//! canonical Commercial fallback narrator UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).

use serde::{Deserialize, Serialize};

/// Canonical Commercial narrator fallback UUID for Aeon Aha frame commentary.
pub const AHA_COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Canonical speaker role tag for frame narrator callouts.
pub const FRAME_NARRATOR_SPEAKER: &str = "narrator";

/// Escalation stage tracked across the Trash-Raccoon PvPvE raid arc.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum EscalationStage {
    /// Opening co-op phase while the boss still holds an active shield barrier.
    CoopShielded,
    /// Standard co-op phase fighting the unshielded boss.
    #[default]
    CoopRaid,
    /// Warning window open after a seat attempts a heel-turn steal.
    HeelTurnWarning,
    /// Single Arch-Traitor holds the Raccoon Emblem against loyalists.
    ArchTraitorActive,
    /// Bounty escrow shifted after traitor elimination or boss intervention.
    BountyShifted,
    /// Table escalated to All-Against-All Free-For-All PvPvE.
    FfaEscalation,
    /// Terminal co-op or loyalist victory.
    CoopVictory,
    /// Terminal Arch-Traitor heist victory.
    TraitorVictory,
    /// Terminal Free-For-All victory.
    FfaVictory,
    /// Terminal wipe by the boss.
    BossWipe,
}

/// Structured pure-ASCII callout emitted by Aeon Aha during raid escalation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarratorCallout {
    /// Escalation stage triggering this callout.
    pub stage: EscalationStage,
    /// Canonical speaker tag (`"narrator"`).
    pub speaker: String,
    /// Commercial-safe narrator voice UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).
    pub narrator_uuid: String,
    /// Guarantees this cue uses the Commercial fallback voice profile.
    pub commercial_safe: bool,
    /// Pure-ASCII, spoiler-free narrator line.
    pub line: String,
}

/// Constructs a deterministic Aeon Aha Commercial narrator callout for `stage`.
#[must_use]
pub fn build_narrator_callout(
    stage: EscalationStage,
    subject_name: &str,
    bounty_fragments: u64,
) -> NarratorCallout {
    let clean_subject = sanitize_ascii_label(subject_name);
    let line = match stage {
        EscalationStage::CoopShielded => format!(
            "Aha applauds the teamwork! Crack {clean_subject}'s shield before anyone reaches for the knives."
        ),
        EscalationStage::CoopRaid => format!(
            "Shield down! {clean_subject} is wide open -- let's see how long this charming truce lasts."
        ),
        EscalationStage::HeelTurnWarning => format!(
            "Oh, marvelous! {clean_subject} just blinked at the Shared Vault. Loyalists, brace for drama!"
        ),
        EscalationStage::ArchTraitorActive => format!(
            "Curtain up on our Arch-Traitor, {clean_subject}! Bounty escrow sits at {bounty_fragments} Cosmic Fragments."
        ),
        EscalationStage::BountyShifted => format!(
            "Coin toss resolved! {bounty_fragments} Cosmic Fragments shift hands under {clean_subject}'s spotlight."
        ),
        EscalationStage::FfaEscalation => format!(
            "Encore! {clean_subject} flipped the whole table. Every raccoon for themselves now!"
        ),
        EscalationStage::CoopVictory => format!(
            "A tidy finale! {clean_subject} keeps the vault intact. Honestly, how delightfully wholesome."
        ),
        EscalationStage::TraitorVictory => format!(
            "Bravo, {clean_subject}! The heist lands cleanly and {bounty_fragments} fragments vanish into confetti."
        ),
        EscalationStage::FfaVictory => format!(
            "Only {clean_subject} remains standing amidst the trash cans. Aha calls that peak comedy!"
        ),
        EscalationStage::BossWipe => format!(
            "House always wins! {clean_subject} sweeps the table and locks every last fragment in the vault."
        ),
    };

    NarratorCallout {
        stage,
        speaker: FRAME_NARRATOR_SPEAKER.to_owned(),
        narrator_uuid: AHA_COMMERCIAL_NARRATOR_UUID.to_owned(),
        commercial_safe: true,
        line,
    }
}

const fn is_invisible_format_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    )
}

fn sanitize_ascii_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&ch| !ch.is_control() && !is_invisible_format_char(ch))
        .map(|ch| {
            if ch.is_ascii_graphic() || ch == ' ' {
                ch
            } else {
                '?'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Trailblazer".to_owned()
    } else {
        trimmed.to_owned()
    }
}
