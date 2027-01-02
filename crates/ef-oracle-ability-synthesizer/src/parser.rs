//! Deterministic Oracle text normalization, keyword recognition, and clause parsing.

use crate::ir::{
    ActivatedClause, AtomicEffect, CompilationGrade, CompiledAbilityIr, CostAtom,
    CostReductionSpec, EffectAmount, KeywordAbility, KeywordGrantSpec, LordBuffSpec, ManaKind,
    ManaProductionSpec, ModalClause, ModalModeSpec, OracleCardInput, PredefinedTokenKind,
    ReplacementEffectIr, SagaChapterClause, StaticEffectIr, StaticRestrictionKind, TapAction,
    TokenSpec, TriggerClause, TriggerEvent, WipeAction,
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
    let trimmed_name = card_name.trim();
    if trimmed_name.is_empty() {
        return unified;
    }
    let name_lower = trimmed_name.to_ascii_lowercase();
    let mut replaced = if is_bare_keyword_card_name(&name_lower) {
        unified
    } else {
        replace_word_boundary_proper(&unified, trimmed_name, "~")
    };
    // Also handle short legendary name before comma (e.g., "Jace, the Mind Sculptor" -> "Jace").
    if let Some((short_name, _)) = trimmed_name.split_once(',') {
        let short_trimmed = short_name.trim();
        let short_lower = short_trimmed.to_ascii_lowercase();
        if short_trimmed.len() >= 3 && !is_bare_keyword_card_name(&short_lower) {
            replaced = replace_word_boundary_proper(&replaced, short_trimmed, "~");
        }
    }
    replaced
}

