"""
Config loader and validation.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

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
    "anti_afk": False,
    "github_repo": "no-peace/hoho-hub-rejoiner",
    "check_update_on_start": True,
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

    if not packages:
        raise ValueError("No packages defined in config. Add at least one package.")

    for i, pkg in enumerate(packages):
        if not pkg.get("package"):
            raise ValueError(f"packages[{i}] is missing required 'package' field")
        if not pkg.get("name"):
            pkg["name"] = pkg["package"]
        # Ensure at least one target
        has_target = any([
            pkg.get("place_id"),
            pkg.get("private_link"),
            pkg.get("job_id"),
        ])
        if not has_target:
            raise ValueError(
                f"packages[{i}] ({pkg.get('name')}) needs place_id, private_link, or job_id"
            )

    return {"global": global_cfg, "packages": packages}


def save_config(data: dict[str, Any], path: Path | None = None) -> None:
    path = path or CONFIG_PATH
    with path.open("w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.write("\n")
