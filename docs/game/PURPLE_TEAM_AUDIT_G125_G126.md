# Purple-Team Adversarial Audit: G125 & G126 Security, Privacy, and Kani Gates

Independent read-only author-vs-auditor review of six `G125`/`G126` gate modules
at commit `e26d6c6`. No files under `crates/`, `Cargo.toml`, or `Cargo.lock`
were modified.

## 1. Audited Targets

1. `crates/ef-commander-dedicated-server/src/admission_gate.rs` (`420` lines)
2. `crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs` (`309` lines)
3. `crates/ef-pvpve-betrayal-engine/src/betrayal_escrow_safety.rs` (`432` lines)
4. `crates/ef-roguelike-pvpve/src/raid_extraction_and_safety.rs` (`219` lines)
5. `crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs` (`370` lines)
6. `crates/ef-mtg-subgames/src/boundary_and_cycle_guards.rs` (`398` lines)

Reference SSOT compared: `crates/ef-core/src/spoiler_norm.rs` (`258` lines).

## 2. Finding Summary by Severity

| Severity | Count | IDs |
| --- | ---: | --- |
| Critical | `0` | None |
| High | `3` | `PT-G126-01`, `PT-G126-02`, `PT-G126-03` |
| Medium | `5` | `PT-G126-04`, `PT-G126-05`, `PT-G126-06`, `PT-G126-07`, `PT-G126-08` |
| Low | `4` | `PT-G126-09`, `PT-G126-10`, `PT-G126-11`, `PT-G126-12` |
| Info | `2` | `PT-G126-13`, `PT-G126-14` |

## 2.1 Remediation Status Table (Closed)

All 12 actionable findings (`PT-G126-01`..`PT-G126-12`) are **FIXED** and verified offline.

| ID | Severity | Target Crate | Status | Fix Commit | Summary |
| --- | --- | --- | --- | --- | --- |
| `PT-G126-01` | High | `ef-commander-dedicated-server` | `FIXED` | `f6702ac` | Added `DuplicateSeat` rejection, `check_unique_four_seats`, and `seen_seats` bitmask tracking in `validate_pod_admission`. |
| `PT-G126-02` | High | `ef-live-ai-director` | `FIXED` | `6fa9943` | Added `ef-core` dep; deleted `fold_char_for_spoiler`; delegated 100% to `ef_core::spoiler_norm::{contains_gated_spoiler, scrub_gated_spoiler}`. |
| `PT-G126-03` | High | `ef-ws-multiplayer-gateway` | `FIXED` | `f6702ac` | Re-exported `ef_mtg_deckbuilder::DecklistVisibility`, deleted duplicate `GatewayFrameVisibility`, and redacted `commanders` under `Closed`. |
| `PT-G126-04` | Medium | `ef-ws-multiplayer-gateway` | `FIXED` | `f6702ac` | Aligned gateway `DEFAULT_MAX_FORWARD_SEQ_JUMP` to `GATEWAY_REPLAY_WINDOW_SIZE` (`64`), matching `admission_gate.rs`. |
| `PT-G126-05` | Medium | `ef-ws-multiplayer-gateway` | `FIXED` | `f6702ac` | Added strict `8-4-4-4-12` hex UUID validation failing closed to `00613a3b-6460-4b4c-81df-13b06418310e` under `Commercial`. |
| `PT-G126-06` | Medium | `ef-pvpve-betrayal-engine` | `FIXED` | `6fa9943` | Replaced XOR shift-cancellation in `compute_escrow_settlement_digest` with length-prefixed domain-separated streaming via `derive_secret_token`. |
| `PT-G126-07` | Medium | `ef-pvpve-betrayal-engine` | `FIXED` | `6fa9943` | Fixed `failed_extraction_mask` precedence over `betrayer_seat`; added banked/forfeited/looted counters and `loot_conserved`. |
| `PT-G126-08` | Medium | `ef-ws-multiplayer-gateway` | `FIXED` | `f6702ac` | Switched `gateway_privacy_digest_hex` to canonical JSON (`serde_json::to_vec`) over full redacted frame, voice metadata, and `highest_seq`. |
| `PT-G126-09` | Low | `ef-ws-multiplayer-gateway` | `FIXED` | `f6702ac` | Expanded gateway replay Kani harness to symbolic `(highest, seen_bitmap, incoming)` covering all 4 rejection branches. |
| `PT-G126-10` | Low | `ef-live-ai-director` | `FIXED` | `6fa9943` | Set `commercial_fallback_used = matches!(mode, DirectorDistributionMode::Commercial)` so telemetry matches fallback replacement. |
| `PT-G126-11` | Low | `ef-roguelike-pvpve` | `FIXED` | `6fa9943` | Added `RaidSafetyError` + `try_with_learned_design` (`slot >= 64`); `settle_four_seat_raid` returns `Result` rejecting duplicate/OOB seats. |
| `PT-G126-12` | Low | `ef-mtg-subgames` | `FIXED` | `6fa9943` | Added zero-escape Kani harness directly covering `validate_subgame_boundary` starter-removal rejection (`2` -> `3` harnesses). |
| `PT-G126-13` | Info | All 6 audited crates | `PASS` | `e26d6c6` | Static clean-room, determinism, and Kani escape scan clean. |
| `PT-G126-14` | Info | `ef-commander-dedicated-server` | `INFO` | `e26d6c6` | Unreachable serialization fallback `unwrap_or(0)` noted (panic-safe). |

