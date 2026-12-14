#!/data/data/com.termux/files/usr/bin/bash
set -Eeuo pipefail

PREFIX="${PREFIX:-}"
[[ -n "$PREFIX" && "$PREFIX" == *com.termux* ]] || { printf 'Run this installer inside the official Termux app.\n' >&2; exit 1; }
REPO_URL="https://github.com/no-peace/hoho-hub-rejoiner.git"
REF="${HOHO_REJOINER_REF:-rust-termux-rewrite}"
APP_BIN="$PREFIX/bin/rejoiner"
META_DIR="$PREFIX/share/hoho-rejoiner"
STAMP="$(date +%Y%m%d-%H%M%S)"
STAGE="$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/hoho-rejoiner-install.XXXXXX")"

cleanup() { rm -rf "$STAGE"; }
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
    local file="$1" start=0 end=0
    grep -q '^# >>> hoho-rejoiner aliases >>>
[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this installer inside the official Termux app."
command -v pkg >/dev/null 2>&1 || fail "Termux package manager 'pkg' is unavailable."
command -v git >/dev/null 2>&1 || warn "Git is missing and will be installed."
case "$(uname -m)" in
    aarch64|armv7l|i686|x86_64) ;;
    *) fail "Unsupported device architecture: $(uname -m)" ;;
esac

FREE_KB="$(df -Pk "$HOME" | awk 'END {print $(NF-2)}')"
[[ "$FREE_KB" =~ ^[0-9]+$ ]] || fail "Could not determine available storage."
(( FREE_KB >= 700 * 1024 )) || fail "At least 700 MB of free storage is recommended; found $((FREE_KB / 1024)) MB."

printf '\nHoho Rejoiner installer · v0.1.0\n'
printf 'Source: %s (ref: %s)\n' "$REPO_URL" "$REF"
printf 'Install: %s\n' "$APP_BIN"
printf 'Build requirements: rust, git, clang, make\n\n'
confirm "Install or upgrade Hoho Rejoiner?" || { info "Cancelled; no changes made."; exit 0; }

if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1 || ! command -v git >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1; then
    info "Installing required Termux packages..."
    pkg update
    pkg install -y rust git clang make
fi
command -v cargo >/dev/null 2>&1 || fail "Cargo is still unavailable after package installation."
command -v git >/dev/null 2>&1 || fail "Git is still unavailable after package installation."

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
printf '%s\n' "$REF" > "$META_DIR/source-ref"
printf '%s\n' "0.1.0" > "$META_DIR/version"
ok "Installed Hoho Rejoiner v0.1.0 at $APP_BIN"

