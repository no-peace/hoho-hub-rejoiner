"""
Capability detection: root, Android version, Termux, etc.
Works for physical devices, emulators, and cloud phones (rooted or not).
"""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path
from typing import Optional, Tuple


@dataclass
class Capabilities:
    has_root: bool = False
    root_method: str = ""
    android_version: Optional[str] = None
    android_sdk: Optional[int] = None
    is_termux: bool = False
    can_force_stop: bool = False
    can_logcat: bool = False
    notes: list[str] = field(default_factory=list)

    def summary(self) -> str:
        lines = [
            f"Root            : {'YES (' + self.root_method + ')' if self.has_root else 'NO'}",
            f"Android        : {self.android_version or 'unknown'} (SDK {self.android_sdk or '?'})",
            f"Termux         : {'YES' if self.is_termux else 'NO'}",
            f"Force-stop     : {'YES' if self.can_force_stop else 'limited (non-root)'}",
            f"Logcat access  : {'YES' if self.can_logcat else 'NO'}",
        ]
        if self.notes:
            lines.append("Notes:")
            for n in self.notes:
                lines.append(f"  • {n}")
        return "\n".join(lines)


def _run(cmd: list[str], timeout: float = 4.0) -> Tuple[int, str, str]:
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return p.returncode, (p.stdout or "").strip(), (p.stderr or "").strip()
    except Exception as e:
        return 1, "", str(e)


def detect_root() -> Tuple[bool, str]:
    if shutil.which("su"):
        code, out, _ = _run(["su", "-c", "id"])
        if code == 0 and "uid=0" in out:
            return True, "su"
    return False, ""


def detect_android() -> Tuple[Optional[str], Optional[int]]:
    code, out, _ = _run(["getprop", "ro.build.version.release"])
    version = out if code == 0 and out else None
    code2, out2, _ = _run(["getprop", "ro.build.version.sdk"])
    sdk = int(out2) if code2 == 0 and out2.isdigit() else None
    return version, sdk


def detect_termux() -> bool:
    prefix = os.environ.get("PREFIX", "")
    if "com.termux" in prefix or os.environ.get("TERMUX_VERSION"):
        return True
    return Path("/data/data/com.termux").exists()


def detect_capabilities() -> Capabilities:
    caps = Capabilities()
    caps.has_root, caps.root_method = detect_root()
    caps.android_version, caps.android_sdk = detect_android()
    caps.is_termux = detect_termux()

    caps.can_force_stop = caps.has_root
    caps.can_logcat = caps.has_root

    if caps.is_termux:
        if caps.android_sdk and caps.android_sdk >= 31:
            caps.notes.append(
                "Android 12+: Enable 'Disable child process restrictions' in Developer options"
            )
        caps.notes.append("WARNING: Set Termux battery usage to Unrestricted (recommended)")
        caps.notes.append("Run: termux-wake-lock")

    if not caps.has_root:
        caps.notes.append("Root recommended for force-stop + cleaner rejoins (still works without)")

    return caps
