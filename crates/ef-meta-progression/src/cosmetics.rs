//! Cosmetics unlock ledger, active loadout slots, shard economy, and
//! `WildcardLedger` reward integration for player meta-progression.

use std::collections::BTreeMap;

use ef_campaign_meta::CampaignState;
use ef_mtg_deckbuilder::{Rarity, WildcardLedger};
use serde::{Deserialize, Serialize};

use crate::MetaProgressionError;
use crate::ascension::{MAX_ASCENSION, unlock_next_ascension};
use crate::ladder::LadderRating;

/// Cosmetic item slot category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CosmeticKind {
    /// Alternate 3D card depth/parallax style.
    CardStyle3d,
    /// Card back sleeve finish.
    Sleeve,
    /// Tabletop playmat surface.
    Playmat,
    /// In-match emote pack.
    EmotePack,
    /// Profile avatar border frame.
    AvatarFrame,
}

/// Single unlockable cosmetic entry inside a player's progression catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticItem {
    /// Stable cosmetic identifier.
    pub id: String,
    /// Equipment slot kind.
    pub kind: CosmeticKind,
    /// Player-facing display name.
    pub name: String,
    /// Cost in cosmetic shards to unlock.
    pub shard_cost: u32,
    /// Whether the player has unlocked this item.
    pub unlocked: bool,
}

/// Currently equipped cosmetic ID per [`CosmeticKind`] slot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ActiveLoadout {
    /// Equipped 3D card style ID.
    pub card_style_3d: Option<String>,
    /// Equipped sleeve ID.
    pub sleeve: Option<String>,
    /// Equipped playmat ID.
    pub playmat: Option<String>,
    /// Equipped emote pack ID.
    pub emote_pack: Option<String>,
    /// Equipped avatar frame ID.
    pub avatar_frame: Option<String>,
}

impl ActiveLoadout {
    /// Sets the equipped ID for `kind`.
    pub fn set(&mut self, kind: CosmeticKind, id: Option<String>) {
        match kind {
            CosmeticKind::CardStyle3d => self.card_style_3d = id,
            CosmeticKind::Sleeve => self.sleeve = id,
            CosmeticKind::Playmat => self.playmat = id,
            CosmeticKind::EmotePack => self.emote_pack = id,
            CosmeticKind::AvatarFrame => self.avatar_frame = id,
        }
    }

    /// Returns the equipped ID for `kind`, if any.
    #[must_use]
    pub fn get(&self, kind: CosmeticKind) -> Option<&str> {
        match kind {
            CosmeticKind::CardStyle3d => self.card_style_3d.as_deref(),
            CosmeticKind::Sleeve => self.sleeve.as_deref(),
            CosmeticKind::Playmat => self.playmat.as_deref(),
            CosmeticKind::EmotePack => self.emote_pack.as_deref(),
            CosmeticKind::AvatarFrame => self.avatar_frame.as_deref(),
        }
    }
}

/// Summary of rewards granted after completing an Ascension run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscensionRewardGrant {
    /// Ascension tier that was cleared.
    pub cleared_level: u8,
    /// Previous maximum unlocked Ascension tier.
    pub previous_max_ascension: u8,
    /// Updated maximum unlocked Ascension tier.
    pub new_max_ascension: u8,
    /// Shards awarded for the clear.
    pub shards_awarded: u32,
    /// Wildcard rarity awarded as part of the clear bounty.
    pub wildcard_rarity: Rarity,
    /// Number of wildcards awarded.
    pub wildcard_count: u32,
}

/// Complete persistent player meta-progression profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaProfile {
    /// Stable player identifier.
    pub player_id: String,
    /// Cosmetic shard currency balance.
    pub shards: u32,
    /// Wildcard balances and owned card copy ledger from `ef-mtg-deckbuilder`.
    pub wildcards: WildcardLedger,
    /// Current ranked ladder rating and standing.
    pub ladder: LadderRating,
    /// Highest unlocked Roguelike Ascension tier (`0..=20`).
    pub max_ascension: u8,
    /// Cosmetic catalog keyed by cosmetic ID.
    pub cosmetics: BTreeMap<String, CosmeticItem>,
    /// Currently equipped cosmetics across all slots.
    pub loadout: ActiveLoadout,
}

impl MetaProfile {
    /// Creates a new profile with the default cosmetic catalog and zero starting shards.
    #[must_use]
    pub fn new(player_id: impl Into<String>) -> Self {
        Self::with_starting_shards(player_id, 0)
    }

    /// Creates a new profile with the default cosmetic catalog and `starting_shards`.
    #[must_use]
    pub fn with_starting_shards(player_id: impl Into<String>, starting_shards: u32) -> Self {
        Self {
            player_id: player_id.into(),
            shards: starting_shards,
            wildcards: WildcardLedger::default(),
            ladder: LadderRating::new(),
            max_ascension: 0,
            cosmetics: default_cosmetic_catalog(),
            loadout: ActiveLoadout::default(),
        }
    }

    /// Adds `amount` shards using saturating arithmetic.
    pub fn grant_shards(&mut self, amount: u32) {
        self.shards = self.shards.saturating_add(amount);
    }

    /// Grants `amount` wildcards of `rarity` directly into the profile's [`WildcardLedger`].
    pub fn grant_wildcard_reward(&mut self, rarity: Rarity, amount: u32) {
        self.wildcards.balances.add(rarity, amount);
    }

