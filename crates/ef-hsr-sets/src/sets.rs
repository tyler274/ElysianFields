//! Playable HSR planetary card specifications and catalog constructors.

use std::borrow::Cow;

use ef_mtg_rules::{CardDef, CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::mechanics::{
    BossPhaseSaga, BossPhaseSpec, CardRarity, CardRole, ElementalType, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};

/// Complete headless specification for an HSR card bridging into `ef-mtg-rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrCardSpec {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Display card name.
    pub name: String,
    /// Set code containing this card.
    pub set: HsrSetCode,
    /// Print rarity tier.
    pub rarity: CardRarity,
    /// Narrative and mechanical role.
    pub role: CardRole,
    /// Primary HSR Path identity.
    pub path: PathIdentity,
    /// Optional combat element associated with this card.
    pub element: Option<ElementalType>,
    /// Card's MTG color identity bitmask.
    pub color_identity: ColorIdentity,
    /// Whether this card is legendary.
    pub is_legendary: bool,
    /// Whether rules text designates this card as eligible to be a Commander.
    pub can_be_commander: bool,
    /// Optional printed `(power, toughness)` for creature cards.
    pub power_toughness: Option<(i32, i32)>,
    /// Optional Weakness Break toughness gauge.
    pub toughness_bar: Option<ToughnessBar>,
    /// Optional signature Ultimate gauge.
    pub ultimate: Option<UltimateGauge>,
    /// Optional multi-phase boss Saga tracker.
    pub boss_saga: Option<BossPhaseSaga>,
    /// Concise rules text summary.
    pub rules_summary: String,
}

impl HsrCardSpec {
    /// Returns an ASCII-safe display name for UI/HUD rendering without mutating
    /// the canonical lookup key [`Self::name`].
    #[must_use]
    pub fn display_name_ascii(&self) -> Cow<'_, str> {
        crate::ascii_safe_display_text(&self.name)
    }

    /// Converts this HSR specification into a core `ef-mtg-rules::CardDef`.
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        let commander_legality =
            if self.can_be_commander || (self.is_legendary && self.power_toughness.is_some()) {
                CommanderLegality::Single
            } else {
                CommanderLegality::NotEligible
            };

        CardDef {
            id: self.id.clone(),
            name: self.name.clone(),
            color_identity: self.color_identity,
            is_legendary: self.is_legendary,
            is_basic_land: false,
            can_be_commander: self.can_be_commander,
            commander_legality,
            power_toughness: self.power_toughness,
        }
    }
}

const fn single(color: Color) -> ColorIdentity {
    ColorIdentity::from_color(color)
}

const fn pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

