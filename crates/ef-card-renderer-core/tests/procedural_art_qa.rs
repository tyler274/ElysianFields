//! Comprehensive QA gauntlet for `ef-card-renderer-core` with embedded `ef-procedural-card-art`:
//! - Renders 36 distinct HSR/MTG cards across all 5 LODs (180 SVGs total)
//! - Validates well-formed XML tag nesting & balanced `<svg>`, `<defs>`, `<g>`, `<clipPath>`
//! - Verifies ZERO duplicate `id="..."` collisions within a single card OR across all 180 SVGs on one page
//! - Verifies every `url(#...)` resolves strictly within its own card SVG
//! - Verifies non-empty procedural vector artwork inside every card's art window
//! - Verifies ZERO legacy diamond placeholders and ZERO external URLs

use std::collections::{HashMap, HashSet};

use ef_card_renderer_core::{
    CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, CounterBadge, CounterKind,
    DecklistLegality, HsrPathAccent, LayerRole, LoyaltyAbilityRow, ManaColor, PlaneswalkerState,
    PlayableAura, PowerToughnessState, Rgba8, SagaChapterRow, compose_card_layout, render_card_svg,
};

struct CardSeed {
    title: &'static str,
    mana_cost: &'static str,
    colors: &'static [ManaColor],
    frame: CardFrameStyle,
    path: Option<HsrPathAccent>,
    typeline: &'static str,
    rarity: CardRarity,
    oracle: &'static str,
    flavor: Option<&'static str>,
    pt: Option<(i32, i32)>,
    pw: Option<PlaneswalkerState>,
    saga: Vec<SagaChapterRow>,
    keywords: &'static [&'static str],
    foil: bool,
    tapped: bool,
    sick: bool,
    aura: PlayableAura,
    tokens: u32,
    attach: u32,
    seed: u64,
}

fn build_model(spec: CardSeed, idx: usize) -> CardRenderModel {
    CardRenderModel {
        title: spec.title.to_string(),
        mana_cost: spec.mana_cost.to_string(),
        color_identity: spec.colors.to_vec(),
        frame_style: spec.frame,
        hsr_path_accent: spec.path,
        typeline: spec.typeline.to_string(),
        rarity: spec.rarity,
        set_code: "QA1".to_string(),
        collector_number: format!("{:03}/036", idx + 1),
        oracle_text: spec.oracle.to_string(),
        flavor_text: spec.flavor.map(str::to_string),
        power_toughness: spec.pt.map(|(p, t)| PowerToughnessState::base(p, t)),
        planeswalker: spec.pw,
        saga_chapters: spec.saga,
        keywords: spec.keywords.iter().map(|k| (*k).to_string()).collect(),
        counters: if spec.pt.is_some() && idx.is_multiple_of(5) {
            vec![CounterBadge {
                kind: CounterKind::PlusOnePlusOne,
                count: 2,
            }]
        } else {
            Vec::new()
        },
        tapped: spec.tapped,
        summoning_sick: spec.sick,
        playable_aura: spec.aura,
        foil_sheen: spec.foil,
        token_cluster_count: spec.tokens,
        attachment_stack_count: spec.attach,
        art_seed: spec.seed,
        target_tag: if idx.is_multiple_of(3) {
            Some("Creature".to_string())
        } else {
            None
        },
        seat_color: Some(Rgba8::rgb(72, 168, 240)),
        copy_count: (idx as u32 % 4) + 1,
        legality: match idx % 4 {
            0 => DecklistLegality::Legal,
            1 => DecklistLegality::Restricted,
            2 => DecklistLegality::Banned,
            _ => DecklistLegality::NotLegal,
        },
    }
}

