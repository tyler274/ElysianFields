//! Five independent headless gameplay and rules differential testing oracles.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_ux::{
    CombatPreviewCreature, ManaSourceSpec, SourcePriority, auto_tap_for_cost,
    preview_combat_outcome,
};
use ef_currency_wars::{CoOpRaidLedger, InvestmentStrategy, RoundOutcome};
use ef_hsr_sets::simulate_penacony_draft;
use ef_mtg_politics::{RedactedZoneView, redact_for_seat};
use ef_mtg_rules::{
    AbilityEffectKind, ActionLegality, ActionTarget, AttackerDeclaration, BaseCharacteristics,
    BlockerDeclaration, CardDefId, CardKind, Color, ColorIdentity, CommanderStatus, CounterKind,
    EffectModification, EffectiveCharacteristics, FormatRules, GameAction, GameEngine,
    KeywordAbility, Layer, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, Phase, PlayerId,
    PtSublayer, SpellTiming, SummoningSickness, TapState, TargetRequirement, ZoneKind,
};
use ef_mtg_subgames::{DependentEffect, OrderReason, evaluate_with_dependencies};
use ef_net_commander::{AuthoritativeServerState, BetrayalModeFlag, CommanderNetCommand};
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, Curio, CurioKind, DivergentEquation, EquationTier,
    ExpeditionMode, GoldenBloodBoon, HsrPath, NodeId, RoguelikeRunState, ThresholdProtocol,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, PvPvERaidState, RaccoonAction, RedactedAllegianceView,
    SuspicionTier,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state_diff::{
    DivergenceSeverity, Fnv1a, SplitMix64, SplitMixModExt, StateDivergence, diff_json_values,
    fnv1a_json_hash,
};

/// Result emitted by one independent differential gameplay oracle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleResult {
    /// Stable oracle identifier.
    pub name: String,
    /// `true` when zero error divergences were detected.
    pub passed: bool,
    /// Total discrete parity assertions executed.
    pub checks_executed: usize,
    /// Structured RFC 6901 divergences encountered (empty when passed).
    pub divergences: Vec<StateDivergence>,
    /// Deterministic canonical FNV-1a digest summarizing the oracle's verified output.
    pub digest: u64,
}

fn finalize_oracle(
    name: &str,
    checks_executed: usize,
    divergences: Vec<StateDivergence>,
    digest: u64,
) -> OracleResult {
    let passed = !divergences
        .iter()
        .any(|d| d.severity == DivergenceSeverity::Error);
    OracleResult {
        name: name.to_owned(),
        passed,
        checks_executed,
        divergences,
        digest,
    }
}

fn push_value_diff(
    oracle: &str,
    step: usize,
    expected: &Value,
    actual: &Value,
    divergences: &mut Vec<StateDivergence>,
    checks: &mut usize,
) {
    *checks = checks.saturating_add(1);
    divergences.extend(diff_json_values(oracle, step, expected, actual));
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value)
        .unwrap_or_else(|err| json!({ "__serialize_error": err.to_string() }))
}

#[derive(Clone)]
struct CardSpec<'a> {
    id: u64,
    def: &'a str,
    name: &'a str,
    owner: PlayerId,
    kind: CardKind,
    timing: SpellTiming,
    mana_cost: ManaCost,
    mana_production: Vec<Color>,
    power_toughness: Option<(i32, i32)>,
    keywords: Vec<KeywordAbility>,
    commander_status: CommanderStatus,
    target_requirement: TargetRequirement,
    spell_effect: Option<AbilityEffectKind>,
    summoning_sickness: SummoningSickness,
}

fn build_object_meta(spec: CardSpec<'_>) -> ObjectMetadata {
    let mut types = Vec::new();
    match spec.kind {
        CardKind::Land => types.push("Land".to_owned()),
        CardKind::Creature => types.push("Creature".to_owned()),
        CardKind::Instant => types.push("Instant".to_owned()),
        CardKind::Sorcery => types.push("Sorcery".to_owned()),
        CardKind::Artifact => types.push("Artifact".to_owned()),
        CardKind::Enchantment => types.push("Enchantment".to_owned()),
        CardKind::Planeswalker => types.push("Planeswalker".to_owned()),
    }
    let mut color_identity = spec.mana_cost.color_identity();
    for &color in &spec.mana_production {
        color_identity = color_identity.union(ColorIdentity::from_color(color));
    }
    let keywords: BTreeSet<KeywordAbility> = spec.keywords.into_iter().collect();
    ObjectMetadata {
        object_id: ObjectId(spec.id),
        card_def_id: CardDefId::new(spec.def),
        name: spec.name.to_owned(),
        owner: spec.owner,
        controller: spec.owner,
        kind: spec.kind,
        timing: spec.timing,
        mana_cost: spec.mana_cost,
        mana_production: spec.mana_production,
        power_toughness: spec.power_toughness,
        keywords,
        commander_status: spec.commander_status,
        target_requirement: spec.target_requirement,
        spell_effect: spec.spell_effect,
        abilities: Vec::new(),
        summoning_sickness: spec.summoning_sickness,
        types,
        color_identity,
    }
}

fn advance_to_phase(engine: &mut GameEngine, target: Phase) {
    for _ in 0..24 {
        if engine.state.game.phase == target {
            break;
        }
        let _ = engine.advance_phase();
    }
}

fn setup_rewind_engine(seed: u64) -> GameEngine {
    let mut rng = SplitMix64::new(seed);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2])
        .expect("2-player commander engine setup must succeed");

    let bonus_power = i32::try_from(rng.next_usize(3)).unwrap_or(0);
    let burn_dmg = u32::try_from(2 + rng.next_usize(3)).unwrap_or(2);

    // P1 lands in hand and battlefield
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 1,
            def: "basic-mountain",
            name: "Mountain",
            owner: p1,
            kind: CardKind::Land,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: vec![Color::Red],
            power_toughness: None,
            keywords: Vec::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Hand,
        Some(p1),
    );
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 2,
            def: "basic-plains",
            name: "Plains",
            owner: p1,
            kind: CardKind::Land,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: vec![Color::White],
            power_toughness: None,
            keywords: Vec::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Hand,
        Some(p1),
    );
    // P1 burn spell targeting opponent
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 3,
            def: "ember-bolt",
            name: "Ember Bolt",
            owner: p1,
            kind: CardKind::Instant,
            timing: SpellTiming::Instant,
            mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
            mana_production: Vec::new(),
            power_toughness: None,
            keywords: Vec::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::Opponent,
            spell_effect: Some(AbilityEffectKind::DealDamage(burn_dmg)),
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Hand,
        Some(p1),
    );
    // P1 commander in command zone
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 4,
            def: "astral-captain",
            name: "Astral Captain",
            owner: p1,
            kind: CardKind::Creature,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
            mana_production: Vec::new(),
            power_toughness: Some((2 + bonus_power, 3)),
            keywords: vec![KeywordAbility::Vigilance],
            commander_status: CommanderStatus::Commander,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Sick,
        }),
        ZoneKind::Command,
        None,
    );
    // P1 ready attacker on battlefield
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 5,
            def: "scout-drake",
            name: "Scout Drake",
            owner: p1,
            kind: CardKind::Creature,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            mana_production: Vec::new(),
            power_toughness: Some((3 + bonus_power, 2)),
            keywords: vec![KeywordAbility::Flying],
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Battlefield,
        None,
    );
    // P2 blocker on battlefield
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 6,
            def: "sentinel-owl",
            name: "Sentinel Owl",
            owner: p2,
            kind: CardKind::Creature,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            mana_production: Vec::new(),
            power_toughness: Some((1, 4)),
            keywords: vec![KeywordAbility::Reach],
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Battlefield,
        None,
    );

    advance_to_phase(&mut engine, Phase::PrecombatMain);
    engine
}

