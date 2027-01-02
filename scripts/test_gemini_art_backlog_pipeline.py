#!/usr/bin/env python3
"""Unit tests for scripts/gemini_art_backlog_pipeline.py (pure ASCII, stdlib only)."""

from __future__ import annotations

import hashlib
import io
import json
import os
import struct
import sys
import tempfile
import unittest
import zlib
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import gemini_art_backlog_pipeline as pipe  # noqa: E402


def _make_png(width: int = 8, height: int = 6) -> bytes:
    """Create a minimal valid RGBA PNG byte payload with exact dimensions."""

    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    raw_rows = b"".join(b"\x00" + (b"\x20\x40\x80\xff" * width) for _ in range(height))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(raw_rows)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def _make_jpeg_stub(width: int = 12, height: int = 16) -> bytes:
    """Create minimal valid JPEG SOI + SOF0 header + EOI bytes."""
    sof0_payload = struct.pack(">BHHB", 8, height, width, 3) + (b"\x01\x11\x00" * 3)
    sof0 = b"\xff\xc0" + struct.pack(">H", len(sof0_payload) + 2) + sof0_payload
    return b"\xff\xd8\xff\xe0\x00\x04\x00\x00" + sof0 + b"\xff\xd9"


def _make_webp_vp8x(width: int = 20, height: int = 10) -> bytes:
    """Create minimal valid WebP VP8X container bytes with dimensions."""
    w_bytes = (width - 1).to_bytes(3, "little")
    h_bytes = (height - 1).to_bytes(3, "little")
    vp8x_payload = b"\x00\x00\x00\x00" + w_bytes + h_bytes
    body = b"WEBP" + b"VP8X" + struct.pack("<I", len(vp8x_payload)) + vp8x_payload
    return b"RIFF" + struct.pack("<I", len(body)) + body


def _sample_hsr_regen_plan() -> dict[str, object]:
    ref_sha = hashlib.sha256(b"reference-card-bytes").hexdigest()
    return {
        "schema_version": 1,
        "batch_id": "test-batch-01",
        "total_jobs": 1,
        "clean_room_pass_count": 1,
        "jobs": [
            {
                "job_id": "regen-lea-001-f0-" + ref_sha[:12],
                "source_cache_key": "astral beacon|lea|001|f0|normal",
                "reference_sha256": ref_sha,
                "output_cache_key": "astral beacon|lea|001|f0|normal|hsr_ai_generated",
                "output_origin": "hsr_ai_generated",
                "positive_prompt": "Clean-room sci-fantasy orbital lighthouse illustration, crisp framing.",
                "negative_prompt": "watermark, text overlay, logo",
                "composition_preservation_strength": 0.68,
                "style_transfer_mode": "img2img_composition_lock",
                "recommended_seed": 424242,
                "clean_room_lint_ok": True,
            }
        ],
        "registered_outputs": [],
    }


def _run_cli(argv: list[str]) -> tuple[int, str, str]:
    out_buf = io.StringIO()
    err_buf = io.StringIO()
    with redirect_stdout(out_buf), redirect_stderr(err_buf):
        rc = pipe.main(argv)
    return rc, out_buf.getvalue(), err_buf.getvalue()


