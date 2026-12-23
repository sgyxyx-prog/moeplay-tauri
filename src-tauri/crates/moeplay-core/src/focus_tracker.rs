//! Pure foreground-focus and idle-aware play-time tracking state machine.
//!
//! System probing (Win32 FFI + `sysinfo`) lives in `moeplay_lib::focus_tracker`
//! via [`WindowFocusProbe`].

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// 默认空闲判定阈值（秒）：5 分钟无输入视为挂机暂停。
pub const DEFAULT_IDLE_THRESHOLD_SECS: u64 = 300;

/// 进程监控采样间隔（秒）。
pub const DEFAULT_FOCUS_SAMPLE_INTERVAL_SECS: u64 = 2;

/// 单次会话的计时细分指标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SessionTimingMetrics {
    /// 从启动到结束的总墙钟时长（秒）。
    pub wall_seconds: u64,
    /// 游戏位于前台且未空闲的活跃专注时长（秒）。
    pub active_focus_seconds: u64,
    /// 因用户无输入超时而暂停计时的空闲时长（秒）。
    pub idle_paused_seconds: u64,
}

/// 窗口焦点与关联进程探测接口。
pub trait WindowFocusProbe: Send + Sync {
    /// 返回当前前台窗口所属进程 PID；不支持或无前台窗口时返回 `None`。
    fn foreground_pid(&self) -> Option<u32>;

    /// 返回距离最近一次键鼠输入的空闲秒数。
    fn idle_seconds(&self) -> u64;

    /// 返回与 `root_pids` 存在父子关系，或可执行文件位于 `install_dir` 内的 PID。
    fn child_pids_in_dir(&self, root_pids: &[u32], install_dir: Option<&Path>) -> Vec<u32>;

    /// 当前平台是否支持前台窗口探测。不支持时（如 Android）由追踪器回退到墙钟计时。
    fn supports_foreground_tracking(&self) -> bool {
        true
    }
}

/// 由 `GetTickCount64()` 与 32 位 `LASTINPUTINFO.dwTime` 安全计算空闲秒数，
/// 使用 `wrapping_sub` 正确处理 49.7 天 32 位毫秒计数回绕。
pub fn idle_seconds_from_ticks(now_tick_ms: u64, last_input_tick_ms: u32) -> u64 {
    let now_u32 = now_tick_ms as u32;
    u64::from(now_u32.wrapping_sub(last_input_tick_ms)) / 1000
}

/// 判断候选可执行文件路径是否位于 `install_dir` 目录内。
///
/// 会尽可能 canonicalize 并剥离 Windows 扩展前缀 `\\?\`；
/// 按路径组件前缀比较，避免 `D:\Game2\a.exe` 误匹配 `D:\Game`。
pub fn path_is_inside_dir(candidate: &Path, install_dir: &Path) -> bool {
    let norm_candidate = normalize_for_compare(candidate);
    let norm_dir = normalize_for_compare(install_dir);

    let dir_components: Vec<String> = norm_dir.components().map(component_compare_key).collect();
    if dir_components.is_empty() {
        return false;
    }

    let candidate_components: Vec<String> = norm_candidate
        .components()
        .map(component_compare_key)
        .collect();
    if candidate_components.len() < dir_components.len() {
        return false;
    }

    candidate_components
        .iter()
        .zip(dir_components.iter())
        .all(|(cand, dir)| cand == dir)
}

fn normalize_for_compare(path: &Path) -> PathBuf {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_windows_verbatim_prefix(&resolved)
}

fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

fn component_compare_key(component: Component<'_>) -> String {
    let raw = component.as_os_str().to_string_lossy();
    if cfg!(windows) {
        raw.to_ascii_lowercase()
    } else {
        raw.into_owned()
    }
}

/// 进程树与安装目录匹配辅助函数（独立出来便于单元测试）。
pub fn expand_matching_pids(
    processes: &[(u32, Option<u32>, Option<&Path>)],
    root_pids: &[u32],
    install_dir: Option<&Path>,
    self_pid: u32,
) -> Vec<u32> {
    let mut known: HashSet<u32> = root_pids.iter().copied().collect();
    let mut discovered: HashSet<u32> = HashSet::new();

    loop {
        let mut added_any = false;
        for &(pid, parent_pid, exe_path) in processes {
            if pid == 0 || pid == self_pid || known.contains(&pid) {
                continue;
            }
            let by_parent = parent_pid.is_some_and(|parent| known.contains(&parent));
            let by_dir = match (install_dir, exe_path) {
                (Some(dir), Some(exe)) => path_is_inside_dir(exe, dir),
                _ => false,
            };
            if by_parent || by_dir {
                known.insert(pid);
                discovered.insert(pid);
                added_any = true;
            }
        }
        if !added_any {
            break;
        }
    }

    let mut result: Vec<u32> = discovered.into_iter().collect();
    result.sort_unstable();
    result
}

