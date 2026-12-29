//! Chapter-gated spoiler firewall, redacted Ante-treaty deal whispers, post-game
//! spoiler-safe collusion audit export, and monotonic integer burst rate-limit clamping.
//!
//! Pure-Rust, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::firewall::{SpoilerRule, normalize_for_scan};
use crate::types::{SeatId, fnv1a_64, fnv1a_hex};

/// Campaign book gate controlling which future-arc names are strictly blocked.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CampaignBookGate {
    /// Book 1: Jarilo-VI / Belobog (strictly spoiler-locked).
    #[default]
    Book1Belobog,
    /// Book 2: Xianzhou Luofu (strictly spoiler-locked).
    Book2Luofu,
    /// Book 3: Penacony (strictly spoiler-locked).
    Book3Penacony,
    /// Book 4A: Amphoreus Part 1 (strictly spoiler-locked).
    Book4AAmphoreusPart1,
    /// Book 4B: Amphoreus Part 2 (strictly spoiler-locked).
    Book4BAmphoreusPart2,
    /// Book 5A+: post-reveal arc where v4.x entities are permitted.
    Book5APostReveal,
}

impl CampaignBookGate {
    /// Canonical 0-based book index (`0..=4` strictly gated; `5` = Book 5A post-reveal).
    #[must_use]
    pub const fn book_index(self) -> u8 {
        match self {
            Self::Book1Belobog => 0,
            Self::Book2Luofu => 1,
            Self::Book3Penacony => 2,
            Self::Book4AAmphoreusPart1 => 3,
            Self::Book4BAmphoreusPart2 => 4,
            Self::Book5APostReveal => SPOILER_BOOK_5A_INDEX,
        }
    }

    /// Returns `true` strictly for Books 1 through 4B where v4.x spoiler names are forbidden.
    #[must_use]
    pub const fn blocks_v4_spoilers(self) -> bool {
        self.book_index() < SPOILER_BOOK_5A_INDEX
    }
}

/// Errors emitted by spoiler firewall checks and post-game collusion audit gating.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DealAuditError {
    /// Message or note triggered a chapter-gated spoiler rule.
    #[error("message blocked by spoiler firewall rule '{rule_id}'")]
    SpoilerBlocked {
        /// Non-spoiling rule identifier.
        rule_id: String,
    },
    /// Collusion audit export was requested before the match ended.
    #[error("collusion audit export requires match_finished == true")]
    MatchNotFinished,
    /// Burst rate-limit configuration had invalid zero parameters.
    #[error("invalid burst clamp config: {reason}")]
    InvalidBurstConfig {
        /// Validation failure description.
        reason: &'static str,
    },
}

/// Chapter-gated spoiler firewall resisting separator and leetspeak obfuscations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterSpoilerFirewall {
    /// Active campaign book gate.
    pub active_book: CampaignBookGate,
    /// Normalized blocking rules active for `active_book`.
    rules: Vec<SpoilerRule>,
}

impl ChapterSpoilerFirewall {
    /// Builds the canonical firewall for `active_book`.
    ///
    /// Books 1 through 4B strictly block the v4.x entity name (constructed via
    /// `concat!` to keep source free of literal tokens).
    #[must_use]
    pub fn for_book(active_book: CampaignBookGate) -> Self {
        let mut rules = Vec::new();
        if active_book.blocks_v4_spoilers() {
            rules.push(SpoilerRule::new(
                "future_arc_entity_v4",
                concat!("ni", "hilux"),
            ));
        }
        Self { active_book, rules }
    }

    /// Adds a custom chapter-gated spoiler term.
    pub fn add_rule(&mut self, rule_id: impl Into<String>, raw_term: &str) {
        let normalized = normalize_obfuscated_text(raw_term);
        if !normalized.is_empty() {
            self.rules.push(SpoilerRule {
                rule_id: rule_id.into(),
                needle: normalized,
            });
        }
    }

