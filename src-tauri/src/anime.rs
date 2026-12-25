//! 番剧规则引擎 — 兼容 Kazumi 社区规则 JSON（XPath → CSS 自动转换）

use futures_util::StreamExt;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

// ── 规则(Plugin)模型 — 1:1 映射 Kazumi JSON ─────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AnimeRule {
    #[serde(default, deserialize_with = "deserialize_api")]
    pub api: String,
    #[serde(default = "default_type")]
    pub r#type: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "bool_true")]
    pub muli_sources: bool,
    #[serde(default)]
    pub use_webview: bool,
    #[serde(default = "bool_true")]
    pub use_native_player: bool,
    #[serde(default)]
    pub use_post: bool,
    #[serde(default)]
    pub use_legacy_parser: bool,
    #[serde(default)]
    pub ad_blocker: bool,
    #[serde(default)]
    pub user_agent: String,
    #[serde(default, alias = "baseURL")]
    pub base_url: String,
    #[serde(default, alias = "searchURL")]
    pub search_url: String,
    #[serde(default)]
    pub search_list: String,
    #[serde(default)]
    pub search_name: String,
    #[serde(default)]
    pub search_result: String,
    #[serde(default)]
    pub chapter_roads: String,
    #[serde(default)]
    pub chapter_result: String,
    #[serde(default)]
    pub referer: String,
    #[serde(default)]
    pub search_mode: String,
    #[serde(default)]
    pub chapter_mode: String,
    #[serde(default)]
    pub search_api_config: Option<SearchApiConfig>,
    #[serde(default)]
    pub chapter_api_config: Option<ChapterApiConfig>,
    #[serde(default)]
    pub anti_crawler_config: AntiCrawlerConfig,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AntiCrawlerConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, deserialize_with = "deserialize_stringish")]
    pub captcha_type: String,
    #[serde(default)]
    pub captcha_image: String,
    #[serde(default)]
    pub captcha_input: String,
    #[serde(default)]
    pub captcha_button: String,
    #[serde(default, deserialize_with = "deserialize_stringish")]
    pub captcha_detect_type: String,
    #[serde(default)]
    pub captcha_detect_value: String,
    #[serde(default)]
    pub captcha_script: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiRequestConfig {
    #[serde(default = "default_get_method")]
    pub method: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub query: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub body_type: String,
    #[serde(default)]
    pub body: Option<serde_json::Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchApiConfig {
    #[serde(default)]
    pub request: ApiRequestConfig,
    #[serde(default)]
    pub list_path: String,
    #[serde(default)]
    pub name_path: String,
    #[serde(default)]
    pub source_path: String,
    #[serde(default)]
    pub source_template: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EpisodePageConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub query: BTreeMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterApiConfig {
    #[serde(default)]
    pub request: ApiRequestConfig,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub roads_path: String,
    #[serde(default)]
    pub road_name_path: String,
    #[serde(default)]
    pub episodes_path: String,
    #[serde(default)]
    pub episode_name_path: String,
    #[serde(default)]
    pub episode_url_path: String,
    #[serde(default)]
    pub road_names_path: String,
    #[serde(default)]
    pub road_episodes_path: String,
    #[serde(default = "default_road_separator")]
    pub road_separator: String,
    #[serde(default = "default_episode_separator")]
    pub episode_separator: String,
    #[serde(default = "default_field_separator")]
    pub field_separator: String,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub episode_page: Option<EpisodePageConfig>,
}

fn default_type() -> String {
    "anime".into()
}
fn default_get_method() -> String {
    "GET".into()
}
fn default_road_separator() -> String {
    "$$$".into()
}
fn default_episode_separator() -> String {
    "#".into()
}
fn default_field_separator() -> String {
    "$".into()
}
fn bool_true() -> bool {
    true
}

fn deserialize_stringish<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::String(s)) => s,
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
        None => String::new(),
    })
}

fn deserialize_api<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_stringish(deserializer)
}

#[derive(Serialize, Clone, Debug)]
pub struct SearchItem {
    pub name: String,
    pub url: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Road {
    pub name: String,
    pub episodes: Vec<Episode>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Episode {
    pub name: String,
    pub url: String,
}

// ── 收藏 & 历史（本地持久化）────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AnimeCollect {
    pub bangumi_id: Option<i64>,
    pub name: String,
    pub name_cn: String,
    pub image: String,
    pub air_date: String,
    pub rating: f64,
    pub collect_type: i32, // 1=在看 2=想看 3=搁置 4=看过 5=抛弃
    pub updated_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AnimeHistory {
    pub key: String,
    pub name: String,
    pub name_cn: String,
    pub image: String,
    pub rule_name: String,
    pub last_episode: i32,
    pub last_episode_name: String,
    pub last_road: i32,
    pub progress_ms: i64,
    pub last_src: String,
    pub updated_at: String,
}

// ── 托管状态 ─────────────────────────────────────────────────────────────

/// 内置番剧源清单（2026-12-25 从 KazumiRules 实测筛选：搜索 + 详情 + 线路全链路
/// 200 OK 真实可用；含 cyfz/lzizy/moonci JSON API 源与 MXdm/7sefun/mifun XPath 源）。
pub const BUILTIN_RULE_NAMES: [&str; 6] = ["cyfz", "lzizy", "moonci", "MXdm", "7sefun", "mifun"];

/// 编译期内嵌的内置规则 JSON（与 Kazumi JSON 1:1 兼容，AnimeRule 直接反序列化）。
const BUILTIN_RULES_JSON: &str = include_str!("../resources/builtin_anime_rules.json");

/// 解析内置规则列表；解析失败时静默降级为空（规则文件随源码编译，理论上不会失败）。
pub fn builtin_anime_rules() -> Vec<AnimeRule> {
    serde_json::from_str(BUILTIN_RULES_JSON).unwrap_or_default()
}

/// 合并输入规则与内置规则：输入优先（同名覆盖内置），缺失的内置源补回。
/// 保证前端整体推送 localStorage 规则时内置源不会被清掉。
pub fn merge_with_builtin(input: Vec<AnimeRule>) -> Vec<AnimeRule> {
    let mut merged = input;
    for b in builtin_anime_rules() {
        if !merged.iter().any(|r| r.name == b.name) {
            merged.push(b);
        }
    }
    merged
}

/// 是否为内置规则名（删除保护）。
pub fn is_builtin_rule(name: &str) -> bool {
    BUILTIN_RULE_NAMES.contains(&name)
}

pub struct AnimeState {
    pub rules: Mutex<Vec<AnimeRule>>,
}

impl Default for AnimeState {
    fn default() -> Self {
        Self {
            rules: Mutex::new(builtin_anime_rules()),
        }
    }
}

impl AnimeState {
    /// 启动时恢复规则：优先读磁盘持久化（data_dir/moeplay/anime_rules.json），
    /// 缺失或损坏时回退内置规则库；磁盘内容始终与内置源合并（输入优先，内置补回），
    /// 保证升级新增的内置源对老用户可见。
    pub fn load_or_default() -> Self {
        let disk = std::fs::read_to_string(anime_rules_path())
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<AnimeRule>>(&text).ok());
        let rules = match disk {
            Some(rules) => merge_with_builtin(rules),
            None => builtin_anime_rules(),
        };
        Self {
            rules: Mutex::new(rules),
        }
    }
}

/// 规则磁盘持久化路径
pub fn anime_rules_path() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("moeplay")
        .join("anime_rules.json")
}

// ── XPath → CSS 转换（覆盖 Kazumi 社区规则常用模式）─────────────────────

pub fn xpath_to_css(xpath: &str) -> String {
    let s = xpath.trim();
    if s.is_empty() {
        return String::new();
    }

    let s = if let Some(rest) = s.strip_prefix(".//") {
        rest
    } else if let Some(rest) = s.strip_prefix("//") {
        rest
    } else {
        s
    };
    let s = s.trim_start_matches('/');

    let mut css_parts = Vec::new();
    let segments: Vec<&str> = s.split('/').collect();

    for raw_seg in &segments {
        let seg: &str = raw_seg.trim();
        if seg.is_empty() {
            continue;
        }
        if seg == "text()" {
            continue;
        }
        if seg.starts_with('@') {
            continue;
        }

        if seg.contains('[') {
            // div[@class="xxx"] / div[contains(@class,'xxx')] / div[@id="x"] / div[2] / a[1]
            if let Some(pos) = seg.find('[') {
                let tag = &seg[..pos];
                let pred = &seg[pos + 1..seg.len() - 1]; // strip []

                if pred.starts_with("@class=")
                    || pred.starts_with("@class=\"")
                    || pred.starts_with("@class='")
                {
                    let val = pred
                        .trim_start_matches("@class=")
                        .trim_matches('"')
                        .trim_matches('\'');
                    // multiple classes → .class1.class2
                    let classes: Vec<&str> = val.split_whitespace().collect();
                    let sel = format!("{}.{}", tag, classes.join("."));
                    css_parts.push(sel);
                } else if let Some(rest) = pred.strip_prefix("contains(@") {
                    // contains(@class,'x') / contains(@href,'x') / contains(@id,'x') …
                    // → [attr*="x"]（CSS 属性子串匹配）
                    let (attr, inner) = rest
                        .split_once(',')
                        .map(|(a, b)| (a.trim().to_string(), b.to_string()))
                        .unwrap_or_else(|| (rest.to_string(), String::new()));
                    let inner = inner
                        .trim()
                        .trim_end_matches(')')
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'');
                    css_parts.push(format!("{}[{}*=\"{}\"]", tag, attr, inner));
                } else if pred.starts_with("@id=") {
                    let val = pred
                        .trim_start_matches("@id=")
                        .trim_matches('"')
                        .trim_matches('\'');
                    css_parts.push(format!("{}#{}", tag, val));
                } else if let Ok(idx) = pred.parse::<u32>() {
                    // XPath 位置谓词（1-based，在同名元素中计数）→ CSS :nth-of-type(N)
                    // 注意不能用 :nth-child：XPath div[2] 是「第 2 个 div 子元素」（跳过
                    // 其他标签），:nth-child(2) 要求「第 2 个子元素恰好是 div」，语义不同。
                    if idx > 0 {
                        css_parts.push(format!("{}:nth-of-type({})", tag, idx));
                    } else {
                        css_parts.push(tag.to_string());
                    }
                } else {
                    css_parts.push(tag.to_string());
                }
            }
        } else {
            css_parts.push(seg.to_string());
        }
    }

    css_parts.join(" ")
}

// ── 搜索引擎 ─────────────────────────────────────────────────────────────

fn random_ua() -> &'static str {
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
}

fn shared_client() -> reqwest::Client {
    static CLIENT: crate::http_client::ProxyAwareClient =
        crate::http_client::ProxyAwareClient::new(|| {
            crate::http_client::apply_global_proxy(
                reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(12))
                    .user_agent(random_ua())
                    .pool_max_idle_per_host(8),
            )
            .build()
            .unwrap_or_default()
        });
    CLIENT.get()
}

