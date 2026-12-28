# G140 Audit: `ef-pvpve-raccoon-mode`

## Scope

Audited all 6 source files under `crates/ef-pvpve-raccoon-mode/src/` (2,495 lines) on branch
`feat/g140-pvpve-raccoon-mode-audit` (off `626b04d7`):

- `lib.rs` (171 lines)
- `types.rs` (497 lines)
- `narrator.rs` (118 lines)
- `view.rs` (210 lines)
- `session.rs` (1,217 lines)
- `betrayal_and_extraction_pool_bounds.rs` (282 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Saturation-induced percentage distortion in `compute_cut` and `heist_curio_count` (`src/session.rs`)**
   - `compute_cut(available, pct)` previously used `available.saturating_mul(pct) / 100`, collapsing 50% of `u64::MAX` to ~1%. Switched to `u128` intermediate math with `u64::try_from(cut).unwrap_or(available).max(1).min(available)`.
   - Widened `heist_curio_count` multiplication to `u128` with `div_ceil(100)` and `usize::try_from`.
2. **Overflow/panic in `total_bounty_fragments` and direct map indexing (`src/session.rs`)**
   - Replaced `.sum()` with `.fold(0u64, |acc, b| acc.saturating_add(b.fragments))` so multiple escrowed bounties cannot panic or wrap `u64`.
   - Replaced `&self.players[&seat]` in `evaluate_outcome` (FFA boss-kill tiebreaker) with `.get(&seat)`.
3. **Saturation-induced HP percentage bug in `BossState::hp_percent` (`src/types.rs`)**
   - `(self.hp.saturating_mul(100)) / self.max_hp` collapsed 100% of `u32::MAX` to 1%, breaking `BetrayWhenBossBelowHpPct` on high-HP bosses. Switched to `u64` intermediate math clamped to `0..=100`.
4. **Control-character filtering in `sanitize_ascii_label` (`src/narrator.rs`)**
   - Filtered ASCII control characters (including `\r`, `\n`, `\t`, ANSI escapes) and trimmed whitespace before falling back to `"Trailblazer"`, preserving pure-ASCII output and the Commercial fallback narrator UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).
5. **Verified invariants**
   - Crate-root `#![forbid(unsafe_code)]`, strict pure ASCII across all 6 `src/*.rs` files, zero forbidden paths/tokens, strict hidden-agenda redaction in `view.rs`, and both `#[cfg(kani)]` harnesses intact.
   - Left existing `session.rs::replay_digest` FNV-1a loop untouched to preserve exact replay digest stability and DRY ratchet baseline.

## Regression Tests Added

- `crates/ef-pvpve-raccoon-mode/tests/g140_pvpve_raccoon_mode_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `boss_hp_percent_does_not_saturate_on_large_hp`
  - `heist_cut_and_bounty_sum_do_not_overflow_on_large_vaults`
  - `narrator_callout_strips_control_chars_and_preserves_commercial_uuid`

## Offline Verification

- `cargo fmt -p ef-pvpve-raccoon-mode -- --check`: PASS
- `cargo clippy -j 2 -p ef-pvpve-raccoon-mode --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.82s)
- `cargo test -j 2 -p ef-pvpve-raccoon-mode --lib --tests --offline --locked`: PASS (43/43: lib 0, `betrayal_and_extraction_pool_bounds_tests` 2, `betrayal_playthrough_qa` 4, `g140_ante_extraction_starter_qa_tests` 3, `g140_pvpve_raccoon_mode_audit_tests` 3, `raccoon_mode_tests` 31)
- `python3 scripts/check_wall.py`: PASS (3443 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 7 files pure ASCII, zero forbidden tokens`.
