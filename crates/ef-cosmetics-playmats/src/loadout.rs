//! Player cosmetic loadout store with per-deck overrides, commercial compliance
//! gating, board-pet fidget state persistence, and tamper-evident JSON envelopes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    BoardPetStateMachine, CardStyleTreatment, CosmeticsCatalog, CosmeticsError, DEFAULT_AVATAR_ID,
    DEFAULT_BOARD_PET_ID, DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID, DEFAULT_TITLE_ID,
    DistributionProfile, EffectiveCardStyle, FidgetOutcome, fnv1a_64, resolve_effective_style,
};

/// Current persistence schema version for [`PersistedLoadoutEnvelope`].
pub const LOADOUT_SCHEMA_VERSION: u32 = 1;

/// Optional cosmetic overrides bound to a specific deck ID.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeckCosmeticOverride {
    pub sleeve_id: Option<String>,
    pub playmat_id: Option<String>,
    pub card_style: Option<CardStyleTreatment>,
    pub board_pet_id: Option<String>,
}

/// Active player-facing cosmetic selections and accessibility/compliance toggles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLoadout {
    pub sleeve_id: String,
    pub playmat_id: String,
    pub card_style: CardStyleTreatment,
    pub avatar_id: String,
    pub title_id: String,
    pub board_pet_id: String,
    pub reduced_motion: bool,
    pub distribution_profile: DistributionProfile,
    pub per_deck_overrides: BTreeMap<String, DeckCosmeticOverride>,
}

impl Default for PlayerLoadout {
    fn default() -> Self {
        Self {
            sleeve_id: DEFAULT_SLEEVE_ID.to_string(),
            playmat_id: DEFAULT_PLAYMAT_ID.to_string(),
            card_style: CardStyleTreatment::Standard,
            avatar_id: DEFAULT_AVATAR_ID.to_string(),
            title_id: DEFAULT_TITLE_ID.to_string(),
            board_pet_id: DEFAULT_BOARD_PET_ID.to_string(),
            reduced_motion: false,
            distribution_profile: DistributionProfile::Commercial,
            per_deck_overrides: BTreeMap::new(),
        }
    }
}

/// Resolved loadout after applying per-deck overrides, `reduced_motion`, and compliance fallbacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedLoadout {
    pub sleeve_id: String,
    pub playmat_id: String,
    pub card_style: EffectiveCardStyle,
    pub avatar_id: String,
    pub title_id: String,
    pub board_pet_id: String,
    pub reduced_motion: bool,
    pub distribution_profile: DistributionProfile,
    pub fallback_slots: Vec<String>,
}

impl ResolvedLoadout {
    /// Returns true if any equipped slot fell back to a commercial-safe default.
    #[must_use]
    pub fn any_fallback_applied(&self) -> bool {
        !self.fallback_slots.is_empty()
    }

    /// Computes a deterministic 64-bit FNV-1a digest of this resolved loadout.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        fnv1a_64(&bytes)
    }
}

/// Persistent player cosmetics store owning unlocks, active loadout, and board-pet state machines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLoadoutStore {
    pub unlocked_ids: BTreeSet<String>,
    pub loadout: PlayerLoadout,
    pub pet_states: BTreeMap<String, BoardPetStateMachine>,
    pub revision: u64,
}

impl PlayerLoadoutStore {
    /// Initializes a new store seeded with default unlocks from `catalog`.
    #[must_use]
    pub fn new_default(catalog: &CosmeticsCatalog) -> Self {
        Self {
            unlocked_ids: catalog.default_unlocked_ids(),
            loadout: PlayerLoadout::default(),
            pet_states: BTreeMap::new(),
            revision: 0,
        }
    }

    /// Returns true if `item_id` is unlocked.
    #[must_use]
    pub fn is_unlocked(&self, item_id: &str) -> bool {
        self.unlocked_ids.contains(item_id)
    }

    /// Unlocks `item_id` if present in `catalog`. Returns `true` if newly unlocked.
    pub fn unlock(
        &mut self,
        catalog: &CosmeticsCatalog,
        item_id: &str,
    ) -> Result<bool, CosmeticsError> {
        if !catalog.contains_item(item_id) {
            return Err(CosmeticsError::UnknownItem(item_id.to_string()));
        }
        let inserted = self.unlocked_ids.insert(item_id.to_string());
        if inserted {
            self.revision = self.revision.saturating_add(1);
        }
        Ok(inserted)
    }

    fn require_unlocked(&self, item_id: &str) -> Result<(), CosmeticsError> {
        if !self.is_unlocked(item_id) {
            return Err(CosmeticsError::ItemLocked(item_id.to_string()));
        }
        Ok(())
    }