fn effective_referer(rule: &AnimeRule) -> String {
    let configured = rule.referer.trim();
    if !configured.is_empty() {
        configured.to_string()
    } else {
        format!("{}/", rule.base_url.trim_end_matches('/'))
    }
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_cloudflare_challenge_page(status: reqwest::StatusCode, html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let has_cf_marker = lower.contains("cf-browser-verification")
        || lower.contains("just a moment...")
        || lower.contains("/cdn-cgi/challenge-platform")
        || lower.contains("cf-turnstile")
        || lower.contains("checking your browser before accessing");
    if has_cf_marker {
        return true;
    }
    matches!(status.as_u16(), 403 | 503)
        && (lower.contains("cloudflare")
            || lower.contains("turnstile")
            || lower.contains("attention required!"))
}

fn extract_link_attr(node: ego_tree::NodeRef<'_, scraper::node::Node>) -> Option<String> {
    ["href", "data-href", "data-url", "src"]
        .into_iter()
        .find_map(|attr| {
            crate::rules::xpath::node_attr(node, attr)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
}

pub async fn search_anime(rule: &AnimeRule, keyword: &str) -> Result<Vec<SearchItem>, String> {
    if rule.search_mode.eq_ignore_ascii_case("api") {
        return search_anime_api(rule, keyword).await;
    }
    if rule.search_url.trim().is_empty() {
        return Err("UNSUPPORTED_SEARCH: 该规则未配置搜索地址".into());
    }
    let query_path = rule
        .search_url
        .replace("@keyword", &urlencoding::encode(keyword))
        .replace("@page", "1");
    let query_url = build_full_url(rule, &query_path);

    let client = shared_client();
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(v) = reqwest::header::HeaderValue::from_str(&effective_referer(rule)) {
        headers.insert(reqwest::header::REFERER, v);
    }
    if !rule.user_agent.is_empty() {
        if let Ok(v) = reqwest::header::HeaderValue::from_str(&rule.user_agent) {
            headers.insert(reqwest::header::USER_AGENT, v);
        }
    }

    let resp = if rule.use_post {
        let uri: url::Url = url::Url::parse(&query_url).map_err(|e| e.to_string())?;
        let params: Vec<(String, String)> = uri
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let post_url = url_origin_and_path(&uri);
        client
            .post(&post_url)
            .headers(headers)
            .form(&params)
            .send()
            .await
            .map_err(|e| format!("网络错误: {}", e))?
    } else {
        client
            .get(&query_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| format!("网络错误: {}", e))?
    };
    let status = resp.status();
    let html = resp.text().await.map_err(|e| e.to_string())?;

    if is_cloudflare_challenge_page(status, &html) {
        return Err("CAPTCHA_REQUIRED: 源站触发 Cloudflare/人机验证".into());
    }
    if is_captcha_page(rule, &html) {
        return Err("CAPTCHA_REQUIRED: 源站需要验证".into());
    }

    // HTML 解析是同步 CPU 密集操作。并发搜「全部源」时若在 async worker 线程上解析，
    // 十几个源会瞬间占满 tokio 工作线程池，导致 IPC / 计时器都跑不动、整库「卡死」。
    // 放到阻塞线程池：async 运行时保持响应，各源独立并发返回。
    let parse_rule = rule.clone();
    let items = tokio::task::spawn_blocking(move || parse_search_html(&parse_rule, &html))
        .await
        .map_err(|e| format!("解析任务失败: {}", e))??;

    Ok(items)
}

/// 按规则解析搜索页。使用完整 XPath 子集（`contains`、`starts-with`、
/// 链式谓词、`ancestor::` 等），而不是把表达式粗略翻译成 CSS。
fn parse_search_html(rule: &AnimeRule, html: &str) -> Result<Vec<SearchItem>, String> {
    let doc = scraper::Html::parse_document(html);
    let entries = crate::rules::xpath::select(doc.tree.root(), &rule.search_list)
        .map_err(|e| format!("XPath 错误 (searchList: {}): {}", rule.search_list, e))?;
    if entries.is_empty() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    for elem in entries {
        let name = if rule.search_name.trim().is_empty() {
            collapse_whitespace(&crate::rules::xpath::node_text(elem))
        } else if crate::rules::xpath::is_attribute_expression(&rule.search_name) {
            let values = crate::rules::xpath::select_strings(elem, &rule.search_name)
                .map_err(|e| format!("XPath 错误 (searchName: {}): {}", rule.search_name, e))?;
            values
                .first()
                .map(|v| collapse_whitespace(v))
                .unwrap_or_default()
        } else {
            let nodes = crate::rules::xpath::select(elem, &rule.search_name)
                .map_err(|e| format!("XPath 错误 (searchName: {}): {}", rule.search_name, e))?;
            nodes
                .first()
                .map(|node| collapse_whitespace(&crate::rules::xpath::node_text(*node)))
                .unwrap_or_default()
        };

        let url = if rule.search_result.trim().is_empty() {
            extract_link_attr(elem).unwrap_or_default()
        } else if crate::rules::xpath::is_attribute_expression(&rule.search_result) {
            let values = crate::rules::xpath::select_strings(elem, &rule.search_result)
                .map_err(|e| format!("XPath 错误 (searchResult: {}): {}", rule.search_result, e))?;
            values
                .first()
                .map(|v| v.trim().to_string())
                .unwrap_or_default()
        } else {
            let nodes = crate::rules::xpath::select(elem, &rule.search_result)
                .map_err(|e| format!("XPath 错误 (searchResult: {}): {}", rule.search_result, e))?;
            nodes
                .first()
                .and_then(|node| extract_link_attr(*node))
                .unwrap_or_default()
        };
        let url = url.trim().to_string();
        if !name.is_empty() && !url.is_empty() {
            items.push(SearchItem { name, url });
        }
    }
    Ok(items)
}

pub async fn fetch_roads(rule: &AnimeRule, page_url: &str) -> Result<Vec<Road>, String> {
    if rule.chapter_mode.eq_ignore_ascii_case("api") {
        return fetch_roads_api(rule, page_url).await;
    }
    let full_url = build_full_url(rule, page_url);

    let client = shared_client();
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(v) = reqwest::header::HeaderValue::from_str(&effective_referer(rule)) {
        headers.insert(reqwest::header::REFERER, v);
    }
    if !rule.user_agent.is_empty() {
        if let Ok(v) = reqwest::header::HeaderValue::from_str(&rule.user_agent) {
            headers.insert(reqwest::header::USER_AGENT, v);
        }
    }

    let resp = client
        .get(&full_url)
        .headers(headers)
        .send()
        .await
        .map_err(|e| format!("网络错误: {}", e))?;
    let status = resp.status();
    let html = resp.text().await.map_err(|e| e.to_string())?;

    if is_cloudflare_challenge_page(status, &html) {
        return Err("CAPTCHA_REQUIRED: 源站触发 Cloudflare/人机验证".into());
    }
    if is_captcha_page(rule, &html) {
        return Err("CAPTCHA_REQUIRED: 源站需要验证".into());
    }

    // 解析放到阻塞线程池，避免占用 async worker（与搜索同理，防止「获取线路中」卡死）
    let parse_rule = rule.clone();
    let roads = tokio::task::spawn_blocking(move || parse_roads_html(&parse_rule, &html))
        .await
        .map_err(|e| format!("解析任务失败: {}", e))??;

    Ok(roads)
}

/// 按规则解析章节页。每个线路节点的子查询使用相对 XPath 语义，
/// 兼容 Kazumi 的 `.//a` 与 `//a` 两种常见写法。
fn parse_roads_html(rule: &AnimeRule, html: &str) -> Result<Vec<Road>, String> {
    let doc = scraper::Html::parse_document(html);
    let road_nodes = crate::rules::xpath::select(doc.tree.root(), &rule.chapter_roads)
        .map_err(|e| format!("XPath 错误 (chapterRoads: {}): {}", rule.chapter_roads, e))?;

    let mut roads = Vec::new();
    let mut count = 1;
    for road_elem in road_nodes {
        let mut episodes = Vec::new();
        let chapter_nodes = crate::rules::xpath::select(road_elem, &rule.chapter_result)
            .map_err(|e| format!("XPath 错误 (chapterResult: {}): {}", rule.chapter_result, e))?;
        for ch in chapter_nodes {
            let href = extract_link_attr(ch).unwrap_or_default();
            let mut name = collapse_whitespace(&crate::rules::xpath::node_text(ch));
            if name.is_empty() {
                name = format!("第{}集", episodes.len() + 1);
            }
            if !href.is_empty() {
                episodes.push(Episode { name, url: href });
            }
        }
        if !episodes.is_empty() {
            roads.push(Road {
                name: format!("播放线路{}", count),
                episodes,
            });
            count += 1;
        }
    }
    Ok(roads)
}

async fn search_anime_api(rule: &AnimeRule, keyword: &str) -> Result<Vec<SearchItem>, String> {
    let config = rule
        .search_api_config
        .as_ref()
        .ok_or_else(|| "API search config is missing".to_string())?;
    let substitutions = BTreeMap::from([
        (
            "keyword".to_string(),
            serde_json::Value::String(keyword.to_string()),
        ),
        ("page".to_string(), serde_json::json!(1)),
    ]);
    let body = execute_rule_api_request(rule, &config.request, &substitutions).await?;
    let mut items = Vec::new();
    for entry in select_json_path(&body, &config.list_path)? {
        let name = json_path_scalar(entry, &config.name_path).unwrap_or_default();
        let raw_source = json_path_scalar(entry, &config.source_path).unwrap_or_default();
        let source = if config.source_template.trim().is_empty() {
            raw_source
        } else {
            // Plain replacement is intentional: Kazumi allows templates such
            // as `/GV@source` where the placeholder touches a letter.
            config
                .source_template
                .trim()
                .replace("@source", &urlencoding::encode(&raw_source))
        };
        if !name.trim().is_empty() && !source.trim().is_empty() {
            items.push(SearchItem { name, url: source });
        }
    }
    Ok(items)
}

async fn fetch_roads_api(rule: &AnimeRule, source: &str) -> Result<Vec<Road>, String> {
    let config = rule
        .chapter_api_config
        .as_ref()
        .ok_or_else(|| "API chapter config is missing".to_string())?;
    let format = if config.format.trim().is_empty() {
        "nested"
    } else {
        config.format.trim()
    };
    if !format.eq_ignore_ascii_case("nested") && !format.eq_ignore_ascii_case("delimited") {
        return Err(format!("unsupported API chapter format: {}", config.format));
    }
    let mut variables = BTreeMap::from([(
        "source".to_string(),
        serde_json::Value::String(source.to_string()),
    )]);
    let body = execute_rule_api_request(rule, &config.request, &variables).await?;
    for (name, path) in &config.variables {
        let value = select_json_path(&body, path)?
            .into_iter()
            .find(|value| !value.is_null())
            .cloned()
            .ok_or_else(|| format!("章节响应变量 {name} 未匹配到值: {path}"))?;
        variables.insert(name.clone(), value);
    }

    if format.eq_ignore_ascii_case("delimited") {
        return parse_delimited_chapter_api(config, &body, &variables, &rule.base_url);
    }

    let mut roads = Vec::new();
    let has_roads = !config.roads_path.trim().is_empty();
    let road_values: Vec<&serde_json::Value> = if has_roads {
        select_json_path(&body, &config.roads_path)?
    } else {
        vec![&body]
    };
    for (road_index, road_value) in road_values.into_iter().enumerate() {
        let road_name = if has_roads && !config.road_name_path.trim().is_empty() {
            json_path_scalar(road_value, &config.road_name_path)
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let mut episodes = Vec::new();
        for (episode_index, episode_value) in select_json_path(road_value, &config.episodes_path)?
            .into_iter()
            .enumerate()
        {
            let name = json_path_scalar(episode_value, &config.episode_name_path)
                .unwrap_or_else(|| format!("第{}集", episode_index + 1));
            let raw_url = if !config.episode_url_path.trim().is_empty() {
                json_path_scalar(episode_value, &config.episode_url_path).unwrap_or_default()
            } else {
                String::new()
            };
            let url = resolve_episode_url(
                config,
                &variables,
                &raw_url,
                road_index,
                episode_index,
                &rule.base_url,
            )?;
            if !name.trim().is_empty() && !url.trim().is_empty() {
                episodes.push(Episode { name, url });
            }
        }
        if !episodes.is_empty() {
            roads.push(Road {
                name: if road_name.is_empty() {
                    format!("播放线路{}", roads.len() + 1)
                } else {
                    road_name
                },
                episodes,
            });
        }
    }
    Ok(roads)
}

type RuleVariables = BTreeMap<String, serde_json::Value>;

fn parse_delimited_chapter_api(
    config: &ChapterApiConfig,
    body: &serde_json::Value,
    variables: &RuleVariables,
    base_url: &str,
) -> Result<Vec<Road>, String> {
    if config.road_separator.is_empty()
        || config.episode_separator.is_empty()
        || config.field_separator.is_empty()
    {
        return Err("章节分隔符不能为空".into());
    }
    let names = json_path_scalar(body, &config.road_names_path).unwrap_or_default();
    let episodes_text = json_path_scalar(body, &config.road_episodes_path).unwrap_or_default();
    if episodes_text.is_empty() {
        return Ok(Vec::new());
    }
    let road_names: Vec<&str> = names.split(&config.road_separator).collect();
    let mut roads = Vec::new();
    for (road_index, road) in episodes_text.split(&config.road_separator).enumerate() {
        let mut episodes = Vec::new();
        for (episode_index, raw_entry) in road.split(&config.episode_separator).enumerate() {
            let entry = raw_entry.trim();
            if entry.is_empty() {
                continue;
            }
            let Some(separator) = entry.find(&config.field_separator) else {
                continue;
            };
            let name = entry[..separator].trim();
            let raw_url = entry[separator + config.field_separator.len()..].trim();
            let url = resolve_episode_url(
                config,
                variables,
                raw_url,
                road_index,
                episode_index,
                base_url,
            )?;
            if url.is_empty() {
                continue;
            }
            episodes.push(Episode {
                name: if name.is_empty() {
                    format!("第{}集", episode_index + 1)
                } else {
                    name.to_string()
                },
                url,
            });
        }
        if episodes.is_empty() {
            continue;
        }
        let configured = road_names.get(road_index).copied().unwrap_or("").trim();
        roads.push(Road {
            name: if configured.is_empty() {
                format!("播放线路{}", roads.len() + 1)
            } else {
                configured.to_string()
            },
            episodes,
        });
    }
    Ok(roads)
}

fn resolve_episode_url(
    config: &ChapterApiConfig,
    variables: &RuleVariables,
    raw_url: &str,
    road_index: usize,
    episode_index: usize,
    base_url: &str,
) -> Result<String, String> {
    let Some(page) = &config.episode_page else {
        return Ok(normalize_episode_url(base_url, raw_url));
    };
    if page.url.trim().is_empty() {
        return Err("播放页地址模板不能为空".into());
    }
    let mut vars = variables.clone();
    vars.insert(
        "episodeUrl".into(),
        serde_json::Value::String(raw_url.to_string()),
    );
    vars.insert("roadIndex".into(), serde_json::json!(road_index));
    vars.insert("roadNumber".into(), serde_json::json!(road_index + 1));
    vars.insert("episodeIndex".into(), serde_json::json!(episode_index));
    vars.insert("episodeNumber".into(), serde_json::json!(episode_index + 1));
    let rendered = render_rule_template(page.url.trim(), &vars, true)?;
    let mut url = url::Url::parse(&join_rule_url(base_url, &rendered))
        .map_err(|error| format!("剧集页面 URL 无效: {error}"))?;
    let mut existing: Vec<(String, String)> = url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    for (raw_key, raw_value) in &page.query {
        let key = render_rule_template(raw_key, &vars, false)?;
        let value = json_value_text(&render_rule_value(raw_value, &vars)?);
        existing.retain(|(candidate, _)| candidate != &key);
        existing.push((key, value));
    }
    url.set_query(None);
    if !existing.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in existing {
            pairs.append_pair(&key, &value);
        }
    }
    Ok(normalize_episode_url(base_url, url.as_str()))
}

fn normalize_episode_url(base_url: &str, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let joined = join_rule_url(base_url, raw);
    let Ok(mut resolved) = url::Url::parse(&joined) else {
        return raw.to_string();
    };
    if let Ok(base) = url::Url::parse(base_url.trim()) {
        if base.scheme() == "https"
            && resolved.scheme() == "http"
            && resolved.host_str() == base.host_str()
            && resolved.port_or_known_default() == base.port_or_known_default()
        {
            let _ = resolved.set_scheme("https");
        }
    }
    resolved.to_string()
}

async fn execute_rule_api_request(
    rule: &AnimeRule,
    request: &ApiRequestConfig,
    substitutions: &RuleVariables,
) -> Result<serde_json::Value, String> {
    let method = request.method.trim().to_ascii_uppercase();
    if method != "GET" && method != "POST" {
        return Err(format!("unsupported API request method: {method}"));
    }
    if request.url.trim().is_empty() {
        return Err("API 请求 URL 不能为空".into());
    }
    let url = render_rule_template(request.url.trim(), substitutions, true)?;
    let parsed = url::Url::parse(&url).map_err(|error| format!("API 请求 URL 无效: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(format!("API 请求 URL 无效: {url}"));
    }
    let mut headers = reqwest::header::HeaderMap::new();
    for (name, value) in &request.headers {
        let name = render_rule_template(name, substitutions, false)?;
        let value = render_rule_template(value, substitutions, false)?;
        let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| format!("无效的 API 请求头 {name}: {error}"))?;
        let value = reqwest::header::HeaderValue::from_str(&value)
            .map_err(|error| format!("无效的 API 请求头值 {name}: {error}"))?;
        headers.insert(name, value);
    }
    if !rule.user_agent.is_empty() && !headers.contains_key(reqwest::header::USER_AGENT) {
        let value = reqwest::header::HeaderValue::from_str(&rule.user_agent)
            .map_err(|error| format!("无效的 User-Agent: {error}"))?;
        headers.insert(reqwest::header::USER_AGENT, value);
    }
    if !rule.referer.is_empty() && !headers.contains_key(reqwest::header::REFERER) {
        let value = reqwest::header::HeaderValue::from_str(&rule.referer)
            .map_err(|error| format!("无效的 Referer: {error}"))?;
        headers.insert(reqwest::header::REFERER, value);
    }
    let mut builder = match method.as_str() {
        "GET" => shared_client().get(&url),
        _ => shared_client().post(&url),
    };
    builder = builder.headers(headers);
    let mut query = Vec::<(String, String)>::new();
    for (name, value) in &request.query {
        let name = render_rule_template(name, substitutions, false)?;
        let value = render_rule_value(value, substitutions)?;
        query.push((name, json_value_text(&value)));
    }
    if !query.is_empty() {
        builder = builder.query(&query);
    }
    let body_type = request.body_type.trim().to_ascii_lowercase();
    if method == "POST" && !body_type.is_empty() && body_type != "none" {
        let raw_body = request.body.as_ref().ok_or("API POST 请求缺少 body")?;
        let body = render_rule_value(raw_body, substitutions)?;
        match body_type.as_str() {
            "json" => builder = builder.json(&body),
            "form" => {
                let object = body.as_object().ok_or("API form 请求的 body 必须是对象")?;
                let pairs: Vec<(String, String)> = object
                    .iter()
                    .map(|(key, value)| (key.clone(), json_value_text(value)))
                    .collect();
                builder = builder.form(&pairs);
            }
            other => return Err(format!("unsupported API body type: {other}")),
        }
    }
    let response = builder
        .send()
        .await
        .map_err(|error| format!("API source request failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("API source returned HTTP {}", response.status()));
    }
    response
        .json::<serde_json::Value>()
        .await
        .map_err(|error| format!("API source JSON is invalid: {error}"))
}

fn json_value_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn render_rule_template(
    input: &str,
    variables: &RuleVariables,
    encode: bool,
) -> Result<String, String> {
    let mut rendered = String::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        let ch = input[index..].chars().next().unwrap_or_default();
        if ch == '@' {
            let previous = input[..index].chars().next_back();
            let blocked =
                previous.is_some_and(|value| value.is_ascii_alphanumeric() || value == '_');
            let mut end = index + ch.len_utf8();
            if !blocked {
                if let Some(next) = input[end..].chars().next() {
                    if next.is_ascii_alphabetic() || next == '_' {
                        end += next.len_utf8();
                        while let Some(next) = input[end..].chars().next() {
                            if next.is_ascii_alphanumeric() || next == '_' {
                                end += next.len_utf8();
                            } else {
                                break;
                            }
                        }
                        let name = &input[index + 1..end];
                        let value = variables
                            .get(name)
                            .ok_or_else(|| format!("缺少模板变量 @{name}"))?;
                        let value = json_value_text(value);
                        if encode {
                            rendered.push_str(&urlencoding::encode(&value));
                        } else {
                            rendered.push_str(&value);
                        }
                        index = end;
                        continue;
                    }
                }
            }
        }
        rendered.push(ch);
        index += ch.len_utf8();
    }
    Ok(rendered)
}

fn render_rule_value(
    value: &serde_json::Value,
    variables: &RuleVariables,
) -> Result<serde_json::Value, String> {
    match value {
        serde_json::Value::String(text) => {
            if let Some(name) = text.strip_prefix('@') {
                let mut chars = name.chars();
                if chars
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
                    && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                {
                    return variables
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("缺少模板变量 @{name}"));
                }
            }
            Ok(serde_json::Value::String(render_rule_template(
                text, variables, false,
            )?))
        }
        serde_json::Value::Array(items) => Ok(serde_json::Value::Array(
            items
                .iter()
                .map(|item| render_rule_value(item, variables))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        serde_json::Value::Object(object) => {
            let mut rendered = serde_json::Map::new();
            for (key, item) in object {
                rendered.insert(key.clone(), render_rule_value(item, variables)?);
            }
            Ok(serde_json::Value::Object(rendered))
        }
        other => Ok(other.clone()),
    }
}

fn json_path_scalar(value: &serde_json::Value, path: &str) -> Option<String> {
    select_json_path(value, path)
        .ok()?
        .first()
        .map(|value| json_value_text(value).trim().to_string())
}

fn select_json_path<'a>(
    value: &'a serde_json::Value,
    path: &str,
) -> Result<Vec<&'a serde_json::Value>, String> {
    let tokens = parse_json_path(path)?;
    let mut current = vec![value];
    for token in tokens {
        let mut next = Vec::new();
        for candidate in current {
            match &token {
                JsonPathToken::Key(name) => {
                    if let Some(child) = candidate.as_object().and_then(|object| object.get(name)) {
                        next.push(child);
                    }
                }
                JsonPathToken::Index(index) => {
                    if let Some(child) = candidate.as_array().and_then(|items| items.get(*index)) {
                        next.push(child);
                    }
                }
                JsonPathToken::Wildcard => match candidate {
                    serde_json::Value::Array(items) => next.extend(items),
                    serde_json::Value::Object(object) => next.extend(object.values()),
                    _ => {}
                },
            }
        }
        current = next;
    }
    Ok(current)
}

enum JsonPathToken {
    Key(String),
    Index(usize),
    Wildcard,
}

fn parse_json_path(path: &str) -> Result<Vec<JsonPathToken>, String> {
    let path = path.trim();
    if path.is_empty() || path == "$" {
        return Ok(Vec::new());
    }
    let invalid = || format!("invalid JSON path: {path}");
    let bytes = path.as_bytes();
    if bytes.first() != Some(&b'$') {
        return Err(invalid());
    }
    let mut index = 1;
    let mut tokens = Vec::new();
    while index < bytes.len() {
        match bytes[index] {
            b'.' => {
                index += 1;
                if bytes.get(index) == Some(&b'*') {
                    tokens.push(JsonPathToken::Wildcard);
                    index += 1;
                    continue;
                }
                let start = index;
                while index < bytes.len() && bytes[index] != b'.' && bytes[index] != b'[' {
                    index += 1;
                }
                if start == index {
                    return Err(invalid());
                }
                tokens.push(JsonPathToken::Key(path[start..index].trim().to_string()));
                if matches!(tokens.last(), Some(JsonPathToken::Key(name)) if name.is_empty()) {
                    return Err(invalid());
                }
            }
            b'[' => {
                index += 1;
                let start = index;
                let mut quote = None;
                let mut escaped = false;
                while index < bytes.len() {
                    let byte = bytes[index];
                    if escaped {
                        escaped = false;
                    } else if byte == b'\\' && quote.is_some() {
                        escaped = true;
                    } else if let Some(active) = quote {
                        if byte == active {
                            quote = None;
                        }
                    } else if byte == b'\'' || byte == b'"' {
                        quote = Some(byte);
                    } else if byte == b']' {
                        break;
                    }
                    index += 1;
                }
                if index >= bytes.len() {
                    return Err(invalid());
                }
                let content = path[start..index].trim();
                index += 1;
                if content == "*" {
                    tokens.push(JsonPathToken::Wildcard);
                    continue;
                }
                if content.len() >= 2
                    && (content.starts_with('\'') || content.starts_with('"'))
                    && content.ends_with(content.chars().next().unwrap_or_default())
                {
                    let quote = content.chars().next().unwrap_or_default();
                    let inner = &content[quote.len_utf8()..content.len() - quote.len_utf8()];
                    if inner.contains(quote) {
                        return Err(invalid());
                    }
                    let mut key = String::new();
                    let mut chars = inner.chars();
                    while let Some(ch) = chars.next() {
                        if ch == '\\' {
                            let escaped = chars.next().ok_or_else(invalid)?;
                            key.push(escaped);
                        } else {
                            key.push(ch);
                        }
                    }
                    tokens.push(JsonPathToken::Key(key));
                    continue;
                }
                let number = content.parse::<usize>().map_err(|_| invalid())?;
                tokens.push(JsonPathToken::Index(number));
            }
            _ => return Err(invalid()),
        }
    }
    Ok(tokens)
}

pub fn build_full_url(rule: &AnimeRule, url: &str) -> String {
    join_rule_url(&rule.base_url, url)
}

pub fn join_rule_url(base_url: &str, url: &str) -> String {
    let raw = url.trim();
    if raw.is_empty() {
        return base_url.to_string();
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return raw.to_string();
    }
    if raw.starts_with("//") {
        let scheme = url::Url::parse(base_url)
            .ok()
            .map(|u| u.scheme().to_string())
            .unwrap_or_else(|| "https".into());
        return format!("{}:{}", scheme, raw);
    }

    if let Ok(base) = url::Url::parse(base_url) {
        if raw.starts_with('/') {
            let mut joined = format!("{}://{}", base.scheme(), base.host_str().unwrap_or(""));
            if let Some(port) = base.port() {
                joined.push_str(&format!(":{}", port));
            }
            joined.push_str(raw);
            return joined;
        }

        if base_url.ends_with('/') {
            return format!("{}{}", base_url, raw);
        }
        return format!("{}/{}", base_url.trim_end_matches('/'), raw);
    }

    format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        raw.trim_start_matches('/')
    )
}

fn url_origin_and_path(uri: &url::Url) -> String {
    let mut output = format!("{}://{}", uri.scheme(), uri.host_str().unwrap_or(""));
    if let Some(port) = uri.port() {
        output.push_str(&format!(":{}", port));
    }
    output.push_str(uri.path());
    output
}

pub fn is_captcha_page(rule: &AnimeRule, html: &str) -> bool {
    let config = &rule.anti_crawler_config;
    if !config.enabled || html.trim().is_empty() {
        return false;
    }

    let detect_value = config.captcha_detect_value.trim();
    let detect_type = config.captcha_detect_type.trim();
    if !detect_value.is_empty() {
        if detect_type == "2" || detect_type.eq_ignore_ascii_case("text") {
            if html.contains(detect_value) {
                return true;
            }
        } else if detect_type == "3" || detect_type.eq_ignore_ascii_case("regex") {
            if regex::Regex::new(detect_value)
                .map(|re| re.is_match(html))
                .unwrap_or(false)
            {
                return true;
            }
        } else if captcha_selector_matches(html, detect_value) {
            return true;
        }
    }

    [
        &config.captcha_image,
        &config.captcha_input,
        &config.captcha_button,
    ]
    .iter()
    .any(|selector| captcha_selector_matches(html, selector))
}

fn captcha_selector_matches(html: &str, xpath: &str) -> bool {
    if xpath.trim().is_empty() {
        return false;
    }
    let doc = scraper::Html::parse_document(html);
    crate::rules::xpath::select(doc.tree.root(), xpath)
        .map(|nodes| !nodes.is_empty())
        .unwrap_or(false)
}

// ── 图片代理（Bangumi 封面等外链图片通过 Rust 下载并缓存到本地）────────

fn proxy_client() -> reqwest::Client {
    static CLIENT: crate::http_client::ProxyAwareClient =
        crate::http_client::ProxyAwareClient::new(|| {
            crate::http_client::apply_global_proxy(
                reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(15))
                    .connect_timeout(std::time::Duration::from_secs(8))
                    .user_agent(random_ua())
                    .pool_max_idle_per_host(8),
            )
            .build()
            .unwrap_or_default()
        });
    CLIENT.get()
}

