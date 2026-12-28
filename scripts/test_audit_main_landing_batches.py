#!/usr/bin/env python3
"""Stdlib unit tests for scripts/audit_main_landing_batches.py."""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

SCRIPT_PATH = Path(__file__).resolve().parent / "audit_main_landing_batches.py"
SPEC = importlib.util.spec_from_file_location("audit_main_landing_batches", SCRIPT_PATH)
assert SPEC is not None and SPEC.loader is not None
MOD = importlib.util.module_from_spec(SPEC)
sys.modules["audit_main_landing_batches"] = MOD
SPEC.loader.exec_module(MOD)


class AuditMainLandingBatchesTests(unittest.TestCase):
    def test_collect_bevy_features_covers_sections_targets_and_feature_table(self) -> None:
        manifests = [
            {
                "dependencies": {
                    "bevy": {"workspace": True, "features": ["std", "bevy_state"]},
                },
                "dev-dependencies": {
                    "bevy": {"workspace": True, "features": ["bevy_asset"]},
                },
                "target": {
                    'cfg(target_arch = "wasm32")': {
                        "dependencies": {
                            "bevy": {"workspace": True, "features": ["bevy_ui"]},
                        }
                    }
                },
                "features": {
                    "bevy-plugin": ["dep:bevy", "bevy/bevy_audio", "bevy/wav"],
                },
            }
        ]
        feats = MOD.collect_bevy_features_from_manifests(manifests)
        self.assertEqual(
            feats,
            {"std", "bevy_state", "bevy_asset", "bevy_ui", "bevy_audio", "wav"},
        )

    def test_diff_cargo_lock_external_partitions_added_removed_changed(self) -> None:
        base_lock = {
            "package": [
                {"name": "local-a", "version": "0.1.0"},
                {"name": "serde", "version": "1.0.229", "source": "registry+crates.io"},
                {"name": "old-ext", "version": "0.2.0", "source": "registry+crates.io"},
            ]
        }
        head_lock = {
            "package": [
                {"name": "local-a", "version": "0.1.0"},
                {"name": "local-b", "version": "0.1.0"},
                {"name": "serde", "version": "1.0.230", "source": "registry+crates.io"},
                {"name": "bevy_feathers", "version": "0.20.1", "source": "registry+crates.io"},
            ]
        }
        diff = MOD.diff_cargo_lock_external(base_lock, head_lock)
        self.assertEqual(diff["base_external_names"], 2)
        self.assertEqual(diff["head_external_names"], 2)
        self.assertEqual(diff["added_names"], {"bevy_feathers": ["0.20.1"]})
        self.assertEqual(diff["removed_names"], {"old-ext": ["0.2.0"]})
        self.assertEqual(
            diff["version_changed_names"],
            {"serde": {"base": ["1.0.229"], "head": ["1.0.230"]}},
        )

    def test_classify_new_crates_distinguishes_all_five_tiers(self) -> None:
        base_bevy = {"std", "bevy_state"}
        base_ext = {"serde", "thiserror", "bevy_replicon"}
        all_local = {
            "ef-hoyo-model-catalog",
            "ef-hoyo-import",
            "ef-targeting-arrow-ux",
            "ef-table-chat-whispers",
            "ef-replicon-commander-sync",
            "ef-bevy-rules-ecs",
            "ef-bevy-table-3d",
            "ef-brand-new-ext-crate",
        }
        existing_manifests = {
            "ef-bevy-table-3d": {
                "package": {"name": "ef-bevy-table-3d"},
                "features": {"3d-pbr": ["bevy/bevy_pbr", "bevy/bevy_gltf"]},
            }
        }
        added_manifests = {
            "ef-hoyo-model-catalog": (
                "crates/ef-hoyo-model-catalog",
                {"package": {"name": "ef-hoyo-model-catalog"}, "dependencies": {"serde": {"workspace": True}}},
            ),
            "ef-hoyo-import": (
                "crates/ef-hoyo-import",
                {
                    "package": {"name": "ef-hoyo-import"},
                    "dependencies": {
                        "ef-hoyo-model-catalog": {"workspace": True},
                        "serde": {"workspace": True},
                    },
                },
            ),
            "ef-targeting-arrow-ux": (
                "crates/ef-targeting-arrow-ux",
                {
                    "package": {"name": "ef-targeting-arrow-ux"},
                    "dependencies": {
                        "bevy": {"workspace": True, "optional": True, "features": ["std", "bevy_gizmos"]},
                    },
                },
            ),
            "ef-table-chat-whispers": (
                "crates/ef-table-chat-whispers",
                {
                    "package": {"name": "ef-table-chat-whispers"},
                    "dependencies": {
                        "bevy": {"workspace": True, "optional": True, "features": ["std", "bevy_feathers"]},
                    },
                },
            ),
            "ef-replicon-commander-sync": (
                "crates/ef-replicon-commander-sync",
                {
                    "package": {"name": "ef-replicon-commander-sync"},
                    "dependencies": {
                        "bevy": {"workspace": True, "features": ["std", "bevy_state"]},
                        "bevy_replicon": {"workspace": True},
                        "ef-table-chat-whispers": {"workspace": True},
                    },
                },
            ),
            "ef-bevy-rules-ecs": (
                "crates/ef-bevy-rules-ecs",
                {
                    "package": {"name": "ef-bevy-rules-ecs"},
                    "dependencies": {
                        "bevy": {"workspace": True, "features": ["std", "bevy_state"]},
                        "ef-replicon-commander-sync": {"workspace": True},
                    },
                    "dev-dependencies": {
                        "ef-bevy-table-3d": {"workspace": True, "features": ["3d-pbr"]},
                    },
                },
            ),
            "ef-brand-new-ext-crate": (
                "crates/ef-brand-new-ext-crate",
                {
                    "package": {"name": "ef-brand-new-ext-crate"},
                    "dependencies": {"fancy_new_dep": {"workspace": True}},
                },
            ),
        }
        forbid_map = {name: True for name in added_manifests}
        classified = {
            c.name: c
            for c in MOD.classify_new_crates(
                added_manifests=added_manifests,
                existing_manifests=existing_manifests,
                base_bevy_features=base_bevy,
                base_external_names=base_ext,
                all_local_names=all_local,
                forbid_unsafe_map=forbid_map,
            )
        }

        self.assertEqual(classified["ef-hoyo-model-catalog"].classification, "fast_lane_leaf")
        self.assertEqual(classified["ef-hoyo-model-catalog"].batch_id, "PR-144")

        self.assertEqual(classified["ef-hoyo-import"].classification, "fast_lane_chained")
        self.assertEqual(classified["ef-hoyo-import"].batch_id, "PR-144")

        self.assertEqual(classified["ef-targeting-arrow-ux"].classification, "fast_lane_verify_locked")
        self.assertEqual(classified["ef-targeting-arrow-ux"].batch_id, "PR-147")

        self.assertEqual(classified["ef-table-chat-whispers"].classification, "external_lockfile_trigger")
        self.assertEqual(classified["ef-table-chat-whispers"].batch_id, "PR-148")

        self.assertEqual(classified["ef-replicon-commander-sync"].classification, "blocked_by_unlanded_trigger")
        self.assertEqual(classified["ef-replicon-commander-sync"].batch_id, "PR-149")

        self.assertEqual(classified["ef-bevy-rules-ecs"].classification, "blocked_by_unlanded_trigger")
        self.assertEqual(classified["ef-bevy-rules-ecs"].batch_id, "PR-149")
        self.assertIn("ef-bevy-table-3d/3d-pbr->bevy/bevy_pbr", classified["ef-bevy-rules-ecs"].dev_dep_external_features)

        self.assertEqual(classified["ef-brand-new-ext-crate"].classification, "external_lockfile_trigger")
        self.assertEqual(classified["ef-brand-new-ext-crate"].new_non_bevy_external_deps, ("fancy_new_dep",))

    def test_build_landing_batches_are_ordered_pr144_to_pr152(self) -> None:
        batches = MOD.build_landing_batches([])
        ids = [b.batch_id for b in batches]
        self.assertEqual(
            ids,
            [
                "PR-144",
                "PR-145",
                "PR-146",
                "PR-147",
                "PR-148",
                "PR-149",
                "PR-150",
                "PR-151",
                "PR-152",
            ],
        )


if __name__ == "__main__":
    unittest.main()
