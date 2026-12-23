// ============================================================
// Mangayomi 规则适配层（运行于 rquickjs 最小沙箱）
// 与 kazumi_adapter.js 保持一致：无 std/os/atob/DOMParser 依赖，
// 所有网络请求必须经由沙箱注入的 fetch 桥接发出。
// DOM 结构（Rust scraper 解析，JSON.parse(r.dom)）：
//   元素: {t: 标签, a: {属性}, c: [子节点]}
//   文本: {x: 文本}
// ============================================================

function myIsSafeUrl(u) {
  if (!u || typeof u !== 'string') return false;
  var s = u.trim().toLowerCase();
  if (!s) return false;
  if (s.indexOf('javascript:') === 0 || s.indexOf('file:') === 0 || s.indexOf('data:') === 0) {
    return false;
  }
  return s.indexOf('http://') === 0 || s.indexOf('https://') === 0;
}

function myAbs(base, u) {
  u = (u === undefined || u === null ? '' : String(u)).trim();
  if (!u) return '';
  var lower = u.toLowerCase();
  if (lower.indexOf('javascript:') === 0 || lower.indexOf('file:') === 0 || lower.indexOf('data:') === 0) {
    return '';
  }
  if (lower.indexOf('http://') === 0 || lower.indexOf('https://') === 0) return u;
  base = (base || '').trim();
  if (u.indexOf('//') === 0) {
    return (base.toLowerCase().indexOf('https://') === 0 ? 'https:' : 'http:') + u;
  }
  if (u.indexOf('/') === 0) {
    var m = /^(https?:\/\/[^\/]+)/i.exec(base);
    return m ? m[1] + u : '';
  }
  if (!myIsSafeUrl(base)) return '';
  var slash = base.lastIndexOf('/');
  var prefix = slash >= 8 ? base.slice(0, slash + 1) : base + '/';
  return prefix + u;
}

function myChildren(node) { return node && node.c ? node.c : []; }
function myTag(node) { return node && node.t ? String(node.t).toLowerCase() : ''; }

function myText(node) {
  if (!node) return '';
  if (node.x !== undefined) return String(node.x);
  var out = '';
  var cs = myChildren(node);
  for (var i = 0; i < cs.length; i++) out += myText(cs[i]);
  return out;
}

function myAttr(node, name) {
  if (!node || !node.a || !name) return '';
  var v = node.a[name];
  if (v !== undefined && v !== null) return String(v);
  var lower = String(name).toLowerCase();
  for (var k in node.a) {
    if (Object.prototype.hasOwnProperty.call(node.a, k) && k.toLowerCase() === lower) {
      return String(node.a[k]);
    }
  }
  return '';
}

