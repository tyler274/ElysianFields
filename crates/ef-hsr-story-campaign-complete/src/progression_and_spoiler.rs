//! Strict chapter/book-indexed Spoiler Firewall progression engine,
//! linear unlock chain, boss-encounter gating, and deterministic replayability.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_core::spoiler_norm::{contains_gated_spoiler, normalize_spoiler_scan_key};
use ef_stage3d_theater_player::volume_book_ordinal;
use serde::{Deserialize, Serialize};

use crate::CampaignCompleteError;
use crate::campaign_catalog::{CampaignCatalog, CampaignVolumeSpec, PlanarCardRef, VolumeKind};

/// Precomputed FNV-1a 64-bit digest of the restricted late-version v4.x entity alias.
///
/// Stored solely as a one-way hash so early-volume code and comments never embed the
/// restricted literal token.
pub const LATE_V4_FORBIDDEN_ALIAS_HASH: u64 = 0x7fe0_536e_9163_3bb8;

/// Computes the case-insensitive 64-bit FNV-1a digest of an ASCII-lowercased string.
#[must_use]
pub fn fnv1a_lower_str(text: &str) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS_64;
    for byte in text.bytes() {
        let lower = byte.to_ascii_lowercase();
        hash = fnv1a_64_update(hash, &[lower]);
    }
    hash
}

/// Checks whether any normalized word, confusable-folded scan key, or underscore-joined
/// identifier segment in `text` matches a hash inside `forbidden_hashes` or the canonical
/// `ef_core::spoiler_norm` gated v4.x entity check.
#[must_use]
pub fn contains_forbidden_token_hash(text: &str, forbidden_hashes: &[u64]) -> bool {
    if forbidden_hashes.is_empty() {
        return false;
    }

    if forbidden_hashes.contains(&LATE_V4_FORBIDDEN_ALIAS_HASH) && contains_gated_spoiler(text, 0) {
        return true;
    }

    // Check full underscore/alphanumeric identifiers (catches generic fixture tokens like
    // `late_arc_secret_alias` embedded in sentences).
    for segment in text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')) {
        if !segment.is_empty() && forbidden_hashes.contains(&fnv1a_lower_str(segment)) {
            return true;
        }
    }

    // Check individual alphanumeric words (catches punctuation-adjacent single tokens).
    for token in text.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if !token.is_empty() && forbidden_hashes.contains(&fnv1a_lower_str(token)) {
            return true;
        }
    }

    // Also compare confusable-folded scan key for non-ASCII homoglyph obfuscations.
    let folded = normalize_spoiler_scan_key(text);
    !folded.is_empty() && forbidden_hashes.contains(&fnv1a_lower_str(&folded))
}

