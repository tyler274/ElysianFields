//! Canonical seat-redacted snapshot parity oracles, divergence severity gating,
//! and bounded deterministic seed-replay stability checks.
//!
//! All checks in this module are pure-integer, allocation-minimal, free of
//! floating-point math, free of wall-clock/RNG/HashMap nondeterminism, and
//! safe for `wasm32-unknown-unknown` compilation.

use serde::{Deserialize, Serialize};

use crate::state_diff::{Fnv1a, SplitMix64};

/// Hard upper bound on steps executed by [`check_seed_replay_stability`].
pub const MAX_REPLAY_STEPS: u16 = 256;

/// Canonical number of seats in a standard Commander pod.
pub const COMMANDER_POD_SEATS: usize = 4;

/// Maximum seat index (`0..4`).
pub const MAX_SEAT_INDEX: u8 = 3;

/// Severity classification for differential gameplay & privacy mismatches.
///
/// Ordered from lowest to highest severity so `Ord` comparisons follow impact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleMismatchSeverity {
    /// Non-functional display or annotation drift only.
    CosmeticOnly = 0,
    /// Card or object count discrepancy without direct hidden-info disclosure.
    StateCountDrift = 1,
    /// Authoritative rules, life, tax, board, or legality disagreement.
    FatalRulesMismatch = 2,
    /// Hidden hand, unrevealed library, or closed decklist leaked to an unauthorized viewer.
    CriticalPrivacyLeak = 3,
}

impl OracleMismatchSeverity {
    /// Returns `true` when this severity must block the parity gate unconditionally.
    #[must_use]
    pub const fn is_always_blocking(self) -> bool {
        matches!(
            self,
            Self::StateCountDrift | Self::FatalRulesMismatch | Self::CriticalPrivacyLeak
        )
    }

    /// Returns `true` when this severity blocks the parity gate under the given policy.
    #[must_use]
    pub const fn is_blocking(self, allow_cosmetic: bool) -> bool {
        match self {
            Self::CosmeticOnly => !allow_cosmetic,
            Self::StateCountDrift | Self::FatalRulesMismatch | Self::CriticalPrivacyLeak => true,
        }
    }

    /// Stable numeric rank for deterministic digest hashing.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }
}

/// Decklist exposure policy checked by the seat-redacted parity oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistExposureMode {
    /// Full decklist is visible only to the owning seat and `HostValidator`.
    Closed = 0,
    /// Only commander card IDs are visible to opponents and spectators.
    CommandersOnly = 1,
    /// Full decklist is visible to all viewers.
    Open = 2,
}

impl DecklistExposureMode {
    /// Stable numeric tag for deterministic digest hashing.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// Viewer identity requesting a tabletop client projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleViewer {
    /// Seat player (`0..4`).
    Seat(u8),
    /// Public spectator with zero private seat privileges.
    Spectator,
    /// Authoritative host validator permitted to inspect all seat state.
    HostValidator,
}

impl OracleViewer {
    /// Returns `true` when the viewer may inspect private state owned by `owner_seat`.
    #[must_use]
    pub const fn can_view_private_seat(self, owner_seat: u8) -> bool {
        match self {
            Self::HostValidator => true,
            Self::Seat(viewer_seat) => viewer_seat == owner_seat,
            Self::Spectator => false,
        }
    }

    /// Returns `true` when the viewer is the authoritative host validator.
    #[must_use]
    pub const fn is_host_validator(self) -> bool {
        matches!(self, Self::HostValidator)
    }

    /// Stable numeric encoding for deterministic digest hashing.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Seat(s) => s,
            Self::Spectator => 0xfe,
            Self::HostValidator => 0xff,
        }
    }
}

/// Machine-readable field identifier for [`OracleMismatch`].
pub mod field_code {
    /// Hidden hand cards exposed to an unauthorized viewer.
    pub const HAND_CARDS_EXPOSED: u16 = 1001;
    /// Reported hand card count differs from authoritative count.
    pub const HAND_COUNT_MISMATCH: u16 = 1002;
    /// Closed decklist cards exposed to an unauthorized viewer.
    pub const DECKLIST_CLOSED_EXPOSED: u16 = 1003;
    /// Non-commander decklist cards exposed under commanders-only policy.
    pub const DECKLIST_NON_COMMANDER_EXPOSED: u16 = 1004;
    /// Open decklist cards do not match authoritative list.
    pub const DECKLIST_OPEN_MISMATCH: u16 = 1005;
    /// Unrevealed library top cards exposed to a non-host viewer.
    pub const LIBRARY_HIDDEN_EXPOSED: u16 = 1006;
    /// Reported library card count differs from authoritative count.
    pub const LIBRARY_COUNT_MISMATCH: u16 = 1007;
    /// Seat life total mismatch.
    pub const LIFE_TOTAL_MISMATCH: u16 = 2001;
    /// Commander tax mismatch.
    pub const COMMANDER_TAX_MISMATCH: u16 = 2002;
    /// Poison counter mismatch.
    pub const POISON_COUNTERS_MISMATCH: u16 = 2003;
    /// Public battlefield card set mismatch.
    pub const BATTLEFIELD_MISMATCH: u16 = 2004;
    /// Public graveyard card set mismatch.
    pub const GRAVEYARD_MISMATCH: u16 = 2005;
    /// Public exile card set mismatch.
    pub const EXILE_MISMATCH: u16 = 2006;
    /// Rule-0 banlist hash mismatch.
    pub const BANLIST_HASH_MISMATCH: u16 = 2007;
    /// Match turn number mismatch.
    pub const TURN_NUMBER_MISMATCH: u16 = 2008;
    /// Active seat mismatch.
    pub const ACTIVE_SEAT_MISMATCH: u16 = 2009;
    /// Stack item count mismatch.
    pub const STACK_COUNT_MISMATCH: u16 = 3001;
    /// Cosmetic annotation/label tag mismatch.
    pub const COSMETIC_TAG_MISMATCH: u16 = 4001;
}

