use std::time::{Duration, Instant};

pub const MAX_DURATION_SECONDS: u64 = 7 * 24 * 60 * 60;

pub struct Session {
    duration_seconds: Option<u64>,
    deadline: Option<Instant>,
}

impl Session {
    pub fn new(duration_seconds: Option<u64>, now: Instant) -> Result<Self, String> {
        if duration_seconds.is_some_and(|seconds| !(1..=MAX_DURATION_SECONDS).contains(&seconds)) {
            return Err("保活时长须在 1 秒到 7 天之间。".into());
        }
        Ok(Self {
            duration_seconds,
            deadline: duration_seconds.map(|seconds| now + Duration::from_secs(seconds)),
        })
    }

    pub fn duration_seconds(&self) -> Option<u64> {
        self.duration_seconds
    }

    pub fn remaining(&self, now: Instant) -> Option<u64> {
        self.deadline.map(|deadline| {
            let remaining = deadline.saturating_duration_since(now);
            remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0)
        })
    }

    pub fn expired(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|deadline| deadline <= now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_session_uses_elapsed_time_and_rounds_up() {
        let now = Instant::now();
        let session = Session::new(Some(300), now).unwrap();
        assert_eq!(session.duration_seconds(), Some(300));
        assert_eq!(
            session.remaining(now + Duration::from_millis(1_200)),
            Some(299)
        );
        assert!(!session.expired(now + Duration::from_secs(299)));
        assert!(session.expired(now + Duration::from_secs(300)));
    }

    #[test]
    fn indefinite_session_has_no_deadline() {
        let now = Instant::now();
        let session = Session::new(None, now).unwrap();
        assert_eq!(session.remaining(now), None);
        assert!(!session.expired(now + Duration::from_secs(MAX_DURATION_SECONDS)));
    }

    #[test]
    fn invalid_durations_are_rejected() {
        let now = Instant::now();
        assert!(Session::new(Some(0), now).is_err());
        assert!(Session::new(Some(MAX_DURATION_SECONDS + 1), now).is_err());
        assert!(Session::new(Some(MAX_DURATION_SECONDS), now).is_ok());
    }
}