## 3. Detailed Findings

### High Severity

#### `PT-G126-01` (High) - Missing duplicate-seat check in `validate_pod_admission`
- **Location**: `crates/ef-commander-dedicated-server/src/admission_gate.rs:289-325`
- **Issue**: `validate_pod_admission` verifies `usize::from(sub.seat) < ADMISSION_POD_SEATS`,
  but never tracks a `seen_seats` bitmask. A forged submission array with duplicate
  seats (for example `[seat=0, seat=0, seat=1, seat=2]`) omits seat `3` completely.
  Ante consensus stays fail-closed (only bits `0..=2` set), yet `PodAdmissionSnapshot`
  emits two seat-`0` entries and exposes both to `AdmissionViewerRole::Seat(0)` while
  dropping seat `3`.
- **Reproducer**: Pass four `AdmissionSeatSubmission` items with matching
  `banlist_hash` and `seat` values `[0, 0, 1, 2]`; `validate_pod_admission` returns `Ok`.
- **Fix**: Maintain `let mut seen_seats: u8 = 0;` and reject with a new
  `AdmissionGateError::DuplicateSeat { seat }` if `(seen_seats & bit) != 0`.

#### `PT-G126-02` (High) - Spoiler normalizer drift and bypasses vs `ef_core::spoiler_norm`
- **Location**: `crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs:138-206`
- **Issue**: `fold_char_for_spoiler` and `director_line_has_spoiler` re-implement
  `ef_core::spoiler_norm` instead of delegating to `contains_gated_spoiler`, creating
  bypass vectors for the Book 1-4B gated token:
  1. No consecutive-repeat collapsing (for example doubled-character variants bypass `.contains(needle)`).
  2. Missing Mathematical Alphanumeric Digits (`\u{1D7CE}..=\u{1D7FF}`).
  3. Missing Enclosed Alphanumeric circled Latin (`\u{24B6}..=\u{24E9}`).
  4. Missing Latin Extended / accented / Roman numeral folds (`\u{00ED}`, `\u{00FA}`,
     `\u{00F1}`, `\u{0142}`, `\u{2160}`, `\u{2170}`, `\u{216C}`, `\u{2169}`).
  5. Reversed bidi branch (`\u{202E}` / `\u{2067}`) skips repeat collapsing on the reversed key.
- **Reproducer**: Construct the gated token with doubled letters or circled Latin
  codepoints (`\u{24D0}..=\u{24E9}`) at `book_index = 0`; `director_line_has_spoiler`
  returns `false` whereas `ef_core::spoiler_norm::contains_gated_spoiler` returns `true`.
