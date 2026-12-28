#!/usr/bin/env python3
"""Deterministic cross-platform release manifest generator and verifier.

Generates and verifies ``releases.json`` across the six target platforms
(``wasm-web``, ``linux-x86_64``, ``windows-x86_64``, ``macos-arm64``,
``macos-x86_64``, and ``android-apk``) using pure Python stdlib.

Guarantees:
- Deterministic, timestamp-free JSON output (byte-identical for identical inputs).
- Exact byte sizes and lowercase SHA-256 checksums.
- Strict relative-path validation blocking traversal and symlink escapes.
- Strict HTTPS ``base_url`` validation blocking ``javascript:`` / ``http:`` /
  userinfo / query / fragment injection.
- Fail-closed ``--verify`` mode returning non-zero on any tamper or mismatch.
"""

from __future__ import annotations

import argparse
import hashlib
import hmac
import json
import os
import re
import sys
from pathlib import Path, PurePosixPath
from typing import Dict, List, Optional, Sequence, Tuple
from urllib.parse import urlsplit

SCHEMA_VERSION = 1
CHUNK_SIZE = 65536
MAX_MANIFEST_BYTES = 1024 * 1024
ALLOWED_MANIFEST_KEYS = frozenset({"artifacts", "base_url", "schema_version", "version"})
ALLOWED_ARTIFACT_KEYS = frozenset({"download_url", "path", "platform", "sha256", "size_bytes"})

SUPPORTED_PLATFORMS: Tuple[str, ...] = (
    "wasm-web",
    "linux-x86_64",
    "windows-x86_64",
    "macos-arm64",
    "macos-x86_64",
    "android-apk",
)

DEFAULT_ARTIFACT_PATHS: Dict[str, Tuple[str, ...]] = {
    "wasm-web": (
        "wasm-web/elysianfields-wasm-web.tar.gz",
        "elysianfields-wasm-web.tar.gz",
    ),
    "linux-x86_64": (
        "linux-x86_64/elysianfields-linux-x86_64.tar.gz",
        "elysianfields-linux-x86_64.tar.gz",
    ),
    "windows-x86_64": (
        "windows-x86_64/elysianfields-windows-x86_64.zip",
        "elysianfields-windows-x86_64.zip",
    ),
    "macos-arm64": (
        "macos-arm64/elysianfields-macos-arm64.tar.gz",
        "elysianfields-macos-arm64.tar.gz",
    ),
    "macos-x86_64": (
        "macos-x86_64/elysianfields-macos-x86_64.tar.gz",
        "elysianfields-macos-x86_64.tar.gz",
    ),
    "android-apk": (
        "android-apk/elysianfields-android.apk",
        "elysianfields-android.apk",
    ),
}

_VERSION_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}$")
_SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
_DRIVE_RE = re.compile(r"^[A-Za-z]:")
_SCHEME_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
_HOST_RE = re.compile(r"^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*$")


def _validate_netloc(netloc: str) -> None:
    if ":" in netloc:
        host, port_str = netloc.rsplit(":", 1)
        if not port_str.isdigit():
            raise ValueError(f"invalid port in base URL: {netloc!r}")
        port = int(port_str)
        if port < 1 or port > 65535:
            raise ValueError(f"port out of range 1..=65535 in base URL: {netloc!r}")
    else:
        host = netloc
    if not _HOST_RE.match(host):
        raise ValueError(f"invalid host in base URL: {netloc!r}")


def validate_version(version: str) -> str:
    """Validate a release version label (ASCII, no slashes or whitespace)."""
    if not _VERSION_RE.match(version):
        raise ValueError(f"invalid release version: {version!r}")
    return version


