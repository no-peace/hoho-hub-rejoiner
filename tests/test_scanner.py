import unittest
from unittest.mock import patch, Mock

from core.scanner import find_roblox_packages, list_installed_packages


class ScannerTests(unittest.TestCase):
    @patch("core.scanner.subprocess.run")
    def test_scanner_ignores_generic_executor_names(self, run):
        run.return_value = Mock(
            returncode=0,
            stdout=(
                "package:com.roblox.client\n"
                "package:com.delta.toolbox\n"
                "package:com.codex.notes\n"
                "package:com.example.robloxclone\n"
            ),
        )
        self.assertEqual(
            find_roblox_packages(),
            ["com.roblox.client", "com.example.robloxclone"],
        )

    @patch("core.scanner.subprocess.run")
    def test_package_manager_failure_returns_empty_list(self, run):
        run.return_value = Mock(returncode=1, stdout="")
        self.assertEqual(list_installed_packages(), [])


if __name__ == "__main__":
    unittest.main()
