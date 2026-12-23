//! TouchGAL 刮削客户端
//!
//! 提供中文 Galgame 元数据搜索、详情解析与 HTML 回退能力：
//! - 优先解析 JSON API（兼容 Kungal/TouchGAL 镜像的 `{ code, data: { items } }`、`{ data: [...] }` 与顶层数组）
//! - 响应为 HTML 时自动使用 `scraper` 回退解析（并明确识别 Cloudflare 挑战页）
//! - 对 `429` 与 `5xx` 瞬时错误执行带指数退避的有界重试

use std::time::Duration;

use reqwest::{Client, StatusCode};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use tokio::time::sleep;
use url::Url;

use super::error::ScrapeError;
use crate::models::{ScrapeDetail, ScrapeResult};

const DEFAULT_BASE_URL: &str = "https://www.kungal.com";
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_BASE_BACKOFF: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(2);
const MAX_TAGS: usize = 12;
const MAX_DESC_CHARS: usize = 800;

/// 简易搜索接口（`search_all` 复用，保持签名向后兼容）。
pub async fn search_simple(query: &str) -> Result<Vec<ScrapeResult>, String> {
    search_simple_with_base(DEFAULT_BASE_URL, query).await
}

/// 指定 `base_url` 执行搜索（供离线 `wiremock` 测试注入本地服务地址）。
pub async fn search_simple_with_base(
    base_url: &str,
    query: &str,
) -> Result<Vec<ScrapeResult>, String> {
    search_with_backoff(base_url, query, DEFAULT_MAX_RETRIES, DEFAULT_BASE_BACKOFF)
        .await
        .map_err(|e| e.to_string())
}

async fn search_with_backoff(
    base_url: &str,
    query: &str,
    max_retries: u32,
    base_backoff: Duration,
) -> Result<Vec<ScrapeResult>, ScrapeError> {
    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return Err(ScrapeError::Config("搜索关键词不能为空".into()));
    }
    let base = normalize_base_url(base_url)?;
    let client = build_client()?;

    let search_url = format!(
        "{}/api/search?keywords={}&type=galgame&page=1&limit=10",
        base,
        urlencoding::encode(trimmed_query)
    );
    let body = fetch_text_with_backoff(&client, &search_url, max_retries, base_backoff).await?;
    let mut results = parse_search_response(&body, &base).map_err(ScrapeError::Parse)?;
    if results.is_empty() {
        return Err(ScrapeError::NotFound);
    }

    // 尝试补充首条匹配结果的详情信息（详情 404/解析失败时静默保留搜索结果）。
    if let Some(first_id) = results
        .first()
        .map(|r| r.source_id.clone())
        .filter(|id| !id.is_empty())
    {
        if let Ok(detail_result) =
            get_detail_with_backoff(&client, &base, &first_id, max_retries, base_backoff).await
        {
            results[0] = detail_result;
        }
    }

    Ok(results)
}

async fn get_detail_with_backoff(
    client: &Client,
    base: &str,
    game_id: &str,
    max_retries: u32,
    base_backoff: Duration,
) -> Result<ScrapeResult, ScrapeError> {
    let id = game_id.trim();
    if id.is_empty() {
        return Err(ScrapeError::Config("TouchGAL 游戏 ID 不能为空".into()));
    }
    let url = format!("{}/api/galgame/{}", base, urlencoding::encode(id));
    let body = fetch_text_with_backoff(client, &url, max_retries, base_backoff).await?;
    parse_detail_response(&body, base, id).map_err(ScrapeError::Parse)
}

