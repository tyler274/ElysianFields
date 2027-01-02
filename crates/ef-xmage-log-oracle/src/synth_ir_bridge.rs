//! Bridge compiling Oracle card text through `ef-oracle-ability-synthesizer` IR
//! and executing synthesized `AtomicEffect`, `TriggerClause`, `ModalClause`,
//! `SagaChapterClause`, and `KeywordAbility` nodes conservatively inside the live
//! corpus executor when existing ad-hoc handlers do not fire.
//!
//! Zero hardcoded card names and zero per-test shortcuts; every rule executes
//! purely from synthesized Comprehensive Rules IR structures.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::mana::{Color, ManaPool, ManaUnit};
use ef_mtg_rules::state::{CounterKind, LibraryDrawState, PermanentState, TapState};
use ef_mtg_rules::{
    CardDefId, GameState, KeywordAbility as RulesKeyword, ObjectId, PlayerId, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompiledAbilityIr, CostAtom, EffectAmount, KeywordAbility as SynthKeyword,
    OracleCardInput, PredefinedTokenKind, ReplacementEffectIr, StaticEffectIr,
    StaticRestrictionKind, TapAction, TriggerEvent, WipeAction, extract_effects_from_text,
    synthesize_card_ir,
};

/// Upper bound on tokens materialized by a single synthesized `CreateTokens` effect.
const MAX_SYNTH_TOKENS_PER_EFFECT: usize = 64;

/// Upper bound on cards moved by a single synthesized draw/discard/mill effect.
const MAX_SYNTH_CARDS_PER_EFFECT: usize = 64;

/// Upper bound on mana units added from a single synthesized `AddMana` effect.
const MAX_SYNTH_MANA_PER_EFFECT: u32 = 32;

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
    /// Optional end-of-turn P/T delta rollback buffer (CR 514.2 / CR 611.2).
    /// Temporary `PumpCreature` effects fail closed when `None`.
    pub eot_pt_deltas: Option<&'a mut Vec<(ObjectId, i32, i32)>>,
}

/// Resolution-time controller and target bindings for synthesized IR execution.
#[derive(Debug, Clone, Copy)]
pub struct SynthTargetParams<'a> {
    /// Controller of the resolving spell or ability.
    pub controller: PlayerId,
    /// Primary opposing player (default opponent when unspecified).
    pub opp: PlayerId,
    /// All active players in seat order.
    pub players: &'a [PlayerId],
    /// Source permanent object ID, if any.
    pub source_oid: Option<ObjectId>,
    /// Explicit target player supplied by the test script, if any.
    pub target_player: Option<PlayerId>,
    /// Explicit target permanent supplied by the test script, if any.
    pub target_perm: Option<ObjectId>,
    /// Explicit target card name supplied by `addTarget`/`setChoice`, if any.
    pub target_card: Option<&'a str>,
}

/// Compact deterministic state fingerprint used to detect whether an existing
/// ad-hoc handler already mutated game state before running synthesized IR fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthStateFingerprint {
    lives: Vec<(PlayerId, i32)>,
    poison: Vec<(PlayerId, u32)>,
    mana_pools: Vec<(PlayerId, ManaPool)>,
    draw_states: Vec<(PlayerId, LibraryDrawState)>,
    zone_counts: Vec<(ZoneId, usize)>,
    controllers: Vec<(ObjectId, PlayerId)>,
    counters_by_kind: Vec<(ObjectId, Vec<(CounterKind, u32)>)>,
    total_marked_damage: u32,
    tapped_count: usize,
    stat_sum: i64,
    keyword_digest: u64,
}

/// Captures a deterministic snapshot fingerprint of mutable game state including
/// controllers, per-kind counters, poison counters, mana pools, library-draw state,
/// and keyword sets.
#[must_use]
pub fn state_fingerprint(
    state: &GameState,
    obj_keyword_names: &BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
) -> SynthStateFingerprint {
    let lives: Vec<(PlayerId, i32)> = state.players.iter().map(|(&p, ps)| (p, ps.life)).collect();
    let poison: Vec<(PlayerId, u32)> = state
        .players
        .iter()
        .map(|(&p, ps)| (p, ps.poison_counters))
        .collect();
    let mana_pools: Vec<(PlayerId, ManaPool)> = state
        .players
        .iter()
        .map(|(&p, ps)| (p, ps.mana_pool))
        .collect();
    let draw_states: Vec<(PlayerId, LibraryDrawState)> = state
        .players
        .iter()
        .map(|(&p, ps)| (p, ps.library_draw_state))
        .collect();
    let zone_counts: Vec<(ZoneId, usize)> =
        state.zones.iter().map(|(&z, c)| (z, c.len())).collect();
    let mut controllers = Vec::with_capacity(state.permanents.len());
    let mut counters_by_kind = Vec::with_capacity(state.permanents.len());
    let mut total_marked_damage = 0u32;
    let mut tapped_count = 0usize;
    let mut stat_sum = 0i64;
    for perm in state.permanents.values() {
        controllers.push((perm.object_id, perm.controller));
        let ck: Vec<(CounterKind, u32)> = perm.counters.iter().map(|(&k, &v)| (k, v)).collect();
        counters_by_kind.push((perm.object_id, ck));
        total_marked_damage = total_marked_damage.saturating_add(perm.marked_damage);
        if perm.tapped_state == TapState::Tapped {
            tapped_count += 1;
        }
        stat_sum = stat_sum
            .saturating_add(i64::from(perm.power))
            .saturating_add(i64::from(perm.toughness));
    }
    let mut kw_hash = 0xcbf2_9ce4_8422_2325_u64;
    for (oid, set) in obj_keyword_names {
        for byte in oid.0.to_le_bytes() {
            kw_hash = (kw_hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3_u64);
        }
        for s in set {
            for &byte in s.as_bytes() {
                kw_hash = (kw_hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3_u64);
            }
            kw_hash = (kw_hash ^ 0xff).wrapping_mul(0x0100_0000_01b3_u64);
        }
    }
    for (oid, ext) in obj_ext_keywords {
        for byte in oid.0.to_le_bytes() {
            kw_hash = (kw_hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3_u64);
        }
        kw_hash = (kw_hash ^ u64::from(ext.has_double_strike())).wrapping_mul(0x0100_0000_01b3_u64);
        kw_hash = (kw_hash ^ u64::from(ext.is_indestructible())).wrapping_mul(0x0100_0000_01b3_u64);
    }
    SynthStateFingerprint {
        lives,
        poison,
        mana_pools,
        draw_states,
        zone_counts,
        controllers,
        counters_by_kind,
        total_marked_damage,
        tapped_count,
        stat_sum,
        keyword_digest: kw_hash,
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

/// Extracts only leading static keyword lines so triggered/activated/granted keyword
/// prose (`"target creature gains flying"`) never leaks onto the source card.
fn leading_keyword_lines(oracle_text: &str) -> String {
    let mut kept = Vec::new();
    for line in oracle_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lo = trimmed.to_ascii_lowercase();
        let looks_like_sentence = lo.contains(':')
            || lo.starts_with("when ")
            || lo.starts_with("whenever ")
            || lo.starts_with("at the beginning")
            || lo.starts_with("if ")
            || lo.starts_with("as ")
            || lo.starts_with("target ")
            || lo.starts_with("choose ")
            || lo.starts_with("create ")
            || lo.starts_with("draw ")
            || lo.starts_with("destroy ")
            || lo.starts_with("exile ")
            || lo.contains(" gains ")
            || lo.contains(" gain ")
            || lo.contains(" has ")
            || lo.contains(" have ")
            || lo.contains(" gets ")
            || lo.contains(" get ")
            || lo.contains(" deals ")
            || lo.contains(" deal ");
        if looks_like_sentence {
            break;
        }
        kept.push(trimmed);
    }
    kept.join("\n")
}

/// Merges synthesized keywords from `oracle_text`'s leading keyword lines into executor
/// keyword collections, returning how many new keyword entries were added.
pub fn merge_synthesized_keywords(
    oracle_text: &str,
    keywords: &mut Vec<RulesKeyword>,
    keyword_names: &mut BTreeSet<String>,
    ext_keywords: &mut ExtendedCombatKeywords,
) -> usize {
    let head = leading_keyword_lines(oracle_text);
    if head.is_empty() {
        return 0;
    }
    let ir = compile_card_ir("", "", "", &head);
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
        SynthKeyword::Hexproof | SynthKeyword::HexproofFrom(_) => {
            (None, Some("hexproof".to_owned()), None)
        }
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

/// Returns `true` when `norm` describes an immediate flicker (exile then return
/// without a delayed step trigger such as "at the beginning of the next end step"
/// or a tapped return clause).
#[must_use]
pub fn is_immediate_flicker_text(norm: &str) -> bool {
    is_flicker_text(norm)
        && norm.contains("exile")
        && !norm.contains("next end step")
        && !norm.contains("end of turn")
        && !norm.contains("next upkeep")
        && !norm.contains("leaves the battlefield")
        && !norm.contains(" tapped")
}

/// Executes an immediate CR 400.7 flicker reset on `oid`:
/// - For tokens (CR 111.7 / CR 111.8), removes the token from the battlefield
///   and metadata maps because exiled tokens cease to exist and cannot return.
/// - For non-token permanents (CR 400.7), clears marked damage, counters, and
///   temporary `eot_pt_deltas`, untaps, and restores `controller = owner`
///   (moving battlefield zone membership when control had changed).
///
/// Returns `false` if `oid` is absent from the battlefield.
pub fn execute_immediate_flicker_ir(oid: ObjectId, ctx: &mut SynthExecCtx<'_>) -> bool {
    if ctx.obj_is_token.remove(&oid) {
        let Some(perm) = ctx.state.permanents.remove(&oid) else {
            return false;
        };
        let bf_ctrl = zone_key_id(ZoneKind::Battlefield, Some(perm.controller));
        if let Some(bf) = ctx.state.zones.get_mut(&bf_ctrl) {
            let _ = bf.remove(oid);
        }
        let bf_shared = zone_key_id(ZoneKind::Battlefield, None);
        if let Some(bf) = ctx.state.zones.get_mut(&bf_shared) {
            let _ = bf.remove(oid);
        }
        let _ = ctx.obj_names.remove(&oid);
        let _ = ctx.obj_owners.remove(&oid);
        let _ = ctx.obj_keywords.remove(&oid);
        let _ = ctx.obj_keyword_names.remove(&oid);
        let _ = ctx.obj_ext_keywords.remove(&oid);
        if let Some(deltas) = ctx.eot_pt_deltas.as_deref_mut() {
            deltas.retain(|(d_oid, _, _)| *d_oid != oid);
        }
        return true;
    }

    let (old_ctrl, owner) = {
        let Some(perm) = ctx.state.permanents.get_mut(&oid) else {
            return false;
        };
        perm.tapped_state = TapState::Untapped;
        perm.marked_damage = 0;
        perm.counters.clear();
        let old_ctrl = perm.controller;
        let owner = perm.owner;
        perm.controller = owner;
        (old_ctrl, owner)
    };
    if old_ctrl != owner {
        let bf_old = zone_key_id(ZoneKind::Battlefield, Some(old_ctrl));
        if let Some(bf) = ctx.state.zones.get_mut(&bf_old) {
            let _ = bf.remove(oid);
        }
        ensure_zone_entry(ctx.state, ZoneKind::Battlefield, Some(owner)).push_top(oid);
    }
    if let Some(deltas) = ctx.eot_pt_deltas.as_deref_mut() {
        deltas.retain(|(d_oid, _, _)| *d_oid != oid);
    }
    true
}

/// Scope of a graveyard/dies-to-exile replacement effect (CR 614.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiesExileScope {
    #[default]
    None,
    SelfOnly,
    Broad,
}

/// Summarizes synthesized replacement effects on a card for general VM inspection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplacementEffectSummary {
    pub enters_tapped: bool,
    pub enters_with_counters: Vec<(u32, CounterKind)>,
    pub dies_exile: DiesExileScope,
    pub has_damage_prevention: bool,
}

