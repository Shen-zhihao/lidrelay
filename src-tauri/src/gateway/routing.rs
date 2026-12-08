use axum::http::{HeaderMap, StatusCode, header};
use std::time::Duration;

const MAX_REST: Duration = Duration::from_secs(15 * 60);

/// A 429 rejected the dispatch. Other HTTP failures and transport timeouts
/// can arrive after execution began, so their result is unknown.
pub fn can_switch_after_status(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS
}

pub fn can_switch_after_transport(error: &reqwest::Error) -> bool {
    error.is_connect() && !error.is_timeout()
}

pub fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let seconds = headers
        .get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    Some(Duration::from_secs(seconds).min(MAX_REST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn retry_after_is_bounded_to_fifteen_minutes() {
        let mut headers = HeaderMap::new();
        headers.insert(header::RETRY_AFTER, HeaderValue::from_static("3"));
        assert_eq!(retry_after(&headers), Some(Duration::from_secs(3)));
        headers.insert(header::RETRY_AFTER, HeaderValue::from_static("3600"));
        assert_eq!(retry_after(&headers), Some(MAX_REST));
        headers.insert(header::RETRY_AFTER, HeaderValue::from_static("later"));
        assert_eq!(retry_after(&headers), None);
    }
}
