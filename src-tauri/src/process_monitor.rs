// 萌游 MoeGame · 进程监控（M2 游玩计时 + 前台焦点追踪）
//
// 跟踪已启动的游戏子进程，周期采样前台焦点与空闲状态，进程退出后自动结束游玩会话。
// 设计：stored Child handle → 独立 OS 线程轮询（避免同步 Tauri 命令无 Tokio reactor panic）→ 退出时结算。
// 通过事件 `play-session-ended` 通知前端。

use crate::focus_tracker::{
    FocusSessionTracker, SessionTimingMetrics, SystemWindowFocusProbe,
    DEFAULT_FOCUS_SAMPLE_INTERVAL_SECS,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Emitter;
use tauri::Manager;

/// 正在运行的游戏追踪记录
struct RunningEntry {
    session_id: String,
    game_id: String,
    started_at: Instant,
    install_dir: Option<PathBuf>,
    #[cfg(windows)]
    process_identity: Option<u64>,
}

/// Backend-only activation identity. Never accepts a frontend-provided PID.
#[cfg(any(windows, test))]
pub(crate) struct TrackedGameProcess {
    pub pid: u32,
    #[cfg(windows)]
    pub identity: Option<u64>,
}

/// 进程监视器。被 Tauri `.manage()` 注入。
pub struct ProcessMonitor {
    running: Mutex<HashMap<u32, RunningEntry>>,
}

impl ProcessMonitor {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(HashMap::new()),
        }
    }

    /// 注册一个正在运行的游戏进程。
    pub fn register(&self, child_id: u32, session_id: &str, game_id: &str) {
        self.register_with_install_dir(child_id, session_id, game_id, None);
    }

    /// 注册一个正在运行的游戏进程，并记录安装目录以支持启动器子进程交接追踪。
    pub fn register_with_install_dir(
        &self,
        child_id: u32,
        session_id: &str,
        game_id: &str,
        install_dir: Option<PathBuf>,
    ) {
        let mut running = self.running.lock().unwrap();
        running.insert(
            child_id,
            RunningEntry {
                session_id: session_id.to_string(),
                game_id: game_id.to_string(),
                started_at: Instant::now(),
                install_dir,
                #[cfg(windows)]
                process_identity: crate::windows_handheld::process_identity(child_id),
            },
        );
        tracing::info!(child_id, session_id, game_id, "Registered running game");
    }

    /// 进程退出回调：自动结束会话并推送事件。
    pub fn on_exit(&self, child_id: u32, app_handle: &tauri::AppHandle) {
        self.on_exit_with_metrics(child_id, app_handle, None);
    }

    /// 进程退出回调（带前台焦点细分计时指标）：
    /// 使用 `active_focus_seconds` 结算 `duration_seconds`（非 Windows 回退下等于墙钟时长），
    /// 并保留 `active_focus_seconds` / `idle_paused_seconds` 可选字段。
    pub fn on_exit_with_metrics(
        &self,
        child_id: u32,
        app_handle: &tauri::AppHandle,
        timing: Option<SessionTimingMetrics>,
    ) {
        let entry = {
            let mut running = self.running.lock().unwrap();
            running.remove(&child_id)
        };
        if let Some(entry) = entry {
            let wall_elapsed = entry.started_at.elapsed().as_secs();
            let resolved = resolve_exit_metrics(wall_elapsed, timing);
            tracing::info!(
                child_id,
                session_id = %entry.session_id,
                game_id = %entry.game_id,
                wall_secs = resolved.wall_seconds,
                active_focus_secs = resolved.active_focus_seconds,
                idle_paused_secs = resolved.idle_paused_seconds,
                "Game process exited"
            );

            // 持久化：先走 end_play_session 增量累加 total_seconds（保留无会话的历史导入时长），
            // 再通过 update_play_session 写入可选细分字段，并在需要时还原累加后的 total_seconds。
            let db = app_handle.state::<crate::db::Database>();
            let _ = db.end_play_session(
                &entry.game_id,
                &entry.session_id,
                resolved.active_focus_seconds,
            );
            persist_session_timing_fields(&db, &entry.game_id, &entry.session_id, resolved);

            // 通知前端
            let exited = ExitedGame {
                session_id: entry.session_id,
                game_id: entry.game_id,
                duration_seconds: resolved.active_focus_seconds,
                active_focus_seconds: Some(resolved.active_focus_seconds),
                idle_paused_seconds: Some(resolved.idle_paused_seconds),
            };
            let _ = app_handle.emit("play-session-ended", &exited);
        }
    }

    /// 获取已注册进程对应的安装目录。
    pub fn install_dir_for(&self, child_id: u32) -> Option<PathBuf> {
        self.running
            .lock()
            .unwrap()
            .get(&child_id)
            .and_then(|entry| entry.install_dir.clone())
    }

    /// 检查某个 PID 是否仍处于受监控状态。
    pub fn is_running(&self, child_id: u32) -> bool {
        self.running.lock().unwrap().contains_key(&child_id)
    }

    /// 获取当前运行中的游戏数量。
    pub fn running_count(&self) -> usize {
        self.running.lock().unwrap().len()
    }

    /// 获取正在运行的游戏列表。
    pub fn running_games(&self) -> Vec<RunningGameInfo> {
        let running = self.running.lock().unwrap();
        running
            .iter()
            .map(|(pid, entry)| RunningGameInfo {
                session_id: entry.session_id.clone(),
                game_id: entry.game_id.clone(),
                elapsed_seconds: entry.started_at.elapsed().as_secs(),
                pid: *pid,
            })
            .collect()
    }

    /// Runs a bounded window-activation action only for this game's current tracked
    /// processes. Keep the lock until it completes so unregister cannot race it.
    #[cfg(any(windows, test))]
    pub(crate) fn with_tracked_game_processes<T>(
        &self,
        game_id: &str,
        action: impl FnOnce(&[TrackedGameProcess]) -> T,
    ) -> Option<T> {
        let running = self.running.lock().ok()?;
        let processes: Vec<_> = running
            .iter()
            .filter(|(_, entry)| entry.game_id == game_id)
            .map(|(pid, _entry)| TrackedGameProcess {
                pid: *pid,
                #[cfg(windows)]
                identity: _entry.process_identity,
            })
            .collect();
        if processes.is_empty() {
            return None;
        }
        Some(action(&processes))
    }

    /// 手动标记某个 session 已结束。
    pub fn unregister_by_session(&self, session_id: &str) {
        let mut running = self.running.lock().unwrap();
        running.retain(|_, e| e.session_id != session_id);
    }
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

