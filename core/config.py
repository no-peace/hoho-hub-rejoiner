"""Strict, non-mutating configuration loading and validation."""

from __future__ import annotations

import json
import os
import re
import tempfile
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, urlsplit

ROOT = Path(__file__).parent.parent.resolve()
CONFIG_PATH = ROOT / "config.json"
EXAMPLE_PATH = ROOT / "config.example.json"

DEFAULT_GLOBAL: dict[str, Any] = {
    "webhook_url": "",
    "strictness": "balanced",
    "healthy_poll_sec": 1.5,
    "suspect_poll_sec": 0.6,
    "loading_timeout_sec": 90,
    "rejoin_cooldown_sec": 12,
    "max_backoff_sec": 3600,
    "max_concurrent_rejoins": 1,
    "max_consecutive_fails": 5,
    "fail_backoff_multiplier": 1.6,
    "anti_afk": False,
    "webhook_summary_sec": 1800,
    "webhook_min_interval_sec": 4.0,
    "github_repo": "no-peace/hoho-hub-rejoiner",
    "check_update_on_start": True,
}

PACKAGE_RE = re.compile(r"^[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)+$")
ID_RE = re.compile(r"^[0-9]{1,20}$")
JOB_RE = re.compile(r"^[A-Za-z0-9_-]{1,128}$")
REPO_RE = re.compile(r"^[A-Za-z0-9_.-]{1,100}/[A-Za-z0-9_.-]{1,100}$")
GLOBAL_NUMBERS = {
    "healthy_poll_sec": (0.2, 3600.0),
    "suspect_poll_sec": (0.2, 3600.0),
    "loading_timeout_sec": (5.0, 3600.0),
    "rejoin_cooldown_sec": (1.0, 86400.0),
    "max_backoff_sec": (30.0, 86400.0),
    "webhook_summary_sec": (0.0, 31_536_000.0),
    "webhook_min_interval_sec": (1.0, 3600.0),
    "fail_backoff_multiplier": (1.0, 10.0),
}
GLOBAL_INTEGERS = {
    "max_concurrent_rejoins": (1, 10),
    "max_consecutive_fails": (1, 100),
}


def _valid_webhook(value: str) -> bool:
    if not value:
        return True
    try:
        parsed = urlsplit(value)
        return (
            parsed.scheme == "https"
            and parsed.hostname in {"discord.com", "discordapp.com", "canary.discord.com", "ptb.discord.com"}
            and parsed.path.startswith("/api/webhooks/")
            and parsed.username is None
            and parsed.password is None
            and parsed.port in (None, 443)
            and bool(parsed.netloc)
        )
    except ValueError:
        return False


def _valid_private_link(value: str) -> bool:
    if not value:
        return True
    try:
        parsed = urlsplit(value)
        if parsed.scheme == "roblox":
            payload = value[len("roblox://"):]
            if payload.startswith("experiences/start?"):
                payload = payload.split("?", 1)[1]
            params = parse_qs(payload, keep_blank_values=True)
            place_ids = params.get("placeId", [])
            allowed = {"placeId", "accessCode", "gameInstanceId", "linkCode", "userId", "launchData"}
            return bool(place_ids) and bool(ID_RE.fullmatch(place_ids[0])) and set(params).issubset(allowed)
        if parsed.scheme != "https" or parsed.username is not None or parsed.password is not None:
            return False
        if parsed.port not in (None, 443):
            return False
        host = (parsed.hostname or "").lower()
        return host == "roblox.com" or host.endswith(".roblox.com")
    except ValueError:
        return False


