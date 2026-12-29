//! Unified deterministic `CosmeticsCatalog`, avatars, titles, prefix validation,
//! and fail-closed commercial compliance resolution.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    BoardPetDefinition, CardStyleSpec, CardStyleTreatment, ComplianceTag, CosmeticsError,
    DistributionProfile, PlaymatDefinition, SleeveDefinition, default_board_pets,
    default_card_styles, default_playmats, default_sleeves, fnv1a_64,
    validate_unique_defs_prefixes,
};

/// Default commercial-safe sleeve ID.
pub const DEFAULT_SLEEVE_ID: &str = "sleeve.astral_compass";
/// Default commercial-safe playmat ID.
pub const DEFAULT_PLAYMAT_ID: &str = "playmat.astral_express";
/// Default commercial-safe avatar ID.
pub const DEFAULT_AVATAR_ID: &str = "avatar.trailblazer";
/// Default commercial-safe title ID.
pub const DEFAULT_TITLE_ID: &str = "title.astral_navigator";
/// Default commercial-safe board pet ID.
pub const DEFAULT_BOARD_PET_ID: &str = "pet.pom_conductor";

/// Player profile avatar definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarDefinition {
    pub id: String,
    pub name: String,
    pub silhouette_glyph: String,
    pub frame_hex: String,
    pub accent_hex: String,
    pub compliance: ComplianceTag,
    pub unlocked_by_default: bool,
}

/// Player nameplate title definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleDefinition {
    pub id: String,
    pub name: String,
    pub display_text: String,
    pub badge_hex: String,
    pub compliance: ComplianceTag,
    pub unlocked_by_default: bool,
}

/// Returns the 6 canonical player avatars.
#[must_use]
pub fn default_avatars() -> Vec<AvatarDefinition> {
    vec![
        AvatarDefinition {
            id: "avatar.trailblazer".to_string(),
            name: "Starlight Explorer".to_string(),
            silhouette_glyph: "*".to_string(),
            frame_hex: "#d9b45b".to_string(),
            accent_hex: "#5897d4".to_string(),
            compliance: ComplianceTag::commercial("avatar.trailblazer"),
            unlocked_by_default: true,
        },
        AvatarDefinition {
            id: "avatar.archivist".to_string(),
            name: "Express Archivist".to_string(),
            silhouette_glyph: "<>".to_string(),
            frame_hex: "#7ed6f5".to_string(),
            accent_hex: "#1f5952".to_string(),
            compliance: ComplianceTag::commercial("avatar.trailblazer"),
            unlocked_by_default: true,
        },
        AvatarDefinition {
            id: "avatar.guardian".to_string(),
            name: "Bastion Warden".to_string(),
            silhouette_glyph: "[]".to_string(),
            frame_hex: "#a4d8f0".to_string(),
            accent_hex: "#f0a254".to_string(),
            compliance: ComplianceTag::commercial("avatar.trailblazer"),
            unlocked_by_default: false,
        },
        AvatarDefinition {
            id: "avatar.dreamweaver".to_string(),
            name: "Golden Hour Host".to_string(),
            silhouette_glyph: "+".to_string(),
            frame_hex: "#f0b95f".to_string(),
            accent_hex: "#ff72c6".to_string(),
            compliance: ComplianceTag::commercial("avatar.trailblazer"),
            unlocked_by_default: false,
        },
        AvatarDefinition {
            id: "avatar.chronicle".to_string(),
            name: "Marble Scholar".to_string(),
            silhouette_glyph: "O".to_string(),
            frame_hex: "#f5d79b".to_string(),
            accent_hex: "#b87a52".to_string(),
            compliance: ComplianceTag::commercial("avatar.trailblazer"),
            unlocked_by_default: false,
        },
        AvatarDefinition {
            id: "avatar.community_nc".to_string(),
            name: "Fan Showcase Portrait".to_string(),
            silhouette_glyph: "#".to_string(),
            frame_hex: "#7ef0ff".to_string(),
            accent_hex: "#ff9b54".to_string(),
            compliance: ComplianceTag::non_commercial(
                "avatar.trailblazer",
                "Community-submitted avatar restricted to non-commercial builds.",
            ),
            unlocked_by_default: false,
        },
    ]
}