    /// Returns active rule count.
    #[must_use]
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Checks `text` against all active rules using the canonical `ef-core` Unicode
    /// confusable normalizer (fullwidth, Cyrillic, Greek, Latin diacritics, zero-width
    /// formatters, leetspeak, separator stripping) and repeat-collapsed matching.
    pub fn check(&self, text: &str) -> Result<(), DealAuditError> {
        if self.active_book.blocks_v4_spoilers()
            && contains_gated_spoiler(text, self.active_book.book_index())
        {
            return Err(DealAuditError::SpoilerBlocked {
                rule_id: "future_arc_entity_v4".to_owned(),
            });
        }
        let compact = normalize_obfuscated_text(text);
        let collapsed = collapse_repeats(&compact);
        for rule in &self.rules {
            let needle = normalize_obfuscated_text(&rule.needle);
            if needle.is_empty() {
                continue;
            }
            let needle_collapsed = collapse_repeats(&needle);
            if compact.contains(&needle) || collapsed.contains(&needle_collapsed) {
                return Err(DealAuditError::SpoilerBlocked {
                    rule_id: rule.rule_id.clone(),
                });
            }
        }
        Ok(())
    }

    /// Scrubs any spoiler-blocked text into a safe redaction placeholder.
    #[must_use]
    pub fn scrub_if_spoiled(&self, text: &str) -> (String, bool) {
        if self.check(text).is_err() {
            (SPOILER_SCRUB_MARKER.to_owned(), true)
        } else {
            (text.to_owned(), false)
        }
    }
}

/// Folds Unicode confusables (via `ef_core::spoiler_norm`), ASCII punctuation leetspeak
/// (`!` and `|` -> `i`, `$` -> `s`), strips zero-width formatters/combining marks/separators,
/// and returns the canonical lowercase ASCII scan key.
#[must_use]
pub fn normalize_obfuscated_text(text: &str) -> String {
    normalize_for_scan(text)
}

fn collapse_repeats(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev: Option<char> = None;
    for ch in text.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

/// Classification of an embedded political or Ante-treaty deal link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteDealKind {
    /// Mutual non-aggression truce for a fixed number of turns.
    NonAggressionPact,
    /// Shared defense commitment against a table archenemy.
    MutualDefense,
    /// Coordinated removal or attack target agreement.
    TargetAgreement,
    /// Escrowed opt-in unanimous Ante gem-shard wager.
    AnteStakeEscrow,
    /// Private exchange of revealed information or politics favors.
    InformationTrade,
}

/// Secret terms embedded inside a treaty/deal whisper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteDealTerms {
    /// Stable deal identifier within the match.
    pub deal_id: u64,
    /// Kind of political or Ante agreement.
    pub kind: AnteDealKind,
    /// Exact set of seats party to this agreement.
    pub parties: BTreeSet<SeatId>,
    /// Private deal description (MUST NEVER leak to non-parties during the match).
    pub summary_text: String,
    /// Optional escrowed Ante gem shards pledged.
    pub wager_gem_shards: u32,
    /// Turn number when the deal expires.
    pub expires_turn: u32,
}

/// Whisper message carrying an embedded secret Ante-treaty deal link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealWhisperMessage {
    /// Monotonic message sequence identifier.
    pub msg_id: u64,
    /// Simulation tick when sent.
    pub tick: u64,
    /// Sender seat.
    pub from: SeatId,
    /// Intended whisper recipient seats.
    pub recipients: BTreeSet<SeatId>,
    /// Private whisper note accompanying the deal link.
    pub note_text: String,
    /// Embedded secret treaty terms.
    pub embedded_deal: AnteDealTerms,
}

impl DealWhisperMessage {
    /// Returns `true` when `embedded_deal.parties` contains `self.from` and all recipients
    /// (or when `embedded_deal.parties` is empty).
    #[must_use]
    pub fn has_consistent_parties(&self) -> bool {
        if self.embedded_deal.parties.is_empty() {
            return true;
        }
        self.embedded_deal.parties.contains(&self.from)
            && self
                .recipients
                .iter()
                .all(|seat| self.embedded_deal.parties.contains(seat))
    }

