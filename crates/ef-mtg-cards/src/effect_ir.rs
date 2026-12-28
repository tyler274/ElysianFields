//! Clean-room composable `CardEffectIr` and deterministic offline Oracle-text
//! compiler (`compile_oracle_text_to_ir`).
//!
//! Pure-Rust, zero network I/O, zero unordered maps, pure ASCII
//! normalized diagnostics, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::staples::expanded_commander_staple_pack;

/// Hard upper bound on oracle text bytes processed by [`compile_oracle_text_to_ir`].
pub const MAX_EFFECT_IR_ORACLE_BYTES: usize = 16_384;

/// Hard upper bound on clauses emitted per card during offline compilation.
pub const MAX_EFFECT_IR_CLAUSES: usize = 64;

/// Target filter restricting what a spell or ability can legally target.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterIr {
    AnyTarget,
    Creature,
    NonlandPermanent,
    ArtifactOrEnchantment,
    Artifact,
    Enchantment,
    Land,
    BasicLand,
    Spell,
    NoncreatureSpell,
    Permanent,
    Player,
    Opponent,
    Graveyard,
    Planeswalker,
    AnyColor,
}

/// Typed target specification for a spell or ability.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TargetIr {
    pub filter: FilterIr,
    pub optional: bool,
    pub up_to: bool,
    pub count: u8,
}

/// Activation or additional cost representation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CostIr {
    pub mana_symbols: Vec<String>,
    pub tap: bool,
    pub untap: bool,
    pub sacrifice_clause: Option<String>,
    pub pay_life: u32,
    pub discard_cards: u32,
}

/// Structured effect IR covering removal, card selection, mana, ramp, buffs, and tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectIr {
    Destroy {
        filter: FilterIr,
        can_regenerate: bool,
    },
    DestroyAll {
        filter: FilterIr,
        can_regenerate: bool,
    },
    Exile {
        filter: FilterIr,
    },
    ExileAll {
        filter: FilterIr,
    },
    Bounce {
        filter: FilterIr,
        overload_all: bool,
    },
    DealDamage {
        amount: u32,
        target: Option<FilterIr>,
    },
    DrawCards {
        count: u32,
        optional: bool,
    },
    Scry {
        count: u32,
    },
    Surveil {
        count: u32,
    },
    AddMana {
        symbols: Vec<String>,
    },
    AddAnyColorMana {
        count: u32,
        commander_identity: bool,
    },
    SearchLandRamp {
        basic_only: bool,
        count: u8,
        tapped: bool,
        to_hand_extra: bool,
    },
    CounterSpell {
        noncreature_only: bool,
    },
    GainLife {
        amount: Option<u32>,
        controller_of_target: bool,
    },
    LoseLife {
        amount: u32,
    },
    CreateToken {
        name: String,
        count: u32,
    },
    ModifyPt {
        power_delta: i32,
        toughness_delta: i32,
        anthem: bool,
    },
    AddCounters {
        label: String,
        count: u32,
    },
    ReturnFromGraveyard {
        filter: FilterIr,
    },
    CantBeCountered,
    NoMaxHandSize,
    UntapPermanent,
    PreventDamage,
    LoseAllAbilities,
    TapPermanent,
    Mill {
        count: u32,
    },
    Fight,
    TaxOrEffect {
        tax_mana: String,
        effect: Box<EffectIr>,
    },
    Sequence(Vec<EffectIr>),
}

/// Event condition for a triggered ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerEventIr {
    EntersBattlefield,
    LeavesBattlefield,
    Dies,
    Attacks,
    Blocks,
    DealsCombatDamage,
    BeginningOfUpkeep,
    BeginningOfEndStep,
    BeginningOfDrawStep,
    SpellCastByOpponent,
    SpellCastByController,
    CardDrawnByOpponent,
    Landfall,
}

