use crate::{
    config::{AppConfig, GlobalConfig, TargetConfig},
    control::ControlServer,
    device::DeviceBackend,
    fsutil,
    paths::AppPaths,
    tui, ui,
    webhook::WebhookClient,
};
use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs,
    io::{self, IsTerminal, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct MonitorOutcome {
    pub uptime_secs: u64,
    pub total_launches: u64,
    pub all_targets_stopped: bool,
}

type CtrlcSlot = Mutex<Option<(Arc<AtomicBool>, thread::Thread)>>;
static CTRLC_SLOT: OnceLock<CtrlcSlot> = OnceLock::new();
static CTRLC_INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();

struct CtrlcRegistration;

impl Drop for CtrlcRegistration {
    fn drop(&mut self) {
        if let Some(slot) = CTRLC_SLOT.get() {
            if let Ok(mut guard) = slot.lock() {
                *guard = None;
            }
        }
    }
}

fn register_ctrlc_target(
    running: Arc<AtomicBool>,
    monitor_thread: thread::Thread,
) -> Result<CtrlcRegistration> {
    let slot = CTRLC_SLOT.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((running, monitor_thread));
    }
    let installed = CTRLC_INSTALLED.get_or_init(|| {
        ctrlc::set_handler(move || {
            if let Some(slot) = CTRLC_SLOT.get() {
                if let Ok(guard) = slot.lock() {
                    if let Some((flag, thread)) = guard.as_ref() {
                        flag.store(false, Ordering::SeqCst);
                        thread.unpark();
                    }
                }
            }
        })
        .map_err(|error| error.to_string())
    });
    if let Err(reason) = installed {
        anyhow::bail!("Could not install Ctrl+C handler: {reason}");
    }
    Ok(CtrlcRegistration)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MonitorInput {
    None,
    Resize,
    Stop,
    SelectPrev,
    SelectNext,
    SelectIndex(usize),
    TogglePause,
    ChangeGame,
}

fn poll_monitor_input(timeout: Duration, running: &Arc<AtomicBool>) -> MonitorInput {
    let mut signal = MonitorInput::None;
    if event::poll(timeout).unwrap_or(false) {
        while event::poll(Duration::ZERO).unwrap_or(false) {
            match event::read() {
                Ok(Event::Resize(_, _)) => {
                    if signal == MonitorInput::None {
                        signal = MonitorInput::Resize;
                    }
                }
                Ok(Event::Key(key))
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    let is_ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'));
                    let is_stop_key = !key.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(
                            key.code,
                            KeyCode::Char('s')
                                | KeyCode::Char('S')
                                | KeyCode::Char('q')
                                | KeyCode::Char('Q')
                                | KeyCode::Esc
                        );
                    if is_ctrl_c || is_stop_key {
                        running.store(false, Ordering::SeqCst);
                        return MonitorInput::Stop;
                    }
                    if !key.modifiers.contains(KeyModifiers::CONTROL) {
                        match key.code {
                            KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('K') => {
                                return MonitorInput::SelectPrev;
                            }
                            KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('J') => {
                                return MonitorInput::SelectNext;
                            }
                            KeyCode::Char('p') | KeyCode::Char('P') => {
                                return MonitorInput::TogglePause;
                            }
                            KeyCode::Char('g') | KeyCode::Char('G') => {
                                return MonitorInput::ChangeGame;
                            }
                            KeyCode::Char(c @ '1'..='9') => {
                                return MonitorInput::SelectIndex((c as usize) - ('1' as usize));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    signal
}

/// Serializes multi-VM cold launches so 3-4 Android VMs do not starve each other
/// during startup. Releases early as soon as the launching target enters a live game.
#[derive(Default)]
struct LaunchQueue {
    holder: Option<(String, Instant)>,
}

impl LaunchQueue {
    fn try_acquire(&mut self, name: &str, now: Instant, stagger: Duration) -> bool {
        if stagger.is_zero() {
            return true;
        }
        if let Some((ref current, started_at)) = self.holder {
            if current == name {
                return true;
            }
            if now.saturating_duration_since(started_at) < stagger {
                return false;
            }
        }
        self.holder = Some((name.to_owned(), now));
        true
    }

    fn release_if_holder(&mut self, name: &str) {
        if self
            .holder
            .as_ref()
            .is_some_and(|(current, _)| current == name)
        {
            self.holder = None;
        }
    }
}

/// Lightweight cached TCP reachability probe to avoid burning the 5-in-15m recovery
/// budget during brief host Wi-Fi / ISP outages.
struct NetworkReachabilityCache {
    last_checked: Option<Instant>,
    last_result: bool,
}

impl NetworkReachabilityCache {
    fn new() -> Self {
        Self {
            last_checked: None,
            last_result: true,
        }
    }

    fn is_roblox_reachable(&mut self, now: Instant) -> bool {
        const TTL: Duration = Duration::from_secs(10);
        if let Some(checked) = self.last_checked {
            if now.saturating_duration_since(checked) < TTL {
                return self.last_result;
            }
        }
        let reachable = std::net::ToSocketAddrs::to_socket_addrs(&("www.roblox.com", 443))
            .ok()
            .and_then(|mut addrs| addrs.next())
            .is_some_and(|addr| {
                std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)).is_ok()
            });
        self.last_checked = Some(now);
        self.last_result = reachable;
        reachable
    }
}

fn target_game_display(target: &TargetConfig) -> String {
    let trimmed = target.game.trim();
    if !trimmed.is_empty() {
        trimmed.to_owned()
    } else if !target.private_link.is_empty() {
        "Private Server".to_owned()
    } else if !target.place_id.is_empty() {
        format!("Place {}", target.place_id)
    } else {
        "Roblox".to_owned()
    }
}

/// Format the live OS/engine-detected EXPERIENCE column text without ever copying config names.
/// Progression: `VM starting...` -> `Home` -> `Roblox` / `Roblox (Home)` -> `Joining <Game>...` -> `<Detected Game>`.
fn format_live_experience(
    probe: &crate::device::SessionProbe,
    cached_place_id: Option<&str>,
    cached_game_name: Option<&str>,
) -> String {
    use crate::login_state::LoginState;

    let live_name = probe.detected_game_name.as_deref().or(cached_game_name);
    let live_place = probe.detected_place_id.as_deref().or(cached_place_id);

    match probe.state {
        LoginState::ExperienceActive => match (live_name, live_place) {
            (Some(name), _) => name.to_owned(),
            (None, Some(pid)) => format!("Place {pid}"),
            (None, None) => "In Roblox experience".to_owned(),
        },
        LoginState::Loading => match (live_name, live_place) {
            (Some(name), _) => format!("Joining {name}..."),
            (None, Some(pid)) => format!("Joining Place {pid}..."),
            (None, None) => "Roblox".to_owned(),
        },
        LoginState::HomeScreen => "Roblox (Home)".to_owned(),
        LoginState::Backgrounded => probe
            .foreground_label
            .clone()
            .unwrap_or_else(|| "Home".to_owned()),
        LoginState::ExperienceDisconnected => "Disconnected".to_owned(),
        LoginState::ExperienceKicked => "Kicked".to_owned(),
        LoginState::ExperienceBanned => "Banned".to_owned(),
        LoginState::LoggedOut => "Logged out".to_owned(),
        LoginState::ChallengeRequired => "Verification / CAPTCHA".to_owned(),
        LoginState::NetworkError => "Network error".to_owned(),
        LoginState::LikelyLoggedIn | LoginState::Unknown => "Roblox".to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_monitor_input(
    sig: MonitorInput,
    targets: &mut [Runtime],
    selected_enabled_idx: &mut usize,
    config_games: &mut std::collections::BTreeMap<String, String>,
    global: &GlobalConfig,
    paths: &AppPaths,
    launch_queue: &mut LaunchQueue,
    webhook: &mut WebhookClient,
    started_at: Instant,
    in_hud: bool,
    activity: &mut VecDeque<(ui::Tone, String)>,
) {
    let enabled_positions: Vec<usize> = targets
        .iter()
        .enumerate()
        .filter_map(|(idx, rt)| rt.target.enabled.then_some(idx))
        .collect();
    if enabled_positions.is_empty() {
        *selected_enabled_idx = 0;
        return;
    }
    let count = enabled_positions.len();
    if *selected_enabled_idx >= count {
        *selected_enabled_idx = count - 1;
    }

    match sig {
        MonitorInput::SelectPrev => {
            *selected_enabled_idx = if *selected_enabled_idx == 0 {
                count - 1
            } else {
                *selected_enabled_idx - 1
            };
        }
        MonitorInput::SelectNext => {
            *selected_enabled_idx = (*selected_enabled_idx + 1) % count;
        }
        MonitorInput::SelectIndex(idx) => {
            if idx < count {
                *selected_enabled_idx = idx;
            }
        }
        MonitorInput::TogglePause => {
            let target_pos = enabled_positions[*selected_enabled_idx];
            let runtime = &mut targets[target_pos];
            if runtime.user_paused {
                runtime.user_paused = false;
                runtime.terminal_stopped = false;
                runtime.state.consecutive_failures = 0;
                runtime.consecutive_launch_failures = 0;
                runtime.recent_recovery_timestamps.clear();
                runtime.state.last_error.clear();
                runtime.cooldown_until = None;
                runtime.session_recovery_until = None;
                runtime.state.state = "starting".into();
                let msg = format!("{} · Resumed monitoring", runtime.target.name);
                push_activity(activity, started_at, in_hud, ui::Tone::Green, msg.clone());
                let _ = append_event(paths, &msg);
            } else {
                runtime.user_paused = true;
                launch_queue.release_if_holder(&runtime.target.name);
                runtime.state.state = "paused (manual)".into();
                runtime.state.last_error.clear();
                let msg = format!(
                    "{} · Paused manually (press P to resume)",
                    runtime.target.name
                );
                push_activity(activity, started_at, in_hud, ui::Tone::Amber, msg.clone());
                let _ = append_event(paths, &msg);
            }
        }
        MonitorInput::ChangeGame => {
            let target_pos = enabled_positions[*selected_enabled_idx];
            let account_name = targets[target_pos].target.name.clone();
            let current_game = targets[target_pos].state.game.clone();
            match crate::config::prompt_live_game_change(&account_name, &current_game, config_games)
            {
                Ok(Some(dest)) => {
                    let runtime = &mut targets[target_pos];
                    dest.apply_to(&mut runtime.target);
                    runtime.state.game = target_game_display(&runtime.target);
                    if !dest.place_id.is_empty() && !dest.game.trim().is_empty() {
                        config_games.insert(dest.game.clone(), dest.place_id.clone());
                    }

                    // Persist the new destination to config.json without interrupting other accounts.
                    if let Ok(mut disk_cfg) = AppConfig::load(&paths.config_file) {
                        if let Some(saved) = disk_cfg
                            .targets
                            .iter_mut()
                            .find(|t| t.name == runtime.target.name)
                        {
                            dest.apply_to(saved);
                        }
                        if !dest.place_id.is_empty() && !dest.game.trim().is_empty() {
                            disk_cfg
                                .games
                                .insert(dest.game.clone(), dest.place_id.clone());
                        }
                        if let Err(err) = disk_cfg.save(&paths.config_file) {
                            push_activity(
                                activity,
                                started_at,
                                in_hud,
                                ui::Tone::Amber,
                                format!(
                                    "{} · Switched live, but config save failed: {err:#}",
                                    runtime.target.name
                                ),
                            );
                        }
                    }

                    // Reset recovery/pause counters and launch the newly confirmed game immediately.
                    runtime.user_paused = false;
                    runtime.terminal_stopped = false;
                    runtime.state.consecutive_failures = 0;
                    runtime.consecutive_launch_failures = 0;
                    runtime.recent_recovery_timestamps.clear();
                    runtime.session_disconnect_checks = 0;
                    runtime.home_screen_checks = 0;
                    runtime.backgrounded_checks = 0;
                    runtime.loading_screen_since = None;
                    runtime.loading_stall_detected = false;
                    runtime.session_verified_active = false;
                    runtime.session_probe_invalidated |= runtime.session_probe.is_some();
                    runtime.last_session_observation = None;
                    runtime.last_session_observation_at = None;
                    runtime.cooldown_until = None;
                    runtime.session_recovery_until = None;
                    runtime.missed_checks = 0;
                    runtime.launch_on_start = false;

                    let _ = runtime.backend.force_stop(&runtime.target.package);
                    let now = Instant::now();
                    match runtime.backend.launch(&runtime.target) {
                        Ok(()) => {
                            runtime.pending_launch_accepted = true;
                            runtime.pending_launch_was_cold = true;
                            runtime.loading_until =
                                Some(now + Duration::from_secs(global.loading_timeout_seconds));
                            runtime.state.state = "launching".into();
                            runtime.state.experience = "Launching new game...".into();
                            runtime.state.last_error.clear();
                            let detail = format!(
                                "{} · Switched game to {} and launched",
                                runtime.target.name,
                                dest.summary()
                            );
                            push_activity(
                                activity,
                                started_at,
                                in_hud,
                                ui::Tone::Green,
                                detail.clone(),
                            );
                            let _ = webhook.notify(
                                "Switched Roblox game",
                                &detail,
                                &format!("game-switch:{}", runtime.target.name),
                            );
                            let _ = append_event(paths, &detail);
                        }
                        Err(err) => {
                            runtime.state.state = "cooldown".into();
                            runtime.state.last_error =
                                format!("Game switch launch failed: {err:#}");
                            runtime.cooldown_until = Some(now + retry_delay(global, 1));
                            let detail = format!(
                                "{} · Saved {} but launch failed: {err:#}",
                                runtime.target.name,
                                dest.summary()
                            );
                            push_activity(
                                activity,
                                started_at,
                                in_hud,
                                ui::Tone::Amber,
                                detail.clone(),
                            );
                            let _ = append_event(paths, &detail);
                        }
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    push_activity(
                        activity,
                        started_at,
                        in_hud,
                        ui::Tone::Amber,
                        format!("{account_name} · Game switch error: {err:#}"),
                    );
                }
            }
        }
        MonitorInput::None | MonitorInput::Resize | MonitorInput::Stop => {}
    }
}

fn push_activity(
    activity: &mut VecDeque<(ui::Tone, String)>,
    started_at: Instant,
    in_hud: bool,
    tone: ui::Tone,
    message: impl Into<String>,
) {
    let msg = message.into();
    if !in_hud {
        match tone {
            ui::Tone::Green => ui::success(&msg),
            ui::Tone::Amber => ui::warning(&msg),
            ui::Tone::Red => ui::error(&msg),
            _ => ui::info(&msg),
        }
    }
    let stamp = format_monitor_uptime(started_at.elapsed().as_secs());
    activity.push_back((tone, format!("[{stamp}] {msg}")));
    while activity.len() > 24 {
        activity.pop_front();
    }
}

#[derive(Clone, Serialize)]
struct TargetStatus {
    name: String,
    package: String,
    game: String,
    experience: String,
    enabled: bool,
    state: String,
    launches_started: u64,
    consecutive_failures: u32,
    last_error: String,
}
#[derive(Serialize)]
struct Snapshot {
    application: &'static str,
    version: &'static str,
    running: bool,
    pid: u32,
    updated_unix: u64,
    started_unix: u64,
    uptime_seconds: u64,
    launches_started: u64,
    targets: Vec<TargetStatus>,
}
struct Runtime {
    target: TargetConfig,
    backend: Arc<dyn DeviceBackend>,
    state: TargetStatus,
    session_probe: Option<Receiver<Result<crate::device::SessionProbe, String>>>,
    last_session_probe: Option<Instant>,
    session_probe_started_at: Option<Instant>,
    session_probe_invalidated: bool,
    last_session_observation: Option<crate::login_state::LoginState>,
    last_session_observation_at: Option<Instant>,
    /// Live Place ID detected from Roblox engine `logcat` for the current session (never config).
    detected_place_id: Option<String>,
    /// Live experience title resolved from `detected_place_id` via Roblox API (never config).
    detected_game_name: Option<String>,
    loading_screen_since: Option<Instant>,
    loading_stall_detected: bool,
    /// True once `logcat` confirms `ExperienceActive` for the current running process.
    /// Prevents false loading-stall kills while already connected to a live server.
    session_verified_active: bool,
    /// True when the user manually paused this account inside the live Monitor HUD (`P`).
    user_paused: bool,
    session_disconnect_checks: u32,
    home_screen_checks: u32,
    backgrounded_checks: u32,
    session_recovery_until: Option<Instant>,
    session_kick_count: u32,
    last_kick_at: Option<Instant>,
    session_kick_pending: bool,
    session_kick_latched: bool,
    /// Timestamps of automatic recoveries (disconnect, loading stall, Home screen, kick rejoin, process-absence relaunch) in the rolling window.
    recent_recovery_timestamps: Vec<Instant>,
    consecutive_launch_failures: u32,
    last_vm_restart_at: Option<Instant>,
    terminal_failure_pending: bool,
    terminal_failure_reason: String,
    terminal_stopped: bool,
    missed_checks: u32,
    loading_until: Option<Instant>,
    cooldown_until: Option<Instant>,
    running_since: Option<Instant>,
    pending_launch_accepted: bool,
    pending_launch_was_cold: bool,
    launch_on_start: bool,
}

pub fn run(
    config: AppConfig,
    paths: &AppPaths,
    initial_target: Option<TargetConfig>,
    backends: Vec<Box<dyn DeviceBackend>>,
) -> Result<MonitorOutcome> {
    if backends.len() != config.targets.len() {
        anyhow::bail!("The monitor needs exactly one device backend for each configured account.");
    }
    paths.ensure_directories()?;
    let mut webhook = WebhookClient::new(config.global.webhook_url.clone(), Duration::from_secs(4));
    let running = Arc::new(AtomicBool::new(true));
    let _control_server = {
        #[cfg(any(unix, windows))]
        {
            Some(ControlServer::start(paths, Arc::clone(&running))?)
        }
        #[cfg(not(any(unix, windows)))]
        {
            None::<ControlServer>
        }
    };
    let _ctrlc_guard = register_ctrlc_target(Arc::clone(&running), thread::current())?;

    let mut hud_guard = if tui::is_interactive() {
        tui::TerminalGuard::enter().ok()
    } else {
        None
    };
    let in_hud = hud_guard.is_some();

    // The control server acquires the single-instance lock before monitoring.
    // A selected launch is queued for the monitor loop instead of performing
    // device I/O here, so a temporary startup disconnect cannot abort monitoring.
    let mut config_games = config.games.clone();
    let mut targets: Vec<Runtime> = config
        .targets
        .into_iter()
        .zip(backends)
        .map(|(target, backend)| {
            let enabled = target.enabled;
            let launch_on_start = initial_target
                .as_ref()
                .is_some_and(|initial| initial.name == target.name);
            let game_label = target_game_display(&target);
            Runtime {
                backend: Arc::from(backend),
                state: TargetStatus {
                    name: target.name.clone(),
                    package: target.package.clone(),
                    game: game_label,
                    experience: "not checked".into(),
                    enabled,
                    state: if !enabled { "disabled" } else { "starting" }.into(),
                    launches_started: 0,
                    consecutive_failures: 0,
                    last_error: String::new(),
                },
                target,
                missed_checks: 0,
                session_probe: None,
                last_session_probe: None,
                session_probe_started_at: None,
                session_probe_invalidated: false,
                last_session_observation: None,
                last_session_observation_at: None,
                detected_place_id: None,
                detected_game_name: None,
                loading_screen_since: None,
                loading_stall_detected: false,
                session_verified_active: false,
                user_paused: false,
                session_disconnect_checks: 0,
                home_screen_checks: 0,
                backgrounded_checks: 0,
                session_recovery_until: None,
                session_kick_count: 0,
                last_kick_at: None,
                session_kick_pending: false,
                session_kick_latched: false,
                recent_recovery_timestamps: Vec::new(),
                consecutive_launch_failures: 0,
                last_vm_restart_at: None,
                terminal_failure_pending: false,
                terminal_failure_reason: String::new(),
                terminal_stopped: false,
                loading_until: None,
                cooldown_until: None,
                running_since: None,
                pending_launch_accepted: false,
                pending_launch_was_cold: false,
                launch_on_start,
            }
        })
        .collect();

    let started_at = Instant::now();
    let started_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let ocr_engine = crate::ocr::OcrEngineMode::from_config(&config.global.ocr_engine);
    let ocr_region = crate::ocr::OcrRegionMode::from_config(&config.global.ocr_region);
    crate::ocr::set_runtime_options(ocr_engine, ocr_region);
    let ocr_enabled = crate::ocr::is_available_for(ocr_engine);
    let mut activity: VecDeque<(ui::Tone, String)> = VecDeque::new();
    let enabled_count = targets.iter().filter(|item| item.target.enabled).count();
    let detection_summary = if ocr_engine == crate::ocr::OcrEngineMode::Off {
        "Process checks only (screen OCR disabled in settings)"
    } else if ocr_enabled {
        if ocr_region == crate::ocr::OcrRegionMode::Center {
            "Process checks + modal-only center-crop OCR (ignores corner chat/HUD)"
        } else {
            "Process checks + periodic Roblox error-screen checks (local OCR)"
        }
    } else {
        #[cfg(windows)]
        {
            match crate::ocr::probe_windows_ocr_status() {
                crate::ocr::WindowsOcrStatus::RuntimeUnavailable { .. } => {
                    "Process checks (Windows OCR runtime unavailable; run 'rejoiner config ocr --install-fallback' for Tesseract)"
                }
                _ => {
                    "Process checks (install a Windows OCR language pack or run 'rejoiner config ocr --install-fallback')"
                }
            }
        }
        #[cfg(not(windows))]
        {
            "Process checks (install 'pkg install tesseract' for disconnect-screen OCR)"
        }
    };

    if !in_hud {
        ui::header("Hoho Rejoiner · Monitor", env!("CARGO_PKG_VERSION"));
        println!(
            "  Mode       Foreground · {}",
            targets
                .first()
                .map(|runtime| runtime.backend.name())
                .unwrap_or("no device")
        );
        println!("  Targets    {enabled_count}");
        println!("  Stop       {}", stop_hint());
        println!("  Detection  {detection_summary}");
        println!();
    } else {
        push_activity(
            &mut activity,
            started_at,
            in_hud,
            ui::Tone::Cyan,
            format!(
                "Monitoring {enabled_count} account(s) · {}",
                if ocr_enabled {
                    "Engine logcat + OCR active"
                } else {
                    "Engine logcat active"
                }
            ),
        );
        let initial_dashboard = status_text(&targets);
        render_status(
            hud_guard.as_mut(),
            &targets,
            &initial_dashboard,
            "",
            0,
            &activity,
            ocr_enabled,
            Some(0),
        );
    }

    for runtime in &mut targets {
        if !running.load(Ordering::SeqCst) {
            break;
        }
        if in_hud && poll_monitor_input(Duration::ZERO, &running) == MonitorInput::Stop {
            break;
        }
        if !runtime.target.enabled {
            continue;
        }
        match runtime
            .backend
            .is_package_installed(&runtime.target.package)
        {
            Ok(true) => {}
            Ok(false) => {
                runtime.state.state = "unavailable".into();
                runtime.state.last_error =
                    "Configured Roblox package is not installed on this device".into();
                push_activity(
                    &mut activity,
                    started_at,
                    in_hud,
                    ui::Tone::Amber,
                    format!("{} · {}", runtime.state.name, runtime.state.last_error),
                );
            }
            Err(error) => {
                if is_background_vm_transition(&error) {
                    record_background_vm_transition(runtime, Instant::now(), &error);
                    push_activity(
                        &mut activity,
                        started_at,
                        in_hud,
                        ui::Tone::Cyan,
                        format!("{} · {}", runtime.state.name, runtime.state.last_error),
                    );
                } else {
                    let detail = record_device_error(runtime, &config.global, &error);
                    push_activity(
                        &mut activity,
                        started_at,
                        in_hud,
                        ui::Tone::Amber,
                        format!("{} · {detail}", runtime.state.name),
                    );
                    let _ = webhook.notify(
                        "Device temporarily unavailable",
                        &format!("{}\n{detail}", runtime.state.name),
                        &format!("device-unavailable:{}", runtime.state.name),
                    );
                    let _ = append_event(paths, &format!("{}: {detail}", runtime.state.name));
                }
            }
        }
    }

    let start_webhook_body = if ocr_enabled {
        format!(
            "Monitoring {enabled_count} configured Roblox target(s) with process checks and periodic visual session inspection."
        )
    } else {
        format!(
            "Monitoring {enabled_count} configured Roblox target(s) with process checks for crash recovery."
        )
    };
    let _ = webhook.notify("Monitor started", &start_webhook_body, "monitor-started");
    let _ = append_event(
        paths,
        &format!("Monitor started; enabled targets: {enabled_count}"),
    );

    let mut last_status = Instant::now();
    let mut last_snapshot = Instant::now();
    let mut last_dashboard = String::new();
    let mut all_targets_stopped = false;
    let mut selected_enabled_idx: usize = 0;
    let mut launch_queue = LaunchQueue::default();
    let mut net_cache = NetworkReachabilityCache::new();
    let launch_stagger = Duration::from_secs(config.global.launch_stagger_seconds);
    let mut last_terminal_size = if io::stdout().is_terminal() {
        crossterm::terminal::size().ok()
    } else {
        None
    };
    if in_hud && running.load(Ordering::SeqCst) {
        let dashboard = status_text(&targets);
        render_status(
            hud_guard.as_mut(),
            &targets,
            &dashboard,
            &last_dashboard,
            started_at.elapsed().as_secs(),
            &activity,
            ocr_enabled,
            in_hud.then_some(selected_enabled_idx),
        );
        last_dashboard = dashboard;
    }
    while running.load(Ordering::SeqCst) {
        if in_hud {
            let sig = poll_monitor_input(Duration::ZERO, &running);
            if sig == MonitorInput::Stop {
                break;
            }
            if sig != MonitorInput::None {
                handle_monitor_input(
                    sig,
                    &mut targets,
                    &mut selected_enabled_idx,
                    &mut config_games,
                    &config.global,
                    paths,
                    &mut launch_queue,
                    &mut webhook,
                    started_at,
                    in_hud,
                    &mut activity,
                );
                let dashboard = status_text(&targets);
                render_status(
                    hud_guard.as_mut(),
                    &targets,
                    &dashboard,
                    &last_dashboard,
                    started_at.elapsed().as_secs(),
                    &activity,
                    ocr_enabled,
                    Some(selected_enabled_idx),
                );
                last_dashboard = dashboard;
                last_status = Instant::now();
            }
        }
        let now = Instant::now();
        let any_active_target = targets.iter().any(|runtime| {
            runtime.target.enabled
                && !runtime.terminal_stopped
                && runtime.state.state != "unavailable"
        });
        if !any_active_target {
            all_targets_stopped = true;
            let dashboard = status_text(&targets);
            push_activity(
                &mut activity,
                started_at,
                in_hud,
                ui::Tone::Amber,
                "All enabled targets stopped or became unavailable. Exiting monitor.",
            );
            if dashboard != last_dashboard || in_hud {
                render_status(
                    hud_guard.as_mut(),
                    &targets,
                    &dashboard,
                    &last_dashboard,
                    started_at.elapsed().as_secs(),
                    &activity,
                    ocr_enabled,
                    in_hud.then_some(selected_enabled_idx),
                );
            }
            let _ = append_event(
                paths,
                "All enabled targets reached a terminal stopped/unavailable state; exiting monitor.",
            );
            break;
        }
        let active_device_packages: Vec<(String, String)> = targets
            .iter()
            .filter(|r| r.target.enabled && !r.terminal_stopped && !r.user_paused)
            .map(|r| {
                let device = if let Some(vm) = r.target.mumu_vm_index {
                    format!("mumu:{vm}")
                } else if let Some(vm) = r.target.ldplayer_instance {
                    format!("ldplayer:{vm}")
                } else {
                    format!(
                        "adb:{}",
                        r.target
                            .adb_serial
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                    )
                };
                (device, r.target.package.to_ascii_lowercase())
            })
            .collect();
        for runtime in &mut targets {
            if !runtime.target.enabled || runtime.state.state == "unavailable" {
                continue;
            }
            if runtime.terminal_stopped {
                launch_queue.release_if_holder(&runtime.target.name);
                continue;
            }
            if runtime.user_paused {
                launch_queue.release_if_holder(&runtime.target.name);
                runtime.state.state = "paused (manual)".into();
                continue;
            }
            if matches!(
                runtime.state.state.as_str(),
                "device unavailable" | "restarting VM" | "starting"
            ) && runtime
                .cooldown_until
                .is_some_and(|deadline| now < deadline)
            {
                continue;
            }
            if let Some(receiver) = runtime.session_probe.take() {
                match receiver.try_recv() {
                    Ok(Ok(probe)) => {
                        let observation = probe.state;
                        if !session_probe_result_is_usable(
                            runtime.session_probe_invalidated,
                            runtime.session_probe_started_at,
                            now,
                        ) {
                            // An interrupted or late result must not revive an expired observation.
                            runtime.state.experience = if runtime.session_probe_invalidated {
                                "unknown (probe invalidated by device error)".into()
                            } else {
                                "unknown (probe timed out)".into()
                            };
                            runtime.last_session_observation = None;
                            runtime.last_session_observation_at = None;
                            runtime.session_disconnect_checks = 0;
                            runtime.home_screen_checks = 0;
                            runtime.backgrounded_checks = 0;
                        } else {
                            // Update live engine-detected Place ID / game name (never copied from config).
                            if matches!(
                                observation,
                                crate::login_state::LoginState::HomeScreen
                                    | crate::login_state::LoginState::Backgrounded
                                    | crate::login_state::LoginState::LoggedOut
                            ) {
                                runtime.detected_place_id = None;
                                runtime.detected_game_name = None;
                            } else {
                                if let Some(pid) = probe.detected_place_id.clone() {
                                    if runtime.detected_place_id.as_deref() != Some(pid.as_str()) {
                                        runtime.detected_game_name = None;
                                    }
                                    runtime.detected_place_id = Some(pid);
                                }
                                if let Some(name) = probe.detected_game_name.clone() {
                                    runtime.detected_game_name = Some(name);
                                }
                            }

                            let (new_kick_observation, kick_latched) =
                                kick_screen_transition(runtime.session_kick_latched, observation);
                            runtime.session_kick_latched = kick_latched;
                            runtime.state.experience = format_live_experience(
                                &probe,
                                runtime.detected_place_id.as_deref(),
                                runtime.detected_game_name.as_deref(),
                            );
                            if observation == crate::login_state::LoginState::ExperienceActive {
                                if recovery_can_be_confirmed(
                                    &runtime.state.state,
                                    runtime.session_recovery_until.is_some(),
                                ) {
                                    runtime.state.state = "fixed".into();
                                    runtime.state.last_error.clear();
                                    runtime.session_recovery_until = None;
                                } else if runtime.state.state == "paused" {
                                    // Manual recovery confirmed: clear non-terminal failure pause.
                                    runtime.state.state = "running".into();
                                    runtime.state.consecutive_failures = 0;
                                    runtime.consecutive_launch_failures = 0;
                                    runtime.state.last_error.clear();
                                    runtime.session_recovery_until = None;
                                }
                            } else if runtime.state.state == "fixed"
                                && matches!(
                                    observation,
                                    crate::login_state::LoginState::ExperienceDisconnected
                                        | crate::login_state::LoginState::HomeScreen
                                        | crate::login_state::LoginState::Backgrounded
                                        | crate::login_state::LoginState::NetworkError
                                        | crate::login_state::LoginState::LoggedOut
                                        | crate::login_state::LoginState::ChallengeRequired
                                )
                            {
                                runtime.state.state = "running".into();
                            }
                            runtime.last_session_observation = Some(observation);
                            runtime.last_session_observation_at = Some(now);
                            match observation {
                                crate::login_state::LoginState::ExperienceActive => {
                                    runtime.session_verified_active = true;
                                    launch_queue.release_if_holder(&runtime.target.name);
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                }
                                crate::login_state::LoginState::Loading => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    if !runtime.session_verified_active {
                                        let since =
                                            *runtime.loading_screen_since.get_or_insert(now);
                                        let stall_limit = loading_stall_timeout(&config.global);
                                        if now.duration_since(since) >= stall_limit {
                                            runtime.loading_stall_detected = true;
                                        }
                                    } else {
                                        runtime.loading_screen_since = None;
                                        runtime.loading_stall_detected = false;
                                    }
                                }
                                crate::login_state::LoginState::ExperienceDisconnected
                                | crate::login_state::LoginState::NetworkError => {
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.session_disconnect_checks =
                                        runtime.session_disconnect_checks.saturating_add(1);
                                }
                                crate::login_state::LoginState::HomeScreen => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    if home_screen_past_startup_grace(
                                        runtime.running_since,
                                        runtime.session_recovery_until,
                                        now,
                                    ) {
                                        runtime.home_screen_checks =
                                            runtime.home_screen_checks.saturating_add(1);
                                    } else {
                                        runtime.home_screen_checks = 0;
                                    }
                                }
                                crate::login_state::LoginState::Backgrounded => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    let my_device = if let Some(vm) = runtime.target.mumu_vm_index {
                                        format!("mumu:{vm}")
                                    } else if let Some(vm) = runtime.target.ldplayer_instance {
                                        format!("ldplayer:{vm}")
                                    } else {
                                        format!(
                                            "adb:{}",
                                            runtime
                                                .target
                                                .adb_serial
                                                .as_deref()
                                                .unwrap_or("")
                                                .to_ascii_lowercase()
                                        )
                                    };
                                    let my_pkg = runtime.target.package.to_ascii_lowercase();
                                    let sibling_foreground =
                                        probe.foreground_package.as_deref().is_some_and(|fg| {
                                            let fg_lower = fg.to_ascii_lowercase();
                                            fg_lower != my_pkg
                                                && active_device_packages.iter().any(
                                                    |(dev, pkg)| {
                                                        dev == &my_device && pkg == &fg_lower
                                                    },
                                                )
                                        });
                                    if sibling_foreground {
                                        // Another monitored clone on this same device is foreground;
                                        // do not treat it as a crash or ping-pong force-stops.
                                        runtime.backgrounded_checks = 0;
                                    } else if backgrounded_past_startup_grace(
                                        runtime.running_since,
                                        runtime.session_recovery_until,
                                        now,
                                    ) {
                                        runtime.backgrounded_checks =
                                            runtime.backgrounded_checks.saturating_add(1);
                                    } else {
                                        runtime.backgrounded_checks = 0;
                                    }
                                }
                                crate::login_state::LoginState::LoggedOut => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    let msg =
                                        "Roblox appears logged out; manual sign-in is required.";
                                    if runtime.state.last_error != msg {
                                        runtime.state.last_error = msg.into();
                                        let detail = format!("{} · {msg}", runtime.target.name);
                                        let _ = webhook.notify(
                                            "Roblox logged out — manual sign-in needed",
                                            &detail,
                                            &format!("logged-out:{}", runtime.target.name),
                                        );
                                        let _ = append_event(paths, &detail);
                                    }
                                }
                                crate::login_state::LoginState::ChallengeRequired => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    let msg = "Roblox requires manual verification/CAPTCHA.";
                                    if runtime.state.last_error != msg {
                                        runtime.state.last_error = msg.into();
                                        let detail = format!("{} · {msg}", runtime.target.name);
                                        let _ = webhook.notify(
                                            "Roblox verification required",
                                            &detail,
                                            &format!("challenge:{}", runtime.target.name),
                                        );
                                        let _ = append_event(paths, &detail);
                                    }
                                }
                                crate::login_state::LoginState::ExperienceKicked => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    if new_kick_observation {
                                        runtime.session_kick_count =
                                            runtime.session_kick_count.saturating_add(1);
                                        runtime.last_kick_at = Some(now);
                                        if kick_limit_reached(runtime.session_kick_count) {
                                            runtime.terminal_failure_pending = true;
                                            runtime.terminal_failure_reason = format!(
                                                "Repeated experience kicks detected ({}/{})",
                                                runtime.session_kick_count, SESSION_KICK_LIMIT
                                            );
                                        } else {
                                            runtime.session_kick_pending = true;
                                        }
                                    }
                                }
                                crate::login_state::LoginState::ExperienceBanned => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    runtime.terminal_failure_pending = true;
                                    runtime.terminal_failure_reason =
                                        "An explicit experience ban was detected".into();
                                }
                                _ => {
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                }
                            }
                        }
                        runtime.session_probe_started_at = None;
                        runtime.session_probe_invalidated = false;
                    }
                    Ok(Err(_)) => {
                        runtime.state.experience = if runtime.session_probe_invalidated {
                            "unknown (visual probe invalidated by device error)".into()
                        } else if session_probe_timed_out(runtime.session_probe_started_at, now) {
                            "unknown (visual probe timed out)".into()
                        } else {
                            "unknown (visual probe unavailable)".into()
                        };
                        runtime.session_probe_started_at = None;
                        runtime.session_probe_invalidated = false;
                        runtime.last_session_observation = None;
                        runtime.last_session_observation_at = None;
                        runtime.session_disconnect_checks = 0;
                        runtime.home_screen_checks = 0;
                        runtime.backgrounded_checks = 0;
                    }
                    Err(TryRecvError::Empty) => {
                        if session_probe_timed_out(runtime.session_probe_started_at, now) {
                            runtime.state.experience = "unknown (visual probe timed out)".into();
                            runtime.last_session_observation = None;
                            runtime.last_session_observation_at = None;
                            runtime.session_disconnect_checks = 0;
                            runtime.home_screen_checks = 0;
                            runtime.backgrounded_checks = 0;
                        }
                        // Keep the receiver while the worker is still running. This
                        // bounds each target to one probe thread, even if ADB hangs.
                        runtime.session_probe = Some(receiver);
                    }
                    Err(TryRecvError::Disconnected) => {
                        runtime.state.experience =
                            if session_probe_timed_out(runtime.session_probe_started_at, now) {
                                "unknown (visual probe timed out)".into()
                            } else {
                                "unknown (visual probe stopped)".into()
                            };
                        runtime.session_probe_started_at = None;
                        runtime.session_probe_invalidated = false;
                        runtime.last_session_observation = None;
                        runtime.last_session_observation_at = None;
                        runtime.session_disconnect_checks = 0;
                        runtime.home_screen_checks = 0;
                        runtime.backgrounded_checks = 0;
                    }
                }
            }
            {
                if kick_window_expired(runtime.last_kick_at, now) {
                    runtime.session_kick_count = 0;
                    runtime.last_kick_at = None;
                }

                if runtime.terminal_failure_pending {
                    runtime.terminal_failure_pending = false;
                    runtime.terminal_stopped = true;
                    let reason = runtime.terminal_failure_reason.clone();
                    #[cfg(windows)]
                    let vm_info: Option<(&'static str, u32)> = runtime
                        .target
                        .mumu_vm_index
                        .map(|vm| ("MuMu", vm))
                        .or_else(|| runtime.target.ldplayer_instance.map(|vm| ("LDPlayer", vm)));
                    #[cfg(windows)]
                    let stop_result: Result<()> = match vm_info {
                        Some(("MuMu", vm_index)) => crate::mumu::stop_quiet(vm_index),
                        Some((_, vm_index)) => crate::ldplayer::stop_quiet(vm_index),
                        None => match runtime.backend.force_stop(&runtime.target.package) {
                            Ok(true) => Ok(()),
                            Ok(false) => Err(anyhow::anyhow!(
                                "Device backend did not confirm the Roblox force-stop; the operation may be unsupported or skipped."
                            )),
                            Err(error) => Err(error.context(
                                "Could not force-stop Roblox after an experience restriction",
                            )),
                        },
                    };
                    #[cfg(not(windows))]
                    let stop_result: Result<()> = match
                        runtime.backend.force_stop(&runtime.target.package)
                    {
                        Ok(true) => Ok(()),
                        Ok(false) => Err(anyhow::anyhow!(
                            "Device backend did not confirm the Roblox force-stop; the operation may be unsupported or skipped."
                        )),
                        Err(error) => Err(error.context("Could not force-stop Roblox after an experience restriction")),
                    };
                    match stop_result {
                        Ok(()) => {
                            runtime.state.state = "stopped (experience restriction)".into();
                            runtime.state.last_error = reason.clone();
                            #[cfg(windows)]
                            let (title, detail) = if let Some((emu, vm)) = vm_info {
                                (
                                    if emu == "LDPlayer" {
                                        "Roblox experience restriction — LDPlayer stopped"
                                    } else {
                                        "Roblox experience restriction — MuMu stopped"
                                    },
                                    format!(
                                        "{} · {emu} VM {vm} stopped. {reason}",
                                        runtime.target.name
                                    ),
                                )
                            } else {
                                (
                                    "Roblox experience restriction — stopped",
                                    format!("{} · Roblox stopped. {}", runtime.target.name, reason),
                                )
                            };
                            #[cfg(not(windows))]
                            let (title, detail) = (
                                "Roblox experience restriction — stopped",
                                format!("{} · Roblox stopped. {}", runtime.target.name, reason),
                            );
                            let _ = webhook.notify(
                                title,
                                &detail,
                                &format!("terminal-stop:{}", runtime.target.name),
                            );
                            let _ = append_event(paths, &detail);
                        }
                        Err(error) => {
                            #[cfg(windows)]
                            let fail_title = if let Some((emu, _)) = vm_info {
                                runtime.state.state = "paused (VM stop failed)".into();
                                runtime.state.last_error =
                                    format!("{reason}; {emu} shutdown failed: {error:#}");
                                "Roblox restriction detected — VM shutdown failed"
                            } else {
                                runtime.state.state = "paused (force-stop failed)".into();
                                runtime.state.last_error =
                                    format!("{reason}; Roblox force-stop failed: {error:#}");
                                "Roblox restriction detected — force-stop failed"
                            };
                            #[cfg(not(windows))]
                            let fail_title = {
                                runtime.state.state = "paused (force-stop failed)".into();
                                runtime.state.last_error =
                                    format!("{reason}; Roblox force-stop failed: {error:#}");
                                "Roblox restriction detected — force-stop failed"
                            };
                            let detail = format!(
                                "{} · {}. Automatic recovery is paused to avoid repeated joins.",
                                runtime.target.name, runtime.state.last_error
                            );
                            let _ = webhook.notify(
                                fail_title,
                                &detail,
                                &format!("terminal-stop-failed:{}", runtime.target.name),
                            );
                            let _ = append_event(paths, &detail);
                        }
                    }
                    continue;
                }

                if runtime.session_kick_pending {
                    runtime.session_kick_pending = false;
                    if !try_record_recovery(&mut runtime.recent_recovery_timestamps, now) {
                        stop_target_on_recovery_limit(
                            runtime,
                            "experience kicks/disconnects",
                            &mut webhook,
                            paths,
                        );
                        continue;
                    }
                    runtime.state.consecutive_failures =
                        runtime.state.consecutive_failures.saturating_add(1);
                    let stop_check = match runtime.backend.force_stop(&runtime.target.package) {
                        Ok(true) => Ok(()),
                        Ok(false) => Err(anyhow::anyhow!(
                            "Device backend did not confirm Roblox force-stop; skipping blind relaunch."
                        )),
                        Err(error) => Err(error),
                    };
                    if let Err(error) = stop_check {
                        let detail = record_device_error(runtime, &config.global, &error);
                        push_activity(
                            &mut activity,
                            started_at,
                            in_hud,
                            ui::Tone::Amber,
                            format!("{} · {detail}", runtime.target.name),
                        );
                        let _ = webhook.notify(
                            "Could not reset Roblox after experience kick",
                            &format!("{}\n{detail}", runtime.target.name),
                            &format!("kick-force-stop-failed:{}", runtime.target.name),
                        );
                        let _ = append_event(paths, &format!("{}: {detail}", runtime.target.name));
                        continue;
                    }
                    match runtime.backend.launch(&runtime.target) {
                        Ok(()) => {
                            runtime.session_probe_invalidated |= runtime.session_probe.is_some();
                            runtime.last_session_observation = None;
                            runtime.last_session_observation_at = None;
                            runtime.session_disconnect_checks = 0;
                            runtime.home_screen_checks = 0;
                            runtime.backgrounded_checks = 0;
                            runtime.session_recovery_until = Some(session_recovery_deadline(
                                now,
                                &config.global,
                                runtime.state.consecutive_failures,
                            ));
                            runtime.loading_until = Some(
                                now + Duration::from_secs(config.global.loading_timeout_seconds),
                            );
                            runtime.last_session_probe = Some(now);
                            runtime.state.state = "rejoining".into();
                            runtime.state.last_error = format!(
                                "Experience kick detected; rejoin requested ({}/{})",
                                runtime.session_kick_count, SESSION_KICK_LIMIT
                            );
                            let detail = format!(
                                "{} ({}) was kicked from the experience. Rejoin request accepted; kick count {}/{}.",
                                runtime.target.name,
                                runtime.target.package,
                                runtime.session_kick_count,
                                SESSION_KICK_LIMIT
                            );
                            let _ = webhook.notify(
                                "Roblox experience kick — rejoin requested",
                                &detail,
                                &format!("kick-rejoin:{}", runtime.target.name),
                            );
                            let _ = append_event(paths, &detail);
                        }
                        Err(error) => {
                            runtime.consecutive_launch_failures =
                                runtime.consecutive_launch_failures.saturating_add(1);
                            runtime.session_recovery_until = Some(
                                now + retry_delay(
                                    &config.global,
                                    runtime.state.consecutive_failures,
                                ),
                            );
                            runtime.state.state = "cooldown".into();
                            runtime.state.last_error =
                                format!("Kick recovery launch request failed: {error:#}");
                            let _ = append_event(
                                paths,
                                &format!("{}: {}", runtime.target.name, runtime.state.last_error),
                            );
                            let _ = maybe_trigger_vm_auto_restart(
                                runtime,
                                now,
                                started_at,
                                in_hud,
                                &mut activity,
                                &mut webhook,
                                paths,
                            );
                        }
                    }
                    // Do not run the process-absence recovery path in the same
                    // iteration as a kick-triggered launch request.
                    continue;
                }
            }
            let recovering_from_device_error = matches!(
                runtime.state.state.as_str(),
                "device unavailable" | "restarting VM" | "reopening VM" | "starting"
            );
            let recovering_from_vm_reboot = matches!(
                runtime.state.state.as_str(),
                "restarting VM" | "reopening VM"
            );
            let alive = match runtime.backend.is_process_running(&runtime.target.package) {
                Ok(alive) => {
                    if recovering_from_device_error {
                        runtime.state.last_error.clear();
                        runtime.cooldown_until = None;
                    }
                    if recovering_from_vm_reboot {
                        let vm_label = if runtime.target.ldplayer_instance.is_some() {
                            "LDPlayer VM"
                        } else {
                            "MuMu VM"
                        };
                        push_activity(
                            &mut activity,
                            started_at,
                            in_hud,
                            ui::Tone::Green,
                            format!(
                                "{} · {vm_label} is back online — resuming monitoring",
                                runtime.target.name
                            ),
                        );
                        let _ = append_event(
                            paths,
                            &format!(
                                "{}: {vm_label} is back online — resuming monitoring",
                                runtime.target.name
                            ),
                        );
                        if !alive {
                            runtime.loading_until = None;
                            runtime.session_recovery_until = None;
                            runtime.missed_checks = 0;
                            runtime.launch_on_start = true;
                        }
                    }
                    alive
                }
                Err(error) => {
                    runtime.running_since = None;
                    if is_background_vm_transition(&error) {
                        let was_reopening = runtime.state.state == "reopening VM";
                        record_background_vm_transition(runtime, now, &error);
                        if runtime.state.state == "reopening VM" && !was_reopening {
                            let vm_label = if runtime.target.ldplayer_instance.is_some() {
                                "LDPlayer VM"
                            } else {
                                "MuMu VM"
                            };
                            let detail = format!(
                                "{} · {vm_label} closed/crashed — reopening VM in background...",
                                runtime.target.name
                            );
                            push_activity(
                                &mut activity,
                                started_at,
                                in_hud,
                                ui::Tone::Amber,
                                detail.clone(),
                            );
                            let _ = webhook.notify(
                                &format!("{vm_label} closed/crashed — reopening"),
                                &detail,
                                &format!("vm-reopen:{}", runtime.target.name),
                            );
                            let _ = append_event(paths, &detail);
                        }
                    } else {
                        let detail = record_device_error(runtime, &config.global, &error);
                        push_activity(
                            &mut activity,
                            started_at,
                            in_hud,
                            ui::Tone::Amber,
                            format!("{} · {detail}", runtime.target.name),
                        );
                        let _ = webhook.notify(
                            "Device temporarily unavailable",
                            &format!("{}\n{detail}", runtime.target.name),
                            &format!("device-unavailable:{}", runtime.target.name),
                        );
                        let _ = append_event(paths, &format!("{}: {detail}", runtime.target.name));
                    }
                    continue;
                }
            };
            if alive {
                let running_since = *runtime.running_since.get_or_insert(now);
                let active_session_reset = healthy_session_stable(running_since, now)
                    && runtime.backgrounded_checks == 0
                    && runtime.last_session_observation
                        != Some(crate::login_state::LoginState::Backgrounded)
                    && (!ocr_enabled
                        || healthy_session_can_reset_failures(runtime.last_session_observation));
                let sustained_no_error_reset = ocr_enabled
                    && runtime.session_disconnect_checks == 0
                    && runtime.home_screen_checks == 0
                    && runtime.backgrounded_checks == 0
                    && !runtime.loading_stall_detected
                    && runtime.loading_screen_since.is_none()
                    && healthy_session_can_reset_without_active_hud(
                        running_since,
                        now,
                        runtime.last_session_observation,
                    );
                if active_session_reset || sustained_no_error_reset {
                    runtime.state.consecutive_failures = 0;
                    runtime.consecutive_launch_failures = 0;
                    if !runtime.state.state.starts_with("paused (") {
                        runtime.state.last_error.clear();
                        if matches!(
                            runtime.state.state.as_str(),
                            "paused" | "recovery unconfirmed"
                        ) {
                            runtime.state.state = "running".into();
                        }
                    }
                }
                runtime.launch_on_start = false;
                if runtime.pending_launch_accepted {
                    runtime.consecutive_launch_failures = 0;
                    let previous_total = runtime.state.launches_started;
                    runtime.state.launches_started = counted_launch_total(
                        runtime.state.launches_started,
                        runtime.pending_launch_was_cold,
                        true,
                        true,
                    );
                    if runtime.state.launches_started > previous_total {
                        let detail = format!("{} ({}) was confirmed running after a cold launch request. Confirmed cold starts: {}.",
                            runtime.target.name, runtime.target.package, runtime.state.launches_started);
                        let _ = webhook.notify(
                            "Cold start confirmed",
                            &detail,
                            &format!("cold-start:{}", runtime.target.name),
                        );
                        let _ = append_event(
                            paths,
                            &format!(
                                "{}: confirmed cold start; counter {}",
                                runtime.target.name, runtime.state.launches_started
                            ),
                        );
                    }
                    runtime.pending_launch_accepted = false;
                    runtime.pending_launch_was_cold = false;
                }
                runtime.missed_checks = 0;
                runtime.loading_until = None;
                runtime.cooldown_until = None;
                if matches!(
                    runtime.state.experience.as_str(),
                    "" | "not checked"
                        | "Home"
                        | "Settings"
                        | "VM starting..."
                        | "Waiting for launch slot"
                        | "not available (Roblox process absent)"
                ) {
                    runtime.state.experience = "Roblox".into();
                }
                let session_recovery_paused = runtime.state.state.starts_with("paused");
                {
                    runtime.state.state = process_alive_state(&runtime.state.state).to_owned();
                    let trigger_disconnect = session_disconnect_confirmed(
                        runtime.session_disconnect_checks,
                        config.global.disconnect_confirmations,
                    );
                    let trigger_loading_stall = runtime.loading_stall_detected;
                    let trigger_home_screen = home_screen_confirmed(
                        runtime.home_screen_checks,
                        config.global.disconnect_confirmations,
                    );
                    let trigger_backgrounded = backgrounded_confirmed(
                        runtime.backgrounded_checks,
                        config.global.disconnect_confirmations,
                    );
                    if !session_recovery_paused
                        && (trigger_disconnect
                            || trigger_loading_stall
                            || trigger_home_screen
                            || trigger_backgrounded)
                        && runtime
                            .session_recovery_until
                            .is_none_or(|deadline| now >= deadline)
                    {
                        if runtime.state.consecutive_failures
                            >= config.global.max_consecutive_failures
                        {
                            let was_paused = runtime.state.state == "paused";
                            runtime.state.state = "paused".into();
                            runtime.state.last_error =
                                "Session recovery paused after reaching the consecutive failure limit".into();
                            runtime.session_recovery_until = Some(
                                now + retry_delay(
                                    &config.global,
                                    runtime.state.consecutive_failures,
                                ),
                            );
                            if !was_paused {
                                let detail = format!(
                                    "{} ({}) reached the configured consecutive failure limit during disconnect recovery and is paused.",
                                    runtime.target.name, runtime.target.package
                                );
                                let _ = webhook.notify(
                                    "Recovery paused",
                                    &detail,
                                    &format!("paused:{}", runtime.target.name),
                                );
                                let _ = append_event(
                                    paths,
                                    &format!(
                                        "{}: session recovery paused after consecutive failures",
                                        runtime.target.name
                                    ),
                                );
                            }
                        } else if !trigger_backgrounded && !net_cache.is_roblox_reachable(now) {
                            runtime.state.state = "waiting for network".into();
                            runtime.state.last_error =
                                "Internet / Roblox unreachable; waiting before rejoining...".into();
                        } else if !try_record_recovery(&mut runtime.recent_recovery_timestamps, now)
                        {
                            let cause = if trigger_disconnect {
                                "disconnect"
                            } else if trigger_loading_stall {
                                "loading stall"
                            } else if trigger_backgrounded {
                                "backgrounded/crashed to launcher"
                            } else {
                                "Home screen"
                            };
                            stop_target_on_recovery_limit(runtime, cause, &mut webhook, paths);
                        } else {
                            runtime.state.consecutive_failures =
                                runtime.state.consecutive_failures.saturating_add(1);
                            let recovery = match runtime.backend.force_stop(&runtime.target.package)
                            {
                                Ok(true) => runtime.backend.launch(&runtime.target),
                                Ok(false) => Err(anyhow::anyhow!(
                                    "Device backend did not confirm Roblox force-stop; skipping blind relaunch."
                                )),
                                Err(error) => Err(error),
                            };
                            match recovery {
                                Ok(()) => {
                                    runtime.session_verified_active = false;
                                    runtime.session_probe_invalidated |=
                                        runtime.session_probe.is_some();
                                    runtime.last_session_observation = None;
                                    runtime.last_session_observation_at = None;
                                    runtime.session_disconnect_checks = 0;
                                    runtime.home_screen_checks = 0;
                                    runtime.backgrounded_checks = 0;
                                    runtime.loading_screen_since = None;
                                    runtime.loading_stall_detected = false;
                                    runtime.session_recovery_until =
                                        Some(session_recovery_deadline(
                                            now,
                                            &config.global,
                                            runtime.state.consecutive_failures,
                                        ));
                                    runtime.loading_until = Some(
                                        now + Duration::from_secs(
                                            config.global.loading_timeout_seconds,
                                        ),
                                    );
                                    runtime.last_session_probe = Some(now);
                                    runtime.state.state = "rejoining".into();
                                    if trigger_backgrounded
                                        && !trigger_disconnect
                                        && !trigger_loading_stall
                                        && !trigger_home_screen
                                    {
                                        runtime.state.last_error = "Roblox not in foreground (likely crashed to launcher). Force-stopped and relaunched; verifying...".into();
                                        push_activity(
                                            &mut activity,
                                            started_at,
                                            in_hud,
                                            ui::Tone::Amber,
                                            format!(
                                                "{} · Roblox crashed/backgrounded (no active window) — force-stopping & relaunching",
                                                runtime.target.name
                                            ),
                                        );
                                        let detail = format!(
                                            "{} ({}) had a background process with no active Roblox window (likely crashed to launcher) and was force-stopped and relaunched.",
                                            runtime.target.name, runtime.target.package
                                        );
                                        let _ = webhook.notify(
                                            "Roblox background crash — restarted",
                                            &detail,
                                            &format!("background-crash:{}", runtime.target.name),
                                        );
                                        let _ = append_event(
                                            paths,
                                            &format!(
                                                "{}: Roblox force-stopped and relaunched after background crash (no active window)",
                                                runtime.target.name
                                            ),
                                        );
                                    } else if trigger_home_screen
                                        && !trigger_disconnect
                                        && !trigger_loading_stall
                                    {
                                        runtime.state.last_error = "Roblox stayed on the Home screen. Restarted; verifying experience reconnect...".into();
                                        push_activity(
                                            &mut activity,
                                            started_at,
                                            in_hud,
                                            ui::Tone::Amber,
                                            format!(
                                                "{} · Roblox on Home screen — relaunching experience",
                                                runtime.target.name
                                            ),
                                        );
                                        let detail = format!(
                                            "{} ({}) stayed on the Roblox Home screen across consecutive scans and was restarted to rejoin the experience.",
                                            runtime.target.name, runtime.target.package
                                        );
                                        let _ = webhook.notify(
                                            "Roblox Home screen — restarted",
                                            &detail,
                                            &format!("home-rejoin:{}", runtime.target.name),
                                        );
                                        let _ = append_event(
                                            paths,
                                            &format!(
                                                "{}: Roblox restarted after sitting on Home screen; awaiting verification",
                                                runtime.target.name
                                            ),
                                        );
                                    } else if trigger_loading_stall && !trigger_disconnect {
                                        runtime.state.last_error = "Loading screen stalled. Roblox restarted; verifying experience reconnect...".into();
                                        let detail = format!("{} ({}) stayed stuck on a Roblox loading screen and was restarted.", runtime.target.name, runtime.target.package);
                                        let _ = webhook.notify(
                                            "Roblox loading stall — restarted",
                                            &detail,
                                            &format!("loading-stall:{}", runtime.target.name),
                                        );
                                        let _ = append_event(paths, &format!("{}: Roblox restarted after loading-screen stall; awaiting verification", runtime.target.name));
                                    } else {
                                        runtime.state.last_error = "Disconnect detected. Roblox restarted; verifying experience reconnect...".into();
                                        let detail = format!("{} ({}) was restarted after a confirmed disconnect. Waiting for visual confirmation that the experience is active.", runtime.target.name, runtime.target.package);
                                        let _ = webhook.notify(
                                            "Roblox recovery started",
                                            &detail,
                                            &format!("session-rejoin:{}", runtime.target.name),
                                        );
                                        let _ = append_event(paths, &format!("{}: Roblox restarted after disconnect; awaiting experience verification", runtime.target.name));
                                    }
                                }
                                Err(error) => {
                                    runtime.consecutive_launch_failures =
                                        runtime.consecutive_launch_failures.saturating_add(1);
                                    runtime.session_recovery_until = Some(
                                        now + retry_delay(
                                            &config.global,
                                            runtime.state.consecutive_failures,
                                        ),
                                    );
                                    runtime.state.state = "cooldown".into();
                                    runtime.state.last_error =
                                        format!("Session rejoin request failed: {error:#}");
                                    let _ = append_event(
                                        paths,
                                        &format!(
                                            "{}: session rejoin request failed: {}",
                                            runtime.target.name, runtime.state.last_error
                                        ),
                                    );
                                    let _ = maybe_trigger_vm_auto_restart(
                                        runtime,
                                        now,
                                        started_at,
                                        in_hud,
                                        &mut activity,
                                        &mut webhook,
                                        paths,
                                    );
                                }
                            }
                        }
                    }
                    if !session_recovery_paused && runtime.state.state != "stopped (recovery limit)"
                    {
                        if runtime.state.state == "cooldown" {
                            if runtime
                                .session_recovery_until
                                .is_some_and(|deadline| now >= deadline)
                            {
                                runtime.session_recovery_until = None;
                                runtime.state.state = "running".into();
                            }
                        } else if runtime
                            .session_recovery_until
                            .is_some_and(|deadline| now < deadline)
                        {
                            runtime.state.state = "rejoining".into();
                        } else if runtime.session_recovery_until.is_some() {
                            runtime.session_recovery_until = None;
                            if runtime.last_session_observation
                                != Some(crate::login_state::LoginState::ExperienceActive)
                            {
                                runtime.state.state = "recovery unconfirmed".into();
                                runtime.state.last_error = "Roblox restarted, but an active experience was not visually confirmed before the recovery timeout.".into();
                            }
                        }
                    }
                    if runtime
                        .last_session_observation_at
                        .is_some_and(|observed| session_observation_stale(Some(observed), now))
                    {
                        if runtime.state.state == "fixed" {
                            runtime.state.state = "running".into();
                        }
                        runtime.state.experience = "unknown (visual observation stale)".into();
                        runtime.last_session_observation = None;
                        runtime.last_session_observation_at = None;
                        runtime.session_disconnect_checks = 0;
                        runtime.home_screen_checks = 0;
                        runtime.backgrounded_checks = 0;
                    }
                    // Run periodic display/session probes even when OCR is disabled:
                    // `login_state()` checks Android ActivityManager foreground presence
                    // first (catching zombie/backgrounded crashes) and skips OCR when off.
                    if session_probe_can_start(
                        runtime.session_probe.is_some(),
                        runtime.last_session_probe,
                        now,
                        Duration::from_secs(config.global.ocr_probe_interval_seconds.clamp(3, 300)),
                    ) {
                        let (sender, receiver) = mpsc::channel();
                        let backend = Arc::clone(&runtime.backend);
                        let package = runtime.target.package.clone();
                        match thread::Builder::new()
                            .name(format!("session-probe-{}", runtime.target.name))
                            .spawn(move || {
                                let result = backend
                                    .session_probe(&package)
                                    .map_err(|error| format!("{error:#}"));
                                let _ = sender.send(result);
                            }) {
                            Ok(_) => {
                                runtime.session_probe = Some(receiver);
                                runtime.last_session_probe = Some(now);
                                runtime.session_probe_started_at = Some(now);
                            }
                            Err(error) => {
                                runtime.state.experience =
                                    "unknown (could not start visual probe)".into();
                                runtime.state.last_error =
                                    format!("Could not start session inspection: {error}");
                            }
                        }
                    }
                }
                continue;
            }
            runtime.running_since = None;
            runtime.loading_screen_since = None;
            runtime.loading_stall_detected = false;
            runtime.session_verified_active = false;
            runtime.detected_place_id = None;
            runtime.detected_game_name = None;
            let fg_pkg = runtime.backend.foreground_package().ok().flatten();
            runtime.state.experience = crate::roblox_logcat::classify_foreground_label(
                fg_pkg.as_deref(),
                &runtime.target.package,
            )
            .unwrap_or_else(|| "Home".to_owned());
            {
                runtime.last_session_observation = None;
                runtime.last_session_observation_at = None;
                runtime.session_disconnect_checks = 0;
                runtime.home_screen_checks = 0;
                runtime.backgrounded_checks = 0;
                if !should_preserve_session_recovery_while_absent(runtime.loading_until, now) {
                    runtime.session_recovery_until = None;
                }
                runtime.session_kick_latched = false;
            }
            if let Some(deadline) = runtime.loading_until {
                if now < deadline {
                    runtime.state.state =
                        absent_loading_state(runtime.session_recovery_until.is_some()).to_owned();
                    continue;
                }
                runtime.loading_until = None;
                runtime.pending_launch_accepted = false;
                runtime.pending_launch_was_cold = false;
                runtime.state.consecutive_failures =
                    runtime.state.consecutive_failures.saturating_add(1);
                runtime.consecutive_launch_failures =
                    runtime.consecutive_launch_failures.saturating_add(1);
                runtime.state.last_error =
                    "Roblox process was not detected before the launch timeout".into();
                runtime.state.state = "cooldown".into();
                runtime.cooldown_until =
                    Some(now + retry_delay(&config.global, runtime.state.consecutive_failures));
                let detail = format!(
                    "{} ({}) did not start before the verification timeout.",
                    runtime.target.name, runtime.target.package
                );
                let _ = webhook.notify(
                    "Launch verification timed out",
                    &detail,
                    &format!("stuck:{}", runtime.target.name),
                );
                let _ = append_event(
                    paths,
                    &format!("{}: launch verification timed out", runtime.target.name),
                );
                let _ = maybe_trigger_vm_auto_restart(
                    runtime,
                    now,
                    started_at,
                    in_hud,
                    &mut activity,
                    &mut webhook,
                    paths,
                );
                continue;
            }
            if let Some(deadline) = runtime.cooldown_until {
                if now < deadline {
                    runtime.state.state = "cooldown".into();
                    continue;
                }
                runtime.cooldown_until = None;
            }
            let previous_state = runtime.state.state.clone();
            runtime.missed_checks = runtime.missed_checks.saturating_add(1);
            runtime.state.state = "suspect".into();
            if !absence_threshold_reached(
                runtime.missed_checks,
                &config.global.strictness,
                runtime.launch_on_start,
            ) {
                continue;
            }
            if runtime.state.consecutive_failures >= config.global.max_consecutive_failures {
                runtime.state.state = "paused".into();
                runtime.state.last_error =
                    "Recovery paused after reaching the consecutive failure limit".into();
                if previous_state != "paused" {
                    let detail = format!(
                        "{} ({}) reached the configured consecutive failure limit and is paused.",
                        runtime.target.name, runtime.target.package
                    );
                    let _ = webhook.notify(
                        "Recovery paused",
                        &detail,
                        &format!("paused:{}", runtime.target.name),
                    );
                    let _ = append_event(
                        paths,
                        &format!(
                            "{}: recovery paused after consecutive failures",
                            runtime.target.name
                        ),
                    );
                }
                continue;
            }

            // Re-check immediately before launch. Only a confirmed absent process
            // can produce a counted cold-start request.
            let was_running = match runtime.backend.is_process_running(&runtime.target.package) {
                Ok(was_running) => was_running,
                Err(error) => {
                    if is_background_vm_transition(&error) {
                        record_background_vm_transition(runtime, now, &error);
                    } else {
                        let detail = record_device_error(runtime, &config.global, &error);
                        push_activity(
                            &mut activity,
                            started_at,
                            in_hud,
                            ui::Tone::Amber,
                            format!("{} · {detail}", runtime.target.name),
                        );
                        let _ = webhook.notify(
                            "Device temporarily unavailable",
                            &format!("{}\n{detail}", runtime.target.name),
                            &format!("device-unavailable:{}", runtime.target.name),
                        );
                        let _ = append_event(paths, &format!("{}: {detail}", runtime.target.name));
                    }
                    continue;
                }
            };
            if was_running {
                runtime.state.state = "running".into();
                runtime.missed_checks = 0;
                continue;
            }
            if enabled_count > 1
                && !launch_queue.try_acquire(&runtime.target.name, now, launch_stagger)
            {
                runtime.state.state = "queued".into();
                runtime.state.experience = "Waiting for launch slot".into();
                continue;
            }
            let is_initial_launch = runtime.launch_on_start;
            if !is_initial_launch
                && !try_record_recovery(&mut runtime.recent_recovery_timestamps, now)
            {
                stop_target_on_recovery_limit(runtime, "process absence", &mut webhook, paths);
                push_activity(
                    &mut activity,
                    started_at,
                    in_hud,
                    ui::Tone::Red,
                    format!(
                        "{} · Recovery limit reached (>5 relaunches in 15m)",
                        runtime.target.name
                    ),
                );
                continue;
            }
            runtime.launch_on_start = false;
            if is_initial_launch {
                push_activity(
                    &mut activity,
                    started_at,
                    in_hud,
                    ui::Tone::Cyan,
                    format!("Opening saved experience '{}'...", runtime.target.name),
                );
            }
            runtime.state.state = "launching".into();
            match runtime.backend.launch(&runtime.target) {
                Ok(()) => {
                    runtime.pending_launch_accepted = true;
                    runtime.pending_launch_was_cold = !was_running;
                    runtime.missed_checks = 0;
                    runtime.loading_until = Some(
                        Instant::now() + Duration::from_secs(config.global.loading_timeout_seconds),
                    );
                    runtime.state.last_error.clear();
                    push_activity(
                        &mut activity,
                        started_at,
                        in_hud,
                        ui::Tone::Green,
                        format!(
                            "{} · Android accepted cold-launch request",
                            runtime.target.name
                        ),
                    );
                    let detail = format!("{} ({})\nAndroid accepted the launch request. A process observation is still required; this does not confirm a server join.", runtime.target.name, runtime.target.package);
                    let _ = webhook.notify(
                        "Launch request accepted",
                        &detail,
                        &format!("launch:{}", runtime.target.name),
                    );
                    let _ = append_event(
                        paths,
                        &format!(
                            "{}: Android accepted a cold-launch request",
                            runtime.target.name
                        ),
                    );
                }
                Err(error) => {
                    if is_background_vm_transition(&error) {
                        record_background_vm_transition(runtime, now, &error);
                    } else {
                        runtime.state.consecutive_failures =
                            runtime.state.consecutive_failures.saturating_add(1);
                        runtime.consecutive_launch_failures =
                            runtime.consecutive_launch_failures.saturating_add(1);
                        runtime.missed_checks = 0;
                        runtime.state.last_error = format!("{error:#}");
                        runtime.state.state = "cooldown".into();
                        runtime.cooldown_until = Some(
                            Instant::now()
                                + retry_delay(&config.global, runtime.state.consecutive_failures),
                        );
                        push_activity(
                            &mut activity,
                            started_at,
                            in_hud,
                            ui::Tone::Amber,
                            format!("{} · {}", runtime.target.name, runtime.state.last_error),
                        );
                        let detail = format!(
                            "{} ({})\n{}",
                            runtime.target.name, runtime.target.package, runtime.state.last_error
                        );
                        let _ = webhook.notify(
                            "Launch request failed",
                            &detail,
                            &format!("launch-failed:{}", runtime.target.name),
                        );
                        let _ = append_event(
                            paths,
                            &format!(
                                "{}: launch request failed: {}",
                                runtime.target.name, runtime.state.last_error
                            ),
                        );
                        let _ = maybe_trigger_vm_auto_restart(
                            runtime,
                            now,
                            started_at,
                            in_hud,
                            &mut activity,
                            &mut webhook,
                            paths,
                        );
                    }
                }
            }
        }

        let is_tty = in_hud || io::stdout().is_terminal();
        let current_size = if is_tty {
            crossterm::terminal::size().ok()
        } else {
            None
        };
        let resized = is_tty && current_size != last_terminal_size;
        if resized {
            last_terminal_size = current_size;
        }
        if resized || last_status.elapsed() >= Duration::from_secs(1) {
            let dashboard = status_text(&targets);
            let status_changed = dashboard != last_dashboard;
            let uptime_secs = started_at.elapsed().as_secs();
            if status_changed || is_tty {
                render_status(
                    hud_guard.as_mut(),
                    &targets,
                    &dashboard,
                    &last_dashboard,
                    uptime_secs,
                    &activity,
                    ocr_enabled,
                    in_hud.then_some(selected_enabled_idx),
                );
            }
            if status_changed {
                last_dashboard = dashboard;
            }
            if should_write_snapshot(last_snapshot, Instant::now(), status_changed) {
                write_snapshot(
                    &paths.data_dir.join("status.json"),
                    &targets,
                    true,
                    started_unix,
                    uptime_secs,
                )?;
                last_snapshot = Instant::now();
            }
            last_status = Instant::now();
        }
        let interval = if targets.iter().any(|item| item.state.state == "suspect") {
            config.global.suspect_poll_seconds
        } else {
            config.global.healthy_poll_seconds
        };
        let wait = Duration::from_secs_f64(interval.clamp(0.2, 3600.0));
        if is_tty {
            let deadline = Instant::now() + wait;
            while running.load(Ordering::SeqCst) {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let step = remaining.min(Duration::from_millis(80));
                if in_hud {
                    match poll_monitor_input(step, &running) {
                        MonitorInput::Stop => break,
                        MonitorInput::Resize => {
                            last_terminal_size = crossterm::terminal::size().ok();
                            let dashboard = status_text(&targets);
                            render_status(
                                hud_guard.as_mut(),
                                &targets,
                                &dashboard,
                                &last_dashboard,
                                started_at.elapsed().as_secs(),
                                &activity,
                                ocr_enabled,
                                Some(selected_enabled_idx),
                            );
                            last_dashboard = dashboard;
                            last_status = Instant::now();
                            continue;
                        }
                        MonitorInput::None => {}
                        other => {
                            handle_monitor_input(
                                other,
                                &mut targets,
                                &mut selected_enabled_idx,
                                &mut config_games,
                                &config.global,
                                paths,
                                &mut launch_queue,
                                &mut webhook,
                                started_at,
                                in_hud,
                                &mut activity,
                            );
                            let dashboard = status_text(&targets);
                            render_status(
                                hud_guard.as_mut(),
                                &targets,
                                &dashboard,
                                &last_dashboard,
                                started_at.elapsed().as_secs(),
                                &activity,
                                ocr_enabled,
                                Some(selected_enabled_idx),
                            );
                            last_dashboard = dashboard;
                            last_status = Instant::now();
                            continue;
                        }
                    }
                } else {
                    thread::park_timeout(step);
                }
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                let live_size = crossterm::terminal::size().ok();
                let size_changed = live_size != last_terminal_size;
                if size_changed || last_status.elapsed() >= Duration::from_secs(1) {
                    if size_changed {
                        last_terminal_size = live_size;
                    }
                    let dashboard = status_text(&targets);
                    render_status(
                        hud_guard.as_mut(),
                        &targets,
                        &dashboard,
                        &last_dashboard,
                        started_at.elapsed().as_secs(),
                        &activity,
                        ocr_enabled,
                        in_hud.then_some(selected_enabled_idx),
                    );
                    last_dashboard = dashboard;
                    last_status = Instant::now();
                }
            }
        } else {
            thread::park_timeout(wait);
        }
    }
    let uptime_secs = started_at.elapsed().as_secs();
    write_snapshot(
        &paths.data_dir.join("status.json"),
        &targets,
        false,
        started_unix,
        uptime_secs,
    )?;
    cleanup_owned_temp_screenshots();
    let total_launches: u64 = targets.iter().map(|item| item.state.launches_started).sum();
    let _ = webhook.notify(
        "Monitor stopped",
        &format!("Session ended. Confirmed cold starts: {total_launches}."),
        "monitor-stopped",
    );
    let _ = append_event(
        paths,
        &format!("Monitor stopped; confirmed cold starts: {total_launches}"),
    );
    drop(hud_guard);
    if !in_hud {
        println!();
        ui::success("Monitoring stopped. Thank you for using Hoho Rejoiner!");
    }
    Ok(MonitorOutcome {
        uptime_secs,
        total_launches,
        all_targets_stopped,
    })
}

fn cleanup_owned_temp_screenshots() {
    let prefix = format!("hoho-rejoiner-screen-{}-", std::process::id());
    if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn stop_target_on_recovery_limit(
    runtime: &mut Runtime,
    cause: &str,
    webhook: &mut WebhookClient,
    paths: &AppPaths,
) {
    runtime.terminal_stopped = true;
    runtime.state.state = "stopped (recovery limit)".into();
    runtime.state.last_error = format!(
        "Automatic recovery limit exceeded (>{MAX_RECOVERIES_IN_WINDOW} relaunches in 15 minutes)"
    );
    // Stop the stuck Roblox app / emulator VM consistently (best-effort) so it does not linger in an error state.
    #[cfg(windows)]
    let _ = if let Some(vm_index) = runtime.target.mumu_vm_index {
        crate::mumu::stop_quiet(vm_index)
    } else if let Some(vm_index) = runtime.target.ldplayer_instance {
        crate::ldplayer::stop_quiet(vm_index)
    } else {
        runtime
            .backend
            .force_stop(&runtime.target.package)
            .map(|_| ())
    };
    #[cfg(not(windows))]
    let _ = runtime.backend.force_stop(&runtime.target.package);

    let detail = format!(
        "{} ({}): relaunched more than {} times within 15 minutes ({cause}). Monitoring stopped for this target.",
        runtime.target.name, runtime.target.package, MAX_RECOVERIES_IN_WINDOW
    );
    let _ = webhook.notify(
        "Recovery limit exceeded — monitoring stopped",
        &detail,
        &format!("recovery-limit:{}", runtime.target.name),
    );
    let _ = append_event(paths, &detail);
}

fn format_utc_timestamp(unix_secs: u64) -> String {
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    // Howard Hinnant's civil-from-days algorithm (UTC, valid for all Unix timestamps).
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn append_event(paths: &AppPaths, message: &str) -> Result<()> {
    let path = paths.log_dir.join("rejoiner.log");
    if fs::metadata(&path)
        .map(|metadata| metadata.len() > 1_048_576)
        .unwrap_or(false)
    {
        let backup = paths.log_dir.join("rejoiner.log.1");
        if backup.exists() {
            fs::remove_file(&backup)?;
        }
        fs::rename(&path, &backup)?;
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let formatted_time = format_utc_timestamp(timestamp);
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    writeln!(file, "[{formatted_time}] {message}")?;
    file.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn required_absence_checks(strictness: &str) -> u32 {
    match strictness {
        "fast" => 1,
        "aggressive" => 2,
        "conservative" => 4,
        _ => 3,
    }
}

fn absence_threshold_reached(missed_checks: u32, strictness: &str, launch_on_start: bool) -> bool {
    launch_on_start || missed_checks >= required_absence_checks(strictness)
}
fn retry_delay(config: &GlobalConfig, failures: u32) -> Duration {
    let exponent = failures.saturating_sub(1).min(12) as i32;
    let scaled = config.recovery_cooldown_seconds as f64 * config.backoff_multiplier.powi(exponent);
    Duration::from_secs(
        scaled
            .min(config.max_backoff_seconds as f64)
            .max(1.0)
            .round() as u64,
    )
}

fn session_recovery_deadline(now: Instant, config: &GlobalConfig, failures: u32) -> Instant {
    let loading_grace = Duration::from_secs(config.loading_timeout_seconds);
    now + loading_grace.saturating_add(retry_delay(config, failures))
}

const MIN_HEALTHY_SESSION: Duration = Duration::from_secs(25);
const MIN_HEALTHY_SESSION_UNKNOWN_OCR: Duration = Duration::from_secs(120);

fn healthy_session_stable(running_since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(running_since) >= MIN_HEALTHY_SESSION
}

/// Allows a sustained running session (120s+) with no error/disconnect/kick/ban/loading
/// observation to reset consecutive failures even in experiences whose minimalist or
/// non-English HUD returns `LoginState::Unknown`.
fn healthy_session_can_reset_without_active_hud(
    running_since: Instant,
    now: Instant,
    observation: Option<crate::login_state::LoginState>,
) -> bool {
    if now.saturating_duration_since(running_since) < MIN_HEALTHY_SESSION_UNKNOWN_OCR {
        return false;
    }
    matches!(
        observation,
        None | Some(crate::login_state::LoginState::Unknown)
            | Some(crate::login_state::LoginState::LikelyLoggedIn)
    )
}

const STATUS_SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);

#[cfg(test)]
const SESSION_PROBE_INTERVAL: Duration = Duration::from_secs(12);
const SESSION_PROBE_TIMEOUT: Duration = Duration::from_secs(45);
const SESSION_OBSERVATION_MAX_AGE: Duration = Duration::from_secs(45);
const SESSION_KICK_LIMIT: u32 = 3;
const SESSION_KICK_RESET_WINDOW: Duration = Duration::from_secs(600);
/// Match Android APK: stop after more than 5 automatic recoveries in 15 minutes.
const MAX_RECOVERIES_IN_WINDOW: usize = 5;
const RECOVERY_WINDOW: Duration = Duration::from_secs(15 * 60);
const HOME_SCREEN_CONFIRMATIONS: u32 = 2;
const HOME_SCREEN_STARTUP_GRACE: Duration = Duration::from_secs(20);
const BACKGROUNDED_CONFIRMATIONS: u32 = 2;
const BACKGROUNDED_STARTUP_GRACE: Duration = Duration::from_secs(20);
const VM_AUTO_RESTART_FAILURE_THRESHOLD: u32 = 3;
const VM_AUTO_RESTART_COOLDOWN: Duration = Duration::from_secs(30 * 60);

fn session_probe_timed_out(started: Option<Instant>, now: Instant) -> bool {
    started.is_some_and(|started| now.saturating_duration_since(started) >= SESSION_PROBE_TIMEOUT)
}

fn session_probe_result_is_usable(
    invalidated: bool,
    started: Option<Instant>,
    now: Instant,
) -> bool {
    !invalidated && !session_probe_timed_out(started, now)
}

fn session_observation_stale(observed: Option<Instant>, now: Instant) -> bool {
    observed.is_some_and(|observed| {
        now.saturating_duration_since(observed) >= SESSION_OBSERVATION_MAX_AGE
    })
}

fn loading_stall_timeout(config: &GlobalConfig) -> Duration {
    Duration::from_secs(config.loading_timeout_seconds.max(90))
}

fn session_disconnect_confirmed(checks: u32, required: u32) -> bool {
    checks >= required.max(1)
}

fn home_screen_confirmed(checks: u32, required: u32) -> bool {
    checks >= required.max(HOME_SCREEN_CONFIRMATIONS)
}

fn home_screen_past_startup_grace(
    running_since: Option<Instant>,
    session_recovery_until: Option<Instant>,
    now: Instant,
) -> bool {
    running_since
        .is_some_and(|since| now.saturating_duration_since(since) >= HOME_SCREEN_STARTUP_GRACE)
        && session_recovery_until.is_none_or(|deadline| now >= deadline)
}

fn backgrounded_confirmed(checks: u32, required: u32) -> bool {
    checks >= required.max(BACKGROUNDED_CONFIRMATIONS)
}

fn backgrounded_past_startup_grace(
    running_since: Option<Instant>,
    session_recovery_until: Option<Instant>,
    now: Instant,
) -> bool {
    running_since
        .is_some_and(|since| now.saturating_duration_since(since) >= BACKGROUNDED_STARTUP_GRACE)
        && session_recovery_until.is_none_or(|deadline| now >= deadline)
}

fn should_trigger_vm_auto_restart(
    consecutive_launch_failures: u32,
    last_vm_restart_at: Option<Instant>,
    now: Instant,
) -> bool {
    consecutive_launch_failures >= VM_AUTO_RESTART_FAILURE_THRESHOLD
        && last_vm_restart_at
            .is_none_or(|last| now.saturating_duration_since(last) >= VM_AUTO_RESTART_COOLDOWN)
}

fn is_background_vm_transition(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}").to_ascii_lowercase();
    text.contains("is restarting in the background")
        || text.contains("reopening/reconnecting in the background")
        || text.contains("is starting/connecting in the background")
}

fn record_background_vm_transition(runtime: &mut Runtime, now: Instant, error: &anyhow::Error) {
    let detail = format!("{error:#}");
    let lower = detail.to_ascii_lowercase();
    let restarting = lower.contains("is restarting in the background");
    let reopening = lower.contains("reopening/reconnecting in the background");
    runtime.missed_checks = 0;
    runtime.state.state = if restarting {
        "restarting VM"
    } else if reopening {
        "reopening VM"
    } else {
        "starting"
    }
    .into();
    runtime.state.experience = "VM starting...".into();
    runtime.detected_place_id = None;
    runtime.detected_game_name = None;
    runtime.state.last_error = detail;
    runtime.session_probe_invalidated |= runtime.session_probe.is_some();
    runtime.last_session_observation = None;
    runtime.last_session_observation_at = None;
    runtime.session_disconnect_checks = 0;
    runtime.home_screen_checks = 0;
    runtime.backgrounded_checks = 0;
    runtime.cooldown_until = Some(now + Duration::from_secs(3));
}

fn maybe_trigger_vm_auto_restart(
    runtime: &mut Runtime,
    now: Instant,
    started_at: Instant,
    in_hud: bool,
    activity: &mut VecDeque<(ui::Tone, String)>,
    webhook: &mut WebhookClient,
    paths: &AppPaths,
) -> bool {
    if !should_trigger_vm_auto_restart(
        runtime.consecutive_launch_failures,
        runtime.last_vm_restart_at,
        now,
    ) {
        return false;
    }
    match runtime.backend.request_vm_restart() {
        Ok(true) => {
            runtime.last_vm_restart_at = Some(now);
            runtime.consecutive_launch_failures = 0;
            runtime.missed_checks = 0;
            runtime.loading_until = None;
            runtime.session_recovery_until = None;
            runtime.session_probe_invalidated |= runtime.session_probe.is_some();
            runtime.last_session_observation = None;
            runtime.last_session_observation_at = None;
            runtime.session_disconnect_checks = 0;
            runtime.home_screen_checks = 0;
            runtime.backgrounded_checks = 0;
            let vm_label = if runtime.target.ldplayer_instance.is_some() {
                "LDPlayer VM"
            } else {
                "MuMu VM"
            };
            runtime.state.state = "restarting VM".into();
            runtime.state.last_error = format!(
                "Restarting {vm_label} in background after {VM_AUTO_RESTART_FAILURE_THRESHOLD} failed launches..."
            );
            runtime.cooldown_until = Some(now + Duration::from_secs(5));
            push_activity(
                activity,
                started_at,
                in_hud,
                ui::Tone::Amber,
                format!("{} · {}", runtime.target.name, runtime.state.last_error),
            );
            let detail = format!(
                "{} ({}) failed to launch {} times in a row. Initiated a non-blocking {vm_label} restart (max 1 per 30m).",
                runtime.target.name, runtime.target.package, VM_AUTO_RESTART_FAILURE_THRESHOLD
            );
            let _ = webhook.notify(
                &format!("{vm_label} auto-restart started"),
                &detail,
                &format!("vm-restart:{}", runtime.target.name),
            );
            let _ = append_event(paths, &detail);
            true
        }
        Ok(false) => false,
        Err(error) => {
            let vm_label = if runtime.target.ldplayer_instance.is_some() {
                "LDPlayer VM"
            } else {
                "MuMu VM"
            };
            let detail = format!(
                "{}: automatic {vm_label} restart could not be started: {error:#}",
                runtime.target.name
            );
            let _ = append_event(paths, &detail);
            false
        }
    }
}

fn kick_screen_transition(
    was_latched: bool,
    observation: crate::login_state::LoginState,
) -> (bool, bool) {
    match observation {
        crate::login_state::LoginState::ExperienceKicked => (!was_latched, true),
        crate::login_state::LoginState::Unknown => (false, was_latched),
        _ => (false, false),
    }
}

fn kick_limit_reached(count: u32) -> bool {
    count >= SESSION_KICK_LIMIT
}

fn kick_window_expired(last: Option<Instant>, now: Instant) -> bool {
    last.is_some_and(|last| now.saturating_duration_since(last) >= SESSION_KICK_RESET_WINDOW)
}

fn prune_recovery_window(timestamps: &mut Vec<Instant>, now: Instant) {
    timestamps.retain(|ts| now.saturating_duration_since(*ts) < RECOVERY_WINDOW);
}

/// Returns `true` when this recovery is allowed and records it. Returns `false` when the
/// rolling 15-minute recovery cap has already been reached (caller should stop the target).
fn try_record_recovery(timestamps: &mut Vec<Instant>, now: Instant) -> bool {
    prune_recovery_window(timestamps, now);
    if timestamps.len() >= MAX_RECOVERIES_IN_WINDOW {
        return false;
    }
    timestamps.push(now);
    true
}

fn session_probe_due(last_probe: Option<Instant>, now: Instant, interval: Duration) -> bool {
    last_probe.is_none_or(|last| now.saturating_duration_since(last) >= interval)
}

fn session_probe_can_start(
    in_flight: bool,
    last_probe: Option<Instant>,
    now: Instant,
    interval: Duration,
) -> bool {
    !in_flight && session_probe_due(last_probe, now, interval)
}

fn should_write_snapshot(last_written: Instant, now: Instant, status_changed: bool) -> bool {
    status_changed || now.saturating_duration_since(last_written) >= STATUS_SNAPSHOT_INTERVAL
}

fn record_device_error(
    runtime: &mut Runtime,
    config: &GlobalConfig,
    error: &anyhow::Error,
) -> String {
    runtime.state.consecutive_failures = runtime.state.consecutive_failures.saturating_add(1);
    runtime.missed_checks = 0;
    let detail = format!("Device connection unavailable: {error:#}");
    runtime.state.last_error = detail.clone();
    runtime.state.state = "device unavailable".into();
    {
        runtime.session_probe_invalidated |= runtime.session_probe.is_some();
        runtime.state.experience = "unknown (device unavailable)".into();
        runtime.last_session_observation = None;
        runtime.last_session_observation_at = None;
        runtime.session_disconnect_checks = 0;
        runtime.home_screen_checks = 0;
        runtime.backgrounded_checks = 0;
    }
    runtime.cooldown_until =
        Some(Instant::now() + retry_delay(config, runtime.state.consecutive_failures));
    detail
}

fn counted_launch_total(
    current: u64,
    was_closed_before_request: bool,
    request_accepted: bool,
    process_confirmed: bool,
) -> u64 {
    if was_closed_before_request && request_accepted && process_confirmed {
        current.saturating_add(1)
    } else {
        current
    }
}

fn stop_hint() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "Ctrl+C to stop · or run rejoiner stop from another Termux session"
    }
    #[cfg(windows)]
    {
        "Ctrl+C to stop · or run rejoiner stop from another terminal"
    }
    #[cfg(all(unix, not(target_os = "android")))]
    {
        "Ctrl+C to stop · or run rejoiner stop from another terminal"
    }
    #[cfg(not(any(unix, windows)))]
    {
        "Ctrl+C to stop"
    }
}

fn healthy_session_can_reset_failures(observation: Option<crate::login_state::LoginState>) -> bool {
    observation == Some(crate::login_state::LoginState::ExperienceActive)
}

fn recovery_can_be_confirmed(state: &str, has_recovery_deadline: bool) -> bool {
    has_recovery_deadline || matches!(state, "rejoining" | "recovery unconfirmed")
}

fn should_preserve_session_recovery_while_absent(
    loading_until: Option<Instant>,
    now: Instant,
) -> bool {
    loading_until.is_some_and(|deadline| now < deadline)
}

fn absent_loading_state(has_session_recovery: bool) -> &'static str {
    if has_session_recovery {
        "rejoining"
    } else {
        "launching"
    }
}

fn process_alive_state(current: &str) -> &'static str {
    if current.starts_with("paused") {
        if current == "paused (VM stop failed)" {
            "paused (VM stop failed)"
        } else if current == "paused (force-stop failed)" {
            "paused (force-stop failed)"
        } else {
            "paused"
        }
    } else if current == "stopped (recovery limit)" {
        "stopped (recovery limit)"
    } else if current == "cooldown" {
        "cooldown"
    } else if current == "fixed" {
        "fixed"
    } else if current == "recovery unconfirmed" {
        "recovery unconfirmed"
    } else {
        "running"
    }
}