/// Verifies that a volume's reader-facing metadata contains zero restricted late-version
/// entity aliases whenever `volume.spoiler_tier <= 4` (Books 1-4B and early novellas).
///
/// # Errors
/// Returns [`CampaignCompleteError::SpoilerAliasLeak`] on the first offending field.
pub fn check_volume_metadata_spoiler_safe(
    volume: &CampaignVolumeSpec,
    extra_forbidden_hashes: &[u64],
) -> Result<(), CampaignCompleteError> {
    if !volume.is_early_spoiler_firewalled() {
        return Ok(());
    }

    let mut hashes = Vec::with_capacity(1 + extra_forbidden_hashes.len());
    hashes.push(LATE_V4_FORBIDDEN_ALIAS_HASH);
    hashes.extend_from_slice(extra_forbidden_hashes);

    for (field, value) in [
        ("volume_id", volume.volume_id.as_str()),
        ("title", volume.title.as_str()),
        ("synopsis", volume.synopsis.as_str()),
        ("boss_name", volume.boss_name.as_str()),
    ] {
        if contains_forbidden_token_hash(value, &hashes) {
            return Err(CampaignCompleteError::SpoilerAliasLeak {
                volume_id: volume.volume_id.clone(),
                field: field.to_owned(),
            });
        }
    }

    for act in &volume.acts {
        if contains_forbidden_token_hash(&act.act_id, &hashes) {
            return Err(CampaignCompleteError::SpoilerAliasLeak {
                volume_id: volume.volume_id.clone(),
                field: format!("act:{}:act_id", act.act_id),
            });
        }
        if contains_forbidden_token_hash(&act.title, &hashes) {
            return Err(CampaignCompleteError::SpoilerAliasLeak {
                volume_id: volume.volume_id.clone(),
                field: format!("act:{}:title", act.act_id),
            });
        }
        if let Some(boss_name) = &act.boss_name
            && contains_forbidden_token_hash(boss_name, &hashes)
        {
            return Err(CampaignCompleteError::SpoilerAliasLeak {
                volume_id: volume.volume_id.clone(),
                field: format!("act:{}:boss_name", act.act_id),
            });
        }
        for speaker in &act.speaker_cast {
            if contains_forbidden_token_hash(speaker, &hashes) {
                return Err(CampaignCompleteError::SpoilerAliasLeak {
                    volume_id: volume.volume_id.clone(),
                    field: format!("act:{}:speaker_cast", act.act_id),
                });
            }
        }
    }

    Ok(())
}

/// Enforces chapter/book Spoiler Firewall gating on planar card lookups.
///
/// # Errors
/// Returns [`CampaignCompleteError::UnknownCard`] or [`CampaignCompleteError::SpoilerCardLocked`].
pub fn check_card_access_for_book<'a>(
    catalog: &'a CampaignCatalog,
    card_id: &str,
    max_unlocked_book: u32,
) -> Result<&'a PlanarCardRef, CampaignCompleteError> {
    let Some(card) = catalog.find_card(card_id) else {
        return Err(CampaignCompleteError::UnknownCard {
            card_id: card_id.to_owned(),
        });
    };
    if card.spoiler_book_gate > max_unlocked_book {
        return Err(CampaignCompleteError::SpoilerCardLocked {
            card_id: card.card_id.clone(),
            required_book: card.spoiler_book_gate,
            max_unlocked_book,
        });
    }
    Ok(card)
}

/// Outcome returned when completing a stage-play act for the first time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActCompletionOutcome {
    /// Completed act identifier.
    pub act_id: String,
    /// Owning volume identifier.
    pub volume_id: String,
    /// `true` if this act was the volume's finale boss act.
    pub boss_defeated: bool,
    /// `true` if completing this act completed the owning volume.
    pub volume_completed: bool,
    /// New volume IDs unlocked as a direct result of completing this act.
    pub newly_unlocked_volumes: Vec<String>,
    /// XP awarded for this completion (`0` on repeat calls via [`CampaignProgressionState::replay_act`]).
    pub xp_awarded: u32,
    /// Updated `max_unlocked_book` ordinal.
    pub max_unlocked_book: u32,
}

/// Spoiler-safe snapshot of a single volume's progression state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeAccessReport {
    /// Volume identifier.
    pub volume_id: String,
    /// Book ordinal (`1..=5`).
    pub book_ordinal: u32,
    /// Spoiler firewall tier (`1..=5`).
    pub spoiler_tier: u8,
    /// Whether the volume is currently unlocked.
    pub unlocked: bool,
    /// Whether every act in the volume has been completed.
    pub completed: bool,
    /// Whether the volume's boss act has been cleared.
    pub boss_defeated: bool,
    /// Completed act count within this volume.
    pub completed_acts: usize,
    /// Total act count within this volume (`5` or `1`).
    pub total_acts: usize,
    /// Aggregate replay count across acts in this volume.
    pub replay_count: u32,
    /// Number of linked planar cards currently visible under `max_unlocked_book`.
    pub visible_card_count: usize,
}

