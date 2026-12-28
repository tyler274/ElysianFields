#!/usr/bin/env bash
set -euo pipefail

# Local smoke test for the rootless Cloud Run game-gateway container.
# Checks /healthz, /readyz, COOP/COEP headers, /api/downloads/manifest.json, and /downloads.

BASE_URL="${1:-http://127.0.0.1:${PORT:-8080}}"
CONTAINER_ENGINE="${CONTAINER_ENGINE:-docker}"
IMAGE_TAG="${IMAGE_TAG:-elysian-fields/game-gateway:smoke}"

if [[ "${BUILD_IMAGE:-0}" == "1" ]]; then
  "${CONTAINER_ENGINE}" build -f deploy/Containerfile.game-gateway -t "${IMAGE_TAG}" .
fi

echo "Checking /healthz at ${BASE_URL}/healthz"
curl -fsS "${BASE_URL}/healthz" | grep -q '"status":"ok"'

echo "Checking /readyz at ${BASE_URL}/readyz"
curl -fsS "${BASE_URL}/readyz" | grep -q '"ready":true'

echo "Checking COOP/COEP headers on /healthz"
HEADERS="$(curl -fsSI "${BASE_URL}/healthz")"
echo "${HEADERS}" | grep -iq '^cross-origin-opener-policy: same-origin'
echo "${HEADERS}" | grep -iq '^cross-origin-embedder-policy: require-corp'

echo "Checking /api/downloads/manifest.json"
MANIFEST="$(curl -fsS "${BASE_URL}/api/downloads/manifest.json")"
echo "${MANIFEST}" | grep -q '"windows-x86_64"'
echo "${MANIFEST}" | grep -q '"macos-arm64"'
echo "${MANIFEST}" | grep -q '"linux-x86_64"'
echo "${MANIFEST}" | grep -q '"android-apk"'

echo "Checking /downloads HTML catalog"
curl -fsS "${BASE_URL}/downloads" | grep -q 'Elysian Fields Multi-Platform Downloads'

echo "Cloud Run gateway smoke checks passed."
