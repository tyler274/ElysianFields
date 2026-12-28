//! Automatic synergy and rules-interaction tips for card hover stacks.

use std::collections::BTreeSet;

use crate::types::{InteractionKind, InteractionTip};

#[allow(clippy::too_many_arguments)]
fn tip(
    id: &str,
    title: &str,
    kind: InteractionKind,
    required_mechanics: &[&str],
    oracle_triggers: &[&str],
    cr_citation: &str,
    summary: &str,
    example: &str,
) -> InteractionTip {
    InteractionTip {
        id: id.to_owned(),
        title: title.to_owned(),
        kind,
        required_mechanics: required_mechanics.iter().map(|s| (*s).to_owned()).collect(),
        oracle_triggers: oracle_triggers.iter().map(|s| (*s).to_owned()).collect(),
        cr_citation: cr_citation.to_owned(),
        summary: summary.to_owned(),
        example: example.to_owned(),
    }
}

/// Returns the built-in library of famous MTG and HSR mechanic interaction tips.
#[must_use]
pub fn all_interaction_tips() -> Vec<InteractionTip> {
    vec![
        tip(
            "deathtouch_trample",
            "Deathtouch + Trample",
            InteractionKind::Synergy,
            &["deathtouch", "trample"],
            &[],
            "CR 702.19b + CR 702.2c",
            "Because 1 damage from a deathtouch creature is considered lethal, you only need to assign 1 damage to each blocker and can trample the entire rest over to the player!",
            "A 6/6 with Deathtouch and Trample blocked by a 4/10 assigns 1 damage to the blocker and slams 5 damage through to the defending player.",
        ),
        tip(
            "first_strike_deathtouch",
            "First Strike + Deathtouch",
            InteractionKind::Synergy,
            &["first_strike", "deathtouch"],
            &[],
            "CR 702.7b + CR 702.2b",
            "Your creature deals 1 lethal damage in the first-strike step, destroying normal blockers before they ever get to deal damage back.",
            "A 1/1 with First Strike and Deathtouch beats an 8/8 attacker without taking a single scratch.",
        ),
        tip(
            "double_strike_lifelink",
            "Double Strike + Lifelink",
            InteractionKind::Synergy,
            &["double_strike", "lifelink"],
            &[],
            "CR 702.4b + CR 702.15b",
            "Lifelink triggers in both combat damage steps, doubling your life swing alongside your damage output.",
            "An unblocked 4/4 with Double Strike and Lifelink deals 8 damage and gains you 8 life (4 first strike + 4 regular).",
        ),
        tip(
            "double_strike_trample",
            "Double Strike + Trample",
            InteractionKind::Synergy,
            &["double_strike", "trample"],
            &[],
            "CR 702.4b + CR 702.19b",
            "If first-strike damage kills the blocker, all of the regular combat damage tramples straight onto the defending player.",
            "A 5/5 with Double Strike and Trample blocked by a 3/3 deals 2 trample in first strike and all 5 in regular damage (7 total).",
        ),
        tip(
            "indestructible_vs_minus_x_sacrifice_exile",
            "Indestructible vs -X/-X, Sacrifice & Exile",
            InteractionKind::Counterplay,
            &["indestructible"],
            &[
                "-x/-x",
                "-1/-1",
                "sacrifice",
                "exile",
                "0 toughness",
                "get -",
            ],
            "CR 702.12b + CR 704.5f + CR 701.17a",
            "Indestructible only stops damage and effects that say \"destroy.\" Zero toughness from -X/-X, sacrifice edicts, and exile all remove it cleanly.",
            "Toxic Deluge (-5/-5), Diabolic Edict (sacrifice), and Swords to Plowshares (exile) all remove an indestructible 4/4.",
        ),
        tip(
            "hexproof_vs_shroud",
            "Hexproof vs Shroud",
            InteractionKind::RulesEdgeCase,
            &["hexproof", "shroud"],
            &[],
            "CR 702.11 + CR 702.18",
            "Hexproof protects only from opponents (so you can still buff or equip it); Shroud blocks everyone including you. Neither stops non-targeting board wipes!",
            "You can cast Giant Growth on your Hexproof bear, but not on a Shroud bear\u{2014}and Wrath of God destroys both.",
        ),
        tip(
            "menace_flying",
            "Menace + Flying",
            InteractionKind::Synergy,
            &["menace", "flying"],
            &[],
            "CR 702.111 + CR 702.9",
            "Both evasion checks must be satisfied together: the defending player needs at least two blockers that each have Flying or Reach.",
            "A single Dragon with Flying cannot block a Demon with Menace and Flying alone.",
        ),
        tip(
            "commander_tax_replacement",
            "Commander Tax + Command Zone Replacement",
            InteractionKind::RulesEdgeCase,
            &["commander_tax", "command_zone_replacement"],
            &[],
            "CR 903.8 + CR 903.9a",
            "When your commander dies or is exiled, it hits that zone first (so death triggers fire!) before SBAs let you move it back. Tax only counts casts *from* the command zone.",
            "Reanimating your commander from the graveyard skips the +2 commander tax entirely.",
        ),
        tip(
            "cascade_counterspell",
            "Cascade + Counterspell",
            InteractionKind::RulesEdgeCase,
            &["cascade", "counterspell"],
            &[],
            "CR 702.85a",
            "Cascade triggers on cast, not resolution\u{2014}countering the original Cascade spell does NOT stop the free cascaded spell!",
            "Even if an opponent counters Bloodbraid Elf, its Cascade trigger still resolves and casts a free spell.",
        ),
        tip(
            "storm_counterspell",
            "Storm + Counterspell",
            InteractionKind::RulesEdgeCase,
            &["storm", "counterspell"],
            &[],
            "CR 702.40a",
            "Storm copies are created by a cast trigger on the stack. Countering the original Storm spell stops only 1 copy, leaving the rest to resolve!",
            "Countering Tendrils of Agony at storm count 6 still lets 5 copies drain the table for 10 life.",
        ),
        tip(
            "lifelink_infect",
            "Lifelink + Infect",
            InteractionKind::Synergy,
            &["lifelink", "infect"],
            &[],
            "CR 702.15b + CR 702.90b",
            "Damage dealt as -1/-1 counters or poison counters still counts as damage dealt\u{2014}so you gain the full amount of life!",
            "A 3/3 with Infect and Lifelink gives the opponent 3 poison counters and heals you for 3.",
        ),
        tip(
            "vigilance_goad",
            "Vigilance + Goad",
            InteractionKind::RulesEdgeCase,
            &["vigilance", "goad"],
            &[],
            "CR 702.20b + CR 701.15b",
            "A goaded creature with Vigilance must still attack another player if able, but it stays untapped to defend its controller afterward.",
            "Goading an opponent's Serra Angel forces damage at a rival while keeping it upright on defense.",
        ),
        tip(
            "path_resonance_divergent_equation",
            "Path Resonance + Divergent Equation",
            InteractionKind::Synergy,
            &["path_resonance", "divergent_equation"],
            &[],
            "EF-HSR \u{00A7}1.1 + \u{00A7}1.2",
            "Dual-Path Equations bridge two Path counts at once, unlocking Resonance breakpoints faster in hybrid decks.",
            "Drafting a Preservation/Nihility Equation accelerates both defensive shields and debuff procs simultaneously.",
        ),
        tip(
            "betrayal_bounty_pool",
            "Trash-Panda Betrayal + Bounty Pool",
            InteractionKind::Counterplay,
            &["trash_panda_betrayal", "bounty_pool"],
            &[],
            "EF-HSR \u{00A7}2.1 + \u{00A7}2.2",
            "Declaring Betrayal escalates the Bounty Pool right away while activating Loyalist Rally for the remaining teammates.",
            "A Turn-2 traitor risks facing a buffed squad fighting over the enlarged Bounty Pool.",
        ),
        tip(
            "read_ahead_saga",
            "Read Ahead + Saga Chapter Timing",
            InteractionKind::RulesEdgeCase,
            &["read_ahead", "saga"],
            &[],
            "CR 702.155 + CR 715.3b",
            "Read Ahead lets you enter directly on a later chapter, skipping earlier triggers so you get immediate payoff on the chosen step.",
            "Entering a 3-chapter Saga on chapter III triggers only III right away, then sacrifices the Saga once it leaves the stack.",
        ),
        tip(
            "battle_siege_transform",
            "Battle - Siege + Transform",
            InteractionKind::Synergy,
            &["battle_siege", "double_faced_card"],
            &[],
            "CR 310.12b",
            "Defeating a Siege removes its last defense counter, exiling it and letting you cast the back face without paying its mana cost.",
            "Attacking your own Siege for 4 flips it immediately into a threat without paying mana for the back half.",
        ),
    ]
}

/// Returns all interaction tips matching the active mechanic IDs and oracle text.
#[must_use]
pub fn match_interaction_tips(
    matched_ids: &BTreeSet<String>,
    oracle_text: &str,
) -> Vec<InteractionTip> {
    let lower_oracle = oracle_text.to_ascii_lowercase();
    let mut results = Vec::new();

    for tip in all_interaction_tips() {
        let all_required = tip
            .required_mechanics
            .iter()
            .all(|req| matched_ids.contains(req));
        if !all_required {
            continue;
        }

        // Single-mechanic tips with oracle_triggers fire when either an oracle phrase matches
        // OR one of their complementary mechanic IDs is also present.
        if !tip.oracle_triggers.is_empty() {
            let oracle_hit = tip
                .oracle_triggers
                .iter()
                .any(|trigger| lower_oracle.contains(trigger));
            let companion_hit = tip.id == "indestructible_vs_minus_x_sacrifice_exile"
                && (matched_ids.contains("sacrifice")
                    || matched_ids.contains("exile")
                    || matched_ids.contains("infect"));
            if !oracle_hit && !companion_hit {
                continue;
            }
        }

        results.push(tip);
    }

    results
}
