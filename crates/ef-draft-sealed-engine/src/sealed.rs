//! 6-pack 90-card Sealed Pool generator, 40-card Limited validator, and auto basic-land advisor.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, DeckAnalytics, DeckEntry, DeckFormat, DeckLegalityReport, DeckList,
    LIMITED_MIN_MAINBOARD, compute_deck_analytics, export_decklist, validate_deck_legality,
};
use serde::{Deserialize, Serialize};

use crate::error::DraftEngineError;
use crate::pack::{
    BoosterPack, CardPool, CollationPolicy, ColorMask, DraftCardInstance, DraftCardTemplate,
    DraftColor, PackGenerator, STANDARD_PACK_SIZE,
};

/// Standard Sealed Deck pack count (`6` packs).
pub const SEALED_PACK_COUNT: usize = 6;

/// Standard Sealed Pool card count (`6 * 15 = 90` cards).
pub const SEALED_POOL_SIZE: usize = SEALED_PACK_COUNT * STANDARD_PACK_SIZE;

/// Minimum mainboard size for Limited (Draft and Sealed) decks.
pub const SEALED_MIN_DECK_SIZE: usize = LIMITED_MIN_MAINBOARD;

/// Recommended non-land spell count for a 40-card Limited deck.
pub const SEALED_RECOMMENDED_NONLANDS: usize = 23;

/// Recommended total land count for a 40-card Limited deck.
pub const SEALED_RECOMMENDED_LANDS: usize = 17;

/// Complete 6-pack (or custom N-pack) Sealed Pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPool {
    /// Deterministic PRNG seed used to collate packs.
    pub seed: u64,
    /// Pool/set label.
    pub set_label: String,
    /// Generated booster packs.
    pub packs: Vec<BoosterPack>,
    /// Flattened list of every physical card instance (`90` for standard Sealed).
    pub cards: Vec<DraftCardInstance>,
    /// Rarity distribution across the opened pool.
    pub rarity_counts: BTreeMap<String, usize>,
    /// Color representation counts across the opened pool.
    pub color_counts: BTreeMap<DraftColor, usize>,
}

impl SealedPool {
    /// Returns the total card count across the pool.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Returns `true` if the pool is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Returns the count of unique instance UIDs in the pool.
    #[must_use]
    pub fn unique_uid_count(&self) -> usize {
        let uids: BTreeSet<u64> = self.cards.iter().map(|c| c.uid).collect();
        uids.len()
    }
}

/// Recommended counts of basic lands to complete a 40-card Limited deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BasicLandSuggestion {
    /// White basics (`Plains`).
    pub plains: u32,
    /// Blue basics (`Island`).
    pub island: u32,
    /// Black basics (`Swamp`).
    pub swamp: u32,
    /// Red basics (`Mountain`).
    pub mountain: u32,
    /// Green basics (`Forest`).
    pub forest: u32,
}

impl BasicLandSuggestion {
    /// Returns the suggested count for `color`.
    #[must_use]
    pub const fn get(self, color: DraftColor) -> u32 {
        match color {
            DraftColor::White => self.plains,
            DraftColor::Blue => self.island,
            DraftColor::Black => self.swamp,
            DraftColor::Red => self.mountain,
            DraftColor::Green => self.forest,
        }
    }

    /// Sets the suggested count for `color`.
    pub fn set(&mut self, color: DraftColor, count: u32) {
        match color {
            DraftColor::White => self.plains = count,
            DraftColor::Blue => self.island = count,
            DraftColor::Black => self.swamp = count,
            DraftColor::Red => self.mountain = count,
            DraftColor::Green => self.forest = count,
        }
    }

    /// Increments the suggested count for `color` by 1.
    pub fn add_one(&mut self, color: DraftColor) {
        self.set(color, self.get(color).saturating_add(1));
    }

    /// Total number of basic lands suggested across all five colors.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.plains
            .saturating_add(self.island)
            .saturating_add(self.swamp)
            .saturating_add(self.mountain)
            .saturating_add(self.forest)
    }

    /// Converts non-zero basic land counts into `ef-mtg-deckbuilder::DeckEntry` values.
    #[must_use]
    pub fn as_deck_entries(self) -> Vec<DeckEntry> {
        let mut entries = Vec::new();
        for color in DraftColor::ALL {
            let qty = self.get(color);
            if qty > 0 {
                entries.push(DeckEntry::new(qty, color.basic_land_name()));
            }
        }
        entries
    }
}

