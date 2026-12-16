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
    ExperienceDisconnected,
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
            Self::ExperienceDisconnected => "Disconnected from Roblox experience",
            Self::NetworkError => "Network or connection error",
            Self::Loading => "Loading",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Default)]
struct UiNode {
    parent: Option<usize>,
    package_present: bool,
    package_is_roblox: bool,
    text: Zeroizing<String>,
    content_desc: Zeroizing<String>,
    resource_id: Zeroizing<String>,
    class: Zeroizing<String>,
    password: bool,
    clickable: bool,
}

impl UiNode {
    fn add(&mut self, key: &[u8], value: &str) {
        match key {
            b"package" => {
                self.package_present = true;
                self.package_is_roblox = value == "com.roblox.client";
            }
            b"text" => self.text.push_str(&value.to_ascii_lowercase()),
            b"content-desc" => self.content_desc.push_str(&value.to_ascii_lowercase()),
            b"resource-id" => self.resource_id.push_str(&value.to_ascii_lowercase()),
            b"class" => self.class.push_str(&value.to_ascii_lowercase()),
            b"password" => self.password |= value.eq_ignore_ascii_case("true"),
            b"clickable" => self.clickable |= value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    fn has_label(&self, markers: &[&str]) -> bool {
        contains_any(&self.text, markers) || contains_any(&self.content_desc, markers)
    }

    fn is_button(&self) -> bool {
        self.clickable || self.class.contains("button")
    }

    fn is_edit_text(&self) -> bool {
        self.class.ends_with("edittext") || self.class.contains(".edittext")
    }

    fn has_password_evidence(&self) -> bool {
        self.password || self.resource_id.contains("password")
    }
}

fn contains_any(value: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| value.contains(marker))
}

/// Classify strong, package-scoped UI evidence while retaining node boundaries.
/// Conflicting or incomplete evidence deliberately returns Unknown. This is
/// not proof of a live Roblox server session.
pub fn classify(xml: &str) -> Result<LoginState> {
    if xml.is_empty() || xml.len() > MAX_XML_BYTES {
        bail!("UI hierarchy is empty or exceeds the safe size limit.");
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut depth = 0usize;
    let mut stack: Vec<usize> = Vec::new();
    let mut nodes: Vec<UiNode> = Vec::new();
    let mut package_checked = false;
    let mut package_is_roblox = false;

    macro_rules! collect_node {
        ($element:expr, $parent:expr) => {{
            if nodes.len() >= MAX_NODES {
                bail!("UI hierarchy contains too many elements.");
            }
            let mut node = UiNode {
                parent: $parent,
                ..UiNode::default()
            };
            for attribute in $element.attributes().with_checks(true) {
                let attribute =
                    attribute.map_err(|_| anyhow::anyhow!("Invalid UI hierarchy attribute."))?;
                let value = attribute
                    .decode_and_unescape_value(reader.decoder())
                    .map_err(|_| anyhow::anyhow!("Invalid UI hierarchy attribute encoding."))?;
                let value = Zeroizing::new(value.into_owned());
                node.add(attribute.key.as_ref(), &value);
            }
            if !package_checked && node.package_present {
                package_is_roblox = node.package_is_roblox;
                package_checked = true;
            }
            nodes.push(node);
            nodes.len() - 1
        }};
    }

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    bail!("UI hierarchy exceeds the safe nesting limit.");
                }
                let index = collect_node!(element, stack.last().copied());
                stack.push(index);
            }
            Ok(Event::Empty(element)) => {
                let _ = collect_node!(element, stack.last().copied());
            }
            Ok(Event::End(_)) => {
                depth = depth.saturating_sub(1);
                stack.pop();
            }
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

    if !package_checked || !package_is_roblox {
        return Ok(LoginState::Unknown);
    }

    let challenge_markers = [
        "captcha",
        "verification",
        "two_step",
        "two-step",
        "twofactor",
        "security_code",
        "authenticator",
    ];
    let challenge_phrases = [
        "captcha",
        "two-step verification",
        "two step verification",
        "verification code",
        "authenticator",
        "security code",
        "verify it's you",
        "verify your identity",
    ];
    let challenge = nodes.iter().enumerate().any(|(index, node)| {
        if contains_any(&node.resource_id, &challenge_markers) {
            return true;
        }
        if !node.has_label(&challenge_phrases) {
            return false;
        }
        let is_challenge_surface =
            node.class.contains("webview") || node.class.contains("textview");
        let has_related_control = nodes.iter().any(|candidate| {
            candidate.parent == node.parent && (candidate.is_edit_text() || candidate.is_button())
        });
        is_challenge_surface && (has_related_control || index == 0)
    });
    if challenge {
        return Ok(LoginState::ChallengeRequired);
    }

    // Explicit Roblox experience-disconnect evidence is stronger than a
    // generic network warning. Keep this separate so the monitor can later
    // distinguish a lost game session from an app/process failure.
    let disconnect_phrases = [
        "lost connection to the game server",
        "lost connection to game server",
        "error code: 277",
        "error code 277",
        "error 277",
        "disconnected from the game",
        "disconnected from this experience",
    ];
    let experience_disconnected = nodes.iter().any(|node| {
        (node.class.contains("textview") || node.class.contains("webview"))
            && node.has_label(&disconnect_phrases)
    });
    if experience_disconnected {
        return Ok(LoginState::ExperienceDisconnected);
    }

