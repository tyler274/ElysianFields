//! Decklist-privacy-aware hypergeometric threat/draw estimator, Ante/political
//! deal acceptance heuristic respecting starter-deck protection, and local-LLM
//! HSR character persona prompt envelope gated by the chapter Spoiler Firewall.
//!
//! Pure-integer, zero-Bevy, offline-only, `wasm32`-clean, and deterministic.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, FNV1A_PRIME_64, fnv1a_64};
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const BOT_PRIVACY_KANI_HARNESS_COUNT: usize = 2;

/// Maximum basis-point score (`10_000` == 100.00%).
pub const MAX_BPS: u32 = 10_000;

/// Campaign book index from which late-arc aliases unlock (Book 5A == `SPOILER_BOOK_5A_INDEX`).
/// Books 1, 2, 3, 4A, 4B (`0..=4`) strictly block gated aliases.
pub const SPOILER_UNLOCK_BOOK_INDEX: u8 = SPOILER_BOOK_5A_INDEX;

/// Redaction placeholder inserted by the Spoiler Firewall SSOT before Book 5A.
pub const SPOILER_REDACTED_TOKEN: &str = SPOILER_SCRUB_MARKER;

/// Maximum character length allowed for sanitized persona prompt fields.
pub const MAX_PERSONA_PROMPT_CHARS: usize = 512;

// ---------------------------------------------------------------------------
// 1. Decklist-privacy-aware hypergeometric threat & draw estimator
// ---------------------------------------------------------------------------

/// Public-zone plus optional private inputs for privacy-safe bot estimation.
///
/// When `decklists_visible == false`, `private_decklist_threat_bps` and
/// `hidden_hand_threat_bps` are mathematically unreachable (never read).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyEstimatorInput {
    /// Whether full opponent decklists are legally open (`true`) or hidden (`false`).
    pub decklists_visible: bool,
    /// Public battlefield presence score (arbitrary non-negative integer).
    pub public_board_score: u32,
    /// Publicly visible cards in graveyard.
    pub public_graveyard_count: u32,
    /// Publicly visible untapped mana sources.
    pub public_open_mana: u32,
    /// Number of times opponent's commander has been cast publicly.
    pub commander_casts: u32,
    /// Remaining cards in opponent's library (public count only).
    pub public_library_size: u16,
    /// Known public out/target cards remaining when `decklists_visible == true`,
    /// or inferred-only conservative count derived strictly from public history.
    pub known_public_targets: u16,
    /// Cards expected to be drawn on the opponent's next turn window.
    pub expected_draws: u8,
    /// Optional private decklist threat hint (ignored when `decklists_visible == false`).
    pub private_decklist_threat_bps: u32,
    /// Optional hidden hand threat hint (ignored when `decklists_visible == false`).
    pub hidden_hand_threat_bps: u32,
}

/// Output of the privacy-aware bot threat and draw-odds estimator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyThreatEstimate {
    /// Aggregate threat score strictly in `0..=10_000` BPS.
    pub threat_bps: u32,
    /// Hypergeometric probability `P(draw >= 1 target)` in `0..=10_000` BPS.
    pub draw_hit_prob_bps: u32,
    /// Whether private/hidden-zone terms were allowed into this estimate.
    pub used_open_decklist_info: bool,
    /// Deterministic 64-bit FNV-1a digest of this estimate.
    pub digest_u64: u64,
}

/// Pure-integer hypergeometric probability `P(X >= 1)` in basis points (`0..=10_000`)
/// for drawing `draws` cards without replacement from `population` containing `successes`.
///
/// Uses `u128` fixed-point survival probability `prod_{i=0}^{k-1} (N - K - i) / (N - i)`
/// so computation is overflow-free, float-free, and strictly bounded in `0..=10_000`.
#[must_use]
pub const fn hypergeom_at_least_one_bps(population: u16, successes: u16, draws: u8) -> u32 {
    if population == 0 || successes == 0 || draws == 0 {
        return 0;
    }
    if successes >= population {
        return MAX_BPS;
    }
    let n = population as u128;
    let k = successes as u128;
    let d = draws as u128;
    if d > n - k {
        return MAX_BPS;
    }
    // Scale survival probability in 1e9 fixed-point precision to minimize rounding drift.
    let scale: u128 = 1_000_000_000;
    let mut miss_scaled: u128 = scale;
    let mut i: u128 = 0;
    while i < d {
        let num = n - k - i;
        let den = n - i;
        if den == 0 {
            break;
        }
        miss_scaled = (miss_scaled * num) / den;
        i += 1;
    }
    let hit_scaled = scale.saturating_sub(miss_scaled);
    let bps = (hit_scaled * (MAX_BPS as u128)) / scale;
    if bps > MAX_BPS as u128 {
        MAX_BPS
    } else {
        bps as u32
    }
}