/// 解析 TouchGAL 搜索响应（兼容 JSON API 与 HTML 页面回退）。
pub fn parse_search_response(body: &str, base_url: &str) -> Result<Vec<ScrapeResult>, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("TouchGAL 响应为空".into());
    }
    let base = normalize_base_url(base_url).map_err(|e| e.to_string())?;

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let value: Value =
            serde_json::from_str(trimmed).map_err(|e| format!("TouchGAL JSON 解析失败: {e}"))?;
        return parse_search_json(&value, &base);
    }

    if looks_like_html(trimmed) {
        if is_cloudflare_challenge(trimmed) {
            return Err("TouchGAL 返回 Cloudflare 验证页，请稍后重试".into());
        }
        return Ok(parse_search_html(trimmed, &base));
    }

    Err("无法识别的 TouchGAL 响应格式（既非 JSON 也非 HTML）".into())
}

/// 解析 TouchGAL 详情响应（兼容 JSON API 与 HTML 页面回退）。
pub fn parse_detail_response(
    body: &str,
    base_url: &str,
    fallback_id: &str,
) -> Result<ScrapeResult, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("TouchGAL 详情响应为空".into());
    }
    let base = normalize_base_url(base_url).map_err(|e| e.to_string())?;

    if trimmed.starts_with('{') {
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("TouchGAL 详情 JSON 解析失败: {e}"))?;
        if value.get("code").and_then(|v| v.as_i64()) == Some(233) {
            return Err("未找到游戏详情".into());
        }
        let data = value
            .get("data")
            .filter(|v| v.is_object())
            .unwrap_or(&value);
        return Ok(parse_detail_json(data, &base, fallback_id));
    }

    if looks_like_html(trimmed) {
        if is_cloudflare_challenge(trimmed) {
            return Err("TouchGAL 详情返回 Cloudflare 验证页，请稍后重试".into());
        }
        return parse_detail_html(trimmed, &base, fallback_id);
    }

    Err("无法识别的 TouchGAL 详情响应格式".into())
}

fn parse_search_json(root: &Value, base_url: &str) -> Result<Vec<ScrapeResult>, String> {
    if let Some(code) = root.get("code").and_then(|v| v.as_i64()) {
        if code == 233 {
            return Ok(vec![]);
        }
        if code != 0 && code != 200 {
            let msg = root
                .get("message")
                .or_else(|| root.get("msg"))
                .and_then(|v| v.as_str())
                .unwrap_or("接口返回错误");
            return Err(format!("TouchGAL API 错误 (code={code}): {msg}"));
        }
    }

    let items = root
        .pointer("/data/items")
        .and_then(|v| v.as_array())
        .or_else(|| root.pointer("/data/list").and_then(|v| v.as_array()))
        .or_else(|| root.get("items").and_then(|v| v.as_array()))
        .or_else(|| root.get("data").and_then(|v| v.as_array()))
        .or_else(|| root.as_array());

    let Some(items) = items else {
        return Err("TouchGAL JSON 缺少结果数组".into());
    };

    let mut out = Vec::new();
    for item in items {
        if let Some(parsed) = parse_search_item_json(item, base_url) {
            out.push(parsed);
        }
    }
    Ok(out)
}

fn parse_search_item_json(item: &Value, base_url: &str) -> Option<ScrapeResult> {
    let id = extract_id(item);
    let title = pick_zh_first_text(item.get("name").or_else(|| item.get("title")))?;
    let mut aliases = extract_all_names(item.get("name").or_else(|| item.get("title")));
    aliases.retain(|a| a != &title);
    for alias in extract_str_array(item, "alias") {
        push_unique(&mut aliases, &alias);
    }

    let description = pick_zh_first_text(
        item.get("introduction")
            .or_else(|| item.get("description"))
            .or_else(|| item.get("summary")),
    )
    .map(|text| truncate_chars(&text.replace("\\\n", "\n"), MAX_DESC_CHARS));

    let cover = item
        .get("banner")
        .or_else(|| item.get("cover"))
        .or_else(|| item.get("image"))
        .and_then(|v| v.as_str())
        .and_then(|s| resolve_url(base_url, s));

    let tags = extract_tags(item);
    let release_date = extract_release_date(item);
    let release_year = release_date.as_deref().and_then(extract_year);

    let mut detail = ScrapeDetail {
        aliases,
        developer: extract_developer(item),
        genres: tags.clone(),
        release_date,
        age_rating: extract_age_rating(item),
        ..Default::default()
    };
    if let Some(ref id_str) = id {
        detail.homepage = Some(format!("{}/galgame/{}", base_url, id_str));
    } else if let Some(url) = item
        .get("url")
        .and_then(|v| v.as_str())
        .and_then(|u| resolve_url(base_url, u))
    {
        detail.homepage = Some(url);
    }

    Some(ScrapeResult {
        title,
        description,
        cover,
        background: None,
        tags,
        rating: item.get("rating").and_then(|v| v.as_f64()),
        release_year,
        source: "touchgal".to_string(),
        source_id: id.unwrap_or_default(),
        detail: Some(detail),
    })
}

