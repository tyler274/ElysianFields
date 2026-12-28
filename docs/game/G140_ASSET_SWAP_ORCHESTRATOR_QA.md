# `ef-asset-swap-orchestrator` Atomic Rollback, Epoch, and License Gate QA

Integration QA summary for `crates/ef-asset-swap-orchestrator/tests/g140_asset_swap_orchestrator_qa_tests.rs`.

## Verified Contracts

- **Atomic swap/rollback and monotonic epoch**: verifies failed swaps restore the active handle cleanly with zero pending/backup leftovers, duplicate handles fail closed without mutating epoch or slots, successful commits advance `epoch` monotonically, and `u64::MAX` epochs fail closed with `SwapEpochOverflow`.
- **Slot capacity and release guards**: checks `clamp_swap_slot_cap_pure` clamping into `1..=MAX_SWAP_SLOTS_CAP`, fail-closed `InvalidSlotCap`, `SlotOutOfRange`, `DuplicateHandle`, and double-release `SlotNotReserved` errors.
- **Commercial license gating and narrator fallback UUID**: verifies `LOCKED_NARRATOR_FALLBACK_UUID` matches `COMMERCIAL_FALLBACK_NARRATOR_UUID` and `COMMERCIAL_NARRATOR_FALLBACK_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`), `starter_unified_registry()` passes `Dev` and fails closed in `Commercial`, `format_swap_plan_text` is deterministic and pure ASCII, clean-room records pass `Commercial`, and tampered fallback UUIDs fail closed.