    /// Applies progression, shard, and wildcard rewards for clearing `cleared_level`.
    pub fn grant_ascension_clear_rewards(&mut self, cleared_level: u8) -> AscensionRewardGrant {
        let eff_level = cleared_level.min(MAX_ASCENSION);
        let previous_max_ascension = self.max_ascension;
        let new_max_ascension = unlock_next_ascension(previous_max_ascension, eff_level);
        self.max_ascension = new_max_ascension;

        let shards_awarded = 150u32.saturating_add(u32::from(eff_level).saturating_mul(25));
        let (wildcard_rarity, wildcard_count) = if eff_level >= 15 {
            (Rarity::Mythic, 1)
        } else if eff_level >= 10 {
            (Rarity::Rare, 2)
        } else if eff_level >= 5 {
            (Rarity::Rare, 1)
        } else {
            (Rarity::Uncommon, 2)
        };

        self.grant_shards(shards_awarded);
        self.grant_wildcard_reward(wildcard_rarity, wildcard_count);

        AscensionRewardGrant {
            cleared_level: eff_level,
            previous_max_ascension,
            new_max_ascension,
            shards_awarded,
            wildcard_rarity,
            wildcard_count,
        }
    }

    /// Computes a deterministic bonus shard grant derived from campaign progress.
    #[must_use]
    pub fn campaign_milestone_shards(campaign: &CampaignState) -> u32 {
        let chapter_bonus = u32::try_from(campaign.completed_chapters.len())
            .unwrap_or(u32::MAX)
            .saturating_mul(40);
        let world_bonus = u32::try_from(campaign.completed_worlds.len())
            .unwrap_or(u32::MAX)
            .saturating_mul(200);
        chapter_bonus.saturating_add(world_bonus)
    }

    /// Atomically unlocks `cosmetic_id` by spending its `shard_cost`.
    ///
    /// Rejects unknown items, already-unlocked items (no double-charge), and
    /// insufficient shard balances without mutating profile state.
    pub fn unlock_cosmetic(
        &mut self,
        cosmetic_id: &str,
    ) -> Result<&CosmeticItem, MetaProgressionError> {
        let Some(item) = self.cosmetics.get(cosmetic_id) else {
            return Err(MetaProgressionError::CosmeticNotFound {
                cosmetic_id: cosmetic_id.to_owned(),
            });
        };

        if item.unlocked {
            return Err(MetaProgressionError::CosmeticAlreadyUnlocked {
                cosmetic_id: cosmetic_id.to_owned(),
            });
        }

        let needed = item.shard_cost;
        if self.shards < needed {
            return Err(MetaProgressionError::InsufficientShards {
                cosmetic_id: cosmetic_id.to_owned(),
                needed,
                available: self.shards,
            });
        }

        self.shards -= needed;
        let entry = self.cosmetics.get_mut(cosmetic_id).ok_or_else(|| {
            MetaProgressionError::CosmeticNotFound {
                cosmetic_id: cosmetic_id.to_owned(),
            }
        })?;
        entry.unlocked = true;
        Ok(entry)
    }

    /// Equips an already-unlocked cosmetic into its matching [`ActiveLoadout`] slot.
    pub fn equip_cosmetic(&mut self, cosmetic_id: &str) -> Result<(), MetaProgressionError> {
        let Some(item) = self.cosmetics.get(cosmetic_id) else {
            return Err(MetaProgressionError::CosmeticNotFound {
                cosmetic_id: cosmetic_id.to_owned(),
            });
        };
        if !item.unlocked {
            return Err(MetaProgressionError::CosmeticLocked {
                cosmetic_id: cosmetic_id.to_owned(),
            });
        }
        self.loadout.set(item.kind, Some(item.id.clone()));
        Ok(())
    }

    /// Returns all currently unlocked cosmetics in deterministic ID order.
    #[must_use]
    pub fn unlocked_cosmetics(&self) -> Vec<&CosmeticItem> {
        self.cosmetics.values().filter(|c| c.unlocked).collect()
    }
}

/// Builds the default clean-room cosmetic catalog covering every [`CosmeticKind`].
#[must_use]
pub fn default_cosmetic_catalog() -> BTreeMap<String, CosmeticItem> {
    let items = [
        CosmeticItem {
            id: "style-astral-parallax".to_owned(),
            kind: CosmeticKind::CardStyle3d,
            name: "Astral Parallax Foil".to_owned(),
            shard_cost: 400,
            unlocked: false,
        },
        CosmeticItem {
            id: "sleeve-express-ticket".to_owned(),
            kind: CosmeticKind::Sleeve,
            name: "Starlight Rail Sleeve".to_owned(),
            shard_cost: 200,
            unlocked: false,
        },
        CosmeticItem {
            id: "playmat-parlor-car".to_owned(),
            kind: CosmeticKind::Playmat,
            name: "Parlor Car Observatory Mat".to_owned(),
            shard_cost: 350,
            unlocked: false,
        },
        CosmeticItem {
            id: "emotes-raccoon-squad".to_owned(),
            kind: CosmeticKind::EmotePack,
            name: "Trashy Raccoon Reaction Pack".to_owned(),
            shard_cost: 250,
            unlocked: false,
        },
        CosmeticItem {
            id: "frame-stellaron-eclipse".to_owned(),
            kind: CosmeticKind::AvatarFrame,
            name: "Eclipse Crest Frame".to_owned(),
            shard_cost: 300,
            unlocked: false,
        },
    ];

    items
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect()
}
