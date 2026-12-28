//! Parser and transpiler for XMage `CardTestPlayerBase` / `CardTestMultiPlayerBase` Java snippets.

use ef_mtg_rules::FormatRules;
use ef_mtg_scenario_dsl::ScenarioBuilder;

use crate::error::XmageOracleError;
use crate::ir::{
    MAX_ORACLE_INPUT_BYTES, MAX_PLACE_CARD_COPIES, OracleTrace, TraceAssertion, TraceEvent,
    TracePhase, TraceSourceKind, TraceZone,
};

const FMT_NAME: &str = "xmage_java";

/// Parses an XMage `CardTestPlayerBase` or `CardTestMultiPlayerBase` Java snippet into an [`OracleTrace`].
///
/// Supports `addCard`, `castSpell`, `activateAbility`, `setChoice`, `addTarget`, `attack`, `block`,
/// `setStopAt`, `setLife`, `assertLife`, `assertPermanentCount`, `assertGraveyardCount`,
/// `assertHandCount`, `assertPowerToughness`, `assertCounterCount`, and `assertWon`.
///
/// # Errors
/// Returns a typed [`XmageOracleError`] on empty input, syntax errors, unknown players/zones/phases,
/// invalid integer literals, or wrong call arity.
pub fn parse_xmage_java_test(source: &str) -> Result<OracleTrace, XmageOracleError> {
    if source.trim().is_empty() {
        return Err(XmageOracleError::EmptyInput {
            source_kind: FMT_NAME,
        });
    }
    if source.len() > MAX_ORACLE_INPUT_BYTES {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line: 1,
            message: format!(
                "input length {} exceeds {MAX_ORACLE_INPUT_BYTES}-byte limit",
                source.len()
            ),
        });
    }

    let is_multiplayer = source.contains("CardTestMultiPlayerBase");
    let source_kind = if is_multiplayer {
        TraceSourceKind::XmageMultiPlayer
    } else {
        TraceSourceKind::XmageSinglePlayer
    };
    let format = if is_multiplayer {
        FormatRules::Commander
    } else {
        FormatRules::Standard
    };
    let players = if is_multiplayer {
        vec![
            "playerA".to_owned(),
            "playerB".to_owned(),
            "playerC".to_owned(),
            "playerD".to_owned(),
        ]
    } else {
        vec!["playerA".to_owned(), "playerB".to_owned()]
    };

    let (id, name) = extract_test_identity(source, is_multiplayer);
    let mut trace = OracleTrace::new(id, name, source_kind, format, players);
    let mut in_block_comment = false;

    for (zero_idx, raw_line) in source.lines().enumerate() {
        let line_no = zero_idx + 1;
        let cleaned = strip_comments(raw_line, &mut in_block_comment);
        let stmt = cleaned.trim();
        if stmt.is_empty()
            || stmt.starts_with("package ")
            || stmt.starts_with("import ")
            || stmt.starts_with('@')
            || stmt.starts_with("public class ")
            || stmt.starts_with("public void ")
            || stmt.starts_with("execute(")
            || stmt == "{"
            || stmt == "}"
            || stmt == "};"
        {
            continue;
        }

        // Remove trailing statement semicolon if present.
        let stmt = stmt.strip_suffix(';').unwrap_or(stmt).trim();
        let Some(open_paren) = stmt.find('(') else {
            continue;
        };
        let call_name = stmt[..open_paren].trim();
        // Skip structural Java headers like `class Foo extends ... {`
        if call_name.contains(' ') {
            continue;
        }
        let Some(close_paren) = stmt.rfind(')') else {
            return Err(XmageOracleError::SyntaxError {
                format: FMT_NAME,
                line: line_no,
                message: format!("unterminated call `{call_name}`"),
            });
        };
        if close_paren <= open_paren {
            return Err(XmageOracleError::SyntaxError {
                format: FMT_NAME,
                line: line_no,
                message: format!("malformed call delimiters in `{stmt}`"),
            });
        }
        let args_str = &stmt[open_paren + 1..close_paren];
        let args = split_args(args_str, line_no)?;

        parse_call(call_name, &args, line_no, &mut trace)?;
    }

    if in_block_comment {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line: source.lines().count(),
            message: "unterminated block comment `/*`".to_owned(),
        });
    }

    if trace.events.is_empty() && trace.assertions.is_empty() {
        return Err(XmageOracleError::NoEventsParsed { format: FMT_NAME });
    }

    Ok(trace)
}

