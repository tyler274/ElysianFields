//! 6-pack Sealed Pool & 40-card Limited deckbuilder state with filters, land auto-suggestion,
//! mana curve histogram, live legality diagnostics, and `DeckList` export.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::spoiler_norm::strip_control_and_invisible;
use ef_draft_sealed_engine::{
    BasicLandSuggestion, CardPool, ColorMask, DraftCardInstance, DraftCardTemplate, DraftColor,
    SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT, SEALED_RECOMMENDED_LANDS, SealedDeckBuild, SealedPool,
    build_recommended_sealed_deck, generate_standard_sealed_pool,
    suggest_basic_lands as engine_suggest_basic_lands, validate_sealed_deck,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckEntry, DeckList, export_decklist};
use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::LimitedUiError;

/// Source format driving the Limited deckbuilder pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitedMode {
    /// 8-player Booster Draft (3 x 15 = 45 drafted cards).
    BoosterDraft,
    /// 6-pack Sealed Pool (6 x 15 = 90 opened cards).
    SealedPool,
}

/// Matching mode for color filtering in the Sealed/Draft pool pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorFilterMode {
    /// Matches cards sharing at least one color with the selected mask.
    #[default]
    Any,
    /// Matches cards whose color mask is a subset of the selected mask (includes colorless).
    Subset,
    /// Matches cards with the exact color mask.
    Exact,
    /// Matches strictly colorless cards.
    ColorlessOnly,
}

/// Multi-criteria filter applied to pool/sideboard and mainboard card views.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitedCardFilter {
    /// Optional color mask filter (`None` means no color restriction).
    pub colors: Option<ColorMask>,
    /// How `colors` is matched against each card.
    pub color_mode: ColorFilterMode,
    /// Optional inclusive minimum mana value.
    pub min_cmc: Option<u32>,
    /// Optional inclusive maximum mana value.
    pub max_cmc: Option<u32>,
    /// Allowed rarities (empty means all rarities).
    pub rarities: Vec<CardRarity>,
    /// Optional case-insensitive type-line substring filter.
    pub type_query: Option<String>,
    /// Optional case-insensitive name/rules substring filter.
    pub name_query: Option<String>,
}

impl LimitedCardFilter {
    /// Returns `true` if `card` satisfies every active filter criterion.
    #[must_use]
    pub fn matches(&self, card: &DraftCardInstance) -> bool {
        let tpl = &card.template;
        if let Some(mask) = self.colors {
            let color_ok = match self.color_mode {
                ColorFilterMode::Any => {
                    if mask.is_empty() {
                        tpl.color_mask.is_empty()
                    } else {
                        !tpl.color_mask.intersection(mask).is_empty()
                    }
                }
                ColorFilterMode::Subset => tpl.color_mask.is_subset_of(mask),
                ColorFilterMode::Exact => tpl.color_mask == mask,
                ColorFilterMode::ColorlessOnly => tpl.color_mask.is_empty(),
            };
            if !color_ok {
                return false;
            }
        } else if self.color_mode == ColorFilterMode::ColorlessOnly && !tpl.color_mask.is_empty() {
            return false;
        }

        if let Some(min) = self.min_cmc
            && tpl.mana_value < min
        {
            return false;
        }
        if let Some(max) = self.max_cmc
            && tpl.mana_value > max
        {
            return false;
        }
        if !self.rarities.is_empty() && !self.rarities.contains(&tpl.rarity) {
            return false;
        }
        if let Some(query) = &self.type_query {
            let needle = strip_control_and_invisible(query)
                .trim()
                .to_ascii_lowercase();
            if !needle.is_empty() && !tpl.type_line.to_ascii_lowercase().contains(&needle) {
                return false;
            }
        }
        if let Some(query) = &self.name_query {
            let needle = strip_control_and_invisible(query)
                .trim()
                .to_ascii_lowercase();
            if !needle.is_empty() {
                let in_name = tpl.name.to_ascii_lowercase().contains(&needle);
                let in_text = tpl.oracle_text.to_ascii_lowercase().contains(&needle);
                if !in_name && !in_text {
                    return false;
                }
            }
        }
        true
    }
}

