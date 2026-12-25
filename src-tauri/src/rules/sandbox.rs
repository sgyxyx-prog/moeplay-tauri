//! QuickJS 沙箱：规则脚本在隔离环境中执行。
//!
//! 沙箱基于 `Context::builder` **显式选择内在函数**：
//! 相比 `Context::full`（注册 Date/Eval/RegExp/JSON/Proxy/MapSet/TypedArrays/
//! Promise/BigInt/WeakRef/Performance 全部全局面），这里只注入规则运行所需的
//! 最小子集，并**刻意排除** `BigInt`/`WeakRef`/`Performance` 等非必要全局面，
//! 缩小攻击面。
//!
//! ## 全局暴露面评估（WebView/JSContext 全局对象）
//!
//! 沙箱运行在 **Rust 内嵌的 QuickJS** 中，**不经过 Tauri WebView**，因此
//! WebView/JSContext 的全局对象（`window`/`navigator`/`document`/`process`/
//! `require`/`__TAURI__` 等）一概不存在（`sandbox_global_surface_is_minimal`
//! 测试锁定该不变量）。`std`/`os` 属 QuickJS 独立 C 模块，rquickjs 默认不引入，
//! 故无文件系统/进程能力。`Eval` 内在函数是 `ctx.eval` 编译脚本所必需，因此
//! 显式包含（`eval`/`new Function` 仅在同一沙箱内有效，无法越界）。
//!
//! 注入的全局仅有：`fetch`（统一 reqwest 出口 + 审计日志；
//! 要求在注入前检查是否已存在同名全局，存在则强制覆盖以确保所有网络请求
//! 仍走桥接）与 `console.log/warn/error`（转发到 `tracing`）。单条规则脚本异常
//! 只影响其自身调用，不影响应用主体。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rquickjs::context::intrinsic;
use rquickjs::function::Opt;
use rquickjs::{Array, Context, Ctx, Exception, Function, Object, Promise, Runtime, Value};
use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::rules::engine::RuleExecError;
use crate::rules::schema::RuleLoadError;

/// 单次生命周期执行默认超时（秒）
pub const EXEC_TIMEOUT: Duration = Duration::from_secs(15);
/// 单条规则加载（编译）超时（秒）
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
/// 沙箱内存上限
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;
/// 沙箱最大栈
const MAX_STACK: usize = 1024 * 1024;
/// 注入 fetch 的单次网络超时
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// `fetch` 桥接的响应结构
struct FetchResponse {
    status: u16,
    body: String,
    /// 原始响应字节的 base64（供 Breeze 桥接构造标准 `Response.arrayBuffer()`）。
    body_base64: String,
    headers: HashMap<String, String>,
    /// 响应可能是 HTML：在 JS 对象上挂惰性 `r.dom` getter，仅当规则真正读取
    /// `r.dom` 时才调用 `html_to_dom_json`，避免 Breeze 与新 Kazumi XPath 白算 DOM。
    may_be_html: bool,
}

/// 用 scraper 把 HTML 解析为轻量 DOM JSON 树：
/// `{t: tag, a: {attr: val}, c: [children], x: 文本}`。
/// 限制总节点数（防畸形/超大页面拖垮 worker），超过上限截断。
fn html_to_dom_json(html: &str) -> Option<String> {
    const MAX_NODES: usize = 30_000;
    const MAX_DEPTH: usize = 48;
    let doc = scraper::Html::parse_document(html);
    let mut nodes = 0usize;
    let mut truncated = false;

    fn walk(
        node: &ego_tree::NodeRef<'_, scraper::node::Node>,
        depth: usize,
        nodes: &mut usize,
        truncated: &mut bool,
    ) -> Option<serde_json::Value> {
        if *truncated || *nodes >= MAX_NODES || depth >= MAX_DEPTH {
            *truncated = true;
            return None;
        }
        match node.value() {
            scraper::node::Node::Element(el) => {
                *nodes += 1;
                let mut attrs = serde_json::Map::new();
                for (k, v) in el.attrs() {
                    attrs.insert(k.to_string(), serde_json::Value::String(v.to_string()));
                }
                let mut children = Vec::new();
                for child in node.children() {
                    if let Some(v) = walk(&child, depth + 1, nodes, truncated) {
                        children.push(v);
                    }
                }
                Some(serde_json::json!({
                    "t": el.name().to_string(),
                    "a": serde_json::Value::Object(attrs),
                    "c": children,
                }))
            }
            scraper::node::Node::Text(t) => {
                *nodes += 1;
                let text = t.text.to_string();
                if text.trim().is_empty() {
                    return None;
                }
                Some(serde_json::json!({ "x": text }))
            }
            _ => None,
        }
    }

    let mut children = Vec::new();
    for child in doc.tree.root().children() {
        if let Some(v) = walk(&child, 0, &mut nodes, &mut truncated) {
            children.push(v);
        }
    }
    if children.is_empty() {
        return None;
    }
    serde_json::to_string(&serde_json::json!({ "t": "#root", "c": children })).ok()
}

