#!/usr/bin/env bash
set -euo pipefail
case ${1:-all} in arch|appimage|all) ;; *) echo "Usage: $0 [arch|appimage|all]" >&2; exit 2 ;; esac
cd "$(dirname "$(realpath "$0")")"
for tool in cargo node conan cmake python3 pkg-config; do
    command -v "$tool" >/dev/null || { echo "Missing dependency: $tool" >&2; exit 1; }
done
pkg-config --exists --print-errors webkit2gtk-4.1 gtk+-3.0
python3 -m unittest discover -s ports/linux -p test_helper.py
ports/linux/build-pusyavpn-core.sh
target=${1:-all}
if [[ ${PUSYAVPN_OFFLINE:-0} == 1 ]]; then
    export CARGO_NET_OFFLINE=true npm_config_offline=true
fi
cargo build --manifest-path app/src-tauri/Cargo.toml --release --locked --features tauri/custom-protocol
mkdir -p dist
if [[ $target == arch || $target == all ]]; then
    packaging/arch/build.sh
fi
if [[ $target == appimage || $target == all ]]; then
    (cd app && npm ci && npm run tauri -- bundle --bundles appimage)
    install -m755 app/src-tauri/target/release/bundle/appimage/*.AppImage dist/
    install -m755 packaging/install-backend.sh dist/
fi