def validate_relative_path(raw_path: str) -> str:
    """Validate a strict relative POSIX artifact path with no traversal."""
    if not raw_path or "\x00" in raw_path:
        raise ValueError(f"invalid empty or NUL path: {raw_path!r}")
    if any(ord(ch) < 32 or ord(ch) == 127 for ch in raw_path):
        raise ValueError(f"control character in artifact path: {raw_path!r}")
    if "\\" in raw_path:
        raise ValueError(f"backslash not allowed in artifact path: {raw_path!r}")
    if raw_path.startswith("/"):
        raise ValueError(f"absolute path not allowed: {raw_path!r}")
    if _DRIVE_RE.match(raw_path) or _SCHEME_RE.match(raw_path):
        raise ValueError(f"drive or URI scheme not allowed in path: {raw_path!r}")
    if "?" in raw_path or "#" in raw_path or "%" in raw_path:
        raise ValueError(f"query/fragment/encoding not allowed in path: {raw_path!r}")

    parts = raw_path.split("/")
    for part in parts:
        if part in ("", ".", ".."):
            raise ValueError(f"invalid path segment {part!r} in {raw_path!r}")

    normalized = PurePosixPath(*parts).as_posix()
    return normalized


def validate_https_base_url(raw_url: str) -> str:
    """Validate a safe HTTPS base URL with no credentials, query, or fragment."""
    if not raw_url or any(ord(ch) <= 32 or ord(ch) == 127 for ch in raw_url):
        raise ValueError(f"invalid base URL: {raw_url!r}")
    parsed = urlsplit(raw_url)
    if parsed.scheme.lower() != "https":
        raise ValueError(f"base URL must use https scheme: {raw_url!r}")
    if not parsed.netloc or parsed.username is not None or parsed.password is not None:
        raise ValueError(f"base URL must have host and no credentials: {raw_url!r}")
    _validate_netloc(parsed.netloc)
    if parsed.query or parsed.fragment:
        raise ValueError(f"query/fragment not allowed in base URL: {raw_url!r}")
    if "\\" in raw_url or ".." in parsed.path.split("/"):
        raise ValueError(f"traversal or backslash not allowed in base URL: {raw_url!r}")

    path = parsed.path.rstrip("/")
    return f"https://{parsed.netloc}{path}"


def join_download_url(base_url: str, rel_path: str) -> str:
    """Safely join a validated HTTPS base URL and validated relative path."""
    clean_base = validate_https_base_url(base_url)
    clean_rel = validate_relative_path(rel_path)
    return f"{clean_base}/{clean_rel}"


def resolve_contained_file(artifacts_dir: Path, rel_path: str) -> Path:
    """Resolve ``rel_path`` under ``artifacts_dir`` and block symlink escapes."""
    clean_rel = validate_relative_path(rel_path)
    root_real = artifacts_dir.resolve(strict=True)
    candidate = root_real.joinpath(*clean_rel.split("/"))
    resolved = candidate.resolve(strict=True)
    if os.path.commonpath([str(root_real), str(resolved)]) != str(root_real):
        raise ValueError(f"artifact path escapes artifacts_dir: {rel_path!r}")
    if not resolved.is_file():
        raise ValueError(f"artifact path is not a regular file: {rel_path!r}")
    return resolved


def sha256_file(path: Path) -> Tuple[str, int]:
    """Compute lowercase SHA-256 hex digest and exact byte size of ``path``."""
    digest = hashlib.sha256()
    total = 0
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(CHUNK_SIZE)
            if not chunk:
                break
            digest.update(chunk)
            total += len(chunk)
    return digest.hexdigest(), total


def parse_artifact_overrides(items: Sequence[str]) -> Dict[str, str]:
    """Parse repeatable ``platform=rel_path`` CLI arguments."""
    overrides: Dict[str, str] = {}
    for item in items:
        if "=" not in item:
            raise ValueError(f"expected platform=rel_path, got: {item!r}")
        platform, rel_path = item.split("=", 1)
        if platform not in SUPPORTED_PLATFORMS:
            raise ValueError(
                f"unknown platform {platform!r}; expected one of {SUPPORTED_PLATFORMS}"
            )
        if platform in overrides:
            raise ValueError(f"duplicate override for platform {platform!r}")
        overrides[platform] = validate_relative_path(rel_path)
    return overrides


def _discover_platform_path(
    artifacts_dir: Path, platform: str, overrides: Dict[str, str]
) -> Optional[str]:
    if platform in overrides:
        rel = overrides[platform]
        candidate = artifacts_dir / rel
        if not candidate.exists():
            raise FileNotFoundError(
                f"missing overridden artifact for {platform}: {rel}"
            )
        return rel
    for candidate_rel in DEFAULT_ARTIFACT_PATHS[platform]:
        if (artifacts_dir / candidate_rel).exists():
            return validate_relative_path(candidate_rel)
    return None