/// Structured mismatch record produced by [`compare_seat_redacted_parity`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleMismatch {
    /// Owning seat index (`0..4`), or `0xff` for match-global fields.
    pub seat_id: u8,
    /// Stable code from [`field_code`].
    pub field_code: u16,
    /// Classified severity impact.
    pub severity: OracleMismatchSeverity,
    /// Expected integer value (count, life, or canonical digest).
    pub expected: u64,
    /// Actual integer value observed in the client projection.
    pub actual: u64,
    /// Short static ASCII diagnostic description.
    pub detail: String,
}

/// Authoritative Rules Engine state for a single seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoritativeSeatState {
    /// Seat index (`0..4`).
    pub seat_id: u8,
    /// Current life total.
    pub life_total: i32,
    /// Current commander tax counter.
    pub commander_tax: u16,
    /// Current poison counter total.
    pub poison_counters: u16,
    /// Commander card IDs (always public in Commander format).
    pub commander_ids: Vec<u32>,
    /// Private hand card IDs.
    pub hand_card_ids: Vec<u32>,
    /// Full registered decklist card IDs.
    pub decklist_card_ids: Vec<u32>,
    /// Total cards currently remaining in library.
    pub library_count: u16,
    /// Top library card IDs that are NOT publicly revealed.
    pub hidden_library_top_ids: Vec<u32>,
    /// Public battlefield permanent card IDs.
    pub battlefield_ids: Vec<u32>,
    /// Public graveyard card IDs.
    pub graveyard_ids: Vec<u32>,
    /// Public exile card IDs.
    pub exile_ids: Vec<u32>,
    /// Cosmetic seat label hash (non-gameplay metadata).
    pub cosmetic_tag_hash: u64,
}

/// Authoritative Rules Engine match snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoritativeMatchSnapshot {
    /// Match turn number.
    pub turn_number: u32,
    /// Seat index holding active turn.
    pub active_seat: u8,
    /// Current stack object count.
    pub stack_count: u16,
    /// Canonical Rule-0 banlist hash agreed upon at match start.
    pub rule0_banlist_hash: u64,
    /// Decklist visibility policy for the match.
    pub decklist_exposure: DecklistExposureMode,
    /// Authoritative states for all seats.
    pub seats: Vec<AuthoritativeSeatState>,
}

/// Projected Tabletop client state for a single seat as seen by an [`OracleViewer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSeatProjection {
    /// Seat index (`0..4`).
    pub seat_id: u8,
    /// Projected life total.
    pub life_total: i32,
    /// Projected commander tax counter.
    pub commander_tax: u16,
    /// Projected poison counter total.
    pub poison_counters: u16,
    /// Projected hand card count.
    pub hand_count: u16,
    /// Projected visible hand card IDs (must be empty for unauthorized viewers).
    pub visible_hand_card_ids: Vec<u32>,
    /// Projected visible decklist card IDs (scoped by [`DecklistExposureMode`]).
    pub visible_decklist_card_ids: Vec<u32>,
    /// Projected visible non-commander decklist card IDs.
    pub visible_non_commander_ids: Vec<u32>,
    /// Projected library card count.
    pub library_count: u16,
    /// Projected unrevealed library top card IDs (must be empty for non-host viewers).
    pub exposed_library_top_ids: Vec<u32>,
    /// Projected public battlefield permanent card IDs.
    pub battlefield_ids: Vec<u32>,
    /// Projected public graveyard card IDs.
    pub graveyard_ids: Vec<u32>,
    /// Projected public exile card IDs.
    pub exile_ids: Vec<u32>,
    /// Projected cosmetic seat label hash.
    pub cosmetic_tag_hash: u64,
}

/// Tabletop client match projection presented to a specific [`OracleViewer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientMatchProjection {
    /// Viewer receiving this projection.
    pub viewer: OracleViewer,
    /// Projected match turn number.
    pub turn_number: u32,
    /// Projected active seat index.
    pub active_seat: u8,
    /// Projected stack object count.
    pub stack_count: u16,
    /// Projected Rule-0 banlist hash.
    pub rule0_banlist_hash: u64,
    /// Projected per-seat views.
    pub seats: Vec<ClientSeatProjection>,
}

