# G144 Audit: ECS Verifier, Formal Proofs, Format Ruleset Engine, and Game Shell

Scope: `[G144.76] DAB-3167` audit and targeted fixes across four crates:
1. `crates/ef-ecs-verifier`
2. `crates/ef-formal-proofs`
3. `crates/ef-format-ruleset-engine`
4. `crates/ef-game-shell`

## Concrete Production Defects Fixed

1. **`crates/ef-format-ruleset-engine/src/formats.rs` (`normalize_card_name`)**
   - Previously stripped `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, and `U+FEFF`, but did not strip ASCII/Unicode control characters (`ch.is_control()` after whitespace handling), soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), or word joiner / invisible math operators (`U+2060..=U+2065`).
   - Updated to preserve whitespace collapsing first and then strip all control, soft hyphen, Arabic letter mark, Mongolian vowel separator, and `U+2060..=U+2069` characters so banlist/copy-limit normalization cannot be bypassed.

2. **`crates/ef-format-ruleset-engine/src/overrides.rs` (`validate_override_text`)**
   - Previously checked `ch.is_control()` plus `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, and `U+FEFF`, missing `U+00AD`, `U+061C`, `U+180E`, and `U+2060..=U+2065`.
   - Widened rejection filter to include `U+00AD`, `U+061C`, `U+180E`, and `U+2060..=U+2069`.

## Additional Audited Surfaces (Zero Formal Escapes, Clean)

- **Formal escape scan**: `0` occurrences of `kani::assume`, `sorry`, `axiom`, `admit`, `unsafe`, `todo!`, or `unimplemented!` across all four crates' `src/`.
- **`ef-ecs-verifier`**: Archetype capacity clamping, checked generation counters, invariant-check accounting conservation, deterministic FNV-1a showcase digests, and residual dirty-read detection + wave-partition remediation hold cleanly.
- **`ef-formal-proofs`**: Zone conservation, checked mana pool overflow rejection, monotonic Commander damage, CR 727 subgame depth cap + rounded-up life halving, booster draft conservation, Currency Wars ledger conservation, and meshlet page-pool overflow/underflow checks hold cleanly.
- **`ef-game-shell`**: Modal panel mutual exclusion (`<= 1` active), focus-stack push/pop symmetry, toast-queue clamping, bounded `ShellErrorLog` (`256` entries / `1024` bytes), and printable-ASCII `sanitize_ascii_ui_text` hold cleanly.

## New Verification Suites

- `crates/ef-ecs-verifier/tests/g144_ecs_verifier_audit_qa.rs`
- `crates/ef-formal-proofs/tests/g144_formal_proofs_audit_qa.rs`
- `crates/ef-format-ruleset-engine/tests/g144_format_ruleset_audit_qa.rs`
- `crates/ef-game-shell/tests/g144_game_shell_audit_qa.rs`