def build_manifest(
    artifacts_dir: Path,
    version: str,
    base_url: str,
    overrides: Optional[Dict[str, str]] = None,
    allow_missing: bool = False,
) -> Dict[str, object]:
    """Build a deterministic ``releases.json`` dict from local artifacts."""
    clean_version = validate_version(version)
    clean_base = validate_https_base_url(base_url)
    root = artifacts_dir.resolve(strict=True)
    if not root.is_dir():
        raise ValueError(f"artifacts_dir is not a directory: {artifacts_dir}")

    override_map = overrides or {}
    artifacts: Dict[str, Dict[str, object]] = {}
    missing: List[str] = []

    for platform in SUPPORTED_PLATFORMS:
        rel = _discover_platform_path(root, platform, override_map)
        if rel is None:
            missing.append(platform)
            continue
        resolved = resolve_contained_file(root, rel)
        digest, size_bytes = sha256_file(resolved)
        artifacts[platform] = {
            "download_url": join_download_url(clean_base, rel),
            "path": rel,
            "platform": platform,
            "sha256": digest,
            "size_bytes": size_bytes,
        }

    if missing and not allow_missing:
        raise FileNotFoundError(
            f"missing required platform artifact(s): {', '.join(missing)}"
        )

    return {
        "artifacts": artifacts,
        "base_url": clean_base,
        "schema_version": SCHEMA_VERSION,
        "version": clean_version,
    }


def serialize_manifest(manifest: Dict[str, object]) -> str:
    """Serialize manifest deterministically as pure-ASCII JSON."""
    return json.dumps(manifest, sort_keys=True, indent=2, ensure_ascii=True) + "\n"