alias_setup() {
    local shell_name rc_file alias_name candidate tmp check_file conflict
    shell_name="$(basename "${SHELL:-bash}")"
    case "$shell_name" in
        bash) rc_file="$HOME/.bashrc" ;;
        zsh) rc_file="$HOME/.zshrc" ;;
        fish) rc_file="$HOME/.config/fish/config.fish" ;;
        *) warn "Alias setup is unavailable for shell '$shell_name'; the rejoiner command already works through PATH."; return 0 ;;
    esac
    confirm "Would you like to configure an optional shell shortcut?" || return 0

    while true; do
        printf 'Alias name (letters, digits, _ or -; first character must be a letter or _): '
        IFS= read -r candidate
        [[ "$candidate" =~ ^[A-Za-z_][A-Za-z0-9_-]*$ ]] || { warn "That is not a valid alias name."; continue; }
        alias_name="$candidate"

        case " if then else elif fi for while until do done case esac select function time coproc in " in
            *" $alias_name "*) conflict="reserved shell keyword" ;;
            *) conflict="" ;;
        esac
        if [[ -z "$conflict" ]]; then
            local type_result
            type_result="$(type -t "$alias_name" 2>/dev/null || true)"
            case "$type_result" in
                builtin|keyword|function) conflict="existing shell $type_result" ;;
            esac
        fi
        if [[ -z "$conflict" ]] && command -v "$alias_name" >/dev/null 2>&1; then
            conflict="existing command on PATH"
        fi

        for candidate_file in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.config/fish/config.fish"; do
            [[ -f "$candidate_file" ]] || continue
            check_managed_block "$candidate_file"
            check_file="$STAGE/rc-check"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$candidate_file" > "$check_file"
            if grep -Eq "^[[:space:]]*alias[[:space:]]+$alias_name([=[:space:]]|$)|^[[:space:]]*(function[[:space:]]+)?$alias_name[[:space:]]*(\(.*\))?[[:space:]]*\{" "$check_file"; then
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
    awk '
        /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
        /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
        !skip {print}
    ' "$rc_file" > "$tmp"
    {
        printf '\n# >>> hoho-rejoiner aliases >>>\n'
        if [[ "$shell_name" == "fish" ]]; then
            printf "alias %s 'rejoiner'\n" "$alias_name"
        else
            printf "alias %s='rejoiner'\n" "$alias_name"
        fi
        printf '# <<< hoho-rejoiner aliases <<<\n'
    } >> "$tmp"
    chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
    mv "$tmp" "$rc_file"
    ok "Alias '$alias_name' added to $rc_file"
    info "Reload your shell configuration, then verify with: type -a $alias_name"
    warn "Aliases created dynamically in an already-open shell cannot be inspected by this installer; verify the name after reloading."
}

alias_setup
printf '\n'
ok "Installation complete."
printf 'Next: rejoiner doctor\n'
printf 'Then: rejoiner setup\n'
printf 'Start: rejoiner start (press Ctrl+C to stop)\n'
printf 'Status: rejoiner status\n'
 "$file" && start=1 || true
    grep -q '^# <<< hoho-rejoiner aliases <<<
[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this installer inside the official Termux app."
command -v pkg >/dev/null 2>&1 || fail "Termux package manager 'pkg' is unavailable."
command -v git >/dev/null 2>&1 || warn "Git is missing and will be installed."
case "$(uname -m)" in
    aarch64|armv7l|i686|x86_64) ;;
    *) fail "Unsupported device architecture: $(uname -m)" ;;
esac

FREE_KB="$(df -Pk "$HOME" | awk 'END {print $(NF-2)}')"
[[ "$FREE_KB" =~ ^[0-9]+$ ]] || fail "Could not determine available storage."
(( FREE_KB >= 700 * 1024 )) || fail "At least 700 MB of free storage is recommended; found $((FREE_KB / 1024)) MB."

printf '\nHoho Rejoiner installer · v0.1.0\n'
printf 'Source: %s (ref: %s)\n' "$REPO_URL" "$REF"
printf 'Install: %s\n' "$APP_BIN"
printf 'Build requirements: rust, git, clang, make\n\n'
confirm "Install or upgrade Hoho Rejoiner?" || { info "Cancelled; no changes made."; exit 0; }

if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1 || ! command -v git >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1; then
    info "Installing required Termux packages..."
    pkg update
    pkg install -y rust git clang make
fi
command -v cargo >/dev/null 2>&1 || fail "Cargo is still unavailable after package installation."
command -v git >/dev/null 2>&1 || fail "Git is still unavailable after package installation."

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
printf '%s\n' "$REF" > "$META_DIR/source-ref"
printf '%s\n' "0.1.0" > "$META_DIR/version"
ok "Installed Hoho Rejoiner v0.1.0 at $APP_BIN"

