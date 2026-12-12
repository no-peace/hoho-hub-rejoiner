#!/usr/bin/env python3
"""
Hoho Hub Rejoiner – Bootstrapper & entry point (Termux / Python mode)

Distribute only this file. On first run it pulls the rest from GitHub.

For Accessibility APK mode see the android/ folder.
"""

from __future__ import annotations

import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

try:
    import fcntl
except ImportError:  # pragma: no cover - Android/Linux Termux provides fcntl
    fcntl = None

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
LOCK_FILE = Path.home() / ".hoho-rejoiner.lock"
STATUS_FILE = Path.home() / ".hoho-rejoiner-status.json"
_LOCK_HANDLE = None
MAX_DOWNLOAD_BYTES = 2 * 1024 * 1024


def _ensure_requests() -> bool:
    try:
        import requests  # noqa: F401
        return True
    except ImportError:
        print("[*] Installing requests...")
        try:
            result = subprocess.run(
                [sys.executable, "-m", "pip", "install", "requests", "-q"],
                check=False, timeout=120,
            )
            return result.returncode == 0
        except (OSError, subprocess.TimeoutExpired):
            return False


def core_ready() -> bool:
    # The CLI imports capability, updater, scanner, webhook and anti-AFK
    # modules on different commands. A partial core must trigger a full repair.
    required = [ROOT / rel for rel in CORE_FILES + EXTRA_FILES]
    return all(path.is_file() for path in required)


def cmd_install(force: bool = False) -> bool:
    """Download one pinned Git commit, stage every file, then replace as a unit."""
    if not _ensure_requests():
        print("[!] Could not install requests. Run: python -m pip install requests")
        return False

    import re
    import requests

    api = f"https://api.github.com/repos/{REPO}/commits/{BRANCH}"
    headers = {"Accept": "application/vnd.github+json",
               "X-GitHub-Api-Version": "2022-11-28"}
    print(f"[*] Resolving a consistent source snapshot from {REPO}/{BRANCH}...")
    try:
        response = requests.get(api, headers=headers, timeout=(5, 15))
        response.raise_for_status()
        commit = str(response.json().get("sha", ""))
        if not re.fullmatch(r"[0-9a-f]{40}", commit):
            raise ValueError("GitHub returned an invalid commit SHA")
    except Exception as exc:
        print(f"[!] Could not resolve repository commit: {exc}")
        return False

    files = CORE_FILES + EXTRA_FILES + ["main.py"]
    staged: dict[str, Path] = {}
    try:
        with tempfile.TemporaryDirectory(prefix=".hoho-install-", dir=ROOT) as temp:
            stage_root = Path(temp) / "stage"
            stage_root.mkdir()
            for rel_path in files:
                # The file list is fixed in source; reject traversal regardless.
                rel = Path(rel_path)
                if rel.is_absolute() or ".." in rel.parts:
                    raise ValueError(f"Unsafe install path: {rel_path}")
                url = f"https://raw.githubusercontent.com/{REPO}/{commit}/{rel_path}"
                item = requests.get(url, timeout=(5, 25), stream=True)
                item.raise_for_status()
                declared_size = item.headers.get("Content-Length")
                if declared_size and int(declared_size) > MAX_DOWNLOAD_BYTES:
                    item.close()
                    raise ValueError(f"Download too large: {rel_path}")
                destination = stage_root / rel
                destination.parent.mkdir(parents=True, exist_ok=True)
                received = 0
                try:
                    with destination.open("wb") as output:
                        for chunk in item.iter_content(chunk_size=64 * 1024):
                            if not chunk:
                                continue
                            received += len(chunk)
                            if received > MAX_DOWNLOAD_BYTES:
                                raise ValueError(f"Download too large: {rel_path}")
                            output.write(chunk)
                finally:
                    item.close()
                staged[rel_path] = destination
                print(f"  + staged {rel_path}")

            # Preserve originals for rollback if any replacement fails.
            backups: dict[str, bytes | None] = {}
            replaced: list[str] = []
            for rel_path in files:
                destination = ROOT / rel_path
                backups[rel_path] = destination.read_bytes() if destination.is_file() else None
            try:
                for rel_path in files:
                    destination = ROOT / rel_path
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    os.replace(staged[rel_path], destination)
                    replaced.append(rel_path)
            except Exception:
                for rel_path in reversed(replaced):
                    destination = ROOT / rel_path
                    previous = backups[rel_path]
                    if previous is None:
                        destination.unlink(missing_ok=True)
                    else:
                        restore = destination.with_name(destination.name + ".restore")
                        restore.write_bytes(previous)
                        os.replace(restore, destination)
                raise

        print(f"[+] Installed {len(files)} files from commit {commit[:12]}.")
        return True
    except Exception as exc:
        print(f"[!] Install aborted; existing files were preserved where possible: {exc}")
        return False


