//! Conservative, read-only classification of Roblox UI / OCR text.
//!
//! Raw hierarchy XML and OCR text are parsed in memory and must never be logged or persisted.

#[cfg(windows)]
use anyhow::{bail, Result};
#[cfg(windows)]
use quick_xml::{events::Event, Reader, XmlVersion};
use zeroize::Zeroizing;

#[cfg(windows)]
const MAX_XML_BYTES: usize = 1_048_576;
#[cfg(windows)]
const MAX_NODES: usize = 20_000;
#[cfg(windows)]
const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    #[cfg_attr(not(windows), allow(dead_code))]
    LikelyLoggedIn,
    LoggedOut,
    ChallengeRequired,
    ExperienceDisconnected,
    ExperienceKicked,
    ExperienceBanned,
    ExperienceActive,
    HomeScreen,
    Backgrounded,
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
            Self::ExperienceKicked => "Kicked from Roblox experience",
            Self::ExperienceBanned => "Banned from Roblox experience",
            Self::ExperienceActive => "Likely inside a Roblox experience (visual text evidence)",
            Self::HomeScreen => "Roblox Home screen (not in experience)",
            Self::Backgrounded => "Not in foreground (crashed or backgrounded)",
            Self::NetworkError => "Network or connection error",
            Self::Loading => "Loading",
            Self::Unknown => "Unknown",
        }
    }
}

#[cfg(windows)]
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
    children: SiblingSummary,
}

