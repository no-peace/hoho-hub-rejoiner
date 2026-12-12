import unittest
from urllib.parse import parse_qs
from unittest.mock import patch

from core.utils import build_deeplink, force_stop, is_package_running, launch_deeplink, run_cmd


class UtilityTests(unittest.TestCase):
    def test_deeplink_encodes_query_values(self):
        link = build_deeplink(
            place_id="123456",
            access_code="abc+def & ghi",
            job_id="server_123",
        )
        query = parse_qs(link.removeprefix("roblox://"))
        self.assertTrue(link.startswith("roblox://placeId="))
        self.assertEqual(query["placeId"], ["123456"])
        self.assertEqual(query["accessCode"], ["abc+def & ghi"])
        self.assertEqual(query["gameInstanceId"], ["server_123"])

    @patch("core.utils.run_cmd", return_value=(0, "Starting: Intent", ""))
    def test_legacy_experiences_uri_remains_accepted(self, run_cmd_mock):
        self.assertTrue(launch_deeplink("roblox://experiences/start?placeId=123"))
        run_cmd_mock.assert_called_once()

    def test_invalid_place_id_is_rejected(self):
        with self.assertRaises(ValueError):
            build_deeplink(place_id="123; reboot")

    def test_private_link_host_is_validated(self):
        with self.assertRaises(ValueError):
            build_deeplink(private_link="https://example.com/steal")
        self.assertEqual(
            build_deeplink(private_link="https://www.roblox.com/share?code=abc"),
            "https://www.roblox.com/share?code=abc",
        )

    @patch("core.utils.run_cmd", return_value=(0, "Starting: Intent", ""))
    def test_launch_accepts_supported_roblox_link(self, run_cmd_mock):
        self.assertTrue(launch_deeplink("roblox://experiences/start?placeId=123", "com.roblox.client"))
        run_cmd_mock.assert_called_once()

    @patch("core.utils.run_cmd")
    def test_launch_rejects_non_roblox_link(self, run_cmd_mock):
        self.assertFalse(launch_deeplink("https://evil.example/"))
        run_cmd_mock.assert_not_called()

    @patch("core.utils.subprocess.run")
    def test_command_timeout_is_reported(self, run_mock):
        import subprocess
        run_mock.side_effect = subprocess.TimeoutExpired(["sleep"], 1)
        code, stdout, stderr = run_cmd(["sleep", "5"], timeout=1)
        self.assertEqual(code, 124)
        self.assertEqual(stdout, "")
        self.assertIn("timed out", stderr)

    @patch("core.utils.run_cmd", return_value=(0, "1234", ""))
    def test_running_package_uses_exact_package_argument(self, run_mock):
        self.assertTrue(is_package_running("com.roblox.client"))
        self.assertEqual(run_mock.call_args.args[0], ["pidof", "com.roblox.client"])

    @patch("core.utils.run_cmd")
    def test_non_root_force_stop_does_not_inject_home(self, run_cmd_mock):
        self.assertFalse(force_stop("com.roblox.client", root=False))
        run_cmd_mock.assert_not_called()

    def test_invalid_package_is_never_queried(self):
        with patch("core.utils.run_cmd") as run_mock:
            self.assertFalse(is_package_running("com.roblox;id"))
            run_mock.assert_not_called()


if __name__ == "__main__":
    unittest.main()
