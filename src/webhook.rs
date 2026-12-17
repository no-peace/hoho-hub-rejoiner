use serde_json::json;
use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};

const MAX_RECENT_KEYS: usize = 256;
const DEDUPE_WINDOW: Duration = Duration::from_secs(20);

/// Small synchronous Discord webhook client with bounded retries and duplicate suppression.
/// The URL is never included in errors, logs, or notification payloads.
pub struct WebhookClient {
    url: String,
    min_interval: Duration,
    agent: ureq::Agent,
    last_sent: Option<Instant>,
    recent_keys: HashMap<String, Instant>,
}

impl WebhookClient {
    pub fn new(url: String, min_interval: Duration) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(5))
            .redirects(0)
            .build();
        Self {
            url,
            min_interval: min_interval.clamp(Duration::from_secs(1), Duration::from_secs(3600)),
            agent,
            last_sent: None,
            recent_keys: HashMap::new(),
        }
    }

    pub fn notify(&mut self, title: &str, description: &str, key: &str) -> bool {
        if self.url.is_empty() || !valid_webhook_url(&self.url) {
            return false;
        }
        let now = Instant::now();
        if self
            .last_sent
            .is_some_and(|last| now.duration_since(last) < self.min_interval)
        {
            return false;
        }
        self.recent_keys
            .retain(|_, sent| now.duration_since(*sent) < DEDUPE_WINDOW);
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

        for attempt in 0..3 {
            match self
                .agent
                .post(&self.url)
                .set("Content-Type", "application/json")
                .set(
                    "User-Agent",
                    concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
                )
                .send_string(&body)
            {
                Ok(_) => {
                    let sent = Instant::now();
                    self.last_sent = Some(sent);
                    record_recent_key(&mut self.recent_keys, key, sent);
                    return true;
                }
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
                    if !delay.is_finite() || delay > 3.0 || delay < 0.0 {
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
}

fn record_recent_key(recent_keys: &mut HashMap<String, Instant>, key: &str, sent: Instant) {
    if !recent_keys.contains_key(key) && recent_keys.len() >= MAX_RECENT_KEYS {
        if let Some(oldest) = recent_keys
            .iter()
            .min_by_key(|entry| *entry.1)
            .map(|entry| entry.0.clone())
        {
            recent_keys.remove(&oldest);
        }
    }
    recent_keys.insert(key.to_owned(), sent);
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
    use super::{record_recent_key, valid_webhook_url, WebhookClient, MAX_RECENT_KEYS};
    use std::{
        collections::HashMap,
        time::{Duration, Instant},
    };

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

    #[test]
    fn caps_recent_dedupe_keys_and_evicts_oldest() {
        let start = Instant::now();
        let mut recent = HashMap::new();
        for index in 0..(MAX_RECENT_KEYS + 1) {
            record_recent_key(
                &mut recent,
                &format!("key-{index}"),
                start + Duration::from_millis(index as u64),
            );
        }
        assert_eq!(recent.len(), MAX_RECENT_KEYS);
        assert!(!recent.contains_key("key-0"));
        assert!(recent.contains_key(&format!("key-{MAX_RECENT_KEYS}")));
    }
}