def validate_config(data: dict[str, Any]) -> list[str]:
    """Return all configuration errors without modifying caller-owned data."""
    errors: list[str] = []
    if not isinstance(data, dict):
        return ["Root config must be a JSON object"]

    global_cfg = data.get("global", {})
    packages = data.get("packages")
    if not isinstance(global_cfg, dict):
        errors.append("'global' must be an object")
        global_cfg = {}
    if not isinstance(packages, list):
        errors.append("'packages' must be an array")
        packages = []

    if not packages:
        errors.append("No packages defined. Add at least one package.")

    for key, (minimum, maximum) in GLOBAL_NUMBERS.items():
        value = global_cfg.get(key, DEFAULT_GLOBAL[key])
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            errors.append(f"global.{key} must be a number")
        elif not minimum <= float(value) <= maximum:
            errors.append(f"global.{key} must be between {minimum:g} and {maximum:g}")

    for key, (minimum, maximum) in GLOBAL_INTEGERS.items():
        value = global_cfg.get(key, DEFAULT_GLOBAL[key])
        if isinstance(value, bool) or not isinstance(value, int):
            errors.append(f"global.{key} must be an integer")
        elif not minimum <= value <= maximum:
            errors.append(f"global.{key} must be between {minimum} and {maximum}")

    strictness = global_cfg.get("strictness", "balanced")
    if not isinstance(strictness, str) or strictness not in {"aggressive", "balanced", "conservative"}:
        errors.append("global.strictness must be aggressive, balanced, or conservative")

    for key in ("anti_afk", "check_update_on_start"):
        if key in global_cfg and not isinstance(global_cfg[key], bool):
            errors.append(f"global.{key} must be true or false")

    webhook = global_cfg.get("webhook_url", "")
    if not isinstance(webhook, str) or not _valid_webhook(webhook.strip()):
        errors.append("global.webhook_url must be a valid HTTPS Discord webhook URL")

    repo = global_cfg.get("github_repo", DEFAULT_GLOBAL["github_repo"])
    if not isinstance(repo, str) or not REPO_RE.fullmatch(repo):
        errors.append("global.github_repo must use owner/repository format")

    seen: set[str] = set()
    enabled_count = 0
    for index, pkg in enumerate(packages):
        label = f"packages[{index}]"
        if not isinstance(pkg, dict):
            errors.append(f"{label} must be an object")
            continue

        name = pkg.get("name", "")
        package = pkg.get("package", "")
        if not isinstance(name, str) or len(name.strip()) > 80:
            errors.append(f"{label}.name must be a string of at most 80 characters")
        if not isinstance(package, str) or not PACKAGE_RE.fullmatch(package):
            errors.append(f"{label}.package must be a valid Android package name")
            continue
        if package in seen:
            errors.append(f"{label}.package duplicates {package}")
        seen.add(package)

        enabled = pkg.get("enabled", True)
        if not isinstance(enabled, bool):
            errors.append(f"{label}.enabled must be true or false")
            enabled = False
        if enabled:
            enabled_count += 1

        target_type = pkg.get("target_type", "place")
        if not isinstance(target_type, str) or target_type not in {"place", "link"}:
            errors.append(f"{label}.target_type must be 'place' or 'link'")

        place_id = pkg.get("place_id", "")
        access_code = pkg.get("access_code", "")
        job_id = pkg.get("job_id", "")
        private_link = pkg.get("private_link", "")
        for field, value in (("place_id", place_id), ("access_code", access_code),
                             ("job_id", job_id), ("private_link", private_link)):
            if not isinstance(value, str):
                errors.append(f"{label}.{field} must be a string")
        if not all(isinstance(v, str) for v in (place_id, access_code, job_id, private_link)):
            continue

        place_id, access_code, job_id, private_link = (
            place_id.strip(), access_code.strip(), job_id.strip(), private_link.strip()
        )
        if place_id and not ID_RE.fullmatch(place_id):
            errors.append(f"{label}.place_id must contain only digits")
        if access_code and (len(access_code) > 256 or any(ord(c) < 32 for c in access_code)):
            errors.append(f"{label}.access_code is invalid or too long")
        if job_id and not JOB_RE.fullmatch(job_id):
            errors.append(f"{label}.job_id contains unsupported characters")
        if private_link and not _valid_private_link(private_link):
            errors.append(f"{label}.private_link must be an HTTPS Roblox URL or supported roblox:// link")
        if job_id and not place_id:
            errors.append(f"{label}.job_id requires place_id")
        if enabled and not (place_id or private_link):
            errors.append(f"{label} needs place_id or private_link (or set enabled: false)")

    if packages and enabled_count == 0:
        errors.append("All packages are disabled. Enable at least one.")
    return errors


def load_config(path: Path | None = None) -> dict[str, Any]:
    path = path or CONFIG_PATH
    if not path.exists():
        raise FileNotFoundError(
            f"Config not found: {path}\nRun: python main.py setup\n"
            f"Or copy {EXAMPLE_PATH.name} to config.json"
        )
    try:
        with path.open("r", encoding="utf-8") as stream:
            data = json.load(stream)
    except json.JSONDecodeError as exc:
        raise ValueError(f"Invalid JSON in {path} at line {exc.lineno}, column {exc.colno}: {exc.msg}") from exc

    errors = validate_config(data)
    if errors:
        raise ValueError("Config errors:\n  - " + "\n  - ".join(errors))

    global_data = {**DEFAULT_GLOBAL, **data.get("global", {})}
    global_data["webhook_url"] = global_data.get("webhook_url", "").strip()
    return {
        "global": global_data,
        "packages": [dict(pkg, name=(pkg.get("name") or pkg["package"])) for pkg in data["packages"]],
    }


def save_config(data: dict[str, Any], path: Path | None = None) -> None:
    path = path or CONFIG_PATH
    errors = validate_config(data)
    if errors:
        raise ValueError("Refusing to save invalid config:\n  - " + "\n  - ".join(errors))

    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temp_name = tempfile.mkstemp(prefix=f".{path.name}.", suffix=".tmp", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            json.dump(data, stream, indent=2, ensure_ascii=False)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        try:
            os.chmod(temp_name, 0o600)
        except OSError:
            pass
        os.replace(temp_name, path)
    except Exception:
        try:
            os.unlink(temp_name)
        except OSError:
            pass
        raise
