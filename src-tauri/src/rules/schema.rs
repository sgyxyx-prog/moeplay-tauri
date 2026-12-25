//! 规则清单 schema：加载、校验与序列化（kazumi 兼容）。
//!
//! 数据结构对应 PRD §3.1 / FR-03 的内置源字段约定，对外暴露
//! camelCase JSON（前端直接消费）。kazumi 风格的字段别名通过
//! `#[serde(alias = "...")]` 兼容，不改变对外输出的字段名。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

/// 规则清单（kazumi 兼容，JSON/YAML 反序列化目标）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleManifest {
    /// 规则名，唯一标识之一
    pub name: String,
    /// 语义化版本，如 "1.2.0"
    pub version: String,
    /// 内容类型：anime | manga | novel
    #[serde(alias = "type")]
    pub content_type: ContentType,
    /// 站点根地址
    #[serde(alias = "baseURL")]
    pub base_url: String,
    /// 语言，默认 "zh-CN"
    #[serde(default)]
    pub language: String,
    /// NSFW 标记，默认 false
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub author: Option<String>,
    /// 生命周期函数 JS 源码（kazumi 风格：函数体字符串）
    /// kazumi 格式规则（search_url 等字段存在）在加载期由 [`normalize_kazumi`]
    /// 自动生成，本字段为该生成结果；两者互斥。
    #[serde(default)]
    pub search: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub chapter: String,
    #[serde(default)]
    pub parse: String,

    // ── kazumi XPath 格式字段（KazumiRules 仓库原始格式，可选）────────
    /// 搜索 URL 模板（`@keyword` 占位）
    #[serde(default, alias = "searchURL", skip_serializing_if = "Option::is_none")]
    pub search_url: Option<String>,
    #[serde(default, alias = "searchList", skip_serializing_if = "Option::is_none")]
    pub search_list: Option<String>,
    #[serde(default, alias = "searchName", skip_serializing_if = "Option::is_none")]
    pub search_name: Option<String>,
    #[serde(
        default,
        alias = "searchResult",
        skip_serializing_if = "Option::is_none"
    )]
    pub search_result: Option<String>,
    #[serde(
        default,
        alias = "chapterRoads",
        skip_serializing_if = "Option::is_none"
    )]
    pub chapter_roads: Option<String>,
    #[serde(
        default,
        alias = "chapterResult",
        skip_serializing_if = "Option::is_none"
    )]
    pub chapter_result: Option<String>,
    #[serde(default, alias = "userAgent", skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// kazumi 规则 API 版本（新版 JSON API 规则通常为 "10"），仅信息用途
    #[serde(default, alias = "api", skip_serializing_if = "Option::is_none")]
    pub kazumi_api: Option<String>,
    /// kazumi 的搜索与章节模式（`xpath` / `api`）。API 规则没有 XPath 字段，
    /// 必须保留这些配置供加载期生成 JS 适配脚本。
    #[serde(
        default,
        alias = "searchMode",
        skip_serializing_if = "String::is_empty"
    )]
    pub search_mode: String,
    #[serde(
        default,
        alias = "chapterMode",
        skip_serializing_if = "String::is_empty"
    )]
    pub chapter_mode: String,
    #[serde(
        default,
        alias = "searchApiConfig",
        skip_serializing_if = "Option::is_none"
    )]
    pub search_api_config: Option<crate::anime::SearchApiConfig>,
    #[serde(
        default,
        alias = "chapterApiConfig",
        skip_serializing_if = "Option::is_none"
    )]
    pub chapter_api_config: Option<crate::anime::ChapterApiConfig>,
    #[serde(
        default,
        alias = "muliSources",
        skip_serializing_if = "Option::is_none"
    )]
    pub muli_sources: Option<bool>,
    #[serde(default, alias = "usePost")]
    pub use_post: bool,
}

/// 内容类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    Anime,
    Manga,
    Novel,
}

