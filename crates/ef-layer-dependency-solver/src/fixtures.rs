//! Canonical Magic judge stress fixtures exercising CR 613.1-613.11 and CR 613.8.

use std::collections::BTreeSet;

use crate::types::{
    BoardCondition, BoardState, Color, ColorSet, ContinuousEffect, CounterKind, EffectOperation,
    GameObject, Layer, ObjectFilter, ObjectId, PlayerState, TextReplacement, Timestamp, Zone,
};

/// Well-known object IDs used across the canonical judge fixtures.
pub mod ids {
    use super::ObjectId;

    /// Humility permanent ID.
    pub const HUMILITY: ObjectId = 101;
    /// Opalescence permanent ID.
    pub const OPALESCENCE: ObjectId = 102;
    /// Auxiliary non-Aura enchantment (MV 3) used in Humility + Opalescence.
    pub const ENCHANTMENT_3MV: ObjectId = 103;
    /// Vanilla Grizzly Bears (2/2 creature).
    pub const GRIZZLY_BEARS: ObjectId = 104;

    /// Blood Moon permanent ID.
    pub const BLOOD_MOON: ObjectId = 201;
    /// Urborg, Tomb of Yawgmoth permanent ID.
    pub const URBORG: ObjectId = 202;
    /// Nonbasic land (e.g., Hallowed Fountain).
    pub const NONBASIC_LAND: ObjectId = 203;
    /// Basic land (e.g., Plains).
    pub const BASIC_LAND: ObjectId = 204;

    /// Dress Down permanent ID.
    pub const DRESS_DOWN: ObjectId = 301;
    /// Magus of the Moon permanent ID.
    pub const MAGUS_OF_THE_MOON: ObjectId = 302;

    /// Mycosynth Lattice permanent ID.
    pub const MYCOSYNTH_LATTICE: ObjectId = 401;
    /// March of the Machines permanent ID.
    pub const MARCH_OF_THE_MACHINES: ObjectId = 402;
    /// Regular artifact (MV 2, e.g., Signet).
    pub const ARTIFACT_2MV: ObjectId = 403;

    /// Painter's Servant permanent ID.
    pub const PAINTERS_SERVANT: ObjectId = 501;
    /// Card A in library/graveyard for Grindstone check (colorless artifact).
    pub const GRINDSTONE_CARD_A: ObjectId = 502;
    /// Card B in library/graveyard for Grindstone check (basic land).
    pub const GRINDSTONE_CARD_B: ObjectId = 503;
    /// Creature affected by color-hosing.
    pub const COLOR_HOSED_CREATURE: ObjectId = 504;

    /// Dryad of the Ilysian Grove permanent ID.
    pub const DRYAD: ObjectId = 601;

    /// Yixlid Jailer permanent ID.
    pub const YIXLID_JAILER: ObjectId = 701;
    /// Creature card inside graveyard (e.g., Wonder).
    pub const GRAVEYARD_WONDER: ObjectId = 702;
    /// Ability-granting Aura attached to Grizzly Bears.
    pub const FLIGHT_AURA: ObjectId = 703;

    /// Cycle node 1.
    pub const CYCLE_OBJ_1: ObjectId = 801;
    /// Cycle node 2.
    pub const CYCLE_OBJ_2: ObjectId = 802;
    /// Cycle node 3.
    pub const CYCLE_OBJ_3: ObjectId = 803;
    /// Auxiliary object targeted by dependent outer effect.
    pub const CYCLE_OUTER_OBJ: ObjectId = 804;
}

/// Complete fixture input bundle ready for [`crate::solve_layers`].
#[derive(Debug, Clone)]
pub struct JudgeFixture {
    /// Fixture identifier.
    pub name: &'static str,
    /// Initial board state.
    pub board: BoardState,
    /// Continuous effects active on the board.
    pub effects: Vec<ContinuousEffect>,
}

fn default_two_player_board() -> BoardState {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    board.insert_player(PlayerState::new(2));
    board
}

fn land(id: ObjectId, name: &str, basic: bool, subtype: &str, ability: &str) -> GameObject {
    let mut obj = GameObject::permanent(id, name, 1, 0);
    if basic {
        let _ = obj.supertypes.insert("Basic".to_owned());
    }
    let _ = obj.card_types.insert("Land".to_owned());
    let _ = obj.subtypes.insert(subtype.to_owned());
    let _ = obj.abilities.insert(ability.to_owned());
    obj
}

