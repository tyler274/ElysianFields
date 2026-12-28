# G141 Custom Lobby Ruleset QA (`ef-format-ruleset-engine`)

## Scope

Expanded integration QA verifying custom lobby rulesets, Rule-0 override
precedence, privacy/ante/forged policy toggles, starter-deck protection,
Commander color identity and hybrid relaxation, custom copy/mana-value limits,
and anti-DoS boundary handling in `crates/ef-format-ruleset-engine` (zero
runtime or `Cargo.toml` / `Cargo.lock` modifications).

## Verified Scenarios (`tests/g141_custom_lobby_ruleset_qa.rs`)

1. **`admin_banlist_allow_ban_and_house_restricted_precedence`**:
   - Non-admin `actor_seat != admin_seat` fails closed with
     `RulesetError::UnauthorizedAdmin`.
   - `house_banned_cards` overrides both `unbanned_cards` and
     `disable_banlist`, returning `CardLegalityStatus::HouseBanned` and
     `CardRule0Badge::HouseBanned` with `max_copies == Some(0)`.
   - `house_restricted_cards` caps non-basic copies at `1` with
     `CardRule0Badge::HouseRestricted`.
   - `unbanned_cards` alone surfaces `CardRule0Badge::UnbannedByRule0`.
   - `evaluate_card_banlist_override` resolves all 5 override states including
     `BanlistOverrideDecision::ConflictFailClosed`.

2. **`decklist_visibility_ante_and_forged_variant_policy_toggles`**:
   - Defaults are `DecklistVisibility::Closed`, `AnteRulesetMode::Disabled`,
     and `ForgedVariantPolicy::TournamentNormalized`.
   - All 8 combinations of visibility, ante mode, and forged policy produce
     distinct `effective_ruleset_hash` values and accurate helper predicates.
   - `verify_four_seat_ruleset_parity` fails closed on `VisibilityMismatch` and
     `FormatMismatch`.

3. **`starter_deck_protection_and_ante_disabled_defaults`**:
   - All 13 built-in `FormatId::ALL` rulesets default to ante disabled,
     closed decklist visibility, and tournament-normalized forged variants.
   - `evaluate_starter_floor_pure` protects starter decks with
     `LegalStarterFloor` unless the admin explicitly sets
     `explicit_admin_block_starters = true` (`RejectedAdminOverride`).

4. **`commander_color_identity_hybrid_relaxation_and_tiny_leaders_mv_cap`**:
   - Strict Commander CI rejects both off-color (`Lightning Bolt`) and U/B
     hybrid (`Ashiok, Dream Render`) in a mono-U commander shell.
   - `hybrid_counts_as_either_color = true` allows `Ashiok, Dream Render` with
     `CardRule0Badge::HybridRelaxed` while still rejecting `Lightning Bolt`.
   - `enforce_color_identity = false` allows `Lightning Bolt` with
     `CardRule0Badge::ColorIdentityRelaxed`.
   - `TinyLeaders` flags MV > 3 (`Urza, Lord High Artificer`) until relaxed
     via `unlimited_mana_value = true`.

5. **`duplicate_limits_singleton_and_custom_copy_overrides`**:
   - `copy_limit_override = Some(2)` on `Standard` flags 3 copies with
     `CardIssue::CopyLimitExceeded { max_copies: 2, actual_copies: 3 }`.
   - `unlimited_copies = true` accepts 10 non-basic copies.
   - `validate_commander_100_singleton_and_ci` accepts a valid 100-card
     two-commander partner union and rejects wrong size, zero commanders,
     duplicate non-basics, and off-color WUBRG bits.

6. **`malformed_and_boundary_rule0_override_inputs_fail_closed`**:
   - Rejects `starting_life_override` of `0` and `10_001`,
     `copy_limit_override = Some(0)`, `min_deck_size_override = Some(0)`,
     inverted `min > max`, `513` override card entries (> 512), `129`-byte
     `custom_label` (> 128), and BiDi/newline/NUL characters.
   - `canonicalize_rule0_overrides` rejects whitespace-only names and
     case-insensitive allow/ban conflicts.

## Observations

- No blocking bugs were discovered during QA expansion. Note that
  `validate_deck_against_ruleset` intentionally checks `TinyLeaders` mana value
  cap across commanders and mainboard alike; relaxing `unlimited_mana_value`
  clears `DeckIssue::ManaValueCapExceeded` as expected.