/// Oracle 1: Direct execution vs illegal-action injection, checkpoint rewind, and JSON reload.
#[must_use]
pub fn run_direct_vs_rewind_oracle(seed: u64) -> OracleResult {
    const ORACLE: &str = "direct_vs_rewind";
    let mut divergences = Vec::new();
    let mut checks = 0usize;

    let mut direct = setup_rewind_engine(seed);
    let mut rewound = setup_rewind_engine(seed);

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    type ScriptStep = (PlayerId, Option<GameAction>, Vec<(PlayerId, GameAction)>);
    let script: Vec<ScriptStep> = vec![
        // Step 0: play Mountain; reject empty stack resolve, wrong priority, missing object
        (
            p1,
            Some(GameAction::PlayLand {
                object_id: ObjectId(1),
            }),
            vec![
                (p1, GameAction::ResolveTopOfStack),
                (p2, GameAction::PassPriority),
                (
                    p1,
                    GameAction::PlayLand {
                        object_id: ObjectId(999),
                    },
                ),
            ],
        ),
        // Step 1: tap Mountain; reject second land drop in same turn
        (
            p1,
            Some(GameAction::TapForMana {
                object_id: ObjectId(1),
                color: Color::Red,
            }),
            vec![(
                p1,
                GameAction::PlayLand {
                    object_id: ObjectId(2),
                },
            )],
        ),
        // Step 2: cast Ember Bolt targeting P2; reject already-tapped Mountain and self-target
        (
            p1,
            Some(GameAction::CastSpell {
                object_id: ObjectId(3),
                targets: vec![ActionTarget::Player(p2)],
                from_command_zone: false,
            }),
            vec![
                (
                    p1,
                    GameAction::TapForMana {
                        object_id: ObjectId(1),
                        color: Color::Red,
                    },
                ),
                (
                    p1,
                    GameAction::CastSpell {
                        object_id: ObjectId(3),
                        targets: vec![ActionTarget::Player(p1)],
                        from_command_zone: false,
                    },
                ),
            ],
        ),
        // Step 3: resolve Ember Bolt from stack
        (
            p1,
            Some(GameAction::ResolveTopOfStack),
            vec![(
                p1,
                GameAction::DeclareAttackers {
                    declarations: vec![AttackerDeclaration {
                        attacker: ObjectId(5),
                        defender: p2,
                    }],
                },
            )],
        ),
        // Step 4: advance to DeclareAttackers
        (p1, None, vec![(p1, GameAction::ResolveTopOfStack)]),
        // Step 5: declare Scout Drake attacking P2
        (
            p1,
            Some(GameAction::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(5),
                    defender: p2,
                }],
            }),
            vec![(
                p1,
                GameAction::DeclareAttackers {
                    declarations: vec![AttackerDeclaration {
                        attacker: ObjectId(5),
                        defender: p1,
                    }],
                },
            )],
        ),
        // Step 6: advance to DeclareBlockers & declare Sentinel Owl blocking
        (p2, None, vec![]),
        (
            p2,
            Some(GameAction::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(6),
                    attacker: ObjectId(5),
                }],
            }),
            vec![(
                p2,
                GameAction::DeclareBlockers {
                    declarations: vec![BlockerDeclaration {
                        blocker: ObjectId(6),
                        attacker: ObjectId(999),
                    }],
                },
            )],
        ),
        // Step 7: advance through CombatDamage, EndOfCombat, PostcombatMain, End, Cleanup, Untap
        (p1, None, vec![]),
        (p1, None, vec![]),
        (p1, None, vec![]),
        (p1, None, vec![]),
        (p1, None, vec![]),
        (p1, None, vec![]),
        // Step 8: advance to P2 PrecombatMain and cast commander test on P1 next turn
        (p2, None, vec![]),
        (p2, None, vec![]),
    ];

    for (step, (actor, maybe_action, illegal_probes)) in script.into_iter().enumerate() {
        rewound.push_checkpoint();
        for (bad_actor, bad_action) in illegal_probes {
            checks = checks.saturating_add(1);
            if rewound.apply_action(bad_actor, bad_action.clone()).is_ok() {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: "/illegal_action_accepted".to_owned(),
                    expected: "Err(IllegalityReason)".to_owned(),
                    actual: format!("Ok({bad_action:?})"),
                    severity: DivergenceSeverity::Error,
                });
            }
        }

        // Speculatively execute a legal action and rewind to verify checkpoint restoration.
        if let Some(speculative) = rewound
            .legal_actions(actor)
            .into_iter()
            .find(|opt| !matches!(opt.action, GameAction::Concede))
        {
            checks = checks.saturating_add(1);
            let _ = rewound.apply_action(actor, speculative.action);
            let rewound_ok = rewound.rewind_to_last_checkpoint();
            if !rewound_ok {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: "/checkpoint/rewound".to_owned(),
                    expected: "true".to_owned(),
                    actual: "false".to_owned(),
                    severity: DivergenceSeverity::Error,
                });
            }
            let direct_val = to_value(&direct.state);
            let rewound_val = to_value(&rewound.state);
            push_value_diff(
                ORACLE,
                step,
                &direct_val,
                &rewound_val,
                &mut divergences,
                &mut checks,
            );
        } else {
            let _ = rewound.rewind_to_last_checkpoint();
        }

        // Perform serde_json save/reload round-trip before executing the step on `rewound`.
        if let Ok(json_str) = serde_json::to_string(&rewound) {
            if let Ok(reloaded) = serde_json::from_str::<GameEngine>(&json_str) {
                rewound = reloaded;
            } else {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: "/serde_reload".to_owned(),
                    expected: "Ok(GameEngine)".to_owned(),
                    actual: "Err(deserialize)".to_owned(),
                    severity: DivergenceSeverity::Error,
                });
            }
        }

        if let Some(action) = maybe_action {
            let d_res = direct.apply_action(actor, action.clone());
            let r_res = rewound.apply_action(actor, action);
            checks = checks.saturating_add(1);
            if d_res != r_res {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: "/action_result".to_owned(),
                    expected: format!("{d_res:?}"),
                    actual: format!("{r_res:?}"),
                    severity: DivergenceSeverity::Error,
                });
            }
        } else {
            let d_combat = direct.advance_phase();
            let r_combat = rewound.advance_phase();
            push_value_diff(
                ORACLE,
                step,
                &to_value(&d_combat),
                &to_value(&r_combat),
                &mut divergences,
                &mut checks,
            );
        }

        let direct_val = to_value(&direct.state);
        let rewound_val = to_value(&rewound.state);
        push_value_diff(
            ORACLE,
            step,
            &direct_val,
            &rewound_val,
            &mut divergences,
            &mut checks,
        );
    }

    checks = checks.saturating_add(1);
    if rewound.checkpoint_depth() != 0 {
        divergences.push(StateDivergence {
            oracle: ORACLE.to_owned(),
            step: 99,
            json_path: "/checkpoints/depth".to_owned(),
            expected: "0".to_owned(),
            actual: rewound.checkpoint_depth().to_string(),
            severity: DivergenceSeverity::Error,
        });
    }

    let digest = fnv1a_json_hash(&to_value(&direct.state));
    finalize_oracle(ORACLE, checks, divergences, digest)
}