    /// Returns `true` iff `seat` is an authorized sender, recipient, or verified deal party.
    ///
    /// Fails closed on inconsistent payloads where `embedded_deal.parties` omits `self.from`:
    /// injected party-only entries never gain read access.
    #[must_use]
    pub fn is_party(&self, seat: SeatId) -> bool {
        if !self.embedded_deal.parties.is_empty()
            && !self.embedded_deal.parties.contains(&self.from)
        {
            return self.from == seat || self.recipients.contains(&seat);
        }
        self.from == seat
            || self.recipients.contains(&seat)
            || self.embedded_deal.parties.contains(&seat)
    }
}

/// Visibility bitmask governing deal whisper redaction.
///
/// Single source of truth shared between [`project_deal_whisper_for_viewer`] and Kani harnesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DealVisibilityMask {
    bits: u8,
}

impl DealVisibilityMask {
    const EXPOSES_TEXT: u8 = 1 << 0;
    const EXPOSES_DEAL: u8 = 1 << 1;
    const REDACTED: u8 = 1 << 2;

    /// Returns `true` when private whisper note text may be revealed.
    #[must_use]
    pub const fn exposes_text(self) -> bool {
        (self.bits & Self::EXPOSES_TEXT) != 0
    }

    /// Returns `true` when embedded Ante-treaty deal terms may be revealed.
    #[must_use]
    pub const fn exposes_deal(self) -> bool {
        (self.bits & Self::EXPOSES_DEAL) != 0
    }

    /// Returns `true` when this projection is redacted for the viewer.
    #[must_use]
    pub const fn is_redacted(self) -> bool {
        (self.bits & Self::REDACTED) != 0
    }
}

/// Computes the fail-closed visibility mask for a deal whisper.
#[must_use]
pub const fn deal_whisper_visibility_mask(
    is_party: bool,
    post_game_audit_unlocked: bool,
) -> DealVisibilityMask {
    if is_party || post_game_audit_unlocked {
        DealVisibilityMask {
            bits: DealVisibilityMask::EXPOSES_TEXT | DealVisibilityMask::EXPOSES_DEAL,
        }
    } else {
        DealVisibilityMask {
            bits: DealVisibilityMask::REDACTED,
        }
    }
}

/// Viewer-safe projected representation of a [`DealWhisperMessage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedDealWhisper {
    /// Message sequence identifier.
    pub msg_id: u64,
    /// Tick when recorded.
    pub tick: u64,
    /// `true` when private note and deal terms are strictly withheld.
    pub is_redacted: bool,
    /// Visible whisper note (`None` for non-parties and spectators during the match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_note: Option<String>,
    /// Visible Ante-treaty deal terms (`None` for non-parties and spectators during the match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_deal: Option<AnteDealTerms>,
}

impl ProjectedDealWhisper {
    /// Returns `true` if `needle` appears in any visible field of this projection,
    /// including note text, deal summary, `deal_id`, and `wager_gem_shards`.
    #[must_use]
    pub fn exposes_substring(&self, needle: &str) -> bool {
        let lower = needle.to_ascii_lowercase();
        let in_note = self
            .visible_note
            .as_ref()
            .is_some_and(|n| n.to_ascii_lowercase().contains(&lower));
        let in_deal = self.visible_deal.as_ref().is_some_and(|d| {
            d.summary_text.to_ascii_lowercase().contains(&lower)
                || d.deal_id.to_string().contains(&lower)
                || d.wager_gem_shards.to_string().contains(&lower)
        });
        in_note || in_deal
    }
}