/// 加载后的规则实体（含运行时状态）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedRule {
    /// 稳定 id：文件规则取文件名 stem、清单规则取内容 SHA-256（见 [`file_stem_id`]
    /// / [`stable_rule_id`]），非随机生成——重启后删除链路
    /// （`rules_remove_custom` → `custom_rules/{id}.json`）不断裂。
    pub id: String,
    pub manifest: RuleManifest,
    pub origin: RuleOrigin,
    pub status: RuleStatus,
    /// status=Invalid 时填充
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RuleLoadError>,
}

impl LoadedRule {
    /// 构造一条无效规则（用于加载/校验失败）
    pub fn invalid(
        id: String,
        manifest: RuleManifest,
        origin: RuleOrigin,
        error: RuleLoadError,
    ) -> Self {
        Self {
            id,
            manifest,
            origin,
            status: RuleStatus::Invalid,
            error: Some(error),
        }
    }
}

/// 规则来源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleOrigin {
    Builtin,
    Custom,
}

/// 规则加载状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleStatus {
    Ready,
    Invalid,
    Loading,
}

/// 规则加载错误（结构化，供前端展示字段名/行号）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleLoadError {
    pub message: String,
    /// QuickJS 解析出的错误行号
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// "schema" | "compile" | "timeout"
    pub phase: String,
}

impl RuleLoadError {
    pub fn schema(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            phase: "schema".into(),
        }
    }

    pub fn compile(message: impl Into<String>, line: Option<u32>) -> Self {
        Self {
            message: message.into(),
            line,
            phase: "compile".into(),
        }
    }

    pub fn timeout(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            phase: "timeout".into(),
        }
    }
}

/// 规则文件格式（按扩展名判定）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleFileFormat {
    Json,
    Yaml,
}

impl RuleFileFormat {
    /// 根据文件扩展名推断格式；不支持则返回 `None`。
    pub fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("json") => Some(RuleFileFormat::Json),
            Some("yaml") | Some("yml") => Some(RuleFileFormat::Yaml),
            _ => None,
        }
    }
}

impl RuleManifest {
    /// 从 JSON/YAML 文本解析规则清单。
    pub fn from_str(s: &str, format: RuleFileFormat) -> Result<Self, RuleLoadError> {
        match format {
            RuleFileFormat::Json => serde_json::from_str::<RuleManifest>(s)
                .map_err(|e| RuleLoadError::schema(format!("规则文件解析失败: {e}"))),
            RuleFileFormat::Yaml => serde_yaml::from_str::<RuleManifest>(s)
                .map_err(|e| RuleLoadError::schema(format!("规则文件解析失败: {e}"))),
        }
    }
}

/// 计算规则的稳定 id：对 manifest 的规范化 JSON 序列化取 SHA-256（hex）。
///
/// 用于无文件名可用的 [`RuleInput::Manifest`](crate::rules::engine::RuleInput::Manifest)
/// 输入（程序化/测试加载）：同一 manifest 值无论加载多少次都得到同一 id，
/// 重复加载天然 upsert。
///
/// 用「规范化序列化」而非原始文件字节：字段顺序固定（struct 声明序），同一
/// manifest 值恒等序列化，保证 id 与文件格式（JSON/YAML）、缩进无关。
pub fn stable_rule_id(manifest: &RuleManifest) -> String {
    let canonical = serde_json::to_vec(manifest).expect("RuleManifest 序列化不应失败");
    hex::encode(Sha256::digest(&canonical))
}

/// 从规则文件路径取稳定 id：文件 stem（不含扩展名）。
///
/// 自定义规则的 id 采用文件名 stem（`rules_import` 落盘为
/// `custom_rules/{stem}.json`，`rules_load_all` 以同一文件重载时 id 恒等）：
/// - 幂等：无论加载多少次、重启多少次，id 都与磁盘文件名一一对应；
/// - 删除链路不断裂：`rules_remove_custom` 按 `{rule_id}.json` 定位文件删除，
///   即使规则文件被就地编辑（内容变了、内容 hash 变了），stem 仍不变，
///   文件仍能被定位删除——若 id 每次随机生成或随内容变化，重启后 id 与文件名
///   对不上，`file.exists()` 静默跳过，文件残留，规则下轮启动「复活」。
pub fn file_stem_id(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| "rule".to_string())
}

