"""Android process helpers, safe shell execution, and Roblox link building."""

from __future__ import annotations

import random
import re
import shlex
import subprocess
import time
from typing import List, Optional, Tuple
from urllib.parse import parse_qs, urlencode, urlsplit

PACKAGE_RE = re.compile(r"^[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)+$")
PLACE_RE = re.compile(r"^[0-9]{1,20}$")
JOB_RE = re.compile(r"^[A-Za-z0-9_-]{1,128}$")
ROBLOX_PARAMS = {"placeId", "accessCode", "gameInstanceId", "linkCode", "userId", "launchData"}


def _valid_roblox_uri(value: str) -> bool:
    if not value.startswith("roblox://"):
        return False
    payload = value[len("roblox://"):]
    if payload.startswith("experiences/start?"):
        payload = payload.split("?", 1)[1]
    try:
        params = parse_qs(payload, keep_blank_values=True)
    except ValueError:
        return False
    place_ids = params.get("placeId", [])
    return (
        bool(place_ids)
        and bool(PLACE_RE.fullmatch(place_ids[0]))
        and set(params).issubset(ROBLOX_PARAMS)
    )


def run_cmd(cmd: List[str], timeout: float = 8.0, root: bool = False) -> Tuple[int, str, str]:
    """Run a command without a local shell; quote only the su -c boundary."""
    if not cmd or not all(isinstance(arg, str) for arg in cmd):
        return 1, "", "invalid command"
    if timeout <= 0:
        return 1, "", "timeout must be positive"
    try:
        full = ["su", "-c", shlex.join(cmd)] if root else cmd
        result = subprocess.run(
            full, capture_output=True, text=True, timeout=timeout,
            check=False, errors="replace",
        )
        return result.returncode, (result.stdout or "").strip(), (result.stderr or "").strip()
    except subprocess.TimeoutExpired:
        return 124, "", f"command timed out after {timeout:g}s"
    except FileNotFoundError as exc:
        return 127, "", str(exc)
    except (OSError, ValueError) as exc:
        return 1, "", str(exc)


def _valid_package(package: str) -> bool:
    return bool(PACKAGE_RE.fullmatch(package))


def is_package_running(package: str, root: bool = False) -> bool:
    if not _valid_package(package):
        return False

    code, out, _ = run_cmd(["pidof", package], timeout=3.0, root=root)
    if code == 0 and out.strip():
        return True

    # Android variants differ in ps syntax and output columns.
    for command in (["ps", "-A", "-o", "NAME="], ["ps", "-A"]):
        code, out, _ = run_cmd(command, timeout=4.0, root=root)
        if code != 0 or not out:
            continue
        for line in out.splitlines():
            columns = line.strip().split()
            if package in columns or any(col.endswith("/" + package) for col in columns):
                return True
    return False


def force_stop(package: str, root: bool = False) -> bool:
    if not _valid_package(package):
        return False
    if root:
        code, _, _ = run_cmd(["am", "force-stop", package], root=True, timeout=8.0)
    else:
        # Ordinary Android apps cannot force-stop another package. Do not
        # send HOME: it only backgrounds the app and may disrupt the user.
        return False
    return code == 0


def launch_deeplink(url: str, package: Optional[str] = None) -> bool:
    """Ask Android to resolve a validated Roblox link; success means launch accepted, not joined."""
    try:
        parsed = urlsplit(url)
    except ValueError:
        return False
    if parsed.scheme == "roblox":
        if not _valid_roblox_uri(url):
            return False
    elif parsed.scheme == "https":
        try:
            if parsed.username is not None or parsed.password is not None or parsed.port not in (None, 443):
                return False
        except ValueError:
            return False
        host = (parsed.hostname or "").lower()
        if host != "roblox.com" and not host.endswith(".roblox.com"):
            return False
    else:
        return False

    cmd = ["am", "start", "-a", "android.intent.action.VIEW", "-d", url]
    if package:
        if not _valid_package(package):
            return False
        code, out, err = run_cmd(cmd + ["-p", package], timeout=10.0)
        if code == 0 and "error" not in (out + err).lower():
            return True
    code, out, err = run_cmd(cmd, timeout=10.0)
    return code == 0 and "error" not in (out + err).lower()


def random_delay(min_s: float = 0.8, max_s: float = 2.2) -> None:
    if min_s < 0 or max_s < min_s:
        raise ValueError("invalid delay range")
    time.sleep(random.uniform(min_s, max_s))


def build_deeplink(
    place_id: str = "",
    access_code: str = "",
    job_id: str = "",
    private_link: str = "",
) -> str:
    """Build the legacy direct-to-app URI; Roblox currently recommends share links."""
    if private_link and private_link.strip():
        value = private_link.strip()
        parsed = urlsplit(value)
        if parsed.scheme == "roblox":
            if not _valid_roblox_uri(value):
                raise ValueError("unsupported Roblox deep-link format")
        elif parsed.scheme == "https":
            if parsed.username is not None or parsed.password is not None or parsed.port not in (None, 443):
                raise ValueError("private_link must not contain URL credentials or a nonstandard port")
            host = (parsed.hostname or "").lower()
            if host != "roblox.com" and not host.endswith(".roblox.com"):
                raise ValueError("private_link must point to a Roblox domain")
        else:
            raise ValueError("private_link must be an HTTPS Roblox URL or roblox:// URL")
        return value

    place_id = str(place_id).strip()
    access_code = str(access_code).strip()
    job_id = str(job_id).strip()
    if not PLACE_RE.fullmatch(place_id):
        raise ValueError("a numeric place_id is required")
    if access_code and (len(access_code) > 256 or any(ord(c) < 32 for c in access_code)):
        raise ValueError("invalid access_code")
    if job_id and not JOB_RE.fullmatch(job_id):
        raise ValueError("invalid job_id")

    params = {"placeId": place_id}
    if access_code:
        params["accessCode"] = access_code
    if job_id:
        params["gameInstanceId"] = job_id
    return "roblox://" + urlencode(params)


def safe_clear_screen() -> None:
    """Clear terminal using ANSI without spawning a subprocess."""
    print("\033[2J\033[H", end="", flush=True)
