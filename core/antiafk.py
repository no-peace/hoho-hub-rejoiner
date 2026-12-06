"""
Optional very lightweight anti-AFK.
Disabled by default. Only sends tiny input if enabled.
"""

from __future__ import annotations

import random
import time
from typing import Optional

from .utils import run_cmd


def light_tap(package: Optional[str] = None) -> bool:
    """
    Extremely light anti-AFK: one tiny tap near the center.
    Uses input tap. Only call if user explicitly enabled anti_afk.
    """
    # Random small offset so it is not perfectly robotic
    x = 500 + random.randint(-40, 40)
    y = 900 + random.randint(-40, 40)
    code, _, _ = run_cmd(["input", "tap", str(x), str(y)], timeout=3.0)
    return code == 0


def maybe_antiafk(enabled: bool, last_action: float, interval_sec: float = 260.0) -> float:
    """
    Returns updated last_action timestamp.
    """
    if not enabled:
        return last_action
    now = time.time()
    if now - last_action < interval_sec:
        return last_action
    light_tap()
    return now