/// Triggered ability IR (`When`/`Whenever`/`At the beginning of`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerIr {
    pub event: TriggerEventIr,
    pub intervening_if: Option<String>,
    pub effects: Vec<EffectIr>,
    pub raw_clause: String,
}

/// Activated ability IR (`Cost: Effect`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedIr {
    pub cost: CostIr,
    pub effects: Vec<EffectIr>,
    pub is_mana_ability: bool,
    pub raw_clause: String,
}

/// Continuous or rule-modifying static ability IR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticIr {
    pub kind: String,
    pub filter: Option<FilterIr>,
    pub text: String,
}

/// Replacement effect IR (`If ... would ... instead` / enters tapped).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementIr {
    pub event: String,
    pub replacement: String,
    pub raw_clause: String,
}

/// Modal spell or ability IR (`Choose N -- ...`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalIr {
    pub choose_count: u8,
    pub modes: Vec<Vec<EffectIr>>,
    pub raw_clause: String,
}

/// Extracted evergreen/deciduous keyword IR entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeywordIr {
    pub name: String,
    pub parameter: Option<String>,
}

/// Complete composable IR compiled from a card's Oracle text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardEffectIr {
    pub keywords: Vec<KeywordIr>,
    pub triggers: Vec<TriggerIr>,
    pub activated: Vec<ActivatedIr>,
    pub statics: Vec<StaticIr>,
    pub replacements: Vec<ReplacementIr>,
    pub modals: Vec<ModalIr>,
    pub spell_effects: Vec<EffectIr>,
    pub targets: Vec<TargetIr>,
}

impl CardEffectIr {
    /// Returns `true` when at least one IR node was extracted.
    #[must_use]
    pub fn has_any_node(&self) -> bool {
        !self.keywords.is_empty()
            || !self.triggers.is_empty()
            || !self.activated.is_empty()
            || !self.statics.is_empty()
            || !self.replacements.is_empty()
            || !self.modals.is_empty()
            || !self.spell_effects.is_empty()
    }
}

/// Output report returned by [`compile_oracle_text_to_ir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardEffectIrReport {
    pub ir: CardEffectIr,
    pub total_clauses: usize,
    pub parsed_clauses: usize,
    pub unparsed_clauses: Vec<String>,
    /// Pure-integer coverage in basis points (`0..=10_000`).
    pub coverage_bps: u16,
}

impl CardEffectIrReport {
    /// Returns coverage as a finite ratio in `[0.0, 1.0]`.
    #[must_use]
    pub fn coverage_ratio(&self) -> f64 {
        f64::from(self.coverage_bps) / 10_000.0
    }
}

/// Per-card summary entry inside [`StaplePackIrSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardIrSummaryEntry {
    pub name: String,
    pub total_clauses: usize,
    pub parsed_clauses: usize,
    pub coverage_bps: u16,
    pub unparsed_clauses: Vec<String>,
}

/// Aggregate compilation summary across `expanded_commander_staple_pack()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaplePackIrSummary {
    pub card_count: usize,
    pub fully_parsed_cards: usize,
    pub total_clauses: usize,
    pub parsed_clauses: usize,
    pub coverage_bps: u16,
    pub entries: Vec<CardIrSummaryEntry>,
}

const KNOWN_KEYWORDS: &[&str] = &[
    "double strike",
    "first strike",
    "flying",
    "trample",
    "deathtouch",
    "lifelink",
    "vigilance",
    "menace",
    "haste",
    "reach",
    "hexproof",
    "ward",
    "indestructible",
    "flash",
    "defender",
    "protection",
    "shroud",
    "fear",
    "intimidate",
    "shadow",
    "horsemanship",
    "skulk",
    "flanking",
    "proliferate",
    "overload",
    "kicker",
    "flashback",
    "delve",
    "convoke",
    "affinity",
    "cascade",
    "storm",
    "equip",
    "toxic",
    "infect",
    "wither",
    "changeling",
    "prowess",
    "landfall",
    "enrage",
    "undying",
    "persist",
    "myriad",
    "exalted",
    "extort",
];

