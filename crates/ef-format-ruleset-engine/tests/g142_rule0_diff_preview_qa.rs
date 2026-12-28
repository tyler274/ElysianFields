//! Targeted regression tests for instant Rule-0 ban/unban/format-override
//! diff preview helpers.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, ForgedVariantPolicy, FormatId, LobbyRulesetOverride,
    RulesetError, StarterFloorDecision, apply_ruleset_override, builtin_ruleset,
    diff_effective_rulesets, preview_rule0_override_diff,
};

#[test]
fn preview_noop_override_reports_no_changes_and_stable_hash() {
    let base = builtin_ruleset(FormatId::Commander);
    let preview = preview_rule0_override_diff(&base, &LobbyRulesetOverride::none(), &[], false)
        .expect("empty override should preview cleanly");

    assert_eq!(preview.format_id, FormatId::Commander);
    assert!(!preview.hash_changed);
    assert_eq!(preview.base_ruleset_hash, preview.proposed_ruleset_hash);
    assert_eq!(
        preview.base_ruleset_hash_hex,
        preview.proposed_ruleset_hash_hex
    );
    assert_eq!(preview.base_ruleset_hash_hex.len(), 16);
    assert!(preview.added_bans.is_empty());
    assert!(preview.removed_bans.is_empty());
    assert!(preview.added_restrictions.is_empty());
    assert!(preview.removed_restrictions.is_empty());
    assert!(preview.starter_cards_newly_banned.is_empty());
    assert_eq!(
        preview.starter_floor_decision,
        StarterFloorDecision::LegalBaseFormat
    );
    assert_eq!(preview.summary_line, "no changes");
}

#[test]
fn preview_reports_ban_unban_restrict_policy_deltas_and_starter_floor() {
    let base = builtin_ruleset(FormatId::Commander);
    let base_banned_example = base
        .banned_cards
        .iter()
        .next()
        .cloned()
        .expect("commander base banlist is non-empty");

    let mut proposed = LobbyRulesetOverride {
        unbanned_cards: BTreeSet::from([base_banned_example.clone()]),
        house_banned_cards: BTreeSet::from(["Sol Ring".to_owned(), "Mana Vault".to_owned()]),
        house_restricted_cards: BTreeSet::from(["Cyclonic Rift".to_owned()]),
        starting_life_override: Some(30),
        decklist_visibility: Some(DecklistVisibility::Open),
        ante_mode: Some(AnteRulesetMode::EnabledUnanimousOnly),
        forged_variant_policy: Some(ForgedVariantPolicy::ForgedEnabled),
        custom_label: Some("Friday Casual Pod".to_owned()),
        ..LobbyRulesetOverride::none()
    };

    let preview =
        preview_rule0_override_diff(&base, &proposed, &["sol ring", "Command Tower"], false)
            .expect("valid override should preview cleanly");

    assert!(preview.hash_changed);
    assert_eq!(preview.added_bans, vec!["mana vault", "sol ring"]);
    assert_eq!(preview.removed_bans.len(), 1);
    assert_eq!(preview.added_restrictions, vec!["cyclonic rift"]);
    assert!(preview.removed_restrictions.is_empty());
    assert_eq!(preview.starting_life_before, 40);
    assert_eq!(preview.starting_life_after, 30);
    assert_eq!(preview.visibility_before, DecklistVisibility::Closed);
    assert_eq!(preview.visibility_after, DecklistVisibility::Open);
    assert_eq!(preview.ante_mode_before, AnteRulesetMode::Disabled);
    assert_eq!(
        preview.ante_mode_after,
        AnteRulesetMode::EnabledUnanimousOnly
    );
    assert_eq!(
        preview.forged_policy_before,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert_eq!(
        preview.forged_policy_after,
        ForgedVariantPolicy::ForgedEnabled
    );
    assert_eq!(preview.starter_cards_newly_banned, vec!["sol ring"]);
    assert_eq!(
        preview.starter_floor_decision,
        StarterFloorDecision::LegalStarterFloor
    );
    assert!(preview.summary_line.is_ascii());
    assert!(preview.summary_line.contains("bans +2/-1"));
    assert!(preview.summary_line.contains("restrict +1/-0"));
    assert!(preview.summary_line.contains("life 40->30"));
    assert!(preview.summary_line.contains("visibility closed->open"));
    assert!(preview.summary_line.contains("ante off->unanimous"));
    assert!(preview.summary_line.contains("forged normalized->enabled"));
    assert!(
        preview
            .summary_line
            .contains("starter_floor=legal_starter_floor")
    );

    // Explicit admin override flips starter floor decision to rejected.
    let blocked = preview_rule0_override_diff(&base, &proposed, &["Sol Ring"], true)
        .expect("override remains structurally valid");
    assert_eq!(
        blocked.starter_floor_decision,
        StarterFloorDecision::RejectedAdminOverride
    );
    assert!(
        blocked
            .summary_line
            .contains("starter_floor=rejected_admin_override")
    );

    // Invalid numeric override fails closed without producing a misleading preview.
    proposed.starting_life_override = Some(0);
    assert!(matches!(
        preview_rule0_override_diff(&base, &proposed, &[], false),
        Err(RulesetError::NonPositiveStartingLife { life: 0 })
    ));
}

#[test]
fn diff_effective_rulesets_compares_two_applied_states_and_serializes_json() {
    let base = builtin_ruleset(FormatId::Standard);
    let state_a = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_banned_cards: BTreeSet::from(["Card Alpha".to_owned()]),
            starting_life_override: Some(25),
            ..LobbyRulesetOverride::none()
        },
        0,
        0,
    )
    .expect("state_a");
    let state_b = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_banned_cards: BTreeSet::from(["Card Beta".to_owned()]),
            starting_life_override: Some(20),
            decklist_visibility: Some(DecklistVisibility::Open),
            ..LobbyRulesetOverride::none()
        },
        0,
        0,
    )
    .expect("state_b");

    let diff = diff_effective_rulesets(&state_a, &state_b, &[], false);
    assert!(diff.hash_changed);
    assert_eq!(diff.added_bans, vec!["card beta"]);
    assert_eq!(diff.removed_bans, vec!["card alpha"]);
    assert_eq!(diff.starting_life_before, 25);
    assert_eq!(diff.starting_life_after, 20);
    assert_eq!(diff.visibility_before, DecklistVisibility::Closed);
    assert_eq!(diff.visibility_after, DecklistVisibility::Open);

    let json = serde_json::to_string(&diff).expect("serialize diff preview");
    let decoded: ef_format_ruleset_engine::Rule0InstantDiffPreview =
        serde_json::from_str(&json).expect("deserialize diff preview");
    assert_eq!(diff, decoded);
}
