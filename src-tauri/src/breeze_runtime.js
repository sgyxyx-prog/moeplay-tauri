/* MoeGame QuickJS host adapter for Breeze plugins.
 * Provides the browser-shaped surface used by breeze-plugin-kit bundles:
 * fetch/Response/Headers/URL/URLSearchParams/AbortSignal/timers/base64/Buffer.
 * The only host capability is the audited `__moeplayBreezeRawFetch` bridge. */
(function () {
  'use strict';
  const __rawFetch = globalThis.fetch;

  function __normalizeHeader(k) { return String(k).toLowerCase(); }
  class Headers {
    constructor(init) {
      this._map = new Map();
      if (init instanceof Headers) init.forEach((v, k) => this.append(k, v));
      else if (Array.isArray(init)) init.forEach((p) => this.append(p[0], p[1]));
      else if (init && typeof init === 'object') Object.keys(init).forEach((k) => {
        if (init[k] !== undefined && init[k] !== null) this.append(k, init[k]);
      });
    }
    append(k, v) {
      k = __normalizeHeader(k);
      const old = this._map.get(k);
      this._map.set(k, old === undefined ? String(v) : old + ', ' + String(v));
    }
    set(k, v) { this._map.set(__normalizeHeader(k), String(v)); }
    get(k) { const v = this._map.get(__normalizeHeader(k)); return v === undefined ? null : v; }
    has(k) { return this._map.has(__normalizeHeader(k)); }
    delete(k) { this._map.delete(__normalizeHeader(k)); }
    forEach(cb, self) { this._map.forEach((v, k) => cb.call(self, v, k, this)); }
    keys() { return this._map.keys(); }
    values() { return this._map.values(); }
    entries() { return this._map.entries(); }
    [Symbol.iterator]() { return this._map.entries(); }
    toObject() {
      const out = {};
      this._map.forEach((v, k) => { out[k] = v; });
      return out;
    }
  }

  function __enc(s) {
    return encodeURIComponent(String(s)).replace(/%20/g, '+').replace(/[!'()*]/g, (c) =>
      '%' + c.charCodeAt(0).toString(16).toUpperCase());
  }
  function __dec(s) {
    s = String(s).replace(/\+/g, ' ');
    try { return decodeURIComponent(s); } catch (_) { return s; }
  }
  class URLSearchParams {
    constructor(init) {
      this._pairs = [];
      if (init instanceof URLSearchParams) this._pairs = init._pairs.map((p) => [p[0], p[1]]);
      else if (typeof init === 'string') {
        let s = init.charAt(0) === '?' ? init.slice(1) : init;
        if (s) s.split('&').forEach((part) => {
          if (!part) return;
          const i = part.indexOf('=');
          if (i < 0) this._pairs.push([__dec(part), '']);
          else this._pairs.push([__dec(part.slice(0, i)), __dec(part.slice(i + 1))]);
        });
      } else if (Array.isArray(init)) {
        init.forEach((p) => this._pairs.push([String(p[0]), String(p[1])]));
      } else if (init && typeof init === 'object') {
        for (const k of Object.keys(init)) {
          const v = init[k];
          if (Array.isArray(v)) v.forEach((x) => this.append(k, x));
          else this.append(k, v);
        }
      }
    }
    append(k, v) { this._pairs.push([String(k), String(v)]); }
    delete(k) { k = String(k); this._pairs = this._pairs.filter((p) => p[0] !== k); }
    get(k) { k = String(k); const p = this._pairs.find((x) => x[0] === k); return p ? p[1] : null; }
    getAll(k) { k = String(k); return this._pairs.filter((x) => x[0] === k).map((x) => x[1]); }
    has(k) { k = String(k); return this._pairs.some((x) => x[0] === k); }
    set(k, v) {
      k = String(k); let found = false;
      this._pairs = this._pairs.filter((p) => {
        if (p[0] !== k) return true;
        if (!found) { p[1] = String(v); found = true; return true; }
        return false;
      });
      if (!found) this.append(k, v);
    }
    sort() { this._pairs.sort((a, b) => a[0].localeCompare(b[0])); }
    forEach(cb, self) { this._pairs.slice().forEach((p) => cb.call(self, p[1], p[0], this)); }
    keys() { return this._pairs.map((p) => p[0]).values(); }
    values() { return this._pairs.map((p) => p[1]).values(); }
    entries() { return this._pairs.map((p) => [p[0], p[1]]).values(); }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return this._pairs.map((p) => __enc(p[0]) + '=' + __enc(p[1])).join('&'); }
  }

  function __normalizePath(path) {
    const segs = path.split('/');
    const out = [];
    for (let i = 0; i < segs.length; i++) {
      const s = segs[i];
      if (s === '..') { if (out.length > 1) out.pop(); }
      else if (s !== '.') out.push(s);
    }
    let r = out.join('/');
    if (!r.startsWith('/')) r = '/' + r;
    if (path.endsWith('/') && !r.endsWith('/')) r += '/';
    return r;
  }
  class URL {
    constructor(input, base) {
      let s = String(input).trim();
      if (base !== undefined && base !== null) {
        if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(s)) {
          const b = base instanceof URL ? base : new URL(String(base));
          if (s.startsWith('//')) s = b.protocol + s;
          else if (s.startsWith('/')) s = b.origin + s;
          else if (s.startsWith('?')) s = b.origin + b.pathname + s;
          else if (s.startsWith('#')) s = b.href.split('#')[0] + s;
          else if (s === '') s = b.href;
          else {
            const dir = b.pathname.slice(0, b.pathname.lastIndexOf('/') + 1);
            s = b.origin + dir + s;
          }
        }
      }
      let hash = '';
      const hi = s.indexOf('#');
      if (hi >= 0) { hash = s.slice(hi); s = s.slice(0, hi); }
      let query = '';
      const qi = s.indexOf('?');
      if (qi >= 0) { query = s.slice(qi + 1); s = s.slice(0, qi); }
      const m = /^([a-zA-Z][a-zA-Z0-9+.-]*:)\/\/([^/]*)(.*)$/.exec(s);
      if (!m) throw new Error('Invalid URL: ' + input);
      this.protocol = m[1].toLowerCase();
      this.host = m[2];
      let hostOnly = this.host;
      const at = hostOnly.lastIndexOf('@');
      if (at >= 0) hostOnly = hostOnly.slice(at + 1);
      const portMatch = /^(.*?):(\d+)$/.exec(hostOnly);
      if (portMatch && !hostOnly.startsWith('[')) {
        this.hostname = portMatch[1].toLowerCase();
        this.port = portMatch[2];
      } else if (portMatch && hostOnly.startsWith('[')) {
        this.hostname = hostOnly.slice(0, hostOnly.lastIndexOf(':'));
        this.port = portMatch[2];
      } else {
        this.hostname = hostOnly.toLowerCase();
        this.port = '';
      }
      this.pathname = __normalizePath(m[3] || '/');
      this.hash = hash;
      this.origin = this.protocol + '//' + this.host;
      this.username = '';
      this.password = '';
      this.searchParams = new URLSearchParams(query);
      this._baseQuery = query;
    }
    get search() {
      const q = this.searchParams.toString();
      return q ? '?' + q : '';
    }
    set search(v) { this.searchParams = new URLSearchParams(v); this._baseQuery = ''; }
    get href() { return this.origin + this.pathname + this.search + this.hash; }
    toString() { return this.href; }
    toJSON() { return this.href; }
  }

  const __b64chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const __b64codes = new Uint8Array(64);
  const __b64lookup = new Uint8Array(128);
  for (let i = 0; i < 128; i++) __b64lookup[i] = 255;
  for (let i = 0; i < 64; i++) {
    const c = __b64chars.charCodeAt(i);
    __b64codes[i] = c;
    __b64lookup[c] = i;
  }
  function __base64EncodeBytes(u8) {
    // QuickJS 里逐字符 += 拼接数 MB 字符串会慢到超时；这里按 2048 个输出字符
    // 一批，用字符码数组 join，避免中间字符串平方级复制。
    const n = u8.length;
    let out = '';
    let part = [];
    for (let i = 0; i < n; i += 3) {
      const a = u8[i], b = i + 1 < n ? u8[i + 1] : 0, c = i + 2 < n ? u8[i + 2] : 0;
      part.push(__b64codes[a >> 2], __b64codes[((a & 3) << 4) | (b >> 4)],
        i + 1 < n ? __b64codes[((b & 15) << 2) | (c >> 6)] : 61,
        i + 2 < n ? __b64codes[c & 63] : 61);
      if (part.length >= 8192) { out += String.fromCharCode.apply(null, part); part = []; }
    }
    if (part.length) out += String.fromCharCode.apply(null, part);
    return out;
  }
  function __base64ToBytes(s) {
    if (!s) return new Uint8Array(0);
    s = String(s);
    const out = new Uint8Array(((s.length * 3) >> 2) + 3);
    let length = 0, buffer = 0, bits = 0;
    // 用 128 项查找表代替每 4 个字符调用一次 String.indexOf；对真实漫画图
    // （数 MB PNG）这能把解码从一分钟级降到可接受的毫秒/秒级。
    for (let i = 0; i < s.length; i++) {
      const c = s.charCodeAt(i);
      if (c >= 128) continue;
      const v = __b64lookup[c];
      if (v === 255) continue;
      buffer = ((buffer << 6) | v) & 0xffffff;
      bits += 6;
      if (bits >= 8) {
        bits -= 8;
        out[length++] = (buffer >> bits) & 255;
      }
    }
    return length === out.length ? out : out.slice(0, length);
  }
  function __base64DecodeToBinary(s) {
    const u8 = __base64ToBytes(s);
    let out = '';
    for (let i = 0; i < u8.length; i += 4096) {
      out += String.fromCharCode.apply(null, u8.slice(i, i + 4096));
    }
    return out;
  }
  function atob(s) { return __base64DecodeToBinary(s); }
  function btoa(s) {
    s = String(s); const u8 = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) u8[i] = s.charCodeAt(i) & 255;
    return __base64EncodeBytes(u8);
  }
  class TextEncoder {
    encode(s) {
      s = String(s); const out = [];
      for (let i = 0; i < s.length; i++) {
        let c = s.charCodeAt(i);
        if (c >= 0xD800 && c <= 0xDBFF && i + 1 < s.length) {
          const d = s.charCodeAt(++i); c = 0x10000 + ((c - 0xD800) << 10) + (d - 0xDC00);
        }
        if (c < 0x80) out.push(c);
        else if (c < 0x800) out.push(0xC0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000) out.push(0xE0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else out.push(0xF0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
      }
      return new Uint8Array(out);
    }
  }
  class TextDecoder {
    constructor(label) { this.encoding = label || 'utf-8'; }
    decode(input) {
      if (!input) return '';
      const u8 = input instanceof Uint8Array ? input : new Uint8Array(input);
      let out = '';
      for (let i = 0; i < u8.length;) {
        const c = u8[i++];
        if (c < 0x80) out += String.fromCharCode(c);
        else if (c < 0xE0) { const c2 = u8[i++]; out += String.fromCharCode(((c & 31) << 6) | (c2 & 63)); }
        else if (c < 0xF0) { const c2 = u8[i++], c3 = u8[i++]; out += String.fromCharCode(((c & 15) << 12) | ((c2 & 63) << 6) | (c3 & 63)); }
        else {
          const c2 = u8[i++], c3 = u8[i++], c4 = u8[i++];
          const cp = ((c & 7) << 18) | ((c2 & 63) << 12) | ((c3 & 63) << 6) | (c4 & 63);
          out += String.fromCodePoint(cp);
        }
      }
      return out;
    }
  }
  class Response {
    constructor(body, init) {
      init = init || {};
      this.status = init.status === undefined ? 200 : init.status;
      this.statusText = init.statusText || '';
      this.ok = this.status >= 200 && this.status < 300;
      this.headers = new Headers(init.headers || {});
      this.url = init.url || '';
      this.redirected = false;
      this.type = 'basic';
      this.bodyUsed = false;
      this._text = body === undefined || body === null ? '' : String(body);
      this._bytes = init._bytes || null;
      this._rawBase64 = init._rawBase64 || null;
    }
    async text() { this.bodyUsed = true; return this._text; }
    async json() { return JSON.parse(await this.text()); }
    async arrayBuffer() {
      this.bodyUsed = true;
      if (!this._bytes && this._rawBase64 != null) {
        this._bytes = __base64ToBytes(this._rawBase64);
        this._rawBase64 = null;
      }
      if (this._bytes) return this._bytes.buffer.slice(this._bytes.byteOffset, this._bytes.byteOffset + this._bytes.byteLength);
      return new TextEncoder().encode(this._text).buffer;
    }
    async bytes() {
      this.bodyUsed = true;
      if (!this._bytes && this._rawBase64 != null) {
        this._bytes = __base64ToBytes(this._rawBase64);
        this._rawBase64 = null;
      }
      if (this._bytes) return this._bytes;
      return new TextEncoder().encode(this._text);
    }
    clone() {
      return new Response(this._text, {
        status: this.status, statusText: this.statusText, headers: this.headers,
        url: this.url, _bytes: this._bytes,
      });
    }
  }
  class Request {
    constructor(input, init) {
      init = init || {};
      this.url = typeof input === 'string' ? input : (input && input.url) || String(input);
      this.method = (init.method || (input && input.method) || 'GET').toUpperCase();
      this.headers = new Headers(init.headers || (input && input.headers) || {});
      this.body = init.body === undefined ? (input && input.body) : init.body;
      this.signal = init.signal || (input && input.signal) || null;
    }
  }
  function AbortSignalCtor() {}
  AbortSignalCtor.timeout = function (ms) { return { aborted: false, reason: null, addEventListener() {}, removeEventListener() {}, throwIfAborted() {} }; };
  AbortSignalCtor.abort = function () { const s = { aborted: true, reason: new Error('aborted'), addEventListener() {}, removeEventListener() {}, throwIfAborted() { throw s.reason; } }; return s; };
  class AbortController {
    constructor() { this.signal = { aborted: false, reason: null, addEventListener() {}, removeEventListener() {}, throwIfAborted() {} }; }
    abort() { this.signal.aborted = true; this.signal.reason = new Error('aborted'); }
  }
  const __Buffer = {
    from(data, enc) {
      if (typeof data === 'string') {
        if (String(enc).toLowerCase() === 'base64') return __base64ToBytes(data);
        const u8 = new TextEncoder().encode(data);
        return __Buffer.from(u8);
      }
      if (data instanceof ArrayBuffer) return new Uint8Array(data);
      if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      return new Uint8Array(data || []);
    },
    alloc(n) { return new Uint8Array(n); },
    isBuffer() { return false; },
    byteLength(s) { return new TextEncoder().encode(String(s)).length; },
  };

  globalThis.Headers = Headers;
  globalThis.URLSearchParams = URLSearchParams;
  globalThis.URL = URL;
  globalThis.Response = Response;
  globalThis.Request = Request;
  globalThis.AbortSignal = AbortSignalCtor;
  globalThis.AbortController = AbortController;
  globalThis.TextEncoder = TextEncoder;
  globalThis.TextDecoder = TextDecoder;
  globalThis.atob = atob;
  globalThis.btoa = btoa;
  globalThis.Buffer = __Buffer;
  const __cancelledTimers = new Set();
  let __nextTimerId = 1;
  globalThis.setTimeout = function (fn, ms) {
    const id = __nextTimerId++;
    const delay = Math.max(0, Math.min(5000, Number(ms) || 0));
    const args = Array.prototype.slice.call(arguments, 2);
    Promise.resolve().then(function () {
      if (__cancelledTimers.has(id)) {
        __cancelledTimers.delete(id);
        return;
      }
      if (delay > 0 && typeof globalThis.__moeplayBreezeSleep === 'function') {
        globalThis.__moeplayBreezeSleep(delay);
      }
      if (__cancelledTimers.has(id)) {
        __cancelledTimers.delete(id);
        return;
      }
      if (typeof fn === 'function') fn.apply(null, args);
    });
    return id;
  };
  globalThis.clearTimeout = function (id) {
    if (id !== undefined && id !== null) __cancelledTimers.add(id);
  };
  if (typeof globalThis.setInterval !== 'function') {
    globalThis.setInterval = function () { return 0; };
    globalThis.clearInterval = function () {};
  }
  if (typeof globalThis.queueMicrotask !== 'function') {
    globalThis.queueMicrotask = function (fn) { Promise.resolve().then(fn); };
  }
  if (!globalThis.performance) globalThis.performance = { now: function () { return Date.now(); } };

  globalThis.fetch = async function (input, init) {
    init = init || {};
    const req = input instanceof Request ? input : null;
    const url = req ? req.url : String(input);
    const method = String(init.method || (req && req.method) || 'GET').toUpperCase();
    const headers = new Headers(init.headers || (req && req.headers) || {});
    let body = init.body === undefined && req ? req.body : init.body;
    if (body !== undefined && body !== null && typeof body !== 'string') {
      if (body instanceof URLSearchParams) body = body.toString();
      else if (body instanceof ArrayBuffer) body = new TextDecoder().decode(new Uint8Array(body));
      else if (ArrayBuffer.isView(body)) body = new TextDecoder().decode(new Uint8Array(body.buffer, body.byteOffset, body.byteLength));
      else body = String(body);
    }
    const raw = await __rawFetch(url, { method: method, headers: headers.toObject(), body: body === null ? undefined : body });
    // 图片响应可能有好几 MB；先保留 base64，等插件真的调用 arrayBuffer()
    // 再解码，避免 JSON 响应/只读文本的插件白白付出解码成本。
    const bytes = method === 'HEAD' ? new Uint8Array(0) : null;
    const outHeaders = new Headers(raw.headers || {});
    return new Response(raw.body === undefined ? '' : String(raw.body), {
      status: raw.status || 200, headers: outHeaders, url: url, _bytes: bytes,
      _rawBase64: method === 'HEAD' ? null : (raw.bodyBase64 || ''),
    });
  };

  // Settings bridge backed by host persistence (`config.json` per plugin) when available.
  const __settings = (globalThis.__moeplayBreezeConfig && typeof globalThis.__moeplayBreezeConfig === 'object') ? globalThis.__moeplayBreezeConfig : {};
  globalThis.bridge = {
    call: async function (method, key, value) {
      if (method === 'load_plugin_config') {
        return JSON.stringify({ ok: true, value: Object.prototype.hasOwnProperty.call(__settings, key) ? __settings[key] : value });
      }
      if (method === 'save_plugin_config') {
        __settings[key] = value;
        if (typeof globalThis.__moeplayBreezeSaveConfig === 'function') {
          try {
            globalThis.__moeplayBreezeSaveConfig(String(key), JSON.stringify(value === undefined ? null : value));
          } catch (_) { /* persist failure should not break in-memory session */ }
        }
        return JSON.stringify({ ok: true, value: value });
      }
      return JSON.stringify({ ok: false, value: null });
    },
  };

  let __breezeInitialized = false;
  globalThis.__moeplayBreezeCall = async function (method, payload) {
    const plugin = globalThis.__moeplayBreezePlugin;
    if (!plugin) throw new Error('Breeze 插件加载失败');
    if (method === 'getInfo') {
      if (typeof plugin.getInfo === 'function') return await plugin.getInfo();
      return { name: '', uuid: '' };
    }
    if (method === 'fetchImageBytes') {
      if (typeof plugin.fetchImageBytes !== 'function') throw new Error('该插件未实现图片处理');
      const bytes = await plugin.fetchImageBytes(payload || {});
      const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
      return { base64: __base64EncodeBytes(u8) };
    }
    const fn = plugin[method];
    if (typeof fn !== 'function') throw new Error('该插件不支持此功能: ' + method);
    if (!__breezeInitialized) {
      __breezeInitialized = true;
      if (typeof plugin.init === 'function') await plugin.init();
    }
    return await fn.call(plugin, payload || {});
  };
})();
