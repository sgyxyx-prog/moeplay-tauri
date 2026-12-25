//! Tauri commands：规则引擎薄封装（对应 spec §3.4）。

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::future::join_all;
use serde::Serialize;
use tauri::Manager;
use tauri::State;

use crate::rules::engine::{Chapter, Detail, ParseResult, RuleExecError, RuleInput, SearchItem};
use crate::rules::health::{self, HealthErrorKind, HealthProbeResult, SourceHealthInfo};
use crate::rules::kazumi_sync::KazumiSyncResult;
use crate::rules::legado_lite::{convert_legado_source_json, MAX_LEGADO_BATCH_SIZE};
use crate::rules::schema::{
    file_stem_id, normalize_kazumi, validate_manifest, ContentType, LoadedRule, RuleFileFormat,
    RuleLoadError, RuleManifest, RuleOrigin, RuleStatus,
};
use crate::rules::update::{self, RulesMetaInfo, UpdateOutcome};
use crate::rules::{collect_rule_inputs, RuleEngine, RuleEngineState};

/// 内置规则目录（spec Step 3.7）：优先 `$APPDATA/rules-cache/current`（远端热更新缓存），
/// 否则打包资源目录 `resources/rules/`——这是与子任务 1 规则加载入口的唯一集成点。
fn builtin_rules_dir(app: &tauri::AppHandle) -> PathBuf {
    update::resolve_rules_dir(app)
}

/// 自定义规则目录。
fn custom_rules_dir() -> PathBuf {
    let dir = dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("moeplay")
        .join("custom_rules");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!("创建自定义规则目录失败: {e}");
    }
    dir
}

/// 扫描内置 + 自定义规则文件，构造加载输入。
///
/// 规则按类型分目录存放（`resources/rules/{anime,manga,novel}`），热更新缓存亦然，
/// 因此递归扫描子目录；`manifest.json` 是清单而非规则，跳过。
fn discover_rule_inputs(app: &tauri::AppHandle) -> Vec<RuleInput> {
    let mut inputs = Vec::new();
    collect_rule_inputs(&builtin_rules_dir(app), RuleOrigin::Builtin, &mut inputs);
    collect_rule_inputs(&custom_rules_dir(), RuleOrigin::Custom, &mut inputs);
    inputs
}

/// 重新扫描内置 + 自定义规则目录并刷新引擎注册表，返回完整加载结果。
///
/// KazumiRules 同步、内置规则包热更新后都走这里，避免已落盘的新规则要等下次冷启动
/// 才进入执行引擎。`load_rules` 对同 id 的规则是覆盖式更新，不会注销其他规则。
pub(crate) async fn reload_rules_from_disk(app: &tauri::AppHandle) -> Vec<LoadedRule> {
    let engine = app.state::<RuleEngineState>().0.clone();
    let inputs = discover_rule_inputs(app);
    let loaded = engine.load_rules(inputs).await;
    let ready = loaded
        .iter()
        .filter(|rule| rule.status == RuleStatus::Ready)
        .count();
    tracing::info!("重载规则完成: Ready {ready}/{}", loaded.len());
    loaded
}

/// 加载全部规则（内置 + 自定义），返回含 Invalid 项的完整列表。
#[tauri::command]
pub async fn rules_load_all(
    app: tauri::AppHandle,
    state: State<'_, RuleEngineState>,
) -> Result<Vec<LoadedRule>, String> {
    let inputs = discover_rule_inputs(&app);
    Ok(state.0.load_rules(inputs).await)
}

/// 搜索。
///
/// `invocation` 契约：`switchSource` 每次调用生成**独立** invocation
/// scope（如 `play:{contentId}:{seq}`），search/chapters/parse 全程绑定该 scope——新调用通过
/// `cancel_scope(旧 invocation)` 把旧调用整体作废；旧调用迟到的 parse 因 scope 唯一无法取消
/// 最新调用的 token。`invocation` 为空（翻页等非换源场景）时退化为 per-call token，同规则
/// 并发调用（page=1 与 page=2）互不取消。
#[tauri::command]
pub async fn rules_search(
    state: State<'_, RuleEngineState>,
    rule_id: String,
    keyword: String,
    page: u32,
    invocation: String,
) -> Result<Vec<SearchItem>, RuleExecError> {
    let token = state.0.invocation_token(&invocation);
    state.0.search(&rule_id, &keyword, page, token).await
}

/// 详情。scope 契约同 `rules_search`（每次调用独立 token，不取消同规则其他调用）。
#[tauri::command]
pub async fn rules_detail(
    state: State<'_, RuleEngineState>,
    rule_id: String,
    url: String,
) -> Result<Detail, RuleExecError> {
    let token = state.0.per_call_token();
    state.0.detail(&rule_id, &url, token).await
}

/// 章节列表。`invocation` 契约同 `rules_search`（绑定 switchSource 调用级 scope）。
#[tauri::command]
pub async fn rules_chapters(
    state: State<'_, RuleEngineState>,
    rule_id: String,
    detail_url: String,
    invocation: String,
) -> Result<Vec<Chapter>, RuleExecError> {
    let token = state.0.invocation_token(&invocation);
    state.0.chapters(&rule_id, &detail_url, token).await
}

/// 解析播放地址。`scope` 由前端传入：`switchSource` 传入本次调用的 invocation scope
/// （如 "play:{contentId}:{seq}"），实现 FR-02「仅末次调用生效」——scope 按调用唯一，
/// 旧调用迟到的 parse 不会取消最新调用已注册的 token。
#[tauri::command]
pub async fn rules_parse(
    state: State<'_, RuleEngineState>,
    rule_id: String,
    chapter_url: String,
    scope: String,
) -> Result<ParseResult, RuleExecError> {
    let token = state.0.new_scope_token(&scope);
    state.0.parse(&rule_id, &chapter_url, token).await
}

