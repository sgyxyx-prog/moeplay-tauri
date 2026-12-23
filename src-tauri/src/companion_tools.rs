// 萌游 MoeGame · 游戏伴生工具检测、配置持久化与启动编排
//
// 支持按游戏配置并按需编排：
// - 转区工具：Locale Emulator (`LEProc.exe`) / NTLEAS (`ntleas.exe` / `ntleasWin.exe`)
// - 画面超分：Magpie (`Magpie.exe`)
// - 实时翻译：LunaTranslator (`LunaTranslator.exe` / `LunaTranslator_x64.exe`)
//
// 持久化策略：独立保存在 `<app_data_dir>/companion_profiles.json`，
// 采用临时文件 + rename 的原子写入方式，不改动核心数据库 schema。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PROFILES_FILE_NAME: &str = "companion_profiles.json";

/// 单个游戏的转区启动策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocaleLaunchMode {
    #[default]
    AutoDetect,
    ForceJpLe,
    ForceNtleas,
    Direct,
}

/// 单个游戏的伴生工具与启动参数配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GameCompanionProfile {
    pub locale_mode: LocaleLaunchMode,
    pub magpie_enabled: bool,
    pub magpie_profile: Option<String>,
    pub luna_translator_enabled: bool,
    pub pre_launch_args: Vec<String>,
    pub close_companions_on_exit: bool,
}

/// 本机探测到的伴生工具可执行文件路径
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DetectedCompanionTools {
    pub locale_emulator: Option<String>,
    pub ntleas: Option<String>,
    pub magpie: Option<String>,
    pub luna_translator: Option<String>,
}

/// 可注入测试的伴生工具搜索根目录集合
#[derive(Debug, Clone, Default)]
pub struct CompanionSearchRoots {
    pub locale_emulator_dirs: Vec<PathBuf>,
    pub ntleas_dirs: Vec<PathBuf>,
    pub magpie_dirs: Vec<PathBuf>,
    pub luna_translator_dirs: Vec<PathBuf>,
}

/// 启动计划解析后的实际区域运行器
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionLocaleRunner {
    LocaleEmulator,
    Ntleas,
    Direct,
}

/// 需要随游戏拉起的伴生进程描述
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionProcessSpec {
    pub name: String,
    pub executable: String,
    pub args: Vec<String>,
}

/// `build_companion_launch_plan` 生成的确定性启动计划
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionLaunchPlan {
    pub locale_runner: CompanionLocaleRunner,
    pub locale_tool_path: Option<String>,
    pub pre_launch_args: Vec<String>,
    pub companions: Vec<CompanionProcessSpec>,
    pub close_companions_on_exit: bool,
    pub notes: Vec<String>,
}

/// 规范化配置（去除空白参数与空 Magpie Profile 字符串）
pub fn normalize_profile(profile: &GameCompanionProfile) -> GameCompanionProfile {
    let magpie_profile = profile
        .magpie_profile
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let pre_launch_args = profile
        .pre_launch_args
        .iter()
        .map(|arg| arg.trim())
        .filter(|arg| !arg.is_empty())
        .map(ToOwned::to_owned)
        .collect();

    GameCompanionProfile {
        locale_mode: profile.locale_mode,
        magpie_enabled: profile.magpie_enabled,
        magpie_profile,
        luna_translator_enabled: profile.luna_translator_enabled,
        pre_launch_args,
        close_companions_on_exit: profile.close_companions_on_exit,
    }
}

pub fn profiles_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(PROFILES_FILE_NAME)
}

/// 读取全部游戏的伴生工具配置；文件不存在时返回空映射，JSON 损坏时返回可读错误。
pub fn load_all_profiles(
    app_data_dir: &Path,
) -> Result<BTreeMap<String, GameCompanionProfile>, String> {
    let path = profiles_file_path(app_data_dir);
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取伴生工具配置失败 ({}): {e}", path.display()))?;
    serde_json::from_str::<BTreeMap<String, GameCompanionProfile>>(&raw)
        .map_err(|e| format!("解析伴生工具配置失败 ({}): {e}", path.display()))
}

