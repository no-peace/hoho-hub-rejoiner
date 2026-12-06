"""
GitHub update checker.
Checks the official repo for newer versions and asks the user before updating.
"""

from pathlib import Path
import json

# Will be filled with real logic later
REPO = "no-peace/hoho-hub-rejoiner"

def get_local_version(root: Path) -> str:
    version_file = root / "VERSION"
    try:
        return version_file.read_text().strip()
    except Exception:
        return "0.0.0"

def check_for_update(root: Path) -> dict | None:
    """
    Returns dict with remote version info if newer version exists, else None.
    Currently a stub.
    """
    local = get_local_version(root)
    print(f"[Updater] Local version: {local}")
    print("[Updater] Full GitHub check not implemented yet.")
    return None

def prompt_and_update(root: Path):
    info = check_for_update(root)
    if not info:
        print("[Updater] You are on the latest version (or check failed).")
        return
    # TODO: ask user y/N and download
