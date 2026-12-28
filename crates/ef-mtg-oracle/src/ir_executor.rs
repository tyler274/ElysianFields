//! Deterministic offline interpreter/executor bridge for `ef_mtg_cards::effect_ir`.
//!
//! Executes compiled [`CardEffectIr`] nodes against a bounded, serializable
//! [`IrExecutionContext`] using strictly saturating integer arithmetic, bounded
//! token caps, and deterministic 64-bit digest receipts.

use ef_mtg_cards::{
    CardEffectIr, CardEffectIrReport, EffectIr, FilterIr, compile_oracle_text_to_ir,
};
use ef_mtg_rules::{GameState, PlayerId};
use serde::{Deserialize, Serialize};

/// Hard per-execution token creation ceiling preventing unbounded board blow-ups.
pub const MAX_IR_TOKENS_PER_EFFECT: u32 = 1_000;

/// Hard cumulative token ceiling maintained inside [`IrExecutionContext`].
pub const MAX_IR_TOTAL_TOKENS: u32 = 10_000;

/// Hard upper bound on recursive sequence nesting executed by the interpreter.
pub const MAX_IR_SEQUENCE_DEPTH: usize = 16;

/// Target reference supplied to [`execute_card_effect_ir`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IrTargetRef {
    None,
    Player(u8),
    Permanent(u64),
    Spell(u64),
}

/// Event kind emitted inside [`IrExecutionReceipt::events`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IrExecutionEvent {
    Destroyed {
        filter: FilterIr,
        all: bool,
        can_regenerate: bool,
    },
    Exiled {
        filter: FilterIr,
        all: bool,
    },
    Bounced {
        filter: FilterIr,
        overload_all: bool,
    },
    Damaged {
        amount: u32,
        target: IrTargetRef,
    },
    DrewCards {
        count: u32,
    },
    Scried {
        count: u32,
    },
    Surveiled {
        count: u32,
    },
    Milled {
        count: u32,
    },
    AddedMana {
        symbols: Vec<String>,
    },
    AddedAnyColorMana {
        count: u32,
        commander_identity: bool,
    },
    RampedLand {
        basic_only: bool,
        count: u8,
        tapped: bool,
    },
    CounteredSpell {
        noncreature_only: bool,
        target: IrTargetRef,
    },
    GainedLife {
        amount: u32,
    },
    LostLife {
        amount: u32,
    },
    CreatedToken {
        name: String,
        count: u32,
    },
    ModifiedPt {
        power_delta: i32,
        toughness_delta: i32,
        anthem: bool,
    },
    AddedCounters {
        label: String,
        count: u32,
    },
    ReturnedFromGraveyard {
        filter: FilterIr,
    },
    MarkedUncounterable,
    EnabledNoMaxHandSize,
    UntappedPermanent,
    PreventedDamage,
    RemovedAllAbilities,
    TappedPermanent,
    Fought,
    TaxDeferred {
        tax_mana: String,
    },
    StaticRegistered {
        kind: String,
    },
    ReplacementRegistered {
        event: String,
    },
    KeywordRegistered {
        name: String,
    },
    TriggerRegistered {
        event: String,
    },
}

/// Bounded deterministic execution state mutated by [`execute_card_effect_ir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrExecutionContext {
    pub controller_life: i32,
    pub opponent_life: i32,
    pub cards_in_hand: u32,
    pub lands_on_battlefield: u32,
    pub tokens_on_battlefield: u32,
    pub mana_pool_total: u32,
    pub graveyard_count: u32,
    pub exile_count: u32,
    pub counters_placed: u32,
    pub spells_countered: u32,
    pub scried_total: u32,
    pub surveiled_total: u32,
    pub milled_total: u32,
    pub power_buff_total: i32,
    pub toughness_buff_total: i32,
    pub no_max_hand_size: bool,
    pub selected_modal_indices: Vec<usize>,
    pub tax_paid: bool,
}

impl Default for IrExecutionContext {
    fn default() -> Self {
        Self {
            controller_life: 40,
            opponent_life: 40,
            cards_in_hand: 7,
            lands_on_battlefield: 3,
            tokens_on_battlefield: 0,
            mana_pool_total: 0,
            graveyard_count: 0,
            exile_count: 0,
            counters_placed: 0,
            spells_countered: 0,
            scried_total: 0,
            surveiled_total: 0,
            milled_total: 0,
            power_buff_total: 0,
            toughness_buff_total: 0,
            no_max_hand_size: false,
            selected_modal_indices: vec![0],
            tax_paid: false,
        }
    }
}