fn sanitize_ascii(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2022}' => out.push('*'),
            '\n' | '\r' | '\t' => out.push(ch),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => {}
        }
    }
    out
}

fn split_oracle_clauses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in text.lines() {
        if out.len() >= MAX_EFFECT_IR_CLAUSES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        // Unwrap pure parenthesized mana reminder lines like "({T}: Add {W}.)".
        let unwrapped = if line.starts_with('(') && line.ends_with(')') && line.contains(':') {
            line[1..line.len() - 1].trim()
        } else {
            line
        };
        if unwrapped.is_empty() {
            continue;
        }
        // Keep modal lines and bullet items together as a single clause unit.
        let lower = unwrapped.to_ascii_lowercase();
        if lower.starts_with("choose ")
            || unwrapped.starts_with("* ")
            || unwrapped.starts_with("- ")
        {
            out.push(unwrapped.to_owned());
            continue;
        }
        // Split regular sentences on ". " boundaries without breaking inside braces.
        let mut start = 0usize;
        let mut brace_depth = 0usize;
        let bytes = unwrapped.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && out.len() < MAX_EFFECT_IR_CLAUSES {
            match bytes[i] {
                b'{' => brace_depth = brace_depth.saturating_add(1),
                b'}' => brace_depth = brace_depth.saturating_sub(1),
                b'.' if brace_depth == 0 && (i + 1 == bytes.len() || bytes[i + 1] == b' ') => {
                    let seg = unwrapped[start..=i].trim();
                    if !seg.is_empty() {
                        out.push(seg.to_owned());
                    }
                    start = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        if start < bytes.len() && out.len() < MAX_EFFECT_IR_CLAUSES {
            let tail = unwrapped[start..].trim();
            if !tail.is_empty() {
                out.push(tail.to_owned());
            }
        }
    }
    out
}

fn parse_mana_braces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let sym = after[..close].trim().to_ascii_uppercase();
        if !sym.is_empty() {
            out.push(sym);
        }
        rest = &after[close + 1..];
    }
    out
}