/// Fail-closed parity gate verdict aggregating classified mismatches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityGateVerdict {
    /// `true` only when zero blocking mismatches occurred.
    pub passed: bool,
    /// Highest severity observed across all mismatches, if any.
    pub max_severity: Option<OracleMismatchSeverity>,
    /// Total mismatch count.
    pub mismatch_count: usize,
    /// Count of [`OracleMismatchSeverity::CriticalPrivacyLeak`] mismatches.
    pub privacy_leak_count: usize,
    /// Count of [`OracleMismatchSeverity::FatalRulesMismatch`] mismatches.
    pub fatal_rules_count: usize,
    /// Count of [`OracleMismatchSeverity::StateCountDrift`] mismatches.
    pub state_count_drift_count: usize,
    /// Count of [`OracleMismatchSeverity::CosmeticOnly`] mismatches.
    pub cosmetic_count: usize,
    /// Deterministic FNV-1a summary digest over all mismatches and verdict fields.
    pub summary_digest: u64,
}

/// Output of [`compare_seat_redacted_parity`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatParityReport {
    /// Viewer whose projection was audited.
    pub viewer: OracleViewer,
    /// All detected mismatches in deterministic order.
    pub mismatches: Vec<OracleMismatch>,
    /// Fail-closed pass/fail verdict.
    pub verdict: ParityGateVerdict,
}

/// Pure scalar privacy classification helper for fast bounded verification.
///
/// Returns `Some(OracleMismatchSeverity::CriticalPrivacyLeak)` whenever an
/// unauthorized viewer is exposed to hidden hand cards, closed decklist cards,
/// or non-commander decklist cards under `CommandersOnly` mode.
#[must_use]
pub const fn classify_seat_redaction_leak(
    viewer_is_host: bool,
    viewer_seat: u8,
    owner_seat: u8,
    deck_mode: DecklistExposureMode,
    exposed_hand_len: usize,
    exposed_deck_len: usize,
    exposed_non_commander_len: usize,
) -> Option<OracleMismatchSeverity> {
    if viewer_is_host || viewer_seat == owner_seat {
        return None;
    }
    if exposed_hand_len > 0 {
        return Some(OracleMismatchSeverity::CriticalPrivacyLeak);
    }
    match deck_mode {
        DecklistExposureMode::Closed if exposed_deck_len > 0 => {
            Some(OracleMismatchSeverity::CriticalPrivacyLeak)
        }
        DecklistExposureMode::CommandersOnly if exposed_non_commander_len > 0 => {
            Some(OracleMismatchSeverity::CriticalPrivacyLeak)
        }
        DecklistExposureMode::Closed
        | DecklistExposureMode::CommandersOnly
        | DecklistExposureMode::Open => None,
    }
}

/// Evaluates a slice of mismatches under the fail-closed parity gate.
///
/// `StateCountDrift`, `FatalRulesMismatch`, and `CriticalPrivacyLeak` always
/// fail the gate regardless of `allow_cosmetic`.
#[must_use]
pub fn evaluate_parity_gate(
    mismatches: &[OracleMismatch],
    allow_cosmetic: bool,
) -> ParityGateVerdict {
    let mut max_severity: Option<OracleMismatchSeverity> = None;
    let mut privacy_leak_count: usize = 0;
    let mut fatal_rules_count: usize = 0;
    let mut state_count_drift_count: usize = 0;
    let mut cosmetic_count: usize = 0;
    let mut blocked = false;

    let mut hasher = Fnv1a::new();
    hasher.write_u8(u8::from(allow_cosmetic));
    hasher.write_u64(mismatches.len() as u64);

    for m in mismatches {
        max_severity = match max_severity {
            Some(prev) if prev >= m.severity => Some(prev),
            _ => Some(m.severity),
        };
        match m.severity {
            OracleMismatchSeverity::CriticalPrivacyLeak => {
                privacy_leak_count = privacy_leak_count.saturating_add(1);
            }
            OracleMismatchSeverity::FatalRulesMismatch => {
                fatal_rules_count = fatal_rules_count.saturating_add(1);
            }
            OracleMismatchSeverity::StateCountDrift => {
                state_count_drift_count = state_count_drift_count.saturating_add(1);
            }
            OracleMismatchSeverity::CosmeticOnly => {
                cosmetic_count = cosmetic_count.saturating_add(1);
            }
        }
        if m.severity.is_blocking(allow_cosmetic) {
            blocked = true;
        }
        hasher.write_u8(m.seat_id);
        hasher.write_u64(u64::from(m.field_code));
        hasher.write_u8(m.severity.rank());
        hasher.write_u64(m.expected);
        hasher.write_u64(m.actual);
    }

    let passed = !blocked;
    hasher.write_u8(u8::from(passed));

    ParityGateVerdict {
        passed,
        max_severity,
        mismatch_count: mismatches.len(),
        privacy_leak_count,
        fatal_rules_count,
        state_count_drift_count,
        cosmetic_count,
        summary_digest: hasher.finish(),
    }
}

