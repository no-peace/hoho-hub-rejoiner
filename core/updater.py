"""Safe, read-only update discovery. Installation is handled by main.py."""

from __future__ import annotations

import re
from pathlib import Path
from typing import Optional

try:
    import requests
except ImportError:
    requests = None  # type: ignore

DEFAULT_REPO = "no-peace/hoho-hub-rejoiner"
REPO_RE = re.compile(r"^[A-Za-z0-9_.-]{1,100}/[A-Za-z0-9_.-]{1,100}$")
VERSION_RE = re.compile(r"^v?(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z.-]+))?$")


def get_local_version(root: Path) -> str:
    try:
        value = (root / "VERSION").read_text(encoding="utf-8").strip()
        return value if VERSION_RE.fullmatch(value) else "0.0.0"
    except OSError:
        return "0.0.0"


def fetch_latest(repo: str = DEFAULT_REPO) -> Optional[dict]:
    if requests is None:
        print("[Updater] Install requests: pip install requests")
        return None
    if not REPO_RE.fullmatch(repo):
        print("[Updater] Invalid repository setting; expected owner/repository.")
        return None

    headers = {"Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28"}
    try:
        response = requests.get(
            f"https://api.github.com/repos/{repo}/releases/latest",
            headers=headers, timeout=(4, 8),
        )
        if response.status_code == 200:
            data = response.json()
            if isinstance(data, dict) and VERSION_RE.fullmatch(str(data.get("tag_name", ""))):
                return data
        elif response.status_code not in (404, 403):
            response.raise_for_status()
    except (requests.RequestException, ValueError, TypeError) as exc:
        print(f"[Updater] Release check unavailable: {exc}")

    # Repositories without published releases retain the VERSION fallback.
    try:
        response = requests.get(
            f"https://raw.githubusercontent.com/{repo}/main/VERSION",
            timeout=(4, 8),
        )
        response.raise_for_status()
        version = response.text.strip()
        if VERSION_RE.fullmatch(version):
            return {"tag_name": version, "body": "", "_fallback": True}
    except (requests.RequestException, ValueError) as exc:
        print(f"[Updater] Version check failed: {exc}")
    return None


def _version_key(value: str) -> tuple:
    match = VERSION_RE.fullmatch(value.strip())
    if not match:
        raise ValueError(f"Invalid semantic version: {value!r}")
    major, minor, patch = (int(match.group(i)) for i in (1, 2, 3))
    prerelease = match.group(4)
    if prerelease is None:
        precedence = (1, ())
    else:
        identifiers = []
        for item in prerelease.split("."):
            if item.isdigit():
                if len(item) > 1 and item.startswith("0"):
                    raise ValueError(f"Invalid numeric prerelease identifier: {item!r}")
                identifiers.append((0, int(item)))
            else:
                identifiers.append((1, item))
        # SemVer: numeric identifiers sort before text; a stable version
        # sorts after every prerelease of the same major/minor/patch.
        precedence = (0, tuple(identifiers))
    return major, minor, patch, precedence


def is_newer(remote: str, local: str) -> bool:
    try:
        return _version_key(remote.lstrip("v")) > _version_key(local.lstrip("v"))
    except ValueError:
        return False


def check_for_update(root: Path, repo: str = DEFAULT_REPO) -> Optional[dict]:
    local = get_local_version(root)
    print(f"[Updater] Local  : {local}")
    data = fetch_latest(repo)
    if not data:
        return None
    remote = str(data.get("tag_name", "")).lstrip("v")
    print(f"[Updater] Remote : {remote}")
    if is_newer(remote, local):
        return {
            "local": local,
            "remote": remote,
            "notes": data.get("body") or "",
            "url": data.get("html_url") or "",
            "raw": data,
        }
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
    if info.get("url"):
        print(f"Release: {info['url']}")
    ans = input("Update now? [y/N]: ").strip().lower()
    if ans != "y":
        print("[Updater] Skipped.")
        return

    print()
    print("Run: python main.py install")
    print("The installer downloads a consistent source snapshot and stages it before replacing files.")
