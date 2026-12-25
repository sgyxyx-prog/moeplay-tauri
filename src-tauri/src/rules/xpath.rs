//! XPath 1.0 的 HTML 子集求值器，供 Kazumi 规则使用。
//!
//! KazumiRules 的 XPath 字段普遍使用 `contains()`、`starts-with()`、多谓词、
//! `//`、`.//`、`.`、`ancestor::` 与 `|` 并集；简单的「XPath → CSS」字符串替换
//! 覆盖不了这些写法。这里用 scraper 的 HTML 树直接求值，旧番剧规则和统一规则
//! 适配器共用同一套实现，避免两边语义再次漂移。
//!
//! 仅支持规则需要的 XPath 子集（元素/文本节点、child/descendant-or-self/ancestor
//! 轴、常用谓词）；不支持扩展函数、命名空间和脚本。表达式错误会返回错误，而不是
//! 静默匹配为空。

use ego_tree::NodeRef;
use scraper::node::Node;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const MAX_STEPS: usize = 64;
const MAX_RESULTS: usize = 20_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct XPathNode {
    /// HTML 标签名；文本节点为 `#text`。
    pub t: String,
    /// 属性名 → 属性值。
    pub a: BTreeMap<String, String>,
    /// 元素的全部后代文本（或文本节点自身文本）。
    pub x: String,
    /// 序列化后的节点 HTML，供下一层相对查询再次解析。
    pub html: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Axis {
    Child,
    Descendant,
    SelfNode,
    Parent,
    Ancestor,
    AncestorOrSelf,
    DescendantOrSelf,
    FollowingSibling,
    PrecedingSibling,
}

#[derive(Clone, Debug)]
struct Step {
    axis: Axis,
    name: String,
    predicates: Vec<String>,
}

#[derive(Clone, Debug)]
enum PredValue {
    Bool(bool),
    Number(f64),
    Text(String),
    /// Non-empty XPath node-set: truthy even when its text content is empty,
    /// while `.text()` yields the first matched node/attribute text.
    NodeText(String),
}

impl PredValue {
    fn text(&self) -> String {
        match self {
            PredValue::Bool(value) => value.to_string(),
            PredValue::Number(value) => {
                if value.fract() == 0.0 {
                    format!("{value:.0}")
                } else {
                    value.to_string()
                }
            }
            PredValue::Text(value) | PredValue::NodeText(value) => value.clone(),
        }
    }

    fn as_number(&self) -> Option<f64> {
        match self {
            PredValue::Number(value) if value.is_finite() => Some(*value),
            PredValue::Text(value) | PredValue::NodeText(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
                }
            }
            PredValue::Bool(_) | PredValue::Number(_) => None,
        }
    }

    fn truthy(&self, position: usize) -> bool {
        match self {
            PredValue::Bool(value) => *value,
            PredValue::Number(value) => (*value - position as f64).abs() < f64::EPSILON,
            PredValue::Text(value) => !value.is_empty(),
            PredValue::NodeText(_) => true,
        }
    }
}

enum XPathMatch<'a> {
    Node(NodeRef<'a, Node>),
    Attr(String),
}

impl<'a> XPathMatch<'a> {
    fn text(&self) -> String {
        match self {
            XPathMatch::Node(node) => node_text(*node),
            XPathMatch::Attr(value) => value.clone(),
        }
    }

    fn serialize(&self) -> XPathNode {
        match self {
            XPathMatch::Node(node) => serialize_node(*node),
            XPathMatch::Attr(value) => XPathNode {
                t: "#attr".into(),
                a: BTreeMap::new(),
                x: value.clone(),
                html: String::new(),
            },
        }
    }
}

/// 在完整 HTML 文档上查询，返回轻量节点列表（供 QuickJS 适配器）。
pub fn query_document_json(html: &str, expression: &str) -> Result<String, String> {
    let document = scraper::Html::parse_document(html);
    let matches = select_matches(document.tree.root(), expression)?;
    matches_to_json(&matches)
}