/// Validated Limited deck built from a Sealed Pool or drafted seat pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SealedDeckBuild {
    /// Structured decklist ready for export or match play.
    pub deck: DeckList,
    /// MTGA-format plain-text export produced by `ef-mtg-deckbuilder`.
    pub exported_text: String,
    /// Formal `DeckFormat::Limited40` validation report.
    pub legality: DeckLegalityReport,
    /// Mana curve, pip breakdown, and card-type analytics.
    pub analytics: DeckAnalytics,
    /// Primary two colors chosen for the build.
    pub primary_colors: Vec<DraftColor>,
    /// Auto-suggested basic lands added to hit the 40-card target.
    pub suggested_basics: BasicLandSuggestion,
    /// Count of non-land spells in the mainboard.
    pub nonland_count: usize,
    /// Count of non-basic lands in the mainboard.
    pub nonbasic_land_count: usize,
    /// Count of basic lands in the mainboard.
    pub basic_land_count: usize,
    /// Count of remaining pool cards assigned to the sideboard.
    pub sideboard_count: usize,
}

/// Generates a standard 6-pack, 90-card [`SealedPool`].
pub fn generate_standard_sealed_pool(
    pool: CardPool,
    seed: u64,
) -> Result<SealedPool, DraftEngineError> {
    generate_sealed_pool(
        pool,
        seed,
        SEALED_PACK_COUNT,
        CollationPolicy::FallbackFromPool,
    )
}

/// Generates a deterministic [`SealedPool`] with an explicit pack count and collation policy.
pub fn generate_sealed_pool(
    pool: CardPool,
    seed: u64,
    pack_count: usize,
    policy: CollationPolicy,
) -> Result<SealedPool, DraftEngineError> {
    if pack_count == 0 {
        return Err(DraftEngineError::InvalidPackCount {
            expected: 1,
            actual: 0,
        });
    }

    let set_label = pool.label.clone();
    let mut generator = PackGenerator::new(seed, pool, policy);
    let mut packs = Vec::with_capacity(pack_count);
    let mut cards = Vec::with_capacity(pack_count * STANDARD_PACK_SIZE);
    let mut rarity_counts = BTreeMap::new();
    let mut color_counts = BTreeMap::new();

    for pack_id in 0..pack_count {
        let pack = generator.generate_pack(pack_id, pack_id, 0)?;
        for card in &pack.cards {
            *rarity_counts
                .entry(format!("{:?}", card.template.rarity))
                .or_insert(0) += 1;
            for color in card.template.color_mask.colors() {
                *color_counts.entry(color).or_insert(0) += 1;
            }
            cards.push(card.clone());
        }
        packs.push(pack);
    }

    Ok(SealedPool {
        seed,
        set_label,
        packs,
        cards,
        rarity_counts,
        color_counts,
    })
}

/// Suggests basic lands proportional to colored mana pips to reach `target_deck_size` (`>= 40`).
#[must_use]
pub fn suggest_basic_lands(
    selected_cards: &[&DraftCardTemplate],
    target_deck_size: usize,
) -> BasicLandSuggestion {
    let needed =
        u32::try_from(target_deck_size.saturating_sub(selected_cards.len())).unwrap_or(u32::MAX);
    let mut suggestion = BasicLandSuggestion::default();
    if needed == 0 {
        return suggestion;
    }

    let mut pip_weights = [0u32; 5];
    for card in selected_cards {
        if card.is_land {
            continue;
        }
        if !card.color_pips.is_empty() {
            for (&color, &pips) in &card.color_pips {
                pip_weights[color_idx(color)] = pip_weights[color_idx(color)].saturating_add(pips);
            }
        } else {
            for color in card.color_mask.colors() {
                pip_weights[color_idx(color)] = pip_weights[color_idx(color)].saturating_add(1);
            }
        }
    }

    let total_pips: u32 = pip_weights.iter().copied().fold(0_u32, u32::saturating_add);
    if total_pips == 0 {
        // Purely colorless build: distribute evenly across all five basics.
        for i in 0..needed {
            suggestion.add_one(DraftColor::ALL[(i as usize) % DraftColor::ALL.len()]);
        }
        return suggestion;
    }

    let mut allocated = 0u32;
    let mut remainders: Vec<(DraftColor, u64)> = Vec::new();
    for (idx, &weight) in pip_weights.iter().enumerate() {
        if weight == 0 {
            continue;
        }
        let color = DraftColor::ALL[idx];
        let numerator = u64::from(needed) * u64::from(weight);
        let base = u32::try_from(numerator / u64::from(total_pips)).unwrap_or(u32::MAX);
        let rem = numerator % u64::from(total_pips);
        suggestion.set(color, base);
        allocated = allocated.saturating_add(base);
        remainders.push((color, rem));
    }

    // Guarantee at least 1 basic for every active color if capacity allows.
    for (idx, &weight) in pip_weights.iter().enumerate() {
        if weight > 0 && suggestion.get(DraftColor::ALL[idx]) == 0 && allocated < needed {
            suggestion.add_one(DraftColor::ALL[idx]);
            allocated = allocated.saturating_add(1);
        }
    }

    // Distribute remaining slots by largest remainder (Hamilton method).
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut cursor = 0usize;
    while allocated < needed && !remainders.is_empty() {
        let color = remainders[cursor % remainders.len()].0;
        suggestion.add_one(color);
        allocated = allocated.saturating_add(1);
        cursor += 1;
    }

    suggestion
}

