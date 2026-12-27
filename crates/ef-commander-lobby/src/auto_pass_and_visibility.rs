//! MTG Arena smart auto-pass priority resolution and lobby admin decklist privacy overrides.
//!
//! This module extends `ef-commander-lobby` with two pure-Rust, `wasm32`-clean primitives:
//!
//! 1. **Smart Auto-Pass Priority (`AutoPassPolicy` / `PriorityPassResolver`)**:
//!    - Models per-seat Arena-style priority gating across 2-6 player APNAP turn order
//!      (including standard 4-player Commander pods).
//!    - Under `AutoPassPolicy::SmartAutoPassNoLegalMoves` (default), a seat auto-passes
//!      strictly when it has zero legal plays in hand, on board, or in other zones; any
//!      seat with at least one legal action keeps its full priority/response window.
//!    - Under `AutoPassPolicy::YieldUntilEndOfTurn`, a seat yields until end of turn,
//!      interrupted whenever a new stack item is pushed via
//!      [`PriorityPassResolver::notify_new_stack_item`].
//!
//! 2. **Lobby Admin Decklist Privacy (`LobbyAdminPrivacyConfig`)**:
//!    - Allows the lobby host/admin to toggle between `HostValidationOnly`,
//!      `RevealCommandersOnly`, and `FullOpenDecklists`.
//!    - Regardless of the disclosure mode, the authoritative server host ALWAYS validates
//!      submitted decks against the format ruleset plus admin custom banlist, allowlist,
//!      color-identity, and Ante overrides via `ef-mtg-deckbuilder`.
//!    - Non-host wire projections strictly redact hidden decklists and diagnostic card
//!      names according to the shared [`decklist_projection_mask`] policy.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{
    AnteRulesetMode, BanlistPolicy, CardCatalogSnapshot, DeckFormat, DeckList, DecklistVisibility,
    ForgedVariantPolicy, Rule0DiagnosticConfig, Rule0DiagnosticReport, Rule0DiagnosticSeverity,
    validate_deck_with_rule0,
};
use ef_mtg_rules::{ColorIdentity, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Per-seat MTG Arena-style priority auto-pass policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassPolicy {
    /// Never auto-pass; pause on every priority window for explicit input.
    Disabled,
    /// Arena default: auto-pass ONLY when the seat has zero legal plays available.
    #[default]
    SmartAutoPassNoLegalMoves,
    /// F6-style yield until end of turn, interrupted when a new stack item is pushed.
    YieldUntilEndOfTurn,
    /// Hold every priority window explicitly, even immediately after own spells/abilities.
    HoldFullControl,
}

/// Counts of legal non-pass actions available to a seat in the current priority window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatLegalActionSummary {
    /// Legal spells or lands playable from hand.
    pub hand_legal_actions: u32,
    /// Legal activated/triggered abilities or special actions on the battlefield.
    pub board_legal_actions: u32,
    /// Legal casts or activations from graveyard, exile, or command zone.
    pub other_zone_legal_actions: u32,
}

impl SeatLegalActionSummary {
    /// Creates a summary from hand and battlefield legal action counts.
    #[must_use]
    pub const fn new(hand_legal_actions: u32, board_legal_actions: u32) -> Self {
        Self {
            hand_legal_actions,
            board_legal_actions,
            other_zone_legal_actions: 0,
        }
    }

    /// Creates a summary representing zero legal plays in every zone.
    #[must_use]
    pub const fn none() -> Self {
        Self::new(0, 0)
    }

    /// Adds legal actions available outside hand and battlefield (graveyard, exile, command zone).
    #[must_use]
    pub const fn with_other_zones(mut self, other_zone_legal_actions: u32) -> Self {
        self.other_zone_legal_actions = other_zone_legal_actions;
        self
    }

    /// Returns the saturating total number of legal plays available to the seat.
    #[must_use]
    pub const fn total_legal_actions(self) -> u32 {
        self.hand_legal_actions
            .saturating_add(self.board_legal_actions)
            .saturating_add(self.other_zone_legal_actions)
    }

    /// Returns `true` when the seat has at least one legal play in any zone.
    #[must_use]
    pub const fn has_legal_play(self) -> bool {
        self.total_legal_actions() > 0
    }
}

/// Reason why a seat automatically passed priority without pausing for input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityPassReason {
    /// Seat had zero legal plays under [`AutoPassPolicy::SmartAutoPassNoLegalMoves`].
    NoLegalActions,
    /// Seat had active [`AutoPassPolicy::YieldUntilEndOfTurn`] with no stack interrupt.
    YieldedUntilEndOfTurn,
}

