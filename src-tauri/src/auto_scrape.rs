// 萌游 MoeGame · 自动入库刮削管线（M6 增强版）
//
// 完整流程：
//   ① GameDetector: 以游戏目录为单位智能递归扫描 → 跳过运行库/崩溃/反作弊目录 →
//      每个游戏目录精选最佳主程序（支持 Unity *_Data / Unreal Binaries/Win64 / Galgame 引擎）→ 精确多碟合并
//   ② SmartTitleResolver: 对通用可执行名（game / SiglusEngine / *-Win64-Shipping 等）自动回溯清洗父目录名
//   ③ GameLibraryDeduplicator: 按规范化启动路径批内+库内双重去重，跳过空 exe 压缩包
//   ④ Bounded Background Auto-Scrape: 有界并发（信号量 2）异步调用多源刮削并本地缓存封面/背景
//
// 设计原则: 所有步骤通过 `PipelineState` 传递状态，每一步可选，失败不阻塞下一步。

use crate::db::Database;
use crate::models::Game;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tauri::Emitter;

const MAX_SCAN_DEPTH: usize = 6;

// ============================================================================
// 管线状态
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineState {
    /// 处理阶段
    pub stage: String,
    /// 当前进度
    pub current: usize,
    pub total: usize,
    /// 检测到的候选游戏路径
    pub detected: Vec<PathBuf>,
    /// 成功入库数
    pub imported: usize,
    /// 更新（已存在但信息不全补全）
    pub updated: usize,
    /// 跳过（重复 / 非游戏）
    pub skipped: usize,
    /// 错误信息
    pub errors: Vec<String>,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            stage: "idle".into(),
            current: 0,
            total: 0,
            detected: vec![],
            imported: 0,
            updated: 0,
            skipped: 0,
            errors: vec![],
        }
    }
}

/// 扫描结果 — 检测到的游戏候选
#[derive(Debug, Clone)]
pub struct GameCandidate {
    pub path: PathBuf,
    pub is_archive: bool,
    pub suggested_name: String,
    pub engine: Option<String>,
    pub best_exe: Option<PathBuf>,
}

// ============================================================================
// 步骤 1: GameDetector — 以游戏目录为单位智能扫描，避免把内部辅助 exe 误当独立游戏
// ============================================================================

/// 递归扫描目录，返回规范化的游戏候选列表（每个游戏目录仅精选 1 个最佳主程序）。
pub fn detect_games(root: &Path, state: &mut PipelineState) -> Vec<GameCandidate> {
    state.stage = "detect".into();
    let mut candidates = Vec::new();
    let mut seen_exes = HashSet::new();

    if root.is_dir() {
        detect_games_recursive(root, 0, &mut candidates, &mut seen_exes);
    }

    // 仅合并真实带多碟后缀（Disc 1 / CD2 / Part 1 等）的同目录候选
    candidates = merge_multi_disc(candidates);
    candidates.sort_by_key(|c| c.suggested_name.to_lowercase());

    state.detected = candidates.iter().map(|c| c.path.clone()).collect();
    state.total = candidates.len();
    candidates
}

fn push_exe_candidate(
    exe_path: PathBuf,
    install_dir: &Path,
    candidates: &mut Vec<GameCandidate>,
    seen_exes: &mut HashSet<String>,
) {
    let norm = normalize_identity_path(&exe_path.to_string_lossy());
    if norm.is_empty() || !seen_exes.insert(norm) {
        return;
    }
    let engine = crate::locale::EngineLibrary::detect_engine(install_dir)
        .map(|ec| format!("{:?}", ec.engine));
    let suggested_name = infer_smart_game_title(&exe_path, Some(install_dir));
    candidates.push(GameCandidate {
        path: install_dir.to_path_buf(),
        is_archive: false,
        suggested_name,
        engine,
        best_exe: Some(exe_path),
    });
}

