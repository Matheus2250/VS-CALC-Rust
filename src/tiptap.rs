use serde_json::{json, Map, Value};
use std::collections::HashMap;

const MAX_DEPTH: usize = 32;

/// Converts a stored TipTap document into the markdown-like editable text.
/// Top-level blocks that cannot be represented exactly are emitted as `tiptap-json` fences.
pub fn tiptap_to_markdown(document: &Value) -> String {
    if let Value::String(text) = document {
        return text.clone();
    }
    let Some(obj) = document.as_object() else {
        return String::new();
    };
    let Some(content) = obj.get("content").and_then(Value::as_array) else {
        if let Some(text) = obj.get("text").and_then(Value::as_str) {
            return text.to_string();
        }
        return String::new();
    };
    let content: Vec<Value> = content.iter().map(|node| unstyle_edge_spaces(node, 0)).collect();
    let mut blocks: Vec<String> = Vec::with_capacity(content.len());
    for (index, node) in content.iter().enumerate() {
        let mut block = render_top_level_block(node);
        if let (Some(previous), Some(text)) = (index.checked_sub(1).map(|i| &content[i]), blocks.last()) {
            if !stays_separate(previous, text, node, &block) {
                block = render_json_fence(node);
            }
        }
        blocks.push(block);
    }
    let mut out = blocks.join("\n");
    if blocks.last().map(|b| b.is_empty()).unwrap_or(false) {
        // A trailing empty paragraph needs one extra newline so `str::lines()` sees it.
        out.push('\n');
    }
    out
}

/// Converts the editor's markdown-like text into a TipTap document.
pub fn markdown_to_tiptap(text: &str) -> Value {
    if text.is_empty() {
        return json!({ "type": "doc", "content": [] });
    }
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let content = parse_blocks(&lines, 0);
    json!({ "type": "doc", "content": content })
}

fn render_top_level_block(node: &Value) -> String {
    if let Some(rendered) = render_block(node, 0, 0) {
        if rendered.is_empty() {
            if normalize_node(node) == json!({ "type": "paragraph" }) {
                return rendered;
            }
        } else if let Some(parsed) = parse_single_block(&rendered) {
            if normalize_node(&parsed) == normalize_node(node) {
                return rendered;
            }
        }
    }
    render_json_fence(node)
}

/// `**Mass: **10` is not valid markdown. A bold or italic space looks like a plain one, so spaces at
/// the edges of such text move out of it: `**Mass:** 10`. Calculator exports rely on this.
fn unstyle_edge_spaces(node: &Value, depth: usize) -> Value {
    let Some(children) = node.get("content").and_then(Value::as_array) else {
        return node.clone();
    };
    if depth > MAX_DEPTH {
        return node.clone();
    }
    let mut out: Vec<Value> = Vec::with_capacity(children.len());
    for child in children {
        let text = child.get("text").and_then(Value::as_str).unwrap_or("");
        let core = text.trim_matches(' ');
        let only_bold_or_italic = child
            .get("marks")
            .and_then(Value::as_array)
            .is_some_and(|marks| {
                !marks.is_empty()
                    && marks.iter().all(|mark| {
                        matches!(mark.get("type").and_then(Value::as_str), Some("bold" | "italic"))
                    })
            });
        if !only_bold_or_italic || core.len() == text.len() {
            push_merging_plain_text(&mut out, unstyle_edge_spaces(child, depth + 1));
            continue;
        }
        let start = text.len() - text.trim_start_matches(' ').len();
        let (leading, rest) = text.split_at(start);
        let trailing = &rest[core.len()..];
        if !leading.is_empty() {
            push_merging_plain_text(&mut out, json!({ "type": "text", "text": leading }));
        }
        if !core.is_empty() {
            let mut styled = child.clone();
            styled["text"] = json!(core);
            out.push(styled);
        }
        if !trailing.is_empty() {
            push_merging_plain_text(&mut out, json!({ "type": "text", "text": trailing }));
        }
    }
    let mut node = node.clone();
    node["content"] = Value::Array(out);
    node
}

fn push_merging_plain_text(out: &mut Vec<Value>, node: Value) {
    fn plain(node: &Value) -> Option<&str> {
        let marks = node.get("marks").and_then(Value::as_array);
        if marks.is_some_and(|marks| !marks.is_empty()) {
            return None;
        }
        node.get("text").and_then(Value::as_str)
    }
    if let Some(joined) = out
        .last()
        .and_then(plain)
        .zip(plain(&node))
        .map(|(a, b)| format!("{a}{b}"))
    {
        out.pop();
        out.push(json!({ "type": "text", "text": joined }));
    } else {
        out.push(node);
    }
}

/// Two neighbours can each be exact and still merge when read together, such as two bullet lists in
/// a row or a list followed by an indented paragraph.
fn stays_separate(previous: &Value, previous_text: &str, node: &Value, text: &str) -> bool {
    let end = if text.is_empty() { "\n" } else { "" };
    let doc = markdown_to_tiptap(&format!("{previous_text}\n{text}{end}"));
    match doc.get("content").and_then(Value::as_array).map(Vec::as_slice) {
        Some([a, b]) => {
            normalize_node(a) == normalize_node(previous) && normalize_node(b) == normalize_node(node)
        }
        _ => false,
    }
}

fn parse_single_block(text: &str) -> Option<Value> {
    let doc = markdown_to_tiptap(text);
    let content = doc.get("content")?.as_array()?;
    if content.len() == 1 {
        content.get(0).cloned()
    } else {
        None
    }
}

fn render_json_fence(node: &Value) -> String {
    let serialized = match serde_json::to_string(node) {
        Ok(s) => s,
        Err(_) => String::from("null"),
    };
    let fence = fence_for_content(&serialized);
    let mut lines = vec![format!("{fence}tiptap-json")];
    for line in serialized.split('\n') {
        lines.push(line.to_string());
    }
    lines.push(fence);
    lines.join("\n")
}

fn fence_for_content(content: &str) -> String {
    let mut max_run = 0usize;
    let mut run = 0usize;
    for c in content.chars() {
        if c == '`' {
            run += 1;
            if run > max_run {
                max_run = run;
            }
        } else {
            run = 0;
        }
    }
    let count = (max_run + 1).max(3);
    "`".repeat(count)
}

fn normalize_node(node: &Value) -> Value {
    normalize_node_inner(node, 0)
}

