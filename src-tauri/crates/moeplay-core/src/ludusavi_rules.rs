//! Pure Ludusavi rule models, built-in seed index, matching, and save-path validation.
//!
//! Performs zero filesystem I/O or host directory discovery; callers supply the
//! placeholder environment map and handle any symlink canonicalization or stat checks.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, PathBuf};
use std::sync::OnceLock;

/// A single save-path rule from a Ludusavi manifest or built-in seed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestFileRule {
    pub path: String,
    #[serde(default)]
    pub os: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Normalized entry for one game in a [`LudusaviIndex`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LudusaviEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ManifestFileRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_dir: Vec<String>,
}

/// In-memory index of Ludusavi game save rules.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LudusaviIndex {
    pub entries: HashMap<String, LudusaviEntry>,
}

impl LudusaviIndex {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Merge another index into `self`, letting `other` override matching keys.
    pub fn merge(&mut self, other: LudusaviIndex) {
        for (key, entry) in other.entries {
            self.entries.insert(key, entry);
        }
    }
}

/// Lookup metadata supplied for resolving save candidates of a game.
#[derive(Debug, Clone, Default)]
pub struct ManifestLookupQuery {
    pub game_name: String,
    pub original_name: Option<String>,
    pub aliases: Vec<String>,
    pub steam_app_id: Option<String>,
    pub install_dir: Option<PathBuf>,
    pub developer: Option<String>,
}

/// Return the built-in curated VN / popular PC save rule seed.
pub fn builtin_index() -> &'static LudusaviIndex {
    static INDEX: OnceLock<LudusaviIndex> = OnceLock::new();
    INDEX.get_or_init(build_builtin_index)
}

fn build_builtin_index() -> LudusaviIndex {
    let mut entries = HashMap::new();
    let mut add = |name: &str, steam_id: Option<&str>, aliases: &[&str], paths: &[&str]| {
        entries.insert(
            name.to_string(),
            LudusaviEntry {
                name: name.to_string(),
                steam_id: steam_id.map(ToString::to_string),
                aliases: aliases.iter().map(|s| (*s).to_string()).collect(),
                files: paths
                    .iter()
                    .map(|p| ManifestFileRule {
                        path: (*p).to_string(),
                        os: vec!["windows".to_string()],
                        tags: vec!["save".to_string()],
                    })
                    .collect(),
                install_dir: Vec::new(),
            },
        );
    };

    add(
        "Stardew Valley",
        Some("413150"),
        &["星露谷物语"],
        &["<winAppData>/StardewValley/Saves"],
    );
    add(
        "Hollow Knight",
        Some("367520"),
        &["空洞骑士"],
        &["<winLocalAppDataLow>/Team Cherry/Hollow Knight"],
    );
    add(
        "Terraria",
        Some("105600"),
        &["泰拉瑞亚"],
        &[
            "<winDocuments>/My Games/Terraria/Players",
            "<winDocuments>/My Games/Terraria/Worlds",
        ],
    );
    add("Celeste", Some("504230"), &["蔚蓝"], &["<base>/Saves"]);
    add(
        "Elden Ring",
        Some("1245620"),
        &["艾尔登法环"],
        &["<winAppData>/EldenRing"],
    );
    add(
        "Undertale",
        Some("391540"),
        &["传说之下"],
        &["<winLocalAppData>/UNDERTALE"],
    );
    add(
        "Slay the Spire",
        Some("646570"),
        &["杀戮尖塔"],
        &["<base>/preferences", "<base>/saves"],
    );
    add(
        "Steins;Gate",
        Some("412830"),
        &["STEINS;GATE", "命运石之门", "シュタインズ・ゲート"],
        &["<winDocuments>/My Games/mages_steam/STEINS;GATE"],
    );
    add(
        "CLANNAD",
        Some("324160"),
        &["クラナド"],
        &["<winAppData>/Key/CLANNAD", "<base>/savedata"],
    );
    add(
        "Summer Pockets",
        Some("897220"),
        &[
            "Summer Pockets REFLECTION BLUE",
            "サマーポケッツ",
            "夏日口袋",
        ],
        &["<winAppData>/Key/Summer Pockets"],
    );
    add(
        "Fate/stay night REMASTERED",
        Some("2396980"),
        &["Fate/stay night", "フェイト/ステイナイト"],
        &["<winSavedGames>/Fate/stay night REMASTERED"],
    );
    add(
        "Tsukihime",
        None,
        &["月姫", "月姬"],
        &["<winAppData>/TYPE-MOON/Tsukihime"],
    );
    add(
        "Doki Doki Literature Club",
        Some("698780"),
        &["DDLC", "心跳文学部"],
        &["<winAppData>/RenPy/DDLC-1454445547"],
    );
    add(
        "NEKOPARA Vol. 1",
        Some("333600"),
        &["ネコぱら Vol.1", "巧克力与香子兰"],
        &["<winAppData>/NEKO WORKs/nekopara_vol1"],
    );
    add(
        "Senren * Banka",
        Some("1144400"),
        &["千恋＊万花", "千恋万花", "SenrenBanka"],
        &["<winAppData>/Yuzusoft/SenrenBanka"],
    );
    add(
        "Riddle Joker",
        Some("1277930"),
        &["リドルジョーカー"],
        &["<winAppData>/Yuzusoft/RiddleJoker"],
    );
    add(
        "Sanoba Witch",
        Some("888790"),
        &["サノバウィッチ", "魔女的夜宴"],
        &["<winAppData>/Yuzusoft/SanobaWitch"],
    );
    add(
        "Aokana - Four Rhythms Across the Blue",
        Some("1044620"),
        &["蒼の彼方のフォーリズム", "苍之彼方的四重奏", "Aokana"],
        &["<winAppData>/sprite/Aokana"],
    );
    add(
        "ATRI -My Dear Moments-",
        Some("1230140"),
        &["ATRI", "アトリ"],
        &["<winAppData>/ANIPLEX.EXE/ATRI"],
    );
    add(
        "Higurashi When They Cry Hou - Ch.1 Onikakushi",
        Some("310360"),
        &["ひぐらしのなく頃に", "寒蝉鸣泣之时"],
        &["<winAppData>/MangaGamer/Higurashi"],
    );

    LudusaviIndex { entries }
}

