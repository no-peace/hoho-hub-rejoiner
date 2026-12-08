import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from core.monitor import Monitor, State


def config():
    return {
        "global": {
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
        },
        "packages": [{
            "name": "Main",
            "package": "com.roblox.client",
            "enabled": True,
            "target_type": "place",
            "place_id": "123456",
            "access_code": "",
            "job_id": "",
            "private_link": "",
        }],
    }


class MonitorTests(unittest.TestCase):
    @patch("core.monitor.random_delay")
    @patch("core.monitor.force_stop", return_value=True)
    @patch("core.monitor.launch_deeplink", return_value=True)
    @patch("core.monitor.check_health", return_value=(False, "process not running"))
    @patch("core.monitor.notify_rejoin")
    def test_hysteresis_then_launch_request(self, notify, health, launch, stop, delay):
        monitor = Monitor(config())
        with tempfile.TemporaryDirectory() as directory:
            with patch("core.monitor.STATUS_PATH", Path(directory) / "status.json"):
                monitor.tick()
                monitor.tick()
                self.assertEqual(monitor.packages[0].state, State.SUSPECT)
                monitor.tick()
                self.assertEqual(monitor.packages[0].state, State.LOADING)
                self.assertEqual(monitor.packages[0].total_rejoins, 1)
                data = json.loads((Path(directory) / "status.json").read_text())
                self.assertEqual(data["session_launch_requests"], 1)
                self.assertEqual(data["packages"][0]["accepted_launch_requests"], 1)
        launch.assert_called_once()
        notify.assert_called_once()

    @patch("core.monitor.check_health", return_value=(True, "process alive; session unverified"))
    def test_loading_completion_only_marks_process_running(self, health):
        monitor = Monitor(config())
        package = monitor.packages[0]
        package.state = State.LOADING
        package.loading_until = 0
        monitor.tick()
        self.assertEqual(package.state, State.RUNNING)
        self.assertEqual(package.last_reason, "process alive; session unverified")

    def test_exponential_backoff_is_capped(self):
        settings = config()
        settings["global"]["max_consecutive_fails"] = 1
        settings["global"]["max_backoff_sec"] = 60
        settings["global"]["fail_backoff_multiplier"] = 10
        monitor = Monitor(settings)
        package = monitor.packages[0]
        package.consecutive_fails = 1
        import time
        self.assertFalse(monitor._do_rejoin(package))
        self.assertEqual(package.state, State.COOLDOWN)
        remaining = package.cooldown_until - time.monotonic()
        self.assertGreater(remaining, 59.0)
        self.assertLessEqual(remaining, 60.0)

    @patch("core.monitor.random_delay")
    @patch("core.monitor.force_stop", return_value=True)
    @patch("core.monitor.launch_deeplink", return_value=False)
    @patch("core.monitor.notify_rejoin")
    def test_failed_launch_enters_cooldown(self, notify, launch, stop, delay):
        monitor = Monitor(config())
        result = monitor.force_rejoin_once("Main")
        self.assertFalse(result)
        self.assertEqual(monitor.packages[0].state, State.COOLDOWN)
        self.assertEqual(monitor.packages[0].consecutive_fails, 1)
        notify.assert_called_once()


if __name__ == "__main__":
    unittest.main()
