#!/usr/bin/env python3
"""Opt-in CLI to hydrate and verify MTGJSON v5 AtomicCards.json offline cache."""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
import pathlib
import shutil
import sys
import tempfile
import urllib.request

DEFAULT_URL = "https://mtgjson.com/api/v5/AtomicCards.json.gz"
DEFAULT_OUTPUT = pathlib.Path.home() / ".cache" / "elysian-fields" / "AtomicCards.json"
CHUNK_BYTES = 1024 * 1024


def sha256_file(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(CHUNK_BYTES), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_atomic_cards(path: pathlib.Path, expected_sha256: str | None) -> int:
    if not path.is_file():
        print(f"ERROR: missing AtomicCards file at {path}", file=sys.stderr)
        return 1
    size = path.stat().st_size
    if size == 0:
        print(f"ERROR: empty AtomicCards file at {path}", file=sys.stderr)
        return 1
    actual_sha = sha256_file(path)
    if expected_sha256 is not None:
        exp = expected_sha256.strip().lower()
        if actual_sha != exp:
            print(
                f"ERROR: SHA-256 mismatch for {path}: expected {exp}, got {actual_sha}",
                file=sys.stderr,
            )
            return 1
    with path.open("rb") as fh:
        doc = json.load(fh)
    if not isinstance(doc, dict) or not isinstance(doc.get("data"), dict):
        print(f"ERROR: invalid AtomicCards JSON structure at {path}", file=sys.stderr)
        return 1
    meta = doc.get("meta") if isinstance(doc.get("meta"), dict) else {}
    version = meta.get("version", "unknown")
    date = meta.get("date", "unknown")
    count = len(doc["data"])
    print(
        f"OK: {path} size={size} cards={count} version={version} date={date} sha256={actual_sha}"
    )
    return 0


def download_and_extract(
    url: str,
    output: pathlib.Path,
    expected_sha256: str | None,
) -> int:
    output.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix="atomic-cards-", suffix=".json.tmp", dir=str(output.parent))
    tmp_path = pathlib.Path(tmp_name)
    try:
        os.close(fd)
        req = urllib.request.Request(url, headers={"User-Agent": "elysian-fields-hydrate/1.0"})
        digest = hashlib.sha256()
        with urllib.request.urlopen(req, timeout=120) as resp:
            if url.endswith(".gz"):
                with gzip.GzipFile(fileobj=resp) as gz, tmp_path.open("wb") as out_fh:
                    for chunk in iter(lambda: gz.read(CHUNK_BYTES), b""):
                        out_fh.write(chunk)
                        digest.update(chunk)
            else:
                with tmp_path.open("wb") as out_fh:
                    for chunk in iter(lambda: resp.read(CHUNK_BYTES), b""):
                        out_fh.write(chunk)
                        digest.update(chunk)
        actual_sha = digest.hexdigest()
        if expected_sha256 is not None:
            exp = expected_sha256.strip().lower()
            if actual_sha != exp:
                print(
                    f"ERROR: downloaded SHA-256 mismatch: expected {exp}, got {actual_sha}",
                    file=sys.stderr,
                )
                return 1
        shutil.move(str(tmp_path), str(output))
    finally:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)
    return verify_atomic_cards(output, expected_sha256)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Hydrate or verify offline MTGJSON v5 AtomicCards.json cache."
    )
    parser.add_argument("--url", default=DEFAULT_URL, help="Source URL (default: MTGJSON v5 .gz).")
    parser.add_argument(
        "--output",
        type=pathlib.Path,
        default=DEFAULT_OUTPUT,
        help="Destination path for decompressed AtomicCards.json.",
    )
    parser.add_argument(
        "--expected-sha256",
        default=None,
        help="Optional expected lowercase SHA-256 hex digest of the decompressed JSON file.",
    )
    parser.add_argument(
        "--check-only",
        action="store_true",
        help="Strictly offline verification; never performs network access.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    if args.check_only:
        return verify_atomic_cards(args.output, args.expected_sha256)
    return download_and_extract(args.url, args.output, args.expected_sha256)


if __name__ == "__main__":
    raise SystemExit(main())
