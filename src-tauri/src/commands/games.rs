use crate::db::Database;
use crate::models::{Game, GameAlias, Tag};
use std::path::{Path, PathBuf};
use tauri::{Emitter, State};

// ===== Game query =====

#[tauri::command]
pub fn get_games(db: State<'_, Database>) -> Vec<Game> {
    db.get_games()
}

#[tauri::command]
pub fn get_game(db: State<'_, Database>, id: String) -> Result<Game, String> {
    db.get_game(&id)
}

#[tauri::command]
pub fn search_games(db: State<'_, Database>, query: String) -> Vec<Game> {
    db.search_games(&query)
}

// ===== Game CRUD =====

fn add_game_from_local_path(
    db: &Database,
    app_handle: &tauri::AppHandle,
    raw_path: &Path,
) -> Result<Game, String> {
    if !raw_path.exists() {
        return Err("文件或目录不存在".to_string());
    }

    let (exe_path, install_dir) = if raw_path.is_dir() {
        let best = crate::archive::find_best_exe(raw_path)
            .ok_or_else(|| "所选目录中未找到有效的游戏可执行文件".to_string())?;
        (best.path, raw_path.to_path_buf())
    } else {
        let dir = raw_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        (raw_path.to_path_buf(), dir)
    };

    let exe_str = exe_path.to_string_lossy().to_string();
    let name = crate::auto_scrape::infer_smart_game_title(&exe_path, Some(&install_dir));
    let existing = db.get_games();
    if crate::auto_scrape::is_duplicate(&name, &exe_str, &existing) {
        return Err(format!("游戏已存在: {name}"));
    }

    let mut game = Game::new(name, exe_str);
    game.install_dir = Some(install_dir.to_string_lossy().to_string());
    if let Some(ec) = crate::locale::EngineLibrary::detect_engine(&install_dir) {
        game.metadata.engine = Some(format!("{:?}", ec.engine));
    }

    let added = db.add_game(game)?;
    let _ = app_handle.emit(
        "import-event",
        crate::import::ImportEvent::GameImported {
            game_id: added.id.clone(),
            name: added.name.clone(),
        },
    );

    if db.get_settings().auto_scrape {
        crate::auto_scrape::spawn_auto_scrape_games(
            Some(app_handle.clone()),
            vec![(added.id.clone(), added.name.clone())],
        );
    }

    Ok(added)
}

#[tauri::command]
pub fn add_game_by_path(
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
    path: String,
) -> Result<Game, String> {
    let path = PathBuf::from(&path);
    add_game_from_local_path(&db, &app_handle, &path)
}

#[tauri::command]
pub fn add_game_by_dialog(
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
) -> Result<Game, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (db, app_handle);
        Err("游戏文件选择器仅支持桌面端".to_string())
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let file = rfd::FileDialog::new()
            .set_title("选择游戏可执行文件")
            .add_filter("可执行文件", &["exe", "bat", "cmd", "lnk", "msi"])
            .add_filter("所有文件", &["*"])
            .pick_file();

        match file {
            Some(path) => add_game_from_local_path(&db, &app_handle, &path),
            None => Err("已取消".to_string()),
        }
    }
}

#[tauri::command]
pub fn delete_game(db: State<'_, Database>, id: String) -> Result<(), String> {
    db.delete_game(&id)
}

#[tauri::command]
pub fn update_game(db: State<'_, Database>, game: Game) -> Result<Game, String> {
    db.update_game(game)
}

#[tauri::command]
pub fn import_games_from_dir(
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
    dir: String,
) -> Result<Vec<Game>, String> {
    let dir_path = PathBuf::from(&dir);
    if !dir_path.is_dir() {
        return Err("目录不存在".to_string());
    }

    let auto_scrape = db.get_settings().auto_scrape;
    let mut state = crate::auto_scrape::PipelineState::default();
    let imported_pairs =
        crate::auto_scrape::run_full_pipeline(&db, &dir_path, auto_scrape, &mut state);

    let mut imported = Vec::with_capacity(imported_pairs.len());
    for (id, name) in &imported_pairs {
        let _ = app_handle.emit(
            "import-event",
            crate::import::ImportEvent::GameImported {
                game_id: id.clone(),
                name: name.clone(),
            },
        );
        if let Ok(g) = db.get_game(id) {
            imported.push(g);
        }
    }

    if auto_scrape && !imported_pairs.is_empty() {
        crate::auto_scrape::spawn_auto_scrape_games(Some(app_handle), imported_pairs);
    }

    Ok(imported)
}

