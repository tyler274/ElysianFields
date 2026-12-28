//! Multi-tier offline card catalog resolver:
//! - Tier 1: Exact and normalized lookup (case-insensitive, Unicode quotes/accents,
//!   DFC `Front // Back` front/back face matching, single-slash split cards).
//! - Tier 2: Fuzzy Levenshtein typo suggestions (`did_you_mean`).
//! - Tier 3: Optional synthetic placeholder card generation for Rule-0 Sandbox testing.

use std::collections::{BTreeMap, BTreeSet};

use ef_format_ruleset_engine::default_extended_catalog;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, CatalogCardEntry, LandKind, Rarity};
use ef_mtg_rules::{
    AbilityEffectKind, CardDefId, CardKind, Color, ColorIdentity, CommanderLegality,
    KeywordAbility, ManaCost, ManaSymbol, SpellTiming, TargetRequirement,
};

use crate::staples::{StapleCardRecord, expanded_commander_staples};
use crate::types::{CardEffectTag, PartnerKind, ResolutionTier, UnknownCardPolicy};

/// Successful resolution outcome from [`CardCatalogResolver`].
#[derive(Debug, Clone)]
pub struct ResolvedCard {
    /// Original query name.
    pub source_name: String,
    /// Tier that satisfied the lookup.
    pub tier: ResolutionTier,
    /// Resolved rich card record.
    pub record: StapleCardRecord,
}

/// Multi-tier offline card resolver combining the expanded Commander staple table with
/// `ef-format-ruleset-engine`'s extended catalog (including HSR planetary cards).
#[derive(Debug, Clone)]
pub struct CardCatalogResolver {
    records: Vec<StapleCardRecord>,
    exact_index: BTreeMap<String, usize>,
    normalized_index: BTreeMap<String, usize>,
    staple_count: usize,
}

impl Default for CardCatalogResolver {
    fn default() -> Self {
        Self::default_offline()
    }
}

impl CardCatalogResolver {
    /// Builds the default offline resolver combining expanded Commander staples
    /// (priority for rich playable stats) with `default_extended_catalog()`.
    #[must_use]
    pub fn default_offline() -> Self {
        let staples = expanded_commander_staples();
        let extended = default_extended_catalog();
        Self::from_catalog_and_staples(&extended, staples)
    }

    /// Builds a resolver from an explicit catalog snapshot plus rich staple overrides.
    #[must_use]
    pub fn from_catalog_and_staples(
        catalog: &CardCatalogSnapshot,
        staples: Vec<StapleCardRecord>,
    ) -> Self {
        let staple_count = staples.len();
        let mut records = Vec::with_capacity(staples.len().saturating_add(catalog.cards().len()));
        let mut exact_index = BTreeMap::new();
        let mut normalized_index = BTreeMap::new();

        for rec in staples {
            insert_record(&mut records, &mut exact_index, &mut normalized_index, rec);
        }

        for entry in catalog.cards() {
            let exact_key = entry.name.trim().to_ascii_lowercase();
            let norm_key = normalize_lookup_name(&entry.name);
            if exact_index.contains_key(&exact_key) || normalized_index.contains_key(&norm_key) {
                continue;
            }
            let derived = derive_record_from_catalog_entry(entry);
            insert_record(
                &mut records,
                &mut exact_index,
                &mut normalized_index,
                derived,
            );
        }

        Self {
            records,
            exact_index,
            normalized_index,
            staple_count,
        }
    }

    /// Total number of unique card records available offline.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Returns `true` when the resolver contains zero cards.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Number of curated rich Commander staple entries loaded.
    #[must_use]
    pub const fn staple_count(&self) -> usize {
        self.staple_count
    }

    /// Iterates over all stored card records.
    pub fn records(&self) -> &[StapleCardRecord] {
        &self.records
    }

    /// Builds a [`CardCatalogSnapshot`] containing all records plus optional extra entries.
    #[must_use]
    pub fn snapshot_with_extra(&self, extras: &[CatalogCardEntry]) -> CardCatalogSnapshot {
        let mut entries = Vec::with_capacity(self.records.len().saturating_add(extras.len()));
        entries.extend(self.records.iter().map(|r| r.catalog_entry.clone()));
        entries.extend(extras.iter().cloned());
        CardCatalogSnapshot::new(entries)
    }