fn parse_number_word_or_digits(token: &str) -> Option<u32> {
    let clean = token
        .trim()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    match clean.as_str() {
        "a" | "an" | "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        other => other.parse::<u32>().ok(),
    }
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let mut start = 0usize;
    let bytes = haystack.as_bytes();
    while let Some(rel) = haystack[start..].find(word) {
        let idx = start + rel;
        let end = idx + word.len();
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

fn find_number_after(lower: &str, needle: &str) -> Option<u32> {
    let idx = lower.find(needle)?;
    let tail = lower[idx + needle.len()..].trim_start();
    let word = tail.split_whitespace().next()?;
    parse_number_word_or_digits(word)
}

fn parse_filter(lower: &str) -> Option<FilterIr> {
    if lower.contains("any target") {
        Some(FilterIr::AnyTarget)
    } else if lower.contains("artifact or enchantment") {
        Some(FilterIr::ArtifactOrEnchantment)
    } else if lower.contains("nonland permanent") {
        Some(FilterIr::NonlandPermanent)
    } else if lower.contains("noncreature spell") {
        Some(FilterIr::NoncreatureSpell)
    } else if lower.contains("basic land") {
        Some(FilterIr::BasicLand)
    } else if lower.contains("graveyard") {
        Some(FilterIr::Graveyard)
    } else if lower.contains("planeswalker") {
        Some(FilterIr::Planeswalker)
    } else if lower.contains("creature") {
        Some(FilterIr::Creature)
    } else if lower.contains("artifact") {
        Some(FilterIr::Artifact)
    } else if lower.contains("enchantment") {
        Some(FilterIr::Enchantment)
    } else if lower.contains("land") {
        Some(FilterIr::Land)
    } else if lower.contains("spell") {
        Some(FilterIr::Spell)
    } else if lower.contains("opponent") {
        Some(FilterIr::Opponent)
    } else if lower.contains("player") {
        Some(FilterIr::Player)
    } else if lower.contains("permanent") {
        Some(FilterIr::Permanent)
    } else {
        None
    }
}

fn parse_pt_mod(lower: &str) -> Option<(i32, i32)> {
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if (bytes[i] == b'+' || bytes[i] == b'-')
            && let Some(slash_rel) = lower[i..].find('/')
        {
            let slash = i + slash_rel;
            let left = &lower[i..slash];
            let right_part = &lower[slash + 1..];
            let right = right_part.split_whitespace().next().unwrap_or("");
            let right = right.trim_end_matches(|c: char| !c.is_ascii_digit());
            if let (Ok(p), Ok(t)) = (left.parse::<i32>(), right.parse::<i32>()) {
                return Some((p, t));
            }
        }
    }
    None
}

fn extract_keywords_from_clause(clause: &str) -> Vec<KeywordIr> {
    let trimmed = clause.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
    for part in parts {
        let lower = part.to_ascii_lowercase();
        let mut matched = false;
        for &kw in KNOWN_KEYWORDS {
            if lower == kw {
                found.push(KeywordIr {
                    name: kw.to_owned(),
                    parameter: None,
                });
                matched = true;
                break;
            }
            if let Some(rest) = lower.strip_prefix(kw)
                && rest.starts_with(' ')
                && rest.trim().len() <= 48
            {
                found.push(KeywordIr {
                    name: kw.to_owned(),
                    parameter: Some(part[kw.len()..].trim().to_owned()),
                });
                matched = true;
                break;
            }
        }
        if !matched {
            return Vec::new();
        }
    }
    found
}

fn extract_effects_from_text(clause: &str) -> (Vec<EffectIr>, Vec<TargetIr>) {
    let lower = clause.to_ascii_lowercase();
    let mut effects = Vec::new();
    let mut targets = Vec::new();

    if lower.contains("can't be countered") {
        effects.push(EffectIr::CantBeCountered);
    }
    if lower.contains("no maximum hand size") {
        effects.push(EffectIr::NoMaxHandSize);
    }
    if lower.contains("lose all abilities") || lower.contains("loses all abilities") {
        effects.push(EffectIr::LoseAllAbilities);
    }
    if lower.contains("prevent") && lower.contains("damage") {
        effects.push(EffectIr::PreventDamage);
    }
    if lower.contains("destroy all") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::Creature);
        effects.push(EffectIr::DestroyAll {
            filter,
            can_regenerate: !lower.contains("can't be regenerated"),
        });
    } else if lower.contains("destroy target") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::Permanent);
        targets.push(TargetIr {
            filter: filter.clone(),
            optional: lower.contains("may destroy"),
            up_to: lower.contains("up to"),
            count: 1,
        });
        effects.push(EffectIr::Destroy {
            filter,
            can_regenerate: !lower.contains("can't be regenerated"),
        });
    }
    if lower.contains("exile all") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::Permanent);
        effects.push(EffectIr::ExileAll { filter });
    } else if lower.contains("exile target") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::Permanent);
        targets.push(TargetIr {
            filter: filter.clone(),
            optional: lower.contains("may exile"),
            up_to: lower.contains("up to"),
            count: 1,
        });
        effects.push(EffectIr::Exile { filter });
    }
    if lower.contains("return target") && lower.contains("owner's hand") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::NonlandPermanent);
        targets.push(TargetIr {
            filter: filter.clone(),
            optional: false,
            up_to: lower.contains("up to"),
            count: 1,
        });
        effects.push(EffectIr::Bounce {
            filter,
            overload_all: lower.contains("overload"),
        });
    } else if lower.contains("return") && lower.contains("from your graveyard") {
        let filter = parse_filter(&lower).unwrap_or(FilterIr::Permanent);
        effects.push(EffectIr::ReturnFromGraveyard { filter });
    }
    if lower.contains("counter target") {
        let noncreature_only = lower.contains("noncreature spell");
        let filter = if noncreature_only {
            FilterIr::NoncreatureSpell
        } else {
            FilterIr::Spell
        };
        targets.push(TargetIr {
            filter,
            optional: false,
            up_to: false,
            count: 1,
        });
        effects.push(EffectIr::CounterSpell { noncreature_only });
    }
    if let Some(amount) = find_number_after(&lower, "deals ")
        && lower.contains("damage")
    {
        let tgt = if lower.contains("any target") {
            Some(FilterIr::AnyTarget)
        } else if lower.contains("target creature") {
            Some(FilterIr::Creature)
        } else if lower.contains("target player") || lower.contains("to you") {
            Some(FilterIr::Player)
        } else {
            None
        };
        if let Some(ref f) = tgt
            && lower.contains("target")
        {
            targets.push(TargetIr {
                filter: f.clone(),
                optional: false,
                up_to: false,
                count: 1,
            });
        }
        effects.push(EffectIr::DealDamage {
            amount,
            target: tgt,
        });
    }
    if lower.contains("draw") && lower.contains("card") {
        let count = find_number_after(&lower, "draw ").unwrap_or(1);
        effects.push(EffectIr::DrawCards {
            count,
            optional: lower.contains("may draw"),
        });
    }
    if let Some(count) = find_number_after(&lower, "scry ") {
        effects.push(EffectIr::Scry { count });
    }
    if let Some(count) = find_number_after(&lower, "surveil ") {
        effects.push(EffectIr::Surveil { count });
    }
    if let Some(count) = find_number_after(&lower, "mill ") {
        effects.push(EffectIr::Mill { count });
    }
    if lower.contains("add one mana of any color") || lower.contains("add one mana of any type") {
        effects.push(EffectIr::AddAnyColorMana {
            count: 1,
            commander_identity: lower.contains("commander"),
        });
    } else if let Some(add_pos) = lower.find("add ") {
        let mana = parse_mana_braces(&clause[add_pos..]);
        if !mana.is_empty() {
            effects.push(EffectIr::AddMana { symbols: mana });
        }
    }
    if (lower.contains("search your library for") || lower.contains("search their library for"))
        && lower.contains("land")
    {
        let basic_only = lower.contains("basic land");
        let count = if lower.contains("two basic land") || lower.contains("up to two") {
            2
        } else {
            1
        };
        effects.push(EffectIr::SearchLandRamp {
            basic_only,
            count,
            tapped: lower.contains("tapped"),
            to_hand_extra: lower.contains("into your hand"),
        });
    }
    if lower.contains("gain") && lower.contains("life") {
        let amount =
            find_number_after(&lower, "gains ").or_else(|| find_number_after(&lower, "gain "));
        effects.push(EffectIr::GainLife {
            amount,
            controller_of_target: lower.contains("its controller"),
        });
    }
    if let Some(amount) =
        find_number_after(&lower, "lose ").or_else(|| find_number_after(&lower, "pay "))
        && lower.contains("life")
    {
        effects.push(EffectIr::LoseLife { amount });
    }
    if (lower.contains("create ") || lower.contains("creates ")) && lower.contains("token") {
        let count = find_number_after(&lower, "create ")
            .or_else(|| find_number_after(&lower, "creates "))
            .unwrap_or(1);
        let name = if lower.contains("treasure") {
            "Treasure".to_owned()
        } else if lower.contains("beast") {
            "Beast".to_owned()
        } else if lower.contains("elephant") {
            "Elephant".to_owned()
        } else if lower.contains("bird") {
            "Bird".to_owned()
        } else if lower.contains("soldier") {
            "Soldier".to_owned()
        } else {
            "Token".to_owned()
        };
        effects.push(EffectIr::CreateToken { name, count });
    }
    if let Some((power_delta, toughness_delta)) = parse_pt_mod(&lower)
        && (contains_word(&lower, "get") || contains_word(&lower, "gets"))
    {
        effects.push(EffectIr::ModifyPt {
            power_delta,
            toughness_delta,
            anthem: lower.contains("creatures you control get"),
        });
    }
    if lower.contains("counter on ") || lower.contains("counters on ") {
        let count = find_number_after(&lower, "put ").unwrap_or(1);
        let label = if lower.contains("+1/+1") {
            "+1/+1".to_owned()
        } else if lower.contains("shield") {
            "shield".to_owned()
        } else {
            "counter".to_owned()
        };
        effects.push(EffectIr::AddCounters { label, count });
    }
    if lower.contains("untap ") {
        effects.push(EffectIr::UntapPermanent);
    } else if lower.contains("tap target") {
        effects.push(EffectIr::TapPermanent);
    }
    if lower.contains("fights ") || lower.contains("fight ") {
        effects.push(EffectIr::Fight);
    }

    // Wrap optional tax clause ("unless that player pays {N}" / "may pay {N}").
    if (lower.contains("unless that player pays") || lower.contains("may pay {"))
        && let Some(pay_idx) = lower.find("pay")
        && let Some(first_mana) = parse_mana_braces(&clause[pay_idx..]).into_iter().next()
        && let Some(inner) = effects.pop()
    {
        effects.push(EffectIr::TaxOrEffect {
            tax_mana: first_mana,
            effect: Box::new(inner),
        });
    }

    (effects, targets)
}