alias_setup() {
    local shell_name rc_file alias_name candidate tmp check_file conflict
    shell_name="$(basename "${SHELL:-bash}")"
    case "$shell_name" in
        bash) rc_file="$HOME/.bashrc" ;;
        zsh) rc_file="$HOME/.zshrc" ;;
        fish) rc_file="$HOME/.config/fish/config.fish" ;;
        *) warn "Alias setup is unavailable for shell '$shell_name'; the rejoiner command already works through PATH."; return 0 ;;
    esac
    confirm "Would you like to configure an optional shell shortcut?" || return 0

    while true; do
        printf 'Alias name (letters, digits, _ or -; first character must be a letter or _): '
        IFS= read -r candidate
        [[ "$candidate" =~ ^[A-Za-z_][A-Za-z0-9_-]*$ ]] || { warn "That is not a valid alias name."; continue; }
        alias_name="$candidate"

        case " if then else elif fi for while until do done case esac select function time coproc in " in
            *" $alias_name "*) conflict="reserved shell keyword" ;;
            *) conflict="" ;;
        esac
        if [[ -z "$conflict" ]]; then
            local type_result
            type_result="$(type -t "$alias_name" 2>/dev/null || true)"
            case "$type_result" in
                builtin|keyword|function) conflict="existing shell $type_result" ;;
            esac
        fi
        if [[ -z "$conflict" ]] && command -v "$alias_name" >/dev/null 2>&1; then
            conflict="existing command on PATH"
        fi

        for candidate_file in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.config/fish/config.fish"; do
            [[ -f "$candidate_file" ]] || continue
            check_file="$STAGE/rc-check"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$candidate_file" > "$check_file"
            if grep -Eq "^[[:space:]]*alias[[:space:]]+$alias_name([=[:space:]]|$)|^[[:space:]]*(function[[:space:]]+)?$alias_name[[:space:]]*(\(.*\))?[[:space:]]*\{" "$check_file"; then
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
    cp -p "$rc_file" "$rc_file.backup.$STAMP"
    tmp="$(mktemp "${rc_file}.XXXXXX")"
    awk '
        /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
        /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
        !skip {print}
    ' "$rc_file" > "$tmp"
    {
        printf '\n# >>> hoho-rejoiner aliases >>>\n'
        if [[ "$shell_name" == "fish" ]]; then
            printf "alias %s 'rejoiner'\n" "$alias_name"
        else
            printf "alias %s='rejoiner'\n" "$alias_name"
        fi
        printf '# <<< hoho-rejoiner aliases <<<\n'
    } >> "$tmp"
    chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
    mv "$tmp" "$rc_file"
    ok "Alias '$alias_name' added to $rc_file"
    info "Reload your shell configuration, then verify with: type -a $alias_name"
    warn "Aliases created dynamically in an already-open shell cannot be inspected by this installer; verify the name after reloading."
}

alias_setup
printf '\n'
ok "Installation complete."
printf 'Next: rejoiner doctor\n'
printf 'Then: rejoiner setup\n'
printf 'Start: rejoiner start (press Ctrl+C to stop)\n'
printf 'Status: rejoiner status\n'
 "$file" && end=1 || true
    [[ "$start" -eq "$end" ]] || fail "Unbalanced Rejoiner alias markers in $file; refusing to modify it."
}

[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this installer inside the official Termux app."
command -v pkg >/dev/null 2>&1 || fail "Termux package manager 'pkg' is unavailable."
command -v git >/dev/null 2>&1 || warn "Git is missing and will be installed."
case "$(uname -m)" in
    aarch64|armv7l|i686|x86_64) ;;
    *) fail "Unsupported device architecture: $(uname -m)" ;;
esac

FREE_KB="$(df -Pk "$HOME" | awk 'END {print $(NF-2)}')"
[[ "$FREE_KB" =~ ^[0-9]+$ ]] || fail "Could not determine available storage."
(( FREE_KB >= 700 * 1024 )) || fail "At least 700 MB of free storage is recommended; found $((FREE_KB / 1024)) MB."

