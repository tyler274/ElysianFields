//! Core analyzer for Commander synergy graphs, combo detection, and Bracket 1-5 diagnostics.

use std::collections::{BTreeMap, BTreeSet};

use crate::digest::json_digest;
use crate::error::SynergyError;
use crate::types::{
    BPS_SCALE, BracketAssessment, BracketFlag, BracketFlagKind, CardRole, CardSynergyProfile,
    ComboLine, DeadCardNote, DeckRoleCounts, DetectedCombo, MAX_BRACKET, MIN_BRACKET,
    NearMissCombo, RoleRatioCheck, RoleRatioStatus, SynergyDiagnosticReport, SynergyEdge,
};

const WEIGHT_PER_SHARED_TAG_BPS: u32 = 2_000;
const COMPLEMENTARY_ROLE_BONUS_BPS: u32 = 1_000;

struct RoleTarget {
    role: CardRole,
    min_bps: u32,
    max_bps: u32,
    label: &'static str,
}

const ROLE_TARGETS: [RoleTarget; 5] = [
    RoleTarget {
        role: CardRole::Land,
        min_bps: 3_300,
        max_bps: 4_000,
        label: "lands",
    },
    RoleTarget {
        role: CardRole::Ramp,
        min_bps: 800,
        max_bps: 1_400,
        label: "ramp",
    },
    RoleTarget {
        role: CardRole::Draw,
        min_bps: 800,
        max_bps: 1_400,
        label: "card draw",
    },
    RoleTarget {
        role: CardRole::Removal,
        min_bps: 600,
        max_bps: 1_200,
        label: "spot removal",
    },
    RoleTarget {
        role: CardRole::BoardWipe,
        min_bps: 200,
        max_bps: 500,
        label: "board wipes",
    },
];

/// Analyzes a Commander deck's synergy graph, combos, dead cards, role ratios, and Bracket 1-5 rating.
///
/// The commander profile is always included in the analyzed card set. If the caller also
/// includes a card with the same `card_id` in `cards`, it is rejected as a duplicate so deck
/// construction mistakes surface explicitly.
pub fn analyze_commander_synergy(
    deck_name: &str,
    commander: &CardSynergyProfile,
    cards: &[CardSynergyProfile],
    combo_catalog: &[ComboLine],
) -> Result<SynergyDiagnosticReport, SynergyError> {
    let cleaned_deck_name = ef_core::spoiler_norm::strip_control_and_invisible(deck_name);
    let trimmed_deck_name = cleaned_deck_name.trim();
    if trimmed_deck_name.is_empty() {
        return Err(SynergyError::EmptyDeckName);
    }

    let deck_map = build_deck_map(commander, cards)?;
    validate_combo_catalog(combo_catalog)?;

    let deck_vec: Vec<&CardSynergyProfile> = deck_map.values().copied().collect();
    let card_count = u32::try_from(deck_vec.len()).unwrap_or(u32::MAX);

    let role_counts = compute_role_counts(&deck_vec);
    let role_checks = compute_role_checks(role_counts);

    let (edges, degree_map) = build_synergy_edges(&deck_vec);
    let dead_cards = find_dead_cards(&deck_vec, &commander.card_id, &degree_map);
    let (average_edge_weight_bps, synergy_density_bps) = compute_graph_metrics(&edges, card_count);

    let (present_combos, near_miss_combos) = detect_combos(&deck_map, combo_catalog);
    let bracket = assess_bracket(&deck_vec, role_counts, &present_combos);

    let mut report = SynergyDiagnosticReport {
        deck_name: trimmed_deck_name.to_owned(),
        commander_id: commander.card_id.clone(),
        commander_name: commander.name.clone(),
        card_count,
        role_counts,
        role_checks,
        edges,
        dead_cards,
        average_edge_weight_bps,
        synergy_density_bps,
        present_combos,
        near_miss_combos,
        bracket,
        digest_fnv1a64: 0,
    };

    report.digest_fnv1a64 = json_digest(&report)?;
    Ok(report)
}

/// Recomputes and verifies the FNV-1a 64-bit digest stored on `report`.
pub fn verify_report_digest(report: &SynergyDiagnosticReport) -> Result<bool, SynergyError> {
    let mut normalized = report.clone();
    normalized.digest_fnv1a64 = 0;
    let computed = json_digest(&normalized)?;
    Ok(computed == report.digest_fnv1a64)
}

