"""
Simple package scanner for Roblox + common clones / executors.
"""

from __future__ import annotations

import subprocess
from typing import List

# Common known packages
KNOWN = [
    "com.roblox.client",
    "com.roblox.client.v2beta1",
    # Add more common clone / delta style packages as we discover them
]


def list_installed_packages() -> List[str]:
    try:
        p = subprocess.run(
            ["pm", "list", "packages"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if p.returncode != 0:
            return []
        pkgs = []
        for line in (p.stdout or "").splitlines():
            line = line.strip()
            if line.startswith("package:"):
                pkgs.append(line[len("package:"):])
        return pkgs
    except Exception:
        return []


def find_roblox_packages() -> List[str]:
    installed = set(list_installed_packages())
    found = []
    for pkg in KNOWN:
        if pkg in installed:
            found.append(pkg)
    # Also catch anything with 'roblox' in the name
    for pkg in installed:
        if "roblox" in pkg.lower() and pkg not in found:
            found.append(pkg)
    return found