function myOuterHtml(node) {
  if (!node) return '';
  if (node.x !== undefined) return String(node.x);
  var tag = myTag(node);
  var cs = myChildren(node);
  if (!tag || tag === '#root') {
    var rootOut = '';
    for (var r = 0; r < cs.length; r++) rootOut += myOuterHtml(cs[r]);
    return rootOut;
  }
  var attrs = '';
  if (node.a) {
    for (var k in node.a) {
      if (Object.prototype.hasOwnProperty.call(node.a, k)) {
        attrs += ' ' + k + '="' + String(node.a[k]).replace(/"/g, '&quot;') + '"';
      }
    }
  }
  var inner = '';
  for (var i = 0; i < cs.length; i++) inner += myOuterHtml(cs[i]);
  return '<' + tag + attrs + '>' + inner + '</' + tag + '>';
}

function myInnerHtml(node) {
  if (!node || node.x !== undefined) return '';
  var cs = myChildren(node);
  var out = '';
  for (var i = 0; i < cs.length; i++) out += myOuterHtml(cs[i]);
  return out;
}

function myParseCompound(part) {
  var s = (part || '').trim();
  var spec = { tag: '', id: '', classes: [], attrs: [], nth: 0 };
  if (!s || s === '*') return spec;
  var nthMatch = /:nth-child\((\d+)\)/.exec(s);
  if (nthMatch) {
    spec.nth = parseInt(nthMatch[1], 10);
    s = s.replace(nthMatch[0], '');
  } else if (s.indexOf(':first-child') >= 0) {
    spec.nth = 1;
    s = s.replace(':first-child', '');
  }
  s = s.replace(/\[([^\]]+)\]/g, function (_, expr) {
    var eq = /^([a-zA-Z0-9_:\-]+)\s*(\*=|\^=|\$=|=)?\s*(?:["']([^"']*)["']|([^\]]*))?$/.exec(expr.trim());
    if (eq) {
      spec.attrs.push({
        name: eq[1],
        op: eq[2] || '',
        val: eq[3] !== undefined ? eq[3] : (eq[4] !== undefined ? eq[4].trim() : '')
      });
    }
    return '';
  });
  var tagMatch = /^([a-zA-Z][a-zA-Z0-9_\-]*)/.exec(s);
  if (tagMatch) {
    spec.tag = tagMatch[1].toLowerCase();
    s = s.slice(tagMatch[1].length);
  }
  var idMatch = /#([a-zA-Z0-9_\-]+)/.exec(s);
  if (idMatch) spec.id = idMatch[1];
  var classRe = /\.([a-zA-Z0-9_\-]+)/g;
  var cm;
  while ((cm = classRe.exec(s)) !== null) spec.classes.push(cm[1]);
  return spec;
}

function myMatchCompound(node, spec, parentChildren, idxInParent) {
  if (!node || !node.t || node.t === '#root') return false;
  if (spec.tag && myTag(node) !== spec.tag) return false;
  if (spec.id && myAttr(node, 'id') !== spec.id) return false;
  if (spec.classes.length) {
    var cls = (' ' + myAttr(node, 'class') + ' ').replace(/\s+/g, ' ');
    for (var i = 0; i < spec.classes.length; i++) {
      if (cls.indexOf(' ' + spec.classes[i] + ' ') < 0) return false;
    }
  }
  for (var a = 0; a < spec.attrs.length; a++) {
    var cond = spec.attrs[a];
    var av = myAttr(node, cond.name);
    if (!cond.op) {
      if (!node.a || !Object.prototype.hasOwnProperty.call(node.a, cond.name)) return false;
    } else if (cond.op === '=') {
      if (av !== cond.val) return false;
    } else if (cond.op === '*=') {
      if (av.indexOf(cond.val) < 0) return false;
    } else if (cond.op === '^=') {
      if (av.indexOf(cond.val) !== 0) return false;
    } else if (cond.op === '$=') {
      if (av.slice(av.length - cond.val.length) !== cond.val) return false;
    }
  }
  if (spec.nth > 0 && parentChildren) {
    var elemIdx = 0;
    for (var p = 0; p <= idxInParent && p < parentChildren.length; p++) {
      if (parentChildren[p] && parentChildren[p].t) elemIdx++;
    }
    if (elemIdx !== spec.nth) return false;
  }
  return true;
}

function myParseSelectorChain(sel) {
  var normalized = (sel || '').trim().replace(/\s*>\s*/g, ' > ');
  var tokens = normalized.split(/\s+/);
  var steps = [];
  var direct = false;
  for (var i = 0; i < tokens.length; i++) {
    if (!tokens[i]) continue;
    if (tokens[i] === '>') { direct = true; continue; }
    steps.push({ direct: direct, spec: myParseCompound(tokens[i]) });
    direct = false;
  }
  return steps;
}

function myDescendants(node, spec, out) {
  var cs = myChildren(node);
  for (var i = 0; i < cs.length; i++) {
    var c = cs[i];
    if (c && c.t) {
      if (myMatchCompound(c, spec, cs, i)) out.push(c);
      myDescendants(c, spec, out);
    }
  }
}

