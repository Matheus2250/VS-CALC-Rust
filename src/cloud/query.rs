//! Small PostgREST query builder and search escaping helpers (pure, unit-tested).

use url::form_urlencoded;

/// Escapes a search term for a PostgREST `.or()` ILIKE filter, with `%` on both ends.
///
/// Port of `toIlikeOrValue` from `src/lib/calcs.ts`:
/// 1. `\`, `%` and `_` are escaped for LIKE;
/// 2. `\` and `"` are then escaped for the PostgREST quoted-string parser;
/// 3. the result is wrapped in double quotes and `%...%`.
pub fn to_ilike_or_value(term: &str) -> String {
    let mut like_escaped = String::with_capacity(term.len() + 4);
    for ch in term.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            like_escaped.push('\\');
        }
        like_escaped.push(ch);
    }

    let mut quote_escaped = String::with_capacity(like_escaped.len() + 4);
    for ch in like_escaped.chars() {
        if matches!(ch, '\\' | '"') {
            quote_escaped.push('\\');
        }
        quote_escaped.push(ch);
    }

    format!("\"%{quote_escaped}%\"")
}

fn format_in_value(value: &str) -> String {
    let safe = !value.is_empty()
        && value.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '~' | '@' | ':' | '+')
        });
    if safe {
        value.to_owned()
    } else {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

/// Encodes query pairs the same way `URLSearchParams` does.
pub fn encode_query_pairs(pairs: &[(&str, &str)]) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        serializer.append_pair(key, value);
    }
    serializer.finish()
}

/// Accumulates query parameters for a PostgREST request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PostgrestQuery {
    params: Vec<(String, String)>,
}

impl PostgrestQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn params(&self) -> &[(String, String)] {
        &self.params
    }

    fn set_param(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some(existing) = self.params.iter_mut().find(|(k, _)| k == key) {
            existing.1 = value;
        } else {
            self.params.push((key.to_owned(), value));
        }
    }

    pub fn param(mut self, key: &str, value: impl Into<String>) -> Self {
        self.params.push((key.to_owned(), value.into()));
        self
    }

    pub fn select(mut self, columns: &str) -> Self {
        self.set_param("select", columns);
        self
    }

    pub fn eq(mut self, column: &str, value: &str) -> Self {
        self.params.push((column.to_owned(), format!("eq.{value}")));
        self
    }

    pub fn ilike(mut self, column: &str, pattern: &str) -> Self {
        self.params
            .push((column.to_owned(), format!("ilike.{pattern}")));
        self
    }

    /// PostgREST `column=in.(a,b,...)` filter; values with delimiters are quoted.
    pub fn in_<S: AsRef<str>>(mut self, column: &str, values: &[S]) -> Self {
        let list = values
            .iter()
            .map(|value| format_in_value(value.as_ref()))
            .collect::<Vec<_>>()
            .join(",");
        self.params
            .push((column.to_owned(), format!("in.({list})")));
        self
    }

    /// Logical OR filter. Mirrors postgrest-js `.or(...)`, which wraps the expression
    /// in parentheses: `or=(title.ilike."%x%",owner_display_name.ilike."%x%")`.
    pub fn or(mut self, filters: &str) -> Self {
        self.set_param("or", format!("({filters})"));
        self
    }

    /// Appends an ordering clause. Multiple calls produce `col.asc,other.desc`.
    pub fn order(mut self, column: &str, ascending: bool) -> Self {
        let clause = format!("{column}.{}", if ascending { "asc" } else { "desc" });
        if let Some(existing) = self.params.iter_mut().find(|(k, _)| k == "order") {
            existing.1.push(',');
            existing.1.push_str(&clause);
        } else {
            self.params.push(("order".to_owned(), clause));
        }
        self
    }

    pub fn limit(mut self, limit: u32) -> Self {
        self.set_param("limit", limit.to_string());
        self
    }

    pub fn offset(mut self, offset: u32) -> Self {
        self.set_param("offset", offset.to_string());
        self
    }

    /// Inclusive `from..=to` range, sent as `offset` + `limit`.
    pub fn range(mut self, from: u32, to: u32) -> Self {
        self = self.offset(from);
        let limit = to.saturating_sub(from).saturating_add(1);
        self.limit(limit)
    }

    pub fn to_query_string(&self) -> String {
        let mut serializer = form_urlencoded::Serializer::new(String::new());
        for (key, value) in &self.params {
            serializer.append_pair(key, value);
        }
        serializer.finish()
    }

    pub fn build_path(&self, table: &str) -> String {
        let query = self.to_query_string();
        if query.is_empty() {
            format!("/rest/v1/{table}")
        } else {
            format!("/rest/v1/{table}?{query}")
        }
    }
}

