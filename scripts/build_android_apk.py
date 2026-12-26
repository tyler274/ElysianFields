#!/usr/bin/env python3
"""Deterministic clean-room Android APK builder for Curie Mobile (`fields.elysian.mobile`).

Compiles the pure-Kotlin OS shims (`platform/android/src/main/kotlin`) together with the
native Android Activity host (`platform/android/android-app/src/main/kotlin`) against
Android SDK Platform 35, packages resources via `aapt2`, dexes via `d8`, aligns via
`zipalign`, and debug-signs via `apksigner` into `target/android/elysian-mobile-debug.apk`.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent


def find_sdk_root(explicit: Path | None) -> Path:
    candidates = [
        explicit,
        Path(os.environ["ANDROID_HOME"]) if "ANDROID_HOME" in os.environ else None,
        Path(os.environ["ANDROID_SDK_ROOT"]) if "ANDROID_SDK_ROOT" in os.environ else None,
        Path.home() / "Android" / "Sdk",
    ]
    for cand in candidates:
        if cand is not None and cand.is_dir():
            return cand
    raise RuntimeError("Android SDK root not found; pass --sdk or set ANDROID_HOME")


def find_kotlin_stdlib() -> Path:
    kotlinc_bin = shutil.which("kotlinc")
    if not kotlinc_bin:
        raise RuntimeError("kotlinc not found on PATH")
    real_bin = Path(kotlinc_bin).resolve()
    for base in (real_bin.parent.parent, Path(kotlinc_bin).parent.parent):
        candidate = base / "lib" / "kotlin-stdlib.jar"
        if candidate.is_file():
            return candidate
    raise RuntimeError(f"kotlin-stdlib.jar not found relative to {kotlinc_bin}")


def run_step(cmd: list[str], cwd: Path | None = None) -> None:
    proc = subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)
    if proc.returncode != 0:
        raise RuntimeError(
            f"Command failed ({proc.returncode}): {' '.join(cmd)}\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )


def build_apk(
    root: Path,
    sdk_root: Path,
    api_level: int,
    build_tools_version: str,
    output_apk: Path,
    keystore_path: Path | None = None,
) -> Path:
    android_jar = sdk_root / "platforms" / f"android-{api_level}" / "android.jar"
    bt_dir = sdk_root / "build-tools" / build_tools_version
    aapt2 = bt_dir / "aapt2"
    d8_jar = bt_dir / "lib" / "d8.jar"
    zipalign = bt_dir / "zipalign"
    apksigner_jar = bt_dir / "lib" / "apksigner.jar"

    for required in (android_jar, aapt2, d8_jar, zipalign, apksigner_jar):
        if not required.is_file():
            raise RuntimeError(f"Missing Android SDK component: {required}")

    kotlinc = shutil.which("kotlinc")
    keytool = shutil.which("keytool")
    java_bin = shutil.which("java")
    if not kotlinc or not keytool or not java_bin:
        raise RuntimeError("kotlinc, java, and keytool (JDK) must be on PATH")
    kotlin_stdlib = find_kotlin_stdlib()

    android_dir = root / "platform" / "android"
    app_dir = android_dir / "android-app"
    manifest = app_dir / "AndroidManifest.xml"
    res_dir = app_dir / "res"

    kt_sources = sorted((android_dir / "src" / "main" / "kotlin").rglob("*.kt")) + sorted(
        (app_dir / "src" / "main" / "kotlin").rglob("*.kt")
    )
    if not kt_sources:
        raise RuntimeError("No Kotlin source files found under platform/android")

    output_apk.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="ef-android-apk-") as tmp:
        tmp_dir = Path(tmp)
        res_zip = tmp_dir / "compiled_res.zip"
        unaligned_apk = tmp_dir / "unaligned.apk"
        aligned_apk = tmp_dir / "aligned.apk"
        classes_jar = tmp_dir / "classes.jar"
        dex_dir = tmp_dir / "dex"
        dex_dir.mkdir()

        # 1. Compile resources + link manifest into base APK.
        run_step([str(aapt2), "compile", "--dir", str(res_dir), "-o", str(res_zip)])
        run_step(
            [
                str(aapt2),
                "link",
                "-I",
                str(android_jar),
                "--manifest",
                str(manifest),
                "-o",
                str(unaligned_apk),
                str(res_zip),
            ]
        )

        # 2. Compile pure-Kotlin shims + Android Activity host into JVM bytecode.
        run_step(
            [
                kotlinc,
                "-jvm-target",
                "17",
                "-classpath",
                str(android_jar),
                "-d",
                str(classes_jar),
                *[str(p) for p in kt_sources],
            ]
        )

        # 3. Dex app classes + kotlin-stdlib via d8.jar directly (portable across NixOS & Linux).
        run_step(
            [
                java_bin,
                "-cp",
                str(d8_jar),
                "com.android.tools.r8.D8",
                "--min-api",
                "28",
                "--lib",
                str(android_jar),
                "--output",
                str(dex_dir),
                str(classes_jar),
                str(kotlin_stdlib),
            ]
        )

        # 4. Inject classes*.dex into the unaligned APK zip.
        with zipfile.ZipFile(unaligned_apk, "a", compression=zipfile.ZIP_DEFLATED) as zf:
            for dex_file in sorted(dex_dir.glob("classes*.dex")):
                zf.write(dex_file, arcname=dex_file.name)

        # 5. Align on 4-byte boundary.
        run_step([str(zipalign), "-f", "4", str(unaligned_apk), str(aligned_apk)])

        # 6. Debug-sign with local keystore (generated ephemerally if omitted).
        ks = keystore_path if keystore_path is not None else (tmp_dir / "ef-debug.keystore")
        if not ks.is_file():
            ks.parent.mkdir(parents=True, exist_ok=True)
            run_step(
                [
                    keytool,
                    "-genkeypair",
                    "-v",
                    "-keystore",
                    str(ks),
                    "-storepass",
                    "elysian-debug",
                    "-alias",
                    "efdebug",
                    "-keypass",
                    "elysian-debug",
                    "-keyalg",
                    "RSA",
                    "-keysize",
                    "2048",
                    "-validity",
                    "365",
                    "-dname",
                    "CN=Elysian Fields Debug,O=Elysian Fields,C=US",
                ]
            )

        run_step(
            [
                java_bin,
                "-jar",
                str(apksigner_jar),
                "sign",
                "--ks",
                str(ks),
                "--ks-key-alias",
                "efdebug",
                "--ks-pass",
                "pass:elysian-debug",
                "--key-pass",
                "pass:elysian-debug",
                "--out",
                str(output_apk),
                str(aligned_apk),
            ]
        )
        run_step([java_bin, "-jar", str(apksigner_jar), "verify", str(output_apk)])

    return output_apk


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    root = repo_root()
    parser = argparse.ArgumentParser(description="Build & sign clean-room Curie Mobile Android APK.")
    parser.add_argument("--sdk", type=Path, default=None, help="Android SDK root path")
    parser.add_argument("--api-level", type=int, default=35)
    parser.add_argument("--build-tools", default="35.0.0")
    parser.add_argument(
        "--output",
        type=Path,
        default=root / "target" / "android" / "elysian-mobile-debug.apk",
    )
    parser.add_argument("--keystore", type=Path, default=None)
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    sdk_root = find_sdk_root(args.sdk)
    apk = build_apk(
        root=repo_root(),
        sdk_root=sdk_root,
        api_level=args.api_level,
        build_tools_version=args.build_tools,
        output_apk=args.output,
        keystore_path=args.keystore,
    )
    print(f"Built and verified clean-room Android APK: {apk} ({apk.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