// ===== Basic game fields =====

#[tauri::command]
pub fn update_game_name(db: State<'_, Database>, id: String, name: String) -> Result<Game, String> {
    db.update_game_name(&id, name)
}

#[tauri::command]
pub fn update_game_description(
    db: State<'_, Database>,
    id: String,
    description: Option<String>,
) -> Result<Game, String> {
    db.update_game_description(&id, description)
}

#[tauri::command]
pub fn update_game_cover(
    db: State<'_, Database>,
    id: String,
    cover: Option<String>,
) -> Result<Game, String> {
    db.update_game_cover(&id, cover)
}

#[tauri::command]
pub fn update_game_background(
    db: State<'_, Database>,
    id: String,
    background: Option<String>,
) -> Result<Game, String> {
    db.update_game_background(&id, background)
}

#[tauri::command]
pub fn update_game_icon(
    db: State<'_, Database>,
    id: String,
    icon: Option<String>,
) -> Result<Game, String> {
    db.update_game_icon(&id, icon)
}

#[tauri::command]
pub fn update_game_type(
    db: State<'_, Database>,
    id: String,
    game_type: Option<String>,
) -> Result<Game, String> {
    db.update_game_type(&id, game_type)
}

#[tauri::command]
pub fn update_install_dir(
    db: State<'_, Database>,
    id: String,
    install_dir: Option<String>,
) -> Result<Game, String> {
    db.update_install_dir(&id, install_dir)
}

#[tauri::command]
pub fn update_exe_path(
    db: State<'_, Database>,
    id: String,
    exe_path: String,
) -> Result<Game, String> {
    db.update_exe_path(&id, exe_path)
}

// ===== Quick toggles =====

#[tauri::command]
pub fn toggle_favorite(db: State<'_, Database>, id: String) -> Result<Game, String> {
    db.toggle_favorite(&id)
}

#[tauri::command]
pub fn toggle_hidden(db: State<'_, Database>, id: String) -> Result<Game, String> {
    db.toggle_hidden(&id)
}

// ===== Simple tags =====

#[tauri::command]
pub fn add_simple_tag(db: State<'_, Database>, id: String, tag: String) -> Result<Game, String> {
    db.add_simple_tag(&id, tag)
}

#[tauri::command]
pub fn remove_simple_tag(db: State<'_, Database>, id: String, tag: String) -> Result<Game, String> {
    db.remove_simple_tag(&id, &tag)
}

#[tauri::command]
pub fn set_simple_tags(
    db: State<'_, Database>,
    id: String,
    tags: Vec<String>,
) -> Result<Game, String> {
    db.set_simple_tags(&id, tags)
}

// ===== Rich tags =====

#[tauri::command]
pub fn add_tag_entry(db: State<'_, Database>, id: String, tag: Tag) -> Result<Game, String> {
    db.add_tag_entry(&id, tag)
}

#[tauri::command]
pub fn remove_tag_entry(
    db: State<'_, Database>,
    id: String,
    tag_name: String,
) -> Result<Game, String> {
    db.remove_tag_entry(&id, &tag_name)
}

#[tauri::command]
pub fn update_tag_entry(
    db: State<'_, Database>,
    id: String,
    tag_name: String,
    tag: Tag,
) -> Result<Game, String> {
    db.update_tag_entry(&id, &tag_name, tag)
}

#[tauri::command]
pub fn set_tag_entries(
    db: State<'_, Database>,
    id: String,
    tags: Vec<Tag>,
) -> Result<Game, String> {
    db.set_tag_entries(&id, tags)
}

// ===== Aliases =====

#[tauri::command]
pub fn add_game_alias(
    db: State<'_, Database>,
    id: String,
    alias: GameAlias,
) -> Result<Game, String> {
    db.add_alias(&id, alias)
}

#[tauri::command]
pub fn remove_game_alias(
    db: State<'_, Database>,
    id: String,
    alias_name: String,
) -> Result<Game, String> {
    db.remove_alias(&id, &alias_name)
}

#[tauri::command]
pub fn set_primary_alias(
    db: State<'_, Database>,
    id: String,
    alias_name: String,
) -> Result<Game, String> {
    db.set_primary_alias(&id, &alias_name)
}

#[tauri::command]
pub fn set_game_aliases(
    db: State<'_, Database>,
    id: String,
    aliases: Vec<GameAlias>,
) -> Result<Game, String> {
    db.set_aliases(&id, aliases)
}