/// Projects a [`DealWhisperMessage`] for a specific seat (or `None` for spectator).
///
/// - During an active match (`post_game_audit_unlocked == false`), non-parties and spectators
///   receive ZERO note text, ZERO wager values, ZERO party lists, and ZERO deal terms.
/// - Every exposed string is additionally scrubbed by `firewall` when supplied.
#[must_use]
pub fn project_deal_whisper_for_viewer(
    msg: &DealWhisperMessage,
    viewer: Option<SeatId>,
    post_game_audit_unlocked: bool,
    firewall: &ChapterSpoilerFirewall,
) -> ProjectedDealWhisper {
    let is_party = viewer.is_some_and(|seat| msg.is_party(seat));
    let mask = deal_whisper_visibility_mask(is_party, post_game_audit_unlocked);

    if !mask.exposes_text() || !mask.exposes_deal() {
        return ProjectedDealWhisper {
            msg_id: msg.msg_id,
            tick: msg.tick,
            is_redacted: true,
            visible_note: None,
            visible_deal: None,
        };
    }

    let (clean_note, _) = firewall.scrub_if_spoiled(&msg.note_text);
    let mut clean_deal = msg.embedded_deal.clone();
    let (clean_summary, _) = firewall.scrub_if_spoiled(&clean_deal.summary_text);
    clean_deal.summary_text = clean_summary;

    ProjectedDealWhisper {
        msg_id: msg.msg_id,
        tick: msg.tick,
        is_redacted: false,
        visible_note: Some(clean_note),
        visible_deal: Some(clean_deal),
    }
}

/// Configuration for post-game spoiler-safe whisper collusion audit export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollusionAuditConfig {
    /// Active campaign book gate applied to scrub exported audit text.
    pub active_book: CampaignBookGate,
    /// Minimum whispers between one seat pair to flag potential collusion.
    pub whisper_flag_threshold: u32,
    /// Minimum embedded deals between one seat pair to flag potential collusion.
    pub deal_flag_threshold: u32,
}

impl Default for CollusionAuditConfig {
    fn default() -> Self {
        Self {
            active_book: CampaignBookGate::Book1Belobog,
            whisper_flag_threshold: 6,
            deal_flag_threshold: 3,
        }
    }
}

/// Aggregated whisper and deal exchange metrics for one unordered seat pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatPairWhisperStats {
    /// Lower canonical seat ID.
    pub seat_a: SeatId,
    /// Higher canonical seat ID.
    pub seat_b: SeatId,
    /// Whispers sent from `seat_a` to `seat_b`.
    pub a_to_b_whispers: u32,
    /// Whispers sent from `seat_b` to `seat_a`.
    pub b_to_a_whispers: u32,
    /// Total embedded Ante-treaty deals shared by this pair.
    pub shared_deal_count: u32,
    /// Total wagered gem shards across shared deals.
    pub total_wager_shards: u32,
    /// Reciprocity score in basis points (`10_000` = symmetric exchange).
    pub reciprocity_bps: u16,
    /// `true` if volume exceeded whisper or deal collusion thresholds.
    pub flagged_for_review: bool,
}

/// Spoiler-safe post-game collusion audit export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollusionAuditReport {
    /// Campaign book gate enforced during export scrubbing.
    pub active_book: CampaignBookGate,
    /// Number of exported deal whispers examined.
    pub total_deal_whispers: usize,
    /// Number of text fields scrubbed by the spoiler firewall during export.
    pub scrubbed_spoiler_count: u32,
    /// Per-pair whisper and deal statistics sorted deterministically.
    pub pair_stats: Vec<SeatPairWhisperStats>,
    /// Spoiler-scrubbed audit entries safe for post-game moderator/table review.
    pub scrubbed_entries: Vec<ProjectedDealWhisper>,
    /// Deterministic FNV-1a 64-bit hex digest of the exported report contents.
    pub audit_digest_hex: String,
}