/// 进程级共享沙箱 HTTP runtime：避免每条 worker 线程的 `current_thread` runtime 在
/// `block_on` 返回后停止轮询，导致 `reqwest::Client` 复用的 keep-alive socket 挂起超时，
/// 也避免在 async 测试上下文内嵌套 `block_on` panic。
fn shared_fetch_runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("moeplay-sandbox-http")
            .enable_all()
            .build()
            .expect("failed to build shared sandbox fetch runtime")
    })
}

/// 网络桥接器：将 reqwest 请求投递到进程级共享 Tokio runtime，并同步等待结果返回。
struct FetchBridge {
    http: reqwest::Client,
    rule_id: Arc<Mutex<String>>,
}

impl FetchBridge {
    fn fetch(
        &self,
        url: &str,
        method: &str,
        headers: Vec<(String, String)>,
        body: Option<String>,
    ) -> Result<FetchResponse, String> {
        let http = self.http.clone();
        let url = url.to_string();
        let method_str = method.to_string();
        let rule_id = self.rule_id.lock().map(|g| g.clone()).unwrap_or_default();
        let (tx, rx) = std::sync::mpsc::channel();
        shared_fetch_runtime().spawn(async move {
            let res = async {
                let method = reqwest::Method::from_bytes(method_str.as_bytes())
                    .map_err(|e| e.to_string())?;
                let mut req = http.request(method, &url);
                for (k, v) in &headers {
                    req = req.header(k, v);
                }
                if let Some(b) = body {
                    req = req.body(b);
                }
                let started = std::time::Instant::now();
                let resp = req
                    .timeout(FETCH_TIMEOUT)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let status = resp.status().as_u16();
                let resp_headers: HashMap<String, String> = resp
                    .headers()
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
                    .collect();
                let raw_bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                use base64::Engine as _;
                let body_base64 = base64::engine::general_purpose::STANDARD.encode(&raw_bytes);
                // 先判定二进制 Content-Type，跳过对图片/音视频等数 MB 字节做无谓的 UTF-8 lossy 解码。
                let content_type = resp_headers
                    .get("content-type")
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let is_binary = content_type.starts_with("image/")
                    || content_type.starts_with("audio/")
                    || content_type.starts_with("video/")
                    || content_type.starts_with("font/")
                    || content_type.contains("application/octet-stream")
                    || content_type.contains("application/pdf");
                let body = if is_binary {
                    String::new()
                } else {
                    String::from_utf8_lossy(&raw_bytes).into_owned()
                };
                let may_be_html = !body.is_empty()
                    && (body.trim_start().starts_with('<') || content_type.contains("text/html"));
                tracing::info!(
                    rule_id,
                    url,
                    status,
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    "规则 fetch 审计"
                );
                Ok::<FetchResponse, String>(FetchResponse {
                    status,
                    body,
                    body_base64,
                    headers: resp_headers,
                    may_be_html,
                })
            }
            .await;
            let _ = tx.send(res);
        });
        rx.recv()
            .map_err(|_| "沙箱 fetch 任务异常中止".to_string())?
    }
}

/// QuickJS 沙箱封装。**一线程一实例，不可跨线程共享**（Runtime 带内部锁）。
pub struct Sandbox {
    // 保持 Runtime 句柄存活：虽然代码不直接读取该字段，但它的 Drop 决定
    // 底层 QuickJS 运行时何时释放，过早丢弃会使 Context 失效。
    #[allow(dead_code)]
    runtime: Runtime,
    context: Context,
    interrupt: Arc<AtomicBool>,
    rule_id: Arc<Mutex<String>>,
}

