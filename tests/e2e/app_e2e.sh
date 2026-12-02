#!/usr/bin/env bash

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
FIXTURE="${SAYTYPE_E2E_AUDIO:-$REPO_ROOT/tests/fixtures/hello.wav}"
EXPECT="${SAYTYPE_E2E_EXPECT:-The quick brown fox jumps over the lazy dog.}"
DEFAULT_BIN="$REPO_ROOT/src-tauri/target/release/bundle/macos/Saytype.app/Contents/MacOS/Saytype"
APP_BIN="${1:-$DEFAULT_BIN}"

if [ ! -x "$APP_BIN" ]; then
    echo "App binary not found or not executable: $APP_BIN" >&2
    echo "Build it first with: pnpm tauri build" >&2
    exit 1
fi

case "$(printf '%s' "${SAYTYPE_E2E_MODE:-local}" | tr '[:upper:]' '[:lower:]')" in
    server*)
        echo "Server mode is tested by tests/e2e/wyoming_e2e.py" >&2
        exit 1
        ;;
esac

if [ ! -f "$FIXTURE" ]; then
    echo "Fixture not found: $FIXTURE" >&2
    exit 1
fi

echo "App:     $APP_BIN"
echo "Fixture: $FIXTURE"
echo "Expect:  $EXPECT"

set +e
SAYTYPE_E2E_AUDIO="$FIXTURE" \
SAYTYPE_E2E_EXPECT="$EXPECT" \
SAYTYPE_E2E_MODE="${SAYTYPE_E2E_MODE:-local}" \
SAYTYPE_E2E_TIMEOUT_SECS="${SAYTYPE_E2E_TIMEOUT_SECS:-900}" \
    "$APP_BIN"
STATUS=$?
set -e

pkill -f "$(dirname "$APP_BIN")/transcribe-server" >/dev/null 2>&1 || true

if [ $STATUS -ne 0 ]; then
    echo "App E2E FAILED (exit $STATUS)" >&2
    exit $STATUS
fi

echo "App E2E passed."
