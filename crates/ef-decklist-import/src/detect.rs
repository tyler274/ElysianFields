use serde_json::Value;

use crate::normalize::strip_bom;
use crate::parsers::csv_common::parse_csv_line;
use crate::types::{DecklistFormat, FormatDetection};

/// Automatically detects the most likely MTG Commander decklist format.
#[must_use]
pub fn detect_format(input: &str) -> FormatDetection {
    let trimmed = strip_bom(input).trim();
    if trimmed.is_empty() {
        return FormatDetection {
            format: DecklistFormat::MtgoText,
            confidence: 0,
            reasons: vec!["input is empty".to_string()],
        };
    }

    if let Some(det) = detect_xml(trimmed) {
        return det;
    }
    if let Some(det) = detect_json(trimmed) {
        return det;
    }
    if let Some(det) = detect_csv(trimmed) {
        return det;
    }
    detect_text(trimmed)
}

fn detect_xml(trimmed: &str) -> Option<FormatDetection> {
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with('<') {
        return None;
    }
    if lower.contains("<cockatrice_deck") || (lower.contains("<zone") && lower.contains("<card ")) {
        return Some(FormatDetection {
            format: DecklistFormat::CockatriceCod,
            confidence: 98,
            reasons: vec!["detected Cockatrice XML <cockatrice_deck>/<zone> markers".to_string()],
        });
    }
    if lower.contains("<deck") && (lower.contains("<cards") || lower.contains("catid=")) {
        return Some(FormatDetection {
            format: DecklistFormat::MtgoDek,
            confidence: 98,
            reasons: vec!["detected MTGO .dek XML <Deck>/<Cards> markers".to_string()],
        });
    }
    None
}

fn detect_json(trimmed: &str) -> Option<FormatDetection> {
    if !trimmed.starts_with('{') {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed)
        && let Some(obj) = value.as_object()
    {
        if let Some(boards) = obj.get("boards").and_then(Value::as_object)
            && (boards.contains_key("commanders")
                || boards.contains_key("mainboard")
                || boards.contains_key("companions")
                || boards.contains_key("sideboard")
                || boards.contains_key("maybeboard"))
        {
            return Some(FormatDetection {
                format: DecklistFormat::MoxfieldJson,
                confidence: 98,
                reasons: vec!["detected Moxfield JSON boards object".to_string()],
            });
        }

        if let Some(cards) = obj.get("cards").and_then(Value::as_array) {
            let looks_archidekt = cards.iter().any(|item| {
                item.get("card").and_then(|c| c.get("oracleCard")).is_some()
                    || item.get("categories").and_then(Value::as_array).is_some()
            });
            if looks_archidekt || obj.contains_key("deckFormat") {
                return Some(FormatDetection {
                    format: DecklistFormat::ArchidektJson,
                    confidence: 97,
                    reasons: vec![
                        "detected Archidekt JSON cards[].oracleCard/categories".to_string(),
                    ],
                });
            }
        }

        if let Some(entries) = obj.get("entries").and_then(Value::as_object)
            && (entries.contains_key("commanders")
                || entries.contains_key("mainboard")
                || entries.contains_key("sideboard")
                || entries.contains_key("outside"))
        {
            return Some(FormatDetection {
                format: DecklistFormat::ScryfallJson,
                confidence: 97,
                reasons: vec!["detected Scryfall JSON entries object".to_string()],
            });
        }
    }

    // Fallback string heuristics for partially valid JSON so the parser can return a clean error.
    if trimmed.contains("\"boards\"") {
        return Some(FormatDetection {
            format: DecklistFormat::MoxfieldJson,
            confidence: 70,
            reasons: vec!["JSON-like payload containing \"boards\"".to_string()],
        });
    }
    if trimmed.contains("\"oracleCard\"") {
        return Some(FormatDetection {
            format: DecklistFormat::ArchidektJson,
            confidence: 70,
            reasons: vec!["JSON-like payload containing \"oracleCard\"".to_string()],
        });
    }
    if trimmed.contains("\"entries\"") {
        return Some(FormatDetection {
            format: DecklistFormat::ScryfallJson,
            confidence: 70,
            reasons: vec!["JSON-like payload containing \"entries\"".to_string()],
        });
    }
    None
}

