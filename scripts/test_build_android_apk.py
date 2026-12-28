#!/usr/bin/env python3
"""Structural and security contract tests for the clean-room Android APK wrapper."""

from __future__ import annotations

import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import build_android_apk as apk_builder  # noqa: E402

ANDROID_NS = "{http://schemas.android.com/apk/res/android}"


class AndroidApkStructureTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = apk_builder.repo_root()
        self.android_dir = self.root / "platform" / "android"
        self.app_dir = self.android_dir / "android-app"

    def test_pure_kotlin_shims_have_zero_android_sdk_imports(self) -> None:
        shim_files = sorted((self.android_dir / "src" / "main" / "kotlin").rglob("*.kt"))
        self.assertGreaterEqual(len(shim_files), 5)
        for path in shim_files:
            text = path.read_text(encoding="utf-8")
            self.assertNotIn(
                "import android.",
                text,
                f"pure Kotlin shim {path} must not import android.* SDK packages",
            )

    def test_android_app_manifest_enforces_security_and_rtl_invariants(self) -> None:
        manifest_path = self.app_dir / "AndroidManifest.xml"
        self.assertTrue(manifest_path.is_file(), "AndroidManifest.xml missing")
        tree = ET.parse(manifest_path)
        manifest = tree.getroot()
        self.assertEqual(manifest.attrib.get("package"), "fields.elysian.mobile")

        app = manifest.find("application")
        self.assertIsNotNone(app)
        assert app is not None
        self.assertEqual(app.attrib.get(f"{ANDROID_NS}allowBackup"), "false")
        self.assertEqual(app.attrib.get(f"{ANDROID_NS}usesCleartextTraffic"), "false")
        self.assertEqual(app.attrib.get(f"{ANDROID_NS}supportsRtl"), "true")
        self.assertEqual(
            app.attrib.get(f"{ANDROID_NS}networkSecurityConfig"),
            "@xml/network_security_config",
        )

        activities = app.findall("activity")
        self.assertEqual(len(activities), 1)
        self.assertEqual(
            activities[0].attrib.get(f"{ANDROID_NS}name"),
            ".ElysianAndroidActivity",
        )

    def test_network_security_config_allows_cleartext_only_for_loopback(self) -> None:
        cfg_path = self.app_dir / "res" / "xml" / "network_security_config.xml"
        self.assertTrue(cfg_path.is_file(), "network_security_config.xml missing")
        root = ET.parse(cfg_path).getroot()
        base = root.find("base-config")
        self.assertIsNotNone(base)
        assert base is not None
        self.assertEqual(base.attrib.get("cleartextTrafficPermitted"), "false")

        domains = [d.text.strip() for d in root.findall(".//domain-config/domain") if d.text]
        self.assertEqual(sorted(domains), ["127.0.0.1", "localhost"])

    def test_android_activity_reuses_all_clean_room_shims_and_seven_scripts(self) -> None:
        activity_path = (
            self.app_dir
            / "src"
            / "main"
            / "kotlin"
            / "fields"
            / "elysian"
            / "mobile"
            / "ElysianAndroidActivity.kt"
        )
        text = activity_path.read_text(encoding="utf-8")
        for required_symbol in (
            "MobileAppConfig.productionDefaults()",
            "KeystoreVault(",
            "HealthConnectBridge(",
            "ElysianMobileActivity(",
            "EfssEnvelopeValidator.isValidV1Frame",
            "ElysianFcmService(",
            "AndroidKeyStore",
            "LAYOUT_DIRECTION_RTL",
            "tel:988",
            "tel:911",
            "tel:18006624357",
            "SignInHoldsNothing",
            'code = "en"',
            'code = "he"',
            'code = "ar"',
            'code = "hi"',
            'code = "zh-Hans"',
            'code = "ja"',
            'code = "vi"',
        ):
            self.assertIn(required_symbol, text, f"missing {required_symbol} in ElysianAndroidActivity.kt")


if __name__ == "__main__":
    unittest.main()
