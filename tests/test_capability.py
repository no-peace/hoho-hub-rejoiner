import unittest
from unittest.mock import patch

from core.capability import detect_capabilities, detect_root


class CapabilityTests(unittest.TestCase):
    @patch("core.capability.shutil.which")
    def test_root_detection_is_not_attempted_off_android(self, which_mock):
        self.assertEqual(detect_root(is_android=False), (False, ""))
        which_mock.assert_not_called()

    @patch("core.capability._run", return_value=(0, "uid=2000(shell)", ""))
    @patch("core.capability.shutil.which", return_value="/system/bin/su")
    def test_su_binary_without_uid_zero_is_not_root(self, which_mock, run_mock):
        self.assertEqual(detect_root(is_android=True), (False, ""))
        run_mock.assert_called_once_with(["su", "-c", "id"], timeout=15.0)

    @patch("core.capability._run", return_value=(0, "uid=0(root)", ""))
    @patch("core.capability.shutil.which", return_value="/system/bin/su")
    def test_root_requires_successful_uid_zero(self, which_mock, run_mock):
        self.assertEqual(detect_root(is_android=True), (True, "su"))

    @patch("core.capability.detect_android", return_value=(None, None))
    @patch("core.capability._android_markers_present", return_value=False)
    @patch("core.capability.detect_termux", return_value=False)
    @patch("core.capability.detect_root", return_value=(False, ""))
    def test_desktop_is_reported_as_unsupported(
        self, root_mock, termux_mock, markers_mock, android_mock
    ):
        caps = detect_capabilities()
        self.assertFalse(caps.is_android)
        self.assertFalse(caps.can_force_stop)
        self.assertTrue(any("not supported targets" in note for note in caps.notes))


if __name__ == "__main__":
    unittest.main()