#[cfg(windows)]
impl UiNode {
    fn add(&mut self, key: &[u8], value: &str, expected_package: &str) {
        match key {
            b"package" => {
                self.package_present = true;
                self.package_is_roblox = value == expected_package;
            }
            b"text" => self.text.push_str(&value.to_lowercase()),
            b"content-desc" => self.content_desc.push_str(&value.to_lowercase()),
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

fn contains_word(value: &str, word: &str) -> bool {
    value
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|token| token == word)
}

const BAN_CODES: &[u32] = &[267, 600];
const KICK_CODES: &[u32] = &[268];
const DISCONNECT_CODES: &[u32] = &[
    256, 257, 260, 261, 262, 264, 266, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 291,
    292, 517, 529, 769, 772, 1026,
];
const NETWORK_CODES: &[u32] = &[610];

fn is_known_roblox_error_code(code: u32) -> bool {
    BAN_CODES.contains(&code)
        || KICK_CODES.contains(&code)
        || DISCONNECT_CODES.contains(&code)
        || NETWORK_CODES.contains(&code)
}

fn classify_error_codes(codes: &[u32]) -> Option<LoginState> {
    if codes.iter().any(|code| BAN_CODES.contains(code)) {
        return Some(LoginState::ExperienceBanned);
    }
    if codes.iter().any(|code| KICK_CODES.contains(code)) {
        return Some(LoginState::ExperienceKicked);
    }
    if codes.iter().any(|code| DISCONNECT_CODES.contains(code)) {
        return Some(LoginState::ExperienceDisconnected);
    }
    if codes.iter().any(|code| NETWORK_CODES.contains(code)) {
        return Some(LoginState::NetworkError);
    }
    None
}

fn normalize_text_for_classification(text: &str) -> Zeroizing<String> {
    let mut normalized = Zeroizing::new(String::with_capacity(text.len()));
    let mut pending_space = false;
    for character in text.chars() {
        if character.is_whitespace() {
            pending_space = !normalized.is_empty();
        } else {
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            for lower in character.to_lowercase() {
                normalized.push(lower);
            }
        }
    }
    normalized
}

fn parse_ocr_error_code_token(token: &str) -> Option<u32> {
    if !(3..=4).contains(&token.len()) {
        return None;
    }
    let mut digits = [0u8; 4];
    let mut real_digits = 0usize;
    for (idx, ch) in token.chars().enumerate() {
        if idx >= 4 {
            return None;
        }
        let mapped = match ch {
            '0'..='9' => {
                real_digits += 1;
                ch as u8
            }
            'o' | 'O' => b'0',
            'l' | 'I' | '|' => b'1',
            _ => return None,
        };
        digits[idx] = mapped;
    }
    if real_digits == 0 {
        return None;
    }
    let parsed = std::str::from_utf8(&digits[..token.len()])
        .ok()?
        .parse::<u32>()
        .ok()?;
    is_known_roblox_error_code(parsed).then_some(parsed)
}

fn push_unique_code(codes: &mut Vec<u32>, code: u32) {
    if !codes.contains(&code) {
        codes.push(code);
    }
}

fn read_code_after_separator(rest: &str, require_closing_bracket: bool) -> Option<u32> {
    let mut chars = rest.char_indices().peekable();
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_whitespace() || matches!(ch, ':' | '：' | ';' | '.' | '-' | '#' | '=') {
            chars.next();
        } else {
            break;
        }
    }
    let start = chars.peek()?.0;
    let mut end = start;
    while let Some(&(idx, ch)) = chars.peek() {
        if ch.is_ascii_alphanumeric() || ch == '|' {
            end = idx + ch.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    let token = &rest[start..end];
    if require_closing_bracket {
        while let Some(&(_, ch)) = chars.peek() {
            if ch.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
        let next_ch = chars.peek().map(|&(_, ch)| ch)?;
        if !matches!(next_ch, ')' | '）' | ']') {
            return None;
        }
    }
    parse_ocr_error_code_token(token)
}

/// Extract known Roblox error codes from normalized (lowercased) OCR or UI text.
///
/// Language-agnostic strategy:
/// 1. Matches English, OCR-noisy English, and localized error-code labels
///    (e.g., `Error Code: 277`, `Código de error: 277`, `Код ошибки: 268`,
///    `Mã lỗi: 278`, `错误代码: 277`).
/// 2. Matches universal Roblox parenthetical modal footers (`: 277)`, `：268）`)
///    so non-Latin modals still classify even when an English OCR engine garbles
///    the localized label text before the colon.
fn extract_error_codes(normalized: &str) -> Vec<u32> {
    const LABEL_PREFIXES: &[&str] = &[
        "error code",
        "errorcode",
        "err0r code",
        "error c0de",
        "код ошибки",
        "код помилки",
        "código de error",
        "codigo de error",
        "código de erro",
        "codigo de erro",
        "code d'erreur",
        "code d’erreur",
        "code erreur",
        "fehlercode",
        "codice di errore",
        "codice errore",
        "hata kodu",
        "kode kesalahan",
        "kod ralat",
        "mã lỗi",
        "ma loi",
        "kod błędu",
        "kod bledu",
        "错误代码",
        "錯誤代碼",
        "エラーコード",
        "오류 코드",
        "รหัสข้อผิดพลาด",
        "رمز الخطأ",
        "code",
        "error",
    ];

    let mut codes = Vec::new();

    for &prefix in LABEL_PREFIXES {
        let mut search_start = 0;
        while let Some(rel_idx) = normalized[search_start..].find(prefix) {
            let abs_idx = search_start + rel_idx;
            let after_idx = abs_idx + prefix.len();
            search_start = after_idx;

            // Prevent partial word matches like "barcode: 277" or "encode 277".
            if prefix.chars().next().is_some_and(char::is_alphabetic) {
                if let Some(prev) = normalized[..abs_idx].chars().next_back() {
                    if prev.is_alphanumeric() {
                        continue;
                    }
                }
            }

            let rest = &normalized[after_idx..];
            // For standalone "code" or "error", require a word boundary right after the label.
            if matches!(prefix, "code" | "error") {
                if let Some(next_ch) = rest.chars().next() {
                    if next_ch.is_alphabetic() {
                        continue;
                    }
                }
            }
            if let Some(code) = read_code_after_separator(rest, false) {
                push_unique_code(&mut codes, code);
            }
        }
    }

    // Universal Roblox modal footer fallback: `(... : 277)` or `(... ：277）`
    // Ignore pure-digit tokens before colons (like timestamps `1:277` or `12:277`),
    // while still accepting mixed alphanumeric OCR garble like `OUJV16KV1: 267)`.
    for (idx, ch) in normalized.char_indices() {
        if !matches!(ch, ':' | '：' | ';') {
            continue;
        }
        let before = &normalized[..idx];
        let token_start = before
            .rfind(|c: char| !c.is_alphanumeric())
            .map(|pos| pos + before[pos..].chars().next().map_or(1, char::len_utf8))
            .unwrap_or(0);
        let prev_token = &before[token_start..];
        if !prev_token.is_empty() && prev_token.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let rest = &normalized[idx + ch.len_utf8()..];
        if let Some(code) = read_code_after_separator(rest, true) {
            push_unique_code(&mut codes, code);
        }
    }

    // Sparse non-Latin OCR fallback: when English-only OCR (WinRT en-US or
    // Tesseract eng) reads a CJK/Thai/Arabic Roblox modal like `(错误代码: 277)`,
    // it often drops the non-Latin label and colon completely, leaving only
    // `277)`. Accept a known error code immediately before `)` / `）` / `]`
    // ONLY when the screen has very few ASCII words (< 3) and the token is not
    // preceded by `(` (`HP (277)`) or `digit:` (`1:277`).
    if codes.is_empty() {
        let ascii_word_count = normalized
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| w.len() >= 2 && w.bytes().any(|b| b.is_ascii_alphabetic()))
            .count();
        if ascii_word_count < 3 {
            for (close_idx, close_ch) in normalized.char_indices() {
                if !matches!(close_ch, ')' | '）' | ']') {
                    continue;
                }
                let before = normalized[..close_idx].trim_end();
                let token_start = before
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '|'))
                    .map(|idx| idx + before[idx..].chars().next().map_or(1, char::len_utf8))
                    .unwrap_or(0);
                let token = &before[token_start..];
                let prefix = before[..token_start].trim_end();
                if prefix
                    .chars()
                    .next_back()
                    .is_some_and(|prev| matches!(prev, '(' | '（' | '[' | ':'))
                {
                    continue;
                }
                if let Some(code) = parse_ocr_error_code_token(token) {
                    push_unique_code(&mut codes, code);
                }
            }
        }
    }

    codes
}

/// Shared disconnect-screen phrase markers for UI hierarchy and OCR classification.
/// Numeric Roblox error codes (264, 266, 267, 268, 270, 272, 273, 275, 277, 278,
/// 279, 517, 529, 600, 610, 1026) are handled first by `extract_error_codes()`
/// with word-boundary guards so words like "barcode: 277" cannot false-positive.
const DISCONNECT_MARKERS: &[&str] = &[
    "lost connection to the game server",
    "lost connection to game server",
    "lost connection due to",
    "disconnected for being idle",
    "disconnected from the game",
    "disconnected from this experience",
    "you were disconnected from this experience",
    "roblox has stopped",
    "left the game",
];

#[cfg(windows)]
#[derive(Default)]
struct SiblingSummary {
    edit_text_count: usize,
    has_password: bool,
    has_button: bool,
}

#[cfg(windows)]
impl SiblingSummary {
    fn include(&mut self, node: &UiNode) {
        if node.is_edit_text() {
            self.edit_text_count = self.edit_text_count.saturating_add(1);
            self.has_password |= node.has_password_evidence();
        }
        self.has_button |= node.is_button();
    }
}

/// Classify strong, package-scoped UI evidence while retaining node boundaries.
/// Conflicting or incomplete evidence deliberately returns Unknown. This is
/// not proof of a live Roblox server session.
#[cfg(windows)]
pub fn classify(xml: &str, expected_package: &str) -> Result<LoginState> {
    if xml.is_empty() || xml.len() > MAX_XML_BYTES {
        bail!("UI hierarchy is empty or exceeds the safe size limit.");
    }
    if expected_package.is_empty() {
        return Ok(LoginState::Unknown);
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut depth = 0usize;
    let mut stack: Vec<usize> = Vec::new();
    let mut nodes: Vec<UiNode> = Vec::new();
    let mut package_checked = false;
    let mut package_is_roblox = false;
    // Child-control summaries live on each parent node. This avoids a separate
    // HashMap allocation and a second pass over every node after XML parsing.
    let mut root_siblings = SiblingSummary::default();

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
                    .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
                    .map_err(|_| anyhow::anyhow!("Invalid UI hierarchy attribute encoding."))?;
                let value = Zeroizing::new(value.into_owned());
                node.add(attribute.key.as_ref(), &value, expected_package);
            }
            if !package_checked && node.package_present {
                package_is_roblox = node.package_is_roblox;
                package_checked = true;
            }
            if let Some(parent_index) = node.parent {
                nodes[parent_index].children.include(&node);
            } else {
                root_siblings.include(&node);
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
        let summary = node
            .parent
            .map(|parent| &nodes[parent].children)
            .unwrap_or(&root_siblings);
        let has_related_control = summary.edit_text_count > 0 || summary.has_button;
        is_challenge_surface && (has_related_control || index == 0)
    });
    if challenge {
        return Ok(LoginState::ChallengeRequired);
    }

