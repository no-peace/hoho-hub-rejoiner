#!/data/data/com.termux/files/usr/bin/bash
set -Eeuo pipefail

PREFIX="${PREFIX:-}"
if [[ -z "$PREFIX" || "$PREFIX" != *com.termux* ]]; then
    printf 'Run this installer inside the official Termux app.\n' >&2
    exit 1
fi

REPO_URL="https://github.com/no-peace/hoho-hub-rejoiner.git"
REF="${HOHO_REJOINER_REF:-main}"
APP_BIN="$PREFIX/bin/rejoiner"
META_DIR="$PREFIX/share/hoho-rejoiner"
START_MARKER='# >>> hoho-rejoiner aliases >>>'
END_MARKER='# <<< hoho-rejoiner aliases <<<'
STAMP="$(date +%Y%m%d-%H%M%S)"
STAGE="$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/hoho-rejoiner-install.XXXXXX")"
NEW_BIN=""

cleanup() {
    [[ -z "$NEW_BIN" ]] || rm -f "$NEW_BIN"
    rm -rf "$STAGE"
}
trap cleanup EXIT

info() { printf '\033[36m›\033[0m %s\n' "$*"; }
ok() { printf '\033[32m✓\033[0m %s\n' "$*"; }
warn() { printf '\033[33m!\033[0m %s\n' "$*"; }
fail() { printf '\033[31m✗\033[0m %s\n' "$*" >&2; exit 1; }
confirm() {
    local answer
    printf '%s [y/N]: ' "$1"
    IFS= read -r answer
    [[ "$answer" == "y" || "$answer" == "Y" || "$answer" == "yes" || "$answer" == "YES" ]]
}
check_managed_block() {
    local file="$1" starts ends
    starts="$(grep -Fxc "$START_MARKER" "$file" || true)"
    ends="$(grep -Fxc "$END_MARKER" "$file" || true)"
    starts="${starts:-0}"
    ends="${ends:-0}"
    [[ "$starts" == "$ends" && "$starts" -le 1 ]] || fail "Malformed Rejoiner alias block in $file; refusing to edit it."
}

command -v pkg >/dev/null 2>&1 || fail "Termux package manager 'pkg' is unavailable."
case "$(uname -m)" in
    aarch64|armv7l|i686|x86_64) ;;
    *) fail "Unsupported device architecture: $(uname -m)" ;;
esac

FREE_KB="$(df -Pk "$HOME" | awk 'END {print $(NF-2)}')"
[[ "$FREE_KB" =~ ^[0-9]+$ ]] || fail "Could not determine available storage."
(( FREE_KB >= 700 * 1024 )) || fail "At least 700 MB of free storage is recommended; found $((FREE_KB / 1024)) MB."

printf '\nHoho Rejoiner installer\n'
printf 'Source: %s (ref: %s)\n' "$REPO_URL" "$REF"
printf 'Install: %s\n' "$APP_BIN"
printf 'Build requirements: curl, rust, git, clang, make\n\n'
confirm "Install or upgrade Hoho Rejoiner?" || { info "Cancelled; no changes made."; exit 0; }

# Termux's pkg wrapper checks curl before performing mirror operations. If curl
# is absent, install it through apt first; if it exists but cannot start, stop
# with repair instructions instead of letting pkg fail with a confusing error.
if ! command -v curl >/dev/null 2>&1; then
    info "curl is missing; installing it before using the Termux pkg wrapper..."
    command -v apt >/dev/null 2>&1 || fail "Neither curl nor apt is available. Repair the Termux package manager manually."
    apt update || fail "Could not update package indexes. Check your Termux repository/mirror, then run: apt update"
    apt install -y curl || fail "Could not install curl. Repair Termux packages, then rerun this installer."
fi
if ! curl --version >/dev/null 2>&1; then
    fail "curl is installed but cannot run. Repair Termux's package versions first with: termux-change-repo, then apt update && apt full-upgrade -y. Verify with 'curl --version' before rerunning this installer."
fi

if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1 || ! command -v git >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1 || ! command -v make >/dev/null 2>&1; then
    info "Installing required Termux packages..."
    pkg update
    pkg install -y curl rust git clang make
fi
command -v curl >/dev/null 2>&1 || fail "curl is still unavailable after package installation."
curl --version >/dev/null 2>&1 || fail "curl is installed but cannot run; repair Termux packages before continuing."
command -v cargo >/dev/null 2>&1 || fail "Cargo is still unavailable after package installation."
command -v rustc >/dev/null 2>&1 || fail "The Rust compiler is still unavailable after package installation."
command -v git >/dev/null 2>&1 || fail "Git is still unavailable after package installation."
command -v clang >/dev/null 2>&1 || fail "Clang is still unavailable after package installation."
command -v make >/dev/null 2>&1 || fail "Make is still unavailable after package installation."

info "Fetching a clean source snapshot..."
git clone --depth 1 --branch "$REF" "$REPO_URL" "$STAGE/source" >/dev/null
info "Building the release binary..."
if [[ -f "$STAGE/source/Cargo.lock" ]]; then
    (cd "$STAGE/source" && cargo build --release --locked)
else
    (cd "$STAGE/source" && cargo build --release)
fi
BUILT="$STAGE/source/target/release/rejoiner"
[[ -x "$BUILT" ]] || fail "Build finished without producing the rejoiner executable."
"$BUILT" --version >/dev/null || fail "The built executable failed its version check."