    /// Tier 1 lookup: exact trimmed match, then normalized full/slash/DFC face match.
    #[must_use]
    pub fn resolve(&self, raw_name: &str) -> Option<ResolvedCard> {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return None;
        }

        let exact_key = trimmed.to_ascii_lowercase();
        if let Some(&idx) = self.exact_index.get(&exact_key) {
            return Some(ResolvedCard {
                source_name: trimmed.to_owned(),
                tier: ResolutionTier::Exact,
                record: self.records[idx].clone(),
            });
        }

        for candidate in lookup_candidates(trimmed) {
            if let Some(&idx) = self.normalized_index.get(&candidate) {
                return Some(ResolvedCard {
                    source_name: trimmed.to_owned(),
                    tier: ResolutionTier::Normalized,
                    record: self.records[idx].clone(),
                });
            }
        }

        None
    }

    /// Resolves a card name under `policy`, returning fuzzy `did_you_mean` suggestions on failure.
    ///
    /// # Errors
    ///
    /// Returns a list of closest matching card names when `policy` is
    /// [`UnknownCardPolicy::Strict`] and the card is not found.
    pub fn resolve_with_policy(
        &self,
        raw_name: &str,
        policy: UnknownCardPolicy,
        is_commander_slot: bool,
        max_suggestions: usize,
    ) -> Result<ResolvedCard, Vec<String>> {
        if let Some(resolved) = self.resolve(raw_name) {
            return Ok(resolved);
        }

        match policy {
            UnknownCardPolicy::Strict => Err(self.did_you_mean(raw_name, max_suggestions)),
            UnknownCardPolicy::SynthesizeUnknownCards => Ok(ResolvedCard {
                source_name: raw_name.trim().to_owned(),
                tier: ResolutionTier::Synthesized,
                record: synthesize_unknown_card(raw_name, is_commander_slot),
            }),
        }
    }

    /// Tier 2 fuzzy typo suggestions ranked by Levenshtein edit distance.
    #[must_use]
    pub fn did_you_mean(&self, raw_name: &str, max_suggestions: usize) -> Vec<String> {
        if max_suggestions == 0 {
            return Vec::new();
        }
        let query = normalize_lookup_name(raw_name);
        if query.is_empty() {
            return Vec::new();
        }
        let query_len = query.chars().count();
        if query_len > 256 {
            return Vec::new();
        }
        let max_dist = (query_len / 3).clamp(2, 5);

        let mut scored: Vec<(usize, usize, String)> = Vec::new();
        for rec in &self.records {
            let full_norm = normalize_lookup_name(&rec.catalog_entry.name);
            let mut best = levenshtein_distance(&query, &full_norm);
            if full_norm.contains(" // ") {
                for face in full_norm.split(" // ") {
                    best = best.min(levenshtein_distance(&query, face.trim()));
                }
            }
            if best <= max_dist {
                let len_diff = full_norm.chars().count().abs_diff(query_len);
                scored.push((best, len_diff, rec.catalog_entry.name.clone()));
            }
        }

        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        scored.dedup_by(|a, b| a.2 == b.2);
        scored
            .into_iter()
            .take(max_suggestions)
            .map(|(_, _, name)| name)
            .collect()
    }
}

fn insert_record(
    records: &mut Vec<StapleCardRecord>,
    exact_index: &mut BTreeMap<String, usize>,
    normalized_index: &mut BTreeMap<String, usize>,
    rec: StapleCardRecord,
) {
    let idx = records.len();
    let name = rec.catalog_entry.name.clone();
    let exact_key = name.trim().to_ascii_lowercase();
    let _ = exact_index.entry(exact_key).or_insert(idx);

    for candidate in lookup_candidates(&name) {
        let _ = normalized_index.entry(candidate).or_insert(idx);
    }
    records.push(rec);
}