fn creature(
    id: ObjectId,
    name: &str,
    mv: i32,
    power: i32,
    toughness: i32,
    abilities: &[&str],
) -> GameObject {
    let mut obj = GameObject::permanent(id, name, 1, mv);
    let _ = obj.card_types.insert("Creature".to_owned());
    obj.power = power;
    obj.toughness = toughness;
    for abil in abilities {
        let _ = obj.abilities.insert((*abil).to_owned());
    }
    obj
}

fn enchantment(id: ObjectId, name: &str, mv: i32, static_tag: &str) -> GameObject {
    let mut obj = GameObject::permanent(id, name, 1, mv);
    let _ = obj.card_types.insert("Enchantment".to_owned());
    if !static_tag.is_empty() {
        let _ = obj.abilities.insert(static_tag.to_owned());
    }
    obj
}

/// Fixture 1: **Humility + Opalescence** (parameterized by timestamps).
///
/// - Humility earlier (`10 < 20`): Humility is `4/4`, Enchantment3MV is `3/3`, Bears is `1/1`.
/// - Opalescence earlier (`20 > 10`): Humility is `1/1`, Enchantment3MV is `1/1`, Bears is `1/1`.
/// - In both orders, Humility's CR 613.6 Layer 7b part STILL applies after losing its ability in Layer 6!
#[must_use]
pub fn humility_and_opalescence(humility_ts: Timestamp, opalescence_ts: Timestamp) -> JudgeFixture {
    let mut board = default_two_player_board();
    board.insert_object(enchantment(ids::HUMILITY, "Humility", 4, "static:humility"));
    board.insert_object(enchantment(
        ids::OPALESCENCE,
        "Opalescence",
        4,
        "static:opalescence",
    ));
    board.insert_object(enchantment(
        ids::ENCHANTMENT_3MV,
        "Phyrexian Arena",
        3,
        "triggered:draw",
    ));
    board.insert_object(creature(
        ids::GRIZZLY_BEARS,
        "Grizzly Bears",
        2,
        2,
        2,
        &["vigilance"],
    ));

    let other_non_aura_enchantments = ObjectFilter::And(vec![
        ObjectFilter::InZone(Zone::Battlefield),
        ObjectFilter::HasCardType("Enchantment".to_owned()),
        ObjectFilter::NotSubtype("Aura".to_owned()),
        ObjectFilter::ExcludeId(ids::OPALESCENCE),
    ]);

    let effects = vec![
        // Opalescence (group 1020): Layer 4 animate + Layer 7b P/T = MV.
        ContinuousEffect::new(
            1021,
            "Opalescence L4: other non-Aura enchantments are creatures",
            ids::OPALESCENCE,
            Layer::Layer4,
            opalescence_ts,
            other_non_aura_enchantments.clone(),
            EffectOperation::AddCardType("Creature".to_owned()),
        )
        .with_group(1020)
        .requiring_ability("static:opalescence"),
        ContinuousEffect::new(
            1022,
            "Opalescence L7b: base P/T equals mana value",
            ids::OPALESCENCE,
            Layer::Layer7b,
            opalescence_ts,
            other_non_aura_enchantments,
            EffectOperation::SetBasePtToManaValue,
        )
        .with_group(1020)
        .requiring_ability("static:opalescence"),
        // Humility (group 1010): Layer 6 lose all abilities + Layer 7b base P/T 1/1.
        ContinuousEffect::new(
            1011,
            "Humility L6: all creatures lose all abilities",
            ids::HUMILITY,
            Layer::Layer6,
            humility_ts,
            ObjectFilter::creatures(),
            EffectOperation::RemoveAllAbilities,
        )
        .with_group(1010)
        .requiring_ability("static:humility"),
        ContinuousEffect::new(
            1012,
            "Humility L7b: all creatures have base P/T 1/1",
            ids::HUMILITY,
            Layer::Layer7b,
            humility_ts,
            ObjectFilter::creatures(),
            EffectOperation::SetBasePt {
                power: 1,
                toughness: 1,
            },
        )
        .with_group(1010)
        .requiring_ability("static:humility"),
    ];

    JudgeFixture {
        name: if humility_ts < opalescence_ts {
            "humility_then_opalescence"
        } else {
            "opalescence_then_humility"
        },
        board,
        effects,
    }
}

