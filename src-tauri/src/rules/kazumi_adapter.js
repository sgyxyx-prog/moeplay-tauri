// ============================================================
// kazumi 规则适配层（内嵌于每个由 KazumiRules 转换的规则文件）
// DOM 结构（Rust scraper 解析，JSON.parse(r.dom)）：
//   元素: {t: 标签, a: {属性}, c: [子节点]}
//   文本: {x: 文本}
// ============================================================

function kzParse(expr) {
  var s = (expr || '').trim();
  if (s.indexOf('//') === 0) s = s.slice(2);
  else if (s.indexOf('/') === 0) s = s.slice(1);
  var steps = [];
  s.split('/').forEach(function (seg) {
    seg = seg.trim();
    if (!seg) return;
    if (seg === 'text()') { steps.push({ text: true }); return; }
    var m = /^([a-zA-Z0-9_*]+)(?:\[(\d+)\])?$/.exec(seg);
    if (!m) return;
    steps.push({ tag: m[1].toLowerCase(), idx: m[2] ? parseInt(m[2], 10) : 0 });
  });
  return steps;
}

function kzChildren(node) { return node && node.c ? node.c : []; }
function kzTag(node) { return node && node.t ? node.t.toLowerCase() : ''; }

// 在 subtree 内按 step 匹配（兄弟组语义：每个父节点下第 idx 个 tag 匹配子节点）
function kzStep(subtree, step) {
  var out = [];
  var stack = [subtree];
  while (stack.length) {
    var n = stack.pop();
    var cs = kzChildren(n);
    var cnt = 0;
    for (var i = 0; i < cs.length; i++) {
      var c = cs[i];
      if (step.tag === '*' || kzTag(c) === step.tag) {
        cnt++;
        if (!step.idx || cnt === step.idx) out.push(c);
      }
    }
    for (var j = 0; j < cs.length; j++) stack.push(cs[j]);
  }
  return out;
}

// 相对 from 的 XPath 查询；expr 以 // 开头时从 from 子树全局匹配，
// 以 / 开头时只匹配 from 的直接子节点。返回匹配节点数组。
// 原生 XPath 引擎可用时，from 可以是节点片段 HTML 字符串，直接走完整
// XPath 1.0 子集（contains / starts-with / 多谓词 / ancestor / 并集）。
// 对象参数是给不含原生引擎的旧调用方和单元测试用的轻量回退。
function kzXPath(from, expr) {
  if (typeof from === 'string' || (from && from.html !== undefined && typeof __moe_xpath_fragment === 'function')) {
    if (typeof __moe_xpath_fragment !== 'function') return [];
    var source = typeof from === 'string' ? from : (from.html || '');
    if (!source) return [];
    return JSON.parse(__moe_xpath_fragment(source, expr));
  }
  var steps = kzParse(expr);
  if (!steps.length) return [];
  var abs = (expr || '').trim().indexOf('/') === 0 && (expr || '').trim().indexOf('//') !== 0;
  var nodes = abs ? kzChildren(from) : kzStep(from, steps[0]);
  for (var s = 1; s < steps.length; s++) {
    var step = steps[s];
    if (step.text) {
      // text() 必须是最后一段
      var txt = [];
      for (var i = 0; i < nodes.length; i++) {
        var t = '';
        var cs = kzChildren(nodes[i]);
        for (var j = 0; j < cs.length; j++) if (cs[j].x !== undefined) t += cs[j].x;
        txt.push(t.trim());
      }
      return txt;
    }
    var next = [];
    for (var k = 0; k < nodes.length; k++) {
      var found = kzStep(nodes[k], step);
      for (var f = 0; f < found.length; f++) next.push(found[f]);
    }
    nodes = next;
  }
  return nodes;
}

// 对完整 HTML 文档执行第一个 XPath（searchList / chapterRoads）。
function kzXPathDocument(html, expr) {
  if (typeof __moe_xpath !== 'function') return [];
  return JSON.parse(__moe_xpath(html, expr));
}