/// Canonical order-independent FNV-1a digest for a list of `u32` card IDs.
#[must_use]
pub fn digest_sorted_card_ids(ids: &[u32]) -> u64 {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    let mut hasher = Fnv1a::new();
    hasher.write_u64(sorted.len() as u64);
    for id in sorted {
        hasher.write_u64(u64::from(id));
    }
    hasher.finish()
}

fn push_mismatch(
    out: &mut Vec<OracleMismatch>,
    seat_id: u8,
    code: u16,
    severity: OracleMismatchSeverity,
    expected: u64,
    actual: u64,
    detail: &str,
) {
    out.push(OracleMismatch {
        seat_id,
        field_code: code,
        severity,
        expected,
        actual,
        detail: detail.to_owned(),
    });
}

fn compare_public_zone(
    out: &mut Vec<OracleMismatch>,
    seat_id: u8,
    code: u16,
    expected: &[u32],
    actual: &[u32],
    label: &str,
) {
    let exp_digest = digest_sorted_card_ids(expected);
    let act_digest = digest_sorted_card_ids(actual);
    if exp_digest != act_digest {
        push_mismatch(
            out,
            seat_id,
            code,
            OracleMismatchSeverity::FatalRulesMismatch,
            exp_digest,
            act_digest,
            label,
        );
    }
}

/// Projects an authoritative snapshot into a clean, leak-free client projection
/// for `viewer`.
#[must_use]
pub fn project_redacted_client_view(
    auth: &AuthoritativeMatchSnapshot,
    viewer: OracleViewer,
) -> ClientMatchProjection {
    let mut seats = Vec::with_capacity(auth.seats.len());
    for seat in &auth.seats {
        let can_view_private = viewer.can_view_private_seat(seat.seat_id);
        let visible_hand_card_ids = if can_view_private {
            seat.hand_card_ids.clone()
        } else {
            Vec::new()
        };
        let (visible_decklist_card_ids, visible_non_commander_ids) = match auth.decklist_exposure {
            DecklistExposureMode::Open => {
                let mut non_cmd = Vec::new();
                for &card_id in &seat.decklist_card_ids {
                    if !seat.commander_ids.contains(&card_id) {
                        non_cmd.push(card_id);
                    }
                }
                (seat.decklist_card_ids.clone(), non_cmd)
            }
            DecklistExposureMode::CommandersOnly => {
                if can_view_private {
                    let mut non_cmd = Vec::new();
                    for &card_id in &seat.decklist_card_ids {
                        if !seat.commander_ids.contains(&card_id) {
                            non_cmd.push(card_id);
                        }
                    }
                    (seat.decklist_card_ids.clone(), non_cmd)
                } else {
                    (seat.commander_ids.clone(), Vec::new())
                }
            }
            DecklistExposureMode::Closed => {
                if can_view_private {
                    let mut non_cmd = Vec::new();
                    for &card_id in &seat.decklist_card_ids {
                        if !seat.commander_ids.contains(&card_id) {
                            non_cmd.push(card_id);
                        }
                    }
                    (seat.decklist_card_ids.clone(), non_cmd)
                } else {
                    (Vec::new(), Vec::new())
                }
            }
        };
        let exposed_library_top_ids = if viewer.is_host_validator() {
            seat.hidden_library_top_ids.clone()
        } else {
            Vec::new()
        };
        let hand_count = u16::try_from(seat.hand_card_ids.len()).unwrap_or(u16::MAX);
        seats.push(ClientSeatProjection {
            seat_id: seat.seat_id,
            life_total: seat.life_total,
            commander_tax: seat.commander_tax,
            poison_counters: seat.poison_counters,
            hand_count,
            visible_hand_card_ids,
            visible_decklist_card_ids,
            visible_non_commander_ids,
            library_count: seat.library_count,
            exposed_library_top_ids,
            battlefield_ids: seat.battlefield_ids.clone(),
            graveyard_ids: seat.graveyard_ids.clone(),
            exile_ids: seat.exile_ids.clone(),
            cosmetic_tag_hash: seat.cosmetic_tag_hash,
        });
    }
    ClientMatchProjection {
        viewer,
        turn_number: auth.turn_number,
        active_seat: auth.active_seat,
        stack_count: auth.stack_count,
        rule0_banlist_hash: auth.rule0_banlist_hash,
        seats,
    }
}