fn resolve_exit_metrics(
    wall_elapsed: u64,
    timing: Option<SessionTimingMetrics>,
) -> SessionTimingMetrics {
    match timing {
        Some(metrics) => metrics,
        None => SessionTimingMetrics {
            wall_seconds: wall_elapsed,
            active_focus_seconds: wall_elapsed,
            idle_paused_seconds: 0,
        },
    }
}

fn persist_session_timing_fields(
    db: &crate::db::Database,
    game_id: &str,
    session_id: &str,
    metrics: SessionTimingMetrics,
) {
    let Ok(game) = db.get_game(game_id) else {
        return;
    };
    let preserved_total = game.play_tracker.total_seconds;
    let Some(mut session) = game
        .play_tracker
        .sessions
        .into_iter()
        .find(|s| s.id == session_id)
    else {
        return;
    };
    session.active_focus_seconds = Some(metrics.active_focus_seconds);
    session.idle_paused_seconds = Some(metrics.idle_paused_seconds);
    if let Ok(updated) = db.update_play_session(game_id, session_id, session) {
        if updated.play_tracker.total_seconds != preserved_total {
            let _ = db.update_total_seconds(game_id, preserved_total);
        }
    }
}

/// 游戏退出事件数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExitedGame {
    pub session_id: String,
    pub game_id: String,
    pub duration_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_focus_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_paused_seconds: Option<u64>,
}

/// 正在运行的游戏信息（供前端展示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningGameInfo {
    pub session_id: String,
    pub game_id: String,
    pub elapsed_seconds: u64,
    pub pid: u32,
}

