// 萌游 MoeGame · 第三方 PC 游戏平台本地检测与扫描器
//
// 借鉴 Playnite / EqualGames game-scanner / SCSKiller / Starward / Lutris 的成熟本机探测方案：
// 全部采用只读注册表（winreg，零 PowerShell 弹窗）+ 本地清单/数据库解析，不依赖账号密码。
//
// 支持平台：
//   - WeGame（腾讯）：wegame:// 注册表 + WeGameApps/rail_apps/rail_game_identify.json + Tencent\WeGame\Apps + 常见腾讯网游注册表
//   - HoYoPlay（米哈游）：HKCU\Software\miHoYo\HYP\* + Cognosphere\HYP\*（原神 / 星铁 / 绝区零 / 崩坏3 直启）
//   - Kuro（库洛游戏）：%APPDATA%\KRLauncher\*\*\kr_starter_game.json + Uninstall（鸣潮 / 战双直启）
//   - GOG Galaxy：HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\*（过滤 DLC，支持 Galaxy 或 DRM-free 直启）
//   - Ubisoft Connect：Ubisoft\Launcher\Installs\* + Uplay Install <id> 名称解析 + uplay://launch/<id>/0
//   - EA App / Origin：Origin Games + EA Desktop user_*.ini + __Installer/installerdata.xml + origin2://
//   - Battle.net（战网）：%ProgramData%\Battle.net\Agent\product.db（Protobuf）+ Blizzard Uninstall 注册表 + battlenet://
//   - Xbox / PC Game Pass：.GamingRoot + MicrosoftGame.config + AppModel PFN + xbox-app://<PFN>!<AppId>
//   - Riot Client（拳头）：RiotClientInstalls.json + Metadata\*\*.product_settings.yaml + riotclient://

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// ============================================================================
// 公共数据结构
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedPlatformInfo {
    pub source: String,
    pub display_name: String,
    pub group: String,
    pub detected: bool,
    pub install_path: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone)]
pub struct ScannedPlatformGame {
    pub source: String,
    pub library_id: String,
    pub name: String,
    pub install_dir: Option<PathBuf>,
    /// 平台协议 URI（如 wegame://launch/2002122）或直启可执行文件路径（如 YuanShen.exe）。
    pub launch_target: String,
    pub cover_url: Option<String>,
    pub icon_url: Option<String>,
    pub store_url: Option<String>,
}

// ============================================================================
// 平台元信息与本机状态汇总
// ============================================================================

pub fn all_platform_statuses() -> Vec<DetectedPlatformInfo> {
    let steam = crate::integration::find_steam_install_path();
    let epic = crate::integration::epic_manifests_dir();
    let wegame = find_wegame_install_path().or_else(|| find_wegame_apps_dirs().into_iter().next());
    let hoyo = find_hoyoplay_root_hint();
    let kuro = find_kuro_root_hint();
    let gog = find_gog_galaxy_dir().or_else(find_gog_registry_hint);
    let xbox = find_xbox_gaming_roots().into_iter().next();
    let ubisoft = find_ubisoft_install_path();
    let ea = find_ea_install_path();
    let battlenet = find_battlenet_install_path()
        .or_else(|| battlenet_product_db_path().filter(|p| p.is_file()));
    let riot = find_riot_client_exe().or_else(|| riot_metadata_dir().filter(|p| p.is_dir()));

    vec![
        DetectedPlatformInfo {
            source: "steam".to_string(),
            display_name: "Steam".to_string(),
            group: "global".to_string(),
            detected: steam.is_some(),
            install_path: steam.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: steam
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到本机 Steam".to_string()),
        },
        DetectedPlatformInfo {
            source: "wegame".to_string(),
            display_name: "WeGame".to_string(),
            group: "china".to_string(),
            detected: wegame.is_some(),
            install_path: wegame.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: wegame
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 WeGame 客户端或 WeGameApps 目录".to_string()),
        },
        DetectedPlatformInfo {
            source: "epic".to_string(),
            display_name: "Epic Games".to_string(),
            group: "global".to_string(),
            detected: epic.is_some(),
            install_path: epic.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: epic
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 Epic Launcher 清单目录".to_string()),
        },
        DetectedPlatformInfo {
            source: "hoyoplay".to_string(),
            display_name: "HoYoPlay（米哈游）".to_string(),
            group: "china".to_string(),
            detected: hoyo.is_some(),
            install_path: hoyo.clone(),
            hint: hoyo
                .unwrap_or_else(|| "未检测到米哈游启动器（原神 / 星铁 / 绝区零）".to_string()),
        },
        DetectedPlatformInfo {
            source: "gog".to_string(),
            display_name: "GOG Galaxy".to_string(),
            group: "global".to_string(),
            detected: gog.is_some(),
            install_path: gog.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: gog
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 GOG Galaxy 或已安装 GOG 游戏".to_string()),
        },
        DetectedPlatformInfo {
            source: "xbox".to_string(),
            display_name: "Xbox / Game Pass".to_string(),
            group: "global".to_string(),
            detected: xbox.is_some(),
            install_path: xbox.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: xbox
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 XboxGames / .GamingRoot 目录".to_string()),
        },
        DetectedPlatformInfo {
            source: "ubisoft".to_string(),
            display_name: "Ubisoft Connect".to_string(),
            group: "global".to_string(),
            detected: ubisoft.is_some(),
            install_path: ubisoft.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: ubisoft
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 Ubisoft Connect 客户端".to_string()),
        },
        DetectedPlatformInfo {
            source: "ea".to_string(),
            display_name: "EA App / Origin".to_string(),
            group: "global".to_string(),
            detected: ea.is_some(),
            install_path: ea.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: ea
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到 EA App / Origin 客户端".to_string()),
        },
        DetectedPlatformInfo {
            source: "battlenet".to_string(),
            display_name: "Battle.net（战网）".to_string(),
            group: "global".to_string(),
            detected: battlenet.is_some(),
            install_path: battlenet.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: battlenet
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到战网客户端或 Agent 数据库".to_string()),
        },
        DetectedPlatformInfo {
            source: "riot".to_string(),
            display_name: "Riot Client".to_string(),
            group: "global".to_string(),
            detected: riot.is_some(),
            install_path: riot.as_ref().map(|p| p.to_string_lossy().to_string()),
            hint: riot
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "未检测到拳头客户端（LOL / 无畏契约国际服）".to_string()),
        },
        DetectedPlatformInfo {
            source: "kuro".to_string(),
            display_name: "库洛游戏（鸣潮/战双）".to_string(),
            group: "china".to_string(),
            detected: kuro.is_some(),
            install_path: kuro.clone(),
            hint: kuro.unwrap_or_else(|| "未检测到库洛游戏启动器或鸣潮/战双安装目录".to_string()),
        },
    ]
}

pub fn scan_third_party_platform(source: &str) -> Vec<ScannedPlatformGame> {
    match source {
        "wegame" => scan_wegame_games(),
        "hoyoplay" => scan_hoyoplay_games(),
        "kuro" => scan_kuro_games(),
        "gog" => scan_gog_games(),
        "ubisoft" => scan_ubisoft_games(),
        "ea" => scan_ea_games(),
        "battlenet" => scan_battlenet_games(),
        "xbox" => scan_xbox_games(),
        "riot" => scan_riot_games(),
        _ => Vec::new(),
    }
}

// ============================================================================
// 通用辅助函数
// ============================================================================

/// 从类似 `"E:\Program Files\WeGame\wegame.exe" "%1"` 或 `C:\foo\bar.exe,0` 提取可执行文件路径。
pub fn extract_executable_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or_default().trim()
    } else {
        // 去掉图标索引 `,0` 和命令行参数
        let before_comma = trimmed.split(',').next().unwrap_or(trimmed).trim();
        let lower = before_comma.to_ascii_lowercase();
        if let Some(pos) = lower.find(".exe") {
            &before_comma[..pos + 4]
        } else {
            before_comma
                .split_whitespace()
                .next()
                .unwrap_or(before_comma)
        }
    };
    let clean = candidate.trim().trim_matches('"');
    if clean.is_empty() {
        None
    } else {
        Some(PathBuf::from(clean))
    }
}

#[cfg(windows)]
fn windows_fixed_drives() -> Vec<PathBuf> {
    (b'C'..=b'Z')
        .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
        .filter(|root| root.exists())
        .collect()
}

#[cfg(not(windows))]
fn windows_fixed_drives() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(windows)]
fn read_reg_string(root: winreg::HKEY, subkey: &str, value_name: &str) -> Option<String> {
    use winreg::enums::KEY_READ;
    let hive = winreg::RegKey::predef(root);
    let key = hive.open_subkey_with_flags(subkey, KEY_READ).ok()?;
    let val = key.get_value::<String, _>(value_name).ok()?;
    let trimmed = val.trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(windows)]