/// Automatically constructs and validates the strongest 40-card Limited deck from `sealed`.
pub fn build_recommended_sealed_deck(
    sealed: &SealedPool,
    catalog: &CardCatalogSnapshot,
) -> Result<SealedDeckBuild, DraftEngineError> {
    build_deck_from_pool_cards(&sealed.cards, catalog)
}

/// Validates a player-chosen Sealed deck against the pool and enforces the 40-card minimum.
pub fn validate_sealed_deck(
    sealed: &SealedPool,
    selected_uids: &[u64],
    basics: BasicLandSuggestion,
    catalog: &CardCatalogSnapshot,
) -> Result<SealedDeckBuild, DraftEngineError> {
    let by_uid: BTreeMap<u64, &DraftCardInstance> =
        sealed.cards.iter().map(|c| (c.uid, c)).collect();
    let mut seen_uids = BTreeSet::new();
    let mut main_cards = Vec::with_capacity(selected_uids.len());

    for &uid in selected_uids {
        if !seen_uids.insert(uid) {
            return Err(DraftEngineError::DuplicateCardUid { card_uid: uid });
        }
        let card = by_uid
            .get(&uid)
            .copied()
            .ok_or(DraftEngineError::CardNotInPool { card_uid: uid })?;
        main_cards.push(card);
    }

    let total_cards = main_cards
        .len()
        .saturating_add(usize::try_from(basics.total()).unwrap_or(usize::MAX));
    if total_cards < SEALED_MIN_DECK_SIZE {
        return Err(DraftEngineError::SealedDeckTooSmall {
            min: SEALED_MIN_DECK_SIZE,
            actual: total_cards,
        });
    }

    let sideboard_cards: Vec<&DraftCardInstance> = sealed
        .cards
        .iter()
        .filter(|c| !seen_uids.contains(&c.uid))
        .collect();

    let mut color_counts = BTreeMap::new();
    for card in &main_cards {
        for color in card.template.color_mask.colors() {
            *color_counts.entry(color).or_insert(0usize) += 1;
        }
    }
    let mut ranked_colors: Vec<(DraftColor, usize)> = color_counts.into_iter().collect();
    ranked_colors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let primary_colors: Vec<DraftColor> =
        ranked_colors.into_iter().take(2).map(|(c, _)| c).collect();

    Ok(assemble_build(
        &main_cards,
        &sideboard_cards,
        basics,
        primary_colors,
        catalog,
    ))
}

/// Shared Limited deck builder used by both Sealed Pools and drafted Draft seats.
pub(crate) fn build_deck_from_pool_cards(
    pool_cards: &[DraftCardInstance],
    catalog: &CardCatalogSnapshot,
) -> Result<SealedDeckBuild, DraftEngineError> {
    if pool_cards.is_empty() {
        return Err(DraftEngineError::SealedDeckTooSmall {
            min: SEALED_MIN_DECK_SIZE,
            actual: 0,
        });
    }

    let best_pair = choose_best_color_pair(pool_cards);
    let primary_colors = best_pair.colors();

    let mut on_color_nonlands: Vec<&DraftCardInstance> = pool_cards
        .iter()
        .filter(|c| !c.template.is_land && c.template.color_mask.is_subset_of(best_pair))
        .collect();
    on_color_nonlands.sort_by(|a, b| {
        b.template
            .power_rating
            .cmp(&a.template.power_rating)
            .then_with(|| a.uid.cmp(&b.uid))
    });

    // If the top two colors yield fewer than 18 spells, splash the strongest remaining nonlands.
    if on_color_nonlands.len() < 18 {
        let existing: BTreeSet<u64> = on_color_nonlands.iter().map(|c| c.uid).collect();
        let mut splash: Vec<&DraftCardInstance> = pool_cards
            .iter()
            .filter(|c| !c.template.is_land && !existing.contains(&c.uid))
            .collect();
        splash.sort_by(|a, b| {
            b.template
                .power_rating
                .cmp(&a.template.power_rating)
                .then_with(|| a.uid.cmp(&b.uid))
        });
        for card in splash {
            if on_color_nonlands.len() >= SEALED_RECOMMENDED_NONLANDS {
                break;
            }
            on_color_nonlands.push(card);
        }
    }

    let mut selected: Vec<&DraftCardInstance> = on_color_nonlands
        .into_iter()
        .take(SEALED_RECOMMENDED_NONLANDS)
        .collect();

    // Include on-color non-basic lands (Locations/fixing) up to 3 slots.
    let mut nonbasics: Vec<&DraftCardInstance> = pool_cards
        .iter()
        .filter(|c| {
            c.template.is_land
                && !c.template.is_basic_land
                && c.template.color_mask.is_subset_of(best_pair)
        })
        .collect();
    nonbasics.sort_by(|a, b| {
        b.template
            .power_rating
            .cmp(&a.template.power_rating)
            .then_with(|| a.uid.cmp(&b.uid))
    });
    selected.extend(nonbasics.into_iter().take(3));

    let selected_uids: BTreeSet<u64> = selected.iter().map(|c| c.uid).collect();
    let sideboard: Vec<&DraftCardInstance> = pool_cards
        .iter()
        .filter(|c| !selected_uids.contains(&c.uid))
        .collect();

    let template_refs: Vec<&DraftCardTemplate> = selected.iter().map(|c| &c.template).collect();
    let suggested_basics = suggest_basic_lands(&template_refs, SEALED_MIN_DECK_SIZE);

    Ok(assemble_build(
        &selected,
        &sideboard,
        suggested_basics,
        primary_colors,
        catalog,
    ))
}

