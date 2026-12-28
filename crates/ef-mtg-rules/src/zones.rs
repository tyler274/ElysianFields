//! Core game zones and ordered zone containers (CR 400).
//!
//! Ante is intentionally excluded from [`ZoneKind`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId, ZoneId};
use crate::state::CounterKind;

/// Comprehensive Rules citation for tokens ceasing to exist outside the battlefield (CR 704.5d).
pub const RULE_TOKEN_EVAPORATION: &str = "CR 704.5d";

/// Comprehensive Rules citation for the legend rule SBA (CR 704.5j).
pub const RULE_LEGEND_RULE: &str = "CR 704.5j";

/// Comprehensive Rules citation for `+1/+1` and `-1/-1` counter annihilation (CR 704.5q).
pub const RULE_COUNTER_ANNIHILATION: &str = "CR 704.5q";

/// Standard game zone classification (CR 400.1, excluding Ante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    /// Player's library (top of library is the last element).
    Library,
    /// Player's hand.
    Hand,
    /// Shared battlefield zone.
    Battlefield,
    /// Player's graveyard.
    Graveyard,
    /// Shared LIFO stack zone.
    Stack,
    /// Shared exile zone.
    Exile,
    /// Shared command zone (CR 903.3, CR 408).
    Command,
}

impl fmt::Display for ZoneKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Library => "library",
            Self::Hand => "hand",
            Self::Battlefield => "battlefield",
            Self::Graveyard => "graveyard",
            Self::Stack => "stack",
            Self::Exile => "exile",
            Self::Command => "command",
        };
        f.write_str(label)
    }
}

/// Ordered container of [`ObjectId`]s belonging to a specific zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneContents {
    id: ZoneId,
    kind: ZoneKind,
    owner: Option<PlayerId>,
    objects: Vec<ObjectId>,
}

impl ZoneContents {
    /// Creates an empty zone container.
    #[must_use]
    pub fn new(id: ZoneId, kind: ZoneKind, owner: Option<PlayerId>) -> Self {
        Self {
            id,
            kind,
            owner,
            objects: Vec::new(),
        }
    }

    /// Unique identifier for this zone instance.
    #[must_use]
    pub const fn id(&self) -> ZoneId {
        self.id
    }

    /// Classification of this zone.
    #[must_use]
    pub const fn kind(&self) -> ZoneKind {
        self.kind
    }

    /// Owning player for per-player zones (`None` for shared zones).
    #[must_use]
    pub const fn owner(&self) -> Option<PlayerId> {
        self.owner
    }

    /// Ordered slice of objects currently in this zone.
    #[must_use]
    pub fn objects(&self) -> &[ObjectId] {
        &self.objects
    }

    /// Number of objects in this zone.
    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Returns `true` when the zone contains no objects.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Returns `true` if `object_id` is currently in this zone.
    #[must_use]
    pub fn contains(&self, object_id: ObjectId) -> bool {
        self.objects.contains(&object_id)
    }

    /// Places `object_id` at the top (end) of the zone.
    pub fn push_top(&mut self, object_id: ObjectId) {
        self.objects.push(object_id);
    }

    /// Removes and returns the top (last) object in the zone.
    pub fn pop_top(&mut self) -> Option<ObjectId> {
        self.objects.pop()
    }

    /// Places `object_id` at the bottom (index 0) of the zone.
    pub fn push_bottom(&mut self, object_id: ObjectId) {
        self.objects.insert(0, object_id);
    }

    /// Removes the first occurrence of `object_id`, preserving relative order.
    pub fn remove(&mut self, object_id: ObjectId) -> Option<ObjectId> {
        let pos = self.objects.iter().position(|&id| id == object_id)?;
        Some(self.objects.remove(pos))
    }

    /// Iterates objects from top (last) to bottom (first).
    pub fn iter_top_down(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.objects.iter().rev().copied()
    }
}

/// Typed validation errors for zone-level CR 704 state-based action helpers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum ZoneSbaError {
    /// Legend rule selection received an empty duplicate set.
    #[error("legend rule requires a non-empty set of permanents")]
    EmptyLegendGroup,
    /// Chosen surviving legendary permanent was not present in the duplicate group.
    #[error(
        "legend rule survivor {chosen} is not among permanents controlled by {controller} named {name}"
    )]
    InvalidLegendSurvivor {
        /// Controller choosing the survivor.
        controller: PlayerId,
        /// Shared legendary permanent name.
        name: String,
        /// Invalid survivor object ID supplied by the caller.
        chosen: ObjectId,
    },
}

