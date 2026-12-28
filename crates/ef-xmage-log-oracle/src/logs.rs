//! Parsers for Card-Forge, MTGO/MORT, and Cockatrice text game logs into normalized [`OracleTrace`].

use ef_mtg_rules::FormatRules;

use crate::error::XmageOracleError;
use crate::ir::{
    MAX_ORACLE_INPUT_BYTES, OracleTrace, TraceEvent, TracePhase, TraceSourceKind, TraceZone,
};

fn check_log_size(format: &'static str, input: &str) -> Result<(), XmageOracleError> {
    if input.len() > MAX_ORACLE_INPUT_BYTES {
        return Err(XmageOracleError::SyntaxError {
            format,
            line: 1,
            message: format!(
                "input length {} exceeds {MAX_ORACLE_INPUT_BYTES}-byte limit",
                input.len()
            ),
        });
    }
    Ok(())
}

/// Dispatches a text game log to the matching parser based on format key.
///
/// Supported format keys: `"forge"` / `"card_forge"`, `"mtgo"` / `"mort"`, `"cockatrice"`.
///
/// # Errors
/// Returns [`XmageOracleError`] on unsupported format key, empty input, or malformed log lines.
pub fn parse_game_log(
    format: &str,
    id: &str,
    name: &str,
    input: &str,
) -> Result<OracleTrace, XmageOracleError> {
    match format.trim().to_ascii_lowercase().as_str() {
        "forge" | "card_forge" | "card-forge" => parse_card_forge_log(id, name, input),
        "mtgo" | "mort" | "mtgo_mort" | "mtgo-mort" => parse_mtgo_mort_log(id, name, input),
        "cockatrice" => parse_cockatrice_log(id, name, input),
        other => Err(XmageOracleError::UnsupportedFormat {
            format: other.to_owned(),
        }),
    }
}

