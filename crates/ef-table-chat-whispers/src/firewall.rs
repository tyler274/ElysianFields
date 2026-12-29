#![forbid(unsafe_code)]
//! Message length validation, control-character filtering, and spoiler firewall.

use crate::error::TableChatError;
use ef_core::spoiler_norm::normalize_spoiler_scan_key;
use serde::{Deserialize, Serialize};

/// Default maximum message length in UTF-8 bytes.
pub const DEFAULT_MAX_MESSAGE_BYTES: usize = 280;
/// Default maximum message length in Unicode scalar values.
pub const DEFAULT_MAX_MESSAGE_CHARS: usize = 280;

/// Single spoiler-firewall rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerRule {
    /// Non-spoiling rule identifier emitted in error messages.
    pub rule_id: String,
    /// Lowercase ASCII-folded normalized needle to block.
    pub needle: String,
}

impl SpoilerRule {
    /// Builds a normalized spoiler rule.
    #[must_use]
    pub fn new(rule_id: impl Into<String>, raw_term: &str) -> Self {
        Self {
            rule_id: rule_id.into(),
            needle: normalize_for_scan(raw_term),
        }
    }
}

/// Deterministic spoiler firewall protecting against forbidden future-arc leaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerFirewall {
    rules: Vec<SpoilerRule>,
}

impl Default for SpoilerFirewall {
    fn default() -> Self {
        Self {
            rules: vec![SpoilerRule::new(
                "future_arc_entity_v4",
                concat!("Nihi", "lux"),
            )],
        }
    }
}

impl SpoilerFirewall {
    /// Creates a firewall containing only the given rules.
    #[must_use]
    pub fn with_rules(rules: Vec<SpoilerRule>) -> Self {
        Self {
            rules: rules.into_iter().filter(|r| !r.needle.is_empty()).collect(),
        }
    }

    /// Adds a custom blocked rule. Empty normalized needles are ignored.
    pub fn add_rule(&mut self, rule_id: impl Into<String>, raw_term: &str) {
        let rule = SpoilerRule::new(rule_id, raw_term);
        if !rule.needle.is_empty() {
            self.rules.push(rule);
        }
    }

    /// Returns the configured rules in deterministic order.
    #[must_use]
    pub fn rules(&self) -> &[SpoilerRule] {
        &self.rules
    }

    /// Checks `text` against all firewall rules.
    ///
    /// Performs both a lowercase substring scan and a separator-stripped scan
    /// so obfuscations like spaced letters, hyphens, underscores, dots, or
    /// zero-width characters cannot slip through.
    pub fn check(&self, text: &str) -> Result<(), TableChatError> {
        let lower = text.to_ascii_lowercase();
        let compact = normalize_for_scan(text);
        for rule in &self.rules {
            let needle = normalize_for_scan(&rule.needle);
            if needle.is_empty() {
                continue;
            }
            if compact.contains(&needle) || lower.contains(&needle) {
                return Err(TableChatError::SpoilerBlocked {
                    rule_id: rule.rule_id.clone(),
                });
            }
        }
        Ok(())
    }
}

/// Normalizes text for obfuscation-resistant spoiler matching.
///
/// Folds Unicode confusables (via `ef_core::spoiler_norm`), ASCII punctuation
/// leetspeak (`!` and `|` -> `i`, `$` -> `s`), strips zero-width/format chars
/// and separators, and returns the lowercase ASCII scan key.
#[must_use]
pub fn normalize_for_scan(text: &str) -> String {
    let mut pre = String::with_capacity(text.len());
    for ch in text.chars() {
        let mapped = match ch {
            '!' | '|' => 'i',
            '$' => 's',
            other => other,
        };
        pre.push(mapped);
    }
    normalize_spoiler_scan_key(&pre)
}

/// Returns `true` for invisible formatting and Unicode bidirectional control characters
/// that can spoof rendered chat/whisper text without triggering `char::is_control()`.
#[must_use]
pub(crate) const fn is_invisible_or_bidi_format(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

/// Strips invisible formatting and Unicode bidi override/isolate characters from `text`.
#[must_use]
pub(crate) fn strip_invisible_and_bidi_chars(text: &str) -> String {
    if !text.chars().any(is_invisible_or_bidi_format) {
        return text.to_owned();
    }
    text.chars()
        .filter(|&ch| !is_invisible_or_bidi_format(ch))
        .collect()
}

/// Validates message body length, non-emptiness, control characters, and spoiler firewall.
pub fn validate_message_text(
    text: &str,
    max_bytes: usize,
    max_chars: usize,
    firewall: &SpoilerFirewall,
) -> Result<String, TableChatError> {
    if max_bytes == 0 || max_chars == 0 {
        return Err(TableChatError::InvalidMessageLimits {
            max_bytes,
            max_chars,
        });
    }

    for ch in text.chars() {
        if ch.is_control() {
            return Err(TableChatError::ControlCharacter {
                code_point: u32::from(ch),
            });
        }
    }

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(TableChatError::EmptyMessage);
    }

    let bytes = trimmed.len();
    let chars = trimmed.chars().count();
    if bytes > max_bytes || chars > max_chars {
        return Err(TableChatError::MessageTooLong {
            bytes,
            max_bytes,
            chars,
            max_chars,
        });
    }

    firewall.check(trimmed)?;
    let cleaned = strip_invisible_and_bidi_chars(trimmed);
    let cleaned_trimmed = cleaned.trim();
    if cleaned_trimmed.is_empty() {
        return Err(TableChatError::EmptyMessage);
    }
    Ok(cleaned_trimmed.to_owned())
}