/// 在 HTML 片段上查询，返回轻量节点列表（供 QuickJS 逐条目的相对查询）。
///
/// 相对查询的上下文是片段的第一个元素。这样从一整页选中的条目节点（其
/// `html` 字段就是自身片段）再次执行 `.//a`、`//a`、`.` 等表达式时，
/// 与在原始文档中相对该节点查询具有相同语义。
pub fn query_fragment_json(html: &str, expression: &str) -> Result<String, String> {
    let document = scraper::Html::parse_fragment(html);
    let mut stack = vec![document.tree.root()];
    let mut context = None;
    while let Some(node) = stack.pop() {
        if node.value().is_element() {
            context = Some(node);
            break;
        }
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    let mut context = context.ok_or_else(|| "XPath 片段中没有元素节点".to_string())?;
    // scraper 的 parse_fragment 仍会生成一个 html 外壳。Kazumi 的相对路径
    // （例如 `./a`）以被选中的原始元素为上下文；若停在 html 外壳，它只会
    // 去 html 的直接子节点里找，正确表达式会静默返回空。
    if context
        .value()
        .as_element()
        .is_some_and(|element| element.name().eq_ignore_ascii_case("html"))
    {
        context = context
            .children()
            .find(|node| node.value().is_element())
            .unwrap_or(context);
    }
    let matches = select_matches(context, expression)?;
    matches_to_json(&matches)
}

fn matches_to_json(matches: &[XPathMatch<'_>]) -> Result<String, String> {
    let output: Vec<XPathNode> = matches.iter().map(XPathMatch::serialize).collect();
    serde_json::to_string(&output).map_err(|error| error.to_string())
}

fn serialize_node(node: NodeRef<'_, Node>) -> XPathNode {
    match node.value() {
        Node::Element(element) => {
            let mut attrs = BTreeMap::new();
            for (key, value) in element.attrs() {
                attrs.insert(key.to_string(), value.to_string());
            }
            XPathNode {
                t: element.name().to_string(),
                a: attrs,
                x: node_text(node),
                html: scraper::ElementRef::wrap(node)
                    .map(|element| element.html())
                    .unwrap_or_default(),
            }
        }
        Node::Text(text) => XPathNode {
            t: "#text".into(),
            a: BTreeMap::new(),
            x: text.text.to_string(),
            html: String::new(),
        },
        _ => XPathNode {
            t: "#node".into(),
            a: BTreeMap::new(),
            x: node_text(node),
            html: String::new(),
        },
    }
}

/// 节点文本值：元素为全部后代文本，文本节点为自身文本。
pub fn node_text(node: NodeRef<'_, Node>) -> String {
    let mut text = String::new();
    for descendant in node.descendants() {
        if let Node::Text(value) = descendant.value() {
            text.push_str(&value.text);
        }
    }
    text
}

/// 取元素属性（文本节点返回 None）。
pub fn node_attr(node: NodeRef<'_, Node>, name: &str) -> Option<String> {
    let element = node.value().as_element()?;
    element
        .attrs()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.to_string())
}

/// 判断表达式是否包含末步属性选择器（`/@attr`、`@attr` 或 `attribute::attr`）。
pub fn is_attribute_expression(expression: &str) -> bool {
    let expression = expression.trim();
    if expression.is_empty() {
        return false;
    }
    split_top_level(expression, '|').into_iter().any(|branch| {
        parse_attr_branch(branch.trim())
            .ok()
            .flatten()
            .is_some()
    })
}

/// 执行 XPath 并返回字符串结果列表（元素/文本返回文本值，`/@attr` 返回属性值）。
pub fn select_strings<'a>(
    context: NodeRef<'a, Node>,
    expression: &str,
) -> Result<Vec<String>, String> {
    Ok(select_matches(context, expression)?
        .into_iter()
        .map(|item| item.text())
        .collect())
}

fn select_matches<'a>(
    context: NodeRef<'a, Node>,
    expression: &str,
) -> Result<Vec<XPathMatch<'a>>, String> {
    let expression = expression.trim();
    if expression.is_empty() {
        return Err("XPath 表达式不能为空".into());
    }
    let branches = split_top_level(expression, '|');
    if branches.is_empty() {
        return Err("XPath 表达式不能为空".into());
    }
    let mut output: Vec<XPathMatch<'a>> = Vec::new();
    for branch in branches {
        let branch = branch.trim();
        if branch.is_empty() {
            return Err(format!("XPath 表达式有空分支: {expression}"));
        }
        if let Some((node_expr, attr_name)) = parse_attr_branch(branch)? {
            let nodes = select_branch(context, &node_expr)?;
            for node in nodes {
                if let Some(value) = node_attr(node, &attr_name) {
                    output.push(XPathMatch::Attr(value));
                    if output.len() >= MAX_RESULTS {
                        return Ok(output);
                    }
                }
            }
            continue;
        }
        let nodes = select_branch(context, branch)?;
        for node in nodes {
            if !output.iter().any(|existing| match existing {
                XPathMatch::Node(existing_node) => existing_node.id() == node.id(),
                XPathMatch::Attr(_) => false,
            }) {
                output.push(XPathMatch::Node(node));
                if output.len() >= MAX_RESULTS {
                    return Ok(output);
                }
            }
        }
    }
    Ok(output)
}

