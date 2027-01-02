//! Bridge compiling Oracle card text through `ef-oracle-ability-synthesizer` IR
//! and executing synthesized `AtomicEffect` / `KeywordAbility` nodes conservatively
//! inside the live corpus executor when existing ad-hoc handlers do not fire.
//!
//! Zero hardcoded card names and zero per-test shortcuts; every rule executes
//! purely from synthesized Comprehensive Rules IR structures.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::state::{CounterKind, PermanentState, TapState};
use ef_mtg_rules::{
    CardDefId, GameState, KeywordAbility as RulesKeyword, ObjectId, PlayerId, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompiledAbilityIr, EffectAmount, KeywordAbility as SynthKeyword, OracleCardInput,
    TapAction, WipeAction, extract_effects_from_text, synthesize_card_ir,
};

/// Upper bound on tokens materialized by a single synthesized `CreateTokens` effect.
const MAX_SYNTH_TOKENS_PER_EFFECT: usize = 64;

/// Upper bound on cards moved by a single synthesized draw/discard/mill effect.
const MAX_SYNTH_CARDS_PER_EFFECT: usize = 64;

/// Mutable execution context borrowed from the live corpus executor.
pub struct SynthExecCtx<'a> {
    /// Next unique object ID counter.
    pub next_oid: &'a mut u64,
    /// Authoritative rules-engine state.
    pub state: &'a mut GameState,
    /// Object ID to printed card/token name map.
    pub obj_names: &'a mut BTreeMap<ObjectId, String>,
    /// Object ID to original owner map.
    pub obj_owners: &'a mut BTreeMap<ObjectId, PlayerId>,
    /// Set of token object IDs (CR 704.5d).
    pub obj_is_token: &'a mut BTreeSet<ObjectId>,
    /// Object ID to core rules keyword set.
    pub obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<RulesKeyword>>,
    /// Object ID to normalized lowercase keyword name set.
    pub obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    /// Object ID to extended combat keyword bitset.
    pub obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
}

/// Resolution-time controller and target bindings for synthesized IR execution.
#[derive(Debug, Clone, Copy)]
pub struct SynthTargetParams<'a> {
    /// Controller of the resolving spell or ability.
    pub controller: PlayerId,
    /// Primary opposing player (default target when unspecified).
    pub opp: PlayerId,
    /// All active players in seat order.
    pub players: &'a [PlayerId],
    /// Source permanent object ID, if any.
    pub source_oid: Option<ObjectId>,
    /// Explicit target player supplied by the test script, if any.
    pub target_player: Option<PlayerId>,
    /// Explicit target permanent supplied by the test script, if any.
    pub target_perm: Option<ObjectId>,
    /// Explicit `X` value supplied by the test script, if any.
    pub x_value: Option<u32>,
}

/// Compact deterministic state fingerprint used to detect whether an existing
/// ad-hoc handler already mutated game state before running synthesized IR fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthStateFingerprint {
    lives: Vec<(PlayerId, i32)>,
    zone_counts: Vec<(ZoneId, usize)>,
    perm_count: usize,
    total_marked_damage: u32,
    total_counters: u32,
    tapped_count: usize,
    stat_sum: i64,
}

/// Captures a deterministic snapshot fingerprint of mutable game state.
#[must_use]
pub fn state_fingerprint(state: &GameState) -> SynthStateFingerprint {
    let lives: Vec<(PlayerId, i32)> = state.players.iter().map(|(&p, ps)| (p, ps.life)).collect();
    let zone_counts: Vec<(ZoneId, usize)> =
        state.zones.iter().map(|(&z, c)| (z, c.len())).collect();
    let perm_count = state.permanents.len();
    let mut total_marked_damage = 0u32;
    let mut total_counters = 0u32;
    let mut tapped_count = 0usize;
    let mut stat_sum = 0i64;
    for perm in state.permanents.values() {
        total_marked_damage = total_marked_damage.saturating_add(perm.marked_damage);
        for &cnt in perm.counters.values() {
            total_counters = total_counters.saturating_add(cnt);
        }
        if perm.tapped_state == TapState::Tapped {
            tapped_count += 1;
        }
        stat_sum = stat_sum
            .saturating_add(i64::from(perm.power))
            .saturating_add(i64::from(perm.toughness));
    }
    SynthStateFingerprint {
        lives,
        zone_counts,
        perm_count,
        total_marked_damage,
        total_counters,
        tapped_count,
        stat_sum,
    }
}