- **Fix**: Replace `fold_char_for_spoiler` and the manual scan with
  `ef_core::spoiler_norm::contains_gated_spoiler(text, book_index)` (and
  `scrub_gated_spoiler`).

#### `PT-G126-03` (High) - Duplicate visibility enum and `Closed` commander redaction drift
- **Location**: `crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs:21-26`, `65-106`
- **Issue**: `GatewayFrameVisibility` duplicates `ef_mtg_deckbuilder::DecklistVisibility`
  (cross-crate DRY drift). Worse, under `GatewayFrameVisibility::Closed`,
  `redact_gateway_decklist_frame` copies `frame.commanders.clone()` unredacted to every
  non-owner, non-host recipient (`line 98`), whereas `admission_gate.rs:69-82` hides
  the entire submission unless `owner` or `HostValidator`.
- **Reproducer**: Call `redact_gateway_decklist_frame` with `Closed`,
  `recipient_seat = Some(1)`, `is_host_validator = false`; `commanders` leaks in full.
- **Fix**: Reuse `ef_mtg_deckbuilder::DecklistVisibility` (plus an explicit
  `reveal_commanders_only: bool` toggle) so gateway and dedicated server share one
  consistent redaction policy.

### Medium Severity

#### `PT-G126-04` (Medium) - Conflicting anti-replay forward-jump policy across crates
- **Location**: `admission_gate.rs:150-161` vs `privacy_and_replay_guard.rs:148-165`
- **Issue**: Dedicated server `check_and_advance_seq_window` strictly rejects any
  jump `delta > 64` (`OutOfWindowJump`), while gateway `SeatReplayWindow` defaults to
  `max_forward_jump = 1_024` and wipes `seen_bitmap = 1` for `delta >= 64`. A burst of
  legitimate out-of-order packets accepted by the gateway can be dropped by the server.
- **Fix**: Extract a single parameterized anti-replay window helper into `ef-core` or
  align `DEFAULT_MAX_FORWARD_SEQ_JUMP` and window-shift semantics across both crates.

#### `PT-G126-05` (Medium) - Permissive Commercial voice ID check in gateway sanitizer
- **Location**: `crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs:214-237`
- **Issue**: Under `GatewayVoiceProfile::Commercial`, `needs_fallback` triggers only
  when `meta.non_commercial_only || meta.voice_uuid.trim().is_empty()`. Any malformed
  non-empty non-UUID string with `non_commercial_only == false` passes through
  unchecked, and caller-supplied `fallback_voice_uuid` is preserved verbatim in the
  non-fallback branch without validating against `GATEWAY_FALLBACK_NARRATOR_UUID`.
- **Fix**: Validate UUID syntax (`8-4-4-4-12` hex) and fall back to
  `GATEWAY_FALLBACK_NARRATOR_UUID` whenever `voice_uuid` is empty, malformed, or
  `non_commercial_only == true` under `Commercial`.

#### `PT-G126-06` (Medium) - Linear XOR bit-shift collision in escrow settlement digest
- **Location**: `crates/ef-pvpve-betrayal-engine/src/betrayal_escrow_safety.rs:265-275`
- **Issue**: `compute_escrow_settlement_digest` packs `u32` fields via overlapping
  left-shifts (`<< 8`, `<< 16`, `<< 24`, `<< 32`, `<< 40`) combined with XOR.
  Distinct ledger states cancel algebraically (for example incrementing
  `starter_cards_count` by `0x100` and `banked_stash_units` by `0x01` leaves the XOR
  seed unchanged before `derive_secret_token`).
- **Fix**: Serialize fields unambiguously with length/delimiter framing into
  `ef_core::digest::fnv1a_64` or `sha256_hex`.

#### `PT-G126-07` (Medium) - Betrayer flag masks independent failures and drops loot conservation
- **Location**: `crates/ef-pvpve-betrayal-engine/src/betrayal_escrow_safety.rs:312-329`
- **Issue**: When `betrayer_seat.is_some()`, every other seat is forced to
  `SeatExtractionOutcome::Betrayed` regardless of `failed_extraction_mask`. In
  addition, `total_pending_lost_or_looted` records forfeited units without verifying
  whether a betrayer received them or whether they were destroyed.