#[derive(Debug, Clone)]
struct UninstallEntry {
    key_name: String,
    display_name: String,
    install_location: Option<String>,
    display_icon: Option<String>,
    publisher: Option<String>,
    uninstall_string: Option<String>,
}

#[cfg(windows)]
fn collect_uninstall_entries() -> Vec<UninstallEntry> {
    use winreg::enums::*;
    let hives: &[(winreg::HKEY, &str)] = &[
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];

    let mut out = Vec::new();
    for (root, path) in hives {
        let hive = winreg::RegKey::predef(*root);
        let Ok(parent) = hive.open_subkey_with_flags(path, KEY_READ) else {
            continue;
        };
        for sub_name in parent.enum_keys().flatten() {
            let Ok(sub) = parent.open_subkey_with_flags(&sub_name, KEY_READ) else {
                continue;
            };
            let display_name = sub
                .get_value::<String, _>("DisplayName")
                .unwrap_or_default()
                .trim()
                .to_string();
            let install_location = sub
                .get_value::<String, _>("InstallLocation")
                .or_else(|_| sub.get_value::<String, _>("InstallPath"))
                .ok()
                .map(|s| s.trim().trim_matches('"').to_string())
                .filter(|s| !s.is_empty());
            let display_icon = sub
                .get_value::<String, _>("DisplayIcon")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let publisher = sub
                .get_value::<String, _>("Publisher")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let uninstall_string = sub
                .get_value::<String, _>("UninstallString")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if !display_name.is_empty() || install_location.is_some() {
                out.push(UninstallEntry {
                    key_name: sub_name,
                    display_name,
                    install_location,
                    display_icon,
                    publisher,
                    uninstall_string,
                });
            }
        }
    }
    out
}

fn dir_basename(path: &Path) -> Option<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

// ============================================================================
// 1. WeGame（腾讯）
// ============================================================================

/// 发现本机 WeGame 客户端安装目录（供扫描与 tgp_daemon.exe /StartFor= 启动复用）。
pub fn find_wegame_install_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        // 1. 协议注册表：HKLM/HKCU\...\Classes\wegame\shell\open\command
        for (root, subkey) in &[
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Classes\wegame\shell\open\command",
            ),
            (
                HKEY_CURRENT_USER,
                r"Software\Classes\wegame\shell\open\command",
            ),
        ] {
            if let Some(cmd) = read_reg_string(*root, subkey, "") {
                if let Some(exe) = extract_executable_path(&cmd) {
                    if let Some(parent) = exe.parent() {
                        if parent.is_dir() {
                            return Some(parent.to_path_buf());
                        }
                    }
                }
            }
        }

        // 2. Uninstall 注册表
        for (root, subkey) in &[
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\WeGame",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WeGame",
            ),
        ] {
            if let Some(loc) = read_reg_string(*root, subkey, "InstallLocation") {
                let p = PathBuf::from(loc);
                if p.is_dir() {
                    return Some(p);
                }
            }
            if let Some(icon) = read_reg_string(*root, subkey, "DisplayIcon") {
                if let Some(exe) = extract_executable_path(&icon) {
                    if let Some(parent) = exe.parent() {
                        if parent.is_dir() {
                            return Some(parent.to_path_buf());
                        }
                    }
                }
            }
        }

        // 3. Tencent\WeGame 注册表
        for (root, subkey) in &[
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Tencent\WeGame"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\Tencent\WeGame"),
            (HKEY_CURRENT_USER, r"Software\Tencent\WeGame"),
        ] {
            for field in &["InstallPath", "Path", "InstallDir"] {
                if let Some(loc) = read_reg_string(*root, subkey, field) {
                    let p = PathBuf::from(loc);
                    if p.is_dir() {
                        return Some(p);
                    }
                }
            }
        }

        // 4. 常见盘符兜底
        for drive in windows_fixed_drives() {
            for rel in &[
                r"Program Files\WeGame",
                r"Program Files (x86)\WeGame",
                r"WeGame",
                r"Tencent\WeGame",
            ] {
                let dir = drive.join(rel);
                if dir.join("wegame.exe").is_file() || dir.join("tgp_daemon.exe").is_file() {
                    return Some(dir);
                }
            }
        }
    }
    None
}

pub fn find_wegame_apps_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    for drive in windows_fixed_drives() {
        let root = drive.join("WeGameApps");
        if root.is_dir() {
            let key = root.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                dirs.push(root);
            }
        }
    }

    if let Some(client_dir) = find_wegame_install_path() {
        if let Some(parent) = client_dir.parent() {
            let sibling = parent.join("WeGameApps");
            if sibling.is_dir() {
                let key = sibling.to_string_lossy().to_ascii_lowercase();
                if seen.insert(key) {
                    dirs.push(sibling);
                }
            }
        }
    }

    dirs
}

/// 从 `黑神话：悟空(2002122)` 拆出 `(干净标题, game_id)`。
pub fn parse_wegame_folder_name(folder: &str) -> (String, Option<String>) {
    let trimmed = folder.trim();
    if let Some(open) = trimmed.rfind('(') {
        if trimmed.ends_with(')') && open + 1 < trimmed.len() - 1 {
            let id = trimmed[open + 1..trimmed.len() - 1].trim();
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
                let name = trimmed[..open].trim();
                let clean_name = if name.is_empty() {
                    trimmed.to_string()
                } else {
                    name.to_string()
                };
                return (clean_name, Some(id.to_string()));
            }
        }
    }
    (trimmed.to_string(), None)
}