fn normalize_node_inner(node: &Value, depth: usize) -> Value {
    if depth > 64 {
        return Value::Null;
    }
    match node {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| normalize_node_inner(item, depth + 1))
                .collect(),
        ),
        Value::Object(map) => {
            let node_type = map.get("type").and_then(Value::as_str);
            let mut out = Map::new();
            for (key, value) in map {
                if key == "attrs" {
                    match value.as_object() {
                        Some(attrs) => {
                            let mut filtered = Map::new();
                            for (ak, av) in attrs {
                                if av.is_null() {
                                    continue;
                                }
                                if is_default_attr(node_type, ak, av) {
                                    continue;
                                }
                                filtered.insert(ak.clone(), normalize_node_inner(av, depth + 1));
                            }
                            if !filtered.is_empty() {
                                out.insert(key.clone(), Value::Object(filtered));
                            }
                        }
                        None => {
                            if !value.is_null() {
                                out.insert(key.clone(), normalize_node_inner(value, depth + 1));
                            }
                        }
                    }
                } else {
                    out.insert(key.clone(), normalize_node_inner(value, depth + 1));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn is_default_attr(node_type: Option<&str>, key: &str, value: &Value) -> bool {
    match node_type {
        Some("orderedList") => match key {
            "start" => value.as_u64() == Some(1),
            "type" => value.is_null(),
            _ => false,
        },
        Some("tableCell") | Some("tableHeader") => match key {
            "colspan" | "rowspan" => value.as_u64() == Some(1),
            "colwidth" => value.is_null(),
            _ => false,
        },
        Some("codeBlock") => key == "language" && value.is_null(),
        Some("link") => match key {
            "target" => value.as_str() == Some("_blank"),
            "rel" => value.as_str() == Some("noopener noreferrer nofollow"),
            "class" => value.is_null(),
            _ => false,
        },
        _ => false,
    }
}

fn node_content(node: &Value) -> Option<&[Value]> {
    match node.get("content") {
        None => Some(&[]),
        Some(Value::Array(items)) => Some(items.as_slice()),
        Some(_) => None,
    }
}

fn render_block(node: &Value, indent: usize, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    let obj = node.as_object()?;
    let kind = obj.get("type").and_then(Value::as_str)?;
    match kind {
        "paragraph" => render_paragraph(node, indent),
        "heading" => render_heading(node, indent),
        "bulletList" => render_list(node, false, indent, depth),
        "orderedList" => render_list(node, true, indent, depth),
        "blockquote" => render_blockquote(node, indent, depth),
        "codeBlock" => render_code_block(node, indent),
        "horizontalRule" => Some(format!("{}---", "  ".repeat(indent))),
        "image" => render_image(node, indent),
        "table" => render_table(node, indent),
        _ => None,
    }
}

fn render_paragraph(node: &Value, indent: usize) -> Option<String> {
    let content = node_content(node)?;
    if content
        .last()
        .and_then(|last| last.get("type"))
        .and_then(Value::as_str)
        == Some("hardBreak")
    {
        return None;
    }
    let inline = render_inline_nodes(content, true, false, true)?;
    let pad = "  ".repeat(indent);
    let mut lines = Vec::new();
    for line in inline.split('\n') {
        lines.push(format!("{pad}{line}"));
    }
    Some(lines.join("\n"))
}

fn render_heading(node: &Value, indent: usize) -> Option<String> {
    let level = node
        .get("attrs")
        .and_then(Value::as_object)
        .and_then(|attrs| attrs.get("level"))
        .and_then(Value::as_u64)?;
    if !(1..=3).contains(&level) {
        return None;
    }
    let content = node_content(node)?;
    let inline = render_inline_nodes(content, false, false, false)?;
    if inline.contains('\n') || inline.contains('\r') {
        return None;
    }
    Some(format!(
        "{}{} {}",
        "  ".repeat(indent),
        "#".repeat(level as usize),
        inline
    ))
}

fn render_list(node: &Value, ordered: bool, indent: usize, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    let items = node_content(node)?;
    if items.is_empty() {
        return None;
    }
    let start: u64 = if ordered {
        match node
            .get("attrs")
            .and_then(Value::as_object)
            .and_then(|attrs| attrs.get("start"))
        {
            None | Some(Value::Null) => 1,
            Some(value) => value.as_u64()?,
        }
    } else {
        1
    };
    let pad = "  ".repeat(indent);
    let item_pad = "  ".repeat(indent + 1);
    let mut lines: Vec<String> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let item_obj = item.as_object()?;
        if item_obj.get("type").and_then(Value::as_str) != Some("listItem") {
            return None;
        }
        let children = item_obj.get("content")?.as_array()?;
        let first = children.get(0)?;
        let first_obj = first.as_object()?;
        if first_obj.get("type").and_then(Value::as_str) != Some("paragraph") {
            return None;
        }
        let first_content = node_content(first)?;
        if first_content
            .last()
            .and_then(|last| last.get("type"))
            .and_then(Value::as_str)
            == Some("hardBreak")
        {
            return None;
        }
        let inline = render_inline_nodes(first_content, true, false, true)?;
        let marker = if ordered {
            format!("{}.", start.saturating_add(idx as u64))
        } else {
            String::from("-")
        };
        let mut physical = inline.split('\n');
        let first_line = physical.next().unwrap_or("");
        lines.push(format!("{pad}{marker} {first_line}"));
        for extra in physical {
            lines.push(format!("{item_pad}{extra}"));
        }
        for child in children.iter().skip(1) {
            let rendered = render_block(child, indent + 1, depth + 1)?;
            for line in rendered.split('\n') {
                lines.push(line.to_string());
            }
        }
    }
    Some(lines.join("\n"))
}

fn render_blockquote(node: &Value, indent: usize, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    let children = node_content(node)?;
    if children.is_empty() {
        return None;
    }
    let mut inner_lines: Vec<String> = Vec::new();
    for child in children {
        let rendered = render_block(child, 0, depth + 1)?;
        for line in rendered.split('\n') {
            inner_lines.push(line.to_string());
        }
    }
    let pad = "  ".repeat(indent);
    let lines: Vec<String> = inner_lines
        .iter()
        .map(|line| format!("{pad}> {line}"))
        .collect();
    Some(lines.join("\n"))
}

fn render_code_block(node: &Value, indent: usize) -> Option<String> {
    let mut language = String::new();
    if let Some(attrs_value) = node.get("attrs") {
        match attrs_value.as_object() {
            Some(attrs) => {
                if let Some(lang_value) = attrs.get("language") {
                    match lang_value {
                        Value::Null => {}
                        Value::String(s) => {
                            if s.contains('\n') || s.contains('\r') || s.contains('`') {
                                return None;
                            }
                            language = s.clone();
                        }
                        _ => return None,
                    }
                }
            }
            None => {
                if !attrs_value.is_null() {
                    return None;
                }
            }
        }
    }
    let code = match node.get("content") {
        None => String::new(),
        Some(Value::Array(items)) => {
            if items.is_empty() {
                String::new()
            } else if items.len() == 1 {
                let child = items.get(0)?.as_object()?;
                if child.get("type").and_then(Value::as_str) != Some("text") {
                    return None;
                }
                if child.contains_key("marks") || child.contains_key("attrs") {
                    return None;
                }
                child.get("text")?.as_str()?.to_string()
            } else {
                return None;
            }
        }
        Some(_) => return None,
    };
    let fence = fence_for_content(&code);
    let pad = "  ".repeat(indent);
    let mut lines = vec![format!("{pad}{fence}{language}")];
    if !code.is_empty() {
        for part in code.split('\n') {
            lines.push(format!("{pad}{part}"));
        }
    }
    lines.push(format!("{pad}{fence}"));
    Some(lines.join("\n"))
}

fn render_image(node: &Value, indent: usize) -> Option<String> {
    let attrs = node.get("attrs")?.as_object()?;
    let src = attrs.get("src")?.as_str()?;
    if !is_allowed_image_src(src) {
        return None;
    }
    let alt = match attrs.get("alt") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => escape_alt(s)?,
        Some(_) => return None,
    };
    let title = match attrs.get("title") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(escape_title(s)?),
        Some(_) => return None,
    };
    let src_escaped = escape_destination(src)?;
    let mut line = format!("{}![{}]({}", "  ".repeat(indent), alt, src_escaped);
    if let Some(t) = title {
        line.push_str(&format!(" \"{t}\""));
    }
    line.push(')');
    Some(line)
}

