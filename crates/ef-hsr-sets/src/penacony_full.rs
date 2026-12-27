//! Full 246-card (247-face) Penacony Allied-Pair Commander Draft Set (`PEN`).
//!
//! Includes typed [`CardAssetDescriptor`] metadata for 2D/3D/audio generation
//! alongside core [`HsrCardSpec`] definitions convertible into `ef-mtg-rules::CardDef`.
//! *Stellaron Hunter Firefly* // *Stellaron Hunter SAM* is modeled as a single
//! double-faced card (`246` unique cards, `247` total faces).

use ef_mtg_rules::{CardDef, CardDefId, Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::mechanics::{
    BossPhaseSaga, BossPhaseSpec, CardRarity, CardRole, ElementalType, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};
use crate::sets::HsrCardSpec;

/// Total unique card definitions in the full Penacony (`PEN`) draft set.
pub const PENACONY_SET_SIZE: usize = 246;

/// Total printed card faces in the full Penacony (`PEN`) draft set (including DFC back faces).
pub const PENACONY_FACE_COUNT: usize = 247;

/// 3D tabletop summon representation archetype for a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Summon3dArchetype {
    /// Flat beveled card slab only.
    CardSlabOnly,
    /// Skinned humanoid hologram summon proxy.
    HumanoidHologram,
    /// Scaled boss avatar encounter rig.
    BossAvatar,
    /// Rigid 3D relic, vehicle, or curio prop.
    RelicProp,
    /// Particle-driven dreamscape VFX volume.
    DreamscapeVfx,
}

/// Visual card frame theme used by 2D SVG/PNG and shader generators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardFrameTheme {
    /// Standard single-color frame.
    StandardColor,
    /// Gold frame for allied-pair and multicolor cards.
    AlliedGold,
    /// Transforming double-faced dreamscape frame.
    DreamscapeDfc,
    /// Metallic frame for colorless curios and locations.
    ColorlessCurio,
    /// Multi-phase boss Saga frame.
    BossSagaFrame,
    /// Ornate Astral Express / showcase relic frame.
    AstralRelic,
}

/// Typed 2D/3D/audio asset production metadata attached to a Penacony card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAssetDescriptor {
    /// Printed collector number (`PEN-001`..`PEN-246`).
    pub collector_number: String,
    /// Whether this card is one of the 5 allied-pair designated commanders.
    pub is_designated_commander: bool,
    /// Optional back-face name for double-faced cards.
    pub back_face_name: Option<String>,
    /// Primary RGB palette swatch for procedural art and VFX tinting.
    pub art_palette_hex: [u8; 3],
    /// Visual frame theme selector.
    pub frame_theme: CardFrameTheme,
    /// 3D tabletop summon archetype selector.
    pub summon_3d_archetype: Summon3dArchetype,
    /// Optional cloth/hosiery simulation sidecar preset key for character art.
    pub hosiery_preset_key: Option<String>,
    /// Summon and impact VFX preset key.
    pub vfx_preset_key: String,
    /// Procedural/banked audio SFX profile key.
    pub audio_sfx_profile: String,
    /// Optional character voice cue identifier.
    pub voice_actor_cue_id: Option<String>,
    /// Optional OST stem identifier linked to this card.
    pub ost_stem_id: Option<String>,
}

/// Combined headless rules specification and asset descriptor for one Penacony card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PenaconyCardRecord {
    /// Core HSR card rules specification.
    pub spec: HsrCardSpec,
    /// Asset production descriptor for 2D/3D/audio generation.
    pub assets: CardAssetDescriptor,
}

impl PenaconyCardRecord {
    /// Returns an ASCII-safe display name for UI/HUD rendering without mutating
    /// the canonical lookup key [`HsrCardSpec::name`].
    #[must_use]
    pub fn display_name_ascii(&self) -> std::borrow::Cow<'_, str> {
        self.spec.display_name_ascii()
    }

    /// Converts this record's rules specification into `ef-mtg-rules::CardDef`.
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        self.spec.to_card_def()
    }

    /// Returns `2` for double-faced cards and `1` for single-faced cards.
    #[must_use]
    pub const fn face_count(&self) -> usize {
        if self.assets.back_face_name.is_some() {
            2
        } else {
            1
        }
    }
}

/// Per-color-bucket counts within a single rarity tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RarityColorBreakdown {
    /// Mono-white cards.
    pub white: usize,
    /// Mono-blue cards.
    pub blue: usize,
    /// Mono-black cards.
    pub black: usize,
    /// Mono-red cards.
    pub red: usize,
    /// Mono-green cards.
    pub green: usize,
    /// Colorless cards.
    pub colorless: usize,
    /// Bicolor cards.
    pub bicolor: usize,
}

impl RarityColorBreakdown {
    /// Returns the sum of all cards in this rarity tier.
    #[must_use]
    pub const fn total(self) -> usize {
        self.white + self.blue + self.black + self.red + self.green + self.colorless + self.bicolor
    }
}

/// Summary distribution statistics for the full Penacony (`PEN`) set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PenaconySetStats {
    /// Total unique card definitions (`246`).
    pub total_cards: usize,
    /// Total card faces including DFC back faces (`247`).
    pub total_faces: usize,
    /// Number of designated allied-pair commanders (`5`).
    pub designated_commanders: usize,
    /// Number of double-faced cards (`1`).
    pub double_faced_cards: usize,
    /// Common tier color breakdown (`100`).
    pub common: RarityColorBreakdown,
    /// Uncommon tier color breakdown (`80`).
    pub uncommon: RarityColorBreakdown,
    /// Rare tier color breakdown (`50`).
    pub rare: RarityColorBreakdown,
    /// Mythic tier color breakdown (`16`).
    pub mythic: RarityColorBreakdown,
}

#[derive(Clone, Copy)]
enum Bucket {
    W,
    U,
    B,
    R,
    G,
    C,
    Wu,
    Ub,
    Br,
    Rg,
    Gw,
}

impl Bucket {
    const fn identity(self) -> ColorIdentity {
        match self {
            Self::W => ColorIdentity::from_color(Color::White),
            Self::U => ColorIdentity::from_color(Color::Blue),
            Self::B => ColorIdentity::from_color(Color::Black),
            Self::R => ColorIdentity::from_color(Color::Red),
            Self::G => ColorIdentity::from_color(Color::Green),
            Self::C => ColorIdentity::EMPTY,
            Self::Wu => ColorIdentity::from_color(Color::White)
                .union(ColorIdentity::from_color(Color::Blue)),
            Self::Ub => ColorIdentity::from_color(Color::Blue)
                .union(ColorIdentity::from_color(Color::Black)),
            Self::Br => {
                ColorIdentity::from_color(Color::Black).union(ColorIdentity::from_color(Color::Red))
            }
            Self::Rg => {
                ColorIdentity::from_color(Color::Red).union(ColorIdentity::from_color(Color::Green))
            }
            Self::Gw => ColorIdentity::from_color(Color::Green)
                .union(ColorIdentity::from_color(Color::White)),
        }
    }

    const fn is_bicolor(self) -> bool {
        matches!(self, Self::Wu | Self::Ub | Self::Br | Self::Rg | Self::Gw)
    }

    const fn palette(self) -> [u8; 3] {
        match self {
            Self::W => [242, 232, 200],
            Self::U => [72, 134, 214],
            Self::B => [96, 70, 128],
            Self::R => [212, 78, 66],
            Self::G => [68, 162, 108],
            Self::C => [186, 178, 166],
            Self::Wu => [170, 204, 236],
            Self::Ub => [70, 96, 168],
            Self::Br => [184, 54, 72],
            Self::Rg => [210, 124, 58],
            Self::Gw => [188, 218, 146],
        }
    }

    const fn element(self) -> ElementalType {
        match self {
            Self::W | Self::Wu => ElementalType::Imaginary,
            Self::U | Self::Ub => ElementalType::Ice,
            Self::B => ElementalType::Quantum,
            Self::R | Self::Br => ElementalType::Fire,
            Self::G => ElementalType::Wind,
            Self::Rg => ElementalType::Lightning,
            Self::Gw => ElementalType::Physical,
            Self::C => ElementalType::Physical,
        }
    }

    const fn path(self) -> PathIdentity {
        match self {
            Self::W | Self::Wu => PathIdentity::Preservation,
            Self::U => PathIdentity::Erudition,
            Self::B | Self::Ub => PathIdentity::Nihility,
            Self::R | Self::Br => PathIdentity::Destruction,
            Self::G => PathIdentity::Abundance,
            Self::Rg => PathIdentity::Elation,
            Self::Gw => PathIdentity::Harmony,
            Self::C => PathIdentity::Remembrance,
        }
    }
}