/// Oracle 2: Authoritative 4p Commander + Politics + PvPvE server vs per-seat redacted snapshots.
#[must_use]
pub fn run_server_vs_redacted_client_oracle() -> OracleResult {
    const ORACLE: &str = "server_vs_redacted_client";
    let mut divergences = Vec::new();
    let mut checks = 0usize;

    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, seats.to_vec())
        .expect("4-player commander engine setup must succeed");

    // Assign strictly disjoint object IDs per zone and seat so secret leaks are unambiguously detected.
    let mut hand_ids: BTreeMap<PlayerId, Vec<ObjectId>> = BTreeMap::new();
    let mut library_ids: BTreeMap<PlayerId, Vec<ObjectId>> = BTreeMap::new();
    let mut graveyard_ids: BTreeMap<PlayerId, Vec<ObjectId>> = BTreeMap::new();

    for (idx, &seat) in seats.iter().enumerate() {
        let base = u64::try_from(idx + 1).unwrap_or(1) * 1_000;
        let h_ids = [base + 1, base + 2];
        let l_ids = [base + 101, base + 102, base + 103];
        let g_ids = [base + 201];

        for id in h_ids {
            engine.register_card_in_zone(
                build_object_meta(CardSpec {
                    id,
                    def: "secret-hand-card",
                    name: "Secret Hand Card",
                    owner: seat,
                    kind: CardKind::Instant,
                    timing: SpellTiming::Instant,
                    mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
                    mana_production: Vec::new(),
                    power_toughness: None,
                    keywords: Vec::new(),
                    commander_status: CommanderStatus::Standard,
                    target_requirement: TargetRequirement::None,
                    spell_effect: Some(AbilityEffectKind::GainLife(1)),
                    summoning_sickness: SummoningSickness::Ready,
                }),
                ZoneKind::Hand,
                Some(seat),
            );
        }
        hand_ids.insert(seat, h_ids.into_iter().map(ObjectId).collect());

        for id in l_ids {
            engine.register_card_in_zone(
                build_object_meta(CardSpec {
                    id,
                    def: "hidden-lib-card",
                    name: "Hidden Library Card",
                    owner: seat,
                    kind: CardKind::Creature,
                    timing: SpellTiming::Sorcery,
                    mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
                    mana_production: Vec::new(),
                    power_toughness: Some((2, 2)),
                    keywords: Vec::new(),
                    commander_status: CommanderStatus::Standard,
                    target_requirement: TargetRequirement::None,
                    spell_effect: None,
                    summoning_sickness: SummoningSickness::Sick,
                }),
                ZoneKind::Library,
                Some(seat),
            );
        }
        library_ids.insert(seat, l_ids.into_iter().map(ObjectId).collect());

        for id in g_ids {
            engine.register_card_in_zone(
                build_object_meta(CardSpec {
                    id,
                    def: "public-gy-card",
                    name: "Public Graveyard Card",
                    owner: seat,
                    kind: CardKind::Sorcery,
                    timing: SpellTiming::Sorcery,
                    mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
                    mana_production: Vec::new(),
                    power_toughness: None,
                    keywords: Vec::new(),
                    commander_status: CommanderStatus::Standard,
                    target_requirement: TargetRequirement::None,
                    spell_effect: Some(AbilityEffectKind::DrawCards(1)),
                    summoning_sickness: SummoningSickness::Ready,
                }),
                ZoneKind::Graveyard,
                Some(seat),
            );
        }
        graveyard_ids.insert(seat, g_ids.into_iter().map(ObjectId).collect());

        // Public commander in command zone.
        engine.register_card_in_zone(
            build_object_meta(CardSpec {
                id: base + 301,
                def: "seat-commander",
                name: "Seat Commander",
                owner: seat,
                kind: CardKind::Creature,
                timing: SpellTiming::Sorcery,
                mana_cost: ManaCost::new(vec![ManaSymbol::Generic(3)]),
                mana_production: Vec::new(),
                power_toughness: Some((3, 3)),
                keywords: Vec::new(),
                commander_status: CommanderStatus::Commander,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Sick,
            }),
            ZoneKind::Command,
            None,
        );
    }

    // Shared public battlefield and exile objects.
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 9_001,
            def: "public-relic",
            name: "Public Relic",
            owner: PlayerId(1),
            kind: CardKind::Artifact,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            mana_production: Vec::new(),
            power_toughness: None,
            keywords: Vec::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Battlefield,
        None,
    );
    engine.register_card_in_zone(
        build_object_meta(CardSpec {
            id: 9_002,
            def: "public-exile-card",
            name: "Public Exile Card",
            owner: PlayerId(3),
            kind: CardKind::Instant,
            timing: SpellTiming::Instant,
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
            mana_production: Vec::new(),
            power_toughness: None,
            keywords: Vec::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            summoning_sickness: SummoningSickness::Ready,
        }),
        ZoneKind::Exile,
        None,
    );
    advance_to_phase(&mut engine, Phase::PrecombatMain);

    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 100,
            max_syndicate_size: 2,
        },
        seats,
        120,
        80,
    );

    let mut server = AuthoritativeServerState::new(engine, Some(raid));
    for (idx, &seat) in seats.iter().enumerate() {
        server.register_client(101 + idx as u64, seat);
    }

    // Reject spoofed seat command.
    checks = checks.saturating_add(1);
    let spoof_res = server.execute_client_command(
        101,
        CommanderNetCommand::RequestRedactedSync { seat: PlayerId(2) },
    );
    if spoof_res.is_ok() {
        divergences.push(StateDivergence {
            oracle: ORACLE.to_owned(),
            step: 0,
            json_path: "/auth/spoofed_seat".to_owned(),
            expected: "Err(UnauthorizedSeat)".to_owned(),
            actual: "Ok(snapshot)".to_owned(),
            severity: DivergenceSeverity::Error,
        });
    }

    // Execute politics vote and covert Trashy Raccoon sequence.
    let commands = [
        (
            101u64,
            CommanderNetCommand::CastPoliticsVote {
                seat: PlayerId(1),
                option_index: 2,
            },
        ),
        (
            102,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::EnterCovertRaccoon,
            },
        ),
        (
            102,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::RummageTrashcan {
                    node_id: NodeId(7),
                    seed_roll: 42,
                },
            },
        ),
        (
            102,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::SkimSharedLoot { amount: 15 },
            },
        ),
        (
            102,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::SlipNegativeCurio {
                    victim: PlayerId(3),
                    curio_id: "bent-express-ticket".to_owned(),
                },
            },
        ),
        (
            104,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(4) },
        ),
    ];

    for (idx, (client_id, cmd)) in commands.into_iter().enumerate() {
        checks = checks.saturating_add(1);
        if let Err(err) = server.execute_client_command(client_id, cmd) {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step: idx + 1,
                json_path: "/server/execute_client_command".to_owned(),
                expected: "Ok".to_owned(),
                actual: format!("Err({err})"),
                severity: DivergenceSeverity::Error,
            });
        }
    }

    // Verify public table state matches authoritative GameState.
    let public = server.build_public_table_state();
    let expected_public = json!({
        "active_player": server.engine.state.game.turn_order.active_player(),
        "priority_player": server.engine.state.game.priority.holder().unwrap_or(server.engine.state.game.turn_order.active_player()),
        "turn_number": server.engine.state.game.turn_order.turn_number(),
        "step_or_phase": server.engine.state.game.phase,
        "stack_len": server.engine.state.game.stack.len(),
        "active_player_count": 4,
        "betrayal_enabled": BetrayalModeFlag::PvPvEEnabled,
    });
    push_value_diff(
        ORACLE,
        10,
        &expected_public,
        &to_value(&public),
        &mut divergences,
        &mut checks,
    );

    let mut hasher = Fnv1a::new();
    let auth_raid = server
        .pvpve
        .as_ref()
        .expect("authoritative raid state must exist");
    let expected_covert = auth_raid.seats.get(&PlayerId(2)).cloned();

    // Check every seat's redacted snapshot during covert phase.
    for (seat_idx, &viewer) in seats.iter().enumerate() {
        let step = 20 + seat_idx;
        let snap = server.build_seat_snapshot(viewer);
        let direct_mtg = redact_for_seat(&server.engine.state.game, viewer);

        push_value_diff(
            ORACLE,
            step,
            &to_value(&direct_mtg),
            &to_value(&snap.mtg_view),
            &mut divergences,
            &mut checks,
        );

        // Verify zero forbidden secret ObjectIds leak anywhere in visible MTG fields.
        let mut forbidden: BTreeSet<ObjectId> = BTreeSet::new();
        for (&owner, ids) in &library_ids {
            let _ = owner;
            for &id in ids {
                let _ = forbidden.insert(id);
            }
        }
        for (&owner, ids) in &hand_ids {
            if owner != viewer {
                for &id in ids {
                    let _ = forbidden.insert(id);
                }
            }
        }

        let mut visible: BTreeSet<ObjectId> = BTreeSet::new();
        visible.extend(snap.mtg_view.battlefield.iter().copied());
        visible.extend(snap.mtg_view.stack.iter().copied());
        for pview in &snap.mtg_view.players {
            let exp_hand = hand_ids.get(&pview.player).cloned().unwrap_or_default();
            let exp_lib = library_ids.get(&pview.player).cloned().unwrap_or_default();
            let exp_gy = graveyard_ids
                .get(&pview.player)
                .cloned()
                .unwrap_or_default();

            let expected_hand_view = if pview.player == viewer {
                RedactedZoneView::Public(exp_hand)
            } else {
                RedactedZoneView::HiddenCount(exp_hand.len())
            };
            push_value_diff(
                ORACLE,
                step,
                &to_value(&expected_hand_view),
                &to_value(&pview.hand),
                &mut divergences,
                &mut checks,
            );
            push_value_diff(
                ORACLE,
                step,
                &to_value(&RedactedZoneView::HiddenCount(exp_lib.len())),
                &to_value(&pview.library),
                &mut divergences,
                &mut checks,
            );
            push_value_diff(
                ORACLE,
                step,
                &to_value(&RedactedZoneView::Public(exp_gy)),
                &to_value(&pview.graveyard),
                &mut divergences,
                &mut checks,
            );

            for zone in [
                &pview.hand,
                &pview.library,
                &pview.graveyard,
                &pview.exile,
                &pview.command,
            ] {
                if let RedactedZoneView::Public(ids) = zone {
                    visible.extend(ids.iter().copied());
                }
            }
        }

        let leaked: Vec<ObjectId> = visible.intersection(&forbidden).copied().collect();
        push_value_diff(
            ORACLE,
            step,
            &json!([]),
            &to_value(&leaked),
            &mut divergences,
            &mut checks,
        );

        // Verify PvPvE fog-of-war parity.
        let Some(pvpve_view) = snap.pvpve_view.as_ref() else {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step,
                json_path: "/pvpve_view".to_owned(),
                expected: "Some(RedactedPvPvEView)".to_owned(),
                actual: "None".to_owned(),
                severity: DivergenceSeverity::Error,
            });
            continue;
        };

        let expected_pvpve_public = json!({
            "lobby_rule": auth_raid.lobby_rule,
            "shared_loot_gold": auth_raid.shared_loot_gold,
            "loyalist_squad_hp": auth_raid.loyalist_squad_hp,
            "chaos_meter": auth_raid.chaos_meter,
            "table_compensation_paid": auth_raid.table_compensation_paid,
            "emitted_cues": auth_raid.emitted_cues,
        });
        let actual_pvpve_public = json!({
            "lobby_rule": pvpve_view.lobby_rule,
            "shared_loot_gold": pvpve_view.shared_loot_gold,
            "loyalist_squad_hp": pvpve_view.loyalist_squad_hp,
            "chaos_meter": pvpve_view.chaos_meter,
            "table_compensation_paid": pvpve_view.table_compensation_paid,
            "emitted_cues": pvpve_view.emitted_cues,
        });
        push_value_diff(
            ORACLE,
            step,
            &expected_pvpve_public,
            &actual_pvpve_public,
            &mut divergences,
            &mut checks,
        );

        let seat2_view = pvpve_view.seats.get(&PlayerId(2));
        if viewer == PlayerId(2) {
            if let Some(ef_roguelike_pvpve::Allegiance::CovertRaccoon {
                suspicion,
                stolen_gold,
                contraband_curios,
            }) = expected_covert.as_ref()
            {
                let exp_self = RedactedAllegianceView::SelfCovertRaccoon {
                    suspicion: *suspicion,
                    suspicion_tier: SuspicionTier::from_suspicion(*suspicion),
                    stolen_gold: *stolen_gold,
                    contraband_curios: contraband_curios.clone(),
                };
                push_value_diff(
                    ORACLE,
                    step,
                    &to_value(&Some(exp_self)),
                    &to_value(&seat2_view),
                    &mut divergences,
                    &mut checks,
                );
            }
        } else {
            checks = checks.saturating_add(1);
            let is_hidden = matches!(
                seat2_view,
                Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
            );
            if !is_hidden {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: "/pvpve_view/seats/p2".to_owned(),
                    expected: "LoyalistOrUnproven".to_owned(),
                    actual: format!("{seat2_view:?}"),
                    severity: DivergenceSeverity::Error,
                });
            }
            let seat2_json = serde_json::to_string(&seat2_view).unwrap_or_default();
            for forbidden_key in ["stolen_gold", "contraband_curios", "self_covert_raccoon"] {
                checks = checks.saturating_add(1);
                if seat2_json.contains(forbidden_key) {
                    divergences.push(StateDivergence {
                        oracle: ORACLE.to_owned(),
                        step,
                        json_path: format!("/pvpve_view/seats/p2/{forbidden_key}"),
                        expected: "<redacted>".to_owned(),
                        actual: "<leaked>".to_owned(),
                        severity: DivergenceSeverity::Error,
                    });
                }
            }
        }

        let expected_curios: Vec<String> = if viewer == PlayerId(3) {
            vec!["bent-express-ticket".to_owned()]
        } else {
            Vec::new()
        };
        push_value_diff(
            ORACLE,
            step,
            &to_value(&expected_curios),
            &to_value(&pvpve_view.own_planted_curios),
            &mut divergences,
            &mut checks,
        );

        hasher.write_u64(fnv1a_json_hash(&to_value(&snap)));
    }

    // Now unmask seat 2 overtly and confirm 100% public projection parity across all 4 seats.
    checks = checks.saturating_add(1);
    if let Err(err) = server.execute_client_command(
        102,
        CommanderNetCommand::SubmitPvPvEAction {
            seat: PlayerId(2),
            action: RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::SoloHeist,
            },
        },
    ) {
        divergences.push(StateDivergence {
            oracle: ORACLE.to_owned(),
            step: 30,
            json_path: "/pvpve/overt_betrayal".to_owned(),
            expected: "Ok".to_owned(),
            actual: format!("Err({err})"),
            severity: DivergenceSeverity::Error,
        });
    }

    for (idx, &viewer) in seats.iter().enumerate() {
        let snap = server.build_seat_snapshot(viewer);
        let seat2_view = snap
            .pvpve_view
            .and_then(|v| v.seats.get(&PlayerId(2)).cloned());
        checks = checks.saturating_add(1);
        if !matches!(
            seat2_view,
            Some(RedactedAllegianceView::PublicOvertRaccoon { .. })
        ) {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step: 31 + idx,
                json_path: "/pvpve_view/seats/p2".to_owned(),
                expected: "PublicOvertRaccoon".to_owned(),
                actual: format!("{seat2_view:?}"),
                severity: DivergenceSeverity::Error,
            });
        }
        hasher.write_u64(fnv1a_json_hash(&to_value(&seat2_view)));
    }

    finalize_oracle(ORACLE, checks, divergences, hasher.finish())
}