/// Compares the authoritative Rules Engine snapshot against a Tabletop client
/// projection and flags any hidden-information leak as `CriticalPrivacyLeak`.
#[must_use]
pub fn compare_seat_redacted_parity(
    auth: &AuthoritativeMatchSnapshot,
    proj: &ClientMatchProjection,
    allow_cosmetic: bool,
) -> SeatParityReport {
    let mut mismatches = Vec::new();
    const GLOBAL_SEAT: u8 = 0xff;

    if auth.turn_number != proj.turn_number {
        push_mismatch(
            &mut mismatches,
            GLOBAL_SEAT,
            field_code::TURN_NUMBER_MISMATCH,
            OracleMismatchSeverity::FatalRulesMismatch,
            u64::from(auth.turn_number),
            u64::from(proj.turn_number),
            "turn number mismatch",
        );
    }
    if auth.active_seat != proj.active_seat {
        push_mismatch(
            &mut mismatches,
            GLOBAL_SEAT,
            field_code::ACTIVE_SEAT_MISMATCH,
            OracleMismatchSeverity::FatalRulesMismatch,
            u64::from(auth.active_seat),
            u64::from(proj.active_seat),
            "active seat mismatch",
        );
    }
    if auth.rule0_banlist_hash != proj.rule0_banlist_hash {
        push_mismatch(
            &mut mismatches,
            GLOBAL_SEAT,
            field_code::BANLIST_HASH_MISMATCH,
            OracleMismatchSeverity::FatalRulesMismatch,
            auth.rule0_banlist_hash,
            proj.rule0_banlist_hash,
            "rule0 banlist hash mismatch",
        );
    }
    if auth.stack_count != proj.stack_count {
        push_mismatch(
            &mut mismatches,
            GLOBAL_SEAT,
            field_code::STACK_COUNT_MISMATCH,
            OracleMismatchSeverity::StateCountDrift,
            u64::from(auth.stack_count),
            u64::from(proj.stack_count),
            "stack count drift",
        );
    }

    if auth.seats.len() != proj.seats.len() {
        push_mismatch(
            &mut mismatches,
            GLOBAL_SEAT,
            field_code::LIFE_TOTAL_MISMATCH,
            OracleMismatchSeverity::FatalRulesMismatch,
            auth.seats.len() as u64,
            proj.seats.len() as u64,
            "projected seat count mismatch",
        );
    }

    let mut seen_proj_seats = std::collections::BTreeSet::new();
    for proj_seat in &proj.seats {
        if !seen_proj_seats.insert(proj_seat.seat_id) {
            push_mismatch(
                &mut mismatches,
                proj_seat.seat_id,
                field_code::ACTIVE_SEAT_MISMATCH,
                OracleMismatchSeverity::FatalRulesMismatch,
                1,
                2,
                "duplicate projected seat id",
            );
        }
    }

    for auth_seat in &auth.seats {
        let Some(proj_seat) = proj.seats.iter().find(|s| s.seat_id == auth_seat.seat_id) else {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::LIFE_TOTAL_MISMATCH,
                OracleMismatchSeverity::FatalRulesMismatch,
                1,
                0,
                "missing projected seat",
            );
            continue;
        };

        let can_view_private = proj.viewer.can_view_private_seat(auth_seat.seat_id);

        if !can_view_private && !proj_seat.visible_hand_card_ids.is_empty() {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::HAND_CARDS_EXPOSED,
                OracleMismatchSeverity::CriticalPrivacyLeak,
                0,
                proj_seat.visible_hand_card_ids.len() as u64,
                "hidden hand cards leaked to unauthorized viewer",
            );
        } else if can_view_private {
            let exp_hand = digest_sorted_card_ids(&auth_seat.hand_card_ids);
            let act_hand = digest_sorted_card_ids(&proj_seat.visible_hand_card_ids);
            if exp_hand != act_hand {
                push_mismatch(
                    &mut mismatches,
                    auth_seat.seat_id,
                    field_code::HAND_CARDS_EXPOSED,
                    OracleMismatchSeverity::FatalRulesMismatch,
                    exp_hand,
                    act_hand,
                    "owner or host hand cards differ from authoritative state",
                );
            }
        }

        let auth_hand_count = u16::try_from(auth_seat.hand_card_ids.len()).unwrap_or(u16::MAX);
        if auth_hand_count != proj_seat.hand_count {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::HAND_COUNT_MISMATCH,
                OracleMismatchSeverity::StateCountDrift,
                u64::from(auth_hand_count),
                u64::from(proj_seat.hand_count),
                "hand count drift",
            );
        }

        match auth.decklist_exposure {
            DecklistExposureMode::Closed if !can_view_private => {
                if !proj_seat.visible_decklist_card_ids.is_empty() {
                    push_mismatch(
                        &mut mismatches,
                        auth_seat.seat_id,
                        field_code::DECKLIST_CLOSED_EXPOSED,
                        OracleMismatchSeverity::CriticalPrivacyLeak,
                        0,
                        proj_seat.visible_decklist_card_ids.len() as u64,
                        "closed decklist leaked to unauthorized viewer",
                    );
                }
            }
            DecklistExposureMode::CommandersOnly if !can_view_private => {
                if !proj_seat.visible_non_commander_ids.is_empty() {
                    push_mismatch(
                        &mut mismatches,
                        auth_seat.seat_id,
                        field_code::DECKLIST_NON_COMMANDER_EXPOSED,
                        OracleMismatchSeverity::CriticalPrivacyLeak,
                        0,
                        proj_seat.visible_non_commander_ids.len() as u64,
                        "non-commander decklist cards leaked under commanders-only policy",
                    );
                }
                let exp_cmd = digest_sorted_card_ids(&auth_seat.commander_ids);
                let act_cmd = digest_sorted_card_ids(&proj_seat.visible_decklist_card_ids);
                if exp_cmd != act_cmd {
                    push_mismatch(
                        &mut mismatches,
                        auth_seat.seat_id,
                        field_code::DECKLIST_OPEN_MISMATCH,
                        OracleMismatchSeverity::FatalRulesMismatch,
                        exp_cmd,
                        act_cmd,
                        "visible commanders mismatch",
                    );
                }
            }
            DecklistExposureMode::Open
            | DecklistExposureMode::Closed
            | DecklistExposureMode::CommandersOnly => {
                let exp_deck = digest_sorted_card_ids(&auth_seat.decklist_card_ids);
                let act_deck = digest_sorted_card_ids(&proj_seat.visible_decklist_card_ids);
                if exp_deck != act_deck {
                    push_mismatch(
                        &mut mismatches,
                        auth_seat.seat_id,
                        field_code::DECKLIST_OPEN_MISMATCH,
                        OracleMismatchSeverity::FatalRulesMismatch,
                        exp_deck,
                        act_deck,
                        "decklist projection mismatch",
                    );
                }
            }
        }

        if !proj.viewer.is_host_validator() && !proj_seat.exposed_library_top_ids.is_empty() {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::LIBRARY_HIDDEN_EXPOSED,
                OracleMismatchSeverity::CriticalPrivacyLeak,
                0,
                proj_seat.exposed_library_top_ids.len() as u64,
                "unrevealed library top cards leaked",
            );
        }

        if auth_seat.library_count != proj_seat.library_count {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::LIBRARY_COUNT_MISMATCH,
                OracleMismatchSeverity::StateCountDrift,
                u64::from(auth_seat.library_count),
                u64::from(proj_seat.library_count),
                "library count drift",
            );
        }

        if auth_seat.life_total != proj_seat.life_total {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::LIFE_TOTAL_MISMATCH,
                OracleMismatchSeverity::FatalRulesMismatch,
                u64::from(auth_seat.life_total.cast_unsigned()),
                u64::from(proj_seat.life_total.cast_unsigned()),
                "life total mismatch",
            );
        }
        if auth_seat.commander_tax != proj_seat.commander_tax {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::COMMANDER_TAX_MISMATCH,
                OracleMismatchSeverity::FatalRulesMismatch,
                u64::from(auth_seat.commander_tax),
                u64::from(proj_seat.commander_tax),
                "commander tax mismatch",
            );
        }
        if auth_seat.poison_counters != proj_seat.poison_counters {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::POISON_COUNTERS_MISMATCH,
                OracleMismatchSeverity::FatalRulesMismatch,
                u64::from(auth_seat.poison_counters),
                u64::from(proj_seat.poison_counters),
                "poison counters mismatch",
            );
        }

        compare_public_zone(
            &mut mismatches,
            auth_seat.seat_id,
            field_code::BATTLEFIELD_MISMATCH,
            &auth_seat.battlefield_ids,
            &proj_seat.battlefield_ids,
            "battlefield mismatch",
        );
        compare_public_zone(
            &mut mismatches,
            auth_seat.seat_id,
            field_code::GRAVEYARD_MISMATCH,
            &auth_seat.graveyard_ids,
            &proj_seat.graveyard_ids,
            "graveyard mismatch",
        );
        compare_public_zone(
            &mut mismatches,
            auth_seat.seat_id,
            field_code::EXILE_MISMATCH,
            &auth_seat.exile_ids,
            &proj_seat.exile_ids,
            "exile mismatch",
        );

        if auth_seat.cosmetic_tag_hash != proj_seat.cosmetic_tag_hash {
            push_mismatch(
                &mut mismatches,
                auth_seat.seat_id,
                field_code::COSMETIC_TAG_MISMATCH,
                OracleMismatchSeverity::CosmeticOnly,
                auth_seat.cosmetic_tag_hash,
                proj_seat.cosmetic_tag_hash,
                "cosmetic seat tag mismatch",
            );
        }
    }

    let verdict = evaluate_parity_gate(&mismatches, allow_cosmetic);
    SeatParityReport {
        viewer: proj.viewer,
        mismatches,
        verdict,
    }
}