/// Result of auditing the entire campaign catalog against the Spoiler Firewall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerFirewallAudit {
    /// Number of early volumes (`spoiler_tier <= 4`) audited (`book-01`..`book-04b` + early novellas).
    pub early_volumes_checked: usize,
    /// Number of early planar cards (`spoiler_book_gate <= 4`) checked.
    pub early_cards_checked: usize,
    /// Number of violations detected (`0` on clean audit).
    pub violations: usize,
    /// `true` iff every early volume and early card passed with zero leaks.
    pub passed: bool,
}

/// Deterministic campaign progression engine enforcing book-indexed Spoiler Firewall,
/// prerequisite unlock chain, boss-encounter gating, and replayability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignProgressionState {
    /// Highest narrative book ordinal unlocked (`1..=5`).
    pub max_unlocked_book: u32,
    /// Currently unlocked volume IDs.
    pub unlocked_volumes: BTreeSet<String>,
    /// Fully completed volume IDs.
    pub completed_volumes: BTreeSet<String>,
    /// Completed stage-play act IDs.
    pub completed_acts: BTreeSet<String>,
    /// Defeated volume boss act IDs.
    pub defeated_bosses: BTreeSet<String>,
    /// Per-act replay counters (incremented only when replaying completed acts).
    pub replay_counts: BTreeMap<String, u32>,
    /// Planar card IDs unlocked for the player's collection.
    pub unlocked_card_ids: BTreeSet<String>,
    /// Total non-duplicated XP awarded across first-time boss clears.
    pub total_xp_awarded: u32,
    /// Total replay executions recorded.
    pub total_replays: u32,
}

