use axum::http::StatusCode;

/// A 429 rejected the dispatch. Other HTTP failures and transport timeouts
/// can arrive after execution began, so their result is unknown.
pub fn can_switch_after_status(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS
}

pub fn can_switch_after_transport(error: &reqwest::Error) -> bool {
    error.is_connect() && !error.is_timeout()
}