/// Compiles card metadata into structured [`CompiledAbilityIr`].
#[must_use]
pub fn compile_card_ir(
    name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
) -> CompiledAbilityIr {
    let input = OracleCardInput::new(name, type_line, oracle_text).with_mana_cost(mana_cost);
    synthesize_card_ir(&input)
}

/// Merges synthesized keywords from `oracle_text` into executor keyword collections,
/// returning how many new keyword entries were added.
pub fn merge_synthesized_keywords(
    oracle_text: &str,
    keywords: &mut Vec<RulesKeyword>,
    keyword_names: &mut BTreeSet<String>,
    ext_keywords: &mut ExtendedCombatKeywords,
) -> usize {
    if oracle_text.trim().is_empty() {
        return 0;
    }
    let ir = compile_card_ir("", "", "", oracle_text);
    let mut added = 0usize;
    for kw in &ir.keywords {
        let (rules_kw, key_name, ext_flag) = map_synth_keyword(kw);
        if let Some(rk) = rules_kw
            && !keywords.contains(&rk)
        {
            keywords.push(rk);
            added += 1;
        }
        if let Some(name) = key_name
            && keyword_names.insert(name)
        {
            added += 1;
        }
        if let Some(flag) = ext_flag {
            let next = ext_keywords.union(flag);
            if next != *ext_keywords {
                *ext_keywords = next;
                added += 1;
            }
        }
    }
    added
}

fn map_synth_keyword(
    kw: &SynthKeyword,
) -> (
    Option<RulesKeyword>,
    Option<String>,
    Option<ExtendedCombatKeywords>,
) {
    match kw {
        SynthKeyword::Flying => (Some(RulesKeyword::Flying), Some("flying".to_owned()), None),
        SynthKeyword::FirstStrike => (
            Some(RulesKeyword::FirstStrike),
            Some("firststrike".to_owned()),
            None,
        ),
        SynthKeyword::DoubleStrike => (
            None,
            Some("doublestrike".to_owned()),
            Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
        ),
        SynthKeyword::Deathtouch => (
            Some(RulesKeyword::Deathtouch),
            Some("deathtouch".to_owned()),
            None,
        ),
        SynthKeyword::Lifelink => (
            Some(RulesKeyword::Lifelink),
            Some("lifelink".to_owned()),
            None,
        ),
        SynthKeyword::Trample => (
            Some(RulesKeyword::Trample),
            Some("trample".to_owned()),
            None,
        ),
        SynthKeyword::Vigilance => (
            Some(RulesKeyword::Vigilance),
            Some("vigilance".to_owned()),
            None,
        ),
        SynthKeyword::Haste => (Some(RulesKeyword::Haste), Some("haste".to_owned()), None),
        SynthKeyword::Reach => (Some(RulesKeyword::Reach), Some("reach".to_owned()), None),
        SynthKeyword::Menace => (Some(RulesKeyword::Menace), Some("menace".to_owned()), None),
        SynthKeyword::Indestructible => (
            None,
            Some("indestructible".to_owned()),
            Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
        ),
        SynthKeyword::Hexproof => (None, Some("hexproof".to_owned()), None),
        SynthKeyword::HexproofFrom(_) => (None, Some("hexproof".to_owned()), None),
        SynthKeyword::Shroud => (None, Some("shroud".to_owned()), None),
        SynthKeyword::Flash => (None, Some("flash".to_owned()), None),
        SynthKeyword::Defender => (
            Some(RulesKeyword::Defender),
            Some("defender".to_owned()),
            None,
        ),
        SynthKeyword::Ward(_) => (None, Some("ward".to_owned()), None),
        SynthKeyword::ProtectionFrom(_) => (None, Some("protection".to_owned()), None),
        other => (None, Some(other.mechanic_key().replace('_', "")), None),
    }
}

fn is_flicker_text(norm: &str) -> bool {
    norm.contains("return it to the battlefield")
        || norm.contains("return that card to the battlefield")
        || norm.contains("return that permanent to the battlefield")
}

