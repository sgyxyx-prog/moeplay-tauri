//! Offline-ready Ludusavi manifest parser, cache, and safe save-path resolver.
//!
//! Provides deterministic placeholder expansion with strict path-safety checks
//! so malformed manifests or missing environment variables never panic or
//! resolve to bare roots / parent-directory traversals.

use crate::sync::saves::SaveCandidateDir;
pub use moeplay_core::ludusavi_rules::{
    builtin_index, current_ludusavi_os, expand_and_validate_save_path, expand_placeholders,
    find_matching_entry, has_parent_traversal, is_absolute_path_str, is_bare_or_system_root,
    normalize_for_prefix, normalize_title, strip_trailing_glob, LudusaviEntry, LudusaviIndex,
    ManifestFileRule, ManifestLookupQuery,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct RawManifestEntry {
    #[serde(default)]
    alias: Option<String>,
    #[serde(default)]
    files: HashMap<String, RawFileMeta>,
    #[serde(default, rename = "installDir")]
    install_dir: HashMap<String, serde_yaml::Value>,
    #[serde(default)]
    steam: Option<RawSteamMeta>,
}

#[derive(Debug, Default, Deserialize)]
struct RawFileMeta {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<RawWhenConstraint>,
}

#[derive(Debug, Default, Deserialize)]
struct RawWhenConstraint {
    #[serde(default)]
    os: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawSteamMeta {
    #[serde(default)]
    id: Option<serde_yaml::Value>,
}

/// Parse a Ludusavi `manifest.yaml` document into a [`LudusaviIndex`].
pub fn parse_manifest_yaml(yaml: &str) -> Result<LudusaviIndex, String> {
    if yaml.trim().is_empty() {
        return Ok(LudusaviIndex::default());
    }

    let raw_map: HashMap<String, RawManifestEntry> = serde_yaml::from_str(yaml)
        .map_err(|e| format!("failed to parse ludusavi manifest: {e}"))?;

    let mut entries: HashMap<String, LudusaviEntry> = HashMap::new();
    let mut pending_aliases: Vec<(String, String)> = Vec::new();

    for (name, raw) in raw_map {
        if let Some(target) = raw
            .alias
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            pending_aliases.push((name.clone(), target.to_string()));
            continue;
        }

        let steam_id = raw.steam.and_then(|s| match s.id {
            Some(serde_yaml::Value::Number(n)) => Some(n.to_string()),
            Some(serde_yaml::Value::String(st)) => {
                let trimmed = st.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            _ => None,
        });

        let mut files: Vec<ManifestFileRule> = raw
            .files
            .into_iter()
            .filter_map(|(path, meta)| {
                let trimmed = path.trim();
                if trimmed.is_empty() {
                    return None;
                }
                if !meta.tags.is_empty()
                    && !meta.tags.iter().any(|t| t.eq_ignore_ascii_case("save"))
                {
                    return None;
                }
                let os = meta
                    .when
                    .into_iter()
                    .filter_map(|c| c.os.map(|s| s.trim().to_ascii_lowercase()))
                    .filter(|s| !s.is_empty())
                    .collect();
                Some(ManifestFileRule {
                    path: trimmed.to_string(),
                    os,
                    tags: meta.tags,
                })
            })
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));

        let mut install_dir: Vec<String> = raw.install_dir.into_keys().collect();
        install_dir.sort();

        entries.insert(
            name.clone(),
            LudusaviEntry {
                name,
                steam_id,
                aliases: Vec::new(),
                files,
                install_dir,
            },
        );
    }

    // Attach Ludusavi redirect aliases to their target game entries.
    for (alias_name, target_name) in pending_aliases {
        if let Some(target) = entries.get_mut(&target_name) {
            if !target.aliases.iter().any(|a| a == &alias_name) {
                target.aliases.push(alias_name);
            }
        }
    }

    Ok(LudusaviIndex { entries })
}

/// Load a previously cached JSON index from disk.
pub fn load_cached_index(path: &Path) -> Result<LudusaviIndex, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("failed to read index cache: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("failed to decode index cache: {e}"))
}

/// Persist a [`LudusaviIndex`] as JSON on disk, creating parent directories if needed.
pub fn save_cached_index(path: &Path, index: &LudusaviIndex) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create index cache dir: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(index)
        .map_err(|e| format!("failed to encode index cache: {e}"))?;
    fs::write(path, json).map_err(|e| format!("failed to write index cache: {e}"))
}

/// Resolve manifest candidates using the host OS directories and `query.install_dir`.
pub fn resolve_manifest_candidates(
    index: &LudusaviIndex,
    query: &ManifestLookupQuery,
) -> Vec<SaveCandidateDir> {
    let env = default_env_map(query.install_dir.as_deref());
    resolve_manifest_candidates_with_env(index, query, &env)
}