/// Returns all 16 playable Herta Space Station (`HSS`) cards.
#[must_use]
#[expect(clippy::too_many_lines, reason = "declarative static card catalog")]
pub fn hss_set() -> Vec<HsrCardSpec> {
    vec![
        HsrCardSpec {
            id: CardDefId::new("hss-001"),
            name: "Stelle, Trailblazer of Destruction".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Mythic,
            role: CardRole::Trailblazer,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Physical),
            color_identity: pair(Color::Black, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((3, 3)),
            toughness_bar: Some(ToughnessBar::new(
                60,
                vec![ElementalType::Fire, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(120, "Stardust Ace")),
            boss_saga: None,
            rules_summary:
                "Whenever Stelle attacks, deal 2 damage to a creature or planeswalker. Ultimate chooses single-target or blast Physical strike."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-002"),
            name: "Dan Heng, Astral Archivist".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Rare,
            role: CardRole::Companion,
            path: PathIdentity::Hunt,
            element: Some(ElementalType::Wind),
            color_identity: pair(Color::Blue, Color::Green),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 3)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Lightning, ElementalType::Imaginary],
            )),
            ultimate: Some(UltimateGauge::new(100, "Ethereal Dream")),
            boss_saga: None,
            rules_summary:
                "Haste, vigilance. Whenever a spell targets Dan Heng, he gains +2/+0 and deals bonus Wind damage to slowed foes."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-003"),
            name: "March 7th, Six-Phased Scout".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Rare,
            role: CardRole::Companion,
            path: PathIdentity::Preservation,
            element: Some(ElementalType::Ice),
            color_identity: pair(Color::White, Color::Blue),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((1, 4)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Fire, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(120, "Glacial Cascade")),
            boss_saga: None,
            rules_summary:
                "Grant a target ally a shield counter; whenever a shielded ally is hit, March 7th counterstrikes for 1 Ice damage."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-004"),
            name: "Herta, Genius Society #83".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Rare,
            role: CardRole::Companion,
            path: PathIdentity::Erudition,
            element: Some(ElementalType::Ice),
            color_identity: pair(Color::Blue, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 2)),
            toughness_bar: Some(ToughnessBar::new(
                45,
                vec![ElementalType::Fire, ElementalType::Lightning],
            )),
            ultimate: Some(UltimateGauge::new(110, "It's Magic, I Added Some Magic")),
            boss_saga: None,
            rules_summary:
                "Whenever an opposing creature falls to half toughness or less, Herta triggers a spinning follow-up strike against all enemies."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-005"),
            name: "Asta, Lead Researcher".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Harmony,
            element: Some(ElementalType::Fire),
            color_identity: pair(Color::Red, Color::White),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((1, 3)),
            toughness_bar: Some(ToughnessBar::new(
                45,
                vec![ElementalType::Physical, ElementalType::Ice],
            )),
            ultimate: Some(UltimateGauge::new(120, "Astral Blessing")),
            boss_saga: None,
            rules_summary:
                "Charging stacks boost team power. Ultimate grants haste and +1/+0 to all allied creatures until end of turn."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-006"),
            name: "Arlan, Security Chief".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Lightning),
            color_identity: pair(Color::White, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((3, 2)),
            toughness_bar: Some(ToughnessBar::new(
                45,
                vec![ElementalType::Physical, ElementalType::Ice],
            )),
            ultimate: Some(UltimateGauge::new(110, "Frenzied Punishment")),
            boss_saga: None,
            rules_summary:
                "Pay 2 life to swing with +3/+0 without spending mana. Hits harder the lower your current life total falls."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-007"),
            name: "Kafka, Whisper of Destiny".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Nihility,
            element: Some(ElementalType::Lightning),
            color_identity: pair(Color::Blue, Color::Black),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((3, 3)),
            toughness_bar: Some(ToughnessBar::new(
                60,
                vec![ElementalType::Physical, ElementalType::Imaginary],
            )),
            ultimate: Some(UltimateGauge::new(120, "Twilight Trill")),
            boss_saga: None,
            rules_summary:
                "Whenever an ally attacks a marked enemy, Kafka fires a follow-up Lightning bolt. Ultimate detonates all shock counters immediately."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-008"),
            name: "Silver Wolf, Ether Editor".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Nihility,
            element: Some(ElementalType::Quantum),
            color_identity: pair(Color::Blue, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 2)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Physical, ElementalType::Imaginary],
            )),
            ultimate: Some(UltimateGauge::new(110, "User Banned")),
            boss_saga: None,
            rules_summary:
                "On attack, implant an ally's elemental weakness onto target permanent and apply a defense-shred bug."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-009"),
            name: "Doomsday Beast, Engine of Ruin".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Mythic,
            role: CardRole::Boss,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Imaginary),
            color_identity: pair(Color::Black, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((6, 6)),
            toughness_bar: Some(ToughnessBar::new(
                120,
                vec![
                    ElementalType::Physical,
                    ElementalType::Fire,
                    ElementalType::Wind,
                ],
            )),
            ultimate: Some(UltimateGauge::new(140, "Cataclysmic Convergence")),
            boss_saga: Some(BossPhaseSaga::new(vec![
                BossPhaseSpec {
                    phase_number: 1,
                    title: "Legion Vanguard".to_owned(),
                    hp_threshold: 40,
                    music_track_id: "hoyo-space-walk".to_owned(),
                    stage3d_cue_id: "hss-00-boss-phase-1".to_owned(),
                },
                BossPhaseSpec {
                    phase_number: 2,
                    title: "Dawn of Disaster".to_owned(),
                    hp_threshold: 20,
                    music_track_id: "hoyo-dawn-of-disaster".to_owned(),
                    stage3d_cue_id: "hss-00-boss-phase-2".to_owned(),
                },
            ])),
            rules_summary:
                "Two-phase Boss Saga. At 20 life or less, shifts to Dawn of Disaster, refreshing its core and dealing blast damage each upkeep."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-010"),
            name: "Astral Express".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Mythic,
            role: CardRole::Location,
            path: PathIdentity::Harmony,
            element: None,
            color_identity: ColorIdentity::EMPTY,
            is_legendary: true,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap: add one mana of any color to cast a Companion or Trailblazer. Crew it during combat to ferry allies safely across worlds."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-011"),
            name: "Simulated Universe Terminal".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Rare,
            role: CardRole::Relic,
            path: PathIdentity::Erudition,
            element: None,
            color_identity: single(Color::Blue),
            is_legendary: true,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Once per turn, scry 2 and imprint a Path blessing counter onto a controlled creature."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-012"),
            name: "Star Rail Pass".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Common,
            role: CardRole::Relic,
            path: PathIdentity::Harmony,
            element: None,
            color_identity: ColorIdentity::EMPTY,
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap and sacrifice Star Rail Pass: add one mana of any color and draw a card."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-013"),
            name: "Voidranger Reaver".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Common,
            role: CardRole::Support,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Quantum),
            color_identity: single(Color::Black),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: Some((3, 1)),
            toughness_bar: Some(ToughnessBar::new(
                30,
                vec![ElementalType::Physical, ElementalType::Lightning],
            )),
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "First strike on offense. When Voidranger Reaver dies, target opponent loses 1 life."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-014"),
            name: "Anti-Matter Engine".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Uncommon,
            role: CardRole::Relic,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Fire),
            color_identity: single(Color::Red),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Equipped creature gains +2/+0 and deals 1 additional toughness break damage on weakness hits."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-015"),
            name: "Space Station Corridor".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Common,
            role: CardRole::Location,
            path: PathIdentity::Preservation,
            element: None,
            color_identity: single(Color::White),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap: add White mana. Pay 2 and tap: prevent the next 1 damage dealt to target creature."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("hss-016"),
            name: "Curio Vault".to_owned(),
            set: HsrSetCode::Hss,
            rarity: CardRarity::Uncommon,
            role: CardRole::Location,
            path: PathIdentity::Erudition,
            element: None,
            color_identity: pair(Color::White, Color::Blue),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Enters tapped. Tap: add White or Blue mana. Activate to search the top 3 cards for a Relic."
                    .to_owned(),
        },
    ]
}