/// Reason why a seat retained an interactive priority/response window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityHoldReason {
    /// Policy is [`AutoPassPolicy::Disabled`].
    AutoPassDisabled,
    /// Policy is [`AutoPassPolicy::HoldFullControl`].
    FullControlEnabled,
    /// Seat has at least one legal play available.
    HasLegalActions {
        /// Total legal non-pass actions available to this seat.
        total_legal_actions: u32,
    },
    /// Active [`AutoPassPolicy::YieldUntilEndOfTurn`] was interrupted by a new stack item.
    StackInterrupt,
}

/// Priority decision for a single seat in a priority evaluation pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityDecision {
    /// Seat auto-passes priority immediately.
    AutoPass {
        /// Seat that auto-passed.
        seat: PlayerId,
        /// Explanation for auto-passing.
        reason: PriorityPassReason,
    },
    /// Seat pauses and retains full interactive priority/response control.
    HoldPriority {
        /// Seat holding priority.
        seat: PlayerId,
        /// Explanation for holding priority.
        reason: PriorityHoldReason,
    },
}

impl PriorityDecision {
    /// Returns the evaluated seat identifier.
    #[must_use]
    pub const fn seat(self) -> PlayerId {
        match self {
            Self::AutoPass { seat, .. } | Self::HoldPriority { seat, .. } => seat,
        }
    }

    /// Returns `true` if this decision auto-passes the seat.
    #[must_use]
    pub const fn is_auto_pass(self) -> bool {
        matches!(self, Self::AutoPass { .. })
    }

    /// Returns `true` if this decision holds interactive priority for the seat.
    #[must_use]
    pub const fn holds_priority(self) -> bool {
        matches!(self, Self::HoldPriority { .. })
    }
}

/// Final outcome of resolving a priority round in APNAP order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityRoundOutcome {
    /// Paused on `seat` because that seat retained priority.
    WaitingForSeat {
        /// Seat that must act or pass explicitly.
        seat: PlayerId,
        /// Why this seat held priority.
        reason: PriorityHoldReason,
    },
    /// Every evaluated seat auto-passed; the top stack item resolves or the step advances.
    AllPassed,
}

/// Complete trace produced by [`PriorityPassResolver::resolve_apnap_cycle`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityResolutionTrace {
    /// Ordered per-seat decisions evaluated in APNAP order.
    pub decisions: Vec<PriorityDecision>,
    /// Final outcome of the priority cycle.
    pub outcome: PriorityRoundOutcome,
    /// Stack revision observed when checking for yield interrupts.
    pub stack_revision: u64,
}

/// Evaluates whether a single seat auto-passes or keeps priority.
///
/// This pure function is the single source of truth shared between
/// [`PriorityPassResolver`] and formal Kani harnesses.
#[must_use]
pub const fn evaluate_priority_decision(
    seat: PlayerId,
    policy: AutoPassPolicy,
    legal_actions: SeatLegalActionSummary,
    stack_interrupted: bool,
) -> PriorityDecision {
    match policy {
        AutoPassPolicy::Disabled => PriorityDecision::HoldPriority {
            seat,
            reason: PriorityHoldReason::AutoPassDisabled,
        },
        AutoPassPolicy::HoldFullControl => PriorityDecision::HoldPriority {
            seat,
            reason: PriorityHoldReason::FullControlEnabled,
        },
        AutoPassPolicy::SmartAutoPassNoLegalMoves => {
            let total = legal_actions.total_legal_actions();
            if total == 0 {
                PriorityDecision::AutoPass {
                    seat,
                    reason: PriorityPassReason::NoLegalActions,
                }
            } else {
                PriorityDecision::HoldPriority {
                    seat,
                    reason: PriorityHoldReason::HasLegalActions {
                        total_legal_actions: total,
                    },
                }
            }
        }
        AutoPassPolicy::YieldUntilEndOfTurn => {
            if stack_interrupted {
                PriorityDecision::HoldPriority {
                    seat,
                    reason: PriorityHoldReason::StackInterrupt,
                }
            } else {
                PriorityDecision::AutoPass {
                    seat,
                    reason: PriorityPassReason::YieldedUntilEndOfTurn,
                }
            }
        }
    }
}

