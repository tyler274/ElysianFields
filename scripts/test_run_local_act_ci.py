"""Offline unit tests for scripts/run_local_act_ci.py (no Docker required)."""

from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import run_local_act_ci as runner  # noqa: E402


class TestRunLocalActCi(unittest.TestCase):
    def test_resolve_act_command_prefers_path_and_falls_back_to_nix(self) -> None:
        self.assertEqual(
            runner.resolve_act_command(lambda name: "/usr/bin/act" if name == "act" else None),
            ["/usr/bin/act"],
        )
        self.assertEqual(
            runner.resolve_act_command(lambda _name: None),
            ["nix", "shell", "nixpkgs#act", "-c", "act"],
        )

    def test_compute_cargo_build_jobs_scales_with_mem_available(self) -> None:
        self.assertEqual(runner.compute_cargo_build_jobs(None), 1)
        self.assertEqual(runner.compute_cargo_build_jobs(4 * 1024 * 1024), 1)
        self.assertEqual(runner.compute_cargo_build_jobs(8 * 1024 * 1024), 2)
        self.assertEqual(runner.compute_cargo_build_jobs(15 * 1024 * 1024), 2)
        self.assertEqual(runner.compute_cargo_build_jobs(16 * 1024 * 1024), 4)
        self.assertEqual(runner.compute_cargo_build_jobs(32 * 1024 * 1024), 4)

    def test_read_mem_available_kib_parses_meminfo(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "meminfo"
            p.write_text("MemTotal:       62914560 kB\nMemAvailable:   10485760 kB\n", encoding="ascii")
            self.assertEqual(runner.read_mem_available_kib(p), 10485760)
            self.assertIsNone(runner.read_mem_available_kib(Path(tmp) / "missing"))

    def test_fast_preset_resolves_four_expected_jobs(self) -> None:
        jobs = runner.resolve_jobs(
            preset="fast",
            workflow=None,
            job=None,
            shard=None,
            extra_matrix=[],
            event="pull_request",
        )
        pairs = [(spec.workflow, spec.job) for spec, _ in jobs]
        self.assertEqual(
            pairs,
            [
                (".github/workflows/ci.yml", "scope"),
                (".github/workflows/ef-game-ci.yml", "pr-traceability"),
                (".github/workflows/formal-verification.yml", "proof-ratchet"),
                (".github/workflows/ci.yml", "lightweight"),
            ],
        )

    def test_single_job_and_shard_validation(self) -> None:
        game = runner.resolve_jobs(
            preset="game-shard",
            workflow=None,
            job=None,
            shard=3,
            extra_matrix=[],
            event="pull_request",
        )
        self.assertEqual(game[0][0].job, "game-engine-shard")
        self.assertEqual(game[0][1], ["shard:3"])

        with self.assertRaises(ValueError):
            runner.resolve_jobs(
                preset="game-shard",
                workflow=None,
                job=None,
                shard=5,
                extra_matrix=[],
                event="pull_request",
            )
        with self.assertRaises(ValueError):
            runner.resolve_jobs(
                preset="scope",
                workflow=None,
                job=None,
                shard=1,
                extra_matrix=[],
                event="pull_request",
            )
        with self.assertRaises(ValueError):
            runner.resolve_jobs(
                preset="does-not-exist",
                workflow=None,
                job=None,
                shard=None,
                extra_matrix=[],
                event="pull_request",
            )
        with self.assertRaises(ValueError):
            runner.resolve_jobs(
                preset=None,
                workflow=".github/workflows/ci.yml",
                job=None,
                shard=None,
                extra_matrix=[],
                event="pull_request",
            )

    def test_event_payloads_pull_request_and_push(self) -> None:
        pr = runner.build_event_payload(
            event="pull_request",
            repo_full_name="org/repo",
            base_ref="main",
            base_sha="a" * 40,
            head_ref="feat/demo",
            head_sha="b" * 40,
            pr_number=123,
            pr_title="demo",
            pr_body="## Summary\nhello\n",
        )
        self.assertEqual(pr["pull_request"]["number"], 123)
        self.assertEqual(pr["pull_request"]["base"]["sha"], "a" * 40)
        self.assertEqual(pr["pull_request"]["head"]["sha"], "b" * 40)
        self.assertIn("## Summary", pr["pull_request"]["body"])

        push = runner.build_event_payload(
            event="push",
            repo_full_name="org/repo",
            base_ref="main",
            base_sha="a" * 40,
            head_ref="main",
            head_sha="b" * 40,
            pr_number=1,
            pr_title="",
            pr_body="",
        )
        self.assertEqual(push["ref"], "refs/heads/main")
        self.assertEqual(push["after"], "b" * 40)

    def test_build_act_argv_includes_caches_and_limits(self) -> None:
        argv = runner.build_act_argv(
            act_cmd=["act"],
            spec=runner.JobSpec(".github/workflows/ci.yml", "rust-native"),
            event_file=Path("/tmp/event.json"),
            runner_image="catthehacker/ubuntu:act-24.04",
            memory="12g",
            cpus=4,
            cargo_build_jobs=2,
            action_cache=Path("/tmp/actions"),
            cargo_registry_cache=Path("/tmp/cargo-reg"),
            target_cache=Path("/tmp/target"),
            matrix_flags=["shard:2"],
            env_pairs=["FOO=bar"],
            git_common_dir=Path("/tmp/main-repo/.git"),
        )
        joined = " ".join(argv)
        self.assertIn("--memory=12g", joined)
        self.assertIn("--cpus=4", joined)
        self.assertIn("/tmp/cargo-reg:/root/.cargo/registry", joined)
        self.assertIn("/tmp/target:/ef-act-target", joined)
        self.assertIn("/tmp/main-repo/.git:/tmp/main-repo/.git:ro", joined)
        self.assertIn("CARGO_TARGET_DIR=/ef-act-target", argv)
        self.assertIn("CARGO_BUILD_JOBS=2", argv)
        self.assertIn("--matrix", argv)
        self.assertIn("shard:2", argv)
        self.assertIn("FOO=bar", argv)

    def test_dry_run_exits_zero_and_writes_receipt(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            receipt = Path(tmp) / "receipt.json"
            body = Path(tmp) / "body.md"
            body.write_text("## Summary\nDry run\n", encoding="ascii")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = runner.main(
                    [
                        "--preset",
                        "fast",
                        "--dry-run",
                        "--pr-body-file",
                        str(body),
                        "--receipt",
                        str(receipt),
                    ]
                )
            self.assertEqual(rc, 0)
            data = json.loads(receipt.read_text(encoding="utf-8"))
            self.assertTrue(data["dry_run"])
            self.assertEqual(len(data["jobs"]), 4)
            self.assertEqual(data["returncode"], 0)
            self.assertIn("[dry-run]", buf.getvalue())

    def test_list_flag_prints_presets(self) -> None:
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = runner.main(["--list"])
        self.assertEqual(rc, 0)
        self.assertIn("proof-ratchet", buf.getvalue())
        self.assertIn("game-shard", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