function kzXPath1(from, expr) {
  var r = kzXPath(from, expr);
  return r.length ? r[0] : null;
}

// 节点直接文本
function kzText(node) {
  if (!node) return '';
  if (node.x !== undefined) return String(node.x).replace(/\s+/g, ' ').trim();
  var t = '';
  var cs = kzChildren(node);
  for (var i = 0; i < cs.length; i++) if (cs[i].x !== undefined) t += cs[i].x;
  return t.replace(/\s+/g, ' ').trim();
}

// href 提取（兼容 /@attr 末步与 data-href/data-url/src 回退）
function kzHref(node) {
  if (!node) return '';
  if (node.t === '#attr') return String(node.x || '').trim();
  if (!node.a) return '';
  return node.a.href || node.a['data-href'] || node.a['data-url'] || node.a.src || '';
}

// 相对 URL → 绝对
function kzAbs(base, u) {
  u = (u || '').trim();
  if (!u) return '';
  if (u.indexOf('http') === 0) return u;
  if (u.indexOf('//') === 0) return (base.indexOf('https') === 0 ? 'https:' : 'http:') + u;
  if (u.indexOf('/') === 0) {
    var m = /^(https?:\/\/[^\/]+)/.exec(base);
    return m ? m[1] + u : u;
  }
  var slash = base.lastIndexOf('/');
  return base.slice(0, slash + 1) + u;
}