/// Find the best matching entry in `index`, prioritizing exact Steam App ID over normalized title.
pub fn find_matching_entry<'a>(
    index: &'a LudusaviIndex,
    query: &ManifestLookupQuery,
) -> Option<(&'a LudusaviEntry, String)> {
    // 1. Exact Steam App ID match takes highest priority.
    if let Some(steam_id) = query
        .steam_app_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(entry) = index
            .entries
            .values()
            .find(|e| e.steam_id.as_deref().map(str::trim) == Some(steam_id))
        {
            return Some((entry, format!("ludusavi:steam:{steam_id}")));
        }
    }

    // 2. Normalized title / original_name / alias match.
    let mut query_titles = vec![normalize_title(&query.game_name)];
    if let Some(orig) = query.original_name.as_deref() {
        query_titles.push(normalize_title(orig));
    }
    for alias in &query.aliases {
        query_titles.push(normalize_title(alias));
    }
    query_titles.retain(|t| !t.is_empty());
    if query_titles.is_empty() {
        return None;
    }

    let mut entry_keys: Vec<&String> = index.entries.keys().collect();
    entry_keys.sort();

    for key in entry_keys {
        let entry = &index.entries[key];
        let mut candidates = vec![normalize_title(&entry.name)];
        for alias in &entry.aliases {
            candidates.push(normalize_title(alias));
        }
        if candidates
            .iter()
            .any(|cand| !cand.is_empty() && query_titles.iter().any(|qt| qt == cand))
        {
            return Some((entry, format!("ludusavi:title:{}", entry.name)));
        }
    }

    None
}

/// Normalize a game title or alias for punctuation-insensitive, lowercase matching.
pub fn normalize_title(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Map `std::env::consts::OS` to Ludusavi's manifest OS label.
pub fn current_ludusavi_os() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "mac",
        other => other,
    }
}

