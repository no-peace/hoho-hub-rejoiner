"""
Capability detection: root, Android version, Termux environment, etc.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass, field
from typing import Optional


@dataclass
class Capabilities:
    has_root: bool = False
    root_method: str = ""          # "su" | "" 
    android_version: Optional[str] = None
    android_sdk: Optional[int] = None
    is_termux: bool = False
    termux_bin: Optional[str] = None
    can_force_stop: bool = False
    can_logcat: bool = False
    notes: list[str] = field(default_factory=list)

    def summary(self) -> str:
        lines = [
            f"Root            : {'YES (' + self.root_method + ')' if self.has_root else 'NO'}",
            f"Android        : {self.android_version or 'unknown'} (SDK {self.android_sdk or '?'})",
            f"Termux         : {'YES' if self.is_termux else 'NO'}",
            f"Force-stop     : {'YES' if self.can_force_stop else 'limited / non-root'}",
            f"Logcat access  : {'YES' if self.can_logcat else 'NO'}",
        ]
        if self.notes:
            lines.append("Notes:")
            for n in self.notes:
                lines.append(f"  - {n}")
        return "\n".join(lines)


def _run(cmd: list[str], timeout: float = 4.0) -> tuple[int, str, str]:
    try:
        p = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
            env={**os.environ, "PATH": os.environ.get("PATH", "")},
        )
        return p.returncode, (p.stdout or "").strip(), (p.stderr or "").strip()
    except Exception as e:
        return 1, "", str(e)


def detect_root() -> tuple[bool, str]:
    # Prefer su
    if shutil.which("su"):
        code, out, err = _run(["su", "-c", "id"])
        if code == 0 and "uid=0" in out:
            return True, "su"
    return False, ""


def detect_android() -> tuple[Optional[str], Optional[int]]:
    # getprop
    code, out, _ = _run(["getprop", "ro.build.version.release"])
    version = out if code == 0 and out else None

    code2, out2, _ = _run(["getprop", "ro.build.version.sdk"])
    sdk = None
    if code2 == 0 and out2.isdigit():
        sdk = int(out2)
    return version, sdk


def detect_termux() -> tuple[bool, Optional[str]]:
    prefix = os.environ.get("PREFIX", "")
    if "com.termux" in prefix or os.environ.get("TERMUX_VERSION"):
        return True, prefix
    # Fallback check
    if Path("/data/data/com.termux").exists():
        return True, None
    return False, None


def detect_capabilities() -> Capabilities:
    caps = Capabilities()

    caps.has_root, caps.root_method = detect_root()
    caps.android_version, caps.android_sdk = detect_android()
    caps.is_termux, caps.termux_bin = detect_termux()

    # Force-stop capability
    if caps.has_root:
        caps.can_force_stop = True
    else:
        # Non-root can still launch Intents, but force-stop is limited
        caps.can_force_stop = False
        caps.notes.append("Non-root: force-stop not available. Will use Intent rejoin only.")

    # Logcat
    if caps.has_root:
        caps.can_logcat = True
    else:
        # Some devices allow limited logcat without root, but we treat it as no for reliability
        caps.can_logcat = False

    # Termux survival notes
    if caps.is_termux:
        if caps.android_sdk and caps.android_sdk >= 31:
            caps.notes.append(
                "Android 12+: Make sure 'Disable child process restrictions' is ON "
                "(Developer options) and Termux battery is Unrestricted."
            )
        caps.notes.append("Run: termux-wake-lock  (recommended)")

    if not caps.has_root:
        caps.notes.append("Root is recommended for best reliability (force-stop + cleaner rejoin).")

    return caps
