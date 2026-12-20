//! The in-memory store: least recently used entries go first once it holds more than
//! `max_entries` entries or `max_bytes` bytes.

use std::collections::{BTreeMap, HashMap};

use super::Entry;

pub(crate) struct Lru {
    map: HashMap<String, (Entry, u64)>,
    /// Last use → key, oldest first.
    order: BTreeMap<u64, String>,
    tick: u64,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}

impl Lru {
    pub(crate) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Lru {
            map: HashMap::new(),
            order: BTreeMap::new(),
            tick: 0,
            bytes: 0,
            max_entries,
            max_bytes,
        }
    }

    pub(crate) fn get(&mut self, key: &str) -> Option<Entry> {
        self.tick += 1;
        let tick = self.tick;
        let (entry, used) = self.map.get_mut(key)?;
        self.order.remove(used);
        *used = tick;
        self.order.insert(tick, key.to_string());
        Some(entry.clone())
    }

    pub(crate) fn put(&mut self, entry: Entry) {
        self.remove(&entry.key);
        let size = entry.size();
        if self.max_entries == 0 || size > self.max_bytes {
            return;
        }
        self.tick += 1;
        self.order.insert(self.tick, entry.key.clone());
        self.bytes += size;
        self.map.insert(entry.key.clone(), (entry, self.tick));
        while self.map.len() > self.max_entries || self.bytes > self.max_bytes {
            let Some((_, key)) = self.order.pop_first() else {
                break;
            };
            if let Some((old, _)) = self.map.remove(&key) {
                self.bytes -= old.size();
            }
        }
    }

    pub(crate) fn remove(&mut self, key: &str) {
        if let Some((old, used)) = self.map.remove(key) {
            self.order.remove(&used);
            self.bytes -= old.size();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, body: usize) -> Entry {
        Entry {
            key: key.into(),
            status: 200,
            headers: Vec::new(),
            created: 0,
            revalidate: None,
            tags: Vec::new(),
            body: vec![b'x'; body],
        }
    }

    #[test]
    fn evicts_least_recently_used() {
        let mut lru = Lru::new(2, usize::MAX);
        lru.put(entry("a", 1));
        lru.put(entry("b", 1));
        assert!(lru.get("a").is_some()); // b is now the oldest
        lru.put(entry("c", 1));
        assert!(lru.get("b").is_none());
        assert!(lru.get("a").is_some());
        assert!(lru.get("c").is_some());
    }

    #[test]
    fn bounded_by_bytes() {
        let size = entry("a", 100).size();
        let mut lru = Lru::new(100, size * 2);
        lru.put(entry("a", 100));
        lru.put(entry("b", 100));
        lru.put(entry("c", 100));
        assert!(lru.get("a").is_none());
        assert_eq!(lru.bytes, size * 2);
        // Larger than the whole budget: never stored.
        lru.put(entry("huge", size * 3));
        assert!(lru.get("huge").is_none());
        lru.remove("b");
        lru.remove("c");
        assert_eq!(lru.bytes, 0);
    }
}
