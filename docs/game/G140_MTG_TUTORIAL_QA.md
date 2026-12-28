# G140 MTG Tutorial QA

Integration QA suite `crates/ef-mtg-tutorial/tests/g140_mtg_tutorial_qa_tests.rs`
validates three contracts strictly through the public API of `ef-mtg-tutorial`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Five-lesson HSS curriculum sequence, completion idempotency, and hint formatting**:
   Walks all five `LessonId::ALL` lessons verifying pure-ASCII titles, settings, speakers,
   step IDs, prompt headlines, and recovery hints; checks deduplicated completion tracking,
   live `GuidanceLevel` switching, and snapshot JSON round-tripping.
2. **Commander scenario deck APNAP, tax, color identity, and digest bounds**:
   Checks `apnap_seating_order` cycling four distinct seats across `0..=255`, saturating
   `commander_tax_mana`, WUBRG subset checks, completion ratio clamping, full 12-step
   completion to `MAX_COMPLETION_BPS`, `InvalidStepIndex` / `AlreadyCompleted` / `Incorrect`
   responses with pure-ASCII hints, and 16-hex-char `digest_hex` determinism and sensitivity.
3. **Adaptive guidance thresholds**:
   Verifies `CoachOnDemand` waking at `COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD`,
   `AskedForHint`, `RequestedRewind` clearing recovery state, and `ContextualHints`
   hesitation threshold gating.
