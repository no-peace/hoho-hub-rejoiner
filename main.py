#!/usr/bin/env python3
"""
Hoho Hub Rejoiner - Entry point
Lightweight dual-mode Roblox auto-rejoiner
"""

from __future__ import annotations

import sys
import signal
import os
from pathlib import Path

ROOT = Path(__file__).parent.resolve()
sys.path.insert(0, str(ROOT))

from core.config import load_config, CONFIG_PATH, EXAMPLE_PATH
from core.capability import detect_capabilities
from core.monitor import Monitor
from core.updater import prompt_and_update, get_local_version
from core.scanner import find_roblox_packages

PID_FILE = Path.home() / ".hoho-rejoiner.pid"


def write_pid():
    PID_FILE.write_text(str(os.getpid()), encoding="utf-8")


def remove_pid():
    try:
        if PID_FILE.exists():
            PID_FILE.unlink()
    except Exception:
        pass


def signal_handler(signum, frame):
    print("\n[Hoho Rejoiner] Received stop signal. Shutting down cleanly...")
    remove_pid()
    sys.exit(0)


def cmd_start():
    write_pid()
    print(f"Hoho Hub Rejoiner v{get_local_version(ROOT)}")
    print("-" * 40)

    # Capability detection
    caps = detect_capabilities()
    print(caps.summary())
    print("-" * 40)

    # Optional update check
    try:
        cfg = load_config()
        if cfg["global"].get("check_update_on_start", True):
            from core.updater import check_for_update
            info = check_for_update(ROOT, cfg["global"].get("github_repo", "no-peace/hoho-hub-rejoiner"))
            if info:
                print(f"[!] Update available: {info['remote']} (you have {info['local']})")
                print("    Run: python main.py update")
                print()
    except FileNotFoundError:
        print("[!] No config.json found.")
        print(f"    Copy {EXAMPLE_PATH.name} → config.json and edit it, or run: python main.py setup")
        remove_pid()
        return

    try:
        cfg = load_config()
    except Exception as e:
        print(f"[!] Config error: {e}")
        remove_pid()
        return

    mon = Monitor(cfg, has_root=caps.has_root)

    def _stop(signum, frame):
        print("\n[*] Stopping monitor...")
        mon.request_stop()

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)

    try:
        mon.run()
    finally:
        remove_pid()
        print("[*] Stopped.")


def cmd_stop():
    if PID_FILE.exists():
        pid = PID_FILE.read_text(encoding="utf-8").strip()
        print(f"[*] Stopping process {pid}...")
        try:
            os.kill(int(pid), signal.SIGTERM)
            remove_pid()
            print("[*] Stop signal sent.")
        except ProcessLookupError:
            print("[!] Process not found. Cleaning PID file.")
            remove_pid()
        except Exception as e:
            print(f"[!] Failed to stop: {e}")
    else:
        print("[!] No running instance found (no PID file).")


def cmd_status():
    if PID_FILE.exists():
        pid = PID_FILE.read_text(encoding="utf-8").strip()
        print(f"Running (PID {pid})")
    else:
        print("Not running")


def cmd_update():
    prompt_and_update(ROOT)


def cmd_setup():
    print("=" * 50)
    print("  Hoho Hub Rejoiner – First-run Setup")
    print("=" * 50)
    caps = detect_capabilities()
    print()
    print(caps.summary())
    print()

    print("Detected Roblox-related packages:")
    found = find_roblox_packages()
    if found:
        for p in found:
            print(f"  - {p}")
    else:
        print("  (none found – you can still add packages manually)")
    print()

    if not CONFIG_PATH.exists():
        print(f"Creating config.json from {EXAMPLE_PATH.name} ...")
        if EXAMPLE_PATH.exists():
            CONFIG_PATH.write_text(EXAMPLE_PATH.read_text(encoding="utf-8"), encoding="utf-8")
            print("Done. Please edit config.json with your Place ID / private server links.")
        else:
            print("Example config missing. Please create config.json manually.")
    else:
        print("config.json already exists. Edit it to change settings.")

    print()
    print("Important Termux tips:")
    print("  1. Settings → Apps → Termux → Battery → Unrestricted")
    print("  2. Developer options → Disable child process restrictions (Android 14+)")
    print("  3. Run: termux-wake-lock")
    print()
    print("When ready:  python main.py start")


def main():
    signal.signal(signal.SIGINT, signal_handler)
    signal.signal(signal.SIGTERM, signal_handler)

    if len(sys.argv) < 2:
        print(f"Hoho Hub Rejoiner v{get_local_version(ROOT)}")
        print()
        print("Usage:")
        print("  python main.py setup     First-run wizard + capability check")
        print("  python main.py start     Start the monitor")
        print("  python main.py stop      Stop a running instance")
        print("  python main.py status    Check if running")
        print("  python main.py update    Check GitHub for updates")
        return

    cmd = sys.argv[1].lower()
    if cmd == "start":
        cmd_start()
    elif cmd == "stop":
        cmd_stop()
    elif cmd == "status":
        cmd_status()
    elif cmd == "update":
        cmd_update()
    elif cmd == "setup":
        cmd_setup()
    else:
        print(f"Unknown command: {cmd}")


if __name__ == "__main__":
    main()
