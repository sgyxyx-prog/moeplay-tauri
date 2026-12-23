// 萌游 MoeGame · 前台焦点与空闲感知游玩计时（GalgameManager 风格）
//
// 纯状态机与 `WindowFocusProbe` 接口已提取到 `moeplay_core::focus_tracker`；
// 本模块保留 Win32 API / `sysinfo` 平台探测实现并重导出核心符号。

pub use moeplay_core::focus_tracker::{
    expand_matching_pids, idle_seconds_from_ticks, path_is_inside_dir, FocusSessionTracker,
    SessionTimingMetrics, WindowFocusProbe, DEFAULT_FOCUS_SAMPLE_INTERVAL_SECS,
    DEFAULT_IDLE_THRESHOLD_SECS,
};

#[cfg(windows)]
use std::path::Path;

#[cfg(windows)]
mod win_ffi {
    use core::ffi::c_void;

    #[repr(C)]
    pub(crate) struct LastInputInfo {
        pub(crate) cb_size: u32,
        pub(crate) dw_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub(crate) fn GetForegroundWindow() -> *mut c_void;
        pub(crate) fn GetWindowThreadProcessId(hwnd: *mut c_void, process_id: *mut u32) -> u32;
        pub(crate) fn GetLastInputInfo(last_input_info: *mut LastInputInfo) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub(crate) fn GetTickCount64() -> u64;
    }
}

/// 真实系统焦点探测器：Windows 上使用 Win32 API + `sysinfo`，其余平台优雅回退。
pub struct SystemWindowFocusProbe {
    #[cfg(windows)]
    system: std::sync::Mutex<sysinfo::System>,
}

impl SystemWindowFocusProbe {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            system: std::sync::Mutex::new(sysinfo::System::new()),
        }
    }
}

impl Default for SystemWindowFocusProbe {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl WindowFocusProbe for SystemWindowFocusProbe {
    fn foreground_pid(&self) -> Option<u32> {
        unsafe {
            let hwnd = win_ffi::GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid: u32 = 0;
            win_ffi::GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                None
            } else {
                Some(pid)
            }
        }
    }

    fn idle_seconds(&self) -> u64 {
        unsafe {
            let mut info = win_ffi::LastInputInfo {
                cb_size: std::mem::size_of::<win_ffi::LastInputInfo>() as u32,
                dw_time: 0,
            };
            if win_ffi::GetLastInputInfo(&mut info) == 0 {
                return 0;
            }
            let now_ms = win_ffi::GetTickCount64();
            idle_seconds_from_ticks(now_ms, info.dw_time)
        }
    }

    fn child_pids_in_dir(&self, root_pids: &[u32], install_dir: Option<&Path>) -> Vec<u32> {
        let mut guard = match self.system.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::OnlyIfNotSet),
        );

        let snapshot: Vec<(u32, Option<u32>, Option<&Path>)> = guard
            .processes()
            .iter()
            .map(|(pid, process)| {
                (
                    pid.as_u32(),
                    process.parent().map(|parent| parent.as_u32()),
                    process.exe(),
                )
            })
            .collect();

        expand_matching_pids(&snapshot, root_pids, install_dir, std::process::id())
    }

    fn supports_foreground_tracking(&self) -> bool {
        true
    }
}

#[cfg(not(windows))]
impl WindowFocusProbe for SystemWindowFocusProbe {
    fn foreground_pid(&self) -> Option<u32> {
        None
    }

    fn idle_seconds(&self) -> u64 {
        0
    }

    fn child_pids_in_dir(
        &self,
        _root_pids: &[u32],
        _install_dir: Option<&std::path::Path>,
    ) -> Vec<u32> {
        Vec::new()
    }

    fn supports_foreground_tracking(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_probe_reports_platform_support_and_reexports_tracker() {
        let probe = SystemWindowFocusProbe::new();
        assert_eq!(probe.supports_foreground_tracking(), cfg!(windows));

        let tracker = FocusSessionTracker::new(42, None);
        assert!(tracker.tracked_pids().contains(&42));
        assert_eq!(tracker.metrics(), SessionTimingMetrics::default());
    }
}