fn detect_csv(trimmed: &str) -> Option<FormatDetection> {
    let first_line = trimmed.lines().find(|l| !l.trim().is_empty())?;
    if !first_line.contains(',') {
        return None;
    }
    let cols: Vec<String> = parse_csv_line(first_line)
        .into_iter()
        .map(|c| c.trim().to_ascii_lowercase())
        .collect();
    if cols.len() < 2 {
        return None;
    }

    let has_qty = cols.iter().any(|c| {
        matches!(
            c.as_str(),
            "quantity" | "count" | "qty" | "amount" | "number"
        )
    });
    let has_name = cols
        .iter()
        .any(|c| matches!(c.as_str(), "name" | "card name" | "cardname" | "card"));
    if !(has_qty && has_name) {
        return None;
    }

    let has_categories = cols.iter().any(|c| c == "categories");
    let has_edition = cols.iter().any(|c| c == "edition");
    let has_collector = cols
        .iter()
        .any(|c| c == "collector number" || c == "collectornumber");
    let has_foil = cols.iter().any(|c| c == "foil");
    let has_manabox_or_deckbox = cols.iter().any(|c| {
        matches!(
            c.as_str(),
            "binder name"
                | "binder type"
                | "binder"
                | "set code"
                | "setcode"
                | "scryfall id"
                | "tradelist count"
                | "section"
                | "zone"
                | "board"
        )
    });

    if has_categories && has_edition && !has_manabox_or_deckbox {
        let mut conf = 94u8;
        if has_collector && has_foil {
            conf = 97;
        }
        return Some(FormatDetection {
            format: DecklistFormat::ArchidektCsv,
            confidence: conf,
            reasons: vec![
                "CSV header matches Archidekt Quantity/Name/Edition/Categories".to_string(),
            ],
        });
    }

    Some(FormatDetection {
        format: DecklistFormat::CsvGeneric,
        confidence: 90,
        reasons: vec!["CSV header contains quantity and card name columns".to_string()],
    })
}

fn detect_text(trimmed: &str) -> FormatDetection {
    let mut mox_score = 0i32;
    let mut arch_score = 0i32;
    let mut mtga_score = 0i32;
    let mut edhrec_score = 0i32;
    let mut tapped_score = 0i32;
    let mut mtgo_score = 0i32;

    let mut mox_reasons = Vec::new();
    let mut arch_reasons = Vec::new();
    let mut mtga_reasons = Vec::new();
    let mut edhrec_reasons = Vec::new();
    let mut tapped_reasons = Vec::new();
    let mut mtgo_reasons = Vec::new();

    let mut saw_blank_between_cards = false;
    let mut saw_card_line = false;
    let mut saw_blank_after_card = false;
    let mut card_lines = 0u32;
    let mut plain_card_lines = 0u32;
    let mut one_x_lines = 0u32;

    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if saw_card_line {
                saw_blank_after_card = true;
            }
            continue;
        }

        // Uppercase colon headers -> Moxfield
        if matches!(
            line,
            "COMMANDER:" | "DECK:" | "SIDEBOARD:" | "MAYBEBOARD:" | "COMPANION:"
        ) {
            mox_score += 40;
            push_unique(&mut mox_reasons, "uppercase Moxfield section header");
            continue;
        }

        // Title-case standalone headers -> MTGA / EDHREC
        if matches!(line, "Commander" | "Commanders") {
            mtga_score += 18;
            edhrec_score += 18;
            push_unique(&mut mtga_reasons, "Commander section header");
            push_unique(&mut edhrec_reasons, "Commander section header");
            continue;
        }
        if matches!(line, "Deck" | "Companion" | "About") {
            mtga_score += 32;
            push_unique(&mut mtga_reasons, "MTGA section header");
            continue;
        }
        if line == "Sideboard" {
            mtga_score += 16;
            mtgo_score += 10;
            push_unique(&mut mtga_reasons, "Sideboard header");
            continue;
        }

        // Standalone Archidekt headers like `[Sideboard]` or `[Maybeboard]`
        if line.starts_with('[') && line.ends_with(']') && !line.contains(' ') {
            arch_score += 30;
            push_unique(&mut arch_reasons, "standalone Archidekt [Section] header");
            continue;
        }

        // EDHREC category headers: `Creatures (28)`, `High Synergy Cards (10)`, `Lands (36)`
        if is_edhrec_category_header(line) {
            edhrec_score += 35;
            push_unique(&mut edhrec_reasons, "EDHREC category header with count");
            continue;
        }

        // TappedOut / Apprentice comments
        if line.starts_with("//") {
            tapped_score += 22;
            push_unique(&mut tapped_reasons, "// comment line");
            continue;
        }

        // TappedOut / MWS sideboard prefix
        if line.starts_with("SB:") || line.starts_with("sb:") {
            tapped_score += 45;
            push_unique(&mut tapped_reasons, "SB: sideboard prefix");
            saw_card_line = true;
            card_lines += 1;
            continue;
        }

        if starts_with_quantity(line) {
            if saw_blank_after_card {
                saw_blank_between_cards = true;
            }
            saw_card_line = true;
            card_lines += 1;

            let uses_x = starts_with_quantity_x(line);
            if uses_x {
                one_x_lines += 1;
                arch_score += 3;
                edhrec_score += 3;
                tapped_score += 2;
            }

            if line.contains("*CMDR*") || line.contains("*cmdr*") {
                tapped_score += 50;
                push_unique(&mut tapped_reasons, "*CMDR* marker");
            }
            if has_archidekt_category_bracket(line) {
                arch_score += 40;
                push_unique(&mut arch_reasons, "Archidekt [Category] bracket");
            }
            if line.contains('^') && line.contains(",#") {
                arch_score += 45;
                push_unique(&mut arch_reasons, "Archidekt ^Label,#hex^ color tag");
            }
            if has_moxfield_etched_marker(line) {
                mox_score += 25;
                push_unique(&mut mox_reasons, "*E* etched marker");
            }
            if line.contains("*F*") || line.contains("*f*") {
                mox_score += 6;
                arch_score += 4;
                tapped_score += 10;
            }
            if line.contains(" #") && !line.contains(",#") {
                mox_score += 14;
                arch_score += 10;
                push_unique(&mut mox_reasons, "#tag annotation");
            }
            if has_square_set_code(line) {
                tapped_score += 30;
                push_unique(&mut tapped_reasons, "[SET] bracketed set code");
            }
            if has_paren_set_and_cn(line) {
                mtga_score += 14;
                mox_score += 14;
                arch_score += 6;
                push_unique(&mut mtga_reasons, "(SET) collector-number format");
            }
            if !uses_x
                && !line.contains('(')
                && !line.contains('[')
                && !line.contains('*')
                && !line.contains('#')
                && !line.contains('^')
            {
                plain_card_lines += 1;
            }
        }
    }

    if card_lines > 0 && plain_card_lines == card_lines {
        mtgo_score += 20;
        push_unique(&mut mtgo_reasons, "plain quantity + card name lines");
        if saw_blank_between_cards {
            mtgo_score += 20;
            push_unique(&mut mtgo_reasons, "blank line separating sections");
        }
    }
    if one_x_lines > 0 && edhrec_score > 0 {
        edhrec_score += 15;
        push_unique(&mut edhrec_reasons, "1x quantity prefix");
    }

    let candidates = [
        (DecklistFormat::MoxfieldText, mox_score, mox_reasons),
        (DecklistFormat::ArchidektText, arch_score, arch_reasons),
        (DecklistFormat::MtgaText, mtga_score, mtga_reasons),
        (DecklistFormat::EdhrecText, edhrec_score, edhrec_reasons),
        (DecklistFormat::TappedOutText, tapped_score, tapped_reasons),
        (DecklistFormat::MtgoText, mtgo_score, mtgo_reasons),
    ];

    let mut best = (
        DecklistFormat::MtgoText,
        -1i32,
        vec!["default plain-text fallback".to_string()],
    );
    for cand in candidates {
        if cand.1 > best.1 {
            best = cand;
        }
    }

    let confidence = if best.1 <= 0 {
        35
    } else {
        (50 + best.1.min(48)).clamp(35, 98) as u8
    };

    FormatDetection {
        format: best.0,
        confidence,
        reasons: if best.2.is_empty() {
            vec!["heuristic text match".to_string()]
        } else {
            best.2
        },
    }
}