fn parse_attr_branch(branch: &str) -> Result<Option<(String, String)>, String> {
    let trimmed = branch.trim();
    let parse_attr_name = |seg: &str| -> Option<String> {
        let name = seg
            .strip_prefix('@')
            .or_else(|| seg.strip_prefix("attribute::"))?
            .trim();
        if name.is_empty()
            || name.contains('/')
            || name.contains('[')
            || name.contains(']')
            || name.contains('(')
            || name.contains(')')
            || name.chars().any(char::is_whitespace)
        {
            return None;
        }
        Some(name.to_string())
    };
    if let Some(attr) = parse_attr_name(trimmed) {
        return Ok(Some((".".into(), attr)));
    }
    let bytes = trimmed.as_bytes();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut quote: Option<u8> = None;
    let mut last_slash: Option<usize> = None;
    for (index, byte) in bytes.iter().enumerate() {
        if let Some(quote_char) = quote {
            if *byte == quote_char {
                quote = None;
            }
        } else {
            match *byte {
                b'\'' | b'"' => quote = Some(*byte),
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b'(' => paren += 1,
                b')' => paren -= 1,
                b'/' if bracket == 0 && paren == 0 => last_slash = Some(index),
                _ => {}
            }
        }
    }
    let Some(slash_idx) = last_slash else {
        return Ok(None);
    };
    let tail = trimmed[slash_idx + 1..].trim();
    let Some(attr) = parse_attr_name(tail) else {
        return Ok(None);
    };
    let prefix = trimmed[..slash_idx].trim();
    let node_expr = if prefix.is_empty() {
        "/*".to_string()
    } else if prefix == "/" {
        "//*".to_string()
    } else if prefix.ends_with('/') {
        format!("{prefix}*")
    } else {
        prefix.to_string()
    };
    Ok(Some((node_expr, attr)))
}

fn select_branch<'a>(
    context: NodeRef<'a, Node>,
    branch: &str,
) -> Result<Vec<NodeRef<'a, Node>>, String> {
    let (absolute, steps) = parse_path(branch)?;
    let mut current = vec![if absolute {
        document_root(context)
    } else {
        context
    }];
    for step in steps {
        current = apply_step(current, &step)?;
        if current.is_empty() {
            break;
        }
    }
    Ok(current)
}

/// 对 scraper 文档树中的任意节点执行 XPath 子集查询。
///
/// 以 `//` 开头的分支按 Kazumi/前端选择器的常见语义解释为「当前节点的后代」，
/// 而不是强制回到整个文档根；这使 `road.queryXPath("//a")` 与上游行为一致。
/// 只有单个 `/` 开头才会回到文档根。
pub fn select<'a>(
    context: NodeRef<'a, Node>,
    expression: &str,
) -> Result<Vec<NodeRef<'a, Node>>, String> {
    let expression = expression.trim();
    if expression.is_empty() {
        return Err("XPath 表达式不能为空".into());
    }
    let branches = split_top_level(expression, '|');
    if branches.is_empty() {
        return Err("XPath 表达式不能为空".into());
    }
    let mut output: Vec<NodeRef<'a, Node>> = Vec::new();
    for branch in branches {
        let branch = branch.trim();
        if branch.is_empty() {
            return Err(format!("XPath 表达式有空分支: {expression}"));
        }
        let current = select_branch(context, branch)?;
        for node in current {
            if !output.iter().any(|existing| existing.id() == node.id()) {
                output.push(node);
                if output.len() >= MAX_RESULTS {
                    return Ok(output);
                }
            }
        }
    }
    Ok(output)
}

fn document_root(mut node: NodeRef<'_, Node>) -> NodeRef<'_, Node> {
    while let Some(parent) = node.parent() {
        node = parent;
    }
    node
}

fn parse_path(expression: &str) -> Result<(bool, Vec<Step>), String> {
    let source = expression.trim();
    if source == "." {
        return Ok((false, Vec::new()));
    }

    let mut index = 0usize;
    let mut absolute = false;
    let mut next_axis = Axis::Child;
    if source.starts_with(".//") {
        index = 3;
        next_axis = Axis::Descendant;
    } else if source.starts_with("//") {
        index = 2;
        next_axis = Axis::Descendant;
    } else if source.starts_with('/') {
        index = 1;
        absolute = true;
    } else if source.starts_with("./") {
        index = 2;
    }

    let bytes = source.as_bytes();
    let mut steps = Vec::new();
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if steps.len() >= MAX_STEPS {
            return Err("XPath 路径过长".into());
        }
        let start = index;
        let mut bracket_depth = 0i32;
        let mut paren_depth = 0i32;
        let mut quote: Option<u8> = None;
        while index < bytes.len() {
            let byte = bytes[index];
            if let Some(quote_char) = quote {
                if byte == quote_char {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b'[' => bracket_depth += 1,
                    b']' => bracket_depth -= 1,
                    b'(' => paren_depth += 1,
                    b')' => paren_depth -= 1,
                    b'/' if bracket_depth == 0 && paren_depth == 0 => break,
                    _ => {}
                }
            }
            index += 1;
        }
        if bracket_depth != 0 || paren_depth != 0 || quote.is_some() {
            return Err(format!("XPath 括号或引号不完整: {source}"));
        }
        let raw_step = source[start..index].trim();
        if !raw_step.is_empty() {
            let mut step = parse_step(raw_step, next_axis.clone())?;
            if raw_step == "." {
                step.axis = Axis::SelfNode;
                step.name = "*".into();
            }
            steps.push(step);
        }
        if index >= bytes.len() {
            break;
        }
        if source[index..].starts_with("//") {
            next_axis = Axis::Descendant;
            index += 2;
        } else {
            next_axis = Axis::Child;
            index += 1;
        }
    }
    if steps.is_empty() {
        return Err(format!("XPath 表达式没有路径步骤: {source}"));
    }
    Ok((absolute, steps))
}

