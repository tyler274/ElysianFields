#!/usr/bin/env python3
"""Unit tests for scripts/ci_timings.py including hard budget enforcement."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import ci_timings

REPO_ROOT = Path(__file__).resolve().parent.parent
BUDGETS_PATH = REPO_ROOT / "docs" / "ci" / "budgets.json"


def _fake_api(event: str = "pull_request", native_secs: int = 40, total_end_sec: int = 85):
    """Build a mock GitHub Actions API callable returning a deterministic run."""

    def _ts(offset_secs: int) -> str:
        mins, secs = divmod(offset_secs, 60)
        hours, mins = divmod(mins, 60)
        return f"2026-11-27T{hours:02d}:{mins:02d}:{secs:02d}Z"

    run_payload = {
        "id": 1001,
        "run_attempt": 1,
        "display_title": "Test PR CI",
        "head_sha": "0123456789abcdef0123456789abcdef01234567",
        "event": event,
        "status": "in_progress",
        "conclusion": None,
        "run_started_at": _ts(0),
    }
    jobs_payload = {
        "total_count": 5,
        "jobs": [
            {
                "name": "Select CI scope",
                "status": "completed",
                "conclusion": "success",
                "started_at": _ts(0),
                "completed_at": _ts(8),
                "steps": [
                    {
                        "name": "Classify change scope",
                        "status": "completed",
                        "conclusion": "success",
                        "started_at": _ts(5),
                        "completed_at": _ts(7),
                    }
                ],
            },
            {
                "name": "Lightweight checks",
                "status": "completed",
                "conclusion": "success",
                "started_at": _ts(10),
                "completed_at": _ts(28),
                "steps": [],
            },
            {
                "name": "Rust native",
                "status": "completed",
                "conclusion": "success",
                "started_at": _ts(10),
                "completed_at": _ts(10 + native_secs),
                "steps": [],
            },
            {
                "name": "Rust Wasm",
                "status": "completed",
                "conclusion": "success",
                "started_at": _ts(10),
                "completed_at": _ts(total_end_sec),
                "steps": [],
            },
            {
                "name": "CI result",
                "status": "in_progress",
                "conclusion": None,
                "started_at": _ts(total_end_sec),
                "completed_at": None,
                "steps": [],
            },
        ],
    }

    def api(endpoint: str) -> dict:
        if endpoint.endswith("/runs/1001") or endpoint.endswith("/attempts/1"):
            return run_payload
        if "/jobs?" in endpoint:
            return jobs_payload
        raise KeyError(f"unexpected endpoint: {endpoint}")

    return api


class CiTimingsTests(unittest.TestCase):
    def test_budgets_json_loads_required_keys(self) -> None:
        budgets = ci_timings.load_budgets(BUDGETS_PATH)
        self.assertGreater(budgets["pr_feedback_secs"], 0)
        self.assertGreater(budgets["merge_to_live_secs"], 0)
        self.assertGreater(budgets["client_only_merge_secs"], 0)
        for job in ("scope", "lightweight", "rust-native", "rust-wasm", "cargo-deny", "deploy-client"):
            self.assertIn(job, budgets["per_job_budgets"])

    def test_within_budget_passes_and_writes_artifacts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "1001",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=_fake_api(event="pull_request", native_secs=40, total_end_sec=85),
            )
            self.assertEqual(rc, 0)
            self.assertTrue(out_html.is_file())
            self.assertTrue(out_html.with_suffix(".json").is_file())
            self.assertTrue(out_md.is_file())
            self.assertIn("BUDGET PASS", out_md.read_text(encoding="utf-8"))
            self.assertIn("<svg", out_html.read_text(encoding="utf-8"))

    def test_job_budget_breach_exits_nonzero(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "1001",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=_fake_api(event="pull_request", native_secs=1810, total_end_sec=1820),
            )
            self.assertEqual(rc, 1)
            md = out_md.read_text(encoding="utf-8")
            self.assertIn("BUDGET BREACH", md)
            self.assertIn("Rust native", md)

    def test_synthetic_extra_secs_triggers_budget_breach(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "1001",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--test-extra-secs",
                    "2400",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=_fake_api(event="pull_request", native_secs=40, total_end_sec=85),
            )
            self.assertEqual(rc, 1)
            self.assertIn("BUDGET BREACH", out_md.read_text(encoding="utf-8"))

    def test_client_only_push_uses_client_only_budget(self) -> None:
        budgets = json.loads(BUDGETS_PATH.read_text(encoding="utf-8"))
        collector = ci_timings.Collector(
            "tyler274/ElysianFields",
            api=_fake_api(event="push", native_secs=30, total_end_sec=260),
        )
        run = collector.run(1001, 1)
        ev = ci_timings.evaluate_budgets(run, budgets, client_only=True)
        self.assertEqual(ev.total_metric, "client_only_merge_secs")
        self.assertFalse(ev.passed)

    def test_runner_queue_wait_excluded_from_budget_while_active_time_enforced(self) -> None:
        def _ts(offset_secs: int) -> str:
            mins, secs = divmod(offset_secs, 60)
            hours, mins = divmod(mins, 60)
            return f"2026-12-26T{hours:02d}:{mins:02d}:{secs:02d}Z"

        run_payload = {
            "id": 2002,
            "run_attempt": 1,
            "display_title": "Queued PR CI",
            "head_sha": "fedcba9876543210fedcba9876543210fedcba98",
            "event": "pull_request",
            "status": "in_progress",
            "conclusion": None,
            "run_started_at": _ts(0),
        }
        # Mirrors cross-repo runner queue wait: 1,000s before scope (7s), then 1,000s
        # before parallel jobs spanning 267s -> active = 274s, wall = 2274s, queue = 2000s.
        jobs_payload = {
            "total_count": 5,
            "jobs": [
                {
                    "name": "Select CI scope",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(1000),
                    "completed_at": _ts(1007),
                    "steps": [],
                },
                {
                    "name": "Lightweight checks",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(2007),
                    "completed_at": _ts(2037),
                    "steps": [],
                },
                {
                    "name": "cargo-deny",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(2007),
                    "completed_at": _ts(2062),
                    "steps": [],
                },
                {
                    "name": "Rust Wasm",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(2007),
                    "completed_at": _ts(2093),
                    "steps": [],
                },
                {
                    "name": "Rust native",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(2007),
                    "completed_at": _ts(2274),
                    "steps": [],
                },
            ],
        }

        def api(endpoint: str) -> dict:
            if endpoint.endswith("/runs/2002") or endpoint.endswith("/attempts/1"):
                return run_payload
            if "/jobs?" in endpoint:
                return jobs_payload
            raise KeyError(f"unexpected endpoint: {endpoint}")

        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "2002",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=api,
            )
            self.assertEqual(rc, 0)
            md = out_md.read_text(encoding="utf-8")
            html = out_html.read_text(encoding="utf-8")
            self.assertIn("BUDGET PASS", md)
            self.assertIn("Active execution: **274.0s", md)
            self.assertIn("Total wall clock: **2274.0s", md)
            self.assertIn("Runner queue wait: **2000.0s", md)
            self.assertIn("Runner queue wait:", html)

    def test_active_execution_over_budget_still_fails_even_with_zero_queue_wait(self) -> None:
        def _ts(offset_secs: int) -> str:
            mins, secs = divmod(offset_secs, 60)
            hours, mins = divmod(mins, 60)
            return f"2026-12-26T{hours:02d}:{mins:02d}:{secs:02d}Z"

        run_payload = {
            "id": 2003,
            "run_attempt": 1,
            "display_title": "Slow Active PR CI",
            "head_sha": "0123456789abcdef0123456789abcdef01234567",
            "event": "pull_request",
            "status": "in_progress",
            "conclusion": None,
            "run_started_at": _ts(0),
        }
        # Two genuinely sequential stages within per-job limits (80s <= 90s scope,
        # 2350s <= 2400s rust-wasm) -> true critical path 2430s > 2400s pr_feedback_secs.
        jobs_payload = {
            "total_count": 2,
            "jobs": [
                {
                    "name": "Select CI scope",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(0),
                    "completed_at": _ts(80),
                    "steps": [],
                },
                {
                    "name": "Rust Wasm",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(80),
                    "completed_at": _ts(2430),
                    "steps": [],
                },
            ],
        }

        def api(endpoint: str) -> dict:
            if endpoint.endswith("/runs/2003") or endpoint.endswith("/attempts/1"):
                return run_payload
            if "/jobs?" in endpoint:
                return jobs_payload
            raise KeyError(f"unexpected endpoint: {endpoint}")

        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "2003",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=api,
            )
            self.assertEqual(rc, 1)
            md = out_md.read_text(encoding="utf-8")
            self.assertIn("BUDGET BREACH", md)
            self.assertIn("active critical path (pr_feedback_secs)", md)

    def test_sharded_rust_native_names_normalize_to_rust_native_budget(self) -> None:
        for name in (
            "Rust native",
            "rust-native",
            "Rust native (shard 1/16)",
            "Rust native (shard 16/16)",
            "rust-native (shard 3/16)",
            "Rust native (targeted 1/2)",
            "Rust native (targeted 2/2)",
            "Rust native (targeted 1/3)",
            "Rust native (targeted 3/3)",
            "rust-native (targeted 2/3)",
            "Rust native (desktop & release)",
            "rust-native (desktop & release)",
        ):
            self.assertEqual(ci_timings.normalize_job_key(name), "rust-native")

    def test_parallel_rust_native_shards_enforce_per_shard_and_critical_path_budgets(self) -> None:
        def _ts(offset_secs: int) -> str:
            mins, secs = divmod(offset_secs, 60)
            hours, mins = divmod(mins, 60)
            return f"2026-12-28T{hours:02d}:{mins:02d}:{secs:02d}Z"

        def _run_case(shard_durations: list[int], desktop_dur: int) -> tuple[int, str]:
            run_payload = {
                "id": 3001,
                "run_attempt": 1,
                "display_title": "Sharded Main CI",
                "head_sha": "0123456789abcdef0123456789abcdef01234567",
                "event": "push",
                "status": "completed",
                "conclusion": "success",
                "run_started_at": _ts(0),
            }
            jobs = [
                {
                    "name": f"Rust native (shard {idx}/16)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(10),
                    "completed_at": _ts(10 + dur),
                    "steps": [],
                }
                for idx, dur in enumerate(shard_durations, start=1)
            ]
            jobs.append(
                {
                    "name": "Rust native (desktop & release)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(10),
                    "completed_at": _ts(10 + desktop_dur),
                    "steps": [],
                }
            )
            jobs_payload = {"total_count": len(jobs), "jobs": jobs}

            def api(endpoint: str) -> dict:
                if endpoint.endswith("/runs/3001") or endpoint.endswith("/attempts/1"):
                    return run_payload
                if "/jobs?" in endpoint:
                    return jobs_payload
                raise KeyError(f"unexpected endpoint: {endpoint}")

            with tempfile.TemporaryDirectory() as tmp:
                out_html = Path(tmp) / "report.html"
                out_md = Path(tmp) / "summary.md"
                rc = ci_timings.main(
                    [
                        "run",
                        "--repo",
                        "tyler274/ElysianFields",
                        "--run-id",
                        "3001",
                        "--attempt",
                        "1",
                        "--budgets",
                        str(BUDGETS_PATH),
                        "--check-budgets",
                        "--output",
                        str(out_html),
                        "--summary",
                        str(out_md),
                    ],
                    api=api,
                )
                return rc, out_md.read_text(encoding="utf-8")

        durs_ok = [
            210, 195, 220, 180, 205, 190, 215, 200,
            198, 204, 192, 212, 188, 201, 196, 207,
        ]
        rc_ok, md_ok = _run_case(durs_ok, 240)
        self.assertEqual(rc_ok, 0)
        self.assertIn("BUDGET PASS", md_ok)
        self.assertIn("Active execution: **240.0s", md_ok)

        durs_bad = list(durs_ok)
        durs_bad[2] = 1810
        rc_bad, md_bad = _run_case(durs_bad, 240)
        self.assertEqual(rc_bad, 1)
        self.assertIn("BUDGET BREACH", md_bad)
        self.assertIn("Rust native (shard 3/16)", md_bad)

        rc_desk_bad, md_desk_bad = _run_case(durs_ok, 1815)
        self.assertEqual(rc_desk_bad, 1)
        self.assertIn("BUDGET BREACH", md_desk_bad)
        self.assertIn("Rust native (desktop & release)", md_desk_bad)

    def test_runner_throttled_staggered_shards_measure_true_dag_critical_path(self) -> None:
        def _ts(offset_secs: int) -> str:
            mins, secs = divmod(offset_secs, 60)
            hours, mins = divmod(mins, 60)
            return f"2027-01-02T{hours:02d}:{mins:02d}:{secs:02d}Z"

        run_payload = {
            "id": 4001,
            "run_attempt": 1,
            "display_title": "Throttled Parallel PR CI",
            "head_sha": "0123456789abcdef0123456789abcdef01234567",
            "event": "pull_request",
            "status": "completed",
            "conclusion": "success",
            "run_started_at": _ts(0),
        }
        # Parallel Stage-2 jobs staggered across 60+ min due to org runner concurrency cap.
        jobs_payload = {
            "total_count": 5,
            "jobs": [
                {
                    "name": "Select CI scope",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(0),
                    "completed_at": _ts(8),
                    "steps": [],
                },
                {
                    "name": "cargo-deny",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(10),
                    "completed_at": _ts(70),
                    "steps": [],
                },
                {
                    "name": "Rust Wasm",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(600),
                    "completed_at": _ts(840),
                    "steps": [],
                },
                {
                    "name": "Rust native (shard 2/16)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(1200),
                    "completed_at": _ts(2100),
                    "steps": [],
                },
                {
                    "name": "Rust native (shard 1/16)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(2400),
                    "completed_at": _ts(3698),
                    "steps": [],
                },
            ],
        }

        def api(endpoint: str) -> dict:
            if endpoint.endswith("/runs/4001") or endpoint.endswith("/attempts/1"):
                return run_payload
            if "/jobs?" in endpoint:
                return jobs_payload
            raise KeyError(f"unexpected endpoint: {endpoint}")

        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "4001",
                    "--attempt",
                    "1",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=api,
            )
            self.assertEqual(rc, 0)
            md = out_md.read_text(encoding="utf-8")
            self.assertIn("BUDGET PASS", md)
            self.assertIn("Active execution: **1306.0s", md)
            self.assertIn("Total wall clock: **3698.0s", md)
            self.assertIn("Runner queue wait: **2392.0s", md)

    def test_rerun_failed_shard_does_not_inflate_critical_path(self) -> None:
        def _ts(offset_secs: int) -> str:
            mins, secs = divmod(offset_secs, 60)
            hours, mins = divmod(mins, 60)
            return f"2027-01-02T{hours:02d}:{mins:02d}:{secs:02d}Z"

        run_payload = {
            "id": 4002,
            "run_attempt": 2,
            "display_title": "Rerun PR CI",
            "head_sha": "0123456789abcdef0123456789abcdef01234567",
            "event": "pull_request",
            "status": "completed",
            "conclusion": "success",
            "run_started_at": _ts(0),
        }
        # Attempt-1 jobs finished by 1000s; attempt-2 rerun of shard 1/16 started at 4200s.
        jobs_payload = {
            "total_count": 3,
            "jobs": [
                {
                    "name": "Select CI scope",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(0),
                    "completed_at": _ts(8),
                    "steps": [],
                },
                {
                    "name": "Rust native (shard 2/16)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(10),
                    "completed_at": _ts(940),
                    "steps": [],
                },
                {
                    "name": "Rust native (shard 1/16)",
                    "status": "completed",
                    "conclusion": "success",
                    "started_at": _ts(4200),
                    "completed_at": _ts(5498),
                    "steps": [],
                },
            ],
        }

        def api(endpoint: str) -> dict:
            if endpoint.endswith("/runs/4002") or endpoint.endswith("/attempts/2"):
                return run_payload
            if "/jobs?" in endpoint:
                return jobs_payload
            raise KeyError(f"unexpected endpoint: {endpoint}")

        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "report.html"
            out_md = Path(tmp) / "summary.md"
            rc = ci_timings.main(
                [
                    "run",
                    "--repo",
                    "tyler274/ElysianFields",
                    "--run-id",
                    "4002",
                    "--attempt",
                    "2",
                    "--budgets",
                    str(BUDGETS_PATH),
                    "--check-budgets",
                    "--output",
                    str(out_html),
                    "--summary",
                    str(out_md),
                ],
                api=api,
            )
            self.assertEqual(rc, 0)
            md = out_md.read_text(encoding="utf-8")
            self.assertIn("BUDGET PASS", md)
            self.assertIn("Active execution: **1306.0s", md)


if __name__ == "__main__":
    unittest.main()
