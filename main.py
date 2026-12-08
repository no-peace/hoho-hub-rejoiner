#!/usr/bin/env python3
"""
Hoho Hub Rejoiner – Bootstrapper & entry point

Distribute only this file. On first run it pulls the rest from GitHub.

Android only (physical / emulator / cloud phone). Dual root + non-root.
Fully free.
"""

from __future__ import annotations

import json
import os
import shutil
import signal
import sys
import time
from pathlib import Path

ROOT = Path(__file__).parent.resolve()
REPO = "no-peace/hoho-hub-rejoiner"
BRANCH = "main"
RAW_BASE = f"https://raw.githubusercontent.com/{REPO}/{BRANCH}"

CORE_FILES = [
    "core/__init__.py",
    "core/antiafk.py",
    "core/capability.py",
    "core/config.py",
    "core/detector.py",
    "core/monitor.py",
    "core/scanner.py",
    "core/updater.py",
    "core/utils.py",
    "core/webhook.py",
]

EXTRA_FILES = [
    "VERSION",
    "requirements.txt",
    "config.example.json",
]

PID_FILE = Path.home() / ".hoho-rejoiner.pid"
STATUS_FILE = Path.home() / ".hoho-rejoiner-status.json"


def _ensure_requests() -> bool:
    try:
        import requests  # noqa: F401
        return True
    except ImportError:
        print("[*] Installing requests...")
        code = os.system(f"{sys.executable} -m pip install requests -q")
        return code == 0


def download_file(rel_path: str) -> bool:
    import requests

    url = f"{RAW_BASE}/{rel_path}"
    dest = ROOT / rel_path
    dest.parent.mkdir(parents=True, exist_ok=True)
    try:
        r = requests.get(url, timeout=20)
        r.raise_for_status()
        dest.write_bytes(r.content)
        print(f"  + {rel_path}")
        return True
    except Exception as e:
        print(f"  ! Failed {rel_path}: {e}")
        return False


def core_ready() -> bool:
    return (ROOT / "core" / "monitor.py").exists() and (ROOT / "core" / "config.py").exists()


def cmd_install(force: bool = False) -> bool:
    if not _ensure_requests():
        print("[!] Could not install requests. Run: pip install requests")
        return False

    print(f"[*] Downloading modules from GitHub ({REPO})...")
    ok = True
    for f in CORE_FILES + EXTRA_FILES:
        if not download_file(f):
            ok = False
    if ok:
        print("[+] Modules ready.")
    else:
        print("[!] Some files failed. Check network and try again.")
    return ok


def ensure_core() -> bool:
    if core_ready():
        return True
    print("[*] Core modules missing. Downloading...")
    return cmd_install(force=True)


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