/// Returns all 16 playable Jarilo-VI (`JRL`) cards.
#[must_use]
#[expect(clippy::too_many_lines, reason = "declarative static card catalog")]
pub fn jarilo_set() -> Vec<HsrCardSpec> {
    vec![
        HsrCardSpec {
            id: CardDefId::new("jrl-001"),
            name: "Stelle, Trailblazer of Preservation".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Mythic,
            role: CardRole::Trailblazer,
            path: PathIdentity::Preservation,
            element: Some(ElementalType::Fire),
            color_identity: pair(Color::White, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 5)),
            toughness_bar: Some(ToughnessBar::new(
                80,
                vec![ElementalType::Ice, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(120, "War-Flaming Lance")),
            boss_saga: None,
            rules_summary:
                "Taunt, vigilance. Grants allied creatures shield stacks whenever Stelle blocks; Ultimate erupts with a sweeping Fire lance strike."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-002"),
            name: "Bronya, Heir of Belobog".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Harmony,
            element: Some(ElementalType::Wind),
            color_identity: pair(Color::Green, Color::White),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 3)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Fire, ElementalType::Physical],
            )),
            ultimate: Some(UltimateGauge::new(120, "The Belobog March")),
            boss_saga: None,
            rules_summary:
                "Untap target allied creature, cleanse one debuff, and advance it with +2/+1 and haste."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-003"),
            name: "Seele, Wildfire Shadow".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Hunt,
            element: Some(ElementalType::Quantum),
            color_identity: pair(Color::Blue, Color::Black),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((3, 2)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Lightning, ElementalType::Wind],
            )),
            ultimate: Some(UltimateGauge::new(120, "Butterfly Flurry")),
            boss_saga: None,
            rules_summary:
                "Resurgence: whenever Seele defeats a creature in combat, untap her and gain an extra combat swing once per turn."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-004"),
            name: "Gepard, Captain of the Silvermane".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Rare,
            role: CardRole::Companion,
            path: PathIdentity::Preservation,
            element: Some(ElementalType::Ice),
            color_identity: pair(Color::White, Color::Blue),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 5)),
            toughness_bar: Some(ToughnessBar::new(
                75,
                vec![ElementalType::Fire, ElementalType::Lightning],
            )),
            ultimate: Some(UltimateGauge::new(100, "Enduring Bulwark")),
            boss_saga: None,
            rules_summary:
                "Defender until provoked; Ultimate wraps every allied creature in a sturdy frost barrier absorbing the next 3 damage."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-005"),
            name: "Serval, Feverish Mechanic".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Erudition,
            element: Some(ElementalType::Lightning),
            color_identity: pair(Color::Blue, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 3)),
            toughness_bar: Some(ToughnessBar::new(
                50,
                vec![ElementalType::Physical, ElementalType::Wind],
            )),
            ultimate: Some(UltimateGauge::new(100, "Here Comes the Mechanical Fever")),
            boss_saga: None,
            rules_summary:
                "Extends shock counters on all opposing creatures and deals 2 Lightning damage to each shocked foe."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-006"),
            name: "Clara & Svarog, Iron Guardians".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Rare,
            role: CardRole::Companion,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Physical),
            color_identity: pair(Color::Red, Color::White),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((4, 4)),
            toughness_bar: Some(ToughnessBar::new(
                70,
                vec![ElementalType::Lightning, ElementalType::Wind],
            )),
            ultimate: Some(UltimateGauge::new(110, "Promise, Not Command")),
            boss_saga: None,
            rules_summary:
                "Whenever an opposing creature deals damage to Clara & Svarog or an ally, Svarog counterattacks for 3 Physical damage."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-007"),
            name: "Natasha, Underworld Doctor".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Abundance,
            element: Some(ElementalType::Physical),
            color_identity: pair(Color::Green, Color::White),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((1, 4)),
            toughness_bar: Some(ToughnessBar::new(
                45,
                vec![ElementalType::Lightning, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(90, "Gift of Rebirth")),
            boss_saga: None,
            rules_summary:
                "Remove a stun or poison counter from target ally and restore 4 life with her Ultimate."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-008"),
            name: "Sampo, Silver-Tongued Broker".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Nihility,
            element: Some(ElementalType::Wind),
            color_identity: pair(Color::Blue, Color::Black),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 2)),
            toughness_bar: Some(ToughnessBar::new(
                45,
                vec![ElementalType::Fire, ElementalType::Imaginary],
            )),
            ultimate: Some(UltimateGauge::new(120, "Surprise Present")),
            boss_saga: None,
            rules_summary:
                "Deals bouncing Wind shear hits that stack attrition counters and amplify damage over time."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-009"),
            name: "Hook, Boss of the Moles".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Common,
            role: CardRole::Companion,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Fire),
            color_identity: single(Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 2)),
            toughness_bar: Some(ToughnessBar::new(
                40,
                vec![ElementalType::Ice, ElementalType::Wind],
            )),
            ultimate: Some(UltimateGauge::new(120, "Boom! Here Comes the Fire!")),
            boss_saga: None,
            rules_summary:
                "Ignites burn counters on targets; deals bonus Fire damage whenever striking a burning creature."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-010"),
            name: "Pela, Silvermane Intelligence".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Uncommon,
            role: CardRole::Companion,
            path: PathIdentity::Nihility,
            element: Some(ElementalType::Ice),
            color_identity: single(Color::Blue),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((1, 3)),
            toughness_bar: Some(ToughnessBar::new(
                40,
                vec![ElementalType::Fire, ElementalType::Lightning],
            )),
            ultimate: Some(UltimateGauge::new(110, "Zone Suppression")),
            boss_saga: None,
            rules_summary:
                "Strip one beneficial buff counter from target foe and apply exposed armor reduction across the board."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-011"),
            name: "Cocolia, Mother of Deception".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Mythic,
            role: CardRole::Boss,
            path: PathIdentity::Remembrance,
            element: Some(ElementalType::Ice),
            color_identity: pair(Color::Blue, Color::Black),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((5, 6)),
            toughness_bar: Some(ToughnessBar::new(
                140,
                vec![
                    ElementalType::Fire,
                    ElementalType::Lightning,
                    ElementalType::Quantum,
                ],
            )),
            ultimate: Some(UltimateGauge::new(140, "Last Choir of Genesis")),
            boss_saga: Some(BossPhaseSaga::new(vec![
                BossPhaseSpec {
                    phase_number: 1,
                    title: "Eternal Freeze".to_owned(),
                    hp_threshold: 40,
                    music_track_id: "hoyo-eternal-freeze".to_owned(),
                    stage3d_cue_id: "jarilo-01-boss-phase-1".to_owned(),
                },
                BossPhaseSpec {
                    phase_number: 2,
                    title: "Stellaron Ascension".to_owned(),
                    hp_threshold: 20,
                    music_track_id: "hoyo-wildfire".to_owned(),
                    stage3d_cue_id: "jarilo-01-boss-phase-2".to_owned(),
                },
            ])),
            rules_summary:
                "Two-phase Boss Saga. At 20 life or less, channels the Stellaron into Wildfire, tapping down foes and conjuring ice lances."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-012"),
            name: "Engine of Creation".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Mythic,
            role: CardRole::Relic,
            path: PathIdentity::Preservation,
            element: Some(ElementalType::Physical),
            color_identity: pair(Color::White, Color::Red),
            is_legendary: true,
            can_be_commander: false,
            power_toughness: Some((8, 8)),
            toughness_bar: Some(ToughnessBar::new(
                100,
                vec![ElementalType::Lightning, ElementalType::Quantum],
            )),
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Colossal artifact construct that awakens once three Preservation or Geomarrow permanents are controlled."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-013"),
            name: "Belobog Great Wall".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Common,
            role: CardRole::Location,
            path: PathIdentity::Preservation,
            element: None,
            color_identity: single(Color::White),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap: add White mana. Silvermane defenders you control gain +0/+1 while Belobog Great Wall is untapped."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-014"),
            name: "Underworld Fight Club".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Uncommon,
            role: CardRole::Location,
            path: PathIdentity::Destruction,
            element: None,
            color_identity: single(Color::Red),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap: add Red mana. Pay 1 and tap: two target creatures fight; the survivor gains 10 Ultimate energy."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-015"),
            name: "Geomarrow Vein".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Common,
            role: CardRole::Relic,
            path: PathIdentity::Abundance,
            element: None,
            color_identity: single(Color::Green),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap: add Green mana or thaw one stun counter from an allied creature."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("jrl-016"),
            name: "Eternal Freeze".to_owned(),
            set: HsrSetCode::Jrl,
            rarity: CardRarity::Rare,
            role: CardRole::Event,
            path: PathIdentity::Remembrance,
            element: Some(ElementalType::Ice),
            color_identity: single(Color::Blue),
            is_legendary: false,
            can_be_commander: false,
            power_toughness: None,
            toughness_bar: None,
            ultimate: None,
            boss_saga: None,
            rules_summary:
                "Tap all opposing creatures and place one stun counter on each creature that was already damaged this turn."
                    .to_owned(),
        },
    ]
}

