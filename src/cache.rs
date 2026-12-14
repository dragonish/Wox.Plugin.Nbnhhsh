use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::model::GuessItem;

/// 缓存最近的查询结果，避免重复输入时反复请求接口。
pub const CACHE_TTL: Duration = Duration::from_secs(60);
pub const CACHE_MAX: usize = 32;

struct Entry {
    stamp: Instant,
    items: Vec<GuessItem>,
}

pub struct GuessCache {
    entries: HashMap<String, Entry>,
    ttl: Duration,
    max: usize,
}

impl GuessCache {
    fn new() -> Self {
        Self::with_limits(CACHE_TTL, CACHE_MAX)
    }

    fn with_limits(ttl: Duration, max: usize) -> Self {
        Self {
            entries: HashMap::new(),
            ttl,
            max,
        }
    }

    fn get(&mut self, text: &str, now: Instant) -> Option<Vec<GuessItem>> {
        let hit = self.entries.get(text)?;
        if now.saturating_duration_since(hit.stamp) > self.ttl {
            self.entries.remove(text);
            return None;
        }
        Some(hit.items.clone())
    }

    fn set(&mut self, text: &str, items: Vec<GuessItem>, now: Instant) {
        if !self.entries.contains_key(text) && self.entries.len() >= self.max {
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.stamp)
                .map(|(key, _)| key.clone())
            {
                self.entries.remove(&oldest);
            }
        }
        self.entries
            .insert(text.to_string(), Entry { stamp: now, items });
    }
}

static CACHE: LazyLock<Mutex<GuessCache>> = LazyLock::new(|| Mutex::new(GuessCache::new()));

fn lock() -> MutexGuard<'static, GuessCache> {
    CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn get(text: &str) -> Option<Vec<GuessItem>> {
    lock().get(text, Instant::now())
}

pub fn set(text: &str, items: Vec<GuessItem>) {
    lock().set(text, items, Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(label: &str) -> Vec<GuessItem> {
        vec![GuessItem {
            name: label.to_string(),
            ..Default::default()
        }]
    }

    #[test]
    fn returns_cached_items() {
        let mut cache = GuessCache::with_limits(Duration::from_secs(60), 2);
        let now = Instant::now();
        cache.set("a", items("a"), now);
        assert_eq!(
            cache.get("a", now + Duration::from_secs(59)),
            Some(items("a"))
        );
    }

    #[test]
    fn expires_after_ttl() {
        let mut cache = GuessCache::with_limits(Duration::from_secs(60), 2);
        let now = Instant::now();
        cache.set("a", items("a"), now);
        assert!(cache.get("a", now + Duration::from_secs(61)).is_none());
        assert!(cache.get("a", now + Duration::from_secs(62)).is_none());
    }

    #[test]
    fn evicts_oldest_entry() {
        let mut cache = GuessCache::with_limits(Duration::from_secs(60), 2);
        let now = Instant::now();
        cache.set("a", items("a"), now);
        cache.set("b", items("b"), now + Duration::from_secs(1));
        cache.set("c", items("c"), now + Duration::from_secs(2));
        assert!(cache.get("a", now + Duration::from_secs(3)).is_none());
        assert!(cache.get("b", now + Duration::from_secs(3)).is_some());
        assert!(cache.get("c", now + Duration::from_secs(3)).is_some());
    }

    #[test]
    fn refreshing_existing_key_does_not_evict() {
        let mut cache = GuessCache::with_limits(Duration::from_secs(60), 1);
        let now = Instant::now();
        cache.set("a", items("a"), now);
        cache.set("a", items("a2"), now + Duration::from_secs(1));
        assert_eq!(
            cache.get("a", now + Duration::from_secs(2)),
            Some(items("a2"))
        );
    }
}