/// Computes a privacy-safe threat estimate strictly forbidding hidden-zone leakage
/// whenever `input.decklists_visible == false`.
#[must_use]
pub const fn estimate_public_only_threat_bps(
    input: PrivacyEstimatorInput,
) -> PrivacyThreatEstimate {
    let board_term = if input.public_board_score > 60 {
        4_200
    } else {
        input.public_board_score * 70
    };
    let gy_term = if input.public_graveyard_count > 20 {
        1_000
    } else {
        input.public_graveyard_count * 50
    };
    let mana_term = if input.public_open_mana > 12 {
        1_800
    } else {
        input.public_open_mana * 150
    };
    let cmd_term = if input.commander_casts > 4 {
        1_000
    } else {
        input.commander_casts * 250
    };

    // Only public target counts enter when decklists are hidden; zero hidden peeking.
    let draw_hit_prob_bps = hypergeom_at_least_one_bps(
        input.public_library_size,
        input.known_public_targets,
        input.expected_draws,
    );
    let draw_term = draw_hit_prob_bps / 5; // Up to 2_000 BPS from draw outs.

    let mut total = board_term + gy_term + mana_term + cmd_term + draw_term;
    if input.decklists_visible {
        let priv_capped = if input.private_decklist_threat_bps > 1_500 {
            1_500
        } else {
            input.private_decklist_threat_bps
        };
        let hand_capped = if input.hidden_hand_threat_bps > 1_000 {
            1_000
        } else {
            input.hidden_hand_threat_bps
        };
        total = total
            .saturating_add(priv_capped)
            .saturating_add(hand_capped);
    }
    let threat_bps = if total > MAX_BPS { MAX_BPS } else { total };

    // Const-compatible mixing fingerprint reusing canonical FNV-1a constants from `ef-core`.
    let mut h: u64 = FNV1A_OFFSET_BASIS_64;
    h ^= threat_bps as u64;
    h = h.wrapping_mul(FNV1A_PRIME_64);
    h ^= draw_hit_prob_bps as u64;
    h = h.wrapping_mul(FNV1A_PRIME_64);
    h ^= input.decklists_visible as u64;
    h = h.wrapping_mul(FNV1A_PRIME_64);

    PrivacyThreatEstimate {
        threat_bps,
        draw_hit_prob_bps,
        used_open_decklist_info: input.decklists_visible,
        digest_u64: h,
    }
}

// ---------------------------------------------------------------------------
// 2. Ante / political deal acceptance heuristic (starter-deck protection)
// ---------------------------------------------------------------------------

/// Asset risk classification declared by an incoming political or Ante deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealRiskScope {
    /// No protected starter deck or permanent learned design is placed at risk.
    #[default]
    Safe,
    /// Attempts to wager or risk an unloseable starter deck.
    StarterDeck,
    /// Attempts to wager or risk a permanent learned gem design.
    LearnedDesign,
}

/// Summary of an incoming political truce or Ante stake deal proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealProposal {
    /// Expected tactical value gain to this bot in basis points (`0..=10_000`).
    pub bot_value_bps: u32,
    /// Estimated tactical value gain granted to the proposer (`0..=10_000`).
    pub proposer_value_bps: u32,
    /// Proposer's publicly estimated threat score (`0..=10_000`).
    pub proposer_threat_bps: u32,
    /// Whether this deal puts protected starters or permanent learned designs at risk.
    pub risk_scope: DealRiskScope,
    /// True if this deal involves optional Ante wager shards.
    pub is_ante_deal: bool,
    /// Explicit bot consent flag for Ante tables.
    pub bot_ante_opted_in: bool,
}

/// Deterministic decision returned when evaluating a political or Ante deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealAcceptanceVerdict {
    /// Deal accepted under current personality and public threat evaluation.
    Accept,
    /// Deal declined because it risked an unloseable starter deck.
    RejectedStarterDeckProtected,
    /// Deal declined because it risked a permanent learned gem design.
    RejectedLearnedDesignProtected,
    /// Deal declined because the bot did not opt in to Ante stakes.
    RejectedAnteNotOptedIn,
    /// Deal declined due to unfavorable value or feeding a high-threat leader.
    DeclineUnfavorable,
}

