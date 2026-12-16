#!/data/data/com.termux/files/usr/bin/bash
set -Eeuo pipefail

REPO="no-peace/hoho-hub-rejoiner"
RAW_BASE="https://raw.githubusercontent.com/${REPO}/main"
APP_BIN="${PREFIX:-}/bin/rejoiner"
CONFIG_FILE="${HOME:-}/.config/hoho-rejoiner/config.json"
META_DIR="${PREFIX:-}/share/hoho-rejoiner"

info() { printf '\033[36m›\033[0m %s\n' "$*"; }
ok() { printf '\033[32m✓\033[0m %s\n' "$*"; }
warn() { printf '\033[33m!\033[0m %s\n' "$*" >&2; }
fail() { printf '\033[31m✗\033[0m %s\n' "$*" >&2; exit 1; }

[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this installer inside Termux."
command -v curl >/dev/null 2>&1 || fail "curl is required. Install it with: pkg install curl"
command -v sha256sum >/dev/null 2>&1 || {
    command -v pkg >/dev/null 2>&1 || fail "Termux package manager is unavailable."
    pkg install -y coreutils || fail "Could not install coreutils (sha256sum)."
}
command -v sha256sum >/dev/null 2>&1 || fail "sha256sum is unavailable."

case "$(uname -m)" in
    aarch64|arm64) ABI="aarch64" ;;
    armv7l|armv7) ABI="armv7" ;;
    i686|i386) ABI="i686" ;;
    x86_64|amd64) ABI="x86_64" ;;
    *) fail "Unsupported Android CPU architecture: $(uname -m)" ;;
esac

STAGE="$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/hoho-rejoiner.XXXXXX")"
NEW_BIN="$PREFIX/bin/.rejoiner.new.$$"
BACKUP_BIN="$PREFIX/bin/.rejoiner.rollback.$$"
INSTALL_ATTEMPTED=0
INSTALL_COMMITTED=0
cleanup() {
    local status=$?
    trap - EXIT
    if [[ "$INSTALL_COMMITTED" != "1" && "$INSTALL_ATTEMPTED" == "1" ]]; then
        rm -f "$APP_BIN" || true
        if [[ -e "$BACKUP_BIN" ]]; then
            if mv "$BACKUP_BIN" "$APP_BIN"; then
                warn "The previous executable was restored after an incomplete installation."
            else
                warn "Could not restore the previous executable from $BACKUP_BIN."
                status=1
            fi
        fi
    fi
    rm -f "$NEW_BIN" || true
    rm -rf "$STAGE" || true
    if [[ "$INSTALL_COMMITTED" == "1" ]]; then
        rm -f "$BACKUP_BIN" || true
    fi
    exit "$status"
}
trap cleanup EXIT

info "Checking the stable release channel..."
curl --fail --silent --show-error --location "$RAW_BASE/updates/stable.env" -o "$STAGE/stable.env" ||
    fail "Could not read the stable update manifest."

SCHEMA_VERSION=""
ENABLED=""
CHANNEL=""
VERSION=""
TAG=""
SEEN_SCHEMA=0
SEEN_ENABLED=0
SEEN_CHANNEL=0
SEEN_VERSION=0
SEEN_TAG=0
while IFS='=' read -r key value extra || [[ -n "${key:-}" ]]; do
    key="${key%$'\r'}"
    value="${value%$'\r'}"
    extra="${extra%$'\r'}"
    [[ -z "$key" || "$key" == \#* ]] && continue
    [[ -z "$extra" ]] || fail "Stable manifest contains an invalid key/value line."
    case "$key" in
        schema_version)
            [[ "$SEEN_SCHEMA" == "0" ]] || fail "Stable manifest repeats schema_version."
            SCHEMA_VERSION="$value"
            SEEN_SCHEMA=1
            ;;
        enabled)
            [[ "$SEEN_ENABLED" == "0" ]] || fail "Stable manifest repeats enabled."
            ENABLED="$value"
            SEEN_ENABLED=1
            ;;
        channel)
            [[ "$SEEN_CHANNEL" == "0" ]] || fail "Stable manifest repeats channel."
            CHANNEL="$value"
            SEEN_CHANNEL=1
            ;;
        version)
            [[ "$SEEN_VERSION" == "0" ]] || fail "Stable manifest repeats version."
            VERSION="$value"
            SEEN_VERSION=1
            ;;
        tag)
            [[ "$SEEN_TAG" == "0" ]] || fail "Stable manifest repeats tag."
            TAG="$value"
            SEEN_TAG=1
            ;;
        *)
            fail "Stable manifest contains an unsupported field: $key."
            ;;
    esac
