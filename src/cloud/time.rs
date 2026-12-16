//! Date/time formatting helpers ported from `src/lib/formatTime.ts`.

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

fn parse_timestamp_millis(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(datetime) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(datetime.timestamp_millis());
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S%.f") {
        return naive
            .and_local_timezone(Local)
            .single()
            .map(|datetime| datetime.timestamp_millis());
    }
    None
}

fn parse_local(value: &str) -> Option<DateTime<Local>> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(datetime) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(datetime.with_timezone(&Local));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S%.f") {
        return naive.and_local_timezone(Local).single();
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RelativeUnit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

fn format_relative_intl(value: i64, unit: RelativeUnit) -> String {
    match unit {
        RelativeUnit::Second => match value {
            0 => "now".to_owned(),
            v if v < 0 => format!("{}s ago", -v),
            v => format!("in {v}s"),
        },
        RelativeUnit::Minute => match value {
            0 => "this minute".to_owned(),
            v if v < 0 => format!("{}m ago", -v),
            v => format!("in {v}m"),
        },
        RelativeUnit::Hour => match value {
            0 => "this hour".to_owned(),
            v if v < 0 => format!("{}h ago", -v),
            v => format!("in {v}h"),
        },
        RelativeUnit::Day => match value {
            -1 => "yesterday".to_owned(),
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            v if v < 0 => format!("{}d ago", -v),
            v => format!("in {v}d"),
        },
        RelativeUnit::Week => match value {
            -1 => "last wk.".to_owned(),
            0 => "this wk.".to_owned(),
            1 => "next wk.".to_owned(),
            v if v < 0 => format!("{}w ago", -v),
            v => format!("in {v}w"),
        },
        RelativeUnit::Month => match value {
            -1 => "last mo.".to_owned(),
            0 => "this mo.".to_owned(),
            1 => "next mo.".to_owned(),
            v if v < 0 => format!("{}mo ago", -v),
            v => format!("in {v}mo"),
        },
        RelativeUnit::Year => match value {
            -1 => "last yr.".to_owned(),
            0 => "this yr.".to_owned(),
            1 => "next yr.".to_owned(),
            v if v < 0 => format!("{}y ago", -v),
            v => format!("in {v}y"),
        },
    }
}

const RELATIVE_STEPS: [(Option<i64>, i64, RelativeUnit); 7] = [
    (Some(60), 1, RelativeUnit::Second),
    (Some(3600), 60, RelativeUnit::Minute),
    (Some(86400), 3600, RelativeUnit::Hour),
    (Some(604800), 86400, RelativeUnit::Day),
    (Some(2629800), 604800, RelativeUnit::Week),
    (Some(31557600), 2629800, RelativeUnit::Month),
    (None, 31557600, RelativeUnit::Year),
];

/// Compact relative timestamp ("5m ago", "3d ago", ...) using `now` as reference.
pub fn format_relative_time_with_now(value: &str, now: DateTime<Utc>) -> String {
    let Some(timestamp_ms) = parse_timestamp_millis(value) else {
        return String::new();
    };

    let elapsed_seconds = js_round((timestamp_ms - now.timestamp_millis()) as f64 / 1000.0);
    let magnitude = elapsed_seconds.abs();

    if magnitude < 45 {
        return "now".to_owned();
    }

    for (limit, divisor, unit) in RELATIVE_STEPS {
        if limit.map_or(true, |limit| magnitude < limit) {
            let value = js_round(elapsed_seconds as f64 / divisor as f64);
            return format_relative_intl(value, unit);
        }
    }

    String::new()
}

/// Compact relative timestamp for social surfaces, e.g. "5m ago", "3d ago".
pub fn format_relative_time(value: &str) -> String {
    format_relative_time_with_now(value, Utc::now())
}

/// Full readable date, e.g. "Jul 2, 2026".
pub fn format_short_date(value: &str) -> String {
    let Some(date) = parse_local(value) else {
        return String::new();
    };
    format!(
        "{} {}, {}",
        MONTH_SHORT[(date.month() - 1) as usize],
        date.day(),
        date.year()
    )
}

fn to_12_hour(hour: u32) -> (u32, &'static str) {
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let hour12 = match hour % 12 {
        0 => 12,
        other => other,
    };
    (hour12, suffix)
}

/// Verbose date with time, used for tooltips, e.g. "July 2, 2026 at 2:05 PM".
pub fn format_full_date(value: &str) -> String {
    let Some(date) = parse_local(value) else {
        return String::new();
    };
    let (hour12, suffix) = to_12_hour(date.hour());
    format!(
        "{} {}, {} at {}:{:02} {}",
        MONTH_LONG[(date.month() - 1) as usize],
        date.day(),
        date.year(),
        hour12,
        date.minute(),
        suffix
    )
}

/// Short date with clock time, e.g. "Jul 2, 2:05 PM".
pub fn format_short_date_time(value: &str) -> String {
    let Some(date) = parse_local(value) else {
        return String::new();
    };
    let (hour12, suffix) = to_12_hour(date.hour());
    format!(
        "{} {}, {}:{:02} {}",
        MONTH_SHORT[(date.month() - 1) as usize],
        date.day(),
        hour12,
        date.minute(),
        suffix
    )
}

/// Clock time only, e.g. "2:05 PM".
pub fn format_clock_time(value: &str) -> String {
    let Some(date) = parse_local(value) else {
        return String::new();
    };
    let (hour12, suffix) = to_12_hour(date.hour());
    format!("{}:{:02} {}", hour12, date.minute(), suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    #[test]
    fn relative_time_matches_intl_narrow_outputs() {
        let now = DateTime::parse_from_rfc3339("2026-07-02T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let ago = |seconds: i64| {
            format_relative_time_with_now(&(now - Duration::seconds(seconds)).to_rfc3339(), now)
        };

        assert_eq!(ago(10), "now");
        assert_eq!(ago(300), "5m ago");
        assert_eq!(ago(7200), "2h ago");
        assert_eq!(ago(86400), "yesterday");
        assert_eq!(ago(2 * 86400), "2d ago");
        assert_eq!(ago(10 * 86400), "last wk.");
        assert_eq!(ago(14 * 86400), "2w ago");
        assert_eq!(ago(800 * 86400), "2y ago");
        assert_eq!(ago(-2 * 86400), "in 2d");
        assert_eq!(ago(-86400), "tomorrow");
        assert_eq!(ago(-10 * 86400), "next wk.");

        let future_week = format_relative_time_with_now(
            &(now + Duration::weeks(1) + Duration::minutes(1)).to_rfc3339(),
            now,
        );
        assert_eq!(future_week, "next wk.");
    }

    #[test]
    fn absolute_date_formats_match_en_us() {
        let local = Local
            .with_ymd_and_hms(2026, 7, 2, 14, 5, 0)
            .single()
            .expect("local datetime");
        let iso = local.to_rfc3339();
        assert_eq!(format_short_date(&iso), "Jul 2, 2026");
        assert_eq!(format_full_date(&iso), "July 2, 2026 at 2:05 PM");
        assert_eq!(format_short_date_time(&iso), "Jul 2, 2:05 PM");
        assert_eq!(format_clock_time(&iso), "2:05 PM");
    }

    #[test]
    fn invalid_dates_return_empty_strings() {
        assert_eq!(format_short_date("not-a-date"), "");
        assert_eq!(format_full_date(""), "");
        assert_eq!(format_relative_time("nope"), "");
    }
}
