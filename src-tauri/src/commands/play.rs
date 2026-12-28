use crate::companion_tools::{self, CompanionLocaleRunner, GameCompanionProfile};
use crate::db::Database;
use crate::locale::{self, LaunchResult, LocaleEmulatorManager};
use crate::models::{
    CompletionStatus, DailyPlaytime, Game, GamePlaytimeRank, MonthlyPlaytime, PlaySession,
    PlaySessionEntry, PlayTracker, PlaytimeSummary,
};
use crate::process_monitor::{self, ProcessMonitor};
use std::path::{Path, PathBuf};
use tauri::{Manager, State};

// ===== Play tracking =====

#[tauri::command]
pub fn update_play_tracker(
    db: State<'_, Database>,
    id: String,
    tracker: PlayTracker,
) -> Result<Game, String> {
    db.update_play_tracker(&id, tracker)
}

#[tauri::command]
pub fn start_play_session(db: State<'_, Database>, id: String) -> Result<String, String> {
    db.start_play_session(&id)
}

#[tauri::command]
pub fn end_play_session(
    db: State<'_, Database>,
    id: String,
    session_id: String,
    duration_seconds: u64,
) -> Result<Game, String> {
    db.end_play_session(&id, &session_id, duration_seconds)
}

#[tauri::command]
pub fn update_completion_status(
    db: State<'_, Database>,
    app: tauri::AppHandle,
    id: String,
    status: CompletionStatus,
) -> Result<Game, String> {
    let updated = db.update_completion_status(&id, status)?;
    crate::account_sync::enqueue_game_update_best_effort(&app, &updated);
    Ok(updated)
}

#[tauri::command]
pub fn update_user_rating(
    db: State<'_, Database>,
    app: tauri::AppHandle,
    id: String,
    rating: Option<f64>,
) -> Result<Game, String> {
    let updated = db.update_user_rating(&id, rating)?;
    crate::account_sync::enqueue_game_update_best_effort(&app, &updated);
    Ok(updated)
}

#[tauri::command]
pub fn update_review(
    db: State<'_, Database>,
    id: String,
    review: Option<String>,
) -> Result<Game, String> {
    db.update_review(&id, review)
}

#[tauri::command]
pub fn update_achievements(
    db: State<'_, Database>,
    id: String,
    total: u32,
    unlocked: u32,
) -> Result<Game, String> {
    db.update_achievements(&id, total, unlocked)
}

#[tauri::command]
pub fn mark_game_finished(
    db: State<'_, Database>,
    id: String,
    finished: bool,
) -> Result<Game, String> {
    db.mark_finished(&id, finished)
}

#[tauri::command]
pub fn get_play_sessions(db: State<'_, Database>, id: String) -> Result<Vec<PlaySession>, String> {
    Ok(db.get_game(&id)?.play_tracker.sessions)
}

#[tauri::command]
pub fn update_play_session(
    db: State<'_, Database>,
    id: String,
    session_id: String,
    session: PlaySession,
) -> Result<Game, String> {
    db.update_session(&id, &session_id, session)
}

#[tauri::command]
pub fn remove_play_session(
    db: State<'_, Database>,
    id: String,
    session_id: String,
) -> Result<Game, String> {
    db.remove_session(&id, &session_id)
}

#[tauri::command]
pub fn set_play_sessions(
    db: State<'_, Database>,
    id: String,
    sessions: Vec<PlaySession>,
) -> Result<Game, String> {
    db.set_sessions(&id, sessions)
}

#[tauri::command]
pub fn update_total_playtime(
    db: State<'_, Database>,
    id: String,
    total_seconds: u64,
) -> Result<Game, String> {
    db.update_total_seconds(&id, total_seconds)
}

#[tauri::command]
pub fn update_first_played(
    db: State<'_, Database>,
    id: String,
    first_played: Option<String>,
) -> Result<Game, String> {
    db.update_first_played(&id, first_played)
}

#[tauri::command]
pub fn update_last_played(
    db: State<'_, Database>,
    id: String,
    last_played: Option<String>,
) -> Result<Game, String> {
    db.update_last_played(&id, last_played)
}