/// Compiles a card via `synthesize_card_ir` and executes synthesized `spell_effects`,
/// returning the count of effects that modified game state.
pub fn execute_spell_ir_fallback(
    name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if oracle_text.trim().is_empty() {
        return 0;
    }
    let norm_oracle = oracle_text.to_ascii_lowercase();
    let is_flicker = is_flicker_text(&norm_oracle);
    let ir = compile_card_ir(name, mana_cost, type_line, oracle_text);
    let mut applied = 0usize;
    for effect in &ir.spell_effects {
        if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
            continue;
        }
        if execute_atomic_effect(effect, params, ctx) {
            applied += 1;
        }
    }
    applied
}

/// Extracts synthesized [`AtomicEffect`]s from a triggered ability clause and executes
/// them conservatively, returning the count of effects that modified game state.
pub fn execute_trigger_ir_fallback(
    clause_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if clause_text.trim().is_empty() {
        return 0;
    }
    let norm_clause = clause_text.to_ascii_lowercase();
    let is_flicker = is_flicker_text(&norm_clause);
    let effects = extract_effects_from_text(clause_text);
    let mut applied = 0usize;
    for effect in &effects {
        if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
            continue;
        }
        if execute_atomic_effect(effect, params, ctx) {
            applied += 1;
        }
    }
    applied
}

/// Extracts synthesized [`AtomicEffect`]s from an activated ability text (`cost: effect`)
/// and executes them, returning the count of effects that modified game state.
pub fn execute_activated_ir_fallback(
    ability_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    let trimmed = ability_text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let effect_part = trimmed
        .split_once(':')
        .map_or(trimmed, |(_, rhs)| rhs.trim());
    let norm_eff = effect_part.to_ascii_lowercase();
    let is_flicker = is_flicker_text(&norm_eff);
    let effects = extract_effects_from_text(effect_part);
    let mut applied = 0usize;
    for effect in &effects {
        if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
            continue;
        }
        if execute_atomic_effect(effect, params, ctx) {
            applied += 1;
        }
    }
    applied
}

