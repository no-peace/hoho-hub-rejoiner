import json
import tempfile
import unittest
from pathlib import Path

from core.config import DEFAULT_GLOBAL, load_config, save_config, validate_config


def valid_config():
    return {
        "global": dict(DEFAULT_GLOBAL, max_concurrent_rejoins=3),
        "packages": [{
            "name": "Main",
            "package": "com.roblox.client",
            "enabled": True,
            "target_type": "place",
            "place_id": "2753915549",
            "access_code": "",
            "job_id": "",
            "private_link": "",
        }],
    }


class ConfigTests(unittest.TestCase):
    def test_valid_config_and_legacy_concurrency_value(self):
        self.assertEqual(validate_config(valid_config()), [])

    def test_validation_does_not_mutate_input(self):
        config = valid_config()
        config["packages"][0].pop("name")
        before = json.loads(json.dumps(config))
        self.assertEqual(validate_config(config), [])
        self.assertEqual(config, before)

    def test_invalid_package_and_duplicate_are_rejected(self):
        config = valid_config()
        config["packages"][0]["package"] = "com.roblox; touch /tmp/pwned"
        self.assertTrue(any("valid Android package" in e for e in validate_config(config)))

        config = valid_config()
        config["packages"].append(dict(config["packages"][0]))
        self.assertTrue(any("duplicates" in e for e in validate_config(config)))

    def test_documented_roblox_direct_app_uri_is_accepted(self):
        config = valid_config()
        config["packages"][0]["place_id"] = ""
        config["packages"][0]["private_link"] = "roblox://placeId=123456&accessCode=abc"
        self.assertEqual(validate_config(config), [])

    def test_job_id_requires_place_id(self):
        config = valid_config()
        config["packages"][0]["place_id"] = ""
        config["packages"][0]["job_id"] = "server-123"
        self.assertTrue(any("job_id requires place_id" in e for e in validate_config(config)))

    def test_webhook_must_be_discord_https_endpoint(self):
        config = valid_config()
        config["global"]["webhook_url"] = "https://attacker.example/api/webhooks/1/token"
        self.assertTrue(any("Discord webhook" in e for e in validate_config(config)))

    def test_backoff_limit_must_be_bounded(self):
        config = valid_config()
        config["global"]["max_backoff_sec"] = 0
        self.assertTrue(any("max_backoff_sec" in e for e in validate_config(config)))

    def test_save_is_atomic_and_loads_defaults(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "config.json"
            config = valid_config()
            config["global"].pop("strictness")
            save_config(config, path)
            loaded = load_config(path)
            self.assertEqual(loaded["global"]["strictness"], "balanced")
            self.assertEqual(loaded["packages"][0]["name"], "Main")

    def test_save_rejects_invalid_data(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "config.json"
            config = valid_config()
            config["packages"][0]["package"] = "../bad"
            with self.assertRaises(ValueError):
                save_config(config, path)
            self.assertFalse(path.exists())


if __name__ == "__main__":
    unittest.main()
