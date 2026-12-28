//! G146 E2E coverage for `ef-mtg-cards`: malformed/oversize mana token
//! rejection and clean mana cost parsing.

#![forbid(unsafe_code)]

use ef_mtg_cards::parse_mana_cost;

#[test]
fn card_mana_cost_parser_rejects_oversize_and_malformed_tokens() {
    assert!(parse_mana_cost("Valid", "{2}{U}{U}").is_ok());
    assert!(parse_mana_cost("Unclosed", "{2{U}").is_err());
    assert!(parse_mana_cost("Empty", "{}").is_err());
    let oversized = format!("{{{}}}", "W".repeat(64));
    assert!(parse_mana_cost("Oversized", &oversized).is_err());
    let at_cap = "{W}".repeat(64);
    assert!(parse_mana_cost("AtCap", &at_cap).is_ok());
    let too_many = "{W}".repeat(65);
    assert!(parse_mana_cost("TooMany", &too_many).is_err());
}
