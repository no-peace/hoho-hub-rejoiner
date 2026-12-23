#!/data/data/com.termux/files/usr/bin/bash
set -Eeuo pipefail

PREFIX="${PREFIX:-}"
if [[ -z "$PREFIX" || "$PREFIX" != *com.termux* ]]; then
    printf 'Run this uninstaller inside Termux.\n' >&2
    exit 1
fi
APP_BIN="$PREFIX/bin/rejoiner"
META_DIR="$PREFIX/share/hoho-rejoiner"
START_MARKER='# >>> hoho-rejoiner aliases >>>'
END_MARKER='# <<< hoho-rejoiner aliases <<<'
STAMP="$(date +%Y%m%d-%H%M%S)"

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

CONTROL_SOCKET="${XDG_RUNTIME_DIR:-$HOME/.cache}/hoho-rejoiner/control.sock"
if [[ -S "$CONTROL_SOCKET" ]]; then
    [[ -x "$APP_BIN" ]] || fail "A monitor control socket exists, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    for _ in {1..25}; do
        [[ ! -S "$CONTROL_SOCKET" ]] && break
        sleep 1
    done
    [[ ! -S "$CONTROL_SOCKET" ]] || fail "The monitor has not exited yet. Wait and retry."
fi
if command -v pgrep >/dev/null 2>&1 && pgrep -f '(^|/)rejoiner([[:space:]]+.*)?[[:space:]]+start([[:space:]]|$)' >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f '(^|/)rejoiner([[:space:]]+.*)?[[:space:]]+start([[:space:]]|$)' >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
fi

printf '\nHoho Rejoiner uninstaller\n'
printf 'This removes the installed command and optional shell shortcut. User data is preserved by default.\n\n'
confirm "Remove $APP_BIN?" || { info "Cancelled."; exit 0; }

if [[ -e "$APP_BIN" ]]; then
    rm -f "$APP_BIN"
    ok "Removed executable."
else
    info "Executable was not present."
fi
rm -rf "$META_DIR"

if confirm "Remove Rejoiner-managed shell aliases?"; then
    for rc_file in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.config/fish/config.fish"; do
        [[ -f "$rc_file" ]] || continue
        if grep -Fq "$START_MARKER" "$rc_file"; then
            check_managed_block "$rc_file"
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk -v start="$START_MARKER" -v end="$END_MARKER" '
                $0 == start {skip=1; next}
                $0 == end {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data?"; then
    printf 'Type DELETE to confirm: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf \
            "${XDG_CONFIG_HOME:-$HOME/.config}/hoho-rejoiner" \
            "${XDG_DATA_HOME:-$HOME/.local/share}/hoho-rejoiner" \
            "${XDG_STATE_HOME:-$HOME/.local/state}/hoho-rejoiner" \
            "${XDG_RUNTIME_DIR:-$HOME/.cache}/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
