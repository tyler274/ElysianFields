# Rich Card Text Mana-Symbol Wrap & Reminder Folding Bounds

Pure-integer, zero-Bevy, `wasm32`-clean bounded oracle line wrapping, inline
mana-symbol run width accounting, and UTF-8-safe reminder-text folding in
`crates/ef-rich-card-text/src/mana_symbol_and_reminder_wrap_bounds.rs`.

## Guarantees

1. **Inline Mana-Symbol Run Width Accounting**
   - `symbol_run_width_milli_px` computes exact `u64` run widths across
     consecutive `{W}{U}{B}...` pips with zero overflow.
   - Splits oversized runs deterministically at `MAX_INLINE_SYMBOL_RUN` (`16`).

2. **UTF-8-Safe Reminder Folding & Truncation**
   - `fold_reminder_text_bounded` hides reminders completely when disabled or
     truncates strictly within `min(max_bytes, MAX_REMINDER_BYTES)` (`240`) on
     a valid UTF-8 character boundary.

3. **Bounded Frame-Safe Wrapping**
   - `wrap_tokens_bounded` and `wrap_oracle_text_bounded` enforce line width
     (`1_000..=400_000` milli-px) and line cap (`1..=32`), flagging
     `truncated_lines` and `single_token_overflow` honestly without panics.

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_symbol_run_width_monotone_and_exact` (zero assumption escapes)
- `proof_line_fit_predicate_never_overflows_or_exceeds_width` (zero escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-rich-card-text -- --check`
- `cargo clippy -p ef-rich-card-text --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-rich-card-text --offline --locked`
- `cargo test -p ef-rich-card-text --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