/// Deterministic resolver using an caller-supplied placeholder environment map.
///
/// Supported keys in `env`: `winAppData`, `winLocalAppData`, `winLocalAppDataLow`,
/// `winDocuments`, `winSavedGames`, `home`, `base`, `game`.
pub fn resolve_manifest_candidates_with_env(
    index: &LudusaviIndex,
    query: &ManifestLookupQuery,
    env: &HashMap<String, PathBuf>,
) -> Vec<SaveCandidateDir> {
    let Some((entry, matched_rule)) = find_matching_entry(index, query) else {
        return Vec::new();
    };

    let current_os = current_ludusavi_os();
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    for rule in &entry.files {
        if !rule.os.is_empty() && !rule.os.iter().any(|os| os == current_os) {
            continue;
        }

        let Some(expanded) = expand_and_validate_path(&rule.path, env) else {
            tracing::debug!(template = %rule.path, "skipping unsafe or unresolved ludusavi path");
            continue;
        };

        let key = expanded.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }

        let (file_count, total_size_bytes, last_write_time) = if expanded.is_dir() {
            crate::sync::saves::dir_stats_snapshot(&expanded)
        } else {
            (0, 0, None)
        };

        results.push(SaveCandidateDir {
            path: expanded.to_string_lossy().to_string(),
            category: "Manifest".to_string(),
            score: 100,
            write_count: 0,
            last_write_time,
            file_count,
            total_size_bytes,
            matched_rule: matched_rule.clone(),
        });
    }

    results
}

/// Build the default placeholder-to-path map for the current host OS.
pub fn default_env_map(install_dir: Option<&Path>) -> HashMap<String, PathBuf> {
    let mut env = HashMap::new();
    if let Some(data_dir) = dirs::data_dir() {
        env.insert("winAppData".to_string(), data_dir);
    }
    if let Some(local_dir) = dirs::data_local_dir() {
        if let Some(low) = local_dir.parent().map(|p| p.join("LocalLow")) {
            env.insert("winLocalAppDataLow".to_string(), low);
        }
        env.insert("winLocalAppData".to_string(), local_dir);
    }
    if let Some(doc_dir) = dirs::document_dir() {
        env.insert("winDocuments".to_string(), doc_dir);
    }
    if let Some(home_dir) = dirs::home_dir() {
        env.insert("winSavedGames".to_string(), home_dir.join("Saved Games"));
        env.insert("home".to_string(), home_dir);
    }
    if let Some(base) = install_dir {
        env.insert("base".to_string(), base.to_path_buf());
        env.insert("game".to_string(), base.to_path_buf());
    }
    env
}

