//! Deterministic SplitMix64 differential fuzzer comparing direct, rewound, and reloaded states.

use std::collections::BTreeSet;

use ef_mtg_rules::{
    AbilityEffectKind, CardDefId, CardKind, Color, ColorIdentity, CommanderStatus, FormatRules,
    GameAction, GameEngine, KeywordAbility, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, Phase,
    PlayerId, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state_diff::{
    DivergenceSeverity, Fnv1a, SplitMix64, SplitMixModExt, StateDivergence, diff_json_values,
    fnv1a_json_hash,
};

/// Hard upper bound on seeds executed by [`run_differential_fuzz`].
pub const MAX_FUZZ_SEEDS: u32 = 1_024;
/// Hard upper bound on steps per seed executed by [`run_differential_fuzz`].
pub const MAX_FUZZ_STEPS_PER_SEED: u32 = 1_024;
/// Hard upper bound on divergences retained in [`DiffFuzzReport::divergences`].
pub const MAX_RECORDED_DIVERGENCES: usize = 1_024;

/// Configuration parameters for [`run_differential_fuzz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffFuzzConfig {
    /// Number of independent deterministic seeds to execute.
    pub seed_count: u32,
    /// Number of differential steps executed per seed.
    pub steps_per_seed: u32,
    /// Base seed from which per-episode seeds are derived.
    pub base_seed: u64,
}

impl Default for DiffFuzzConfig {
    fn default() -> Self {
        Self {
            seed_count: 10,
            steps_per_seed: 15,
            base_seed: 0xD1FF_F022,
        }
    }
}

/// Summary report emitted by [`run_differential_fuzz`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffFuzzReport {
    /// Total seeds executed.
    pub seeds_run: u32,
    /// Total differential steps executed across all seeds.
    pub total_steps: u64,
    /// `true` when zero divergences were detected.
    pub passed: bool,
    /// First seed that produced a divergence, if any.
    pub first_failure_seed: Option<u64>,
    /// Recorded RFC 6901 divergences, truncated to [`MAX_RECORDED_DIVERGENCES`].
    pub divergences: Vec<StateDivergence>,
    /// Deterministic FNV-1a fingerprint covering all executed seeds and steps.
    pub fuzz_hash: u64,
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value)
        .unwrap_or_else(|err| json!({ "__serialize_error": err.to_string() }))
}

struct FuzzCardSpec<'a> {
    id: u64,
    def: &'a str,
    name: &'a str,
    owner: PlayerId,
    kind: CardKind,
    mana_cost: ManaCost,
    mana_production: Vec<Color>,
    pt: Option<(i32, i32)>,
    keywords: Vec<KeywordAbility>,
    commander_status: CommanderStatus,
    target_requirement: TargetRequirement,
    spell_effect: Option<AbilityEffectKind>,
    summoning_sickness: SummoningSickness,
}

fn make_card(spec: FuzzCardSpec<'_>) -> ObjectMetadata {
    let type_str = match spec.kind {
        CardKind::Land => "Land",
        CardKind::Creature => "Creature",
        CardKind::Instant => "Instant",
        CardKind::Sorcery => "Sorcery",
        CardKind::Artifact => "Artifact",
        CardKind::Enchantment => "Enchantment",
        CardKind::Planeswalker => "Planeswalker",
    };
    let mut color_identity = spec.mana_cost.color_identity();
    for &c in &spec.mana_production {
        color_identity = color_identity.union(ColorIdentity::from_color(c));
    }
    let timing = if spec.kind == CardKind::Instant {
        SpellTiming::Instant
    } else {
        SpellTiming::Sorcery
    };
    ObjectMetadata {
        object_id: ObjectId(spec.id),
        card_def_id: CardDefId::new(spec.def),
        name: spec.name.to_owned(),
        owner: spec.owner,
        controller: spec.owner,
        kind: spec.kind,
        timing,
        mana_cost: spec.mana_cost,
        mana_production: spec.mana_production,
        power_toughness: spec.pt,
        keywords: spec.keywords.into_iter().collect::<BTreeSet<_>>(),
        commander_status: spec.commander_status,
        target_requirement: spec.target_requirement,
        spell_effect: spec.spell_effect,
        abilities: Vec::new(),
        summoning_sickness: spec.summoning_sickness,
        types: vec![type_str.to_owned()],
        color_identity,
    }
}