fn validate_card_profile(card: &CardSynergyProfile) -> Result<(), SynergyError> {
    if ef_core::spoiler_norm::strip_control_and_invisible(&card.card_id)
        .trim()
        .is_empty()
    {
        return Err(SynergyError::EmptyCardId);
    }
    if ef_core::spoiler_norm::strip_control_and_invisible(&card.name)
        .trim()
        .is_empty()
    {
        return Err(SynergyError::EmptyCardName {
            card_id: card.card_id.clone(),
        });
    }
    Ok(())
}

fn build_deck_map<'a>(
    commander: &'a CardSynergyProfile,
    cards: &'a [CardSynergyProfile],
) -> Result<BTreeMap<&'a str, &'a CardSynergyProfile>, SynergyError> {
    validate_card_profile(commander)?;
    let mut deck_map: BTreeMap<&'a str, &'a CardSynergyProfile> = BTreeMap::new();
    let _ = deck_map.insert(commander.card_id.trim(), commander);

    for card in cards {
        validate_card_profile(card)?;
        if deck_map.insert(card.card_id.trim(), card).is_some() {
            return Err(SynergyError::DuplicateCardId {
                card_id: card.card_id.clone(),
            });
        }
    }
    Ok(deck_map)
}

fn validate_combo_catalog(combo_catalog: &[ComboLine]) -> Result<(), SynergyError> {
    let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
    for combo in combo_catalog {
        let cleaned_id = ef_core::spoiler_norm::strip_control_and_invisible(&combo.id);
        let trimmed_id = cleaned_id.trim();
        if trimmed_id.is_empty() {
            return Err(SynergyError::EmptyComboId);
        }
        if !seen_ids.insert(combo.id.trim()) {
            return Err(SynergyError::DuplicateComboId {
                combo_id: combo.id.clone(),
            });
        }
        if !(2..=3).contains(&combo.pieces.len()) {
            return Err(SynergyError::InvalidComboPieceCount {
                combo_id: combo.id.clone(),
                count: combo.pieces.len(),
            });
        }
        if !(MIN_BRACKET..=MAX_BRACKET).contains(&combo.bracket_impact) {
            return Err(SynergyError::InvalidBracketImpact {
                combo_id: combo.id.clone(),
                impact: combo.bracket_impact,
            });
        }
        let mut seen_pieces: BTreeSet<&str> = BTreeSet::new();
        for piece in &combo.pieces {
            let cleaned_piece = ef_core::spoiler_norm::strip_control_and_invisible(piece);
            if cleaned_piece.trim().is_empty() {
                return Err(SynergyError::EmptyCardId);
            }
            let trimmed_piece = piece.trim();
            if !seen_pieces.insert(trimmed_piece) {
                return Err(SynergyError::DuplicateComboPiece {
                    combo_id: combo.id.clone(),
                    piece_id: piece.clone(),
                });
            }
        }
    }
    Ok(())
}

fn compute_role_counts(cards: &[&CardSynergyProfile]) -> DeckRoleCounts {
    let mut counts = DeckRoleCounts {
        total_cards: u32::try_from(cards.len()).unwrap_or(u32::MAX),
        ..DeckRoleCounts::default()
    };

    for card in cards {
        for role in &card.roles {
            match role {
                CardRole::Land => counts.lands = counts.lands.saturating_add(1),
                CardRole::Ramp => counts.ramp = counts.ramp.saturating_add(1),
                CardRole::Draw => counts.draw = counts.draw.saturating_add(1),
                CardRole::Removal => counts.removal = counts.removal.saturating_add(1),
                CardRole::BoardWipe => counts.board_wipes = counts.board_wipes.saturating_add(1),
                CardRole::Tutor => counts.tutors = counts.tutors.saturating_add(1),
                CardRole::WinCon => counts.win_cons = counts.win_cons.saturating_add(1),
                CardRole::Protection => counts.protection = counts.protection.saturating_add(1),
                CardRole::Finisher => counts.finishers = counts.finishers.saturating_add(1),
                CardRole::ComboPiece => counts.combo_pieces = counts.combo_pieces.saturating_add(1),
                CardRole::GraveyardEnabler => {
                    counts.graveyard_enablers = counts.graveyard_enablers.saturating_add(1);
                }
                CardRole::TokenGen => counts.token_gens = counts.token_gens.saturating_add(1),
            }
        }
    }

    counts
}

fn ratio_bps(count: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    let numerator = u64::from(count).saturating_mul(u64::from(BPS_SCALE));
    let raw = numerator / u64::from(total);
    u32::try_from(raw.min(u64::from(BPS_SCALE))).unwrap_or(BPS_SCALE)
}

