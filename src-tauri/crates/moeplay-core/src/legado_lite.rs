//! Pure Legado JSON schema types, payload validation, and selector parsing helpers.
//!
//! Contains zero URL-crate, HTTP, filesystem, or runtime sandbox dependencies.

use serde::Deserialize;

/// 单次 Legado JSON 最大允许字节数（2 MiB，防超大畸形输入）。
pub const MAX_LEGADO_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;
/// 批量导入最大允许书源条数。
pub const MAX_LEGADO_BATCH_SIZE: usize = 500;

/// 解析后的 Legado 选择器描述（CSS/XPath + 属性提取 + 正则替换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLegadoSelector {
    /// 转换后的 CSS 选择器（若 `is_xpath == true`，保留原始 XPath 表达式）。
    pub css: String,
    /// 提取目标（例如 `text`、`html`、`href`、`src`）。
    pub attr: Option<String>,
    /// 若存在 Legado `.0` / `.-1` 索引片段，记录 0-based 或负索引。
    pub index: Option<i32>,
    /// 是否为 XPath 规则。
    pub is_xpath: bool,
    /// `##pattern##replacement` 清理规则。
    pub replace: Option<(String, String)>,
}

/// Raw Legado JSON book-source schema.
#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegadoSource {
    #[serde(default)]
    pub book_source_name: String,
    #[serde(default)]
    pub book_source_url: String,
    #[serde(default)]
    pub book_source_group: Option<String>,
    #[serde(default)]
    pub search_url: Option<String>,
    #[serde(default)]
    pub header: Option<String>,
    #[serde(default)]
    pub last_update_time: Option<u64>,
    #[serde(default)]
    pub rule_search: Option<LegadoRuleSearch>,
    #[serde(default)]
    pub rule_book_info: Option<LegadoRuleBookInfo>,
    #[serde(default)]
    pub rule_toc: Option<LegadoRuleToc>,
    #[serde(default)]
    pub rule_content: Option<LegadoRuleContent>,
}

#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegadoRuleSearch {
    #[serde(default)]
    pub book_list: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub book_url: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegadoRuleBookInfo {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub intro: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegadoRuleToc {
    #[serde(default)]
    pub chapter_list: Option<String>,
    #[serde(default)]
    pub chapter_name: Option<String>,
    #[serde(default)]
    pub chapter_url: Option<String>,
}

#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegadoRuleContent {
    #[serde(default)]
    pub content: Option<String>,
}