/// 单次游玩会话的前台焦点计时状态机。
#[derive(Debug, Clone)]
pub struct FocusSessionTracker {
    tracked_pids: HashSet<u32>,
    install_dir: Option<PathBuf>,
    idle_threshold_secs: u64,
    track_wall_as_active: bool,
    wall_seconds: u64,
    active_focus_seconds: u64,
    idle_paused_seconds: u64,
}

impl FocusSessionTracker {
    /// 创建一个新的会话追踪器。
    pub fn new(initial_pid: u32, install_dir: Option<PathBuf>) -> Self {
        let mut tracked_pids = HashSet::new();
        if initial_pid != 0 {
            tracked_pids.insert(initial_pid);
        }
        Self {
            tracked_pids,
            install_dir,
            idle_threshold_secs: DEFAULT_IDLE_THRESHOLD_SECS,
            track_wall_as_active: !cfg!(windows),
            wall_seconds: 0,
            active_focus_seconds: 0,
            idle_paused_seconds: 0,
        }
    }

    /// 配置空闲暂停阈值（秒）。
    pub fn with_idle_threshold(mut self, idle_threshold_secs: u64) -> Self {
        self.idle_threshold_secs = idle_threshold_secs;
        self
    }

    /// 显式指定是否将墙钟时间直接计入活跃专注时长（用于非 Windows 平台或测试）。
    pub fn with_track_wall_as_active(mut self, track_wall_as_active: bool) -> Self {
        self.track_wall_as_active = track_wall_as_active;
        self
    }

    /// 当前已纳入追踪的 PID 集合（含启动器交接出的子/同目录进程）。
    pub fn tracked_pids(&self) -> &HashSet<u32> {
        &self.tracked_pids
    }

    /// 返回安装目录（若已记录）。
    pub fn install_dir(&self) -> Option<&Path> {
        self.install_dir.as_deref()
    }

    /// 推进一次采样 tick。
    pub fn sample_tick(&mut self, probe: &dyn WindowFocusProbe, delta_secs: u64) {
        let use_wall_fallback = self.track_wall_as_active || !probe.supports_foreground_tracking();

        if !use_wall_fallback {
            let roots: Vec<u32> = self.tracked_pids.iter().copied().collect();
            let discovered = probe.child_pids_in_dir(&roots, self.install_dir.as_deref());
            self.tracked_pids.extend(discovered);
        }

        if delta_secs == 0 {
            return;
        }

        self.wall_seconds = self.wall_seconds.saturating_add(delta_secs);

        if use_wall_fallback {
            self.active_focus_seconds = self.active_focus_seconds.saturating_add(delta_secs);
            return;
        }

        let idle_secs = probe.idle_seconds();
        if idle_secs >= self.idle_threshold_secs {
            self.idle_paused_seconds = self.idle_paused_seconds.saturating_add(delta_secs);
            return;
        }

        if let Some(fg_pid) = probe.foreground_pid() {
            if self.tracked_pids.contains(&fg_pid) {
                self.active_focus_seconds = self.active_focus_seconds.saturating_add(delta_secs);
            }
        }
    }

