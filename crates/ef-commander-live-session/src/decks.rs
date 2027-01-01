//! Four balanced, rules-legal 100-card Commander starter decks.
//!
//! Every deck validates directly against [`ef_mtg_rules::validate_commander_deck`]
//! (exact 100 cards, eligible legendary commander, singleton non-basic rules,
//! and strict color-identity subset enforcement per CR 903.3-903.5).

use std::collections::BTreeSet;

use ef_mtg_bot_ai::DeckArchetype;
use ef_mtg_rules::{
    AbilityEffectKind, ActivatedAbilityDef, CardDef, CardDefId, CardKind, Color, ColorIdentity,
    CommanderDeckSpec, CommanderLegality, CommanderStatus, KeywordAbility, ManaCost, ManaSymbol,
    ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
};
use serde::{Deserialize, Serialize};

/// Canonical identifiers for the four preconstructed 100-card Commander decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckId {
    /// Azorius (`WU`) Astral Express tempo, flyers, and card advantage.
    AstralExpress,
    /// Boros (`WR`) Belobog Citadel knights, defenders, and commander damage.
    BelobogCitadel,
    /// Golgari (`BG`) Xianzhou Luofu martial vanguard, deathtouch, and trample.
    XianzhouLuofu,
    /// Dimir (`UB`) Penacony Reverie illusions, lifelink, and instant interaction.
    PenaconyReverie,
}

impl DeckId {
    /// All four built-in starter deck identifiers in deterministic order.
    pub const ALL: [Self; 4] = [
        Self::AstralExpress,
        Self::BelobogCitadel,
        Self::XianzhouLuofu,
        Self::PenaconyReverie,
    ];

    /// Short display title for lobbies and HUD badges.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AstralExpress => "Astral Express - Trailblaze Skyfleet",
            Self::BelobogCitadel => "Belobog Citadel - Silvermane Bastion",
            Self::XianzhouLuofu => "Xianzhou Luofu - Cloud Knight Vanguard",
            Self::PenaconyReverie => "Penacony Reverie - Memoryscape Nocturne",
        }
    }

    /// Associated multiplayer bot archetype used when an AI pilots this deck.
    #[must_use]
    pub const fn archetype(self) -> DeckArchetype {
        match self {
            Self::AstralExpress => DeckArchetype::CedhMidrangeValue,
            Self::BelobogCitadel => DeckArchetype::VoltronCommanderDamage,
            Self::XianzhouLuofu => DeckArchetype::GraveyardReanimator,
            Self::PenaconyReverie => DeckArchetype::HsrPenaconyAlliedDraft,
        }
    }
}

/// Complete template for a single card slot inside a Commander deck blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCardTemplate {
    /// Stable card definition ID (unique for all non-basic cards within a deck).
    pub card_def_id: CardDefId,
    /// Display name.
    pub name: String,
    /// Card kind (land, creature, instant, sorcery, artifact, etc.).
    pub kind: CardKind,
    /// Casting speed restriction.
    pub timing: SpellTiming,
    /// Printed mana cost.
    pub mana_cost: ManaCost,
    /// Colors this permanent may tap to produce.
    pub mana_production: Vec<Color>,
    /// Card color identity mask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Optional base `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Keyword abilities printed on this card.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Target requirement on cast.
    pub target_requirement: TargetRequirement,
    /// Optional deterministic spell resolution effect.
    pub spell_effect: Option<AbilityEffectKind>,
    /// Optional activated abilities on permanents.
    pub abilities: Vec<ActivatedAbilityDef>,
    /// Whether the card is legendary.
    pub is_legendary: bool,
    /// Whether the card is a basic land (exempt from singleton restriction).
    pub is_basic_land: bool,
    /// Commander designation.
    pub commander_status: CommanderStatus,
    /// Commander pairing eligibility.
    pub commander_legality: CommanderLegality,
    /// Base type line entries used for CR 613 layers.
    pub types: Vec<String>,
}

impl DeckCardTemplate {
    /// Converts this template into an [`ef_mtg_rules::CardDef`] for CR 903 validation.
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        let is_commander = self.commander_status == CommanderStatus::Commander;
        CardDef {
            id: self.card_def_id.clone(),
            name: self.name.clone(),
            color_identity: self.color_identity,
            is_legendary: self.is_legendary,
            is_basic_land: self.is_basic_land,
            can_be_commander: is_commander,
            commander_legality: self.commander_legality,
            power_toughness: self.power_toughness,
        }
    }

    /// Instantiates this template into a concrete [`ObjectMetadata`] owned by `owner`.
    #[must_use]
    pub fn instantiate(&self, object_id: ObjectId, owner: PlayerId) -> ObjectMetadata {
        ObjectMetadata {
            object_id,
            card_def_id: self.card_def_id.clone(),
            name: self.name.clone(),
            owner,
            controller: owner,
            kind: self.kind,
            timing: self.timing,
            mana_cost: self.mana_cost.clone(),
            mana_production: self.mana_production.clone(),
            power_toughness: self.power_toughness,
            keywords: self.keywords.clone(),
            commander_status: self.commander_status,
            target_requirement: self.target_requirement,
            spell_effect: self.spell_effect.clone(),
            abilities: self.abilities.clone(),
            summoning_sickness: SummoningSickness::Ready,
            types: self.types.clone(),
            color_identity: self.color_identity,
        }
    }
}

