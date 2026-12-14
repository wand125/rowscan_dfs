#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) struct Labels([u128; 2]);

impl Labels {
    pub(super) fn insert(&mut self, n: usize) {
        self.0[n / 128] |= 1 << (n % 128);
    }
    #[cfg(feature = "initial-rim")]
    pub(super) fn contains(self, n: usize) -> bool {
        self.0[n / 128] & (1u128 << (n % 128)) != 0
    }
    #[cfg(feature = "initial-rim")]
    pub(super) fn union(self, other: Self) -> Self {
        Self([self.0[0] | other.0[0], self.0[1] | other.0[1]])
    }
    pub(super) fn remove(&mut self, n: usize) {
        self.0[n / 128] &= !(1 << (n % 128));
    }
    pub(super) fn intersect(self, other: Self) -> Self {
        Self([self.0[0] & other.0[0], self.0[1] & other.0[1]])
    }
    pub(super) fn len(self) -> usize {
        (self.0[0].count_ones() + self.0[1].count_ones()) as usize
    }
}

pub(super) fn perimeter(w: usize, h: usize, s: usize) -> Vec<usize> {
    let mut rim = Vec::with_capacity(2 * (w + h) - 4);
    rim.extend((1..=w).map(|x| s + x));
    rim.extend((2..=h).map(|y| y * s + w));
    rim.extend((1..w).rev().map(|x| h * s + x));
    rim.extend((2..h).rev().map(|y| y * s + 1));
    rim
}