/// 解析 `rail_files/rail_game_identify.json` 中的 `game_id` 与可选 `game_name`。
pub fn parse_wegame_identify_json(content: &str) -> (Option<String>, Option<String>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(content) else {
        return (None, None);
    };
    let extract_id = |v: &serde_json::Value| -> Option<String> {
        if let Some(n) = v.as_u64() {
            return Some(n.to_string());
        }
        v.as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let game_id = val
        .get("game_id")
        .or_else(|| val.get("app_id"))
        .or_else(|| val.get("rail_game_id"))
        .and_then(extract_id);
    let game_name = val
        .get("game_name")
        .or_else(|| val.get("name"))
        .or_else(|| val.get("display_name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    (game_id, game_name)
}

/// 解析单个 WeGame `rail_apps/<Game>` 目录。
pub fn parse_wegame_rail_dir(dir: &Path) -> Option<ScannedPlatformGame> {
    if !dir.is_dir() {
        return None;
    }
    let folder = dir_basename(dir)?;
    let lower = folder.to_ascii_lowercase();
    if lower.starts_with("dependency_shared")
        || lower.contains("commonredist")
        || lower == "common_apps"
        || lower == "downloading"
        || lower == "rail_user_data"
        || lower == "rail_apps"
    {
        return None;
    }

    let (folder_title, folder_id) = parse_wegame_folder_name(&folder);
    let identify_path = dir.join("rail_files").join("rail_game_identify.json");
    let (json_id, json_name) = if identify_path.is_file() {
        std::fs::read_to_string(&identify_path)
            .ok()
            .map(|c| parse_wegame_identify_json(&c))
            .unwrap_or((None, None))
    } else {
        (None, None)
    };

    let game_id = json_id.or(folder_id)?;
    let name = json_name.unwrap_or(folder_title);
    if name.trim().is_empty() {
        return None;
    }

    // 尝试从 rail_files 目录查找本地图标或封面
    let cover_url = [
        "cover.jpg",
        "cover.png",
        "poster.jpg",
        "poster.png",
        "icon.png",
    ]
    .iter()
    .map(|f| dir.join("rail_files").join(f))
    .find(|p| p.is_file())
    .map(|p| p.to_string_lossy().to_string());

    Some(ScannedPlatformGame {
        source: "wegame".to_string(),
        library_id: game_id.clone(),
        name,
        install_dir: Some(dir.to_path_buf()),
        launch_target: format!("wegame://launch/{game_id}"),
        cover_url,
        icon_url: None,
        store_url: Some(format!("https://www.wegame.com.cn/store/{game_id}")),
    })
}

pub fn scan_wegame_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    // 1. 扫描所有盘符的 WeGameApps/rail_apps/* 以及 WeGameApps/* 下含 rail_files 的游戏目录
    for apps_root in find_wegame_apps_dirs() {
        let rail_apps = apps_root.join("rail_apps");
        if rail_apps.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&rail_apps) {
                for entry in entries.flatten() {
                    if let Some(game) = parse_wegame_rail_dir(&entry.path()) {
                        by_id.entry(game.library_id.clone()).or_insert(game);
                    }
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&apps_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir()
                    && p.join("rail_files")
                        .join("rail_game_identify.json")
                        .is_file()
                {
                    if let Some(game) = parse_wegame_rail_dir(&p) {
                        by_id.entry(game.library_id.clone()).or_insert(game);
                    }
                }
            }
        }
    }

    // 2. 扫描注册表 HKLM\SOFTWARE\WOW6432Node\Tencent\WeGame\Apps\*
    #[cfg(windows)]
    {
        use winreg::enums::*;
        for sub_root in &[
            r"SOFTWARE\WOW6432Node\Tencent\WeGame\Apps",
            r"SOFTWARE\Tencent\WeGame\Apps",
        ] {
            let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
            let Ok(apps_key) = hklm.open_subkey_with_flags(sub_root, KEY_READ) else {
                continue;
            };
            for sub_name in apps_key.enum_keys().flatten() {
                if sub_name.to_ascii_lowercase().contains("redist") {
                    continue;
                }
                let Ok(sub) = apps_key.open_subkey_with_flags(&sub_name, KEY_READ) else {
                    continue;
                };
                let install_dir = ["InstallPath", "install_path", "Path", "InstallDir"]
                    .iter()
                    .find_map(|k| sub.get_value::<String, _>(k).ok())
                    .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                    .filter(|p| p.is_dir());
                let Some(install_dir) = install_dir else {
                    continue;
                };
                let game_id = ["game_id", "app_id", "GameId", "AppId"]
                    .iter()
                    .find_map(|k| {
                        sub.get_value::<String, _>(k)
                            .ok()
                            .or_else(|| sub.get_value::<u32, _>(k).ok().map(|n| n.to_string()))
                    })
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| sub_name.clone());
                let name = ["GameName", "DisplayName", "name", "display_name"]
                    .iter()
                    .find_map(|k| sub.get_value::<String, _>(k).ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| dir_basename(&install_dir))
                    .unwrap_or_else(|| format!("WeGame {game_id}"));

                by_id.entry(game_id.clone()).or_insert(ScannedPlatformGame {
                    source: "wegame".to_string(),
                    library_id: game_id.clone(),
                    name,
                    install_dir: Some(install_dir),
                    launch_target: format!("wegame://launch/{game_id}"),
                    cover_url: None,
                    icon_url: None,
                    store_url: Some(format!("https://www.wegame.com.cn/store/{game_id}")),
                });
            }
        }

        // 3. 腾讯经典网游注册表（通过 WeGame / TGP 启动的主流国服网游）
        type RegProbe = (winreg::HKEY, &'static str, &'static str);
        struct KnownTencentTitle {
            game_id: &'static str,
            title: &'static str,
            probes: &'static [RegProbe],
        }
        const KNOWN_TENCENT_TITLES: &[KnownTencentTitle] = &[
            KnownTencentTitle {
                game_id: "26",
                title: "英雄联盟 (League of Legends)",
                probes: &[
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\LOL",
                        "InstallPath",
                    ),
                    (HKEY_CURRENT_USER, r"Software\Tencent\LOL", "InstallPath"),
                ],
            },
            KnownTencentTitle {
                game_id: "1",
                title: "地下城与勇士 (DNF)",
                probes: &[
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\DNF",
                        "Path",
                    ),
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\DNF",
                        "InstallPath",
                    ),
                    (HKEY_CURRENT_USER, r"Software\Tencent\DNF", "Path"),
                ],
            },
            KnownTencentTitle {
                game_id: "27",
                title: "穿越火线 (CrossFire)",
                probes: &[
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\CF",
                        "InstallPath",
                    ),
                    (HKEY_CURRENT_USER, r"Software\Tencent\CF", "InstallPath"),
                ],
            },
            KnownTencentTitle {
                game_id: "2001918",
                title: "无畏契约 (VALORANT 国服)",
                probes: &[
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\VALORANT",
                        "InstallPath",
                    ),
                    (
                        HKEY_CURRENT_USER,
                        r"Software\Tencent\VALORANT",
                        "InstallPath",
                    ),
                ],
            },
            KnownTencentTitle {
                game_id: "2002153",
                title: "三角洲行动 (Delta Force)",
                probes: &[
                    (
                        HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\WOW6432Node\Tencent\DeltaForce",
                        "InstallPath",
                    ),
                    (
                        HKEY_CURRENT_USER,
                        r"Software\Tencent\DeltaForce",
                        "InstallPath",
                    ),
                ],
            },
        ];

        for item in KNOWN_TENCENT_TITLES {
            if by_id.contains_key(item.game_id) {
                continue;
            }
            for (root, subkey, field) in item.probes {
                if let Some(dir_str) = read_reg_string(*root, subkey, field) {
                    let dir = PathBuf::from(&dir_str);
                    if dir.is_dir() {
                        by_id.insert(
                            item.game_id.to_string(),
                            ScannedPlatformGame {
                                source: "wegame".to_string(),
                                library_id: item.game_id.to_string(),
                                name: item.title.to_string(),
                                install_dir: Some(dir),
                                launch_target: format!("wegame://launch/{}", item.game_id),
                                cover_url: None,
                                icon_url: None,
                                store_url: Some(format!(
                                    "https://www.wegame.com.cn/store/{}",
                                    item.game_id
                                )),
                            },
                        );
                        break;
                    }
                }
            }
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 2. HoYoPlay（米哈游启动器：国服 miHoYo\HYP + 国际服 Cognosphere\HYP）
// ============================================================================

struct HoyoChannelSpec {
    channel: &'static str,
    title: &'static str,
    exe_names: &'static [&'static str],
    store_url: &'static str,
}

const HOYO_CHANNELS: &[HoyoChannelSpec] = &[
    HoyoChannelSpec {
        channel: "hk4e_cn",
        title: "原神",
        exe_names: &["YuanShen.exe", "GenshinImpact.exe"],
        store_url: "https://ys.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "hk4e_bilibili",
        title: "原神（B服）",
        exe_names: &["YuanShen.exe"],
        store_url: "https://ys.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "hk4e_global",
        title: "Genshin Impact",
        exe_names: &["GenshinImpact.exe", "YuanShen.exe"],
        store_url: "https://genshin.hoyoverse.com/",
    },
    HoyoChannelSpec {
        channel: "hkrpg_cn",
        title: "崩坏：星穹铁道",
        exe_names: &["StarRail.exe"],
        store_url: "https://sr.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "hkrpg_bilibili",
        title: "崩坏：星穹铁道（B服）",
        exe_names: &["StarRail.exe"],
        store_url: "https://sr.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "hkrpg_global",
        title: "Honkai: Star Rail",
        exe_names: &["StarRail.exe"],
        store_url: "https://hsr.hoyoverse.com/",
    },
    HoyoChannelSpec {
        channel: "nap_cn",
        title: "绝区零",
        exe_names: &["ZenlessZoneZero.exe"],
        store_url: "https://zzz.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "nap_global",
        title: "Zenless Zone Zero",
        exe_names: &["ZenlessZoneZero.exe"],
        store_url: "https://zenless.hoyoverse.com/",
    },
    HoyoChannelSpec {
        channel: "bh3_cn",
        title: "崩坏3",
        exe_names: &["BH3.exe"],
        store_url: "https://bh3.mihoyo.com/",
    },
    HoyoChannelSpec {
        channel: "bh3_global",
        title: "Honkai Impact 3rd",
        exe_names: &["BH3.exe"],
        store_url: "https://honkaiimpact3.hoyoverse.com/",
    },
];

pub fn resolve_hoyoplay_game(channel: &str, install_dir: &Path) -> Option<ScannedPlatformGame> {
    if !install_dir.is_dir() {
        return None;
    }
    let key = channel.trim().to_ascii_lowercase();
    let spec = HOYO_CHANNELS.iter().find(|s| s.channel == key)?;

    let exe = spec.exe_names.iter().find_map(|exe_name| {
        let direct = install_dir.join(exe_name);
        if direct.is_file() {
            return Some(direct);
        }
        // 兼容旧版嵌套目录（如 Genshin Impact Game / Games）
        if let Ok(entries) = std::fs::read_dir(install_dir) {
            for entry in entries.flatten() {
                let nested = entry.path().join(exe_name);
                if nested.is_file() {
                    return Some(nested);
                }
            }
        }
        None
    })?;

    Some(ScannedPlatformGame {
        source: "hoyoplay".to_string(),
        library_id: spec.channel.to_string(),
        name: spec.title.to_string(),
        install_dir: Some(install_dir.to_path_buf()),
        launch_target: exe.to_string_lossy().to_string(),
        cover_url: None,
        icon_url: None,
        store_url: Some(spec.store_url.to_string()),
    })
}

fn find_hoyoplay_root_hint() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
        for base in &[r"Software\miHoYo\HYP", r"Software\Cognosphere\HYP"] {
            if let Ok(hyp) = hkcu.open_subkey_with_flags(base, KEY_READ) {
                for ver in hyp.enum_keys().flatten() {
                    if let Ok(vk) = hyp.open_subkey_with_flags(&ver, KEY_READ) {
                        if let Ok(p) = vk.get_value::<String, _>("InstallPath") {
                            let clean = p.trim().trim_matches('"').to_string();
                            if !clean.is_empty() {
                                return Some(clean);
                            }
                        }
                    }
                }
                return Some(format!(r"HKCU\{base}"));
            }
        }
    }
    None
}