/// Validate size/emptiness and deserialize a single Legado JSON book source.
pub fn parse_legado_source_json(raw: &str) -> Result<LegadoSource, String> {
    if raw.len() > MAX_LEGADO_PAYLOAD_BYTES {
        return Err(format!(
            "Legado 书源体积超过上限 ({} 字节)",
            MAX_LEGADO_PAYLOAD_BYTES
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Legado 书源 JSON 不能为空".into());
    }
    serde_json::from_str(trimmed).map_err(|e| format!("Legado 书源 JSON 解析失败: {e}"))
}

/// Validate size/emptiness/count limits and deserialize a Legado JSON array.
pub fn parse_legado_batch_json(raw: &str) -> Result<Vec<LegadoSource>, String> {
    if raw.len() > MAX_LEGADO_PAYLOAD_BYTES {
        return Err(format!(
            "Legado 批量书源体积超过上限 ({} 字节)",
            MAX_LEGADO_PAYLOAD_BYTES
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Legado 批量书源 JSON 不能为空".into());
    }
    let sources: Vec<LegadoSource> = serde_json::from_str(trimmed)
        .map_err(|e| format!("Legado 批量书源 JSON 必须是数组: {e}"))?;
    if sources.len() > MAX_LEGADO_BATCH_SIZE {
        return Err(format!(
            "Legado 批量书源数量超过上限 ({MAX_LEGADO_BATCH_SIZE})"
        ));
    }
    Ok(sources)
}

/// 将 Legado 选择器（如 `class.foo@text`）直接转换为 CSS 选择器字符串（`.foo`）。
pub fn legado_selector_to_css(expr: &str) -> String {
    parse_legado_selector(expr).css
}

/// 解析完整的 Legado 选择器表达式（含属性提取、索引、XPath 与正则替换）。
pub fn parse_legado_selector(expr: &str) -> ParsedLegadoSelector {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return ParsedLegadoSelector {
            css: String::new(),
            attr: None,
            index: None,
            is_xpath: false,
            replace: None,
        };
    }

    // 剥离尾部 ##pattern##replacement（正则清洗语法）
    let (without_replace, replace) = split_replace(trimmed);
    let body = without_replace.trim();

    // 显式 CSS 前缀：@css:<selector>[@attr]
    if let Some(rest) = body
        .strip_prefix("@css:")
        .or_else(|| body.strip_prefix("@CSS:"))
    {
        let (sel, attr) = split_trailing_attr(rest.trim());
        return ParsedLegadoSelector {
            css: sel.trim().to_string(),
            attr,
            index: None,
            is_xpath: false,
            replace,
        };
    }

    // XPath 规则：@XPath:<expr> 或 // 开头
    if let Some(rest) = body
        .strip_prefix("@XPath:")
        .or_else(|| body.strip_prefix("@xpath:"))
    {
        let (xp, attr) = split_trailing_attr(rest.trim());
        return ParsedLegadoSelector {
            css: xp.trim().to_string(),
            attr,
            index: None,
            is_xpath: true,
            replace,
        };
    }
    if body.starts_with("//") {
        let (xp, attr) = split_trailing_attr(body);
        return ParsedLegadoSelector {
            css: xp.trim().to_string(),
            attr,
            index: None,
            is_xpath: true,
            replace,
        };
    }

    // 默认 Legado 链式语法：class.foo@tag.li.0@a@text
    let parts: Vec<&str> = body
        .split('@')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut attr = None;
    let mut index = None;
    let mut css_segments = Vec::new();

    for (i, part) in parts.iter().enumerate() {
        let is_last = i + 1 == parts.len();
        if is_last && is_attr_token(part) {
            attr = Some((*part).to_string());
            continue;
        }
        let (seg, seg_idx) = convert_segment(part);
        if seg_idx.is_some() {
            index = seg_idx;
        }
        if !seg.is_empty() {
            css_segments.push(seg);
        }
    }

    ParsedLegadoSelector {
        css: css_segments.join(" "),
        attr,
        index,
        is_xpath: false,
        replace,
    }
}

/// Normalize an optional Legado JSON headers string, keeping only valid JSON objects.
pub fn parse_headers_json(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "{}".to_string();
    };
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(s) {
        if val.is_object() {
            return serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string());
        }
    }
    "{}".to_string()
}

/// Serialize a string safely as a JSON string literal for embedding in generated JS.
pub fn json_lit(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn split_replace(expr: &str) -> (&str, Option<(String, String)>) {
    if let Some(pos) = expr.find("##") {
        let head = &expr[..pos];
        let rest = &expr[pos + 2..];
        let mut parts = rest.splitn(2, "##");
        let pattern = parts.next().unwrap_or("").to_string();
        let replacement = parts.next().unwrap_or("").to_string();
        if !pattern.is_empty() {
            return (head, Some((pattern, replacement)));
        }
    }
    (expr, None)
}

fn split_trailing_attr(expr: &str) -> (&str, Option<String>) {
    if let Some(pos) = expr.rfind('@') {
        let candidate = expr[pos + 1..].trim();
        if is_attr_token(candidate) {
            return (&expr[..pos], Some(candidate.to_string()));
        }
    }
    (expr, None)
}

fn is_attr_token(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "text"
            | "textnodes"
            | "owntext"
            | "html"
            | "all"
            | "href"
            | "src"
            | "data-src"
            | "data-original"
            | "alt"
            | "title"
            | "content"
    )
}

fn convert_segment(part: &str) -> (String, Option<i32>) {
    let (body, index) = strip_index_suffix(part);
    if let Some(rest) = body.strip_prefix("class.") {
        let classes: Vec<&str> = rest.split_whitespace().filter(|s| !s.is_empty()).collect();
        if classes.is_empty() {
            return (String::new(), index);
        }
        return (
            classes
                .into_iter()
                .map(|c| format!(".{c}"))
                .collect::<Vec<_>>()
                .join(""),
            index,
        );
    }
    if let Some(rest) = body.strip_prefix("id.") {
        return (format!("#{}", rest.trim()), index);
    }
    if let Some(rest) = body.strip_prefix("tag.") {
        return (rest.trim().to_string(), index);
    }
    if body == "children" {
        return ("*".to_string(), index);
    }
    (body.to_string(), index)
}

fn strip_index_suffix(part: &str) -> (&str, Option<i32>) {
    if let Some(dot) = part.rfind('.') {
        let suffix = &part[dot + 1..];
        let head = &part[..dot];
        // 避免误剥离 `class.foo` / `id.bar` / `tag.a`；仅在后缀是整数且前面非空时剥离。
        if !head.is_empty() && suffix.parse::<i32>().is_ok() {
            return (head, suffix.parse::<i32>().ok());
        }
    }
    (part, None)
}

/// Embedded DOM traversal helper shared by generated Legado rule scripts.
pub const LEGADO_DOM_HELPER_JS: &str = r#"function lgChildren(n){return n&&n.c?n.c:[];}
function lgTag(n){return n&&n.t?String(n.t).toLowerCase():'';}
function lgAttr(n,k){if(!n||!n.a||!k)return '';return n.a[k]!==undefined?String(n.a[k]):'';}
function lgText(n){if(!n)return '';if(n.x!==undefined)return String(n.x);var s='',cs=lgChildren(n);for(var i=0;i<cs.length;i++)s+=lgText(cs[i]);return s;}
function lgAbs(base,u){u=(u||'').trim();if(!u)return '';var l=u.toLowerCase();if(l.indexOf('javascript:')===0||l.indexOf('file:')===0||l.indexOf('data:')===0)return '';if(l.indexOf('http://')===0||l.indexOf('https://')===0)return u;if(u.indexOf('//')===0)return (base.indexOf('https://')===0?'https:':'http:')+u;if(u.indexOf('/')===0){var m=/^(https?:\/\/[^\/]+)/i.exec(base);return m?m[1]+u:'';}var sl=base.lastIndexOf('/');return sl>=8?base.slice(0,sl+1)+u:'';}
function lgMatch(n,tok){if(!n||!n.t||n.t==='#root')return false;if(!tok||tok==='*')return true;var tag='',id='',cls=[];var t=tok.replace(/\[([^\]]+)\]/g,'');var tm=/^([a-zA-Z][a-zA-Z0-9_\-]*)/.exec(t);if(tm){tag=tm[1].toLowerCase();t=t.slice(tm[1].length);}var im=/#([a-zA-Z0-9_\-]+)/.exec(t);if(im)id=im[1];var cm,re=/\.([a-zA-Z0-9_\-]+)/g;while((cm=re.exec(t))!==null)cls.push(cm[1]);if(tag&&lgTag(n)!==tag)return false;if(id&&lgAttr(n,'id')!==id)return false;if(cls.length){var nc=' '+lgAttr(n,'class')+' ';for(var i=0;i<cls.length;i++)if(nc.indexOf(' '+cls[i]+' ')<0)return false;}return true;}
function lgDesc(root,tok,out){var cs=lgChildren(root);for(var i=0;i<cs.length;i++){var c=cs[i];if(c&&c.t){if(lgMatch(c,tok))out.push(c);lgDesc(c,tok,out);}}}
function lgSelect(root,sel){var s=(sel||'').trim();if(!s)return [root];var parts=s.split(/\s+/),cur=[root];for(var p=0;p<parts.length;p++){if(parts[p]==='>')continue;var next=[];for(var c=0;c<cur.length;c++)lgDesc(cur[c],parts[p],next);cur=next;}return cur;}
function lgSelectOne(root,sel){var r=lgSelect(root,sel);return r.length?r[0]:null;}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chained_css_xpath_index_attr_and_replace_selectors() {
        let chained = parse_legado_selector("class.book list@tag.li.0@a@href");
        assert_eq!(chained.css, ".book.list li a");
        assert_eq!(chained.attr.as_deref(), Some("href"));
        assert_eq!(chained.index, Some(0));
        assert!(!chained.is_xpath);

        let replaced = parse_legado_selector("id.content@textNodes##广告\\d+##");
        assert_eq!(replaced.css, "#content");
        assert_eq!(replaced.attr.as_deref(), Some("textNodes"));
        assert_eq!(
            replaced.replace,
            Some(("广告\\d+".to_string(), String::new()))
        );

        let css_prefix = parse_legado_selector("@css:.item > a@title");
        assert_eq!(css_prefix.css, ".item > a");
        assert_eq!(css_prefix.attr.as_deref(), Some("title"));
        assert!(!css_prefix.is_xpath);

        let xpath = parse_legado_selector("//div[@class='c']/a@href");
        assert_eq!(xpath.css, "//div[@class='c']/a");
        assert_eq!(xpath.attr.as_deref(), Some("href"));
        assert!(xpath.is_xpath);

        assert_eq!(legado_selector_to_css("class.foo@text"), ".foo");
    }

    #[test]
    fn validates_source_and_batch_json_limits() {
        assert!(parse_legado_source_json("   ").is_err());
        assert!(parse_legado_batch_json("[]").unwrap().is_empty());

        let single = parse_legado_source_json(
            r#"{"bookSourceName":"Demo","bookSourceUrl":"https://example.com"}"#,
        )
        .unwrap();
        assert_eq!(single.book_source_name, "Demo");

        let oversized = "x".repeat(MAX_LEGADO_PAYLOAD_BYTES + 1);
        assert!(parse_legado_source_json(&oversized).is_err());
        assert!(parse_legado_batch_json(&oversized).is_err());

        let too_many = format!("[{}]", vec!["{}"; MAX_LEGADO_BATCH_SIZE + 1].join(","));
        assert!(parse_legado_batch_json(&too_many).is_err());
    }

    #[test]
    fn parses_headers_json_and_escapes_json_literals() {
        assert_eq!(parse_headers_json(None), "{}");
        assert_eq!(parse_headers_json(Some("[1,2,3]")), "{}");
        assert_eq!(parse_headers_json(Some("not-json")), "{}");
        assert_eq!(
            parse_headers_json(Some(r#"{"Referer":"https://example.com"}"#)),
            r#"{"Referer":"https://example.com"}"#
        );
        assert_eq!(json_lit("a\"b\nc"), r#""a\"b\nc""#);
    }
}