/// 取消指定 scope 下所有未完成任务。
#[tauri::command]
pub async fn rules_cancel_scope(
    state: State<'_, RuleEngineState>,
    scope: String,
) -> Result<(), String> {
    state.0.cancel_scope(&scope);
    Ok(())
}

/// 选取不与已注册 id 或磁盘文件冲突的自定义规则落盘 id。
///
/// 稳定 id = 源文件 stem：落盘名 = stem，重启后
/// `rules_load_all` 以同一文件重载时 id 恒等；`rules_remove_custom` 按同一 id
/// 仍能定位并删除该文件——id 若随机生成，重启后 id 与文件名对不上，删除链路
/// 断裂会让规则「复活」。
///
/// 静默覆盖防护：`rules_import` 若直接写 `custom_rules/{stem}.json`，
/// 导入两个同名 stem 的规则文件会静默覆盖前一个（数据丢失 + 注册表条目被替换），
/// 同名 stem 还可能遮蔽内置规则。因此在写入前检测：目标文件已存在 **或** 该 id 已注册时，
/// 自动追加 `-2`/`-3`… 后缀形成新 id——落盘名即 id，「id = 文件名 stem」的不变量
/// 对后缀名同样成立（重启重载、删除链路均不受影响），且绝不静默覆盖。
pub(crate) fn unique_custom_rule_id(engine: &RuleEngine, stem: &str, dir: &Path) -> String {
    let mut id = stem.to_string();
    let mut n = 2u32;
    while engine.is_registered(&id) || dir.join(format!("{id}.json")).exists() {
        id = format!("{stem}-{n}");
        n += 1;
    }
    id
}

/// 导入规则文件的核心流程（`dir` 为自定义规则落盘目录，可注入便于测试）。
///
/// 读取 → 解析 → schema 校验 → 编译 → 选取不冲突的 id 落盘 → 注册。
/// 任何一步失败返回结构化 [`RuleLoadError`]（前端展示具体校验错误）。
pub(crate) async fn import_rule_to_dir(
    engine: &RuleEngine,
    path: &Path,
    dir: &Path,
) -> Result<LoadedRule, RuleLoadError> {
    let format = RuleFileFormat::from_path(path)
        .ok_or_else(|| RuleLoadError::schema("不支持的文件格式（仅 .json/.yaml/.yml）"))?;
    let text = std::fs::read_to_string(path)
        .map_err(|e| RuleLoadError::schema(format!("读取规则文件失败: {e}")))?;
    let manifest = RuleManifest::from_str(&text, format)?;
    validate_manifest(&manifest)?;
    engine.compile_manifest(&manifest).await?;

    let stem = file_stem_id(path);
    let id = unique_custom_rule_id(engine, &stem, dir);
    let target = dir.join(format!("{id}.json"));
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| RuleLoadError::schema(format!("序列化规则失败: {e}")))?;
    std::fs::write(&target, json)
        .map_err(|e| RuleLoadError::schema(format!("写入自定义规则失败: {e}")))?;

    let loaded = LoadedRule {
        id: id.clone(),
        manifest,
        origin: RuleOrigin::Custom,
        status: RuleStatus::Ready,
        error: None,
    };
    engine.register_loaded(loaded.clone());
    Ok(loaded)
}

/// 导入本地规则文件（前端弹文件对话框拿到路径后传入）。
#[tauri::command]
pub async fn rules_import(
    state: State<'_, RuleEngineState>,
    path: String,
) -> Result<LoadedRule, RuleLoadError> {
    let engine = &state.0;
    import_rule_to_dir(engine, Path::new(&path), &custom_rules_dir()).await
}

/// 删除自定义规则文件：对 json/yaml/yml 同 stem 文件都尝试删除（存在才删）。
///
/// 规则格式回归契约：`discover_rule_inputs` 从自定义目录加载 `.json/.yaml/.yml`
/// （id = 文件名 stem，见 [`file_stem_id`]）。若删除只清 `{id}.json`，同名手动放置的
/// `.yaml`/`.yml` 规则会在下次 `rules_load_all` 时以同一 stem id 重新注册，规则「复活」。
/// 因此对三种扩展名的同 stem 文件都尝试删除，杜绝手动 YAML 规则残留复活。
pub(crate) fn remove_custom_rule_files(dir: &Path, rule_id: &str) -> Result<(), String> {
    for ext in ["json", "yaml", "yml"] {
        let file = dir.join(format!("{rule_id}.{ext}"));
        if file.exists() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 删除自定义规则的核心流程（`dir` 为自定义规则落盘目录，可注入便于测试）。
///
/// 顺序契约：**先删文件、再移除注册表**。若先移除注册表而
/// 文件删除失败，会留下「注册表已删、文件仍在」的状态不一致——残留文件会在下次
/// `rules_load_all` 时以同 stem id 复活。文件删除失败时注册表条目保留，状态一致。
pub(crate) fn remove_custom_rule(
    engine: &RuleEngine,
    dir: &Path,
    rule_id: &str,
) -> Result<(), String> {
    remove_custom_rule_files(dir, rule_id)?;
    engine.remove_rule(rule_id)
}

/// 删除自定义规则（内置规则拒绝删除）。同 stem 的 json/yaml/yml 文件一并清除。
#[tauri::command]
pub async fn rules_remove_custom(
    state: State<'_, RuleEngineState>,
    rule_id: String,
) -> Result<(), String> {
    let engine = &state.0;
    remove_custom_rule(engine, &custom_rules_dir(), &rule_id)
}

/// 导出全部规则（内置 + 自定义）为 JSON 数组到指定路径。
#[tauri::command]
pub async fn rules_export(state: State<'_, RuleEngineState>, path: String) -> Result<u32, String> {
    let manifests = state.0.all_manifests();
    let json = serde_json::to_string_pretty(&manifests).map_err(|e| e.to_string())?;
    // 目标父目录不存在时先创建，避免导出静默失败。
    if let Some(parent) = std::path::Path::new(&path).parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
        }
    }
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(manifests.len() as u32)
}