/// Builds `/rest/v1/{table}?...` for a query.
pub fn build_postgrest_query(table: &str, query: &PostgrestQuery) -> String {
    query.build_path(table)
}

/// Parses the total row count from a PostgREST `Content-Range` header
/// (`0-11/123`, `*/0`, `0-0/*`). `*` or malformed headers return `None`.
pub fn parse_content_range_total(header: &str) -> Option<i64> {
    let (_, total) = header.rsplit_once('/')?;
    let total = total.trim();
    if total == "*" || total.is_empty() {
        return None;
    }
    total.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from src/lib/__tests__/calcs.search.test.ts.
    #[test]
    fn to_ilike_wraps_term_in_percent_and_double_quotes() {
        assert_eq!(to_ilike_or_value("force"), "\"%force%\"");
    }

    #[test]
    fn to_ilike_keeps_parentheses_and_commas_inside_quotes() {
        assert_eq!(
            to_ilike_or_value("Dragon (Ball), v2"),
            "\"%Dragon (Ball), v2%\""
        );
    }

    #[test]
    fn to_ilike_escapes_like_wildcards_with_double_backslashes() {
        assert_eq!(to_ilike_or_value("50%_off"), "\"%50\\\\%\\\\_off%\"");
    }

    #[test]
    fn to_ilike_escapes_double_quotes_and_backslashes() {
        assert_eq!(
            to_ilike_or_value("say \"hi\" \\ now"),
            "\"%say \\\"hi\\\" \\\\\\\\ now%\""
        );
    }

    #[test]
    fn build_postgrest_query_encodes_select_filters_or_order_range() {
        let pattern = to_ilike_or_value("force");
        let query = PostgrestQuery::new()
            .select("*")
            .eq("source_module", "force")
            .eq("review_status", "approved")
            .or(&format!(
                "title.ilike.{pattern},owner_display_name.ilike.{pattern},source_module.ilike.{pattern}"
            ))
            .order("title", true)
            .order("updated_at", false)
            .range(12, 23);

        let path = build_postgrest_query("public_calc_summaries", &query);
        assert!(path.starts_with("/rest/v1/public_calc_summaries?"));

        let query_string = path.split_once('?').unwrap().1;
        let decoded: Vec<(String, String)> = form_urlencoded::parse(query_string.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();

        assert!(decoded.contains(&("select".to_owned(), "*".to_owned())));
        assert!(decoded.contains(&("source_module".to_owned(), "eq.force".to_owned())));
        assert!(decoded.contains(&("review_status".to_owned(), "eq.approved".to_owned())));
        assert!(decoded.contains(&(
            "or".to_owned(),
            "(title.ilike.\"%force%\",owner_display_name.ilike.\"%force%\",source_module.ilike.\"%force%\")"
                .to_owned()
        )));
        assert!(decoded.contains(&("order".to_owned(), "title.asc,updated_at.desc".to_owned())));
        assert!(decoded.contains(&("offset".to_owned(), "12".to_owned())));
        assert!(decoded.contains(&("limit".to_owned(), "12".to_owned())));
    }

    #[test]
    fn postgrest_in_quotes_only_values_with_delimiters() {
        let query = PostgrestQuery::new().in_("id", &["a-b", "x,y"]);
        let decoded = query
            .params()
            .iter()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v.clone())
            .unwrap();
        assert_eq!(decoded, "in.(a-b,\"x,y\")");
    }

    #[test]
    fn content_range_total_parses_exact_counts() {
        assert_eq!(parse_content_range_total("0-11/123"), Some(123));
        assert_eq!(parse_content_range_total("*/0"), Some(0));
        assert_eq!(parse_content_range_total("0-0/*"), None);
        assert_eq!(parse_content_range_total("garbage"), None);
    }
}
