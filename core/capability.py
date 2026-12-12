"""
Platform and privilege capability detection.

The Python monitor is an Android/Termux implementation. Root is optional:
a root grant is reported only after a successful su command, never inferred
from the presence of an su binary.
"""

from __future__ import annotations

import os
import platform
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path
from typing import Optional, Tuple


@dataclass
class Capabilities:
    platform_name: str = os.name
    is_android: bool = False
    has_root: bool = False
    root_method: str = ""
    android_version: Optional[str] = None
    android_sdk: Optional[int] = None
    is_termux: bool = False
    can_force_stop: bool = False
    can_logcat: bool = False
    notes: list[str] = field(default_factory=list)

    def summary(self) -> str:
        if self.has_root:
            root_label = f"GRANTED ({self.root_method})"
        elif self.is_android:
            root_label = "NOT AVAILABLE to this process"
        else:
            root_label = "not applicable (not Android)"

        lines = [
            f"Platform        : {self.platform_name}",
            f"Android         : {'YES' if self.is_android else 'NO'}"
            + (f" {self.android_version or ''} (SDK {self.android_sdk or '?'})" if self.is_android else ""),
            f"Termux          : {'YES' if self.is_termux else 'NO'}",
            f"Root access     : {root_label}",
            f"Force-stop      : {'YES' if self.can_force_stop else 'NO'}",
            f"Logcat access   : {'YES' if self.can_logcat else 'NO'}",
        ]
        if self.notes:
            lines.append("Notes:")
            lines.extend(f"  - {note}" for note in self.notes)
        return "\n".join(lines)


def _run(cmd: list[str], timeout: float = 4.0) -> Tuple[int, str, str]:
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return p.returncode, (p.stdout or "").strip(), (p.stderr or "").strip()
    except Exception as exc:
        return 1, "", str(exc)


def _android_markers_present() -> bool:
    prefix = os.environ.get("PREFIX", "")
    return bool(
        os.environ.get("ANDROID_ROOT")
        or os.environ.get("ANDROID_DATA")
        or os.environ.get("TERMUX_VERSION")
        or "com.termux" in prefix
    )


def detect_android() -> Tuple[Optional[str], Optional[int]]:
    if not _android_markers_present() and not shutil.which("getprop"):
        return None, None

    code, version_out, _ = _run(["getprop", "ro.build.version.release"], timeout=2.0)
    code2, sdk_out, _ = _run(["getprop", "ro.build.version.sdk"], timeout=2.0)
    version = version_out if code == 0 and version_out else None
    sdk = int(sdk_out) if code2 == 0 and sdk_out.isdigit() else None
    return version, sdk


def detect_root(is_android: Optional[bool] = None) -> Tuple[bool, str]:
    if is_android is None:
        version, sdk = detect_android()
        is_android = bool(version or sdk or _android_markers_present())
    if not is_android or not shutil.which("su"):
        return False, ""

    # The root manager may display a first-use approval prompt.
    code, out, _ = _run(["su", "-c", "id"], timeout=15.0)
    if code == 0 and "uid=0" in out:
        return True, "su"
    return False, ""


def detect_termux() -> bool:
    prefix = os.environ.get("PREFIX", "")
    if "com.termux" in prefix or os.environ.get("TERMUX_VERSION"):
        return True
    return Path("/data/data/com.termux").exists()


def detect_capabilities() -> Capabilities:
    version, sdk = detect_android()
    is_android = bool(version or sdk or _android_markers_present())
    caps = Capabilities(
        platform_name="Android / Termux" if detect_termux() else platform.system(),
        is_android=is_android,
        android_version=version,
        android_sdk=sdk,
        is_termux=detect_termux(),
    )
    caps.has_root, caps.root_method = detect_root(is_android)
    caps.can_force_stop = is_android and caps.has_root
    caps.can_logcat = is_android and caps.has_root

    if not is_android:
        caps.notes.append(
            "Python mode controls Android app packages and requires Android/Termux. "
            "Windows, macOS, and desktop Linux are not supported targets."
        )
    else:
        if caps.is_termux:
            if caps.android_sdk and caps.android_sdk >= 31:
                caps.notes.append(
                    "Android 12+: review Developer options and your device's background-process restrictions."
                )
            caps.notes.append("Set Termux battery usage to Unrestricted if monitoring is stopped in the background.")
            caps.notes.append("Optional: run termux-wake-lock while monitoring.")
        if not caps.has_root:
            caps.notes.append(
                "Root is optional. Without a granted root shell, this mode cannot force-stop Roblox."
            )

    return caps