impl Sandbox {
    /// 创建沙箱：配置内存/栈上限，注册中断处理器，注入全局 `fetch`/`console`。
    pub fn new(http: reqwest::Client, interrupt: Arc<AtomicBool>) -> Result<Self, String> {
        let (runtime, context) = Self::build_context(interrupt.clone())?;
        let sandbox = Self {
            runtime,
            context,
            interrupt,
            rule_id: Arc::new(Mutex::new(String::new())),
        };
        sandbox.inject_globals(http).map_err(|e| e.to_string())?;
        Ok(sandbox)
    }

    /// 测试专用（fetch 覆盖回归）：在注入桥接 `fetch` 之前，先往全局塞一个
    /// 伪造的 `fetch`，验证 `inject_globals` 会检测到同名全局并**强制覆盖**，确保
    /// 规则内网络请求仍走 reqwest 统一出口。
    #[cfg(test)]
    pub(crate) fn new_with_preexisting_fetch(
        http: reqwest::Client,
        interrupt: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let (runtime, context) = Self::build_context(interrupt.clone())?;
        context
            .with(|ctx| {
                let fake = Function::new(ctx.clone(), || "fake")?;
                ctx.globals().set("fetch", fake)?;
                Ok::<(), rquickjs::Error>(())
            })
            .map_err(|e| e.to_string())?;
        let sandbox = Self {
            runtime,
            context,
            interrupt,
            rule_id: Arc::new(Mutex::new(String::new())),
        };
        sandbox.inject_globals(http).map_err(|e| e.to_string())?;
        Ok(sandbox)
    }