#[derive(Clone, Copy)]
struct CardSeed {
    name: &'static str,
    rarity: CardRarity,
    bucket: Bucket,
    role: CardRole,
    power_toughness: Option<(i32, i32)>,
    is_legendary: bool,
    is_designated_commander: bool,
    back_face: Option<&'static str>,
    hosiery: Option<&'static str>,
    summary: &'static str,
}

const fn c(
    name: &'static str,
    bucket: Bucket,
    role: CardRole,
    pt: Option<(i32, i32)>,
    summary: &'static str,
) -> CardSeed {
    CardSeed {
        name,
        rarity: CardRarity::Common,
        bucket,
        role,
        power_toughness: pt,
        is_legendary: false,
        is_designated_commander: false,
        back_face: None,
        hosiery: None,
        summary,
    }
}

const fn u(
    name: &'static str,
    bucket: Bucket,
    role: CardRole,
    pt: Option<(i32, i32)>,
    summary: &'static str,
) -> CardSeed {
    CardSeed {
        name,
        rarity: CardRarity::Uncommon,
        bucket,
        role,
        power_toughness: pt,
        is_legendary: false,
        is_designated_commander: false,
        back_face: None,
        hosiery: None,
        summary,
    }
}

const fn r(
    name: &'static str,
    bucket: Bucket,
    role: CardRole,
    pt: Option<(i32, i32)>,
    is_legendary: bool,
    summary: &'static str,
) -> CardSeed {
    CardSeed {
        name,
        rarity: CardRarity::Rare,
        bucket,
        role,
        power_toughness: pt,
        is_legendary,
        is_designated_commander: false,
        back_face: None,
        hosiery: None,
        summary,
    }
}

const fn m(
    name: &'static str,
    bucket: Bucket,
    role: CardRole,
    pt: Option<(i32, i32)>,
    is_legendary: bool,
    summary: &'static str,
) -> CardSeed {
    CardSeed {
        name,
        rarity: CardRarity::Mythic,
        bucket,
        role,
        power_toughness: pt,
        is_legendary,
        is_designated_commander: false,
        back_face: None,
        hosiery: None,
        summary,
    }
}

const fn as_commander(mut seed: CardSeed, back_face: Option<&'static str>) -> CardSeed {
    seed.is_legendary = true;
    seed.is_designated_commander = true;
    seed.back_face = back_face;
    seed
}

const fn with_hosiery(mut seed: CardSeed, key: &'static str) -> CardSeed {
    seed.hosiery = Some(key);
    seed
}

