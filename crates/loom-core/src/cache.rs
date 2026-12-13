//! Hard-byte-capped LRU cache ensuring bounded memory usage across thumbnails and icons.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// Live cache accounting snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStats {
    /// Number of entries currently stored.
    pub entries: usize,
    /// Total tracked byte payload across stored entries.
    pub used_bytes: usize,
    /// Maximum allowed byte budget.
    pub max_bytes: usize,
    /// Cumulative cache hits.
    pub hits: u64,
    /// Cumulative cache misses.
    pub misses: u64,
    /// Cumulative evictions due to byte budget pressure.
    pub evictions: u64,
}

struct Entry<V> {
    value: V,
    bytes: usize,
    tick: u64,
}

/// Bounded-byte Least Recently Used (LRU) cache implemented without unsafe code.
pub struct ByteLruCache<K, V> {
    max_bytes: usize,
    used_bytes: usize,
    clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    entries: HashMap<K, Entry<V>>,
    lru_order: BTreeMap<u64, K>,
}

impl<K, V> ByteLruCache<K, V>
where
    K: Clone + Eq + Hash,
{
    /// Creates a new LRU cache with a strict byte ceiling.
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            used_bytes: 0,
            clock: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            entries: HashMap::new(),
            lru_order: BTreeMap::new(),
        }
    }

    /// Retrieves a shared reference to the value, refreshing its recency timestamp.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let Some(entry) = self.entries.get_mut(key) else {
            self.misses = self.misses.saturating_add(1);
            return None;
        };

        self.clock = self.clock.saturating_add(1);
        let old_tick = entry.tick;
        entry.tick = self.clock;
        self.lru_order.remove(&old_tick);
        self.lru_order.insert(self.clock, key.clone());
        self.hits = self.hits.saturating_add(1);

        self.entries.get(key).map(|item| &item.value)
    }

    /// Inserts a key/value pair with its tracked byte weight, evicting older entries as needed.
    ///
    /// Entries larger than `max_bytes` alone are not cached so the invariant
    /// `used_bytes <= max_bytes` always holds.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        if self.max_bytes == 0 || bytes > self.max_bytes {
            return;
        }

        if let Some(prev) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(prev.bytes);
            self.lru_order.remove(&prev.tick);
        }

        while self.used_bytes.saturating_add(bytes) > self.max_bytes {
            let Some((&oldest_tick, _)) = self.lru_order.iter().next() else {
                break;
            };
            if let Some(evicted_key) = self.lru_order.remove(&oldest_tick) {
                if let Some(removed) = self.entries.remove(&evicted_key) {
                    self.used_bytes = self.used_bytes.saturating_sub(removed.bytes);
                    self.evictions = self.evictions.saturating_add(1);
                }
            }
        }

        self.clock = self.clock.saturating_add(1);
        self.used_bytes = self.used_bytes.saturating_add(bytes);
        self.lru_order.insert(self.clock, key.clone());
        self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                tick: self.clock,
            },
        );
    }

    /// Removes a specific entry from the cache.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let removed = self.entries.remove(key)?;
        self.used_bytes = self.used_bytes.saturating_sub(removed.bytes);
        self.lru_order.remove(&removed.tick);
        Some(removed.value)
    }

    /// Clears all cached entries and resets active byte accounting.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru_order.clear();
        self.used_bytes = 0;
    }

    /// Returns current cache statistics.
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            entries: self.entries.len(),
            used_bytes: self.used_bytes,
            max_bytes: self.max_bytes,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ByteLruCache;

    #[test]
    fn enforces_byte_cap_and_lru_eviction() {
        let mut cache = ByteLruCache::new(100);
        cache.insert("a", vec![1_u8; 40], 40);
        cache.insert("b", vec![2_u8; 40], 40);
        // Touch "a" so "b" becomes least recently used.
        assert!(cache.get(&"a").is_some());
        cache.insert("c", vec![3_u8; 40], 40);

        assert!(cache.get(&"a").is_some());
        assert!(cache.get(&"b").is_none());
        assert!(cache.get(&"c").is_some());

        let stats = cache.stats();
        assert_eq!(stats.used_bytes, 80);
        assert_eq!(stats.evictions, 1);
    }

    #[test]
    fn rejects_single_entry_larger_than_budget() {
        let mut cache = ByteLruCache::new(64);
        cache.insert("huge", 1_u8, 128);
        assert_eq!(cache.stats().entries, 0);
        assert_eq!(cache.stats().used_bytes, 0);
    }
}
