//! Pure text helpers ported from `postTitle.ts` and `calcs.ts`.

use serde_json::Value;

use crate::cloud::types::{CalcResultSummary, PublicCalcSummary};

// ─── clean_post_title (postTitle.ts) ────────────────────────────────────────

fn is_ascii_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn is_quote_char(ch: char) -> bool {
    matches!(ch, '"' | '“' | '”' | '\'')
}

fn starts_with_chars(chars: &[char], index: usize, needle: &str) -> bool {
    let mut pos = index;
    for expected in needle.chars() {
        if pos >= chars.len() || chars[pos] != expected {
            return false;
        }
        pos += 1;
    }
    true
}

fn is_word_boundary(prev: Option<char>, curr: Option<char>) -> bool {
    let prev_word = prev.map(is_ascii_word).unwrap_or(false);
    let curr_word = curr.map(is_ascii_word).unwrap_or(false);
    prev_word != curr_word
}

fn strip_markdown_links(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(rel_close) = chars[i + 1..].iter().position(|&c| c == ']') {
                let close = i + 1 + rel_close;
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(rel_paren) = chars[close + 2..].iter().position(|&c| c == ')') {
                        let close_paren = close + 2 + rel_paren;
                        out.extend_from_slice(&chars[i + 1..close]);
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_bare_urls(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if starts_with_chars(chars, i, "http://") || starts_with_chars(chars, i, "https://") {
            i += if starts_with_chars(chars, i, "https://") {
                8
            } else {
                7
            };
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_leading_marker(chars: &[char]) -> Vec<char> {
    let mut idx = 0;
    while idx < chars.len() && chars[idx].is_whitespace() {
        idx += 1;
    }
    if idx >= chars.len() {
        return chars.to_vec();
    }

    let mut after_marker = if chars[idx] == '#' {
        let mut count = 0;
        while idx + count < chars.len() && chars[idx + count] == '#' {
            count += 1;
        }
        if count <= 6 {
            let pos = idx + count;
            if pos < chars.len() && chars[pos].is_whitespace() {
                Some(pos)
            } else {
                None
            }
        } else {
            None
        }
    } else if matches!(chars[idx], '>' | '-' | '*' | '+') {
        let pos = idx + 1;
        if pos < chars.len() && chars[pos].is_whitespace() {
            Some(pos)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(marker_end) = after_marker.take() {
        let mut start = marker_end;
        while start < chars.len() && chars[start].is_whitespace() {
            start += 1;
        }
        return chars[start..].to_vec();
    }

    chars.to_vec()
}

/// Matches `/(\*\*|__|~~)(?=\S)(.+?)(?<=\S)\1/g`.
fn strip_paired_delimiters(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let delim = if i + 1 < chars.len() {
            match (chars[i], chars[i + 1]) {
                ('*', '*') => Some(('*', '*')),
                ('_', '_') => Some(('_', '_')),
                ('~', '~') => Some(('~', '~')),
                _ => None,
            }
        } else {
            None
        };

        if let Some((d1, d2)) = delim {
            let has_open_content =
                i + 2 < chars.len() && !chars[i + 2].is_whitespace() && chars[i + 2] != '\n';
            if has_open_content {
                let mut closing = None;
                let mut j = i + 3;
                while j + 1 < chars.len() {
                    if chars[j - 1] == '\n' {
                        break;
                    }
                    if chars[j] == d1 && chars[j + 1] == d2 && !chars[j - 1].is_whitespace() {
                        closing = Some(j);
                        break;
                    }
                    j += 1;
                }
                if let Some(close) = closing {
                    out.extend_from_slice(&chars[i + 2..close]);
                    i = close + 2;
                    continue;
                }
            }
        }

        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Matches `/(^|[^\w*])\*(?=\S)(.+?)(?<=\S)\*(?![\w*])/g`.
fn strip_single_asterisk_emphasis(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' {
            let prev_ok = i == 0 || (!is_ascii_word(chars[i - 1]) && chars[i - 1] != '*');
            let next_ok =
                i + 1 < chars.len() && !chars[i + 1].is_whitespace() && chars[i + 1] != '\n';
            if prev_ok && next_ok {
                let mut closing = None;
                let mut j = i + 2;
                while j < chars.len() {
                    if chars[j - 1] == '\n' {
                        break;
                    }
                    if chars[j] == '*' && !chars[j - 1].is_whitespace() {
                        let after_ok = j + 1 >= chars.len()
                            || (!is_ascii_word(chars[j + 1]) && chars[j + 1] != '*');
                        if after_ok {
                            closing = Some(j);
                            break;
                        }
                    }
                    j += 1;
                }
                if let Some(close) = closing {
                    out.extend_from_slice(&chars[i + 1..close]);
                    i = close + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Matches `/(^|\W)_(?=\S)(.+?)(?<=\S)_(?!\w)/g`.
fn strip_single_underscore_emphasis(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '_' {
            let prev_ok = i == 0 || !is_ascii_word(chars[i - 1]);
            let next_ok =
                i + 1 < chars.len() && !chars[i + 1].is_whitespace() && chars[i + 1] != '\n';
            if prev_ok && next_ok {
                let mut closing = None;
                let mut j = i + 2;
                while j < chars.len() {
                    if chars[j - 1] == '\n' {
                        break;
                    }
                    if chars[j] == '_' && !chars[j - 1].is_whitespace() {
                        let after_ok = j + 1 >= chars.len() || !is_ascii_word(chars[j + 1]);
                        if after_ok {
                            closing = Some(j);
                            break;
                        }
                    }
                    j += 1;
                }
                if let Some(close) = closing {
                    out.extend_from_slice(&chars[i + 1..close]);
                    i = close + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Matches ``/`([^`]+)`/g``.
fn strip_inline_code(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '`') {
                let close = i + 1 + rel;
                if close > i + 1 {
                    out.extend_from_slice(&chars[i + 1..close]);
                    i = close + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn suffix_is_punctuation_only(chars: &[char]) -> bool {
    let mut idx = 0;
    while idx < chars.len() && chars[idx].is_whitespace() {
        idx += 1;
    }
    if idx < chars.len() && matches!(chars[idx], ':' | '.' | '-' | '–' | '—') {
        idx += 1;
    }
    while idx < chars.len() && chars[idx].is_whitespace() {
        idx += 1;
    }
    idx == chars.len()
}

fn strip_wrapping_quotes(chars: &[char]) -> Vec<char> {
    let mut start = 0;
    while start < chars.len() && is_quote_char(chars[start]) {
        start += 1;
    }
    let mut chars = chars[start..].to_vec();

    // Trailing quote run whose remainder is optional whitespace/punctuation + whitespace.
    let mut run_end = None;
    let mut idx = chars.len();
    while idx > 0 {
        idx -= 1;
        if is_quote_char(chars[idx]) && (idx + 1 == chars.len() || !is_quote_char(chars[idx + 1])) {
            if suffix_is_punctuation_only(&chars[idx + 1..]) {
                let mut run_start = idx;
                while run_start > 0 && is_quote_char(chars[run_start - 1]) {
                    run_start -= 1;
                }
                run_end = Some((run_start, idx + 1));
                break;
            }
        }
    }

    if let Some((run_start, end)) = run_end {
        chars.drain(run_start..end);
    }
    chars
}

fn strip_trailing_punctuation(chars: &[char]) -> Vec<char> {
    let mut end = chars.len();
    while end > 0 {
        let ch = chars[end - 1];
        if ch.is_whitespace() || matches!(ch, ':' | '–' | '—' | '-') {
            end -= 1;
        } else {
            break;
        }
    }
    chars[..end].to_vec()
}

fn collapse_whitespace(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            let start = i;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i - start >= 2 {
                out.push(' ');
            } else {
                out.push(chars[start]);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    let start = out
        .iter()
        .position(|ch| !ch.is_whitespace())
        .unwrap_or(out.len());
    let end = out
        .iter()
        .rposition(|ch| !ch.is_whitespace())
        .map(|index| index + 1)
        .unwrap_or(start);
    out[start..end].to_vec()
}

/// Plain-text title for a post, ported from `cleanPostTitle` (`src/lib/postTitle.ts`).
///
/// Empty input falls back to `"Untitled post"`.
pub fn clean_post_title(raw: &str) -> String {
    if raw.is_empty() {
        return "Untitled post".to_owned();
    }

    let chars: Vec<char> = raw.chars().collect();
    let chars = strip_markdown_links(&chars);
    let chars = strip_bare_urls(&chars);
    let chars = strip_leading_marker(&chars);
    let chars = strip_paired_delimiters(&chars);
    let chars = strip_single_asterisk_emphasis(&chars);
    let chars = strip_single_underscore_emphasis(&chars);
    let chars = strip_inline_code(&chars);
    let chars = strip_wrapping_quotes(&chars);
    let chars = strip_trailing_punctuation(&chars);
    let chars = collapse_whitespace(&chars);

    let text: String = chars.into_iter().collect();
    if text.is_empty() {
        "Untitled post".to_owned()
    } else {
        text
    }
}

/// `clean_post_title` for an optional database value (`None` -> `"Untitled post"`).
pub fn clean_post_title_opt(raw: Option<&str>) -> String {
    match raw {
        Some(value) => clean_post_title(value),
        None => "Untitled post".to_owned(),
    }
}

// ─── TipTap text extraction + result summaries ──────────────────────────────

/// Port of `extractTipTapTextLines` from `src/lib/calcs.ts`.
pub fn extract_tiptap_text_lines(node: &Value) -> Vec<String> {
    let Some(record) = node.as_object() else {
        return Vec::new();
    };

    if let Some(text) = record.get("text").and_then(Value::as_str) {
        let trimmed = text.trim();
        return if trimmed.is_empty() {
            Vec::new()
        } else {
            vec![trimmed.to_owned()]
        };
    }

    let Some(content) = record.get("content").and_then(Value::as_array) else {
        return Vec::new();
    };

    let node_type = record.get("type").and_then(Value::as_str);
    if matches!(node_type, Some("paragraph" | "heading" | "codeBlock")) {
        let mut line = String::new();
        for child in content {
            for piece in extract_tiptap_text_lines(child) {
                line.push_str(&piece);
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            Vec::new()
        } else {
            vec![trimmed.to_owned()]
        }
    } else {
        let mut lines = Vec::new();
        for child in content {
            lines.extend(extract_tiptap_text_lines(child));
        }
        lines
    }
}

/// Port of `extractDocumentLines` from `src/pages/PostView.tsx` (version diff helper).
pub fn extract_document_lines(node: &Value) -> Vec<String> {
    let Some(record) = node.as_object() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if let Some(text) = record.get("text").and_then(Value::as_str) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_owned());
        }
    }
    if let Some(content) = record.get("content").and_then(Value::as_array) {
        for child in content {
            lines.extend(extract_document_lines(child));
        }
    }
    lines
}

/// Returns true when a token occurs with JS `\b` boundaries on both sides (ASCII `\w`).
fn contains_bounded_token_ci(haystack: &str, tokens: &[&str]) -> bool {
    let lower = haystack.to_ascii_lowercase();
    for token in tokens {
        let token_lower = token.to_ascii_lowercase();
        let mut from = 0;
        while let Some(rel) = lower[from..].find(&token_lower) {
            let start = from + rel;
            let end = start + token_lower.len();
            let prev = lower[..start].chars().next_back();
            let first = lower[start..end].chars().next();
            let last = lower[start..end].chars().next_back();
            let next = lower[end..].chars().next();
            let before = is_word_boundary(prev, first);
            let after = is_word_boundary(last, next);
            if before && after {
                return true;
            }
            let step = lower[start..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            from = start + step;
        }
    }
    false
}

fn contains_class_digit(haystack: &str) -> bool {
    let lower = haystack.to_ascii_lowercase();
    let mut from = 0;
    while let Some(rel) = lower[from..].find("class") {
        let start = from + rel;
        let end = start + 5;
        let prev = lower[..start].chars().next_back();
        let first = lower[start..end].chars().next();
        let last = lower[start..end].chars().next_back();
        let next = lower[end..].chars().next();
        if is_word_boundary(prev, first) && is_word_boundary(last, next) {
            let rest = &lower[end..];
            let ws_len: usize = rest
                .chars()
                .take_while(|ch| ch.is_whitespace())
                .map(char::len_utf8)
                .sum();
            if ws_len > 0 {
                let after_ws = &rest[ws_len..];
                let mut chars = after_ws.chars();
                if let Some(digit) = chars.next() {
                    if digit.is_ascii_digit() {
                        let next_after_digit = chars.next();
                        if is_word_boundary(Some(digit), next_after_digit) {
                            return true;
                        }
                    }
                }
            }
        }
        let step = lower[start..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
        from = start + step;
    }
    false
}

fn contains_scientific_notation(normalized: &str) -> bool {
    let chars: Vec<char> = normalized.chars().collect();
    for i in 0..chars.len() {
        if !chars[i].is_ascii_digit() {
            continue;
        }
        if !is_word_boundary(
            if i == 0 { None } else { Some(chars[i - 1]) },
            Some(chars[i]),
        ) {
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
            j += 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
        }
        if j < chars.len() && (chars[j] == 'e' || chars[j] == 'E') {
            j += 1;
            if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                j += 1;
            }
            let digit_start = j;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > digit_start
                && is_word_boundary(
                    Some(chars[j - 1]),
                    if j < chars.len() {
                        Some(chars[j])
                    } else {
                        None
                    },
                )
            {
                return true;
            }
        }
    }
    false
}

fn contains_multiplier_notation(normalized: &str) -> bool {
    let chars: Vec<char> = normalized.chars().collect();
    for i in 0..chars.len() {
        if !chars[i].is_ascii_digit() {
            continue;
        }
        if !is_word_boundary(
            if i == 0 { None } else { Some(chars[i - 1]) },
            Some(chars[i]),
        ) {
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
            j += 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
        }
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        if j < chars.len() && (chars[j] == 'x' || chars[j] == 'X' || chars[j] == '×') {
            let marker = chars[j];
            let next = if j + 1 < chars.len() {
                Some(chars[j + 1])
            } else {
                None
            };
            if is_word_boundary(Some(marker), next) {
                return true;
            }
        }
    }
    false
}

fn is_likely_result_line(line: &str) -> bool {
    let normalized = line.trim();
    let lower = normalized.to_ascii_lowercase();
    let has_number = normalized
        .chars()
        .any(|ch| ch.is_ascii_digit() || ch == '∞')
        || lower.contains("infinity");
    if !has_number {
        return false;
    }

    const UNIT_TOKENS: &[&str] = &[
        "j", "joule", "joules", "n", "kg", "ton", "tons", "tnt", "kt", "mt", "gt", "tt", "pt",
        "et", "m/s", "km/h", "mach", "%", "cm", "m", "km", "m³", "cm³", "l", "tier",
    ];

    contains_bounded_token_ci(normalized, UNIT_TOKENS)
        || contains_class_digit(normalized)
        || contains_scientific_notation(normalized)
        || contains_multiplier_notation(normalized)
}

fn strip_result_prefix(line: &str) -> String {
    let trimmed = line.trim();
    let is_result_prefix = trimmed
        .get(..7)
        .map_or(false, |prefix| prefix.eq_ignore_ascii_case("result:"));
    if is_result_prefix {
        trimmed
            .get(7..)
            .map(|rest| rest.trim_start().trim_end().to_owned())
            .unwrap_or_else(|| trimmed.to_owned())
    } else {
        trimmed.to_owned()
    }
}

/// Splits on `/\s+-\s+/` (whitespace + hyphen + whitespace).
fn split_result_tier_parts(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut parts = Vec::new();
    let mut seg_start = 0;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '-'
            && i > 0
            && chars[i - 1].is_whitespace()
            && i + 1 < chars.len()
            && chars[i + 1].is_whitespace()
        {
            let mut sep_start = i;
            while sep_start > seg_start && chars[sep_start - 1].is_whitespace() {
                sep_start -= 1;
            }
            parts.push(chars[seg_start..sep_start].iter().collect::<String>());
            let mut next = i + 1;
            while next < chars.len() && chars[next].is_whitespace() {
                next += 1;
            }
            seg_start = next;
            i = next;
            continue;
        }
        i += 1;
    }
    parts.push(chars[seg_start..].iter().collect::<String>());
    parts
}

fn find_likely_tier(lines: &[String]) -> Option<String> {
    const KEYWORDS: &[&str] = &["tier", "attack potency", "lifting strength", "speed"];
    for line in lines {
        if !contains_bounded_token_ci(line, KEYWORDS) {
            continue;
        }
        let trimmed = line.trim();
        for keyword in KEYWORDS {
            let prefix_matches = trimmed
                .get(..keyword.len())
                .map_or(false, |prefix| prefix.eq_ignore_ascii_case(keyword));
            if !prefix_matches {
                continue;
            }
            let Some(rest) = trimmed.get(keyword.len()..) else {
                continue;
            };
            let Some(value) = rest.strip_prefix(':') else {
                continue;
            };
            let value = value.trim();
            return if value.is_empty() {
                None
            } else {
                Some(value.to_owned())
            };
        }
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        };
    }
    None
}

/// Port of `summarizeCalcResultFromDocument` from `src/lib/calcs.ts`.
pub fn summarize_calc_result_from_document(document: Option<&Value>) -> CalcResultSummary {
    let lines = match document {
        Some(document) => extract_tiptap_text_lines(document),
        None => Vec::new(),
    };
    if lines.is_empty() {
        return CalcResultSummary::default();
    }

    let heading_index = lines
        .iter()
        .rposition(|line| line.eq_ignore_ascii_case("result"));
    let candidate_lines: &[String] = match heading_index {
        Some(index) => &lines[index + 1..],
        None => &lines,
    };

    let Some(result_line) = candidate_lines
        .iter()
        .rev()
        .find(|line| is_likely_result_line(line))
    else {
        return CalcResultSummary::default();
    };

    let cleaned = strip_result_prefix(result_line);
    let parts = split_result_tier_parts(&cleaned);
    let result_part = parts
        .first()
        .map(|part| part.trim())
        .unwrap_or_default()
        .to_owned();
    let tier_parts = if parts.len() > 1 {
        parts[1..].join(" - ")
    } else {
        String::new()
    };
    let tier = if !tier_parts.trim().is_empty() {
        Some(tier_parts.trim().to_owned())
    } else {
        find_likely_tier(candidate_lines)
    };

    CalcResultSummary {
        result: if result_part.is_empty() {
            None
        } else {
            Some(result_part)
        },
        tier,
    }
}

/// Port of `summarizeCalcResult` from `src/lib/calcs.ts`.
pub fn summarize_calc_result(calc: &PublicCalcSummary) -> CalcResultSummary {
    let snapshot = calc
        .latest_version
        .as_ref()
        .and_then(|version| version.source_snapshot.as_ref());
    let document = calc
        .latest_version
        .as_ref()
        .and_then(|version| version.document.as_ref());

    let final_result = snapshot
        .and_then(|value| value.get("finalResult"))
        .and_then(Value::as_object);

    let Some(final_result) = final_result else {
        return summarize_calc_result_from_document(document);
    };

    let primary_value = final_result
        .get("primaryValue")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
    let primary_unit = final_result
        .get("primaryUnit")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
    let tier = final_result
        .get("tier")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            final_result
                .get("speedTier")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
        })
        .map(str::to_owned);

    let result = match primary_value {
        Some(value) => Some(match primary_unit {
            Some(unit) => format!("{value} {unit}"),
            None => value.to_owned(),
        }),
        None => summarize_calc_result_from_document(document).result,
    };

    CalcResultSummary { result, tier }
}

/// Port of `getSourceModuleLabel` from `src/lib/calcs.ts`.
pub fn get_source_module_label(source_module: Option<&str>) -> String {
    let Some(source_module) = source_module.filter(|value| !value.is_empty()) else {
        return "Manual".to_owned();
    };

    source_module
        .split(|ch| ch == '-' || ch == '_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut out: String = first.to_uppercase().collect();
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Port of `getCalcTags` from `src/lib/calcs.ts`.
pub fn get_calc_tags(calc: &PublicCalcSummary) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut push_tag = |tag: String| {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    };

    let source_module = calc
        .latest_version
        .as_ref()
        .and_then(|version| version.source_module.as_deref());
    let summary = summarize_calc_result(calc);

    push_tag(get_source_module_label(source_module));
    if let Some(status) = calc.review_status {
        push_tag(status.as_str().to_owned());
    }
    if let Some(tier) = summary.tier {
        push_tag(tier);
    }

    let snapshot = calc
        .latest_version
        .as_ref()
        .and_then(|version| version.source_snapshot.as_ref())
        .and_then(Value::as_object);
    if let Some(snapshot) = snapshot {
        if let Some(calculator_type) = snapshot
            .get("calculatorType")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            push_tag(get_source_module_label(Some(calculator_type)));
        }
        if let Some(mode) = snapshot
            .get("mode")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            push_tag(get_source_module_label(Some(mode)));
        }
    }

    tags.into_iter()
        .filter(|tag| !tag.is_empty())
        .take(5)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::types::{PublicCalcVersion, ReviewStatus, SourceType};
    use serde_json::json;

    // Ported from src/lib/__tests__/postTitle.test.ts.
    #[test]
    fn clean_post_title_keeps_plain_titles() {
        assert_eq!(clean_post_title("Goldy and A Mantis"), "Goldy and A Mantis");
        assert_eq!(
            clean_post_title("Gojo's Energy From Earthquake (assuming waves are fictional)"),
            "Gojo's Energy From Earthquake (assuming waves are fictional)"
        );
    }

    #[test]
    fn clean_post_title_drops_heading_link_and_url() {
        assert_eq!(
            clean_post_title(
                "# [\"Godspeed's Speed\"](https://www.youtube.com/watch?v=--kDFzVC4dQ&t=79s):"
            ),
            "Godspeed's Speed"
        );
    }

    #[test]
    fn clean_post_title_drops_emphasis_and_bare_urls() {
        assert_eq!(
            clean_post_title("**Bold** feat https://example.com/x"),
            "Bold feat"
        );
    }

    #[test]
    fn clean_post_title_keeps_literal_underscores_and_asterisks() {
        assert_eq!(clean_post_title("SCP_173 Speed"), "SCP_173 Speed");
        assert_eq!(clean_post_title("F = m * a"), "F = m * a");
        assert_eq!(
            clean_post_title("*Italic* and _emph_ and `code` and ~~gone~~"),
            "Italic and emph and code and gone"
        );
    }

    #[test]
    fn clean_post_title_falls_back_for_empty_titles() {
        assert_eq!(clean_post_title(""), "Untitled post");
        assert_eq!(clean_post_title_opt(None), "Untitled post");
        assert_eq!(clean_post_title("https://example.com"), "Untitled post");
    }

    // Ported from src/lib/__tests__/calcs.test.ts.
    fn sample_calc() -> PublicCalcSummary {
        PublicCalcSummary {
            id: "calc-1".to_owned(),
            title: "Moon crater".to_owned(),
            owner_id: "user-1".to_owned(),
            created_at: "2026-05-01T00:00:00.000Z".to_owned(),
            updated_at: "2026-05-02T00:00:00.000Z".to_owned(),
            owner_profile: None,
            latest_version: Some(PublicCalcVersion {
                id: "version-1".to_owned(),
                version_number: 2,
                source_type: SourceType::Generated,
                source_module: Some("kinetic-impact".to_owned()),
                created_at: "2026-05-02T00:00:00.000Z".to_owned(),
                source_snapshot: Some(json!({
                    "calculatorType": "meteor_entry",
                    "mode": "simple_mode",
                    "finalResult": {
                        "primaryValue": "4.2e+15",
                        "primaryUnit": "J",
                        "tier": "7-B"
                    }
                })),
                document: None,
            }),
            review_status: Some(ReviewStatus::Approved),
            favorite_count: 0,
            comment_count: 0,
        }
    }

    #[test]
    fn summarize_calc_result_reads_final_result_snapshot() {
        assert_eq!(
            summarize_calc_result(&sample_calc()),
            CalcResultSummary {
                result: Some("4.2e+15 J".to_owned()),
                tier: Some("7-B".to_owned()),
            }
        );
    }

    #[test]
    fn summarize_calc_result_falls_back_to_tiptap_document() {
        let mut calc = sample_calc();
        calc.latest_version = Some(PublicCalcVersion {
            id: "version-1".to_owned(),
            version_number: 2,
            source_type: SourceType::Manual,
            source_module: Some("kinetic-impact".to_owned()),
            source_snapshot: None,
            created_at: "2026-05-02T00:00:00.000Z".to_owned(),
            document: Some(json!({
                "type": "doc",
                "content": [
                    {
                        "type": "heading",
                        "attrs": { "level": 1 },
                        "content": [{ "type": "text", "text": "Custom user title" }]
                    },
                    {
                        "type": "heading",
                        "attrs": { "level": 2 },
                        "content": [{ "type": "text", "text": "Result" }]
                    },
                    {
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": "4.2e+15 J - 7-B" }]
                    }
                ]
            })),
        });

        assert_eq!(
            summarize_calc_result(&calc),
            CalcResultSummary {
                result: Some("4.2e+15 J".to_owned()),
                tier: Some("7-B".to_owned()),
            }
        );
    }

    #[test]
    fn document_summary_handles_tier_keyword_line_and_result_prefix() {
        let document = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Speed: 2.5 km/h" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Result: 1.5e+3 J" }] }
            ]
        });
        assert_eq!(
            summarize_calc_result_from_document(Some(&document)),
            CalcResultSummary {
                result: Some("1.5e+3 J".to_owned()),
                tier: Some("2.5 km/h".to_owned()),
            }
        );
    }

    #[test]
    fn labels_and_tags_match_ts() {
        assert_eq!(
            get_source_module_label(Some("kinetic-impact")),
            "Kinetic Impact"
        );
        assert_eq!(get_source_module_label(Some("simple_mode")), "Simple Mode");
        assert_eq!(get_source_module_label(None), "Manual");
        assert_eq!(get_source_module_label(Some("")), "Manual");
        assert_eq!(
            get_calc_tags(&sample_calc()),
            vec![
                "Kinetic Impact".to_owned(),
                "approved".to_owned(),
                "7-B".to_owned(),
                "Meteor Entry".to_owned(),
                "Simple Mode".to_owned(),
            ]
        );
    }

    #[test]
    fn extract_tiptap_text_lines_joins_inline_children() {
        let node = json!({
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "Hello" },
                { "type": "text", "text": "World" }
            ]
        });
        // Each text node is trimmed individually, then joined with no separator
        // (same as the TS flatMap(...).join('')).
        assert_eq!(
            extract_tiptap_text_lines(&node),
            vec!["HelloWorld".to_owned()]
        );
    }

    #[test]
    fn strip_result_prefix_is_safe_for_non_ascii_text() {
        assert_eq!(strip_result_prefix("  RESULT:   42 J  "), "42 J");
        assert_eq!(strip_result_prefix("éééé 123 J"), "éééé 123 J");
        assert_eq!(strip_result_prefix("😀😀 42 J"), "😀😀 42 J");
        assert_eq!(strip_result_prefix("結果値 42 J"), "結果値 42 J");
        assert_eq!(strip_result_prefix("İİİİ 42 J"), "İİİİ 42 J");
        assert_eq!(
            strip_result_prefix("Result: İstanbul 42 J"),
            "İstanbul 42 J"
        );
    }

    #[test]
    fn find_likely_tier_is_safe_for_non_ascii_text() {
        assert_eq!(
            find_likely_tier(&["Tier: 7-B".to_owned()]),
            Some("7-B".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["Speed: 2.5 km/h".to_owned()]),
            Some("2.5 km/h".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["Speed: 結果 42".to_owned()]),
            Some("結果 42".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["éééé tier: 7-B".to_owned()]),
            Some("éééé tier: 7-B".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["😀😀 tier: 7-B".to_owned()]),
            Some("😀😀 tier: 7-B".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["結果値 tier: 7-B".to_owned()]),
            Some("結果値 tier: 7-B".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["İİİ tier: 7-B".to_owned()]),
            Some("İİİ tier: 7-B".to_owned())
        );
        assert_eq!(
            find_likely_tier(&["İSTANBUL Speed: 結果 42".to_owned()]),
            Some("İSTANBUL Speed: 結果 42".to_owned())
        );
    }

    #[test]
    fn document_summary_handles_non_ascii_result_and_tier_lines() {
        let document = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "😀😀 tier: 7-B" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "éééé 123 J" }] }
            ]
        });
        assert_eq!(
            summarize_calc_result_from_document(Some(&document)),
            CalcResultSummary {
                result: Some("éééé 123 J".to_owned()),
                tier: Some("😀😀 tier: 7-B".to_owned()),
            }
        );

        let document = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Speed: 結果 42" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "İstanbul 42 J" }] }
            ]
        });
        assert_eq!(
            summarize_calc_result_from_document(Some(&document)),
            CalcResultSummary {
                result: Some("İstanbul 42 J".to_owned()),
                tier: Some("結果 42".to_owned()),
            }
        );
    }
}
