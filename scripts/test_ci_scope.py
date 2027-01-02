#!/usr/bin/env python3
"""Unit tests for scripts/ci_scope.py."""

from __future__ import annotations

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import ci_scope

REPO_ROOT = Path(__file__).resolve().parent.parent


class ClassifyPathsTests(unittest.TestCase):
    def test_empty_paths_is_docs_only(self) -> None:
        scope = ci_scope.classify_paths([])
        self.assertTrue(scope["docs_only"])
        for key in ("native", "wasm", "desktop", "mobile", "server", "client_only", "full"):
            self.assertFalse(scope[key], f"expected {key}=False")

    def test_docs_only_paths(self) -> None:
        scope = ci_scope.classify_paths(
            ["README.md", "AGENTS.md", "docs/program-plan.md", "docs/ci/budgets.md"]
        )
        self.assertTrue(scope["docs_only"])
        self.assertFalse(scope["full"])
        self.assertFalse(scope["native"])
        self.assertFalse(scope["wasm"])

    def test_budgets_json_triggers_full(self) -> None:
        scope = ci_scope.classify_paths(["docs/ci/budgets.json"])
        self.assertFalse(scope["docs_only"])
        self.assertTrue(scope["full"])
        self.assertTrue(scope["native"])
        self.assertTrue(scope["wasm"])

    def test_client_web_and_ui_crates_set_client_only_and_wasm(self) -> None:
        for paths in (
            ["web/elysianfields/index.html"],
            ["crates/ef-ui-catalog/src/lib.rs"],
            ["crates/ef-clinic-client/src/lib.rs"],
            ["crates/ef-mobile-client/src/lib.rs"],
            ["web/index.html", "crates/elysian-web/src/lib.rs"],
            ["crates/m1-web-delivery/src/lib.rs"],
        ):
            scope = ci_scope.classify_paths(paths)
            self.assertFalse(scope["docs_only"], f"paths={paths}")
            self.assertTrue(scope["wasm"], f"paths={paths}")
            self.assertTrue(scope["client_only"], f"paths={paths}")
            self.assertFalse(scope["native"], f"paths={paths}")
            self.assertFalse(scope["server"], f"paths={paths}")
            self.assertFalse(scope["full"], f"paths={paths}")

    def test_headless_server_harness_boundaries_skip_wasm_and_client_only(self) -> None:
        for paths in (
            ["crates/ef-clinic-server/src/main.rs"],
            ["crates/ef-harness/src/lib.rs"],
            ["crates/ef-boundaries/src/lib.rs"],
            ["crates/ef-clinic-workflows/src/matching.rs"],
            ["crates/ef-mobile-domain/src/lib.rs"],
            ["crates/ef-mobile-server/src/main.rs"],
            ["crates/ef-connected-care/src/lib.rs"],
            ["crates/ef-clinical-lib/src/lib.rs"],
            ["crates/ef-encoder/src/lib.rs"],
            ["crates/ef-patient-bank/src/lib.rs"],
            ["crates/ef-extension/src/lib.rs"],
            ["crates/ef-public-site/src/lib.rs"],
            ["crates/ef-migration-rehearsal/src/lib.rs"],
            ["crates/ef-pgwire/src/lib.rs"],
            ["crates/elysian-server/src/main.rs"],
            ["infra/gcp/main.tf"],
        ):
            scope = ci_scope.classify_paths(paths)
            self.assertTrue(scope["server"], f"paths={paths}")
            self.assertTrue(scope["native"], f"paths={paths}")
            self.assertFalse(scope["wasm"], f"paths={paths}")
            self.assertFalse(scope["client_only"], f"paths={paths}")
            self.assertFalse(scope["full"], f"paths={paths}")

    def test_mixed_server_and_client_disables_client_only(self) -> None:
        scope = ci_scope.classify_paths(
            ["crates/ef-clinic-server/src/main.rs", "crates/ef-clinic-client/src/lib.rs"]
        )
        self.assertTrue(scope["server"])
        self.assertTrue(scope["native"])
        self.assertTrue(scope["wasm"])
        self.assertFalse(scope["client_only"])
        self.assertFalse(scope["full"])

    def test_desktop_and_mobile_targets(self) -> None:
        desktop_scope = ci_scope.classify_paths(["crates/client-desktop/src/main.rs"])
        self.assertTrue(desktop_scope["desktop"])
        self.assertTrue(desktop_scope["native"])
        self.assertFalse(desktop_scope["mobile"])
        self.assertFalse(desktop_scope["wasm"])

        mobile_desktop_scope = ci_scope.classify_paths(["crates/ef-mobile-desktop/src/main.rs"])
        self.assertTrue(mobile_desktop_scope["desktop"])
        self.assertTrue(mobile_desktop_scope["native"])
        self.assertFalse(mobile_desktop_scope["wasm"])
        self.assertFalse(mobile_desktop_scope["client_only"])

        mobile_scope = ci_scope.classify_paths(["platform/ios/App.swift"])
        self.assertTrue(mobile_scope["mobile"])
        self.assertTrue(mobile_scope["native"])
        self.assertFalse(mobile_scope["desktop"])
        self.assertFalse(mobile_scope["client_only"])

        lifecycle_scope = ci_scope.classify_paths(["crates/m1-mobile-lifecycle/src/lib.rs"])
        self.assertTrue(lifecycle_scope["mobile"])
        self.assertTrue(lifecycle_scope["native"])
        self.assertFalse(lifecycle_scope["wasm"])

    def test_shared_domain_crates_run_native_and_wasm(self) -> None:
        for path in (
            "crates/elysian-smoke/src/lib.rs",
            "crates/ef-core/src/lib.rs",
            "crates/ef-clinic-domain/src/lib.rs",
        ):
            scope = ci_scope.classify_paths([path])
            self.assertFalse(scope["docs_only"], f"path={path}")
            self.assertTrue(scope["native"], f"path={path}")
            self.assertTrue(scope["wasm"], f"path={path}")
            self.assertFalse(scope["client_only"], f"path={path}")
            self.assertFalse(scope["full"], f"path={path}")

    def test_root_manifest_and_workflow_trigger_full(self) -> None:
        for path in ("Cargo.toml", "Cargo.lock", ".github/workflows/ci.yml", "scripts/ci_scope.py"):
            scope = ci_scope.classify_paths([path])
            self.assertTrue(scope["full"], f"path={path}")
            self.assertTrue(scope["native"], f"path={path}")
            self.assertTrue(scope["wasm"], f"path={path}")
            self.assertTrue(scope["desktop"], f"path={path}")
            self.assertTrue(scope["mobile"], f"path={path}")
            self.assertTrue(scope["server"], f"path={path}")
            self.assertFalse(scope["client_only"], f"path={path}")

    def test_parse_name_status_z_handles_renames(self) -> None:
        raw = b"R100\0docs/old.md\0crates/elysian-web/src/new.rs\0M\0README.md\0"
        parsed = ci_scope.parse_name_status_z(raw)
        self.assertEqual(
            parsed,
            ["docs/old.md", "crates/elysian-web/src/new.rs", "README.md"],
        )

    def test_wasm_build_crates_excludes_headless_server_and_mobile_only(self) -> None:
        crates = ci_scope.wasm_build_crates(REPO_ROOT)
        self.assertIn("elysian-smoke", crates)
        self.assertIn("elysian-bevy-probe", crates)
        self.assertIn("m1-web-delivery", crates)
        self.assertIn("ef-ui-catalog", crates)
        self.assertIn("ef-clinic-client", crates)
        self.assertNotIn("ef-clinic-server", crates)
        self.assertNotIn("ef-harness", crates)
        self.assertNotIn("ef-boundaries", crates)
        self.assertNotIn("m1-mobile-lifecycle", crates)
        self.assertNotIn("ef-mobile-desktop", crates)