#[tauri::command]
pub fn update_completion_count(
    db: State<'_, Database>,
    id: String,
    count: u32,
) -> Result<Game, String> {
    db.update_completion_count(&id, count)
}

#[tauri::command]
pub fn get_recent_play_sessions(
    db: State<'_, Database>,
    days: Option<u32>,
    limit: Option<u32>,
) -> Vec<PlaySessionEntry> {
    let days = days.unwrap_or(30);
    let limit = limit.unwrap_or(50) as usize;
    let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
    let mut entries = Vec::new();

    for game in db.get_games() {
        for session in &game.play_tracker.sessions {
            if parse_session_time(&session.start_time)
                .map(|start| start >= cutoff)
                .unwrap_or(true)
            {
                entries.push(PlaySessionEntry {
                    game_id: game.id.clone(),
                    game_name: game.name.clone(),
                    session: session.clone(),
                });
            }
        }
    }

    entries.sort_by(|a, b| b.session.start_time.cmp(&a.session.start_time));
    entries.truncate(limit);
    entries
}

#[tauri::command]
pub fn get_playtime_summary(
    db: State<'_, Database>,
    days: Option<u32>,
    months: Option<u32>,
    top_limit: Option<u32>,
) -> PlaytimeSummary {
    let days = days.unwrap_or(30);
    let months = months.unwrap_or(12);
    let top_limit = top_limit.unwrap_or(10) as usize;
    let now = chrono::Utc::now();
    let day_cutoff = now - chrono::Duration::days(days as i64);
    let month_cutoff = now - chrono::Duration::days((months as i64) * 31);

    let games = db.get_games();
    let mut total_seconds = 0u64;
    let mut session_count = 0u32;
    let mut play_days = std::collections::BTreeSet::new();
    let mut daily = std::collections::BTreeMap::<String, (u64, u32)>::new();
    let mut monthly = std::collections::BTreeMap::<String, (u64, u32)>::new();
    let mut recent_sessions = Vec::new();
    let mut top_games = Vec::new();

    for game in &games {
        let game_total = game.play_tracker.total_seconds.max(game.play_time_seconds);
        total_seconds += game_total;
        session_count += game.play_tracker.sessions.len() as u32;

        top_games.push(GamePlaytimeRank {
            game_id: game.id.clone(),
            game_name: game.name.clone(),
            total_seconds: game_total,
            sessions: game.play_tracker.sessions.len() as u32,
            last_played: game.effective_last_played().map(|s| s.to_string()),
        });

        for session in &game.play_tracker.sessions {
            if let Some(date) = session.start_time.get(0..10) {
                play_days.insert(date.to_string());
            }

            let parsed = parse_session_time(&session.start_time);
            if parsed.map(|start| start >= day_cutoff).unwrap_or(true) {
                if let Some(date) = session.start_time.get(0..10) {
                    let entry = daily.entry(date.to_string()).or_insert((0, 0));
                    entry.0 += session.duration_seconds;
                    entry.1 += 1;
                }
                recent_sessions.push(PlaySessionEntry {
                    game_id: game.id.clone(),
                    game_name: game.name.clone(),
                    session: session.clone(),
                });
            }

            if parsed.map(|start| start >= month_cutoff).unwrap_or(true) {
                if let Some(month) = session.start_time.get(0..7) {
                    let entry = monthly.entry(month.to_string()).or_insert((0, 0));
                    entry.0 += session.duration_seconds;
                    entry.1 += 1;
                }
            }
        }
    }

    recent_sessions.sort_by(|a, b| b.session.start_time.cmp(&a.session.start_time));
    recent_sessions.truncate(20);

    top_games.sort_by_key(|g| std::cmp::Reverse(g.total_seconds));
    top_games.truncate(top_limit);

    PlaytimeSummary {
        total_seconds,
        session_count,
        play_days: play_days.len() as u32,
        average_session_seconds: if session_count > 0 {
            total_seconds / session_count as u64
        } else {
            0
        },
        daily: daily
            .into_iter()
            .map(|(date, (seconds, sessions))| DailyPlaytime {
                date,
                seconds,
                sessions,
            })
            .collect(),
        monthly: monthly
            .into_iter()
            .map(|(month, (seconds, sessions))| MonthlyPlaytime {
                month,
                seconds,
                sessions,
            })
            .collect(),
        recent_sessions,
        top_games,
    }
}

