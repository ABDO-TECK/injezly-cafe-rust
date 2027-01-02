use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

const DEFAULT_MAX_TRACKED_KEYS: usize = 8192;

pub struct LoginRateLimiter {
    max_attempts: usize,
    window: Duration,
    max_keys: usize,
    attempts: RwLock<HashMap<String, Vec<Instant>>>,
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::with_max_keys(5, Duration::from_secs(60), DEFAULT_MAX_TRACKED_KEYS)
    }
}

impl LoginRateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self::with_max_keys(max_attempts, window, DEFAULT_MAX_TRACKED_KEYS)
    }

    pub fn with_max_keys(max_attempts: usize, window: Duration, max_keys: usize) -> Self {
        Self {
            max_attempts,
            window,
            max_keys: max_keys.max(1),
            attempts: RwLock::new(HashMap::new()),
        }
    }

    fn prune_expired(map: &mut HashMap<String, Vec<Instant>>, now: Instant, window: Duration) {
        map.retain(|_, list| {
            list.retain(|ts| now.duration_since(*ts) < window);
            !list.is_empty()
        });
    }

    fn evict_if_full(
        map: &mut HashMap<String, Vec<Instant>>,
        max_keys: usize,
        now: Instant,
        window: Duration,
    ) {
        if map.len() < max_keys {
            return;
        }
        Self::prune_expired(map, now, window);
        while map.len() >= max_keys {
            let oldest_key = map
                .iter()
                .min_by_key(|(_, list)| list.last().copied().unwrap_or(now))
                .map(|(k, _)| k.clone());
            match oldest_key {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
    }

    pub async fn is_blocked(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut guard = self.attempts.write().await;
        let Some(list) = guard.get_mut(key) else {
            return false;
        };
        list.retain(|ts| now.duration_since(*ts) < self.window);
        if list.is_empty() {
            guard.remove(key);
            return false;
        }
        list.len() >= self.max_attempts
    }

    pub async fn record_failure(&self, key: &str) {
        let now = Instant::now();
        let mut guard = self.attempts.write().await;
        if !guard.contains_key(key) {
            Self::evict_if_full(&mut guard, self.max_keys, now, self.window);
        }
        let list = guard.entry(key.to_string()).or_default();
        list.retain(|ts| now.duration_since(*ts) < self.window);
        list.push(now);
    }

    pub async fn clear(&self, key: &str) {
        let mut guard = self.attempts.write().await;
        guard.remove(key);
    }

    #[cfg(test)]
    pub async fn tracked_key_count(&self) -> usize {
        self.attempts.read().await.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn blocks_after_max_attempts_and_clears() {
        let limiter = LoginRateLimiter::new(3, Duration::from_secs(60));
        assert!(!limiter.is_blocked("k1").await);
        assert_eq!(limiter.tracked_key_count().await, 0);

        limiter.record_failure("k1").await;
        limiter.record_failure("k1").await;
        assert!(!limiter.is_blocked("k1").await);
        limiter.record_failure("k1").await;
        assert!(limiter.is_blocked("k1").await);

        limiter.clear("k1").await;
        assert!(!limiter.is_blocked("k1").await);
        assert_eq!(limiter.tracked_key_count().await, 0);
    }

    #[tokio::test]
    async fn prunes_expired_entries_and_enforces_max_keys() {
        let short = LoginRateLimiter::with_max_keys(2, Duration::from_millis(40), 4);
        short.record_failure("old").await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(!short.is_blocked("old").await);
        assert_eq!(short.tracked_key_count().await, 0);

        let bounded = LoginRateLimiter::with_max_keys(2, Duration::from_secs(60), 3);
        for i in 0..10 {
            bounded.record_failure(&format!("attacker-{i}")).await;
        }
        assert!(bounded.tracked_key_count().await <= 3);
    }
}
