//! The operations that are still to be looked at.

use forklift_ir::body::OpId;
use rustc_hash::FxHashMap;

/// A stack of operations, each of which is in it at most once.
#[derive(Default)]
pub struct Worklist {
    /// `None` where an operation was taken out of the middle.
    list: Vec<Option<OpId>>,
    places: FxHashMap<OpId, usize>,
}

impl Worklist {
    pub fn clear(&mut self) {
        self.list.clear();
        self.places.clear();
    }
    /// Adds an operation, unless it is there already.
    pub fn push(&mut self, op: OpId) {
        self.places.entry(op).or_insert_with(|| {
            self.list.push(Some(op));
            self.list.len() - 1
        });
    }
    /// Takes the operation that came last.
    pub fn pop(&mut self) -> Option<OpId> {
        let op = std::iter::from_fn(|| self.list.pop()).flatten().next()?;
        self.places.remove(&op);
        Some(op)
    }
    pub fn remove(&mut self, op: OpId) {
        if let Some(at) = self.places.remove(&op) {
            self.list[at] = None;
        }
    }
    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }
    /// Has the first operation come next, and the last one last.
    pub fn reverse(&mut self) {
        self.list.reverse();
        let places = self.list.iter().enumerate();
        self.places = places.filter_map(|(at, op)| Some(((*op)?, at))).collect();
    }
}

#[cfg(test)]
mod tests {
    use forklift_ir::ids::Id as _;

    use super::*;

    #[test]
    fn gives_each_operation_once_and_the_last_first() {
        let [a, b, c] = [0, 1, 2].map(OpId::new);
        let mut list = Worklist::default();
        for op in [a, b, a, c] {
            list.push(op);
        }
        list.remove(c);
        assert_eq!(list.pop(), Some(b));
        list.push(b);
        list.push(c);
        list.reverse();
        assert_eq!(
            [list.pop(), list.pop(), list.pop(), list.pop()],
            [Some(a), Some(b), Some(c), None]
        );
        assert!(list.is_empty());
    }
}
