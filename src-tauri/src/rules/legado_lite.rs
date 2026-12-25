//! Legado（阅读）书源轻量化适配层。
//!
//! 将社区常见的 Legado JSON 书源定义（`bookSourceName`/`bookSourceUrl`/`searchUrl`/
//! `ruleSearch`/`ruleBookInfo`/`ruleToc`/`ruleContent`）转换为 MoePlay 统一的
//! [`RuleManifest`]（`ContentType::Novel`），供沙箱引擎直接加载与执行。

use moeplay_core::legado_lite::{
    json_lit, parse_headers_json, parse_legado_batch_json, parse_legado_source_json, LegadoSource,
    LEGADO_DOM_HELPER_JS,
};
pub use moeplay_core::legado_lite::{
    legado_selector_to_css, parse_legado_selector, ParsedLegadoSelector, MAX_LEGADO_BATCH_SIZE,
    MAX_LEGADO_PAYLOAD_BYTES,
};
use url::Url;

use crate::rules::schema::{validate_manifest, ContentType, RuleManifest};

/// 将单条 Legado JSON 书源转换为 [`RuleManifest`]。
pub fn convert_legado_source_json(raw: &str) -> Result<RuleManifest, String> {
    let source = parse_legado_source_json(raw)?;
    convert_source(source)
}

/// 将 Legado JSON 数组批量转换为 [`Vec<RuleManifest>`]。
pub fn convert_legado_batch_json(raw: &str) -> Result<Vec<RuleManifest>, String> {
    let sources = parse_legado_batch_json(raw)?;
    let mut out = Vec::with_capacity(sources.len());
    for (idx, source) in sources.into_iter().enumerate() {
        let manifest =
            convert_source(source).map_err(|e| format!("第 {idx} 条 Legado 书源无效: {e}"))?;
        out.push(manifest);
    }
    Ok(out)
}