/// 读取指定游戏的伴生工具配置；未保存过时返回默认配置。
pub fn load_game_profile(
    app_data_dir: &Path,
    game_id: &str,
) -> Result<GameCompanionProfile, String> {
    let id = game_id.trim();
    if id.is_empty() {
        return Err("游戏 ID 不能为空".to_string());
    }
    let map = load_all_profiles(app_data_dir)?;
    Ok(map.get(id).cloned().unwrap_or_default())
}

/// 原子写入指定游戏的伴生工具配置（先写临时文件并 sync，再 rename 覆盖）。
pub fn save_game_profile(
    app_data_dir: &Path,
    game_id: &str,
    profile: &GameCompanionProfile,
) -> Result<GameCompanionProfile, String> {
    let id = game_id.trim();
    if id.is_empty() {
        return Err("游戏 ID 不能为空".to_string());
    }
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("创建配置目录失败 ({}): {e}", app_data_dir.display()))?;

    let mut map = load_all_profiles(app_data_dir)?;
    let normalized = normalize_profile(profile);
    map.insert(id.to_string(), normalized.clone());

    let serialized =
        serde_json::to_string_pretty(&map).map_err(|e| format!("序列化伴生工具配置失败: {e}"))?;

    let target = profiles_file_path(app_data_dir);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = app_data_dir.join(format!(
        "{PROFILES_FILE_NAME}.tmp-{}-{nanos}",
        std::process::id()
    ));

    let write_result = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(serialized.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("写入伴生工具临时配置失败: {e}"));
    }

    if let Err(e) = std::fs::rename(&temp, &target) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("保存伴生工具配置失败 ({}): {e}", target.display()));
    }

    Ok(normalized)
}

