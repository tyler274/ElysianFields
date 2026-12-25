//! Ten Commander, cEDH, and HSR planar archetype profiles and deterministic deck blueprints.

use ef_hsr_sets::{
    CardRole, PENACONY_DRAFT_DECK_SIZE, full_catalog, penacony_designated_commanders,
    penacony_full_set,
};
use ef_mtg_cards::evergreen_staples;
use ef_mtg_rules::{COMMANDER_DECK_SIZE, Color, ColorIdentity, PlayerId};
use serde::{Deserialize, Serialize};

/// Ten supported multiplayer Commander, cEDH, and HSR deck archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckArchetype {
    /// Fast black-blue-red-white Storm/Ad Nauseam cEDH combo shell.
    CedhTurboAdNaus,
    /// White-blue-green Rule of Law stax lock and combat finish.
    CedhRuleOfLawStax,
    /// Four-color adaptive midrange value and stack interaction.
    CedhMidrangeValue,
    /// Combat-centric aura/equipment commander damage clock.
    VoltronCommanderDamage,
    /// Token generation and sacrifice drain engine.
    AristocratsTokens,
    /// Spell-velocity mana ritual and storm finish.
    SpellslingerStorm,
    /// Self-mill and graveyard recursion threat package.
    GraveyardReanimator,
    /// Symmetrical card draw, table deals, and political redirection.
    GroupHugPolitics,
    /// Penacony allied-pair Commander draft archetype.
    HsrPenaconyAlliedDraft,
    /// Multi-phase HSR planar boss Saga archetype.
    HsrPlanarBossSaga,
}

/// Static tuning weights and identity metadata for a [`DeckArchetype`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchetypeProfile {
    /// Archetype identifier.
    pub archetype: DeckArchetype,
    /// Human-readable archetype label.
    pub display_name: String,
    /// Combat pressure preference in `[0.0, 1.0]`.
    pub aggression: f32,
    /// Instant-speed interaction retention preference in `[0.0, 1.0]`.
    pub interaction_hold: f32,
    /// Combo assembly and protection weight in `[0.0, 1.0]`.
    pub combo_focus: f32,
    /// Table negotiation and deal-making bias in `[0.0, 1.0]`.
    pub political_bias: f32,
    /// Target average mana value across non-land spells.
    pub mana_curve_target: f32,
    /// Commander color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Representative signature card names for the archetype.
    pub signature_cards: Vec<String>,
}

/// Deterministic deck blueprint assigned to a seated bot player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckBlueprint {
    /// Seat assigned to pilot this deck.
    pub seat_id: PlayerId,
    /// Archetype used to generate the blueprint.
    pub archetype: DeckArchetype,
    /// Lead commander card name.
    pub commander_name: String,
    /// Combined commander color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Expected total card count including the commander slot.
    pub target_deck_size: usize,
    /// Ordered deterministic deck list including the commander at index `0`.
    pub card_names: Vec<String>,
    /// Portable FNV-1a 64-bit hash covering archetype, seat, commander, and card list.
    pub blueprint_hash: u64,
}

const fn identity_from_colors(colors: &[Color]) -> ColorIdentity {
    let mut mask = ColorIdentity::EMPTY;
    let mut idx = 0;
    while idx < colors.len() {
        mask = mask.union(ColorIdentity::from_color(colors[idx]));
        idx += 1;
    }
    mask
}

/// Returns all 10 supported [`DeckArchetype`] variants in canonical order.
#[must_use]
pub const fn all_archetypes() -> [DeckArchetype; 10] {
    [
        DeckArchetype::CedhTurboAdNaus,
        DeckArchetype::CedhRuleOfLawStax,
        DeckArchetype::CedhMidrangeValue,
        DeckArchetype::VoltronCommanderDamage,
        DeckArchetype::AristocratsTokens,
        DeckArchetype::SpellslingerStorm,
        DeckArchetype::GraveyardReanimator,
        DeckArchetype::GroupHugPolitics,
        DeckArchetype::HsrPenaconyAlliedDraft,
        DeckArchetype::HsrPlanarBossSaga,
    ]
}

