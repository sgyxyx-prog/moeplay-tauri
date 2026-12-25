//! KazumiRules 规则库同步（KazumiRules 同步轨）。
//!
//! 从 kazumi 官方规则仓库（Predidit/KazumiRules）拉取规则目录与规则文件，
//! 以**原始 kazumi 格式**落盘到 `custom_rules/kazumi/`——加载期由
//! [`crate::rules::schema::normalize_kazumi`] 自动包装为标准四函数脚本，
//! 因此 kazumi 更新源后，用户一键/自动同步即可生效，无需改代码。
//!
//! 数据源（与 kazumi 客户端一致）：
//! - 主源: `https://raw.githubusercontent.com/Predidit/KazumiRules/main/`
//! - 镜像: `https://raw.gitcode.com/gh_mirrors/ka/KazumiRules/raw/main/`
//!   主源失败时自动降级镜像（国内网络友好）。

use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::rules::schema::{normalize_kazumi, RuleFileFormat, RuleManifest};

/// 规则目录条目（`index.json` 结构）
#[derive(Debug, Clone, Deserialize)]
pub struct KazumiCatalogItem {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, rename = "lastUpdate")]
    pub last_update: Option<i64>,
}

/// 同步结果（前端展示用）
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KazumiSyncResult {
    /// 目录条目数（index.json）
    pub catalog_total: usize,
    /// 新增
    pub added: usize,
    /// 已更新（版本变化重写）
    pub updated: usize,
    /// 未变化跳过
    pub unchanged: usize,
    /// 拉取/校验失败
    pub failed: usize,
    /// 无效规则（格式/字段缺失）
    pub invalid: usize,
    pub failures: Vec<String>,
}

const KAZUMI_BASE: &str = "https://raw.githubusercontent.com/Predidit/KazumiRules/main/";
const KAZUMI_MIRROR: &str = "https://raw.gitcode.com/gh_mirrors/ka/KazumiRules/raw/main/";
const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const SYNC_CONCURRENCY: usize = 6;

static SYNC_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn sync_lock() -> &'static tokio::sync::Mutex<()> {
    SYNC_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// 同步目标目录：`{config}/moeplay/custom_rules/kazumi/`
pub fn kazumi_rules_dir() -> PathBuf {
    let dir = dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("moeplay")
        .join("custom_rules")
        .join("kazumi");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!("创建 kazumi 规则目录失败: {e}");
    }
    dir
}

async fn get_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("GET {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GET {url}: HTTP {}", resp.status()));
    }
    resp.text().await.map_err(|e| format!("读取响应: {e}"))
}

async fn get_with_sticky_mirror(
    client: &reqwest::Client,
    primary_base: &str,
    mirror_base: &str,
    rel_path: &str,
    prefer_mirror: &AtomicBool,
) -> Result<String, String> {
    let use_mirror_first = prefer_mirror.load(Ordering::Relaxed);
    let (first_base, second_base) = if use_mirror_first {
        (mirror_base, primary_base)
    } else {
        (primary_base, mirror_base)
    };
    let first_url = format!("{first_base}{rel_path}");
    match get_text(client, &first_url).await {
        Ok(text) => Ok(text),
        Err(first_err) => {
            if !use_mirror_first {
                tracing::warn!("KazumiRules 主源不可用 ({first_err})，本轮切换镜像优先…");
                prefer_mirror.store(true, Ordering::Relaxed);
            }
            let second_url = format!("{second_base}{rel_path}");
            get_text(client, &second_url)
                .await
                .map_err(|second_err| format!("{first_err} / {second_err}"))
        }
    }
}

fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("kazumi-rule")
    );
    let tmp_path = path.with_file_name(tmp_name);
    if let Err(err) = std::fs::write(&tmp_path, content) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    // Windows 下 rename 覆盖已存在目标偶发失败时回退为先删后移。
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        if let Err(err2) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("{err} / {err2}"));
        }
    }
    Ok(())
}

/// 拉取目录 + 同步规则到本地。`force` 为 true 时忽略版本对比全量重写。
/// 使用进程内单飞互斥，避免启动期前端触发与后台定时同步并发写同一批文件。
pub async fn sync_from_kazumi(force: bool) -> KazumiSyncResult {
    let _guard = sync_lock().lock().await;
    sync_from_bases(KAZUMI_BASE, KAZUMI_MIRROR, &kazumi_rules_dir(), force).await
}