/// Independent brute-force CR 613.8 evaluator using Floyd-Warshall cycle detection.
fn bruteforce_evaluate_layers(
    base: &BaseCharacteristics,
    effects: &[DependentEffect],
) -> (EffectiveCharacteristics, Vec<usize>) {
    let mut name = base.name.clone();
    let mut controller = base.controller;
    let mut types = base.types.clone();
    let mut colors = base.colors;
    let mut keywords = base.keywords.clone();
    let mut power = base.power;
    let mut toughness = base.toughness;
    let mut text_tags = base.text_tags.clone();
    let mut applied_effect_ids = Vec::new();
    let mut cycle_count_per_layer = Vec::new();

    let counter_delta = {
        let plus = base
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied()
            .unwrap_or(0);
        let minus = base
            .counters
            .get(&CounterKind::MinusOneMinusOne)
            .copied()
            .unwrap_or(0);
        i32::try_from(plus)
            .unwrap_or(i32::MAX)
            .saturating_sub(i32::try_from(minus).unwrap_or(i32::MAX))
    };

    let mut layer_set: BTreeSet<Layer> = BTreeSet::new();
    for eff in effects {
        if eff.target == base.object_id {
            let _ = layer_set.insert(eff.layer);
        }
    }

    let mut counters_applied = false;
    for layer in layer_set {
        if !counters_applied && layer >= Layer::PowerToughness(PtSublayer::SwitchPt) {
            power = power.saturating_add(counter_delta);
            toughness = toughness.saturating_add(counter_delta);
            counters_applied = true;
        }

        let mut layer_effs: Vec<&DependentEffect> = effects
            .iter()
            .filter(|e| e.target == base.object_id && e.layer == layer)
            .collect();
        layer_effs.sort_by_key(|e| (e.timestamp, e.id));
        let n = layer_effs.len();
        let idx_by_id: BTreeMap<u64, usize> = layer_effs
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();

        // Build adjacency matrix: adj[prereq][dependent] = true.
        let mut reach = vec![vec![false; n]; n];
        let mut deps: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (j, eff) in layer_effs.iter().enumerate() {
            for &dep_id in &eff.depends_on {
                if let Some(&i) = idx_by_id.get(&dep_id) {
                    reach[i][j] = true;
                    if i != j && !deps[j].contains(&i) {
                        deps[j].push(i);
                    }
                }
            }
        }
        // Floyd-Warshall transitive closure for independent cycle detection.
        for k in 0..n {
            for i in 0..n {
                for j in 0..n {
                    if reach[i][k] && reach[k][j] {
                        reach[i][j] = true;
                    }
                }
            }
        }
        let mut nodes_in_cycle = 0usize;
        for (i, row) in reach.iter().enumerate() {
            if row[i] {
                nodes_in_cycle = nodes_in_cycle.saturating_add(1);
            }
        }
        if nodes_in_cycle > 0 {
            cycle_count_per_layer.push(nodes_in_cycle);
        }

        // Greedy selection mirroring CR 613.8 + CR 613.8b timestamp fallback.
        let mut done = vec![false; n];
        for _ in 0..n {
            let ready = (0..n)
                .filter(|&j| !done[j] && deps[j].iter().all(|&pre| done[pre]))
                .min_by_key(|&j| (layer_effs[j].timestamp, layer_effs[j].id));
            let chosen = ready.unwrap_or_else(|| {
                (0..n)
                    .filter(|&j| !done[j])
                    .min_by_key(|&j| (layer_effs[j].timestamp, layer_effs[j].id))
                    .expect("at least one unapplied effect exists")
            });
            done[chosen] = true;
            let eff = layer_effs[chosen];
            match &eff.modification {
                EffectModification::CopyFrom {
                    name: c_name,
                    types: c_types,
                    colors: c_colors,
                    keywords: c_kw,
                    power: c_p,
                    toughness: c_t,
                } => {
                    name.clone_from(c_name);
                    types.clone_from(c_types);
                    colors = *c_colors;
                    keywords.clone_from(c_kw);
                    power = *c_p;
                    toughness = *c_t;
                }
                EffectModification::ChangeController(new_ctrl) => controller = *new_ctrl,
                EffectModification::AddTextTag(tag) => text_tags.push(tag.clone()),
                EffectModification::AddType(ty) => {
                    if !types.contains(ty) {
                        types.push(ty.clone());
                    }
                }
                EffectModification::RemoveType(ty) => types.retain(|t| t != ty),
                EffectModification::SetTypes(new_types) => types.clone_from(new_types),
                EffectModification::AddColor(color) => {
                    colors = colors.union(ColorIdentity::from_color(*color));
                }
                EffectModification::SetColors(new_colors) => colors = *new_colors,
                EffectModification::GrantKeyword(kw) => {
                    let _ = keywords.insert(*kw);
                }
                EffectModification::RemoveKeyword(kw) => {
                    let _ = keywords.remove(kw);
                }
                EffectModification::RemoveAllKeywords => keywords.clear(),
                EffectModification::SetCharacteristicDefiningPt {
                    power: np,
                    toughness: nt,
                }
                | EffectModification::SetBasePt {
                    power: np,
                    toughness: nt,
                } => {
                    power = *np;
                    toughness = *nt;
                }
                EffectModification::ModifyPt {
                    power_delta,
                    toughness_delta,
                } => {
                    power = power.saturating_add(*power_delta);
                    toughness = toughness.saturating_add(*toughness_delta);
                }
                EffectModification::SwitchPt => std::mem::swap(&mut power, &mut toughness),
            }
            applied_effect_ids.push(eff.id);
        }
    }

    if !counters_applied {
        power = power.saturating_add(counter_delta);
        toughness = toughness.saturating_add(counter_delta);
    }

    (
        EffectiveCharacteristics {
            object_id: base.object_id,
            name,
            controller,
            types,
            colors,
            keywords,
            power,
            toughness,
            text_tags,
            applied_effect_ids,
        },
        cycle_count_per_layer,
    )
}

