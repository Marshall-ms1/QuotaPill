use base64::Engine as _;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use serde_json::Value;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn value_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse::<f64>().ok().filter(|value| value.is_finite())
            }
        }
        _ => None,
    }
}

pub fn timestamp_to_iso(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => number_to_iso(number.as_f64()?),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            if let Ok(number) = trimmed.parse::<f64>() {
                return number_to_iso(number);
            }
            if let Ok(date) = DateTime::parse_from_rfc3339(trimmed) {
                return Some(
                    date.with_timezone(&Utc)
                        .to_rfc3339_opts(SecondsFormat::Millis, true),
                );
            }
            if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
                let midnight = date.and_hms_opt(0, 0, 0)?;
                return Some(
                    DateTime::<Utc>::from_naive_utc_and_offset(midnight, Utc)
                        .to_rfc3339_opts(SecondsFormat::Millis, true),
                );
            }
            None
        }
        _ => None,
    }
}

fn number_to_iso(number: f64) -> Option<String> {
    if !number.is_finite() {
        return None;
    }
    // Epoch seconds are below 10^11; anything larger is already milliseconds.
    let millis = if number.abs() < 100_000_000_000.0 {
        (number * 1000.0) as i64
    } else {
        number as i64
    };
    DateTime::<Utc>::from_timestamp_millis(millis)
        .map(|date| date.to_rfc3339_opts(SecondsFormat::Millis, true))
}

pub fn iso_after_seconds(seconds: f64) -> Option<String> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let millis = now_ms() + (seconds * 1000.0) as i64;
    DateTime::<Utc>::from_timestamp_millis(millis)
        .map(|date| date.to_rfc3339_opts(SecondsFormat::Millis, true))
}

pub fn is_jwt(value: &str) -> bool {
    let mut parts = value.split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    !header.is_empty()
        && !payload.is_empty()
        && !signature.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_'))
}

pub fn parse_jwt_payload(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn jwt_is_expired(token: &str, now: i64) -> bool {
    let Some(payload) = parse_jwt_payload(token) else {
        return false;
    };
    let Some(exp) = payload.get("exp").and_then(Value::as_f64) else {
        return false;
    };
    (exp * 1000.0) as i64 <= now + 60_000
}

pub fn truncate_detail(value: &str, max: usize) -> String {
    let clean = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > max {
        let mut short: String = clean.chars().take(max).collect();
        short.push('…');
        short
    } else {
        clean
    }
}

pub fn title_case(value: &str) -> String {
    value
        .trim()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .map(|word| {
            let mut characters = word.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
