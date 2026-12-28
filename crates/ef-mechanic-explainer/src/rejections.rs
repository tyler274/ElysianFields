//! Contextual "Why Can't I Play This?" rules rejection coach.

use crate::types::{RejectionCode, RejectionExplanation};

/// All supported rejection codes in canonical display order.
#[must_use]
pub const fn all_rejection_codes() -> [RejectionCode; 14] {
    [
        RejectionCode::SorcerySpeedOnly,
        RejectionCode::NotYourPriority,
        RejectionCode::InsufficientMana,
        RejectionCode::SummoningSickness,
        RejectionCode::LandDropUsed,
        RejectionCode::ColorIdentityViolation,
        RejectionCode::BannedInFormat,
        RejectionCode::DuplicateCopyViolation,
        RejectionCode::InvalidTargetHexproof,
        RejectionCode::WardCostUnpaid,
        RejectionCode::MenaceNeedsTwoBlockers,
        RejectionCode::CantBlockFlying,
        RejectionCode::Rule0AdminRequired,
        RejectionCode::Turn1BetrayalBlocked,
    ]
}

fn build(
    code: RejectionCode,
    title: &str,
    summary: &str,
    cr_citation: &str,
    actionable_next_step: &str,
    related_mechanic_ids: &[&str],
) -> RejectionExplanation {
    RejectionExplanation {
        code,
        title: title.to_owned(),
        summary: summary.to_owned(),
        cr_citation: cr_citation.to_owned(),
        actionable_next_step: actionable_next_step.to_owned(),
        related_mechanic_ids: related_mechanic_ids
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    }
}

/// Translates a [`RejectionCode`] into plain-English guidance, CR citation, and next step.
#[must_use]
pub fn explain_rejection_code(code: RejectionCode, context: Option<&str>) -> RejectionExplanation {
    let mut explanation = match code {
        RejectionCode::SorcerySpeedOnly => build(
            code,
            "Sorcery Speed Only",
            "This spell or ability can only be played during one of your main phases while the stack is empty.",
            "CR 307.1",
            "Wait until your own main phase and let any spells on the stack finish resolving, or use a card with Flash.",
            &["flash", "the_stack", "priority"],
        ),
        RejectionCode::NotYourPriority => build(
            code,
            "Not Your Priority",
            "Another player currently holds priority to act before you can cast spells or activate abilities.",
            "CR 117.1",
            "Wait for the active player to pass priority back to you, then respond while the action window is open.",
            &["priority", "the_stack"],
        ),
        RejectionCode::InsufficientMana => build(
            code,
            "Not Enough Mana",
            "You do not have enough mana of the required colors (or generic total) available to pay this cost.",
            "CR 601.2f",
            "Tap additional lands, crack a Treasure token, use a mana ability, or wait until a later turn with more mana.",
            &["mana_ability", "treasure", "commander_tax"],
        ),
        RejectionCode::SummoningSickness => build(
            code,
            "Summoning Sickness",
            "This creature entered under your control this turn, so it cannot attack or pay {T}/{Q} costs yet.",
            "CR 302.6",
            "Wait until your next turn begins, give it Haste, or tap it for an external cost like Crew or Convoke.",
            &["summoning_sickness", "haste", "crew", "convoke"],
        ),
        RejectionCode::LandDropUsed => build(
            code,
            "Land Drop Already Used",
            "You have already played your allowed land for this turn.",
            "CR 305.2",
            "Hold the land for your next turn, or play an effect that grants an extra land drop or puts a land straight onto the battlefield.",
            &["landfall"],
        ),
        RejectionCode::ColorIdentityViolation => build(
            code,
            "Outside Commander Color Identity",
            "This card includes a color or mana symbol that is not part of your commander's color identity.",
            "CR 903.4",
            "Swap it for a card matching your commander's colors, or switch to a commander (or Partner pair) that includes that color.",
            &["color_identity", "commander", "partner"],
        ),
        RejectionCode::BannedInFormat => build(
            code,
            "Banned in This Format",
            "This card is on the selected format's ban list and is not legal for standard pod play.",
            "CR 100.6",
            "Replace it with a legal alternative in the deckbuilder, or ask the pod host to enable a Rule-0 Override.",
            &["rule0_override", "commander"],
        ),
        RejectionCode::DuplicateCopyViolation => build(
            code,
            "Duplicate Copy in Singleton Deck",
            "Commander decks only allow one copy of each non-basic-land card by English name.",
            "CR 903.5b",
            "Remove the extra copy and substitute a different card with a similar role (unless the card explicitly breaks singleton).",
            &["singleton", "commander"],
        ),
        RejectionCode::InvalidTargetHexproof => build(
            code,
            "Blocked by Hexproof",
            "That permanent has Hexproof (or Shroud), so your targeted spell or ability cannot legally choose it.",
            "CR 702.11b",
            "Pick another legal target, or use a non-targeting effect such as a board wipe, Overload spell, or sacrifice edict.",
            &["hexproof", "shroud", "board_wipe", "sacrifice"],
        ),
        RejectionCode::WardCostUnpaid => build(
            code,
            "Ward Cost Unpaid",
            "Targeting this opponent's permanent triggered its Ward ability, and the spell will be countered unless you pay the Ward cost.",
            "CR 702.21a",
            "Reserve extra mana to pay the Ward cost, cast a spell that can't be countered, or switch to non-targeting removal.",
            &["ward", "counterspell", "board_wipe"],
        ),
        RejectionCode::MenaceNeedsTwoBlockers => build(
            code,
            "Menace Needs Two Blockers",
            "A creature with Menace cannot be blocked by a single defender alone.",
            "CR 702.111b",
            "Assign at least two legal blockers to this attacker, or leave it unblocked if you only have one available.",
            &["menace", "flying"],
        ),
        RejectionCode::CantBlockFlying => build(
            code,
            "Cannot Block Flying",
            "This defender has neither Flying nor Reach, so it cannot legally block an airborne attacker.",
            "CR 702.9b",
            "Assign a blocker with Flying or Reach instead, or use instant-speed removal before combat damage.",
            &["flying", "reach"],
        ),
        RejectionCode::Rule0AdminRequired => build(
            code,
            "Rule-0 Admin Approval Required",
            "Changing custom format exceptions, bans, or pod overrides requires the lobby host/admin role.",
            "EF-HSR \u{00A7}3.1",
            "Ask the pod host to toggle the Rule-0 Override in the lobby settings so every player agrees on the exception.",
            &["rule0_override"],
        ),
        RejectionCode::Turn1BetrayalBlocked => build(
            code,
            "Turn-1 Betrayal Blocked",
            "Trash-Panda Betrayal cannot be declared on Turn 1 to prevent uncounterable first-turn squad wipeouts.",
            "EF-HSR \u{00A7}2.1",
            "Play cooperatively through Turn 1; the Betrayal option unlocks cleanly starting on Turn 2.",
            &["trash_panda_betrayal", "bounty_pool", "loyalist_rally"],
        ),
    };

    if let Some(detail) = context.map(str::trim).filter(|s| !s.is_empty()) {
        explanation.summary = format!("{} ({detail})", explanation.summary);
    }

    explanation
}