fn dir_looks_like_single_game(dir: &Path) -> bool {
    if crate::locale::EngineLibrary::detect_engine(dir).is_some() {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut has_unity_data = false;
    let mut has_ue_binaries = false;
    let mut has_data_sub = false;
    let mut direct_game_exes = 0usize;

    for entry in entries.flatten() {
        let p = entry.path();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if p.is_dir() {
            if name.ends_with("_data") || name == "mono" || name == "monobleedingedge" {
                has_unity_data = true;
            } else if name == "binaries" || name == "engine" || name == "content" {
                has_ue_binaries = true;
            } else if matches!(
                name.as_str(),
                "data" | "assets" | "audio" | "bgm" | "cg" | "voice" | "movie" | "www" | "game"
            ) {
                has_data_sub = true;
            }
        } else if p.is_file() && crate::import::is_executable(&p) && !crate::import::is_skip_exe(&p)
        {
            direct_game_exes += 1;
        }
    }

    has_unity_data
        || has_ue_binaries
        || (direct_game_exes > 0 && (has_data_sub || direct_game_exes <= 3))
}

fn detect_games_recursive(
    dir: &Path,
    depth: usize,
    candidates: &mut Vec<GameCandidate>,
    seen_exes: &mut HashSet<String>,
) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    let mut subdirs = Vec::new();
    let mut direct_exes = Vec::new();
    let mut archives = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if name.starts_with('.') || name.starts_with('$') {
            continue;
        }
        if path.is_dir() {
            if !crate::import::is_skip_dir_name(&name) {
                subdirs.push(path);
            }
        } else if path.is_file() {
            if crate::import::is_executable(&path) && !crate::import::is_skip_exe(&path) {
                direct_exes.push(path);
            } else if crate::import::is_archive(&path) {
                archives.push((name, path));
            }
        }
    }

    // 如果当前目录（depth > 0，或 depth == 0 且看起来本身就是单个游戏根目录）
    // 命中最佳主程序，则直接作为单个游戏收敛，不再向其内部子目录盲目递归。
    if depth > 0
        || (subdirs.is_empty() && !direct_exes.is_empty())
        || dir_looks_like_single_game(dir)
    {
        if let Some(best) = crate::archive::find_best_exe(dir) {
            push_exe_candidate(best.path, dir, candidates, seen_exes);
            return;
        }
    }

    // 顶层散放的非 exe 可执行文件（如 .bat / .lnk）兜底保留
    if depth == 0 && subdirs.is_empty() {
        for exe in direct_exes {
            push_exe_candidate(exe, dir, candidates, seen_exes);
        }
    }

    // 作为容器目录继续向下扫描每个子目录
    for sub in subdirs {
        if let Some(best) = crate::archive::find_best_exe(&sub) {
            push_exe_candidate(best.path, &sub, candidates, seen_exes);
        } else {
            detect_games_recursive(&sub, depth + 1, candidates, seen_exes);
        }
    }

    // 顶层未解压压缩包仍记录在 candidates（标注 is_archive = true，入库管线会自动跳过，供预览/解压提示使用）
    if depth == 0 {
        for (name, path) in archives {
            candidates.push(GameCandidate {
                path,
                is_archive: true,
                suggested_name: name
                    .trim_end_matches(".zip")
                    .trim_end_matches(".7z")
                    .trim_end_matches(".rar")
                    .to_string(),
                engine: None,
                best_exe: None,
            });
        }
    }
}

fn disc_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)[\s_\-\(\[\{]*(?:disc|disk|cd|part|vol\.?)[\s_\-]*([0-9]+|[a-d])[\)\]\}]*$",
        )
        .expect("valid disc regex")
    })
}

fn strip_disc_marker(title: &str) -> Option<String> {
    let trimmed = title.trim();
    let re = disc_regex();
    let m = re.find(trimmed)?;
    let base = trimmed[..m.start()].trim().to_lowercase();
    if base.is_empty() {
        None
    } else {
        Some(base)
    }
}

/// 精确多碟合并：仅当候选确实携带多碟后缀（如 Disc 1 / CD2 / Part 1）且同父目录基础名完全相同时合并。
fn merge_multi_disc(candidates: Vec<GameCandidate>) -> Vec<GameCandidate> {
    let mut merged = Vec::new();
    let mut seen_discs: HashSet<(Option<PathBuf>, String)> = HashSet::new();

    for c in candidates {
        if let Some(base) = strip_disc_marker(&c.suggested_name) {
            let parent = c.path.parent().map(Path::to_path_buf);
            if !seen_discs.insert((parent, base)) {
                continue;
            }
        }
        merged.push(c);
    }
    merged
}