/// kazumi 适配层 JS 源码（mini-XPath + 通用播放页解析），内嵌进每条
/// kazumi 格式规则的生成脚本。文件与 `scripts/kazumi-adapter.js` 同步维护。
pub(crate) const KAZUMI_ADAPTER_JS: &str = include_str!("kazumi_adapter.js");

/// kazumi XPath 格式规则 → 标准四函数脚本的加载期包装。
///
/// 检测到 `search_url` 等 kazumi 字段时，用内嵌适配层（[`KAZUMI_ADAPTER_JS`]）
/// 生成 search/detail/chapter/parse 四个完整函数体并写回 manifest。
/// 之后 `validate_manifest` / `compile_manifest` / 执行路径完全复用 JS 规则流程。
pub fn normalize_kazumi(m: &mut RuleManifest) -> Result<(), RuleLoadError> {
    let is_kazumi = m.search_url.is_some()
        || m.search_list.is_some()
        || m.chapter_roads.is_some()
        || m.kazumi_api.is_some()
        || !m.search_mode.trim().is_empty()
        || !m.chapter_mode.trim().is_empty()
        || m.search_api_config.is_some()
        || m.chapter_api_config.is_some();
    if !is_kazumi {
        return Ok(());
    }

    let nonempty = |value: &Option<String>| value.as_deref().is_some_and(|v| !v.trim().is_empty());
    let search_xpath_complete = nonempty(&m.search_url)
        && nonempty(&m.search_list)
        && nonempty(&m.search_name)
        && nonempty(&m.search_result);
    let chapter_xpath_complete = nonempty(&m.chapter_roads) && nonempty(&m.chapter_result);

    // Kazumi 9/10 的规则可以搜索走 API、章节走 XPath（或反过来），也可以
    // 两者都走 API。模式字段缺省时仅在对应 XPath 字段不完整且存在 API 配置
    // 的情况下推断为 API，以兼容旧版没有 searchMode 的规则。
    let search_mode = m.search_mode.trim();
    let search_api = !search_mode.eq_ignore_ascii_case("xpath")
        && (search_mode.eq_ignore_ascii_case("api")
            || (m.search_api_config.is_some()
                && (search_mode.is_empty() || !search_xpath_complete)));
    let chapter_mode = m.chapter_mode.trim();
    let chapter_api = !chapter_mode.eq_ignore_ascii_case("xpath")
        && (chapter_mode.eq_ignore_ascii_case("api")
            || (m.chapter_api_config.is_some()
                && (chapter_mode.is_empty() || !chapter_xpath_complete)));

    let mut missing: Vec<&str> = Vec::new();
    if search_api {
        if m.search_api_config.is_none() {
            missing.push("searchApiConfig");
        }
    } else {
        for (key, value) in [
            ("searchURL", &m.search_url),
            ("searchList", &m.search_list),
            ("searchName", &m.search_name),
            ("searchResult", &m.search_result),
        ] {
            if !nonempty(value) {
                missing.push(key);
            }
        }
    }
    if chapter_api {
        if m.chapter_api_config.is_none() {
            missing.push("chapterApiConfig");
        }
    } else {
        for (key, value) in [
            ("chapterRoads", &m.chapter_roads),
            ("chapterResult", &m.chapter_result),
        ] {
            if !nonempty(value) {
                missing.push(key);
            }
        }
    }
    if !missing.is_empty() {
        return Err(RuleLoadError::schema(format!(
            "kazumi 格式规则缺少字段: {}",
            missing.join(", ")
        )));
    }
    if search_api {
        validate_kazumi_search_api_config(
            m.search_api_config
                .as_ref()
                .expect("searchApiConfig 已在上方检查"),
        )?;
    }
    if chapter_api {
        validate_kazumi_chapter_api_config(
            m.chapter_api_config
                .as_ref()
                .expect("chapterApiConfig 已在上方检查"),
        )?;
    }

    let api_search_config = if search_api {
        let config = m
            .search_api_config
            .as_ref()
            .expect("searchApiConfig 已在上方检查");
        let envelope = serde_json::json!({
            "baseUrl": m.base_url.trim().trim_end_matches('/'),
            "userAgent": m.user_agent.as_deref().unwrap_or(""),
            "referer": m.referer.as_deref().unwrap_or(""),
            "request": &config.request,
            "listPath": config.list_path.trim(),
            "namePath": config.name_path.trim(),
            "sourcePath": config.source_path.trim(),
            "sourceTemplate": config.source_template.trim(),
        });
        Some(
            serde_json::to_string(&envelope)
                .map_err(|e| RuleLoadError::schema(format!("searchApiConfig 序列化失败: {e}")))?,
        )
    } else {
        None
    };
    let api_chapter_config = if chapter_api {
        let config = m
            .chapter_api_config
            .as_ref()
            .expect("chapterApiConfig 已在上方检查");
        let envelope = serde_json::json!({
            "baseUrl": m.base_url.trim().trim_end_matches('/'),
            "userAgent": m.user_agent.as_deref().unwrap_or(""),
            "referer": m.referer.as_deref().unwrap_or(""),
            "request": &config.request,
            "format": config.format.trim(),
            "roadsPath": config.roads_path.trim(),
            "roadNamePath": config.road_name_path.trim(),
            "episodesPath": config.episodes_path.trim(),
            "episodeNamePath": config.episode_name_path.trim(),
            "episodeUrlPath": config.episode_url_path.trim(),
            "roadNamesPath": config.road_names_path.trim(),
            "roadEpisodesPath": config.road_episodes_path.trim(),
            "roadSeparator": config.road_separator.clone(),
            "episodeSeparator": config.episode_separator.clone(),
            "fieldSeparator": config.field_separator.clone(),
            "variables": &config.variables,
            "episodePage": &config.episode_page,
        });
        Some(
            serde_json::to_string(&envelope)
                .map_err(|e| RuleLoadError::schema(format!("chapterApiConfig 序列化失败: {e}")))?,
        )
    } else {
        None
    };

    let adapter = KAZUMI_ADAPTER_JS;
    let base = m.base_url.trim().trim_end_matches('/');
    let ua = m
        .user_agent
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36");
    let referer = m
        .referer
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(base);
    let s = |v: &Option<String>| {
        serde_json::to_string(v.as_deref().unwrap_or("")).unwrap_or_else(|_| "\"\"".into())
    };

    let headers = format!(
        "{{\"User-Agent\": {}, \"Referer\": {}}}",
        serde_json::to_string(ua).unwrap_or_default(),
        serde_json::to_string(referer).unwrap_or_default()
    );
    let search_url = s(&m.search_url);
    let search_list = s(&m.search_list);
    let search_name = s(&m.search_name);
    let search_result = s(&m.search_result);
    let chapter_roads = s(&m.chapter_roads);
    let chapter_result = s(&m.chapter_result);
    let base_js = serde_json::to_string(&format!("{base}/")).unwrap_or_default();
    let use_post_js = if m.use_post { "true" } else { "false" };
    let api_search_json = api_search_config.as_deref().unwrap_or("null");
    let api_chapter_json = api_chapter_config.as_deref().unwrap_or("null");

    m.search = if search_api {
        format!(
            r#"{adapter}
var KZ_API_SEARCH = {api_search_json};
function search(kw, page) {{
  try {{
    return kzApiSearch(KZ_API_SEARCH, kw, page).catch(function (e) {{
      throw new Error('search: ' + kzApiErrorMessage(e));
    }});
  }} catch (e) {{
    throw new Error('search: ' + kzApiErrorMessage(e));
  }}
}}"#
        )
    } else {
        format!(
            r#"{adapter}
function search(kw, page) {{
  try {{
    var rawSearchUrl = {search_url};
    if (!rawSearchUrl || !String(rawSearchUrl).trim()) {{
      throw new Error('UNSUPPORTED_SEARCH: 该规则未配置搜索地址');
    }}
    var url = rawSearchUrl
      .replace('@keyword', encodeURIComponent(kw))
      .replace('@page', encodeURIComponent(String(page || 1)));
    var reqPromise = {use_post_js}
      ? (function () {{
          var hashIdx = url.indexOf('#');
          var withoutHash = hashIdx >= 0 ? url.slice(0, hashIdx) : url;
          var qIdx = withoutHash.indexOf('?');
          var postUrl = qIdx >= 0 ? withoutHash.slice(0, qIdx) : withoutHash;
          var formBody = qIdx >= 0 ? withoutHash.slice(qIdx + 1) : '';
          var postHeaders = Object.assign({{}}, {headers}, {{ 'Content-Type': 'application/x-www-form-urlencoded' }});
          return fetch(postUrl, {{ method: 'POST', headers: postHeaders, body: formBody }});
        }})()
      : fetch(url, {{ headers: {headers} }});
    return reqPromise.then(function (r) {{
      if (r.status !== 200 || !(r.body || '').trim()) return [];
      var list = kzXPathDocument(r.body || '', {search_list});
      var out = [];
      for (var i = 0; i < list.length && i < 60; i++) {{
        var nameEl = kzXPath1(list[i], {search_name});
        var linkEl = kzXPath1(list[i], {search_result});
        var title = nameEl ? kzText(nameEl) : '';
        var href = kzHref(linkEl);
        if (!href) continue;
        if (!title) title = decodeURIComponent(href.split('/').pop() || '').replace(/\.html?$/, '');
        out.push({{ title: title, url: kzAbs({base_js}, href), cover: '', extra: {{}} }});
      }}
      return out;
    }}).catch(function (e) {{ throw new Error('search: ' + e.message); }});
  }} catch (e) {{ throw new Error('search: ' + e.message); }}
}}"#,
        )
    };

    m.detail = if search_api {
        format!(
            r#"{adapter}
function detail(url) {{
  try {{ return kzApiDetailFromUrl(url); }}
  catch (e) {{ return {{ title: '未知', cover: null, description: null, extra: {{}} }}; }}
}}"#
        )
    } else {
        format!(
            r#"{adapter}
function detail(url) {{
  return fetch(url, {{ headers: {headers} }}).then(function (r) {{
    if (r.status !== 200) return {{ title: '未知', cover: null, description: null, extra: {{}} }};
    var html = r.body || '';
    var t = /<title[^>]*>([^<]+)/i.exec(html);
    var og = /<meta[^>]+property=["']og:image["'][^>]+content=["']([^"']+)/i.exec(html)
         || /<meta[^>]+content=["']([^"']+)["'][^>]+property=["']og:image["']/i.exec(html);
    return {{
      title: t ? t[1].trim().replace(/\s*[-_|]\s*(第\d+[集话]|全集).*$/, '').trim() : '未知',
      cover: og ? og[1] : null,
      description: null,
      extra: {{}}
    }};
  }}).catch(function () {{ return {{ title: '未知', cover: null, description: null, extra: {{}} }}; }});
}}"#
        )
    };

    m.chapter = if chapter_api {
        format!(
            r#"{adapter}
var KZ_API_CHAPTER = {api_chapter_json};
function chapter(detailUrl) {{
  try {{
    return kzApiChapters(KZ_API_CHAPTER, detailUrl).catch(function (e) {{
      throw new Error('chapter: ' + kzApiErrorMessage(e));
    }});
  }} catch (e) {{
    throw new Error('chapter: ' + kzApiErrorMessage(e));
  }}
}}"#
        )
    } else {
        format!(
            r#"{adapter}
function chapter(detailUrl) {{
  return fetch(detailUrl, {{ headers: {headers} }}).then(function (r) {{
    if (r.status !== 200 || !(r.body || '').trim()) return [];
    var roads = kzXPathDocument(r.body || '', {chapter_roads});
    var out = [];
    var idx = 0;
    var seen = {{}};
    for (var ri = 0; ri < roads.length && ri < 8; ri++) {{
      var eps = kzXPath(roads[ri], {chapter_result});
      for (var ei = 0; ei < eps.length && idx < 500; ei++) {{
        var href = kzHref(eps[ei]);
        if (!href) continue;
        href = kzAbs({base_js}, href);
        if (seen[href]) continue;
        seen[href] = true;
        idx++;
        var title = kzText(eps[ei]);
        if (!title) title = '第' + idx + '集';
        out.push({{ id: String(idx), title: title, url: href, index: idx }});
      }}
    }}
    return out;
  }}).catch(function (e) {{ throw new Error('chapter: ' + e.message); }});
}}"#
        )
    };

    m.parse = format!(
        r#"{adapter}
function parse(chapterUrl) {{
  return kzParsePage(chapterUrl, 0, {headers});
}}"#
    );

    Ok(())
}

fn validate_kazumi_search_api_config(
    config: &crate::anime::SearchApiConfig,
) -> Result<(), RuleLoadError> {
    let method = config.request.method.trim().to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST") {
        return Err(RuleLoadError::schema(format!(
            "kazumi API 规则配置无效: unsupported API request method: {method}"
        )));
    }
    if config.request.url.trim().is_empty() {
        return Err(RuleLoadError::schema(
            "kazumi API 规则配置无效: searchApiConfig.request.url 不能为空",
        ));
    }
    for (key, value) in [
        ("listPath", config.list_path.as_str()),
        ("namePath", config.name_path.as_str()),
        ("sourcePath", config.source_path.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(RuleLoadError::schema(format!(
                "kazumi API 规则配置无效: searchApiConfig.{key} 不能为空"
            )));
        }
    }
    Ok(())
}

fn validate_kazumi_chapter_api_config(
    config: &crate::anime::ChapterApiConfig,
) -> Result<(), RuleLoadError> {
    let method = config.request.method.trim().to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST") {
        return Err(RuleLoadError::schema(format!(
            "kazumi API 规则配置无效: unsupported API request method: {method}"
        )));
    }
    if config.request.url.trim().is_empty() {
        return Err(RuleLoadError::schema(
            "kazumi API 规则配置无效: chapterApiConfig.request.url 不能为空",
        ));
    }
    let format = config.format.trim().to_ascii_lowercase();
    if !format.is_empty() && format != "nested" && format != "delimited" {
        return Err(RuleLoadError::schema(format!(
            "kazumi API 规则配置无效: unsupported API chapter format: {}",
            config.format
        )));
    }
    if format == "delimited" {
        if config.road_separator.is_empty()
            || config.episode_separator.is_empty()
            || config.field_separator.is_empty()
        {
            return Err(RuleLoadError::schema(
                "kazumi API 规则配置无效: 章节分隔符不能为空",
            ));
        }
        if config.road_episodes_path.trim().is_empty() {
            return Err(RuleLoadError::schema(
                "kazumi API 规则配置无效: chapterApiConfig.roadEpisodesPath 不能为空",
            ));
        }
    } else if config.episodes_path.trim().is_empty() {
        return Err(RuleLoadError::schema(
            "kazumi API 规则配置无效: chapterApiConfig.episodesPath 不能为空",
        ));
    }
    Ok(())
}

/// Schema 校验：必需字段非空、baseUrl 为合法 http(s) URL、脚本含 function 关键字。
pub fn validate_manifest(m: &RuleManifest) -> Result<(), RuleLoadError> {
    let mut missing: Vec<&str> = Vec::new();
    if m.name.trim().is_empty() {
        missing.push("name");
    }
    if m.version.trim().is_empty() {
        missing.push("version");
    }
    if m.base_url.trim().is_empty() {
        missing.push("baseUrl");
    }
    if m.search.trim().is_empty() {
        missing.push("search");
    }
    if m.detail.trim().is_empty() {
        missing.push("detail");
    }
    if m.chapter.trim().is_empty() {
        missing.push("chapter");
    }
    if m.parse.trim().is_empty() {
        missing.push("parse");
    }
    if !missing.is_empty() {
        return Err(RuleLoadError::schema(format!(
            "规则缺少必需字段: {}",
            missing.join(", ")
        )));
    }

    // baseUrl 必须是合法 http(s) URL
    let parsed = url::Url::parse(m.base_url.trim())
        .map_err(|e| RuleLoadError::schema(format!("baseUrl 不是合法 URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(RuleLoadError::schema("baseUrl 必须是 http(s) 地址"));
    }

    // 四个脚本字段必须包含 function 关键字（kazumi 风格函数体）
    for (field, script) in [
        ("search", m.search.as_str()),
        ("detail", m.detail.as_str()),
        ("chapter", m.chapter.as_str()),
        ("parse", m.parse.as_str()),
    ] {
        if !script.contains("function") {
            return Err(RuleLoadError::schema(format!(
                "脚本字段 {field} 缺少 function 关键字"
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_JSON: &str = r#"{
        "name": "测试源",
        "version": "1.0.0",
        "contentType": "anime",
        "baseUrl": "https://example.com",
        "search": "function search(keyword, page) { return []; }",
        "detail": "function detail(url) { return {}; }",
        "chapter": "function chapter(detailUrl) { return []; }",
        "parse": "function parse(chapterUrl) { return { urls: [], kind: 'video' }; }"
    }"#;

    const VALID_YAML: &str = r#"
name: 测试源
version: 1.0.0
contentType: anime
baseUrl: https://example.com
search: "function search(keyword, page) { return []; }"
detail: "function detail(url) { return {}; }"
chapter: "function chapter(detailUrl) { return []; }"
parse: "function parse(chapterUrl) { return { urls: [], kind: 'video' }; }"
"#;

    fn valid_manifest() -> RuleManifest {
        RuleManifest::from_str(VALID_JSON, RuleFileFormat::Json).unwrap()
    }

    #[test]
    fn schema_validate_ok() {
        assert!(validate_manifest(&valid_manifest()).is_ok());
    }

    #[test]
    fn schema_missing_field_rejected() {
        let mut m = valid_manifest();
        m.parse = String::new();
        let err = validate_manifest(&m).unwrap_err();
        assert!(err.message.contains("parse"), "message: {}", err.message);
        assert_eq!(err.phase, "schema");
    }

    #[test]
    fn schema_yaml_and_json_both_parse() {
        let json = RuleManifest::from_str(VALID_JSON, RuleFileFormat::Json).unwrap();
        let yaml = RuleManifest::from_str(VALID_YAML, RuleFileFormat::Yaml).unwrap();
        assert_eq!(json, yaml);
        assert_eq!(json.content_type, ContentType::Anime);
    }

    #[test]
    fn schema_rejects_bad_base_url() {
        let mut m = valid_manifest();
        m.base_url = "not-a-url".into();
        assert!(validate_manifest(&m).is_err());
    }

    #[test]
    fn schema_rejects_missing_function_keyword() {
        let mut m = valid_manifest();
        m.search = "return [];".into();
        let err = validate_manifest(&m).unwrap_err();
        assert!(err.message.contains("search"), "message: {}", err.message);
    }

    #[test]
    fn schema_accepts_kazumi_type_alias() {
        let kazumi = r#"{
            "name": "Kazumi 源",
            "version": "0.1.0",
            "type": "anime",
            "baseUrl": "https://example.com",
            "search": "function search(keyword, page) { return []; }",
            "detail": "function detail(url) { return {}; }",
            "chapter": "function chapter(detailUrl) { return []; }",
            "parse": "function parse(chapterUrl) { return { urls: [], kind: 'video' }; }"
        }"#;
        let m = RuleManifest::from_str(kazumi, RuleFileFormat::Json).unwrap();
        assert_eq!(m.content_type, ContentType::Anime);
        assert!(validate_manifest(&m).is_ok());
    }
}