/// Evaluates whether `personality` should accept `proposal` while unconditionally
/// protecting starter decks, permanent learned gem designs, and non-Ante consent.
#[must_use]
pub const fn evaluate_deal_proposal(
    personality: BotPersonality,
    proposal: DealProposal,
) -> DealAcceptanceVerdict {
    match proposal.risk_scope {
        DealRiskScope::StarterDeck => {
            return DealAcceptanceVerdict::RejectedStarterDeckProtected;
        }
        DealRiskScope::LearnedDesign => {
            return DealAcceptanceVerdict::RejectedLearnedDesignProtected;
        }
        DealRiskScope::Safe => {}
    }
    if proposal.is_ante_deal && !proposal.bot_ante_opted_in {
        return DealAcceptanceVerdict::RejectedAnteNotOptedIn;
    }

    let bot_val = if proposal.bot_value_bps > MAX_BPS {
        MAX_BPS
    } else {
        proposal.bot_value_bps
    };
    let opp_val = if proposal.proposer_value_bps > MAX_BPS {
        MAX_BPS
    } else {
        proposal.proposer_value_bps
    };
    let opp_threat = if proposal.proposer_threat_bps > MAX_BPS {
        MAX_BPS
    } else {
        proposal.proposer_threat_bps
    };

    // Refuse deals that feed an imminent table leader (>= 8_000 BPS threat).
    if opp_threat >= 8_000 && opp_val > bot_val {
        return DealAcceptanceVerdict::DeclineUnfavorable;
    }

    let threshold_margin: i32 = match personality {
        BotPersonality::HertaComboControl => 800, // Demands strict value edge.
        BotPersonality::BronyaTempoMidrange => 0, // Values fair symmetric parity.
        BotPersonality::JingYuanTokenAggro => 300, // Prefers slight board tempo edge.
        BotPersonality::AventurineHighRollPolitics => -400, // Embraces political leverage.
        BotPersonality::StelleTrashPandaOpportunist => -200, // Takes chaotic upside deals.
    };
    let net_edge = (bot_val as i32) - (opp_val as i32);
    if net_edge >= threshold_margin && bot_val >= 1_500 {
        DealAcceptanceVerdict::Accept
    } else {
        DealAcceptanceVerdict::DeclineUnfavorable
    }
}

// ---------------------------------------------------------------------------
// 3. Local-LLM HSR persona prompt envelope with Spoiler Firewall
// ---------------------------------------------------------------------------

/// Sanitized, offline-ready local-LLM persona prompt envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaPromptEnvelope {
    /// Character AI personality driving voice/tone.
    pub personality: BotPersonality,
    /// Active campaign book index (`1..=5` blocks gated late-arc aliases).
    pub spoiler_book_index: u8,
    /// Pure-ASCII character persona header.
    pub persona_header: String,
    /// Spoiler-scrubbed public table situation summary.
    pub public_situation_prompt: String,
    /// Count of gated alias occurrences redacted.
    pub redacted_spoiler_hits: u32,
    /// Lowercase 16-hex FNV-1a digest over the envelope using `ef-core`.
    pub envelope_digest_hex: String,
}

fn sanitize_ascii_only(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii() && (!c.is_ascii_control() || c == ' ') {
                c
            } else {
                ' '
            }
        })
        .collect()
}

