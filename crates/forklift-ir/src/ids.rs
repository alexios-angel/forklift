//! Small typed numbers that stand for the things in a table, and the table itself.

use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

/// A number that names one row of a [`Table`].
pub trait Id: Copy + Eq {
    /// Makes the id of a row.
    fn new(row: usize) -> Self;
    /// Gives the row.
    fn row(self) -> usize;
}

/// Declares id types. An `Option` of one takes no more room than the id.
#[macro_export]
macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(std::num::NonZeroU32);
        impl $crate::ids::Id for $name {
            fn new(row: usize) -> Self {
                let number = u32::try_from(row + 1).ok().and_then(std::num::NonZeroU32::new);
                Self(number.expect("fewer than four thousand million rows"))
            }
            fn row(self) -> usize {
                self.0.get() as usize - 1
            }
        }
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}{}", stringify!($name), self.0.get() - 1)
            }
        }
    )*};
}

/// Rows of one kind, found by id. Rows are only ever added.
#[derive(Clone, Debug)]
pub struct Table<I, T> {
    rows: Vec<T>,
    id: PhantomData<I>,
}

impl<I, T> Default for Table<I, T> {
    fn default() -> Self {
        Self { rows: Vec::new(), id: PhantomData }
    }
}

impl<I: Id, T> Table<I, T> {
    /// Adds a row and gives its id.
    pub fn push(&mut self, row: T) -> I {
        self.rows.push(row);
        I::new(self.rows.len() - 1)
    }
    /// Adds rows after those that are there.
    pub fn extend(&mut self, rows: impl IntoIterator<Item = T>) {
        self.rows.extend(rows);
    }
    /// Gives all rows away, oldest first.
    pub fn into_rows(self) -> impl Iterator<Item = T> {
        self.rows.into_iter()
    }
    /// How many rows there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    /// Whether there are no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    /// The row, if there is one with this id.
    #[must_use]
    pub fn get(&self, id: I) -> Option<&T> {
        self.rows.get(id.row())
    }
    /// All ids, oldest first.
    pub fn ids(&self) -> impl DoubleEndedIterator<Item = I> + use<I, T> {
        (0..self.rows.len()).map(I::new)
    }
    /// The `count` rows from `start` on.
    #[must_use]
    pub fn slice(&self, start: usize, count: usize) -> &[T] {
        &self.rows[start..start + count]
    }
}

impl<I: Id, T> Index<I> for Table<I, T> {
    type Output = T;
    fn index(&self, id: I) -> &T {
        &self.rows[id.row()]
    }
}

impl<I: Id, T> IndexMut<I> for Table<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        &mut self.rows[id.row()]
    }
}