/// Result of enforcing CR 704.5d token evaporation against a single [`ZoneContents`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenEvaporationOutcome {
    /// Zone evaluated for token evaporation.
    pub zone_id: ZoneId,
    /// Kind of zone evaluated.
    pub zone_kind: ZoneKind,
    /// Tokens removed because the zone was not the battlefield.
    pub evaporated: Vec<ObjectId>,
    /// Tokens retained untouched because the zone was the battlefield.
    pub preserved_on_battlefield: Vec<ObjectId>,
    /// Comprehensive Rules citation (`"CR 704.5d"`).
    pub rule: &'static str,
}

/// Enforces CR 704.5d on a single zone: removes any object in `token_ids` when the zone is
/// NOT [`ZoneKind::Battlefield`], and never evaporates tokens on the battlefield.
pub fn evaporate_tokens_in_zone(
    zone: &mut ZoneContents,
    token_ids: &BTreeSet<ObjectId>,
) -> TokenEvaporationOutcome {
    let zone_id = zone.id();
    let zone_kind = zone.kind();
    let mut evaporated = Vec::new();
    let mut preserved_on_battlefield = Vec::new();

    if !token_ids.is_empty() {
        if zone_kind == ZoneKind::Battlefield {
            for &object_id in &zone.objects {
                if token_ids.contains(&object_id) {
                    preserved_on_battlefield.push(object_id);
                }
            }
        } else {
            let mut retained = Vec::with_capacity(zone.objects.len());
            for &object_id in &zone.objects {
                if token_ids.contains(&object_id) {
                    evaporated.push(object_id);
                } else {
                    retained.push(object_id);
                }
            }
            zone.objects = retained;
        }
    }

    TokenEvaporationOutcome {
        zone_id,
        zone_kind,
        evaporated,
        preserved_on_battlefield,
        rule: RULE_TOKEN_EVAPORATION,
    }
}

/// Result of resolving a CR 704.5j legend rule duplicate group with an explicit survivor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendRuleSelectionOutcome {
    /// Controller making the legend rule choice.
    pub controller: PlayerId,
    /// Shared legendary permanent name.
    pub name: String,
    /// Surviving permanent explicitly chosen by the controller.
    pub kept_survivor: ObjectId,
    /// Other duplicate permanents moved to graveyard as a state-based action.
    pub sent_to_graveyard: Vec<ObjectId>,
    /// Comprehensive Rules citation (`"CR 704.5j"`).
    pub rule: &'static str,
}

/// Resolves a CR 704.5j legend rule duplicate group strictly according to `chosen_survivor`.
///
/// Deduplicates `duplicates` deterministically, rejects an empty group or a survivor not in
/// `duplicates`, and returns all non-surviving duplicates in ascending [`ObjectId`] order.
pub fn select_legend_rule_survivor(
    controller: PlayerId,
    name: impl Into<String>,
    duplicates: &[ObjectId],
    chosen_survivor: ObjectId,
) -> Result<LegendRuleSelectionOutcome, ZoneSbaError> {
    let name = name.into();
    let unique: BTreeSet<ObjectId> = duplicates.iter().copied().collect();
    if unique.is_empty() {
        return Err(ZoneSbaError::EmptyLegendGroup);
    }
    if !unique.contains(&chosen_survivor) {
        return Err(ZoneSbaError::InvalidLegendSurvivor {
            controller,
            name,
            chosen: chosen_survivor,
        });
    }
    let sent_to_graveyard = unique
        .into_iter()
        .filter(|&id| id != chosen_survivor)
        .collect();

    Ok(LegendRuleSelectionOutcome {
        controller,
        name,
        kept_survivor: chosen_survivor,
        sent_to_graveyard,
        rule: RULE_LEGEND_RULE,
    })
}

/// Result of CR 704.5q `+1/+1` and `-1/-1` counter annihilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterAnnihilationOutcome {
    /// Remaining `+1/+1` counters after annihilation.
    pub remaining_plus_one: u32,
    /// Remaining `-1/-1` counters after annihilation.
    pub remaining_minus_one: u32,
    /// Number of counter pairs removed (`min(plus, minus)`).
    pub annihilated_pairs: u32,
    /// Comprehensive Rules citation (`"CR 704.5q"`).
    pub rule: &'static str,
}

