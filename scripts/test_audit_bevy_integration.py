#!/usr/bin/env python3
"""Unit tests for scripts/audit_bevy_integration.py (stdlib unittest only)."""

from __future__ import annotations

import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import audit_bevy_integration as abi  # noqa: E402


def _write_file(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def _make_crate(
    root: Path,
    name: str,
    *,
    deps: dict[str, str] | None = None,
    dev_deps: dict[str, str] | None = None,
    features: dict[str, list[str]] | None = None,
    lib_rs: str = "",
    main_rs: str | None = None,
) -> None:
    crate_dir = root / "crates" / name
    lines = [
        "[package]",
        f'name = "{name}"',
        'version = "0.1.0"',
        'edition = "2024"',
        "",
    ]
    if features:
        lines.append("[features]")
        for fname, fvals in features.items():
            encoded = ", ".join(f'"{v}"' for v in fvals)
            lines.append(f"{fname} = [{encoded}]")
        lines.append("")
    if deps:
        lines.append("[dependencies]")
        for k, v in deps.items():
            lines.append(f"{k} = {v}")
        lines.append("")
    if dev_deps:
        lines.append("[dev-dependencies]")
        for k, v in dev_deps.items():
            lines.append(f"{k} = {v}")
        lines.append("")
    _write_file(crate_dir / "Cargo.toml", "\n".join(lines))
    _write_file(crate_dir / "src" / "lib.rs", lib_rs)
    if main_rs is not None:
        _write_file(crate_dir / "src" / "main.rs", main_rs)


def _write_workspace(root: Path, members: list[str]) -> None:
    encoded = "\n".join(f'    "crates/{m}",' for m in members)
    _write_file(
        root / "Cargo.toml",
        f"[workspace]\nresolver = \"3\"\nmembers = [\n{encoded}\n]\n",
    )


class TestStripRustCommentsAndStrings(unittest.TestCase):
    def test_strips_comments_and_strings_preserving_newlines(self) -> None:
        src = (
            "// impl Plugin for CommentedOut {}\n"
            "/* outer /* nested impl Plugin for Nested {} */ still comment */\n"
            'let s = "impl Plugin for StringLiteral {}";\n'
            "impl Plugin for RealPlugin {}\n"
        )
        cleaned = abi.strip_rust_comments_and_strings(src)
        self.assertNotIn("CommentedOut", cleaned)
        self.assertNotIn("Nested", cleaned)
        self.assertNotIn("StringLiteral", cleaned)
        self.assertIn("impl Plugin for RealPlugin", cleaned)
        self.assertEqual(cleaned.count("\n"), src.count("\n"))


class TestDomainInference(unittest.TestCase):
    def test_known_edge_case_names_classify_accurately(self) -> None:
        cases = {
            "ef-deck-share-diff-ux": "headless_viewmodel_ux",
            "ef-arena-client-ux": "headless_viewmodel_ux",
            "ef-live-client-loop": "game_modes_session",
            "ef-gpu-golden": "testing_formal",
            "ef-commander-deck-harvester": "data_ingest_corpus",
            "ef-card-assets": "tooling_cli_pipeline",
            "ef-mtg-rules": "game_rules_core",
            "ef-formal-proofs": "testing_formal",
            "ef-hsr-set-herta-belobog": "card_sets_content",
            "ef-clinic-domain": "non_game_legacy",
        }
        for crate_name, expected in cases.items():
            with self.subTest(crate=crate_name):
                self.assertEqual(abi._infer_headless_domain(crate_name), expected)


class TestAuditWorkspace(unittest.TestCase):
    def test_classifies_tier_a_b_and_c_honestly(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            members = [
                "ef-mtg-rules",
                "ef-formal-proofs",
                "ef-arena-gui-state",
                "ef-clinic-domain",
                "ef-clinic-client",
                "ef-arena-bevy-gui",
                "ef-live-child-plugin",
                "ef-game-app",
                "ef-bevy-table-3d",
                "ef-solari-lighting",
                "ef-virtual-geometry",
                "ef-gpu-offscreen",
                "ef-audio-director",
                "ef-mystery-plugin",
            ]
            _write_workspace(root, members)

            _make_crate(root, "ef-mtg-rules")
            _make_crate(root, "ef-formal-proofs")
            _make_crate(root, "ef-arena-gui-state")
            _make_crate(root, "ef-clinic-domain")
            _make_crate(
                root,
                "ef-clinic-client",
                deps={"bevy": '{ version = "0.20.1", features = ["std", "bevy_ui"] }'},
                lib_rs="pub struct ClinicPlugin; impl Plugin for ClinicPlugin {}",
            )
            _make_crate(
                root,
                "ef-live-child-plugin",
                deps={"bevy": '{ version = "0.20.1", features = ["std", "bevy_pbr"] }'},
                lib_rs="pub struct LiveChildPlugin; impl bevy::app::Plugin for LiveChildPlugin {}",
            )
            _make_crate(
                root,
                "ef-arena-bevy-gui",
                deps={
                    "bevy": '{ version = "0.20.1", features = ["std", "bevy_ui"] }',
                    "ef-mtg-rules": '{ path = "../ef-mtg-rules" }',
                    "ef-arena-gui-state": '{ path = "../ef-arena-gui-state" }',
                    "ef-live-child-plugin": '{ path = "../ef-live-child-plugin" }',
                },
                features={"native-window": ["bevy/bevy_render", "bevy/bevy_ui_render"]},
                lib_rs=(
                    "use ef_mtg_rules;\n"
                    "pub struct ArenaBevyGuiPlugin;\n"
                    "impl Plugin for ArenaBevyGuiPlugin {}\n"
                    "pub fn run_native_arena_gui_with_deck() {\n"
                    "    app.add_plugins((ArenaBevyGuiPlugin, LiveChildPlugin));\n"
                    "}\n"
                ),
            )
            _make_crate(
                root,
                "ef-game-app",
                deps={
                    "bevy": '{ version = "0.20.1", features = ["std"] }',
                    "ef-arena-bevy-gui": '{ path = "../ef-arena-bevy-gui" }',
                },
                lib_rs="// doc comment: impl Plugin for FakePlugin {}",
                main_rs="fn main() { ef_arena_bevy_gui::run_native_arena_gui_with_deck(); }",
            )
            _make_crate(
                root,
                "ef-bevy-table-3d",
                deps={"bevy": '{ version = "0.20.1", features = ["std", "bevy_state"] }'},
                lib_rs="pub struct Tabletop3dRuntimePlugin; impl Plugin for Tabletop3dRuntimePlugin {}",
            )
            _make_crate(
                root,
                "ef-solari-lighting",
                deps={"bevy": '{ version = "0.20.1", features = ["bevy_light"] }'},
                lib_rs="pub fn lighting_budget() {}",
            )
            _make_crate(
                root,
                "ef-virtual-geometry",
                deps={},
                lib_rs="pub fn meshlet_dag() {}",
            )
            _make_crate(
                root,
                "ef-gpu-offscreen",
                deps={"wgpu": '"30.0.2"'},
                lib_rs="pub fn run_wgpu() {}",
            )
            _make_crate(
                root,
                "ef-audio-director",
                deps={},
                lib_rs="pub fn duck_db() {}",
            )
            _make_crate(
                root,
                "ef-mystery-plugin",
                deps={"bevy": '{ version = "0.20.1", features = ["std"] }'},
                lib_rs="pub struct MysteryPlugin; impl Plugin for MysteryPlugin {}",
            )

            report = abi.audit_workspace(root)
            by_name = {c.name: c for c in report.crates}

            self.assertEqual(report.total_workspace_members, len(members))
            self.assertEqual(report.unlisted_crate_dirs, [])
            self.assertEqual(report.missing_member_dirs, [])
            self.assertFalse(report.strict_ok)

            # Tier A checks
            self.assertEqual(by_name["ef-mtg-rules"].tier, "A")
            self.assertEqual(by_name["ef-mtg-rules"].sub_status, "A_wired_core")
            self.assertTrue(by_name["ef-mtg-rules"].called_by_live_gui)

            self.assertEqual(by_name["ef-arena-gui-state"].tier, "A")
            self.assertEqual(by_name["ef-arena-gui-state"].sub_status, "A_standalone_core")
            self.assertFalse(by_name["ef-arena-gui-state"].called_by_live_gui)

            self.assertEqual(by_name["ef-formal-proofs"].tier, "A")
            self.assertEqual(by_name["ef-formal-proofs"].sub_status, "A_standalone_core")

            self.assertEqual(by_name["ef-clinic-domain"].tier, "A")
            self.assertEqual(by_name["ef-clinic-domain"].sub_status, "A_dormant_non_game")

            # Tier B checks (direct + transitively registered in live App)
            self.assertEqual(by_name["ef-arena-bevy-gui"].tier, "B")
            self.assertEqual(by_name["ef-arena-bevy-gui"].sub_status, "B_live_wired")
            self.assertIn("bevy_render", by_name["ef-arena-bevy-gui"].bevy_features)

            self.assertEqual(by_name["ef-live-child-plugin"].tier, "B")
            self.assertEqual(by_name["ef-live-child-plugin"].external_add_plugins_callers, ["ef-arena-bevy-gui"])
            self.assertIn("ef-live-child-plugin", report.upstream_feature_adoption["bevy_pbr"])

            # Tier C checks
            self.assertEqual(by_name["ef-game-app"].tier, "C")
            self.assertEqual(by_name["ef-game-app"].sub_status, "C_host_missing_plugins")
            self.assertEqual(by_name["ef-game-app"].plugin_impls, [])

            self.assertEqual(by_name["ef-clinic-client"].tier, "C")
            self.assertEqual(by_name["ef-clinic-client"].sub_status, "C_dormant_non_game_plugin")

            self.assertEqual(by_name["ef-bevy-table-3d"].tier, "C")
            self.assertEqual(by_name["ef-bevy-table-3d"].sub_status, "C_plugin_unwired")

            self.assertEqual(by_name["ef-solari-lighting"].tier, "C")
            self.assertEqual(by_name["ef-solari-lighting"].sub_status, "C_missing_upstream_bevy")
            self.assertIn("bevy_light", by_name["ef-solari-lighting"].upstream_deps)

            self.assertEqual(by_name["ef-virtual-geometry"].tier, "C")
            self.assertEqual(by_name["ef-virtual-geometry"].sub_status, "C_missing_upstream_bevy")

            self.assertEqual(by_name["ef-gpu-offscreen"].tier, "C")
            self.assertIn("wgpu", by_name["ef-gpu-offscreen"].upstream_deps)

            self.assertEqual(by_name["ef-audio-director"].tier, "C")
            self.assertEqual(by_name["ef-audio-director"].sub_status, "C_missing_upstream_bevy")

            self.assertEqual(by_name["ef-mystery-plugin"].tier, "C")
            self.assertEqual(by_name["ef-mystery-plugin"].sub_status, "C_plugin_unwired")

    def test_detects_optional_cargo_features_activating_bevy(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write_workspace(root, ["ef-solari-lighting", "ef-virtual-geometry"])
            _make_crate(
                root,
                "ef-solari-lighting",
                deps={"bevy": '{ version = "0.20.1", features = ["bevy_light"] }'},
                features={"solari-live": ["bevy/bevy_pbr", "bevy/bevy_solari"]},
                lib_rs="pub struct EfSolariLivePlugin; impl Plugin for EfSolariLivePlugin {}",
            )
            _make_crate(
                root,
                "ef-virtual-geometry",
                deps={"bevy": '{ version = "0.20.1", features = ["std"] }'},
                features={"meshlet-live": ["bevy/meshlet", "bevy/bevy_pbr"]},
                lib_rs="pub struct EfVgPlugin; impl Plugin for EfVgPlugin {}",
            )
            report = abi.audit_workspace(root)
            self.assertIn("ef-solari-lighting", report.upstream_feature_adoption["bevy_solari"])
            self.assertIn("ef-solari-lighting", report.upstream_feature_adoption["bevy_pbr"])
            self.assertIn("ef-virtual-geometry", report.upstream_feature_adoption["meshlet"])
            by_name = {c.name: c for c in report.crates}
            # Has required features, still unwired -> C_plugin_unwired (not missing upstream).
            self.assertEqual(by_name["ef-solari-lighting"].sub_status, "C_plugin_unwired")
            self.assertEqual(by_name["ef-virtual-geometry"].sub_status, "C_plugin_unwired")

    def test_detects_unlisted_and_missing_workspace_members(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write_workspace(root, ["ef-mtg-rules", "ef-missing-crate"])
            _make_crate(root, "ef-mtg-rules")
            _make_crate(root, "ef-unlisted-crate")

            report = abi.audit_workspace(root)
            self.assertEqual(report.unlisted_crate_dirs, ["ef-unlisted-crate"])
            self.assertEqual(report.missing_member_dirs, ["crates/ef-missing-crate"])
            self.assertFalse(report.strict_ok)

    def test_cli_json_markdown_strict_and_missing_root(self) -> None:
        # Clean workspace: Tier A + Tier B only -> --strict passes (exit 0)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write_workspace(root, ["ef-mtg-rules", "ef-arena-bevy-gui"])
            _make_crate(root, "ef-mtg-rules")
            _make_crate(
                root,
                "ef-arena-bevy-gui",
                deps={"bevy": '{ version = "0.20.1", features = ["std"] }'},
                lib_rs="pub struct ArenaBevyGuiPlugin; impl Plugin for ArenaBevyGuiPlugin {}",
            )
            # Zero live main.rs entrypoint -> Tier B empty -> strict fails (exit 1)
            err = io.StringIO()
            out = io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                rc = abi.main(["--repo-root", str(root), "--strict"])
            self.assertEqual(rc, 1)

            # Add ef-arena-bevy-gui self-launch via main.rs simulation (without ef-game-app Tier C)
            _write_file(
                root / "crates" / "ef-game-app" / "src" / "main.rs",
                "fn main() { run_native_arena_gui_with_deck(); }",
            )
            # Notice ef-game-app is NOT in workspace members here; remove it from unlisted check
            # by testing --json and --markdown directly on a clean report.
            out_json = io.StringIO()
            with redirect_stdout(out_json):
                rc = abi.main(["--repo-root", str(root), "--json"])
            self.assertEqual(rc, 0)
            payload = json.loads(out_json.getvalue())
            self.assertIn("total_workspace_members", payload)
            self.assertIn("upstream_feature_adoption", payload)

            out_md = io.StringIO()
            with redirect_stdout(out_md):
                rc = abi.main(["--repo-root", str(root), "--markdown"])
            self.assertEqual(rc, 0)
            md = out_md.getvalue()
            self.assertIn("# Bevy 0.20.1 Integration Audit Summary", md)
            self.assertIn("Upstream Bevy 0.20.1 Feature / Crate Adoption", md)

            # Strictly passing synthetic workspace (clean_ok via unittest assertion on direct main)
            clean_root = Path(tmp) / "clean"
            clean_root.mkdir()
            _write_workspace(clean_root, ["ef-mtg-rules", "ef-arena-bevy-gui"])
            _make_crate(clean_root, "ef-mtg-rules")
            _make_crate(
                clean_root,
                "ef-arena-bevy-gui",
                deps={"bevy": '{ version = "0.20.1", features = ["std"] }'},
                lib_rs="pub struct ArenaBevyGuiPlugin; impl Plugin for ArenaBevyGuiPlugin {}",
            )
            # Add a live main.rs inside a non-member? Wait: audit_workspace flags unlisted crate dirs
            # only if Cargo.toml exists inside crates/<name>. So without Cargo.toml it is clean!
            _write_file(
                clean_root / "crates" / "ef-game-app" / "src" / "main.rs",
                "fn main() { run_native_arena_gui_with_deck(); }",
            )
            out_ok = io.StringIO()
            with redirect_stdout(out_ok):
                rc_ok = abi.main(["--repo-root", str(clean_root), "--strict"])
            self.assertEqual(rc_ok, 0)
            self.assertIn("strict=PASS", out_ok.getvalue())

        # Missing root Cargo.toml -> exit 2
        with tempfile.TemporaryDirectory() as tmp:
            err = io.StringIO()
            with redirect_stderr(err):
                rc = abi.main(["--repo-root", tmp])
            self.assertEqual(rc, 2)


if __name__ == "__main__":
    unittest.main()