    /// 构建运行时与上下文：配置中断/内存/栈上限，并**显式选择**规则所需的最小内在函数集合。
    ///
    /// 安全基线（PRD §4.2）：
    /// - 不使用 `Context::full`（其注册 BigInt/WeakRef/Performance 等非必要全局面）；
    /// - `Eval` 是 `ctx.eval` 编译脚本所必需，显式包含（`sandbox_global_surface_is_minimal` 测试
    ///   锁定最终全局面）；
    /// - 不引入任何 `std`/`os` 模块 → 无文件系统/进程能力。
    fn build_context(interrupt: Arc<AtomicBool>) -> Result<(Runtime, Context), String> {
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(MAX_STACK);
        let intr = interrupt.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || intr.load(Ordering::Relaxed))));
        let context = Context::builder()
            .with::<intrinsic::Eval>() // ctx.eval 编译脚本必需（并非把控制权交给外部）
            .with::<intrinsic::Promise>() // async function / await / Promise.finish
            .with::<intrinsic::Json>()
            .with::<intrinsic::RegExpCompiler>()
            .with::<intrinsic::RegExp>()
            .with::<intrinsic::Date>()
            .with::<intrinsic::MapSet>()
            .with::<intrinsic::Proxy>()
            .with::<intrinsic::TypedArrays>()
            .build(&runtime)
            .map_err(|e| e.to_string())?;
        Ok((runtime, context))
    }

    /// 更新审计日志使用的 rule_id（worker 在每次任务前调用）。
    pub fn set_rule_id(&self, id: &str) {
        if let Ok(mut g) = self.rule_id.lock() {
            *g = id.to_string();
        }
    }

    /// 返回内部 QuickJS Runtime 的克隆句柄（`parallel` feature 下 Send+Sync）。
    /// 引擎持有它以便在取消/超时时直接调用 `runtime.set_interrupt_handler`（spec §3.3）。
    pub fn runtime(&self) -> Runtime {
        self.runtime.clone()
    }

    /// 在沙箱 QuickJS 上下文内执行宿主注入逻辑（供 Breeze 容器注入受限配置与定时器桥接）。
    pub(crate) fn with_context<R, F>(&self, f: F) -> R
    where
        F: for<'js> FnOnce(Ctx<'js>) -> R,
    {
        self.context.with(f)
    }

    /// 评估一次脚本（如 Breeze 插件初始化时只编译/执行一次 runtime + bundle）。
    pub(crate) fn eval_script(&self, script: &str) -> Result<(), String> {
        self.context.with(|ctx| {
            ctx.eval::<(), _>(script)
                .map_err(|e| exception_info(&ctx, &e).0)
        })
    }

    /// 在已加载脚本的沙箱内直接调用全局函数（避免每次调用重新编译整份脚本）。
    pub(crate) fn call_loaded(
        &self,
        fn_name: &str,
        args: Vec<JsonValue>,
    ) -> Result<JsonValue, RuleExecError> {
        self.context.with(|ctx| {
            let f: Function =
                ctx.globals()
                    .get(fn_name)
                    .map_err(|e| RuleExecError::ScriptError {
                        message: format!("未找到函数 {fn_name}: {e}"),
                        line: None,
                    })?;
            let js_args: Vec<Value> = args
                .iter()
                .map(|a| json_to_js(&ctx, a))
                .collect::<rquickjs::Result<_>>()
                .map_err(|e| RuleExecError::BadReturn {
                    message: format!("参数转换失败: {e}"),
                })?;
            let result = call_dynamic(&ctx, &f, &js_args).map_err(|e| {
                let (message, line) = exception_info(&ctx, &e);
                RuleExecError::ScriptError { message, line }
            })?;
            if let Some(promise) = result.as_promise() {
                return drive_promise(promise.clone());
            }
            js_to_json(&result).map_err(|e| RuleExecError::BadReturn {
                message: format!("返回结构不合法: {e}"),
            })
        })
    }

    /// 复位中断标记，并**重新安装** AtomicBool 驱动的中断处理器（worker 每轮取任务
    /// 后调用）。引擎在取消/超时时会用 `runtime.set_interrupt_handler` 临时安装硬中断
    /// 处理器（恒 `true`）兜底，这里把它换回 AtomicBool 驱动，避免硬中断残留影响
    /// 下一次执行。
    pub fn rearm_interrupt(&self) {
        self.interrupt.store(false, Ordering::Relaxed);
        let intr = self.interrupt.clone();
        self.runtime
            .set_interrupt_handler(Some(Box::new(move || intr.load(Ordering::Relaxed))));
    }

    fn inject_globals(&self, http: reqwest::Client) -> rquickjs::Result<()> {
        self.context.with(|ctx| {
            // ── console ──────────────────────────────────────────────────
            let console = Object::new(ctx.clone())?;
            let log = Function::new(ctx.clone(), |msg: Value| {
                let s: String = msg.get().unwrap_or_default();
                tracing::info!("[rule] console.log: {s}");
            })?;
            console.set("log", log)?;
            let warn = Function::new(ctx.clone(), |msg: Value| {
                let s: String = msg.get().unwrap_or_default();
                tracing::warn!("[rule] console.warn: {s}");
            })?;
            console.set("warn", warn)?;
            let error = Function::new(ctx.clone(), |msg: Value| {
                let s: String = msg.get().unwrap_or_default();
                tracing::error!("[rule] console.error: {s}");
            })?;
            console.set("error", error)?;
            ctx.globals().set("console", console)?;

            // ── fetch 桥接（统一 reqwest 出口 + 审计日志）────────────────
            // 安全约束（PRD §4.2）：注入前先检查全局是否已存在
            // `fetch`。QuickJS 最小上下文不提供原生 fetch，但防御任何未来的同名人全局
            // （例如某内在函数/模块注入）——存在则**强制覆盖**为桥接实现并告警，确保
            // 规则内所有网络请求仍经 reqwest 统一出口 + 审计日志，绝不允许绕过。
            let globals = ctx.globals();
            if globals.contains_key("fetch")? {
                tracing::warn!("规则沙箱全局已存在 fetch，强制覆盖为 reqwest 桥接实现");
            }
            let rule_id = self.rule_id.clone();
            let fetch_fn = build_fetch_function(ctx.clone(), http, rule_id)?;
            globals.set("fetch", fetch_fn)?;

            // ── XPath 辅助函数（纯内存 HTML 解析，不接触外部能力）────────────
            // KazumiRules 的 XPath 远超「XPath → CSS」能覆盖的子集。
            // 原生闭包直接对 scraper 文档树求值，避免把 expressiveness
            // 寄托在脆弱的字符串翻译或手写 DOM 遍历上。
            let xpath_document = Function::new(
                ctx.clone(),
                |ctx: Ctx<'_>, html: String, expression: String| -> rquickjs::Result<String> {
                    crate::rules::xpath::query_document_json(&html, &expression)
                        .map_err(|error| Exception::throw_message(&ctx, &error))
                },
            )?;
            globals.set("__moe_xpath", xpath_document)?;
            let xpath_fragment = Function::new(
                ctx.clone(),
                |ctx: Ctx<'_>, html: String, expression: String| -> rquickjs::Result<String> {
                    crate::rules::xpath::query_fragment_json(&html, &expression)
                        .map_err(|error| Exception::throw_message(&ctx, &error))
                },
            )?;
            globals.set("__moe_xpath_fragment", xpath_fragment)?;
            Ok(())
        })
    }

    /// 纯语法检查：把脚本包装为函数表达式 `(function(){ <script> })` 后编译，
    /// **仅编译、不执行**。顶层语句（如 `while(true){}`
    /// 死循环）落在函数体内，编译期通过但不会运行，避免加载阶段卡死 worker 线程。
    ///
    /// 说明：spec §3.1 Step 3 建议的 `Function::new` 在 rquickjs 0.8 中只接受
    /// Rust 闭包、不接受 JS 源码字符串，因此用「函数表达式包装 + eval 编译」实现
    /// 相同的「仅编译不执行」语义。包装前缀 `(function(){` 不含换行，语法错误的
    /// 行号与原始脚本保持一致（测试 4 锁定 `line == Some(3)`）。
    pub fn compile_check(&self, script: &str, _name: &str) -> Result<(), RuleLoadError> {
        // 函数体内可嵌套函数声明与任意语句；整个表达式仅被求值成函数对象，
        // 不被调用，故顶层 `while(true){}` 等不会执行。
        let wrapped = format!("(function(){{ {script} }})");
        self.context.with(|ctx| {
            ctx.eval::<Value, _>(wrapped).map_err(|e| {
                let (message, line) = exception_info(&ctx, &e);
                RuleLoadError::compile(message, line)
            })?;
            Ok(())
        })
    }

    /// 执行一个生命周期函数：eval 脚本 → 取全局函数 → 传参调用 → 驱动 Promise → 转 JSON。
    pub fn call(
        &self,
        script: &str,
        fn_name: &str,
        args: Vec<JsonValue>,
    ) -> Result<JsonValue, RuleExecError> {
        self.context.with(|ctx| {
            // 1. 注册函数
            ctx.eval::<Value, _>(script).map_err(|e| {
                let (message, line) = exception_info(&ctx, &e);
                RuleExecError::ScriptError { message, line }
            })?;
            // 2. 取函数
            let globals = ctx.globals();
            let f: Function = globals
                .get(fn_name)
                .map_err(|e| RuleExecError::ScriptError {
                    message: format!("未找到函数 {fn_name}: {e}"),
                    line: None,
                })?;
            // 3. 参数转换
            let js_args: Vec<Value> = args
                .iter()
                .map(|a| json_to_js(&ctx, a))
                .collect::<rquickjs::Result<_>>()
                .map_err(|e| RuleExecError::BadReturn {
                    message: format!("参数转换失败: {e}"),
                })?;
            // 4. 调用
            let result = call_dynamic(&ctx, &f, &js_args).map_err(|e| {
                let (message, line) = exception_info(&ctx, &e);
                RuleExecError::ScriptError { message, line }
            })?;
            // 5. 若返回 Promise 则驱动至完成
            if let Some(promise) = result.as_promise() {
                return drive_promise(promise.clone());
            }
            // 6. 转 JSON
            js_to_json(&result).map_err(|e| RuleExecError::BadReturn {
                message: format!("返回结构不合法: {e}"),
            })
        })
    }
}

