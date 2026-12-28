# Deck Share Privacy, Lapidary Upgrade Diff & Delta Export

Module: `crates/ef-deck-share-diff-ux/src/privacy_and_lapidary_export.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Privacy-Safe Deck Projection

`DeckSharePrivacyMode` mirrors lobby replication visibility rules:

| Mode | Wire Tag | Exposed Sections | Deck Title | Commitments |
| --- | --- | --- | --- | --- |
| `HostValidationOnly` | `0` | None (`0` cards) | `"REDACTED"` | Full-deck FNV-1a 64 + IEEE CRC-32 |
| `RevealCommandersOnly` | `1` | `DeckSection::Commander` only | Original | Full-deck FNV-1a 64 + IEEE CRC-32 |
| `FullOpenDecklists` | `2` | All sections | Original | Full-deck FNV-1a 64 + IEEE CRC-32 |

`project_deck_for_privacy` filters cards strictly via `should_include_card_in_export(mode, section)` and preserves `original_section_counts` alongside full-deck integrity commitments so legality/count checks can run without exposing hidden 99-card entries.

## 2. Tamper-Evident Dual-Checksum Share Codes (`EFPRIV1:`)

Wire format:

```text
EFPRIV1:<RFC4648-unpadded-base32>-<CRC32-8HEX>-<FNV1A64-16HEX>
```

- Payload encodes `version` (`1`), `privacy_mode`, `format`, `declared_bracket`, `commander_color_identity`, varint original section counts, 64-bit FNV-1a commitment, 32-bit IEEE CRC-32 commitment, and an inner `EFDECK1:` share code containing **only** the privacy-projected snapshot.
- Outer `CRC32` covers `EFPRIV1:<base32>`.
- Outer `FNV1A64` covers `EFPRIV1:<base32>-<CRC32-8HEX>`.
- `decode_privacy_share_code` fails closed on:
  - prefix or framing errors,
  - any CRC-32 or FNV-1a 64 mismatch,
  - unsupported version or invalid privacy mode discriminator,
  - truncated/trailing payload bytes,
  - inner snapshot metadata mismatch,
  - any privacy-invariant violation (for example, a forged valid-checksum envelope claiming `HostValidationOnly` while smuggling cards inside).

## 3. Lapidary Gem-Upgrade Diff Badges

`diff_lapidary_upgrades(mode, before, after)` produces deterministically sorted `LapidaryUpgradeDiffBadge` entries pairing `GemCutTier` (`Raw`..`Flawless`) and `IntaglioGrade` (`None`..`EssexCrystalMasterwork`):

- `ExportLegalityMode::CompetitiveStrict` forces `power_delta_bps = 0` on every badge and `total_power_delta_bps = 0`. Visual gem/intaglio changes are retained as `LapidaryDiffKind::CosmeticOnly` with `"COSMETIC ONLY"` labels.
- `ExportLegalityMode::RoguelikeExtraction` reports bounded deltas capped at `MAX_ROGUELIKE_UPGRADE_BPS` (`1_500` BPS = `+15.00%`).

## 4. Arena / Moxfield / Archidekt Text Delta Export

- `format_privacy_deck_text(export, format)` renders importable decklists for `Arena`, `Moxfield`, and `Archidekt` while strictly honoring `export.privacy_mode`.
- `format_deck_delta_text(report, format, privacy_mode)` renders section-grouped deltas:
  - `Arena`: `Commander`, `Deck`, `Sideboard`, `Maybeboard` (`//` comments)
  - `Moxfield`: `COMMANDER:`, `DECK:`, `SIDEBOARD:`, `MAYBEBOARD:` (`//` comments)
  - `Archidekt`: `[Commander]`, `[Main]`, `[Sideboard]`, `[Maybeboard]` (`#` comments)
  - Under `HostValidationOnly`, zero card names are emitted.
  - Under `RevealCommandersOnly`, only commander rows are emitted; non-commander rows collapse to a single opaque count line.

## 5. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `privacy_and_lapidary_export.rs` (no assumption escapes):

1. `kani_redaction_never_leaks_non_commander_cards`: proves `should_include_card_in_export` never exposes any card under `HostValidationOnly` and never exposes `Main`, `Sideboard`, or `Maybeboard` cards under `RevealCommandersOnly`.
2. `kani_competitive_strict_delta_is_always_zero`: proves `effective_upgrade_power_bps` and `compute_upgrade_power_delta_bps` are strictly `0` under `CompetitiveStrict` for all cut/intaglio combinations, and bounded by `MAX_ROGUELIKE_UPGRADE_BPS` under `RoguelikeExtraction`.
