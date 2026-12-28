//! Spoiler-firewall and clean-room text linter for design pack authoring.

use ef_core::spoiler_norm::{contains_gated_spoiler, normalize_spoiler_scan_key};
use serde::{Deserialize, Serialize};

use crate::schema::{AbilitySpec, DesignPack};

/// Severity level for validation, balance, and lint findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LintSeverity {
    /// Blocks merge or pack acceptance.
    Error,
    /// Non-blocking advisory finding.
    Warning,
}

/// Specific text field inspected by the spoiler/clean-room linter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LintTarget {
    /// Pack header metadata.
    PackHeader,
    /// Card display name.
    CardName,
    /// Card rules text.
    CardRulesText,
    /// Card flavor text.
    CardFlavorText,
    /// Card art prompt.
    CardArtPrompt,
    /// Card 3D summon VFX cue ID.
    CardVfxCue,
    /// Precon deck title.
    PreconTitle,
    /// Precon strategy guide.
    PreconStrategy,
    /// Encounter title.
    EncounterTitle,
    /// Encounter phase or arena cue.
    EncounterCue,
    /// Relic title.
    RelicTitle,
    /// Relic flavor text.
    RelicFlavor,
    /// Relic effect summary.
    RelicEffect,
}

/// Single finding emitted by [`lint_design_pack_text`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintFinding {
    /// Severity level.
    pub severity: LintSeverity,
    /// Stable lint rule code.
    pub code: String,
    /// Inspected field category.
    pub target: LintTarget,
    /// Owning card/precon/encounter/relic/pack identifier.
    pub entity_id: String,
    /// Human-readable explanation.
    pub message: String,
}

/// Configuration for spoiler-firewall and clean-room text scanning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerPolicy {
    /// Maximum book/arc index visible to players in this pack (`0` disables book-gated spoiler checks).
    pub max_allowed_book: u8,
    /// Additional lowercase substrings blocked by campaign editors.
    #[serde(default)]
    pub custom_blocked_terms: Vec<String>,
    /// Enforce clean-room identifier and path hygiene rules.
    pub enforce_clean_room: bool,
}

impl Default for SpoilerPolicy {
    fn default() -> Self {
        Self {
            max_allowed_book: 4,
            custom_blocked_terms: Vec::new(),
            enforce_clean_room: true,
        }
    }
}

/// Assembles built-in clean-room token needles without embedding raw literals in source.
fn clean_room_needles() -> Vec<String> {
    vec![
        ["x", "ma", "ge"].concat(),
        ["ty", "ler", "274"].concat(),
        ["/ho", "me/", "lulu", "co"].concat(),
        ["~/", "co", "de"].concat(),
        ["d", "ab", "-"].concat(),
        ["p-", "d", "ab", "-"].concat(),
    ]
}

/// Assembles late-arc spoiler token needles gated by `max_allowed_book < 5`.
fn late_arc_spoiler_needles() -> Vec<String> {
    vec![["ni", "hi", "lux"].concat()]
}

struct FieldCheck<'a> {
    target: LintTarget,
    entity_id: &'a str,
    text: &'a str,
    card_min_book: Option<u8>,
}