/// Destination zone reported when toggling a card between Pool/Sideboard and Mainboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardZone {
    /// Unplayed cards remaining in the pool / sideboard.
    PoolSideboard,
    /// Active cards included in the Limited mainboard.
    Mainboard,
}

/// Single bar in the mainboard mana curve histogram (`0`, `1`, `2`, `3`, `4`, `5`, `6+`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCurveBucket {
    /// Display label for the bucket.
    pub label: String,
    /// Numeric bucket index (`0..=6`, where `6` represents `6+`).
    pub cmc_bucket: u32,
    /// Count of non-land mainboard spells in this bucket.
    pub count: usize,
    /// Integer percentage share of non-land mainboard spells (`0..=100`).
    pub share_pct: u32,
}

/// Live 40-card Limited legality indicator for the deckbuilder header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitedLegalityStatus {
    /// Whether the deck satisfies the 40-card Limited minimum.
    pub is_legal: bool,
    /// Required minimum mainboard size (`40`).
    pub min_mainboard: usize,
    /// Current mainboard card count (pool cards + basic lands).
    pub current_mainboard: usize,
    /// Count of non-land spells in mainboard.
    pub nonland_count: usize,
    /// Count of non-basic lands in mainboard.
    pub nonbasic_land_count: usize,
    /// Count of basic lands in mainboard (pool basics + suggested/manual basics).
    pub basic_land_count: usize,
    /// Count of pool cards left in the sideboard.
    pub sideboard_count: usize,
    /// How many more cards are needed to hit the minimum (`0` if legal).
    pub missing_cards: usize,
    /// Recommended land count heuristic (`17`).
    pub recommended_lands: usize,
    /// Actionable human-readable diagnostics for the UI badge.
    pub diagnostics: Vec<String>,
}

/// Complete serializable state for the 6-pack Sealed Pool & 40-card Limited Deckbuilder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitedDeckbuilderState {
    /// Deterministic PRNG seed used to generate this pool.
    pub seed: u64,
    /// Human-readable set or pool label.
    pub set_label: String,
    /// Number of booster packs contained in the pool (`6` for Sealed, `3` for Draft).
    pub packs_opened: usize,
    /// Source mode (`SealedPool` or `BoosterDraft`).
    pub mode: LimitedMode,
    /// Full immutable list of physical card instances in the pool (`90` for Sealed).
    pub pool_cards: Vec<DraftCardInstance>,
    /// Ordered UIDs of pool cards currently placed into the mainboard.
    pub mainboard_uids: Vec<u64>,
    /// Manual or auto-suggested basic land counts added to the mainboard.
    pub basic_lands: BasicLandSuggestion,
    /// Active filter applied to pool and mainboard views.
    pub active_filter: LimitedCardFilter,
    /// Target deck size used by basic-land auto-suggestion (default `40`).
    pub target_deck_size: usize,
    /// Underlying catalog snapshot for `ef-mtg-deckbuilder` legality checks.
    pub catalog: CardCatalogSnapshot,
    /// Optional raw `SealedPool` retained for exact `validate_sealed_deck` bridging.
    sealed_source: Option<SealedPool>,
}

impl LimitedDeckbuilderState {
    /// Opens a standard 6-pack, 90-card deterministic Sealed Pool from `pool`.
    pub fn open_standard_sealed(pool: CardPool, seed: u64) -> Result<Self, LimitedUiError> {
        let catalog = pool.to_catalog_snapshot()?;
        let sealed = generate_standard_sealed_pool(pool, seed)?;
        Ok(Self::from_sealed_pool(sealed, catalog))
    }