fn parse_detail_json(data: &Value, base_url: &str, fallback_id: &str) -> ScrapeResult {
    let id = extract_id(data).unwrap_or_else(|| fallback_id.to_string());
    let title = pick_zh_first_text(data.get("name").or_else(|| data.get("title")))
        .unwrap_or_else(|| id.clone());
    let description = pick_zh_first_text(
        data.get("markdown")
            .or_else(|| data.get("introduction"))
            .or_else(|| data.get("description")),
    )
    .map(|text| {
        truncate_chars(
            &text.replace("\\\n", "\n").replace("\\\r\n", "\n"),
            MAX_DESC_CHARS,
        )
    });

    let mut aliases = extract_all_names(data.get("name").or_else(|| data.get("title")));
    aliases.retain(|a| a != &title);
    for alias in extract_str_array(data, "alias") {
        if alias != title {
            push_unique(&mut aliases, &alias);
        }
    }

    let tags = extract_tags(data);
    let release_date = extract_release_date(data);
    let release_year = release_date.as_deref().and_then(extract_year);

    let mut screenshots = extract_image_array(data, "screenshots", base_url);
    for c in extract_image_array(data, "covers", base_url) {
        if !screenshots.contains(&c) {
            screenshots.push(c);
        }
    }
    let engines = extract_str_array(data, "engine");

    let detail = ScrapeDetail {
        developer: extract_developer(data),
        aliases,
        genres: tags.clone(),
        homepage: Some(format!("{}/galgame/{}", base_url, id)),
        screenshots,
        languages: extract_str_array(data, "language"),
        engine: (!engines.is_empty()).then(|| engines.join("/")),
        age_rating: extract_age_rating(data),
        release_date,
        ..Default::default()
    };

    let cover = data
        .get("banner")
        .or_else(|| data.get("cover"))
        .and_then(|v| v.as_str())
        .and_then(|s| resolve_url(base_url, s));

    ScrapeResult {
        title,
        description,
        cover,
        background: None,
        tags,
        rating: data.get("rating").and_then(|v| v.as_f64()),
        release_year,
        source: "touchgal".to_string(),
        source_id: id,
        detail: Some(detail),
    }
}

