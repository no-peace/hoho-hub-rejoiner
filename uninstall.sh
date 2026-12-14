#!/data/data/com.termux/files/usr/bin/bash
set -Eeuo pipefail

PREFIX="${PREFIX:-}"
[[ -n "$PREFIX" && "$PREFIX" == *com.termux* ]] || { printf 'Run this uninstaller inside Termux.\n' >&2; exit 1; }
APP_BIN="$PREFIX/bin/rejoiner"
META_DIR="$PREFIX/share/hoho-rejoiner"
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
    local file="$1" start=0 end=0
    grep -q '^# >>> hoho-rejoiner aliases >>>
[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this uninstaller inside Termux."
if command -v pgrep >/dev/null 2>&1 && pgrep -f "$APP_BIN start" >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f "$APP_BIN start" >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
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
        if grep -q '^# >>> hoho-rejoiner aliases >>> "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
 "$file" && start=1 || true
    grep -q '^# <<< hoho-rejoiner aliases <<<
[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this uninstaller inside Termux."
if command -v pgrep >/dev/null 2>&1 && pgrep -f "$APP_BIN start" >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f "$APP_BIN start" >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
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
        if grep -q '^# >>> hoho-rejoiner aliases >>>$' "$rc_file"; then
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
 "$file" && end=1 || true
    [[ "$start" -eq "$end" ]] || fail "Unbalanced Rejoiner alias markers in $file; refusing to modify it."
}

[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this uninstaller inside Termux."
if command -v pgrep >/dev/null 2>&1 && pgrep -f "$APP_BIN start" >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f "$APP_BIN start" >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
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
        if grep -q '^# >>> hoho-rejoiner aliases >>>$' "$rc_file"; then
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
 "$rc_file"; then
            check_managed_block "$rc_file"
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
 "$file" && start=1 || true
    grep -q '^# <<< hoho-rejoiner aliases <<<
[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this uninstaller inside Termux."
if command -v pgrep >/dev/null 2>&1 && pgrep -f "$APP_BIN start" >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f "$APP_BIN start" >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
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
        if grep -q '^# >>> hoho-rejoiner aliases >>>$' "$rc_file"; then
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
 "$file" && end=1 || true
    [[ "$start" -eq "$end" ]] || fail "Unbalanced Rejoiner alias markers in $file; refusing to modify it."
}

[[ -n "${PREFIX:-}" && "$PREFIX" == *com.termux* ]] || fail "Run this uninstaller inside Termux."
if command -v pgrep >/dev/null 2>&1 && pgrep -f "$APP_BIN start" >/dev/null 2>&1; then
    [[ -x "$APP_BIN" ]] || fail "A monitor may still be active, but the installed command is missing; stop it with Ctrl+C first."
    info "Requesting a graceful stop from the active monitor..."
    "$APP_BIN" stop || fail "Could not verify a graceful stop. Stop the monitor with Ctrl+C and retry."
    sleep 1
    pgrep -f "$APP_BIN start" >/dev/null 2>&1 && fail "The monitor has not exited yet. Wait and retry."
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
        if grep -q '^# >>> hoho-rejoiner aliases >>>$' "$rc_file"; then
            cp -p "$rc_file" "$rc_file.backup.$STAMP"
            tmp="$(mktemp "${rc_file}.XXXXXX")"
            awk '
                /^# >>> hoho-rejoiner aliases >>>$/ {skip=1; next}
                /^# <<< hoho-rejoiner aliases <<<$/ {skip=0; next}
                !skip {print}
            ' "$rc_file" > "$tmp"
            chmod --reference="$rc_file" "$tmp" 2>/dev/null || chmod 600 "$tmp"
            mv "$tmp" "$rc_file"
            ok "Removed Rejoiner alias block from $rc_file"
        fi
    done
fi

printf '\nConfiguration, logs, reports, and runtime data are preserved.\n'
if confirm "Permanently delete all Rejoiner user data? Type DELETE at the next prompt to confirm."; then
    printf 'Type DELETE: '
    IFS= read -r final_answer
    if [[ "$final_answer" == "DELETE" ]]; then
        rm -rf "$HOME/.config/hoho-rejoiner" "$HOME/.local/share/hoho-rejoiner" \
            "$HOME/.local/state/hoho-rejoiner" "$HOME/.cache/hoho-rejoiner"
        ok "Removed Rejoiner user data."
    else
        info "User data preserved."
    fi
else
    info "User data preserved."
fi

ok "Uninstallation complete."