/// Per-seat priority policy entry tracked inside [`PriorityPassResolver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct SeatPriorityConfig {
    policy: AutoPassPolicy,
    /// Stack revision active when `YieldUntilEndOfTurn` was enabled.
    /// Any higher `stack_revision` triggers a stack interrupt on next evaluation.
    yield_baseline_stack_rev: Option<u64>,
}

impl Default for SeatPriorityConfig {
    fn default() -> Self {
        Self {
            policy: AutoPassPolicy::SmartAutoPassNoLegalMoves,
            yield_baseline_stack_rev: None,
        }
    }
}

/// Deterministic APNAP priority auto-pass resolver for 2-6 player Commander pods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityPassResolver {
    /// Fixed clockwise seating order used to compute APNAP priority rotation.
    seat_order: Vec<PlayerId>,
    /// Per-seat auto-pass policies keyed deterministically by [`PlayerId`].
    policies: BTreeMap<PlayerId, SeatPriorityConfig>,
    /// Monotonic counter incremented every time a new item is pushed onto the stack.
    stack_revision: u64,
}

impl PriorityPassResolver {
    /// Initializes a resolver for `seats` with every seat defaulting to
    /// [`AutoPassPolicy::SmartAutoPassNoLegalMoves`].
    #[must_use]
    pub fn new(seats: &[PlayerId]) -> Self {
        let mut seat_order = Vec::with_capacity(seats.len());
        let mut policies = BTreeMap::new();
        for &seat in seats {
            if policies
                .insert(seat, SeatPriorityConfig::default())
                .is_none()
            {
                seat_order.push(seat);
            }
        }
        Self {
            seat_order,
            policies,
            stack_revision: 0,
        }
    }

    /// Returns the configured seating order.
    #[must_use]
    pub fn seat_order(&self) -> &[PlayerId] {
        &self.seat_order
    }

    /// Returns the current stack revision counter.
    #[must_use]
    pub const fn stack_revision(&self) -> u64 {
        self.stack_revision
    }

    /// Returns the active [`AutoPassPolicy`] for `seat`, if seated.
    #[must_use]
    pub fn policy(&self, seat: PlayerId) -> Option<AutoPassPolicy> {
        self.policies.get(&seat).map(|cfg| cfg.policy)
    }

    /// Updates a seated player's [`AutoPassPolicy`].
    ///
    /// Returns `false` if `seat` is not registered in this resolver.
    pub fn set_policy(&mut self, seat: PlayerId, policy: AutoPassPolicy) -> bool {
        let Some(cfg) = self.policies.get_mut(&seat) else {
            return false;
        };
        cfg.policy = policy;
        cfg.yield_baseline_stack_rev = if policy == AutoPassPolicy::YieldUntilEndOfTurn {
            Some(self.stack_revision)
        } else {
            None
        };
        true
    }

    /// Records a new spell or ability being pushed onto the stack.
    ///
    /// Any seat currently using [`AutoPassPolicy::YieldUntilEndOfTurn`] with an older
    /// baseline revision will be interrupted on the next evaluation pass.
    pub fn notify_new_stack_item(&mut self) -> u64 {
        self.stack_revision = self.stack_revision.saturating_add(1);
        self.stack_revision
    }

    /// Clears all per-turn [`AutoPassPolicy::YieldUntilEndOfTurn`] flags at turn change.
    ///
    /// Persistent policies (`Disabled`, `SmartAutoPassNoLegalMoves`, `HoldFullControl`)
    /// are preserved across turns.
    pub fn begin_new_turn(&mut self) {
        for cfg in self.policies.values_mut() {
            if cfg.policy == AutoPassPolicy::YieldUntilEndOfTurn {
                cfg.policy = AutoPassPolicy::SmartAutoPassNoLegalMoves;
            }
            cfg.yield_baseline_stack_rev = None;
        }
    }

    /// Returns the APNAP seating order starting at `start_seat` and wrapping around the table.
    ///
    /// If `start_seat` is not present in the table order, returns the base order unchanged.
    #[must_use]
    pub fn apnap_order(&self, start_seat: PlayerId) -> Vec<PlayerId> {
        let Some(start_idx) = self.seat_order.iter().position(|&seat| seat == start_seat) else {
            return self.seat_order.clone();
        };
        let mut ordered = Vec::with_capacity(self.seat_order.len());
        ordered.extend_from_slice(&self.seat_order[start_idx..]);
        ordered.extend_from_slice(&self.seat_order[..start_idx]);
        ordered
    }