fn parse_search_html(html: &str, base_url: &str) -> Vec<ScrapeResult> {
    let doc = Html::parse_document(html);
    let card_sel = Selector::parse(
        "article, .game-card, .galgame-item, .search-item, li.item, a[href*='/galgame/']",
    )
    .expect("valid card selector");
    let link_sel = Selector::parse("a[href]").expect("valid link selector");
    let title_sel = Selector::parse("h1, h2, h3, .title, .name").expect("valid title selector");
    let desc_sel =
        Selector::parse(".description, .intro, .summary, p").expect("valid desc selector");
    let img_sel = Selector::parse("img").expect("valid img selector");
    let tag_sel = Selector::parse(".tag, .badge, .tags a, .tags span").expect("valid tag selector");
    let date_sel = Selector::parse("time, .date, .release-date").expect("valid date selector");

    let mut out = Vec::new();
    let mut seen_keys = Vec::new();

    for el in doc.select(&card_sel) {
        let href = if el.value().name() == "a" {
            el.value().attr("href")
        } else {
            el.select(&link_sel)
                .filter_map(|a| a.value().attr("href"))
                .find(|h| h.contains("/galgame/"))
                .or_else(|| {
                    el.select(&link_sel)
                        .next()
                        .and_then(|a| a.value().attr("href"))
                })
        };

        let Some(raw_href) = href else {
            continue;
        };
        let Some(abs_href) = resolve_url(base_url, raw_href) else {
            continue;
        };
        let source_id = extract_id_from_url(&abs_href).unwrap_or_default();
        let dedup_key = if source_id.is_empty() {
            abs_href.clone()
        } else {
            source_id.clone()
        };
        if seen_keys.contains(&dedup_key) {
            continue;
        }

        let title = el
            .select(&title_sel)
            .map(element_text)
            .find(|t| !t.is_empty())
            .or_else(|| {
                el.select(&img_sel)
                    .filter_map(|i| i.value().attr("alt"))
                    .map(str::trim)
                    .find(|t| !t.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| element_text(el));
        if title.is_empty() {
            continue;
        }

        let description = el
            .select(&desc_sel)
            .map(element_text)
            .find(|t| !t.is_empty() && t != &title)
            .map(|t| truncate_chars(&t, MAX_DESC_CHARS));

        let cover = el
            .select(&img_sel)
            .find_map(|img| {
                img.value()
                    .attr("data-src")
                    .or_else(|| img.value().attr("src"))
            })
            .and_then(|src| resolve_url(base_url, src));

        let mut tags = Vec::new();
        for tag_el in el.select(&tag_sel) {
            let t = element_text(tag_el);
            push_unique(&mut tags, &t);
            if tags.len() >= MAX_TAGS {
                break;
            }
        }

        let release_date = el
            .select(&date_sel)
            .map(|d| {
                d.value()
                    .attr("datetime")
                    .map(str::to_string)
                    .unwrap_or_else(|| element_text(d))
            })
            .find(|s| !s.is_empty());
        let release_year = release_date.as_deref().and_then(extract_year);

        seen_keys.push(dedup_key);
        out.push(ScrapeResult {
            title,
            description,
            cover,
            background: None,
            tags: tags.clone(),
            rating: None,
            release_year,
            source: "touchgal".to_string(),
            source_id,
            detail: Some(ScrapeDetail {
                genres: tags,
                homepage: Some(abs_href),
                release_date,
                ..Default::default()
            }),
        });
    }

    out
}

fn parse_detail_html(
    html: &str,
    base_url: &str,
    fallback_id: &str,
) -> Result<ScrapeResult, String> {
    let doc = Html::parse_document(html);
    let title = select_meta(&doc, "meta[property='og:title']")
        .or_else(|| select_first_text(&doc, "h1, .game-title, .title"))
        .or_else(|| select_first_text(&doc, "title"))
        .ok_or_else(|| "HTML 详情页缺少标题".to_string())?;

    let description = select_meta(&doc, "meta[property='og:description']")
        .or_else(|| select_meta(&doc, "meta[name='description']"))
        .or_else(|| select_first_text(&doc, ".description, .introduction, article p"))
        .map(|s| truncate_chars(&s, MAX_DESC_CHARS));

    let cover = select_meta(&doc, "meta[property='og:image']")
        .or_else(|| {
            Selector::parse("img.cover, .banner img, article img")
                .ok()
                .and_then(|sel| {
                    doc.select(&sel)
                        .next()
                        .and_then(|i| i.value().attr("data-src").or_else(|| i.value().attr("src")))
                        .map(str::to_string)
                })
        })
        .and_then(|u| resolve_url(base_url, &u));

    let mut tags = Vec::new();
    if let Ok(sel) = Selector::parse(".tag, .badge, .tags a, .tags span") {
        for tag_el in doc.select(&sel) {
            push_unique(&mut tags, &element_text(tag_el));
            if tags.len() >= MAX_TAGS {
                break;
            }
        }
    }

    let release_date = select_first_text(&doc, "time, .date, .release-date");
    let release_year = release_date.as_deref().and_then(extract_year);

    Ok(ScrapeResult {
        title,
        description,
        cover,
        background: None,
        tags: tags.clone(),
        rating: None,
        release_year,
        source: "touchgal".to_string(),
        source_id: fallback_id.to_string(),
        detail: Some(ScrapeDetail {
            genres: tags,
            homepage: Some(format!("{}/galgame/{}", base_url, fallback_id)),
            release_date,
            ..Default::default()
        }),
    })
}

async fn fetch_text_with_backoff(
    client: &Client,
    url: &str,
    max_retries: u32,
    base_backoff: Duration,
) -> Result<String, ScrapeError> {
    let attempts = max_retries.max(1);
    let mut last_err = ScrapeError::Network("请求未执行".into());

    for attempt in 1..=attempts {
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return resp
                        .text()
                        .await
                        .map_err(|e| ScrapeError::Network(e.to_string()));
                }

                let retry_after = parse_retry_after(resp.headers());
                let body = resp.text().await.unwrap_or_default();
                let is_retryable =
                    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();

                last_err = if status == StatusCode::TOO_MANY_REQUESTS {
                    ScrapeError::RateLimited
                } else {
                    ScrapeError::Api {
                        status: status.as_u16(),
                        body: truncate_chars(body.trim(), 200),
                    }
                };

                if !is_retryable || attempt == attempts {
                    return Err(last_err);
                }

                let delay = retry_after.unwrap_or_else(|| {
                    let shift = (attempt - 1).min(4);
                    base_backoff.saturating_mul(1u32 << shift).min(MAX_BACKOFF)
                });
                sleep(delay).await;
            }
            Err(e) => {
                last_err = ScrapeError::Network(e.to_string());
                if attempt == attempts {
                    return Err(last_err);
                }
                let shift = (attempt - 1).min(4);
                let delay = base_backoff.saturating_mul(1u32 << shift).min(MAX_BACKOFF);
                sleep(delay).await;
            }
        }
    }

    Err(last_err)
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    let secs: u64 = raw.trim().parse().ok()?;
    Some(Duration::from_secs(secs).min(MAX_BACKOFF))
}