/// 规则包元信息（设置页展示版本/来源/更新时间）。
#[tauri::command]
pub async fn rules_get_meta(app: tauri::AppHandle) -> Result<RulesMetaInfo, String> {
    update::rules_meta_info(&app)
}

/// 检查并更新规则包（启动时自动调用 + 设置页"检查更新"按钮）。
///
/// `force=true` 跳过 24h 节流。网络/签名/应用失败一律回退本地缓存（`FallbackCached`），
/// 不向用户报错（FR-04）。
#[tauri::command]
pub async fn rules_check_and_update(
    app: tauri::AppHandle,
    state: State<'_, RuleEngineState>,
    force: bool,
) -> Result<UpdateOutcome, String> {
    let outcome = update::check_and_update(&app, force).await?;
    // 更新成功 → 以新规则目录热重载引擎注册表。
    if matches!(outcome.status, update::UpdateStatus::Updated) {
        let dir = update::resolve_rules_dir(&app);
        let loaded = crate::rules::reload_all(&state.0, &dir).await;
        let ready = loaded
            .iter()
            .filter(|r| r.status == RuleStatus::Ready)
            .count();
        tracing::info!("热更新后重载规则: Ready {ready}/{}", loaded.len());
    }
    Ok(outcome)
}

/// 立即健康检查（`None` 表示全量探测；并发，单源 10s 超时）。
#[tauri::command]
pub async fn rules_probe_health(
    app: tauri::AppHandle,
    state: State<'_, RuleEngineState>,
    source_ids: Option<Vec<String>>,
) -> Result<Vec<HealthProbeResult>, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("应用数据目录不可用: {e}"))?;
    let rules_dir = update::resolve_rules_dir(&app);
    Ok(health::probe_all(&state.0, &app_data, &rules_dir, source_ids).await)
}

/// 读取持久化的源健康状态（源列表页展示；不触发探测）。
#[tauri::command]
pub async fn rules_get_health(app: tauri::AppHandle) -> Result<Vec<SourceHealthInfo>, String> {
    health::get_health_info(&app)
}

/// 统一同步 KazumiRules 并同时刷新统一规则引擎（`RuleEngineState`）与旧番剧规则状态（`AnimeState`）。
///
/// 任意入口（启动前端、设置页手动同步、后台 6 小时周期任务）都经由此协调函数，
/// 保证磁盘同步互斥、两个引擎不出现“只刷新了一边”的不对称状态，并统一广播事件。
pub(crate) async fn sync_and_reload_kazumi(
    app: &tauri::AppHandle,
    force: bool,
    always_import_legacy: bool,
) -> Result<(KazumiSyncResult, usize, Vec<String>), String> {
    let result = crate::rules::kazumi_sync::sync_from_kazumi(force).await;
    let changed = result.added + result.updated > 0;
    let mut upserted = 0usize;
    let mut errors = Vec::new();
    if changed || always_import_legacy {
        if changed || force {
            reload_rules_from_disk(app).await;
        }
        let anime_state = app.state::<crate::anime::AnimeState>();
        let (count, import_errors) = crate::commands::import_kazumi_rules_from_disk(&anime_state)?;
        upserted = count;
        errors = import_errors;
    }
    if changed || (always_import_legacy && upserted > 0) {
        let _ = tauri::Emitter::emit(
            app,
            "kazumi-rules-synced",
            serde_json::json!({
                "added": result.added,
                "updated": result.updated,
            }),
        );
    }
    Ok((result, upserted, errors))
}

/// 从 KazumiRules 官方规则库同步（kazumi 更新源后，一键拉取最新规则）。
/// 规则以 kazumi 原始格式落盘 `custom_rules/kazumi/`，下次 `rules_load_all`
/// 时自动包装为可执行规则。有新增/更新时立即热重载引擎，并同时刷新旧番剧规则状态。
/// 返回同步统计。
#[tauri::command]
pub async fn rules_sync_kazumi(
    app: tauri::AppHandle,
    force: Option<bool>,
) -> Result<KazumiSyncResult, String> {
    let (result, _upserted, errors) =
        sync_and_reload_kazumi(&app, force.unwrap_or(false), false).await?;
    if !errors.is_empty() {
        tracing::warn!("Kazumi 同步后解析旧番剧规则出现 {} 条错误", errors.len());
    }
    Ok(result)
}

// ── 外部规则统一导入（MoePlay 原生 JSON / Legado-Lite JSON / Mangayomi JS）──

/// 单次外部规则导入体积上限（2 MiB）。
pub const MAX_EXTERNAL_RULE_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;
/// 导入后自动执行的快速健康探测上限与单源超时。
const MAX_IMPORT_PROBES: usize = 3;
const IMPORT_PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// Mangayomi 适配层源码（内嵌进 JS 插件包装脚本）。
const MANGAYOMI_ADAPTER_JS: &str = include_str!("../rules/mangayomi_adapter.js");

/// 自动识别的外部规则格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalRuleFormat {
    Native,
    Legado,
    Mangayomi,
}

/// 单条导入成功的规则摘要。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRuleImportedItem {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub base_url: String,
}

/// 单条导入跳过/失败的规则摘要。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRuleSkippedItem {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub reason: String,
}

/// 外部规则导入报告。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRuleImportReport {
    pub detected_format: ExternalRuleFormat,
    pub imported: Vec<ExternalRuleImportedItem>,
    pub skipped: Vec<ExternalRuleSkippedItem>,
    pub probe_results: Vec<HealthProbeResult>,
}