fn convert_source(source: LegadoSource) -> Result<RuleManifest, String> {
    let name = source.book_source_name.trim();
    if name.is_empty() {
        return Err("bookSourceName 不能为空".into());
    }

    let base_url = validate_http_url(&source.book_source_url, "bookSourceUrl")?;
    let search_url_template = build_search_url_template(&base_url, source.search_url.as_deref())?;

    let rule_search = source.rule_search.unwrap_or_default();
    let rule_info = source.rule_book_info.unwrap_or_default();
    let rule_toc = source.rule_toc.unwrap_or_default();
    let rule_content = source.rule_content.unwrap_or_default();

    let search_list = parse_legado_selector(rule_search.book_list.as_deref().unwrap_or("li"));
    let search_name = parse_legado_selector(rule_search.name.as_deref().unwrap_or("a@text"));
    let search_link = parse_legado_selector(rule_search.book_url.as_deref().unwrap_or("a@href"));
    let search_cover = parse_legado_selector(rule_search.cover_url.as_deref().unwrap_or("img@src"));

    let info_name = parse_legado_selector(rule_info.name.as_deref().unwrap_or("h1@text"));
    let info_intro = parse_legado_selector(rule_info.intro.as_deref().unwrap_or(".intro@text"));
    let info_cover = parse_legado_selector(rule_info.cover_url.as_deref().unwrap_or("img@src"));

    let toc_list = parse_legado_selector(rule_toc.chapter_list.as_deref().unwrap_or("a"));
    let toc_name = parse_legado_selector(rule_toc.chapter_name.as_deref().unwrap_or("text"));
    let toc_url = parse_legado_selector(rule_toc.chapter_url.as_deref().unwrap_or("href"));

    let content_sel = parse_legado_selector(
        rule_content
            .content
            .as_deref()
            .unwrap_or("#content@textNodes"),
    );

    let headers_json = parse_headers_json(source.header.as_deref());
    let base_js = json_lit(&format!("{base_url}/"));
    let search_url_js = json_lit(&search_url_template);

    let cfg_search = json_lit(
        &serde_json::json!({
            "list": search_list.css,
            "name": search_name.css,
            "link": search_link.css,
            "linkAttr": search_link.attr.unwrap_or_else(|| "href".into()),
            "cover": search_cover.css,
            "coverAttr": search_cover.attr.unwrap_or_else(|| "src".into()),
        })
        .to_string(),
    );

    let cfg_info = json_lit(
        &serde_json::json!({
            "name": info_name.css,
            "intro": info_intro.css,
            "cover": info_cover.css,
            "coverAttr": info_cover.attr.unwrap_or_else(|| "src".into()),
        })
        .to_string(),
    );

    let cfg_toc = json_lit(
        &serde_json::json!({
            "list": toc_list.css,
            "name": toc_name.css,
            "link": toc_url.css,
            "linkAttr": toc_url.attr.unwrap_or_else(|| "href".into()),
        })
        .to_string(),
    );

    let cfg_content = json_lit(
        &serde_json::json!({
            "sel": content_sel.css,
            "replacePattern": content_sel.replace.as_ref().map(|(p, _)| p.clone()),
            "replaceWith": content_sel.replace.as_ref().map(|(_, r)| r.clone()),
        })
        .to_string(),
    );

    let helper = LEGADO_DOM_HELPER_JS;

    let search_js = format!(
        r#"{helper}
function search(kw, page) {{
  var cfg = JSON.parse({cfg_search});
  var p = page || 1;
  var url = {search_url_js}.replace('{{{{key}}}}', encodeURIComponent(kw || '')).replace('{{{{page}}}}', String(p));
  return fetch(url, {{ headers: {headers_json} }}).then(function (r) {{
    if (r.status !== 200 || !r.dom) return [];
    var root = JSON.parse(r.dom);
    var items = lgSelect(root, cfg.list);
    var out = [];
    for (var i = 0; i < items.length && i < 60; i++) {{
      var item = items[i];
      var nameEl = cfg.name ? lgSelectOne(item, cfg.name) : item;
      var linkEl = cfg.link ? lgSelectOne(item, cfg.link) : item;
      var href = lgAbs({base_js}, lgAttr(linkEl, cfg.linkAttr || 'href'));
      if (!href) continue;
      var title = lgText(nameEl).trim();
      if (!title) continue;
      var coverEl = cfg.cover ? lgSelectOne(item, cfg.cover) : null;
      var cover = coverEl ? lgAbs({base_js}, lgAttr(coverEl, cfg.coverAttr || 'src')) : '';
      out.push({{ title: title, url: href, cover: cover, extra: {{}} }});
    }}
    return out;
  }});
}}"#
    );

    let detail_js = format!(
        r#"{helper}
function detail(url) {{
  var cfg = JSON.parse({cfg_info});
  var target = lgAbs({base_js}, url);
  if (!target) return Promise.resolve({{ title: '', cover: null, description: null, extra: {{}} }});
  return fetch(target, {{ headers: {headers_json} }}).then(function (r) {{
    if (r.status !== 200 || !r.dom) return {{ title: '', cover: null, description: null, extra: {{}} }};
    var root = JSON.parse(r.dom);
    var nameEl = cfg.name ? lgSelectOne(root, cfg.name) : null;
    var introEl = cfg.intro ? lgSelectOne(root, cfg.intro) : null;
    var coverEl = cfg.cover ? lgSelectOne(root, cfg.cover) : null;
    var cover = coverEl ? lgAbs({base_js}, lgAttr(coverEl, cfg.coverAttr || 'src')) : '';
    return {{
      title: lgText(nameEl).trim(),
      cover: cover || null,
      description: introEl ? lgText(introEl).trim() : null,
      extra: {{}}
    }};
  }});
}}"#
    );

    let chapter_js = format!(
        r#"{helper}
function chapter(detailUrl) {{
  var cfg = JSON.parse({cfg_toc});
  var target = lgAbs({base_js}, detailUrl);
  if (!target) return Promise.resolve([]);
  return fetch(target, {{ headers: {headers_json} }}).then(function (r) {{
    if (r.status !== 200 || !r.dom) return [];
    var root = JSON.parse(r.dom);
    var items = lgSelect(root, cfg.list);
    var out = [];
    var seen = {{}};
    for (var i = 0; i < items.length && out.length < 500; i++) {{
      var item = items[i];
      var nameEl = (cfg.name && cfg.name !== 'text') ? lgSelectOne(item, cfg.name) : item;
      var linkEl = (cfg.link && cfg.link !== 'href') ? lgSelectOne(item, cfg.link) : item;
      var href = lgAbs({base_js}, lgAttr(linkEl, cfg.linkAttr || 'href'));
      if (!href || seen[href]) continue;
      seen[href] = true;
      var idx = out.length + 1;
      out.push({{
        id: String(idx),
        title: lgText(nameEl).trim() || ('第' + idx + '章'),
        url: href,
        index: idx
      }});
    }}
    return out;
  }});
}}"#
    );

    let parse_js = format!(
        r#"{helper}
function parse(chapterUrl) {{
  var cfg = JSON.parse({cfg_content});
  var target = lgAbs({base_js}, chapterUrl);
  if (!target) return Promise.resolve({{ urls: [], kind: 'text' }});
  return fetch(target, {{ headers: {headers_json} }}).then(function (r) {{
    if (r.status !== 200 || !r.dom) return {{ urls: [], kind: 'text' }};
    var root = JSON.parse(r.dom);
    var el = cfg.sel ? lgSelectOne(root, cfg.sel) : root;
    var text = lgText(el).trim();
    if (text && cfg.replacePattern) {{
      try {{
        var re = new RegExp(cfg.replacePattern, 'g');
        text = text.replace(re, cfg.replaceWith || '');
      }} catch (e) {{ /* 忽略无效正则 */ }}
    }}
    return {{ urls: text ? [text] : [], kind: 'text' }};
  }});
}}"#
    );

    let version = source
        .last_update_time
        .map(|ts| format!("1.0.{ts}"))
        .unwrap_or_else(|| "1.0.0".to_string());

    let manifest = RuleManifest {
        name: name.to_string(),
        version,
        content_type: ContentType::Novel,
        base_url,
        language: "zh-CN".to_string(),
        nsfw: false,
        author: source
            .book_source_group
            .map(|g| g.trim().to_string())
            .filter(|g| !g.is_empty()),
        search: search_js,
        detail: detail_js,
        chapter: chapter_js,
        parse: parse_js,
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

fn validate_http_url(raw: &str, field: &str) -> Result<String, String> {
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
    let parsed = Url::parse(trimmed).map_err(|e| format!("{field} 不是合法 URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "{field} 仅支持 http/https 协议，当前为 {}",
            parsed.scheme()
        ));
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn build_search_url_template(base_url: &str, raw: Option<&str>) -> Result<String, String> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(format!("{base_url}/search?q={{{{key}}}}&page={{{{page}}}}"));
    };
    // Legado searchUrl 允许尾部附加 `,{ "method": "POST", ... }`，这里只取 URL 主体。
    let url_part = s.split(",{").next().unwrap_or(s).trim();
    let lower = url_part.to_ascii_lowercase();
    for forbidden in ["javascript:", "file:", "data:", "vbscript:"] {
        if lower.starts_with(forbidden) {
            return Err(format!("searchUrl 包含不安全的协议: {forbidden}"));
        }
    }
    let resolved = if url_part.starts_with("http://") || url_part.starts_with("https://") {
        url_part.to_string()
    } else if url_part.starts_with('/') {
        format!("{base_url}{url_part}")
    } else {
        format!("{base_url}/{url_part}")
    };
    let check = resolved.replace("{{key}}", "test").replace("{{page}}", "1");
    let _ = validate_http_url(&check, "searchUrl")?;
    Ok(resolved)
}