    /// Returns `true` if `seat` has an unconsumed stack interrupt pending against an active yield.
    #[must_use]
    pub fn has_pending_stack_interrupt(&self, seat: PlayerId) -> bool {
        self.policies.get(&seat).is_some_and(|cfg| {
            cfg.policy == AutoPassPolicy::YieldUntilEndOfTurn
                && cfg
                    .yield_baseline_stack_rev
                    .is_some_and(|baseline| baseline < self.stack_revision)
        })
    }

    /// Evaluates priority in APNAP order starting from `start_seat`.
    ///
    /// Auto-passes seats strictly according to [`evaluate_priority_decision`]. Stops at the
    /// first seat that retains priority (`WaitingForSeat`) or returns `AllPassed` if every
    /// seat in the rotation auto-passes.
    ///
    /// When a seat's [`AutoPassPolicy::YieldUntilEndOfTurn`] is interrupted by a new stack
    /// item, the interrupt fires once (`PriorityHoldReason::StackInterrupt`) and that seat
    /// reverts to [`AutoPassPolicy::SmartAutoPassNoLegalMoves`] so subsequent windows follow
    /// normal smart auto-pass semantics unless the player re-yields.
    pub fn resolve_apnap_cycle(
        &mut self,
        start_seat: PlayerId,
        legal_actions: &BTreeMap<PlayerId, SeatLegalActionSummary>,
    ) -> PriorityResolutionTrace {
        let order = self.apnap_order(start_seat);
        let mut decisions = Vec::with_capacity(order.len());
        let mut outcome = PriorityRoundOutcome::AllPassed;

        for seat in order {
            let summary = legal_actions.get(&seat).copied().unwrap_or_default();
            let (policy, stack_interrupted) = self.policies.get(&seat).map_or(
                (AutoPassPolicy::SmartAutoPassNoLegalMoves, false),
                |cfg| {
                    let interrupted = cfg.policy == AutoPassPolicy::YieldUntilEndOfTurn
                        && cfg
                            .yield_baseline_stack_rev
                            .is_some_and(|baseline| baseline < self.stack_revision);
                    (cfg.policy, interrupted)
                },
            );

            let decision = evaluate_priority_decision(seat, policy, summary, stack_interrupted);
            decisions.push(decision);

            if stack_interrupted && let Some(cfg) = self.policies.get_mut(&seat) {
                cfg.policy = AutoPassPolicy::SmartAutoPassNoLegalMoves;
                cfg.yield_baseline_stack_rev = None;
            }

            if let PriorityDecision::HoldPriority { seat, reason } = decision {
                outcome = PriorityRoundOutcome::WaitingForSeat { seat, reason };
                break;
            }
        }

        PriorityResolutionTrace {
            decisions,
            outcome,
            stack_revision: self.stack_revision,
        }
    }
}

/// Lobby admin toggle controlling how much of each seat's decklist is disclosed to non-owners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistPrivacyMode {
    /// Strictest privacy: only the authoritative host server and owning seat see decklist cards.
    #[default]
    HostValidationOnly,
    /// Non-owners see only designated commanders, validation status, and total card count.
    RevealCommandersOnly,
    /// Peers and allowed spectators may inspect the full validated decklist.
    FullOpenDecklists,
}

impl DecklistPrivacyMode {
    /// Maps this lobby privacy mode onto the shared `ef-mtg-deckbuilder` visibility enum.
    #[must_use]
    pub const fn to_decklist_visibility(self) -> DecklistVisibility {
        match self {
            Self::HostValidationOnly | Self::RevealCommandersOnly => DecklistVisibility::Closed,
            Self::FullOpenDecklists => DecklistVisibility::Open,
        }
    }
}

/// Bitmask describing which fields a viewer is permitted to inspect on a decklist projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecklistProjectionMask {
    bits: u8,
}

impl DecklistProjectionMask {
    const EXPOSES_COMMANDERS: u8 = 1 << 0;
    const EXPOSES_DECKLIST_CARDS: u8 = 1 << 1;
    const EXPOSES_VALIDATION_MESSAGES: u8 = 1 << 2;
    const REDACTED: u8 = 1 << 3;

    /// Returns `true` when designated commander names may be revealed.
    #[must_use]
    pub const fn exposes_commanders(self) -> bool {
        (self.bits & Self::EXPOSES_COMMANDERS) != 0
    }