/// Fixture 2: **Blood Moon + Urborg, Tomb of Yawgmoth** (CR 613.8 dependency).
///
/// Regardless of timestamp order, Urborg depends on Blood Moon in Layer 4 because
/// Blood Moon turns Urborg (a nonbasic land) into a Mountain with no abilities.
#[must_use]
pub fn blood_moon_and_urborg(blood_moon_ts: Timestamp, urborg_ts: Timestamp) -> JudgeFixture {
    let mut board = default_two_player_board();
    board.insert_object(enchantment(
        ids::BLOOD_MOON,
        "Blood Moon",
        3,
        "static:blood_moon",
    ));
    let mut urborg = land(
        ids::URBORG,
        "Urborg, Tomb of Yawgmoth",
        false,
        "None",
        "static:urborg",
    );
    let _ = urborg.supertypes.insert("Legendary".to_owned());
    urborg.subtypes.clear();
    board.insert_object(urborg);
    board.insert_object(land(
        ids::NONBASIC_LAND,
        "Hallowed Fountain",
        false,
        "Island",
        "tap_add_u",
    ));
    board.insert_object(land(ids::BASIC_LAND, "Plains", true, "Plains", "tap_add_w"));

    let effects = vec![
        ContinuousEffect::new(
            2011,
            "Blood Moon L4: nonbasic lands are Mountains",
            ids::BLOOD_MOON,
            Layer::Layer4,
            blood_moon_ts,
            ObjectFilter::nonbasic_lands(),
            EffectOperation::SetLandSubtypesAndStripAbilities {
                subtypes: BTreeSet::from(["Mountain".to_owned()]),
                granted_ability: Some("tap_add_r".to_owned()),
            },
        )
        .requiring_ability("static:blood_moon"),
        ContinuousEffect::new(
            2021,
            "Urborg L4: each land is a Swamp in addition",
            ids::URBORG,
            Layer::Layer4,
            urborg_ts,
            ObjectFilter::lands(),
            EffectOperation::AddSubtype("Swamp".to_owned()),
        )
        .requiring_ability("static:urborg"),
    ];

    JudgeFixture {
        name: if blood_moon_ts < urborg_ts {
            "blood_moon_then_urborg"
        } else {
            "urborg_then_blood_moon"
        },
        board,
        effects,
    }
}

/// Fixture 3: **Dress Down + Magus of the Moon** (cross-layer persistence).
///
/// Magus applies in Layer 4 before Dress Down removes creature abilities in Layer 6.
/// Nonbasic lands remain Mountains; Magus loses all abilities.
#[must_use]
pub fn dress_down_and_magus_of_the_moon() -> JudgeFixture {
    let mut board = default_two_player_board();
    board.insert_object(enchantment(
        ids::DRESS_DOWN,
        "Dress Down",
        2,
        "static:dress_down",
    ));
    board.insert_object(creature(
        ids::MAGUS_OF_THE_MOON,
        "Magus of the Moon",
        3,
        2,
        2,
        &["static:magus_moon"],
    ));
    board.insert_object(land(
        ids::NONBASIC_LAND,
        "Tropical Island",
        false,
        "Forest",
        "tap_add_g",
    ));
    board.insert_object(land(ids::BASIC_LAND, "Island", true, "Island", "tap_add_u"));

    let effects = vec![
        ContinuousEffect::new(
            3021,
            "Magus of the Moon L4: nonbasic lands are Mountains",
            ids::MAGUS_OF_THE_MOON,
            Layer::Layer4,
            10,
            ObjectFilter::nonbasic_lands(),
            EffectOperation::SetLandSubtypesAndStripAbilities {
                subtypes: BTreeSet::from(["Mountain".to_owned()]),
                granted_ability: Some("tap_add_r".to_owned()),
            },
        )
        .requiring_ability("static:magus_moon"),
        ContinuousEffect::new(
            3011,
            "Dress Down L6: creatures lose all abilities",
            ids::DRESS_DOWN,
            Layer::Layer6,
            20,
            ObjectFilter::creatures(),
            EffectOperation::RemoveAllAbilities,
        )
        .requiring_ability("static:dress_down"),
    ];

    JudgeFixture {
        name: "dress_down_and_magus_of_the_moon",
        board,
        effects,
    }
}

