#!/usr/bin/env python3
"""Unit tests for scripts/audit_dry_duplication.py fail-closed DRY ratchet."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
SCRIPT = REPO_ROOT / "scripts" / "audit_dry_duplication.py"
BASELINE = REPO_ROOT / "formal" / "dry-ratchet.json"


def _make_mini_workspace(root: Path, *, src_body: str, extra_dep: str = "") -> Path:
    (root / "crates" / "demo-a" / "src").mkdir(parents=True, exist_ok=True)
    (root / "Cargo.toml").write_text(
        '[workspace]\nresolver = "3"\nmembers = ["crates/demo-a"]\n\n[workspace.dependencies]\nserde = "1"\n',
        encoding="utf-8",
    )
    (root / "crates" / "demo-a" / "Cargo.toml").write_text(
        f'[package]\nname = "demo-a"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nserde = {{ workspace = true }}\n{extra_dep}\n',
        encoding="utf-8",
    )
    (root / "crates" / "demo-a" / "src" / "lib.rs").write_text(src_body, encoding="utf-8")
    return root


class TestAuditDryDuplicationRatchet(unittest.TestCase):
    def _run_audit(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPT), *args],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_live_workspace_passes_ratchet(self) -> None:
        proc = self._run_audit("--ratchet", str(BASELINE), "--fail-on-regression")
        self.assertEqual(proc.returncode, 0, msg=proc.stdout + proc.stderr)
        self.assertIn("DRY Ratchet: PASS", proc.stdout)

    def test_regression_catches_new_fnv1a_sha256_splitmix_and_vec3(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_mini_workspace(Path(tmp), src_body="pub fn ok() -> u32 { 1 }\n")
            ratchet_path = ws / "dry-ratchet.json"
            init = self._run_audit("--root", str(ws), "--write-ratchet", str(ratchet_path))
            self.assertEqual(init.returncode, 0, msg=init.stderr)

            cases = [
                ("fnv1a_fn", "pub fn fnv1a_64(bytes: &[u8]) -> u64 { bytes.len() as u64 }\n"),
                ("sha256_fn", "pub fn sha256_hex(bytes: &[u8]) -> usize { bytes.len() }\n"),
                ("splitmix64_struct", "pub struct SplitMix64 { pub state: u64 }\n"),
                ("math_struct", "pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }\n"),
            ]
            for pattern_name, snippet in cases:
                with self.subTest(pattern=pattern_name):
                    (ws / "crates" / "demo-a" / "src" / "lib.rs").write_text(
                        snippet, encoding="utf-8"
                    )
                    proc = self._run_audit(
                        "--root", str(ws), "--ratchet", str(ratchet_path), "--fail-on-regression"
                    )
                    self.assertNotEqual(proc.returncode, 0)
                    self.assertIn(f"duplicate_patterns.{pattern_name}", proc.stdout)

    def test_regression_catches_direct_external_dep(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_mini_workspace(Path(tmp), src_body="pub fn ok() {}\n")
            ratchet_path = ws / "dry-ratchet.json"
            init = self._run_audit("--root", str(ws), "--write-ratchet", str(ratchet_path))
            self.assertEqual(init.returncode, 0, msg=init.stderr)

            _make_mini_workspace(
                ws, src_body="pub fn ok() {}\n", extra_dep='regex = "1.0"\n'
            )
            proc = self._run_audit(
                "--root", str(ws), "--ratchet", str(ratchet_path), "--fail-on-regression"
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("direct_external_deps_count", proc.stdout)

    def test_missing_or_corrupt_ratchet_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_mini_workspace(Path(tmp), src_body="pub fn ok() {}\n")
            missing = ws / "does-not-exist.json"
            proc_missing = self._run_audit(
                "--root", str(ws), "--ratchet", str(missing), "--fail-on-regression"
            )
            self.assertNotEqual(proc_missing.returncode, 0)
            self.assertIn("missing", proc_missing.stdout)

            corrupt = ws / "bad.json"
            corrupt.write_text(json.dumps({"schema_version": 99}), encoding="utf-8")
            proc_corrupt = self._run_audit(
                "--root", str(ws), "--ratchet", str(corrupt), "--fail-on-regression"
            )
            self.assertNotEqual(proc_corrupt.returncode, 0)
            self.assertIn("invalid ratchet baseline schema", proc_corrupt.stdout)


if __name__ == "__main__":
    unittest.main()
