"""
GitHub update checker.
Checks the official repo for newer versions and asks the user before updating.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Optional

try:
    import requests
except ImportError:
    requests = None  # type: ignore

DEFAULT_REPO = "no-peace/hoho-hub-rejoiner"


def get_local_version(root: Path) -> str:
    version_file = root / "VERSION"
    try:
        return version_file.read_text(encoding="utf-8").strip()
    except Exception:
        return "0.0.0"


def fetch_latest_release(repo: str = DEFAULT_REPO) -> Optional[dict]:
    if requests is None:
        print("[Updater] 'requests' not installed. Run: pip install requests")
        return None
    url = f"https://api.github.com/repos/{repo}/releases/latest"
    try:
        r = requests.get(url, timeout=8)
        if r.status_code == 404:
            # No releases yet – fall back to VERSION file on main
            return _fallback_version_from_main(repo)
        r.raise_for_status()
        return r.json()
    except Exception as e:
        print(f"[Updater] Could not check GitHub: {e}")
        return None


def _fallback_version_from_main(repo: str) -> Optional[dict]:
    """When no GitHub Release exists yet, read VERSION from main branch."""
    if requests is None:
        return None
    url = f"https://raw.githubusercontent.com/{repo}/main/VERSION"
    try:
        r = requests.get(url, timeout=6)
        if r.status_code == 200:
            remote = r.text.strip()
            return {"tag_name": remote, "body": "(no formal release notes yet)", "_fallback": True}
    except Exception:
        pass
    return None


def check_for_update(root: Path, repo: str = DEFAULT_REPO) -> Optional[dict]:
    local = get_local_version(root)
    print(f"[Updater] Local version : {local}")
    data = fetch_latest_release(repo)
    if not data:
        return None

    remote = data.get("tag_name", "").lstrip("v")
    print(f"[Updater] Remote version: {remote}")

    if _is_newer(remote, local):
        return {
            "local": local,
            "remote": remote,
            "notes": data.get("body") or "",
            "raw": data,
        }
    return None


def _is_newer(remote: str, local: str) -> bool:
    def parts(v: str):
        try:
            return [int(x) for x in v.split(".")]
        except Exception:
            return [0]

    r, l = parts(remote), parts(local)
    # pad
    while len(r) < len(l):
        r.append(0)
    while len(l) < len(r):
        l.append(0)
    return r > l


def prompt_and_update(root: Path, repo: str = DEFAULT_REPO) -> None:
    info = check_for_update(root, repo)
    if not info:
        print("[Updater] You appear to be on the latest version (or check failed).")
        return

    print()
    print("=" * 50)
    print(f"  New version available: {info['remote']}  (you have {info['local']})")
    print("=" * 50)
    notes = (info.get("notes") or "").strip()
    if notes:
        print("Release notes:")
        print(notes[:800] + ("..." if len(notes) > 800 else ""))
        print()
    answer = input("Update now? [y/N]: ").strip().lower()
    if answer != "y":
        print("[Updater] Skipped. You can run 'python main.py update' later.")
        return

    print("[Updater] Automatic download/replace is not fully implemented yet.")
    print("          For now, please pull the latest from GitHub manually:")
    print(f"          git pull  (or re-clone https://github.com/{repo})")
    print("          Full auto-update will be added soon.")