fn parse_session_time(value: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M")
        .ok()
        .map(|dt| dt.and_utc())
}

// ===== Launch =====

#[tauri::command]
pub fn launch_game(
    db: State<'_, Database>,
    lem: State<'_, LocaleEmulatorManager>,
    monitor: State<'_, ProcessMonitor>,
    app_handle: tauri::AppHandle,
    id: String,
    force_locale_jp: Option<bool>,
) -> Result<LaunchResult, String> {
    let game = db.get_game(&id)?;

    // Android 掌机：android-intent:// 启动信息 → 解析平台候选链，经 handheld 插件
    // 按序尝试「直进游戏」的 Intent（RetroArch 核心 / 独立模拟器 VIEW / 主界面兜底）。
    #[cfg(target_os = "android")]
    if let Some(uri) = game.launch_uri.as_deref() {
        if let Some((package, rom_path)) = crate::commands::handheld::parse_android_intent_uri(uri)
        {
            use tauri_plugin_handheld::HandheldExt;
            let candidates = crate::commands::handheld::resolve_launch_candidates(
                game.game_type.as_deref().unwrap_or(""),
                &rom_path,
                &package,
            );
            if candidates.is_empty() {
                return Err(format!(
                    "该平台暂不支持直接启动: {}",
                    game.game_type.as_deref().unwrap_or("未知平台")
                ));
            }
            let session_id = db.start_play_session(&id)?;
            let launch_result =
                app_handle.handheld_launch_game(tauri_plugin_handheld::LaunchGameRequest {
                    package_name: package.clone(),
                    rom_path,
                    candidates,
                });
            let _ = db.end_play_session(&id, &session_id, 0);
            return match launch_result {
                Ok(resp) => {
                    tracing::info!(
                        game_id = %id,
                        package = %package,
                        strategy = %resp.strategy,
                        "Android emulator game launched via intent"
                    );
                    Ok(LaunchResult {
                        session_id,
                        engine: game.library_source.clone(),
                        engine_name: game.game_type.clone(),
                        locale_method: "AndroidIntent".to_string(),
                        pid: None,
                    })
                }
                Err(e) => Err(format!("模拟器启动失败: {e}")),
            };
        }
    }

    let protocol_uri = resolve_platform_launch_uri(&game.exe_path, game.launch_uri.as_deref());
    if let Some(uri) = protocol_uri {
        let session_id = db.start_play_session(&id)?;
        if let Err(e) = launch_platform_uri(uri) {
            let _ = db.end_play_session(&id, &session_id, 0);
            return Err(format!("平台启动失败: {}", e));
        }

        // 若游戏记录了有效安装目录，启动后台目录进程发现与计时追踪（适配 WeGame / Steam /
        // Xbox / HoYoPlay / Ubisoft / EA / Battle.net / Riot 协议启动），避免时长恒为 0。
        let tracked_install_dir = game
            .install_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir());

        if let Some(install_dir) = tracked_install_dir {
            if let Err(err) = process_monitor::spawn_protocol_directory_watcher(
                id.clone(),
                session_id.clone(),
                install_dir,
                app_handle.clone(),
            ) {
                tracing::warn!(game_id = %id, error = %err, "Failed to start protocol playtime watcher");
                let _ = db.end_play_session(&id, &session_id, 0);
            }
        } else {
            let _ = db.end_play_session(&id, &session_id, 0);
        }

        tracing::info!(
            game_id = %id,
            uri = %uri,
            "Platform game launched via URI"
        );
        return Ok(LaunchResult {
            session_id,
            engine: game.library_source.clone(),
            engine_name: game.game_type.clone(),
            locale_method: "PlatformProtocol".to_string(),
            pid: None,
        });
    }

    // Resolve the persisted executable first. Its parent is the authoritative
    // engine-detection directory after an edit (for example a translated subdir).
    let exe_path = resolve_launch_executable(&game.exe_path)?;
    let engine_dir = resolve_engine_detection_dir(&exe_path, game.install_dir.as_deref())?;

    let engine_config = locale::EngineLibrary::detect_engine(&engine_dir);
    let engine_name = engine_config
        .as_ref()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "未知引擎".into());
    let engine_variant = engine_config
        .as_ref()
        .map(|c| format!("{:?}", c.engine))
        .unwrap_or_else(|| "Other".into());

    tracing::info!(
        game_id = %id,
        engine = %engine_name,
        "Engine detected"
    );

    tracing::info!(
        game_id = %id,
        selected_exe = %exe_path.display(),
        engine_dir = %engine_dir.display(),
        "Using persisted game launch path and engine directory"
    );

    let companion_profile = app_handle
        .path()
        .app_data_dir()
        .ok()
        .and_then(|dir| match companion_tools::load_game_profile(&dir, &id) {
            Ok(profile) => Some(profile),
            Err(error) => {
                tracing::warn!(game_id = %id, error = %error, "Failed to load companion profile; using defaults");
                None
            }
        })
        .unwrap_or_else(GameCompanionProfile::default);

    let mut detected_tools = companion_tools::detect_companion_tools();
    if let Some(le) = lem.le_path() {
        detected_tools.locale_emulator = Some(le.to_string_lossy().into_owned());
    }
    if let Some(nt) = lem.ntleas_path() {
        detected_tools.ntleas = Some(nt.to_string_lossy().into_owned());
    }

    let engine_needs_jp = engine_config.as_ref().is_some_and(|config| {
        config.engine != locale::GameEngine::Other
            && config.locale_methods.iter().any(|method| {
                matches!(
                    method,
                    locale::LocaleMethod::LocaleEmulator | locale::LocaleMethod::Ntleas
                )
            })
    });
    let force_jp = force_locale_jp.unwrap_or(false);
    let is_likely_jp = force_jp
        || companion_tools::is_likely_japanese_game(
            &game.name,
            game.metadata.original_name.as_deref(),
            engine_needs_jp,
        );
    let companion_plan = companion_tools::build_companion_launch_plan(
        &companion_profile,
        &detected_tools,
        is_likely_jp,
    );
    for note in &companion_plan.notes {
        tracing::warn!(game_id = %id, note = %note, "Companion launch plan note");
    }

    let locale_method = if force_jp {
        if lem.is_le_available() {
            locale::LocaleMethod::LocaleEmulator
        } else if lem.is_ntleas_available() {
            locale::LocaleMethod::Ntleas
        } else {
            return Err("需要日区启动但未安装 Locale Emulator 或 NTLEAS".into());
        }
    } else {
        match companion_plan.locale_runner {
            CompanionLocaleRunner::LocaleEmulator => {
                if lem.le_path().is_none() {
                    if let Some(ref le) = companion_plan.locale_tool_path {
                        lem.set_custom_le_path(Some(PathBuf::from(le)));
                    }
                }
                if lem.is_le_available() {
                    locale::LocaleMethod::LocaleEmulator
                } else {
                    locale::LocaleMethod::DirectLaunch
                }
            }
            CompanionLocaleRunner::Ntleas => {
                if lem.ntleas_path().is_none() {
                    if let Some(ref nt) = companion_plan.locale_tool_path {
                        lem.set_custom_ntleas_path(Some(PathBuf::from(nt)));
                    }
                }
                if lem.is_ntleas_available() {
                    locale::LocaleMethod::Ntleas
                } else {
                    locale::LocaleMethod::DirectLaunch
                }
            }
            CompanionLocaleRunner::Direct => locale::LocaleMethod::DirectLaunch,
        }
    };

    let locale_str = if force_jp
        || matches!(
            locale_method,
            locale::LocaleMethod::LocaleEmulator | locale::LocaleMethod::Ntleas
        ) {
        "ja-JP"
    } else {
        "zh-CN"
    };
    let spawned_companions = if companion_plan.companions.is_empty() {
        Vec::new()
    } else {
        companion_tools::spawn_companion_tools(&companion_plan)
    };

    let db_ref = db.inner();
    let (session_id, child, spawned_companions) = launch_game_with_companion_rollback(
        spawned_companions,
        || db_ref.start_play_session(&id),
        || {
            lem.launch_with_locale_and_args(
                &exe_path,
                &locale_method,
                locale_str,
                &companion_plan.pre_launch_args,
            )
        },
        |started_session_id, companions| {
            if let Some(session_id) = started_session_id {
                let _ = db_ref.end_play_session(&id, session_id, 0);
            }
            if !companions.is_empty() {
                companion_tools::terminate_spawned_companions(companions);
            }
        },
    )?;
    let child_id = child.id();

    let focus_install_dir = resolve_focus_install_dir(&exe_path, game.install_dir.as_deref());
    monitor.register_with_install_dir(child_id, &session_id, &id, focus_install_dir.clone());
    if let Err(error) = process_monitor::spawn_exit_watcher_with_install_dir(
        child,
        app_handle.clone(),
        focus_install_dir,
    ) {
        monitor.unregister_by_session(&session_id);
        let _ = db_ref.end_play_session(&id, &session_id, 0);
        if !spawned_companions.is_empty() {
            companion_tools::terminate_spawned_companions(spawned_companions);
        }
        return Err(error);
    }

    if companion_plan.close_companions_on_exit && !spawned_companions.is_empty() {
        companion_tools::spawn_companion_exit_cleanup(child_id, spawned_companions);
    }

    if game.metadata.engine.is_none() {
        let _ = db.update_engine(&id, Some(engine_variant.clone()));
    }

    let result = LaunchResult {
        session_id,
        engine: Some(engine_variant),
        engine_name: Some(engine_name),
        locale_method: format!("{:?}", locale_method),
        pid: Some(child_id),
    };

    tracing::info!(
        game_id = %id,
        session_id = %result.session_id,
        pid = child_id,
        engine = %result.engine_name.as_deref().unwrap_or("?"),
        method = %result.locale_method,
        "Game launched"
    );

    Ok(result)
}