/// 后台等待子进程退出并采样前台焦点，退出时调用 monitor.on_exit_with_metrics()。
///
/// `launch_game` 是同步 Tauri 命令，Windows 上执行它的线程不保证位于 Tokio
/// runtime 内。这里不能直接调用 `tokio::task::spawn_blocking`，否则会在游戏已经
/// 启动后触发 "there is no reactor running" panic，并跨 Tauri 命令边界终止整个应用。
pub fn spawn_exit_watcher(
    child: std::process::Child,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let child_id = child.id();
    let install_dir = app_handle
        .state::<ProcessMonitor>()
        .install_dir_for(child_id);
    spawn_exit_watcher_with_install_dir(child, app_handle, install_dir)
}

/// 后台等待子进程退出并按给定安装目录采样前台焦点与启动器子进程。
pub fn spawn_exit_watcher_with_install_dir(
    mut child: std::process::Child,
    app_handle: tauri::AppHandle,
    install_dir: Option<PathBuf>,
) -> Result<(), String> {
    let child_id = child.id();
    spawn_wait_thread(format!("moeplay-game-wait-{child_id}"), move || {
        let mut tracker = FocusSessionTracker::new(child_id, install_dir);
        let probe = SystemWindowFocusProbe::new();
        let sample_interval = Duration::from_secs(DEFAULT_FOCUS_SAMPLE_INTERVAL_SECS);
        let mut last_sample_at = Instant::now();

        // 首次 0 秒采样用于尽快捕获初始进程树（例如启动器拉起的子进程）。
        tracker.sample_tick(&probe, 0);

        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    std::thread::sleep(sample_interval);
                    let elapsed = last_sample_at.elapsed().as_secs();
                    if elapsed > 0 {
                        tracker.sample_tick(&probe, elapsed);
                        last_sample_at += Duration::from_secs(elapsed);
                    }
                    if !app_handle.state::<ProcessMonitor>().is_running(child_id) {
                        return;
                    }
                }
                Err(error) => {
                    tracing::warn!(child_id, %error, "Failed to wait for game process");
                    break;
                }
            }
        }

        let remaining = last_sample_at.elapsed().as_secs();
        if remaining > 0 {
            tracker.sample_tick(&probe, remaining);
        }

        let monitor = app_handle.state::<ProcessMonitor>();
        monitor.on_exit_with_metrics(child_id, &app_handle, Some(tracker.metrics()));
    })
    .map_err(|error| format!("无法启动游戏进程监控线程: {error}"))
}

/// Filter out platform launcher/updater/crash-reporter helpers when discovering a
/// real game process launched indirectly via protocol URI (`wegame://`, `steam://`, etc.).
pub(crate) fn is_ignored_protocol_helper_exe(exe_name: &str) -> bool {
    let lower = exe_name.to_ascii_lowercase();
    const IGNORED: &[&str] = &[
        "wegame.exe",
        "tgp_daemon.exe",
        "rail.exe",
        "steam.exe",
        "steamwebhelper.exe",
        "epicgameslauncher.exe",
        "galaxyclient.exe",
        "upc.exe",
        "ubisoftconnect.exe",
        "eadesktop.exe",
        "eabackgroundservice.exe",
        "battle.net.exe",
        "riotclientservices.exe",
        "riotclientux.exe",
        "hyp.exe",
        "launcher.exe",
        "crashhandler",
        "crashpad",
        "unins",
        "vc_redist",
        "dxsetup",
        "ueprereqsetup",
    ];
    IGNORED.iter().any(|needle| lower.contains(needle))
}

/// Match a running process executable path against a game's install directory.
pub(crate) fn exe_matches_install_dir(
    process_exe: &std::path::Path,
    install_dir: &std::path::Path,
) -> bool {
    let Some(file_name) = process_exe.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if is_ignored_protocol_helper_exe(file_name) {
        return false;
    }
    let norm_proc = process_exe
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    let norm_dir = install_dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if norm_dir.is_empty() {
        return false;
    }
    norm_proc.starts_with(&format!("{norm_dir}\\"))
}

