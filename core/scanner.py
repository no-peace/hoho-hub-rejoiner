"""
Package scanner for Roblox + common clones / executors.
"""

from __future__ import annotations

import subprocess
from typing import List

KNOWN = [
    "com.roblox.client",
    "com.roblox.client.v2beta1",
]


def list_installed_packages() -> List[str]:
    try:
        p = subprocess.run(
            ["pm", "list", "packages"],
            capture_output=True,
            text=True,
            timeout=12,
        )
        if p.returncode != 0:
            return []
        pkgs = []
        for line in (p.stdout or "").splitlines():
            line = line.strip()
            if line.startswith("package:"):
                pkgs.append(line[len("package:"):].strip())
        return pkgs
    except Exception:
        return []


def find_roblox_packages() -> List[str]:
    installed = set(list_installed_packages())
    found: List[str] = []
    for pkg in KNOWN:
        if pkg in installed:
            found.append(pkg)
    for pkg in sorted(installed):
        low = pkg.lower()
        if "roblox" in low and pkg not in found:
            found.append(pkg)
        # Avoid guessing from generic executor names (for example "delta"
        # or "codex"): unrelated apps can share those names. Add custom
        # package identifiers manually in config.json.
    return found