// Ordered: Common (100), Uncommon (80), Rare (50), Mythic (16) = 246 unique cards (247 faces).
const PENACONY_SEEDS: &[CardSeed] = &[
    // ===== COMMON WHITE (18) =====
    c(
        "Catering Manager",
        Bucket::W,
        CardRole::Support,
        Some((2, 2)),
        "Creates a Food token on entry to sustain Golden Hour patrons.",
    ),
    c(
        "Disenchant",
        Bucket::W,
        CardRole::Event,
        None,
        "Destroy target artifact or enchantment.",
    ),
    c(
        "Dissipate into Dream",
        Bucket::W,
        CardRole::Event,
        None,
        "Exile target attacking or blocking creature from the Dreamscape.",
    ),
    c(
        "Family Reunion",
        Bucket::W,
        CardRole::Event,
        None,
        "Return a creature card from your graveyard to your hand and gain 2 life.",
    ),
    c(
        "Final Reharsal",
        Bucket::W,
        CardRole::Event,
        None,
        "Tap up to two creatures before the curtain rises on the Harmony festival.",
    ),
    with_hosiery(
        c(
            "Lady Cash",
            Bucket::W,
            CardRole::Support,
            Some((1, 3)),
            "Generates a Treasure token whenever two or more allies enter under your control.",
        ),
        "penacony_jade_emerald_sheer",
    ),
    c(
        "Moment of Valor",
        Bucket::W,
        CardRole::Event,
        None,
        "Target creature gets +2/+2 and gains vigilance until end of turn.",
    ),
    c(
        "Pepeshi Strategist",
        Bucket::W,
        CardRole::Support,
        Some((2, 1)),
        "First strike; grants +0/+1 to blocking Pepeshi allies.",
    ),
    c(
        "Posh Origami Bird",
        Bucket::W,
        CardRole::Support,
        Some((1, 2)),
        "Flying. Scry 1 when it enters the Dreamscape.",
    ),
    c(
        "Raise the Alarm",
        Bucket::W,
        CardRole::Event,
        None,
        "Create two 1/1 white Family Guard creature tokens.",
    ),
    c(
        "Sanctum Gargoyle",
        Bucket::W,
        CardRole::Support,
        Some((2, 3)),
        "Flying. Returns an artifact card from your graveyard to hand on entry.",
    ),
    c(
        "Special Brew",
        Bucket::W,
        CardRole::Relic,
        None,
        "Sacrifice Special Brew to gain 4 life and cleanse a stun counter.",
    ),
    c(
        "Spring Loader",
        Bucket::W,
        CardRole::Support,
        Some((1, 2)),
        "Tap to grant target ally +0/+2 and shield until end of turn.",
    ),
    c(
        "Suffocating Protection",
        Bucket::W,
        CardRole::Event,
        None,
        "Prevent all damage dealt to target creature this turn; it cannot attack next turn.",
    ),
    c(
        "Synesthesia Beacon",
        Bucket::W,
        CardRole::Relic,
        None,
        "Tap to translate a keyword counter across allied Harmony creatures.",
    ),
    c(
        "System Purge",
        Bucket::W,
        CardRole::Event,
        None,
        "Exile target tapped creature or damaged relic.",
    ),
    c(
        "Vigilant Cloud Knight",
        Bucket::W,
        CardRole::Support,
        Some((2, 4)),
        "Vigilance. Blocks an additional creature if you hold a shield counter.",
    ),
    c(
        "White Night",
        Bucket::W,
        CardRole::Event,
        None,
        "Your creatures gain +1/+1 and flying until end of turn.",
    ),
    // ===== COMMON BLUE (18) =====
    c(
        "Aha's Blessing",
        Bucket::U,
        CardRole::Event,
        None,
        "Draw two cards, then put a card from your hand onto your library unless you laugh.",
    ),
    c(
        "Anticipate",
        Bucket::U,
        CardRole::Event,
        None,
        "Look at the top three cards of your library; put one into hand.",
    ),
    c(
        "Anticipated Procrastination",
        Bucket::U,
        CardRole::Event,
        None,
        "Return target nonland permanent to its owner's hand; draw a card.",
    ),
    c(
        "Asleep Within the Dream",
        Bucket::U,
        CardRole::Event,
        None,
        "Enchanted creature loses abilities and stays tapped during upkeep.",
    ),
    c(
        "Aurumaton Gatekeeper",
        Bucket::U,
        CardRole::Support,
        Some((2, 4)),
        "Enters with a Sanction counter; spends it to tap an opposing attacker.",
    ),
    c(
        "Bloodhound Family Veteran",
        Bucket::U,
        CardRole::Support,
        Some((2, 3)),
        "Flash. Gains +1/+0 whenever an opponent casts a spell on your turn.",
    ),
    c(
        "Brainstorm",
        Bucket::U,
        CardRole::Event,
        None,
        "Draw three cards, then place two cards from your hand on top of your library.",
    ),
    c(
        "Cartoonify",
        Bucket::U,
        CardRole::Event,
        None,
        "Target creature becomes a 1/1 Origami Bird losing all text until end of turn.",
    ),
    c(
        "Compensated Agreement",
        Bucket::U,
        CardRole::Event,
        None,
        "Counter target spell unless its controller pays 2 or gives you a Treasure.",
    ),
    c(
        "Concerned Researcher",
        Bucket::U,
        CardRole::Support,
        Some((1, 3)),
        "Loot a card whenever you resolve a spell with mana value 4 or more.",
    ),
    c(
        "Genius Society Retiree",
        Bucket::U,
        CardRole::Support,
        Some((2, 2)),
        "Scry 2 on entry and charge 10 Ultimate energy onto a companion.",
    ),
    c(
        "Harsh Rejection",
        Bucket::U,
        CardRole::Event,
        None,
        "Counter target noncreature spell and mill 2 cards.",
    ),
    c(
        "History Fictionologist",
        Bucket::U,
        CardRole::Support,
        Some((1, 2)),
        "Rewrites a card name on the stack once per turn to dodge targeted effects.",
    ),
    c(
        "IPC Mandate",
        Bucket::U,
        CardRole::Event,
        None,
        "Tap target permanent and create a Clue token.",
    ),
    c(
        "Origami Bird Clash!",
        Bucket::U,
        CardRole::Event,
        None,
        "Create two flying 1/1 Origami Bird tokens that clash on entry.",
    ),
    with_hosiery(
        c(
            "Perilous Dance",
            Bucket::U,
            CardRole::Event,
            None,
            "Phase out target ally and draw a card on its return.",
        ),
        "penacony_black_swan_tarot_sheer",
    ),
    c(
        "Seller of Fortunes",
        Bucket::U,
        CardRole::Support,
        Some((2, 2)),
        "Pay 2 to reveal the top card of any library and manipulate draw order.",
    ),
    with_hosiery(
        c(
            "Silbird Wolf",
            Bucket::U,
            CardRole::Support,
            Some((1, 1)),
            "Flying, unblockable. Implants a temporary weakness counter on combat damage.",
        ),
        "penacony_silver_wolf_cyber_hose",
    ),
    // ===== COMMON BLACK (18) =====
    c(
        "AR - 1368",
        Bucket::B,
        CardRole::Support,
        Some((2, 2)),
        "Menace. Iron Cavalry unit that deals extra break pressure when unblocked.",
    ),
    c(
        "Depressed Shop Clerk",
        Bucket::B,
        CardRole::Support,
        Some((1, 3)),
        "When it dies, each opponent discards a card or pays 2 life.",
    ),
    c(
        "Fuel Station",
        Bucket::B,
        CardRole::Location,
        None,
        "Tap for Black mana or sacrifice a Treasure to drain 1 life.",
    ),
    c(
        "Ghastly Demise",
        Bucket::B,
        CardRole::Event,
        None,
        "Destroy target nonblack creature with toughness up to graveyard size.",
    ),
    c(
        "Got Your Back",
        Bucket::B,
        CardRole::Event,
        None,
        "Target creature gains +2/+0 and returns tapped if it dies this turn.",
    ),
    c(
        "Grim Discovery",
        Bucket::B,
        CardRole::Event,
        None,
        "Return a creature card and a land card from your graveyard to your hand.",
    ),
    c(
        "Inherently Unjust Destiny",
        Bucket::B,
        CardRole::Event,
        None,
        "Each player sacrifices a creature; create a Treasure if yours had highest power.",
    ),
    c(
        "Laughing Birdskull",
        Bucket::B,
        CardRole::Support,
        Some((1, 1)),
        "Flying, deathtouch. Surveil 1 on death.",
    ),
    c(
        "Mara-Struck Soldier",
        Bucket::B,
        CardRole::Support,
        Some((3, 1)),
        "Returns once with a finality counter when slain.",
    ),
    c(
        "Outstanding Obligations",
        Bucket::B,
        CardRole::Event,
        None,
        "Target opponent loses 2 life and surrenders a Clue or Treasure token.",
    ),
    c(
        "Persistent Salesman",
        Bucket::B,
        CardRole::Support,
        Some((2, 2)),
        "Extort. Forces a life payment whenever you cast an artifact.",
    ),
    c(
        "Remains of Glamoth",
        Bucket::B,
        CardRole::Location,
        None,
        "Tap for Black mana; pay 2 and tap to exile a card from any graveyard.",
    ),
    c(
        "Ruthless Superior",
        Bucket::B,
        CardRole::Support,
        Some((3, 2)),
        "Sacrifice another unit to give Ruthless Superior +2/+2 until end of turn.",
    ),
    c(
        "Sanguine Familiar",
        Bucket::B,
        CardRole::Support,
        Some((2, 1)),
        "Lifelink. Feeds drain counters to allied commanders.",
    ),
    c(
        "Something unto Death",
        Bucket::B,
        CardRole::Event,
        None,
        "Target creature gains -4/-4 and its owner loses 1 life.",
    ),
    c(
        "Strategic Layoffs",
        Bucket::B,
        CardRole::Event,
        None,
        "Exile target creature with power 2 or less; draw if you paid Treasure mana.",
    ),
    c(
        "The Trashcan's Tribulations",
        Bucket::B,
        CardRole::Event,
        None,
        "Mill 3 cards, then return a nonland card from your graveyard to hand.",
    ),
    c(
        "Toxin Analysis",
        Bucket::B,
        CardRole::Event,
        None,
        "Target creature gains deathtouch and leaves a wither counter on hit.",
    ),
    // ===== COMMON RED (18) =====
    c(
        "Abrade",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 3 damage to target creature or destroy target artifact.",
    ),
    c(
        "Cathartic Reunion",
        Bucket::R,
        CardRole::Event,
        None,
        "Discard two cards as an additional cost, then draw three cards.",
    ),
    c(
        "Destructive Machinations",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 2 damage to each opponent and strip 20 toughness from a target.",
    ),
    c(
        "Ever-Burning Spirit",
        Bucket::R,
        CardRole::Support,
        Some((2, 1)),
        "Haste. Deals 1 Fire damage on death.",
    ),
    c(
        "Everflame Bloom",
        Bucket::R,
        CardRole::Support,
        Some((1, 2)),
        "Ignites a burn counter on any creature blocking it.",
    ),
    c(
        "Everflame Mansion Denizen",
        Bucket::R,
        CardRole::Support,
        Some((3, 2)),
        "Menace when you control another Destruction or Annihilation permanent.",
    ),
    c(
        "Everflame Mansion Scribe",
        Bucket::R,
        CardRole::Support,
        Some((1, 3)),
        "Exile the top card of your library on upkeep; play it until end of turn.",
    ),
    c(
        "Fire Prophecy",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 3 damage to target creature; tuck a card from hand to draw one.",
    ),
    c(
        "Illumination Dragonfish",
        Bucket::R,
        CardRole::Support,
        Some((2, 2)),
        "Flying. Deals 1 splash damage to all foes when it dies.",
    ),
    with_hosiery(
        c(
            "Kafka's Methods",
            Bucket::R,
            CardRole::Event,
            None,
            "Detonate burn counters on target creature for immediate Fire damage.",
        ),
        "penacony_kafka_obsidian_stockings",
    ),
    c(
        "Moody Couple",
        Bucket::R,
        CardRole::Support,
        Some((2, 3)),
        "Enters with two mood counters; swap power and toughness on attack.",
    ),
    c(
        "Mr. Domescreen",
        Bucket::R,
        CardRole::Support,
        Some((2, 2)),
        "Flip between smile and frown states to pulse energy or deal 1 damage.",
    ),
    c(
        "Old Foreman",
        Bucket::R,
        CardRole::Support,
        Some((3, 3)),
        "Vehicles you control get +1/+0 while Old Foreman attacks.",
    ),
    c(
        "Pocket Trickshot",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 2 damage to any target; scry 1.",
    ),
    c(
        "Rumormongering Criminal",
        Bucket::R,
        CardRole::Support,
        Some((2, 1)),
        "Creates a Treasure token the first time it hits an opponent.",
    ),
    c(
        "Scorched Earth Operations",
        Bucket::R,
        CardRole::Event,
        None,
        "Destroy target nonbasic land or deal 3 damage to a boss bar.",
    ),
    c(
        "Smooth Criminal",
        Bucket::R,
        CardRole::Support,
        Some((2, 2)),
        "Haste. Steals 10 Ultimate energy from a blocked creature.",
    ),
    c(
        "Stylish Preparations",
        Bucket::R,
        CardRole::Event,
        None,
        "Target creature gains +2/+0 and first strike; create a Treasure.",
    ),
    // ===== COMMON GREEN (18) =====
    c(
        "Annihilation Gang Flail",
        Bucket::G,
        CardRole::Relic,
        None,
        "Equipped creature gains +2/+1 and trample.",
    ),
    c(
        "Commune with Pepeshi",
        Bucket::G,
        CardRole::Event,
        None,
        "Reveal the top four cards; keep a creature or land card.",
    ),
    c(
        "Glory to the Family",
        Bucket::G,
        CardRole::Event,
        None,
        "Put a +1/+1 counter on each of up to two Harmony creatures.",
    ),
    c(
        "Harmony's Embrace",
        Bucket::G,
        CardRole::Event,
        None,
        "Target creature gets +3/+3 and reach until end of turn.",
    ),
    c(
        "Helpful Pepeshi",
        Bucket::G,
        CardRole::Support,
        Some((1, 2)),
        "Tap to add one mana of any color to cast a commander.",
    ),
    c(
        "Interstellar Gourmand",
        Bucket::G,
        CardRole::Support,
        Some((2, 3)),
        "Enters with a Food token; gains +1/+1 when you sacrifice a Food.",
    ),
    c(
        "Intimidating Mien",
        Bucket::G,
        CardRole::Event,
        None,
        "Target creature you control fights target opposing creature.",
    ),
    c(
        "Meet the Fans",
        Bucket::G,
        CardRole::Event,
        None,
        "Create two 1/1 green Fan tokens and gain 2 life.",
    ),
    c(
        "New Horizons",
        Bucket::G,
        CardRole::Event,
        None,
        "Search your library for a basic land card and put it onto the battlefield tapped.",
    ),
    c(
        "Overly Dramatic Debut",
        Bucket::G,
        CardRole::Event,
        None,
        "A creature enters with an extra +1/+1 counter and haste.",
    ),
    c(
        "Polite Disagreement",
        Bucket::G,
        CardRole::Event,
        None,
        "Destroy target artifact or enchantment and gain 2 life.",
    ),
    c(
        "Rampant Growth",
        Bucket::G,
        CardRole::Event,
        None,
        "Search your library for a basic land card, put it onto the battlefield tapped.",
    ),
    c(
        "Robin's Fan",
        Bucket::G,
        CardRole::Support,
        Some((1, 3)),
        "Vigilance. Gets +1/+1 whenever you control a Harmony commander.",
    ),
    c(
        "Sableclaw Wolftrooper",
        Bucket::G,
        CardRole::Support,
        Some((3, 2)),
        "Trample. Deals bonus damage to Weakness Broken foes.",
    ),
    c(
        "The Short People Army",
        Bucket::G,
        CardRole::Support,
        Some((2, 2)),
        "Gets +1/+1 for each Pepeshi token you control.",
    ),
    c(
        "Titanic Brawl",
        Bucket::G,
        CardRole::Event,
        None,
        "Costs 1 less if targeting a creature with a +1/+1 counter to fight.",
    ),
    c(
        "Voidranger Trampler",
        Bucket::G,
        CardRole::Support,
        Some((4, 3)),
        "Trample. Charges forward whenever an ally breaks a toughness bar.",
    ),
    c(
        "Winder Goon",
        Bucket::G,
        CardRole::Support,
        Some((3, 3)),
        "Reach. Defends Dreamscape sky lanes reliably.",
    ),
    // ===== COMMON COLORLESS (10) =====
    c(
        "Distant Skyline",
        Bucket::C,
        CardRole::Location,
        None,
        "Tap for colorless mana or filter for one allied color.",
    ),
    c(
        "Festive Ice Cream Cart",
        Bucket::C,
        CardRole::Relic,
        None,
        "Artifact vehicle; crew 1 to gain 2 life on attack.",
    ),
    c(
        "Freight Starskiff",
        Bucket::C,
        CardRole::Relic,
        None,
        "Flying vehicle; crew 2 to carry counters safely across worlds.",
    ),
    c(
        "Hanu-Gang Base",
        Bucket::C,
        CardRole::Location,
        None,
        "Tap for colorless mana; activates a stealth buff for small allies.",
    ),
    c(
        "Ominous Dreamstage",
        Bucket::C,
        CardRole::Location,
        None,
        "Tap for colorless mana; pay 3 to advance a Boss Saga counter.",
    ),
    c(
        "Pop Corn Truck",
        Bucket::C,
        CardRole::Relic,
        None,
        "Vehicle that creates a Food token each time it deals combat damage.",
    ),
    c(
        "Showdown Arena",
        Bucket::C,
        CardRole::Location,
        None,
        "Tap for colorless mana; pay 2 to trigger a forced duel.",
    ),
    c(
        "Theatre's Dreamscape",
        Bucket::C,
        CardRole::Location,
        None,
        "Tap for colorless mana; scry 1 when a Harmony spell resolves.",
    ),
    c(
        "Totally Reliable Source",
        Bucket::C,
        CardRole::Relic,
        None,
        "Sacrifice to draw a card and reveal a rumor counter.",
    ),
    c(
        "We Will Meet Again",
        Bucket::C,
        CardRole::Event,
        None,
        "Recall a companion card from exile into your hand at end of turn.",
    ),
    // ===== UNCOMMON WHITE (11) =====
    with_hosiery(
        u(
            "Beloved Mother",
            Bucket::W,
            CardRole::Support,
            Some((2, 4)),
            "Shields younger allies entering under your control with a +0/+1 counter.",
        ),
        "penacony_mother_pearl_sheer",
    ),
    u(
        "Citizen Hanunue",
        Bucket::W,
        CardRole::Support,
        Some((3, 2)),
        "First strike. Gains vigilance while defending a Dreamscape landmark.",
    ),
    u(
        "Clockie's Wonder Maze",
        Bucket::W,
        CardRole::Location,
        None,
        "Taps attacking creatures unless their controller pays 1.",
    ),
    u(
        "Cut a Deal",
        Bucket::W,
        CardRole::Event,
        None,
        "Each opponent draws one card; you draw a card for each opponent.",
    ),
    with_hosiery(
        u(
            "Fake Tears Manipulator",
            Bucket::W,
            CardRole::Support,
            Some((2, 2)),
            "Detains an attacking creature whenever she enters the battlefield.",
        ),
        "penacony_sparkle_masked_fool_hose",
    ),
    u(
        "Jovial Party Hosts",
        Bucket::W,
        CardRole::Support,
        Some((2, 3)),
        "Each player creates a Food token; you gain 2 life for every token used.",
    ),
    u(
        "Pepeshi Club Bouncer",
        Bucket::W,
        CardRole::Support,
        Some((2, 4)),
        "Refuses entry to power-4+ attackers unless controller pays 2.",
    ),
    u(
        "Solitary Sanctuary",
        Bucket::W,
        CardRole::Location,
        None,
        "Grants hexproof to a single legendary creature while you hold no others.",
    ),
    u(
        "Swords to Plowshares",
        Bucket::W,
        CardRole::Event,
        None,
        "Exile target creature; its controller gains life equal to its power.",
    ),
    u(
        "Tomorrow in Harmonious Chords",
        Bucket::W,
        CardRole::Event,
        None,
        "Untap all creatures you control and grant vigilance until next turn.",
    ),
    u(
        "Veil of Order",
        Bucket::W,
        CardRole::Event,
        None,
        "All allied permanents gain protection from chaos triggers this turn.",
    ),
    // ===== UNCOMMON BLUE (11) =====
    u(
        "Aurumaton Spectral Envoy",
        Bucket::U,
        CardRole::Support,
        Some((3, 3)),
        "Flying. Detains a tapped creature on entry.",
    ),
    u(
        "Ena's Geas",
        Bucket::U,
        CardRole::Event,
        None,
        "Bind target permanent to repeat its controller's last choice each upkeep.",
    ),
    u(
        "Fact or Fiction",
        Bucket::U,
        CardRole::Event,
        None,
        "Reveal five cards; an opponent divides them into two piles; keep one.",
    ),
    u(
        "IPC Market Surveyor",
        Bucket::U,
        CardRole::Support,
        Some((2, 2)),
        "Creates a Clue token whenever you draw a second card in a turn.",
    ),
    u(
        "Owl Wayfinder",
        Bucket::U,
        CardRole::Support,
        Some((2, 3)),
        "Flying. Surveil 2 on attack.",
    ),
    u(
        "Pesky Paparazzi",
        Bucket::U,
        CardRole::Support,
        Some((1, 2)),
        "Flash. Copies a targeted non-ultimate activated ability once.",
    ),
    u(
        "Picture of Us",
        Bucket::U,
        CardRole::Event,
        None,
        "Create a token copy of a target ally until the end of your next turn.",
    ),
    u(
        "Present Inebriated in Revelry",
        Bucket::U,
        CardRole::Support,
        Some((2, 4)),
        "Puppet of the Past, Present, and Eternal Show; pulses confusion debuffs.",
    ),
    u(
        "Serum Visions",
        Bucket::U,
        CardRole::Event,
        None,
        "Draw a card, then scry 2.",
    ),
    with_hosiery(
        u(
            "Silver Wolf's Prank Call",
            Bucket::U,
            CardRole::Event,
            None,
            "Swap a creature's elemental weakness and bounce a tapped token.",
        ),
        "penacony_silver_wolf_cyber_hose",
    ),
    with_hosiery(
        u(
            "Two-Faced Infiltrator",
            Bucket::U,
            CardRole::Support,
            Some((2, 2)),
            "Disguises as any allied creature card on entry.",
        ),
        "penacony_sparkle_masked_fool_hose",
    ),
    // ===== UNCOMMON BLACK (11) =====
    u(
        "Annoyed Bloodhound Guard",
        Bucket::B,
        CardRole::Support,
        Some((3, 2)),
        "Deathtouch. Gains menace against players who drew extra cards.",
    ),
    u(
        "Fatal Push",
        Bucket::B,
        CardRole::Event,
        None,
        "Destroy target creature with mana value 2 or less (4 with Revolt).",
    ),
    u(
        "Herald of Terminus",
        Bucket::B,
        CardRole::Support,
        Some((3, 3)),
        "Flying. Drains 1 life each time a finality counter leaves play.",
    ),
    u(
        "IPC Lone Wolf",
        Bucket::B,
        CardRole::Support,
        Some((3, 2)),
        "Gains +1/+1 for each unspent Treasure token you control.",
    ),
    u(
        "Live or Die",
        Bucket::B,
        CardRole::Event,
        None,
        "Target opponent chooses to lose 4 life or sacrifice a nontoken creature.",
    ),
    u(
        "Meticulous First Mate",
        Bucket::B,
        CardRole::Support,
        Some((2, 3)),
        "Reclaims a cheap artifact from graveyard whenever a vehicle attacks.",
    ),
    with_hosiery(
        u(
            "Nostalgic Songstress",
            Bucket::B,
            CardRole::Support,
            Some((2, 2)),
            "Haunts opponents for 1 life whenever a creature leaves a graveyard.",
        ),
        "penacony_songstress_velvet",
    ),
    u(
        "Past Confined and Caged",
        Bucket::B,
        CardRole::Support,
        Some((2, 4)),
        "Puppet of the Eternal Show; locks down graveyard recursion.",
    ),
    u(
        "Price of Fame",
        Bucket::B,
        CardRole::Event,
        None,
        "Destroy target creature; costs 2 less if it is legendary; surveil 2.",
    ),
    u(
        "Street Bombing",
        Bucket::B,
        CardRole::Event,
        None,
        "Destroy target creature and deal 1 damage to every other creature.",
    ),
    u(
        "The Loser's Time is Over",
        Bucket::B,
        CardRole::Event,
        None,
        "Exile a creature from a graveyard and create a 2/2 Shade token.",
    ),
    // ===== UNCOMMON RED (11) =====
    u(
        "AR-214",
        Bucket::R,
        CardRole::Support,
        Some((3, 2)),
        "Haste. Cavalry striker that ignites a burn counter on combat hit.",
    ),
    u(
        "Besmirch",
        Bucket::R,
        CardRole::Event,
        None,
        "Gain control of target creature until end of turn, untap, haste, and goad it.",
    ),
    u(
        "Clockie-style Slapstick",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 2 damage to up to two targets and stun the smaller one.",
    ),
    u(
        "Dreamscape Mobile Knight",
        Bucket::R,
        CardRole::Support,
        Some((3, 3)),
        "Trample. Advances +1/+0 whenever you crew a vehicle.",
    ),
    u(
        "Enthusiastic Drunkard",
        Bucket::R,
        CardRole::Support,
        Some((2, 2)),
        "Must attack each turn if able; yields a SoulGlad Food token on entry.",
    ),
    u(
        "Furious Rise",
        Bucket::R,
        CardRole::Event,
        None,
        "Exile the top card of your library each end step if you control a 4-power ally.",
    ),
    u(
        "Hyperspeed Slash",
        Bucket::R,
        CardRole::Event,
        None,
        "Deal 4 Fire damage to target attacking or blocking creature.",
    ),
    u(
        "Overcooked T-Rex",
        Bucket::R,
        CardRole::Support,
        Some((4, 3)),
        "Overheats with heat counters; at 3 counters blasts every creature for 2.",
    ),
    u(
        "Stolen Schematics",
        Bucket::R,
        CardRole::Event,
        None,
        "Exile the top two cards of your library; you may cast artifacts among them.",
    ),
    u(
        "Together At Last",
        Bucket::R,
        CardRole::Event,
        None,
        "Two allied creatures gain haste and +2/+0 until end of turn.",
    ),
    u(
        "Utopon Unicycler",
        Bucket::R,
        CardRole::Support,
        Some((2, 1)),
        "Haste, cycling 1. Keeps aggressive Red curves spinning smoothly.",
    ),
    // ===== UNCOMMON GREEN (11) =====
    u(
        "A Moment of Quiet",
        Bucket::G,
        CardRole::Event,
        None,
        "Prevent all combat damage that would be dealt this turn; gain 3 life.",
    ),
    u(
        "Borisin Warhead",
        Bucket::G,
        CardRole::Support,
        Some((4, 2)),
        "Trample. Regenerates once by shedding a Moon Rage counter.",
    ),
    u(
        "Enlarge",
        Bucket::G,
        CardRole::Event,
        None,
        "Target creature gets +7/+7 and trample until end of turn.",
    ),
    with_hosiery(
        u(
            "Family's Spymaster",
            Bucket::G,
            CardRole::Support,
            Some((2, 3)),
            "Reach. Reveals hidden threats from opponents' hands on upkeep.",
        ),
        "penacony_black_swan_tarot_sheer",
    ),
    u(
        "In Search of True Beauty",
        Bucket::G,
        CardRole::Event,
        None,
        "Look at the top five cards; take a creature and an aura or relic.",
    ),
    u(
        "Pepeshi Gathering",
        Bucket::G,
        CardRole::Event,
        None,
        "Create three 1/1 green Pepeshi tokens.",
    ),
    u(
        "Pepeshi Tough Guy",
        Bucket::G,
        CardRole::Support,
        Some((3, 3)),
        "Vigilance. Gets +1/+1 while paired with another Pepeshi.",
    ),
    u(
        "Pepeshigoyf",
        Bucket::G,
        CardRole::Support,
        Some((2, 3)),
        "Power and toughness scale with distinct card types across graveyards.",
    ),
    u(
        "SoulGlad Gorilla",
        Bucket::G,
        CardRole::Support,
        Some((4, 4)),
        "Bouncing soda titan that punishes unshielded blockers.",
    ),
    u(
        "Vidyadhara Bully",
        Bucket::G,
        CardRole::Support,
        Some((3, 4)),
        "Trample. Forces weaker creatures to duel on entry.",
    ),
    u(
        "Voidranger Eliminator",
        Bucket::G,
        CardRole::Support,
        Some((4, 3)),
        "Destroys an artifact or enchantment on combat damage to a player.",
    ),
    // ===== UNCOMMON COLORLESS (15) =====
    u(
        "Clockie's Statue",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap to wind a clock counter onto a creature or add 1 colorless mana.",
    ),
    u(
        "Delivery Cycrane",
        Bucket::C,
        CardRole::Support,
        Some((1, 2)),
        "Flying artifact drone that fetches a basic land on death.",
    ),
    u(
        "IPC Team Leader",
        Bucket::C,
        CardRole::Support,
        Some((2, 2)),
        "Boosts other artifact creatures you control by +1/+0.",
    ),
    u(
        "Intellitron Navigator",
        Bucket::C,
        CardRole::Support,
        Some((2, 3)),
        "Scry 1 whenever you play a nonbasic Dreamscape land.",
    ),
    u(
        "Jade Abacus",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap to add mana of any color and scry 1 if spending it on a commander.",
    ),
    u(
        "Lance of the Architects",
        Bucket::C,
        CardRole::Relic,
        None,
        "Equipment granting +2/+2, vigilance, and Fire weakness pressure.",
    ),
    u(
        "Lightning Greaves",
        Bucket::C,
        CardRole::Relic,
        None,
        "Equip 0. Equipped creature gains haste and shroud.",
    ),
    u(
        "MAD-B",
        Bucket::C,
        CardRole::Support,
        Some((3, 2)),
        "Experimental construct that fires a blast on sacrifice.",
    ),
    u(
        "SoulGlad-Sponsored Truck",
        Bucket::C,
        CardRole::Relic,
        None,
        "Vehicle; crew 2 to trample through blockers with fizzy speed.",
    ),
    u(
        "Swiftfoot Boots",
        Bucket::C,
        CardRole::Relic,
        None,
        "Equip 1. Equipped creature gains hexproof and haste.",
    ),
    u(
        "Talisman of Dominance",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap for colorless mana, or pay 1 life to generate aligned stratagem mana.",
    ),
    u(
        "Talisman of Impulse",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap for colorless mana, or pay 1 life to generate aligned elation mana.",
    ),
    u(
        "Talisman of Indulgence",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap for colorless mana, or pay 1 life to generate aligned destruction mana.",
    ),
    u(
        "Talisman of Progress",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap for colorless mana, or pay 1 life to generate aligned order mana.",
    ),
    u(
        "Talisman of Unity",
        Bucket::C,
        CardRole::Relic,
        None,
        "Tap for colorless mana, or pay 1 life to generate aligned harmony mana.",
    ),
    // ===== UNCOMMON BICOLOR (10 — 2 per allied pair) =====
    u(
        "Asked to Leave",
        Bucket::Wu,
        CardRole::Event,
        None,
        "WU: Return target nonland permanent to its owner's library second from top.",
    ),
    u(
        "Birds Whisperer",
        Bucket::Gw,
        CardRole::Support,
        Some((2, 3)),
        "GW: Flying allies get +1/+1 while singing with Origami Birds.",
    ),
    u(
        "Enemy of the Pepeshi",
        Bucket::Br,
        CardRole::Support,
        Some((3, 2)),
        "BR: Menace. Gains +1/+0 whenever an opponent sacrifices a token.",
    ),
    u(
        "Friendship Master",
        Bucket::Rg,
        CardRole::Support,
        Some((3, 3)),
        "RG: Boosts paired attacking creatures with trample and +1/+1.",
    ),
    u(
        "Nanook's Presence",
        Bucket::Br,
        CardRole::Event,
        None,
        "BR: Each player loses 2 life and deals 2 damage to their weakest ally.",
    ),
    u(
        "Negligent Hotel Manager",
        Bucket::Ub,
        CardRole::Support,
        Some((2, 4)),
        "UB: Opponents lose 1 life whenever they discard a card in the Reverie.",
    ),
    u(
        "On the Nature of Order",
        Bucket::Wu,
        CardRole::Event,
        None,
        "WU: Scry 2, draw a card, and lock down a tapped threat.",
    ),
    u(
        "Pepeshi Parade",
        Bucket::Gw,
        CardRole::Event,
        None,
        "GW: Create two 1/1 Pepeshi tokens and grant all allies +1/+1.",
    ),
    u(
        "Scramble! Scramble!",
        Bucket::Rg,
        CardRole::Event,
        None,
        "RG: All attackers gain haste and +2/+0 during a Dreamscape stampede.",
    ),
    u(
        "Totally Competent Captain",
        Bucket::Ub,
        CardRole::Support,
        Some((3, 3)),
        "UB: Surveil 1 on attack and recycle a blocked Vehicle or Rogue.",
    ),
    // ===== RARE WHITE (6) =====
    r(
        "Compassionate Intellitron",
        Bucket::W,
        CardRole::Support,
        Some((2, 4)),
        false,
        "Lifelink. Distributes shield counters to damaged allies each end step.",
    ),
    r(
        "Family's Greyhound",
        Bucket::W,
        CardRole::Support,
        Some((3, 3)),
        false,
        "Vigilance, first strike. Guards commanders against ambush removal.",
    ),
    r(
        "Knights of Beauty to the Rescue",
        Bucket::W,
        CardRole::Event,
        None,
        false,
        "Create three 2/2 Knight tokens with vigilance and first strike.",
    ),
    r(
        "Misha, Bellboy",
        Bucket::W,
        CardRole::Companion,
        Some((2, 2)),
        true,
        "Unlocks Watchmaker's luggage counters to grant flying and card draw.",
    ),
    r(
        "Rout",
        Bucket::W,
        CardRole::Event,
        None,
        false,
        "Destroy all creatures; may be cast at instant speed for 2 more mana.",
    ),
    r(
        "Welt Yang's Admonition",
        Bucket::W,
        CardRole::Event,
        None,
        false,
        "Exile target spell or permanent and imprint gravitational slow counters.",
    ),
    // ===== RARE BLUE (6) =====
    r(
        "Penaconian Skywhale",
        Bucket::U,
        CardRole::Support,
        Some((4, 6)),
        false,
        "Flying, ward 2. Glides above the Golden Hour skylines.",
    ),
    with_hosiery(
        r(
            "Ruan Mei",
            Bucket::U,
            CardRole::Companion,
            Some((2, 4)),
            true,
            "Extends Weakness Break stun durations and boosts team elemental hits.",
        ),
        "penacony_ruan_mei_silk_sheer",
    ),
    r(
        "Sampo Koski, Honest Man",
        Bucket::U,
        CardRole::Companion,
        Some((3, 2)),
        true,
        "Swaps control of nonland tokens and stacks Wind Shear attrition.",
    ),
    r(
        "Sesquipedalian Negotiation",
        Bucket::U,
        CardRole::Event,
        None,
        false,
        "Counter target spell and draw two cards unless its caster pays 4.",
    ),
    r(
        "Surveillance Crow",
        Bucket::U,
        CardRole::Support,
        Some((2, 2)),
        false,
        "Flying. Draw a card whenever an opponent attacks a commander.",
    ),
    r(
        "Truth Within the Dream",
        Bucket::U,
        CardRole::Event,
        None,
        false,
        "Look at the top seven cards; take up to two instants or sorceries.",
    ),
    // ===== RARE BLACK (6) =====
    with_hosiery(
        r(
            "Car Saleswoman",
            Bucket::B,
            CardRole::Support,
            Some((2, 3)),
            false,
            "Tutors a Vehicle card onto the battlefield tapped for life.",
        ),
        "penacony_car_saleswoman_noir",
    ),
    r(
        "Hero's Demise",
        Bucket::B,
        CardRole::Event,
        None,
        false,
        "Destroy target legendary creature.",
    ),
    r(
        "Impish Tutor",
        Bucket::B,
        CardRole::Event,
        None,
        false,
        "Search your library for any card, reveal nothing, lose 2 life.",
    ),
    r(
        "Let's Exchange Gifts",
        Bucket::B,
        CardRole::Event,
        None,
        false,
        "Exchange control of two nonland permanents while draining 3 life.",
    ),
    r(
        "Sleepie, Loyal Companion",
        Bucket::B,
        CardRole::Companion,
        Some((4, 3)),
        true,
        "Death Unto Memory: abducts blockers into dream stasis counters.",
    ),
    r(
        "Steinway Falcon Luxury Speedster",
        Bucket::B,
        CardRole::Relic,
        Some((5, 3)),
        true,
        "Luxury Vehicle; crew 2 to grant menace and drain on combat damage.",
    ),
    // ===== RARE RED (6) =====
    r(
        "Abusive Troupe Master",
        Bucket::R,
        CardRole::Support,
        Some((3, 3)),
        false,
        "Goads opposing creatures and pumps allies with +1/+0 until end of turn.",
    ),
    r(
        "Fateful Showdown",
        Bucket::R,
        CardRole::Event,
        None,
        false,
        "Deal damage equal to hand size, discard hand, and draw that many.",
    ),
    r(
        "Gallagher of the Bloodhound Family",
        Bucket::R,
        CardRole::Companion,
        Some((3, 4)),
        true,
        "Marks foes with Besotted counters, healing allies who strike them.",
    ),
    r(
        "Iron Cavalry's Last Stand",
        Bucket::R,
        CardRole::Event,
        None,
        false,
        "Grants double strike and indestructible to Cavalry attackers this combat.",
    ),
    r(
        "Jepellan Sports Car",
        Bucket::R,
        CardRole::Relic,
        Some((4, 3)),
        false,
        "Haste Vehicle; crew 1 to scorch blockers for 2 Fire damage.",
    ),
    r(
        "Jepellan Stampede",
        Bucket::R,
        CardRole::Event,
        None,
        false,
        "Deal 3 damage to every creature without flying or vehicle protection.",
    ),
    // ===== RARE GREEN (6) =====
    r(
        "Celebrate the Harmony",
        Bucket::G,
        CardRole::Event,
        None,
        false,
        "Put two +1/+1 counters on each creature you control and untap them.",
    ),
    with_hosiery(
        r(
            "Senior Financial Advisor",
            Bucket::G,
            CardRole::Support,
            Some((2, 3)),
            false,
            "Doubles Treasure and Food yields whenever you tap for mana.",
        ),
        "penacony_topaz_ipc_tights",
    ),
    with_hosiery(
        r(
            "Siobhan the Selfless",
            Bucket::G,
            CardRole::Companion,
            Some((2, 4)),
            true,
            "Turns Food tokens into restorative Ultimate energy bursts.",
        ),
        "penacony_siobhan_bartender_sheer",
    ),
    r(
        "Trailblazer's Defiance",
        Bucket::G,
        CardRole::Event,
        None,
        false,
        "Grants hexproof, trample, and +4/+4 to your commander until end of turn.",
    ),
    r(
        "Voracious Catastrophe",
        Bucket::G,
        CardRole::Support,
        Some((6, 6)),
        false,
        "Trample. Devours artifacts and enchantments on entry for growth.",
    ),
    r(
        "Wayward Pathstrider",
        Bucket::G,
        CardRole::Support,
        Some((4, 4)),
        false,
        "Vigilance. Plays an extra land each turn while wandering Penacony.",
    ),
    // ===== RARE COLORLESS (10) =====
    r(
        "Aether Vial",
        Bucket::C,
        CardRole::Relic,
        None,
        false,
        "Accumulates charge counters to deploy creatures at instant speed.",
    ),
    r(
        "Aetherflux Reservoir",
        Bucket::C,
        CardRole::Relic,
        None,
        false,
        "Gains scaling life per spell cast; pay 50 life to fire a 50-damage beam.",
    ),
    r(
        "Clock Studios Theme Park",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary landmark creating animated Dreamscape film tokens.",
    ),
    r(
        "Dewlight Pavilion",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary sanctuary boosting Preservation wards and mana filtering.",
    ),
    r(
        "Dreamjolt Hostelry",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary lounge pouring buffs into Food and Companion decks.",
    ),
    r(
        "Front Observation Deck",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary vista granting scry 2 during your upkeep.",
    ),
    r(
        "Legacy of the Watchmaker",
        Bucket::C,
        CardRole::Relic,
        None,
        true,
        "Legendary relic turning Break triggers into Super Break damage.",
    ),
    r(
        "Panharmonicon",
        Bucket::C,
        CardRole::Relic,
        None,
        false,
        "Artifact or creature entry triggers fire an additional time.",
    ),
    r(
        "Reverie Grand Hotel",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary hotel fixing mana for any allied-pair commander.",
    ),
    r(
        "Theatre of Harmony",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary stage amplifying anthem and sing triggers twice.",
    ),
    // ===== RARE BICOLOR (10 — 2 per allied pair) =====
    r(
        "Artistry of Annihilation",
        Bucket::Br,
        CardRole::Event,
        None,
        false,
        "BR: Destroy target creature and deal excess damage to its controller.",
    ),
    with_hosiery(
        r(
            "At the Edge of Nihility",
            Bucket::Ub,
            CardRole::Event,
            None,
            false,
            "UB: Exile all nonland permanents with mana value 2 or less; draw 2.",
        ),
        "penacony_acheron_crimson_thighhighs",
    ),
    r(
        "Exhausted Partygoer",
        Bucket::Rg,
        CardRole::Support,
        Some((4, 4)),
        false,
        "RG: Haste. Enters rested unless you cast a revelry spell this turn.",
    ),
    r(
        "Expendable Effort",
        Bucket::Br,
        CardRole::Event,
        None,
        false,
        "BR: Sacrifice a creature to draw two cards and deal 3 damage.",
    ),
    r(
        "Family's Bodyguard",
        Bucket::Gw,
        CardRole::Support,
        Some((3, 5)),
        false,
        "GW: Vigilance. Intercepts targeted spells aimed at your commander.",
    ),
    with_hosiery(
        r(
            "Family's Negotiator",
            Bucket::Wu,
            CardRole::Support,
            Some((2, 4)),
            false,
            "WU: Brokers truces, granting cards to both players when attacks stop.",
        ),
        "penacony_negotiator_silk",
    ),
    r(
        "Heartwarming Congregation",
        Bucket::Gw,
        CardRole::Event,
        None,
        false,
        "GW: Populate twice and gain 2 life for each token creature you control.",
    ),
    with_hosiery(
        r(
            "Personal Escort Model",
            Bucket::Ub,
            CardRole::Support,
            Some((3, 3)),
            false,
            "UB: Ward 2. Duplicates protective buffs onto a chosen companion.",
        ),
        "penacony_escort_doll_sheer",
    ),
    r(
        "Supreme Verdict",
        Bucket::Wu,
        CardRole::Event,
        None,
        false,
        "WU: Uncounterable sweep that destroys all creatures.",
    ),
    r(
        "True Sting",
        Bucket::Rg,
        CardRole::Boss,
        Some((5, 5)),
        true,
        "RG: Swarm Propagation horror splitting into Lesser Sting tokens on hit.",
    ),
    // ===== MYTHIC (16 unique cards / 17 faces: 5 Designated Commanders + 11 Mythics) =====
    as_commander(
        m(
            "Sunday of the Oak Family",
            Bucket::Wu,
            CardRole::Companion,
            Some((2, 4)),
            true,
            "Allied WU designated commander. Advances allied actions and weaves Order wards.",
        ),
        None,
    ),
    as_commander(
        m(
            "Aventurine of Stratagems",
            Bucket::Ub,
            CardRole::Companion,
            Some((3, 4)),
            true,
            "Allied UB designated commander. Builds Blind Bet stacks into follow-up volleys.",
        ),
        None,
    ),
    with_hosiery(
        as_commander(
            m(
                "Stellaron Hunter Firefly",
                Bucket::Br,
                CardRole::Companion,
                Some((4, 3)),
                true,
                "Allied BR DFC designated commander. Transforms into Stellaron Hunter SAM during Complete Combustion.",
            ),
            Some("Stellaron Hunter SAM"),
        ),
        "penacony_firefly_glamoth_tights",
    ),
    as_commander(
        m(
            "Duke Ifrit Inferno",
            Bucket::Rg,
            CardRole::Boss,
            Some((5, 4)),
            true,
            "Allied RG designated commander. Follow-up strikes ignite Ever-Flame counters.",
        ),
        None,
    ),
    with_hosiery(
        as_commander(
            m(
                "Robin, Voice of Harmony",
                Bucket::Gw,
                CardRole::Companion,
                Some((2, 4)),
                true,
                "Allied GW designated commander. Grants anthems while singing and fires resonance bolts.",
            ),
            None,
        ),
        "penacony_robin_harmony_sheer",
    ),
    m(
        "DHGDR_ Secondary Combustion",
        Bucket::Br,
        CardRole::Event,
        None,
        false,
        "Triggers a superheated Fire assault and resets toughness bars across the board.",
    ),
    m(
        "Dime a Dozen",
        Bucket::Ub,
        CardRole::Event,
        None,
        false,
        "Flip three coins; create a Treasure per win and draw a card on triple heads.",
    ),
    m(
        "Endless Procession of Sundays",
        Bucket::Wu,
        CardRole::Boss,
        Some((6, 7)),
        true,
        "Multi-phase Boss Saga commanding the Harmonious Choir across three escalating acts.",
    ),
    m(
        "Fix the Odds",
        Bucket::Ub,
        CardRole::Event,
        None,
        false,
        "Rig the next coin flip or dice roll in your favor and draw two cards.",
    ),
    m(
        "Im Anfang war das Wort",
        Bucket::W,
        CardRole::Event,
        None,
        false,
        "Reorders the battlefield according to the Seven-Day Order edict.",
    ),
    m(
        "Indentured Servitude",
        Bucket::B,
        CardRole::Event,
        None,
        false,
        "Reanimate up to three low-cost creatures bound by IPC contract counters.",
    ),
    m(
        "Out With a Bang",
        Bucket::R,
        CardRole::Event,
        None,
        false,
        "Sacrifice any number of relics to deal sweeping Fire damage across all foes.",
    ),
    with_hosiery(
        m(
            "Robin's Call to Arms",
            Bucket::Gw,
            CardRole::Event,
            None,
            false,
            "Untap all allied creatures, grant +2/+2, flying, and immediate follow-up attacks.",
        ),
        "penacony_robin_harmony_sheer",
    ),
    m(
        "The Astral Express",
        Bucket::C,
        CardRole::Location,
        None,
        true,
        "Legendary starfaring train tapping for any color mana and rescuing companions.",
    ),
    m(
        "Welcome to the Mansion",
        Bucket::Br,
        CardRole::Event,
        None,
        false,
        "Exile the top four cards of each library; cast Annihilation spells with Treasure mana.",
    ),
    m(
        "Whodunit",
        Bucket::Ub,
        CardRole::Event,
        None,
        false,
        "Investigate thrice, then force every opponent to reveal a hidden attacker.",
    ),
];

