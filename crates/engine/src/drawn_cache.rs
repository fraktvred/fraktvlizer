//! A cache that keeps only what was drawn: the texts, stills, turns and frames the engine holds
//! between renders. Each use marks its key; a sweep drops the unmarked entries and starts over.
use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// A map whose entries live while something draws them. Reads and writes go to the map itself
/// (`Deref`), so moving an entry to another key or making one on first use is plain map code; only
/// `mark` and `sweep` are its own. The marks are a set, so an engine that marks every frame but
/// never sweeps (a pictures engine never runs `plan`, so its turns were never swept) holds one mark
/// per key, not one per frame.
pub(crate) struct DrawnCache<K, V> {
    map: HashMap<K, V>,
    marked: HashSet<K>,
}

impl<K, V> Default for DrawnCache<K, V> {
    fn default() -> Self {
        Self { map: HashMap::new(), marked: HashSet::new() }
    }
}

impl<K: Eq + Hash, V> DrawnCache<K, V> {
    /// `key` was drawn (or asked for) since the last sweep. Borrowed, so a key already marked this
    /// render (a still's path every frame) is not copied again.
    pub(crate) fn mark<Q>(&mut self, key: &Q)
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ToOwned<Owned = K> + ?Sized,
    {
        if !self.marked.contains(key) {
            self.marked.insert(key.to_owned());
        }
    }

    /// Drop the entries not marked since the last sweep, and forget the marks.
    pub(crate) fn sweep(&mut self) {
        self.sweep_over(0);
    }

    /// As `sweep`, but drop entries only once there are more than `limit`; the marks are forgotten
    /// either way, so an entry must be drawn again before the next sweep to stay.
    pub(crate) fn sweep_over(&mut self, limit: usize) {
        if self.map.len() > limit {
            self.map.retain(|key, _| self.marked.contains(key));
        }
        self.marked.clear();
    }
}

impl<K, V> std::ops::Deref for DrawnCache<K, V> {
    type Target = HashMap<K, V>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl<K, V> std::ops::DerefMut for DrawnCache<K, V> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_keeps_only_what_was_marked() {
        let mut cache = DrawnCache::default();
        cache.insert(1, "a");
        cache.insert(2, "b");
        cache.mark(&1);
        cache.sweep();
        assert_eq!(cache.keys().copied().collect::<Vec<_>>(), [1]);
        // marks do not carry over: undrawn since that sweep, it goes at the next
        cache.sweep();
        assert!(cache.is_empty());
    }

    #[test]
    fn sweep_over_waits_for_the_limit_but_forgets_the_marks() {
        let mut cache = DrawnCache::default();
        cache.insert(1, ());
        cache.insert(2, ());
        cache.sweep_over(2);
        assert_eq!(cache.len(), 2);
        cache.insert(3, ());
        cache.mark(&3);
        cache.sweep_over(2);
        assert_eq!(cache.keys().copied().collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn marking_every_frame_without_a_sweep_holds_one_mark_per_key() {
        let mut cache: DrawnCache<u32, ()> = DrawnCache::default();
        for _ in 0..1000 {
            cache.mark(&7);
        }
        assert_eq!(cache.marked.len(), 1);
    }
}
