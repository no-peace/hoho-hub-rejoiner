"""
Shared helpers for process checks, force-stop, deep-links, and delays.
"""

from __future__ import annotations

import random
import subprocess
import time
from typing import List, Optional, Tuple


def run_cmd(cmd: List[str], timeout: float = 8.0, root: bool = False) -> Tuple[int, str, str]:
    try:
        if root:
            full = ["su", "-c", " ".join(cmd)]
        else:
            full = cmd
        p = subprocess.run(
            full,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        return p.returncode, (p.stdout or "").strip(), (p.stderr or "").strip()
    except subprocess.TimeoutExpired:
        return 1, "", "timeout"
    except Exception as e:
        return 1, "", str(e)


def is_package_running(package: str, root: bool = False) -> bool:
    code, out, _ = run_cmd(["pidof", package], timeout=3.0)
    if code == 0 and out.strip():
        return True
    code, out, _ = run_cmd(["ps", "-A"], timeout=4.0)
    if code == 0 and package in out:
        return True
    return False


def force_stop(package: str, root: bool = False) -> bool:
    if not root:
        # Non-root: best-effort home then leave process alone
        run_cmd(["input", "keyevent", "3"], timeout=3.0)  # HOME
        return False
    code, _, _ = run_cmd(["am", "force-stop", package], root=True, timeout=6.0)
    return code == 0


def launch_deeplink(url: str, package: Optional[str] = None) -> bool:
    """Launch Roblox via deep link. Tries package-scoped first, then generic."""
    cmd = ["am", "start", "-a", "android.intent.action.VIEW", "-d", url]
    if package:
        cmd_p = cmd + ["-p", package]
        code, _, _ = run_cmd(cmd_p, timeout=6.0)
        if code == 0:
            return True
    code, _, _ = run_cmd(cmd, timeout=6.0)
    return code == 0


def random_delay(min_s: float = 0.8, max_s: float = 2.2) -> None:
    time.sleep(random.uniform(min_s, max_s))


def build_deeplink(
    place_id: str = "",
    access_code: str = "",
    job_id: str = "",
    private_link: str = "",
) -> str:
    if private_link and private_link.strip():
        return private_link.strip()
    if not place_id:
        raise ValueError("place_id or private_link required")
    base = f"roblox://experiences/start?placeId={place_id}"
    if access_code:
        base += f"&accessCode={access_code}"
    if job_id:
        base += f"&gameInstanceId={job_id}"
    return base


def safe_clear_screen() -> None:
    """Clear terminal without relying on ANSI alone (Termux-friendly)."""
    try:
        # Prefer system clear when available
        code, _, _ = run_cmd(["clear"], timeout=2.0)
        if code == 0:
            return
    except Exception:
        pass
    # Fallback ANSI
    print("\033[2J\033[H", end="", flush=True)