/// Scrubs non-ASCII characters and blocks gated late-arc aliases before Book 5A
/// by delegating confusable/homoglyph/bidi normalization to `ef_core::spoiler_norm`.
#[must_use]
pub fn scrub_persona_spoilers(text: &str, spoiler_book_index: u8) -> (String, u32) {
    if spoiler_book_index >= SPOILER_BOOK_5A_INDEX {
        let ascii_only: String = sanitize_ascii_only(text)
            .chars()
            .take(MAX_PERSONA_PROMPT_CHARS)
            .collect();
        return (ascii_only, 0);
    }

    let mut hits = 0_u32;

    // 1. Word-level token scrubbing delegates directly to `ef_core::spoiler_norm`
    //    before ASCII sanitization so Cyrillic, fullwidth, math, and bidi forms match.
    let mut out_tokens = Vec::new();
    for tok in text.split_whitespace() {
        let (scrubbed, did_scrub) = scrub_gated_spoiler(tok, spoiler_book_index);
        if did_scrub {
            hits = hits.saturating_add(1);
            out_tokens.push(scrubbed);
        } else {
            out_tokens.push(sanitize_ascii_only(tok));
        }
    }
    let joined = out_tokens.join(" ");

    // 2. Whole-string guard catches cross-whitespace and split-bidi obfuscations.
    let raw_leaks_unhandled = hits == 0 && contains_gated_spoiler(text, spoiler_book_index);
    let joined_leaks = contains_gated_spoiler(&joined, spoiler_book_index);
    if raw_leaks_unhandled || joined_leaks {
        hits = hits.saturating_add(1);
        return (SPOILER_SCRUB_MARKER.to_owned(), hits);
    }
    let truncated: String = joined.chars().take(MAX_PERSONA_PROMPT_CHARS).collect();
    (truncated, hits)
}

/// Constructs a spoiler-safe, pure-ASCII local-LLM persona prompt envelope.
#[must_use]
pub fn build_persona_prompt_envelope(
    personality: BotPersonality,
    spoiler_book_index: u8,
    public_situation: &str,
) -> PersonaPromptEnvelope {
    let header_raw = format!(
        "VOICE={} ({}) BOOK_GATE={} PUBLIC_ZONES_ONLY=true",
        personality.slug(),
        personality.display_name(),
        spoiler_book_index
    );
    let (persona_header, h_hits) = scrub_persona_spoilers(&header_raw, spoiler_book_index);
    let (public_situation_prompt, s_hits) =
        scrub_persona_spoilers(public_situation, spoiler_book_index);
    let redacted_spoiler_hits = h_hits.saturating_add(s_hits);

    let payload = format!(
        "ENV:{}:{}:{}:{}:{}",
        personality.slug(),
        spoiler_book_index,
        persona_header,
        public_situation_prompt,
        redacted_spoiler_hits
    );
    let envelope_digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));

    PersonaPromptEnvelope {
        personality,
        spoiler_book_index,
        persona_header,
        public_situation_prompt,
        redacted_spoiler_hits,
        envelope_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: hidden zones cause zero leakage when `decklists_visible == false`.
    #[kani::proof]
    fn proof_hidden_zones_zero_leak_when_decklists_hidden() {
        let board: u32 = kani::any();
        let gy: u32 = kani::any();
        let mana: u32 = kani::any();
        let casts: u32 = kani::any();
        let lib: u16 = kani::any();
        let targets: u16 = kani::any();
        let draws: u8 = kani::any();
        let priv_a: u32 = kani::any();
        let hand_a: u32 = kani::any();
        let priv_b: u32 = kani::any();
        let hand_b: u32 = kani::any();

        let a = PrivacyEstimatorInput {
            decklists_visible: false,
            public_board_score: board,
            public_graveyard_count: gy,
            public_open_mana: mana,
            commander_casts: casts,
            public_library_size: lib,
            known_public_targets: targets,
            expected_draws: draws,
            private_decklist_threat_bps: priv_a,
            hidden_hand_threat_bps: hand_a,
        };
        let b = PrivacyEstimatorInput {
            private_decklist_threat_bps: priv_b,
            hidden_hand_threat_bps: hand_b,
            ..a
        };
        let ea = estimate_public_only_threat_bps(a);
        let eb = estimate_public_only_threat_bps(b);
        assert_eq!(ea, eb);
        assert!(!ea.used_open_decklist_info);
    }

    /// Zero-escape proof: threat and draw-hit scores are always bounded in `0..=10_000` BPS.
    #[kani::proof]
    fn proof_threat_and_draw_scores_always_bounded_bps() {
        let input = PrivacyEstimatorInput {
            decklists_visible: kani::any(),
            public_board_score: kani::any(),
            public_graveyard_count: kani::any(),
            public_open_mana: kani::any(),
            commander_casts: kani::any(),
            public_library_size: kani::any(),
            known_public_targets: kani::any(),
            expected_draws: kani::any(),
            private_decklist_threat_bps: kani::any(),
            hidden_hand_threat_bps: kani::any(),
        };
        let est = estimate_public_only_threat_bps(input);
        assert!(est.threat_bps <= MAX_BPS);
        assert!(est.draw_hit_prob_bps <= MAX_BPS);
    }
}
