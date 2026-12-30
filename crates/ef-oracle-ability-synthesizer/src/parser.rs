//! Deterministic Oracle text normalization, keyword recognition, and clause parsing.

use crate::ir::{
    ActivatedClause, AtomicEffect, CompilationGrade, CompiledAbilityIr, CostAtom, EffectAmount,
    KeywordAbility, ModalClause, ModalModeSpec, OracleCardInput, ReplacementEffectIr,
    SagaChapterClause, TapAction, TriggerClause, TriggerEvent, WipeAction,
};
use crate::telemetry::fnv1a_64_str;

/// Strips balanced parenthetical reminder text `(...)` while preserving spaces cleanly.
#[must_use]
pub fn strip_reminder_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth: u32 = 0;
    for ch in text.chars() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    collapse_spaces_per_line(&out)
}

fn is_invisible_format_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

fn collapse_spaces_per_line(text: &str) -> String {
    let mut lines = Vec::new();
    for raw_line in text.replace("\r\n", "\n").split('\n') {
        let mut cleaned = String::new();
        let mut prev_space = false;
        for ch in raw_line.trim().chars() {
            if ch.is_whitespace() {
                if !prev_space {
                    cleaned.push(' ');
                    prev_space = true;
                }
            } else if ch.is_control() || is_invisible_format_char(ch) {
                continue;
            } else {
                cleaned.push(ch);
                prev_space = false;
            }
        }
        let cleaned = cleaned.trim().to_owned();
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

/// Normalizes punctuation variants (Unicode minus `-`, em-dash variants, self-name references).
#[must_use]
pub fn normalize_oracle_text(card_name: &str, oracle_text: &str) -> String {
    let stripped = strip_reminder_text(oracle_text);
    let unified = stripped
        .replace(['\u{2212}', '\u{2013}'], "-")
        .replace('\u{2019}', "'");
    if card_name.trim().is_empty() {
        return unified;
    }
    let mut replaced = unified.replace(card_name, "~");
    // Also handle short legendary name before comma (e.g., "Jace, the Mind Sculptor" -> "Jace").
    if let Some((short_name, _)) = card_name.split_once(',') {
        let short_trimmed = short_name.trim();
        if short_trimmed.len() >= 3 {
            replaced = replace_word_boundary(&replaced, short_trimmed, "~");
        }
    }
    replaced
}

fn replace_word_boundary(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut rest = haystack;
    while let Some(idx) = rest.find(needle) {
        let before_ok = rest[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_idx = idx + needle.len();
        let after_ok = rest[after_idx..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            out.push_str(&rest[..idx]);
            out.push_str(replacement);
            rest = &rest[after_idx..];
        } else {
            out.push_str(&rest[..after_idx]);
            rest = &rest[after_idx..];
        }
    }
    out.push_str(rest);
    out
}

/// Compiles a single [`OracleCardInput`] into a [`CompiledAbilityIr`].
#[must_use]
pub fn synthesize_card_ir(card: &OracleCardInput) -> CompiledAbilityIr {
    let normalized = normalize_oracle_text(&card.name, &card.oracle_text);
    let mut keywords = Vec::new();
    let mut triggers = Vec::new();
    let mut activated = Vec::new();
    let mut modals = Vec::new();
    let mut saga_chapters = Vec::new();
    let mut replacements = Vec::new();
    let mut spell_effects = Vec::new();
    let mut unsupported_clauses = Vec::new();

    let lines: Vec<&str> = normalized.lines().collect();
    let mut idx = 0;

    while idx < lines.len() {
        let line = lines[idx].trim();
        if line.is_empty() || line == "//" {
            idx += 1;
            continue;
        }

        // 1. Modal blocks: header line followed by bullet lines (`* ...` or `- ...`).
        if let Some((min_c, max_c, allow_repeat)) = parse_modal_header(line) {
            let mut modes = Vec::new();
            let mut look = idx + 1;
            while look < lines.len() {
                let candidate = lines[look].trim();
                if let Some(body) = strip_bullet_prefix(candidate) {
                    let mode_effects = extract_effects_from_text(body);
                    modes.push(ModalModeSpec {
                        index: modes.len(),
                        effects: mode_effects,
                        raw_text: body.to_owned(),
                    });
                    look += 1;
                } else {
                    break;
                }
            }
            if !modes.is_empty() {
                modals.push(ModalClause {
                    selection_prompt: line.to_owned(),
                    min_choices: min_c,
                    max_choices: max_c,
                    allow_repeat,
                    modes,
                });
                idx = look;
                continue;
            }
        }

        // 2. Saga chapters: `I - ...`, `II - ...`, `I, II - ...`, `III - ...`
        if let Some(chapter) = parse_saga_chapter(line) {
            saga_chapters.push(chapter);
            idx += 1;
            continue;
        }

        // 3. Ability word prefix stripping (e.g. `Landfall - Whenever ...`).
        let (ability_word, effective_line) = split_ability_word(line);
        if let Some(kw) = ability_word {
            keywords.push(kw);
        }

        // 4. Planeswalker loyalty line (`+2: ...`, `0: ...`, `-1: ...`, `-12: ...`)
        if let Some(loyalty_clause) = parse_planeswalker_ability(effective_line) {
            activated.push(loyalty_clause);
            idx += 1;
            continue;
        }

        // 5. Triggered ability (`When`, `Whenever`, `At the beginning of`).
        if let Some(trigger) = parse_trigger_clause(effective_line, ability_word_is_landfall(line))
        {
            if trigger.effects.is_empty() {
                // Keep structured trigger when event matched, note unsupported effect tail.
                unsupported_clauses.push(effective_line.to_owned());
            }
            triggers.push(trigger);
            idx += 1;
            continue;
        }

        // 6. Pure keyword line (comma/semicolon-separated keywords, e.g., `Flying, haste`, `Cascade, cascade`).
        if let Some(line_kws) = parse_keyword_line(effective_line)
            && !line_kws.is_empty()
        {
            keywords.extend(line_kws);
            idx += 1;
            continue;
        }

        // 7. Activated ability (`<cost>: <effect>`).
        if let Some(act) = parse_activated_clause(effective_line) {
            activated.push(act);
            idx += 1;
            continue;
        }

        // 8. Replacement / entry modification (`enters tapped`, `enters with N counters`, `If ... would ..., ... instead`).
        let line_replacements = parse_replacement_clauses(effective_line);
        if !line_replacements.is_empty() {
            replacements.extend(line_replacements);
            // Also check for embedded effects on the same line (e.g. `"You may cast..."` or keywords).
            let embedded_kws = scan_inline_granted_keywords(effective_line);
            keywords.extend(embedded_kws);
            idx += 1;
            continue;
        }

        // 9. Inline single-keyword with trailing sentence or bare spell/static effects.
        let line_effects = extract_effects_from_text(effective_line);
        let inline_kws = scan_inline_standalone_keywords(effective_line);
        if !line_effects.is_empty() || !inline_kws.is_empty() {
            keywords.extend(inline_kws);
            spell_effects.extend(line_effects);
            idx += 1;
            continue;
        }

        // 10. Nothing matched cleanly: record unsupported clause for telemetry.
        unsupported_clauses.push(effective_line.to_owned());
        idx += 1;
    }

    let recognized_count = keywords
        .len()
        .saturating_add(triggers.len())
        .saturating_add(activated.len())
        .saturating_add(modals.len())
        .saturating_add(saga_chapters.len())
        .saturating_add(replacements.len())
        .saturating_add(spell_effects.len());

    let grade = if recognized_count == 0 && !normalized.is_empty() {
        CompilationGrade::Fallback
    } else if !unsupported_clauses.is_empty() {
        CompilationGrade::Partial
    } else {
        CompilationGrade::Full
    };

    let has_alternate_cost = keywords.iter().any(KeywordAbility::is_alternate_cost);
    let type_lower = card.type_line.to_ascii_lowercase();
    let is_commander_candidate = (type_lower.contains("legendary")
        && (type_lower.contains("creature") || type_lower.contains("background")))
        || keywords.iter().any(|k| {
            matches!(
                k,
                KeywordAbility::Partner
                    | KeywordAbility::PartnerWith(_)
                    | KeywordAbility::ChooseABackground
            )
        });

    let mut ir = CompiledAbilityIr {
        card_name: card.name.clone(),
        mana_cost: card.mana_cost.clone(),
        type_line: card.type_line.clone(),
        keywords,
        triggers,
        activated,
        modals,
        saga_chapters,
        replacements,
        spell_effects,
        unsupported_clauses,
        grade,
        has_alternate_cost,
        is_commander_candidate,
        ir_digest: 0,
    };
    ir.ir_digest = compute_ir_digest(&ir);
    ir
}

/// Computes a deterministic FNV-1a 64-bit digest over a compiled IR artifact.
#[must_use]
pub fn compute_ir_digest(ir: &CompiledAbilityIr) -> u64 {
    use std::fmt::Write as _;

    let mut buf = String::with_capacity(128);
    for field in [
        ir.card_name.as_str(),
        ir.mana_cost.as_str(),
        ir.type_line.as_str(),
    ] {
        let _ = write!(buf, "{}:{field}|", field.len());
    }
    let _ = write!(
        buf,
        "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        ir.grade as u8,
        ir.has_alternate_cost as u8,
        ir.keywords,
        ir.triggers,
        ir.activated,
        ir.modals,
        ir.saga_chapters,
        ir.replacements,
        ir.spell_effects,
        ir.unsupported_clauses,
        ir.is_commander_candidate
    );
    fnv1a_64_str(&buf)
}

fn ability_word_is_landfall(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("landfall \u{2014}") || lower.starts_with("landfall -")
}

fn split_ability_word(line: &str) -> (Option<KeywordAbility>, &str) {
    let sep_pos = line.find(" \u{2014} ").or_else(|| line.find(" - "));
    let Some(pos) = sep_pos else {
        return (None, line);
    };
    let head = line[..pos].trim();
    let tail = line[pos..]
        .trim_start_matches([' ', '\u{2014}', '-'])
        .trim();
    let kw = match head.to_ascii_lowercase().as_str() {
        "landfall" => Some(KeywordAbility::Landfall),
        "constellation" => Some(KeywordAbility::Constellation),
        _ => None,
    };
    if kw.is_some() {
        (kw, tail)
    } else {
        (None, line)
    }
}

fn parse_modal_header(line: &str) -> Option<(u8, u8, bool)> {
    let lower = line.to_ascii_lowercase();
    if !lower.starts_with("choose ") || !(line.contains('\u{2014}') || line.contains('-')) {
        return None;
    }
    let allow_repeat = lower.contains("more than once");
    if lower.starts_with("choose one or more") {
        Some((1, u8::MAX, allow_repeat))
    } else if lower.starts_with("choose one or both") {
        Some((1, 2, allow_repeat))
    } else if lower.starts_with("choose one") {
        Some((1, 1, allow_repeat))
    } else if lower.starts_with("choose two or more") {
        Some((2, u8::MAX, allow_repeat))
    } else if lower.starts_with("choose two") {
        Some((2, 2, allow_repeat))
    } else if lower.starts_with("choose three or more") {
        Some((3, u8::MAX, allow_repeat))
    } else if lower.starts_with("choose three") {
        Some((3, 3, allow_repeat))
    } else if lower.starts_with("choose four") {
        Some((4, 4, allow_repeat))
    } else if lower.starts_with("choose up to four") {
        Some((0, 4, allow_repeat))
    } else if lower.starts_with("choose up to three") {
        Some((0, 3, allow_repeat))
    } else if lower.starts_with("choose up to two") {
        Some((0, 2, allow_repeat))
    } else if lower.starts_with("choose up to one") {
        Some((0, 1, allow_repeat))
    } else {
        None
    }
}

fn strip_bullet_prefix(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix('\u{2022}') {
        return Some(rest.trim());
    }
    if let Some(rest) = line.strip_prefix("* ") {
        return Some(rest.trim());
    }
    if let Some(rest) = line.strip_prefix("- ") {
        return Some(rest.trim());
    }
    None
}

fn parse_saga_chapter(line: &str) -> Option<SagaChapterClause> {
    let sep_pos = line.find(" \u{2014} ").or_else(|| line.find(" - "))?;
    let head = line[..sep_pos].trim();
    let body = line[sep_pos..]
        .trim_start_matches([' ', '\u{2014}', '-'])
        .trim();
    if head.is_empty() || body.is_empty() {
        return None;
    }
    let mut chapters = Vec::new();
    for token in head.split(',') {
        let num = roman_to_u8(token.trim())?;
        chapters.push(num);
    }
    if chapters.is_empty() {
        return None;
    }
    let mut effects = extract_effects_from_text(body);
    // Saga chapters commonly grant mana abilities in quotes, e.g. `~ gains "{T}: Add {C}."`
    if let Some(granted) = extract_quoted_text(body)
        && body.to_ascii_lowercase().contains("gains")
    {
        effects.push(AtomicEffect::GrantAbility {
            target: "self".to_owned(),
            ability: granted.to_owned(),
        });
    }
    Some(SagaChapterClause {
        chapters,
        effects,
        raw_text: body.to_owned(),
    })
}

fn roman_to_u8(token: &str) -> Option<u8> {
    match token {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        "VI" => Some(6),
        "VII" => Some(7),
        _ => None,
    }
}

fn extract_quoted_text(text: &str) -> Option<&str> {
    let start = text.find('"')?;
    let rest = &text[start + 1..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn parse_planeswalker_ability(line: &str) -> Option<ActivatedClause> {
    let (cost_str, effect_str) = line.split_once(':')?;
    let cost_trim = cost_str.trim();
    if cost_trim.is_empty() {
        return None;
    }
    let is_loyalty = (cost_trim == "0")
        || ((cost_trim.starts_with('+') || cost_trim.starts_with('-'))
            && cost_trim[1..].chars().all(|c| c.is_ascii_digit())
            && cost_trim.len() > 1);
    if !is_loyalty {
        return None;
    }
    let delta: i32 = cost_trim.parse().ok()?;
    let effects = extract_effects_from_text(effect_str.trim());
    Some(ActivatedClause {
        costs: vec![CostAtom::Loyalty(delta)],
        is_mana_ability: false,
        loyalty_delta: Some(delta),
        sorcery_speed_only: true,
        effects,
        raw_text: line.to_owned(),
    })
}

fn parse_trigger_clause(line: &str, force_landfall: bool) -> Option<TriggerClause> {
    let lower = line.to_ascii_lowercase();
    let is_trigger = lower.starts_with("when ")
        || lower.starts_with("whenever ")
        || lower.starts_with("at the beginning of ")
        || lower.starts_with("at the end of ");
    if !is_trigger {
        return None;
    }
    let (cond_part, effect_part) = line.split_once(',').unwrap_or((line, ""));
    let cond_lower = cond_part.to_ascii_lowercase();
    let effect_trim = effect_part.trim();
    let effect_lower = effect_trim.to_ascii_lowercase();

    let event = if force_landfall
        || (cond_lower.contains("a land")
            && (cond_lower.contains("enters") || cond_lower.contains("you control enters")))
    {
        TriggerEvent::Landfall
    } else if cond_lower.contains("deals combat damage") {
        TriggerEvent::DealsCombatDamage
    } else if cond_lower.contains("enters the battlefield") || cond_lower.contains("enters") {
        TriggerEvent::EntersBattlefield
    } else if cond_lower.contains("dies")
        || cond_lower.contains("is put into a graveyard")
        || cond_lower.contains("is put into your graveyard")
    {
        TriggerEvent::Dies
    } else if cond_lower.contains("attacks")
        || cond_lower.contains("attack ")
        || cond_lower.ends_with(" attack")
    {
        TriggerEvent::Attacks
    } else if cond_lower.contains("beginning of") && cond_lower.contains("upkeep") {
        TriggerEvent::Upkeep
    } else if (cond_lower.contains("beginning of") && cond_lower.contains("end step"))
        || cond_lower.contains("end of each turn")
        || cond_lower.contains("end of turn")
    {
        TriggerEvent::EndStep
    } else if cond_lower.contains("casts ")
        || cond_lower.contains("you cast ")
        || cond_lower.contains("cast a ")
        || cond_lower.contains("cast an ")
        || cond_lower.contains("cast your ")
    {
        TriggerEvent::CastSpell
    } else if cond_lower.contains("draw") && cond_lower.contains("card") {
        TriggerEvent::DrawCard
    } else {
        TriggerEvent::Custom(cond_part.trim().to_owned())
    };

    let optional = effect_lower.contains("you may ");
    let unless_clause = extract_unless_clause(effect_trim);
    let effects = extract_effects_from_text(effect_trim);

    Some(TriggerClause {
        event,
        condition_note: cond_part.trim().to_owned(),
        optional,
        unless_clause,
        effects,
        raw_text: line.to_owned(),
    })
}

fn extract_unless_clause(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find(" unless ")?;
    let tail = text[idx + 8..].trim().trim_end_matches('.');
    if tail.is_empty() {
        None
    } else {
        Some(tail.to_owned())
    }
}

fn parse_activated_clause(line: &str) -> Option<ActivatedClause> {
    // Avoid misclassifying quoted abilities inside static grants or colon-less text.
    let (cost_part, effect_part) = line.split_once(':')?;
    let cost_trim = cost_part.trim();
    let effect_trim = effect_part.trim();
    if cost_trim.is_empty() || effect_trim.is_empty() {
        return None;
    }
    // Exclude prose sentences containing colons like "Note: ...".
    let looks_like_cost = cost_trim.contains('{')
        || cost_trim.to_ascii_lowercase().starts_with("sacrifice ")
        || cost_trim.to_ascii_lowercase().starts_with("discard ")
        || cost_trim.to_ascii_lowercase().starts_with("pay ")
        || cost_trim.to_ascii_lowercase().starts_with("remove ")
        || cost_trim.to_ascii_lowercase().starts_with("exile ");
    if !looks_like_cost {
        return None;
    }

    let costs = parse_cost_atoms(cost_trim);
    let effects = extract_effects_from_text(effect_trim);
    let effect_lower = effect_trim.to_ascii_lowercase();
    let is_mana_ability = effects
        .iter()
        .any(|e| matches!(e, AtomicEffect::AddMana { .. }))
        && !effect_lower.contains("target ");
    let sorcery_speed_only = effect_lower.contains("activate only as a sorcery");

    Some(ActivatedClause {
        costs,
        is_mana_ability,
        loyalty_delta: None,
        sorcery_speed_only,
        effects,
        raw_text: line.to_owned(),
    })
}

fn parse_cost_atoms(cost_str: &str) -> Vec<CostAtom> {
    let mut atoms = Vec::new();
    for segment in cost_str.split(',') {
        let seg = segment.trim();
        if seg.is_empty() {
            continue;
        }
        let lower = seg.to_ascii_lowercase();
        if seg == "{T}" {
            atoms.push(CostAtom::Tap);
        } else if seg == "{Q}" {
            atoms.push(CostAtom::Untap);
        } else if seg.starts_with('{') && seg.ends_with('}') && !seg.contains(' ') {
            atoms.push(CostAtom::Mana(seg.to_owned()));
        } else if let Some(rest) = strip_prefix_ci(seg, "sacrifice ") {
            atoms.push(CostAtom::Sacrifice(rest.trim().to_owned()));
        } else if let Some(rest) = strip_prefix_ci(seg, "discard ") {
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::Discard(count));
        } else if lower.starts_with("pay ") && lower.contains("life") {
            let rest = &seg[4..];
            let life = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::PayLife(life));
        } else if let Some(rest) = strip_prefix_ci(seg, "remove ") {
            atoms.push(CostAtom::RemoveCounter(rest.trim().to_owned()));
        } else if lower.starts_with("exile ") && lower.contains("graveyard") {
            let rest = &seg[6..];
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::ExileFromGraveyard(count));
        } else {
            atoms.push(CostAtom::Custom(seg.to_owned()));
        }
    }
    atoms
}

fn parse_keyword_line(line: &str) -> Option<Vec<KeywordAbility>> {
    // Reject obvious sentences with periods unless it's a known standalone keyword phrase.
    let trimmed = line.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return None;
    }
    // Check full-line parameterized keywords first so commas inside names/text
    // (e.g. `Partner with Toothy, Imaginary Friend` or `Companion - ...`) stay intact.
    if let Some(kw) = parse_single_keyword(trimmed) {
        return Some(vec![kw]);
    }
    let mut kws = Vec::new();
    let delimiter = if trimmed.contains(';') { ';' } else { ',' };
    for part in trimmed.split(delimiter) {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let kw = parse_single_keyword(token)?;
        kws.push(kw);
    }
    if kws.is_empty() { None } else { Some(kws) }
}

/// Parses a single standalone keyword or parameterized keyword phrase.
#[must_use]
pub fn parse_single_keyword(raw: &str) -> Option<KeywordAbility> {
    let trimmed = raw.trim().trim_end_matches('.');
    let lower = trimmed.to_ascii_lowercase();

    match lower.as_str() {
        "flying" => return Some(KeywordAbility::Flying),
        "first strike" => return Some(KeywordAbility::FirstStrike),
        "double strike" => return Some(KeywordAbility::DoubleStrike),
        "deathtouch" => return Some(KeywordAbility::Deathtouch),
        "lifelink" => return Some(KeywordAbility::Lifelink),
        "trample" => return Some(KeywordAbility::Trample),
        "vigilance" => return Some(KeywordAbility::Vigilance),
        "haste" => return Some(KeywordAbility::Haste),
        "reach" => return Some(KeywordAbility::Reach),
        "menace" => return Some(KeywordAbility::Menace),
        "indestructible" => return Some(KeywordAbility::Indestructible),
        "hexproof" => return Some(KeywordAbility::Hexproof),
        "shroud" => return Some(KeywordAbility::Shroud),
        "flash" => return Some(KeywordAbility::Flash),
        "defender" => return Some(KeywordAbility::Defender),
        "partner" => return Some(KeywordAbility::Partner),
        "choose a background" => return Some(KeywordAbility::ChooseABackground),
        "cascade" => return Some(KeywordAbility::Cascade),
        "storm" => return Some(KeywordAbility::Storm),
        "convoke" => return Some(KeywordAbility::Convoke),
        "delve" => return Some(KeywordAbility::Delve),
        "landfall" => return Some(KeywordAbility::Landfall),
        "constellation" => return Some(KeywordAbility::Constellation),
        "prowess" => return Some(KeywordAbility::Prowess),
        "infect" => return Some(KeywordAbility::Infect),
        "changeling" => return Some(KeywordAbility::Changeling),
        "split second" => return Some(KeywordAbility::SplitSecond),
        "rebound" => return Some(KeywordAbility::Rebound),
        "extort" => return Some(KeywordAbility::Extort),
        "myriad" => return Some(KeywordAbility::Myriad),
        "persist" => return Some(KeywordAbility::Persist),
        "undying" => return Some(KeywordAbility::Undying),
        "wither" => return Some(KeywordAbility::Wither),
        "shadow" => return Some(KeywordAbility::Shadow),
        "horsemanship" => return Some(KeywordAbility::Horsemanship),
        "phasing" => return Some(KeywordAbility::Phasing),
        _ => {}
    }

    if let Some(rest) = strip_prefix_ci(trimmed, "hexproof from ") {
        return Some(KeywordAbility::HexproofFrom(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "ward\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "ward - "))
        .or_else(|| strip_prefix_ci(trimmed, "ward "))
    {
        return Some(KeywordAbility::Ward(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "protection from ") {
        return Some(KeywordAbility::ProtectionFrom(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "partner with ") {
        return Some(KeywordAbility::PartnerWith(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "companion \u{2014} ")
        .or_else(|| strip_prefix_ci(trimmed, "companion - "))
        .or_else(|| strip_prefix_ci(trimmed, "companion\u{2014}"))
        .or_else(|| strip_prefix_ci(trimmed, "companion "))
    {
        return Some(KeywordAbility::Companion(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "multikicker\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "multikicker - "))
        .or_else(|| strip_prefix_ci(trimmed, "multikicker "))
    {
        return Some(KeywordAbility::Multikicker(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "kicker\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "kicker - "))
        .or_else(|| strip_prefix_ci(trimmed, "kicker "))
    {
        return Some(KeywordAbility::Kicker(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "flashback\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "flashback - "))
        .or_else(|| strip_prefix_ci(trimmed, "flashback "))
    {
        return Some(KeywordAbility::Flashback(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "overload\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "overload - "))
        .or_else(|| strip_prefix_ci(trimmed, "overload "))
    {
        return Some(KeywordAbility::Overload(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "madness\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "madness - "))
        .or_else(|| strip_prefix_ci(trimmed, "madness "))
    {
        return Some(KeywordAbility::Madness(rest.trim().to_owned()));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "dredge - ").or_else(|| strip_prefix_ci(trimmed, "dredge "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Dredge(n));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "affinity for ") {
        return Some(KeywordAbility::AffinityFor(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "cycling\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "cycling - "))
        .or_else(|| strip_prefix_ci(trimmed, "cycling "))
    {
        return Some(KeywordAbility::Cycling(rest.trim().to_owned()));
    }
    for landcycle_prefix in [
        "basic landcycling ",
        "plainscycling ",
        "islandcycling ",
        "swampcycling ",
        "mountaincycling ",
        "forestcycling ",
        "landcycling ",
    ] {
        if let Some(rest) = strip_prefix_ci(trimmed, landcycle_prefix) {
            return Some(KeywordAbility::Cycling(format!(
                "{landcycle_prefix}{}",
                rest.trim()
            )));
        }
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "unearth\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "unearth - "))
        .or_else(|| strip_prefix_ci(trimmed, "unearth "))
    {
        return Some(KeywordAbility::Unearth(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "equip\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "equip - "))
        .or_else(|| strip_prefix_ci(trimmed, "equip "))
    {
        return Some(KeywordAbility::Equip(rest.trim().to_owned()));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "crew - ").or_else(|| strip_prefix_ci(trimmed, "crew "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Crew(n));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "annihilator - ")
        .or_else(|| strip_prefix_ci(trimmed, "annihilator "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Annihilator(n));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "toxic - ").or_else(|| strip_prefix_ci(trimmed, "toxic "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Toxic(n));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "buyback\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "buyback - "))
        .or_else(|| strip_prefix_ci(trimmed, "buyback "))
    {
        return Some(KeywordAbility::Buyback(rest.trim().to_owned()));
    }

    None
}

fn scan_inline_granted_keywords(line: &str) -> Vec<KeywordAbility> {
    let lower = line.to_ascii_lowercase();
    if !(lower.contains(" have ")
        || lower.contains(" has ")
        || lower.contains(" gain ")
        || lower.contains(" gains "))
    {
        return Vec::new();
    }
    let mut found = Vec::new();
    let table: &[(&str, KeywordAbility)] = &[
        ("haste", KeywordAbility::Haste),
        ("shroud", KeywordAbility::Shroud),
        ("hexproof", KeywordAbility::Hexproof),
        ("trample", KeywordAbility::Trample),
        ("flying", KeywordAbility::Flying),
        ("vigilance", KeywordAbility::Vigilance),
        ("lifelink", KeywordAbility::Lifelink),
        ("deathtouch", KeywordAbility::Deathtouch),
        ("double strike", KeywordAbility::DoubleStrike),
        ("first strike", KeywordAbility::FirstStrike),
        ("indestructible", KeywordAbility::Indestructible),
        ("menace", KeywordAbility::Menace),
        ("reach", KeywordAbility::Reach),
    ];
    for (word, kw) in table {
        if contains_word(&lower, word) {
            found.push(kw.clone());
        }
    }
    if let Some(pos) = lower.find("protection from ") {
        let rest = &line[pos + "protection from ".len()..];
        let trimmed = rest
            .split(" until end of turn")
            .next()
            .unwrap_or(rest)
            .trim()
            .trim_end_matches('.');
        if !trimmed.is_empty() {
            found.push(KeywordAbility::ProtectionFrom(trimmed.to_owned()));
        }
    }
    found
}

fn scan_inline_standalone_keywords(line: &str) -> Vec<KeywordAbility> {
    let mut found = scan_inline_granted_keywords(line);
    let lower = line.to_ascii_lowercase();
    if contains_word(&lower, "storm") && lower.trim_end_matches('.') == "storm" {
        found.push(KeywordAbility::Storm);
    }
    if contains_word(&lower, "cascade") {
        found.push(KeywordAbility::Cascade);
    }
    found
}

fn parse_replacement_clauses(line: &str) -> Vec<ReplacementEffectIr> {
    let mut out = Vec::new();
    let lower = line.to_ascii_lowercase();

    if lower.contains("enters the battlefield tapped") || lower.contains("enters tapped") {
        out.push(ReplacementEffectIr::EntersTapped);
    }

    if (lower.contains("enters the battlefield with ") || lower.contains("enters with "))
        && lower.contains("counter")
    {
        let start = if let Some(pos) = lower.find("enters the battlefield with ") {
            pos + "enters the battlefield with ".len()
        } else {
            let pos = lower.find("enters with ").unwrap_or(0);
            pos + "enters with ".len()
        };
        let tail = &line[start..];
        let count = if tail.to_ascii_lowercase().contains("for each ") {
            EffectAmount::EachMatching(tail.to_owned())
        } else if let Some(n) = parse_leading_count(tail) {
            EffectAmount::Fixed(n)
        } else {
            EffectAmount::VariableX
        };
        let counter_type = extract_counter_type(tail);
        out.push(ReplacementEffectIr::EntersWithCounters {
            count,
            counter_type,
        });
    }

    if lower.contains("enters the battlefield as a copy of ")
        || lower.contains("enter the battlefield as a copy of ")
        || lower.contains("enters as a copy of ")
        || lower.contains("enter as a copy of ")
        || lower.contains("enters tapped as a copy of ")
        || lower.contains("enter tapped as a copy of ")
    {
        if (lower.contains("enters tapped as a copy of ")
            || lower.contains("enter tapped as a copy of "))
            && !out.contains(&ReplacementEffectIr::EntersTapped)
        {
            out.push(ReplacementEffectIr::EntersTapped);
        }
        out.push(ReplacementEffectIr::WouldReplace {
            condition: "enters as a copy".to_owned(),
            replacement: line.to_owned(),
        });
    }

    if lower.starts_with("if ") && lower.contains(" would ") && lower.contains(" instead") {
        let (cond, repl) = if let Some((c, r)) = line.split_once(',') {
            (c.trim().to_owned(), r.trim().to_owned())
        } else {
            (line.to_owned(), line.to_owned())
        };
        out.push(ReplacementEffectIr::WouldReplace {
            condition: cond,
            replacement: repl,
        });
    } else if (lower.starts_with("prevent ")
        || (lower.contains("prevent all ") && lower.contains("damage")))
        && lower.contains("damage")
    {
        out.push(ReplacementEffectIr::PreventDamage {
            detail: line.to_owned(),
        });
    }

    out
}

fn extract_counter_type(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    for kind in [
        "+1/+1",
        "-1/-1",
        "-2/-1",
        "loyalty",
        "lore",
        "charge",
        "stun",
        "oil",
        "shield",
        "time",
        "poison",
        "experience",
        "energy",
        "age",
        "verse",
        "quest",
        "flood",
        "slime",
        "bounty",
        "spore",
        "ki",
        "divinity",
        "storage",
        "depletion",
        "finality",
        "brick",
        "level",
        "ice",
        "knowledge",
        "page",
        "void",
        "wish",
        "defense",
        "pressure",
        "study",
        "coin",
        "feather",
        "filibuster",
        "gold",
        "music",
        "omen",
    ] {
        if lower.contains(kind) {
            return kind.to_owned();
        }
    }
    "counter".to_owned()
}

/// Extracts all recognized [`AtomicEffect`] nodes from an Oracle text sentence or clause.
#[must_use]
pub fn extract_effects_from_text(text: &str) -> Vec<AtomicEffect> {
    let mut effects = Vec::new();
    for raw_sentence in text.split('.') {
        let sentence = raw_sentence.trim();
        if sentence.is_empty() {
            continue;
        }
        // Split compound "and" clauses carefully only when it helps separate distinct effects.
        let lower = sentence.to_ascii_lowercase();

        // Trailing regeneration clause ("They can't be regenerated." / "It can't be regenerated.")
        if (lower == "they can't be regenerated" || lower == "it can't be regenerated")
            && let Some(prev) = effects.last_mut()
        {
            match prev {
                AtomicEffect::BoardWipe {
                    cant_regenerate, ..
                }
                | AtomicEffect::DestroyTarget {
                    cant_regenerate, ..
                } => {
                    *cant_regenerate = true;
                    continue;
                }
                _ => {}
            }
        }

        // Subgame (Shahrazad)
        if lower.contains("subgame") {
            effects.push(AtomicEffect::StartSubgame);
        }
        // Monarch & Initiative
        if lower.contains("become the monarch") || lower.contains("becomes the monarch") {
            effects.push(AtomicEffect::BecomeMonarch);
        }
        if lower.contains("take the initiative") || lower.contains("takes the initiative") {
            effects.push(AtomicEffect::TakeInitiative);
        }
        // Extra turn
        if lower.contains("extra turn") {
            effects.push(AtomicEffect::ExtraTurn {
                target: infer_player_target(&lower),
            });
        }
        // Add mana (`Add {C}{C}`, `Add {G}`, `Add one mana of any color`, etc.)
        if let Some(pos) = lower.find("add {") {
            let mana_tail = &sentence[pos + 4..];
            let symbols: String = mana_tail
                .chars()
                .take_while(|c| *c == '{' || *c == '}' || *c == '/' || c.is_ascii_alphanumeric())
                .collect();
            if symbols.contains('{') {
                effects.push(AtomicEffect::AddMana { symbols });
            }
        } else if lower.contains("add one mana of any color")
            || lower.contains("add one mana of any type")
            || lower.contains("add mana of any color")
            || lower.contains("add two mana of any")
            || lower.contains("add three mana of any")
            || lower.contains("add x mana of any")
            || lower.contains("mana in any combination")
            || lower.contains("mana of any combination")
        {
            effects.push(AtomicEffect::AddMana {
                symbols: "ANY".to_owned(),
            });
        }
        // Draw cards
        if let Some(count) = extract_draw_count(&lower) {
            effects.push(AtomicEffect::DrawCards {
                count,
                target: infer_player_target(&lower),
            });
        }
        // Counter target spell or ability
        if lower.contains("counter target ")
            && (lower.contains("spell")
                || lower.contains("activated")
                || lower.contains("triggered"))
        {
            let conditional_cost = extract_unless_clause(sentence);
            let target = if lower.contains("spell") {
                "target spell"
            } else {
                "target ability"
            };
            effects.push(AtomicEffect::CounterTargetSpell {
                target: target.to_owned(),
                conditional_cost,
            });
        }
        // Board wipes (Destroy all / Exile all)
        if let Some(wipe) = extract_board_wipe(&lower) {
            effects.push(wipe);
        } else {
            // Single/targeted Destroy & Exile (including "up to N target ...")
            if lower.contains("destroy target ") || lower.contains("destroy up to ") {
                effects.push(AtomicEffect::DestroyTarget {
                    target: extract_target_phrase(sentence, "destroy "),
                    cant_regenerate: lower.contains("can't be regenerated"),
                });
            }
            if lower.contains("exile target ")
                || lower.contains("exile up to ")
                || (lower.starts_with("exile ") && lower.contains(" target "))
                || lower.starts_with("exile all cards from ")
            {
                effects.push(AtomicEffect::ExileTarget {
                    target: extract_target_phrase(sentence, "exile "),
                });
            }
        }
        // Damage
        if let Some(amount) = extract_damage_amount(&lower) {
            effects.push(AtomicEffect::DealDamage {
                amount,
                target: extract_after_keyword(sentence, " to ")
                    .unwrap_or_else(|| "any target".to_owned()),
            });
        }
        // Gain / Lose life
        if let Some(amount) = extract_life_change(&lower, "gain") {
            let target = if lower.contains("its controller gains") {
                "its controller".to_owned()
            } else if lower.contains("that player gains")
                || lower.contains("target player gains")
                || lower.contains("opponent gains")
            {
                infer_player_target(&lower)
            } else {
                "you".to_owned()
            };
            effects.push(AtomicEffect::GainLife { amount, target });
        }
        if let Some(amount) = extract_life_change(&lower, "lose") {
            effects.push(AtomicEffect::LoseLife {
                amount,
                target: infer_player_target(&lower),
            });
        }
        // Tokens
        if let Some(token_eff) = extract_token_effect(sentence, &lower) {
            effects.push(token_eff);
        }
        // Search library
        if lower.contains("search your library")
            || lower.contains("search their library")
            || lower.contains("search its controller's library")
            || lower.contains("search target player's library")
        {
            let destination = if lower.contains("onto the battlefield") {
                "battlefield"
            } else if lower.contains("on top of") {
                "library_top"
            } else if lower.contains("into your graveyard") {
                "graveyard"
            } else {
                "hand"
            };
            effects.push(AtomicEffect::SearchLibrary {
                filter: extract_after_keyword(sentence, " for ")
                    .unwrap_or_else(|| "card".to_owned()),
                destination: destination.to_owned(),
                shuffle: lower.contains("shuffle"),
            });
        }
        // Mill, Scry, Surveil
        if let Some(count) =
            extract_verb_amount(&lower, "mills ").or_else(|| extract_verb_amount(&lower, "mill "))
        {
            effects.push(AtomicEffect::Mill {
                count,
                target: infer_player_target(&lower),
            });
        }
        if let Some(EffectAmount::Fixed(count)) = extract_verb_amount(&lower, "scry ") {
            effects.push(AtomicEffect::Scry { count });
        }
        if let Some(EffectAmount::Fixed(count)) = extract_verb_amount(&lower, "surveil ") {
            effects.push(AtomicEffect::Surveil { count });
        }
        // Bounce to hand
        if (lower.contains("return target ") || lower.contains("return up to "))
            && (lower.contains("to its owner's hand") || lower.contains("to their owners' hands"))
        {
            effects.push(AtomicEffect::BounceToHand {
                target: extract_target_phrase(sentence, "return "),
            });
        }
        // Return from graveyard
        if lower.contains("return ") && lower.contains("from ") && lower.contains("graveyard") {
            let destination =
                if lower.contains("to the battlefield") || lower.contains("onto the battlefield") {
                    "battlefield"
                } else {
                    "hand"
                };
            effects.push(AtomicEffect::ReturnFromGraveyard {
                filter: extract_target_phrase(sentence, "return "),
                destination: destination.to_owned(),
            });
        }
        // Pump creature (+N/+M or +X/+X)
        if let Some(pump) = extract_pump_effect(sentence, &lower) {
            effects.push(pump);
        }
        // Tap / Untap
        if lower.starts_with("tap all ")
            || lower.starts_with("tap target ")
            || lower.starts_with("tap up to ")
            || lower.contains(", tap target ")
        {
            effects.push(AtomicEffect::TapOrUntap {
                action: TapAction::Tap,
                target: extract_target_phrase(sentence, "tap "),
            });
        } else if lower.starts_with("untap all ")
            || lower.starts_with("untap target ")
            || lower.starts_with("untap up to ")
            || lower.contains(", untap target ")
        {
            effects.push(AtomicEffect::TapOrUntap {
                action: TapAction::Untap,
                target: extract_target_phrase(sentence, "untap "),
            });
        } else if lower.contains("tap or untap ") {
            effects.push(AtomicEffect::TapOrUntap {
                action: TapAction::TapOrUntap,
                target: extract_target_phrase(sentence, "tap or untap "),
            });
        }
        // Put or distribute counters
        if (lower.contains("put ") || lower.contains("distribute ")) && lower.contains("counter") {
            let verb = if lower.contains("distribute ") {
                "distribute "
            } else {
                "put "
            };
            let count = extract_verb_amount(&lower, verb).unwrap_or(EffectAmount::Fixed(1));
            let target = extract_after_keyword(sentence, " among ")
                .or_else(|| extract_after_keyword(sentence, " on "))
                .unwrap_or_else(|| "target".to_owned());
            effects.push(AtomicEffect::PutCounters {
                count,
                counter_type: extract_counter_type(&lower),
                target,
            });
        }
        // Regenerate
        if lower.starts_with("regenerate ") {
            effects.push(AtomicEffect::Regenerate {
                target: sentence[11..].trim().to_owned(),
            });
        }
        // Discard
        if let Some(count) = extract_verb_amount(&lower, "discards ")
            .or_else(|| extract_verb_amount(&lower, "discard "))
        {
            effects.push(AtomicEffect::DiscardCards {
                count,
                target: infer_player_target(&lower),
            });
        }
        // Sacrifice
        if lower.contains("sacrifice ") && !sentence.contains(':') {
            effects.push(AtomicEffect::SacrificePermanent {
                filter: extract_after_keyword(sentence, "sacrifice ")
                    .unwrap_or_else(|| "permanent".to_owned()),
                target: infer_player_target(&lower),
            });
        }
        // Look at top card(s) of library (Jace +2)
        if lower.contains("look at the top ") && lower.contains("library") {
            let count = extract_verb_amount(&lower, "look at the top ")
                .and_then(|a| match a {
                    EffectAmount::Fixed(n) => Some(n),
                    _ => None,
                })
                .unwrap_or(1);
            effects.push(AtomicEffect::LookAtTopLibrary {
                count,
                target: infer_player_target(&lower),
            });
        }
        // Static/triggered ability grant (`creatures you control have ...` / `Target creature gains ...`)
        if (lower.contains(" have ")
            || lower.contains(" has ")
            || lower.contains(" gain ")
            || lower.contains(" gains "))
            && effects.is_empty()
            && !scan_inline_granted_keywords(sentence).is_empty()
        {
            effects.push(AtomicEffect::GrantAbility {
                target: sentence.to_owned(),
                ability: sentence.to_owned(),
            });
        }
    }
    effects
}

fn extract_board_wipe(lower: &str) -> Option<AtomicEffect> {
    if let Some(rest) = lower.strip_prefix("destroy all ") {
        let filter = rest
            .split(',')
            .next()
            .unwrap_or("permanents")
            .trim()
            .to_owned();
        return Some(AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Destroy,
            cant_regenerate: lower.contains("can't be regenerated"),
        });
    }
    if let Some(rest) = lower.strip_prefix("exile all ")
        && !lower.starts_with("exile all cards from ")
    {
        let filter = rest
            .split(',')
            .next()
            .unwrap_or("permanents")
            .trim()
            .to_owned();
        return Some(AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Exile,
            cant_regenerate: false,
        });
    }
    if let Some(rest) = lower.strip_prefix("return all ")
        && lower.contains("to their owners' hands")
    {
        let filter = rest
            .split(" to ")
            .next()
            .unwrap_or("permanents")
            .trim()
            .to_owned();
        return Some(AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Bounce,
            cant_regenerate: false,
        });
    }
    None
}

fn extract_draw_count(lower: &str) -> Option<EffectAmount> {
    if lower.contains("draw a card") || lower.contains("draws a card") {
        return Some(EffectAmount::Fixed(1));
    }
    extract_verb_amount(lower, "draws ").or_else(|| extract_verb_amount(lower, "draw "))
}

fn extract_damage_amount(lower: &str) -> Option<EffectAmount> {
    extract_verb_amount(lower, "deals ")
        .or_else(|| extract_verb_amount(lower, "deal "))
        .filter(|_| lower.contains(" damage"))
}

fn extract_life_change(lower: &str, verb: &str) -> Option<EffectAmount> {
    let singular = format!("{verb} ");
    let plural = format!("{verb}s ");
    let amt =
        extract_verb_amount(lower, &plural).or_else(|| extract_verb_amount(lower, &singular))?;
    if lower.contains(" life") {
        Some(amt)
    } else {
        None
    }
}

fn extract_token_effect(sentence: &str, lower: &str) -> Option<AtomicEffect> {
    let (pos, skip) = lower
        .find("creates ")
        .map(|p| (p, 8))
        .or_else(|| lower.find("create ").map(|p| (p, 7)))?;
    let tail = sentence[pos + skip..].trim();
    let count = parse_leading_amount(tail).unwrap_or(EffectAmount::Fixed(1));
    let (power, toughness) = extract_token_pt(tail);
    Some(AtomicEffect::CreateTokens {
        count,
        power,
        toughness,
        name_or_types: tail.to_owned(),
    })
}

fn extract_token_pt(tail: &str) -> (Option<i32>, Option<i32>) {
    for token in tail.split_whitespace() {
        if let Some((p_str, t_str)) = token.split_once('/')
            && let (Ok(p), Ok(t)) = (p_str.parse::<i32>(), t_str.parse::<i32>())
        {
            return (Some(p), Some(t));
        }
    }
    (None, None)
}

fn extract_pump_effect(sentence: &str, lower: &str) -> Option<AtomicEffect> {
    let pos = lower.find("get ").or_else(|| lower.find("gets "))?;
    let tail = &sentence[pos..];
    for word in tail.split_whitespace() {
        let cleaned = word
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '-' && c != '/');
        if let Some((p_str, t_str)) = cleaned.split_once('/')
            && (p_str.starts_with('+') || p_str.starts_with('-'))
            && (t_str.starts_with('+') || t_str.starts_with('-'))
        {
            let power = if p_str == "+X" || p_str == "-X" {
                0
            } else {
                p_str.parse::<i32>().ok()?
            };
            let toughness = if t_str == "+X" || t_str == "-X" {
                0
            } else {
                t_str.parse::<i32>().ok()?
            };
            let keywords: Vec<String> = scan_inline_granted_keywords(sentence)
                .into_iter()
                .map(|k| k.mechanic_key().to_owned())
                .collect();
            return Some(AtomicEffect::PumpCreature {
                power,
                toughness,
                target: sentence[..pos].trim().to_owned(),
                until_end_of_turn: lower.contains("until end of turn"),
                keywords,
            });
        }
    }
    None
}

fn extract_verb_amount(lower: &str, prefix: &str) -> Option<EffectAmount> {
    let pos = lower.find(prefix)?;
    let tail = &lower[pos + prefix.len()..];
    parse_leading_amount(tail)
}

fn parse_leading_amount(text: &str) -> Option<EffectAmount> {
    let first = text.split_whitespace().next()?;
    let trimmed = first.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if trimmed.eq_ignore_ascii_case("x") {
        return Some(EffectAmount::VariableX);
    }
    if let Ok(n) = trimmed.parse::<u32>() {
        return Some(EffectAmount::Fixed(n));
    }
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "a" | "an" | "one" => Some(EffectAmount::Fixed(1)),
        "two" => Some(EffectAmount::Fixed(2)),
        "three" => Some(EffectAmount::Fixed(3)),
        "four" => Some(EffectAmount::Fixed(4)),
        "five" => Some(EffectAmount::Fixed(5)),
        "six" => Some(EffectAmount::Fixed(6)),
        "seven" => Some(EffectAmount::Fixed(7)),
        "eight" => Some(EffectAmount::Fixed(8)),
        "nine" => Some(EffectAmount::Fixed(9)),
        "ten" => Some(EffectAmount::Fixed(10)),
        "eleven" => Some(EffectAmount::Fixed(11)),
        "twelve" => Some(EffectAmount::Fixed(12)),
        _ => None,
    }
}

fn parse_leading_count(text: &str) -> Option<u32> {
    match parse_leading_amount(text) {
        Some(EffectAmount::Fixed(n)) => Some(n),
        _ => None,
    }
}

fn infer_player_target(lower: &str) -> String {
    if lower.contains("each opponent") {
        "each opponent".to_owned()
    } else if lower.contains("each player") {
        "each player".to_owned()
    } else if lower.contains("target player") {
        "target player".to_owned()
    } else if lower.contains("target opponent") {
        "target opponent".to_owned()
    } else {
        "you".to_owned()
    }
}

fn extract_target_phrase(sentence: &str, verb_ci: &str) -> String {
    extract_after_keyword(sentence, verb_ci)
        .map(|s| s.split(" to ").next().unwrap_or(&s).trim().to_owned())
        .unwrap_or_else(|| "target".to_owned())
}

fn extract_after_keyword(sentence: &str, needle_ci: &str) -> Option<String> {
    let lower = sentence.to_ascii_lowercase();
    let idx = lower.find(&needle_ci.to_ascii_lowercase())?;
    let tail = sentence
        .get(idx + needle_ci.len()..)?
        .trim()
        .trim_end_matches('.');
    if tail.is_empty() {
        None
    } else {
        Some(tail.to_owned())
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &s[prefix.len()..])
}

fn contains_word(haystack_lower: &str, word_lower: &str) -> bool {
    if word_lower.is_empty() {
        return false;
    }
    let mut rest = haystack_lower;
    while let Some(idx) = rest.find(word_lower) {
        let before_ok = rest[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_idx = idx + word_lower.len();
        let after_ok = rest[after_idx..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        rest = &rest[after_idx..];
    }
    false
}