/// Returns the static [`ArchetypeProfile`] for `archetype`.
#[must_use]
#[expect(clippy::too_many_lines, reason = "static declarative archetype table")]
pub fn archetype_profile(archetype: DeckArchetype) -> ArchetypeProfile {
    match archetype {
        DeckArchetype::CedhTurboAdNaus => ArchetypeProfile {
            archetype,
            display_name: "cEDH Turbo Ad Nauseam".to_owned(),
            aggression: 0.25,
            interaction_hold: 0.85,
            combo_focus: 0.98,
            political_bias: 0.15,
            mana_curve_target: 1.6,
            color_identity: identity_from_colors(&[
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
            ]),
            signature_cards: vec![
                "Ad Nauseam".to_owned(),
                "Underworld Breach".to_owned(),
                "Thassa's Oracle".to_owned(),
                "Demonic Consultation".to_owned(),
                "Dark Ritual".to_owned(),
                "Sol Ring".to_owned(),
            ],
        },
        DeckArchetype::CedhRuleOfLawStax => ArchetypeProfile {
            archetype,
            display_name: "cEDH Rule of Law Stax".to_owned(),
            aggression: 0.55,
            interaction_hold: 0.90,
            combo_focus: 0.45,
            political_bias: 0.40,
            mana_curve_target: 2.3,
            color_identity: identity_from_colors(&[Color::White, Color::Blue, Color::Green]),
            signature_cards: vec![
                "Rule of Law".to_owned(),
                "Archon of Emeria".to_owned(),
                "Deafening Silence".to_owned(),
                "Collector Ouphe".to_owned(),
                "Swords to Plowshares".to_owned(),
                "Counterspell".to_owned(),
            ],
        },
        DeckArchetype::CedhMidrangeValue => ArchetypeProfile {
            archetype,
            display_name: "cEDH Midrange Value".to_owned(),
            aggression: 0.45,
            interaction_hold: 0.88,
            combo_focus: 0.78,
            political_bias: 0.55,
            mana_curve_target: 2.1,
            color_identity: identity_from_colors(&[
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Green,
            ]),
            signature_cards: vec![
                "Rhystic Study".to_owned(),
                "Mystic Remora".to_owned(),
                "Esper Sentinel".to_owned(),
                "Smothering Tithe".to_owned(),
                "Swords to Plowshares".to_owned(),
                "Counterspell".to_owned(),
            ],
        },
        DeckArchetype::VoltronCommanderDamage => ArchetypeProfile {
            archetype,
            display_name: "Voltron Commander Damage".to_owned(),
            aggression: 0.95,
            interaction_hold: 0.45,
            combo_focus: 0.20,
            political_bias: 0.20,
            mana_curve_target: 2.6,
            color_identity: identity_from_colors(&[Color::White, Color::Red]),
            signature_cards: vec![
                "Colossus Hammer".to_owned(),
                "Sigarda's Aid".to_owned(),
                "Swiftfoot Boots".to_owned(),
                "Sword of Feast and Famine".to_owned(),
                "Swords to Plowshares".to_owned(),
                "Lightning Bolt".to_owned(),
            ],
        },
        DeckArchetype::AristocratsTokens => ArchetypeProfile {
            archetype,
            display_name: "Aristocrats Tokens".to_owned(),
            aggression: 0.62,
            interaction_hold: 0.50,
            combo_focus: 0.65,
            political_bias: 0.35,
            mana_curve_target: 2.7,
            color_identity: identity_from_colors(&[Color::White, Color::Black]),
            signature_cards: vec![
                "Blood Artist".to_owned(),
                "Zulaport Cutthroat".to_owned(),
                "Ashnod's Altar".to_owned(),
                "Bitterblossom".to_owned(),
                "Swords to Plowshares".to_owned(),
                "Wrath of God".to_owned(),
            ],
        },
        DeckArchetype::SpellslingerStorm => ArchetypeProfile {
            archetype,
            display_name: "Spellslinger Storm".to_owned(),
            aggression: 0.35,
            interaction_hold: 0.72,
            combo_focus: 0.88,
            political_bias: 0.25,
            mana_curve_target: 2.2,
            color_identity: identity_from_colors(&[Color::Blue, Color::Red]),
            signature_cards: vec![
                "Birgi, God of Storytelling".to_owned(),
                "Storm-Kiln Artist".to_owned(),
                "Grapeshot".to_owned(),
                "Brain Freeze".to_owned(),
                "Counterspell".to_owned(),
                "Lightning Bolt".to_owned(),
            ],
        },
        DeckArchetype::GraveyardReanimator => ArchetypeProfile {
            archetype,
            display_name: "Graveyard Reanimator".to_owned(),
            aggression: 0.68,
            interaction_hold: 0.52,
            combo_focus: 0.74,
            political_bias: 0.30,
            mana_curve_target: 3.1,
            color_identity: identity_from_colors(&[Color::Blue, Color::Black, Color::Green]),
            signature_cards: vec![
                "Entomb".to_owned(),
                "Reanimate".to_owned(),
                "Animate Dead".to_owned(),
                "Living Death".to_owned(),
                "Cultivate".to_owned(),
                "Beast Within".to_owned(),
            ],
        },
        DeckArchetype::GroupHugPolitics => ArchetypeProfile {
            archetype,
            display_name: "Group Hug Politics".to_owned(),
            aggression: 0.20,
            interaction_hold: 0.55,
            combo_focus: 0.22,
            political_bias: 0.96,
            mana_curve_target: 3.0,
            color_identity: identity_from_colors(&[Color::White, Color::Blue, Color::Green]),
            signature_cards: vec![
                "Howling Mine".to_owned(),
                "Rites of Flourishing".to_owned(),
                "Tempt with Discovery".to_owned(),
                "Secret Rendezvous".to_owned(),
                "Cultivate".to_owned(),
                "Swords to Plowshares".to_owned(),
            ],
        },
        DeckArchetype::HsrPenaconyAlliedDraft => ArchetypeProfile {
            archetype,
            display_name: "HSR Penacony Allied Draft".to_owned(),
            aggression: 0.64,
            interaction_hold: 0.58,
            combo_focus: 0.48,
            political_bias: 0.62,
            mana_curve_target: 2.9,
            color_identity: identity_from_colors(&[Color::White, Color::Blue]),
            signature_cards: vec![
                "Sunday, Choir of Order".to_owned(),
                "Aventurine of Stratagems".to_owned(),
                "Firefly, the Stowaway".to_owned(),
                "Duke Ifrit Inferno".to_owned(),
                "Robin, Voice of Harmony".to_owned(),
            ],
        },
        DeckArchetype::HsrPlanarBossSaga => ArchetypeProfile {
            archetype,
            display_name: "HSR Planar Boss Saga".to_owned(),
            aggression: 0.78,
            interaction_hold: 0.48,
            combo_focus: 0.52,
            political_bias: 0.28,
            mana_curve_target: 3.5,
            color_identity: identity_from_colors(&[Color::Black, Color::Red]),
            signature_cards: vec![
                "Doomsday Beast, Engine of Ruin".to_owned(),
                "Cocolia, Mother of Deception".to_owned(),
                "Stelle, Trailblazer of Destruction".to_owned(),
                "Astral Express".to_owned(),
                "Engine of Creation".to_owned(),
            ],
        },
    }
}