fn thirty_six_qa_cards() -> Vec<CardRenderModel> {
    let raw = vec![
        // 1-5: Basic lands
        CardSeed {
            title: "Plains",
            mana_cost: "",
            colors: &[ManaColor::White],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Basic Land \u{2014} Plains",
            rarity: CardRarity::Common,
            oracle: "{T}: Add {W}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::PlayLand,
            tokens: 1,
            attach: 0,
            seed: 101,
        },
        CardSeed {
            title: "Island",
            mana_cost: "",
            colors: &[ManaColor::Blue],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Basic Land \u{2014} Island",
            rarity: CardRarity::Common,
            oracle: "{T}: Add {U}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: true,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 102,
        },
        CardSeed {
            title: "Swamp",
            mana_cost: "",
            colors: &[ManaColor::Black],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Basic Land \u{2014} Swamp",
            rarity: CardRarity::Common,
            oracle: "{T}: Add {B}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::PlayLand,
            tokens: 1,
            attach: 0,
            seed: 103,
        },
        CardSeed {
            title: "Mountain",
            mana_cost: "",
            colors: &[ManaColor::Red],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Basic Land \u{2014} Mountain",
            rarity: CardRarity::Common,
            oracle: "{T}: Add {R}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 104,
        },
        CardSeed {
            title: "Forest",
            mana_cost: "",
            colors: &[ManaColor::Green],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Basic Land \u{2014} Forest",
            rarity: CardRarity::Common,
            oracle: "{T}: Add {G}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::PlayLand,
            tokens: 1,
            attach: 0,
            seed: 105,
        },
        // 6-10: Staple & dual lands
        CardSeed {
            title: "Command Tower",
            mana_cost: "",
            colors: &[
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ],
            frame: CardFrameStyle::LandPinline,
            path: None,
            typeline: "Land",
            rarity: CardRarity::Common,
            oracle: "{T}: Add one mana of any color in your commander's color identity.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 106,
        },
        CardSeed {
            title: "Hallowed Fountain",
            mana_cost: "",
            colors: &[ManaColor::White, ManaColor::Blue],
            frame: CardFrameStyle::HybridSplit(ManaColor::White, ManaColor::Blue),
            path: None,
            typeline: "Land \u{2014} Plains Island",
            rarity: CardRarity::Rare,
            oracle: "Pay 2 life or enters tapped.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 107,
        },
        CardSeed {
            title: "Steam Vents",
            mana_cost: "",
            colors: &[ManaColor::Blue, ManaColor::Red],
            frame: CardFrameStyle::HybridSplit(ManaColor::Blue, ManaColor::Red),
            path: None,
            typeline: "Land \u{2014} Island Mountain",
            rarity: CardRarity::Rare,
            oracle: "Pay 2 life or enters tapped.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: true,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 108,
        },
        CardSeed {
            title: "Watery Grave",
            mana_cost: "",
            colors: &[ManaColor::Blue, ManaColor::Black],
            frame: CardFrameStyle::HybridSplit(ManaColor::Blue, ManaColor::Black),
            path: None,
            typeline: "Land \u{2014} Island Swamp",
            rarity: CardRarity::Rare,
            oracle: "Pay 2 life or enters tapped.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 109,
        },
        CardSeed {
            title: "Belobog Citadel Gate",
            mana_cost: "",
            colors: &[ManaColor::White, ManaColor::Red],
            frame: CardFrameStyle::LandPinline,
            path: Some(HsrPathAccent::Preservation),
            typeline: "Land \u{2014} Fortress",
            rarity: CardRarity::Uncommon,
            oracle: "{T}: Add {W} or {R}.",
            flavor: Some("Built to outlast the Eternal Freeze."),
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 110,
        },
        // 11-16: Artifacts, Equipment, Spells, Enchantment
        CardSeed {
            title: "Sol Ring",
            mana_cost: "{1}",
            colors: &[],
            frame: CardFrameStyle::ArtifactSilver,
            path: None,
            typeline: "Artifact",
            rarity: CardRarity::Uncommon,
            oracle: "{T}: Add {C}{C}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::ActivateAbility,
            tokens: 1,
            attach: 0,
            seed: 111,
        },
        CardSeed {
            title: "Arcane Signet",
            mana_cost: "{2}",
            colors: &[],
            frame: CardFrameStyle::ColorlessTranslucent,
            path: None,
            typeline: "Artifact",
            rarity: CardRarity::Common,
            oracle: "{T}: Add one mana of any color.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 112,
        },
        CardSeed {
            title: "Cloud-Piercer Lance",
            mana_cost: "{2}{W}",
            colors: &[ManaColor::White],
            frame: CardFrameStyle::MonoW,
            path: Some(HsrPathAccent::Hunt),
            typeline: "Artifact \u{2014} Equipment",
            rarity: CardRarity::Rare,
            oracle: "Equipped creature gets +2/+1 and first strike.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &["Equip"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 1,
            seed: 113,
        },
        CardSeed {
            title: "Amber Covenant",
            mana_cost: "{1}{W}",
            colors: &[ManaColor::White],
            frame: CardFrameStyle::MonoW,
            path: Some(HsrPathAccent::Preservation),
            typeline: "Enchantment \u{2014} Aura",
            rarity: CardRarity::Uncommon,
            oracle: "Enchanted creature has ward {2}.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &["Ward"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::CastSorcery,
            tokens: 1,
            attach: 0,
            seed: 114,
        },
        CardSeed {
            title: "Starlight Volley",
            mana_cost: "{1}{U}",
            colors: &[ManaColor::Blue],
            frame: CardFrameStyle::MonoU,
            path: Some(HsrPathAccent::Erudition),
            typeline: "Instant",
            rarity: CardRarity::Common,
            oracle: "Draw a card. Scry 2.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::CastInstant,
            tokens: 1,
            attach: 0,
            seed: 115,
        },
        CardSeed {
            title: "Astral Convergence",
            mana_cost: "{2}{U}{B}",
            colors: &[ManaColor::Blue, ManaColor::Black],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Remembrance),
            typeline: "Sorcery",
            rarity: CardRarity::Mythic,
            oracle: "Surveil 3, then draw two cards.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &[],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::CastSorcery,
            tokens: 1,
            attach: 0,
            seed: 116,
        },
        // 17-28: HSR Legendary Creatures covering all 8 HsrPathAccent values + all mono/gold frames
        CardSeed {
            title: "Stelle, Astral Trailblazer",
            mana_cost: "{1}{W}{U}",
            colors: &[ManaColor::White, ManaColor::Blue],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Preservation),
            typeline: "Legendary Creature \u{2014} Explorer",
            rarity: CardRarity::Mythic,
            oracle: "Vigilance. Rules are meant to be broken.",
            flavor: Some("Check the trash can again."),
            pt: Some((3, 4)),
            pw: None,
            saga: vec![],
            keywords: &["Vigilance"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::CommandZone,
            tokens: 1,
            attach: 1,
            seed: 201,
        },
        CardSeed {
            title: "Himeko, Trailblaze Navigator",
            mana_cost: "{2}{R}{W}",
            colors: &[ManaColor::Red, ManaColor::White],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Erudition),
            typeline: "Legendary Creature \u{2014} Artificer",
            rarity: CardRarity::Mythic,
            oracle: "Haste. Deal 2 damage on orbital strike.",
            flavor: Some("Witness the will of the weak."),
            pt: Some((4, 3)),
            pw: None,
            saga: vec![],
            keywords: &["Haste"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::CommandZone,
            tokens: 1,
            attach: 0,
            seed: 202,
        },
        CardSeed {
            title: "Jingliu, Lunar Edge",
            mana_cost: "{2}{B}{R}",
            colors: &[ManaColor::Black, ManaColor::Red],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Destruction),
            typeline: "Legendary Creature \u{2014} Warrior",
            rarity: CardRarity::Mythic,
            oracle: "Double strike while enhanced.",
            flavor: None,
            pt: Some((5, 3)),
            pw: None,
            saga: vec![],
            keywords: &["Menace"],
            foil: false,
            tapped: false,
            sick: true,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 203,
        },
        CardSeed {
            title: "Seele, Quantum Surge",
            mana_cost: "{1}{U}{G}",
            colors: &[ManaColor::Blue, ManaColor::Green],
            frame: CardFrameStyle::HybridSplit(ManaColor::Blue, ManaColor::Green),
            path: Some(HsrPathAccent::Hunt),
            typeline: "Legendary Creature \u{2014} Rogue",
            rarity: CardRarity::Rare,
            oracle: "Whenever Seele defeats a blocker, untap her.",
            flavor: None,
            pt: Some((3, 2)),
            pw: None,
            saga: vec![],
            keywords: &["Flash"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::CastInstant,
            tokens: 1,
            attach: 0,
            seed: 204,
        },
        CardSeed {
            title: "Herta, Station Genius",
            mana_cost: "{2}{U}",
            colors: &[ManaColor::Blue],
            frame: CardFrameStyle::MonoU,
            path: Some(HsrPathAccent::Erudition),
            typeline: "Legendary Creature \u{2014} Wizard",
            rarity: CardRarity::Rare,
            oracle: "Spin to deal 1 damage to each creature.",
            flavor: Some("Time to twirl."),
            pt: Some((2, 3)),
            pw: None,
            saga: vec![],
            keywords: &["Flying"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 3,
            attach: 0,
            seed: 205,
        },
        CardSeed {
            title: "Robin, Reverie Voice",
            mana_cost: "{2}{W}{W}",
            colors: &[ManaColor::White],
            frame: CardFrameStyle::MonoW,
            path: Some(HsrPathAccent::Harmony),
            typeline: "Legendary Creature \u{2014} Bard",
            rarity: CardRarity::Mythic,
            oracle: "Other creatures you control get +1/+1.",
            flavor: None,
            pt: Some((2, 4)),
            pw: None,
            saga: vec![],
            keywords: &["Lifelink"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 206,
        },
        CardSeed {
            title: "Acheron, Horizon Drift",
            mana_cost: "{2}{B}{B}",
            colors: &[ManaColor::Black],
            frame: CardFrameStyle::MonoB,
            path: Some(HsrPathAccent::Nihility),
            typeline: "Legendary Creature \u{2014} Ronin",
            rarity: CardRarity::Mythic,
            oracle: "Deathtouch. Slash all creatures on nine stacks.",
            flavor: None,
            pt: Some((4, 4)),
            pw: None,
            saga: vec![],
            keywords: &["Deathtouch"],
            foil: true,
            tapped: true,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 207,
        },
        CardSeed {
            title: "Luocha, Arbor Physician",
            mana_cost: "{1}{G}{W}",
            colors: &[ManaColor::Green, ManaColor::White],
            frame: CardFrameStyle::MonoG,
            path: Some(HsrPathAccent::Abundance),
            typeline: "Legendary Creature \u{2014} Cleric",
            rarity: CardRarity::Rare,
            oracle: "Whenever a creature attacks, gain 2 life.",
            flavor: None,
            pt: Some((2, 5)),
            pw: None,
            saga: vec![],
            keywords: &["Reach"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 208,
        },
        CardSeed {
            title: "Black Swan, Memory Weaver",
            mana_cost: "{2}{U}{B}",
            colors: &[ManaColor::Blue, ManaColor::Black],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Remembrance),
            typeline: "Legendary Creature \u{2014} Seer",
            rarity: CardRarity::Mythic,
            oracle: "Put an Arcana counter on target creature.",
            flavor: None,
            pt: Some((3, 3)),
            pw: None,
            saga: vec![],
            keywords: &["Flying"],
            foil: false,
            tapped: false,
            sick: true,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 209,
        },
        CardSeed {
            title: "Blade, Unyielding Thorns",
            mana_cost: "{1}{R}{B}",
            colors: &[ManaColor::Red, ManaColor::Black],
            frame: CardFrameStyle::MonoR,
            path: Some(HsrPathAccent::Destruction),
            typeline: "Legendary Creature \u{2014} Berserker",
            rarity: CardRarity::Rare,
            oracle: "Pay 2 life: Blade gets +2/+0.",
            flavor: None,
            pt: Some((3, 5)),
            pw: None,
            saga: vec![],
            keywords: &["Trample"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 210,
        },
        CardSeed {
            title: "Gepard, Shield of Belobog",
            mana_cost: "{3}{W}",
            colors: &[ManaColor::White],
            frame: CardFrameStyle::MonoW,
            path: Some(HsrPathAccent::Preservation),
            typeline: "Legendary Creature \u{2014} Knight",
            rarity: CardRarity::Rare,
            oracle: "Defender. Put shield counters on your team.",
            flavor: None,
            pt: Some((2, 6)),
            pw: None,
            saga: vec![],
            keywords: &["Defender"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 211,
        },
        CardSeed {
            title: "Bronya, Supreme Guardian",
            mana_cost: "{1}{W}{U}",
            colors: &[ManaColor::White, ManaColor::Blue],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Harmony),
            typeline: "Legendary Creature \u{2014} Noble",
            rarity: CardRarity::Mythic,
            oracle: "Untap target creature; it gains haste.",
            flavor: None,
            pt: Some((2, 3)),
            pw: None,
            saga: vec![],
            keywords: &["Vigilance"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::CommandZone,
            tokens: 1,
            attach: 0,
            seed: 212,
        },
        // 29-32: Special frame styles (PlaneswalkerTall, SagaVertical, DoubleFaced front & back)
        CardSeed {
            title: "Welt, Astral Anchor",
            mana_cost: "{3}{U}{B}",
            colors: &[ManaColor::Blue, ManaColor::Black],
            frame: CardFrameStyle::PlaneswalkerTall,
            path: Some(HsrPathAccent::Nihility),
            typeline: "Legendary Planeswalker \u{2014} Welt",
            rarity: CardRarity::Mythic,
            oracle: "Gravity bends to the old animator's cane.",
            flavor: None,
            pt: None,
            pw: Some(PlaneswalkerState {
                loyalty: 4,
                abilities: vec![
                    LoyaltyAbilityRow {
                        cost: 1,
                        text: "Tap target creature.".to_string(),
                    },
                    LoyaltyAbilityRow {
                        cost: -2,
                        text: "Return target permanent to hand.".to_string(),
                    },
                    LoyaltyAbilityRow {
                        cost: -6,
                        text: "Create an emblem delaying turns.".to_string(),
                    },
                ],
            }),
            saga: vec![],
            keywords: &[],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::ActivateAbility,
            tokens: 1,
            attach: 0,
            seed: 301,
        },
        CardSeed {
            title: "Chronicle of the Astral Express",
            mana_cost: "{2}{W}{U}",
            colors: &[ManaColor::White, ManaColor::Blue],
            frame: CardFrameStyle::SagaVertical,
            path: Some(HsrPathAccent::Remembrance),
            typeline: "Enchantment \u{2014} Saga",
            rarity: CardRarity::Rare,
            oracle: "Departures between dying stars.",
            flavor: None,
            pt: None,
            pw: None,
            saga: vec![
                SagaChapterRow {
                    numeral: "I".to_string(),
                    text: "Search for a basic land.".to_string(),
                    active: true,
                },
                SagaChapterRow {
                    numeral: "II".to_string(),
                    text: "Draw two cards.".to_string(),
                    active: false,
                },
                SagaChapterRow {
                    numeral: "III".to_string(),
                    text: "Creatures gain flying.".to_string(),
                    active: false,
                },
            ],
            keywords: &[],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 302,
        },
        CardSeed {
            title: "Firefly, Gentle Spark",
            mana_cost: "{1}{R}{W}",
            colors: &[ManaColor::Red, ManaColor::White],
            frame: CardFrameStyle::DoubleFaced {
                front_face: "Firefly, Gentle Spark".to_string(),
                is_back: false,
            },
            path: Some(HsrPathAccent::Destruction),
            typeline: "Legendary Creature \u{2014} Pilot",
            rarity: CardRarity::Mythic,
            oracle: "Transform at the start of combat.",
            flavor: None,
            pt: Some((2, 2)),
            pw: None,
            saga: vec![],
            keywords: &["Lifelink"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 303,
        },
        CardSeed {
            title: "SAM, Molten Armor",
            mana_cost: "",
            colors: &[ManaColor::Red, ManaColor::White],
            frame: CardFrameStyle::DoubleFaced {
                front_face: "Firefly, Gentle Spark".to_string(),
                is_back: true,
            },
            path: Some(HsrPathAccent::Destruction),
            typeline: "Legendary Artifact Creature \u{2014} Armor",
            rarity: CardRarity::Mythic,
            oracle: "Flying, haste. Deal 3 damage when attacking.",
            flavor: None,
            pt: Some((5, 4)),
            pw: None,
            saga: vec![],
            keywords: &["Flying", "Haste"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 304,
        },
        // 33-36: Additional HSR / MTG variety & XML escaping stress card
        CardSeed {
            title: "Kafka, Spirit Whisper",
            mana_cost: "{2}{B}{R}",
            colors: &[ManaColor::Black, ManaColor::Red],
            frame: CardFrameStyle::MonoB,
            path: Some(HsrPathAccent::Nihility),
            typeline: "Legendary Creature \u{2014} Assassin",
            rarity: CardRarity::Mythic,
            oracle: "Detonate all DoT effects on attack.",
            flavor: Some("Listen to me."),
            pt: Some((3, 4)),
            pw: None,
            saga: vec![],
            keywords: &["Menace"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 401,
        },
        CardSeed {
            title: "Silver Wolf, Aether Hacker",
            mana_cost: "{1}{U}{B}",
            colors: &[ManaColor::Blue, ManaColor::Black],
            frame: CardFrameStyle::MonoU,
            path: Some(HsrPathAccent::Nihility),
            typeline: "Legendary Creature \u{2014} Hacker",
            rarity: CardRarity::Rare,
            oracle: "Implant a weakness matching your commander.",
            flavor: None,
            pt: Some((2, 2)),
            pw: None,
            saga: vec![],
            keywords: &["Hexproof"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::CastInstant,
            tokens: 1,
            attach: 0,
            seed: 402,
        },
        CardSeed {
            title: "Jing Yuan, Lightning Lord",
            mana_cost: "{3}{W}{R}",
            colors: &[ManaColor::White, ManaColor::Red],
            frame: CardFrameStyle::MulticolorGold,
            path: Some(HsrPathAccent::Erudition),
            typeline: "Legendary Creature \u{2014} General",
            rarity: CardRarity::Mythic,
            oracle: "Create a 4/4 Lightning-Lord token.",
            flavor: None,
            pt: Some((4, 5)),
            pw: None,
            saga: vec![],
            keywords: &["Vigilance"],
            foil: true,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 2,
            attach: 0,
            seed: 403,
        },
        CardSeed {
            title: "Blade <of> \"Dawn\" & 'Dusk'",
            mana_cost: "{2}{R}{G}",
            colors: &[ManaColor::Red, ManaColor::Green],
            frame: CardFrameStyle::HybridSplit(ManaColor::Red, ManaColor::Green),
            path: Some(HsrPathAccent::Hunt),
            typeline: "Artifact & Equipment <Mythic>",
            rarity: CardRarity::Special,
            oracle: "If power > 3 & toughness < 5, deal 2 damage.",
            flavor: Some("<\"A & B\"'s oath>"),
            pt: None,
            pw: None,
            saga: vec![],
            keywords: &["Trample"],
            foil: false,
            tapped: false,
            sick: false,
            aura: PlayableAura::None,
            tokens: 1,
            attach: 0,
            seed: 404,
        },
    ];
    assert_eq!(raw.len(), 36);
    raw.into_iter()
        .enumerate()
        .map(|(i, s)| build_model(s, i))
        .collect()
}

/// Validates well-formed XML tag nesting strictly using a tag stack.
fn assert_well_formed_xml_tags(svg: &str, label: &str) {
    let mut stack: Vec<String> = Vec::new();
    let mut counts_open: HashMap<String, usize> = HashMap::new();
    let mut counts_close: HashMap<String, usize> = HashMap::new();
    let bytes = svg.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            // Find closing '>' respecting quoted attribute values.
            let mut j = i + 1;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                let b = bytes[j];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            assert!(j < bytes.len(), "unterminated tag in {label}");
            let raw_tag = svg[i + 1..j].trim();
            assert!(!raw_tag.is_empty(), "empty tag <> in {label}");

            if let Some(stripped) = raw_tag.strip_prefix('/') {
                let close_name = stripped.trim();
                let popped = stack.pop().unwrap_or_else(|| {
                    panic!("unexpected </{close_name}> with empty stack in {label}")
                });
                assert_eq!(
                    popped, close_name,
                    "mismatched tag </{close_name}> vs <{popped}> in {label}"
                );
                *counts_close.entry(close_name.to_string()).or_insert(0) += 1;
            } else if raw_tag.ends_with('/') {
                // Self-closing tag: valid, balanced automatically.
            } else {
                let open_name = raw_tag
                    .split_whitespace()
                    .next()
                    .unwrap_or_else(|| panic!("missing tag name in <{raw_tag}> for {label}"));
                *counts_open.entry(open_name.to_string()).or_insert(0) += 1;
                stack.push(open_name.to_string());
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }

    assert!(stack.is_empty(), "unclosed XML tags in {label}: {stack:?}");
    for required in ["svg", "defs", "g", "clipPath"] {
        assert_eq!(
            counts_open.get(required).copied().unwrap_or(0),
            counts_close.get(required).copied().unwrap_or(0),
            "unbalanced <{required}> in {label}"
        );
    }
    assert!(
        counts_open.get("svg").copied().unwrap_or(0) >= 2,
        "expected outer + nested art <svg> in {label}"
    );
    assert!(
        counts_open.get("defs").copied().unwrap_or(0) >= 2,
        "expected outer + nested art <defs> in {label}"
    );
    assert_eq!(
        counts_open.get("title").copied().unwrap_or(0),
        1,
        "expected exactly one <title> (nested art title stripped) in {label}"
    );
}

fn collect_all_ids(svg: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = svg;
    while let Some(pos) = rest.find(" id=\"") {
        let after = &rest[pos + 5..];
        let end = after.find('"').expect("closing quote for id");
        ids.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    ids
}

fn collect_url_refs(svg: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut rest = svg;
    while let Some(pos) = rest.find("url(#") {
        let after = &rest[pos + 5..];
        let end = after.find(')').expect("closing paren for url(#...)");
        refs.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    refs
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn assert_no_external_urls(svg: &str, label: &str) {
    let scrubbed = svg.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
    let lower = scrubbed.to_ascii_lowercase();
    for forbidden in [
        "http://",
        "https://",
        "xlink:href=",
        "href=",
        "src=",
        "url(http",
        "url(data:",
        "//cdn.",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden external URL pattern '{forbidden}' found in {label}"
        );
    }
}

fn assert_non_empty_procedural_art_and_no_diamond_placeholder(svg: &str, label: &str) {
    let marker = "viewBox=\"0 0 320 200\" preserveAspectRatio=\"xMidYMid slice\"";
    let start = svg
        .find(marker)
        .unwrap_or_else(|| panic!("missing embedded procedural art svg in {label}"));
    let tag_end = start + svg[start..].find('>').expect("nested svg tag end");
    let open_tag = &svg[start..=tag_end];
    let subject = extract_attr(open_tag, "data-subject").expect("data-subject");
    let backdrop = extract_attr(open_tag, "data-backdrop").expect("data-backdrop");
    let digest = extract_attr(open_tag, "data-digest").expect("data-digest");
    assert!(
        !subject.is_empty() && subject != "unknown",
        "empty/unknown subject in {label}"
    );
    assert!(
        !backdrop.is_empty() && backdrop != "unknown",
        "empty/unknown backdrop in {label}"
    );
    assert_eq!(digest.len(), 16, "invalid digest length in {label}");
    assert!(
        u64::from_str_radix(digest, 16).unwrap_or(0) != 0,
        "zero digest in {label}"
    );

    let body_start = tag_end + 1;
    let body_end = body_start
        + svg[body_start..]
            .find("</svg>")
            .unwrap_or_else(|| panic!("missing closing </svg> for art window in {label}"));
    let art_body = &svg[body_start..body_end];

    // Confirm substantial procedural vector artwork exists inside the art window.
    let primitive_count = art_body.matches("<path").count()
        + art_body.matches("<circle").count()
        + art_body.matches("<ellipse").count()
        + art_body.matches("<polygon").count()
        + art_body.matches("<rect").count();
    assert!(
        primitive_count >= 10,
        "expected rich procedural art (>=10 vector primitives) in {label}, found {primitive_count}"
    );
    assert!(
        art_body.len() >= 600,
        "procedural art body unexpectedly tiny ({} bytes) in {label}",
        art_body.len()
    );

    // Confirm legacy placeholder diamond/ring pattern is completely gone.
    assert!(
        !art_body.contains("stroke-opacity=\"0.42\" stroke-width=\"1.0\""),
        "legacy diamond placeholder detected in {label}"
    );
    assert!(
        !art_body.contains("fill-opacity=\"0.28\" stroke=\"#f8f2e2\""),
        "legacy diamond placeholder polygon detected in {label}"
    );
}

#[test]
fn qa_36_cards_across_all_5_lods_well_formed_unique_ids_rich_art_offline_only() {
    let cards = thirty_six_qa_cards();
    assert_eq!(cards.len(), 36);

    let mut page_ids: HashSet<String> = HashSet::new();
    let mut full_inspect_digests: HashSet<String> = HashSet::new();
    let mut total_rendered = 0usize;

    for card in &cards {
        for lod in CardRenderLod::ALL {
            let label = format!("{} @ {}", card.title, lod.key());
            let scene = compose_card_layout(card, lod);
            assert!(
                scene.all_rects_in_bounds(),
                "rect out of bounds for {label}"
            );
            assert!(
                scene.primary_slot_overlaps().is_empty(),
                "primary overlap for {label}: {:?}",
                scene.primary_slot_overlaps()
            );
            assert!(
                scene.layers.iter().any(|l| l.role == LayerRole::ArtWindow),
                "missing ArtWindow layer for {label}"
            );

            let svg = render_card_svg(card, lod);
            // Determinism check on re-render.
            assert_eq!(
                svg,
                render_card_svg(card, lod),
                "non-deterministic SVG for {label}"
            );

            // Strict XML well-formedness and balanced tags.
            assert_well_formed_xml_tags(&svg, &label);

            // Offline-only: zero external URLs.
            assert_no_external_urls(&svg, &label);

            // Rich non-empty procedural artwork inside art window, zero diamond placeholders.
            assert_non_empty_procedural_art_and_no_diamond_placeholder(&svg, &label);

            // Verify ID uniqueness inside this SVG AND across the entire simulated DOM page.
            let ids = collect_all_ids(&svg);
            assert!(
                ids.len() >= 10,
                "expected >=10 scoped SVG IDs in {label}, got {}",
                ids.len()
            );
            let mut local_ids: HashSet<String> = HashSet::with_capacity(ids.len());
            for id in &ids {
                assert!(
                    local_ids.insert(id.clone()),
                    "duplicate id=\"{id}\" within single card SVG for {label}"
                );
                assert!(
                    page_ids.insert(id.clone()),
                    "cross-card DOM id=\"{id}\" collision on {label}"
                );
            }

            // Every url(#...) reference must resolve strictly inside this card's own IDs.
            for r in collect_url_refs(&svg) {
                assert!(
                    local_ids.contains(&r),
                    "unresolved url(#{r}) inside {label}"
                );
            }

            if lod == CardRenderLod::FullInspect {
                let marker = "viewBox=\"0 0 320 200\" preserveAspectRatio=\"xMidYMid slice\"";
                let start = svg.find(marker).expect("art svg");
                let tag_end = start + svg[start..].find('>').expect("end");
                let digest = extract_attr(&svg[start..=tag_end], "data-digest").expect("digest");
                full_inspect_digests.insert(digest.to_string());
            }

            total_rendered += 1;
        }
    }

    assert_eq!(total_rendered, 180);
    assert_eq!(
        full_inspect_digests.len(),
        36,
        "expected every one of the 36 distinct cards to produce distinct procedural art"
    );
    assert!(
        page_ids.len() > 2_000,
        "unexpectedly few global DOM IDs: {}",
        page_ids.len()
    );
}

#[test]
fn qa_same_card_different_art_seeds_have_zero_dom_id_collisions() {
    let base = thirty_six_qa_cards().into_iter().next().unwrap();
    let mut global_ids = HashSet::new();

    for seed in 0..8u64 {
        let mut card = base.clone();
        card.art_seed = seed;
        let svg = render_card_svg(&card, CardRenderLod::HandCard);
        assert_well_formed_xml_tags(&svg, &format!("seed-{seed}"));
        for id in collect_all_ids(&svg) {
            assert!(
                global_ids.insert(id.clone()),
                "id collision across art_seed variants: id=\"{id}\" at seed={seed}"
            );
        }
    }
}
