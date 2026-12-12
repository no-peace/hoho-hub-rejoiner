"""Sequential multi-package monitor with conservative process-state verification."""

from __future__ import annotations

import json
import os
import tempfile
import time
from dataclasses import dataclass
from enum import Enum, auto
from pathlib import Path
from typing import Any, List, Optional

from .antiafk import maybe_antiafk
from .detector import check_health
from .utils import build_deeplink, force_stop, launch_deeplink, random_delay, safe_clear_screen
from .webhook import (
    notify_rejoin, notify_started, notify_stopped, notify_stuck,
    notify_summary, set_min_interval,
)

STATUS_PATH = Path.home() / ".hoho-rejoiner-status.json"


class State(Enum):
    RUNNING = auto()       # Android process exists; session connection is not verifiable here.
    SUSPECT = auto()
    REJOINING = auto()
    LOADING = auto()
    COOLDOWN = auto()
    DISABLED = auto()


@dataclass
class PackageRuntime:
    name: str
    package: str
    target_type: str
    place_id: str = ""
    access_code: str = ""
    job_id: str = ""
    private_link: str = ""
    enabled: bool = True
    state: State = State.RUNNING
    bad_checks: int = 0
    last_rejoin: float = 0.0
    loading_until: float = 0.0
    cooldown_until: float = 0.0
    total_rejoins: int = 0  # Accepted Android launch intents, not verified server joins.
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
        self._last_antiafk = 0.0
        self._last_summary = 0.0
        self._session_rejoins = 0
        set_min_interval(float(self.global_cfg.get("webhook_min_interval_sec", 4.0)))

        for item in config["packages"]:
            enabled = item.get("enabled", True)
            self.packages.append(PackageRuntime(
                name=item.get("name") or item["package"],
                package=item["package"],
                target_type=item.get("target_type", "place"),
                place_id=str(item.get("place_id", "")),
                access_code=str(item.get("access_code", "")),
                job_id=str(item.get("job_id", "")),
                private_link=str(item.get("private_link", "")),
                enabled=enabled,
                state=State.RUNNING if enabled else State.DISABLED,
            ))

    def request_stop(self) -> None:
        self._stop = True

    def _webhook(self) -> str:
        return self.global_cfg.get("webhook_url", "") or ""

    def _hysteresis_needed(self) -> int:
        return {"aggressive": 2, "balanced": 3, "conservative": 4}.get(
            self.global_cfg.get("strictness", "balanced"), 3
        )

    def _get_deeplink(self, rt: PackageRuntime) -> str:
        return build_deeplink(
            place_id=rt.place_id,
            access_code=rt.access_code,
            job_id=rt.job_id,
            private_link=rt.private_link,
        )

    def _enter_cooldown(self, rt: PackageRuntime, seconds: float, error: str = "") -> None:
        rt.state = State.COOLDOWN
        rt.cooldown_until = time.monotonic() + max(1.0, seconds)
        if error:
            rt.last_error = error

    def _write_status(self) -> None:
        data = {
            "version": self.version,
            "running": not self._stop,
            "root": self.has_root,
            "session_launch_requests": self._session_rejoins,
            "updated": int(time.time()),
            "packages": [{
                "name": rt.name,
                "package": rt.package,
                "enabled": rt.enabled,
                "state": rt.state.name,
                "accepted_launch_requests": rt.total_rejoins,
                "last_reason": rt.last_reason,
                "last_error": rt.last_error,
            } for rt in self.packages],
        }
        temp_name = None
        try:
            STATUS_PATH.parent.mkdir(parents=True, exist_ok=True)
            fd, temp_name = tempfile.mkstemp(
                prefix=".hoho-status-", suffix=".tmp", dir=STATUS_PATH.parent
            )
            with os.fdopen(fd, "w", encoding="utf-8") as stream:
                json.dump(data, stream, indent=2)
                stream.write("\n")
                stream.flush()
                os.fsync(stream.fileno())
            os.replace(temp_name, STATUS_PATH)
        except OSError:
            if temp_name:
                try:
                    os.unlink(temp_name)
                except OSError:
                    pass

    def _do_rejoin(self, rt: PackageRuntime) -> bool:
        max_fails = int(self.global_cfg.get("max_consecutive_fails", 5))
        if rt.consecutive_fails >= max_fails:
            multiplier = float(self.global_cfg.get("fail_backoff_multiplier", 1.6))
            base = float(self.global_cfg.get("rejoin_cooldown_sec", 12))
            cooldown = min(
                float(self.global_cfg.get("max_backoff_sec", 3600)),
                base * (multiplier ** min(rt.consecutive_fails, 8)),
            )
            self._enter_cooldown(rt, cooldown, error=f"failure limit reached; cooling {int(cooldown)}s")
            print(f"  -> {rt.name}: failure limit reached; cooldown {int(cooldown)}s")
            return False

        print(f"  -> Recovery attempt: {rt.name} ({rt.package})")
        accepted = False
        reason = rt.last_reason or ""
        try:
            # Root mode attempts a force-stop. Non-root mode cannot stop another app.
            force_stop(rt.package, root=self.has_root)
            random_delay(0.9, 2.1) if self.has_root else random_delay(0.4, 1.0)

            accepted = launch_deeplink(self._get_deeplink(rt), package=rt.package)
            if accepted:
                rt.total_rejoins += 1
                self._session_rejoins += 1
                rt.last_rejoin = time.monotonic()
                rt.state = State.LOADING
                timeout = float(self.global_cfg.get("loading_timeout_sec", 90))
                timeout += min(30, len(self.packages) * 3)
                rt.loading_until = time.monotonic() + timeout
                rt.bad_checks = 0
                rt.last_error = ""
                rt.notified_stuck = False
                print(f"  -> Android accepted launch request; checking process in {int(timeout)}s")
            else:
                rt.consecutive_fails += 1
                rt.last_error = "Android did not accept the launch intent"
                print("  -> Launch request failed.")
        except (OSError, ValueError, RuntimeError) as exc:
            rt.consecutive_fails += 1
            rt.last_error = str(exc)[:180]
            print(f"  -> Recovery error: {rt.last_error}")

        notify_rejoin(
            self._webhook(), rt.name, rt.package, accepted, rt.total_rejoins,
            reason=reason if accepted else (rt.last_error or reason),
        )
        if not accepted:
            base = float(self.global_cfg.get("rejoin_cooldown_sec", 12))
            multiplier = float(self.global_cfg.get("fail_backoff_multiplier", 1.6))
            cooldown = min(
                float(self.global_cfg.get("max_backoff_sec", 3600)),
                base * (multiplier ** min(rt.consecutive_fails, 6)),
            )
            self._enter_cooldown(rt, cooldown)
        return accepted

    def tick(self) -> None:
        now = time.monotonic()
        needed = self._hysteresis_needed()

        for rt in self.packages:
            if not rt.enabled:
                rt.state = State.DISABLED
                continue

            if rt.state == State.LOADING:
                if now < rt.loading_until:
                    continue
                running, reason = check_health(rt.package, root=self.has_root)
                rt.last_reason = reason
                if running:
                    rt.state = State.RUNNING
                    rt.bad_checks = 0
                    rt.consecutive_fails = 0
                    rt.last_error = ""
                    rt.notified_stuck = False
                else:
                    if not rt.notified_stuck:
                        notify_stuck(
                            self._webhook(), rt.name, rt.package,
                            detail="The launch wait ended, but the Android process was not detected.",
                        )
                        rt.notified_stuck = True
                    rt.consecutive_fails += 1
                    rt.last_error = "process not detected after launch wait"
                    rt.state = State.SUSPECT
                    rt.bad_checks = max(rt.bad_checks, needed - 1)
                continue

            if rt.state == State.COOLDOWN:
                if now < rt.cooldown_until:
                    continue
                rt.consecutive_fails = max(0, rt.consecutive_fails - 1)
                rt.state = State.RUNNING
                rt.bad_checks = 0

            if rt.state == State.REJOINING:
                rt.state = State.SUSPECT

            running, reason = check_health(rt.package, root=self.has_root)
            rt.last_reason = reason
            if running:
                rt.bad_checks = 0
                rt.state = State.RUNNING
                continue

            rt.bad_checks += 1
            if rt.bad_checks < needed:
                rt.state = State.SUSPECT
                continue

            rt.state = State.REJOINING
            self._do_rejoin(rt)

        self._write_status()

    def status_lines(self) -> List[str]:
        lines: List[str] = []
        now = time.monotonic()
        for rt in self.packages:
            if not rt.enabled:
                lines.append(f"[{rt.name:<14}] DISABLED")
                continue
            extra = ""
            if rt.state == State.LOADING:
                extra = f" | launch check in {max(0, int(rt.loading_until - now))}s"
            elif rt.state == State.COOLDOWN:
                extra = f" | cooldown {max(0, int(rt.cooldown_until - now))}s"
            elif rt.last_rejoin:
                extra = f" | last launch {int((now - rt.last_rejoin) / 60)}m ago"
            reason = f" ({rt.last_reason})" if rt.last_reason and rt.state != State.RUNNING else ""
            lines.append(
                f"[{rt.name:<14}] {rt.state.name:<10} | launches:{rt.total_rejoins:<3}{extra}{reason}"
            )
        return lines

    def find_package(self, name_or_pkg: str) -> Optional[PackageRuntime]:
        key = name_or_pkg.lower().strip()
        return next((rt for rt in self.packages
                     if rt.name.lower() == key or rt.package.lower() == key), None)

    def force_rejoin_once(self, name_or_pkg: str) -> bool:
        rt = self.find_package(name_or_pkg)
        if not rt:
            print(f"[!] Package not found: {name_or_pkg}")
            return False
        if not rt.enabled:
            print(f"[!] {rt.name} is disabled in config")
            return False
        print(f"[*] Test launch for {rt.name}...")
        rt.bad_checks = 0
        rt.consecutive_fails = 0
        rt.state = State.REJOINING
        return self._do_rejoin(rt)

    def run(self) -> None:
        enabled = [rt for rt in self.packages if rt.enabled]
        print("[Monitor] Started")
        print(f"  Packages   : {len(enabled)} enabled / {len(self.packages)} total")
        print("  Scheduler  : sequential (one recovery action at a time)")
        print(f"  Root       : {self.has_root}")
        print(f"  Strictness : {self.global_cfg.get('strictness', 'balanced')}")
        print(f"  Anti-AFK   : {self.global_cfg.get('anti_afk', False)}")
        print("  Detection  : process-level only; server/session state is not observable here")
        print()

        notify_started(self._webhook(), self.version, len(enabled), self.has_root)
        healthy_poll = float(self.global_cfg.get("healthy_poll_sec", 1.5))
        suspect_poll = float(self.global_cfg.get("suspect_poll_sec", 0.6))
        anti_afk_enabled = bool(self.global_cfg.get("anti_afk", False))
        summary_every = float(self.global_cfg.get("webhook_summary_sec", 1800))
        self._last_summary = time.monotonic()

        try:
            while not self._stop:
                any_suspect = any(
                    rt.state in (State.SUSPECT, State.REJOINING)
                    for rt in self.packages if rt.enabled
                )
                self.tick()
                self._last_antiafk = maybe_antiafk(
                    anti_afk_enabled, self._last_antiafk, interval_sec=280.0,
                    packages=[rt.package for rt in self.packages if rt.enabled],
                    has_root=self.has_root,
                )

                now = time.monotonic()
                if summary_every > 0 and now - self._last_summary >= summary_every:
                    notify_summary(self._webhook(), self.status_lines(), self._session_rejoins)
                    self._last_summary = now

                safe_clear_screen()
                print("Hoho Hub Rejoiner – Live Monitor")
                print("=" * 56)
                for line in self.status_lines():
                    print(line)
                print("=" * 56)
                print("Ctrl+C or  python main.py stop  to quit")
                time.sleep(suspect_poll if any_suspect else healthy_poll)
        finally:
            self._stop = True
            notify_stopped(self._webhook(), self._session_rejoins)
            self._write_status()
            print("[Monitor] Stopped")
