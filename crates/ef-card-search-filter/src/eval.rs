//! Pure AST evaluator over [`SearchCard`].

use crate::types::{
    CardType, ColorSet, ColorTarget, CompareOp, IsFlag, QueryAst, QueryPredicate, SearchCard,
};

/// Evaluates whether `card` matches `ast`.
#[must_use]
pub fn matches_ast(card: &SearchCard, ast: &QueryAst) -> bool {
    match ast {
        QueryAst::MatchAll => true,
        QueryAst::Predicate(pred) => matches_predicate(card, pred),
        QueryAst::Not(inner) => !matches_ast(card, inner),
        QueryAst::And(items) => items.iter().all(|item| matches_ast(card, item)),
        QueryAst::Or(items) => items.iter().any(|item| matches_ast(card, item)),
    }
}

fn matches_predicate(card: &SearchCard, pred: &QueryPredicate) -> bool {
    match pred {
        QueryPredicate::Text { value } => {
            let needle = value.to_lowercase();
            card.name.to_lowercase().contains(&needle)
                || card.type_line.to_lowercase().contains(&needle)
                || card.oracle_text.to_lowercase().contains(&needle)
        }
        QueryPredicate::Color { op, target } => matches_colors(card.colors, *op, *target, false),
        QueryPredicate::ColorIdentity { op, target } => {
            matches_colors(card.color_identity, *op, *target, true)
        }
        QueryPredicate::Type { value } => {
            let needle = value.to_lowercase();
            card.type_line.to_lowercase().contains(&needle)
                || card
                    .supertypes
                    .iter()
                    .any(|s| s.to_lowercase().contains(&needle))
                || card
                    .subtypes
                    .iter()
                    .any(|s| s.to_lowercase().contains(&needle))
        }
        QueryPredicate::Oracle { value } => {
            let needle = value.to_lowercase();
            card.oracle_text.to_lowercase().contains(&needle)
        }
        QueryPredicate::ManaValue { op, value } => {
            let mv = i32::try_from(card.mana_value).unwrap_or(i32::MAX);
            compare_ord(mv, *op, *value)
        }
        QueryPredicate::Power { op, value } => card
            .power
            .as_deref()
            .and_then(parse_numeric_stat)
            .is_some_and(|p| compare_ord(p, *op, *value)),
        QueryPredicate::Toughness { op, value } => card
            .toughness
            .as_deref()
            .and_then(parse_numeric_stat)
            .is_some_and(|t| compare_ord(t, *op, *value)),
        QueryPredicate::Set { value } => card.set_code.eq_ignore_ascii_case(value),
        QueryPredicate::Rarity { op, value } => compare_ord(card.rarity, *op, *value),
        QueryPredicate::Is { flag } => matches_is_flag(card, *flag),
    }
}

fn matches_colors(
    card_colors: ColorSet,
    op: CompareOp,
    target: ColorTarget,
    colon_is_subset: bool,
) -> bool {
    match target {
        ColorTarget::Colorless => match op {
            CompareOp::Colon | CompareOp::Eq | CompareOp::Le => card_colors.is_empty(),
            CompareOp::Ne | CompareOp::Gt => !card_colors.is_empty(),
            CompareOp::Ge => true,
            CompareOp::Lt => false,
        },
        ColorTarget::Multicolor => match op {
            CompareOp::Colon | CompareOp::Eq => card_colors.is_multicolor(),
            CompareOp::Ne => !card_colors.is_multicolor(),
            CompareOp::Lt | CompareOp::Le | CompareOp::Gt | CompareOp::Ge => false,
        },
        ColorTarget::Colors(mask) => match op {
            CompareOp::Colon => {
                if colon_is_subset {
                    card_colors.is_subset_of(mask)
                } else {
                    card_colors.contains(mask)
                }
            }
            CompareOp::Eq => card_colors == mask,
            CompareOp::Ne => card_colors != mask,
            CompareOp::Lt => card_colors.is_subset_of(mask) && card_colors != mask,
            CompareOp::Le => card_colors.is_subset_of(mask),
            CompareOp::Gt => card_colors.contains(mask) && card_colors != mask,
            CompareOp::Ge => card_colors.contains(mask),
        },
    }
}

fn matches_is_flag(card: &SearchCard, flag: IsFlag) -> bool {
    match flag {
        IsFlag::Commander => card.is_commander(),
        IsFlag::Legendary => card.is_legendary(),
        IsFlag::Dfc => card.is_dfc(),
        IsFlag::Land => card.has_type(CardType::Land),
        IsFlag::Instant => card.has_type(CardType::Instant),
        IsFlag::Sorcery => card.has_type(CardType::Sorcery),
        IsFlag::Creature => card.has_type(CardType::Creature),
        IsFlag::Artifact => card.has_type(CardType::Artifact),
        IsFlag::Enchantment => card.has_type(CardType::Enchantment),
        IsFlag::Planeswalker => card.has_type(CardType::Planeswalker),
        IsFlag::Saga => card.is_saga(),
    }
}

fn compare_ord<T: Ord>(lhs: T, op: CompareOp, rhs: T) -> bool {
    match op {
        CompareOp::Colon | CompareOp::Eq => lhs == rhs,
        CompareOp::Ne => lhs != rhs,
        CompareOp::Lt => lhs < rhs,
        CompareOp::Le => lhs <= rhs,
        CompareOp::Gt => lhs > rhs,
        CompareOp::Ge => lhs >= rhs,
    }
}

fn parse_numeric_stat(raw: &str) -> Option<i32> {
    raw.trim().parse::<i32>().ok()
}
