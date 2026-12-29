#![forbid(unsafe_code)]

use ef_table_chat_whispers::{
    MAX_CHAT_JSON_BYTES, ProjectedFeed, QuickCallout, RateLimitConfig, SpoilerFirewall,
    TableChatError, TableChatLog, TokenBucket,
};

#[test]
fn spoiler_firewall_blocks_confusables_and_leetspeak_obfuscations() {
    let fw = SpoilerFirewall::default();
    let gated = concat!("nihi", "lux");

    // ASCII separators and mixed case.
    assert!(matches!(
        fw.check(&format!("{} {}!", "N-i", "h_i.l u x")),
        Err(TableChatError::SpoilerBlocked { .. })
    ));

    // Leetspeak substitutions (`!` -> `i`).
    let leet = concat!("n!h!", "lux");
    assert!(matches!(
        fw.check(leet),
        Err(TableChatError::SpoilerBlocked { .. })
    ));

    // Fullwidth Latin confusables.
    let fullwidth: String = gated
        .chars()
        .map(|c| char::from_u32(c as u32 + 0xFEE0).unwrap_or(c))
        .collect();
    assert!(matches!(
        fw.check(&fullwidth),
        Err(TableChatError::SpoilerBlocked { .. })
    ));

    // Clean tabletop banter stays allowed.
    assert!(fw.check("Do you pay the Rhystic Study tax?").is_ok());
}

#[test]
fn retry_after_ticks_returns_u64_max_instead_of_panicking_on_zero_refill() {
    let cfg = RateLimitConfig {
        capacity_tokens: 2,
        refill_tokens: 0,
        window_ticks: 10,
    };
    let empty_bucket = TokenBucket {
        tokens_scaled: 0,
        last_tick: 0,
    };
    assert_eq!(empty_bucket.retry_after_ticks(&cfg), u64::MAX);

    let full_bucket = TokenBucket {
        tokens_scaled: 10,
        last_tick: 0,
    };
    assert_eq!(full_bucket.retry_after_ticks(&cfg), 0);
}

#[test]
fn json_deserializers_reject_oversized_payloads_and_callouts_are_ascii() {
    let oversized = " ".repeat(MAX_CHAT_JSON_BYTES + 1);
    assert!(matches!(
        TableChatLog::from_json(&oversized),
        Err(TableChatError::Json(_))
    ));
    assert!(matches!(
        ProjectedFeed::from_json(&oversized),
        Err(TableChatError::Json(_))
    ));

    for callout in QuickCallout::ALL {
        assert!(callout.default_text().is_ascii());
    }
}
