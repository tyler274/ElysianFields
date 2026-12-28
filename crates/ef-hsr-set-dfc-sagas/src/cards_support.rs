//! Dual lands (`016`-`021`), Path artifacts & equipment (`022`-`026`),
//! Mardu Superbreak support (`027`-`035`), and Grixis Stellaron support
//! (`036`-`044`) for the `EFX` expansion.

use ef_design_workbench::{AbilitySpec, CardBlueprint, CardSupertype, CardType, SpellEffectTiming};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{Color, CommanderLegality};

use crate::builders::{CardSeed, id_of, mana};

/// Returns the 29 supporting blueprints (`016`-`044`) completing the 48-blueprint `EFX` set.
pub(crate) fn support_cards() -> Vec<CardBlueprint> {
    vec![
        // ---- Dual / Expansion Lands (6 cards = 016..=021) ----
        CardSeed {
            num: "016",
            id: "efx-016",
            name: "Stellaron Foundry",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::Black, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {B} or {R}; enters tapped unless you control a Legendary creature or planeswalker.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Stellaron Foundry enters tapped unless you control a legendary permanent. {T}: Add {B} or {R}."
                .to_owned(),
            flavor_text: "Molten containment rings hum beneath the rusted orbital dock."
                .to_owned(),
            art_prompt: "Industrial cavern illuminated by crimson plasma crucibles pouring into obsidian star-forged molds."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "017",
            id: "efx-017",
            name: "Golden Hour Promenade",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::Red, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {R} or {W}; enters tapped unless you control a Legendary permanent.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Golden Hour Promenade enters tapped unless you control a legendary permanent. {T}: Add {R} or {W}."
                .to_owned(),
            flavor_text: "Every marquee promises a midnight that never remembers dawn."
                .to_owned(),
            art_prompt: "Sweeping art-deco boulevard bathed in amber neon streetlights and floating brass clocks."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "018",
            id: "efx-018",
            name: "Astral Archive Sanctum",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::Blue, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {U} or {B}; enters tapped unless you control a Legendary permanent.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Astral Archive Sanctum enters tapped unless you control a legendary permanent. {T}: Add {U} or {B}."
                .to_owned(),
            flavor_text: "Every memory deleted elsewhere settles quietly along these obsidian shelves."
                .to_owned(),
            art_prompt: "Towering circular star-library suspended in midnight void with drifting blue data ribbons."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "019",
            id: "efx-019",
            name: "Scalegorge Tidepool",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::Green, Color::Blue]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {G} or {U}; enters tapped unless you control a Legendary permanent.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Scalegorge Tidepool enters tapped unless you control a legendary permanent. {T}: Add {G} or {U}."
                .to_owned(),
            flavor_text: "The parted sea leaves salt-white steps open for those who remember old oaths."
                .to_owned(),
            art_prompt: "Parted turquoise ocean walls revealing ancient emerald dragon carvings along a sunken stone bridge."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Abundance),
            element: Some(ElementalType::Wind),
            commander: CommanderLegality::NotEligible,
            min_book: 2,
        }
        .build(),
        CardSeed {
            num: "020",
            id: "efx-020",
            name: "Dawncloud Terraces",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::Green, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {G} or {W}; enters tapped unless you control a Legendary permanent.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Dawncloud Terraces enters tapped unless you control a legendary permanent. {T}: Add {G} or {W}."
                .to_owned(),
            flavor_text: "Sunlit laurel gardens float high above the bronze walls of the sacred city."
                .to_owned(),
            art_prompt: "Tiered white marble colonnades draped in olive vines above sunlit golden clouds."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 4,
        }
        .build(),
        CardSeed {
            num: "021",
            id: "efx-021",
            name: "Penacony Grand Crossroads",
            mana_cost: mana(0, &[]),
            color_identity: id_of(&[Color::White, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Land],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {W} or {B}; enters tapped unless you control a Legendary permanent.".to_owned(),
                effect_tags: vec!["mana".to_owned(), "dual_land".to_owned()],
            }],
            rules_text: "Penacony Grand Crossroads enters tapped unless you control a legendary permanent. {T}: Add {W} or {B}."
                .to_owned(),
            flavor_text: "Half the foyer glows with gold leaf; the other half settles debts in silence."
                .to_owned(),
            art_prompt: "Grand monochrome-and-gold hotel atrium divided between sunlit stained glass and deep velvet shadow."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Remembrance),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        // ---- Path Artifacts & Light Cone Equipment (5 cards = 022..=026) ----
        CardSeed {
            num: "022",
            id: "efx-022",
            name: "Whereabouts Should Dreams Rest",
            mana_cost: mana(2, &[Color::Red]),
            color_identity: id_of(&[Color::Red]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Artifact],
            subtypes: &["Equipment", "Light-Cone"],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Static {
                    summary: "Equipped creature gets +2/+1 and gains \"Whenever this creature attacks, deal 1 damage to each opponent.\"".to_owned(),
                    layer_hint: Some(7),
                },
                AbilitySpec::Activated {
                    cost: "Equip {2}".to_owned(),
                    summary: "Attach to target creature you control.".to_owned(),
                    effect_tags: vec!["equipment".to_owned(), "superbreak".to_owned()],
                },
            ],
            rules_text: "Equipped creature gets +2/+1 and has \"Whenever this creature attacks, it deals 1 damage to each opponent.\" Equip {2}."
                .to_owned(),
            flavor_text: "Like fireflies burning to outshine a fleeting summer night."
                .to_owned(),
            art_prompt: "Crystalline glass light-cone card glowing with drifting emerald-gold embers and a poised silver mecha silhouette."
                .to_owned(),
            vfx_cue: Some("vfx:efx:lightcone_whereabouts"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "023",
            id: "efx-023",
            name: "Patience Is All You Need",
            mana_cost: mana(2, &[Color::Black]),
            color_identity: id_of(&[Color::Black]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Artifact],
            subtypes: &["Equipment", "Light-Cone"],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Static {
                    summary: "Equipped creature gets +2/+2 and gains \"Whenever this creature attacks, each opponent loses 1 life.\"".to_owned(),
                    layer_hint: Some(7),
                },
                AbilitySpec::Activated {
                    cost: "Equip {2}".to_owned(),
                    summary: "Attach to target creature you control.".to_owned(),
                    effect_tags: vec!["equipment".to_owned(), "dot".to_owned()],
                },
            ],
            rules_text: "Equipped creature gets +2/+2 and has \"Whenever this creature attacks, each opponent loses 1 life.\" Equip {2}."
                .to_owned(),
            flavor_text: "Wait until the thread tightens around every heartbeat in the room."
                .to_owned(),
            art_prompt: "Elegant violet light-cone framing a gloved hand under falling rain and glowing crimson web threads."
                .to_owned(),
            vfx_cue: Some("vfx:efx:lightcone_patience"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "024",
            id: "efx-024",
            name: "Astral Warp Compass",
            mana_cost: mana(2, &[]),
            color_identity: id_of(&[]),
            supertypes: &[],
            card_types: &[CardType::Artifact],
            subtypes: &[],
            rarity: CardRarity::Uncommon,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add one mana of any color in your commander's identity.".to_owned(),
                effect_tags: vec!["ramp".to_owned(), "mana".to_owned()],
            }],
            rules_text: "{T}: Add one mana of any color in your commander's color identity. {3}, {T}, Sacrifice Astral Warp Compass: Draw a card."
                .to_owned(),
            flavor_text: "Its brass needle ignores north entirely and points straight at the nearest crisis."
                .to_owned(),
            art_prompt: "Ornate gold-and-sapphire astrolabe compass floating over a velvet navigation chart."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Erudition),
            element: None,
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "025",
            id: "efx-025",
            name: "Memory Zone Prism",
            mana_cost: mana(3, &[]),
            color_identity: id_of(&[]),
            supertypes: &[],
            card_types: &[CardType::Artifact],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Activated {
                cost: "{2}, {T}".to_owned(),
                summary: "Scry 2; if you control a transformed permanent or a Saga, draw a card.".to_owned(),
                effect_tags: vec!["scry".to_owned(), "dfc".to_owned(), "draw".to_owned()],
            }],
            rules_text: "{2}, {T}: Scry 2. If you control a transformed permanent or a Saga, draw a card."
                .to_owned(),
            flavor_text: "Refracting one afternoon into seven possible endings."
                .to_owned(),
            art_prompt: "Floating crystalline octahedron splitting silver moonlight into delicate pastel memory shards."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Remembrance),
            element: Some(ElementalType::Ice),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "026",
            id: "efx-026",
            name: "Superbreak Igniter",
            mana_cost: mana(1, &[Color::Red, Color::White]),
            color_identity: id_of(&[Color::Red, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Artifact],
            subtypes: &["Relic"],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever you attack an opponent with the most life".to_owned(),
                summary: "Deal 2 Superbreak damage to that opponent.".to_owned(),
                effect_tags: vec!["superbreak".to_owned(), "burn".to_owned()],
            }],
            rules_text: "Whenever you attack an opponent with the most life, Superbreak Igniter deals 2 damage to that opponent."
                .to_owned(),
            flavor_text: "Once the toughness bar shatters, every spark hits like a falling star."
                .to_owned(),
            art_prompt: "Compact brass-and-emerald thermal core erupting with concentric golden shockwave rings."
                .to_owned(),
            vfx_cue: Some("vfx:efx:superbreak_igniter_pulse"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        // ---- Mardu Superbreak Support (9 cards = 027..=035) ----
        CardSeed {
            num: "027",
            id: "efx-027",
            name: "Iron Cavalry Vanguard",
            mana_cost: mana(1, &[Color::Red]),
            color_identity: id_of(&[Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Knight"],
            rarity: CardRarity::Common,
            stats: Some((2, 2)),
            loyalty: None,
            keywords: &["Haste"],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever Iron Cavalry Vanguard attacks".to_owned(),
                summary: "It gets +1/+0 until end of turn if you control an Artifact creature.".to_owned(),
                effect_tags: vec!["aggro".to_owned()],
            }],
            rules_text: "Haste. Whenever Iron Cavalry Vanguard attacks while you control an artifact or Equipment, it gets +1/+0 until end of turn."
                .to_owned(),
            flavor_text: "First through the breach, last to let the reactor cool."
                .to_owned(),
            art_prompt: "Sleek white armored knight charging across scorched volcanic ash trailing bright orange thrusters."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "028",
            id: "efx-028",
            name: "Glamoth Skybreaker",
            mana_cost: mana(2, &[Color::White]),
            color_identity: id_of(&[Color::White]),
            supertypes: &[],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Soldier"],
            rarity: CardRarity::Uncommon,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &["Flying", "Vigilance"],
            abilities: vec![AbilitySpec::Etb {
                summary: "Gain 2 life.".to_owned(),
                effect_tags: vec!["lifegain".to_owned()],
            }],
            rules_text: "Flying, vigilance. When Glamoth Skybreaker enters, you gain 2 life."
                .to_owned(),
            flavor_text: "They guarded a sky already turning to ember."
                .to_owned(),
            art_prompt: "Winged silver cavalry pilot hovering before a burning horizon with raised plasma halberd."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "029",
            id: "efx-029",
            name: "Firefly's Ember Echo",
            mana_cost: mana(0, &[Color::Red, Color::White]),
            color_identity: id_of(&[Color::Red, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Uncommon,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Deal 3 damage to any target; if a creature dealt damage this way dies this turn, you gain 2 life.".to_owned(),
                effect_tags: vec!["removal".to_owned(), "lifegain".to_owned()],
            }],
            rules_text: "Firefly's Ember Echo deals 3 damage to any target. If a creature dealt damage this way dies this turn, you gain 2 life."
                .to_owned(),
            flavor_text: "A brief flare bright enough to light the way home."
                .to_owned(),
            art_prompt: "Arcing green-gold firefly trail shattering a dark swarm shard midair."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "030",
            id: "efx-030",
            name: "Molten Complete Combustion",
            mana_cost: mana(2, &[Color::Red, Color::White]),
            color_identity: id_of(&[Color::Red, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Sorcery,
                summary: "Creatures you control get +2/+0 and gain first strike and lifelink until end of turn.".to_owned(),
                effect_tags: vec!["finisher".to_owned(), "superbreak".to_owned()],
            }],
            rules_text: "Creatures you control get +2/+0 and gain first strike and lifelink until end of turn."
                .to_owned(),
            flavor_text: "All secondary limiters off. Fight to live."
                .to_owned(),
            art_prompt: "Supernova burst of teal-and-gold plasma engulfing a charging phalanx of armored silhouettes."
                .to_owned(),
            vfx_cue: Some("vfx:efx:complete_combustion_wave"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "031",
            id: "efx-031",
            name: "Cavalry Breakpoint Strike",
            mana_cost: mana(1, &[Color::Black]),
            color_identity: id_of(&[Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Common,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Target creature gets -3/-3 until end of turn.".to_owned(),
                effect_tags: vec!["removal".to_owned()],
            }],
            rules_text: "Target creature gets -3/-3 until end of turn. Scry 1."
                .to_owned(),
            flavor_text: "Every armor plate hides one hairline seam."
                .to_owned(),
            art_prompt: "Blazing crimson-black lance piercing clean through a crystalline defense barrier."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Hunt),
            element: Some(ElementalType::Physical),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "032",
            id: "efx-032",
            name: "Scorched Horizon Charger",
            mana_cost: mana(3, &[Color::Red]),
            color_identity: id_of(&[Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Artifact, CardType::Creature],
            subtypes: &["Knight"],
            rarity: CardRarity::Uncommon,
            stats: Some((4, 3)),
            loyalty: None,
            keywords: &["Trample"],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever Scorched Horizon Charger deals combat damage to a player".to_owned(),
                summary: "Create a Treasure token.".to_owned(),
                effect_tags: vec!["treasure".to_owned()],
            }],
            rules_text: "Trample. Whenever Scorched Horizon Charger deals combat damage to a player, create a Treasure token."
                .to_owned(),
            flavor_text: "Its exhaust trails leave glass rivers across the crater rim."
                .to_owned(),
            art_prompt: "Heavy crimson-iron vanguard mech striding across fractured glowing obsidian plains."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "033",
            id: "efx-033",
            name: "Silver Shield of Glamoth",
            mana_cost: mana(1, &[Color::White]),
            color_identity: id_of(&[Color::White]),
            supertypes: &[],
            card_types: &[CardType::Enchantment],
            subtypes: &["Aura"],
            rarity: CardRarity::Common,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Static {
                    summary: "Enchanted creature gets +1/+2 and has vigilance.".to_owned(),
                    layer_hint: Some(7),
                },
                AbilitySpec::Etb {
                    summary: "Put a shield counter on enchanted creature.".to_owned(),
                    effect_tags: vec!["shield".to_owned(), "protection".to_owned()],
                },
            ],
            rules_text: "Enchant creature. Enchanted creature gets +1/+2 and has vigilance. When it enters, put a shield counter on enchanted creature."
                .to_owned(),
            flavor_text: "Forged light enough for dreamers, strong enough for orbital reentry."
                .to_owned(),
            art_prompt: "Translucent silver hexagonal ward hovering smoothly over a pilot's gauntlet."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Physical),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "034",
            id: "efx-034",
            name: "Superbreak Detonation",
            mana_cost: mana(2, &[Color::Red, Color::Black]),
            color_identity: id_of(&[Color::Black, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Sorcery,
                summary: "Destroy target creature or planeswalker; deal 2 damage to its controller.".to_owned(),
                effect_tags: vec!["removal".to_owned(), "superbreak".to_owned()],
            }],
            rules_text: "Destroy target creature or planeswalker. Superbreak Detonation deals 2 damage to that permanent's controller."
                .to_owned(),
            flavor_text: "Zero defense left means one loud answer."
                .to_owned(),
            art_prompt: "Focused column of white-gold and crimson blast light erupting inside a shattered shield dome."
                .to_owned(),
            vfx_cue: Some("vfx:efx:superbreak_detonation"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "035",
            id: "efx-035",
            name: "Ashborn Remembrance",
            mana_cost: mana(2, &[Color::White, Color::Black]),
            color_identity: id_of(&[Color::White, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Enchantment],
            subtypes: &[],
            rarity: CardRarity::Uncommon,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever a nontoken creature you control dies".to_owned(),
                summary: "Each opponent loses 1 life and you gain 1 life.".to_owned(),
                effect_tags: vec!["aristocrats".to_owned(), "drain".to_owned()],
            }],
            rules_text: "Whenever a nontoken creature you control dies, each opponent loses 1 life and you gain 1 life."
                .to_owned(),
            flavor_text: "Even ash remembers the shape of the wing that carried it."
                .to_owned(),
            art_prompt: "Luminous white feathers turning to warm embers above a stone memorial plinth."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Remembrance),
            element: Some(ElementalType::Ice),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        // ---- Grixis Stellaron Support (9 cards = 036..=044) ----
        CardSeed {
            num: "036",
            id: "efx-036",
            name: "Elio's Destiny Weaver",
            mana_cost: mana(1, &[Color::Blue, Color::Black]),
            color_identity: id_of(&[Color::Blue, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Warlock"],
            rarity: CardRarity::Uncommon,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &["Deathtouch"],
            abilities: vec![AbilitySpec::Etb {
                summary: "Surveil 2.".to_owned(),
                effect_tags: vec!["surveil".to_owned()],
            }],
            rules_text: "Deathtouch. When Elio's Destiny Weaver enters, surveil 2."
                .to_owned(),
            flavor_text: "Only the cat sees the whole branch. The rest of us trim the twigs."
                .to_owned(),
            art_prompt: "Cloaked oracle winding glowing indigo-and-silver timeline threads around a small black cat silhouette."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "037",
            id: "efx-037",
            name: "Silver Wolf, Reality Hacker",
            mana_cost: mana(0, &[Color::Blue, Color::Red]),
            color_identity: id_of(&[Color::Blue, Color::Red]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Artificer"],
            rarity: CardRarity::Mythic,
            stats: Some((2, 2)),
            loyalty: None,
            keywords: &["Haste"],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever Silver Wolf deals combat damage to a player".to_owned(),
                summary: "Exile the top card of that player's library; you may cast it until the end of your next turn.".to_owned(),
                effect_tags: vec!["theft".to_owned(), "impulse".to_owned()],
            }],
            rules_text: "Haste. Whenever Silver Wolf, Reality Hacker deals combat damage to a player, exile the top card of that player's library. You may cast it until the end of your next turn."
                .to_owned(),
            flavor_text: "Let's implant a weakness -- and maybe lower their frame rate while we're at it."
                .to_owned(),
            art_prompt: "Cyberpunk hacker blowing bubblegum while projecting neon violet geometric glitch windows over a starfield."
                .to_owned(),
            vfx_cue: Some("vfx:efx:silver_wolf_aether_glitch"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "038",
            id: "efx-038",
            name: "Blade, Mara-Struck Duelist",
            mana_cost: mana(1, &[Color::Black, Color::Red]),
            color_identity: id_of(&[Color::Black, Color::Red]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Warrior"],
            rarity: CardRarity::Mythic,
            stats: Some((3, 3)),
            loyalty: None,
            keywords: &["Lifelink"],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever you lose life on your turn".to_owned(),
                summary: "Put a +1/+1 counter on Blade and deal 1 damage to each opponent.".to_owned(),
                effect_tags: vec!["counters".to_owned(), "burn".to_owned()],
            }],
            rules_text: "Lifelink. Whenever you lose life during your turn, put a +1/+1 counter on Blade, Mara-Struck Duelist and he deals 1 damage to each opponent."
                .to_owned(),
            flavor_text: "A cracked sword still remembers how to find a throat."
                .to_owned(),
            art_prompt: "Grim swordsman framed by swirling red spider lilies holding a fractured black-jade blade."
                .to_owned(),
            vfx_cue: Some("vfx:efx:blade_hellscape_slash"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Wind),
            commander: CommanderLegality::Single,
            min_book: 2,
        }
        .build(),
        CardSeed {
            num: "039",
            id: "efx-039",
            name: "Spirit Whisper Directive",
            mana_cost: mana(1, &[Color::Blue, Color::Black]),
            color_identity: id_of(&[Color::Blue, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Uncommon,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Goad target creature and draw a card.".to_owned(),
                effect_tags: vec!["goad".to_owned(), "draw".to_owned()],
            }],
            rules_text: "Goad target creature an opponent controls. Draw a card."
                .to_owned(),
            flavor_text: "One soft word bends a sword faster than ten forged shields."
                .to_owned(),
            art_prompt: "Golden-violet musical ripples slipping past the visor of an armored sentinel."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "040",
            id: "efx-040",
            name: "String of Fate Unwound",
            mana_cost: mana(2, &[Color::Blue, Color::Red]),
            color_identity: id_of(&[Color::Blue, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Sorcery,
                summary: "Deal 3 damage to target creature; draw two cards, then discard a card.".to_owned(),
                effect_tags: vec!["removal".to_owned(), "draw".to_owned()],
            }],
            rules_text: "String of Fate Unwound deals 3 damage to any target. Draw two cards, then discard a card."
                .to_owned(),
            flavor_text: "Snap the right chord and the whole orchestra scrambles for a new measure."
                .to_owned(),
            art_prompt: "Glowing violin strings unraveling into crimson lightning sparks across a dark stage."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "041",
            id: "efx-041",
            name: "Lunar Net Intrusion",
            mana_cost: mana(1, &[Color::Blue]),
            color_identity: id_of(&[Color::Blue]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Common,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Counter target spell unless its controller pays {2}; surveil 1.".to_owned(),
                effect_tags: vec!["counterspell".to_owned(), "surveil".to_owned()],
            }],
            rules_text: "Counter target spell unless its controller pays {2}. Surveil 1."
                .to_owned(),
            flavor_text: "Firewall patched -- ten seconds after they already downloaded the vault."
                .to_owned(),
            art_prompt: "Geometric cyan hex-grid shattering beneath a sharp violet cursor arc."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Erudition),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "042",
            id: "efx-042",
            name: "Boom! Finale",
            mana_cost: mana(2, &[Color::Black, Color::Red]),
            color_identity: id_of(&[Color::Black, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Deal 3 damage to target creature or planeswalker and 2 damage to each opponent.".to_owned(),
                effect_tags: vec!["burn".to_owned(), "dot".to_owned()],
            }],
            rules_text: "Boom! Finale deals 3 damage to target creature or planeswalker and 2 damage to each opponent."
                .to_owned(),
            flavor_text: "Time to say bye-bye."
                .to_owned(),
            art_prompt: "Graceful silhouette snapping fingers as a towering violet lightning pillar detonates behind her."
                .to_owned(),
            vfx_cue: Some("vfx:efx:kafka_boom_finale"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "043",
            id: "efx-043",
            name: "Stellaron Whisperer",
            mana_cost: mana(2, &[Color::Black]),
            color_identity: id_of(&[Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Rogue"],
            rarity: CardRarity::Common,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever you cast an instant or sorcery spell".to_owned(),
                summary: "Each opponent loses 1 life.".to_owned(),
                effect_tags: vec!["drain".to_owned(), "spellslinger".to_owned()],
            }],
            rules_text: "Whenever you cast an instant or sorcery spell, each opponent loses 1 life."
                .to_owned(),
            flavor_text: "A rumor travels faster than the Astral Express and hits harder."
                .to_owned(),
            art_prompt: "Hooded courier passing a tiny glowing amber sphere into a darkened neon alley."
                .to_owned(),
            vfx_cue: None,
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "044",
            id: "efx-044",
            name: "Scripted Collapse",
            mana_cost: mana(3, &[Color::Blue, Color::Black]),
            color_identity: id_of(&[Color::Blue, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Sorcery,
                summary: "Each opponent sacrifices a creature or planeswalker; you draw a card, then surveil 2.".to_owned(),
                effect_tags: vec!["edict".to_owned(), "draw".to_owned(), "surveil".to_owned()],
            }],
            rules_text: "Each opponent sacrifices a creature or planeswalker. You draw a card, then surveil 2."
                .to_owned(),
            flavor_text: "Stage exit left. Curtain falls right on cue."
                .to_owned(),
            art_prompt: "Grand theater stage tilting inward toward a pulsing black-hole vortex as glowing script pages scatter."
                .to_owned(),
            vfx_cue: Some("vfx:efx:scripted_collapse_vortex"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
    ]
}