fn launch_game_with_companion_rollback<C, S, P, FStart, FSpawn, FRollback>(
    companions: C,
    start_session: FStart,
    spawn_game: FSpawn,
    on_rollback: FRollback,
) -> Result<(S, P, C), String>
where
    FStart: FnOnce() -> Result<S, String>,
    FSpawn: FnOnce() -> Result<P, String>,
    FRollback: FnOnce(Option<&S>, C),
{
    let session_id = match start_session() {
        Ok(session_id) => session_id,
        Err(err) => {
            on_rollback(None, companions);
            return Err(err);
        }
    };
    let child = match spawn_game() {
        Ok(child) => child,
        Err(err) => {
            on_rollback(Some(&session_id), companions);
            return Err(err);
        }
    };
    Ok((session_id, child, companions))
}

fn resolve_platform_launch_uri<'a>(
    exe_path: &'a str,
    launch_uri: Option<&'a str>,
) -> Option<&'a str> {
    let exe_path = exe_path.trim();
    if is_platform_launch_uri(exe_path) {
        return Some(exe_path);
    }

    // A non-empty local path is an explicit user choice and must take priority over
    // stale platform metadata. Only fall back to launch_uri when no launch path was
    // configured at all (legacy platform imports).
    if !exe_path.is_empty() {
        return None;
    }

    launch_uri
        .map(str::trim)
        .filter(|uri| is_platform_launch_uri(uri))
}
fn resolve_engine_detection_dir(
    exe_path: &Path,
    stored_install_dir: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(parent) = exe_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        return Ok(parent.to_path_buf());
    }

    if let Some(stored) = stored_install_dir
        .map(str::trim)
        .filter(|stored| !stored.is_empty())
    {
        return Ok(PathBuf::from(stored));
    }

    std::env::current_dir().map_err(|error| format!("无法确定游戏引擎检测目录: {error}"))
}
fn resolve_focus_install_dir(exe_path: &Path, stored_install_dir: Option<&str>) -> Option<PathBuf> {
    stored_install_dir
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .or_else(|| {
            exe_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(Path::to_path_buf)
        })
}
fn resolve_launch_executable(value: &str) -> Result<PathBuf, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("未设置游戏启动路径".to_string());
    }

    let path = PathBuf::from(value);
    if !path.is_file() {
        return Err(format!("可执行文件不存在: {}", path.display()));
    }
    Ok(path)
}
pub(crate) fn is_platform_launch_uri(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("steam://")
        || lower.starts_with("com.epicgames.launcher://")
        || lower.starts_with("wegame://")
        || lower.starts_with("uplay://")
        || lower.starts_with("origin://")
        || lower.starts_with("origin2://")
        || lower.starts_with("goggalaxy://")
        || lower.starts_with("battlenet://")
        || lower.starts_with("xbox-app://")
        || lower.starts_with("riotclient://")
}

