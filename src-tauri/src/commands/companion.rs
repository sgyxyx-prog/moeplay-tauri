// 萌游 MoeGame · 伴生工具（LE / NTLEAS / Magpie / LunaTranslator）命令

use crate::companion_tools::{self, DetectedCompanionTools, GameCompanionProfile};
use tauri::Manager;

/// 探测本机安装的伴生工具路径（非 Windows 平台返回全 null）。
#[tauri::command]
pub fn detect_companion_tools() -> DetectedCompanionTools {
    companion_tools::detect_companion_tools()
}

/// 读取指定游戏的伴生工具启动配置；未配置时返回默认值。
#[tauri::command]
pub fn get_game_companion_profile(
    game_id: String,
    app: tauri::AppHandle,
) -> Result<GameCompanionProfile, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("应用数据目录不可用: {e}"))?;
    companion_tools::load_game_profile(&app_data_dir, &game_id)
}

/// 原子保存指定游戏的伴生工具启动配置。
#[tauri::command]
pub fn set_game_companion_profile(
    game_id: String,
    profile: GameCompanionProfile,
    app: tauri::AppHandle,
) -> Result<GameCompanionProfile, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("应用数据目录不可用: {e}"))?;
    companion_tools::save_game_profile(&app_data_dir, &game_id, &profile)
}