/// Returns the 6 canonical player titles.
#[must_use]
pub fn default_titles() -> Vec<TitleDefinition> {
    vec![
        TitleDefinition {
            id: "title.astral_navigator".to_string(),
            name: "Astral Navigator".to_string(),
            display_text: "Astral Navigator".to_string(),
            badge_hex: "#d9b45b".to_string(),
            compliance: ComplianceTag::commercial("title.astral_navigator"),
            unlocked_by_default: true,
        },
        TitleDefinition {
            id: "title.star_cartographer".to_string(),
            name: "Star Cartographer".to_string(),
            display_text: "Star Cartographer".to_string(),
            badge_hex: "#7ee8fa".to_string(),
            compliance: ComplianceTag::commercial("title.astral_navigator"),
            unlocked_by_default: true,
        },
        TitleDefinition {
            id: "title.rampart_keeper".to_string(),
            name: "Rampart Keeper".to_string(),
            display_text: "Rampart Keeper".to_string(),
            badge_hex: "#f0a254".to_string(),
            compliance: ComplianceTag::commercial("title.astral_navigator"),
            unlocked_by_default: false,
        },
        TitleDefinition {
            id: "title.cloud_duelist".to_string(),
            name: "Cloud-Piercer Duelist".to_string(),
            display_text: "Cloud-Piercer Duelist".to_string(),
            badge_hex: "#5be0c2".to_string(),
            compliance: ComplianceTag::commercial("title.astral_navigator"),
            unlocked_by_default: false,
        },
        TitleDefinition {
            id: "title.clockwork_virtuoso".to_string(),
            name: "Clockwork Virtuoso".to_string(),
            display_text: "Clockwork Virtuoso".to_string(),
            badge_hex: "#ff72c6".to_string(),
            compliance: ComplianceTag::commercial("title.astral_navigator"),
            unlocked_by_default: false,
        },
        TitleDefinition {
            id: "title.preview_patron_nc".to_string(),
            name: "Preview Patron".to_string(),
            display_text: "Preview Patron (NC)".to_string(),
            badge_hex: "#7ef0ff".to_string(),
            compliance: ComplianceTag::non_commercial(
                "title.astral_navigator",
                "Non-commercial preview nameplate excluded from commercial releases.",
            ),
            unlocked_by_default: false,
        },
    ]
}

/// Complete deterministic catalog of all procedural sleeves, playmats, styles,
/// board pets, avatars, and titles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticsCatalog {
    pub sleeves: Vec<SleeveDefinition>,
    pub playmats: Vec<PlaymatDefinition>,
    pub card_styles: Vec<CardStyleSpec>,
    pub board_pets: Vec<BoardPetDefinition>,
    pub avatars: Vec<AvatarDefinition>,
    pub titles: Vec<TitleDefinition>,
}

impl CosmeticsCatalog {
    /// Constructs the canonical deterministic catalog.
    #[must_use]
    pub fn canonical() -> Self {
        Self {
            sleeves: default_sleeves(),
            playmats: default_playmats(),
            card_styles: default_card_styles(),
            board_pets: default_board_pets(),
            avatars: default_avatars(),
            titles: default_titles(),
        }
    }

    /// Validates that every `<defs>` prefix across sleeves, playmats, and card styles is unique.
    pub fn validate_unique_prefixes(&self) -> Result<(), CosmeticsError> {
        let mut prefixes =
            Vec::with_capacity(self.sleeves.len() + self.playmats.len() + self.card_styles.len());
        for sleeve in &self.sleeves {
            prefixes.push(sleeve.defs_prefix.as_str());
        }
        for playmat in &self.playmats {
            prefixes.push(playmat.defs_prefix.as_str());
        }
        for style in &self.card_styles {
            prefixes.push(style.defs_prefix.as_str());
        }
        validate_unique_defs_prefixes(&prefixes)
    }