/// Deterministic summary receipt emitted by [`execute_card_effect_ir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrExecutionReceipt {
    pub effects_executed: usize,
    pub events: Vec<IrExecutionEvent>,
    pub controller_life_after: i32,
    pub opponent_life_after: i32,
    pub tokens_after: u32,
    pub mana_pool_after: u32,
    pub receipt_digest: u64,
}

/// Executes compiled [`CardEffectIr`] nodes deterministically against `ctx`.
#[must_use]
pub fn execute_card_effect_ir(
    ir: &CardEffectIr,
    ctx: &mut IrExecutionContext,
    target: IrTargetRef,
) -> IrExecutionReceipt {
    let mut events = Vec::new();
    let mut effects_executed = 0usize;

    for kw in &ir.keywords {
        events.push(IrExecutionEvent::KeywordRegistered {
            name: kw.name.clone(),
        });
    }
    for st in &ir.statics {
        if st.kind == "hand_size" {
            ctx.no_max_hand_size = true;
            events.push(IrExecutionEvent::EnabledNoMaxHandSize);
        } else {
            events.push(IrExecutionEvent::StaticRegistered {
                kind: st.kind.clone(),
            });
        }
    }
    for rep in &ir.replacements {
        events.push(IrExecutionEvent::ReplacementRegistered {
            event: rep.event.clone(),
        });
    }
    for trig in &ir.triggers {
        events.push(IrExecutionEvent::TriggerRegistered {
            event: format!("{:?}", trig.event),
        });
    }

    for eff in &ir.spell_effects {
        exec_effect(eff, ctx, target, 0, &mut events, &mut effects_executed);
    }

    let selected_modes = ctx.selected_modal_indices.clone();
    for modal in &ir.modals {
        let take = usize::from(modal.choose_count.max(1));
        let mut chosen = 0usize;
        for &idx in &selected_modes {
            if chosen >= take {
                break;
            }
            if let Some(branch) = modal.modes.get(idx) {
                for eff in branch {
                    exec_effect(eff, ctx, target, 0, &mut events, &mut effects_executed);
                }
                chosen += 1;
            }
        }
        if chosen == 0
            && let Some(first) = modal.modes.first()
        {
            for eff in first {
                exec_effect(eff, ctx, target, 0, &mut events, &mut effects_executed);
            }
        }
    }

    for act in &ir.activated {
        for eff in &act.effects {
            exec_effect(eff, ctx, target, 0, &mut events, &mut effects_executed);
        }
    }

    let receipt_digest = compute_receipt_digest(ctx, effects_executed, &events);
    IrExecutionReceipt {
        effects_executed,
        events,
        controller_life_after: ctx.controller_life,
        opponent_life_after: ctx.opponent_life,
        tokens_after: ctx.tokens_on_battlefield,
        mana_pool_after: ctx.mana_pool_total,
        receipt_digest,
    }
}