    // Language-agnostic error-code-first classification across visible text/webview
    // nodes. Numeric Roblox error codes survive localized modals without requiring
    // English phrases ("banned", "kicked", "lost connection").
    let mut hierarchy_codes = Vec::new();
    for node in &nodes {
        if !(node.class.contains("textview") || node.class.contains("webview")) {
            continue;
        }
        if !node.text.is_empty() {
            for code in extract_error_codes(&node.text) {
                push_unique_code(&mut hierarchy_codes, code);
            }
        }
        if !node.content_desc.is_empty() {
            for code in extract_error_codes(&node.content_desc) {
                push_unique_code(&mut hierarchy_codes, code);
            }
        }
    }
    if let Some(state) = classify_error_codes(&hierarchy_codes) {
        return Ok(state);
    }

    // Secondary English phrase classification when no numeric error code is present.
    let ban_phrases = [
        "banned from this experience",
        "you have been banned",
        "you are banned",
        "permanently banned",
        "temporarily banned",
    ];
    let experience_banned = nodes.iter().any(|node| {
        (node.class.contains("textview") || node.class.contains("webview"))
            && node.has_label(&ban_phrases)
    });
    if experience_banned {
        return Ok(LoginState::ExperienceBanned);
    }

    let kick_phrases = [
        "you were kicked",
        "you were kicked from this experience",
        "you have been kicked from this experience",
        "kicked by the experience",
        "kicked from this experience",
        "kicked from the game",
        "unexpected client behavior",
    ];
    let experience_kicked = nodes.iter().any(|node| {
        (node.class.contains("textview") || node.class.contains("webview"))
            && node.has_label(&kick_phrases)
    });
    if experience_kicked {
        return Ok(LoginState::ExperienceKicked);
    }

