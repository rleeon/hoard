//! Room for data that is loaded once and kept until the process ends.
//!
//! The catalogue is half a million small strings and lists, most of them a few
//! bytes long. Each in an allocation of its own costs several times its text in
//! headers, spare capacity and pointers. Here they go one after the other into
//! blocks that are never freed, so what is left of a string is where it starts
//! and how long it is.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::marker::PhantomData;

use serde::de::{DeserializeOwned, Deserializer, SeqAccess, Visitor};

/// Above glibc's threshold for giving a block its own mapping, so blocks never sit
/// between the short-lived garbage of the parse and keep it from being returned.
const BLOCK_BYTES: usize = 128 * 1024;

/// Copies slices into shared blocks, each distinct one once: 48,931 save paths
/// carry the same `["save"]`, and a game with one path for every OS repeats it
/// three times.
pub(crate) struct Pack<T: 'static> {
    free: &'static mut [T],
    seen: HashSet<&'static [T]>,
}

impl<T> Default for Pack<T> {
    fn default() -> Self {
        Self {
            free: &mut [],
            seen: HashSet::new(),
        }
    }
}

impl<T: Copy + Default + Eq + Hash> Pack<T> {
    pub(crate) fn keep(&mut self, items: &[T]) -> &'static [T] {
        if items.is_empty() {
            return &[];
        }
        if let Some(kept) = self.seen.get(items) {
            return kept;
        }
        if self.free.len() < items.len() {
            let len = (BLOCK_BYTES / std::mem::size_of::<T>()).max(items.len());
            self.free = Box::leak(vec![T::default(); len].into_boxed_slice());
        }
        let (mine, rest) = std::mem::take(&mut self.free).split_at_mut(items.len());
        self.free = rest;
        mine.copy_from_slice(items);
        self.seen.insert(mine);
        mine
    }
}

impl Pack<u8> {
    pub(crate) fn text(&mut self, s: &str) -> &'static str {
        std::str::from_utf8(self.keep(s.as_bytes())).expect("copied from a str")
    }
}

/// Finds positions by a key it does not store: a hash and a position, 8 bytes for
/// each. Two keys can share a hash, so a lookup gets candidates and checks them
/// against whatever the position points at.
pub(crate) struct Index(Box<[(u32, u32)]>);

pub(crate) struct IndexBuilder(Vec<(u32, u32)>);

fn hash<K: Hash + ?Sized>(key: &K) -> u32 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish() as u32
}

impl Index {
    pub(crate) fn builder() -> IndexBuilder {
        IndexBuilder(Vec::new())
    }

    /// Positions that may hold `key`, in the order they were added.
    pub(crate) fn candidates<K: Hash + ?Sized>(
        &self,
        key: &K,
    ) -> impl Iterator<Item = usize> + use<'_, K> {
        let wanted = hash(key);
        let from = self.0.partition_point(|(h, _)| *h < wanted);
        self.0[from..]
            .iter()
            .take_while(move |(h, _)| *h == wanted)
            .map(|(_, position)| *position as usize)
    }
}

impl IndexBuilder {
    pub(crate) fn add<K: Hash + ?Sized>(&mut self, key: &K, position: usize) {
        self.0.push((hash(key), position as u32));
    }

    pub(crate) fn build(mut self) -> Index {
        // Stable, so equal hashes stay in the order they were added.
        self.0.sort_by_key(|(h, _)| *h);
        Index(self.0.into_boxed_slice())
    }
}

/// Reads a JSON array one element at a time. Parsed whole, the catalogue is 50 MB
/// of loose strings before the first one can be packed.
pub(crate) fn read_each<T: DeserializeOwned>(
    json: &[u8],
    each: impl FnMut(T),
) -> serde_json::Result<()> {
    struct Each<T, F>(F, PhantomData<T>);

    impl<'de, T: DeserializeOwned, F: FnMut(T)> Visitor<'de> for Each<T, F> {
        type Value = ();

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an array")
        }

        fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
            while let Some(item) = seq.next_element()? {
                (self.0)(item);
            }
            Ok(())
        }
    }

    let mut json = serde_json::Deserializer::from_slice(json);
    json.deserialize_seq(Each(each, PhantomData))?;
    json.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_text_is_kept_once() {
        let mut pack = Pack::default();
        let a = pack.text("saves");
        let b = pack.text(&String::from("saves"));
        assert_eq!(a, "saves");
        assert!(std::ptr::eq(a, b));
        assert_eq!(pack.text(""), "");
    }

    #[test]
    fn what_does_not_fit_in_a_block_gets_its_own() {
        let mut pack = Pack::default();
        let small = pack.text("before");
        let long = "x".repeat(BLOCK_BYTES + 1);
        assert_eq!(pack.text(&long), long);
        assert_eq!(pack.text("after"), "after");
        assert_eq!(small, "before");
    }

    #[test]
    fn candidates_come_in_the_order_they_were_added() {
        let mut index = Index::builder();
        for position in [7, 3, 5] {
            index.add("game.exe", position);
        }
        index.add("other.exe", 1);
        let index = index.build();
        let found: Vec<usize> = index.candidates("game.exe").collect();
        assert_eq!(found, [7, 3, 5]);
        assert_eq!(index.candidates("missing.exe").count(), 0);
    }

    #[test]
    fn a_broken_array_is_an_error() {
        let mut seen = Vec::new();
        assert!(read_each(b"[1, 2, ", |n: u32| seen.push(n)).is_err());
        assert!(read_each(b"[1] trailing", |_: u32| ()).is_err());
        read_each(b"[1, 2]", |n: u32| seen.push(n)).unwrap();
        assert_eq!(seen, [1, 2, 1, 2]);
    }
}