fn slug_token(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_underscore = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        let _ = out.pop();
    }
    out
}

fn frame_theme_for(seed: CardSeed) -> CardFrameTheme {
    if seed.back_face.is_some() {
        CardFrameTheme::DreamscapeDfc
    } else if seed.role == CardRole::Boss && seed.rarity == CardRarity::Mythic {
        CardFrameTheme::BossSagaFrame
    } else if seed.name == "The Astral Express" {
        CardFrameTheme::AstralRelic
    } else if seed.bucket.is_bicolor() {
        CardFrameTheme::AlliedGold
    } else if matches!(seed.bucket, Bucket::C) {
        CardFrameTheme::ColorlessCurio
    } else {
        CardFrameTheme::StandardColor
    }
}

fn summon_archetype_for(seed: CardSeed) -> Summon3dArchetype {
    if seed.back_face.is_some() || seed.role == CardRole::Boss {
        Summon3dArchetype::BossAvatar
    } else if seed.is_designated_commander || seed.role == CardRole::Companion {
        Summon3dArchetype::HumanoidHologram
    } else if seed.role == CardRole::Relic || seed.role == CardRole::Location {
        Summon3dArchetype::RelicProp
    } else if seed.role == CardRole::Event {
        Summon3dArchetype::DreamscapeVfx
    } else {
        Summon3dArchetype::CardSlabOnly
    }
}