- **Fix**: Separate `looted_by_betrayer` vs `destroyed_on_wipe` counters, or emit an
  explicit conservation check matching `pre_total_pending == banked + destroyed + looted`.

#### `PT-G126-08` (Medium) - Gateway privacy digest hashes deck length only
- **Location**: `crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs:248-259`
- **Issue**: `gateway_privacy_digest_hex` hashes `frame.decklist_cards.len()` rather
  than card contents, omitting `commanders`, `hand_cards`, and `library_order`, and
  uses un-delimited `:` formatting. Two distinct decklists of equal length yield an
  identical digest, and a `:` inside `speaker_id` shifts field boundaries.
- **Fix**: Hash canonical JSON (`serde_json::to_vec`) or length-prefixed field slices
  including all redacted fields.

### Low Severity

#### `PT-G126-09` (Low) - Incomplete symbolic coverage in gateway replay Kani harness
- **Location**: `crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs:277-293`
- **Issue**: `verify_replay_window_rejects_zero_stale_and_duplicate` tests only a
  single initial sequence number (`first`), never exercising `delta > max_forward_jump`
  (`RejectedFutureJump`) or multi-packet out-of-order bitmap shifts.
- **Fix**: Mirror `admission_gate.rs`'s symbolic `(highest, seen_bitmap, incoming)`
  transition harness to prove all four rejection branches unconditionally.

#### `PT-G126-10` (Low) - Misleading `commercial_fallback_used` telemetry flag
- **Location**: `crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs:285-291`
- **Issue**: Under `DirectorDistributionMode::Commercial`, `voice_uuid` is always
  replaced with `DIRECTOR_COMMERCIAL_FALLBACK_UUID` even when
  `is_non_commercial_clone == false`, yet `commercial_fallback_used` is set to `false`.
- **Fix**: Set `commercial_fallback_used = matches!(mode, DirectorDistributionMode::Commercial)`
  whenever the fallback UUID replaces a persona voice.

#### `PT-G126-11` (Low) - Silent truncation and duplicate seat handling in raid settlement
- **Location**: `crates/ef-roguelike-pvpve/src/raid_extraction_and_safety.rs:68-73`, `128-169`
- **Issue**: `with_learned_design(slot)` silently becomes a no-op when `slot >= 64`
  instead of returning a `Result`, and `settle_four_seat_raid` does not validate
  distinct `seat_index` values across `0..4`.
- **Fix**: Return `Result<Self, RaidError>` (or document explicit 64-slot cap) and
  reject duplicate seat indices during settlement.

#### `PT-G126-12` (Low) - `validate_subgame_boundary` lacks direct Kani harness
- **Location**: `crates/ef-mtg-subgames/src/boundary_and_cycle_guards.rs:19-48`, `356-398`
- **Issue**: Kani harnesses prove `advance_bounded_step_pure` and
  `canonical_tiebreak_cmp_pure`, but `validate_subgame_boundary` itself is verified
  only by unit tests.
- **Fix**: Add a bounded symbolic harness proving any `proposed_starter_removals`
  intersecting `parent_starter_cards` strictly returns `StarterDeckMutationBlocked`.

### Informational

#### `PT-G126-13` (Info) - Clean-room, determinism, and Kani escape scan PASS
- Across all 6 audited modules (`2,148` total lines): `0` `unsafe` blocks, `0`
  `HashMap` uses, `0` `std::time` calls, `0` `rand::` uses, `0` floating-point
  fields/ops (`f32`/`f64`), and `0` Kani assumption-escape primitives.

#### `PT-G126-14` (Info) - Sentinel `0` digest on unreachable serialization error
- **Location**: `crates/ef-commander-dedicated-server/src/admission_gate.rs:334-338`
- **Note**: `serde_json::to_vec(&snap).map(|b| fnv1a_64(&b)).unwrap_or(0)` is safe
  against panics; consider returning `Result` if callers ever treat `0` as a sentinel
  for invalid/uninitialized snapshots.
