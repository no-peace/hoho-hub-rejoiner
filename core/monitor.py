"""
Core monitor loop with state machine, hysteresis, protected loading,
cooldowns, concurrent rejoin limit, optional anti-AFK, and rich webhooks.
"""

from __future__ import annotations

import time
from dataclasses import dataclass
from enum import Enum, auto
from typing import Any, List

from .detector import check_health
from .utils import force_stop, launch_deeplink, build_deeplink, random_delay
from .webhook import (
    notify_rejoin,
    notify_started,
    notify_stopped,
    notify_stuck,
    notify_summary,
)
from .antiafk import maybe_antiafk


class State(Enum):
    HEALTHY = auto()
    SUSPECT = auto()
    REJOINING = auto()
    LOADING = auto()
    COOLDOWN = auto()
    FAILED = auto()


@dataclass
class PackageRuntime:
    name: str
    package: str
    target_type: str
    place_id: str = ""
    access_code: str = ""
    job_id: str = ""
    private_link: str = ""
    state: State = State.HEALTHY
    bad_checks: int = 0
    last_rejoin: float = 0.0
    loading_until: float = 0.0
    cooldown_until: float = 0.0
    total_rejoins: int = 0
    consecutive_fails: int = 0
    last_reason: str = ""
    last_error: str = ""
    notified_stuck: bool = False