// ============================================================================
// 步骤 2: SmartTitleResolver — 从可执行文件与安装目录推断干净游戏标题
// ============================================================================

const GENERIC_EXE_STEMS: &[&str] = &[
    "game",
    "start",
    "play",
    "run",
    "main",
    "app",
    "launcher",
    "client",
    "bootstrap",
    "siglusengine",
    "bgi",
    "kirikiri",
    "krkr",
    "nw",
    "rpg_rt",
    "reallive",
    "cmvs",
    "ethornell",
    "advhd",
    "cs2",
    "pal",
    "majiro",
    "yuris",
    "yu-ris",
    "neko",
    "renpy",
    "dx11",
    "dx12",
    "win64",
    "win32",
];

const GENERIC_SUBDIR_NAMES: &[&str] = &[
    "bin",
    "binaries",
    "win64",
    "win32",
    "x64",
    "x86",
    "game",
    "games",
    "client",
    "release",
    "shipping",
    "content",
    "windowsnoeditor",
    "www",
];

fn is_generic_exe_stem(stem: &str) -> bool {
    let lower = stem.trim().to_ascii_lowercase();
    lower.is_empty()
        || GENERIC_EXE_STEMS.contains(&lower.as_str())
        || lower.ends_with("-win64-shipping")
        || lower.ends_with("-win32-shipping")
        || lower.ends_with("-win64-test")
}

/// 根据 exe 路径与安装目录推断规范游戏名：
/// - 优先从安装目录（自动跳过 `Binaries`/`Win64`/`bin`/`Game` 等技术子目录）提取并清洗文件夹名；
/// - 仅当目录名不可用或为盘符根目录时回退到可执行文件名。
pub fn infer_smart_game_title(exe_path: &Path, install_dir: Option<&Path>) -> String {
    let exe_stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .unwrap_or_default();

    let start_dir = install_dir.or_else(|| exe_path.parent());
    let mut folder_candidate: Option<String> = None;

    if let Some(mut cur) = start_dir {
        for _ in 0..4 {
            if let Some(name) = cur.file_name().and_then(|n| n.to_str()) {
                let clean = name.trim();
                let lower = clean.to_ascii_lowercase();
                if !clean.is_empty() && !GENERIC_SUBDIR_NAMES.contains(&lower.as_str()) {
                    let inferred = infer_title_from_folder(clean);
                    if !inferred.is_empty() {
                        folder_candidate = Some(inferred);
                        break;
                    }
                }
            }
            let Some(parent) = cur.parent() else {
                break;
            };
            cur = parent;
        }
    }

    if is_generic_exe_stem(exe_stem) {
        if let Some(folder) = folder_candidate {
            return folder;
        }
    } else if let Some(folder) = folder_candidate {
        // 含中文/日文或比 exe 名更具信息量的游戏文件夹名优先（如 "原神" > "YuanShen", "千恋万花" > "senren"）
        let folder_has_cjk = folder.chars().any(|c| c as u32 >= 0x3000);
        let exe_has_cjk = exe_stem.chars().any(|c| c as u32 >= 0x3000);
        if folder_has_cjk && !exe_has_cjk {
            return folder;
        }
        // 如果 exe 在独立游戏子目录内（install_dir 与 exe 父目录一致），文件夹名通常更完整
        if folder.len() >= exe_stem.len() {
            return folder;
        }
    }

    let cleaned_exe = infer_title_from_folder(exe_stem);
    if !cleaned_exe.is_empty() {
        cleaned_exe
    } else {
        "未知游戏".to_string()
    }
}