/// Complete 100-card Commander deck blueprint with metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckBlueprint {
    /// Stable deck identifier.
    pub id: DeckId,
    /// Human-readable deck title.
    pub name: String,
    /// Plane or faction theme label.
    pub plane: String,
    /// Display name of the deck's commander.
    pub commander_name: String,
    /// Bot AI archetype matching the deck strategy.
    pub archetype: DeckArchetype,
    /// Combined color identity of the deck.
    pub color_identity: ColorIdentity,
    /// Designated commander card template.
    pub commander: DeckCardTemplate,
    /// Optional second Partner commander card template (`None` for solo-commander decks).
    #[serde(default)]
    pub partner_commander: Option<DeckCardTemplate>,
    /// Exactly 99 main-deck card templates (or 98 when `partner_commander` is `Some`).
    pub main_deck: Vec<DeckCardTemplate>,
}

impl CommanderDeckBlueprint {
    /// Converts this blueprint into a [`CommanderDeckSpec`] for `validate_commander_deck`.
    #[must_use]
    pub fn to_commander_deck_spec(&self) -> CommanderDeckSpec {
        let mut commanders = vec![self.commander.to_card_def()];
        if let Some(partner) = &self.partner_commander {
            commanders.push(partner.to_card_def());
        }
        CommanderDeckSpec {
            commanders,
            main_deck: self
                .main_deck
                .iter()
                .map(DeckCardTemplate::to_card_def)
                .collect(),
        }
    }

    /// Attaches a Partner commander to this blueprint, marking both commanders with
    /// [`CommanderLegality::Partner`] and trimming one non-land creature so the deck
    /// remains exactly 100 cards (2 commanders + 98 main-deck cards).
    #[must_use]
    pub fn with_partner_commander(mut self, mut partner: DeckCardTemplate) -> Self {
        self.commander.commander_status = CommanderStatus::Commander;
        self.commander.commander_legality = CommanderLegality::Partner;
        self.commander.is_legendary = true;
        partner.commander_status = CommanderStatus::Commander;
        partner.commander_legality = CommanderLegality::Partner;
        partner.is_legendary = true;
        self.color_identity = self.color_identity.union(partner.color_identity);
        if self.partner_commander.is_none()
            && self.main_deck.len() >= 99
            && let Some(idx) = self
                .main_deck
                .iter()
                .rposition(|card| card.kind == CardKind::Creature)
        {
            let _ = self.main_deck.remove(idx);
        }
        self.partner_commander = Some(partner);
        self
    }

    /// Total card count including commander(s) (must equal 100).
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.main_deck
            .len()
            .saturating_add(1)
            .saturating_add(usize::from(self.partner_commander.is_some()))
    }
}

/// Builds a rules-legal Partner commander template paired with `id`'s color identity.
#[must_use]
pub fn partner_commander_for_deck(id: DeckId) -> DeckCardTemplate {
    let (card_id, name, colors, pt, keywords): (
        &str,
        &str,
        &[Color],
        (i32, i32),
        &[KeywordAbility],
    ) = match id {
        DeckId::AstralExpress => (
            "ae_partner_welt",
            "Welt, Astral Anchor",
            &[Color::White],
            (2, 2),
            &[KeywordAbility::Flying, KeywordAbility::Vigilance],
        ),
        DeckId::BelobogCitadel => (
            "bc_partner_serval",
            "Serval, Landau Vanguard",
            &[Color::Red],
            (2, 2),
            &[KeywordAbility::Haste],
        ),
        DeckId::XianzhouLuofu => (
            "xl_partner_yanqing",
            "Yanqing, Sword Prodigy",
            &[Color::Green],
            (2, 2),
            &[KeywordAbility::Trample],
        ),
        DeckId::PenaconyReverie => (
            "pr_partner_robin",
            "Robin, Harmonic Echo",
            &[Color::Blue],
            (2, 2),
            &[KeywordAbility::Flying],
        ),
    };
    let mut tpl = commander_card(card_id, name, 1, colors, pt, keywords);
    tpl.commander_legality = CommanderLegality::Partner;
    tpl
}

/// Returns all four starter 100-card Commander deck blueprints.
#[must_use]
pub fn all_starter_decks() -> Vec<CommanderDeckBlueprint> {
    DeckId::ALL.into_iter().map(deck_by_id).collect()
}

/// Builds a starter 100-card Commander deck blueprint by identifier.
#[must_use]
pub fn deck_by_id(id: DeckId) -> CommanderDeckBlueprint {
    match id {
        DeckId::AstralExpress => build_astral_express(),
        DeckId::BelobogCitadel => build_belobog_citadel(),
        DeckId::XianzhouLuofu => build_xianzhou_luofu(),
        DeckId::PenaconyReverie => build_penacony_reverie(),
    }
}