/// Builds a deterministic [`DeckBlueprint`] for `(archetype, seat_id, seed)`.
#[must_use]
pub fn build_archetype_deck_blueprint(
    archetype: DeckArchetype,
    seat_id: PlayerId,
    seed: u64,
) -> DeckBlueprint {
    let profile = archetype_profile(archetype);
    let mut rng_state = mix_seed(seed, seat_id.0, archetype as u64);

    let (commander_name, color_identity, target_deck_size, mut pool) = match archetype {
        DeckArchetype::HsrPenaconyAlliedDraft => {
            let commanders = penacony_designated_commanders();
            let pick = next_usize(&mut rng_state, commanders.len());
            let commander = &commanders[pick];
            let mut candidates: Vec<String> = penacony_full_set()
                .into_iter()
                .filter(|record| {
                    record.spec.name != commander.name
                        && record
                            .spec
                            .color_identity
                            .is_subset_of(commander.color_identity)
                })
                .map(|record| record.spec.name)
                .collect();
            candidates.sort();
            (
                commander.name.clone(),
                commander.color_identity,
                PENACONY_DRAFT_DECK_SIZE,
                candidates,
            )
        }
        DeckArchetype::HsrPlanarBossSaga => {
            let catalog = full_catalog();
            let bosses: Vec<_> = catalog
                .iter()
                .filter(|spec| spec.role == CardRole::Boss && spec.boss_saga.is_some())
                .collect();
            let commander = bosses[next_usize(&mut rng_state, bosses.len())];
            let mut candidates: Vec<String> = catalog
                .iter()
                .filter(|spec| {
                    spec.name != commander.name
                        && spec.color_identity.is_subset_of(commander.color_identity)
                })
                .map(|spec| spec.name.clone())
                .collect();
            candidates.extend(profile.signature_cards.iter().cloned());
            candidates.sort();
            candidates.dedup();
            (
                commander.name.clone(),
                commander.color_identity,
                COMMANDER_DECK_SIZE,
                candidates,
            )
        }
        _ => {
            let commander = default_commander_name(archetype).to_owned();
            let mut candidates = profile.signature_cards.clone();
            let staples = evergreen_staples();
            for card in staples.by_color_identity(profile.color_identity) {
                if !card.type_line.is_basic_land() && card.name != commander {
                    candidates.push(card.name.clone());
                }
            }
            candidates.extend(archetype_support_cards(archetype));
            candidates.retain(|name| name != &commander);
            candidates.sort();
            candidates.dedup();
            (
                commander,
                profile.color_identity,
                COMMANDER_DECK_SIZE,
                candidates,
            )
        }
    };

    deterministic_shuffle(&mut pool, &mut rng_state);

    let mut card_names = Vec::with_capacity(target_deck_size);
    card_names.push(commander_name.clone());

    for name in pool {
        if card_names.len() >= target_deck_size {
            break;
        }
        if name != commander_name && !card_names.contains(&name) {
            card_names.push(name);
        }
    }

    let basics = legal_basic_lands(color_identity);
    let mut basic_cursor = next_usize(&mut rng_state, basics.len());
    while card_names.len() < target_deck_size {
        card_names.push(basics[basic_cursor % basics.len()].to_owned());
        basic_cursor = basic_cursor.wrapping_add(1);
    }

    let blueprint_hash = hash_blueprint(
        seat_id,
        archetype,
        &commander_name,
        color_identity,
        target_deck_size,
        &card_names,
    );

    DeckBlueprint {
        seat_id,
        archetype,
        commander_name,
        color_identity,
        target_deck_size,
        card_names,
        blueprint_hash,
    }
}