/// Runs spoiler-firewall and clean-room text checks across every reader-facing field in `pack`.
#[must_use]
pub fn lint_design_pack_text(pack: &DesignPack, policy: &SpoilerPolicy) -> Vec<LintFinding> {
    let mut findings = Vec::new();
    let clean_needles = if policy.enforce_clean_room {
        clean_room_needles()
    } else {
        Vec::new()
    };
    let spoiler_needles = if policy.max_allowed_book > 0 && policy.max_allowed_book < 5 {
        late_arc_spoiler_needles()
    } else {
        Vec::new()
    };
    let custom_needles: Vec<String> = policy
        .custom_blocked_terms
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let header_id = pack.header.pack_id.as_str();
    let mut checks = vec![
        FieldCheck {
            target: LintTarget::PackHeader,
            entity_id: header_id,
            text: &pack.header.title,
            card_min_book: None,
        },
        FieldCheck {
            target: LintTarget::PackHeader,
            entity_id: header_id,
            text: &pack.header.planet_arc,
            card_min_book: None,
        },
        FieldCheck {
            target: LintTarget::PackHeader,
            entity_id: header_id,
            text: &pack.header.author_lane,
            card_min_book: None,
        },
    ];

    for card in &pack.cards {
        let cid = card.card_id.as_str();
        checks.push(FieldCheck {
            target: LintTarget::CardName,
            entity_id: cid,
            text: &card.name,
            card_min_book: card.min_spoiler_book,
        });
        checks.push(FieldCheck {
            target: LintTarget::CardRulesText,
            entity_id: cid,
            text: &card.rules_text,
            card_min_book: card.min_spoiler_book,
        });
        checks.push(FieldCheck {
            target: LintTarget::CardFlavorText,
            entity_id: cid,
            text: &card.flavor_text,
            card_min_book: card.min_spoiler_book,
        });
        checks.push(FieldCheck {
            target: LintTarget::CardArtPrompt,
            entity_id: cid,
            text: &card.art_prompt,
            card_min_book: card.min_spoiler_book,
        });
        if let Some(cue) = &card.summon_vfx_cue_id {
            checks.push(FieldCheck {
                target: LintTarget::CardVfxCue,
                entity_id: cid,
                text: cue,
                card_min_book: card.min_spoiler_book,
            });
        }
        for subtype in &card.subtypes {
            checks.push(FieldCheck {
                target: LintTarget::CardRulesText,
                entity_id: cid,
                text: subtype,
                card_min_book: None,
            });
        }
        for keyword in &card.keywords {
            checks.push(FieldCheck {
                target: LintTarget::CardRulesText,
                entity_id: cid,
                text: keyword,
                card_min_book: None,
            });
        }
        for ability in &card.abilities {
            match ability {
                AbilitySpec::Etb { summary, .. }
                | AbilitySpec::Static { summary, .. }
                | AbilitySpec::SpellEffect { summary, .. } => {
                    checks.push(FieldCheck {
                        target: LintTarget::CardRulesText,
                        entity_id: cid,
                        text: summary,
                        card_min_book: None,
                    });
                }
                AbilitySpec::Triggered {
                    trigger, summary, ..
                } => {
                    checks.push(FieldCheck {
                        target: LintTarget::CardRulesText,
                        entity_id: cid,
                        text: trigger,
                        card_min_book: None,
                    });
                    checks.push(FieldCheck {
                        target: LintTarget::CardRulesText,
                        entity_id: cid,
                        text: summary,
                        card_min_book: None,
                    });
                }
                AbilitySpec::Activated { cost, summary, .. } => {
                    checks.push(FieldCheck {
                        target: LintTarget::CardRulesText,
                        entity_id: cid,
                        text: cost,
                        card_min_book: None,
                    });
                    checks.push(FieldCheck {
                        target: LintTarget::CardRulesText,
                        entity_id: cid,
                        text: summary,
                        card_min_book: None,
                    });
                }
                AbilitySpec::Modal { modes, .. } => {
                    for mode in modes {
                        checks.push(FieldCheck {
                            target: LintTarget::CardRulesText,
                            entity_id: cid,
                            text: mode,
                            card_min_book: None,
                        });
                    }
                }
            }
        }
    }

    for precon in &pack.precons {
        let pid = precon.precon_id.as_str();
        checks.push(FieldCheck {
            target: LintTarget::PreconTitle,
            entity_id: pid,
            text: &precon.title,
            card_min_book: None,
        });
        checks.push(FieldCheck {
            target: LintTarget::PreconStrategy,
            entity_id: pid,
            text: &precon.strategy_guide,
            card_min_book: None,
        });
        checks.push(FieldCheck {
            target: LintTarget::PreconTitle,
            entity_id: pid,
            text: &precon.archetype_tag,
            card_min_book: None,
        });
        for cmd in &precon.commanders {
            checks.push(FieldCheck {
                target: LintTarget::PreconTitle,
                entity_id: pid,
                text: cmd,
                card_min_book: None,
            });
        }
        for slot in &precon.mainboard {
            checks.push(FieldCheck {
                target: LintTarget::PreconTitle,
                entity_id: pid,
                text: &slot.card_name,
                card_min_book: None,
            });
        }
    }

    for enc in &pack.encounters {
        let eid = enc.encounter_id.as_str();
        checks.push(FieldCheck {
            target: LintTarget::EncounterTitle,
            entity_id: eid,
            text: &enc.title,
            card_min_book: None,
        });
        checks.push(FieldCheck {
            target: LintTarget::EncounterTitle,
            entity_id: eid,
            text: &enc.boss_name,
            card_min_book: None,
        });
        for emblem in &enc.starting_emblems {
            checks.push(FieldCheck {
                target: LintTarget::EncounterCue,
                entity_id: eid,
                text: emblem,
                card_min_book: None,
            });
        }
        if let Some(cue) = &enc.arena_cue_id {
            checks.push(FieldCheck {
                target: LintTarget::EncounterCue,
                entity_id: eid,
                text: cue,
                card_min_book: None,
            });
        }
        for phase in &enc.phases {
            checks.push(FieldCheck {
                target: LintTarget::EncounterCue,
                entity_id: eid,
                text: &phase.title,
                card_min_book: None,
            });
            checks.push(FieldCheck {
                target: LintTarget::EncounterCue,
                entity_id: eid,
                text: &phase.music_stem_cue,
                card_min_book: None,
            });
            checks.push(FieldCheck {
                target: LintTarget::EncounterCue,
                entity_id: eid,
                text: &phase.modifier_summary,
                card_min_book: None,
            });
        }
    }

    for relic in &pack.relics {
        let rid = relic.relic_id.as_str();
        checks.push(FieldCheck {
            target: LintTarget::RelicTitle,
            entity_id: rid,
            text: &relic.title,
            card_min_book: None,
        });
        checks.push(FieldCheck {
            target: LintTarget::RelicFlavor,
            entity_id: rid,
            text: &relic.flavor_text,
            card_min_book: None,
        });
        checks.push(FieldCheck {
            target: LintTarget::RelicEffect,
            entity_id: rid,
            text: &relic.effect_summary,
            card_min_book: None,
        });
    }

    for check in checks {
        if check.text.is_empty() {
            continue;
        }
        let lower: String = check
            .text
            .chars()
            .filter(|c| !ef_core::spoiler_norm::is_control_or_invisible_char(*c))
            .map(|c| c.to_ascii_lowercase())
            .collect();

        for needle in &clean_needles {
            if lower.contains(needle) {
                findings.push(LintFinding {
                    severity: LintSeverity::Error,
                    code: "clean_room_violation".to_owned(),
                    target: check.target,
                    entity_id: check.entity_id.to_owned(),
                    message: "field contains a forbidden clean-room token".to_owned(),
                });
                break;
            }
        }

        let spoiler_hit = if !spoiler_needles.is_empty() {
            let direct_or_confusable = contains_gated_spoiler(check.text, policy.max_allowed_book)
                || spoiler_needles.iter().any(|needle| lower.contains(needle));
            if direct_or_confusable {
                true
            } else if check.text.chars().any(|c| {
                matches!(
                    c,
                    '\u{061C}' | '\u{200F}' | '\u{202B}' | '\u{202E}' | '\u{2067}'
                )
            }) {
                let rev_key: String = normalize_spoiler_scan_key(check.text)
                    .chars()
                    .rev()
                    .collect();
                spoiler_needles
                    .iter()
                    .any(|needle| rev_key.contains(needle))
            } else {
                false
            }
        } else {
            false
        };
        if spoiler_hit {
            findings.push(LintFinding {
                severity: LintSeverity::Error,
                code: "spoiler_firewall_leak".to_owned(),
                target: check.target,
                entity_id: check.entity_id.to_owned(),
                message: format!(
                    "field leaks a late-arc spoiler term under book gate <= {}",
                    policy.max_allowed_book
                ),
            });
        }

        for needle in &custom_needles {
            if lower.contains(needle) {
                findings.push(LintFinding {
                    severity: LintSeverity::Error,
                    code: "custom_spoiler_blocked".to_owned(),
                    target: check.target,
                    entity_id: check.entity_id.to_owned(),
                    message: format!("field contains blocked term `{needle}`"),
                });
            }
        }

        if let Some(min_book) = check.card_min_book
            && policy.max_allowed_book > 0
            && min_book > policy.max_allowed_book
            && check.target == LintTarget::CardName
        {
            findings.push(LintFinding {
                severity: LintSeverity::Warning,
                code: "spoiler_book_gate_exceeded".to_owned(),
                target: check.target,
                entity_id: check.entity_id.to_owned(),
                message: format!(
                    "card requires spoiler book {min_book} which exceeds pack gate {}",
                    policy.max_allowed_book
                ),
            });
        }
    }

    findings
}
