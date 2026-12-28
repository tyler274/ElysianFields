//! Deterministic decklist diff engine, curve/pip deltas, legality checks, and text renderer.

use std::collections::BTreeMap;

use crate::codec::canonicalize_deck;
use crate::digest::json_digest;
use crate::error::ShareDiffError;
use crate::types::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_G, COLOR_IDENTITY_R, COLOR_IDENTITY_U, COLOR_IDENTITY_W,
    COLOR_IDENTITY_WUBRG_MASK, ColorPips, DeckCard, DeckDiffReport, DeckFormat, DeckSection,
    DeckSnapshot, DeckWarning, DiffKind, DiffRow, DiffSummary, MANA_CURVE_BUCKETS, SectionCounts,
    WarningCode, WarningSeverity, normalize_card_name,
};

#[derive(Debug, Clone)]
struct CardGroup {
    display_name: String,
    before: [u16; 4],
    after: [u16; 4],
    meta: DeckCard,
}

#[derive(Debug, Default)]
struct DeckMetrics {
    section_counts: SectionCounts,
    land_count: u32,
    nonland_count: u32,
    mana_curve: [u32; MANA_CURVE_BUCKETS],
    mana_value_sum: u64,
    color_pips: ColorPips,
    game_changers: u32,
}

/// Computes a deterministic, pure-integer diff between `before` and `after`.
///
/// Both snapshots are canonicalized (duplicate entries within a section are merged
/// by summing quantities). Section moves are detected by pairing per-section deficits
/// against surpluses for the same normalized card name in canonical section order.
pub fn diff_decks(
    before: &DeckSnapshot,
    after: &DeckSnapshot,
) -> Result<DeckDiffReport, ShareDiffError> {
    let before_canon = canonicalize_deck(before)?;
    let after_canon = canonicalize_deck(after)?;

    let before_digest = json_digest(&before_canon)?;
    let after_digest = json_digest(&after_canon)?;

    let before_metrics = compute_metrics(&before_canon);
    let after_metrics = compute_metrics(&after_canon);

    let mut groups: BTreeMap<String, CardGroup> = BTreeMap::new();
    for card in &before_canon.cards {
        let norm = normalize_card_name(&card.name);
        let group = groups.entry(norm).or_insert_with(|| CardGroup {
            display_name: card.name.clone(),
            before: [0; 4],
            after: [0; 4],
            meta: card.clone(),
        });
        group.before[card.section.tag() as usize] =
            group.before[card.section.tag() as usize].saturating_add(card.quantity);
    }

    for card in &after_canon.cards {
        let norm = normalize_card_name(&card.name);
        let group = groups.entry(norm).or_insert_with(|| CardGroup {
            display_name: card.name.clone(),
            before: [0; 4],
            after: [0; 4],
            meta: card.clone(),
        });
        group.display_name.clone_from(&card.name);
        group.meta = card.clone();
        group.after[card.section.tag() as usize] =
            group.after[card.section.tag() as usize].saturating_add(card.quantity);
    }

    let mut rows: Vec<DiffRow> = Vec::new();
    let mut added_rows: u32 = 0;
    let mut removed_rows: u32 = 0;
    let mut quantity_changed_rows: u32 = 0;
    let mut moved_section_rows: u32 = 0;
    let mut unchanged_entries: u32 = 0;

    for (norm, group) in groups {
        let mut deficits: Vec<(DeckSection, u16)> = Vec::new();
        let mut surpluses: Vec<(DeckSection, u16)> = Vec::new();

        for section in DeckSection::ALL {
            let idx = section.tag() as usize;
            let b_qty = group.before[idx];
            let a_qty = group.after[idx];
            if b_qty > a_qty {
                deficits.push((section, b_qty - a_qty));
            } else if a_qty > b_qty {
                surpluses.push((section, a_qty - b_qty));
            } else if b_qty > 0 {
                unchanged_entries = unchanged_entries.saturating_add(1);
            }
        }

        // Pair deficits against surpluses in canonical section order to classify moves.
        let mut d_idx = 0usize;
        let mut s_idx = 0usize;
        while d_idx < deficits.len() && s_idx < surpluses.len() {
            let (from_section, ref mut d_rem) = deficits[d_idx];
            let (to_section, ref mut s_rem) = surpluses[s_idx];
            let moved = (*d_rem).min(*s_rem);
            if moved > 0 {
                let from_before = group.before[from_section.tag() as usize];
                let to_after = group.after[to_section.tag() as usize];
                let display_line = format!(
                    "> {} {} [{} -> {}] (MV {})",
                    moved,
                    group.display_name,
                    from_section.label(),
                    to_section.label(),
                    group.meta.mana_value
                );
                rows.push(DiffRow {
                    line_number: 0,
                    kind: DiffKind::MovedSection,
                    marker: DiffKind::MovedSection.marker(),
                    card_name: group.display_name.clone(),
                    normalized_name: norm.clone(),
                    section: to_section,
                    from_section: Some(from_section),
                    to_section: Some(to_section),
                    before_qty: from_before,
                    after_qty: to_after,
                    delta: 0,
                    moved_qty: moved,
                    mana_value: group.meta.mana_value,
                    pips: group.meta.pips,
                    is_land: group.meta.is_land(),
                    display_line,
                });
                moved_section_rows = moved_section_rows.saturating_add(1);
                *d_rem -= moved;
                *s_rem -= moved;
            }
            if *d_rem == 0 {
                d_idx += 1;
            }
            if *s_rem == 0 {
                s_idx += 1;
            }
        }

        // Remaining unpaired deficits are removals or decreases.
        for (section, rem) in deficits {
            if rem == 0 {
                continue;
            }
            let b_qty = group.before[section.tag() as usize];
            let a_qty = group.after[section.tag() as usize];
            if a_qty == 0 {
                let display_line = format!(
                    "- {} {} [{}] (MV {})",
                    rem,
                    group.display_name,
                    section.label(),
                    group.meta.mana_value
                );
                rows.push(DiffRow {
                    line_number: 0,
                    kind: DiffKind::Removed,
                    marker: DiffKind::Removed.marker(),
                    card_name: group.display_name.clone(),
                    normalized_name: norm.clone(),
                    section,
                    from_section: Some(section),
                    to_section: None,
                    before_qty: b_qty,
                    after_qty: 0,
                    delta: -i32::from(rem),
                    moved_qty: 0,
                    mana_value: group.meta.mana_value,
                    pips: group.meta.pips,
                    is_land: group.meta.is_land(),
                    display_line,
                });
                removed_rows = removed_rows.saturating_add(1);
            } else {
                let display_line = format!(
                    "~ {} -> {} {} [{}] (-{})",
                    a_qty.saturating_add(rem),
                    a_qty,
                    group.display_name,
                    section.label(),
                    rem
                );
                rows.push(DiffRow {
                    line_number: 0,
                    kind: DiffKind::QuantityChanged,
                    marker: DiffKind::QuantityChanged.marker(),
                    card_name: group.display_name.clone(),
                    normalized_name: norm.clone(),
                    section,
                    from_section: Some(section),
                    to_section: Some(section),
                    before_qty: a_qty.saturating_add(rem),
                    after_qty: a_qty,
                    delta: -i32::from(rem),
                    moved_qty: 0,
                    mana_value: group.meta.mana_value,
                    pips: group.meta.pips,
                    is_land: group.meta.is_land(),
                    display_line,
                });
                quantity_changed_rows = quantity_changed_rows.saturating_add(1);
            }
        }

        // Remaining unpaired surpluses are additions or increases.
        for (section, rem) in surpluses {
            if rem == 0 {
                continue;
            }
            let b_qty = group.before[section.tag() as usize];
            let a_qty = group.after[section.tag() as usize];
            if b_qty == 0 {
                let display_line = format!(
                    "+ {} {} [{}] (MV {})",
                    rem,
                    group.display_name,
                    section.label(),
                    group.meta.mana_value
                );
                rows.push(DiffRow {
                    line_number: 0,
                    kind: DiffKind::Added,
                    marker: DiffKind::Added.marker(),
                    card_name: group.display_name.clone(),
                    normalized_name: norm.clone(),
                    section,
                    from_section: None,
                    to_section: Some(section),
                    before_qty: 0,
                    after_qty: a_qty,
                    delta: i32::from(rem),
                    moved_qty: 0,
                    mana_value: group.meta.mana_value,
                    pips: group.meta.pips,
                    is_land: group.meta.is_land(),
                    display_line,
                });
                added_rows = added_rows.saturating_add(1);
            } else {
                let display_line = format!(
                    "~ {} -> {} {} [{}] (+{})",
                    a_qty.saturating_sub(rem),
                    a_qty,
                    group.display_name,
                    section.label(),
                    rem
                );
                rows.push(DiffRow {
                    line_number: 0,
                    kind: DiffKind::QuantityChanged,
                    marker: DiffKind::QuantityChanged.marker(),
                    card_name: group.display_name.clone(),
                    normalized_name: norm.clone(),
                    section,
                    from_section: Some(section),
                    to_section: Some(section),
                    before_qty: a_qty.saturating_sub(rem),
                    after_qty: a_qty,
                    delta: i32::from(rem),
                    moved_qty: 0,
                    mana_value: group.meta.mana_value,
                    pips: group.meta.pips,
                    is_land: group.meta.is_land(),
                    display_line,
                });
                quantity_changed_rows = quantity_changed_rows.saturating_add(1);
            }
        }
    }

    rows.sort_by(|lhs, rhs| {
        lhs.section
            .cmp(&rhs.section)
            .then_with(|| lhs.normalized_name.cmp(&rhs.normalized_name))
            .then_with(|| lhs.kind.cmp(&rhs.kind))
            .then_with(|| lhs.from_section.cmp(&rhs.from_section))
            .then_with(|| lhs.to_section.cmp(&rhs.to_section))
    });
    for (idx, row) in rows.iter_mut().enumerate() {
        row.line_number = u32::try_from(idx).unwrap_or(u32::MAX).saturating_add(1);
    }

    let mana_curve_delta = std::array::from_fn(|bucket| {
        i64::from(after_metrics.mana_curve[bucket]) - i64::from(before_metrics.mana_curve[bucket])
    });

    let avg_mv_x100_before =
        avg_mv_x100(before_metrics.mana_value_sum, before_metrics.nonland_count);
    let avg_mv_x100_after = avg_mv_x100(after_metrics.mana_value_sum, after_metrics.nonland_count);
    let implied_bracket_before =
        implied_bracket(before_metrics.game_changers, before_canon.declared_bracket);
    let implied_bracket_after =
        implied_bracket(after_metrics.game_changers, after_canon.declared_bracket);

    let total_card_count_before = before_metrics.section_counts.all_total();
    let total_card_count_after = after_metrics.section_counts.all_total();
    let playable_count_before = before_metrics.section_counts.playable_total();
    let playable_count_after = after_metrics.section_counts.playable_total();

    let summary = DiffSummary {
        added_rows,
        removed_rows,
        quantity_changed_rows,
        moved_section_rows,
        unchanged_entries,
        section_counts_before: before_metrics.section_counts,
        section_counts_after: after_metrics.section_counts,
        section_deltas: SectionCounts::delta_from(
            before_metrics.section_counts,
            after_metrics.section_counts,
        ),
        total_card_count_before,
        total_card_count_after,
        total_card_count_delta: i64::from(total_card_count_after)
            - i64::from(total_card_count_before),
        playable_count_before,
        playable_count_after,
        playable_count_delta: i64::from(playable_count_after) - i64::from(playable_count_before),
        land_count_before: before_metrics.land_count,
        land_count_after: after_metrics.land_count,
        land_count_delta: i64::from(after_metrics.land_count)
            - i64::from(before_metrics.land_count),
        nonland_count_before: before_metrics.nonland_count,
        nonland_count_after: after_metrics.nonland_count,
        nonland_count_delta: i64::from(after_metrics.nonland_count)
            - i64::from(before_metrics.nonland_count),
        mana_curve_before: before_metrics.mana_curve,
        mana_curve_after: after_metrics.mana_curve,
        mana_curve_delta,
        color_pips_before: before_metrics.color_pips,
        color_pips_after: after_metrics.color_pips,
        color_pips_delta: ColorPips::delta_from(
            before_metrics.color_pips,
            after_metrics.color_pips,
        ),
        avg_mv_x100_before,
        avg_mv_x100_after,
        avg_mv_x100_delta: i64::from(avg_mv_x100_after) - i64::from(avg_mv_x100_before),
        game_changers_before: before_metrics.game_changers,
        game_changers_after: after_metrics.game_changers,
        game_changers_delta: i64::from(after_metrics.game_changers)
            - i64::from(before_metrics.game_changers),
        implied_bracket_before,
        implied_bracket_after,
    };

    let warnings = build_warnings(&before_canon, &after_canon, &summary);

    let mut report = DeckDiffReport {
        before_name: before_canon.name,
        after_name: after_canon.name,
        before_format: before_canon.format,
        after_format: after_canon.format,
        rows,
        summary,
        warnings,
        before_digest,
        after_digest,
        diff_digest: 0,
    };
    report.diff_digest = compute_diff_digest(&report)?;
    Ok(report)
}