class TouchedCratesTests(unittest.TestCase):
    def test_pr_leaf_crate_edit_targets_crate_plus_boundaries(self) -> None:
        flags = ci_scope.compute_touched_crates(
            ["crates/ef-clinic-server/src/http.rs", "docs/program-plan.md"],
            event_name="pull_request",
            workspace_root=REPO_ROOT,
        )
        self.assertEqual(flags, "-p ef-boundaries -p ef-clinic-server")

    def test_pr_multiple_leaf_crates_are_sorted_and_include_boundaries(self) -> None:
        flags = ci_scope.compute_touched_crates(
            ["crates/ef-clinic-client/src/lib.rs", "crates/ef-harness/src/lib.rs"],
            event_name="pull_request",
            workspace_root=REPO_ROOT,
        )
        self.assertEqual(flags, "-p ef-boundaries -p ef-clinic-client -p ef-harness")

    def test_pr_shared_fanout_crate_expands_reverse_dependents(self) -> None:
        for shared_dir, pkg_name in (
            ("crates/ef-core/src/lib.rs", "ef-core"),
            ("crates/ef-ui-catalog/src/lib.rs", "ef-ui-catalog"),
            ("crates/ef-clinic-domain/src/auth.rs", "ef-clinic-domain"),
            ("crates/ef-mobile-domain/src/lib.rs", "ef-mobile-domain"),
            ("crates/elysian-smoke/src/lib.rs", "elysian-smoke"),
        ):
            expected = ci_scope.reverse_workspace_dependents({pkg_name}, REPO_ROOT)
            assert expected is not None
            expected_with_bounds = expected | {"ef-boundaries"}
            flags = ci_scope.compute_touched_crates(
                [shared_dir],
                event_name="pull_request",
                workspace_root=REPO_ROOT,
            )
            self.assertEqual(
                flags,
                " ".join(f"-p {name}" for name in sorted(expected_with_bounds)),
                f"expected exact reverse closure for {shared_dir}",
            )
            # Without workspace_root, shared fanout crates fail closed to full workspace.
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    [shared_dir],
                    event_name="pull_request",
                    workspace_root=None,
                ),
                "",
                f"expected full workspace fallback without workspace_root for {shared_dir}",
            )

    def test_pr_root_manifest_or_main_push_runs_full_workspace(self) -> None:
        self.assertEqual(
            ci_scope.compute_touched_crates(
                ["Cargo.toml", "crates/ef-clinic-server/src/http.rs"],
                event_name="pull_request",
                workspace_root=REPO_ROOT,
            ),
            "",
        )
        self.assertEqual(
            ci_scope.compute_touched_crates(
                ["crates/ef-clinic-server/src/http.rs"],
                event_name="push",
                workspace_root=REPO_ROOT,
            ),
            "",
        )
        self.assertEqual(
            ci_scope.compute_touched_crates(
                ["crates/ef-clinic-workflows/src/lib.rs"],
                event_name="pull_request",
                workspace_root=None,
            ),
            "-p ef-boundaries -p ef-clinic-workflows",
        )


