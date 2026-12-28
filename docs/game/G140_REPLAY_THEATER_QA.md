# G140 Replay Theater QA

Integration QA report for `crates/ef-replay-theater-format`, implemented in
`crates/ef-replay-theater-format/tests/g140_replay_theater_qa_tests.rs`.

## Scope

1. **Per-seat hidden-info redaction and closed-decklist matrix**:
   - Verifies `ReplayViewScope::BroadcastSpectator` omits all private hand,
     library, and face-down exile cards while keeping public counts exact.
   - Verifies `ReplayViewScope::Seat(viewer)` across seats `0..4` exposes only
     the viewer's own hand and face-down exile, never libraries or opponents'
     private zones, and passes `verify_no_hidden_leak` (which fails closed on
     tampered frames).
   - Verifies `ReplayViewScope::PostGameJudge` fails closed before match end and
     unlocks full zones post-game.
   - Checks `project_closed_decklist_seat` and `closed_replay_exposure` across
     all 4 seats and both open/closed decklist settings.
2. **Monotonic scrubber seeking, boundary clamping, and frame guard**:
   - Verifies `verify_all_ticks_seek_parity` across a 48-frame archive with
     keyframe interval 4 (`max_keyframe_probes <= 6`).
   - Verifies ascending/descending tick resolution across tick gaps, saturating
     `step_forward(usize::MAX)` / `step_backward(usize::MAX)` clamping, and
     non-mutating fail-closed `SeekOutOfRange` / `FrameIndexOutOfRange` errors.
   - Verifies `ReplayFrameGuard` strict sequence ordering, non-decreasing
     timestamps, frame-count cap, and Book 1-4B spoiler commentary scrubbing.
3. **Deterministic serialization, digest integrity, and chunk bounds**:
   - Confirms byte-for-byte identical binary, JSON, and FNV-1a digest outputs
     across repeated archive builds and round-trip decoding.
   - Verifies `win_prob_bps` sums to `10_000` bps on initial and every delta frame.
   - Verifies fail-closed rejection on payload bit-flips (`DigestMismatch`),
     re-signed header mismatches (`HeaderBodyMismatch`), CRC-32 mismatches
     (`ChecksumMismatch`), and non-monotonic chunk sequences.
4. **Commander privacy, Ante integrity manifest, and commentary scrub**:
   - Confirms Book 1-4B spoiler scrubbing, Book 5A unlock behavior, closed
     decklist privacy scrubbing, and deterministic zero-starter/design-loss
     Ante integrity manifests.