fn push_unique(vec: &mut Vec<String>, reason: &str) {
    if !vec.iter().any(|r| r == reason) {
        vec.push(reason.to_string());
    }
}

fn starts_with_quantity(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return false;
    }
    matches!(bytes.get(i), Some(b' ' | b'\t'))
        || (matches!(bytes.get(i), Some(b'x' | b'X'))
            && matches!(bytes.get(i + 1), Some(b' ' | b'\t')))
}

fn starts_with_quantity_x(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i > 0
        && matches!(bytes.get(i), Some(b'x' | b'X'))
        && matches!(bytes.get(i + 1), Some(b' ' | b'\t'))
}

fn is_edhrec_category_header(line: &str) -> bool {
    let Some(open) = line.rfind('(') else {
        return false;
    };
    let Some(close_stripped) = line.strip_suffix(')') else {
        return false;
    };
    let count_str = close_stripped[open + 1..].trim();
    if count_str.is_empty() || !count_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let title = line[..open].trim();
    !title.is_empty()
        && !starts_with_quantity(title)
        && title
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '-' || c == '/')
}

fn has_archidekt_category_bracket(line: &str) -> bool {
    let Some(open) = line.find('[') else {
        return false;
    };
    let Some(rel_close) = line[open + 1..].find(']') else {
        return false;
    };
    let inner = &line[open + 1..open + 1 + rel_close];
    if inner.is_empty() {
        return false;
    }
    // Archidekt categories contain `{...}`, commas, lowercase letters, or zone names.
    // Set codes like `[C21]` or `[M10]` are 2-5 uppercase alphanumeric characters.
    let is_set_code = (2..=5).contains(&inner.len())
        && inner
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    !is_set_code
}

fn has_square_set_code(line: &str) -> bool {
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            break;
        };
        let inner = &after[..close];
        if (2..=5).contains(&inner.len())
            && inner
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return true;
        }
        rest = &after[close + 1..];
    }
    false
}

fn has_moxfield_etched_marker(line: &str) -> bool {
    line.split_whitespace()
        .any(|tok| tok.eq_ignore_ascii_case("*E*"))
}

fn has_paren_set_and_cn(line: &str) -> bool {
    let Some(open) = line.rfind('(') else {
        return false;
    };
    let after = &line[open + 1..];
    let Some(close) = after.find(')') else {
        return false;
    };
    let set = after[..close].trim();
    if !(2..=6).contains(&set.len()) || !set.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return false;
    }
    let trailing = after[close + 1..].trim();
    trailing
        .split_whitespace()
        .next()
        .is_some_and(|tok| tok.bytes().any(|b| b.is_ascii_digit()) && !tok.starts_with('*'))
}