class SelectScopeGitTests(unittest.TestCase):
    def _run_git(self, cwd: Path, *args: str) -> str:
        proc = subprocess.run(
            ["git", *args],
            cwd=cwd,
            check=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        return proc.stdout.strip()

    def test_initial_push_zero_sha_fails_closed(self) -> None:
        scope, reason = ci_scope.select_scope(
            "push",
            {"before": ci_scope.ZERO_SHA, "after": "abc123"},
        )
        self.assertTrue(scope["full"])
        self.assertIn("initial/empty base", reason)

    def test_pr_diff_and_main_push_diff(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            self._run_git(repo, "init", "-b", "main")
            self._run_git(repo, "config", "user.email", "ci@example.test")
            self._run_git(repo, "config", "user.name", "CI Test")
            (repo / "README.md").write_text("# init\n", encoding="utf-8")
            self._run_git(repo, "add", "README.md")
            self._run_git(repo, "commit", "-m", "initial")
            base_sha = self._run_git(repo, "rev-parse", "HEAD")

            (repo / "web").mkdir()
            (repo / "web" / "index.html").write_text("<h1>hi</h1>\n", encoding="utf-8")
            self._run_git(repo, "add", "web/index.html")
            self._run_git(repo, "commit", "-m", "web change")
            head_sha = self._run_git(repo, "rev-parse", "HEAD")

            pr_scope, _ = ci_scope.select_scope(
                "pull_request",
                {
                    "pull_request": {
                        "base": {"sha": base_sha},
                        "head": {"sha": head_sha},
                    }
                },
                cwd=repo,
            )
            self.assertTrue(pr_scope["client_only"])
            self.assertTrue(pr_scope["wasm"])
            self.assertFalse(pr_scope["native"])

            push_scope, _ = ci_scope.select_scope(
                "push",
                {"before": base_sha, "after": head_sha},
                cwd=repo,
            )
            self.assertTrue(push_scope["client_only"])
            self.assertTrue(push_scope["wasm"])
            self.assertFalse(push_scope["full"])


class VerifyResultTests(unittest.TestCase):
    def test_docs_only_requires_scope_and_lightweight_only(self) -> None:
        needs = {
            "scope": {
                "result": "success",
                "outputs": {
                    "docs_only": "true",
                    "native": "false",
                    "wasm": "false",
                    "client_only": "false",
                    "full": "false",
                },
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "skipped"},
            "rust-wasm": {"result": "skipped"},
            "cargo-deny": {"result": "skipped"},
            "deploy-client": {"result": "skipped"},
        }
        self.assertEqual(
            ci_scope.verify_result(needs, event_name="pull_request"),
            [],
        )

    def test_main_server_only_skips_wasm_and_deploy_client(self) -> None:
        needs = {
            "scope": {
                "result": "success",
                "outputs": {
                    "docs_only": "false",
                    "native": "true",
                    "wasm": "false",
                    "server": "true",
                    "client_only": "false",
                    "full": "false",
                },
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "success"},
            "rust-wasm": {"result": "skipped"},
            "cargo-deny": {"result": "success"},
            "deploy-client": {"result": "skipped"},
        }
        self.assertEqual(
            ci_scope.verify_result(
                needs,
                event_name="push",
                ref_name="refs/heads/main",
            ),
            [],
        )

    def test_main_client_only_skips_native_and_requires_deploy_client(self) -> None:
        needs = {
            "scope": {
                "result": "success",
                "outputs": {
                    "docs_only": "false",
                    "native": "false",
                    "wasm": "true",
                    "client_only": "true",
                    "full": "false",
                },
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "skipped"},
            "rust-wasm": {"result": "success"},
            "cargo-deny": {"result": "success"},
            "deploy-client": {"result": "failure"},
        }
        failures = ci_scope.verify_result(
            needs,
            event_name="push",
            ref_name="refs/heads/main",
        )
        self.assertEqual(len(failures), 1)
        self.assertIn("deploy-client", failures[0])

    def test_pr_client_only_requires_native_tests_and_wasm(self) -> None:
        needs = {
            "scope": {
                "result": "success",
                "outputs": {
                    "docs_only": "false",
                    "native": "false",
                    "wasm": "true",
                    "client_only": "true",
                    "full": "false",
                },
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "skipped"},
            "rust-wasm": {"result": "success"},
            "cargo-deny": {"result": "success"},
            "deploy-client": {"result": "skipped"},
        }
        failures = ci_scope.verify_result(needs, event_name="pull_request")
        self.assertEqual(len(failures), 1)
        self.assertIn("rust-native", failures[0])

    def test_pr_full_requires_native_wasm_deny_not_deploy_client(self) -> None:
        needs = {
            "scope": {
                "result": "success",
                "outputs": {
                    "docs_only": "false",
                    "native": "true",
                    "wasm": "true",
                    "client_only": "false",
                    "full": "true",
                },
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "success"},
            "rust-wasm": {"result": "success"},
            "cargo-deny": {"result": "success"},
            "deploy-client": {"result": "skipped"},
        }
        self.assertEqual(
            ci_scope.verify_result(needs, event_name="pull_request"),
            [],
        )


    def test_native_release_crates_selects_headless_server_binaries_only(self) -> None:
        crates = ci_scope.native_release_crates()
        self.assertEqual(crates, ["ef-clinic-server", "ef-mobile-server", "ef-public-site"])

    def test_desktop_workspace_crates_empty_on_current_main_and_populated_with_desktop_members(
        self,
    ) -> None:
        # Current workspace may have 0 or more *-desktop crates; CLI commands always exit 0.
        current = ci_scope.desktop_workspace_crates()
        for name in current:
            self.assertTrue(name.endswith("-desktop"), f"unexpected desktop crate: {name}")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "crates" / "ef-core").mkdir(parents=True)
            (root / "crates" / "ef-core" / "Cargo.toml").write_text(
                '[package]\nname = "ef-core"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            (root / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/ef-core"]\n',
                encoding="utf-8",
            )
            self.assertEqual(ci_scope.desktop_workspace_crates(root), [])

            for name in ("ef-clinic-desktop", "ef-mobile-desktop"):
                crate_dir = root / "crates" / name
                crate_dir.mkdir(parents=True)
                (crate_dir / "Cargo.toml").write_text(
                    f'[package]\nname = "{name}"\nversion = "0.1.0"\n',
                    encoding="utf-8",
                )
            (root / "Cargo.toml").write_text(
                '[workspace]\nmembers = [\n'
                '  "crates/ef-core",\n'
                '  "crates/ef-clinic-desktop",\n'
                '  "crates/ef-mobile-desktop",\n'
                ']\n',
                encoding="utf-8",
            )
            self.assertEqual(
                ci_scope.desktop_workspace_crates(root),
                ["ef-clinic-desktop", "ef-mobile-desktop"],
            )

        for subcmd in ("headless-workspace-excludes", "desktop-crates"):
            proc = subprocess.run(
                ["python3", str(REPO_ROOT / "scripts" / "ci_scope.py"), subcmd],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            expected = (
                " ".join(f"--exclude {c}" for c in current)
                if subcmd == "headless-workspace-excludes"
                else " ".join(f"-p {c}" for c in current)
            )
            self.assertEqual(proc.stdout.strip(), expected)


class PathLocalManifestTests(unittest.TestCase):
    def _build_workspace(self, root: Path, crates: dict[str, str]) -> None:
        (root / "crates").mkdir(parents=True, exist_ok=True)
        members = []
        ws_deps = []
        for name, extra_deps in crates.items():
            crate_dir = root / "crates" / name
            crate_dir.mkdir(parents=True, exist_ok=True)
            (crate_dir / "src").mkdir(exist_ok=True)
            (crate_dir / "src" / "lib.rs").write_text("", encoding="utf-8")
            (crate_dir / "Cargo.toml").write_text(
                f'[package]\nname = "{name}"\nversion = "0.1.0"\n'
                + (f"\n{extra_deps}\n" if extra_deps else ""),
                encoding="utf-8",
            )
            members.append(f'    "crates/{name}",')
            ws_deps.append(f'{name} = {{ path = "crates/{name}" }}')

        (root / "Cargo.toml").write_text(
            "[workspace]\n"
            'resolver = "3"\n'
            "members = [\n"
            + "\n".join(members)
            + "\n]\n\n"
            "[workspace.package]\n"
            'version = "0.1.0"\n'
            'edition = "2024"\n\n'
            "[workspace.dependencies]\n"
            'serde = "1"\n'
            + "\n".join(ws_deps)
            + "\n\n"
            "[profile.dev]\n"
            "opt-level = 0\n",
            encoding="utf-8",
        )

    def _base_lock(self) -> str:
        return (
            "version = 4\n\n"
            "[[package]]\n"
            'name = "ef-leaf"\n'
            'version = "0.1.0"\n'
            'dependencies = ["serde"]\n\n'
            "[[package]]\n"
            'name = "ef-mid"\n'
            'version = "0.1.0"\n'
            'dependencies = ["ef-leaf"]\n\n'
            "[[package]]\n"
            'name = "serde"\n'
            'version = "1.0.219"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
            'checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"\n'
        )

    def test_pure_path_local_member_addition_targets_reverse_deps_and_boundaries(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(
                root,
                {
                    "ef-boundaries": "",
                    "ef-leaf": '[dependencies]\nserde = { workspace = true }',
                    "ef-mid": '[dependencies]\nef-leaf = { workspace = true }',
                    "ef-top": '[dependencies]\nef-mid = { workspace = true }',
                    "ef-unrelated": "",
                },
            )
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")

            # Add a new path-local crate `ef-new` and wire `ef-leaf` to depend on it
            # indirectly through transitive reverse dependents (ef-new <- ef-leaf <- ef-mid <- ef-top).
            new_dir = root / "crates" / "ef-new"
            (new_dir / "src").mkdir(parents=True)
            (new_dir / "src" / "lib.rs").write_text("", encoding="utf-8")
            (new_dir / "Cargo.toml").write_text(
                '[package]\nname = "ef-new"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            (root / "crates" / "ef-leaf" / "Cargo.toml").write_text(
                '[package]\nname = "ef-leaf"\nversion = "0.1.0"\n\n'
                '[dependencies]\nserde = { workspace = true }\nef-new = { workspace = true }\n',
                encoding="utf-8",
            )
            head_toml = base_toml.replace(
                '    "crates/ef-unrelated",\n]',
                '    "crates/ef-unrelated",\n    "crates/ef-new",\n]',
            ).replace(
                'ef-unrelated = { path = "crates/ef-unrelated" }\n',
                'ef-unrelated = { path = "crates/ef-unrelated" }\n'
                'ef-new = { path = "crates/ef-new" }\n',
            )
            (root / "Cargo.toml").write_text(head_toml, encoding="utf-8")

            base_lock = self._base_lock()
            head_lock = base_lock.replace(
                'dependencies = ["serde"]\n',
                'dependencies = ["ef-new", "serde"]\n',
            ) + (
                "\n[[package]]\n"
                'name = "ef-new"\n'
                'version = "0.1.0"\n'
            )

            flags = ci_scope.compute_touched_crates(
                [
                    "Cargo.toml",
                    "Cargo.lock",
                    "crates/ef-new/Cargo.toml",
                    "crates/ef-new/src/lib.rs",
                    "crates/ef-leaf/Cargo.toml",
                ],
                event_name="pull_request",
                workspace_root=root,
                base_cargo_toml=base_toml,
                head_cargo_toml=head_toml,
                base_cargo_lock=base_lock,
                head_cargo_lock=head_lock,
            )
            self.assertEqual(
                flags,
                "-p ef-boundaries -p ef-leaf -p ef-mid -p ef-new -p ef-top",
            )

    def test_pure_path_local_member_addition_handles_target_dev_deps_and_renames(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(
                root,
                {
                    "ef-boundaries": "",
                    "ef-leaf": "",
                    "ef-renamed-consumer": (
                        '[target.\'cfg(unix)\'.dev-dependencies]\n'
                        'renamed = { package = "ef-leaf", workspace = true }'
                    ),
                },
            )
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            (root / "crates" / "ef-new" / "src").mkdir(parents=True)
            (root / "crates" / "ef-new" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "crates" / "ef-new" / "Cargo.toml").write_text(
                '[package]\nname = "ef-new"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            head_toml = base_toml.replace(
                '    "crates/ef-renamed-consumer",\n]',
                '    "crates/ef-renamed-consumer",\n    "crates/ef-new",\n]',
            )
            (root / "Cargo.toml").write_text(head_toml, encoding="utf-8")

            flags = ci_scope.compute_touched_crates(
                ["Cargo.toml", "crates/ef-new/Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                event_name="pull_request",
                workspace_root=root,
                base_cargo_toml=base_toml,
                head_cargo_toml=head_toml,
            )
            self.assertEqual(
                flags,
                "-p ef-boundaries -p ef-leaf -p ef-new -p ef-renamed-consumer",
            )

    def test_external_dep_version_bump_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            head_toml = base_toml.replace('serde = "1"', 'serde = "1.0.220"')
            self.assertEqual(ci_scope.analyze_cargo_toml_change(base_toml, head_toml), (False, set()))
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_adding_features_to_workspace_dep_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            head_toml = base_toml.replace(
                'ef-leaf = { path = "crates/ef-leaf" }',
                'ef-leaf = { path = "crates/ef-leaf", features = ["extra"] }',
            )
            self.assertEqual(ci_scope.analyze_cargo_toml_change(base_toml, head_toml), (False, set()))
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_profile_dev_change_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            head_toml = base_toml.replace("opt-level = 0", "opt-level = 1")
            self.assertEqual(ci_scope.analyze_cargo_toml_change(base_toml, head_toml), (False, set()))
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_workspace_package_change_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            head_toml = base_toml.replace('edition = "2024"', 'edition = "2021"')
            self.assertEqual(ci_scope.analyze_cargo_toml_change(base_toml, head_toml), (False, set()))
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_non_crates_or_glob_member_fails_closed(self) -> None:
        base_toml = (
            '[workspace]\nmembers = ["crates/ef-leaf"]\n\n'
            '[workspace.dependencies]\nef-leaf = { path = "crates/ef-leaf" }\n'
        )
        for bad_member in ("tools/ef-helper", "crates/*", "crates/../other", "crates/a/b"):
            head_toml = base_toml.replace(
                '["crates/ef-leaf"]',
                f'["crates/ef-leaf", "{bad_member}"]',
            )
            self.assertEqual(
                ci_scope.analyze_cargo_toml_change(base_toml, head_toml),
                (False, set()),
                f"expected fail-closed for member {bad_member!r}",
            )

    def test_cargo_lock_registry_checksum_or_source_change_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_lock = self._base_lock()

            checksum_head = base_lock.replace("aaaa", "bbbb", 1)
            self.assertEqual(
                ci_scope.analyze_cargo_lock_change(base_lock, checksum_head),
                (False, set()),
            )
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.lock", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_lock=base_lock,
                    head_cargo_lock=checksum_head,
                ),
                "",
            )

            source_head = base_lock.replace(
                'source = "registry+https://github.com/rust-lang/crates.io-index"',
                'source = "git+https://github.com/serde-rs/serde#deadbeef"',
            )
            self.assertEqual(
                ci_scope.analyze_cargo_lock_change(base_lock, source_head),
                (False, set()),
            )

            version_head = base_lock.replace(
                'name = "ef-leaf"\nversion = "0.1.0"',
                'name = "ef-leaf"\nversion = "0.2.0"',
            )
            self.assertEqual(
                ci_scope.analyze_cargo_lock_change(base_lock, version_head),
                (False, set()),
            )

            malformed_lock = "[[package\nname = broken"
            self.assertEqual(
                ci_scope.analyze_cargo_lock_change(base_lock, malformed_lock),
                (False, set()),
            )

    def test_shared_fanout_direct_and_reverse_dep_fail_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(
                root,
                {
                    "ef-boundaries": "",
                    "ef-leaf": "",
                    "ef-core": '[dependencies]\nef-leaf = { workspace = true }',
                },
            )
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            (root / "crates" / "ef-new" / "src").mkdir(parents=True)
            (root / "crates" / "ef-new" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "crates" / "ef-new" / "Cargo.toml").write_text(
                '[package]\nname = "ef-new"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            head_toml = base_toml.replace(
                '    "crates/ef-core",\n]',
                '    "crates/ef-core",\n    "crates/ef-new",\n]',
            )
            (root / "Cargo.toml").write_text(head_toml, encoding="utf-8")

            # Indirect: ef-leaf is a reverse dependency of ef-core (SHARED_FANOUT_CRATES);
            # expand to full reverse transitive closure + ef-boundaries.
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "-p ef-boundaries -p ef-core -p ef-leaf -p ef-new",
            )

            # Direct: modifying a SHARED_FANOUT_CRATES entry in Cargo.toml or Cargo.lock fails closed.
            fanout_head_toml = base_toml.replace(
                '    "crates/ef-core",\n',
                "",
            )
            self.assertEqual(
                ci_scope.analyze_cargo_toml_change(base_toml, fanout_head_toml),
                (False, set()),
            )
            base_lock = self._base_lock()
            fanout_lock = base_lock + '\n[[package]]\nname = "ef-core"\nversion = "0.1.0"\n'
            self.assertEqual(
                ci_scope.analyze_cargo_lock_change(base_lock, fanout_lock),
                (False, set()),
            )

    def test_missing_diff_text_and_non_pr_events_always_full_workspace(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            (root / "crates" / "ef-new" / "src").mkdir(parents=True)
            (root / "crates" / "ef-new" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "crates" / "ef-new" / "Cargo.toml").write_text(
                '[package]\nname = "ef-new"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            head_toml = base_toml.replace(
                '    "crates/ef-leaf",\n]',
                '    "crates/ef-leaf",\n    "crates/ef-new",\n]',
            )

            # Unreadable Cargo.toml / Cargo.lock diff fails closed.
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-new/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=None,
                    head_cargo_toml=head_toml,
                ),
                "",
            )
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.lock", "crates/ef-new/src/lib.rs"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_lock=None,
                    head_cargo_lock=None,
                ),
                "",
            )

            # All non-PR events always return "" (full --workspace).
            for event in ("push", "merge_group", "workflow_dispatch", "schedule"):
                self.assertEqual(
                    ci_scope.compute_touched_crates(
                        ["Cargo.toml", "crates/ef-new/src/lib.rs"],
                        event_name=event,
                        workspace_root=root,
                        base_cargo_toml=base_toml,
                        head_cargo_toml=head_toml,
                    ),
                    "",
                    f"expected full workspace for event {event!r}",
                )

    def test_removed_deleted_crate_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._build_workspace(root, {"ef-boundaries": "", "ef-leaf": ""})
            base_toml = (root / "Cargo.toml").read_text(encoding="utf-8")
            head_toml = base_toml.replace(
                '    "crates/ef-leaf",\n',
                "",
            ).replace(
                'ef-leaf = { path = "crates/ef-leaf" }\n',
                "",
            )
            # Simulate deleted crate directory on disk.
            (root / "crates" / "ef-leaf" / "Cargo.toml").unlink()
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    ["Cargo.toml", "crates/ef-leaf/Cargo.toml"],
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_cmd_select_reads_git_cargo_manifests_for_pr_and_skips_for_push(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            self._build_workspace(
                repo,
                {
                    "ef-boundaries": "",
                    "ef-leaf": "",
                    "ef-mid": '[dependencies]\nef-leaf = { workspace = true }',
                },
            )
            base_lock = self._base_lock()
            (repo / "Cargo.lock").write_text(base_lock, encoding="utf-8")

            def git(*args: str) -> str:
                proc = subprocess.run(
                    ["git", *args],
                    cwd=repo,
                    check=True,
                    capture_output=True,
                    text=True,
                )
                return proc.stdout.strip()

            git("init", "-b", "main")
            git("config", "user.email", "ci@example.test")
            git("config", "user.name", "CI Test")
            git("add", ".")
            git("commit", "-m", "base")
            base_sha = git("rev-parse", "HEAD")

            (repo / "crates" / "ef-new" / "src").mkdir(parents=True)
            (repo / "crates" / "ef-new" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (repo / "crates" / "ef-new" / "Cargo.toml").write_text(
                '[package]\nname = "ef-new"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            (repo / "crates" / "ef-leaf" / "Cargo.toml").write_text(
                '[package]\nname = "ef-leaf"\nversion = "0.1.0"\n\n'
                '[dependencies]\nef-new = { workspace = true }\n',
                encoding="utf-8",
            )
            head_toml = (repo / "Cargo.toml").read_text(encoding="utf-8").replace(
                '    "crates/ef-mid",\n]',
                '    "crates/ef-mid",\n    "crates/ef-new",\n]',
            ).replace(
                'ef-mid = { path = "crates/ef-mid" }\n',
                'ef-mid = { path = "crates/ef-mid" }\n'
                'ef-new = { path = "crates/ef-new" }\n',
            )
            (repo / "Cargo.toml").write_text(head_toml, encoding="utf-8")
            head_lock = base_lock.replace(
                'dependencies = ["serde"]\n',
                'dependencies = ["ef-new", "serde"]\n',
            ) + '\n[[package]]\nname = "ef-new"\nversion = "0.1.0"\n'
            (repo / "Cargo.lock").write_text(head_lock, encoding="utf-8")
            git("add", ".")
            git("commit", "-m", "add ef-new")
            head_sha = git("rev-parse", "HEAD")

            pr_event = repo / "pr.json"
            pr_event.write_text(
                json.dumps(
                    {
                        "pull_request": {
                            "base": {"sha": base_sha},
                            "head": {"sha": head_sha},
                        }
                    }
                ),
                encoding="utf-8",
            )
            push_event = repo / "push.json"
            push_event.write_text(
                json.dumps({"before": base_sha, "after": head_sha}),
                encoding="utf-8",
            )

            old_cwd = Path.cwd()
            try:
                os.chdir(repo)
                pr_out = repo / "pr.out"
                with (
                    mock.patch.object(ci_scope, "__file__", str(repo / "scripts" / "ci_scope.py")),
                    mock.patch.dict(
                        os.environ,
                        {
                            "GITHUB_EVENT_NAME": "pull_request",
                            "GITHUB_EVENT_PATH": str(pr_event),
                            "GITHUB_SHA": head_sha,
                            "GITHUB_OUTPUT": str(pr_out),
                        },
                        clear=False,
                    ),
                ):
                    self.assertEqual(ci_scope.cmd_select(mock.Mock()), 0)
                pr_kv = dict(line.split("=", 1) for line in pr_out.read_text().splitlines())
                self.assertEqual(
                    pr_kv["touched_crates"],
                    "-p ef-boundaries -p ef-leaf -p ef-mid -p ef-new",
                )
                self.assertEqual(pr_kv["native_shards"], "[0]")
                self.assertEqual(pr_kv["targeted_headless_shards"], "1")

                push_out = repo / "push.out"
                with (
                    mock.patch.object(ci_scope, "__file__", str(repo / "scripts" / "ci_scope.py")),
                    mock.patch.dict(
                        os.environ,
                        {
                            "GITHUB_EVENT_NAME": "push",
                            "GITHUB_EVENT_PATH": str(push_event),
                            "GITHUB_SHA": head_sha,
                            "GITHUB_OUTPUT": str(push_out),
                        },
                        clear=False,
                    ),
                ):
                    self.assertEqual(ci_scope.cmd_select(mock.Mock()), 0)
                push_kv = dict(line.split("=", 1) for line in push_out.read_text().splitlines())
                self.assertEqual(push_kv["touched_crates"], "")
                self.assertEqual(
                    push_kv["native_shards"],
                    "[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17]",
                )
                self.assertEqual(push_kv["targeted_headless_shards"], "1")
            finally:
                os.chdir(old_cwd)

    def test_formal_paths_ignored_for_pr_touched_crates_only(self) -> None:
        base_toml = (
            '[workspace]\nmembers = ["crates/ef-boundaries", "crates/ef-leaf"]\n\n'
            '[workspace.dependencies]\nef-leaf = { path = "crates/ef-leaf" }\n'
        )
        head_toml = (
            '[workspace]\nmembers = ["crates/ef-boundaries", "crates/ef-leaf", "crates/ef-new"]\n\n'
            '[workspace.dependencies]\nef-leaf = { path = "crates/ef-leaf" }\n'
            'ef-new = { path = "crates/ef-new" }\n'
        )
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text(head_toml)
            for name in ("ef-boundaries", "ef-leaf", "ef-new"):
                cdir = root / "crates" / name
                cdir.mkdir(parents=True)
                (cdir / "Cargo.toml").write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\n')
            paths = [
                "Cargo.toml",
                "crates/ef-new/src/lib.rs",
                "docs/game/ARCHITECTURE.md",
                "formal/tcb-ratchet.json",
                "formal/proof-ratchet.json",
            ]
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    paths,
                    event_name="pull_request",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "-p ef-boundaries -p ef-new",
            )
            self.assertEqual(
                ci_scope.compute_touched_crates(
                    paths,
                    event_name="push",
                    workspace_root=root,
                    base_cargo_toml=base_toml,
                    head_cargo_toml=head_toml,
                ),
                "",
            )

    def test_pure_ci_python_script_pr_targets_boundaries_only(self) -> None:
        self.assertEqual(
            ci_scope.compute_touched_crates(
                ["scripts/ci_scope.py", "scripts/test_ci_scope.py"],
                event_name="pull_request",
                workspace_root=REPO_ROOT,
            ),
            "-p ef-boundaries",
        )
        self.assertEqual(
            ci_scope.compute_touched_crates(
                ["scripts/ci_scope.py", "scripts/test_ci_scope.py"],
                event_name="push",
                workspace_root=REPO_ROOT,
            ),
            "",
        )
        self.assertEqual(
            ci_scope.compute_touched_crates(
                [".github/workflows/ci.yml", "scripts/ci_scope.py"],
                event_name="pull_request",
                workspace_root=REPO_ROOT,
            ),
            "",
        )

    def test_workspace_shard_partitions_headless_crates_completely_and_balanced(self) -> None:
        all_headless = ci_scope.headless_workspace_crates(REPO_ROOT)
        desktop = set(ci_scope.desktop_workspace_crates(REPO_ROOT))
        self.assertGreater(len(all_headless), 10)
        self.assertTrue(desktop.isdisjoint(all_headless))

        total = 16
        shards = [ci_scope.workspace_shard_crates(i, total, REPO_ROOT) for i in range(1, total + 1)]
        sizes = [len(s) for s in shards]
        self.assertGreaterEqual(min(sizes), 1)

        shard_of: dict[str, int] = {}
        seen: set[str] = set()
        for idx, shard in enumerate(shards, start=1):
            self.assertEqual(shard, sorted(shard))
            self.assertTrue(seen.isdisjoint(shard))
            for name in shard:
                shard_of[name] = idx
            seen.update(shard)
        self.assertEqual(seen, set(all_headless))

        # Heavy suite isolation & LPT balance checks.
        gui_shard = shards[shard_of["ef-arena-gui-e2e"] - 1]
        self.assertEqual(gui_shard, ["ef-arena-gui-e2e"])
        for other in ("ef-commander-smart-bots", "ef-xmage-log-oracle", "ef-arena-bevy-gui"):
            if other in shard_of:
                self.assertNotEqual(shard_of[other], shard_of["ef-arena-gui-e2e"])
        if "ef-commander-smart-bots" in shard_of and "ef-xmage-log-oracle" in shard_of:
            self.assertNotEqual(
                shard_of["ef-commander-smart-bots"], shard_of["ef-xmage-log-oracle"]
            )
        non_solo_weights = [
            sum(ci_scope.HEAVY_HEADLESS_CRATE_WEIGHTS.get(name, 1) for name in shard)
            for shard in shards
            if shard != ["ef-arena-gui-e2e"]
        ]
        self.assertLessEqual(max(non_solo_weights) - min(non_solo_weights), 3)

        # Determinism check.
        self.assertEqual(
            shards,
            [ci_scope.workspace_shard_crates(i, total, REPO_ROOT) for i in range(1, total + 1)],
        )

        # Invalid shard indices / totals fail closed.
        for bad_shard, bad_total in ((0, 16), (17, 16), (1, 0), (-1, 16)):
            with self.assertRaises(ValueError):
                ci_scope.workspace_shard_crates(bad_shard, bad_total, REPO_ROOT)

    def test_workspace_shard_cli_and_matrix_result_gate(self) -> None:
        import io
        from contextlib import redirect_stdout

        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = ci_scope.main(["workspace-shard", "--shard", "2", "--total", "16"])
        self.assertEqual(rc, 0)
        tokens = buf.getvalue().strip().split()
        self.assertGreater(len(tokens), 0)
        self.assertEqual(len(tokens) % 2, 0)
        self.assertTrue(all(tokens[i] == "-p" for i in range(0, len(tokens), 2)))

        self.assertEqual(ci_scope.main(["workspace-shard", "--shard", "17", "--total", "16"]), 2)

        # Verify result gate handles matrix-aggregated rust-native result cleanly.
        needs_ok = {
            "scope": {
                "result": "success",
                "outputs": {"full": "true", "native": "true", "wasm": "true", "client_only": "false"},
            },
            "lightweight": {"result": "success"},
            "rust-native": {"result": "success"},
            "rust-wasm": {"result": "success"},
            "cargo-deny": {"result": "success"},
            "deploy-client": {"result": "success"},
        }
        self.assertEqual(
            ci_scope.verify_result(needs_ok, event_name="push", ref_name="refs/heads/main"),
            [],
        )
        needs_fail = dict(needs_ok, **{"rust-native": {"result": "failure"}})
        self.assertIn(
            "rust-native: expected success, got failure",
            ci_scope.verify_result(needs_fail, event_name="push", ref_name="refs/heads/main"),
        )

    def test_select_native_shards_splits_mixed_headless_and_desktop_prs(self) -> None:
        # Leaf headless PR (1..=8) -> single shard [0], targeted_headless_shards=1.
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", "-p ef-boundaries -p ef-harness", REPO_ROOT),
            "[0]",
        )
        self.assertEqual(
            ci_scope.select_targeted_headless_shards(
                "pull_request", "-p ef-boundaries -p ef-harness", REPO_ROOT
            ),
            1,
        )
        # Exactly 8 headless crates -> still [0].
        eight_headless = " ".join(f"-p ef-h-{i:02d}" for i in range(8))
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", eight_headless, REPO_ROOT),
            "[0]",
        )
        # 9..=16 headless crates -> split into [1,2], targeted_headless_shards=2.
        twelve_headless = " ".join(f"-p ef-h-{i:02d}" for i in range(12))
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", twelve_headless, REPO_ROOT),
            "[1,2]",
        )
        self.assertEqual(
            ci_scope.select_targeted_headless_shards("pull_request", twelve_headless, REPO_ROOT),
            2,
        )
        # 9..=16 headless + desktop -> [1,2,17].
        self.assertEqual(
            ci_scope.select_native_shards(
                "pull_request",
                f"{twelve_headless} -p ef-clinic-desktop",
                REPO_ROOT,
            ),
            "[1,2,17]",
        )
        # >16 headless crates -> split into [1,2,3], targeted_headless_shards=3.
        seventeen_headless = " ".join(f"-p ef-h-{i:02d}" for i in range(17))
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", seventeen_headless, REPO_ROOT),
            "[1,2,3]",
        )
        self.assertEqual(
            ci_scope.select_targeted_headless_shards("pull_request", seventeen_headless, REPO_ROOT),
            3,
        )
        # >16 headless + desktop -> [1,2,3,17].
        self.assertEqual(
            ci_scope.select_native_shards(
                "pull_request",
                f"{seventeen_headless} -p ef-clinic-desktop",
                REPO_ROOT,
            ),
            "[1,2,3,17]",
        )
        # Desktop-only PR (0 headless) -> dedicated desktop shard [17].
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", "-p ef-clinic-desktop", REPO_ROOT),
            "[17]",
        )
        self.assertEqual(
            ci_scope.select_targeted_headless_shards("pull_request", "-p ef-clinic-desktop", REPO_ROOT),
            1,
        )
        # Shared fanout PR (e.g. ef-ui-catalog) touching 1..=8 headless + desktop -> [0,17] in parallel.
        ui_touched = ci_scope.compute_touched_crates(
            ["crates/ef-ui-catalog/src/lib.rs"],
            event_name="pull_request",
            workspace_root=REPO_ROOT,
        )
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", ui_touched, REPO_ROOT),
            "[0,17]",
        )
        # Full-workspace push or empty touched_crates -> all 16+1 shards.
        full_expected = "[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17]"
        self.assertEqual(
            ci_scope.select_native_shards("push", "", REPO_ROOT),
            full_expected,
        )
        self.assertEqual(
            ci_scope.select_native_shards("pull_request", "", REPO_ROOT),
            full_expected,
        )

    def test_shard_crate_flags_partitions_deterministically_and_cli(self) -> None:
        import io
        from contextlib import redirect_stdout

        flags = " ".join(f"-p ef-c-{i:02d}" for i in range(17))
        parts = [
            {tok for tok in ci_scope.shard_crate_flags(flags, s, 3).split() if tok != "-p"}
            for s in (1, 2, 3)
        ]
        expected = {f"ef-c-{i:02d}" for i in range(17)}
        self.assertTrue(parts[0].isdisjoint(parts[1]))
        self.assertTrue(parts[0].isdisjoint(parts[2]))
        self.assertTrue(parts[1].isdisjoint(parts[2]))
        self.assertEqual(parts[0] | parts[1] | parts[2], expected)
        sizes = [len(p) for p in parts]
        self.assertLessEqual(max(sizes) - min(sizes), 1)

        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = ci_scope.main(["shard-flags", "--flags", flags, "--shard", "2", "--total", "3"])
        self.assertEqual(rc, 0)
        self.assertEqual(buf.getvalue().strip(), ci_scope.shard_crate_flags(flags, 2, 3))
        self.assertEqual(
            ci_scope.main(["shard-flags", "--flags", flags, "--shard", "4", "--total", "3"]),
            2,
        )


if __name__ == "__main__":
    unittest.main()