fn detect_trigger_event(lower: &str) -> Option<TriggerEventIr> {
    if lower.starts_with("landfall") {
        Some(TriggerEventIr::Landfall)
    } else if lower.contains("enters the battlefield") || lower.contains("enters,") {
        Some(TriggerEventIr::EntersBattlefield)
    } else if lower.contains("leaves the battlefield") {
        Some(TriggerEventIr::LeavesBattlefield)
    } else if lower.contains(" dies") {
        Some(TriggerEventIr::Dies)
    } else if lower.contains("attacks") || lower.contains("you attack") {
        Some(TriggerEventIr::Attacks)
    } else if lower.contains("blocks") {
        Some(TriggerEventIr::Blocks)
    } else if lower.contains("deals combat damage") {
        Some(TriggerEventIr::DealsCombatDamage)
    } else if lower.contains("beginning of your upkeep")
        || lower.contains("beginning of each upkeep")
    {
        Some(TriggerEventIr::BeginningOfUpkeep)
    } else if lower.contains("beginning of your end step") || lower.contains("each end step") {
        Some(TriggerEventIr::BeginningOfEndStep)
    } else if lower.contains("draw step") {
        Some(TriggerEventIr::BeginningOfDrawStep)
    } else if lower.contains("opponent draws") {
        Some(TriggerEventIr::CardDrawnByOpponent)
    } else if lower.contains("opponent casts") {
        Some(TriggerEventIr::SpellCastByOpponent)
    } else if lower.contains("you cast") {
        Some(TriggerEventIr::SpellCastByController)
    } else {
        None
    }
}