printf '\nHoho Rejoiner installer · v0.1.0\n'
printf 'Source: %s (ref: %s)\n' "$REPO_URL" "$REF"
printf 'Install: %s\n' "$APP_BIN"
printf 'Build requirements: rust, git, clang, make\n\n'
confirm "Install or upgrade Hoho Rejoiner?" || { info "Cancelled; no changes made."; exit 0; }

if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1 || ! command -v git >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1; then
    info "Installing required Termux packages..."
    pkg update
    pkg install -y rust git clang make
fi
command -v cargo >/dev/null 2>&1 || fail "Cargo is still unavailable after package installation."
command -v git >/dev/null 2>&1 || fail "Git is still unavailable after package installation."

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
printf '%s\n' "$REF" > "$META_DIR/source-ref"
printf '%s\n' "0.1.0" > "$META_DIR/version"
ok "Installed Hoho Rejoiner v0.1.0 at $APP_BIN"

alias_setup() {
    local shell_name rc_file alias_name candidate tmp check_file conflict
    shell_name="$(basename "${SHELL:-bash}")"
    case "$shell_name" in
        bash) rc_file="$HOME/.bashrc" ;;
        zsh) rc_file="$HOME/.zshrc" ;;
        fish) rc_file="$HOME/.config/fish/config.fish" ;;
        *) warn "Alias setup is unavailable for shell '$shell_name'; the rejoiner command already works through PATH."; return 0 ;;
    esac
    confirm "Would you like to configure an optional shell shortcut?" || return 0

    while true; do
        printf 'Alias name (letters, digits, _ or -; first character must be a letter or _): '
        IFS= read -r candidate
        [[ "$candidate" =~ ^[A-Za-z_][A-Za-z0-9_-]*$ ]] || { warn "That is not a valid alias name."; continue; }
        alias_name="$candidate"

        case " if then else elif fi for while until do done case esac select function time coproc in " in
            *" $alias_name "*) conflict="reserved shell keyword" ;;
            *) conflict="" ;;
        esac
        if [[ -z "$conflict" ]]; then
            local type_result
            type_result="$(type -t "$alias_name" 2>/dev/null || true)"
            case "$type_result" in
                builtin|keyword|function) conflict="existing shell $type_result" ;;
            esac
        fi
        if [[ -z "$conflict" ]] && command -v "$alias_name" >/dev/null 2>&1; then
            conflict="existing command on PATH"
        fi

        for candidate_file in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.config/fish/config.fish"; do
            [[ -f "$candidate_file" ]] || continue
            check_file="$STAGE/rc-check"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$candidate_file" > "$check_file"
            if grep -Eq "^[[:space:]]*alias[[:space:]]+$alias_name([=[:space:]]|$)|^[[:space:]]*(function[[:space:]]+)?$alias_name[[:space:]]*(\(.*\))?[[:space:]]*\{" "$check_file"; then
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
    cp -p "$rc_file" "$rc_file.backup.$STAMP"
    tmp="$(mktemp "${rc_file}.XXXXXX")"
    awk '
        /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
        /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
        !skip {print}
    ' "$rc_file" > "$tmp"
    {
        printf '\n# >>> hoho-rejoiner aliases >>>\n'
        if [[ "$shell_name" == "fish" ]]; then
            printf "alias %s 'rejoiner'\n" "$alias_name"
        else
            printf "alias %s='rejoiner'\n" "$alias_name"
        fi
        printf '# <<< hoho-rejoiner aliases <<<\n'
    } >> "$tmp"
    chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
    mv "$tmp" "$rc_file"
    ok "Alias '$alias_name' added to $rc_file"
    info "Reload your shell configuration, then verify with: type -a $alias_name"
    warn "Aliases created dynamically in an already-open shell cannot be inspected by this installer; verify the name after reloading."
}

alias_setup
printf '\n'
ok "Installation complete."
printf 'Next: rejoiner doctor\n'
printf 'Then: rejoiner setup\n'
printf 'Start: rejoiner start (press Ctrl+C to stop)\n'
printf 'Status: rejoiner status\n'