fn build_client() -> Result<Client, ScrapeError> {
    super::utils::build_client()
}

fn normalize_base_url(base_url: &str) -> Result<String, ScrapeError> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let parsed =
        Url::parse(trimmed).map_err(|e| ScrapeError::Config(format!("无效的 base_url: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ScrapeError::Config("base_url 必须是 http(s) 地址".into()));
    }
    Ok(trimmed.to_string())
}

fn resolve_url(base_url: &str, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("data:") || lower.starts_with("file:")
    {
        return None;
    }
    let base = Url::parse(&format!("{}/", base_url.trim_end_matches('/'))).ok()?;
    let resolved = base.join(trimmed).ok()?;
    if matches!(resolved.scheme(), "http" | "https") {
        Some(resolved.to_string())
    } else {
        None
    }
}

fn looks_like_html(body: &str) -> bool {
    let lower = body.trim_start().to_ascii_lowercase();
    lower.starts_with("<!doctype") || lower.starts_with("<html") || lower.starts_with('<')
}

fn is_cloudflare_challenge(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("just a moment")
        && (lower.contains("cloudflare")
            || lower.contains("cf-browser-verification")
            || lower.contains("challenge-platform")
            || lower.contains("__cf_chl_"))
}

fn extract_id(value: &Value) -> Option<String> {
    value.get("id").and_then(|v| match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        _ => None,
    })
}

fn extract_id_from_url(url: &str) -> Option<String> {
    let idx = url.find("/galgame/")?;
    let rest = &url[idx + "/galgame/".len()..];
    let id = rest.split(['/', '?', '#']).next()?.trim();
    (!id.is_empty()).then(|| id.to_string())
}