/// Verifies that `report.diff_digest` matches its canonical serialized payload.
pub fn verify_diff_digest(report: &DeckDiffReport) -> Result<bool, ShareDiffError> {
    let expected = compute_diff_digest(report)?;
    Ok(report.diff_digest == expected)
}

/// Renders a compact, deterministic plain-text diff suitable for logs and accessibility.
#[must_use]
pub fn render_diff_text(report: &DeckDiffReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "DIFF {} ({:?}) -> {} ({:?})\n",
        report.before_name, report.before_format, report.after_name, report.after_format
    ));
    out.push_str(&format!(
        "Cards: {} -> {} ({:+}) | Playable: {} -> {} ({:+}) | AvgMV x100: {} -> {} ({:+})\n",
        report.summary.total_card_count_before,
        report.summary.total_card_count_after,
        report.summary.total_card_count_delta,
        report.summary.playable_count_before,
        report.summary.playable_count_after,
        report.summary.playable_count_delta,
        report.summary.avg_mv_x100_before,
        report.summary.avg_mv_x100_after,
        report.summary.avg_mv_x100_delta
    ));
    out.push_str(&format!(
        "Curve delta (0..7+): {:?}\n",
        report.summary.mana_curve_delta
    ));
    out.push_str(&format!(
        "Pip delta W/U/B/R/G/C: {:+}/{:+}/{:+}/{:+}/{:+}/{:+}\n",
        report.summary.color_pips_delta.w,
        report.summary.color_pips_delta.u,
        report.summary.color_pips_delta.b,
        report.summary.color_pips_delta.r,
        report.summary.color_pips_delta.g,
        report.summary.color_pips_delta.c
    ));
    for row in &report.rows {
        out.push_str(&format!("{:>3}: {}\n", row.line_number, row.display_line));
    }
    for warn in &report.warnings {
        out.push_str(&format!(
            "! [{:?}/{:?}] {}\n",
            warn.severity, warn.code, warn.message
        ));
    }
    out
}

