//! Lightweight, unauthenticated Roblox public API helpers for verifying Place IDs
//! and searching experiences by name.
//!
//! Never sends cookies or user credentials, uses bounded timeouts and response caps,
//! and falls back gracefully when offline or rate-limited.

use serde::Deserialize;
use std::{
    collections::HashMap,
    io::Read,
    sync::{Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const ROBLOX_APIS_HOST: &str = "apis.roblox.com";
const ROBLOX_GAMES_HOST: &str = "games.roblox.com";
const MAX_API_RESPONSE_BYTES: u64 = 512 * 1024;
const USER_AGENT: &str = concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobloxGameInfo {
    pub name: String,
    pub place_id: String,
    pub root_place_id: String,
    pub universe_id: u64,
    pub playing: Option<u64>,
    pub creator: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceLookup {
    Valid(RobloxGameInfo),
    NotFound,
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOutcome {
    pub results: Vec<RobloxGameInfo>,
    pub from_fallback: bool,
}

#[derive(Deserialize)]
struct UniverseResponse {
    #[serde(rename = "universeId")]
    universe_id: Option<u64>,
}

#[derive(Deserialize)]
struct GamesResponse {
    #[serde(default)]
    data: Vec<GameDetailItem>,
}

#[derive(Deserialize)]
struct GameDetailItem {
    id: u64,
    #[serde(rename = "rootPlaceId")]
    root_place_id: Option<u64>,
    #[serde(default)]
    name: String,
    playing: Option<u64>,
    creator: Option<GameCreator>,
}

#[derive(Deserialize)]
struct GameCreator {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct OmniSearchResponse {
    #[serde(rename = "searchResults", default)]
    search_results: Vec<OmniSearchGroup>,
}

#[derive(Deserialize)]
struct OmniSearchGroup {
    #[serde(rename = "contentGroupType", default)]
    content_group_type: String,
    #[serde(default)]
    contents: Vec<OmniSearchItem>,
}

#[derive(Deserialize)]
struct OmniSearchItem {
    #[serde(default)]
    name: String,
    #[serde(rename = "rootPlaceId")]
    root_place_id: Option<u64>,
    #[serde(rename = "universeId")]
    universe_id: Option<u64>,
    #[serde(rename = "playerCount")]
    player_count: Option<u64>,
    #[serde(rename = "creatorName", default)]
    creator_name: String,
}

const FALLBACK_CATALOG: &[(&str, &str, &str)] = &[("Blox Fruits", "2753915549", "Gamer Robot Inc")];

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(8))
        .redirects(3)
        .build()
}

fn fetch_json_text(agent: &ureq::Agent, url: &str) -> Result<String, (Option<u16>, String)> {
    match agent
        .get(url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .call()
    {
        Ok(response) => {
            let mut limited = response.into_reader().take(MAX_API_RESPONSE_BYTES + 1);
            let mut buf = Vec::with_capacity(8192);
            if let Err(err) = limited.read_to_end(&mut buf) {
                return Err((None, format!("Could not read Roblox API response: {err}")));
            }
            if buf.len() as u64 > MAX_API_RESPONSE_BYTES {
                return Err((None, "Roblox API response exceeded safe size limit.".into()));
            }
            String::from_utf8(buf)
                .map_err(|_| (None, "Roblox API returned non-UTF-8 response.".into()))
        }
        Err(ureq::Error::Status(code, _)) => Err((Some(code), format!("Roblox API HTTP {code}"))),
        Err(_) => Err((
            None,
            "Could not reach Roblox API (check internet connection).".into(),
        )),
    }
}

/// Verify a numeric Roblox Place ID against Roblox's public Universes and Games APIs.
pub fn verify_place_id(raw_place_id: &str) -> PlaceLookup {
    let place_id = raw_place_id.trim();
    if place_id.is_empty()
        || place_id.len() > 20
        || !place_id.bytes().all(|byte| byte.is_ascii_digit())
    {
        return PlaceLookup::NotFound;
    }

    let agent = build_agent();
    let universe_url =
        format!("https://{ROBLOX_APIS_HOST}/universes/v1/places/{place_id}/universe");
    let universe_body = match fetch_json_text(&agent, &universe_url) {
        Ok(body) => body,
        Err((Some(400 | 404), _)) => return PlaceLookup::NotFound,
        Err((Some(429), _)) => {
            return PlaceLookup::Unavailable("Roblox API rate-limited; try again shortly.".into());
        }
        Err((_, msg)) => return PlaceLookup::Unavailable(msg),
    };

    let universe_id = match parse_universe_id(&universe_body) {
        Some(id) if id > 0 => id,
        _ => return PlaceLookup::NotFound,
    };

    let games_url = format!("https://{ROBLOX_GAMES_HOST}/v1/games?universeIds={universe_id}");
    match fetch_json_text(&agent, &games_url) {
        Ok(body) => match parse_game_detail(&body, place_id, universe_id) {
            Some(info) => PlaceLookup::Valid(info),
            None => PlaceLookup::Valid(RobloxGameInfo {
                name: format!("Experience {place_id}"),
                place_id: place_id.to_owned(),
                root_place_id: place_id.to_owned(),
                universe_id,
                playing: None,
                creator: String::new(),
            }),
        },
        Err(_) => PlaceLookup::Valid(RobloxGameInfo {
            name: format!("Experience {place_id}"),
            place_id: place_id.to_owned(),
            root_place_id: place_id.to_owned(),
            universe_id,
            playing: None,
            creator: String::new(),
        }),
    }
}

/// Resolve a live-detected Roblox Place ID (and optional Universe ID from engine logs)
/// to the experience's real title using Roblox's public Games API, cached in memory
/// so each Place ID is only queried once per process. Never reads config names.
pub fn resolve_place_name_cached(place_id: &str, universe_id: Option<u64>) -> Option<String> {
    let place_id = place_id.trim();
    if place_id.is_empty()
        || place_id.len() > 20
        || !place_id.bytes().all(|b| b.is_ascii_digit())
        || place_id.bytes().all(|b| b == b'0')
    {
        return None;
    }

    static PLACE_NAME_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = PLACE_NAME_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(place_id) {
            return Some(cached.clone());
        }
    }

    // Fast path: when engine logs already provided universe_id, query games API directly.
    let resolved = if let Some(uid) = universe_id.filter(|&id| id > 0) {
        let agent = build_agent();
        let games_url = format!("https://{ROBLOX_GAMES_HOST}/v1/games?universeIds={uid}");
        fetch_json_text(&agent, &games_url)
            .ok()
            .and_then(|body| parse_game_detail(&body, place_id, uid))
            .map(|info| info.name)
            .filter(|name| !name.trim().is_empty())
    } else {
        None
    }
    .or_else(|| match verify_place_id(place_id) {
        PlaceLookup::Valid(info)
            if !info.name.trim().is_empty() && !info.name.starts_with("Experience ") =>
        {
            Some(info.name)
        }
        _ => None,
    });

    if let Some(ref name) = resolved {
        if let Ok(mut guard) = cache.lock() {
            if guard.len() < 256 {
                guard.insert(place_id.to_owned(), name.clone());
            }
        }
    }
    resolved
}

/// Search Roblox experiences by name via Roblox's public Omni-Search API,
/// falling back to a curated offline catalog if Roblox is unreachable.
pub fn search_games(query: &str, max_results: usize) -> SearchOutcome {
    let trimmed: String = query.trim().chars().take(128).collect();
    let limit = max_results.clamp(1, 25);
    if trimmed.is_empty() {
        return SearchOutcome {
            results: fallback_matches("", limit),
            from_fallback: true,
        };
    }

    let encoded = url_encode(&trimmed);
    let session = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let url = format!(
        "https://{ROBLOX_APIS_HOST}/search-api/omni-search?searchQuery={encoded}&pageType=all&sessionId=hoho-{session}"
    );
    let agent = build_agent();
    if let Ok(body) = fetch_json_text(&agent, &url) {
        let parsed = parse_omni_search(&body, limit);
        if !parsed.is_empty() {
            return SearchOutcome {
                results: parsed,
                from_fallback: false,
            };
        }
    }

    SearchOutcome {
        results: fallback_matches(&trimmed, limit),
        from_fallback: true,
    }
}

pub fn format_player_count(playing: Option<u64>) -> String {
    match playing {
        Some(n) if n >= 1_000_000 => format!("{:.1}M playing", n as f64 / 1_000_000.0),
        Some(n) if n >= 1_000 => format!("{:.1}K playing", n as f64 / 1_000.0),
        Some(n) => format!("{n} playing"),
        None => String::new(),
    }
}

fn parse_universe_id(body: &str) -> Option<u64> {
    serde_json::from_str::<UniverseResponse>(body)
        .ok()
        .and_then(|resp| resp.universe_id)
        .filter(|id| *id > 0)
}

fn parse_game_detail(
    body: &str,
    queried_place_id: &str,
    universe_id: u64,
) -> Option<RobloxGameInfo> {
    let resp: GamesResponse = serde_json::from_str(body).ok()?;
    let item = resp
        .data
        .into_iter()
        .find(|entry| entry.id == universe_id)?;
    let name = item.name.trim();
    if name.is_empty() {
        return None;
    }
    let root_place_id = item
        .root_place_id
        .filter(|id| *id > 0)
        .map_or_else(|| queried_place_id.to_owned(), |id| id.to_string());
    Some(RobloxGameInfo {
        name: name.to_owned(),
        place_id: queried_place_id.to_owned(),
        root_place_id,
        universe_id,
        playing: item.playing,
        creator: item
            .creator
            .map(|c| c.name.trim().to_owned())
            .unwrap_or_default(),
    })
}

fn parse_omni_search(body: &str, limit: usize) -> Vec<RobloxGameInfo> {
    let Ok(resp) = serde_json::from_str::<OmniSearchResponse>(body) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    let mut seen_places = std::collections::HashSet::new();
    for group in resp.search_results {
        if !group.content_group_type.eq_ignore_ascii_case("game") {
            continue;
        }
        for item in group.contents {
            let Some(root_place) = item.root_place_id.filter(|id| *id > 0) else {
                continue;
            };
            let name = item.name.trim();
            if name.is_empty() || !seen_places.insert(root_place) {
                continue;
            }
            let place_str = root_place.to_string();
            results.push(RobloxGameInfo {
                name: name.to_owned(),
                place_id: place_str.clone(),
                root_place_id: place_str,
                universe_id: item.universe_id.unwrap_or(0),
                playing: item.player_count,
                creator: item.creator_name.trim().to_owned(),
            });
            if results.len() >= limit {
                return results;
            }
        }
    }
    results
}

fn fallback_matches(query: &str, limit: usize) -> Vec<RobloxGameInfo> {
    let q = query.trim().to_ascii_lowercase();
    FALLBACK_CATALOG
        .iter()
        .filter(|(name, place_id, creator)| {
            q.is_empty()
                || name.to_ascii_lowercase().contains(&q)
                || place_id.contains(&q)
                || creator.to_ascii_lowercase().contains(&q)
        })
        .take(limit)
        .map(|(name, place_id, creator)| RobloxGameInfo {
            name: (*name).to_owned(),
            place_id: (*place_id).to_owned(),
            root_place_id: (*place_id).to_owned(),
            universe_id: 0,
            playing: None,
            creator: (*creator).to_owned(),
        })
        .collect()
}

fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_null_universe_responses() {
        assert_eq!(
            parse_universe_id(r#"{"universeId":994732206}"#),
            Some(994732206)
        );
        assert_eq!(parse_universe_id(r#"{"universeId":null}"#), None);
        assert_eq!(parse_universe_id(r#"{"universeId":0}"#), None);
        assert_eq!(parse_universe_id("not-json"), None);
    }

    #[test]
    fn parses_game_detail_response() {
        let json = r#"{"data":[{"id":994732206,"rootPlaceId":2753915549,"name":"Blox Fruits","playing":478444,"creator":{"name":"Gamer Robot Inc"}}]}"#;
        let info = parse_game_detail(json, "2753915549", 994732206).unwrap();
        assert_eq!(info.name, "Blox Fruits");
        assert_eq!(info.root_place_id, "2753915549");
        assert_eq!(info.playing, Some(478444));
        assert_eq!(info.creator, "Gamer Robot Inc");
    }

    #[test]
    fn parses_omni_search_and_deduplicates_games() {
        let json = r#"{
            "searchResults": [
                {"contentGroupType": "User", "contents": [{"name": "Someone", "rootPlaceId": 1}]},
                {"contentGroupType": "Game", "contents": [
                    {"name": "Blox Fruits", "rootPlaceId": 2753915549, "universeId": 994732206, "playerCount": 479000, "creatorName": "Gamer Robot Inc"},
                    {"name": "Blox Fruits", "rootPlaceId": 2753915549, "universeId": 994732206, "playerCount": 479000},
                    {"name": "King Legacy", "rootPlaceId": 4520749081, "universeId": 1451439645, "playerCount": 14280}
                ]}
            ]
        }"#;
        let results = parse_omni_search(json, 10);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].name, "Blox Fruits");
        assert_eq!(results[0].place_id, "2753915549");
        assert_eq!(results[1].name, "King Legacy");
    }

    #[test]
    fn fallback_catalog_matches_blox_fruits_and_encodes_queries() {
        let hits = fallback_matches("blox", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].place_id, "2753915549");
        assert_eq!(url_encode("blox fruits!"), "blox+fruits%21");
    }
}