impl CampaignProgressionState {
    /// Initializes a fresh campaign state at Book 1 (`max_unlocked_book = 1`).
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError`] if the Book 1 catalog metadata violates the Spoiler Firewall.
    pub fn new_book_one(catalog: &CampaignCatalog) -> Result<Self, CampaignCompleteError> {
        let mut unlocked_volumes = BTreeSet::new();
        unlocked_volumes.insert("book-01".to_owned());

        let unlocked_card_ids: BTreeSet<String> = catalog
            .visible_cards_for_book(1)
            .into_iter()
            .map(|card| card.card_id.clone())
            .collect();

        let state = Self {
            max_unlocked_book: 1,
            unlocked_volumes,
            completed_volumes: BTreeSet::new(),
            completed_acts: BTreeSet::new(),
            defeated_bosses: BTreeSet::new(),
            replay_counts: BTreeMap::new(),
            unlocked_card_ids,
            total_xp_awarded: 0,
            total_replays: 0,
        };

        if let Some(book_one) = catalog.find_volume("book-01") {
            check_volume_metadata_spoiler_safe(book_one, &[])?;
        }
        Ok(state)
    }

    /// Atomically resets campaign progression back to a fresh Book 1 state.
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError`] without modifying `self` if Book 1 metadata
    /// violates the Spoiler Firewall.
    pub fn reset_to_book_one(
        &mut self,
        catalog: &CampaignCatalog,
    ) -> Result<(), CampaignCompleteError> {
        let fresh = Self::new_book_one(catalog)?;
        *self = fresh;
        Ok(())
    }

    /// Inspects a volume's progression state, failing closed on unknown or future-book volumes.
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError::UnknownVolume`] or [`CampaignCompleteError::SpoilerVolumeLocked`].
    pub fn inspect_volume(
        &self,
        catalog: &CampaignCatalog,
        volume_id: &str,
    ) -> Result<VolumeAccessReport, CampaignCompleteError> {
        let derived_ordinal = volume_book_ordinal(volume_id);
        let Some(volume) = catalog.find_volume(volume_id) else {
            if derived_ordinal == u32::MAX {
                return Err(CampaignCompleteError::UnknownVolume {
                    volume_id: volume_id.to_owned(),
                });
            }
            return Err(CampaignCompleteError::SpoilerVolumeLocked {
                volume_id: volume_id.to_owned(),
                required_book: derived_ordinal,
                max_unlocked_book: self.max_unlocked_book,
            });
        };

        if volume.book_ordinal > self.max_unlocked_book {
            return Err(CampaignCompleteError::SpoilerVolumeLocked {
                volume_id: volume.volume_id.clone(),
                required_book: volume.book_ordinal,
                max_unlocked_book: self.max_unlocked_book,
            });
        }

        let completed_acts = volume
            .acts
            .iter()
            .filter(|act| self.completed_acts.contains(&act.act_id))
            .count();
        let replay_count: u32 = volume
            .acts
            .iter()
            .map(|act| self.replay_counts.get(&act.act_id).copied().unwrap_or(0))
            .fold(0_u32, u32::saturating_add);
        let visible_card_count = volume
            .linked_card_ids
            .iter()
            .filter(|cid| {
                catalog
                    .find_card(cid)
                    .is_some_and(|card| card.spoiler_book_gate <= self.max_unlocked_book)
            })
            .count();
        let boss_defeated = volume
            .boss_act()
            .is_some_and(|act| self.defeated_bosses.contains(&act.act_id));

        Ok(VolumeAccessReport {
            volume_id: volume.volume_id.clone(),
            book_ordinal: volume.book_ordinal,
            spoiler_tier: volume.spoiler_tier,
            unlocked: self.unlocked_volumes.contains(&volume.volume_id),
            completed: self.completed_volumes.contains(&volume.volume_id),
            boss_defeated,
            completed_acts,
            total_acts: volume.acts.len(),
            replay_count,
            visible_card_count,
        })
    }

    /// Completes a stage-play act after enforcing volume unlock, Spoiler Firewall,
    /// and boss-act prerequisite checks (all prior acts in a volume must clear before its boss act).
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError`] if the act is unknown, locked, out of order,
    /// or breaches spoiler gating.
    pub fn complete_act(
        &mut self,
        catalog: &CampaignCatalog,
        act_id: &str,
    ) -> Result<ActCompletionOutcome, CampaignCompleteError> {
        let Some((volume, act)) = catalog.find_act(act_id) else {
            return Err(CampaignCompleteError::UnknownAct {
                act_id: act_id.to_owned(),
            });
        };

        if volume.book_ordinal > self.max_unlocked_book {
            return Err(CampaignCompleteError::SpoilerVolumeLocked {
                volume_id: volume.volume_id.clone(),
                required_book: volume.book_ordinal,
                max_unlocked_book: self.max_unlocked_book,
            });
        }

        if !self.unlocked_volumes.contains(&volume.volume_id) {
            return Err(CampaignCompleteError::PrerequisiteNotMet {
                volume_id: volume.volume_id.clone(),
                missing_prerequisite: volume.prerequisite_volumes.join(", "),
            });
        }

        check_volume_metadata_spoiler_safe(volume, &[])?;

        // Boss-encounter gating: every earlier act in the same volume must be cleared first.
        if act.is_boss_act {
            for prior in &volume.acts {
                if !prior.is_boss_act && !self.completed_acts.contains(&prior.act_id) {
                    return Err(CampaignCompleteError::BossGateLocked {
                        act_id: act.act_id.clone(),
                        pending_prior_act: prior.act_id.clone(),
                    });
                }
            }
        }

        // Pre-validate newly eligible downstream volumes before mutating state so a
        // downstream Spoiler Firewall violation fails closed atomically.
        let is_first_boss_clear = act.is_boss_act && !self.completed_acts.contains(&act.act_id);
        let mut eligible_after_clear: Vec<&CampaignVolumeSpec> = Vec::new();
        if is_first_boss_clear {
            for candidate in &catalog.volumes {
                if self.unlocked_volumes.contains(&candidate.volume_id) {
                    continue;
                }
                let prereqs_met = candidate.prerequisite_volumes.iter().all(|prereq| {
                    prereq == &volume.volume_id || self.completed_volumes.contains(prereq)
                });
                if prereqs_met {
                    check_volume_metadata_spoiler_safe(candidate, &[])?;
                    eligible_after_clear.push(candidate);
                }
            }
        }

        let first_clear = self.completed_acts.insert(act.act_id.clone());
        let mut boss_defeated = false;
        let mut volume_completed = false;
        let mut xp_awarded = 0_u32;
        let mut newly_unlocked_volumes = Vec::new();

        if first_clear && act.is_boss_act {
            boss_defeated = self.defeated_bosses.insert(act.act_id.clone());
            volume_completed = self.completed_volumes.insert(volume.volume_id.clone());
            if volume_completed {
                xp_awarded = volume.xp_reward;
                self.total_xp_awarded = self.total_xp_awarded.saturating_add(xp_awarded);
            }

            // Unlock all pre-validated downstream volumes after clearing this volume.
            for candidate in eligible_after_clear {
                self.unlocked_volumes.insert(candidate.volume_id.clone());
                newly_unlocked_volumes.push(candidate.volume_id.clone());
                if candidate.book_ordinal > self.max_unlocked_book {
                    self.max_unlocked_book = candidate.book_ordinal;
                }
                // Novellas unlock alongside their main book when prerequisites match.
                if candidate.kind == VolumeKind::MainBook {
                    for card in catalog.visible_cards_for_book(self.max_unlocked_book) {
                        self.unlocked_card_ids.insert(card.card_id.clone());
                    }
                }
            }
            for card in catalog.visible_cards_for_book(self.max_unlocked_book) {
                self.unlocked_card_ids.insert(card.card_id.clone());
            }
        }

        Ok(ActCompletionOutcome {
            act_id: act.act_id.clone(),
            volume_id: volume.volume_id.clone(),
            boss_defeated,
            volume_completed,
            newly_unlocked_volumes,
            xp_awarded,
            max_unlocked_book: self.max_unlocked_book,
        })
    }

    /// Replays an already completed act, incrementing deterministic replay counters
    /// without duplicating XP rewards or regressing unlocked state.
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError`] if the act is unknown or has not been completed yet.
    pub fn replay_act(
        &mut self,
        catalog: &CampaignCatalog,
        act_id: &str,
    ) -> Result<u32, CampaignCompleteError> {
        let Some((_volume, act)) = catalog.find_act(act_id) else {
            return Err(CampaignCompleteError::UnknownAct {
                act_id: act_id.to_owned(),
            });
        };
        if !self.completed_acts.contains(&act.act_id) {
            return Err(CampaignCompleteError::ActNotCompletedForReplay {
                act_id: act.act_id.clone(),
            });
        }
        let count = self.replay_counts.entry(act.act_id.clone()).or_insert(0);
        *count = count.saturating_add(1);
        self.total_replays = self.total_replays.saturating_add(1);
        Ok(*count)
    }

    /// Explicitly attempts to unlock a volume (fails closed if any prerequisite is unmet).
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError::UnknownVolume`] or [`CampaignCompleteError::PrerequisiteNotMet`].
    pub fn unlock_volume(
        &mut self,
        catalog: &CampaignCatalog,
        volume_id: &str,
    ) -> Result<(), CampaignCompleteError> {
        let Some(volume) = catalog.find_volume(volume_id) else {
            return Err(CampaignCompleteError::UnknownVolume {
                volume_id: volume_id.to_owned(),
            });
        };

        for prereq in &volume.prerequisite_volumes {
            if !self.completed_volumes.contains(prereq) {
                return Err(CampaignCompleteError::PrerequisiteNotMet {
                    volume_id: volume.volume_id.clone(),
                    missing_prerequisite: prereq.clone(),
                });
            }
        }

        check_volume_metadata_spoiler_safe(volume, &[])?;
        self.unlocked_volumes.insert(volume.volume_id.clone());
        if volume.book_ordinal > self.max_unlocked_book {
            self.max_unlocked_book = volume.book_ordinal;
        }
        Ok(())
    }

    /// Audits every early volume (`spoiler_tier <= 4`) and early card (`spoiler_book_gate <= 4`)
    /// against `LATE_V4_FORBIDDEN_ALIAS_HASH` and any optional extra fixture token hashes.
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError::SpoilerAliasLeak`] on the first detected leak.
    pub fn audit_full_campaign_firewall(
        &self,
        catalog: &CampaignCatalog,
        extra_forbidden_hashes: &[u64],
    ) -> Result<SpoilerFirewallAudit, CampaignCompleteError> {
        let mut early_volumes_checked = 0_usize;
        let mut early_cards_checked = 0_usize;

        for volume in &catalog.volumes {
            if volume.is_early_spoiler_firewalled() {
                check_volume_metadata_spoiler_safe(volume, extra_forbidden_hashes)?;
                early_volumes_checked = early_volumes_checked.saturating_add(1);
            }
        }

        let mut hashes = Vec::with_capacity(1_usize.saturating_add(extra_forbidden_hashes.len()));
        hashes.push(LATE_V4_FORBIDDEN_ALIAS_HASH);
        hashes.extend_from_slice(extra_forbidden_hashes);

        for card in &catalog.cards {
            if card.spoiler_book_gate <= 4 {
                if contains_forbidden_token_hash(&card.card_id, &hashes) {
                    return Err(CampaignCompleteError::SpoilerAliasLeak {
                        volume_id: format!("card:{}", card.card_id),
                        field: "card_id".to_owned(),
                    });
                }
                if contains_forbidden_token_hash(&card.set_code, &hashes) {
                    return Err(CampaignCompleteError::SpoilerAliasLeak {
                        volume_id: format!("card:{}", card.card_id),
                        field: "set_code".to_owned(),
                    });
                }
                if contains_forbidden_token_hash(&card.name, &hashes) {
                    return Err(CampaignCompleteError::SpoilerAliasLeak {
                        volume_id: format!("card:{}", card.card_id),
                        field: "name".to_owned(),
                    });
                }
                early_cards_checked = early_cards_checked.saturating_add(1);
            }
        }

        Ok(SpoilerFirewallAudit {
            early_volumes_checked,
            early_cards_checked,
            violations: 0,
            passed: true,
        })
    }

    /// Walks all 7 main books and 16 novellas in valid prerequisite order, completing
    /// all 51 stage-play acts and unlocking all 416 planar cards.
    ///
    /// # Errors
    /// Returns [`CampaignCompleteError`] if any progression or spoiler gate unexpectedly fails.
    pub fn complete_all_acts_deterministically(
        catalog: &CampaignCatalog,
    ) -> Result<Self, CampaignCompleteError> {
        let mut state = Self::new_book_one(catalog)?;
        let mut pending: Vec<String> = catalog
            .volumes
            .iter()
            .map(|vol| vol.volume_id.clone())
            .collect();

        // Repeatedly complete every volume whose prerequisites are satisfied.
        for _pass in 0..=catalog.volumes.len() {
            if pending.is_empty() {
                break;
            }
            let mut next_pending = Vec::new();
            let mut progressed = false;

            for vol_id in pending {
                if state.unlocked_volumes.contains(&vol_id) {
                    let act_ids: Vec<String> = catalog
                        .find_volume(&vol_id)
                        .map(|vol| vol.acts.iter().map(|act| act.act_id.clone()).collect())
                        .unwrap_or_default();
                    for act_id in act_ids {
                        let _ = state.complete_act(catalog, &act_id)?;
                    }
                    progressed = true;
                } else {
                    next_pending.push(vol_id);
                }
            }

            pending = next_pending;
            if !progressed {
                break;
            }
        }

        if !pending.is_empty() {
            return Err(CampaignCompleteError::CatalogInvariantViolation {
                reason: format!("unreached volumes in unlock chain: {}", pending.join(", ")),
            });
        }

        Ok(state)
    }
}
