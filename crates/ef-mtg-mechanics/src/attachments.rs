//! Auras, Equipment, and Fortifications: equip validation, detachment, and SBAs
//! (CR 301.5, CR 301.6, CR 702.6a, CR 704.5m, CR 704.5n, CR 704.5p).

use std::collections::BTreeMap;

use ef_mtg_rules::{ManaCost, ManaPool, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::error::{MechanicError, SorceryTimingContext};

/// Comprehensive Rules citation for unattached/illegal Aura SBA.
pub const RULE_AURA_SBA: &str = "CR 704.5m";
/// Comprehensive Rules citation for illegal Equipment detachment SBA.
pub const RULE_EQUIPMENT_SBA: &str = "CR 704.5n";
/// Comprehensive Rules citation for illegal Fortification detachment SBA.
pub const RULE_FORTIFICATION_SBA: &str = "CR 704.5p";

/// Attachment subtype classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    /// Aura enchantment (put into graveyard if unattached or illegally attached, CR 704.5m).
    Aura,
    /// Equipment artifact (stays on battlefield unattached, CR 704.5n).
    Equipment,
    /// Fortification artifact (stays on battlefield unattached, CR 704.5p).
    Fortification,
}

/// Primary permanent type classification for attachment host validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    /// Creature permanent (valid Equipment host, CR 301.5).
    Creature,
    /// Land permanent (valid Fortification host, CR 301.6).
    Land,
    /// Other non-creature, non-land permanent.
    Other,
}

/// Battlefield snapshot of a permanent that an attachment may be attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSnapshot {
    /// Host permanent object identifier.
    pub object_id: ObjectId,
    /// Controller of the host permanent.
    pub controller: PlayerId,
    /// Primary type classification for Equipment/Fortification legality.
    pub kind: HostKind,
    /// Whether this host satisfies an Aura's enchant restriction.
    pub legal_for_aura: bool,
}

/// Authoritative attachment state on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentState {
    /// Attachment permanent object identifier.
    pub object_id: ObjectId,
    /// Subtype classification (Aura, Equipment, or Fortification).
    pub kind: AttachmentKind,
    /// Controller of the attachment.
    pub controller: PlayerId,
    /// Permanent this attachment is currently attached to, if any.
    pub attached_to: Option<ObjectId>,
    /// Optional mana cost for the equip activated ability (Equipment only).
    pub equip_cost: Option<ManaCost>,
}

/// State-based action emitted for attachments (CR 704.5m, CR 704.5n, CR 704.5p).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentSbaAction {
    /// CR 704.5m: unattached or illegally attached Aura is put into its owner's graveyard.
    PutAuraIntoGraveyard {
        /// Aura object identifier.
        object_id: ObjectId,
        /// Controller of the Aura.
        controller: PlayerId,
        /// Rule citation (`CR 704.5m`).
        rule: String,
    },
    /// CR 704.5n: illegally attached Equipment becomes unattached and stays on the battlefield.
    UnattachEquipment {
        /// Equipment object identifier.
        object_id: ObjectId,
        /// Host permanent that became illegal or departed.
        previous_host: ObjectId,
        /// Rule citation (`CR 704.5n`).
        rule: String,
    },
    /// CR 704.5p: illegally attached Fortification becomes unattached and stays on the battlefield.
    UnattachFortification {
        /// Fortification object identifier.
        object_id: ObjectId,
        /// Host permanent that became illegal or departed.
        previous_host: ObjectId,
        /// Rule citation (`CR 704.5p`).
        rule: String,
    },
}