fn boss_saga_for(seed: CardSeed) -> Option<BossPhaseSaga> {
    if seed.name == "Endless Procession of Sundays" {
        Some(BossPhaseSaga::new(vec![
            BossPhaseSpec {
                phase_number: 1,
                title: "Harmonious Choir".to_owned(),
                hp_threshold: 40,
                music_track_id: "hoyo-golden-hour".to_owned(),
                stage3d_cue_id: "pen-boss-sunday-p1".to_owned(),
            },
            BossPhaseSpec {
                phase_number: 2,
                title: "Embryo of Philosophy".to_owned(),
                hp_threshold: 25,
                music_track_id: "hoyo-hope-is-the-thing-with-feathers".to_owned(),
                stage3d_cue_id: "pen-boss-sunday-p2".to_owned(),
            },
            BossPhaseSpec {
                phase_number: 3,
                title: "The Great Septimus".to_owned(),
                hp_threshold: 12,
                music_track_id: "hoyo-pedujara-even-immortality-ends".to_owned(),
                stage3d_cue_id: "pen-boss-sunday-p3".to_owned(),
            },
        ]))
    } else if seed.name == "True Sting" {
        Some(BossPhaseSaga::new(vec![
            BossPhaseSpec {
                phase_number: 1,
                title: "Swarm Incubation".to_owned(),
                hp_threshold: 30,
                music_track_id: "hoyo-swarm-disaster".to_owned(),
                stage3d_cue_id: "pen-boss-sting-p1".to_owned(),
            },
            BossPhaseSpec {
                phase_number: 2,
                title: "Splitting Cataclysm".to_owned(),
                hp_threshold: 15,
                music_track_id: "hoyo-propagation-frenzy".to_owned(),
                stage3d_cue_id: "pen-boss-sting-p2".to_owned(),
            },
        ]))
    } else {
        None
    }
}