fn proxy_semaphore() -> &'static tokio::sync::Semaphore {
    use std::sync::OnceLock;
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(6))
}

fn image_cache_path(url: &str) -> std::path::PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let hash = h.finish();
    let cache_dir = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("moeplay")
        .join("bgm_covers");
    let _ = std::fs::create_dir_all(&cache_dir);
    cache_dir.join(format!("{:016x}.jpg", hash))
}

pub fn prune_proxy_image_cache(max_age_days: i64, max_total_bytes: u64) -> Result<u64, String> {
    let dir = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("moeplay/bgm_covers");
    if !dir.exists() {
        return Ok(0);
    }
    let now = std::time::SystemTime::now();
    let max_age = std::time::Duration::from_secs((max_age_days.max(0) as u64) * 86_400);
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        files.push((entry.path(), meta.len(), modified));
    }
    let mut removed = 0;
    for (path, _, modified) in &files {
        if now.duration_since(*modified).unwrap_or_default() > max_age
            && std::fs::remove_file(path).is_ok()
        {
            removed += 1;
        }
    }
    files.retain(|(path, _, _)| path.exists());
    files.sort_by_key(|(_, _, modified)| *modified);
    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    for (path, size, _) in files {
        if total <= max_total_bytes {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total = total.saturating_sub(size);
            removed += 1;
        }
    }
    Ok(removed)
}