fn parse_step(raw: &str, default_axis: Axis) -> Result<Step, String> {
    let (axis, rest) = if let Some(position) = find_top_level_axis_separator(raw) {
        let axis_name = raw[..position].trim();
        let axis = match axis_name {
            "child" => Axis::Child,
            "descendant" => Axis::Descendant,
            "self" => Axis::SelfNode,
            "parent" => Axis::Parent,
            "ancestor" => Axis::Ancestor,
            "ancestor-or-self" => Axis::AncestorOrSelf,
            "descendant-or-self" => Axis::DescendantOrSelf,
            "following-sibling" => Axis::FollowingSibling,
            "preceding-sibling" => Axis::PrecedingSibling,
            other => return Err(format!("不支持的 XPath 轴: {other}")),
        };
        (axis, raw[position + 2..].trim())
    } else {
        (default_axis, raw.trim())
    };

    let mut name_end = rest.len();
    if let Some(position) = rest.find('[') {
        name_end = position;
    }
    let name = rest[..name_end].trim();
    if name.is_empty() {
        return Err(format!("XPath 步骤缺少节点名: {raw}"));
    }
    if name == "." {
        return Ok(Step {
            axis: Axis::SelfNode,
            name: "*".into(),
            predicates: Vec::new(),
        });
    }
    if name.contains('/') {
        return Err(format!("不支持的 XPath 节点测试: {name}"));
    }

    let mut predicates = Vec::new();
    let bytes = rest.as_bytes();
    let mut index = name_end;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if bytes[index] != b'[' {
            return Err(format!("XPath 谓词格式错误: {raw}"));
        }
        let start = index + 1;
        index += 1;
        let mut depth = 1i32;
        let mut paren_depth = 0i32;
        let mut quote: Option<u8> = None;
        while index < bytes.len() {
            let byte = bytes[index];
            if let Some(quote_char) = quote {
                if byte == quote_char {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b'(' => paren_depth += 1,
                    b')' => paren_depth -= 1,
                    b'[' if paren_depth == 0 => depth += 1,
                    b']' if paren_depth == 0 => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            index += 1;
        }
        if depth != 0 || paren_depth != 0 || quote.is_some() {
            return Err(format!("XPath 谓词括号或引号不完整: {raw}"));
        }
        predicates.push(rest[start..index].trim().to_string());
        index += 1;
    }

    Ok(Step {
        axis,
        name: name.to_string(),
        predicates,
    })
}

fn find_top_level_axis_separator(raw: &str) -> Option<usize> {
    let bytes = raw.as_bytes();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut quote: Option<u8> = None;
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_char) = quote {
            if byte == quote_char {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b'(' => paren += 1,
                b')' => paren -= 1,
                b':' if bracket == 0 && paren == 0 && bytes[index + 1] == b':' => {
                    return Some(index);
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn apply_step<'a>(
    contexts: Vec<NodeRef<'a, Node>>,
    step: &Step,
) -> Result<Vec<NodeRef<'a, Node>>, String> {
    let mut output = Vec::new();
    match step.axis {
        Axis::Child => {
            for context in &contexts {
                let candidates: Vec<_> = context
                    .children()
                    .filter(|node| matches_test(*node, &step.name))
                    .collect();
                let filtered = apply_predicates(candidates, &step.predicates)?;
                push_unique(&mut output, filtered);
            }
        }
        Axis::Descendant => {
            // 标准 `//step` 语义：descendant-or-self::node()/child::step。
            // 位置谓词（如 `div[2]`）按「每个父节点下的第 N 个 div」计算。
            for context in &contexts {
                let mut parents = Vec::new();
                let mut seen = HashSet::new();
                for node in std::iter::once(*context).chain(context.descendants()) {
                    if seen.insert(node.id()) {
                        parents.push(node);
                    }
                }
                for parent in parents {
                    let candidates: Vec<_> = parent
                        .children()
                        .filter(|node| matches_test(*node, &step.name))
                        .collect();
                    let filtered = apply_predicates(candidates, &step.predicates)?;
                    push_unique(&mut output, filtered);
                }
            }
        }
        Axis::SelfNode => {
            for context in &contexts {
                if matches_test(*context, &step.name) {
                    let filtered = apply_predicates(vec![*context], &step.predicates)?;
                    push_unique(&mut output, filtered);
                }
            }
        }
        Axis::Parent => {
            for context in &contexts {
                if let Some(parent) = context.parent() {
                    if matches_test(parent, &step.name) {
                        let filtered = apply_predicates(vec![parent], &step.predicates)?;
                        push_unique(&mut output, filtered);
                    }
                }
            }
        }
        Axis::Ancestor | Axis::AncestorOrSelf => {
            for context in &contexts {
                let mut candidates = Vec::new();
                if step.axis == Axis::AncestorOrSelf && matches_test(*context, &step.name) {
                    candidates.push(*context);
                }
                for ancestor in context.ancestors().skip(1) {
                    if matches_test(ancestor, &step.name) {
                        candidates.push(ancestor);
                    }
                }
                let filtered = apply_predicates(candidates, &step.predicates)?;
                push_unique(&mut output, filtered);
            }
        }
        Axis::DescendantOrSelf => {
            for context in &contexts {
                let candidates: Vec<_> = std::iter::once(*context)
                    .chain(context.descendants())
                    .filter(|node| matches_test(*node, &step.name))
                    .collect();
                let filtered = apply_predicates(candidates, &step.predicates)?;
                push_unique(&mut output, filtered);
            }
        }
        Axis::FollowingSibling | Axis::PrecedingSibling => {
            for context in &contexts {
                let mut candidates = Vec::new();
                if step.axis == Axis::FollowingSibling {
                    let mut next = context.next_sibling();
                    while let Some(node) = next {
                        if matches_test(node, &step.name) {
                            candidates.push(node);
                        }
                        next = node.next_sibling();
                    }
                } else {
                    let mut previous = context.prev_sibling();
                    while let Some(node) = previous {
                        if matches_test(node, &step.name) {
                            candidates.push(node);
                        }
                        previous = node.prev_sibling();
                    }
                }
                let filtered = apply_predicates(candidates, &step.predicates)?;
                push_unique(&mut output, filtered);
            }
        }
    }
    Ok(output)
}

fn push_unique<'a>(output: &mut Vec<NodeRef<'a, Node>>, nodes: Vec<NodeRef<'a, Node>>) {
    for node in nodes {
        if output.len() >= MAX_RESULTS {
            break;
        }
        if !output.iter().any(|existing| existing.id() == node.id()) {
            output.push(node);
        }
    }
}

fn matches_test(node: NodeRef<'_, Node>, test: &str) -> bool {
    match node.value() {
        Node::Element(element) => {
            test == "*" || test == "node()" || element.name().eq_ignore_ascii_case(test)
        }
        Node::Text(_) => test == "text()" || test == "node()",
        _ => test == "node()",
    }
}

fn apply_predicates<'a>(
    mut nodes: Vec<NodeRef<'a, Node>>,
    predicates: &[String],
) -> Result<Vec<NodeRef<'a, Node>>, String> {
    for predicate in predicates {
        let trimmed = predicate.trim();
        if trimmed.is_empty() {
            return Err("XPath 空谓词".into());
        }
        if let Ok(position) = trimmed.parse::<usize>() {
            if position == 0 || position > nodes.len() {
                nodes.clear();
            } else {
                nodes = vec![nodes[position - 1]];
            }
            continue;
        }
        let last = nodes.len();
        let mut filtered = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let value = eval_predicate(*node, trimmed, index + 1, last)?;
            if value.truthy(index + 1) {
                filtered.push(*node);
            }
        }
        nodes = filtered;
    }
    Ok(nodes)
}