fn is_safe_id_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 128
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn parse_wegame_launch_id(uri: &str) -> Option<&str> {
    let rest = uri
        .trim()
        .strip_prefix("wegame://launch/")
        .or_else(|| uri.trim().strip_prefix("WEGAME://launch/"))?;
    let id = rest.trim_matches('/').split(['?', '#']).next()?;
    if is_safe_id_token(id) {
        Some(id)
    } else {
        None
    }
}

fn parse_gog_game_id(uri: &str) -> Option<&str> {
    let lower_prefix = "goggalaxy://opengameview/";
    let trimmed = uri.trim();
    if trimmed.len() <= lower_prefix.len()
        || !trimmed[..lower_prefix.len()].eq_ignore_ascii_case(lower_prefix)
    {
        return None;
    }
    let id = trimmed[lower_prefix.len()..]
        .trim_matches('/')
        .split(['?', '#'])
        .next()?;
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id)
    } else {
        None
    }
}

fn parse_battlenet_code(uri: &str) -> Option<&str> {
    let prefix = "battlenet://";
    let trimmed = uri.trim();
    if trimmed.len() <= prefix.len() || !trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return None;
    }
    let code = trimmed[prefix.len()..]
        .trim_matches('/')
        .split(['?', '#'])
        .next()?;
    if is_safe_id_token(code) {
        Some(code)
    } else {
        None
    }
}