/// Configuration for [`check_seed_replay_stability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStabilityConfig {
    /// Deterministic PRNG seed.
    pub seed: u64,
    /// Number of simulation steps (`1..=MAX_REPLAY_STEPS`).
    pub step_count: u16,
}

/// Validation error for [`check_seed_replay_stability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayStabilityError {
    /// `step_count` was zero.
    ZeroSteps,
    /// `step_count` exceeded [`MAX_REPLAY_STEPS`].
    StepBudgetExceeded {
        /// Requested steps.
        requested: u16,
        /// Configured hard maximum.
        max_allowed: u16,
    },
}

/// Result of running the bounded deterministic seed-replay stability check twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStabilityReport {
    /// Input seed.
    pub seed: u64,
    /// Steps executed per run.
    pub steps_executed: u16,
    /// `true` iff both runs produced identical digests and zero parity mismatches.
    pub passed: bool,
    /// Digest from run 1.
    pub first_digest: u64,
    /// Digest from run 2.
    pub second_digest: u64,
    /// Combined digest over seed, step count, and both run digests.
    pub combined_digest: u64,
    /// Total mismatches observed across run 1.
    pub mismatch_count: usize,
}

/// Pure, zero-allocation bounded seed-replay digest helper.
///
/// Returns `None` when `step_count == 0` or `step_count > MAX_REPLAY_STEPS`.
#[must_use]
pub fn bounded_replay_digest_pair(seed: u64, step_count: u16) -> Option<(u64, u64)> {
    if step_count == 0 || step_count > MAX_REPLAY_STEPS {
        return None;
    }
    let first = run_pure_integer_replay_kernel(seed, step_count);
    let second = run_pure_integer_replay_kernel(seed, step_count);
    Some((first, second))
}