fn compute_metrics(deck: &DeckSnapshot) -> DeckMetrics {
    let mut metrics = DeckMetrics::default();
    for card in &deck.cards {
        let qty = u32::from(card.quantity);
        metrics.section_counts.add(card.section, qty);

        if !card.section.is_playable() {
            continue;
        }

        metrics.color_pips.add_scaled(card.pips, qty);
        if card.is_game_changer() {
            metrics.game_changers = metrics.game_changers.saturating_add(qty);
        }

        if card.is_land() {
            metrics.land_count = metrics.land_count.saturating_add(qty);
        } else {
            metrics.nonland_count = metrics.nonland_count.saturating_add(qty);
            let bucket = usize::from(card.mana_value).min(MANA_CURVE_BUCKETS - 1);
            metrics.mana_curve[bucket] = metrics.mana_curve[bucket].saturating_add(qty);
            metrics.mana_value_sum = metrics
                .mana_value_sum
                .saturating_add(u64::from(card.mana_value).saturating_mul(u64::from(qty)));
        }
    }
    metrics
}

fn avg_mv_x100(mana_value_sum: u64, nonland_count: u32) -> u32 {
    if nonland_count == 0 {
        return 0;
    }
    let count = u64::from(nonland_count);
    let scaled = mana_value_sum.saturating_mul(100).saturating_add(count / 2);
    u32::try_from(scaled / count).unwrap_or(u32::MAX)
}