def ensure_core() -> bool:
    if core_ready():
        return True
    print("[*] Core modules missing. Downloading...")
    return cmd_install(force=True)


def write_pid():
    global _LOCK_HANDLE
    if fcntl is None:
        raise RuntimeError("This program requires POSIX file locking (Termux/Linux).")
    try:
        _LOCK_HANDLE = LOCK_FILE.open("a+", encoding="utf-8")
        fcntl.flock(_LOCK_HANDLE.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        fd, temp_name = tempfile.mkstemp(prefix=".hoho-pid-", dir=PID_FILE.parent)
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            stream.write(str(os.getpid()))
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp_name, PID_FILE)
    except BlockingIOError as exc:
        if _LOCK_HANDLE is not None:
            _LOCK_HANDLE.close()
            _LOCK_HANDLE = None
        raise RuntimeError("Another Hoho Rejoiner instance is already running.") from exc
    except OSError as exc:
        if _LOCK_HANDLE is not None:
            try:
                fcntl.flock(_LOCK_HANDLE.fileno(), fcntl.LOCK_UN)
                _LOCK_HANDLE.close()
            except OSError:
                pass
            _LOCK_HANDLE = None
        raise RuntimeError(f"Could not create the process lock: {exc}") from exc


def remove_pid():
    global _LOCK_HANDLE
    try:
        if PID_FILE.exists() and PID_FILE.read_text(encoding="utf-8").strip() == str(os.getpid()):
            PID_FILE.unlink()
    except OSError:
        pass
    if _LOCK_HANDLE is not None:
        try:
            if fcntl is not None:
                fcntl.flock(_LOCK_HANDLE.fileno(), fcntl.LOCK_UN)
            _LOCK_HANDLE.close()
        except OSError:
            pass
        _LOCK_HANDLE = None


def signal_handler(signum, frame):
    print("\n[Hoho Rejoiner] Stop signal received. Exiting cleanly...")
    remove_pid()
    sys.exit(0)