fn exec_effect(
    eff: &EffectIr,
    ctx: &mut IrExecutionContext,
    target: IrTargetRef,
    depth: usize,
    events: &mut Vec<IrExecutionEvent>,
    executed: &mut usize,
) {
    if depth >= MAX_IR_SEQUENCE_DEPTH {
        return;
    }
    *executed = executed.saturating_add(1);

    match eff {
        EffectIr::Destroy {
            filter,
            can_regenerate,
        } => {
            ctx.graveyard_count = ctx.graveyard_count.saturating_add(1);
            events.push(IrExecutionEvent::Destroyed {
                filter: filter.clone(),
                all: false,
                can_regenerate: *can_regenerate,
            });
        }
        EffectIr::DestroyAll {
            filter,
            can_regenerate,
        } => {
            ctx.graveyard_count = ctx.graveyard_count.saturating_add(1);
            events.push(IrExecutionEvent::Destroyed {
                filter: filter.clone(),
                all: true,
                can_regenerate: *can_regenerate,
            });
        }
        EffectIr::Exile { filter } => {
            ctx.exile_count = ctx.exile_count.saturating_add(1);
            events.push(IrExecutionEvent::Exiled {
                filter: filter.clone(),
                all: false,
            });
        }
        EffectIr::ExileAll { filter } => {
            ctx.exile_count = ctx.exile_count.saturating_add(1);
            events.push(IrExecutionEvent::Exiled {
                filter: filter.clone(),
                all: true,
            });
        }
        EffectIr::Bounce {
            filter,
            overload_all,
        } => {
            ctx.cards_in_hand = ctx.cards_in_hand.saturating_add(1);
            events.push(IrExecutionEvent::Bounced {
                filter: filter.clone(),
                overload_all: *overload_all,
            });
        }
        EffectIr::DealDamage { amount, .. } => {
            let amt_i32 = i32::try_from(*amount).unwrap_or(i32::MAX);
            ctx.opponent_life = ctx.opponent_life.saturating_sub(amt_i32);
            events.push(IrExecutionEvent::Damaged {
                amount: *amount,
                target,
            });
        }
        EffectIr::DrawCards { count, .. } => {
            ctx.cards_in_hand = ctx.cards_in_hand.saturating_add(*count);
            events.push(IrExecutionEvent::DrewCards { count: *count });
        }
        EffectIr::Scry { count } => {
            ctx.scried_total = ctx.scried_total.saturating_add(*count);
            events.push(IrExecutionEvent::Scried { count: *count });
        }
        EffectIr::Surveil { count } => {
            ctx.surveiled_total = ctx.surveiled_total.saturating_add(*count);
            events.push(IrExecutionEvent::Surveiled { count: *count });
        }
        EffectIr::Mill { count } => {
            ctx.milled_total = ctx.milled_total.saturating_add(*count);
            ctx.graveyard_count = ctx.graveyard_count.saturating_add(*count);
            events.push(IrExecutionEvent::Milled { count: *count });
        }
        EffectIr::AddMana { symbols } => {
            let add_n = u32::try_from(symbols.len()).unwrap_or(u32::MAX);
            ctx.mana_pool_total = ctx.mana_pool_total.saturating_add(add_n);
            events.push(IrExecutionEvent::AddedMana {
                symbols: symbols.clone(),
            });
        }
        EffectIr::AddAnyColorMana {
            count,
            commander_identity,
        } => {
            ctx.mana_pool_total = ctx.mana_pool_total.saturating_add(*count);
            events.push(IrExecutionEvent::AddedAnyColorMana {
                count: *count,
                commander_identity: *commander_identity,
            });
        }
        EffectIr::SearchLandRamp {
            basic_only,
            count,
            tapped,
            to_hand_extra,
        } => {
            let bf_add = if *to_hand_extra && *count > 1 {
                u32::from(*count - 1)
            } else {
                u32::from(*count)
            };
            ctx.lands_on_battlefield = ctx.lands_on_battlefield.saturating_add(bf_add);
            if *to_hand_extra && *count > 1 {
                ctx.cards_in_hand = ctx.cards_in_hand.saturating_add(1);
            }
            events.push(IrExecutionEvent::RampedLand {
                basic_only: *basic_only,
                count: *count,
                tapped: *tapped,
            });
        }
        EffectIr::CounterSpell { noncreature_only } => {
            ctx.spells_countered = ctx.spells_countered.saturating_add(1);
            events.push(IrExecutionEvent::CounteredSpell {
                noncreature_only: *noncreature_only,
                target,
            });
        }
        EffectIr::GainLife { amount, .. } => {
            let amt = amount.unwrap_or(1);
            let amt_i32 = i32::try_from(amt).unwrap_or(i32::MAX);
            ctx.controller_life = ctx.controller_life.saturating_add(amt_i32);
            events.push(IrExecutionEvent::GainedLife { amount: amt });
        }
        EffectIr::LoseLife { amount } => {
            let amt_i32 = i32::try_from(*amount).unwrap_or(i32::MAX);
            ctx.controller_life = ctx.controller_life.saturating_sub(amt_i32);
            events.push(IrExecutionEvent::LostLife { amount: *amount });
        }
        EffectIr::CreateToken { name, count } => {
            let bounded = (*count).min(MAX_IR_TOKENS_PER_EFFECT);
            let headroom = MAX_IR_TOTAL_TOKENS.saturating_sub(ctx.tokens_on_battlefield);
            let created = bounded.min(headroom);
            ctx.tokens_on_battlefield = ctx.tokens_on_battlefield.saturating_add(created);
            events.push(IrExecutionEvent::CreatedToken {
                name: name.clone(),
                count: created,
            });
        }
        EffectIr::ModifyPt {
            power_delta,
            toughness_delta,
            anthem,
        } => {
            ctx.power_buff_total = ctx.power_buff_total.saturating_add(*power_delta);
            ctx.toughness_buff_total = ctx.toughness_buff_total.saturating_add(*toughness_delta);
            events.push(IrExecutionEvent::ModifiedPt {
                power_delta: *power_delta,
                toughness_delta: *toughness_delta,
                anthem: *anthem,
            });
        }
        EffectIr::AddCounters { label, count } => {
            ctx.counters_placed = ctx.counters_placed.saturating_add(*count);
            events.push(IrExecutionEvent::AddedCounters {
                label: label.clone(),
                count: *count,
            });
        }
        EffectIr::ReturnFromGraveyard { filter } => {
            ctx.graveyard_count = ctx.graveyard_count.saturating_sub(1);
            ctx.cards_in_hand = ctx.cards_in_hand.saturating_add(1);
            events.push(IrExecutionEvent::ReturnedFromGraveyard {
                filter: filter.clone(),
            });
        }
        EffectIr::CantBeCountered => events.push(IrExecutionEvent::MarkedUncounterable),
        EffectIr::NoMaxHandSize => {
            ctx.no_max_hand_size = true;
            events.push(IrExecutionEvent::EnabledNoMaxHandSize);
        }
        EffectIr::UntapPermanent => events.push(IrExecutionEvent::UntappedPermanent),
        EffectIr::PreventDamage => events.push(IrExecutionEvent::PreventedDamage),
        EffectIr::LoseAllAbilities => events.push(IrExecutionEvent::RemovedAllAbilities),
        EffectIr::TapPermanent => events.push(IrExecutionEvent::TappedPermanent),
        EffectIr::Fight => events.push(IrExecutionEvent::Fought),
        EffectIr::TaxOrEffect { tax_mana, effect } => {
            if ctx.tax_paid {
                events.push(IrExecutionEvent::TaxDeferred {
                    tax_mana: tax_mana.clone(),
                });
            } else {
                exec_effect(effect, ctx, target, depth + 1, events, executed);
            }
        }
        EffectIr::Sequence(items) => {
            for item in items {
                exec_effect(item, ctx, target, depth + 1, events, executed);
            }
        }
    }
}