fn eval_predicate(
    node: NodeRef<'_, Node>,
    expression: &str,
    position: usize,
    last: usize,
) -> Result<PredValue, String> {
    let expression = strip_outer_parens(expression.trim());
    if expression.is_empty() {
        return Err("XPath 空谓词".into());
    }
    if let Some(parts) = split_keyword_top_level(expression, "or") {
        let mut result = false;
        for part in parts {
            if eval_predicate(node, &part, position, last)?.truthy(position) {
                result = true;
                break;
            }
        }
        return Ok(PredValue::Bool(result));
    }
    if let Some(parts) = split_keyword_top_level(expression, "and") {
        let mut result = true;
        for part in parts {
            if !eval_predicate(node, &part, position, last)?.truthy(position) {
                result = false;
                break;
            }
        }
        return Ok(PredValue::Bool(result));
    }
    if let Some(inner) = function_body(expression, "not") {
        return Ok(PredValue::Bool(
            !eval_predicate(node, &inner, position, last)?.truthy(position),
        ));
    }

    if let Some((left, operator, right)) = split_comparison(expression) {
        let left_value = eval_predicate(node, &left, position, last)?;
        let right_value = eval_predicate(node, &right, position, last)?;
        let numeric_pair = match (&left_value, &right_value) {
            (PredValue::Number(a), _) => right_value.as_number().map(|b| (*a, b)),
            (_, PredValue::Number(b)) => left_value.as_number().map(|a| (a, *b)),
            _ => left_value.as_number().zip(right_value.as_number()),
        };
        let equal = match numeric_pair {
            Some((a, b)) => (a - b).abs() < f64::EPSILON,
            None => left_value.text() == right_value.text(),
        };
        return Ok(PredValue::Bool(match operator {
            "=" => equal,
            "!=" => !equal,
            "<" => numeric_pair
                .map(|(a, b)| a < b)
                .unwrap_or_else(|| left_value.text() < right_value.text()),
            ">" => numeric_pair
                .map(|(a, b)| a > b)
                .unwrap_or_else(|| left_value.text() > right_value.text()),
            "<=" => numeric_pair
                .map(|(a, b)| a <= b)
                .unwrap_or_else(|| left_value.text() <= right_value.text()),
            ">=" => numeric_pair
                .map(|(a, b)| a >= b)
                .unwrap_or_else(|| left_value.text() >= right_value.text()),
            _ => false,
        }));
    }

    if let Some((name, args)) = parse_function_call(expression) {
        let mut values = Vec::new();
        for arg in split_top_level_commas(&args) {
            values.push(eval_predicate(node, &arg, position, last)?);
        }
        return match (name.as_str(), values.as_slice()) {
            ("contains", [first, second]) => {
                Ok(PredValue::Bool(first.text().contains(&second.text())))
            }
            ("starts-with", [first, second]) => {
                Ok(PredValue::Bool(first.text().starts_with(&second.text())))
            }
            ("ends-with", [first, second]) => {
                Ok(PredValue::Bool(first.text().ends_with(&second.text())))
            }
            ("normalize-space", [first]) => {
                let normalized = first
                    .text()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                Ok(PredValue::Text(normalized))
            }
            ("normalize-space", []) => Ok(PredValue::Text(
                node_text(node)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            )),
            ("string", [first]) => Ok(PredValue::Text(first.text())),
            ("string-length", [first]) => {
                Ok(PredValue::Number(first.text().chars().count() as f64))
            }
            ("position", []) => Ok(PredValue::Number(position as f64)),
            ("last", []) => Ok(PredValue::Number(last as f64)),
            ("text", []) => Ok(PredValue::Text(node_text(node))),
            ("true", []) => Ok(PredValue::Bool(true)),
            ("false", []) => Ok(PredValue::Bool(false)),
            _ => Err(format!("不支持的 XPath 谓词函数: {expression}")),
        };
    }

    if expression == "." || expression == "text()" {
        return Ok(PredValue::Text(node_text(node)));
    }
    if expression == "position()" {
        return Ok(PredValue::Number(position as f64));
    }
    if expression == "last()" {
        return Ok(PredValue::Number(last as f64));
    }
    if let Some(attribute) = expression.strip_prefix('@') {
        return Ok(match node_attr(node, attribute.trim()) {
            Some(value) => PredValue::Text(value),
            // XPath 的缺失属性是空节点集，转成字符串是空串。不能用 Bool(false)：
            // 它的文本是 "false"，会让 contains(@class,'a') 这类谓词误匹配全部节点。
            None => PredValue::Text(String::new()),
        });
    }
    if let Some(value) = parse_literal(expression) {
        return Ok(PredValue::Text(value));
    }
    if let Ok(value) = expression.parse::<f64>() {
        return Ok(PredValue::Number(value));
    }
    if looks_like_subpath(expression) {
        let matches = select_matches(node, expression)?;
        return Ok(match matches.into_iter().next() {
            Some(first) => PredValue::NodeText(first.text()),
            None => PredValue::Text(String::new()),
        });
    }
    Err(format!("不支持的 XPath 谓词: {expression}"))
}