/// 构建注入沙箱的全局 `fetch` 函数。
///
/// 通过外部泛型函数显式绑定 `'js` 生命周期，避免闭包内 `Ctx` 与返回 `Value`
/// 的更高阶生命周期无法统一的问题。返回已 resolve 的 Promise，兼容
/// `await fetch()` 与 `.then()` 两种调用方式。
fn build_fetch_function<'js>(
    ctx: Ctx<'js>,
    http: reqwest::Client,
    rule_id: Arc<Mutex<String>>,
) -> rquickjs::Result<Function<'js>> {
    Function::new(
        ctx,
        move |ctx: Ctx<'js>,
              url: String,
              options: Opt<Object<'js>>|
              -> rquickjs::Result<Value<'js>> {
            let (method, headers, body) = parse_fetch_options(options)?;
            let bridge = FetchBridge {
                http: http.clone(),
                rule_id: rule_id.clone(),
            };
            match bridge.fetch(&url, &method, headers, body) {
                Ok(resp) => {
                    let obj = Object::new(ctx.clone())?;
                    obj.set("status", resp.status)?;
                    obj.set("body", resp.body.clone())?;
                    obj.set("bodyBase64", resp.body_base64)?;
                    if resp.may_be_html {
                        let parse_dom =
                            Function::new(ctx.clone(), |html: String| html_to_dom_json(&html))?;
                        let define_lazy_dom: Function = ctx.eval(
                            "(function(obj,parser,html){var cached,done=false;Object.defineProperty(obj,'dom',{enumerable:true,configurable:true,get:function(){if(!done){done=true;var v=parser(html);cached=v==null?undefined:v;}return cached;}});})",
                        )?;
                        define_lazy_dom.call::<_, ()>((obj.clone(), parse_dom, resp.body))?;
                    }
                    let h = Object::new(ctx.clone())?;
                    for (k, v) in &resp.headers {
                        h.set(k.as_str(), v.as_str())?;
                    }
                    obj.set("headers", h)?;
                    let (promise, resolve, _reject) = Promise::new(&ctx)?;
                    resolve.call::<_, ()>((obj,))?;
                    Ok(promise.into_value())
                }
                Err(e) => Err(Exception::throw_message(&ctx, &e)),
            }
        },
    )
}