fn parse_riot_launch_args(uri: &str) -> Option<(String, String)> {
    let prefix = "riotclient://";
    let trimmed = uri.trim();
    if trimmed.len() <= prefix.len() || !trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = &trimmed[prefix.len()..];
    let (prod_part, query_part) = rest.split_once('?').unwrap_or((rest, ""));
    let product = prod_part.trim_matches('/');
    if !is_safe_id_token(product) {
        return None;
    }
    let patchline = query_part
        .split('&')
        .find_map(|kv| kv.strip_prefix("patchline="))
        .filter(|v| is_safe_id_token(v))
        .unwrap_or("live");
    Some((product.to_string(), patchline.to_string()))
}

fn parse_xbox_aumid(uri: &str) -> Option<&str> {
    let prefix = "xbox-app://";
    let trimmed = uri.trim();
    if trimmed.len() <= prefix.len() || !trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return None;
    }
    let aumid = trimmed[prefix.len()..].trim();
    let valid = !aumid.is_empty()
        && aumid.len() <= 256
        && aumid.contains('!')
        && aumid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '!'));
    if valid {
        Some(aumid)
    } else {
        None
    }
}

/// 统一分发第三方平台启动 URI：
/// - 对提供原生 CLI 参数的平台（WeGame / GOG Galaxy / Battle.net / Riot / Xbox）优先走安全参数数组直接拉起；
/// - 其余协议（Steam / Epic / Ubisoft / EA 等）交由系统注册表协议打开。
fn launch_platform_uri(uri: &str) -> Result<(), String> {
    let trimmed = uri.trim();

    if let Some(game_id) = parse_wegame_launch_id(trimmed) {
        if let Some(wg_dir) = crate::platform_scanners::find_wegame_install_path() {
            let launcher = [wg_dir.join("tgp_daemon.exe"), wg_dir.join("wegame.exe")]
                .into_iter()
                .find(|p| p.is_file());
            if let Some(exe) = launcher {
                std::process::Command::new(&exe)
                    .arg(format!("/StartFor={game_id}"))
                    .current_dir(&wg_dir)
                    .spawn()
                    .map_err(|e| format!("无法拉起 WeGame 客户端 ({}): {e}", exe.display()))?;
                return Ok(());
            }
        }
        return open::that(trimmed)
            .map_err(|e| format!("未找到本机 WeGame 客户端且协议打开失败: {e}"));
    }

    if let Some(game_id) = parse_gog_game_id(trimmed) {
        if let Some(galaxy) = crate::platform_scanners::find_gog_galaxy_exe() {
            std::process::Command::new(&galaxy)
                .arg("/command=runGame")
                .arg(format!("/gameId={game_id}"))
                .spawn()
                .map_err(|e| format!("无法拉起 GOG Galaxy: {e}"))?;
            return Ok(());
        }
        return open::that(trimmed).map_err(|e| e.to_string());
    }

    if let Some(code) = parse_battlenet_code(trimmed) {
        if let Some(bnet) = crate::platform_scanners::find_battlenet_exe() {
            std::process::Command::new(&bnet)
                .arg(format!("--exec=launch {code}"))
                .spawn()
                .map_err(|e| format!("无法拉起战网客户端: {e}"))?;
            return Ok(());
        }
        return open::that(trimmed).map_err(|e| e.to_string());
    }

    if let Some((product, patchline)) = parse_riot_launch_args(trimmed) {
        let riot_exe = crate::platform_scanners::find_riot_client_exe()
            .ok_or_else(|| "未检测到 RiotClientServices.exe，请确认拳头客户端已安装".to_string())?;
        std::process::Command::new(&riot_exe)
            .arg(format!("--launch-product={product}"))
            .arg(format!("--launch-patchline={patchline}"))
            .spawn()
            .map_err(|e| format!("无法拉起拳头客户端: {e}"))?;
        return Ok(());
    }

    if let Some(aumid) = parse_xbox_aumid(trimmed) {
        #[cfg(windows)]
        {
            std::process::Command::new("explorer.exe")
                .arg(format!(r"shell:AppsFolder\{aumid}"))
                .spawn()
                .map_err(|e| format!("无法通过 AppsFolder 启动 Xbox 游戏: {e}"))?;
            return Ok(());
        }
        #[cfg(not(windows))]
        {
            let _ = aumid;
            return Err("Xbox / Microsoft Store 游戏仅支持在 Windows 上启动".to_string());
        }
    }

    open::that(trimmed).map_err(|e| e.to_string())
}

