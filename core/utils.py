"""
Small shared helpers.
"""

from __future__ import annotations

import os
import random
import subprocess
import time
from pathlib import Path
from typing import Optional


def run_cmd(cmd: list[str], timeout: float = 8.0, root: bool = False) -> tuple[int, str, str]:
    """Run a command. If root=True, prefix with su -c (simple version)."""
    try:
        if root:
            # Join for su -c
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
    """Cheap check whether a package has a process."""
    # pidof is common on Android
    code, out, _ = run_cmd(["pidof", package], timeout=3.0)
    if code == 0 and out.strip():
        return True
    # Fallback
    code, out, _ = run_cmd(["ps", "-A"], timeout=4.0)
    if code == 0 and package in out:
        return True
    return False


def force_stop(package: str, root: bool = False) -> bool:
    if not root:
        return False
    code, _, _ = run_cmd(["am", "force-stop", package], root=True, timeout=6.0)
    return code == 0


def launch_deeplink(url: str, package: Optional[str] = None) -> bool:
    """Launch a roblox:// or https:// deep link."""
    cmd = ["am", "start", "-a", "android.intent.action.VIEW", "-d", url]
    if package:
        cmd.extend(["-p", package])
    code, _, err = run_cmd(cmd, timeout=6.0)
    return code == 0


def random_delay(min_s: float = 0.8, max_s: float = 2.2) -> None:
    time.sleep(random.uniform(min_s, max_s))


def build_deeplink(
    place_id: str = "",
    access_code: str = "",
    job_id: str = "",
    private_link: str = "",
) -> str:
    if private_link:
        return private_link.strip()
    if not place_id:
        raise ValueError("place_id or private_link required")
    base = f"roblox://experiences/start?placeId={place_id}"
    if access_code:
        base += f"&accessCode={access_code}"
    if job_id:
        base += f"&gameInstanceId={job_id}"
    return base