fn escape_alt(text: &str) -> Option<String> {
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == ']' {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

fn escape_title(text: &str) -> Option<String> {
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

fn escape_destination(text: &str) -> Option<String> {
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == ')' {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

fn render_table(node: &Value, indent: usize) -> Option<String> {
    let rows = node_content(node)?;
    if rows.is_empty() {
        return None;
    }
    let mut rendered_rows: Vec<Vec<String>> = Vec::with_capacity(rows.len());
    for (row_idx, row) in rows.iter().enumerate() {
        let row_obj = row.as_object()?;
        if row_obj.get("type").and_then(Value::as_str) != Some("tableRow") {
            return None;
        }
        let cells = row_obj.get("content")?.as_array()?;
        if cells.is_empty() {
            return None;
        }
        let expected_type = if row_idx == 0 {
            "tableHeader"
        } else {
            "tableCell"
        };
        let mut rendered_cells = Vec::with_capacity(cells.len());
        for cell in cells {
            let cell_obj = cell.as_object()?;
            if cell_obj.get("type").and_then(Value::as_str) != Some(expected_type) {
                return None;
            }
            let cell_content = cell_obj.get("content")?.as_array()?;
            if cell_content.len() != 1 {
                return None;
            }
            let paragraph = cell_content.get(0)?;
            if paragraph.get("type").and_then(Value::as_str) != Some("paragraph") {
                return None;
            }
            let inline = render_inline_content(paragraph, false, true, false)?;
            if inline.contains('\n') || inline.contains('\r') {
                return None;
            }
            if has_unescaped_pipe(&inline) {
                return None;
            }
            rendered_cells.push(inline);
        }
        rendered_rows.push(rendered_cells);
    }
    let header = rendered_rows.get(0)?;
    let pad = "  ".repeat(indent);
    let mut lines = Vec::new();
    lines.push(format!(
        "{pad}| {} |",
        header.join(" | ")
    ));
    let separators: Vec<&str> = vec!["---"; header.len()];
    lines.push(format!("{pad}| {} |", separators.join(" | ")));
    for row in rendered_rows.iter().skip(1) {
        lines.push(format!("{pad}| {} |", row.join(" | ")));
    }
    Some(lines.join("\n"))
}

fn has_unescaped_pipe(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if c == '|' {
            return true;
        }
        i += 1;
    }
    false
}

fn render_inline_content(
    node: &Value,
    at_line_start: bool,
    in_table: bool,
    allow_hard_break: bool,
) -> Option<String> {
    let nodes = node_content(node)?;
    render_inline_nodes(nodes, at_line_start, in_table, allow_hard_break)
}

fn render_inline_nodes(
    nodes: &[Value],
    at_line_start: bool,
    in_table: bool,
    allow_hard_break: bool,
) -> Option<String> {
    let mut out = String::new();
    let mut line_start = at_line_start;
    for (idx, node) in nodes.iter().enumerate() {
        let obj = node.as_object()?;
        let kind = obj.get("type").and_then(Value::as_str)?;
        match kind {
            "text" => {
                let piece = render_text_node(node, line_start, in_table)?;
                if !piece.is_empty() {
                    out.push_str(&piece);
                    line_start = false;
                }
            }
            "hardBreak" => {
                if !allow_hard_break || idx + 1 == nodes.len() {
                    return None;
                }
                out.push('\\');
                out.push('\n');
                line_start = true;
            }
            _ => return None,
        }
    }
    Some(out)
}

fn render_text_node(node: &Value, at_line_start: bool, in_table: bool) -> Option<String> {
    let obj = node.as_object()?;
    let text = obj.get("text")?.as_str()?;
    if text.is_empty() {
        return Some(String::new());
    }
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    let marks = match obj.get("marks") {
        None => None,
        Some(value) => match value.as_array() {
            Some(arr) => Some(arr.as_slice()),
            None => return None,
        },
    };
    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut underline = false;
    let mut code = false;
    let mut link: Option<String> = None;
    if let Some(mark_list) = marks {
        for mark in mark_list {
            let mark_obj = mark.as_object()?;
            let mark_type = mark_obj.get("type").and_then(Value::as_str)?;
            match mark_type {
                "bold" => bold = true,
                "italic" => italic = true,
                "strike" => strike = true,
                "underline" => underline = true,
                "code" => code = true,
                "link" => {
                    let href = mark_obj
                        .get("attrs")
                        .and_then(Value::as_object)
                        .and_then(|attrs| attrs.get("href"))
                        .and_then(Value::as_str)?;
                    if !is_allowed_link_href(href) || link.is_some() {
                        return None;
                    }
                    link = Some(href.to_string());
                }
                _ => return None,
            }
        }
    }
    if code && (text.contains('\n') || text.contains('\r')) {
        return None;
    }
    let mut opens: Vec<String> = Vec::new();
    let mut closes: Vec<String> = Vec::new();
    if let Some(href) = &link {
        let escaped = escape_destination(href)?;
        opens.push(String::from("["));
        closes.push(format!("]({escaped})"));
    }
    if underline {
        opens.push(String::from("<u>"));
        closes.push(String::from("</u>"));
    }
    if strike {
        opens.push(String::from("~~"));
        closes.push(String::from("~~"));
    }
    if bold {
        opens.push(String::from("**"));
        closes.push(String::from("**"));
    }
    if italic {
        opens.push(String::from("*"));
        closes.push(String::from("*"));
    }
    let body = if code {
        let run = max_backtick_run(text);
        let delim = "`".repeat((run + 1).max(1));
        let needs_pad = text.starts_with('`')
            || text.ends_with('`')
            || text.ends_with('\\')
            || (!text.trim().is_empty() && text.starts_with(' ') && text.ends_with(' '));
        if needs_pad {
            format!("{delim} {text} {delim}")
        } else {
            format!("{delim}{text}{delim}")
        }
    } else {
        let start_of_line = at_line_start && opens.is_empty();
        escape_literal_text(text, start_of_line, in_table)
    };
    let mut out = String::new();
    for open in &opens {
        out.push_str(open);
    }
    out.push_str(&body);
    for close in closes.iter().rev() {
        out.push_str(close);
    }
    Some(out)
}

fn max_backtick_run(text: &str) -> usize {
    let mut max_run = 0usize;
    let mut run = 0usize;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            if run > max_run {
                max_run = run;
            }
        } else {
            run = 0;
        }
    }
    max_run
}

fn escape_literal_text(text: &str, at_line_start: bool, in_table: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0usize;
    let mut at_start = at_line_start;
    while i < chars.len() {
        let c = match chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        if at_start && !c.is_whitespace() {
            if c == '#' || c == '-' || c == '>' || c == '|' {
                out.push('\\');
                out.push(c);
                at_start = false;
                i += 1;
                continue;
            }
            if c.is_ascii_digit() {
                let mut j = i + 1;
                while chars.get(j).map(|ch| ch.is_ascii_digit()).unwrap_or(false) {
                    j += 1;
                }
                if chars.get(j) == Some(&'.')
                    && (j + 1 == chars.len() || chars.get(j + 1) == Some(&' '))
                {
                    for k in i..j {
                        if let Some(&digit) = chars.get(k) {
                            out.push(digit);
                        }
                    }
                    out.push('\\');
                    out.push('.');
                    at_start = false;
                    i = j + 1;
                    continue;
                }
            }
            at_start = false;
        }
        if c == '\\'
            || c == '*'
            || c == '`'
            || c == '~'
            || c == '['
            || c == ']'
            || c == '<'
        {
            out.push('\\');
            out.push(c);
        } else if in_table && c == '|' {
            out.push('\\');
            out.push('|');
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

fn is_allowed_link_href(href: &str) -> bool {
    if href.is_empty() || href.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match url::Url::parse(href) {
        Ok(parsed) => matches!(parsed.scheme(), "http" | "https" | "mailto"),
        Err(_) => false,
    }
}

fn is_allowed_image_src(src: &str) -> bool {
    if src.is_empty() || src.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match url::Url::parse(src) {
        Ok(parsed) => matches!(parsed.scheme(), "http" | "https"),
        Err(_) => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Markdown parsing
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
}

fn parse_blocks(lines: &[String], depth: usize) -> Vec<Value> {
    if depth >= MAX_DEPTH {
        let mut out = Vec::new();
        for line in lines {
            if line.trim().is_empty() {
                out.push(json!({ "type": "paragraph" }));
            } else {
                let inline = parse_inline_str(line);
                if inline.is_empty() {
                    out.push(json!({ "type": "paragraph" }));
                } else {
                    out.push(json!({ "type": "paragraph", "content": inline }));
                }
            }
        }
        return out;
    }
    let mut out: Vec<Value> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let Some(line) = lines.get(i) else {
            break;
        };
        if line.trim().is_empty() {
            out.push(json!({ "type": "paragraph" }));
            i += 1;
            continue;
        }
        let stripped = line.trim_start();
        if let Some((fence_len, info)) = fence_open(stripped) {
            let info = info.trim().to_string();
            let mut body_lines: Vec<&str> = Vec::new();
            let mut j = i + 1;
            let mut closed = false;
            while j < lines.len() {
                let Some(candidate) = lines.get(j).map(String::as_str) else {
                    break;
                };
                if is_fence_close(candidate.trim_start(), fence_len) {
                    closed = true;
                    j += 1;
                    break;
                }
                body_lines.push(candidate);
                j += 1;
            }
            let code = body_lines.join("\n");
            if info == "tiptap-json" && closed {
                if let Ok(value) = serde_json::from_str::<Value>(&code) {
                    let valid = value
                        .as_object()
                        .and_then(|obj| obj.get("type"))
                        .and_then(Value::as_str)
                        .is_some();
                    if valid {
                        out.push(value);
                        i = j;
                        continue;
                    }
                }
            }
            let mut block = Map::new();
            block.insert(String::from("type"), Value::String(String::from("codeBlock")));
            if !info.is_empty() {
                let mut attrs = Map::new();
                attrs.insert(
                    String::from("language"),
                    Value::String(info.clone()),
                );
                block.insert(String::from("attrs"), Value::Object(attrs));
            }
            if !code.is_empty() {
                block.insert(
                    String::from("content"),
                    json!([{ "type": "text", "text": code }]),
                );
            }
            out.push(Value::Object(block));
            i = j;
            continue;
        }
        if let Some((level, content)) = heading_line(stripped) {
            let inline = parse_inline_str(content);
            let mut heading = Map::new();
            heading.insert(String::from("type"), Value::String(String::from("heading")));
            heading.insert(String::from("attrs"), json!({ "level": level }));
            if !inline.is_empty() {
                heading.insert(String::from("content"), Value::Array(inline));
            }
            out.push(Value::Object(heading));
            i += 1;
            continue;
        }
        if stripped == "---" {
            out.push(json!({ "type": "horizontalRule" }));
            i += 1;
            continue;
        }
        if stripped.starts_with('>') {
            let mut inner: Vec<String> = Vec::new();
            while i < lines.len() {
                let Some(cur) = lines.get(i) else {
                    break;
                };
                if !cur.trim_start().starts_with('>') {
                    break;
                }
                inner.push(strip_quote_line(cur));
                i += 1;
            }
            let children = parse_blocks(&inner, depth + 1);
            out.push(json!({ "type": "blockquote", "content": children }));
            continue;
        }
        if stripped.starts_with('|') && i + 1 < lines.len() {
            let sep_candidate = lines.get(i + 1).map(|s| s.trim()).unwrap_or("");
            if sep_candidate.starts_with('|') {
                let table = split_table_row(stripped).and_then(|header_cells| {
                    if header_cells.is_empty()
                        || !is_table_separator_row(sep_candidate, header_cells.len())
                    {
                        return None;
                    }
                    let mut rows = vec![make_table_row(&header_cells, true)];
                    let mut j = i + 2;
                    while j < lines.len() {
                        let candidate = lines.get(j).map(|s| s.trim()).unwrap_or("");
                        if candidate.is_empty() || !candidate.starts_with('|') {
                            break;
                        }
                        let Some(cells) = split_table_row(candidate) else {
                            break;
                        };
                        rows.push(make_table_row(&cells, false));
                        j += 1;
                    }
                    Some((rows, j))
                });
                if let Some((rows, next_i)) = table {
                    out.push(json!({ "type": "table", "content": rows }));
                    i = next_i;
                    continue;
                }
            }
        }
        if stripped.starts_with("![") {
            if let Some(node) = parse_image_line(stripped) {
                out.push(node);
                i += 1;
                continue;
            }
        }
        if let Some((kind, number, _marker_len, _content)) = parse_list_marker(stripped) {
            let next_i = parse_list(lines, i, kind, number, depth, &mut out);
            if next_i > i {
                i = next_i;
            } else {
                i = parse_paragraph(lines, i, &mut out);
                if i <= 0 {
                    i = 1;
                }
            }
            continue;
        }
        let next_i = parse_paragraph(lines, i, &mut out);
        if next_i > i {
            i = next_i;
        } else {
            i += 1;
        }
    }
    out
}

fn fence_open(trimmed: &str) -> Option<(usize, &str)> {
    let count = trimmed.chars().take_while(|&c| c == '`').count();
    if count < 3 {
        return None;
    }
    let rest = match trimmed.get(count..) {
        Some(rest) => rest,
        None => "",
    };
    Some((count, rest))
}

fn is_fence_close(trimmed: &str, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == '`').count();
    count >= min_len && trimmed.chars().skip(count).all(|c| c.is_whitespace())
}

fn heading_line(stripped: &str) -> Option<(usize, &str)> {
    let hashes = stripped.chars().take_while(|&c| c == '#').count();
    if !(1..=3).contains(&hashes) {
        return None;
    }
    let rest = stripped.get(hashes..)?;
    let content = rest.strip_prefix(' ')?;
    Some((hashes, content))
}

fn strip_quote_line(line: &str) -> String {
    let trimmed = line.trim_start();
    match trimmed.strip_prefix("> ") {
        Some(rest) => rest.to_string(),
        None => match trimmed.strip_prefix('>') {
            Some(rest) => rest.to_string(),
            None => String::new(),
        },
    }
}

fn leading_spaces(line: &str) -> usize {
    let mut count = 0usize;
    for b in line.as_bytes() {
        if *b == b' ' {
            count += 1;
        } else {
            break;
        }
    }
    count
}

fn strip_spaces(line: &str, count: usize) -> &str {
    let bytes = line.as_bytes();
    let mut n = 0usize;
    while n < count && n < bytes.len() && bytes[n] == b' ' {
        n += 1;
    }
    line.get(n..).unwrap_or("")
}

fn parse_list_marker(s: &str) -> Option<(ListKind, u64, usize, &str)> {
    if let Some(rest) = s.strip_prefix("- ") {
        return Some((ListKind::Bullet, 1, 2, rest));
    }
    if let Some(rest) = s.strip_prefix("* ") {
        return Some((ListKind::Bullet, 1, 2, rest));
    }
    let bytes = s.as_bytes();
    let mut idx = 0usize;
    while idx < bytes.len() && bytes.get(idx).map(|b| b.is_ascii_digit()).unwrap_or(false) {
        idx += 1;
    }
    if idx == 0 || s.get(idx..idx + 1) != Some(".") {
        return None;
    }
    let after = s.get(idx + 1..)?;
    let rest = after.strip_prefix(' ')?;
    let number = s.get(..idx)?.parse::<u64>().ok()?;
    Some((ListKind::Ordered, number, idx + 2, rest))
}

fn parse_list(
    lines: &[String],
    start_i: usize,
    first_kind: ListKind,
    first_number: u64,
    depth: usize,
    out: &mut Vec<Value>,
) -> usize {
    let Some(first_line) = lines.get(start_i) else {
        return start_i;
    };
    let base_indent = leading_spaces(first_line);
    let content_indent = base_indent + 2;
    let mut items: Vec<Value> = Vec::new();
    let mut i = start_i;
    while i < lines.len() {
        let Some(line) = lines.get(i) else {
            break;
        };
        if line.trim().is_empty() {
            break;
        }
        if leading_spaces(line) != base_indent {
            break;
        }
        let stripped = line.trim_start();
        let Some((kind, _number, _marker_len, content)) = parse_list_marker(stripped) else {
            break;
        };
        if kind != first_kind {
            break;
        }
        let mut item_lines: Vec<String> = vec![content.to_string()];
        i += 1;
        while i < lines.len() {
            let Some(next) = lines.get(i) else {
                break;
            };
            let next_indent = leading_spaces(next);
            if next.trim().is_empty() {
                if !next.is_empty() && next_indent >= content_indent {
                    item_lines.push(strip_spaces(next, content_indent).to_string());
                    i += 1;
                    continue;
                }
                break;
            }
            if next_indent < content_indent {
                break;
            }
            item_lines.push(strip_spaces(next, content_indent).to_string());
            i += 1;
        }
        let children = parse_blocks(&item_lines, depth + 1);
        items.push(json!({ "type": "listItem", "content": children }));
    }
    if !items.is_empty() {
        if first_kind == ListKind::Bullet {
            out.push(json!({ "type": "bulletList", "content": items }));
        } else if first_number == 1 {
            out.push(json!({ "type": "orderedList", "content": items }));
        } else {
            out.push(json!({
                "type": "orderedList",
                "attrs": { "start": first_number },
                "content": items,
            }));
        }
    }
    i
}

fn split_table_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.get(0) != Some(&'|') {
        return None;
    }
    let mut cells: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut i = 1usize;
    while i < chars.len() {
        let c = match chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        if c == '\\' && i + 1 < chars.len() {
            current.push(c);
            if let Some(&next) = chars.get(i + 1) {
                current.push(next);
            }
            i += 2;
            continue;
        }
        if c == '|' {
            cells.push(std::mem::take(&mut current));
            i += 1;
            continue;
        }
        current.push(c);
        i += 1;
    }
    if !current.is_empty() {
        cells.push(current);
    }
    if cells.is_empty() {
        return None;
    }
    for cell in cells.iter_mut() {
        let mut value = cell.as_str();
        if let Some(rest) = value.strip_prefix(' ') {
            value = rest;
        }
        if let Some(rest) = value.strip_suffix(' ') {
            value = rest;
        }
        *cell = value.to_string();
    }
    Some(cells)
}

fn is_table_separator_row(line: &str, expected_cells: usize) -> bool {
    let Some(cells) = split_table_row(line) else {
        return false;
    };
    if cells.is_empty() || cells.len() != expected_cells {
        return false;
    }
    cells.iter().all(|cell| is_separator_cell(cell))
}

fn is_separator_cell(cell: &str) -> bool {
    let trimmed = cell.trim();
    let mut chars = trimmed.chars().peekable();
    if chars.peek() == Some(&':') {
        chars.next();
    }
    let mut dashes = 0usize;
    while chars.peek() == Some(&'-') {
        chars.next();
        dashes += 1;
    }
    if chars.peek() == Some(&':') {
        chars.next();
    }
    dashes > 0 && chars.next().is_none()
}

fn make_table_row(cells: &[String], header: bool) -> Value {
    let cell_type = if header { "tableHeader" } else { "tableCell" };
    let row: Vec<Value> = cells
        .iter()
        .map(|cell| {
            let inline = parse_inline_str(cell);
            let paragraph = if inline.is_empty() {
                json!({ "type": "paragraph" })
            } else {
                json!({ "type": "paragraph", "content": inline })
            };
            json!({
                "type": cell_type,
                "content": [paragraph],
            })
        })
        .collect();
    json!({ "type": "tableRow", "content": row })
}

fn parse_image_line(line: &str) -> Option<Value> {
    let s = line.trim();
    let chars: Vec<char> = s.chars().collect();
    if chars.get(0) != Some(&'!') || chars.get(1) != Some(&'[') {
        return None;
    }
    let mut alt = String::new();
    let mut i = 2usize;
    let mut closed_alt = false;
    while i < chars.len() {
        let c = match chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        if c == '\\' && i + 1 < chars.len() {
            if let Some(&next) = chars.get(i + 1) {
                if is_escapable(next) {
                    alt.push(next);
                    i += 2;
                    continue;
                }
            }
            alt.push('\\');
            i += 1;
            continue;
        }
        if c == ']' {
            closed_alt = true;
            i += 1;
            break;
        }
        alt.push(c);
        i += 1;
    }
    if !closed_alt || chars.get(i) != Some(&'(') {
        return None;
    }
    i += 1;
    let mut src = String::new();
    while i < chars.len() {
        let c = match chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        if c == '\\' && i + 1 < chars.len() {
            if let Some(&next) = chars.get(i + 1) {
                if is_escapable(next) {
                    src.push(next);
                    i += 2;
                    continue;
                }
            }
            src.push('\\');
            i += 1;
            continue;
        }
        if c == ')' || c.is_whitespace() {
            break;
        }
        src.push(c);
        i += 1;
    }
    if src.is_empty() {
        return None;
    }
    let mut saw_space = false;
    while i < chars.len() && chars.get(i).map(|c| c.is_whitespace()).unwrap_or(false) {
        saw_space = true;
        i += 1;
    }
    let mut title: Option<String> = None;
    if chars.get(i) == Some(&'"') {
        if !saw_space {
            return None;
        }
        i += 1;
        let mut t = String::new();
        let mut closed_title = false;
        while i < chars.len() {
            let c = match chars.get(i) {
                Some(&c) => c,
                None => break,
            };
            if c == '\\' && i + 1 < chars.len() {
                if let Some(&next) = chars.get(i + 1) {
                    if is_escapable(next) {
                        t.push(next);
                        i += 2;
                        continue;
                    }
                }
                t.push('\\');
                i += 1;
                continue;
            }
            if c == '"' {
                closed_title = true;
                i += 1;
                break;
            }
            t.push(c);
            i += 1;
        }
        if !closed_title {
            return None;
        }
        title = Some(t);
        while i < chars.len() && chars.get(i) == Some(&' ') {
            i += 1;
        }
    }
    if chars.get(i) != Some(&')') || i + 1 != chars.len() {
        return None;
    }
    if !is_allowed_image_src(&src) {
        return None;
    }
    let mut attrs = Map::new();
    attrs.insert(String::from("src"), Value::String(src));
    attrs.insert(String::from("alt"), Value::String(alt));
    if let Some(t) = title {
        attrs.insert(String::from("title"), Value::String(t));
    }
    Some(json!({ "type": "image", "attrs": attrs }))
}

fn parse_paragraph(lines: &[String], start_i: usize, out: &mut Vec<Value>) -> usize {
    let mut nodes: Vec<Value> = Vec::new();
    let mut idx = start_i;
    while idx < lines.len() {
        let Some(line) = lines.get(idx) else {
            break;
        };
        let trailing = line.chars().rev().take_while(|&c| c == '\\').count();
        let has_break = trailing % 2 == 1;
        let segment = if has_break {
            match line.strip_suffix('\\') {
                Some(rest) => rest,
                None => line.as_str(),
            }
        } else {
            line.as_str()
        };
        let inline = parse_inline_str(segment);
        nodes.extend(inline);
        idx += 1;
        if has_break {
            nodes.push(json!({ "type": "hardBreak" }));
            if idx >= lines.len() {
                break;
            }
            continue;
        }
        break;
    }
    if nodes.is_empty() {
        out.push(json!({ "type": "paragraph" }));
    } else {
        out.push(json!({ "type": "paragraph", "content": nodes }));
    }
    idx.max(start_i + 1)
}

// ─────────────────────────────────────────────────────────────────────────────
// Inline parsing
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct MarksCtx {
    bold: bool,
    italic: bool,
    strike: bool,
    underline: bool,
    code: bool,
    link: Option<String>,
}

impl MarksCtx {
    fn marks_json(&self) -> Option<Value> {
        let mut marks: Vec<Value> = Vec::new();
        if self.bold {
            marks.push(json!({ "type": "bold" }));
        }
        if self.italic {
            marks.push(json!({ "type": "italic" }));
        }
        if self.strike {
            marks.push(json!({ "type": "strike" }));
        }
        if self.underline {
            marks.push(json!({ "type": "underline" }));
        }
        if self.code {
            marks.push(json!({ "type": "code" }));
        }
        if let Some(href) = &self.link {
            marks.push(json!({ "type": "link", "attrs": { "href": href } }));
        }
        if marks.is_empty() {
            None
        } else {
            Some(Value::Array(marks))
        }
    }
}

fn push_text_node(out: &mut Vec<Value>, text: &str, ctx: &MarksCtx) {
    if text.is_empty() {
        return;
    }
    let mut obj = Map::new();
    obj.insert(String::from("type"), Value::String(String::from("text")));
    if let Some(marks) = ctx.marks_json() {
        obj.insert(String::from("marks"), marks);
    }
    obj.insert(String::from("text"), Value::String(text.to_string()));
    out.push(Value::Object(obj));
}

struct InlineSource {
    chars: Vec<char>,
    escaped: Vec<bool>,
    star_closers: HashMap<usize, Vec<usize>>,
    tilde_closers: HashMap<usize, Vec<usize>>,
    tick_runs: HashMap<usize, Vec<usize>>,
    close_u: Vec<usize>,
    close_brackets: Vec<usize>,
    close_parens: Vec<usize>,
}

fn is_escapable(c: char) -> bool {
    c.is_ascii_punctuation()
}

impl InlineSource {
    fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut escaped = vec![false; chars.len()];
        let mut i = 0usize;
        while i < chars.len() {
            if chars.get(i) == Some(&'\\') {
                if let Some(&next) = chars.get(i + 1) {
                    if is_escapable(next) {
                        if let Some(flag) = escaped.get_mut(i + 1) {
                            *flag = true;
                        }
                        i += 2;
                        continue;
                    }
                }
            }
            i += 1;
        }
        let mut star_closers: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut tilde_closers: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut tick_runs: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut close_u: Vec<usize> = Vec::new();
        let mut close_brackets: Vec<usize> = Vec::new();
        let mut close_parens: Vec<usize> = Vec::new();
        let mut idx = 0usize;
        while idx < chars.len() {
            let c = match chars.get(idx) {
                Some(&c) => c,
                None => break,
            };
            let is_escaped = escaped.get(idx).copied().unwrap_or(false);
            if !is_escaped {
                if c == '*' || c == '~' {
                    let start = idx;
                    let mut j = idx;
                    while j < chars.len()
                        && chars.get(j) == Some(&c)
                        && !escaped.get(j).copied().unwrap_or(false)
                    {
                        j += 1;
                    }
                    let len = j - start;
                    let prev_non_ws = start > 0
                        && chars
                            .get(start - 1)
                            .map(|ch| !ch.is_whitespace())
                            .unwrap_or(false);
                    if c == '*' {
                        if prev_non_ws {
                            star_closers.entry(len).or_default().push(start);
                        }
                    } else if len == 2 && prev_non_ws {
                        tilde_closers.entry(2).or_default().push(start);
                    }
                    idx = j;
                    continue;
                }
                if c == '`' {
                    let start = idx;
                    let mut j = idx;
                    while j < chars.len()
                        && chars.get(j) == Some(&'`')
                        && !escaped.get(j).copied().unwrap_or(false)
                    {
                        j += 1;
                    }
                    tick_runs.entry(j - start).or_default().push(start);
                    idx = j;
                    continue;
                }
                if c == '<' {
                    let matches = chars.get(idx + 1) == Some(&'/')
                        && chars.get(idx + 2) == Some(&'u')
                        && chars.get(idx + 3) == Some(&'>')
                        && !escaped.get(idx + 1).copied().unwrap_or(true)
                        && !escaped.get(idx + 2).copied().unwrap_or(true)
                        && !escaped.get(idx + 3).copied().unwrap_or(true);
                    if matches {
                        close_u.push(idx);
                    }
                } else if c == ']' {
                    close_brackets.push(idx);
                } else if c == ')' {
                    close_parens.push(idx);
                }
            }
            idx += 1;
        }
        InlineSource {
            chars,
            escaped,
            star_closers,
            tilde_closers,
            tick_runs,
            close_u,
            close_brackets,
            close_parens,
        }
    }
}

fn first_after(list: &[usize], threshold: usize) -> Option<usize> {
    let mut lo = 0usize;
    let mut hi = list.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        match list.get(mid) {
            Some(&value) => {
                if value <= threshold {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            None => break,
        }
    }
    list.get(lo).copied()
}

fn flush_inline(out: &mut Vec<Value>, buf: &mut String, ctx: &MarksCtx) {
    if !buf.is_empty() {
        let text = std::mem::take(buf);
        push_text_node(out, &text, ctx);
    }
}

fn parse_inline_str(text: &str) -> Vec<Value> {
    let src = InlineSource::new(text);
    let mut out = Vec::new();
    let ctx = MarksCtx::default();
    parse_inline_range(&src, 0, src.chars.len(), &ctx, 0, &mut out);
    out
}

fn parse_inline_range(
    src: &InlineSource,
    start: usize,
    end: usize,
    ctx: &MarksCtx,
    depth: usize,
    out: &mut Vec<Value>,
) {
    let end = end.min(src.chars.len());
    let start = start.min(end);
    if depth >= MAX_DEPTH {
        let mut buf = String::new();
        let mut i = start;
        while i < end {
            let c = match src.chars.get(i) {
                Some(&c) => c,
                None => break,
            };
            if c == '\\' && !src.escaped.get(i).copied().unwrap_or(false) {
                if i + 1 < end {
                    if let Some(&next) = src.chars.get(i + 1) {
                        if is_escapable(next) {
                            buf.push(next);
                            i += 2;
                            continue;
                        }
                    }
                }
                buf.push('\\');
                i += 1;
                continue;
            }
            buf.push(c);
            i += 1;
        }
        push_text_node(out, &buf, ctx);
        return;
    }
    let mut buf = String::new();
    let mut i = start;
    while i < end {
        let c = match src.chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        let is_escaped = src.escaped.get(i).copied().unwrap_or(false);
        if c == '\\' && !is_escaped {
            if i + 1 < end {
                if let Some(&next) = src.chars.get(i + 1) {
                    if is_escapable(next) {
                        buf.push(next);
                        i += 2;
                        continue;
                    }
                }
            }
            buf.push('\\');
            i += 1;
            continue;
        }
        if is_escaped {
            buf.push(c);
            i += 1;
            continue;
        }
        match c {
            '<' => {
                let matches = src.chars.get(i + 1) == Some(&'u')
                    && src.chars.get(i + 2) == Some(&'>')
                    && !src.escaped.get(i + 1).copied().unwrap_or(true)
                    && !src.escaped.get(i + 2).copied().unwrap_or(true);
                if matches {
                    if let Some(close) = first_after(&src.close_u, i + 3) {
                        if close + 4 <= end {
                            flush_inline(out, &mut buf, ctx);
                            let mut next_ctx = ctx.clone();
                            next_ctx.underline = true;
                            parse_inline_range(
                                src,
                                i + 3,
                                close,
                                &next_ctx,
                                depth + 1,
                                out,
                            );
                            i = close + 4;
                            continue;
                        }
                    }
                }
                buf.push('<');
                i += 1;
            }
            '`' => {
                let mut k = 0usize;
                while let Some(&ch) = src.chars.get(i + k) {
                    if ch == '`' && !src.escaped.get(i + k).copied().unwrap_or(false) {
                        k += 1;
                    } else {
                        break;
                    }
                }
                if k == 0 {
                    buf.push('`');
                    i += 1;
                    continue;
                }
                let closing = src
                    .tick_runs
                    .get(&k)
                    .and_then(|list| first_after(list, i + k))
                    .filter(|&pos| pos + k <= end);
                if let Some(pos) = closing {
                    let mut inner: String = (i + k..pos)
                        .filter_map(|p| src.chars.get(p).copied())
                        .collect();
                    if inner.starts_with(' ')
                        && inner.ends_with(' ')
                        && !inner.trim().is_empty()
                    {
                        if let Some(stripped) = inner
                            .strip_prefix(' ')
                            .and_then(|s| s.strip_suffix(' '))
                        {
                            inner = stripped.to_string();
                        }
                    }
                    flush_inline(out, &mut buf, ctx);
                    let mut next_ctx = ctx.clone();
                    next_ctx.code = true;
                    push_text_node(out, &inner, &next_ctx);
                    i = pos + k;
                } else {
                    for _ in 0..k {
                        buf.push('`');
                    }
                    i += k;
                }
            }
            '*' => {
                let mut k = 0usize;
                while let Some(&ch) = src.chars.get(i + k) {
                    if ch == '*' && !src.escaped.get(i + k).copied().unwrap_or(false) {
                        k += 1;
                    } else {
                        break;
                    }
                }
                if k == 0 {
                    buf.push('*');
                    i += 1;
                    continue;
                }
                let mut opened = false;
                if (1..=3).contains(&k) {
                    let next_ok = i + k < end
                        && src
                            .chars
                            .get(i + k)
                            .map(|ch| !ch.is_whitespace())
                            .unwrap_or(false);
                    if next_ok {
                        let closing = src
                            .star_closers
                            .get(&k)
                            .and_then(|list| first_after(list, i + k))
                            .filter(|&pos| pos + k <= end);
                        if let Some(pos) = closing {
                            flush_inline(out, &mut buf, ctx);
                            let mut next_ctx = ctx.clone();
                            match k {
                                1 => next_ctx.italic = true,
                                2 => next_ctx.bold = true,
                                3 => {
                                    next_ctx.bold = true;
                                    next_ctx.italic = true;
                                }
                                _ => {}
                            }
                            parse_inline_range(
                                src,
                                i + k,
                                pos,
                                &next_ctx,
                                depth + 1,
                                out,
                            );
                            i = pos + k;
                            opened = true;
                        }
                    }
                }
                if !opened {
                    for _ in 0..k {
                        buf.push('*');
                    }
                    i += k;
                }
            }
            '~' => {
                let mut k = 0usize;
                while let Some(&ch) = src.chars.get(i + k) {
                    if ch == '~' && !src.escaped.get(i + k).copied().unwrap_or(false) {
                        k += 1;
                    } else {
                        break;
                    }
                }
                if k == 0 {
                    buf.push('~');
                    i += 1;
                    continue;
                }
                let mut opened = false;
                if k == 2 {
                    let next_ok = i + k < end
                        && src
                            .chars
                            .get(i + k)
                            .map(|ch| !ch.is_whitespace())
                            .unwrap_or(false);
                    if next_ok {
                        let closing = src
                            .tilde_closers
                            .get(&2)
                            .and_then(|list| first_after(list, i + k))
                            .filter(|&pos| pos + 2 <= end);
                        if let Some(pos) = closing {
                            flush_inline(out, &mut buf, ctx);
                            let mut next_ctx = ctx.clone();
                            next_ctx.strike = true;
                            parse_inline_range(
                                src,
                                i + 2,
                                pos,
                                &next_ctx,
                                depth + 1,
                                out,
                            );
                            i = pos + 2;
                            opened = true;
                        }
                    }
                }
                if !opened {
                    for _ in 0..k {
                        buf.push('~');
                    }
                    i += k;
                }
            }
            '[' => {
                let prev_bang = i > start
                    && src.chars.get(i.wrapping_sub(1)) == Some(&'!')
                    && !src
                        .escaped
                        .get(i.wrapping_sub(1))
                        .copied()
                        .unwrap_or(false);
                let mut opened = false;
                if !prev_bang {
                    if let Some(close_sq) = first_after(&src.close_brackets, i) {
                        if close_sq < end
                            && close_sq > i + 1
                            && close_sq + 1 < end
                            && src.chars.get(close_sq + 1) == Some(&'(')
                            && !src
                                .escaped
                                .get(close_sq + 1)
                                .copied()
                                .unwrap_or(true)
                        {
                            if let Some(close_par) =
                                first_after(&src.close_parens, close_sq + 1)
                            {
                                if close_par < end {
                                    let mut dest_raw = String::new();
                                    if let Some(slice) =
                                        src.chars.get(close_sq + 2..close_par)
                                    {
                                        for &ch in slice {
                                            dest_raw.push(ch);
                                        }
                                    }
                                    let dest = unescape_markdown_str(&dest_raw);
                                    if is_allowed_link_href(&dest) {
                                        flush_inline(out, &mut buf, ctx);
                                        let mut next_ctx = ctx.clone();
                                        next_ctx.link = Some(dest);
                                        parse_inline_range(
                                            src,
                                            i + 1,
                                            close_sq,
                                            &next_ctx,
                                            depth + 1,
                                            out,
                                        );
                                        i = close_par + 1;
                                        opened = true;
                                    }
                                }
                            }
                        }
                    }
                }
                if !opened {
                    buf.push('[');
                    i += 1;
                }
            }
            _ => {
                buf.push(c);
                i += 1;
            }
        }
    }
    flush_inline(out, &mut buf, ctx);
}

fn unescape_markdown_str(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = match chars.get(i) {
            Some(&c) => c,
            None => break,
        };
        if c == '\\' && i + 1 < chars.len() {
            if let Some(&next) = chars.get(i + 1) {
                if is_escapable(next) {
                    out.push(next);
                    i += 2;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn assert_roundtrip(doc: &Value) {
        let md = tiptap_to_markdown(doc);
        let parsed = markdown_to_tiptap(&md);
        assert_eq!(
            normalize_node(&parsed),
            normalize_node(doc),
            "failed roundtrip for markdown: {md:?}"
        );
    }

    #[test]
    fn bold_label_with_trailing_space_stays_editable() {
        let doc = json!({ "type": "doc", "content": [{ "type": "bulletList", "content": [{ "type": "listItem", "content": [{ "type": "paragraph", "content": [
            { "type": "text", "marks": [{ "type": "bold" }], "text": "Mass: " },
            { "type": "text", "text": "10 kg" }
        ] }] }] }] });
        assert_eq!(tiptap_to_markdown(&doc), "- **Mass:** 10 kg");
    }

    #[test]
    fn neighbouring_blocks_never_merge() {
        let item = |t: &str| json!({ "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": t }] }] });
        let list = |t: &str| json!({ "type": "bulletList", "content": [item(t)] });
        let quote = |t: &str| json!({ "type": "blockquote", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": t }] }] });
        let indented = json!({ "type": "paragraph", "content": [{ "type": "text", "text": "  x" }] });
        for content in [
            vec![list("a"), list("b")],
            vec![quote("a"), quote("b")],
            vec![list("a"), indented],
            vec![list("a"), json!({ "type": "paragraph" }), list("b")],
        ] {
            let doc = json!({ "type": "doc", "content": content });
            assert_eq!(markdown_to_tiptap(&tiptap_to_markdown(&doc)), doc);
        }
    }

    #[test]
    fn roundtrips_every_node_type_and_mark() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "heading",
                    "attrs": { "level": 1 },
                    "content": [{ "type": "text", "text": "Title" }]
                },
                {
                    "type": "heading",
                    "attrs": { "level": 2 },
                    "content": [{ "type": "text", "text": "Sub" }]
                },
                { "type": "heading", "attrs": { "level": 3 } },
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "plain " },
                        { "type": "text", "marks": [{ "type": "bold" }], "text": "bold" },
                        { "type": "text", "text": " " },
                        { "type": "text", "marks": [{ "type": "italic" }], "text": "ital" },
                        { "type": "text", "text": " " },
                        { "type": "text", "marks": [{ "type": "strike" }], "text": "strike" },
                        { "type": "text", "text": " " },
                        { "type": "text", "marks": [{ "type": "underline" }], "text": "under" },
                        { "type": "text", "text": " " },
                        { "type": "text", "marks": [{ "type": "code" }], "text": "code" },
                        { "type": "text", "text": " " },
                        {
                            "type": "text",
                            "marks": [{ "type": "link", "attrs": { "href": "https://example.com" } }],
                            "text": "link"
                        }
                    ]
                },
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "a" },
                        { "type": "hardBreak" },
                        { "type": "text", "text": "b" }
                    ]
                },
                {
                    "type": "bulletList",
                    "content": [
                        {
                            "type": "listItem",
                            "content": [
                                {
                                    "type": "paragraph",
                                    "content": [{ "type": "text", "text": "one" }]
                                }
                            ]
                        }
                    ]
                },
                {
                    "type": "orderedList",
                    "attrs": { "start": 3 },
                    "content": [
                        {
                            "type": "listItem",
                            "content": [
                                {
                                    "type": "paragraph",
                                    "content": [{ "type": "text", "text": "three" }]
                                }
                            ]
                        }
                    ]
                },
                {
                    "type": "blockquote",
                    "content": [
                        {
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": "quote" }]
                        }
                    ]
                },
                {
                    "type": "codeBlock",
                    "attrs": { "language": "rust" },
                    "content": [{ "type": "text", "text": "let x = 1;" }]
                },
                { "type": "horizontalRule" },
                {
                    "type": "image",
                    "attrs": {
                        "src": "https://example.com/a.png",
                        "alt": "pic",
                        "title": "Cap"
                    }
                },
                {
                    "type": "table",
                    "content": [
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableHeader",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "H" }]
                                        }
                                    ]
                                }
                            ]
                        },
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableCell",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "C" }]
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert!(!md.contains("tiptap-json"), "{md}");
        assert!(md.contains("# Title"));
        assert!(md.contains("## Sub"));
        assert!(md.contains("### "));
        assert!(md.contains("**bold**"));
        assert!(md.contains("*ital*"));
        assert!(md.contains("~~strike~~"));
        assert!(md.contains("<u>under</u>"));
        assert!(md.contains("`code`"));
        assert!(md.contains("[link](https://example.com)"));
        assert!(md.contains("a\\\nb"));
        assert!(md.contains("- one"));
        assert!(md.contains("3. three"));
        assert!(md.contains("> quote"));
        assert!(md.contains("```rust"));
        assert!(md.contains("---"));
        assert!(md.contains("![pic](https://example.com/a.png \"Cap\")"));
        assert!(md.contains("| H |"));
        assert_eq!(markdown_to_tiptap(&md), doc);
    }

    #[test]
    fn combined_marks_roundtrip() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        {
                            "type": "text",
                            "marks": [
                                { "type": "bold" },
                                { "type": "italic" },
                                { "type": "strike" },
                                { "type": "underline" },
                                { "type": "code" }
                            ],
                            "text": "combo"
                        }
                    ]
                },
                {
                    "type": "paragraph",
                    "content": [
                        {
                            "type": "text",
                            "marks": [
                                { "type": "bold" },
                                { "type": "link", "attrs": { "href": "https://example.com" } }
                            ],
                            "text": "both"
                        }
                    ]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert!(!md.contains("tiptap-json"), "{md}");
        assert!(md.contains("<u>~~***`combo`***~~</u>"), "{md}");
        assert!(md.contains("[**both**](https://example.com)"), "{md}");
        assert_eq!(markdown_to_tiptap(&md), doc);
    }

    #[test]
    fn nested_lists_and_multi_block_items_roundtrip() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "bulletList",
                    "content": [
                        {
                            "type": "listItem",
                            "content": [
                                {
                                    "type": "paragraph",
                                    "content": [{ "type": "text", "text": "parent" }]
                                },
                                {
                                    "type": "paragraph",
                                    "content": [{ "type": "text", "text": "second" }]
                                },
                                {
                                    "type": "orderedList",
                                    "attrs": { "start": 3 },
                                    "content": [
                                        {
                                            "type": "listItem",
                                            "content": [
                                                {
                                                    "type": "paragraph",
                                                    "content": [{ "type": "text", "text": "child" }]
                                                },
                                                {
                                                    "type": "bulletList",
                                                    "content": [
                                                        {
                                                            "type": "listItem",
                                                            "content": [
                                                                {
                                                                    "type": "paragraph",
                                                                    "content": [{ "type": "text", "text": "leaf" }]
                                                                }
                                                            ]
                                                        }
                                                    ]
                                                }
                                            ]
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert!(!md.contains("tiptap-json"), "{md}");
        assert!(md.contains("- parent"));
        assert!(md.contains("  3. child"));
        assert!(md.contains("    - leaf"));
        assert_eq!(markdown_to_tiptap(&md), doc);
    }

    #[test]
    fn tables_roundtrip_and_unrepresentable_tables_fall_back() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "table",
                    "content": [
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableHeader",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "Name" }]
                                        }
                                    ]
                                },
                                {
                                    "type": "tableHeader",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [
                                                { "type": "text", "marks": [{ "type": "bold" }], "text": "Val" }
                                            ]
                                        }
                                    ]
                                }
                            ]
                        },
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableCell",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "a | b" }]
                                        }
                                    ]
                                },
                                {
                                    "type": "tableCell",
                                    "content": [
                                        { "type": "paragraph", "content": [{ "type": "text", "text": "x" }] }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert!(!md.contains("tiptap-json"), "{md}");
        assert!(md.contains("| Name | **Val** |"), "{md}");
        assert!(md.contains("| --- | --- |"), "{md}");
        assert!(md.contains("| a \\| b | x |"), "{md}");
        assert_eq!(markdown_to_tiptap(&md), doc);

        let bad = json!({
            "type": "doc",
            "content": [
                {
                    "type": "table",
                    "content": [
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableHeader",
                                    "attrs": { "colspan": 2, "rowspan": 1, "colwidth": null },
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "wide" }]
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let bad_md = tiptap_to_markdown(&bad);
        assert!(bad_md.starts_with("```tiptap-json"), "{bad_md}");
        assert_eq!(markdown_to_tiptap(&bad_md), bad);

        let multi = json!({
            "type": "doc",
            "content": [
                {
                    "type": "table",
                    "content": [
                        {
                            "type": "tableRow",
                            "content": [
                                {
                                    "type": "tableHeader",
                                    "content": [
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "a" }]
                                        },
                                        {
                                            "type": "paragraph",
                                            "content": [{ "type": "text", "text": "b" }]
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let multi_md = tiptap_to_markdown(&multi);
        assert!(multi_md.starts_with("```tiptap-json"), "{multi_md}");
        assert_eq!(markdown_to_tiptap(&multi_md), multi);
    }

    #[test]
    fn escapes_literal_text_so_it_survives_unchanged() {
        let samples = [
            "2 * 3 * 4",
            "1. foo",
            "# x",
            "> q",
            "---",
            "```",
            "[x](https://example.com)",
            "![a](https://example.com/a.png)",
            "`code` and ~~strike~~ and <u>u</u>",
            "C:\\Users\\test",
            "underscore_name",
            "a | b",
        ];
        for text in samples {
            let doc = json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": text }]
                    }
                ]
            });
            let md = tiptap_to_markdown(&doc);
            assert!(!md.contains("tiptap-json"), "{text} -> {md}");
            assert_eq!(markdown_to_tiptap(&md), doc, "{text} -> {md}");
        }
        let two_times = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "2 * 3 * 4" }]
                }
            ]
        });
        let md = tiptap_to_markdown(&two_times);
        assert!(md.contains("\\*"), "{md}");
        let ordered = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "1. foo" }]
                }
            ]
        });
        let ordered_md = tiptap_to_markdown(&ordered);
        assert!(ordered_md.starts_with("1\\. foo"), "{ordered_md}");
        let heading = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "# x" }]
                }
            ]
        });
        assert!(tiptap_to_markdown(&heading).starts_with("\\# x"));
    }

    #[test]
    fn user_typed_lone_delimiters_stay_literal() {
        let plain = |text: &str| {
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": text }]
                    }
                ]
            })
        };
        assert_eq!(markdown_to_tiptap("2 * 3 * 4"), plain("2 * 3 * 4"));
        assert_eq!(markdown_to_tiptap("a * b"), plain("a * b"));
        assert_eq!(markdown_to_tiptap("foo_bar _ baz"), plain("foo_bar _ baz"));
        assert_eq!(markdown_to_tiptap("**unclosed"), plain("**unclosed"));
        assert_eq!(markdown_to_tiptap("``unclosed"), plain("``unclosed"));
        assert_eq!(markdown_to_tiptap("~~unclosed"), plain("~~unclosed"));
        assert_eq!(
            markdown_to_tiptap("*italic* and **bold** and ~~strike~~"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "marks": [{ "type": "italic" }], "text": "italic" },
                            { "type": "text", "text": " and " },
                            { "type": "text", "marks": [{ "type": "bold" }], "text": "bold" },
                            { "type": "text", "text": " and " },
                            { "type": "text", "marks": [{ "type": "strike" }], "text": "strike" }
                        ]
                    }
                ]
            })
        );
    }

    #[test]
    fn blank_lines_and_empty_documents_survive() {
        assert_eq!(markdown_to_tiptap(""), json!({ "type": "doc", "content": [] }));
        assert_eq!(
            markdown_to_tiptap("\n"),
            json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
        );
        let empty_para = json!({ "type": "doc", "content": [{ "type": "paragraph" }] });
        assert_eq!(tiptap_to_markdown(&empty_para), "\n");
        assert_eq!(markdown_to_tiptap("\n"), empty_para);
        let trailing_empty = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "a" }] },
                { "type": "paragraph" }
            ]
        });
        let md = tiptap_to_markdown(&trailing_empty);
        assert_eq!(md, "a\n\n");
        assert_eq!(markdown_to_tiptap(&md), trailing_empty);
        assert_eq!(tiptap_to_markdown(&json!("plain string")), "plain string");
        for text in [
            "a\n\nb",
            "\n\na\n\n\nb\n   \nc",
            "# T\n\n- x\n\n> q\n\n```\n\n```",
        ] {
            let doc = markdown_to_tiptap(text);
            let blocks = doc
                .get("content")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            assert!(blocks <= text.lines().count(), "{text:?} produced {blocks} blocks");
            let back = tiptap_to_markdown(&doc);
            assert_eq!(markdown_to_tiptap(&back), doc, "unstable roundtrip for {text:?}");
        }
    }

    #[test]
    fn unknown_nodes_attributes_and_marks_fall_back_to_json_fence() {
        let unknown_node = json!({
            "type": "mystery",
            "attrs": { "foo": 1 },
            "content": [{ "type": "text", "text": "x" }]
        });
        let unknown_doc = json!({ "type": "doc", "content": [unknown_node] });
        let md = tiptap_to_markdown(&unknown_doc);
        assert!(md.starts_with("```tiptap-json\n"), "{md}");
        assert_eq!(markdown_to_tiptap(&md), unknown_doc);

        let unknown_attr = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "attrs": { "custom": true },
                    "content": [{ "type": "text", "text": "x" }]
                }
            ]
        });
        let attr_md = tiptap_to_markdown(&unknown_attr);
        assert!(attr_md.starts_with("```tiptap-json\n"), "{attr_md}");
        assert_eq!(markdown_to_tiptap(&attr_md), unknown_attr);

        let unknown_mark = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        {
                            "type": "text",
                            "marks": [{ "type": "highlight", "attrs": { "color": "yellow" } }],
                            "text": "x"
                        }
                    ]
                }
            ]
        });
        let mark_md = tiptap_to_markdown(&unknown_mark);
        assert!(mark_md.starts_with("```tiptap-json\n"), "{mark_md}");
        assert_eq!(markdown_to_tiptap(&mark_md), unknown_mark);

        let orphan = json!({
            "type": "doc",
            "content": [
                {
                    "type": "listItem",
                    "content": [
                        {
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": "solo" }]
                        }
                    ]
                }
            ]
        });
        let orphan_md = tiptap_to_markdown(&orphan);
        assert!(orphan_md.starts_with("```tiptap-json\n"), "{orphan_md}");
        assert_eq!(markdown_to_tiptap(&orphan_md), orphan);
    }

    #[test]
    fn malformed_and_unclosed_fences_behave_as_documented() {
        let malformed = markdown_to_tiptap("```tiptap-json\nnot json\n```");
        let node = malformed
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0));
        assert_eq!(
            node.and_then(|n| n.get("type")).and_then(Value::as_str),
            Some("codeBlock")
        );
        assert_eq!(
            node.and_then(|n| n.get("content"))
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|t| t.get("text"))
                .and_then(Value::as_str),
            Some("not json")
        );

        let missing_type = markdown_to_tiptap("```tiptap-json\n{\"name\":\"x\"}\n```");
        assert_eq!(
            missing_type
                .get("content")
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("codeBlock")
        );
        let bad_type = markdown_to_tiptap("```tiptap-json\n{\"type\":5}\n```");
        assert_eq!(
            bad_type
                .get("content")
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("codeBlock")
        );
        let array_json = markdown_to_tiptap("```tiptap-json\n[1,2]\n```");
        assert_eq!(
            array_json
                .get("content")
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("codeBlock")
        );
        let valid_node = markdown_to_tiptap(
            "```tiptap-json\n{\"type\":\"mystery\",\"attrs\":{\"x\":1}}\n```",
        );
        assert_eq!(
            valid_node,
            json!({ "type": "doc", "content": [{ "type": "mystery", "attrs": { "x": 1 } }] })
        );

        let unclosed = markdown_to_tiptap("```rust\nline1\nline2");
        assert_eq!(
            unclosed,
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "codeBlock",
                        "attrs": { "language": "rust" },
                        "content": [{ "type": "text", "text": "line1\nline2" }]
                    }
                ]
            })
        );
        let unclosed_plain = markdown_to_tiptap("```\nbody");
        assert_eq!(
            unclosed_plain,
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "codeBlock",
                        "content": [{ "type": "text", "text": "body" }]
                    }
                ]
            })
        );
        let unclosed_json = markdown_to_tiptap("```tiptap-json\n{\"type\":\"x\"}");
        assert_eq!(
            unclosed_json
                .get("content")
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("codeBlock")
        );
    }

    #[test]
    fn only_allowed_url_schemes_become_links_and_images() {
        assert_eq!(
            markdown_to_tiptap("[ok](https://example.com)"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            {
                                "type": "text",
                                "marks": [{ "type": "link", "attrs": { "href": "https://example.com" } }],
                                "text": "ok"
                            }
                        ]
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("[mail](mailto:user@example.com)"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            {
                                "type": "text",
                                "marks": [{ "type": "link", "attrs": { "href": "mailto:user@example.com" } }],
                                "text": "mail"
                            }
                        ]
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("[bad](ftp://example.com)"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": "[bad](ftp://example.com)" }]
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("[bad](javascript:alert(1))"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": "[bad](javascript:alert(1))" }]
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("![Alt](https://example.com/a.png \"Cap\")"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "image",
                        "attrs": {
                            "src": "https://example.com/a.png",
                            "alt": "Alt",
                            "title": "Cap"
                        }
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("![Alt](ftp://example.com/a.png)"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": "![Alt](ftp://example.com/a.png)" }]
                    }
                ]
            })
        );
        assert_eq!(
            markdown_to_tiptap("![Alt](data:image/png;base64,AAAA)"),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": "![Alt](data:image/png;base64,AAAA)" }]
                    }
                ]
            })
        );
    }

    #[test]
    fn code_blocks_keep_language_and_choose_longer_fences() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "codeBlock",
                    "attrs": { "language": "md" },
                    "content": [{ "type": "text", "text": "line\n```\nend" }]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert!(md.starts_with("````md\n"), "{md}");
        assert_eq!(markdown_to_tiptap(&md), doc);

        let trailing = json!({
            "type": "doc",
            "content": [
                {
                    "type": "codeBlock",
                    "content": [{ "type": "text", "text": "a\n" }]
                }
            ]
        });
        let trailing_md = tiptap_to_markdown(&trailing);
        assert_eq!(markdown_to_tiptap(&trailing_md), trailing);

        let default_lang = json!({
            "type": "doc",
            "content": [
                {
                    "type": "codeBlock",
                    "attrs": { "language": null },
                    "content": [{ "type": "text", "text": "x" }]
                }
            ]
        });
        let default_md = tiptap_to_markdown(&default_lang);
        assert!(!default_md.contains("tiptap-json"), "{default_md}");
        assert_eq!(
            markdown_to_tiptap(&default_md),
            json!({
                "type": "doc",
                "content": [
                    {
                        "type": "codeBlock",
                        "content": [{ "type": "text", "text": "x" }]
                    }
                ]
            })
        );
    }

    #[test]
    fn hard_breaks_use_trailing_backslash() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "a" },
                        { "type": "hardBreak" },
                        { "type": "text", "text": "b" },
                        { "type": "hardBreak" },
                        { "type": "text", "text": "c" }
                    ]
                }
            ]
        });
        let md = tiptap_to_markdown(&doc);
        assert_eq!(md, "a\\\nb\\\nc");
        assert_eq!(markdown_to_tiptap(&md), doc);
    }

    #[test]
    fn deep_nesting_is_limited_and_does_not_overflow() {
        let quotes = format!("{}x", "> ".repeat(100));
        let doc = markdown_to_tiptap(&quotes);
        let mut depth = 0usize;
        let mut current = doc
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .cloned();
        while let Some(node) = current {
            if node.get("type").and_then(Value::as_str) == Some("blockquote") {
                depth += 1;
                current = node
                    .get("content")
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(0))
                    .cloned();
            } else {
                break;
            }
        }
        assert!(depth >= 1 && depth <= MAX_DEPTH, "depth was {depth}");

        let mut nested = String::new();
        for level in 0..80 {
            nested.push_str(&"  ".repeat(level));
            nested.push_str("- x\n");
        }
        let nested_doc = markdown_to_tiptap(&nested);
        assert_eq!(
            nested_doc
                .get("content")
                .and_then(Value::as_array)
                .map(|a| a.len()),
            Some(1)
        );

        let mut inner = json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": "deep" }]
        });
        for _ in 0..40 {
            inner = json!({ "type": "blockquote", "content": [inner] });
        }
        let deep_doc = json!({ "type": "doc", "content": [inner] });
        let deep_md = tiptap_to_markdown(&deep_doc);
        assert!(deep_md.contains("tiptap-json"), "{deep_md}");
        assert_eq!(markdown_to_tiptap(&deep_md), deep_doc);
    }

    #[test]
    fn adversarial_long_inputs_do_not_blow_up() {
        let stars = "*".repeat(1_000_000);
        let stars_doc = markdown_to_tiptap(&stars);
        let stars_len = stars_doc
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|p| p.get("content"))
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .map(|s| s.len());
        assert_eq!(stars_len, Some(1_000_000));

        let brackets = "[".repeat(1_000_000);
        let brackets_doc = markdown_to_tiptap(&brackets);
        let brackets_len = brackets_doc
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|p| p.get("content"))
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .map(|s| s.len());
        assert_eq!(brackets_len, Some(1_000_000));

        let ticks = "`".repeat(1_000_000);
        let ticks_doc = markdown_to_tiptap(&ticks);
        assert_eq!(
            ticks_doc
                .get("content")
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("codeBlock")
        );

        let mut inline_ticks = String::from("a");
        inline_ticks.push_str(&"`".repeat(1_000_000));
        let inline_doc = markdown_to_tiptap(&inline_ticks);
        let inline_len = inline_doc
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|p| p.get("content"))
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .map(|s| s.len());
        assert_eq!(inline_len, Some(1_000_001));
    }

    #[test]
    fn existing_social_test_strings_still_match() {
        let text = "# Title\n\nIntro with **bold** text.\n\n- one\n- two\n\n```\ncode line\n```\n\n## Result\n\nResult: 42 J - 9-B";
        let doc = markdown_to_tiptap(text);
        let content = doc.get("content").and_then(Value::as_array);
        assert!(content
            .map(|nodes| nodes
                .iter()
                .any(|node| node.get("type").and_then(Value::as_str) == Some("bulletList")))
            .unwrap_or(false));
        assert!(content
            .map(|nodes| nodes
                .iter()
                .any(|node| node.get("type").and_then(Value::as_str) == Some("codeBlock")))
            .unwrap_or(false));
        assert!(content
            .map(|nodes| nodes.iter().any(|node| {
                node.get("type").and_then(Value::as_str) == Some("heading")
                    && node
                        .pointer("/attrs/level")
                        .and_then(Value::as_u64)
                        == Some(1)
            }))
            .unwrap_or(false));
        let back = tiptap_to_markdown(&doc);
        assert!(back.contains("# Title"));
        assert!(back.contains("- one"));
        assert!(back.contains("- two"));
        assert!(back.contains("```"));
        assert!(back.contains("## Result"));
        assert!(back.contains("Result: 42 J - 9-B"));
        assert!(!back.contains("tiptap-json"));

        let wiki_doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "heading",
                    "attrs": { "level": 1 },
                    "content": [{ "type": "text", "text": "Kinetic Energy" }]
                },
                {
                    "type": "bulletList",
                    "content": [
                        {
                            "type": "listItem",
                            "content": [
                                {
                                    "type": "paragraph",
                                    "content": [
                                        { "type": "text", "marks": [{ "type": "bold" }], "text": "Mass:" },
                                        { "type": "text", "text": " 10 kg" }
                                    ]
                                }
                            ]
                        }
                    ]
                },
                {
                    "type": "heading",
                    "attrs": { "level": 2 },
                    "content": [{ "type": "text", "text": "Result" }]
                }
            ]
        });
        let wiki_back = tiptap_to_markdown(&wiki_doc);
        assert!(wiki_back.contains("# Kinetic Energy"));
        assert!(wiki_back.contains("- **Mass:** 10 kg"));
        assert!(wiki_back.contains("## Result"));
        assert_roundtrip(&wiki_doc);
    }
}

