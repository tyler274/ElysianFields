#!/usr/bin/env python3
"""Opt-in offline-first hydrator for public MTGJSON, Spellbook, Moxfield, Archidekt, and EDHREC corpora.

Never touches the network unless `--fetch` is explicitly supplied. Without `--fetch`
(or with `--dry-run`), prints the planned artifact manifest and optionally writes a
deterministic SHA-256 dry-run manifest to `--out-dir`.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import sys
import time
import urllib.error
import urllib.request

DEFAULT_SOURCES = ("mtgjson", "spellbook", "moxfield", "archidekt", "edhrec")
USER_AGENT = "ElysianFields-MtgCorpusHydrator/0.1 (research-offline-mirror)"


@dataclass(frozen=True)
class SourceEndpoint:
    source: str
    filename: str
    url: str
    notes: str


PLANNED_ENDPOINTS: tuple[SourceEndpoint, ...] = (
    SourceEndpoint(
        source="mtgjson",
        filename="mtgjson_atomic_cards.json",
        url="https://mtgjson.com/api/v5/AtomicCards.json",
        notes="MTGJSON v5 canonical atomic card definitions (all faces/layouts).",
    ),
    SourceEndpoint(
        source="spellbook",
        filename="commander_spellbook_variants.json",
        url="https://backend.commanderspellbook.com/variants/?limit=25",
        notes="Commander Spellbook public combo variants API (paginated JSON).",
    ),
    SourceEndpoint(
        source="moxfield",
        filename="moxfield_sample_deck.json",
        url="https://api2.moxfield.com/v2/decks/public",
        notes="Moxfield public read-only deck listing endpoint (respect rate limits).",
    ),
    SourceEndpoint(
        source="archidekt",
        filename="archidekt_sample_deck.json",
        url="https://archidekt.com/api/decks/cards/",
        notes="Archidekt public read-only deck discovery endpoint.",
    ),
    SourceEndpoint(
        source="edhrec",
        filename="edhrec_top_commanders.json",
        url="https://json.edhrec.com/pages/commanders/year.json",
        notes="EDHREC static JSON snapshot for top commanders.",
    ),
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def select_endpoints(raw_sources: str | None) -> list[SourceEndpoint]:
    if not raw_sources:
        return list(PLANNED_ENDPOINTS)
    wanted = {part.strip().lower() for part in raw_sources.split(",") if part.strip()}
    unknown = sorted(wanted - set(DEFAULT_SOURCES))
    if unknown:
        raise ValueError(f"unknown source(s): {', '.join(unknown)}")
    return [ep for ep in PLANNED_ENDPOINTS if ep.source in wanted]


def build_manifest_entry(
    endpoint: SourceEndpoint,
    status: str,
    byte_count: int = 0,
    digest_sha256: str = "",
) -> dict[str, object]:
    return {
        "source": endpoint.source,
        "filename": endpoint.filename,
        "url": endpoint.url,
        "status": status,
        "bytes": byte_count,
        "sha256": digest_sha256,
        "notes": endpoint.notes,
    }


def fetch_endpoint(endpoint: SourceEndpoint, timeout_secs: float) -> bytes:
    request = urllib.request.Request(
        endpoint.url,
        headers={"User-Agent": USER_AGENT, "Accept": "application/json"},
        method="GET",
    )
    with urllib.request.urlopen(request, timeout=timeout_secs) as response:
        return response.read()


def run_hydration(
    *,
    out_dir: Path,
    endpoints: list[SourceEndpoint],
    do_fetch: bool,
    dry_run: bool,
    rate_limit_ms: int,
    max_items: int,
    timeout_secs: float,
) -> dict[str, object]:
    effective_fetch = do_fetch and not dry_run
    entries: list[dict[str, object]] = []

    if effective_fetch:
        out_dir.mkdir(parents=True, exist_ok=True)
        for index, endpoint in enumerate(endpoints[:max_items]):
            if index > 0 and rate_limit_ms > 0:
                time.sleep(rate_limit_ms / 1000.0)
            try:
                payload = fetch_endpoint(endpoint, timeout_secs)
            except (urllib.error.URLError, TimeoutError, OSError) as exc:
                entries.append(
                    build_manifest_entry(endpoint, status=f"error:{type(exc).__name__}")
                )
                continue
            target = out_dir / endpoint.filename
            target.write_bytes(payload)
            entries.append(
                build_manifest_entry(
                    endpoint,
                    status="fetched",
                    byte_count=len(payload),
                    digest_sha256=sha256_bytes(payload),
                )
            )
    else:
        for endpoint in endpoints[:max_items]:
            planned_digest = sha256_bytes(f"{endpoint.source}:{endpoint.url}".encode("utf-8"))
            entries.append(
                build_manifest_entry(
                    endpoint,
                    status="dry_run_planned",
                    byte_count=0,
                    digest_sha256=planned_digest,
                )
            )

    manifest_body = json.dumps(
        {
            "schema_version": 1,
            "mode": "fetch" if effective_fetch else "dry_run",
            "out_dir": str(out_dir),
            "rate_limit_ms": rate_limit_ms,
            "network_accessed": effective_fetch,
            "artifacts": entries,
        },
        indent=2,
        sort_keys=True,
    )
    manifest: dict[str, object] = json.loads(manifest_body)
    manifest["manifest_sha256"] = sha256_bytes(manifest_body.encode("utf-8"))

    if effective_fetch:
        manifest_path = out_dir / "manifest.json"
        manifest_path.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    return manifest


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Offline-first hydrator for MTGJSON, Commander Spellbook, Moxfield, "
            "Archidekt, and EDHREC JSON corpora. Never accesses the network without --fetch."
        )
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=Path(".cache/mtg-corpus"),
        help="Destination directory for fetched JSON snapshots and manifest.json.",
    )
    parser.add_argument(
        "--sources",
        type=str,
        default=None,
        help=f"Comma-separated source filter (available: {', '.join(DEFAULT_SOURCES)}).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Plan endpoints and emit deterministic SHA-256 manifest without network calls.",
    )
    parser.add_argument(
        "--fetch",
        action="store_true",
        help="Explicit opt-in flag enabling polite HTTP downloads (disabled by default).",
    )
    parser.add_argument(
        "--rate-limit-ms",
        type=int,
        default=1000,
        help="Polite delay between consecutive HTTP requests when --fetch is enabled.",
    )
    parser.add_argument(
        "--max-items",
        type=int,
        default=25,
        help="Maximum number of endpoints to include.",
    )
    parser.add_argument(
        "--timeout-secs",
        type=float,
        default=30.0,
        help="Per-request HTTP timeout in seconds when --fetch is enabled.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.rate_limit_ms < 0:
        print("error: --rate-limit-ms must be >= 0", file=sys.stderr)
        return 2
    if args.max_items <= 0:
        print("error: --max-items must be > 0", file=sys.stderr)
        return 2
    try:
        endpoints = select_endpoints(args.sources)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    manifest = run_hydration(
        out_dir=args.out_dir,
        endpoints=endpoints,
        do_fetch=args.fetch,
        dry_run=args.dry_run or not args.fetch,
        rate_limit_ms=args.rate_limit_ms,
        max_items=args.max_items,
        timeout_secs=args.timeout_secs,
    )
    print(json.dumps(manifest, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