done < "$STAGE/stable.env"

[[ "$SEEN_SCHEMA$SEEN_ENABLED$SEEN_CHANNEL$SEEN_VERSION$SEEN_TAG" == "11111" ]] ||
    fail "Stable manifest is missing one or more required fields."
[[ "$SCHEMA_VERSION" == "1" ]] || fail "Stable manifest has an unsupported or invalid schema version."
[[ "$CHANNEL" == "stable" ]] || fail "Stable manifest has an invalid release channel."
[[ "$ENABLED" == "true" || "$ENABLED" == "false" ]] || fail "Stable manifest is malformed."
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?$ ]] || fail "Stable manifest contains an invalid version."
[[ "$TAG" == "v$VERSION" ]] || fail "Stable manifest tag must match its version (v$VERSION)."
[[ "$ENABLED" == "true" ]] || fail "The stable release channel is currently disabled. Installation is paused by the maintainer."

ASSET="rejoiner-android-$ABI"
RELEASE_URL="https://github.com/$REPO/releases/download/$TAG"
info "Device ABI: $ABI"
info "Stable release: $VERSION ($TAG)"
info "Downloading the prebuilt Android binary; no Rust toolchain is required..."
curl --fail --silent --show-error --location "$RELEASE_URL/$ASSET" -o "$STAGE/$ASSET" ||
    fail "The release does not contain $ASSET. Ask the maintainer to publish this architecture."
curl --fail --silent --show-error --location "$RELEASE_URL/SHA256SUMS.txt" -o "$STAGE/SHA256SUMS" ||
    fail "The release is missing SHA256SUMS."

EXPECTED_HASH="$(awk -v name="$ASSET" '$2 == name {print $1}' "$STAGE/SHA256SUMS")"
[[ "$EXPECTED_HASH" =~ ^[a-fA-F0-9]{64}$ ]] || fail "SHA256SUMS has no valid entry for $ASSET."
printf '%s  %s\n' "$EXPECTED_HASH" "$STAGE/$ASSET" | sha256sum -c - >/dev/null ||
    fail "The downloaded binary failed SHA-256 verification."

chmod 700 "$STAGE/$ASSET"
BUILT_VERSION="$("$STAGE/$ASSET" --version 2>/dev/null | awk '{print $NF}')"
[[ "$BUILT_VERSION" == "$VERSION" ]] || fail "Binary version mismatch: expected $VERSION, got $BUILT_VERSION."

mkdir -p "$PREFIX/bin" "$META_DIR"
install -m 755 "$STAGE/$ASSET" "$NEW_BIN"
if [[ -e "$APP_BIN" ]]; then
    mv "$APP_BIN" "$BACKUP_BIN"
fi
INSTALL_ATTEMPTED=1
mv "$NEW_BIN" "$APP_BIN" || fail "Could not install the new binary."
if ! "$APP_BIN" --version >/dev/null 2>&1; then
    fail "Installed binary failed its startup check; the previous version will be restored."
fi
INSTALL_COMMITTED=1
printf '%s\n' "$VERSION" > "$META_DIR/version"
printf '%s\n' "$TAG" > "$META_DIR/release-tag"
ok "Hoho Rejoiner $VERSION installed at $APP_BIN."
info "Your existing configuration and account data were left untouched."

if [[ ! -f "$CONFIG_FILE" ]]; then
    printf '\n'
    if [[ -t 0 ]]; then
        "$APP_BIN" setup || warn "Setup was not completed. Run: rejoiner setup"
    else
        info "First-time setup: rejoiner setup"
    fi
fi