mkdir -p "$PREFIX/bin" "$META_DIR"
NEW_BIN="$PREFIX/bin/.rejoiner.new.$$"
install -m 755 "$BUILT" "$NEW_BIN"
if [[ -e "$APP_BIN" ]]; then
    cp -p "$APP_BIN" "$STAGE/rejoiner.previous"
    cp -p "$STAGE/rejoiner.previous" "$META_DIR/rejoiner.previous.$STAMP"
fi
mv -f "$NEW_BIN" "$APP_BIN"
NEW_BIN=""
printf '%s\n' "$REF" > "$META_DIR/source-ref"
APP_VERSION="$("$APP_BIN" --version | awk '{print $NF}')"
printf '%s\n' "$APP_VERSION" > "$META_DIR/version"
ok "Installed Hoho Rejoiner v$APP_VERSION at $APP_BIN"

info "Preparing application directories and running initial diagnostics..."
if "$APP_BIN" doctor; then
    ok "Initial diagnostics completed."
else
    warn "Initial diagnostics could not complete. Run 'rejoiner doctor' after installation."
fi

alias_setup() {
    local shell_name rc_file alias_name candidate tmp check_file conflict type_result candidate_file
    shell_name="$(basename "${SHELL:-bash}")"
    case "$shell_name" in
        bash) rc_file="$HOME/.bashrc" ;;
        zsh) rc_file="$HOME/.zshrc" ;;
        fish) rc_file="$HOME/.config/fish/config.fish" ;;
        *) warn "Alias setup is unavailable for shell '$shell_name'; rejoiner is already available through PATH."; return 0 ;;
    esac
    confirm "Would you like to configure an optional shell shortcut?" || return 0

    while true; do
        printf 'Alias name (letters, digits, _ or -; first character must be a letter or _): '
        IFS= read -r candidate
        [[ "$candidate" =~ ^[A-Za-z_][A-Za-z0-9_-]*$ ]] || { warn "That is not a valid alias name."; continue; }
        alias_name="$candidate"
        conflict=""

        case " if then else elif fi for while until do done case esac select function time coproc in and begin break builtin command continue end exec exit not or read return set source status switch test " in
            *" $alias_name "*) conflict="reserved shell keyword" ;;
        esac
        if [[ -z "$conflict" ]]; then
            type_result="$(type -t "$alias_name" 2>/dev/null || true)"
            case "$type_result" in
                builtin|keyword|function) conflict="existing shell $type_result" ;;
            esac
        fi
        if [[ -z "$conflict" ]] && command -v "$alias_name" >/dev/null 2>&1; then
            conflict="existing command on PATH"
        fi

        for candidate_file in "$HOME/.bashrc" "$HOME/.bash_aliases" "$HOME/.bash_profile" "$HOME/.profile" "$HOME/.zshrc" "$HOME/.zprofile" "$HOME/.zshenv" "$HOME/.config/fish/config.fish" "$HOME/.config/fish/conf.d/"*.fish; do
            [[ -f "$candidate_file" ]] || continue
            check_managed_block "$candidate_file"
            check_file="$STAGE/rc-check"
            awk -v start="$START_MARKER" -v end="$END_MARKER" '
                $0 == start {skip=1; next}
                $0 == end {skip=0; next}
                !skip {print}
            ' "$candidate_file" > "$check_file"
            if grep -Eq "^[[:space:]]*alias([[:space:]]+-[[:alnum:]]+)*[[:space:]]+$alias_name([=[:space:]]|$)|^[[:space:]]*(function[[:space:]]+)?$alias_name([[:space:]]*\([^)]*\))?([[:space:]]*\{|[[:space:]]*$)" "$check_file"; then
                conflict="an existing alias or function in $candidate_file"
                break
            fi
        done

        if [[ -n "$conflict" ]]; then
            warn "Alias '$alias_name' conflicts with $conflict. Choose a different name."
            continue
        fi
        break
    done

    mkdir -p "$(dirname "$rc_file")"
    [[ -e "$rc_file" ]] || : > "$rc_file"
    check_managed_block "$rc_file"
    cp -p "$rc_file" "$rc_file.backup.$STAMP"
    tmp="$(mktemp "${rc_file}.XXXXXX")"
    awk -v start="$START_MARKER" -v end="$END_MARKER" '
        $0 == start {skip=1; next}
        $0 == end {skip=0; next}
        !skip {print}
    ' "$rc_file" > "$tmp"
    {
        printf '\n%s\n' "$START_MARKER"
        if [[ "$shell_name" == "fish" ]]; then
            printf "alias %s 'rejoiner'\n" "$alias_name"
        else
            printf "alias %s='rejoiner'\n" "$alias_name"
        fi
        printf '%s\n' "$END_MARKER"
    } >> "$tmp"
    chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
    mv "$tmp" "$rc_file"
    ok "Alias '$alias_name' added to $rc_file"
    info "Reload your shell configuration, then verify with: type -a $alias_name"
    warn "Dynamically-created aliases in an already-open shell cannot be inspected by the installer; verify the name after reloading."
}

alias_setup
printf '\n'
CONFIG_FILE="$HOME/.config/hoho-rejoiner/config.json"
if [[ ! -f "$CONFIG_FILE" ]]; then
    if confirm "Run the first-time configuration wizard now?"; then
        if "$APP_BIN" setup; then
            ok "Initial configuration is ready."
        else
            warn "Setup was not completed. Run 'rejoiner setup' when you are ready."
        fi
    else
        info "Run 'rejoiner setup' when you are ready to configure targets."
    fi
fi
ok "Installation complete."
printf 'Next: rejoiner doctor\n'
printf 'Then: rejoiner setup\n'
printf 'Start: rejoiner start (press Ctrl+C to stop)\n'
printf 'Status: rejoiner status\n'