fn needs_attention(state: &str) -> bool {
    matches!(
        state,
        "recovery unconfirmed"
            | "cooldown"
            | "unavailable"
            | "device unavailable"
            | "paused"
            | "paused (VM stop failed)"
            | "paused (force-stop failed)"
            | "stopped (experience restriction)"
            | "stopped (recovery limit)"
    )
}

fn status_text(targets: &[Runtime]) -> String {
    let total = targets
        .iter()
        .filter(|runtime| runtime.target.enabled)
        .count();
    let fixed = targets
        .iter()
        .filter(|runtime| runtime.state.state == "fixed")
        .count();
    let recovering = targets
        .iter()
        .filter(|runtime| runtime.state.state == "rejoining")
        .count();
    let failed = targets
        .iter()
        .filter(|runtime| needs_attention(&runtime.state.state))
        .count();
    let mut lines = vec![format!(
        "HOHO REJOINER v{}  |  BULK MONITOR",
        env!("CARGO_PKG_VERSION")
    )];
    lines.push(format!(
        "Accounts: {total}   Fixed: {fixed}   Recovering: {recovering}   Needs attention: {failed}"
    ));
    lines.push(String::new());
    lines.push(format!(
        "{:<20} {:<14} {:>8}  {}",
        "ACCOUNT", "STATUS", "LAUNCHES", "EXPERIENCE"
    ));
    lines.push("--------------------------------------------------------------------------".into());
    for runtime in targets.iter().filter(|runtime| runtime.target.enabled) {
        let state = &runtime.state;
        let display_state = match state.state.as_str() {
            "fixed" => "FIXED",
            "recovery unconfirmed" => "NOT FIXED",
            "rejoining" => "RECOVERING",
            "restarting VM" => "RESTARTING",
            "cooldown" => "RETRY WAIT",
            "unavailable" => "OFFLINE",
            other => other,
        };
        let experience = if state.state == "fixed" {
            "Active experience"
        } else if state.state == "rejoining" {
            "Verifying reconnect"
        } else if state.state == "recovery unconfirmed" {
            "Reconnect unconfirmed"
        } else if !state.experience.is_empty() {
            state.experience.as_str()
        } else {
            "Waiting for status"
        };
        lines.push(format!(
            "{:<20.20} {:<14.14} {:>8}  {}",
            state.name, display_state, state.launches_started, experience
        ));
        if !state.last_error.is_empty() && state.state != "rejoining" && state.state != "fixed" {
            lines.push(format!(
                "  ! {}",
                state.last_error.chars().take(110).collect::<String>()
            ));
        }
    }
    lines.push(String::new());
    lines.push("Ctrl+C: stop monitor   |   rejoiner stop: stop from another terminal".into());
    lines.join("\n")
}
pub(crate) fn format_monitor_uptime(seconds: u64) -> String {
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

fn hud_truncate(text: &str, max_width: usize) -> String {
    crate::tui::truncate_chars(text, max_width)
}

fn hud_pad_right(text: &str, width: usize) -> String {
    let clipped = hud_truncate(text, width);
    let pad = width.saturating_sub(crate::tui::display_width(&clipped));
    format!("{clipped}{}", " ".repeat(pad))
}

fn hud_pad_left(text: &str, width: usize) -> String {
    let clipped = hud_truncate(text, width);
    let pad = width.saturating_sub(crate::tui::display_width(&clipped));
    format!("{}{clipped}", " ".repeat(pad))
}

fn status_dashboard_hud(
    targets: &[Runtime],
    uptime_secs: u64,
    activity: &VecDeque<(ui::Tone, String)>,
    ocr_enabled: bool,
    selected_idx: Option<usize>,
) -> String {
    let (cols, rows) = crossterm::terminal::size().unwrap_or((84, 24));
    let enabled_states: Vec<&TargetStatus> = targets
        .iter()
        .filter(|runtime| runtime.target.enabled)
        .map(|runtime| &runtime.state)
        .collect();
    let activity_vec: Vec<(ui::Tone, String)> = activity.iter().cloned().collect();
    status_dashboard_hud_for_size(
        &enabled_states,
        uptime_secs,
        &activity_vec,
        ocr_enabled,
        selected_idx,
        cols,
        rows,
    )
}

fn status_dashboard_hud_for_size(
    targets: &[&TargetStatus],
    uptime_secs: u64,
    activity: &[(ui::Tone, String)],
    ocr_enabled: bool,
    selected_idx: Option<usize>,
    cols: u16,
    rows: u16,
) -> String {
    let width = usize::from(cols).max(24);
    let inner = width.saturating_sub(2);
    let target_rows = usize::from(rows);
    let border_top = ui::border_fg(&format!("╭{}╮", "─".repeat(inner)));
    let border_mid = ui::border_fg(&format!("├{}┤", "─".repeat(inner)));
    let border_bot = ui::border_fg(&format!("╰{}╯", "─".repeat(inner)));
    let bar = ui::border_fg("│");

    let total = targets.len();
    let healthy = targets
        .iter()
        .filter(|s| matches!(s.state.as_str(), "running" | "fixed"))
        .count();
    let recovering = targets
        .iter()
        .filter(|s| {
            matches!(
                s.state.as_str(),
                "rejoining" | "launching" | "suspect" | "restarting VM" | "reopening VM"
            )
        })
        .count();
    let queued = targets.iter().filter(|s| s.state == "queued").count();
    let manual_paused = targets
        .iter()
        .filter(|s| s.state == "paused (manual)")
        .count();
    let failed = targets.iter().filter(|s| needs_attention(&s.state)).count();

    let pulse = if uptime_secs.is_multiple_of(2) {
        "●"
    } else {
        "◉"
    };
    let uptime = format_monitor_uptime(uptime_secs);
    let title_plain = format!(
        "◈ HOHO REJOINER · LIVE MONITOR  v{}",
        env!("CARGO_PKG_VERSION")
    );
    let right_plain = format!("{pulse} LIVE  UP {uptime}");
    let right_clipped = hud_truncate(&right_plain, inner.saturating_sub(6));
    let title_clipped = hud_truncate(
        &title_plain,
        inner.saturating_sub(crate::tui::display_width(&right_clipped) + 6),
    );
    let header_gap = inner.saturating_sub(
        crate::tui::display_width(&title_clipped) + crate::tui::display_width(&right_clipped) + 4,
    );

    let mut lines: Vec<String> = Vec::with_capacity(target_rows.max(12));
    lines.push(border_top);
    lines.push(format!(
        "{bar}  {}{}{}  {bar}",
        ui::style_fg(ui::Tone::Cyan, true, &title_clipped),
        " ".repeat(header_gap),
        ui::style_fg(ui::Tone::Green, true, &right_clipped)
    ));

    // Telemetry strip
    let mut chips: Vec<(String, ui::Tone)> = vec![
        (format!("ACCOUNTS {total}"), ui::Tone::Cyan),
        (format!("ACTIVE {healthy}"), ui::Tone::Green),
    ];
    if recovering > 0 {
        chips.push((format!("RECOVERING {recovering}"), ui::Tone::Amber));
    }
    if queued > 0 {
        chips.push((format!("QUEUED {queued}"), ui::Tone::Cyan));
    }
    if manual_paused > 0 {
        chips.push((format!("PAUSED {manual_paused}"), ui::Tone::Amber));
    }
    if failed > 0 {
        chips.push((format!("ATTENTION {failed}"), ui::Tone::Red));
    }
    chips.push((
        if ocr_enabled {
            "ENGINE + OCR"
        } else {
            "ENGINE"
        }
        .to_owned(),
        if ocr_enabled {
            ui::Tone::Violet
        } else {
            ui::Tone::Cyan
        },
    ));
    let mut chip_row = String::new();
    let mut chip_used = 0usize;
    for (text, tone) in chips {
        let w = crate::tui::display_width(&text) + 2;
        let sep = if chip_used > 0 { 1 } else { 0 };
        if chip_used + sep + w > inner.saturating_sub(4) {
            break;
        }
        if sep > 0 {
            chip_row.push(' ');
            chip_used += 1;
        }
        chip_row.push_str(&ui::pill(tone, &text));
        chip_used += w;
    }
    let chip_pad = inner.saturating_sub(chip_used + 4);
    lines.push(format!("{bar}  {chip_row}{}  {bar}", " ".repeat(chip_pad)));
    lines.push(border_mid.clone());

    // Responsive column widths across full terminal width
    let usable_cols = inner.saturating_sub(10);
    let launch_w = if usable_cols >= 26 { 6 } else { 4 };
    let status_w = if inner >= 100 {
        15
    } else if usable_cols >= 32 {
        13
    } else {
        11.min(usable_cols.saturating_sub(launch_w + 6))
    };
    let name_w = if inner >= 100 {
        (usable_cols / 4).clamp(18, 32)
    } else if usable_cols >= 32 {
        (usable_cols / 4).clamp(11, 20)
    } else {
        (usable_cols.saturating_sub(status_w + launch_w) / 2).max(4)
    };
    let exp_w = usable_cols.saturating_sub(name_w + status_w + launch_w);

    let col_head = format!(
        "{}  {}  {}  {}",
        hud_pad_right("ACCOUNT", name_w),
        hud_pad_right("STATUS", status_w),
        hud_pad_left("JOINS", launch_w),
        hud_pad_right("EXPERIENCE", exp_w),
    );
    let col_head_clipped = hud_truncate(&col_head, inner.saturating_sub(4));
    let col_head_pad = inner.saturating_sub(crate::tui::display_width(&col_head_clipped) + 4);
    lines.push(format!(
        "{bar}  {}{}  {bar}",
        ui::style_fg(ui::Tone::Muted, true, &col_head_clipped),
        " ".repeat(col_head_pad)
    ));
    lines.push(border_mid.clone());

    let mut body_rows: Vec<String> = Vec::new();
    let clamped_selected =
        selected_idx.and_then(|idx| (!targets.is_empty()).then_some(idx.min(targets.len() - 1)));
    let mut selected_body_row: usize = 0;
    for (idx, state) in targets.iter().enumerate() {
        let is_selected = clamped_selected == Some(idx);
        if is_selected {
            selected_body_row = body_rows.len();
        }
        let (status_label, tone) = match state.state.as_str() {
            "running" => ("● RUNNING", ui::Tone::Green),
            "fixed" => ("✓ FIXED", ui::Tone::Green),
            "rejoining" => ("◌ RECOVERING", ui::Tone::Amber),
            "restarting VM" => ("◌ RESTARTING", ui::Tone::Amber),
            "reopening VM" => ("◌ REOPENING VM", ui::Tone::Amber),
            "launching" => ("◌ LAUNCHING", ui::Tone::Cyan),
            "queued" => ("◌ QUEUED", ui::Tone::Cyan),
            "suspect" => ("◌ CHECKING", ui::Tone::Amber),
            "cooldown" => ("! RETRY WAIT", ui::Tone::Amber),
            "waiting for network" => ("! NO NET", ui::Tone::Amber),
            "recovery unconfirmed" => ("! UNCONFIRMED", ui::Tone::Amber),
            "unavailable" | "device unavailable" => ("! OFFLINE", ui::Tone::Red),
            "paused (manual)" => ("⏸ PAUSED", ui::Tone::Amber),
            "paused" | "paused (VM stop failed)" | "paused (force-stop failed)" => {
                ("✕ PAUSED", ui::Tone::Red)
            }
            "stopped (experience restriction)" | "stopped (recovery limit)" => {
                ("✕ STOPPED", ui::Tone::Red)
            }
            _ => ("· WAITING", ui::Tone::Muted),
        };
        let experience = if state.state == "rejoining" {
            "Verifying reconnect"
        } else if state.state == "recovery unconfirmed" {
            "Reconnect unconfirmed"
        } else if !state.experience.is_empty() {
            state.experience.as_str()
        } else if state.state == "fixed" {
            "In Roblox experience"
        } else {
            "Waiting for status"
        };

        let acc_label = if !state.package.is_empty()
            && !state.package.eq_ignore_ascii_case("com.roblox.client")
        {
            let suffix = state.package.rsplit('.').next().unwrap_or(&state.package);
            format!("{} ({suffix})", state.name)
        } else {
            state.name.clone()
        };
        let acc_display = if is_selected {
            format!("▸ {acc_label}")
        } else if clamped_selected.is_some() {
            format!("  {acc_label}")
        } else {
            acc_label
        };
        let acc_col = hud_pad_right(&acc_display, name_w);
        let st_col = hud_pad_right(status_label, status_w);
        let joins_col = hud_pad_left(&state.launches_started.to_string(), launch_w);
        let exp_col = hud_pad_right(experience, exp_w);
        let used = crate::tui::display_width(&acc_col)
            + 2
            + crate::tui::display_width(&st_col)
            + 2
            + crate::tui::display_width(&joins_col)
            + 2
            + crate::tui::display_width(&exp_col);
        let row_pad = inner.saturating_sub(used + 4);
        let acc_tone = if is_selected {
            ui::Tone::Cyan
        } else {
            ui::Tone::Bright
        };
        let exp_tone = if is_selected {
            ui::Tone::Bright
        } else {
            ui::Tone::Muted
        };
        body_rows.push(format!(
            "{bar}  {}  {}  {}  {}{}  {bar}",
            ui::style_fg(acc_tone, true, &acc_col),
            ui::style_fg(tone, true, &st_col),
            ui::style_fg(ui::Tone::Violet, true, &joins_col),
            ui::style_fg(exp_tone, false, &exp_col),
            " ".repeat(row_pad)
        ));

        if !state.last_error.is_empty() && state.state != "rejoining" && state.state != "fixed" {
            let err_plain = format!(
                "  ! {}",
                hud_truncate(&state.last_error, inner.saturating_sub(8))
            );
            let err_pad = inner.saturating_sub(crate::tui::display_width(&err_plain) + 4);
            body_rows.push(format!(
                "{bar}  {}{}  {bar}",
                ui::style_fg(ui::Tone::Amber, false, &err_plain),
                " ".repeat(err_pad)
            ));
        }
    }

    // Reserve bottom chrome: Stop action bar (2 rows) + footer (3 rows) = 5 rows.
    let bottom_chrome_rows = 5usize;
    let available_middle = target_rows.saturating_sub(lines.len() + bottom_chrome_rows);

    // Reserve room for recent activity only when targets already fit with room to spare.
    let activity_rows_to_show = if !activity.is_empty() && body_rows.len() + 3 <= available_middle {
        (available_middle - body_rows.len() - 2)
            .min(activity.len())
            .min(5)
    } else {
        0
    };
    let activity_chrome = if activity_rows_to_show > 0 {
        activity_rows_to_show + 2
    } else {
        0
    };
    let body_budget = available_middle.saturating_sub(activity_chrome);

    if body_budget == 0 {
        if let Some(row) = body_rows
            .get(selected_body_row)
            .or_else(|| body_rows.first())
        {
            lines.push(row.clone());
        }
    } else if body_rows.len() <= body_budget {
        lines.extend(body_rows);
    } else {
        let shown = body_budget.saturating_sub(1).max(1);
        let max_start = body_rows.len().saturating_sub(shown);
        let start = selected_body_row.saturating_sub(shown / 2).min(max_start);
        let end = (start + shown).min(body_rows.len());
        let above = start;
        let below = body_rows.len().saturating_sub(end);
        lines.extend(body_rows.into_iter().skip(start).take(shown));
        let overflow_msg = match (above > 0, below > 0) {
            (true, true) => {
                format!("▲ +{above} above · ▼ +{below} below — ↑↓ scroll to view more row(s)")
            }
            (true, false) => format!("▲ +{above} more row(s) above — ↑ to scroll"),
            _ => format!("▼ +{below} more row(s) below — ↓ to scroll"),
        };
        let overflow = hud_truncate(&overflow_msg, inner.saturating_sub(4));
        let overflow_pad = inner.saturating_sub(crate::tui::display_width(&overflow) + 4);
        lines.push(format!(
            "{bar}  {}{}  {bar}",
            ui::style_fg(ui::Tone::Muted, false, &overflow),
            " ".repeat(overflow_pad)
        ));
    }

    // Pad vertical space between table and recent activity / stop bar
    let target_before_activity = target_rows.saturating_sub(bottom_chrome_rows + activity_chrome);
    if lines.len() < target_before_activity {
        let blank_row = format!("{bar}{}{bar}", " ".repeat(inner));
        while lines.len() < target_before_activity {
            lines.push(blank_row.clone());
        }
    }

    // Optional recent activity log panel inside the HUD
    if activity_rows_to_show > 0 {
        lines.push(border_mid.clone());
        let act_title = hud_truncate("RECENT ACTIVITY", inner.saturating_sub(4));
        let act_title_pad = inner.saturating_sub(crate::tui::display_width(&act_title) + 4);
        lines.push(format!(
            "{bar}  {}{}  {bar}",
            ui::style_fg(ui::Tone::Muted, true, &act_title),
            " ".repeat(act_title_pad)
        ));
        let skip = activity.len().saturating_sub(activity_rows_to_show);
        for (tone, entry) in activity.iter().skip(skip) {
            let icon = match tone {
                ui::Tone::Green => "✓",
                ui::Tone::Amber => "!",
                ui::Tone::Red => "✕",
                _ => "›",
            };
            let clipped = hud_truncate(&format!("{icon} {entry}"), inner.saturating_sub(4));
            let pad = inner.saturating_sub(crate::tui::display_width(&clipped) + 4);
            lines.push(format!(
                "{bar}  {}{}  {bar}",
                ui::style_fg(*tone, *tone != ui::Tone::Muted, &clipped),
                " ".repeat(pad)
            ));
        }
    }

    // Context-aware live action bar for the currently selected account
    lines.push(border_mid.clone());
    let stop_pill_text = "■ STOP MONITOR";
    let stop_pill_w = crate::tui::display_width(stop_pill_text) + 2;
    let selected_action_plain = if let Some(sel) = clamped_selected.and_then(|i| targets.get(i)) {
        let pause_action = if sel.state == "paused (manual)" {
            "[P] Resume"
        } else {
            "[P] Pause"
        };
        format!("▸ {} · {pause_action} · [G] Switch Game", sel.name)
    } else {
        "▸ Live Monitor Active".to_owned()
    };
    let stop_left_plain = hud_truncate(
        &selected_action_plain,
        inner.saturating_sub(stop_pill_w + 6),
    );
    let stop_left_w = crate::tui::display_width(&stop_left_plain);
    let show_stop_pill = stop_left_w + 2 + stop_pill_w <= inner.saturating_sub(4);
    if show_stop_pill {
        let stop_gap = inner.saturating_sub(stop_left_w + stop_pill_w + 4);
        lines.push(format!(
            "{bar}  {}{}{}  {bar}",
            ui::style_fg(ui::Tone::Cyan, true, &stop_left_plain),
            " ".repeat(stop_gap),
            ui::pill(ui::Tone::Red, stop_pill_text)
        ));
    } else {
        let stop_clipped = hud_truncate(
            "▸ [P] Pause/Resume [G] Game [S] Stop",
            inner.saturating_sub(4),
        );
        let stop_pad = inner.saturating_sub(crate::tui::display_width(&stop_clipped) + 4);
        lines.push(format!(
            "{bar}  {}{}  {bar}",
            ui::style_fg(ui::Tone::Cyan, true, &stop_clipped),
            " ".repeat(stop_pad)
        ));
    }

    lines.push(border_mid);
    let hint = hud_truncate(
        "↑↓ / 1-9 Select Account · P Pause/Resume · G Switch Game · S / Q / Esc Stop Monitor",
        inner.saturating_sub(4),
    );
    let hint_pad = inner.saturating_sub(crate::tui::display_width(&hint) + 4);
    lines.push(format!(
        "{bar}  {}{}  {bar}",
        ui::style_fg(ui::Tone::Muted, false, &hint),
        " ".repeat(hint_pad)
    ));
    lines.push(border_bot);
    // Joined with \r\n without a trailing newline so raw-mode full-height redraws never scroll or staircase.
    lines.join("\r\n")
}

#[allow(clippy::too_many_arguments)]
fn render_status(
    hud_guard: Option<&mut tui::TerminalGuard>,
    targets: &[Runtime],
    dashboard: &str,
    previous: &str,
    uptime_secs: u64,
    activity: &VecDeque<(ui::Tone, String)>,
    ocr_enabled: bool,
    selected_index: Option<usize>,
) {
    if let Some(guard) = hud_guard {
        let hud = status_dashboard_hud(targets, uptime_secs, activity, ocr_enabled, selected_index);
        let _ = guard.draw(&hud);
        return;
    }
    let mut stdout = io::stdout();
    if stdout.is_terminal() {
        let hud = status_dashboard_hud(targets, uptime_secs, activity, ocr_enabled, selected_index);
        // Synchronized Output + DECAWM off eliminates flicker and prevents wide glyphs from wrapping.
        let _ = write!(
            stdout,
            "\x1b[?2026h\x1b[?7l\x1b[2J\x1b[H{hud}\x1b[?7h\x1b[?2026l"
        );
    } else {
        // IDE output panes and redirected logs cannot redraw. Emit only changed rows
        // instead of appending the entire dashboard on every state transition.
        let old: Vec<&str> = previous.lines().collect();
        for (index, line) in dashboard.lines().enumerate() {
            if old.get(index).copied() != Some(line) {
                let _ = writeln!(stdout, "{line}");
            }
        }
    }
    let _ = stdout.flush();
}
fn write_snapshot(
    path: &Path,
    targets: &[Runtime],
    running: bool,
    started_unix: u64,
    uptime_seconds: u64,
) -> Result<()> {
    let total = targets.iter().map(|item| item.state.launches_started).sum();
    let snapshot = Snapshot {
        application: "Hoho Rejoiner",
        version: env!("CARGO_PKG_VERSION"),
        running,
        pid: std::process::id(),
        updated_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        started_unix,
        uptime_seconds,
        launches_started: total,
        targets: targets.iter().map(|item| item.state.clone()).collect(),
    };
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec_pretty(&snapshot)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
    }
    fsutil::atomic_replace(&temp, path)
        .with_context(|| format!("Could not update status snapshot {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        absent_loading_state, healthy_session_can_reset_failures, kick_screen_transition,
        process_alive_state, recovery_can_be_confirmed, session_probe_due,
        should_preserve_session_recovery_while_absent, SESSION_PROBE_INTERVAL,
        SESSION_PROBE_TIMEOUT,
    };
    use super::{
        counted_launch_total, healthy_session_stable, needs_attention, required_absence_checks,
        retry_delay, should_write_snapshot, MIN_HEALTHY_SESSION,
    };
    use crate::config::GlobalConfig;
    use std::time::{Duration, Instant};

    #[test]
    fn only_positive_active_experience_evidence_resets_failure_history() {
        use crate::login_state::LoginState::{ExperienceActive, Loading, Unknown};

        assert!(healthy_session_can_reset_failures(Some(ExperienceActive)));
        assert!(!healthy_session_can_reset_failures(Some(Loading)));
        assert!(!healthy_session_can_reset_failures(Some(Unknown)));
        assert!(!healthy_session_can_reset_failures(None));
    }

    #[test]
    fn session_recovery_survives_brief_process_absence_during_restart() {
        let now = Instant::now();
        assert!(should_preserve_session_recovery_while_absent(
            Some(now + Duration::from_secs(30)),
            now
        ));
        assert!(!should_preserve_session_recovery_while_absent(
            Some(now),
            now
        ));
        assert!(!should_preserve_session_recovery_while_absent(None, now));
        assert_eq!(absent_loading_state(true), "rejoining");
        assert_eq!(absent_loading_state(false), "launching");
    }

    #[test]
    fn active_experience_can_confirm_recovery_after_the_timeout_was_reported() {
        assert!(recovery_can_be_confirmed("rejoining", false));
        assert!(recovery_can_be_confirmed("recovery unconfirmed", false));
        assert!(recovery_can_be_confirmed("cooldown", true));
        assert!(!recovery_can_be_confirmed("running", false));
        assert!(!recovery_can_be_confirmed("fixed", false));
    }

    #[test]
    fn alive_process_preserves_terminal_recovery_states() {
        assert_eq!(
            process_alive_state("recovery unconfirmed"),
            "recovery unconfirmed"
        );
        assert_eq!(process_alive_state("fixed"), "fixed");
        assert_eq!(process_alive_state("paused"), "paused");
        assert_eq!(
            process_alive_state("paused (VM stop failed)"),
            "paused (VM stop failed)"
        );
        assert_eq!(
            process_alive_state("paused (force-stop failed)"),
            "paused (force-stop failed)"
        );
        assert_eq!(
            process_alive_state("stopped (recovery limit)"),
            "stopped (recovery limit)"
        );
        assert_eq!(process_alive_state("cooldown"), "cooldown");
        assert_eq!(process_alive_state("rejoining"), "running");
    }

    #[test]
    fn bulk_attention_count_covers_unavailable_and_paused_profiles() {
        for state in [
            "recovery unconfirmed",
            "cooldown",
            "unavailable",
            "device unavailable",
            "paused",
            "paused (VM stop failed)",
            "paused (force-stop failed)",
            "stopped (experience restriction)",
            "stopped (recovery limit)",
        ] {
            assert!(needs_attention(state), "{state} should need attention");
        }
        assert!(!needs_attention("running"));
        assert!(!needs_attention("fixed"));
        assert!(!needs_attention("rejoining"));
    }

    #[test]
    fn accepted_cold_launch_increments_counter() {
        assert_eq!(counted_launch_total(4, true, true, true), 5);
    }
    #[test]
    fn already_running_target_does_not_increment_counter() {
        assert_eq!(counted_launch_total(4, false, true, true), 4);
    }
    #[test]
    fn rejected_launch_does_not_increment_counter() {
        assert_eq!(counted_launch_total(4, true, false, true), 4);
    }
    #[test]
    fn accepted_intent_without_observed_process_does_not_increment_counter() {
        assert_eq!(counted_launch_total(4, true, true, false), 4);
    }
    #[test]
    fn strictness_controls_absence_hysteresis() {
        assert_eq!(required_absence_checks("fast"), 1);
        assert_eq!(required_absence_checks("aggressive"), 2);
        assert_eq!(required_absence_checks("balanced"), 3);
        assert_eq!(required_absence_checks("conservative"), 4);
    }

    #[test]
    fn queued_initial_launch_bypasses_absence_hysteresis() {
        assert!(super::absence_threshold_reached(0, "conservative", true));
    }

    #[test]
    fn normal_recovery_still_obeys_absence_hysteresis() {
        assert!(!super::absence_threshold_reached(2, "balanced", false));
        assert!(super::absence_threshold_reached(3, "balanced", false));
    }
    #[test]
    fn retry_delay_uses_exponential_backoff_and_respects_cap() {
        let config = GlobalConfig {
            recovery_cooldown_seconds: 10,
            backoff_multiplier: 2.0,
            max_backoff_seconds: 25,
            ..GlobalConfig::default()
        };
        assert_eq!(retry_delay(&config, 1), Duration::from_secs(10));
        assert_eq!(retry_delay(&config, 2), Duration::from_secs(20));
        assert_eq!(retry_delay(&config, 3), Duration::from_secs(25));
    }

    #[test]
    fn failure_counter_resets_only_after_twenty_five_continuous_healthy_seconds() {
        let running_since = Instant::now();
        assert!(!healthy_session_stable(
            running_since,
            running_since + MIN_HEALTHY_SESSION - Duration::from_secs(1)
        ));
        assert!(healthy_session_stable(
            running_since,
            running_since + MIN_HEALTHY_SESSION
        ));
    }

    #[test]
    fn a_single_disconnect_observation_does_not_trigger_recovery() {
        assert!(!super::session_disconnect_confirmed(0, 2));
        assert!(!super::session_disconnect_confirmed(1, 2));
        assert!(super::session_disconnect_confirmed(2, 2));
        assert!(super::session_disconnect_confirmed(1, 1));
    }

    #[test]
    fn home_screen_auto_rejoin_requires_two_scans_past_startup_grace() {
        assert!(!super::home_screen_confirmed(0, 1));
        assert!(!super::home_screen_confirmed(1, 1));
        assert!(super::home_screen_confirmed(2, 1));
        assert!(!super::home_screen_confirmed(2, 3));
        assert!(super::home_screen_confirmed(3, 3));

        let start = Instant::now();
        assert!(!super::home_screen_past_startup_grace(None, None, start));
        assert!(!super::home_screen_past_startup_grace(
            Some(start),
            None,
            start + Duration::from_secs(19),
        ));
        assert!(super::home_screen_past_startup_grace(
            Some(start),
            None,
            start + Duration::from_secs(20),
        ));
        // Still blocked while an active session recovery deadline has not elapsed.
        assert!(!super::home_screen_past_startup_grace(
            Some(start),
            Some(start + Duration::from_secs(45)),
            start + Duration::from_secs(30),
        ));
    }

    #[test]
    fn backgrounded_auto_rejoin_requires_two_scans_past_startup_grace() {
        assert!(!super::backgrounded_confirmed(0, 1));
        assert!(!super::backgrounded_confirmed(1, 1));
        assert!(super::backgrounded_confirmed(2, 1));
        assert!(!super::backgrounded_confirmed(2, 3));
        assert!(super::backgrounded_confirmed(3, 3));

        let start = Instant::now();
        assert!(!super::backgrounded_past_startup_grace(None, None, start));
        assert!(!super::backgrounded_past_startup_grace(
            Some(start),
            None,
            start + Duration::from_secs(19),
        ));
        assert!(super::backgrounded_past_startup_grace(
            Some(start),
            None,
            start + Duration::from_secs(20),
        ));
        assert!(!super::backgrounded_past_startup_grace(
            Some(start),
            Some(start + Duration::from_secs(45)),
            start + Duration::from_secs(30),
        ));
    }

    #[test]
    fn vm_auto_restart_triggers_after_three_launch_failures_and_respects_30m_cooldown() {
        let now = Instant::now();
        assert!(!super::should_trigger_vm_auto_restart(0, None, now));
        assert!(!super::should_trigger_vm_auto_restart(2, None, now));
        assert!(super::should_trigger_vm_auto_restart(3, None, now));

        // After restarting, further restarts are blocked for 30 minutes.
        assert!(!super::should_trigger_vm_auto_restart(
            3,
            Some(now),
            now + Duration::from_secs(29 * 60 + 59),
        ));
        assert!(super::should_trigger_vm_auto_restart(
            3,
            Some(now),
            now + Duration::from_secs(30 * 60),
        ));

        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "MuMu VM 0 is restarting in the background..."
        )));
        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "MuMu VM 0 connection lost; reopening/reconnecting in the background..."
        )));
        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "MuMu VM 0 is starting/connecting in the background..."
        )));
        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "LDPlayer VM 0 is restarting in the background..."
        )));
        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "LDPlayer VM 0 connection lost; reopening/reconnecting in the background..."
        )));
        assert!(super::is_background_vm_transition(&anyhow::anyhow!(
            "LDPlayer VM 0 is starting/connecting in the background..."
        )));
        assert!(!super::is_background_vm_transition(&anyhow::anyhow!(
            "ADB device offline"
        )));
    }

    #[test]
    fn one_or_two_kicks_do_not_stop_the_vm_but_the_third_does() {
        assert!(!super::kick_limit_reached(0));
        assert!(!super::kick_limit_reached(1));
        assert!(!super::kick_limit_reached(2));
        assert!(super::kick_limit_reached(3));
        assert!(super::kick_limit_reached(4));
    }

    #[test]
    fn persistent_kick_screen_is_not_counted_again_after_unknown_observations() {
        use crate::login_state::LoginState::{ExperienceKicked, Loading, Unknown};

        assert_eq!(
            kick_screen_transition(false, ExperienceKicked),
            (true, true)
        );
        assert_eq!(kick_screen_transition(true, Unknown), (false, true));
        assert_eq!(
            kick_screen_transition(true, ExperienceKicked),
            (false, true)
        );
        assert_eq!(kick_screen_transition(true, Loading), (false, false));
        assert_eq!(
            kick_screen_transition(false, ExperienceKicked),
            (true, true)
        );
    }

    #[test]
    fn recovery_window_allows_five_then_blocks() {
        let now = Instant::now();
        let mut stamps = Vec::new();
        for i in 0..super::MAX_RECOVERIES_IN_WINDOW {
            assert!(
                super::try_record_recovery(&mut stamps, now + Duration::from_secs(i as u64)),
                "recovery {i} should be allowed"
            );
        }
        assert_eq!(stamps.len(), super::MAX_RECOVERIES_IN_WINDOW);
        assert!(!super::try_record_recovery(
            &mut stamps,
            now + Duration::from_secs(30)
        ));
        // After the window elapses from the *oldest* stamped recovery, slots free up.
        let later = now + super::RECOVERY_WINDOW + Duration::from_secs(10);
        assert!(super::try_record_recovery(&mut stamps, later));
        assert!(stamps.len() <= super::MAX_RECOVERIES_IN_WINDOW);
        assert!(stamps
            .iter()
            .all(|ts| { later.saturating_duration_since(*ts) < super::RECOVERY_WINDOW }));
    }

    #[test]
    fn kick_counter_window_expires_after_ten_minutes() {
        let now = Instant::now();
        assert!(!super::kick_window_expired(
            Some(now),
            now + Duration::from_secs(599)
        ));
        assert!(super::kick_window_expired(
            Some(now),
            now + Duration::from_secs(600)
        ));
        assert!(!super::kick_window_expired(
            None,
            now + Duration::from_secs(900)
        ));
    }

    #[test]
    fn accepted_session_rejoin_waits_for_loading_grace_then_exponential_backoff() {
        let config = GlobalConfig {
            loading_timeout_seconds: 90,
            recovery_cooldown_seconds: 12,
            backoff_multiplier: 2.0,
            max_backoff_seconds: 25,
            ..GlobalConfig::default()
        };
        let now = Instant::now();
        assert_eq!(
            super::session_recovery_deadline(now, &config, 1) - now,
            Duration::from_secs(102)
        );
        assert_eq!(
            super::session_recovery_deadline(now, &config, 2) - now,
            Duration::from_secs(114)
        );
        assert_eq!(
            super::session_recovery_deadline(now, &config, 3) - now,
            Duration::from_secs(115)
        );
    }

    #[test]
    fn device_error_invalidates_an_in_flight_session_probe_result() {
        let now = Instant::now();
        assert!(!super::session_probe_result_is_usable(true, Some(now), now));
        assert!(!super::session_probe_result_is_usable(
            false,
            Some(now),
            now + SESSION_PROBE_TIMEOUT
        ));
        assert!(super::session_probe_result_is_usable(
            false,
            Some(now),
            now + Duration::from_secs(1)
        ));
    }

    #[test]
    fn stalled_session_probe_times_out_and_old_observations_expire() {
        let now = Instant::now();
        assert!(!super::session_probe_timed_out(
            Some(now),
            now + Duration::from_secs(44)
        ));
        assert!(super::session_probe_timed_out(
            Some(now),
            now + Duration::from_secs(45)
        ));
        assert!(!super::session_observation_stale(None, now));
        assert!(!super::session_observation_stale(
            Some(now),
            now + Duration::from_secs(44)
        ));
        assert!(super::session_observation_stale(
            Some(now),
            now + Duration::from_secs(45)
        ));
    }

    #[test]
    fn visual_session_probe_runs_immediately_then_at_a_slow_interval() {
        let now = Instant::now();
        assert!(session_probe_due(None, now, SESSION_PROBE_INTERVAL));
        assert!(!session_probe_due(
            Some(now),
            now + SESSION_PROBE_INTERVAL - Duration::from_secs(1),
            SESSION_PROBE_INTERVAL,
        ));
        assert!(session_probe_due(
            Some(now),
            now + SESSION_PROBE_INTERVAL,
            SESSION_PROBE_INTERVAL,
        ));
    }

    #[test]
    fn timed_out_probe_worker_blocks_replacement_until_it_finishes() {
        let now = Instant::now();
        assert!(!super::session_probe_can_start(
            true,
            Some(now),
            now + SESSION_PROBE_TIMEOUT * 4,
            SESSION_PROBE_INTERVAL,
        ));
        assert!(super::session_probe_can_start(
            false,
            Some(now),
            now + SESSION_PROBE_INTERVAL,
            SESSION_PROBE_INTERVAL,
        ));
    }

    #[test]
    fn status_snapshot_is_written_on_change_or_five_second_heartbeat() {
        let last_written = Instant::now();
        assert!(!should_write_snapshot(
            last_written,
            last_written + Duration::from_secs(4),
            false
        ));
        assert!(should_write_snapshot(
            last_written,
            last_written + Duration::from_secs(5),
            false
        ));
        assert!(should_write_snapshot(
            last_written,
            last_written + Duration::from_secs(1),
            true
        ));
    }

    #[test]
    fn sustained_non_error_unknown_ocr_resets_failures_after_two_minutes() {
        use crate::login_state::LoginState::{
            Backgrounded, ExperienceDisconnected, HomeScreen, Loading, LoggedOut, Unknown,
        };

        let start = Instant::now();
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(119),
            Some(Unknown),
        ));
        assert!(super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(120),
            Some(Unknown),
        ));
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(180),
            Some(Loading),
        ));
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(180),
            Some(HomeScreen),
        ));
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(180),
            Some(Backgrounded),
        ));
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(180),
            Some(ExperienceDisconnected),
        ));
        assert!(!super::healthy_session_can_reset_without_active_hud(
            start,
            start + Duration::from_secs(180),
            Some(LoggedOut),
        ));
    }

    #[test]
    fn formats_readable_utc_log_timestamps() {
        assert_eq!(super::format_utc_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(
            super::format_utc_timestamp(1_704_067_200),
            "2024-01-01 00:00:00 UTC"
        );
    }

    fn strip_ansi(input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' && chars.peek() == Some(&'[') {
                let _ = chars.next();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn monitor_hud_fills_full_terminal_width_and_height_without_trailing_newline() {
        let sample = [
            super::TargetStatus {
                name: "Account 1".into(),
                package: "com.roblox.client".into(),
                game: "Blox Fruits".into(),
                experience: "Active experience".into(),
                enabled: true,
                state: "running".into(),
                launches_started: 3,
                consecutive_failures: 0,
                last_error: String::new(),
            },
            super::TargetStatus {
                name: "Account 2".into(),
                package: "com.roblox.client".into(),
                game: "Steal An Egg".into(),
                experience: "Checking screen".into(),
                enabled: true,
                state: "cooldown".into(),
                launches_started: 1,
                consecutive_failures: 1,
                last_error: "Temporary ADB timeout while checking status".into(),
            },
        ];
        let refs: Vec<&super::TargetStatus> = sample.iter().collect();
        let activity = vec![(
            crate::ui::Tone::Green,
            "[00:05] Launch request accepted".into(),
        )];

        for (cols, rows) in [(36, 16), (80, 24), (120, 32), (172, 46)] {
            let hud = super::status_dashboard_hud_for_size(
                &refs,
                125,
                &activity,
                true,
                Some(0),
                cols,
                rows,
            );
            assert!(
                !hud.ends_with('\n') && !hud.ends_with('\r'),
                "monitor HUD must not end with trailing newline at {cols}x{rows}"
            );
            assert!(
                strip_ansi(&hud).contains("Stop Monitor")
                    || strip_ansi(&hud).contains("STOP MONITOR"),
                "monitor HUD must include an explicit Stop Monitor control at {cols}x{rows}"
            );
            let lines: Vec<&str> = hud.split("\r\n").collect();
            assert_eq!(
                lines.len(),
                usize::from(rows),
                "monitor HUD row count mismatch at {cols}x{rows}"
            );
            for (idx, line) in lines.iter().enumerate() {
                let visible = strip_ansi(line);
                assert_eq!(
                    crate::tui::display_width(&visible),
                    usize::from(cols),
                    "monitor HUD border misalignment on line {idx} at {cols}x{rows}: {visible}"
                );
            }
        }
    }

    #[test]
    fn monitor_hud_clamps_overflow_rows_to_terminal_height() {
        let many: Vec<super::TargetStatus> = (1..=15)
            .map(|i| super::TargetStatus {
                name: format!("Account {i} 🎁"),
                package: "com.roblox.client".into(),
                game: "Steal An Egg".into(),
                experience: "Dreamville 🏡 RP [Winter! ❄️]".into(),
                enabled: true,
                state: "running".into(),
                launches_started: i,
                consecutive_failures: 0,
                last_error: String::new(),
            })
            .collect();
        let refs: Vec<&super::TargetStatus> = many.iter().collect();

        let hud = super::status_dashboard_hud_for_size(&refs, 42, &[], true, Some(0), 100, 16);
        assert!(!hud.ends_with('\n') && !hud.ends_with('\r'));
        let lines: Vec<&str> = hud.split("\r\n").collect();
        assert_eq!(lines.len(), 16);
        assert!(strip_ansi(&hud).contains("more row(s)"));
        for line in lines {
            assert_eq!(crate::tui::display_width(&strip_ansi(line)), 100);
        }
    }

    #[test]
    fn launch_queue_serializes_multi_vm_starts_and_releases_early() {
        let mut q = super::LaunchQueue::default();
        let t0 = Instant::now();
        let stagger = Duration::from_secs(15);

        assert!(q.try_acquire("alt008", t0, stagger));
        // Second VM must wait while alt008 is launching within stagger window.
        assert!(!q.try_acquire("alt006", t0 + Duration::from_secs(5), stagger));
        // Releasing early (e.g. on Replicator created) immediately admits alt006.
        q.release_if_holder("alt008");
        assert!(q.try_acquire("alt006", t0 + Duration::from_secs(6), stagger));
        // After stagger expires, another VM can proceed even without early release.
        assert!(q.try_acquire("alt005", t0 + Duration::from_secs(22), stagger));
    }

    #[test]
    fn format_live_experience_tracks_os_and_engine_states_without_config_name() {
        use crate::device::SessionProbe;
        use crate::login_state::LoginState;

        let bg_home = SessionProbe {
            state: LoginState::Backgrounded,
            detected_place_id: None,
            detected_game_name: None,
            foreground_label: Some("Home".into()),
            foreground_package: None,
        };
        assert_eq!(super::format_live_experience(&bg_home, None, None), "Home");

        let home_ui = SessionProbe::from_state(LoginState::HomeScreen);
        assert_eq!(
            super::format_live_experience(&home_ui, Some("2753915549"), Some("Blox Fruits")),
            "Roblox (Home)"
        );

        let unknown = SessionProbe::from_state(LoginState::Unknown);
        assert_eq!(
            super::format_live_experience(&unknown, None, None),
            "Roblox"
        );

        let joining = SessionProbe {
            state: LoginState::Loading,
            detected_place_id: Some("107778070777162".into()),
            detected_game_name: Some("Steal An Egg".into()),
            foreground_label: Some("Roblox".into()),
            foreground_package: None,
        };
        assert_eq!(
            super::format_live_experience(&joining, None, None),
            "Joining Steal An Egg..."
        );

        let joining_id_only = SessionProbe {
            state: LoginState::Loading,
            detected_place_id: Some("107778070777162".into()),
            detected_game_name: None,
            foreground_label: Some("Roblox".into()),
            foreground_package: None,
        };
        assert_eq!(
            super::format_live_experience(&joining_id_only, None, None),
            "Joining Place 107778070777162..."
        );

        let active = SessionProbe {
            state: LoginState::ExperienceActive,
            detected_place_id: Some("2753915549".into()),
            detected_game_name: Some("Blox Fruits".into()),
            foreground_label: Some("Roblox".into()),
            foreground_package: None,
        };
        assert_eq!(
            super::format_live_experience(&active, None, None),
            "Blox Fruits"
        );

        // Cached live name persists when a later probe sees InExperience without repeating title.
        let active_cached = SessionProbe::from_state(LoginState::ExperienceActive);
        assert_eq!(
            super::format_live_experience(&active_cached, Some("2753915549"), Some("Blox Fruits")),
            "Blox Fruits"
        );
        assert_eq!(
            super::format_live_experience(&active_cached, None, None),
            "In Roblox experience"
        );
    }

    #[test]
    fn monitor_hud_scrolls_to_selected_row_and_shows_paused_and_queued_chips() {
        let mut many: Vec<super::TargetStatus> = (1..=12)
            .map(|i| super::TargetStatus {
                name: format!("alt{i:03}"),
                package: "com.roblox.client".into(),
                game: "Steal An Egg".into(),
                experience: "Inside Roblox experience (engine verified)".into(),
                enabled: true,
                state: "running".into(),
                launches_started: 1,
                consecutive_failures: 0,
                last_error: String::new(),
            })
            .collect();
        many[10].state = "paused (manual)".into();
        many[11].state = "queued".into();
        let refs: Vec<&super::TargetStatus> = many.iter().collect();

        // Select row 10 (alt011, paused) in a short 16-row terminal so scrolling must bring it into view.
        let hud = super::status_dashboard_hud_for_size(&refs, 90, &[], true, Some(10), 100, 16);
        let plain = strip_ansi(&hud);
        assert!(
            plain.contains("▸ alt011"),
            "selected row must scroll into view"
        );
        assert!(plain.contains("PAUSED 1"), "manual pause chip must render");
        assert!(plain.contains("QUEUED 1"), "queued chip must render");
        assert!(
            plain.contains("▸ alt011 · [P] Resume"),
            "context bar should show [P] Resume when selected account is paused"
        );
        let lines: Vec<&str> = hud.split("\r\n").collect();
        assert_eq!(lines.len(), 16);
        for line in lines {
            assert_eq!(crate::tui::display_width(&strip_ansi(line)), 100);
        }
    }
}
