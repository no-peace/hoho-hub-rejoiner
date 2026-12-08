"""Conservative process-health detection for Termux/Python mode.

Python mode cannot inspect Roblox's rendered UI. A live process is therefore
reported as process-alive, not as proof that a server session is connected.
Use the Accessibility APK for text/button-level disconnect detection.
"""

from __future__ import annotations

import re
from typing import Tuple

from .utils import is_package_running

PACKAGE_RE = re.compile(r"^[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)+$")


def check_health(package: str, root: bool = False) -> Tuple[bool, str]:
    """Return whether the Android process exists, with an explicit limitation."""
    if not PACKAGE_RE.fullmatch(package):
        return False, "invalid Android package name"
    if not is_package_running(package, root=root):
        return False, "process not running"
    return True, "process alive; Roblox session/UI cannot be verified in Python mode"
