#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
OUTPUT_REL="${1:-dist/release}"
OUTPUT_REL="${OUTPUT_REL%$'\r'}"
API_LEVEL="${ANDROID_API_LEVEL:-23}"

if [[ "$OUTPUT_REL" = /* ]]; then
    echo "Output directory must be relative to the repository." >&2
    exit 1
fi
if [[ ! "$API_LEVEL" =~ ^[0-9]+$ ]] || (( API_LEVEL < 21 || API_LEVEL > 35 )); then
    echo "ANDROID_API_LEVEL must be an integer from 21 through 35." >&2
    exit 1
fi

OUTPUT="$REPO_ROOT"
IFS='/' read -r -a OUTPUT_PARTS <<< "$OUTPUT_REL"
for part in "${OUTPUT_PARTS[@]}"; do
    case "$part" in
        ""|".")
            continue
            ;;
        "..")
            echo "Output directory cannot contain '..'." >&2
            exit 1
            ;;
        *)
            OUTPUT="$OUTPUT/$part"
            if [[ -L "$OUTPUT" ]]; then
                echo "Output directory contains a symbolic link; refusing to write through it." >&2
                exit 1
            fi
            ;;
    esac
done
if [[ "$OUTPUT" == "$REPO_ROOT" ]]; then
    echo "Output directory must be a child of the repository." >&2
    exit 1
fi
if [[ -e "$OUTPUT" && ! -d "$OUTPUT" ]]; then
    echo "Output path exists and is not a directory." >&2
    exit 1
fi

NDK_ROOT="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-$HOME/Android/android-ndk-r29}}"
TOOLCHAIN="$NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin"
if [[ ! -x "$TOOLCHAIN/llvm-ar" ]]; then
    echo "Android NDK not found at '$NDK_ROOT' (expected Linux x86_64 LLVM toolchain)." >&2
    echo "Set ANDROID_NDK_HOME to the NDK root." >&2
    exit 1
fi

export ANDROID_NDK_HOME="$NDK_ROOT"
export PATH="$TOOLCHAIN:$PATH"
export AR="$TOOLCHAIN/llvm-ar"

build_android_target() {
    local target="$1"
    local asset="$2"
    local linker="$3"
    local cc_var="$4"
    local compiler="$TOOLCHAIN/$linker"

    if [[ ! -x "$compiler" ]]; then
        echo "Missing Android NDK compiler: $compiler" >&2
        exit 1
    fi
    if ! rustup target list --installed | grep -Fxq "$target"; then
        rustup target add "$target"
    fi

    echo "Building $target (Android API $API_LEVEL)..."
    local target_env="${target^^}"
    target_env="${target_env//-/_}"
    export "CARGO_TARGET_${target_env}_LINKER=$compiler"
    export "$cc_var=$compiler"
    cargo build --release --locked --target "$target"

    local binary="$REPO_ROOT/target/$target/release/rejoiner"
    if [[ ! -s "$binary" ]]; then
        echo "Expected release binary missing or empty: $binary" >&2
        exit 1
    fi
    install -m 0755 "$binary" "$OUTPUT/$asset"
}

# Strip CR so Windows-checked-out Cargo.toml cannot embed \r into asset filenames.
VERSION="$(tr -d '\r' < "$REPO_ROOT/Cargo.toml" | sed -nE 's/^version[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' | head -n 1)"
if [[ -z "$VERSION" ]]; then
    echo "Could not read package version from Cargo.toml." >&2
    exit 1
fi

mkdir -p "$OUTPUT"
build_android_target "aarch64-linux-android" "rejoiner-android-aarch64-v${VERSION}" "aarch64-linux-android${API_LEVEL}-clang" "CC_aarch64_linux_android"
build_android_target "armv7-linux-androideabi" "rejoiner-android-armv7-v${VERSION}" "armv7a-linux-androideabi${API_LEVEL}-clang" "CC_armv7_linux_androideabi"
build_android_target "i686-linux-android" "rejoiner-android-i686-v${VERSION}" "i686-linux-android${API_LEVEL}-clang" "CC_i686_linux_android"
build_android_target "x86_64-linux-android" "rejoiner-android-x86_64-v${VERSION}" "x86_64-linux-android${API_LEVEL}-clang" "CC_x86_64_linux_android"

(
    cd "$OUTPUT"
    find . -maxdepth 1 -type f ! -name "SHA256SUMS.txt" ! -name "SHA256SUMS.txt.tmp" -printf '%P\n' |
        LC_ALL=C sort |
        while IFS= read -r file; do
            sha256sum "$file"
        done
) > "$OUTPUT/SHA256SUMS.txt.tmp"
mv -f "$OUTPUT/SHA256SUMS.txt.tmp" "$OUTPUT/SHA256SUMS.txt"

echo "Android release assets created in $OUTPUT"
ls -lh "$OUTPUT"/rejoiner-android-*