#[cfg(test)]
mod launch_path_tests {
    use super::{
        resolve_engine_detection_dir, resolve_launch_executable, resolve_platform_launch_uri,
    };
    use std::fs;

    #[test]
    fn edited_executable_parent_wins_over_stale_install_directory() {
        let root = std::env::temp_dir().join(format!("moeplay-engine-dir-{}", std::process::id()));
        let original_dir = root.join("original");
        let translated_dir = root.join("translated");
        fs::create_dir_all(&original_dir).unwrap();
        fs::create_dir_all(&translated_dir).unwrap();
        let translated_exe = translated_dir.join("translated.exe");
        fs::write(&translated_exe, b"translated").unwrap();

        let selected = resolve_engine_detection_dir(
            &translated_exe,
            Some(original_dir.to_string_lossy().as_ref()),
        )
        .unwrap();
        assert_eq!(selected, translated_dir);
        assert_ne!(selected, original_dir);

        fs::remove_dir_all(root).ok();
    }
    #[test]
    fn local_selected_path_wins_over_stale_platform_uri() {
        let selected = resolve_platform_launch_uri(
            r"D:\Games\Translated\translated.exe",
            Some("steam://rungameid/123"),
        );
        assert_eq!(selected, None);
    }

    #[test]
    fn platform_uri_in_exe_path_or_legacy_fallback_is_supported() {
        assert_eq!(
            resolve_platform_launch_uri("steam://rungameid/123", None),
            Some("steam://rungameid/123")
        );
        assert_eq!(
            resolve_platform_launch_uri("", Some("steam://rungameid/456")),
            Some("steam://rungameid/456")
        );
    }
    #[test]
    fn selected_path_wins_over_other_executables_in_the_install_directory() {
        let root = std::env::temp_dir().join(format!("moeplay-launch-path-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let original = root.join("original.exe");
        let translated = root.join("translated.exe");
        fs::write(&original, b"original").unwrap();
        fs::write(&translated, b"translated").unwrap();

        let selected = resolve_launch_executable(&translated.to_string_lossy()).unwrap();
        assert_eq!(selected, translated);
        assert_ne!(selected, original);

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn empty_or_missing_selected_path_is_rejected() {
        assert!(resolve_launch_executable("  ").is_err());
        assert!(resolve_launch_executable("this-file-does-not-exist.exe").is_err());
    }

    #[test]
    fn companion_rollback_fires_on_session_and_spawn_errors_only() {
        use super::launch_game_with_companion_rollback;

        let mut rolled_back: Option<(Option<String>, Vec<u32>)> = None;
        let session_err = launch_game_with_companion_rollback(
            vec![101u32, 102u32],
            || Err::<String, _>("session failed".to_string()),
            || Ok::<u32, _>(999),
            |sid, comps| rolled_back = Some((sid.cloned(), comps)),
        );
        assert_eq!(session_err, Err("session failed".to_string()));
        assert_eq!(rolled_back, Some((None, vec![101, 102])));

        let mut rolled_back = None;
        let spawn_err = launch_game_with_companion_rollback(
            vec![201u32],
            || Ok::<String, _>("sess-1".to_string()),
            || Err::<u32, _>("spawn failed".to_string()),
            |sid, comps| rolled_back = Some((sid.cloned(), comps)),
        );
        assert_eq!(spawn_err, Err("spawn failed".to_string()));
        assert_eq!(rolled_back, Some((Some("sess-1".to_string()), vec![201])));

        let mut rollback_called = false;
        let ok = launch_game_with_companion_rollback(
            vec![301u32],
            || Ok::<String, _>("sess-2".to_string()),
            || Ok::<u32, _>(4242),
            |_sid, _comps| rollback_called = true,
        );
        assert_eq!(ok, Ok(("sess-2".to_string(), 4242, vec![301])));
        assert!(!rollback_called);
    }

    #[test]
    fn third_party_protocol_parsers_validate_and_reject_unsafe_tokens() {
        use super::{
            is_platform_launch_uri, parse_battlenet_code, parse_gog_game_id,
            parse_riot_launch_args, parse_wegame_launch_id, parse_xbox_aumid,
        };

        assert!(is_platform_launch_uri("wegame://launch/2002122"));
        assert!(is_platform_launch_uri(
            "origin2://game/launch/?offerIds=123"
        ));
        assert!(is_platform_launch_uri("battlenet://Pro"));
        assert!(is_platform_launch_uri(
            "xbox-app://Microsoft.Foo_8wekyb3d8bbwe!App"
        ));
        assert!(is_platform_launch_uri(
            "riotclient://valorant?patchline=live"
        ));

        assert_eq!(
            parse_wegame_launch_id("wegame://launch/2002122"),
            Some("2002122")
        );
        assert_eq!(
            parse_wegame_launch_id("wegame://launch/2002122 & calc"),
            None
        );
        assert_eq!(
            parse_gog_game_id("goggalaxy://openGameView/1207658924"),
            Some("1207658924")
        );
        assert_eq!(parse_gog_game_id("goggalaxy://openGameView/abc"), None);
        assert_eq!(parse_battlenet_code("battlenet://Pro/"), Some("Pro"));
        assert_eq!(
            parse_riot_launch_args("riotclient://league_of_legends?patchline=live"),
            Some(("league_of_legends".to_string(), "live".to_string()))
        );
        assert_eq!(
            parse_xbox_aumid("xbox-app://Microsoft.624F8B84B80_8wekyb3d8bbwe!ForzaHorizon5"),
            Some("Microsoft.624F8B84B80_8wekyb3d8bbwe!ForzaHorizon5")
        );
        assert_eq!(parse_xbox_aumid("xbox-app://missing-bang"), None);
        assert_eq!(parse_xbox_aumid("xbox-app://foo!bar;calc"), None);
    }
}