/// Generates all normalized lookup keys for a card name (full, slash-collapsed, DFC faces).
#[must_use]
pub fn lookup_candidates(raw_name: &str) -> Vec<String> {
    let full = normalize_lookup_name(raw_name);
    let mut keys = Vec::with_capacity(3);
    if !full.is_empty() {
        keys.push(full.clone());
    }
    if full.contains(" // ") {
        for part in full.split(" // ") {
            let trimmed = part.trim();
            if !trimmed.is_empty() && !keys.iter().any(|k| k == trimmed) {
                keys.push(trimmed.to_owned());
            }
        }
    }
    keys
}

/// Normalizes a card name for fuzzy-free offline lookup:
/// trims whitespace, strips control/bidi/invisible format chars, folds Unicode
/// quotes and diacritics, collapses whitespace, and normalizes single-slash
/// split separators (` / `) to ` // `.
#[must_use]
pub fn normalize_lookup_name(raw: &str) -> String {
    let folded = fold_accents(raw);
    let mut out = String::with_capacity(folded.len());
    let mut last_space = false;

    for ch in folded.chars() {
        if ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        }
        let mapped = match ch {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            _ => ch,
        };
        if mapped.is_whitespace() {
            if !out.is_empty() && !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            for lc in mapped.to_lowercase() {
                out.push(lc);
            }
            last_space = false;
        }
    }

    let collapsed = out.trim().to_owned();
    // Normalize single-slash split/DFC separators to canonical " // ".
    let mut normalized = collapsed.replace(" /// ", " // ");
    if !normalized.contains("//") && normalized.contains(" / ") {
        normalized = normalized.replace(" / ", " // ");
    } else if normalized.contains("//") {
        let parts: Vec<&str> = normalized.split("//").map(str::trim).collect();
        normalized = parts.join(" // ");
    }
    normalized
}

/// Folds common Latin diacritics and ligatures into ASCII equivalents.
#[must_use]
pub fn fold_accents(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let replacement = match ch {
            '\u{00E0}' | '\u{00E1}' | '\u{00E2}' | '\u{00E3}' | '\u{00E4}' | '\u{00E5}'
            | '\u{00C0}' | '\u{00C1}' | '\u{00C2}' | '\u{00C3}' | '\u{00C4}' | '\u{00C5}' => "a",
            '\u{00E6}' | '\u{00C6}' => "ae",
            '\u{00E7}' | '\u{00C7}' => "c",
            '\u{00E8}' | '\u{00E9}' | '\u{00EA}' | '\u{00EB}' | '\u{00C8}' | '\u{00C9}'
            | '\u{00CA}' | '\u{00CB}' => "e",
            '\u{00EC}' | '\u{00ED}' | '\u{00EE}' | '\u{00EF}' | '\u{00CC}' | '\u{00CD}'
            | '\u{00CE}' | '\u{00CF}' => "i",
            '\u{00F1}' | '\u{00D1}' => "n",
            '\u{00F2}' | '\u{00F3}' | '\u{00F4}' | '\u{00F5}' | '\u{00F6}' | '\u{00F8}'
            | '\u{00D2}' | '\u{00D3}' | '\u{00D4}' | '\u{00D5}' | '\u{00D6}' | '\u{00D8}' => "o",
            '\u{0153}' | '\u{0152}' => "oe",
            '\u{00F9}' | '\u{00FA}' | '\u{00FB}' | '\u{00FC}' | '\u{016B}' | '\u{00D9}'
            | '\u{00DA}' | '\u{00DB}' | '\u{00DC}' | '\u{016A}' => "u",
            '\u{00FD}' | '\u{00FF}' | '\u{00DD}' => "y",
            '\u{00DF}' => "ss",
            '\u{0142}' | '\u{0141}' => "l",
            other => {
                out.push(other);
                continue;
            }
        };
        out.push_str(replacement);
    }
    out
}

/// Computes Unicode scalar Levenshtein edit distance between two strings.
#[must_use]
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = b_chars.len();
    if a_chars.is_empty() {
        return m;
    }
    if m == 0 {
        return a_chars.len();
    }

    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            let del = prev[j + 1] + 1;
            let ins = curr[j] + 1;
            let sub = prev[j] + cost;
            curr[j + 1] = del.min(ins).min(sub);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[m]
}

