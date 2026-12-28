# Voice Cloning Readiness Audit (`hsr_by_brando` Bridge)

Read-only audit of `/home/luluco/code/hsr_by_brando/audio/cast_manifest.yaml`
produced by `ef-wiki-voices audit-hsr-manifest` (pure-Rust YAML subset parser
in `crates/ef-wiki-voice-catalog/src/hsr_manifest_bridge.rs`, zero new Cargo
dependencies, `#![forbid(unsafe_code)]`, `wasm32`-clean `--lib`, strictly
offline and pure ASCII).

## Live Manifest Audit Summary

Source (read-only): `/home/luluco/code/hsr_by_brando/audio/cast_manifest.yaml`
(`schema_version: '1.0'`).

| Metric | Count | Status |
| --- | --- | --- |
| Total `cast:` entries | `150` | Parsed cleanly |
| `voice_type: cloned` | `95` | All flagged `non_commercial_only: true` |
| `voice_type: design` | `49` | `31` commercial-eligible, `18` flagged `non_commercial_only: true` |
| `voice_type: preset` | `6` | All `non_commercial_only: false` |
| `voice_type` unknown/missing | `0` | Clean |
| `non_commercial_only: true` | `113` | Blocked under `DistributionProfile::Commercial` |
| `non_commercial_only: false` | `37` | Eligible under `DistributionProfile::Commercial` |
| Missing `non_commercial_only` flag | `0` | Clean |
| Default fallback matches locked UUID | `true` | `00613a3b-6460-4b4c-81df-13b06418310e` |
| Unflagged `cloned` speakers | `0` | Clean |
| Missing/mismatched `fallback_voice_id` | `0` | Clean |
| Missing/empty OmniVoice `design_prompt` | `0` | Clean |
| Runtime spoiler-firewall redactions | `3` | Scrubbed before output |
| Audit gate (`ok`) | `true` | Zero blocking errors |

Locked Commercial fallback UUID: `00613a3b-6460-4b4c-81df-13b06418310e`
(`Aha - Calibre narrator`).

## Cross-Profile Audit Findings

1. All `95` wiki-cloned voices satisfy the dual-profile invariant
   (`non_commercial_only: true`, non-empty `design_prompt`, locked
   `fallback_voice_id`).
2. `18` entries with `voice_type: design` also carry
   `non_commercial_only: true` (`screwllum`, `dan_shu`, `qingzu`,
   `todd_riordan`, `phantylia`, `fersman`, `gopher_wood`, `mikhail`,
   `siobhan`, `sam`, `lygus`, `krateros`, `caenis`, `mem`, `zandar`,
   `irontomb`, `terravox`, `cyrene_demiurge`). Because they are already
   `design`-backed rather than `cloned`, they are candidates for future
   licensing review and possible promotion to Commercial-eligible status once
   cleared upstream.
3. Under `DistributionProfile::Commercial`, `audit_catalog` fails closed on
   all `113` entries carrying `non_commercial_only: true`, and
   `resolve_voice_with_commercial_fallback` substitutes the locked narrator
   UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) alongside each entry's
   `design_prompt`.
4. Runtime spoiler firewall: `3` entries in the live manifest triggered
   case-insensitive redaction of the restricted v4.x narrator alias. The
   bridge replaces matched tokens with `[REDACTED]` and never prints the
   redacted entry identifiers or token in text reports, JSON reports, or docs.

## Clean-Room Commercial Onboarding Stubs (7 Newly Hydrated Speakers)

All 7 newly hydrated speakers are currently absent as exact entries in
`cast_manifest.yaml` (base entries `aventurine`, `robin`, and `herta` exist;
their variants/full-form entries do not). Each stub below carries:

- `voice_type: cloned`
- `non_commercial_only: true` (wiki-cloned reference gate)
- `voice_id: null` (no fabricated clone UUID)
- `fallback_voice_id: 00613a3b-6460-4b4c-81df-13b06418310e`
- Original pure-ASCII OmniVoice `design_prompt` for clean-room Commercial
  synthesis

| Speaker ID | Display Name | Existing Base Entry | Clean-Room OmniVoice `design_prompt` |
| --- | --- | --- | --- |
| `aventurine_waveflair` | Aventurine Waveflair | `aventurine` | Smooth confident young man with light baritone-tenor polish, buoyant wry phrasing, relaxed coastal warmth, and crisp playful timing that steadies under pressure. |
| `fugue` | Fugue | None | Graceful adult woman with poised warm alto-mezzo timbre, measured unhurried diction, faint wistful stillness beneath courteous poise, and clean resonant phrasing. |
| `luka` | Luka | None | Energetic young man with bright sturdy tenor-baritone voice, earnest punchy rhythm, candid streetwise warmth, and steady determination during quieter lines. |
| `lukacs` | Lukacs | None | Grounded adult man with firm clear baritone register, disciplined economical cadence, dry practical honesty, and calm protective weight without theatrical boom. |
| `lynx` | Lynx | None | Quiet young woman with soft clear mezzo register, calm observant pacing, dry understated humor, and steady matter-of-fact composure suited to field notes. |
| `robin_summeretto` | Robin Summeretto | `robin` | Bright lyrical young woman with airy soprano-mezzo warmth, gentle buoyant cadence, clear polished articulation, and sunlit optimism that stays grounded in dialogue. |
| `the_herta` | The Herta | `herta` | Commanding adult woman with crystalline cool alto-mezzo tone, brisk razor-precise articulation, unbothered aristocratic poise, and wry amused impatience. |

Generate the ready-to-review YAML block offline with:

```text
ef-wiki-voices audit-hsr-manifest \
  --manifest /home/luluco/code/hsr_by_brando/audio/cast_manifest.yaml \
  --include-stubs \
  --format text
```

## Verification Commands

Run inside the repo dev shell with bounded build jobs (`CARGO_BUILD_JOBS=2` and
`-j 2`):

```text
CARGO_BUILD_JOBS=2 cargo fmt -p ef-wiki-voice-catalog -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-wiki-voice-catalog --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown --lib -p ef-wiki-voice-catalog
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-wiki-voice-catalog
```
