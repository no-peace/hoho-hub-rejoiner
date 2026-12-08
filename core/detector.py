"""
Multi-signal detection for Roblox package health.
Avoids false positives by combining process, activity/window, and optional logcat.
Floating / freeform windows count as healthy when the process is alive.
"""

from __future__ import annotations

import re
from typing import Tuple

from .utils import run_cmd, is_package_running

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

BAD_RE = re.compile("|".join(BAD_KEYWORDS), re.IGNORECASE)


def _dumpsys_activity() -> str:
    code, out, _ = run_cmd(["dumpsys", "activity", "activities"], timeout=5.0)
    if code != 0 or not out:
        code, out, _ = run_cmd(["dumpsys", "activity"], timeout=5.0)
    return out or ""


def _package_visible(package: str) -> bool:
    out = _dumpsys_activity()
    if not out:
        return False
    return package in out


def _recent_logcat_bad(package: str, root: bool) -> bool:
    """Only used when activity visibility is unclear — reduces stale-log false positives."""
    if not root:
        return False
    try:
        # Smaller window = less stale noise
        code, out, _ = run_cmd(["logcat", "-d", "-t", "80"], timeout=4.0, root=True)
        if code != 0 or not out:
            return False
        for line in out.splitlines()[-60:]:
            low = line.lower()
            if package in line and BAD_RE.search(line):
                return True
            if BAD_RE.search(line) and ("roblox" in low or "com.roblox" in low):
                return True
        return False
    except Exception:
        return False


def check_health(package: str, root: bool = False) -> Tuple[bool, str]:
    """
    Returns (is_healthy, reason).

    Unhealthy only when process is gone or strong evidence exists.
    Process alive + floating window = healthy.
    Logcat is NEVER used alone to kill a clearly visible process.
    """
    running = is_package_running(package, root=root)
    if not running:
        return False, "process not running"

    visible = _package_visible(package)
    if visible:
        # Process + window present → healthy (ignore stale logcat)
        return True, "process + activity/window ok"

    # Activity unclear (restricted dumpsys / floating edge cases)
    if root and _recent_logcat_bad(package, root=True):
        return False, "no clear activity + bad logcat"

    return True, "process alive (activity check inconclusive)"
