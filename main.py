#!/usr/bin/env python3
"""
Hoho Hub Rejoiner - Entry point
Lightweight dual-mode Roblox auto-rejoiner
"""

import sys
import signal
import os
from pathlib import Path

# Project root
ROOT = Path(__file__).parent.resolve()

VERSION_FILE = ROOT / "VERSION"
PID_FILE = Path.home() / ".hoho-rejoiner.pid"

def get_version() -> str:
    try:
        return VERSION_FILE.read_text().strip()
    except Exception:
        return "0.0.0"

def write_pid():
    PID_FILE.write_text(str(os.getpid()))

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

def main():
    signal.signal(signal.SIGINT, signal_handler)
    signal.signal(signal.SIGTERM, signal_handler)

    version = get_version()
    print(f"Hoho Hub Rejoiner v{version}")
    print("-")

    if len(sys.argv) < 2:
        print("Usage:")
        print("  python main.py start")
        print("  python main.py stop")
        print("  python main.py status")
        print("  python main.py update")
        print("  python main.py setup")
        return

    cmd = sys.argv[1].lower()

    if cmd == "start":
        write_pid()
        print("[*] Starting monitor... (Ctrl+C to stop)")
        print("[!] Core monitor not fully implemented yet - skeleton only")
        # TODO: load config, start monitor loop
        try:
            while True:
                import time
                time.sleep(1)
        except KeyboardInterrupt:
            pass
        finally:
            remove_pid()
            print("[*] Stopped.")

    elif cmd == "stop":
        if PID_FILE.exists():
            pid = PID_FILE.read_text().strip()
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

    elif cmd == "status":
        if PID_FILE.exists():
            pid = PID_FILE.read_text().strip()
            print(f"Running (PID {pid})")
        else:
            print("Not running")

    elif cmd == "update":
        print("[*] Update checker not fully implemented yet.")
        print("    Will check GitHub releases and ask before updating.")

    elif cmd == "setup":
        print("[*] First-run wizard not fully implemented yet.")

    else:
        print(f"Unknown command: {cmd}")

if __name__ == "__main__":
    main()