    /// Initializes the deckbuilder from an already opened [`SealedPool`].
    #[must_use]
    pub fn from_sealed_pool(sealed: SealedPool, catalog: CardCatalogSnapshot) -> Self {
        let packs_opened = sealed.packs.len();
        let seed = sealed.seed;
        let set_label = sealed.set_label.clone();
        let pool_cards = sealed.cards.clone();
        Self {
            seed,
            set_label,
            packs_opened,
            mode: LimitedMode::SealedPool,
            pool_cards,
            mainboard_uids: Vec::new(),
            basic_lands: BasicLandSuggestion::default(),
            active_filter: LimitedCardFilter::default(),
            target_deck_size: SEALED_MIN_DECK_SIZE,
            catalog,
            sealed_source: Some(sealed),
        }
    }

    /// Initializes the deckbuilder from a completed Booster Draft seat's 45-card pool.
    #[must_use]
    pub fn from_draft_pool(
        pool_cards: Vec<DraftCardInstance>,
        set_label: impl Into<String>,
        seed: u64,
        packs_opened: usize,
        catalog: CardCatalogSnapshot,
    ) -> Self {
        let set_label = set_label.into();
        let sealed_wrapper = wrap_cards_as_sealed_pool(&pool_cards, &set_label, seed);
        Self {
            seed,
            set_label,
            packs_opened,
            mode: LimitedMode::BoosterDraft,
            pool_cards,
            mainboard_uids: Vec::new(),
            basic_lands: BasicLandSuggestion::default(),
            active_filter: LimitedCardFilter::default(),
            target_deck_size: SEALED_MIN_DECK_SIZE,
            catalog,
            sealed_source: Some(sealed_wrapper),
        }
    }

    /// Replaces the active card filter.
    pub fn set_filter(&mut self, filter: LimitedCardFilter) {
        self.active_filter = filter;
    }

    /// Resets all active card filters.
    pub fn clear_filter(&mut self) {
        self.active_filter = LimitedCardFilter::default();
    }

