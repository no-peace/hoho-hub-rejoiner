"""
Discord webhook notifications — rich status events.
"""

from __future__ import annotations

from typing import List, Optional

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
    footer: str = "Hoho Hub Rejoiner",
) -> bool:
    if not url or not url.startswith("http"):
        return False
    if requests is None:
        return False

    payload: dict = {}
    if content:
        payload["content"] = content[:1900]

    if title or description:
        embed: dict = {"color": color}
        if title:
            embed["title"] = title[:250]
        if description:
            embed["description"] = description[:4000]
        if footer:
            embed["footer"] = {"text": footer[:200]}
        payload["embeds"] = [embed]

    try:
        r = requests.post(url, json=payload, timeout=8)
        return r.status_code in (200, 204)
    except Exception:
        return False


def notify_started(url: str, version: str, package_count: int, has_root: bool) -> None:
    if not url:
        return
    send_webhook(
        url,
        title="Monitor Started",
        description=(
            f"**Version:** `{version}`\n"
            f"**Packages:** {package_count}\n"
            f"**Root:** {'Yes' if has_root else 'No (non-root mode)'}"
        ),
        color=0x57F287,
    )


def notify_stopped(url: str, total_rejoins: int) -> None:
    if not url:
        return
    send_webhook(
        url,
        title="Monitor Stopped",
        description=f"Session ended.\n**Total rejoins this run:** {total_rejoins}",
        color=0xFEE75C,
    )


def notify_rejoin(
    url: str,
    name: str,
    package: str,
    success: bool,
    total: int,
    reason: str = "",
) -> None:
    if not url:
        return
    if success:
        desc = f"**{name}** (`{package}`)\nTotal rejoins: **{total}**"
        if reason:
            desc += f"\nReason: {reason}"
        send_webhook(url, title="Rejoin Success", description=desc, color=0x57F287)
    else:
        desc = f"**{name}** (`{package}`)"
        if reason:
            desc += f"\nError: {reason}"
        send_webhook(url, title="Rejoin Failed", description=desc, color=0xED4245)


def notify_stuck(url: str, name: str, package: str, detail: str = "") -> None:
    if not url:
        return
    desc = f"**{name}** (`{package}`) may be stuck."
    if detail:
        desc += f"\n{detail}"
    send_webhook(url, title="Possible Stuck / Loading Timeout", description=desc, color=0xE67E22)


def notify_summary(url: str, lines: List[str], total_rejoins: int) -> None:
    if not url:
        return
    body = "\n".join(lines[:20]) if lines else "No packages."
    send_webhook(
        url,
        title="Status Summary",
        description=f"{body}\n\n**Total rejoins (session):** {total_rejoins}",
        color=0x5865F2,
    )


def notify_status(url: str, text: str) -> None:
    if not url:
        return
    send_webhook(url, content=text[:1900])