fn ultimate_for(seed: CardSeed) -> Option<UltimateGauge> {
    match seed.name {
        "Sunday of the Oak Family" => Some(UltimateGauge::new(130, "Ode to Caress and Scar")),
        "Aventurine of Stratagems" => Some(UltimateGauge::new(110, "Roulette Shark")),
        "Stellaron Hunter Firefly" => Some(UltimateGauge::new(240, "Complete Combustion")),
        "Duke Ifrit Inferno" => Some(UltimateGauge::new(140, "Fetters of Ever-Flame")),
        "Robin, Voice of Harmony" => Some(UltimateGauge::new(160, "Vox Harmonique, Opus Cosmique")),
        "Endless Procession of Sundays" => Some(UltimateGauge::new(160, "Beginning and End")),
        "True Sting" => Some(UltimateGauge::new(140, "Swarm Onslaught")),
        "Ruan Mei" => Some(UltimateGauge::new(130, "Petals to Stream, Repose in Dream")),
        "Gallagher of the Bloodhound Family" => {
            Some(UltimateGauge::new(110, "Champagne Etiquette"))
        }
        "Misha, Bellboy" => Some(UltimateGauge::new(100, "G-Gonna Be Late!")),
        _ => None,
    }
}

fn toughness_for(seed: CardSeed) -> Option<ToughnessBar> {
    let (_, tough) = seed.power_toughness?;
    let max = u32::try_from(tough.max(1)).unwrap_or(1).saturating_mul(20);
    let primary = seed.bucket.element();
    let secondary = match primary {
        ElementalType::Fire => ElementalType::Imaginary,
        ElementalType::Ice => ElementalType::Fire,
        ElementalType::Lightning => ElementalType::Wind,
        ElementalType::Quantum => ElementalType::Lightning,
        ElementalType::Wind => ElementalType::Ice,
        ElementalType::Physical => ElementalType::Quantum,
        ElementalType::Imaginary => ElementalType::Physical,
    };
    Some(ToughnessBar::new(max, vec![primary, secondary]))
}