/// Parses an XMage Java test snippet and directly transpiles it into an `ef-mtg-scenario-dsl` [`ScenarioBuilder`].
///
/// # Errors
/// Returns [`XmageOracleError`] if parsing or scenario conversion fails.
pub fn transpile_xmage_to_scenario(source: &str) -> Result<ScenarioBuilder, XmageOracleError> {
    let trace = parse_xmage_java_test(source)?;
    trace.to_scenario_builder()
}

fn extract_test_identity(source: &str, is_multiplayer: bool) -> (String, String) {
    let mut class_name = if is_multiplayer {
        "XmageMultiPlayerTest".to_owned()
    } else {
        "XmageSinglePlayerTest".to_owned()
    };
    let mut method_name = "testScenario".to_owned();

    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("public class ")
            && let Some(ident) = rest.split_whitespace().next()
        {
            class_name = ident.to_owned();
        } else if let Some(rest) = trimmed.strip_prefix("public void ")
            && let Some(ident) = rest.split('(').next()
        {
            method_name = ident.trim().to_owned();
        }
    }

    (
        format!("{class_name}::{method_name}"),
        format!("{class_name} - {method_name}"),
    )
}

fn strip_comments(line: &str, in_block_comment: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn split_args(args_str: &str, line: usize) -> Result<Vec<String>, XmageOracleError> {
    if args_str.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;

    for ch in args_str.chars() {
        if in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                current.push(ch);
            }
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    if in_string {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line,
            message: "unterminated string literal".to_owned(),
        });
    }
    let last = current.trim();
    if !last.is_empty() {
        args.push(last.to_owned());
    }
    Ok(args)
}

fn unquote(raw: &str, line: usize, call: &str) -> Result<String, XmageOracleError> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else {
        Err(XmageOracleError::InvalidArgument {
            format: FMT_NAME,
            line,
            call: call.to_owned(),
            detail: format!("expected quoted string, got `{trimmed}`"),
        })
    }
}

fn parse_i32(raw: &str, line: usize) -> Result<i32, XmageOracleError> {
    raw.trim()
        .parse::<i32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: FMT_NAME,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}

fn parse_u32(raw: &str, line: usize) -> Result<u32, XmageOracleError> {
    raw.trim()
        .parse::<u32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: FMT_NAME,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}

fn check_player(raw: &str, line: usize, trace: &OracleTrace) -> Result<String, XmageOracleError> {
    let token = raw.trim();
    if trace.players.iter().any(|p| p == token) {
        Ok(token.to_owned())
    } else {
        Err(XmageOracleError::UnknownPlayer {
            format: FMT_NAME,
            line,
            player: token.to_owned(),
        })
    }
}

fn parse_zone(raw: &str, line: usize) -> Result<TraceZone, XmageOracleError> {
    TraceZone::parse(raw).ok_or_else(|| XmageOracleError::UnknownZone {
        format: FMT_NAME,
        line,
        zone: raw.trim().to_owned(),
    })
}

fn parse_phase(raw: &str, line: usize) -> Result<TracePhase, XmageOracleError> {
    TracePhase::parse(raw).ok_or_else(|| XmageOracleError::UnknownPhase {
        format: FMT_NAME,
        line,
        phase: raw.trim().to_owned(),
    })
}

fn require_arity(
    call: &str,
    args: &[String],
    min: usize,
    max: usize,
    line: usize,
) -> Result<(), XmageOracleError> {
    if args.len() < min || args.len() > max {
        return Err(XmageOracleError::InvalidArgument {
            format: FMT_NAME,
            line,
            call: call.to_owned(),
            detail: format!("expected {min}..={max} arguments, got {}", args.len()),
        });
    }
    Ok(())
}