/// Extracts a fail-closed [`ReplacementEffectSummary`] from synthesized Oracle IR.
#[must_use]
pub fn inspect_replacement_effects_ir(
    name: &str,
    type_line: &str,
    oracle_text: &str,
) -> ReplacementEffectSummary {
    if oracle_text.trim().is_empty() {
        return ReplacementEffectSummary::default();
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    let dies_exile = if has_broad_dies_exile_replacement_ir(name, type_line, oracle_text) {
        DiesExileScope::Broad
    } else if has_self_dies_exile_replacement_ir(name, type_line, oracle_text) {
        DiesExileScope::SelfOnly
    } else {
        DiesExileScope::None
    };
    let mut summary = ReplacementEffectSummary {
        dies_exile,
        ..ReplacementEffectSummary::default()
    };
    for rep in &ir.replacements {
        match rep {
            ReplacementEffectIr::EntersTapped => summary.enters_tapped = true,
            ReplacementEffectIr::EntersWithCounters {
                count,
                counter_type,
            } => {
                if let Some(amt) = resolve_amount(count)
                    && amt > 0
                    && let Some(kind) = parse_synth_permanent_counter_kind(counter_type)
                {
                    summary.enters_with_counters.push((amt, kind));
                }
            }
            ReplacementEffectIr::PreventDamage { .. } => {
                summary.has_damage_prevention = true;
            }
            ReplacementEffectIr::DiesExileInstead { .. }
            | ReplacementEffectIr::WouldReplace { .. } => {}
        }
    }
    summary
}

fn has_unmodeled_condition(norm: &str) -> bool {
    norm.starts_with("if ")
        || norm.starts_with("unless ")
        || norm.starts_with("may ")
        || norm.contains(" if ")
        || norm.contains(" unless ")
        || norm.contains(" may ")
        || norm.contains("you may")
        || norm.contains("otherwise")
}

fn is_effect_supported(effect: &AtomicEffect) -> bool {
    match effect {
        AtomicEffect::CreateTokens { .. }
        | AtomicEffect::CreatePredefinedToken { .. }
        | AtomicEffect::Investigate { .. }
        | AtomicEffect::DrawCards { .. }
        | AtomicEffect::DiscardCards { .. }
        | AtomicEffect::Mill { .. }
        | AtomicEffect::GainLife { .. }
        | AtomicEffect::LoseLife { .. }
        | AtomicEffect::DealDamage { .. }
        | AtomicEffect::DestroyTarget { .. }
        | AtomicEffect::ExileTarget { .. }
        | AtomicEffect::BounceToHand { .. }
        | AtomicEffect::ReturnFromGraveyard { .. }
        | AtomicEffect::AddMana { .. }
        | AtomicEffect::GrantAbility { .. }
        | AtomicEffect::PutCounters { .. }
        | AtomicEffect::RemoveCounters { .. }
        | AtomicEffect::Proliferate
        | AtomicEffect::Populate
        | AtomicEffect::TapOrUntap { .. }
        | AtomicEffect::PumpCreature { .. }
        | AtomicEffect::SetBasePt { .. }
        | AtomicEffect::SacrificePermanent { .. }
        | AtomicEffect::BoardWipe { .. }
        | AtomicEffect::GainControl {
            until_end_of_turn: false,
            ..
        }
        | AtomicEffect::Fight { .. }
        | AtomicEffect::FlickerExileReturn {
            delayed_end_step: false,
            ..
        }
        | AtomicEffect::MoveZone { .. } => true,
        AtomicEffect::CounterTargetSpell { .. }
        | AtomicEffect::SearchLibrary { .. }
        | AtomicEffect::Scry { .. }
        | AtomicEffect::Surveil { .. }
        | AtomicEffect::StartSubgame
        | AtomicEffect::BecomeMonarch
        | AtomicEffect::TakeInitiative
        | AtomicEffect::ExtraTurn { .. }
        | AtomicEffect::Regenerate { .. }
        | AtomicEffect::LookAtTopLibrary { .. }
        | AtomicEffect::GainControl {
            until_end_of_turn: true,
            ..
        }
        | AtomicEffect::FlickerExileReturn {
            delayed_end_step: true,
            ..
        }
        | AtomicEffect::CopyObject { .. }
        | AtomicEffect::DamagePrevent { .. }
        | AtomicEffect::Transform { .. }
        | AtomicEffect::Attach { .. }
        | AtomicEffect::PlayFromExile { .. }
        | AtomicEffect::PhaseOut { .. }
        | AtomicEffect::Goad { .. }
        | AtomicEffect::ChooseColor
        | AtomicEffect::ChooseCreatureType
        | AtomicEffect::Conditional { .. } => false,
    }
}

/// Returns `true` when `event` is a structured (non-`Custom`) trigger event
/// dispatched by [`execute_ir_triggers_for_event`].
#[must_use]
pub const fn trigger_event_supported(event: &TriggerEvent) -> bool {
    match event {
        TriggerEvent::EntersBattlefield
        | TriggerEvent::Dies
        | TriggerEvent::Attacks
        | TriggerEvent::DealsCombatDamage
        | TriggerEvent::Upkeep
        | TriggerEvent::EndStep
        | TriggerEvent::CastSpell
        | TriggerEvent::Landfall
        | TriggerEvent::DrawCard
        | TriggerEvent::LeavesBattlefield
        | TriggerEvent::Blocks
        | TriggerEvent::BecomesBlocked
        | TriggerEvent::BecomesTapped
        | TriggerEvent::BecomesUntapped
        | TriggerEvent::GainsLife
        | TriggerEvent::LosesLife
        | TriggerEvent::DiscardsCard
        | TriggerEvent::SacrificesPermanent
        | TriggerEvent::CounterPlaced
        | TriggerEvent::SpellTargeted
        | TriggerEvent::BeginningOfCombat
        | TriggerEvent::BeginningOfDrawStep
        | TriggerEvent::EntersGraveyardFromAnywhere
        | TriggerEvent::LeavesGraveyard => true,
        TriggerEvent::Custom(_) => false,
    }
}

/// Returns `true` iff every [`CostAtom`] represents a free/zero activation cost
/// requiring no unpaid mana, tap, sacrifice, discard, life, exile, mill, or
/// counter payment (CR 602.2b).
#[must_use]
pub fn has_only_zero_cost_atoms(costs: &[CostAtom]) -> bool {
    costs.iter().all(|c| match c {
        CostAtom::Mana(m) => {
            let trimmed = m.trim();
            trimmed.is_empty() || trimmed == "0" || trimmed == "{0}"
        }
        CostAtom::Discard(0)
        | CostAtom::PayLife(0)
        | CostAtom::Loyalty(0)
        | CostAtom::ExileFromGraveyard(0)
        | CostAtom::ExileFromHand(0)
        | CostAtom::RemoveAnyCounter(0)
        | CostAtom::TapUntappedCreature(0)
        | CostAtom::MillSelf(0) => true,
        CostAtom::Tap
        | CostAtom::Untap
        | CostAtom::Sacrifice(_)
        | CostAtom::SacrificeSelf
        | CostAtom::Discard(_)
        | CostAtom::PayLife(_)
        | CostAtom::Loyalty(_)
        | CostAtom::ExileFromGraveyard(_)
        | CostAtom::ExileSelf
        | CostAtom::ExileFromHand(_)
        | CostAtom::BounceSelf
        | CostAtom::RemoveCounter(_)
        | CostAtom::RemoveAnyCounter(_)
        | CostAtom::TapUntappedCreature(_)
        | CostAtom::MillSelf(_)
        | CostAtom::Custom(_) => false,
    })
}

/// Extracts all [`StaticRestrictionKind`] restrictions from synthesized card IR.
#[must_use]
pub fn static_restrictions_ir(
    name: &str,
    type_line: &str,
    oracle_text: &str,
) -> Vec<StaticRestrictionKind> {
    if oracle_text.trim().is_empty() {
        return Vec::new();
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    ir.static_effects
        .iter()
        .filter_map(|s| match s {
            StaticEffectIr::Restriction { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

/// Extracts static casting/activation cost modifications as
/// `(is_tax, amount, subject, is_activation)`.
#[must_use]
pub fn static_cost_mods_ir(
    name: &str,
    type_line: &str,
    oracle_text: &str,
) -> Vec<(bool, String, String, bool)> {
    if oracle_text.trim().is_empty() {
        return Vec::new();
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    ir.static_effects
        .iter()
        .filter_map(|s| match s {
            StaticEffectIr::CostModification {
                is_tax,
                amount,
                subject,
                is_activation,
            } => Some((*is_tax, amount.clone(), subject.clone(), *is_activation)),
            _ => None,
        })
        .collect()
}

/// Returns the raw texts of all synthesized triggers matching `event`.
#[must_use]
pub fn extract_ir_triggers_by_event(
    name: &str,
    type_line: &str,
    oracle_text: &str,
    event: &TriggerEvent,
) -> Vec<String> {
    if oracle_text.trim().is_empty() {
        return Vec::new();
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    ir.triggers
        .into_iter()
        .filter(|t| t.event == *event)
        .map(|t| t.raw_text)
        .collect()
}

/// Applies supported CR 613 static continuous effects (Layer 6 keyword
/// grant/removal, Layer 7b base P/T, Layer 7c team P/T modification, Layer 7d
/// P/T switch) from synthesized `StaticEffectIr` entries.
///
/// Explicitly handles all `StaticEffectIr` variants with zero dead arms.
/// Like [`apply_static_keyword_grants_ir`], this is a one-shot ETB snapshot.
pub fn apply_static_effects_ir(
    source_oid: ObjectId,
    controller: PlayerId,
    type_line: &str,
    oracle_text: &str,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if oracle_text.trim().is_empty() {
        return 0;
    }
    let ir = compile_card_ir("", "", type_line, oracle_text);
    let players: Vec<PlayerId> = ctx.state.players.keys().copied().collect();
    let opp = players
        .iter()
        .copied()
        .find(|&p| p != controller)
        .unwrap_or(controller);
    let params = SynthTargetParams {
        controller,
        opp,
        players: &players,
        source_oid: Some(source_oid),
        target_perm: None,
        target_player: None,
        target_card: None,
    };
    let mut applied = 0usize;
    // CR 613.1f / CR 613.4: apply static effects in strict sublayer order:
    // Layer 6 (abilities) -> Layer 7b (set base P/T) -> Layer 7c (modify P/T)
    // -> Layer 7d (switch P/T), independent of Oracle-text line order.
    // Pass 1: Layer 6 AbilityGrant / AbilityRemoval.
    for stat in &ir.static_effects {
        match stat {
            StaticEffectIr::AbilityGrant { subject, ability } => {
                let norm_s = subject.to_ascii_lowercase();
                if norm_s.contains("equipped") || norm_s.contains("enchanted") {
                    continue;
                }
                let oids = resolve_counter_or_pump_targets(&norm_s, &params, ctx.state);
                for oid in oids {
                    if ctx
                        .state
                        .permanents
                        .get(&oid)
                        .is_some_and(|p| p.is_creature)
                    {
                        applied += usize::from(grant_keyword_phrase(oid, ability, ctx));
                    }
                }
            }
            StaticEffectIr::AbilityRemoval { subject, ability } => {
                let norm_s = subject.to_ascii_lowercase();
                if norm_s.contains("equipped") || norm_s.contains("enchanted") {
                    continue;
                }
                let oids = resolve_counter_or_pump_targets(&norm_s, &params, ctx.state);
                for oid in oids {
                    applied += usize::from(remove_keyword_phrase(oid, ability, ctx));
                }
            }
            StaticEffectIr::SetPt { .. }
            | StaticEffectIr::ModifyPt { .. }
            | StaticEffectIr::SwitchPt { .. }
            | StaticEffectIr::CopyOrClone { .. }
            | StaticEffectIr::TypeChange { .. }
            | StaticEffectIr::ColorChange { .. }
            | StaticEffectIr::CharacteristicPt { .. }
            | StaticEffectIr::Restriction { .. }
            | StaticEffectIr::CostModification { .. } => {}
        }
    }
    // Pass 2: Layer 7b SetPt.
    for stat in &ir.static_effects {
        if let StaticEffectIr::SetPt {
            subject,
            power,
            toughness,
        } = stat
        {
            let norm_s = subject.to_ascii_lowercase();
            if !is_self_permanent_phrase(&norm_s) && !norm_s.contains("all creatures") {
                continue;
            }
            let oids = resolve_counter_or_pump_targets(&norm_s, &params, ctx.state);
            for oid in oids {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid)
                    && perm.is_creature
                {
                    perm.power = *power;
                    perm.toughness = *toughness;
                    applied += 1;
                }
            }
        }
    }
    // Pass 3: Layer 7c ModifyPt.
    for stat in &ir.static_effects {
        if let StaticEffectIr::ModifyPt {
            subject,
            power_delta,
            toughness_delta,
            excludes_self,
        } = stat
        {
            let norm_s = subject.to_ascii_lowercase();
            if norm_s.contains("equipped")
                || norm_s.contains("enchanted")
                || has_team_filter_exclusion(&norm_s)
            {
                continue;
            }
            let is_team = norm_s.contains("creatures you control")
                || norm_s.contains("each creature you control")
                || norm_s.contains("all creatures you control")
                || norm_s.contains("other creatures you control");
            if !is_team {
                continue;
            }
            let targets: Vec<ObjectId> = ctx
                .state
                .permanents
                .values()
                .filter(|p| p.controller == controller && p.is_creature)
                .filter(|p| !*excludes_self || p.object_id != source_oid)
                .map(|p| p.object_id)
                .collect();
            for oid in targets {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid) {
                    perm.power = perm.power.saturating_add(*power_delta);
                    perm.toughness = perm.toughness.saturating_add(*toughness_delta);
                    applied += 1;
                }
            }
        }
    }
    // Pass 4: Layer 7d SwitchPt.
    for stat in &ir.static_effects {
        if let StaticEffectIr::SwitchPt { subject } = stat {
            let norm_s = subject.to_ascii_lowercase();
            if !is_self_permanent_phrase(&norm_s) {
                continue;
            }
            if let Some(perm) = ctx.state.permanents.get_mut(&source_oid)
                && perm.is_creature
            {
                std::mem::swap(&mut perm.power, &mut perm.toughness);
                applied += 1;
            }
        }
    }
    applied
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
    if has_unmodeled_condition(&norm_oracle) {
        return 0;
    }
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

/// Executes selected mode(s) from synthesized [`CompiledAbilityIr::modals`], honoring
/// `chosen_mode` (`"1"`, `"2"`, `"1, 2"`, or substring match against mode text).
pub fn execute_modal_ir_fallback(
    name: &str,
    oracle_text: &str,
    chosen_mode: Option<&str>,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if oracle_text.trim().is_empty() {
        return 0;
    }
    let ir = compile_card_ir(name, "", "", oracle_text);
    let Some(modal) = ir.modals.first() else {
        return 0;
    };
    let selected_indices = parse_selected_modes(modal.modes.len(), &modal.modes, chosen_mode);
    if selected_indices.is_empty() {
        return 0;
    }
    let mut applied = 0usize;
    for idx in selected_indices {
        if let Some(mode) = modal.modes.get(idx) {
            let norm = mode.raw_text.to_ascii_lowercase();
            if has_unmodeled_condition(&norm) {
                continue;
            }
            let is_flicker = is_flicker_text(&norm);
            for effect in &mode.effects {
                if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
                    continue;
                }
                if execute_atomic_effect(effect, params, ctx) {
                    applied += 1;
                }
            }
        }
    }
    applied
}

fn parse_selected_modes(
    mode_count: usize,
    modes: &[ef_oracle_ability_synthesizer::ModalModeSpec],
    chosen: Option<&str>,
) -> Vec<usize> {
    let Some(raw) = chosen.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for tok in raw.split([',', ';', ' ']) {
        let t = tok.trim();
        if let Ok(num) = t.parse::<usize>()
            && num >= 1
            && num <= mode_count
            && !out.contains(&(num - 1))
        {
            out.push(num - 1);
        }
    }
    if !out.is_empty() {
        return out;
    }
    let needle = raw.to_ascii_lowercase();
    for mode in modes {
        if mode.raw_text.to_ascii_lowercase().contains(&needle) {
            out.push(mode.index);
            break;
        }
    }
    out
}

/// Dispatches all synthesized Saga chapter abilities matching `chapter` (CR 714.2).
pub fn execute_saga_chapter_ir(
    name: &str,
    oracle_text: &str,
    chapter: u8,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if oracle_text.trim().is_empty() || chapter == 0 {
        return 0;
    }
    let ir = compile_card_ir(name, "", "Enchantment - Saga", oracle_text);
    let mut applied = 0usize;
    for clause in &ir.saga_chapters {
        if !clause.chapters.contains(&chapter) {
            continue;
        }
        let norm = clause.raw_text.to_ascii_lowercase();
        if has_unmodeled_condition(&norm) {
            continue;
        }
        let is_flicker = is_flicker_text(&norm);
        for effect in &clause.effects {
            if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
                continue;
            }
            if execute_atomic_effect(effect, params, ctx) {
                applied += 1;
            }
        }
    }
    applied
}

/// Dispatches all synthesized triggered abilities matching `event` from a card's Oracle text.
pub fn execute_ir_triggers_for_event(
    name: &str,
    type_line: &str,
    oracle_text: &str,
    event: &TriggerEvent,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if oracle_text.trim().is_empty() {
        return 0;
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    let mut applied = 0usize;
    for trig in &ir.triggers {
        if trig.event != *event || trig.optional || trig.unless_clause.is_some() {
            continue;
        }
        let norm = trig.raw_text.to_ascii_lowercase();
        if has_unmodeled_condition(&norm) {
            continue;
        }
        let is_flicker = is_flicker_text(&norm);
        for effect in &trig.effects {
            if is_flicker && matches!(effect, AtomicEffect::ExileTarget { .. }) {
                continue;
            }
            if execute_atomic_effect(effect, params, ctx) {
                applied += 1;
            }
        }
    }
    applied
}

/// Executes synthesized `LeavesBattlefield` triggers from `oracle_text` conservatively.
pub fn execute_ltb_triggers_ir(
    name: &str,
    type_line: &str,
    oracle_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    execute_ir_triggers_for_event(
        name,
        type_line,
        oracle_text,
        &TriggerEvent::LeavesBattlefield,
        params,
        ctx,
    )
}

/// Returns `true` when `oracle_text` contains an unqualified self dies-to-exile
/// replacement effect (CR 614.6).
#[must_use]
pub fn has_self_dies_exile_replacement_ir(name: &str, type_line: &str, oracle_text: &str) -> bool {
    if oracle_text.trim().is_empty() {
        return false;
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    if !ir.has_dies_exile_replacement() {
        return false;
    }
    let name_lo = name.trim().to_ascii_lowercase();
    ir.replacements.iter().any(|r| {
        let ReplacementEffectIr::DiesExileInstead { scope } = r else {
            return false;
        };
        let sc = scope.trim().to_ascii_lowercase();
        if has_unmodeled_condition(&sc) {
            return false;
        }
        matches!(
            sc.as_str(),
            "this" | "this creature" | "this permanent" | "this card" | "it" | "permanent"
        ) || (!name_lo.is_empty() && sc == name_lo)
    })
}

/// Returns `true` when `oracle_text` contains an unqualified broad graveyard-exile
/// replacement effect (e.g. "If a card or token would be put into a graveyard from
/// anywhere, exile it instead").
#[must_use]
pub fn has_broad_dies_exile_replacement_ir(name: &str, type_line: &str, oracle_text: &str) -> bool {
    if oracle_text.trim().is_empty() {
        return false;
    }
    let ir = compile_card_ir(name, "", type_line, oracle_text);
    if !ir.has_dies_exile_replacement() {
        return false;
    }
    ir.replacements.iter().any(|r| {
        let ReplacementEffectIr::DiesExileInstead { scope } = r else {
            return false;
        };
        let sc = scope.trim().to_ascii_lowercase();
        let sc_no_or_token = sc.replace("or token", "");
        if has_unmodeled_condition(&sc) || has_creature_filter_exclusion(&sc_no_or_token) {
            return false;
        }
        matches!(
            sc.as_str(),
            "a card or token" | "a card" | "a creature" | "a permanent"
        )
    })
}

/// Extracts synthesized [`AtomicEffect`]s from a triggered ability clause and executes
/// them conservatively (skipping conditional/optional clauses per CR 603.4).
pub fn execute_trigger_ir_fallback(
    clause_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    if clause_text.trim().is_empty() {
        return 0;
    }
    let norm_clause = clause_text.to_ascii_lowercase();
    if has_unmodeled_condition(&norm_clause) {
        return 0;
    }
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
/// and executes them **only** when the activation cost is empty (zero unpaid `{T}`/mana/
/// sacrifice/discard/pay/loyalty costs per CR 602.2b), there are no unmodeled conditions,
/// and **every** extracted effect is supported (preventing partial execution from masking
/// `UNSUPPORTED_CALL`).
pub fn execute_activated_ir_fallback(
    ability_text: &str,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    let trimmed = ability_text.trim();
    let Some((cost_part, effect_part)) = trimmed.split_once(':') else {
        return 0;
    };
    let cost_norm = cost_part.trim().to_ascii_lowercase();
    // Require explicit cost handler for any non-empty cost (CR 602.2b).
    if !cost_norm.is_empty() && cost_norm != "0" && cost_norm != "{0}" {
        return 0;
    }
    let norm_eff = effect_part.to_ascii_lowercase();
    if has_unmodeled_condition(&norm_eff) {
        return 0;
    }
    let is_flicker = is_flicker_text(&norm_eff);
    let effects = extract_effects_from_text(effect_part);
    if effects.is_empty() || effects.iter().any(|e| !is_effect_supported(e)) {
        return 0;
    }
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

/// Applies static broad keyword grants (`"other creatures you control have <kw>"` or
/// `"creatures you control have <kw>"`) from `oracle_text` onto currently controlled
/// creatures. Returns the number of keyword grants added.
///
/// Note: this is a one-shot ETB snapshot rather than a CR 611.3a continuous-effect
/// layer entry; creatures entering later do not receive the grant and leaving the
/// battlefield does not revoke previously granted keywords.
pub fn apply_static_keyword_grants_ir(
    source_oid: ObjectId,
    controller: PlayerId,
    oracle_text: &str,
    ctx: &mut SynthExecCtx<'_>,
) -> usize {
    let mut applied = 0usize;
    for line in oracle_text.lines() {
        let lo = line.trim().to_ascii_lowercase();
        let (exclude_self, rest) =
            if let Some(r) = lo.strip_prefix("other creatures you control have ") {
                (true, r)
            } else if let Some(r) = lo.strip_prefix("creatures you control have ") {
                (false, r)
            } else {
                continue;
            };
        let clause = rest.split('.').next().unwrap_or(rest).trim();
        let normalized_list = clause.replace(" and ", ",");
        let phrases: Vec<&str> = normalized_list
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect();
        if phrases.is_empty() {
            continue;
        }
        let targets: Vec<ObjectId> = ctx
            .state
            .permanents
            .values()
            .filter(|p| p.controller == controller && p.is_creature)
            .filter(|p| !exclude_self || p.object_id != source_oid)
            .map(|p| p.object_id)
            .collect();
        for oid in targets {
            for kw in &phrases {
                applied += usize::from(grant_keyword_phrase(oid, kw, ctx));
            }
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
            let Some(n_raw) = resolve_amount(count) else {
                return false;
            };
            let n = (n_raw as usize).min(MAX_SYNTH_TOKENS_PER_EFFECT);
            if n == 0 {
                return false;
            }
            let label = normalize_token_label(name_or_types);
            let norm_lbl = label.to_ascii_lowercase();
            // CR 111.4 / 111.10: Clue/Treasure/Food/Blood artifact tokens without P/T
            // are non-creature tokens.
            let is_creature =
                power.is_some() || toughness.is_some() || norm_lbl.contains("creature");
            // CR 704.5f: fail closed when a creature token lacks known P/T instead of
            // materializing a 0/0 that immediately dies to SBAs.
            if is_creature && (power.is_none() || toughness.is_none()) {
                return false;
            }
            let pwr = power.unwrap_or(0);
            let tgh = toughness.unwrap_or(0);
            let mut kw_vec = Vec::new();
            let mut kw_names = BTreeSet::new();
            let mut kw_ext = ExtendedCombatKeywords::default();
            for phrase in [
                "flying",
                "first strike",
                "double strike",
                "deathtouch",
                "lifelink",
                "trample",
                "vigilance",
                "haste",
                "reach",
                "menace",
                "indestructible",
                "hexproof",
                "shroud",
                "defender",
            ] {
                if norm_lbl.contains(phrase) {
                    apply_keyword_phrase_to_sets(phrase, &mut kw_vec, &mut kw_names, &mut kw_ext);
                }
            }
            for _ in 0..n {
                let oid = ObjectId(*ctx.next_oid);
                *ctx.next_oid = ctx.next_oid.saturating_add(1);
                let _ = ctx.obj_names.insert(oid, label.clone());
                let _ = ctx.obj_owners.insert(oid, params.controller);
                let _ = ctx.obj_is_token.insert(oid);
                let _ = ctx
                    .obj_keywords
                    .insert(oid, kw_vec.iter().copied().collect());
                let _ = ctx.obj_keyword_names.insert(oid, kw_names.clone());
                let _ = ctx.obj_ext_keywords.insert(oid, kw_ext);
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
            let Some(n_raw) = resolve_amount(count) else {
                return false;
            };
            let n = (n_raw as usize).min(MAX_SYNTH_CARDS_PER_EFFECT);
            if n == 0 {
                return false;
            }
            let targets = resolve_affected_players(target, params);
            if targets.is_empty() {
                return false;
            }
            let mut changed = false;
            for drawer in targets {
                let lib_id = zone_key_id(ZoneKind::Library, Some(drawer));
                for _ in 0..n {
                    if let Some(card) = ctx
                        .state
                        .zones
                        .get_mut(&lib_id)
                        .and_then(ZoneContents::pop_top)
                    {
                        ensure_zone_entry(ctx.state, ZoneKind::Hand, Some(drawer)).push_top(card);
                        changed = true;
                    } else if let Some(ps) = ctx.state.players.get_mut(&drawer) {
                        // CR 704.5b: mark failed draw from empty library for SBA check.
                        ps.library_draw_state = LibraryDrawState::DrewFromEmpty;
                        changed = true;
                    }
                }
            }
            changed
        }
        AtomicEffect::DiscardCards { count, target } => {
            let Some(n_raw) = resolve_amount(count) else {
                return false;
            };
            let n = (n_raw as usize).min(MAX_SYNTH_CARDS_PER_EFFECT);
            if n == 0 {
                return false;
            }
            let targets = resolve_affected_players(target, params);
            if targets.is_empty() {
                return false;
            }
            let needle = (n == 1)
                .then_some(params.target_card)
                .flatten()
                .map(normalize_target_card_name)
                .filter(|s| !s.is_empty());
            let mut moved = 0usize;
            for discarder in targets {
                let hand_id = zone_key_id(ZoneKind::Hand, Some(discarder));
                if let Some(ref nm) = needle {
                    let exact = ctx.state.zones.get(&hand_id).and_then(|z| {
                        z.objects().iter().copied().find(|oid| {
                            ctx.obj_names
                                .get(oid)
                                .is_some_and(|name| card_name_matches_exact(name, nm))
                        })
                    });
                    if let Some(card) = exact
                        && ctx
                            .state
                            .zones
                            .get_mut(&hand_id)
                            .is_some_and(|h| h.remove(card).is_some())
                    {
                        ensure_zone_entry(ctx.state, ZoneKind::Graveyard, Some(discarder))
                            .push_top(card);
                        moved += 1;
                        continue;
                    }
                }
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
            }
            moved > 0
        }
        AtomicEffect::Mill { count, target } => {
            let Some(n_raw) = resolve_amount(count) else {
                return false;
            };
            let n = (n_raw as usize).min(MAX_SYNTH_CARDS_PER_EFFECT);
            if n == 0 {
                return false;
            }
            let targets = resolve_affected_players(target, params);
            if targets.is_empty() {
                return false;
            }
            let mut moved = 0usize;
            for miller in targets {
                let lib_id = zone_key_id(ZoneKind::Library, Some(miller));
                for _ in 0..n {
                    if let Some(card) = ctx
                        .state
                        .zones
                        .get_mut(&lib_id)
                        .and_then(ZoneContents::pop_top)
                    {
                        ensure_zone_entry(ctx.state, ZoneKind::Graveyard, Some(miller))
                            .push_top(card);
                        moved += 1;
                    }
                }
            }
            moved > 0
        }
        AtomicEffect::GainLife { amount, target } => {
            let Some(amt) = resolve_amount(amount) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let targets = resolve_affected_players(target, params);
            if targets.is_empty() {
                return false;
            }
            let mut hit = false;
            for p in targets {
                if let Some(ps) = ctx.state.players.get_mut(&p) {
                    ps.life = ps.life.saturating_add(amt_i);
                    hit = true;
                }
            }
            hit
        }
        AtomicEffect::LoseLife { amount, target } => {
            let Some(amt) = resolve_amount(amount) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let targets = resolve_affected_players(target, params);
            if targets.is_empty() {
                return false;
            }
            let mut hit = false;
            for p in targets {
                if let Some(ps) = ctx.state.players.get_mut(&p) {
                    ps.life = ps.life.saturating_sub(amt_i);
                    hit = true;
                }
            }
            hit
        }
        AtomicEffect::DealDamage { amount, target } => {
            let Some(amt) = resolve_amount(amount) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let amt_i = i32::try_from(amt).unwrap_or(i32::MAX);
            let norm = target.to_ascii_lowercase();
            if norm.contains("each creature") {
                let norm_no_each_opp = norm.replace("each opponent", "");
                if has_creature_filter_exclusion(&norm_no_each_opp) {
                    return false;
                }
                let mut hit = false;
                for perm in ctx.state.permanents.values_mut() {
                    if perm.is_creature {
                        perm.marked_damage = perm.marked_damage.saturating_add(amt);
                        hit = true;
                    }
                }
                if norm.contains("each player") {
                    for &p in params.players {
                        if let Some(ps) = ctx.state.players.get_mut(&p) {
                            ps.life = ps.life.saturating_sub(amt_i);
                            hit = true;
                        }
                    }
                } else if norm.contains("each opponent") {
                    for &p in params.players {
                        if p != params.controller
                            && let Some(ps) = ctx.state.players.get_mut(&p)
                        {
                            ps.life = ps.life.saturating_sub(amt_i);
                            hit = true;
                        }
                    }
                }
                return hit;
            }
            if norm.contains("each player") || norm.contains("each opponent") {
                let targets = resolve_affected_players(target, params);
                let mut hit = false;
                for p in targets {
                    if let Some(ps) = ctx.state.players.get_mut(&p) {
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
            // Only damage a player when the target phrase actually designates a player
            // or "any target" with an explicit player target. Never default to controller.
            let target_p = if norm.contains("any target") {
                params.target_player.or(Some(params.opp))
            } else {
                resolve_target_player(target, params)
            };
            let Some(p) = target_p else {
                return false;
            };
            if let Some(ps) = ctx.state.players.get_mut(&p) {
                ps.life = ps.life.saturating_sub(amt_i);
                return true;
            }
            false
        }
        AtomicEffect::DestroyTarget { target, .. } => {
            let norm_t = target.to_ascii_lowercase();
            let toid = if is_self_permanent_phrase(&norm_t) {
                params.source_oid
            } else if norm_t.contains("target") {
                params.target_perm
            } else {
                params.target_perm.or(params.source_oid)
            };
            let Some(toid) = toid else {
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
        AtomicEffect::ExileTarget { target } => {
            let norm_t = target.to_ascii_lowercase();
            let toid = if is_self_permanent_phrase(&norm_t) {
                params.source_oid
            } else {
                params.target_perm
            };
            if let Some(oid) = toid {
                return move_perm_to_dest(ctx.state, oid, ZoneKind::Exile);
            }
            let Some(tname) = params.target_card else {
                return false;
            };
            let needle = normalize_target_card_name(tname);
            if needle.is_empty() {
                return false;
            }
            let order: Vec<PlayerId> = match resolve_target_player(target, params) {
                Some(pref) => vec![pref, params.opp, params.controller],
                None => vec![params.opp, params.controller],
            };
            for p in order {
                let gy_id = zone_key_id(ZoneKind::Graveyard, Some(p));
                let found = ctx.state.zones.get(&gy_id).and_then(|z| {
                    z.objects().iter().copied().find(|oid| {
                        ctx.obj_names
                            .get(oid)
                            .is_some_and(|n| card_name_matches_exact(n, &needle))
                    })
                });
                if let Some(oid) = found {
                    if let Some(gy) = ctx.state.zones.get_mut(&gy_id) {
                        let _ = gy.remove(oid);
                    }
                    ensure_zone_entry(ctx.state, ZoneKind::Exile, None).push_top(oid);
                    return true;
                }
            }
            false
        }
        AtomicEffect::BounceToHand { target } => {
            let norm_t = target.to_ascii_lowercase();
            if norm_t.contains("each creature") || norm_t.contains("all creatures") {
                let victims = resolve_counter_or_pump_targets(&norm_t, params, ctx.state)
                    .into_iter()
                    .filter(|oid| ctx.state.permanents.get(oid).is_some_and(|p| p.is_creature))
                    .collect::<Vec<_>>();
                let mut bounced = false;
                for oid in victims {
                    bounced |= move_perm_to_dest(ctx.state, oid, ZoneKind::Hand);
                }
                return bounced;
            }
            let toid = if is_self_permanent_phrase(&norm_t) {
                params.source_oid
            } else if norm_t.contains("target") {
                params.target_perm
            } else {
                params.target_perm.or(params.source_oid)
            };
            let Some(toid) = toid else {
                return false;
            };
            move_perm_to_dest(ctx.state, toid, ZoneKind::Hand)
        }
        AtomicEffect::ReturnFromGraveyard {
            filter,
            destination,
        } => {
            let norm_dest = destination.to_ascii_lowercase();
            let to_bf = norm_dest.contains("battlefield");
            let to_hand = norm_dest.contains("hand");
            // Fail closed for battlefield returns until full hydration (P/T, types,
            // keywords, ETBs) is passed into SynthExecCtx; returning a 0/0 creature
            // causes immediate CR 704.5f death.
            if to_bf || !to_hand {
                return false;
            }
            let norm_filter = filter.to_ascii_lowercase();
            if norm_filter.contains("all ") || norm_filter.contains("each ") {
                return false;
            }
            // Require explicit target_card so an unqualified fallback never returns
            // the wrong card type from the top of the graveyard.
            let Some(raw_target) = params.target_card else {
                return false;
            };
            let needle = normalize_target_card_name(raw_target);
            if needle.is_empty() {
                return false;
            }
            let gy_owner = if norm_filter.contains("opponent") {
                params.opp
            } else {
                params.controller
            };
            let gy_id = zone_key_id(ZoneKind::Graveyard, Some(gy_owner));
            let found = ctx.state.zones.get(&gy_id).and_then(|z| {
                z.objects().iter().copied().find(|oid| {
                    ctx.obj_names
                        .get(oid)
                        .is_some_and(|n| card_name_matches_exact(n, &needle))
                })
            });
            let Some(oid) = found else {
                return false;
            };
            if let Some(gy) = ctx.state.zones.get_mut(&gy_id) {
                let _ = gy.remove(oid);
            }
            let owner = ctx.obj_owners.get(&oid).copied().unwrap_or(gy_owner);
            ensure_zone_entry(ctx.state, ZoneKind::Hand, Some(owner)).push_top(oid);
            true
        }
        AtomicEffect::AddMana { symbols } => {
            let units = parse_mana_symbols_to_units(symbols);
            if units.is_empty() {
                return false;
            }
            let Some(ps) = ctx.state.players.get_mut(&params.controller) else {
                return false;
            };
            for (unit, amt) in units {
                ps.mana_pool.add(unit, amt);
            }
            true
        }
        AtomicEffect::GrantAbility { target, ability } => {
            let norm_t = target.to_ascii_lowercase();
            let oids = resolve_counter_or_pump_targets(&norm_t, params, ctx.state);
            if oids.is_empty() {
                return false;
            }
            let mut applied = false;
            for oid in oids {
                applied |= grant_keyword_phrase(oid, ability, ctx);
            }
            applied
        }
        AtomicEffect::PutCounters {
            count,
            counter_type,
            target,
        } => {
            let Some(amt) = resolve_amount(count) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let norm_ct = counter_type.trim().to_ascii_lowercase();
            let norm = target.to_ascii_lowercase();
            // CR 122.1f / 704.5c: poison counters are strictly player counters, never permanent counters.
            if norm_ct.contains("poison") {
                let recipients = resolve_affected_players(target, params);
                if recipients.is_empty() {
                    return false;
                }
                let mut hit = false;
                for p in recipients {
                    if let Some(ps) = ctx.state.players.get_mut(&p) {
                        ps.poison_counters = ps.poison_counters.saturating_add(amt);
                        hit = true;
                    }
                }
                return hit;
            }
            let Some(kind) = parse_synth_permanent_counter_kind(counter_type) else {
                return false;
            };
            let target_oids = resolve_counter_or_pump_targets(&norm, params, ctx.state);
            if target_oids.is_empty() {
                return false;
            }
            let mut applied = false;
            for oid in target_oids {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid) {
                    let entry = perm.counters.entry(kind).or_insert(0);
                    *entry = entry.saturating_add(amt);
                    applied = true;
                }
            }
            applied
        }
        AtomicEffect::TapOrUntap { action, target } => {
            let norm_t = target.to_ascii_lowercase();
            let oids = resolve_tap_targets(&norm_t, params, ctx.state);
            if oids.is_empty() {
                return false;
            }
            let mut changed = false;
            for oid in oids {
                let Some(perm) = ctx.state.permanents.get_mut(&oid) else {
                    continue;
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
                if perm.tapped_state != next_state {
                    perm.tapped_state = next_state;
                    changed = true;
                }
            }
            changed
        }
        AtomicEffect::PumpCreature {
            power,
            toughness,
            target,
            until_end_of_turn,
            keywords,
        } => {
            let norm_t = target.to_ascii_lowercase();
            let target_oids = resolve_counter_or_pump_targets(&norm_t, params, ctx.state)
                .into_iter()
                .filter(|oid| ctx.state.permanents.get(oid).is_some_and(|p| p.is_creature))
                .collect::<Vec<_>>();
            if target_oids.is_empty() {
                return false;
            }
            // CR 514.2 / 611.2: fail closed on temporary pumps without an EOT rollback buffer.
            if *until_end_of_turn && ctx.eot_pt_deltas.is_none() {
                return false;
            }
            for oid in target_oids {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid) {
                    perm.power = perm.power.saturating_add(*power);
                    perm.toughness = perm.toughness.saturating_add(*toughness);
                }
                if *until_end_of_turn && let Some(deltas) = ctx.eot_pt_deltas.as_deref_mut() {
                    deltas.push((oid, *power, *toughness));
                }
                for kw_raw in keywords {
                    let _ = grant_keyword_phrase(oid, kw_raw, ctx);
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
            // CR 101.4: handle "each opponent sacrifices" / "each player sacrifices".
            let sac_players = resolve_affected_players(target, params);
            if sac_players.is_empty() {
                return false;
            }
            let mut sacrificed = false;
            for sac_player in sac_players {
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
                if let Some(oid) = candidate {
                    sacrificed |= move_perm_to_dest(ctx.state, oid, ZoneKind::Graveyard);
                }
            }
            sacrificed
        }
        AtomicEffect::BoardWipe {
            filter,
            action,
            cant_regenerate: _,
        } => {
            let norm = filter.to_ascii_lowercase();
            let targets_all_perms = (norm.contains("all permanents")
                || norm.contains("each permanent"))
                && !has_creature_filter_exclusion(&norm);
            let is_mass_creature = norm.contains("creature")
                && (norm.contains("all ") || norm.contains("each ") || norm.contains("creatures "));
            let victims: Vec<ObjectId> = if targets_all_perms {
                ctx.state.permanents.values().map(|p| p.object_id).collect()
            } else if is_mass_creature {
                resolve_counter_or_pump_targets(&norm, params, ctx.state)
                    .into_iter()
                    .filter(|oid| ctx.state.permanents.get(oid).is_some_and(|p| p.is_creature))
                    .collect()
            } else {
                return false;
            };
            let victims: Vec<ObjectId> = victims
                .into_iter()
                .filter(|oid| {
                    !matches!(action, WipeAction::Destroy)
                        || !ctx
                            .obj_ext_keywords
                            .get(oid)
                            .is_some_and(|k| k.is_indestructible())
                })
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
        AtomicEffect::SearchLibrary {
            filter: _,
            destination,
            shuffle: _,
        } => {
            // CR 701.19a: only tutor to hand when an explicit target_card matches
            // exactly in the controller's library (never guess or put 0/0 onto battlefield).
            let norm_dest = destination.to_ascii_lowercase();
            if !norm_dest.contains("hand") {
                return false;
            }
            let Some(raw_target) = params.target_card else {
                return false;
            };
            let needle = normalize_target_card_name(raw_target);
            if needle.is_empty() {
                return false;
            }
            let lib_id = zone_key_id(ZoneKind::Library, Some(params.controller));
            let found = ctx.state.zones.get(&lib_id).and_then(|z| {
                z.objects().iter().copied().find(|oid| {
                    ctx.obj_names
                        .get(oid)
                        .is_some_and(|n| card_name_matches_exact(n, &needle))
                })
            });
            let Some(oid) = found else {
                return false;
            };
            if let Some(lib) = ctx.state.zones.get_mut(&lib_id) {
                let _ = lib.remove(oid);
            }
            ensure_zone_entry(ctx.state, ZoneKind::Hand, Some(params.controller)).push_top(oid);
            true
        }
        AtomicEffect::RemoveCounters {
            count,
            counter_type,
            target,
        } => {
            let Some(amt) = resolve_amount(count) else {
                return false;
            };
            if amt == 0 {
                return false;
            }
            let norm_ct = counter_type.trim().to_ascii_lowercase();
            let norm = target.to_ascii_lowercase();
            if norm_ct.contains("poison") {
                let targets = resolve_affected_players(target, params);
                if targets.is_empty() {
                    return false;
                }
                let mut changed = false;
                for p in targets {
                    if let Some(ps) = ctx.state.players.get_mut(&p)
                        && ps.poison_counters > 0
                    {
                        ps.poison_counters = ps.poison_counters.saturating_sub(amt);
                        changed = true;
                    }
                }
                return changed;
            }
            let Some(kind) = parse_synth_permanent_counter_kind(counter_type) else {
                return false;
            };
            let oids = resolve_counter_or_pump_targets(&norm, params, ctx.state);
            if oids.is_empty() {
                return false;
            }
            let mut changed = false;
            for oid in oids {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid)
                    && let Some(val) = perm.counters.get_mut(&kind)
                    && *val > 0
                {
                    *val = val.saturating_sub(amt);
                    if *val == 0 {
                        let _ = perm.counters.remove(&kind);
                    }
                    changed = true;
                }
            }
            changed
        }
        AtomicEffect::Proliferate => {
            // CR 701.27a: conservatively choose own permanents with no harmful
            // (-1/-1 or Stun) counters, opponent permanents whose counters are
            // strictly harmful, and opponent players with poison counters.
            let is_harmful =
                |k: &CounterKind| matches!(k, CounterKind::MinusOneMinusOne | CounterKind::Stun);
            let mut changed = false;
            for perm in ctx.state.permanents.values_mut() {
                if perm.counters.is_empty() {
                    continue;
                }
                let should_choose = if perm.controller == params.controller {
                    perm.counters.keys().all(|k| !is_harmful(k))
                } else {
                    perm.counters.keys().all(is_harmful)
                };
                if should_choose {
                    for val in perm.counters.values_mut() {
                        if *val > 0 {
                            *val = val.saturating_add(1);
                            changed = true;
                        }
                    }
                }
            }
            for (&pid, ps) in &mut ctx.state.players {
                if pid != params.controller && ps.poison_counters > 0 {
                    ps.poison_counters = ps.poison_counters.saturating_add(1);
                    changed = true;
                }
            }
            changed
        }
        AtomicEffect::Populate => {
            let candidate = params
                .target_perm
                .filter(|oid| {
                    ctx.obj_is_token.contains(oid)
                        && ctx
                            .state
                            .permanents
                            .get(oid)
                            .is_some_and(|p| p.controller == params.controller && p.is_creature)
                })
                .or_else(|| {
                    ctx.state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == params.controller
                                && p.is_creature
                                && ctx.obj_is_token.contains(&p.object_id)
                        })
                        .map(|p| p.object_id)
                });
            let Some(src_oid) = candidate else {
                return false;
            };
            let Some(src) = ctx.state.permanents.get(&src_oid).cloned() else {
                return false;
            };
            let new_oid = ObjectId(*ctx.next_oid);
            *ctx.next_oid = ctx.next_oid.saturating_add(1);
            let name = ctx
                .obj_names
                .get(&src_oid)
                .cloned()
                .unwrap_or_else(|| src.card_def_id.as_str().to_owned());
            let _ = ctx.obj_names.insert(new_oid, name);
            let _ = ctx.obj_owners.insert(new_oid, params.controller);
            let _ = ctx.obj_is_token.insert(new_oid);
            if let Some(kws) = ctx.obj_keywords.get(&src_oid).cloned() {
                let _ = ctx.obj_keywords.insert(new_oid, kws);
            }
            if let Some(kwn) = ctx.obj_keyword_names.get(&src_oid).cloned() {
                let _ = ctx.obj_keyword_names.insert(new_oid, kwn);
            }
            if let Some(ext) = ctx.obj_ext_keywords.get(&src_oid).copied() {
                let _ = ctx.obj_ext_keywords.insert(new_oid, ext);
            }
            ensure_zone_entry(ctx.state, ZoneKind::Battlefield, Some(params.controller))
                .push_top(new_oid);
            let _ = ctx.state.permanents.insert(
                new_oid,
                PermanentState {
                    object_id: new_oid,
                    card_def_id: src.card_def_id,
                    controller: params.controller,
                    owner: params.controller,
                    tapped_state: TapState::Untapped,
                    counters: BTreeMap::new(),
                    power: src.power,
                    toughness: src.toughness,
                    marked_damage: 0,
                    is_creature: true,
                },
            );
            true
        }
        AtomicEffect::Investigate { count } => {
            create_predefined_tokens(PredefinedTokenKind::Clue, count, params, ctx)
        }
        AtomicEffect::CreatePredefinedToken { count, kind } => {
            create_predefined_tokens(*kind, count, params, ctx)
        }
        AtomicEffect::SetBasePt {
            target,
            power,
            toughness,
        } => {
            // CR 514.2 / CR 611.2: fail closed without an EOT rollback buffer
            // and record the exact P/T delta so cleanup restores prior stats.
            let Some(deltas) = ctx.eot_pt_deltas.as_deref_mut() else {
                return false;
            };
            let norm_t = target.to_ascii_lowercase();
            let oids = resolve_counter_or_pump_targets(&norm_t, params, ctx.state)
                .into_iter()
                .filter(|oid| ctx.state.permanents.get(oid).is_some_and(|p| p.is_creature))
                .collect::<Vec<_>>();
            if oids.is_empty() {
                return false;
            }
            for oid in oids {
                if let Some(perm) = ctx.state.permanents.get_mut(&oid) {
                    let dp = (*power).saturating_sub(perm.power);
                    let dt = (*toughness).saturating_sub(perm.toughness);
                    perm.power = *power;
                    perm.toughness = *toughness;
                    deltas.push((oid, dp, dt));
                }
            }
            true
        }
        AtomicEffect::GainControl {
            target: _,
            until_end_of_turn,
        } => {
            if *until_end_of_turn {
                return false;
            }
            let Some(oid) = params.target_perm else {
                return false;
            };
            let old_ctrl = {
                let Some(perm) = ctx.state.permanents.get_mut(&oid) else {
                    return false;
                };
                if perm.controller == params.controller {
                    return false;
                }
                let prev = perm.controller;
                perm.controller = params.controller;
                prev
            };
            let bf_old = zone_key_id(ZoneKind::Battlefield, Some(old_ctrl));
            if let Some(bf) = ctx.state.zones.get_mut(&bf_old) {
                let _ = bf.remove(oid);
            }
            ensure_zone_entry(ctx.state, ZoneKind::Battlefield, Some(params.controller))
                .push_top(oid);
            true
        }
        AtomicEffect::Fight { subject, target: _ } => {
            let norm_s = subject.to_ascii_lowercase();
            let a_oid = if is_self_permanent_phrase(&norm_s) {
                params.source_oid
            } else {
                None
            };
            let (Some(a_id), Some(b_id)) = (a_oid, params.target_perm) else {
                return false;
            };
            if a_id == b_id {
                // CR 701.12b: a creature fighting itself deals twice its power to itself.
                let Some(perm) = ctx.state.permanents.get(&a_id) else {
                    return false;
                };
                if !perm.is_creature {
                    return false;
                }
                let dmg = u32::try_from(perm.effective_power().max(0))
                    .unwrap_or(0)
                    .saturating_mul(2);
                if let Some(pa) = ctx.state.permanents.get_mut(&a_id) {
                    pa.marked_damage = pa.marked_damage.saturating_add(dmg);
                }
                return true;
            }
            let (Some(a_perm), Some(b_perm)) = (
                ctx.state.permanents.get(&a_id),
                ctx.state.permanents.get(&b_id),
            ) else {
                return false;
            };
            if !a_perm.is_creature || !b_perm.is_creature {
                return false;
            }
            let a_dmg = u32::try_from(a_perm.effective_power().max(0)).unwrap_or(0);
            let b_dmg = u32::try_from(b_perm.effective_power().max(0)).unwrap_or(0);
            if let Some(pa) = ctx.state.permanents.get_mut(&a_id) {
                pa.marked_damage = pa.marked_damage.saturating_add(b_dmg);
            }
            if let Some(pb) = ctx.state.permanents.get_mut(&b_id) {
                pb.marked_damage = pb.marked_damage.saturating_add(a_dmg);
            }
            true
        }
        AtomicEffect::FlickerExileReturn {
            target,
            delayed_end_step,
        } => {
            if *delayed_end_step {
                return false;
            }
            let norm_t = target.to_ascii_lowercase();
            let oid = if is_self_permanent_phrase(&norm_t) {
                params.source_oid
            } else {
                params.target_perm
            };
            let Some(oid) = oid else {
                return false;
            };
            execute_immediate_flicker_ir(oid, ctx)
        }
        AtomicEffect::MoveZone { target, from, to } => {
            let norm_t = target.to_ascii_lowercase();
            let norm_from = from.to_ascii_lowercase();
            let norm_to = to.to_ascii_lowercase();
            let dest = if norm_to.contains("graveyard") {
                ZoneKind::Graveyard
            } else if norm_to.contains("exile") {
                ZoneKind::Exile
            } else if norm_to.contains("hand") {
                ZoneKind::Hand
            } else {
                return false;
            };
            if norm_from.contains("battlefield") {
                let oid = if is_self_permanent_phrase(&norm_t) {
                    params.source_oid
                } else {
                    params.target_perm
                };
                let Some(oid) = oid else {
                    return false;
                };
                return move_perm_to_dest(ctx.state, oid, dest);
            }
            let src_kind = if norm_from.contains("graveyard") {
                ZoneKind::Graveyard
            } else if norm_from.contains("exile") {
                ZoneKind::Exile
            } else if norm_from.contains("library") {
                ZoneKind::Library
            } else if norm_from.contains("hand") {
                ZoneKind::Hand
            } else {
                return false;
            };
            let Some(raw_target) = params.target_card else {
                return false;
            };
            let needle = normalize_target_card_name(raw_target);
            if needle.is_empty() {
                return false;
            }
            let src_owners: Vec<Option<PlayerId>> = if src_kind == ZoneKind::Exile {
                vec![None]
            } else {
                vec![Some(params.controller), Some(params.opp)]
            };
            for src_owner in src_owners {
                let src_zid = zone_key_id(src_kind, src_owner);
                let found = ctx.state.zones.get(&src_zid).and_then(|z| {
                    z.objects().iter().copied().find(|oid| {
                        ctx.obj_names
                            .get(oid)
                            .is_some_and(|n| card_name_matches_exact(n, &needle))
                    })
                });
                if let Some(oid) = found {
                    if let Some(z) = ctx.state.zones.get_mut(&src_zid) {
                        let _ = z.remove(oid);
                    }
                    let dst_owner = if dest == ZoneKind::Exile {
                        None
                    } else {
                        ctx.obj_owners
                            .get(&oid)
                            .copied()
                            .or(src_owner)
                            .or(Some(params.controller))
                    };
                    ensure_zone_entry(ctx.state, dest, dst_owner).push_top(oid);
                    return true;
                }
            }
            false
        }
        AtomicEffect::CounterTargetSpell { .. }
        | AtomicEffect::Scry { .. }
        | AtomicEffect::Surveil { .. }
        | AtomicEffect::StartSubgame
        | AtomicEffect::BecomeMonarch
        | AtomicEffect::TakeInitiative
        | AtomicEffect::ExtraTurn { .. }
        | AtomicEffect::Regenerate { .. }
        | AtomicEffect::LookAtTopLibrary { .. }
        | AtomicEffect::CopyObject { .. }
        | AtomicEffect::DamagePrevent { .. }
        | AtomicEffect::Transform { .. }
        | AtomicEffect::Attach { .. }
        | AtomicEffect::PlayFromExile { .. }
        | AtomicEffect::PhaseOut { .. }
        | AtomicEffect::Goad { .. }
        | AtomicEffect::ChooseColor
        | AtomicEffect::ChooseCreatureType
        | AtomicEffect::Conditional { .. } => false,
    }
}

fn create_predefined_tokens(
    kind: PredefinedTokenKind,
    count: &EffectAmount,
    params: &SynthTargetParams<'_>,
    ctx: &mut SynthExecCtx<'_>,
) -> bool {
    let Some(n_raw) = resolve_amount(count) else {
        return false;
    };
    let n = (n_raw as usize).min(MAX_SYNTH_TOKENS_PER_EFFECT);
    if n == 0 {
        return false;
    }
    let label = kind.artifact_type().to_owned();
    for _ in 0..n {
        let oid = ObjectId(*ctx.next_oid);
        *ctx.next_oid = ctx.next_oid.saturating_add(1);
        let _ = ctx.obj_names.insert(oid, label.clone());
        let _ = ctx.obj_owners.insert(oid, params.controller);
        let _ = ctx.obj_is_token.insert(oid);
        ensure_zone_entry(ctx.state, ZoneKind::Battlefield, Some(params.controller)).push_top(oid);
        let _ = ctx.state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(&label),
                controller: params.controller,
                owner: params.controller,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: 0,
                toughness: 0,
                marked_damage: 0,
                is_creature: false,
            },
        );
    }
    true
}

fn remove_keyword_phrase(oid: ObjectId, raw: &str, ctx: &mut SynthExecCtx<'_>) -> bool {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return false;
    }
    let (rk, key, ext) = match norm.as_str() {
        "flying" => (Some(RulesKeyword::Flying), "flying", None),
        "first strike" | "firststrike" => (Some(RulesKeyword::FirstStrike), "firststrike", None),
        "double strike" | "doublestrike" => (
            None,
            "doublestrike",
            Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
        ),
        "deathtouch" => (Some(RulesKeyword::Deathtouch), "deathtouch", None),
        "lifelink" => (Some(RulesKeyword::Lifelink), "lifelink", None),
        "trample" => (Some(RulesKeyword::Trample), "trample", None),
        "vigilance" => (Some(RulesKeyword::Vigilance), "vigilance", None),
        "haste" => (Some(RulesKeyword::Haste), "haste", None),
        "reach" => (Some(RulesKeyword::Reach), "reach", None),
        "menace" => (Some(RulesKeyword::Menace), "menace", None),
        "indestructible" => (
            None,
            "indestructible",
            Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
        ),
        "hexproof" => (None, "hexproof", None),
        "shroud" => (None, "shroud", None),
        "defender" => (Some(RulesKeyword::Defender), "defender", None),
        "flash" => (None, "flash", None),
        _ => return false,
    };
    let mut changed = false;
    if let Some(k) = rk
        && let Some(set) = ctx.obj_keywords.get_mut(&oid)
    {
        changed |= set.remove(&k);
    }
    if let Some(names) = ctx.obj_keyword_names.get_mut(&oid) {
        changed |= names.remove(key);
    }
    if let Some(flag) = ext
        && let Some(cur) = ctx.obj_ext_keywords.get_mut(&oid)
        && cur.contains(flag)
    {
        let mut next = ExtendedCombatKeywords::NONE;
        for candidate in [
            ExtendedCombatKeywords::DOUBLE_STRIKE,
            ExtendedCombatKeywords::INDESTRUCTIBLE,
            ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER,
        ] {
            if candidate != flag && cur.contains(candidate) {
                next = next.union(candidate);
            }
        }
        *cur = next;
        changed = true;
    }
    changed
}

fn parse_mana_symbols_to_units(symbols: &str) -> Vec<(ManaUnit, u32)> {
    let mut out = Vec::new();
    let mut total = 0u32;
    let mut rest = symbols;
    while let Some(open) = rest.find('{') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            break;
        };
        let tok = after_open[..close].trim().to_ascii_uppercase();
        let entry = match tok.as_str() {
            "W" => Some((ManaUnit::Colored(Color::White), 1u32)),
            "U" => Some((ManaUnit::Colored(Color::Blue), 1u32)),
            "B" => Some((ManaUnit::Colored(Color::Black), 1u32)),
            "R" => Some((ManaUnit::Colored(Color::Red), 1u32)),
            "G" => Some((ManaUnit::Colored(Color::Green), 1u32)),
            "C" => Some((ManaUnit::Colorless, 1u32)),
            other => other
                .parse::<u32>()
                .ok()
                .filter(|&n| n > 0)
                .map(|n| (ManaUnit::Colorless, n)),
        };
        if let Some((unit, amt)) = entry {
            let capped = amt.min(MAX_SYNTH_MANA_PER_EFFECT.saturating_sub(total));
            if capped > 0 {
                out.push((unit, capped));
                total = total.saturating_add(capped);
            }
        }
        rest = &after_open[close + 1..];
    }
    out
}

fn apply_keyword_phrase_to_sets(
    raw: &str,
    keywords: &mut Vec<RulesKeyword>,
    keyword_names: &mut BTreeSet<String>,
    ext_keywords: &mut ExtendedCombatKeywords,
) -> bool {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return false;
    }
    let (rk, key, ext) = match norm.as_str() {
        "flying" => (Some(RulesKeyword::Flying), "flying", None),
        "first strike" | "firststrike" => (Some(RulesKeyword::FirstStrike), "firststrike", None),
        "double strike" | "doublestrike" => (
            None,
            "doublestrike",
            Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
        ),
        "deathtouch" => (Some(RulesKeyword::Deathtouch), "deathtouch", None),
        "lifelink" => (Some(RulesKeyword::Lifelink), "lifelink", None),
        "trample" => (Some(RulesKeyword::Trample), "trample", None),
        "vigilance" => (Some(RulesKeyword::Vigilance), "vigilance", None),
        "haste" => (Some(RulesKeyword::Haste), "haste", None),
        "reach" => (Some(RulesKeyword::Reach), "reach", None),
        "menace" => (Some(RulesKeyword::Menace), "menace", None),
        "indestructible" => (
            None,
            "indestructible",
            Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
        ),
        "hexproof" => (None, "hexproof", None),
        "shroud" => (None, "shroud", None),
        "defender" => (Some(RulesKeyword::Defender), "defender", None),
        "flash" => (None, "flash", None),
        _ => return false,
    };
    let mut changed = false;
    if let Some(k) = rk
        && !keywords.contains(&k)
    {
        keywords.push(k);
        changed = true;
    }
    if keyword_names.insert(key.to_owned()) {
        changed = true;
    }
    if let Some(flag) = ext {
        let next = ext_keywords.union(flag);
        if next != *ext_keywords {
            *ext_keywords = next;
            changed = true;
        }
    }
    changed
}

fn grant_keyword_phrase(oid: ObjectId, raw: &str, ctx: &mut SynthExecCtx<'_>) -> bool {
    let mut kw_vec: Vec<RulesKeyword> = ctx
        .obj_keywords
        .get(&oid)
        .map(|s| s.iter().copied().collect())
        .unwrap_or_default();
    let kw_names = ctx.obj_keyword_names.entry(oid).or_default();
    let ext = ctx.obj_ext_keywords.entry(oid).or_default();
    let changed = apply_keyword_phrase_to_sets(raw, &mut kw_vec, kw_names, ext);
    if changed {
        let _ = ctx.obj_keywords.insert(oid, kw_vec.into_iter().collect());
    }
    changed
}

fn resolve_amount(amount: &EffectAmount) -> Option<u32> {
    match amount {
        EffectAmount::Fixed(n) => Some(*n),
        EffectAmount::VariableX | EffectAmount::EachMatching(_) => None,
    }
}

fn resolve_affected_players(target: &str, params: &SynthTargetParams<'_>) -> Vec<PlayerId> {
    let norm = target.to_ascii_lowercase();
    if norm.contains("each player") {
        return params.players.to_vec();
    }
    if norm.contains("each opponent") {
        return params
            .players
            .iter()
            .copied()
            .filter(|&p| p != params.controller)
            .collect();
    }
    resolve_target_player(target, params).into_iter().collect()
}

const CREATURE_FILTER_EXCLUSIONS: &[&str] = &[
    "other",
    "non",
    "with ",
    "without ",
    "power",
    "toughness",
    "mana value",
    "you don't control",
    "you control",
    "your opponents control",
    "opponent",
    "that isn't",
    "token",
    "artifact",
    "enchantment",
    "land",
    "planeswalker",
    "tapped",
    "untapped",
    "attacking",
    "blocking",
];

fn has_creature_filter_exclusion(norm: &str) -> bool {
    CREATURE_FILTER_EXCLUSIONS
        .iter()
        .any(|kw| norm.contains(kw))
}

const TEAM_FILTER_EXCLUSIONS: &[&str] = &[
    "with ",
    "without ",
    "non",
    "power",
    "toughness",
    "mana value",
    "that ",
    "token",
    "artifact",
    "enchantment",
    "land",
    "planeswalker",
    "tapped",
    "untapped",
    "attacking",
    "blocking",
];

fn has_team_filter_exclusion(norm: &str) -> bool {
    TEAM_FILTER_EXCLUSIONS.iter().any(|kw| norm.contains(kw))
}

fn is_self_permanent_phrase(norm: &str) -> bool {
    contains_word(norm, "this")
        || contains_word(norm, "itself")
        || norm.contains("{this}")
        || (contains_word(norm, "it") && !norm.contains("target"))
}

fn normalize_target_card_name(raw: &str) -> String {
    raw.split(':')
        .next()
        .unwrap_or(raw)
        .split('^')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_ascii_lowercase()
}

fn resolve_opp_controllers(norm_t: &str, params: &SynthTargetParams<'_>) -> Option<Vec<PlayerId>> {
    if norm_t.contains("target opponent") {
        let tp = match params.target_player {
            Some(p) if p != params.controller => p,
            Some(_) => return Some(Vec::new()),
            None => params.opp,
        };
        return Some(vec![tp]);
    }
    if norm_t.contains("an opponent") || norm_t.contains("your opponents") {
        return Some(
            params
                .players
                .iter()
                .copied()
                .filter(|&p| p != params.controller)
                .collect(),
        );
    }
    None
}

fn resolve_tap_targets(
    norm_t: &str,
    params: &SynthTargetParams<'_>,
    state: &GameState,
) -> Vec<ObjectId> {
    let is_opp_creatures = norm_t.contains("creatures your opponents control")
        || norm_t.contains("creatures target opponent controls")
        || norm_t.contains("creatures an opponent controls");
    if is_opp_creatures {
        if has_team_filter_exclusion(norm_t) {
            return Vec::new();
        }
        let Some(opps) = resolve_opp_controllers(norm_t, params) else {
            return Vec::new();
        };
        return state
            .permanents
            .values()
            .filter(|p| opps.contains(&p.controller) && p.is_creature)
            .map(|p| p.object_id)
            .collect();
    }
    let is_opp_perms = norm_t.contains("permanents your opponents control")
        || norm_t.contains("permanents target opponent controls");
    if is_opp_perms {
        if has_team_filter_exclusion(norm_t) {
            return Vec::new();
        }
        let Some(opps) = resolve_opp_controllers(norm_t, params) else {
            return Vec::new();
        };
        return state
            .permanents
            .values()
            .filter(|p| opps.contains(&p.controller))
            .map(|p| p.object_id)
            .collect();
    }
    if norm_t.contains("all permanents you control")
        || norm_t.contains("each permanent you control")
        || norm_t.contains("permanents you control")
    {
        if has_team_filter_exclusion(norm_t) {
            return Vec::new();
        }
        return state
            .permanents
            .values()
            .filter(|p| p.controller == params.controller)
            .map(|p| p.object_id)
            .collect();
    }
    if norm_t.contains("all permanents") || norm_t.contains("each permanent") {
        if has_creature_filter_exclusion(norm_t) {
            return Vec::new();
        }
        return state.permanents.values().map(|p| p.object_id).collect();
    }
    if norm_t.contains("each creature")
        || norm_t.contains("all creatures")
        || norm_t.contains("creatures you control")
    {
        return resolve_counter_or_pump_targets(norm_t, params, state)
            .into_iter()
            .filter(|oid| state.permanents.get(oid).is_some_and(|p| p.is_creature))
            .collect();
    }
    let single = if is_self_permanent_phrase(norm_t) {
        params.source_oid
    } else {
        params.target_perm
    };
    single
        .into_iter()
        .filter(|oid| state.permanents.contains_key(oid))
        .collect()
}

fn resolve_counter_or_pump_targets(
    norm_t: &str,
    params: &SynthTargetParams<'_>,
    state: &GameState,
) -> Vec<ObjectId> {
    let is_opp_team = norm_t.contains("creatures your opponents control")
        || norm_t.contains("creatures target opponent controls")
        || norm_t.contains("creatures an opponent controls");
    if is_opp_team {
        if has_team_filter_exclusion(norm_t) {
            return Vec::new();
        }
        let Some(opps) = resolve_opp_controllers(norm_t, params) else {
            return Vec::new();
        };
        return state
            .permanents
            .values()
            .filter(|p| opps.contains(&p.controller) && p.is_creature)
            .map(|p| p.object_id)
            .collect();
    }
    let is_team = norm_t.contains("creatures you control")
        || norm_t.contains("each creature you control")
        || norm_t.contains("each other creature you control")
        || norm_t.contains("all creatures you control")
        || norm_t.contains("all other creatures you control");
    if is_team {
        if has_team_filter_exclusion(norm_t) {
            return Vec::new();
        }
        let exclude_self = norm_t.contains("other creature");
        return state
            .permanents
            .values()
            .filter(|p| p.controller == params.controller && p.is_creature)
            .filter(|p| !exclude_self || Some(p.object_id) != params.source_oid)
            .map(|p| p.object_id)
            .collect();
    }
    if norm_t.contains("each creature") || norm_t.contains("all creatures") {
        if has_creature_filter_exclusion(norm_t) {
            return Vec::new();
        }
        return state
            .permanents
            .values()
            .filter(|p| p.is_creature)
            .map(|p| p.object_id)
            .collect();
    }
    if norm_t.contains("each ") || norm_t.contains("all ") {
        return Vec::new();
    }
    let single = if is_self_permanent_phrase(norm_t) {
        params.source_oid
    } else if norm_t.contains("target") {
        params.target_perm
    } else {
        params.target_perm.or(params.source_oid)
    };
    single
        .into_iter()
        .filter(|oid| state.permanents.contains_key(oid))
        .collect()
}

fn card_name_matches_exact(candidate: &str, needle: &str) -> bool {
    candidate.trim().eq_ignore_ascii_case(needle.trim())
}

fn contains_word(haystack: &str, word: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

fn has_non_player_permanent_noun(norm: &str) -> bool {
    const PERM_NOUNS: &[&str] = &[
        "creature",
        "planeswalker",
        "permanent",
        "battle",
        "artifact",
        "enchantment",
        "land",
    ];
    let names_perm = PERM_NOUNS.iter().any(|n| norm.contains(n));
    if !names_perm {
        return false;
    }
    let also_names_player = norm.contains("or player")
        || norm.contains("or opponent")
        || norm.contains("each player")
        || norm.contains("each opponent")
        || norm.contains("and you")
        || norm.contains("any target");
    !also_names_player
}

fn resolve_target_player(target: &str, params: &SynthTargetParams<'_>) -> Option<PlayerId> {
    let norm = target.to_ascii_lowercase();
    // Never redirect non-player permanent phrases (e.g. "target creature you don't
    // control" or "creature an opponent controls") to a player's life total.
    if has_non_player_permanent_noun(&norm) {
        return None;
    }
    // Explicit "you" / "your" (word-matched) never gets overridden by target_player.
    if (contains_word(&norm, "you") || contains_word(&norm, "your"))
        && !norm.contains("each player")
    {
        return Some(params.controller);
    }
    if norm.contains("target opponent") {
        return match params.target_player {
            Some(tp) if tp != params.controller => Some(tp),
            Some(_) => None,
            None => Some(params.opp),
        };
    }
    if norm.contains("target player") || norm.contains("that player") {
        return params.target_player.or(Some(params.opp));
    }
    if norm.contains("opponent") || norm.contains("defending") {
        return Some(params.opp);
    }
    None
}

fn parse_synth_permanent_counter_kind(raw: &str) -> Option<CounterKind> {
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
    } else {
        // Poison counters are player counters (CR 122.1f / 704.5c), never permanent counters.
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
