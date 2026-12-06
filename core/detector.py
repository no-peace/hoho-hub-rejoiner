"""
Multi-signal detection for Roblox package health.
Avoids false positives by combining process, activity/window, and optional logcat signals.
Floating / freeform windows are treated as valid when the process is alive.
"""

from __future__ import annotations

import re
import subprocess
import time
from typing import Optional, Tuple

from .utils import run_cmd, is_package_running

# Keywords that strongly indicate disconnect / crash / kick
BAD_KEYWORDS = [
    r"error\s*277",
    r"error\s*279",
    r"error\s*268",
    r"disconnected",
    r"connection lost",
    r"lost connection",
    r"roblox has stopped",
    r"unfortunately.*roblox",
    r"app has stopped",
    r"fatal exception",
    r"game crashed",
]

BAD_RE = re.compile("|" .join(BAD_KEYWORDS), re.IGNORECASE)


def _dumpsys_activity(package: str) -> str:
    code, out, _ = run_cmd(["dumpsys", "activity", "activities"], timeout=5.0)
    if code != 0:
        code, out, _ = run_cmd(["dumpsys", "activity"], timeout=5.0)
    return out or ""


def _package_in_foreground_or_visible(package: str) -> bool:
    """
    True if the package appears in the activity / window stack.
    This accepts freeform / floating / multi-window as healthy.
    """
    out = _dumpsys_activity(package)
    if not out:
        return False
    # Look for the package name in recent activity records
    if package in out:
        return True
    return False


def _recent_logcat_bad(package: str, root: bool, seconds: int = 15) -> bool:
    """
    Very lightweight logcat check. Only used when root is available.
    Returns True if a strong bad keyword was seen recently for this package.
    """
    if not root:
        return False
    try:
        # Clear is expensive; we just take the last ~200 lines
        cmd = ["logcat", "-d", "-t", "200"]
        code, out, _ = run_cmd(cmd, timeout=4.0, root=True)
        if code != 0 or not out:
            return False
        # Simple filter: look for package name + bad keyword nearby
        lines = out.splitlines()
        for line in lines[-120:]:
            if package in line and BAD_RE.search(line):
                return True
            if BAD_RE.search(line) and ("roblox" in line.lower() or "com.roblox" in line):
                return True
        return False
    except Exception:
        return False


def check_health(package: str, root: bool = False) -> Tuple[bool, str]:
    """
    Returns (is_healthy, reason).

    Healthy if:
    - Process is alive, AND
    - (activity/window present OR we cannot read activity – assume ok)

    Unhealthy only when process is gone or strong crash/disconnect evidence exists.
    """
    running = is_package_running(package, root=root)
    if not running:
        return False, "process not running"

    # Process is alive – check activity/window (floating windows count as ok)
    visible = _package_in_foreground_or_visible(package)
    if visible:
        # Extra: optional logcat confirmation of recent crash
        if root and _recent_logcat_bad(package, root=True):
            return False, "process alive but recent crash/disconnect in logcat"
        return True, "process + activity/window ok"

    # Process alive but no activity record found.
    # On many devices dumpsys is noisy or restricted – do NOT treat this as dead.
    # Only mark bad if logcat also shows a problem.
    if root and _recent_logcat_bad(package, root=True):
        return False, "no clear activity + bad logcat"

    # Process alive → treat as healthy (prevents false positives with floating windows)
    return True, "process alive (activity check inconclusive)"