/// Validates an equip ability activation (CR 702.6a).
///
/// Enforces:
/// 1. Attachment is an Equipment controlled by `activator`.
/// 2. Sorcery-speed timing (active player, main phase, empty stack).
/// 3. Target is a creature controlled by `activator`.
/// 4. Equip mana cost is payable from `pool`.
///
/// Returns the updated [`ManaPool`] after paying the equip cost (without mutating the input).
pub fn validate_equip_activation(
    attachment: &AttachmentState,
    activator: PlayerId,
    target: &HostSnapshot,
    timing: SorceryTimingContext,
    pool: &ManaPool,
) -> Result<ManaPool, MechanicError> {
    if attachment.kind != AttachmentKind::Equipment {
        return Err(MechanicError::NotEquipment {
            object_id: attachment.object_id,
            actual: attachment.kind,
        });
    }
    if attachment.controller != activator {
        return Err(MechanicError::NotController {
            object_id: attachment.object_id,
            expected: attachment.controller,
            actual: activator,
        });
    }
    if !timing.is_sorcery_speed_for(activator) {
        return Err(MechanicError::NotSorcerySpeed {
            active_player: timing.active_player,
            phase: timing.phase,
            stack_empty: timing.stack_empty,
        });
    }
    if target.object_id == attachment.object_id {
        return Err(MechanicError::InvalidEquipTarget {
            attachment_id: attachment.object_id,
            target_id: target.object_id,
            reason: "equipment cannot attach to itself (CR 301.5c)".to_owned(),
        });
    }
    if target.kind != HostKind::Creature {
        return Err(MechanicError::InvalidEquipTarget {
            attachment_id: attachment.object_id,
            target_id: target.object_id,
            reason: "target must be a creature".to_owned(),
        });
    }
    if target.controller != activator {
        return Err(MechanicError::InvalidEquipTarget {
            attachment_id: attachment.object_id,
            target_id: target.object_id,
            reason: format!(
                "target is controlled by {}, not activator {}",
                target.controller, activator
            ),
        });
    }
    let cost = attachment
        .equip_cost
        .as_ref()
        .ok_or(MechanicError::MissingEquipCost {
            object_id: attachment.object_id,
        })?;

    let mut remaining = *pool;
    remaining
        .spend_cost(cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("equip {}", attachment.object_id),
            reason: err.to_string(),
        })?;
    Ok(remaining)
}

/// Detaches every attachment currently attached to `departed_host` and returns their IDs.
pub fn detach_on_host_departure(
    attachments: &mut [AttachmentState],
    departed_host: ObjectId,
) -> Vec<ObjectId> {
    let mut detached = Vec::new();
    for attachment in attachments {
        if attachment.attached_to == Some(departed_host) {
            attachment.attached_to = None;
            detached.push(attachment.object_id);
        }
    }
    detached
}

/// Checks attachment state-based actions (`CR 704.5m`, `CR 704.5n`, `CR 704.5p`).
///
/// Unattached or illegally attached Auras go to the graveyard. Unattached Equipment and
/// Fortifications remain safely on the battlefield; illegally attached ones become unattached.
#[must_use]
pub fn check_attachment_sba(
    attachments: &[AttachmentState],
    hosts: &[HostSnapshot],
) -> Vec<AttachmentSbaAction> {
    let host_map: BTreeMap<ObjectId, &HostSnapshot> =
        hosts.iter().map(|h| (h.object_id, h)).collect();

    let mut actions = Vec::new();
    for attachment in attachments {
        match attachment.kind {
            AttachmentKind::Aura => {
                let is_legal = attachment
                    .attached_to
                    .and_then(|host_id| host_map.get(&host_id))
                    .is_some_and(|host| host.legal_for_aura);
                if !is_legal {
                    actions.push(AttachmentSbaAction::PutAuraIntoGraveyard {
                        object_id: attachment.object_id,
                        controller: attachment.controller,
                        rule: RULE_AURA_SBA.to_owned(),
                    });
                }
            }
            AttachmentKind::Equipment => {
                if let Some(host_id) = attachment.attached_to {
                    let is_legal = host_map
                        .get(&host_id)
                        .is_some_and(|host| host.kind == HostKind::Creature);
                    if !is_legal {
                        actions.push(AttachmentSbaAction::UnattachEquipment {
                            object_id: attachment.object_id,
                            previous_host: host_id,
                            rule: RULE_EQUIPMENT_SBA.to_owned(),
                        });
                    }
                }
            }
            AttachmentKind::Fortification => {
                if let Some(host_id) = attachment.attached_to {
                    let is_legal = host_map
                        .get(&host_id)
                        .is_some_and(|host| host.kind == HostKind::Land);
                    if !is_legal {
                        actions.push(AttachmentSbaAction::UnattachFortification {
                            object_id: attachment.object_id,
                            previous_host: host_id,
                            rule: RULE_FORTIFICATION_SBA.to_owned(),
                        });
                    }
                }
            }
        }
    }
    actions
}