fn ost_stem_for(seed: CardSeed) -> Option<String> {
    if seed.is_designated_commander || seed.rarity == CardRarity::Mythic {
        let stem = match seed.name {
            "Robin, Voice of Harmony" | "Robin's Call to Arms" => "hoyo-sway-to-my-beat-in-cosmos",
            "Sunday of the Oak Family" | "Endless Procession of Sundays" => {
                "hoyo-hope-is-the-thing-with-feathers"
            }
            "Stellaron Hunter Firefly" | "DHGDR_ Secondary Combustion" => {
                "hoyo-if-i-can-stop-one-heart-from-breaking"
            }
            "Aventurine of Stratagems" | "Fix the Odds" | "Dime a Dozen" => {
                "hoyo-hell-is-preferable"
            }
            "Duke Ifrit Inferno" | "Welcome to the Mansion" => "hoyo-everflame-overture",
            "The Astral Express" => "hoyo-take-the-journey",
            _ => "hoyo-golden-hour",
        };
        Some(stem.to_owned())
    } else if seed.role == CardRole::Boss {
        Some("hoyo-swarm-disaster".to_owned())
    } else {
        None
    }
}

fn build_record(index: usize, seed: CardSeed) -> PenaconyCardRecord {
    let number = index + 1;
    let id = CardDefId::new(format!("pen-{number:03}"));
    let collector_number = format!("PEN-{number:03}");
    let slug = slug_token(seed.name);
    let path = seed.bucket.path();
    let element = if seed.power_toughness.is_some() || seed.role == CardRole::Event {
        Some(seed.bucket.element())
    } else {
        None
    };

    let spec = HsrCardSpec {
        id,
        name: seed.name.to_owned(),
        set: HsrSetCode::Pnc,
        rarity: seed.rarity,
        role: seed.role,
        path,
        element,
        color_identity: seed.bucket.identity(),
        is_legendary: seed.is_legendary,
        can_be_commander: seed.is_designated_commander
            || (seed.is_legendary && seed.power_toughness.is_some()),
        power_toughness: seed.power_toughness,
        toughness_bar: toughness_for(seed),
        ultimate: ultimate_for(seed),
        boss_saga: boss_saga_for(seed),
        rules_summary: seed.summary.to_owned(),
    };

    let voice_actor_cue_id = if seed.is_designated_commander
        || seed.role == CardRole::Companion
        || seed.role == CardRole::Boss
    {
        Some(format!("pen_vo_{slug}"))
    } else {
        None
    };

    let assets = CardAssetDescriptor {
        collector_number,
        is_designated_commander: seed.is_designated_commander,
        back_face_name: seed.back_face.map(str::to_owned),
        art_palette_hex: seed.bucket.palette(),
        frame_theme: frame_theme_for(seed),
        summon_3d_archetype: summon_archetype_for(seed),
        hosiery_preset_key: seed.hosiery.map(str::to_owned),
        vfx_preset_key: format!("pen_vfx_{}_{}", path.label().to_ascii_lowercase(), slug),
        audio_sfx_profile: format!("pen_sfx_{}_{}", path.label().to_ascii_lowercase(), slug),
        voice_actor_cue_id,
        ost_stem_id: ost_stem_for(seed),
    };

    PenaconyCardRecord { spec, assets }
}

