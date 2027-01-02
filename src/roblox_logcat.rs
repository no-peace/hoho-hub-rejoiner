//! Game-agnostic, locale-agnostic Roblox session state & live game detection from Android `logcat`.
//!
//! Raw logcat lines are inspected strictly in memory and are never persisted or printed.

use crate::login_state::LoginState;

/// Authoritative session state parsed from Roblox's native `[FLog::...]` / `[DFLog::...]` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogcatSessionState {
    /// Client has entered a live Roblox game server (`Replicator created`, `Assigned peer id`, or `onSessionHeartbeat`).
    InExperience,
    /// Client is actively launching/joining a game (`launchUGCGameInternal`, `setStage: (stage:UGCGame)`, `! Joining game`).
    Joining,
    /// Client is sitting in the LuaApp / Home UI (`setStage: (stage:LuaApp)`, `Entered app session.`, `leaveUGCGameInternal`).
    HomeScreen,
    /// Client reported an explicit game-server replication disconnect (excluding chat/presence SignalR sockets and teleports).
    Disconnected,
    /// No relevant engine lifecycle lines were present (e.g. logcat unavailable or ring-buffered out).
    #[default]
    Unknown,
}

/// Full engine session snapshot parsed from Roblox's native `logcat` lines for one PID.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LogcatSessionInfo {
    pub state: LogcatSessionState,
    /// Live Place ID currently being joined or played (extracted from Roblox engine logs, never config).
    pub place_id: Option<String>,
    /// Optional Universe ID from `GameJoinLoadTime` for single-hop Roblox API game title resolution.
    pub universe_id: Option<u64>,
}

fn extract_digits_prefix(input: &str) -> Option<&str> {
    let trimmed = input.trim_start();
    let end = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if end == 0 || end > 20 {
        return None;
    }
    let digits = &trimmed[..end];
    if digits.bytes().all(|b| b == b'0') {
        return None;
    }
    Some(digits)
}

fn extract_joining_place_id(line: &str) -> Option<String> {
    // Example: `[FLog::Output] ! Joining game 'eab97b47-...' place 107778070777162 at 10.35.2.144`
    let after_join = line.split_once("! Joining game '")?.1;
    let after_place = after_join.split_once(" place ")?.1;
    extract_digits_prefix(after_place).map(str::to_owned)
}

fn extract_loadtime_ids(line: &str) -> (Option<String>, Option<u64>) {
    // Example: `[FLog::GameJoinLoadTime] Report game_join_loadtime: ..., placeid:107778070777162, userid:..., universeid:10563114921,`
    let place_id = line
        .split_once("placeid:")
        .and_then(|(_, rest)| extract_digits_prefix(rest))
        .map(str::to_owned);
    let universe_id = line
        .split_once("universeid:")
        .and_then(|(_, rest)| extract_digits_prefix(rest))
        .and_then(|digits| digits.parse::<u64>().ok())
        .filter(|&id| id > 0);
    (place_id, universe_id)
}

