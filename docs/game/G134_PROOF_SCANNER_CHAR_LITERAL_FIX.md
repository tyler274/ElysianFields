# Proof Scanner Char/Byte Literal Fix (`456 -> 458`)

Recorded on branch `feat/g134-fix-proof-ratchet-char-literals` off `119699d`.

## Root Cause & Fix (`scripts/check_proof_ratchet.py`)

Previously, `_strip_rust_comments_and_strings` did not recognize Rust
character/byte literals (`'"'`, `b'"'`, `'\''`, `'\x22'`, `'\u{22}'`) or raw
strings (`r"..."`, `r#"..."#`, `br#"..."#`). An odd count of quote-char
literals in `crates/ef-card-search-filter/src/arena_query_parser_and_filter_bounds.rs`
left string-stripping active through EOF, masking two `#[kani::proof]`
harnesses (`proof_arena_clause_limits_exact`,
`proof_arena_ci_subset_and_mv_cap_exact`).

Fix:
- Added `_match_rust_raw_string_start` (with identifier-prefix guard so
  identifiers like `bar_r` never trigger raw-string mode).
- Added `_match_rust_char_literal_end` (handles single-char, escaped, `\xNN`,
  and `\u{...}` char/byte literals while leaving lifetimes such as `'a` and
  `'static` untouched).
- Added 3 regression unit tests in `scripts/test_check_proof_ratchet.py`
  confirming `b'"'`, `'"'`, `'\''`, `\x22`, `\u{22}`, lifetimes, raw strings,
  nested block comments, and unmasked escape detection inside harnesses.

## Updated Ratchet Baseline (`formal/proof-ratchet.json`)

| Metric | Previous | Updated | Status |
| --- | ---: | ---: | --- |
| `kani_harnesses` | `456` | `458` | PASS (`+2` recovered) |
| `verus_proof_fns` | `76` | `76` | PASS (unchanged) |
| `lean_theorems` | `123` | `123` | PASS (unchanged) |
| `forbid_unsafe_game_crates` | `180` | `180` | PASS (unchanged) |