fn choose_best_color_pair(pool_cards: &[DraftCardInstance]) -> ColorMask {
    ColorMask::ALL_PAIRS
        .into_iter()
        .max_by(|a, b| {
            let score_pair = |pair: ColorMask| -> u32 {
                pool_cards
                    .iter()
                    .filter(|c| !c.template.is_land && c.template.color_mask.is_subset_of(pair))
                    .map(|c| u32::from(c.template.power_rating))
                    .sum()
            };
            score_pair(*a)
                .cmp(&score_pair(*b))
                .then_with(|| b.bits().cmp(&a.bits()))
        })
        .unwrap_or(ColorMask::ALL_PAIRS[0])
}

fn assemble_build(
    main_cards: &[&DraftCardInstance],
    sideboard_cards: &[&DraftCardInstance],
    basics: BasicLandSuggestion,
    primary_colors: Vec<DraftColor>,
    catalog: &CardCatalogSnapshot,
) -> SealedDeckBuild {
    let mut deck = DeckList::new();
    let mut main_counts: BTreeMap<String, (u32, String, Option<String>)> = BTreeMap::new();
    let mut nonland_count = 0usize;
    let mut nonbasic_land_count = 0usize;
    let mut basic_land_count = usize::try_from(basics.total()).unwrap_or(usize::MAX);

    for card in main_cards {
        if card.template.is_basic_land {
            basic_land_count += 1;
        } else if card.template.is_land {
            nonbasic_land_count += 1;
        } else {
            nonland_count += 1;
        }
        let slot = main_counts
            .entry(card.template.name.clone())
            .or_insert_with(|| {
                (
                    0,
                    card.template.set_code.clone(),
                    card.template.collector_number.clone(),
                )
            });
        slot.0 = slot.0.saturating_add(1);
    }

    for (name, (qty, set_code, collector)) in main_counts {
        deck.deck.push(DeckEntry::with_printing(
            qty,
            name,
            Some(set_code),
            collector,
        ));
    }
    for entry in basics.as_deck_entries() {
        deck.deck.push(entry);
    }

    let mut sb_counts: BTreeMap<String, (u32, String, Option<String>)> = BTreeMap::new();
    let mut sideboard_count = 0usize;
    for card in sideboard_cards {
        sideboard_count += 1;
        let slot = sb_counts
            .entry(card.template.name.clone())
            .or_insert_with(|| {
                (
                    0,
                    card.template.set_code.clone(),
                    card.template.collector_number.clone(),
                )
            });
        slot.0 = slot.0.saturating_add(1);
    }
    for (name, (qty, set_code, collector)) in sb_counts {
        deck.sideboard.push(DeckEntry::with_printing(
            qty,
            name,
            Some(set_code),
            collector,
        ));
    }

    let exported_text = export_decklist(&deck);
    let legality = validate_deck_legality(&deck, DeckFormat::Limited40, catalog);
    let analytics = compute_deck_analytics(&deck, catalog);

    SealedDeckBuild {
        deck,
        exported_text,
        legality,
        analytics,
        primary_colors,
        suggested_basics: basics,
        nonland_count,
        nonbasic_land_count,
        basic_land_count,
        sideboard_count,
    }
}

const fn color_idx(color: DraftColor) -> usize {
    match color {
        DraftColor::White => 0,
        DraftColor::Blue => 1,
        DraftColor::Black => 2,
        DraftColor::Red => 3,
        DraftColor::Green => 4,
    }
}
