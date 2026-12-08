import unittest
from unittest.mock import Mock, patch

from core import webhook


class WebhookTests(unittest.TestCase):
    def setUp(self):
        webhook._last_sent = None
        webhook._last_keys.clear()
        webhook.set_min_interval(1.0)

    @patch("core.webhook.requests.post")
    def test_first_notification_is_not_suppressed(self, post):
        post.return_value = Mock(status_code=204, headers={})
        sent = webhook.send_webhook(
            "https://discord.com/api/webhooks/123/token",
            content="@everyone status",
            dedupe_key="status",
        )
        self.assertTrue(sent)
        payload = post.call_args.kwargs["json"]
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        self.assertEqual(post.call_args.kwargs["allow_redirects"], False)

    @patch("core.webhook.requests.post")
    def test_duplicate_successful_notification_is_suppressed(self, post):
        post.return_value = Mock(status_code=204, headers={})
        url = "https://discord.com/api/webhooks/123/token"
        self.assertTrue(webhook.send_webhook(url, content="ok", dedupe_key="same"))
        self.assertFalse(webhook.send_webhook(url, content="ok", dedupe_key="same"))
        self.assertEqual(post.call_count, 1)

    @patch("core.webhook.time.sleep")
    @patch("core.webhook.requests.post")
    def test_429_retries_after_server_delay(self, post, sleep):
        limited = Mock(status_code=429, headers={"Retry-After": "0.5"})
        limited.json.return_value = {"retry_after": 1.0}
        accepted = Mock(status_code=204, headers={})
        post.side_effect = [limited, accepted]
        result = webhook.send_webhook(
            "https://discord.com/api/webhooks/123/token",
            content="retry",
            dedupe_key="retry",
        )
        self.assertTrue(result)
        sleep.assert_called_once_with(0.5)
        self.assertEqual(post.call_count, 2)

    def test_non_discord_url_is_rejected_without_request(self):
        with patch("core.webhook.requests.post") as post:
            self.assertFalse(webhook.send_webhook("https://example.com/api/webhooks/1/x"))
            post.assert_not_called()


if __name__ == "__main__":
    unittest.main()
