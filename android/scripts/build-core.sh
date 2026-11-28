#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUTPUT_DIR="${ROOT_DIR}/android/runtime/src/main/jniLibs"
PROFILE="release"
ABIS=("armeabi-v7a" "arm64-v8a")
API_LEVEL="24"

usage() {
  echo "usage: $0 [--debug] [--abi <armeabi-v7a|arm64-v8a>]... [--api <level>] [--output <dir>]" >&2
}

CUSTOM_ABIS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --debug)
      PROFILE="debug"
      shift
      ;;
    --abi)
      CUSTOM_ABIS+=("$2")
      shift 2
      ;;
    --api)
      API_LEVEL="$2"
      shift 2
      ;;
    --output)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      usage
      exit 1
      ;;
  esac
done

if [[ ${#CUSTOM_ABIS[@]} -gt 0 ]]; then
  ABIS=("${CUSTOM_ABIS[@]}")
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo is required. Install Rust from https://rustup.rs/." >&2
  exit 1
fi

if ! cargo ndk --version >/dev/null 2>&1; then
  echo "cargo-ndk is required: cargo install cargo-ndk" >&2
  exit 1
fi

if [[ -z "${ANDROID_NDK_HOME:-}" && -z "${ANDROID_NDK_ROOT:-}" ]]; then
  echo "set ANDROID_NDK_HOME to an installed NDK (r26 or newer)" >&2
  exit 1
fi

TARGET_ARGS=()

for abi in "${ABIS[@]}"; do
  case "$abi" in
    armeabi-v7a) rustup target add armv7-linux-androideabi >/dev/null ;;
    arm64-v8a) rustup target add aarch64-linux-android >/dev/null ;;
    *)
      echo "unsupported ABI: $abi" >&2
      exit 1
      ;;
  esac

  TARGET_ARGS+=("-t" "$abi")
done

BUILD_ARGS=("build" "-p" "cef-android")

if [[ "$PROFILE" == "release" ]]; then
  BUILD_ARGS+=("--release")
fi

cd "$ROOT_DIR"
cargo ndk "${TARGET_ARGS[@]}" -P "$API_LEVEL" -o "$OUTPUT_DIR" "${BUILD_ARGS[@]}"

NDK_DIR="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT}}"
STRIP="$(find "$NDK_DIR/toolchains/llvm/prebuilt" -name 'llvm-strip*' -type f 2>/dev/null | head -n 1 || true)"

if [[ "$PROFILE" == "release" && -n "$STRIP" ]]; then
  for abi in "${ABIS[@]}"; do
    "$STRIP" --strip-unneeded "$OUTPUT_DIR/$abi/libsampcef.so"
  done
fi

for abi in "${ABIS[@]}"; do
  ls -l "$OUTPUT_DIR/$abi/libsampcef.so"
done