def get_version() -> str:
    try:
        return (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    except Exception:
        return "0.0.0"


def cmd_start():
    if not ensure_core():
        return

    sys.path.insert(0, str(ROOT))
    from core.capability import detect_capabilities
    from core.config import load_config
    from core.monitor import Monitor
    from core.updater import check_for_update

    caps = detect_capabilities()
    if not caps.is_android:
        print(caps.summary())
        print("[!] Python mode requires Android/Termux. Use an Android device or emulator.")
        return

    try:
        write_pid()
    except RuntimeError as e:
        print(f"[!] {e}")
        return
    version = get_version()
    print(f"Hoho Hub Rejoiner v{version}")
    print("-" * 42)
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


def _pid_is_ours(pid: int) -> bool:
    """Verify a PID belongs to this exact checkout before signalling it."""
    proc = Path("/proc") / str(pid)
    try:
        cwd = (proc / "cwd").resolve()
        raw = (proc / "cmdline").read_bytes()
        args = [part.decode("utf-8", errors="replace") for part in raw.split(b"\0") if part]
        if cwd != ROOT and not any(
            arg.endswith("main.py") and Path(arg).is_absolute()
            and Path(arg).resolve() == ROOT / "main.py" for arg in args
        ):
            return False
        return any(
            arg == "main.py" or (
                Path(arg).is_absolute() and Path(arg).resolve() == ROOT / "main.py"
            ) for arg in args
        ) and "start" in args
    except (OSError, RuntimeError, ValueError):
        return False


def cmd_stop():
    if not PID_FILE.exists():
        print("[!] No running instance (no PID file).")
        return
    try:
        pid = int(PID_FILE.read_text(encoding="utf-8").strip())
        if pid <= 1:
            raise ValueError("invalid PID")
        os.kill(pid, 0)
        if not _pid_is_ours(pid):
            print("[!] PID file does not identify this Hoho Rejoiner checkout; refusing to signal it.")
            PID_FILE.unlink(missing_ok=True)
            return
        print(f"[*] Sending stop to PID {pid}...")
        os.kill(pid, signal.SIGTERM)
        deadline = time.monotonic() + 8.0
        while time.monotonic() < deadline:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                print("[+] Process stopped.")
                return
            time.sleep(0.2)
        print("[!] Stop signal sent, but process has not exited yet. Check: python main.py status")
    except ProcessLookupError:
        print("[!] Process already gone. Cleaning stale PID file.")
        try:
            PID_FILE.unlink(missing_ok=True)
        except OSError:
            pass
    except (ValueError, OSError) as exc:
        print(f"[!] Could not stop instance safely: {exc}")


def cmd_status():
    if PID_FILE.exists():
        try:
            pid = int(PID_FILE.read_text(encoding="utf-8").strip())
            print(f"Running (PID {pid})" if _pid_is_ours(pid)
                  else "Not running (stale or mismatched PID file)")
        except (ValueError, OSError):
            print("Not running (invalid PID file)")
    else:
        print("Not running")

    if STATUS_FILE.exists():
        try:
            data = json.loads(STATUS_FILE.read_text(encoding="utf-8"))
            print()
            print("Last status snapshot:")
            print(f"  Version        : {data.get('version')}")
            print(f"  Launch requests accepted: {data.get('session_launch_requests', data.get('session_rejoins', 0))}")
            for p in data.get("packages") or []:
                print(
                    f"  - {p.get('name')}: {p.get('state')} "
                    f"(launches={p.get('accepted_launch_requests', p.get('rejoins', 0))}, enabled={p.get('enabled')})"
                )
        except Exception:
            pass


def cmd_update():
    if not ensure_core():
        return
    sys.path.insert(0, str(ROOT))
    from core.updater import prompt_and_update

    if prompt_and_update(ROOT, REPO):
        cmd_install(force=True)


def cmd_test():
    if not ensure_core():
        return
    if len(sys.argv) < 3:
        print("Usage: python main.py test <name-or-package>")
        print("Example: python main.py test Roblox-Main")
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
    if not caps.is_android:
        print("[!] Python mode requires Android/Termux; desktop operating systems are not supported targets.")
        return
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
    print("  Hoho Hub Rejoiner – Setup Wizard (Termux)")
    print("=" * 52)
    print("For Accessibility APK mode, build android/ in Android Studio.")
    print()

    caps = detect_capabilities()
    print()
    print(caps.summary())
    print()
    if not caps.is_android:
        print("[!] This setup wizard configures Android app packages and can only run on Android/Termux.")
        return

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

    def prompt_target():
        while True:
            place = input("    Place ID for the Roblox experience (optional if using a private server link): ").strip()
            link = input("    Private server/share link (optional if using a Place ID): ").strip()
            if place or link:
                return place, link
            print("    Enter either a Place ID or a private server/share link.")

    packages = []
    if found:
        print("Add detected packages to config? (recommended)")
        for p in found:
            a = input(f"  Include {p}? [Y/n]: ").strip().lower()
            if a in ("", "y", "yes"):
                name = input(f"    Friendly name (default={p}): ").strip() or p
                place, link = prompt_target()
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
        print("No packages detected. Creating a generic Roblox package template.")
        place, link = prompt_target()
        packages.append({
            "name": "Roblox-Main",
            "package": "com.roblox.client",
            "enabled": True,
            "target_type": "place" if place else "link",
            "place_id": place,
            "access_code": "",
            "job_id": "",
            "private_link": link,
        })

    if not packages:
        print("[!] No Roblox package selected. Setup cancelled; existing config was not changed.")
        return

    webhook = input("Discord webhook URL (optional, Enter to skip): ").strip()

    data = {
        "global": {
            "webhook_url": webhook,
            "strictness": "balanced",
            "healthy_poll_sec": 1.5,
            "suspect_poll_sec": 0.6,
            "loading_timeout_sec": 90,
            "rejoin_cooldown_sec": 12,
            "max_backoff_sec": 3600,
            "max_concurrent_rejoins": 1,
            "max_consecutive_fails": 5,
            "fail_backoff_multiplier": 1.6,
            "anti_afk": False,
            "webhook_summary_sec": 1800,
            "webhook_min_interval_sec": 4.0,
            "github_repo": REPO,
            "check_update_on_start": True,
        },
        "packages": packages,
    }

    try:
        save_config(data)
    except ValueError as exc:
        print(f"[!] Configuration was not saved: {exc}")
        print("    Fix the invalid value and run setup again.")
        return
    print(f"\n[+] Saved → {CONFIG_PATH}")
    _print_tips()


def cmd_uninstall():
    print("=" * 52)
    print("  Hoho Hub Rejoiner – Full Uninstall (Termux files)")
    print("=" * 52)
    print()
    print("This will delete Termux/Python files only (not the APK).")
    print()
    ans = input("Type YES to confirm full uninstall: ").strip()
    if ans != "YES":
        print("Cancelled.")
        return

    if PID_FILE.exists():
        try:
            pid = int(PID_FILE.read_text(encoding="utf-8").strip())
            if _pid_is_ours(pid):
                os.kill(pid, signal.SIGTERM)
                deadline = time.monotonic() + 8.0
                while time.monotonic() < deadline:
                    try:
                        os.kill(pid, 0)
                    except ProcessLookupError:
                        break
                    time.sleep(0.2)
                else:
                    print("[!] The monitor is still running; uninstall cancelled.")
                    return
            else:
                print("[*] Removing a stale or mismatched PID file; no process was signalled.")
            PID_FILE.unlink(missing_ok=True)
        except (ValueError, OSError) as exc:
            print(f"[!] Could not safely stop the monitor: {exc}")
            return

    removed = []
    for rel in CORE_FILES + EXTRA_FILES + ["config.json"]:
        p = ROOT / rel
        if p.exists():
            try:
                p.unlink()
                removed.append(rel)
            except Exception as e:
                print(f"  ! Could not remove {rel}: {e}")

    for dname in ("core",):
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
            print("[+] Fully uninstalled Termux files.")
        except Exception as e:
            print(f"  ! Could not remove main.py: {e}")
    else:
        print("[+] Uninstalled. main.py kept.")


def _print_tips():
    print()
    print("Stability tips:")
    print("  1. Termux → Battery → Unrestricted")
    print("  2. Developer options → Disable child process restrictions (Android 14+)")
    print("  3. Run: termux-wake-lock")
    print("  4. Root helps force-stop; non-root still works")
    print("  5. Need UI button clicks? Use the Accessibility APK (android/)")
    print()
    print("Commands: start | stop | status | test NAME | update | uninstall")
    print()


def main():
    signal.signal(signal.SIGINT, signal_handler)
    signal.signal(signal.SIGTERM, signal_handler)

    if len(sys.argv) < 2:
        print(f"Hoho Hub Rejoiner v{get_version()} (Termux mode)")
        print()
        print("Commands:")
        print("  install    Download / refresh modules from GitHub")
        print("  setup      First-run wizard")
        print("  start      Start monitor")
        print("  stop       Stop monitor")
        print("  status     Running? + last snapshot")
        print("  test NAME  Force one rejoin")
        print("  update     Check updates")
        print("  uninstall  Remove Termux files")
        print()
        print("Accessibility APK mode: open android/ in Android Studio")
        print("Modes guide: docs/MODES.md")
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


if __name__ == "__main__":
    main()
