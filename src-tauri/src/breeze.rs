//! Breeze 漫画插件容器（兼容 Breeze 的 CJS bundle）。
//!
//! 插件脚本从 Breeze 官方索引（或用户本地 `.cjs`）安装到应用数据目录，在受限 QuickJS
//! 沙箱里运行。沙箱不暴露文件/进程/任意 IPC，只提供经过审计的网络桥接、插件自身
//! `config.json` 持久化桥接以及有界休眠桥接（供异步 `setTimeout` 使用）。
//!
//! 通过 [`BreezeWorkerPool`] 按插件 UUID 复用常驻 QuickJS 线程与共享 `reqwest::Client`，
//! 避免翻页/加载章节图片时每张图都冷启动虚拟机并重新编译数 MB 插件包。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::Function;
use serde_json::{json, Map as JsonMap, Value};
use tauri::{Manager, State};

use crate::rules::sandbox::Sandbox;

const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/breeze-project-org/Breeze-plugin-list/main/plugins_data.json";
const CATALOG_MIRROR_URL: &str =
    "https://cdn.jsdelivr.net/gh/breeze-project-org/Breeze-plugin-list@main/plugins_data.json";
const MAX_PLUGIN_BYTES: usize = 16 * 1024 * 1024;
const MAX_POOL_WORKERS: usize = 4;
const WORKER_IDLE_TTL: Duration = Duration::from_secs(600);
const WORKER_CALL_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_SLEEP_MS: u64 = 5_000;