/// Returns all 246 unique cards (247 total faces) in the full Penacony (`PEN`) draft set.
#[must_use]
pub fn penacony_full_set() -> Vec<PenaconyCardRecord> {
    PENACONY_SEEDS
        .iter()
        .copied()
        .enumerate()
        .map(|(index, seed)| build_record(index, seed))
        .collect()
}

/// Returns the 5 allied-pair Penacony designated commanders as full [`PenaconyCardRecord`]s.
#[must_use]
pub fn penacony_designated_commanders() -> Vec<PenaconyCardRecord> {
    penacony_full_set()
        .into_iter()
        .filter(|card| card.assets.is_designated_commander)
        .collect()
}

fn record_color_bucket(breakdown: &mut RarityColorBreakdown, identity: ColorIdentity) {
    let count = identity.colors().count();
    if count == 0 {
        breakdown.colorless += 1;
    } else if count >= 2 {
        breakdown.bicolor += 1;
    } else if identity.contains(Color::White) {
        breakdown.white += 1;
    } else if identity.contains(Color::Blue) {
        breakdown.blue += 1;
    } else if identity.contains(Color::Black) {
        breakdown.black += 1;
    } else if identity.contains(Color::Red) {
        breakdown.red += 1;
    } else {
        breakdown.green += 1;
    }
}

/// Computes distribution statistics across the full Penacony (`PEN`) set.
#[must_use]
pub fn penacony_set_stats() -> PenaconySetStats {
    let cards = penacony_full_set();
    let mut stats = PenaconySetStats {
        total_cards: cards.len(),
        total_faces: 0,
        designated_commanders: 0,
        double_faced_cards: 0,
        common: RarityColorBreakdown::default(),
        uncommon: RarityColorBreakdown::default(),
        rare: RarityColorBreakdown::default(),
        mythic: RarityColorBreakdown::default(),
    };

    for card in &cards {
        stats.total_faces += card.face_count();
        if card.assets.is_designated_commander {
            stats.designated_commanders += 1;
        }
        if card.assets.back_face_name.is_some() {
            stats.double_faced_cards += 1;
        }
        let target = match card.spec.rarity {
            CardRarity::Common => &mut stats.common,
            CardRarity::Uncommon => &mut stats.uncommon,
            CardRarity::Rare => &mut stats.rare,
            CardRarity::Mythic => &mut stats.mythic,
        };
        record_color_bucket(target, card.spec.color_identity);
    }

    stats
}