/// Tier 3 synthetic card generator for Rule-0 Sandbox and homebrew testing.
#[must_use]
pub fn synthesize_unknown_card(raw_name: &str, is_commander_slot: bool) -> StapleCardRecord {
    let display = raw_name.trim();
    let slug: String = normalize_lookup_name(display)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let id = CardDefId::new(format!("synth_{slug}"));

    let (kind, type_line, pt, is_legendary, commander_legality, mana_value, symbols) =
        if is_commander_slot {
            (
                CardKind::Creature,
                "Legendary Creature - Custom Avatar".to_owned(),
                Some((3, 3)),
                true,
                CommanderLegality::Single,
                3,
                vec![ManaSymbol::Generic(3)],
            )
        } else {
            (
                CardKind::Creature,
                "Artifact Creature - Custom Construct".to_owned(),
                Some((2, 2)),
                false,
                CommanderLegality::NotEligible,
                2,
                vec![ManaSymbol::Generic(2)],
            )
        };

    let mut tags = BTreeSet::new();
    tags.insert(CardEffectTag::Synthesized);

    StapleCardRecord {
        catalog_entry: CatalogCardEntry {
            id,
            name: display.to_owned(),
            set_code: "SBX".to_owned(),
            collector_number: None,
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Rare,
            type_line,
            oracle_text: "Synthesized placeholder card for Rule-0 Sandbox play.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary,
            commander_legality,
        },
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(symbols),
        mana_production: Vec::new(),
        power_toughness: pt,
        keywords: BTreeSet::new(),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        effect_tags: tags,
        partner_kind: PartnerKind::None,
    }
}

/// Derives a playable [`StapleCardRecord`] from an existing [`CatalogCardEntry`]
/// (used for HSR planetary cards and extended catalog entries not overridden by staples).
fn derive_record_from_catalog_entry(entry: &CatalogCardEntry) -> StapleCardRecord {
    let type_lower = entry.type_line.to_ascii_lowercase();
    let oracle_lower = entry.oracle_text.to_ascii_lowercase();

    let kind = if entry.is_land() || type_lower.contains("land") {
        CardKind::Land
    } else if type_lower.contains("instant") {
        CardKind::Instant
    } else if type_lower.contains("sorcery") {
        CardKind::Sorcery
    } else if type_lower.contains("planeswalker") {
        CardKind::Planeswalker
    } else if type_lower.contains("creature") {
        CardKind::Creature
    } else if type_lower.contains("enchantment") {
        CardKind::Enchantment
    } else {
        CardKind::Artifact
    };

    let timing = if kind == CardKind::Instant {
        SpellTiming::Instant
    } else {
        SpellTiming::Sorcery
    };

    let mut symbols = Vec::new();
    let colored_count: u32 = entry.color_pips.values().sum();
    let generic = entry.mana_value.saturating_sub(colored_count);
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for (&color, &count) in &entry.color_pips {
        for _ in 0..count {
            symbols.push(ManaSymbol::Colored(color));
        }
    }

    let mana_production = if kind == CardKind::Land || oracle_lower.contains("add {") {
        let mut colors: Vec<Color> = entry.color_identity.colors().collect();
        if colors.is_empty() && oracle_lower.contains("any color") {
            colors = Color::ALL.to_vec();
        }
        colors
    } else {
        Vec::new()
    };

    let power_toughness = if kind == CardKind::Creature {
        let p = i32::try_from(entry.mana_value.clamp(1, 7)).unwrap_or(2);
        let t = p;
        Some((p, t))
    } else {
        None
    };

    let mut keywords = BTreeSet::new();
    for (needle, kw) in [
        ("flying", KeywordAbility::Flying),
        ("reach", KeywordAbility::Reach),
        ("first strike", KeywordAbility::FirstStrike),
        ("trample", KeywordAbility::Trample),
        ("deathtouch", KeywordAbility::Deathtouch),
        ("lifelink", KeywordAbility::Lifelink),
        ("vigilance", KeywordAbility::Vigilance),
        ("haste", KeywordAbility::Haste),
        ("defender", KeywordAbility::Defender),
        ("menace", KeywordAbility::Menace),
    ] {
        if oracle_lower.contains(needle) {
            keywords.insert(kw);
        }
    }

    let (target_requirement, spell_effect) = infer_effect(kind, &oracle_lower);
    let effect_tags = infer_tags(kind, &oracle_lower, !mana_production.is_empty());

    let partner_kind = match entry.commander_legality {
        CommanderLegality::Partner => PartnerKind::Partner,
        CommanderLegality::MultiSlot => PartnerKind::MultiSlot,
        CommanderLegality::Single | CommanderLegality::NotEligible => PartnerKind::None,
    };

    StapleCardRecord {
        catalog_entry: entry.clone(),
        kind,
        timing,
        mana_cost: ManaCost::new(symbols),
        mana_production,
        power_toughness,
        keywords,
        target_requirement,
        spell_effect,
        effect_tags,
        partner_kind,
    }
}

