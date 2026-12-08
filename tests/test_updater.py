import unittest

from core.updater import is_newer


class VersionTests(unittest.TestCase):
    def test_patch_and_minor_comparison(self):
        self.assertTrue(is_newer("0.5.3", "0.5.2"))
        self.assertTrue(is_newer("0.6.0", "0.5.99"))
        self.assertFalse(is_newer("0.5.2", "0.5.2"))

    def test_stable_release_is_newer_than_prerelease(self):
        self.assertTrue(is_newer("1.0.0", "1.0.0-beta"))
        self.assertFalse(is_newer("1.0.0-beta", "1.0.0"))

    def test_numeric_prerelease_identifiers_use_semver_order(self):
        self.assertTrue(is_newer("1.0.0-beta.10", "1.0.0-beta.2"))
        self.assertFalse(is_newer("1.0.0-beta.2", "1.0.0-beta.10"))

    def test_invalid_versions_never_trigger_update(self):
        self.assertFalse(is_newer("main", "0.5.2"))
        self.assertFalse(is_newer("0.6", "0.5.2"))


if __name__ == "__main__":
    unittest.main()