/// 从文件夹名推断规范游戏标题（清理版本号、社团名、括号内容等）
pub fn infer_title_from_folder(folder_name: &str) -> String {
    let mut name = folder_name.to_string();

    // 移除括号内的版本/语言/加密信息
    for pattern in &[
        "v1.",
        "v2.",
        "v3.",
        "ver1.",
        "ver2.",
        "ver.",
        "DL版",
        "PKG版",
        "パッケージ版",
        "Package",
        "Chinese",
        "汉化",
        "中文",
        "官方中文",
        "Steam",
        "DMM",
        "DLsite",
        "生肉",
        "未汉化",
        "日文",
        "无码",
        "解码",
        "骑兵",
        "步兵",
        "HD",
        "Remaster",
        "重制",
        "完全版",
        "フルボイス",
        "FullVoice",
        "修正",
        "patched",
        "cracked",
    ] {
        name = remove_bracket_content(&name, pattern);
    }

    // 移除末尾的版本号（仅在空格/下划线/短横线后或明确数字版本）
    if let Some(pos) = name.rfind(['v', 'V']) {
        if pos > 0 && pos < name.len() - 1 {
            let prev = name[..pos].chars().last().unwrap_or('a');
            let after = &name[pos + 1..];
            if (prev.is_whitespace() || matches!(prev, '_' | '-'))
                && after.chars().all(|c| c.is_ascii_digit() || c == '.')
                && after.chars().any(|c| c.is_ascii_digit())
            {
                name = name[..pos].trim().to_string();
            }
        }
    }

    // 移除尾部的社团名标记（通常在括号里）
    if name.ends_with(')') {
        if let Some(open) = name.rfind('(') {
            let content = &name[open + 1..name.len() - 1];
            if content.contains("社")
                || content.contains("工房")
                || content.contains("Studio")
                || content.contains("soft")
                || content.contains("SOFT")
            {
                name = name[..open].trim().to_string();
            }
        }
    }

    // 清理 Unreal Shipping 后缀
    for suffix in &["-Win64-Shipping", "-Win32-Shipping", "-Win64-Test"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            name = stripped.trim().to_string();
        }
    }

    name.trim().to_string()
}

fn remove_bracket_content(s: &str, keyword: &str) -> String {
    let lower = s.to_lowercase();
    let kw = keyword.to_lowercase();

    for (open, close) in &[('（', '）'), ('(', ')'), ('[', ']'), ('【', '】')] {
        if let Some(start) = lower.find(*open) {
            let after_open = start + open.len_utf8();
            if let Some(end_rel) = lower[after_open..].find(*close) {
                let end = after_open + end_rel;
                let content = &lower[after_open..end];
                if content.contains(&kw) {
                    let before = &s[..start];
                    let after = &s[end + close.len_utf8()..];
                    return format!("{} {}", before.trim(), after.trim())
                        .trim()
                        .to_string();
                }
            }
        }
    }
    s.to_string()
}

// ============================================================================
// 步骤 3: GameLibraryDeduplicator — 去重
// ============================================================================

/// 检查候选是否与已有库重复。
///
/// 名称（包括归一化/模糊名称）仅用于召回，绝不能自动判重或合并。
/// 这里没有平台 ID 输入，因此只接受规范化启动路径这一强身份。
pub fn is_duplicate(_name: &str, exe_path: &str, existing: &[Game]) -> bool {
    let exe_normalized = normalize_identity_path(exe_path);
    !exe_normalized.is_empty()
        && existing
            .iter()
            .any(|game| normalize_identity_path(&game.exe_path) == exe_normalized)
}

