# G140 Desktop Hub Audit

Audit of `crates/ef-arena-bevy-gui/src/desktop_hub.rs` with focused regression
tests in `crates/ef-arena-bevy-gui/tests/g140_desktop_hub_audit_tests.rs`.

## Findings & Fix

1. **Pure-ASCII labels**: PASS
   - Verified `crates/ef-arena-bevy-gui/src/desktop_hub.rs` contains zero
     non-ASCII bytes.
   - Verified rendered `Text` nodes across `None`, `StoryCampaign`, `Glossary`,
     `Tutorial`, and `PerfHud` overlay tabs are strictly pure ASCII.
2. **Hub-tab switching state cleanup (added)**:
   - Previously callers mutated `hub.active_tab` directly without clearing
     transient per-tab feedback or tabletop hover previews.
   - Added `DesktopModeHubResource::switch_tab(&mut self, next: DesktopHubTab)`
     and `close_overlay(&mut self)`:
     - Idempotent no-op when `next == self.active_tab`.
     - Clears `hub_status_message` and `last_coach_tip` on tab changes.
     - Clears `last_tutorial_hint` when leaving `Tutorial`, and
       `glossary_query` when leaving `Glossary`.
     - Clears `hovered_hand_card_id`, `auto_tap_highlight_ids`, and
       `last_auto_tap_preview` when opening an overlay tab so tabletop previews
       cannot bleed underneath.
     - Preserves persistent state (`story`, `roguelike`, `tutorial`,
       `selected_story_chapter`, `explain_depth`, `perf_hud`).
3. **Zero `B0004` hierarchy warnings**: PASS
   - Verified zero `VIS_B0004` / `NODE_B0004` violations across all tested tabs
     in `build_headless_arena_app`.
4. **Viewport clamping across `1440x900` and `1280x720`**: PASS
   - `spawn_desktop_hub_overlay` uses percentage-clamped sizing
     (`width: 96%`, `max_height: 92%`, `Overflow::scroll_y()`) inside a
     full-bleed backdrop (`padding: 18px`), fitting both `1440x900` and
     `1280x720`.
5. **External-crate finding (not edited here)**:
   - `crates/ef-arena-onboarding-quests/src/bevy_plugin.rs` (lines 358 and 459)
     spawns `Narrator Fallback: {FRAME_NARRATOR_NAME} ({voice_id})` containing a
     `U+00B7` middle dot inside `FRAME_NARRATOR_NAME`, which appears in the
     full headless app tree outside `desktop_hub.rs`.