pub(crate) async fn sync_from_bases(
    primary_base: &str,
    mirror_base: &str,
    out_dir: &Path,
    force: bool,
) -> KazumiSyncResult {
    let mut result = KazumiSyncResult::default();
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        result.failed = 1;
        result.failures.push(format!("创建目录失败: {e}"));
        return result;
    }

    let client = reqwest::Client::builder()
        .user_agent(concat!(
            "MoeGame/",
            env!("CARGO_PKG_VERSION"),
            " (KazumiRules sync)"
        ))
        .build()
        .unwrap_or_default();
    let prefer_mirror = Arc::new(AtomicBool::new(false));

    let index = match get_with_sticky_mirror(
        &client,
        primary_base,
        mirror_base,
        "index.json",
        &prefer_mirror,
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            result.failed = 1;
            result.failures.push(format!("主源与镜像均不可用: {e}"));
            return result;
        }
    };

    let catalog: Vec<KazumiCatalogItem> = match serde_json::from_str(&index) {
        Ok(c) => c,
        Err(e) => {
            result.failed = 1;
            result.failures.push(format!("index.json 解析失败: {e}"));
            return result;
        }
    };
    result.catalog_total = catalog.len();

    let mut to_fetch: Vec<(String, String, PathBuf)> = Vec::new();
    for item in &catalog {
        let name = item.name.trim().to_string();
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            result.invalid += 1;
            continue;
        }
        // 用 index.json 声明的版本做增量判断；本地无记录或版本不同才拉取
        let local_path = out_dir.join(format!("{name}.json"));
        let need_fetch =
            force || !local_path.exists() || !local_version_matches(&local_path, &item.version);
        if !need_fetch {
            result.unchanged += 1;
            continue;
        }
        to_fetch.push((name, item.version.clone(), local_path));
    }

    let primary_base = primary_base.to_string();
    let mirror_base = mirror_base.to_string();
    let outcomes = stream::iter(to_fetch.into_iter().map(|(name, version, local_path)| {
        let client = client.clone();
        let primary_base = primary_base.clone();
        let mirror_base = mirror_base.clone();
        let prefer_mirror = prefer_mirror.clone();
        async move {
            let rel = format!("{name}.json");
            let raw = match get_with_sticky_mirror(
                &client,
                &primary_base,
                &mirror_base,
                &rel,
                &prefer_mirror,
            )
            .await
            {
                Ok(t) => t,
                Err(e) => return Err((false, format!("{name}: {e}"))),
            };
            validate_kazumi_json(&raw, &name).map_err(|e| (true, format!("{name}: {e}")))?;
            let existed = local_path.exists();
            atomic_write_text(&local_path, &raw)
                .map_err(|e| (false, format!("{name}: 写入失败 {e}")))?;
            tracing::info!(
                "KazumiRules 同步: {name} {} (v{version})",
                if existed { "更新" } else { "新增" }
            );
            Ok(existed)
        }
    }))
    .buffer_unordered(SYNC_CONCURRENCY)
    .collect::<Vec<_>>()
    .await;

    for outcome in outcomes {
        match outcome {
            Ok(true) => result.updated += 1,
            Ok(false) => result.added += 1,
            Err((true, msg)) => {
                result.invalid += 1;
                result.failures.push(msg);
            }
            Err((false, msg)) => {
                result.failed += 1;
                result.failures.push(msg);
            }
        }
    }

    result
}

fn local_version_matches(path: &Path, version: &str) -> bool {
    if version.trim().is_empty() {
        return false;
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v.get("version")
                .and_then(|x| x.as_str())
                .map(str::to_string)
        })
        .map(|v| v == version)
        .unwrap_or(false)
}

/// 验证规则 JSON：可反序列化、kazumi 字段齐全（normalize_kazumi 成功）。
fn validate_kazumi_json(raw: &str, name: &str) -> Result<(), String> {
    let mut m: RuleManifest = RuleManifest::from_str(raw, RuleFileFormat::Json)
        .map_err(|e| format!("解析失败: {}", e.message))?;
    if m.name.trim() != name {
        // 容忍大小写/空格差异，但不允许空名
        if m.name.trim().is_empty() {
            return Err("name 为空".to_string());
        }
    }
    normalize_kazumi(&mut m).map_err(|e| e.message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn sample_rule(name: &str, version: &str) -> String {
        serde_json::json!({
            "name": name,
            "version": version,
            "type": "anime",
            "baseURL": "https://example.com",
            "searchURL": "https://example.com/search?wd=@keyword",
            "searchList": "//div[@class='item']",
            "searchName": ".//a",
            "searchResult": ".//a",
            "chapterRoads": "//div[@class='road']",
            "chapterResult": ".//a"
        })
        .to_string()
    }

    #[tokio::test]
    async fn sync_uses_sticky_mirror_and_writes_atomically() {
        let primary = MockServer::start().await;
        let mirror = MockServer::start().await;
        let primary_hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = primary_hits.clone();

        Mock::given(method("GET"))
            .and(path("/index.json"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_clone.fetch_add(1, Ordering::SeqCst);
                ResponseTemplate::new(503)
            })
            .mount(&primary)
            .await;

        let index = serde_json::json!([
            { "name": "RuleA", "version": "1.0" },
            { "name": "RuleB", "version": "1.1" }
        ])
        .to_string();
        Mock::given(method("GET"))
            .and(path("/index.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(index))
            .mount(&mirror)
            .await;
        Mock::given(method("GET"))
            .and(path("/RuleA.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(sample_rule("RuleA", "1.0")))
            .mount(&mirror)
            .await;
        Mock::given(method("GET"))
            .and(path("/RuleB.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(sample_rule("RuleB", "1.1")))
            .mount(&mirror)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let result = sync_from_bases(
            &format!("{}/", primary.uri()),
            &format!("{}/", mirror.uri()),
            dir.path(),
            false,
        )
        .await;

        assert_eq!(result.catalog_total, 2);
        assert_eq!(result.added, 2);
        assert_eq!(result.failed, 0);
        assert_eq!(primary_hits.load(Ordering::SeqCst), 1);
        assert!(dir.path().join("RuleA.json").is_file());
        assert!(dir.path().join("RuleB.json").is_file());
        assert!(!dir.path().join("RuleA.json.tmp").exists());
        assert!(!dir.path().join("RuleB.json.tmp").exists());
    }
}
