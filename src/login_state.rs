//! Conservative, read-only classification of Roblox login UI hierarchy dumps.
//!
//! Raw hierarchy XML is parsed in memory and must never be logged or persisted.

use anyhow::{bail, Result};
use quick_xml::{events::Event, Reader};
use zeroize::Zeroizing;

const MAX_XML_BYTES: usize = 1_048_576;
const MAX_NODES: usize = 20_000;
const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    LikelyLoggedIn,
    LoggedOut,
    ChallengeRequired,
    NetworkError,
    Loading,
    Unknown,
}

impl LoginState {
    pub fn label(self) -> &'static str {
        match self {
            Self::LikelyLoggedIn => "Likely logged in (UI indicators only)",
            Self::LoggedOut => "Logged out",
            Self::ChallengeRequired => "Additional verification required",
            Self::NetworkError => "Network or connection error",
            Self::Loading => "Loading",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Default)]
struct NodeSignals {
    package_is_roblox: bool,
    package_present: bool,
    text: Zeroizing<String>,
    resource_id: Zeroizing<String>,
    class: Zeroizing<String>,
    password: bool,
}

impl NodeSignals {
    fn add(&mut self, key: &[u8], value: &str) {
        match key {
            b"package" => {
                self.package_present = true;
                self.package_is_roblox = value == "com.roblox.client";
            }
            b"text" | b"content-desc" => {
                if !self.text.is_empty() {
                    self.text.push(' ');
                }
                self.text.push_str(value);
            }
            b"resource-id" => {
                self.resource_id.push(' ');
                self.resource_id.push_str(value);
            }
            b"class" => {
                self.class.push(' ');
                self.class.push_str(value);
            }
            b"password" => self.password |= value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
}

/// Classify only strong, package-scoped UI evidence. Conflicting or incomplete
/// evidence deliberately returns Unknown. This is not proof of a server session.
pub fn classify(xml: &str) -> Result<LoginState> {
    if xml.is_empty() || xml.len() > MAX_XML_BYTES {
        bail!("UI hierarchy is empty or exceeds the safe size limit.");
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut depth = 0usize;
    let mut nodes = 0usize;
    let mut package_seen = false;
    let mut package_checked = false;
    let mut all_text = Zeroizing::new(String::new());
    let mut all_ids = Zeroizing::new(String::new());
    let mut all_classes = Zeroizing::new(String::new());
    let mut password_field = false;
    let mut edit_text_count = 0usize;
    let mut progress_indicator = false;

    macro_rules! collect_node {
        ($element:expr) => {{
            nodes += 1;
            if nodes > MAX_NODES {
                bail!("UI hierarchy contains too many elements.");
            }
            let mut signal = NodeSignals::default();
            for attribute in $element.attributes().with_checks(true) {
                let attribute =
                    attribute.map_err(|_| anyhow::anyhow!("Invalid UI hierarchy attribute."))?;
                let value = attribute
                    .decode_and_unescape_value(reader.decoder())
                    .map_err(|_| anyhow::anyhow!("Invalid UI hierarchy attribute encoding."))?;
                signal.add(attribute.key.as_ref(), &value);
            }
            if !package_checked && signal.package_present {
                package_seen = signal.package_is_roblox;
                package_checked = true;
            }
            password_field |= signal.password;
            edit_text_count += usize::from(
                signal.class.ends_with("EditText") || signal.class.contains(".EditText"),
            );
            progress_indicator |=
                signal.class.contains("ProgressBar") || signal.class.contains("ProgressIndicator");
            if !signal.text.is_empty() {
                all_text.push(' ');
                all_text.push_str(&signal.text);
            }
            if !signal.resource_id.is_empty() {
                all_ids.push(' ');
                all_ids.push_str(&signal.resource_id);
            }
            if !signal.class.is_empty() {
                all_classes.push(' ');
                all_classes.push_str(&signal.class);
            }
        }};
    }

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    bail!("UI hierarchy exceeds the safe nesting limit.");
                }
                collect_node!(element);
            }
            Ok(Event::Empty(element)) => collect_node!(element),
            Ok(Event::End(_)) => depth = depth.saturating_sub(1),
            Ok(Event::Eof) => break,
            Ok(
                Event::Decl(_)
                | Event::Comment(_)
                | Event::Text(_)
                | Event::CData(_)
                | Event::PI(_)
                | Event::DocType(_)
                | Event::GeneralRef(_),
            ) => {}
            Err(_) => bail!("UI hierarchy XML could not be parsed safely."),
        }
    }

    if !package_seen {
        return Ok(LoginState::Unknown);
    }

    let text = Zeroizing::new(all_text.to_ascii_lowercase());
    let ids = Zeroizing::new(all_ids.to_ascii_lowercase());
    let classes = Zeroizing::new(all_classes.to_ascii_lowercase());

    let challenge = [
        "captcha",
        "two-step verification",
        "two step verification",
        "verification code",
        "authenticator",
        "security code",
        "verify it's you",
        "verify your identity",
    ]
    .iter()
    .any(|phrase| text.contains(phrase) || ids.contains(phrase));
    if challenge {
        return Ok(LoginState::ChallengeRequired);
    }

    let network_error = [
        "network error",
        "connection error",
        "check your internet",
        "no internet connection",
        "unable to connect",
        "connection timed out",
    ]
    .iter()
    .any(|phrase| text.contains(phrase));
    if network_error {
        return Ok(LoginState::NetworkError);
    }

    let sign_in = ["sign in", "log in", "login"]
        .iter()
        .any(|phrase| text.contains(phrase) || ids.contains(phrase));
    let sign_out = ["sign out", "log out", "logout"]
        .iter()
        .any(|phrase| text.contains(phrase) || ids.contains(phrase));
    let has_password_control = password_field
        || (classes.contains("edittext")
            && (ids.contains("password") || text.contains("password")));
    if sign_in && has_password_control && edit_text_count >= 2 {
        return Ok(LoginState::LoggedOut);
    }

    let authenticated_navigation = ["friends", "avatar", "robux"]
        .iter()
        .filter(|marker| text.contains(**marker) || ids.contains(**marker))
        .count();
    if sign_out && authenticated_navigation >= 1 {
        return Ok(LoginState::LikelyLoggedIn);
    }

    if progress_indicator || text.contains("loading") {
        return Ok(LoginState::Loading);
    }

    Ok(LoginState::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hierarchy(nodes: &str) -> String {
        format!(
            r#"<hierarchy><node package="com.roblox.client" class="android.view.ViewGroup">{nodes}</node></hierarchy>"#
        )
    }

    #[test]
    fn detects_explicit_login_form_only_with_password_and_two_fields() {
        let xml = hierarchy(
            r#"<node class="android.widget.EditText" text="Username"/><node class="android.widget.EditText" password="true"/><node class="android.widget.Button" text="Log In"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LoggedOut);
    }

    #[test]
    fn detects_challenge_before_other_login_signals() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Enter verification code"/><node class="android.widget.EditText" password="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::ChallengeRequired);
    }

    #[test]
    fn detects_network_error_only_from_specific_phrases() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Check your internet connection"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::NetworkError);
    }

    #[test]
    fn likely_logged_in_requires_sign_out_and_authenticated_navigation() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Friends"/><node class="android.widget.Button" text="Log Out"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LikelyLoggedIn);
    }

    #[test]
    fn generic_play_button_is_not_authentication_evidence() {
        let xml = hierarchy(r#"<node class="android.widget.Button" text="Play"/>"#);
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn rejects_hierarchy_without_roblox_package_identity() {
        let xml = r#"<hierarchy><node package="com.android.settings" text="Sign In"/></hierarchy>"#;
        assert_eq!(classify(xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn rejects_empty_oversized_and_malformed_hierarchies() {
        assert!(classify("").is_err());
        assert!(classify(&"x".repeat(MAX_XML_BYTES + 1)).is_err());
        assert!(classify("<hierarchy><node").is_err());
    }
}