    /// Returns `true` when hidden decklist/library cards may be revealed.
    #[must_use]
    pub const fn exposes_decklist_cards(self) -> bool {
        (self.bits & Self::EXPOSES_DECKLIST_CARDS) != 0
    }

    /// Returns `true` when detailed validation diagnostics (which may name cards) may be revealed.
    #[must_use]
    pub const fn exposes_validation_messages(self) -> bool {
        (self.bits & Self::EXPOSES_VALIDATION_MESSAGES) != 0
    }

    /// Returns `true` when the viewer receives a redacted projection.
    #[must_use]
    pub const fn is_redacted(self) -> bool {
        (self.bits & Self::REDACTED) != 0
    }
}

/// Computes the exact visibility mask for a decklist projection.
///
/// Shared between [`LobbyAdminPrivacyConfig::project_for_viewer`] and formal Kani harnesses.
#[must_use]
pub const fn decklist_projection_mask(
    privacy_mode: DecklistPrivacyMode,
    is_owner: bool,
) -> DecklistProjectionMask {
    if is_owner {
        return DecklistProjectionMask {
            bits: DecklistProjectionMask::EXPOSES_COMMANDERS
                | DecklistProjectionMask::EXPOSES_DECKLIST_CARDS
                | DecklistProjectionMask::EXPOSES_VALIDATION_MESSAGES,
        };
    }

    match privacy_mode {
        DecklistPrivacyMode::HostValidationOnly => DecklistProjectionMask {
            bits: DecklistProjectionMask::REDACTED,
        },
        DecklistPrivacyMode::RevealCommandersOnly => DecklistProjectionMask {
            bits: DecklistProjectionMask::EXPOSES_COMMANDERS | DecklistProjectionMask::REDACTED,
        },
        DecklistPrivacyMode::FullOpenDecklists => DecklistProjectionMask {
            bits: DecklistProjectionMask::EXPOSES_COMMANDERS
                | DecklistProjectionMask::EXPOSES_DECKLIST_CARDS
                | DecklistProjectionMask::EXPOSES_VALIDATION_MESSAGES,
        },
    }
}

/// Errors emitted when mutating lobby admin privacy settings without authorization.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LobbyPrivacyError {
    /// A non-host seat attempted to change lobby privacy or ruleset overrides.
    #[error("seat {actor} is not authorized to change lobby admin config (host is {host:?})")]
    UnauthorizedAdmin {
        /// Seat that attempted the mutation.
        actor: PlayerId,
        /// Current authoritative room host.
        host: Option<PlayerId>,
    },
}

/// Lobby admin configuration separating server-side deck validation from viewer disclosure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyAdminPrivacyConfig {
    /// Disclosure policy controlling what non-owners and spectators can view.
    #[serde(default)]
    pub privacy_mode: DecklistPrivacyMode,
    /// Format ruleset always enforced by the server host.
    pub format: DeckFormat,
    /// Base format banlist and Rule-0 house-ban/unban overrides.
    #[serde(default)]
    pub banlist: BanlistPolicy,
    /// Admin custom allowlist (cards allowed even if present on `standard_banned_cards`).
    ///
    /// Fail-closed precedence: `banlist.house_banned_cards` always overrides `custom_allowlist`.
    #[serde(default)]
    pub custom_allowlist: BTreeSet<String>,
    /// Optional admin color-identity ceiling enforced across every card in the deck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_identity_override: Option<ColorIdentity>,
    /// Opt-in ante wagering mode enforced by the server host.
    #[serde(default)]
    pub ante_mode: AnteRulesetMode,
    /// Forged variant legality policy.
    #[serde(default)]
    pub forged_variant_policy: ForgedVariantPolicy,
}

impl Default for LobbyAdminPrivacyConfig {
    fn default() -> Self {
        Self {
            privacy_mode: DecklistPrivacyMode::HostValidationOnly,
            format: DeckFormat::Commander100,
            banlist: BanlistPolicy::default(),
            custom_allowlist: BTreeSet::new(),
            color_identity_override: None,
            ante_mode: AnteRulesetMode::Disabled,
            forged_variant_policy: ForgedVariantPolicy::TournamentNormalized,
        }
    }
}