fn kw(items: &[KeywordAbility]) -> BTreeSet<KeywordAbility> {
    items.iter().copied().collect()
}

fn cost(generic: u32, colored: &[Color]) -> ManaCost {
    let mut symbols = Vec::with_capacity(colored.len() + 1);
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for &c in colored {
        symbols.push(ManaSymbol::Colored(c));
    }
    ManaCost::new(symbols)
}

fn identity_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn basic_land(slug: &str, name: &str, color: Color) -> DeckCardTemplate {
    DeckCardTemplate {
        card_def_id: CardDefId::new(format!("basic_{slug}")),
        name: name.to_owned(),
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: vec![color],
        color_identity: ColorIdentity::from_color(color),
        power_toughness: None,
        keywords: BTreeSet::new(),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        is_legendary: false,
        is_basic_land: true,
        commander_status: CommanderStatus::Standard,
        commander_legality: CommanderLegality::NotEligible,
        types: vec!["Basic".to_owned(), "Land".to_owned(), name.to_owned()],
    }
}

fn dual_land(id: &str, name: &str, colors: &[Color]) -> DeckCardTemplate {
    DeckCardTemplate {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: colors.to_vec(),
        color_identity: identity_of(colors),
        power_toughness: None,
        keywords: BTreeSet::new(),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        is_legendary: false,
        is_basic_land: false,
        commander_status: CommanderStatus::Standard,
        commander_legality: CommanderLegality::NotEligible,
        types: vec!["Land".to_owned()],
    }
}

fn mana_rock(id: &str, name: &str, generic_cost: u32, produces: &[Color]) -> DeckCardTemplate {
    DeckCardTemplate {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        kind: CardKind::Artifact,
        timing: SpellTiming::Sorcery,
        mana_cost: cost(generic_cost, &[]),
        mana_production: produces.to_vec(),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: None,
        keywords: BTreeSet::new(),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        is_legendary: false,
        is_basic_land: false,
        commander_status: CommanderStatus::Standard,
        commander_legality: CommanderLegality::NotEligible,
        types: vec!["Artifact".to_owned()],
    }
}

fn commander_card(
    id: &str,
    name: &str,
    generic: u32,
    colors: &[Color],
    pt: (i32, i32),
    keywords: &[KeywordAbility],
) -> DeckCardTemplate {
    DeckCardTemplate {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: cost(generic, colors),
        mana_production: Vec::new(),
        color_identity: identity_of(colors),
        power_toughness: Some(pt),
        keywords: kw(keywords),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        is_legendary: true,
        is_basic_land: false,
        commander_status: CommanderStatus::Commander,
        commander_legality: CommanderLegality::Single,
        types: vec!["Legendary".to_owned(), "Creature".to_owned()],
    }
}

fn creature(
    id: &str,
    name: &str,
    generic: u32,
    colors: &[Color],
    pt: (i32, i32),
    keywords: &[KeywordAbility],
) -> DeckCardTemplate {
    DeckCardTemplate {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: cost(generic, colors),
        mana_production: Vec::new(),
        color_identity: identity_of(colors),
        power_toughness: Some(pt),
        keywords: kw(keywords),
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        is_legendary: false,
        is_basic_land: false,
        commander_status: CommanderStatus::Standard,
        commander_legality: CommanderLegality::NotEligible,
        types: vec!["Creature".to_owned()],
    }
}

fn spell(
    id: &str,
    name: &str,
    kind: CardKind,
    generic: u32,
    colors: &[Color],
    target_requirement: TargetRequirement,
    effect: AbilityEffectKind,
) -> DeckCardTemplate {
    let timing = if kind == CardKind::Instant {
        SpellTiming::Instant
    } else {
        SpellTiming::Sorcery
    };
    let type_word = if kind == CardKind::Instant {
        "Instant"
    } else {
        "Sorcery"
    };
    DeckCardTemplate {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        kind,
        timing,
        mana_cost: cost(generic, colors),
        mana_production: Vec::new(),
        color_identity: identity_of(colors),
        power_toughness: None,
        keywords: BTreeSet::new(),
        target_requirement,
        spell_effect: Some(effect),
        abilities: Vec::new(),
        is_legendary: false,
        is_basic_land: false,
        commander_status: CommanderStatus::Standard,
        commander_legality: CommanderLegality::NotEligible,
        types: vec![type_word.to_owned()],
    }
}

type CreatureSpec<'a> = (&'a str, u32, (i32, i32), &'a [KeywordAbility]);