    /// Returns all item IDs unlocked by default for a new player profile.
    #[must_use]
    pub fn default_unlocked_ids(&self) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for s in &self.sleeves {
            if s.unlocked_by_default {
                set.insert(s.id.clone());
            }
        }
        for m in &self.playmats {
            if m.unlocked_by_default {
                set.insert(m.id.clone());
            }
        }
        for st in &self.card_styles {
            if st.unlocked_by_default {
                set.insert(st.id.clone());
            }
        }
        for p in &self.board_pets {
            if p.unlocked_by_default {
                set.insert(p.id.clone());
            }
        }
        for a in &self.avatars {
            if a.unlocked_by_default {
                set.insert(a.id.clone());
            }
        }
        for t in &self.titles {
            if t.unlocked_by_default {
                set.insert(t.id.clone());
            }
        }
        set
    }

    /// Returns true if `item_id` exists in any catalog category.
    #[must_use]
    pub fn contains_item(&self, item_id: &str) -> bool {
        self.sleeve(item_id).is_some()
            || self.playmat(item_id).is_some()
            || self.card_style_by_id(item_id).is_some()
            || self.board_pet(item_id).is_some()
            || self.avatar(item_id).is_some()
            || self.title(item_id).is_some()
    }

    #[must_use]
    pub fn sleeve(&self, id: &str) -> Option<&SleeveDefinition> {
        self.sleeves.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn playmat(&self, id: &str) -> Option<&PlaymatDefinition> {
        self.playmats.iter().find(|p| p.id == id)
    }

    #[must_use]
    pub fn card_style(&self, treatment: CardStyleTreatment) -> Option<&CardStyleSpec> {
        self.card_styles.iter().find(|s| s.treatment == treatment)
    }

    #[must_use]
    pub fn card_style_by_id(&self, id: &str) -> Option<&CardStyleSpec> {
        self.card_styles.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn board_pet(&self, id: &str) -> Option<&BoardPetDefinition> {
        self.board_pets.iter().find(|p| p.id == id)
    }

    #[must_use]
    pub fn avatar(&self, id: &str) -> Option<&AvatarDefinition> {
        self.avatars.iter().find(|a| a.id == id)
    }

    #[must_use]
    pub fn title(&self, id: &str) -> Option<&TitleDefinition> {
        self.titles.iter().find(|t| t.id == id)
    }

    /// Resolves a sleeve ID under `profile`, failing closed to `fallback_id` when commercial-gated.
    pub fn resolve_sleeve_id(
        &self,
        id: &str,
        profile: DistributionProfile,
    ) -> Result<(String, bool), CosmeticsError> {
        let Some(item) = self.sleeve(id) else {
            return Err(CosmeticsError::UnknownItem(id.to_string()));
        };
        if profile == DistributionProfile::Commercial && !item.compliance.commercial_safe {
            let fb = self
                .sleeve(&item.compliance.fallback_id)
                .filter(|f| f.compliance.commercial_safe)
                .ok_or_else(|| CosmeticsError::InvalidCommercialFallback {
                    item_id: item.id.clone(),
                    fallback_id: item.compliance.fallback_id.clone(),
                })?;
            return Ok((fb.id.clone(), true));
        }
        Ok((item.id.clone(), false))
    }

    /// Resolves a playmat ID under `profile`, failing closed to `fallback_id` when commercial-gated.
    pub fn resolve_playmat_id(
        &self,
        id: &str,
        profile: DistributionProfile,
    ) -> Result<(String, bool), CosmeticsError> {
        let Some(item) = self.playmat(id) else {
            return Err(CosmeticsError::UnknownItem(id.to_string()));
        };
        if profile == DistributionProfile::Commercial && !item.compliance.commercial_safe {
            let fb = self
                .playmat(&item.compliance.fallback_id)
                .filter(|f| f.compliance.commercial_safe)
                .ok_or_else(|| CosmeticsError::InvalidCommercialFallback {
                    item_id: item.id.clone(),
                    fallback_id: item.compliance.fallback_id.clone(),
                })?;
            return Ok((fb.id.clone(), true));
        }
        Ok((item.id.clone(), false))
    }

    /// Resolves a board pet ID under `profile`, failing closed when commercial-gated.
    pub fn resolve_board_pet_id(
        &self,
        id: &str,
        profile: DistributionProfile,
    ) -> Result<(String, bool), CosmeticsError> {
        let Some(item) = self.board_pet(id) else {
            return Err(CosmeticsError::UnknownBoardPet(id.to_string()));
        };
        if profile == DistributionProfile::Commercial && !item.compliance.commercial_safe {
            let fb = self
                .board_pet(&item.compliance.fallback_id)
                .filter(|f| f.compliance.commercial_safe)
                .ok_or_else(|| CosmeticsError::InvalidCommercialFallback {
                    item_id: item.id.clone(),
                    fallback_id: item.compliance.fallback_id.clone(),
                })?;
            return Ok((fb.id.clone(), true));
        }
        Ok((item.id.clone(), false))
    }

    /// Resolves an avatar ID under `profile`, failing closed when commercial-gated.
    pub fn resolve_avatar_id(
        &self,
        id: &str,
        profile: DistributionProfile,
    ) -> Result<(String, bool), CosmeticsError> {
        let Some(item) = self.avatar(id) else {
            return Err(CosmeticsError::UnknownItem(id.to_string()));
        };
        if profile == DistributionProfile::Commercial && !item.compliance.commercial_safe {
            let fb = self
                .avatar(&item.compliance.fallback_id)
                .filter(|f| f.compliance.commercial_safe)
                .ok_or_else(|| CosmeticsError::InvalidCommercialFallback {
                    item_id: item.id.clone(),
                    fallback_id: item.compliance.fallback_id.clone(),
                })?;
            return Ok((fb.id.clone(), true));
        }
        Ok((item.id.clone(), false))
    }

    /// Resolves a title ID under `profile`, failing closed when commercial-gated.
    pub fn resolve_title_id(
        &self,
        id: &str,
        profile: DistributionProfile,
    ) -> Result<(String, bool), CosmeticsError> {
        let Some(item) = self.title(id) else {
            return Err(CosmeticsError::UnknownItem(id.to_string()));
        };
        if profile == DistributionProfile::Commercial && !item.compliance.commercial_safe {
            let fb = self
                .title(&item.compliance.fallback_id)
                .filter(|f| f.compliance.commercial_safe)
                .ok_or_else(|| CosmeticsError::InvalidCommercialFallback {
                    item_id: item.id.clone(),
                    fallback_id: item.compliance.fallback_id.clone(),
                })?;
            return Ok((fb.id.clone(), true));
        }
        Ok((item.id.clone(), false))
    }

    /// Validates that every non-commercial item in the catalog points to a valid commercial-safe fallback.
    pub fn validate_commercial_fallbacks(&self) -> Result<(), CosmeticsError> {
        for s in &self.sleeves {
            let _ = self.resolve_sleeve_id(&s.id, DistributionProfile::Commercial)?;
        }
        for p in &self.playmats {
            let _ = self.resolve_playmat_id(&p.id, DistributionProfile::Commercial)?;
        }
        for pet in &self.board_pets {
            let _ = self.resolve_board_pet_id(&pet.id, DistributionProfile::Commercial)?;
        }
        for a in &self.avatars {
            let _ = self.resolve_avatar_id(&a.id, DistributionProfile::Commercial)?;
        }
        for t in &self.titles {
            let _ = self.resolve_title_id(&t.id, DistributionProfile::Commercial)?;
        }
        Ok(())
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the full serialized catalog.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        fnv1a_64(&bytes)
    }
}