fn compute_role_checks(counts: DeckRoleCounts) -> Vec<RoleRatioCheck> {
    let mut checks = Vec::with_capacity(ROLE_TARGETS.len());
    for target in ROLE_TARGETS {
        let count = match target.role {
            CardRole::Land => counts.lands,
            CardRole::Ramp => counts.ramp,
            CardRole::Draw => counts.draw,
            CardRole::Removal => counts.removal,
            CardRole::BoardWipe => counts.board_wipes,
            CardRole::Tutor
            | CardRole::WinCon
            | CardRole::Protection
            | CardRole::Finisher
            | CardRole::ComboPiece
            | CardRole::GraveyardEnabler
            | CardRole::TokenGen => 0,
        };
        let actual_bps = ratio_bps(count, counts.total_cards);
        let (status, guidance) = if actual_bps < target.min_bps {
            (
                RoleRatioStatus::Deficient,
                format!(
                    "Below target {} ({} bps < {} bps); add more {} for consistency.",
                    target.label, actual_bps, target.min_bps, target.label
                ),
            )
        } else if actual_bps > target.max_bps {
            (
                RoleRatioStatus::Excess,
                format!(
                    "Above target {} ({} bps > {} bps); consider trimming {} for synergy slots.",
                    target.label, actual_bps, target.max_bps, target.label
                ),
            )
        } else {
            (
                RoleRatioStatus::Healthy,
                format!(
                    "Healthy {} density ({} bps within {}..={} bps).",
                    target.label, actual_bps, target.min_bps, target.max_bps
                ),
            )
        };

        checks.push(RoleRatioCheck {
            role: target.role,
            count,
            target_min_bps: target.min_bps,
            target_max_bps: target.max_bps,
            actual_bps,
            status,
            guidance,
        });
    }
    checks
}

fn complementary_bonus_bps(a: &CardSynergyProfile, b: &CardSynergyProfile) -> u32 {
    let a_gy = a.roles.contains(&CardRole::GraveyardEnabler);
    let b_gy = b.roles.contains(&CardRole::GraveyardEnabler);
    let a_payoff = a.roles.contains(&CardRole::ComboPiece) || a.roles.contains(&CardRole::WinCon);
    let b_payoff = b.roles.contains(&CardRole::ComboPiece) || b.roles.contains(&CardRole::WinCon);

    let gy_pair = (a_gy && b_payoff) || (b_gy && a_payoff);
    let token_pair = a.roles.contains(&CardRole::TokenGen) && b.roles.contains(&CardRole::TokenGen);

    if gy_pair || token_pair {
        COMPLEMENTARY_ROLE_BONUS_BPS
    } else {
        0
    }
}

fn build_synergy_edges<'a>(
    cards: &[&'a CardSynergyProfile],
) -> (Vec<SynergyEdge>, BTreeMap<&'a str, u32>) {
    let mut edges = Vec::new();
    let mut degree_map: BTreeMap<&'a str, u32> = BTreeMap::new();
    for card in cards {
        let _ = degree_map.insert(card.card_id.trim(), 0);
    }

    for (idx, a) in cards.iter().enumerate() {
        for b in cards.iter().skip(idx + 1) {
            let shared_tags: Vec<String> = a
                .tags
                .intersection(&b.tags)
                .map(|tag| tag.to_owned())
                .collect();

            let tag_count = u32::try_from(shared_tags.len()).unwrap_or(u32::MAX);
            let tag_weight = tag_count.saturating_mul(WEIGHT_PER_SHARED_TAG_BPS);
            let role_bonus = complementary_bonus_bps(a, b);
            let weight_bps = tag_weight.saturating_add(role_bonus).min(BPS_SCALE);

            if weight_bps == 0 {
                continue;
            }

            let (from, to) = if a.card_id <= b.card_id {
                (a.card_id.clone(), b.card_id.clone())
            } else {
                (b.card_id.clone(), a.card_id.clone())
            };

            edges.push(SynergyEdge {
                from,
                to,
                shared_tags,
                weight_bps,
            });

            if let Some(deg) = degree_map.get_mut(a.card_id.trim()) {
                *deg = deg.saturating_add(1);
            }
            if let Some(deg) = degree_map.get_mut(b.card_id.trim()) {
                *deg = deg.saturating_add(1);
            }
        }
    }

    edges.sort_by(|lhs, rhs| lhs.from.cmp(&rhs.from).then_with(|| lhs.to.cmp(&rhs.to)));
    (edges, degree_map)
}