/// Parse chronological `Roblox:V` logcat lines for a single Roblox PID, returning
/// both the authoritative engine state and the live detected `place_id` / `universe_id`.
pub fn parse_roblox_logcat_info(text: &str) -> LogcatSessionInfo {
    let mut info = LogcatSessionInfo::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        // Never classify user/creator Lua script prints or chat/presence SignalR sockets.
        if line.contains("[FLog::CreatorOutput]")
            || line.contains("[FLog::CreatorWarning]")
            || line.contains("[FLog::CreatorError]")
            || line.contains("[DFLog::SignalRCoreError]")
            || line.contains("SignalR")
        {
            continue;
        }

        // Ignore normal in-experience teleports (e.g. server hops / subplace teleports).
        if line.contains("Reason: 285") || line.contains("TeleportService") {
            continue;
        }

        // Capture live Place ID & Universe ID from GameJoinLoadTime telemetry.
        if line.contains("[FLog::GameJoinLoadTime]") {
            let (place_id, universe_id) = extract_loadtime_ids(line);
            if place_id.is_some() {
                info.place_id = place_id;
            }
            if universe_id.is_some() {
                info.universe_id = universe_id;
            }
            continue;
        }

        // 1. Live in-experience confirmation (works for every game and language).
        if line.contains("[FLog::Network] Replicator created")
            || line.contains("[FLog::Network] Assigned peer id =")
            || line.contains("[DFLog::NetworkClient] Connection accepted from")
            || (line.contains("[FLog::SessionL2ValidationHelper]")
                && line.contains("onSessionHeartbeat"))
        {
            info.state = LogcatSessionState::InExperience;
            continue;
        }

        // 2. Active join / loading transition into a UGC experience.
        if line.contains("[FLog::Output] ! Joining game '") {
            if let Some(pid) = extract_joining_place_id(line) {
                if info.place_id.as_deref() != Some(pid.as_str()) {
                    info.universe_id = None;
                }
                info.place_id = Some(pid);
            }
            info.state = LogcatSessionState::Joining;
            continue;
        }
        if line.contains("[FLog::SingleSurfaceApp] launchUGCGameInternal")
            || line.contains("[FLog::SingleSurfaceApp] setStage: (stage:UGCGame)")
            || line.contains("[FLog::SessionTransitionFSM] Entered play session.")
        {
            info.state = LogcatSessionState::Joining;
            continue;
        }

        // 3. Explicit transition to Roblox Home / LuaApp (outside any experience).
        if line.contains("[FLog::SingleSurfaceApp] setStage: (stage:LuaApp)")
            || line.contains("[FLog::SingleSurfaceApp] leaveUGCGameInternal")
            || line.contains("[FLog::SingleSurfaceApp] returnToLuaAppInternal")
            || line.contains("[FLog::SessionTransitionFSM] Entered app session.")
        {
            info.state = LogcatSessionState::HomeScreen;
            info.place_id = None;
            info.universe_id = None;
            continue;
        }

        // 4. Explicit game-server replication disconnect.
        if (line.contains("[FLog::Network]")
            && (line.contains("Time to disconnect replication data:")
                || line.contains("Connection lost")
                || line.contains("Disconnected from server")))
            || (line.contains("[FLog::Error]") && line.contains("Disconnected from game"))
        {
            info.state = LogcatSessionState::Disconnected;
        }
    }

    info
}

/// Convenience wrapper returning only the `LogcatSessionState`.
#[cfg(test)]
pub fn parse_roblox_logcat(text: &str) -> LogcatSessionState {
    parse_roblox_logcat_info(text).state
}

/// Map an Android OS foreground package name to a clean human-readable screen label.
pub fn classify_foreground_label(foreground_pkg: Option<&str>, roblox_pkg: &str) -> Option<String> {
    let pkg = foreground_pkg?.trim();
    if pkg.is_empty() {
        return None;
    }
    if pkg == roblox_pkg {
        return Some("Roblox".to_owned());
    }
    let lower = pkg.to_ascii_lowercase();
    if lower.contains("launcher")
        || lower.contains("lawnchair")
        || lower.ends_with(".home")
        || lower.contains("trebuchet")
        || lower.contains("nexuslauncher")
        || lower == "com.mumu.launcher"
        || lower.starts_with("com.netease.mumu")
    {
        return Some("Home".to_owned());
    }
    if lower == "com.android.settings" || lower.starts_with("com.android.settings.") {
        return Some("Settings".to_owned());
    }
    Some(pkg.to_owned())
}

