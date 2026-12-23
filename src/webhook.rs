use serde_json::json;
use std::{
    collections::HashMap,
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

/// Small asynchronous Discord webhook client with bounded retries and per-key duplicate suppression.
/// HTTP delivery runs on a dedicated background worker so the monitor loop is never blocked.
/// The URL is stored in a zeroizing buffer and never included in errors, logs, or payloads.
pub struct WebhookClient {
    url: Zeroizing<String>,
    min_interval: Duration,
    recent_keys: HashMap<String, Instant>,
    sender: Option<SyncSender<String>>,
    worker: Option<JoinHandle<()>>,
}

impl WebhookClient {
    pub fn new(url: String, min_interval: Duration) -> Self {
        let url = Zeroizing::new(url);
        let min_interval = min_interval.clamp(Duration::from_secs(1), Duration::from_secs(3600));
        let (sender, worker) = if !url.is_empty() && valid_webhook_url(&url) {
            let (tx, rx) = mpsc::sync_channel::<String>(32);
            let worker_url = url.clone();
            let handle = thread::Builder::new()
                .name("hoho-webhook".into())
                .spawn(move || {
                    let agent = ureq::AgentBuilder::new()
                        .timeout(Duration::from_secs(5))
                        .redirects(0)
                        .build();
                    while let Ok(body) = rx.recv() {
                        send_with_retries(&agent, &worker_url, &body);
                    }
                })
                .ok();
            (handle.as_ref().map(|_| tx), handle)
        } else {
            (None, None)
        };
        Self {
            url,
            min_interval,
            recent_keys: HashMap::new(),
            sender,
            worker,
        }
    }

    pub fn notify(&mut self, title: &str, description: &str, key: &str) -> bool {
        if self.url.is_empty() || !valid_webhook_url(&self.url) {
            return false;
        }
        let Some(sender) = &self.sender else {
            return false;
        };
        let now = Instant::now();
        let dedup_window = self.min_interval.max(Duration::from_secs(20));
        self.recent_keys
            .retain(|_, sent| now.duration_since(*sent) < dedup_window);
        if self.recent_keys.contains_key(key) {
            return false;
        }

        let payload = json!({
            "allowed_mentions": { "parse": [] },
            "embeds": [{
                "title": title.chars().take(250).collect::<String>(),
                "description": description.chars().take(4000).collect::<String>(),
                "color": 5793266,
                "footer": { "text": "Hoho Rejoiner" }
            }]
        });
        let body = match serde_json::to_string(&payload) {
            Ok(value) => value,
            Err(_) => return false,
        };

        if sender.try_send(body).is_ok() {
            self.recent_keys.insert(key.to_owned(), now);
            true
        } else {
            false
        }
    }
}

impl Drop for WebhookClient {
    fn drop(&mut self) {
        // Close channel so the worker drains queued messages (e.g. "Monitor stopped") and exits.
        drop(self.sender.take());
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn send_with_retries(agent: &ureq::Agent, url: &str, body: &str) -> bool {
    for attempt in 0..3 {
        match agent
            .post(url)
            .set("Content-Type", "application/json")
            .set(
                "User-Agent",
                concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
            )
            .send_string(body)
        {
            Ok(_) => return true,
            Err(ureq::Error::Status(429, response)) if attempt < 2 => {
                let header_delay = response
                    .header("Retry-After")
                    .and_then(|value| value.parse::<f64>().ok());
                let body_delay = response
                    .into_string()
                    .ok()
                    .and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok())
                    .and_then(|value| value.get("retry_after").and_then(|item| item.as_f64()));
                let delay = header_delay.or(body_delay).unwrap_or(1.0);
                if !delay.is_finite() || !(0.0..=3.0).contains(&delay) {
                    return false;
                }
                thread::sleep(Duration::from_secs_f64(delay.max(0.25)));
            }
            Err(ureq::Error::Status(code, _)) if (500..600).contains(&code) && attempt < 2 => {
                thread::sleep(Duration::from_millis(500 * (1_u64 << attempt)));
            }
            // Do not print transport errors: some HTTP libraries include request URLs.
            Err(_) => return false,
        }
    }
    false
}

pub fn valid_webhook_url(value: &str) -> bool {
    if value.len() > 2048 || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = if let Some((host, port)) = authority.rsplit_once(':') {
        if port != "443" || host.contains(':') {
            return false;
        }
        host
    } else {
        authority
    };
    let host = host.to_ascii_lowercase();
    if ![
        "discord.com",
        "discordapp.com",
        "canary.discord.com",
        "ptb.discord.com",
    ]
    .contains(&host.as_str())
    {
        return false;
    }
    let segments: Vec<&str> = path.split('/').collect();
    segments.len() == 4
        && segments[0] == "api"
        && segments[1] == "webhooks"
        && !segments[2].is_empty()
        && !segments[3].is_empty()
        && segments[2].bytes().all(|b| b.is_ascii_digit())
        && segments[3]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

#[cfg(test)]
mod tests {
    use super::{valid_webhook_url, WebhookClient};
    use std::time::Duration;

    #[test]
    fn accepts_only_discord_webhook_hosts_and_paths() {
        assert!(valid_webhook_url(
            "https://discord.com/api/webhooks/123/token"
        ));
        assert!(!valid_webhook_url(
            "https://discord.com.attacker.invalid/api/webhooks/123/token"
        ));
        assert!(!valid_webhook_url(
            "http://discord.com/api/webhooks/123/token"
        ));
        assert!(!valid_webhook_url(
            "https://discord.com/api/webhooks/abc/token"
        ));
        assert!(!valid_webhook_url(
            "https://user@discord.com/api/webhooks/123/token"
        ));
    }

    #[test]
    fn disabled_client_does_not_send() {
        let mut client = WebhookClient::new(String::new(), Duration::from_secs(4));
        assert!(!client.notify("title", "description", "key"));
    }
}