    /// 获取当前累计计时指标。
    pub fn metrics(&self) -> SessionTimingMetrics {
        SessionTimingMetrics {
            wall_seconds: self.wall_seconds,
            active_focus_seconds: self.active_focus_seconds,
            idle_paused_seconds: self.idle_paused_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockProbeState {
        foreground_pid: Option<u32>,
        idle_seconds: u64,
        children: Vec<u32>,
        supports_foreground: bool,
    }

    struct MockFocusProbe {
        state: Mutex<MockProbeState>,
    }

    impl MockFocusProbe {
        fn new(foreground_pid: Option<u32>, idle_seconds: u64) -> Self {
            Self {
                state: Mutex::new(MockProbeState {
                    foreground_pid,
                    idle_seconds,
                    children: Vec::new(),
                    supports_foreground: true,
                }),
            }
        }

        fn set_foreground(&self, pid: Option<u32>) {
            self.state.lock().unwrap().foreground_pid = pid;
        }

        fn set_idle(&self, secs: u64) {
            self.state.lock().unwrap().idle_seconds = secs;
        }

        fn set_children(&self, pids: Vec<u32>) {
            self.state.lock().unwrap().children = pids;
        }

        fn set_supports_foreground(&self, supported: bool) {
            self.state.lock().unwrap().supports_foreground = supported;
        }
    }

    impl WindowFocusProbe for MockFocusProbe {
        fn foreground_pid(&self) -> Option<u32> {
            self.state.lock().unwrap().foreground_pid
        }

        fn idle_seconds(&self) -> u64 {
            self.state.lock().unwrap().idle_seconds
        }

        fn child_pids_in_dir(&self, _root_pids: &[u32], _install_dir: Option<&Path>) -> Vec<u32> {
            self.state.lock().unwrap().children.clone()
        }

        fn supports_foreground_tracking(&self) -> bool {
            self.state.lock().unwrap().supports_foreground
        }
    }

    #[test]
    fn backgrounded_game_does_not_inflate_active_focus_seconds() {
        let mut tracker = FocusSessionTracker::new(100, None).with_track_wall_as_active(false);
        let probe = MockFocusProbe::new(Some(100), 0);

        tracker.sample_tick(&probe, 60);
        // 用户切屏到浏览器（PID 999）
        probe.set_foreground(Some(999));
        tracker.sample_tick(&probe, 180);
        // 切回游戏
        probe.set_foreground(Some(100));
        tracker.sample_tick(&probe, 40);

        assert_eq!(
            tracker.metrics(),
            SessionTimingMetrics {
                wall_seconds: 280,
                active_focus_seconds: 100,
                idle_paused_seconds: 0,
            }
        );
    }

    #[test]
    fn idle_at_or_above_threshold_pauses_active_timer() {
        let mut tracker = FocusSessionTracker::new(200, None)
            .with_track_wall_as_active(false)
            .with_idle_threshold(300);
        let probe = MockFocusProbe::new(Some(200), 299);

        tracker.sample_tick(&probe, 10);
        probe.set_idle(300);
        tracker.sample_tick(&probe, 120);
        probe.set_idle(450);
        tracker.sample_tick(&probe, 60);
        // 用户恢复操作
        probe.set_idle(0);
        tracker.sample_tick(&probe, 30);

        assert_eq!(
            tracker.metrics(),
            SessionTimingMetrics {
                wall_seconds: 220,
                active_focus_seconds: 40,
                idle_paused_seconds: 180,
            }
        );
    }

    #[test]
    fn launcher_handoff_tracks_child_pid_in_same_install_dir() {
        let install_dir = PathBuf::from(r"D:\Games\WhiteAlbum");
        let mut tracker = FocusSessionTracker::new(500, Some(install_dir.clone()))
            .with_track_wall_as_active(false);
        let probe = MockFocusProbe::new(Some(500), 0);

        // 第 1 tick：Launcher(500) 在前台并派生 Game_x64(501)
        let snapshot = [
            (
                500,
                Some(10),
                Some(Path::new(r"D:\Games\WhiteAlbum\Launcher.exe")),
            ),
            (
                501,
                Some(500),
                Some(Path::new(r"D:\Games\WhiteAlbum\Game_x64.exe")),
            ),
            (
                502,
                Some(501),
                Some(Path::new(r"D:\Games\WhiteAlbum\helper.exe")),
            ),
            (
                600,
                Some(10),
                Some(Path::new(r"D:\Games\WhiteAlbum2\Other.exe")),
            ),
        ];
        let discovered = expand_matching_pids(&snapshot, &[500], Some(&install_dir), 9999);
        assert_eq!(discovered, vec![501, 502]);

        probe.set_children(discovered);
        tracker.sample_tick(&probe, 15);
        // Launcher(500) 退出，Game_x64(501) 成为前台窗口，probe 不再返回子进程
        probe.set_children(Vec::new());
        probe.set_foreground(Some(501));
        tracker.sample_tick(&probe, 90);

        assert!(tracker.tracked_pids().contains(&501));
        assert!(tracker.tracked_pids().contains(&502));
        assert_eq!(
            tracker.metrics(),
            SessionTimingMetrics {
                wall_seconds: 105,
                active_focus_seconds: 105,
                idle_paused_seconds: 0,
            }
        );
    }

    #[test]
    fn unsupported_foreground_tracking_falls_back_to_wall_seconds() {
        let mut tracker = FocusSessionTracker::new(300, None).with_track_wall_as_active(false);
        let probe = MockFocusProbe::new(None, 999);
        probe.set_supports_foreground(false);

        tracker.sample_tick(&probe, 75);
        tracker.sample_tick(&probe, 25);

        assert_eq!(
            tracker.metrics(),
            SessionTimingMetrics {
                wall_seconds: 100,
                active_focus_seconds: 100,
                idle_paused_seconds: 0,
            }
        );
    }

    #[test]
    fn tick_wraparound_computes_exact_idle_seconds() {
        let five_secs_before_wrap = u32::MAX - 4_999;
        let ten_secs_after_wrap = (u64::from(u32::MAX)) + 1 + 10_000;
        assert_eq!(
            idle_seconds_from_ticks(ten_secs_after_wrap, five_secs_before_wrap),
            15
        );

        let no_wrap_now = 420_000u64;
        let no_wrap_last = 120_000u32;
        assert_eq!(idle_seconds_from_ticks(no_wrap_now, no_wrap_last), 300);
        assert_eq!(idle_seconds_from_ticks(10_000, 10_000), 0);
    }

    #[test]
    fn path_prefix_matching_does_not_confuse_sibling_directories() {
        let install_dir = Path::new(r"D:\Games\Sub");
        assert!(path_is_inside_dir(
            Path::new(r"D:\Games\Sub\bin\game.exe"),
            install_dir
        ));
        if cfg!(windows) {
            assert!(path_is_inside_dir(
                Path::new(r"d:\games\sub\GAME.EXE"),
                install_dir
            ));
        }
        assert!(!path_is_inside_dir(
            Path::new(r"D:\Games\Sub2\game.exe"),
            install_dir
        ));
    }
}