/// Expand placeholders and run pure path-safety validation with zero filesystem I/O.
///
/// Returns `(expanded_path, placeholder_root)` so callers performing disk checks can
/// additionally verify canonicalized symlink containment against `placeholder_root`.
pub fn expand_and_validate_save_path(
    template: &str,
    env: &HashMap<String, PathBuf>,
) -> Option<(PathBuf, Option<PathBuf>)> {
    let trimmed = template.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    // Reject parent traversal before expansion too.
    if has_parent_traversal(trimmed) {
        return None;
    }

    let (expanded_str, placeholder_root) = expand_placeholders(trimmed, env)?;
    if expanded_str.is_empty() || expanded_str.contains('\0') {
        return None;
    }
    // Reject unresolved placeholders like <foo>.
    if expanded_str.contains('<') || expanded_str.contains('>') {
        return None;
    }
    // Strip trailing wildcard suffix (e.g. `/*` or `\*`), reject interior globs.
    let cleaned = strip_trailing_glob(&expanded_str)?;
    if has_parent_traversal(&cleaned) {
        return None;
    }
    if !is_absolute_path_str(&cleaned) || is_bare_or_system_root(&cleaned) {
        return None;
    }

    let path = PathBuf::from(&cleaned);
    // Reject path components that contain `..`.
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }

    // Require at least one child segment beyond the expanded placeholder root
    // so rules cannot accidentally target all of `<home>`, `<winAppData>`, or `<base>`.
    if let Some(root) = &placeholder_root {
        let root_str = normalize_for_prefix(&root.to_string_lossy());
        let target_str = normalize_for_prefix(&cleaned);
        if target_str == root_str {
            return None;
        }
        let expected_prefix = format!("{}/", root_str.trim_end_matches('/'));
        if !target_str.starts_with(&expected_prefix) {
            return None;
        }
    }

    Some((path, placeholder_root))
}

/// Expand `<placeholder>` tokens using `env`, returning the expanded string and first root path.
pub fn expand_placeholders(
    template: &str,
    env: &HashMap<String, PathBuf>,
) -> Option<(String, Option<PathBuf>)> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    let mut first_root: Option<PathBuf> = None;

    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        let end = after_start.find('>')?;
        let key = &after_start[..end];
        if key.is_empty() {
            return None;
        }
        let value = lookup_env_key(env, key)?;
        let value_str = value.to_string_lossy();
        if value_str.trim().is_empty() {
            return None;
        }
        if first_root.is_none() {
            first_root = Some(value.clone());
        }
        out.push_str(value_str.trim_end_matches(['/', '\\']));
        rest = &after_start[end + 1..];
    }
    out.push_str(rest);

    Some((out, first_root))
}

fn lookup_env_key<'a>(env: &'a HashMap<String, PathBuf>, key: &str) -> Option<&'a PathBuf> {
    env.get(key)
        .or_else(|| if key == "game" { env.get("base") } else { None })
}

/// Strip trailing `/*` or `\*` suffixes and reject any remaining glob characters.
pub fn strip_trailing_glob(path: &str) -> Option<String> {
    let mut s = path.trim_end_matches(['/', '\\']).to_string();
    while s.ends_with("/*") || s.ends_with("\\*") {
        s.truncate(s.len() - 2);
        s = s.trim_end_matches(['/', '\\']).to_string();
    }
    if s.contains('*') || s.contains('?') {
        return None;
    }
    (!s.is_empty()).then_some(s)
}

/// Return `true` when any `/` or `\` separated path segment is `..`.
pub fn has_parent_traversal(path: &str) -> bool {
    path.split(['/', '\\']).any(|seg| seg == "..")
}

/// Return `true` for POSIX absolute paths or Windows drive-letter paths.
pub fn is_absolute_path_str(path: &str) -> bool {
    let bytes = path.as_bytes();
    if path.starts_with('/') {
        return true;
    }
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    false
}