/// Computes CR 704.5q annihilation of `+1/+1` and `-1/-1` counters without overflow.
#[must_use]
pub const fn annihilate_plus_minus_counters(
    plus_one_plus_one: u32,
    minus_one_minus_one: u32,
) -> CounterAnnihilationOutcome {
    let annihilated_pairs = if plus_one_plus_one < minus_one_minus_one {
        plus_one_plus_one
    } else {
        minus_one_minus_one
    };
    CounterAnnihilationOutcome {
        remaining_plus_one: plus_one_plus_one - annihilated_pairs,
        remaining_minus_one: minus_one_minus_one - annihilated_pairs,
        annihilated_pairs,
        rule: RULE_COUNTER_ANNIHILATION,
    }
}

/// Applies CR 704.5q `+1/+1` and `-1/-1` counter annihilation directly to a permanent's
/// counter map, removing any annihilated counter key whose count reaches zero.
pub fn apply_counter_annihilation(
    counters: &mut BTreeMap<CounterKind, u32>,
) -> CounterAnnihilationOutcome {
    let plus = counters
        .get(&CounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = counters
        .get(&CounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let outcome = annihilate_plus_minus_counters(plus, minus);
    if outcome.remaining_plus_one == 0 {
        let _ = counters.remove(&CounterKind::PlusOnePlusOne);
    } else {
        let _ = counters.insert(CounterKind::PlusOnePlusOne, outcome.remaining_plus_one);
    }
    if outcome.remaining_minus_one == 0 {
        let _ = counters.remove(&CounterKind::MinusOneMinusOne);
    } else {
        let _ = counters.insert(CounterKind::MinusOneMinusOne, outcome.remaining_minus_one);
    }
    outcome
}

/// Comprehensive Rules citation for Equipment attachment rules (CR 301.5).
pub const RULE_EQUIPMENT_ATTACH: &str = "CR 301.5";

/// Comprehensive Rules citation for Aura attachment rules (CR 303.4).
pub const RULE_AURA_ATTACH: &str = "CR 303.4";

/// Classification of attachable permanent subtypes (CR 301.5, CR 303.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    /// Enchantment - Aura (moves to graveyard when unattached illegally).
    Aura,
    /// Artifact - Equipment (remains unattached on the battlefield when illegal).
    Equipment,
    /// Artifact - Fortification attached to a land.
    Fortification,
}

/// Single authoritative attachment relationship (`attachment -> host`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AttachmentRecord {
    /// Aura, Equipment, or Fortification object ID.
    pub attachment_id: ObjectId,
    /// Host permanent object ID currently attached to.
    pub host_id: ObjectId,
    /// Attachment subtype governing legality and SBA cleanup.
    pub kind: AttachmentKind,
}

/// Errors emitted when updating [`AttachmentRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum AttachmentError {
    /// A permanent cannot be attached to itself (CR 301.5c / CR 303.4f).
    #[error("permanent {object_id} cannot attach to itself")]
    SelfAttachment {
        /// Object ID attempted as both attachment and host.
        object_id: ObjectId,
    },
}

/// Reason an attachment must be removed during CR 704.5m / CR 704.5n SBA evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentUnattachReason {
    /// The attachment permanent itself is no longer on the battlefield.
    MissingAttachment,
    /// The host permanent is no longer on the battlefield.
    MissingHost,
    /// An Equipment is attached to a non-creature permanent (CR 704.5n).
    HostNotCreature,
    /// The host permanent phased out (CR 702.26b).
    HostPhasedOut,
    /// The host permanent has protection from this attachment (CR 702.16c/d).
    HostHasProtection,
}

/// State-based unattach event discovered by [`AttachmentRegistry::check_illegal_attachments`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UnattachSba {
    /// Attachment object ID to detach.
    pub attachment_id: ObjectId,
    /// Former host permanent object ID.
    pub former_host_id: ObjectId,
    /// Subtype of the attachment.
    pub kind: AttachmentKind,
    /// Rule-backed reason detachment is required.
    pub reason: AttachmentUnattachReason,
    /// `true` when an illegally attached Aura must be put into its owner's graveyard (CR 704.5m).
    pub move_aura_to_graveyard: bool,
}

/// Deterministic registry tracking CR 301.5 / CR 303.4 permanent attachments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRegistry {
    by_attachment: BTreeMap<ObjectId, AttachmentRecord>,
}