const fn default_commander_name(archetype: DeckArchetype) -> &'static str {
    match archetype {
        DeckArchetype::CedhTurboAdNaus => "Kraum, Ludevic's Opus // Tymna the Weaver",
        DeckArchetype::CedhRuleOfLawStax => "Derevi, Empyrial Tactician",
        DeckArchetype::CedhMidrangeValue => "Thrasios, Triton Hero // Tymna the Weaver",
        DeckArchetype::VoltronCommanderDamage => "Light-Paws, Emperor's Voice",
        DeckArchetype::AristocratsTokens => "Teysa Karlov",
        DeckArchetype::SpellslingerStorm => "Veyran, Voice of Duality",
        DeckArchetype::GraveyardReanimator => "Muldrotha, the Gravetide",
        DeckArchetype::GroupHugPolitics => "Phelddagrif",
        DeckArchetype::HsrPenaconyAlliedDraft => "Sunday, Choir of Order",
        DeckArchetype::HsrPlanarBossSaga => "Doomsday Beast, Engine of Ruin",
    }
}

fn archetype_support_cards(archetype: DeckArchetype) -> Vec<String> {
    let prefix = match archetype {
        DeckArchetype::CedhTurboAdNaus => "Fast Mana Ritual",
        DeckArchetype::CedhRuleOfLawStax => "Prison Lock Piece",
        DeckArchetype::CedhMidrangeValue => "Midrange Engine",
        DeckArchetype::VoltronCommanderDamage => "Aura Equipment Slot",
        DeckArchetype::AristocratsTokens => "Token Sacrifice Engine",
        DeckArchetype::SpellslingerStorm => "Cantrip Ritual Slot",
        DeckArchetype::GraveyardReanimator => "Mill Recursion Slot",
        DeckArchetype::GroupHugPolitics => "Symmetrical Political Gift",
        DeckArchetype::HsrPenaconyAlliedDraft => "Penacony Allied Slot",
        DeckArchetype::HsrPlanarBossSaga => "Planar Saga Slot",
    };

    (1..=60).map(|idx| format!("{prefix} #{idx:02}")).collect()
}

fn legal_basic_lands(identity: ColorIdentity) -> Vec<&'static str> {
    let mut basics = Vec::new();
    for color in identity.colors() {
        let land = match color {
            Color::White => "Plains",
            Color::Blue => "Island",
            Color::Black => "Swamp",
            Color::Red => "Mountain",
            Color::Green => "Forest",
        };
        basics.push(land);
    }
    if basics.is_empty() {
        basics.push("Wastes");
    }
    basics
}

const fn mix_seed(seed: u64, seat: u32, tag: u64) -> u64 {
    let mut x = seed
        .wrapping_add(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((seat as u64).rotate_left(17))
        .wrapping_add(tag.rotate_left(31));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

const fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_usize(state: &mut u64, upper: usize) -> usize {
    if upper <= 1 {
        return 0;
    }
    let raw = next_u64(state);
    usize::try_from(raw % (upper as u64)).unwrap_or(0)
}

fn deterministic_shuffle<T>(items: &mut [T], state: &mut u64) {
    if items.len() < 2 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = next_usize(state, i + 1);
        items.swap(i, j);
    }
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn hash_blueprint(
    seat_id: PlayerId,
    archetype: DeckArchetype,
    commander_name: &str,
    color_identity: ColorIdentity,
    target_deck_size: usize,
    card_names: &[String],
) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a_update(&mut hash, &seat_id.0.to_le_bytes());
    fnv1a_update(&mut hash, &(archetype as u8).to_le_bytes());
    fnv1a_update(&mut hash, commander_name.as_bytes());
    fnv1a_update(&mut hash, &[0xFF, color_identity.bits()]);
    fnv1a_update(&mut hash, &(target_deck_size as u64).to_le_bytes());
    for card in card_names {
        fnv1a_update(&mut hash, card.as_bytes());
        fnv1a_update(&mut hash, &[0x00]);
    }
    hash
}
