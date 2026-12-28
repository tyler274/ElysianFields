# `ef-replay-match-theater` Scrub, Fog-of-War, and Digest QA

Integration QA summary for `crates/ef-replay-match-theater/tests/g140_replay_match_theater_qa_tests.rs`.

## Verified Invariants

- **Bounded scrubbing and monotonic timelines**: verifies `BoundedScrubCursor` rejects empty timelines and out-of-bounds seeks while clamping `i64::MIN`/`i64::MAX` scrub deltas, and `PlaybackCursor` enforces non-decreasing ticks and strictly increasing sequence numbers with safe seek/rewind bounds.
- **Per-seat Fog-of-War isolation**: confirms live replays reject `PerspectiveMode::Omniscient` (`OmniscientDisallowedWhileLive`) and invalid seat indices, `SpectatorPublic` hides all private hands with a deterministic non-zero digest, every `Seat(n)` sees strictly its own hand across all 4 seats, and finalized replays unlock `Omniscient`.
- **Anti-tamper envelope, auto-bookmarks, and showcase determinism**: verifies `encode_signed_theater_payload` / `verify_signed_theater_payload` round-trips, constant-time equality helpers, fail-closed rejection on bit-flips, truncation, and bad magic, exact threshold triggers in `collect_auto_bookmarks`, and deterministic pure-ASCII `showcase_replay_match_theater()`.