impl AttachmentRegistry {
    /// Creates an empty attachment registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active attachment links.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_attachment.len()
    }

    /// Returns `true` when no attachments are currently tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_attachment.is_empty()
    }

    /// Attaches `attachment_id` to `host_id`, replacing any prior link for `attachment_id`.
    pub fn attach(
        &mut self,
        attachment_id: ObjectId,
        host_id: ObjectId,
        kind: AttachmentKind,
    ) -> Result<(), AttachmentError> {
        if attachment_id == host_id {
            return Err(AttachmentError::SelfAttachment {
                object_id: attachment_id,
            });
        }
        let _ = self.by_attachment.insert(
            attachment_id,
            AttachmentRecord {
                attachment_id,
                host_id,
                kind,
            },
        );
        Ok(())
    }

    /// Detaches `attachment_id` and returns its prior record, if present.
    pub fn unattach(&mut self, attachment_id: ObjectId) -> Option<AttachmentRecord> {
        self.by_attachment.remove(&attachment_id)
    }

    /// Returns the host permanent currently attached to `attachment_id`, if any.
    #[must_use]
    pub fn host_of(&self, attachment_id: ObjectId) -> Option<ObjectId> {
        self.by_attachment
            .get(&attachment_id)
            .map(|rec| rec.host_id)
    }

    /// Returns `true` iff `attachment_id` is currently attached to `host_id`.
    #[must_use]
    pub fn is_attached_to(&self, attachment_id: ObjectId, host_id: ObjectId) -> bool {
        self.host_of(attachment_id) == Some(host_id)
    }

    /// Returns all object IDs currently attached to `host_id` in ascending [`ObjectId`] order.
    #[must_use]
    pub fn attachments_on(&self, host_id: ObjectId) -> Vec<ObjectId> {
        self.by_attachment
            .values()
            .filter(|rec| rec.host_id == host_id)
            .map(|rec| rec.attachment_id)
            .collect()
    }

    /// Detects illegal attachment links requiring SBA detachment or Aura graveyard cleanup.
    #[must_use]
    pub fn check_illegal_attachments(
        &self,
        present_attachments: &BTreeSet<ObjectId>,
        valid_hosts: &BTreeSet<ObjectId>,
        creature_hosts: &BTreeSet<ObjectId>,
        phased_out_hosts: &BTreeSet<ObjectId>,
        protected_attachments: &BTreeSet<ObjectId>,
    ) -> Vec<UnattachSba> {
        let mut sbas = Vec::new();
        for rec in self.by_attachment.values() {
            let reason = if !present_attachments.contains(&rec.attachment_id) {
                Some(AttachmentUnattachReason::MissingAttachment)
            } else if !valid_hosts.contains(&rec.host_id) {
                Some(AttachmentUnattachReason::MissingHost)
            } else if phased_out_hosts.contains(&rec.host_id) {
                Some(AttachmentUnattachReason::HostPhasedOut)
            } else if protected_attachments.contains(&rec.attachment_id) {
                Some(AttachmentUnattachReason::HostHasProtection)
            } else if rec.kind == AttachmentKind::Equipment
                && !creature_hosts.contains(&rec.host_id)
            {
                Some(AttachmentUnattachReason::HostNotCreature)
            } else {
                None
            };

            if let Some(reason) = reason {
                let move_aura_to_graveyard = rec.kind == AttachmentKind::Aura
                    && !matches!(
                        reason,
                        AttachmentUnattachReason::MissingAttachment
                            | AttachmentUnattachReason::HostPhasedOut
                    );
                sbas.push(UnattachSba {
                    attachment_id: rec.attachment_id,
                    former_host_id: rec.host_id,
                    kind: rec.kind,
                    reason,
                    move_aura_to_graveyard,
                });
            }
        }
        sbas
    }

    /// Removes detached links from this registry and returns Aura object IDs that must
    /// move to their owners' graveyards as CR 704.5m state-based actions.
    pub fn apply_unattach_sbas(&mut self, sbas: &[UnattachSba]) -> Vec<ObjectId> {
        let mut auras_to_graveyard = Vec::new();
        for sba in sbas {
            let _ = self.by_attachment.remove(&sba.attachment_id);
            if sba.move_aura_to_graveyard {
                auras_to_graveyard.push(sba.attachment_id);
            }
        }
        auras_to_graveyard
    }
}