fn base_permanent(
    object_id: ObjectId,
    name: &str,
    types: &[&str],
    pt: (i32, i32),
) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id,
        name: name.to_owned(),
        controller: PlayerId(1),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: pt.0,
        toughness: pt.1,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

/// Oracle 3: `ef-mtg-subgames` CR 613.8 topological solver vs independent Floyd-Warshall evaluator.
#[must_use]
pub fn run_layer_solver_vs_bruteforce_oracle() -> OracleResult {
    const ORACLE: &str = "layer_solver_vs_bruteforce";
    let mut divergences = Vec::new();
    let mut checks = 0usize;
    let mut hasher = Fnv1a::new();

    let obj = ObjectId(700);
    let mut scenarios: Vec<(&str, BaseCharacteristics, Vec<DependentEffect>, bool)> = Vec::new();

    // 1. Blood Moon + Urborg dependency (Urborg has earlier timestamp but depends on Blood Moon).
    scenarios.push((
        "blood_moon_urborg_dependency",
        base_permanent(obj, "Nonbasic Dual", &["Land"], (0, 0)),
        vec![
            DependentEffect {
                id: 10,
                label: "Urborg Add Swamp".to_owned(),
                layer: Layer::Type,
                timestamp: 1,
                target: obj,
                depends_on: vec![20],
                modification: EffectModification::AddType("Swamp".to_owned()),
            },
            DependentEffect {
                id: 20,
                label: "Blood Moon Set Mountain".to_owned(),
                layer: Layer::Type,
                timestamp: 2,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::SetTypes(vec![
                    "Land".to_owned(),
                    "Mountain".to_owned(),
                ]),
            },
        ],
        false,
    ));

    // 2. Humility + Opalescence mutual dependency cycle (Humility earlier -> 4/4 wins).
    scenarios.push((
        "humility_opalescence_cycle_humility_first",
        base_permanent(
            obj,
            "Enchantment Relic",
            &["Enchantment", "Creature"],
            (2, 2),
        ),
        vec![
            DependentEffect {
                id: 1,
                label: "Humility Set 1/1".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 10,
                target: obj,
                depends_on: vec![2],
                modification: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
            DependentEffect {
                id: 2,
                label: "Opalescence Set 4/4".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 20,
                target: obj,
                depends_on: vec![1],
                modification: EffectModification::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
        ],
        true,
    ));

    // 3. Humility + Opalescence reversed timestamp (Opalescence earlier -> 1/1 wins).
    scenarios.push((
        "humility_opalescence_cycle_opalescence_first",
        base_permanent(
            obj,
            "Enchantment Relic",
            &["Enchantment", "Creature"],
            (2, 2),
        ),
        vec![
            DependentEffect {
                id: 1,
                label: "Opalescence Set 4/4".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 5,
                target: obj,
                depends_on: vec![2],
                modification: EffectModification::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
            DependentEffect {
                id: 2,
                label: "Humility Set 1/1".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 15,
                target: obj,
                depends_on: vec![1],
                modification: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
        ],
        true,
    ));

    // 4. Full 7-layer stack + counters + SwitchPt (7d).
    let mut counter_base = base_permanent(obj, "Vanguard", &["Creature", "Soldier"], (2, 5));
    counter_base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    counter_base
        .counters
        .insert(CounterKind::MinusOneMinusOne, 1);
    scenarios.push((
        "full_seven_layer_with_counters_and_switch",
        counter_base,
        vec![
            DependentEffect {
                id: 100,
                label: "Clone Copy".to_owned(),
                layer: Layer::Copy,
                timestamp: 1,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::CopyFrom {
                    name: "Copied Avatar".to_owned(),
                    types: vec!["Creature".to_owned(), "Avatar".to_owned()],
                    colors: ColorIdentity::from_color(Color::Blue),
                    keywords: BTreeSet::from([KeywordAbility::Flying]),
                    power: 3,
                    toughness: 3,
                },
            },
            DependentEffect {
                id: 101,
                label: "Gain Control".to_owned(),
                layer: Layer::Control,
                timestamp: 2,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::ChangeController(PlayerId(2)),
            },
            DependentEffect {
                id: 102,
                label: "Text Marker".to_owned(),
                layer: Layer::Text,
                timestamp: 3,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::AddTextTag("crimson-swapped".to_owned()),
            },
            DependentEffect {
                id: 103,
                label: "Add Color Red".to_owned(),
                layer: Layer::Color,
                timestamp: 4,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::AddColor(Color::Red),
            },
            DependentEffect {
                id: 104,
                label: "Grant Vigilance".to_owned(),
                layer: Layer::Ability,
                timestamp: 5,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
            },
            DependentEffect {
                id: 105,
                label: "CDA 4/1".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
                timestamp: 6,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::SetCharacteristicDefiningPt {
                    power: 4,
                    toughness: 1,
                },
            },
            DependentEffect {
                id: 106,
                label: "SetBase 1/6".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 7,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 6,
                },
            },
            DependentEffect {
                id: 107,
                label: "Modify +2/+0".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 8,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::ModifyPt {
                    power_delta: 2,
                    toughness_delta: 0,
                },
            },
            DependentEffect {
                id: 108,
                label: "Switch P/T".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                timestamp: 9,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::SwitchPt,
            },
        ],
        false,
    ));

    // 5. Three-node cycle + dependent tail node.
    scenarios.push((
        "three_cycle_plus_tail",
        base_permanent(obj, "Chameleon", &["Creature"], (1, 1)),
        vec![
            DependentEffect {
                id: 1,
                label: "Cycle A".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 30,
                target: obj,
                depends_on: vec![3],
                modification: EffectModification::ModifyPt {
                    power_delta: 1,
                    toughness_delta: 0,
                },
            },
            DependentEffect {
                id: 2,
                label: "Cycle B".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 10,
                target: obj,
                depends_on: vec![1],
                modification: EffectModification::ModifyPt {
                    power_delta: 0,
                    toughness_delta: 2,
                },
            },
            DependentEffect {
                id: 3,
                label: "Cycle C".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 20,
                target: obj,
                depends_on: vec![2],
                modification: EffectModification::ModifyPt {
                    power_delta: 3,
                    toughness_delta: 3,
                },
            },
            DependentEffect {
                id: 4,
                label: "Tail D".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 4,
                target: obj,
                depends_on: Vec::new(),
                modification: EffectModification::SetBasePt {
                    power: 2,
                    toughness: 2,
                },
            },
        ],
        true,
    ));

    // 6. Self-dependency loop.
    scenarios.push((
        "self_dependency_loop",
        base_permanent(obj, "Mirror", &["Artifact"], (0, 0)),
        vec![DependentEffect {
            id: 50,
            label: "Self Loop".to_owned(),
            layer: Layer::Type,
            timestamp: 1,
            target: obj,
            depends_on: vec![50],
            modification: EffectModification::AddType("Creature".to_owned()),
        }],
        true,
    ));

    // 7. Ten deterministic randomized dependency graphs (DAGs and cycles).
    let mut rng = SplitMix64::new(0x0613_8000);
    for g in 0..10u64 {
        let count = 3 + rng.next_usize(4);
        let mut effs = Vec::with_capacity(count);
        for i in 0..count {
            let id = g * 100 + i as u64 + 1;
            let ts = u64::try_from(1 + rng.next_usize(50)).unwrap_or(1);
            let mut deps = Vec::new();
            for j in 0..count {
                if i != j && rng.next_usize(4) == 0 {
                    deps.push(g * 100 + j as u64 + 1);
                }
            }
            let modification = match rng.next_usize(3) {
                0 => EffectModification::SetBasePt {
                    power: i32::try_from(rng.next_usize(8)).unwrap_or(1),
                    toughness: i32::try_from(1 + rng.next_usize(8)).unwrap_or(1),
                },
                1 => EffectModification::ModifyPt {
                    power_delta: i32::try_from(rng.next_usize(4)).unwrap_or(0) - 1,
                    toughness_delta: i32::try_from(rng.next_usize(4)).unwrap_or(0) - 1,
                },
                _ => EffectModification::AddType(format!("Trait{}", rng.next_usize(3))),
            };
            let layer = if matches!(modification, EffectModification::AddType(_)) {
                Layer::Type
            } else if matches!(modification, EffectModification::SetBasePt { .. }) {
                Layer::PowerToughness(PtSublayer::SetBasePt)
            } else {
                Layer::PowerToughness(PtSublayer::ModifyPt)
            };
            effs.push(DependentEffect {
                id,
                label: format!("RandEff{id}"),
                layer,
                timestamp: ts,
                target: obj,
                depends_on: deps,
                modification,
            });
        }
        scenarios.push((
            "random_dependency_graph",
            base_permanent(obj, "Subject", &["Creature"], (2, 2)),
            effs,
            false,
        ));
    }

    for (step, (label, base, effects, expect_cycle)) in scenarios.into_iter().enumerate() {
        let report = evaluate_with_dependencies(base.clone(), &effects);
        let (bf_chars, bf_cycles) = bruteforce_evaluate_layers(&base, &effects);

        // Compare full EffectiveCharacteristics (including exact applied_effect_ids ordering!).
        push_value_diff(
            ORACLE,
            step,
            &to_value(&bf_chars),
            &to_value(&report.characteristics),
            &mut divergences,
            &mut checks,
        );

        let solver_has_cycle = !report.detected_cycles.is_empty();
        let bf_has_cycle = !bf_cycles.is_empty();
        checks = checks.saturating_add(1);
        if solver_has_cycle != bf_has_cycle || (expect_cycle && !solver_has_cycle) {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step,
                json_path: format!("/{label}/cycle_detected"),
                expected: format!("bf={bf_has_cycle},required={expect_cycle}"),
                actual: format!("{solver_has_cycle}"),
                severity: DivergenceSeverity::Error,
            });
        }

        if expect_cycle {
            checks = checks.saturating_add(1);
            let saw_fallback = report
                .trace
                .iter()
                .any(|entry| entry.order_reason == OrderReason::TimestampFallbackCycle);
            if !saw_fallback {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: format!("/{label}/trace/order_reason"),
                    expected: "TimestampFallbackCycle".to_owned(),
                    actual: format!("{:?}", report.trace),
                    severity: DivergenceSeverity::Error,
                });
            }
        }

        hasher.write_u64(fnv1a_json_hash(&to_value(&report)));
    }

    finalize_oracle(ORACLE, checks, divergences, hasher.finish())
}