/// Fixture 4: **Mycosynth Lattice + March of the Machines** (Layer 4 dependency + 0/0 lands).
///
/// Regardless of timestamp order, March depends on Lattice in Layer 4 because Lattice
/// makes non-artifact permanents (lands, enchantments) into artifacts.
/// Lands become 0/0 artifact creatures (reported in `zero_toughness_creatures`).
#[must_use]
pub fn mycosynth_lattice_and_march_of_the_machines(
    lattice_ts: Timestamp,
    march_ts: Timestamp,
) -> JudgeFixture {
    let mut board = default_two_player_board();
    let mut lattice = GameObject::permanent(ids::MYCOSYNTH_LATTICE, "Mycosynth Lattice", 1, 6);
    let _ = lattice.card_types.insert("Artifact".to_owned());
    let _ = lattice.abilities.insert("static:lattice".to_owned());
    board.insert_object(lattice);

    board.insert_object(enchantment(
        ids::MARCH_OF_THE_MACHINES,
        "March of the Machines",
        4,
        "static:march",
    ));
    board.insert_object(land(ids::BASIC_LAND, "Plains", true, "Plains", "tap_add_w"));

    let mut signet = GameObject::permanent(ids::ARTIFACT_2MV, "Azorius Signet", 1, 2);
    let _ = signet.card_types.insert("Artifact".to_owned());
    board.insert_object(signet);

    let effects = vec![
        ContinuousEffect::new(
            4011,
            "Mycosynth Lattice L4: all permanents are artifacts",
            ids::MYCOSYNTH_LATTICE,
            Layer::Layer4,
            lattice_ts,
            ObjectFilter::battlefield(),
            EffectOperation::AddCardType("Artifact".to_owned()),
        )
        .with_group(4010)
        .requiring_ability("static:lattice"),
        ContinuousEffect::new(
            4012,
            "Mycosynth Lattice L5: all permanents are colorless",
            ids::MYCOSYNTH_LATTICE,
            Layer::Layer5,
            lattice_ts,
            ObjectFilter::All,
            EffectOperation::SetColors(ColorSet::colorless()),
        )
        .with_group(4010)
        .requiring_ability("static:lattice"),
        ContinuousEffect::new(
            4013,
            "Mycosynth Lattice CR 613.11: spend mana as though any color",
            ids::MYCOSYNTH_LATTICE,
            Layer::Layer11Rule,
            lattice_ts,
            ObjectFilter::All,
            EffectOperation::AddGameRule {
                rule_name: "mana_spend_as_any_color".to_owned(),
                cost_modifier: None,
                parameter: Some(("mana_any_color".to_owned(), "true".to_owned())),
                max_hand_size_override: None,
            },
        )
        .with_group(4010)
        .requiring_ability("static:lattice"),
        ContinuousEffect::new(
            4021,
            "March of the Machines L4: noncreature artifacts become creatures",
            ids::MARCH_OF_THE_MACHINES,
            Layer::Layer4,
            march_ts,
            ObjectFilter::noncreature_artifacts(),
            EffectOperation::AddCardType("Creature".to_owned()),
        )
        .with_group(4020)
        .requiring_ability("static:march"),
        ContinuousEffect::new(
            4022,
            "March of the Machines L7b: base P/T equals mana value",
            ids::MARCH_OF_THE_MACHINES,
            Layer::Layer7b,
            march_ts,
            ObjectFilter::noncreature_artifacts(),
            EffectOperation::SetBasePtToManaValue,
        )
        .with_group(4020)
        .requiring_ability("static:march"),
    ];

    JudgeFixture {
        name: if lattice_ts < march_ts {
            "lattice_then_march"
        } else {
            "march_then_lattice"
        },
        board,
        effects,
    }
}

