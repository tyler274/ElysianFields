//! Coaching tip generator bridging HSR Story campaign encounters into
//! Commander mastery: smart auto-pass timing, stack-interrupt holds, Lapidary
//! gem/intaglio upgrade targets, Ante starter-deck safety, and Rule-0 decklist
//! privacy.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and 100% pure ASCII using `\u{...}`
//! escapes for confusable spoiler normalization.

use ef_playable_shell::fnv1a_64_digest;
use serde::{Deserialize, Serialize};

/// First campaign book index where gated v4.x entity aliases are permitted.
/// Books 1..4B map to `0..=4`; Book 5A post-reveal maps to `>= 5`.
pub const STORY_BOOK_5A_INDEX: u8 = 5;

/// Maximum recognized story book index in the coach clamp range.
pub const MAX_STORY_BOOK_INDEX: u8 = 8;

/// Maximum hint priority score in basis points (`10_000` = `100.00%`).
pub const MAX_HINT_PRIORITY_BPS: u16 = 10_000;

/// Replacement marker emitted when a spoiler-gated alias is scrubbed.
pub const TACTICS_SPOILER_MARKER: &str = "[REDACTED_SPOILER]";

/// Safely clamps an arbitrary book index into `0..=MAX_STORY_BOOK_INDEX`.
#[must_use]
pub const fn clamp_story_book_index(raw: u8) -> u8 {
    if raw > MAX_STORY_BOOK_INDEX {
        MAX_STORY_BOOK_INDEX
    } else {
        raw
    }
}

/// Returns `true` when `book_index` falls strictly before Book 5A (`< 5`).
#[must_use]
pub const fn is_story_book_spoiler_gated(book_index: u8) -> bool {
    book_index < STORY_BOOK_5A_INDEX
}

/// Coaching pillar targeted by a [`CommanderTacticsTip`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderTacticDomain {
    AutoPassTiming,
    StackInterruptHold,
    LapidaryGemAndIntaglio,
    AnteStarterDeckSafety,
    Rule0DecklistPrivacy,
}

impl CommanderTacticDomain {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(raw: u8) -> Self {
        match raw % 5 {
            0 => Self::AutoPassTiming,
            1 => Self::StackInterruptHold,
            2 => Self::LapidaryGemAndIntaglio,
            3 => Self::AnteStarterDeckSafety,
            _ => Self::Rule0DecklistPrivacy,
        }
    }

    /// Baseline priority weight in basis points before encounter-specific boosts.
    #[must_use]
    pub const fn base_priority_bps(self) -> u16 {
        match self {
            Self::AutoPassTiming => 4_000,
            Self::StackInterruptHold => 5_500,
            Self::LapidaryGemAndIntaglio => 4_500,
            Self::AnteStarterDeckSafety => 6_000,
            Self::Rule0DecklistPrivacy => 4_200,
        }
    }

    /// Pure-ASCII title label for UI pills.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AutoPassTiming => "Auto-Pass Timing",
            Self::StackInterruptHold => "Stack-Interrupt Hold",
            Self::LapidaryGemAndIntaglio => "Lapidary Gem Upgrade",
            Self::AnteStarterDeckSafety => "Ante Starter Safety",
            Self::Rule0DecklistPrivacy => "Rule-0 Decklist Privacy",
        }
    }
}

/// Computes a bounded hint priority score in `0..=MAX_HINT_PRIORITY_BPS`.
#[must_use]
pub const fn compute_hint_priority_bps(
    domain: CommanderTacticDomain,
    urgency_bps: u16,
    bonus_bps: u16,
) -> u16 {
    let sum = domain
        .base_priority_bps()
        .saturating_add(urgency_bps)
        .saturating_add(bonus_bps);
    if sum > MAX_HINT_PRIORITY_BPS {
        MAX_HINT_PRIORITY_BPS
    } else {
        sum
    }
}

/// Compact bitflags describing encounter state flags for [`StoryEncounterContext`].
pub const ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET: u8 = 1 << 0;
pub const ENCOUNTER_FLAG_ANTE_ENABLED: u8 = 1 << 1;
pub const ENCOUNTER_FLAG_DECKLIST_PRIVACY_OPEN: u8 = 1 << 2;
pub const ENCOUNTER_FLAG_USING_STARTER_DECK: u8 = 1 << 3;

/// Snapshot of an HSR Story campaign encounter fed into the tactics coach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryEncounterContext {
    pub book_index: u8,
    pub encounter_id: String,
    pub turn_number: u32,
    pub opponent_mana_open: u32,
    pub stack_depth: u32,
    /// Bitmask of `ENCOUNTER_FLAG_*` constants.
    pub flags: u8,
    pub narrative_note: String,
}

impl StoryEncounterContext {
    /// True when the encounter rewards crafting a gem for an empty socket.
    #[must_use]
    pub const fn has_unslotted_gem_socket(&self) -> bool {
        (self.flags & ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET) != 0
    }

    /// True when optional Ante wagering is enabled.
    #[must_use]
    pub const fn is_ante_enabled(&self) -> bool {
        (self.flags & ENCOUNTER_FLAG_ANTE_ENABLED) != 0
    }