fn to_preview_creature(
    id: u64,
    pt: (i32, i32),
    keywords: &[KeywordAbility],
    commander_status: CommanderStatus,
) -> CombatPreviewCreature {
    CombatPreviewCreature {
        object_id: ObjectId(id),
        power: pt.0,
        toughness: pt.1,
        marked_damage: 0,
        keywords: keywords.to_vec(),
        commander_status,
    }
}

/// Oracle 4: `ef-arena-ux` combat preview + auto-tapper vs actual `ef-mtg-rules` execution.
#[must_use]
pub fn run_preview_vs_execution_oracle() -> OracleResult {
    const ORACLE: &str = "preview_vs_execution";
    let mut divergences = Vec::new();
    let mut checks = 0usize;
    let mut hasher = Fnv1a::new();

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // Part A: Combat preview vs actual GameEngine combat damage resolution.
    struct CombatCase {
        name: &'static str,
        attacker: (u64, (i32, i32), Vec<KeywordAbility>, CommanderStatus),
        blockers: Vec<(u64, (i32, i32), Vec<KeywordAbility>)>,
    }

    let cases = vec![
        CombatCase {
            name: "unblocked_commander",
            attacker: (10, (4, 4), Vec::new(), CommanderStatus::Commander),
            blockers: Vec::new(),
        },
        CombatCase {
            name: "first_strike_kills_blocker",
            attacker: (
                11,
                (3, 1),
                vec![KeywordAbility::FirstStrike],
                CommanderStatus::Standard,
            ),
            blockers: vec![(21, (2, 2), Vec::new())],
        },
        CombatCase {
            name: "deathtouch_trample_double_block",
            attacker: (
                12,
                (5, 4),
                vec![KeywordAbility::Deathtouch, KeywordAbility::Trample],
                CommanderStatus::Standard,
            ),
            blockers: vec![(22, (2, 5), Vec::new()), (23, (2, 6), Vec::new())],
        },
        CombatCase {
            name: "lifelink_trample_single_block",
            attacker: (
                13,
                (6, 5),
                vec![KeywordAbility::Lifelink, KeywordAbility::Trample],
                CommanderStatus::Commander,
            ),
            blockers: vec![(24, (2, 3), Vec::new())],
        },
        CombatCase {
            name: "first_strike_deathtouch_blocker",
            attacker: (14, (4, 4), Vec::new(), CommanderStatus::Standard),
            blockers: vec![(
                25,
                (1, 1),
                vec![KeywordAbility::FirstStrike, KeywordAbility::Deathtouch],
            )],
        },
    ];

    for (idx, case) in cases.into_iter().enumerate() {
        let (att_id, att_pt, att_kw, att_cmd) = case.attacker;
        let preview_att = to_preview_creature(att_id, att_pt, &att_kw, att_cmd);
        let preview_blockers: Vec<CombatPreviewCreature> = case
            .blockers
            .iter()
            .map(|(bid, bpt, bkw)| to_preview_creature(*bid, *bpt, bkw, CommanderStatus::Standard))
            .collect();

        let preview = preview_combat_outcome(&preview_att, &preview_blockers);

        let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2])
            .expect("combat preview engine setup must succeed");
        engine.register_card_in_zone(
            build_object_meta(CardSpec {
                id: att_id,
                def: case.name,
                name: case.name,
                owner: p1,
                kind: CardKind::Creature,
                timing: SpellTiming::Sorcery,
                mana_cost: ManaCost::default(),
                mana_production: Vec::new(),
                power_toughness: Some(att_pt),
                keywords: att_kw,
                commander_status: att_cmd,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Battlefield,
            None,
        );
        for (bid, bpt, bkw) in &case.blockers {
            engine.register_card_in_zone(
                build_object_meta(CardSpec {
                    id: *bid,
                    def: "blocker",
                    name: "Blocker",
                    owner: p2,
                    kind: CardKind::Creature,
                    timing: SpellTiming::Sorcery,
                    mana_cost: ManaCost::default(),
                    mana_production: Vec::new(),
                    power_toughness: Some(*bpt),
                    keywords: bkw.clone(),
                    commander_status: CommanderStatus::Standard,
                    target_requirement: TargetRequirement::None,
                    spell_effect: None,
                    summoning_sickness: SummoningSickness::Ready,
                }),
                ZoneKind::Battlefield,
                None,
            );
        }

        let p1_life_before = engine.state.game.players[&p1].life;
        let p2_life_before = engine.state.game.players[&p2].life;
        advance_to_phase(
            &mut engine,
            Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
        );
        let _ = engine.apply_action(
            p1,
            GameAction::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(att_id),
                    defender: p2,
                }],
            },
        );
        advance_to_phase(
            &mut engine,
            Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers),
        );
        if !case.blockers.is_empty() {
            let decls = case
                .blockers
                .iter()
                .map(|(bid, _, _)| BlockerDeclaration {
                    blocker: ObjectId(*bid),
                    attacker: ObjectId(att_id),
                })
                .collect();
            let _ = engine.apply_action(
                p2,
                GameAction::DeclareBlockers {
                    declarations: decls,
                },
            );
        }
        advance_to_phase(
            &mut engine,
            Phase::Combat(ef_mtg_rules::CombatStep::CombatDamage),
        );

        let p2_loss =
            u32::try_from(p2_life_before - engine.state.game.players[&p2].life).unwrap_or(0);
        let p1_gain =
            u32::try_from(engine.state.game.players[&p1].life - p1_life_before).unwrap_or(0);
        let cmd_dmg = engine
            .state
            .game
            .commander_tracker
            .combat_damage_dealt(p2, ObjectId(att_id));

        let mut all_ids = vec![ObjectId(att_id)];
        all_ids.extend(case.blockers.iter().map(|(bid, _, _)| ObjectId(*bid)));
        let mut actual_dead: Vec<ObjectId> = all_ids
            .into_iter()
            .filter(|id| !engine.state.game.permanents.contains_key(id))
            .collect();
        actual_dead.sort();

        let mut preview_dead = preview.creatures_dying.clone();
        preview_dead.sort();

        let expected_json = json!({
            "case": case.name,
            "defending_player_damage": preview.attacker_damage_to_defending_player,
            "commander_damage_delta": preview.commander_damage_delta,
            "lifelink_gain": preview.lifelink_gain,
            "creatures_dying": preview_dead,
        });
        let actual_json = json!({
            "case": case.name,
            "defending_player_damage": p2_loss,
            "commander_damage_delta": cmd_dmg,
            "lifelink_gain": p1_gain,
            "creatures_dying": actual_dead,
        });

        push_value_diff(
            ORACLE,
            idx,
            &expected_json,
            &actual_json,
            &mut divergences,
            &mut checks,
        );
        hasher.write_u64(fnv1a_json_hash(&actual_json));
    }

    // Part B: Auto-tapper plan vs live GameEngine mana tapping & spell casting.
    struct TapCase {
        name: &'static str,
        sources: Vec<(u64, Vec<Color>, bool, SourcePriority)>,
        locks: Vec<u64>,
        cost: ManaCost,
    }

    let tap_cases = vec![
        TapCase {
            name: "mono_basic_priority",
            sources: vec![
                (
                    101,
                    vec![Color::Blue, Color::Black],
                    false,
                    SourcePriority::Dual,
                ),
                (102, vec![Color::Blue], false, SourcePriority::Basic),
                (103, vec![Color::Blue], false, SourcePriority::Utility),
            ],
            locks: Vec::new(),
            cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        },
        TapCase {
            name: "manual_lock_respected",
            sources: vec![
                (201, vec![Color::Red], false, SourcePriority::Basic),
                (202, vec![Color::Red], false, SourcePriority::Basic),
            ],
            locks: vec![201],
            cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        },
        TapCase {
            name: "multi_color_and_generic",
            sources: vec![
                (301, vec![Color::White], false, SourcePriority::Basic),
                (302, vec![Color::Green], false, SourcePriority::Basic),
                (
                    303,
                    vec![Color::White, Color::Green],
                    false,
                    SourcePriority::Dual,
                ),
                (304, vec![Color::Black], false, SourcePriority::Utility),
            ],
            locks: Vec::new(),
            cost: ManaCost::new(vec![
                ManaSymbol::Colored(Color::White),
                ManaSymbol::Colored(Color::Green),
                ManaSymbol::Generic(1),
            ]),
        },
        TapCase {
            name: "hybrid_cost_payment",
            sources: vec![
                (401, vec![Color::Blue], false, SourcePriority::Basic),
                (402, vec![Color::Red], false, SourcePriority::Basic),
            ],
            locks: Vec::new(),
            cost: ManaCost::new(vec![
                ManaSymbol::Hybrid(Color::Red, Color::Blue),
                ManaSymbol::Generic(1),
            ]),
        },
    ];

    for (idx, tcase) in tap_cases.into_iter().enumerate() {
        let step = 100 + idx;
        let specs: Vec<ManaSourceSpec> = tcase
            .sources
            .iter()
            .map(|(id, produces, colorless, prio)| ManaSourceSpec {
                object_id: ObjectId(*id),
                produces: produces.clone(),
                produces_colorless: *colorless,
                priority: *prio,
                tapped: TapState::Untapped,
            })
            .collect();
        let locks: Vec<ObjectId> = tcase.locks.iter().copied().map(ObjectId).collect();

        let plan = match auto_tap_for_cost(&specs, &tcase.cost, &locks) {
            Ok(plan) => plan,
            Err(err) => {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: format!("/auto_tap/{}", tcase.name),
                    expected: "Ok(TapPlan)".to_owned(),
                    actual: format!("Err({err})"),
                    severity: DivergenceSeverity::Error,
                });
                continue;
            }
        };

        let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2])
            .expect("auto-tap engine setup must succeed");
        for (id, produces, _, _) in &tcase.sources {
            engine.register_card_in_zone(
                build_object_meta(CardSpec {
                    id: *id,
                    def: "mana-source",
                    name: "Mana Source",
                    owner: p1,
                    kind: CardKind::Land,
                    timing: SpellTiming::Sorcery,
                    mana_cost: ManaCost::default(),
                    mana_production: produces.clone(),
                    power_toughness: None,
                    keywords: Vec::new(),
                    commander_status: CommanderStatus::Standard,
                    target_requirement: TargetRequirement::None,
                    spell_effect: None,
                    summoning_sickness: SummoningSickness::Ready,
                }),
                ZoneKind::Battlefield,
                None,
            );
        }
        let spell_id = 900 + u64::try_from(idx).unwrap_or(0);
        engine.register_card_in_zone(
            build_object_meta(CardSpec {
                id: spell_id,
                def: "test-spell",
                name: tcase.name,
                owner: p1,
                kind: CardKind::Instant,
                timing: SpellTiming::Instant,
                mana_cost: tcase.cost.clone(),
                mana_production: Vec::new(),
                power_toughness: None,
                keywords: Vec::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: Some(AbilityEffectKind::GainLife(1)),
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Hand,
            Some(p1),
        );
        advance_to_phase(&mut engine, Phase::PrecombatMain);

        // Execute exact tap plan matching required colored/hybrid/generic pips.
        let mut needed_colored: BTreeMap<Color, u32> = BTreeMap::new();
        let mut needed_hybrids = Vec::new();
        for sym in &tcase.cost.symbols {
            match *sym {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    *needed_colored.entry(c).or_insert(0) += 1;
                }
                ManaSymbol::Hybrid(a, b) => needed_hybrids.push((a, b)),
                ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => {}
            }
        }
        for &src_id in &plan.tapped_sources {
            let produces = engine.state.objects[&src_id].mana_production.clone();
            let chosen = produces
                .iter()
                .copied()
                .find(|c| needed_colored.get(c).copied().unwrap_or(0) > 0)
                .inspect(|c| {
                    if let Some(slot) = needed_colored.get_mut(c) {
                        *slot = slot.saturating_sub(1);
                    }
                })
                .or_else(|| {
                    let pos = needed_hybrids
                        .iter()
                        .position(|(a, b)| produces.contains(a) || produces.contains(b))?;
                    let (a, b) = needed_hybrids.remove(pos);
                    if produces.contains(&a) {
                        Some(a)
                    } else {
                        Some(b)
                    }
                })
                .unwrap_or(produces[0]);

            checks = checks.saturating_add(1);
            if let Err(reason) = engine.apply_action(
                p1,
                GameAction::TapForMana {
                    object_id: src_id,
                    color: chosen,
                },
            ) {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: format!("/auto_tap/{}/tap/{src_id}", tcase.name),
                    expected: "Ok".to_owned(),
                    actual: format!("Err({reason:?})"),
                    severity: DivergenceSeverity::Error,
                });
            }
        }

        // Verify manually locked sources stayed untapped.
        for &lock_id in &locks {
            push_value_diff(
                ORACLE,
                step,
                &to_value(&TapState::Untapped),
                &to_value(&engine.state.game.permanents[&lock_id].tapped_state),
                &mut divergences,
                &mut checks,
            );
        }

        // Cast the spell and assert exact leftover mana pool parity.
        checks = checks.saturating_add(1);
        let cast_res = engine.apply_action(
            p1,
            GameAction::CastSpell {
                object_id: ObjectId(spell_id),
                targets: Vec::new(),
                from_command_zone: false,
            },
        );
        if let Err(reason) = cast_res {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step,
                json_path: format!("/auto_tap/{}/cast", tcase.name),
                expected: "Ok".to_owned(),
                actual: format!("Err({reason:?})"),
                severity: DivergenceSeverity::Error,
            });
        } else {
            let leftover = engine.state.game.players[&p1].mana_pool;
            push_value_diff(
                ORACLE,
                step,
                &to_value(&plan.leftover_pool),
                &to_value(&leftover),
                &mut divergences,
                &mut checks,
            );
        }

        hasher.write_u64(fnv1a_json_hash(&to_value(&plan)));
    }

    finalize_oracle(ORACLE, checks, divergences, hasher.finish())
}

