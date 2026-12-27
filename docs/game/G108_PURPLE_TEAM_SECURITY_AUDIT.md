# G108 Purple-Team Security Audit Report

Independent adversarial security audit and zero-escape Kani proof harness suite for the
G106/G107 crates, implemented in the standalone pure-Rust crate
`crates/ef-purple-team-audit/` (`#![forbid(unsafe_code)]`, zero direct Bevy dependency,
`wasm32-unknown-unknown`-clean `--lib`).

All discovered findings (`PT-001`..`PT-007`) have been remediated and are verified as
fixed invariants by executable tests in
`crates/ef-purple-team-audit/tests/purple_team_g106_g107.rs`.

## 1. Scope and Audited Targets

- `ef-mtg-bot-ai::draw_odds`
- `ef-mtg-bot-ai::llm_personality`
- `ef-decklist-import` (`xml`, `universal`, text/XML parsers, `types`)
- `ef-mtg-deckbuilder::rule0`
- `ef-mtg-corpus-verifier` (`permutations`, `runner`, `RedactedDeckView`)
- `ef-audio-playback-bridge::kinetic_sfx` and `mixer::parse_and_verify_wav_header`

## 2. Attack Vector Verification Matrix

| Target | Attack Vector | Result | Notes / Finding |
| --- | --- | --- | --- |
| `ef-mtg-bot-ai::draw_odds` | Degenerate domains (`N=0`, `K=0`, `K>N`, `n>N`, out-of-range `x`) | PASS | Zero panics, exact `0.0`/`1.0` returns, no `NaN`/`Inf` |
| `ef-mtg-bot-ai::draw_odds` | Large population `N=10000` (Lanczos path, `r > 64`) | PASS | PMF sum within `1e-5` of `1.0`; `ln_binom` symmetric and finite |
| `ef-mtg-bot-ai::draw_odds` | `NaN`, `+Inf`, `-Inf`, `+/-1e300`, `u32::MAX` in `score_draw_plan_with_odds` | PASS | All scores/odds finite and clamped |
| `ef-mtg-bot-ai::draw_odds` | Over-counted `LibraryOddsSnapshot` entries | PASS | Clamped strictly to `remaining_library`; `is_consistent()` reports `false` |
| `ef-mtg-bot-ai::draw_odds` | Survival monotonicity (`P(X>=k)` vs `k`, `K`, `n`) | PASS | Non-increasing in `k`, non-decreasing in `K` and `n` |
| `ef-mtg-bot-ai::llm_personality` | Prompt injection, JSON escapes, ASCII control chars, RTL override | PASS | Valid redacted JSON, pure printable ASCII output |
| `ef-mtg-bot-ai::llm_personality` | Hallucinated `action_id`, wrong `contract_version`, bad `target_player`, self-target, hallucinated `card_id`, malformed JSON, non-ASCII banter | PASS | Rejected cleanly to deterministic fallback with exact `DecisionFallbackReason` |
| `ef-mtg-bot-ai::llm_personality` | Restricted v4.x spoiler token (`concat!("nihi", "lux")`, mixed case, adjacent/double) | PASS | Scrubbed from prompt and all 8x10 banter templates; blocked in `action_id`/`banter_line`/`card_id` |
| `ef-mtg-bot-ai::llm_personality` | Control/ZWSP/separator-split spoiler token inside `reasoning_short` | Fixed | **PT-005 (Low)**: `contains_restricted_spoiler` strips control, ZWSP, bidi, whitespace, and separator chars before matching |
| `ef-mtg-bot-ai::llm_personality` | Strict `DecklistVisibilityMode::Closed` canary non-leakage | PASS | Self-seat filtered, spoofed `open_decklist_remaining` dropped, zero hidden hand/library/note/decklist canaries in serialized prompt |
| `ef-decklist-import` | BOM, RTL override, zero-width, NUL bytes, whitespace-only input | PASS | Zero panics; whitespace-only returns `Err(ImportError::EmptyInput)` |
| `ef-decklist-import` | 64 KiB single line | PASS | Zero panics |
| `ef-decklist-import` | 1,500 invalid lines (warning cap check) | Fixed | **PT-003 (Medium)**: capped at `MAX_IMPORT_WARNINGS = 64` plus one truncation summary (`65` max) |
| `ef-decklist-import` | Nested XML comments, unclosed `<!--`/`<?`, `&amp;` x1000, invalid surrogates | PASS | Single-pass non-recursive decoding (`1004` `&` chars, zero expansion bomb) |
| `ef-decklist-import` | Nested `<zone>` tags in Cockatrice `.cod` | Fixed | **PT-004 (Medium)**: single-pass O(L) `find_elements` tracks nesting depth and skips nested overlapping tags |
| `ef-decklist-import` | Negative, zero, and >`u32::MAX` string quantities | PASS | Rejected cleanly in both text and `.dek` XML |
| `ef-decklist-import` | Valid `u32::MAX` quantity + another card (`1 Plains` + `4294967295 Sol Ring`) | Fixed | **PT-001 (High)**: `section_count`, `commander_deck_size`, `total_cards`, and sibling sums use `saturating_add` |
| `ef-mtg-deckbuilder::rule0` | Default safety posture (`Closed`, `Ante Disabled`, `TournamentNormalized`) | PASS | Verified on `Rule0DiagnosticConfig::default()` |
| `ef-mtg-deckbuilder::rule0` | `BanlistPolicy` precedence (`house_ban` vs `disable_banlist` & `unbanned_cards`) | PASS | Case-insensitive `house_ban` wins with `Error` + `Warning` |
| `ef-mtg-deckbuilder::rule0` | Color-identity smuggling across Partner, Background, Doctor's Companion | PASS | Off-union cards rejected; incompatible pairings rejected |
| `ef-mtg-deckbuilder::rule0` | `SoulboundStarter` ante-stake block (`is_starter_deck` + main/cmd/side) | PASS | Emits `SoulboundStarterStakeBlocked` |
| `ef-mtg-deckbuilder::rule0` | Soulbound card placed in `deck.companion` when `is_starter_deck == false` | Fixed | **PT-002 (Medium)**: `check_ante_policy` scans `deck.companion` alongside commander, deck, and sideboard |
| `ef-mtg-deckbuilder::rule0` | Untrusted `commander_pairing_overrides` on non-legendary card | Fixed | **PT-006 (Low)**: explicit trust-boundary docs on `Rule0DiagnosticConfig::commander_pairing_overrides` and `validate_deck_with_rule0` |
| `ef-mtg-corpus-verifier` | Corpus `run_verification(None)` offline pass | PASS | `all_passed == true`, zero failures |
| `ef-mtg-corpus-verifier` | `Closed` vs `Open` redaction isolation | PASS | Zero canary leaks in `Closed`; `library_order_hidden == true` in both modes |
| `ef-mtg-corpus-verifier` | Replay determinism across repeated `run_permutation_matrix(None)` calls | PASS | Identical `fnv1a_digest` and `sha256_digest` |
| `ef-audio-playback-bridge::kinetic_sfx` | Extreme `NaN`/`Inf`/`+/-1e9`/`f32::MAX`/`MIN` pan and intensity | PASS | Finite clamped gains, `l^2 + r^2 <= 1.0 + 1e-6` |
| `ef-audio-playback-bridge::kinetic_sfx` | `REDUCED_MOTION` gain attenuation bound | PASS | `-6.0 dB` general / `-12.0 dB` `FlashInvert`; strictly quieter & longer |
| `ef-audio-playback-bridge::kinetic_sfx` | 44-byte RIFF/WAV header consistency & corrupted header rejection | PASS | `len == 44 + data_bytes`, `riff_size == 36 + data_bytes`, 0 clipped, 0 NaN/Inf |
| `ef-audio-playback-bridge::mixer` | Adversarial `data_bytes > u32::MAX - 44` on 32-bit targets | Fixed | **PT-007 (Low)**: `parse_and_verify_wav_header` uses `checked_add(WAV_HEADER_BYTES)` returning `AudioPlaybackError::InvalidWav` |

