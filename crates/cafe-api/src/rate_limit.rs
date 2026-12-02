use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

pub struct LoginRateLimiter {
    max_attempts: usize,
    window: Duration,
    attempts: RwLock<HashMap<String, Vec<Instant>>>,
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::new(5, Duration::from_secs(60))
    }
}

impl LoginRateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self {
            max_attempts,
            window,
            attempts: RwLock::new(HashMap::new()),
        }
    }

    pub async fn is_blocked(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut guard = self.attempts.write().await;
        let list = guard.entry(key.to_string()).or_default();
        list.retain(|ts| now.duration_since(*ts) < self.window);
        list.len() >= self.max_attempts
    }

    pub async fn record_failure(&self, key: &str) {
        let now = Instant::now();
        let mut guard = self.attempts.write().await;
        let list = guard.entry(key.to_string()).or_default();
        list.retain(|ts| now.duration_since(*ts) < self.window);
        list.push(now);
    }

    pub async fn clear(&self, key: &str) {
        let mut guard = self.attempts.write().await;
        guard.remove(key);
    }
}
