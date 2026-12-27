//! Typed error surface for offline Commander decklist harvesting and validation.

use thiserror::Error;

/// Errors returned while parsing, normalizing, validating, or linking Commander decklists.
#[derive(Debug, Error)]
pub enum HarvesterError {
    /// Input JSON failed to deserialize or violated structural expectations.
    #[error("JSON parse error from {source_site}: {source}")]
    Json {
        /// Upstream format identifier (`moxfield`, `archidekt`, `edhrec`, `commander_spellbook`).
        source_site: &'static str,
        /// Underlying `serde_json` error.
        #[source]
        source: serde_json::Error,
    },
    /// Required field or envelope was absent or malformed.
    #[error("malformed {source_site} payload: {reason}")]
    MalformedPayload {
        /// Upstream format identifier.
        source_site: &'static str,
        /// Human-readable diagnostic.
        reason: String,
    },
    /// Decklist plain-text delegation to `ef-mtg-deckbuilder` failed.
    #[error("decklist parse error from {source_site}: {reason}")]
    DecklistParse {
        /// Upstream format identifier.
        source_site: &'static str,
        /// Human-readable parse failure.
        reason: String,
    },
    /// Deck did not contain at least one designated commander.
    #[error("deck `{source_id}` from {source_site} has no commander")]
    MissingCommander {
        /// Upstream format identifier.
        source_site: String,
        /// Upstream deck identifier.
        source_id: String,
    },
    /// Deck contained more than two cards in the command zone.
    #[error("deck `{source_id}` from {source_site} has {actual} commanders (max 2)")]
    TooManyCommanders {
        /// Upstream format identifier.
        source_site: String,
        /// Upstream deck identifier.
        source_id: String,
        /// Actual commander + partner count.
        actual: usize,
    },
    /// Total card count (commanders + partners + main deck) did not equal 100.
    #[error("deck `{source_id}` from {source_site} has {actual} cards (expected {expected})")]
    InvalidDeckSize {
        /// Upstream format identifier.
        source_site: String,
        /// Upstream deck identifier.
        source_id: String,
        /// Required Commander total (100).
        expected: usize,
        /// Actual total card count.
        actual: usize,
    },
    /// Non-basic, non-unlimited card appeared more than once.
    #[error("singleton violation in deck `{source_id}`: `{card_name}` has {actual_copies} copies")]
    SingletonViolation {
        /// Upstream deck identifier.
        source_id: String,
        /// Offending card name.
        card_name: String,
        /// Total copies found across all deck zones.
        actual_copies: u32,
    },
    /// Card contained color identity pips outside the combined commander identity.
    #[error(
        "color identity violation in deck `{source_id}`: `{card_name}` ({card_identity}) is outside commander identity ({commander_identity})"
    )]
    ColorIdentityViolation {
        /// Upstream deck identifier.
        source_id: String,
        /// Offending card name.
        card_name: String,
        /// Card's normalized WUBRG color identity string.
        card_identity: String,
        /// Combined commander WUBRG color identity string.
        commander_identity: String,
    },
    /// Card quantity was zero or invalid.
    #[error("invalid quantity {quantity} for card `{card_name}` in {source_site}")]
    InvalidQuantity {
        /// Upstream format identifier.
        source_site: &'static str,
        /// Card name.
        card_name: String,
        /// Invalid quantity encountered.
        quantity: u32,
    },
    /// Unknown color symbol encountered while normalizing color identity.
    #[error("invalid color identity symbol `{symbol}` in {source_site}")]
    InvalidColorSymbol {
        /// Upstream format identifier.
        source_site: &'static str,
        /// Unrecognized symbol string.
        symbol: String,
    },
}

impl HarvesterError {
    /// Returns an ASCII-safe diagnostic string suitable for Bevy UI rendering.
    #[must_use]
    pub fn display_message(&self) -> String {
        ef_mtg_deckbuilder::ascii_safe_display_text(&self.to_string()).into_owned()
    }
}