fn replay_commander_skirmish(seed: u64) -> Value {
    let mut rng = SplitMix64::new(seed);
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, seats.to_vec())
        .expect("4p commander replay setup must succeed");

    for (idx, &seat) in seats.iter().enumerate() {
        let base = u64::try_from(idx + 1).unwrap_or(1) * 100;
        engine.register_card_in_zone(
            build_object_meta(CardSpec {
                id: base + 1,
                def: "basic-forest",
                name: "Forest",
                owner: seat,
                kind: CardKind::Land,
                timing: SpellTiming::Sorcery,
                mana_cost: ManaCost::default(),
                mana_production: vec![Color::Green],
                power_toughness: None,
                keywords: Vec::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Hand,
            Some(seat),
        );
        engine.register_card_in_zone(
            build_object_meta(CardSpec {
                id: base + 2,
                def: "commander-unit",
                name: "Commander Unit",
                owner: seat,
                kind: CardKind::Creature,
                timing: SpellTiming::Sorcery,
                mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]),
                mana_production: Vec::new(),
                power_toughness: Some((2 + i32::try_from(idx).unwrap_or(0), 3)),
                keywords: Vec::new(),
                commander_status: CommanderStatus::Commander,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Sick,
            }),
            ZoneKind::Command,
            None,
        );
    }

    advance_to_phase(&mut engine, Phase::PrecombatMain);
    for _ in 0..16 {
        let active = engine.state.game.priority.holder().unwrap_or(PlayerId(1));
        let legal: Vec<_> = engine
            .legal_actions(active)
            .into_iter()
            .filter(|opt| !matches!(opt.action, GameAction::Concede))
            .collect();
        if legal.is_empty() {
            let _ = engine.advance_phase();
            continue;
        }
        let chosen = legal[rng.next_usize(legal.len())].action.clone();
        if matches!(chosen, GameAction::PassPriority) {
            let _ = engine.advance_phase();
        } else if engine.explain_action_legality(active, &chosen) == ActionLegality::Legal {
            let _ = engine.apply_action(active, chosen);
        }
    }
    to_value(&engine.state)
}