fn looks_like_subpath(expression: &str) -> bool {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return false;
    }
    let first = trimmed.chars().next().unwrap_or_default();
    if first == '.' || first == '/' || first == '*' || first == '@' {
        return true;
    }
    if trimmed.contains('/') || trimmed.contains('[') || trimmed.contains("::") {
        return first.is_ascii_alphabetic() || first == '_';
    }
    trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':')
        && first.is_ascii_alphabetic()
}

fn parse_literal(expression: &str) -> Option<String> {
    if expression.len() >= 2 {
        let quote = expression.chars().next()?;
        if quote == '\'' || quote == '"' {
            let rest = &expression[quote.len_utf8()..];
            if rest.ends_with(quote) {
                return Some(rest[..rest.len() - quote.len_utf8()].to_string());
            }
        }
    }
    None
}

fn parse_function_call(expression: &str) -> Option<(String, String)> {
    let open = expression.find('(')?;
    if !expression.ends_with(')') {
        return None;
    }
    let name = expression[..open].trim();
    if name.is_empty() || name.contains('/') || name.contains('[') {
        return None;
    }
    let inside = &expression[open + 1..expression.len() - 1];
    Some((name.to_string(), inside.to_string()))
}

fn function_body(expression: &str, name: &str) -> Option<String> {
    if let Some((function_name, args)) = parse_function_call(expression) {
        if function_name == name {
            let values = split_top_level_commas(&args);
            if values.len() == 1 {
                return Some(values[0].clone());
            }
        }
    }
    None
}

fn split_top_level_commas(expression: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let bytes = expression.as_bytes();
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<u8> = None;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_char) = quote {
            if byte == quote_char {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'(' => paren += 1,
                b')' => paren -= 1,
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b',' if paren == 0 && bracket == 0 => {
                    parts.push(expression[start..index].trim().to_string());
                    start = index + 1;
                }
                _ => {}
            }
        }
        index += 1;
    }
    if start <= expression.len() {
        let last = expression[start..].trim();
        if !last.is_empty() || !parts.is_empty() {
            parts.push(last.to_string());
        }
    }
    if expression.trim().is_empty() {
        Vec::new()
    } else {
        parts
    }
}