fn find_executable_in_roots(roots: &[PathBuf], file_names: &[&str]) -> Option<String> {
    for root in roots {
        if root.is_file() {
            if let Some(name) = root.file_name().and_then(|n| n.to_str()) {
                if file_names
                    .iter()
                    .any(|candidate| name.eq_ignore_ascii_case(candidate))
                {
                    return Some(root.to_string_lossy().into_owned());
                }
            }
            continue;
        }
        if !root.is_dir() {
            continue;
        }
        for candidate in file_names {
            let direct = root.join(candidate);
            if direct.is_file() {
                return Some(direct.to_string_lossy().into_owned());
            }
        }
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if file_names
                        .iter()
                        .any(|candidate| name.eq_ignore_ascii_case(candidate))
                    {
                        return Some(path.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    None
}

/// 在指定候选目录中扫描伴生工具可执行文件（纯文件系统扫描，便于单测）。
pub fn detect_companion_tools_with_paths(
    candidates: &CompanionSearchRoots,
) -> DetectedCompanionTools {
    DetectedCompanionTools {
        locale_emulator: find_executable_in_roots(
            &candidates.locale_emulator_dirs,
            &["LEProc.exe"],
        ),
        ntleas: find_executable_in_roots(&candidates.ntleas_dirs, &["ntleas.exe", "ntleasWin.exe"]),
        magpie: find_executable_in_roots(&candidates.magpie_dirs, &["Magpie.exe"]),
        luna_translator: find_executable_in_roots(
            &candidates.luna_translator_dirs,
            &["LunaTranslator.exe", "LunaTranslator_x64.exe"],
        ),
    }
}

/// 探测本机安装的伴生工具；非 Windows 平台返回全 `None`。
pub fn detect_companion_tools() -> DetectedCompanionTools {
    #[cfg(windows)]
    {
        let roots = collect_windows_search_roots();
        detect_companion_tools_with_paths(&roots)
    }
    #[cfg(not(windows))]
    {
        DetectedCompanionTools::default()
    }
}

#[cfg(windows)]
fn collect_windows_search_roots() -> CompanionSearchRoots {
    let mut roots = CompanionSearchRoots {
        locale_emulator_dirs: vec![
            PathBuf::from(r"C:\Program Files\Locale Emulator"),
            PathBuf::from(r"C:\Program Files (x86)\Locale Emulator"),
            PathBuf::from(r"C:\Locale Emulator"),
            PathBuf::from(r"D:\Tools\Locale Emulator"),
        ],
        ntleas_dirs: vec![
            PathBuf::from(r"C:\Program Files\NTLEAS"),
            PathBuf::from(r"C:\Program Files (x86)\NTLEAS"),
            PathBuf::from(r"C:\NTLEAS"),
            PathBuf::from(r"D:\Tools\NTLEAS"),
        ],
        magpie_dirs: vec![
            PathBuf::from(r"C:\Program Files\Magpie"),
            PathBuf::from(r"C:\Program Files (x86)\Magpie"),
            PathBuf::from(r"C:\Magpie"),
            PathBuf::from(r"D:\Tools\Magpie"),
        ],
        luna_translator_dirs: vec![
            PathBuf::from(r"C:\Program Files\LunaTranslator"),
            PathBuf::from(r"C:\Program Files (x86)\LunaTranslator"),
            PathBuf::from(r"C:\LunaTranslator"),
            PathBuf::from(r"D:\Tools\LunaTranslator"),
        ],
    };

    for env_key in ["LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
        if let Some(base) = std::env::var_os(env_key).map(PathBuf::from) {
            let bases = [
                base.clone(),
                base.join("Programs"),
                base.join("Tools"),
                base.join("Desktop"),
            ];
            for prefix in bases {
                roots
                    .locale_emulator_dirs
                    .push(prefix.join("Locale Emulator"));
                roots.ntleas_dirs.push(prefix.join("NTLEAS"));
                roots.magpie_dirs.push(prefix.join("Magpie"));
                roots
                    .luna_translator_dirs
                    .push(prefix.join("LunaTranslator"));
            }
        }
    }

    append_registry_search_roots(&mut roots);
    roots
}

#[cfg(windows)]
fn append_registry_search_roots(roots: &mut CompanionSearchRoots) {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let app_paths = [
        ("LEProc.exe", "le"),
        ("ntleas.exe", "ntleas"),
        ("ntleasWin.exe", "ntleas"),
        ("Magpie.exe", "magpie"),
        ("LunaTranslator.exe", "luna"),
        ("LunaTranslator_x64.exe", "luna"),
    ];

    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let root_key = RegKey::predef(hive);
        for (exe, target) in app_paths {
            let subkey = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
            if let Ok(key) = root_key.open_subkey_with_flags(&subkey, KEY_READ) {
                if let Ok(value) = key.get_value::<String, _>("") {
                    let cleaned = value.trim().trim_matches('"');
                    if !cleaned.is_empty() {
                        push_root_for_target(roots, target, PathBuf::from(cleaned));
                    }
                }
            }
        }

        for uninstall_path in [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ] {
            let Ok(uninstall) = root_key.open_subkey_with_flags(uninstall_path, KEY_READ) else {
                continue;
            };
            for sub_name in uninstall.enum_keys().flatten() {
                let Ok(entry) = uninstall.open_subkey_with_flags(&sub_name, KEY_READ) else {
                    continue;
                };
                let display_name = entry
                    .get_value::<String, _>("DisplayName")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let target = if display_name.contains("locale emulator") {
                    Some("le")
                } else if display_name.contains("ntleas") {
                    Some("ntleas")
                } else if display_name.contains("magpie") {
                    Some("magpie")
                } else if display_name.contains("lunatranslator") {
                    Some("luna")
                } else {
                    None
                };
                let Some(target) = target else {
                    continue;
                };
                if let Ok(loc) = entry.get_value::<String, _>("InstallLocation") {
                    let cleaned = loc.trim().trim_matches('"');
                    if !cleaned.is_empty() {
                        push_root_for_target(roots, target, PathBuf::from(cleaned));
                    }
                }
                if let Ok(icon) = entry.get_value::<String, _>("DisplayIcon") {
                    let cleaned = icon
                        .trim()
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"');
                    if !cleaned.is_empty() {
                        let p = PathBuf::from(cleaned);
                        if let Some(parent) = p.parent() {
                            push_root_for_target(roots, target, parent.to_path_buf());
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
fn push_root_for_target(roots: &mut CompanionSearchRoots, target: &str, path: PathBuf) {
    match target {
        "le" => roots.locale_emulator_dirs.push(path),
        "ntleas" => roots.ntleas_dirs.push(path),
        "magpie" => roots.magpie_dirs.push(path),
        "luna" => roots.luna_translator_dirs.push(path),
        _ => {}
    }
}

/// 根据游戏标题与引擎信息判断是否大概率为日区游戏。
///
/// 仅检查平假名/片假名以避免将中文汉字误判为日文。
pub fn is_likely_japanese_game(
    name: &str,
    original_name: Option<&str>,
    engine_needs_jp: bool,
) -> bool {
    if engine_needs_jp {
        return true;
    }
    contains_japanese_kana(name) || original_name.is_some_and(contains_japanese_kana)
}

fn contains_japanese_kana(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}'))
}

/// 基于配置、本机探测结果和日区启发式生成确定性启动计划（纯函数，无 IO）。
pub fn build_companion_launch_plan(
    profile: &GameCompanionProfile,
    detected: &DetectedCompanionTools,
    is_likely_jp: bool,
) -> CompanionLaunchPlan {
    let normalized = normalize_profile(profile);
    let mut notes = Vec::new();

    let (locale_runner, locale_tool_path) = match normalized.locale_mode {
        LocaleLaunchMode::Direct => (CompanionLocaleRunner::Direct, None),
        LocaleLaunchMode::AutoDetect => {
            if !is_likely_jp {
                (CompanionLocaleRunner::Direct, None)
            } else if let Some(le) = detected.locale_emulator.clone() {
                (CompanionLocaleRunner::LocaleEmulator, Some(le))
            } else if let Some(nt) = detected.ntleas.clone() {
                notes.push("未检测到 Locale Emulator，已自动回退至 NTLEAS".to_string());
                (CompanionLocaleRunner::Ntleas, Some(nt))
            } else {
                notes.push(
                    "检测到可能是日区游戏，但未安装 Locale Emulator 或 NTLEAS，已回退至直接启动"
                        .to_string(),
                );
                (CompanionLocaleRunner::Direct, None)
            }
        }
        LocaleLaunchMode::ForceJpLe => {
            if let Some(le) = detected.locale_emulator.clone() {
                (CompanionLocaleRunner::LocaleEmulator, Some(le))
            } else if let Some(nt) = detected.ntleas.clone() {
                notes.push("未检测到 Locale Emulator，已降级使用 NTLEAS".to_string());
                (CompanionLocaleRunner::Ntleas, Some(nt))
            } else {
                notes.push("未检测到 Locale Emulator 或 NTLEAS，已降级为直接启动".to_string());
                (CompanionLocaleRunner::Direct, None)
            }
        }
        LocaleLaunchMode::ForceNtleas => {
            if let Some(nt) = detected.ntleas.clone() {
                (CompanionLocaleRunner::Ntleas, Some(nt))
            } else if let Some(le) = detected.locale_emulator.clone() {
                notes.push("未检测到 NTLEAS，已降级使用 Locale Emulator".to_string());
                (CompanionLocaleRunner::LocaleEmulator, Some(le))
            } else {
                notes.push("未检测到 NTLEAS 或 Locale Emulator，已降级为直接启动".to_string());
                (CompanionLocaleRunner::Direct, None)
            }
        }
    };

    let mut companions = Vec::new();

    if normalized.magpie_enabled {
        if let Some(executable) = detected.magpie.clone() {
            let mut args = Vec::new();
            if let Some(profile_name) = normalized.magpie_profile.clone() {
                args.push("--profile".to_string());
                args.push(profile_name);
            }
            companions.push(CompanionProcessSpec {
                name: "Magpie".to_string(),
                executable,
                args,
            });
        } else {
            notes.push("未检测到 Magpie，已跳过超分工具启动".to_string());
        }
    }

    if normalized.luna_translator_enabled {
        if let Some(executable) = detected.luna_translator.clone() {
            companions.push(CompanionProcessSpec {
                name: "LunaTranslator".to_string(),
                executable,
                args: Vec::new(),
            });
        } else {
            notes.push("未检测到 LunaTranslator，已跳过翻译工具启动".to_string());
        }
    }

    CompanionLaunchPlan {
        locale_runner,
        locale_tool_path,
        pre_launch_args: normalized.pre_launch_args,
        companions,
        close_companions_on_exit: normalized.close_companions_on_exit,
        notes,
    }
}

/// 按启动计划拉起可选的伴生工具进程。失败仅记日志，绝不阻塞游戏启动。
pub fn spawn_companion_tools(plan: &CompanionLaunchPlan) -> Vec<std::process::Child> {
    #[cfg(windows)]
    {
        let mut children = Vec::new();
        for spec in &plan.companions {
            let path = Path::new(&spec.executable);
            if !path.is_file() {
                tracing::warn!(
                    tool = %spec.name,
                    path = %spec.executable,
                    "Companion tool executable missing; skipping"
                );
                continue;
            }
            let mut cmd = std::process::Command::new(path);
            cmd.args(&spec.args);
            if let Some(parent) = path.parent() {
                cmd.current_dir(parent);
            }
            match cmd.spawn() {
                Ok(child) => {
                    tracing::info!(
                        tool = %spec.name,
                        pid = child.id(),
                        "Companion tool spawned"
                    );
                    children.push(child);
                }
                Err(e) => {
                    tracing::warn!(
                        tool = %spec.name,
                        path = %spec.executable,
                        error = %e,
                        "Failed to spawn companion tool; continuing game launch"
                    );
                }
            }
        }
        children
    }
    #[cfg(not(windows))]
    {
        let _ = plan;
        Vec::new()
    }
}

/// 立即终止随本次启动拉起的伴生工具进程（启动回滚与退出清理共用）。
pub fn terminate_spawned_companions(companions: Vec<std::process::Child>) {
    terminate_spawned_companions_with_context(companions, None, "launch rollback");
}

fn terminate_spawned_companions_with_context(
    companions: Vec<std::process::Child>,
    game_pid: Option<u32>,
    reason: &str,
) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::time::Duration;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        for mut child in companions {
            let cpid = child.id();
            if matches!(child.try_wait(), Ok(Some(_))) {
                continue;
            }
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &cpid.to_string(), "/T"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            for _ in 0..16 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !matches!(child.try_wait(), Ok(Some(_))) {
                let _ = child.kill();
                let _ = child.wait();
            }
            tracing::info!(
                companion_pid = cpid,
                game_pid = ?game_pid,
                reason,
                "Companion tool closed"
            );
        }
    }
    #[cfg(not(windows))]
    {
        for mut child in companions {
            let cpid = child.id();
            if matches!(child.try_wait(), Ok(Some(_))) {
                continue;
            }
            let _ = child.kill();
            let _ = child.wait();
            tracing::info!(
                companion_pid = cpid,
                game_pid = ?game_pid,
                reason,
                "Companion tool closed"
            );
        }
    }
}

/// 在游戏退出后优雅关闭随本次启动拉起的伴生工具进程。
pub fn spawn_companion_exit_cleanup(game_pid: u32, companions: Vec<std::process::Child>) {
    #[cfg(windows)]
    {
        if companions.is_empty() {
            return;
        }
        std::thread::spawn(move || {
            use std::time::Duration;
            use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};

            let pid = Pid::from_u32(game_pid);
            let mut system = System::new_with_specifics(
                RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
            );

            // 持续监测游戏主进程，退出后尝试温和关闭伴生工具，再兜底 terminate。
            loop {
                std::thread::sleep(Duration::from_secs(2));
                system.refresh_processes_specifics(
                    sysinfo::ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing(),
                );
                if system.process(pid).is_none() {
                    break;
                }
            }

            terminate_spawned_companions_with_context(companions, Some(game_pid), "game exit");
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (game_pid, companions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn profile_round_trip_defaults_and_corrupt_json_error() {
        let dir = TempDir::new().unwrap();

        // Missing file -> default profile
        let missing = load_game_profile(dir.path(), "game-1").unwrap();
        assert_eq!(missing, GameCompanionProfile::default());
        assert_eq!(missing.locale_mode, LocaleLaunchMode::AutoDetect);
        assert!(!missing.magpie_enabled);
        assert!(!missing.luna_translator_enabled);

        // Save and reload with normalization
        let input = GameCompanionProfile {
            locale_mode: LocaleLaunchMode::ForceJpLe,
            magpie_enabled: true,
            magpie_profile: Some("  Anime4K  ".to_string()),
            luna_translator_enabled: true,
            pre_launch_args: vec![
                " -windowed ".to_string(),
                "   ".to_string(),
                "-skip".to_string(),
            ],
            close_companions_on_exit: true,
        };
        let saved = save_game_profile(dir.path(), "game-1", &input).unwrap();
        assert_eq!(saved.magpie_profile.as_deref(), Some("Anime4K"));
        assert_eq!(saved.pre_launch_args, vec!["-windowed", "-skip"]);

        let loaded = load_game_profile(dir.path(), "game-1").unwrap();
        assert_eq!(loaded, saved);

        // Corrupt JSON -> clear error
        std::fs::write(profiles_file_path(dir.path()), "{ broken json").unwrap();
        let err = load_game_profile(dir.path(), "game-1").unwrap_err();
        assert!(
            err.contains("解析伴生工具配置失败"),
            "unexpected err: {err}"
        );
    }

    #[test]
    fn detect_companion_tools_with_paths_finds_all_fixtures() {
        let root = TempDir::new().unwrap();
        let le_dir = root.path().join("le");
        let nt_dir = root.path().join("ntleas");
        let magpie_dir = root.path().join("magpie");
        let luna_dir = root.path().join("luna");
        for dir in [&le_dir, &nt_dir, &magpie_dir, &luna_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let le_exe = le_dir.join("LEProc.exe");
        let nt_exe = nt_dir.join("ntleas.exe");
        let magpie_exe = magpie_dir.join("Magpie.exe");
        let luna_exe = luna_dir.join("LunaTranslator.exe");
        for exe in [&le_exe, &nt_exe, &magpie_exe, &luna_exe] {
            std::fs::write(exe, b"exe").unwrap();
        }

        let detected = detect_companion_tools_with_paths(&CompanionSearchRoots {
            locale_emulator_dirs: vec![le_dir],
            ntleas_dirs: vec![nt_dir],
            magpie_dirs: vec![magpie_dir],
            luna_translator_dirs: vec![luna_dir],
        });

        assert_eq!(
            detected.locale_emulator.as_deref(),
            Some(le_exe.to_string_lossy().as_ref())
        );
        assert_eq!(
            detected.ntleas.as_deref(),
            Some(nt_exe.to_string_lossy().as_ref())
        );
        assert_eq!(
            detected.magpie.as_deref(),
            Some(magpie_exe.to_string_lossy().as_ref())
        );
        assert_eq!(
            detected.luna_translator.as_deref(),
            Some(luna_exe.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn build_plan_handles_auto_detect_jp_vs_non_jp() {
        let detected = DetectedCompanionTools {
            locale_emulator: Some(r"C:\LE\LEProc.exe".to_string()),
            ntleas: Some(r"C:\NTLEAS\ntleas.exe".to_string()),
            magpie: None,
            luna_translator: None,
        };
        let profile = GameCompanionProfile::default();

        let jp_plan = build_companion_launch_plan(&profile, &detected, true);
        assert_eq!(jp_plan.locale_runner, CompanionLocaleRunner::LocaleEmulator);
        assert_eq!(
            jp_plan.locale_tool_path.as_deref(),
            Some(r"C:\LE\LEProc.exe")
        );

        let non_jp_plan = build_companion_launch_plan(&profile, &detected, false);
        assert_eq!(non_jp_plan.locale_runner, CompanionLocaleRunner::Direct);
        assert!(non_jp_plan.locale_tool_path.is_none());
    }

    #[test]
    fn build_plan_falls_back_gracefully_when_le_missing() {
        let only_ntleas = DetectedCompanionTools {
            locale_emulator: None,
            ntleas: Some(r"C:\NTLEAS\ntleas.exe".to_string()),
            magpie: None,
            luna_translator: None,
        };
        let force_le = GameCompanionProfile {
            locale_mode: LocaleLaunchMode::ForceJpLe,
            ..GameCompanionProfile::default()
        };
        let fallback_nt = build_companion_launch_plan(&force_le, &only_ntleas, true);
        assert_eq!(fallback_nt.locale_runner, CompanionLocaleRunner::Ntleas);
        assert!(fallback_nt.notes.iter().any(|n| n.contains("NTLEAS")));

        let none_installed = DetectedCompanionTools::default();
        let fallback_direct = build_companion_launch_plan(&force_le, &none_installed, true);
        assert_eq!(fallback_direct.locale_runner, CompanionLocaleRunner::Direct);
        assert!(fallback_direct.notes.iter().any(|n| n.contains("直接启动")));
    }

    #[test]
    fn build_plan_includes_magpie_profile_and_luna_translator() {
        let detected = DetectedCompanionTools {
            locale_emulator: None,
            ntleas: None,
            magpie: Some(r"C:\Magpie\Magpie.exe".to_string()),
            luna_translator: Some(r"C:\Luna\LunaTranslator.exe".to_string()),
        };
        let profile = GameCompanionProfile {
            locale_mode: LocaleLaunchMode::Direct,
            magpie_enabled: true,
            magpie_profile: Some("VN-FSR".to_string()),
            luna_translator_enabled: true,
            pre_launch_args: vec!["-dx11".to_string()],
            close_companions_on_exit: true,
        };

        let plan = build_companion_launch_plan(&profile, &detected, false);
        assert_eq!(plan.companions.len(), 2);
        assert_eq!(plan.companions[0].name, "Magpie");
        assert_eq!(plan.companions[0].args, vec!["--profile", "VN-FSR"]);
        assert_eq!(plan.companions[1].name, "LunaTranslator");
        assert!(plan.companions[1].args.is_empty());
        assert_eq!(plan.pre_launch_args, vec!["-dx11"]);
        assert!(plan.close_companions_on_exit);
        assert!(plan.notes.is_empty());
    }

    #[test]
    fn is_likely_japanese_game_checks_kana_not_kanji_only() {
        assert!(is_likely_japanese_game(
            "千恋＊万花",
            Some("千恋＊万花"),
            true
        ));
        assert!(is_likely_japanese_game("サノバウィッチ", None, false));
        assert!(!is_likely_japanese_game(
            "千恋万花",
            Some("千恋万花"),
            false
        ));
    }

    #[test]
    fn terminate_spawned_companions_handles_empty_and_kills_live_child() {
        terminate_spawned_companions(Vec::new());

        #[cfg(windows)]
        let child = {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"])
                .creation_flags(0x0800_0000)
                .spawn()
                .expect("spawn dummy companion")
        };
        #[cfg(not(windows))]
        let child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn dummy companion");

        let pid = child.id();
        terminate_spawned_companions(vec![child]);

        let mut system = sysinfo::System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[sysinfo::Pid::from_u32(pid)]),
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        assert!(system.process(sysinfo::Pid::from_u32(pid)).is_none());
    }
}