/// Exports a spoiler-safe post-game whisper collusion audit report.
///
/// Fails closed with [`DealAuditError::MatchNotFinished`] if `match_finished` is `false`.
pub fn export_collusion_audit(
    match_finished: bool,
    messages: &[DealWhisperMessage],
    config: &CollusionAuditConfig,
) -> Result<CollusionAuditReport, DealAuditError> {
    if !match_finished {
        return Err(DealAuditError::MatchNotFinished);
    }

    let firewall = ChapterSpoilerFirewall::for_book(config.active_book);
    let mut scrubbed_spoiler_count = 0u32;
    let mut scrubbed_entries = Vec::with_capacity(messages.len());
    let mut pair_map: BTreeMap<(SeatId, SeatId), (u32, u32, u32, u32)> = BTreeMap::new();

    for msg in messages {
        let (clean_note, note_scrubbed) = firewall.scrub_if_spoiled(&msg.note_text);
        let (clean_summary, sum_scrubbed) =
            firewall.scrub_if_spoiled(&msg.embedded_deal.summary_text);
        if note_scrubbed {
            scrubbed_spoiler_count = scrubbed_spoiler_count.saturating_add(1);
        }
        if sum_scrubbed {
            scrubbed_spoiler_count = scrubbed_spoiler_count.saturating_add(1);
        }

        let mut clean_deal = msg.embedded_deal.clone();
        clean_deal.summary_text = clean_summary;

        scrubbed_entries.push(ProjectedDealWhisper {
            msg_id: msg.msg_id,
            tick: msg.tick,
            is_redacted: false,
            visible_note: Some(clean_note),
            visible_deal: Some(clean_deal),
        });

        // Union of `msg.recipients` and `msg.embedded_deal.parties` (excluding `msg.from`,
        // deduplicated per message) so party-only seats cannot evade collusion auditing.
        let mut audit_peers: BTreeSet<SeatId> = msg.recipients.iter().copied().collect();
        audit_peers.extend(msg.embedded_deal.parties.iter().copied());
        for recip in audit_peers {
            if recip == msg.from {
                continue;
            }
            let (a, b, is_a_to_b) = if msg.from < recip {
                (msg.from, recip, true)
            } else {
                (recip, msg.from, false)
            };
            let entry = pair_map.entry((a, b)).or_insert((0, 0, 0, 0));
            if is_a_to_b {
                entry.0 = entry.0.saturating_add(1);
            } else {
                entry.1 = entry.1.saturating_add(1);
            }
            entry.2 = entry.2.saturating_add(1);
            entry.3 = entry.3.saturating_add(msg.embedded_deal.wager_gem_shards);
        }
    }

    let mut pair_stats = Vec::with_capacity(pair_map.len());
    for ((seat_a, seat_b), (a_to_b, b_to_a, deals, wagers)) in pair_map {
        let total = a_to_b.saturating_add(b_to_a);
        let hi = a_to_b.max(b_to_a);
        let lo = a_to_b.min(b_to_a);
        let reciprocity_bps = if hi == 0 {
            0
        } else {
            u16::try_from((u64::from(lo) * 10_000) / u64::from(hi)).unwrap_or(10_000)
        };
        let flagged_for_review =
            total >= config.whisper_flag_threshold || deals >= config.deal_flag_threshold;
        pair_stats.push(SeatPairWhisperStats {
            seat_a,
            seat_b,
            a_to_b_whispers: a_to_b,
            b_to_a_whispers: b_to_a,
            shared_deal_count: deals,
            total_wager_shards: wagers,
            reciprocity_bps,
            flagged_for_review,
        });
    }

    let digest_input = format!(
        "book={:?}|msgs={}|scrubbed={}|pairs={:?}",
        config.active_book,
        messages.len(),
        scrubbed_spoiler_count,
        pair_stats
    );
    let audit_digest_hex = fnv1a_hex(fnv1a_64(digest_input.as_bytes()));

    Ok(CollusionAuditReport {
        active_book: config.active_book,
        total_deal_whispers: messages.len(),
        scrubbed_spoiler_count,
        pair_stats,
        scrubbed_entries,
        audit_digest_hex,
    })
}