class Monitor:
    def __init__(self, config: dict[str, Any], has_root: bool = False, version: str = "0.0.0"):
        self.config = config
        self.global_cfg = config["global"]
        self.has_root = has_root
        self.version = version
        self.packages: List[PackageRuntime] = []
        self._stop = False
        self._active_rejoins = 0
        self._last_antiafk = 0.0
        self._last_summary = 0.0
        self._session_rejoins = 0

        for p in config["packages"]:
            self.packages.append(
                PackageRuntime(
                    name=p.get("name") or p["package"],
                    package=p["package"],
                    target_type=p.get("target_type", "place"),
                    place_id=str(p.get("place_id", "")),
                    access_code=str(p.get("access_code", "")),
                    job_id=str(p.get("job_id", "")),
                    private_link=str(p.get("private_link", "")),
                )
            )

    def request_stop(self):
        self._stop = True

    def _webhook(self) -> str:
        return self.global_cfg.get("webhook_url", "") or ""

    def _hysteresis_needed(self) -> int:
        s = self.global_cfg.get("strictness", "balanced")
        if s == "aggressive":
            return 2
        if s == "conservative":
            return 4
        return 3

    def _get_deeplink(self, rt: PackageRuntime) -> str:
        return build_deeplink(
            place_id=rt.place_id,
            access_code=rt.access_code,
            job_id=rt.job_id,
            private_link=rt.private_link,
        )

    def _can_rejoin_now(self) -> bool:
        max_c = int(self.global_cfg.get("max_concurrent_rejoins", 3))
        return self._active_rejoins < max_c

    def _do_rejoin(self, rt: PackageRuntime) -> bool:
        if not self._can_rejoin_now():
            rt.last_error = "concurrent limit"
            return False

        self._active_rejoins += 1
        print(f"  -> Rejoining {rt.name} ({rt.package})...")
        success = False
        reason = rt.last_reason or ""
        try:
            if self.has_root:
                force_stop(rt.package, root=True)
                random_delay(0.9, 2.1)

            link = self._get_deeplink(rt)
            ok = launch_deeplink(link, package=rt.package)
            if ok:
                rt.total_rejoins += 1
                self._session_rejoins += 1
                rt.last_rejoin = time.time()
                rt.state = State.LOADING
                timeout = float(self.global_cfg.get("loading_timeout_sec", 90))
                timeout += min(30, len(self.packages) * 3)
                rt.loading_until = time.time() + timeout
                rt.bad_checks = 0
                rt.consecutive_fails = 0
                rt.last_error = ""
                rt.notified_stuck = False
                success = True
                print(f"  -> Launch sent. Protected LOADING until +{int(timeout)}s")
            else:
                rt.consecutive_fails += 1
                rt.last_error = "launch failed"
                print(f"  -> Launch failed.")
        finally:
            self._active_rejoins = max(0, self._active_rejoins - 1)

        notify_rejoin(
            self._webhook(),
            rt.name,
            rt.package,
            success,
            rt.total_rejoins,
            reason=reason if success else (rt.last_error or reason),
        )

        if not success:
            cd = float(self.global_cfg.get("rejoin_cooldown_sec", 12))
            cd *= min(4, 1 + rt.consecutive_fails)
            rt.state = State.COOLDOWN
            rt.cooldown_until = time.time() + cd
        return success

    def tick(self):
        now = time.time()
        needed = self._hysteresis_needed()

        for rt in self.packages:
            if rt.state == State.LOADING:
                if now < rt.loading_until:
                    continue
                # Loading timed out — possible stuck
                if not rt.notified_stuck:
                    notify_stuck(
                        self._webhook(),
                        rt.name,
                        rt.package,
                        detail="Loading protection window expired.",
                    )
                    rt.notified_stuck = True
                rt.state = State.HEALTHY

            if rt.state == State.COOLDOWN:
                if now < rt.cooldown_until:
                    continue
                rt.state = State.HEALTHY

            healthy, reason = check_health(rt.package, root=self.has_root)
            rt.last_reason = reason

            if healthy:
                rt.bad_checks = 0
                if rt.state not in (State.LOADING, State.COOLDOWN):
                    rt.state = State.HEALTHY
                continue

            rt.bad_checks += 1
            if rt.bad_checks < needed:
                rt.state = State.SUSPECT
                continue

            if rt.state != State.REJOINING:
                rt.state = State.REJOINING
                self._do_rejoin(rt)

    def status_lines(self) -> List[str]:
        lines = []
        now = time.time()
        for rt in self.packages:
            extra = ""
            if rt.state == State.LOADING:
                left = max(0, int(rt.loading_until - now))
                extra = f" | protected {left}s"
            elif rt.state == State.COOLDOWN:
                left = max(0, int(rt.cooldown_until - now))
                extra = f" | cooldown {left}s"
            elif rt.last_rejoin:
                mins = int((now - rt.last_rejoin) / 60)
                extra = f" | last rejoin {mins}m ago"

            reason = f" ({rt.last_reason})" if rt.last_reason and rt.state != State.HEALTHY else ""
            lines.append(
                f"[{rt.name:<14}] {rt.state.name:<10} | rejoins:{rt.total_rejoins:<3}{extra}{reason}"
            )
        return lines

    def run(self):
        print("[Monitor] Started")
        print(f"  Packages   : {len(self.packages)}")
        print(f"  Root       : {self.has_root}")
        print(f"  Strictness : {self.global_cfg.get('strictness', 'balanced')}")
        print(f"  Anti-AFK   : {self.global_cfg.get('anti_afk', False)}")
        print()

        notify_started(
            self._webhook(),
            self.version,
            len(self.packages),
            self.has_root,
        )

        healthy_poll = float(self.global_cfg.get("healthy_poll_sec", 1.5))
        suspect_poll = float(self.global_cfg.get("suspect_poll_sec", 0.6))
        anti_afk_enabled = bool(self.global_cfg.get("anti_afk", False))
        summary_every = float(self.global_cfg.get("webhook_summary_sec", 1800))  # 30 min default

        self._last_summary = time.time()

        try:
            while not self._stop:
                any_suspect = any(
                    p.state in (State.SUSPECT, State.REJOINING) for p in self.packages
                )
                poll = suspect_poll if any_suspect else healthy_poll

                self.tick()

                self._last_antiafk = maybe_antiafk(
                    anti_afk_enabled, self._last_antiafk, interval_sec=280.0
                )

                now = time.time()
                if summary_every > 0 and (now - self._last_summary) >= summary_every:
                    notify_summary(
                        self._webhook(),
                        self.status_lines(),
                        self._session_rejoins,
                    )
                    self._last_summary = now

                print("\033[2J\033[H", end="")
                print("Hoho Hub Rejoiner – Live Monitor")
                print("=" * 56)
                for line in self.status_lines():
                    print(line)
                print("=" * 56)
                print("Ctrl+C or  python main.py stop  to quit")
                time.sleep(poll)
        finally:
            notify_stopped(self._webhook(), self._session_rejoins)
            print("[Monitor] Stopped")