function mySelectSingle(root, sel) {
  var steps = myParseSelectorChain(sel);
  if (!steps.length) return [];
  var current = [root];
  for (var s = 0; s < steps.length; s++) {
    var step = steps[s];
    var next = [];
    for (var c = 0; c < current.length; c++) {
      if (step.direct) {
        var cs = myChildren(current[c]);
        for (var i = 0; i < cs.length; i++) {
          if (myMatchCompound(cs[i], step.spec, cs, i)) next.push(cs[i]);
        }
      } else {
        myDescendants(current[c], step.spec, next);
      }
    }
    current = [];
    for (var u = 0; u < next.length; u++) {
      if (current.indexOf(next[u]) < 0) current.push(next[u]);
    }
  }
  return current;
}

function mySelect(root, selector) {
  var parts = String(selector || '').split(',');
  var out = [];
  for (var i = 0; i < parts.length; i++) {
    var found = mySelectSingle(root, parts[i]);
    for (var j = 0; j < found.length; j++) {
      if (out.indexOf(found[j]) < 0) out.push(found[j]);
    }
  }
  return out;
}

function myParseDom(input) {
  if (!input) return { t: '#root', c: [] };
  if (typeof input === 'object') return input;
  var s = String(input).trim();
  if (s.charAt(0) === '{') {
    try { return JSON.parse(s); } catch (e) { /* 回退到空树 */ }
  }
  return { t: '#root', c: [] };
}

function MyElement(node) {
  this._node = node || { t: '#root', c: [] };
  this.text = myText(this._node).trim();
  this.outerHtml = myOuterHtml(this._node);
  this.innerHtml = myInnerHtml(this._node);
  this.getHref = myAttr(this._node, 'href');
  this.getSrc = myAttr(this._node, 'src') || myAttr(this._node, 'data-src');
}

MyElement.prototype.attr = function (name) {
  return myAttr(this._node, name);
};

MyElement.prototype.select = function (selector) {
  return mySelect(this._node, selector).map(function (n) { return new MyElement(n); });
};

MyElement.prototype.selectFirst = function (selector) {
  var list = mySelect(this._node, selector);
  return list.length ? new MyElement(list[0]) : null;
};

function MyDocument(domOrNode) {
  MyElement.call(this, myParseDom(domOrNode));
  this.body = this;
}
MyDocument.prototype = Object.create(MyElement.prototype);
MyDocument.prototype.constructor = MyDocument;

function MySharedPreferences() {
  this._store = {};
}
MySharedPreferences.prototype.get = function (k) {
  return Object.prototype.hasOwnProperty.call(this._store, k) ? this._store[k] : null;
};
MySharedPreferences.prototype.set = function (k, v) {
  this._store[k] = v;
};
MySharedPreferences.prototype.getString = function (k, fallback) {
  var v = this.get(k);
  return v !== null && v !== undefined ? String(v) : (fallback || '');
};

function MyClient() {}
MyClient.prototype._request = function (method, url, headers, body) {
  var opts = { method: method, headers: headers || {} };
  if (body !== undefined && body !== null) {
    opts.body = typeof body === 'string' ? body : JSON.stringify(body);
  }
  return fetch(url, opts).then(function (r) {
    return {
      statusCode: r.status,
      status: r.status,
      body: r.body || '',
      headers: r.headers || {},
      dom: r.dom || null
    };
  });
};
MyClient.prototype.get = function (url, headers) {
  return this._request('GET', url, headers, null);
};
MyClient.prototype.post = function (url, headers, body) {
  return this._request('POST', url, headers, body);
};

function MProvider() {
  this.source = {};
  this.supportsLatest = false;
}
MProvider.prototype.getHeaders = function () { return {}; };
MProvider.prototype.getPopular = function () { return Promise.resolve({ list: [], hasNextPage: false }); };
MProvider.prototype.search = function () { return Promise.resolve({ list: [], hasNextPage: false }); };
MProvider.prototype.getDetail = function () { return Promise.resolve({ name: '', chapters: [] }); };
MProvider.prototype.getPageList = function () { return Promise.resolve([]); };
MProvider.prototype.getVideoList = function () { return Promise.resolve([]); };
MProvider.prototype.getHtmlContent = function () { return Promise.resolve(''); };

