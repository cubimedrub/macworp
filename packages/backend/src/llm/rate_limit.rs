//! Per-user limit of LLM requests per hour.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

/// Length of the window the limit counts in.
const WINDOW: Duration = Duration::from_secs(3600);

/// Counts the requests of each user over the last hour. Kept in memory: a restart of the server
/// resets it, which is fine for a cost guard.
pub struct RateLimiter {
    /// Requests allowed per user and hour, `0` for no limit
    limit: u32,
    /// When each user's recent requests were made, oldest first
    requests: Mutex<HashMap<i64, VecDeque<Instant>>>,
}

impl RateLimiter {
    /// Creates a limiter.
    ///
    /// # Arguments
    /// * `limit` - requests allowed per user and hour, `0` for no limit
    pub fn new(limit: u32) -> Self {
        Self {
            limit,
            requests: Mutex::default(),
        }
    }

    /// Counts a request of `user_id` unless the limit is used up.
    ///
    /// # Arguments
    /// * `user_id` - the user making the request
    ///
    /// # Errors
    /// The time after which the user may ask again.
    pub fn check(&self, user_id: i64) -> Result<(), Duration> {
        self.check_at(user_id, Instant::now())
    }

    /// [`RateLimiter::check`] with the current time given, so tests need no sleeping.
    ///
    /// # Arguments
    /// * `user_id` - the user making the request
    /// * `now` - the current time
    fn check_at(&self, user_id: i64, now: Instant) -> Result<(), Duration> {
        if self.limit == 0 {
            return Ok(());
        }
        let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        let recent = requests.entry(user_id).or_default();
        while recent
            .front()
            .is_some_and(|time| now.duration_since(*time) >= WINDOW)
        {
            recent.pop_front();
        }
        if recent.len() >= self.limit as usize {
            let oldest = *recent.front().expect("the limit is above zero");
            return Err(WINDOW.saturating_sub(now.duration_since(oldest)));
        }
        recent.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The limit counts per user and frees up as the hour passes.
    #[test]
    fn limits_per_user_and_hour() {
        let limiter = RateLimiter::new(2);
        let start = Instant::now();
        assert!(limiter.check_at(1, start).is_ok());
        assert!(limiter.check_at(1, start).is_ok());
        let wait = limiter
            .check_at(1, start + Duration::from_secs(60))
            .unwrap_err();
        assert_eq!(wait, Duration::from_secs(3540));
        assert!(
            limiter.check_at(2, start).is_ok(),
            "another user is not affected"
        );
        assert!(limiter.check_at(1, start + WINDOW).is_ok());
    }

    /// Zero means no limit.
    #[test]
    fn zero_is_unlimited() {
        let limiter = RateLimiter::new(0);
        for _ in 0..100 {
            assert!(limiter.check(1).is_ok());
        }
    }
}