/// Authoritative server-side deck validation record.
///
/// MUST remain server-side only; never send this struct directly to non-owning viewers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostDeckValidationResult {
    /// Owning seat identifier.
    pub player_id: PlayerId,
    /// Authoritative legality outcome across format ruleset and all admin overrides.
    pub is_legal: bool,
    /// Total active card count (`commander + companion + deck`).
    pub total_card_count: usize,
    /// Underlying Rule-0 diagnostic report from `ef-mtg-deckbuilder`.
    pub rule0_report: Rule0DiagnosticReport,
    /// Cards violating [`LobbyAdminPrivacyConfig::color_identity_override`], if configured.
    pub color_identity_override_violations: Vec<String>,
    /// Standard-banned cards present in the deck that were permitted by `custom_allowlist`.
    pub allowlisted_cards_used: Vec<String>,
}

impl HostDeckValidationResult {
    /// Returns the total count of blocking validation errors (Rule-0 plus color-identity overrides).
    #[must_use]
    pub fn total_error_count(&self) -> usize {
        self.rule0_report
            .error_count
            .saturating_add(self.color_identity_override_violations.len())
    }
}

/// Per-viewer redacted projection safe to broadcast over the network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedDecklistView {
    /// Seat represented by this projection.
    pub player_id: PlayerId,
    /// `true` strictly when the viewer owns this seat.
    pub is_self: bool,
    /// Active privacy mode used to build this projection.
    pub privacy_mode: DecklistPrivacyMode,
    /// Authoritative host validation outcome (always safe to show).
    pub is_validated_legal: bool,
    /// Count of blocking validation errors (count only; never names hidden cards).
    pub validation_error_count: usize,
    /// Total active card count (`commander + companion + deck`).
    pub total_card_count: usize,
    /// `true` when hidden decklist contents are withheld from this viewer.
    pub decklist_redacted: bool,
    /// Designated commander names, when allowed by [`DecklistProjectionMask`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_commanders: Option<Vec<String>>,
    /// Full validated decklist, populated ONLY for the owning seat or `FullOpenDecklists`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_decklist: Option<DeckList>,
    /// Detailed validation messages, populated ONLY when diagnostics cannot leak hidden cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_messages: Option<Vec<String>>,
}

impl ProjectedDecklistView {
    /// Returns `true` if `card_name` appears anywhere inside this projection
    /// (commanders, decklist sections, or diagnostic message text).
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        let needle = normalize_card_key(card_name);
        if needle.is_empty() {
            return false;
        }
        if self
            .visible_commanders
            .as_ref()
            .is_some_and(|cmds| cmds.iter().any(|name| normalize_card_key(name) == needle))
        {
            return true;
        }
        if self.visible_decklist.as_ref().is_some_and(|deck| {
            deck.commander
                .iter()
                .chain(deck.companion.iter())
                .chain(deck.deck.iter())
                .chain(deck.sideboard.iter())
                .chain(deck.maybeboard.iter())
                .any(|entry| normalize_card_key(&entry.name) == needle)
        }) {
            return true;
        }
        if self.validation_messages.as_ref().is_some_and(|msgs| {
            msgs.iter()
                .any(|msg| msg.to_ascii_lowercase().contains(&needle))
        }) {
            return true;
        }
        false
    }
}

impl LobbyAdminPrivacyConfig {
    /// Toggles the privacy mode after verifying the caller is the authoritative room host.
    pub fn set_privacy_mode_as_admin(
        &mut self,
        actor: PlayerId,
        current_host: Option<PlayerId>,
        mode: DecklistPrivacyMode,
    ) -> Result<(), LobbyPrivacyError> {
        if current_host != Some(actor) {
            return Err(LobbyPrivacyError::UnauthorizedAdmin {
                actor,
                host: current_host,
            });
        }
        self.privacy_mode = mode;
        Ok(())
    }