fn infer_effect(
    kind: CardKind,
    oracle_lower: &str,
) -> (TargetRequirement, Option<AbilityEffectKind>) {
    if kind.is_permanent() {
        return (TargetRequirement::None, None);
    }
    if oracle_lower.contains("counter target") {
        (
            TargetRequirement::StackItem,
            Some(AbilityEffectKind::Custom("counter_spell".to_owned())),
        )
    } else if oracle_lower.contains("destroy target creature")
        || oracle_lower.contains("exile target creature")
    {
        (
            TargetRequirement::Creature,
            Some(AbilityEffectKind::DestroyTarget),
        )
    } else if oracle_lower.contains("destroy target") || oracle_lower.contains("exile target") {
        (
            TargetRequirement::AnyPermanent,
            Some(AbilityEffectKind::DestroyTarget),
        )
    } else if oracle_lower.contains("draws three") || oracle_lower.contains("draw three") {
        (
            TargetRequirement::None,
            Some(AbilityEffectKind::DrawCards(3)),
        )
    } else if oracle_lower.contains("draw two") {
        (
            TargetRequirement::None,
            Some(AbilityEffectKind::DrawCards(2)),
        )
    } else if oracle_lower.contains("draw a card") {
        (
            TargetRequirement::None,
            Some(AbilityEffectKind::DrawCards(1)),
        )
    } else if oracle_lower.contains("3 damage") {
        (
            TargetRequirement::AnyPlayer,
            Some(AbilityEffectKind::DealDamage(3)),
        )
    } else if oracle_lower.contains("gain") && oracle_lower.contains("life") {
        (
            TargetRequirement::None,
            Some(AbilityEffectKind::GainLife(4)),
        )
    } else {
        (
            TargetRequirement::None,
            Some(AbilityEffectKind::Custom("oracle_effect".to_owned())),
        )
    }
}

fn infer_tags(kind: CardKind, oracle_lower: &str, produces_mana: bool) -> BTreeSet<CardEffectTag> {
    let mut tags = BTreeSet::new();
    if kind == CardKind::Land {
        tags.insert(CardEffectTag::Fixing);
    }
    if kind == CardKind::Artifact && produces_mana {
        tags.insert(CardEffectTag::ManaRock);
        tags.insert(CardEffectTag::Ramp);
    }
    if oracle_lower.contains("enters") || oracle_lower.contains("when ") {
        tags.insert(CardEffectTag::Etb);
    }
    if oracle_lower.contains("search your library for a") && oracle_lower.contains("land") {
        tags.insert(CardEffectTag::Ramp);
    }
    if oracle_lower.contains("draw ") {
        tags.insert(CardEffectTag::Draw);
    }
    if oracle_lower.contains("counter target") {
        tags.insert(CardEffectTag::Counterspell);
    }
    if oracle_lower.contains("destroy all") || oracle_lower.contains("exile all") {
        tags.insert(CardEffectTag::BoardWipe);
    }
    if oracle_lower.contains("destroy target") || oracle_lower.contains("exile target") {
        tags.insert(CardEffectTag::Removal);
    }
    if oracle_lower.contains("damage") {
        tags.insert(CardEffectTag::Burn);
    }
    if oracle_lower.contains("token") {
        tags.insert(CardEffectTag::Tokens);
    }
    tags
}