/// Normalize path separators (and ASCII casing on Windows) for prefix containment checks.
pub fn normalize_for_prefix(path: &str) -> String {
    let stripped = path.replace('\\', "/");
    let trimmed = stripped.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Return `true` for bare drive roots or top-level OS/profile directories.
pub fn is_bare_or_system_root(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return true;
    }

    // Bare Windows drive root like `C:` or `C:/`
    let bytes = trimmed.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }

    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "/home" | "/users" | "/root" | "/tmp" | "/var" | "/etc" | "/usr" | "/opt" | "/mnt"
    ) {
        return true;
    }

    // Bare Windows top-level system / profile roots such as `C:/Users` or `C:/Windows`.
    if bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/' {
        let after_drive = &lower[3..];
        if !after_drive.contains('/')
            && matches!(
                after_drive,
                "users" | "windows" | "program files" | "program files (x86)" | "programdata"
            )
        {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_env() -> HashMap<String, PathBuf> {
        let mut env = HashMap::new();
        env.insert(
            "winAppData".to_string(),
            PathBuf::from("C:/Users/Alice/AppData/Roaming"),
        );
        env.insert("home".to_string(), PathBuf::from("C:/Users/Alice"));
        env.insert("base".to_string(), PathBuf::from("C:/Games/DemoGame"));
        env
    }

    #[test]
    fn builtin_index_is_populated_and_merge_overrides_keys() {
        let mut index = builtin_index().clone();
        let initial_len = index.len();
        assert!(!index.is_empty());
        assert!(index.entries.contains_key("Steins;Gate"));

        let mut override_index = LudusaviIndex::default();
        override_index.entries.insert(
            "Steins;Gate".to_string(),
            LudusaviEntry {
                name: "Steins;Gate".to_string(),
                steam_id: Some("999999".to_string()),
                aliases: vec![],
                files: vec![],
                install_dir: vec![],
            },
        );
        index.merge(override_index);
        assert_eq!(index.len(), initial_len);
        assert_eq!(
            index.entries["Steins;Gate"].steam_id.as_deref(),
            Some("999999")
        );
    }

    #[test]
    fn finds_steam_app_id_before_normalized_title_and_aliases() {
        let mut index = LudusaviIndex::default();
        index.entries.insert(
            "Title Entry".to_string(),
            LudusaviEntry {
                name: "Title Entry".to_string(),
                steam_id: Some("111".to_string()),
                aliases: vec![],
                files: vec![],
                install_dir: vec![],
            },
        );
        index.entries.insert(
            "Steam Entry".to_string(),
            LudusaviEntry {
                name: "Steam Entry".to_string(),
                steam_id: Some("222".to_string()),
                aliases: vec!["别名游戏".to_string()],
                files: vec![],
                install_dir: vec![],
            },
        );

        let steam_query = ManifestLookupQuery {
            game_name: "Title Entry".to_string(),
            steam_app_id: Some(" 222 ".to_string()),
            ..Default::default()
        };
        let (entry, rule) = find_matching_entry(&index, &steam_query).unwrap();
        assert_eq!(entry.name, "Steam Entry");
        assert_eq!(rule, "ludusavi:steam:222");

        let alias_query = ManifestLookupQuery {
            game_name: "Localized".to_string(),
            original_name: Some("千恋万花".to_string()),
            ..Default::default()
        };
        let (vn, vn_rule) = find_matching_entry(builtin_index(), &alias_query).unwrap();
        assert_eq!(vn.name, "Senren * Banka");
        assert_eq!(vn_rule, "ludusavi:title:Senren * Banka");
    }

    #[test]
    fn validates_save_paths_and_rejects_escapes_globs_and_roots() {
        let env = sample_env();

        let (valid, root) = expand_and_validate_save_path("<game>/Saves/*", &env).unwrap();
        assert_eq!(valid, PathBuf::from("C:/Games/DemoGame/Saves"));
        assert_eq!(root, Some(PathBuf::from("C:/Games/DemoGame")));

        for bad in [
            "",
            "C:\\",
            "/",
            "/home",
            "C:\\Users",
            "<winAppData>",
            "<winAppData>/../secret",
            "<base>\\..\\other",
            "<home>/../../etc/passwd",
            "<winAppData>/Game/*/Saves",
            "<winAppData>/Game/save?.dat",
            "<missing>/Game/Saves",
            "relative/path/Saves",
        ] {
            assert!(
                expand_and_validate_save_path(bad, &env).is_none(),
                "expected rejection for {bad}"
            );
        }
    }

    #[test]
    fn json_round_trips_index() {
        let encoded = serde_json::to_string(builtin_index()).unwrap();
        let decoded: LudusaviIndex = serde_json::from_str(&encoded).unwrap();
        assert_eq!(&decoded, builtin_index());
    }
}