/// 调用生命周期函数（支持 0~2 个参数；超出返回参数数量错误）。
fn call_dynamic<'js>(
    ctx: &Ctx<'js>,
    f: &Function<'js>,
    args: &[Value<'js>],
) -> rquickjs::Result<Value<'js>> {
    match args.len() {
        0 => f.call(()),
        1 => f.call((args[0].clone(),)),
        2 => f.call((args[0].clone(), args[1].clone())),
        n => Err(Exception::throw_message(
            ctx,
            &format!("不支持的参数数量: {n}"),
        )),
    }
}

/// 驱动 Promise 至 settled，返回其 resolve 值（reject 时返回结构化错误）。
fn drive_promise<'js>(promise: Promise<'js>) -> Result<JsonValue, RuleExecError> {
    match promise.finish::<Value>() {
        Ok(v) => js_to_json(&v).map_err(|e| RuleExecError::BadReturn {
            message: format!("Promise 返回值不合法: {e}"),
        }),
        Err(e) => {
            let (message, line) = exception_info(promise.ctx(), &e);
            Err(RuleExecError::ScriptError { message, line })
        }
    }
}

/// 解析后的 fetch 选项：(method, headers, body)
type ParsedFetchOptions = (String, Vec<(String, String)>, Option<String>);

/// 解析 fetch 的 options：method / headers / body。
fn parse_fetch_options<'js>(options: Opt<Object<'js>>) -> rquickjs::Result<ParsedFetchOptions> {
    let mut method = "GET".to_string();
    let mut headers = Vec::new();
    let mut body = None;
    if let Opt(Some(opts)) = options {
        if let Ok(m) = opts.get::<_, String>("method") {
            method = m.to_uppercase();
        }
        if let Ok(h) = opts.get::<_, Object>("headers") {
            for entry in h.props::<String, Value>() {
                let (k, v) = entry?;
                let vs: String = v.get().unwrap_or_default();
                headers.push((k, vs));
            }
        }
        if let Ok(b) = opts.get::<_, String>("body") {
            body = Some(b);
        }
    }
    Ok((method, headers, body))
}

/// 从上下文中取出当前异常，解析为 (message, line)。
fn exception_info(ctx: &Ctx, fallback: &rquickjs::Error) -> (String, Option<u32>) {
    let caught = ctx.catch();
    if caught.is_null() || caught.is_undefined() {
        (format!("{fallback}"), None)
    } else {
        (exception_message(&caught), exception_line(&caught))
    }
}

/// 提取异常对象的 message。
fn exception_message(caught: &Value) -> String {
    if let Some(obj) = caught.as_object() {
        if let Ok(m) = obj.get::<_, String>("message") {
            return m;
        }
    }
    if let Ok(s) = caught.get::<String>() {
        return s;
    }
    caught.type_of().as_str().to_string()
}

