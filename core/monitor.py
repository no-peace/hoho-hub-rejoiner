"""
Core monitor loop (skeleton).
Per-package state machine will live here.
"""

from __future__ import annotations

import time
from dataclasses import dataclass, field
from enum import Enum, auto
from typing import Any, Dict, List

from .utils import is_package_running, force_stop, launch_deeplink, build_deeplink, random_delay


class State(Enum):
    HEALTHY = auto()
    SUSPECT = auto()
    REJOINING = auto()
    LOADING = auto()          # protected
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
    total_rejoins: int = 0
    last_error: str = ""


class Monitor:
    def __init__(self, config: dict[str, Any], has_root: bool = False):
        self.config = config
        self.global_cfg = config["global"]
        self.has_root = has_root
        self.packages: List[PackageRuntime] = []
        self._stop = False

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

    def _get_deeplink(self, rt: PackageRuntime) -> str:
        return build_deeplink(
            place_id=rt.place_id,
            access_code=rt.access_code,
            job_id=rt.job_id,
            private_link=rt.private_link,
        )

    def _check_package(self, rt: PackageRuntime) -> bool:
        """Return True if package looks healthy."""
        # Very basic for now: process exists
        return is_package_running(rt.package, root=self.has_root)

    def _do_rejoin(self, rt: PackageRuntime) -> bool:
        print(f"  -> Rejoining {rt.name} ({rt.package})...")
        if self.has_root:
            force_stop(rt.package, root=True)
            random_delay(0.9, 2.0)
        link = self._get_deeplink(rt)
        ok = launch_deeplink(link, package=rt.package)
        if ok:
            rt.total_rejoins += 1
            rt.last_rejoin = time.time()
            rt.state = State.LOADING
            rt.loading_until = time.time() + float(self.global_cfg.get("loading_timeout_sec", 90))
            rt.bad_checks = 0
            print(f"  -> Launch sent. Entering protected LOADING state.")
        else:
            rt.last_error = "launch failed"
            print(f"  -> Launch failed.")
        return ok

    def tick(self):
        now = time.time()
        for rt in self.packages:
            if rt.state == State.LOADING:
                if now < rt.loading_until:
                    continue  # still protected
                # Loading timeout expired → re-evaluate
                rt.state = State.HEALTHY

            healthy = self._check_package(rt)

            if healthy:
                rt.bad_checks = 0
                if rt.state != State.HEALTHY:
                    rt.state = State.HEALTHY
                continue

            # Not healthy
            rt.bad_checks += 1
            needed = 3  # hysteresis
            if self.global_cfg.get("strictness") == "aggressive":
                needed = 2
            elif self.global_cfg.get("strictness") == "conservative":
                needed = 4

            if rt.bad_checks >= needed:
                if rt.state != State.REJOINING:
                    rt.state = State.REJOINING
                    self._do_rejoin(rt)

    def status_lines(self) -> List[str]:
        lines = []
        for rt in self.packages:
            age = ""
            if rt.last_rejoin:
                mins = int((time.time() - rt.last_rejoin) / 60)
                age = f" | Last rejoin {mins}m ago"
            lines.append(
                f"[{rt.name:<12}] {rt.state.name:<12} | rejoins: {rt.total_rejoins}{age}"
            )
        return lines

    def run(self):
        print("[Monitor] Started")
        poll = float(self.global_cfg.get("healthy_poll_sec", 1.5))
        while not self._stop:
            self.tick()
            # Simple dashboard refresh
            print("\033[2J\033[H", end="")  # clear screen (works in most terminals)
            print("Hoho Hub Rejoiner – Monitor")
            print("-" * 40)
            for line in self.status_lines():
                print(line)
            print("-" * 40)
            print("Ctrl+C to stop")
            time.sleep(poll)
        print("[Monitor] Stopped")