fn content_type_label(ct: ContentType) -> &'static str {
    match ct {
        ContentType::Anime => "anime",
        ContentType::Manga => "manga",
        ContentType::Novel => "novel",
    }
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn sanitize_rule_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(48));
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
            last_dash = false;
        } else if (ch == '-' || ch.is_whitespace() || ch == '.') && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.chars().count() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() {
        "imported-rule".to_string()
    } else {
        trimmed.to_string()
    }
}

fn stem_from_hint(filename_hint: Option<&str>) -> Option<String> {
    let raw = filename_hint?.trim();
    if raw.is_empty() {
        return None;
    }
    let stem = Path::new(raw).file_stem()?.to_str()?.trim();
    if stem.is_empty() {
        return None;
    }
    Some(sanitize_rule_stem(stem))
}

fn validate_http_base_url(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{field} 不能为空"));
    }
    let lower = trimmed.to_ascii_lowercase();
    for forbidden in ["javascript:", "file:", "data:", "vbscript:"] {
        if lower.starts_with(forbidden) {
            return Err(format!("{field} 包含不安全的协议: {forbidden}"));
        }
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("{field} 不是合法 URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "{field} 仅支持 http/https 协议，当前为 {}",
            parsed.scheme()
        ));
    }
    if parsed.host_str().is_none() {
        return Err(format!("{field} 缺少合法主机名"));
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn has_legado_keys(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    [
        "bookSourceUrl",
        "bookSourceName",
        "ruleSearch",
        "ruleBookInfo",
        "ruleToc",
        "ruleContent",
    ]
    .iter()
    .any(|k| obj.contains_key(*k))
}

fn detect_external_format(
    trimmed: &str,
    filename_hint: Option<&str>,
) -> Result<(ExternalRuleFormat, Option<serde_json::Value>), String> {
    if let Some(hint) = filename_hint {
        let lower = hint.trim().to_ascii_lowercase();
        if lower.ends_with(".js") || lower.ends_with(".mjs") {
            return Ok((ExternalRuleFormat::Mangayomi, None));
        }
    }

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let val: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("JSON 解析失败: {e}"))?;
        let first_obj = match &val {
            serde_json::Value::Object(map) => Some(map),
            serde_json::Value::Array(arr) => {
                if arr.is_empty() {
                    return Err("JSON 数组为空，未包含任何规则".to_string());
                }
                arr.iter().find_map(|item| item.as_object())
            }
            _ => None,
        };
        let Some(obj) = first_obj else {
            return Err("JSON 规则必须是对象或对象数组".to_string());
        };
        let fmt = if has_legado_keys(obj) {
            ExternalRuleFormat::Legado
        } else {
            ExternalRuleFormat::Native
        };
        return Ok((fmt, Some(val)));
    }

    if trimmed.contains("class ")
        || trimmed.contains("extends MProvider")
        || trimmed.contains("function search")
    {
        return Ok((ExternalRuleFormat::Mangayomi, None));
    }

    Err("无法识别的规则格式：支持 MoePlay JSON、Legado 书源 JSON 或 Mangayomi JS 插件".to_string())
}

fn extract_js_string_prop(src: &str, keys: &[&str]) -> Option<String> {
    for key in keys {
        let mut offset = 0;
        while let Some(rel) = src[offset..].find(key) {
            let start = offset + rel;
            let prev = src[..start].chars().next_back();
            let valid_prev = prev
                .map(|c| !c.is_alphanumeric() && c != '_' && c != '$')
                .unwrap_or(true);
            let after_key = start + key.len();
            let tail = &src[after_key..];
            let tail_trim = tail.trim_start();
            // 允许可选的闭合引号（JSON 键 `"baseUrl": "..."`）
            let tail_after_quote = tail_trim
                .strip_prefix('"')
                .or_else(|| tail_trim.strip_prefix('\''))
                .map(str::trim_start)
                .unwrap_or(tail_trim);
            let valid_key_quote = prev
                .map(|c| c == '"' || c == '\'' || (!c.is_alphanumeric() && c != '_' && c != '$'))
                .unwrap_or(true);
            if valid_prev
                && valid_key_quote
                && (tail_after_quote.starts_with(':') || tail_after_quote.starts_with('='))
            {
                let after_sep = tail_after_quote[1..].trim_start();
                let quote = after_sep.chars().next();
                if let Some(q @ ('"' | '\'')) = quote {
                    let mut val = String::new();
                    let mut escaped = false;
                    let mut closed = false;
                    for ch in after_sep[q.len_utf8()..].chars() {
                        if escaped {
                            val.push(ch);
                            escaped = false;
                        } else if ch == '\\' {
                            escaped = true;
                        } else if ch == q {
                            closed = true;
                            break;
                        } else if ch == '\n' || ch == '\r' {
                            break;
                        } else {
                            val.push(ch);
                        }
                    }
                    if closed && !val.trim().is_empty() {
                        return Some(val.trim().to_string());
                    }
                }
            }
            offset = after_key;
        }
    }
    None
}

fn extract_js_bool_prop(src: &str, keys: &[&str]) -> Option<bool> {
    for key in keys {
        let mut offset = 0;
        while let Some(rel) = src[offset..].find(key) {
            let start = offset + rel;
            let after_key = start + key.len();
            let tail = src[after_key..].trim_start();
            let tail = tail
                .strip_prefix('"')
                .or_else(|| tail.strip_prefix('\''))
                .map(str::trim_start)
                .unwrap_or(tail);
            if let Some(rest) = tail.strip_prefix(':').or_else(|| tail.strip_prefix('=')) {
                let val = rest.trim_start();
                if val.starts_with("true") {
                    return Some(true);
                }
                if val.starts_with("false") {
                    return Some(false);
                }
            }
            offset = after_key;
        }
    }
    None
}