fn run_pure_integer_replay_kernel(seed: u64, step_count: u16) -> u64 {
    let mut rng = SplitMix64::new(seed);
    let mut life: [i32; COMMANDER_POD_SEATS] = [40, 40, 40, 40];
    let mut tax: [u16; COMMANDER_POD_SEATS] = [0, 0, 0, 0];
    let mut hand_len: [u16; COMMANDER_POD_SEATS] = [7, 7, 7, 7];
    let mut lib_len: [u16; COMMANDER_POD_SEATS] = [92, 92, 92, 92];
    let mut hasher = Fnv1a::new();
    hasher.write_u64(seed);
    hasher.write_u64(u64::from(step_count));

    let mut step: u16 = 0;
    while step < step_count {
        let seat = usize::from(step % 4);
        let draw = rng.next_u64();
        let dmg = i32::try_from(draw % 5).unwrap_or(0);
        life[seat] = life[seat].saturating_sub(dmg);
        if (draw & 0x10) != 0 {
            tax[seat] = tax[seat].saturating_add(2);
        }
        if (draw & 0x20) != 0 && lib_len[seat] > 0 {
            lib_len[seat] = lib_len[seat].saturating_sub(1);
            hand_len[seat] = hand_len[seat].saturating_add(1);
        }
        hasher.write_u64(u64::from(step));
        hasher.write_u64(u64::from(life[seat].cast_unsigned()));
        hasher.write_u64(u64::from(tax[seat]));
        hasher.write_u64(u64::from(hand_len[seat]));
        hasher.write_u64(u64::from(lib_len[seat]));
        step = step.saturating_add(1);
    }
    hasher.finish()
}

fn simulate_snapshot_trace(seed: u64, step_count: u16) -> (u64, usize) {
    let mut rng = SplitMix64::new(seed);
    let mut hasher = Fnv1a::new();
    let mut mismatch_count: usize = 0;
    let banlist_hash = 0x51A7_E001_u64 ^ seed;

    let mut seats = Vec::with_capacity(COMMANDER_POD_SEATS);
    let mut i: u8 = 0;
    while i < 4 {
        let base = u32::from(i).saturating_mul(1000);
        seats.push(AuthoritativeSeatState {
            seat_id: i,
            life_total: 40,
            commander_tax: 0,
            poison_counters: 0,
            commander_ids: vec![base.saturating_add(1)],
            hand_card_ids: vec![base.saturating_add(10), base.saturating_add(11)],
            decklist_card_ids: vec![
                base.saturating_add(1),
                base.saturating_add(10),
                base.saturating_add(11),
                base.saturating_add(20),
            ],
            library_count: 96,
            hidden_library_top_ids: vec![base.saturating_add(20)],
            battlefield_ids: Vec::new(),
            graveyard_ids: Vec::new(),
            exile_ids: Vec::new(),
            cosmetic_tag_hash: u64::from(base.saturating_add(99)),
        });
        i = i.saturating_add(1);
    }

    let mut step: u16 = 0;
    while step < step_count {
        let seat_idx = usize::from(step % 4);
        let draw = rng.next_u64();
        let dmg = i32::try_from(draw % 4).unwrap_or(0);
        seats[seat_idx].life_total = seats[seat_idx].life_total.saturating_sub(dmg);
        if (draw & 0x08) != 0 {
            seats[seat_idx].commander_tax = seats[seat_idx].commander_tax.saturating_add(2);
        }
        if (draw & 0x10) != 0 {
            let perm = u32::from(step).saturating_add(5000);
            seats[seat_idx].battlefield_ids.push(perm);
        }

        let snap = AuthoritativeMatchSnapshot {
            turn_number: u32::from(step / 4).saturating_add(1),
            active_seat: u8::try_from(seat_idx).unwrap_or(0),
            stack_count: u16::try_from(draw % 3).unwrap_or(0),
            rule0_banlist_hash: banlist_hash,
            decklist_exposure: DecklistExposureMode::Closed,
            seats: seats.clone(),
        };
        let viewer = match step % 5 {
            0 => OracleViewer::Seat(0),
            1 => OracleViewer::Seat(1),
            2 => OracleViewer::Seat(2),
            3 => OracleViewer::Spectator,
            _ => OracleViewer::HostValidator,
        };
        let proj = project_redacted_client_view(&snap, viewer);
        let report = compare_seat_redacted_parity(&snap, &proj, false);
        mismatch_count = mismatch_count.saturating_add(report.verdict.mismatch_count);
        hasher.write_u64(u64::from(step));
        hasher.write_u8(viewer.code());
        hasher.write_u64(report.verdict.summary_digest);
        hasher.write_u64(u64::from(snap.seats[seat_idx].life_total.cast_unsigned()));
        hasher.write_u64(u64::from(snap.seats[seat_idx].commander_tax));
        step = step.saturating_add(1);
    }

    hasher.write_u64(run_pure_integer_replay_kernel(seed, step_count));
    (hasher.finish(), mismatch_count)
}

