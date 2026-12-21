#!/usr/bin/env bash
set -euo pipefail

source_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
build_dir="${1:-"$source_dir/build-pusyavpn"}"
jobs="${PUSYAVPN_BUILD_JOBS:-2}"

mkdir -p -- "$build_dir"
build_dir="$(cd -- "$build_dir" && pwd)"

cd "$source_dir"
conan profile path default >/dev/null 2>&1 || conan profile detect
conan_args=()
if [[ ${PUSYAVPN_OFFLINE:-0} == 1 ]]; then
  conan_args+=(--no-remote)
fi
FPTN_VERSION=0.4.6 conan install "$source_dir" "${conan_args[@]}" --output-folder="$build_dir" --build=missing \
  -s build_type=Release -s compiler.cppstd=17

cmake -S "$source_dir" -B "$build_dir" \
  -DCMAKE_TOOLCHAIN_FILE="$build_dir/conan_toolchain.cmake" \
  -DCMAKE_BUILD_TYPE=Release -DFPTN_VERSION=0.4.6

cmake --build "$build_dir" --target fptn-client-cli --parallel "$jobs"
printf '%s\n' "$build_dir/src/fptn-client/fptn-client-cli"