/// Fixture 5: **Painter's Servant + Grindstone / Color-Hosing** (with Layer 3 text change option).
///
/// When `sleight_to_red` is `true`, a Layer 3 text-change swaps Painter's Servant's
/// color word from `"blue"` to `"red"`, demonstrating Layer 3 feeding Layer 5,
/// Layer 6 color-hosing, Layer 7c color-hosing, and Grindstone's shared-color check.
#[must_use]
pub fn painters_servant_and_grindstone(sleight_to_red: bool) -> JudgeFixture {
    let mut board = default_two_player_board();

    let mut painter = creature(
        ids::PAINTERS_SERVANT,
        "Painter's Servant",
        2,
        1,
        3,
        &["static:painter"],
    );
    let _ = painter.card_types.insert("Artifact".to_owned());
    painter
        .text_words
        .insert("chosen_color".to_owned(), "blue".to_owned());
    board.insert_object(painter);

    let mut card_a = GameObject::permanent(ids::GRINDSTONE_CARD_A, "Sol Ring", 1, 1);
    card_a.zone = Zone::Library;
    let _ = card_a.card_types.insert("Artifact".to_owned());
    board.insert_object(card_a);

    let mut card_b = land(ids::GRINDSTONE_CARD_B, "Wastes", true, "None", "tap_add_c");
    card_b.zone = Zone::Library;
    card_b.subtypes.clear();
    board.insert_object(card_b);

    let hosed = creature(
        ids::COLOR_HOSED_CREATURE,
        "Wind Drake",
        3,
        2,
        2,
        &["flying"],
    );
    board.insert_object(hosed);

    let mut effects = Vec::new();
    if sleight_to_red {
        effects.push(ContinuousEffect::new(
            5001,
            "Sleight of Mind L3: change chosen_color from blue to red",
            ids::PAINTERS_SERVANT,
            Layer::Layer3,
            5,
            ObjectFilter::ExactId(ids::PAINTERS_SERVANT),
            EffectOperation::ReplaceText(TextReplacement {
                key: "chosen_color".to_owned(),
                from: Some("blue".to_owned()),
                to: "red".to_owned(),
            }),
        ));
    }

    effects.extend([
        ContinuousEffect::new(
            5011,
            "Painter's Servant L5: all objects gain chosen color",
            ids::PAINTERS_SERVANT,
            Layer::Layer5,
            10,
            ObjectFilter::All,
            EffectOperation::AddColorFromSourceText {
                source_object_id: ids::PAINTERS_SERVANT,
                text_key: "chosen_color".to_owned(),
                fallback: Color::Blue,
            },
        )
        .requiring_ability("static:painter"),
        // Color-hosing in Layer 6: blue creatures lose flying.
        ContinuousEffect::new(
            5021,
            "Blue hoser L6: blue creatures lose flying",
            ids::COLOR_HOSED_CREATURE,
            Layer::Layer6,
            20,
            ObjectFilter::And(vec![
                ObjectFilter::InZone(Zone::Battlefield),
                ObjectFilter::HasCardType("Creature".to_owned()),
                ObjectFilter::HasColor(Color::Blue),
            ]),
            EffectOperation::RemoveAbility("flying".to_owned()),
        ),
        // Color-hosing in Layer 7c: red creatures get +1/+0.
        ContinuousEffect::new(
            5031,
            "Red anthem L7c: red creatures get +1/+0",
            ids::COLOR_HOSED_CREATURE,
            Layer::Layer7c,
            20,
            ObjectFilter::And(vec![
                ObjectFilter::InZone(Zone::Battlefield),
                ObjectFilter::HasCardType("Creature".to_owned()),
                ObjectFilter::HasColor(Color::Red),
            ]),
            EffectOperation::ModifyPt {
                power_delta: 1,
                toughness_delta: 0,
            },
        ),
    ]);

    JudgeFixture {
        name: if sleight_to_red {
            "painters_servant_grindstone_sleight_red"
        } else {
            "painters_servant_grindstone_blue"
        },
        board,
        effects,
    }
}

/// Fixture 6: **Dryad of the Ilysian Grove + Blood Moon** (NO dependency -> timestamp order!).
///
/// - Dryad earlier (`10 < 20`): nonbasic lands are only **Mountain**.
/// - Blood Moon earlier (`20 > 10`): nonbasic lands have **all 5 basic land types**.
#[must_use]
pub fn dryad_and_blood_moon(dryad_ts: Timestamp, blood_moon_ts: Timestamp) -> JudgeFixture {
    let mut board = default_two_player_board();
    let mut dryad = creature(
        ids::DRYAD,
        "Dryad of the Ilysian Grove",
        3,
        2,
        4,
        &["static:dryad"],
    );
    let _ = dryad.card_types.insert("Enchantment".to_owned());
    board.insert_object(dryad);

    board.insert_object(enchantment(
        ids::BLOOD_MOON,
        "Blood Moon",
        3,
        "static:blood_moon",
    ));
    board.insert_object(land(
        ids::NONBASIC_LAND,
        "Breeding Pool",
        false,
        "Forest",
        "tap_add_g",
    ));

    let effects = vec![
        ContinuousEffect::new(
            6011,
            "Dryad L4: lands you control are every basic land type in addition",
            ids::DRYAD,
            Layer::Layer4,
            dryad_ts,
            ObjectFilter::And(vec![ObjectFilter::lands(), ObjectFilter::ControlledBy(1)]),
            EffectOperation::AddAllBasicLandTypes,
        )
        .requiring_ability("static:dryad"),
        ContinuousEffect::new(
            6021,
            "Blood Moon L4: nonbasic lands are Mountains",
            ids::BLOOD_MOON,
            Layer::Layer4,
            blood_moon_ts,
            ObjectFilter::nonbasic_lands(),
            EffectOperation::SetLandSubtypesAndStripAbilities {
                subtypes: BTreeSet::from(["Mountain".to_owned()]),
                granted_ability: Some("tap_add_r".to_owned()),
            },
        )
        .requiring_ability("static:blood_moon"),
    ];

    JudgeFixture {
        name: if dryad_ts < blood_moon_ts {
            "dryad_then_blood_moon"
        } else {
            "blood_moon_then_dryad"
        },
        board,
        effects,
    }
}