fn expand_and_validate_path(template: &str, env: &HashMap<String, PathBuf>) -> Option<PathBuf> {
    let (path, placeholder_root) = expand_and_validate_save_path(template, env)?;

    // If the target exists on disk, verify symlink resolution does not escape the root.
    if let Some(root) = placeholder_root {
        if path.exists() && root.exists() {
            if let (Ok(canon_target), Ok(canon_root)) = (path.canonicalize(), root.canonicalize()) {
                if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
                    return None;
                }
                if is_bare_or_system_root(&canon_target.to_string_lossy()) {
                    return None;
                }
            }
        }
    }

    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn test_env(base: &Path) -> HashMap<String, PathBuf> {
        let mut env = HashMap::new();
        env.insert("winAppData".to_string(), base.join("AppData/Roaming"));
        env.insert("winLocalAppData".to_string(), base.join("AppData/Local"));
        env.insert(
            "winLocalAppDataLow".to_string(),
            base.join("AppData/LocalLow"),
        );
        env.insert("winDocuments".to_string(), base.join("Documents"));
        env.insert("winSavedGames".to_string(), base.join("Saved Games"));
        env.insert("home".to_string(), base.to_path_buf());
        env.insert("base".to_string(), base.join("Games/DemoGame"));
        env
    }

    #[test]
    fn parses_yaml_manifest_and_redirect_aliases() {
        let yaml = r#"
"Steins;Gate":
  steam:
    id: 412830
  files:
    "<winDocuments>/My Games/mages_steam/STEINS;GATE":
      tags:
        - save
      when:
        - os: windows
    "<winDocuments>/My Games/mages_steam/config.ini":
      tags:
        - config
  installDir:
    "STEINS;GATE": {}
"命运石之门":
  alias: "Steins;Gate"
"#;

        let index = parse_manifest_yaml(yaml).expect("yaml should parse");
        let entry = index.entries.get("Steins;Gate").expect("entry exists");
        assert_eq!(entry.steam_id.as_deref(), Some("412830"));
        assert_eq!(entry.aliases, vec!["命运石之门"]);
        assert_eq!(entry.files.len(), 1);
        assert_eq!(
            entry.files[0].path,
            "<winDocuments>/My Games/mages_steam/STEINS;GATE"
        );
        assert_eq!(entry.install_dir, vec!["STEINS;GATE"]);
    }

    #[test]
    fn prioritizes_exact_steam_app_id_over_title() {
        let temp = tempdir().unwrap();
        let env = test_env(temp.path());
        let yaml = r#"
"Game By Title":
  steam:
    id: 111
  files:
    "<winAppData>/TitleMatch/Saves": {}
"Game By Steam":
  steam:
    id: 222
  files:
    "<winAppData>/SteamMatch/Saves": {}
"#;
        let index = parse_manifest_yaml(yaml).unwrap();
        let query = ManifestLookupQuery {
            game_name: "Game By Title".to_string(),
            steam_app_id: Some("222".to_string()),
            ..Default::default()
        };

        let hits = resolve_manifest_candidates_with_env(&index, &query, &env);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].score, 100);
        assert_eq!(hits[0].matched_rule, "ludusavi:steam:222");
        assert!(hits[0].path.contains("SteamMatch"));
    }

    #[test]
    fn matches_normalized_japanese_and_chinese_aliases() {
        let temp = tempdir().unwrap();
        let env = test_env(temp.path());
        let save_dir = temp.path().join("AppData/Roaming/Yuzusoft/SenrenBanka");
        fs::create_dir_all(&save_dir).unwrap();
        fs::write(save_dir.join("save01.dat"), b"save-bytes").unwrap();

        let query = ManifestLookupQuery {
            game_name: "Some Localized Display Name".to_string(),
            original_name: Some("千恋万花".to_string()),
            ..Default::default()
        };
        let hits = resolve_manifest_candidates_with_env(builtin_index(), &query, &env);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].score, 100);
        assert_eq!(hits[0].file_count, 1);
        assert!(hits[0].matched_rule.starts_with("ludusavi:title:"));

        let jp_query = ManifestLookupQuery {
            game_name: "蒼の彼方のフォーリズム".to_string(),
            ..Default::default()
        };
        let jp_hits = resolve_manifest_candidates_with_env(builtin_index(), &jp_query, &env);
        assert_eq!(jp_hits.len(), 1);
        assert!(jp_hits[0].path.contains("Aokana"));
    }

    #[test]
    fn rejects_bare_roots_and_parent_traversal() {
        let temp = tempdir().unwrap();
        let env = test_env(temp.path());
        let yaml = r#"
"UnsafeGame":
  steam:
    id: 999
  files:
    "C:\\": {}
    "/": {}
    "/home": {}
    "C:\\Users": {}
    "<winAppData>": {}
    "<home>/../../etc/passwd": {}
    "<winAppData>/../secret": {}
    "<base>\\..\\other": {}
    "<winAppData>/ValidGame/Saves": {}
"#;
        let index = parse_manifest_yaml(yaml).unwrap();
        let query = ManifestLookupQuery {
            game_name: "UnsafeGame".to_string(),
            steam_app_id: Some("999".to_string()),
            ..Default::default()
        };

        let hits = resolve_manifest_candidates_with_env(&index, &query, &env);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.contains("ValidGame"));
    }

    #[test]
    fn skips_missing_or_empty_env_vars_without_panic() {
        let mut env = HashMap::new();
        env.insert("winAppData".to_string(), PathBuf::from("   "));

        let yaml = r#"
"MissingEnvGame":
  steam:
    id: 777
  files:
    "<winAppData>/Foo/Saves": {}
    "<winDocuments>/Bar/Saves": {}
    "<unknownPlaceholder>/Baz/Saves": {}
"#;
        let index = parse_manifest_yaml(yaml).unwrap();
        let query = ManifestLookupQuery {
            game_name: "MissingEnvGame".to_string(),
            steam_app_id: Some("777".to_string()),
            ..Default::default()
        };

        let hits = resolve_manifest_candidates_with_env(&index, &query, &env);
        assert!(hits.is_empty());
    }

    #[test]
    fn cache_round_trips_json() {
        let temp = tempdir().unwrap();
        let cache_path = temp.path().join("cache/ludusavi-index.json");
        save_cached_index(&cache_path, builtin_index()).unwrap();
        let loaded = load_cached_index(&cache_path).unwrap();
        assert_eq!(&loaded, builtin_index());
    }
}