    /// Validates `deck` authoritatively on the server host regardless of `privacy_mode`.
    ///
    /// Enforces:
    /// - Format deck size, singleton/copy limits, and base legality (`ef-mtg-deckbuilder`).
    /// - Standardized banlist, Rule-0 `house_banned_cards` (fail-closed highest precedence),
    ///   and admin `custom_allowlist` merged into `unbanned_cards`.
    /// - Optional admin `color_identity_override` ceiling across every active card.
    /// - Opt-in `ante_mode` and starter-deck soulbound protection.
    #[must_use]
    pub fn validate_deck_as_host(
        &self,
        player_id: PlayerId,
        deck: &DeckList,
        catalog: &CardCatalogSnapshot,
        is_starter_deck: bool,
        attempt_stake_starter_deck: bool,
    ) -> HostDeckValidationResult {
        let house_norm: BTreeSet<String> = self
            .banlist
            .house_banned_cards
            .iter()
            .map(|name| normalize_card_key(name))
            .collect();

        let mut effective_banlist = self.banlist.clone();
        for allowed in &self.custom_allowlist {
            if !house_norm.contains(&normalize_card_key(allowed)) {
                effective_banlist.unbanned_cards.insert(allowed.clone());
            }
        }

        let rule0_config = Rule0DiagnosticConfig {
            banlist: effective_banlist,
            decklist_visibility: self.privacy_mode.to_decklist_visibility(),
            ante_mode: self.ante_mode,
            forged_variant_policy: self.forged_variant_policy,
            is_starter_deck,
            attempt_stake_starter_deck,
            soulbound_cards: BTreeSet::new(),
            forged_card_count: 0,
            commander_pairing_overrides: BTreeMap::new(),
        };

        let rule0_report = validate_deck_with_rule0(deck, self.format, catalog, &rule0_config);

        let mut color_identity_override_violations = Vec::new();
        if let Some(allowed_identity) = self.color_identity_override {
            let mut seen = BTreeSet::new();
            for entry in deck
                .commander
                .iter()
                .chain(deck.companion.iter())
                .chain(deck.deck.iter())
                .chain(deck.sideboard.iter())
            {
                let key = normalize_card_key(&entry.name);
                if !seen.insert(key) {
                    continue;
                }
                if let Some(card) = catalog.find_by_name(&entry.name)
                    && !card.color_identity.is_subset_of(allowed_identity)
                {
                    color_identity_override_violations.push(format!(
                        "color identity override violated by '{}' (card bits {:#07b}, allowed bits {:#07b})",
                        entry.name,
                        card.color_identity.bits(),
                        allowed_identity.bits()
                    ));
                }
            }
        }

        let standard_norm: BTreeSet<String> = self
            .banlist
            .standard_banned_cards
            .iter()
            .map(|name| normalize_card_key(name))
            .collect();
        let allowlist_norm: BTreeSet<String> = self
            .custom_allowlist
            .iter()
            .map(|name| normalize_card_key(name))
            .collect();

        let mut allowlisted_cards_used = Vec::new();
        let mut seen_allowlisted = BTreeSet::new();
        for entry in deck
            .commander
            .iter()
            .chain(deck.companion.iter())
            .chain(deck.deck.iter())
            .chain(deck.sideboard.iter())
        {
            let key = normalize_card_key(&entry.name);
            if standard_norm.contains(&key)
                && allowlist_norm.contains(&key)
                && !house_norm.contains(&key)
                && seen_allowlisted.insert(key)
            {
                allowlisted_cards_used.push(entry.name.clone());
            }
        }

        let total_card_count = deck
            .commander_count()
            .saturating_add(deck.total_in_section(ef_mtg_deckbuilder::DeckSection::Companion))
            .saturating_add(deck.mainboard_count());

        let is_legal = rule0_report.is_legal && color_identity_override_violations.is_empty();

        HostDeckValidationResult {
            player_id,
            is_legal,
            total_card_count,
            rule0_report,
            color_identity_override_violations,
            allowlisted_cards_used,
        }
    }

    /// Projects a single seat's authoritative deck and host validation result for `viewer`.
    ///
    /// - `viewer == Some(owner)` reveals the viewer's own decklist and diagnostics.
    /// - `viewer == None` represents a spectator (never owns any seat).
    /// - Under `HostValidationOnly`, non-owners receive zero commanders, zero decklist cards,
    ///   and zero diagnostic strings that could name hidden cards.
    /// - Under `RevealCommandersOnly`, non-owners receive only designated commander names
    ///   plus validation status and card count.
    /// - Under `FullOpenDecklists`, all viewers receive the full validated decklist.
    #[must_use]
    pub fn project_for_viewer(
        &self,
        deck: &DeckList,
        validation: &HostDeckValidationResult,
        viewer: Option<PlayerId>,
    ) -> ProjectedDecklistView {
        let is_self = viewer == Some(validation.player_id);
        let mask = decklist_projection_mask(self.privacy_mode, is_self);

        let visible_commanders = if mask.exposes_commanders() {
            Some(
                deck.commander
                    .iter()
                    .map(|entry| entry.name.clone())
                    .collect(),
            )
        } else {
            None
        };

        let visible_decklist = if mask.exposes_decklist_cards() {
            Some(deck.clone())
        } else {
            None
        };

        let validation_messages = if mask.exposes_validation_messages() {
            let mut msgs: Vec<String> = validation
                .rule0_report
                .diagnostics
                .iter()
                .filter(|diag| diag.severity == Rule0DiagnosticSeverity::Error)
                .map(|diag| diag.message.clone())
                .collect();
            msgs.extend(
                validation
                    .color_identity_override_violations
                    .iter()
                    .cloned(),
            );
            Some(msgs)
        } else {
            None
        };

        ProjectedDecklistView {
            player_id: validation.player_id,
            is_self,
            privacy_mode: self.privacy_mode,
            is_validated_legal: validation.is_legal,
            validation_error_count: validation.total_error_count(),
            total_card_count: validation.total_card_count,
            decklist_redacted: mask.is_redacted(),
            visible_commanders,
            visible_decklist,
            validation_messages,
        }
    }