fn parse_cost_ir(cost_str: &str) -> CostIr {
    let lower = cost_str.to_ascii_lowercase();
    let mana_symbols = parse_mana_braces(cost_str);
    let tap = mana_symbols.iter().any(|s| s == "T");
    let untap = mana_symbols.iter().any(|s| s == "Q");
    let pay_life = if lower.contains("life") {
        find_number_after(&lower, "pay ").unwrap_or(0)
    } else {
        0
    };
    let discard_cards = if lower.contains("discard") {
        find_number_after(&lower, "discard ").unwrap_or(1)
    } else {
        0
    };
    let sacrifice_clause = lower
        .find("sacrifice ")
        .map(|idx| cost_str[idx..].trim().to_owned());
    CostIr {
        mana_symbols,
        tap,
        untap,
        sacrifice_clause,
        pay_life,
        discard_cards,
    }
}

/// Compiles Oracle text deterministically offline into a typed [`CardEffectIrReport`].
#[must_use]
pub fn compile_oracle_text_to_ir(oracle_text: &str) -> CardEffectIrReport {
    let bounded = if oracle_text.len() > MAX_EFFECT_IR_ORACLE_BYTES {
        let mut end = MAX_EFFECT_IR_ORACLE_BYTES;
        while end > 0 && !oracle_text.is_char_boundary(end) {
            end -= 1;
        }
        &oracle_text[..end]
    } else {
        oracle_text
    };
    let clean = sanitize_ascii(bounded);
    let clauses = split_oracle_clauses(&clean);

    let mut ir = CardEffectIr::default();
    let mut parsed_clauses = 0usize;
    let mut unparsed_clauses = Vec::new();
    let mut pending_modal_idx: Option<usize> = None;

    for clause in &clauses {
        let lower = clause.to_ascii_lowercase();

        // Modal bullet continuation line.
        if let Some(modal_idx) = pending_modal_idx
            && (clause.starts_with("* ") || clause.starts_with("- "))
        {
            let body = clause[2..].trim();
            let (effects, targets) = extract_effects_from_text(body);
            if !effects.is_empty() {
                ir.modals[modal_idx].modes.push(effects);
                ir.targets.extend(targets);
                parsed_clauses += 1;
            } else {
                unparsed_clauses.push(clause.clone());
            }
            continue;
        }

        // Modal header ("Choose one --", "Choose two --", "Choose one or more --").
        if lower.starts_with("choose ") {
            let choose_count = if lower.contains("two") { 2 } else { 1 };
            ir.modals.push(ModalIr {
                choose_count,
                modes: Vec::new(),
                raw_clause: clause.clone(),
            });
            pending_modal_idx = Some(ir.modals.len() - 1);
            parsed_clauses += 1;
            continue;
        }
        pending_modal_idx = None;

        // Pure keyword line(s).
        let kws = extract_keywords_from_clause(clause);
        if !kws.is_empty() {
            ir.keywords.extend(kws);
            parsed_clauses += 1;
            continue;
        }

        // Replacement effect.
        if (lower.starts_with("if ") && lower.contains(" would ") && lower.contains(" instead"))
            || ((lower.contains("enters the battlefield tapped")
                || lower.contains("enters tapped"))
                && !lower.contains("search"))
        {
            ir.replacements.push(ReplacementIr {
                event: if lower.contains("would") {
                    "would_event".to_owned()
                } else {
                    "enters_battlefield".to_owned()
                },
                replacement: clause.clone(),
                raw_clause: clause.clone(),
            });
            parsed_clauses += 1;
            continue;
        }

        // Triggered ability.
        if (lower.starts_with("when ")
            || lower.starts_with("whenever ")
            || lower.starts_with("at the beginning of")
            || lower.starts_with("landfall"))
            && let Some(event) = detect_trigger_event(&lower)
        {
            let intervening_if = clause
                .split_once(", if ")
                .and_then(|(_, rest)| rest.split_once(',').map(|(cond, _)| cond.trim().to_owned()));
            let (effects, targets) = extract_effects_from_text(clause);
            ir.targets.extend(targets);
            ir.triggers.push(TriggerIr {
                event,
                intervening_if,
                effects,
                raw_clause: clause.clone(),
            });
            parsed_clauses += 1;
            continue;
        }

        // Activated ability ("Cost: Effect").
        if let Some((cost_part, effect_part)) = clause.split_once(':')
            && (cost_part.contains('{')
                || cost_part.to_ascii_lowercase().contains("sacrifice")
                || cost_part.to_ascii_lowercase().contains("pay "))
        {
            let cost = parse_cost_ir(cost_part);
            let (effects, targets) = extract_effects_from_text(effect_part);
            let is_mana_ability = targets.is_empty()
                && effects.iter().any(|e| {
                    matches!(
                        e,
                        EffectIr::AddMana { .. } | EffectIr::AddAnyColorMana { .. }
                    )
                });
            ir.targets.extend(targets);
            ir.activated.push(ActivatedIr {
                cost,
                effects,
                is_mana_ability,
                raw_clause: clause.clone(),
            });
            parsed_clauses += 1;
            continue;
        }

        // Static abilities.
        if lower.contains("can't be regenerated")
            || lower.contains("can't be countered")
            || lower.contains("no maximum hand size")
            || lower.contains("costs {") && lower.contains("less")
            || lower.contains("creatures can't attack you unless")
            || lower.contains("creatures you control get ")
            || lower.contains("creatures you control have ")
            || lower.contains("has hexproof")
            || lower.contains("has flying")
        {
            let kind = if lower.contains("costs {") {
                "cost_reduction"
            } else if lower.contains("no maximum hand size") {
                "hand_size"
            } else if lower.contains("can't attack you unless") {
                "attack_tax"
            } else if lower.contains("can't be countered") {
                "uncounterable"
            } else if lower.contains("can't be regenerated") {
                "no_regeneration"
            } else {
                "continuous_modifier"
            };
            ir.statics.push(StaticIr {
                kind: kind.to_owned(),
                filter: parse_filter(&lower),
                text: clause.clone(),
            });
            parsed_clauses += 1;
            continue;
        }

        // Standalone keyword clause such as "Overload {6}{U}.".
        let trimmed_clause = clause.trim_end_matches('.');
        let solo_kws = extract_keywords_from_clause(trimmed_clause);
        if !solo_kws.is_empty() {
            ir.keywords.extend(solo_kws);
            parsed_clauses += 1;
            continue;
        }

        // Regular spell or effect clause.
        let (effects, targets) = extract_effects_from_text(clause);
        if !effects.is_empty() {
            ir.targets.extend(targets);
            ir.spell_effects.extend(effects);
            parsed_clauses += 1;
        } else {
            unparsed_clauses.push(clause.clone());
        }
    }

    let total_clauses = clauses.len();
    let coverage_bps = parsed_clauses
        .saturating_mul(10_000)
        .checked_div(total_clauses)
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(10_000);

    CardEffectIrReport {
        ir,
        total_clauses,
        parsed_clauses,
        unparsed_clauses,
        coverage_bps,
    }
}