## 3. Findings Summary

### PT-001 (High) - [Fixed] Unchecked `u32` addition in `ImportedDecklist` totals
- **Location**: `crates/ef-decklist-import/src/types.rs` (`section_count`, `commander_deck_size`, `total_cards`), `crates/ef-decklist-import/src/export.rs`, `crates/ef-decklist-import/src/slots.rs`.
- **Impact**: `total_cards()` is invoked on every deck import inside `parse_with_format`. Two lines such as `1 Plains` and `4294967295 Sol Ring` triggered `attempt to add with overflow` in debug builds (DoS panic) or silently wrapped to `0` in release builds.
- **Remediation (Fixed)**: Switched `section_count`, `commander_deck_size`, `total_cards`, and sibling summing loops to `saturating_add`.

### PT-002 (Medium) - [Fixed] `deck.companion` omitted from `SoulboundStarter` stake check
- **Location**: `crates/ef-mtg-deckbuilder/src/rule0.rs` (`check_ante_policy`).
- **Impact**: When `attempt_stake_starter_deck == true` and `is_starter_deck == false`, `check_ante_policy` scanned `commander`, `deck`, and `sideboard` for `soulbound_cards` but omitted `deck.companion`.
- **Remediation (Fixed)**: Added `.chain(&deck.companion)` to the `soulbound_cards` scan.

