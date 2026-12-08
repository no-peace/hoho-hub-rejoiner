#!/usr/bin/env python3
"""
Hoho Hub Rejoiner – Bootstrapper & entry point

Distribute only this file. On first run it can pull the rest of the tool
from GitHub. Supports install/update, clean uninstall, and all commands.

Android only (physical / emulator / cloud phone). Dual root + non-root.
Fully free.
"""

from __future__ import annotations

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


def _ensure_requests():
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
    """Download / refresh all core files from GitHub."""
    if not _ensure_requests():
        print("[!] Could not install requests. Run: pip install requests")
        return False

    print(f"[*] Downloading Hoho Hub Rejoiner modules from GitHub ({REPO})...")
    ok = True
    for f in CORE_FILES + EXTRA_FILES:
        if not force and (ROOT / f).exists() and f.startswith("core/"):
            # still refresh on force; otherwise skip existing core to be faster
            pass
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
    vf = ROOT / "VERSION"
    try:
        return vf.read_text(encoding="utf-8").strip()
    except Exception:
        return "0.0.0"


def cmd_start():
    if not ensure_core():
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import load_config, CONFIG_PATH, EXAMPLE_PATH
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


def cmd_update():
    if not ensure_core():
        return
    sys.path.insert(0, str(ROOT))
    from core.updater import prompt_and_update

    prompt_and_update(ROOT, REPO)
    # Also refresh modules
    ans = input("Also re-download all modules from GitHub? [y/N]: ").strip().lower()
    if ans == "y":
        cmd_install(force=True)


def cmd_setup():
    if not ensure_core():
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import CONFIG_PATH, EXAMPLE_PATH, save_config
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
            "webhook_summary_sec": 1800,
            "github_repo": REPO,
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


def cmd_uninstall():
    """Remove all tool files, config, PID — leave nothing behind."""
    print("=" * 52)
    print("  Hoho Hub Rejoiner – Full Uninstall")
    print("=" * 52)
    print()
    print("This will delete:")
    print("  • core/ modules")
    print("  • config.json")
    print("  • VERSION, requirements, example config")
    print("  • PID file")
    print("  • Optionally this main.py itself")
    print()
    ans = input("Type YES to confirm full uninstall: ").strip()
    if ans != "YES":
        print("Cancelled.")
        return

    # Stop if running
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

    core_dir = ROOT / "core"
    if core_dir.exists():
        try:
            shutil.rmtree(core_dir)
            removed.append("core/")
        except Exception as e:
            print(f"  ! Could not remove core/: {e}")

    docs = ROOT / "docs"
    if docs.exists():
        try:
            shutil.rmtree(docs)
            removed.append("docs/")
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
    print("Important for stability:")
    print("  1. Termux → App info → Battery → Unrestricted  (strongly recommended)")
    print("  2. Developer options → Disable child process restrictions (Android 14+)")
    print("  3. termux-wake-lock")
    print()
    print("Start with:  python main.py start")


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
        print("  status     Is it running?")
        print("  update     Check for updates + optional re-download")
        print("  uninstall  Remove all files cleanly")
        print()
        print("Tip: You only need this main.py. Run 'install' or 'setup' first.")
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
    elif cmd == "uninstall":
        cmd_uninstall()
    else:
        print(f"Unknown command: {cmd}")
        print("Run without arguments to see help.")


if __name__ == "__main__":
    main()