pub fn scan_hoyoplay_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
        for base in &[r"Software\miHoYo\HYP", r"Software\Cognosphere\HYP"] {
            let Ok(hyp) = hkcu.open_subkey_with_flags(base, KEY_READ) else {
                continue;
            };
            for ver_key_name in hyp.enum_keys().flatten() {
                let Ok(ver_key) = hyp.open_subkey_with_flags(&ver_key_name, KEY_READ) else {
                    continue;
                };
                for channel_name in ver_key.enum_keys().flatten() {
                    let Ok(ch_key) = ver_key.open_subkey_with_flags(&channel_name, KEY_READ) else {
                        continue;
                    };
                    let install_path = ch_key
                        .get_value::<String, _>("GameInstallPath")
                        .or_else(|_| ch_key.get_value::<String, _>("InstallPath"))
                        .ok()
                        .map(|s| PathBuf::from(s.trim().trim_matches('"')));
                    if let Some(dir) = install_path {
                        if let Some(game) = resolve_hoyoplay_game(&channel_name, &dir) {
                            by_id.entry(game.library_id.clone()).or_insert(game);
                        }
                    }
                }
            }
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 3. 库洛游戏（KRLauncher：鸣潮 / 战双帕弥什）
// ============================================================================

fn kuro_appdata_dir() -> Option<PathBuf> {
    dirs::config_dir()
        .map(|d| d.join("KRLauncher"))
        .filter(|d| d.is_dir())
}

fn find_kuro_root_hint() -> Option<String> {
    if let Some(d) = kuro_appdata_dir() {
        return Some(d.to_string_lossy().to_string());
    }
    #[cfg(windows)]
    {
        for entry in collect_uninstall_entries() {
            let lower = entry.display_name.to_ascii_lowercase();
            if lower.contains("wuthering waves")
                || entry.display_name.contains("鸣潮")
                || lower.contains("punishing")
                || entry.display_name.contains("战双")
            {
                if let Some(loc) = entry.install_location {
                    if Path::new(&loc).is_dir() {
                        return Some(loc);
                    }
                }
            }
        }
    }
    None
}

pub fn parse_kuro_starter_json(content: &str) -> Option<(String, PathBuf)> {
    let val: serde_json::Value = serde_json::from_str(content).ok()?;
    let path_str = val
        .get("gameInstallPath")
        .or_else(|| val.get("installPath"))
        .or_else(|| val.get("gamePath"))
        .or_else(|| val.get("path"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let name = val
        .get("gameName")
        .or_else(|| val.get("name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("鸣潮 (Wuthering Waves)")
        .to_string();
    Some((name, PathBuf::from(path_str)))
}

fn resolve_kuro_exe(install_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        "Wuthering Waves.exe",
        r"Wuthering Waves Game\Wuthering Waves.exe",
        r"Wuthering Waves Game\Client\Binaries\Win64\Client-Win64-Shipping.exe",
        r"Client\Binaries\Win64\Client-Win64-Shipping.exe",
        "PGR.exe",
        "launcher.exe",
    ];
    candidates
        .iter()
        .map(|rel| install_dir.join(rel))
        .find(|p| p.is_file())
}

pub fn scan_kuro_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    if let Some(root) = kuro_appdata_dir() {
        let mut stack = vec![(root, 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if depth > 3 {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push((p, depth + 1));
                } else if p.file_name().and_then(|n| n.to_str()) == Some("kr_starter_game.json") {
                    if let Ok(content) = std::fs::read_to_string(&p) {
                        if let Some((name, install_dir)) = parse_kuro_starter_json(&content) {
                            if let Some(exe) = resolve_kuro_exe(&install_dir) {
                                let slug = if name.contains("战双")
                                    || name.to_ascii_lowercase().contains("punishing")
                                {
                                    "pgr"
                                } else {
                                    "wuthering_waves"
                                };
                                by_id
                                    .entry(slug.to_string())
                                    .or_insert(ScannedPlatformGame {
                                        source: "kuro".to_string(),
                                        library_id: slug.to_string(),
                                        name,
                                        install_dir: Some(install_dir),
                                        launch_target: exe.to_string_lossy().to_string(),
                                        cover_url: None,
                                        icon_url: None,
                                        store_url: Some("https://mc.kurogames.com/".to_string()),
                                    });
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        for entry in collect_uninstall_entries() {
            let lower = entry.display_name.to_ascii_lowercase();
            let slug = if lower.contains("wuthering waves") || entry.display_name.contains("鸣潮")
            {
                "wuthering_waves"
            } else if lower.contains("punishing") || entry.display_name.contains("战双") {
                "pgr"
            } else {
                continue;
            };
            if by_id.contains_key(slug) {
                continue;
            }
            let dir = entry
                .install_location
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .or_else(|| {
                    entry
                        .display_icon
                        .as_deref()
                        .and_then(extract_executable_path)
                        .and_then(|p| p.parent().map(Path::to_path_buf))
                        .filter(|p| p.is_dir())
                });
            if let Some(install_dir) = dir {
                if let Some(exe) = resolve_kuro_exe(&install_dir) {
                    by_id.insert(
                        slug.to_string(),
                        ScannedPlatformGame {
                            source: "kuro".to_string(),
                            library_id: slug.to_string(),
                            name: entry.display_name,
                            install_dir: Some(install_dir),
                            launch_target: exe.to_string_lossy().to_string(),
                            cover_url: None,
                            icon_url: None,
                            store_url: Some("https://mc.kurogames.com/".to_string()),
                        },
                    );
                }
            }
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 4. GOG Galaxy / GOG
// ============================================================================

pub fn find_gog_galaxy_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        for subkey in &[
            r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths",
            r"SOFTWARE\GOG.com\GalaxyClient\paths",
        ] {
            if let Some(dir) = read_reg_string(HKEY_LOCAL_MACHINE, subkey, "client") {
                let p = PathBuf::from(dir);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn find_gog_galaxy_exe() -> Option<PathBuf> {
    find_gog_galaxy_dir()
        .map(|d| d.join("GalaxyClient.exe"))
        .filter(|p| p.is_file())
}

fn find_gog_registry_hint() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        for subkey in &[
            r"SOFTWARE\WOW6432Node\GOG.com\Games",
            r"SOFTWARE\GOG.com\Games",
        ] {
            if let Ok(key) = hklm.open_subkey_with_flags(subkey, KEY_READ) {
                if key.enum_keys().next().is_some() {
                    return Some(PathBuf::from(format!(r"HKLM\{subkey}")));
                }
            }
        }
    }
    None
}

pub fn parse_gog_info_name(content: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(content).ok()?;
    val.get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn scan_gog_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();
    let has_galaxy = find_gog_galaxy_exe().is_some();

    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        for sub_root in &[
            r"SOFTWARE\WOW6432Node\GOG.com\Games",
            r"SOFTWARE\GOG.com\Games",
        ] {
            let Ok(games_key) = hklm.open_subkey_with_flags(sub_root, KEY_READ) else {
                continue;
            };
            for sub_name in games_key.enum_keys().flatten() {
                let Ok(sub) = games_key.open_subkey_with_flags(&sub_name, KEY_READ) else {
                    continue;
                };
                // 跳过 DLC（Playnite 标准逻辑：dependsOn 非空代表附属内容）
                let depends_on = sub
                    .get_value::<String, _>("dependsOn")
                    .or_else(|_| sub.get_value::<String, _>("DEPENDSON"))
                    .unwrap_or_default();
                if !depends_on.trim().is_empty() {
                    continue;
                }

                let game_id = sub
                    .get_value::<String, _>("gameID")
                    .or_else(|_| sub.get_value::<String, _>("GAMEID"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| sub_name.clone());

                let install_dir = sub
                    .get_value::<String, _>("path")
                    .or_else(|_| sub.get_value::<String, _>("PATH"))
                    .ok()
                    .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                    .filter(|p| p.is_dir());
                let Some(install_dir) = install_dir else {
                    continue;
                };

                let exe_path = sub
                    .get_value::<String, _>("exe")
                    .or_else(|_| sub.get_value::<String, _>("EXE"))
                    .ok()
                    .and_then(|s| extract_executable_path(&s))
                    .filter(|p| p.is_file());

                let name = sub
                    .get_value::<String, _>("gameName")
                    .or_else(|_| sub.get_value::<String, _>("GAMENAME"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let info_path = install_dir.join(format!("goggame-{game_id}.info"));
                        std::fs::read_to_string(info_path)
                            .ok()
                            .and_then(|c| parse_gog_info_name(&c))
                    })
                    .or_else(|| dir_basename(&install_dir))
                    .unwrap_or_else(|| format!("GOG {game_id}"));

                let launch_target = if has_galaxy {
                    format!("goggalaxy://openGameView/{game_id}")
                } else if let Some(exe) = exe_path {
                    exe.to_string_lossy().to_string()
                } else {
                    format!("goggalaxy://openGameView/{game_id}")
                };

                by_id.entry(game_id.clone()).or_insert(ScannedPlatformGame {
                    source: "gog".to_string(),
                    library_id: game_id.clone(),
                    name,
                    install_dir: Some(install_dir),
                    launch_target,
                    cover_url: None,
                    icon_url: None,
                    store_url: Some("https://www.gog.com/".to_string()),
                });
            }
        }
    }

    let _ = has_galaxy;
    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 5. Ubisoft Connect（育碧）
// ============================================================================

pub fn find_ubisoft_install_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        for subkey in &[
            r"SOFTWARE\WOW6432Node\Ubisoft\Launcher",
            r"SOFTWARE\Ubisoft\Launcher",
        ] {
            if let Some(dir) = read_reg_string(HKEY_LOCAL_MACHINE, subkey, "InstallDir") {
                let p = PathBuf::from(dir);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn scan_ubisoft_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        for sub_root in &[
            r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
            r"SOFTWARE\Ubisoft\Launcher\Installs",
        ] {
            let Ok(installs) = hklm.open_subkey_with_flags(sub_root, KEY_READ) else {
                continue;
            };
            for uplay_id in installs.enum_keys().flatten() {
                if !uplay_id.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let Ok(sub) = installs.open_subkey_with_flags(&uplay_id, KEY_READ) else {
                    continue;
                };
                let Ok(dir_str) = sub.get_value::<String, _>("InstallDir") else {
                    continue;
                };
                let install_dir = PathBuf::from(dir_str.trim().trim_matches('"'));
                if !install_dir.is_dir() {
                    continue;
                }

                // 优先读取 Ubisoft 写入的 Uplay Install <id> 卸载键中的正式游戏名
                let uninstall_key = format!(
                    r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Uplay Install {uplay_id}"
                );
                let name = read_reg_string(HKEY_LOCAL_MACHINE, &uninstall_key, "DisplayName")
                    .or_else(|| dir_basename(&install_dir))
                    .unwrap_or_else(|| format!("Ubisoft {uplay_id}"));

                by_id
                    .entry(uplay_id.clone())
                    .or_insert(ScannedPlatformGame {
                        source: "ubisoft".to_string(),
                        library_id: uplay_id.clone(),
                        name,
                        install_dir: Some(install_dir),
                        launch_target: format!("uplay://launch/{uplay_id}/0"),
                        cover_url: None,
                        icon_url: None,
                        store_url: Some("https://store.ubisoft.com/".to_string()),
                    });
            }
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 6. EA App / Origin
// ============================================================================

pub fn find_ea_install_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        for (subkey, field) in &[
            (r"SOFTWARE\Electronic Arts\EA Desktop", "InstallLocation"),
            (r"SOFTWARE\Electronic Arts\EA Desktop", "ClientPath"),
            (
                r"SOFTWARE\WOW6432Node\Electronic Arts\EA Desktop",
                "InstallLocation",
            ),
            (r"SOFTWARE\WOW6432Node\Origin", "ClientPath"),
        ] {
            if let Some(val) = read_reg_string(HKEY_LOCAL_MACHINE, subkey, field) {
                let p = PathBuf::from(&val);
                let dir = if p.is_file() {
                    p.parent().map(Path::to_path_buf)
                } else if p.is_dir() {
                    Some(p)
                } else {
                    None
                };
                if let Some(d) = dir {
                    return Some(d);
                }
            }
        }
    }
    None
}

/// 解析 EA 游戏目录内的 `__Installer/installerdata.xml`，提取 `<contentID>` 与本地化标题。
pub fn parse_ea_installerdata_xml(xml: &str) -> (Option<String>, Option<String>) {
    let cid_re = Regex::new(r"(?i)<contentID>\s*([^<\s]+)\s*</contentID>").ok();
    let content_id = cid_re
        .as_ref()
        .and_then(|re| re.captures(xml))
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty());

    let title_re = Regex::new(
        r#"(?is)<gameTitle[^>]*locale=["']([^"']+)["'][^>]*>\s*([^<]+?)\s*</gameTitle>"#,
    )
    .ok();
    let mut titles: Vec<(String, String)> = Vec::new();
    if let Some(re) = title_re {
        for cap in re.captures_iter(xml) {
            if let (Some(loc), Some(val)) = (cap.get(1), cap.get(2)) {
                let t = val.as_str().trim().to_string();
                if !t.is_empty() {
                    titles.push((loc.as_str().to_ascii_lowercase(), t));
                }
            }
        }
    }
    let best_title = ["zh_cn", "zh_tw", "en_us", "en_gb"]
        .iter()
        .find_map(|pref| {
            titles
                .iter()
                .find(|(loc, _)| loc == pref)
                .map(|(_, t)| t.clone())
        })
        .or_else(|| titles.into_iter().next().map(|(_, t)| t));

    (content_id, best_title)
}

fn collect_ea_desktop_library_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Some(local_app_data) = dirs::data_local_dir() else {
        return dirs;
    };
    let ea_dir = local_app_data.join("Electronic Arts").join("EA Desktop");
    let Ok(entries) = std::fs::read_dir(&ea_dir) else {
        return dirs;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name.starts_with("user_") && name.ends_with(".ini") {
            if let Ok(content) = std::fs::read_to_string(&p) {
                for line in content.lines() {
                    if let Some(val) = line.strip_prefix("user.downloadinplacedir=") {
                        let lib = PathBuf::from(val.trim().trim_matches('"'));
                        if lib.is_dir() {
                            dirs.push(lib);
                        }
                    }
                }
            }
        }
    }
    dirs
}

pub fn scan_ea_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();
    let mut candidate_dirs: Vec<(Option<String>, PathBuf, Option<String>)> = Vec::new();

    // 1. 注册表 Origin Games
    #[cfg(windows)]
    {
        use winreg::enums::*;
        let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        for sub_root in &[
            r"SOFTWARE\WOW6432Node\Origin Games",
            r"SOFTWARE\Origin Games",
        ] {
            let Ok(root_key) = hklm.open_subkey_with_flags(sub_root, KEY_READ) else {
                continue;
            };
            for sub_name in root_key.enum_keys().flatten() {
                let Ok(sub) = root_key.open_subkey_with_flags(&sub_name, KEY_READ) else {
                    continue;
                };
                let dir = sub
                    .get_value::<String, _>("Install Dir")
                    .or_else(|_| sub.get_value::<String, _>("InstallDir"))
                    .ok()
                    .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                    .filter(|p| p.is_dir());
                let name = sub
                    .get_value::<String, _>("DisplayName")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if let Some(d) = dir {
                    candidate_dirs.push((Some(sub_name), d, name));
                }
            }
        }

        // 2. Uninstall 注册表中 Publisher 含 Electronic Arts 的游戏
        for entry in collect_uninstall_entries() {
            let pub_lower = entry
                .publisher
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let name_lower = entry.display_name.to_ascii_lowercase();
            if !pub_lower.contains("electronic arts")
                || name_lower == "ea app"
                || name_lower == "origin"
            {
                continue;
            }
            if let Some(loc) = entry.install_location {
                let dir = PathBuf::from(loc);
                if dir.join("__Installer").join("installerdata.xml").is_file() {
                    candidate_dirs.push((None, dir, Some(entry.display_name)));
                }
            }
        }
    }

    // 3. EA Desktop user_*.ini 里的游戏安装库目录
    for lib_dir in collect_ea_desktop_library_dirs() {
        if let Ok(entries) = std::fs::read_dir(&lib_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("__Installer").join("installerdata.xml").is_file() {
                    candidate_dirs.push((None, p, None));
                }
            }
        }
    }

    for (reg_id, dir, reg_name) in candidate_dirs {
        let xml_path = dir.join("__Installer").join("installerdata.xml");
        let (xml_cid, xml_title) = if xml_path.is_file() {
            std::fs::read_to_string(&xml_path)
                .ok()
                .map(|c| parse_ea_installerdata_xml(&c))
                .unwrap_or((None, None))
        } else {
            (None, None)
        };
        let Some(content_id) = xml_cid.or(reg_id) else {
            continue;
        };
        let name = xml_title
            .or(reg_name)
            .or_else(|| dir_basename(&dir))
            .unwrap_or_else(|| format!("EA {content_id}"));

        by_id
            .entry(content_id.clone())
            .or_insert(ScannedPlatformGame {
                source: "ea".to_string(),
                library_id: content_id.clone(),
                name,
                install_dir: Some(dir),
                launch_target: format!("origin2://game/launch/?offerIds={content_id}"),
                cover_url: None,
                icon_url: None,
                store_url: Some("https://www.ea.com/games".to_string()),
            });
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 7. Battle.net（战网：product.db Protobuf + Blizzard Uninstall）
// ============================================================================

pub fn find_battlenet_install_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        for subkey in &[
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Battle.net",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Battle.net",
        ] {
            if let Some(loc) = read_reg_string(HKEY_LOCAL_MACHINE, subkey, "InstallLocation") {
                let p = PathBuf::from(loc);
                if p.is_dir() {
                    return Some(p);
                }
            }
            if let Some(icon) = read_reg_string(HKEY_LOCAL_MACHINE, subkey, "DisplayIcon") {
                if let Some(exe) = extract_executable_path(&icon) {
                    if let Some(parent) = exe.parent() {
                        if parent.is_dir() {
                            return Some(parent.to_path_buf());
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn find_battlenet_exe() -> Option<PathBuf> {
    find_battlenet_install_path()
        .map(|d| d.join("Battle.net.exe"))
        .filter(|p| p.is_file())
}

fn battlenet_product_db_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let program_data =
            std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        Some(
            PathBuf::from(program_data)
                .join("Battle.net")
                .join("Agent")
                .join("product.db"),
        )
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn read_proto_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    while *pos < data.len() && shift < 64 {
        let byte = data[*pos];
        *pos += 1;
        result |= ((byte & 0x7f) as u64) << shift;
        if (byte & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

fn skip_proto_field(data: &[u8], pos: &mut usize, wire_type: u64) -> bool {
    match wire_type {
        0 => read_proto_varint(data, pos).is_some(),
        1 => {
            if *pos + 8 <= data.len() {
                *pos += 8;
                true
            } else {
                false
            }
        }
        2 => {
            if let Some(len) = read_proto_varint(data, pos) {
                let len = len as usize;
                if *pos + len <= data.len() {
                    *pos += len;
                    return true;
                }
            }
            false
        }
        5 if *pos + 4 <= data.len() => {
            *pos += 4;
            true
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BattlenetProductInstall {
    pub uid: String,
    pub product_code: String,
    pub install_path: String,
}

fn parse_battlenet_user_settings(data: &[u8]) -> Option<String> {
    let mut pos = 0usize;
    while pos < data.len() {
        let tag = read_proto_varint(data, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        if field_num == 1 && wire_type == 2 {
            let len = read_proto_varint(data, &mut pos)? as usize;
            if pos + len > data.len() {
                return None;
            }
            let s = String::from_utf8_lossy(&data[pos..pos + len])
                .trim()
                .to_string();
            return if s.is_empty() { None } else { Some(s) };
        }
        if !skip_proto_field(data, &mut pos, wire_type) {
            break;
        }
    }
    None
}

fn parse_battlenet_product_install(data: &[u8]) -> Option<BattlenetProductInstall> {
    let mut pos = 0usize;
    let mut uid = String::new();
    let mut product_code = String::new();
    let mut install_path = String::new();

    while pos < data.len() {
        let tag = read_proto_varint(data, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        if wire_type == 2 {
            let len = read_proto_varint(data, &mut pos)? as usize;
            if pos + len > data.len() {
                break;
            }
            let slice = &data[pos..pos + len];
            pos += len;
            match field_num {
                1 => uid = String::from_utf8_lossy(slice).trim().to_string(),
                2 => product_code = String::from_utf8_lossy(slice).trim().to_string(),
                3 => {
                    if let Some(p) = parse_battlenet_user_settings(slice) {
                        install_path = p;
                    }
                }
                _ => {}
            }
        } else if !skip_proto_field(data, &mut pos, wire_type) {
            break;
        }
    }

    if uid.is_empty() || install_path.is_empty() {
        return None;
    }
    Some(BattlenetProductInstall {
        uid,
        product_code,
        install_path,
    })
}

/// 轻量 Protobuf 解析 `%ProgramData%\Battle.net\Agent\product.db`（零额外依赖）。
pub fn parse_battlenet_product_db(bytes: &[u8]) -> Vec<BattlenetProductInstall> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(tag) = read_proto_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        if field_num == 1 && wire_type == 2 {
            let Some(len) = read_proto_varint(bytes, &mut pos) else {
                break;
            };
            let len = len as usize;
            if pos + len > bytes.len() {
                break;
            }
            if let Some(item) = parse_battlenet_product_install(&bytes[pos..pos + len]) {
                out.push(item);
            }
            pos += len;
        } else if !skip_proto_field(bytes, &mut pos, wire_type) {
            break;
        }
    }
    out
}

/// 映射战网 uid/product_code 到标准启动代码与可读游戏名。
pub fn map_battlenet_product(uid_or_code: &str) -> Option<(&'static str, &'static str)> {
    let lower = uid_or_code.trim().to_ascii_lowercase();
    if lower == "agent" || lower == "bna" || lower == "battle.net" {
        return None;
    }
    match lower.as_str() {
        "wow" | "wow_cn" => Some(("WoW", "魔兽世界 (World of Warcraft)")),
        "wow_classic" | "wow_classic_era" | "wowclassic" => {
            Some(("WoWClassic", "魔兽世界：怀旧服"))
        }
        "prometheus" | "pro" | "overwatch" => Some(("Pro", "守望先锋 (Overwatch)")),
        "hs_beta" | "wtcg" | "hearthstone" => Some(("WTCG", "炉石传说 (Hearthstone)")),
        "fenris" | "fen" | "diablo4" => Some(("Fenris", "暗黑破坏神 IV (Diablo IV)")),
        "diablo3" | "d3" | "d3cn" => Some(("D3", "暗黑破坏神 III (Diablo III)")),
        "osi" | "d2r" => Some(("OSI", "暗黑破坏神 II：狱火重生")),
        "anbs" => Some(("ANBS", "暗黑破坏神：不朽")),
        "s2" | "sc2" | "starcraft2" => Some(("S2", "星际争霸 II (StarCraft II)")),
        "s1" | "sc1" => Some(("S1", "星际争霸：重制版")),
        "hero" | "heroes" => Some(("Hero", "风暴英雄 (Heroes of the Storm)")),
        "w3" | "war3" => Some(("W3", "魔兽争霸 III：重制版")),
        "odin" => Some(("ODIN", "使命召唤 (Call of Duty)")),
        "lazr" => Some(("LAZR", "使命召唤：现代战争 2")),
        "fore" => Some(("FORE", "使命召唤：先锋")),
        "auks" => Some(("AUKS", "使命召唤：现代战争 III")),
        "vipr" | "viper" => Some(("VIPR", "使命召唤：黑色行动 4")),
        "zeus" => Some(("ZEUS", "使命召唤：黑色行动冷战")),
        "rtro" => Some(("RTRO", "暴雪街机合集")),
        "wlby" => Some(("WLBY", "古惑狼 4")),
        _ => None,
    }
}

pub fn scan_battlenet_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    // 1. 解析 product.db
    if let Some(db_path) = battlenet_product_db_path() {
        if let Ok(bytes) = std::fs::read(&db_path) {
            for item in parse_battlenet_product_db(&bytes) {
                let dir = PathBuf::from(&item.install_path);
                if !dir.is_dir() {
                    continue;
                }
                let mapped = map_battlenet_product(&item.uid)
                    .or_else(|| map_battlenet_product(&item.product_code));
                let Some((launch_code, title)) = mapped else {
                    continue;
                };
                by_id
                    .entry(launch_code.to_string())
                    .or_insert(ScannedPlatformGame {
                        source: "battlenet".to_string(),
                        library_id: launch_code.to_string(),
                        name: title.to_string(),
                        install_dir: Some(dir),
                        launch_target: format!("battlenet://{launch_code}"),
                        cover_url: None,
                        icon_url: None,
                        store_url: Some("https://shop.battle.net/".to_string()),
                    });
            }
        }
    }

    // 2. 补充扫描 Blizzard Uninstall 注册表
    #[cfg(windows)]
    {
        let uid_re = Regex::new(r"(?i)--uid=([A-Za-z0-9_]+)").ok();
        for entry in collect_uninstall_entries() {
            let pub_lower = entry
                .publisher
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let uninst = entry.uninstall_string.as_deref().unwrap_or_default();
            if !pub_lower.contains("blizzard") && !uninst.to_ascii_lowercase().contains("blizzard")
            {
                continue;
            }
            if entry.display_name.eq_ignore_ascii_case("Battle.net") {
                continue;
            }
            let uid = uid_re
                .as_ref()
                .and_then(|re| re.captures(uninst))
                .and_then(|cap| cap.get(1))
                .map(|m| m.as_str().to_string());
            let mapped = uid
                .as_deref()
                .and_then(map_battlenet_product)
                .or_else(|| map_battlenet_product(&entry.key_name));
            let Some((launch_code, default_title)) = mapped else {
                continue;
            };
            let dir = entry
                .install_location
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.is_dir());
            if dir.is_none() {
                continue;
            }
            let name = if entry.display_name.is_empty() {
                default_title.to_string()
            } else {
                entry.display_name
            };
            by_id
                .entry(launch_code.to_string())
                .or_insert(ScannedPlatformGame {
                    source: "battlenet".to_string(),
                    library_id: launch_code.to_string(),
                    name,
                    install_dir: dir,
                    launch_target: format!("battlenet://{launch_code}"),
                    cover_url: None,
                    icon_url: None,
                    store_url: Some("https://shop.battle.net/".to_string()),
                });
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 8. Xbox / Microsoft Store（PC Game Pass）
// ============================================================================

/// 解析盘符根目录 `.GamingRoot`（格式：`RGBX` + 4 字节版本 + UTF-16LE 相对路径）。
pub fn parse_gaming_root_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 10 || &bytes[0..4] != b"RGBX" {
        return None;
    }
    let utf16_bytes = &bytes[8..];
    let (chunks, _) = utf16_bytes.as_chunks::<2>();
    let mut units = Vec::with_capacity(chunks.len());
    for &chunk in chunks {
        let u = u16::from_le_bytes(chunk);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    let rel = String::from_utf16(&units)
        .ok()?
        .trim()
        .trim_matches('\\')
        .to_string();
    if rel.is_empty() {
        None
    } else {
        Some(rel)
    }
}

pub fn find_xbox_gaming_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    for drive in windows_fixed_drives() {
        let marker = drive.join(".GamingRoot");
        if marker.is_file() {
            if let Ok(bytes) = std::fs::read(&marker) {
                if let Some(rel) = parse_gaming_root_bytes(&bytes) {
                    let dir = drive.join(rel);
                    if dir.is_dir() && seen.insert(dir.to_string_lossy().to_ascii_lowercase()) {
                        roots.push(dir);
                    }
                }
            }
        }
        let default_xbox = drive.join("XboxGames");
        if default_xbox.is_dir() && seen.insert(default_xbox.to_string_lossy().to_ascii_lowercase())
        {
            roots.push(default_xbox);
        }
    }

    roots
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMicrosoftGameConfig {
    pub identity_name: String,
    pub display_name: Option<String>,
    pub executable_name: Option<String>,
    pub executable_id: String,
    pub logo_rel_path: Option<String>,
}

/// 解析 Xbox GDK 游戏目录内的 `MicrosoftGame.config`。
pub fn parse_microsoft_game_config(xml: &str) -> Option<ParsedMicrosoftGameConfig> {
    let identity_re = Regex::new(r#"(?is)<Identity\b[^>]*\bName=["']([^"']+)["']"#).ok()?;
    let identity_name = identity_re
        .captures(xml)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())?;

    let display_re =
        Regex::new(r#"(?is)<ShellVisuals\b[^>]*\bDefaultDisplayName=["']([^"']+)["']"#).ok();
    let display_name = display_re
        .as_ref()
        .and_then(|re| re.captures(xml))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty() && !s.to_ascii_lowercase().starts_with("ms-resource:"));

    let logo_re = Regex::new(
        r#"(?is)<ShellVisuals\b[^>]*\b(?:Square480x480Logo|StoreLogo|Square150x150Logo)=["']([^"']+)["']"#,
    )
    .ok();
    let logo_rel_path = logo_re
        .as_ref()
        .and_then(|re| re.captures(xml))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty());

    let exec_block_re = Regex::new(r"(?is)<Executable\b([^>]*)>").ok();
    let name_attr_re = Regex::new(r#"(?i)\bName=["']([^"']+)["']"#).ok();
    let id_attr_re = Regex::new(r#"(?i)\bId=["']([^"']+)["']"#).ok();

    let mut executable_name = None;
    let mut executable_id = "App".to_string();
    if let Some(attrs) = exec_block_re
        .as_ref()
        .and_then(|re| re.captures(xml))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
    {
        executable_name = name_attr_re
            .as_ref()
            .and_then(|re| re.captures(attrs))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(id) = id_attr_re
            .as_ref()
            .and_then(|re| re.captures(attrs))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_string())
            .filter(|s| !s.is_empty())
        {
            executable_id = id;
        }
    }

    Some(ParsedMicrosoftGameConfig {
        identity_name,
        display_name,
        executable_name,
        executable_id,
        logo_rel_path,
    })
}

/// 从 `Identity.Name` 解析已安装 UWP/GDK 包的 PackageFamilyName（纯注册表，零 PowerShell 弹窗）。
#[cfg(windows)]
fn resolve_package_family_name(identity_name: &str) -> Option<String> {
    use winreg::enums::*;
    let prefix = format!("{}_", identity_name.to_ascii_lowercase());
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let pkgs = hkcu
        .open_subkey_with_flags(
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
            KEY_READ,
        )
        .ok()?;
    for full_name in pkgs.enum_keys().flatten() {
        if full_name.to_ascii_lowercase().starts_with(&prefix) {
            // PackageFullName 格式: <Name>_<Version>_<Arch>_<ResourceId>_<PublisherId>
            // PackageFamilyName 格式: <Name>_<PublisherId>
            let parts: Vec<&str> = full_name.split('_').collect();
            if parts.len() >= 2 {
                return Some(format!("{}_{}", parts[0], parts[parts.len() - 1]));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn resolve_package_family_name(_identity_name: &str) -> Option<String> {
    None
}

pub fn scan_xbox_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();

    for root in find_xbox_gaming_roots() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let game_dir = entry.path();
            if !game_dir.is_dir() {
                continue;
            }
            let (content_dir, config_path) = {
                let c1 = game_dir.join("Content").join("MicrosoftGame.config");
                let c2 = game_dir.join("MicrosoftGame.config");
                if c1.is_file() {
                    (game_dir.join("Content"), c1)
                } else if c2.is_file() {
                    (game_dir.clone(), c2)
                } else {
                    continue;
                }
            };
            let Ok(xml) = std::fs::read_to_string(&config_path) else {
                continue;
            };
            let Some(cfg) = parse_microsoft_game_config(&xml) else {
                continue;
            };
            let name = cfg
                .display_name
                .or_else(|| dir_basename(&game_dir))
                .unwrap_or_else(|| cfg.identity_name.clone());

            let pfn = resolve_package_family_name(&cfg.identity_name);
            let (library_id, launch_target) = if let Some(pfn) = pfn {
                let aumid = format!("{pfn}!{}", cfg.executable_id);
                (aumid.clone(), format!("xbox-app://{aumid}"))
            } else if let Some(exe_rel) = cfg.executable_name {
                let exe = content_dir.join(exe_rel);
                if exe.is_file() {
                    (cfg.identity_name.clone(), exe.to_string_lossy().to_string())
                } else {
                    continue;
                }
            } else {
                continue;
            };

            let cover_url = cfg
                .logo_rel_path
                .map(|rel| content_dir.join(rel))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().to_string());

            by_id
                .entry(library_id.clone())
                .or_insert(ScannedPlatformGame {
                    source: "xbox".to_string(),
                    library_id,
                    name,
                    install_dir: Some(game_dir),
                    launch_target,
                    cover_url,
                    icon_url: None,
                    store_url: Some("https://www.xbox.com/games/pc".to_string()),
                });
        }
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 9. Riot Client（拳头客户端）
// ============================================================================

fn riot_program_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let program_data =
            std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        Some(PathBuf::from(program_data).join("Riot Games"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn riot_metadata_dir() -> Option<PathBuf> {
    riot_program_data_dir().map(|d| d.join("Metadata"))
}

pub fn parse_riot_client_installs_json(content: &str) -> Option<PathBuf> {
    let val: serde_json::Value = serde_json::from_str(content).ok()?;
    for key in &["rc_live", "rc_default", "rc_beta"] {
        if let Some(s) = val
            .get(*key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(PathBuf::from(s));
        }
    }
    if let Some(map) = val.get("associated_client").and_then(|v| v.as_object()) {
        for (_, v) in map {
            if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

pub fn find_riot_client_exe() -> Option<PathBuf> {
    let installs = riot_program_data_dir()?.join("RiotClientInstalls.json");
    let content = std::fs::read_to_string(installs).ok()?;
    parse_riot_client_installs_json(&content).filter(|p| p.is_file())
}

pub fn parse_riot_product_settings_yaml(content: &str) -> Option<PathBuf> {
    let val: serde_yaml::Value = serde_yaml::from_str(content).ok()?;
    let full_path = val
        .get("product_install_full_path")
        .or_else(|| val.get("product_install_root"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(PathBuf::from(full_path))
}

pub fn riot_product_display_name(product: &str) -> String {
    match product.trim().to_ascii_lowercase().as_str() {
        "league_of_legends" => "英雄联盟 (League of Legends)".to_string(),
        "valorant" => "无畏契约 (VALORANT)".to_string(),
        "bacon" => "符文之地传说 (Legends of Runeterra)".to_string(),
        "lion" => "2XKO".to_string(),
        other => other.replace('_', " "),
    }
}

pub fn scan_riot_games() -> Vec<ScannedPlatformGame> {
    let mut by_id: HashMap<String, ScannedPlatformGame> = HashMap::new();
    let Some(meta_dir) = riot_metadata_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&meta_dir) else {
        return Vec::new();
    };

    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(folder) = dir_basename(&dir) else {
            continue;
        };
        if folder.eq_ignore_ascii_case("riot_client")
            || folder.to_ascii_lowercase().starts_with("riot_client.")
        {
            continue;
        }
        let yaml_path = dir.join(format!("{folder}.product_settings.yaml"));
        if !yaml_path.is_file() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&yaml_path) else {
            continue;
        };
        let Some(install_dir) = parse_riot_product_settings_yaml(&content) else {
            continue;
        };
        if !install_dir.is_dir() {
            continue;
        }

        let (product, patchline) = match folder.split_once('.') {
            Some((p, pl)) if !p.is_empty() && !pl.is_empty() => (p.to_string(), pl.to_string()),
            _ => (folder.clone(), "live".to_string()),
        };
        let id = format!("{product}.{patchline}");
        let name = if patchline == "live" {
            riot_product_display_name(&product)
        } else {
            format!("{} ({})", riot_product_display_name(&product), patchline)
        };

        by_id.entry(id.clone()).or_insert(ScannedPlatformGame {
            source: "riot".to_string(),
            library_id: id,
            name,
            install_dir: Some(install_dir),
            launch_target: format!("riotclient://{product}?patchline={patchline}"),
            cover_url: None,
            icon_url: None,
            store_url: Some("https://www.riotgames.com/".to_string()),
        });
    }

    let mut games: Vec<ScannedPlatformGame> = by_id.into_values().collect();
    games.sort_by_key(|a| a.name.to_lowercase());
    games
}

// ============================================================================
// 单元测试（覆盖全部解析器，无外部状态依赖）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_executable_from_registry_command_and_icon() {
        assert_eq!(
            extract_executable_path(r#""E:\Program Files\WeGame\wegame.exe" "%1""#),
            Some(PathBuf::from(r"E:\Program Files\WeGame\wegame.exe"))
        );
        assert_eq!(
            extract_executable_path(r"C:\Program Files (x86)\Battle.net\Battle.net.exe,0"),
            Some(PathBuf::from(
                r"C:\Program Files (x86)\Battle.net\Battle.net.exe"
            ))
        );
    }

    #[test]
    fn parses_wegame_folder_and_rail_identify_json() {
        assert_eq!(
            parse_wegame_folder_name("黑神话：悟空(2002122)"),
            ("黑神话：悟空".to_string(), Some("2002122".to_string()))
        );
        assert_eq!(
            parse_wegame_folder_name("dependency_shared(999998)"),
            ("dependency_shared".to_string(), Some("999998".to_string()))
        );
        assert_eq!(
            parse_wegame_identify_json(r#"{"game_id": 2002122, "game_name": "黑神话：悟空"}"#),
            (
                Some("2002122".to_string()),
                Some("黑神话：悟空".to_string())
            )
        );

        let tmp = tempfile::tempdir().unwrap();
        let game_dir = tmp.path().join("黑神话：悟空(2002122)");
        std::fs::create_dir_all(game_dir.join("rail_files")).unwrap();
        std::fs::write(
            game_dir.join("rail_files").join("rail_game_identify.json"),
            r#"{"game_id": 2002122}"#,
        )
        .unwrap();
        let parsed = parse_wegame_rail_dir(&game_dir).expect("should parse rail_apps game");
        assert_eq!(parsed.source, "wegame");
        assert_eq!(parsed.library_id, "2002122");
        assert_eq!(parsed.name, "黑神话：悟空");
        assert_eq!(parsed.launch_target, "wegame://launch/2002122");

        let shared = tmp.path().join("dependency_shared(999998)");
        std::fs::create_dir_all(&shared).unwrap();
        assert!(parse_wegame_rail_dir(&shared).is_none());
    }

    #[test]
    fn resolves_hoyoplay_channel_and_nested_exe() {
        let tmp = tempfile::tempdir().unwrap();
        let game_dir = tmp.path().join("Genshin Impact");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(game_dir.join("YuanShen.exe"), b"").unwrap();

        let game = resolve_hoyoplay_game("hk4e_cn", &game_dir).expect("should detect Genshin CN");
        assert_eq!(game.source, "hoyoplay");
        assert_eq!(game.library_id, "hk4e_cn");
        assert_eq!(game.name, "原神");
        assert!(game.launch_target.ends_with("YuanShen.exe"));
    }

    #[test]
    fn parses_kuro_starter_json() {
        let parsed = parse_kuro_starter_json(
            r#"{"gameName":"鸣潮","gameInstallPath":"D:\\Games\\Wuthering Waves"}"#,
        )
        .expect("should parse kuro starter");
        assert_eq!(parsed.0, "鸣潮");
        assert_eq!(parsed.1, PathBuf::from(r"D:\Games\Wuthering Waves"));
    }

    #[test]
    fn parses_ea_installerdata_xml_with_locale_preference() {
        let xml = r#"<DiPManifest>
            <contentIDs>
                <contentID>Origin.OFR.50.0004123</contentID>
            </contentIDs>
            <gameTitles>
                <gameTitle locale="en_US">It Takes Two</gameTitle>
                <gameTitle locale="zh_CN">双人成行</gameTitle>
            </gameTitles>
        </DiPManifest>"#;
        let (cid, title) = parse_ea_installerdata_xml(xml);
        assert_eq!(cid.as_deref(), Some("Origin.OFR.50.0004123"));
        assert_eq!(title.as_deref(), Some("双人成行"));
    }

    #[test]
    fn parses_battlenet_product_db_protobuf() {
        fn encode_len_delim(field: u8, payload: &[u8]) -> Vec<u8> {
            let mut v = vec![(field << 3) | 2];
            let mut n = payload.len();
            loop {
                let mut byte = (n & 0x7f) as u8;
                n >>= 7;
                if n != 0 {
                    byte |= 0x80;
                }
                v.push(byte);
                if n == 0 {
                    break;
                }
            }
            v.extend_from_slice(payload);
            v
        }

        let settings = encode_len_delim(1, br"D:\Games\Overwatch");
        let mut install = Vec::new();
        install.extend_from_slice(&encode_len_delim(1, b"prometheus"));
        install.extend_from_slice(&encode_len_delim(2, b"Pro"));
        install.extend_from_slice(&encode_len_delim(3, &settings));
        let db = encode_len_delim(1, &install);

        let parsed = parse_battlenet_product_db(&db);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].uid, "prometheus");
        assert_eq!(parsed[0].product_code, "Pro");
        assert_eq!(parsed[0].install_path, r"D:\Games\Overwatch");
        assert_eq!(
            map_battlenet_product("prometheus"),
            Some(("Pro", "守望先锋 (Overwatch)"))
        );
        assert_eq!(map_battlenet_product("bna"), None);
    }

    #[test]
    fn parses_xbox_gaming_root_and_microsoft_game_config() {
        let mut bytes = b"RGBX\x01\x00\x00\x00".to_vec();
        for u in "XboxGames\\".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        assert_eq!(
            parse_gaming_root_bytes(&bytes).as_deref(),
            Some("XboxGames")
        );

        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <Game configVersion="1">
          <Identity Name="Microsoft.624F8B84B80" Publisher="CN=Microsoft" Version="1.0.0.0"/>
          <ExecutableList>
            <Executable Name="ForzaHorizon5.exe" Id="ForzaHorizon5"/>
          </ExecutableList>
          <ShellVisuals DefaultDisplayName="Forza Horizon 5" Square480x480Logo="Assets\Logo.png"/>
        </Game>"#;
        let cfg = parse_microsoft_game_config(xml).expect("should parse MicrosoftGame.config");
        assert_eq!(cfg.identity_name, "Microsoft.624F8B84B80");
        assert_eq!(cfg.display_name.as_deref(), Some("Forza Horizon 5"));
        assert_eq!(cfg.executable_name.as_deref(), Some("ForzaHorizon5.exe"));
        assert_eq!(cfg.executable_id, "ForzaHorizon5");
        assert_eq!(cfg.logo_rel_path.as_deref(), Some(r"Assets\Logo.png"));
    }

    #[test]
    fn parses_riot_installs_and_product_yaml() {
        let installs = r#"{"rc_live": "C:/Riot Games/Riot Client/RiotClientServices.exe"}"#;
        assert_eq!(
            parse_riot_client_installs_json(installs),
            Some(PathBuf::from(
                "C:/Riot Games/Riot Client/RiotClientServices.exe"
            ))
        );
        let yaml = "product_install_full_path: \"D:/Riot Games/VALORANT/live\"\nproduct_install_root: \"D:/Riot Games\"\n";
        assert_eq!(
            parse_riot_product_settings_yaml(yaml),
            Some(PathBuf::from("D:/Riot Games/VALORANT/live"))
        );
    }
}