/// Compiles all cards in [`expanded_commander_staple_pack`] into IR and reports
/// aggregate clause coverage without panicking.
#[must_use]
pub fn compile_expanded_staple_pack_ir() -> StaplePackIrSummary {
    let registry = expanded_commander_staple_pack();
    let mut entries = Vec::with_capacity(registry.len());
    let mut total_clauses = 0usize;
    let mut parsed_clauses = 0usize;
    let mut fully_parsed_cards = 0usize;

    for card in registry.all() {
        let report = compile_oracle_text_to_ir(&card.oracle_text);
        total_clauses = total_clauses.saturating_add(report.total_clauses);
        parsed_clauses = parsed_clauses.saturating_add(report.parsed_clauses);
        if report.unparsed_clauses.is_empty() {
            fully_parsed_cards += 1;
        }
        entries.push(CardIrSummaryEntry {
            name: card.name.clone(),
            total_clauses: report.total_clauses,
            parsed_clauses: report.parsed_clauses,
            coverage_bps: report.coverage_bps,
            unparsed_clauses: report.unparsed_clauses,
        });
    }

    let coverage_bps = parsed_clauses
        .saturating_mul(10_000)
        .checked_div(total_clauses)
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(10_000);

    StaplePackIrSummary {
        card_count: entries.len(),
        fully_parsed_cards,
        total_clauses,
        parsed_clauses,
        coverage_bps,
        entries,
    }
}