pub async fn proxy_image(url: &str) -> Result<String, String> {
    if url.is_empty() {
        return Err("空 URL".into());
    }
    let parsed = url::Url::parse(url).map_err(|_| "无效图片 URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("图片 URL 只允许不含凭据的 HTTP/HTTPS 地址".to_string());
    }

    let path = image_cache_path(url);
    if path.exists() {
        return Ok(path.to_string_lossy().to_string());
    }

    let _permit = proxy_semaphore()
        .acquire()
        .await
        .map_err(|e| e.to_string())?;

    // double-check after acquiring permit (another task may have downloaded it)
    if path.exists() {
        return Ok(path.to_string_lossy().to_string());
    }

    let client = proxy_client();
    let resp = client
        .get(url)
        .header("Referer", "https://bgm.tv/")
        .send()
        .await
        .map_err(|e| format!("图片下载失败: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
    if resp
        .content_length()
        .is_some_and(|size| size as usize > MAX_IMAGE_BYTES)
    {
        return Err("图片超过 20 MiB 限制".to_string());
    }
    let mut stream = resp.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        if bytes.len().saturating_add(chunk.len()) > MAX_IMAGE_BYTES {
            return Err("图片超过 20 MiB 限制".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err("空响应".into());
    }
    image::load_from_memory(&bytes).map_err(|_| "上游响应不是有效图片".to_string())?;

    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

pub async fn proxy_images_batch(urls: Vec<String>) -> Vec<(String, String)> {
    let futs: Vec<_> = urls
        .into_iter()
        .map(|url| async move {
            match proxy_image(&url).await {
                Ok(p) => Some((url, p)),
                Err(e) => {
                    tracing::debug!("图片代理跳过 {}: {}", url, e);
                    None
                }
            }
        })
        .collect();
    futures_util::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect()
}

// ── GitHub 规则仓库 ─────────────────────────────────────────────────────

const RULES_BASE: &str = "https://raw.githubusercontent.com/Predidit/KazumiRules/main/";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuleCatalogItem {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub use_native_player: bool,
    #[serde(default)]
    pub anti_crawler_enabled: bool,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub last_update: i64,
}

fn github_client() -> reqwest::Client {
    crate::http_client::build_reqwest_client(20, crate::http_client::app_user_agent())
}

pub async fn fetch_rules_index() -> Result<Vec<RuleCatalogItem>, String> {
    let url = format!("{}index.json", RULES_BASE);
    let resp = github_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("无法连接 GitHub: {}", e))?;
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let raw: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("解析 index.json 失败: {}", e))?;
    let arr = raw
        .as_array()
        .or_else(|| raw.get("value").and_then(|v| v.as_array()))
        .ok_or("index.json 格式错误")?;
    Ok(arr
        .iter()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect())
}

pub async fn fetch_rule_by_name(name: &str) -> Result<AnimeRule, String> {
    let url = format!("{}{}.json", RULES_BASE, name);
    let resp = github_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("下载规则失败: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("规则 {} 不存在 (HTTP {})", name, resp.status()));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("解析规则 {} 失败: {}", name, e))
}

// ── Bangumi API ─────────────────────────────────────────────────────────

const BANGUMI_API: &str = "https://api.bgm.tv";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BangumiSubject {
    pub id: i64,
    pub name: String,
    pub name_cn: String,
    pub image: String,
    pub summary: String,
    pub air_date: String,
    pub air_weekday: i32,
    pub rating: f64,
    pub rank: i32,
    pub eps_count: i32,
}

impl BangumiSubject {
    pub fn from_value(v: &serde_json::Value) -> Option<Self> {
        let id = v.get("id")?.as_i64()?;
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let name_cn = v
            .get("name_cn")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let images = v.get("images").or_else(|| v.get("image"));
        let image = images
            .and_then(|i| i.get("common").or(i.get("large")).or(i.get("medium")))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let summary = v
            .get("summary")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let air_date = v
            .get("air_date")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let air_weekday = v.get("air_weekday").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let rating = v
            .get("rating")
            .and_then(|r| r.get("score").and_then(|s| s.as_f64()))
            .unwrap_or(0.0);
        let rank = v.get("rank").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let eps_count = v
            .get("total_episodes")
            .or(v.get("eps_count"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0) as i32;
        Some(Self {
            id,
            name,
            name_cn,
            image,
            summary,
            air_date,
            air_weekday,
            rating,
            rank,
            eps_count,
        })
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct BangumiCalendarDay {
    pub weekday: i32,
    pub weekday_cn: String,
    pub items: Vec<BangumiSubject>,
}

// ── Bangumi 详情类型 ─────────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiSubjectDetail {
    pub id: i64,
    pub name: String,
    pub name_cn: String,
    pub summary: String,
    pub date: String,
    pub image: String,
    pub rating_score: f64,
    pub rating_total: i64,
    pub rank: i64,
    pub tags: Vec<BangumiTag>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiTag {
    pub name: String,
    pub count: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiRatingDetail {
    pub score: f64,
    pub total: i64,
    pub count: [i64; 11], // index 0 unused, 1-10 for scores
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiCharacter {
    pub id: i64,
    pub name: String,
    pub name_cn: String,
    pub image: String,
    pub actors: Vec<BangumiActor>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiActor {
    pub id: i64,
    pub name: String,
    pub name_cn: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiPerson {
    pub id: i64,
    pub name: String,
    pub name_cn: String,
    pub image: String,
    pub jobs: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiComment {
    pub user: String,
    pub avatar: String,
    pub rate: i64,
    pub comment: String,
    pub date: String,
}

fn bangumi_client() -> reqwest::Client {
    static CLIENT: crate::http_client::ProxyAwareClient =
        crate::http_client::ProxyAwareClient::new(|| {
            crate::http_client::apply_global_proxy(
                reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(15))
                    .user_agent(crate::http_client::app_user_agent_with_context("github")),
            )
            .build()
            .unwrap_or_default()
        });
    CLIENT.get()
}

pub async fn fetch_bangumi_calendar() -> Result<Vec<BangumiCalendarDay>, String> {
    let url = format!("{}/calendar", BANGUMI_API);
    let resp = bangumi_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Bangumi 请求失败: {}", e))?
        .error_for_status()
        .map_err(|e| {
            format!(
                "Bangumi HTTP status {}",
                e.status().map(|s| s.as_u16()).unwrap_or(0)
            )
        })?;
    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Bangumi 响应解析失败: {}", e))?;

    let weekday_names = [
        "",
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
        "星期日",
    ];
    let arr = data.as_array().ok_or("Bangumi calendar 格式错误")?;

    let mut days = Vec::new();
    for entry in arr {
        let weekday_id = entry
            .get("weekday")
            .and_then(|w| w.get("id"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0) as i32;
        let items_arr = entry.get("items").and_then(|x| x.as_array());
        let items: Vec<BangumiSubject> = items_arr
            .map(|arr| arr.iter().filter_map(BangumiSubject::from_value).collect())
            .unwrap_or_default();
        let cn = weekday_names
            .get(weekday_id as usize)
            .unwrap_or(&"")
            .to_string();
        days.push(BangumiCalendarDay {
            weekday: weekday_id,
            weekday_cn: cn,
            items,
        });
    }
    Ok(days)
}

pub async fn search_bangumi(
    keyword: &str,
    offset: u32,
    sort: &str,
    air_date_gte: &str,
    air_date_lte: &str,
) -> Result<(Vec<BangumiSubject>, i64), String> {
    let url = format!(
        "{}/v0/search/subjects?limit=25&offset={}",
        BANGUMI_API, offset
    );
    let mut filter = serde_json::json!({ "type": [2] });
    let mut date_conditions: Vec<String> = Vec::new();
    if !air_date_gte.is_empty() {
        date_conditions.push(format!(">={}", air_date_gte));
    }
    if !air_date_lte.is_empty() {
        date_conditions.push(format!("<={}", air_date_lte));
    }
    if !date_conditions.is_empty() {
        filter["air_date"] = serde_json::json!(date_conditions);
    }
    let mut body = serde_json::json!({
        "keyword": keyword,
        "filter": filter,
    });
    if !sort.is_empty() {
        body["sort"] = serde_json::Value::String(sort.to_string());
    }
    let resp = bangumi_client()
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Bangumi 搜索失败: {}", e))?
        .error_for_status()
        .map_err(|e| {
            format!(
                "Bangumi search HTTP status {}",
                e.status().map(|s| s.as_u16()).unwrap_or(0)
            )
        })?;
    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Bangumi 响应解析失败: {}", e))?;
    let total = data.get("total").and_then(|x| x.as_i64()).unwrap_or(0);
    let items: Vec<BangumiSubject> = data
        .get("data")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().filter_map(BangumiSubject::from_value).collect())
        .unwrap_or_default();
    Ok((items, total))
}

// ── Bangumi 详情 API ────────────────────────────────────────────────────

pub async fn fetch_bangumi_subject_detail(subject_id: i64) -> Result<BangumiSubjectDetail, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("https://api.bgm.tv/v0/subjects/{}", subject_id);
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let tags: Vec<BangumiTag> = v
        .get("tags")
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    Some(BangumiTag {
                        name: t.get("name")?.as_str()?.to_string(),
                        count: t.get("count")?.as_i64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(BangumiSubjectDetail {
        id: v.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        name_cn: v
            .get("name_cn")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        summary: v
            .get("summary")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        date: v
            .get("date")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        image: v
            .get("images")
            .and_then(|i| i.get("large"))
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        rating_score: v
            .get("rating")
            .and_then(|r| r.get("score"))
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0),
        rating_total: v
            .get("rating")
            .and_then(|r| r.get("total"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        rank: v.get("rank").and_then(|x| x.as_i64()).unwrap_or(0),
        tags,
    })
}

pub async fn fetch_bangumi_rating_detail(subject_id: i64) -> Result<BangumiRatingDetail, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    // Bangumi 没有独立的 /rating 端点：评分在主体 /v0/subjects/{id} 的 rating 字段里，
    // 且 count 是 {"1":n,…,"10":n} 对象（不是数组）。之前请求 /rating 拿到 404 错误 JSON
    // 被当成空评分解析 → 评分透视全为 0。
    let url = format!("https://api.bgm.tv/v0/subjects/{}", subject_id);
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let rating = v.get("rating");
    let mut count = [0i64; 11];
    if let Some(c) = rating.and_then(|r| r.get("count")) {
        if let Some(obj) = c.as_object() {
            // {"1": n, ... "10": n}
            for (k, val) in obj {
                if let Ok(i) = k.parse::<usize>() {
                    if i < 11 {
                        count[i] = val.as_i64().unwrap_or(0);
                    }
                }
            }
        } else if let Some(arr) = c.as_array() {
            for (i, val) in arr.iter().enumerate() {
                if i < 11 {
                    count[i] = val.as_i64().unwrap_or(0);
                }
            }
        }
    }
    Ok(BangumiRatingDetail {
        score: rating
            .and_then(|r| r.get("score"))
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0),
        total: rating
            .and_then(|r| r.get("total"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        count,
    })
}

pub async fn fetch_bangumi_characters(subject_id: i64) -> Result<Vec<BangumiCharacter>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("https://api.bgm.tv/v0/subjects/{}/characters", subject_id);
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let arr: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = arr.as_array().cloned().unwrap_or_default();
    Ok(items
        .iter()
        .map(|c| BangumiCharacter {
            id: c.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
            name: c
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            name_cn: c
                .get("name_cn")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            image: c
                .get("images")
                .and_then(|i| i.get("large"))
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            actors: c
                .get("actors")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|a| BangumiActor {
                            id: a.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
                            name: a
                                .get("name")
                                .and_then(|x| x.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            name_cn: a
                                .get("name_cn")
                                .and_then(|x| x.as_str())
                                .unwrap_or_default()
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect())
}

pub async fn fetch_bangumi_persons(subject_id: i64) -> Result<Vec<BangumiPerson>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("https://api.bgm.tv/v0/subjects/{}/persons", subject_id);
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let arr: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = arr.as_array().cloned().unwrap_or_default();
    Ok(items
        .iter()
        .map(|p| BangumiPerson {
            id: p.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
            name: p
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            name_cn: p
                .get("name_cn")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            image: p
                .get("images")
                .and_then(|i| i.get("large"))
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            jobs: p
                .get("jobs")
                .and_then(|j| j.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|j| j.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect())
}

pub async fn fetch_bangumi_comments(
    subject_id: i64,
    offset: u32,
) -> Result<Vec<BangumiComment>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    // 旧的 /v0/subjects/{id}/comments 端点已返回 404（被当成空数组解析 → 吐槽永远为空）。
    // 改用 next.bgm.tv 的 p1 API（与章节评论同源）。返回 { "data": [...], "total": n }，
    // 其中 user.avatar 是对象（small/medium/large），日期为 updatedAt 时间戳。
    let url = format!(
        "https://next.bgm.tv/p1/subjects/{}/comments?offset={}&limit=20",
        subject_id, offset
    );
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = v
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .map(|c| BangumiComment {
            user: c
                .get("user")
                .and_then(|u| u.get("nickname"))
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            avatar: c
                .get("user")
                .and_then(|u| u.get("avatar"))
                .and_then(|a| {
                    a.get("large")
                        .or_else(|| a.get("medium"))
                        .or_else(|| a.get("small"))
                })
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            rate: c.get("rate").and_then(|x| x.as_i64()).unwrap_or(0),
            comment: c
                .get("comment")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            date: c
                .get("updatedAt")
                .and_then(|x| x.as_i64())
                .map(|ts| {
                    chrono::DateTime::from_timestamp(ts, 0)
                        .map(|dt| dt.format("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                })
                .unwrap_or_default(),
        })
        .collect())
}

// ── Bangumi Collection Sync ──────────────────────────────────────────────
// Local collect_type: 1=在看 2=想看 3=搁置 4=看过 5=抛弃
// Bangumi type:       1=想看 2=看过 3=在看 4=搁置 5=抛弃
// Mapping local→bangumi: 1→3, 2→1, 3→4, 4→2, 5→5
// Mapping bangumi→local: 1→2, 2→4, 3→1, 4→3, 5→5

pub fn local_to_bangumi_type(local_type: u8) -> Option<u8> {
    match local_type {
        1 => Some(3), // 在看 → watching
        2 => Some(1), // 想看 → planToWatch
        3 => Some(4), // 搁置 → onHold
        4 => Some(2), // 看过 → watched
        5 => Some(5), // 抛弃 → abandoned
        _ => None,
    }
}

pub fn bangumi_to_local_type(bangumi_type: u8) -> Option<u8> {
    match bangumi_type {
        1 => Some(2), // planToWatch → 想看
        2 => Some(4), // watched → 看过
        3 => Some(1), // watching → 在看
        4 => Some(3), // onHold → 搁置
        5 => Some(5), // abandoned → 抛弃
        _ => None,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BangumiCollectionEntry {
    pub subject_id: i64,
    pub subject_name: String,
    pub subject_name_cn: String,
    pub subject_image: String,
    pub collection_type: u8,
    pub updated_at: String,
}

/// GET https://api.bgm.tv/v0/me — get username from token
pub async fn bangumi_get_username(token: &str) -> Result<String, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(crate::http_client::app_user_agent()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("{}/v0/me", BANGUMI_API);
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", token))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("网络错误: {}", e))?;
    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err("Token 未授权，请检查你的 Bangumi Access Token".into());
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    v.get("username")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "无法获取用户名".into())
}

/// GET /v0/users/{username}/collections — get user's collection list (single page)
pub async fn bangumi_get_collection(
    username: &str,
    collection_type: u8,
    token: &str,
    offset: u32,
    limit: u32,
) -> Result<(Vec<BangumiCollectionEntry>, i64), String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(crate::http_client::app_user_agent()),
    )
    .build()
    .unwrap_or_default();
    let url = format!(
        "{}/v0/users/{}/collections?type={}&limit={}&offset={}",
        BANGUMI_API, username, collection_type, limit, offset
    );
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", token))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("网络错误: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("获取收藏失败: HTTP {}", resp.status()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let total = v.get("total").and_then(|x| x.as_i64()).unwrap_or(0);
    let data = v
        .get("data")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let mut entries = Vec::new();
    for item in &data {
        let subject = match item.get("subject") {
            Some(s) => s,
            None => continue,
        };
        let entry = BangumiCollectionEntry {
            subject_id: subject.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
            subject_name: subject
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            subject_name_cn: subject
                .get("name_cn")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            subject_image: subject
                .get("images")
                .and_then(|i| i.get("common").or(i.get("large")).or(i.get("medium")))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            collection_type: bangumi_to_local_type(
                item.get("type").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            )
            .unwrap_or(0),
            updated_at: item
                .get("updated_at")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
        };
        entries.push(entry);
    }
    Ok((entries, total))
}

/// GET /v0/users/{username}/collections — fetch ALL pages for a given type
pub async fn bangumi_get_all_collections(
    username: &str,
    collection_type: u8,
    token: &str,
) -> Result<Vec<BangumiCollectionEntry>, String> {
    let page_size: u32 = 100;
    let mut offset: u32 = 0;
    let mut all = Vec::new();
    loop {
        let (items, total) =
            bangumi_get_collection(username, collection_type, token, offset, page_size).await?;
        let is_empty = items.is_empty();
        all.extend(items);
        if is_empty || (total > 0 && offset as i64 + page_size as i64 >= total) {
            break;
        }
        offset += page_size;
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    Ok(all)
}

/// POST /v0/users/-/collections/{subject_id} — update collection type
pub async fn bangumi_update_collection(
    subject_id: i64,
    collection_type: u8,
    token: &str,
) -> Result<bool, String> {
    let bangumi_type = match local_to_bangumi_type(collection_type) {
        Some(t) => t,
        None => return Err(format!("无效的收藏类型: {}", collection_type)),
    };
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(crate::http_client::app_user_agent()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("{}/v0/users/-/collections/{}", BANGUMI_API, subject_id);
    let body = serde_json::json!({ "type": bangumi_type });
    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("网络错误: {}", e))?;
    match resp.status().as_u16() {
        200..=299 => Ok(true),
        400 => Err("验证错误".into()),
        401 => Err("未经授权，请检查 Token".into()),
        404 => Err("条目不存在".into()),
        code => Err(format!("HTTP {}", code)),
    }
}

// ── Bangumi Episodes ──────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiEpisodeInfo {
    pub id: i32,
    pub name: String,
    pub name_cn: String,
    pub sort: i32,
    pub airdate: String,
    pub duration: String,
    pub desc: String,
    pub comment_count: i32,
}

pub async fn fetch_bangumi_episodes_list(
    subject_id: i64,
    offset: u32,
    limit: u32,
) -> Result<Vec<BangumiEpisodeInfo>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(crate::http_client::app_user_agent()),
    )
    .build()
    .unwrap_or_default();
    let url = format!(
        "https://api.bgm.tv/v0/subjects/{}/eps?offset={}&limit={}",
        subject_id, offset, limit
    );
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let arr: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = arr.as_array().cloned().unwrap_or_default();
    Ok(items
        .iter()
        .map(|ep| BangumiEpisodeInfo {
            id: ep.get("id").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
            name: ep
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            name_cn: ep
                .get("name_cn")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            sort: ep.get("sort").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
            airdate: ep
                .get("airdate")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            duration: ep
                .get("duration")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            desc: ep
                .get("desc")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            comment_count: ep.get("comment").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
        })
        .collect())
}

// ── trace.moe 图片搜番 ─────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug, Default)]
pub struct TraceMoeResult {
    pub anilist_id: u32,
    pub filename: String,
    pub episode: String,
    pub from: f64,
    pub to: f64,
    pub similarity: f64,
    pub video: String,
    pub image: String,
    pub title_native: String,
    pub title_chinese: String,
    pub title_english: String,
}

pub async fn trace_moe_search(image_url: &str) -> Result<Vec<TraceMoeResult>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    let url = format!(
        "https://api.trace.moe/search?url={}",
        urlencoding::encode(image_url)
    );
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("trace.moe 请求失败: {}", e))?;
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("trace.moe 响应解析失败: {}", e))?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        if !err.is_empty() {
            return Err(format!("trace.moe 错误: {}", err));
        }
    }
    let results = v
        .get("result")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(results
        .iter()
        .map(|r| {
            let ep_raw = r.get("episode");
            let episode = match ep_raw {
                Some(serde_json::Value::Number(n)) => n.to_string(),
                Some(serde_json::Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|x| x.as_i64())
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join("-"),
                Some(serde_json::Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            TraceMoeResult {
                anilist_id: r.get("anilist").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                filename: r
                    .get("filename")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string(),
                episode,
                from: r.get("from").and_then(|x| x.as_f64()).unwrap_or(0.0),
                to: r.get("to").and_then(|x| x.as_f64()).unwrap_or(0.0),
                similarity: r.get("similarity").and_then(|x| x.as_f64()).unwrap_or(0.0),
                video: r
                    .get("video")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string(),
                image: r
                    .get("image")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string(),
                title_native: String::new(),
                title_chinese: String::new(),
                title_english: String::new(),
            }
        })
        .collect())
}

// ── Bangumi 章节评论 ────────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug, Default)]
pub struct BangumiEpisodeComment {
    pub user: String,
    pub avatar: String,
    pub comment: String,
    pub date: String,
}

pub async fn fetch_bangumi_episode_comments(
    episode_id: i64,
) -> Result<Vec<BangumiEpisodeComment>, String> {
    let client = crate::http_client::apply_global_proxy(
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent(random_ua()),
    )
    .build()
    .unwrap_or_default();
    let url = format!("https://next.bgm.tv/p1/episodes/{}/comments", episode_id);
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Bangumi 章节评论请求失败: {}", e))?;
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Bangumi 章节评论解析失败: {}", e))?;
    let arr = v.as_array().cloned().unwrap_or_default();
    let mut comments = Vec::new();
    for item in &arr {
        // Top-level comment
        let user = item
            .get("user")
            .and_then(|u| u.get("nickname"))
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string();
        let avatar = item
            .get("user")
            .and_then(|u| u.get("avatar"))
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string();
        let content = item
            .get("content")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string();
        let date = item
            .get("createdAt")
            .and_then(|x| x.as_i64())
            .map(|ts| {
                chrono::DateTime::from_timestamp(ts, 0)
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        if !content.is_empty() {
            comments.push(BangumiEpisodeComment {
                user,
                avatar,
                comment: content,
                date,
            });
        }
        // Replies
        if let Some(replies) = item.get("replies").and_then(|x| x.as_array()) {
            for reply in replies {
                let r_user = reply
                    .get("user")
                    .and_then(|u| u.get("nickname"))
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string();
                let r_avatar = reply
                    .get("user")
                    .and_then(|u| u.get("avatar"))
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string();
                let r_content = reply
                    .get("content")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string();
                let r_date = reply
                    .get("createdAt")
                    .and_then(|x| x.as_i64())
                    .map(|ts| {
                        chrono::DateTime::from_timestamp(ts, 0)
                            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();
                if !r_content.is_empty() {
                    comments.push(BangumiEpisodeComment {
                        user: r_user,
                        avatar: r_avatar,
                        comment: r_content,
                        date: r_date,
                    });
                }
            }
        }
    }
    Ok(comments)
}

// ── DanDanPlay 弹幕 API ─────────────────────────────────────────────────

const DANDAN_API: &str = "https://api.dandanplay.net";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DanmakuComment {
    pub time: f64,
    pub mode: u8,
    pub color: u32,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DanmakuEpisode {
    pub episode_id: u32,
    pub episode_title: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DanmakuAnime {
    pub anime_id: u32,
    pub anime_title: String,
    pub episodes: Vec<DanmakuEpisode>,
}

fn dandan_client() -> reqwest::Client {
    crate::http_client::build_reqwest_client(
        12,
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36",
    )
}

pub async fn danmaku_search(keyword: &str) -> Result<Vec<DanmakuAnime>, String> {
    let url = format!("{}/api/v2/search/anime", DANDAN_API);
    let client = dandan_client();
    let resp = client
        .get(&url)
        .query(&[("keyword", keyword)])
        .send()
        .await
        .map_err(|e| format!("DanDanPlay 搜索失败: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("DanDanPlay HTTP {}", resp.status()));
    }

    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;

    if body.get("errorCode").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = body
            .get("errorMessage")
            .and_then(|v| v.as_str())
            .unwrap_or("未知错误");
        return Err(format!("DanDanPlay: {}", msg));
    }

    let animes_raw = body
        .get("animes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut animes = Vec::new();

    for a in &animes_raw {
        let anime_id = a.get("animeId").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let anime_title = a
            .get("animeTitle")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let eps_raw = a
            .get("episodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let episodes: Vec<DanmakuEpisode> = eps_raw
            .iter()
            .filter_map(|ep| {
                Some(DanmakuEpisode {
                    episode_id: ep.get("episodeId")?.as_u64()? as u32,
                    episode_title: ep.get("episodeTitle")?.as_str()?.to_string(),
                })
            })
            .collect();

        animes.push(DanmakuAnime {
            anime_id,
            anime_title,
            episodes,
        });
    }

    Ok(animes)
}

pub async fn danmaku_get_episodes(anime_id: u32) -> Result<Vec<DanmakuEpisode>, String> {
    let url = format!("{}/api/v2/bangumi/{}", DANDAN_API, anime_id);
    let client = dandan_client();
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("DanDanPlay 获取分集失败: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("DanDanPlay HTTP {}", resp.status()));
    }

    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;

    if body.get("errorCode").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = body
            .get("errorMessage")
            .and_then(|v| v.as_str())
            .unwrap_or("未知错误");
        return Err(format!("DanDanPlay: {}", msg));
    }

    let bangumi = body.get("bangumi").ok_or("缺少 bangumi 字段")?;
    let eps_raw = bangumi
        .get("episodes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let episodes: Vec<DanmakuEpisode> = eps_raw
        .iter()
        .filter_map(|ep| {
            Some(DanmakuEpisode {
                episode_id: ep.get("episodeId")?.as_u64()? as u32,
                episode_title: ep.get("episodeTitle")?.as_str()?.to_string(),
            })
        })
        .collect();

    Ok(episodes)
}

pub async fn danmaku_get_comments(episode_id: u32) -> Result<Vec<DanmakuComment>, String> {
    let url = format!("{}/api/v2/comment/{}", DANDAN_API, episode_id);
    let client = dandan_client();
    let resp = client
        .get(&url)
        .query(&[("withRelated", "true")])
        .send()
        .await
        .map_err(|e| format!("DanDanPlay 获取弹幕失败: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("DanDanPlay HTTP {}", resp.status()));
    }

    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;

    if body.get("errorCode").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = body
            .get("errorMessage")
            .and_then(|v| v.as_str())
            .unwrap_or("未知错误");
        return Err(format!("DanDanPlay: {}", msg));
    }

    let comments_raw = body
        .get("comments")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut comments = Vec::new();

    for c in &comments_raw {
        let p = c.get("p").and_then(|v| v.as_str()).unwrap_or("");
        let m = c.get("m").and_then(|v| v.as_str()).unwrap_or("");

        let parts: Vec<&str> = p.split(',').collect();
        if parts.len() < 3 {
            continue;
        }

        let time = parts[0].parse::<f64>().unwrap_or(0.0);
        let mode = parts[1].parse::<u8>().unwrap_or(1);
        let color = parts[2].parse::<u32>().unwrap_or(0xFFFFFF);

        comments.push(DanmakuComment {
            time,
            mode,
            color,
            text: m.to_string(),
        });
    }

    Ok(comments)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 内置源清单（2026-08-05 KazumiRules 实测筛选）───────────────────

    #[test]
    fn builtin_rules_are_complete_and_valid() {
        let rules = builtin_anime_rules();
        assert_eq!(rules.len(), 6, "内置番剧源应为 6 个（实测筛选）");
        for r in &rules {
            assert!(!r.name.is_empty());
            assert!(!r.base_url.is_empty());
            let has_xpath_search = !r.search_url.is_empty()
                && !r.search_list.is_empty()
                && !r.search_name.is_empty()
                && !r.search_result.is_empty();
            let has_api_search =
                r.search_mode.eq_ignore_ascii_case("api") && r.search_api_config.is_some();
            assert!(
                has_xpath_search || has_api_search,
                "内置源 {} 缺少搜索配置",
                r.name
            );
            let has_xpath_chapter = !r.chapter_roads.is_empty() && !r.chapter_result.is_empty();
            let has_api_chapter =
                r.chapter_mode.eq_ignore_ascii_case("api") && r.chapter_api_config.is_some();
            assert!(
                has_xpath_chapter || has_api_chapter,
                "内置源 {} 缺少章节配置",
                r.name
            );
            assert!(r.base_url.starts_with("http"), "baseURL 必须是 http(s)");
        }
        // BUILTIN_RULE_NAMES 与解析出的规则一一对应
        assert_eq!(BUILTIN_RULE_NAMES.len(), rules.len());
        for name in BUILTIN_RULE_NAMES {
            assert!(rules.iter().any(|r| r.name == name), "缺少内置源 {name}");
        }
    }

    #[test]
    fn merge_with_builtin_keeps_builtins_and_respects_overrides() {
        // 用户推空列表 → 内置源仍在
        let merged = merge_with_builtin(Vec::new());
        assert_eq!(merged.len(), 6);
        // 用户推自己的规则 → 内置源补回
        let custom = AnimeRule {
            api: "1".into(),
            r#type: "anime".into(),
            name: "我的源".into(),
            version: "1.0".into(),
            muli_sources: true,
            use_webview: false,
            use_native_player: true,
            use_post: false,
            use_legacy_parser: false,
            ad_blocker: false,
            user_agent: String::new(),
            base_url: "https://example.com".into(),
            search_url: "/search?wd=@keyword".into(),
            search_list: "//div".into(),
            search_name: "//a".into(),
            search_result: "//a".into(),
            chapter_roads: "//div".into(),
            chapter_result: "//a".into(),
            referer: String::new(),
            search_mode: String::new(),
            chapter_mode: String::new(),
            search_api_config: None,
            chapter_api_config: None,
            anti_crawler_config: AntiCrawlerConfig::default(),
        };
        let merged = merge_with_builtin(vec![custom.clone()]);
        assert_eq!(merged.len(), 7);
        assert!(merged.iter().any(|r| r.name == "我的源"));
        assert!(merged.iter().any(|r| r.name == "cyfz"));
        // 同名覆盖：用户自定义的 cyfz 优先
        let mut override_cyfz = custom.clone();
        override_cyfz.name = "cyfz".into();
        override_cyfz.base_url = "https://override.example.com".into();
        let merged = merge_with_builtin(vec![override_cyfz.clone()]);
        assert_eq!(merged.len(), 6);
        let cyfz = merged.iter().find(|r| r.name == "cyfz").unwrap();
        assert_eq!(cyfz.base_url, "https://override.example.com");
    }

    #[test]
    fn builtin_name_protection() {
        assert!(is_builtin_rule("cyfz"));
        assert!(is_builtin_rule("MXdm"));
        assert!(!is_builtin_rule("我的自定义源"));
        assert!(!is_builtin_rule("CYFZ")); // 大小写敏感
    }

    #[test]
    fn xpath_to_css_handles_index_predicates() {
        // Kazumi 社区规则常见的绝对路径位置谓词 → :nth-of-type（XPath div[2] 语义 =
        // 同类型第 2 个，等价 CSS :nth-of-type(2)，不等价 :nth-child(2)）
        assert_eq!(
            xpath_to_css("//div[2]/div/section/div/div/div/div"),
            "div:nth-of-type(2) div section div div div div"
        );
        assert_eq!(
            xpath_to_css("//div/div[2]/h5/a"),
            "div div:nth-of-type(2) h5 a"
        );
        assert_eq!(
            xpath_to_css("//div[3]/div[2]/a[1]"),
            "div:nth-of-type(3) div:nth-of-type(2) a:nth-of-type(1)"
        );
        // 原有 class/id/contains 模式不受影响
        assert_eq!(
            xpath_to_css("//div[@class='public-list-box search-box flex rel']"),
            "div.public-list-box.search-box.flex.rel"
        );
        assert_eq!(
            xpath_to_css("//ul[@class='anthology-list-play size']"),
            "ul.anthology-list-play.size"
        );
        // text()/@attr 段跳过
        assert_eq!(xpath_to_css("//div[2]/text()"), "div:nth-of-type(2)");
    }

    fn base_rule() -> AnimeRule {
        AnimeRule {
            api: String::new(),
            r#type: "anime".into(),
            name: "fixture".into(),
            version: String::new(),
            muli_sources: true,
            use_webview: false,
            use_native_player: true,
            use_post: false,
            use_legacy_parser: false,
            ad_blocker: false,
            user_agent: String::new(),
            base_url: "https://example.com/root".into(),
            search_url: "/search?wd=@keyword".into(),
            search_list: "//div".into(),
            search_name: ".//a".into(),
            search_result: ".//a".into(),
            chapter_roads: "//div".into(),
            chapter_result: ".//a".into(),
            referer: String::new(),
            search_mode: String::new(),
            chapter_mode: String::new(),
            search_api_config: None,
            chapter_api_config: None,
            anti_crawler_config: AntiCrawlerConfig::default(),
        }
    }

    #[test]
    fn kazumi_rule_accepts_numeric_api_and_anti_crawler_config() {
        let rule: AnimeRule = serde_json::from_value(serde_json::json!({
            "api": 13,
            "name": "fixture",
            "baseUrl": "https://example.com",
            "searchUrl": "/search?wd=@keyword",
            "searchList": "//div[@class='item']",
            "searchName": ".//a",
            "searchResult": ".//a",
            "chapterRoads": "//div[@class='road']",
            "chapterResult": ".//a",
            "antiCrawlerConfig": {
                "enabled": true,
                "captchaType": 2,
                "captchaButton": "//button[@id='verify']",
                "captchaDetectType": 2,
                "captchaDetectValue": "验证"
            }
        }))
        .expect("rule should deserialize");

        assert_eq!(rule.api, "13");
        assert!(!rule.use_webview);
        assert!(rule.use_native_player);
        assert!(rule.anti_crawler_config.enabled);
        assert_eq!(rule.anti_crawler_config.captcha_type, "2");
    }

    #[test]
    fn legacy_search_parser_supports_kazumi_xpath_predicates() {
        let rule: AnimeRule = serde_json::from_value(serde_json::json!({
            "name": "xpath-search-fixture",
            "baseUrl": "https://example.com",
            "searchUrl": "/search?wd=@keyword",
            "searchList": "//*[contains(@class,'hl-item-content')][not(contains(@class,'is-ad'))]/*[contains(@class,'hl-item-title')]",
            "searchName": "./a",
            "searchResult": "./a",
            "chapterRoads": "//div[@class='road']",
            "chapterResult": ".//a"
        }))
        .unwrap();
        let html = r#"
          <section class="hl-list-wrap">
            <div class="hl-item-content is-ad"><div class="hl-item-title"><a href="/ad">推广</a></div></div>
            <div class="hl-item-content"><div class="hl-item-title"><a href="/v/1">转生就是剑 第二季</a></div></div>
            <div class="hl-item-content"><div class="hl-item-title"><a href="/v/2">另一部番</a></div></div>
          </section>"#;
        let items = parse_search_html(&rule, html).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "转生就是剑 第二季");
        assert_eq!(items[0].url, "/v/1");
        assert_eq!(items[1].url, "/v/2");
    }

    #[test]
    fn legacy_road_parser_supports_kazumi_xpath_axes_and_union() {
        let rule: AnimeRule = serde_json::from_value(serde_json::json!({
            "name": "xpath-road-fixture",
            "baseUrl": "https://example.com",
            "searchUrl": "/search?wd=@keyword",
            "searchList": "//div",
            "searchName": ".//a",
            "searchResult": ".//a",
            "chapterRoads": "//div[starts-with(@id,'playlist')][contains(@class,'lists-box')]",
            "chapterResult": "//a[starts-with(@href,'/play/')] | //span[@class='ep']"
        }))
        .unwrap();
        let html = r#"
          <div id="playlist1" class="lists-box">
            <a href="/play/1"> 第一话 </a>
            <a href="/play/2"><span class="ep"> 第二 话 </span></a>
            <button class="copy">复制</button>
          </div>
          <div id="unrelated" class="lists-box"><a href="/play/other">其他</a></div>"#;
        let roads = parse_roads_html(&rule, html).unwrap();
        assert_eq!(roads.len(), 1);
        assert_eq!(roads[0].name, "播放线路1");
        assert_eq!(roads[0].episodes.len(), 2);
        assert_eq!(roads[0].episodes[0].name, "第一话");
        assert_eq!(roads[0].episodes[0].url, "/play/1");
        assert_eq!(roads[0].episodes[1].name, "第二 话");
    }

    #[test]
    fn legacy_road_parser_uses_fallback_name_and_reports_bad_xpath() {
        let mut rule = base_rule();
        rule.chapter_roads = "//div[@class='road']".into();
        rule.chapter_result = ".//a".into();
        let roads = parse_roads_html(
            &rule,
            r#"<div class="road"><a href="/1"> </a><a href="">空链接</a></div>"#,
        )
        .unwrap();
        assert_eq!(roads[0].episodes.len(), 1);
        assert_eq!(roads[0].episodes[0].name, "第1集");

        rule.search_list = "//div[contains(@class,'item')".into();
        let error = parse_search_html(&rule, "<div class='item'></div>").unwrap_err();
        assert!(error.contains("searchList"), "unexpected error: {error}");
    }

    #[tokio::test]
    async fn empty_search_url_returns_unsupported_without_network() {
        let mut rule = base_rule();
        rule.search_url = "   ".into();
        let err = search_anime(&rule, "test").await.unwrap_err();
        assert!(
            err.starts_with("UNSUPPORTED_SEARCH:"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn legacy_parsers_preserve_spaces_and_support_attr_and_data_href() {
        let mut rule = base_rule();
        rule.search_list = "//div[@class='card']".into();
        rule.search_name = "./a/@title".into();
        rule.search_result = "./a/@href".into();
        let items = parse_search_html(
            &rule,
            r#"<div class="card"><a href="/v/1" title="  My  Anime  ">忽略</a></div>"#,
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "My Anime");
        assert_eq!(items[0].url, "/v/1");

        rule.search_result = "./button".into();
        let items = parse_search_html(
            &rule,
            r#"<div class="card"><a title="Data Link">x</a><button data-href="/v/2">Go</button></div>"#,
        )
        .unwrap();
        assert_eq!(items[0].url, "/v/2");

        rule.chapter_roads = "//div[@class='road']".into();
        rule.chapter_result = ".//a".into();
        let roads = parse_roads_html(
            &rule,
            r#"<div class="road"><a href="/e/1">  Episode  01  </a></div>"#,
        )
        .unwrap();
        assert_eq!(roads[0].episodes[0].name, "Episode 01");
    }

    #[test]
    fn effective_referer_prefers_configured_rule_referer() {
        let mut rule = base_rule();
        rule.base_url = "https://example.com/root".into();
        assert_eq!(effective_referer(&rule), "https://example.com/root/");
        rule.referer = "https://ref.example.com/".into();
        assert_eq!(effective_referer(&rule), "https://ref.example.com/");
    }

    #[test]
    fn cloudflare_challenge_detected_even_without_anti_crawler_flag() {
        let html = "<html><title>Just a moment...</title><div class=\"cf-browser-verification\"></div></html>";
        assert!(is_cloudflare_challenge_page(
            reqwest::StatusCode::FORBIDDEN,
            html
        ));
        assert!(is_cloudflare_challenge_page(reqwest::StatusCode::OK, html));
        assert!(!is_cloudflare_challenge_page(
            reqwest::StatusCode::OK,
            "<html><body>正常番剧列表</body></html>"
        ));
    }

    #[tokio::test]
    async fn api_search_injects_page_template_variable() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/search"))
            .and(query_param("q", "芙莉莲"))
            .and(query_param("p", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "id": "42", "name": "葬送的芙莉莲" }]
            })))
            .mount(&server)
            .await;

        let rule: AnimeRule = serde_json::from_value(serde_json::json!({
            "api": "10",
            "name": "page-api-test",
            "baseURL": server.uri(),
            "searchMode": "api",
            "searchApiConfig": {
                "request": {
                    "method": "GET",
                    "url": format!("{}/api/search", server.uri()),
                    "query": { "q": "@keyword", "p": "@page" }
                },
                "listPath": "$.items[*]",
                "namePath": "$.name",
                "sourcePath": "$.id"
            }
        }))
        .unwrap();
        let items = search_anime(&rule, "芙莉莲").await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "葬送的芙莉莲");
        assert_eq!(items[0].url, "42");
    }

    #[test]
    fn build_full_url_handles_kazumi_url_shapes() {
        let rule = base_rule();
        assert_eq!(build_full_url(&rule, ""), "https://example.com/root");
        assert_eq!(
            build_full_url(&rule, "https://cdn.test/a.m3u8"),
            "https://cdn.test/a.m3u8"
        );
        assert_eq!(
            build_full_url(&rule, "//cdn.test/a.m3u8"),
            "https://cdn.test/a.m3u8"
        );
        assert_eq!(
            build_full_url(&rule, "/play/1"),
            "https://example.com/play/1"
        );
        assert_eq!(
            build_full_url(&rule, "play/1"),
            "https://example.com/root/play/1"
        );
    }

    #[test]
    fn api_mode_rule_parses_nested_paths_and_builds_episode_pages() {
        let rule: AnimeRule = serde_json::from_value(serde_json::json!({
            "api": "8",
            "name": "api-fixture",
            "baseURL": "https://example.com/",
            "searchURL": "",
            "searchList": "",
            "searchName": "",
            "searchResult": "",
            "chapterRoads": "",
            "chapterResult": "",
            "searchMode": "api",
            "chapterMode": "api",
            "searchApiConfig": {
                "request": { "method": "GET", "url": "https://example.com/search", "query": { "q": "@keyword", "pageSize": 5 } },
                "listPath": "$.data.videos[*]",
                "namePath": "$.name",
                "sourcePath": "$.id"
            },
            "chapterApiConfig": {
                "request": { "method": "GET", "url": "https://example.com/videos/@source" },
                "format": "nested",
                "roadsPath": "$.data.playSources[*]",
                "roadNamePath": "$.name",
                "episodesPath": "$.episodes[*]",
                "episodeNamePath": "$.name",
                "episodeUrlPath": "",
                "variables": { "slug": "$.data.slug" },
                "episodePage": { "url": "https://example.com/video/@slug/play", "query": { "source": "@roadIndex", "episode": "@episodeIndex" } }
            }
        }))
        .unwrap();
        assert_eq!(rule.search_mode, "api");
        assert_eq!(rule.chapter_mode, "api");

        let body = serde_json::json!({"data":{"videos":[{"id":7,"name":"Fixture"}]}});
        let values = select_json_path(&body, "$.data.videos[*]").unwrap();
        assert_eq!(values.len(), 1);
        assert_eq!(
            json_path_scalar(values[0], "$.name").as_deref(),
            Some("Fixture")
        );
        assert_eq!(json_path_scalar(values[0], "$.id").as_deref(), Some("7"));

        let config = rule.chapter_api_config.as_ref().unwrap();
        let variables = BTreeMap::from([(
            "slug".to_string(),
            serde_json::Value::String("fixture slug".to_string()),
        )]);
        let url = resolve_episode_url(config, &variables, "", 1, 3, &rule.base_url).unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        assert_eq!(parsed.path(), "/video/fixture%20slug/play");
        let query = parsed.query_pairs().collect::<BTreeMap<_, _>>();
        assert_eq!(query.get("source").map(|value| value.as_ref()), Some("1"));
        assert_eq!(query.get("episode").map(|value| value.as_ref()), Some("3"));
    }

    #[test]
    fn api_rule_json_paths_support_indexes_wildcards_and_quoted_keys() {
        let body = serde_json::json!({
            "data": {
                "items": [{"title": "A", "weird.key": "quoted"}, {"title": "B"}],
                "map": {"x": 1, "y": 2}
            }
        });
        let titles = select_json_path(&body, "$.data.items[*].title").unwrap();
        assert_eq!(
            titles
                .iter()
                .map(|value| json_value_text(value))
                .collect::<Vec<_>>(),
            vec!["A", "B"]
        );
        assert_eq!(
            json_path_scalar(&body, "$['data'].items[0]['weird.key']").as_deref(),
            Some("quoted")
        );
        assert_eq!(json_path_scalar(&body, "$.data.items[1].missing"), None);
        assert_eq!(select_json_path(&body, "$.data.map.*").unwrap().len(), 2);
        assert!(select_json_path(&body, "data.items").is_err());
    }

    #[test]
    fn api_rule_templates_preserve_json_types_and_encode_where_required() {
        let variables = BTreeMap::from([
            ("keyword".to_string(), serde_json::Value::from("海贼 王")),
            ("page".to_string(), serde_json::Value::from(2)),
            ("raw".to_string(), serde_json::Value::from("a/b&c")),
        ]);
        assert_eq!(
            render_rule_template("search?q=@keyword&page=@page", &variables, true).unwrap(),
            "search?q=%E6%B5%B7%E8%B4%BC%20%E7%8E%8B&page=2"
        );
        assert_eq!(
            render_rule_template("mail a@keyword and @unknown_ok", &variables, false).unwrap_err(),
            "缺少模板变量 @unknown_ok"
        );
        assert_eq!(
            render_rule_template("x=a@keyword", &variables, false).unwrap(),
            "x=a@keyword"
        );
        assert_eq!(
            render_rule_value(
                &serde_json::json!({"page": "@page", "text": "q=@raw"}),
                &variables
            )
            .unwrap(),
            serde_json::json!({"page": 2, "text": "q=a/b&c"})
        );
    }

    #[test]
    fn captcha_detection_uses_configured_text_or_selector() {
        let mut rule = base_rule();
        rule.anti_crawler_config = AntiCrawlerConfig {
            enabled: true,
            captcha_type: "1".into(),
            captcha_image: String::new(),
            captcha_input: "//input[@id='captcha']".into(),
            captcha_button: String::new(),
            captcha_detect_type: String::new(),
            captcha_detect_value: String::new(),
            captcha_script: String::new(),
        };
        assert!(is_captcha_page(
            &rule,
            "<html><input id='captcha' /></html>"
        ));

        rule.anti_crawler_config.captcha_detect_type = "2".into();
        rule.anti_crawler_config.captcha_detect_value = "请完成验证".into();
        assert!(is_captcha_page(&rule, "<html>请完成验证后继续</html>"));
    }
}