/// Parses a Card-Forge text game log into an [`OracleTrace`].
///
/// # Errors
/// Returns [`XmageOracleError`] if input is empty, contains invalid numbers, or yields zero events.
pub fn parse_card_forge_log(
    id: &str,
    name: &str,
    input: &str,
) -> Result<OracleTrace, XmageOracleError> {
    const FMT: &str = "card_forge";
    if input.trim().is_empty() {
        return Err(XmageOracleError::EmptyInput { source_kind: FMT });
    }
    check_log_size(FMT, input)?;

    let mut trace = OracleTrace::new(
        id,
        name,
        TraceSourceKind::CardForge,
        FormatRules::Standard,
        Vec::new(),
    );
    let mut current_turn = 1u32;
    let mut current_phase: Option<TracePhase> = None;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // Turn: 1 (PlayerA)
        if let Some(rest) = line.strip_prefix("Turn:") {
            let mut parts = rest.trim().splitn(2, '(');
            let turn_raw = parts.next().unwrap_or("").trim();
            let turn = parse_u32(FMT, line_no, turn_raw)?;
            current_turn = turn;
            let active = parts
                .next()
                .and_then(|s| s.strip_suffix(')'))
                .map(|s| s.trim().to_owned())
                .unwrap_or_else(|| "PlayerA".to_owned());
            ensure_player(&mut trace, &active);
            trace.events.push(TraceEvent::TurnMarker {
                turn,
                active_player: active,
            });
            continue;
        }

        // Phase: Precombat Main
        if let Some(rest) = line.strip_prefix("Phase:") {
            let phase = TracePhase::parse(rest).ok_or_else(|| XmageOracleError::UnknownPhase {
                format: FMT,
                line: line_no,
                phase: rest.trim().to_owned(),
            })?;
            current_phase = Some(phase);
            trace.events.push(TraceEvent::PhaseMarker {
                turn: current_turn,
                phase,
            });
            continue;
        }

        let trimmed = line.trim_end_matches('.');
        if let Some(rest) = trimmed.strip_suffix(" wins the game") {
            let player = rest.trim().to_owned();
            ensure_player(&mut trace, &player);
            trace.events.push(TraceEvent::PlayerWon { player });
        } else if let Some(player_raw) = trimmed.strip_suffix(" has lost the game") {
            let player = player_raw.trim().to_owned();
            ensure_player(&mut trace, &player);
            trace.events.push(TraceEvent::PlayerLost {
                player,
                reason: None,
            });
        } else if let Some((player, card)) = split_verb(trimmed, " casts ") {
            ensure_player(&mut trace, player);
            let (card_name, targets) = split_targeting(card);
            trace.events.push(TraceEvent::CastSpell {
                player: player.to_owned(),
                card_name,
                phase: current_phase,
                targets,
            });
        } else if let Some((player, ability)) = split_verb(trimmed, " activates ") {
            ensure_player(&mut trace, player);
            trace.events.push(TraceEvent::ActivateAbility {
                player: player.to_owned(),
                card_name: ability.to_owned(),
                phase: current_phase,
                description: None,
            });
        } else if let Some((player, rest)) = split_verb(trimmed, " puts ") {
            ensure_player(&mut trace, player);
            if let Some((counter_part, card_part)) = rest.split_once(" counter on ") {
                trace.events.push(TraceEvent::CounterChange {
                    player: player.to_owned(),
                    card_name: card_part.trim().to_owned(),
                    counter_kind: counter_part.trim().to_owned(),
                    delta: 1,
                });
            } else if let Some((card_name, zones_part)) = rest.split_once(" from ")
                && let Some((from_s, to_s)) = zones_part.split_once(" into ")
            {
                let from = TraceZone::parse(from_s);
                let to = TraceZone::parse(to_s).ok_or_else(|| XmageOracleError::UnknownZone {
                    format: FMT,
                    line: line_no,
                    zone: to_s.trim().to_owned(),
                })?;
                trace.events.push(TraceEvent::ZoneMove {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    from,
                    to,
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " loses ") {
            if let Some((amount_raw, tail)) = rest.split_once(" life") {
                ensure_player(&mut trace, player);
                let amount = parse_i32(FMT, line_no, amount_raw)?;
                let new_life = parse_paren_now_life(tail);
                trace.events.push(TraceEvent::LifeChange {
                    player: player.to_owned(),
                    delta: amount.saturating_neg(),
                    new_life,
                    source: None,
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " gains ") {
            if let Some((amount_raw, tail)) = rest.split_once(" life") {
                ensure_player(&mut trace, player);
                let amount = parse_i32(FMT, line_no, amount_raw)?;
                let new_life = parse_paren_now_life(tail);
                trace.events.push(TraceEvent::LifeChange {
                    player: player.to_owned(),
                    delta: amount,
                    new_life,
                    source: None,
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " draws ") {
            ensure_player(&mut trace, player);
            let count = parse_draw_count(FMT, line_no, rest)?;
            trace.events.push(TraceEvent::DrawCards {
                player: player.to_owned(),
                count,
            });
        } else if let Some((player, rest)) = split_verb(trimmed, " attacks with ") {
            ensure_player(&mut trace, player);
            let (card_name, defender) = if let Some((c, d)) = rest.split_once(" against ") {
                (c.trim().to_owned(), Some(d.trim().to_owned()))
            } else {
                (rest.trim().to_owned(), None)
            };
            trace.events.push(TraceEvent::DeclareAttacker {
                player: player.to_owned(),
                card_name,
                defender,
            });
        } else if let Some((player, rest)) = split_verb(trimmed, " blocks ") {
            ensure_player(&mut trace, player);
            if let Some((attacker, blocker)) = rest.split_once(" with ") {
                trace.events.push(TraceEvent::DeclareBlocker {
                    player: player.to_owned(),
                    card_name: blocker.trim().to_owned(),
                    attacker: attacker.trim().to_owned(),
                });
            }
        } else if let Some((player, card)) = split_verb(trimmed, " plays ") {
            ensure_player(&mut trace, player);
            trace.events.push(TraceEvent::ZoneMove {
                player: player.to_owned(),
                card_name: card.trim().to_owned(),
                from: Some(TraceZone::Hand),
                to: TraceZone::Battlefield,
            });
        }
    }

    finalize_log_trace(FMT, &mut trace)?;
    Ok(trace)
}

/// Parses an MTGO / MORT text game log into an [`OracleTrace`].
///
/// # Errors
/// Returns [`XmageOracleError`] if input is empty, contains invalid numbers, or yields zero events.
pub fn parse_mtgo_mort_log(
    id: &str,
    name: &str,
    input: &str,
) -> Result<OracleTrace, XmageOracleError> {
    const FMT: &str = "mtgo_mort";
    if input.trim().is_empty() {
        return Err(XmageOracleError::EmptyInput { source_kind: FMT });
    }
    check_log_size(FMT, input)?;

    let mut trace = OracleTrace::new(
        id,
        name,
        TraceSourceKind::MtgoMort,
        FormatRules::Standard,
        Vec::new(),
    );

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // [Turn 1 - PlayerA]
        if let Some(inner) = line
            .strip_prefix("[Turn ")
            .and_then(|s| s.strip_suffix(']'))
        {
            let mut parts = inner.splitn(2, '-');
            let turn = parse_u32(FMT, line_no, parts.next().unwrap_or(""))?;
            let active = parts.next().unwrap_or("PlayerA").trim().to_owned();
            ensure_player(&mut trace, &active);
            trace.events.push(TraceEvent::TurnMarker {
                turn,
                active_player: active,
            });
            continue;
        }

        let trimmed = line.trim_end_matches('.');
        if let Some(rest) = trimmed.strip_suffix(" wins the game") {
            let player = rest.trim().to_owned();
            ensure_player(&mut trace, &player);
            trace.events.push(TraceEvent::PlayerWon { player });
        } else if let Some((player, card)) = split_verb(trimmed, " casts ") {
            ensure_player(&mut trace, player);
            let (card_name, targets) = split_targeting(card);
            trace.events.push(TraceEvent::CastSpell {
                player: player.to_owned(),
                card_name,
                phase: None,
                targets,
            });
        } else if let Some((player, ability)) = split_verb(trimmed, " activates ability of ") {
            ensure_player(&mut trace, player);
            trace.events.push(TraceEvent::ActivateAbility {
                player: player.to_owned(),
                card_name: ability.trim().to_owned(),
                phase: None,
                description: None,
            });
        } else if let Some((player, card)) = split_verb(trimmed, " plays ") {
            ensure_player(&mut trace, player);
            trace.events.push(TraceEvent::ZoneMove {
                player: player.to_owned(),
                card_name: card.trim().to_owned(),
                from: Some(TraceZone::Hand),
                to: TraceZone::Battlefield,
            });
        } else if let Some((player, rest)) = split_verb(trimmed, " attacks ") {
            ensure_player(&mut trace, player);
            if let Some((defender, creature)) = rest.split_once(" with ") {
                trace.events.push(TraceEvent::DeclareAttacker {
                    player: player.to_owned(),
                    card_name: creature.trim().to_owned(),
                    defender: Some(defender.trim().to_owned()),
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " blocks ") {
            ensure_player(&mut trace, player);
            if let Some((attacker, blocker)) = rest.split_once(" with ") {
                trace.events.push(TraceEvent::DeclareBlocker {
                    player: player.to_owned(),
                    card_name: blocker.trim().to_owned(),
                    attacker: attacker.trim().to_owned(),
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " draws ") {
            ensure_player(&mut trace, player);
            let count = parse_draw_count(FMT, line_no, rest)?;
            trace.events.push(TraceEvent::DrawCards {
                player: player.to_owned(),
                count,
            });
        } else if let Some((player, rest)) = split_verb(trimmed, " loses ") {
            if let Some((amount_raw, tail)) = rest.split_once(" life") {
                ensure_player(&mut trace, player);
                let amount = parse_i32(FMT, line_no, amount_raw)?;
                let new_life = parse_mtgo_life_suffix(tail);
                trace.events.push(TraceEvent::LifeChange {
                    player: player.to_owned(),
                    delta: amount.saturating_neg(),
                    new_life,
                    source: None,
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " gains ") {
            if let Some((amount_raw, tail)) = rest.split_once(" life") {
                ensure_player(&mut trace, player);
                let amount = parse_i32(FMT, line_no, amount_raw)?;
                let new_life = parse_mtgo_life_suffix(tail);
                trace.events.push(TraceEvent::LifeChange {
                    player: player.to_owned(),
                    delta: amount,
                    new_life,
                    source: None,
                });
            }
        } else if let Some((player, rest)) = split_verb(trimmed, " puts ") {
            if let Some((counter_kind, card_name)) = rest.split_once(" counter on ") {
                ensure_player(&mut trace, player);
                trace.events.push(TraceEvent::CounterChange {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    counter_kind: counter_kind.trim().to_owned(),
                    delta: 1,
                });
            } else if let Some((card_name, zones_part)) = rest.split_once(" from ")
                && let Some((from_s, to_s)) = zones_part.split_once(" into ")
            {
                ensure_player(&mut trace, player);
                let to = TraceZone::parse(to_s).ok_or_else(|| XmageOracleError::UnknownZone {
                    format: FMT,
                    line: line_no,
                    zone: to_s.trim().to_owned(),
                })?;
                trace.events.push(TraceEvent::ZoneMove {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    from: TraceZone::parse(from_s),
                    to,
                });
            }
        }
    }

    finalize_log_trace(FMT, &mut trace)?;
    Ok(trace)
}

/// Parses a Cockatrice text game log into an [`OracleTrace`].
///
/// # Errors
/// Returns [`XmageOracleError`] if input is empty, contains invalid numbers, or yields zero events.
pub fn parse_cockatrice_log(
    id: &str,
    name: &str,
    input: &str,
) -> Result<OracleTrace, XmageOracleError> {
    const FMT: &str = "cockatrice";
    if input.trim().is_empty() {
        return Err(XmageOracleError::EmptyInput { source_kind: FMT });
    }
    check_log_size(FMT, input)?;

    let mut trace = OracleTrace::new(
        id,
        name,
        TraceSourceKind::Cockatrice,
        FormatRules::Standard,
        Vec::new(),
    );
    let mut current_turn = 1u32;
    let mut current_phase: Option<TracePhase> = None;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // Optional leading [T1] and [Main1] tags.
        while line.starts_with('[') {
            let Some(end) = line.find(']') else {
                break;
            };
            let tag = line[1..end].trim();
            if let Some(turn_str) = tag.strip_prefix('T') {
                if let Ok(turn) = turn_str.parse::<u32>() {
                    current_turn = turn;
                }
            } else if let Some(phase) = TracePhase::parse(tag) {
                current_phase = Some(phase);
                trace.events.push(TraceEvent::PhaseMarker {
                    turn: current_turn,
                    phase,
                });
            }
            line = line[end + 1..].trim();
        }

        // `<player>: <action>`
        let Some((player_raw, action_raw)) = line.split_once(':') else {
            continue;
        };
        let player = player_raw.trim();
        let action = action_raw.trim().trim_end_matches('.');
        if player.is_empty() || action.is_empty() {
            continue;
        }
        ensure_player(&mut trace, player);

        if action == "wins" || action == "wins the game" {
            trace.events.push(TraceEvent::PlayerWon {
                player: player.to_owned(),
            });
        } else if let Some(rest) = action.strip_prefix("sets life to ") {
            let life = parse_i32(FMT, line_no, rest)?;
            trace.events.push(TraceEvent::SetLife {
                player: player.to_owned(),
                life,
            });
        } else if let Some(rest) = action.strip_prefix("changes life by ") {
            let (delta_raw, tail) = rest.split_once(' ').unwrap_or((rest, ""));
            let delta = parse_i32(FMT, line_no, delta_raw)?;
            let new_life = tail
                .trim()
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|s| s.parse::<i32>().ok());
            trace.events.push(TraceEvent::LifeChange {
                player: player.to_owned(),
                delta,
                new_life,
                source: None,
            });
        } else if let Some(rest) = action.strip_prefix("draws ") {
            let count = parse_draw_count(FMT, line_no, rest)?;
            trace.events.push(TraceEvent::DrawCards {
                player: player.to_owned(),
                count,
            });
        } else if let Some(rest) = action.strip_prefix("casts ") {
            let (card_name, targets) = split_targeting(rest);
            trace.events.push(TraceEvent::CastSpell {
                player: player.to_owned(),
                card_name,
                phase: current_phase,
                targets,
            });
        } else if let Some(rest) = action.strip_prefix("plays ") {
            trace.events.push(TraceEvent::ZoneMove {
                player: player.to_owned(),
                card_name: rest.trim().to_owned(),
                from: Some(TraceZone::Hand),
                to: TraceZone::Battlefield,
            });
        } else if let Some(rest) = action.strip_prefix("moves ") {
            if let Some((card_name, zones)) = rest.split_once(" from ")
                && let Some((from_s, to_s)) = zones.split_once(" to ")
            {
                let to = TraceZone::parse(to_s).ok_or_else(|| XmageOracleError::UnknownZone {
                    format: FMT,
                    line: line_no,
                    zone: to_s.trim().to_owned(),
                })?;
                trace.events.push(TraceEvent::ZoneMove {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    from: TraceZone::parse(from_s),
                    to,
                });
            }
        } else if let Some(rest) = action.strip_prefix("puts ") {
            if let Some((counter_kind, card_name)) = rest.split_once(" counter on ") {
                trace.events.push(TraceEvent::CounterChange {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    counter_kind: counter_kind.trim().to_owned(),
                    delta: 1,
                });
            } else if let Some(card_name) = rest.strip_suffix(" onto stack") {
                trace.events.push(TraceEvent::CastSpell {
                    player: player.to_owned(),
                    card_name: card_name.trim().to_owned(),
                    phase: current_phase,
                    targets: Vec::new(),
                });
            }
        } else if let Some(rest) = action.strip_prefix("attacks with ") {
            trace.events.push(TraceEvent::DeclareAttacker {
                player: player.to_owned(),
                card_name: rest.trim().to_owned(),
                defender: None,
            });
        } else if let Some(rest) = action.strip_prefix("blocks ")
            && let Some((attacker, blocker)) = rest.split_once(" with ")
        {
            trace.events.push(TraceEvent::DeclareBlocker {
                player: player.to_owned(),
                card_name: blocker.trim().to_owned(),
                attacker: attacker.trim().to_owned(),
            });
        }
    }

    finalize_log_trace(FMT, &mut trace)?;
    Ok(trace)
}

fn finalize_log_trace(
    format: &'static str,
    trace: &mut OracleTrace,
) -> Result<(), XmageOracleError> {
    if trace.events.is_empty() {
        return Err(XmageOracleError::NoEventsParsed { format });
    }
    if trace.players.len() > 2 {
        trace.format = FormatRules::Commander;
    }
    Ok(())
}

fn ensure_player(trace: &mut OracleTrace, player: &str) {
    if !trace.players.iter().any(|p| p == player) {
        trace.players.push(player.to_owned());
    }
}

fn split_verb<'a>(line: &'a str, verb: &str) -> Option<(&'a str, &'a str)> {
    let (lhs, rhs) = line.split_once(verb)?;
    let lhs = lhs.trim();
    if lhs.is_empty() || rhs.trim().is_empty() {
        return None;
    }
    Some((lhs, rhs.trim()))
}

fn split_targeting(text: &str) -> (String, Vec<String>) {
    if let Some((card, target)) = text.split_once(" targeting ") {
        (card.trim().to_owned(), vec![target.trim().to_owned()])
    } else {
        (text.trim().to_owned(), Vec::new())
    }
}

fn parse_paren_now_life(tail: &str) -> Option<i32> {
    let idx = tail.find("(now ")?;
    let after = &tail[idx + 5..];
    let end = after.find(')')?;
    after[..end].trim().parse::<i32>().ok()
}

fn parse_mtgo_life_suffix(tail: &str) -> Option<i32> {
    let idx = tail.find("(Life: ")?;
    let after = &tail[idx + 7..];
    let end = after.find(')')?;
    after[..end].trim().parse::<i32>().ok()
}

fn parse_draw_count(fmt: &'static str, line: usize, rest: &str) -> Result<u32, XmageOracleError> {
    let first = rest.split_whitespace().next().unwrap_or("");
    if first.eq_ignore_ascii_case("a") || first.eq_ignore_ascii_case("an") {
        Ok(1)
    } else {
        parse_u32(fmt, line, first)
    }
}

fn parse_u32(fmt: &'static str, line: usize, raw: &str) -> Result<u32, XmageOracleError> {
    raw.trim()
        .parse::<u32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: fmt,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}

fn parse_i32(fmt: &'static str, line: usize, raw: &str) -> Result<i32, XmageOracleError> {
    raw.trim()
        .parse::<i32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: fmt,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}