/// Fixture 7: **Yixlid Jailer + Humility + Ability-Granting Aura** (Layer 6 dependency + timestamp).
///
/// - **Real Magic Judge Ruling**: Yixlid Jailer is a creature on the battlefield, so in
///   Layer 6 Yixlid Jailer's effect *depends on* Humility (`ChangesExistence`). Humility
///   always strips Yixlid Jailer first, so graveyard Wonder **keeps** its abilities!
/// - Battlefield Bears with Flight Aura:
///   - Aura earlier (`aura_ts < humility_ts`): Bears loses `flying`.
///   - Humility earlier (`humility_ts < aura_ts`): Bears gains `flying` after Humility strips.
#[must_use]
pub fn yixlid_jailer_and_humility_auras(
    humility_ts: Timestamp,
    aura_ts: Timestamp,
) -> JudgeFixture {
    let mut board = default_two_player_board();
    board.insert_object(creature(
        ids::YIXLID_JAILER,
        "Yixlid Jailer",
        2,
        2,
        1,
        &["static:yixlid"],
    ));

    let mut wonder = creature(
        ids::GRAVEYARD_WONDER,
        "Wonder",
        4,
        2,
        2,
        &["flying", "incarnation:grant_flying"],
    );
    wonder.zone = Zone::Graveyard;
    board.insert_object(wonder);

    board.insert_object(enchantment(ids::HUMILITY, "Humility", 4, "static:humility"));
    let mut bears = creature(ids::GRIZZLY_BEARS, "Grizzly Bears", 2, 2, 2, &["trample"]);
    let _ = bears
        .counters
        .insert(CounterKind::Keyword("menace".to_owned()), 1);
    board.insert_object(bears);

    let mut aura = enchantment(ids::FLIGHT_AURA, "Flight", 1, "static:flight");
    let _ = aura.subtypes.insert("Aura".to_owned());
    board.insert_object(aura);

    let effects = vec![
        ContinuousEffect::new(
            7011,
            "Yixlid Jailer L6: cards in graveyards lose all abilities",
            ids::YIXLID_JAILER,
            Layer::Layer6,
            5,
            ObjectFilter::InZone(Zone::Graveyard),
            EffectOperation::RemoveAllAbilities,
        )
        .requiring_ability("static:yixlid"),
        ContinuousEffect::new(
            7021,
            "Humility L6: all creatures lose all abilities",
            ids::HUMILITY,
            Layer::Layer6,
            humility_ts,
            ObjectFilter::creatures(),
            EffectOperation::RemoveAllAbilities,
        )
        .with_group(7020)
        .requiring_ability("static:humility"),
        ContinuousEffect::new(
            7022,
            "Humility L7b: all creatures have base P/T 1/1",
            ids::HUMILITY,
            Layer::Layer7b,
            humility_ts,
            ObjectFilter::creatures(),
            EffectOperation::SetBasePt {
                power: 1,
                toughness: 1,
            },
        )
        .with_group(7020)
        .requiring_ability("static:humility"),
        ContinuousEffect::new(
            7031,
            "Flight Aura L6: enchanted creature has flying",
            ids::FLIGHT_AURA,
            Layer::Layer6,
            aura_ts,
            ObjectFilter::ExactId(ids::GRIZZLY_BEARS),
            EffectOperation::GrantAbility("flying".to_owned()),
        )
        .requiring_ability("static:flight"),
    ];

    JudgeFixture {
        name: if aura_ts < humility_ts {
            "yixlid_aura_then_humility"
        } else {
            "yixlid_humility_then_aura"
        },
        board,
        effects,
    }
}