    /// Equips an unlocked sleeve from `catalog`.
    pub fn equip_sleeve(
        &mut self,
        catalog: &CosmeticsCatalog,
        sleeve_id: &str,
    ) -> Result<(), CosmeticsError> {
        if catalog.sleeve(sleeve_id).is_none() {
            return Err(CosmeticsError::UnknownItem(sleeve_id.to_string()));
        }
        self.require_unlocked(sleeve_id)?;
        self.loadout.sleeve_id = sleeve_id.to_string();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Equips an unlocked playmat from `catalog`.
    pub fn equip_playmat(
        &mut self,
        catalog: &CosmeticsCatalog,
        playmat_id: &str,
    ) -> Result<(), CosmeticsError> {
        if catalog.playmat(playmat_id).is_none() {
            return Err(CosmeticsError::UnknownItem(playmat_id.to_string()));
        }
        self.require_unlocked(playmat_id)?;
        self.loadout.playmat_id = playmat_id.to_string();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Equips an unlocked card style treatment from `catalog`.
    pub fn equip_card_style(
        &mut self,
        catalog: &CosmeticsCatalog,
        treatment: CardStyleTreatment,
    ) -> Result<(), CosmeticsError> {
        let Some(spec) = catalog.card_style(treatment) else {
            return Err(CosmeticsError::UnknownItem(treatment.id().to_string()));
        };
        self.require_unlocked(&spec.id)?;
        self.loadout.card_style = treatment;
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Equips an unlocked avatar from `catalog`.
    pub fn equip_avatar(
        &mut self,
        catalog: &CosmeticsCatalog,
        avatar_id: &str,
    ) -> Result<(), CosmeticsError> {
        if catalog.avatar(avatar_id).is_none() {
            return Err(CosmeticsError::UnknownItem(avatar_id.to_string()));
        }
        self.require_unlocked(avatar_id)?;
        self.loadout.avatar_id = avatar_id.to_string();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Equips an unlocked title from `catalog`.
    pub fn equip_title(
        &mut self,
        catalog: &CosmeticsCatalog,
        title_id: &str,
    ) -> Result<(), CosmeticsError> {
        if catalog.title(title_id).is_none() {
            return Err(CosmeticsError::UnknownItem(title_id.to_string()));
        }
        self.require_unlocked(title_id)?;
        self.loadout.title_id = title_id.to_string();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Equips an unlocked board pet from `catalog`.
    pub fn equip_board_pet(
        &mut self,
        catalog: &CosmeticsCatalog,
        pet_id: &str,
    ) -> Result<(), CosmeticsError> {
        if catalog.board_pet(pet_id).is_none() {
            return Err(CosmeticsError::UnknownBoardPet(pet_id.to_string()));
        }
        self.require_unlocked(pet_id)?;
        self.loadout.board_pet_id = pet_id.to_string();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Stores validated per-deck cosmetic overrides.
    pub fn set_deck_override(
        &mut self,
        catalog: &CosmeticsCatalog,
        deck_id: &str,
        override_cfg: DeckCosmeticOverride,
    ) -> Result<(), CosmeticsError> {
        if let Some(ref s) = override_cfg.sleeve_id {
            if catalog.sleeve(s).is_none() {
                return Err(CosmeticsError::UnknownItem(s.clone()));
            }
            self.require_unlocked(s)?;
        }
        if let Some(ref p) = override_cfg.playmat_id {
            if catalog.playmat(p).is_none() {
                return Err(CosmeticsError::UnknownItem(p.clone()));
            }
            self.require_unlocked(p)?;
        }
        if let Some(style) = override_cfg.card_style {
            let Some(spec) = catalog.card_style(style) else {
                return Err(CosmeticsError::UnknownItem(style.id().to_string()));
            };
            self.require_unlocked(&spec.id)?;
        }
        if let Some(ref pet) = override_cfg.board_pet_id {
            if catalog.board_pet(pet).is_none() {
                return Err(CosmeticsError::UnknownBoardPet(pet.clone()));
            }
            self.require_unlocked(pet)?;
        }
        self.loadout
            .per_deck_overrides
            .insert(deck_id.to_string(), override_cfg);
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Removes any override configured for `deck_id`.
    pub fn clear_deck_override(&mut self, deck_id: &str) -> bool {
        let removed = self.loadout.per_deck_overrides.remove(deck_id).is_some();
        if removed {
            self.revision = self.revision.saturating_add(1);
        }
        removed
    }

    /// Updates the `reduced_motion` accessibility preference.
    pub fn set_reduced_motion(&mut self, reduced_motion: bool) {
        if self.loadout.reduced_motion != reduced_motion {
            self.loadout.reduced_motion = reduced_motion;
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Updates the active distribution profile (`Commercial` / `NonCommercial`).
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        if self.loadout.distribution_profile != profile {
            self.loadout.distribution_profile = profile;
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Returns the persisted state machine for `pet_id`, if initialized.
    #[must_use]
    pub fn pet_state(&self, pet_id: &str) -> Option<&BoardPetStateMachine> {
        self.pet_states.get(pet_id)
    }

    /// Triggers a fidget action on a board pet and updates its persisted cooldown state machine.
    pub fn trigger_board_pet_fidget(
        &mut self,
        catalog: &CosmeticsCatalog,
        pet_id: &str,
        trigger_id: &str,
        now_ms: u64,
        reduced_motion: bool,
    ) -> Result<FidgetOutcome, CosmeticsError> {
        let Some(pet) = catalog.board_pet(pet_id) else {
            return Err(CosmeticsError::UnknownBoardPet(pet_id.to_string()));
        };
        let state = self
            .pet_states
            .entry(pet_id.to_string())
            .or_insert_with(|| BoardPetStateMachine::new(pet_id));
        let outcome = state.trigger_fidget(pet, trigger_id, now_ms, reduced_motion)?;
        self.revision = self.revision.saturating_add(1);
        Ok(outcome)
    }

    /// Resolves the global active loadout applying commercial compliance gates and `reduced_motion`.
    pub fn resolve_active_loadout(
        &self,
        catalog: &CosmeticsCatalog,
    ) -> Result<ResolvedLoadout, CosmeticsError> {
        self.resolve_with_override(catalog, None)
    }

    /// Resolves the loadout for `deck_id`, merging deck overrides before compliance gating.
    pub fn resolve_for_deck(
        &self,
        catalog: &CosmeticsCatalog,
        deck_id: &str,
    ) -> Result<ResolvedLoadout, CosmeticsError> {
        let override_cfg = self.loadout.per_deck_overrides.get(deck_id);
        self.resolve_with_override(catalog, override_cfg)
    }

    fn resolve_with_override(
        &self,
        catalog: &CosmeticsCatalog,
        override_cfg: Option<&DeckCosmeticOverride>,
    ) -> Result<ResolvedLoadout, CosmeticsError> {
        let profile = self.loadout.distribution_profile;
        let reduced_motion = self.loadout.reduced_motion;
        let raw_sleeve = override_cfg
            .and_then(|o| o.sleeve_id.as_deref())
            .unwrap_or(&self.loadout.sleeve_id);
        let raw_playmat = override_cfg
            .and_then(|o| o.playmat_id.as_deref())
            .unwrap_or(&self.loadout.playmat_id);
        let raw_style = override_cfg
            .and_then(|o| o.card_style)
            .unwrap_or(self.loadout.card_style);
        let raw_pet = override_cfg
            .and_then(|o| o.board_pet_id.as_deref())
            .unwrap_or(&self.loadout.board_pet_id);

        let mut fallback_slots = Vec::new();
        let (sleeve_id, sleeve_fb) = catalog.resolve_sleeve_id(raw_sleeve, profile)?;
        if sleeve_fb {
            fallback_slots.push("sleeve".to_string());
        }
        let (playmat_id, playmat_fb) = catalog.resolve_playmat_id(raw_playmat, profile)?;
        if playmat_fb {
            fallback_slots.push("playmat".to_string());
        }
        let (avatar_id, avatar_fb) = catalog.resolve_avatar_id(&self.loadout.avatar_id, profile)?;
        if avatar_fb {
            fallback_slots.push("avatar".to_string());
        }
        let (title_id, title_fb) = catalog.resolve_title_id(&self.loadout.title_id, profile)?;
        if title_fb {
            fallback_slots.push("title".to_string());
        }
        let (board_pet_id, pet_fb) = catalog.resolve_board_pet_id(raw_pet, profile)?;
        if pet_fb {
            fallback_slots.push("board_pet".to_string());
        }
        let card_style = resolve_effective_style(raw_style, reduced_motion);

        Ok(ResolvedLoadout {
            sleeve_id,
            playmat_id,
            card_style,
            avatar_id,
            title_id,
            board_pet_id,
            reduced_motion,
            distribution_profile: profile,
            fallback_slots,
        })
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the full store payload.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        fnv1a_64(&bytes)
    }

    /// Serializes the store into a versioned, FNV-1a checksummed lossless JSON envelope.
    pub fn to_json_lossless(&self) -> Result<String, CosmeticsError> {
        let envelope = PersistedLoadoutEnvelope {
            schema_version: LOADOUT_SCHEMA_VERSION,
            digest_fnv1a: self.digest_fnv1a(),
            payload: self.clone(),
        };
        serde_json::to_string_pretty(&envelope)
            .map_err(|err| CosmeticsError::Serialization(err.to_string()))
    }

    /// Restores a store from a JSON envelope, rejecting unsupported schema versions or tampered payloads.
    pub fn from_json_lossless(json: &str) -> Result<Self, CosmeticsError> {
        let envelope: PersistedLoadoutEnvelope = serde_json::from_str(json)
            .map_err(|err| CosmeticsError::Deserialization(err.to_string()))?;
        if envelope.schema_version != LOADOUT_SCHEMA_VERSION {
            return Err(CosmeticsError::UnsupportedSchemaVersion {
                found: envelope.schema_version,
                expected: LOADOUT_SCHEMA_VERSION,
            });
        }
        let computed = envelope.payload.digest_fnv1a();
        if computed != envelope.digest_fnv1a {
            return Err(CosmeticsError::DigestMismatch {
                expected: envelope.digest_fnv1a,
                computed,
            });
        }
        Ok(envelope.payload)
    }
}

/// Versioned tamper-evident persistence envelope wrapping [`PlayerLoadoutStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedLoadoutEnvelope {
    pub schema_version: u32,
    pub digest_fnv1a: u64,
    pub payload: PlayerLoadoutStore,
}