/// Replaces word-boundary occurrences of `needle` with `replacement`.
/// Matches exact case always, and matches ASCII case-insensitively when the
/// occurrence begins with an uppercase letter (preserving lowercase prose words
/// such as `"intervention"` inside `"remove an intervention counter from Divine Intervention"`).
fn replace_word_boundary_proper(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let needle_bytes = needle.as_bytes();
    let hay_bytes = haystack.as_bytes();
    if !needle.is_ascii() || needle_bytes.len() > hay_bytes.len() {
        return replace_word_boundary(haystack, needle, replacement);
    }
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i + needle_bytes.len() <= hay_bytes.len() {
        let slice = &hay_bytes[i..i + needle_bytes.len()];
        let exact = slice == needle_bytes;
        let proper_ci = slice.eq_ignore_ascii_case(needle_bytes) && slice[0].is_ascii_uppercase();
        if (exact || proper_ci)
            && haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + needle_bytes.len())
        {
            let before_ok = haystack[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
            let after_idx = i + needle_bytes.len();
            let after_ok = haystack[after_idx..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric());
            if before_ok && after_ok {
                out.push_str(replacement);
                i = after_idx;
                continue;
            }
        }
        let ch = haystack[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out.push_str(&haystack[i..]);
    out
}

fn is_bare_keyword_card_name(name: &str) -> bool {
    matches!(
        name,
        "flying"
            | "haste"
            | "flash"
            | "vigilance"
            | "trample"
            | "lifelink"
            | "deathtouch"
            | "reach"
            | "menace"
            | "defender"
            | "hexproof"
            | "shroud"
            | "indestructible"
            | "fear"
            | "intimidate"
            | "flanking"
            | "banding"
            | "exalted"
            | "evolve"
            | "undying"
            | "persist"
            | "infect"
            | "wither"
            | "prowess"
            | "exploit"
            | "storm"
            | "cascade"
            | "cycling"
            | "soulbond"
            | "daybound"
            | "nightbound"
            | "ward"
            | "crew"
            | "equip"
            | "enchant"
            | "regenerate"
            | "proliferate"
            | "investigate"
            | "scry"
            | "surveil"
            | "mill"
            | "detain"
            | "goad"
            | "exert"
            | "transform"
    )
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
    let mut static_effects = Vec::new();
    let mut spell_effects = Vec::new();
    let mut unsupported_clauses = Vec::new();

    let mut lines: Vec<String> = Vec::new();
    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed == "//" {
            continue;
        }
        for seg in split_inline_ability_clauses(trimmed) {
            lines.push(seg);
        }
    }
    let is_leveler_card = {
        let nl = normalized.to_ascii_lowercase();
        nl.contains("level up ") || nl.contains("\nlevel ")
    };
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
            if modes.is_empty()
                && let Some(inline_modes) = parse_inline_modal_modes(line)
            {
                modes = inline_modes;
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

        // 9. Inline single-keyword with trailing sentence, CR 613 static effects, or bare spell effects.
        let type_lower = card.type_line.to_ascii_lowercase();
        let is_non_permanent_spell = (type_lower.contains("instant")
            || type_lower.contains("sorcery"))
            && !(type_lower.contains("creature")
                || type_lower.contains("artifact")
                || type_lower.contains("enchantment")
                || type_lower.contains("land")
                || type_lower.contains("planeswalker")
                || type_lower.contains("battle"));
        let mut line_static = parse_static_effects(effective_line);
        if is_non_permanent_spell {
            // CR 304.2 / CR 307.2 / CR 601.2f: keep only self-spell static abilities on Instants/Sorceries.
            line_static.retain(|st| {
                matches!(
                    st,
                    StaticEffectIr::CostModification { .. }
                        | StaticEffectIr::Restriction {
                            kind: StaticRestrictionKind::CantBeCountered,
                            ..
                        }
                )
            });
        }
        let line_effects = extract_effects_from_text(effective_line);
        let inline_kws = scan_inline_standalone_keywords(effective_line);
        if !line_static.is_empty() || !line_effects.is_empty() || !inline_kws.is_empty() {
            keywords.extend(inline_kws);
            static_effects.extend(line_static);
            spell_effects.extend(line_effects);
            idx += 1;
            continue;
        }

        // 9b. Leveler tier headers (`LEVEL 1-3`, `LEVEL 4+`), bare P/T lines inside Levelers/Spacecraft,
        // and Spacecraft Station tier lines (`8+ | Flying`).
        if is_leveler_or_station_tier_line(effective_line, is_leveler_card) {
            static_effects.push(StaticEffectIr::AbilityGrant {
                subject: "~".to_owned(),
                ability: effective_line.to_owned(),
            });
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
        .saturating_add(static_effects.len())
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
        || normalized
            .to_ascii_lowercase()
            .contains("can be your commander")
        || keywords.iter().any(|k| {
            matches!(
                k,
                KeywordAbility::Partner
                    | KeywordAbility::PartnerWith(_)
                    | KeywordAbility::ChooseABackground
                    | KeywordAbility::DoctorsCompanion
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
        static_effects,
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
        "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        ir.grade as u8,
        ir.has_alternate_cost as u8,
        ir.keywords,
        ir.triggers,
        ir.activated,
        ir.modals,
        ir.saga_chapters,
        ir.replacements,
        ir.static_effects,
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
    let lo = head.to_ascii_lowercase();
    let kw = match lo.as_str() {
        "landfall" => Some(KeywordAbility::Landfall),
        "constellation" => Some(KeywordAbility::Constellation),
        _ => None,
    };
    if kw.is_some() {
        return (kw, tail);
    }
    // Strip standard MTG italic ability-word prefixes (no KeywordAbility variant needed).
    let tail_lo = tail.to_ascii_lowercase();
    if (tail_lo.starts_with("when ")
        || tail_lo.starts_with("whenever ")
        || tail_lo.starts_with("at the beginning of ")
        || tail_lo.starts_with("as long as ")
        || tail_lo.starts_with("if "))
        && head.split_whitespace().count() <= 4
        && head
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '\'' || c == '-')
    {
        return (None, tail);
    }
    (None, line)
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

fn split_inline_ability_clauses(line: &str) -> Vec<String> {
    // Leave explicit multi-mode headers intact for parse_inline_modal_modes.
    if parse_modal_header(line).is_some() {
        return vec![line.to_owned()];
    }
    // Strip single leading bare keyword before another ability clause on one line
    // (e.g. "Devoid Tap target creature.", "Menace Crew 4", "Menace Daybound", "Trample Whenever ...").
    for kw_prefix in [
        "Devoid ",
        "Menace ",
        "Soulbond ",
        "Flying ",
        "Haste ",
        "Flash ",
        "Vigilance ",
        "Trample ",
        "Lifelink ",
        "Deathtouch ",
        "Reach ",
        "Defender ",
    ] {
        if let Some(tail) = line.strip_prefix(kw_prefix)
            && !tail.is_empty()
            && (starts_distinct_ability_clause(tail)
                || tail.starts_with("Tap ")
                || tail.starts_with("Partner")
                || tail.starts_with("Destroy ")
                || tail.starts_with("Exile ")
                || tail.starts_with("Draw ")
                || tail.starts_with("Daybound")
                || tail.starts_with("Nightbound")
                || tail.starts_with("Disturb "))
        {
            let mut parts = vec![kw_prefix.trim().to_owned()];
            parts.extend(split_inline_ability_clauses(tail.trim()));
            return parts;
        }
    }
    // Only split single-line multi-ability strings when a clear boundary appears.
    if !line.contains(". ")
        && !line.contains(" [+")
        && !line.contains(" [-")
        && !line.contains(" [0]")
        && !line.starts_with("Enchant ")
    {
        return vec![line.to_owned()];
    }
    // Split leading Aura "Enchant <target>" header from attached static/triggered text.
    if line.starts_with("Enchant ") && !line.contains(". ") {
        for marker in [
            " Enchanted ",
            " You control enchanted ",
            " At the beginning of ",
            " Whenever ",
            " When ",
        ] {
            if let Some(pos) = line.find(marker) {
                let head = line[..pos].trim();
                let tail = line[pos + 1..].trim();
                if !head.is_empty() && !tail.is_empty() {
                    return vec![head.to_owned(), tail.to_owned()];
                }
            }
        }
        return vec![line.to_owned()];
    }

    let mut out = Vec::new();
    let mut cur = String::new();
    let mut rest = line;
    while let Some(pos) = rest.find(". ") {
        let head = rest[..pos].trim();
        let after = rest[pos + 2..].trim();
        let head_ends_ability = parse_keyword_line(head).is_some()
            || head.to_ascii_lowercase().starts_with("starting loyalty ")
            || head.eq_ignore_ascii_case("enters tapped")
            || head.to_ascii_lowercase().starts_with("enters with ")
            || head.to_ascii_lowercase().starts_with("enchant ");
        let after_starts_ability = starts_distinct_ability_clause(after);
        let is_regen_tail = after.eq_ignore_ascii_case("It can't be regenerated.")
            || after.eq_ignore_ascii_case("They can't be regenerated.")
            || after.eq_ignore_ascii_case("It can't be regenerated")
            || after.eq_ignore_ascii_case("They can't be regenerated");

        if !cur.is_empty() {
            cur.push_str(". ");
            cur.push_str(head);
        } else {
            cur.push_str(head);
        }
        if !is_regen_tail
            && (head_ends_ability
                || after_starts_ability
                || is_standalone_replacement_sentence(after))
            && !after.is_empty()
        {
            out.push(cur.trim().to_owned());
            cur = String::new();
        }
        rest = after;
    }
    if !rest.is_empty() {
        if !cur.is_empty() {
            cur.push_str(". ");
            cur.push_str(rest);
        } else {
            cur.push_str(rest);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    if out.is_empty() {
        vec![line.to_owned()]
    } else {
        out
    }
}

fn starts_distinct_ability_clause(text: &str) -> bool {
    let lo = text.to_ascii_lowercase();
    text.starts_with('[')
        || text.starts_with('{')
        || lo.starts_with("when ")
        || lo.starts_with("whenever ")
        || lo.starts_with("at the beginning of ")
        || lo.starts_with("at the end of ")
        || lo.starts_with("starting loyalty ")
        || lo.starts_with("enchant ")
        || lo.starts_with("equip ")
        || lo.starts_with("cycling ")
        || lo.starts_with("flashback ")
        || lo.starts_with("kicker ")
        || lo.starts_with("ward ")
        || lo.starts_with("crew ")
        || lo.starts_with("landfall ")
        || lo.starts_with("constellation ")
        || lo.starts_with("sacrifice ")
        || lo.starts_with("pay ")
        || lo.starts_with("discard ")
        || lo.starts_with("tap an untapped ")
        || lo.starts_with("activate only ")
        || (lo.starts_with('+') || lo.starts_with('-'))
            && text.split_once(':').is_some_and(|(h, _)| {
                h[1..].trim().chars().all(|c| c.is_ascii_digit()) && h.len() > 1
            })
}

fn is_standalone_replacement_sentence(text: &str) -> bool {
    let lo = text.to_ascii_lowercase();
    lo.starts_with("if ") && lo.contains(" would ") && lo.contains(" instead")
}

fn parse_inline_modal_modes(line: &str) -> Option<Vec<ModalModeSpec>> {
    let sep = line.find(" - ").or_else(|| line.find(" \u{2014} "))?;
    let tail = line[sep..]
        .trim_start_matches([' ', '-', '\u{2014}'])
        .trim();
    if tail.is_empty() {
        return None;
    }
    let parts: Vec<&str> = tail
        .split(" - ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let modes = parts
        .into_iter()
        .enumerate()
        .map(|(index, raw)| ModalModeSpec {
            index,
            effects: extract_effects_from_text(raw),
            raw_text: raw.to_owned(),
        })
        .collect();
    Some(modes)
}

fn parse_planeswalker_ability(line: &str) -> Option<ActivatedClause> {
    let (cost_str, effect_str) = line.split_once(':')?;
    let cost_trim = cost_str
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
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

/// Extracts a CR 603.4 intervening-`if` condition clause from a triggered ability line.
///
/// Matches `"When/Whenever/At the beginning of <event>, if <condition>, <effect>."` and returns
/// `<condition>`. Returns `None` when no intervening-`if` clause is present.
#[must_use]
pub fn parse_intervening_if(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    if !(lower.starts_with("when ")
        || lower.starts_with("whenever ")
        || lower.starts_with("at the beginning of ")
        || lower.starts_with("at the end of "))
    {
        return None;
    }
    let (_, after_event) = line.split_once(',')?;
    let (cond, _) = split_intervening_if(after_event.trim());
    cond
}

fn split_intervening_if(effect_part: &str) -> (Option<String>, &str) {
    let trimmed = effect_part.trim();
    let Some(rest) = strip_prefix_ci(trimmed, "if ") else {
        return (None, trimmed);
    };
    let mut search_from = 0usize;
    while let Some(rel) = rest[search_from..].find(',') {
        let idx = search_from + rel;
        let tail = rest[idx + 1..].trim();
        let tail_lo = tail.to_ascii_lowercase();
        let is_list_continuation = tail.contains(',')
            && (tail_lo.starts_with("a ")
                || tail_lo.starts_with("an ")
                || tail_lo.starts_with("and ")
                || tail_lo.starts_with("or ")
                || tail_lo.starts_with("both ")
                || tail_lo.starts_with("another "));
        if is_list_continuation {
            search_from = idx + 1;
            continue;
        }
        let cond = rest[..idx].trim();
        if cond.is_empty() {
            return (None, trimmed);
        }
        return (Some(cond.to_owned()), tail);
    }
    (None, trimmed)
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
    let (cond_part, effect_part) = if let Some(pair) = line.split_once(',') {
        pair
    } else if let Some(pair) = line.split_once(". ") {
        pair
    } else if lower.starts_with("when it deals excess damage this way ") {
        let split_at = "when it deals excess damage this way ".len();
        (&line[..split_at], &line[split_at..])
    } else {
        (line, "")
    };
    let cond_lower = cond_part.to_ascii_lowercase();
    let (_intervening_if, effect_trim) = split_intervening_if(effect_part);
    let effect_lower = effect_trim.to_ascii_lowercase();

    let event = if force_landfall
        || (cond_lower.contains("a land")
            && (cond_lower.contains("enters") || cond_lower.contains("you control enters")))
    {
        TriggerEvent::Landfall
    } else if cond_lower.contains("deals combat damage") {
        TriggerEvent::DealsCombatDamage
    } else if cond_lower.contains("is put into") && cond_lower.contains("graveyard from anywhere") {
        TriggerEvent::EntersGraveyardFromAnywhere
    } else if (cond_lower.contains("leaves") || cond_lower.contains("left"))
        && cond_lower.contains("graveyard")
    {
        TriggerEvent::LeavesGraveyard
    } else if cond_lower.contains("becomes the target of a spell")
        || cond_lower.contains("becomes the target of an opponent's spell")
        || (cond_lower.contains("becomes the target") && cond_lower.contains("spell"))
    {
        TriggerEvent::SpellTargeted
    } else if (cond_lower.contains("counter") || cond_lower.contains("counters"))
        && (cond_lower.contains("is put on")
            || cond_lower.contains("are put on")
            || cond_lower.contains("is placed on")
            || cond_lower.contains("are placed on"))
    {
        TriggerEvent::CounterPlaced
    } else if cond_lower.contains("becomes blocked") {
        TriggerEvent::BecomesBlocked
    } else if (cond_lower.contains("blocks") || cond_lower.ends_with(" block"))
        && !cond_lower.contains("attacks")
        && !cond_lower.contains("attack ")
    {
        TriggerEvent::Blocks
    } else if cond_lower.contains("becomes untapped") {
        TriggerEvent::BecomesUntapped
    } else if cond_lower.contains("becomes tapped") {
        TriggerEvent::BecomesTapped
    } else if cond_lower.contains("gain life") || cond_lower.contains("gains life") {
        TriggerEvent::GainsLife
    } else if cond_lower.contains("lose life") || cond_lower.contains("loses life") {
        TriggerEvent::LosesLife
    } else if cond_lower.contains("discard") && cond_lower.contains("card") {
        TriggerEvent::DiscardsCard
    } else if cond_lower.contains("sacrifices ") || cond_lower.contains("sacrifice ") {
        TriggerEvent::SacrificesPermanent
    } else if cond_lower.contains("enters the battlefield") || cond_lower.contains("enters") {
        TriggerEvent::EntersBattlefield
    } else if cond_lower.contains("leaves the battlefield")
        || cond_lower.contains("leaves a battlefield")
        || cond_lower.contains("left the battlefield")
        || (cond_lower.contains("battlefield")
            && (cond_lower.ends_with(" leaves") || cond_lower.contains(" leaves ")))
    {
        TriggerEvent::LeavesBattlefield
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
    } else if cond_lower.contains("beginning of") && cond_lower.contains("combat") {
        TriggerEvent::BeginningOfCombat
    } else if cond_lower.contains("beginning of") && cond_lower.contains("draw step") {
        TriggerEvent::BeginningOfDrawStep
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
        || cond_lower.contains("is cast")
        || cond_lower.contains("cast this")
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
    let cost_lower = cost_trim.to_ascii_lowercase();
    let looks_like_cost = cost_trim.contains('{')
        || cost_lower.starts_with("sacrifice ")
        || cost_lower.starts_with("discard ")
        || cost_lower.starts_with("pay ")
        || cost_lower.starts_with("remove ")
        || cost_lower.starts_with("exile ")
        || cost_lower.starts_with("tap ")
        || cost_lower.starts_with("return ")
        || cost_lower.starts_with("reveal ");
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
            let r_lower = rest.trim().to_ascii_lowercase();
            if r_lower == "~" || r_lower == "it" || r_lower.starts_with("this ") {
                atoms.push(CostAtom::SacrificeSelf);
            } else {
                atoms.push(CostAtom::Sacrifice(rest.trim().to_owned()));
            }
        } else if let Some(rest) = strip_prefix_ci(seg, "discard ") {
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::Discard(count));
        } else if lower.starts_with("pay ") && lower.contains("life") {
            let rest = &seg[4..];
            let life = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::PayLife(life));
        } else if lower.starts_with("tap ") && lower.contains("untapped creature") {
            let count = parse_leading_count(&seg[4..]).unwrap_or(1);
            atoms.push(CostAtom::TapUntappedCreature(count));
        } else if lower.starts_with("return ")
            && (lower.contains("~ to its owner's hand")
                || lower.contains("this permanent to its owner's hand")
                || lower.contains("this creature to its owner's hand")
                || lower.contains("this artifact to its owner's hand")
                || lower.contains("this enchantment to its owner's hand")
                || lower.contains("this land to its owner's hand"))
        {
            atoms.push(CostAtom::BounceSelf);
        } else if let Some(rest) = strip_prefix_ci(seg, "mill ") {
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::MillSelf(count));
        } else if let Some(rest) = strip_prefix_ci(seg, "remove ") {
            let r_lower = rest.trim().to_ascii_lowercase();
            if r_lower.contains("from among")
                || r_lower.starts_with("a counter from")
                || r_lower.contains("any counter")
            {
                let count = parse_leading_count(rest).unwrap_or(1);
                atoms.push(CostAtom::RemoveAnyCounter(count));
            } else {
                atoms.push(CostAtom::RemoveCounter(rest.trim().to_owned()));
            }
        } else if lower.starts_with("exile ") && lower.contains("graveyard") {
            let rest = &seg[6..];
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::ExileFromGraveyard(count));
        } else if lower.starts_with("exile ") && lower.contains("from your hand") {
            let rest = &seg[6..];
            let count = parse_leading_count(rest).unwrap_or(1);
            atoms.push(CostAtom::ExileFromHand(count));
        } else if lower == "exile ~" || lower == "exile it" || lower.starts_with("exile this ") {
            atoms.push(CostAtom::ExileSelf);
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
        "ascend" => return Some(KeywordAbility::Ascend),
        "doctor's companion" => return Some(KeywordAbility::DoctorsCompanion),
        "improvise" => return Some(KeywordAbility::Improvise),
        "fuse" => return Some(KeywordAbility::Fuse),
        "start your engines!" | "start your engines" => {
            return Some(KeywordAbility::StartYourEngines);
        }
        _ => {}
    }

    if let Some(rest) = strip_prefix_ci(trimmed, "entwine\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "entwine - "))
        .or_else(|| strip_prefix_ci(trimmed, "entwine "))
    {
        return Some(KeywordAbility::Entwine(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "megamorph\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "megamorph - "))
        .or_else(|| strip_prefix_ci(trimmed, "megamorph "))
    {
        return Some(KeywordAbility::Megamorph(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "prototype\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "prototype - "))
        .or_else(|| strip_prefix_ci(trimmed, "prototype "))
    {
        return Some(KeywordAbility::Prototype(rest.trim().to_owned()));
    }
    if let Some(rest) = strip_prefix_ci(trimmed, "modular\u{2014}")
        .or_else(|| strip_prefix_ci(trimmed, "modular - "))
        .or_else(|| strip_prefix_ci(trimmed, "modular "))
    {
        return Some(KeywordAbility::Modular(rest.trim().to_owned()));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "soulshift - ").or_else(|| strip_prefix_ci(trimmed, "soulshift "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Soulshift(n));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "fabricate - ").or_else(|| strip_prefix_ci(trimmed, "fabricate "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Fabricate(n));
    }
    if let Some(rest) =
        strip_prefix_ci(trimmed, "rampage - ").or_else(|| strip_prefix_ci(trimmed, "rampage "))
    {
        let n = rest.trim().parse::<u32>().ok()?;
        return Some(KeywordAbility::Rampage(n));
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
        || lower.contains(" gains ")
        || lower.contains(" are ")
        || lower.contains(" is "))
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
        ("flash", KeywordAbility::Flash),
        ("defender", KeywordAbility::Defender),
        ("prowess", KeywordAbility::Prowess),
        ("persist", KeywordAbility::Persist),
        ("undying", KeywordAbility::Undying),
        ("infect", KeywordAbility::Infect),
        ("wither", KeywordAbility::Wither),
        ("shadow", KeywordAbility::Shadow),
        ("horsemanship", KeywordAbility::Horsemanship),
        ("phasing", KeywordAbility::Phasing),
        ("changeling", KeywordAbility::Changeling),
        ("convoke", KeywordAbility::Convoke),
        ("delve", KeywordAbility::Delve),
        ("extort", KeywordAbility::Extort),
        ("myriad", KeywordAbility::Myriad),
        ("cascade", KeywordAbility::Cascade),
        ("rebound", KeywordAbility::Rebound),
        ("split second", KeywordAbility::SplitSecond),
    ];
    for (word, kw) in table {
        if contains_word(&lower, word) {
            found.push(kw.clone());
        }
    }
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("ward ") {
        let pos = search_from + rel;
        let before_ok = lower[..pos]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok {
            let rest = &line[pos + "ward ".len()..];
            let trimmed = rest
                .split(['.', ',', ';'])
                .next()
                .unwrap_or(rest)
                .split(" until end of turn")
                .next()
                .unwrap_or(rest)
                .trim();
            if !trimmed.is_empty() {
                found.push(KeywordAbility::Ward(trimmed.to_owned()));
                break;
            }
        }
        search_from = pos + "ward ".len();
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

    if let Some(rest) = strip_prefix_ci(lower.as_str(), "starting loyalty ")
        && let Some(digits) = rest.split(|c: char| !c.is_ascii_digit()).next()
        && let Ok(n) = digits.parse::<u32>()
    {
        out.push(ReplacementEffectIr::EntersWithCounters {
            count: EffectAmount::Fixed(n),
            counter_type: "loyalty".to_owned(),
        });
    }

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
        let counter_clauses: Vec<&str> = split_compound_counter_segments(tail);
        for seg in counter_clauses {
            let seg_lo = seg.to_ascii_lowercase();
            if !seg_lo.contains("counter") {
                continue;
            }
            let count = if seg_lo.contains("for each ") {
                EffectAmount::EachMatching(seg.to_owned())
            } else if let Some(n) = parse_leading_count(seg) {
                EffectAmount::Fixed(n)
            } else {
                EffectAmount::VariableX
            };
            let counter_type = extract_counter_type(seg);
            out.push(ReplacementEffectIr::EntersWithCounters {
                count,
                counter_type,
            });
        }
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

    if let Some(scope) = extract_dies_exile_scope(&lower, line) {
        out.push(ReplacementEffectIr::DiesExileInstead { scope });
    } else if lower.contains(" would ") && lower.contains(" instead") {
        let (cond, repl) = if let Some((c, r)) = line.split_once(',') {
            (c.trim().to_owned(), r.trim().to_owned())
        } else {
            (line.to_owned(), line.to_owned())
        };
        out.push(ReplacementEffectIr::WouldReplace {
            condition: cond,
            replacement: repl,
        });
    } else if lower.contains("causes a triggered ability") && lower.contains("additional time") {
        out.push(ReplacementEffectIr::WouldReplace {
            condition: "trigger multiplier".to_owned(),
            replacement: line.to_owned(),
        });
    } else if lower.starts_with("as ") && lower.contains(" enters") && lower.contains("choose ") {
        out.push(ReplacementEffectIr::WouldReplace {
            condition: "as enters choice".to_owned(),
            replacement: line.to_owned(),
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

fn find_earliest_compound_split(
    rest: &str,
    mut valid_pair: impl FnMut(&str, &str) -> bool,
) -> Option<(usize, usize)> {
    let rest_lo = rest.to_ascii_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for sep in [", and ", " and ", ", "] {
        let mut from = 0usize;
        while let Some(rel) = rest_lo[from..].find(sep) {
            let idx = from + rel;
            let before = rest[..idx].trim_end();
            let after = rest[idx + sep.len()..].trim_start();
            if valid_pair(before, after) {
                if best
                    .is_none_or(|(b_idx, b_len)| idx < b_idx || (idx == b_idx && sep.len() > b_len))
                {
                    best = Some((idx, sep.len()));
                }
                break;
            }
            from = idx + sep.len();
        }
    }
    best
}

fn split_compound_counter_segments(tail: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = tail;
    while let Some((idx, sep_len)) = find_earliest_compound_split(rest, |before, after| {
        before.to_ascii_lowercase().contains("counter")
            && after.to_ascii_lowercase().contains("counter")
    }) {
        let head = rest[..idx].trim().trim_end_matches(',');
        if !head.is_empty() {
            parts.push(head);
        }
        rest = rest[idx + sep_len..].trim();
    }
    let last = rest.trim();
    if !last.is_empty() {
        parts.push(last);
    }
    if parts.is_empty() { vec![tail] } else { parts }
}

fn extract_dies_exile_scope(lower: &str, original: &str) -> Option<String> {
    if (lower.contains(" would die") || lower.contains("would be put into a graveyard"))
        && lower.contains("exile ")
        && lower.contains(" instead")
    {
        let start = strip_prefix_ci(original, "if ").map_or(0, |_| 3);
        let slice = &original[start..];
        let slice_lo = slice.to_ascii_lowercase();
        let end = slice_lo
            .find(" would die")
            .or_else(|| slice_lo.find(" would be put into a graveyard"))
            .unwrap_or(slice.len());
        let scope = slice[..end].trim();
        return Some(if scope.is_empty() {
            "permanent".to_owned()
        } else {
            scope.to_owned()
        });
    }
    if lower.contains("instead of putting it anywhere else") && lower.contains("exile ") {
        let after = lower.find("exile ").map_or(0, |p| p + 6);
        let rest = &original[after..];
        let end = rest
            .to_ascii_lowercase()
            .find(" instead")
            .unwrap_or(rest.len());
        let scope = rest[..end].trim();
        return Some(if scope.is_empty() {
            "~".to_owned()
        } else {
            scope.to_owned()
        });
    }
    None
}

/// Extracts the optional `"unless ..."` condition from an `"enters tapped unless ..."` clause.
#[must_use]
pub fn parse_enters_tapped_unless(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let idx = lower
        .find("enters the battlefield tapped unless ")
        .map(|p| p + "enters the battlefield tapped unless ".len())
        .or_else(|| {
            lower
                .find("enters tapped unless ")
                .map(|p| p + "enters tapped unless ".len())
        })?;
    let tail = line[idx..].trim().trim_end_matches('.');
    if tail.is_empty() {
        None
    } else {
        Some(tail.to_owned())
    }
}

fn has_counter_phrase(lower: &str, kind: &str) -> bool {
    let singular = format!("{kind} counter");
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find(&singular) {
        let idx = from + rel;
        let before_ok = lower[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok {
            return true;
        }
        from = idx + singular.len();
    }
    false
}

fn extract_counter_type(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    // P/T counters are unambiguous as bare substrings.
    for pt_kind in ["+1/+1", "-1/-1", "-2/-1"] {
        if lower.contains(pt_kind) {
            return pt_kind.to_owned();
        }
    }
    // Pass 1: require explicit "<kind> counter" phrasing (CR 122.1b keyword counters and prose-colliding names).
    for kind in [
        "first strike",
        "double strike",
        "deathtouch",
        "indestructible",
        "hexproof",
        "lifelink",
        "vigilance",
        "trample",
        "flying",
        "menace",
        "reach",
        "haste",
        "shroud",
        "decayed",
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
        "rad",
        "burden",
        "blood",
        "suspect",
        "blight",
    ] {
        if has_counter_phrase(&lower, kind) {
            return kind.to_owned();
        }
    }
    // Pass 2: fallback substring match only for non-keyword, low-collision counter names.
    for kind in [
        "loyalty",
        "lore",
        "charge",
        "stun",
        "shield",
        "poison",
        "experience",
        "energy",
        "divinity",
        "storage",
        "depletion",
        "finality",
        "filibuster",
        "defense",
        "pressure",
        "knowledge",
        "bounty",
        "spore",
        "slime",
        "quest",
        "flood",
        "brick",
        "feather",
    ] {
        if contains_word(&lower, kind) {
            return kind.to_owned();
        }
    }
    "counter".to_owned()
}

/// Extracts all recognized [`AtomicEffect`] nodes from an Oracle text sentence or clause.
#[must_use]
pub fn extract_effects_from_text(text: &str) -> Vec<AtomicEffect> {
    extract_effects_inner(text, 0)
}

fn extract_effects_inner(text: &str, depth: usize) -> Vec<AtomicEffect> {
    const MAX_EFFECT_CHAIN_DEPTH: usize = 4;
    let mut effects = Vec::new();
    let raw_sentences: Vec<&str> = text
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut s_idx = 0usize;
    while s_idx < raw_sentences.len() {
        let sentence = raw_sentences[s_idx];
        s_idx += 1;
        // Split compound "and" clauses carefully only when it helps separate distinct effects.
        let lower = sentence.to_ascii_lowercase();

        // Multi-clause chaining: `If you do, ...` / `When you do, ...` / `Otherwise, ...`
        if depth < MAX_EFFECT_CHAIN_DEPTH
            && let Some(cond_prefix) = ["if you do, ", "when you do, "]
                .into_iter()
                .find(|p| lower.starts_with(p))
        {
            let tail = sentence[cond_prefix.len()..].trim();
            let then_effects = extract_effects_inner(tail, depth + 1);
            let mut else_effects = Vec::new();
            if s_idx < raw_sentences.len()
                && let Some(oth) = strip_prefix_ci(raw_sentences[s_idx], "otherwise, ")
            {
                else_effects = extract_effects_inner(oth.trim(), depth + 1);
                s_idx += 1;
            }
            effects.push(AtomicEffect::Conditional {
                condition: cond_prefix.trim_end_matches(", ").to_owned(),
                then_effects,
                else_effects,
            });
            continue;
        }
        if depth < MAX_EFFECT_CHAIN_DEPTH
            && let Some(oth) = strip_prefix_ci(sentence, "otherwise, ")
        {
            let else_effects = extract_effects_inner(oth.trim(), depth + 1);
            if let Some(AtomicEffect::Conditional {
                else_effects: prev_else,
                ..
            }) = effects.last_mut()
                && prev_else.is_empty()
            {
                *prev_else = else_effects;
            } else {
                effects.push(AtomicEffect::Conditional {
                    condition: "otherwise".to_owned(),
                    then_effects: Vec::new(),
                    else_effects,
                });
            }
            continue;
        }
        if depth < MAX_EFFECT_CHAIN_DEPTH && lower.starts_with("then ") {
            effects.extend(extract_effects_inner(&sentence[5..], depth + 1));
            continue;
        }
        if depth < MAX_EFFECT_CHAIN_DEPTH
            && lower.contains(", then ")
            && let Some((head, tail)) = sentence.split_once(", then ")
        {
            let head_lower = head.to_ascii_lowercase();
            let tail_lower = tail.to_ascii_lowercase();
            // Keep `, then shuffle` attached to SearchLibrary so `shuffle: true` is preserved.
            let is_search_shuffle = head_lower.contains("search ")
                && head_lower.contains("library")
                && tail_lower.contains("shuffle");
            if !is_search_shuffle {
                // Preserve flicker atomic pattern (`Exile target ..., then return it to the battlefield`)
                if head_lower.contains("exile ")
                    && tail_lower.contains("return ")
                    && tail_lower.contains("battlefield")
                {
                    let delayed_end_step = tail_lower.contains("end step");
                    effects.push(AtomicEffect::FlickerExileReturn {
                        target: extract_target_phrase(head, "exile "),
                        delayed_end_step,
                    });
                    continue;
                }
                let mut head_effs = extract_effects_inner(head, depth + 1);
                head_effs.extend(extract_effects_inner(tail, depth + 1));
                if !head_effs.is_empty() {
                    effects.extend(head_effs);
                    continue;
                }
            }
        }
        if lower.starts_with("where x is the number of ")
            || lower.starts_with("x is the number of ")
        {
            effects.push(AtomicEffect::Conditional {
                condition: sentence.to_owned(),
                then_effects: Vec::new(),
                else_effects: Vec::new(),
            });
            continue;
        }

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
        // Add mana (`Add {C}{C}`, `Add {R} or {W}`, `Add seven {R}`, `adds one mana of`, etc.)
        if let Some(pos) = lower.find("add {") {
            let mana_tail = &sentence[pos + 4..];
            let symbols = extract_mana_symbol_expr(mana_tail);
            if symbols.contains('{') {
                effects.push(AtomicEffect::AddMana { symbols });
            }
        } else if let Some(pos) = lower.find("adds {") {
            let mana_tail = &sentence[pos + 5..];
            let symbols = extract_mana_symbol_expr(mana_tail);
            if symbols.contains('{') {
                effects.push(AtomicEffect::AddMana { symbols });
            }
        } else if let Some(pos) = lower.find("add ")
            && let Some(word_end) = lower[pos + 4..].find(" {")
            && parse_leading_count(&lower[pos + 4..pos + 4 + word_end]).is_some()
        {
            let mana_tail = &sentence[pos + 4 + word_end + 1..];
            let symbols = extract_mana_symbol_expr(mana_tail);
            if symbols.contains('{') {
                effects.push(AtomicEffect::AddMana { symbols });
            }
        } else if let Some(pos) = lower.find("add an amount of {") {
            let mana_tail = &sentence[pos + "add an amount of ".len()..];
            let symbols = extract_mana_symbol_expr(mana_tail);
            if symbols.contains('{') {
                effects.push(AtomicEffect::AddMana { symbols });
            }
        } else if lower.contains("add one mana of any color")
            || lower.contains("adds one mana of any")
            || lower.contains("adds one mana of that")
            || lower.contains("adds one mana of the chosen")
            || lower.contains("adds one mana of each color")
            || lower.contains("add one mana of any type")
            || lower.contains("add one mana of that")
            || lower.contains("add one mana of the chosen")
            || lower.contains("add two mana of the chosen")
            || lower.contains("add one mana of each color")
            || lower.contains("add mana of each color")
            || lower.contains("add mana of any color")
            || lower.contains("add mana of any type")
            || lower.contains("add two mana of any")
            || lower.contains("add three mana of any")
            || lower.contains("add four mana of any")
            || lower.contains("add five mana of any")
            || lower.contains("add two mana of different colors")
            || lower.contains("add three mana of different colors")
            || lower.contains("add x mana of any")
            || lower.contains("add up to x mana of any")
            || lower.contains("mana in any combination")
            || lower.contains("mana of any combination")
            || lower.contains("adds an additional ")
            || lower.contains("add an additional ")
        {
            effects.push(AtomicEffect::AddMana {
                symbols: "ANY".to_owned(),
            });
        }
        // Draw cards (explicit count, "that many cards", or bare plural "draw cards")
        if let Some(count) = extract_draw_count(&lower) {
            effects.push(AtomicEffect::DrawCards {
                count,
                target: infer_player_target(&lower),
            });
        } else if lower.contains("draw that many cards")
            || lower.contains("draws that many cards")
            || lower.contains("draw cards")
            || lower.contains("draws cards")
        {
            effects.push(AtomicEffect::DrawCards {
                count: EffectAmount::VariableX,
                target: infer_player_target(&lower),
            });
        }
        // Counter target/matching spell or ability
        if (lower.contains("counter target ")
            && (lower.contains("spell")
                || lower.contains("activated")
                || lower.contains("triggered")))
            || lower.contains("counter that spell")
            || lower.contains("counter it")
        {
            let conditional_cost = extract_unless_clause(sentence);
            let target = if lower.contains("activated") || lower.contains("triggered") {
                "target ability"
            } else {
                "target spell"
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
            // Single/targeted Destroy & Exile (including "up to N target ...", "each", "one of those")
            if lower.contains("destroy target ")
                || lower.contains("destroy up to ")
                || lower.contains("destroy ~")
                || lower.contains("destroy it")
                || lower.contains("destroy that ")
                || lower.contains("destroy each ")
                || lower.contains("destroy one of those")
                || lower.contains("destroy x target ")
            {
                effects.push(AtomicEffect::DestroyTarget {
                    target: extract_target_phrase(sentence, "destroy "),
                    cant_regenerate: lower.contains("can't be regenerated"),
                });
            }
            if lower.contains("exile target ")
                || lower.contains("exile another target ")
                || lower.contains("exile up to ")
                || lower.contains("exile the top ")
                || lower.contains("exiles the top ")
                || lower.contains("exiles all ")
                || lower.contains("exile ~")
                || lower.contains("exile it")
                || lower.contains("exile that ")
                || lower.contains("exile those ")
                || lower.contains("exile them")
                || lower.contains("exile each ")
                || lower.contains("exile one of them")
                || lower.contains("exile an ")
                || lower.contains("exile a ")
                || lower.contains("exiles a ")
                || lower.contains("exiles it")
                || (lower.starts_with("exile ") && lower.contains(" target "))
                || lower.starts_with("exile all cards from ")
            {
                let verb = if lower.contains("exiles ") {
                    "exiles "
                } else {
                    "exile "
                };
                effects.push(AtomicEffect::ExileTarget {
                    target: extract_target_phrase(sentence, verb),
                });
            }
        }
        // Investigate (CR 701.45a: creates a Clue artifact token)
        if contains_word(&lower, "investigate") {
            let count = extract_investigate_count(&lower);
            effects.push(AtomicEffect::CreateTokens {
                count: count.clone(),
                power: None,
                toughness: None,
                name_or_types: "Clue artifact token".to_owned(),
            });
            effects.push(AtomicEffect::Investigate { count });
        }
        // Proliferate & Populate
        if contains_word(&lower, "proliferate") {
            effects.push(AtomicEffect::Proliferate);
        }
        if contains_word(&lower, "populate") {
            effects.push(AtomicEffect::Populate);
        }
        // Gain control
        if lower.contains("gain control of ") || lower.contains("gains control of ") {
            let verb = if lower.contains("gains control of ") {
                "gains control of "
            } else {
                "gain control of "
            };
            effects.push(AtomicEffect::GainControl {
                target: extract_target_phrase(sentence, verb),
                until_end_of_turn: lower.contains("until end of turn"),
            });
        }
        // Copy object or spell
        if lower.contains("copy target ")
            || lower.contains("copy that spell")
            || lower.contains("becomes a copy of ")
            || lower.contains("become a copy of ")
        {
            let is_spell = lower.contains("spell");
            let verb = if lower.contains("copy of ") {
                "copy of "
            } else {
                "copy "
            };
            effects.push(AtomicEffect::CopyObject {
                target: extract_target_phrase(sentence, verb),
                is_spell,
            });
        }
        // Fight
        if lower.contains(" fights ") || lower.contains(" fight ") {
            let verb = if lower.contains(" fights ") {
                " fights "
            } else {
                " fight "
            };
            let (subj, tgt) = if let Some(idx) = lower.find(verb) {
                (
                    sentence[..idx].trim().to_owned(),
                    sentence[idx + verb.len()..].trim().to_owned(),
                )
            } else {
                ("~".to_owned(), "target creature".to_owned())
            };
            effects.push(AtomicEffect::Fight {
                subject: subj,
                target: tgt,
            });
        }
        // Damage prevention
        if lower.contains("prevent all ")
            || lower.contains("prevent the next ")
            || lower.contains("prevent that damage")
        {
            let amount = if lower.contains("prevent all ") || lower.contains("prevent that damage")
            {
                EffectAmount::VariableX
            } else {
                extract_verb_amount(&lower, "prevent the next ").unwrap_or(EffectAmount::Fixed(1))
            };
            effects.push(AtomicEffect::DamagePrevent {
                amount,
                target: sentence.to_owned(),
            });
        }
        // Remove counters
        if (lower.contains("remove ") || lower.contains("removes ")) && lower.contains("counter") {
            let verb = if lower.contains("removes ") {
                "removes "
            } else {
                "remove "
            };
            let count = extract_verb_amount(&lower, verb).unwrap_or(EffectAmount::Fixed(1));
            let target =
                extract_after_keyword(sentence, " from ").unwrap_or_else(|| "target".to_owned());
            effects.push(AtomicEffect::RemoveCounters {
                count,
                counter_type: extract_counter_type(&lower),
                target,
            });
        }
        // Transform
        if lower.starts_with("transform ")
            || lower.contains("transform ~")
            || lower.contains("transforms ")
            || lower.contains("transform target ")
        {
            effects.push(AtomicEffect::Transform {
                target: if lower.contains("target ") {
                    extract_target_phrase(sentence, "transform ")
                } else {
                    "~".to_owned()
                },
            });
        }
        // Attach
        if lower.contains("attach ")
            && let Some(to_idx) = lower.find(" to ")
        {
            let att = extract_target_phrase(&sentence[..to_idx], "attach ");
            let tgt = sentence[to_idx + 4..].trim().to_owned();
            effects.push(AtomicEffect::Attach {
                attachment: att,
                target: tgt,
            });
        }
        // Play / cast from exile
        if (lower.contains("may play") || lower.contains("may cast"))
            && (lower.contains("exile") || lower.contains("exiled"))
        {
            let duration = if lower.contains("until the end of your next turn") {
                "until_end_of_next_turn"
            } else if lower.contains("this turn") {
                "this_turn"
            } else if lower.contains("for as long as") {
                "as_long_as_exiled"
            } else {
                "specified"
            };
            effects.push(AtomicEffect::PlayFromExile {
                filter: sentence.to_owned(),
                duration: duration.to_owned(),
            });
        }
        // Phase out
        if lower.contains("phase out") || lower.contains("phases out") {
            let tgt = if lower.contains("target ") {
                extract_target_phrase(sentence, "target ")
            } else {
                sentence.to_owned()
            };
            effects.push(AtomicEffect::PhaseOut { target: tgt });
        }
        // Goad
        if contains_word(&lower, "goad") || contains_word(&lower, "goads") {
            effects.push(AtomicEffect::Goad {
                target: extract_target_phrase(sentence, "goad "),
            });
        }
        // Choose a color / creature type
        if lower.contains("choose a color") {
            effects.push(AtomicEffect::ChooseColor);
        }
        if lower.contains("choose a creature type") {
            effects.push(AtomicEffect::ChooseCreatureType);
        }
        // Generic move zone (library top/bottom)
        if lower.contains("on the bottom of its owner's library")
            || lower.contains("on top of its owner's library")
            || lower.contains("into its owner's library")
        {
            let to = if lower.contains("bottom") {
                "library_bottom"
            } else if lower.contains("on top") {
                "library_top"
            } else {
                "library"
            };
            effects.push(AtomicEffect::MoveZone {
                target: extract_target_phrase(sentence, "put "),
                from: "battlefield_or_graveyard".to_owned(),
                to: to.to_owned(),
            });
        }
        // Set base P/T effect
        if lower.contains("base power and toughness")
            && let Some((p, t)) = extract_slash_pt_pair(&lower)
        {
            effects.push(AtomicEffect::SetBasePt {
                target: infer_player_or_perm_subject(sentence, &lower),
                power: p,
                toughness: t,
            });
        }
        // Damage (fixed, X, "equal to", "that much", or bare "deals damage to ...")
        if let Some(amount) = extract_damage_amount(&lower) {
            effects.push(AtomicEffect::DealDamage {
                amount,
                target: extract_after_keyword(sentence, " to ")
                    .unwrap_or_else(|| "any target".to_owned()),
            });
        } else if (lower.contains("deals that much damage")
            || lower.contains("deal that much damage")
            || lower.contains("deals damage to "))
            && !lower.contains(" would deal damage")
        {
            effects.push(AtomicEffect::DealDamage {
                amount: EffectAmount::VariableX,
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
        // Tokens (also emit CreatePredefinedToken when a predefined CR 111.10 kind matches)
        let tok_effs = extract_token_effects(sentence, &lower);
        for tok in &tok_effs {
            if let AtomicEffect::CreateTokens {
                count,
                name_or_types,
                ..
            } = tok
                && let Some(kind) = classify_predefined_token(name_or_types)
                && kind != PredefinedTokenKind::Clue
            {
                effects.push(AtomicEffect::CreatePredefinedToken {
                    count: count.clone(),
                    kind,
                });
            }
        }
        effects.extend(tok_effs);
        // Search library
        if lower.contains("search your library")
            || lower.contains("search their library")
            || lower.contains("search its controller's library")
            || lower.contains("search target player's library")
            || lower.contains("search target opponent's library")
            || lower.contains("search its owner's library")
            || lower.contains("search its owner's graveyard, hand, and library")
            || lower.contains("search target player's graveyard, hand, and library")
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
        // Mill (modern and legacy "put the top N cards ... into ... graveyard"), Scry, Surveil
        if let Some(count) =
            extract_verb_amount(&lower, "mills ").or_else(|| extract_verb_amount(&lower, "mill "))
        {
            effects.push(AtomicEffect::Mill {
                count,
                target: infer_player_target(&lower),
            });
        } else if lower.contains("mills cards") || lower.contains("mill cards") {
            effects.push(AtomicEffect::Mill {
                count: EffectAmount::VariableX,
                target: infer_player_target(&lower),
            });
        } else if lower.contains("put the top ") && lower.contains("into their graveyard")
            || lower.contains("put the top ") && lower.contains("into your graveyard")
            || lower.contains("puts the top ") && lower.contains("into their graveyard")
            || lower.contains("puts the top ") && lower.contains("into his or her graveyard")
        {
            let count = extract_verb_amount(&lower, "put the top ")
                .or_else(|| extract_verb_amount(&lower, "puts the top "))
                .unwrap_or(EffectAmount::Fixed(1));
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
        if lower.contains("return ")
            && (lower.contains("target ")
                || lower.contains("up to ")
                || lower.contains("return it "))
            && (lower.contains("to its owner's hand") || lower.contains("to their owners' hands"))
        {
            effects.push(AtomicEffect::BounceToHand {
                target: extract_target_phrase(sentence, "return "),
            });
        }
        // Return or put from graveyard / hand / exile onto battlefield
        if (lower.contains("return ")
            || lower.contains("returns ")
            || lower.contains("put ")
            || lower.contains("puts "))
            && (lower.contains("from ") && lower.contains("graveyard")
                || lower.contains("from your hand onto the battlefield")
                || lower.contains("from their hand onto the battlefield")
                || lower.contains("return it to the battlefield")
                || lower.contains("returns it to the battlefield")
                || lower.contains("return that card to the battlefield")
                || lower.contains("return ~ to the battlefield")
                || lower.contains("return to the battlefield")
                || lower.contains("put it onto the battlefield")
                || lower.contains("put that card onto the battlefield")
                || lower.contains("put those ") && lower.contains("onto the battlefield")
                || lower.contains("put all ") && lower.contains("onto the battlefield")
                || lower.contains("put a creature card from your hand")
                || lower.contains("onto the battlefield under your control"))
            && (lower.contains("onto the battlefield")
                || lower.contains("to the battlefield")
                || lower.contains("into your hand")
                || lower.contains("to your hand")
                || lower.contains("to their owner's hand")
                || lower.contains("to its owner's hand")
                || lower.contains("to their hands"))
        {
            let verb = if lower.contains("returns ") {
                "returns "
            } else if lower.contains("return ") {
                "return "
            } else if lower.contains("puts ") {
                "puts "
            } else {
                "put "
            };
            let destination =
                if lower.contains("to the battlefield") || lower.contains("onto the battlefield") {
                    "battlefield"
                } else {
                    "hand"
                };
            effects.push(AtomicEffect::ReturnFromGraveyard {
                filter: extract_target_phrase(sentence, verb),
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
            || lower.starts_with("tap enchanted ")
            || lower.starts_with("tap equipped ")
            || lower.contains(", tap target ")
            || lower.contains(", tap up to ")
            || lower.contains("may tap target ")
            || lower.contains("tap ~")
        {
            effects.push(AtomicEffect::TapOrUntap {
                action: TapAction::Tap,
                target: extract_target_phrase(sentence, "tap "),
            });
        } else if lower.starts_with("untap all ")
            || lower.starts_with("untap target ")
            || lower.starts_with("untap up to ")
            || lower.starts_with("untap each ")
            || lower.starts_with("untap enchanted ")
            || lower.starts_with("untap equipped ")
            || lower.starts_with("untap this ")
            || lower.starts_with("untap it")
            || lower.starts_with("untap that ")
            || lower.contains(", untap target ")
            || lower.contains(", untap each ")
            || lower.contains(", untap enchanted ")
            || lower.contains(", untap equipped ")
            || lower.contains(", untap this ")
            || lower.contains(", untap it")
            || lower.contains(", untap ~")
            || lower.contains("untap that ")
            || lower.contains("untap ~")
            || lower.contains("may untap ")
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
        // Return exiled cards/permanents back to the battlefield or hand (e.g. Banisher Priest / O-Ring LTB)
        if (lower.contains("exiled with") || lower.contains("the exiled card"))
            && (lower.contains("return all ")
                || lower.contains("return that ")
                || lower.contains("return the ")
                || lower.contains("returns to the battlefield"))
        {
            let to = if lower.contains("hand") {
                "hand"
            } else {
                "battlefield"
            };
            effects.push(AtomicEffect::MoveZone {
                target: "cards exiled with source".to_owned(),
                from: "exile".to_owned(),
                to: to.to_owned(),
            });
        }
        // Return delayed-trigger subject back to owner's hand (`return that creature to its owner's hand`)
        if lower.contains("return ")
            && (lower.contains("that creature")
                || lower.contains("that permanent")
                || lower.contains("those creatures")
                || lower.contains("those cards")
                || lower.contains("them to their owners' hands"))
            && (lower.contains("owner's hand") || lower.contains("owners' hands"))
        {
            effects.push(AtomicEffect::BounceToHand {
                target: extract_target_phrase(sentence, "return "),
            });
        }
        // Put, distribute, double, or gain counters (incl. experience / poison / rad / energy)
        if (lower.contains("put ")
            || lower.contains("puts ")
            || lower.contains("distribute ")
            || lower.contains("additional +1/+1 counter")
            || lower.contains("additional loyalty counter")
            || lower.contains("poison counter")
            || lower.contains("rad counter")
            || lower.contains("you get an experience counter")
            || lower.contains("double the number of each kind of counter"))
            && lower.contains("counter")
        {
            let verb = if lower.contains("distribute ") {
                "distribute "
            } else if lower.contains("double ") {
                "double "
            } else if lower.contains("puts ") {
                "puts "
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
        } else if lower.contains("you get {e}")
            || lower.contains("get an amount of {e}")
            || lower.contains("get one or more {e}")
            || lower.contains("get that many {e}")
            || lower.contains("gets that many {e}")
        {
            effects.push(AtomicEffect::PutCounters {
                count: if lower.contains("{e}")
                    && !lower.contains("amount of {e}")
                    && !lower.contains("that many {e}")
                {
                    EffectAmount::Fixed(u32::try_from(lower.matches("{e}").count()).unwrap_or(1))
                } else {
                    EffectAmount::VariableX
                },
                counter_type: "energy".to_owned(),
                target: "you".to_owned(),
            });
        }
        // Regenerate
        if lower.starts_with("regenerate ") {
            effects.push(AtomicEffect::Regenerate {
                target: sentence[11..].trim().to_owned(),
            });
        }
        // Discard
        if lower.contains("discard your hand") || lower.contains("discards their hand") {
            effects.push(AtomicEffect::DiscardCards {
                count: EffectAmount::VariableX,
                target: infer_player_target(&lower),
            });
        } else if let Some(count) = extract_verb_amount(&lower, "discards ")
            .or_else(|| extract_verb_amount(&lower, "discard "))
        {
            effects.push(AtomicEffect::DiscardCards {
                count,
                target: infer_player_target(&lower),
            });
        }
        // Sacrifice (singular and plural "each opponent sacrifices a creature")
        if (lower.contains("sacrifice ") || lower.contains("sacrifices "))
            && !sentence.contains(':')
        {
            let verb = if lower.contains("sacrifices ") {
                "sacrifices "
            } else {
                "sacrifice "
            };
            effects.push(AtomicEffect::SacrificePermanent {
                filter: extract_after_keyword(sentence, verb)
                    .unwrap_or_else(|| "permanent".to_owned()),
                target: infer_player_target(&lower),
            });
        }
        // Look at or reveal top card(s) of library
        if (lower.contains("look at the top ")
            || lower.contains("reveal the top ")
            || lower.contains("reveals the top ")
            || lower.contains("reveal cards from the top ")
            || lower.contains("reveals x cards from ")
            || lower.contains("reveals a number of cards ")
            || lower.contains("reveal that many cards from the top ")
            || lower.contains("reveal the first card you draw"))
            && (lower.contains("library") || lower.contains("hand") || lower.contains("you draw"))
        {
            let prefix = if lower.contains("look at the top ") {
                "look at the top "
            } else if lower.contains("reveals the top ") {
                "reveals the top "
            } else {
                "reveal the top "
            };
            let count = extract_verb_amount(&lower, prefix)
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
        // Static/triggered ability grant or recognized Aura/static rules clause
        if effects.is_empty() && is_recognized_static_or_keyword_clause(sentence, &lower) {
            let target = if lower.starts_with("enchant ") {
                sentence[8..].trim().to_owned()
            } else if lower.contains("enchanted creature") {
                "enchanted creature".to_owned()
            } else if lower.contains("equipped creature") {
                "equipped creature".to_owned()
            } else {
                sentence.to_owned()
            };
            effects.push(AtomicEffect::GrantAbility {
                target,
                ability: sentence.to_owned(),
            });
        }
    }
    effects
}

fn extract_mana_symbol_expr(mana_tail: &str) -> String {
    // Capture simple chains like `{C}{C}`, `{R} or {W}`, `{B}, {R}, or {G}`.
    let mut end = 0usize;
    let bytes = mana_tail.as_bytes();
    while end < bytes.len() {
        let ch = bytes[end] as char;
        if ch == '{' || ch == '}' || ch == '/' || ch == ',' || ch.is_ascii_alphanumeric() {
            end += 1;
        } else if ch == ' ' {
            let rest = mana_tail[end + 1..].trim_start();
            if rest.starts_with('{') || rest.starts_with("or {") {
                end += 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    mana_tail[..end].trim().trim_end_matches(',').to_owned()
}

fn extract_slash_pt_pair(lower: &str) -> Option<(i32, i32)> {
    for tok in lower.split_whitespace() {
        let clean =
            tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '/' && c != '-' && c != '+');
        if let Some((p_s, t_s)) = clean.split_once('/')
            && let (Ok(p), Ok(t)) = (p_s.parse::<i32>(), t_s.parse::<i32>())
            && !clean.starts_with('+')
            && !clean.starts_with('-')
        {
            return Some((p, t));
        }
    }
    None
}

fn infer_player_or_perm_subject(sentence: &str, lower: &str) -> String {
    if lower.contains("enchanted creature") {
        "enchanted creature".to_owned()
    } else if lower.contains("equipped creature") {
        "equipped creature".to_owned()
    } else if lower.contains("target creature") {
        "target creature".to_owned()
    } else if lower.contains("each creature") {
        "each creature".to_owned()
    } else {
        sentence.to_owned()
    }
}

/// Extracts CR 613 continuous static effects and gameplay restrictions from a line.
#[must_use]
pub fn parse_static_effects(line: &str) -> Vec<StaticEffectIr> {
    let mut out = Vec::new();
    let trimmed = line.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return out;
    }
    let lower = trimmed.to_ascii_lowercase();
    // CR 611.2 vs CR 611.3: fixed-duration resolution effects are one-shot spell effects,
    // not continuous static abilities on permanents.
    let has_temp_duration = lower.contains("until end of turn")
        || lower.contains("this turn")
        || lower.contains("until your next turn")
        || lower.contains("until end of combat");

    // Cost modifications (tax & reduction).
    for red in parse_cost_reductions(trimmed) {
        out.push(StaticEffectIr::CostModification {
            is_tax: false,
            amount: red.amount,
            subject: red.subject,
            is_activation: red.is_activation,
        });
    }
    if (lower.contains("cost {") || lower.contains("costs {")) && lower.contains("more to ") {
        let is_activation = lower.contains("more to activate");
        let amount = extract_brace_symbols(trimmed)
            .into_iter()
            .next()
            .unwrap_or_else(|| "{1}".to_owned());
        let subject = trimmed
            .split("cost")
            .next()
            .unwrap_or(trimmed)
            .trim()
            .to_owned();
        out.push(StaticEffectIr::CostModification {
            is_tax: true,
            amount,
            subject,
            is_activation,
        });
    }

    if has_temp_duration {
        if lower.contains("can't be countered") {
            out.push(StaticEffectIr::Restriction {
                kind: StaticRestrictionKind::CantBeCountered,
                detail: trimmed.to_owned(),
            });
        }
        return out;
    }

    // Layer 7c lord buffs.
    for buff in parse_lord_buffs(trimmed) {
        out.push(StaticEffectIr::ModifyPt {
            subject: buff.scope,
            power_delta: buff.power_delta,
            toughness_delta: buff.toughness_delta,
            excludes_self: buff.excludes_self,
        });
    }

    // Layer 6 keyword grants.
    for grant in parse_keyword_grants(trimmed) {
        for kw in grant.keywords {
            out.push(StaticEffectIr::AbilityGrant {
                subject: grant.scope.clone(),
                ability: kw.mechanic_key().to_owned(),
            });
        }
    }

    // Layer 1 copy/clone static text.
    if lower.contains("enters as a copy of ") || lower.contains("enter as a copy of ") {
        out.push(StaticEffectIr::CopyOrClone {
            subject: "~".to_owned(),
            target: extract_target_phrase(trimmed, "copy of "),
        });
    }

    // Layer 4 type/subtype changes.
    if lower.starts_with("nonbasic lands are ")
        || lower.starts_with("each land is a ")
        || lower.starts_with("all creatures are ")
        || lower.contains("in addition to their other types")
        || lower.contains("in addition to its other types")
        || lower.contains("are every creature type")
    {
        let additive = lower.contains("in addition to");
        let subject = trimmed
            .split(" are ")
            .next()
            .or_else(|| trimmed.split(" is ").next())
            .unwrap_or(trimmed)
            .trim()
            .to_owned();
        out.push(StaticEffectIr::TypeChange {
            subject,
            types: trimmed.to_owned(),
            additive,
        });
    }

    // Layer 5 color changes.
    if lower.contains("in addition to its other colors")
        || lower.contains("in addition to their other colors")
        || (lower.contains("are ")
            && (lower.contains("white")
                || lower.contains("blue")
                || lower.contains("black")
                || lower.contains("red")
                || lower.contains("green"))
            && lower.contains("color"))
    {
        let additive = lower.contains("in addition to");
        out.push(StaticEffectIr::ColorChange {
            subject: infer_player_or_perm_subject(trimmed, &lower),
            colors: trimmed.to_owned(),
            additive,
        });
    }

    // Layer 6 ability removal.
    if lower.contains("lose all abilities") || lower.contains("loses all abilities") {
        out.push(StaticEffectIr::AbilityRemoval {
            subject: infer_player_or_perm_subject(trimmed, &lower),
            ability: "all".to_owned(),
        });
    } else if lower.contains("lose flying") || lower.contains("loses flying") {
        out.push(StaticEffectIr::AbilityRemoval {
            subject: infer_player_or_perm_subject(trimmed, &lower),
            ability: "flying".to_owned(),
        });
    }

    // Layer 7a characteristic-defining P/T.
    if lower.contains("power and toughness are each equal to")
        || lower.contains("power is equal to")
        || lower.contains("toughness is equal to")
    {
        out.push(StaticEffectIr::CharacteristicPt {
            subject: "~".to_owned(),
            expression: trimmed.to_owned(),
        });
    }

    // Layer 7b set base P/T.
    if (lower.contains("have base power and toughness")
        || lower.contains("has base power and toughness"))
        && let Some((p, t)) = extract_slash_pt_pair(&lower)
    {
        out.push(StaticEffectIr::SetPt {
            subject: infer_player_or_perm_subject(trimmed, &lower),
            power: p,
            toughness: t,
        });
    }

    // Layer 7d switch P/T.
    if (lower.contains("switch") || lower.contains("are switched"))
        && lower.contains("power and toughness")
    {
        out.push(StaticEffectIr::SwitchPt {
            subject: infer_player_or_perm_subject(trimmed, &lower),
        });
    }

    // Static restrictions & combat mandates.
    let restriction_checks: &[(&str, StaticRestrictionKind)] = &[
        ("can't be countered", StaticRestrictionKind::CantBeCountered),
        ("can't be blocked", StaticRestrictionKind::CantBeBlocked),
        ("can't attack", StaticRestrictionKind::CantAttack),
        ("can't block", StaticRestrictionKind::CantBlock),
        ("can block only ", StaticRestrictionKind::CantBlock),
        ("can't gain life", StaticRestrictionKind::CantGainLife),
        ("can't lose the game", StaticRestrictionKind::CantLoseGame),
        ("can't win the game", StaticRestrictionKind::CantWinGame),
        (
            "can't search libraries",
            StaticRestrictionKind::CantSearchLibraries,
        ),
        (
            "can't activate abilities",
            StaticRestrictionKind::CantActivateAbilities,
        ),
        ("can't cast ", StaticRestrictionKind::CantCast),
        ("doesn't untap during", StaticRestrictionKind::DoesntUntap),
        ("don't untap during", StaticRestrictionKind::DoesntUntap),
        (
            "attacks each combat if able",
            StaticRestrictionKind::MustAttackIfAble,
        ),
        (
            "attack each combat if able",
            StaticRestrictionKind::MustAttackIfAble,
        ),
        (
            "must be blocked if able",
            StaticRestrictionKind::MustBlockIfAble,
        ),
        ("can be your commander", StaticRestrictionKind::Other),
    ];
    for &(phrase, kind) in restriction_checks {
        if lower.contains(phrase) {
            out.push(StaticEffectIr::Restriction {
                kind,
                detail: trimmed.to_owned(),
            });
            break;
        }
    }

    out
}

fn is_leveler_or_station_tier_line(line: &str, is_leveler_card: bool) -> bool {
    let lo = line.trim().to_ascii_lowercase();
    if let Some(rest) = lo.strip_prefix("level ") {
        return rest.starts_with(|c: char| c.is_ascii_digit());
    }
    if is_leveler_card && extract_slash_pt_pair(&lo).is_some() && !lo.contains(' ') {
        return true;
    }
    // Spacecraft Station tier lines: `8+ | Flying` or `12+ | ...`
    if let Some((left, right)) = lo.split_once('|') {
        let lt = left.trim();
        let rt = right.trim();
        if let Some(digits) = lt.strip_suffix('+')
            && !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && !rt.is_empty()
        {
            return true;
        }
    }
    false
}

fn is_recognized_static_or_keyword_clause(sentence: &str, lower: &str) -> bool {
    if (lower.contains(" have ")
        || lower.contains(" has ")
        || lower.contains(" gain ")
        || lower.contains(" gains ")
        || lower.contains(" are ")
        || lower.contains(" is "))
        && !scan_inline_granted_keywords(sentence).is_empty()
    {
        return true;
    }
    let lo = lower.trim().trim_end_matches('.');
    // Handle comma-separated bare keyword lines like "Flying, fear." where one
    // token is a non-IR keyword alongside an evergreen keyword.
    if lo.contains(", ") {
        let parts: Vec<&str> = lo
            .split(", ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() >= 2
            && parts.iter().all(|p| {
                parse_single_keyword(p).is_some()
                    || matches!(
                        *p,
                        "devoid"
                            | "intimidate"
                            | "fear"
                            | "evolve"
                            | "exalted"
                            | "battle cry"
                            | "exploit"
                            | "banding"
                            | "flanking"
                            | "mentor"
                            | "dethrone"
                            | "melee"
                            | "training"
                            | "enlist"
                            | "riot"
                            | "unleash"
                            | "soulbond"
                            | "undying"
                            | "daybound"
                            | "nightbound"
                            | "decayed"
                            | "bargain"
                            | "imprint"
                            | "myriad"
                    )
            })
        {
            return true;
        }
    }
    if matches!(
        lo,
        "devoid"
            | "intimidate"
            | "fear"
            | "evolve"
            | "exalted"
            | "battle cry"
            | "exploit"
            | "banding"
            | "flanking"
            | "mentor"
            | "dethrone"
            | "melee"
            | "training"
            | "enlist"
            | "riot"
            | "unleash"
            | "soulbond"
            | "undying"
            | "decayed"
            | "bargain"
            | "imprint"
            | "myriad"
            | "transform"
            | "station"
            | "swampwalk"
            | "islandwalk"
            | "forestwalk"
            | "mountainwalk"
            | "plainswalk"
            | "daybound"
            | "nightbound"
            | "spree"
            | "living weapon"
            | "job select"
            | "retrace"
            | "assist"
            | "umbra armor"
            | "totem armor"
            | "cipher"
            | "for mirrodin!"
            | "sunburst"
            | "skulk"
            | "learn"
            | "double team"
            | "living metal"
            | "demonstrate"
            | "ravenous"
            | "compleated"
            | "gravestorm"
            | "ripple"
            | "haunt"
            | "conspire"
            | "recover"
            | "hideaway"
            | "epic"
            | "provoke"
            | "champion"
            | "aura swap"
            | "fortify"
            | "split second"
            | "attacks each combat if able"
            | "skip your draw step"
            | "players skip their untap steps"
            | "end the turn"
            | "mana pools don't empty as steps and phases end"
    ) {
        return true;
    }
    lo.starts_with("enchant ")
        || lo.starts_with("bushido ")
        || lo.starts_with("dash ")
        || lo.starts_with("morph ")
        || lo.starts_with("escape ")
        || lo.starts_with("fading ")
        || lo.starts_with("vanishing ")
        || lo.starts_with("echo ")
        || lo.starts_with("scavenge ")
        || lo.starts_with("disturb ")
        || lo.starts_with("disguise ")
        || lo.starts_with("blitz ")
        || lo.starts_with("blitz-")
        || lo.starts_with("offspring ")
        || lo.starts_with("backup ")
        || lo.starts_with("saddle ")
        || lo.starts_with("plot ")
        || lo.starts_with("craft ")
        || lo.starts_with("bargain ")
        || lo.starts_with("afterlife ")
        || lo.starts_with("afflict ")
        || lo.starts_with("outlast ")
        || lo.starts_with("renown ")
        || lo.starts_with("embalm ")
        || lo.starts_with("eternalize ")
        || lo.starts_with("evoke ")
        || lo.starts_with("encore ")
        || lo.starts_with("suspend ")
        || lo.starts_with("bloodthirst ")
        || lo.starts_with("discover ")
        || lo.starts_with("sneak ")
        || lo.starts_with("slivercycling ")
        || lo.starts_with("cumulative upkeep")
        || lo.starts_with("warp ")
        || lo.starts_with("incubate ")
        || lo.starts_with("level up ")
        || lo.starts_with("replicate ")
        || lo.starts_with("commander ninjutsu")
        || lo.starts_with("foretell ")
        || lo.starts_with("ninjutsu ")
        || lo.starts_with("mutate ")
        || lo.starts_with("reconfigure ")
        || lo.starts_with("modular ")
        || lo.starts_with("activate only ")
        || lo.starts_with("choose one")
        || lo.starts_with("choose two")
        || lo.starts_with("choose three")
        || lo.starts_with("choose a ")
        || lo.starts_with("each player chooses")
        || lo.starts_with("will of the council")
        || lo.starts_with("you control enchanted ")
        || lo.starts_with("you may cast ")
        || lo.starts_with("you may play ")
        || lo.starts_with("you may pay {")
        || lo.starts_with("you may exile a ")
        || lo.starts_with("you may activate ")
        || lo.starts_with("you may choose not to untap")
        || lo.starts_with("you may spend ")
        || lo.starts_with("spend only mana produced by")
        || lo.starts_with("a deck can have any number of cards named")
        || lo.starts_with("no more than ")
        || lo.starts_with("during each of your turns, you may ")
        || lo.starts_with("any player may ")
        || lo.starts_with("each player may ")
        || lo.starts_with("each player votes")
        || lo.starts_with("each player shuffles")
        || lo.starts_with("shuffle all permanents")
        || lo.starts_with("nonbasic lands are ")
        || lo.starts_with("each land is a ")
        || lo.starts_with("lands are ")
        || lo.starts_with("lands you control are ")
        || lo.starts_with("all permanents are ")
        || lo.starts_with("it's still a land")
        || lo.starts_with("return to their owners' hands all")
        || lo.starts_with("return to your hand all")
        || lo.starts_with("return to the battlefield target")
        || lo.starts_with("attach target equipment")
        || lo.starts_with("double target player's life total")
        || lo.starts_with("each player's life total becomes")
        || lo.starts_with("cast ") && lo.contains("only during")
        || lo.starts_with("as an additional cost to cast this spell, waterbend")
        || lo.starts_with("for each attacking creature, its owner puts")
        || lo.contains("offering")
        || lo.contains("seek ")
        || lo.contains("bolster ")
        || lo.contains("assimilate ")
        || lo.contains("double the value of x")
        || lo.contains("in addition to their other")
        || lo.contains("are every creature type")
        || lo.contains("must be blocked if able")
        || lo.contains("can block an additional creature")
        || lo.contains("can't search libraries")
        || lo.contains("can't be the targets of spells")
        || lo.contains("can't play land")
        || lo.contains("can't play creature")
        || lo.contains("can't cast additional")
        || lo.contains("can't cast creature")
        || lo.contains("can't cast instant")
        || lo.contains("with mana value 4 or greater can't be cast")
        || lo.contains("don't lose the game")
        || lo.contains("can't win the game")
        || lo.contains("can't lose the game")
        || lo.contains("move ") && lo.contains("counters from")
        || lo.contains("move ") && lo.contains("counter from")
        || lo.contains("remove ") && lo.contains("counters from")
        || lo.contains("remove ") && lo.contains("counter from")
        || lo.contains("becomes white")
        || lo.contains("becomes blue")
        || lo.contains("becomes black")
        || lo.contains("becomes red")
        || lo.contains("becomes green")
        || lo.contains("becomes a ") && lo.contains("base power and toughness")
        || lo.contains("becomes a ") && lo.contains("still a land")
        || lo.contains("turn target face-down creature")
        || lo.contains("become blocked")
        || lo.contains("becomes blocked")
        || lo.contains("change the target of target")
        || lo.contains("would be destroyed, regenerate")
        || lo.contains("would deal damage") && lo.contains("prevent")
        || lo.contains("flip a coin")
        || lo.contains("roll a d20")
        || lo.contains("have convoke")
        || lo.contains("have rebound")
        || lo.contains("have improvise")
        || lo.contains("have read ahead")
        || lo.contains("have ripple")
        || lo.contains("has miracle")
        || lo.contains("have miracle")
        || lo.contains("has escape")
        || lo.contains("has slivercycling")
        || lo.contains("has replicate")
        || lo.contains("has all activated abilities of")
        || lo.contains("to activate") && lo.contains("cost")
        || lo.contains("on the bottom of its owner's library")
        || lo.contains("on top of its owner's library")
        || lo.contains("into its owner's library just beneath")
        || lo.contains("assigns combat damage equal to its toughness")
        || lo.contains("enter the battlefield tapped")
        || lo.contains("fights target ")
        || lo.contains("fight target ")
        || lo.contains("fight each other")
        || lo.contains("gains persist")
        || lo.contains("lose flying")
        || lo.contains("loses flying")
        || lo.contains("additional combat phase")
        || lo.contains("becomes a copy of target")
        || lo.contains("on the top or bottom of their library")
        || lo.contains("on the top or bottom of its owner's library")
        || lo.contains("destroy the rest")
        || lo.starts_with("manifest the top card")
        || lo.starts_with("put a creature card from your hand onto the battlefield")
        || lo.starts_with("put target card from a graveyard on top of")
        || lo.starts_with("return target exiled card")
        || lo.starts_with("counter it unless")
        || lo.starts_with("cast up to one target")
        || lo.contains("additional land")
        || lo.contains("additional lands")
        || lo.contains("no maximum hand size")
        || (lo.contains("cost {") && lo.contains("less to cast"))
        || (lo.contains("costs {") && lo.contains("less to cast"))
        || (lo.contains("cost {") && lo.contains("more to cast"))
        || (lo.contains("costs {") && lo.contains("more to cast"))
        || (lo.contains("cost {") && lo.contains("less to activate"))
        || (lo.contains("costs {") && lo.contains("less to activate"))
        || (lo.contains("cost {") && lo.contains("more to activate"))
        || (lo.contains("costs {") && lo.contains("more to activate"))
        || lo.contains("would cost less than")
        || lo.contains("produces twice as much")
        || lo.contains("is a creature with power and toughness")
        || lo.contains("is an artifact creature with power and toughness")
        || lo.contains("loses twice")
        || lo.contains("attacks each combat if able")
        || lo.contains("attack each combat if able")
        || lo.contains("don't cause abilities to trigger")
        || lo.contains("causes a triggered ability")
        || lo.contains("can't be activated")
        || lo.contains("can't activate abilities")
        || lo.contains("can't cast spells")
        || lo.contains("can't cast more than")
        || lo.contains("can't draw more than")
        || lo.contains("can't untap more than")
        || lo.contains("can't enter the battlefield from")
        || lo.contains("can't lose the game")
        || lo.contains("can't win the game")
        || lo.contains("can't attack")
        || lo.contains("can't block")
        || lo.contains("can't be blocked")
        || lo.contains("can't gain life")
        || lo.contains("can't be countered")
        || lo.contains("can't change")
        || lo.contains("counter it unless")
        || lo.contains("loses all abilities")
        || lo.contains("lose all abilities")
        || lo.contains("doesn't untap during")
        || lo.contains("don't untap during")
        || lo.contains("base power and toughness") && lo.contains("become")
        || lo.contains("have base power and toughness")
        || lo.contains("has base power and toughness")
        || lo.contains("power is equal to")
        || lo.contains("power and toughness are each equal to")
        || lo.contains("in addition to its other")
        || lo.contains("gains flashback")
        || lo.contains("has madness")
        || lo.contains("has foretell")
        || lo.contains("without paying their mana cost")
        || lo.contains("without paying its mana cost")
        || lo.contains("all creatures able to block")
        || lo.contains("able to block") && lo.contains("do so")
        || lo.contains("choose new targets for target")
        || lo.contains("copy target ")
        || lo.contains("exchange control of")
        || lo.contains("goad ")
        || lo.contains("detain ")
        || lo.contains("proliferate")
        || lo.contains("phase out")
        || lo.contains("phases out")
        || lo.contains("gains control of")
        || lo.contains("gain control of")
        || lo.contains("reveals their hand")
        || lo.contains("reveal their hand")
        || lo.contains("look at target opponent's hand")
        || lo.contains("shuffles it into their library")
        || lo.contains("shuffle it into its owner's library")
        || lo.contains("on the bottom of their owners' libraries")
        || lo.contains("assign its combat damage as though it weren't blocked")
        || lo.contains("put target face-up exiled card")
        || lo.contains("has no maximum hand size")
        || lo.contains("spells can't be cast")
        || lo.contains("exert ")
        || lo.contains("transform ")
        || lo.contains("transforms ")
        || lo.contains("turns face down")
        || lo.contains("turn all other nontoken creatures face down")
        || lo.contains("until end of turn, you may")
        || lo.contains("until end of turn, whenever a player taps")
        || lo.contains("play with the top card of your library revealed")
        || lo.contains("look at the top card of your library any time")
        || lo.contains("prevent that damage")
        || lo.contains("prevent the next ")
        || lo.contains("the next ") && lo.contains("damage")
        || lo.contains("double all damage")
        || lo.contains("double its power")
        || lo.contains("repeat x times")
        || lo.contains("copy that spell")
        || lo.contains("copy it")
        || lo.contains("you may pay {")
        || lo.contains("you may pay ") && lo.contains(" life")
        || lo.contains("they may pay ") && lo.contains(" life")
        || lo.contains("you win the game")
        || lo.contains("you lose the game")
        || lo.contains("loses the game")
        || lo.contains("the game is a draw")
        || lo.contains("additional upkeep step")
        || lo.contains("half their starting life")
        || lo.contains("becomes a copy of")
        || lo.contains("become a copy of")
        || lo.contains("gains undying")
        || lo.contains("gains forestwalk")
        || lo.contains("gains intimidate")
        || lo.contains("has fear")
        || lo.contains("have fear")
        || lo.contains("has myriad")
        || lo.contains("has ninjutsu")
        || lo.contains("has \"bands with")
        || lo.contains("have \"bands with")
        || lo.contains("has \"pay ")
        || lo.contains("have \"pay ")
        || lo.contains("gain evoke")
        || lo.contains("as though it had flash")
        || lo.contains("can't be the target")
        || lo.contains("can't be enchanted")
        || lo.contains("can't be sacrificed")
        || lo.contains("must be blocked by")
        || lo.contains("attacks this turn if able")
        || lo.contains("attacks that player")
        || lo.contains("attack a player other than you")
        || lo.contains("can untap only permanents")
        || lo.contains("may cast a creature spell from among")
        || lo.contains("may cast a spell from among")
        || lo.contains("may cast it for as long")
        || lo.contains("may cast it this turn")
        || lo.contains("may cast ") && lo.contains("without")
        || lo.contains("may pay {") && lo.contains("rather than")
        || lo.contains("to cast this spell")
        || lo.contains("can't cast the chosen card")
        || lo.contains("can't cast noncreature spells")
        || lo.contains("no maximum deck size")
        || lo.contains("devotion to each color")
        || lo.contains("begin the game with it")
        || lo.contains("enters under the control")
        || lo.contains("enters prepared")
        || lo.contains("becomes prepared")
        || lo.contains("becomes saddled")
        || lo.contains("becomes an artifact creature")
        || lo.contains("becomes a 4/4")
        || lo.contains("is a 5/5")
        || lo.contains("are 1/1 ")
        || lo.contains("your choice of a 3/3")
        || lo.contains("the ring tempts you")
        || lo.contains("each player votes")
        || lo.contains("votes for")
        || lo.contains("support ")
        || lo.contains("devour ")
        || lo.contains("bestow ")
        || lo.contains("graft ")
        || lo.contains("surge ")
        || lo.contains("ward-")
        || lo.contains("disturb ")
        || lo.contains("splice onto")
        || lo.contains("airbend ")
        || lo.contains("earthbend ")
        || lo.contains("amass ")
        || lo.contains("collect evidence ")
        || lo.contains("manifest dread")
        || lo.contains("you manifest ")
        || lo.contains("discover ")
        || lo.contains("explores")
        || lo.contains("connives")
        || lo.contains("meld them into")
        || lo.contains("turn a face-down creature")
        || lo.contains("change the target to")
        || lo.contains("reselect its target")
        || lo.contains("attach ")
            && (lo.contains("to it")
                || lo.contains("to that player")
                || lo.contains("to target creature"))
        || lo.contains("fights ")
        || lo.contains("fight up to")
        || lo.contains("choose target creature")
        || lo.contains("choose land or nonland")
        || lo.contains("choose up to five {p}")
        || lo.contains("{p}{p}")
        || lo.contains("on top of that player's library")
        || lo.contains("on top of their library")
        || lo.contains("in your graveyard, then you put it")
        || lo.contains("setting the card type to creature")
        || lo.contains("from a booster pack")
        || lo.contains("is an island for as long")
        || lo.contains("exile ~, then return")
        || lo.contains("exile it") && lo.contains("return")
        || lo.contains("put it into its owner's graveyard")
        || lo.contains("triggers only once each turn")
        || lo.contains("of that turn's end step")
        || lo.contains("each opponent attacking that player")
        || lo.contains("excess damage this way")
        || lo.contains("counters are removed from")
        || lo.contains("onto the battlefield this way")
        || lo.contains("look at target player's hand")
        || lo.contains("return to the battlefield target")
        || lo.contains("becomes a") && lo.contains("creature with power and toughness")
        || (lo.contains("switch ") && lo.contains("power and toughness"))
        || lo.contains("can be your commander")
        || lo.contains("can block only ")
        || lo.contains("cast this spell only ")
        || lo.contains("cast ~ only ")
        || lo.contains("blocks it this combat if able")
        || lo.contains("no longer suspected")
        || lo.contains("becomes suspected")
        || lo.starts_with("suspect ")
        || lo.contains(" suspect ")
        || lo.starts_with("as long as your devotion ")
        || lo.starts_with("once during each of your turns, you may ")
        || lo.starts_with("miracle ")
        || lo.starts_with("casualty ")
        || lo.starts_with("emerge ")
        || lo.starts_with("hideaway ")
        || lo.starts_with("squad ")
        || lo.starts_with("transmute ")
        || lo.starts_with("firebending ")
        || lo.starts_with("teamwork ")
        || lo.starts_with("mobilize ")
        || lo.starts_with("mayhem ")
        || lo.starts_with("more than meets the eye ")
        || lo.starts_with("cleave ")
        || lo.starts_with("boast ")
        || lo.starts_with("frenzy ")
        || lo.starts_with("poisonous ")
        || lo.starts_with("absorb ")
        || lo.starts_with("transfigure ")
        || lo.starts_with("champion ")
        || lo.starts_with("reinforce ")
        || lo.starts_with("recover ")
        || lo.starts_with("impending ")
        || lo.starts_with("freerunning ")
        || lo.starts_with("gift a ")
        || lo.contains("venture into the dungeon")
        || lo.contains("learn.")
        || (lo.starts_with("as long as ")
            && (lo.contains("isn't a ")
                || lo.contains("is a ")
                || lo.contains("has ")
                || lo.contains("have ")
                || lo.contains("gets ")
                || lo.contains("get ")
                || lo.contains("enter ")
                || lo.contains("enters ")
                || lo.contains("tapped")
                || lo.contains("can't ")
                || lo.contains("control")))
}

fn extract_board_wipe(lower: &str) -> Option<AtomicEffect> {
    if let Some(pos) = lower.find("destroy all ") {
        let rest = &lower[pos + "destroy all ".len()..];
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
    if let Some(pos) = lower.find("exile all ")
        && !lower[pos..].starts_with("exile all cards from ")
    {
        let rest = &lower[pos + "exile all ".len()..];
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
    if let Some(pos) = lower.find("return all ")
        && (lower[pos..].contains("to their owners' hands")
            || lower[pos..].contains("to their owner's hand")
            || lower[pos..].contains("to its owner's hand"))
    {
        let rest = &lower[pos + "return all ".len()..];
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
    if let Some(pos) = lower
        .find("deals damage equal to ")
        .or_else(|| lower.find("deal damage equal to "))
    {
        let tail = lower[pos..].trim().to_owned();
        return Some(EffectAmount::EachMatching(tail));
    }
    if lower.contains("deals damage to ") && lower.contains(" equal to ") {
        let pos = lower.find(" equal to ").unwrap_or(0);
        return Some(EffectAmount::EachMatching(
            lower[pos + 1..].trim().to_owned(),
        ));
    }
    extract_verb_amount(lower, "deals ")
        .or_else(|| extract_verb_amount(lower, "deal "))
        .filter(|_| lower.contains(" damage"))
}

fn extract_life_change(lower: &str, verb: &str) -> Option<EffectAmount> {
    let singular = format!("{verb} ");
    let plural = format!("{verb}s ");
    if let Some(amt) =
        extract_verb_amount(lower, &plural).or_else(|| extract_verb_amount(lower, &singular))
        && lower.contains(" life")
    {
        return Some(amt);
    }
    if lower.contains(&format!("{plural}that much life"))
        || lower.contains(&format!("{singular}that much life"))
        || lower.contains(&format!("{plural}life equal to"))
        || lower.contains(&format!("{singular}life equal to"))
    {
        return Some(EffectAmount::EachMatching("dynamic life change".to_owned()));
    }
    None
}

fn extract_investigate_count(lower: &str) -> EffectAmount {
    let Some(pos) = lower.find("investigate") else {
        return EffectAmount::Fixed(1);
    };
    let tail = lower[pos + "investigate".len()..].trim();
    if tail.starts_with("twice") {
        EffectAmount::Fixed(2)
    } else if tail.starts_with("three times") {
        EffectAmount::Fixed(3)
    } else if tail.starts_with("four times") {
        EffectAmount::Fixed(4)
    } else if tail.starts_with("five times") {
        EffectAmount::Fixed(5)
    } else if tail.starts_with("x times") {
        EffectAmount::VariableX
    } else if let Some(rest) = tail.strip_suffix(" times")
        && let Some(amt) = parse_leading_amount(rest)
    {
        amt
    } else {
        EffectAmount::Fixed(1)
    }
}

fn extract_token_effects(sentence: &str, lower: &str) -> Vec<AtomicEffect> {
    let Some((pos, skip)) = lower
        .find("creates ")
        .map(|p| (p, 8))
        .or_else(|| lower.find("create ").map(|p| (p, 7)))
    else {
        return Vec::new();
    };
    let tail = sentence[pos + skip..].trim();
    let segments = split_compound_token_segments(tail);
    let mut effects = Vec::with_capacity(segments.len());
    for seg in segments {
        let seg_lo = seg.to_ascii_lowercase();
        let count = if seg_lo.starts_with("that many ") {
            EffectAmount::VariableX
        } else {
            parse_leading_amount(seg).unwrap_or(EffectAmount::Fixed(1))
        };
        let (power, toughness) = extract_token_pt(seg);
        effects.push(AtomicEffect::CreateTokens {
            count,
            power,
            toughness,
            name_or_types: seg.to_owned(),
        });
    }
    effects
}

fn split_compound_token_segments(tail: &str) -> Vec<&str> {
    if !tail.to_ascii_lowercase().contains("token") {
        return vec![tail];
    }
    let mut out = Vec::new();
    let mut rest = tail;
    while let Some((idx, sep_len)) = find_earliest_compound_split(rest, |before, after| {
        before.to_ascii_lowercase().contains("token") && starts_new_token_clause(after)
    }) {
        let head = rest[..idx].trim().trim_end_matches(',');
        if !head.is_empty() {
            out.push(head);
        }
        rest = rest[idx + sep_len..].trim();
    }
    let last = rest.trim().trim_end_matches('.');
    if !last.is_empty() {
        out.push(last);
    }
    if out.is_empty() { vec![tail] } else { out }
}

fn starts_new_token_clause(after: &str) -> bool {
    let lo = after.to_ascii_lowercase();
    if !lo.contains("token") {
        return false;
    }
    lo.starts_with("that many ") || parse_leading_amount(after).is_some()
}

fn extract_token_pt(tail: &str) -> (Option<i32>, Option<i32>) {
    for token in tail.split_whitespace() {
        let cleaned =
            token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/' && c != '-');
        if let Some((p_str, t_str)) = cleaned.split_once('/')
            && let (Ok(p), Ok(t)) = (p_str.parse::<i32>(), t_str.parse::<i32>())
        {
            return (Some(p), Some(t));
        }
    }
    (None, None)
}

/// Classifies a token description against CR 111.10 predefined artifact token kinds.
#[must_use]
pub fn classify_predefined_token(description: &str) -> Option<PredefinedTokenKind> {
    let lower = description.to_ascii_lowercase();
    for (word, kind) in [
        ("treasure", PredefinedTokenKind::Treasure),
        ("food", PredefinedTokenKind::Food),
        ("clue", PredefinedTokenKind::Clue),
        ("blood", PredefinedTokenKind::Blood),
        ("powerstone", PredefinedTokenKind::Powerstone),
        ("map", PredefinedTokenKind::Map),
        ("gold", PredefinedTokenKind::Gold),
    ] {
        if contains_word(&lower, word) {
            return Some(kind);
        }
    }
    None
}

/// Parses detailed [`TokenSpec`] records from Oracle text (including compound token creation
/// and `Investigate` actions).
#[must_use]
pub fn parse_token_specs(text: &str) -> Vec<TokenSpec> {
    let mut specs = Vec::new();
    for raw_sentence in text.split('.') {
        let sentence = raw_sentence.trim();
        if sentence.is_empty() {
            continue;
        }
        let lower = sentence.to_ascii_lowercase();
        if contains_word(&lower, "investigate") {
            let count = extract_investigate_count(&lower);
            specs.push(TokenSpec {
                count,
                power: None,
                toughness: None,
                predefined: Some(PredefinedTokenKind::Clue),
                colors: Vec::new(),
                tapped: false,
                is_copy: false,
                keywords: Vec::new(),
                raw_description: "Clue artifact token".to_owned(),
            });
        }
        if let Some((pos, skip)) = lower
            .find("creates ")
            .map(|p| (p, 8))
            .or_else(|| lower.find("create ").map(|p| (p, 7)))
        {
            let tail = sentence[pos + skip..].trim();
            for seg in split_compound_token_segments(tail) {
                let seg_lo = seg.to_ascii_lowercase();
                let count = if seg_lo.contains("for each ") {
                    EffectAmount::EachMatching(seg.to_owned())
                } else if seg_lo.starts_with("that many ") {
                    EffectAmount::VariableX
                } else {
                    parse_leading_amount(seg).unwrap_or(EffectAmount::Fixed(1))
                };
                let (power, toughness) = extract_token_pt(seg);
                let predefined = classify_predefined_token(seg);
                let colors = ["white", "blue", "black", "red", "green", "colorless"]
                    .into_iter()
                    .filter(|c| contains_word(&seg_lo, c))
                    .map(str::to_owned)
                    .collect();
                let tapped = contains_word(&seg_lo, "tapped");
                let is_copy = seg_lo.contains("copy of");
                let keywords = if let Some(with_pos) = seg_lo.find(" with ") {
                    scan_granted_keyword_names(&seg[with_pos..])
                } else {
                    Vec::new()
                };
                specs.push(TokenSpec {
                    count,
                    power,
                    toughness,
                    predefined,
                    colors,
                    tapped,
                    is_copy,
                    keywords,
                    raw_description: seg.to_owned(),
                });
            }
        }
    }
    specs
}

fn scan_granted_keyword_names(clause: &str) -> Vec<String> {
    let lower = clause.to_ascii_lowercase();
    let mut out = Vec::new();
    for word in [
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
        "flash",
        "defender",
        "decayed",
        "ward",
        "prowess",
        "persist",
        "undying",
        "infect",
        "wither",
        "shadow",
        "horsemanship",
        "phasing",
    ] {
        if contains_word(&lower, word) {
            out.push(word.to_owned());
        }
    }
    out
}

/// Parses structured [`ManaProductionSpec`] details from a mana-ability or ritual effect clause.
#[must_use]
pub fn parse_mana_production(effect_text: &str) -> Option<ManaProductionSpec> {
    let restriction = effect_text.split('.').find_map(|s| {
        let t = s.trim();
        let tl = t.to_ascii_lowercase();
        if tl.starts_with("spend this mana only") || tl.starts_with("spend only mana") {
            Some(t.to_owned())
        } else {
            None
        }
    });

    for sentence in effect_text.split('.') {
        let trimmed = sentence.trim();
        let sl = trimmed.to_ascii_lowercase();

        if sl.contains("add one mana of each color")
            || sl.contains("adds one mana of each color")
            || sl.contains("add mana of each color")
        {
            return Some(ManaProductionSpec {
                kind: ManaKind::EachColor,
                amount: EffectAmount::Fixed(5),
                restriction,
            });
        }

        if sl.contains("one mana of the chosen color")
            || sl.contains("mana of the chosen color")
            || sl.contains("one mana of that color")
        {
            let count = extract_verb_amount(&sl, "adds ")
                .or_else(|| extract_verb_amount(&sl, "add "))
                .unwrap_or(EffectAmount::Fixed(1));
            return Some(ManaProductionSpec {
                kind: ManaKind::ChosenColor,
                amount: count,
                restriction,
            });
        }

        if sl.contains("mana of any")
            || sl.contains("mana in any combination")
            || sl.contains("mana of different colors")
        {
            let count = extract_verb_amount(&sl, "adds ")
                .or_else(|| extract_verb_amount(&sl, "add "))
                .or_else(|| extract_verb_amount(&sl, "add up to "))
                .unwrap_or(EffectAmount::Fixed(1));
            let same_color = sl.contains("any one color") || sl.contains("same color");
            return Some(ManaProductionSpec {
                kind: ManaKind::AnyColor {
                    count: count.clone(),
                    same_color,
                },
                amount: count,
                restriction,
            });
        }

        let symbol_start = sl
            .find("add {")
            .map(|p| (p + 4, None))
            .or_else(|| sl.find("adds {").map(|p| (p + 5, None)))
            .or_else(|| {
                let p = sl.find("add an amount of {")?;
                Some((p + "add an amount of ".len(), None))
            })
            .or_else(|| {
                let p = sl.find("add ")?;
                let word_end = sl[p + 4..].find(" {")?;
                let prefix = sl[p + 4..p + 4 + word_end].trim();
                if prefix.starts_with("an amount of") || prefix.starts_with("amount of") {
                    return Some((p + 4 + word_end + 1, None));
                }
                let amt = parse_leading_amount(prefix)?;
                Some((p + 4 + word_end + 1, Some(amt)))
            });

        if let Some((start, explicit_count)) = symbol_start {
            let expr = extract_mana_symbol_expr(&trimmed[start..]);
            let tokens = extract_brace_symbols(&expr);
            if tokens.is_empty() {
                continue;
            }
            if sl.contains("for each ") || sl.contains("amount of ") || sl.contains("equal to ") {
                return Some(ManaProductionSpec {
                    kind: ManaKind::Dynamic(trimmed.to_owned()),
                    amount: EffectAmount::EachMatching(trimmed.to_owned()),
                    restriction,
                });
            }
            if expr.contains(" or ") {
                let grouped_options: Vec<String> = expr
                    .split(',')
                    .flat_map(|chunk| chunk.split(" or "))
                    .map(|part| part.trim().trim_start_matches("or ").trim())
                    .filter_map(|part| {
                        let syms = extract_brace_symbols(part);
                        if syms.is_empty() {
                            None
                        } else {
                            Some(syms.join(""))
                        }
                    })
                    .collect();
                let first_opt_len = grouped_options
                    .first()
                    .map_or(1, |opt| extract_brace_symbols(opt).len());
                let uniform_len = grouped_options
                    .iter()
                    .all(|opt| extract_brace_symbols(opt).len() == first_opt_len);
                let amount = explicit_count.unwrap_or_else(|| {
                    if uniform_len && first_opt_len > 0 {
                        EffectAmount::Fixed(u32::try_from(first_opt_len).unwrap_or(1))
                    } else {
                        EffectAmount::Fixed(1)
                    }
                });
                return Some(ManaProductionSpec {
                    kind: ManaKind::Choice(grouped_options),
                    amount,
                    restriction,
                });
            }
            if let Some(count) = explicit_count {
                let all_colorless = tokens.iter().all(|t| t == "{C}");
                let kind = if all_colorless {
                    ManaKind::Colorless {
                        count: count.clone(),
                    }
                } else {
                    ManaKind::Multi(tokens)
                };
                return Some(ManaProductionSpec {
                    kind,
                    amount: count,
                    restriction,
                });
            }
            let total = u32::try_from(tokens.len()).unwrap_or(u32::MAX);
            let amount = EffectAmount::Fixed(total);
            let all_colorless = tokens.iter().all(|t| t == "{C}");
            let kind = if all_colorless {
                ManaKind::Colorless {
                    count: amount.clone(),
                }
            } else if tokens.len() == 1 {
                ManaKind::Single(tokens[0].clone())
            } else {
                ManaKind::Multi(tokens)
            };
            return Some(ManaProductionSpec {
                kind,
                amount,
                restriction,
            });
        }
    }
    None
}

fn extract_brace_symbols(expr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = expr;
    while let Some(open) = rest.find('{') {
        let after_open = &rest[open..];
        let Some(close) = after_open.find('}') else {
            break;
        };
        out.push(after_open[..=close].to_owned());
        rest = &after_open[close + 1..];
    }
    out
}

/// Parses structured [`CostReductionSpec`] entries from Oracle text.
#[must_use]
pub fn parse_cost_reductions(oracle_text: &str) -> Vec<CostReductionSpec> {
    let mut specs = Vec::new();
    let min_note = oracle_text.split('.').find_map(|s| {
        let sl = s.to_ascii_lowercase();
        if sl.contains("reduce") && sl.contains("less than ") {
            sl.find("less than ").map(|pos| s[pos..].trim().to_owned())
        } else {
            None
        }
    });

    for raw_line in oracle_text.lines() {
        for raw_sentence in raw_line.split('.') {
            let sentence = raw_sentence.trim();
            if sentence.is_empty() {
                continue;
            }
            let lower = sentence.to_ascii_lowercase();
            let cost_pos = lower
                .find(" costs ")
                .map(|p| (p, 7))
                .or_else(|| lower.find(" cost ").map(|p| (p, 6)));
            let Some((pos, skip)) = cost_pos else {
                continue;
            };
            let after_cost = sentence[pos + skip..].trim();
            let after_lo = after_cost.to_ascii_lowercase();
            let is_activation = after_lo.contains("less to activate");
            let is_cast = after_lo.contains("less to cast");
            if !is_activation && !is_cast {
                continue;
            }
            let marker = if is_activation {
                "less to activate"
            } else {
                "less to cast"
            };
            let Some(less_pos) = after_lo.find(marker) else {
                continue;
            };
            let amount = after_cost[..less_pos].trim().to_owned();
            if amount.is_empty() {
                continue;
            }
            let tail = after_cost[less_pos + marker.len()..].trim();
            let tail_lo = tail.to_ascii_lowercase();
            let per_each_clause = tail_lo
                .find("for each ")
                .map(|p| tail[p..].trim().to_owned());
            let condition = tail_lo.find("if ").map(|p| tail[p..].trim().to_owned());
            specs.push(CostReductionSpec {
                subject: sentence[..pos].trim().to_owned(),
                amount,
                is_activation,
                per_each_clause,
                condition,
                minimum_mana_note: min_note.clone(),
            });
        }
    }
    specs
}

/// Parses structured static or temporary [`LordBuffSpec`] entries from Oracle text.
#[must_use]
pub fn parse_lord_buffs(oracle_text: &str) -> Vec<LordBuffSpec> {
    let mut specs = Vec::new();
    for raw_line in oracle_text.lines() {
        for raw_sentence in raw_line.split('.') {
            let sentence = raw_sentence.trim();
            if sentence.is_empty() {
                continue;
            }
            let lower = sentence.to_ascii_lowercase();
            if let Some(AtomicEffect::PumpCreature {
                power,
                toughness,
                target,
                until_end_of_turn,
                keywords,
            }) = extract_pump_effect(sentence, &lower)
            {
                let target_lo = target.to_ascii_lowercase();
                // Exclude single-target temporary pump spells (e.g. "Target creature gets +3/+3 until end of turn").
                let is_lord_or_static_scope = !contains_word(&target_lo, "target")
                    && (!until_end_of_turn
                        || contains_word(&target_lo, "other")
                        || target_lo.contains("you control")
                        || target_lo.contains("opponents control")
                        || contains_word(&target_lo, "each")
                        || contains_word(&target_lo, "all")
                        || contains_word(&target_lo, "enchanted")
                        || contains_word(&target_lo, "equipped"));
                if !is_lord_or_static_scope {
                    continue;
                }
                let excludes_self = contains_word(&target_lo, "other");
                specs.push(LordBuffSpec {
                    scope: target,
                    excludes_self,
                    power_delta: power,
                    toughness_delta: toughness,
                    granted_keywords: keywords,
                    until_end_of_turn,
                });
            }
        }
    }
    specs
}

/// Parses structured static or temporary [`KeywordGrantSpec`] entries from Oracle text.
#[must_use]
pub fn parse_keyword_grants(oracle_text: &str) -> Vec<KeywordGrantSpec> {
    let mut specs = Vec::new();
    for raw_line in oracle_text.lines() {
        for raw_sentence in raw_line.split('.') {
            let trimmed = raw_sentence.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Strip leading conditional clause ("As long as ..., <scope> has <kw>").
            let sentence = {
                let lo = trimmed.to_ascii_lowercase();
                if (lo.starts_with("as long as ") || lo.starts_with("while "))
                    && let Some((_, tail)) = trimmed.split_once(',')
                {
                    tail.trim()
                } else {
                    trimmed
                }
            };
            let lower = sentence.to_ascii_lowercase();
            // Skip relative-clause "that has"/"which has"/"who has" occurrences.
            let pos = [" have ", " has ", " gain ", " gains "]
                .into_iter()
                .filter_map(|verb| {
                    let mut from = 0usize;
                    while let Some(rel) = lower[from..].find(verb) {
                        let idx = from + rel;
                        let before = lower[..idx].trim_end();
                        let is_relative = (verb == " have " || verb == " has ")
                            && (before.ends_with("that")
                                || before.ends_with("which")
                                || before.ends_with("who"));
                        if !is_relative {
                            return Some(idx);
                        }
                        from = idx + verb.len();
                    }
                    None
                })
                .min();
            let Some(pos) = pos else {
                continue;
            };
            let keywords = scan_inline_granted_keywords(sentence);
            if keywords.is_empty() {
                continue;
            }
            let raw_scope = sentence[..pos].trim();
            let scope = if let Some(and_pos) = raw_scope.to_ascii_lowercase().find(" get ") {
                raw_scope[..and_pos].trim().to_owned()
            } else if let Some(and_pos) = raw_scope.to_ascii_lowercase().find(" gets ") {
                raw_scope[..and_pos].trim().to_owned()
            } else {
                raw_scope.to_owned()
            };
            let scope_lo = scope.to_ascii_lowercase();
            let excludes_self = contains_word(&scope_lo, "other");
            specs.push(KeywordGrantSpec {
                scope,
                excludes_self,
                keywords,
                until_end_of_turn: lower.contains("until end of turn"),
            });
        }
    }
    specs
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
        "thirteen" => Some(EffectAmount::Fixed(13)),
        "fourteen" => Some(EffectAmount::Fixed(14)),
        "fifteen" => Some(EffectAmount::Fixed(15)),
        "twenty" => Some(EffectAmount::Fixed(20)),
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