/// Fixture 8: **3-Way Layer 4 Dependency Cycle** (`A -> B -> C -> A` broken by timestamp).
///
/// Plus an outer effect `D` with an earlier timestamp (`ts=1`) that depends on `A` - verifying
/// that Tarjan sink-SCC selection breaks `{A, B, C}` first instead of wrongfully firing `D`!
#[must_use]
pub fn three_way_layer4_cycle(ts_a: Timestamp, ts_b: Timestamp, ts_c: Timestamp) -> JudgeFixture {
    let mut board = default_two_player_board();
    for (id, name, subtype) in [
        (ids::CYCLE_OBJ_1, "Relic Alpha", "Alpha"),
        (ids::CYCLE_OBJ_2, "Relic Beta", "Beta"),
        (ids::CYCLE_OBJ_3, "Relic Gamma", "Gamma"),
        (ids::CYCLE_OUTER_OBJ, "Relic Delta", "Delta"),
    ] {
        let mut obj = creature(id, name, 2, 2, 2, &[]);
        let _ = obj.subtypes.insert(subtype.to_owned());
        board.insert_object(obj);
    }

    let effects = vec![
        // A depends on B (checks obj2 is Beta, removes Alpha from obj1).
        ContinuousEffect::new(
            8011,
            "Cycle A: if obj2 is Beta, obj1 loses Alpha",
            ids::CYCLE_OBJ_1,
            Layer::Layer4,
            ts_a,
            ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
            EffectOperation::Conditional {
                condition: BoardCondition::ObjectMatches {
                    object_id: ids::CYCLE_OBJ_2,
                    filter: ObjectFilter::HasSubtype("Beta".to_owned()),
                },
                inner: Box::new(EffectOperation::RemoveSubtype("Alpha".to_owned())),
            },
        ),
        // B depends on C (checks obj3 is Gamma, removes Beta from obj2).
        ContinuousEffect::new(
            8021,
            "Cycle B: if obj3 is Gamma, obj2 loses Beta",
            ids::CYCLE_OBJ_2,
            Layer::Layer4,
            ts_b,
            ObjectFilter::ExactId(ids::CYCLE_OBJ_2),
            EffectOperation::Conditional {
                condition: BoardCondition::ObjectMatches {
                    object_id: ids::CYCLE_OBJ_3,
                    filter: ObjectFilter::HasSubtype("Gamma".to_owned()),
                },
                inner: Box::new(EffectOperation::RemoveSubtype("Beta".to_owned())),
            },
        ),
        // C depends on A (checks obj1 is Alpha, removes Gamma from obj3).
        ContinuousEffect::new(
            8031,
            "Cycle C: if obj1 is Alpha, obj3 loses Gamma",
            ids::CYCLE_OBJ_3,
            Layer::Layer4,
            ts_c,
            ObjectFilter::ExactId(ids::CYCLE_OBJ_3),
            EffectOperation::Conditional {
                condition: BoardCondition::ObjectMatches {
                    object_id: ids::CYCLE_OBJ_1,
                    filter: ObjectFilter::HasSubtype("Alpha".to_owned()),
                },
                inner: Box::new(EffectOperation::RemoveSubtype("Gamma".to_owned())),
            },
        ),
        // Outer effect D (ts=1, earliest!) depends on A (checks obj1 is Alpha, grants Outer).
        ContinuousEffect::new(
            8041,
            "Outer D: if obj1 is Alpha, obj4 becomes Elder",
            ids::CYCLE_OUTER_OBJ,
            Layer::Layer4,
            1,
            ObjectFilter::ExactId(ids::CYCLE_OUTER_OBJ),
            EffectOperation::Conditional {
                condition: BoardCondition::ObjectMatches {
                    object_id: ids::CYCLE_OBJ_1,
                    filter: ObjectFilter::HasSubtype("Alpha".to_owned()),
                },
                inner: Box::new(EffectOperation::AddSubtype("Elder".to_owned())),
            },
        ),
    ];

    JudgeFixture {
        name: "three_way_layer4_cycle",
        board,
        effects,
    }
}

