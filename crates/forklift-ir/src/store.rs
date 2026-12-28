//! A store that keeps each value once and that many threads can use at the same time.

use std::hash::{BuildHasher, Hash};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use hashbrown::HashTable;
use rustc_hash::FxBuildHasher;

/// The first block of rows holds 256, and each later one twice as many as the one before.
const FIRST_BITS: u32 = 8;
const BLOCKS: usize = 24;
const SHARDS: usize = 16;

type Block<T> = OnceLock<Box<[OnceLock<T>]>>;

/// Keeps equal values once and gives each a number. Reading takes no lock, because rows never move.
pub(crate) struct Store<T> {
    blocks: [Block<T>; BLOCKS],
    count: AtomicU32,
    index: [Mutex<HashTable<u32>>; SHARDS],
}

impl<T> Default for Store<T> {
    fn default() -> Self {
        Self {
            blocks: [const { OnceLock::new() }; BLOCKS],
            count: AtomicU32::new(0),
            index: std::array::from_fn(|_| Mutex::default()),
        }
    }
}

/// The block that a row is in, and its place there.
fn place(row: u32) -> (usize, usize) {
    let shifted = row + (1 << FIRST_BITS);
    let top = shifted.ilog2();
    ((top - FIRST_BITS) as usize, (shifted - (1 << top)) as usize)
}

impl<T> Store<T> {
    /// The value with this number.
    pub(crate) fn get(&self, row: u32) -> &T {
        let (block, at) = place(row);
        let rows = self.blocks[block].get().expect("a row that was added");
        rows[at].get().expect("a row that was added")
    }

    /// Adds a value without looking for an equal one.
    pub(crate) fn add(&self, value: T) -> u32 {
        let row = self.count.fetch_add(1, Ordering::Relaxed);
        let (block, at) = place(row);
        let size = 1usize << (FIRST_BITS as usize + block);
        let rows = self.blocks[block].get_or_init(|| (0..size).map(|_| OnceLock::new()).collect());
        assert!(rows[at].set(value).is_ok(), "each row is filled once");
        row
    }

    /// How many values there are.
    pub(crate) fn len(&self) -> usize {
        self.count.load(Ordering::Relaxed) as usize
    }
}

impl<T: Eq + Hash> Store<T> {
    /// The number of the value that equals this one, which is added if it is new.
    pub(crate) fn intern(&self, value: T) -> u32 {
        let hash = FxBuildHasher.hash_one(&value);
        // The table uses the hash's low and top bits, so the shard comes from the middle.
        let shard = &self.index[(hash >> 40) as usize % SHARDS];
        let mut shard = shard.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&row) = shard.find(hash, |&row| *self.get(row) == value) {
            return row;
        }
        let row = self.add(value);
        shard.insert_unique(hash, row, |&row| FxBuildHasher.hash_one(self.get(row)));
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_values_share_a_number_across_threads() {
        let store = Store::default();
        let numbers: Vec<Vec<u32>> = std::thread::scope(|scope| {
            let work = |_| scope.spawn(|| (0..5000u64).map(|n| store.intern(n)).collect());
            let threads: Vec<_> = (0..4).map(work).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(store.len(), 5000);
        assert!(numbers.iter().all(|n| *n == numbers[0]));
        assert!(numbers[0].iter().zip(0..).all(|(&row, n)| *store.get(row) == n));
    }
}
