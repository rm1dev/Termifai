#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="termifai-linux-builder"

SIGNING_ENV_ARGS=()
if [ "${TERMIFAI_UNSIGNED:-0}" != "1" ]; then
    HOST_KEY=""
    if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
        if [ -f "$TAURI_SIGNING_PRIVATE_KEY" ]; then
            HOST_KEY="$(cat "$TAURI_SIGNING_PRIVATE_KEY")"
        else
            HOST_KEY="$TAURI_SIGNING_PRIVATE_KEY"
        fi
    elif [ -n "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ] && [ -f "$TAURI_SIGNING_PRIVATE_KEY_PATH" ]; then
        HOST_KEY="$(cat "$TAURI_SIGNING_PRIVATE_KEY_PATH")"
    elif [ -f "$HOME/.tauri/termifai.key" ]; then
        HOST_KEY="$(cat "$HOME/.tauri/termifai.key")"
    fi

    if [ -n "$HOST_KEY" ]; then
        echo "Signing Linux updater artifacts with configured Tauri signing key..."
        export TAURI_SIGNING_PRIVATE_KEY="$HOST_KEY"
        export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
        SIGNING_ENV_ARGS+=(-e TAURI_SIGNING_PRIVATE_KEY -e TAURI_SIGNING_PRIVATE_KEY_PASSWORD)
    else
        echo "No Tauri signing key found; building Linux packages without updater artifacts."
    fi
fi

build_for_arch() {
    local platform="$1"   # linux/amd64 or linux/arm64
    local arch="$2"        # x64 or arm64
    local img_tag="${IMAGE}:${arch}"
    local target_dir="${ROOT}/src-tauri/target-linux-${arch}"
    local out="${ROOT}/releases/linux/${arch}"

    echo ""
    if [ "${TERMIFAI_REBUILD_DOCKER:-0}" = "1" ] || ! docker image inspect "$img_tag" >/dev/null 2>&1; then
        echo "==> Building builder image (${arch})..."
        docker build \
            --platform "$platform" \
            -f "${ROOT}/Dockerfile.linux" \
            -t "$img_tag" \
            "$ROOT"
    else
        echo "==> Reusing existing builder image (${img_tag}); set TERMIFAI_REBUILD_DOCKER=1 to rebuild."
    fi

    mkdir -p "$target_dir"

    echo "==> Building for ${platform} (${arch})..."
    docker run --rm \
        --platform "$platform" \
        "${SIGNING_ENV_ARGS[@]}" \
        -v "${ROOT}:/app" \
        -v "termifai-linux-${arch}-nm:/app/node_modules" \
        -v "${target_dir}:/build-target" \
        -v "termifai-cargo-registry:/root/.cargo/registry" \
        -v "termifai-cargo-git:/root/.cargo/git" \
        -e CARGO_TARGET_DIR=/build-target \
        -w /app \
        "$img_tag" \
        sh -c '
            set -e
            npm install
            bash scripts/build-termifaid.sh
            # deb for Debian/Ubuntu; rpm for Fedora/RHEL and derivatives
            if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
                npx tauri build --bundles deb,rpm --config src-tauri/tauri.release.conf.json
            else
                npx tauri build --bundles deb,rpm
            fi
        '

    echo "==> Artifacts ready at releases/linux/${arch}/"
    mkdir -p "$out"
    if [ -d "${target_dir}/release/bundle" ]; then
        cp -r "${target_dir}/release/bundle/." "$out/"
    fi
}

build_for_arch "linux/amd64" "x64"
build_for_arch "linux/arm64" "arm64"

echo ""
echo "Done! Artifacts:"
ls -lhR "${ROOT}/releases/linux/" 2>/dev/null || true
