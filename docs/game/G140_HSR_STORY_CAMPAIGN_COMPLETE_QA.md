# G140.138 -- Story Campaign Complete DAG, Progression, and Spoiler Firewall QA

Integration QA for `ef-hsr-story-campaign-complete` verifying the 23-volume campaign
DAG, 51-act progression and unlock bounds, 416-card unique linkage, canonical
protagonist Stelle voice entry, v4.x spoiler-firewall enforcement, fail-closed
commercial blocking, and deterministic showcase reports.

## Added Tests

File: `crates/ef-hsr-story-campaign-complete/tests/g140_hsr_story_campaign_complete_qa_tests.rs`

1. `campaign_dag_volumes_acts_and_unique_card_linkage`: verifies 7 main books, 16
   novellas, 51 unique acts, acyclic/valid prerequisite references, and 416 unique
   planar card IDs.
2. `progression_unlock_bounds_stelle_canon_and_spoiler_firewall`: verifies canonical
   Stelle presence in `OfflineVoiceManifest`, Book 1 initial gating, boss-gate
   enforcement, replay XP idempotency, spoiler-firewall leak detection (using a
   `concat!`-assembled probe), and fail-closed unbacked commercial clone blocking.
3. `complete_campaign_showcase_determinism_and_json_roundtrip`: verifies deterministic
   repeat `run_story_campaign_complete_showcase()` digests, all readiness flags, and
   pure-ASCII JSON round-trip.