    /// Projects every seated player's decklist view for `viewer`, sorted by [`PlayerId`].
    #[must_use]
    pub fn project_all_for_viewer(
        &self,
        entries: &[(&DeckList, &HostDeckValidationResult)],
        viewer: Option<PlayerId>,
    ) -> Vec<ProjectedDecklistView> {
        let mut views: Vec<ProjectedDecklistView> = entries
            .iter()
            .map(|(deck, validation)| self.project_for_viewer(deck, validation, viewer))
            .collect();
        views.sort_by_key(|view| view.player_id);
        views
    }
}

fn normalize_card_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

/// Bitmask model of decklist projection privacy used by formal Kani verification.
#[cfg(kani)]
#[must_use]
const fn model_exposed_decklist_bits(
    privacy_mode: DecklistPrivacyMode,
    is_owner: bool,
    commander_bits: u16,
    library_decklist_bits: u16,
) -> (u16, u16) {
    let mask = decklist_projection_mask(privacy_mode, is_owner);
    let exposed_commanders = if mask.exposes_commanders() {
        commander_bits
    } else {
        0
    };
    let exposed_library = if mask.exposes_decklist_cards() {
        library_decklist_bits
    } else {
        0
    };
    (exposed_commanders, exposed_library)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `SmartAutoPassNoLegalMoves` NEVER skips a seat with >= 1 legal action,
    /// and ALWAYS auto-passes when total legal actions across all zones equals zero.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_smart_auto_pass_never_skips_legal_action() {
        let seat_id: u32 = kani::any();
        let hand_legal: u32 = kani::any();
        let board_legal: u32 = kani::any();
        let other_zone_legal: u32 = kani::any();
        let stack_interrupted: bool = kani::any();

        let summary =
            SeatLegalActionSummary::new(hand_legal, board_legal).with_other_zones(other_zone_legal);
        let decision = evaluate_priority_decision(
            PlayerId(seat_id),
            AutoPassPolicy::SmartAutoPassNoLegalMoves,
            summary,
            stack_interrupted,
        );

        let has_any_legal_action = hand_legal > 0 || board_legal > 0 || other_zone_legal > 0;
        if has_any_legal_action {
            assert!(decision.holds_priority());
            assert!(!decision.is_auto_pass());
        } else {
            assert!(matches!(
                decision,
                PriorityDecision::AutoPass {
                    reason: PriorityPassReason::NoLegalActions,
                    ..
                }
            ));
        }
    }

    /// Proves that non-host `HostValidationOnly` projections NEVER expose opponent
    /// commanders, library/decklist cards, or card-naming validation messages.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_host_validation_only_never_exposes_opponent_decklist() {
        let viewer_seat: u32 = kani::any();
        let owner_seat: u32 = kani::any();
        let commander_bits: u16 = kani::any();
        let library_decklist_bits: u16 = kani::any();

        let is_owner = viewer_seat == owner_seat;
        let mask = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, is_owner);
        let (exposed_commanders, exposed_library) = model_exposed_decklist_bits(
            DecklistPrivacyMode::HostValidationOnly,
            is_owner,
            commander_bits,
            library_decklist_bits,
        );

        if !is_owner {
            assert!(mask.is_redacted());
            assert!(!mask.exposes_commanders());
            assert!(!mask.exposes_decklist_cards());
            assert!(!mask.exposes_validation_messages());
            assert!(exposed_commanders == 0);
            assert!(exposed_library == 0);
        } else {
            assert!(!mask.is_redacted());
            assert!(exposed_commanders == commander_bits);
            assert!(exposed_library == library_decklist_bits);
        }
    }
}