fn extract_mangayomi_class_name(src: &str) -> Option<(String, bool)> {
    let mut fallback = None;
    let mut offset = 0;
    while let Some(rel) = src[offset..].find("class ") {
        let start = offset + rel;
        let prev = src[..start].chars().next_back();
        let valid_prev = prev
            .map(|c| !c.is_alphanumeric() && c != '_' && c != '$')
            .unwrap_or(true);
        let rest = &src[start + "class ".len()..];
        let trimmed = rest.trim_start();
        let name: String = trimmed
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
            .collect();
        if valid_prev && !name.is_empty() {
            let after_name = trimmed[name.len()..].trim_start();
            if after_name.starts_with("extends MProvider") {
                return Some((name, true));
            }
            if fallback.is_none() {
                fallback = Some((name, false));
            }
        }
        offset = start + "class ".len();
    }
    fallback
}

fn strip_js_esm_exports(src: &str) -> String {
    let mut out = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("export default class ") {
            out.push(format!("class {rest}"));
        } else if let Some(rest) = trimmed.strip_prefix("export default function ") {
            out.push(format!("function {rest}"));
        } else if let Some(rest) = trimmed.strip_prefix("export class ") {
            out.push(format!("class {rest}"));
        } else if let Some(rest) = trimmed.strip_prefix("export function ") {
            out.push(format!("function {rest}"));
        } else if trimmed.starts_with("export default ") && !trimmed.contains('{') {
            continue;
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

fn parse_mangayomi_content_type(src: &str) -> ContentType {
    if let Some(raw) = extract_js_string_prop(src, &["contentType", "mediaType", "itemType"]) {
        match raw.to_ascii_lowercase().as_str() {
            "anime" | "video" | "1" => return ContentType::Anime,
            "novel" | "book" | "2" => return ContentType::Novel,
            _ => return ContentType::Manga,
        }
    }
    let lower = src.to_ascii_lowercase();
    if lower.contains("getvideolist") {
        ContentType::Anime
    } else if lower.contains("gethtmlcontent") {
        ContentType::Novel
    } else {
        ContentType::Manga
    }
}

fn wrap_mangayomi_js(payload: &str, filename_hint: Option<&str>) -> Result<RuleManifest, String> {
    let raw_base_url = extract_js_string_prop(payload, &["baseUrl", "baseURL"])
        .ok_or_else(|| "Mangayomi JS 插件缺少合法的 http(s) baseUrl 字段".to_string())?;
    let base_url = validate_http_base_url(&raw_base_url, "baseUrl")?;

    let name = extract_js_string_prop(payload, &["name"])
        .or_else(|| stem_from_hint(filename_hint))
        .unwrap_or_else(|| "Mangayomi 插件".to_string());
    let version = extract_js_string_prop(payload, &["version"]).unwrap_or_else(|| "1.0.0".into());
    let language = extract_js_string_prop(payload, &["language", "lang"])
        .unwrap_or_else(|| "zh-CN".to_string());
    let nsfw = extract_js_bool_prop(payload, &["isNsfw", "nsfw"]).unwrap_or(false);
    let content_type = parse_mangayomi_content_type(payload);
    let sanitized_js = strip_js_esm_exports(payload);
    let base_js = serde_json::to_string(&base_url).unwrap_or_else(|_| "\"\"".into());
    let content_type_js = serde_json::to_string(content_type_label(content_type))
        .unwrap_or_else(|_| "\"manga\"".into());

    let compat_shim = "if (typeof Client === 'undefined') { var Client = MyClient; }\n\
if (typeof Document === 'undefined') { var Document = MyDocument; }\n\
if (typeof SharedPreferences === 'undefined') { var SharedPreferences = MySharedPreferences; }\n";

    let (search, detail, chapter, parse) = if let Some((class_name, _extends_provider)) =
        extract_mangayomi_class_name(&sanitized_js)
    {
        let prefix = format!(
                "{MANGAYOMI_ADAPTER_JS}\n{compat_shim}\n{sanitized_js}\n\
var __my_provider = new {class_name}();\n\
__my_provider.source = Object.assign({{}}, __my_provider.source || {{}}, {{ baseUrl: {base_js} }});\n\
var __my_adapted = myAdaptProvider(__my_provider, {{ baseUrl: {base_js}, contentType: {content_type_js} }});\n"
            );
        (
            format!(
                "{prefix}function search(kw, page) {{ return __my_adapted.search(kw, page); }}"
            ),
            format!("{prefix}function detail(url) {{ return __my_adapted.detail(url); }}"),
            format!(
                "{prefix}function chapter(detailUrl) {{ return __my_adapted.chapter(detailUrl); }}"
            ),
            format!(
                "{prefix}function parse(chapterUrl) {{ return __my_adapted.parse(chapterUrl); }}"
            ),
        )
    } else if sanitized_js.contains("function search") {
        let prefix = format!("{MANGAYOMI_ADAPTER_JS}\n{compat_shim}\n{sanitized_js}\n");
        let detail_stub = if sanitized_js.contains("function detail") {
            String::new()
        } else {
            "function detail(url) { return { title: '', cover: null, description: null, extra: {} }; }".to_string()
        };
        let chapter_stub = if sanitized_js.contains("function chapter") {
            String::new()
        } else {
            "function chapter(detailUrl) { return []; }".to_string()
        };
        let parse_stub = if sanitized_js.contains("function parse") {
            " ".to_string()
        } else {
            "function parse(chapterUrl) { return { urls: [], kind: 'images' }; }".to_string()
        };
        (
            prefix.clone(),
            format!("{prefix}{detail_stub}"),
            format!("{prefix}{chapter_stub}"),
            format!("{prefix}{parse_stub}"),
        )
    } else {
        return Err("Mangayomi JS 插件缺少 MProvider 类定义或 search 函数".to_string());
    };

    let manifest = RuleManifest {
        name,
        version,
        content_type,
        base_url,
        language,
        nsfw,
        author: Some("Mangayomi".to_string()),
        search,
        detail,
        chapter,
        parse,
        search_url: None,
        search_list: None,
        search_name: None,
        search_result: None,
        chapter_roads: None,
        chapter_result: None,
        user_agent: None,
        referer: None,
        kazumi_api: None,
        search_mode: String::new(),
        chapter_mode: String::new(),
        search_api_config: None,
        chapter_api_config: None,
        muli_sources: None,
        use_post: false,
    };
    validate_manifest(&manifest).map_err(|e| e.message)?;
    Ok(manifest)
}

async fn persist_manifest_to_dir(
    engine: &RuleEngine,
    manifest: RuleManifest,
    stem: &str,
    dir: &Path,
) -> Result<ExternalRuleImportedItem, String> {
    validate_manifest(&manifest).map_err(|e| e.message)?;
    let _ = validate_http_base_url(&manifest.base_url, "baseUrl")?;
    engine
        .compile_manifest(&manifest)
        .await
        .map_err(|e| format!("脚本编译校验失败: {}", e.message))?;

    let safe_stem = sanitize_rule_stem(stem);
    let id = unique_custom_rule_id(engine, &safe_stem, dir);
    let target = dir.join(format!("{id}.json"));
    let json =
        serde_json::to_string_pretty(&manifest).map_err(|e| format!("序列化规则失败: {e}"))?;
    std::fs::write(&target, json).map_err(|e| format!("写入自定义规则失败: {e}"))?;

    let item = ExternalRuleImportedItem {
        id: id.clone(),
        name: manifest.name.clone(),
        content_type: content_type_label(manifest.content_type).to_string(),
        base_url: manifest.base_url.clone(),
    };
    engine.register_loaded(LoadedRule {
        id,
        manifest,
        origin: RuleOrigin::Custom,
        status: RuleStatus::Ready,
        error: None,
    });
    Ok(item)
}

/// 外部规则导入核心流程（`dir` 可注入，便于单元测试隔离磁盘目录）。
pub(crate) async fn import_external_to_dir(
    engine: &RuleEngine,
    payload: &str,
    filename_hint: Option<&str>,
    dir: &Path,
) -> Result<ExternalRuleImportReport, String> {
    if payload.len() > MAX_EXTERNAL_RULE_PAYLOAD_BYTES {
        return Err(format!(
            "导入内容超过 2 MiB 上限（当前 {} 字节）",
            payload.len()
        ));
    }
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Err("导入内容不能为空".to_string());
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Err(format!("创建自定义规则目录失败: {e}"));
    }

    let (detected_format, parsed_json) = detect_external_format(trimmed, filename_hint)?;
    let hint_stem = stem_from_hint(filename_hint);
    let mut imported = Vec::new();
    let mut skipped = Vec::new();

    match detected_format {
        ExternalRuleFormat::Mangayomi => {
            let manifest = wrap_mangayomi_js(trimmed, filename_hint)?;
            let stem = hint_stem.unwrap_or_else(|| sanitize_rule_stem(&manifest.name));
            let item = persist_manifest_to_dir(engine, manifest, &stem, dir).await?;
            imported.push(item);
        }
        ExternalRuleFormat::Legado => {
            let value = parsed_json.expect("Legado format implies parsed JSON");
            match value {
                serde_json::Value::Array(items) => {
                    if items.len() > MAX_LEGADO_BATCH_SIZE {
                        return Err(format!(
                            "Legado 批量书源数量超过上限 ({MAX_LEGADO_BATCH_SIZE})"
                        ));
                    }
                    for (index, item_val) in items.into_iter().enumerate() {
                        let name_hint = item_val
                            .get("bookSourceName")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        let raw_item = match serde_json::to_string(&item_val) {
                            Ok(s) => s,
                            Err(e) => {
                                skipped.push(ExternalRuleSkippedItem {
                                    index,
                                    name: name_hint,
                                    reason: format!("序列化条目失败: {e}"),
                                });
                                continue;
                            }
                        };
                        match convert_legado_source_json(&raw_item) {
                            Ok(manifest) => {
                                let stem = sanitize_rule_stem(&manifest.name);
                                match persist_manifest_to_dir(engine, manifest, &stem, dir).await {
                                    Ok(done) => imported.push(done),
                                    Err(reason) => skipped.push(ExternalRuleSkippedItem {
                                        index,
                                        name: name_hint,
                                        reason,
                                    }),
                                }
                            }
                            Err(reason) => skipped.push(ExternalRuleSkippedItem {
                                index,
                                name: name_hint,
                                reason,
                            }),
                        }
                    }
                }
                _ => {
                    let manifest = convert_legado_source_json(trimmed)?;
                    let stem = hint_stem.unwrap_or_else(|| sanitize_rule_stem(&manifest.name));
                    let done = persist_manifest_to_dir(engine, manifest, &stem, dir).await?;
                    imported.push(done);
                }
            }
        }
        ExternalRuleFormat::Native => {
            let value = parsed_json.expect("Native format implies parsed JSON");
            match value {
                serde_json::Value::Array(items) => {
                    if items.len() > MAX_LEGADO_BATCH_SIZE {
                        return Err(format!("批量规则数量超过上限 ({MAX_LEGADO_BATCH_SIZE})"));
                    }
                    for (index, item_val) in items.into_iter().enumerate() {
                        let name_hint = item_val
                            .get("name")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        let raw_item = match serde_json::to_string(&item_val) {
                            Ok(s) => s,
                            Err(e) => {
                                skipped.push(ExternalRuleSkippedItem {
                                    index,
                                    name: name_hint,
                                    reason: format!("序列化条目失败: {e}"),
                                });
                                continue;
                            }
                        };
                        let mut manifest =
                            match RuleManifest::from_str(&raw_item, RuleFileFormat::Json) {
                                Ok(m) => m,
                                Err(e) => {
                                    skipped.push(ExternalRuleSkippedItem {
                                        index,
                                        name: name_hint,
                                        reason: e.message,
                                    });
                                    continue;
                                }
                            };
                        if let Err(e) = normalize_kazumi(&mut manifest) {
                            skipped.push(ExternalRuleSkippedItem {
                                index,
                                name: name_hint,
                                reason: e.message,
                            });
                            continue;
                        }
                        if let Err(reason) = validate_http_base_url(&manifest.base_url, "baseUrl") {
                            skipped.push(ExternalRuleSkippedItem {
                                index,
                                name: name_hint,
                                reason,
                            });
                            continue;
                        }
                        let stem = sanitize_rule_stem(&manifest.name);
                        match persist_manifest_to_dir(engine, manifest, &stem, dir).await {
                            Ok(done) => imported.push(done),
                            Err(reason) => skipped.push(ExternalRuleSkippedItem {
                                index,
                                name: name_hint,
                                reason,
                            }),
                        }
                    }
                }
                _ => {
                    let mut manifest = RuleManifest::from_str(trimmed, RuleFileFormat::Json)
                        .map_err(|e| e.message)?;
                    normalize_kazumi(&mut manifest).map_err(|e| e.message)?;
                    let _ = validate_http_base_url(&manifest.base_url, "baseUrl")?;
                    let stem = hint_stem.unwrap_or_else(|| sanitize_rule_stem(&manifest.name));
                    let done = persist_manifest_to_dir(engine, manifest, &stem, dir).await?;
                    imported.push(done);
                }
            }
        }
    }

    Ok(ExternalRuleImportReport {
        detected_format,
        imported,
        skipped,
        probe_results: Vec::new(),
    })
}

/// 统一导入外部规则（自动识别 MoePlay 原生 JSON / Legado-Lite JSON / Mangayomi JS）。
///
/// 落盘至 `custom_rules_dir()`，通过 `state.0.load_rules(...)` 重载新写入文件，
/// 并对最多前 3 条导入规则执行带 3s 超时的并发快速探测。
#[tauri::command]
pub async fn rules_import_external(
    app: tauri::AppHandle,
    state: State<'_, RuleEngineState>,
    payload: String,
    filename_hint: Option<String>,
) -> Result<ExternalRuleImportReport, String> {
    let _ = &app;
    let dir = custom_rules_dir();
    let mut report =
        import_external_to_dir(&state.0, &payload, filename_hint.as_deref(), &dir).await?;

    if !report.imported.is_empty() {
        let inputs: Vec<RuleInput> = report
            .imported
            .iter()
            .map(|item| RuleInput::File {
                path: dir.join(format!("{}.json", item.id)),
                origin: RuleOrigin::Custom,
            })
            .collect();
        let reloaded = state.0.load_rules(inputs).await;
        let mut kept = Vec::with_capacity(report.imported.len());
        for (idx, item) in report.imported.into_iter().enumerate() {
            let loaded = reloaded.iter().find(|r| r.id == item.id);
            match loaded {
                Some(r) if r.status == RuleStatus::Ready => kept.push(item),
                Some(r) => {
                    let reason = r
                        .error
                        .as_ref()
                        .map(|e| e.message.clone())
                        .unwrap_or_else(|| "重载校验失败".to_string());
                    report.skipped.push(ExternalRuleSkippedItem {
                        index: idx,
                        name: Some(item.name),
                        reason,
                    });
                }
                None => kept.push(item),
            }
        }
        report.imported = kept;

        let engine = state.0.clone();
        let probe_futs = report.imported.iter().take(MAX_IMPORT_PROBES).map(|item| {
            let engine = engine.clone();
            let id = item.id.clone();
            async move {
                let started = std::time::Instant::now();
                match tokio::time::timeout(
                    IMPORT_PROBE_TIMEOUT,
                    health::probe_one(&engine, &id, "一"),
                )
                .await
                {
                    Ok(res) => res,
                    Err(_) => HealthProbeResult {
                        source_id: id,
                        ok: false,
                        latency_ms: started.elapsed().as_millis() as u64,
                        stage: "timeout".to_string(),
                        error_kind: Some(HealthErrorKind::Timeout),
                        http_status: None,
                        checked_at: now_unix_secs(),
                        last_known: None,
                        error: Some("导入探测超时（3s）".to_string()),
                        degraded_reason: None,
                    },
                }
            }
        });
        report.probe_results = join_all(probe_futs).await;
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_engine() -> RuleEngine {
        RuleEngine::new(
            reqwest::Client::builder()
                .user_agent("moeplay-test")
                .build()
                .unwrap(),
        )
    }

    fn native_json(name: &str, base_url: &str) -> String {
        serde_json::json!({
            "name": name,
            "version": "1.0.0",
            "contentType": "anime",
            "baseUrl": base_url,
            "search": "function search(kw, page) { return []; }",
            "detail": "function detail(url) { return { title: '', cover: null, description: null, extra: {} }; }",
            "chapter": "function chapter(detailUrl) { return []; }",
            "parse": "function parse(chapterUrl) { return { urls: [], kind: 'video' }; }"
        })
        .to_string()
    }

    #[tokio::test]
    async fn external_import_rejects_oversized_payload() {
        let engine = test_engine();
        let dir = tempfile::tempdir().unwrap();
        let oversized = "a".repeat(MAX_EXTERNAL_RULE_PAYLOAD_BYTES + 1);
        let err = import_external_to_dir(&engine, &oversized, Some("huge.json"), dir.path())
            .await
            .unwrap_err();
        assert!(err.contains("2 MiB"), "unexpected error: {err}");
    }

    #[tokio::test]
    async fn external_import_rejects_unsafe_schemes() {
        let engine = test_engine();
        let dir = tempfile::tempdir().unwrap();
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,boom",
        ] {
            let native = native_json("坏原生源", bad);
            assert!(
                import_external_to_dir(&engine, &native, Some("bad.json"), dir.path())
                    .await
                    .is_err(),
                "native should reject {bad}"
            );

            let legado = serde_json::json!({
                "bookSourceName": "坏书源",
                "bookSourceUrl": bad
            })
            .to_string();
            assert!(
                import_external_to_dir(&engine, &legado, Some("bad.json"), dir.path())
                    .await
                    .is_err(),
                "legado should reject {bad}"
            );

            let mangayomi = format!(
                r#"
                const source = {{ name: "坏插件", baseUrl: "{bad}" }};
                class DefaultExtension extends MProvider {{
                    search(kw, page) {{ return {{ list: [], hasNextPage: false }}; }}
                }}
                "#
            );
            assert!(
                import_external_to_dir(&engine, &mangayomi, Some("bad.js"), dir.path())
                    .await
                    .is_err(),
                "mangayomi should reject {bad}"
            );
        }
    }

    #[tokio::test]
    async fn external_import_converts_legado_json_array() {
        let engine = test_engine();
        let dir = tempfile::tempdir().unwrap();
        let payload = serde_json::json!([
            {
                "bookSourceName": "书源甲",
                "bookSourceUrl": "https://books-a.example",
                "searchUrl": "/search?k={{key}}&p={{page}}",
                "ruleSearch": {
                    "bookList": "class.item",
                    "name": "a@text",
                    "bookUrl": "a@href"
                }
            },
            {
                "bookSourceName": "恶意书源",
                "bookSourceUrl": "javascript:alert(1)"
            },
            {
                "bookSourceName": "书源乙",
                "bookSourceUrl": "https://books-b.example"
            }
        ])
        .to_string();

        let report = import_external_to_dir(&engine, &payload, Some("books.json"), dir.path())
            .await
            .unwrap();
        assert_eq!(report.detected_format, ExternalRuleFormat::Legado);
        assert_eq!(report.imported.len(), 2);
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].index, 1);
        assert_eq!(report.skipped[0].name.as_deref(), Some("恶意书源"));

        for item in &report.imported {
            assert_eq!(item.content_type, "novel");
            let file = dir.path().join(format!("{}.json", item.id));
            assert!(file.exists(), "persisted file missing: {:?}", file);
            assert!(engine.is_registered(&item.id));
        }
    }

    #[tokio::test]
    async fn external_import_native_json_no_silent_overwrite() {
        let engine = test_engine();
        let dir = tempfile::tempdir().unwrap();
        let first_payload = native_json("同名源A", "https://a.example");
        let second_payload = native_json("同名源B", "https://b.example");

        let r1 = import_external_to_dir(&engine, &first_payload, Some("dup.json"), dir.path())
            .await
            .unwrap();
        let r2 = import_external_to_dir(&engine, &second_payload, Some("dup.json"), dir.path())
            .await
            .unwrap();

        assert_eq!(r1.detected_format, ExternalRuleFormat::Native);
        assert_eq!(r1.imported.len(), 1);
        assert_eq!(r2.imported.len(), 1);
        assert_eq!(r1.imported[0].id, "dup");
        assert_eq!(r2.imported[0].id, "dup-2");

        let on_disk_1: RuleManifest =
            serde_json::from_slice(&std::fs::read(dir.path().join("dup.json")).unwrap()).unwrap();
        let on_disk_2: RuleManifest =
            serde_json::from_slice(&std::fs::read(dir.path().join("dup-2.json")).unwrap()).unwrap();
        assert_eq!(on_disk_1.name, "同名源A");
        assert_eq!(on_disk_2.name, "同名源B");
    }

    #[tokio::test]
    async fn external_import_mangayomi_js_accepted_and_validated() {
        let engine = test_engine();
        let dir = tempfile::tempdir().unwrap();
        let valid_js = r#"
            const source = {
                name: "示例漫画源",
                baseUrl: "https://manga.example",
                version: "1.2.3",
                lang: "zh-CN",
                isNsfw: false
            };
            class DefaultExtension extends MProvider {
                async search(kw, page) {
                    return { list: [{ name: kw, link: "/m/1" }], hasNextPage: false };
                }
                async getDetail(url) {
                    return { name: "示例", chapters: [{ name: "第1话", url: "/c/1" }] };
                }
                async getPageList(url) {
                    return [{ url: "/p/1.jpg" }];
                }
            }
        "#;

        let report = import_external_to_dir(&engine, valid_js, Some("sample-manga.js"), dir.path())
            .await
            .unwrap();
        assert_eq!(report.detected_format, ExternalRuleFormat::Mangayomi);
        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.imported[0].name, "示例漫画源");
        assert_eq!(report.imported[0].content_type, "manga");
        assert_eq!(report.imported[0].base_url, "https://manga.example");
        assert!(dir
            .path()
            .join(format!("{}.json", report.imported[0].id))
            .exists());
        assert!(engine.is_registered(&report.imported[0].id));

        let broken_js = r#"
            const source = { name: "坏语法插件", baseUrl: "https://broken.example" };
            class DefaultExtension extends MProvider {
                search(kw, page { return []; }
            }
        "#;
        let err = import_external_to_dir(&engine, broken_js, Some("broken.js"), dir.path())
            .await
            .unwrap_err();
        assert!(err.contains("编译校验失败"), "unexpected error: {err}");
    }
}