printf '\nCommands:\n'
printf '  rejoiner             Open the main menu\n'
printf '  rejoiner start       Start monitoring\n'
printf '  rejoiner status      Show status\n'
printf '  rejoiner doctor      Check the installation\n'
\\r'}"
    value="${value%[[ "$SCHEMA_VERSION" == "1" ]] || fail "Stable manifest has an unsupported or invalid schema version."
[[ "$CHANNEL" == "stable" ]] || fail "Stable manifest has an invalid release channel."
[[ "$ENABLED" == "true" || "$ENABLED" == "false" ]] || fail "Stable manifest is malformed."
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?$ ]] || fail "Stable manifest contains an invalid version."
[[ "$TAG" == "v$VERSION" ]] || fail "Stable manifest tag must match its version (v$VERSION)."
[[ "$ENABLED" == "true" ]] || fail "The stable release channel is currently disabled. Installation is paused by the maintainer."

ASSET="rejoiner-android-$ABI"
RELEASE_URL="https://github.com/$REPO/releases/download/$TAG"
info "Device ABI: $ABI"
info "Stable release: $VERSION ($TAG)"
info "Downloading the prebuilt Android binary; no Rust toolchain is required..."
curl --fail --silent --show-error --location "$RELEASE_URL/$ASSET" -o "$STAGE/$ASSET" ||
    fail "The release does not contain $ASSET. Ask the maintainer to publish this architecture."
curl --fail --silent --show-error --location "$RELEASE_URL/SHA256SUMS.txt" -o "$STAGE/SHA256SUMS" ||
    fail "The release is missing SHA256SUMS."

EXPECTED_HASH="$(awk -v name="$ASSET" '$2 == name {print $1}' "$STAGE/SHA256SUMS")"
[[ "$EXPECTED_HASH" =~ ^[a-fA-F0-9]{64}$ ]] || fail "SHA256SUMS has no valid entry for $ASSET."
printf '%s  %s\n' "$EXPECTED_HASH" "$STAGE/$ASSET" | sha256sum -c - >/dev/null ||
    fail "The downloaded binary failed SHA-256 verification."

chmod 700 "$STAGE/$ASSET"
BUILT_VERSION="$("$STAGE/$ASSET" --version 2>/dev/null | awk '{print $NF}')"
[[ "$BUILT_VERSION" == "$VERSION" ]] || fail "Binary version mismatch: expected $VERSION, got $BUILT_VERSION."

mkdir -p "$PREFIX/bin" "$META_DIR"
install -m 755 "$STAGE/$ASSET" "$NEW_BIN"
if [[ -e "$APP_BIN" ]]; then
    mv "$APP_BIN" "$BACKUP_BIN"
fi
INSTALL_ATTEMPTED=1
mv "$NEW_BIN" "$APP_BIN" || fail "Could not install the new binary."
if ! "$APP_BIN" --version >/dev/null 2>&1; then
    fail "Installed binary failed its startup check; the previous version will be restored."
fi
INSTALL_COMMITTED=1
printf '%s\n' "$VERSION" > "$META_DIR/version"
printf '%s\n' "$TAG" > "$META_DIR/release-tag"
ok "Hoho Rejoiner $VERSION installed at $APP_BIN."
info "Your existing configuration and account data were left untouched."

if [[ ! -f "$CONFIG_FILE" ]]; then
    printf '\n'
    if [[ -t 0 ]]; then
        "$APP_BIN" setup || warn "Setup was not completed. Run: rejoiner setup"
    else
        info "First-time setup: rejoiner setup"
    fi
fi

printf '\nCommands:\n'
printf '  rejoiner             Open the main menu\n'
printf '  rejoiner start       Start monitoring\n'
printf '  rejoiner status      Show status\n'
printf '  rejoiner doctor      Check the installation\n'
\\r'}"
    extra="${extra%[[ "$SCHEMA_VERSION" == "1" ]] || fail "Stable manifest has an unsupported or invalid schema version."