fn compute_receipt_digest(
    ctx: &IrExecutionContext,
    effects_executed: usize,
    events: &[IrExecutionEvent],
) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(&mut hash, &ctx.controller_life.to_le_bytes());
    feed(&mut hash, &ctx.opponent_life.to_le_bytes());
    feed(&mut hash, &ctx.cards_in_hand.to_le_bytes());
    feed(&mut hash, &ctx.lands_on_battlefield.to_le_bytes());
    feed(&mut hash, &ctx.tokens_on_battlefield.to_le_bytes());
    feed(&mut hash, &ctx.mana_pool_total.to_le_bytes());
    feed(&mut hash, &ctx.graveyard_count.to_le_bytes());
    feed(&mut hash, &ctx.exile_count.to_le_bytes());
    feed(&mut hash, &ctx.counters_placed.to_le_bytes());
    feed(&mut hash, &ctx.spells_countered.to_le_bytes());
    feed(&mut hash, &(effects_executed as u64).to_le_bytes());
    feed(&mut hash, &(events.len() as u64).to_le_bytes());
    hash
}

/// Compiles `oracle_text` into [`CardEffectIr`] and immediately executes it
/// against `ctx` using deterministic saturating arithmetic.
#[must_use]
pub fn execute_oracle_text_ir(
    oracle_text: &str,
    ctx: &mut IrExecutionContext,
    target: IrTargetRef,
) -> (CardEffectIrReport, IrExecutionReceipt) {
    let report = compile_oracle_text_to_ir(oracle_text);
    let receipt = execute_card_effect_ir(&report.ir, ctx, target);
    (report, receipt)
}

/// Applies life-total deltas recorded in `receipt` directly onto `state`.
pub fn apply_ir_receipt_to_game_state(
    receipt: &IrExecutionReceipt,
    state: &mut GameState,
    controller: PlayerId,
    opponent: PlayerId,
) {
    for ev in &receipt.events {
        match ev {
            IrExecutionEvent::Damaged { amount, .. } => {
                let dmg = i32::try_from(*amount).unwrap_or(i32::MAX);
                if let Some(p) = state.players.get_mut(&opponent) {
                    p.life = p.life.saturating_sub(dmg);
                }
            }
            IrExecutionEvent::GainedLife { amount } => {
                let gain = i32::try_from(*amount).unwrap_or(i32::MAX);
                if let Some(p) = state.players.get_mut(&controller) {
                    p.life = p.life.saturating_add(gain);
                }
            }
            IrExecutionEvent::LostLife { amount } => {
                let loss = i32::try_from(*amount).unwrap_or(i32::MAX);
                if let Some(p) = state.players.get_mut(&controller) {
                    p.life = p.life.saturating_sub(loss);
                }
            }
            _ => {}
        }
    }
}