fn find_dead_cards(
    cards: &[&CardSynergyProfile],
    commander_id: &str,
    degree_map: &BTreeMap<&str, u32>,
) -> Vec<DeadCardNote> {
    let mut dead_cards = Vec::new();
    for card in cards {
        if card.card_id == commander_id {
            continue;
        }
        let degree = degree_map.get(card.card_id.trim()).copied().unwrap_or(0);
        if degree == 0 && !card.has_staple_role() {
            dead_cards.push(DeadCardNote {
                card_id: card.card_id.clone(),
                name: card.name.clone(),
                reason: "Zero synergy edges and no staple role (ramp/draw/removal/wipe/tutor/protection/land).".to_owned(),
            });
        }
    }
    dead_cards.sort_by(|a, b| a.card_id.cmp(&b.card_id));
    dead_cards
}

fn compute_graph_metrics(edges: &[SynergyEdge], card_count: u32) -> (u32, u32) {
    let edge_count = u64::try_from(edges.len()).unwrap_or(u64::MAX);
    let total_weight: u64 = edges
        .iter()
        .map(|edge| u64::from(edge.weight_bps))
        .fold(0_u64, u64::saturating_add);
    let average_weight = total_weight
        .checked_div(edge_count)
        .map_or(0, |avg| u32::try_from(avg).unwrap_or(BPS_SCALE));

    let n = u64::from(card_count);
    let possible_edges = if n < 2 {
        0
    } else {
        n.saturating_mul(n - 1) / 2
    };
    let scaled = edge_count.saturating_mul(u64::from(BPS_SCALE));
    let density = scaled.checked_div(possible_edges).map_or(0, |raw| {
        u32::try_from(raw.min(u64::from(BPS_SCALE))).unwrap_or(BPS_SCALE)
    });

    (average_weight, density)
}

fn detect_combos(
    deck_map: &BTreeMap<&str, &CardSynergyProfile>,
    combo_catalog: &[ComboLine],
) -> (Vec<DetectedCombo>, Vec<NearMissCombo>) {
    let mut present_combos = Vec::new();
    let mut near_miss_combos = Vec::new();

    for combo in combo_catalog {
        let mut present: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();

        for piece in &combo.pieces {
            if deck_map.contains_key(piece.trim()) {
                present.push(piece.clone());
            } else {
                missing.push(piece.clone());
            }
        }
        present.sort();

        if missing.is_empty() {
            let piece_count = u8::try_from(combo.pieces.len()).unwrap_or(3);
            present_combos.push(DetectedCombo {
                combo_id: combo.id.clone(),
                name: combo.name.clone(),
                kind: combo.kind,
                piece_count,
                present_pieces: present,
                bracket_impact: combo.bracket_impact,
                description: combo.description.clone(),
            });
        } else if missing.len() == 1 {
            let missing_piece = missing.remove(0);
            near_miss_combos.push(NearMissCombo {
                combo_id: combo.id.clone(),
                name: combo.name.clone(),
                kind: combo.kind,
                present_pieces: present,
                missing_piece: missing_piece.clone(),
                bracket_impact: combo.bracket_impact,
                hint: format!(
                    "Add '{}' to complete the {} combo '{}'.",
                    missing_piece,
                    combo_kind_label(combo.kind),
                    combo.name
                ),
            });
        }
    }

    present_combos.sort_by(|a, b| a.combo_id.cmp(&b.combo_id));
    near_miss_combos.sort_by(|a, b| a.combo_id.cmp(&b.combo_id));

    (present_combos, near_miss_combos)
}

const fn combo_kind_label(kind: crate::types::ComboKind) -> &'static str {
    match kind {
        crate::types::ComboKind::InfiniteMana => "infinite mana",
        crate::types::ComboKind::InfiniteDamage => "infinite damage",
        crate::types::ComboKind::InfiniteTurns => "infinite turns",
        crate::types::ComboKind::InfiniteTokens => "infinite tokens",
        crate::types::ComboKind::Lock => "lock",
        crate::types::ComboKind::InstantWin => "instant win",
    }
}

