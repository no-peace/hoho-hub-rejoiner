"""Optional anti-AFK input, guarded by foreground-app and display checks.

This remains disabled by default. Enabling it can interact with the game UI.
"""

from __future__ import annotations

import random
import re
import time
from typing import Optional, Sequence

from .utils import run_cmd


def _foreground_package(root: bool = False) -> str:
    code, out, _ = run_cmd(["dumpsys", "window", "windows"], timeout=4.0, root=root)
    if code != 0:
        return ""
    for line in out.splitlines():
        if "mCurrentFocus" in line or "mFocusedApp" in line:
            match = re.search(r"([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)+)/", line)
            if match:
                return match.group(1)
    return ""


def _display_size(root: bool = False) -> tuple[int, int]:
    code, out, _ = run_cmd(["wm", "size"], timeout=3.0, root=root)
    if code == 0:
        matches = re.findall(r"(?:Physical|Override) size:\s*(\d+)x(\d+)", out)
        if matches:
            return int(matches[-1][0]), int(matches[-1][1])
    return 0, 0


def light_tap(package: Optional[str] = None, has_root: bool = False) -> bool:
    """Send a small tap only when the configured target app is foreground."""
    if not has_root or not package or _foreground_package(root=True) != package:
        return False
    width, height = _display_size(root=True)
    if width <= 0 or height <= 0:
        return False
    # Keep the tap near the lower-middle area, scaled to the actual display.
    x = int(width * 0.50) + random.randint(-max(1, width // 40), max(1, width // 40))
    y = int(height * 0.78) + random.randint(-max(1, height // 50), max(1, height // 50))
    code, _, _ = run_cmd(["input", "tap", str(x), str(y)], timeout=3.0, root=True)
    return code == 0


def maybe_antiafk(
    enabled: bool,
    last_action: float,
    interval_sec: float = 260.0,
    packages: Optional[Sequence[str]] = None,
    has_root: bool = False,
) -> float:
    """Return a monotonic timestamp, updated only when a tap actually succeeds."""
    if not enabled or not packages or not has_root:
        return last_action
    now = time.monotonic()
    if now - last_action < interval_sec:
        return last_action
    foreground = _foreground_package(root=True)
    if foreground not in packages:
        return last_action
    return now if light_tap(foreground, has_root=True) else last_action