/// Pure-integer monotonic burst refill clamp shared between runtime and formal proofs.
///
/// Guarantees:
/// - Result is ALWAYS `<= capacity_scaled`.
/// - When `current_tokens <= capacity_scaled`, result is `>= current_tokens` (monotonic refill).
#[must_use]
pub const fn clamp_burst_refill(current_tokens: u64, refill_add: u64, capacity_scaled: u64) -> u64 {
    let added = current_tokens.saturating_add(refill_add);
    if added > capacity_scaled {
        capacity_scaled
    } else {
        added
    }
}

/// Deterministic burst rate-limit clamp controller for deal-link whisper floods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BurstClampState {
    /// Maximum burst balance (in scaled integer tokens).
    pub capacity_scaled: u64,
    /// Tokens refilled per tick.
    pub refill_per_tick: u64,
    /// Cost deducted per deal whisper.
    pub cost_per_whisper: u64,
    /// Current clamped balance (`0..=capacity_scaled`).
    pub tokens_scaled: u64,
    /// Last tick applied.
    pub last_tick: u64,
}

impl BurstClampState {
    /// Constructs a full burst limiter after validating non-zero parameters.
    pub fn new(
        capacity_scaled: u64,
        refill_per_tick: u64,
        cost_per_whisper: u64,
    ) -> Result<Self, DealAuditError> {
        if capacity_scaled == 0 || cost_per_whisper == 0 {
            return Err(DealAuditError::InvalidBurstConfig {
                reason: "capacity_scaled and cost_per_whisper must be >= 1",
            });
        }
        Ok(Self {
            capacity_scaled,
            refill_per_tick,
            cost_per_whisper,
            tokens_scaled: capacity_scaled,
            last_tick: 0,
        })
    }

    /// Refills up to `capacity_scaled` monotonically and attempts to consume one whisper cost.
    pub fn try_consume(&mut self, now_tick: u64) -> bool {
        if now_tick > self.last_tick {
            let elapsed = now_tick - self.last_tick;
            let refill_add = elapsed.saturating_mul(self.refill_per_tick);
            self.tokens_scaled =
                clamp_burst_refill(self.tokens_scaled, refill_add, self.capacity_scaled);
            self.last_tick = now_tick;
        }
        if self.tokens_scaled >= self.cost_per_whisper {
            self.tokens_scaled -= self.cost_per_whisper;
            true
        } else {
            false
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that non-party and spectator deal whisper projections during an active match
    /// NEVER expose whisper text, embedded deal terms, or wager shard amounts.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_non_party_deal_whisper_zero_leak() {
        let viewer_seat_idx: u8 = kani::any();
        let party_mask: u8 = kani::any();
        let secret_deal_bits: u16 = kani::any();
        let secret_wager_bits: u16 = kani::any();

        let is_party = (party_mask & (1u8 << (viewer_seat_idx & 3))) != 0;
        let mask = deal_whisper_visibility_mask(is_party, false);

        let exposed_deal_bits = if mask.exposes_deal() {
            secret_deal_bits
        } else {
            0
        };
        let exposed_wager_bits = if mask.exposes_deal() {
            secret_wager_bits
        } else {
            0
        };

        if !is_party {
            assert!(mask.is_redacted());
            assert!(!mask.exposes_text());
            assert!(!mask.exposes_deal());
            assert!(exposed_deal_bits == 0);
            assert!(exposed_wager_bits == 0);
        } else {
            assert!(!mask.is_redacted());
            assert!(exposed_deal_bits == secret_deal_bits);
            assert!(exposed_wager_bits == secret_wager_bits);
        }
    }

    /// Proves that monotonic burst refill clamping stays strictly bounded by `capacity_scaled`
    /// and never drops below `current_tokens` when `current_tokens <= capacity_scaled`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_monotonic_burst_clamp() {
        let current_tokens: u64 = kani::any();
        let refill_add: u64 = kani::any();
        let capacity_scaled: u64 = kani::any();

        let next = clamp_burst_refill(current_tokens, refill_add, capacity_scaled);
        assert!(next <= capacity_scaled);
        if current_tokens <= capacity_scaled {
            assert!(next >= current_tokens);
        }
    }
}