/// Combine authoritative engine `logcat` state with optional visual OCR / UI state.
///
/// Precedence:
/// 1. Explicit visual error/auth modals (Banned, Kicked, Disconnected, NetworkError,
///    LoggedOut, ChallengeRequired) ALWAYS win so an Error 277/267/268 modal is never masked.
/// 2. Otherwise, authoritative `logcat` engine state wins:
///    - `InExperience` -> `ExperienceActive` (cannot be downgraded by noisy OCR `Loading`/`Unknown`/`HomeScreen`).
///    - `Disconnected` -> `ExperienceDisconnected`.
///    - `HomeScreen` -> `HomeScreen`.
///    - `Joining` -> `Loading`.
/// 3. When `logcat` is `Unknown` (unavailable or ring-buffered), fall back to visual state.
pub fn merge_engine_and_visual_state(
    engine: LogcatSessionState,
    visual: Option<LoginState>,
) -> LoginState {
    if let Some(vis) = visual {
        if matches!(
            vis,
            LoginState::ExperienceBanned
                | LoginState::ExperienceKicked
                | LoginState::ExperienceDisconnected
                | LoginState::NetworkError
                | LoginState::LoggedOut
                | LoginState::ChallengeRequired
        ) {
            return vis;
        }
    }

    match engine {
        LogcatSessionState::InExperience => LoginState::ExperienceActive,
        LogcatSessionState::Disconnected => LoginState::ExperienceDisconnected,
        LogcatSessionState::HomeScreen => LoginState::HomeScreen,
        LogcatSessionState::Joining => LoginState::Loading,
        LogcatSessionState::Unknown => visual.unwrap_or(LoginState::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_steal_an_egg_logcat_extracts_place_and_universe_ids() {
        let sample = "\
I/Roblox  ( 1888): 2026-12-27T07:44:57.142Z,7.142890,a6ffa860,6 [FLog::SingleSurfaceApp] launchUGCGameInternal
I/Roblox  ( 1888): 2026-12-27T07:45:03.093Z,13.093247,a6ffa860,6 [FLog::SingleSurfaceApp] setStage: (stage:UGCGame)
I/Roblox  ( 1888): 2026-12-27T07:45:03.279Z,13.279894,a536f860,6 [FLog::Output] ! Joining game 'eab97b47-e557-4564-99af-2d94ed2c36af' place 107778070777162 at 10.35.2.144
I/Roblox  ( 1888): 2026-12-27T07:45:03.280Z,13.280456,a536f860,6 [FLog::GameJoinLoadTime] Report game_join_loadtime: sid:b14d5c30, placeid:107778070777162, userid:10378132360, universeid:10563114921, 
I/Roblox  ( 1888): 2026-12-27T07:45:03.307Z,13.307561,a536f860,6 [FLog::SessionTransitionFSM] Entered play session.
I/Roblox  ( 1888): 2026-12-27T07:45:04.153Z,14.153401,a536f860,6,Info [DFLog::NetworkClient] Connection accepted from 128.116.47.33|53605
I/Roblox  ( 1888): 2026-12-27T07:45:04.602Z,14.602053,a536f860,7 [FLog::Network] Replicator created for player 128.116.47.33|53605
I/Roblox  ( 1888): 2026-12-27T07:45:05.234Z,15.234721,a536f860,7 [FLog::Network] Assigned peer id = 22
I/Roblox  ( 1888): 2026-12-27T07:46:01.444Z,71.444473,a5876860,6,Info [FLog::SessionL2ValidationHelper] onSessionHeartbeat sc_count 4 sh_count 2 cur_l2ts 58.13 elapsed_l2b 40.01
";
        let info = parse_roblox_logcat_info(sample);
        assert_eq!(info.state, LogcatSessionState::InExperience);
        assert_eq!(info.place_id.as_deref(), Some("107778070777162"));
        assert_eq!(info.universe_id, Some(10563114921));
        assert_eq!(
            merge_engine_and_visual_state(info.state, Some(LoginState::Loading)),
            LoginState::ExperienceActive
        );
        assert_eq!(
            merge_engine_and_visual_state(info.state, Some(LoginState::Unknown)),
            LoginState::ExperienceActive
        );
    }

    #[test]
    fn live_home_screen_logcat_clears_previous_place_id() {
        let sample = "\
I/Roblox  ( 2924): 2026-12-27T07:45:03.279Z,13.279894,a536f860,6 [FLog::Output] ! Joining game 'abc' place 2753915549 at 10.0.0.1
I/Roblox  ( 2924): 2026-12-27T07:45:04.602Z,14.602053,a536f860,7 [FLog::Network] Replicator created for player 128.116.47.33|53605
I/Roblox  ( 2924): 2026-12-27T07:47:52.408Z,4.408352,9865e860,6 [FLog::SingleSurfaceApp] setStage: (stage:LuaApp)
I/Roblox  ( 2924): 2026-12-27T07:47:55.814Z,7.814814,bc615860,6 [FLog::SessionTransitionFSM] Entered app session.
";
        let info = parse_roblox_logcat_info(sample);
        assert_eq!(info.state, LogcatSessionState::HomeScreen);
        assert_eq!(info.place_id, None);
        assert_eq!(info.universe_id, None);
    }

    #[test]
    fn ignores_signalr_chat_websocket_disconnect_and_creator_output() {
        let sample = "\
I/Roblox  ( 1867): 2026-12-27T07:51:01.851Z,13.851931,fbe4c860,7 [FLog::Network] Replicator created for player 128.116.47.33|59624
I/Roblox  ( 1867): 2026-12-27T07:51:34.078Z,46.078335,8f1f3860,6 [DFLog::SignalRCoreError] ID: 1 Disconnected - Websocket closed
I/Roblox  ( 1867): 2026-12-27T07:51:35.000Z,47.000000,8f1f3860,6 [FLog::CreatorOutput] [FLog::Output] ! Joining game 'fake' place 999999 at 1.1.1.1
";
        let info = parse_roblox_logcat_info(sample);
        assert_eq!(info.state, LogcatSessionState::InExperience);
        assert_eq!(info.place_id, None);
    }

    #[test]
    fn detects_real_network_disconnect_and_visual_modal_override() {
        let sample = "\
I/Roblox  ( 1867): 2026-12-27T07:51:01.851Z,13.851931,fbe4c860,7 [FLog::Network] Replicator created for player 128.116.47.33|59624
I/Roblox  ( 1867): 2026-12-27T07:52:01.000Z,73.000000,fbe4c860,7 [FLog::Network] Time to disconnect replication data: 0.012
";
        assert_eq!(
            parse_roblox_logcat(sample),
            LogcatSessionState::Disconnected
        );
        assert_eq!(
            merge_engine_and_visual_state(
                LogcatSessionState::InExperience,
                Some(LoginState::ExperienceDisconnected)
            ),
            LoginState::ExperienceDisconnected
        );
        assert_eq!(
            merge_engine_and_visual_state(
                LogcatSessionState::InExperience,
                Some(LoginState::ExperienceBanned)
            ),
            LoginState::ExperienceBanned
        );
    }

    #[test]
    fn classifies_os_foreground_packages_cleanly() {
        assert_eq!(
            classify_foreground_label(Some("app.lawnchair"), "com.roblox.client").as_deref(),
            Some("Home")
        );
        assert_eq!(
            classify_foreground_label(Some("com.mumu.launcher"), "com.roblox.client").as_deref(),
            Some("Home")
        );
        assert_eq!(
            classify_foreground_label(Some("com.ldmnq.launcher3"), "com.roblox.client").as_deref(),
            Some("Home")
        );
        assert_eq!(
            classify_foreground_label(Some("com.roblox.client"), "com.roblox.client").as_deref(),
            Some("Roblox")
        );
        assert_eq!(
            classify_foreground_label(Some("com.android.settings.root"), "com.roblox.client")
                .as_deref(),
            Some("Settings")
        );
    }
}
