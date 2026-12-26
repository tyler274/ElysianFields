//! Fog-of-war per-seat redaction and automated zero-leak auditing.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{RedactedAllegianceView, RedactedPvPvEView, SuspicionTier};
use serde::{Deserialize, Serialize};

use crate::audio::{AudioShiftCue, MusicPhase};
use crate::contracts::DefectionContract;
use crate::director::{DirectorPhase, VoteResolution};

/// Seat-safe projection of a single player inside [`DirectorRedactedView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorSeatView {
    /// Player identifier.
    pub player_id: PlayerId,
    /// Whether this seat is currently alive.
    pub alive: bool,
    /// Coarse suspicion bucket visible to the entire table (never leaks exact covert value).
    pub suspicion_tier: SuspicionTier,
    /// Exact suspicion integer score — strictly `None` for other seats prior to reveal.
    pub exact_suspicion: Option<u8>,
    /// Publicly revealed traitor flag — strictly `false` prior to betrayal reveal.
    pub is_revealed_traitor: bool,
    /// Viewer's private knowledge of their own role — strictly `None` for every other seat.
    pub self_role_known: Option<bool>,
    /// Current personal gold balance.
    pub personal_gold: u32,
    /// Active public bounty pool on this seat's head.
    pub bounty_value: u32,
    /// Remaining personal HP.
    pub hp: i32,
    /// Cumulative boss damage dealt by this seat.
    pub damage_dealt_to_boss: u32,
    /// True if this seat has been penalized/ejected by an emergency vote.
    pub vote_ejected: bool,
}

/// Complete fog-of-war raid snapshot safe to transmit to `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorRedactedView {
    /// Seat receiving this redacted snapshot.
    pub viewer: PlayerId,
    /// Current director lifecycle phase.
    pub phase: DirectorPhase,
    /// Current music/audio stem phase.
    pub music_phase: MusicPhase,
    /// Current raid turn counter.
    pub turn: u32,
    /// Current raid boss HP.
    pub boss_hp: i32,
    /// Maximum raid boss HP.
    pub boss_max_hp: u32,
    /// Public shared team vault gold.
    pub team_vault_gold: u32,
    /// Public bounty escrow pool.
    pub bounty_escrow_gold: u32,
    /// Table chaos meter increased by failed or false emergency votes.
    pub chaos_meter: u32,
    /// Publicly revealed traitor seat — strictly `None` before reveal.
    pub revealed_traitor: Option<PlayerId>,
    /// Private hidden defection contract — strictly `None` for non-traitor viewers prior to reveal.
    pub private_contract: Option<DefectionContract>,
    /// Private objective status notes — strictly empty for non-traitor viewers prior to reveal.
    pub private_objective_notes: Vec<String>,
    /// Per-seat redacted projections keyed deterministically by `PlayerId`.
    pub seats: BTreeMap<PlayerId, DirectorSeatView>,
    /// Nested `ef-roguelike-pvpve` seat-redacted fog-of-war view.
    pub pvpve_projection: RedactedPvPvEView,
    /// Ordered history of emitted music/audio shift cues.
    pub emitted_audio_cues: Vec<AudioShiftCue>,
    /// Ordered history of resolved emergency votes.
    pub vote_history: Vec<VoteResolution>,
    /// Total conserved gold across all seats, vault, and escrow.
    pub economy_ledger_total: u64,
}

/// Typed violation returned by [`audit_view_zero_leak`] when any secret leaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionViolation {
    /// Viewer seat that received leaked information.
    pub viewer: PlayerId,
    /// Machine-readable violation category.
    pub code: String,
    /// Human-readable description of the leak.
    pub detail: String,
}

/// Audits a single [`DirectorRedactedView`] (including its serialized JSON bytes) for any
/// leak of traitor identity, secret contract ID, secret token, or exact covert suspicion.
#[must_use]
pub fn audit_view_zero_leak(
    view: &DirectorRedactedView,
    authoritative_traitor: PlayerId,
    secret_contract_id: &str,
    secret_token: &str,
    is_revealed: bool,
) -> Vec<RedactionViolation> {
    let mut violations = Vec::new();
    let is_terminal = matches!(view.phase, DirectorPhase::Settled(_));

    // Only enforce hidden-role redaction while the traitor is unrevealed and raid is active.
    if !is_revealed && !is_terminal {
        if view.revealed_traitor.is_some() {
            violations.push(RedactionViolation {
                viewer: view.viewer,
                code: "traitor_identity_leaked".to_owned(),
                detail: "revealed_traitor populated before reveal".to_owned(),
            });
        }

        for (&seat_id, seat_view) in &view.seats {
            if seat_view.is_revealed_traitor {
                violations.push(RedactionViolation {
                    viewer: view.viewer,
                    code: "seat_traitor_flag_leaked".to_owned(),
                    detail: format!(
                        "seat {} exposed is_revealed_traitor before reveal",
                        seat_id.0
                    ),
                });
            }
            if seat_id != view.viewer {
                if seat_view.exact_suspicion.is_some() {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "exact_suspicion_leaked".to_owned(),
                        detail: format!("seat {} exact suspicion exposed to viewer", seat_id.0),
                    });
                }
                if seat_view.self_role_known.is_some() {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "other_role_flag_leaked".to_owned(),
                        detail: format!(
                            "seat {} self_role_known exposed to another viewer",
                            seat_id.0
                        ),
                    });
                }
            }
        }

        if view.viewer != authoritative_traitor {
            if view.private_contract.is_some() {
                violations.push(RedactionViolation {
                    viewer: view.viewer,
                    code: "private_contract_leaked".to_owned(),
                    detail: "non-traitor received private_contract before reveal".to_owned(),
                });
            }
            if !view.private_objective_notes.is_empty() {
                violations.push(RedactionViolation {
                    viewer: view.viewer,
                    code: "private_notes_leaked".to_owned(),
                    detail: "non-traitor received private_objective_notes before reveal".to_owned(),
                });
            }
            for (&seat_id, alleged) in &view.pvpve_projection.seats {
                if matches!(alleged, RedactedAllegianceView::SelfCovertRaccoon { .. }) {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "pvpve_covert_variant_leaked".to_owned(),
                        detail: format!(
                            "nested pvpve_projection exposed SelfCovertRaccoon for seat {}",
                            seat_id.0
                        ),
                    });
                }
            }

            if let Ok(json) = serde_json::to_string(view) {
                if !secret_contract_id.is_empty() && json.contains(secret_contract_id) {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "json_contract_id_leaked".to_owned(),
                        detail: "serialized view contains secret contract_id".to_owned(),
                    });
                }
                if !secret_token.is_empty() && json.contains(secret_token) {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "json_secret_token_leaked".to_owned(),
                        detail: "serialized view contains secret betrayal token".to_owned(),
                    });
                }
                if json.contains("self_covert_raccoon") {
                    violations.push(RedactionViolation {
                        viewer: view.viewer,
                        code: "json_covert_tag_leaked".to_owned(),
                        detail: "serialized view contains self_covert_raccoon tag".to_owned(),
                    });
                }
            }
        }
    }

    // Secret token must NEVER appear in ANY viewer's serialized view, even post-reveal or to traitor.
    if let Ok(json) = serde_json::to_string(view)
        && !secret_token.is_empty()
        && json.contains(secret_token)
    {
        violations.push(RedactionViolation {
            viewer: view.viewer,
            code: "secret_token_exposed".to_owned(),
            detail: "secret betrayal token must never serialize into client views".to_owned(),
        });
    }

    violations
}
