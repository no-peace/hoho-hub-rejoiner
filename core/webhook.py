"""
Lightweight Discord webhook notifications.
"""

from __future__ import annotations

import json
from typing import Optional

try:
    import requests
except ImportError:
    requests = None  # type: ignore


def send_webhook(
    url: str,
    content: str = "",
    title: str = "",
    description: str = "",
    color: int = 0x5865F2,
) -> bool:
    if not url or not url.startswith("http"):
        return False
    if requests is None:
        return False

    payload: dict = {}
    if content:
        payload["content"] = content[:1900]

    if title or description:
        embed = {"color": color}
        if title:
            embed["title"] = title[:250]
        if description:
            embed["description"] = description[:4000]
        payload["embeds"] = [embed]

    try:
        r = requests.post(url, json=payload, timeout=6)
        return r.status_code in (200, 204)
    except Exception:
        return False


def notify_rejoin(url: str, name: str, package: str, success: bool, total: int) -> None:
    if not url:
        return
    if success:
        send_webhook(
            url,
            title="Rejoin Success",
            description=f"**{name}** (`{package}`)\nTotal rejoins: {total}",
            color=0x57F287,
        )
    else:
        send_webhook(
            url,
            title="Rejoin Failed",
            description=f"**{name}** (`{package}`)",
            color=0xED4245,
        )


def notify_status(url: str, text: str) -> None:
    if not url:
        return
    send_webhook(url, content=text)