fn strip_outer_parens(mut expression: &str) -> &str {
    loop {
        let bytes = expression.as_bytes();
        if bytes.first() != Some(&b'(') || bytes.last() != Some(&b')') {
            return expression;
        }
        let mut depth = 0i32;
        let mut quote: Option<u8> = None;
        let mut closes_at_end = true;
        for (index, byte) in bytes.iter().enumerate() {
            if let Some(quote_char) = quote {
                if *byte == quote_char {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(*byte),
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 && index + 1 < bytes.len() {
                            closes_at_end = false;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !closes_at_end || depth != 0 {
            return expression;
        }
        expression = expression[1..expression.len() - 1].trim();
    }
}

fn split_comparison(expression: &str) -> Option<(String, &'static str, String)> {
    let bytes = expression.as_bytes();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut quote: Option<u8> = None;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_char) = quote {
            if byte == quote_char {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b'(' => paren += 1,
                b')' => paren -= 1,
                _ if bracket == 0 && paren == 0 => {
                    let rest = &expression[index..];
                    let operator = if rest.starts_with("!=") {
                        Some("!=")
                    } else if rest.starts_with("<=") {
                        Some("<=")
                    } else if rest.starts_with(">=") {
                        Some(">=")
                    } else if rest.starts_with('=') {
                        Some("=")
                    } else if rest.starts_with('<') {
                        Some("<")
                    } else if rest.starts_with('>') {
                        Some(">")
                    } else {
                        None
                    };
                    if let Some(operator) = operator {
                        let left = expression[..index].trim();
                        let right = expression[index + operator.len()..].trim();
                        if left.is_empty() || right.is_empty() {
                            return None;
                        }
                        return Some((left.to_string(), operator, right.to_string()));
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn split_keyword_top_level(expression: &str, keyword: &str) -> Option<Vec<String>> {
    let bytes = expression.as_bytes();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut quote: Option<u8> = None;
    let keyword_bytes = keyword.as_bytes();
    let mut separators: Vec<(usize, usize)> = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_char) = quote {
            if byte == quote_char {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b'(' => paren += 1,
                b')' => paren -= 1,
                _ if bracket == 0
                    && paren == 0
                    && index + keyword_bytes.len() <= bytes.len()
                    && expression[index..].starts_with(keyword)
                    && (index == 0 || bytes[index - 1].is_ascii_whitespace())
                    && (index + keyword_bytes.len() == bytes.len()
                        || bytes[index + keyword_bytes.len()].is_ascii_whitespace()) =>
                {
                    separators.push((index, index + keyword_bytes.len()));
                    index += keyword_bytes.len();
                }
                _ => {}
            }
        }
        index += 1;
    }
    if separators.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for (keyword_start, keyword_end) in separators {
        parts.push(expression[start..keyword_start].trim().to_string());
        start = keyword_end;
    }
    parts.push(expression[start..].trim().to_string());
    Some(parts)
}

fn split_top_level(expression: &str, separator: char) -> Vec<&str> {
    let bytes = expression.as_bytes();
    let separator = separator as u8;
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut quote: Option<u8> = None;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_char) = quote {
            if byte == quote_char {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'[' => bracket += 1,
                b']' => bracket -= 1,
                b'(' => paren += 1,
                b')' => paren -= 1,
                _ if byte == separator && bracket == 0 && paren == 0 => {
                    parts.push(&expression[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
        index += 1;
    }
    parts.push(&expression[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_values(html: &str, expression: &str) -> Vec<String> {
        let document = scraper::Html::parse_document(html);
        select(document.tree.root(), expression)
            .unwrap()
            .into_iter()
            .map(node_text)
            .collect()
    }

    #[test]
    fn supports_contains_chained_predicates_and_positions() {
        let html = r#"
          <main>
            <div class="video-card hot" data-id="a"> 第一集 </div>
            <div class="video-card" data-id="b"> 第二集 </div>
            <section class="episode-panel"><div class="episode-list">
              <a href="/ep1">EP1</a><a href="/ep2">EP2</a>
            </div></section>
          </main>"#;
        assert_eq!(
            text_values(html, "//div[contains(@class,'video-card')][1]"),
            vec![" 第一集 "]
        );
        assert_eq!(
            text_values(
                html,
                "//section[contains(@class,'episode-panel')]//div[contains(@class,'episode-list')]"
            ),
            vec!["\n              EP1EP2\n            "]
        );
        assert_eq!(
            text_values(html, "//div[@class='video-card'][@data-id='b']"),
            vec![" 第二集 "]
        );
        assert_eq!(text_values(html, "//section/div/a[2]"), vec!["EP2"]);
    }

    #[test]
    fn supports_starts_with_union_relative_dot_and_ancestor_axis() {
        let html = r#"
          <html><head><link rel="canonical" href="/canonical"></head><body>
            <div id="playlist1" class="lists-box">
              <a href="/index.php/vod/play/id/1.html">第一话</a>
              <a href="/index.php/vod/play/id/2.html">第二话</a>
            </div>
            <div class="episode-grid"><button>x</button><a href="/e/1">1</a><a href="/e/2">2</a></div>
            <a class="external" href="/outside">outside</a>
          </body></html>"#;
        assert_eq!(
            text_values(html, "//div[starts-with(@id, 'playlist')][contains(@class, 'lists-box')]//a[contains(@href, '/index.php/vod/play/')]"),
            vec!["第一话", "第二话"]
        );
        let document = scraper::Html::parse_document(html);
        let roads = select(document.tree.root(), "//div[@class='episode-grid']").unwrap();
        let episodes = select(roads[0], "//a").unwrap();
        assert_eq!(episodes.len(), 2);
        assert_eq!(node_text(episodes[0]), "1");
        let document = scraper::Html::parse_document(html);
        let grid = select(document.tree.root(), "//div[@class='episode-grid']").unwrap();
        let union = select(
            grid[0],
            "//button/ancestor::html//link[@rel='canonical'] | //a",
        )
        .unwrap();
        assert_eq!(union.len(), 3);
        assert_eq!(node_attr(union[0], "href").as_deref(), Some("/canonical"));
        assert_eq!(node_text(union[1]), "1");
        assert_eq!(node_text(union[2]), "2");
    }

    #[test]
    fn supports_self_and_direct_text_node_selection() {
        let document = scraper::Html::parse_document(
            r#"<a class="video-card" href="/v/1"><span>标题</span></a>"#,
        );
        let links = select(document.tree.root(), "//a[contains(@class,'video-card')]").unwrap();
        let same = select(links[0], ".").unwrap();
        assert_eq!(same[0].id(), links[0].id());
        assert_eq!(node_attr(same[0], "href").as_deref(), Some("/v/1"));

        let document =
            scraper::Html::parse_document(r#"<section><div>一</div><div>二</div></section>"#);
        let values: Vec<_> = select(document.tree.root(), "//section/div[2]/text()")
            .unwrap()
            .into_iter()
            .map(node_text)
            .collect();
        assert_eq!(values, vec!["二"]);
    }

    #[test]
    fn malformed_xpath_is_an_error_instead_of_matching_everything() {
        let document = scraper::Html::parse_document("<div><a>x</a></div>");
        assert!(select(document.tree.root(), "//div[contains(@class,'x')").is_err());
        assert!(select(document.tree.root(), "//div/unknown::a").is_err());
    }

    #[test]
    fn query_fragment_makes_its_first_element_the_context() {
        let result = query_fragment_json(
            r#"<div class="road"><a href="/one">第一集</a><a href="/two">第二集</a></div>"#,
            ".//a[contains(@href, '/')]",
        )
        .unwrap();
        let nodes: Vec<XPathNode> = serde_json::from_str(&result).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].a.get("href").map(String::as_str), Some("/one"));
        assert_eq!(nodes[0].x, "第一集");
        assert!(nodes[0].html.starts_with("<a "));
        let direct: Vec<XPathNode> = serde_json::from_str(
            &query_fragment_json(
                r#"<div class="road"><a href="/one">第一集</a></div>"#,
                "./a",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].x, "第一集");
    }

    #[test]
    fn numeric_comparison_handles_multi_digit_positions() {
        let items: String = (1..=12).map(|i| format!("<li>第{i}集</li>")).collect();
        let html = format!("<ul>{items}</ul>");
        let matched = text_values(&html, "//li[position() > 2 and position() <= 10]");
        assert_eq!(matched.len(), 8);
        assert_eq!(matched.first().map(String::as_str), Some("第3集"));
        assert_eq!(matched.last().map(String::as_str), Some("第10集"));
        assert_eq!(text_values(&html, "//li[position() >= 10]").len(), 3);
        assert_eq!(text_values(&html, "//li[position() < 3]").len(), 2);
    }

    #[test]
    fn supports_attribute_step_and_subpath_predicates() {
        let html = r#"
          <div class="list">
            <div class="card"><a href="/v/1"></a><span class="tag ok">新</span></div>
            <div class="card"><a href="/v/2">番剧二</a><span class="tag">旧</span></div>
            <div class="card"><span class="tag ok">无链接</span></div>
          </div>"#;
        let doc = scraper::Html::parse_document(html);
        assert!(is_attribute_expression("//div[.//a]/a/@href"));
        assert_eq!(
            select_strings(doc.tree.root(), "//div[.//a]/a/@href").unwrap(),
            vec!["/v/1", "/v/2"]
        );
        assert_eq!(
            text_values(
                html,
                "//div[@class='card'][span[contains(@class,'ok')]]/span"
            ),
            vec!["新", "无链接"]
        );
        assert_eq!(
            text_values(html, "//div[@class='card'][not(a)]/span"),
            vec!["无链接"]
        );
        let attr_nodes: Vec<XPathNode> =
            serde_json::from_str(&query_fragment_json(
                r#"<div class="card"><a href="/v/9">标题</a></div>"#,
                "./a/@href",
            )
            .unwrap())
            .unwrap();
        assert_eq!(attr_nodes.len(), 1);
        assert_eq!(attr_nodes[0].t, "#attr");
        assert_eq!(attr_nodes[0].x, "/v/9");
        assert_eq!(
            select_strings(doc.tree.root(), "//div[@class='card'][./a/@href='/v/2']/a").unwrap(),
            vec!["番剧二"]
        );
    }
}
