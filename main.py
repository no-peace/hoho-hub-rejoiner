#!/usr/bin/env python3
"""
Hoho Hub Rejoiner – Entry point
"""

from __future__ import annotations

import os
import signal
import sys
from pathlib import Path

ROOT = Path(__file__).parent.resolve()
sys.path.insert(0, str(ROOT))

from core.capability import detect_capabilities
from core.config import CONFIG_PATH, EXAMPLE_PATH, load_config, save_config
from core.monitor import Monitor
from core.scanner import find_roblox_packages
from core.updater import get_local_version, prompt_and_update, check_for_update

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
    print("\n[Hoho Rejoiner] Stop signal received. Exiting cleanly...")
    remove_pid()
    sys.exit(0)


def cmd_start():
    write_pid()
    print(f"Hoho Hub Rejoiner v{get_local_version(ROOT)}")
    print("-" * 42)

    caps = detect_capabilities()
    print(caps.summary())
    print("-" * 42)

    try:
        cfg = load_config()
    except FileNotFoundError as e:
        print(f"[!] {e}")
        remove_pid()
        return
    except Exception as e:
        print(f"[!] Config error: {e}")
        remove_pid()
        return

    if cfg["global"].get("check_update_on_start", True):
        info = check_for_update(ROOT, cfg["global"].get("github_repo", "no-peace/hoho-hub-rejoiner"))
        if info:
            print(f"[!] Update available: {info['remote']} (you have {info['local']})")
            print("    Run: python main.py update\n")

    mon = Monitor(cfg, has_root=caps.has_root)

    def _stop(signum, frame):
        print("\n[*] Stopping...")
        mon.request_stop()

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)

    try:
        mon.run()
    finally:
        remove_pid()
        print("[*] Fully stopped.")


def cmd_stop():
    if not PID_FILE.exists():
        print("[!] No running instance (no PID file).")
        return
    pid = PID_FILE.read_text(encoding="utf-8").strip()
    print(f"[*] Sending stop to PID {pid}...")
    try:
        os.kill(int(pid), signal.SIGTERM)
        remove_pid()
        print("[*] Stop signal sent.")
    except ProcessLookupError:
        print("[!] Process already gone. Cleaned PID file.")
        remove_pid()
    except Exception as e:
        print(f"[!] {e}")


def cmd_status():
    if PID_FILE.exists():
        print(f"Running (PID {PID_FILE.read_text(encoding='utf-8').strip()})")
    else:
        print("Not running")


def cmd_update():
    prompt_and_update(ROOT)


def cmd_setup():
    print("=" * 52)
    print("  Hoho Hub Rejoiner – Setup Wizard")
    print("=" * 52)

    caps = detect_capabilities()
    print()
    print(caps.summary())
    print()

    found = find_roblox_packages()
    print("Detected packages:")
    if found:
        for i, p in enumerate(found, 1):
            print(f"  {i}. {p}")
    else:
        print("  (none auto-detected)")
    print()

    # Interactive minimal config if none exists
    if CONFIG_PATH.exists():
        print("config.json already exists.")
        ans = input("Overwrite with a fresh example? [y/N]: ").strip().lower()
        if ans != "y":
            print("Keeping existing config.json")
            _print_tips()
            return

    packages = []
    if found:
        print("Add detected packages to config? (recommended)")
        for p in found:
            a = input(f"  Include {p}? [Y/n]: ").strip().lower()
            if a in ("", "y", "yes"):
                name = input(f"    Friendly name for {p} (default={p}): ").strip() or p
                place = input("    Place ID (or leave empty): ").strip()
                link = input("    Private server link (or leave empty): ").strip()
                packages.append({
                    "name": name,
                    "package": p,
                    "target_type": "place" if place else "link",
                    "place_id": place,
                    "access_code": "",
                    "job_id": "",
                    "private_link": link,
                })
    else:
        print("No packages detected. Creating a template entry for com.roblox.client")
        packages.append({
            "name": "BF-Main",
            "package": "com.roblox.client",
            "target_type": "place",
            "place_id": "2753915549",
            "access_code": "",
            "job_id": "",
            "private_link": "",
        })

    webhook = input("Discord webhook URL (optional, Enter to skip): ").strip()

    data = {
        "global": {
            "webhook_url": webhook,
            "strictness": "balanced",
            "healthy_poll_sec": 1.5,
            "suspect_poll_sec": 0.6,
            "loading_timeout_sec": 90,
            "rejoin_cooldown_sec": 12,
            "max_concurrent_rejoins": 3,
            "anti_afk": False,
            "github_repo": "no-peace/hoho-hub-rejoiner",
            "check_update_on_start": True,
        },
        "packages": packages or [{
            "name": "BF-Main",
            "package": "com.roblox.client",
            "target_type": "place",
            "place_id": "2753915549",
            "access_code": "",
            "job_id": "",
            "private_link": "",
        }],
    }

    save_config(data)
    print(f"\n[+] Saved → {CONFIG_PATH}")
    _print_tips()


def _print_tips():
    print()
    print("Important for stability:")
    print("  1. Termux → Battery → Unrestricted")
    print("  2. Developer options → Disable child process restrictions (Android 14+)")
    print("  3. termux-wake-lock")
    print()
    print("Start with:  python main.py start")


def main():
    signal.signal(signal.SIGINT, signal_handler)
    signal.signal(signal.SIGTERM, signal_handler)

    if len(sys.argv) < 2:
        print(f"Hoho Hub Rejoiner v{get_local_version(ROOT)}")
        print()
        print("Commands:")
        print("  setup     First-run wizard")
        print("  start     Start monitor")
        print("  stop      Stop monitor")
        print("  status    Is it running?")
        print("  update    Check GitHub for updates")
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