    /// True when full open decklists are visible.
    #[must_use]
    pub const fn is_decklist_privacy_open(&self) -> bool {
        (self.flags & ENCOUNTER_FLAG_DECKLIST_PRIVACY_OPEN) != 0
    }

    /// True when the player is piloting a Starter Vault deck.
    #[must_use]
    pub const fn is_using_starter_deck(&self) -> bool {
        (self.flags & ENCOUNTER_FLAG_USING_STARTER_DECK) != 0
    }
}

/// Single prioritized, pure-ASCII coaching tip emitted for an encounter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTacticsTip {
    pub domain: CommanderTacticDomain,
    pub priority_bps: u16,
    pub title: String,
    pub action_summary: String,
    pub commander_transfer: String,
}

/// Complete deterministic report emitted by [`generate_commander_tactics_report`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTacticsReport {
    pub encounter_id: String,
    pub clamped_book_index: u8,
    pub spoiler_redacted: bool,
    pub safe_narrative_note: String,
    pub tips: Vec<CommanderTacticsTip>,
    pub digest_fnv1a64: u64,
}

/// Generates a prioritized, spoiler-safe, pure-ASCII coaching report bridging
/// an HSR Story campaign encounter into Commander mastery.
#[must_use]
pub fn generate_commander_tactics_report(ctx: &StoryEncounterContext) -> CommanderTacticsReport {
    let clamped_book = clamp_story_book_index(ctx.book_index);
    let (safe_narrative_note, spoiler_redacted) =
        sanitize_story_note(&ctx.narrative_note, clamped_book);

    let mut tips = Vec::with_capacity(5);

    // 1. Auto-pass timing.
    let ap_urgency = if ctx.opponent_mana_open == 0 {
        2_000
    } else {
        500
    };
    tips.push(CommanderTacticsTip {
        domain: CommanderTacticDomain::AutoPassTiming,
        priority_bps: compute_hint_priority_bps(
            CommanderTacticDomain::AutoPassTiming,
            ap_urgency,
            0,
        ),
        title: "Keep auto-pass armed on empty steps".to_string(),
        action_summary: "Fast-forward upkeep and end-combat steps when no legal response exists."
            .to_string(),
        commander_transfer:
            "In 4-player pods, smart auto-pass keeps turn pacing crisp while preserving phase stops."
                .to_string(),
    });

    // 2. Stack-interrupt hold priority.
    let stack_urgency = if ctx.stack_depth > 0 { 3_500 } else { 0 };
    let mana_bonus = if ctx.opponent_mana_open >= 2 {
        1_000
    } else {
        0
    };
    tips.push(CommanderTacticsTip {
        domain: CommanderTacticDomain::StackInterruptHold,
        priority_bps: compute_hint_priority_bps(
            CommanderTacticDomain::StackInterruptHold,
            stack_urgency,
            mana_bonus,
        ),
        title: "Hold priority around active stack spells".to_string(),
        action_summary: format!(
            "Stack depth is {} with {} opponent mana open; verify instant-speed windows.",
            ctx.stack_depth, ctx.opponent_mana_open
        ),
        commander_transfer:
            "Reserve interaction pips (UU, BW, or 1R) before tapping down on your main phase."
                .to_string(),
    });

    // 3. Lapidary gem & intaglio upgrade targets.
    let gem_urgency = if ctx.has_unslotted_gem_socket() {
        3_200
    } else {
        400
    };
    tips.push(CommanderTacticsTip {
        domain: CommanderTacticDomain::LapidaryGemAndIntaglio,
        priority_bps: compute_hint_priority_bps(
            CommanderTacticDomain::LapidaryGemAndIntaglio,
            gem_urgency,
            0,
        ),
        title: "Prioritize Flawless cuts and Intaglio carves".to_string(),
        action_summary: if ctx.has_unslotted_gem_socket() {
            "This encounter rewards crafting a faceted gem for an empty card socket.".to_string()
        } else {
            "Upgrade existing sockets toward Reverse Pavilion or Essex Crystal tiers.".to_string()
        },
        commander_transfer:
            "CompetitiveStrict forces 0 bps power delta; learned gem designs remain permanent."
                .to_string(),
    });

    // 4. Ante & starter-deck safety.
    let ante_urgency = if ctx.is_ante_enabled() { 3_500 } else { 0 };
    let starter_bonus = if ctx.is_using_starter_deck() {
        1_000
    } else {
        0
    };
    tips.push(CommanderTacticsTip {
        domain: CommanderTacticDomain::AnteStarterDeckSafety,
        priority_bps: compute_hint_priority_bps(
            CommanderTacticDomain::AnteStarterDeckSafety,
            ante_urgency,
            starter_bonus,
        ),
        title: "Starter decks and learned designs are unloseable".to_string(),
        action_summary: if ctx.is_ante_enabled() {
            "Ante is active: confirm unanimous consent before locking optional non-starter stakes."
                .to_string()
        } else {
            "Non-Ante encounter: zero wager risk to raid satchel or banked materials.".to_string()
        },
        commander_transfer:
            "Failed extractions forfeit pending satchel loot only; Starter Vault decks stay safe."
                .to_string(),
    });

    // 5. Rule-0 decklist privacy.
    let priv_urgency = if ctx.is_decklist_privacy_open() {
        2_000
    } else {
        800
    };
    tips.push(CommanderTacticsTip {
        domain: CommanderTacticDomain::Rule0DecklistPrivacy,
        priority_bps: compute_hint_priority_bps(
            CommanderTacticDomain::Rule0DecklistPrivacy,
            priv_urgency,
            0,
        ),
        title: "Match table privacy and banlist hash".to_string(),
        action_summary: if ctx.is_decklist_privacy_open() {
            "Open decklists enabled: verify you want full 99-card visibility before queueing."
                .to_string()
        } else {
            "Redacted mode keeps your 99-card list hidden under HostValidationOnly or RevealCommandersOnly."
                .to_string()
        },
        commander_transfer:
            "Rule-0 pods require exact custom banlist hash parity before seating 4 players."
                .to_string(),
    });

    // Deterministic descending priority order, tie-breaking by domain enum order.
    tips.sort_by(|a, b| {
        b.priority_bps
            .cmp(&a.priority_bps)
            .then_with(|| a.domain.cmp(&b.domain))
    });

    let mut report = CommanderTacticsReport {
        encounter_id: sanitize_plain_ascii(&ctx.encounter_id),
        clamped_book_index: clamped_book,
        spoiler_redacted,
        safe_narrative_note,
        tips,
        digest_fnv1a64: 0,
    };
    report.digest_fnv1a64 = serde_json::to_vec(&report)
        .map(|bytes| fnv1a_64_digest(&bytes))
        .unwrap_or(0);
    report
}

