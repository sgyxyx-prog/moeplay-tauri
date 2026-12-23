//! Breeze 漫画插件容器（兼容 Breeze 的 CJS bundle）。
//!
//! 插件脚本从 Breeze 官方索引中按需安装到应用数据目录，在 QuickJS 沙箱里运行。
//! 沙箱不暴露文件/进程/任意 IPC，只提供经过审计的网络桥接；网页里的脚本不会在
//! 主 WebView 中执行。`breeze_runtime.js` 把 QuickJS 的裸 fetch 包装成标准
//! Response/Headers/URL 等插件运行时所需的浏览器接口。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager;

use crate::rules::sandbox::Sandbox;

const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/breeze-project-org/Breeze-plugin-list/main/plugins_data.json";
const MAX_PLUGIN_BYTES: usize = 16 * 1024 * 1024;

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!(
            "MoeGame/",
            env!("CARGO_PKG_VERSION"),
            " Breeze-compatible"
        ))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())
}

fn breeze_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法定位应用数据目录: {e}"))?
        .join("breeze");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    Ok(base)
}

fn valid_uuid(uuid: &str) -> bool {
    !uuid.is_empty()
        && uuid.len() <= 80
        && uuid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn plugin_dir(app: &tauri::AppHandle, uuid: &str) -> Result<PathBuf, String> {
    if !valid_uuid(uuid) {
        return Err("无效的插件标识".into());
    }
    let dir = breeze_dir(app)?.join("plugins").join(uuid);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn catalog_cache_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(breeze_dir(app)?.join("catalog.json"))
}

fn read_json(path: &PathBuf) -> Option<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn catalog_entries(value: &Value) -> Vec<Value> {
    if let Some(arr) = value.as_array() {
        return arr.clone();
    }
    value
        .get("items")
        .or_else(|| value.get("plugins"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

async fn fetch_catalog() -> Result<Value, String> {
    let client = http_client()?;
    let resp = client
        .get(CATALOG_URL)
        .send()
        .await
        .map_err(|e| format!("拉取 Breeze 插件索引失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Breeze 插件索引返回 HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Breeze 插件索引异常过大".into());
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("插件索引格式错误: {e}"))?;
    if catalog_entries(&value).is_empty() {
        return Err("Breeze 插件索引为空".into());
    }
    Ok(value)
}

/// 拉取官方 Breeze 社区插件索引；网络失败时回退到上次缓存。
#[tauri::command]
pub async fn breeze_catalog(
    app: tauri::AppHandle,
    refresh: Option<bool>,
) -> Result<Vec<Value>, String> {
    let cache = catalog_cache_path(&app)?;
    if refresh != Some(true) {
        if let Some(v) = read_json(&cache) {
            return Ok(catalog_entries(&v));
        }
    }
    match fetch_catalog().await {
        Ok(value) => {
            if let Ok(s) = serde_json::to_string_pretty(&value) {
                let _ = std::fs::write(&cache, s);
            }
            Ok(catalog_entries(&value))
        }
        Err(e) => {
            if let Some(v) = read_json(&cache) {
                tracing::warn!("Breeze 索引在线刷新失败，使用缓存: {e}");
                Ok(catalog_entries(&v))
            } else {
                Err(e)
            }
        }
    }
}

/// 获取已安装的 Breeze 插件清单。
#[tauri::command]
pub fn breeze_installed(app: tauri::AppHandle) -> Result<Vec<Value>, String> {
    let dir = breeze_dir(&app)?.join("plugins");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if let Some(manifest) = read_json(&e.path().join("manifest.json")) {
                let has_script = e.path().join("plugin.cjs").is_file();
                let mut item = manifest;
                if let Some(o) = item.as_object_mut() {
                    o.insert("installed".into(), json!(true));
                    o.insert("hasScript".into(), json!(has_script));
                }
                out.push(item);
            }
        }
    }
    out.sort_by(|a, b| {
        let an = a.get("name").and_then(Value::as_str).unwrap_or("");
        let bn = b.get("name").and_then(Value::as_str).unwrap_or("");
        an.cmp(bn)
    });
    Ok(out)
}

/// 从 Breeze 索引安装/更新一个插件（下载 GitHub Release 的 CJS bundle）。
#[tauri::command]
pub async fn breeze_install(app: tauri::AppHandle, uuid: String) -> Result<Value, String> {
    if !valid_uuid(&uuid) {
        return Err("无效的插件标识".into());
    }
    let cache = catalog_cache_path(&app)?;
    let mut catalog = read_json(&cache)
        .map(|v| catalog_entries(&v))
        .unwrap_or_default();
    if catalog.is_empty() {
        let fetched = fetch_catalog().await?;
        if let Ok(s) = serde_json::to_string_pretty(&fetched) {
            let _ = std::fs::write(&cache, s);
        }
        catalog = catalog_entries(&fetched);
    }
    let entry = catalog
        .iter()
        .find(|item| {
            item.get("manifest")
                .and_then(|m| m.get("uuid"))
                .and_then(Value::as_str)
                == Some(uuid.as_str())
        })
        .cloned()
        .ok_or_else(|| "未在插件索引中找到该插件，请刷新索引后重试".to_string())?;
    let manifest = entry.get("manifest").cloned().unwrap_or_else(|| json!({}));
    let update_url = manifest
        .get("updateUrl")
        .and_then(Value::as_str)
        .or_else(|| entry.get("repo").and_then(Value::as_str).map(|_| ""));
    // 个别插件没有 updateUrl，此时由仓库名拼 GitHub latest API。
    let url = match update_url {
        Some(u) if u.starts_with("https://") => u.to_string(),
        _ => {
            let repo = entry
                .get("repo")
                .and_then(Value::as_str)
                .ok_or_else(|| "插件缺少更新地址".to_string())?;
            format!("https://api.github.com/repos/{repo}/releases/latest")
        }
    };
    let client = http_client()?;
    let release_resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("查询插件版本失败: {e}"))?;
    if !release_resp.status().is_success() {
        return Err(format!("查询插件版本返回 HTTP {}", release_resp.status()));
    }
    let release: Value = release_resp
        .json()
        .await
        .map_err(|e| format!("插件版本信息错误: {e}"))?;
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "该插件发布页没有可下载文件".to_string())?;
    let asset = assets
        .iter()
        .find(|a| {
            let name = a.get("name").and_then(Value::as_str).unwrap_or("");
            name.ends_with(".bundle.cjs") || name.ends_with(".cjs")
        })
        .ok_or_else(|| "该插件发布页没有 .bundle.cjs 文件".to_string())?;
    let bundle_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or_else(|| "插件下载地址无效".to_string())?;
    if !bundle_url.starts_with("https://") {
        return Err("插件下载地址不是 HTTPS".into());
    }
    let resp = client
        .get(bundle_url)
        .send()
        .await
        .map_err(|e| format!("下载插件失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载插件返回 HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_PLUGIN_BYTES {
        return Err("插件包为空或过大".into());
    }
    let script =
        std::str::from_utf8(&bytes).map_err(|_| "插件包不是有效的 UTF-8 脚本".to_string())?;
    // 下载成功后才落盘，避免更新失败破坏已有版本。
    let dir = plugin_dir(&app, &uuid)?;
    std::fs::write(dir.join("plugin.cjs"), script).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let mut result = manifest;
    if let Some(o) = result.as_object_mut() {
        o.insert("installed".into(), json!(true));
        o.insert("hasScript".into(), json!(true));
    }
    Ok(result)
}

#[tauri::command]
pub fn breeze_uninstall(app: tauri::AppHandle, uuid: String) -> Result<(), String> {
    if !valid_uuid(&uuid) {
        return Err("无效的插件标识".into());
    }
    let dir = breeze_dir(&app)?.join("plugins").join(&uuid);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn build_script(plugin_script: &str) -> String {
    format!(
        "{}\n;(function(){{const module={{exports:{{}}}};const exports=module.exports;{}\n;globalThis.__moeplayBreezePlugin=(module.exports&&module.exports.default)||module.exports;}})();",
        include_str!("breeze_runtime.js"),
        plugin_script
    )
}

async fn run_plugin_raw(script: String, method: String, payload: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let wrapped = build_script(&script);
        let http = http_client()?;
        let sandbox = Sandbox::new(http, Arc::new(AtomicBool::new(false)))?;
        sandbox
            .call(
                &wrapped,
                "__moeplayBreezeCall",
                vec![json!(method), payload],
            )
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("插件执行任务异常: {e}"))?
}

async fn run_plugin(
    app: &tauri::AppHandle,
    uuid: &str,
    method: &str,
    payload: Value,
) -> Result<Value, String> {
    let script = std::fs::read_to_string(plugin_dir(app, uuid)?.join("plugin.cjs"))
        .map_err(|_| "还没有安装这个 Breeze 插件".to_string())?;
    run_plugin_raw(script, method.to_string(), payload).await
}

/// 搜索漫画。返回 Breeze `SearchResultContract`（前端会把它映射为统一结构）。
#[tauri::command]
pub async fn breeze_search(
    app: tauri::AppHandle,
    uuid: String,
    keyword: String,
    page: Option<u32>,
    extern_data: Option<Value>,
) -> Result<Value, String> {
    let payload = json!({
        "keyword": keyword,
        "page": page.unwrap_or(1).max(1),
        "extern": extern_data.unwrap_or_else(|| json!({})),
    });
    run_plugin(&app, &uuid, "searchComic", payload).await
}

/// 获取漫画详情，返回 `ComicDetailContract`（含 eps 章节列表）。
#[tauri::command]
pub async fn breeze_detail(
    app: tauri::AppHandle,
    uuid: String,
    comic_id: String,
    extern_data: Option<Value>,
) -> Result<Value, String> {
    let payload =
        json!({ "comicId": comic_id, "extern": extern_data.unwrap_or_else(|| json!({})) });
    run_plugin(&app, &uuid, "getComicDetail", payload).await
}

/// 获取某章的阅读快照（含图片 pages）。
#[tauri::command]
pub async fn breeze_read(
    app: tauri::AppHandle,
    uuid: String,
    comic_id: String,
    chapter_id: String,
    extern_data: Option<Value>,
) -> Result<Value, String> {
    let payload = json!({
        "comicId": comic_id,
        "chapterId": chapter_id,
        "extern": extern_data.unwrap_or_else(|| json!({})),
    });
    run_plugin(&app, &uuid, "getReadSnapshot", payload).await
}

/// 通过插件自己的 fetchImageBytes 取图，返回 base64（避免直连图片缺 Referer/需签名）。
#[tauri::command]
pub async fn breeze_image(
    app: tauri::AppHandle,
    uuid: String,
    url: String,
    extern_data: Option<Value>,
) -> Result<String, String> {
    let payload = json!({
        "url": url,
        "timeoutMs": 30000,
        "extern": extern_data.unwrap_or_else(|| json!({})),
    });
    let result = run_plugin(&app, &uuid, "fetchImageBytes", payload).await;
    match result {
        Ok(v) => v
            .get("base64")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .ok_or_else(|| "插件返回了无法识别的图片数据".to_string()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plugin() -> &'static str {
        r#"module.exports={default:{
          getInfo: async()=>({name:"测试源",uuid:"test"}),
          searchComic: async(payload)=>{
            const u=new URL('/search', 'https://example.com/');
            u.searchParams.set('q',payload.keyword);
            const h=new Headers({'X-Test':'ok'});
            if(h.get('x-test')!=='ok') throw new Error('Headers failed');
            if(atob(btoa('abc'))!=='abc') throw new Error('base64 failed');
            return {source:'test',items:[{id:'1',title:payload.keyword,cover:{url:u.toString()},extern:{page:payload.page}}]};
          }
        }}"#
    }

    #[test]
    fn wrapper_runs_cjs_plugin_and_polyfills() {
        let wrapped = build_script(sample_plugin());
        let http = http_client().unwrap();
        let sandbox = Sandbox::new(http, Arc::new(AtomicBool::new(false))).unwrap();
        let info = sandbox
            .call(
                &wrapped,
                "__moeplayBreezeCall",
                vec![json!("getInfo"), json!({})],
            )
            .unwrap();
        assert_eq!(info["name"], "测试源");
        let out = sandbox
            .call(
                &wrapped,
                "__moeplayBreezeCall",
                vec![json!("searchComic"), json!({"keyword":"海贼 王","page":3})],
            )
            .unwrap();
        assert_eq!(out["items"][0]["title"], "海贼 王");
        assert_eq!(
            out["items"][0]["cover"]["url"],
            "https://example.com/search?q=%E6%B5%B7%E8%B4%BC+%E7%8E%8B"
        );
        assert_eq!(out["items"][0]["extern"]["page"], 3);
    }

    /// 真实 bundle 冒烟测试：设置 `MOEPLAY_BREEZE_BUNDLE` 为本地 .bundle.cjs
    /// 与 `MOEPLAY_BREEZE_METHOD`（默认 getInfo），可选 `MOEPLAY_BREEZE_PAYLOAD`。
    #[test]
    #[ignore = "需要本地插件包与网络，手动运行"]
    fn live_plugin_smoke() {
        let path = std::env::var("MOEPLAY_BREEZE_BUNDLE").expect("MOEPLAY_BREEZE_BUNDLE");
        let script = std::fs::read_to_string(path).unwrap();
        let method = std::env::var("MOEPLAY_BREEZE_METHOD").unwrap_or_else(|_| "getInfo".into());
        let payload: Value = std::env::var("MOEPLAY_BREEZE_PAYLOAD")
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({}));
        let result =
            tauri::async_runtime::block_on(run_plugin_raw(script, method.clone(), payload));
        if let Ok(value) = &result {
            let summary = match method.as_str() {
                "searchComic" => json!({
                    "items": value.pointer("/data/items").and_then(Value::as_array).map(|a| a.len()),
                    "first": value.pointer("/data/items/0").cloned().map(|mut v| {
                        if let Some(o) = v.as_object_mut() {
                            o.remove("metadata");
                            o.remove("cover");
                            o.remove("raw");
                        }
                        value_str_preview(&v, 800)
                    }),
                }),
                "getComicDetail" => json!({
                    "topKeys": value.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()),
                    "dataKeys": value.get("data").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()),
                    "normalKeys": value.pointer("/data/normal").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()),
                    "epsLen": value.pointer("/data/normal/eps").and_then(Value::as_array).map(|a| a.len()),
                    "firstEp": value.pointer("/data/normal/eps/0").map(|v| value_str_preview(v, 800)),
                    "firstEps": value.pointer("/data/normal/eps").and_then(Value::as_array).map(|a| {
                        a.iter().take(3).filter_map(|ep| {
                            Some(json!({
                                "id": ep.get("id")?.as_str()?,
                                "name": ep.get("name")?.as_str()?,
                                "extern": ep.get("extern")?.clone(),
                            }))
                        }).collect::<Vec<_>>()
                    }),
                    "comicInfo": value.pointer("/data/normal/comicInfo").map(|v| value_str_preview(v, 1800)),
                    "scheme": value.get("scheme").map(|v| value_str_preview(v, 500)),
                    "plainEpsLen": value.pointer("/data/eps").and_then(Value::as_array).map(|a| a.len()),
                    "plainFirstEp": value.pointer("/data/eps/0").map(|v| value_str_preview(v, 800)),
                }),
                "getReadSnapshot" => json!({
                    "dataKeys": value.get("data").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()),
                    "pagesLen": value.pointer("/data/chapter/pages").and_then(Value::as_array).map(|a| a.len()),
                    "firstPage": value.pointer("/data/chapter/pages/0").map(|v| value_str_preview(v, 500)),
                    "chaptersLen": value.pointer("/data/chapters").and_then(Value::as_array).map(|a| a.len()),
                }),
                "fetchImageBytes" => json!({
                    "base64Len": value.get("base64").and_then(Value::as_str).map(|s| s.len()),
                    "prefix": value.get("base64").and_then(Value::as_str).map(|s| &s[..s.len().min(24)]),
                }),
                _ => {
                    json!({"keys": value.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>())})
                }
            };
            eprintln!(
                "BREEZE_LIVE_SUMMARY={}",
                serde_json::to_string(&summary).unwrap_or_default()
            );
        }
        assert!(result.is_ok(), "plugin call failed: {:?}", result.err());
    }

    fn value_str_preview(v: &Value, max: usize) -> String {
        let s = serde_json::to_string(v).unwrap_or_default();
        s.chars().take(max).collect()
    }
}