function myAdaptProvider(provider, opts) {
  var cfg = opts || {};
  var baseUrl = cfg.baseUrl || (provider && provider.source && provider.source.baseUrl) || '';
  var contentType = cfg.contentType || 'manga';

  return {
    search: function (kw, page) {
      return Promise.resolve(provider.search(kw, page || 1, [])).then(function (res) {
        var list = Array.isArray(res) ? res : (res && Array.isArray(res.list) ? res.list : []);
        var out = [];
        for (var i = 0; i < list.length && i < 60; i++) {
          var item = list[i] || {};
          var rawUrl = item.url || item.link || '';
          var safeUrl = myAbs(baseUrl, rawUrl);
          if (!safeUrl) continue;
          var cover = myAbs(baseUrl, item.cover || item.imageUrl || '');
          out.push({
            title: String(item.title || item.name || ''),
            url: safeUrl,
            cover: cover,
            extra: item.extra || {}
          });
        }
        return out;
      });
    },

    detail: function (url) {
      var safeTarget = myAbs(baseUrl, url);
      if (!safeTarget) {
        return Promise.resolve({ title: '', cover: null, description: null, extra: {} });
      }
      return Promise.resolve(provider.getDetail(safeTarget)).then(function (d) {
        d = d || {};
        var cover = myAbs(baseUrl, d.cover || d.imageUrl || '');
        return {
          title: String(d.title || d.name || ''),
          cover: cover || null,
          description: d.description ? String(d.description) : null,
          extra: {
            author: d.author || null,
            status: d.status !== undefined ? d.status : null,
            genres: Array.isArray(d.genre) ? d.genre : (Array.isArray(d.genres) ? d.genres : [])
          }
        };
      });
    },

    chapter: function (detailUrl) {
      var safeTarget = myAbs(baseUrl, detailUrl);
      if (!safeTarget) return Promise.resolve([]);
      return Promise.resolve(provider.getDetail(safeTarget)).then(function (d) {
        var raw = d && Array.isArray(d.chapters) ? d.chapters : [];
        var out = [];
        var seen = {};
        for (var i = 0; i < raw.length && out.length < 500; i++) {
          var ch = raw[i] || {};
          var chUrl = myAbs(baseUrl, ch.url || ch.link || '');
          if (!chUrl || seen[chUrl]) continue;
          seen[chUrl] = true;
          var idx = out.length + 1;
          out.push({
            id: String(ch.id || idx),
            title: String(ch.title || ch.name || ('第' + idx + '话')),
            url: chUrl,
            index: idx
          });
        }
        return out;
      });
    },

    parse: function (chapterUrl) {
      var safeTarget = myAbs(baseUrl, chapterUrl);
      if (!safeTarget) return Promise.resolve({ urls: [], kind: 'text' });

      if (contentType === 'novel') {
        return Promise.resolve(provider.getHtmlContent(safeTarget)).then(function (html) {
          return { urls: html ? [String(html)] : [], kind: 'text' };
        });
      }
      if (contentType === 'anime' || contentType === 'video') {
        return Promise.resolve(provider.getVideoList(safeTarget)).then(function (videos) {
          var list = Array.isArray(videos) ? videos : [];
          var urls = [];
          for (var i = 0; i < list.length; i++) {
            var v = list[i];
            var u = typeof v === 'string' ? v : (v && (v.url || v.originalUrl));
            var safe = myAbs(baseUrl, u);
            if (safe && urls.indexOf(safe) < 0) urls.push(safe);
          }
          return { urls: urls, kind: 'video' };
        });
      }
      return Promise.resolve(provider.getPageList(safeTarget)).then(function (pages) {
        var list = Array.isArray(pages) ? pages : [];
        var urls = [];
        for (var i = 0; i < list.length; i++) {
          var p = list[i];
          var u = typeof p === 'string' ? p : (p && (p.url || p.imageUrl));
          var safe = myAbs(baseUrl, u);
          if (safe && urls.indexOf(safe) < 0) urls.push(safe);
        }
        return { urls: urls, kind: 'images' };
      });
    }
  };
}