class TestCatalogAndLint(unittest.TestCase):
    def test_builtin_catalog_counts_and_uniqueness(self) -> None:
        jobs = pipe.collect_catalog("all")
        self.assertEqual(len(jobs), 79)

        ids = [j.asset_id for j in jobs]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(ids, sorted(ids))

        counts: dict[str, int] = {}
        for job in jobs:
            counts[job.category] = counts.get(job.category, 0) + 1
            self.assertEqual(job.license_tier, "clean_room_original")
            self.assertTrue(job.commercial_safe)
            self.assertFalse(job.target_relpath.startswith("assets/generated_cards/"))
            self.assertFalse(job.target_relpath.startswith("assets/cards/"))

        self.assertEqual(
            counts,
            {
                "cards": 14,
                "characters": 10,
                "garments": 8,
                "environments": 6,
                "intaglio": 12,
                "ui_plates": 9,
                "hair": 8,
                "commercial": 12,
            },
        )
        image_count = sum(1 for j in jobs if j.is_image_job())
        audio_count = sum(1 for j in jobs if not j.is_image_job())
        self.assertEqual(image_count, 76)
        self.assertEqual(audio_count, 3)

    def test_clean_room_linter_rejects_blocked_terms_spoilers_and_attribution(self) -> None:
        self.assertEqual(
            pipe.lint_text_clean_room("prompt", "Original celestial brass observatory vista."),
            [],
        )

        # Franchise token (constructed dynamically)
        bad_ip = "Style inspired by " + "hon" + "kai star " + "rail."
        hits = pipe.lint_text_clean_room("prompt", bad_ip)
        self.assertTrue(any("blocked" in h for h in hits), hits)

        # Pre-Book-5A obfuscated spoiler token
        obfuscated = "n\u200b\uff49h1lux"
        hits = pipe.lint_text_clean_room("prompt", obfuscated)
        self.assertTrue(any("spoiler" in h for h in hits), hits)

        # Reversed bidi spoiler token
        bidi_rev = "\u202e" + "xul" + "ihin" + "\u202c"
        hits = pipe.lint_text_clean_room("prompt", bidi_rev)
        self.assertTrue(any("spoiler" in h for h in hits), hits)

        # Attribution trailer string
        attr = "Co-Authored" + "-By: Someone"
        hits = pipe.lint_text_clean_room("prompt", attr)
        self.assertTrue(any("attribution" in h for h in hits), hits)

        # Non-ASCII
        hits = pipe.lint_text_clean_room("prompt", "cafe\u0301")
        self.assertTrue(any("non-ASCII" in h for h in hits), hits)

        # Home path and issue prefix
        self.assertTrue(pipe.lint_text_clean_room("prompt", "/" + "home" + "/user/x"))
        self.assertTrue(pipe.lint_text_clean_room("prompt", "DA" + "B-1234"))

    def test_clean_room_linter_blocks_dirty_hsr_regen_plan(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            bad_plan = _sample_hsr_regen_plan()
            jobs = bad_plan["jobs"]
            assert isinstance(jobs, list)
            jobs[0]["positive_prompt"] = "Portrait of " + "kaf" + "ka in neon rain."
            plan_path = Path(tmp) / "bad_regen.json"
            plan_path.write_text(json.dumps(bad_plan), encoding="utf-8")
            rc, _out, err = _run_cli(["plan", "--hsr-regen-plan", str(plan_path)])
            self.assertEqual(rc, 1)
            self.assertIn("clean-room lint failed", err)


class TestPlanCommand(unittest.TestCase):
    def test_plan_is_deterministic_and_sorted(self) -> None:
        rc1, out1, err1 = _run_cli(["plan", "--category", "all"])
        rc2, out2, err2 = _run_cli(["plan", "--category", "all"])
        self.assertEqual(rc1, 0, err1)
        self.assertEqual(rc2, 0, err2)
        self.assertEqual(out1, out2)

        payload = json.loads(out1)
        self.assertEqual(payload["total_jobs"], 79)
        self.assertEqual(payload["image_jobs"], 76)
        self.assertEqual(payload["audio_brief_jobs"], 3)
        self.assertTrue(payload["all_clean_room_passed"])
        self.assertTrue(payload["offline_default"])

        ids = [j["asset_id"] for j in payload["jobs"]]
        self.assertEqual(ids, sorted(ids))

        intaglio_job = next(j for j in payload["jobs"] if j["asset_id"].startswith("v2-intaglio-"))
        self.assertTrue(intaglio_job["target_relpath"].startswith("assets/gems/intaglio/"))
        self.assertEqual(intaglio_job["gemini_api_argv"][:4], ["gemini-api", "image", "-m", "gemini-nano-banana-3"])

    def test_plan_category_filtering_and_hsr_regen_merge(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            regen_path = Path(tmp) / "hsr_regen.json"
            regen_path.write_text(json.dumps(_sample_hsr_regen_plan()), encoding="utf-8")

            rc, out, err = _run_cli(
                ["plan", "--category", "cards", "--hsr-regen-plan", str(regen_path)]
            )
            self.assertEqual(rc, 0, err)
            payload = json.loads(out)
            self.assertEqual(payload["total_jobs"], 15)
            regen_entries = [
                j for j in payload["jobs"] if j.get("output_origin") == "hsr_ai_generated"
            ]
            self.assertEqual(len(regen_entries), 1)
            self.assertEqual(regen_entries[0]["slot_kind"], "card_art_2d")
            self.assertTrue(regen_entries[0]["target_relpath"].startswith("assets/art/cards/hsr_regen/"))

            rc_ui, out_ui, err_ui = _run_cli(["plan", "--category", "ui_plates"])
            self.assertEqual(rc_ui, 0, err_ui)
            ui_payload = json.loads(out_ui)
            self.assertEqual(ui_payload["total_jobs"], 9)
            self.assertTrue(
                all(j["target_relpath"].startswith("assets/ui/plates/") for j in ui_payload["jobs"])
            )

            out_file = Path(tmp) / "plan_out.json"
            rc_file, _o, err_file = _run_cli(["plan", "--category", "hair", "--out", str(out_file)])
            self.assertEqual(rc_file, 0, err_file)
            hair_payload = json.loads(out_file.read_text(encoding="utf-8"))
            self.assertEqual(hair_payload["total_jobs"], 8)


class TestRunCommand(unittest.TestCase):
    def test_run_default_dry_run_previews_without_network(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rc, out, err = _run_cli(
                [
                    "run",
                    "--category",
                    "hair",
                    "--assets-root",
                    str(root),
                    "--manifest",
                    str(root / "manifest.json"),
                ]
            )
            self.assertEqual(rc, 0, err)
            summary = json.loads(out)
            self.assertTrue(summary["dry_run"])
            self.assertFalse(summary["confirm_network"])
            self.assertEqual(summary["planned_count"], 8)
            self.assertEqual(summary["executed_count"], 0)
            self.assertFalse((root / "manifest.json").exists())

    def test_run_refuses_live_without_confirm_network(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rc, _out, err = _run_cli(
                [
                    "run",
                    "--category",
                    "hair",
                    "--no-dry-run",
                    "--assets-root",
                    str(root),
                    "--manifest",
                    str(root / "manifest.json"),
                ]
            )
            self.assertEqual(rc, 2)
            self.assertIn("--confirm-network", err)

    def test_run_rejects_rate_limit_below_250ms(self) -> None:
        rc, _out, err = _run_cli(["run", "--rate-limit-ms", "249"])
        self.assertEqual(rc, 2)
        self.assertIn("250", err)

    def test_run_resume_skips_verified_existing_targets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            png_bytes = _make_png(16, 16)
            target_rel = "assets/hair/wave2/v2-hair-asymmetric-bob.png"
            target_path = root / target_rel
            target_path.parent.mkdir(parents=True, exist_ok=True)
            target_path.write_bytes(png_bytes)

            manifest_path = root / "manifest.json"
            manifest_payload = {
                "schema_version": 1,
                "entries": [
                    {
                        "asset_id": "v2-hair-asymmetric-bob",
                        "target_relpath": target_rel,
                        "sha256": hashlib.sha256(png_bytes).hexdigest(),
                        "size_bytes": len(png_bytes),
                        "license_tier": "clean_room_original",
                        "commercial_safe": True,
                    }
                ],
            }
            manifest_path.write_text(json.dumps(manifest_payload), encoding="utf-8")

            rc, out, err = _run_cli(
                [
                    "run",
                    "--category",
                    "hair",
                    "--assets-root",
                    str(root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 0, err)
            summary = json.loads(out)
            self.assertEqual(summary["skipped_verified_count"], 1)
            self.assertEqual(summary["skipped_verified"], ["v2-hair-asymmetric-bob"])
            self.assertEqual(summary["planned_count"], 7)

    def test_run_live_mocked_subprocess_writes_manifest_and_validates_magic(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest_path = root / "manifest.json"
            png_bytes = _make_png(10, 12)

            def fake_subprocess_run(argv: list[str], **_kwargs: object) -> mock.MagicMock:
                out_idx = argv.index("--out") + 1
                Path(argv[out_idx]).write_bytes(png_bytes)
                res = mock.MagicMock()
                res.returncode = 0
                res.stderr = ""
                return res

            with (
                mock.patch("gemini_art_backlog_pipeline.subprocess.run", side_effect=fake_subprocess_run),
                mock.patch("gemini_art_backlog_pipeline.time.sleep") as sleep_mock,
            ):
                rc, out, err = _run_cli(
                    [
                        "run",
                        "--category",
                        "environments",
                        "--no-dry-run",
                        "--confirm-network",
                        "--rate-limit-ms",
                        "300",
                        "--assets-root",
                        str(root),
                        "--manifest",
                        str(manifest_path),
                    ]
                )
            self.assertEqual(rc, 0, err)
            summary = json.loads(out)
            self.assertEqual(summary["executed_count"], 6)
            self.assertEqual(sleep_mock.call_count, 5)
            sleep_mock.assert_called_with(0.3)

            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(manifest["completed_count"], 6)
            self.assertEqual(manifest["total_backlog_count"], 79)
            self.assertEqual(manifest["coverage_pct"], round((6 / 79) * 100.0, 2))
            self.assertEqual(manifest["entries"][0]["width"], 10)
            self.assertEqual(manifest["entries"][0]["height"], 12)


class TestIngestDirCommand(unittest.TestCase):
    def test_ingest_dir_validates_formats_hashes_coverage_and_art_cache(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            src = base / "incoming"
            assets_root = base / "assets_out"
            art_cache_dir = base / "art_cache_staging"
            manifest_path = assets_root / "art" / "manifest.json"
            regen_path = base / "hsr_regen.json"
            src.mkdir()

            regen_plan = _sample_hsr_regen_plan()
            regen_id = regen_plan["jobs"][0]["job_id"]  # type: ignore[index]
            regen_path.write_text(json.dumps(regen_plan), encoding="utf-8")

            png_card = _make_png(15, 21)
            jpg_plate = _make_jpeg_stub(19, 10)
            webp_intaglio = _make_webp_vp8x(24, 24)
            png_regen = _make_png(30, 42)
            png_comm = _make_png(16, 9)

            (src / "w1-card-cmdr-astral-marshal_v1.png").write_bytes(png_card)
            (src / "v2-ui-punk-backdrop-halftone.jpg").write_bytes(jpg_plate)
            (src / "v2-intaglio-crest-solar-scales.webp").write_bytes(webp_intaglio)
            (src / f"{regen_id}.png").write_bytes(png_regen)
            (src / "repl_3d_frost_warden_render.png").write_bytes(png_comm)
            (src / "unmatched_sample.png").write_bytes(_make_png(4, 4))

            rc, out, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(src),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                    "--art-cache-dir",
                    str(art_cache_dir),
                    "--hsr-regen-plan",
                    str(regen_path),
                ]
            )
            self.assertEqual(rc, 0, err)
            report = json.loads(out)
            self.assertEqual(report["ingested_count"], 5)
            self.assertEqual(report["unmatched_files"], ["unmatched_sample.png"])
            self.assertEqual(report["total_backlog_count"], 80)
            self.assertEqual(report["completed_count"], 5)
            self.assertEqual(report["coverage_pct"], round((5 / 80) * 100.0, 2))
            self.assertEqual(report["art_cache_export_count"], 2)

            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            by_id = {e["asset_id"]: e for e in manifest["entries"]}
            self.assertEqual(sorted(by_id.keys()), [e["asset_id"] for e in manifest["entries"]])

            card_entry = by_id["w1-card-cmdr-astral-marshal"]
            self.assertEqual(card_entry["sha256"], hashlib.sha256(png_card).hexdigest())
            self.assertEqual(card_entry["size_bytes"], len(png_card))
            self.assertEqual((card_entry["width"], card_entry["height"]), (15, 21))
            self.assertEqual(card_entry["target_relpath"], "assets/art/cards/wave1/w1-card-cmdr-astral-marshal.png")

            ui_entry = by_id["v2-ui-punk-backdrop-halftone"]
            self.assertEqual(ui_entry["target_relpath"], "assets/ui/plates/v2-ui-punk-backdrop-halftone.jpg")
            self.assertEqual((ui_entry["width"], ui_entry["height"]), (19, 10))

            int_entry = by_id["v2-intaglio-crest-solar-scales"]
            self.assertEqual(int_entry["target_relpath"], "assets/gems/intaglio/v2-intaglio-crest-solar-scales.webp")
            self.assertEqual((int_entry["width"], int_entry["height"]), (24, 24))

            comm_entry = by_id["repl.3d.frost_warden"]
            self.assertEqual(comm_entry["target_relpath"], "assets/models/turnarounds/commercial/repl_3d_frost_warden.png")

            staged_files = sorted(p.name for p in art_cache_dir.iterdir())
            self.assertEqual(
                staged_files,
                [
                    "lea__001__f0__astral_beacon.png",
                    "w1__w1-card-cmdr-astral-marshal__f0__orin_vesper.png",
                ],
            )
            self.assertTrue(
                all(e["origin"] == "hsr_ai_generated" for e in manifest["art_cache_exports"])
            )

    def test_ingest_dir_rejects_corrupt_empty_traversal_and_symlink(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            assets_root = base / "assets_out"
            manifest_path = base / "manifest.json"

            # Corrupt magic bytes
            src_corrupt = base / "corrupt"
            src_corrupt.mkdir()
            (src_corrupt / "w1-hair-dummy.png").write_bytes(b"not-an-image")
            (src_corrupt / "v2-hair-asymmetric-bob.png").write_bytes(b"not-an-image")
            rc, _o, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(src_corrupt),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 1)
            self.assertIn("corrupt", err)

            # Empty file
            src_empty = base / "empty"
            src_empty.mkdir()
            (src_empty / "v2-hair-asymmetric-bob.png").write_bytes(b"")
            rc, _o, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(src_empty),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 1)
            self.assertIn("empty", err)

            # Traversal in --source
            rc, _o, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(base / ".." / base.name),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 1)
            self.assertIn("..", err)

            # Symlink inside source dir
            src_sym = base / "sym"
            src_sym.mkdir()
            real_img = base / "real.png"
            real_img.write_bytes(_make_png(4, 4))
            os.symlink(real_img, src_sym / "v2-hair-asymmetric-bob.png")
            rc, _o, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(src_sym),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 1)
            self.assertIn("symlink", err)

    def test_ingest_dir_normalizes_separators_and_picks_latest_timestamp_or_mtime(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            src = base / "drafts"
            assets_root = base / "assets_out"
            manifest_path = base / "manifest.json"
            src.mkdir()

            old_jpg = _make_jpeg_stub(12, 12)
            new_jpg = _make_jpeg_stub(32, 24)
            older_mtime_path = src / "v2_intaglio_crimson_duelist_1798857761452.jpg"
            newer_ts_path = src / "v2_intaglio_crimson_duelist_1798857805965.jpg"
            older_mtime_path.write_bytes(old_jpg)
            newer_ts_path.write_bytes(new_jpg)
            # Force the lower timestamp file to have a newer mtime to verify numeric timestamp wins.
            os.utime(older_mtime_path, (2_000_000_000, 2_000_000_000))
            os.utime(newer_ts_path, (1_900_000_000, 1_900_000_000))

            # Two untimestamped drafts for same asset_id: newer mtime wins.
            a_png = _make_png(8, 8)
            b_png = _make_png(14, 14)
            draft_a = src / "v2_hair_asymmetric_bob_alpha.png"
            draft_b = src / "v2_hair_asymmetric_bob_beta.png"
            draft_a.write_bytes(a_png)
            draft_b.write_bytes(b_png)
            os.utime(draft_a, (1_800_000_000, 1_800_000_000))
            os.utime(draft_b, (1_950_000_000, 1_950_000_000))

            rc, out, err = _run_cli(
                [
                    "ingest-dir",
                    "--source",
                    str(src),
                    "--assets-root",
                    str(assets_root),
                    "--manifest",
                    str(manifest_path),
                ]
            )
            self.assertEqual(rc, 0, err)
            report = json.loads(out)
            self.assertEqual(report["ingested_count"], 2)
            self.assertEqual(
                report["superseded_drafts"],
                [
                    "v2_hair_asymmetric_bob_alpha.png",
                    "v2_intaglio_crimson_duelist_1798857761452.jpg",
                ],
            )
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            by_id = {e["asset_id"]: e for e in manifest["entries"]}
            duelist = by_id["v2-intaglio-bust-crimson-duelist"]
            self.assertEqual(duelist["sha256"], hashlib.sha256(new_jpg).hexdigest())
            self.assertEqual((duelist["width"], duelist["height"]), (32, 24))
            bob = by_id["v2-hair-asymmetric-bob"]
            self.assertEqual(bob["sha256"], hashlib.sha256(b_png).hexdigest())
            self.assertEqual((bob["width"], bob["height"]), (14, 14))


if __name__ == "__main__":
    unittest.main()