fn shared_http_client() -> reqwest::Client {
    static CLIENT: crate::http_client::ProxyAwareClient =
        crate::http_client::ProxyAwareClient::new(|| {
            crate::http_client::apply_global_proxy(
                reqwest::Client::builder()
                    .user_agent(concat!(
                        "MoeGame/",
                        env!("CARGO_PKG_VERSION"),
                        " Breeze-compatible"
                    ))
                    .timeout(Duration::from_secs(45))
                    .pool_max_idle_per_host(8),
            )
            .build()
            .unwrap_or_default()
        });
    CLIENT.get()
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

fn sanitize_uuid(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    cleaned.trim_matches('-').chars().take(64).collect()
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

fn read_json(path: &Path) -> Option<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn read_config_map(path: &Path) -> JsonMap<String, Value> {
    read_json(path)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn atomic_write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let data = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("breeze")
    );
    let tmp_path = path.with_file_name(tmp_name);
    if let Err(err) = std::fs::write(&tmp_path, data) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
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

async fn fetch_catalog_from(url: &str) -> Result<Value, String> {
    let client = shared_http_client();
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("拉取 Breeze 插件索引失败 ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Breeze 插件索引返回 HTTP {} ({url})",
            resp.status()
        ));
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

async fn fetch_catalog() -> Result<Value, String> {
    match fetch_catalog_from(CATALOG_URL).await {
        Ok(v) => Ok(v),
        Err(primary_err) => {
            tracing::warn!("Breeze 主索引不可用 ({primary_err})，尝试 jsDelivr 镜像…");
            fetch_catalog_from(CATALOG_MIRROR_URL)
                .await
                .map_err(|mirror_err| format!("{primary_err} / {mirror_err}"))
        }
    }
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
pub async fn breeze_install(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
    uuid: String,
) -> Result<Value, String> {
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
    let client = shared_http_client();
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
    // 下载成功后才落盘，并立刻淘汰常驻 worker 以便加载新版本。
    let dir = plugin_dir(&app, &uuid)?;
    std::fs::write(dir.join("plugin.cjs"), script).map_err(|e| e.to_string())?;
    atomic_write_json(&dir.join("manifest.json"), &manifest)?;
    pool.0.evict(&uuid);
    let mut result = manifest;
    if let Some(o) = result.as_object_mut() {
        o.insert("installed".into(), json!(true));
        o.insert("hasScript".into(), json!(true));
    }
    Ok(result)
}

/// 从本地 `.cjs` / `.bundle.cjs` 文本导入一个 Breeze 插件，经沙箱 `getInfo` 校验后落盘。
#[tauri::command]
pub async fn breeze_import_local(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
    script: String,
    filename: Option<String>,
) -> Result<Value, String> {
    if script.trim().is_empty() || script.len() > MAX_PLUGIN_BYTES {
        return Err("插件脚本为空或超过 16 MiB 上限".into());
    }
    let script_clone = script.clone();
    let info = run_plugin_once(script_clone, None, "getInfo".into(), json!({})).await?;
    let fallback_stem = filename
        .as_deref()
        .and_then(|f| Path::new(f).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("local-plugin");
    let raw_uuid = info
        .get("uuid")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_stem);
    let uuid = sanitize_uuid(raw_uuid);
    if !valid_uuid(&uuid) {
        return Err("插件 uuid 无效，无法导入".into());
    }
    let name = info
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_stem)
        .to_string();
    let version = info
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("0.0.0")
        .to_string();
    let manifest = json!({
        "uuid": uuid,
        "name": name,
        "version": version,
        "describe": info.get("describe").or_else(|| info.get("description")).and_then(Value::as_str).unwrap_or("本地导入插件"),
        "creator": info.get("creator").or_else(|| info.get("author")).and_then(Value::as_str).unwrap_or("local"),
        "home": info.get("home").and_then(Value::as_str).unwrap_or(""),
        "local": true,
    });
    let dir = plugin_dir(&app, &uuid)?;
    std::fs::write(dir.join("plugin.cjs"), &script).map_err(|e| e.to_string())?;
    atomic_write_json(&dir.join("manifest.json"), &manifest)?;
    pool.0.evict(&uuid);
    let mut result = manifest;
    if let Some(o) = result.as_object_mut() {
        o.insert("installed".into(), json!(true));
        o.insert("hasScript".into(), json!(true));
    }
    Ok(result)
}

#[tauri::command]
pub fn breeze_uninstall(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
    uuid: String,
) -> Result<(), String> {
    if !valid_uuid(&uuid) {
        return Err("无效的插件标识".into());
    }
    pool.0.evict(&uuid);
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

fn setup_breeze_sandbox(
    script: &str,
    config_path: Option<PathBuf>,
    interrupt: Arc<AtomicBool>,
) -> Result<Sandbox, String> {
    let sandbox = Sandbox::new(shared_http_client().clone(), interrupt.clone())?;
    let initial_config = config_path
        .as_deref()
        .map(read_config_map)
        .unwrap_or_default();
    let config_state = Arc::new(Mutex::new(initial_config));
    let initial_json =
        serde_json::to_string(&*config_state.lock().unwrap_or_else(|e| e.into_inner()))
            .unwrap_or_else(|_| "{}".into());

    let save_state = config_state.clone();
    let save_path = config_path;
    let sleep_interrupt = interrupt;
    sandbox
        .with_context(|ctx| -> rquickjs::Result<()> {
            let globals = ctx.globals();
            let config_val: rquickjs::Value = ctx.eval(format!("({initial_json})"))?;
            globals.set("__moeplayBreezeConfig", config_val)?;
            let save_fn = Function::new(ctx.clone(), move |key: String, value_json: String| {
                let parsed = serde_json::from_str::<Value>(&value_json).unwrap_or(Value::Null);
                if let Ok(mut map) = save_state.lock() {
                    map.insert(key, parsed);
                    if let Some(ref path) = save_path {
                        if let Err(err) = atomic_write_json(path, &Value::Object(map.clone())) {
                            tracing::warn!("Breeze 插件配置写入失败 ({}): {err}", path.display());
                        }
                    }
                }
            })?;
            globals.set("__moeplayBreezeSaveConfig", save_fn)?;
            let sleep_fn = Function::new(ctx.clone(), move |ms: u64| {
                let total = Duration::from_millis(ms.min(MAX_SLEEP_MS));
                let step = Duration::from_millis(20);
                let start = Instant::now();
                while start.elapsed() < total {
                    if sleep_interrupt.load(Ordering::Relaxed) {
                        break;
                    }
                    let remain = total.saturating_sub(start.elapsed());
                    std::thread::sleep(remain.min(step));
                }
            })?;
            globals.set("__moeplayBreezeSleep", sleep_fn)?;
            Ok(())
        })
        .map_err(|e| format!("初始化 Breeze 宿主桥接失败: {e}"))?;

    let wrapped = build_script(script);
    sandbox.eval_script(&wrapped)?;
    Ok(sandbox)
}

async fn run_plugin_once(
    script: String,
    config_path: Option<PathBuf>,
    method: String,
    payload: Value,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let sandbox = setup_breeze_sandbox(&script, config_path, Arc::new(AtomicBool::new(false)))?;
        sandbox
            .call_loaded("__moeplayBreezeCall", vec![json!(method), payload])
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("插件执行任务异常: {e}"))?
}

struct WorkerCmd {
    method: String,
    payload: Value,
    reply: tokio::sync::oneshot::Sender<Result<Value, String>>,
}

struct PoolEntry {
    tx: std::sync::mpsc::Sender<WorkerCmd>,
    interrupt: Arc<AtomicBool>,
    last_used: Instant,
}

/// Breeze 常驻 QuickJS 插件工作池：每个插件 UUID 独占一个线程并复用已编译脚本与 `init()` 状态。
#[derive(Default)]
pub struct BreezeWorkerPool {
    workers: Mutex<HashMap<String, PoolEntry>>,
}

/// Tauri 托管的 Breeze 工作池状态。
#[derive(Default)]
pub struct BreezePoolState(pub Arc<BreezeWorkerPool>);

impl BreezeWorkerPool {
    pub fn evict(&self, uuid: &str) {
        if let Ok(mut map) = self.workers.lock() {
            if let Some(entry) = map.remove(uuid) {
                entry.interrupt.store(true, Ordering::Relaxed);
                drop(entry.tx);
            }
        }
    }

    fn spawn_worker(
        uuid: String,
        script: String,
        config_path: Option<PathBuf>,
    ) -> Result<PoolEntry, String> {
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let interrupt = Arc::new(AtomicBool::new(false));
        let worker_interrupt = interrupt.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name(format!("breeze-{uuid}"))
            .spawn(move || {
                let sandbox =
                    match setup_breeze_sandbox(&script, config_path, worker_interrupt.clone()) {
                        Ok(s) => {
                            let _ = ready_tx.send(Ok(()));
                            s
                        }
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return;
                        }
                    };
                while let Ok(cmd) = rx.recv() {
                    sandbox.rearm_interrupt();
                    let out = sandbox
                        .call_loaded("__moeplayBreezeCall", vec![json!(cmd.method), cmd.payload])
                        .map_err(|e| e.to_string());
                    let _ = cmd.reply.send(out);
                }
            })
            .map_err(|e| format!("启动 Breeze 插件线程失败: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(PoolEntry {
                tx,
                interrupt,
                last_used: Instant::now(),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("Breeze 插件线程初始化异常退出".into()),
        }
    }

    fn get_or_create(
        &self,
        uuid: &str,
        script: &str,
        config_path: Option<PathBuf>,
    ) -> Result<std::sync::mpsc::Sender<WorkerCmd>, String> {
        let mut map = self.workers.lock().map_err(|e| e.to_string())?;
        // 清理空闲超时 worker
        let expired: Vec<String> = map
            .iter()
            .filter(|(_, entry)| entry.last_used.elapsed() > WORKER_IDLE_TTL)
            .map(|(k, _)| k.clone())
            .collect();
        for key in expired {
            if let Some(entry) = map.remove(&key) {
                entry.interrupt.store(true, Ordering::Relaxed);
            }
        }
        if let Some(entry) = map.get_mut(uuid) {
            entry.last_used = Instant::now();
            return Ok(entry.tx.clone());
        }
        // 达到常驻上限时淘汰最久未使用的 worker
        while map.len() >= MAX_POOL_WORKERS {
            let lru_key = map
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            if let Some(key) = lru_key {
                if let Some(entry) = map.remove(&key) {
                    entry.interrupt.store(true, Ordering::Relaxed);
                }
            } else {
                break;
            }
        }
        let entry = Self::spawn_worker(uuid.to_string(), script.to_string(), config_path)?;
        let tx = entry.tx.clone();
        map.insert(uuid.to_string(), entry);
        Ok(tx)
    }

    pub async fn call(
        &self,
        uuid: &str,
        script: &str,
        config_path: Option<PathBuf>,
        method: &str,
        payload: Value,
    ) -> Result<Value, String> {
        let tx = {
            let uuid = uuid.to_string();
            let script = script.to_string();
            let pool_hit = self.workers.lock().ok().and_then(|mut map| {
                map.get_mut(&uuid).map(|entry| {
                    entry.last_used = Instant::now();
                    entry.tx.clone()
                })
            });
            match pool_hit {
                Some(tx) => tx,
                None => self.get_or_create(&uuid, &script, config_path.clone())?,
            }
        };
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = WorkerCmd {
            method: method.to_string(),
            payload,
            reply: reply_tx,
        };
        if let Err(send_err) = tx.send(cmd) {
            // worker 已退出，淘汰后重建一次并保留原始 payload
            self.evict(uuid);
            let retry_tx = self.get_or_create(uuid, script, config_path)?;
            let (retry_reply_tx, retry_reply_rx) = tokio::sync::oneshot::channel();
            retry_tx
                .send(WorkerCmd {
                    method: send_err.0.method,
                    payload: send_err.0.payload,
                    reply: retry_reply_tx,
                })
                .map_err(|_| "Breeze 插件线程不可用".to_string())?;
            return match tokio::time::timeout(WORKER_CALL_TIMEOUT, retry_reply_rx).await {
                Ok(Ok(res)) => res,
                Ok(Err(_)) => {
                    self.evict(uuid);
                    Err("Breeze 插件线程异常终止".into())
                }
                Err(_) => {
                    self.evict(uuid);
                    Err("Breeze 插件执行超时".into())
                }
            };
        }
        match tokio::time::timeout(WORKER_CALL_TIMEOUT, reply_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => {
                self.evict(uuid);
                Err("Breeze 插件线程异常终止".into())
            }
            Err(_) => {
                self.evict(uuid);
                Err("Breeze 插件执行超时".into())
            }
        }
    }
}

async fn run_plugin(
    app: &tauri::AppHandle,
    pool: &BreezeWorkerPool,
    uuid: &str,
    method: &str,
    payload: Value,
) -> Result<Value, String> {
    let dir = plugin_dir(app, uuid)?;
    let script = std::fs::read_to_string(dir.join("plugin.cjs"))
        .map_err(|_| "还没有安装这个 Breeze 插件".to_string())?;
    let config_path = dir.join("config.json");
    pool.call(uuid, &script, Some(config_path), method, payload)
        .await
}

/// 搜索漫画。返回 Breeze `SearchResultContract`（前端会把它映射为统一结构）。
#[tauri::command]
pub async fn breeze_search(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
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
    run_plugin(&app, &pool.0, &uuid, "searchComic", payload).await
}

/// 获取漫画详情，返回 `ComicDetailContract`（含 eps 章节列表）。
#[tauri::command]
pub async fn breeze_detail(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
    uuid: String,
    comic_id: String,
    extern_data: Option<Value>,
) -> Result<Value, String> {
    let payload =
        json!({ "comicId": comic_id, "extern": extern_data.unwrap_or_else(|| json!({})) });
    run_plugin(&app, &pool.0, &uuid, "getComicDetail", payload).await
}

/// 获取某章的阅读快照（含图片 pages）。
#[tauri::command]
pub async fn breeze_read(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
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
    run_plugin(&app, &pool.0, &uuid, "getReadSnapshot", payload).await
}

/// 通过插件自己的 fetchImageBytes 取图，返回 base64（避免直连图片缺 Referer/需签名）。
#[tauri::command]
pub async fn breeze_image(
    app: tauri::AppHandle,
    pool: State<'_, BreezePoolState>,
    uuid: String,
    url: String,
    extern_data: Option<Value>,
) -> Result<String, String> {
    let payload = json!({
        "url": url,
        "timeoutMs": 30000,
        "extern": extern_data.unwrap_or_else(|| json!({})),
    });
    let result = run_plugin(&app, &pool.0, &uuid, "fetchImageBytes", payload).await;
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
        let sandbox =
            setup_breeze_sandbox(sample_plugin(), None, Arc::new(AtomicBool::new(false))).unwrap();
        let info = sandbox
            .call_loaded("__moeplayBreezeCall", vec![json!("getInfo"), json!({})])
            .unwrap();
        assert_eq!(info["name"], "测试源");
        let out = sandbox
            .call_loaded(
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

    #[tokio::test]
    async fn plugin_config_persists_across_worker_restarts() {
        let script = r#"module.exports={default:{
          saveVal: async(p)=>{
            await bridge.call('save_plugin_config', p.key, p.val);
            return { ok: true };
          },
          loadVal: async(p)=>{
            const raw = JSON.parse(await bridge.call('load_plugin_config', p.key, 'missing'));
            return { value: raw.value };
          }
        }}"#;
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        let pool1 = BreezeWorkerPool::default();
        pool1
            .call(
                "cfg-test",
                script,
                Some(cfg.clone()),
                "saveVal",
                json!({"key": "token", "val": "abc-123"}),
            )
            .await
            .unwrap();
        pool1.evict("cfg-test");

        let pool2 = BreezeWorkerPool::default();
        let out = pool2
            .call(
                "cfg-test",
                script,
                Some(cfg),
                "loadVal",
                json!({"key": "token"}),
            )
            .await
            .unwrap();
        assert_eq!(out["value"], "abc-123");
    }

    #[tokio::test]
    async fn breeze_runtime_set_timeout_is_asynchronous_and_cancellable() {
        let script = r#"module.exports={default:{
          testTimers: async()=>{
            let syncRan = false;
            let cancelledRan = false;
            let fired = false;
            const idCancel = setTimeout(() => { cancelledRan = true; }, 15);
            clearTimeout(idCancel);
            await new Promise((resolve) => {
              const id = setTimeout(() => { fired = true; resolve(); }, 15);
              if (fired) syncRan = true;
              if (!(id > 0)) throw new Error('bad timer id');
            });
            return { syncRan, cancelledRan, fired };
          }
        }}"#;
        let out = run_plugin_once(script.into(), None, "testTimers".into(), json!({}))
            .await
            .unwrap();
        assert_eq!(out["syncRan"], false);
        assert_eq!(out["cancelledRan"], false);
        assert_eq!(out["fired"], true);
    }

    #[tokio::test]
    async fn worker_pool_reuses_initialized_plugin_and_evicts_on_reinstall() {
        let script = r#"
          let initCount = 0;
          module.exports = { default: {
            init: async () => { initCount += 1; },
            searchComic: async () => ({ initCount })
          }};
        "#;
        let pool = BreezeWorkerPool::default();
        let first = pool
            .call("reuse-test", script, None, "searchComic", json!({}))
            .await
            .unwrap();
        let second = pool
            .call("reuse-test", script, None, "searchComic", json!({}))
            .await
            .unwrap();
        assert_eq!(first["initCount"], 1);
        assert_eq!(second["initCount"], 1);

        pool.evict("reuse-test");
        let after_evict = pool
            .call("reuse-test", script, None, "searchComic", json!({}))
            .await
            .unwrap();
        assert_eq!(after_evict["initCount"], 1);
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
            tauri::async_runtime::block_on(run_plugin_once(script, None, method.clone(), payload));
        assert!(result.is_ok(), "plugin call failed: {:?}", result.err());
    }
}