fn implied_bracket(game_changers: u32, declared: Option<u8>) -> u8 {
    let floor = match game_changers {
        0 => 2,
        1..=3 => 3,
        _ => 4,
    };
    declared.map_or(floor, |d| d.max(floor))
}

fn build_warnings(
    before: &DeckSnapshot,
    after: &DeckSnapshot,
    summary: &DiffSummary,
) -> Vec<DeckWarning> {
    let mut warnings = Vec::new();

    if before.format != after.format {
        warnings.push(DeckWarning {
            severity: WarningSeverity::Info,
            code: WarningCode::FormatChanged,
            card_name: None,
            message: format!(
                "deck format changed from {:?} to {:?}",
                before.format, after.format
            ),
        });
    }

    let playable = summary.section_counts_after.playable_total();
    let commanders = summary.section_counts_after.commander;
    let sideboard = summary.section_counts_after.sideboard;

    match after.format {
        DeckFormat::Commander => {
            if playable != 100 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::DeckSizeInvalid,
                    card_name: None,
                    message: format!("Commander playable deck has {playable} cards (expected 100)"),
                });
            }
            if commanders == 0 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::MissingCommander,
                    card_name: None,
                    message: "Commander deck has no card in the Commander section".to_string(),
                });
            } else if commanders > 2 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::TooManyCommanders,
                    card_name: None,
                    message: format!(
                        "Commander section has {commanders} cards (maximum 2 with partner)"
                    ),
                });
            }
            if sideboard > 0 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Warning,
                    code: WarningCode::SideboardSizeExceeded,
                    card_name: None,
                    message: format!(
                        "Commander deck carries {sideboard} sideboard card(s) outside standard play"
                    ),
                });
            }
        }
        DeckFormat::Brawl | DeckFormat::Oathbreaker => {
            if playable != 60 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::DeckSizeInvalid,
                    card_name: None,
                    message: format!(
                        "{:?} playable deck has {playable} cards (expected 60)",
                        after.format
                    ),
                });
            }
            if commanders == 0 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::MissingCommander,
                    card_name: None,
                    message: format!(
                        "{:?} deck has no card in the Commander section",
                        after.format
                    ),
                });
            }
        }
        DeckFormat::Limited => {
            if summary.section_counts_after.main < 40 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::DeckSizeInvalid,
                    card_name: None,
                    message: format!(
                        "Limited main deck has {} cards (minimum 40)",
                        summary.section_counts_after.main
                    ),
                });
            }
        }
        DeckFormat::Casual => {}
        fmt if fmt.is_four_copy_constructed() => {
            if summary.section_counts_after.main < 60 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::DeckSizeInvalid,
                    card_name: None,
                    message: format!(
                        "{fmt:?} main deck has {} cards (minimum 60)",
                        summary.section_counts_after.main
                    ),
                });
            }
            if sideboard > 15 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::SideboardSizeExceeded,
                    card_name: None,
                    message: format!("{fmt:?} sideboard has {sideboard} cards (maximum 15)"),
                });
            }
        }
        _ => {}
    }

    // Check banned cards and copy limits deterministically.
    let mut playable_totals: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
    let mut constructed_totals: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
    let mut commander_identity = after.commander_color_identity & COLOR_IDENTITY_WUBRG_MASK;

    for card in &after.cards {
        if card.section == DeckSection::Commander {
            commander_identity |= card.pips.colored_mask();
        }
        if card.section.is_playable() {
            if card.is_banned() {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::BannedCardPresent,
                    card_name: Some(card.name.clone()),
                    message: format!("{} is flagged banned in {:?}", card.name, after.format),
                });
            }
            let norm = normalize_card_name(&card.name);
            let entry = playable_totals
                .entry(norm)
                .or_insert_with(|| (card.name.clone(), 0, false));
            entry.1 = entry.1.saturating_add(u32::from(card.quantity));
            entry.2 |= card.is_basic_land();
        }
        if matches!(card.section, DeckSection::Main | DeckSection::Sideboard) {
            let norm = normalize_card_name(&card.name);
            let entry = constructed_totals
                .entry(norm)
                .or_insert_with(|| (card.name.clone(), 0, false));
            entry.1 = entry.1.saturating_add(u32::from(card.quantity));
            entry.2 |= card.is_basic_land();
        }
    }

    if after.format.is_commander_style() {
        for (name, total, is_basic) in playable_totals.into_values() {
            if !is_basic && total > 1 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::DuplicateSingletonViolation,
                    card_name: Some(name.clone()),
                    message: format!(
                        "{name} appears {total} times in a singleton {:?} deck",
                        after.format
                    ),
                });
            }
        }
        if commander_identity != 0 {
            for card in &after.cards {
                if !card.section.is_playable() {
                    continue;
                }
                let extra = card.pips.colored_mask() & !commander_identity;
                if extra != 0 {
                    warnings.push(DeckWarning {
                        severity: WarningSeverity::Error,
                        code: WarningCode::ColorIdentityViolation,
                        card_name: Some(card.name.clone()),
                        message: format!(
                            "{} has color pips [{}] outside commander identity [{}]",
                            card.name,
                            format_color_mask(extra),
                            format_color_mask(commander_identity)
                        ),
                    });
                }
            }
        }
    } else if after.format.is_four_copy_constructed() {
        for (name, total, is_basic) in constructed_totals.into_values() {
            if !is_basic && total > 4 {
                warnings.push(DeckWarning {
                    severity: WarningSeverity::Error,
                    code: WarningCode::CopyLimitExceeded,
                    card_name: Some(name.clone()),
                    message: format!(
                        "{name} appears {total} times (maximum 4 in {:?})",
                        after.format
                    ),
                });
            }
        }
    }

    if summary.game_changers_delta != 0 {
        warnings.push(DeckWarning {
            severity: WarningSeverity::Info,
            code: WarningCode::GameChangersChanged,
            card_name: None,
            message: format!(
                "Game Changers changed from {} to {} ({:+})",
                summary.game_changers_before,
                summary.game_changers_after,
                summary.game_changers_delta
            ),
        });
    }

    let declared = after.declared_bracket;
    let exceeds_declared = declared.is_some_and(|d| summary.implied_bracket_after > d);
    if summary.implied_bracket_after > summary.implied_bracket_before || exceeds_declared {
        warnings.push(DeckWarning {
            severity: WarningSeverity::Warning,
            code: WarningCode::BracketEscalation,
            card_name: None,
            message: format!(
                "implied Bracket moved {} -> {} ({} Game Changer(s), declared: {:?})",
                summary.implied_bracket_before,
                summary.implied_bracket_after,
                summary.game_changers_after,
                declared
            ),
        });
    }

    warnings.sort_by(|lhs, rhs| {
        rhs.severity
            .cmp(&lhs.severity)
            .then_with(|| lhs.code.cmp(&rhs.code))
            .then_with(|| lhs.card_name.cmp(&rhs.card_name))
            .then_with(|| lhs.message.cmp(&rhs.message))
    });
    warnings
}

fn format_color_mask(mask: u8) -> String {
    let mut out = String::new();
    for (bit, ch) in [
        (COLOR_IDENTITY_W, 'W'),
        (COLOR_IDENTITY_U, 'U'),
        (COLOR_IDENTITY_B, 'B'),
        (COLOR_IDENTITY_R, 'R'),
        (COLOR_IDENTITY_G, 'G'),
    ] {
        if (mask & bit) != 0 {
            out.push(ch);
        }
    }
    if out.is_empty() {
        out.push('C');
    }
    out
}

fn compute_diff_digest(report: &DeckDiffReport) -> Result<u64, ShareDiffError> {
    let mut zeroed = report.clone();
    zeroed.diff_digest = 0;
    json_digest(&zeroed)
}