fn parse_call(
    call: &str,
    args: &[String],
    line: usize,
    trace: &mut OracleTrace,
) -> Result<(), XmageOracleError> {
    match call {
        "addCard" => {
            require_arity(call, args, 3, 4, line)?;
            let zone = parse_zone(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let count = if args.len() == 4 {
                parse_u32(&args[3], line)?
            } else {
                1
            };
            if count > MAX_PLACE_CARD_COPIES {
                return Err(XmageOracleError::InvalidArgument {
                    format: FMT_NAME,
                    line,
                    call: call.to_owned(),
                    detail: format!("card count {count} exceeds max {MAX_PLACE_CARD_COPIES}"),
                });
            }
            trace.events.push(TraceEvent::PlaceCard {
                zone,
                player,
                card_name,
                count,
            });
        }
        "castSpell" => {
            require_arity(call, args, 4, 5, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let player = check_player(&args[2], line, trace)?;
            let card_name = unquote(&args[3], line, call)?;
            let targets = if args.len() == 5 {
                let raw_t = args[4].trim();
                if raw_t.starts_with('"') {
                    vec![unquote(raw_t, line, call)?]
                } else {
                    vec![check_player(raw_t, line, trace)?]
                }
            } else {
                Vec::new()
            };
            trace.events.push(TraceEvent::PhaseMarker { turn, phase });
            trace.events.push(TraceEvent::CastSpell {
                player,
                card_name,
                phase: Some(phase),
                targets,
            });
        }
        "activateAbility" => {
            require_arity(call, args, 4, 5, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let player = check_player(&args[2], line, trace)?;
            let card_name = unquote(&args[3], line, call)?;
            let description = if args.len() == 5 {
                Some(unquote(&args[4], line, call)?)
            } else {
                None
            };
            trace.events.push(TraceEvent::PhaseMarker { turn, phase });
            trace.events.push(TraceEvent::ActivateAbility {
                player,
                card_name,
                phase: Some(phase),
                description,
            });
        }
        "setChoice" => {
            require_arity(call, args, 1, 2, line)?;
            if args.len() == 1 {
                let choice = unquote(&args[0], line, call)?;
                trace.events.push(TraceEvent::SetChoice {
                    player: None,
                    choice,
                });
            } else {
                let player = check_player(&args[0], line, trace)?;
                let choice = unquote(&args[1], line, call)?;
                trace.events.push(TraceEvent::SetChoice {
                    player: Some(player),
                    choice,
                });
            }
        }
        "addTarget" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let raw_t = args[1].trim();
            let target = if raw_t.starts_with('"') {
                unquote(raw_t, line, call)?
            } else {
                check_player(raw_t, line, trace)?
            };
            trace.events.push(TraceEvent::AddTarget { player, target });
        }
        "attack" => {
            require_arity(call, args, 3, 4, line)?;
            let turn = parse_u32(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let defender = if args.len() == 4 {
                Some(check_player(&args[3], line, trace)?)
            } else {
                None
            };
            trace.events.push(TraceEvent::PhaseMarker {
                turn,
                phase: TracePhase::DeclareAttackers,
            });
            trace.events.push(TraceEvent::DeclareAttacker {
                player,
                card_name,
                defender,
            });
        }
        "block" => {
            require_arity(call, args, 4, 4, line)?;
            let turn = parse_u32(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let attacker = unquote(&args[3], line, call)?;
            trace.events.push(TraceEvent::PhaseMarker {
                turn,
                phase: TracePhase::DeclareBlockers,
            });
            trace.events.push(TraceEvent::DeclareBlocker {
                player,
                card_name,
                attacker,
            });
        }
        "setStopAt" => {
            require_arity(call, args, 2, 2, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let default_player = trace.players.first().cloned().unwrap_or_default();
            trace.events.push(TraceEvent::StopAt {
                turn,
                phase,
                player: default_player,
            });
        }
        "setLife" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let life = parse_i32(&args[1], line)?;
            trace.events.push(TraceEvent::SetLife { player, life });
        }
        "assertLife" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let expected = parse_i32(&args[1], line)?;
            trace
                .assertions
                .push(TraceAssertion::Life { player, expected });
        }
        "assertPermanentCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Battlefield,
                    card_name: None,
                    expected,
                });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::PermanentCount {
                    player,
                    card_name,
                    expected,
                });
            }
        }
        "assertGraveyardCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace
                    .assertions
                    .push(TraceAssertion::GraveyardCount { player, expected });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Graveyard,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertHandCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace
                    .assertions
                    .push(TraceAssertion::HandCount { player, expected });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Hand,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertPowerToughness" => {
            require_arity(call, args, 4, 4, line)?;
            let player = check_player(&args[0], line, trace)?;
            let card_name = unquote(&args[1], line, call)?;
            let power = parse_i32(&args[2], line)?;
            let toughness = parse_i32(&args[3], line)?;
            trace.assertions.push(TraceAssertion::PowerToughness {
                player,
                card_name,
                power,
                toughness,
            });
        }
        "assertCounterCount" => {
            require_arity(call, args, 4, 4, line)?;
            let player = check_player(&args[0], line, trace)?;
            let card_name = unquote(&args[1], line, call)?;
            let counter_kind = args[2].trim().trim_start_matches("CounterType.").to_owned();
            let expected = parse_u32(&args[3], line)?;
            trace.assertions.push(TraceAssertion::CounterCount {
                player,
                card_name,
                counter_kind,
                expected,
            });
        }
        "assertWon" => {
            require_arity(call, args, 1, 1, line)?;
            let player = check_player(&args[0], line, trace)?;
            trace.assertions.push(TraceAssertion::Winner { player });
        }
        other => {
            trace.notes.push(format!(
                "line {line}: ignored unrecognized helper `{other}`"
            ));
        }
    }
    Ok(())
}