fn pick_zh_first_text(value: Option<&Value>) -> Option<String> {
    let value = value?;
    const ORDER: [&str; 6] = ["zh-cn", "zh-hans", "zh", "zh-tw", "ja-jp", "en-us"];
    if let Some(obj) = value.as_object() {
        for key in ORDER {
            if let Some(text) = obj.get(key).and_then(|v| v.as_str()) {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        for text in obj.values().filter_map(|v| v.as_str()) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn extract_all_names(value: Option<&Value>) -> Vec<String> {
    let mut names = Vec::new();
    let Some(value) = value else {
        return names;
    };
    if let Some(obj) = value.as_object() {
        for key in ["zh-cn", "zh-hans", "zh", "zh-tw", "ja-jp", "en-us"] {
            if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                push_unique(&mut names, s.trim());
            }
        }
    } else if let Some(s) = value.as_str() {
        push_unique(&mut names, s.trim());
    }
    names
}

fn extract_tags(value: &Value) -> Vec<String> {
    let mut tags = Vec::new();
    let raw = value.get("tag").or_else(|| value.get("tags"));
    let Some(arr) = raw.and_then(|v| v.as_array()) else {
        return tags;
    };

    let mut items: Vec<&Value> = arr.iter().collect();
    items.sort_by(|a, b| {
        let a_count = a.get("galgameCount").and_then(|v| v.as_i64()).unwrap_or(0);
        let b_count = b.get("galgameCount").and_then(|v| v.as_i64()).unwrap_or(0);
        b_count.cmp(&a_count)
    });

    for item in items {
        if let Some(s) = item.as_str() {
            push_unique(&mut tags, s.trim());
        } else if item.is_object() {
            let spoiler = item
                .get("spoilerLevel")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            if spoiler > 1 {
                continue;
            }
            if let Some(name) = pick_zh_first_text(item.get("name")) {
                push_unique(&mut tags, &name);
            }
        }
        if tags.len() >= MAX_TAGS {
            break;
        }
    }
    tags
}

fn extract_release_date(value: &Value) -> Option<String> {
    value
        .get("releaseDate")
        .or_else(|| value.get("released"))
        .or_else(|| value.get("created"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn extract_year(date: &str) -> Option<u32> {
    let digits: String = date
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(4)
        .collect();
    if digits.len() != 4 {
        return None;
    }
    let year = digits.parse::<u32>().ok()?;
    (1970..=2100).contains(&year).then_some(year)
}

fn extract_str_array(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn extract_image_array(value: &Value, key: &str, base_url: &str) -> Vec<String> {
    let Some(arr) = value.get(key).and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|item| {
            if let Some(s) = item.as_str() {
                return resolve_url(base_url, s);
            }
            for k in ["url", "src", "image", "cover", "full", "mini"] {
                if let Some(s) = item.get(k).and_then(|v| v.as_str()) {
                    return resolve_url(base_url, s);
                }
            }
            None
        })
        .collect()
}

fn extract_developer(value: &Value) -> Option<String> {
    if let Some(dev) = value.get("developer").and_then(|v| v.as_str()) {
        let trimmed = dev.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let official = value.get("official")?.as_array()?;
    let devs: Vec<String> = official
        .iter()
        .filter(|entry| {
            entry
                .get("category")
                .and_then(|v| v.as_str())
                .map(|c| {
                    matches!(
                        c.to_ascii_lowercase().as_str(),
                        "brand" | "developer" | "maker" | "circle"
                    )
                })
                .unwrap_or(true)
        })
        .filter_map(|entry| entry.get("name").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    (!devs.is_empty()).then(|| devs.join("/"))
}

fn extract_age_rating(value: &Value) -> Option<String> {
    let content_limit = value.get("contentLimit").and_then(|v| v.as_str());
    let age_limit = value.get("ageLimit").and_then(|v| v.as_str());
    if content_limit == Some("nsfw") || age_limit.is_some_and(|a| a.eq_ignore_ascii_case("r18")) {
        Some("R18".to_string())
    } else {
        age_limit
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

fn element_text(el: ElementRef<'_>) -> String {
    el.text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn select_meta(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    doc.select(&sel)
        .next()?
        .value()
        .attr("content")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn select_first_text(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    doc.select(&sel).map(element_text).find(|s| !s.is_empty())
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    if !values.iter().any(|v| v.eq_ignore_ascii_case(trimmed)) {
        values.push(trimmed.to_string());
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    struct SequenceResponder {
        calls: Arc<AtomicUsize>,
        responses: Vec<ResponseTemplate>,
    }

    impl Respond for SequenceResponder {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            let idx = self.calls.fetch_add(1, Ordering::SeqCst);
            self.responses[idx.min(self.responses.len() - 1)].clone()
        }
    }

    #[test]
    fn parse_search_json_prefers_chinese_fields_and_resolves_cover() {
        let body = r#"{
            "code": 0,
            "data": {
                "items": [
                    {
                        "id": 42,
                        "name": {
                            "ja-jp": "千恋＊万花",
                            "zh-cn": "千恋＊万花（中文）",
                            "en-us": "Senren Banka"
                        },
                        "introduction": {
                            "en-us": "English summary",
                            "zh-cn": "和风奇幻恋爱冒险视觉小说"
                        },
                        "banner": "/img/senren.jpg",
                        "tag": [
                            { "name": "奇幻", "galgameCount": 120, "spoilerLevel": 0 },
                            { "name": "剧透标签", "galgameCount": 999, "spoilerLevel": 2 },
                            { "name": "恋爱", "galgameCount": 300, "spoilerLevel": 0 }
                        ],
                        "official": [{ "name": "Yuzusoft", "category": "brand" }],
                        "releaseDate": "2016-07-29",
                        "contentLimit": "nsfw"
                    }
                ]
            }
        }"#;

        let results = parse_search_response(body, "https://touchgal.example").unwrap();
        assert_eq!(results.len(), 1);
        let r = &results[0];
        assert_eq!(r.source, "touchgal");
        assert_eq!(r.source_id, "42");
        assert_eq!(r.title, "千恋＊万花（中文）");
        assert_eq!(r.description.as_deref(), Some("和风奇幻恋爱冒险视觉小说"));
        assert_eq!(
            r.cover.as_deref(),
            Some("https://touchgal.example/img/senren.jpg")
        );
        assert_eq!(r.tags, vec!["恋爱", "奇幻"]);
        assert_eq!(r.release_year, Some(2016));
        let detail = r.detail.as_ref().unwrap();
        assert_eq!(detail.developer.as_deref(), Some("Yuzusoft"));
        assert_eq!(detail.age_rating.as_deref(), Some("R18"));
        assert_eq!(
            detail.homepage.as_deref(),
            Some("https://touchgal.example/galgame/42")
        );
        assert!(detail.aliases.contains(&"Senren Banka".to_string()));
    }

    #[test]
    fn parse_search_html_fallback_extracts_cards() {
        let html = r#"
        <html><body>
          <article class="game-card">
            <a href="/galgame/77">
              <img src="/covers/77.webp" alt="夏空彼方" />
              <h2>夏空彼方</h2>
            </a>
            <p class="summary">温馨夏日校园物语。</p>
            <span class="tag">纯爱</span>
            <span class="tag">治愈</span>
            <time datetime="2020-05-01">2020</time>
          </article>
        </body></html>"#;

        let results = parse_search_response(html, "https://mirror.example").unwrap();
        assert_eq!(results.len(), 1);
        let r = &results[0];
        assert_eq!(r.source, "touchgal");
        assert_eq!(r.source_id, "77");
        assert_eq!(r.title, "夏空彼方");
        assert_eq!(r.description.as_deref(), Some("温馨夏日校园物语。"));
        assert_eq!(
            r.cover.as_deref(),
            Some("https://mirror.example/covers/77.webp")
        );
        assert_eq!(r.tags, vec!["纯爱", "治愈"]);
        assert_eq!(r.release_year, Some(2020));
    }

    #[test]
    fn parse_search_detects_cloudflare_challenge() {
        let html = "<!doctype html><html><title>Just a moment...</title><body>cf-browser-verification challenge-platform</body></html>";
        let err = parse_search_response(html, "https://touchgal.example").unwrap_err();
        assert!(err.contains("Cloudflare"), "unexpected err: {err}");
    }

    #[test]
    fn parse_detail_html_extracts_meta_fields() {
        let html = r#"
        <html>
          <head>
            <meta property="og:title" content="星空列车与白的旅行" />
            <meta property="og:description" content="一段奇妙的列车之旅。" />
            <meta property="og:image" content="/img/train.png" />
          </head>
          <body><span class="tag">悬疑</span></body>
        </html>"#;

        let r = parse_detail_response(html, "https://touchgal.example", "88").unwrap();
        assert_eq!(r.title, "星空列车与白的旅行");
        assert_eq!(r.description.as_deref(), Some("一段奇妙的列车之旅。"));
        assert_eq!(
            r.cover.as_deref(),
            Some("https://touchgal.example/img/train.png")
        );
        assert_eq!(r.tags, vec!["悬疑"]);
        assert_eq!(r.source_id, "88");
    }

    #[tokio::test]
    async fn search_retries_429_and_enriches_detail() {
        let server = MockServer::start().await;
        let calls = Arc::new(AtomicUsize::new(0));
        Mock::given(method("GET"))
            .and(path("/api/search"))
            .respond_with(SequenceResponder {
                calls: calls.clone(),
                responses: vec![
                    ResponseTemplate::new(429),
                    ResponseTemplate::new(200).set_body_string(
                        r#"{"code":0,"data":{"items":[{"id":12,"name":{"zh-cn":"测试作品"},"introduction":{"zh-cn":"简短简介"}}]}}"#,
                    ),
                ],
            })
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/galgame/12"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                r#"{"code":0,"data":{"id":12,"name":{"zh-cn":"测试作品"},"markdown":{"zh-cn":"完整中文详情介绍"},"tag":[{"name":"剧情","galgameCount":50}],"banner":"/b.jpg"}}"#,
            ))
            .mount(&server)
            .await;

        let results = search_with_backoff(&server.uri(), "测试", 3, Duration::from_millis(10))
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2, "429 后应重试一次并成功");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].description.as_deref(), Some("完整中文详情介绍"));
        assert_eq!(results[0].tags, vec!["剧情"]);
    }

    #[tokio::test]
    async fn search_retries_500_then_returns_api_error() {
        let server = MockServer::start().await;
        let calls = Arc::new(AtomicUsize::new(0));
        Mock::given(method("GET"))
            .and(path("/api/search"))
            .respond_with(SequenceResponder {
                calls: calls.clone(),
                responses: vec![ResponseTemplate::new(500).set_body_string("upstream error")],
            })
            .mount(&server)
            .await;

        let err = search_with_backoff(&server.uri(), "测试", 3, Duration::from_millis(5))
            .await
            .unwrap_err();
        assert_eq!(calls.load(Ordering::SeqCst), 3, "500 应达到重试上限");
        assert!(matches!(err, ScrapeError::Api { status: 500, .. }));
    }

    #[tokio::test]
    async fn search_falls_back_to_search_item_when_detail_returns_404() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                r#"{"code":0,"data":{"items":[{"id":9,"name":{"zh-cn":"无详情作品"},"introduction":{"zh-cn":"搜索简介"}}]}}"#,
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/galgame/9"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let results = search_with_backoff(&server.uri(), "无详情", 2, Duration::from_millis(5))
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "无详情作品");
        assert_eq!(results[0].description.as_deref(), Some("搜索简介"));
    }
}