fn normalize_identity_path(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

#[cfg(test)]
fn normalize_game_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
fn levenshtein_distance(a: &str, b: &str) -> Option<usize> {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = a_chars.len();
    let m = b_chars.len();
    if n == 0 {
        return Some(m);
    }
    if m == 0 {
        return Some(n);
    }
    if n * m > 10000 {
        return None;
    }

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in dp.iter_mut().enumerate().take(n + 1) {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(m + 1) {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if a_chars[i - 1] == b_chars[j - 1] {
                0
            } else {
                1
            };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    Some(dp[n][m])
}

// ============================================================================
// 步骤 4: 有界后台自动刮削（统一复用给所有自动导入/单游戏添加接口）
// ============================================================================

/// 对一批新入库游戏启动有界并发（最多 2 并发）后台自动刮削，自动下载封面/背景并补齐元数据。
pub fn spawn_auto_scrape_games(app_handle: Option<tauri::AppHandle>, games: Vec<(String, String)>) {
    if games.is_empty() {
        return;
    }

    let sem = Arc::new(tokio::sync::Semaphore::new(2));
    for (gid, gname) in games {
        if let Some(ref handle) = app_handle {
            let _ = handle.emit(
                "import-event",
                crate::import::ImportEvent::ScrapeQueued {
                    game_id: gid.clone(),
                    name: gname.clone(),
                },
            );
        }
        let sem_clone = sem.clone();
        let handle_clone = app_handle.clone();
        tauri::async_runtime::spawn(async move {
            let Ok(_permit) = sem_clone.acquire_owned().await else {
                return;
            };
            let db2 = crate::db::Database::new();
            let s = db2.get_settings();
            if !s.auto_scrape {
                return;
            }
            let proxy = if s.scraper_proxy.trim().is_empty() {
                None
            } else {
                Some(s.scraper_proxy.clone())
            };
            crate::scraper::utils::set_proxy(proxy);
            let (raw, _) = crate::scraper::search_all(
                &gname,
                s.vndb_enabled,
                s.bangumi_enabled,
                s.dlsite_enabled,
                s.getchu_enabled,
                s.touchgal_enabled,
                s.erogamescape_enabled,
                s.ymgal_enabled,
                s.kungal_enabled,
                s.steam_enabled,
                s.pcgw_enabled,
            )
            .await;
            if raw.is_empty() {
                return;
            }
            let merged = crate::scraper::merge::merge_results(
                raw,
                &crate::scraper::merge::MergeConfig {
                    max_results: 1,
                    ..Default::default()
                },
            );
            let Some(best) = merged.first() else {
                return;
            };
            let cover = if let Some(ref url) = best.result.cover {
                Some(crate::commands::fetch_cover_to_local(url, &gid).await)
            } else {
                None
            };
            let background = if let Some(ref url) = best.result.background {
                Some(crate::commands::fetch_cover_to_local(url, &format!("{gid}_bg")).await)
            } else {
                None
            };
            let applied = db2.apply_scrape_result_ext(
                &gid,
                Some(best.result.title.clone()),
                best.result.description.clone(),
                cover,
                background,
                Some(best.result.tags.clone()),
                best.result.rating,
                best.result.release_year,
                Some(&best.result.source),
                Some(best.result.source_id.clone()),
                best.result
                    .detail
                    .as_ref()
                    .and_then(|d| d.developer.clone()),
                best.result
                    .detail
                    .as_ref()
                    .and_then(|d| d.publisher.clone()),
                best.result.detail.as_ref().map(|d| d.genres.clone()),
                best.result.detail.as_ref().map(|d| d.languages.clone()),
                best.result.detail.as_ref().and_then(|d| d.engine.clone()),
                best.result
                    .detail
                    .as_ref()
                    .and_then(|d| d.age_rating.clone()),
                best.result.detail.as_ref().and_then(|d| d.series.clone()),
                best.result
                    .detail
                    .as_ref()
                    .and_then(|d| d.release_date.clone()),
                best.result
                    .detail
                    .as_ref()
                    .map(|d| d.voice_languages.clone()),
                best.result.detail.as_ref().map(|d| d.aliases.clone()),
                best.result.detail.as_ref().map(|d| d.screenshots.clone()),
                best.result.detail.as_ref().and_then(|d| d.homepage.clone()),
            );
            if applied.is_ok() {
                if let Some(handle) = handle_clone {
                    let _ = handle.emit(
                        "import-event",
                        crate::import::ImportEvent::GameImported {
                            game_id: gid,
                            name: best.result.title.clone(),
                        },
                    );
                }
            }
        });
    }
}

// ============================================================================
// 步骤 5: 完整入库管线（一站式）
// ============================================================================

/// 执行完整入库管线：检测 → 标题推断 → 去重 → 入库，返回本次新增的 `(game_id, name)` 列表。
pub fn run_full_pipeline(
    db: &Database,
    dir: &Path,
    _auto_scrape: bool,
    state: &mut PipelineState,
) -> Vec<(String, String)> {
    let start = Instant::now();
    let mut existing = db.get_games();
    let mut imported_games = Vec::new();

    // Step 1: 检测
    let candidates = detect_games(dir, state);
    tracing::info!(
        dir = %dir.display(),
        found = candidates.len(),
        "AutoScrape: detected candidates"
    );

    // Step 2+3: 标题推断 + 去重 + 入库
    state.stage = "import".into();
    for (i, candidate) in candidates.iter().enumerate() {
        state.current = i + 1;

        // 跳过未解压压缩包或无可执行文件的候选（绝不写入不可启动的空 exe 游戏）
        if candidate.is_archive {
            state.skipped += 1;
            continue;
        }
        let Some(ref exe_path) = candidate.best_exe else {
            state.skipped += 1;
            continue;
        };
        let exe_path_str = exe_path.to_string_lossy().to_string();
        if exe_path_str.trim().is_empty() {
            state.skipped += 1;
            continue;
        }

        let name = infer_title_from_folder(&candidate.suggested_name);
        let name = if name.is_empty() {
            infer_smart_game_title(exe_path, Some(&candidate.path))
        } else {
            name
        };

        // 去重（含批内新增游戏）
        if is_duplicate(&name, &exe_path_str, &existing) {
            state.skipped += 1;
            continue;
        }

        // 入库
        let mut game = Game::new(name.clone(), exe_path_str.clone());
        let install_dir = if candidate.path.is_dir() {
            candidate.path.clone()
        } else {
            exe_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| dir.to_path_buf())
        };
        game.install_dir = Some(install_dir.to_string_lossy().to_string());
        if let Some(ref engine) = candidate.engine {
            game.metadata.engine = Some(engine.clone());
        }

        match db.add_game(game) {
            Ok(g) => {
                state.imported += 1;
                tracing::info!(name = %g.name, "AutoScrape: imported");
                imported_games.push((g.id.clone(), g.name.clone()));
                existing.push(g);
            }
            Err(e) => {
                state.skipped += 1;
                if !e.contains("已存在") {
                    state.errors.push(format!("{}: {}", name, e));
                }
            }
        }
    }

    state.stage = "done".into();
    let elapsed = start.elapsed();
    tracing::info!(
        imported = state.imported,
        skipped = state.skipped,
        errors = state.errors.len(),
        elapsed_ms = elapsed.as_millis(),
        "AutoScrape: pipeline complete"
    );
    imported_games
}

// ============================================================================
// 测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_infer_title_removes_version() {
        let result = infer_title_from_folder("CLANNAD v1.2");
        assert!(
            !result.contains("v1.2"),
            "Expected no version in '{}', got '{}'",
            "CLANNAD v1.2",
            result
        );
        assert_eq!(result, "CLANNAD");
    }

    #[test]
    fn test_infer_title_removes_junk_tags() {
        let result = infer_title_from_folder("美少女万華鏡 (DL版 汉化)");
        assert!(
            result.contains("美少女万華鏡"),
            "Expected 美少女万華鏡 in '{}', got '{}'",
            "美少女万華鏡 (DL版 汉化)",
            result
        );
        assert!(!result.contains("DL版"));
        assert!(!result.contains("汉化"));
    }

    #[test]
    fn test_infer_smart_game_title_uses_folder_for_generic_and_ue_exes() {
        let tmp = tempfile::tempdir().unwrap();
        let gal_dir = tmp.path().join("CLANNAD (DL版 汉化)");
        std::fs::create_dir_all(&gal_dir).unwrap();
        let siglus = gal_dir.join("SiglusEngine.exe");
        std::fs::write(&siglus, b"").unwrap();
        assert_eq!(infer_smart_game_title(&siglus, Some(&gal_dir)), "CLANNAD");

        let ue_dir = tmp.path().join("BlackMythWukong");
        let ue_bin = ue_dir.join("b1").join("Binaries").join("Win64");
        std::fs::create_dir_all(&ue_bin).unwrap();
        let ue_exe = ue_bin.join("b1-Win64-Shipping.exe");
        std::fs::write(&ue_exe, b"").unwrap();
        assert_eq!(
            infer_smart_game_title(&ue_exe, Some(&ue_dir)),
            "BlackMythWukong"
        );
    }

    #[test]
    fn test_detect_games_picks_one_exe_per_game_folder_and_preserves_similar_titles() {
        let tmp = tempfile::tempdir().unwrap();

        // 游戏 1: Fate（带崩溃处理器与 _CommonRedist，应该只产出 1 个主程序）
        let fate = tmp.path().join("Fate");
        std::fs::create_dir_all(fate.join("_CommonRedist")).unwrap();
        std::fs::create_dir_all(fate.join("Fate_Data")).unwrap();
        std::fs::write(fate.join("Fate.exe"), vec![0u8; 200_000]).unwrap();
        std::fs::write(fate.join("UnityCrashHandler64.exe"), vec![0u8; 500_000]).unwrap();
        std::fs::write(fate.join("unins000.exe"), vec![0u8; 200_000]).unwrap();
        std::fs::write(
            fate.join("_CommonRedist").join("vc_redist.x64.exe"),
            vec![0u8; 300_000],
        )
        .unwrap();

        // 游戏 2: Fate Stay Night（旧 merge_multi_disc 会因为 substring 误删，现在必须保留！）
        let fsn = tmp.path().join("Fate Stay Night");
        std::fs::create_dir_all(&fsn).unwrap();
        std::fs::write(fsn.join("game.exe"), vec![0u8; 200_000]).unwrap();

        // 游戏 3: 多碟游戏（Disc 1 + Disc 2 应合并为 1 条）
        let d1 = tmp.path().join("Kanon Disc 1");
        let d2 = tmp.path().join("Kanon Disc 2");
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        std::fs::write(d1.join("game.exe"), vec![0u8; 200_000]).unwrap();
        std::fs::write(d2.join("game.exe"), vec![0u8; 200_000]).unwrap();

        let mut state = PipelineState::default();
        let found = detect_games(tmp.path(), &mut state);
        let names: Vec<&str> = found.iter().map(|c| c.suggested_name.as_str()).collect();

        assert_eq!(found.len(), 3, "got candidates: {:?}", names);
        assert!(names.contains(&"Fate"));
        assert!(names.contains(&"Fate Stay Night"));
        assert!(names.iter().any(|n| n.starts_with("Kanon")));
        let fate_c = found.iter().find(|c| c.suggested_name == "Fate").unwrap();
        assert!(fate_c.best_exe.as_ref().unwrap().ends_with("Fate.exe"));
    }

    #[test]
    fn test_normalize_name() {
        assert_eq!(normalize_game_name("Steins; Gate"), "steins gate");
    }

    #[test]
    fn test_levenshtein() {
        assert_eq!(levenshtein_distance("clannad", "clannad").unwrap(), 0);
        assert_eq!(levenshtein_distance("clanad", "clannad").unwrap(), 1);
        assert!(levenshtein_distance("abcdefghij", "xyz").unwrap() > 0);
    }

    #[test]
    fn test_is_duplicate_same_name() {
        use crate::models::{Game, GameMetadata, PlayTracker, SaveData};
        let existing = vec![Game {
            id: "test1".into(),
            name: "CLANNAD".into(),
            exe_path: "c:/games/clannad/clannad.exe".into(),
            install_dir: None,
            game_type: None,
            library_source: None,
            library_id: None,
            launch_uri: None,
            last_imported_at: None,
            created_at: "2026-01-01".into(),
            updated_at: "2026-01-01".into(),
            description: None,
            cover: None,
            background: None,
            icon: None,
            screenshots: vec![],
            favorite: false,
            hidden: false,
            tags: vec![],
            tag_entries: vec![],
            aliases: vec![],
            metadata: GameMetadata::default(),
            play_tracker: PlayTracker::default(),
            save_data: SaveData::default(),
            release_year: None,
            rating: None,
            last_played: None,
            vndb_id: None,
            bangumi_id: None,
            play_time_seconds: 0,
            add_date: None,
        }];
        assert!(is_duplicate(
            "CLANNAD",
            "c:/games/clannad/clannad.exe",
            &existing
        ));
        assert!(!is_duplicate("Clannad", "c:/other/game.exe", &existing));
        assert!(!is_duplicate("Steins Gate", "c:/sg/sg.exe", &existing));
    }
}