fn build_fuzz_engine(seed: u64) -> GameEngine {
    let mut rng = SplitMix64::new(seed);
    let players = if seed.is_multiple_of(3) {
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
    } else {
        vec![PlayerId(1), PlayerId(2)]
    };
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone())
        .expect("fuzz GameEngine setup must succeed");

    let palette = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ];
    let kw_pool = [
        KeywordAbility::Flying,
        KeywordAbility::Reach,
        KeywordAbility::FirstStrike,
        KeywordAbility::Trample,
        KeywordAbility::Deathtouch,
        KeywordAbility::Lifelink,
        KeywordAbility::Vigilance,
        KeywordAbility::Haste,
    ];

    for (idx, &seat) in players.iter().enumerate() {
        let base = u64::try_from(idx + 1).unwrap_or(1) * 100;
        let c1 = palette[rng.next_usize(palette.len())];
        let c2 = palette[rng.next_usize(palette.len())];

        // 2 lands in hand
        engine.register_card_in_zone(
            make_card(FuzzCardSpec {
                id: base + 1,
                def: "land-a",
                name: "Land A",
                owner: seat,
                kind: CardKind::Land,
                mana_cost: ManaCost::default(),
                mana_production: vec![c1],
                pt: None,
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
            make_card(FuzzCardSpec {
                id: base + 2,
                def: "land-b",
                name: "Land B",
                owner: seat,
                kind: CardKind::Land,
                mana_cost: ManaCost::default(),
                mana_production: vec![c2],
                pt: None,
                keywords: Vec::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Hand,
            Some(seat),
        );

        // 1 instant spell targeting opponent or gaining life
        let effect = match rng.next_usize(3) {
            0 => (
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(u32::try_from(1 + rng.next_usize(3)).unwrap_or(1)),
            ),
            1 => (
                TargetRequirement::None,
                AbilityEffectKind::GainLife(u32::try_from(1 + rng.next_usize(3)).unwrap_or(1)),
            ),
            _ => (TargetRequirement::None, AbilityEffectKind::DrawCards(1)),
        };
        engine.register_card_in_zone(
            make_card(FuzzCardSpec {
                id: base + 3,
                def: "fuzz-instant",
                name: "Fuzz Instant",
                owner: seat,
                kind: CardKind::Instant,
                mana_cost: ManaCost::new(vec![ManaSymbol::Colored(c1)]),
                mana_production: Vec::new(),
                pt: None,
                keywords: Vec::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: effect.0,
                spell_effect: Some(effect.1),
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Hand,
            Some(seat),
        );

        // 1 creature already on battlefield
        let kw = kw_pool[rng.next_usize(kw_pool.len())];
        let p = i32::try_from(1 + rng.next_usize(4)).unwrap_or(2);
        let t = i32::try_from(1 + rng.next_usize(4)).unwrap_or(2);
        engine.register_card_in_zone(
            make_card(FuzzCardSpec {
                id: base + 4,
                def: "fuzz-creature",
                name: "Fuzz Creature",
                owner: seat,
                kind: CardKind::Creature,
                mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
                mana_production: Vec::new(),
                pt: Some((p, t)),
                keywords: vec![kw],
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: if rng.next_usize(2) == 0 {
                    SummoningSickness::Ready
                } else {
                    SummoningSickness::Sick
                },
            }),
            ZoneKind::Battlefield,
            None,
        );

        // 1 card in library so DrawCards doesn't immediately deck out on turn 1
        engine.register_card_in_zone(
            make_card(FuzzCardSpec {
                id: base + 5,
                def: "fuzz-lib-card",
                name: "Fuzz Library Card",
                owner: seat,
                kind: CardKind::Land,
                mana_cost: ManaCost::default(),
                mana_production: vec![c1],
                pt: None,
                keywords: Vec::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Ready,
            }),
            ZoneKind::Library,
            Some(seat),
        );

        // 1 commander in command zone
        engine.register_card_in_zone(
            make_card(FuzzCardSpec {
                id: base + 6,
                def: "fuzz-commander",
                name: "Fuzz Commander",
                owner: seat,
                kind: CardKind::Creature,
                mana_cost: ManaCost::new(vec![ManaSymbol::Colored(c1)]),
                mana_production: Vec::new(),
                pt: Some((2, 3)),
                keywords: vec![KeywordAbility::Vigilance],
                commander_status: CommanderStatus::Commander,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                summoning_sickness: SummoningSickness::Sick,
            }),
            ZoneKind::Command,
            None,
        );
    }

    // Advance straight into PrecombatMain so turn-1 actions are immediately rich.
    for _ in 0..4 {
        if engine.state.game.phase == Phase::PrecombatMain {
            break;
        }
        let _ = engine.advance_phase();
    }
    engine
}

fn adversarial_illegal_action(
    rng: &mut SplitMix64,
    active: PlayerId,
    engine: &GameEngine,
) -> (PlayerId, GameAction) {
    let other_player = engine
        .state
        .game
        .players
        .keys()
        .copied()
        .find(|&p| p != active)
        .unwrap_or(PlayerId(99));

    match rng.next_usize(4) {
        0 => (
            other_player,
            GameAction::PlayLand {
                object_id: ObjectId(999_999),
            },
        ),
        1 => (
            active,
            GameAction::PlayLand {
                object_id: ObjectId(888_888),
            },
        ),
        2 => (
            active,
            GameAction::TapForMana {
                object_id: ObjectId(777_777),
                color: Color::Red,
            },
        ),
        _ => (other_player, GameAction::ResolveTopOfStack),
    }
}

/// Runs a deterministic SplitMix64 differential fuzzing campaign over `ef-mtg-rules`.
///
/// For every seed and step, compares direct execution against:
/// 1. Adversarial illegal action injection + speculative checkpoint rewind.
/// 2. Full `serde_json` save/reload round-trip.
#[must_use]
pub fn run_differential_fuzz(cfg: &DiffFuzzConfig) -> DiffFuzzReport {
    const ORACLE: &str = "differential_fuzzer";
    let eff_seeds = cfg.seed_count.min(MAX_FUZZ_SEEDS);
    let eff_steps = cfg.steps_per_seed.min(MAX_FUZZ_STEPS_PER_SEED);
    let mut divergences = Vec::new();
    let mut saw_error_divergence = false;
    let mut first_failure_seed = None;
    let mut total_steps = 0u64;
    let mut hasher = Fnv1a::new();

    for seed_idx in 0..eff_seeds {
        let seed = cfg
            .base_seed
            .wrapping_add(u64::from(seed_idx).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut rng = SplitMix64::new(seed);
        let mut direct = build_fuzz_engine(seed);
        let mut rewound = build_fuzz_engine(seed);

        hasher.write_u64(seed);

        for step_idx in 0..eff_steps {
            total_steps = total_steps.saturating_add(1);
            let step = usize::try_from(step_idx).unwrap_or(usize::MAX);
            let seed_div_before = divergences.len();

            if direct.winner().is_some() {
                break;
            }

            let active = direct
                .state
                .game
                .priority
                .holder()
                .unwrap_or_else(|| direct.state.game.turn_order.active_player());

            // 1. Inject adversarial illegal action on `rewound` and verify rejection + no mutation.
            let (bad_actor, bad_action) = adversarial_illegal_action(&mut rng, active, &rewound);
            if rewound.apply_action(bad_actor, bad_action.clone()).is_ok() {
                divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: format!("/seed/{seed:#x}/illegal_accepted"),
                    expected: "Err(IllegalityReason)".to_owned(),
                    actual: format!("Ok({bad_action:?})"),
                    severity: DivergenceSeverity::Error,
                });
            }

            // 2. Speculative checkpoint + legal action + rewind check.
            let legal: Vec<_> = direct
                .legal_actions(active)
                .into_iter()
                .filter(|opt| !matches!(opt.action, GameAction::Concede))
                .collect();

            if let Some(spec) = legal.first() {
                rewound.push_checkpoint();
                let _ = rewound.apply_action(active, spec.action.clone());
                let ok = rewound.rewind_to_last_checkpoint();
                if !ok {
                    divergences.push(StateDivergence {
                        oracle: ORACLE.to_owned(),
                        step,
                        json_path: format!("/seed/{seed:#x}/rewind_failed"),
                        expected: "true".to_owned(),
                        actual: "false".to_owned(),
                        severity: DivergenceSeverity::Error,
                    });
                }
                let direct_pre = to_value(&direct.state);
                let rewound_pre = to_value(&rewound.state);
                divergences.extend(diff_json_values(ORACLE, step, &direct_pre, &rewound_pre));
            }

            // 3. Choose deterministic legal action or advance phase.
            if legal.is_empty() {
                let _ = direct.advance_phase();
                let _ = rewound.advance_phase();
            } else {
                let chosen = legal[rng.next_usize(legal.len())].action.clone();
                if matches!(chosen, GameAction::PassPriority) && rng.next_usize(2) == 0 {
                    let _ = direct.advance_phase();
                    let _ = rewound.advance_phase();
                } else {
                    let d_res = direct.apply_action(active, chosen.clone());
                    let r_res = rewound.apply_action(active, chosen);
                    if d_res != r_res {
                        divergences.push(StateDivergence {
                            oracle: ORACLE.to_owned(),
                            step,
                            json_path: format!("/seed/{seed:#x}/action_result"),
                            expected: format!("{d_res:?}"),
                            actual: format!("{r_res:?}"),
                            severity: DivergenceSeverity::Error,
                        });
                    }
                }
            }

            // 4. Compare direct vs rewound and direct vs serde_json-reloaded state.
            let direct_val = to_value(&direct.state);
            let rewound_val = to_value(&rewound.state);
            divergences.extend(diff_json_values(ORACLE, step, &direct_val, &rewound_val));

            match serde_json::to_string(&rewound)
                .and_then(|raw| serde_json::from_str::<GameEngine>(&raw))
            {
                Ok(reloaded) => {
                    let reloaded_val = to_value(&reloaded.state);
                    divergences.extend(diff_json_values(ORACLE, step, &direct_val, &reloaded_val));
                    rewound = reloaded;
                }
                Err(err) => divergences.push(StateDivergence {
                    oracle: ORACLE.to_owned(),
                    step,
                    json_path: format!("/seed/{seed:#x}/serde_roundtrip"),
                    expected: "Ok(GameEngine)".to_owned(),
                    actual: format!("Err({err})"),
                    severity: DivergenceSeverity::Error,
                }),
            }

            hasher.write_u64(fnv1a_json_hash(&direct_val));

            if first_failure_seed.is_none() && divergences.len() > seed_div_before {
                first_failure_seed = Some(seed);
            }
            if divergences
                .iter()
                .any(|d| d.severity == DivergenceSeverity::Error)
            {
                saw_error_divergence = true;
            }
            cap_recorded_divergences(&mut divergences);
        }
    }

    let passed = !saw_error_divergence;

    DiffFuzzReport {
        seeds_run: eff_seeds,
        total_steps,
        passed,
        first_failure_seed,
        divergences,
        fuzz_hash: hasher.finish(),
    }
}

fn cap_recorded_divergences(divergences: &mut Vec<StateDivergence>) {
    if divergences.len() > MAX_RECORDED_DIVERGENCES {
        divergences.truncate(MAX_RECORDED_DIVERGENCES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_recorded_divergences_truncates_preserving_prefix() {
        let mut divs: Vec<StateDivergence> = (0..(MAX_RECORDED_DIVERGENCES + 25))
            .map(|step| StateDivergence {
                oracle: "cap_test".to_owned(),
                step,
                json_path: format!("/items/{step}"),
                expected: "a".to_owned(),
                actual: "b".to_owned(),
                severity: DivergenceSeverity::Error,
            })
            .collect();

        cap_recorded_divergences(&mut divs);
        assert_eq!(divs.len(), MAX_RECORDED_DIVERGENCES);
        assert_eq!(divs[0].step, 0);
        assert_eq!(
            divs[MAX_RECORDED_DIVERGENCES - 1].step,
            MAX_RECORDED_DIVERGENCES - 1
        );

        // No-op when already at or below the cap.
        cap_recorded_divergences(&mut divs);
        assert_eq!(divs.len(), MAX_RECORDED_DIVERGENCES);
    }
}
