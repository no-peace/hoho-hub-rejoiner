#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
OUTPUT_REL="${1:-dist/apk}"
OUTPUT_REL="${OUTPUT_REL%$'\r'}"
TOOLS="${ANDROID_APK_TOOLS:-$HOME/Android/apk-tools}"

if [[ "$OUTPUT_REL" = /* ]]; then
    echo "Output directory must be relative to the repository." >&2
    exit 1
fi

OUTPUT="$REPO_ROOT"
IFS='/' read -r -a OUTPUT_PARTS <<< "$OUTPUT_REL"
for part in "${OUTPUT_PARTS[@]}"; do
    case "$part" in
        ""|".") continue ;;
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
APK_VERSION="$(tr -d '\r' < "$REPO_ROOT/android/app/build.gradle.kts" | sed -nE 's/^[[:space:]]*versionName[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' | head -n 1)"
if [[ -z "$APK_VERSION" ]]; then
    echo "Could not read Android APK versionName from android/app/build.gradle.kts." >&2
    exit 1
fi

# Auto-load local release signing config if not already exported.
if [[ -z "${HOHO_KEYSTORE_PATH:-}" ]]; then
    SIGNING_CANDIDATES=()
    if [[ -n "${HOHO_SIGNING_ENV:-}" ]]; then
        SIGNING_CANDIDATES+=("$HOHO_SIGNING_ENV")
    fi
    SIGNING_CANDIDATES+=("$REPO_ROOT/.hoho-rejoiner-signing/signing.env")
    SIGNING_CANDIDATES+=("$HOME/.hoho-rejoiner-signing/signing.env")
    if command -v cmd.exe >/dev/null 2>&1 && command -v wslpath >/dev/null 2>&1; then
        WIN_PROFILE="$(cmd.exe /C 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r' || true)"
        if [[ -n "$WIN_PROFILE" && "$WIN_PROFILE" != "%USERPROFILE%" ]]; then
            SIGNING_CANDIDATES+=("$(wslpath -u "$WIN_PROFILE")/.hoho-rejoiner-signing/signing.env")
        fi
    fi
    for candidate in "${SIGNING_CANDIDATES[@]}"; do
        if [[ -f "$candidate" ]]; then
            while IFS='=' read -r key val; do
                key="${key%$'\r'}"
                val="${val%$'\r'}"
                [[ -z "$key" || "$key" == \#* ]] && continue
                # Strip matching single or double quotes if present
                if [[ "$val" =~ ^\".*\"$ || "$val" =~ ^\'.*\'$ ]]; then
                    val="${val:1:${#val}-2}"
                fi
                case "$key" in
                    HOHO_KEYSTORE_PATH|HOHO_KEYSTORE_PASSWORD|HOHO_KEY_ALIAS|HOHO_KEY_PASSWORD)
                        export "$key=$val"
                        ;;
                esac
            done < "$candidate"
            break
        fi
    done
fi

if [[ -n "${HOHO_KEYSTORE_PATH:-}" && "$HOHO_KEYSTORE_PATH" =~ ^[A-Za-z]:[\\/] ]] && command -v wslpath >/dev/null 2>&1; then
    export HOHO_KEYSTORE_PATH="$(wslpath -u "$HOHO_KEYSTORE_PATH")"
fi

export JAVA_HOME="${JAVA_HOME:-$TOOLS/jdk17}"
export ANDROID_HOME="${ANDROID_HOME:-$TOOLS/sdk}"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export PATH="$JAVA_HOME/bin:$TOOLS/gradle-8.5/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/build-tools/34.0.0:$PATH"

command -v gradle >/dev/null 2>&1 || { echo "gradle not found on PATH (check $TOOLS/gradle-8.5/bin)." >&2; exit 1; }

BUILD_MODE="debug"
if [[ -n "${HOHO_KEYSTORE_PATH:-}" && -f "${HOHO_KEYSTORE_PATH:-}" && -n "${HOHO_KEYSTORE_PASSWORD:-}" && -n "${HOHO_KEY_ALIAS:-}" && -n "${HOHO_KEY_PASSWORD:-}" ]]; then
    BUILD_MODE="release"
else
    echo "Warning: No release signing keystore configured; building debug-signed APK." >&2
fi

BUILD_DIR="/tmp/hoho-rejoiner-apk-build"
trap 'rm -rf "$BUILD_DIR"' EXIT
rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR"
tar -C "$REPO_ROOT/android" --exclude='.gradle' --exclude='build' --exclude='app/build' -cf - . | tar -C "$BUILD_DIR" -xf -
(
    cd "$BUILD_DIR"
    if [[ "$BUILD_MODE" == "release" ]]; then
        gradle assembleRelease --no-daemon
    else
        gradle assembleDebug --no-daemon
    fi
)

mkdir -p "$OUTPUT"
ASSET="rejoiner-android-apk-v${APK_VERSION}.apk"
if [[ "$BUILD_MODE" == "release" ]]; then
    cp "$BUILD_DIR/app/build/outputs/apk/release/app-release.apk" "$OUTPUT/$ASSET"
else
    cp "$BUILD_DIR/app/build/outputs/apk/debug/app-debug.apk" "$OUTPUT/$ASSET"
fi

if command -v apksigner >/dev/null 2>&1; then
    apksigner verify --print-certs "$OUTPUT/$ASSET"
fi

(
    cd "$OUTPUT"
    find . -maxdepth 1 -type f ! -name "SHA256SUMS.txt" ! -name "SHA256SUMS.txt.tmp" -printf '%P\n' |
        LC_ALL=C sort |
        while IFS= read -r file; do
            sha256sum "$file"
        done
) > "$OUTPUT/SHA256SUMS.txt.tmp"
mv -f "$OUTPUT/SHA256SUMS.txt.tmp" "$OUTPUT/SHA256SUMS.txt"

echo "Android APK created ($BUILD_MODE): $OUTPUT/$ASSET"
ls -lh "$OUTPUT/$ASSET"