// 通用播放页解析：video/source/embed src → 直链 → 苹果CMS player_aaaa 解密
// → iframe 递归一层
function kzParsePage(url, depth, headers) {
  if (depth > 2) return { urls: [], kind: 'video' };
  return fetch(url, { headers: headers }).then(function (r) {
    if (r.status !== 200) return { urls: [], kind: 'video' };
    var html = r.body || '';
    var found = [];
    var m;
    var re1 = /<(?:video|source|embed)[^>]+src=["']([^"']+)["']/gi;
    while ((m = re1.exec(html)) !== null) found.push(m[1]);
    var re2 = /https?:\/\/[^"'\s<>]+?\.(?:m3u8|mp4|flv|webm)(?:\?[^"'\s<>]*)?/gi;
    while ((m = re2.exec(html)) !== null) found.push(m[0]);
    var re3 = /<(?:video|source)[^>]+src=["'](\/[^"']+)["']/gi;
    while ((m = re3.exec(html)) !== null) found.push(kzAbs(url, m[1]));

    // 苹果CMS player_aaaa JSON（encrypt 字段：0=明文 1=简单 2=偏移混淆）
    var pm = /var\s+player_aaaa\s*=\s*(\{.*?\});/i.exec(html);
    if (pm) {
      try {
        var pd = JSON.parse(pm[1]);
        var pu = pd.url || '';
        if (pu) {
          if (pu.indexOf('http') === 0 || pu.indexOf('.m3u8') >= 0 || pu.indexOf('.mp4') >= 0) {
            found.push(pu);
          } else {
            var dec = kzTryDecode(pu);
            if (dec) found.push(dec);
          }
        }
      } catch (e) { /* player_aaaa 解析失败忽略 */ }
    }

    if (found.length) {
      var uniq = [];
      for (var i = 0; i < found.length; i++) {
        var u = found[i];
        if (u.indexOf('http') !== 0) u = kzAbs(url, u);
        if (uniq.indexOf(u) < 0) uniq.push(u);
      }
      return { urls: uniq, kind: 'video' };
    }
    var ifre = /<iframe[^>]+src=["']([^"']+)["']/i.exec(html);
    if (ifre) return kzParsePage(kzAbs(url, ifre[1]), depth + 1, headers);
    return { urls: [], kind: 'video' };
  }).catch(function () { return { urls: [], kind: 'video' }; });
}

// 苹果CMS 播放地址解密尝试：明文 → base64 → 反转+base64 → 字符偏移(1..3)+base64
function kzTryDecode(s) {
  var candidates = [s, s.split('').reverse().join('')];
  var shifts = [0, 1, 2, 3];
  for (var i = 0; i < candidates.length; i++) {
    for (var j = 0; j < shifts.length; j++) {
      var t = candidates[i];
      if (shifts[j] > 0) {
        var arr = [];
        for (var k = 0; k < t.length; k++) arr.push(String.fromCharCode(t.charCodeAt(k) - shifts[j]));
        t = arr.join('');
      }
      try {
        var dec = decodeURIComponent(escape(atob(t.replace(/-/g, '+').replace(/_/g, '/'))));
        if (dec.indexOf('http') === 0 || dec.indexOf('.m3u8') >= 0 || dec.indexOf('.mp4') >= 0) {
          return dec;
        }
      } catch (e) { /* 该变体失败，尝试下一个 */ }
    }
  }
  return null;
}

// ============================================================
// Kazumi JSON API 规则适配（searchMode / chapterMode = "api"）
// 与 anime.rs 的旧 API 规则执行器保持一致：支持模板变量、JSONPath 子集、
// GET/POST、JSON/Form、嵌套/分隔章节与 episodePage 模板。
// ============================================================

function kzApiErrorMessage(e) {
  return e && e.message ? e.message : String(e);
}

function kzApiEncode(text) {
  return encodeURIComponent(String(text === undefined || text === null ? '' : text))
    .replace(/[!'()*]/g, function (c) {
      return '%' + c.charCodeAt(0).toString(16).toUpperCase();
    });
}

function kzApiJsonText(value) {
  if (value === undefined || value === null) return '';
  if (typeof value === 'string') return value;
  return JSON.stringify(value);
}

function kzApiTemplate(input, vars, encode) {
  input = String(input === undefined || input === null ? '' : input);
  var out = '';
  var i = 0;
  while (i < input.length) {
    var ch = input.charAt(i);
    if (ch === '@') {
      var previous = i > 0 ? input.charAt(i - 1) : '';
      if (!/[A-Za-z0-9_]/.test(previous)) {
        var end = i + 1;
        if (end < input.length && /[A-Za-z_]/.test(input.charAt(end))) {
          end++;
          while (end < input.length && /[A-Za-z0-9_]/.test(input.charAt(end))) end++;
          var name = input.slice(i + 1, end);
          if (vars === null || !Object.prototype.hasOwnProperty.call(vars, name)) {
            throw new Error('缺少模板变量 @' + name);
          }
          var text = kzApiJsonText(vars[name]);
          out += encode ? kzApiEncode(text) : text;
          i = end;
          continue;
        }
      }
    }
    out += ch;
    i++;
  }
  return out;
}

function kzApiValue(value, vars) {
  if (typeof value === 'string') {
    if (value.length > 1 && value.charAt(0) === '@' && /^[A-Za-z_][A-Za-z0-9_]*$/.test(value.slice(1))) {
      var name = value.slice(1);
      if (!Object.prototype.hasOwnProperty.call(vars, name)) {
        throw new Error('缺少模板变量 @' + name);
      }
      return vars[name];
    }
    return kzApiTemplate(value, vars, false);
  }
  if (Array.isArray(value)) {
    var items = [];
    for (var i = 0; i < value.length; i++) items.push(kzApiValue(value[i], vars));
    return items;
  }
  if (value && typeof value === 'object') {
    var out = {};
    var keys = Object.keys(value);
    for (var k = 0; k < keys.length; k++) out[keys[k]] = kzApiValue(value[keys[k]], vars);
    return out;
  }
  return value;
}

function kzJsonPathTokens(path) {
  path = String(path === undefined || path === null ? '' : path).trim();
  if (!path || path === '$') return [];
  var invalid = function () { return new Error('invalid JSON path: ' + path); };
  if (path.charAt(0) !== '$') throw invalid();
  var tokens = [];
  var i = 1;
  while (i < path.length) {
    var ch = path.charAt(i);
    if (ch === '.') {
      i++;
      if (path.charAt(i) === '*') {
        tokens.push({ wildcard: true });
        i++;
        continue;
      }
      var start = i;
      while (i < path.length && path.charAt(i) !== '.' && path.charAt(i) !== '[') i++;
      if (start === i) throw invalid();
      var key = path.slice(start, i).trim();
      if (!key) throw invalid();
      tokens.push({ key: key });
    } else if (ch === '[') {
      i++;
      var begin = i;
      var quote = '';
      var escaped = false;
      while (i < path.length) {
        var c = path.charAt(i);
        if (escaped) {
          escaped = false;
        } else if (c === '\\' && quote) {
          escaped = true;
        } else if (quote) {
          if (c === quote) quote = '';
        } else if (c === '"' || c === "'") {
          quote = c;
        } else if (c === ']') {
          break;
        }
        i++;
      }
      if (i >= path.length) throw invalid();
      var content = path.slice(begin, i).trim();
      i++;
      if (content === '*') {
        tokens.push({ wildcard: true });
      } else if (content.length >= 2 && (content.charAt(0) === "'" || content.charAt(0) === '"') && content.charAt(content.length - 1) === content.charAt(0)) {
        var q = content.charAt(0);
        var inner = content.slice(1, -1);
        if (inner.indexOf(q) >= 0) throw invalid();
        var unescaped = '';
        for (var j = 0; j < inner.length; j++) {
          if (inner.charAt(j) === '\\') {
            j++;
            if (j >= inner.length) throw invalid();
            unescaped += inner.charAt(j);
          } else {
            unescaped += inner.charAt(j);
          }
        }
        tokens.push({ key: unescaped });
      } else {
        if (!/^\d+$/.test(content)) throw invalid();
        tokens.push({ index: parseInt(content, 10) });
      }
    } else {
      throw invalid();
    }
  }
  return tokens;
}

function kzJsonSelect(value, path) {
  var tokens = kzJsonPathTokens(path);
  var current = [value];
  for (var t = 0; t < tokens.length; t++) {
    var token = tokens[t];
    var next = [];
    for (var i = 0; i < current.length; i++) {
      var candidate = current[i];
      if (token.key !== undefined) {
        if (candidate && typeof candidate === 'object' && !Array.isArray(candidate) &&
            Object.prototype.hasOwnProperty.call(candidate, token.key)) {
          next.push(candidate[token.key]);
        }
      } else if (token.index !== undefined) {
        if (Array.isArray(candidate) && token.index < candidate.length) next.push(candidate[token.index]);
      } else if (Array.isArray(candidate)) {
        for (var j = 0; j < candidate.length; j++) next.push(candidate[j]);
      } else if (candidate && typeof candidate === 'object') {
        var keys = Object.keys(candidate);
        for (var k = 0; k < keys.length; k++) next.push(candidate[keys[k]]);
      }
    }
    current = next;
  }
  return current;
}

function kzJsonScalar(value, path) {
  try {
    var matches = kzJsonSelect(value, path);
    if (!matches.length) return null;
    return kzApiJsonText(matches[0]).trim();
  } catch (e) {
    return null;
  }
}

function kzApiJoin(base, raw) {
  base = String(base || '');
  raw = String(raw || '');
  if (!raw) return base;
  if (/^https?:\/\//i.test(raw)) return raw;
  if (raw.indexOf('//') === 0) {
    var scheme = /^(https?):\/\//i.exec(base);
    return (scheme ? scheme[1] : 'https') + ':' + raw;
  }
  if (raw.charAt(0) === '/') {
    var origin = /^(https?:\/\/[^\/]+)/i.exec(base);
    return origin ? origin[1] + raw : raw;
  }
  return base.replace(/\/+$/, '') + '/' + raw.replace(/^\/+/, '');
}

function kzApiNormalizeUrl(base, raw) {
  raw = String(raw === undefined || raw === null ? '' : raw).trim();
  if (!raw) return '';
  var joined = kzApiJoin(base, raw);
  var bm = /^(https?):\/\/([^\/?#]+)/i.exec(String(base || '').trim());
  var jm = /^(https?):\/\/([^\/?#]+)/i.exec(joined);
  if (bm && jm && bm[1].toLowerCase() === 'https' && jm[1].toLowerCase() === 'http' &&
      bm[2].toLowerCase() === jm[2].toLowerCase()) {
    joined = 'https://' + joined.slice(7);
  }
  return joined;
}

function kzApiSourceFromUrl(url) {
  var m = /(?:^|[#&])moeplay-kz-source=([^&#]*)/.exec(String(url || ''));
  if (!m) return '';
  try { return decodeURIComponent(m[1]); } catch (e) { return m[1]; }
}

function kzApiDetailFromUrl(url) {
  var title = '未知';
  var m = /(?:^|[#&])moeplay-kz-title=([^&#]*)/.exec(String(url || ''));
  if (m) {
    try { title = decodeURIComponent(m[1]) || '未知'; } catch (e) { title = m[1] || '未知'; }
  }
  return { title: title, cover: null, description: null, extra: {} };
}

function kzApiRequest(request, variables, common) {
  var method = String(request && request.method ? request.method : 'GET').trim().toUpperCase();
  if (method !== 'GET' && method !== 'POST') throw new Error('unsupported API request method: ' + method);
  var rawUrl = String(request && request.url ? request.url : '').trim();
  if (!rawUrl) throw new Error('API 请求 URL 不能为空');
  var url = kzApiTemplate(rawUrl, variables, true);
  if (!/^https?:\/\//i.test(url)) throw new Error('API 请求 URL 无效: ' + url);

  var query = request.query || {};
  var queryKeys = Object.keys(query);
  var hash = '';
  if (queryKeys.length) {
    var hashIndex = url.indexOf('#');
    if (hashIndex >= 0) { hash = url.slice(hashIndex); url = url.slice(0, hashIndex); }
    var pairs = [];
    for (var q = 0; q < queryKeys.length; q++) {
      var qkey = kzApiTemplate(queryKeys[q], variables, false);
      var qvalue = kzApiValue(query[queryKeys[q]], variables);
      pairs.push(kzApiEncode(qkey) + '=' + kzApiEncode(kzApiJsonText(qvalue)));
    }
    if (pairs.length) url += (url.indexOf('?') >= 0 ? '&' : '?') + pairs.join('&');
    url += hash;
  }

  var headers = {};
  var configuredHeaders = request.headers || {};
  var headerNames = Object.keys(configuredHeaders);
  for (var h = 0; h < headerNames.length; h++) {
    var headerName = kzApiTemplate(headerNames[h], variables, false);
    var headerValue = kzApiTemplate(String(configuredHeaders[headerNames[h]]), variables, false);
    headers[headerName] = headerValue;
  }
  var hasHeader = function (name) {
    var lower = name.toLowerCase();
    for (var i = 0; i < Object.keys(headers).length; i++) {
      if (Object.keys(headers)[i].toLowerCase() === lower) return true;
    }
    return false;
  };
  if (common && common.userAgent && !hasHeader('user-agent')) headers['User-Agent'] = common.userAgent;
  if (common && common.referer && !hasHeader('referer')) headers['Referer'] = common.referer;

  var options = { method: method, headers: headers };
  var bodyType = String(request.bodyType || '').trim().toLowerCase();
  if (method === 'POST' && bodyType && bodyType !== 'none') {
    if (request.body === undefined || request.body === null) throw new Error('API POST 请求缺少 body');
    var body = kzApiValue(request.body, variables);
    if (bodyType === 'json') {
      if (!hasHeader('content-type')) headers['Content-Type'] = 'application/json';
      options.body = JSON.stringify(body);
    } else if (bodyType === 'form') {
      if (!body || typeof body !== 'object' || Array.isArray(body)) {
        throw new Error('API form 请求的 body 必须是对象');
      }
      if (!hasHeader('content-type')) headers['Content-Type'] = 'application/x-www-form-urlencoded';
      var bodyKeys = Object.keys(body);
      var form = [];
      for (var b = 0; b < bodyKeys.length; b++) {
        form.push(kzApiEncode(bodyKeys[b]) + '=' + kzApiEncode(kzApiJsonText(body[bodyKeys[b]])));
      }
      options.body = form.join('&');
    } else {
      throw new Error('unsupported API body type: ' + bodyType);
    }
  }

  return Promise.resolve().then(function () {
    return fetch(url, options);
  }).then(function (r) {
    if (!r || r.status < 200 || r.status >= 300) {
      throw new Error('API source returned HTTP ' + (r ? r.status : 'unknown'));
    }
    var text = r.body === undefined || r.body === null ? '' : String(r.body);
    try {
      return JSON.parse(text);
    } catch (e) {
      throw new Error('API source JSON is invalid: ' + kzApiErrorMessage(e));
    }
  });
}

function kzApiEpisodeUrl(config, variables, rawUrl, roadIndex, episodeIndex) {
  if (!config.episodePage) return kzApiNormalizeUrl(config.baseUrl, rawUrl);
  var page = config.episodePage;
  if (!String(page.url || '').trim()) throw new Error('播放页地址模板不能为空');
  var vars = {};
  var baseVars = Object.keys(variables);
  for (var v = 0; v < baseVars.length; v++) vars[baseVars[v]] = variables[baseVars[v]];
  vars.episodeUrl = String(rawUrl === undefined || rawUrl === null ? '' : rawUrl);
  vars.roadIndex = roadIndex;
  vars.roadNumber = roadIndex + 1;
  vars.episodeIndex = episodeIndex;
  vars.episodeNumber = episodeIndex + 1;
  var rendered = kzApiTemplate(String(page.url).trim(), vars, true);
  var joined = kzApiJoin(config.baseUrl, rendered);
  var hash = '';
  var hi = joined.indexOf('#');
  if (hi >= 0) { hash = joined.slice(hi); joined = joined.slice(0, hi); }
  var basePart = joined;
  var existing = [];
  var qi = joined.indexOf('?');
  if (qi >= 0) {
    basePart = joined.slice(0, qi);
    var qs = joined.slice(qi + 1).split('&');
    for (var q = 0; q < qs.length; q++) {
      if (!qs[q]) continue;
      var eq = qs[q].indexOf('=');
      var rawKey = eq >= 0 ? qs[q].slice(0, eq) : qs[q];
      var key;
      try { key = decodeURIComponent(rawKey.replace(/\+/g, ' ')); } catch (e) { key = rawKey; }
      existing.push({ key: key, raw: qs[q] });
    }
  }
  var extraQuery = page.query || {};
  var extraKeys = Object.keys(extraQuery);
  for (var e = 0; e < extraKeys.length; e++) {
    var renderedKey = kzApiTemplate(extraKeys[e], vars, false);
    var renderedValue = kzApiJsonText(kzApiValue(extraQuery[extraKeys[e]], vars));
    var filtered = [];
    for (var f = 0; f < existing.length; f++) if (existing[f].key !== renderedKey) filtered.push(existing[f]);
    existing = filtered;
    existing.push({ key: renderedKey, raw: kzApiEncode(renderedKey) + '=' + kzApiEncode(renderedValue) });
  }
  var merged = basePart;
  if (existing.length) {
    var parts = [];
    for (var p = 0; p < existing.length; p++) parts.push(existing[p].raw);
    merged += '?' + parts.join('&');
  }
  return kzApiNormalizeUrl(config.baseUrl, merged + hash);
}

function kzApiSearch(config, keyword, page) {
  var pageNum = Number(page);
  var vars = {
    keyword: String(keyword === undefined || keyword === null ? '' : keyword),
    page: Number.isFinite(pageNum) && pageNum > 0 ? Math.floor(pageNum) : 1
  };
  return kzApiRequest(config.request, vars, config).then(function (body) {
    var list = kzJsonSelect(body, config.listPath);
    var out = [];
    for (var i = 0; i < list.length && out.length < 60; i++) {
      var name = kzJsonScalar(list[i], config.namePath) || '';
      var raw = kzJsonScalar(list[i], config.sourcePath) || '';
      if (!name.trim() || !raw.trim()) continue;
      var template = String(config.sourceTemplate || '').trim();
      var source = template ? template.split('@source').join(kzApiEncode(raw)) : raw;
      source = kzApiNormalizeUrl(config.baseUrl, source);
      if (!source) continue;
      var sep = source.indexOf('#') >= 0 ? '&' : '#';
      var url = source + sep + 'moeplay-kz-source=' + kzApiEncode(raw) +
        '&moeplay-kz-title=' + kzApiEncode(name);
      out.push({ title: name, url: url, cover: '', extra: { source: raw } });
    }
    return out;
  });
}

function kzApiChapters(config, detailUrl) {
  var source = kzApiSourceFromUrl(detailUrl);
  if (!source) throw new Error('详情链接缺少来源标识，无法请求章节 API');
  var variables = { source: source };
  return kzApiRequest(config.request, variables, config).then(function (body) {
    var variableNames = Object.keys(config.variables || {});
    for (var v = 0; v < variableNames.length; v++) {
      var variableName = variableNames[v];
      var matches = kzJsonSelect(body, config.variables[variableName]);
      var found = null;
      for (var m = 0; m < matches.length; m++) {
        if (matches[m] !== null && matches[m] !== undefined) { found = matches[m]; break; }
      }
      if (found === null) {
        throw new Error('章节响应变量 ' + variableName + ' 未匹配到值: ' + config.variables[variableName]);
      }
      variables[variableName] = found;
    }

    var format = String(config.format || '').trim().toLowerCase() || 'nested';
    var out = [];
    var push = function (title, rawUrl, roadIndex, episodeIndex) {
      if (out.length >= 500) return;
      var url = kzApiEpisodeUrl(config, variables, rawUrl, roadIndex, episodeIndex);
      if (!url || !url.trim()) return;
      var index = out.length + 1;
      out.push({ id: String(index), title: title, url: url, index: index });
    };
    if (format === 'delimited') {
      var roadSeparator = config.roadSeparator === undefined ? '$$$' : config.roadSeparator;
      var episodeSeparator = config.episodeSeparator === undefined ? '#' : config.episodeSeparator;
      var fieldSeparator = config.fieldSeparator === undefined ? '$' : config.fieldSeparator;
      if (!roadSeparator || !episodeSeparator || !fieldSeparator) throw new Error('章节分隔符不能为空');
      var roadNames = kzJsonScalar(body, config.roadNamesPath) || '';
      var roadText = kzJsonScalar(body, config.roadEpisodesPath) || '';
      if (!roadText) return out;
      var roads = roadText.split(roadSeparator);
      for (var ri = 0; ri < roads.length; ri++) {
        var entries = roads[ri].split(episodeSeparator);
        for (var ei = 0; ei < entries.length; ei++) {
          var entry = entries[ei].trim();
          if (!entry) continue;
          var separator = entry.indexOf(fieldSeparator);
          if (separator < 0) continue;
          var name = entry.slice(0, separator).trim();
          var rawUrl = entry.slice(separator + fieldSeparator.length).trim();
          if (!name) name = '第' + (ei + 1) + '集';
          push(name, rawUrl, ri, ei);
        }
      }
      return out;
    }
    if (format !== 'nested') throw new Error('unsupported API chapter format: ' + config.format);
    var hasRoads = String(config.roadsPath || '').trim() !== '';
    var roadValues = hasRoads ? kzJsonSelect(body, config.roadsPath) : [body];
    for (var r = 0; r < roadValues.length; r++) {
      var episodes = kzJsonSelect(roadValues[r], config.episodesPath);
      for (var e = 0; e < episodes.length; e++) {
        var title = kzJsonScalar(episodes[e], config.episodeNamePath);
        if (title === null) title = '第' + (e + 1) + '集';
        if (!title.trim()) continue;
        var episodeRaw = '';
        if (String(config.episodeUrlPath || '').trim()) {
          episodeRaw = kzJsonScalar(episodes[e], config.episodeUrlPath) || '';
        }
        push(title, episodeRaw, r, e);
      }
    }
    return out;
  });
}
