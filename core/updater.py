"""
GitHub update checker – always asks before updating.
"""

from __future__ import annotations

from pathlib import Path
from typing import Optional

try:
    import requests
except ImportError:
    requests = None  # type: ignore

DEFAULT_REPO = "no-peace/hoho-hub-rejoiner"


def get_local_version(root: Path) -> str:
    try:
        return (root / "VERSION").read_text(encoding="utf-8").strip()
    except Exception:
        return "0.0.0"


def fetch_latest(repo: str = DEFAULT_REPO) -> Optional[dict]:
    if requests is None:
        print("[Updater] Install requests: pip install requests")
        return None
    # Prefer releases
    try:
        r = requests.get(f"https://api.github.com/repos/{repo}/releases/latest", timeout=8)
        if r.status_code == 200:
            return r.json()
    except Exception:
        pass
    # Fallback: VERSION file on main
    try:
        r = requests.get(f"https://raw.githubusercontent.com/{repo}/main/VERSION", timeout=6)
        if r.status_code == 200:
            return {"tag_name": r.text.strip(), "body": "(no formal release notes)", "_fallback": True}
    except Exception as e:
        print(f"[Updater] Check failed: {e}")
    return None


def _parts(v: str):
    try:
        return [int(x) for x in v.replace("v", "").split(".")]
    except Exception:
        return [0]


def is_newer(remote: str, local: str) -> bool:
    r, l = _parts(remote), _parts(local)
    while len(r) < len(l):
        r.append(0)
    while len(l) < len(r):
        l.append(0)
    return r > l


def check_for_update(root: Path, repo: str = DEFAULT_REPO) -> Optional[dict]:
    local = get_local_version(root)
    print(f"[Updater] Local  : {local}")
    data = fetch_latest(repo)
    if not data:
        return None
    remote = str(data.get("tag_name", "")).lstrip("v")
    print(f"[Updater] Remote : {remote}")
    if is_newer(remote, local):
        return {"local": local, "remote": remote, "notes": data.get("body") or "", "raw": data}
    return None


def prompt_and_update(root: Path, repo: str = DEFAULT_REPO) -> None:
    info = check_for_update(root, repo)
    if not info:
        print("[Updater] Already up to date (or could not check).")
        return

    print()
    print("=" * 50)
    print(f"  New version: {info['remote']}  (you have {info['local']})")
    print("=" * 50)
    notes = (info.get("notes") or "").strip()
    if notes:
        print(notes[:900] + ("..." if len(notes) > 900 else ""))
        print()
    ans = input("Update now? [y/N]: ").strip().lower()
    if ans != "y":
        print("[Updater] Skipped.")
        return

    print()
    print("[Updater] Auto file replacement is still simple.")
    print("Recommended way right now:")
    print(f"  cd {root}")
    print("  git pull")
    print()
    print("Or re-clone:")
    print(f"  git clone https://github.com/{repo}.git")