fn sanitize_plain_ascii(input: &str) -> String {
    input
        .chars()
        .map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                ch
            } else {
                ' '
            }
        })
        .collect()
}

fn sanitize_story_note(input: &str, clamped_book: u8) -> (String, bool) {
    if is_story_book_spoiler_gated(clamped_book) && note_has_gated_alias(input) {
        return (TACTICS_SPOILER_MARKER.to_string(), true);
    }
    (sanitize_plain_ascii(input), false)
}

fn fold_confusable(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x00AD
            | 0x0300..=0x036F
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    ) {
        return None;
    }
    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    if base.is_ascii() {
        let lower = base.to_ascii_lowercase();
        return match lower {
            'a'..='z' => Some(lower),
            '!' | '|' => Some('i'),
            '$' => Some('s'),
            '@' => Some('a'),
            '1' => Some('i'),
            '0' => Some('o'),
            '3' => Some('e'),
            '4' => Some('a'),
            '5' => Some('s'),
            '7' => Some('t'),
            _ => None,
        };
    }
    match base {
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{00ED}'
        | '\u{00EC}' | '\u{00EE}' | '\u{00EF}' => Some('i'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0144}' | '\u{00F1}' => Some('n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{013A}' | '\u{0142}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{00FA}' | '\u{00F9}'
        | '\u{00FB}' | '\u{00FC}' => Some('u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' => Some('x'),
        _ => None,
    }
}

fn note_has_gated_alias(input: &str) -> bool {
    let needle = concat!("ni", "hilux");
    let has_bidi_rtl = input
        .chars()
        .any(|ch| matches!(ch, '\u{202E}' | '\u{202B}' | '\u{2067}'));
    let mut key = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(c) = fold_confusable(ch) {
            key.push(c);
        }
    }
    if key.contains(needle) {
        return true;
    }
    let mut collapsed = String::with_capacity(key.len());
    let mut prev: Option<char> = None;
    for ch in key.chars() {
        if prev != Some(ch) {
            collapsed.push(ch);
            prev = Some(ch);
        }
    }
    if collapsed.contains(needle) {
        return true;
    }
    if has_bidi_rtl {
        let rev_key: String = key.chars().rev().collect();
        let rev_collapsed: String = collapsed.chars().rev().collect();
        return rev_key.contains(needle) || rev_collapsed.contains(needle);
    }
    false
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): book index clamping keeps values strictly within
    /// `0..=MAX_STORY_BOOK_INDEX` and matches the strict `< 5` Book 5A gate.
    #[kani::proof]
    fn kani_book_index_safety_and_gate() {
        let raw: u8 = kani::any();
        let clamped = clamp_story_book_index(raw);
        assert!(clamped <= MAX_STORY_BOOK_INDEX);
        assert_eq!(
            is_story_book_spoiler_gated(clamped),
            clamped < STORY_BOOK_5A_INDEX
        );
    }

    /// Harness 2 (zero-escape): hint priority scoring is always bounded to
    /// `0..=MAX_HINT_PRIORITY_BPS` (`10_000`) for arbitrary inputs.
    #[kani::proof]
    fn kani_hint_priority_bps_always_bounded() {
        let domain = CommanderTacticDomain::from_u8_mod(kani::any());
        let urgency: u16 = kani::any();
        let bonus: u16 = kani::any();
        let score = compute_hint_priority_bps(domain, urgency, bonus);
        assert!(score <= MAX_HINT_PRIORITY_BPS);
    }
}