[[ "$CHANNEL" == "stable" ]] || fail "Stable manifest has an invalid release channel."
[[ "$ENABLED" == "true" || "$ENABLED" == "false" ]] || fail "Stable manifest is malformed."
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?$ ]] || fail "Stable manifest contains an invalid version."
[[ "$TAG" == "v$VERSION" ]] || fail "Stable manifest tag must match its version (v$VERSION)."
[[ "$ENABLED" == "true" ]] || fail "The stable release channel is currently disabled. Installation is paused by the maintainer."

ASSET="rejoiner-android-$ABI"
RELEASE_URL="https://github.com/$REPO/releases/download/$TAG"
info "Device ABI: $ABI"
info "Stable release: $VERSION ($TAG)"
info "Downloading the prebuilt Android binary; no Rust toolchain is required..."
curl --fail --silent --show-error --location "$RELEASE_URL/$ASSET" -o "$STAGE/$ASSET" ||
    fail "The release does not contain $ASSET. Ask the maintainer to publish this architecture."
curl --fail --silent --show-error --location "$RELEASE_URL/SHA256SUMS.txt" -o "$STAGE/SHA256SUMS" ||
    fail "The release is missing SHA256SUMS."

EXPECTED_HASH="$(awk -v name="$ASSET" '$2 == name {print $1}' "$STAGE/SHA256SUMS")"
[[ "$EXPECTED_HASH" =~ ^[a-fA-F0-9]{64}$ ]] || fail "SHA256SUMS has no valid entry for $ASSET."
printf '%s  %s\n' "$EXPECTED_HASH" "$STAGE/$ASSET" | sha256sum -c - >/dev/null ||
    fail "The downloaded binary failed SHA-256 verification."

chmod 700 "$STAGE/$ASSET"
BUILT_VERSION="$("$STAGE/$ASSET" --version 2>/dev/null | awk '{print $NF}')"
[[ "$BUILT_VERSION" == "$VERSION" ]] || fail "Binary version mismatch: expected $VERSION, got $BUILT_VERSION."

mkdir -p "$PREFIX/bin" "$META_DIR"
install -m 755 "$STAGE/$ASSET" "$NEW_BIN"
if [[ -e "$APP_BIN" ]]; then
    mv "$APP_BIN" "$BACKUP_BIN"
fi
INSTALL_ATTEMPTED=1
mv "$NEW_BIN" "$APP_BIN" || fail "Could not install the new binary."
if ! "$APP_BIN" --version >/dev/null 2>&1; then
    fail "Installed binary failed its startup check; the previous version will be restored."
fi
INSTALL_COMMITTED=1
printf '%s\n' "$VERSION" > "$META_DIR/version"
printf '%s\n' "$TAG" > "$META_DIR/release-tag"
ok "Hoho Rejoiner $VERSION installed at $APP_BIN."
info "Your existing configuration and account data were left untouched."

if [[ ! -f "$CONFIG_FILE" ]]; then
    printf '\n'
    if [[ -t 0 ]]; then
        "$APP_BIN" setup || warn "Setup was not completed. Run: rejoiner setup"
    else
        info "First-time setup: rejoiner setup"
    fi
fi

printf '\nCommands:\n'
printf '  rejoiner             Open the main menu\n'
printf '  rejoiner start       Start monitoring\n'
printf '  rejoiner status      Show status\n'
printf '  rejoiner doctor      Check the installation\n'
\\r'}"
    [[ -z "$key" || "$key" == \\#* ]] && continue
    [[ -z "$extra" ]] || fail "Stable manifest contains an invalid key/value line."
    case "$key" in
        schema_version)
            [[ "$SEEN_SCHEMA" == "0" ]] || fail "Stable manifest repeats schema_version."
            SCHEMA_VERSION="$value"
            SEEN_SCHEMA=1
            ;;
        enabled)
            [[ "$SEEN_ENABLED" == "0" ]] || fail "Stable manifest repeats enabled."
            ENABLED="$value"
            SEEN_ENABLED=1
            ;;
        channel)
            [[ "$SEEN_CHANNEL" == "0" ]] || fail "Stable manifest repeats channel."
            CHANNEL="$value"
            SEEN_CHANNEL=1
            ;;
        version)
            [[ "$SEEN_VERSION" == "0" ]] || fail "Stable manifest repeats version."
            VERSION="$value"
            SEEN_VERSION=1
            ;;
        tag)
            [[ "$SEEN_TAG" == "0" ]] || fail "Stable manifest repeats tag."
            TAG="$value"
            SEEN_TAG=1
            ;;
        *)
            fail "Stable manifest contains an unsupported field: $key."
            ;;
    esac