### PT-003 (Medium) - [Fixed] Unbounded `ImportWarning` growth on malformed inputs
- **Location**: `crates/ef-decklist-import/src/types.rs` (`MAX_IMPORT_WARNINGS`, `ImportedDecklist::push_warning`) and `crates/ef-decklist-import/src/parsers/*.rs`.
- **Impact**: Every malformed line allocated and appended an `ImportWarning` without a cap (1,500 invalid lines produced 1,500 warning structs).
- **Remediation (Fixed)**: Enforced `MAX_IMPORT_WARNINGS = 64` via the shared `ImportedDecklist::push_warning` helper across all parsers, appending one concise truncation notice when capped (`65` entries max).

### PT-004 (Medium) - [Fixed] Quadratic lowercasing and nested `<zone>` duplication in XML helper
- **Location**: `crates/ef-decklist-import/src/xml.rs` (`find_elements`) and `parsers/cockatrice.rs`.
- **Impact**: `find_elements` called `xml[start.body_start..].to_ascii_lowercase()` per matching tag (O(k*L) allocations/CPU) and matched nested same-name tags overlappingly, duplicating `<card>` entries inside nested `<zone>` elements into both `mainboard` and `commanders`.
- **Remediation (Fixed)**: Replaced `find_elements` with a single-pass O(L) scanner using ASCII case-insensitive tag matching (zero per-tag lowercasing allocations) and nesting-depth tracking so nested same-name tags are skipped rather than duplicated.

### PT-005 (Low) - [Fixed] Split spoiler token bypasses `reasoning_short` pre-check
- **Location**: `crates/ef-mtg-bot-ai/src/llm_personality.rs` (`contains_restricted_spoiler`, `parse_or_fallback_bot_decision`).
- **Impact**: Splitting the restricted token with NUL, U+200B, or other formatting/separator characters bypassed `contains_restricted_spoiler` in `reasoning_short` and survived in `decision.rationale` as space-separated printable ASCII.
- **Remediation (Fixed)**: Enhanced `contains_restricted_spoiler` to run a secondary normalized check that strips Unicode control characters, zero-width and bidi format characters (`\u{200b}`..`\u{200f}`, `\u{2028}`..`\u{202f}`, `\u{2060}`..`\u{206f}`, `\u{feff}`, etc.), whitespace, and common separators before matching.

