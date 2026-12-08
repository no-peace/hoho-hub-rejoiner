"""
Config loader and validation.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any, List, Tuple

ROOT = Path(__file__).parent.parent.resolve()
CONFIG_PATH = ROOT / "config.json"
EXAMPLE_PATH = ROOT / "config.example.json"

DEFAULT_GLOBAL = {
    "webhook_url": "",
    "strictness": "balanced",
    "healthy_poll_sec": 1.5,
    "suspect_poll_sec": 0.6,
    "loading_timeout_sec": 90,
    "rejoin_cooldown_sec": 12,
    "max_concurrent_rejoins": 3,
    "max_consecutive_fails": 5,
    "fail_backoff_multiplier": 1.6,
    "anti_afk": False,
    "webhook_summary_sec": 1800,
    "webhook_min_interval_sec": 4.0,
    "github_repo": "no-peace/hoho-hub-rejoiner",
    "check_update_on_start": True,
    "usage_ping": False,
    "usage_ping_url": "",
}


def load_config(path: Path | None = None) -> dict[str, Any]:
    path = path or CONFIG_PATH
    if not path.exists():
        raise FileNotFoundError(
            f"Config not found: {path}\n"
            f"Run: python main.py setup\n"
            f"Or copy {EXAMPLE_PATH.name} to config.json"
        )
    with path.open("r", encoding="utf-8") as f:
        data = json.load(f)

    global_cfg = {**DEFAULT_GLOBAL, **(data.get("global") or {})}
    packages = data.get("packages") or []

    errors = validate_config({"global": global_cfg, "packages": packages})
    if errors:
        raise ValueError("Config errors:\n  - " + "\n  - ".join(errors))

    return {"global": global_cfg, "packages": packages}


def validate_config(data: dict[str, Any]) -> List[str]:
    """Return list of human-readable problems. Empty = ok."""
    errors: List[str] = []
    packages = data.get("packages") or []
    g = data.get("global") or {}

    if not packages:
        errors.append("No packages defined. Add at least one package.")

    enabled_count = 0
    for i, pkg in enumerate(packages):
        name = pkg.get("name") or pkg.get("package") or f"#{i}"
        if not pkg.get("package"):
            errors.append(f"{name}: missing required 'package' field")
            continue
        if not pkg.get("name"):
            pkg["name"] = pkg["package"]

        enabled = pkg.get("enabled", True)
        if enabled:
            enabled_count += 1

        has_target = any([
            str(pkg.get("place_id") or "").strip(),
            str(pkg.get("private_link") or "").strip(),
            str(pkg.get("job_id") or "").strip(),
        ])
        if enabled and not has_target:
            errors.append(
                f"{name}: needs place_id, private_link, or job_id "
                f"(or set enabled: false)"
            )

    if packages and enabled_count == 0:
        errors.append("All packages are disabled. Enable at least one.")

    for key in ("healthy_poll_sec", "suspect_poll_sec", "loading_timeout_sec", "rejoin_cooldown_sec"):
        try:
            v = float(g.get(key, 1))
            if v <= 0:
                errors.append(f"global.{key} must be > 0")
        except (TypeError, ValueError):
            errors.append(f"global.{key} must be a number")

    strict = str(g.get("strictness", "balanced")).lower()
    if strict not in ("aggressive", "balanced", "conservative"):
        errors.append("global.strictness must be aggressive, balanced, or conservative")

    return errors


def save_config(data: dict[str, Any], path: Path | None = None) -> None:
    path = path or CONFIG_PATH
    with path.open("w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.write("\n")
