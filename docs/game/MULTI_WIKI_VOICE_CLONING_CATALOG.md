# Multi-Wiki Voice Cloning Catalog (`ef-wiki-voice-catalog`)

Pure-Rust, offline-first library and declarative `clap 4.6` CLI
(`ef-wiki-voices`) for planning polite multi-wiki character voice-over harvests,
generating shell-safe 24 kHz mono PCM WAV normalization commands, scoring
candidate reference clips, pairing cleaned transcripts, deduplicating content via
FIPS 180-4 SHA-256, and enforcing dual-profile (`NonCommercial` vs
`Commercial`) voice licensing gates.

## Safety and Offline Guarantees

- Strictly offline-by-default: `HarvestPolicy::default()` sets `online = false`
  and rejects all harvest plans unless explicitly opted into.
- Polite rate-limit floor: every online harvest plan enforces
  `rate_limit_ms >= 400` and bounded `max_per_char` in `1..=500`.
- Never executes HTTP requests or spawns subprocesses.
- Never stores or commits `.ogg`, `.wav`, or other third-party audio binaries.
- `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown` compatible `--lib`, and
  pure-ASCII source files, text output, and documentation.
- Strict spoiler firewall enforced across all code, docs, and tests.

## Supported Wiki Sources

| Slug | Franchise | Host | Default Templates |
| --- | --- | --- | --- |
| `hsr` | Honkai: Star Rail | `honkai-star-rail.fandom.com` | `{character}/Voice-Overs`, `{character}/Dialogue` |
| `gi` | Genshin Impact | `genshin-impact.fandom.com` | `{character}/Voice-Overs`, `{character}/Dialogue` |
| `zzz` | Zenless Zone Zero | `zenless-zone-zero.fandom.com` | `{character}/Voice-Overs`, `{character}/Combat/Voice-Overs` |
| `wuwa` | Wuthering Waves | `wutheringwaves.fandom.com` | `{character}/Voicelines`, `{character}/Voice-Overs` |

Filename filtering (`is_english_voice_filename`):

- Allows `ogg`, `oga`, `wav`, and `flac` extensions.
- Rejects SFX, BGM, OST, ambience, foley, and UI tokens.
- Rejects non-English voice tokens (`VO_JA_`, `VO_ZH_`, `VO_KO_`, `_jp_`,
  `_cn_`, `_kr_`, and similar markers).
- Requires an explicit English voice prefix or marker.

## Normalization Spec and Clip Quality Scoring

Default `NormalizationSpec` targets reference WAVs for voice cloning:

- Sample rate: `24000 Hz`
- Channels: `1` (mono)
- Codec: `pcm_s16le`
- Filter chain: `highpass=f=80,loudnorm=I=-16.0:TP=-1.5:LRA=11.0`

`build_ffmpeg_command` emits a literal argv vector for
`std::process::Command::new(&cmd.program).args(&cmd.args)`. It rejects empty
paths, control/NUL characters, and leading `-` option injection.

`score_clip` classifies clips into `CloneClipQuality`:

- `Accept`: duration `3.0..=15.0 s`, `snr_db >= 18.0`, `silence_ratio <= 0.45`,
  and `clipped_sample_ratio <= 0.005`.
- `Trim`: meets SNR and clipping limits, with duration in `(15.0, 45.0] s` or
  silence ratio in `(0.45, 0.70]`.
- `Reject`: non-finite metrics, too short (`< 3.0 s`), too long (`> 45.0 s`),
  low SNR, excessive silence (`> 0.70`), or clipping.

`clean_wiki_transcript` strips HTML comments, nested `{{...}}` templates,
stage-direction brackets `[...]`, `<ref>` blocks, remaining HTML tags, wiki
bold/italic quotes, and redundant whitespace while unwrapping `[[Target|Label]]`
links to display text.

## Dual-Profile Licensing Invariant and SHA-256 Dedup

- Every `WikiCloned` entry MUST set `non_commercial_only: true`.
- Every `VoiceCastEntry` MUST define:
  - A non-empty OmniVoice `design_prompt`.
  - The locked commercial narrator fallback UUID
    `00613a3b-6460-4b4c-81df-13b06418310e` (`Aha - Calibre narrator`).
- `DistributionProfile::NonCommercial` allows flagged `WikiCloned` voices.
- `DistributionProfile::Commercial` fails closed on `WikiCloned` and
  `non_commercial_only` voices. Use `resolve_voice_with_commercial_fallback`
  only when explicitly substituting the locked narrator UUID and
  `design_prompt`.
- Pure-Rust FIPS 180-4 SHA-256 (`sha256_bytes`, `sha256_hex`) detects duplicate
  clip content across speakers and franchises without external crypto crates.

## CLI Reference (`ef-wiki-voices`)

```text
ef-wiki-voices sources [--format text|json]
ef-wiki-voices plan-harvest --wiki hsr|gi|zzz|wuwa|all --character <name> [--online] [--rate-ms <n>] [--max-per-char <n>] [--format text|json]
ef-wiki-voices audit --manifest <path> [--profile commercial|non-commercial] [--format text|json]
ef-wiki-voices normalize-cmd --input <path> --output <path> [--format text|json]
```

Examples:

```text
ef-wiki-voices sources --format text
ef-wiki-voices plan-harvest --wiki hsr --character Stelle --online --rate-ms 400
ef-wiki-voices audit --manifest catalog.json --profile commercial --format json
ef-wiki-voices normalize-cmd --input raw/sample.ogg --output out/sample.wav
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