struct DeckPalette<'a> {
    prefix: &'a str,
    primary: Color,
    secondary: Color,
    primary_basic: (&'a str, &'a str),
    secondary_basic: (&'a str, &'a str),
    dual_lands: [&'a str; 4],
    rocks: [&'a str; 6],
    creatures: [CreatureSpec<'a>; 34],
    instants: [(&'a str, u32, TargetRequirement, AbilityEffectKind); 12],
    sorceries: [(&'a str, u32, TargetRequirement, AbilityEffectKind); 11],
}

fn assemble_deck(
    id: DeckId,
    plane: &str,
    commander: DeckCardTemplate,
    palette: &DeckPalette<'_>,
) -> CommanderDeckBlueprint {
    let both = [palette.primary, palette.secondary];
    let p_only = [palette.primary];
    let s_only = [palette.secondary];
    let mut main_deck = Vec::with_capacity(99);

    // 4 non-basic fixing lands + 32 basic lands = 36 lands.
    for (idx, land_name) in palette.dual_lands.iter().enumerate() {
        main_deck.push(dual_land(
            &format!("{}_land_{idx:02}", palette.prefix),
            land_name,
            &both,
        ));
    }
    for _ in 0..16 {
        main_deck.push(basic_land(
            palette.primary_basic.0,
            palette.primary_basic.1,
            palette.primary,
        ));
    }
    for _ in 0..16 {
        main_deck.push(basic_land(
            palette.secondary_basic.0,
            palette.secondary_basic.1,
            palette.secondary,
        ));
    }

    // 6 colorless mana rocks producing the deck's commander colors.
    for (idx, rock_name) in palette.rocks.iter().enumerate() {
        let mv = if idx < 2 {
            1
        } else if idx < 5 {
            2
        } else {
            3
        };
        main_deck.push(mana_rock(
            &format!("{}_rock_{idx:02}", palette.prefix),
            rock_name,
            mv,
            &both,
        ));
    }

    // 34 creatures distributed evenly across primary, secondary, and gold.
    for (idx, (name, generic, pt, keywords)) in palette.creatures.iter().enumerate() {
        let colors: &[Color] = match idx % 3 {
            0 => &p_only,
            1 => &s_only,
            _ => &both,
        };
        main_deck.push(creature(
            &format!("{}_crea_{idx:02}", palette.prefix),
            name,
            *generic,
            colors,
            *pt,
            keywords,
        ));
    }

    // 12 instants.
    for (idx, (name, generic, target, effect)) in palette.instants.iter().enumerate() {
        let colors: &[Color] = if idx % 2 == 0 { &p_only } else { &s_only };
        main_deck.push(spell(
            &format!("{}_inst_{idx:02}", palette.prefix),
            name,
            CardKind::Instant,
            *generic,
            colors,
            *target,
            effect.clone(),
        ));
    }

    // 11 sorceries.
    for (idx, (name, generic, target, effect)) in palette.sorceries.iter().enumerate() {
        let colors: &[Color] = match idx % 3 {
            0 => &p_only,
            1 => &s_only,
            _ => &both,
        };
        main_deck.push(spell(
            &format!("{}_sorc_{idx:02}", palette.prefix),
            name,
            CardKind::Sorcery,
            *generic,
            colors,
            *target,
            effect.clone(),
        ));
    }

    let commander_name = commander.name.clone();
    let color_identity = commander.color_identity;

    CommanderDeckBlueprint {
        id,
        name: id.display_name().to_owned(),
        plane: plane.to_owned(),
        commander_name,
        archetype: id.archetype(),
        color_identity,
        commander,
        partner_commander: None,
        main_deck,
    }
}

fn build_astral_express() -> CommanderDeckBlueprint {
    const FLY: &[KeywordAbility] = &[KeywordAbility::Flying];
    const VIG: &[KeywordAbility] = &[KeywordAbility::Vigilance];
    const FLY_VIG: &[KeywordAbility] = &[KeywordAbility::Flying, KeywordAbility::Vigilance];
    const DEF_RCH: &[KeywordAbility] = &[KeywordAbility::Defender, KeywordAbility::Reach];
    const FS: &[KeywordAbility] = &[KeywordAbility::FirstStrike];
    const LL: &[KeywordAbility] = &[KeywordAbility::Lifelink];
    const HASTE_FLY: &[KeywordAbility] = &[KeywordAbility::Flying, KeywordAbility::Haste];
    const NONE: &[KeywordAbility] = &[];

    let commander = commander_card(
        "ae_cmd_himeko",
        "Himeko, Trailblaze Navigator",
        2,
        &[Color::White, Color::Blue],
        (4, 4),
        FLY_VIG,
    );

    let palette = DeckPalette {
        prefix: "ae",
        primary: Color::White,
        secondary: Color::Blue,
        primary_basic: ("plains", "Plains"),
        secondary_basic: ("island", "Island"),
        dual_lands: [
            "Parlor Car Command Tower",
            "Astral Rail Sanctuary",
            "Herta Observation Deck",
            "Starlight Anchorage",
        ],
        rocks: [
            "Pom-Pom Ticket Punch",
            "Trailblaze Compass",
            "Navigator Orrery",
            "Star Chart Signet",
            "Express Capacitor",
            "Aether Astrolabe",
        ],
        creatures: [
            ("Express Scout Drone", 0, (1, 1), FLY),
            ("Data Bank Archivist", 0, (1, 2), NONE),
            ("Parlor Steward", 1, (2, 1), VIG),
            ("Skyward Herald", 1, (2, 2), FLY),
            ("Space Station Sentinel", 1, (1, 4), DEF_RCH),
            ("Stellaron Cartographer", 1, (2, 2), NONE),
            ("Cloudburst Courier", 1, (2, 1), FLY),
            ("Welt, Gravity Warden", 2, (3, 4), VIG),
            ("March, Glacial Archer", 2, (2, 3), FS),
            ("Dan Heng, Cloud Piercer", 2, (3, 2), FS),
            ("Curio Cataloguer", 2, (2, 3), NONE),
            ("Orbital Lancer", 2, (3, 2), FLY),
            ("Bridge Quartermaster", 2, (2, 4), LL),
            ("Comet Interceptor", 2, (3, 1), HASTE_FLY),
            ("Asta, Lead Astronomer", 2, (2, 3), VIG),
            ("Arlan, Bay Defender", 2, (3, 3), LL),
            ("Silver Rail Escort", 2, (2, 4), VIG),
            ("Void Charting Owl", 1, (2, 2), FLY),
            ("Nebula Vanguard", 2, (3, 3), FLY),
            ("Conductors Honor Guard", 2, (2, 5), DEF_RCH),
            ("Beacon Keeper", 3, (3, 4), LL),
            ("Horizon Skyskimmer", 3, (4, 3), FLY),
            ("Starfall Templar", 3, (4, 4), VIG),
            ("Prism Aegis Golem", 3, (3, 5), DEF_RCH),
            ("Express Chrono-Mage", 2, (3, 2), FLY),
            ("Warp Anchor Colossus", 4, (5, 5), VIG),
            ("Astral Phoenix", 3, (4, 3), HASTE_FLY),
            ("Radiant Astrolabe Angel", 4, (4, 5), FLY_VIG),
            ("Celestial Fleet Admiral", 4, (5, 4), FLY),
            ("Hyperion Rail Guardian", 4, (4, 6), VIG),
            ("Sovereign of Clear Skies", 5, (6, 5), FLY_VIG),
            ("Cosmic Archive Sphinx", 4, (5, 5), FLY),
            ("Dawnbreaker Corvette", 5, (6, 6), FLY),
            ("Trailblaze Leviathan", 5, (6, 7), VIG),
        ],
        instants: [
            (
                "Quick Trajectory",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(1),
            ),
            (
                "Shield Calibration",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(4),
            ),
            (
                "Orbital Dispel",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Starlight Glance",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Gravity Snare",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Precision Beam",
                1,
                TargetRequirement::AnyPlayer,
                AbilityEffectKind::DealDamage(3),
            ),
            (
                "Field Patch",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Emergency Warp",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(6),
            ),
            (
                "Data Download",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Tactical Lock",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Comet Volley",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(4),
            ),
            (
                "Fleet Coordination",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
        ],
        sorceries: [
            (
                "Chart the Course",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Rail Purge",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Express Restock",
                3,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(3),
            ),
            (
                "Beacon Pulse",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(5),
            ),
            (
                "Satellite Strike",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            ),
            (
                "Starlight Training",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Survey Expedition",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Warp Judgment",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Parlor Banquet",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(7),
            ),
            (
                "Solar Flare Salvo",
                3,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(6),
            ),
            (
                "Grand Chronicle",
                4,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(4),
            ),
        ],
    };

    assemble_deck(DeckId::AstralExpress, "Astral Express", commander, &palette)
}

fn build_belobog_citadel() -> CommanderDeckBlueprint {
    const FS: &[KeywordAbility] = &[KeywordAbility::FirstStrike];
    const VIG: &[KeywordAbility] = &[KeywordAbility::Vigilance];
    const FS_VIG: &[KeywordAbility] = &[KeywordAbility::FirstStrike, KeywordAbility::Vigilance];
    const HASTE: &[KeywordAbility] = &[KeywordAbility::Haste];
    const TRAMPLE: &[KeywordAbility] = &[KeywordAbility::Trample];
    const DEF: &[KeywordAbility] = &[KeywordAbility::Defender];
    const MENACE: &[KeywordAbility] = &[KeywordAbility::Menace];
    const NONE: &[KeywordAbility] = &[];

    let commander = commander_card(
        "bl_cmd_gepard",
        "Gepard, Bastion Marshal",
        2,
        &[Color::White, Color::Red],
        (5, 5),
        FS_VIG,
    );

    let palette = DeckPalette {
        prefix: "bl",
        primary: Color::White,
        secondary: Color::Red,
        primary_basic: ("plains", "Plains"),
        secondary_basic: ("mountain", "Mountain"),
        dual_lands: [
            "Qlipoth Fort Command Tower",
            "Snowplain Garrison",
            "Everwinter Rampart",
            "Underworld Forge Gate",
        ],
        rocks: [
            "Geomarrow Lantern",
            "Silvermane Signet",
            "Bastion Brazier",
            "Everwinter Furnace",
            "Landau Shield Emblem",
            "Ironheart Dynamo",
        ],
        creatures: [
            ("Silvermane Recruit", 0, (2, 1), NONE),
            ("Wildfire Runner", 0, (2, 1), HASTE),
            ("Gatehouse Halberdier", 1, (2, 2), FS),
            ("Snowfield Lancer", 1, (3, 1), HASTE),
            ("Bastion Shieldbearer", 1, (1, 4), DEF),
            ("Bronya, Supreme Commander", 2, (3, 4), VIG),
            ("Seele, Phantom Blade", 2, (4, 2), HASTE),
            ("Serval, Storm Mechanic", 2, (3, 3), FS),
            ("Pela, Intel Officer", 1, (2, 2), NONE),
            ("Lynx, Ice Explorer", 1, (2, 3), VIG),
            ("Hook, Mole Captain", 1, (2, 2), MENACE),
            ("Luka, Steel Knuckle", 2, (4, 3), MENACE),
            ("Natasha, Clinic Medic", 2, (2, 4), VIG),
            ("Clara, Hearth Keeper", 2, (2, 3), NONE),
            ("Svarog, Automaton Titan", 3, (5, 5), TRAMPLE),
            ("Geomarrow Bombardier", 2, (3, 2), HASTE),
            ("Furnace Berserker", 2, (4, 2), MENACE),
            ("Wallguard Captain", 2, (2, 5), DEF),
            ("Citadel Cavalry", 2, (3, 3), FS),
            ("Icebreak Vanguard", 2, (4, 3), TRAMPLE),
            ("Frostbite Grenadier", 2, (3, 2), HASTE),
            ("Rampart Exemplar", 3, (4, 4), VIG),
            ("Crimson Banner Knight", 3, (4, 3), FS_VIG),
            ("Automaton Hound", 1, (2, 1), HASTE),
            ("Automaton Grizzly", 3, (4, 5), TRAMPLE),
            ("Engine of Creation", 4, (6, 6), TRAMPLE),
            ("Qlipoth Honor Paladin", 3, (4, 4), FS),
            (
                "Everwinter Dragon",
                4,
                (5, 4),
                &[KeywordAbility::Flying, KeywordAbility::Haste],
            ),
            ("Emberforge Goliath", 4, (6, 5), MENACE),
            ("Silvermane Warlord", 4, (5, 5), FS_VIG),
            (
                "Searing Lance Angel",
                4,
                (5, 4),
                &[KeywordAbility::Flying, KeywordAbility::FirstStrike],
            ),
            ("Glacier Breaker Mech", 5, (7, 6), TRAMPLE),
            ("Sunlit Citadel Champion", 5, (6, 6), VIG),
            ("Blazing Vanguard Titan", 5, (7, 5), HASTE),
        ],
        instants: [
            (
                "Geomarrow Bolt",
                1,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(4),
            ),
            (
                "Shield Wall",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(5),
            ),
            (
                "Rallying Cry",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Silvermane Execute",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Wildfire Spark",
                1,
                TargetRequirement::AnyPlayer,
                AbilityEffectKind::DealDamage(3),
            ),
            (
                "Field Ration",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(1),
            ),
            (
                "Scorching Volley",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            ),
            (
                "Bastion Rebuke",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Combat Drill",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Furnace Surge",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Ember Strike",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(4),
            ),
            (
                "Iron Resolve",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(4),
            ),
        ],
        sorceries: [
            (
                "Artillery Barrage",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(6),
            ),
            (
                "Martial Purge",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Citadel Reinforce",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Forge Blessing",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(5),
            ),
            (
                "Siege Hammer",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Banner Charge",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Underworld Raid",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            ),
            (
                "Dispatch Order",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Qlipoth Verdict",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Pyre Cannonade",
                3,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(7),
            ),
            (
                "Triumphant Feast",
                3,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(8),
            ),
        ],
    };

    assemble_deck(
        DeckId::BelobogCitadel,
        "Jarilo-VI - Belobog",
        commander,
        &palette,
    )
}

fn build_xianzhou_luofu() -> CommanderDeckBlueprint {
    const DT: &[KeywordAbility] = &[KeywordAbility::Deathtouch];
    const TRAMPLE: &[KeywordAbility] = &[KeywordAbility::Trample];
    const MENACE: &[KeywordAbility] = &[KeywordAbility::Menace];
    const REACH: &[KeywordAbility] = &[KeywordAbility::Reach];
    const LL: &[KeywordAbility] = &[KeywordAbility::Lifelink];
    const TRAMPLE_MENACE: &[KeywordAbility] = &[KeywordAbility::Trample, KeywordAbility::Menace];
    const DT_LL: &[KeywordAbility] = &[KeywordAbility::Deathtouch, KeywordAbility::Lifelink];
    const NONE: &[KeywordAbility] = &[];

    let commander = commander_card(
        "xz_cmd_jingyuan",
        "Jing Yuan, Lightning Vanguard",
        3,
        &[Color::Black, Color::Green],
        (6, 6),
        TRAMPLE_MENACE,
    );

    let palette = DeckPalette {
        prefix: "xz",
        primary: Color::Black,
        secondary: Color::Green,
        primary_basic: ("swamp", "Swamp"),
        secondary_basic: ("forest", "Forest"),
        dual_lands: [
            "Seat of Divine Foresight",
            "Ambrosial Arbor Grove",
            "Artisanship Dock",
            "Divination Courtyard",
        ],
        rocks: [
            "Jade Abacus",
            "Cloud Knight Seal",
            "Star-Skiff Core",
            "Arbor Sap Vessel",
            "Lightning Lord Relic",
            "Luofu Astrolabe",
        ],
        creatures: [
            ("Cloud Knight Initiate", 0, (1, 1), DT),
            ("Arbor Sprout", 0, (1, 2), REACH),
            ("Blade, Mara-Struck", 2, (4, 3), MENACE),
            ("Kafka, Whisper Weaver", 2, (3, 3), DT_LL),
            ("Fu Xuan, Matrix Seer", 2, (2, 5), REACH),
            ("Qingque, Tile Tactician", 1, (2, 2), NONE),
            ("Tingyun, Amicassador", 1, (2, 2), LL),
            ("Sushang, Phoenix Squire", 2, (3, 3), TRAMPLE),
            (
                "Yanqing, Frost Prodigy",
                2,
                (3, 2),
                &[KeywordAbility::FirstStrike],
            ),
            ("Luocha, Coffin Bearer", 2, (3, 4), LL),
            ("Bailu, Dragon Healer", 2, (2, 4), LL),
            ("Yukong, Helm Master", 2, (3, 3), REACH),
            ("Xueyi, Ten-Lords Judge", 2, (3, 2), DT),
            ("Hanya, Script Warden", 2, (2, 4), DT),
            ("Huohuo, Tail Keeper", 1, (2, 2), NONE),
            ("Jade Root Stalker", 1, (2, 2), DT),
            ("Mara Stalker", 2, (3, 2), MENACE),
            ("Scalegorge Guardian", 2, (3, 4), REACH),
            ("Sanctus Medicus Zealot", 2, (3, 3), LL),
            ("Abundance Treant", 3, (4, 5), TRAMPLE),
            ("Vidyadhara Sentinel", 2, (2, 5), REACH),
            ("Spirit Viper", 1, (1, 3), DT),
            ("Bamboo Spear Lancer", 2, (4, 2), TRAMPLE),
            (
                "Dreadwing Crow",
                2,
                (3, 2),
                &[KeywordAbility::Flying, KeywordAbility::Deathtouch],
            ),
            ("Cloudbeast Ravager", 3, (5, 4), TRAMPLE),
            ("Ten-Lords Executioner", 3, (4, 4), DT),
            ("Lightning Lord Avatar", 4, (6, 5), TRAMPLE_MENACE),
            ("Grove Behemoth", 4, (6, 6), TRAMPLE),
            ("Nightmare Qilin", 3, (4, 3), MENACE),
            ("Elder Arbor Hydra", 4, (5, 6), REACH),
            ("Sovereign of Abundance", 5, (6, 7), LL),
            ("Shadeblade Leviathan", 5, (7, 5), MENACE),
            ("Ancient Dragon Wyrm", 5, (7, 6), TRAMPLE),
            ("Star-Crusher Titan", 5, (8, 6), TRAMPLE),
        ],
        instants: [
            (
                "Ten-Lords Sentence",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Vitality Tonic",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(5),
            ),
            (
                "Divination Draw",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Venom Dart",
                1,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(3),
            ),
            (
                "Root Growth",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Shadow Purge",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Arbor Renewal",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(6),
            ),
            (
                "Tactical Insight",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(1),
            ),
            (
                "Mara Execution",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Thunderstrike",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(4),
            ),
            (
                "Jade Blessing",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Ancestral Lore",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
        ],
        sorceries: [
            (
                "Bounty of the Arbor",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Sever the Thread",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Abundance Rite",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(7),
            ),
            (
                "Viper Swarm",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            ),
            (
                "Martial Evolution",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Judgment of Scales",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Matrix Consultation",
                3,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(3),
            ),
            (
                "Spring Blossom",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(6),
            ),
            (
                "Lightning Verdict",
                3,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(6),
            ),
            (
                "Doom of Mara",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Scroll of Foresight",
                4,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(4),
            ),
        ],
    };

    assemble_deck(DeckId::XianzhouLuofu, "Xianzhou Luofu", commander, &palette)
}

fn build_penacony_reverie() -> CommanderDeckBlueprint {
    const FLY: &[KeywordAbility] = &[KeywordAbility::Flying];
    const LL: &[KeywordAbility] = &[KeywordAbility::Lifelink];
    const FLY_LL: &[KeywordAbility] = &[KeywordAbility::Flying, KeywordAbility::Lifelink];
    const DT: &[KeywordAbility] = &[KeywordAbility::Deathtouch];
    const MENACE: &[KeywordAbility] = &[KeywordAbility::Menace];
    const FLY_MENACE: &[KeywordAbility] = &[KeywordAbility::Flying, KeywordAbility::Menace];
    const VIG: &[KeywordAbility] = &[KeywordAbility::Vigilance];
    const NONE: &[KeywordAbility] = &[];

    let commander = commander_card(
        "pn_cmd_blackswan",
        "Black Swan, Dream Archivist",
        2,
        &[Color::Blue, Color::Black],
        (4, 5),
        FLY_LL,
    );

    let palette = DeckPalette {
        prefix: "pn",
        primary: Color::Blue,
        secondary: Color::Black,
        primary_basic: ("island", "Island"),
        secondary_basic: ("swamp", "Swamp"),
        dual_lands: [
            "Reverie Hotel Command Tower",
            "Golden Hour Promenade",
            "Dewlight Pavilion",
            "Dreamflux Reef",
        ],
        rocks: [
            "Aideen Token",
            "Clockie Pocketwatch",
            "Memokeeper Vial",
            "Dreamscape Chalice",
            "Harmony Signet",
            "Lucid Pendulum",
        ],
        creatures: [
            ("Dream Bubble Sprite", 0, (1, 1), FLY),
            ("Midnight Butler", 0, (1, 1), DT),
            ("Robin, Celestial Song", 2, (3, 3), FLY_LL),
            ("Sunday, Choir Arbiter", 2, (3, 4), FLY),
            (
                "Acheron, Silent Edge",
                3,
                (5, 3),
                &[KeywordAbility::Deathtouch, KeywordAbility::FirstStrike],
            ),
            ("Aventurine, High Roller", 2, (3, 3), VIG),
            ("Sparkle, Masked Trickster", 1, (2, 2), MENACE),
            ("Gallagher, Lounge Keeper", 2, (3, 4), LL),
            ("Misha, Bellhop", 1, (2, 2), NONE),
            ("Firefly, Ember Pilot", 2, (4, 3), FLY),
            ("Velvet Phantom", 1, (2, 1), FLY),
            ("Clockwork Assassin", 1, (2, 2), DT),
            ("Gilded Illusion", 2, (3, 2), FLY),
            ("Memory Siphon", 2, (2, 3), LL),
            ("Nocturne Singer", 2, (2, 4), FLY),
            ("Neon Alley Stalker", 2, (3, 2), MENACE),
            ("Suite Concierge", 1, (2, 3), NONE),
            ("Chandelier Gargoyle", 2, (3, 3), FLY),
            ("Mirror Gallery Spy", 2, (2, 2), DT),
            ("Stained Glass Angel", 3, (3, 4), FLY_LL),
            ("Velvet Vault Wraith", 3, (4, 3), MENACE),
            ("Arcana Curator", 2, (2, 4), NONE),
            ("Dreamtide Serpent", 3, (4, 4), FLY),
            ("Gloomwave Siren", 2, (3, 2), FLY),
            ("Shadow Casino Dealer", 2, (3, 3), DT),
            ("Ballroom Revenant", 3, (4, 4), LL),
            ("Grand Opera Sphinx", 4, (5, 5), FLY),
            ("Twilight Chanteuse", 3, (4, 3), FLY_LL),
            ("Ebon Clockwork Drake", 4, (5, 4), FLY_MENACE),
            ("Deep Sleep Nightmare", 4, (6, 4), MENACE),
            ("Memory Ocean Leviathan", 5, (6, 6), FLY),
            ("Silent Curtain Sovereign", 4, (5, 5), DT),
            ("Astral Waltz Dragon", 5, (6, 5), FLY_LL),
            ("Apex of the Dreamscape", 5, (7, 6), FLY_MENACE),
        ],
        instants: [
            (
                "Peek Behind Veil",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(1),
            ),
            (
                "Nightcap Drain",
                1,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(3),
            ),
            (
                "Curtain Call",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Lucid Dream",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Shattered Glass",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Velvet Comfort",
                1,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(5),
            ),
            (
                "Arcana Shift",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Encore Whisper",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(4),
            ),
            (
                "Midnight Recall",
                2,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Erase Memory",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Golden Slumber",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(6),
            ),
            (
                "Starlit Tempo",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
        ],
        sorceries: [
            (
                "Read the Arcana",
                1,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(2),
            ),
            (
                "Sweep the Stage",
                2,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Champagne Toast",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(6),
            ),
            (
                "Dream Drain",
                2,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            ),
            (
                "Spotlight Boost",
                1,
                TargetRequirement::Creature,
                AbilityEffectKind::AddPlusOneCounter,
            ),
            (
                "Banish the Illusion",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Grand Chronicle",
                3,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(3),
            ),
            (
                "Quiet Rest",
                2,
                TargetRequirement::None,
                AbilityEffectKind::GainLife(7),
            ),
            (
                "Nightmare Chorus",
                3,
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(6),
            ),
            (
                "Silence the Hall",
                3,
                TargetRequirement::Creature,
                AbilityEffectKind::DestroyTarget,
            ),
            (
                "Infinite Reverie",
                4,
                TargetRequirement::None,
                AbilityEffectKind::DrawCards(4),
            ),
        ],
    };

    assemble_deck(
        DeckId::PenaconyReverie,
        "Penacony - The Reverie",
        commander,
        &palette,
    )
}