def get_version() -> str:
    try:
        return (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    except Exception:
        return "0.0.0"


def _maybe_usage_ping(cfg: dict):
    g = cfg.get("global") or {}
    if not g.get("usage_ping"):
        return
    url = (g.get("usage_ping_url") or "").strip()
    if not url:
        return
    try:
        import requests
        requests.post(
            url,
            json={"event": "start", "version": get_version(), "ts": int(time.time())},
            timeout=5,
        )
    except Exception:
        pass


def cmd_start():
    if not ensure_core():
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import load_config
    from core.monitor import Monitor
    from core.updater import check_for_update

    write_pid()
    version = get_version()
    print(f"Hoho Hub Rejoiner v{version}")
    print("-" * 42)

    caps = detect_capabilities()
    print(caps.summary())
    print("-" * 42)

    try:
        cfg = load_config()
    except FileNotFoundError as e:
        print(f"[!] {e}")
        print("    Run: python main.py setup")
        remove_pid()
        return
    except Exception as e:
        print(f"[!] Config error: {e}")
        remove_pid()
        return

    if cfg["global"].get("check_update_on_start", True):
        info = check_for_update(ROOT, cfg["global"].get("github_repo", REPO))
        if info:
            print(f"[!] Update available: {info['remote']} (you have {info['local']})")
            print("    Run: python main.py update\n")

    _maybe_usage_ping(cfg)

    mon = Monitor(cfg, has_root=caps.has_root, version=version)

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
        time.sleep(0.4)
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

    if STATUS_FILE.exists():
        try:
            data = json.loads(STATUS_FILE.read_text(encoding="utf-8"))
            print()
            print("Last status snapshot:")
            print(f"  Version        : {data.get('version')}")
            print(f"  Session rejoins: {data.get('session_rejoins')}")
            for p in data.get("packages") or []:
                print(
                    f"  - {p.get('name')}: {p.get('state')} "
                    f"(rejoins={p.get('rejoins')}, enabled={p.get('enabled')})"
                )
        except Exception:
            pass


def cmd_update():
    if not ensure_core():
        return
    sys.path.insert(0, str(ROOT))
    from core.updater import prompt_and_update

    prompt_and_update(ROOT, REPO)
    ans = input("Also re-download all modules from GitHub? [y/N]: ").strip().lower()
    if ans == "y":
        cmd_install(force=True)


def cmd_test():
    """One-shot rejoin for a single package."""
    if not ensure_core():
        return
    if len(sys.argv) < 3:
        print("Usage: python main.py test <name-or-package>")
        print("Example: python main.py test BF-Main")
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import load_config
    from core.monitor import Monitor

    try:
        cfg = load_config()
    except Exception as e:
        print(f"[!] {e}")
        return

    caps = detect_capabilities()
    mon = Monitor(cfg, has_root=caps.has_root, version=get_version())
    target = sys.argv[2]
    ok = mon.force_rejoin_once(target)
    print("[+] Test rejoin sent." if ok else "[!] Test rejoin failed.")


def cmd_setup():
    if not ensure_core():
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import CONFIG_PATH, save_config
    from core.scanner import find_roblox_packages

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

    if CONFIG_PATH.exists():
        print("config.json already exists.")
        ans = input("Overwrite with a fresh config? [y/N]: ").strip().lower()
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
                name = input(f"    Friendly name (default={p}): ").strip() or p
                place = input("    Place ID (or leave empty): ").strip()
                link = input("    Private server link (or leave empty): ").strip()
                packages.append({
                    "name": name,
                    "package": p,
                    "enabled": True,
                    "target_type": "place" if place else "link",
                    "place_id": place,
                    "access_code": "",
                    "job_id": "",
                    "private_link": link,
                })
    else:
        print("No packages detected. Creating template for com.roblox.client")
        packages.append({
            "name": "BF-Main",
            "package": "com.roblox.client",
            "enabled": True,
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
            "max_consecutive_fails": 5,
            "fail_backoff_multiplier": 1.6,
            "anti_afk": False,
            "webhook_summary_sec": 1800,
            "webhook_min_interval_sec": 4.0,
            "github_repo": REPO,
            "check_update_on_start": True,
            "usage_ping": False,
            "usage_ping_url": "",
        },
        "packages": packages or [{
            "name": "BF-Main",
            "package": "com.roblox.client",
            "enabled": True,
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


def cmd_uninstall():
    print("=" * 52)
    print("  Hoho Hub Rejoiner – Full Uninstall")
    print("=" * 52)
    print()
    print("This will delete:")
    print("  • core/ modules")
    print("  • config.json")
    print("  • VERSION, requirements, example config")
    print("  • PID + status files")
    print("  • Optionally this main.py itself")
    print()
    ans = input("Type YES to confirm full uninstall: ").strip()
    if ans != "YES":
        print("Cancelled.")
        return

    if PID_FILE.exists():
        try:
            pid = int(PID_FILE.read_text(encoding="utf-8").strip())
            os.kill(pid, signal.SIGTERM)
            time.sleep(0.5)
        except Exception:
            pass
        remove_pid()

    removed = []
    for rel in CORE_FILES + EXTRA_FILES + ["config.json"]:
        p = ROOT / rel
        if p.exists():
            try:
                p.unlink()
                removed.append(rel)
            except Exception as e:
                print(f"  ! Could not remove {rel}: {e}")

    for dname in ("core", "docs"):
        d = ROOT / dname
        if d.exists():
            try:
                shutil.rmtree(d)
                removed.append(dname + "/")
            except Exception as e:
                print(f"  ! Could not remove {dname}/: {e}")

    for f in (PID_FILE, STATUS_FILE):
        try:
            if f.exists():
                f.unlink()
                removed.append(str(f))
        except Exception:
            pass

    for name in removed:
        print(f"  - removed {name}")

    kill_self = input("Also delete main.py? [y/N]: ").strip().lower()
    if kill_self == "y":
        try:
            (ROOT / "main.py").unlink()
            print("  - removed main.py")
            print("[+] Fully uninstalled. Nothing left.")
        except Exception as e:
            print(f"  ! Could not remove main.py: {e}")
            print("[+] Uninstalled (main.py left for you to delete).")
    else:
        print("[+] Uninstalled. main.py kept.")


def _print_tips():
    print()
    print("Stability tips:")
    print("  1. Termux → Battery → Unrestricted  (strongly recommended)")
    print("  2. Developer options → Disable child process restrictions (Android 14+)")
    print("  3. Run: termux-wake-lock")
    print("  4. Root is better for force-stop, but non-root still works")
    print()
    print("Useful commands:")
    print("  python main.py start")
    print("  python main.py stop")
    print("  python main.py test BF-Main")
    print("  python main.py status")
    print()


def main():
    signal.signal(signal.SIGINT, signal_handler)
    signal.signal(signal.SIGTERM, signal_handler)

    if len(sys.argv) < 2:
        print(f"Hoho Hub Rejoiner v{get_version()}")
        print()
        print("Commands:")
        print("  install    Download / refresh all modules from GitHub")
        print("  setup      First-run wizard")
        print("  start      Start monitor")
        print("  stop       Stop monitor")
        print("  status     Is it running? + last snapshot")
        print("  test NAME  Force one rejoin for a package")
        print("  update     Check for updates + optional re-download")
        print("  uninstall  Remove all files cleanly")
        print()
        print("Tip: You only need this main.py. Run install or setup first.")
        return

    cmd = sys.argv[1].lower()
    if cmd == "install":
        cmd_install(force=True)
    elif cmd == "start":
        cmd_start()
    elif cmd == "stop":
        cmd_stop()
    elif cmd == "status":
        cmd_status()
    elif cmd == "update":
        cmd_update()
    elif cmd == "setup":
        cmd_setup()
    elif cmd == "test":
        cmd_test()
    elif cmd == "uninstall":
        cmd_uninstall()
    else:
        print(f"Unknown command: {cmd}")
        print("Run without arguments to see help.")


if __name__ == "__main__":
    main()