def verify_manifest(
    manifest_path: Path, artifacts_dir: Path, allow_missing: bool = False
) -> List[str]:
    """Verify a manifest file against local artifacts. Returns list of errors."""
    errors: List[str] = []
    try:
        if manifest_path.stat().st_size > MAX_MANIFEST_BYTES:
            return [f"manifest exceeds max size {MAX_MANIFEST_BYTES} bytes"]
        raw = manifest_path.read_text(encoding="utf-8")
        data = json.loads(raw)
    except Exception as exc:
        return [f"failed to read manifest JSON: {exc}"]

    if not isinstance(data, dict):
        return ["manifest root must be a JSON object"]

    extra_root_keys = sorted(set(data.keys()) - ALLOWED_MANIFEST_KEYS)
    if extra_root_keys:
        errors.append(f"unexpected manifest keys: {extra_root_keys}")

    if data.get("schema_version") != SCHEMA_VERSION:
        errors.append(
            f"unsupported schema_version: {data.get('schema_version')!r}"
        )

    version = data.get("version")
    if not isinstance(version, str):
        errors.append("missing or non-string version")
    else:
        try:
            validate_version(version)
        except ValueError as exc:
            errors.append(str(exc))

    base_url = data.get("base_url")
    clean_base: Optional[str] = None
    if not isinstance(base_url, str):
        errors.append("missing or non-string base_url")
    else:
        try:
            clean_base = validate_https_base_url(base_url)
        except ValueError as exc:
            errors.append(str(exc))

    artifacts = data.get("artifacts")
    if not isinstance(artifacts, dict):
        errors.append("missing or non-object artifacts map")
        return errors

    for platform in sorted(artifacts.keys()):
        if platform not in SUPPORTED_PLATFORMS:
            errors.append(f"unknown platform key in manifest: {platform!r}")
            continue
        entry = artifacts[platform]
        if not isinstance(entry, dict):
            errors.append(f"artifact entry for {platform} must be an object")
            continue
        extra_entry_keys = sorted(set(entry.keys()) - ALLOWED_ARTIFACT_KEYS)
        if extra_entry_keys:
            errors.append(f"artifact {platform} unexpected keys: {extra_entry_keys}")
        if entry.get("platform") != platform:
            errors.append(
                f"artifact platform mismatch for {platform}: {entry.get('platform')!r}"
            )
        rel = entry.get("path")
        if not isinstance(rel, str):
            errors.append(f"artifact {platform} missing string path")
            continue
        try:
            clean_rel = validate_relative_path(rel)
        except ValueError as exc:
            errors.append(f"artifact {platform} invalid path: {exc}")
            continue

        if clean_base is not None:
            expected_url = join_download_url(clean_base, clean_rel)
            actual_url = entry.get("download_url")
            if actual_url != expected_url:
                errors.append(
                    f"artifact {platform} download_url mismatch: "
                    f"expected {expected_url!r}, got {actual_url!r}"
                )

        expected_sha = entry.get("sha256")
        if not isinstance(expected_sha, str) or not _SHA256_RE.match(expected_sha):
            errors.append(f"artifact {platform} invalid sha256: {expected_sha!r}")
            continue

        expected_size = entry.get("size_bytes")
        if not isinstance(expected_size, int) or isinstance(expected_size, bool) or expected_size < 0:
            errors.append(f"artifact {platform} invalid size_bytes: {expected_size!r}")
            continue

        try:
            resolved = resolve_contained_file(artifacts_dir, clean_rel)
            actual_sha, actual_size = sha256_file(resolved)
        except Exception as exc:
            errors.append(f"artifact {platform} unreadable: {exc}")
            continue

        if actual_size != expected_size:
            errors.append(
                f"artifact {platform} size mismatch: expected {expected_size}, got {actual_size}"
            )
        if not hmac.compare_digest(actual_sha, expected_sha):
            errors.append(
                f"artifact {platform} sha256 mismatch: expected {expected_sha}, got {actual_sha}"
            )

    if not allow_missing:
        for platform in SUPPORTED_PLATFORMS:
            if platform not in artifacts:
                errors.append(f"missing required platform in manifest: {platform}")

    return errors


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Generate or verify deterministic cross-platform releases.json"
    )
    parser.add_argument(
        "--artifacts-dir",
        required=True,
        type=Path,
        help="Directory containing packaged platform artifacts",
    )
    parser.add_argument(
        "--version",
        help="Release version string (required when generating)",
    )
    parser.add_argument(
        "--base-url",
        help="HTTPS base URL where artifacts are hosted (required when generating)",
    )
    parser.add_argument(
        "--output",
        type=Path,
        help="Output path for generated releases.json (default: <artifacts-dir>/releases.json)",
    )
    parser.add_argument(
        "--artifact",
        action="append",
        default=[],
        help="Explicit platform=rel_path mapping (repeatable)",
    )
    parser.add_argument(
        "--allow-missing",
        action="store_true",
        help="Allow incomplete platform sets during staging builds",
    )
    parser.add_argument(
        "--verify",
        type=Path,
        help="Verify an existing releases.json against --artifacts-dir",
    )
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)

    if args.verify is not None:
        errors = verify_manifest(
            args.verify, args.artifacts_dir, allow_missing=args.allow_missing
        )
        if errors:
            for err in errors:
                print(f"VERIFY FAIL: {err}", file=sys.stderr)
            return 1
        print(f"VERIFY PASS: {args.verify}")
        return 0

    if not args.version or not args.base_url:
        parser.error("--version and --base-url are required when generating a manifest")

    try:
        overrides = parse_artifact_overrides(args.artifact)
        manifest = build_manifest(
            artifacts_dir=args.artifacts_dir,
            version=args.version,
            base_url=args.base_url,
            overrides=overrides,
            allow_missing=args.allow_missing,
        )
    except Exception as exc:
        print(f"GENERATE FAIL: {exc}", file=sys.stderr)
        return 1

    out_path = args.output or (args.artifacts_dir / "releases.json")
    if out_path.is_symlink():
        print(f"GENERATE FAIL: refusing symlink output path: {out_path}", file=sys.stderr)
        return 1
    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = out_path.with_name(f".{out_path.name}.tmp-{os.getpid()}")
    tmp_path.write_text(serialize_manifest(manifest), encoding="utf-8")
    os.replace(tmp_path, out_path)
    print(f"GENERATED: {out_path} ({len(manifest['artifacts'])} platform(s))")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