fn replay_roguelike_and_currency(seed: u64) -> Value {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mode = ExpeditionMode::co_op(seats.clone(), PlayerId(1)).expect("4p co-op mode valid");
    let protocol =
        ThresholdProtocol::new(u8::try_from(seed % 9).unwrap_or(0)).expect("protocol in 0..=8");
    let eq_catalog = vec![DivergentEquation {
        id: "eq-hunt-elation".to_owned(),
        name: "Starlight Gambit".to_owned(),
        tier: EquationTier::TwoStar,
        primary_path: HsrPath::Hunt,
        primary_required: 2,
        secondary_path: HsrPath::Elation,
        secondary_required: 1,
        effect_summary: "Bonus follow-up strike".to_owned(),
    }];

    let mut run = RoguelikeRunState::new(seed, mode, protocol, 100, eq_catalog)
        .expect("roguelike run init must succeed");
    let _ = run.add_blessing(
        PlayerId(1),
        Blessing {
            id: "bl-hunt-1".to_owned(),
            name: "Celestial Arrow".to_owned(),
            path: HsrPath::Hunt,
            tier: BlessingTier::TwoStar,
            enhancement: BlessingEnhancement::Enhanced,
            summary: "Advance action".to_owned(),
        },
    );
    let _ = run.add_blessing(
        PlayerId(2),
        Blessing {
            id: "bl-elation-1".to_owned(),
            name: "Champagne Grin".to_owned(),
            path: HsrPath::Elation,
            tier: BlessingTier::OneStar,
            enhancement: BlessingEnhancement::Base,
            summary: "Aftertaste spark".to_owned(),
        },
    );
    run.add_curio(Curio {
        id: "curio-dice".to_owned(),
        name: "Golden Die".to_owned(),
        kind: CurioKind::Weighted {
            target_path: HsrPath::Hunt,
        },
        summary: "Bias Hunt blessings".to_owned(),
    });
    run.add_boon(GoldenBloodBoon {
        id: "boon-dawn".to_owned(),
        name: "Dawn Lantern".to_owned(),
        day_bonus: "+10% atk".to_owned(),
        night_bonus: "+15% break".to_owned(),
        active_phase: ef_roguelike_core::DayNightPhase::Day,
    });
    let _ = run.advance_day_night_cycle();

    let next_candidates = run.map.planes[0][0].next.clone();
    if let Some(&first_next) = next_candidates.first() {
        let _ = run.move_to_node(first_next);
    }

    let mut ledger = CoOpRaidLedger::new(seats, 25, seed).expect("coop ledger init must succeed");
    let _ = ledger.apply_investment_strategy(
        PlayerId(1),
        InvestmentStrategy::CoOpSyndicate {
            transfer_bonus_gold: 3,
        },
    );
    let _ = ledger.apply_investment_strategy(
        PlayerId(2),
        InvestmentStrategy::CompoundDividend {
            bonus_interest_cap: 2,
        },
    );
    if let Ok(seat1) = ledger.seat_mut(PlayerId(1)) {
        let _ = seat1.wallet.settle_round_income(RoundOutcome::Victory);
        let _ = seat1.wallet.buy_xp();
    }
    if let Ok(seat2) = ledger.seat_mut(PlayerId(2)) {
        let _ = seat2.wallet.settle_round_income(RoundOutcome::Defeat);
    }
    let _ = ledger.transfer_gold(PlayerId(1), PlayerId(3), 5, 20);

    json!({
        "roguelike_save": run.extract_save_file(),
        "roguelike_node": run.current_node,
        "roguelike_phase": run.day_night_phase,
        "currency_ledger": ledger,
    })
}

/// Oracle 5: Cross-seed deterministic replay across Commander, Roguelike+CurrencyWars, and Penacony Draft.
#[must_use]
pub fn run_cross_seed_replay_oracle(seed: u64) -> OracleResult {
    const ORACLE: &str = "cross_seed_replay";
    let mut divergences = Vec::new();
    let mut checks = 0usize;
    let mut hasher = Fnv1a::new();

    // 1. Commander skirmish replay.
    let cmd_a = replay_commander_skirmish(seed);
    let cmd_b = replay_commander_skirmish(seed);
    push_value_diff(ORACLE, 0, &cmd_a, &cmd_b, &mut divergences, &mut checks);
    hasher.write_u64(fnv1a_json_hash(&cmd_a));

    // 2. Roguelike + Currency Wars replay.
    let rogue_a = replay_roguelike_and_currency(seed);
    let rogue_b = replay_roguelike_and_currency(seed);
    push_value_diff(ORACLE, 1, &rogue_a, &rogue_b, &mut divergences, &mut checks);
    hasher.write_u64(fnv1a_json_hash(&rogue_a));

    // 3. 4-player Penacony Commander Draft replay.
    match (
        simulate_penacony_draft(seed),
        simulate_penacony_draft(seed),
        simulate_penacony_draft(seed.wrapping_add(1)),
    ) {
        (Ok(draft_a), Ok(draft_b), Ok(draft_other)) => {
            let val_a = to_value(&draft_a);
            let val_b = to_value(&draft_b);
            push_value_diff(ORACLE, 2, &val_a, &val_b, &mut divergences, &mut checks);
            checks = checks.saturating_add(1);
            if draft_a.draft_hash != draft_b.draft_hash {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step: 2,
                    json_path: "/draft_hash".to_owned(),
                    expected: format!("{:#018x}", draft_a.draft_hash),
                    actual: format!("{:#018x}", draft_b.draft_hash),
                    severity: DivergenceSeverity::Error,
                });
            }
            checks = checks.saturating_add(1);
            if draft_a.draft_hash == draft_other.draft_hash {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step: 3,
                    json_path: "/draft_hash_seed_sensitivity".to_owned(),
                    expected: "distinct hashes for seed vs seed+1".to_owned(),
                    actual: format!("{:#018x}", draft_a.draft_hash),
                    severity: DivergenceSeverity::Error,
                });
            }
            hasher.write_u64(draft_a.draft_hash);
        }
        (a, b, c) => {
            divergences.push(StateDivergence {
                oracle: ORACLE.to_owned(),
                step: 2,
                json_path: "/simulate_penacony_draft".to_owned(),
                expected: "Ok(DraftPodReport)".to_owned(),
                actual: format!("a={:?}, b={:?}, c={:?}", a.err(), b.err(), c.err()),
                severity: DivergenceSeverity::Error,
            });
        }
    }

    finalize_oracle(ORACLE, checks, divergences, hasher.finish())
}
