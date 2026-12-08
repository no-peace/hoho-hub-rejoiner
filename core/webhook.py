"""Bounded, rate-limit-aware Discord webhook notifications."""

from __future__ import annotations

import logging
import threading
import time
from collections import OrderedDict
from urllib.parse import urlsplit
from typing import List

try:
    import requests
except ImportError:
    requests = None  # type: ignore

_last_sent: float | None = None
_min_interval = 4.0
_last_keys: OrderedDict[str, float] = OrderedDict()
_lock = threading.Lock()
_DEDUPE_WINDOW = 20.0
_MAX_DEDUPE_KEYS = 512
_LOGGER = logging.getLogger(__name__)


def set_min_interval(sec: float) -> None:
    global _min_interval
    _min_interval = min(3600.0, max(1.0, float(sec)))


def _valid_webhook(url: str) -> bool:
    try:
        parsed = urlsplit(url)
        return (
            parsed.scheme == "https"
            and parsed.hostname in {"discord.com", "discordapp.com", "canary.discord.com", "ptb.discord.com"}
            and parsed.path.startswith("/api/webhooks/")
            and parsed.username is None
            and parsed.password is None
            and parsed.port in (None, 443)
        )
    except ValueError:
        return False


def _reserve(key: str) -> bool:
    """Check spacing and duplicate suppression without recording an unsent event."""
    now = time.monotonic()
    with _lock:
        if _last_sent is not None and now - _last_sent < _min_interval:
            return False
        previous = _last_keys.get(key) if key else None
        if previous is not None and now - previous < _DEDUPE_WINDOW:
            return False
        return True


def _record_success(key: str) -> None:
    global _last_sent
    now = time.monotonic()
    with _lock:
        _last_sent = now
        if key:
            _last_keys[key] = now
            _last_keys.move_to_end(key)
            while len(_last_keys) > _MAX_DEDUPE_KEYS:
                _last_keys.popitem(last=False)


def send_webhook(
    url: str,
    content: str = "",
    title: str = "",
    description: str = "",
    color: int = 0x5865F2,
    footer: str = "Hoho Hub Rejoiner",
    dedupe_key: str = "",
) -> bool:
    if not url or not _valid_webhook(url) or requests is None:
        return False
    if not _reserve(dedupe_key):
        return False

    payload: dict = {}
    payload["allowed_mentions"] = {"parse": []}
    if content:
        payload["content"] = content[:1900]
    if title or description:
        embed: dict = {"color": int(color)}
        if title:
            embed["title"] = title[:250]
        if description:
            embed["description"] = description[:4000]
        if footer:
            embed["footer"] = {"text": footer[:200]}
        payload["embeds"] = [embed]

    try:
        for attempt in range(3):
            response = requests.post(url, json=payload, timeout=(4, 8), allow_redirects=False)
            if response.status_code in (200, 204):
                _record_success(dedupe_key)
                return True
            if response.status_code == 429 and attempt < 2:
                try:
                    header_delay = response.headers.get("Retry-After")
                    delay = float(header_delay) if header_delay else float(response.json().get("retry_after", 1.0))
                except (ValueError, TypeError, AttributeError):
                    delay = 1.0
                if delay > 30.0:
                    _LOGGER.warning("Discord Retry-After %.1fs exceeds the inline retry budget; notification deferred.", delay)
                    return False
                time.sleep(max(delay, 0.25))
                continue
            if response.status_code in (500, 502, 503, 504) and attempt < 2:
                time.sleep(0.5 * (2 ** attempt))
                continue
            _LOGGER.warning("Discord webhook returned HTTP %s", response.status_code)
            return False
    except Exception:
        _LOGGER.exception("Discord webhook request failed")
        return False
    return False


def notify_started(url: str, version: str, package_count: int, has_root: bool) -> None:
    if url:
        send_webhook(url, title="Monitor Started", description=(
            f"**Version:** `{version}`\n**Packages:** {package_count}\n"
            f"**Root:** {'Yes' if has_root else 'No (non-root mode)'}"
        ), color=0x57F287, dedupe_key="started")


def notify_stopped(url: str, total_rejoins: int) -> None:
    if url:
        send_webhook(url, title="Monitor Stopped", description=(
            f"Session ended.\n**Launch requests accepted:** {total_rejoins}"
        ), color=0xFEE75C, dedupe_key="stopped")


def notify_rejoin(
    url: str, name: str, package: str, success: bool, total: int, reason: str = ""
) -> None:
    if not url:
        return
    key = f"launch:{package}:{success}"
    if success:
        desc = (
            f"**{name}** (`{package}`)\n"
            f"Android accepted the launch request. This does not confirm that Roblox joined a server.\n"
            f"Accepted requests this package: **{total}**"
        )
        if reason:
            desc += f"\nDetection reason: {reason}"
        send_webhook(url, title="Launch Request Accepted", description=desc,
                     color=0x57F287, dedupe_key=key)
    else:
        desc = f"**{name}** (`{package}`)"
        if reason:
            desc += f"\nError: {reason}"
        send_webhook(url, title="Launch Request Failed", description=desc,
                     color=0xED4245, dedupe_key=key)


def notify_stuck(url: str, name: str, package: str, detail: str = "") -> None:
    if not url:
        return
    desc = f"**{name}** (`{package}`) may not have recovered."
    if detail:
        desc += f"\n{detail}"
    send_webhook(url, title="Recovery Verification Inconclusive", description=desc,
                 color=0xE67E22, dedupe_key=f"stuck:{package}")


def notify_summary(url: str, lines: List[str], total_rejoins: int) -> None:
    if not url:
        return
    body = "\n".join(lines[:20]) if lines else "No packages."
    send_webhook(url, title="Status Summary",
                 description=f"{body}\n\n**Accepted launch requests (session):** {total_rejoins}",
                 color=0x5865F2, dedupe_key="summary")


def notify_status(url: str, text: str) -> None:
    if url:
        send_webhook(url, content=text[:1900], dedupe_key="status")
