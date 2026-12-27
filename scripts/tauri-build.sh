#!/usr/bin/env bash
# Wrapper around `tauri build` that enables signed updater artifacts whenever
# a Tauri signing key is available (unless TERMIFAI_UNSIGNED=1).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

EXTRA_ARGS=()

if [ "${TERMIFAI_UNSIGNED:-0}" != "1" ]; then
  if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]; then
    DEFAULT_KEY="$HOME/.tauri/termifai.key"
    if [ -f "$DEFAULT_KEY" ]; then
      TAURI_SIGNING_PRIVATE_KEY="$(cat "$DEFAULT_KEY")"
      export TAURI_SIGNING_PRIVATE_KEY
    fi
  fi

  if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ] || [ -n "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]; then
    echo "Signing updater artifacts with configured Tauri signing key..."
    # Ensure Tauri does not block on an interactive Password prompt when key has no password.
    export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
    EXTRA_ARGS+=(--config "$ROOT/src-tauri/tauri.release.conf.json")
  else
    echo "No Tauri signing key found; building without updater artifacts."
  fi
else
  echo "TERMIFAI_UNSIGNED=1 set; building without updater artifacts."
fi

if command -v tauri >/dev/null 2>&1; then
  exec tauri build "$@" "${EXTRA_ARGS[@]}"
else
  exec bunx tauri build "$@" "${EXTRA_ARGS[@]}"
fi