/// Returns the 5 allied-pair Penacony (`PNC`) designated commanders.
#[must_use]
pub fn penacony_designated_commanders() -> Vec<HsrCardSpec> {
    vec![
        HsrCardSpec {
            id: CardDefId::new("pnc-001"),
            name: "Sunday, Choir of Order".to_owned(),
            set: HsrSetCode::Pnc,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Harmony,
            element: Some(ElementalType::Imaginary),
            color_identity: pair(Color::White, Color::Blue),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 4)),
            toughness_bar: Some(ToughnessBar::new(
                80,
                vec![ElementalType::Physical, ElementalType::Lightning],
            )),
            ultimate: Some(UltimateGauge::new(130, "Ode to Caress and Scar")),
            boss_saga: None,
            rules_summary:
                "Allied WU designated commander. Advance target ally's turn action and charge its Ultimate gauge while weaving protective choir wards."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("pnc-002"),
            name: "Aventurine of Stratagems".to_owned(),
            set: HsrSetCode::Pnc,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Preservation,
            element: Some(ElementalType::Imaginary),
            color_identity: pair(Color::Blue, Color::Black),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((3, 4)),
            toughness_bar: Some(ToughnessBar::new(
                75,
                vec![ElementalType::Ice, ElementalType::Lightning],
            )),
            ultimate: Some(UltimateGauge::new(110, "Roulette Shark")),
            boss_saga: None,
            rules_summary:
                "Allied UB designated commander. Accumulate wager stacks whenever shields absorb damage; at 7 stacks trigger a follow-up barrage."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("pnc-003"),
            name: "Firefly, the Stowaway".to_owned(),
            set: HsrSetCode::Pnc,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Fire),
            color_identity: pair(Color::Black, Color::Red),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((4, 3)),
            toughness_bar: Some(ToughnessBar::new(
                70,
                vec![ElementalType::Physical, ElementalType::Imaginary],
            )),
            ultimate: Some(UltimateGauge::new(240, "Complete Combustion")),
            boss_saga: None,
            rules_summary:
                "Allied BR designated commander. Implants Fire weakness on combat entry and unleashes Super Break surges during Complete Combustion."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("pnc-004"),
            name: "Duke Ifrit Inferno".to_owned(),
            set: HsrSetCode::Pnc,
            rarity: CardRarity::Mythic,
            role: CardRole::Boss,
            path: PathIdentity::Destruction,
            element: Some(ElementalType::Fire),
            color_identity: pair(Color::Red, Color::Green),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((5, 4)),
            toughness_bar: Some(ToughnessBar::new(
                90,
                vec![ElementalType::Ice, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(140, "Fetters of Ever-Flame")),
            boss_saga: None,
            rules_summary:
                "Allied RG designated commander. Every follow-up hit ignites Ever-Flame counters that scale trample and burn damage."
                    .to_owned(),
        },
        HsrCardSpec {
            id: CardDefId::new("pnc-005"),
            name: "Robin, Voice of Harmony".to_owned(),
            set: HsrSetCode::Pnc,
            rarity: CardRarity::Mythic,
            role: CardRole::Companion,
            path: PathIdentity::Harmony,
            element: Some(ElementalType::Physical),
            color_identity: pair(Color::Green, Color::White),
            is_legendary: true,
            can_be_commander: true,
            power_toughness: Some((2, 4)),
            toughness_bar: Some(ToughnessBar::new(
                60,
                vec![ElementalType::Fire, ElementalType::Quantum],
            )),
            ultimate: Some(UltimateGauge::new(160, "Vox Harmonique, Opus Cosmique")),
            boss_saga: None,
            rules_summary:
                "Allied GW designated commander. Grants anthems while singing and fires synchronized resonance damage after every ally attack."
                    .to_owned(),
        },
    ]
}

/// Returns the combined 37-card catalog across HSS (16), Jarilo-VI (16), and Penacony (5).
#[must_use]
pub fn full_catalog() -> Vec<HsrCardSpec> {
    let mut cards = hss_set();
    cards.extend(jarilo_set());
    cards.extend(penacony_designated_commanders());
    cards
}