done < "$STAGE/stable.env"

[[ "$SEEN_SCHEMA$SEEN_ENABLED$SEEN_CHANNEL$SEEN_VERSION$SEEN_TAG" == "11111" ]] ||
    fail "Stable manifest is missing one or more required fields."
[[ "$SCHEMA_VERSION" == "1" ]] || fail "Stable manifest has an unsupported or invalid schema version."
[[ "$CHANNEL" == "stable" ]] || fail "Stable manifest has an invalid release channel."
[[ "$ENABLED" == "true" || "$ENABLED" == "false" ]] || fail "Stable manifest is malformed."
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?$ ]] || fail "Stable manifest contains an invalid version."
[[ "$TAG" == "v$VERSION" ]] || fail "Stable manifest tag must match its version (v$VERSION)."
[[ "$ENABLED" == "true" ]] || fail "The stable release channel is currently disabled. Installation is paused by the maintainer."

ASSET="rejoiner-android-$ABI"
RELEASE_URL="https://github.com/$REPO/releases/download/$TAG"
info "Device ABI: $ABI"
info "Stable release: $VERSION ($TAG)"
info "Downloading the prebuilt Android binary; no Rust toolchain is required..."
curl --fail --silent --show-error --location "$RELEASE_URL/$ASSET" -o "$STAGE/$ASSET" ||
    fail "The release does not contain $ASSET. Ask the maintainer to publish this architecture."
curl --fail --silent --show-error --location "$RELEASE_URL/SHA256SUMS.txt" -o "$STAGE/SHA256SUMS" ||
    fail "The release is missing SHA256SUMS."

EXPECTED_HASH="$(awk -v name="$ASSET" '$2 == name {print $1}' "$STAGE/SHA256SUMS")"
[[ "$EXPECTED_HASH" =~ ^[a-fA-F0-9]{64}$ ]] || fail "SHA256SUMS has no valid entry for $ASSET."
printf '%s  %s\n' "$EXPECTED_HASH" "$STAGE/$ASSET" | sha256sum -c - >/dev/null ||
    fail "The downloaded binary failed SHA-256 verification."

chmod 700 "$STAGE/$ASSET"
BUILT_VERSION="$("$STAGE/$ASSET" --version 2>/dev/null | awk '{print $NF}')"
[[ "$BUILT_VERSION" == "$VERSION" ]] || fail "Binary version mismatch: expected $VERSION, got $BUILT_VERSION."

mkdir -p "$PREFIX/bin" "$META_DIR"
install -m 755 "$STAGE/$ASSET" "$NEW_BIN"
if [[ -e "$APP_BIN" ]]; then
    mv "$APP_BIN" "$BACKUP_BIN"
fi
INSTALL_ATTEMPTED=1
mv "$NEW_BIN" "$APP_BIN" || fail "Could not install the new binary."
if ! "$APP_BIN" --version >/dev/null 2>&1; then
    fail "Installed binary failed its startup check; the previous version will be restored."
fi
INSTALL_COMMITTED=1
printf '%s\n' "$VERSION" > "$META_DIR/version"
printf '%s\n' "$TAG" > "$META_DIR/release-tag"
ok "Hoho Rejoiner $VERSION installed at $APP_BIN."
info "Your existing configuration and account data were left untouched."

if [[ ! -f "$CONFIG_FILE" ]]; then
    printf '\n'
    if [[ -t 0 ]]; then
        "$APP_BIN" setup || warn "Setup was not completed. Run: rejoiner setup"
    else
        info "First-time setup: rejoiner setup"
    fi
fi

printf '\nCommands:\n'
printf '  rejoiner             Open the main menu\n'
printf '  rejoiner start       Start monitoring\n'
printf '  rejoiner status      Show status\n'
printf '  rejoiner doctor      Check the installation\n'
