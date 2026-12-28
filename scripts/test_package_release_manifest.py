#!/usr/bin/env python3
"""Unit tests for scripts/package_release_manifest.py."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import package_release_manifest as prm  # noqa: E402


def _populate_all_platforms(root: Path) -> None:
    for idx, platform in enumerate(prm.SUPPORTED_PLATFORMS):
        rel = prm.DEFAULT_ARTIFACT_PATHS[platform][0]
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(f"artifact-{platform}-{idx}\n".encode("ascii"))


class TestPackageReleaseManifest(unittest.TestCase):
    def test_deterministic_byte_identical_manifest_generation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            m1 = prm.build_manifest(
                root, "0.2.0", "https://cdn.example.invalid/releases/v0.2.0/"
            )
            m2 = prm.build_manifest(
                root, "0.2.0", "https://cdn.example.invalid/releases/v0.2.0"
            )
            s1 = prm.serialize_manifest(m1)
            s2 = prm.serialize_manifest(m2)
            self.assertEqual(s1, s2)
            self.assertEqual(len(m1["artifacts"]), len(prm.SUPPORTED_PLATFORMS))
            for ch in s1:
                self.assertLess(ord(ch), 128)

    def test_verify_passes_and_cli_exit_zero(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            manifest_path = root / "releases.json"
            rc_gen = prm.main(
                [
                    "--artifacts-dir",
                    str(root),
                    "--version",
                    "1.0.0",
                    "--base-url",
                    "https://downloads.example.invalid/ef/v1.0.0",
                    "--output",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc_gen, 0)
            rc_ver = prm.main(
                [
                    "--artifacts-dir",
                    str(root),
                    "--verify",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc_ver, 0)

    def test_verify_rejects_sha256_and_size_tampering(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            manifest_path = root / "releases.json"
            manifest = prm.build_manifest(
                root, "1.0.0", "https://downloads.example.invalid/ef/v1.0.0"
            )
            manifest_path.write_text(
                prm.serialize_manifest(manifest), encoding="utf-8"
            )

            apk_rel = prm.DEFAULT_ARTIFACT_PATHS["android-apk"][0]
            (root / apk_rel).write_bytes(b"tampered-payload-definitely-longer-bytes")
            errors = prm.verify_manifest(manifest_path, root)
            self.assertTrue(any("size mismatch" in e for e in errors))
            self.assertTrue(any("sha256 mismatch" in e for e in errors))
            self.assertEqual(
                prm.main(
                    ["--artifacts-dir", str(root), "--verify", str(manifest_path)]
                ),
                1,
            )

    def test_rejects_path_traversal_absolute_and_symlink_escape(self) -> None:
        bad_paths = [
            "",
            "../evil.zip",
            "linux-x86_64/../../etc/passwd",
            "/etc/passwd",
            "windows-x86_64\\app.zip",
            "C:/temp/app.zip",
            "javascript:alert(1)",
            "a/b?foo=bar",
            "a/b#frag",
        ]
        for raw in bad_paths:
            with self.assertRaises(ValueError, msg=f"should reject {raw!r}"):
                prm.validate_relative_path(raw)

        with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as outside:
            root = Path(tmp)
            secret = Path(outside) / "secret.bin"
            secret.write_bytes(b"outside")
            link = root / "android-apk" / "escape.apk"
            link.parent.mkdir(parents=True, exist_ok=True)
            os.symlink(secret, link)
            with self.assertRaises(ValueError):
                prm.resolve_contained_file(root, "android-apk/escape.apk")

    def test_rejects_javascript_http_and_malformed_base_urls(self) -> None:
        bad_urls = [
            "",
            "javascript:alert(1)",
            "http://cdn.example.invalid/releases",
            "data:text/html,hi",
            "file:///etc/passwd",
            "https://user:pass@cdn.example.invalid/releases",
            "https://cdn.example.invalid/releases?token=1",
            "https://cdn.example.invalid/releases#frag",
            "https://cdn.example.invalid/a/../b",
            "https://..:99999/releases",
            "https://cdn.example.invalid:0/releases",
        ]
        for url in bad_urls:
            with self.assertRaises(ValueError, msg=f"should reject {url!r}"):
                prm.validate_https_base_url(url)

    def test_missing_platform_fails_closed_unless_allow_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            (root / prm.DEFAULT_ARTIFACT_PATHS["macos-x86_64"][0]).unlink()

            with self.assertRaises(FileNotFoundError):
                prm.build_manifest(
                    root, "0.3.0", "https://cdn.example.invalid/releases/v0.3.0"
                )

            partial = prm.build_manifest(
                root,
                "0.3.0",
                "https://cdn.example.invalid/releases/v0.3.0",
                allow_missing=True,
            )
            self.assertNotIn("macos-x86_64", partial["artifacts"])
            manifest_path = root / "releases.json"
            manifest_path.write_text(
                prm.serialize_manifest(partial), encoding="utf-8"
            )
            self.assertTrue(
                any(
                    "missing required platform" in e
                    for e in prm.verify_manifest(manifest_path, root)
                )
            )
            self.assertEqual(
                prm.verify_manifest(manifest_path, root, allow_missing=True), []
            )

    def test_verify_rejects_mismatched_download_url(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            manifest = prm.build_manifest(
                root, "0.4.0", "https://cdn.example.invalid/releases/v0.4.0"
            )
            manifest["artifacts"]["wasm-web"]["download_url"] = (
                "javascript:alert(1)"
            )
            manifest_path = root / "releases.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            errors = prm.verify_manifest(manifest_path, root)
            self.assertTrue(
                any("download_url mismatch" in e for e in errors)
            )

    def test_verify_rejects_unexpected_keys(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_all_platforms(root)
            manifest = prm.build_manifest(
                root, "0.5.0", "https://cdn.example.invalid/releases/v0.5.0"
            )
            manifest["extra_key"] = "sneaky"
            manifest["artifacts"]["wasm-web"]["rogue"] = 1
            manifest_path = root / "releases.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            errors = prm.verify_manifest(manifest_path, root)
            self.assertTrue(any("unexpected manifest keys" in e for e in errors))
            self.assertTrue(any("unexpected keys" in e for e in errors))


if __name__ == "__main__":
    unittest.main()