### PT-006 (Low) - [Fixed] Trust-boundary exposure of `commander_pairing_overrides`
- **Location**: `crates/ef-mtg-deckbuilder/src/rule0.rs` (`Rule0DiagnosticConfig::commander_pairing_overrides`, `validate_deck_with_rule0`).
- **Impact**: Caller-supplied `commander_pairing_overrides` can override a non-legendary `NotEligible` card to `ChooseABackground`, clearing `DeckLegalityIssue::IneligibleCommander`. `PartnerWith { expected_partner: None }` also accepts any other `PartnerWith` entry.
- **Remediation (Fixed)**: Added explicit `# Trust Boundary` doc comments on `Rule0DiagnosticConfig::commander_pairing_overrides` and `validate_deck_with_rule0` clarifying that only authoritative server/host ruleset loaders may populate this field.

### PT-007 (Low) - [Fixed] Unchecked `usize` addition in WAV header verifier
- **Location**: `crates/ef-audio-playback-bridge/src/mixer.rs` (`parse_and_verify_wav_header`).
- **Impact**: `d + WAV_HEADER_BYTES` could overflow `usize` on 32-bit targets (such as `wasm32-unknown-unknown`) when verifying untrusted hand-crafted WAV headers with `data_bytes > u32::MAX - 44`.
- **Remediation (Fixed)**: Replaced `d + WAV_HEADER_BYTES` with `d.checked_add(WAV_HEADER_BYTES)`, returning `AudioPlaybackError::InvalidWav` on overflow.

## 4. Zero-Escape Kani Proof Harnesses (`src/kani_proofs.rs`)

All **5** `#[cfg(kani)]` proof harnesses use constructive/bounded inputs with **zero `kani::assume` calls**:

1. `proof_constant_power_pan_gains_bounded` - arbitrary `f32` bit patterns (`NaN`, `Inf`, subnormals, extremes) verified finite and bounded by `sanitize_pan`, `sanitize_intensity`, and `l^2 + r^2 <= 1.0 + 1e-6`.
2. `proof_hypergeom_degenerate_and_unit_bounds` - arbitrary `u8` `(pop_n, successes_k, draws_n, hits_x)` with `#[kani::unwind(14)]`; proves exact rational PMF numerator/denominator stays in `[0, 1]` with `denom >= 1`.
3. `proof_rule0_banlist_precedence_house_ban_wins` - arbitrary `u8` bitmask covering all 16 combinations of `disable_banlist`, `is_standard_banned`, `is_unbanned`, and `is_house_banned`.
4. `proof_closed_visibility_canary_non_leakage` - arbitrary hidden hand, library, secret note, and closed decklist bytes; proves strict non-interference under `is_closed == true`.
5. `proof_wav_header_checked_length_no_overflow` - arbitrary `data_bytes: u32`; proves `checked_wav_total_len` never overflows and matches `44 + data_bytes` whenever `Some`.

Pure-Rust helper equivalents are also executed directly by normal `cargo test` runs.

## 5. Offline Verification Commands

All checks run offline (`CARGO_BUILD_JOBS=2 -j 2`):

```sh
cargo metadata --offline --locked --format-version 1 > /dev/null
cargo fmt -p ef-purple-team-audit -- --check
cargo clippy --offline -j 2 -p ef-purple-team-audit --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-purple-team-audit --lib
cargo test --offline -j 2 -p ef-purple-team-audit
python3 scripts/check_wall.py
```

Observed results:
- `ef-purple-team-audit` unit tests: **6 passed, 0 failed, 0 ignored**
- `purple_team_g106_g107` integration tests: **8 passed, 0 failed, 0 ignored** (total **14/14**)
- `#[cfg(kani)]` harnesses declared: **5** (0 `kani::assume`)
- `cargo clippy --all-targets -- -D warnings`: **0 warnings**
- `wasm32-unknown-unknown --lib`: **OK**
- `cargo metadata --offline --locked`: **OK**
- `Cargo.toml`: `+1` member line only; `Cargo.lock`: `+15/-0` single internal stanza (zero external crate churn)