/// Scan running OS processes for a game executable inside `install_dir`.
fn find_running_pid_in_install_dir(
    sys: &mut sysinfo::System,
    install_dir: &std::path::Path,
) -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    );
    for (pid, proc_info) in sys.processes() {
        if let Some(exe) = proc_info.exe() {
            if exe_matches_install_dir(exe, install_dir) {
                return Some(pid.as_u32());
            }
        }
    }
    None
}

/// Track playtime and running state for games launched via platform protocol URI
/// (`wegame://`, `steam://`, `uplay://`, `origin2://`, `xbox-app://`, `battlenet://`,
/// `riotclient://`) by discovering and monitoring the real game executable inside
/// its `install_dir`.
pub fn spawn_protocol_directory_watcher(
    game_id: String,
    session_id: String,
    install_dir: PathBuf,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    spawn_wait_thread(format!("moeplay-proto-watch-{game_id}"), move || {
        let mut sys = sysinfo::System::new();
        let discover_deadline = Instant::now() + Duration::from_secs(120);
        let mut tracked_pid: Option<u32> = None;

        while Instant::now() < discover_deadline {
            if let Some(pid) = find_running_pid_in_install_dir(&mut sys, &install_dir) {
                tracked_pid = Some(pid);
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }

        let Some(mut pid) = tracked_pid else {
            // Launcher was cancelled or game ran outside install_dir; close empty session.
            let db = app_handle.state::<crate::db::Database>();
            let _ = db.end_play_session(&game_id, &session_id, 0);
            tracing::info!(
                game_id = %game_id,
                session_id = %session_id,
                install_dir = %install_dir.display(),
                "Protocol launch did not spawn a detectable process within 120s"
            );
            return;
        };

        tracing::info!(
            game_id = %game_id,
            session_id = %session_id,
            pid,
            install_dir = %install_dir.display(),
            "Discovered real game process for protocol launch"
        );

        let monitor = app_handle.state::<ProcessMonitor>();
        monitor.register_with_install_dir(pid, &session_id, &game_id, Some(install_dir.clone()));

        let mut tracker = FocusSessionTracker::new(pid, Some(install_dir.clone()));
        let probe = SystemWindowFocusProbe::new();
        let sample_interval = Duration::from_secs(DEFAULT_FOCUS_SAMPLE_INTERVAL_SECS);
        let mut last_sample_at = Instant::now();
        let mut missing_ticks: u8 = 0;

        tracker.sample_tick(&probe, 0);

        loop {
            std::thread::sleep(sample_interval);
            let elapsed = last_sample_at.elapsed().as_secs();
            if elapsed > 0 {
                tracker.sample_tick(&probe, elapsed);
                last_sample_at += Duration::from_secs(elapsed);
            }
            if !app_handle.state::<ProcessMonitor>().is_running(pid) {
                return;
            }

            if let Some(live_pid) = find_running_pid_in_install_dir(&mut sys, &install_dir) {
                missing_ticks = 0;
                if live_pid != pid {
                    // Sub-process handoff inside the same game directory (e.g. anti-cheat / splash -> game).
                    let old_pid = pid;
                    pid = live_pid;
                    let monitor_state = app_handle.state::<ProcessMonitor>();
                    let mut running = monitor_state.running.lock().unwrap();
                    if let Some(entry) = running.remove(&old_pid) {
                        running.insert(pid, entry);
                    }
                }
            } else {
                missing_ticks += 1;
                // Require 2 consecutive misses (~10s) to survive launcher-to-game handoffs.
                if missing_ticks >= 2 {
                    break;
                }
            }
        }

        let remaining = last_sample_at.elapsed().as_secs();
        if remaining > 0 {
            tracker.sample_tick(&probe, remaining);
        }

        let monitor = app_handle.state::<ProcessMonitor>();
        monitor.on_exit_with_metrics(pid, &app_handle, Some(tracker.metrics()));
    })
    .map_err(|error| format!("无法启动平台协议进程监控线程: {error}"))
}

fn spawn_wait_thread(name: String, waiter: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name(name)
        .spawn(waiter)
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{resolve_exit_metrics, spawn_wait_thread, ExitedGame, ProcessMonitor};
    use crate::focus_tracker::SessionTimingMetrics;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn activation_scope_never_includes_another_game_or_ended_session() {
        let monitor = ProcessMonitor::new();
        monitor.register(1, "session-a", "game-a");
        monitor.register(2, "session-b", "game-b");
        assert_eq!(
            monitor.with_tracked_game_processes("game-a", |processes| processes
                .iter()
                .map(|process| process.pid)
                .collect::<Vec<_>>()),
            Some(vec![1])
        );
        assert_eq!(monitor.with_tracked_game_processes("unknown", |_| ()), None);
        monitor.unregister_by_session("session-a");
        assert_eq!(monitor.with_tracked_game_processes("game-a", |_| ()), None);
        assert_eq!(monitor.running_count(), 1);
    }

    #[test]
    fn process_wait_thread_does_not_require_a_tokio_runtime() {
        let (sender, receiver) = mpsc::channel();

        // This test intentionally runs as a plain Rust test without creating a Tokio runtime.
        // The 0.19.2 implementation panicked here when it used tokio::task::spawn_blocking.
        spawn_wait_thread(
            "moeplay-process-monitor-regression".to_string(),
            move || sender.send(()).unwrap(),
        )
        .expect("process monitor thread should start without a Tokio runtime");

        receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("process monitor thread should run");
    }

    #[test]
    fn resolve_exit_metrics_prefers_focus_tracker_and_falls_back_to_wall() {
        let tracked = SessionTimingMetrics {
            wall_seconds: 600,
            active_focus_seconds: 240,
            idle_paused_seconds: 300,
        };
        assert_eq!(resolve_exit_metrics(605, Some(tracked)), tracked);

        assert_eq!(
            resolve_exit_metrics(420, None),
            SessionTimingMetrics {
                wall_seconds: 420,
                active_focus_seconds: 420,
                idle_paused_seconds: 0,
            }
        );
    }

    #[test]
    fn exited_game_deserializes_legacy_payload_without_optional_fields() {
        let legacy: ExitedGame =
            serde_json::from_str(r#"{"session_id":"s1","game_id":"g1","duration_seconds":123}"#)
                .unwrap();
        assert_eq!(legacy.duration_seconds, 123);
        assert_eq!(legacy.active_focus_seconds, None);
        assert_eq!(legacy.idle_paused_seconds, None);
    }

    #[test]
    fn protocol_exe_matcher_filters_helpers_and_matches_install_dir() {
        use super::{exe_matches_install_dir, is_ignored_protocol_helper_exe};
        use std::path::Path;

        assert!(is_ignored_protocol_helper_exe("WeGame.exe"));
        assert!(is_ignored_protocol_helper_exe("CrashHandler64.exe"));
        assert!(!is_ignored_protocol_helper_exe(
            "BlackMythWukong-Win64-Shipping.exe"
        ));

        let dir = Path::new(r"D:\WeGameApps\rail_apps\BlackMyth");
        assert!(exe_matches_install_dir(
            Path::new(r"D:\WeGameApps\rail_apps\BlackMyth\b1\Binaries\Win64\b1-Win64-Shipping.exe"),
            dir
        ));
        assert!(!exe_matches_install_dir(
            Path::new(r"D:\WeGameApps\rail_apps\BlackMyth\WeGame.exe"),
            dir
        ));
        assert!(!exe_matches_install_dir(
            Path::new(r"D:\WeGameApps\rail_apps\BlackMyth2\game.exe"),
            dir
        ));
    }

    #[test]
    fn play_session_deserializes_legacy_json_without_optional_fields() {
        let session: crate::models::PlaySession = serde_json::from_str(
            r#"{"id":"s1","start_time":"2026-07-10 11:45","end_time":"2026-07-10 12:45","duration_seconds":3600}"#,
        )
        .unwrap();
        assert_eq!(session.duration_seconds, 3600);
        assert_eq!(session.active_focus_seconds, None);
        assert_eq!(session.idle_paused_seconds, None);
        let serialized = serde_json::to_value(&session).unwrap();
        assert!(serialized.get("active_focus_seconds").is_none());
        assert!(serialized.get("idle_paused_seconds").is_none());
    }
}