fn assess_bracket(
    cards: &[&CardSynergyProfile],
    role_counts: DeckRoleCounts,
    present_combos: &[DetectedCombo],
) -> BracketAssessment {
    let mut game_changer_count: u32 = 0;
    let mut fast_mana_count: u32 = 0;
    let mut mass_land_denial_count: u32 = 0;
    let mut extra_turn_count: u32 = 0;

    for card in cards {
        if card.is_game_changer() {
            game_changer_count = game_changer_count.saturating_add(1);
        }
        if card.is_fast_mana() {
            fast_mana_count = fast_mana_count.saturating_add(1);
        }
        if card.is_mass_land_denial() {
            mass_land_denial_count = mass_land_denial_count.saturating_add(1);
        }
        if card.is_extra_turn() {
            extra_turn_count = extra_turn_count.saturating_add(1);
        }
    }

    let two_card_combo_count = u32::try_from(
        present_combos
            .iter()
            .filter(|combo| combo.piece_count == 2)
            .count(),
    )
    .unwrap_or(u32::MAX);
    let three_card_combo_count = u32::try_from(
        present_combos
            .iter()
            .filter(|combo| combo.piece_count == 3)
            .count(),
    )
    .unwrap_or(u32::MAX);
    let max_combo_impact = present_combos
        .iter()
        .map(|combo| combo.bracket_impact)
        .max()
        .unwrap_or(MIN_BRACKET);
    let tutor_count = role_counts.tutors;

    let mut flags = Vec::new();
    let mut recommended: u8 = if role_counts.total_cards >= 20
        && (role_counts.ramp >= 6 || role_counts.draw >= 6 || role_counts.removal >= 6)
    {
        2
    } else {
        1
    };

    if max_combo_impact > recommended {
        recommended = max_combo_impact;
    }

    if game_changer_count > 0 {
        let min_b = if game_changer_count >= 4 { 4 } else { 3 };
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::GameChangers,
            count: game_changer_count,
            min_bracket: min_b,
            summary: format!(
                "{game_changer_count} Game Changer card(s) detected (Bracket {min_b}+)."
            ),
        });
    }

    if fast_mana_count > 0 {
        let min_b = if fast_mana_count >= 2 { 4 } else { 3 };
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::FastMana,
            count: fast_mana_count,
            min_bracket: min_b,
            summary: format!("{fast_mana_count} fast mana piece(s) detected (Bracket {min_b}+)."),
        });
    }

    if mass_land_denial_count > 0 {
        recommended = recommended.max(4);
        flags.push(BracketFlag {
            kind: BracketFlagKind::MassLandDenial,
            count: mass_land_denial_count,
            min_bracket: 4,
            summary: format!(
                "{mass_land_denial_count} mass land denial card(s) detected (Bracket 4+)."
            ),
        });
    }

    if extra_turn_count > 0 {
        let min_b = if extra_turn_count >= 3 { 4 } else { 3 };
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::ExtraTurns,
            count: extra_turn_count,
            min_bracket: min_b,
            summary: format!(
                "{extra_turn_count} extra-turn effect(s) detected (Bracket {min_b}+)."
            ),
        });
    }

    if two_card_combo_count > 0 {
        let min_b = if two_card_combo_count >= 2 && (fast_mana_count > 0 || tutor_count >= 4) {
            4
        } else {
            3
        };
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::TwoCardCombos,
            count: two_card_combo_count,
            min_bracket: min_b,
            summary: format!(
                "{two_card_combo_count} present 2-card combo(s) detected (Bracket {min_b}+)."
            ),
        });
    }

    if three_card_combo_count > 0 {
        let min_b = 2;
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::ThreeCardCombos,
            count: three_card_combo_count,
            min_bracket: min_b,
            summary: format!(
                "{three_card_combo_count} present 3-card combo(s) detected (Bracket {min_b}+)."
            ),
        });
    }

    if tutor_count >= 4 {
        let min_b = if tutor_count >= 6 { 4 } else { 3 };
        recommended = recommended.max(min_b);
        flags.push(BracketFlag {
            kind: BracketFlagKind::Tutors,
            count: tutor_count,
            min_bracket: min_b,
            summary: format!(
                "{tutor_count} tutor(s) increase combo reliability (Bracket {min_b}+)."
            ),
        });
    }

    if two_card_combo_count >= 2
        && game_changer_count >= 4
        && fast_mana_count >= 2
        && tutor_count >= 4
    {
        recommended = MAX_BRACKET;
    }

    let reason = if flags.is_empty() {
        if recommended == 1 {
            "Bracket 1 (Exhibition): no Game Changers, fast mana, mass land denial, extra turns, or assembled combos.".to_owned()
        } else {
            "Bracket 2 (Core): focused staple ratios with no high-bracket flags or assembled combos.".to_owned()
        }
    } else {
        let joined: Vec<&str> = flags.iter().map(|flag| flag.summary.as_str()).collect();
        format!("Bracket {recommended}: {}", joined.join(" "))
    };

    BracketAssessment {
        recommended_bracket: recommended.clamp(MIN_BRACKET, MAX_BRACKET),
        game_changer_count,
        fast_mana_count,
        mass_land_denial_count,
        extra_turn_count,
        two_card_combo_count,
        three_card_combo_count,
        tutor_count,
        flags,
        reason,
    }
}