/// Fixture 9: **Multi-Layer 3-Way Cycle Stress Test** spanning Layers 4, 5, 6, 7b, 7c, 7d, 7e, 10, 11.
#[must_use]
pub fn multi_layer_three_way_cycle_stress() -> JudgeFixture {
    let mut fixture = three_way_layer4_cycle(30, 10, 20);
    fixture.name = "multi_layer_three_way_cycle_stress";

    // Add +1/+1 counter and color seeds.
    if let Some(obj1) = fixture.board.objects.get_mut(&ids::CYCLE_OBJ_1) {
        obj1.colors = ColorSet::single(Color::White);
        let _ = obj1.counters.insert(CounterKind::PlusOnePlusOne, 1);
    }
    if let Some(obj2) = fixture.board.objects.get_mut(&ids::CYCLE_OBJ_2) {
        obj2.colors = ColorSet::single(Color::Blue);
    }

    // Layer 5: 2-way color cycle on obj1/obj2.
    fixture.effects.push(ContinuousEffect::new(
        9011,
        "L5 Cycle X: if obj2 is Blue, obj1 loses White",
        ids::CYCLE_OBJ_1,
        Layer::Layer5,
        50,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::Conditional {
            condition: BoardCondition::ObjectMatches {
                object_id: ids::CYCLE_OBJ_2,
                filter: ObjectFilter::HasColor(Color::Blue),
            },
            inner: Box::new(EffectOperation::SetColors(ColorSet::colorless())),
        },
    ));
    fixture.effects.push(ContinuousEffect::new(
        9012,
        "L5 Cycle Y: if obj1 is White, obj2 loses Blue",
        ids::CYCLE_OBJ_2,
        Layer::Layer5,
        40,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_2),
        EffectOperation::Conditional {
            condition: BoardCondition::ObjectMatches {
                object_id: ids::CYCLE_OBJ_1,
                filter: ObjectFilter::HasColor(Color::White),
            },
            inner: Box::new(EffectOperation::SetColors(ColorSet::colorless())),
        },
    ));

    // Layer 6: CDA ability first, then grant + "can't have".
    fixture.effects.push(
        ContinuousEffect::new(
            9021,
            "L6 CDA: obj1 has vigilance",
            ids::CYCLE_OBJ_1,
            Layer::Layer6,
            99,
            ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
            EffectOperation::GrantAbility("vigilance".to_owned()),
        )
        .as_cda(),
    );
    fixture.effects.push(ContinuousEffect::new(
        9022,
        "L6: obj1 can't have flying",
        ids::CYCLE_OBJ_1,
        Layer::Layer6,
        10,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::CantHaveAbility("flying".to_owned()),
    ));
    fixture.effects.push(ContinuousEffect::new(
        9023,
        "L6: grant flying to obj1 (blocked by can't have)",
        ids::CYCLE_OBJ_1,
        Layer::Layer6,
        20,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::GrantAbility("flying".to_owned()),
    ));

    // Layer 7b -> 7c -> 7d (+1/+1 counter) -> 7e (switch P/T).
    fixture.effects.push(ContinuousEffect::new(
        9031,
        "L7b: set obj1 base P/T to 1/4",
        ids::CYCLE_OBJ_1,
        Layer::Layer7b,
        10,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::SetBasePt {
            power: 1,
            toughness: 4,
        },
    ));
    fixture.effects.push(ContinuousEffect::new(
        9032,
        "L7c: obj1 gets +2/+0",
        ids::CYCLE_OBJ_1,
        Layer::Layer7c,
        10,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::ModifyPt {
            power_delta: 2,
            toughness_delta: 0,
        },
    ));
    fixture.effects.push(ContinuousEffect::new(
        9033,
        "L7e: switch obj1 P/T",
        ids::CYCLE_OBJ_1,
        Layer::Layer7e,
        10,
        ObjectFilter::ExactId(ids::CYCLE_OBJ_1),
        EffectOperation::SwitchPt,
    ));

    // CR 613.10 player effect & CR 613.11 game rule effect.
    fixture.effects.push(ContinuousEffect::new(
        9041,
        "CR 613.10: Player 1 gains hexproof",
        ids::CYCLE_OBJ_1,
        Layer::Layer10Player,
        10,
        ObjectFilter::All,
        EffectOperation::AddPlayerTrait {
            player_id: 1,
            trait_name: "hexproof".to_owned(),
        },
    ));
    fixture.effects.push(ContinuousEffect::new(
        9051,
        "CR 613.11: Player 1 has no maximum hand size",
        ids::CYCLE_OBJ_1,
        Layer::Layer11Rule,
        10,
        ObjectFilter::All,
        EffectOperation::AddGameRule {
            rule_name: "no_max_hand_size".to_owned(),
            cost_modifier: Some("spells_cost_1_less".to_owned()),
            parameter: None,
            max_hand_size_override: Some((1, None)),
        },
    ));

    fixture
}