/// Executes a single synthesized [`AtomicEffect`] node against `ctx`.
///
/// Returns `true` when game state was actually updated.
pub fn execute_atomic_effect(
    effect: &AtomicEffect,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> bool {
    match effect {
        AtomicEffect::CreateTokens {
            count,
            power,
            toughness,
            name_or_types,
        } => {
            let n = resolve_amount(count, params.x_value)
                .map_or(0, |v| (v as usize).min(MAX_SYNTH_TOKENS_PER_EFFECT));
            if n == 0 {
                return false;
            }
            let pwr = power.unwrap_or(1);
            let tgh = toughness.unwrap_or(1);
            let label = normalize_token_label(name_or_types);
            let is_creature = power.is_some() || toughness.is_some() || !label.is_empty();
            for _ in 0..n {
                let oid = ObjectId(*ctx.next_oid);
                *ctx.next_oid = ctx.next_oid.saturating_add(1);
                let _ = ctx.obj_names.insert(oid, label.clone());
                let _ = ctx.obj_owners.insert(oid, params.controller);
                let _ = ctx.obj_is_token.insert(oid);
                let _ = ctx.obj_keywords.entry(oid).or_default();
                let _ = ctx.obj_keyword_names.entry(oid).or_default();
                let _ = ctx.obj_ext_keywords.entry(oid).or_default();
                ensure_zone_entry(ctx.state, ZoneKind::Battlefield, Some(params.controller))
                    .push_top(oid);
                let _ = ctx.state.permanents.insert(
                    oid,
                    PermanentState {
                        object_id: oid,
                        card_def_id: CardDefId::new(&label),
                        controller: params.controller,
                        owner: params.controller,
                        tapped_state: TapState::Untapped,
                        counters: BTreeMap::new(),
                        power: pwr,
                        toughness: tgh,
                        marked_damage: 0,
                        is_creature,
                    },
                );
            }
            true
        }
        AtomicEffect::DrawCards { count, target } => {
            let n = resolve_amount(count, params.x_value)
                .map_or(0, |v| (v as usize).min(MAX_SYNTH_CARDS_PER_EFFECT));
            if n == 0 {
                return false;
            }
            let drawer = resolve_target_player(target, params);
            let lib_id = zone_key_id(ZoneKind::Library, Some(drawer));
            let mut moved = 0usize;
            for _ in 0..n {
                if let Some(card) = ctx
                    .state
                    .zones
                    .get_mut(&lib_id)
                    .and_then(ZoneContents::pop_top)
                {
                    ensure_zone_entry(ctx.state, ZoneKind::Hand, Some(drawer)).push_top(card);
                    moved += 1;
                }
            }
            moved > 0
        }
        AtomicEffect::DiscardCards { count, target } => {
            let n = resolve_amount(count, params.x_value)
                .map_or(0, |v| (v as usize).min(MAX_SYNTH_CARDS_PER_EFFECT));
            if n == 0 {
                return false;
            }
            let discarder = resolve_target_player(target, params);
            let hand_id = zone_key_id(ZoneKind::Hand, Some(discarder));
            let mut moved = 0usize;
            for _ in 0..n {
                if let Some(card) = ctx
                    .state
                    .zones
                    .get_mut(&hand_id)
                    .and_then(ZoneContents::pop_top)
                {
                    ensure_zone_entry(ctx.state, ZoneKind::Graveyard, Some(discarder))
                        .push_top(card);
                    moved += 1;
                }
            }
            moved > 0
        }
        AtomicEffect::Mill { count, target } => {
            let n = resolve_amount(count, params.x_value)
                .map_or(0, |v| (v as usize).min(MAX_SYNTH_CARDS_PER_EFFECT));
            if n == 0 {
                return false;
            }
            let miller = resolve_target_player(target, params);
            let lib_id = zone_key_id(ZoneKind::Library, Some(miller));
            let mut moved = 0usize;
            for _ in 0..n {
                if let Some(card) = ctx
                    .state
                    .zones
                    .get_mut(&lib_id)
                    .and_then(ZoneContents::pop_top)
                {
                    ensure_zone_entry(ctx.state, ZoneKind::Graveyard, Some(miller)).push_top(card);
                    moved += 1;
                }
            }
            moved > 0
        }
        AtomicEffect::GainLife { amount, target } => {
            let Some(amt) = resolve_amount(amount, params.x_value) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let p = resolve_target_player(target, params);
            if let Some(ps) = ctx.state.players.get_mut(&p) {
                ps.life = ps.life.saturating_add(amt_i);
                return true;
            }
            false
        }
        AtomicEffect::LoseLife { amount, target } => {
            let Some(amt) = resolve_amount(amount, params.x_value) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let norm = target.to_ascii_lowercase();
            if norm.contains("each opponent") {
                let mut hit = false;
                for &p in params.players {
                    if p != params.controller
                        && let Some(ps) = ctx.state.players.get_mut(&p)
                    {
                        ps.life = ps.life.saturating_sub(amt_i);
                        hit = true;
                    }
                }
                return hit;
            }
            let p = resolve_target_player(target, params);
            if let Some(ps) = ctx.state.players.get_mut(&p) {
                ps.life = ps.life.saturating_sub(amt_i);
                return true;
            }
            false
        }
        AtomicEffect::DealDamage { amount, target } => {
            let Some(amt) = resolve_amount(amount, params.x_value) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let norm = target.to_ascii_lowercase();
            if norm.contains("each opponent") {
                let mut hit = false;
                for &p in params.players {
                    if p != params.controller
                        && let Some(ps) = ctx.state.players.get_mut(&p)
                    {
                        ps.life = ps.life.saturating_sub(amt_i);
                        hit = true;
                    }
                }
                return hit;
            }
            if let Some(toid) = params.target_perm
                && let Some(perm) = ctx.state.permanents.get_mut(&toid)
            {
                perm.marked_damage = perm.marked_damage.saturating_add(amt);
                return true;
            }
            let p = resolve_target_player(target, params);
            if let Some(ps) = ctx.state.players.get_mut(&p) {
                ps.life = ps.life.saturating_sub(amt_i);
                return true;
            }
            false
        }
        AtomicEffect::DestroyTarget { .. } => {
            let Some(toid) = params.target_perm else {
                return false;
            };
            if ctx
                .obj_ext_keywords
                .get(&toid)
                .is_some_and(|k| k.is_indestructible())
            {
                return false;
            }
            move_perm_to_dest(ctx.state, toid, ZoneKind::Graveyard)
        }
        AtomicEffect::ExileTarget { .. } => {
            let Some(toid) = params.target_perm else {
                return false;
            };
            move_perm_to_dest(ctx.state, toid, ZoneKind::Exile)
        }
        AtomicEffect::BounceToHand { .. } => {
            let Some(toid) = params.target_perm else {
                return false;
            };
            move_perm_to_dest(ctx.state, toid, ZoneKind::Hand)
        }
        AtomicEffect::PutCounters {
            count,
            counter_type,
            target,
        } => {
            let Some(amt) = resolve_amount(count, params.x_value) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let Some(kind) = parse_synth_counter_kind(counter_type) else {
                return false;
            };
            let norm = target.to_ascii_lowercase();
            let dst = if norm.contains("this") || norm.contains("it ") {
                params.source_oid.or(params.target_perm)
            } else {
                params.target_perm.or(params.source_oid)
            };
            if let Some(oid) = dst
                && let Some(perm) = ctx.state.permanents.get_mut(&oid)
            {
                let entry = perm.counters.entry(kind).or_insert(0);
                *entry = entry.saturating_add(amt);
                return true;
            }
            false
        }
        AtomicEffect::TapOrUntap { action, .. } => {
            let Some(toid) = params.target_perm else {
                return false;
            };
            let Some(perm) = ctx.state.permanents.get_mut(&toid) else {
                return false;
            };
            let next_state = match action {
                TapAction::Tap => TapState::Tapped,
                TapAction::Untap => TapState::Untapped,
                TapAction::TapOrUntap => {
                    if perm.tapped_state == TapState::Tapped {
                        TapState::Untapped
                    } else {
                        TapState::Tapped
                    }
                }
            };
            if perm.tapped_state == next_state {
                return false;
            }
            perm.tapped_state = next_state;
            true
        }
        AtomicEffect::PumpCreature {
            power,
            toughness,
            keywords,
            ..
        } => {
            let Some(oid) = params.target_perm.or(params.source_oid) else {
                return false;
            };
            let Some(perm) = ctx.state.permanents.get_mut(&oid) else {
                return false;
            };
            if !perm.is_creature {
                return false;
            }
            perm.power = perm.power.saturating_add(*power);
            perm.toughness = perm.toughness.saturating_add(*toughness);
            for kw_raw in keywords {
                let norm = kw_raw.trim().to_ascii_lowercase();
                if !norm.is_empty() {
                    let _ = ctx
                        .obj_keyword_names
                        .entry(oid)
                        .or_default()
                        .insert(norm.replace(' ', ""));
                }
            }
            true
        }
        AtomicEffect::SacrificePermanent { filter, target } => {
            let norm = filter.to_ascii_lowercase();
            let wants_creature = norm.contains("creature");
            if !wants_creature
                || [
                    "other",
                    "non",
                    "artifact",
                    "enchantment",
                    "land",
                    "planeswalker",
                    "token",
                ]
                .iter()
                .any(|kw| norm.contains(kw))
            {
                return false;
            }
            let sac_player = resolve_target_player(target, params);
            let candidate = params
                .target_perm
                .filter(|oid| {
                    ctx.state
                        .permanents
                        .get(oid)
                        .is_some_and(|p| p.controller == sac_player && p.is_creature)
                })
                .or_else(|| {
                    ctx.state
                        .permanents
                        .values()
                        .find(|p| p.controller == sac_player && p.is_creature)
                        .map(|p| p.object_id)
                });
            let Some(oid) = candidate else {
                return false;
            };
            move_perm_to_dest(ctx.state, oid, ZoneKind::Graveyard)
        }
        AtomicEffect::BoardWipe {
            filter,
            action,
            cant_regenerate: _,
        } => {
            let norm = filter.to_ascii_lowercase();
            if !norm.contains("creature")
                || [
                    "other",
                    "non",
                    "with ",
                    "power",
                    "toughness",
                    "mana value",
                    "you don't control",
                    "opponent",
                    "token",
                    "artifact",
                    "enchantment",
                    "land",
                    "planeswalker",
                    "tapped",
                    "untapped",
                    "attacking",
                    "blocking",
                ]
                .iter()
                .any(|kw| norm.contains(kw))
            {
                return false;
            }
            let victims: Vec<ObjectId> = ctx
                .state
                .permanents
                .values()
                .filter(|p| p.is_creature)
                .filter(|p| {
                    !matches!(action, WipeAction::Destroy)
                        || !ctx
                            .obj_ext_keywords
                            .get(&p.object_id)
                            .is_some_and(|k| k.is_indestructible())
                })
                .map(|p| p.object_id)
                .collect();
            if victims.is_empty() {
                return false;
            }
            let dest = match action {
                WipeAction::Destroy => ZoneKind::Graveyard,
                WipeAction::Exile => ZoneKind::Exile,
                WipeAction::Bounce => ZoneKind::Hand,
            };
            let mut moved = false;
            for oid in victims {
                moved |= move_perm_to_dest(ctx.state, oid, dest);
            }
            moved
        }
        AtomicEffect::CounterTargetSpell { .. }
        | AtomicEffect::AddMana { .. }
        | AtomicEffect::SearchLibrary { .. }
        | AtomicEffect::Scry { .. }
        | AtomicEffect::Surveil { .. }
        | AtomicEffect::ReturnFromGraveyard { .. }
        | AtomicEffect::StartSubgame
        | AtomicEffect::BecomeMonarch
        | AtomicEffect::TakeInitiative
        | AtomicEffect::ExtraTurn { .. }
        | AtomicEffect::Regenerate { .. }
        | AtomicEffect::GrantAbility { .. }
        | AtomicEffect::LookAtTopLibrary { .. } => false,
    }
}

fn resolve_amount(amount: &EffectAmount, x_value: Option<u32>) -> Option<u32> {
    match amount {
        EffectAmount::Fixed(n) => Some(*n),
        EffectAmount::VariableX => x_value,
        EffectAmount::EachMatching(_) => None,
    }
}

fn resolve_target_player(target: &str, params: &SynthTargetParams<'_>) -> PlayerId {
    if let Some(tp) = params.target_player {
        return tp;
    }
    let norm = target.to_ascii_lowercase();
    if norm.contains("opponent")
        || norm.contains("defending")
        || (norm.contains("player") && !norm.contains("you"))
    {
        params.opp
    } else {
        params.controller
    }
}

fn parse_synth_counter_kind(raw: &str) -> Option<CounterKind> {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.contains("+1/+1") {
        Some(CounterKind::PlusOnePlusOne)
    } else if norm.contains("-1/-1") {
        Some(CounterKind::MinusOneMinusOne)
    } else if norm.contains("loyalty") {
        Some(CounterKind::Loyalty)
    } else if norm.contains("charge") {
        Some(CounterKind::Charge)
    } else if norm.contains("lore") {
        Some(CounterKind::Lore)
    } else if norm.contains("stun") {
        Some(CounterKind::Stun)
    } else if norm.contains("poison") {
        Some(CounterKind::Poison)
    } else {
        None
    }
}

fn normalize_token_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Token".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn zone_key_id(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let kind_code = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Exile => 5,
        ZoneKind::Command => 6,
        ZoneKind::Stack => 7,
    };
    let owner_code = match owner {
        Some(p) => u64::from(p.0).saturating_add(1),
        None => 0,
    };
    ZoneId((owner_code << 8) | kind_code)
}

fn ensure_zone_entry(
    state: &mut GameState,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> &mut ZoneContents {
    let zid = zone_key_id(kind, owner);
    state
        .zones
        .entry(zid)
        .or_insert_with(|| ZoneContents::new(zid, kind, owner))
}

fn move_perm_to_dest(state: &mut GameState, oid: ObjectId, dest: ZoneKind) -> bool {
    let Some(perm) = state.permanents.remove(&oid) else {
        return false;
    };
    let bf_ctrl = zone_key_id(ZoneKind::Battlefield, Some(perm.controller));
    if let Some(bf) = state.zones.get_mut(&bf_ctrl) {
        let _ = bf.remove(oid);
    }
    let bf_shared = zone_key_id(ZoneKind::Battlefield, None);
    if let Some(bf) = state.zones.get_mut(&bf_shared) {
        let _ = bf.remove(oid);
    }
    let target_owner = if dest == ZoneKind::Exile {
        None
    } else {
        Some(perm.owner)
    };
    ensure_zone_entry(state, dest, target_owner).push_top(oid);
    true
}