/// Runs a bounded deterministic seed-replay stability check twice from the same
/// seed and asserts bit/digest-identical output with zero parity mismatches.
///
/// # Errors
///
/// Returns [`ReplayStabilityError::ZeroSteps`] if `config.step_count == 0` or
/// [`ReplayStabilityError::StepBudgetExceeded`] if `config.step_count > MAX_REPLAY_STEPS`.
pub fn check_seed_replay_stability(
    config: ReplayStabilityConfig,
) -> Result<ReplayStabilityReport, ReplayStabilityError> {
    if config.step_count == 0 {
        return Err(ReplayStabilityError::ZeroSteps);
    }
    if config.step_count > MAX_REPLAY_STEPS {
        return Err(ReplayStabilityError::StepBudgetExceeded {
            requested: config.step_count,
            max_allowed: MAX_REPLAY_STEPS,
        });
    }

    let (first_digest, first_mismatches) = simulate_snapshot_trace(config.seed, config.step_count);
    let (second_digest, second_mismatches) =
        simulate_snapshot_trace(config.seed, config.step_count);

    let mut hasher = Fnv1a::new();
    hasher.write_u64(config.seed);
    hasher.write_u64(u64::from(config.step_count));
    hasher.write_u64(first_digest);
    hasher.write_u64(second_digest);

    let passed = first_digest == second_digest && first_mismatches == 0 && second_mismatches == 0;
    Ok(ReplayStabilityReport {
        seed: config.seed,
        steps_executed: config.step_count,
        passed,
        first_digest,
        second_digest,
        combined_digest: hasher.finish(),
        mismatch_count: first_mismatches,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_privacy_leak_always_blocks_gate() {
        let viewer_is_host: bool = kani::any();
        let viewer_seat: u8 = kani::any();
        let owner_seat: u8 = kani::any();
        let mode_raw: u8 = kani::any();
        let exposed_hand_len: usize = kani::any();
        let exposed_deck_len: usize = kani::any();
        let exposed_non_cmd_len: usize = kani::any();
        let allow_cosmetic: bool = kani::any();

        let deck_mode = match mode_raw % 3 {
            0 => DecklistExposureMode::Closed,
            1 => DecklistExposureMode::CommandersOnly,
            _ => DecklistExposureMode::Open,
        };

        let result = classify_seat_redaction_leak(
            viewer_is_host,
            viewer_seat,
            owner_seat,
            deck_mode,
            exposed_hand_len,
            exposed_deck_len,
            exposed_non_cmd_len,
        );

        let unauthorized = !viewer_is_host && viewer_seat != owner_seat;
        let leaked = exposed_hand_len > 0
            || (matches!(deck_mode, DecklistExposureMode::Closed) && exposed_deck_len > 0)
            || (matches!(deck_mode, DecklistExposureMode::CommandersOnly)
                && exposed_non_cmd_len > 0);

        if unauthorized && leaked {
            assert_eq!(result, Some(OracleMismatchSeverity::CriticalPrivacyLeak));
            if let Some(sev) = result {
                assert!(sev.is_blocking(allow_cosmetic));
                assert!(sev.is_always_blocking());
            }
        } else {
            assert_eq!(result, None);
        }
    }

    #[kani::proof]
    fn kani_replay_stability_digest_deterministic_and_bounded() {
        let seed: u64 = kani::any();
        let raw_steps: u16 = kani::any();
        let bounded_steps = (raw_steps % 8).saturating_add(1);

        let pair = bounded_replay_digest_pair(seed, bounded_steps);
        assert!(pair.is_some());
        if let Some((first, second)) = pair {
            assert_eq!(first, second);
        }

        assert!(bounded_replay_digest_pair(seed, 0).is_none());
        let over_budget = MAX_REPLAY_STEPS.saturating_add(1);
        assert!(bounded_replay_digest_pair(seed, over_budget).is_none());
    }
}