    /// Total number of physical cards in the opened pool (`90` for Sealed, `45` for Draft).
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_cards.len()
    }

    /// Total number of cards in the mainboard (selected pool cards + added basic lands).
    #[must_use]
    pub fn mainboard_count(&self) -> usize {
        self.mainboard_uids
            .len()
            .saturating_add(usize::try_from(self.basic_lands.total()).unwrap_or(usize::MAX))
    }

    /// Cards currently in the pool/sideboard matching `active_filter`.
    #[must_use]
    pub fn filtered_sideboard(&self) -> Vec<&DraftCardInstance> {
        let main_set: BTreeSet<u64> = self.mainboard_uids.iter().copied().collect();
        self.pool_cards
            .iter()
            .filter(|c| !main_set.contains(&c.uid) && self.active_filter.matches(c))
            .collect()
    }

    /// Cards currently in the mainboard matching `active_filter`.
    #[must_use]
    pub fn filtered_mainboard(&self) -> Vec<&DraftCardInstance> {
        let by_uid: BTreeMap<u64, &DraftCardInstance> =
            self.pool_cards.iter().map(|c| (c.uid, c)).collect();
        self.mainboard_uids
            .iter()
            .filter_map(|uid| by_uid.get(uid).copied())
            .filter(|c| self.active_filter.matches(c))
            .collect()
    }

    /// Click-to-move helper toggling `card_uid` between Pool/Sideboard and Mainboard.
    pub fn toggle_card(&mut self, card_uid: u64) -> Result<CardZone, LimitedUiError> {
        if let Some(pos) = self.mainboard_uids.iter().position(|&uid| uid == card_uid) {
            let _ = self.mainboard_uids.remove(pos);
            return Ok(CardZone::PoolSideboard);
        }
        if !self.pool_cards.iter().any(|c| c.uid == card_uid) {
            return Err(LimitedUiError::CardNotFound {
                card_uid,
                zone: "sealed_pool",
            });
        }
        self.mainboard_uids.push(card_uid);
        Ok(CardZone::Mainboard)
    }

    /// Moves `card_uid` from Pool/Sideboard into the Mainboard (idempotent if already present).
    pub fn move_to_mainboard(&mut self, card_uid: u64) -> Result<(), LimitedUiError> {
        if !self.pool_cards.iter().any(|c| c.uid == card_uid) {
            return Err(LimitedUiError::CardNotFound {
                card_uid,
                zone: "sealed_pool",
            });
        }
        if !self.mainboard_uids.contains(&card_uid) {
            self.mainboard_uids.push(card_uid);
        }
        Ok(())
    }

    /// Moves `card_uid` from Mainboard back to the Pool/Sideboard.
    pub fn move_to_sideboard(&mut self, card_uid: u64) -> Result<(), LimitedUiError> {
        let Some(pos) = self.mainboard_uids.iter().position(|&uid| uid == card_uid) else {
            return Err(LimitedUiError::CardNotFound {
                card_uid,
                zone: "mainboard",
            });
        };
        let _ = self.mainboard_uids.remove(pos);
        Ok(())
    }

    /// Sets the exact count of a basic land color in the mainboard.
    pub fn set_basic_land(&mut self, color: DraftColor, count: u32) {
        self.basic_lands.set(color, count);
    }

    /// Adjusts a basic land color count by a signed delta, clamping at zero.
    pub fn adjust_basic_land(&mut self, color: DraftColor, delta: i32) {
        let current = i32::try_from(self.basic_lands.get(color)).unwrap_or(i32::MAX);
        let next = current.saturating_add(delta).max(0) as u32;
        self.basic_lands.set(color, next);
    }

    /// Computes exact W/U/B/R/G basic land counts proportional to mainboard pip weights
    /// without mutating the current deckbuilder state.
    #[must_use]
    pub fn suggest_basic_lands(&self, target_size: usize) -> BasicLandSuggestion {
        let by_uid: BTreeMap<u64, &DraftCardInstance> =
            self.pool_cards.iter().map(|c| (c.uid, c)).collect();
        let selected_templates: Vec<&DraftCardTemplate> = self
            .mainboard_uids
            .iter()
            .filter_map(|uid| by_uid.get(uid).map(|c| &c.template))
            .collect();
        engine_suggest_basic_lands(&selected_templates, target_size)
    }

    /// Computes and applies the proportional basic land split to hit `target_size`.
    pub fn apply_suggested_basic_lands(&mut self, target_size: usize) -> BasicLandSuggestion {
        self.target_deck_size = target_size;
        let suggestion = self.suggest_basic_lands(target_size);
        self.basic_lands = suggestion;
        suggestion
    }

    /// Auto-builds the strongest 2-color 40-card Limited deck from the pool and updates state.
    pub fn auto_build_recommended(&mut self) -> Result<SealedDeckBuild, LimitedUiError> {
        let sealed = self.ensure_sealed_wrapper();
        let build = build_recommended_sealed_deck(&sealed, &self.catalog)?;
        let mut remaining_counts: BTreeMap<String, usize> = BTreeMap::new();
        for entry in &build.deck.deck {
            if is_basic_land_name(&entry.name) {
                continue;
            }
            let slot = remaining_counts.entry(entry.name.clone()).or_insert(0);
            *slot = slot.saturating_add(entry.quantity as usize);
        }
        self.mainboard_uids.clear();
        for card in &self.pool_cards {
            if let Some(count) = remaining_counts.get_mut(&card.template.name)
                && *count > 0
            {
                self.mainboard_uids.push(card.uid);
                *count -= 1;
            }
        }
        self.basic_lands = build.suggested_basics;
        self.target_deck_size = SEALED_MIN_DECK_SIZE;
        Ok(build)
    }

    /// Computes colored mana pip counts across non-land mainboard spells.
    #[must_use]
    pub fn pip_counts(&self) -> BTreeMap<DraftColor, u32> {
        let by_uid: BTreeMap<u64, &DraftCardInstance> =
            self.pool_cards.iter().map(|c| (c.uid, c)).collect();
        let mut counts: BTreeMap<DraftColor, u32> = BTreeMap::new();
        for uid in &self.mainboard_uids {
            let Some(card) = by_uid.get(uid) else {
                continue;
            };
            if card.template.is_land {
                continue;
            }
            if !card.template.color_pips.is_empty() {
                for (&color, &pips) in &card.template.color_pips {
                    let slot = counts.entry(color).or_insert(0);
                    *slot = slot.saturating_add(pips);
                }
            } else {
                for color in card.template.color_mask.colors() {
                    let slot = counts.entry(color).or_insert(0);
                    *slot = slot.saturating_add(1);
                }
            }
        }
        counts
    }

    /// Computes the 7-bucket mana curve histogram (`0`, `1`, `2`, `3`, `4`, `5`, `6+`)
    /// over non-land mainboard spells.
    #[must_use]
    pub fn curve_histogram(&self) -> Vec<ManaCurveBucket> {
        let by_uid: BTreeMap<u64, &DraftCardInstance> =
            self.pool_cards.iter().map(|c| (c.uid, c)).collect();
        let mut buckets = [0usize; 7];
        let mut total_spells = 0usize;
        for uid in &self.mainboard_uids {
            let Some(card) = by_uid.get(uid) else {
                continue;
            };
            if card.template.is_land {
                continue;
            }
            let idx = (card.template.mana_value as usize).min(6);
            buckets[idx] += 1;
            total_spells += 1;
        }
        buckets
            .into_iter()
            .enumerate()
            .map(|(idx, count)| {
                let label = if idx == 6 {
                    "6+".to_owned()
                } else {
                    idx.to_string()
                };
                let share_pct = (count * 100).checked_div(total_spells).unwrap_or(0) as u32;
                ManaCurveBucket {
                    label,
                    cmc_bucket: idx as u32,
                    count,
                    share_pct,
                }
            })
            .collect()
    }

    /// Computes the live 40-card Limited legality indicator for the UI.
    #[must_use]
    pub fn legality_status(&self) -> LimitedLegalityStatus {
        let by_uid: BTreeMap<u64, &DraftCardInstance> =
            self.pool_cards.iter().map(|c| (c.uid, c)).collect();
        let mut nonland_count = 0usize;
        let mut nonbasic_land_count = 0usize;
        let mut basic_land_count = usize::try_from(self.basic_lands.total()).unwrap_or(usize::MAX);

        for uid in &self.mainboard_uids {
            let Some(card) = by_uid.get(uid) else {
                continue;
            };
            if card.template.is_basic_land {
                basic_land_count = basic_land_count.saturating_add(1);
            } else if card.template.is_land {
                nonbasic_land_count = nonbasic_land_count.saturating_add(1);
            } else {
                nonland_count = nonland_count.saturating_add(1);
            }
        }

        let current_mainboard = nonland_count
            .saturating_add(nonbasic_land_count)
            .saturating_add(basic_land_count);
        let sideboard_count = self
            .pool_cards
            .len()
            .saturating_sub(self.mainboard_uids.len());
        let missing_cards = SEALED_MIN_DECK_SIZE.saturating_sub(current_mainboard);
        let is_legal = current_mainboard >= SEALED_MIN_DECK_SIZE;
        let total_lands = nonbasic_land_count.saturating_add(basic_land_count);

        let mut diagnostics = Vec::new();
        if !is_legal {
            diagnostics.push(format!(
                "Need {missing_cards} more card(s) to reach {SEALED_MIN_DECK_SIZE}-card Limited minimum."
            ));
        } else {
            diagnostics.push(format!(
                "Legal 40-card Limited deck ({current_mainboard} mainboard)."
            ));
        }
        if total_lands < 14 && current_mainboard >= 30 {
            diagnostics.push(format!(
                "Low land count ({total_lands}); {SEALED_RECOMMENDED_LANDS} lands recommended."
            ));
        } else if total_lands > 20 {
            diagnostics.push(format!(
                "High land count ({total_lands}); {SEALED_RECOMMENDED_LANDS} lands recommended."
            ));
        }

        LimitedLegalityStatus {
            is_legal,
            min_mainboard: SEALED_MIN_DECK_SIZE,
            current_mainboard,
            nonland_count,
            nonbasic_land_count,
            basic_land_count,
            sideboard_count,
            missing_cards,
            recommended_lands: SEALED_RECOMMENDED_LANDS,
            diagnostics,
        }
    }

    /// Exports the current build as a structured [`DeckList`], enforcing the 40-card minimum.
    pub fn export_decklist(&self) -> Result<DeckList, LimitedUiError> {
        let total = self.mainboard_count();
        if total < SEALED_MIN_DECK_SIZE {
            return Err(LimitedUiError::DeckTooSmall {
                min: SEALED_MIN_DECK_SIZE,
                actual: total,
            });
        }
        let main_set: BTreeSet<u64> = self.mainboard_uids.iter().copied().collect();
        let mut deck = DeckList::new();
        let mut main_counts: BTreeMap<String, (u32, String, Option<String>)> = BTreeMap::new();
        let mut sb_counts: BTreeMap<String, (u32, String, Option<String>)> = BTreeMap::new();

        for card in &self.pool_cards {
            let target = if main_set.contains(&card.uid) {
                &mut main_counts
            } else {
                &mut sb_counts
            };
            let entry = target.entry(card.template.name.clone()).or_insert_with(|| {
                (
                    0,
                    card.template.set_code.clone(),
                    card.template.collector_number.clone(),
                )
            });
            entry.0 = entry.0.saturating_add(1);
        }

        for (name, (qty, set_code, collector)) in main_counts {
            deck.deck.push(DeckEntry::with_printing(
                qty,
                name,
                Some(set_code),
                collector,
            ));
        }
        for entry in self.basic_lands.as_deck_entries() {
            deck.deck.push(entry);
        }
        for (name, (qty, set_code, collector)) in sb_counts {
            deck.sideboard.push(DeckEntry::with_printing(
                qty,
                name,
                Some(set_code),
                collector,
            ));
        }
        Ok(deck)
    }

    /// Exports the current legal Limited deck as MTGA-compatible plain text.
    pub fn export_decklist_text(&self) -> Result<String, LimitedUiError> {
        let deck = self.export_decklist()?;
        Ok(export_decklist(&deck))
    }

    /// Runs full `ef-draft-sealed-engine` legality + analytics validation on the current build.
    pub fn validate_and_build(&self) -> Result<SealedDeckBuild, LimitedUiError> {
        let sealed = self.ensure_sealed_wrapper();
        let build = validate_sealed_deck(
            &sealed,
            &self.mainboard_uids,
            self.basic_lands,
            &self.catalog,
        )?;
        Ok(build)
    }

    /// Deterministic FNV-1a digest covering the entire deckbuilder state.
    pub fn digest(&self) -> Result<u64, LimitedUiError> {
        json_digest(self)
    }

    /// Serializes this deckbuilder state to JSON.
    pub fn to_json(&self) -> Result<String, LimitedUiError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Deserializes a deckbuilder state from JSON.
    pub fn from_json(raw: &str) -> Result<Self, LimitedUiError> {
        Ok(serde_json::from_str(raw)?)
    }

    fn ensure_sealed_wrapper(&self) -> SealedPool {
        self.sealed_source.clone().unwrap_or_else(|| {
            wrap_cards_as_sealed_pool(&self.pool_cards, &self.set_label, self.seed)
        })
    }
}

fn wrap_cards_as_sealed_pool(
    cards: &[DraftCardInstance],
    set_label: &str,
    seed: u64,
) -> SealedPool {
    let mut rarity_counts = BTreeMap::new();
    let mut color_counts = BTreeMap::new();
    for card in cards {
        *rarity_counts
            .entry(format!("{:?}", card.template.rarity))
            .or_insert(0) += 1;
        for color in card.template.color_mask.colors() {
            *color_counts.entry(color).or_insert(0) += 1;
        }
    }
    SealedPool {
        seed,
        set_label: set_label.to_owned(),
        packs: Vec::new(),
        cards: cards.to_vec(),
        rarity_counts,
        color_counts,
    }
}

fn is_basic_land_name(name: &str) -> bool {
    DraftColor::ALL
        .into_iter()
        .any(|c| c.basic_land_name() == name)
}

/// Convenience helper reporting the standard Sealed pack count (`6`).
#[must_use]
pub const fn standard_sealed_pack_count() -> usize {
    SEALED_PACK_COUNT
}