    // Explicit Roblox experience-disconnect evidence is stronger than a
    // generic network warning. Keep this separate so the monitor can later
    // distinguish a lost game session from an app/process failure.
    // Marker list must stay in sync with classify_ocr() disconnect_markers.
    let disconnect_phrases = DISCONNECT_MARKERS;
    let experience_disconnected = nodes.iter().any(|node| {
        (node.class.contains("textview") || node.class.contains("webview"))
            && node.has_label(disconnect_phrases)
    }) || nodes.iter().any(|node| {
        let blob = format!("{} {}", node.text.as_str(), node.content_desc.as_str());
        contains_word(&blob, "disconnected")
            && (blob.contains("check your internet")
                || blob.contains("reconnect")
                || blob.contains("try again")
                || blob.contains("unknown error")
                || blob.contains("error code")
                || blob.contains("code:")
                || contains_word(&blob, "leave"))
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

        let summary = button
            .parent
            .map(|parent| &nodes[parent].children)
            .unwrap_or(&root_siblings);
        summary.edit_text_count >= 2 && summary.has_password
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

/// Classify OCR text from the foreground Roblox display. This is deliberately
/// conservative: active-session evidence requires gameplay-like content, while
/// recovery-grade disconnect evidence prefers language-agnostic Roblox error codes
/// first and falls back to explicit English modal phrases.
pub fn classify_ocr(text: &str) -> LoginState {
    if text.is_empty() || text.len() > 32 * 1024 {
        return LoginState::Unknown;
    }

    let normalized = normalize_text_for_classification(text);
    if normalized.is_empty() {
        return LoginState::Unknown;
    }

    // Error-code-first classification works across localized Roblox UIs without
    // requiring English sentences.
    let codes = extract_error_codes(&normalized);
    if let Some(state) = classify_error_codes(&codes) {
        return state;
    }

    let challenge_markers = [
        "captcha",
        "two-step verification",
        "two step verification",
        "verification code",
        "verify it's you",
        "verify your identity",
        "security code",
        "authenticator",
    ];
    if contains_any(&normalized, &challenge_markers) {
        return LoginState::ChallengeRequired;
    }

    let ban_markers = [
        "banned from this experience",
        "you have been banned",
        "you are banned",
        "permanently banned",
        "temporarily banned",
    ];
    if contains_any(&normalized, &ban_markers) {
        return LoginState::ExperienceBanned;
    }

    let kick_markers = [
        "you were kicked",
        "you were kicked from this experience",
        "you have been kicked from this experience",
        "kicked by the experience",
        "kicked from this experience",
        "kicked from the game",
        "unexpected client behavior",
    ];
    if contains_any(&normalized, &kick_markers) {
        return LoginState::ExperienceKicked;
    }

    let disconnect_markers = DISCONNECT_MARKERS;
    if contains_any(&normalized, disconnect_markers)
        || (contains_word(&normalized, "disconnected")
            && (normalized.contains("check your internet")
                || normalized.contains("reconnect")
                || normalized.contains("try again")
                || normalized.contains("unknown error")
                || normalized.contains("error code")
                || normalized.contains("code:")
                || contains_word(&normalized, "leave")))
    {
        return LoginState::ExperienceDisconnected;
    }

    let network_markers = [
        "network error",
        "connection error",
        "check your internet connection",
        "no internet connection",
        "unable to connect",
        "failed to connect to the game server",
        "connection timed out",
    ];
    if contains_any(&normalized, &network_markers) {
        return LoginState::NetworkError;
    }

    let loading_markers = [
        "loading data",
        "loading map",
        "loading assets",
        "downloading assets",
        "joining server",
        "joining experience",
        "connecting to server",
        "teleporting",
        "please wait",
    ];
    let has_loading_word = normalized
        .split(|character: char| !character.is_ascii_alphanumeric())
        .any(|word| word == "loading");
    if has_loading_word || contains_any(&normalized, &loading_markers) {
        return LoginState::Loading;
    }

    let sign_in = normalized.contains("log in") || normalized.contains("sign in");
    if sign_in
        && (normalized.contains("username")
            || normalized.contains("password")
            || normalized.contains("forgot password"))
    {
        return LoginState::LoggedOut;
    }

    // Roblox's Home/Charts/Discover navigation (and Roblox-VNG migration prompts)
    // mean Roblox is sitting outside any experience. Two independent navigation
    // markers (or an explicit Roblox-VNG popup) classify as HomeScreen so the
    // monitor can auto-rejoin after consecutive confirmations past startup grace.
    // Match single-word navigation labels on token boundaries so words like
    // "homework", "homestead", or "flowcharts" do not collide with "home"/"charts".
    if normalized.contains("roblox is now roblox-vng")
        || normalized.contains("go to roblox-vng app")
    {
        return LoginState::HomeScreen;
    }
    let home_phrase_markers = ["search games", "recommended for you", "continue playing"];
    let home_word_markers = [
        "discover",
        "home",
        "charts",
        "avatar",
        "robux",
        "friends",
        "marketplace",
        "messages",
        "profile",
    ];
    let mut home_marker_count = home_phrase_markers
        .iter()
        .filter(|marker| normalized.contains(**marker))
        .count();
    let mut seen_home_words = [false; 9];
    for word in normalized.split(|character: char| !character.is_ascii_alphanumeric()) {
        if let Some(index) = home_word_markers.iter().position(|marker| *marker == word) {
            if !seen_home_words[index] {
                seen_home_words[index] = true;
                home_marker_count += 1;
            }
        }
    }
    if home_marker_count >= 2 {
        return LoginState::HomeScreen;
    }

    let gameplay_markers = [
        "score",
        "health",
        "level",
        "team",
        "round",
        "wave",
        "bounty",
        "honor",
        "coins",
        "wins",
        "inventory",
        "quest",
        "mission",
        "players",
        "stamina",
        "energy",
        "ammo",
        "objective",
        "timer",
        "checkpoint",
        "rank",
        "kills",
        "cash",
        "gold",
        "xp",
        "race",
        "match",
        "spawn",
        "defeat",
        "battle",
    ];
    // Require more than one independent HUD/gameplay indicator. A single
    // generic word such as "level" or "players" can appear on Roblox Home,
    // game cards, or overlays and is not enough to infer an active experience.
    let generic_words = [
        "roblox",
        "menu",
        "chat",
        "settings",
        "play",
        "join",
        "leave",
        "server",
        "loading",
        "connecting",
        "back",
        "done",
        "finished",
        "cancel",
        "home",
        "charts",
        "friends",
        "avatar",
        "robux",
        "discover",
        "search",
        "games",
        "continue",
        "recommended",
        "profile",
        "messages",
        "marketplace",
        "account",
        "sign",
        "login",
        "your",
        "you",
        "the",
        "and",
        "for",
        "from",
        "this",
        "that",
        "with",
        "please",
        "more",
        "new",
        "now",
        "get",
        "create",
        "claim",
        "select",
        "choose",
        "open",
        "close",
        "button",
        "next",
        "previous",
    ];
    // Only two distinct gameplay markers and five distinct content words are
    // needed. Track those small bounded sets directly instead of allocating a
    // HashSet for every 15-second monitor probe.
    let mut first_gameplay_marker: Option<&str> = None;
    let mut has_second_gameplay_marker = false;
    let mut content_words: Vec<&str> = Vec::with_capacity(5);
    for word in normalized.split(|character: char| !character.is_ascii_alphanumeric()) {
        if gameplay_markers.contains(&word) {
            match first_gameplay_marker {
                None => first_gameplay_marker = Some(word),
                Some(first) if first != word => has_second_gameplay_marker = true,
                Some(_) => {}
            }
        }

        if word.len() >= 4 && !generic_words.contains(&word) && !content_words.contains(&word) {
            content_words.push(word);
        }

        if has_second_gameplay_marker && content_words.len() >= 5 {
            break;
        }
    }

    if has_second_gameplay_marker && content_words.len() >= 5 {
        LoginState::ExperienceActive
    } else {
        LoginState::Unknown
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::MAX_XML_BYTES;
    use super::{classify_ocr, LoginState};
    #[cfg(windows)]
    use anyhow::Result;

    #[cfg(windows)]
    fn classify(xml: &str) -> Result<LoginState> {
        super::classify(xml, "com.roblox.client")
    }

    #[cfg(windows)]
    fn hierarchy(nodes: &str) -> String {
        format!(
            r#"<hierarchy><node package="com.roblox.client" class="android.view.ViewGroup">{nodes}</node></hierarchy>"#
        )
    }

    #[cfg(windows)]
    #[test]
    fn classifies_configured_cloned_roblox_package_and_rejects_mismatch() {
        let xml = r#"<hierarchy><node package="com.roblox.client.clone" class="android.view.ViewGroup"><node class="android.widget.TextView" text="Lost connection to the game server (Error Code: 277)"/></node></hierarchy>"#;
        assert_eq!(
            super::classify(xml, "com.roblox.client.clone").unwrap(),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            super::classify(xml, "com.roblox.client").unwrap(),
            LoginState::Unknown
        );
    }

    #[cfg(windows)]
    #[test]
    fn detects_explicit_login_form_only_with_password_and_two_fields() {
        let xml = hierarchy(
            r#"<node class="android.widget.EditText" text="Username"/><node class="android.widget.EditText" password="true"/><node class="android.widget.Button" text="Log In" clickable="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LoggedOut);
    }

    #[cfg(windows)]
    #[test]
    fn ignores_login_words_outside_a_login_control() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="My login guide"/><node class="android.widget.EditText" password="true"/><node class="android.widget.EditText" text="Bio"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn does_not_combine_login_button_and_password_fields_from_separate_containers() {
        let xml = hierarchy(
            r#"<node class="android.view.ViewGroup"><node class="android.widget.EditText" text="Username"/><node class="android.widget.EditText" password="true"/></node><node class="android.view.ViewGroup"><node class="android.widget.Button" text="Log In" clickable="true"/></node>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn detects_challenge_before_other_login_signals() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Enter verification code"/><node class="android.widget.EditText" password="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::ChallengeRequired);
    }

    #[cfg(windows)]
    #[test]
    fn detects_challenge_from_locale_independent_resource_id() {
        let xml = hierarchy(
            r#"<node class="android.webkit.WebView" resource-id="com.roblox.client:id/captcha_container"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::ChallengeRequired);
    }

    #[cfg(windows)]
    #[test]
    fn detects_explicit_roblox_experience_disconnect_messages() {
        let old_message = hierarchy(
            r#"<node class="android.widget.TextView" text="Lost connection to the game server, please reconnect"/>"#,
        );
        let error_code =
            hierarchy(r#"<node class="android.widget.TextView" text="Error Code: 277"/>"#);
        let idle_timeout = hierarchy(
            r#"<node class="android.widget.TextView" text="You were disconnected for being idle 20 minutes (Error Code: 278)"/>"#,
        );
        let idle_code_only =
            hierarchy(r#"<node class="android.widget.TextView" text="Error Code: 278"/>"#);
        assert_eq!(
            classify(&old_message).unwrap(),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify(&error_code).unwrap(),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify(&idle_timeout).unwrap(),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify(&idle_code_only).unwrap(),
            LoginState::ExperienceDisconnected
        );
    }

    #[test]
    fn recognizes_official_experience_ban_codes_and_explicit_ban_text() {
        for text in [
            "Banned from this experience (Error Code: 267)",
            "You have been banned from this experience",
            "You were disconnected from this experience. Error Code: 600",
        ] {
            assert_eq!(
                classify_ocr(text),
                LoginState::ExperienceBanned,
                "ban fixture: {text}"
            );
        }
        #[cfg(windows)]
        {
            let xml = hierarchy(
                r#"<node class="android.widget.TextView" text="Banned from this experience (Error Code: 267)"/>"#,
            );
            assert_eq!(classify(&xml).unwrap(), LoginState::ExperienceBanned);
            let code_only =
                hierarchy(r#"<node class="android.widget.TextView" text="Error Code: 267"/>"#);
            assert_eq!(classify(&code_only).unwrap(), LoginState::ExperienceBanned);
            let localized_kick =
                hierarchy(r#"<node class="android.widget.TextView" text="(Код ошибки: 268)"/>"#);
            assert_eq!(
                classify(&localized_kick).unwrap(),
                LoginState::ExperienceKicked
            );
            let localized_disconnect = hierarchy(
                r#"<node class="android.widget.TextView" text="Desconectado (Código de error: 277)"/>"#,
            );
            assert_eq!(
                classify(&localized_disconnect).unwrap(),
                LoginState::ExperienceDisconnected
            );
        }
    }

    #[test]
    fn recognizes_kick_code_and_explicit_kick_text_separately_from_bans() {
        for text in [
            "You have been kicked from this experience (Error Code: 268)",
            "You were kicked from this experience",
        ] {
            assert_eq!(
                classify_ocr(text),
                LoginState::ExperienceKicked,
                "kick fixture: {text}"
            );
        }
        assert_eq!(
            classify_ocr("Error Code: 267"),
            LoginState::ExperienceBanned
        );
        assert_eq!(
            classify_ocr("Error Code: 600"),
            LoginState::ExperienceBanned
        );
        assert_eq!(
            classify_ocr("Error Code: 268"),
            LoginState::ExperienceKicked
        );
        assert_eq!(classify_ocr("Error Code: 610"), LoginState::NetworkError);
    }

    #[test]
    fn classifies_localized_and_noisy_ocr_error_codes_without_english_phrases() {
        let fixtures = [
            // Russian
            (
                "Отключено Пожалуйста проверьте подключение (Код ошибки: 277)",
                LoginState::ExperienceDisconnected,
            ),
            ("(Код ошибки: 267)", LoginState::ExperienceBanned),
            ("(Код ошибки: 268)", LoginState::ExperienceKicked),
            // Spanish & Portuguese
            (
                "Desconectado (Código de error: 277)",
                LoginState::ExperienceDisconnected,
            ),
            (
                "Desconectado (Código de erro: 279)",
                LoginState::ExperienceDisconnected,
            ),
            // Vietnamese, Indonesian, Turkish, French, German
            (
                "Ngắt kết nối (Mã lỗi: 278)",
                LoginState::ExperienceDisconnected,
            ),
            (
                "Terputus (Kode Kesalahan: 268)",
                LoginState::ExperienceKicked,
            ),
            (
                "Bağlantı kesildi (Hata Kodu: 275)",
                LoginState::ExperienceDisconnected,
            ),
            (
                "Déconnecté (Code d'erreur: 517)",
                LoginState::ExperienceDisconnected,
            ),
            ("Fehlercode: 264", LoginState::ExperienceDisconnected),
            // CJK & Arabic
            (
                "已断开连接 (错误代码: 277)",
                LoginState::ExperienceDisconnected,
            ),
            (
                "切断されました (エラーコード：277）",
                LoginState::ExperienceDisconnected,
            ),
            (
                "연결이 끊어졌습니다 (오류 코드: 273)",
                LoginState::ExperienceDisconnected,
            ),
            // Garbled non-Latin prefix from English-only Tesseract/WinRT OCR
            ("Kog owu6ku: 277)", LoginState::ExperienceDisconnected),
            (
                "OTKmoqeHO Bbl 6blJlV1 VICK,moqeHbl 3Toro nneVlca. (KOA OUJV16KV1: 267)",
                LoginState::ExperienceBanned,
            ),
            ("OUJV16KV1: 267)", LoginState::ExperienceBanned),
            ("??????? : 268)", LoginState::ExperienceKicked),
            ("????? ; 600)", LoginState::ExperienceBanned),
            // CJK/Thai/Arabic modals where English OCR drops every non-Latin glyph and the colon
            ("277)", LoginState::ExperienceDisconnected),
            ("267)", LoginState::ExperienceBanned),
            ("268)", LoginState::ExperienceKicked),
            ("600）", LoginState::ExperienceBanned),
            // OCR punctuation / spacing / digit confusion noise
            ("Err0r Code; 277", LoginState::ExperienceDisconnected),
            ("ERRORCODE:279", LoginState::ExperienceDisconnected),
            ("Error Code: 27O", LoginState::ExperienceDisconnected),
            ("Error Code: 6OO", LoginState::ExperienceBanned),
            ("Error Code: 610", LoginState::NetworkError),
            ("Error Code: 529", LoginState::ExperienceDisconnected),
        ];

        for (text, expected) in fixtures {
            assert_eq!(classify_ocr(text), expected, "i18n/noise fixture: {text}");
        }
    }

    #[test]
    fn rejects_non_modal_numbers_and_false_positive_code_contexts() {
        for text in [
            "Level 277",
            "HP (277)",
            "Players: 267 / 600",
            "Score: 268",
            "Timer (1:277)",
            "1:277)",
            "12:277)",
            "Barcode: 277",
            "Encode 268",
            "The ban list was updated",
            "A player kicked the ball",
        ] {
            assert_eq!(
                classify_ocr(text),
                LoginState::Unknown,
                "false-positive guard: {text}"
            );
        }
    }

    #[test]
    fn generic_ban_or_kick_wording_without_explicit_context_is_not_classified() {
        assert_eq!(
            classify_ocr("The ban list was updated"),
            LoginState::Unknown
        );
        assert_eq!(
            classify_ocr("A player kicked the ball"),
            LoginState::Unknown
        );
    }

    #[cfg(windows)]
    #[test]
    fn generic_disconnect_wording_is_not_enough_to_claim_experience_disconnect() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Your device was disconnected"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn detects_network_error_only_from_specific_node_evidence() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Check your internet connection"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::NetworkError);
    }

    #[cfg(windows)]
    #[test]
    fn likely_logged_in_requires_sign_out_control_and_authenticated_navigation() {
        let xml = hierarchy(
            r#"<node class="android.widget.TextView" text="Friends"/><node class="android.widget.Button" text="Log Out" clickable="true"/>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::LikelyLoggedIn);
    }

    #[cfg(windows)]
    #[test]
    fn generic_play_button_is_not_authentication_evidence() {
        let xml = hierarchy(r#"<node class="android.widget.Button" text="Play"/>"#);
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn generic_native_alert_without_state_markers_remains_unknown() {
        let xml = hierarchy(
            r#"<node class="android.widget.ScrollView" resource-id="com.roblox.client:id/scrollView"><node class="android.widget.TextView" resource-id="com.roblox.client:id/alertTitle"/><node class="android.widget.TextView" resource-id="android:id/message"/></node><node class="android.widget.LinearLayout" resource-id="com.roblox.client:id/buttonPanel"><node class="android.widget.Button" resource-id="android:id/button1" clickable="true"/></node>"#,
        );
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn rejects_hierarchy_without_roblox_package_identity() {
        let xml = r#"<hierarchy><node package="com.android.settings" text="Sign In"/></hierarchy>"#;
        assert_eq!(classify(xml).unwrap(), LoginState::Unknown);
    }

    #[test]
    fn ocr_normalization_collapses_mixed_whitespace() {
        let text = "Level 42\tHealth 100\nTeam Blue\r\nDefeat enemies and earn coins Score 120";
        assert_eq!(classify_ocr(text), LoginState::ExperienceActive);
    }

    #[test]
    fn ocr_detects_gameplay_content_without_relying_on_a_specific_game_name() {
        let text = "Level 42 Health 100 Team Blue Defeat enemies and earn coins Score 120";
        assert_eq!(classify_ocr(text), LoginState::ExperienceActive);
    }

    #[test]
    fn ocr_does_not_treat_roblox_home_navigation_as_an_active_experience() {
        let text =
            "Home Discover Avatar Friends Robux Search games Continue playing Recommended for you";
        assert_eq!(classify_ocr(text), LoginState::HomeScreen);
    }

    #[test]
    fn ocr_detects_home_charts_and_roblox_vng_prompts_with_word_boundaries() {
        assert_eq!(classify_ocr("Home Charts"), LoginState::HomeScreen);
        assert_eq!(
            classify_ocr("Roblox is now Roblox-VNG. Please update your app."),
            LoginState::HomeScreen
        );
        assert_eq!(classify_ocr("Go to Roblox-VNG App"), LoginState::HomeScreen);
        // Word boundaries prevent "homework" / "flowcharts" from matching HomeScreen
        assert_eq!(
            classify_ocr("Homework flowcharts level 12 health 100 coins 500 battle arena"),
            LoginState::ExperienceActive
        );
    }

    #[test]
    fn ocr_detects_error_256_expanded_codes_and_short_disconnect_modals() {
        for text in [
            "Disconnected Lost connection due to an error (Error Code: 256)",
            "Error Code: 256",
            "Error Code: 257",
            "Error Code: 260",
            "Error Code: 269",
            "Error Code: 274",
            "Error Code: 291",
            "Error Code: 292",
            "Error Code: 769",
            "Error Code: 772",
            "Lost connection due to an unknown error",
            "Disconnected Unknown error Leave",
            "Disconnected Leave",
        ] {
            assert_eq!(
                classify_ocr(text),
                LoginState::ExperienceDisconnected,
                "disconnect fixture: {text}"
            );
        }
        // Single-word "disconnected" without Roblox modal context still stays Unknown
        assert_eq!(classify_ocr("Headphones disconnected"), LoginState::Unknown);
    }

    #[test]
    fn ocr_detects_explicit_roblox_disconnect_messages() {
        let text = "Lost connection to the game server. Please reconnect (Error Code: 277)";
        let idle_timeout = "You were disconnected for being idle 20 minutes (Error Code: 278)";
        assert_eq!(classify_ocr(text), LoginState::ExperienceDisconnected);
        assert_eq!(
            classify_ocr(idle_timeout),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify_ocr("Error Code: 278"),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            classify_ocr("Disconnected Code: 267"),
            LoginState::ExperienceBanned
        );
        assert_eq!(
            classify_ocr("Homework quest level 12 coins 500 battle arena homestead"),
            LoginState::ExperienceActive
        );
    }

    #[test]
    fn ocr_does_not_treat_generic_device_disconnect_as_experience_disconnect() {
        assert_eq!(
            classify_ocr("Your device was disconnected from the network"),
            LoginState::Unknown
        );
    }

    #[test]
    fn ocr_detects_verification_and_loading_states_before_active_content() {
        assert_eq!(
            classify_ocr("Verify your identity and enter verification code"),
            LoginState::ChallengeRequired
        );
        assert_eq!(
            classify_ocr("Joining server, please wait"),
            LoginState::Loading
        );
        assert_eq!(
            classify_ocr("Reloading weapon Ammo 12 Health 100 Team Blue Score 50 Battle Arena"),
            LoginState::ExperienceActive
        );
    }

    #[test]
    fn ocr_rejects_empty_short_and_oversized_text() {
        assert_eq!(classify_ocr(""), LoginState::Unknown);
        assert_eq!(classify_ocr("Welcome"), LoginState::Unknown);
        assert_eq!(
            classify_ocr(&"x".repeat(32 * 1024 + 1)),
            LoginState::Unknown
        );
    }

    #[test]
    fn sanitized_ocr_state_fixtures_cover_common_non_active_and_active_screens() {
        let fixtures = [
            (
                "home",
                "Home Discover Search games Recommended for you Continue playing",
                LoginState::HomeScreen,
            ),
            (
                "home_charts",
                "Home Charts Avatar Profile",
                LoginState::HomeScreen,
            ),
            (
                "roblox_vng",
                "Roblox is now Roblox-VNG Go to Roblox-VNG App",
                LoginState::HomeScreen,
            ),
            (
                "login",
                "Log In Username Password Forgot password",
                LoginState::LoggedOut,
            ),
            (
                "challenge",
                "Verify your identity Enter verification code",
                LoginState::ChallengeRequired,
            ),
            ("loading", "Joining server Please wait", LoginState::Loading),
            (
                "network_error",
                "Please check your internet connection and try again",
                LoginState::NetworkError,
            ),
            (
                "experience_disconnect",
                "Lost connection to the game server Error Code 277",
                LoginState::ExperienceDisconnected,
            ),
            (
                "generic_active_experience",
                "Round 3 Players 8 Objective Secure the point Timer 04:32",
                LoginState::ExperienceActive,
            ),
        ];

        for (screen, text, expected) in fixtures {
            assert_eq!(classify_ocr(text), expected, "fixture: {screen}");
        }
    }

    #[test]
    fn ocr_requires_multiple_gameplay_signals_before_claiming_active() {
        let text = "Level 42 Explore the world and collect rewards with friends";
        assert_eq!(classify_ocr(text), LoginState::Unknown);
    }

    #[test]
    fn ocr_home_with_game_card_metadata_is_not_active_gameplay() {
        let text = "Home Discover Level 42 Health 100 Team Blue Score 120";
        assert_eq!(classify_ocr(text), LoginState::HomeScreen);
    }

    #[cfg(windows)]
    #[test]
    fn classifies_large_flat_hierarchies_without_quadratic_sibling_scans() {
        let mut xml = String::from(
            r#"<hierarchy><node package="com.roblox.client" class="android.view.ViewGroup">"#,
        );
        for _ in 0..8_000 {
            xml.push_str(r#"<node class="android.widget.TextView" text="Decorative label"/>"#);
        }
        xml.push_str("</node></hierarchy>");
        assert_eq!(classify(&xml).unwrap(), LoginState::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn rejects_empty_oversized_and_malformed_hierarchies() {
        assert!(classify("").is_err());
        assert!(classify(&"x".repeat(MAX_XML_BYTES + 1)).is_err());
        assert!(classify("<hierarchy><node").is_err());
    }
}