    let network_phrases = [
        "network error",
        "connection error",
        "check your internet",
        "no internet connection",
        "unable to connect",
        "connection timed out",
    ];
    let network_error = nodes.iter().any(|node| {
        contains_any(&node.resource_id, &["network_error", "connection_error"])
            || (node.class.contains("textview") || node.class.contains("webview"))
                && node.has_label(&network_phrases)
    });
    if network_error {
        return Ok(LoginState::NetworkError);
    }

    let sign_in_markers = ["sign in", "log in", "login"];
    let sign_in_ids = ["login", "sign_in", "signin"];
    let login_form = nodes.iter().any(|button| {
        if !button.is_button()
            || !(button.has_label(&sign_in_markers)
                || contains_any(&button.resource_id, &sign_in_ids))
        {
            return false;
        }

        let related_fields = nodes
            .iter()
            .filter(|field| field.parent == button.parent && field.is_edit_text());
        let mut field_count = 0;
        let mut has_password = false;
        for field in related_fields {
            field_count += 1;
            has_password |= field.has_password_evidence();
        }
        field_count >= 2 && has_password
    });
    if login_form {
        return Ok(LoginState::LoggedOut);
    }

    let sign_out_markers = ["sign out", "log out", "logout"];
    let sign_out_ids = ["logout", "sign_out", "signout"];
    let sign_out_control = nodes.iter().any(|node| {
        node.is_button()
            && (node.has_label(&sign_out_markers) || contains_any(&node.resource_id, &sign_out_ids))
    });
    let authenticated_navigation = nodes.iter().any(|node| {
        node.has_label(&["friends", "avatar", "robux"])
            || contains_any(
                &node.resource_id,
                &["friends", "avatar", "robux", "navigation"],
            )
    });
    if sign_out_control && authenticated_navigation {
        return Ok(LoginState::LikelyLoggedIn);
    }

    if nodes.iter().any(|node| {
        node.class.contains("progressbar")
            || node.class.contains("progressindicator")
            || node.has_label(&["loading"])
    }) {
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
            r#"<node class="android.widget.EditText" text="Username"/><node class="android.widget.EditText" password="true"/><node class="android.widget.Button" text="Log In" clickable="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LoggedOut);
    }

    #[test]
    fn ignores_login_words_outside_a_login_control() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="My login guide"/><node class="android.widget.EditText" password="true"/><node class="android.widget.EditText" text="Bio"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn does_not_combine_login_button_and_password_fields_from_separate_containers() {
        let xml = hierarchy(
            r#"<node class="android.view.ViewGroup"><node class="android.widget.EditText" text="Username"/><node class="android.widget.EditText" password="true"/></node><node class="android.view.ViewGroup"><node class="android.widget.Button" text="Log In" clickable="true"/></node>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn detects_challenge_before_other_login_signals() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Enter verification code"/><node class="android.widget.EditText" password="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::ChallengeRequired);
    }

    #[test]
    fn detects_challenge_from_locale_independent_resource_id() {
        let xml = hierarchy(
            r#"<node class="android.webkit.WebView" resource-id="com.roblox.client:id/captcha_container"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::ChallengeRequired);
    }

    #[test]
    fn detects_explicit_roblox_experience_disconnect_messages() {
        let old_message = hierarchy(
            r#"<node class="android.widget.TextView" text="Lost connection to the game server, please reconnect"/>"#,
        );
        let error_code = hierarchy(
            r#"<node class="android.widget.TextView" text="Error Code: 277"/>"#,
        );
        assert_eq!(
            classify(&old_message).unwrap(),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify(&error_code).unwrap(),
            LoginState::ExperienceDisconnected
        );
    }

    #[test]
    fn generic_disconnect_wording_is_not_enough_to_claim_experience_disconnect() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Your device was disconnected"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn detects_network_error_only_from_specific_node_evidence() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Check your internet connection"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::NetworkError);
    }

    #[test]
    fn likely_logged_in_requires_sign_out_control_and_authenticated_navigation() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Friends"/><node class="android.widget.Button" text="Log Out" clickable="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LikelyLoggedIn);
    }

    #[test]
    fn generic_play_button_is_not_authentication_evidence() {
        let xml = hierarchy(r#"<node class="android.widget.Button" text="Play"/>"#);
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn generic_native_alert_without_state_markers_remains_unknown() {
        let xml = hierarchy(
            r#"<node class="android.widget.ScrollView" resource-id="com.roblox.client:id/scrollView"><node class="android.widget.TextView" resource-id="com.roblox.client:id/alertTitle"/><node class="android.widget.TextView" resource-id="android:id/message"/></node><node class="android.widget.LinearLayout" resource-id="com.roblox.client:id/buttonPanel"><node class="android.widget.Button" resource-id="android:id/button1" clickable="true"/></node>"#,
        );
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