/// 从异常对象提取行号：优先读 `lineNumber`/`line` 属性，其次解析 stack/message。
fn exception_line(caught: &Value) -> Option<u32> {
    if let Some(obj) = caught.as_object() {
        if let Ok(n) = obj.get::<_, u32>("lineNumber") {
            if n > 0 {
                return Some(n);
            }
        }
        if let Ok(n) = obj.get::<_, u32>("line") {
            if n > 0 {
                return Some(n);
            }
        }
    }
    let mut text = String::new();
    if let Some(obj) = caught.as_object() {
        if let Ok(m) = obj.get::<_, String>("message") {
            text.push_str(&m);
        }
        if let Ok(s) = obj.get::<_, String>("stack") {
            text.push('\n');
            text.push_str(&s);
        }
    } else if let Ok(s) = caught.get::<String>() {
        text = s;
    }
    // 形如 `:3:7` / `line 3` / `<eval>:3:`
    let patterns = [
        regex::Regex::new(r":(\d+):\d+").unwrap(),
        regex::Regex::new(r"(?i)line[ =](\d+)").unwrap(),
    ];
    for re in &patterns {
        if let Some(caps) = re.captures(&text) {
            if let Some(m) = caps.get(1) {
                if let Ok(n) = m.as_str().parse::<u32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// 将 JS 值转换为 serde_json（手动递归，避免依赖 rquickjs 的 serde 特性）。
fn js_to_json<'js>(value: &Value<'js>) -> rquickjs::Result<JsonValue> {
    if value.is_null() || value.is_undefined() {
        return Ok(JsonValue::Null);
    }
    if let Some(b) = value.as_bool() {
        return Ok(JsonValue::Bool(b));
    }
    if let Some(i) = value.as_int() {
        return Ok(JsonValue::from(i));
    }
    if let Some(f) = value.as_float() {
        // 整数值落回 i32，避免前端按浮点解析丢失精度
        if f.fract() == 0.0 && f >= i32::MIN as f64 && f <= i32::MAX as f64 {
            return Ok(JsonValue::from(f as i32));
        }
        return Ok(json_float(f));
    }
    if let Some(s) = value.as_string() {
        let s: String = s.get()?;
        return Ok(JsonValue::String(s));
    }
    if let Some(arr) = value.as_array() {
        let mut out = Vec::new();
        for item in arr.iter::<Value>() {
            let item = item?;
            out.push(js_to_json(&item)?);
        }
        return Ok(JsonValue::Array(out));
    }
    if let Some(obj) = value.as_object() {
        let mut map = JsonMap::new();
        for entry in obj.props::<String, Value>() {
            let (k, v) = entry?;
            map.insert(k, js_to_json(&v)?);
        }
        return Ok(JsonValue::Object(map));
    }
    Ok(JsonValue::Null)
}

/// 将 f64 映射为 JSON 值，绝不静默丢弃为 null：
/// - 有限值（含超大/超小，如 `1e100`）交由 serde_json 以 JSON number 表示（精度按 f64）；
/// - NaN/±Infinity 无法用 JSON number 表示（`Number::from_f64` 返回 None），
///   显式转为字符串（"NaN" / "inf" / "-inf"），避免数据丢失。
fn json_float(f: f64) -> JsonValue {
    if let Some(n) = serde_json::Number::from_f64(f) {
        return JsonValue::Number(n);
    }
    JsonValue::String(f.to_string())
}

/// 将 serde_json 值转换为 JS 值（手动递归）。
fn json_to_js<'js>(ctx: &Ctx<'js>, value: &JsonValue) -> rquickjs::Result<Value<'js>> {
    match value {
        JsonValue::Null => Ok(Value::new_null(ctx.clone())),
        JsonValue::Bool(b) => Ok(Value::new_bool(ctx.clone(), *b)),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                    return Ok(Value::new_int(ctx.clone(), i as i32));
                }
            }
            if let Some(f) = n.as_f64() {
                return Ok(Value::new_float(ctx.clone(), f));
            }
            Ok(Value::new_null(ctx.clone()))
        }
        JsonValue::String(s) => {
            let js = rquickjs::String::from_str(ctx.clone(), s)?;
            Ok(js.into_value())
        }
        JsonValue::Array(items) => {
            let arr = Array::new(ctx.clone())?;
            for (i, item) in items.iter().enumerate() {
                let v = json_to_js(ctx, item)?;
                arr.set(i, v)?;
            }
            Ok(arr.into_value())
        }
        JsonValue::Object(map) => {
            let obj = Object::new(ctx.clone())?;
            for (k, v) in map {
                let val = json_to_js(ctx, v)?;
                obj.set(k.as_str(), val)?;
            }
            Ok(obj.into_value())
        }
    }
}
